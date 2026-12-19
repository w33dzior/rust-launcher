//! Komendy wywoływane z interfejsu (window.__TAURI__.core.invoke).

use std::sync::Mutex;

use base64::Engine;
use reqwest::Client;
use serde_json::{json, Value};
use tauri::async_runtime::JoinHandle;
use tauri::State;

use crate::auth;
use crate::config::{self, Config};
use crate::fabric;
use crate::instances::{self, Instance};
use crate::launch;
use crate::modrinth;
use crate::report::Reporter;
use crate::versions;

pub struct AppState {
    pub rep: Reporter,
    pub http: Client,
    login: Mutex<Option<JoinHandle<()>>>,
}

impl AppState {
    pub fn new() -> Self {
        let rep = Reporter::default();
        rep.with(|s| s.account = config::load_json("account.json"));
        if let Some(inst) = instances::migrate_legacy(settings().last_version.as_deref()) {
            rep.log(format!("Przeniesiono grę z poprzedniej wersji launchera do instancji „{}”", inst.name));
        }
        Self {
            rep,
            http: Client::builder()
                .user_agent(concat!("rust-launcher/", env!("CARGO_PKG_VERSION")))
                .build()
                .expect("http"),
            login: Mutex::new(None),
        }
    }
}

type R<T> = Result<T, String>;

fn e(err: anyhow::Error) -> String {
    format!("{err:#}")
}

fn settings() -> Config {
    config::load_json("config.json").unwrap_or_default()
}

#[tauri::command]
pub fn get_status(st: State<'_, AppState>) -> Value {
    st.rep.with(|s| {
        json!({
            "account": s.account.as_ref().map(|a| json!({ "name": a.name, "uuid": a.uuid })),
            "busy": s.busy,
            "running": s.running,
            "version": env!("CARGO_PKG_VERSION"),
        })
    })
}

#[tauri::command]
pub fn get_settings() -> Config {
    settings()
}

#[tauri::command]
pub fn save_settings(settings: Config) {
    config::save_json("config.json", &settings);
}

#[tauri::command]
pub async fn list_versions(st: State<'_, AppState>, snapshots: bool) -> R<Value> {
    let cached = st.rep.with(|s| s.manifest.clone());
    let m = match cached {
        Some(m) => m,
        None => {
            let m = versions::fetch_manifest(&st.http).await.map_err(e)?;
            st.rep.with(|s| s.manifest = Some(m.clone()));
            m
        }
    };
    let list: Vec<Value> = m
        .versions
        .iter()
        .filter(|v| v.kind == "release" || (snapshots && v.kind == "snapshot"))
        .map(|v| json!({ "id": v.id, "kind": v.kind }))
        .collect();
    Ok(json!({ "latest": m.latest.release, "versions": list }))
}

#[tauri::command]
pub fn list_instances() -> Vec<Instance> {
    instances::list()
}

#[tauri::command]
pub fn get_sessions() -> Vec<instances::Session> {
    instances::sessions()
}

#[tauri::command]
pub fn instance_cover(id: String) -> Option<String> {
    instances::cover(&id)
}

#[tauri::command]
pub async fn create_instance(st: State<'_, AppState>, name: String, mc_version: String, loader: String) -> R<Instance> {
    let loader_version = match loader.as_str() {
        "fabric" => Some(fabric::latest_loader(&st.http, &mc_version).await.map_err(e)?),
        "vanilla" => None,
        other => return Err(format!("Nieznany loader: {other}")),
    };
    let inst = instances::create(&name, &mc_version, &loader, loader_version).map_err(e)?;
    st.rep.log(format!("Utworzono instancję {} ({} {})", inst.name, inst.mc_version, inst.loader));
    Ok(inst)
}

#[tauri::command]
pub fn update_instance(id: String, name: String, ram_mb: Option<u32>) -> R<Instance> {
    let mut inst = instances::get(&id).map_err(e)?;
    let name = name.trim();
    if !name.is_empty() {
        inst.name = name.to_string();
    }
    inst.ram_mb = ram_mb.map(|r| r.clamp(1024, 32768));
    instances::save(&inst).map_err(e)?;
    Ok(inst)
}

#[tauri::command]
pub fn delete_instance(st: State<'_, AppState>, id: String) -> R<String> {
    if st.rep.with(|s| s.running.as_deref() == Some(id.as_str())) {
        return Err("Najpierw zamknij grę w tej instancji".into());
    }
    let moved = instances::remove(&id).map_err(e)?;
    Ok(moved.display().to_string())
}

#[tauri::command]
pub fn open_folder(id: Option<String>) -> R<()> {
    let dir = match id {
        Some(id) => {
            instances::get(&id).map_err(e)?;
            instances::dir(&id)
        }
        None => config::root(),
    };
    std::fs::create_dir_all(&dir).map_err(|x| x.to_string())?;
    open::that(dir).map_err(|x| x.to_string())
}

#[tauri::command]
pub fn open_url(url: String) -> R<()> {
    if !url.starts_with("https://") {
        return Err("Dozwolone są tylko adresy https".into());
    }
    open::that(url).map_err(|x| x.to_string())
}

#[tauri::command]
pub fn get_log(st: State<'_, AppState>) -> Vec<String> {
    st.rep.with(|s| s.log.clone())
}

#[tauri::command]
pub fn launch(st: State<'_, AppState>, id: String) -> R<()> {
    let inst = instances::get(&id).map_err(e)?;
    let ok = st.rep.with(|s| {
        if s.busy || s.running.is_some() || s.account.is_none() {
            false
        } else {
            s.busy = true;
            true
        }
    });
    if !ok {
        return Err("Nie można teraz uruchomić gry".into());
    }
    st.rep.status_changed();
    let (http, rep) = (st.http.clone(), st.rep.clone());
    tauri::async_runtime::spawn(async move {
        if let Err(err) = launch::play(http, inst, settings(), rep.clone()).await {
            let msg = format!("{err:#}");
            rep.log(format!("BŁĄD: {msg}"));
            rep.emit("error", msg);
        }
        rep.clear_progress();
        rep.with(|s| s.busy = false);
        rep.status_changed();
    });
    Ok(())
}

#[tauri::command]
pub fn login(st: State<'_, AppState>) -> R<()> {
    if st.rep.with(|s| std::mem::replace(&mut s.busy, true)) {
        return Err("Trwa inna operacja".into());
    }
    st.rep.status_changed();
    let (http, rep) = (st.http.clone(), st.rep.clone());
    let client_id = settings().client_id();
    let handle = tauri::async_runtime::spawn(async move {
        let result = async {
            let dc = auth::device_code(&http, &client_id).await?;
            rep.emit("device", json!({ "uri": dc.verification_uri, "code": dc.user_code }));
            let _ = open::that(&dc.verification_uri);
            let ms = auth::poll_token(&http, &client_id, &dc).await?;
            rep.emit("device", Value::Null);
            rep.log("Zalogowano w Microsoft, łączę z Minecraftem…");
            auth::minecraft_login(&http, ms).await
        }
        .await;
        rep.emit("device", Value::Null);
        match result {
            Ok(acc) => {
                config::save_json("account.json", &acc);
                rep.log(format!("Zalogowano jako {}", acc.name));
                rep.with(|s| s.account = Some(acc));
            }
            Err(err) => {
                let msg = format!("{err:#}");
                rep.log(format!("BŁĄD logowania: {msg}"));
                rep.emit("error", msg);
            }
        }
        rep.with(|s| s.busy = false);
        rep.status_changed();
    });
    *st.login.lock().unwrap() = Some(handle);
    Ok(())
}

#[tauri::command]
pub fn cancel_login(st: State<'_, AppState>) {
    if let Some(h) = st.login.lock().unwrap().take() {
        h.abort();
    }
    st.rep.emit("device", Value::Null);
    st.rep.with(|s| s.busy = false);
    st.rep.log("Logowanie anulowane.");
    st.rep.status_changed();
}

#[tauri::command]
pub fn logout(st: State<'_, AppState>) {
    config::remove_file("account.json");
    st.rep.with(|s| s.account = None);
    st.rep.log("Wylogowano.");
    st.rep.status_changed();
}

// ---------- Mody (Modrinth) ----------

#[tauri::command]
pub async fn search_mods(
    st: State<'_, AppState>,
    id: String,
    query: String,
    category: Option<String>,
    sort: String,
    offset: u32,
) -> R<Value> {
    let inst = instances::get(&id).map_err(e)?;
    let mut res = modrinth::search(&st.http, &query, &inst.mc_version, category.as_deref(), &sort, offset)
        .await
        .map_err(e)?;
    res["installed"] = json!(modrinth::installed_ids(&id));
    Ok(res)
}

#[tauri::command]
pub async fn install_mod(st: State<'_, AppState>, id: String, project_id: String) -> R<Vec<String>> {
    let inst = instances::get(&id).map_err(e)?;
    if st.rep.with(|s| s.running.as_deref() == Some(id.as_str())) {
        return Err("Zamknij grę, zanim zmienisz mody".into());
    }
    let result = modrinth::install(&st.http, &inst, &project_id, &st.rep).await;
    st.rep.clear_progress();
    let titles = result.map_err(e)?;
    st.rep.log(format!("Zainstalowano w „{}”: {}", inst.name, titles.join(", ")));
    Ok(titles)
}

#[tauri::command]
pub fn list_mods(id: String) -> R<Vec<modrinth::ModFile>> {
    instances::get(&id).map_err(e)?;
    Ok(modrinth::list(&id))
}

#[tauri::command]
pub fn set_mod_enabled(st: State<'_, AppState>, id: String, filename: String, enabled: bool) -> R<()> {
    if st.rep.with(|s| s.running.as_deref() == Some(id.as_str())) {
        return Err("Zamknij grę, zanim zmienisz mody".into());
    }
    instances::get(&id).map_err(e)?;
    modrinth::set_enabled(&id, &filename, enabled).map_err(e)
}

#[tauri::command]
pub fn remove_mod(st: State<'_, AppState>, id: String, filename: String) -> R<()> {
    if st.rep.with(|s| s.running.as_deref() == Some(id.as_str())) {
        return Err("Zamknij grę, zanim zmienisz mody".into());
    }
    instances::get(&id).map_err(e)?;
    modrinth::remove(&id, &filename).map_err(e)
}

/// Adres skina gracza z oficjalnego serwera sesji Mojang (do awatara z głową).
#[tauri::command]
pub async fn skin_url(st: State<'_, AppState>, uuid: String) -> R<Option<String>> {
    if !uuid.chars().all(|c| c.is_ascii_hexdigit()) {
        return Ok(None);
    }
    let url = format!("https://sessionserver.mojang.com/session/minecraft/profile/{uuid}");
    let Ok(profile) = crate::download::get_json(&st.http, &url).await else {
        return Ok(None);
    };
    let Some(b64) = profile["properties"][0]["value"].as_str() else {
        return Ok(None);
    };
    let Ok(raw) = base64::engine::general_purpose::STANDARD.decode(b64) else {
        return Ok(None);
    };
    let tex: Value = serde_json::from_slice(&raw).unwrap_or_default();
    Ok(tex["textures"]["SKIN"]["url"].as_str().map(|u| u.replace("http://", "https://")))
}
