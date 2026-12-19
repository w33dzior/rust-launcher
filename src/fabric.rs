//! Fabric: loader modów. Profil z meta.fabricmc.net nakładany na wersję vanilla.

use std::collections::HashSet;
use std::path::Path;

use anyhow::{anyhow, Context, Result};
use reqwest::Client;
use serde::Deserialize;

use crate::download::get_json;
use crate::versions::{Arguments, Library, VersionJson};

const META: &str = "https://meta.fabricmc.net/v2";

/// Najnowsza stabilna wersja loadera Fabric dla danej wersji gry.
pub async fn latest_loader(client: &Client, mc: &str) -> Result<String> {
    let list = get_json(client, &format!("{META}/versions/loader/{mc}")).await?;
    let list = list.as_array().cloned().unwrap_or_default();
    let pick = list
        .iter()
        .find(|e| e["loader"]["stable"].as_bool() == Some(true))
        .or(list.first())
        .and_then(|e| e["loader"]["version"].as_str())
        .ok_or_else(|| anyhow!("Fabric nie obsługuje jeszcze wersji {mc}"))?;
    Ok(pick.to_string())
}

#[derive(Deserialize)]
struct Profile {
    id: String,
    #[serde(rename = "mainClass")]
    main_class: String,
    arguments: Option<Arguments>,
    libraries: Vec<Library>,
}

fn group_artifact(name: &str) -> String {
    name.split(':').take(2).collect::<Vec<_>>().join(":")
}

/// Nakłada profil Fabric na wersję vanilla. Zwraca nazwę wersji (np. fabric-loader-0.16.10-1.21.4).
pub async fn apply(client: &Client, root: &Path, v: &mut VersionJson, loader: &str) -> Result<String> {
    let mc = v.id.clone();
    let id = format!("fabric-loader-{loader}-{mc}");
    let path = root.join("versions").join(&id).join(format!("{id}.json"));
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(_) => {
            let url = format!("{META}/versions/loader/{mc}/{loader}/profile/json");
            let t = client
                .get(&url)
                .send()
                .await?
                .error_for_status()
                .with_context(|| format!("Nie udało się pobrać profilu Fabric {loader} dla {mc}"))?
                .text()
                .await?;
            std::fs::create_dir_all(path.parent().unwrap())?;
            std::fs::write(&path, &t)?;
            t
        }
    };
    let profile: Profile = serde_json::from_str(&text).context("Nieprawidłowy profil Fabric")?;

    // Biblioteki Fabric mają pierwszeństwo przed tymi samymi z vanilli
    let fabric_keys: HashSet<String> = profile.libraries.iter().map(|l| group_artifact(&l.name)).collect();
    v.libraries.retain(|l| !fabric_keys.contains(&group_artifact(&l.name)));
    let mut libs = profile.libraries;
    libs.append(&mut v.libraries);
    v.libraries = libs;

    v.main_class = profile.main_class;
    if let Some(extra) = profile.arguments {
        let args = v.arguments.get_or_insert_with(Default::default);
        args.jvm.extend(extra.jvm);
        args.game.extend(extra.game);
    }
    Ok(profile.id)
}
