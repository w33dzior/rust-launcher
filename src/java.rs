use std::path::{Path, PathBuf};

use anyhow::{anyhow, Result};
use reqwest::Client;

use crate::download::{download_all, get_json, Job};
use crate::report::Reporter;

const ALL_RUNTIMES: &str =
    "https://launchermeta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json";

/// Pobiera (jeśli trzeba) oficjalną Javę od Mojang dla danego komponentu,
/// np. "java-runtime-delta" (Java 21) albo "jre-legacy" (Java 8).
pub async fn ensure_java(client: &Client, root: &Path, component: &str, rep: &Reporter) -> Result<PathBuf> {
    let dir = root.join("runtime").join(component);
    let exe = dir.join("bin").join("javaw.exe");

    let all = get_json(client, ALL_RUNTIMES).await?;
    let manifest_url = all["windows-x64"][component][0]["manifest"]["url"]
        .as_str()
        .ok_or_else(|| anyhow!("Mojang nie udostępnia Javy '{component}' dla Windows x64"))?;
    let manifest = get_json(client, manifest_url).await?;
    let files = manifest["files"]
        .as_object()
        .ok_or_else(|| anyhow!("Nieprawidłowy manifest Javy"))?;

    let mut jobs = Vec::new();
    for (name, f) in files {
        match f["type"].as_str() {
            Some("directory") => std::fs::create_dir_all(dir.join(name))?,
            Some("file") => {
                let raw = &f["downloads"]["raw"];
                if let Some(url) = raw["url"].as_str() {
                    jobs.push(Job {
                        url: url.to_string(),
                        path: dir.join(name),
                        sha1: raw["sha1"].as_str().map(String::from),
                        size: raw["size"].as_u64(),
                    });
                }
            }
            _ => {}
        }
    }
    download_all(client, jobs, rep, &format!("Java ({component})")).await?;

    if !exe.exists() {
        return Err(anyhow!("Brak {} po pobraniu Javy", exe.display()));
    }
    Ok(exe)
}
