//! Development server. Shows the interface in a normal browser and can play
//! a simulated battle, so the app can be worked on and tested without the
//! game or the desktop shell. It is not part of the installed app.
//!
//!   ntl-dev [--data data] [--ui ui/dist] [--port 8777] [--game URL] [--phone]
//!           [--settings FILE] [--serve-sim LEVEL] [--sim-speed N]
//!
//! `--phone` also lets phones in the same network in, as the app does when the
//! user switches that on, and prints the address to open.
//!
//! `--serve-sim` plays the game itself on the next port up, so an instance
//! started with `--game http://127.0.0.1:8778` exercises the real HTTP path.

use ntl_engine::host::Host;
use ntl_engine::serve::{inside, mime, Doors};
use ntl_engine::sim::Sim;
use ntl_engine::Pack;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tiny_http::{Header, Response, Server};

fn given(name: &str) -> bool {
    std::env::args().any(|a| a == name)
}

fn arg(name: &str, default: &str) -> String {
    let args: Vec<String> = std::env::args().collect();
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned()).unwrap_or_else(|| default.to_string())
}

/// Answers like War Thunder's own page does during a battle.
fn play_the_game(pack: &Arc<Pack>, data: PathBuf, port: u16) {
    let level = pack.levels.iter().position(|l| l.id == arg("--serve-sim", "")).unwrap_or(0);
    let speed: f64 = arg("--sim-speed", "1").parse().unwrap_or(1.0);
    let sim = Arc::new(Mutex::new(Sim::new(pack.clone(), level, 0, pack.core.eras.len() - 1, 1, 11)));
    let stepping = sim.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_millis(100));
        let mut left = 0.1 * speed;
        while left > 0.0 {
            stepping.lock().unwrap().step(left.min(0.4));
            left -= 0.4;
        }
    });
    let server = Server::http(("127.0.0.1", port)).expect("the port for the game is free");
    println!("A simulated game answers at http://127.0.0.1:{port}");
    let picture = data.join("levels").join(format!("{}.webp", pack.levels[level].id));
    std::thread::spawn(move || {
        let json = Header::from_bytes("Content-Type", "application/json").unwrap();
        // the real one lets any page read it
        let anyone = Header::from_bytes("Access-Control-Allow-Origin", "*").unwrap();
        for request in server.incoming_requests() {
            let answer = if request.url().starts_with("/map.img") {
                Response::from_data(std::fs::read(&picture).unwrap_or_default())
            } else {
                match sim.lock().unwrap().page(request.url()) {
                    Some(text) => Response::from_data(text).with_header(json.clone()),
                    None => Response::from_data("{}").with_status_code(404),
                }
            };
            let _ = request.respond(answer.with_header(anyone.clone()));
        }
    });
}

fn main() {
    let data = PathBuf::from(arg("--data", "data"));
    let ui = PathBuf::from(arg("--ui", "ui/dist"));
    let port: u16 = arg("--port", "8777").parse().expect("a port number");
    let pack = Arc::new(Pack::load(&data).unwrap_or_else(|e| {
        eprintln!("Cannot load the data pack from {}: {e}", data.display());
        std::process::exit(1);
    }));
    if given("--serve-sim") {
        play_the_game(&pack, data.clone(), port + 1);
    }
    let host = Host::start(
        pack,
        given("--settings").then(|| PathBuf::from(arg("--settings", "settings.json"))),
        Some(std::env::temp_dir().join("ntl-recordings")),
        given("--game").then(|| arg("--game", "")),
        |_| {},
    );
    let files = Box::new(move |name: &str| Some((std::fs::read(inside(&ui, name)?).ok()?, mime(name).to_string())));
    let doors = Doors::new(host, files, data, "development", given("--key").then(|| arg("--key", "")));
    let port = doors.open(given("--phone"), Some(port)).expect("a free port");
    println!("Nuclear Thunder Live development server: http://127.0.0.1:{port}");
    if given("--phone") {
        let status = doors.status();
        for address in &status.addresses {
            println!("On a phone: http://{}:{port}/#k={}  ({}), or type in the code {}", address.ip, status.key, address.name, status.code);
        }
    }
    loop {
        std::thread::sleep(Duration::from_secs(3600));
    }
}
