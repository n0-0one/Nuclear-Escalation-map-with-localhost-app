//! Shows the app in a browser: in a tab on this computer, and on phones and
//! tablets in the same network.
//!
//! What it lets through:
//! * This computer (`localhost`): the whole interface, like the app's window.
//! * Other devices: only while the user has switched that on, only from the
//!   local network, and only with the key from the QR code (or the short code
//!   typed in once). They see the battle and may mark targets, nothing else.
//!
//! Nothing here talks to the internet, and the game is never touched: a phone
//! talks to the app, and only the app reads the game's page.

use crate::host::Host;
use crate::lite;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::io::Read;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream, UdpSocket};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tiny_http::{Header, Method, Request, Response, Server};

/// Next to the game's own 8111, or one of the seven after it if it is taken.
pub const PORT: u16 = 8112;
const PORTS: u16 = 8;
/// A question without news is answered after this long, so that no router cuts it off.
const PATIENCE: Duration = Duration::from_secs(20);
/// Still there if it asked within this time.
const PRESENT: Duration = Duration::from_secs(28);
const MOST_AT_ONCE: usize = 64;
/// Wrong codes before the code is changed.
const WRONG_CODES: u32 = 8;
/// What another device may ask the engine to do.
const GUEST_COMMANDS: [&str; 2] = ["mark", "capture"];

type Files = Box<dyn Fn(&str) -> Option<(Vec<u8>, String)> + Send + Sync>;

/// One way to reach this computer.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Address {
    pub ip: String,
    /// The network adapter's name, to tell several apart.
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Device {
    pub name: String,
    pub ip: String,
    /// Asking for news right now.
    pub here: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Status {
    /// Other devices may connect.
    pub open: bool,
    pub port: u16,
    pub key: String,
    /// To type in where no QR code can be scanned.
    pub code: String,
    /// Best guess first.
    pub addresses: Vec<Address>,
    pub devices: Vec<Device>,
}

struct Seen {
    name: String,
    ip: IpAddr,
    at: Instant,
}

/// The sections of the latest picture, and since when each is as it is.
#[derive(Default)]
struct Board {
    version: u64,
    sections: Vec<(&'static str, u64, String)>,
}

struct Shared {
    host: Host,
    files: Files,
    pack: PathBuf,
    version: String,
    /// Tells a phone that the app was started anew and its picture is worth nothing.
    run: String,
    open: AtomicBool,
    stopping: AtomicBool,
    busy: AtomicUsize,
    key: Mutex<String>,
    code: Mutex<(String, u32)>,
    devices: Mutex<Vec<Seen>>,
    board: Mutex<Board>,
}

pub struct Doors {
    shared: Arc<Shared>,
    /// The open port, and whether it is open to the network.
    listening: Mutex<Option<(Arc<Server>, u16, bool)>>,
}

/// Random letters and digits. Every new `RandomState` draws fresh keys from the system.
pub fn random(length: usize, digits_only: bool) -> String {
    let alphabet: &[u8] = if digits_only { b"0123456789" } else { b"abcdefghijkmnpqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789" };
    (0..length)
        .map(|i| {
            let mut hasher = RandomState::new().build_hasher();
            hasher.write_usize(i);
            hasher.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos()));
            alphabet[(hasher.finish() % alphabet.len() as u64) as usize] as char
        })
        .collect()
}

impl Doors {
    /// `files` hands out the interface, `pack` is the folder with the map data.
    pub fn new(host: Host, files: Files, pack: PathBuf, version: &str, key: Option<String>) -> Doors {
        let key = key.filter(|k| k.len() >= 16).unwrap_or_else(|| random(24, false));
        Doors {
            shared: Arc::new(Shared {
                host,
                files,
                pack,
                version: version.to_string(),
                run: random(8, false),
                open: AtomicBool::new(false),
                stopping: AtomicBool::new(false),
                busy: AtomicUsize::new(0),
                key: Mutex::new(key),
                code: Mutex::new((random(6, true), 0)),
                devices: Mutex::new(Vec::new()),
                board: Mutex::new(Board::default()),
            }),
            listening: Mutex::new(None),
        }
    }

    /// Opens the page for this computer only, or for the whole local network.
    /// Returns the port.
    pub fn open(&self, to_network: bool, wish: Option<u16>) -> Result<u16, String> {
        let mut listening = self.listening.lock().unwrap();
        let before = listening.as_ref().map(|(_, port, network)| (*port, *network));
        self.shared.open.store(to_network, Relaxed);
        if let Some((port, true)) = before {
            return Ok(port); // already open that wide; `open` decides who gets in
        }
        if let (Some((port, _)), false) = (before, to_network) {
            return Ok(port);
        }
        close(listening.take());
        let wished = wish.or(before.map(|b| b.0));
        let ports = wished.into_iter().chain(PORT..PORT + PORTS);
        let ip = if to_network { Ipv4Addr::UNSPECIFIED } else { Ipv4Addr::LOCALHOST };
        for port in ports {
            // Windows lets a second program share a port that somebody listens on.
            if TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, port)), Duration::from_millis(150)).is_ok() {
                continue;
            }
            let Ok(server) = Server::http((ip, port)) else { continue };
            let port = server.server_addr().to_ip().map_or(port, |a| a.port());
            let server = Arc::new(server);
            let (shared, ours) = (self.shared.clone(), server.clone());
            std::thread::Builder::new()
                .name("ntl-page".into())
                .spawn(move || {
                    for request in ours.incoming_requests() {
                        if shared.busy.fetch_add(1, Relaxed) >= MOST_AT_ONCE {
                            shared.busy.fetch_sub(1, Relaxed);
                            let _ = request.respond(Response::empty(503));
                            continue;
                        }
                        let shared = shared.clone();
                        let _ = std::thread::Builder::new().name("ntl-answer".into()).spawn(move || {
                            shared.answer(request);
                            shared.busy.fetch_sub(1, Relaxed);
                        });
                    }
                })
                .map_err(|e| e.to_string())?;
            *listening = Some((server, port, to_network));
            return Ok(port);
        }
        Err("No free port was found for the page.".into())
    }

    /// Nobody from the network gets in any more; this computer still does.
    pub fn close_to_network(&self) {
        self.shared.open.store(false, Relaxed);
        self.shared.devices.lock().unwrap().clear();
        let mut listening = self.listening.lock().unwrap();
        if listening.as_ref().is_some_and(|l| l.2) {
            let port = listening.as_ref().map(|l| l.1);
            close(listening.take());
            drop(listening);
            let _ = self.open(false, port);
        }
    }

    pub fn stop(&self) {
        self.shared.stopping.store(true, Relaxed);
        close(self.listening.lock().unwrap().take());
    }

    /// A new key and code: every phone has to be connected again.
    pub fn forget_devices(&self) -> String {
        let key = random(24, false);
        *self.shared.key.lock().unwrap() = key.clone();
        *self.shared.code.lock().unwrap() = (random(6, true), 0);
        self.shared.devices.lock().unwrap().clear();
        key
    }

    pub fn port(&self) -> Option<u16> {
        self.listening.lock().unwrap().as_ref().map(|l| l.1)
    }

    pub fn status(&self) -> Status {
        let shared = &self.shared;
        let open = shared.open.load(Relaxed);
        let devices = shared.devices.lock().unwrap().iter().map(|d| Device { name: d.name.clone(), ip: d.ip.to_string(), here: d.at.elapsed() < PRESENT }).collect();
        Status {
            open,
            port: self.port().unwrap_or(PORT),
            key: shared.key.lock().unwrap().clone(),
            code: shared.code.lock().unwrap().0.clone(),
            addresses: if open { addresses() } else { Vec::new() },
            devices,
        }
    }
}

/// The thread that waits for visitors only notices when somebody knocks.
fn close(listening: Option<(Arc<Server>, u16, bool)>) {
    if let Some((server, port, _)) = listening {
        server.unblock();
        drop(server);
        let _ = TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, port)), Duration::from_millis(200));
        std::thread::sleep(Duration::from_millis(60));
    }
}

/// Addresses other devices can reach this computer at, the likeliest first.
pub fn addresses() -> Vec<Address> {
    // the one the way out of the network leads through; nothing is sent
    let main = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok().and_then(|socket| {
        socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
        Some(socket.local_addr().ok()?.ip())
    });
    let mut found: Vec<(i32, Address)> = Vec::new();
    for adapter in if_addrs::get_if_addrs().unwrap_or_default() {
        let IpAddr::V4(ip) = adapter.ip() else { continue };
        if !in_local_network(IpAddr::V4(ip)) || ip.is_loopback() || ip.is_link_local() {
            continue;
        }
        found.push((likely(ip, &adapter.name, main), Address { ip: ip.to_string(), name: adapter.name.clone() }));
    }
    found.sort_by(|a, b| b.0.cmp(&a.0));
    let mut out: Vec<Address> = Vec::new();
    for (_, address) in found {
        if out.iter().all(|a| a.ip != address.ip) {
            out.push(address);
        }
    }
    out
}

/// Home networks are mostly 192.168.*; virtual machines and VPNs have adapters of
/// their own that no phone can reach.
fn likely(ip: Ipv4Addr, adapter: &str, main: Option<IpAddr>) -> i32 {
    let name = adapter.to_lowercase();
    let made_up = ["virtual", "vethernet", "vmware", "vbox", "docker", "wsl", "hyper-v", "tailscale", "zerotier", "radmin", "hamachi", "tun", "tap", "vpn", "br-", "veth", "virbr", "loopback", "bluetooth"];
    let mut score = 0;
    if made_up.iter().any(|word| name.contains(word)) || ip.octets()[..3] == [192, 168, 56] {
        score -= 100;
    }
    score += match ip.octets() {
        [192, 168, ..] => 20,
        [10, ..] => 12,
        _ => 0,
    };
    score + if main == Some(IpAddr::V4(ip)) { 40 } else { 0 }
}

/// Addresses that only exist inside a home or office network.
fn in_local_network(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => ip.is_private() || ip.is_loopback() || ip.is_link_local(),
        IpAddr::V6(ip) => ip.to_ipv4_mapped().map_or(ip.is_loopback() || (ip.segments()[0] & 0xfe00) == 0xfc00 || (ip.segments()[0] & 0xffc0) == 0xfe80, |v4| in_local_network(IpAddr::V4(v4))),
    }
}

/// Who is asking.
#[derive(PartialEq)]
enum Caller {
    /// A browser on this computer.
    Local,
    /// Another device in the network.
    Guest(IpAddr),
    Nobody,
}

fn header<'a>(request: &'a Request, name: &str) -> Option<&'a str> {
    request.headers().iter().find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(name)).map(|h| h.value.as_str())
}

fn field(name: &str, value: &str) -> Header {
    Header::from_bytes(name.as_bytes(), value.as_bytes()).expect("a valid header")
}

fn query<'a>(url: &'a str, name: &str) -> Option<&'a str> {
    url.split_once('?')?.1.split('&').find_map(|pair| pair.split_once('=').filter(|(k, _)| *k == name).map(|(_, v)| v))
}

/// Compares without telling by the time it takes how much was right.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |diff, (x, y)| diff | (x ^ y)) == 0
}

type Answer = Response<std::io::Cursor<Vec<u8>>>;

fn text(status: u16, kind: &str, body: impl Into<Vec<u8>>) -> Answer {
    Response::from_data(body).with_status_code(status).with_header(field("Content-Type", kind)).with_header(field("Cache-Control", "no-cache"))
}

fn json_answer(status: u16, value: &Value) -> Answer {
    text(status, "application/json", value.to_string())
}

pub fn mime(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "webmanifest" => "application/json",
        "webp" => "image/webp",
        "png" => "image/png",
        "svg" => "image/svg+xml",
        "wasm" => "application/wasm",
        "mp4" => "video/mp4",
        _ => "application/octet-stream",
    }
}

/// Resolves a path inside `root`, refusing anything that climbs out.
pub fn inside(root: &Path, relative: &str) -> Option<PathBuf> {
    let relative = Path::new(relative.trim_start_matches('/'));
    let plain = !relative.as_os_str().is_empty() && relative.components().all(|c| matches!(c, Component::Normal(_)));
    plain.then(|| root.join(relative))
}

/// What kind of device this is, from what its browser says about itself.
fn device_name(agent: &str, says: Option<&str>) -> String {
    let known = ["iPhone", "iPad", "Android phone", "Android tablet", "Computer"];
    if let Some(name) = says.and_then(|s| known.iter().find(|k| k.replace(' ', "-").eq_ignore_ascii_case(s))) {
        return (*name).to_string();
    }
    let name = match () {
        _ if agent.contains("iPhone") => "iPhone",
        _ if agent.contains("iPad") => "iPad",
        _ if agent.contains("Android") && agent.contains("Mobile") => "Android phone",
        _ if agent.contains("Android") => "Android tablet",
        _ => "Computer",
    };
    name.to_string()
}

impl Shared {
    fn caller(&self, request: &Request) -> Caller {
        let Some(peer) = request.remote_addr().map(|a| a.ip()) else { return Caller::Nobody };
        // A page on the internet can point its own name at this computer; then it
        // is that name the browser asks for.
        let host = header(request, "Host").unwrap_or("");
        let host = host.rsplit_once(':').map_or(host, |(name, _)| name);
        if peer.is_loopback() {
            return if matches!(host, "localhost" | "127.0.0.1") { Caller::Local } else { Caller::Nobody };
        }
        let known = self.open.load(Relaxed) && in_local_network(peer) && host.parse::<Ipv4Addr>().is_ok();
        if known { Caller::Guest(peer) } else { Caller::Nobody }
    }

    fn answer(&self, mut request: Request) {
        let answer = self.respond(&mut request);
        let answer = answer.with_header(field("X-Content-Type-Options", "nosniff")).with_header(field("Referrer-Policy", "no-referrer")).with_header(field("Cross-Origin-Resource-Policy", "same-origin"));
        let _ = request.respond(answer);
    }

    fn respond(&self, request: &mut Request) -> Answer {
        let caller = self.caller(request);
        if caller == Caller::Nobody {
            return text(403, "text/plain; charset=utf-8", "This page is only for this computer and for devices the player has allowed.");
        }
        let url = request.url().to_string();
        let path = url.split(['?', '#']).next().unwrap_or("/").to_string();
        if let Some(rest) = path.strip_prefix("/api/") {
            return self.api(request, &caller, rest, &url);
        }
        if !matches!(request.method(), Method::Get | Method::Head) {
            return Response::from_data(Vec::new()).with_status_code(405);
        }
        if let Some(rest) = path.strip_prefix("/pack/") {
            return self.pack_file(request, rest);
        }
        let agent = header(request, "User-Agent").unwrap_or("");
        let handheld = ["iPhone", "iPad", "Android", "Mobile"].iter().any(|word| agent.contains(word));
        let name = match path.as_str() {
            "/" if handheld => "phone.html",
            "/" | "/full" => "index.html",
            "/phone" => "phone.html",
            other => other.trim_start_matches('/'),
        };
        match (self.files)(name) {
            Some((bytes, kind)) => {
                // these names change with their content
                let keep = if name.starts_with("assets/") { "public, max-age=31536000, immutable" } else { "no-cache" };
                Response::from_data(bytes).with_header(field("Content-Type", &kind)).with_header(field("Cache-Control", keep))
            }
            None => text(404, "text/plain", "Not found"),
        }
    }

    /// Map data. Phones keep it and only ask whether it has changed.
    fn pack_file(&self, request: &Request, name: &str) -> Answer {
        let Some(file) = inside(&self.pack, name) else { return text(400, "text/plain", "") };
        let Ok(about) = std::fs::metadata(&file) else { return text(404, "text/plain", "Not found") };
        let changed = about.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
        let tag = format!("\"{:x}-{:x}\"", about.len(), changed);
        if header(request, "If-None-Match") == Some(tag.as_str()) {
            return Response::from_data(Vec::new()).with_status_code(304).with_header(field("ETag", &tag));
        }
        match std::fs::read(&file) {
            Ok(bytes) => text(200, mime(name), bytes).with_header(field("ETag", &tag)),
            Err(_) => text(404, "text/plain", "Not found"),
        }
    }

    fn api(&self, request: &mut Request, caller: &Caller, what: &str, url: &str) -> Answer {
        let guest = match caller {
            Caller::Guest(ip) => Some(*ip),
            _ => None,
        };
        // Another page in the same browser may send, but never read, and never from here.
        if let (None, Some(origin)) = (guest, header(request, "Origin")) {
            let name = origin.strip_prefix("http://").and_then(|o| o.split(':').next());
            if !matches!(name, Some("localhost" | "127.0.0.1")) {
                return json_answer(403, &json!({"error": "Not from this page"}));
            }
        }
        if what == "hello" {
            return json_answer(200, &json!({ "version": self.version, "run": self.run, "guest": guest.is_some(), "known": guest.is_none() || self.has_key(request) }));
        }
        if what == "pair" && *request.method() == Method::Post {
            return self.pair(request);
        }
        if let Some(ip) = guest {
            if !self.has_key(request) {
                return json_answer(401, &json!({"error": "Scan the code in the app again"}));
            }
            self.note_device(ip, request, url);
        }
        let since = || {
            let same_run = query(url, "run") == Some(self.run.as_str());
            query(url, "since").and_then(|s| s.parse::<u64>().ok()).filter(|_| same_run).unwrap_or(0)
        };
        match what {
            // the whole picture, for a browser on this computer
            "live" => {
                let version = self.wait(since());
                let picture = self.host.picture();
                text(200, "application/json", format!("{{\"run\":\"{}\",\"version\":{version},\"snapshot\":{}}}", self.run, picture.text))
            }
            "lite" => {
                let since = since();
                self.wait(since);
                text(200, "application/json", self.changes(since))
            }
            "snapshot" => text(200, "application/json", self.host.picture().text.as_bytes().to_vec()),
            "cmd" if *request.method() == Method::Post => {
                let mut body = String::new();
                let _ = request.as_reader().take(1 << 20).read_to_string(&mut body);
                let parsed: Value = serde_json::from_str(&body).unwrap_or_default();
                let name = parsed.get("cmd").and_then(Value::as_str).unwrap_or("");
                if guest.is_some() && !GUEST_COMMANDS.contains(&name) {
                    return json_answer(403, &json!({"error": "Only the app itself can do that"}));
                }
                json_answer(200, &match self.host.command(name, parsed.get("args").cloned().unwrap_or_default()) {
                    Ok(value) => json!({ "ok": value }),
                    Err(error) => json!({ "error": error }),
                })
            }
            _ => json_answer(404, &json!({"error": "Unknown"})),
        }
    }

    fn has_key(&self, request: &Request) -> bool {
        header(request, "X-Key").is_some_and(|key| same(key, &self.key.lock().unwrap()))
    }

    /// The short code typed in: hands out the key.
    fn pair(&self, request: &mut Request) -> Answer {
        let mut body = String::new();
        let _ = request.as_reader().take(1024).read_to_string(&mut body);
        let given: String = serde_json::from_str::<Value>(&body).ok().and_then(|v| v.get("code")?.as_str().map(|s| s.chars().filter(char::is_ascii_digit).collect())).unwrap_or_default();
        let mut code = self.code.lock().unwrap();
        if same(&given, &code.0) {
            code.1 = 0;
            return json_answer(200, &json!({ "key": *self.key.lock().unwrap() }));
        }
        code.1 += 1;
        if code.1 >= WRONG_CODES {
            // somebody is guessing: a new code, shown in the app
            *code = (random(6, true), 0);
        }
        drop(code);
        std::thread::sleep(Duration::from_millis(600));
        json_answer(401, &json!({"error": "That is not the code shown in the app"}))
    }

    fn note_device(&self, ip: IpAddr, request: &Request, url: &str) {
        let name = device_name(header(request, "User-Agent").unwrap_or(""), query(url, "as"));
        let mut devices = self.devices.lock().unwrap();
        match devices.iter_mut().find(|d| d.ip == ip && d.name == name) {
            Some(known) => known.at = Instant::now(),
            None => {
                devices.insert(0, Seen { name, ip, at: Instant::now() });
                devices.truncate(12);
            }
        }
    }

    /// Waits for a newer picture than `since`. Returns the number of the latest.
    fn wait(&self, since: u64) -> u64 {
        let until = Instant::now() + PATIENCE;
        loop {
            let version = self.host.wait(since, Duration::from_secs(1));
            if version > since || Instant::now() >= until || self.stopping.load(Relaxed) {
                return version;
            }
        }
    }

    /// The sections that changed after picture number `since`.
    fn changes(&self, since: u64) -> String {
        let mut board = self.board.lock().unwrap();
        let picture = self.host.picture();
        if picture.version > board.version {
            let fresh = lite::sections(&picture.snapshot, picture.demo.clone());
            for (name, text) in fresh {
                match board.sections.iter_mut().find(|s| s.0 == name) {
                    Some(known) if known.2 == text => {}
                    Some(known) => (known.1, known.2) = (picture.version, text),
                    None => board.sections.push((name, picture.version, text)),
                }
            }
            board.version = picture.version;
        }
        let since = if since > board.version { 0 } else { since };
        let parts: Vec<String> = board.sections.iter().filter(|s| s.1 > since).map(|(name, _, text)| format!("\"{name}\":{text}")).collect();
        format!("{{\"run\":\"{}\",\"version\":{},\"set\":{{{}}}}}", self.run, board.version, parts.join(","))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_home_networks_from_the_rest() {
        let local = |ip: &str| in_local_network(ip.parse().unwrap());
        assert!(local("192.168.1.20") && local("10.0.0.3") && local("172.20.1.1") && local("127.0.0.1") && local("fe80::1") && local("::ffff:192.168.0.9"));
        assert!(!local("8.8.8.8") && !local("26.12.3.4") && !local("2001:db8::1") && !local("::ffff:8.8.8.8"));
        let of = |ip: &str, name: &str| likely(ip.parse().unwrap(), name, None);
        assert!(of("192.168.1.20", "Wi-Fi") > of("172.29.0.1", "vEthernet (WSL)"));
        assert!(of("10.0.0.3", "Ethernet") > of("192.168.56.1", "VirtualBox Host-Only"));
    }

    #[test]
    fn paths_stay_inside() {
        let root = Path::new("/data");
        assert_eq!(inside(root, "levels/a.webp"), Some(PathBuf::from("/data/levels/a.webp")));
        for bad in ["", "../secret", "levels/../../secret", "/etc/../x/..", "."] {
            assert_eq!(inside(root, bad), None, "{bad}");
        }
    }

    #[test]
    fn knows_devices_by_name() {
        assert_eq!(device_name("Mozilla/5.0 (iPhone; CPU iPhone OS 19_0 like Mac OS X)", None), "iPhone");
        assert_eq!(device_name("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)", Some("ipad")), "iPad");
        assert_eq!(device_name("Mozilla/5.0 (Linux; Android 15; Pixel 9) Mobile", None), "Android phone");
        assert_eq!(device_name("Mozilla/5.0 (Linux; Android 15; SM-X710)", Some("<script>")), "Android tablet");
    }

    #[test]
    fn random_keys_differ() {
        let (a, b) = (random(24, false), random(24, false));
        assert!(a != b && a.len() == 24 && a.chars().all(|c| c.is_ascii_alphanumeric()));
        assert!(random(6, true).chars().all(|c| c.is_ascii_digit()));
    }
}
