//! Mody z Modrinth (https://docs.modrinth.com/api/): wyszukiwanie, instalacja z zależnościami
//! do folderu `mods` instancji, lista zainstalowanych, wyłączanie i usuwanie.

use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;

use anyhow::{anyhow, bail, Result};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::download::{download_all, get_json, Job};
use crate::instances::{self, Instance};
use crate::report::Reporter;

const API: &str = "https://api.modrinth.com/v2";

/// Co launcher wie o modzie zainstalowanym z Modrinth (zapisane w `mods.json` instancji).
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Installed {
    pub project_id: String,
    pub version_id: String,
    pub version_number: String,
    pub filename: String,
    pub title: String,
    pub icon_url: Option<String>,
    /// true = doinstalowany jako zależność innego moda
    #[serde(default)]
    pub dependency: bool,
}

/// Pozycja na liście modów instancji (także pliki dodane ręcznie).
#[derive(Serialize)]
pub struct ModFile {
    pub filename: String,
    pub enabled: bool,
    pub title: String,
    pub project_id: Option<String>,
    pub version_number: Option<String>,
    pub icon_url: Option<String>,
    pub dependency: bool,
}

fn mods_dir(id: &str) -> PathBuf {
    instances::dir(id).join("mods")
}

fn index_path(id: &str) -> PathBuf {
    instances::dir(id).join("mods.json")
}

fn load_index(id: &str) -> BTreeMap<String, Installed> {
    std::fs::read_to_string(index_path(id))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn save_index(id: &str, idx: &BTreeMap<String, Installed>) -> Result<()> {
    std::fs::write(index_path(id), serde_json::to_string_pretty(idx)?)?;
    Ok(())
}

fn require_fabric(inst: &Instance) -> Result<()> {
    if inst.loader != "fabric" {
        bail!("Mody działają tylko w instancjach z Fabric. Utwórz nową instancję i wybierz „Fabric”.");
    }
    Ok(())
}

fn q(v: &impl Serialize) -> String {
    serde_json::to_string(v).unwrap_or_default()
}

/// Wyszukiwanie modów zgodnych z wersją gry instancji i Fabric.
pub async fn search(
    client: &Client,
    query: &str,
    mc_version: &str,
    category: Option<&str>,
    sort: &str,
    offset: u32,
) -> Result<Value> {
    let mut facets = vec![
        vec!["project_type:mod".to_string()],
        vec!["categories:fabric".to_string()],
        vec![format!("versions:{mc_version}")],
    ];
    if let Some(c) = category.filter(|c| !c.is_empty()) {
        facets.push(vec![format!("categories:{c}")]);
    }
    let index = match sort {
        "downloads" | "follows" | "newest" | "updated" => sort,
        _ => "relevance",
    };
    let resp = client
        .get(format!("{API}/search"))
        .query(&[
            ("query", query.to_string()),
            ("facets", q(&facets)),
            ("index", index.to_string()),
            ("offset", offset.to_string()),
            ("limit", "24".to_string()),
        ])
        .send()
        .await?
        .error_for_status()?
        .json::<Value>()
        .await?;
    Ok(resp)
}

/// Najnowsza wersja projektu dla danej wersji gry i Fabric (wydania przed betami).
async fn best_version(client: &Client, project: &str, mc_version: &str) -> Result<Value> {
    let versions: Vec<Value> = client
        .get(format!("{API}/project/{project}/version"))
        .query(&[("loaders", q(&["fabric"])), ("game_versions", q(&[mc_version]))])
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    versions
        .iter()
        .find(|v| v["version_type"] == "release")
        .or_else(|| versions.first())
        .cloned()
        .ok_or_else(|| anyhow!("Ten mod nie ma wersji dla Minecrafta {mc_version} z Fabric"))
}

/// Instaluje mod (i wymagane zależności, których jeszcze nie ma) do instancji.
/// Zwraca tytuły zainstalowanych projektów.
pub async fn install(client: &Client, inst: &Instance, project_id: &str, rep: &Reporter) -> Result<Vec<String>> {
    require_fabric(inst)?;
    let mut idx = load_index(&inst.id);
    let mut queue = vec![(project_id.to_string(), false)];
    let mut seen: HashSet<String> = HashSet::new();
    let mut plan: Vec<(Value, bool)> = Vec::new();

    while let Some((pid, as_dep)) = queue.pop() {
        if !seen.insert(pid.clone()) {
            continue;
        }
        // Zależność już zainstalowana – nie ruszamy jej
        if as_dep && idx.contains_key(&pid) {
            continue;
        }
        let version = best_version(client, &pid, &inst.mc_version).await?;
        for dep in version["dependencies"].as_array().into_iter().flatten() {
            if dep["dependency_type"] != "required" {
                continue;
            }
            let dep_project = match dep["project_id"].as_str() {
                Some(p) => p.to_string(),
                None => match dep["version_id"].as_str() {
                    Some(v) => get_json(client, &format!("{API}/version/{v}")).await?["project_id"]
                        .as_str()
                        .unwrap_or_default()
                        .to_string(),
                    None => continue,
                },
            };
            if !dep_project.is_empty() {
                queue.push((dep_project, true));
            }
        }
        plan.push((version, as_dep));
    }

    // Tytuły i ikony wszystkich projektów jednym zapytaniem
    let ids: Vec<String> = plan.iter().filter_map(|(v, _)| v["project_id"].as_str().map(String::from)).collect();
    let projects: Vec<Value> = client
        .get(format!("{API}/projects"))
        .query(&[("ids", q(&ids))])
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let meta = |pid: &str| projects.iter().find(|p| p["id"] == pid).cloned().unwrap_or(json!({}));

    let dir = mods_dir(&inst.id);
    std::fs::create_dir_all(&dir)?;
    let mut jobs = Vec::new();
    let mut records = Vec::new();
    for (version, as_dep) in &plan {
        let files = version["files"].as_array().cloned().unwrap_or_default();
        let file = files
            .iter()
            .find(|f| f["primary"] == true)
            .or_else(|| files.first())
            .ok_or_else(|| anyhow!("Wersja moda nie ma pliku do pobrania"))?;
        let filename = file["filename"].as_str().unwrap_or_default().to_string();
        if filename.is_empty() || filename.contains(['/', '\\']) || !filename.ends_with(".jar") {
            bail!("Nieprawidłowa nazwa pliku moda: {filename}");
        }
        let pid = version["project_id"].as_str().unwrap_or_default().to_string();
        let m = meta(&pid);
        jobs.push(Job {
            url: file["url"].as_str().unwrap_or_default().to_string(),
            path: dir.join(&filename),
            sha1: file["hashes"]["sha1"].as_str().map(String::from),
            size: file["size"].as_u64(),
        });
        records.push(Installed {
            project_id: pid,
            version_id: version["id"].as_str().unwrap_or_default().to_string(),
            version_number: version["version_number"].as_str().unwrap_or_default().to_string(),
            filename,
            title: m["title"].as_str().unwrap_or("Mod").to_string(),
            icon_url: m["icon_url"].as_str().map(String::from),
            // Mod wybrany ręcznie zostaje „głównym”, nawet jeśli wcześniej był zależnością
            dependency: *as_dep && idx.get(version["project_id"].as_str().unwrap_or_default()).map_or(true, |i| i.dependency),
        });
    }

    download_all(client, jobs, rep, "Mody").await?;

    let mut titles = Vec::new();
    for rec in records {
        // Stara wersja tego samego moda znika (włączona lub wyłączona)
        if let Some(old) = idx.get(&rec.project_id) {
            if old.filename != rec.filename {
                let _ = std::fs::remove_file(dir.join(&old.filename));
                let _ = std::fs::remove_file(dir.join(format!("{}.disabled", old.filename)));
            }
        }
        let _ = std::fs::remove_file(dir.join(format!("{}.disabled", rec.filename)));
        titles.push(rec.title.clone());
        idx.insert(rec.project_id.clone(), rec);
    }
    save_index(&inst.id, &idx)?;
    Ok(titles)
}

/// Mody w folderze `mods` instancji: z Modrinth i dodane ręcznie.
pub fn list(id: &str) -> Vec<ModFile> {
    let idx = load_index(id);
    let mut out: Vec<ModFile> = std::fs::read_dir(mods_dir(id))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let (base, enabled) = if let Some(b) = name.strip_suffix(".disabled") {
                (b.to_string(), false)
            } else {
                (name.clone(), true)
            };
            if !base.ends_with(".jar") {
                return None;
            }
            let rec = idx.values().find(|r| r.filename == base);
            Some(ModFile {
                filename: name,
                enabled,
                title: rec.map(|r| r.title.clone()).unwrap_or_else(|| base.trim_end_matches(".jar").to_string()),
                project_id: rec.map(|r| r.project_id.clone()),
                version_number: rec.map(|r| r.version_number.clone()),
                icon_url: rec.and_then(|r| r.icon_url.clone()),
                dependency: rec.is_some_and(|r| r.dependency),
            })
        })
        .collect();
    out.sort_by(|a, b| a.dependency.cmp(&b.dependency).then(a.title.to_lowercase().cmp(&b.title.to_lowercase())));
    out
}

/// ID projektów Modrinth zainstalowanych w instancji (do oznaczania wyników wyszukiwania).
pub fn installed_ids(id: &str) -> Vec<String> {
    let files: HashSet<String> = list(id).into_iter().map(|m| m.filename.trim_end_matches(".disabled").to_string()).collect();
    load_index(id)
        .into_values()
        .filter(|r| files.contains(&r.filename))
        .map(|r| r.project_id)
        .collect()
}

fn checked_file(id: &str, filename: &str) -> Result<PathBuf> {
    if filename.is_empty() || filename.contains(['/', '\\']) || filename.starts_with('.') {
        bail!("Nieprawidłowa nazwa pliku");
    }
    let path = mods_dir(id).join(filename);
    if !path.is_file() {
        bail!("Nie ma takiego pliku: {filename}");
    }
    Ok(path)
}

/// Włącza/wyłącza mod przez dopisanie lub zdjęcie końcówki `.disabled`.
pub fn set_enabled(id: &str, filename: &str, enabled: bool) -> Result<()> {
    let path = checked_file(id, filename)?;
    let target = match (filename.strip_suffix(".disabled"), enabled) {
        (Some(base), true) => mods_dir(id).join(base),
        (None, false) => mods_dir(id).join(format!("{filename}.disabled")),
        _ => return Ok(()),
    };
    std::fs::rename(path, target)?;
    Ok(())
}

/// Usuwa mod: plik trafia do `mods-usuniete` w folderze instancji.
pub fn remove(id: &str, filename: &str) -> Result<()> {
    let path = checked_file(id, filename)?;
    let trash = instances::dir(id).join("mods-usuniete");
    std::fs::create_dir_all(&trash)?;
    std::fs::rename(&path, trash.join(filename))?;
    let base = filename.trim_end_matches(".disabled");
    let mut idx = load_index(id);
    idx.retain(|_, r| r.filename != base);
    save_index(id, &idx)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Szuka Sodium i instaluje go (z zależnościami) do tymczasowej instancji Fabric.
    #[tokio::test(flavor = "multi_thread")]
    #[ignore]
    async fn search_and_install() {
        let client = Client::builder().user_agent("rust-launcher-test").build().unwrap();
        let rep = Reporter::default();
        let res = search(&client, "sodium", "1.21.11", None, "relevance", 0).await.unwrap();
        let hits = res["hits"].as_array().unwrap();
        println!("wyniki: {} / {}", hits.len(), res["total_hits"]);
        assert!(hits.iter().any(|h| h["slug"] == "sodium"));

        let inst = instances::create("test-mody", "1.21.11", "fabric", Some("x".into())).unwrap();
        // Modrinth: Mod Menu wymaga Fabric API – sprawdzamy instalację zależności
        let titles = install(&client, &inst, "modmenu", &rep).await.unwrap();
        println!("zainstalowano: {titles:?}");
        let mods = list(&inst.id);
        for m in &mods {
            println!("  {} ({:?}) zależność={}", m.filename, m.version_number, m.dependency);
        }
        assert!(mods.len() >= 2, "brak zależności");
        assert!(mods.iter().any(|m| m.dependency));

        let f = mods[0].filename.clone();
        set_enabled(&inst.id, &f, false).unwrap();
        assert!(list(&inst.id).iter().any(|m| !m.enabled));
        remove(&inst.id, &format!("{f}.disabled")).unwrap();
        assert_eq!(list(&inst.id).len(), mods.len() - 1);
        std::fs::remove_dir_all(instances::dir(&inst.id)).unwrap();
    }
}
