// NAS-Freigaben über Windows-Bordmittel (SMB). Zugangsdaten liegen im Windows-Anmeldespeicher.

use std::net::{SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

const KEYRING_SERVICE: &str = "de.filme.app";

// ---------- SMB-Gerätesuche im lokalen Netzwerk ----------

const NBSTAT_PORT: u16 = 137;
const NBSTAT_QUERY_ID: u16 = 0x4D4C;
const WS_DISCOVERY_ADDR: &str = "239.255.255.250:3702";

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct DiscoveredHost {
    pub host: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct NbstatInfo {
    pub workstation: Option<String>,
    pub file_server: Option<String>,
}

impl NbstatInfo {
    fn display_name(&self) -> Option<&str> {
        self.workstation.as_deref().or(self.file_server.as_deref())
    }
}

/// NetBIOS-Node-Status-Abfrage (NBSTAT) für den Wildcard-Namen "*".
pub fn build_nbstat_query(txid: u16) -> Vec<u8> {
    let mut q = Vec::with_capacity(50);
    q.extend_from_slice(&txid.to_be_bytes());
    q.extend_from_slice(&[0x00, 0x00, 0x00, 0x01]); // Flags, QDCOUNT = 1
    q.extend_from_slice(&[0, 0, 0, 0, 0, 0]); // ANCOUNT, NSCOUNT, ARCOUNT
    q.push(0x20);
    q.extend_from_slice(b"CK"); // 0x2A = "*"
    for _ in 0..15 {
        q.extend_from_slice(b"AA"); // 0x00
    }
    q.push(0x00);
    q.extend_from_slice(&[0x00, 0x21, 0x00, 0x01]); // QTYPE = NBSTAT, QCLASS = IN
    q
}

/// Wertet eine NBSTAT-Antwort aus und liefert Arbeitsstations- und Dateiserver-Namen.
pub fn parse_nbstat_response(data: &[u8]) -> Option<NbstatInfo> {
    if data.len() < 12 {
        return None;
    }
    let flags = u16::from_be_bytes([data[2], data[3]]);
    if flags & 0x8000 == 0 {
        return None; // QR-Bit muss gesetzt sein
    }
    let qd_count = u16::from_be_bytes([data[4], data[5]]) as usize;
    let an_count = u16::from_be_bytes([data[6], data[7]]) as usize;
    if an_count == 0 {
        return None;
    }
    let mut pos = 12usize;
    for _ in 0..qd_count {
        pos = skip_name(data, pos)?;
        pos += 4;
        if pos > data.len() {
            return None;
        }
    }
    for _ in 0..an_count {
        pos = skip_name(data, pos)?;
        if pos + 10 > data.len() {
            return None;
        }
        let rtype = u16::from_be_bytes([data[pos], data[pos + 1]]);
        pos += 8; // TYPE(2) + CLASS(2) + TTL(4)
        let rd_len = u16::from_be_bytes([data[pos], data[pos + 1]]) as usize;
        pos += 2;
        if pos + rd_len > data.len() {
            return None;
        }
        if rtype == 0x0021 && rd_len >= 1 {
            let count = data[pos] as usize;
            let end = pos + rd_len;
            let mut p = pos + 1;
            let mut workstation: Option<String> = None;
            let mut file_server: Option<String> = None;
            for _ in 0..count {
                if p + 18 > end {
                    break;
                }
                let suffix = data[p + 15];
                let name_flags = u16::from_be_bytes([data[p + 16], data[p + 17]]);
                let is_group = (name_flags & 0x8000) != 0;
                let name = String::from_utf8_lossy(&data[p..p + 15])
                    .trim_matches(|c: char| c == ' ' || c == '\0' || c == '\u{fffd}')
                    .trim()
                    .to_string();
                if !name.is_empty() && !is_group {
                    if suffix == 0x00 && workstation.is_none() {
                        workstation = Some(name.clone());
                    }
                    if suffix == 0x20 && file_server.is_none() {
                        file_server = Some(name);
                    }
                }
                p += 18;
            }
            return Some(NbstatInfo { workstation, file_server });
        }
        pos += rd_len;
    }
    None
}

/// Überspringt einen DNS/NBT-Namen (Labels oder Kompressionszeiger).
fn skip_name(data: &[u8], start: usize) -> Option<usize> {
    let mut pos = start;
    loop {
        let len = *data.get(pos)? as usize;
        pos += 1;
        if len == 0 {
            return Some(pos);
        }
        if len & 0xC0 == 0xC0 {
            return if pos + 1 <= data.len() { Some(pos + 1) } else { None };
        }
        pos += len;
        if pos > data.len() {
            return None;
        }
    }
}

/// SOAP-Probe für WS-Discovery (einmal mit Gerätetyp, einmal ohne Typ für alle Geräte).
pub fn ws_probe_message(with_types: bool, uuid: &str) -> Vec<u8> {
    let types = if with_types { "<d:Types>wsdp:Device</d:Types>" } else { "" };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
<e:Envelope xmlns:e=\"http://www.w3.org/2003/05/soap-envelope\" \
xmlns:w=\"http://schemas.xmlsoap.org/ws/2004/08/addressing\" \
xmlns:d=\"http://schemas.xmlsoap.org/ws/2005/04/discovery\" \
xmlns:wsdp=\"http://schemas.xmlsoap.org/ws/2006/02/devprof\">\
<e:Header><w:MessageID>urn:uuid:{uuid}</w:MessageID>\
<w:To e:mustUnderstand=\"true\">urn:schemas-xmlsoap-org:ws:2005:04:discovery</w:To>\
<w:Action e:mustUnderstand=\"true\">http://schemas.xmlsoap.org/ws/2005/04/discovery/Probe</w:Action>\
</e:Header><e:Body><d:Probe>{types}</d:Probe></e:Body></e:Envelope>"
    )
    .into_bytes()
}

fn pseudo_uuid() -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let mut h1 = RandomState::new().build_hasher();
    h1.write_u64(nanos);
    h1.write_u64(seq);
    h1.write_u32(std::process::id());
    let a = h1.finish();
    let mut h2 = RandomState::new().build_hasher();
    h2.write_u64(a);
    h2.write_u64(nanos ^ seq.rotate_left(17));
    let b = h2.finish();
    format!(
        "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
        (a >> 32) as u32,
        (a & 0xffff) as u16,
        ((a >> 16) & 0xffff) as u16,
        (b & 0xffff) as u16,
        b & 0xffff_ffff_ffff
    )
}

/// Liest die Hosts aus allen XAddrs-Einträgen einer WS-Discovery-Antwort.
pub fn parse_ws_discovery_hosts(xml: &str) -> Vec<String> {
    let mut out = Vec::new();
    let marker = "XAddrs>";
    let mut search = 0usize;
    while let Some(rel) = xml[search..].find(marker) {
        let name_start = search + rel;
        let tag_end = name_start + marker.len();
        let bytes = xml.as_bytes();
        let mut p = name_start;
        while p > 0 {
            let c = bytes[p - 1];
            if c.is_ascii_alphanumeric() || c == b'_' || c == b':' || c == b'-' || c == b'.' {
                p -= 1;
            } else {
                break;
            }
        }
        let is_closing = p > 0 && bytes[p - 1] == b'/';
        if !is_closing {
            if let Some(end_rel) = xml[tag_end..].find("</") {
                let content = xml[tag_end..tag_end + end_rel].trim();
                for url in content.split_whitespace() {
                    if let Some(host) = host_from_xaddr(url) {
                        out.push(host);
                    }
                }
                search = tag_end + end_rel;
                continue;
            }
        }
        search = tag_end;
    }
    out
}

/// Host aus einer XAddr-URL wie http://192.168.1.20:5357/abc/ (IPv6 wird übersprungen).
pub fn host_from_xaddr(url: &str) -> Option<String> {
    let rest = url.split_once("://")?.1;
    let authority = rest.split('/').next().unwrap_or("");
    if authority.is_empty() {
        return None;
    }
    if authority.starts_with('[') {
        let inside = authority[1..].split(']').next().unwrap_or("");
        return if inside.contains(':') || inside.is_empty() {
            None
        } else {
            Some(inside.to_string())
        };
    }
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let host = host_port.split(':').next().unwrap_or("").trim();
    if host.is_empty() {
        return None;
    }
    if !host
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_')
    {
        return None;
    }
    Some(host.to_string())
}

/// Lokale IPv4-Adressen mit ihrer gerichteten Broadcast-Adresse.
/// Windows: alle aktiven Schnittstellen über die IP-Adresstabelle; sonst nur die Standardroute.
fn local_ipv4_endpoints() -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::NetworkManagement::IpHelper::{GetIpAddrTable, MIB_IPADDRTABLE};
        let mut size: u32 = 0;
        GetIpAddrTable(std::ptr::null_mut(), &mut size, 0);
        if size == 0 {
            return out;
        }
        let mut buf = vec![0u8; size as usize];
        let table = buf.as_mut_ptr() as *mut MIB_IPADDRTABLE;
        if GetIpAddrTable(table, &mut size, 0) != 0 {
            return out;
        }
        let count = (*table).dwNumEntries as usize;
        let rows = std::slice::from_raw_parts((*table).table.as_ptr(), count);
        for row in rows {
            let addr = std::net::Ipv4Addr::from(u32::from_be(row.dwAddr));
            if addr.is_loopback()
                || addr.is_unspecified()
                || addr.is_link_local()
                || addr.is_multicast()
            {
                continue;
            }
            let ip = addr.to_string();
            if out.iter().any(|(existing, _)| existing == &ip) {
                continue;
            }
            let mask = std::net::Ipv4Addr::from(u32::from_be(row.dwMask));
            let broadcast = std::net::Ipv4Addr::from(u32::from(addr) | !u32::from(mask)).to_string();
            out.push((ip, broadcast));
        }
    }
    #[cfg(not(windows))]
    if let Ok(s) = UdpSocket::bind("0.0.0.0:0") {
        if s.connect("8.8.8.8:80").is_ok() {
            if let Ok(local) = s.local_addr() {
                if let std::net::IpAddr::V4(v4) = local.ip() {
                    out.push((v4.to_string(), "255.255.255.255".to_string()));
                }
            }
        }
    }
    out
}

fn merge_name(map: &mut Vec<(String, Option<String>)>, host: String, name: Option<String>) {
    let clean = name
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    if let Some(entry) = map.iter_mut().find(|(h, _)| h == &host) {
        if entry.1.is_none() && clean.is_some() {
            entry.1 = clean;
        }
    } else {
        map.push((host, clean));
    }
}

/// Sucht SMB-Geräte im lokalen Netzwerk (NetBIOS-Broadcast + WS-Discovery-Multicast).
/// Blockiert bis `timeout_ms` abgelaufen ist; Antworten kommen unicast an den Absender-Port.
pub fn discover_hosts(timeout_ms: u64) -> Vec<DiscoveredHost> {
    let locals = local_ipv4_endpoints();
    let own_ips: Vec<String> = locals.iter().map(|(ip, _)| ip.clone()).collect();
    let mut nb_addrs: Vec<SocketAddr> =
        vec![SocketAddr::from(([255, 255, 255, 255], NBSTAT_PORT))];
    for (ip, bcast) in &locals {
        if bcast == ip || bcast == "0.0.0.0" || bcast == "255.255.255.255" {
            continue;
        }
        if let Ok(v4) = bcast.parse::<std::net::Ipv4Addr>() {
            let a = SocketAddr::from((v4, NBSTAT_PORT));
            if !nb_addrs.contains(&a) {
                nb_addrs.push(a);
            }
        }
    }
    let is_own = |host: &str| own_ips.iter().any(|ip| ip == host);
    let socket = match UdpSocket::bind("0.0.0.0:0") {
        Ok(s) => s,
        Err(_) => return Vec::new(),
    };
    let _ = socket.set_broadcast(true);
    let _ = socket.set_read_timeout(Some(Duration::from_millis(150)));
    let nb_query = build_nbstat_query(NBSTAT_QUERY_ID);
    let probes = vec![
        ws_probe_message(true, &pseudo_uuid()),
        ws_probe_message(false, &pseudo_uuid()),
    ];
    let ws_addr: SocketAddr = match WS_DISCOVERY_ADDR.parse() {
        Ok(a) => a,
        Err(_) => return Vec::new(),
    };
    let deadline = Instant::now() + Duration::from_millis(timeout_ms.max(600));
    let mut last_send: Option<Instant> = None;
    let mut names: Vec<(String, Option<String>)> = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        let now = Instant::now();
        let due = last_send
            .map(|t| now.duration_since(t) >= Duration::from_millis(1200))
            .unwrap_or(true);
        if due {
            for addr in &nb_addrs {
                let _ = socket.send_to(&nb_query, addr);
            }
            for probe in &probes {
                let _ = socket.send_to(probe, ws_addr);
            }
            last_send = Some(now);
        }
        if now >= deadline {
            break;
        }
        match socket.recv_from(&mut buf) {
            Ok((n, src)) => {
                let data = &buf[..n];
                let src_ip = src.ip().to_string();
                if let Ok(text) = std::str::from_utf8(data) {
                    if text.contains("XAddrs") {
                        for host in parse_ws_discovery_hosts(text) {
                            if !is_own(&host) {
                                merge_name(&mut names, host, None);
                            }
                        }
                        continue;
                    }
                }
                if let Some(info) = parse_nbstat_response(data) {
                    if !is_own(&src_ip) {
                        merge_name(&mut names, src_ip, info.display_name().map(|s| s.to_string()));
                    }
                }
            }
            Err(ref e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut => {}
            Err(_) => std::thread::sleep(Duration::from_millis(20)),
        }
    }
    let mut out: Vec<DiscoveredHost> = names
        .into_iter()
        .filter(|(h, _)| !h.is_empty() && !is_own(h))
        .map(|(host, name)| {
            let label = name
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| host.clone());
            DiscoveredHost { host, name: label }
        })
        .collect();
    out.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.host.cmp(&b.host))
    });
    out
}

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

    fn nbstat_reply(names: &[(&str, u8, u16)]) -> Vec<u8> {
        let mut out: Vec<u8> = vec![
            0x12, 0x34, 0x84, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00,
        ];
        out.extend_from_slice(&[0xC0, 0x0C, 0x00, 0x21, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00]);
        let rd_len = 1 + names.len() * 18;
        out.push((rd_len >> 8) as u8);
        out.push((rd_len & 0xFF) as u8);
        out.push(names.len() as u8);
        for (name, suffix, flags) in names {
            let mut padded = name.as_bytes().to_vec();
            padded.resize(15, b' ');
            out.extend_from_slice(&padded[..15]);
            out.push(*suffix);
            out.extend_from_slice(&flags.to_be_bytes());
        }
        out
    }

    #[test]
    fn nbstat_query_has_wildcard_name_and_type() {
        let q = build_nbstat_query(0x1234);
        assert_eq!(q.len(), 50);
        assert_eq!(&q[..2], &[0x12, 0x34]);
        assert_eq!(q[5], 1);
        assert_eq!(q[12], 0x20);
        assert_eq!(&q[13..45], b"CKAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA");
        assert_eq!(&q[45..], &[0x00, 0x00, 0x21, 0x00, 0x01]);
    }

    #[test]
    fn nbstat_reply_is_parsed() {
        let reply = nbstat_reply(&[
            ("WORKGROUP", 0x00, 0x8400),
            ("NAS-HOME", 0x00, 0x0400),
            ("NAS-HOME", 0x20, 0x0400),
        ]);
        let info = parse_nbstat_response(&reply).expect("info");
        assert_eq!(info.workstation.as_deref(), Some("NAS-HOME"));
        assert_eq!(info.file_server.as_deref(), Some("NAS-HOME"));
        assert_eq!(info.display_name(), Some("NAS-HOME"));
        let only_server = nbstat_reply(&[("MEDIA-NAS", 0x20, 0x0400)]);
        let info2 = parse_nbstat_response(&only_server).expect("info");
        assert_eq!(info2.workstation, None);
        assert_eq!(info2.display_name(), Some("MEDIA-NAS"));
    }

    #[test]
    fn nbstat_rejects_foreign_or_broken_data() {
        assert!(parse_nbstat_response(b"<e:Envelope/>").is_none());
        assert!(parse_nbstat_response(&[0u8; 8]).is_none());
        let mut reply = nbstat_reply(&[("NAS", 0x00, 0x0400)]);
        reply.truncate(40);
        assert!(parse_nbstat_response(&reply).is_none());
        assert!(parse_nbstat_response(&build_nbstat_query(NBSTAT_QUERY_ID)).is_none());
    }

    #[test]
    fn ws_discovery_xaddrs_are_extracted() {
        let xml = r#"<e:Envelope><e:Body><d:ProbeMatches><d:ProbeMatch><d:XAddrs>http://192.168.1.20:5357/5c1e/ http://[fe80::1]:5357/5c1e/</d:XAddrs></d:ProbeMatch></d:ProbeMatches></e:Body></e:Envelope>"#;
        assert_eq!(parse_ws_discovery_hosts(xml), vec!["192.168.1.20".to_string()]);
        let second = "<d:ProbeMatch><XAddrs>http://nas.local:5357/x/ http://192.168.1.30:5357/y/</XAddrs></d:ProbeMatch>";
        assert_eq!(
            parse_ws_discovery_hosts(second),
            vec!["nas.local".to_string(), "192.168.1.30".to_string()]
        );
        assert!(parse_ws_discovery_hosts("<e:Envelope/>").is_empty());
    }

    #[test]
    fn xaddr_hosts_are_validated() {
        assert_eq!(
            host_from_xaddr("http://192.168.1.20:5357/abc/").as_deref(),
            Some("192.168.1.20")
        );
        assert_eq!(
            host_from_xaddr("http://nas.local:5357/abc/").as_deref(),
            Some("nas.local")
        );
        assert_eq!(host_from_xaddr("http://[fe80::1]:5357/abc/"), None);
        assert_eq!(host_from_xaddr("http://[::1]:5357/abc/"), None);
        assert_eq!(host_from_xaddr("kein-url"), None);
        assert_eq!(host_from_xaddr("http:///pfad"), None);
        assert_eq!(host_from_xaddr("http://host with space/"), None);
    }

    #[test]
    fn ws_probe_contains_probe_action() {
        let xml = String::from_utf8(ws_probe_message(false, "test-id")).unwrap();
        assert!(xml.contains("<w:MessageID>urn:uuid:test-id</w:MessageID>"));
        assert!(xml.contains("/discovery/Probe</w:Action>"));
        assert!(xml.contains("<d:Probe></d:Probe>"));
        let typed = String::from_utf8(ws_probe_message(true, "x")).unwrap();
        assert!(typed.contains("<d:Types>wsdp:Device</d:Types>"));
    }

    /// Manueller Netzwerktest: `cargo test live_discovery -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_discovery_lists_hosts() {
        let start = std::time::Instant::now();
        let locals = local_ipv4_endpoints();
        println!("local endpoints: {:?}", locals);
        let hosts = discover_hosts(3500);
        println!(
            "discover_hosts found {} hosts in {:?}: {:?}",
            hosts.len(),
            start.elapsed(),
            hosts
        );
        assert!(!locals.is_empty(), "keine lokalen IPv4-Schnittstellen gefunden");
        assert!(start.elapsed() >= std::time::Duration::from_millis(2500));
    }
}
