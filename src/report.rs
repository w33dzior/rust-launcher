//! Stan współdzielony i zdarzenia wysyłane do interfejsu (Tauri).

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::json;
use tauri::{AppHandle, Emitter};

use crate::auth::Account;
use crate::versions::Manifest;

#[derive(Default)]
pub struct Shared {
    pub log: Vec<String>,
    pub account: Option<Account>,
    pub manifest: Option<Manifest>,
    /// Trwa przygotowanie gry albo logowanie
    pub busy: bool,
    /// Id instancji, w której gra jest uruchomiona
    pub running: Option<String>,
}

#[derive(Clone, Default)]
pub struct Reporter {
    pub shared: Arc<Mutex<Shared>>,
    app: Arc<Mutex<Option<AppHandle>>>,
    last_progress: Arc<Mutex<Option<Instant>>>,
}

impl Reporter {
    pub fn set_app(&self, app: AppHandle) {
        *self.app.lock().unwrap() = Some(app);
    }

    pub fn emit<S: Serialize + Clone>(&self, event: &str, payload: S) {
        if let Some(app) = self.app.lock().unwrap().as_ref() {
            let _ = app.emit(event, payload);
        }
    }

    pub fn log(&self, line: impl Into<String>) {
        let line = line.into();
        {
            let mut s = self.shared.lock().unwrap();
            s.log.push(line.clone());
            if s.log.len() > 5000 {
                s.log.drain(0..1000);
            }
        }
        self.emit("log", line);
    }

    /// Postęp pobierania; zdarzenia są ograniczane do ~15 na sekundę.
    pub fn progress(&self, label: &str, frac: f32) {
        let mut last = self.last_progress.lock().unwrap();
        let now = Instant::now();
        let due = last.map_or(true, |t| now.duration_since(t) > Duration::from_millis(66));
        if due || frac >= 1.0 {
            *last = Some(now);
            drop(last);
            self.emit("progress", json!({ "label": label, "frac": frac.clamp(0.0, 1.0) }));
        }
    }

    pub fn clear_progress(&self) {
        self.emit("progress", serde_json::Value::Null);
    }

    pub fn with<R>(&self, f: impl FnOnce(&mut Shared) -> R) -> R {
        f(&mut self.shared.lock().unwrap())
    }

    /// Wysyła do UI aktualny stan (konto, zajętość, uruchomiona gra).
    pub fn status_changed(&self) {
        let status = self.with(|s| {
            json!({
                "account": s.account.as_ref().map(|a| json!({ "name": a.name, "uuid": a.uuid })),
                "busy": s.busy,
                "running": s.running,
            })
        });
        self.emit("status", status);
    }
}
