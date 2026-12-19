use std::sync::{Arc, Mutex};

use crate::auth::Account;
use crate::versions::Manifest;

/// Stan współdzielony między GUI a zadaniami w tle.
#[derive(Default)]
pub struct Shared {
    pub log: Vec<String>,
    pub progress: Option<(String, f32)>,
    pub busy: bool,
    pub running: bool,
    pub account: Option<Account>,
    pub manifest: Option<Manifest>,
    /// (adres weryfikacji, kod użytkownika) podczas logowania
    pub device: Option<(String, String)>,
}

#[derive(Clone)]
pub struct Reporter {
    pub shared: Arc<Mutex<Shared>>,
    pub ctx: eframe::egui::Context,
}

impl Reporter {
    pub fn log(&self, line: impl Into<String>) {
        {
            let mut s = self.shared.lock().unwrap();
            s.log.push(line.into());
            if s.log.len() > 3000 {
                s.log.drain(0..1000);
            }
        }
        self.ctx.request_repaint();
    }

    pub fn progress(&self, label: &str, frac: f32) {
        self.shared.lock().unwrap().progress = Some((label.to_string(), frac.clamp(0.0, 1.0)));
        self.ctx.request_repaint();
    }

    pub fn clear_progress(&self) {
        self.shared.lock().unwrap().progress = None;
        self.ctx.request_repaint();
    }

    pub fn with<R>(&self, f: impl FnOnce(&mut Shared) -> R) -> R {
        let r = f(&mut self.shared.lock().unwrap());
        self.ctx.request_repaint();
        r
    }
}
