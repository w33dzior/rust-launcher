use std::sync::{Arc, Mutex};

use eframe::egui::{self, Color32, RichText};
use reqwest::Client;

use crate::auth;
use crate::config::{self, Config};
use crate::launch;
use crate::report::{Reporter, Shared};
use crate::versions::{self, Manifest};

pub struct App {
    rt: tokio::runtime::Runtime,
    http: Client,
    rep: Reporter,
    cfg: Config,
    manifest: Option<Manifest>,
    selected: Option<String>,
}

enum Action {
    Login,
    Logout,
    Play,
    ReloadVersions,
}

impl App {
    pub fn new(cc: &eframe::CreationContext) -> Self {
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

    fn login(&self) {
        let client_id = self.cfg.client_id.trim().to_string();
        if client_id.is_empty() {
            self.rep.log("Wpisz Client ID z Azure w ustawieniach (szczegóły w README).");
            return;
        }
        let (http, rep) = (self.http.clone(), self.rep.clone());
        rep.with(|s| s.busy = true);
        self.rt.spawn(async move {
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
        });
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
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Przejmij listę wersji, gdy się załaduje
        let (account, busy, running, device, progress) = {
            let mut s = self.rep.shared.lock().unwrap();
            if let Some(m) = s.manifest.take() {
                if self.selected.is_none() {
                    self.selected = Some(m.latest.release.clone());
                }
                self.manifest = Some(m);
            }
            (s.account.clone(), s.busy, s.running, s.device.clone(), s.progress.clone())
        };
        let mut action = None;

        egui::TopBottomPanel::top("top").show(ctx, |ui| {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.heading(RichText::new("⛏ Rust Launcher").strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| match &account {
                    Some(acc) => {
                        if ui.add_enabled(!busy, egui::Button::new("Wyloguj")).clicked() {
                            action = Some(Action::Logout);
                        }
                        ui.label(RichText::new(&acc.name).strong().color(Color32::LIGHT_GREEN));
                        ui.label("Konto:");
                    }
                    None => {
                        if ui.add_enabled(!busy, egui::Button::new("Zaloguj kontem Microsoft")).clicked() {
                            action = Some(Action::Login);
                        }
                        ui.label("Niezalogowany");
                    }
                });
            });
            ui.add_space(6.0);
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            if let Some((uri, code)) = &device {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.label("Otwórz stronę i wpisz kod, żeby się zalogować:");
                    ui.horizontal(|ui| {
                        ui.hyperlink_to(uri, uri);
                        ui.label(RichText::new(code).monospace().size(20.0).strong());
                        if ui.button("Kopiuj kod").clicked() {
                            ui.ctx().copy_text(code.clone());
                        }
                    });
                });
                ui.add_space(8.0);
            }

            ui.collapsing("Ustawienia", |ui| {
                ui.horizontal(|ui| {
                    ui.label("Client ID (Azure):");
                    if ui
                        .add(egui::TextEdit::singleline(&mut self.cfg.client_id).desired_width(320.0).hint_text("00000000-0000-0000-0000-000000000000"))
                        .changed()
                    {
                        self.save_cfg();
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Pamięć RAM:");
                    if ui
                        .add(egui::Slider::new(&mut self.cfg.ram_mb, 1024..=16384).step_by(512.0).suffix(" MB"))
                        .changed()
                    {
                        self.save_cfg();
                    }
                });
                ui.horizontal(|ui| {
                    let a = ui.checkbox(&mut self.cfg.show_snapshots, "Snapshoty").changed();
                    let b = ui.checkbox(&mut self.cfg.show_old, "Stare wersje (beta/alpha)").changed();
                    if a || b {
                        self.save_cfg();
                    }
                    if ui.button("Odśwież listę").clicked() {
                        action = Some(Action::ReloadVersions);
                    }
                });
                ui.horizontal(|ui| {
                    if ui.button("Otwórz folder gry").clicked() {
                        let dir = config::root().join("minecraft");
                        let _ = std::fs::create_dir_all(&dir);
                        let _ = open::that(dir);
                    }
                });
            });
            ui.add_space(8.0);

            ui.horizontal(|ui| {
                let label = self.selected.clone().unwrap_or_else(|| "ładowanie…".into());
                egui::ComboBox::from_label("Wersja")
                    .selected_text(label)
                    .width(220.0)
                    .height(400.0)
                    .show_ui(ui, |ui| {
                        if let Some(m) = &self.manifest {
                            for v in &m.versions {
                                let show = match v.kind.as_str() {
                                    "release" => true,
                                    "snapshot" => self.cfg.show_snapshots,
                                    _ => self.cfg.show_old,
                                };
                                if show {
                                    let text = if v.kind == "release" { v.id.clone() } else { format!("{} ({})", v.id, v.kind) };
                                    ui.selectable_value(&mut self.selected, Some(v.id.clone()), text);
                                }
                            }
                        }
                    });

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let can_play = !busy && !running && account.is_some() && self.manifest.is_some();
                    let text = if running { "GRA DZIAŁA" } else if busy { "CZEKAJ…" } else { "GRAJ" };
                    let btn = egui::Button::new(RichText::new(text).size(22.0).strong())
                        .fill(Color32::from_rgb(46, 125, 50))
                        .min_size(egui::vec2(160.0, 44.0));
                    if ui.add_enabled(can_play, btn).clicked() {
                        action = Some(Action::Play);
                    }
                });
            });

            ui.add_space(6.0);
            if let Some((label, frac)) = &progress {
                ui.add(egui::ProgressBar::new(*frac).text(label.as_str()).animate(true));
            }
            ui.add_space(6.0);
            ui.separator();

            let shared = self.rep.shared.lock().unwrap();
            let row_h = ui.text_style_height(&egui::TextStyle::Monospace);
            egui::ScrollArea::both()
                .stick_to_bottom(true)
                .auto_shrink(false)
                .show_rows(ui, row_h, shared.log.len(), |ui, range| {
                    for line in &shared.log[range] {
                        let mut text = RichText::new(line).monospace();
                        if line.starts_with("BŁĄD") {
                            text = text.color(Color32::LIGHT_RED);
                        }
                        ui.add(egui::Label::new(text).extend());
                    }
                });
        });

        match action {
            Some(Action::Login) => self.login(),
            Some(Action::Logout) => {
                config::remove_file("account.json");
                self.rep.with(|s| s.account = None);
                self.rep.log("Wylogowano.");
            }
            Some(Action::Play) => self.play(),
            Some(Action::ReloadVersions) => self.reload_versions(),
            None => {}
        }
    }
}
