//! Wygląd launchera: kolory warstw ziemi, pikselowa czcionka, własne kontrolki.

use eframe::egui::{
    self, pos2, vec2, Align2, Color32, CursorIcon, FontData, FontDefinitions, FontFamily, FontId, Painter, Rect,
    Response, Rounding, Sense, Stroke, TextStyle, Ui, Visuals,
};

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

pub const SKY_TOP: Color32 = rgb(0xc9, 0xe3, 0xf2);
pub const SKY: Color32 = rgb(0x8f, 0xc1, 0xe3);
pub const GRASS: Color32 = rgb(0x5e, 0x9e, 0x3a);
pub const GRASS_DARK: Color32 = rgb(0x4a, 0x82, 0x30);
pub const DIRT: Color32 = rgb(0x6e, 0x4a, 0x2f);
pub const DIRT_DARK: Color32 = rgb(0x5a, 0x3c, 0x26);
pub const DIRT_TEXT: Color32 = rgb(0xf3, 0xe6, 0xd6);
pub const STONE: Color32 = rgb(0x8a, 0x8c, 0x88);
pub const DEEP: Color32 = rgb(0x2f, 0x31, 0x36);
pub const DEEP_2: Color32 = rgb(0x38, 0x3b, 0x41);
pub const DEEP_3: Color32 = rgb(0x48, 0x4b, 0x52);
pub const BEDROCK: Color32 = rgb(0x1d, 0x1e, 0x21);
pub const OXIDE: Color32 = rgb(0xb5, 0x44, 0x1b);
pub const OXIDE_HI: Color32 = rgb(0xc9, 0x55, 0x2a);
pub const OXIDE_DARK: Color32 = rgb(0x8c, 0x32, 0x12);
pub const ORE: Color32 = rgb(0xd9, 0xa0, 0x7a);
pub const INK: Color32 = rgb(0x13, 0x20, 0x2b);
pub const TEXT: Color32 = rgb(0xe8, 0xe6, 0xe1);
pub const MUTED: Color32 = rgb(0xa3, 0xa1, 0x9c);
pub const OK: Color32 = rgb(0x8f, 0xd1, 0x8a);
pub const ERR: Color32 = rgb(0xec, 0x7d, 0x65);

pub fn pixel(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("pixel".into()))
}

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts
        .font_data
        .insert("pixel".into(), FontData::from_static(include_bytes!("../assets/fonts/PixelifySans.ttf")));
    fonts
        .font_data
        .insert("rubik".into(), FontData::from_static(include_bytes!("../assets/fonts/Rubik.ttf")));
    fonts
        .families
        .get_mut(&FontFamily::Proportional)
        .unwrap()
        .insert(0, "rubik".into());
    fonts
        .families
        .insert(FontFamily::Name("pixel".into()), vec!["pixel".into(), "rubik".into()]);
    ctx.set_fonts(fonts);

    ctx.style_mut(|s| {
        s.text_styles.insert(TextStyle::Heading, pixel(26.0));
        s.text_styles.insert(TextStyle::Body, FontId::proportional(15.0));
        s.text_styles.insert(TextStyle::Button, FontId::proportional(15.0));
        s.text_styles.insert(TextStyle::Small, FontId::proportional(12.5));
        s.text_styles.insert(TextStyle::Monospace, FontId::monospace(12.5));
        s.spacing.item_spacing = vec2(10.0, 8.0);
        s.spacing.button_padding = vec2(14.0, 7.0);
        s.spacing.interact_size.y = 30.0;
        s.spacing.slider_width = 260.0;

        let v = &mut s.visuals;
        *v = Visuals::dark();
        v.panel_fill = DEEP;
        v.window_fill = DEEP_2;
        v.extreme_bg_color = BEDROCK;
        v.faint_bg_color = DEEP_2;
        v.code_bg_color = BEDROCK;
        v.hyperlink_color = ORE;
        v.window_rounding = Rounding::ZERO;
        v.menu_rounding = Rounding::ZERO;
        v.window_stroke = Stroke::new(2.0_f32, BEDROCK);
        v.selection.bg_fill = OXIDE;
        v.selection.stroke = Stroke::new(1.0_f32, TEXT);
        v.slider_trailing_fill = true;
        v.override_text_color = None;

        let w = &mut v.widgets;
        for wv in [&mut w.noninteractive, &mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
            wv.rounding = Rounding::ZERO;
            wv.expansion = 0.0;
        }
        w.noninteractive.bg_fill = DEEP_2;
        w.noninteractive.weak_bg_fill = DEEP_2;
        w.noninteractive.bg_stroke = Stroke::new(1.0_f32, DEEP_3);
        w.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT);
        w.inactive.bg_fill = DEEP_3;
        w.inactive.weak_bg_fill = DEEP_3;
        w.inactive.bg_stroke = Stroke::NONE;
        w.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
        w.hovered.bg_fill = rgb(0x56, 0x5a, 0x62);
        w.hovered.weak_bg_fill = rgb(0x56, 0x5a, 0x62);
        w.hovered.bg_stroke = Stroke::new(1.0_f32, ORE);
        w.hovered.fg_stroke = Stroke::new(1.5_f32, Color32::WHITE);
        w.active.bg_fill = OXIDE_DARK;
        w.active.weak_bg_fill = OXIDE_DARK;
        w.active.bg_stroke = Stroke::new(1.0_f32, ORE);
        w.active.fg_stroke = Stroke::new(1.5_f32, Color32::WHITE);
        w.open.bg_fill = DEEP_3;
        w.open.weak_bg_fill = DEEP_3;
        w.open.bg_stroke = Stroke::new(1.0_f32, ORE);
    });
}

fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

/// Pasek u góry: pikselowe niebo, chmury, trawa i ziemia.
pub fn paint_landscape(p: &Painter, rect: Rect) {
    let ground = rect.bottom() - 18.0;
    let bands = 6;
    let sky_h = ground - rect.top();
    for i in 0..bands {
        let c = lerp(SKY_TOP, SKY, i as f32 / (bands - 1) as f32);
        let y0 = rect.top() + sky_h * i as f32 / bands as f32;
        let y1 = rect.top() + sky_h * (i + 1) as f32 / bands as f32;
        p.rect_filled(Rect::from_min_max(pos2(rect.left(), y0), pos2(rect.right(), y1 + 1.0)), 0.0, c);
    }
    for (fx, y, w) in [(0.38, 14.0, 6), (0.58, 34.0, 4), (0.78, 12.0, 5)] {
        let x = ((rect.left() + rect.width() * fx) / 8.0).round() * 8.0;
        cloud(p, pos2(x, rect.top() + y), w);
    }
    p.rect_filled(Rect::from_min_max(pos2(rect.left(), ground), rect.max), 0.0, DIRT);
    const H: [f32; 10] = [8.0, 16.0, 8.0, 0.0, 8.0, 16.0, 8.0, 0.0, 16.0, 8.0];
    let mut x = rect.left();
    let mut i = 0;
    while x < rect.right() {
        let h = H[i % H.len()];
        p.rect_filled(Rect::from_min_max(pos2(x, ground - h - 8.0), pos2(x + 16.0, ground + 6.0)), 0.0, GRASS);
        if i % 3 == 1 {
            p.rect_filled(Rect::from_min_max(pos2(x + 4.0, ground + 6.0), pos2(x + 12.0, ground + 10.0)), 0.0, GRASS_DARK);
        }
        x += 16.0;
        i += 1;
    }
}

fn cloud(p: &Painter, at: egui::Pos2, w: usize) {
    let c = Color32::from_rgba_unmultiplied(255, 255, 255, 210);
    let u = 8.0;
    p.rect_filled(Rect::from_min_size(pos2(at.x + u, at.y), vec2((w - 2) as f32 * u, u)), 0.0, c);
    p.rect_filled(Rect::from_min_size(pos2(at.x, at.y + u), vec2(w as f32 * u, u)), 0.0, c);
}

/// Logo: blok kamienia z rudą żelaza.
pub fn paint_logo(p: &Painter, rect: Rect) {
    let u = rect.width() / 8.0;
    p.rect_filled(rect, 0.0, STONE);
    let px = |x: f32, y: f32, c: Color32| {
        p.rect_filled(Rect::from_min_size(rect.min + vec2(x * u, y * u), vec2(2.0 * u, 2.0 * u)), 0.0, c)
    };
    px(1.0, 1.0, OXIDE);
    px(5.0, 2.0, ORE);
    px(2.0, 5.0, OXIDE);
    px(5.0, 5.0, OXIDE_DARK);
    p.rect_stroke(rect, 0.0, Stroke::new(2.0_f32, INK));
}

/// Pikselowy awatar 5x5 wygenerowany z UUID gracza (symetryczny jak identicon).
pub fn paint_avatar(p: &Painter, rect: Rect, seed: &str) {
    let mut h: u64 = 1469598103934665603;
    for b in seed.bytes() {
        h = (h ^ b as u64).wrapping_mul(1099511628211);
    }
    let palette = [OXIDE, ORE, GRASS, SKY, DIRT_TEXT];
    let fg = palette[(h % palette.len() as u64) as usize];
    p.rect_filled(rect, 0.0, DEEP);
    let u = rect.width() / 5.0;
    for y in 0..5 {
        for x in 0..3 {
            let bit = (h >> (8 + y * 3 + x)) & 1 == 1;
            if bit {
                for xx in [x, 4 - x] {
                    p.rect_filled(
                        Rect::from_min_size(rect.min + vec2(xx as f32 * u, y as f32 * u), vec2(u, u)),
                        0.0,
                        fg,
                    );
                }
            }
        }
    }
    p.rect_stroke(rect, 0.0, Stroke::new(2.0_f32, INK));
}

/// Duży przycisk w kolorze rdzy z „wargą” na dole, który wciska się po kliknięciu.
pub fn big_button(ui: &mut Ui, text: &str, enabled: bool, size: egui::Vec2, font: f32) -> Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    if ui.is_rect_visible(rect) {
        let pressed = enabled && resp.is_pointer_button_down_on();
        let (face, lip_c, txt) = if !enabled {
            (rgb(0x5d, 0x5f, 0x5c), rgb(0x48, 0x4a, 0x47), rgb(0xbd, 0xbd, 0xba))
        } else if resp.hovered() || resp.has_focus() {
            (OXIDE_HI, OXIDE_DARK, Color32::WHITE)
        } else {
            (OXIDE, OXIDE_DARK, Color32::WHITE)
        };
        let lip = if pressed { 2.0 } else { 6.0 };
        let body = Rect::from_min_max(pos2(rect.left(), rect.top() + 6.0 - lip), rect.max);
        let face_r = Rect::from_min_max(body.min, pos2(body.right(), body.bottom() - lip));
        let p = ui.painter();
        p.rect_filled(body, 0.0, lip_c);
        p.rect_filled(face_r, 0.0, face);
        p.rect_filled(Rect::from_min_size(face_r.min, vec2(face_r.width(), 3.0)), 0.0, Color32::from_white_alpha(28));
        p.text(face_r.center(), Align2::CENTER_CENTER, text, pixel(font), txt);
        if resp.has_focus() {
            p.rect_stroke(rect.expand(3.0), 0.0, Stroke::new(2.0_f32, ORE));
        }
    }
    if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// Zakładka w pasie ziemi; wybrana ma kolor panelu pod nią, jak wycięta w ziemi.
pub fn tab(ui: &mut Ui, text: &str, selected: bool) -> Response {
    let galley = ui.painter().layout_no_wrap(text.to_string(), pixel(18.0), Color32::WHITE);
    let size = galley.size() + vec2(36.0, 16.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let fill = if selected {
        DEEP
    } else if resp.hovered() {
        DIRT_DARK
    } else {
        Color32::TRANSPARENT
    };
    let p = ui.painter();
    p.rect_filled(rect, 0.0, fill);
    let color = if selected { Color32::WHITE } else { DIRT_TEXT.gamma_multiply(0.85) };
    p.text(rect.center(), Align2::CENTER_CENTER, text, pixel(18.0), color);
    if resp.has_focus() {
        p.rect_stroke(rect.shrink(2.0), 0.0, Stroke::new(2.0_f32, ORE));
    }
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// Przełącznik: kwadracik jak klocek (pełny gdy włączony) i etykieta, na ciemnym tle.
pub fn chip(ui: &mut Ui, on: bool, text: &str) -> Response {
    let galley = ui.painter().layout_no_wrap(text.to_string(), FontId::proportional(14.0), Color32::WHITE);
    let size = vec2(galley.size().x + 44.0, 36.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let p = ui.painter();
    let bg = if resp.hovered() { DEEP_3 } else { DEEP_2 };
    p.rect_filled(rect, 0.0, bg);
    p.rect_stroke(rect, 0.0, Stroke::new(1.0_f32, if on { OXIDE } else { DEEP_3 }));
    let box_r = Rect::from_center_size(pos2(rect.left() + 18.0, rect.center().y), vec2(12.0, 12.0));
    p.rect_stroke(box_r, 0.0, Stroke::new(2.0_f32, if on { ORE } else { MUTED }));
    if on {
        p.rect_filled(box_r.shrink(3.0), 0.0, ORE);
    }
    p.text(
        pos2(rect.left() + 32.0, rect.center().y),
        Align2::LEFT_CENTER,
        text,
        FontId::proportional(14.0),
        if on { Color32::WHITE } else { TEXT },
    );
    if resp.has_focus() {
        p.rect_stroke(rect.expand(2.0), 0.0, Stroke::new(2.0_f32, ORE));
    }
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// Pasek postępu z klocków.
pub fn block_progress(ui: &mut Ui, frac: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 0.0, BEDROCK);
    let (seg, gap) = (10.0, 3.0);
    let inner = rect.shrink(4.0);
    let n = ((inner.width() + gap) / (seg + gap)).floor() as usize;
    let filled = (n as f32 * frac.clamp(0.0, 1.0)).round() as usize;
    for i in 0..n {
        let x = inner.left() + i as f32 * (seg + gap);
        let r = Rect::from_min_size(pos2(x, inner.top()), vec2(seg, inner.height()));
        let c = if i < filled {
            if i % 2 == 0 { GRASS } else { GRASS_DARK }
        } else {
            DEEP
        };
        p.rect_filled(r, 0.0, c);
    }
}

/// Sekcja ustawień: pikselowy nagłówek, opis i zawartość na jaśniejszym tle.
pub fn section(ui: &mut Ui, title: &str, desc: &str, add: impl FnOnce(&mut Ui)) {
    egui::Frame::none()
        .fill(DEEP_2)
        .inner_margin(egui::Margin::same(18.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(egui::RichText::new(title).font(pixel(20.0)).color(Color32::WHITE));
            if !desc.is_empty() {
                ui.label(egui::RichText::new(desc).color(MUTED));
            }
            ui.add_space(6.0);
            add(ui);
        });
    ui.add_space(12.0);
}

pub fn line_color(line: &str) -> Color32 {
    if line.starts_with("BŁĄD") {
        ERR
    } else if line.starts_with("Zalogowano") || line.starts_with("Uruchamiam") {
        OK
    } else {
        MUTED
    }
}

/// Ikona okna 16x16: ten sam blok z rudą co logo.
pub fn window_icon() -> egui::IconData {
    let (s, mut rgba) = (16usize, Vec::with_capacity(16 * 16 * 4));
    for y in 0..s {
        for x in 0..s {
            let (cx, cy) = (x / 2, y / 2);
            let border = x == 0 || y == 0 || x == s - 1 || y == s - 1;
            let c = if border {
                INK
            } else if (1..3).contains(&cx) && (1..3).contains(&cy) || (2..4).contains(&cx) && (5..7).contains(&cy) {
                OXIDE
            } else if (5..7).contains(&cx) && (2..4).contains(&cy) {
                ORE
            } else if (5..7).contains(&cx) && (5..7).contains(&cy) {
                OXIDE_DARK
            } else {
                STONE
            };
            rgba.extend_from_slice(&[c.r(), c.g(), c.b(), 255]);
        }
    }
    egui::IconData { rgba, width: s as u32, height: s as u32 }
}
