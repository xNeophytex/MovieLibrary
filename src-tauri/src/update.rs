// Sucht auf GitHub nach einer neueren Version und installiert sie.
// Ablauf: GitHub-Release-API lesen → Installer herunterladen → still installieren (/S /UPDATE /R).
// Der NSIS-Installer beendet die laufende App (Restart Manager) und startet danach die neue Version.

use serde_json::{json, Value};
use std::fs;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

const DEFAULT_API: &str = "https://api.github.com/repos/xNeophytex/MovieLibrary/releases/latest";
const GITHUB_DOWNLOAD_PREFIX: &str = "https://github.com/xNeophytex/MovieLibrary/releases/download/";
const MAX_DOWNLOAD_BYTES: u64 = 600 * 1024 * 1024;

/// Verhindert, dass zwei Installationen gleichzeitig laufen.
static INSTALLING: Mutex<bool> = Mutex::new(false);

fn api_url() -> String {
    match std::env::var("MOVIELIBRARY_UPDATE_API") {
        Ok(v) if !v.trim().is_empty() => v.trim().to_string(),
        _ => DEFAULT_API.to_string(),
    }
}

fn is_test_override() -> bool {
    std::env::var("MOVIELIBRARY_UPDATE_API")
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false)
}

fn user_agent() -> String {
    format!("MovieLibrary/{} (Windows)", env!("CARGO_PKG_VERSION"))
}

/// Liest "v1.2.3" oder "1.2.3" als (1, 2, 3). Vorabversionen werden am Kern verglichen.
pub fn parse_version(s: &str) -> Option<(u64, u64, u64)> {
    let v = s.trim();
    let v = v.strip_prefix('v').or_else(|| v.strip_prefix('V')).unwrap_or(v);
    let core = v.split(['-', '+']).next().unwrap_or(v);
    let mut parts = core.split('.');
    let a = parts.next()?.parse::<u64>().ok()?;
    let b = parts.next()?.parse::<u64>().ok()?;
    let c = parts.next()?.parse::<u64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((a, b, c))
}

fn fmt_version(v: (u64, u64, u64)) -> String {
    format!("{}.{}.{}", v.0, v.1, v.2)
}

/// Wählt aus den Release-Anhängen den Windows-Installer (MovieLibrary_<Version>_x64-setup.exe).
fn pick_installer<'a>(assets: &'a [Value], version: &str) -> Option<(&'a str, &'a str, u64)> {
    let preferred = format!("MovieLibrary_{version}_x64-setup.exe");
    let mut fallback: Option<(&str, &str, u64)> = None;
    for a in assets {
        let name = a["name"].as_str().unwrap_or("");
        let url = a["browser_download_url"].as_str().unwrap_or("");
        if url.is_empty() || !name.ends_with("_x64-setup.exe") || !name.starts_with("MovieLibrary_") {
            continue;
        }
        let size = a["size"].as_u64().unwrap_or(0);
        if name == preferred {
            return Some((name, url, size));
        }
        if fallback.is_none() {
            fallback = Some((name, url, size));
        }
    }
    fallback
}

pub fn check_update() -> Result<Value, String> {
    let current_str = env!("CARGO_PKG_VERSION");
    let current = parse_version(current_str).unwrap_or((0, 0, 0));
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(15))
        .user_agent(user_agent())
        .build()
        .map_err(|e| format!("Update-Prüfung fehlgeschlagen: {e}"))?;
    let resp = client
        .get(api_url())
        .header("Accept", "application/vnd.github+json")
        .send()
        .map_err(|e| format!("Keine Verbindung zu GitHub: {e}"))?;
    let status = resp.status();
    if !status.is_success() {
        return Err(format!("GitHub antwortet mit Fehler {}.", status.as_u16()));
    }
    let data: Value = resp
        .json()
        .map_err(|e| format!("Release-Antwort konnte nicht gelesen werden: {e}"))?;
    if data["draft"].as_bool().unwrap_or(false) || data["prerelease"].as_bool().unwrap_or(false) {
        return Ok(json!({
            "available": false,
            "currentVersion": current_str,
            "latestVersion": current_str,
        }));
    }
    let tag = data["tag_name"].as_str().unwrap_or("");
    let latest = parse_version(tag).ok_or_else(|| "Release-Version konnte nicht gelesen werden.".to_string())?;
    let latest_str = fmt_version(latest);
    let available = latest > current;
    let mut out = json!({
        "available": available,
        "currentVersion": current_str,
        "latestVersion": latest_str,
        "htmlUrl": data["html_url"].as_str().unwrap_or(""),
        "publishedAt": data["published_at"].as_str().unwrap_or(""),
    });
    if available {
        let assets = data["assets"].as_array().cloned().unwrap_or_default();
        let (name, url, size) = pick_installer(&assets, &latest_str)
            .ok_or_else(|| "Kein Installationspaket im Release gefunden.".to_string())?;
        out["assetName"] = json!(name);
        out["downloadUrl"] = json!(url);
        out["size"] = json!(size);
    }
    Ok(out)
}

fn validate_download_url(url: &str) -> Result<(), String> {
    if url.starts_with(GITHUB_DOWNLOAD_PREFIX) {
        return Ok(());
    }
    if is_test_override() && (url.starts_with("http://127.0.0.1:") || url.starts_with("http://localhost:")) {
        return Ok(());
    }
    Err("Ungültige Download-Adresse für das Update.".to_string())
}

fn valid_version_token(v: &str) -> bool {
    !v.is_empty() && v.len() <= 24 && v.chars().all(|c| c.is_ascii_digit() || c == '.')
}

/// Prüft, ob der Download vollständig ist (erwartete Asset-Größe und Content-Length).
fn verify_download(downloaded: u64, expected: u64, total: u64) -> Result<(), &'static str> {
    if total > 0 && downloaded != total {
        return Err("Die heruntergeladene Datei ist unvollständig.");
    }
    if expected > 0 && downloaded != expected {
        return Err("Die heruntergeladene Datei ist unvollständig.");
    }
    Ok(())
}

fn download_installer(app: &AppHandle, version: &str, url: &str, expected_size: u64) -> Result<PathBuf, String> {
    let dir = std::env::temp_dir().join("MovieLibrary-Update");
    fs::create_dir_all(&dir).map_err(|e| format!("Update-Ordner konnte nicht angelegt werden: {e}"))?;
    let path = dir.join(format!("MovieLibrary_{version}_x64-setup.exe"));
    let _ = fs::remove_file(&path);
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(600))
        .user_agent(user_agent())
        .build()
        .map_err(|e| format!("Download fehlgeschlagen: {e}"))?;
    let mut resp = client
        .get(url)
        .send()
        .map_err(|e| format!("Download fehlgeschlagen: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Download fehlgeschlagen (HTTP {}).", resp.status().as_u16()));
    }
    let total = resp.content_length().unwrap_or(0);
    let mut file = fs::File::create(&path).map_err(|e| format!("Update-Datei konnte nicht angelegt werden: {e}"))?;
    let mut buf = [0u8; 64 * 1024];
    let mut downloaded: u64 = 0;
    let mut last_emit = Instant::now() - Duration::from_secs(1);
    let mut head = Vec::with_capacity(2);
    loop {
        let n = resp.read(&mut buf).map_err(|e| format!("Download abgebrochen: {e}"))?;
        if n == 0 {
            break;
        }
        downloaded += n as u64;
        if downloaded > MAX_DOWNLOAD_BYTES {
            drop(file);
            let _ = fs::remove_file(&path);
            return Err("Update-Datei ist zu groß.".to_string());
        }
        if head.len() < 2 {
            let take = (2 - head.len()).min(n);
            head.extend_from_slice(&buf[..take]);
        }
        file.write_all(&buf[..n]).map_err(|e| format!("Update-Datei konnte nicht geschrieben werden: {e}"))?;
        if last_emit.elapsed() >= Duration::from_millis(150) {
            last_emit = Instant::now();
            let _ = app.emit("update-progress", json!({ "downloaded": downloaded, "total": total }));
        }
    }
    let _ = file.flush();
    drop(file);
    let _ = app.emit("update-progress", json!({ "downloaded": downloaded, "total": total }));
    if let Err(msg) = verify_download(downloaded, expected_size, total) {
        let _ = fs::remove_file(&path);
        return Err(msg.to_string());
    }
    if head.len() < 2 || &head[..2] != b"MZ" {
        let _ = fs::remove_file(&path);
        return Err("Die heruntergeladene Datei ist kein gültiges Installationsprogramm.".to_string());
    }
    Ok(path)
}

pub fn install_update(app: AppHandle, version: &str, url: &str, expected_size: u64) -> Result<Value, String> {
    {
        let mut busy = INSTALLING.lock().unwrap_or_else(|e| e.into_inner());
        if *busy {
            return Err("Es läuft bereits eine Update-Installation.".to_string());
        }
        *busy = true;
    }
    let result = (|| -> Result<Value, String> {
        if !valid_version_token(version) {
            return Err("Ungültige Versionsangabe für das Update.".to_string());
        }
        validate_download_url(url)?;
        let path = download_installer(&app, version, url, expected_size)?;
        Command::new(&path)
            .args(["/S", "/UPDATE", "/R"])
            .spawn()
            .map_err(|e| format!("Installer konnte nicht gestartet werden: {e}"))?;
        // Der Installer beendet die laufende App über den Windows-Restart-Manager.
        // Damit die Oberfläche den Status noch anzeigen kann, beenden wir uns kurz danach selbst.
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_millis(1400));
            std::process::exit(0);
        });
        Ok(json!({ "started": true }))
    })();
    if result.is_err() {
        if let Ok(mut busy) = INSTALLING.lock() {
            *busy = false;
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_parsing() {
        assert_eq!(parse_version("v0.6.1"), Some((0, 6, 1)));
        assert_eq!(parse_version("0.6.1"), Some((0, 6, 1)));
        assert_eq!(parse_version("1.10.2-beta.1"), Some((1, 10, 2)));
        assert_eq!(parse_version("v2.0.0+abc"), Some((2, 0, 0)));
        assert_eq!(parse_version("abc"), None);
        assert_eq!(parse_version("1.2"), None);
        assert_eq!(parse_version("1.2.3.4"), None);
    }

    #[test]
    fn version_order() {
        assert!(parse_version("0.6.1").unwrap() > parse_version("0.6.0").unwrap());
        assert!(parse_version("0.10.0").unwrap() > parse_version("0.9.9").unwrap());
        assert!(parse_version("1.0.0").unwrap() > parse_version("0.99.99").unwrap());
        assert!(parse_version("0.6.0").unwrap() == parse_version("v0.6.0").unwrap());
    }

    #[test]
    fn installer_selection() {
        let assets = vec![
            json!({"name": "SHA256SUMS.txt", "browser_download_url": "https://x/sums", "size": 100}),
            json!({"name": "MovieLibrary_0.6.0_portable_x64.zip", "browser_download_url": "https://x/zip", "size": 200}),
            json!({"name": "MovieLibrary_0.6.0_x64-setup.exe", "browser_download_url": "https://x/setup", "size": 300}),
        ];
        let (name, url, size) = pick_installer(&assets, "0.6.0").unwrap();
        assert_eq!(name, "MovieLibrary_0.6.0_x64-setup.exe");
        assert_eq!(url, "https://x/setup");
        assert_eq!(size, 300);
        let none: Vec<Value> = vec![json!({"name": "other.exe", "browser_download_url": "https://x/o"})];
        assert!(pick_installer(&none, "0.6.0").is_none());
    }

    #[test]
    fn download_size_validation() {
        assert!(verify_download(100, 100, 100).is_ok());
        assert!(verify_download(100, 0, 100).is_ok());
        assert!(verify_download(100, 0, 0).is_ok());
        assert!(verify_download(99, 100, 100).is_err());
        assert!(verify_download(100, 101, 100).is_err());
        assert!(verify_download(99, 100, 0).is_err());
    }

    #[test]
    fn url_and_version_validation() {
        assert!(validate_download_url("https://github.com/xNeophytex/MovieLibrary/releases/download/v0.6.0/MovieLibrary_0.6.0_x64-setup.exe").is_ok());
        assert!(validate_download_url("https://example.com/evil.exe").is_err());
        assert!(valid_version_token("0.6.1"));
        assert!(!valid_version_token("../0.6.1"));
        assert!(!valid_version_token("0.6.1/x"));
    }
}
