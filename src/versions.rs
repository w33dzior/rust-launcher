use std::collections::HashMap;
use std::path::Path;

use anyhow::Result;
use reqwest::Client;
use serde::Deserialize;

const MANIFEST_URL: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";

#[derive(Deserialize, Clone)]
pub struct Manifest {
    pub latest: Latest,
    pub versions: Vec<VersionEntry>,
}

#[derive(Deserialize, Clone)]
pub struct Latest {
    pub release: String,
}

#[derive(Deserialize, Clone)]
pub struct VersionEntry {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub url: String,
    pub sha1: Option<String>,
}

#[derive(Deserialize)]
pub struct VersionJson {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(rename = "mainClass")]
    pub main_class: String,
    #[serde(rename = "minecraftArguments")]
    pub minecraft_arguments: Option<String>,
    pub arguments: Option<Arguments>,
    #[serde(rename = "assetIndex")]
    pub asset_index: AssetIndexRef,
    pub downloads: Downloads,
    pub libraries: Vec<Library>,
    #[serde(rename = "javaVersion")]
    pub java_version: Option<JavaVersion>,
}

#[derive(Deserialize, Default)]
pub struct Arguments {
    #[serde(default)]
    pub game: Vec<Arg>,
    #[serde(default)]
    pub jvm: Vec<Arg>,
}

#[derive(Deserialize)]
#[serde(untagged)]
pub enum Arg {
    Plain(String),
    Ruled { rules: Vec<Rule>, value: ArgValue },
}

#[derive(Deserialize)]
#[serde(untagged)]
pub enum ArgValue {
    One(String),
    Many(Vec<String>),
}

#[derive(Deserialize)]
pub struct Rule {
    pub action: String,
    pub os: Option<OsRule>,
    pub features: Option<HashMap<String, bool>>,
}

#[derive(Deserialize)]
pub struct OsRule {
    pub name: Option<String>,
    pub arch: Option<String>,
}

#[derive(Deserialize)]
pub struct AssetIndexRef {
    pub id: String,
    pub sha1: String,
    pub size: u64,
    pub url: String,
}

#[derive(Deserialize)]
pub struct Downloads {
    pub client: Artifact,
}

#[derive(Deserialize, Clone)]
pub struct Artifact {
    pub path: Option<String>,
    pub sha1: String,
    pub size: u64,
    pub url: String,
}

#[derive(Deserialize)]
pub struct Library {
    pub name: String,
    pub downloads: Option<LibDownloads>,
    pub rules: Option<Vec<Rule>>,
    pub natives: Option<HashMap<String, String>>,
    /// Repozytorium Maven (biblioteki Fabric nie mają sekcji "downloads")
    pub url: Option<String>,
    pub sha1: Option<String>,
    pub size: Option<u64>,
}

#[derive(Deserialize)]
pub struct LibDownloads {
    pub artifact: Option<Artifact>,
    pub classifiers: Option<HashMap<String, Artifact>>,
}

#[derive(Deserialize)]
pub struct JavaVersion {
    pub component: String,
}

impl Rule {
    fn matches(&self) -> bool {
        if let Some(os) = &self.os {
            if let Some(name) = &os.name {
                if name != "windows" {
                    return false;
                }
            }
            if let Some(arch) = &os.arch {
                // "x86" oznacza 32-bitową Javę
                if arch == "x86" && cfg!(target_pointer_width = "64") {
                    return false;
                }
            }
        }
        if let Some(features) = &self.features {
            // Nie włączamy żadnych funkcji (demo, własna rozdzielczość, quick play…)
            if features.values().any(|v| *v) {
                return false;
            }
        }
        true
    }
}

pub fn rules_allow(rules: &[Rule]) -> bool {
    if rules.is_empty() {
        return true;
    }
    let mut allowed = false;
    for rule in rules {
        if rule.matches() {
            allowed = rule.action == "allow";
        }
    }
    allowed
}

/// "group:artifact:version[:classifier]" -> ścieżka Mavena
pub fn maven_path(name: &str) -> String {
    let parts: Vec<&str> = name.split(':').collect();
    let (group, artifact, version) = (parts[0].replace('.', "/"), parts[1], parts[2]);
    match parts.get(3) {
        Some(classifier) => format!("{group}/{artifact}/{version}/{artifact}-{version}-{classifier}.jar"),
        None => format!("{group}/{artifact}/{version}/{artifact}-{version}.jar"),
    }
}

pub async fn fetch_manifest(client: &Client) -> Result<Manifest> {
    Ok(client.get(MANIFEST_URL).send().await?.error_for_status()?.json().await?)
}

pub async fn fetch_version(client: &Client, root: &Path, entry: &VersionEntry) -> Result<VersionJson> {
    let path = root
        .join("versions")
        .join(&entry.id)
        .join(format!("{}.json", entry.id));
    if let Ok(text) = std::fs::read_to_string(&path) {
        let ok = match &entry.sha1 {
            Some(sha) => crate::download::sha1_hex(text.as_bytes()).eq_ignore_ascii_case(sha),
            None => true,
        };
        if ok {
            return Ok(serde_json::from_str(&text)?);
        }
    }
    let text = client.get(&entry.url).send().await?.error_for_status()?.text().await?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, &text)?;
    Ok(serde_json::from_str(&text)?)
}
