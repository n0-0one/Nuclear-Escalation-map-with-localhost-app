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
use crate::http::{Answer, Request, Server};
use crate::lite;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream, UdpSocket};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Next to the game's own 8111, or one of the seven after it if it is taken. The
/// others are for computers where Windows keeps a whole block of ports for its
/// virtual machines, and these happen to be in it.
pub const PORT: u16 = 8112;
pub const PORTS: [(u16, u16); 2] = [(PORT, 8119), (18112, 18115)];

pub fn ports() -> impl Iterator<Item = u16> {
    PORTS.into_iter().flat_map(|(first, last)| first..=last)
}
/// A question without news is answered after this long, so that no router cuts it off.
const PATIENCE: Duration = Duration::from_secs(20);
/// Still there if it asked within this time.
const PRESENT: Duration = Duration::from_secs(28);
/// Wrong codes before the code is changed and nobody may try for a minute.
const WRONG_CODES: u32 = 8;
const BREAK: Duration = Duration::from_secs(60);
/// What another device may ask the engine to do.
const GUEST_COMMANDS: [&str; 2] = ["mark", "capture"];

pub type Files = Box<dyn Fn(&str) -> Option<(Vec<u8>, String)> + Send + Sync>;

/// One way to reach this computer.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Address {
    pub ip: String,
    /// The network adapter's name, to tell several apart.
    pub name: String,
    /// What to open on the phone, key included.
    pub url: String,
    /// The same as a QR code: its width in squares, and the dark ones as an SVG path.
    pub qr: (i32, String),
}

/// What stays the same when the app is started again: the phone that was
/// connected yesterday finds the app again without another scan.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Memory {
    pub key: String,
    pub open: bool,
    pub port: u16,
}

/// What the program around the page takes care of.
pub struct Around {
    /// Called before other devices are let in, for example to ask Windows'
    /// firewall. Returns what may still keep them out.
    pub prepare: Box<dyn Fn() -> Option<String> + Send + Sync>,
    pub remember: Box<dyn Fn(&Memory) + Send + Sync>,
    /// Commands of the interface that neither the engine nor this page knows.
    pub more: Box<dyn Fn(&str, &Value) -> Option<Result<Value, String>> + Send + Sync>,
}

impl Default for Around {
    fn default() -> Around {
        Around { prepare: Box::new(|| None), remember: Box::new(|_| {}), more: Box::new(|_, _| None) }
    }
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
    /// What may keep other devices out.
    pub hint: Option<String>,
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
    key: Mutex<String>,
    code: Mutex<(String, u32)>,
    /// Somebody was guessing codes: no more of that until then.
    break_until: Mutex<Option<Instant>>,
    devices: Mutex<Vec<Seen>>,
    board: Mutex<Board>,
    /// When a page last asked for something.
    asked: Mutex<Instant>,
    around: Around,
    hint: Mutex<Option<String>>,
    /// The open port, and whether it is open to the network.
    listening: Mutex<Option<(Server, bool)>>,
}

/// The page and everybody it lets in.
#[derive(Clone)]
pub struct Doors(Arc<Shared>);

/// Random letters and digits, drawn by the operating system.
pub fn random(length: usize, digits_only: bool) -> String {
    let alphabet: &[u8] = if digits_only { b"0123456789" } else { b"abcdefghijkmnpqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789" };
    // without a source of chance there must be no key at all, rather than one that can be guessed
    (0..length).map(|_| alphabet[(getrandom::u64().expect("the system draws random numbers") % alphabet.len() as u64) as usize] as char).collect()
}

impl Doors {
    /// `files` hands out the interface, `pack` is the folder with the map data.
    pub fn new(host: Host, files: Files, pack: PathBuf, version: &str, key: Option<String>, around: Around) -> Doors {
        let key = key.filter(|k| k.len() >= 16).unwrap_or_else(|| random(24, false));
        Doors(Arc::new(Shared {
            host,
            files,
            pack,
            version: version.to_string(),
            run: random(8, false),
            open: AtomicBool::new(false),
            stopping: AtomicBool::new(false),
            key: Mutex::new(key),
            code: Mutex::new((random(6, true), 0)),
            break_until: Mutex::new(None),
            devices: Mutex::new(Vec::new()),
            board: Mutex::new(Board::default()),
            asked: Mutex::new(Instant::now()),
            around,
            hint: Mutex::new(None),
            listening: Mutex::new(None),
        }))
    }

    /// Everything the interface can ask for.
    pub fn command(&self, name: &str, args: Value) -> Result<Value, String> {
        if let Some(done) = self.share(name).or_else(|| (self.0.around.more)(name, &args)) {
            return done;
        }
        self.0.host.command(name, args)
    }

    fn share(&self, name: &str) -> Option<Result<Value, String>> {
        match name {
            "share_status" => {}
            "share_open" => {
                *self.0.hint.lock().unwrap() = (self.0.around.prepare)();
                if let Err(problem) = self.open(true, None) {
                    // a tab on this computer may still have been using the old port
                    self.0.open.store(false, Relaxed);
                    let _ = self.open(false, None);
                    return Some(Err(problem));
                }
                self.remember();
            }
            "share_close" => {
                self.close_to_network();
                self.remember();
            }
            "share_forget" => {
                self.forget_devices();
                self.remember();
            }
            _ => return None,
        }
        Some(Ok(json!(self.status())))
    }

    fn remember(&self) {
        let shared = &self.0;
        let memory = Memory { key: shared.key.lock().unwrap().clone(), open: shared.open.load(Relaxed), port: self.port().unwrap_or(0) };
        (shared.around.remember)(&memory);
    }

    /// Opens the page for this computer only, or for the whole local network.
    /// Returns the port.
    pub fn open(&self, to_network: bool, wish: Option<u16>) -> Result<u16, String> {
        let mut listening = self.0.listening.lock().unwrap();
        let before = listening.as_ref().map(|(server, network)| (server.port(), *network));
        if to_network {
            self.0.open.store(true, Relaxed);
        }
        if let Some((port, true)) = before {
            return Ok(port); // already open that wide; `open` decides who gets in
        }
        if let (Some((port, _)), false) = (before, to_network) {
            return Ok(port);
        }
        if let Some((server, _)) = listening.take() {
            server.close();
            std::thread::sleep(Duration::from_millis(60));
        }
        let wished = wish.or(before.map(|b| b.0));
        let ports = wished.into_iter().chain(ports());
        let ip = if to_network { Ipv4Addr::UNSPECIFIED } else { Ipv4Addr::LOCALHOST };
        for port in ports {
            // Windows lets a second program share a port that somebody listens on.
            if TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, port)), Duration::from_millis(150)).is_ok() {
                continue;
            }
            let doors = self.clone();
            let Ok(server) = Server::start(ip, port, Arc::new(move |request: &Request| doors.answer(request))) else { continue };
            let port = server.port();
            *listening = Some((server, to_network));
            return Ok(port);
        }
        Err("No free port was found for the page.".into())
    }

    /// Nobody from the network gets in any more; this computer still does.
    pub fn close_to_network(&self) {
        self.0.open.store(false, Relaxed);
        self.0.devices.lock().unwrap().clear();
        let mut listening = self.0.listening.lock().unwrap();
        if let Some((server, _)) = listening.take_if(|l| l.1) {
            let port = server.port();
            server.close();
            drop(listening);
            std::thread::sleep(Duration::from_millis(60));
            let _ = self.open(false, Some(port));
        }
    }

    pub fn stop(&self) {
        self.0.stopping.store(true, Relaxed);
        if let Some((server, _)) = self.0.listening.lock().unwrap().take() {
            server.close();
        }
    }

    /// A new key and code: every phone has to be connected again.
    pub fn forget_devices(&self) -> String {
        let key = random(24, false);
        *self.0.key.lock().unwrap() = key.clone();
        *self.0.code.lock().unwrap() = (random(6, true), 0);
        self.0.devices.lock().unwrap().clear();
        key
    }

    /// How long no page has asked for anything.
    pub fn quiet_for(&self) -> Duration {
        self.0.asked.lock().unwrap().elapsed()
    }

    pub fn port(&self) -> Option<u16> {
        self.0.listening.lock().unwrap().as_ref().map(|l| l.0.port())
    }

    pub fn status(&self) -> Status {
        let shared = &self.0;
        let open = shared.open.load(Relaxed);
        let (port, key) = (self.port().unwrap_or(PORT), shared.key.lock().unwrap().clone());
        let devices = shared.devices.lock().unwrap().iter().map(|d| Device { name: d.name.clone(), ip: d.ip.to_string(), here: d.at.elapsed() < PRESENT }).collect();
        Status {
            open,
            port,
            code: shared.code.lock().unwrap().0.clone(),
            addresses: if open { addresses(port, &key) } else { Vec::new() },
            key,
            devices,
            hint: shared.hint.lock().unwrap().clone().filter(|_| open),
        }
    }
}

/// The dark squares of a QR code as one SVG path.
fn qr(text: &str) -> (i32, String) {
    use qrcodegen::{QrCode, QrCodeEcc};
    let Ok(code) = QrCode::encode_text(text, QrCodeEcc::Medium) else { return (0, String::new()) };
    let mut path = String::new();
    for y in 0..code.size() {
        let mut x = 0;
        while x < code.size() {
            let from = x;
            while x < code.size() && code.get_module(x, y) {
                x += 1;
            }
            if x > from {
                path.push_str(&format!("M{from} {y}h{w}v1h-{w}z", w = x - from));
            } else {
                x += 1;
            }
        }
    }
    (code.size(), path)
}

/// Addresses other devices can reach this computer at, the likeliest first.
fn addresses(port: u16, key: &str) -> Vec<Address> {
    // the one the way out of the network leads through; nothing is sent
    let main = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok().and_then(|socket| {
        socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
        Some(socket.local_addr().ok()?.ip())
    });
    let mut found: Vec<(i32, Ipv4Addr, String)> = Vec::new();
    for adapter in if_addrs::get_if_addrs().unwrap_or_default() {
        let if_addrs::IfAddr::V4(own) = &adapter.addr else { continue };
        let ip = own.ip;
        if !in_local_network(IpAddr::V4(ip)) || ip.is_loopback() || ip.is_link_local() {
            continue;
        }
        // a network with nobody else in it: a tunnel
        let alone = own.netmask == Ipv4Addr::BROADCAST;
        found.push((likely(ip, &adapter.name, main) - if alone { 100 } else { 0 }, ip, adapter.name.clone()));
    }
    found.sort_by(|a, b| b.0.cmp(&a.0));
    let mut out: Vec<Address> = Vec::new();
    for (_, ip, name) in found {
        let ip = ip.to_string();
        if out.iter().all(|a| a.ip != ip) {
            let url = format!("http://{ip}:{port}/#k={key}");
            out.push(Address { qr: qr(&url), ip, name, url });
        }
    }
    out
}

/// Home networks are mostly 192.168.*; virtual machines and VPNs have adapters of
/// their own that no phone can reach.
fn likely(ip: Ipv4Addr, adapter: &str, main: Option<IpAddr>) -> i32 {
    let name = adapter.to_lowercase();
    let made_up = [
        "virtual", "vethernet", "vmware", "vbox", "docker", "podman", "wsl", "hyper-v", "br-", "veth", "virbr", "loopback", "bluetooth", "tailscale", "zerotier", "radmin", "hamachi",
        "tun", "tap", "vpn", "wireguard", "wg", "ppp", "nord", "proton", "mullvad", "surfshark", "windscribe", "warp",
    ];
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

/// Compares without telling by the time it takes how much was right.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |diff, (x, y)| diff | (x ^ y)) == 0
}

fn text(status: u16, kind: &str, body: impl Into<Vec<u8>>) -> Answer {
    Answer::new(status, body).with("Content-Type", kind).with("Cache-Control", "no-cache")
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

impl Doors {
    fn caller(&self, request: &Request) -> Caller {
        let peer = request.peer;
        // A page on the internet can point its own name at this computer; then it
        // is that name the browser asks for.
        let host = request.header("Host").unwrap_or("");
        let host = host.rsplit_once(':').map_or(host, |(name, _)| name);
        if peer.is_loopback() {
            return if matches!(host, "localhost" | "127.0.0.1") { Caller::Local } else { Caller::Nobody };
        }
        let known = self.0.open.load(Relaxed) && in_local_network(peer) && host.parse::<Ipv4Addr>().is_ok();
        if known { Caller::Guest(peer) } else { Caller::Nobody }
    }

    fn answer(&self, request: &Request) -> Answer {
        self.respond(request).with("X-Content-Type-Options", "nosniff").with("Referrer-Policy", "no-referrer").with("Cross-Origin-Resource-Policy", "same-origin")
    }

    fn respond(&self, request: &Request) -> Answer {
        let caller = self.caller(request);
        if caller == Caller::Nobody {
            return text(403, "text/plain; charset=utf-8", "This page is only for this computer and for devices the player has allowed.");
        }
        let path = request.path();
        if let Some(rest) = path.strip_prefix("/api/") {
            return self.api(request, &caller, rest);
        }
        if !matches!(request.method.as_str(), "GET" | "HEAD") {
            return Answer::new(405, "");
        }
        if let Some(rest) = path.strip_prefix("/pack/") {
            return self.pack_file(request, rest);
        }
        let agent = request.header("User-Agent").unwrap_or("");
        let handheld = ["iPhone", "iPad", "Android", "Mobile"].iter().any(|word| agent.contains(word));
        let name = match path {
            "/" if handheld => "phone.html",
            "/" | "/full" => "index.html",
            "/phone" => "phone.html",
            other => other.trim_start_matches('/'),
        };
        match (self.0.files)(name) {
            Some((bytes, kind)) => {
                // these names change with their content
                let keep = if name.starts_with("assets/") { "public, max-age=31536000, immutable" } else { "no-cache" };
                let answer = Answer::new(200, bytes).with("Content-Type", kind.as_str()).with("Cache-Control", keep);
                if kind.starts_with("text/html") {
                    answer.with("Content-Security-Policy", "default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; media-src 'self' data:; frame-ancestors 'none'")
                } else {
                    answer
                }
            }
            None => text(404, "text/plain", "Not found"),
        }
    }

    /// Map data. Phones keep it and only ask whether it has changed.
    fn pack_file(&self, request: &Request, name: &str) -> Answer {
        let Some(file) = inside(&self.0.pack, name) else { return text(400, "text/plain", "") };
        let Ok(about) = std::fs::metadata(&file) else { return text(404, "text/plain", "Not found") };
        let changed = about.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
        let tag = format!("\"{:x}-{:x}\"", about.len(), changed);
        if request.header("If-None-Match") == Some(tag.as_str()) {
            return Answer::new(304, "").with("ETag", tag);
        }
        match std::fs::read(&file) {
            Ok(bytes) => text(200, mime(name), bytes).with("ETag", tag),
            Err(_) => text(404, "text/plain", "Not found"),
        }
    }

    fn api(&self, request: &Request, caller: &Caller, what: &str) -> Answer {
        let sent = request.method == "POST";
        let guest = match caller {
            Caller::Guest(ip) => Some(*ip),
            _ => None,
        };
        // Another page in the same browser may send, but never read, and never from here.
        if let (None, Some(origin)) = (guest, request.header("Origin")) {
            let name = origin.strip_prefix("http://").and_then(|o| o.split(':').next());
            if !matches!(name, Some("localhost" | "127.0.0.1")) {
                return json_answer(403, &json!({"error": "Not from this page"}));
            }
        }
        if what == "hello" {
            return json_answer(200, &json!({ "version": self.0.version, "run": self.0.run, "guest": guest.is_some(), "known": guest.is_none() || self.has_key(request) }));
        }
        if what == "pair" && sent {
            return self.pair(request);
        }
        if let Some(ip) = guest {
            if !self.has_key(request) {
                return json_answer(401, &json!({"error": "Scan the code in the app again"}));
            }
            self.note_device(ip, request);
        }
        *self.0.asked.lock().unwrap() = Instant::now();
        let since = || {
            let same_run = request.query("run") == Some(self.0.run.as_str());
            request.query("since").and_then(|s| s.parse::<u64>().ok()).filter(|_| same_run).unwrap_or(0)
        };
        match what {
            // the whole picture, for a browser on this computer
            "live" => {
                let version = self.wait(since());
                let picture = self.0.host.picture();
                text(200, "application/json", format!("{{\"run\":\"{}\",\"version\":{version},\"snapshot\":{}}}", self.0.run, picture.text))
            }
            "lite" => {
                let since = since();
                self.wait(since);
                text(200, "application/json", self.changes(since))
            }
            "snapshot" => text(200, "application/json", self.0.host.picture().text.as_bytes().to_vec()),
            "cmd" if sent => {
                let parsed: Value = serde_json::from_slice(&request.body).unwrap_or_default();
                let name = parsed.get("cmd").and_then(Value::as_str).unwrap_or("");
                if guest.is_some() && !GUEST_COMMANDS.contains(&name) {
                    return json_answer(403, &json!({"error": "Only the app itself can do that"}));
                }
                json_answer(200, &match self.command(name, parsed.get("args").cloned().unwrap_or_default()) {
                    Ok(value) => json!({ "ok": value }),
                    Err(error) => json!({ "error": error }),
                })
            }
            _ => json_answer(404, &json!({"error": "Unknown"})),
        }
    }

    fn has_key(&self, request: &Request) -> bool {
        request.header("X-Key").is_some_and(|key| same(key, &self.0.key.lock().unwrap()))
    }

    /// The short code typed in: hands out the key.
    fn pair(&self, request: &Request) -> Answer {
        let given: String = serde_json::from_slice::<Value>(&request.body).ok().and_then(|v| v.get("code")?.as_str().map(|s| s.chars().filter(char::is_ascii_digit).collect())).unwrap_or_default();
        if self.0.break_until.lock().unwrap().is_some_and(|until| Instant::now() < until) {
            return json_answer(429, &json!({"error": "Too many wrong codes. Wait a minute, then type in the new code from the app."}));
        }
        let mut code = self.0.code.lock().unwrap();
        if same(&given, &code.0) {
            code.1 = 0;
            return json_answer(200, &json!({ "key": *self.0.key.lock().unwrap() }));
        }
        code.1 += 1;
        if code.1 >= WRONG_CODES {
            // somebody is guessing: a new code, shown in the app
            *code = (random(6, true), 0);
            *self.0.break_until.lock().unwrap() = Some(Instant::now() + BREAK);
        }
        drop(code);
        std::thread::sleep(Duration::from_millis(600));
        json_answer(401, &json!({"error": "That is not the code shown in the app"}))
    }

    fn note_device(&self, ip: IpAddr, request: &Request) {
        let name = device_name(request.header("User-Agent").unwrap_or(""), request.query("as"));
        let mut devices = self.0.devices.lock().unwrap();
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
            let version = self.0.host.wait(since, Duration::from_secs(1));
            if version > since || Instant::now() >= until || self.0.stopping.load(Relaxed) {
                return version;
            }
        }
    }

    /// The sections that changed after picture number `since`.
    fn changes(&self, since: u64) -> String {
        let mut board = self.0.board.lock().unwrap();
        let picture = self.0.host.picture();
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
        format!("{{\"run\":\"{}\",\"version\":{},\"set\":{{{}}}}}", self.0.run, board.version, parts.join(","))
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
        // with a VPN switched on everything goes out through that, but no phone comes in there
        let vpn: Ipv4Addr = "10.5.0.2".parse().unwrap();
        assert!(of("192.168.1.20", "WLAN") > likely(vpn, "NordLynx", Some(IpAddr::V4(vpn))));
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
    fn a_qr_code_is_a_square_of_squares() {
        let (size, path) = qr("http://192.168.1.20:8112/#k=abcdefghijkmnpqrstuvwxyz");
        assert!((21..60).contains(&size) && path.starts_with("M0 0h7v1h-7z"), "{size} {path}");
    }

    #[test]
    fn random_keys_differ() {
        let (a, b) = (random(24, false), random(24, false));
        assert!(a != b && a.len() == 24 && a.chars().all(|c| c.is_ascii_alphanumeric()));
        assert!(random(6, true).chars().all(|c| c.is_ascii_digit()));
    }
}
