// Datenbank (SQLite) für die Film- und Serienbibliothek.

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS sources (
  id TEXT PRIMARY KEY,
  kind TEXT NOT NULL DEFAULT 'folder',
  path TEXT NOT NULL,
  label TEXT NOT NULL,
  host TEXT,
  username TEXT,
  share TEXT,
  enabled INTEGER NOT NULL DEFAULT 1,
  recursive INTEGER NOT NULL DEFAULT 1,
  created_at INTEGER NOT NULL,
  last_scan_at INTEGER,
  last_error TEXT,
  excludes TEXT
);
CREATE TABLE IF NOT EXISTS items (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  source_id TEXT NOT NULL,
  kind TEXT NOT NULL,
  path TEXT NOT NULL UNIQUE,
  dir TEXT NOT NULL,
  filename TEXT NOT NULL,
  size INTEGER NOT NULL DEFAULT 0,
  mtime INTEGER NOT NULL DEFAULT 0,
  title TEXT NOT NULL,
  year INTEGER,
  season INTEGER,
  episode INTEGER,
  series_key TEXT,
  lang TEXT NOT NULL DEFAULT 'unknown',
  resolution TEXT,
  cover TEXT,
  missing INTEGER NOT NULL DEFAULT 0,
  added_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_items_source ON items(source_id);
CREATE INDEX IF NOT EXISTS idx_items_series ON items(series_key);
CREATE TABLE IF NOT EXISTS profiles (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  pin TEXT,
  max_age INTEGER
);
CREATE TABLE IF NOT EXISTS movie_meta (
  item_id INTEGER PRIMARY KEY,
  tmdb_id INTEGER,
  title TEXT,
  overview TEXT,
  poster TEXT,
  backdrop TEXT,
  year INTEGER,
  rating REAL,
  runtime INTEGER,
  genres TEXT,
  trailer TEXT,
  cast_json TEXT,
  directors TEXT,
  collection_id INTEGER,
  collection_name TEXT,
  collection_poster TEXT,
  age_rating INTEGER,
  not_found INTEGER NOT NULL DEFAULT 0,
  updated_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS series (
  key TEXT PRIMARY KEY,
  parsed_title TEXT NOT NULL,
  parsed_year INTEGER,
  tmdb_id INTEGER,
  name TEXT,
  overview TEXT,
  poster TEXT,
  backdrop TEXT,
  genres TEXT,
  rating REAL,
  first_air TEXT,
  trailer TEXT,
  cast_json TEXT,
  creators TEXT,
  status TEXT,
  last_air TEXT,
  age_rating INTEGER,
  not_found INTEGER NOT NULL DEFAULT 0,
  updated_at INTEGER
);
CREATE TABLE IF NOT EXISTS episode_meta (
  series_key TEXT NOT NULL,
  season INTEGER NOT NULL,
  episode INTEGER NOT NULL,
  name TEXT,
  overview TEXT,
  still TEXT,
  air_date TEXT,
  runtime INTEGER,
  PRIMARY KEY (series_key, season, episode)
);
CREATE TABLE IF NOT EXISTS playback (
  profile_id INTEGER NOT NULL DEFAULT 1,
  item_id INTEGER NOT NULL,
  position REAL NOT NULL DEFAULT 0,
  duration REAL NOT NULL DEFAULT 0,
  watched INTEGER NOT NULL DEFAULT 0,
  updated_at INTEGER NOT NULL,
  PRIMARY KEY (profile_id, item_id)
);
CREATE TABLE IF NOT EXISTS favorites (
  profile_id INTEGER NOT NULL DEFAULT 1,
  kind TEXT NOT NULL,
  ref TEXT NOT NULL,
  added_at INTEGER NOT NULL,
  PRIMARY KEY (profile_id, kind, ref)
);
CREATE TABLE IF NOT EXISTS watchlist (
  profile_id INTEGER NOT NULL DEFAULT 1,
  kind TEXT NOT NULL,
  ref TEXT NOT NULL,
  added_at INTEGER NOT NULL,
  PRIMARY KEY (profile_id, kind, ref)
);
CREATE TABLE IF NOT EXISTS categories (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  profile_id INTEGER NOT NULL DEFAULT 1,
  name TEXT NOT NULL,
  created_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS category_items (
  category_id INTEGER NOT NULL,
  profile_id INTEGER NOT NULL DEFAULT 1,
  kind TEXT NOT NULL,
  ref TEXT NOT NULL,
  added_at INTEGER NOT NULL,
  PRIMARY KEY (category_id, kind, ref)
);
CREATE TABLE IF NOT EXISTS track_prefs (
  ref TEXT PRIMARY KEY,
  audio TEXT,
  subs TEXT
);
CREATE TABLE IF NOT EXISTS custom_covers (
  kind TEXT NOT NULL,
  ref TEXT NOT NULL,
  path TEXT NOT NULL,
  updated_at INTEGER NOT NULL,
  PRIMARY KEY (kind, ref)
);
"#;

fn table_has_column(conn: &Connection, table: &str, col: &str) -> bool {
    if let Ok(mut stmt) = conn.prepare(&format!("PRAGMA table_info({table})")) {
        if let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(1)) {
            return rows.flatten().any(|n| n == col);
        }
    }
    false
}

/// Rüstet ältere Datenbanken nach (neue Spalten, Profile).
fn migrate(conn: &Connection) {
    if !table_has_column(conn, "sources", "recursive") {
        let _ = conn.execute(
            "ALTER TABLE sources ADD COLUMN recursive INTEGER NOT NULL DEFAULT 1",
            [],
        );
    }
    if !table_has_column(conn, "playback", "profile_id") {
        let _ = conn.execute_batch(
            "ALTER TABLE playback RENAME TO playback_old;
             CREATE TABLE playback (
               profile_id INTEGER NOT NULL DEFAULT 1,
               item_id INTEGER NOT NULL,
               position REAL NOT NULL DEFAULT 0,
               duration REAL NOT NULL DEFAULT 0,
               watched INTEGER NOT NULL DEFAULT 0,
               updated_at INTEGER NOT NULL,
               PRIMARY KEY (profile_id, item_id)
             );
             INSERT OR IGNORE INTO playback(profile_id, item_id, position, duration, watched, updated_at)
               SELECT 1, item_id, position, duration, watched, updated_at FROM playback_old;
             DROP TABLE playback_old;",
        );
    }
    if !table_has_column(conn, "favorites", "profile_id") {
        let _ = conn.execute_batch(
            "ALTER TABLE favorites RENAME TO favorites_old;
             CREATE TABLE favorites (
               profile_id INTEGER NOT NULL DEFAULT 1,
               kind TEXT NOT NULL,
               ref TEXT NOT NULL,
               added_at INTEGER NOT NULL,
               PRIMARY KEY (profile_id, kind, ref)
             );
             INSERT OR IGNORE INTO favorites(profile_id, kind, ref, added_at)
               SELECT 1, kind, ref, added_at FROM favorites_old;
             DROP TABLE favorites_old;",
        );
    }
    for (table, col, ddl) in [
        ("movie_meta", "trailer", "ALTER TABLE movie_meta ADD COLUMN trailer TEXT"),
        ("movie_meta", "cast_json", "ALTER TABLE movie_meta ADD COLUMN cast_json TEXT"),
        ("movie_meta", "directors", "ALTER TABLE movie_meta ADD COLUMN directors TEXT"),
        ("series", "trailer", "ALTER TABLE series ADD COLUMN trailer TEXT"),
        ("series", "cast_json", "ALTER TABLE series ADD COLUMN cast_json TEXT"),
        ("series", "creators", "ALTER TABLE series ADD COLUMN creators TEXT"),
        ("sources", "excludes", "ALTER TABLE sources ADD COLUMN excludes TEXT"),
        ("profiles", "pin", "ALTER TABLE profiles ADD COLUMN pin TEXT"),
        ("series", "status", "ALTER TABLE series ADD COLUMN status TEXT"),
        ("series", "last_air", "ALTER TABLE series ADD COLUMN last_air TEXT"),
        ("profiles", "max_age", "ALTER TABLE profiles ADD COLUMN max_age INTEGER"),
        ("movie_meta", "collection_id", "ALTER TABLE movie_meta ADD COLUMN collection_id INTEGER"),
        ("movie_meta", "collection_name", "ALTER TABLE movie_meta ADD COLUMN collection_name TEXT"),
        ("movie_meta", "collection_poster", "ALTER TABLE movie_meta ADD COLUMN collection_poster TEXT"),
        ("movie_meta", "age_rating", "ALTER TABLE movie_meta ADD COLUMN age_rating INTEGER"),
        ("series", "age_rating", "ALTER TABLE series ADD COLUMN age_rating INTEGER"),
    ] {
        if !table_has_column(conn, table, col) {
            let _ = conn.execute(ddl, []);
        }
    }
    let _ = conn.execute(
        "INSERT OR IGNORE INTO profiles(id, name, created_at) VALUES(1, 'Standard', ?1)",
        params![now()],
    );
    let active_ok = get_setting(conn, "profile_id")
        .and_then(|v| v.parse::<i64>().ok())
        .map(|id| {
            conn.query_row("SELECT 1 FROM profiles WHERE id = ?1", params![id], |_| Ok(()))
                .optional()
                .ok()
                .flatten()
                .is_some()
        })
        .unwrap_or(false);
    if !active_ok {
        let first: Option<i64> = conn
            .query_row("SELECT id FROM profiles ORDER BY id ASC LIMIT 1", [], |r| r.get(0))
            .optional()
            .ok()
            .flatten();
        if let Some(id) = first {
            let _ = set_setting(conn, "profile_id", &id.to_string());
        }
    }
}

pub fn open(path: &Path) -> Result<Connection, String> {
    // Mehrere Speicherorte werden gleichzeitig gescannt. Deshalb bei kurzfristiger
    // Sperre (z. B. beim gleichzeitigen Öffnen) einige Male erneut versuchen.
    let mut last_err = String::new();
    for attempt in 0..6 {
        let conn = match Connection::open(path) {
            Ok(c) => c,
            Err(e) => {
                last_err = format!("Datenbank konnte nicht geöffnet werden: {e}");
                std::thread::sleep(std::time::Duration::from_millis(120));
                continue;
            }
        };
        conn.busy_timeout(std::time::Duration::from_secs(8)).ok();
        conn.pragma_update(None, "journal_mode", "WAL").ok();
        match conn.execute_batch(SCHEMA) {
            Ok(()) => {
                migrate(&conn);
                return Ok(conn);
            }
            Err(e) => {
                last_err = format!("Datenbank konnte nicht vorbereitet werden: {e}");
                if attempt < 5 {
                    std::thread::sleep(std::time::Duration::from_millis(150));
                }
            }
        }
    }
    Err(last_err)
}

#[cfg(test)]
pub fn open_memory() -> Connection {
    let conn = Connection::open_in_memory().expect("memory db");
    conn.execute_batch(SCHEMA).expect("schema");
    conn.execute(
        "INSERT OR IGNORE INTO profiles(id, name, created_at) VALUES(1, 'Standard', 1)",
        [],
    )
    .expect("profil");
    conn
}

// ---------- Einstellungen ----------

pub fn get_setting(conn: &Connection, key: &str) -> Option<String> {
    conn.query_row(
        "SELECT value FROM settings WHERE key = ?1",
        params![key],
        |r| r.get::<_, String>(0),
    )
    .optional()
    .ok()
    .flatten()
}

pub fn set_setting(conn: &Connection, key: &str, value: &str) -> Result<(), String> {
    conn.execute(
        "INSERT INTO settings(key, value) VALUES(?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )
    .map_err(|e| format!("Einstellung konnte nicht gespeichert werden: {e}"))?;
    Ok(())
}

// ---------- Speicherorte ----------

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Source {
    pub id: String,
    pub kind: String,
    pub path: String,
    pub label: String,
    pub host: Option<String>,
    pub username: Option<String>,
    pub share: Option<String>,
    pub enabled: bool,
    pub recursive: bool,
    pub created_at: i64,
    pub last_scan_at: Option<i64>,
    pub last_error: Option<String>,
    #[serde(default)]
    pub excludes: Vec<String>,
}

fn parse_excludes(raw: Option<String>) -> Vec<String> {
    raw.and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok())
        .unwrap_or_default()
}

/// Bereinigt ausgeschlossene Ordner: getrimmt, ohne Leerwerte, ohne Doppelte.
pub fn clean_excludes(list: Option<Vec<String>>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in list.unwrap_or_default() {
        let v = raw.trim().replace('/', "\\").trim_matches('\\').to_string();
        if v.is_empty() {
            continue;
        }
        if !out.iter().any(|x| x.eq_ignore_ascii_case(&v)) {
            out.push(v);
        }
    }
    out
}

fn map_source(r: &rusqlite::Row) -> rusqlite::Result<Source> {
    Ok(Source {
        id: r.get(0)?,
        kind: r.get(1)?,
        path: r.get(2)?,
        label: r.get(3)?,
        host: r.get(4)?,
        username: r.get(5)?,
        share: r.get(6)?,
        enabled: r.get::<_, i64>(7)? != 0,
        recursive: r.get::<_, i64>(8)? != 0,
        created_at: r.get(9)?,
        last_scan_at: r.get(10)?,
        last_error: r.get(11)?,
        excludes: parse_excludes(r.get(12)?),
    })
}

const SOURCE_COLS: &str =
    "id, kind, path, label, host, username, share, enabled, recursive, created_at, last_scan_at, last_error, excludes";

pub fn get_source(conn: &Connection, id: &str) -> Result<Option<Source>, String> {
    conn.query_row(
        &format!("SELECT {SOURCE_COLS} FROM sources WHERE id = ?1"),
        params![id],
        map_source,
    )
    .optional()
    .map_err(|e| format!("Speicherort konnte nicht gelesen werden: {e}"))
}

pub fn list_sources_raw(conn: &Connection) -> Result<Vec<Source>, String> {
    let mut stmt = conn
        .prepare(&format!(
            "SELECT {SOURCE_COLS} FROM sources ORDER BY created_at ASC"
        ))
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], map_source)
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    Ok(rows)
}

pub fn list_sources(conn: &Connection) -> Result<Vec<Value>, String> {
    let sources = list_sources_raw(conn)?;
    let mut out = Vec::new();
    for s in sources {
        let movies: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM items WHERE source_id = ?1 AND missing = 0 AND kind = 'movie'",
                params![s.id],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let episodes: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM items WHERE source_id = ?1 AND missing = 0 AND kind = 'episode'",
                params![s.id],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let mut v = serde_json::to_value(&s).map_err(|e| e.to_string())?;
        v["movieCount"] = json!(movies);
        v["episodeCount"] = json!(episodes);
        out.push(v);
    }
    Ok(out)
}

pub fn insert_source(conn: &Connection, s: &Source) -> Result<(), String> {
    conn.execute(
        "INSERT INTO sources(id, kind, path, label, host, username, share, enabled, recursive, created_at, last_scan_at, last_error, excludes)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
        params![
            s.id,
            s.kind,
            s.path,
            s.label,
            s.host,
            s.username,
            s.share,
            if s.enabled { 1 } else { 0 },
            if s.recursive { 1 } else { 0 },
            s.created_at,
            s.last_scan_at,
            s.last_error,
            serde_json::to_string(&s.excludes).unwrap_or_else(|_| "[]".into())
        ],
    )
    .map_err(|e| format!("Speicherort konnte nicht gespeichert werden: {e}"))?;
    Ok(())
}

pub fn update_source(
    conn: &Connection,
    id: &str,
    label: Option<&str>,
    enabled: Option<bool>,
    recursive: Option<bool>,
    excludes: Option<Vec<String>>,
) -> Result<(), String> {
    if let Some(label) = label {
        conn.execute(
            "UPDATE sources SET label = ?1 WHERE id = ?2",
            params![label, id],
        )
        .map_err(|e| e.to_string())?;
    }
    if let Some(enabled) = enabled {
        conn.execute(
            "UPDATE sources SET enabled = ?1 WHERE id = ?2",
            params![if enabled { 1 } else { 0 }, id],
        )
        .map_err(|e| e.to_string())?;
    }
    if let Some(recursive) = recursive {
        conn.execute(
            "UPDATE sources SET recursive = ?1 WHERE id = ?2",
            params![if recursive { 1 } else { 0 }, id],
        )
        .map_err(|e| e.to_string())?;
    }
    if let Some(excludes) = excludes {
        let clean = clean_excludes(Some(excludes));
        conn.execute(
            "UPDATE sources SET excludes = ?1 WHERE id = ?2",
            params![serde_json::to_string(&clean).unwrap_or_else(|_| "[]".into()), id],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn set_source_scan_result(
    conn: &Connection,
    id: &str,
    error: Option<&str>,
) -> Result<(), String> {
    conn.execute(
        "UPDATE sources SET last_scan_at = ?1, last_error = ?2 WHERE id = ?3",
        params![now(), error, id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn remove_source(conn: &Connection, id: &str) -> Result<(), String> {
    conn.execute("DELETE FROM items WHERE source_id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    conn.execute("DELETE FROM sources WHERE id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    cleanup_orphans(conn)?;
    Ok(())
}

/// Entfernt Metadaten, Fortschritt und Favoriten, die zu keinen Einträgen mehr gehören.
pub fn cleanup_orphans(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "DELETE FROM movie_meta WHERE item_id NOT IN (SELECT id FROM items WHERE kind = 'movie');
         DELETE FROM playback WHERE item_id NOT IN (SELECT id FROM items);
         DELETE FROM favorites WHERE kind = 'movie' AND CAST(ref AS INTEGER) NOT IN (SELECT id FROM items WHERE kind = 'movie');
         DELETE FROM favorites WHERE kind = 'series' AND ref NOT IN (SELECT DISTINCT series_key FROM items WHERE kind = 'episode' AND series_key IS NOT NULL);
         DELETE FROM watchlist WHERE kind = 'movie' AND CAST(ref AS INTEGER) NOT IN (SELECT id FROM items WHERE kind = 'movie');
         DELETE FROM watchlist WHERE kind = 'series' AND ref NOT IN (SELECT DISTINCT series_key FROM items WHERE kind = 'episode' AND series_key IS NOT NULL);
         DELETE FROM category_items WHERE category_id NOT IN (SELECT id FROM categories);
         DELETE FROM categories WHERE profile_id NOT IN (SELECT id FROM profiles);
         DELETE FROM category_items WHERE kind = 'movie' AND CAST(ref AS INTEGER) NOT IN (SELECT id FROM items WHERE kind = 'movie');
         DELETE FROM category_items WHERE kind = 'series' AND ref NOT IN (SELECT DISTINCT series_key FROM items WHERE kind = 'episode' AND series_key IS NOT NULL);
         DELETE FROM series WHERE key NOT IN (SELECT DISTINCT series_key FROM items WHERE kind = 'episode' AND series_key IS NOT NULL);
         DELETE FROM episode_meta WHERE series_key NOT IN (SELECT DISTINCT series_key FROM items WHERE kind = 'episode' AND series_key IS NOT NULL);
         DELETE FROM custom_covers WHERE kind = 'series' AND ref NOT IN (SELECT DISTINCT series_key FROM items WHERE kind = 'episode' AND series_key IS NOT NULL);
         DELETE FROM custom_covers WHERE kind = 'movie' AND CAST(ref AS INTEGER) NOT IN (SELECT id FROM items WHERE kind = 'movie');",
    )
    .map_err(|e| format!("Aufräumen fehlgeschlagen: {e}"))?;
    Ok(())
}

// ---------- Einträge ----------

#[derive(Clone, Debug)]
pub struct ItemRow {
    pub id: i64,
    pub source_id: String,
    pub kind: String,
    pub path: String,
    pub dir: String,
    pub filename: String,
    pub title: String,
    pub year: Option<i64>,
    pub season: Option<i64>,
    pub episode: Option<i64>,
    pub series_key: Option<String>,
    pub lang: String,
    pub resolution: Option<String>,
    pub cover: Option<String>,
    pub added_at: i64,
}

const ITEM_COLS: &str = "i.id, i.source_id, i.kind, i.path, i.dir, i.filename, i.title, i.year, i.season, i.episode, i.series_key, i.lang, i.resolution, i.cover, i.added_at";

fn map_item(r: &rusqlite::Row) -> rusqlite::Result<ItemRow> {
    Ok(ItemRow {
        id: r.get(0)?,
        source_id: r.get(1)?,
        kind: r.get(2)?,
        path: r.get(3)?,
        dir: r.get(4)?,
        filename: r.get(5)?,
        title: r.get(6)?,
        year: r.get(7)?,
        season: r.get(8)?,
        episode: r.get(9)?,
        series_key: r.get(10)?,
        lang: r.get(11)?,
        resolution: r.get(12)?,
        cover: r.get(13)?,
        added_at: r.get(14)?,
    })
}

#[derive(Clone, Debug, Default)]
pub struct MovieMeta {
    pub tmdb_id: Option<i64>,
    pub title: Option<String>,
    pub overview: Option<String>,
    pub poster: Option<String>,
    pub backdrop: Option<String>,
    pub year: Option<i64>,
    pub rating: Option<f64>,
    pub runtime: Option<i64>,
    pub genres: Vec<String>,
    pub trailer: Option<String>,
    pub cast: Vec<Value>,
    pub directors: Vec<String>,
    pub collection_id: Option<i64>,
    pub collection_name: Option<String>,
    pub age_rating: Option<i64>,
}

#[derive(Clone, Debug, Default)]
pub struct SeriesMeta {
    pub tmdb_id: Option<i64>,
    pub name: Option<String>,
    pub overview: Option<String>,
    pub poster: Option<String>,
    pub backdrop: Option<String>,
    pub genres: Vec<String>,
    pub rating: Option<f64>,
    pub first_air: Option<String>,
    pub trailer: Option<String>,
    pub cast: Vec<Value>,
    pub creators: Vec<String>,
    pub status: Option<String>,
    pub last_air: Option<String>,
    pub age_rating: Option<i64>,
}

#[derive(Clone, Debug, Default)]
pub struct EpisodeMeta {
    pub name: Option<String>,
    pub overview: Option<String>,
    pub still: Option<String>,
    pub air_date: Option<String>,
    pub runtime: Option<i64>,
}

#[derive(Clone, Copy, Debug)]
pub struct Playback {
    pub position: f64,
    pub duration: f64,
    pub watched: bool,
    pub updated_at: i64,
}

fn parse_genres(raw: Option<String>) -> Vec<String> {
    raw.and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok())
        .unwrap_or_default()
}

fn parse_values(raw: Option<String>) -> Vec<Value> {
    raw.and_then(|s| serde_json::from_str::<Vec<Value>>(&s).ok())
        .unwrap_or_default()
}

/// Aktives Nutzerprofil (ID); fällt auf das erste Profil zurück.
pub fn active_profile(conn: &Connection) -> i64 {
    get_setting(conn, "profile_id")
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(1)
}

fn year_of(date: &Option<String>) -> Option<i64> {
    date.as_deref()
        .and_then(|d| d.get(0..4))
        .and_then(|y| y.parse::<i64>().ok())
}

fn load_playback(conn: &Connection, profile: i64) -> HashMap<i64, Playback> {
    let mut map = HashMap::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT item_id, position, duration, watched, updated_at FROM playback WHERE profile_id = ?1",
    ) {
        if let Ok(rows) = stmt.query_map(params![profile], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                Playback {
                    position: r.get(1)?,
                    duration: r.get(2)?,
                    watched: r.get::<_, i64>(3)? != 0,
                    updated_at: r.get(4)?,
                },
            ))
        }) {
            for row in rows.flatten() {
                map.insert(row.0, row.1);
            }
        }
    }
    map
}

fn load_movie_meta(conn: &Connection) -> HashMap<i64, MovieMeta> {
    let mut map = HashMap::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT item_id, tmdb_id, title, overview, poster, backdrop, year, rating, runtime, genres, trailer, cast_json, directors, collection_id, collection_name, age_rating FROM movie_meta",
    ) {
        if let Ok(rows) = stmt.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                MovieMeta {
                    tmdb_id: r.get(1)?,
                    title: r.get(2)?,
                    overview: r.get(3)?,
                    poster: r.get(4)?,
                    backdrop: r.get(5)?,
                    year: r.get(6)?,
                    rating: r.get(7)?,
                    runtime: r.get(8)?,
                    genres: parse_genres(r.get(9)?),
                    trailer: r.get(10)?,
                    cast: parse_values(r.get(11)?),
                    directors: parse_genres(r.get(12)?),
                    collection_id: r.get(13)?,
                    collection_name: r.get(14)?,
                    age_rating: r.get(15)?,
                },
            ))
        }) {
            for row in rows.flatten() {
                map.insert(row.0, row.1);
            }
        }
    }
    map
}

fn load_series_meta(conn: &Connection) -> HashMap<String, SeriesMeta> {
    let mut map = HashMap::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT key, tmdb_id, name, overview, poster, backdrop, genres, rating, first_air, trailer, cast_json, creators, status, last_air, age_rating FROM series",
    ) {
        if let Ok(rows) = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                SeriesMeta {
                    tmdb_id: r.get(1)?,
                    name: r.get(2)?,
                    overview: r.get(3)?,
                    poster: r.get(4)?,
                    backdrop: r.get(5)?,
                    genres: parse_genres(r.get(6)?),
                    rating: r.get(7)?,
                    first_air: r.get(8)?,
                    trailer: r.get(9)?,
                    cast: parse_values(r.get(10)?),
                    creators: parse_genres(r.get(11)?),
                    status: r.get(12)?,
                    last_air: r.get(13)?,
                    age_rating: r.get(14)?,
                },
            ))
        }) {
            for row in rows.flatten() {
                map.insert(row.0, row.1);
            }
        }
    }
    map
}

fn load_episode_meta(conn: &Connection) -> HashMap<(String, i64, i64), EpisodeMeta> {
    let mut map = HashMap::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT series_key, season, episode, name, overview, still, air_date, runtime FROM episode_meta",
    ) {
        if let Ok(rows) = stmt.query_map([], |r| {
            Ok((
                (
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?,
                ),
                EpisodeMeta {
                    name: r.get(3)?,
                    overview: r.get(4)?,
                    still: r.get(5)?,
                    air_date: r.get(6)?,
                    runtime: r.get(7)?,
                },
            ))
        }) {
            for row in rows.flatten() {
                map.insert(row.0, row.1);
            }
        }
    }
    map
}

fn load_favorites(conn: &Connection, profile: i64) -> (HashSet<i64>, HashSet<String>) {
    let mut movies = HashSet::new();
    let mut series = HashSet::new();
    if let Ok(mut stmt) = conn.prepare("SELECT kind, ref FROM favorites WHERE profile_id = ?1") {
        if let Ok(rows) = stmt.query_map(params![profile], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        }) {
            for (kind, r) in rows.flatten() {
                if kind == "movie" {
                    if let Ok(id) = r.parse::<i64>() {
                        movies.insert(id);
                    }
                } else if kind == "series" {
                    series.insert(r);
                }
            }
        }
    }
    (movies, series)
}

fn load_watchlist(conn: &Connection, profile: i64) -> (HashSet<i64>, HashSet<String>) {
    let mut movies = HashSet::new();
    let mut series = HashSet::new();
    if let Ok(mut stmt) = conn.prepare("SELECT kind, ref FROM watchlist WHERE profile_id = ?1") {
        if let Ok(rows) = stmt.query_map(params![profile], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        }) {
            for (kind, r) in rows.flatten() {
                if kind == "movie" {
                    if let Ok(id) = r.parse::<i64>() {
                        movies.insert(id);
                    }
                } else if kind == "series" {
                    series.insert(r);
                }
            }
        }
    }
    (movies, series)
}

fn item_view(
    r: &ItemRow,
    meta: Option<&MovieMeta>,
    pb: Option<Playback>,
    fav: bool,
    wl: bool,
    custom_cover: Option<&str>,
) -> Value {
    let (title, year, overview, poster, backdrop, rating, runtime, genres, tmdb_id, trailer, cast, directors, age_rating) =
        match meta {
            Some(m) => (
                m.title
                    .clone()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| r.title.clone()),
                m.year.or(r.year),
                m.overview.clone(),
                custom_cover
                    .map(String::from)
                    .or_else(|| m.poster.clone())
                    .or_else(|| r.cover.clone()),
                m.backdrop.clone(),
                m.rating,
                m.runtime,
                m.genres.clone(),
                m.tmdb_id,
                m.trailer.clone(),
                m.cast.clone(),
                m.directors.clone(),
                m.age_rating,
            ),
            None => (
                r.title.clone(),
                r.year,
                None,
                custom_cover.map(String::from).or_else(|| r.cover.clone()),
                None,
                None,
                None,
                Vec::new(),
                None,
                None,
                Vec::new(),
                Vec::new(),
                None,
            ),
        };
    json!({
        "id": r.id,
        "kind": r.kind,
        "title": title,
        "parsedTitle": r.title,
        "year": year,
        "lang": r.lang,
        "resolution": r.resolution,
        "path": r.path,
        "dir": r.dir,
        "filename": r.filename,
        "sourceId": r.source_id,
        "addedAt": r.added_at,
        "overview": overview,
        "poster": poster,
        "backdrop": backdrop,
        "rating": rating,
        "runtime": runtime,
        "genres": genres,
        "tmdbId": tmdb_id,
        "trailer": trailer,
        "cast": cast,
        "directors": directors,
        "ageRating": age_rating,
        "seriesKey": r.series_key,
        "season": r.season,
        "episode": r.episode,
        "progress": pb.map(|p| json!({
            "position": p.position, "duration": p.duration, "watched": p.watched, "updatedAt": p.updated_at
        })),
        "lastPlayedAt": pb.map(|p| p.updated_at),
        "fav": fav,
        "wl": wl,
        "customCover": custom_cover.is_some(),
    })
}

fn episode_view(
    r: &ItemRow,
    sm: Option<&SeriesMeta>,
    em: Option<&EpisodeMeta>,
    pb: Option<Playback>,
    custom_poster: Option<&str>,
) -> Value {
    let mut v = item_view(r, None, pb, false, false, None);
    let series_title = sm
        .and_then(|s| s.name.clone())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| r.title.clone());
    let ep_name = em
        .and_then(|e| e.name.clone())
        .filter(|s| !s.trim().is_empty());
    let series_poster = custom_poster
        .map(String::from)
        .or_else(|| sm.and_then(|s| s.poster.clone()));
    v["seriesTitle"] = json!(series_title);
    v["seriesPoster"] = json!(series_poster);
    v["episodeTitle"] = json!(ep_name);
    v["episodeOverview"] = json!(em.and_then(|e| e.overview.clone()));
    v["still"] = json!(em.and_then(|e| e.still.clone()));
    v["airDate"] = json!(em.and_then(|e| e.air_date.clone()));
    v["epRuntime"] = json!(em.and_then(|e| e.runtime));
    v["poster"] = json!(series_poster.or_else(|| r.cover.clone()));
    v["displayTitle"] = json!(ep_name.unwrap_or_else(|| format!("Folge {}", r.episode.unwrap_or(0))));
    v
}

fn status_label_de(status: &str) -> String {
    if crate::lang::is_en() {
        return match status {
            "Returning Series" => "Returning".to_string(),
            "Ended" | "Canceled" | "Cancelled" => "Ended".to_string(),
            other => other.to_string(),
        };
    }
    match status {
        "Returning Series" => "Läuft noch".to_string(),
        "Ended" => "Beendet".to_string(),
        "Canceled" | "Cancelled" => "Abgebrochen".to_string(),
        "In Production" => "In Produktion".to_string(),
        "Planned" => "Geplant".to_string(),
        "Pilot" => "Pilot".to_string(),
        other => other.to_string(),
    }
}

fn custom_cover_key(kind: &str, reference: &str) -> (String, String) {
    (kind.to_string(), reference.to_string())
}

fn load_custom_covers(conn: &Connection) -> HashMap<(String, String), String> {
    let mut map = HashMap::new();
    if let Ok(mut stmt) = conn.prepare("SELECT kind, ref, path FROM custom_covers") {
        if let Ok(rows) = stmt.query_map([], |r| {
            Ok((
                (r.get::<_, String>(0)?, r.get::<_, String>(1)?),
                r.get::<_, String>(2)?,
            ))
        }) {
            for row in rows.flatten() {
                map.insert(row.0, row.1);
            }
        }
    }
    map
}

/// Setzt oder entfernt ein eigenes Cover für einen Film oder eine Serie.
pub fn set_custom_cover(
    conn: &Connection,
    kind: &str,
    reference: &str,
    path: Option<&str>,
) -> Result<(), String> {
    match path {
        Some(p) => {
            conn.execute(
                "INSERT INTO custom_covers(kind, ref, path, updated_at) VALUES(?1, ?2, ?3, ?4)
                 ON CONFLICT(kind, ref) DO UPDATE SET path = excluded.path, updated_at = excluded.updated_at",
                params![kind, reference, p, now()],
            )
            .map_err(|e| format!("Eigenes Cover konnte nicht gespeichert werden: {e}"))?;
        }
        None => {
            conn.execute(
                "DELETE FROM custom_covers WHERE kind = ?1 AND ref = ?2",
                params![kind, reference],
            )
            .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

pub fn get_custom_cover(conn: &Connection, kind: &str, reference: &str) -> Option<String> {
    conn.query_row(
        "SELECT path FROM custom_covers WHERE kind = ?1 AND ref = ?2",
        params![kind, reference],
        |r| r.get::<_, String>(0),
    )
    .optional()
    .ok()
    .flatten()
}

fn series_view(
    key: &str,
    eps: &[ItemRow],
    sm: Option<&SeriesMeta>,
    episode_meta: &HashMap<(String, i64, i64), EpisodeMeta>,
    playback: &HashMap<i64, Playback>,
    fav: bool,
    wl: bool,
    custom_cover: Option<&str>,
) -> Value {
    let de = eps
        .iter()
        .filter(|e| e.lang == "de" || e.lang == "both")
        .count();
    let en = eps
        .iter()
        .filter(|e| e.lang == "en" || e.lang == "both")
        .count();
    let lang = if de > 0 && en > 0 {
        "both"
    } else if de > 0 {
        "de"
    } else if en > 0 {
        "en"
    } else {
        "unknown"
    };
    let seasons: BTreeSet<i64> = eps.iter().filter_map(|e| e.season).collect();
    let watched = eps
        .iter()
        .filter(|e| playback.get(&e.id).map(|p| p.watched).unwrap_or(false))
        .count();
    let started = eps
        .iter()
        .filter(|e| {
            playback
                .get(&e.id)
                .map(|p| !p.watched && p.position > 0.0)
                .unwrap_or(false)
        })
        .count();
    let last_played = eps
        .iter()
        .filter_map(|e| playback.get(&e.id).map(|p| p.updated_at))
        .max();
    let runtime: i64 = eps
        .iter()
        .filter_map(|e| {
            e.season.zip(e.episode).and_then(|(s, ep)| {
                episode_meta
                    .get(&(key.to_string(), s, ep))
                    .and_then(|m| m.runtime)
            })
        })
        .sum();
    let added_at = eps.iter().map(|e| e.added_at).max().unwrap_or(0);
    let parsed_title = eps
        .first()
        .map(|e| e.title.clone())
        .unwrap_or_else(|| key.to_string());
    let parsed_year = eps.iter().find_map(|e| e.year);
    let title = sm
        .and_then(|s| s.name.clone())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(parsed_title.clone());
    let year = sm.and_then(|s| year_of(&s.first_air)).or(parsed_year);
    // Nächste ungesehene Folge (nach Staffel und Folge sortiert) für die Serienkarte
    let mut ordered: Vec<&ItemRow> = eps.iter().collect();
    ordered.sort_by(|a, b| {
        (a.season.unwrap_or(0), a.episode.unwrap_or(0))
            .cmp(&(b.season.unwrap_or(0), b.episode.unwrap_or(0)))
            .then_with(|| a.filename.cmp(&b.filename))
    });
    let next_ep = ordered
        .iter()
        .find(|e| !playback.get(&e.id).map(|p| p.watched).unwrap_or(false));
    let next_up = next_ep.map(|e| {
        let ep_title = e
            .season
            .zip(e.episode)
            .and_then(|(s, n)| episode_meta.get(&(key.to_string(), s, n)))
            .and_then(|m| m.name.clone())
            .filter(|s| !s.trim().is_empty());
        json!({"itemId": e.id, "season": e.season, "episode": e.episode, "episodeTitle": ep_title})
    });
    let status = sm.and_then(|s| s.status.clone());
    let status_label = status.as_deref().map(status_label_de);
    json!({
        "key": key,
        "title": title,
        "parsedTitle": parsed_title,
        "year": year,
        "lang": lang,
        "seasons": seasons.len(),
        "episodes": eps.len(),
        "watched": watched,
        "started": started,
        "addedAt": added_at,
        "lastPlayedAt": last_played,
        "runtime": if runtime > 0 { Some(runtime) } else { None },
        "path": eps.first().map(|e| e.path.clone()),
        "poster": custom_cover
            .map(String::from)
            .or_else(|| sm.and_then(|s| s.poster.clone())),
        "backdrop": sm.and_then(|s| s.backdrop.clone()),
        "overview": sm.and_then(|s| s.overview.clone()),
        "genres": sm.map(|s| s.genres.clone()).unwrap_or_default(),
        "rating": sm.and_then(|s| s.rating),
        "tmdbId": sm.and_then(|s| s.tmdb_id),
        "firstAir": sm.and_then(|s| s.first_air.clone()),
        "status": status,
        "statusLabel": status_label,
        "lastAir": sm.and_then(|s| s.last_air.clone()),
        "ageRating": sm.and_then(|s| s.age_rating),
        "newToday": [],
        "trailer": sm.and_then(|s| s.trailer.clone()),
        "cast": sm.map(|s| s.cast.clone()).unwrap_or_default(),
        "creators": sm.map(|s| s.creators.clone()).unwrap_or_default(),
        "nextUp": next_up,
        "customCover": custom_cover.is_some(),
        "fav": fav,
        "wl": wl,
    })
}

fn query_items(conn: &Connection, sql: &str) -> Result<Vec<ItemRow>, String> {
    let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], map_item)
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    Ok(rows)
}

pub fn library(conn: &Connection) -> Result<Value, String> {
    let profile = active_profile(conn);
    let (fav_movies, fav_series) = load_favorites(conn, profile);
    let (wl_movies, wl_series) = load_watchlist(conn, profile);
    let playback = load_playback(conn, profile);
    let movie_meta = load_movie_meta(conn);
    let series_meta = load_series_meta(conn);
    let episode_meta = load_episode_meta(conn);
    let custom_covers = load_custom_covers(conn);
    let categories = load_categories(conn, profile)?;
    let category_count = categories.len();
    let (movie_cats, series_cats) = load_category_links(conn, profile)?;
    let max_age = profile_max_age(conn, profile);
    let visible_series_keys: HashSet<String> = series_meta
        .iter()
        .filter(|(_, sm)| visible_for_age(sm.age_rating, max_age))
        .map(|(k, _)| k.clone())
        .collect();

    let movie_rows = query_items(
        conn,
        &format!("SELECT {ITEM_COLS} FROM items i WHERE i.kind = 'movie' AND i.missing = 0 ORDER BY i.id ASC"),
    )?;
    let episode_rows = query_items(
        conn,
        &format!("SELECT {ITEM_COLS} FROM items i WHERE i.kind = 'episode' AND i.missing = 0 ORDER BY i.id ASC"),
    )?;

    let mut movies_by_id: HashMap<i64, Value> = HashMap::new();
    let mut movies: Vec<Value> = Vec::new();
    let mut coll_map: BTreeMap<i64, (String, Vec<i64>)> = BTreeMap::new();
    for r in &movie_rows {
        let mm = movie_meta.get(&r.id);
        if !visible_for_age(mm.and_then(|m| m.age_rating), max_age) {
            continue;
        }
        let cover = custom_covers.get(&custom_cover_key("movie", &r.id.to_string()));
        let v = item_view(
            r,
            mm,
            playback.get(&r.id).copied(),
            fav_movies.contains(&r.id),
            wl_movies.contains(&r.id),
            cover.map(|s| s.as_str()),
        );
        if let Some(m) = mm {
            if let Some(cid) = m.collection_id {
                let entry = coll_map
                    .entry(cid)
                    .or_insert_with(|| (m.collection_name.clone().unwrap_or_else(|| "Sammlung".into()), Vec::new()));
                if let Some(n) = m.collection_name.as_deref().filter(|n| !n.trim().is_empty()) {
                    entry.0 = n.to_string();
                }
                entry.1.push(r.id);
            }
        }
        movies_by_id.insert(r.id, v.clone());
        movies.push(v);
    }
    let collections: Vec<Value> = coll_map
        .into_iter()
        .map(|(id, (name, ids))| json!({"id": id, "name": name, "movieIds": ids}))
        .collect();
    for m in movies.iter_mut() {
        if let Some(id) = m["id"].as_i64() {
            m["cats"] = json!(movie_cats.get(&id).cloned().unwrap_or_default());
        }
    }

    let mut eps_by_series: BTreeMap<String, Vec<ItemRow>> = BTreeMap::new();
    let mut ep_views_by_id: HashMap<i64, Value> = HashMap::new();
    for r in &episode_rows {
        if let Some(key) = &r.series_key {
            if max_age.is_some() && !visible_series_keys.contains(key) {
                continue;
            }
            eps_by_series.entry(key.clone()).or_default().push(r.clone());
        }
    }
    let mut series_list: Vec<Value> = Vec::new();
    for (key, eps) in &eps_by_series {
        let sm = series_meta.get(key);
        let cover = custom_covers.get(&custom_cover_key("series", key));
        series_list.push(series_view(
            key,
            eps,
            sm,
            &episode_meta,
            &playback,
            fav_series.contains(key),
            wl_series.contains(key),
            cover.map(|s| s.as_str()),
        ));
        for r in eps {
            let em = r.season.zip(r.episode).and_then(|(s, e)| {
                episode_meta.get(&(key.clone(), s, e))
            });
            ep_views_by_id.insert(
                r.id,
                episode_view(r, sm, em, playback.get(&r.id).copied(), cover.map(|s| s.as_str())),
            );
        }
    }
    for sv in series_list.iter_mut() {
        if let Some(key) = sv["key"].as_str() {
            sv["cats"] = json!(series_cats.get(key).cloned().unwrap_or_default());
        }
    }

    // „Heute neu“: heute hinzugekommene, ungesehene Folgen von Serien, die im Profil begonnen wurden
    let today_start = now() - now().rem_euclid(86400);
    let custom_cover_lookup = |kind: &str, reference: &str| -> Option<String> {
        custom_covers.get(&custom_cover_key(kind, reference)).cloned()
    };
    let mut new_today: Vec<Value> = Vec::new();
    for (key, eps) in &eps_by_series {
        let active = eps
            .iter()
            .any(|e| playback.get(&e.id).map(|p| p.watched || p.position > 0.0).unwrap_or(false));
        if !active {
            continue;
        }
        let sm = series_meta.get(key);
        let series_title = sm
            .and_then(|s| s.name.clone())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| eps.first().map(|e| e.title.clone()).unwrap_or_default());
        let mut fresh: Vec<&ItemRow> = eps
            .iter()
            .filter(|e| {
                e.added_at >= today_start && !playback.get(&e.id).map(|p| p.watched).unwrap_or(false)
            })
            .collect();
        fresh.sort_by_key(|e| (e.season.unwrap_or(0), e.episode.unwrap_or(0)));
        let items: Vec<Value> = fresh
            .iter()
            .map(|e| {
                let ep_title = e
                    .season
                    .zip(e.episode)
                    .and_then(|(s, n)| episode_meta.get(&(key.clone(), s, n)))
                    .and_then(|m| m.name.clone())
                    .filter(|s| !s.trim().is_empty());
                json!({
                    "itemId": e.id, "season": e.season, "episode": e.episode,
                    "episodeTitle": ep_title, "seriesKey": key, "seriesTitle": series_title
                })
            })
            .collect();
        if items.is_empty() {
            continue;
        }
        let poster = custom_cover_lookup("series", key).or_else(|| sm.and_then(|s| s.poster.clone()));
        for it in &items {
            let mut row = it.clone();
            row["poster"] = json!(poster);
            new_today.push(row);
        }
        if let Some(sv) = series_list.iter_mut().find(|s| s["key"] == key.as_str()) {
            sv["newToday"] = json!(items);
        }
    }

    // Kalender: kommende Folgen laufender Serien laut TMDB
    let today_days = now().div_euclid(86400);
    let today_iso = fmt_date_iso(now());
    let mut calendar: Vec<Value> = Vec::new();
    for (key, eps) in &eps_by_series {
        let Some(sm) = series_meta.get(key) else { continue };
        let running = matches!(
            sm.status.as_deref(),
            Some("Returning Series") | Some("In Production") | Some("Planned") | Some("Pilot")
        );
        if !running {
            continue;
        }
        let series_title = sm
            .name
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| key.clone());
        let poster = custom_cover_lookup("series", key).or_else(|| sm.poster.clone());
        let mut entries: Vec<(String, Value)> = Vec::new();
        for ((k, season, episode), em) in &episode_meta {
            if k != key || *season < 1 {
                continue;
            }
            let Some(air) = em.air_date.as_deref().filter(|a| !a.is_empty()) else { continue };
            if air < today_iso.as_str() {
                continue;
            }
            let local = eps
                .iter()
                .find(|e| e.season == Some(*season) && e.episode == Some(*episode));
            let days_until = parse_date_days(air).map(|d| d - today_days).unwrap_or(0);
            entries.push((
                format!("{air}|{:04}|{:04}", season, episode),
                json!({
                    "seriesKey": key, "seriesTitle": series_title, "poster": poster,
                    "season": season, "episode": episode, "episodeTitle": em.name,
                    "overview": em.overview, "airDate": air, "daysUntil": days_until.max(0),
                    "hasFile": local.is_some(), "itemId": local.map(|e| e.id)
                }),
            ));
        }
        entries.sort_by(|a, b| a.0.cmp(&b.0));
        for (_, v) in entries {
            calendar.push(v);
        }
    }
    calendar.sort_by(|a, b| {
        let ka = format!(
            "{}|{:04}|{:04}",
            a["airDate"].as_str().unwrap_or(""),
            a["season"].as_i64().unwrap_or(0),
            a["episode"].as_i64().unwrap_or(0)
        );
        let kb = format!(
            "{}|{:04}|{:04}",
            b["airDate"].as_str().unwrap_or(""),
            b["season"].as_i64().unwrap_or(0),
            b["episode"].as_i64().unwrap_or(0)
        );
        ka.cmp(&kb)
    });
    calendar.truncate(120);

    // Unvollständige Titel: fehlende Metadaten oder Cover
    let mut incomplete_movies: Vec<Value> = Vec::new();
    for m in &movies {
        let id = m["id"].as_i64().unwrap_or(0);
        let meta = movie_meta.get(&id);
        let poster_ok = m["poster"]
            .as_str()
            .map(|p| !p.is_empty() && Path::new(p).is_file())
            .unwrap_or(false);
        let overview_ok = m["overview"]
            .as_str()
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);
        let mut issues: Vec<&str> = Vec::new();
        if meta.is_none() || m["tmdbId"].is_null() {
            issues.push("Keine Metadaten");
        } else if !overview_ok {
            issues.push("Keine Beschreibung");
        }
        if !poster_ok {
            issues.push("Kein Cover");
        }
        if !issues.is_empty() {
            incomplete_movies.push(json!({
                "kind": "movie", "id": id, "title": m["title"], "year": m["year"],
                "poster": m["poster"], "tmdbId": m["tmdbId"], "customCover": m["customCover"],
                "issues": issues
            }));
        }
    }
    let mut incomplete_series: Vec<Value> = Vec::new();
    for s in &series_list {
        let key = s["key"].as_str().unwrap_or("");
        let meta = series_meta.get(key);
        let poster_ok = s["poster"]
            .as_str()
            .map(|p| !p.is_empty() && Path::new(p).is_file())
            .unwrap_or(false);
        let overview_ok = s["overview"]
            .as_str()
            .map(|v| !v.trim().is_empty())
            .unwrap_or(false);
        let mut issues: Vec<&str> = Vec::new();
        if meta.is_none() || s["tmdbId"].is_null() {
            issues.push("Keine Metadaten");
        } else if !overview_ok {
            issues.push("Keine Beschreibung");
        }
        if !poster_ok {
            issues.push("Kein Cover");
        }
        if !issues.is_empty() {
            incomplete_series.push(json!({
                "kind": "series", "key": key, "title": s["title"], "year": s["year"],
                "poster": s["poster"], "tmdbId": s["tmdbId"], "customCover": s["customCover"],
                "issues": issues
            }));
        }
    }
    let incomplete_count = incomplete_movies.len() + incomplete_series.len();

    // Weiterschauen: angefangene, nicht fertig gesehene Einträge
    let mut cont: Vec<(i64, Value)> = Vec::new();
    for (item_id, p) in &playback {
        if p.watched || p.position <= 0.0 {
            continue;
        }
        if let Some(v) = movies_by_id.get(item_id).or_else(|| ep_views_by_id.get(item_id)) {
            cont.push((p.updated_at, v.clone()));
        }
    }
    cont.sort_by(|a, b| b.0.cmp(&a.0));
    let continue_list: Vec<Value> = cont.into_iter().take(20).map(|(_, v)| v).collect();

    // Verlauf: alles mit Fortschritt, zuletzt gesehen zuerst
    let mut hist: Vec<(i64, Value)> = Vec::new();
    for (item_id, p) in &playback {
        if let Some(v) = movies_by_id.get(item_id).or_else(|| ep_views_by_id.get(item_id)) {
            hist.push((p.updated_at, v.clone()));
        }
    }
    hist.sort_by(|a, b| b.0.cmp(&a.0));
    let history: Vec<Value> = hist.into_iter().take(100).map(|(_, v)| v).collect();

    let episode_count = episode_rows.len();
    let count_favs = fav_movies.len() + fav_series.len();
    let count_wl = wl_movies.len() + wl_series.len();
    let source_count = list_sources_raw(conn)?.len();

    // Fehlende Dateien: früher gefunden, jetzt nicht mehr auf der Platte
    let mut missing: Vec<Value> = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT id, kind, title, path, filename, year, season, episode, series_key FROM items WHERE missing = 1 ORDER BY kind ASC, title ASC, season ASC, episode ASC",
    ) {
        if let Ok(rows) = stmt.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, Option<i64>>(5)?,
                r.get::<_, Option<i64>>(6)?,
                r.get::<_, Option<i64>>(7)?,
                r.get::<_, Option<String>>(8)?,
            ))
        }) {
            for (id, kind, row_title, path, filename, year, season, episode, series_key) in rows.flatten() {
                if kind == "movie" {
                    let title = movie_meta
                        .get(&id)
                        .and_then(|m| m.title.clone())
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or(row_title);
                    missing.push(json!({
                        "id": id, "kind": "movie", "title": title, "path": path,
                        "filename": filename, "year": year,
                    }));
                } else {
                    let series_title = series_key
                        .as_deref()
                        .and_then(|k| series_meta.get(k))
                        .and_then(|m| m.name.clone())
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or(row_title);
                    let s = season.unwrap_or(0);
                    let e = episode.unwrap_or(0);
                    let ep_name = series_key
                        .as_deref()
                        .and_then(|k| episode_meta.get(&(k.to_string(), s, e)))
                        .and_then(|m| m.name.clone())
                        .filter(|s| !s.trim().is_empty());
                    missing.push(json!({
                        "id": id, "kind": "episode", "title": series_title,
                        "episodeTitle": ep_name, "season": season, "episode": episode,
                        "seriesKey": series_key, "path": path, "filename": filename,
                    }));
                }
            }
        }
    }

    Ok(json!({
        "movies": movies,
        "series": series_list,
        "continue": continue_list,
        "history": history,
        "missing": missing,
        "collections": collections,
        "categories": categories,
        "newToday": new_today,
        "calendar": calendar,
        "incomplete": {
            "movies": incomplete_movies,
            "series": incomplete_series,
            "count": incomplete_count,
        },
        "counts": {
            "movies": movies.len(),
            "series": series_list.len(),
            "episodes": episode_count,
            "favorites": count_favs,
            "watchlist": count_wl,
            "missing": missing.len(),
            "sources": source_count,
            "collections": collections.len(),
            "categories": category_count,
            "incomplete": incomplete_count,
            "calendar": calendar.len(),
            "newToday": new_today.len(),
        },
    }))
}

/// Tage seit 1970-01-01 für ein Datum im Format YYYY-MM-DD.
fn parse_date_days(iso: &str) -> Option<i64> {
    let mut parts = iso.split('-');
    let y: i64 = parts.next()?.parse().ok()?;
    let m: i64 = parts.next()?.parse().ok()?;
    let d: i64 = parts.next()?.parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let y = y - if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146097 + doe - 719468)
}

pub fn series_detail(conn: &Connection, key: &str) -> Result<Value, String> {
    {
        let max_age = profile_max_age(conn, active_profile(conn));
        let sm = load_series_meta(conn);
        if !visible_for_age(sm.get(key).and_then(|s| s.age_rating), max_age) {
            return Err("Dieser Titel ist für das aktive Profil nicht freigegeben.".into());
        }
    }
    let lib = library(conn)?;
    let series = lib["series"]
        .as_array()
        .and_then(|arr| arr.iter().find(|s| s["key"] == key).cloned())
        .ok_or_else(|| "Serie wurde nicht gefunden.".to_string())?;

    let profile = active_profile(conn);
    let (_, fav_series) = load_favorites(conn, profile);
    let playback = load_playback(conn, profile);
    let series_meta = load_series_meta(conn);
    let episode_meta = load_episode_meta(conn);
    let sm = series_meta.get(key);

    let mut stmt = conn
        .prepare(&format!(
            "SELECT {ITEM_COLS} FROM items i WHERE i.kind = 'episode' AND i.missing = 0 AND i.series_key = ?1 ORDER BY COALESCE(i.season, 0) ASC, COALESCE(i.episode, 0) ASC, i.filename ASC"
        ))
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![key], map_item)
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;

    // Vorhandene Folgen nach Staffel und Nummer sammeln
    let mut local: BTreeMap<i64, BTreeMap<i64, Value>> = BTreeMap::new();
    let mut next_up: Option<(i64, i64, i64)> = None;
    for r in &rows {
        let s = r.season.unwrap_or(0);
        let e = r.episode.unwrap_or(0);
        let em = episode_meta.get(&(key.to_string(), s, e));
        let pb = playback.get(&r.id).copied();
        if next_up.is_none() && !pb.map(|p| p.watched).unwrap_or(false) {
            next_up = Some((s, e, r.id));
        }
        local
            .entry(s)
            .or_default()
            .insert(e, episode_view(r, sm, em, pb, None));
    }

    // Fehlende Folgen aus TMDB ergänzen (nur echte Staffeln ab 1)
    let mut season_numbers: BTreeSet<i64> = local.keys().copied().collect();
    let mut meta_max: BTreeMap<i64, i64> = BTreeMap::new();
    for (k, s, e) in episode_meta.keys() {
        if k == key && *s >= 1 {
            season_numbers.insert(*s);
            let m = meta_max.entry(*s).or_insert(0);
            if *e > *m {
                *m = *e;
            }
        }
    }
    let series_title = series["title"].as_str().unwrap_or(key).to_string();
    let mut missing_count = 0usize;
    let mut seasons: Vec<Value> = Vec::new();
    for s in season_numbers {
        let mut eps_map = local.remove(&s).unwrap_or_default();
        let max = meta_max.get(&s).copied().unwrap_or(0);
        if s >= 1 {
            for n in 1..=max {
                if eps_map.contains_key(&n) {
                    continue;
                }
                let em = episode_meta.get(&(key.to_string(), s, n));
                let ep_name = em
                    .and_then(|m| m.name.clone())
                    .filter(|x| !x.trim().is_empty());
                missing_count += 1;
                eps_map.insert(
                    n,
                    json!({
                        "id": Value::Null,
                        "kind": "episode",
                        "missing": true,
                        "title": series_title,
                        "seriesTitle": series_title,
                        "seriesKey": key,
                        "season": s,
                        "episode": n,
                        "episodeTitle": ep_name,
                        "displayTitle": ep_name.clone().unwrap_or_else(|| format!("Folge {n}")),
                        "episodeOverview": em.and_then(|m| m.overview.clone()),
                        "still": em.and_then(|m| m.still.clone()),
                        "airDate": em.and_then(|m| m.air_date.clone()),
                        "epRuntime": em.and_then(|m| m.runtime),
                        "progress": Value::Null,
                        "fav": false,
                    }),
                );
            }
        }
        let eps: Vec<Value> = eps_map.into_values().collect();
        seasons.push(json!({"season": s, "episodes": eps}));
    }

    Ok(json!({
        "series": series,
        "seasons": seasons,
        "nextUp": next_up.map(|(s, e, id)| json!({"season": s, "episode": e, "itemId": id})),
        "favorites": fav_series.contains(key),
        "watchlist": series["wl"],
        "missingCount": missing_count,
    }))
}

/// Informationen für den Player (Titel, Untertitel, Startposition, nächste/vorige Folge).
pub fn item_player_info(conn: &Connection, item_id: i64) -> Result<Value, String> {
    let row = conn
        .query_row(
            &format!("SELECT {ITEM_COLS} FROM items i WHERE i.id = ?1"),
            params![item_id],
            map_item,
        )
        .optional()
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Eintrag wurde nicht gefunden.".to_string())?;

    let pb = conn
        .query_row(
            "SELECT position, duration, watched, updated_at FROM playback WHERE profile_id = ?1 AND item_id = ?2",
            params![active_profile(conn), item_id],
            |r| {
                Ok(Playback {
                    position: r.get(0)?,
                    duration: r.get(1)?,
                    watched: r.get::<_, i64>(2)? != 0,
                    updated_at: r.get(3)?,
                })
            },
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let start = match pb {
        Some(p) if !p.watched && p.position >= 3.0 => p.position,
        _ => 0.0,
    };

    {
        let max_age = profile_max_age(conn, active_profile(conn));
        let allowed = if row.kind == "movie" {
            visible_for_age(load_movie_meta(conn).get(&row.id).and_then(|m| m.age_rating), max_age)
        } else {
            visible_for_age(
                row.series_key
                    .as_deref()
                    .and_then(|k| load_series_meta(conn).get(k).and_then(|s| s.age_rating)),
                max_age,
            )
        };
        if !allowed {
            return Err("Dieser Titel ist für das aktive Profil nicht freigegeben.".into());
        }
    }

    if row.kind == "movie" {
        let meta = load_movie_meta(conn).remove(&row.id);
        let title = meta
            .as_ref()
            .and_then(|m| m.title.clone())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| row.title.clone());
        let mut parts: Vec<String> = Vec::new();
        if let Some(y) = meta.as_ref().and_then(|m| m.year).or(row.year) {
            parts.push(y.to_string());
        }
        if let Some(res) = &row.resolution {
            parts.push(res.clone());
        }
        Ok(json!({
            "id": row.id, "kind": "movie", "path": row.path, "title": title,
            "subtitle": parts.join(" · "), "start": start, "nextId": null, "prevId": null,
            "seriesKey": null, "season": null, "episode": null,
        }))
    } else {
        let key = row.series_key.clone().unwrap_or_default();
        let meta = load_series_meta(conn).remove(&key);
        let ep_meta = load_episode_meta(conn)
            .remove(&(key.clone(), row.season.unwrap_or(0), row.episode.unwrap_or(0)));
        let series_title = meta
            .as_ref()
            .and_then(|m| m.name.clone())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| row.title.clone());
        let label = format!(
            "S{:02}E{:02}",
            row.season.unwrap_or(0),
            row.episode.unwrap_or(0)
        );
        let ep_name = ep_meta
            .and_then(|m| m.name)
            .filter(|s| !s.trim().is_empty());
        let title = match &ep_name {
            Some(n) => n.clone(),
            None => format!("Folge {}", row.episode.unwrap_or(0)),
        };

        // Geschwister-Folgen in Reihenfolge
        let mut stmt = conn
            .prepare(
                "SELECT id FROM items WHERE kind = 'episode' AND missing = 0 AND series_key = ?1
                 ORDER BY COALESCE(season, 0) ASC, COALESCE(episode, 0) ASC, filename ASC",
            )
            .map_err(|e| e.to_string())?;
        let ids: Vec<i64> = stmt
            .query_map(params![key], |r| r.get::<_, i64>(0))
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        let pos = ids.iter().position(|id| *id == item_id);
        let prev_id = pos.and_then(|p| if p > 0 { ids.get(p - 1).copied() } else { None });
        let next_id = pos.and_then(|p| ids.get(p + 1).copied());

        Ok(json!({
            "id": row.id, "kind": "episode", "path": row.path, "title": title,
            "subtitle": format!("{series_title} · {label}"), "start": start,
            "nextId": next_id, "prevId": prev_id, "seriesKey": key,
            "season": row.season, "episode": row.episode,
        }))
    }
}

// ---------- Fortschritt, Favoriten, Verlauf ----------

pub fn save_playback(
    conn: &Connection,
    item_id: i64,
    position: f64,
    duration: f64,
    ts: i64,
) -> Result<(), String> {
    let profile = active_profile(conn);
    let position = position.max(0.0);
    let (stored_pos, watched) = if duration > 1.0 {
        let done = position / duration >= 0.92;
        let pos = if done || position < 3.0 { 0.0 } else { position };
        (pos, done)
    } else {
        (position, false)
    };
    conn.execute(
        "INSERT INTO playback(profile_id, item_id, position, duration, watched, updated_at) VALUES(?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(profile_id, item_id) DO UPDATE SET position = excluded.position, duration = excluded.duration,
           watched = excluded.watched, updated_at = excluded.updated_at",
        params![profile, item_id, stored_pos, duration.max(0.0), if watched { 1 } else { 0 }, ts],
    )
    .map_err(|e| format!("Fortschritt konnte nicht gespeichert werden: {e}"))?;
    Ok(())
}

pub fn set_watched(conn: &Connection, item_id: i64, watched: bool) -> Result<(), String> {
    let profile = active_profile(conn);
    conn.execute(
        "INSERT INTO playback(profile_id, item_id, position, duration, watched, updated_at)
         VALUES(?1, ?2, 0, COALESCE((SELECT duration FROM playback WHERE profile_id = ?1 AND item_id = ?2), 0), ?3, ?4)
         ON CONFLICT(profile_id, item_id) DO UPDATE SET watched = excluded.watched, position = 0, updated_at = excluded.updated_at",
        params![profile, item_id, if watched { 1 } else { 0 }, now()],
    )
    .map_err(|e| format!("Fortschritt konnte nicht gespeichert werden: {e}"))?;
    Ok(())
}

pub fn set_watched_many(conn: &Connection, ids: &[i64], watched: bool) -> Result<(), String> {
    for id in ids {
        set_watched(conn, *id, watched)?;
    }
    Ok(())
}

/// Markiert alle vorhandenen Folgen einer Serie (oder einer Staffel) als gesehen/ungesehen.
pub fn set_series_watched(
    conn: &Connection,
    series_key: &str,
    season: Option<i64>,
    watched: bool,
) -> Result<(), String> {
    let ids: Vec<i64> = {
        let mut stmt = conn
            .prepare(
                "SELECT id FROM items WHERE kind = 'episode' AND missing = 0 AND series_key = ?1 AND (?2 IS NULL OR season = ?2)",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![series_key, season], |r| r.get::<_, i64>(0))
            .map_err(|e| e.to_string())?;
        rows.flatten().collect()
    };
    set_watched_many(conn, &ids, watched)
}

/// Löscht den Fortschritt eines Eintrags (Position und Gesehen-Status) für das aktive Profil.
pub fn reset_progress(conn: &Connection, item_id: i64) -> Result<(), String> {
    let profile = active_profile(conn);
    conn.execute(
        "DELETE FROM playback WHERE profile_id = ?1 AND item_id = ?2",
        params![profile, item_id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn set_favorite(conn: &Connection, kind: &str, reference: &str, on: bool) -> Result<(), String> {
    let profile = active_profile(conn);
    if on {
        conn.execute(
            "INSERT OR REPLACE INTO favorites(profile_id, kind, ref, added_at) VALUES(?1, ?2, ?3, ?4)",
            params![profile, kind, reference, now()],
        )
        .map_err(|e| format!("Favorit konnte nicht gespeichert werden: {e}"))?;
    } else {
        conn.execute(
            "DELETE FROM favorites WHERE profile_id = ?1 AND kind = ?2 AND ref = ?3",
            params![profile, kind, reference],
        )
        .map_err(|e| format!("Favorit konnte nicht entfernt werden: {e}"))?;
    }
    Ok(())
}

pub fn set_watchlist(conn: &Connection, kind: &str, reference: &str, on: bool) -> Result<(), String> {
    let profile = active_profile(conn);
    if on {
        conn.execute(
            "INSERT OR REPLACE INTO watchlist(profile_id, kind, ref, added_at) VALUES(?1, ?2, ?3, ?4)",
            params![profile, kind, reference, now()],
        )
        .map_err(|e| format!("Merkzettel konnte nicht gespeichert werden: {e}"))?;
    } else {
        conn.execute(
            "DELETE FROM watchlist WHERE profile_id = ?1 AND kind = ?2 AND ref = ?3",
            params![profile, kind, reference],
        )
        .map_err(|e| format!("Merkzettel konnte nicht geändert werden: {e}"))?;
    }
    Ok(())
}

pub fn clear_history(conn: &Connection) -> Result<(), String> {
    let profile = active_profile(conn);
    conn.execute("DELETE FROM playback WHERE profile_id = ?1", params![profile])
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn clear_favorites(conn: &Connection) -> Result<(), String> {
    let profile = active_profile(conn);
    conn.execute("DELETE FROM favorites WHERE profile_id = ?1", params![profile])
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn clear_watchlist(conn: &Connection) -> Result<(), String> {
    let profile = active_profile(conn);
    conn.execute("DELETE FROM watchlist WHERE profile_id = ?1", params![profile])
        .map_err(|e| e.to_string())?;
    Ok(())
}

// ---------- Kategorien (eigene Listen pro Profil) ----------

pub const CATEGORY_NAME_MAX: usize = 40;
pub const CATEGORY_LIMIT: i64 = 50;

fn clean_category_name(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Bitte einen Namen für die Kategorie angeben.".into());
    }
    if trimmed.chars().count() > CATEGORY_NAME_MAX {
        return Err("Der Name darf höchstens 40 Zeichen lang sein.".into());
    }
    Ok(trimmed.to_string())
}

fn category_name_taken(conn: &Connection, profile: i64, name: &str, except: Option<i64>) -> Result<bool, String> {
    let found: Option<i64> = match except {
        Some(id) => conn
            .query_row(
                "SELECT id FROM categories WHERE profile_id = ?1 AND lower(name) = lower(?2) AND id <> ?3 LIMIT 1",
                params![profile, name, id],
                |r| r.get(0),
            )
            .optional(),
        None => conn
            .query_row(
                "SELECT id FROM categories WHERE profile_id = ?1 AND lower(name) = lower(?2) LIMIT 1",
                params![profile, name],
                |r| r.get(0),
            )
            .optional(),
    }
    .map_err(|e| e.to_string())?;
    Ok(found.is_some())
}

fn category_owned(conn: &Connection, profile: i64, id: i64) -> Result<bool, String> {
    let found: Option<i64> = conn
        .query_row(
            "SELECT id FROM categories WHERE id = ?1 AND profile_id = ?2",
            params![id, profile],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    Ok(found.is_some())
}

/// Legt eine Kategorie für das aktive Profil an und liefert ihre ID.
pub fn create_category(conn: &Connection, name: &str) -> Result<i64, String> {
    let profile = active_profile(conn);
    let name = clean_category_name(name)?;
    if category_name_taken(conn, profile, &name, None)? {
        return Err(format!("Die Kategorie „{name}“ gibt es schon."));
    }
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM categories WHERE profile_id = ?1", params![profile], |r| r.get(0))
        .unwrap_or(0);
    if count >= CATEGORY_LIMIT {
        return Err("Mehr als 50 Kategorien pro Profil sind nicht möglich.".into());
    }
    conn.execute(
        "INSERT INTO categories(profile_id, name, created_at) VALUES(?1, ?2, ?3)",
        params![profile, name, now()],
    )
    .map_err(|e| format!("Kategorie konnte nicht angelegt werden: {e}"))?;
    Ok(conn.last_insert_rowid())
}

pub fn rename_category(conn: &Connection, id: i64, name: &str) -> Result<(), String> {
    let profile = active_profile(conn);
    if !category_owned(conn, profile, id)? {
        return Err("Kategorie wurde nicht gefunden.".into());
    }
    let name = clean_category_name(name)?;
    if category_name_taken(conn, profile, &name, Some(id))? {
        return Err(format!("Die Kategorie „{name}“ gibt es schon."));
    }
    conn.execute(
        "UPDATE categories SET name = ?1 WHERE id = ?2 AND profile_id = ?3",
        params![name, id, profile],
    )
    .map_err(|e| format!("Kategorie konnte nicht umbenannt werden: {e}"))?;
    Ok(())
}

pub fn delete_category(conn: &Connection, id: i64) -> Result<(), String> {
    let profile = active_profile(conn);
    if !category_owned(conn, profile, id)? {
        return Err("Kategorie wurde nicht gefunden.".into());
    }
    conn.execute("DELETE FROM category_items WHERE category_id = ?1", params![id])
        .map_err(|e| format!("Kategorie konnte nicht gelöscht werden: {e}"))?;
    conn.execute("DELETE FROM categories WHERE id = ?1 AND profile_id = ?2", params![id, profile])
        .map_err(|e| format!("Kategorie konnte nicht gelöscht werden: {e}"))?;
    Ok(())
}

fn category_ref_exists(conn: &Connection, kind: &str, reference: &str) -> Result<bool, String> {
    let found: Option<i64> = match kind {
        "movie" => {
            let id: i64 = reference.parse().map_err(|_| "Ungültiger Eintrag.".to_string())?;
            conn.query_row(
                "SELECT 1 FROM items WHERE kind = 'movie' AND id = ?1 AND missing = 0",
                params![id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?
        }
        "series" => conn
            .query_row(
                "SELECT 1 FROM items WHERE kind = 'episode' AND series_key = ?1 AND missing = 0 LIMIT 1",
                params![reference],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?,
        _ => return Err("Ungültiger Eintrag.".into()),
    };
    Ok(found.is_some())
}

/// Ordnet einen Film oder eine Serie der Kategorie zu bzw. entfernt die Zuordnung.
pub fn set_category_item(
    conn: &Connection,
    category_id: i64,
    kind: &str,
    reference: &str,
    on: bool,
) -> Result<(), String> {
    let profile = active_profile(conn);
    if !category_owned(conn, profile, category_id)? {
        return Err("Kategorie wurde nicht gefunden.".into());
    }
    if on {
        if !category_ref_exists(conn, kind, reference)? {
            return Err("Titel wurde nicht gefunden.".into());
        }
        conn.execute(
            "INSERT OR REPLACE INTO category_items(category_id, profile_id, kind, ref, added_at) VALUES(?1, ?2, ?3, ?4, ?5)",
            params![category_id, profile, kind, reference, now()],
        )
        .map_err(|e| format!("Kategorie konnte nicht gespeichert werden: {e}"))?;
    } else {
        conn.execute(
            "DELETE FROM category_items WHERE category_id = ?1 AND kind = ?2 AND ref = ?3",
            params![category_id, kind, reference],
        )
        .map_err(|e| format!("Kategorie konnte nicht geändert werden: {e}"))?;
    }
    Ok(())
}

fn load_categories(conn: &Connection, profile: i64) -> Result<Vec<Value>, String> {
    let mut stmt = conn
        .prepare("SELECT id, name FROM categories WHERE profile_id = ?1 ORDER BY name COLLATE NOCASE ASC, id ASC")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![profile], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))
        .map_err(|e| e.to_string())?;
    Ok(rows.flatten().map(|(id, name)| json!({"id": id, "name": name})).collect())
}

/// Kategorie-IDs je Film (item_id) und je Serie (series_key) für das Profil.
fn load_category_links(
    conn: &Connection,
    profile: i64,
) -> Result<(HashMap<i64, Vec<i64>>, HashMap<String, Vec<i64>>), String> {
    let mut movie_cats: HashMap<i64, Vec<i64>> = HashMap::new();
    let mut series_cats: HashMap<String, Vec<i64>> = HashMap::new();
    let mut stmt = conn
        .prepare(
            "SELECT ci.category_id, ci.kind, ci.ref FROM category_items ci
             JOIN categories c ON c.id = ci.category_id
             WHERE c.profile_id = ?1 ORDER BY ci.added_at ASC, ci.category_id ASC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![profile], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))
        })
        .map_err(|e| e.to_string())?;
    for (cid, kind, reference) in rows.flatten() {
        match kind.as_str() {
            "movie" => {
                if let Ok(id) = reference.parse::<i64>() {
                    movie_cats.entry(id).or_default().push(cid);
                }
            }
            "series" => series_cats.entry(reference).or_default().push(cid),
            _ => {}
        }
    }
    Ok((movie_cats, series_cats))
}

pub fn reset_library(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "DELETE FROM playback; DELETE FROM favorites; DELETE FROM watchlist; DELETE FROM category_items; DELETE FROM categories; DELETE FROM episode_meta;
         DELETE FROM movie_meta; DELETE FROM series; DELETE FROM items; DELETE FROM sources; DELETE FROM track_prefs;
         DELETE FROM custom_covers;",
    )
    .map_err(|e| format!("Zurücksetzen fehlgeschlagen: {e}"))?;
    Ok(())
}

pub fn clear_meta_and_images(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "DELETE FROM movie_meta; DELETE FROM episode_meta;
         UPDATE series SET poster = NULL, backdrop = NULL, updated_at = NULL;",
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

// ---------- Wiedergabegeschwindigkeit pro Profil ----------

pub fn get_playback_speed(conn: &Connection, profile: i64) -> f64 {
    get_setting(conn, &format!("speed:{profile}"))
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|v| v.is_finite())
        .map(|v| v.clamp(0.25, 4.0))
        .unwrap_or(1.0)
}

pub fn set_playback_speed(conn: &Connection, profile: i64, speed: f64) -> Result<(), String> {
    let v = if speed.is_finite() { speed.clamp(0.25, 4.0) } else { 1.0 };
    set_setting(conn, &format!("speed:{profile}"), &format!("{v:.2}"))
}

// ---------- Nutzerprofile ----------

fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

fn hash_pin(salt: &str, pin: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(salt.as_bytes());
    h.update(b":");
    h.update(pin.as_bytes());
    hex(&h.finalize())
}

fn load_pin_hash(conn: &Connection, id: i64) -> Result<Option<String>, String> {
    conn.query_row(
        "SELECT pin FROM profiles WHERE id = ?1",
        params![id],
        |r| r.get::<_, Option<String>>(0),
    )
    .optional()
    .map_err(|e| e.to_string())
    .map(|v| v.flatten())
}

/// Prüft die PIN eines Profils. Profile ohne PIN gelten als offen.
pub fn verify_profile_pin(conn: &Connection, id: i64, pin: &str) -> Result<bool, String> {
    match load_pin_hash(conn, id)? {
        None => Ok(true),
        Some(stored) => {
            let Some((salt, expected)) = stored.split_once(':') else {
                return Ok(false);
            };
            Ok(hash_pin(salt, pin.trim()) == expected)
        }
    }
}

/// Setzt, ändert oder entfernt die PIN eines Profils (leere neue PIN = entfernen).
pub fn set_profile_pin(
    conn: &Connection,
    id: i64,
    current_pin: Option<&str>,
    new_pin: Option<&str>,
) -> Result<(), String> {
    let existing = conn
        .query_row("SELECT 1 FROM profiles WHERE id = ?1", params![id], |_| Ok(()))
        .optional()
        .map_err(|e| e.to_string())?;
    if existing.is_none() {
        return Err("Profil wurde nicht gefunden.".into());
    }
    if load_pin_hash(conn, id)?.is_some() {
        let ok = verify_profile_pin(conn, id, current_pin.unwrap_or(""))?;
        if !ok {
            return Err("Aktuelle PIN ist falsch.".into());
        }
    }
    let new_pin = new_pin.map(|p| p.trim()).filter(|p| !p.is_empty());
    match new_pin {
        None => {
            conn.execute("UPDATE profiles SET pin = NULL WHERE id = ?1", params![id])
                .map_err(|e| e.to_string())?;
        }
        Some(pin) => {
            if !(4..=8).contains(&pin.chars().count()) || !pin.chars().all(|c| c.is_ascii_digit()) {
                return Err("Die PIN muss aus 4 bis 8 Ziffern bestehen.".into());
            }
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let salt = format!("{:x}{:x}", id, nanos);
            let stored = format!("{salt}:{}", hash_pin(&salt, pin));
            conn.execute(
                "UPDATE profiles SET pin = ?1 WHERE id = ?2",
                params![stored, id],
            )
            .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

pub fn list_profiles(conn: &Connection) -> Result<Vec<Value>, String> {
    let active = active_profile(conn);
    let mut stmt = conn
        .prepare("SELECT id, name, created_at, pin, max_age FROM profiles ORDER BY id ASC")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, Option<String>>(3)?,
                r.get::<_, Option<i64>>(4)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for (id, name, created_at, pin, max_age) in rows.flatten() {
        out.push(json!({
            "id": id, "name": name, "createdAt": created_at,
            "active": id == active, "hasPin": pin.is_some(), "maxAge": max_age
        }));
    }
    Ok(out)
}

/// Maximale Altersfreigabe (FSK) des Profils; None = keine Einschränkung.
pub fn profile_max_age(conn: &Connection, profile: i64) -> Option<i64> {
    conn.query_row(
        "SELECT max_age FROM profiles WHERE id = ?1",
        params![profile],
        |r| r.get::<_, Option<i64>>(0),
    )
    .optional()
    .ok()
    .flatten()
    .flatten()
}

pub fn set_profile_max_age(conn: &Connection, id: i64, max_age: Option<i64>) -> Result<(), String> {
    if let Some(a) = max_age {
        if ![0, 6, 12, 16, 18].contains(&a) {
            return Err("Ungültige Altersfreigabe.".into());
        }
    }
    let changed = conn
        .execute("UPDATE profiles SET max_age = ?1 WHERE id = ?2", params![max_age, id])
        .map_err(|e| e.to_string())?;
    if changed == 0 {
        return Err("Profil wurde nicht gefunden.".into());
    }
    Ok(())
}

/// Darf ein Titel mit dieser Altersfreigabe im Profil erscheinen?
/// Unbekannte Freigaben werden bei eingeschränkten Profilen ausgeblendet.
fn visible_for_age(age: Option<i64>, max: Option<i64>) -> bool {
    match max {
        None => true,
        Some(limit) => age.map(|a| a <= limit).unwrap_or(false),
    }
}

pub fn create_profile(conn: &Connection, name: &str) -> Result<i64, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Bitte einen Namen für das Profil angeben.".into());
    }
    if name.chars().count() > 40 {
        return Err("Der Profilname ist zu lang (höchstens 40 Zeichen).".into());
    }
    let exists: bool = conn
        .query_row(
            "SELECT 1 FROM profiles WHERE lower(name) = lower(?1)",
            params![name],
            |_| Ok(()),
        )
        .optional()
        .ok()
        .flatten()
        .is_some();
    if exists {
        return Err("Ein Profil mit diesem Namen gibt es schon.".into());
    }
    conn.execute(
        "INSERT INTO profiles(name, created_at) VALUES(?1, ?2)",
        params![name, now()],
    )
    .map_err(|e| format!("Profil konnte nicht angelegt werden: {e}"))?;
    Ok(conn.last_insert_rowid())
}

pub fn rename_profile(conn: &Connection, id: i64, name: &str) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Bitte einen Namen für das Profil angeben.".into());
    }
    if name.chars().count() > 40 {
        return Err("Der Profilname ist zu lang (höchstens 40 Zeichen).".into());
    }
    let exists: bool = conn
        .query_row(
            "SELECT 1 FROM profiles WHERE lower(name) = lower(?1) AND id <> ?2",
            params![name, id],
            |_| Ok(()),
        )
        .optional()
        .ok()
        .flatten()
        .is_some();
    if exists {
        return Err("Ein Profil mit diesem Namen gibt es schon.".into());
    }
    let changed = conn
        .execute("UPDATE profiles SET name = ?1 WHERE id = ?2", params![name, id])
        .map_err(|e| e.to_string())?;
    if changed == 0 {
        return Err("Profil wurde nicht gefunden.".into());
    }
    Ok(())
}

pub fn set_active_profile(conn: &Connection, id: i64) -> Result<(), String> {
    let exists: bool = conn
        .query_row("SELECT 1 FROM profiles WHERE id = ?1", params![id], |_| Ok(()))
        .optional()
        .ok()
        .flatten()
        .is_some();
    if !exists {
        return Err("Profil wurde nicht gefunden.".into());
    }
    set_setting(conn, "profile_id", &id.to_string())
}

pub fn delete_profile(conn: &Connection, id: i64) -> Result<(), String> {
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM profiles", [], |r| r.get(0))
        .unwrap_or(0);
    if count <= 1 {
        return Err("Mindestens ein Profil muss bleiben.".into());
    }
    let changed = conn
        .execute("DELETE FROM profiles WHERE id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    if changed == 0 {
        return Err("Profil wurde nicht gefunden.".into());
    }
    conn.execute("DELETE FROM playback WHERE profile_id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    conn.execute("DELETE FROM favorites WHERE profile_id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    conn.execute("DELETE FROM watchlist WHERE profile_id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    conn.execute("DELETE FROM category_items WHERE profile_id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    conn.execute("DELETE FROM categories WHERE profile_id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    if active_profile(conn) == id {
        let first: Option<i64> = conn
            .query_row("SELECT id FROM profiles ORDER BY id ASC LIMIT 1", [], |r| r.get(0))
            .optional()
            .ok()
            .flatten();
        if let Some(nid) = first {
            set_setting(conn, "profile_id", &nid.to_string())?;
        }
    }
    Ok(())
}

// ---------- Tonspur / Untertitel merken ----------

pub fn load_track_pref(conn: &Connection, key: &str) -> (Option<String>, Option<String>) {
    conn.query_row(
        "SELECT audio, subs FROM track_prefs WHERE ref = ?1",
        params![key],
        |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, Option<String>>(1)?)),
    )
    .optional()
    .ok()
    .flatten()
    .unwrap_or((None, None))
}

pub fn set_track_pref(
    conn: &Connection,
    key: &str,
    audio: Option<&str>,
    subs: Option<&str>,
) -> Result<(), String> {
    let (old_a, old_s) = load_track_pref(conn, key);
    let new_a = audio.map(String::from).or(old_a);
    let new_s = subs.map(String::from).or(old_s);
    conn.execute(
        "INSERT INTO track_prefs(ref, audio, subs) VALUES(?1, ?2, ?3)
         ON CONFLICT(ref) DO UPDATE SET audio = excluded.audio, subs = excluded.subs",
        params![key, new_a, new_s],
    )
    .map_err(|e| format!("Spur-Einstellung konnte nicht gespeichert werden: {e}"))?;
    Ok(())
}

// ---------- TMDB-Zuordnung ----------

pub fn movie_tmdb_id(conn: &Connection, item_id: i64) -> Result<Option<i64>, String> {
    conn.query_row(
        "SELECT tmdb_id FROM movie_meta WHERE item_id = ?1",
        params![item_id],
        |r| r.get::<_, Option<i64>>(0),
    )
    .optional()
    .map(|v| v.flatten())
    .map_err(|e| e.to_string())
}

pub fn series_tmdb_id(conn: &Connection, key: &str) -> Result<Option<i64>, String> {
    conn.query_row(
        "SELECT tmdb_id FROM series WHERE key = ?1",
        params![key],
        |r| r.get::<_, Option<i64>>(0),
    )
    .optional()
    .map(|v| v.flatten())
    .map_err(|e| e.to_string())
}

/// Sammlung (z. B. Matrix-Reihe) eines Films: (TMDB-Sammlungs-ID, Name).
pub fn movie_collection(conn: &Connection, item_id: i64) -> Result<Option<(i64, String)>, String> {
    let row = conn
        .query_row(
            "SELECT collection_id, collection_name FROM movie_meta WHERE item_id = ?1",
            params![item_id],
            |r| Ok((r.get::<_, Option<i64>>(0)?, r.get::<_, Option<String>>(1)?)),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    Ok(row.and_then(|(id, name)| id.map(|i| (i, name.unwrap_or_else(|| "Sammlung".into())))))
}

pub fn movie_id_by_tmdb(conn: &Connection, tmdb_id: i64) -> Result<Option<i64>, String> {
    conn.query_row(
        "SELECT m.item_id FROM movie_meta m JOIN items i ON i.id = m.item_id
         WHERE m.tmdb_id = ?1 AND m.not_found = 0 AND i.missing = 0 AND i.kind = 'movie'
         ORDER BY i.id ASC LIMIT 1",
        params![tmdb_id],
        |r| r.get::<_, i64>(0),
    )
    .optional()
    .map_err(|e| e.to_string())
}

pub fn series_key_by_tmdb(conn: &Connection, tmdb_id: i64) -> Result<Option<String>, String> {
    conn.query_row(
        "SELECT s.key FROM series s WHERE s.tmdb_id = ?1 AND EXISTS(
           SELECT 1 FROM items i WHERE i.series_key = s.key AND i.kind = 'episode' AND i.missing = 0)
         ORDER BY s.key ASC LIMIT 1",
        params![tmdb_id],
        |r| r.get::<_, String>(0),
    )
    .optional()
    .map_err(|e| e.to_string())
}

// ---------- Statistik & doppelte Filme ----------

fn norm_key(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// Erster Unterordner relativ zum Speicherort (leer, wenn die Datei direkt im Speicherort liegt).
fn rel_folder(dir: &str, root: &str) -> String {
    let d = dir.replace('\\', "/");
    let r = root.replace('\\', "/");
    let r = r.trim_end_matches('/');
    if r.is_empty() {
        return String::new();
    }
    let dl = d.to_lowercase();
    let rl = r.to_lowercase();
    if !dl.starts_with(&rl) || d.len() <= r.len() {
        return String::new();
    }
    if d.as_bytes().get(r.len()) != Some(&b'/') {
        return String::new();
    }
    let rest = d[r.len()..].trim_matches('/');
    rest.split('/').next().unwrap_or("").to_string()
}

pub fn stats(conn: &Connection) -> Result<Value, String> {
    let sources = list_sources_raw(conn)?;
    let src_map: HashMap<String, &Source> = sources.iter().map(|s| (s.id.clone(), s)).collect();
    let movie_meta = load_movie_meta(conn);
    let max_age = profile_max_age(conn, active_profile(conn));
    let allowed_series: HashSet<String> = load_series_meta(conn)
        .into_iter()
        .filter(|(_, sm)| visible_for_age(sm.age_rating, max_age))
        .map(|(k, _)| k)
        .collect();
    let mut stmt = conn
        .prepare("SELECT id, source_id, kind, dir, size, title, year, resolution, path, series_key FROM items WHERE missing = 0")
        .map_err(|e| e.to_string())?;
    let rows: Vec<(i64, String, String, String, i64, String, Option<i64>, Option<String>, String, Option<String>)> = stmt
        .query_map([], |r| {
            Ok((
                r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?,
                r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?,
            ))
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;

    struct MovieStat {
        id: i64,
        title: String,
        year: Option<i64>,
        size: i64,
        resolution: Option<String>,
        path: String,
        tmdb: Option<i64>,
    }

    let mut total_size = 0i64;
    let mut movie_count = 0i64;
    let mut episode_count = 0i64;
    let mut series_keys: HashSet<String> = HashSet::new();
    let mut folders: HashMap<(String, String), (i64, i64, i64)> = HashMap::new();
    let mut movies: Vec<MovieStat> = Vec::new();

    for (id, source_id, kind, dir, size, row_title, row_year, resolution, path, series_key) in rows {
        if max_age.is_some() {
            let allowed = if kind == "movie" {
                visible_for_age(movie_meta.get(&id).and_then(|m| m.age_rating), max_age)
            } else {
                series_key.as_deref().map(|k| allowed_series.contains(k)).unwrap_or(false)
            };
            if !allowed {
                continue;
            }
        }
        let size = size.max(0);
        total_size += size;
        let root = src_map.get(&source_id).map(|s| s.path.as_str()).unwrap_or("");
        let seg = rel_folder(&dir, root);
        let label = if seg.is_empty() { "(direkt im Ordner)".to_string() } else { seg };
        let f = folders.entry((source_id.clone(), label)).or_insert((0, 0, 0));
        f.0 += size;
        if kind == "movie" {
            movie_count += 1;
            f.1 += 1;
            let meta = movie_meta.get(&id);
            let title = meta
                .and_then(|m| m.title.clone())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(row_title);
            let year = meta.and_then(|m| m.year).or(row_year);
            movies.push(MovieStat {
                id,
                title,
                year,
                size,
                resolution,
                path,
                tmdb: meta.and_then(|m| m.tmdb_id),
            });
        } else {
            episode_count += 1;
            f.2 += 1;
            if let Some(k) = series_key {
                series_keys.insert(k);
            }
        }
    }

    let mut folder_list: Vec<Value> = folders
        .into_iter()
        .map(|((source_id, label), (size, m, e))| {
            let src = src_map.get(&source_id);
            let source_label = src.map(|s| s.label.clone()).unwrap_or_default();
            let base = src.map(|s| s.path.clone()).unwrap_or_default();
            let path = if label == "(direkt im Ordner)" {
                base
            } else {
                format!("{}\\{}", base.trim_end_matches(['\\', '/']), label)
            };
            json!({
                "sourceId": source_id, "sourceLabel": source_label, "folder": label,
                "path": path, "size": size, "movies": m, "episodes": e,
            })
        })
        .collect();
    folder_list.sort_by(|a, b| b["size"].as_i64().unwrap_or(0).cmp(&a["size"].as_i64().unwrap_or(0)));

    let mut largest_idx: Vec<usize> = (0..movies.len()).collect();
    largest_idx.sort_by(|a, b| {
        movies[*b].size.cmp(&movies[*a].size).then_with(|| {
            movies[*a].title.to_lowercase().cmp(&movies[*b].title.to_lowercase())
        })
    });
    let largest: Vec<Value> = largest_idx
        .into_iter()
        .take(15)
        .map(|i| {
            let m = &movies[i];
            json!({
                "id": m.id, "title": m.title, "year": m.year, "size": m.size,
                "resolution": m.resolution, "path": m.path,
            })
        })
        .collect();

    let mut groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, m) in movies.iter().enumerate() {
        let key = match m.tmdb {
            Some(t) => format!("t{t}"),
            None => {
                let n = norm_key(&m.title);
                if n.is_empty() {
                    continue;
                }
                format!("n{}|{}", n, m.year.map(|y| y.to_string()).unwrap_or_default())
            }
        };
        groups.entry(key).or_default().push(i);
    }
    let mut duplicates: Vec<Value> = Vec::new();
    for (_, mut idxs) in groups {
        if idxs.len() < 2 {
            continue;
        }
        idxs.sort_by(|a, b| movies[*b].size.cmp(&movies[*a].size));
        let first = &movies[idxs[0]];
        let items: Vec<Value> = idxs
            .iter()
            .map(|i| {
                let m = &movies[*i];
                json!({
                    "id": m.id, "title": m.title, "year": m.year, "size": m.size,
                    "resolution": m.resolution, "path": m.path,
                })
            })
            .collect();
        duplicates.push(json!({
            "title": first.title, "year": first.year, "items": items,
        }));
    }
    duplicates.sort_by(|a, b| {
        a["title"].as_str().unwrap_or("").to_lowercase().cmp(&b["title"].as_str().unwrap_or("").to_lowercase())
    });

    Ok(json!({
        "totalSize": total_size,
        "movieCount": movie_count,
        "seriesCount": series_keys.len(),
        "episodeCount": episode_count,
        "folders": folder_list,
        "largest": largest,
        "duplicates": duplicates,
        "duplicateCount": duplicates.len(),
    }))
}

// ---------- Globale Suche ----------

fn cast_text(cast: &[Value]) -> String {
    cast.iter()
        .map(|c| {
            format!(
                "{} {}",
                c["name"].as_str().unwrap_or(""),
                c["character"].as_str().unwrap_or("")
            )
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Sucht gleichzeitig in Filmen, Serien, Folgen und Personen (Besetzung, Regie, Erstellt von).
pub fn global_search(conn: &Connection, query: &str) -> Result<Value, String> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Ok(json!({"movies": [], "series": [], "episodes": [], "people": [], "total": 0}));
    }
    let has = |hay: &str| hay.to_lowercase().contains(&q);
    let lib = library(conn)?;
    let profile = active_profile(conn);
    let max_age = profile_max_age(conn, profile);
    let playback = load_playback(conn, profile);
    let series_meta = load_series_meta(conn);
    let episode_meta = load_episode_meta(conn);
    let custom_covers = load_custom_covers(conn);

    let mut people: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let mut add_person = |name: &str, movie: bool| {
        let n = name.trim();
        if n.is_empty() || !has(n) {
            return;
        }
        let e = people.entry(n.to_string()).or_insert((0, 0));
        if movie {
            e.0 += 1;
        } else {
            e.1 += 1;
        }
    };

    let mut movies: Vec<Value> = Vec::new();
    for m in lib["movies"].as_array().cloned().unwrap_or_default() {
        let cast = cast_text(m["cast"].as_array().map(|a| a.as_slice()).unwrap_or(&[]));
        let directors = m["directors"]
            .as_array()
            .map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(" "))
            .unwrap_or_default();
        let genres = m["genres"]
            .as_array()
            .map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(" "))
            .unwrap_or_default();
        let year = m["year"].as_i64().map(|y| y.to_string()).unwrap_or_default();
        let hay = format!(
            "{} {} {year} {genres} {cast} {directors}",
            m["title"].as_str().unwrap_or(""),
            m["parsedTitle"].as_str().unwrap_or("")
        );
        if has(&hay) {
            for c in m["cast"].as_array().into_iter().flatten() {
                if let Some(n) = c["name"].as_str() {
                    add_person(n, true);
                }
            }
            for d in m["directors"].as_array().into_iter().flatten() {
                if let Some(n) = d.as_str() {
                    add_person(n, true);
                }
            }
            movies.push(m);
        }
    }

    let mut series: Vec<Value> = Vec::new();
    for s in lib["series"].as_array().cloned().unwrap_or_default() {
        let cast = cast_text(s["cast"].as_array().map(|a| a.as_slice()).unwrap_or(&[]));
        let creators = s["creators"]
            .as_array()
            .map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(" "))
            .unwrap_or_default();
        let genres = s["genres"]
            .as_array()
            .map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(" "))
            .unwrap_or_default();
        let year = s["year"].as_i64().map(|y| y.to_string()).unwrap_or_default();
        let hay = format!(
            "{} {} {year} {genres} {cast} {creators}",
            s["title"].as_str().unwrap_or(""),
            s["parsedTitle"].as_str().unwrap_or("")
        );
        if has(&hay) {
            for c in s["cast"].as_array().into_iter().flatten() {
                if let Some(n) = c["name"].as_str() {
                    add_person(n, false);
                }
            }
            for d in s["creators"].as_array().into_iter().flatten() {
                if let Some(n) = d.as_str() {
                    add_person(n, false);
                }
            }
            series.push(s);
        }
    }
    let mut people_list: Vec<Value> = people
        .into_iter()
        .map(|(name, (m, s))| json!({"name": name, "movies": m, "series": s}))
        .collect();
    people_list.sort_by(|a, b| {
        let ca = a["movies"].as_u64().unwrap_or(0) + a["series"].as_u64().unwrap_or(0);
        let cb = b["movies"].as_u64().unwrap_or(0) + b["series"].as_u64().unwrap_or(0);
        cb.cmp(&ca).then_with(|| {
            a["name"].as_str().unwrap_or("").to_lowercase().cmp(&b["name"].as_str().unwrap_or("").to_lowercase())
        })
    });
    people_list.truncate(24);

    let ep_rows = query_items(
        conn,
        &format!("SELECT {ITEM_COLS} FROM items i WHERE i.kind = 'episode' AND i.missing = 0 ORDER BY i.series_key ASC, COALESCE(i.season,0) ASC, COALESCE(i.episode,0) ASC, i.filename ASC"),
    )?;
    let mut episodes: Vec<Value> = Vec::new();
    for r in &ep_rows {
        let Some(key) = r.series_key.clone() else { continue };
        let sm = series_meta.get(&key);
        if !visible_for_age(sm.and_then(|s| s.age_rating), max_age) {
            continue;
        }
        let season = r.season.unwrap_or(0);
        let episode = r.episode.unwrap_or(0);
        let em = episode_meta.get(&(key.clone(), season, episode));
        let series_title = sm
            .and_then(|s| s.name.clone())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| r.title.clone());
        let ep_title = em
            .and_then(|m| m.name.clone())
            .filter(|s| !s.trim().is_empty());
        let label = format!("S{season:02}E{episode:02}");
        let overview = em.and_then(|m| m.overview.clone()).unwrap_or_default();
        let hay = format!(
            "{series_title} {label} {} {overview}",
            ep_title.clone().unwrap_or_default()
        );
        if !has(&hay) {
            continue;
        }
        let poster = custom_covers
            .get(&custom_cover_key("series", &key))
            .cloned()
            .or_else(|| sm.and_then(|s| s.poster.clone()));
        let pb = playback.get(&r.id);
        episodes.push(json!({
            "id": r.id, "kind": "episode", "seriesKey": key, "seriesTitle": series_title,
            "season": season, "episode": episode, "episodeTitle": ep_title,
            "displayTitle": ep_title.clone().unwrap_or_else(|| format!("Folge {episode}")),
            "episodeOverview": em.and_then(|m| m.overview.clone()),
            "still": em.and_then(|m| m.still.clone()), "airDate": em.and_then(|m| m.air_date.clone()),
            "poster": poster, "path": r.path,
            "progress": pb.map(|p| json!({"position": p.position, "duration": p.duration, "watched": p.watched, "updatedAt": p.updated_at})),
        }));
        if episodes.len() >= 30 {
            break;
        }
    }

    let total = movies.len() + series.len() + episodes.len() + people_list.len();
    Ok(json!({
        "movies": movies, "series": series, "episodes": episodes, "people": people_list, "total": total
    }))
}

// ---------- Doppelte Filme entfernen ----------

/// Liefert (Pfad, Art) eines Eintrags.
pub fn item_path_kind(conn: &Connection, item_id: i64) -> Result<Option<(String, String)>, String> {
    conn.query_row(
        "SELECT path, kind FROM items WHERE id = ?1",
        params![item_id],
        |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
    )
    .optional()
    .map_err(|e| e.to_string())
}

/// Entfernt einen Film aus der Datenbank (Datei bleibt unberührt) und räumt Verweise auf.
pub fn delete_movie_row(conn: &Connection, item_id: i64) -> Result<(), String> {
    let cover = get_custom_cover(conn, "movie", &item_id.to_string());
    conn.execute(
        "DELETE FROM items WHERE id = ?1 AND kind = 'movie'",
        params![item_id],
    )
    .map_err(|e| format!("Film konnte nicht entfernt werden: {e}"))?;
    let _ = conn.execute(
        "DELETE FROM track_prefs WHERE ref = ?1",
        params![format!("movie:{item_id}")],
    );
    cleanup_orphans(conn)?;
    if let Some(p) = cover {
        if !p.is_empty() {
            let _ = fs::remove_file(p);
        }
    }
    Ok(())
}

// ---------- Merkzettel exportieren ----------

pub struct WatchRow {
    pub kind: String,
    pub title: String,
    pub year: Option<i64>,
    pub added_at: i64,
}

pub fn watchlist_rows(conn: &Connection) -> Result<Vec<WatchRow>, String> {
    let profile = active_profile(conn);
    let movie_meta = load_movie_meta(conn);
    let series_meta = load_series_meta(conn);
    let mut stmt = conn
        .prepare("SELECT kind, ref, added_at FROM watchlist WHERE profile_id = ?1 ORDER BY added_at DESC")
        .map_err(|e| e.to_string())?;
    let raw: Vec<(String, String, i64)> = stmt
        .query_map(params![profile], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for (kind, reference, added_at) in raw {
        if kind == "movie" {
            let Ok(id) = reference.parse::<i64>() else { continue };
            let row = conn
                .query_row(
                    "SELECT title, year FROM items WHERE id = ?1 AND kind = 'movie' AND missing = 0",
                    params![id],
                    |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<i64>>(1)?)),
                )
                .optional()
                .ok()
                .flatten();
            let Some((row_title, row_year)) = row else { continue };
            let meta = movie_meta.get(&id);
            let title = meta
                .and_then(|m| m.title.clone())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(row_title);
            let year = meta.and_then(|m| m.year).or(row_year);
            out.push(WatchRow { kind: "movie".into(), title, year, added_at });
        } else {
            let has_items: bool = conn
                .query_row(
                    "SELECT 1 FROM items WHERE series_key = ?1 AND kind = 'episode' AND missing = 0 LIMIT 1",
                    params![reference],
                    |_| Ok(()),
                )
                .optional()
                .ok()
                .flatten()
                .is_some();
            if !has_items {
                continue;
            }
            let row = conn
                .query_row(
                    "SELECT parsed_title, parsed_year FROM series WHERE key = ?1",
                    params![reference],
                    |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<i64>>(1)?)),
                )
                .optional()
                .ok()
                .flatten();
            let meta = series_meta.get(&reference);
            let title = meta
                .and_then(|m| m.name.clone())
                .filter(|s| !s.trim().is_empty())
                .or_else(|| row.as_ref().map(|r| r.0.clone()))
                .unwrap_or_else(|| reference.clone());
            let year = meta
                .and_then(|m| year_of(&m.first_air))
                .or_else(|| row.and_then(|r| r.1));
            out.push(WatchRow { kind: "series".into(), title, year, added_at });
        }
    }
    Ok(out)
}

/// Datum (YYYY-MM-DD) aus einem Unix-Zeitstempel in UTC.
fn fmt_date_iso(ts: i64) -> String {
    let z = ts.div_euclid(86400) + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}

fn csv_field(s: &str) -> String {
    if s.contains([';', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

pub fn watchlist_csv(rows: &[WatchRow]) -> String {
    let mut out = String::from("Art;Titel;Jahr;Hinzugefügt\r\n");
    for r in rows {
        out.push_str(&format!(
            "{};{};{};{}\r\n",
            if r.kind == "movie" { "Film" } else { "Serie" },
            csv_field(&r.title),
            r.year.map(|y| y.to_string()).unwrap_or_default(),
            fmt_date_iso(r.added_at)
        ));
    }
    out
}

pub fn watchlist_text(rows: &[WatchRow]) -> String {
    let mut out = String::from("Merkzettel\r\n\r\n");
    let movies: Vec<&WatchRow> = rows.iter().filter(|r| r.kind == "movie").collect();
    let series: Vec<&WatchRow> = rows.iter().filter(|r| r.kind == "series").collect();
    if !movies.is_empty() {
        out.push_str("Filme:\r\n");
        for r in movies {
            out.push_str(&format!("- {}{}\r\n", r.title, r.year.map(|y| format!(" ({y})")).unwrap_or_default()));
        }
        out.push_str("\r\n");
    }
    if !series.is_empty() {
        out.push_str("Serien:\r\n");
        for r in series {
            out.push_str(&format!("- {}{}\r\n", r.title, r.year.map(|y| format!(" ({y})")).unwrap_or_default()));
        }
    }
    out
}

// ---------- Backup & Wiederherstellen ----------

pub fn backup_to(conn: &Connection, dest: &Path) -> Result<(), String> {
    if let Some(parent) = dest.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| format!("Backup-Ordner konnte nicht angelegt werden: {e}"))?;
        }
    }
    if dest.exists() {
        fs::remove_file(dest).map_err(|e| format!("Vorhandene Backup-Datei konnte nicht ersetzt werden: {e}"))?;
    }
    let path = dest.to_string_lossy().replace('\\', "/");
    let esc = path.replace('\'', "''");
    conn.execute_batch(&format!("VACUUM INTO '{esc}'"))
        .map_err(|e| format!("Backup fehlgeschlagen: {e}"))?;
    Ok(())
}

pub fn restore_from(conn: &Connection, src: &Path) -> Result<(), String> {
    if !src.is_file() {
        return Err("Backup-Datei nicht gefunden.".into());
    }
    {
        let check = Connection::open_with_flags(src, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|e| format!("Backup konnte nicht geöffnet werden: {e}"))?;
        let ok: String = check
            .query_row("PRAGMA integrity_check", [], |r| r.get(0))
            .map_err(|_| "Das ist keine gültige Backup-Datei.".to_string())?;
        if ok != "ok" {
            return Err("Die Backup-Datei ist beschädigt.".into());
        }
        let tables = [
            "settings", "sources", "items", "profiles", "movie_meta", "series", "episode_meta",
            "playback", "favorites", "watchlist", "track_prefs", "custom_covers",
        ];
        for t in tables {
            let exists: bool = check
                .query_row(
                    "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1",
                    params![t],
                    |_| Ok(()),
                )
                .optional()
                .ok()
                .flatten()
                .is_some();
            if !exists {
                return Err("Die Backup-Datei passt nicht zu dieser App (Tabelle fehlt).".into());
            }
        }
        for (t, c) in [
            ("sources", "excludes"),
            ("profiles", "pin"),
            ("series", "status"),
            ("series", "last_air"),
        ] {
            if !table_has_column(&check, t, c) {
                return Err("Die Backup-Datei stammt aus einer älteren Version und kann nicht wiederhergestellt werden.".into());
            }
        }
    }

    let path_str = src.to_string_lossy().to_string();
    conn.execute("ATTACH DATABASE ?1 AS restore_src", params![path_str])
        .map_err(|e| format!("Backup konnte nicht gelesen werden: {e}"))?;
    fn attached_has_column(conn: &Connection, table: &str, col: &str) -> bool {
        if let Ok(mut stmt) = conn.prepare(&format!("PRAGMA restore_src.table_info({table})")) {
            if let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(1)) {
                return rows.flatten().any(|n| n == col);
            }
        }
        false
    }
    fn attached_has_table(conn: &Connection, table: &str) -> bool {
        conn.query_row(
            "SELECT 1 FROM restore_src.sqlite_master WHERE type = 'table' AND name = ?1",
            params![table],
            |_| Ok(()),
        )
        .optional()
        .ok()
        .flatten()
        .is_some()
    }
    let result = (|| -> Result<(), String> {
        let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
        let tables: [(&str, &str); 14] = [
            ("settings", "key, value"),
            ("sources", "id, kind, path, label, host, username, share, enabled, recursive, created_at, last_scan_at, last_error, excludes"),
            ("items", "id, source_id, kind, path, dir, filename, size, mtime, title, year, season, episode, series_key, lang, resolution, cover, missing, added_at"),
            ("profiles", "id, name, created_at, pin, max_age"),
            ("movie_meta", "item_id, tmdb_id, title, overview, poster, backdrop, year, rating, runtime, genres, trailer, cast_json, directors, collection_id, collection_name, collection_poster, age_rating, not_found, updated_at"),
            ("series", "key, parsed_title, parsed_year, tmdb_id, name, overview, poster, backdrop, genres, rating, first_air, trailer, cast_json, creators, not_found, updated_at, status, last_air, age_rating"),
            ("episode_meta", "series_key, season, episode, name, overview, still, air_date, runtime"),
            ("playback", "profile_id, item_id, position, duration, watched, updated_at"),
            ("favorites", "profile_id, kind, ref, added_at"),
            ("watchlist", "profile_id, kind, ref, added_at"),
            ("track_prefs", "ref, audio, subs"),
            ("custom_covers", "kind, ref, path, updated_at"),
            ("categories", "id, profile_id, name, created_at"),
            ("category_items", "category_id, profile_id, kind, ref, added_at"),
        ];
        for (t, cols) in tables {
            // Neue Spalten sind in älteren Backups noch nicht enthalten und bleiben dann leer.
            let present: Vec<&str> = cols
                .split(", ")
                .map(|c| c.trim())
                .filter(|c| attached_has_column(conn, t, c))
                .collect();
            let collist = present.join(", ");
            tx.execute(&format!("DELETE FROM main.{t}"), []).map_err(|e| e.to_string())?;
            // Ältere Backups kennen neue Tabellen (z. B. Kategorien) noch nicht; sie bleiben dann leer.
            if attached_has_table(conn, t) {
                tx.execute(
                    &format!("INSERT INTO main.{t} ({collist}) SELECT {collist} FROM restore_src.{t}"),
                    [],
                )
                .map_err(|e| format!("Tabelle {t}: {e}"))?;
            }
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(())
    })();
    let _ = conn.execute("DETACH DATABASE restore_src", []);
    result.map_err(|e| format!("Wiederherstellen fehlgeschlagen: {e}"))?;
    cleanup_orphans(conn)?;
    migrate(conn);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn add_movie(conn: &Connection, path: &str, title: &str) -> i64 {
        conn.execute(
            "INSERT INTO items(source_id, kind, path, dir, filename, title, lang, added_at) VALUES('s1', 'movie', ?1, 'D', ?2, ?3, 'de', 1)",
            params![path, title, title],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    #[test]
    fn playback_marks_watched_and_resets_position() {
        let conn = open_memory();
        let id = add_movie(&conn, "C:/f/a.mkv", "A");
        save_playback(&conn, id, 600.0, 7200.0, 10).unwrap();
        let lib = library(&conn).unwrap();
        assert_eq!(lib["continue"].as_array().unwrap().len(), 1);
        save_playback(&conn, id, 7000.0, 7200.0, 20).unwrap();
        let lib = library(&conn).unwrap();
        assert_eq!(lib["continue"].as_array().unwrap().len(), 0);
        assert_eq!(lib["history"][0]["progress"]["watched"], true);
        assert_eq!(lib["history"][0]["progress"]["position"], 0.0);
        // Zu kurzer Start wird nicht als Fortschritt gespeichert
        let id2 = add_movie(&conn, "C:/f/b.mkv", "B");
        save_playback(&conn, id2, 2.0, 3600.0, 30).unwrap();
        let pos: f64 = conn
            .query_row("SELECT position FROM playback WHERE item_id = ?1", params![id2], |r| r.get(0))
            .unwrap();
        assert_eq!(pos, 0.0);
    }

    #[test]
    fn series_grouping_and_favorites() {
        let conn = open_memory();
        conn.execute(
            "INSERT INTO items(source_id, kind, path, dir, filename, title, season, episode, series_key, lang, added_at)
             VALUES('s1', 'episode', 'C:/f/Dark/S01E01.mkv', 'C:/f/Dark', 'Dark.S01E01.mkv', 'Dark', 1, 1, 'dark', 'de', 5)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO items(source_id, kind, path, dir, filename, title, season, episode, series_key, lang, added_at)
             VALUES('s1', 'episode', 'C:/f/Dark/S02E03.mkv', 'C:/f/Dark', 'Dark.S02E03.mkv', 'Dark', 2, 3, 'dark', 'de', 7)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO episode_meta(series_key, season, episode, name) VALUES('dark', 1, 1, 'Geheimnisse')",
            [],
        )
        .unwrap();
        set_favorite(&conn, "series", "dark", true).unwrap();
        let lib = library(&conn).unwrap();
        assert_eq!(lib["series"].as_array().unwrap().len(), 1);
        let s = &lib["series"][0];
        assert_eq!(s["seasons"], 2);
        assert_eq!(s["episodes"], 2);
        assert_eq!(s["fav"], true);
        let detail = series_detail(&conn, "dark").unwrap();
        assert_eq!(detail["seasons"].as_array().unwrap().len(), 2);
        assert_eq!(detail["seasons"][0]["episodes"][0]["episodeTitle"], "Geheimnisse");
        assert_eq!(detail["nextUp"]["episode"], 1);
    }

    #[test]
    fn profiles_separate_progress_favorites_and_watchlist() {
        let conn = open_memory();
        let id = add_movie(&conn, "C:/f/a.mkv", "A");
        save_playback(&conn, id, 100.0, 3600.0, 10).unwrap();
        set_favorite(&conn, "movie", &id.to_string(), true).unwrap();
        set_watchlist(&conn, "movie", &id.to_string(), true).unwrap();
        let lib = library(&conn).unwrap();
        assert_eq!(lib["movies"][0]["fav"], true);
        assert_eq!(lib["movies"][0]["wl"], true);
        assert_eq!(lib["movies"][0]["lastPlayedAt"], 10);
        assert_eq!(lib["counts"]["watchlist"], 1);

        let pid = create_profile(&conn, "Gast").unwrap();
        set_active_profile(&conn, pid).unwrap();
        let lib = library(&conn).unwrap();
        assert_eq!(lib["movies"][0]["fav"], false);
        assert_eq!(lib["movies"][0]["wl"], false);
        assert!(lib["movies"][0]["progress"].is_null());
        assert_eq!(lib["continue"].as_array().unwrap().len(), 0);

        save_playback(&conn, id, 200.0, 3600.0, 20).unwrap();
        set_watchlist(&conn, "movie", &id.to_string(), true).unwrap();
        set_active_profile(&conn, 1).unwrap();
        let lib = library(&conn).unwrap();
        assert_eq!(lib["movies"][0]["progress"]["position"], 100.0);
        assert_eq!(lib["movies"][0]["fav"], true);
        assert_eq!(lib["continue"].as_array().unwrap().len(), 1);

        assert!(delete_profile(&conn, 1).is_ok());
        assert_eq!(active_profile(&conn), pid);
        assert!(delete_profile(&conn, pid).is_err());
    }

    #[test]
    fn series_watched_watchlist_and_track_prefs() {
        let conn = open_memory();
        for ep in [1, 2] {
            conn.execute(
                "INSERT INTO items(source_id, kind, path, dir, filename, title, season, episode, series_key, lang, added_at) VALUES('s1','episode',?1,'C:/f',?2,'Dark',1,?3,'dark','de',5)",
                params![format!("C:/f/Dark.S01E0{ep}.mkv"), format!("Dark.S01E0{ep}.mkv"), ep],
            )
            .unwrap();
        }
        conn.execute("INSERT INTO series(key, parsed_title) VALUES('dark','Dark')", []).unwrap();
        set_series_watched(&conn, "dark", Some(1), true).unwrap();
        let lib = library(&conn).unwrap();
        assert_eq!(lib["series"][0]["watched"], 2);
        set_favorite(&conn, "series", "dark", true).unwrap();
        set_watchlist(&conn, "series", "dark", true).unwrap();
        let lib = library(&conn).unwrap();
        assert_eq!(lib["series"][0]["wl"], true);

        set_track_pref(&conn, "series:dark", Some("2"), None).unwrap();
        set_track_pref(&conn, "series:dark", None, Some("1")).unwrap();
        assert_eq!(
            load_track_pref(&conn, "series:dark"),
            (Some("2".into()), Some("1".into()))
        );

        conn.execute("UPDATE items SET missing = 1 WHERE episode = 2", []).unwrap();
        let lib = library(&conn).unwrap();
        assert_eq!(lib["missing"].as_array().unwrap().len(), 1);
        assert_eq!(lib["missing"][0]["episode"], 2);
        assert_eq!(lib["missing"][0]["title"], "Dark");
    }

    #[test]
    fn movie_resume_position_and_speed_per_profile() {
        let conn = open_memory();
        let id = add_movie(&conn, "C:/f/a.mkv", "A");
        save_playback(&conn, id, 600.0, 7200.0, 10).unwrap();
        set_playback_speed(&conn, 1, 1.5).unwrap();
        let info = item_player_info(&conn, id).unwrap();
        assert_eq!(info["start"], 600.0);
        assert_eq!(get_playback_speed(&conn, 1), 1.5);
        assert_eq!(get_playback_speed(&conn, 99), 1.0);

        let pid = create_profile(&conn, "Kind").unwrap();
        set_active_profile(&conn, pid).unwrap();
        let info2 = item_player_info(&conn, id).unwrap();
        assert_eq!(info2["start"], 0.0);
        assert_eq!(get_playback_speed(&conn, pid), 1.0);
        save_playback(&conn, id, 120.0, 7200.0, 20).unwrap();
        set_playback_speed(&conn, pid, 0.75).unwrap();

        set_active_profile(&conn, 1).unwrap();
        assert_eq!(item_player_info(&conn, id).unwrap()["start"], 600.0);
        assert_eq!(get_playback_speed(&conn, 1), 1.5);
        set_active_profile(&conn, pid).unwrap();
        assert_eq!(item_player_info(&conn, id).unwrap()["start"], 120.0);
        assert_eq!(get_playback_speed(&conn, pid), 0.75);
    }

    #[test]
    fn custom_cover_next_up_and_series_status() {
        let conn = open_memory();
        let mid = add_movie(&conn, "C:/f/a.mkv", "A");
        conn.execute(
            "INSERT INTO movie_meta(item_id, tmdb_id, title, poster, updated_at) VALUES(?1, 603, 'Matrix', 'C:/cache/m.jpg', 1)",
            params![mid],
        )
        .unwrap();
        let lib = library(&conn).unwrap();
        assert_eq!(lib["movies"][0]["poster"], "C:/cache/m.jpg");
        assert_eq!(lib["movies"][0]["customCover"], false);
        assert!(movie_id_by_tmdb(&conn, 603).unwrap() == Some(mid));

        set_custom_cover(&conn, "movie", &mid.to_string(), Some("C:/cache/eigen.jpg")).unwrap();
        let lib = library(&conn).unwrap();
        assert_eq!(lib["movies"][0]["poster"], "C:/cache/eigen.jpg");
        assert_eq!(lib["movies"][0]["customCover"], true);
        set_custom_cover(&conn, "movie", &mid.to_string(), None).unwrap();
        let lib = library(&conn).unwrap();
        assert_eq!(lib["movies"][0]["poster"], "C:/cache/m.jpg");

        let mut ep_ids = Vec::new();
        for ep in [1, 2] {
            conn.execute(
                "INSERT INTO items(source_id, kind, path, dir, filename, title, season, episode, series_key, lang, added_at) VALUES('s1','episode',?1,'C:/f',?2,'Dark',1,?3,'dark','de',5)",
                params![format!("C:/f/Dark.S01E0{ep}.mkv"), format!("Dark.S01E0{ep}.mkv"), ep],
            )
            .unwrap();
            ep_ids.push(conn.last_insert_rowid());
        }
        conn.execute(
            "INSERT INTO series(key, parsed_title, name, poster, first_air, status, last_air, tmdb_id) VALUES('dark','Dark','Dark','C:/cache/t.jpg','2017-12-01','Ended','2020-06-27',70523)",
            [],
        )
        .unwrap();
        conn.execute("INSERT INTO episode_meta(series_key, season, episode, name) VALUES('dark', 1, 1, 'Geheimnisse'), ('dark', 1, 2, 'Luegen')", []).unwrap();
        let lib = library(&conn).unwrap();
        let s = &lib["series"][0];
        assert_eq!(s["nextUp"]["itemId"], ep_ids[0]);
        assert_eq!(s["nextUp"]["episode"], 1);
        assert_eq!(s["nextUp"]["episodeTitle"], "Geheimnisse");
        set_watched(&conn, ep_ids[0], true).unwrap();
        let lib = library(&conn).unwrap();
        let s = &lib["series"][0];
        assert_eq!(s["nextUp"]["itemId"], ep_ids[1]);
        assert_eq!(s["nextUp"]["episode"], 2);
        assert_eq!(s["nextUp"]["episodeTitle"], "Luegen");
        let s = &lib["series"][0];
        assert_eq!(s["statusLabel"], "Beendet");
        assert_eq!(s["lastAir"], "2020-06-27");
        assert_eq!(series_key_by_tmdb(&conn, 70523).unwrap().as_deref(), Some("dark"));

        set_custom_cover(&conn, "series", "dark", Some("C:/cache/eigen-serie.jpg")).unwrap();
        let detail = series_detail(&conn, "dark").unwrap();
        assert_eq!(detail["series"]["poster"], "C:/cache/eigen-serie.jpg");
        assert_eq!(detail["series"]["customCover"], true);
        let lib = library(&conn).unwrap();
        assert_eq!(lib["series"][0]["poster"], "C:/cache/eigen-serie.jpg");

        set_watched(&conn, ep_ids[1], true).unwrap();
        let lib = library(&conn).unwrap();
        assert!(lib["series"][0]["nextUp"].is_null());
    }

    #[test]
    fn stats_folders_largest_and_duplicates() {
        let conn = open_memory();
        conn.execute(
            "INSERT INTO sources(id, kind, path, label, enabled, recursive, created_at) VALUES('s1','folder','C:/lib','Lib',1,1,1)",
            [],
        )
        .unwrap();
        let insert = |path: &str, dir: &str, size: i64, title: &str| -> i64 {
            conn.execute(
                "INSERT INTO items(source_id, kind, path, dir, filename, size, title, year, lang, added_at) VALUES('s1','movie',?1,?2,?3,?4,?5,1999,'de',1)",
                params![path, dir, path.rsplit('/').next().unwrap_or(path), size, title],
            )
            .unwrap();
            conn.last_insert_rowid()
        };
        let a = insert("C:/lib/Filme/Matrix.1999.1080p.mkv", "C:/lib/Filme", 1000, "Matrix");
        let b = insert("C:/lib/Extra/Matrix.1999.720p.mkv", "C:/lib/Extra", 400, "Matrix");
        let c = insert("C:/lib/Filme/Anders.1999.mkv", "C:/lib/Filme", 700, "Anders");
        for id in [a, b] {
            conn.execute(
                "INSERT INTO movie_meta(item_id, tmdb_id, title, year, updated_at) VALUES(?1, 603, 'Matrix', 1999, 1)",
                params![id],
            )
            .unwrap();
        }
        conn.execute(
            "INSERT INTO items(source_id, kind, path, dir, filename, size, title, season, episode, series_key, lang, added_at) VALUES('s1','episode','C:/lib/Serien/Show/S01E01.mkv','C:/lib/Serien/Show','S01E01.mkv',300,'Show',1,1,'show','de',1)",
            [],
        )
        .unwrap();

        let st = stats(&conn).unwrap();
        assert_eq!(st["totalSize"], 2400);
        assert_eq!(st["movieCount"], 3);
        assert_eq!(st["seriesCount"], 1);
        assert_eq!(st["episodeCount"], 1);
        let folders = st["folders"].as_array().unwrap();
        let filme = folders.iter().find(|f| f["folder"] == "Filme").unwrap();
        assert_eq!(filme["size"], 1700);
        assert_eq!(filme["movies"], 2);
        let serien = folders.iter().find(|f| f["folder"] == "Serien").unwrap();
        assert_eq!(serien["episodes"], 1);
        assert_eq!(st["largest"][0]["id"], a);
        let dups = st["duplicates"].as_array().unwrap();
        assert_eq!(dups.len(), 1);
        assert_eq!(dups[0]["title"], "Matrix");
        assert_eq!(dups[0]["items"].as_array().unwrap().len(), 2);
        assert_ne!(dups[0]["items"][0]["id"], c);
    }

    #[test]
    fn pin_protection_on_profiles() {
        let conn = open_memory();
        let pid = create_profile(&conn, "Kind").unwrap();
        assert!(set_profile_pin(&conn, pid, None, Some("12")).is_err());
        assert!(set_profile_pin(&conn, pid, None, Some("abcd")).is_err());
        set_profile_pin(&conn, pid, None, Some("1234")).unwrap();
        let list = list_profiles(&conn).unwrap();
        assert_eq!(list.iter().find(|p| p["id"] == pid).unwrap()["hasPin"], true);
        assert_eq!(list.iter().find(|p| p["id"] == 1).unwrap()["hasPin"], false);
        assert_eq!(verify_profile_pin(&conn, pid, "0000").unwrap(), false);
        assert_eq!(verify_profile_pin(&conn, pid, "1234").unwrap(), true);
        assert!(verify_profile_pin(&conn, 1, "egal").unwrap());
        assert!(set_profile_pin(&conn, pid, Some("0000"), Some("5678")).is_err());
        set_profile_pin(&conn, pid, Some("1234"), Some("5678")).unwrap();
        assert_eq!(verify_profile_pin(&conn, pid, "1234").unwrap(), false);
        assert_eq!(verify_profile_pin(&conn, pid, "5678").unwrap(), true);
        set_profile_pin(&conn, pid, Some("5678"), None).unwrap();
        assert_eq!(list_profiles(&conn).unwrap().iter().find(|p| p["id"] == pid).unwrap()["hasPin"], false);
    }

    #[test]
    fn watchlist_export_and_backup_restore() {
        let conn = open_memory();
        let id = add_movie(&conn, "C:/f/a.mkv", "Film; \"Eins\"");
        conn.execute("UPDATE items SET year = 2021 WHERE id = ?1", params![id]).unwrap();
        set_watchlist(&conn, "movie", &id.to_string(), true).unwrap();
        let rows = watchlist_rows(&conn).unwrap();
        assert_eq!(rows.len(), 1);
        let csv = watchlist_csv(&rows);
        assert!(csv.starts_with("Art;Titel;Jahr;Hinzugefügt\r\nFilm;\"Film; \"\"Eins\"\"\";2021;"));
        let txt = watchlist_text(&rows);
        assert!(txt.contains("Filme:\r\n- Film; \"Eins\" (2021)"));
        assert!(!txt.contains("Serien:"));

        save_playback(&conn, id, 300.0, 3600.0, 10).unwrap();
        let pid = create_profile(&conn, "Gast").unwrap();
        set_profile_max_age(&conn, pid, Some(6)).unwrap();
        set_active_profile(&conn, pid).unwrap();
        save_playback(&conn, id, 42.0, 3600.0, 20).unwrap();
        set_active_profile(&conn, 1).unwrap();

        let dir = std::env::temp_dir().join(format!("filme-db-backup-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("backup.db");
        backup_to(&conn, &dest).unwrap();
        assert!(dest.is_file());

        // Daten verändern und danach wiederherstellen
        conn.execute("DELETE FROM watchlist", []).unwrap();
        add_movie(&conn, "C:/f/neu.mkv", "Neu");
        clear_history(&conn).unwrap();
        assert_eq!(library(&conn).unwrap()["movies"].as_array().unwrap().len(), 2);
        assert_eq!(library(&conn).unwrap()["continue"].as_array().unwrap().len(), 0);

        restore_from(&conn, &dest).unwrap();
        let lib = library(&conn).unwrap();
        assert_eq!(lib["movies"].as_array().unwrap().len(), 1);
        assert_eq!(lib["continue"].as_array().unwrap().len(), 1);
        assert_eq!(lib["counts"]["watchlist"], 1);
        assert_eq!(lib["movies"][0]["progress"]["position"], 300.0);
        let profiles_after = list_profiles(&conn).unwrap();
        let gast_after = profiles_after.iter().find(|p| p["name"] == "Gast").unwrap();
        assert_eq!(gast_after["maxAge"], 6);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn backup_restore_keeps_and_clears_categories() {
        let conn = open_memory();
        let movie = add_movie(&conn, "C:/f/a.mkv", "A");
        let cat = create_category(&conn, "Kinder").unwrap();
        set_category_item(&conn, cat, "movie", &movie.to_string(), true).unwrap();
        let dir = std::env::temp_dir().join(format!("filme-db-cat-restore-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("backup.db");
        backup_to(&conn, &dest).unwrap();
        delete_category(&conn, cat).unwrap();
        assert_eq!(library(&conn).unwrap()["categories"].as_array().unwrap().len(), 0);
        // Backup mit Kategorien stellt Kategorien und Zuordnungen wieder her
        restore_from(&conn, &dest).unwrap();
        let lib = library(&conn).unwrap();
        assert_eq!(lib["categories"].as_array().unwrap().len(), 1);
        assert_eq!(lib["categories"][0]["name"], "Kinder");
        let cats: Vec<i64> = lib["movies"][0]["cats"].as_array().unwrap().iter().filter_map(|v| v.as_i64()).collect();
        assert_eq!(cats.len(), 1);
        // Altes Backup ohne Kategorie-Tabellen leert die Kategorien
        let old = dir.join("old.db");
        fs::copy(&dest, &old).unwrap();
        {
            let c = Connection::open(&old).unwrap();
            c.execute_batch("DROP TABLE category_items; DROP TABLE categories;").unwrap();
        }
        restore_from(&conn, &old).unwrap();
        let lib = library(&conn).unwrap();
        assert_eq!(lib["categories"].as_array().unwrap().len(), 0);
        assert_eq!(lib["movies"].as_array().unwrap().len(), 1);
        assert!(lib["movies"][0]["cats"].as_array().unwrap().is_empty());
        let items: i64 = conn.query_row("SELECT COUNT(*) FROM category_items", [], |r| r.get(0)).unwrap();
        assert_eq!(items, 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn fsk_filter_hides_titles_above_profile_limit() {
        let conn = open_memory();
        let a = add_movie(&conn, "C:/f/a.mkv", "Kinderfilm");
        let b = add_movie(&conn, "C:/f/b.mkv", "Actionfilm");
        let c = add_movie(&conn, "C:/f/c.mkv", "Unbekannt");
        conn.execute("INSERT INTO movie_meta(item_id, tmdb_id, title, age_rating, updated_at) VALUES(?1, 1, 'Kinderfilm', 0, 1)", params![a]).unwrap();
        conn.execute("INSERT INTO movie_meta(item_id, tmdb_id, title, age_rating, updated_at) VALUES(?1, 2, 'Actionfilm', 16, 1)", params![b]).unwrap();
        conn.execute("INSERT INTO movie_meta(item_id, tmdb_id, title, age_rating, updated_at) VALUES(?1, 3, 'Unbekannt', NULL, 1)", params![c]).unwrap();
        for (key, age) in [("s1", 6), ("s2", 16)] {
            conn.execute("INSERT INTO series(key, parsed_title, name, age_rating) VALUES(?1, ?2, ?2, ?3)", params![key, key.to_uppercase(), age]).unwrap();
            conn.execute("INSERT INTO items(source_id, kind, path, dir, filename, title, season, episode, series_key, lang, added_at) VALUES('s1','episode',?1,'C:/f',?2,?3,1,1,?4,'de',1)", params![format!("C:/f/{key}.S01E01.mkv"), format!("{key}.S01E01.mkv"), key.to_uppercase(), key]).unwrap();
        }
        save_playback(&conn, b, 10.0, 100.0, 1).unwrap();
        let pid = create_profile(&conn, "Kind").unwrap();
        set_profile_max_age(&conn, pid, Some(6)).unwrap();
        assert!(set_profile_max_age(&conn, pid, Some(7)).is_err());
        set_active_profile(&conn, pid).unwrap();
        let lib = library(&conn).unwrap();
        let titles: Vec<&str> = lib["movies"].as_array().unwrap().iter().filter_map(|m| m["title"].as_str()).collect();
        assert_eq!(titles, vec!["Kinderfilm"]);
        assert_eq!(lib["series"].as_array().unwrap().len(), 1);
        assert_eq!(lib["series"][0]["key"], "s1");
        assert_eq!(lib["continue"].as_array().unwrap().len(), 0);
        assert!(series_detail(&conn, "s2").is_err());
        assert!(series_detail(&conn, "s1").is_ok());
        assert!(item_player_info(&conn, b).is_err());
        assert!(item_player_info(&conn, a).is_ok());
        let st = stats(&conn).unwrap();
        assert_eq!(st["movieCount"], 1);
        assert_eq!(st["episodeCount"], 1);
        let sr = global_search(&conn, "Actionfilm").unwrap();
        assert_eq!(sr["movies"].as_array().unwrap().len(), 0);
        let prof = list_profiles(&conn).unwrap();
        assert_eq!(prof.iter().find(|p| p["name"] == "Kind").unwrap()["maxAge"], 6);
        set_profile_max_age(&conn, pid, None).unwrap();
        let lib = library(&conn).unwrap();
        assert_eq!(lib["movies"].as_array().unwrap().len(), 3);
        assert_eq!(lib["series"].as_array().unwrap().len(), 2);
        assert!(item_player_info(&conn, b).is_ok());
    }

    #[test]
    fn collections_new_today_calendar_and_incomplete() {
        let conn = open_memory();
        let dir = std::env::temp_dir().join(format!("filme-coll-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let poster1 = dir.join("m1.jpg");
        fs::write(&poster1, b"x").unwrap();
        let poster2 = dir.join("m2.jpg");
        fs::write(&poster2, b"x").unwrap();
        let m1 = add_movie(&conn, "C:/f/Matrix.1999.mkv", "Matrix");
        let m2 = add_movie(&conn, "C:/f/Matrix.1999.720p.mkv", "Matrix");
        conn.execute("INSERT INTO movie_meta(item_id, tmdb_id, title, overview, poster, collection_id, collection_name, age_rating, updated_at) VALUES(?1, 603, 'Matrix', 'Neo.', ?2, 10, 'Matrix-Sammlung', 16, 1)", params![m1, poster1.to_string_lossy()]).unwrap();
        conn.execute("INSERT INTO movie_meta(item_id, tmdb_id, title, overview, poster, collection_id, collection_name, age_rating, updated_at) VALUES(?1, 603, 'Matrix', 'Neo.', ?2, 10, 'Matrix-Sammlung', 16, 1)", params![m2, poster2.to_string_lossy()]).unwrap();
        add_movie(&conn, "C:/f/Ohne.2020.mkv", "Ohne");
        assert_eq!(movie_collection(&conn, m1).unwrap(), Some((10, "Matrix-Sammlung".to_string())));

        for (key, title, status, age) in [
            ("show", "Show", "Returning Series", 12),
            ("ende", "Ende", "Ended", 12),
        ] {
            conn.execute("INSERT INTO series(key, parsed_title, name, overview, poster, status, age_rating, updated_at) VALUES(?1, ?2, ?2, 'Text', NULL, ?3, ?4, 1)", params![key, title, status, age]).unwrap();
            conn.execute("INSERT INTO items(source_id, kind, path, dir, filename, title, season, episode, series_key, lang, added_at) VALUES('s1','episode',?1,'C:/f',?2,?3,1,1,?4,'de',?5)", params![format!("C:/f/{title}.S01E01.mkv"), format!("{title}.S01E01.mkv"), title, key, now() - 172800]).unwrap();
            let ep1 = conn.last_insert_rowid();
            conn.execute("INSERT INTO items(source_id, kind, path, dir, filename, title, season, episode, series_key, lang, added_at) VALUES('s1','episode',?1,'C:/f',?2,?3,1,2,?4,'de',?5)", params![format!("C:/f/{title}.S01E02.mkv"), format!("{title}.S01E02.mkv"), title, key, now()]).unwrap();
            conn.execute("INSERT INTO episode_meta(series_key, season, episode, name, air_date) VALUES(?1, 1, 1, 'Start', '2020-01-01'), (?1, 1, 2, 'Neu', '2020-01-02'), (?1, 1, 3, 'Zukunft', '2099-01-02'), (?1, 1, 4, 'Alt', '2020-05-05')", params![key]).unwrap();
            if key == "show" {
                set_watched(&conn, ep1, true).unwrap();
            }
        }
        let lib = library(&conn).unwrap();
        let colls = lib["collections"].as_array().unwrap();
        assert_eq!(colls.len(), 1);
        assert_eq!(colls[0]["name"], "Matrix-Sammlung");
        assert_eq!(colls[0]["movieIds"].as_array().unwrap().len(), 2);
        let show = lib["series"].as_array().unwrap().iter().find(|s| s["key"] == "show").unwrap();
        assert_eq!(show["newToday"].as_array().unwrap().len(), 1);
        assert_eq!(show["newToday"][0]["season"], 1);
        assert_eq!(show["newToday"][0]["episode"], 2);
        assert_eq!(lib["newToday"].as_array().unwrap().len(), 1);
        let cal = lib["calendar"].as_array().unwrap();
        assert_eq!(cal.len(), 1);
        assert_eq!(cal[0]["seriesTitle"], "Show");
        assert_eq!(cal[0]["episode"], 3);
        assert_eq!(cal[0]["episodeTitle"], "Zukunft");
        assert_eq!(cal[0]["hasFile"], false);
        assert!(cal[0]["daysUntil"].as_i64().unwrap() > 20000);
        let inc = &lib["incomplete"];
        let inc_movies = inc["movies"].as_array().unwrap();
        assert_eq!(inc_movies.len(), 1);
        assert_eq!(inc_movies[0]["title"], "Ohne");
        let issues: Vec<&str> = inc_movies[0]["issues"].as_array().unwrap().iter().filter_map(|x| x.as_str()).collect();
        assert!(issues.contains(&"Keine Metadaten"));
        assert!(issues.contains(&"Kein Cover"));
        assert!(!inc_movies.iter().any(|m| m["title"] == "Matrix"));
        assert_eq!(inc["series"].as_array().unwrap().len(), 2);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn global_search_covers_movies_series_episodes_and_people() {
        let conn = open_memory();
        let m = add_movie(&conn, "C:/f/Matrix.1999.mkv", "Matrix");
        conn.execute("INSERT INTO movie_meta(item_id, tmdb_id, title, overview, cast_json, directors, updated_at) VALUES(?1, 603, 'Matrix', 'Neo', '[{\"name\":\"Keanu Reeves\",\"character\":\"Neo\"}]', '[\"Lana Wachowski\"]', 1)", params![m]).unwrap();
        conn.execute("INSERT INTO series(key, parsed_title, name, cast_json, creators) VALUES('dark','Dark','Dark','[{\"name\":\"Louis Hofmann\",\"character\":\"Jonas\"}]','[\"Baran bo Odar\"]')", []).unwrap();
        conn.execute("INSERT INTO items(source_id, kind, path, dir, filename, title, season, episode, series_key, lang, added_at) VALUES('s1','episode','C:/f/Dark.S01E01.mkv','C:/f','Dark.S01E01.mkv','Dark',1,1,'dark','de',1)", []).unwrap();
        conn.execute("INSERT INTO episode_meta(series_key, season, episode, name, overview) VALUES('dark', 1, 1, 'Geheimnisse', 'Ein Junge verschwindet.')", []).unwrap();
        let r = global_search(&conn, "keanu").unwrap();
        assert_eq!(r["movies"].as_array().unwrap().len(), 1);
        assert_eq!(r["people"][0]["name"], "Keanu Reeves");
        let r = global_search(&conn, "Geheimnisse").unwrap();
        assert_eq!(r["episodes"].as_array().unwrap().len(), 1);
        assert_eq!(r["episodes"][0]["episodeTitle"], "Geheimnisse");
        assert_eq!(r["episodes"][0]["seriesTitle"], "Dark");
        let r = global_search(&conn, "S01E01").unwrap();
        assert_eq!(r["episodes"].as_array().unwrap().len(), 1);
        let r = global_search(&conn, "baran").unwrap();
        assert_eq!(r["series"].as_array().unwrap().len(), 1);
        assert_eq!(r["people"][0]["name"], "Baran bo Odar");
        assert_eq!(global_search(&conn, "xyz-nichts").unwrap()["total"], 0);
    }

    #[test]
    fn categories_crud_links_and_profile_separation() {
        let conn = open_memory();
        let movie = add_movie(&conn, "C:/f/a.mkv", "A");
        conn.execute(
            "INSERT INTO items(source_id, kind, path, dir, filename, title, season, episode, series_key, lang, added_at)
             VALUES('s1', 'episode', 'C:/f/Dark/S01E01.mkv', 'C:/f/Dark', 'Dark.S01E01.mkv', 'Dark', 1, 1, 'dark', 'de', 5)",
            [],
        )
        .unwrap();
        // Name prüfen
        assert!(create_category(&conn, "   ").is_err());
        assert!(create_category(&conn, &"x".repeat(41)).is_err());
        let cat = create_category(&conn, "  Kinder  ").unwrap();
        assert!(create_category(&conn, "kinder").is_err());
        let other = create_category(&conn, "Action").unwrap();
        // Zuordnen und in der Bibliothek sehen
        set_category_item(&conn, cat, "movie", &movie.to_string(), true).unwrap();
        set_category_item(&conn, cat, "series", "dark", true).unwrap();
        set_category_item(&conn, other, "movie", &movie.to_string(), true).unwrap();
        assert!(set_category_item(&conn, cat, "movie", "9999", true).is_err());
        let lib = library(&conn).unwrap();
        assert_eq!(lib["categories"].as_array().unwrap().len(), 2);
        assert_eq!(lib["counts"]["categories"], 2);
        let cats: Vec<i64> = lib["movies"][0]["cats"].as_array().unwrap().iter().filter_map(|v| v.as_i64()).collect();
        assert_eq!(cats.len(), 2);
        assert!(cats.contains(&cat) && cats.contains(&other));
        assert_eq!(lib["series"][0]["cats"][0], cat);
        // Umbenennen
        rename_category(&conn, cat, "Familie").unwrap();
        assert!(rename_category(&conn, cat, "action").is_err());
        let lib = library(&conn).unwrap();
        assert!(lib["categories"].as_array().unwrap().iter().any(|c| c["name"] == "Familie"));
        // Entfernen einer Zuordnung
        set_category_item(&conn, other, "movie", &movie.to_string(), false).unwrap();
        let lib = library(&conn).unwrap();
        assert_eq!(lib["movies"][0]["cats"].as_array().unwrap().len(), 1);
        // Anderes Profil sieht eigene Kategorien und keine Zuordnungen des ersten Profils
        let pid = create_profile(&conn, "Gast").unwrap();
        set_active_profile(&conn, pid).unwrap();
        let lib = library(&conn).unwrap();
        assert_eq!(lib["categories"].as_array().unwrap().len(), 0);
        assert_eq!(lib["movies"][0]["cats"].as_array().unwrap().len(), 0);
        assert!(rename_category(&conn, cat, "Fremd").is_err());
        assert!(delete_category(&conn, cat).is_err());
        assert!(set_category_item(&conn, cat, "series", "dark", true).is_err());
        // Kategorie des zweiten Profils ist unabhängig
        let guest_cat = create_category(&conn, "Kinder").unwrap();
        set_category_item(&conn, guest_cat, "series", "dark", true).unwrap();
        set_active_profile(&conn, 1).unwrap();
        assert_eq!(library(&conn).unwrap()["categories"].as_array().unwrap().len(), 2);
        // Löschen entfernt Zuordnungen
        delete_category(&conn, cat).unwrap();
        let lib = library(&conn).unwrap();
        assert_eq!(lib["categories"].as_array().unwrap().len(), 1);
        assert_eq!(lib["series"][0]["cats"].as_array().unwrap().len(), 0);
        let left: i64 = conn.query_row("SELECT COUNT(*) FROM category_items WHERE category_id = ?1", params![cat], |r| r.get(0)).unwrap();
        assert_eq!(left, 0);
        // Profil löschen entfernt dessen Kategorien
        let pid2 = create_profile(&conn, "Weg").unwrap();
        set_active_profile(&conn, pid2).unwrap();
        create_category(&conn, "Temp").unwrap();
        delete_profile(&conn, pid2).unwrap();
        let left: i64 = conn.query_row("SELECT COUNT(*) FROM categories WHERE profile_id = ?1", params![pid2], |r| r.get(0)).unwrap();
        assert_eq!(left, 0);
    }

    #[test]
    fn delete_movie_row_removes_duplicates_and_metadata() {
        let conn = open_memory();
        let a = add_movie(&conn, "C:/f/Matrix.1999.mkv", "Matrix");
        let b = add_movie(&conn, "C:/f/Matrix.1999.720p.mkv", "Matrix");
        for id in [a, b] {
            conn.execute("INSERT INTO movie_meta(item_id, tmdb_id, title, year, updated_at) VALUES(?1, 603, 'Matrix', 1999, 1)", params![id]).unwrap();
        }
        save_playback(&conn, b, 30.0, 100.0, 1).unwrap();
        set_track_pref(&conn, &format!("movie:{b}"), Some("2"), None).unwrap();
        assert_eq!(stats(&conn).unwrap()["duplicates"].as_array().unwrap().len(), 1);
        let (path, kind) = item_path_kind(&conn, b).unwrap().unwrap();
        assert_eq!(path, "C:/f/Matrix.1999.720p.mkv");
        assert_eq!(kind, "movie");
        delete_movie_row(&conn, b).unwrap();
        assert!(item_path_kind(&conn, b).unwrap().is_none());
        assert_eq!(library(&conn).unwrap()["movies"].as_array().unwrap().len(), 1);
        assert!(load_track_pref(&conn, &format!("movie:{b}")).0.is_none());
        assert_eq!(stats(&conn).unwrap()["duplicateCount"], 0);
    }
}
