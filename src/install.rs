use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use reqwest::Client;
use serde::Deserialize;

use crate::download::{download_all, Job};
use crate::report::Reporter;
use crate::versions::{maven_path, rules_allow, VersionJson};

const RESOURCES_URL: &str = "https://resources.download.minecraft.net";

pub struct Prepared {
    pub classpath: Vec<PathBuf>,
    pub natives_dir: PathBuf,
    pub assets_root: PathBuf,
    /// Dla starych wersji: katalog "virtual/legacy" lub "resources"
    pub game_assets: PathBuf,
}

#[derive(Deserialize)]
struct AssetIndex {
    objects: HashMap<String, AssetObject>,
    #[serde(default, rename = "virtual")]
    is_virtual: bool,
    #[serde(default)]
    map_to_resources: bool,
}

#[derive(Deserialize)]
struct AssetObject {
    hash: String,
    size: u64,
}

/// Pobiera wszystko, czego wersja potrzebuje: jar klienta, biblioteki, natywne, assety.
pub async fn prepare(client: &Client, root: &Path, game_dir: &Path, v: &VersionJson, rep: &Reporter) -> Result<Prepared> {
    let version_dir = root.join("versions").join(&v.id);
    let libs_dir = root.join("libraries");
    let assets_root = root.join("assets");

    let mut jobs = Vec::new();
    let mut classpath = Vec::new();
    let mut seen = HashSet::new();
    let mut native_jars = Vec::new();

    // Biblioteki
    for lib in &v.libraries {
        if let Some(rules) = &lib.rules {
            if !rules_allow(rules) {
                continue;
            }
        }
        let downloads = lib.downloads.as_ref();

        if let Some(art) = downloads.and_then(|d| d.artifact.as_ref()) {
            let rel = art.path.clone().unwrap_or_else(|| maven_path(&lib.name));
            let path = libs_dir.join(&rel);
            jobs.push(Job { url: art.url.clone(), path: path.clone(), sha1: Some(art.sha1.clone()), size: Some(art.size) });
            // Nowe wersje (1.19+): natywne jako osobne biblioteki z klasyfikatorem
            if lib.name.ends_with(":natives-windows") {
                native_jars.push(path.clone());
            }
            if seen.insert(path.clone()) {
                classpath.push(path);
            }
        } else if let (None, Some(base)) = (downloads, &lib.url) {
            // Biblioteka z repozytorium Maven (np. Fabric)
            let rel = maven_path(&lib.name);
            let path = libs_dir.join(&rel);
            jobs.push(Job {
                url: format!("{}/{}", base.trim_end_matches('/'), rel),
                path: path.clone(),
                sha1: lib.sha1.clone(),
                size: lib.size,
            });
            if seen.insert(path.clone()) {
                classpath.push(path);
            }
        }

        // Stare wersje: natywne w "classifiers"
        if let Some(classifier) = lib.natives.as_ref().and_then(|n| n.get("windows")) {
            let classifier = classifier.replace("${arch}", "64");
            if let Some(art) = downloads
                .and_then(|d| d.classifiers.as_ref())
                .and_then(|c| c.get(&classifier))
            {
                let rel = art.path.clone().unwrap_or_else(|| maven_path(&format!("{}:{}", lib.name, classifier)));
                let path = libs_dir.join(rel);
                jobs.push(Job { url: art.url.clone(), path: path.clone(), sha1: Some(art.sha1.clone()), size: Some(art.size) });
                native_jars.push(path);
            }
        }
    }

    // Jar klienta
    let client_jar = version_dir.join(format!("{}.jar", v.id));
    let c = &v.downloads.client;
    jobs.push(Job { url: c.url.clone(), path: client_jar.clone(), sha1: Some(c.sha1.clone()), size: Some(c.size) });
    classpath.push(client_jar);

    download_all(client, jobs, rep, "Biblioteki").await?;

    // Indeks assetów
    let ai = &v.asset_index;
    let index_path = assets_root.join("indexes").join(format!("{}.json", ai.id));
    download_all(
        client,
        vec![Job { url: ai.url.clone(), path: index_path.clone(), sha1: Some(ai.sha1.clone()), size: Some(ai.size) }],
        rep,
        "Indeks assetów",
    )
    .await?;
    let index: AssetIndex = serde_json::from_str(&std::fs::read_to_string(&index_path)?)
        .context("Nieprawidłowy indeks assetów")?;

    let object_path = |hash: &str| assets_root.join("objects").join(&hash[..2]).join(hash);
    let asset_jobs = index
        .objects
        .values()
        .map(|o| Job {
            url: format!("{RESOURCES_URL}/{}/{}", &o.hash[..2], o.hash),
            path: object_path(&o.hash),
            sha1: Some(o.hash.clone()),
            size: Some(o.size),
        })
        .collect();
    download_all(client, asset_jobs, rep, "Assety").await?;

    // Bardzo stare wersje oczekują assetów pod prawdziwymi nazwami
    let mut game_assets = assets_root.clone();
    if index.is_virtual || index.map_to_resources {
        let target = if index.map_to_resources {
            game_dir.join("resources")
        } else {
            assets_root.join("virtual").join("legacy")
        };
        for (name, o) in &index.objects {
            let dst = target.join(name);
            if !dst.exists() {
                if let Some(parent) = dst.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::copy(object_path(&o.hash), &dst)?;
            }
        }
        game_assets = target;
    }

    // Rozpakowanie bibliotek natywnych (.dll)
    let natives_dir = version_dir.join("natives");
    let _ = std::fs::remove_dir_all(&natives_dir);
    std::fs::create_dir_all(&natives_dir)?;
    for jar in &native_jars {
        extract_dlls(jar, &natives_dir).with_context(|| format!("Rozpakowywanie {}", jar.display()))?;
    }

    rep.clear_progress();
    Ok(Prepared { classpath, natives_dir, assets_root, game_assets })
}

fn extract_dlls(jar: &Path, out: &Path) -> Result<()> {
    let file = std::fs::File::open(jar)?;
    let mut zip = zip::ZipArchive::new(file)?;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        if entry.is_dir() || !entry.name().to_ascii_lowercase().ends_with(".dll") {
            continue;
        }
        let Some(file_name) = entry.enclosed_name().and_then(|p| p.file_name().map(|f| f.to_owned())) else {
            continue;
        };
        let mut dst = std::fs::File::create(out.join(file_name))?;
        std::io::copy(&mut entry, &mut dst)?;
    }
    Ok(())
}
