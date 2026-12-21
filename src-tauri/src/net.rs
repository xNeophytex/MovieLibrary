// NAS-Freigaben über Windows-Bordmittel (SMB). Zugangsdaten liegen im Windows-Anmeldespeicher.

const KEYRING_SERVICE: &str = "de.filme.app";

pub fn normalize_host(raw: &str) -> Result<String, String> {
    let mut h = raw.trim().to_string();
    loop {
        let mut changed = false;
        for prefix in ["smb://", "cifs://", "\\\\", "//"] {
            if let Some(rest) = h.strip_prefix(prefix) {
                h = rest.to_string();
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    if let Some(idx) = h.find(['/', '\\']) {
        h.truncate(idx);
    }
    let h = h.trim().trim_end_matches('/').to_string();
    if h.is_empty() {
        return Err("Bitte die Adresse des NAS eingeben (z. B. 192.168.1.50).".into());
    }
    if !h
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' || c == ':')
    {
        return Err("Die NAS-Adresse enthält ungültige Zeichen.".into());
    }
    Ok(h)
}

pub fn normalize_share(raw: &str) -> Result<String, String> {
    let s = raw.trim().trim_matches(|c| c == '\\' || c == '/').to_string();
    if s.is_empty() || s.contains('\\') || s.contains('/') {
        return Err("Bitte den Namen der Freigabe eingeben (z. B. Filme).".into());
    }
    Ok(s)
}

pub fn unc_root(host: &str, share: &str) -> String {
    format!(r"\\{}\{}", host, share)
}

/// Unterordner bereinigen: keine "..", keine Laufwerksangaben, Backslashes.
pub fn normalize_subpath(sub: &str) -> Result<String, String> {
    let mut parts: Vec<&str> = Vec::new();
    for p in sub.split(|c| c == '/' || c == '\\') {
        let p = p.trim();
        if p.is_empty() || p == "." {
            continue;
        }
        if p == ".." || p.contains(':') {
            return Err("Ungültiger Unterordner.".into());
        }
        parts.push(p);
    }
    Ok(parts.join("\\"))
}

pub fn join_unc(root: &str, sub: &str) -> String {
    let sub = normalize_subpath(sub).unwrap_or_default();
    if sub.is_empty() {
        root.trim_end_matches('\\').to_string()
    } else {
        format!("{}\\{}", root.trim_end_matches('\\'), sub)
    }
}

pub fn is_unc(path: &str) -> bool {
    path.starts_with(r"\\")
}

/// `\\host\share\rest` → (host, share)
pub fn split_unc(path: &str) -> Option<(String, String)> {
    let rest = path.strip_prefix(r"\\")?;
    let mut parts = rest.splitn(3, '\\');
    let host = parts.next()?.trim();
    let share = parts.next()?.trim();
    if host.is_empty() || share.is_empty() {
        return None;
    }
    Some((host.to_string(), share.to_string()))
}

pub fn describe_error(code: u32) -> String {
    let text = match code {
        5 => "Zugriff verweigert. Prüfe Benutzername und Passwort.",
        53 => "Server nicht gefunden. Ist der NAS eingeschaltet und im gleichen Netzwerk?",
        67 => "Freigabe nicht gefunden. Prüfe den Namen der Freigabe.",
        86 => "Falsches Passwort.",
        1219 => "Es besteht schon eine Verbindung zu diesem Server mit einem anderen Benutzer. Trenne sie im Explorer und versuche es erneut.",
        1326 => "Anmeldung fehlgeschlagen. Benutzername oder Passwort ist falsch.",
        1203 => "Netzwerkpfad nicht gefunden.",
        1222 => "Das Netzwerk antwortet nicht.",
        1272 => "Der Server blockiert den Gastzugriff. Prüfe Benutzername und Passwort oder erlaube Gastzugriff am NAS.",
        _ => "Netzwerkfehler.",
    };
    format!("{text} (Code {code})")
}

// ---------- Anmeldespeicher ----------

fn cred_account(host: &str, user: &str) -> String {
    format!("nas:{host}|{user}")
}

pub fn save_password(host: &str, user: &str, password: &str) -> Result<(), String> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, &cred_account(host, user))
        .map_err(|e| format!("Windows-Anmeldespeicher nicht verfügbar: {e}"))?;
    if password.is_empty() {
        let _ = entry.delete_credential();
        return Ok(());
    }
    entry
        .set_password(password)
        .map_err(|e| format!("Passwort konnte nicht gespeichert werden: {e}"))
}

pub fn load_password(host: &str, user: &str) -> Option<String> {
    keyring::Entry::new(KEYRING_SERVICE, &cred_account(host, user))
        .ok()
        .and_then(|e| e.get_password().ok())
}

pub fn delete_password(host: &str, user: &str) {
    if let Ok(entry) = keyring::Entry::new(KEYRING_SERVICE, &cred_account(host, user)) {
        let _ = entry.delete_credential();
    }
}

// ---------- Windows-Netzwerkfunktionen ----------

#[cfg(windows)]
mod win {
    use windows_sys::Win32::NetworkManagement::NetManagement::NetApiBufferFree;
    use windows_sys::Win32::NetworkManagement::WNet::{WNetAddConnection2W, NETRESOURCEW};
    use windows_sys::Win32::Storage::FileSystem::{NetShareEnum, SHARE_INFO_1};

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    const CONNECT_TEMPORARY: u32 = 0x0000_0004;
    const RESOURCETYPE_DISK: u32 = 1;
    const RESOURCETYPE_ANY: u32 = 0;

    /// Verbindet zu einer Freigabe (oder IPC$) im Namen des angemeldeten Benutzers.
    pub fn connect(remote: &str, user: &str, password: &str, disk: bool) -> Result<(), u32> {
        let remote_w = wide(remote);
        let user_w = if user.is_empty() { None } else { Some(wide(user)) };
        let pass_w = if password.is_empty() {
            None
        } else {
            Some(wide(password))
        };
        let mut nr: NETRESOURCEW = unsafe { std::mem::zeroed() };
        nr.dwType = if disk {
            RESOURCETYPE_DISK
        } else {
            RESOURCETYPE_ANY
        };
        nr.lpRemoteName = remote_w.as_ptr() as *mut u16;
        let res = unsafe {
            WNetAddConnection2W(
                &nr,
                pass_w.as_ref().map(|v| v.as_ptr()).unwrap_or(std::ptr::null()),
                user_w.as_ref().map(|v| v.as_ptr()).unwrap_or(std::ptr::null()),
                CONNECT_TEMPORARY,
            )
        };
        if res == 0 {
            Ok(())
        } else {
            Err(res)
        }
    }

    /// Listet die Dateifreigaben eines Servers auf (wie "net view").
    pub fn shares(host: &str) -> Result<Vec<String>, u32> {
        let host_w = wide(&format!(r"\\{host}"));
        let mut buf: *mut u8 = std::ptr::null_mut();
        let mut read = 0u32;
        let mut total = 0u32;
        let mut resume = 0u32;
        let res = unsafe {
            NetShareEnum(
                host_w.as_ptr(),
                1,
                &mut buf,
                u32::MAX, // MAX_PREFERRED_LENGTH
                &mut read,
                &mut total,
                &mut resume,
            )
        };
        // 0 = OK, 234 = ERROR_MORE_DATA (Liste passt trotzdem)
        if res != 0 && res != 234 {
            return Err(res);
        }
        let mut out = Vec::new();
        unsafe {
            if !buf.is_null() {
                let items = std::slice::from_raw_parts(buf as *const SHARE_INFO_1, read as usize);
                for it in items {
                    let special = (it.shi1_type & 0x8000_0000) != 0;
                    let is_disk = (it.shi1_type & 0xFF) == 0;
                    if special || !is_disk || it.shi1_netname.is_null() {
                        continue;
                    }
                    let mut len = 0usize;
                    while *it.shi1_netname.add(len) != 0 {
                        len += 1;
                    }
                    let name =
                        String::from_utf16_lossy(std::slice::from_raw_parts(it.shi1_netname, len));
                    if name.ends_with('$') || name.is_empty() {
                        continue;
                    }
                    out.push(name);
                }
                let _ = NetApiBufferFree(buf as *const std::ffi::c_void);
            }
        }
        out.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()));
        out.dedup();
        Ok(out)
    }
}

#[cfg(not(windows))]
mod win {
    pub fn connect(_remote: &str, _user: &str, _password: &str, _disk: bool) -> Result<(), u32> {
        Err(50)
    }
    pub fn shares(_host: &str) -> Result<Vec<String>, u32> {
        Err(50)
    }
}

/// Meldet sich am Server an (IPC$-Verbindung), damit Freigaben gelesen werden können.
pub fn connect_host(host: &str, user: &str, password: &str) -> Result<(), String> {
    match win::connect(&format!(r"\\{host}\IPC$"), user, password, false) {
        Ok(()) => Ok(()),
        Err(c) if c == 1219 || c == 85 => Ok(()),
        Err(c) => Err(describe_error(c)),
    }
}

pub fn connect_share(host: &str, share: &str, user: &str, password: &str) -> Result<(), String> {
    let root = unc_root(host, share);
    match win::connect(&root, user, password, true) {
        Ok(()) => Ok(()),
        Err(c) if c == 1219 || c == 85 => Ok(()),
        Err(c) => {
            // Erst Server-Login, dann Freigabe erneut versuchen
            let _ = win::connect(&format!(r"\\{host}\IPC$"), user, password, false);
            match win::connect(&root, user, password, true) {
                Ok(()) => Ok(()),
                Err(c2) if c2 == 1219 || c2 == 85 => Ok(()),
                Err(_) => Err(describe_error(c)),
            }
        }
    }
}

pub fn list_shares(host: &str) -> Result<Vec<String>, String> {
    win::shares(host).map_err(describe_error)
}

/// Verbindet eine gespeicherte NAS-Quelle mit den Zugangsdaten aus dem Anmeldespeicher.
pub fn ensure_source_connected(host: &str, share: &str, user: &str) -> Result<(), String> {
    let pass = load_password(host, user).unwrap_or_default();
    connect_share(host, share, user, &pass)
}

/// Ordner einer Freigabe anzeigen (für die Ordnerauswahl im NAS-Dialog).
pub fn browse(
    host: &str,
    share: &str,
    user: &str,
    password: &str,
    subpath: &str,
) -> Result<(String, Vec<String>), String> {
    let pw = if password.is_empty() {
        load_password(host, user).unwrap_or_default()
    } else {
        password.to_string()
    };
    connect_share(host, share, user, &pw)?;
    let sub = normalize_subpath(subpath)?;
    let path = join_unc(&unc_root(host, share), &sub);
    let rd = std::fs::read_dir(&path)
        .map_err(|e| format!("Ordner konnte nicht gelesen werden: {e}"))?;
    let mut dirs: Vec<String> = Vec::new();
    for ent in rd.flatten() {
        if ent.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            let name = ent.file_name().to_string_lossy().to_string();
            if crate::scanner::is_skipped_dir(&name) || name.starts_with('$') {
                continue;
            }
            dirs.push(name);
        }
    }
    dirs.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()));
    Ok((path, dirs))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_hosts_and_paths() {
        assert_eq!(normalize_host("192.168.1.50").unwrap(), "192.168.1.50");
        assert_eq!(normalize_host("\\\\NAS-Home\\Filme").unwrap(), "NAS-Home");
        assert_eq!(normalize_host("smb://nas.local/").unwrap(), "nas.local");
        assert!(normalize_host("  ").is_err());
        assert!(normalize_host("nas böse").is_err());

        assert_eq!(normalize_share(" Filme ").unwrap(), "Filme");
        assert!(normalize_share("a/b").is_err());

        assert_eq!(normalize_subpath("/Filme/2020/").unwrap(), r"Filme\2020");
        assert!(normalize_subpath("Filme/../x").is_err());

        assert_eq!(
            join_unc(r"\\nas\video", "Filme/2020"),
            r"\\nas\video\Filme\2020"
        );
        assert_eq!(join_unc(r"\\nas\video", ""), r"\\nas\video");
        assert!(is_unc(r"\\nas\video"));
        assert!(!is_unc(r"C:\Filme"));

        assert_eq!(
            split_unc(r"\\nas\Filme\Action\a.mkv"),
            Some(("nas".to_string(), "Filme".to_string()))
        );
        assert_eq!(split_unc(r"C:\Filme"), None);
    }
}
