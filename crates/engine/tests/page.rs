//! The page for browser tabs and phones: who gets in, and what they get.
#![cfg(feature = "serve")]

use ntl_engine::host::Host;
use ntl_engine::serve::{Around, Doors};
use ntl_engine::Pack;
use serde_json::{json, Value};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn app() -> (Doors, u16) {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let host = Host::start(Arc::new(Pack::load(&data).unwrap()), None, None, Some("http://127.0.0.1:9".into()), |_| {});
    host.command("demo_start", json!({ "level": "kamchatka", "speed": 8.0 })).unwrap();
    let files = Box::new(|name: &str| match name {
        "index.html" => Some((b"the app".to_vec(), "text/html".to_string())),
        "phone.html" => Some((b"for phones".to_vec(), "text/html".to_string())),
        _ => None,
    });
    let doors = Doors::new(host, files, data, "1.2.3", None, Around::default());
    let port = doors.open(true, Some(0)).unwrap();
    (doors, port)
}

struct Browser {
    base: String,
    headers: Vec<(&'static str, String)>,
}

impl Browser {
    fn new(ip: &str, port: u16) -> Browser {
        Browser { base: format!("http://{ip}:{port}"), headers: Vec::new() }
    }
    fn with(mut self, name: &'static str, value: &str) -> Browser {
        self.headers.push((name, value.to_string()));
        self
    }
    fn ask(&self, method: &str, path: &str, body: Option<Value>) -> (u16, String) {
        let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(25)).build();
        let mut request = agent.request(method, &format!("{}{path}", self.base));
        for (name, value) in &self.headers {
            request = request.set(name, value);
        }
        let answer = match body {
            Some(body) => request.send_string(&body.to_string()),
            None => request.call(),
        };
        match answer {
            Ok(r) => (r.status(), r.into_string().unwrap_or_default()),
            Err(ureq::Error::Status(status, r)) => (status, r.into_string().unwrap_or_default()),
            Err(e) => (0, e.to_string()),
        }
    }
    fn get(&self, path: &str) -> (u16, String) {
        self.ask("GET", path, None)
    }
    fn json(&self, path: &str) -> Value {
        let (status, text) = self.get(path);
        assert_eq!(status, 200, "{path}: {text}");
        serde_json::from_str(&text).unwrap()
    }
}

#[test]
fn a_tab_on_this_computer_gets_everything_and_other_sites_nothing() {
    let (doors, port) = app();
    let tab = Browser::new("127.0.0.1", port);
    assert_eq!(tab.get("/"), (200, "the app".into()));
    assert_eq!(tab.json("/api/hello")["guest"], false);
    assert_eq!(tab.get("/pack/manifest.json").0, 200);
    // ureq would tidy this path up before sending it
    use std::io::{Read, Write};
    let mut raw = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    raw.write_all(b"GET /pack/../Cargo.toml HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n").unwrap();
    let mut answer = String::new();
    raw.read_to_string(&mut answer).unwrap();
    assert!(answer.starts_with("HTTP/1.1 400"), "{answer}");
    let first = tab.json("/api/live");
    assert_eq!(first["snapshot"]["link"].as_str().map(str::is_empty), Some(false));
    let (run, version) = (first["run"].as_str().unwrap(), first["version"].as_u64().unwrap());
    let next = tab.json(&format!("/api/live?run={run}&since={version}"));
    assert!(next["version"].as_u64().unwrap() > version, "waits for the next picture");
    let (_, done) = tab.ask("POST", "/api/cmd", Some(json!({ "cmd": "set_settings", "args": { "strike_min_units": 9 } })));
    assert!(done.contains("\"strike_min_units\":9"), "{done}");

    // a page on the internet that points its own name here, or sends something here
    assert_eq!(Browser::new("127.0.0.1", port).with("Host", "evil.example").get("/api/live").0, 403);
    let foreign = Browser::new("127.0.0.1", port).with("Origin", "https://evil.example");
    assert_eq!(foreign.ask("POST", "/api/cmd", Some(json!({ "cmd": "reset_battle" }))).0, 403);
    doors.stop();
}

#[test]
fn a_phone_needs_the_key_and_gets_only_what_changed() {
    let (doors, port) = app();
    let status = doors.status();
    let Some(address) = status.addresses.first() else {
        eprintln!("no local network here: nothing to test");
        return;
    };
    let phone = |headers: &[(&'static str, &str)]| headers.iter().fold(Browser::new(&address.ip, port).with("User-Agent", "Mozilla/5.0 (iPhone; CPU iPhone OS 19_0 like Mac OS X) Mobile"), |b, (n, v)| b.with(n, v));

    assert_eq!(phone(&[]).get("/"), (200, "for phones".into()));
    assert_eq!(phone(&[]).get("/full"), (200, "the app".into()));
    let hello = phone(&[]).json("/api/hello");
    assert_eq!((hello["guest"].as_bool(), hello["known"].as_bool()), (Some(true), Some(false)));
    for path in ["/api/lite", "/api/live", "/api/snapshot"] {
        assert_eq!(phone(&[]).get(path).0, 401, "{path}");
        assert_eq!(phone(&[("X-Key", "wrong")]).get(path).0, 401, "{path}");
    }
    // the short code gives the key
    assert_eq!(phone(&[]).ask("POST", "/api/pair", Some(json!({ "code": "12" }))).0, 401);
    let (code, answer) = phone(&[]).ask("POST", "/api/pair", Some(json!({ "code": format!("{} {}", &status.code[..3], &status.code[3..]) })));
    assert_eq!(code, 200, "{answer}");
    let key = serde_json::from_str::<Value>(&answer).unwrap()["key"].as_str().unwrap().to_string();
    assert_eq!(key, status.key);
    let phone = phone(&[("X-Key", &key)]);

    std::thread::sleep(Duration::from_secs(3)); // let the demo battle get going
    let first = phone.json("/api/lite?as=iPhone");
    let all = first["set"].as_object().unwrap();
    assert!(all.len() >= 14 && all["now"]["link"] == "battle", "{:?}", all.keys());
    let (run, mut version) = (first["run"].as_str().unwrap().to_string(), first["version"].as_u64().unwrap());
    let (mut sizes, mut sections) = (Vec::new(), Vec::new());
    for _ in 0..8 {
        let (_, text) = phone.get(&format!("/api/lite?run={run}&since={version}"));
        let next: Value = serde_json::from_str(&text).unwrap();
        version = next["version"].as_u64().unwrap();
        sizes.push(text.len());
        sections.push(next["set"].as_object().unwrap().len());
    }
    println!("first {} bytes, then {sizes:?} bytes with {sections:?} sections", first.to_string().len());
    assert!(sizes.iter().sum::<usize>() / sizes.len() < 9000, "small enough for a phone: {sizes:?}");
    // an app that was started anew sends everything again
    assert!(phone.json(&format!("/api/lite?run=other&since={version}"))["set"].as_object().unwrap().len() >= 14);

    // it may mark targets and nothing else
    assert_eq!(phone.ask("POST", "/api/cmd", Some(json!({ "cmd": "mark", "args": { "site": 3, "destroyed": true } }))), (200, "{\"ok\":null}".into()));
    for cmd in ["set_settings", "reset_battle", "record", "demo_stop"] {
        assert_eq!(phone.ask("POST", "/api/cmd", Some(json!({ "cmd": cmd, "args": {} }))).0, 403, "{cmd}");
    }
    let devices = doors.status().devices;
    assert!(devices.iter().any(|d| d.name == "iPhone" && d.here), "{devices:?}");

    // guessing changes the code
    for _ in 0..8 {
        Browser::new(&address.ip, port).ask("POST", "/api/pair", Some(json!({ "code": "000000" })));
    }
    assert_ne!(doors.status().code, status.code);
    let new_code = Some(json!({ "code": doors.status().code }));
    assert_eq!(Browser::new(&address.ip, port).ask("POST", "/api/pair", new_code).0, 429, "and nobody gets in for a while");
    // forgotten devices have to connect again
    assert_ne!(doors.forget_devices(), key);
    assert_eq!(phone.get("/api/lite").0, 401);

    // switched off: nobody answers any more, but this computer's tab goes on
    doors.close_to_network();
    assert_eq!(phone.get("/").0, 0);
    let tab = Browser::new("127.0.0.1", doors.port().unwrap());
    assert_eq!(tab.get("/").0, 200);
    let from = Instant::now();
    doors.stop();
    assert!(from.elapsed() < Duration::from_secs(2));
    assert_eq!(tab.get("/").0, 0);
}
