//! Logowanie kontem Microsoft (device code flow) -> Xbox Live -> XSTS -> Minecraft.

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{anyhow, bail, Context, Result};
use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

const SCOPE: &str = "XboxLive.signin offline_access";
const DEVICE_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode";
const TOKEN_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/token";

#[derive(Deserialize, Clone)]
pub struct DeviceCode {
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
    pub interval: u64,
}

#[derive(Deserialize)]
pub struct MsToken {
    pub access_token: String,
    pub refresh_token: String,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Account {
    pub name: String,
    pub uuid: String,
    pub access_token: String,
    pub refresh_token: String,
    pub xuid: String,
    /// Unix timestamp wygaśnięcia tokenu Minecrafta
    pub expires_at: u64,
}

impl Account {
    pub fn expired(&self) -> bool {
        now() + 300 >= self.expires_at
    }
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn ms_error(v: &Value) -> String {
    v["error_description"]
        .as_str()
        .or(v["error"].as_str())
        .unwrap_or("nieznany błąd")
        .lines()
        .next()
        .unwrap_or_default()
        .to_string()
}

pub async fn device_code(c: &Client, client_id: &str) -> Result<DeviceCode> {
    let r = c
        .post(DEVICE_URL)
        .form(&[("client_id", client_id), ("scope", SCOPE)])
        .send()
        .await?;
    let ok = r.status().is_success();
    let v: Value = r.json().await?;
    if !ok {
        bail!("Microsoft: {}", ms_error(&v));
    }
    Ok(serde_json::from_value(v)?)
}

pub async fn poll_token(c: &Client, client_id: &str, dc: &DeviceCode) -> Result<MsToken> {
    let mut interval = dc.interval.max(1);
    let deadline = Instant::now() + Duration::from_secs(dc.expires_in);
    loop {
        tokio::time::sleep(Duration::from_secs(interval)).await;
        if Instant::now() > deadline {
            bail!("Kod logowania wygasł, spróbuj ponownie");
        }
        let v: Value = c
            .post(TOKEN_URL)
            .form(&[
                ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                ("client_id", client_id),
                ("device_code", dc.device_code.as_str()),
            ])
            .send()
            .await?
            .json()
            .await?;
        if v.get("access_token").is_some() {
            return Ok(serde_json::from_value(v)?);
        }
        match v["error"].as_str().unwrap_or("") {
            "authorization_pending" => {}
            "slow_down" => interval += 5,
            "authorization_declined" => bail!("Logowanie zostało odrzucone"),
            _ => bail!("Microsoft: {}", ms_error(&v)),
        }
    }
}

pub async fn refresh(c: &Client, client_id: &str, refresh_token: &str) -> Result<MsToken> {
    let r = c
        .post(TOKEN_URL)
        .form(&[
            ("grant_type", "refresh_token"),
            ("client_id", client_id),
            ("refresh_token", refresh_token),
            ("scope", SCOPE),
        ])
        .send()
        .await?;
    let ok = r.status().is_success();
    let v: Value = r.json().await?;
    if !ok {
        bail!("Sesja wygasła, zaloguj się ponownie ({})", ms_error(&v));
    }
    Ok(serde_json::from_value(v)?)
}

pub async fn minecraft_login(c: &Client, ms: MsToken) -> Result<Account> {
    // 1. Xbox Live
    let xbl: Value = c
        .post("https://user.auth.xboxlive.com/user/authenticate")
        .header("Accept", "application/json")
        .json(&json!({
            "Properties": {
                "AuthMethod": "RPS",
                "SiteName": "user.auth.xboxlive.com",
                "RpsTicket": format!("d={}", ms.access_token)
            },
            "RelyingParty": "http://auth.xboxlive.com",
            "TokenType": "JWT"
        }))
        .send()
        .await?
        .error_for_status()
        .context("Logowanie do Xbox Live nie powiodło się")?
        .json()
        .await?;
    let xbl_token = xbl["Token"].as_str().ok_or_else(|| anyhow!("Brak tokenu Xbox Live"))?;

    // 2. XSTS
    let r = c
        .post("https://xsts.auth.xboxlive.com/xsts/authorize")
        .header("Accept", "application/json")
        .json(&json!({
            "Properties": { "SandboxId": "RETAIL", "UserTokens": [xbl_token] },
            "RelyingParty": "rp://api.minecraftservices.com/",
            "TokenType": "JWT"
        }))
        .send()
        .await?;
    if r.status() == StatusCode::UNAUTHORIZED {
        let v: Value = r.json().await.unwrap_or_default();
        bail!(match v["XErr"].as_u64().unwrap_or(0) {
            2148916233 => "To konto Microsoft nie ma profilu Xbox. Załóż go na xbox.com i spróbuj ponownie.",
            2148916235 => "Xbox Live jest niedostępny w twoim kraju.",
            2148916236 | 2148916237 => "Konto wymaga weryfikacji wieku.",
            2148916238 => "Konto dziecka: dorosły musi dodać je do rodziny Microsoft.",
            _ => "XSTS odrzucił logowanie.",
        });
    }
    let xsts: Value = r.error_for_status().context("XSTS")?.json().await?;
    let xsts_token = xsts["Token"].as_str().ok_or_else(|| anyhow!("Brak tokenu XSTS"))?;
    let xui = &xsts["DisplayClaims"]["xui"][0];
    let uhs = xui["uhs"].as_str().ok_or_else(|| anyhow!("Brak UHS"))?;
    let xuid = xui["xid"].as_str().unwrap_or_default().to_string();

    // 3. Minecraft
    let r = c
        .post("https://api.minecraftservices.com/authentication/login_with_xbox")
        .json(&json!({ "identityToken": format!("XBL3.0 x={uhs};{xsts_token}") }))
        .send()
        .await?;
    if r.status() == StatusCode::FORBIDDEN {
        bail!("Minecraft odrzucił logowanie (403). Najpewniej twój Client ID nie został jeszcze zatwierdzony przez Mojang.");
    }
    let mc: Value = r.error_for_status().context("Logowanie do Minecrafta")?.json().await?;
    let access_token = mc["access_token"].as_str().ok_or_else(|| anyhow!("Brak tokenu Minecrafta"))?.to_string();
    let expires_in = mc["expires_in"].as_u64().unwrap_or(86400);

    // 4. Profil (sprawdza, czy gra jest kupiona)
    let r = c
        .get("https://api.minecraftservices.com/minecraft/profile")
        .bearer_auth(&access_token)
        .send()
        .await?;
    if r.status() == StatusCode::NOT_FOUND {
        bail!("To konto nie ma kupionej gry Minecraft: Java Edition.");
    }
    let profile: Value = r.error_for_status().context("Pobieranie profilu")?.json().await?;

    Ok(Account {
        name: profile["name"].as_str().unwrap_or_default().to_string(),
        uuid: profile["id"].as_str().unwrap_or_default().to_string(),
        access_token,
        refresh_token: ms.refresh_token,
        xuid,
        expires_at: now() + expires_in,
    })
}
