// Ordner durchsuchen, Dateinamen auswerten (Titel, Jahr, Staffel/Folge, Sprache, Auflösung).

use regex::Regex;
use rusqlite::{params, Connection, TransactionBehavior};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::OnceLock;
use std::time::UNIX_EPOCH;
use walkdir::WalkDir;

pub const VIDEO_EXTS: &[&str] = &[
    "mp4", "m4v", "mkv", "mov", "webm", "avi", "wmv", "ts", "m2ts", "mpg", "mpeg", "flv", "ogv",
    "3gp", "divx", "vob",
];
const IMAGE_EXTS: &[&str] = &["jpg", "jpeg", "png", "webp"];
const SKIP_DIRS: &[&str] = &[
    "$recycle.bin",
    "system volume information",
    "@eadir",
    "#recycle",
    "lost+found",
    "node_modules",
    ".git",
];

pub fn is_skipped_dir(name: &str) -> bool {
    let l = name.to_lowercase();
    l.starts_with('.') || SKIP_DIRS.contains(&l.as_str())
}

fn re_sxe() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?i)\bS(\d{1,2})[\s._-]?E(\d{1,3})\b").unwrap())
}
fn re_nxn() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?i)\b(\d{1,2})x(\d{1,3})\b").unwrap())
}
fn re_staffel() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"(?i)\bstaffel[\s._-]?(\d{1,2})[\s._-]*(?:folge|episode|ep)[\s._-]?(\d{1,3})\b")
            .unwrap()
    })
}
fn re_folge() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?i)\b(?:folge|episode|ep)[\s._-]?(\d{1,3})\b").unwrap())
}
fn re_year() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\b(19\d{2}|20[0-2]\d)\b").unwrap())
}
fn re_res() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?i)\b(2160p|4k|uhd|1080p|1080i|720p|576p|480p|360p)\b").unwrap())
}
fn re_quality() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"(?i)\b(2160p|1080p|1080i|720p|576p|480p|360p|4k|uhd|bluray|blu-ray|bdrip|brrip|webrip|web-dl|webdl|hdtv|dvdrip|dvdscr|hdrip|hdcam|x264|x265|h264|h265|hevc|avc|aac|ac3|dts|ddp5|atmos|hdr|hdr10|remux|proper|repack|extended|unrated|german|deutsch|english|englisch|dual|omu|subbed|dubbed|remastered|limited|nf|amzn|dsnp)\b").unwrap()
    })
}
fn re_folder_season() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"(?i)^(?:staffel|season|s)[\s._-]?(\d{1,2})$").unwrap()
    })
}
fn re_folder_season_any() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?i)\b(?:staffel|season)[\s._-]?(\d{1,2})\b").unwrap())
}

fn clean(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut last_space = false;
    for ch in s.chars() {
        let c = if ch == '.' || ch == '_' { ' ' } else { ch };
        if c.is_whitespace() {
            if !last_space {
                out.push(' ');
            }
            last_space = true;
        } else {
            out.push(c);
            last_space = false;
        }
    }
    out.trim().to_string()
}

fn clean_title(s: &str) -> String {
    let c = clean(s);
    c.trim_matches(|ch: char| {
        matches!(ch, ' ' | '-' | '_' | '.' | '(' | '[' | '{' | '+' | ',' | ';')
    })
    .to_string()
}

fn tokens(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(|t| t.to_lowercase())
        .collect()
}

/// Erkennt Sprach-Hinweise in Wörtern (deutsch, english, dual ...).
fn lang_from_tokens(toks: &[String]) -> (bool, bool) {
    let mut de = false;
    let mut en = false;
    for t in toks {
        match t.as_str() {
            "german" | "deutsch" | "ger" | "deu" => de = true,
            "english" | "englisch" | "eng" => en = true,
            "dual" | "omu" => {
                de = true;
                en = true;
            }
            _ => {}
        }
    }
    (de, en)
}

fn detect_year(cleaned: &str) -> Option<(i64, usize)> {
    let max_year = 2027i64;
    let mut best: Option<(i64, usize)> = None;
    for c in re_year().captures_iter(cleaned) {
        if let Some(m) = c.get(0) {
            if let Ok(y) = m.as_str().parse::<i64>() {
                if (1900..=max_year).contains(&y) {
                    best = Some((y, m.start()));
                }
            }
        }
    }
    best
}

fn detect_folder_season(folders: &[String]) -> Option<i64> {
    for f in folders.iter().rev() {
        let t = f.trim();
        if let Some(c) = re_folder_season().captures(t) {
            if let Ok(n) = c[1].parse::<i64>() {
                return Some(n);
            }
        }
        if let Some(c) = re_folder_season_any().captures(t) {
            if let Ok(n) = c[1].parse::<i64>() {
                return Some(n);
            }
        }
    }
    None
}

fn show_from_folders(folders: &[String], fallback: &str) -> String {
    for f in folders.iter().rev() {
        let t = f.trim();
        if re_folder_season().is_match(t) || re_folder_season_any().is_match(t) {
            continue;
        }
        let c = clean_title(t);
        if c.chars().filter(|ch| ch.is_alphanumeric()).count() >= 2 {
            return c;
        }
    }
    let c = clean_title(fallback);
    if c.is_empty() {
        "Serie".to_string()
    } else {
        c
    }
}

#[derive(Debug, Clone)]
pub struct Parsed {
    pub kind: &'static str,
    pub title: String,
    pub year: Option<i64>,
    pub season: Option<i64>,
    pub episode: Option<i64>,
    pub lang: &'static str,
    pub resolution: Option<String>,
}

/// Wertet einen Dateinamen (plus relative Ordnernamen) aus.
pub fn parse_video(rel_dir: &str, filename: &str) -> Parsed {
    let stem = match filename.rfind('.') {
        Some(i) if i > 0 => &filename[..i],
        _ => filename,
    };
    let cleaned = clean(stem);
    let folder_parts: Vec<String> = rel_dir
        .split(|c| c == '/' || c == '\\')
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.to_string())
        .collect();

    // Folge/Staffel suchen
    let mut ep: Option<(i64, Option<i64>, usize)> = None;
    if let Some(c) = re_sxe().captures(&cleaned) {
        ep = Some((
            c[2].parse().unwrap_or(0),
            Some(c[1].parse().unwrap_or(1)),
            c.get(0).unwrap().start(),
        ));
    } else if let Some(c) = re_staffel().captures(&cleaned) {
        ep = Some((
            c[2].parse().unwrap_or(0),
            Some(c[1].parse().unwrap_or(1)),
            c.get(0).unwrap().start(),
        ));
    } else if let Some(c) = re_nxn().captures(&cleaned) {
        ep = Some((
            c[2].parse().unwrap_or(0),
            Some(c[1].parse().unwrap_or(1)),
            c.get(0).unwrap().start(),
        ));
    } else if let Some(c) = re_folge().captures(&cleaned) {
        ep = Some((
            c[1].parse().unwrap_or(0),
            None,
            c.get(0).unwrap().start(),
        ));
    }

    let year = detect_year(&cleaned);
    let quality_start = re_quality().find(&cleaned).map(|m| m.start());
    let resolution = re_res().captures(&cleaned).map(|c| {
        match c[1].to_lowercase().as_str() {
            "4k" | "uhd" => "2160p".to_string(),
            other => other.to_string(),
        }
    });

    // Sprache: Dateiname zuerst, sonst Ordner
    let (mut de, mut en) = lang_from_tokens(&tokens(&cleaned));
    if !de && !en {
        for f in &folder_parts {
            let (d, e) = lang_from_tokens(&tokens(f));
            de |= d;
            en |= e;
        }
    }
    let lang = if de && en {
        "both"
    } else if de {
        "de"
    } else if en {
        "en"
    } else {
        "unknown"
    };

    if let Some((episode, season_opt, marker)) = ep {
        let season = season_opt
            .or_else(|| detect_folder_season(&folder_parts))
            .unwrap_or(1);
        let mut title = clean_title(&cleaned[..marker]);
        if title.chars().filter(|c| c.is_alphanumeric()).count() < 2 {
            title = show_from_folders(&folder_parts, &cleaned);
        }
        Parsed {
            kind: "episode",
            title,
            year: year.map(|y| y.0),
            season: Some(season),
            episode: Some(episode),
            lang,
            resolution,
        }
    } else {
        let mut cut = cleaned.len();
        if let Some((_, pos)) = year {
            cut = cut.min(pos);
        }
        if let Some(q) = quality_start {
            cut = cut.min(q);
        }
        let mut title = clean_title(&cleaned[..cut]);
        if title.is_empty() {
            title = clean_title(&cleaned);
        }
        if title.is_empty() {
            title = "Unbenannt".to_string();
        }
        Parsed {
            kind: "movie",
            title,
            year: year.map(|y| y.0),
            season: None,
            episode: None,
            lang,
            resolution,
        }
    }
}

pub fn series_key_of(title: &str) -> String {
    let mut out = String::new();
    for ch in title.to_lowercase().chars() {
        match ch {
            'ä' => out.push_str("ae"),
            'ö' => out.push_str("oe"),
            'ü' => out.push_str("ue"),
            'ß' => out.push_str("ss"),
            c if c.is_alphanumeric() => out.push(c),
            _ => {}
        }
    }
    if out.is_empty() {
        "serie".to_string()
    } else {
        out
    }
}

// ---------- Ordner einlesen ----------

#[derive(Debug, Clone)]
pub struct FileEntry {
    pub path: String,
    pub dir: String,
    pub filename: String,
    pub size: i64,
    pub mtime: i64,
}

pub struct Collected {
    pub files: Vec<FileEntry>,
    pub images: HashMap<String, Vec<String>>,
}

/// Prüft, ob ein Ordner (relativer Pfad und Name) von den Ausschlüssen betroffen ist.
fn is_excluded(name: &str, rel_path: &str, excludes: &[String]) -> bool {
    if excludes.is_empty() {
        return false;
    }
    let name_l = name.to_lowercase();
    let rel_l = rel_path.replace('\\', "/").trim_matches('/').to_lowercase();
    for ex in excludes {
        let exn = ex.replace('\\', "/").trim_matches('/').to_lowercase();
        if exn.is_empty() {
            continue;
        }
        if exn.contains('/') {
            if rel_l == exn || rel_l.starts_with(&format!("{exn}/")) {
                return true;
            }
        } else if name_l == exn || rel_l.split('/').any(|c| c == exn) {
            return true;
        }
    }
    false
}

pub fn collect_files(root: &str, recursive: bool, excludes: &[String]) -> Result<Collected, String> {
    let root_path = Path::new(root);
    if !root_path.exists() {
        return Err(format!("Ordner nicht erreichbar: {root}"));
    }
    if !root_path.is_dir() {
        return Err(format!("Das ist kein Ordner: {root}"));
    }
    let mut files = Vec::new();
    let mut images: HashMap<String, Vec<String>> = HashMap::new();
    let walker = WalkDir::new(root_path)
        .follow_links(false)
        .max_depth(if recursive { usize::MAX } else { 1 })
        .into_iter()
        .filter_entry(|e| {
            if e.depth() == 0 {
                return true;
            }
            if e.file_type().is_dir() {
                let name = e.file_name().to_string_lossy();
                if is_skipped_dir(&name) {
                    return false;
                }
                let rel = e
                    .path()
                    .strip_prefix(root_path)
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_default();
                return !is_excluded(&name, &rel, excludes);
            }
            true
        });
    for entry in walker {
        let entry = match entry {
            Ok(e) => e,
            Err(_) => continue,
        };
        if !entry.file_type().is_file() {
            continue;
        }
        let filename = entry.file_name().to_string_lossy().to_string();
        let Some(dot) = filename.rfind('.') else {
            continue;
        };
        let ext = filename[dot + 1..].to_lowercase();
        let dir = entry
            .path()
            .parent()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default();
        if VIDEO_EXTS.contains(&ext.as_str()) {
            let meta = entry.metadata().ok();
            let size = meta.as_ref().map(|m| m.len() as i64).unwrap_or(0);
            let mtime = meta
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            files.push(FileEntry {
                path: entry.path().to_string_lossy().to_string(),
                dir,
                filename,
                size,
                mtime,
            });
        } else if IMAGE_EXTS.contains(&ext.as_str()) {
            images.entry(dir.to_lowercase()).or_default().push(filename);
        }
    }
    files.sort_by(|a, b| a.path.to_lowercase().cmp(&b.path.to_lowercase()));
    Ok(Collected { files, images })
}

fn join_dir(dir: &str, name: &str) -> String {
    let sep = if dir.contains('/') && !dir.contains('\\') {
        "/"
    } else {
        "\\"
    };
    if dir.ends_with('/') || dir.ends_with('\\') {
        format!("{dir}{name}")
    } else {
        format!("{dir}{sep}{name}")
    }
}

fn pick_cover(images: &HashMap<String, Vec<String>>, dir: &str, filename: &str) -> Option<String> {
    let imgs = images.get(&dir.to_lowercase())?;
    let stem = filename
        .rfind('.')
        .map(|i| &filename[..i])
        .unwrap_or(filename)
        .to_lowercase();
    let matches = |name: &str, base: &str| {
        let l = name.to_lowercase();
        IMAGE_EXTS.iter().any(|e| l == format!("{base}.{e}"))
    };
    if let Some(n) = imgs.iter().find(|n| matches(n, &stem)) {
        return Some(join_dir(dir, n));
    }
    for cand in ["poster", "folder", "cover"] {
        if let Some(n) = imgs.iter().find(|n| matches(n, cand)) {
            return Some(join_dir(dir, n));
        }
    }
    None
}

// ---------- Passende Untertiteldateien ----------

const SUB_EXTS: &[&str] = &["srt", "vtt", "ass", "ssa", "sub"];

#[derive(Debug, Clone)]
pub struct SubtitleCandidate {
    pub path: String,
    pub name: String,
    pub label: String,
}

fn norm_stem(s: &str) -> String {
    tokens(s).join(" ")
}

fn subtitle_lang_label(rest: &str) -> Option<&'static str> {
    let toks = tokens(rest);
    let has = |list: &[&str]| toks.iter().any(|t| list.contains(&t.as_str()));
    if has(&["forced", "erzwungen"]) {
        return Some("Erzwungen");
    }
    if has(&["sdh", "hi", "hoergeschaedigt"]) {
        return Some("Hörgeschädigt");
    }
    if has(&["german", "deutsch", "ger", "deu", "de"]) {
        return Some("Deutsch");
    }
    if has(&["english", "englisch", "eng", "en"]) {
        return Some("Englisch");
    }
    if has(&["french", "francais", "fre", "fra", "fr"]) {
        return Some("Französisch");
    }
    if has(&["spanish", "espanol", "spa", "es"]) {
        return Some("Spanisch");
    }
    if has(&["turkish", "tur", "tr"]) {
        return Some("Türkisch");
    }
    None
}

/// Sucht Untertiteldateien im selben Ordner, die zur Videodatei passen.
/// Treffer: gleicher Name oder Name mit Zusatz (z. B. „Film.de.srt“) bzw. kürzerer Name.
pub fn find_subtitles(video_path: &str) -> Vec<SubtitleCandidate> {
    let vp = Path::new(video_path);
    let Some(dir) = vp.parent() else { return Vec::new() };
    let Some(vname) = vp.file_name().and_then(|n| n.to_str()) else { return Vec::new() };
    let vstem_raw = vname.rfind('.').map(|i| &vname[..i]).unwrap_or(vname);
    let vstem = norm_stem(vstem_raw);
    if vstem.is_empty() {
        return Vec::new();
    }
    let ep_code = re_sxe()
        .find(vstem_raw)
        .map(|m| m.as_str().to_lowercase().replace([' ', '.', '_', '-'], ""));
    let vtoks = tokens(vstem_raw);
    let vt_first = vtoks.first().cloned().unwrap_or_default();
    let mut out: Vec<(u8, SubtitleCandidate)> = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    for entry in rd.flatten() {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        let Some(dot) = name.rfind('.') else { continue };
        let ext = name[dot + 1..].to_lowercase();
        if !SUB_EXTS.contains(&ext.as_str()) {
            continue;
        }
        let cstem_raw = &name[..dot];
        let cstem = norm_stem(cstem_raw);
        if cstem.is_empty() {
            continue;
        }
        let mut score: Option<u8> = None;
        let mut rest = String::new();
        if cstem == vstem {
            score = Some(0);
        } else if let Some(r) = cstem.strip_prefix(&format!("{vstem} ")) {
            score = Some(1);
            rest = r.to_string();
        } else if let Some(r) = vstem.strip_prefix(&format!("{cstem} ")) {
            score = Some(2);
            rest = format!("{r} {cstem_raw}");
        } else if let Some(code) = &ep_code {
            // Gleiche Folge, gleicher Serienname (z. B. andere Schreibweise)
            let ccode = re_sxe()
                .find(cstem_raw)
                .map(|m| m.as_str().to_lowercase().replace([' ', '.', '_', '-'], ""));
            let ctoks = tokens(cstem_raw);
            if ccode.as_deref() == Some(code.as_str())
                && !vt_first.is_empty()
                && ctoks.first().cloned().unwrap_or_default() == vt_first
            {
                score = Some(3);
                let rest_toks: Vec<String> = ctoks
                    .into_iter()
                    .filter(|t| !code.contains(t.as_str()) && *t != vt_first)
                    .collect();
                rest = rest_toks.join(" ");
            }
        }
        let Some(sc) = score else { continue };
        let label = subtitle_lang_label(&rest)
            .map(|l| l.to_string())
            .unwrap_or_else(|| "Untertitel".to_string());
        out.push((
            sc,
            SubtitleCandidate {
                path: p.to_string_lossy().to_string(),
                label: format!("{label} ({name})"),
                name,
            },
        ));
    }
    out.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.name.to_lowercase().cmp(&b.1.name.to_lowercase()))
    });
    out.into_iter().map(|(_, c)| c).collect()
}

// ---------- Scannen ----------

#[derive(Debug, Clone, Default)]
pub struct ScanOutcome {
    pub files: u64,
    pub added: u64,
    pub removed: u64,
    pub updated: u64,
}

pub fn scan_source(
    conn: &mut Connection,
    source_id: &str,
    root: &str,
    recursive: bool,
    excludes: &[String],
) -> Result<ScanOutcome, String> {
    let collected = collect_files(root, recursive, excludes)?;
    let ts = crate::db::now();
    let seen: HashSet<&str> = collected.files.iter().map(|f| f.path.as_str()).collect();

    // IMMEDIATE: Bei parallelen Scans mehrerer Speicherorte wartet der zweite
    // Scan über busy_timeout, statt beim Wechsel von Lesen zu Schreiben sofort
    // mit „database is locked“ abzubrechen (WAL-Upgrade-Sperre).
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| e.to_string())?;
    let mut existing: HashMap<String, (i64, i64, i64, bool)> = HashMap::new();
    {
        let mut stmt = tx
            .prepare("SELECT path, id, size, mtime, missing FROM items WHERE source_id = ?1")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![source_id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    (
                        r.get::<_, i64>(1)?,
                        r.get::<_, i64>(2)?,
                        r.get::<_, i64>(3)?,
                        r.get::<_, i64>(4)? != 0,
                    ),
                ))
            })
            .map_err(|e| e.to_string())?;
        for row in rows.flatten() {
            existing.insert(row.0, row.1);
        }
    }
    let removed = existing
        .iter()
        .filter(|(p, e)| !e.3 && !seen.contains(p.as_str()))
        .count() as u64;

    // Einträge aus neu ausgeschlossenen Ordnern entfernen (nicht als „fehlend“ anzeigen)
    if !excludes.is_empty() {
        let mut excluded_ids: Vec<i64> = Vec::new();
        for (p, (id, _, _, missing)) in &existing {
            if *missing {
                continue;
            }
            let rel = Path::new(p)
                .strip_prefix(Path::new(root))
                .map(|x| x.to_string_lossy().replace('\\', "/"))
                .unwrap_or_default();
            let dir_rel = match rel.rfind('/') {
                Some(i) => &rel[..i],
                None => "",
            };
            if !dir_rel.is_empty() && is_excluded("", dir_rel, excludes) {
                excluded_ids.push(*id);
            }
        }
        for id in &excluded_ids {
            tx.execute("DELETE FROM items WHERE id = ?1", params![id])
                .map_err(|e| e.to_string())?;
        }
    }

    tx.execute(
        "UPDATE items SET missing = 1 WHERE source_id = ?1",
        params![source_id],
    )
    .map_err(|e| e.to_string())?;

    let mut added = 0u64;
    let mut updated = 0u64;
    let root_path = Path::new(root);
    for f in &collected.files {
        if let Some((id, size, mtime, _)) = existing.get(&f.path) {
            if *size == f.size && *mtime == f.mtime {
                tx.execute(
                    "UPDATE items SET missing = 0 WHERE id = ?1",
                    params![id],
                )
                .map_err(|e| e.to_string())?;
                continue;
            }
        }
        let rel_dir = Path::new(&f.path)
            .strip_prefix(root_path)
            .ok()
            .and_then(|p| p.parent())
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| f.dir.clone());
        let parsed = parse_video(&rel_dir, &f.filename);
        let cover = if parsed.kind == "movie" {
            pick_cover(&collected.images, &f.dir, &f.filename)
        } else {
            None
        };
        let series_key = if parsed.kind == "episode" {
            Some(series_key_of(&parsed.title))
        } else {
            None
        };

        if let Some((id, _, _, _)) = existing.get(&f.path) {
            tx.execute(
                "UPDATE items SET size=?1, mtime=?2, title=?3, year=?4, season=?5, episode=?6, series_key=?7, lang=?8, resolution=?9, cover=?10, missing=0 WHERE id=?11",
                params![
                    f.size, f.mtime, parsed.title, parsed.year, parsed.season, parsed.episode,
                    series_key, parsed.lang, parsed.resolution, cover, id
                ],
            )
            .map_err(|e| e.to_string())?;
            updated += 1;
        } else {
            tx.execute(
                "INSERT INTO items(source_id, kind, path, dir, filename, size, mtime, title, year, season, episode, series_key, lang, resolution, cover, missing, added_at)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,0,?16)",
                params![
                    source_id, parsed.kind, f.path, f.dir, f.filename, f.size, f.mtime,
                    parsed.title, parsed.year, parsed.season, parsed.episode, series_key,
                    parsed.lang, parsed.resolution, cover, ts
                ],
            )
            .map_err(|e| e.to_string())?;
            added += 1;
        }

        if let (Some(key), "episode") = (&series_key, parsed.kind) {
            tx.execute(
                "INSERT INTO series(key, parsed_title, parsed_year) VALUES(?1, ?2, ?3) ON CONFLICT(key) DO NOTHING",
                params![key, parsed.title, parsed.year],
            )
            .map_err(|e| e.to_string())?;
        }
    }
    tx.commit().map_err(|e| e.to_string())?;
    if !excludes.is_empty() {
        let _ = crate::db::cleanup_orphans(conn);
    }

    Ok(ScanOutcome {
        files: collected.files.len() as u64,
        added,
        removed,
        updated,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_movie_with_german_and_resolution() {
        let p = parse_video("", "Inception.2010.German.DL.1080p.BluRay.x264-GRP.mkv");
        assert_eq!(p.kind, "movie");
        assert_eq!(p.title, "Inception");
        assert_eq!(p.year, Some(2010));
        assert_eq!(p.lang, "de");
        assert_eq!(p.resolution.as_deref(), Some("1080p"));
        assert_eq!(p.season, None);
    }

    #[test]
    fn parses_english_movie_and_year_in_title() {
        let p = parse_video("", "Blade.Runner.2049.2017.English.720p.WEB-DL.mkv");
        assert_eq!(p.kind, "movie");
        assert_eq!(p.title, "Blade Runner 2049");
        assert_eq!(p.year, Some(2017));
        assert_eq!(p.lang, "en");

        let p2 = parse_video("", "1917.2019.German.mkv");
        assert_eq!(p2.title, "1917");
        assert_eq!(p2.year, Some(2019));
    }

    #[test]
    fn parses_episode_with_folder() {
        let p = parse_video("Dark/Staffel 1", "Dark.S01E02.German.DL.1080p.mkv");
        assert_eq!(p.kind, "episode");
        assert_eq!(p.title, "Dark");
        assert_eq!(p.season, Some(1));
        assert_eq!(p.episode, Some(2));
        assert_eq!(p.lang, "de");

        let p2 = parse_video("Show/Staffel 2", "05.english.720p.mkv");
        assert_eq!(p2.kind, "movie"); // keine Folgenkennung

        let p3 = parse_video("Show/Staffel 2", "2x05.English.mkv");
        assert_eq!(p3.kind, "episode");
        assert_eq!(p3.season, Some(2));
        assert_eq!(p3.episode, Some(5));
        assert_eq!(p3.title, "Show");
        assert_eq!(p3.lang, "en");
    }

    #[test]
    fn parses_simple_name_and_dual_language() {
        let p = parse_video("", "Big Buck Bunny.mp4");
        assert_eq!(p.title, "Big Buck Bunny");
        assert_eq!(p.year, None);
        assert_eq!(p.lang, "unknown");

        let p2 = parse_video("English", "Some.Movie.2020.German.Dual.1080p.mkv");
        assert_eq!(p2.lang, "both");
        assert_eq!(p2.title, "Some Movie");
    }

    #[test]
    fn scans_adds_updates_and_marks_removed() {
        let dir = std::env::temp_dir().join(format!("filme-scan-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let film_dir = dir.join("Filme");
        let show_dir = dir.join("Serien").join("Dark").join("Staffel 1");
        std::fs::create_dir_all(&film_dir).unwrap();
        std::fs::create_dir_all(&show_dir).unwrap();
        std::fs::write(
            film_dir.join("Inception.2010.German.DL.1080p.mkv"),
            b"film",
        )
        .unwrap();
        std::fs::write(film_dir.join("poster.jpg"), b"img").unwrap();
        std::fs::write(show_dir.join("Dark.S01E01.German.1080p.mkv"), b"e1").unwrap();
        std::fs::write(show_dir.join("Dark.S01E02.German.1080p.mkv"), b"e2").unwrap();
        std::fs::write(show_dir.join("notes.txt"), b"kein video").unwrap();

        let mut conn = crate::db::open_memory();
        conn.execute(
            "INSERT INTO sources(id, kind, path, label, enabled, created_at) VALUES('s1', 'folder', ?1, 'Test', 1, 1)",
            params![dir.to_string_lossy()],
        )
        .unwrap();
        let root = dir.to_string_lossy().to_string();

        let r1 = scan_source(&mut conn, "s1", &root, true, &[]).unwrap();
        assert_eq!(r1.files, 3);
        assert_eq!(r1.added, 3);

        let lib = crate::db::library(&conn).unwrap();
        assert_eq!(lib["movies"].as_array().unwrap().len(), 1);
        assert_eq!(lib["movies"][0]["title"], "Inception");
        assert!(lib["movies"][0]["poster"]
            .as_str()
            .unwrap()
            .ends_with("poster.jpg"));
        assert_eq!(lib["series"].as_array().unwrap().len(), 1);
        assert_eq!(lib["series"][0]["title"], "Dark");
        assert_eq!(lib["series"][0]["episodes"], 2);

        // Zweiter Lauf: nichts neu
        let r2 = scan_source(&mut conn, "s1", &root, true, &[]).unwrap();
        assert_eq!(r2.added, 0);
        assert_eq!(r2.updated, 0);
        assert_eq!(r2.removed, 0);

        // Datei ändern → aktualisiert
        std::thread::sleep(std::time::Duration::from_millis(1100));
        std::fs::write(
            film_dir.join("Inception.2010.German.DL.1080p.mkv"),
            b"film geaendert",
        )
        .unwrap();
        let r3 = scan_source(&mut conn, "s1", &root, true, &[]).unwrap();
        assert_eq!(r3.updated, 1);

        // Folge löschen → verschwindet aus der Bibliothek
        std::fs::remove_file(show_dir.join("Dark.S01E02.German.1080p.mkv")).unwrap();
        let r4 = scan_source(&mut conn, "s1", &root, true, &[]).unwrap();
        assert_eq!(r4.removed, 1);
        let lib = crate::db::library(&conn).unwrap();
        assert_eq!(lib["series"][0]["episodes"], 1);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn scans_only_top_folder_when_not_recursive() {
        let dir = std::env::temp_dir().join(format!("filme-scan-flat-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let sub = dir.join("Unterordner");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(dir.join("Oben.2020.German.mkv"), b"a").unwrap();
        std::fs::write(sub.join("Unten.2021.German.mkv"), b"b").unwrap();

        let mut conn = crate::db::open_memory();
        conn.execute(
            "INSERT INTO sources(id, kind, path, label, enabled, recursive, created_at) VALUES('s1', 'folder', ?1, 'Test', 1, 0, 1)",
            params![dir.to_string_lossy()],
        )
        .unwrap();
        let root = dir.to_string_lossy().to_string();
        let r = scan_source(&mut conn, "s1", &root, false, &[]).unwrap();
        assert_eq!(r.files, 1);
        assert_eq!(r.added, 1);
        let lib = crate::db::library(&conn).unwrap();
        assert_eq!(lib["movies"].as_array().unwrap().len(), 1);
        assert_eq!(lib["movies"][0]["title"], "Oben");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn excludes_folders_by_name_and_relative_path() {
        let dir = std::env::temp_dir().join(format!("filme-scan-excl-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let trailer = dir.join("Filme").join("Trailer");
        let privat = dir.join("Privat").join("Geheim");
        let extra = dir.join("Extra");
        std::fs::create_dir_all(&trailer).unwrap();
        std::fs::create_dir_all(&privat).unwrap();
        std::fs::create_dir_all(&extra).unwrap();
        std::fs::write(dir.join("Filme").join("Oben.2020.mkv"), b"a").unwrap();
        std::fs::write(trailer.join("Trailer.2021.mkv"), b"b").unwrap();
        std::fs::write(privat.join("Geheim.2022.mkv"), b"c").unwrap();
        std::fs::write(extra.join("Extra.2023.mkv"), b"d").unwrap();

        let mut conn = crate::db::open_memory();
        conn.execute(
            "INSERT INTO sources(id, kind, path, label, enabled, recursive, created_at) VALUES('s1', 'folder', ?1, 'Test', 1, 1, 1)",
            params![dir.to_string_lossy()],
        )
        .unwrap();
        let root = dir.to_string_lossy().to_string();
        let excludes = crate::db::clean_excludes(Some(vec!["trailer".into(), "Privat\\Geheim".into()]));
        let r = scan_source(&mut conn, "s1", &root, true, &excludes).unwrap();
        assert_eq!(r.files, 2);
        let lib = crate::db::library(&conn).unwrap();
        let titles: Vec<String> = lib["movies"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["title"].as_str().unwrap().to_string())
            .collect();
        assert!(titles.contains(&"Oben".to_string()));
        assert!(titles.contains(&"Extra".to_string()));
        assert!(!titles.contains(&"Trailer".to_string()));
        assert!(!titles.contains(&"Geheim".to_string()));
        // Ausgeschlossene Dateien erscheinen nicht als „fehlend“
        assert_eq!(lib["missing"].as_array().unwrap().len(), 0);
        assert_eq!(lib["movies"].as_array().unwrap().len(), 2);

        // Ausschluss entfernen: Dateien werden wieder gefunden
        let r2 = scan_source(&mut conn, "s1", &root, true, &[]).unwrap();
        assert_eq!(r2.added, 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn finds_matching_subtitle_files() {
        let dir = std::env::temp_dir().join(format!("filme-subs-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let put = |name: &str| std::fs::write(dir.join(name), b"x").unwrap();
        put("Film.2020.German.1080p.mkv");
        put("Film.2020.German.1080p.srt");
        put("Film.2020.German.1080p.de.srt");
        put("Film.2020.German.1080p.en.forced.vtt");
        put("Anderer.Film.srt");
        put("Film.2020.German.1080p.nfo");
        put("Dark.S01E01.German.1080p.mkv");
        put("Dark.S01E01.German.1080p.srt");
        put("Dark.S01E01.srt");
        put("Dark.S01E01.en.srt");
        put("Dark.S01E02.srt");

        let movie = dir.join("Film.2020.German.1080p.mkv");
        let subs = find_subtitles(&movie.to_string_lossy());
        let names: Vec<String> = subs.iter().map(|c| c.name.clone()).collect();
        assert_eq!(names.len(), 3, "{names:?}");
        assert!(names.contains(&"Film.2020.German.1080p.srt".to_string()));
        assert!(names.contains(&"Film.2020.German.1080p.de.srt".to_string()));
        assert!(names.contains(&"Film.2020.German.1080p.en.forced.vtt".to_string()));
        assert!(!names.iter().any(|n| n.contains("Anderer") || n.ends_with(".nfo")));
        assert_eq!(subs[0].name, "Film.2020.German.1080p.srt");
        assert_eq!(subs[0].label, "Untertitel (Film.2020.German.1080p.srt)");
        assert!(subs.iter().any(|c| c.label.starts_with("Deutsch")));
        assert!(subs.iter().any(|c| c.label.starts_with("Erzwungen")));

        let ep = dir.join("Dark.S01E01.German.1080p.mkv");
        let ep_subs: Vec<String> = find_subtitles(&ep.to_string_lossy()).into_iter().map(|c| c.name).collect();
        assert!(ep_subs.contains(&"Dark.S01E01.German.1080p.srt".to_string()));
        assert!(ep_subs.contains(&"Dark.S01E01.srt".to_string()));
        assert!(!ep_subs.contains(&"Dark.S01E02.srt".to_string()));
        assert!(!ep_subs.contains(&"Film.2020.German.1080p.srt".to_string()));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn scans_multiple_sources_in_parallel() {
        let base = std::env::temp_dir().join(format!("filme-parallel-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let dir_a = base.join("A");
        let dir_b = base.join("B");
        std::fs::create_dir_all(&dir_a).unwrap();
        std::fs::create_dir_all(&dir_b).unwrap();
        std::fs::write(dir_a.join("FilmA.2020.German.mkv"), b"a").unwrap();
        std::fs::write(dir_a.join("ShowA.S01E01.German.mkv"), b"a1").unwrap();
        std::fs::write(dir_b.join("FilmB.2021.German.mkv"), b"b").unwrap();
        let db_path = base.join("library.db");
        {
            let conn = crate::db::open(&db_path).unwrap();
            for (id, dir) in [("s1", &dir_a), ("s2", &dir_b)] {
                conn.execute(
                    "INSERT INTO sources(id, kind, path, label, enabled, recursive, created_at) VALUES(?1,'folder',?2,?1,1,1,1)",
                    params![id, dir.to_string_lossy()],
                )
                .unwrap();
            }
        }
        let mut handles = Vec::new();
        for (id, dir) in [("s1", dir_a.clone()), ("s2", dir_b.clone())] {
            let db_path = db_path.clone();
            handles.push(std::thread::spawn(move || {
                let mut conn = crate::db::open(&db_path).unwrap();
                let root = dir.to_string_lossy().to_string();
                let o = scan_source(&mut conn, id, &root, true, &[]).unwrap();
                crate::db::set_source_scan_result(&conn, id, None).unwrap();
                o
            }));
        }
        let mut total_files = 0;
        let mut total_added = 0;
        for h in handles {
            let o = h.join().unwrap();
            total_files += o.files;
            total_added += o.added;
        }
        assert_eq!(total_files, 3);
        assert_eq!(total_added, 3);
        let conn = crate::db::open(&db_path).unwrap();
        let lib = crate::db::library(&conn).unwrap();
        assert_eq!(lib["movies"].as_array().unwrap().len(), 2);
        assert_eq!(lib["series"].as_array().unwrap().len(), 1);
        let scanned: i64 = conn
            .query_row("SELECT COUNT(*) FROM sources WHERE last_scan_at IS NOT NULL AND last_error IS NULL", [], |r| r.get(0))
            .unwrap();
        assert_eq!(scanned, 2);
        let _ = std::fs::remove_dir_all(&base);
    }
}
