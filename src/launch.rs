use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};

use anyhow::{anyhow, Context, Result};
use reqwest::Client;

use crate::auth::{self, Account};
use crate::config::{self, Config};
use crate::install::{self, Prepared};
use crate::java;
use crate::report::Reporter;
use crate::versions::{self, rules_allow, Arg, ArgValue, VersionEntry, VersionJson};

pub const LAUNCHER_NAME: &str = "rust-launcher";

/// Cały proces: odświeżenie konta, Java, pliki gry, uruchomienie.
pub async fn play(client: Client, entry: VersionEntry, cfg: Config, rep: Reporter) -> Result<()> {
    let root = config::root();
    let game_dir = root.join("minecraft");
    std::fs::create_dir_all(&game_dir)?;

    let account = ensure_account(&client, &cfg, &rep).await?;

    rep.log(format!("Przygotowuję wersję {}…", entry.id));
    let v = versions::fetch_version(&client, &root, &entry).await?;
    if v.main_class.is_empty() {
        return Err(anyhow!("Wersja {} nie ma klasy startowej", v.id));
    }

    let component = v
        .java_version
        .as_ref()
        .map(|j| j.component.clone())
        .unwrap_or_else(|| "jre-legacy".to_string());
    let java = java::ensure_java(&client, &root, &component, &rep).await?;

    let prep = install::prepare(&client, &root, &game_dir, &v, &rep).await?;

    let mut cmd = build_command(&v, &java, &account, cfg.ram_mb, &game_dir, &prep);
    rep.log(format!("Uruchamiam Minecraft {} jako {}…", v.id, account.name));
    let mut child = cmd.spawn().context("Nie udało się uruchomić Javy")?;
    rep.with(|s| s.running = true);

    for stream in [child.stdout.take().map(|s| Box::new(s) as Box<dyn std::io::Read + Send>),
                   child.stderr.take().map(|s| Box::new(s) as Box<dyn std::io::Read + Send>)]
        .into_iter()
        .flatten()
    {
        let rep = rep.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(stream).lines().map_while(Result::ok) {
                rep.log(line);
            }
        });
    }
    let rep2 = rep.clone();
    std::thread::spawn(move || {
        let status = child.wait();
        rep2.with(|s| s.running = false);
        match status {
            Ok(s) => rep2.log(format!("Gra zakończona ({s})")),
            Err(e) => rep2.log(format!("Błąd procesu gry: {e}")),
        }
    });
    Ok(())
}

async fn ensure_account(client: &Client, cfg: &Config, rep: &Reporter) -> Result<Account> {
    let account = rep
        .with(|s| s.account.clone())
        .ok_or_else(|| anyhow!("Najpierw się zaloguj"))?;
    if !account.expired() {
        return Ok(account);
    }
    rep.log("Odświeżam sesję…");
    let ms = auth::refresh(client, &cfg.client_id(), &account.refresh_token).await?;
    let account = auth::minecraft_login(client, ms).await?;
    config::save_json("account.json", &account);
    rep.with(|s| s.account = Some(account.clone()));
    Ok(account)
}

fn substitute(s: &str, vars: &HashMap<&str, String>) -> String {
    let mut out = s.to_string();
    for (k, v) in vars {
        out = out.replace(&format!("${{{k}}}"), v);
    }
    out
}

fn collect_args(args: &[Arg], vars: &HashMap<&str, String>, out: &mut Vec<String>) {
    for arg in args {
        match arg {
            Arg::Plain(s) => out.push(substitute(s, vars)),
            Arg::Ruled { rules, value } => {
                if !rules_allow(rules) {
                    continue;
                }
                match value {
                    ArgValue::One(s) => out.push(substitute(s, vars)),
                    ArgValue::Many(list) => out.extend(list.iter().map(|s| substitute(s, vars))),
                }
            }
        }
    }
}

pub fn build_command(v: &VersionJson, java: &Path, acc: &Account, ram_mb: u32, game_dir: &Path, prep: &Prepared) -> Command {
    let classpath = prep
        .classpath
        .iter()
        .map(|p| p.display().to_string())
        .collect::<Vec<_>>()
        .join(";");
    let root = config::root();

    let vars: HashMap<&str, String> = HashMap::from([
        ("auth_player_name", acc.name.clone()),
        ("auth_uuid", acc.uuid.clone()),
        ("auth_access_token", acc.access_token.clone()),
        ("auth_session", format!("token:{}:{}", acc.access_token, acc.uuid)),
        ("auth_xuid", acc.xuid.clone()),
        ("clientid", String::new()),
        ("user_type", "msa".into()),
        ("user_properties", "{}".into()),
        ("version_name", v.id.clone()),
        ("version_type", v.kind.clone()),
        ("game_directory", game_dir.display().to_string()),
        ("assets_root", prep.assets_root.display().to_string()),
        ("game_assets", prep.game_assets.display().to_string()),
        ("assets_index_name", v.asset_index.id.clone()),
        ("natives_directory", prep.natives_dir.display().to_string()),
        ("library_directory", root.join("libraries").display().to_string()),
        ("classpath_separator", ";".into()),
        ("classpath", classpath),
        ("launcher_name", LAUNCHER_NAME.into()),
        ("launcher_version", env!("CARGO_PKG_VERSION").into()),
    ]);

    let mut jvm = vec![format!("-Xmx{ram_mb}M"), "-Xms512M".to_string()];
    let mut game = Vec::new();

    match &v.arguments {
        Some(args) => {
            collect_args(&args.jvm, &vars, &mut jvm);
            collect_args(&args.game, &vars, &mut game);
        }
        None => {
            jvm.push(substitute("-Djava.library.path=${natives_directory}", &vars));
            jvm.push("-cp".into());
            jvm.push(vars["classpath"].clone());
        }
    }
    if let Some(legacy) = &v.minecraft_arguments {
        game.extend(legacy.split_whitespace().map(|a| substitute(a, &vars)));
    }

    let mut cmd = Command::new(java);
    cmd.args(&jvm)
        .arg(&v.main_class)
        .args(&game)
        .current_dir(game_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    /// Pobiera Javę + pliki najnowszego wydania i sprawdza, że Java ładuje klasę gry.
    /// Uruchom: cargo test -- --ignored --nocapture
    #[tokio::test(flavor = "multi_thread")]
    #[ignore]
    async fn install_latest_release() {
        let client = Client::new();
        let rep = Reporter { shared: Arc::new(Mutex::new(Default::default())), ctx: Default::default() };
        let root = config::root();
        let game_dir = root.join("minecraft");
        std::fs::create_dir_all(&game_dir).unwrap();

        let m = versions::fetch_manifest(&client).await.unwrap();
        let entry = m.versions.iter().find(|v| v.id == m.latest.release).unwrap().clone();
        let v = versions::fetch_version(&client, &root, &entry).await.unwrap();
        let comp = v.java_version.as_ref().map(|j| j.component.clone()).unwrap_or("jre-legacy".into());
        let java = java::ensure_java(&client, &root, &comp, &rep).await.unwrap();
        let prep = install::prepare(&client, &root, &game_dir, &v, &rep).await.unwrap();
        println!("wersja {} | java {} | classpath: {} plików", v.id, java.display(), prep.classpath.len());
        assert!(prep.classpath.iter().all(|p| p.exists()));
        assert!(std::fs::read_dir(&prep.natives_dir).unwrap().count() > 0, "brak natywnych .dll");

        // Złożenie pełnej komendy (z fikcyjnym kontem, bez uruchamiania)
        let acc = Account { name: "Test".into(), uuid: "0".repeat(32), access_token: "x".into(), refresh_token: String::new(), xuid: String::new(), expires_at: 0 };
        let cmd = build_command(&v, &java, &acc, 2048, &game_dir, &prep);
        let args: Vec<String> = cmd.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
        assert!(!args.iter().any(|a| a.contains("${")), "niepodstawione zmienne: {args:?}");
        assert!(args.contains(&v.main_class));

        // Java + classpath: klasa gry ładuje się i kończy z błędem o brakujących argumentach
        let cp = prep.classpath.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(";");
        let out = std::process::Command::new(java.with_file_name("java.exe"))
            .args(["-cp", &cp, &v.main_class])
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
        println!("{}", text.lines().take(5).collect::<Vec<_>>().join("\n"));
        assert!(!text.contains("ClassNotFoundException") && !text.contains("Could not find or load main class"));
    }

    #[tokio::test]
    async fn legacy_args_parse() {
        // Stara wersja (minecraftArguments) - tylko parsowanie JSON i reguł
        let client = Client::new();
        let m = versions::fetch_manifest(&client).await.unwrap();
        let entry = m.versions.iter().find(|v| v.id == "1.8.9").unwrap().clone();
        let v: VersionJson = client.get(&entry.url).send().await.unwrap().json().await.unwrap();
        assert!(v.minecraft_arguments.is_some());
        assert!(v.libraries.iter().any(|l| l.natives.is_some()));
    }
}
