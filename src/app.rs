use std::sync::{Arc, Mutex};

use eframe::egui::{self, pos2, vec2, Align, Align2, Color32, Layout, Rect, RichText, Sense, UiBuilder};
use reqwest::Client;

use crate::auth::{self, Account};
use crate::config::{self, Config};
use crate::launch;
use crate::report::{Reporter, Shared};
use crate::theme::{self, *};
use crate::versions::{self, Manifest};

const REPO_URL: &str = "https://github.com/w33dzior/rust-launcher";

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Play,
    Settings,
    Log,
}

enum Action {
    Login,
    CancelLogin,
    Logout,
    Play,
    ReloadVersions,
    ClearLog,
}

pub struct App {
    rt: tokio::runtime::Runtime,
    http: Client,
    rep: Reporter,
    cfg: Config,
    manifest: Option<Manifest>,
    selected: Option<String>,
    tab: Tab,
    login_task: Option<tokio::task::JoinHandle<()>>,
}

/// Migawka stanu współdzielonego na jedną klatkę.
struct Snap {
    account: Option<Account>,
    busy: bool,
    running: bool,
    device: Option<(String, String)>,
    progress: Option<(String, f32)>,
    recent: Vec<String>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext) -> Self {
        theme::install(&cc.egui_ctx);
        let shared = Arc::new(Mutex::new(Shared {
            account: config::load_json("account.json"),
            ..Default::default()
        }));
        let rep = Reporter { shared, ctx: cc.egui_ctx.clone() };
        let cfg: Config = config::load_json("config.json").unwrap_or_default();
        let app = Self {
            rt: tokio::runtime::Runtime::new().expect("tokio"),
            http: Client::builder()
                .user_agent(concat!("rust-launcher/", env!("CARGO_PKG_VERSION")))
                .build()
                .expect("http"),
            rep,
            selected: cfg.last_version.clone(),
            cfg,
            manifest: None,
            tab: Tab::Play,
            login_task: None,
        };
        app.reload_versions();
        app
    }

    fn save_cfg(&self) {
        config::save_json("config.json", &self.cfg);
    }

    fn reload_versions(&self) {
        let (http, rep) = (self.http.clone(), self.rep.clone());
        self.rt.spawn(async move {
            match versions::fetch_manifest(&http).await {
                Ok(m) => rep.with(|s| s.manifest = Some(m)),
                Err(e) => rep.log(format!("BŁĄD: nie udało się pobrać listy wersji: {e:#}")),
            }
        });
    }

    fn login(&mut self) {
        let client_id = self.cfg.client_id.trim().to_string();
        if client_id.is_empty() {
            self.tab = Tab::Settings;
            return;
        }
        let (http, rep) = (self.http.clone(), self.rep.clone());
        rep.with(|s| s.busy = true);
        self.login_task = Some(self.rt.spawn(async move {
            let result = async {
                let dc = auth::device_code(&http, &client_id).await?;
                rep.with(|s| s.device = Some((dc.verification_uri.clone(), dc.user_code.clone())));
                let _ = open::that(&dc.verification_uri);
                let ms = auth::poll_token(&http, &client_id, &dc).await?;
                rep.with(|s| s.device = None);
                rep.log("Zalogowano w Microsoft, łączę z Minecraftem…");
                auth::minecraft_login(&http, ms).await
            }
            .await;
            match result {
                Ok(acc) => {
                    config::save_json("account.json", &acc);
                    rep.log(format!("Zalogowano jako {}", acc.name));
                    rep.with(|s| s.account = Some(acc));
                }
                Err(e) => rep.log(format!("BŁĄD logowania: {e:#}")),
            }
            rep.with(|s| {
                s.device = None;
                s.busy = false;
            });
        }));
    }

    fn cancel_login(&mut self) {
        if let Some(task) = self.login_task.take() {
            task.abort();
        }
        self.rep.with(|s| {
            s.device = None;
            s.busy = false;
        });
        self.rep.log("Logowanie anulowane.");
    }

    fn play(&mut self) {
        let Some(entry) = self
            .selected
            .as_ref()
            .and_then(|id| self.manifest.as_ref()?.versions.iter().find(|v| &v.id == id))
            .cloned()
        else {
            return;
        };
        self.cfg.last_version = Some(entry.id.clone());
        self.save_cfg();
        let (http, rep, cfg) = (self.http.clone(), self.rep.clone(), self.cfg.clone());
        rep.with(|s| s.busy = true);
        self.rt.spawn(async move {
            if let Err(e) = launch::play(http, entry, cfg, rep.clone()).await {
                rep.log(format!("BŁĄD: {e:#}"));
            }
            rep.clear_progress();
            rep.with(|s| s.busy = false);
        });
    }

    fn snapshot(&mut self) -> Snap {
        let mut s = self.rep.shared.lock().unwrap();
        if let Some(m) = s.manifest.take() {
            if self.selected.is_none() {
                self.selected = Some(m.latest.release.clone());
            }
            self.manifest = Some(m);
        }
        let start = s.log.len().saturating_sub(40);
        Snap {
            account: s.account.clone(),
            busy: s.busy,
            running: s.running,
            device: s.device.clone(),
            progress: s.progress.clone(),
            recent: s.log[start..].to_vec(),
        }
    }

    // ---------- Baner ----------

    fn banner(&mut self, ui: &mut egui::Ui, snap: &Snap, action: &mut Option<Action>) {
        let rect = ui.max_rect();
        let p = ui.painter().clone();
        paint_landscape(&p, rect);

        let logo = Rect::from_min_size(pos2(rect.left() + 24.0, rect.top() + 18.0), vec2(32.0, 32.0));
        paint_logo(&p, logo);
        p.text(
            pos2(logo.right() + 14.0, logo.center().y + 1.0),
            Align2::LEFT_CENTER,
            "Rust Launcher",
            pixel(30.0),
            INK,
        );

        let area = Rect::from_min_max(pos2(rect.right() - 360.0, rect.top() + 14.0), pos2(rect.right() - 20.0, rect.top() + 56.0));
        ui.allocate_new_ui(UiBuilder::new().max_rect(area).layout(Layout::right_to_left(Align::Center)), |ui| {
            match &snap.account {
                Some(acc) => {
                    if ui.add_enabled(!snap.busy && !snap.running, egui::Button::new("Wyloguj")).clicked() {
                        *action = Some(Action::Logout);
                    }
                    ui.label(RichText::new(&acc.name).font(pixel(20.0)).color(INK));
                    let (r, _) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::hover());
                    paint_avatar(ui.painter(), r, &acc.uuid);
                }
                None => {
                    ui.label(RichText::new("Niezalogowany").font(pixel(18.0)).color(INK.gamma_multiply(0.7)));
                }
            }
        });
    }

    // ---------- Zakładka: Graj ----------

    fn play_tab(&mut self, ui: &mut egui::Ui, snap: &Snap, action: &mut Option<Action>) {
        if snap.account.is_none() {
            self.welcome(ui, snap, action);
            return;
        }

        ui.label(RichText::new("Wersja gry").color(MUTED));
        ui.horizontal(|ui| {
            let label = self.selected.clone().unwrap_or_else(|| "ładowanie…".into());
            egui::ComboBox::from_id_salt("version")
                .selected_text(RichText::new(label).font(pixel(18.0)))
                .width(240.0)
                .height(420.0)
                .show_ui(ui, |ui| {
                    if let Some(m) = &self.manifest {
                        for v in &m.versions {
                            let show = match v.kind.as_str() {
                                "release" => true,
                                "snapshot" => self.cfg.show_snapshots,
                                _ => self.cfg.show_old,
                            };
                            if !show {
                                continue;
                            }
                            let text = match v.kind.as_str() {
                                "release" => RichText::new(&v.id),
                                "snapshot" => RichText::new(format!("{}  snapshot", v.id)),
                                _ => RichText::new(format!("{}  {}", v.id, v.kind.trim_start_matches("old_"))),
                            };
                            ui.selectable_value(&mut self.selected, Some(v.id.clone()), text);
                        }
                    }
                });
            ui.add_space(6.0);
            let a = chip(ui, self.cfg.show_snapshots, "Snapshoty").clicked();
            let b = chip(ui, self.cfg.show_old, "Stare bety i alfy").clicked();
            if a {
                self.cfg.show_snapshots = !self.cfg.show_snapshots;
            }
            if b {
                self.cfg.show_old = !self.cfg.show_old;
            }
            if a || b {
                self.save_cfg();
            }
        });
        if let Some(m) = &self.manifest {
            let latest = m.latest.release.clone();
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("Najnowsze wydanie: {latest}")).color(MUTED).small());
                if self.selected.as_deref() != Some(latest.as_str()) && ui.link(RichText::new("wybierz").small()).clicked() {
                    self.selected = Some(latest);
                }
            });
        }

        ui.add_space(14.0);
        let bottom_h = 84.0;
        let box_h = (ui.available_height() - bottom_h - 20.0).max(70.0);
        egui::Frame::none().fill(BEDROCK).inner_margin(egui::Margin::same(14.0)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_height(box_h - 28.0);
            ui.label(RichText::new("Ostatnie zdarzenia").color(MUTED).small());
            ui.add_space(2.0);
            let rows = (((box_h - 60.0) / 17.0).floor() as usize).max(1);
            if snap.recent.is_empty() {
                ui.label(RichText::new("Wybierz wersję i kliknij „Graj”. Pierwsze pobieranie gry trwa kilka minut.").color(MUTED));
            }
            let start = snap.recent.len().saturating_sub(rows);
            for line in &snap.recent[start..] {
                ui.add(egui::Label::new(RichText::new(line).monospace().color(line_color(line))).truncate());
            }
        });

        ui.add_space(18.0);
        ui.horizontal(|ui| {
            let left_w = ui.available_width() - 250.0;
            ui.allocate_ui_with_layout(vec2(left_w, 64.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(left_w);
                let (status, color) = if snap.running {
                    ("Gra działa. Miłej zabawy!".to_string(), OK)
                } else if let Some((label, _)) = &snap.progress {
                    (label.clone(), TEXT)
                } else if snap.busy {
                    ("Przygotowuję grę…".to_string(), TEXT)
                } else {
                    (format!("Gotowe do gry jako {}", snap.account.as_ref().map(|a| a.name.as_str()).unwrap_or("")), MUTED)
                };
                ui.label(RichText::new(status).font(pixel(17.0)).color(color));
                ui.add_space(2.0);
                let frac = match (&snap.progress, snap.running) {
                    (_, true) => 1.0,
                    (Some((_, f)), _) => *f,
                    _ => 0.0,
                };
                block_progress(ui, frac);
            });
            ui.add_space(14.0);
            let can_play = !snap.busy && !snap.running && self.manifest.is_some() && self.selected.is_some();
            let text = if snap.running {
                "W GRZE"
            } else if snap.busy {
                "CZEKAJ…"
            } else {
                "GRAJ"
            };
            if big_button(ui, text, can_play, vec2(220.0, 66.0), 32.0).clicked() {
                *action = Some(Action::Play);
            }
        });
    }

    fn welcome(&mut self, ui: &mut egui::Ui, snap: &Snap, action: &mut Option<Action>) {
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() * 0.16).max(10.0));
            ui.label(RichText::new("Witaj w Rust Launcherze").font(pixel(34.0)).color(Color32::WHITE));
            ui.add_space(6.0);
            ui.label(RichText::new("Zaloguj się kontem Microsoft, na którym masz Minecraft: Java Edition.").color(MUTED));
            ui.add_space(28.0);
            if self.cfg.client_id.trim().is_empty() {
                ui.label(RichText::new("Najpierw wpisz Client ID z Azure w ustawieniach.").color(ORE));
                ui.add_space(10.0);
                if big_button(ui, "Otwórz ustawienia", true, vec2(300.0, 58.0), 22.0).clicked() {
                    self.tab = Tab::Settings;
                }
            } else {
                let text = if snap.busy { "Logowanie…" } else { "Zaloguj kontem Microsoft" };
                if big_button(ui, text, !snap.busy, vec2(360.0, 62.0), 22.0).clicked() {
                    *action = Some(Action::Login);
                }
            }
            if let Some(err) = snap.recent.iter().rev().find(|l| l.starts_with("BŁĄD")) {
                ui.add_space(22.0);
                ui.set_max_width(620.0);
                ui.label(RichText::new(err).color(ERR));
            }
        });
    }

    // ---------- Zakładka: Ustawienia ----------

    fn settings_tab(&mut self, ui: &mut egui::Ui, action: &mut Option<Action>) {
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let mut changed = false;
            section(ui, "Konto Microsoft", "Client ID twojej aplikacji z Azure. Bez niego logowanie nie zadziała.", |ui| {
                ui.horizontal(|ui| {
                    changed |= ui
                        .add(
                            egui::TextEdit::singleline(&mut self.cfg.client_id)
                                .desired_width(380.0)
                                .font(egui::TextStyle::Monospace)
                                .hint_text("00000000-0000-0000-0000-000000000000"),
                        )
                        .changed();
                    ui.hyperlink_to("Jak go zdobyć?", format!("{REPO_URL}#readme"));
                });
            });
            section(ui, "Pamięć RAM", "Większość wersji działa dobrze z 4–6 GB. Duże paczki modów potrzebują więcej.", |ui| {
                changed |= ui
                    .add(
                        egui::Slider::new(&mut self.cfg.ram_mb, 1024..=16384)
                            .step_by(512.0)
                            .custom_formatter(|v, _| format!("{:.1} GB", v / 1024.0))
                            .custom_parser(|s| s.trim().trim_end_matches("GB").trim().replace(',', ".").parse::<f64>().ok().map(|g| g * 1024.0)),
                    )
                    .changed();
            });
            section(ui, "Lista wersji", "Które wersje pokazywać do wyboru na ekranie gry.", |ui| {
                changed |= ui.checkbox(&mut self.cfg.show_snapshots, "Snapshoty (wersje testowe)").changed();
                changed |= ui.checkbox(&mut self.cfg.show_old, "Stare bety i alfy").changed();
                if ui.button("Odśwież listę wersji").clicked() {
                    *action = Some(Action::ReloadVersions);
                }
            });
            section(ui, "Foldery", "Światy, zrzuty ekranu i ustawienia gry są w folderze gry.", |ui| {
                ui.horizontal(|ui| {
                    if ui.button("Otwórz folder gry").clicked() {
                        let dir = config::root().join("minecraft");
                        let _ = std::fs::create_dir_all(&dir);
                        let _ = open::that(dir);
                    }
                    if ui.button("Otwórz folder launchera").clicked() {
                        let _ = open::that(config::root());
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("Rust Launcher {}", env!("CARGO_PKG_VERSION"))).color(MUTED).small());
                ui.hyperlink_to(RichText::new("GitHub").small(), REPO_URL);
            });
            if changed {
                self.save_cfg();
            }
        });
    }

    // ---------- Zakładka: Log ----------

    fn log_tab(&mut self, ui: &mut egui::Ui, action: &mut Option<Action>) {
        ui.horizontal(|ui| {
            if ui.button("Kopiuj log").clicked() {
                let text = self.rep.shared.lock().unwrap().log.join("\n");
                ui.ctx().copy_text(text);
            }
            if ui.button("Wyczyść").clicked() {
                *action = Some(Action::ClearLog);
            }
        });
        ui.add_space(6.0);
        egui::Frame::none().fill(BEDROCK).inner_margin(egui::Margin::same(12.0)).show(ui, |ui| {
            let shared = self.rep.shared.lock().unwrap();
            let row_h = ui.text_style_height(&egui::TextStyle::Monospace);
            egui::ScrollArea::both()
                .stick_to_bottom(true)
                .auto_shrink(false)
                .show_rows(ui, row_h, shared.log.len(), |ui, range| {
                    for line in &shared.log[range] {
                        ui.add(egui::Label::new(RichText::new(line).monospace().color(line_color(line))).extend());
                    }
                });
        });
    }

    // ---------- Okno z kodem logowania ----------

    fn device_dialog(&self, ctx: &egui::Context, uri: &str, code: &str, action: &mut Option<Action>) {
        let screen = ctx.screen_rect();
        ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::new("dim")))
            .rect_filled(screen, 0.0, Color32::from_black_alpha(150));
        egui::Window::new("login")
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .order(egui::Order::Foreground)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .frame(egui::Frame::window(&ctx.style()).fill(DEEP_2).stroke(egui::Stroke::new(3.0_f32, ORE)).inner_margin(egui::Margin::same(28.0)))
            .show(ctx, |ui| {
                ui.set_width(440.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("Zaloguj się w przeglądarce").font(pixel(24.0)).color(Color32::WHITE));
                    ui.add_space(10.0);
                    ui.label(RichText::new("Otworzyliśmy stronę Microsoftu. Wpisz na niej ten kod:").color(MUTED));
                    ui.add_space(14.0);
                    egui::Frame::none().fill(BEDROCK).inner_margin(egui::Margin::symmetric(24.0, 12.0)).show(ui, |ui| {
                        ui.label(RichText::new(code).font(pixel(44.0)).color(ORE));
                    });
                    ui.add_space(16.0);
                    ui.horizontal(|ui| {
                        let w = 3.0 * 130.0 + 2.0 * ui.spacing().item_spacing.x;
                        ui.add_space((ui.available_width() - w) / 2.0);
                        if ui.add_sized([130.0, 34.0], egui::Button::new("Kopiuj kod")).clicked() {
                            ui.ctx().copy_text(code.to_string());
                        }
                        if ui.add_sized([130.0, 34.0], egui::Button::new("Otwórz stronę")).clicked() {
                            let _ = open::that(uri);
                        }
                        if ui.add_sized([130.0, 34.0], egui::Button::new("Anuluj")).clicked() {
                            *action = Some(Action::CancelLogin);
                        }
                    });
                    ui.add_space(10.0);
                    ui.label(RichText::new(uri).color(MUTED).small());
                });
            });
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let snap = self.snapshot();
        let mut action = None;

        egui::TopBottomPanel::top("banner")
            .exact_height(104.0)
            .show_separator_line(false)
            .frame(egui::Frame::none())
            .show(ctx, |ui| self.banner(ui, &snap, &mut action));

        egui::TopBottomPanel::top("tabs")
            .show_separator_line(false)
            .frame(egui::Frame::none().fill(DIRT).inner_margin(egui::Margin { left: 16.0, right: 16.0, top: 4.0, bottom: 0.0 }))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for (t, label) in [(Tab::Play, "Graj"), (Tab::Settings, "Ustawienia"), (Tab::Log, "Log")] {
                        if theme::tab(ui, label, self.tab == t).clicked() {
                            self.tab = t;
                        }
                    }
                });
            });

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(DEEP).inner_margin(egui::Margin::symmetric(28.0, 24.0)))
            .show(ctx, |ui| match self.tab {
                Tab::Play => self.play_tab(ui, &snap, &mut action),
                Tab::Settings => self.settings_tab(ui, &mut action),
                Tab::Log => self.log_tab(ui, &mut action),
            });

        if let Some((uri, code)) = &snap.device {
            self.device_dialog(ctx, uri, code, &mut action);
        }

        match action {
            Some(Action::Login) => self.login(),
            Some(Action::CancelLogin) => self.cancel_login(),
            Some(Action::Logout) => {
                config::remove_file("account.json");
                self.rep.with(|s| s.account = None);
                self.rep.log("Wylogowano.");
            }
            Some(Action::Play) => self.play(),
            Some(Action::ReloadVersions) => self.reload_versions(),
            Some(Action::ClearLog) => self.rep.with(|s| s.log.clear()),
            None => {}
        }
    }
}
