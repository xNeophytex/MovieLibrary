// Metadaten von TMDB (The Movie Database): Cover, Beschreibungen, Folgenamen.

use crate::db;
use rusqlite::{params, Connection};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub fn api_base() -> String {
    std::env::var("MOVIELIBRARY_TMDB_BASE")
        .or_else(|_| std::env::var("FILME_TMDB_BASE"))
        .unwrap_or_else(|_| "https://api.themoviedb.org/3".to_string())
        .trim_end_matches('/')
        .to_string()
}

pub fn image_base() -> String {
    std::env::var("MOVIELIBRARY_TMDB_IMAGE_BASE")
        .or_else(|_| std::env::var("FILME_TMDB_IMAGE_BASE"))
        .unwrap_or_else(|_| "https://image.tmdb.org/t/p".to_string())
        .trim_end_matches('/')
        .to_string()
}

#[derive(Clone, Default, Serialize, Debug)]
pub struct EnrichStatus {
    pub running: bool,
    pub finished: bool,
    pub total: u32,
    pub done: u32,
    pub found: u32,
    pub not_found: u32,
    pub failed: u32,
    pub error: Option<String>,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Hit {
    pub id: i64,
    pub title: String,
    pub year: Option<i64>,
    pub overview: String,
}

pub struct Tmdb {
    client: reqwest::blocking::Client,
    key: String,
    bearer: bool,
}

fn clean_key(key: &str) -> String {
    let k = key.trim();
    let k = k
        .strip_prefix("Bearer ")
        .or_else(|| k.strip_prefix("bearer "))
        .unwrap_or(k);
    k.trim().to_string()
}

impl Tmdb {
    pub fn new(key: &str) -> Result<Self, String> {
        let key = clean_key(key);
        if key.is_empty() {
            return Err("Kein TMDB-Schlüssel hinterlegt.".into());
        }
        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(25))
            .connect_timeout(Duration::from_secs(10))
            .user_agent(format!("MovieLibrary/{} (Windows)", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| format!("Verbindung konnte nicht vorbereitet werden: {e}"))?;
        let bearer = key.len() > 50;
        Ok(Self {
            client,
            key,
            bearer,
        })
    }

    fn get(&self, path: &str, query: &[(&str, String)]) -> Result<Value, String> {
        let url = format!("{}{}", api_base(), path);
        let mut params: Vec<(&str, String)> = query.to_vec();
        if !self.bearer {
            params.push(("api_key", self.key.clone()));
        }
        let mut req = self.client.get(&url).query(&params);
        if self.bearer {
            req = req.bearer_auth(&self.key);
        }
        let resp = req
            .send()
            .map_err(|e| format!("Keine Verbindung zu TMDB: {e}"))?;
        let status = resp.status();
        if status.as_u16() == 401 {
            return Err("TMDB-Schlüssel ungültig. Bitte in den Einstellungen prüfen.".into());
        }
        if status.as_u16() == 404 {
            return Err("Nicht gefunden.".into());
        }
        if !status.is_success() {
            return Err(format!("TMDB antwortet mit Fehler {}.", status.as_u16()));
        }
        resp.json::<Value>()
            .map_err(|e| format!("TMDB-Antwort konnte nicht gelesen werden: {e}"))
    }
}

fn is_fatal(e: &str) -> bool {
    e.starts_with("TMDB-Schlüssel ungültig") || e.starts_with("Kein TMDB-Schlüssel")
}

fn lang(l: &str) -> Vec<(&'static str, String)> {
    vec![("language", l.to_string())]
}

fn norm_title(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

fn parse_hit(v: &Value) -> Option<Hit> {
    let id = v["id"].as_i64()?;
    let title = v["title"]
        .as_str()
        .or_else(|| v["name"].as_str())
        .unwrap_or("")
        .to_string();
    let date = v["release_date"]
        .as_str()
        .or_else(|| v["first_air_date"].as_str())
        .unwrap_or("");
    let year = date.get(0..4).and_then(|s| s.parse::<i64>().ok());
    let overview = v["overview"].as_str().unwrap_or("").to_string();
    Some(Hit {
        id,
        title,
        year,
        overview,
    })
}

pub fn search(t: &Tmdb, kind: &str, query: &str, year: Option<i64>) -> Result<Vec<Hit>, String> {
    let path = if kind == "series" {
        "/search/tv"
    } else {
        "/search/movie"
    };
    let mut q: Vec<(&str, String)> = vec![
        ("query", query.to_string()),
        ("language", crate::lang::tmdb_code().to_string()),
        ("include_adult", "false".to_string()),
    ];
    if kind != "series" {
        if let Some(y) = year {
            q.push(("year", y.to_string()));
        }
    }
    let mut data = t.get(path, &q)?;
    let mut results = data["results"].as_array().cloned().unwrap_or_default();
    if results.is_empty() && kind != "series" && year.is_some() {
        q.retain(|(k, _)| *k != "year");
        data = t.get(path, &q)?;
        results = data["results"].as_array().cloned().unwrap_or_default();
    }
    Ok(results.iter().filter_map(parse_hit).collect())
}

/// Wählt den besten Treffer (gleicher Titel, ähnliches Jahr).
pub fn pick(hits: &[Hit], title: &str, year: Option<i64>) -> Option<Hit> {
    if hits.is_empty() {
        return None;
    }
    if year.is_none() {
        return Some(hits[0].clone());
    }
    let want = norm_title(title);
    let score = |h: &Hit| -> i32 {
        let mut s = 0;
        let hn = norm_title(&h.title);
        if hn == want {
            s += 100;
        } else if hn.contains(&want) || want.contains(&hn) {
            s += 50;
        }
        if let (Some(a), Some(b)) = (year, h.year) {
            let d = (a - b).abs();
            if d == 0 {
                s += 40;
            } else if d == 1 {
                s += 20;
            } else {
                s -= 30;
            }
        }
        s
    };
    hits.iter().max_by_key(|h| score(h)).cloned()
}

// ---------- Bilder ----------

fn img_path(cache_dir: &Path, sub: &str, name: &str) -> PathBuf {
    cache_dir.join(sub).join(name)
}

fn img_url(size: &str, remote: &str) -> String {
    format!("{}/{}{}", image_base(), size, remote)
}

fn download_image(
    client: &reqwest::blocking::Client,
    url: &str,
    dest: &Path,
) -> Result<(), String> {
    if let Ok(m) = fs::metadata(dest) {
        if m.len() > 0 {
            return Ok(());
        }
    }
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let resp = client
        .get(url)
        .send()
        .map_err(|e| format!("Bild konnte nicht geladen werden: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Bild nicht gefunden ({}).", resp.status().as_u16()));
    }
    let bytes = resp.bytes().map_err(|e| e.to_string())?;
    if bytes.is_empty() {
        return Err("Bild ist leer.".into());
    }
    fs::write(dest, &bytes).map_err(|e| e.to_string())?;
    Ok(())
}

fn fetch_image(
    client: &reqwest::blocking::Client,
    cache_dir: &Path,
    sub: &str,
    name: String,
    size: &str,
    remote: Option<&str>,
) -> Option<String> {
    let remote = remote.filter(|p| !p.is_empty())?;
    let dest = img_path(cache_dir, sub, &name);
    download_image(client, &img_url(size, remote), &dest).ok()?;
    Some(dest.to_string_lossy().to_string())
}

// ---------- Trailer, Besetzung, Regie ----------

fn pick_trailer(videos: &Value) -> Option<String> {
    let arr = videos["results"].as_array()?;
    let mut best: Option<(i32, &str)> = None;
    for v in arr {
        if v["site"].as_str() != Some("YouTube") {
            continue;
        }
        let Some(key) = v["key"].as_str().filter(|k| !k.is_empty()) else {
            continue;
        };
        let mut score = match v["type"].as_str().unwrap_or("") {
            "Trailer" => 5,
            "Teaser" => 2,
            _ => 1,
        };
        if v["official"].as_bool() == Some(true) {
            score += 2;
        }
        if v["iso_639_1"].as_str() == Some("de") {
            score += 2;
        }
        if best.map(|(s, _)| score > s).unwrap_or(true) {
            best = Some((score, key));
        }
    }
    best.map(|(_, k)| k.to_string())
}

fn extract_cast(cast: &Value, limit: usize) -> Vec<Value> {
    cast.as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|c| {
                    let name = c["name"].as_str()?.trim();
                    if name.is_empty() {
                        return None;
                    }
                    let character = c["character"].as_str().or_else(|| {
                        c["roles"]
                            .as_array()
                            .and_then(|r| r.first())
                            .and_then(|r| r["character"].as_str())
                    });
                    Some(json!({"name": name, "character": character.unwrap_or("")}))
                })
                .take(limit)
                .collect()
        })
        .unwrap_or_default()
}

fn extract_names(arr: &Value, key: &str, value: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    if let Some(list) = arr.as_array() {
        for item in list {
            if item[key].as_str() == Some(value) {
                if let Some(n) = item["name"].as_str().map(|s| s.trim()).filter(|s| !s.is_empty()) {
                    if !out.iter().any(|x| x == n) {
                        out.push(n.to_string());
                    }
                }
            }
        }
    }
    out
}

fn extract_people_names(arr: &Value) -> Vec<String> {
    arr.as_array()
        .map(|list| {
            list.iter()
                .filter_map(|p| {
                    p["name"]
                        .as_str()
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                })
                .collect()
        })
        .unwrap_or_default()
}

fn details_query(lang_code: &str) -> Vec<(&'static str, String)> {
    vec![
        ("language", lang_code.to_string()),
        ("append_to_response", "videos,credits,aggregate_credits,release_dates,content_ratings".to_string()),
    ]
}

/// Wandelt eine Altersfreigabe (z. B. „FSK 12“, „12“, „PG-13“) in eine FSK-Stufe um.
fn parse_cert(raw: &str) -> Option<i64> {
    let s = raw.trim().to_uppercase();
    if s.is_empty() {
        return None;
    }
    let us = match s.as_str() {
        "G" | "TV-G" | "TV-Y" | "TV-Y7" | "TV-Y7-FV" => Some(0),
        "PG" | "TV-PG" => Some(6),
        "PG-13" | "TV-14" => Some(12),
        "R" | "TV-MA" => Some(16),
        "NC-17" | "X" => Some(18),
        _ => None,
    };
    if let Some(v) = us {
        return Some(v);
    }
    if s == "NR" || s == "NOT RATED" || s == "UNRATED" || s == "TV-NR" {
        return None;
    }
    let digits: String = s.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    digits.parse::<i64>().ok().map(|n| n.clamp(0, 18))
}

fn movie_age_rating(d: &Value) -> Option<i64> {
    let results = d["release_dates"]["results"].as_array()?;
    for country in ["DE", "AT", "US"] {
        if let Some(c) = results.iter().find(|c| c["iso_3166_1"].as_str() == Some(country)) {
            for rel in c["release_dates"].as_array().into_iter().flatten() {
                if let Some(a) = rel["certification"].as_str().and_then(parse_cert) {
                    return Some(a);
                }
            }
        }
    }
    None
}

fn series_age_rating(d: &Value) -> Option<i64> {
    let results = d["content_ratings"]["results"].as_array()?;
    for country in ["DE", "AT", "US"] {
        if let Some(c) = results.iter().find(|c| c["iso_3166_1"].as_str() == Some(country)) {
            if let Some(a) = c["rating"].as_str().and_then(parse_cert) {
                return Some(a);
            }
        }
    }
    None
}

// ---------- Filme ----------

pub fn apply_movie_by_id(
    conn: &Connection,
    cache_dir: &Path,
    t: &Tmdb,
    item_id: i64,
    tmdb_id: i64,
) -> Result<(), String> {
    let mut d = t.get(&format!("/movie/{tmdb_id}"), &details_query(crate::lang::tmdb_code()))?;
    let overview_empty = |v: &Value| {
        v["overview"]
            .as_str()
            .map(|s| s.trim().is_empty())
            .unwrap_or(true)
    };
    if overview_empty(&d) {
        if let Ok(en) = t.get(&format!("/movie/{tmdb_id}"), &details_query("en-US")) {
            if overview_empty(&d) {
                d["overview"] = en["overview"].clone();
            }
        }
    }
    let title = d["title"].as_str().map(|s| s.to_string());
    let overview = d["overview"]
        .as_str()
        .map(|s| s.to_string())
        .filter(|s| !s.trim().is_empty());
    let year = d["release_date"]
        .as_str()
        .and_then(|s| s.get(0..4))
        .and_then(|y| y.parse::<i64>().ok());
    let rating = d["vote_average"]
        .as_f64()
        .filter(|r| *r > 0.0)
        .map(|r| (r * 10.0).round() / 10.0);
    let runtime = d["runtime"].as_i64().filter(|r| *r > 0);
    let genres: Vec<String> = d["genres"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|g| g["name"].as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();
    let trailer = pick_trailer(&d["videos"]);
    let cast = extract_cast(&d["credits"]["cast"], 12);
    let directors = extract_names(&d["credits"]["crew"], "job", "Director");
    let age_rating = movie_age_rating(&d);
    let collection = d.get("belongs_to_collection").filter(|v| v.is_object());
    let collection_id = collection.and_then(|c| c["id"].as_i64());
    let collection_name = collection
        .and_then(|c| c["name"].as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let collection_poster = match collection_id {
        Some(cid) => fetch_image(
            &t.client,
            cache_dir,
            "posters",
            format!("coll-{cid}.jpg"),
            "w342",
            collection.and_then(|c| c["poster_path"].as_str()),
        ),
        None => None,
    };

    let poster = fetch_image(
        &t.client,
        cache_dir,
        "posters",
        format!("m{tmdb_id}.jpg"),
        "w500",
        d["poster_path"].as_str(),
    );
    let backdrop = fetch_image(
        &t.client,
        cache_dir,
        "backdrops",
        format!("m{tmdb_id}.jpg"),
        "w780",
        d["backdrop_path"].as_str(),
    );

    conn.execute(
        "INSERT INTO movie_meta(item_id, tmdb_id, title, overview, poster, backdrop, year, rating, runtime, genres, trailer, cast_json, directors, collection_id, collection_name, collection_poster, age_rating, not_found, updated_at)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,0,?18)
         ON CONFLICT(item_id) DO UPDATE SET tmdb_id=excluded.tmdb_id, title=excluded.title, overview=excluded.overview,
           poster=excluded.poster, backdrop=excluded.backdrop, year=excluded.year, rating=excluded.rating,
           runtime=excluded.runtime, genres=excluded.genres, trailer=excluded.trailer, cast_json=excluded.cast_json,
           directors=excluded.directors, collection_id=excluded.collection_id, collection_name=excluded.collection_name,
           collection_poster=excluded.collection_poster, age_rating=excluded.age_rating, not_found=0, updated_at=excluded.updated_at",
        params![
            item_id,
            tmdb_id,
            title,
            overview,
            poster,
            backdrop,
            year,
            rating,
            runtime,
            serde_json::to_string(&genres).unwrap_or_else(|_| "[]".into()),
            trailer,
            serde_json::to_string(&cast).unwrap_or_else(|_| "[]".into()),
            serde_json::to_string(&directors).unwrap_or_else(|_| "[]".into()),
            collection_id,
            collection_name,
            collection_poster,
            age_rating,
            db::now()
        ],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn enrich_movie(
    conn: &Connection,
    cache_dir: &Path,
    t: &Tmdb,
    item_id: i64,
    title: &str,
    year: Option<i64>,
) -> Result<bool, String> {
    let hits = search(t, "movie", title, year)?;
    match pick(&hits, title, year) {
        Some(hit) => {
            apply_movie_by_id(conn, cache_dir, t, item_id, hit.id)?;
            Ok(true)
        }
        None => {
            conn.execute(
                "INSERT INTO movie_meta(item_id, not_found, updated_at) VALUES(?1, 1, ?2)
                 ON CONFLICT(item_id) DO UPDATE SET not_found = 1, updated_at = excluded.updated_at",
                params![item_id, db::now()],
            )
            .map_err(|e| e.to_string())?;
            Ok(false)
        }
    }
}

// ---------- Serien ----------

fn fetch_season(
    conn: &Connection,
    cache_dir: &Path,
    t: &Tmdb,
    series_key: &str,
    tmdb_id: i64,
    season: i64,
) -> Result<(), String> {
    let d = t.get(&format!("/tv/{tmdb_id}/season/{season}"), &lang(crate::lang::tmdb_code()))?;
    let eps = d["episodes"].as_array().cloned().unwrap_or_default();

    let mut needed: HashSet<i64> = HashSet::new();
    {
        let mut stmt = conn
            .prepare(
                "SELECT episode FROM items WHERE series_key = ?1 AND season = ?2 AND kind = 'episode' AND missing = 0 AND episode IS NOT NULL",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![series_key, season], |r| r.get::<_, i64>(0))
            .map_err(|e| e.to_string())?;
        for r in rows.flatten() {
            needed.insert(r);
        }
    }

    for e in &eps {
        let Some(num) = e["episode_number"].as_i64() else {
            continue;
        };
        let is_local = needed.contains(&num);
        let name = e["name"]
            .as_str()
            .map(|s| s.to_string())
            .filter(|s| !s.trim().is_empty());
        let overview = e["overview"]
            .as_str()
            .map(|s| s.to_string())
            .filter(|s| !s.trim().is_empty());
        let air_date = e["air_date"]
            .as_str()
            .map(|s| s.to_string())
            .filter(|s| !s.is_empty());
        let runtime = e["runtime"].as_i64().filter(|r| *r > 0);
        // Folgenbild nur für vorhandene Dateien herunterladen
        let still = if is_local {
            fetch_image(
                &t.client,
                cache_dir,
                "stills",
                format!("t{tmdb_id}-s{season}e{num}.jpg"),
                "w300",
                e["still_path"].as_str(),
            )
        } else {
            None
        };
        conn.execute(
            "INSERT INTO episode_meta(series_key, season, episode, name, overview, still, air_date, runtime)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8)
             ON CONFLICT(series_key, season, episode) DO UPDATE SET name=excluded.name, overview=excluded.overview,
               still=excluded.still, air_date=excluded.air_date, runtime=excluded.runtime",
            params![series_key, season, num, name, overview, still, air_date, runtime],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn apply_series_by_id(
    conn: &Connection,
    cache_dir: &Path,
    t: &Tmdb,
    series_key: &str,
    tmdb_id: i64,
) -> Result<(), String> {
    let mut d = t.get(&format!("/tv/{tmdb_id}"), &details_query(crate::lang::tmdb_code()))?;
    let overview_empty = |v: &Value| {
        v["overview"]
            .as_str()
            .map(|s| s.trim().is_empty())
            .unwrap_or(true)
    };
    if overview_empty(&d) {
        if let Ok(en) = t.get(&format!("/tv/{tmdb_id}"), &details_query("en-US")) {
            if overview_empty(&d) {
                d["overview"] = en["overview"].clone();
            }
        }
    }
    let name = d["name"].as_str().map(|s| s.to_string());
    let overview = d["overview"]
        .as_str()
        .map(|s| s.to_string())
        .filter(|s| !s.trim().is_empty());
    let first_air = d["first_air_date"]
        .as_str()
        .map(|s| s.to_string())
        .filter(|s| !s.is_empty());
    let rating = d["vote_average"]
        .as_f64()
        .filter(|r| *r > 0.0)
        .map(|r| (r * 10.0).round() / 10.0);
    let genres: Vec<String> = d["genres"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|g| g["name"].as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();
    let poster = fetch_image(
        &t.client,
        cache_dir,
        "posters",
        format!("t{tmdb_id}.jpg"),
        "w500",
        d["poster_path"].as_str(),
    );
    let backdrop = fetch_image(
        &t.client,
        cache_dir,
        "backdrops",
        format!("t{tmdb_id}.jpg"),
        "w780",
        d["backdrop_path"].as_str(),
    );
    let trailer = pick_trailer(&d["videos"]);
    let mut cast = extract_cast(&d["aggregate_credits"]["cast"], 12);
    if cast.is_empty() {
        cast = extract_cast(&d["credits"]["cast"], 12);
    }
    let creators = extract_people_names(&d["created_by"]);
    let status = d["status"]
        .as_str()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let last_air = d["last_air_date"]
        .as_str()
        .map(|s| s.to_string())
        .filter(|s| !s.is_empty());
    let age_rating = series_age_rating(&d);

    conn.execute(
        "UPDATE series SET tmdb_id=?1, name=?2, overview=?3, poster=?4, backdrop=?5, genres=?6, rating=?7, first_air=?8, trailer=?9, cast_json=?10, creators=?11, status=?12, last_air=?13, age_rating=?14, not_found=0, updated_at=?15 WHERE key=?16",
        params![
            tmdb_id,
            name,
            overview,
            poster,
            backdrop,
            serde_json::to_string(&genres).unwrap_or_else(|_| "[]".into()),
            rating,
            first_air,
            trailer,
            serde_json::to_string(&cast).unwrap_or_else(|_| "[]".into()),
            serde_json::to_string(&creators).unwrap_or_else(|_| "[]".into()),
            status,
            last_air,
            age_rating,
            db::now(),
            series_key
        ],
    )
    .map_err(|e| e.to_string())?;

    // Staffeln: vorhandene Dateien plus alle Staffeln, die TMDB kennt
    let mut seasons: std::collections::BTreeSet<i64> = std::collections::BTreeSet::new();
    {
        let mut stmt = conn
            .prepare("SELECT DISTINCT season FROM items WHERE series_key = ?1 AND kind = 'episode' AND missing = 0 AND season IS NOT NULL ORDER BY season")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![series_key], |r| r.get::<_, i64>(0))
            .map_err(|e| e.to_string())?;
        for r in rows.flatten() {
            seasons.insert(r);
        }
    }
    if let Some(list) = d["seasons"].as_array() {
        for s in list {
            if let Some(n) = s["season_number"].as_i64() {
                if n >= 1 {
                    seasons.insert(n);
                }
            }
        }
    }
    for s in seasons {
        // Fehler bei einer Staffel sollen die übrigen nicht verhindern
        let _ = fetch_season(conn, cache_dir, t, series_key, tmdb_id, s);
    }
    Ok(())
}

pub fn enrich_series(
    conn: &Connection,
    cache_dir: &Path,
    t: &Tmdb,
    key: &str,
    title: &str,
    year: Option<i64>,
) -> Result<bool, String> {
    let hits = search(t, "series", title, year)?;
    match pick(&hits, title, year) {
        Some(hit) => {
            apply_series_by_id(conn, cache_dir, t, key, hit.id)?;
            Ok(true)
        }
        None => {
            conn.execute(
                "UPDATE series SET not_found = 1, updated_at = ?1 WHERE key = ?2",
                params![db::now(), key],
            )
            .map_err(|e| e.to_string())?;
            Ok(false)
        }
    }
}

// ---------- Massen-Abgleich ----------

pub fn run_enrich(
    db_path: &Path,
    cache_dir: &Path,
    key: &str,
    status: Arc<Mutex<EnrichStatus>>,
    force: bool,
) {
    let result = run_enrich_inner(db_path, cache_dir, key, &status, force);
    if let Err(e) = result {
        if let Ok(mut s) = status.lock() {
            s.running = false;
            s.finished = true;
            s.error = Some(e);
        }
    }
}

fn set_error(_status: &Arc<Mutex<EnrichStatus>>, msg: &str) -> Result<(), String> {
    Err(msg.to_string())
}

fn run_enrich_inner(
    db_path: &Path,
    cache_dir: &Path,
    key: &str,
    status: &Arc<Mutex<EnrichStatus>>,
    force: bool,
) -> Result<(), String> {
    let t = Tmdb::new(key)?;
    let conn = db::open(db_path)?;
    let force_flag = if force { 1 } else { 0 };

    let movies: Vec<(i64, String, Option<i64>)> = {
        let mut stmt = conn
            .prepare(
                "SELECT i.id, i.title, i.year FROM items i LEFT JOIN movie_meta m ON m.item_id = i.id
                 WHERE i.kind = 'movie' AND i.missing = 0 AND (m.item_id IS NULL OR ?1 = 1)
                 ORDER BY i.id ASC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![force_flag], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<i64>>(2)?))
            })
            .map_err(|e| e.to_string())?;
        rows.flatten().collect()
    };
    let series: Vec<(String, String, Option<i64>)> = {
        let mut stmt = conn
            .prepare(
                "SELECT s.key, COALESCE(NULLIF(s.parsed_title, ''), s.key), s.parsed_year FROM series s
                 WHERE EXISTS(SELECT 1 FROM items i WHERE i.series_key = s.key AND i.kind = 'episode' AND i.missing = 0)
                   AND (s.updated_at IS NULL OR ?1 = 1)
                 ORDER BY s.key ASC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![force_flag], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<i64>>(2)?))
            })
            .map_err(|e| e.to_string())?;
        rows.flatten().collect()
    };

    let total = (movies.len() + series.len()) as u32;
    {
        let mut s = status.lock().map_err(|_| "Status gesperrt".to_string())?;
        s.total = total;
        s.done = 0;
        s.found = 0;
        s.not_found = 0;
        s.failed = 0;
        s.error = None;
        s.message = None;
        s.finished = false;
        s.running = true;
    }

    let mut consecutive = 0u32;

    for (id, title, year) in &movies {
        let res = enrich_movie(&conn, cache_dir, &t, *id, title, *year);
        {
            let mut s = status.lock().map_err(|_| "Status gesperrt".to_string())?;
            match res {
                Ok(true) => {
                    s.found += 1;
                    consecutive = 0;
                }
                Ok(false) => {
                    s.not_found += 1;
                    consecutive = 0;
                }
                Err(ref e) if is_fatal(e) => return set_error(status, e),
                Err(_) => {
                    s.failed += 1;
                    consecutive += 1;
                }
            }
            s.done += 1;
        }
        if consecutive >= 5 {
            return set_error(
                status,
                "Keine Verbindung zu TMDB. Bitte die Internetverbindung prüfen.",
            );
        }
        std::thread::sleep(Duration::from_millis(60));
    }

    for (key, title, year) in &series {
        let res = enrich_series(&conn, cache_dir, &t, key, title, *year);
        {
            let mut s = status.lock().map_err(|_| "Status gesperrt".to_string())?;
            match res {
                Ok(true) => {
                    s.found += 1;
                    consecutive = 0;
                }
                Ok(false) => {
                    s.not_found += 1;
                    consecutive = 0;
                }
                Err(ref e) if is_fatal(e) => return set_error(status, e),
                Err(_) => {
                    s.failed += 1;
                    consecutive += 1;
                }
            }
            s.done += 1;
        }
        if consecutive >= 5 {
            return set_error(
                status,
                "Keine Verbindung zu TMDB. Bitte die Internetverbindung prüfen.",
            );
        }
        std::thread::sleep(Duration::from_millis(60));
    }

    let mut s = status.lock().map_err(|_| "Status gesperrt".to_string())?;
    s.done = s.total;
    s.running = false;
    s.finished = true;
    s.message = Some(format!(
        "{} gefunden, {} ohne Treffer, {} fehlgeschlagen",
        s.found, s.not_found, s.failed
    ));
    Ok(())
}

// ---------- Befehls-Helfer ----------

pub fn check_key(key: &str) -> Result<String, String> {
    let t = Tmdb::new(key)?;
    t.get("/configuration", &[])?;
    Ok("Der Schlüssel funktioniert.".into())
}

pub fn search_hits(key: &str, kind: &str, query: &str, year: Option<i64>) -> Result<Vec<Hit>, String> {
    let t = Tmdb::new(key)?;
    let mut hits = search(&t, kind, query, year)?;
    hits.truncate(12);
    Ok(hits)
}

pub fn search_json(key: &str, kind: &str, query: &str, year: Option<i64>) -> Result<Value, String> {
    let hits = search_hits(key, kind, query, year)?;
    Ok(json!(hits))
}

/// Empfehlungen (ähnliche Filme oder Serien) von TMDB laden, inklusive Poster im Cache.
pub fn fetch_recommendations(
    t: &Tmdb,
    cache_dir: &Path,
    kind: &str,
    tmdb_id: i64,
) -> Result<Vec<Value>, String> {
    let path = if kind == "series" {
        format!("/tv/{tmdb_id}/recommendations")
    } else {
        format!("/movie/{tmdb_id}/recommendations")
    };
    let d = t.get(&path, &lang(crate::lang::tmdb_code()))?;
    let arr = d["results"].as_array().cloned().unwrap_or_default();
    let mut out: Vec<Value> = Vec::new();
    let mut seen: HashSet<i64> = HashSet::new();
    for v in arr {
        let Some(id) = v["id"].as_i64() else { continue };
        if id == tmdb_id || !seen.insert(id) {
            continue;
        }
        let title = v["title"]
            .as_str()
            .or_else(|| v["name"].as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if title.is_empty() {
            continue;
        }
        let date = v["release_date"]
            .as_str()
            .or_else(|| v["first_air_date"].as_str())
            .unwrap_or("");
        let year = date.get(0..4).and_then(|y| y.parse::<i64>().ok());
        let overview = v["overview"].as_str().unwrap_or("").to_string();
        let rating = v["vote_average"]
            .as_f64()
            .filter(|r| *r > 0.0)
            .map(|r| (r * 10.0).round() / 10.0);
        let prefix = if kind == "series" { "t" } else { "m" };
        let poster = fetch_image(
            &t.client,
            cache_dir,
            "posters",
            format!("rec-{prefix}{id}.jpg"),
            "w342",
            v["poster_path"].as_str(),
        );
        out.push(json!({
            "tmdbId": id, "title": title, "year": year, "overview": overview,
            "rating": rating, "poster": poster,
        }));
        if out.len() >= 10 {
            break;
        }
    }
    Ok(out)
}

/// Lädt eine Film-Sammlung (z. B. Matrix-Reihe) von TMDB inklusive Cover im Cache.
pub fn fetch_collection(
    t: &Tmdb,
    cache_dir: &Path,
    collection_id: i64,
    fallback_name: &str,
) -> Result<Value, String> {
    let d = t.get(&format!("/collection/{collection_id}"), &lang(crate::lang::tmdb_code()))?;
    let name = d["name"]
        .as_str()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| fallback_name.to_string());
    let mut parts: Vec<Value> = Vec::new();
    for p in d["parts"].as_array().cloned().unwrap_or_default() {
        let Some(id) = p["id"].as_i64() else { continue };
        let title = p["title"].as_str().unwrap_or("").trim().to_string();
        if title.is_empty() {
            continue;
        }
        let year = p["release_date"]
            .as_str()
            .and_then(|s| s.get(0..4))
            .and_then(|y| y.parse::<i64>().ok());
        let poster = fetch_image(
            &t.client,
            cache_dir,
            "posters",
            format!("coll-{id}.jpg"),
            "w342",
            p["poster_path"].as_str(),
        );
        let rating = p["vote_average"]
            .as_f64()
            .filter(|r| *r > 0.0)
            .map(|r| (r * 10.0).round() / 10.0);
        parts.push(json!({
            "tmdbId": id, "title": title, "year": year,
            "overview": p["overview"].as_str().unwrap_or(""),
            "rating": rating, "poster": poster,
        }));
    }
    parts.sort_by_key(|p| (p["year"].as_i64().unwrap_or(9999), p["tmdbId"].as_i64().unwrap_or(0)));
    Ok(json!({"id": collection_id, "name": name, "parts": parts}))
}

pub fn clear_meta(conn: &Connection, kind: &str, reference: &str) -> Result<(), String> {
    if kind == "series" {
        conn.execute(
            "UPDATE series SET tmdb_id=NULL, name=NULL, overview=NULL, poster=NULL, backdrop=NULL, genres=NULL, rating=NULL, first_air=NULL, trailer=NULL, cast_json=NULL, creators=NULL, status=NULL, last_air=NULL, age_rating=NULL, not_found=0, updated_at=NULL WHERE key=?1",
            params![reference],
        )
        .map_err(|e| e.to_string())?;
        conn.execute(
            "DELETE FROM episode_meta WHERE series_key = ?1",
            params![reference],
        )
        .map_err(|e| e.to_string())?;
    } else if let Ok(item_id) = reference.parse::<i64>() {
        conn.execute(
            "DELETE FROM movie_meta WHERE item_id = ?1",
            params![item_id],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    fn spawn_mock() -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut s = stream;
                let mut buf = [0u8; 8192];
                let n = s.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let target = req
                    .lines()
                    .next()
                    .and_then(|l| l.split_whitespace().nth(1))
                    .unwrap_or("/")
                    .to_string();
                let path = target.split('?').next().unwrap_or("/");
                let json_body = |v: Value| {
                    let body = v.to_string();
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    )
                };
                let raw = |bytes: &[u8], ct: &str| {
                    let mut head = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: {ct}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        bytes.len()
                    )
                    .into_bytes();
                    head.extend_from_slice(bytes);
                    head
                };
                let resp: Vec<u8> = if path == "/3/configuration" {
                    json_body(json!({"images": {"secure_base_url": "http://x"}})).into_bytes()
                } else if path == "/3/search/movie" && target.contains("Matrix") {
                    json_body(json!({"results": [{"id": 603, "title": "Matrix", "release_date": "1999-03-30", "overview": "Neo"}]})).into_bytes()
                } else if path == "/3/search/movie" && target.contains("Unbekannt") {
                    json_body(json!({"results": []})).into_bytes()
                } else if path == "/3/movie/603" {
                    json_body(json!({
                        "id": 603, "title": "Matrix", "overview": "Ein Hacker erfaehrt die Wahrheit.",
                        "poster_path": "/p.jpg", "backdrop_path": "/b.jpg", "release_date": "1999-03-30",
                        "vote_average": 8.23, "runtime": 136,
                        "genres": [{"name": "Action"}, {"name": "Science Fiction"}],
                        "videos": {"results": [
                            {"site": "YouTube", "type": "Teaser", "key": "teaser1", "official": false, "iso_639_1": "en"},
                            {"site": "YouTube", "type": "Trailer", "key": "trailerDE", "official": true, "iso_639_1": "de"}
                        ]},
                        "credits": {
                            "cast": [{"name": "Keanu Reeves", "character": "Neo"}, {"name": "Carrie-Anne Moss", "character": "Trinity"}],
                            "crew": [{"job": "Director", "name": "Lana Wachowski"}, {"job": "Producer", "name": "Joel Silver"}]
                        },
                        "belongs_to_collection": {"id": 10, "name": "Matrix-Sammlung", "poster_path": "/col.jpg"},
                        "release_dates": {"results": [{"iso_3166_1": "DE", "release_dates": [{"certification": "16"}]}]}
                    }))
                    .into_bytes()
                } else if path == "/3/collection/10" {
                    json_body(json!({
                        "id": 10, "name": "Matrix-Sammlung",
                        "parts": [
                            {"id": 603, "title": "Matrix", "release_date": "1999-03-30", "poster_path": "/c603.jpg", "vote_average": 8.2},
                            {"id": 604, "title": "Matrix Reloaded", "release_date": "2003-05-15", "poster_path": "/rec.jpg", "vote_average": 7.1},
                            {"id": 605, "title": "Matrix Revolutions", "release_date": "2003-11-05", "poster_path": "/c605.jpg", "vote_average": 6.7}
                        ]
                    }))
                    .into_bytes()
                } else if path == "/3/search/tv" && target.contains("SeriesX") {
                    json_body(json!({"results": [{"id": 800, "name": "SeriesX", "first_air_date": "2020-01-01", "overview": "x"}]})).into_bytes()
                } else if path == "/3/tv/800" {
                    json_body(json!({
                        "id": 800, "name": "SeriesX", "overview": "Laeuft noch.",
                        "first_air_date": "2020-01-01", "vote_average": 7.5, "genres": [{"name": "Drama"}],
                        "status": "Returning Series", "last_air_date": "2026-12-01",
                        "seasons": [{"season_number": 1}],
                        "content_ratings": {"results": [{"iso_3166_1": "DE", "rating": "6"}]}
                    }))
                    .into_bytes()
                } else if path == "/3/tv/800/season/1" {
                    json_body(json!({"episodes": [
                        {"episode_number": 1, "name": "Start", "overview": "Beginn.", "air_date": "2020-01-01", "runtime": 40},
                        {"episode_number": 2, "name": "Zukunft", "overview": "Kommt bald.", "air_date": "2099-01-02", "runtime": 42}
                    ]}))
                    .into_bytes()
                } else if path == "/3/search/tv" && target.contains("Dark") {
                    json_body(json!({"results": [{"id": 70523, "name": "Dark", "first_air_date": "2017-12-01", "overview": "x"}]})).into_bytes()
                } else if path == "/3/tv/70523" {
                    json_body(json!({
                        "id": 70523, "name": "Dark", "overview": "Mysterioese Ereignisse.",
                        "poster_path": "/tv.jpg", "backdrop_path": "/tvb.jpg", "first_air_date": "2017-12-01",
                        "vote_average": 8.44, "genres": [{"name": "Drama"}],
                        "status": "Ended", "last_air_date": "2020-06-27",
                        "seasons": [{"season_number": 1}, {"season_number": 2}],
                        "created_by": [{"name": "Baran bo Odar"}],
                        "videos": {"results": [{"site": "YouTube", "type": "Trailer", "key": "tvTrailer", "official": true, "iso_639_1": "de"}]},
                        "aggregate_credits": {"cast": [{"name": "Louis Hofmann", "roles": [{"character": "Jonas Kahnwald"}]}]},
                        "content_ratings": {"results": [{"iso_3166_1": "DE", "rating": "16"}]}
                    }))
                    .into_bytes()
                } else if path == "/3/movie/603/recommendations" {
                    json_body(json!({"results": [
                        {"id": 604, "title": "Matrix Reloaded", "release_date": "2003-05-15", "overview": "Fortsetzung", "vote_average": 7.1, "poster_path": "/rec.jpg"},
                        {"id": 603, "title": "Matrix", "release_date": "1999-03-30"}
                    ]}))
                    .into_bytes()
                } else if path == "/3/tv/70523/recommendations" {
                    json_body(json!({"results": [
                        {"id": 1399, "name": "Andere Serie", "first_air_date": "2011-04-17", "overview": "x", "vote_average": 8.4}
                    ]}))
                    .into_bytes()
                } else if path == "/3/tv/70523/season/1" {
                    json_body(json!({"episodes": [
                        {"episode_number": 1, "name": "Geheimnisse", "overview": "Folge eins.", "still_path": "/s1.jpg", "air_date": "2017-12-01", "runtime": 51},
                        {"episode_number": 2, "name": "Luegen", "overview": "Folge zwei.", "still_path": "/s2.jpg", "air_date": "2017-12-01", "runtime": 44}
                    ]}))
                    .into_bytes()
                } else if path == "/3/tv/70523/season/2" {
                    json_body(json!({"episodes": [
                        {"episode_number": 1, "name": "Staffel zwei", "overview": "Fehlt lokal.", "air_date": "2019-06-21", "runtime": 53}
                    ]}))
                    .into_bytes()
                } else if path.starts_with("/t/p/") {
                    raw(&[0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3, 4], "image/jpeg")
                } else {
                    b"HTTP/1.1 404 Not Found\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}".to_vec()
                };
                let _ = s.write_all(&resp);
            }
        });
        format!("http://127.0.0.1:{port}")
    }

    #[test]
    fn enrich_fetches_metadata_posters_and_episodes() {
        let base = spawn_mock();
        std::env::set_var("FILME_TMDB_BASE", format!("{base}/3"));
        std::env::set_var("FILME_TMDB_IMAGE_BASE", format!("{base}/t/p"));

        let dir = std::env::temp_dir().join(format!("filme-tmdb-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("library.db");

        {
            let conn = db::open(&db_path).unwrap();
            conn.execute(
                "INSERT INTO items(source_id, kind, path, dir, filename, title, year, lang, added_at) VALUES('s1','movie','C:/f/Matrix.1999.mkv','C:/f','Matrix.1999.mkv','Matrix',1999,'de',1)",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO items(source_id, kind, path, dir, filename, title, year, lang, added_at) VALUES('s1','movie','C:/f/Unbekannt.2020.mkv','C:/f','Unbekannt.2020.mkv','Unbekannt',2020,'de',1)",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO series(key, parsed_title, parsed_year) VALUES('dark','Dark',2017)",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO items(source_id, kind, path, dir, filename, title, season, episode, series_key, lang, added_at) VALUES('s1','episode','C:/f/Dark.S01E01.mkv','C:/f','Dark.S01E01.mkv','Dark',1,1,'dark','de',1)",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO series(key, parsed_title, parsed_year) VALUES('seriesx','SeriesX',2020)",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO items(source_id, kind, path, dir, filename, title, season, episode, series_key, lang, added_at) VALUES('s1','episode','C:/f/SeriesX.S01E01.mkv','C:/f','SeriesX.S01E01.mkv','SeriesX',1,1,'seriesx','de',1)",
                [],
            )
            .unwrap();
        }

        let status = Arc::new(Mutex::new(EnrichStatus::default()));
        run_enrich(&db_path, &dir, "test-key", status.clone(), false);
        let st = status.lock().unwrap().clone();
        assert_eq!(st.error, None);
        assert!(st.finished && !st.running);
        assert_eq!(st.total, 4);
        assert_eq!(st.done, 4);
        assert_eq!(st.found, 3);
        assert_eq!(st.not_found, 1);
        assert_eq!(st.failed, 0);

        let conn = db::open(&db_path).unwrap();
        let lib = db::library(&conn).unwrap();
        let movie = lib["movies"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["parsedTitle"] == "Matrix")
            .unwrap();
        assert_eq!(movie["title"], "Matrix");
        assert_eq!(movie["year"], 1999);
        assert_eq!(movie["runtime"], 136);
        assert_eq!(movie["rating"], 8.2);
        assert_eq!(movie["genres"][1], "Science Fiction");
        assert_eq!(movie["trailer"], "trailerDE");
        assert_eq!(movie["cast"][0]["name"], "Keanu Reeves");
        assert_eq!(movie["cast"][0]["character"], "Neo");
        assert_eq!(movie["directors"][0], "Lana Wachowski");
        assert_eq!(movie["directors"].as_array().unwrap().len(), 1);
        let poster = movie["poster"].as_str().unwrap();
        assert!(Path::new(poster).exists());
        assert!(poster.ends_with("posters\\m603.jpg") || poster.ends_with("posters/m603.jpg"));

        let matrix_id = movie["id"].as_i64().unwrap();
        assert_eq!(movie["ageRating"], 16);
        assert_eq!(db::movie_collection(&conn, matrix_id).unwrap(), Some((10, "Matrix-Sammlung".to_string())));
        let cols = lib["collections"].as_array().unwrap();
        assert_eq!(cols.len(), 1);
        assert_eq!(cols[0]["name"], "Matrix-Sammlung");
        assert!(cols[0]["movieIds"].as_array().unwrap().contains(&json!(matrix_id)));

        let series = lib["series"].as_array().unwrap().iter().find(|s| s["key"] == "dark").unwrap();
        assert_eq!(series["title"], "Dark");
        assert_eq!(series["ageRating"], 16);
        assert_eq!(series["watched"], 0);
        assert_eq!(series["trailer"], "tvTrailer");
        assert_eq!(series["cast"][0]["name"], "Louis Hofmann");
        assert_eq!(series["creators"][0], "Baran bo Odar");
        assert_eq!(series["status"], "Ended");
        assert_eq!(series["statusLabel"], "Beendet");
        assert_eq!(series["lastAir"], "2020-06-27");
        assert_eq!(series["firstAir"], "2017-12-01");

        // Empfehlungen inklusive Poster und Abgleich mit der Bibliothek
        let t = Tmdb::new("test-key").unwrap();
        let recs = fetch_recommendations(&t, &dir, "movie", 603).unwrap();
        assert_eq!(recs.len(), 1);
        assert_eq!(recs[0]["title"], "Matrix Reloaded");
        assert_eq!(recs[0]["year"], 2003);
        assert!(recs[0]["poster"].as_str().unwrap().ends_with("rec-m604.jpg"));
        assert_eq!(db::movie_id_by_tmdb(&conn, 604).unwrap(), None);
        assert_eq!(db::movie_id_by_tmdb(&conn, 603).unwrap(), Some(matrix_id));

        // Sammlung mit allen Teilen inklusive Cover
        let coll = fetch_collection(&t, &dir, 10, "Fallback").unwrap();
        assert_eq!(coll["name"], "Matrix-Sammlung");
        let parts = coll["parts"].as_array().unwrap();
        assert_eq!(parts.len(), 3);
        assert_eq!(parts[1]["title"], "Matrix Reloaded");
        assert_eq!(parts[1]["year"], 2003);
        assert!(parts[1]["poster"].as_str().unwrap().ends_with("coll-604.jpg"));
        assert!(Path::new(parts[1]["poster"].as_str().unwrap()).exists());

        // Laufende Serie: Alterfreigabe und Kalender-Eintrag
        let sx = lib["series"].as_array().unwrap().iter().find(|s| s["key"] == "seriesx").unwrap();
        assert_eq!(sx["ageRating"], 6);
        assert_eq!(sx["statusLabel"], "Läuft noch");
        let cal = lib["calendar"].as_array().unwrap();
        assert_eq!(cal.len(), 1, "{cal:?}");
        assert_eq!(cal[0]["seriesTitle"], "SeriesX");
        assert_eq!(cal[0]["episode"], 2);
        assert_eq!(cal[0]["episodeTitle"], "Zukunft");
        assert_eq!(cal[0]["hasFile"], false);
        assert_eq!(cal[0]["overview"], "Kommt bald.");
        assert!(cal[0]["daysUntil"].as_i64().unwrap() > 20000);
        let tv_recs = fetch_recommendations(&t, &dir, "series", 70523).unwrap();
        assert_eq!(tv_recs[0]["title"], "Andere Serie");
        let detail = db::series_detail(&conn, "dark").unwrap();
        // Staffel 1: Folge 2 fehlt lokal, Staffel 2 fehlt komplett
        let s1 = detail["seasons"][0]["episodes"].as_array().unwrap();
        assert_eq!(s1.len(), 2);
        assert_eq!(s1[1]["missing"], true);
        assert_eq!(s1[1]["episodeTitle"], "Luegen");
        let s2 = detail["seasons"][1]["episodes"].as_array().unwrap();
        assert_eq!(s2.len(), 1);
        assert_eq!(s2[0]["missing"], true);
        assert_eq!(detail["missingCount"], 2);
        let ep = &detail["seasons"][0]["episodes"][0];
        assert_eq!(ep["episodeTitle"], "Geheimnisse");
        assert_eq!(ep["epRuntime"], 51);
        assert!(ep["still"].as_str().unwrap().ends_with("t70523-s1e1.jpg"));
        assert!(Path::new(ep["still"].as_str().unwrap()).exists());

        // Zweiter Lauf: nichts mehr offen
        let status2 = Arc::new(Mutex::new(EnrichStatus::default()));
        run_enrich(&db_path, &dir, "test-key", status2.clone(), false);
        assert_eq!(status2.lock().unwrap().total, 0);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_age_certifications() {
        assert_eq!(parse_cert("FSK 12"), Some(12));
        assert_eq!(parse_cert("16"), Some(16));
        assert_eq!(parse_cert("0"), Some(0));
        assert_eq!(parse_cert("PG-13"), Some(12));
        assert_eq!(parse_cert("TV-MA"), Some(16));
        assert_eq!(parse_cert("G"), Some(0));
        assert_eq!(parse_cert("NR"), None);
        assert_eq!(parse_cert(""), None);
    }

    #[test]
    fn picks_best_hit_by_title_and_year() {
        let hits = vec![
            Hit { id: 1, title: "Matrix Reloaded".into(), year: Some(2003), overview: String::new() },
            Hit { id: 2, title: "Matrix".into(), year: Some(1999), overview: String::new() },
        ];
        assert_eq!(pick(&hits, "Matrix", Some(1999)).unwrap().id, 2);
        assert_eq!(pick(&hits, "Matrix", Some(2003)).unwrap().id, 1);
        assert!(pick(&[], "X", None).is_none());
    }
}
