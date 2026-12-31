mod db;
mod lang;
mod net;
mod player;
mod scanner;
mod tmdb;
mod update;

use db::Source;
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tauri::{Emitter, Manager};

#[derive(Clone)]
pub struct AppState {
    pub data_dir: PathBuf,
    pub db_path: PathBuf,
    pub cache_dir: PathBuf,
    pub db: Arc<Mutex<rusqlite::Connection>>,
    pub player: Arc<Mutex<player::Player>>,
    pub enrich: Arc<Mutex<tmdb::EnrichStatus>>,
    pub scan_busy: Arc<AtomicBool>,
    pub scan: Arc<Mutex<ScanStatus>>,
    pub pip_restore: Arc<Mutex<Option<(i32, i32, u32, u32)>>>,
}

/// Fortschritt des laufenden Scans (mehrere Speicherorte gleichzeitig).
#[derive(Clone, Default)]
pub struct ScanStatus {
    pub running: bool,
    pub finished: bool,
    pub total: u32,
    pub done: u32,
    pub active: Vec<String>,
    pub files: u64,
    pub added: u64,
    pub updated: u64,
    pub removed: u64,
    pub errors: Vec<Value>,
}

/// Führt blockierende Arbeit (Netz, Dialoge) in einem eigenen Thread aus.
fn off_thread<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::spawn(f).join().expect("Arbeits-Thread")
}

fn lock_err<T>(_: T) -> String {
    "Intern gesperrt. Bitte erneut versuchen.".to_string()
}

fn settings_json(conn: &rusqlite::Connection) -> Value {
    let layout = db::get_setting(conn, "layout").unwrap_or_else(|| "grid".into());
    json!({
        "tmdbKey": db::get_setting(conn, "tmdb_key").unwrap_or_default(),
        "autoEnrich": db::get_setting(conn, "auto_enrich").map(|v| v != "0").unwrap_or(true),
        "volume": db::get_setting(conn, "volume").and_then(|v| v.parse::<f64>().ok()).unwrap_or(100.0),
        "startView": db::get_setting(conn, "start_view").unwrap_or_else(|| "discover".into()),
        "autoPlayNext": db::get_setting(conn, "auto_play_next").map(|v| v != "0").unwrap_or(true),
        "scanOnStart": db::get_setting(conn, "scan_on_start").map(|v| v == "1").unwrap_or(false),
        "startFullscreen": db::get_setting(conn, "start_fullscreen").map(|v| v == "1").unwrap_or(false),
        "layout": if layout == "list" { "list" } else { "grid" },
        "categoryView": if db::get_setting(conn, "category_view").as_deref() == Some("tiles") { "tiles" } else { "list" },
        "lang": match db::get_setting(conn, "lang").as_deref() {
            Some("de") => "de",
            Some("en") => "en",
            _ => "system",
        },
        "updateMode": if db::get_setting(conn, "update_mode").as_deref() == Some("auto") { "auto" } else { "manual" },
        "playbackSpeed": db::get_playback_speed(conn, db::active_profile(conn)),
        "activeProfile": db::active_profile(conn),
        "profiles": db::list_profiles(conn).unwrap_or_default(),
    })
}

fn status_value(st: &tmdb::EnrichStatus) -> Value {
    serde_json::to_value(st).unwrap_or_else(|_| json!({}))
}

// ---------- App & Einstellungen ----------

#[tauri::command]
fn get_app_info(state: tauri::State<AppState>) -> Value {
    let mpv_found = state.player.lock().map(|p| p.mpv_found()).unwrap_or(false);
    json!({
        "version": env!("CARGO_PKG_VERSION"),
        "dataDir": state.data_dir.to_string_lossy(),
        "mpvFound": mpv_found,
    })
}

#[tauri::command]
fn get_settings(state: tauri::State<AppState>) -> Result<Value, String> {
    let conn = state.db.lock().map_err(lock_err)?;
    Ok(settings_json(&conn))
}

#[tauri::command(async)]
fn set_settings(state: tauri::State<AppState>, patch: Value) -> Result<Value, String> {
    let conn = state.db.lock().map_err(lock_err)?;
    if let Some(k) = patch.get("tmdbKey").and_then(|v| v.as_str()) {
        db::set_setting(&conn, "tmdb_key", k.trim())?;
    }
    if let Some(b) = patch.get("autoEnrich").and_then(|v| v.as_bool()) {
        db::set_setting(&conn, "auto_enrich", if b { "1" } else { "0" })?;
    }
    if let Some(v) = patch.get("volume").and_then(|v| v.as_f64()) {
        db::set_setting(&conn, "volume", &format!("{:.0}", v.clamp(0.0, 130.0)))?;
    }
    if let Some(v) = patch.get("startView").and_then(|v| v.as_str()) {
        const VIEWS: &[&str] = &[
            "discover", "movies", "series", "favorites", "watchlist", "recent", "history",
            "collections", "calendar", "lists", "stats", "sources", "settings",
        ];
        if VIEWS.contains(&v) {
            db::set_setting(&conn, "start_view", v)?;
        }
    }
    if let Some(b) = patch.get("autoPlayNext").and_then(|v| v.as_bool()) {
        db::set_setting(&conn, "auto_play_next", if b { "1" } else { "0" })?;
    }
    if let Some(b) = patch.get("scanOnStart").and_then(|v| v.as_bool()) {
        db::set_setting(&conn, "scan_on_start", if b { "1" } else { "0" })?;
    }
    if let Some(b) = patch.get("startFullscreen").and_then(|v| v.as_bool()) {
        db::set_setting(&conn, "start_fullscreen", if b { "1" } else { "0" })?;
    }
    if let Some(v) = patch.get("layout").and_then(|v| v.as_str()) {
        if v == "grid" || v == "list" {
            db::set_setting(&conn, "layout", v)?;
        }
    }
    if let Some(v) = patch.get("categoryView").and_then(|v| v.as_str()) {
        if v == "list" || v == "tiles" {
            db::set_setting(&conn, "category_view", v)?;
        }
    }
    if let Some(v) = patch.get("lang").and_then(|v| v.as_str()) {
        if matches!(v, "system" | "de" | "en") {
            db::set_setting(&conn, "lang", v)?;
        }
    }
    if let Some(v) = patch.get("updateMode").and_then(|v| v.as_str()) {
        if matches!(v, "manual" | "auto") {
            db::set_setting(&conn, "update_mode", v)?;
        }
    }
    Ok(settings_json(&conn))
}

// ---------- Sprache & Updates ----------

#[tauri::command]
fn set_language(lang: String) -> Value {
    crate::lang::set(&lang);
    json!({ "lang": crate::lang::tmdb_code() })
}

#[tauri::command(async)]
fn check_update() -> Result<Value, String> {
    off_thread(update::check_update)
}

#[tauri::command(async)]
fn install_update(app: tauri::AppHandle, version: String, url: String, size: Option<u64>) -> Result<Value, String> {
    let expected_size = size.unwrap_or(0);
    off_thread(move || update::install_update(app, &version, &url, expected_size))
}

#[tauri::command(async)]
fn tmdb_check(key: String) -> Result<String, String> {
    off_thread(move || tmdb::check_key(&key))
}

#[tauri::command(async)]
fn pick_folder(title: Option<String>) -> Result<Option<String>, String> {
    off_thread(move || {
        let mut d = rfd::FileDialog::new();
        if let Some(t) = title {
            d = d.set_title(&t);
        }
        Ok(d.pick_folder().map(|p| p.to_string_lossy().to_string()))
    })
}

// ---------- Bibliothek ----------

#[tauri::command(async)]
fn get_library(state: tauri::State<AppState>) -> Result<Value, String> {
    let conn = state.db.lock().map_err(lock_err)?;
    db::library(&conn)
}

#[tauri::command(async)]
fn get_series(state: tauri::State<AppState>, key: String) -> Result<Value, String> {
    let conn = state.db.lock().map_err(lock_err)?;
    db::series_detail(&conn, &key)
}

#[tauri::command(async)]
fn toggle_favorite(
    state: tauri::State<AppState>,
    kind: String,
    reference: String,
    on: bool,
) -> Result<(), String> {
    let conn = state.db.lock().map_err(lock_err)?;
    db::set_favorite(&conn, &kind, &reference, on)
}

#[tauri::command(async)]
fn set_watched(state: tauri::State<AppState>, item_id: i64, watched: bool) -> Result<(), String> {
    let conn = state.db.lock().map_err(lock_err)?;
    db::set_watched(&conn, item_id, watched)
}

/// Liest alle eingeschalteten Speicherorte gleichzeitig ein und meldet den Fortschritt.
fn scan_sources(state: &AppState) -> Result<Value, String> {
    let (sources, db_path) = {
        let conn = state.db.lock().map_err(lock_err)?;
        let list: Vec<Source> = db::list_sources_raw(&conn)?
            .into_iter()
            .filter(|s| s.enabled)
            .collect();
        (list, state.db_path.clone())
    };
    let started = Instant::now();
    let status = state.scan.clone();
    {
        let mut st = status.lock().map_err(lock_err)?;
        *st = ScanStatus {
            running: true,
            total: sources.len() as u32,
            active: sources.iter().map(|s| s.label.clone()).collect(),
            ..Default::default()
        };
    }
    let mut handles = Vec::new();
    for s in sources.clone() {
        let db_path = db_path.clone();
        let status = status.clone();
        handles.push(std::thread::spawn(
            move || -> Result<(u64, u64, u64, u64), Value> {
                let prep: Result<(), String> = if s.kind == "nas" {
                    let host = s.host.clone().unwrap_or_default();
                    let share = s.share.clone().unwrap_or_default();
                    let user = s.username.clone().unwrap_or_default();
                    net::ensure_source_connected(&host, &share, &user)
                } else {
                    Ok(())
                };
                let outcome = match prep {
                    Err(e) => Err(e),
                    Ok(()) => match db::open(&db_path) {
                        Ok(mut conn) => {
                            let r = scanner::scan_source(
                                &mut conn,
                                &s.id,
                                &s.path,
                                s.recursive,
                                &s.excludes,
                            );
                            let _ = db::set_source_scan_result(
                                &conn,
                                &s.id,
                                r.as_ref().err().map(|e| e.as_str()),
                            );
                            r
                        }
                        Err(e) => Err(e),
                    },
                };
                if let Ok(mut st) = status.lock() {
                    st.done += 1;
                    st.active.retain(|l| l != &s.label);
                    if let Ok(o) = &outcome {
                        st.files += o.files;
                        st.added += o.added;
                        st.updated += o.updated;
                        st.removed += o.removed;
                    }
                }
                match outcome {
                    Ok(o) => Ok((o.files, o.added, o.updated, o.removed)),
                    Err(e) => Err(json!({"sourceId": s.id, "label": s.label, "message": e})),
                }
            },
        ));
    }
    let mut total_files = 0u64;
    let mut total_added = 0u64;
    let mut total_updated = 0u64;
    let mut total_removed = 0u64;
    let mut errors: Vec<Value> = Vec::new();
    for h in handles {
        match h.join() {
            Ok(Ok((f, a, u, r))) => {
                total_files += f;
                total_added += a;
                total_updated += u;
                total_removed += r;
            }
            Ok(Err(ev)) => errors.push(ev),
            Err(_) => errors.push(json!({"sourceId": "", "label": "", "message": "Scan wurde unerwartet beendet."})),
        }
    }
    let duration_ms = started.elapsed().as_millis() as u64;
    {
        let mut st = status.lock().map_err(lock_err)?;
        st.running = false;
        st.finished = true;
        st.active.clear();
        st.errors = errors.clone();
    }
    Ok(json!({
        "sources": sources.len(),
        "files": total_files,
        "added": total_added,
        "updated": total_updated,
        "removed": total_removed,
        "errors": errors,
        "durationMs": duration_ms,
    }))
}

#[tauri::command(async)]
fn scan_status(state: tauri::State<AppState>) -> Value {
    match state.scan.lock() {
        Ok(st) => json!({
            "running": st.running, "finished": st.finished, "total": st.total, "done": st.done,
            "active": st.active, "files": st.files, "added": st.added, "updated": st.updated,
            "removed": st.removed, "errors": st.errors,
        }),
        Err(_) => json!({"running": false}),
    }
}

#[tauri::command(async)]
fn scan_library(state: tauri::State<AppState>) -> Result<Value, String> {
    if state.scan_busy.swap(true, Ordering::SeqCst) {
        return Err("Es läuft bereits eine Aktualisierung.".into());
    }
    let st = state.inner().clone();
    let res = std::thread::spawn(move || scan_sources(&st))
        .join()
        .unwrap_or_else(|_| Err("Aktualisierung wurde abgebrochen.".to_string()));
    state.scan_busy.store(false, Ordering::SeqCst);
    res
}

// ---------- TMDB ----------

#[tauri::command(async)]
fn enrich_status(state: tauri::State<AppState>) -> Value {
    match state.enrich.lock() {
        Ok(st) => status_value(&st),
        Err(_) => json!({"running": false}),
    }
}

#[tauri::command(async)]
fn start_enrich(state: tauri::State<AppState>, force: Option<bool>) -> Value {
    let force = force.unwrap_or(false);
    let key = match state.db.lock() {
        Ok(c) => db::get_setting(&c, "tmdb_key").unwrap_or_default(),
        Err(_) => String::new(),
    };
    let mut st = match state.enrich.lock() {
        Ok(g) => g,
        Err(_) => return json!({"running": false, "error": "Status gesperrt."}),
    };
    if st.running {
        return status_value(&st);
    }
    if key.trim().is_empty() {
        *st = tmdb::EnrichStatus {
            running: false,
            finished: false,
            message: Some("Kein TMDB-Schlüssel hinterlegt. Trag ihn in den Einstellungen ein.".into()),
            ..Default::default()
        };
        return status_value(&st);
    }
    *st = tmdb::EnrichStatus {
        running: true,
        ..Default::default()
    };
    drop(st);

    let status = state.enrich.clone();
    let db_path = state.db_path.clone();
    let cache = state.cache_dir.clone();
    std::thread::spawn(move || {
        tmdb::run_enrich(&db_path, &cache, &key, status, force);
    });
    match state.enrich.lock() {
        Ok(st) => status_value(&st),
        Err(_) => json!({"running": true}),
    }
}

#[tauri::command(async)]
fn tmdb_search(
    state: tauri::State<AppState>,
    query: String,
    kind: Option<String>,
) -> Result<Value, String> {
    let key = {
        let conn = state.db.lock().map_err(lock_err)?;
        db::get_setting(&conn, "tmdb_key").unwrap_or_default()
    };
    if key.trim().is_empty() {
        return Err("Kein TMDB-Schlüssel hinterlegt. Trag ihn in den Einstellungen ein.".into());
    }
    let kind = kind.unwrap_or_else(|| "movie".into());
    off_thread(move || tmdb::search_json(&key, &kind, query.trim(), None))
}

#[tauri::command(async)]
fn tmdb_apply(
    state: tauri::State<AppState>,
    kind: String,
    reference: String,
    tmdb_id: i64,
) -> Result<(), String> {
    let key = {
        let conn = state.db.lock().map_err(lock_err)?;
        db::get_setting(&conn, "tmdb_key").unwrap_or_default()
    };
    let db_path = state.db_path.clone();
    let cache = state.cache_dir.clone();
    off_thread(move || -> Result<(), String> {
        let t = tmdb::Tmdb::new(&key)?;
        let conn = db::open(&db_path)?;
        if kind == "series" {
            tmdb::apply_series_by_id(&conn, &cache, &t, &reference, tmdb_id)
        } else {
            let item_id: i64 = reference
                .parse()
                .map_err(|_| "Ungültiger Film.".to_string())?;
            tmdb::apply_movie_by_id(&conn, &cache, &t, item_id, tmdb_id)
        }
    })
}

#[tauri::command(async)]
fn tmdb_clear(
    state: tauri::State<AppState>,
    kind: String,
    reference: String,
) -> Result<(), String> {
    let conn = state.db.lock().map_err(lock_err)?;
    tmdb::clear_meta(&conn, &kind, &reference)
}

// ---------- Speicherorte ----------

fn new_source_id() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("s{:x}{:x}", std::process::id(), nanos)
}

fn clean_local_path(raw: &str) -> String {
    let mut p = raw.trim().trim_matches('"').trim().to_string();
    while p.len() > 3 && (p.ends_with('\\') || p.ends_with('/')) {
        p.pop();
    }
    p
}

fn default_label(path: &str) -> String {
    let trimmed = path.trim_end_matches(['\\', '/']);
    let last = trimmed.rsplit(['\\', '/']).next().unwrap_or("").trim();
    let last = if last.is_empty() || last.ends_with(':') { "Ordner" } else { last };
    last.to_string()
}

#[tauri::command(async)]
fn add_folder_source(
    state: tauri::State<AppState>,
    path: String,
    label: Option<String>,
    recursive: Option<bool>,
    excludes: Option<Vec<String>>,
) -> Result<Value, String> {
    let path = clean_local_path(&path);
    if path.is_empty() {
        return Err("Bitte einen Ordner angeben.".into());
    }
    if net::is_unc(&path) {
        return Err("Netzwerkpfade bitte über „NAS verbinden“ eintragen.".into());
    }
    if !Path::new(&path).is_dir() {
        return Err(format!("Ordner nicht gefunden: {path}"));
    }
    let conn = state.db.lock().map_err(lock_err)?;
    let dup = db::list_sources_raw(&conn)?
        .iter()
        .any(|s| s.path.eq_ignore_ascii_case(&path));
    if dup {
        return Err("Dieser Ordner ist bereits eingetragen.".into());
    }
    let label = label
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .unwrap_or_else(|| default_label(&path));
    let src = Source {
        id: new_source_id(),
        kind: "folder".into(),
        path,
        label,
        host: None,
        username: None,
        share: None,
        enabled: true,
        recursive: recursive.unwrap_or(true),
        created_at: db::now(),
        last_scan_at: None,
        last_error: None,
        excludes: db::clean_excludes(excludes),
    };
    db::insert_source(&conn, &src)?;
    serde_json::to_value(&src).map_err(|e| e.to_string())
}

#[tauri::command(async)]
fn discover_nas() -> Result<Value, String> {
    off_thread(move || {
        let hosts = net::discover_hosts(3500);
        Ok(json!({ "hosts": hosts }))
    })
}

#[tauri::command(async)]
fn nas_connect(host: String, username: String, password: String) -> Result<Value, String> {
    let host = net::normalize_host(&host)?;
    let user = username.trim().to_string();
    off_thread(move || -> Result<Value, String> {
        net::connect_host(&host, &user, &password)?;
        match net::list_shares(&host) {
            Ok(shares) => Ok(json!({"host": host, "shares": shares, "message": Value::Null})),
            Err(e) => Ok(json!({
                "host": host,
                "shares": [],
                "message": format!("Anmeldung hat geklappt, aber die Freigaben konnten nicht automatisch gelesen werden. Bitte den Namen der Freigabe von Hand eintragen. ({e})")
            })),
        }
    })
}

#[tauri::command(async)]
fn nas_browse(
    host: String,
    username: String,
    password: String,
    share: String,
    subpath: String,
) -> Result<Value, String> {
    let host = net::normalize_host(&host)?;
    let share = net::normalize_share(&share)?;
    let user = username.trim().to_string();
    off_thread(move || {
        let (path, dirs) = net::browse(&host, &share, &user, &password, &subpath)?;
        Ok(json!({"path": path, "dirs": dirs}))
    })
}

#[tauri::command(async)]
fn add_nas_source(
    state: tauri::State<AppState>,
    host: String,
    username: String,
    password: String,
    share: String,
    subpath: String,
    label: Option<String>,
    recursive: Option<bool>,
    excludes: Option<Vec<String>>,
) -> Result<Value, String> {
    let host = net::normalize_host(&host)?;
    let share = net::normalize_share(&share)?;
    let user = username.trim().to_string();
    let sub = net::normalize_subpath(&subpath)?;
    let root = net::unc_root(&host, &share);
    let path = net::join_unc(&root, &sub);
    let pw = if password.is_empty() {
        net::load_password(&host, &user).unwrap_or_default()
    } else {
        password
    };
    {
        let (h, sh, u, p) = (host.clone(), share.clone(), user.clone(), pw.clone());
        off_thread(move || net::connect_share(&h, &sh, &u, &p))?;
    }
    let conn = state.db.lock().map_err(lock_err)?;
    let dup = db::list_sources_raw(&conn)?
        .iter()
        .any(|s| s.kind == "nas" && (s.path.eq_ignore_ascii_case(&path) || s.host.as_deref().map(|h| h.eq_ignore_ascii_case(&host)).unwrap_or(false) && s.share.as_deref().map(|s2| s2.eq_ignore_ascii_case(&share)).unwrap_or(false) && s.path.eq_ignore_ascii_case(&path)));
    if dup {
        return Err("Dieser Ordner auf dem NAS ist bereits eingetragen.".into());
    }
    net::save_password(&host, &user, &pw)?;
    let label = label
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .unwrap_or_else(|| {
            if sub.is_empty() {
                share.clone()
            } else {
                default_label(&sub)
            }
        });
    let src = Source {
        id: new_source_id(),
        kind: "nas".into(),
        path,
        label,
        host: Some(host),
        username: Some(user),
        share: Some(share),
        enabled: true,
        recursive: recursive.unwrap_or(true),
        created_at: db::now(),
        last_scan_at: None,
        last_error: None,
        excludes: db::clean_excludes(excludes),
    };
    db::insert_source(&conn, &src)?;
    serde_json::to_value(&src).map_err(|e| e.to_string())
}

#[tauri::command(async)]
fn list_sources(state: tauri::State<AppState>) -> Result<Vec<Value>, String> {
    let conn = state.db.lock().map_err(lock_err)?;
    db::list_sources(&conn)
}

#[tauri::command(async)]
fn update_source(
    state: tauri::State<AppState>,
    id: String,
    label: Option<String>,
    enabled: Option<bool>,
    recursive: Option<bool>,
    excludes: Option<Vec<String>>,
) -> Result<(), String> {
    let conn = state.db.lock().map_err(lock_err)?;
    let label = label.map(|l| l.trim().to_string()).filter(|l| !l.is_empty());
    db::update_source(&conn, &id, label.as_deref(), enabled, recursive, excludes)
}

#[tauri::command(async)]
fn remove_source(state: tauri::State<AppState>, id: String) -> Result<(), String> {
    let (src, password_in_use) = {
        let conn = state.db.lock().map_err(lock_err)?;
        let src = db::get_source(&conn, &id)?;
        db::remove_source(&conn, &id)?;
        let still_used = match &src {
            Some(s) => match &s.host {
                Some(h) => db::list_sources_raw(&conn)?.iter().any(|o| {
                    o.host.as_deref() == Some(h.as_str()) && o.username == s.username
                }),
                None => true,
            },
            None => true,
        };
        (src, still_used)
    };
    if !password_in_use {
        if let Some(s) = src {
            if let Some(host) = s.host {
                net::delete_password(&host, &s.username.unwrap_or_default());
            }
        }
    }
    Ok(())
}

// ---------- Player ----------

fn save_progress(state: &AppState, item_id: i64, pos: f64, dur: f64) {
    if let Ok(conn) = state.db.lock() {
        let _ = db::save_playback(&conn, item_id, pos, dur, db::now());
    }
}

fn open_item(state: &AppState, item_id: i64) -> Result<(), String> {
    let (info, volume, speed, pref_aid, pref_sid, track_ref) = {
        let conn = state.db.lock().map_err(lock_err)?;
        let info = db::item_player_info(&conn, item_id)?;
        let volume = db::get_setting(&conn, "volume")
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or(100.0);
        let speed = db::get_playback_speed(&conn, db::active_profile(&conn));
        let track_ref = if info["kind"].as_str() == Some("episode") {
            format!("series:{}", info["seriesKey"].as_str().unwrap_or(""))
        } else {
            format!("movie:{item_id}")
        };
        let (pref_aid, pref_sid) = db::load_track_pref(&conn, &track_ref);
        (info, volume, speed, pref_aid, pref_sid, track_ref)
    };
    let path = info["path"].as_str().unwrap_or("").to_string();

    // Bei NAS-Dateien: Verbindung mit gespeicherten Zugangsdaten sicherstellen
    if net::is_unc(&path) {
        if let Some((host, share)) = net::split_unc(&path) {
            let user = {
                let conn = state.db.lock().map_err(lock_err)?;
                db::list_sources_raw(&conn)?
                    .into_iter()
                    .find(|s| s.kind == "nas" && s.host.as_deref() == Some(host.as_str()))
                    .map(|s| s.username.unwrap_or_default())
            };
            if let Some(user) = user {
                off_thread(move || net::ensure_source_connected(&host, &share, &user))?;
            }
        }
    }
    if !Path::new(&path).exists() {
        return Err(format!("Datei nicht gefunden: {path}"));
    }

    let subtitle_suggestions: Vec<Value> = scanner::find_subtitles(&path)
        .into_iter()
        .map(|c| json!({"path": c.path, "name": c.name, "label": c.label}))
        .collect();
    let session = player::Session {
        item_id,
        title: info["title"].as_str().unwrap_or("").to_string(),
        subtitle: info["subtitle"].as_str().unwrap_or("").to_string(),
        next_id: info["nextId"].as_i64(),
        prev_id: info["prevId"].as_i64(),
        series_key: info["seriesKey"].as_str().map(String::from),
        kind: info["kind"].as_str().unwrap_or("movie").to_string(),
        track_ref,
        pref_aid,
        pref_sid,
        subtitle_suggestions,
    };
    let start = info["start"].as_f64().unwrap_or(0.0);

    let mut p = state.player.lock().map_err(lock_err)?;
    if p.is_active() {
        if let Some((iid, pos, dur)) = p.close() {
            drop(p);
            save_progress(state, iid, pos, dur);
            p = state.player.lock().map_err(lock_err)?;
        }
    }
    p.open(session, &path, start, volume, speed)
}

#[tauri::command(async)]
fn player_layout(
    state: tauri::State<AppState>,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) -> Result<(), String> {
    let mut p = state.player.lock().map_err(lock_err)?;
    p.set_layout(x, y, width, height)
}

#[tauri::command(async)]
fn player_open(state: tauri::State<AppState>, item_id: i64) -> Result<(), String> {
    open_item(&state, item_id)
}

#[tauri::command(async)]
fn player_action(
    state: tauri::State<AppState>,
    action: String,
    value: Option<Value>,
) -> Result<(), String> {
    if action == "play_item" {
        let id = value
            .as_ref()
            .and_then(|v| v.as_i64())
            .ok_or_else(|| "Keine Folge angegeben.".to_string())?;
        return open_item(&state, id);
    }
    if action == "set_volume" {
        if let Some(v) = value.as_ref().and_then(|v| v.as_f64()) {
            if let Ok(conn) = state.db.lock() {
                let _ = db::set_setting(&conn, "volume", &format!("{:.0}", v.clamp(0.0, 130.0)));
            }
        }
    }
    if action == "set_speed" {
        let v = value.as_ref().and_then(|v| v.as_f64()).filter(|v| v.is_finite()).unwrap_or(1.0).clamp(0.25, 4.0);
        let mut p = state.player.lock().map_err(lock_err)?;
        let res = p.action("set_speed", Some(json!(v)));
        drop(p);
        if res.is_ok() {
            if let Ok(conn) = state.db.lock() {
                let profile = db::active_profile(&conn);
                let _ = db::set_playback_speed(&conn, profile, v);
            }
        }
        return res;
    }
    if action == "set_aid" || action == "set_sid" {
        let val = match value.as_ref() {
            Some(Value::Number(n)) => Some(n.to_string()),
            Some(Value::String(s)) => Some(s.clone()),
            _ => Some("no".to_string()),
        };
        let mut p = state.player.lock().map_err(lock_err)?;
        let res = p.action(&action, value);
        let key = p.track_ref();
        drop(p);
        if res.is_ok() {
            if let Some(key) = key {
                if let Ok(conn) = state.db.lock() {
                    let _ = db::set_track_pref(
                        &conn,
                        &key,
                        if action == "set_aid" { val.as_deref() } else { None },
                        if action == "set_sid" { val.as_deref() } else { None },
                    );
                }
            }
        }
        return res;
    }
    let mut p = state.player.lock().map_err(lock_err)?;
    p.action(&action, value)
}

#[tauri::command(async)]
fn player_state(state: tauri::State<AppState>) -> Result<Value, String> {
    let mut p = state.player.lock().map_err(lock_err)?;
    let now = db::now();
    let due = p.progress_due(now, false);
    let snap = p.snapshot();
    drop(p);
    if let Some((iid, pos, dur)) = due {
        save_progress(&state, iid, pos, dur);
    }
    Ok(snap)
}

#[tauri::command(async)]
fn player_close(state: tauri::State<AppState>) -> Result<(), String> {
    let mut p = state.player.lock().map_err(lock_err)?;
    let out = p.close();
    drop(p);
    if let Some((iid, pos, dur)) = out {
        save_progress(&state, iid, pos, dur);
    }
    Ok(())
}

// ---------- Gesehen, Merkzettel, Profile ----------

#[tauri::command(async)]
fn set_watched_many(
    state: tauri::State<AppState>,
    item_ids: Vec<i64>,
    watched: bool,
) -> Result<(), String> {
    let conn = state.db.lock().map_err(lock_err)?;
    db::set_watched_many(&conn, &item_ids, watched)
}

#[tauri::command(async)]
fn set_series_watched(
    state: tauri::State<AppState>,
    series_key: String,
    season: Option<i64>,
    watched: bool,
) -> Result<(), String> {
    let conn = state.db.lock().map_err(lock_err)?;
    db::set_series_watched(&conn, &series_key, season, watched)
}

#[tauri::command(async)]
fn reset_progress(state: tauri::State<AppState>, item_id: i64) -> Result<(), String> {
    let conn = state.db.lock().map_err(lock_err)?;
    db::reset_progress(&conn, item_id)
}

#[tauri::command(async)]
fn toggle_watchlist(
    state: tauri::State<AppState>,
    kind: String,
    reference: String,
    on: bool,
) -> Result<(), String> {
    let conn = state.db.lock().map_err(lock_err)?;
    db::set_watchlist(&conn, &kind, &reference, on)
}

#[tauri::command(async)]
fn category_create(state: tauri::State<AppState>, name: String) -> Result<i64, String> {
    let conn = state.db.lock().map_err(lock_err)?;
    db::create_category(&conn, &name)
}

#[tauri::command(async)]
fn category_rename(state: tauri::State<AppState>, id: i64, name: String) -> Result<(), String> {
    let conn = state.db.lock().map_err(lock_err)?;
    db::rename_category(&conn, id, &name)
}

#[tauri::command(async)]
fn category_delete(state: tauri::State<AppState>, id: i64) -> Result<(), String> {
    let conn = state.db.lock().map_err(lock_err)?;
    db::delete_category(&conn, id)
}

#[tauri::command(async)]
fn category_toggle_item(
    state: tauri::State<AppState>,
    category_id: i64,
    kind: String,
    reference: String,
    on: bool,
) -> Result<(), String> {
    let conn = state.db.lock().map_err(lock_err)?;
    db::set_category_item(&conn, category_id, &kind, &reference, on)
}

#[tauri::command(async)]
fn list_profiles(state: tauri::State<AppState>) -> Result<Value, String> {
    let conn = state.db.lock().map_err(lock_err)?;
    Ok(json!(db::list_profiles(&conn)?))
}

#[tauri::command(async)]
fn create_profile(state: tauri::State<AppState>, name: String) -> Result<Value, String> {
    let conn = state.db.lock().map_err(lock_err)?;
    db::create_profile(&conn, &name)?;
    Ok(settings_json(&conn))
}

#[tauri::command(async)]
fn rename_profile(state: tauri::State<AppState>, id: i64, name: String) -> Result<Value, String> {
    let conn = state.db.lock().map_err(lock_err)?;
    db::rename_profile(&conn, id, &name)?;
    Ok(settings_json(&conn))
}

#[tauri::command(async)]
fn delete_profile(state: tauri::State<AppState>, id: i64) -> Result<Value, String> {
    let conn = state.db.lock().map_err(lock_err)?;
    db::delete_profile(&conn, id)?;
    Ok(settings_json(&conn))
}

#[tauri::command(async)]
fn set_profile(state: tauri::State<AppState>, id: i64, pin: Option<String>) -> Result<Value, String> {
    let conn = state.db.lock().map_err(lock_err)?;
    if !db::verify_profile_pin(&conn, id, pin.as_deref().unwrap_or(""))? {
        return Err("PIN ist falsch.".into());
    }
    db::set_active_profile(&conn, id)?;
    Ok(settings_json(&conn))
}

#[tauri::command(async)]
fn set_profile_pin(
    state: tauri::State<AppState>,
    id: i64,
    current_pin: Option<String>,
    new_pin: Option<String>,
) -> Result<Value, String> {
    let conn = state.db.lock().map_err(lock_err)?;
    db::set_profile_pin(&conn, id, current_pin.as_deref(), new_pin.as_deref())?;
    Ok(settings_json(&conn))
}

#[tauri::command(async)]
fn set_profile_age(
    state: tauri::State<AppState>,
    id: i64,
    max_age: Option<i64>,
) -> Result<Value, String> {
    let conn = state.db.lock().map_err(lock_err)?;
    db::set_profile_max_age(&conn, id, max_age)?;
    Ok(settings_json(&conn))
}

#[tauri::command(async)]
fn search_all(state: tauri::State<AppState>, query: String) -> Result<Value, String> {
    let conn = state.db.lock().map_err(lock_err)?;
    db::global_search(&conn, &query)
}

// ---------- Übersicht, Cover, Export, Backup, Empfehlungen ----------

#[tauri::command(async)]
fn get_stats(state: tauri::State<AppState>) -> Result<Value, String> {
    let conn = state.db.lock().map_err(lock_err)?;
    db::stats(&conn)
}

#[tauri::command(async)]
fn pick_image(title: Option<String>) -> Result<Option<String>, String> {
    off_thread(move || {
        let mut d = rfd::FileDialog::new().add_filter("Bilder", &["jpg", "jpeg", "png", "webp"]);
        if let Some(t) = title {
            d = d.set_title(&t);
        }
        Ok(d.pick_file().map(|p| p.to_string_lossy().to_string()))
    })
}

#[tauri::command(async)]
fn set_custom_cover(
    state: tauri::State<AppState>,
    kind: String,
    reference: String,
    source_path: Option<String>,
) -> Result<(), String> {
    if kind != "movie" && kind != "series" {
        return Err("Ungültiger Eintrag.".into());
    }
    let ref_clean: String = reference
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .collect();
    let old = {
        let conn = state.db.lock().map_err(lock_err)?;
        db::get_custom_cover(&conn, &kind, &reference)
    };
    match source_path {
        Some(src) => {
            let p = Path::new(&src);
            if !p.is_file() {
                return Err("Bilddatei wurde nicht gefunden.".into());
            }
            let ext = p
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.to_lowercase())
                .unwrap_or_default();
            if !["jpg", "jpeg", "png", "webp"].contains(&ext.as_str()) {
                return Err("Bitte eine Bilddatei wählen (JPG, PNG oder WEBP).".into());
            }
            let dir = state.cache_dir.join("custom");
            fs::create_dir_all(&dir)
                .map_err(|e| format!("Cover-Ordner konnte nicht angelegt werden: {e}"))?;
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let dest = dir.join(format!("{kind}-{ref_clean}-{nanos}.{ext}"));
            fs::copy(p, &dest).map_err(|e| format!("Cover konnte nicht kopiert werden: {e}"))?;
            let dest_str = dest.to_string_lossy().to_string();
            let res = {
                let conn = state.db.lock().map_err(lock_err)?;
                db::set_custom_cover(&conn, &kind, &reference, Some(&dest_str))
            };
            if let Err(e) = res {
                let _ = fs::remove_file(&dest);
                return Err(e);
            }
            if let Some(old) = old {
                if !old.is_empty() {
                    let _ = fs::remove_file(old);
                }
            }
        }
        None => {
            {
                let conn = state.db.lock().map_err(lock_err)?;
                db::set_custom_cover(&conn, &kind, &reference, None)?;
            }
            if let Some(old) = old {
                if !old.is_empty() {
                    let _ = fs::remove_file(old);
                }
            }
        }
    }
    Ok(())
}

#[tauri::command(async)]
fn export_watchlist(state: tauri::State<AppState>, format: String) -> Result<Option<String>, String> {
    let (rows, is_csv) = {
        let conn = state.db.lock().map_err(lock_err)?;
        (db::watchlist_rows(&conn)?, format == "csv")
    };
    let content = if is_csv {
        db::watchlist_csv(&rows)
    } else {
        db::watchlist_text(&rows)
    };
    let (name, filter_name, exts): (&str, &str, &[&str]) = if is_csv {
        ("Merkzettel.csv", "CSV", &["csv"])
    } else {
        ("Merkzettel.txt", "Text", &["txt"])
    };
    let path = off_thread(move || {
        rfd::FileDialog::new()
            .set_title("Merkzettel exportieren")
            .add_filter(filter_name, exts)
            .set_file_name(name)
            .save_file()
    });
    let Some(path) = path else {
        return Ok(None);
    };
    if is_csv {
        let mut bytes = Vec::with_capacity(content.len() + 3);
        bytes.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
        bytes.extend_from_slice(content.as_bytes());
        fs::write(&path, bytes).map_err(|e| format!("Export fehlgeschlagen: {e}"))?;
    } else {
        fs::write(&path, content.as_bytes()).map_err(|e| format!("Export fehlgeschlagen: {e}"))?;
    }
    Ok(Some(path.to_string_lossy().to_string()))
}

#[tauri::command(async)]
fn backup_database(state: tauri::State<AppState>) -> Result<Option<String>, String> {
    let dest = off_thread(|| {
        rfd::FileDialog::new()
            .set_title("Backup speichern")
            .add_filter("MovieLibrary-Backup", &["db"])
            .set_file_name("MovieLibrary-Backup.db")
            .save_file()
    });
    let Some(dest) = dest else {
        return Ok(None);
    };
    let conn = state.db.lock().map_err(lock_err)?;
    db::backup_to(&conn, &dest)?;
    Ok(Some(dest.to_string_lossy().to_string()))
}

#[tauri::command(async)]
fn restore_database(state: tauri::State<AppState>) -> Result<Option<Value>, String> {
    let src = off_thread(|| {
        rfd::FileDialog::new()
            .set_title("Backup auswählen")
            .add_filter("MovieLibrary-Backup", &["db"])
            .pick_file()
    });
    let Some(src) = src else {
        return Ok(None);
    };
    let conn = state.db.lock().map_err(lock_err)?;
    let safety = state.data_dir.join("backup-vor-wiederherstellung.db");
    db::backup_to(&conn, &safety)?;
    db::restore_from(&conn, &src)?;
    Ok(Some(settings_json(&conn)))
}

#[tauri::command(async)]
fn get_recommendations(
    state: tauri::State<AppState>,
    kind: String,
    reference: String,
) -> Result<Value, String> {
    let key = {
        let conn = state.db.lock().map_err(lock_err)?;
        db::get_setting(&conn, "tmdb_key").unwrap_or_default()
    };
    if key.trim().is_empty() {
        return Err("Kein TMDB-Schlüssel hinterlegt.".into());
    }
    let db_path = state.db_path.clone();
    let cache = state.cache_dir.clone();
    off_thread(move || -> Result<Value, String> {
        let t = tmdb::Tmdb::new(&key)?;
        let conn = db::open(&db_path)?;
        let mut out: Vec<Value> = Vec::new();
        if kind == "series" {
            let tmdb_id = db::series_tmdb_id(&conn, &reference)?
                .ok_or_else(|| "Für diese Serie gibt es noch keine TMDB-Daten.".to_string())?;
            let list = tmdb::fetch_recommendations(&t, &cache, "series", tmdb_id)?;
            for mut rec in list {
                let rid = rec["tmdbId"].as_i64().unwrap_or(0);
                rec["seriesKey"] = match db::series_key_by_tmdb(&conn, rid)? {
                    Some(k) => json!(k),
                    None => Value::Null,
                };
                rec["movieId"] = Value::Null;
                out.push(rec);
            }
        } else {
            let item_id: i64 = reference.parse().map_err(|_| "Ungültiger Film.".to_string())?;
            let tmdb_id = db::movie_tmdb_id(&conn, item_id)?
                .ok_or_else(|| "Für diesen Film gibt es noch keine TMDB-Daten.".to_string())?;
            let list = tmdb::fetch_recommendations(&t, &cache, "movie", tmdb_id)?;
            for mut rec in list {
                let rid = rec["tmdbId"].as_i64().unwrap_or(0);
                rec["movieId"] = match db::movie_id_by_tmdb(&conn, rid)? {
                    Some(id) => json!(id),
                    None => Value::Null,
                };
                rec["seriesKey"] = Value::Null;
                out.push(rec);
            }
        }
        Ok(json!(out))
    })
}

#[tauri::command(async)]
fn tmdb_collection(state: tauri::State<AppState>, reference: String) -> Result<Value, String> {
    let key = {
        let conn = state.db.lock().map_err(lock_err)?;
        db::get_setting(&conn, "tmdb_key").unwrap_or_default()
    };
    if key.trim().is_empty() {
        return Err("Kein TMDB-Schlüssel hinterlegt.".into());
    }
    let item_id: i64 = reference.parse().map_err(|_| "Ungültiger Film.".to_string())?;
    let db_path = state.db_path.clone();
    let cache = state.cache_dir.clone();
    off_thread(move || -> Result<Value, String> {
        let conn = db::open(&db_path)?;
        let Some((cid, name)) = db::movie_collection(&conn, item_id)? else {
            return Ok(Value::Null);
        };
        let t = tmdb::Tmdb::new(&key)?;
        let mut coll = tmdb::fetch_collection(&t, &cache, cid, &name)?;
        if let Some(parts) = coll["parts"].as_array_mut() {
            for p in parts.iter_mut() {
                let rid = p["tmdbId"].as_i64().unwrap_or(0);
                p["movieId"] = match db::movie_id_by_tmdb(&conn, rid)? {
                    Some(id) => json!(id),
                    None => Value::Null,
                };
            }
        }
        Ok(coll)
    })
}

// ---------- Fenster: Bild-in-Bild & Vollbild ----------

fn set_pip_mode(app: &tauri::AppHandle, state: &AppState, on: bool) -> Result<(), String> {
    let win = app
        .get_webview_window("main")
        .ok_or_else(|| "Hauptfenster nicht gefunden.".to_string())?;
    let mut restore = state.pip_restore.lock().map_err(lock_err)?;
    if on {
        if restore.is_none() {
            let pos = win.outer_position().map_err(|e| e.to_string())?;
            // set_size setzt die Inhaltsgröße (inner_size); deshalb diese merken,
            // damit das Fenster nach dem PiP exakt wieder gleich groß ist.
            let size = win.inner_size().map_err(|e| e.to_string())?;
            *restore = Some((pos.x, pos.y, size.width, size.height));
        }
        let w: u32 = 460;
        let h: u32 = 300;
        let mon = win
            .current_monitor()
            .ok()
            .flatten()
            .or_else(|| win.primary_monitor().ok().flatten());
        let _ = win.set_min_size(Some(tauri::Size::Logical(tauri::LogicalSize::new(320.0, 200.0))));
        win.set_always_on_top(true).map_err(|e| e.to_string())?;
        win.set_size(tauri::Size::Physical(tauri::PhysicalSize::new(w, h)))
            .map_err(|e| e.to_string())?;
        if let Some(m) = mon {
            let ms = m.size();
            let mp = m.position();
            let x = (mp.x + ms.width as i32 - w as i32 - 24).max(mp.x);
            let y = (mp.y + ms.height as i32 - h as i32 - 72).max(mp.y);
            let _ = win.set_position(tauri::Position::Physical(tauri::PhysicalPosition::new(x, y)));
        }
    } else {
        win.set_always_on_top(false).ok();
        let _ = win.set_min_size(Some(tauri::Size::Logical(tauri::LogicalSize::new(980.0, 640.0))));
        if let Some((x, y, w, h)) = restore.take() {
            if w > 0 && h > 0 {
                let _ = win.set_size(tauri::Size::Physical(tauri::PhysicalSize::new(w, h)));
            }
            let _ = win.set_position(tauri::Position::Physical(tauri::PhysicalPosition::new(x, y)));
        }
    }
    Ok(())
}

#[tauri::command(async)]
fn set_pip(
    app: tauri::AppHandle,
    state: tauri::State<AppState>,
    on: bool,
) -> Result<(), String> {
    set_pip_mode(&app, &state, on)
}

#[tauri::command(async)]
fn set_fullscreen(
    app: tauri::AppHandle,
    state: tauri::State<AppState>,
    on: bool,
) -> Result<(), String> {
    if on {
        let _ = set_pip_mode(&app, &state, false);
    }
    if let Some(win) = app.get_webview_window("main") {
        win.set_fullscreen(on).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command(async)]
fn toggle_fullscreen(app: tauri::AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("main") {
        let fs = win.is_fullscreen().unwrap_or(false);
        win.set_fullscreen(!fs).map_err(|e| e.to_string())?;
    }
    Ok(())
}

// ---------- Doppelte Filme entfernen ----------

#[cfg(windows)]
fn recycle_file(path: &str) -> Result<(), String> {
    use windows_sys::Win32::UI::Shell::{
        SHFileOperationW, SHFILEOPSTRUCTW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI,
        FOF_SILENT, FO_DELETE,
    };
    let mut from = wide(path);
    from.push(0);
    let mut op: SHFILEOPSTRUCTW = unsafe { std::mem::zeroed() };
    op.wFunc = FO_DELETE;
    op.pFrom = from.as_ptr();
    op.fFlags = (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT) as u16;
    let code = unsafe { SHFileOperationW(&mut op) };
    if code != 0 {
        return Err(format!(
            "Datei konnte nicht in den Papierkorb verschoben werden (Code {code})."
        ));
    }
    if op.fAnyOperationsAborted != 0 {
        return Err("Verschieben in den Papierkorb wurde abgebrochen.".into());
    }
    Ok(())
}

#[cfg(not(windows))]
fn recycle_file(_path: &str) -> Result<(), String> {
    Err("Papierkorb wird nur unter Windows unterstützt.".into())
}

/// Entfernt eine Filmdatei (Papierkorb oder endgültig) und den zugehörigen Bibliothekseintrag.
#[tauri::command(async)]
fn delete_movie(
    state: tauri::State<AppState>,
    item_id: i64,
    permanent: bool,
) -> Result<Value, String> {
    let (path, kind) = {
        let conn = state.db.lock().map_err(lock_err)?;
        match db::item_path_kind(&conn, item_id)? {
            Some((p, k)) => (p, k),
            None => return Err("Film wurde nicht gefunden.".into()),
        }
    };
    if kind != "movie" {
        return Err("Nur Filme können hier entfernt werden.".into());
    }
    if !Path::new(&path).is_file() {
        return Err(format!("Datei wurde nicht gefunden: {path}"));
    }
    if permanent {
        fs::remove_file(&path).map_err(|e| format!("Datei konnte nicht gelöscht werden: {e}"))?;
    } else {
        recycle_file(&path)?;
    }
    let conn = state.db.lock().map_err(lock_err)?;
    db::delete_movie_row(&conn, item_id)?;
    Ok(json!({"path": path, "permanent": permanent}))
}

// ---------- Automatische Ordnerüberwachung ----------

/// Beobachtet alle aktiven Speicherorte und liest die Bibliothek bei Änderungen neu ein.
fn start_folder_watcher(app: tauri::AppHandle) {
    use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
    std::thread::spawn(move || {
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        let mut watchers: Vec<RecommendedWatcher> = Vec::new();
        let mut sig = String::new();
        let mut dirty = false;
        let mut last_ev = Instant::now();
        let mut last_check = Instant::now() - std::time::Duration::from_secs(5);
        loop {
            if last_check.elapsed().as_secs() >= 2 {
                last_check = Instant::now();
                if let Some(state) = app.try_state::<AppState>() {
                    let sources: Vec<Source> = state
                        .db
                        .lock()
                        .ok()
                        .and_then(|c| db::list_sources_raw(&c).ok())
                        .unwrap_or_default()
                        .into_iter()
                        .filter(|s| s.enabled)
                        .collect();
                    let new_sig = sources
                        .iter()
                        .map(|s| format!("{}|{}|{}", s.id, s.path, s.recursive))
                        .collect::<Vec<_>>()
                        .join("\n");
                    if new_sig != sig {
                        sig = new_sig;
                        watchers.clear();
                        for s in &sources {
                            let t = tx.clone();
                            let cb = move |res: notify::Result<notify::Event>| {
                                if let Ok(ev) = res {
                                    if !matches!(ev.kind, EventKind::Access(_)) {
                                        let _ = t.send(());
                                    }
                                }
                            };
                            if let Ok(mut w) = RecommendedWatcher::new(cb, notify::Config::default()) {
                                let mode = if s.recursive {
                                    RecursiveMode::Recursive
                                } else {
                                    RecursiveMode::NonRecursive
                                };
                                if w.watch(Path::new(&s.path), mode).is_ok() {
                                    watchers.push(w);
                                }
                            }
                        }
                    }
                }
            }
            match rx.recv_timeout(std::time::Duration::from_millis(300)) {
                Ok(_) => {
                    dirty = true;
                    last_ev = Instant::now();
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(_) => break,
            }
            if dirty && last_ev.elapsed().as_millis() >= 2000 {
                let Some(state) = app.try_state::<AppState>() else {
                    continue;
                };
                if state.scan_busy.swap(true, Ordering::SeqCst) {
                    continue;
                }
                let res = scan_sources(&state);
                state.scan_busy.store(false, Ordering::SeqCst);
                dirty = false;
                if let Ok(v) = res {
                    let added = v["added"].as_u64().unwrap_or(0);
                    let removed = v["removed"].as_u64().unwrap_or(0);
                    let updated = v["updated"].as_u64().unwrap_or(0);
                    if added > 0 || removed > 0 || updated > 0 {
                        let _ = app.emit(
                            "library-changed",
                            json!({"added": added, "removed": removed, "updated": updated}),
                        );
                    }
                }
            }
        }
    });
}

// ---------- Dateien & Daten ----------

#[cfg(windows)]
fn shell_open(file: &str, params: Option<&str>) -> Result<(), String> {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let op = wide("open");
    let f = wide(file);
    let p = params.map(wide);
    let r = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            op.as_ptr(),
            f.as_ptr(),
            p.as_ref().map(|v| v.as_ptr()).unwrap_or(std::ptr::null()),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if (r as isize) <= 32 {
        Err(format!("Öffnen fehlgeschlagen (Code {}).", r as isize))
    } else {
        Ok(())
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[tauri::command(async)]
fn open_external(path: String) -> Result<(), String> {
    if !Path::new(&path).exists() {
        return Err(format!("Datei nicht gefunden: {path}"));
    }
    shell_open(&path, None)
}

#[tauri::command(async)]
fn reveal_in_explorer(path: String) -> Result<(), String> {
    let p = Path::new(&path);
    if p.exists() {
        shell_open("explorer.exe", Some(&format!("/select,\"{path}\"")))
    } else if let Some(dir) = p.parent() {
        if dir.exists() {
            shell_open(&dir.to_string_lossy(), None)
        } else {
            Err("Ordner nicht gefunden.".into())
        }
    } else {
        Err("Ordner nicht gefunden.".into())
    }
}

#[tauri::command(async)]
fn open_data_dir(state: tauri::State<AppState>) -> Result<(), String> {
    let dir = state.data_dir.to_string_lossy().to_string();
    shell_open(&dir, None)
}

#[tauri::command(async)]
fn clear_history(state: tauri::State<AppState>) -> Result<(), String> {
    let conn = state.db.lock().map_err(lock_err)?;
    db::clear_history(&conn)
}

#[tauri::command(async)]
fn clear_favorites(state: tauri::State<AppState>) -> Result<(), String> {
    let conn = state.db.lock().map_err(lock_err)?;
    db::clear_favorites(&conn)
}

#[tauri::command(async)]
fn reset_library(state: tauri::State<AppState>) -> Result<(), String> {
    let conn = state.db.lock().map_err(lock_err)?;
    db::reset_library(&conn)
}

#[tauri::command(async)]
fn clear_image_cache(state: tauri::State<AppState>) -> Result<(), String> {
    let conn = state.db.lock().map_err(lock_err)?;
    db::clear_meta_and_images(&conn)?;
    drop(conn);
    for sub in ["posters", "backdrops", "stills"] {
        let dir = state.cache_dir.join(sub);
        if dir.exists() {
            let _ = fs::remove_dir_all(&dir);
        }
        let _ = fs::create_dir_all(&dir);
    }
    Ok(())
}

// ---------- Cover-Bilder für die Oberfläche ----------

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    let hex = |c: u8| -> Option<u8> {
        match c {
            b'0'..=b'9' => Some(c - b'0'),
            b'a'..=b'f' => Some(c - b'a' + 10),
            b'A'..=b'F' => Some(c - b'A' + 10),
            _ => None,
        }
    };
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2])) {
                out.push(h * 16 + l);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn serve_cover(request: &tauri::http::Request<Vec<u8>>) -> tauri::http::Response<Vec<u8>> {
    let not_found = || {
        tauri::http::Response::builder()
            .status(404)
            .body(Vec::new())
            .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()))
    };
    let raw = request.uri().path().trim_start_matches('/');
    let decoded = percent_decode(raw);
    if decoded.is_empty() || decoded.contains("..") {
        return not_found();
    }
    let path = PathBuf::from(&decoded);
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_lowercase())
        .unwrap_or_default();
    let mime = match ext.as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        "gif" => "image/gif",
        _ => return not_found(),
    };
    match fs::read(&path) {
        Ok(bytes) => tauri::http::Response::builder()
            .status(200)
            .header("Content-Type", mime)
            .header("Cache-Control", "no-cache")
            .body(bytes)
            .unwrap_or_else(|_| not_found()),
        Err(_) => not_found(),
    }
}

pub fn run() {
    tauri::Builder::default()
        .register_uri_scheme_protocol("cover", |_ctx, request| serve_cover(&request))
        .setup(|app| {
            let to_box = |e: String| -> Box<dyn std::error::Error> { e.into() };
            let data_dir = app.path().app_data_dir().map_err(|e| to_box(e.to_string()))?;
            fs::create_dir_all(&data_dir).map_err(|e| to_box(e.to_string()))?;
            let cache_dir = data_dir.join("cache");
            for sub in ["posters", "backdrops", "stills"] {
                fs::create_dir_all(cache_dir.join(sub)).map_err(|e| to_box(e.to_string()))?;
            }
            let db_path = data_dir.join("library.db");
            let conn = db::open(&db_path).map_err(to_box)?;
            let player = player::Player::new(app.handle().clone(), data_dir.clone());
            app.manage(AppState {
                data_dir,
                db_path,
                cache_dir,
                db: Arc::new(Mutex::new(conn)),
                player: Arc::new(Mutex::new(player)),
                enrich: Arc::new(Mutex::new(tmdb::EnrichStatus::default())),
                scan_busy: Arc::new(AtomicBool::new(false)),
                scan: Arc::new(Mutex::new(ScanStatus::default())),
                pip_restore: Arc::new(Mutex::new(None)),
            });
            start_folder_watcher(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_app_info,
            get_settings,
            set_settings,
            set_language,
            check_update,
            install_update,
            tmdb_check,
            pick_folder,
            get_library,
            get_series,
            toggle_favorite,
            set_watched,
            scan_library,
            scan_status,
            enrich_status,
            start_enrich,
            tmdb_search,
            tmdb_apply,
            tmdb_clear,
            add_folder_source,
            discover_nas,
            nas_connect,
            nas_browse,
            add_nas_source,
            list_sources,
            update_source,
            remove_source,
            player_layout,
            player_open,
            player_action,
            player_state,
            player_close,
            open_external,
            reveal_in_explorer,
            open_data_dir,
            clear_history,
            clear_favorites,
            reset_library,
            clear_image_cache,
            set_watched_many,
            set_series_watched,
            reset_progress,
            toggle_watchlist,
            category_create,
            category_rename,
            category_delete,
            category_toggle_item,
            list_profiles,
            create_profile,
            rename_profile,
            delete_profile,
            set_profile,
            set_profile_pin,
            set_profile_age,
            search_all,
            delete_movie,
            set_pip,
            set_fullscreen,
            toggle_fullscreen,
            get_stats,
            pick_image,
            set_custom_cover,
            export_watchlist,
            backup_database,
            restore_database,
            get_recommendations,
            tmdb_collection,
        ])
        .build(tauri::generate_context!())
        .expect("Fehler beim Start von MovieLibrary")
        .run(|app_handle, event| {
            if let tauri::RunEvent::Exit = event {
                if let Some(state) = app_handle.try_state::<AppState>() {
                    let mut p = match state.player.lock() {
                        Ok(p) => p,
                        Err(_) => return,
                    };
                    if let Some((iid, pos, dur)) = p.close() {
                        drop(p);
                        save_progress(&state, iid, pos, dur);
                    }
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_local_paths_and_labels() {
        assert_eq!(clean_local_path("  \"D:\\Filme\\\"  "), "D:\\Filme");
        assert_eq!(clean_local_path("C:\\"), "C:\\");
        assert_eq!(default_label("D:\\Mediathek\\Filme"), "Filme");
        assert_eq!(default_label("D:\\"), "Ordner");
    }

    #[test]
    fn cover_percent_decode_handles_umlauts() {
        assert_eq!(
            percent_decode("C%3A%5CFilme%5CGr%C3%BC%C3%9Fe.jpg"),
            "C:\\Filme\\Grüße.jpg"
        );
    }
}
