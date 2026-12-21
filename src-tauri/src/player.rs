// Eingebauter Player: mpv läuft als eigener Prozess, wird in ein Kindfenster
// der App eingebettet und über eine lokale Steuerleitung (IPC) bedient.

use serde_json::{json, Value};
use std::ffi::c_void;
use std::fs::{File, OpenOptions};
#[cfg(not(windows))]
use std::io::{BufRead, BufReader};
use std::io::Write;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

#[derive(Clone, Debug)]
pub struct Session {
    pub item_id: i64,
    pub title: String,
    pub subtitle: String,
    pub next_id: Option<i64>,
    pub prev_id: Option<i64>,
    pub series_key: Option<String>,
    pub kind: String,
    /// Schlüssel zum Merken von Tonspur/Untertitel (Film oder Serie).
    pub track_ref: String,
    pub pref_aid: Option<String>,
    pub pref_sid: Option<String>,
    /// Passende Untertiteldateien im Ordner (Vorschläge für die Steuerleiste).
    pub subtitle_suggestions: Vec<Value>,
}

#[derive(Clone, Debug, Default)]
pub struct MpvShared {
    pub time_pos: Option<f64>,
    pub duration: Option<f64>,
    pub paused: bool,
    pub volume: Option<f64>,
    pub speed: Option<f64>,
    pub mute: bool,
    pub sid: String,
    pub aid: String,
    pub tracks: Vec<Value>,
    pub eof: bool,
    pub idle: bool,
    pub path: Option<String>,
    pub media_title: Option<String>,
    pub pending_start: Option<f64>,
    pub pending_aid: Option<String>,
    pub pending_sid: Option<String>,
    pub load_error: Option<String>,
    pub file_loaded: bool,
    pub status: String,
}

fn default_status() -> String {
    "starting".to_string()
}

pub struct Player {
    app: AppHandle,
    data_dir: PathBuf,
    main_hwnd: isize,
    stage_hwnd: isize,
    rect: (i32, i32, i32, i32),
    process: Option<Child>,
    tx: Option<Sender<String>>,
    shared: Arc<Mutex<MpvShared>>,
    session: Option<Session>,
    last_save_pos: f64,
    last_save_at: i64,
    last_paused: bool,
    counter: u64,
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn on_main<T: Send + 'static>(
    app: &AppHandle,
    f: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    let (tx, rx) = mpsc::channel();
    app.run_on_main_thread(move || {
        let _ = tx.send(f());
    })
    .map_err(|e| format!("Hauptfenster nicht erreichbar: {e}"))?;
    rx.recv_timeout(Duration::from_secs(6))
        .map_err(|_| "Zeitüberschreitung beim Fenster".to_string())
}

#[cfg(windows)]
fn create_child_window(parent: isize, x: i32, y: i32, w: i32, h: i32) -> Result<isize, String> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, WS_CHILD, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_VISIBLE,
    };
    const SS_BLACKRECT: u32 = 0x0000_0004;
    let class = wide("STATIC");
    let title = wide("");
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS | WS_VISIBLE | SS_BLACKRECT,
            x,
            y,
            w.max(1),
            h.max(1),
            parent as *mut c_void,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null(),
        )
    };
    if hwnd.is_null() {
        Err("Player-Fenster konnte nicht erstellt werden.".into())
    } else {
        Ok(hwnd as isize)
    }
}

#[cfg(windows)]
fn place_child(hwnd: isize, x: i32, y: i32, w: i32, h: i32) -> Result<(), String> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, HWND_TOP, SWP_NOACTIVATE, SWP_SHOWWINDOW,
    };
    let ok = unsafe {
        SetWindowPos(
            hwnd as *mut c_void,
            HWND_TOP,
            x,
            y,
            w.max(1),
            h.max(1),
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        )
    };
    if ok == 0 {
        Err("Player-Fenster konnte nicht platziert werden.".into())
    } else {
        Ok(())
    }
}

#[cfg(windows)]
fn destroy_child(hwnd: isize) {
    use windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow;
    unsafe {
        DestroyWindow(hwnd as *mut c_void);
    }
}

#[cfg(not(windows))]
fn create_child_window(_parent: isize, _x: i32, _y: i32, _w: i32, _h: i32) -> Result<isize, String> {
    Err("Nur unter Windows verfügbar.".into())
}
#[cfg(not(windows))]
fn place_child(_hwnd: isize, _x: i32, _y: i32, _w: i32, _h: i32) -> Result<(), String> {
    Ok(())
}
#[cfg(not(windows))]
fn destroy_child(_hwnd: isize) {}

fn simplify_track_value(data: &Value) -> String {
    match data {
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.clone(),
        _ => "no".to_string(),
    }
}

fn simplify_tracks(arr: &[Value]) -> Vec<Value> {
    arr.iter()
        .filter(|t| matches!(t["type"].as_str(), Some("audio") | Some("sub")))
        .map(|t| {
            json!({
                "id": t["id"].as_i64().unwrap_or(0),
                "kind": t["type"].as_str().unwrap_or(""),
                "title": t["title"].as_str().unwrap_or(""),
                "lang": t["lang"].as_str().unwrap_or(""),
                "selected": t["selected"].as_bool().unwrap_or(false),
                "external": t["external"].as_bool().unwrap_or(false),
                "file": t["external-filename"].as_str().unwrap_or(""),
            })
        })
        .collect()
}

fn spawn_writer(mut file: File, rx: mpsc::Receiver<String>) {
    std::thread::spawn(move || {
        for line in rx {
            if file.write_all(line.as_bytes()).is_err() {
                break;
            }
            if file.write_all(b"\n").is_err() {
                break;
            }
            let _ = file.flush();
        }
    });
}

// Windows: Der Reader darf nie blockierend in ReadFile warten. Ein hängender
// synchroner Lesevorgang blockiert sonst Schreibvorgänge auf demselben
// Pipe-Objekt (Befehle kämen z. B. im Pausenzustand nicht mehr bei mpv an).
// Deshalb: erst PeekNamedPipe, gelesen wird nur, wenn wirklich Daten da sind.
#[cfg(windows)]
fn spawn_reader(reader: File, shared: Arc<Mutex<MpvShared>>, tx: Sender<String>) {
    use std::io::Read as _;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::System::Pipes::PeekNamedPipe;
    std::thread::spawn(move || {
        let handle = reader.as_raw_handle();
        let mut pending: Vec<u8> = Vec::new();
        let mut buf = [0u8; 4096];
        loop {
            let mut avail: u32 = 0;
            let ok = unsafe {
                PeekNamedPipe(
                    handle,
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    &mut avail,
                    std::ptr::null_mut(),
                )
            };
            if ok == 0 {
                break;
            }
            if avail == 0 {
                std::thread::sleep(Duration::from_millis(8));
                continue;
            }
            let want = (avail as usize).min(buf.len());
            match (&reader).read(&mut buf[..want]) {
                Ok(0) => break,
                Ok(n) => {
                    pending.extend_from_slice(&buf[..n]);
                    while let Some(pos) = pending.iter().position(|&b| b == b'\n') {
                        let line: Vec<u8> = pending.drain(..=pos).collect();
                        let text = String::from_utf8_lossy(&line[..line.len() - 1]).trim().to_string();
                        if !text.is_empty() {
                            handle_line(&text, &shared, &tx);
                        }
                    }
                }
                Err(_) => break,
            }
        }
    });
}

#[cfg(not(windows))]
fn spawn_reader(reader: File, shared: Arc<Mutex<MpvShared>>, tx: Sender<String>) {
    std::thread::spawn(move || {
        let br = BufReader::new(reader);
        for line in br.lines() {
            let Ok(line) = line else { break };
            handle_line(&line, &shared, &tx);
        }
    });
}

fn handle_line(line: &str, shared: &Arc<Mutex<MpvShared>>, tx: &Sender<String>) {
    {
        {
            let Ok(v) = serde_json::from_str::<Value>(line) else {
                return;
            };
            let event = v["event"].as_str().unwrap_or("");
            if event.is_empty() {
                return;
            }
            match event {
                "property-change" => {
                    let name = v["name"].as_str().unwrap_or("");
                    let data = &v["data"];
                    if let Ok(mut sh) = shared.lock() {
                        match name {
                            "time-pos" => {
                                if let Some(t) = data.as_f64() {
                                    sh.time_pos = Some(t);
                                }
                            }
                            "duration" => {
                                if let Some(t) = data.as_f64() {
                                    sh.duration = Some(t);
                                }
                            }
                            "pause" => sh.paused = data.as_bool().unwrap_or(false),
                            "volume" => sh.volume = data.as_f64(),
                            "speed" => sh.speed = data.as_f64(),
                            "mute" => sh.mute = data.as_bool().unwrap_or(false),
                            "sid" => sh.sid = simplify_track_value(data),
                            "aid" => sh.aid = simplify_track_value(data),
                            "track-list" => {
                                sh.tracks = simplify_tracks(data.as_array().map(|a| a.as_slice()).unwrap_or(&[]));
                            }
                            "eof-reached" => sh.eof = data.as_bool().unwrap_or(false),
                            "idle-active" => sh.idle = data.as_bool().unwrap_or(false),
                            "path" => sh.path = data.as_str().map(String::from),
                            "media-title" => sh.media_title = data.as_str().map(String::from),
                            _ => {}
                        }
                    }
                }
                "file-loaded" => {
                    let mut seek = None;
                    let mut aid = None;
                    let mut sid = None;
                    if let Ok(mut sh) = shared.lock() {
                        sh.file_loaded = true;
                        sh.load_error = None;
                        sh.status = "playing".into();
                        seek = sh.pending_start.take();
                        aid = sh.pending_aid.take();
                        sid = sh.pending_sid.take();
                    }
                    if let Some(t) = seek {
                        let _ = tx.send(json!({"command": ["seek", t, "absolute"]}).to_string());
                        let _ = tx.send(json!({"command": ["set_property", "pause", false]}).to_string());
                    }
                    if let Some(a) = aid {
                        let _ = tx.send(json!({"command": ["set_property", "aid", track_value(Some(Value::String(a)))]}).to_string());
                    }
                    if let Some(s) = sid {
                        let _ = tx.send(json!({"command": ["set_property", "sid", track_value(Some(Value::String(s)))]}).to_string());
                    }
                }
                "end-file" => {
                    let reason = v["reason"].as_str().unwrap_or("");
                    let error = v["error"].as_str().map(String::from);
                    if let Ok(mut sh) = shared.lock() {
                        if reason == "error" {
                            sh.status = "error".into();
                            sh.load_error = Some(match error {
                                Some(e) if !e.is_empty() => {
                                    format!("Datei konnte nicht abgespielt werden ({e}).")
                                }
                                _ => "Datei konnte nicht abgespielt werden. Das Format wird nicht unterstützt oder die Datei ist beschädigt.".into(),
                            });
                        } else if reason == "eof" {
                            sh.eof = true;
                        }
                    }
                }
                _ => {}
            }
        }
    }
}

impl Player {
    pub fn new(app: AppHandle, data_dir: PathBuf) -> Self {
        let main_hwnd = app
            .get_webview_window("main")
            .and_then(|w| w.hwnd().ok())
            .map(|h| h.0 as isize)
            .unwrap_or(0);
        Self {
            app,
            data_dir,
            main_hwnd,
            stage_hwnd: 0,
            rect: (0, 0, 100, 100),
            process: None,
            tx: None,
            shared: Arc::new(Mutex::new(MpvShared {
                status: default_status(),
                ..Default::default()
            })),
            session: None,
            last_save_pos: -1.0,
            last_save_at: 0,
            last_paused: false,
            counter: 0,
        }
    }

    pub fn mpv_path(&self) -> Option<PathBuf> {
        if let Ok(p) = std::env::var("MOVIELIBRARY_MPV").or_else(|_| std::env::var("FILME_MPV")) {
            let pb = PathBuf::from(p);
            if pb.is_file() {
                return Some(pb);
            }
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                let candidates = [
                    dir.join("mpv").join("mpv.exe"),
                    dir.join("mpv.exe"),
                    dir.join("..").join("..").join("..").join("portable").join("mpv").join("mpv.exe"),
                ];
                for c in candidates {
                    if c.is_file() {
                        return Some(c);
                    }
                }
            }
        }
        if let Ok(cwd) = std::env::current_dir() {
            let c = cwd.join("portable").join("mpv").join("mpv.exe");
            if c.is_file() {
                return Some(c);
            }
        }
        if let Ok(path) = std::env::var("PATH") {
            for dir in path.split(';') {
                let c = PathBuf::from(dir).join("mpv.exe");
                if c.is_file() {
                    return Some(c);
                }
            }
        }
        None
    }

    pub fn mpv_found(&self) -> bool {
        self.mpv_path().is_some()
    }

    pub fn is_active(&self) -> bool {
        self.session.is_some()
    }

    pub fn set_layout(&mut self, x: i32, y: i32, w: i32, h: i32) -> Result<(), String> {
        self.rect = (x, y, w, h);
        if self.stage_hwnd != 0 {
            let hwnd = self.stage_hwnd;
            let (x, y, w, h) = self.rect;
            let r = on_main(&self.app, move || place_child(hwnd, x, y, w, h))?;
            r?;
        }
        Ok(())
    }

    fn send(&self, cmd: Value) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(cmd.to_string());
        }
    }

    fn spawn_mpv(&mut self, volume: f64, speed: f64) -> Result<(), String> {
        let mpv = self.mpv_path().ok_or_else(|| {
            "mpv wurde nicht gefunden. Lege mpv.exe unter portable\\mpv\\mpv.exe ab.".to_string()
        })?;
        let pipe = format!(r"\\.\pipe\filme-mpv-{}-{}", std::process::id(), self.counter);
        self.counter += 1;

        let input_conf = self.data_dir.join("mpv-input.conf");
        let _ = std::fs::write(&input_conf, "MBTN_LEFT cycle pause\n");

        let mut cmd = Command::new(&mpv);
        cmd.args([
            "--idle=yes",
            "--no-config",
            "--osc=no",
            "--osd-level=1",
            "--force-window=yes",
            "--keep-open=no",
            "--hwdec=auto-safe",
            "--vo=gpu",
            "--sub-auto=fuzzy",
            "--sid=no",
            "--alang=deu,ger,de,eng,en",
            "--slang=deu,ger,de,eng,en",
            "--input-default-bindings=no",
            "--save-position-on-quit=no",
            "--title=MovieLibrary",
            "--msg-level=all=warn",
        ]);
        cmd.arg(format!("--input-conf={}", input_conf.to_string_lossy()));
        cmd.arg(format!("--volume={:.0}", volume.clamp(0.0, 130.0)));
        cmd.arg(format!("--speed={:.2}", speed.clamp(0.25, 4.0)));
        cmd.arg(format!("--input-ipc-server={pipe}"));
        cmd.arg(format!("--wid={}", self.stage_hwnd));
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // kein Konsolenfenster
        }
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("mpv konnte nicht gestartet werden: {e}"))?;

        let mut file: Option<File> = None;
        for _ in 0..80 {
            if let Ok(Some(_)) = child.try_wait() {
                return Err("mpv wurde unerwartet beendet. Prüfe, ob portable\\mpv\\mpv.exe vorhanden ist.".into());
            }
            match OpenOptions::new().read(true).write(true).open(&pipe) {
                Ok(f) => {
                    file = Some(f);
                    break;
                }
                Err(_) => std::thread::sleep(Duration::from_millis(80)),
            }
        }
        let Some(file) = file else {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Der Player antwortet nicht.".into());
        };
        let reader_file = file
            .try_clone()
            .map_err(|e| format!("Player-Steuerung fehlgeschlagen: {e}"))?;
        let (tx, rx) = mpsc::channel::<String>();
        spawn_writer(file, rx);
        let shared = self.shared.clone();
        let tx_for_reader = tx.clone();
        spawn_reader(reader_file, shared, tx_for_reader);

        self.process = Some(child);
        self.tx = Some(tx);

        // Eigenschaften beobachten
        for (id, prop) in [
            (1, "time-pos"),
            (2, "duration"),
            (3, "pause"),
            (4, "volume"),
            (5, "mute"),
            (6, "sid"),
            (7, "aid"),
            (8, "track-list"),
            (9, "eof-reached"),
            (10, "idle-active"),
            (11, "path"),
            (12, "media-title"),
            (13, "speed"),
        ] {
            self.send(json!({"command": ["observe_property", id, prop]}));
        }
        Ok(())
    }

    pub fn open(
        &mut self,
        session: Session,
        file_path: &str,
        start: f64,
        volume: f64,
        speed: f64,
    ) -> Result<(), String> {
        if self.main_hwnd == 0 {
            return Err("Hauptfenster nicht gefunden.".into());
        }
        if self.stage_hwnd == 0 {
            let parent = self.main_hwnd;
            let (x, y, w, h) = self.rect;
            let hwnd = on_main(&self.app, move || create_child_window(parent, x, y, w, h))??;
            self.stage_hwnd = hwnd;
        }
        let alive = self
            .process
            .as_mut()
            .map(|c| matches!(c.try_wait(), Ok(None)))
            .unwrap_or(false);
        if !alive {
            self.process = None;
            self.tx = None;
            self.spawn_mpv(volume, speed)?;
            // Fenster erneut platzieren, falls mpv es verändert hat
            let hwnd = self.stage_hwnd;
            let (x, y, w, h) = self.rect;
            let _ = on_main(&self.app, move || place_child(hwnd, x, y, w, h));
        }

        {
            let mut sh = self.shared.lock().map_err(|_| "Player gesperrt".to_string())?;
            *sh = MpvShared {
                pending_start: if start >= 3.0 { Some(start) } else { None },
                pending_aid: session.pref_aid.clone(),
                pending_sid: session.pref_sid.clone(),
                status: "loading".into(),
                volume: Some(volume),
                speed: Some(speed.clamp(0.25, 4.0)),
                ..Default::default()
            };
        }
        self.session = Some(session);
        self.last_save_pos = if start >= 3.0 { start } else { 0.0 };
        self.last_save_at = 0;
        self.last_paused = false;

        self.send(json!({"command": ["set_property", "volume", volume.clamp(0.0, 130.0)]}));
        self.send(json!({"command": ["set_property", "speed", speed.clamp(0.25, 4.0)]}));
        self.send(json!({"command": ["loadfile", file_path, "replace"]}));
        Ok(())
    }

    pub fn action(&mut self, action: &str, value: Option<Value>) -> Result<(), String> {
        match action {
            "toggle_pause" => {
                let paused = self.shared.lock().map(|s| s.paused).unwrap_or(false);
                self.send(json!({"command": ["set_property", "pause", !paused]}));
            }
            "pause" => {
                self.send(json!({"command": ["set_property", "pause", true]}));
            }
            "seek" => {
                let t = value.as_ref().and_then(|v| v.as_f64()).unwrap_or(0.0);
                self.send(json!({"command": ["seek", t, "absolute"]}));
            }
            "seek_rel" => {
                let d = value.and_then(|v| v.as_f64()).unwrap_or(10.0);
                self.send(json!({"command": ["seek", d, "relative"]}));
            }
            "set_volume" => {
                let v = value.and_then(|v| v.as_f64()).unwrap_or(100.0);
                // Lautstärke aufdrehen hebt die Stummschaltung auf
                if v > 0.0 {
                    if self.shared.lock().map(|s| s.mute).unwrap_or(false) {
                        self.send(json!({"command": ["set_property", "mute", false]}));
                    }
                }
                self.send(json!({"command": ["set_property", "volume", v.clamp(0.0, 130.0)]}));
            }
            "toggle_mute" => {
                let m = self.shared.lock().map(|s| s.mute).unwrap_or(false);
                self.send(json!({"command": ["set_property", "mute", !m]}));
            }
            "set_speed" => {
                let v = value.as_ref().and_then(|v| v.as_f64()).unwrap_or(1.0);
                let v = if v.is_finite() { v.clamp(0.25, 4.0) } else { 1.0 };
                self.send(json!({"command": ["set_property", "speed", v]}));
            }
            "set_sid" => {
                self.send(json!({"command": ["set_property", "sid", track_value(value)]}));
            }
            "set_aid" => {
                self.send(json!({"command": ["set_property", "aid", track_value(value)]}));
            }
            "add_subtitle" => {
                let p = value
                    .as_ref()
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| "Keine Untertiteldatei angegeben.".to_string())?;
                if !std::path::Path::new(&p).is_file() {
                    return Err("Untertiteldatei wurde nicht gefunden.".into());
                }
                self.send(json!({"command": ["sub-add", p, "select"]}));
            }
            _ => return Err(format!("Unbekannte Player-Aktion: {action}")),
        }
        Ok(())
    }

    /// Schlüssel für gemerkte Spuren (z. B. "movie:12" oder "series:dark").
    pub fn track_ref(&self) -> Option<String> {
        self.session.as_ref().map(|s| s.track_ref.clone())
    }

    pub fn snapshot(&self) -> Value {
        let sh = self.shared.lock().map(|s| s.clone()).unwrap_or_default();
        let Some(s) = &self.session else {
            return json!({"active": false});
        };
        let audio: Vec<Value> = sh
            .tracks
            .iter()
            .filter(|t| t["kind"] == "audio")
            .cloned()
            .collect();
        let subs: Vec<Value> = sh
            .tracks
            .iter()
            .filter(|t| t["kind"] == "sub")
            .cloned()
            .collect();
        json!({
            "active": true,
            "itemId": s.item_id,
            "title": s.title,
            "subtitle": s.subtitle,
            "kind": s.kind,
            "nextId": s.next_id,
            "prevId": s.prev_id,
            "seriesKey": s.series_key,
            "position": sh.time_pos.unwrap_or(0.0),
            "duration": sh.duration.unwrap_or(0.0),
            "paused": sh.paused,
            "volume": sh.volume.unwrap_or(100.0),
            "speed": sh.speed.unwrap_or(1.0),
            "mute": sh.mute,
            "sid": sh.sid,
            "aid": sh.aid,
            "audio": audio,
            "subs": subs,
            "eof": sh.eof,
            "status": if sh.status.is_empty() { "starting".to_string() } else { sh.status.clone() },
            "loadError": sh.load_error,
            "fileLoaded": sh.file_loaded,
            "subtitleSuggestions": s.subtitle_suggestions,
        })
    }

    /// Gibt (item_id, position, duration) zurück, wenn der Fortschritt gespeichert werden sollte.
    pub fn progress_due(&mut self, now: i64, force: bool) -> Option<(i64, f64, f64)> {
        let session = self.session.as_ref()?;
        let sh = self.shared.lock().ok()?.clone();
        if !sh.file_loaded && !force {
            return None;
        }
        if sh.status == "error" {
            return None;
        }
        let dur = sh.duration.unwrap_or(0.0);
        let mut pos = sh.time_pos.unwrap_or(0.0);
        if sh.eof && dur > 1.0 {
            pos = dur;
        }
        let changed = (pos - self.last_save_pos).abs() >= 4.0;
        let pause_changed = sh.paused != self.last_paused;
        let time_due = now - self.last_save_at >= 10;
        if !(force || changed || pause_changed || time_due) {
            return None;
        }
        if pos <= 0.0 && self.last_save_pos <= 0.0 {
            return None;
        }
        self.last_save_pos = pos;
        self.last_save_at = now;
        self.last_paused = sh.paused;
        Some((session.item_id, pos, dur))
    }

    /// Beendet mpv, zerstört das Player-Fenster und liefert den letzten Fortschritt.
    pub fn close(&mut self) -> Option<(i64, f64, f64)> {
        let out = self.progress_due(crate::db::now(), true);
        if self.tx.is_some() {
            self.send(json!({"command": ["quit"]}));
        }
        self.tx = None;
        if let Some(mut child) = self.process.take() {
            let deadline = Instant::now() + Duration::from_millis(700);
            loop {
                match child.try_wait() {
                    Ok(Some(_)) => break,
                    Ok(None) if Instant::now() < deadline => {
                        std::thread::sleep(Duration::from_millis(30))
                    }
                    _ => {
                        let _ = child.kill();
                        let _ = child.wait();
                        break;
                    }
                }
            }
        }
        if let Ok(mut sh) = self.shared.lock() {
            *sh = MpvShared {
                status: default_status(),
                ..Default::default()
            };
        }
        self.session = None;
        if self.stage_hwnd != 0 {
            let hwnd = self.stage_hwnd;
            self.stage_hwnd = 0;
            let _ = on_main(&self.app, move || destroy_child(hwnd));
        }
        out
    }
}

fn track_value(v: Option<Value>) -> Value {
    match v {
        Some(Value::Number(n)) => json!(n.as_i64().unwrap_or(0)),
        Some(Value::String(s)) if s == "no" || s == "auto" => json!(s),
        Some(Value::String(s)) => s
            .parse::<i64>()
            .map(|n| json!(n))
            .unwrap_or_else(|_| json!("no")),
        _ => json!("no"),
    }
}
