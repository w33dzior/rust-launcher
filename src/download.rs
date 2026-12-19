use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use anyhow::{bail, Context, Result};
use futures::stream::{self, StreamExt};
use reqwest::Client;
use sha1::{Digest, Sha1};

use crate::report::Reporter;

pub struct Job {
    pub url: String,
    pub path: PathBuf,
    pub sha1: Option<String>,
    pub size: Option<u64>,
}

const PARALLEL: usize = 16;

fn needs_download(job: &Job) -> bool {
    match std::fs::metadata(&job.path) {
        Ok(m) => match job.size {
            Some(size) => m.len() != size,
            None => false,
        },
        Err(_) => true,
    }
}

pub fn sha1_hex(data: &[u8]) -> String {
    hex::encode(Sha1::digest(data))
}

async fn download_one(client: &Client, job: &Job) -> Result<()> {
    let mut last_err = None;
    for _ in 0..3 {
        match try_download(client, job).await {
            Ok(()) => return Ok(()),
            Err(e) => last_err = Some(e),
        }
    }
    Err(last_err.unwrap()).with_context(|| format!("Nie udało się pobrać {}", job.url))
}

async fn try_download(client: &Client, job: &Job) -> Result<()> {
    let bytes = client.get(&job.url).send().await?.error_for_status()?.bytes().await?;
    if let Some(expected) = &job.sha1 {
        let got = sha1_hex(&bytes);
        if !got.eq_ignore_ascii_case(expected) {
            bail!("zła suma SHA1 (oczekiwano {expected}, jest {got})");
        }
    }
    if let Some(parent) = job.path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let tmp = job.path.with_extension("part");
    tokio::fs::write(&tmp, &bytes).await?;
    tokio::fs::rename(&tmp, &job.path).await?;
    Ok(())
}

/// Pobiera wszystkie brakujące pliki równolegle, raportując postęp.
pub async fn download_all(client: &Client, jobs: Vec<Job>, rep: &Reporter, label: &str) -> Result<()> {
    let jobs: Vec<Job> = jobs.into_iter().filter(needs_download).collect();
    let total = jobs.len();
    if total == 0 {
        return Ok(());
    }
    rep.log(format!("{label}: pobieranie {total} plików…"));
    let done = Arc::new(AtomicUsize::new(0));
    let futures: Vec<_> = jobs
        .into_iter()
        .map(|job| {
            let (client, rep, done, label) = (client.clone(), rep.clone(), done.clone(), label.to_string());
            async move {
                let r = download_one(&client, &job).await;
                let n = done.fetch_add(1, Ordering::Relaxed) + 1;
                rep.progress(&format!("{label} ({n}/{total})"), n as f32 / total as f32);
                r
            }
        })
        .collect();
    let results: Vec<Result<()>> = stream::iter(futures)
    .buffer_unordered(PARALLEL)
    .collect()
    .await;
    for r in results {
        r?;
    }
    Ok(())
}

pub async fn get_json(client: &Client, url: &str) -> Result<serde_json::Value> {
    Ok(client
        .get(url)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?)
}
