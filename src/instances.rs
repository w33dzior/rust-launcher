//! Instancje: osobne „gry” (wersja + loader) z własnym folderem, modami i światami.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{anyhow, Context, Result};
use base64::Engine;
use serde::{Deserialize, Serialize};

use crate::config;

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Instance {
    pub id: String,
    pub name: String,
    pub mc_version: String,
    /// "vanilla" albo "fabric"
    pub loader: String,
    pub loader_version: Option<String>,
    pub created: u64,
    pub last_played: Option<u64>,
    pub playtime_secs: u64,
    pub sessions: u32,
    /// Własny przydział RAM (MB); brak = ustawienie globalne
    pub ram_mb: Option<u32>,
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

pub fn base_dir() -> PathBuf {
    config::root().join("instances")
}

pub fn dir(id: &str) -> PathBuf {
    base_dir().join(id)
}

fn file(id: &str) -> PathBuf {
    dir(id).join("instance.json")
}

fn valid_id(id: &str) -> Result<()> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err(anyhow!("Nieprawidłowy identyfikator instancji"));
    }
    Ok(())
}

pub fn list() -> Vec<Instance> {
    let mut out: Vec<Instance> = std::fs::read_dir(base_dir())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let text = std::fs::read_to_string(e.path().join("instance.json")).ok()?;
            serde_json::from_str(&text).ok()
        })
        .collect();
    out.sort_by(|a, b| {
        b.last_played
            .unwrap_or(0)
            .cmp(&a.last_played.unwrap_or(0))
            .then(b.created.cmp(&a.created))
    });
    out
}

pub fn get(id: &str) -> Result<Instance> {
    valid_id(id)?;
    let text = std::fs::read_to_string(file(id)).with_context(|| format!("Nie ma instancji {id}"))?;
    Ok(serde_json::from_str(&text)?)
}

pub fn save(inst: &Instance) -> Result<()> {
    valid_id(&inst.id)?;
    std::fs::create_dir_all(dir(&inst.id))?;
    std::fs::write(file(&inst.id), serde_json::to_string_pretty(inst)?)?;
    Ok(())
}

/// „Mój świat 1.21!” -> „moj-swiat-1-21”
pub fn slugify(name: &str) -> String {
    let mut out = String::new();
    for c in name.to_lowercase().chars() {
        let c = match c {
            'ą' => 'a',
            'ć' => 'c',
            'ę' => 'e',
            'ł' => 'l',
            'ń' => 'n',
            'ó' => 'o',
            'ś' => 's',
            'ź' | 'ż' => 'z',
            c => c,
        };
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let out = out.trim_matches('-').chars().take(40).collect::<String>();
    if out.is_empty() { "instancja".into() } else { out }
}

/// Jednorazowo: folder gry z wersji 0.1–0.2 (`minecraft\`) staje się instancją „Moja gra”,
/// żeby światy i ustawienia nie zginęły po aktualizacji.
pub fn migrate_legacy(last_version: Option<&str>) -> Option<Instance> {
    let old = config::root().join("minecraft");
    let has_content = std::fs::read_dir(&old).map(|mut d| d.next().is_some()).unwrap_or(false);
    if !has_content || !list().is_empty() {
        return None;
    }
    let inst = create("Moja gra", last_version.unwrap_or("1.21.11"), "vanilla", None).ok()?;
    // create() założył pusty folder z instance.json – przenosimy stary folder na jego miejsce
    let target = dir(&inst.id);
    std::fs::remove_dir_all(&target).ok()?;
    if std::fs::rename(&old, &target).is_err() {
        std::fs::create_dir_all(&target).ok()?;
    }
    save(&inst).ok()?;
    Some(inst)
}

pub fn create(name: &str, mc_version: &str, loader: &str, loader_version: Option<String>) -> Result<Instance> {
    let name = name.trim();
    let name = if name.is_empty() { mc_version } else { name };
    let base = slugify(name);
    let mut id = base.clone();
    let mut n = 2;
    while dir(&id).exists() {
        id = format!("{base}-{n}");
        n += 1;
    }
    let inst = Instance {
        id,
        name: name.to_string(),
        mc_version: mc_version.to_string(),
        loader: loader.to_string(),
        loader_version,
        created: now(),
        ..Default::default()
    };
    save(&inst)?;
    Ok(inst)
}

/// Przenosi instancję do folderu „usuniete” (da się ją odzyskać ręcznie).
pub fn remove(id: &str) -> Result<PathBuf> {
    valid_id(id)?;
    let trash = config::root().join("usuniete");
    std::fs::create_dir_all(&trash)?;
    let target = trash.join(format!("{id}-{}", now()));
    std::fs::rename(dir(id), &target)?;
    Ok(target)
}

/// Jedna sesja gry – historia do statystyk (`sessions.jsonl`, jedna linia na sesję).
#[derive(Serialize, Deserialize, Clone)]
pub struct Session {
    pub instance: String,
    pub start: u64,
    pub end: u64,
}

fn sessions_file() -> PathBuf {
    config::root().join("sessions.jsonl")
}

pub fn record_session(id: &str, started: u64) {
    let end = now();
    if let Ok(mut inst) = get(id) {
        inst.playtime_secs += end.saturating_sub(started);
        inst.sessions += 1;
        let _ = save(&inst);
    }
    let line = serde_json::to_string(&Session { instance: id.to_string(), start: started, end }).unwrap_or_default();
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(sessions_file()) {
        let _ = writeln!(f, "{line}");
    }
}

/// Cała historia sesji (pomija uszkodzone linie).
pub fn sessions() -> Vec<Session> {
    std::fs::read_to_string(sessions_file())
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

pub fn mark_played(id: &str) {
    if let Ok(mut inst) = get(id) {
        inst.last_played = Some(now());
        let _ = save(&inst);
    }
}

/// Najnowszy zrzut ekranu z gry jako data URL (tło karty), jeśli jest.
pub fn cover(id: &str) -> Option<String> {
    valid_id(id).ok()?;
    let newest = std::fs::read_dir(dir(id).join("screenshots"))
        .ok()?
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("png")))
        .max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok())?;
    let bytes = std::fs::read(newest.path()).ok()?;
    Some(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs() {
        assert_eq!(slugify("Mój świat 1.21!"), "moj-swiat-1-21");
        assert_eq!(slugify("   "), "instancja");
        assert_eq!(slugify("Fabric + Sodium"), "fabric-sodium");
        assert!(valid_id("../x").is_err());
    }
}
