//! A player presses "report a problem": what is in the file, and that the same
//! battle can be played back from it.
#![cfg(feature = "serve")]

use ntl_engine::host::Host;
use ntl_engine::http::{Answer, Request, Server};
use ntl_engine::report::Reporter;
use ntl_engine::sim::Sim;
use ntl_engine::tape::Tape;
use ntl_engine::{Engine, Pack};
use serde_json::{json, Value};
use std::net::Ipv4Addr;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[test]
fn a_report_brings_the_battle_along() {
    let pack = Arc::new(Pack::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")).unwrap());
    // a game that is ten minutes into a battle
    let sim = Arc::new(Mutex::new(Sim::new(pack.clone(), 1, 0, 5, 2, 8)));
    while sim.lock().unwrap().t < 600.0 {
        sim.lock().unwrap().step(1.0);
    }
    let (playing, stage) = (sim.clone(), sim.clone());
    let game = Server::start(Ipv4Addr::LOCALHOST, 0, Arc::new(move |r: &Request| Answer::new(200, playing.lock().unwrap().page(&r.url).unwrap_or_default()))).unwrap();
    std::thread::spawn(move || {
        for _ in 0..80 {
            std::thread::sleep(Duration::from_millis(100));
            stage.lock().unwrap().step(0.1);
        }
    });
    let host = Host::start(pack.clone(), None, None, Some(format!("http://127.0.0.1:{}", game.port())), |_| {});
    std::thread::sleep(Duration::from_secs(7));
    let folder = std::env::temp_dir().join(format!("ntl-report-test-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("problems.log"), "2026-12-31 something happened in /home/jan/.cache\n").unwrap();
    let reporter = Reporter {
        host: host.clone(),
        folders: vec![folder.join("problems.log/not-a-folder"), folder.clone()],
        about: Box::new(|| json!({ "version": "9.9.9" })),
        files: vec![folder.join("problems.log"), folder.join("missing.log")],
        home: Some("/home/jan".into()),
    };
    let told = json!({ "kind": "map", "text": "The map is wrong", "pictures": [{ "name": "a.png", "data": "iVBORw0KGgo=" }, { "name": "evil.html", "data": "PGh0bWw+" }] });
    let done = reporter.command("report_save", &told).unwrap().unwrap();
    assert_eq!(done["files"], json!(["report.json", "battle.jsonl", "problems.log", "picture-1.png"]), "{done}");
    assert!(reporter.command("something_else", &told).is_none());

    // on the other side: everything needed is in there
    let path = Path::new(done["path"].as_str().unwrap());
    let mut zip = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
    let about: Value = serde_json::from_reader(zip.by_name("report.json").unwrap()).unwrap();
    assert_eq!((about["what_happened"].as_str(), about["app"]["version"].as_str()), (Some("The map is wrong"), Some("9.9.9")));
    assert_eq!(about["battle"]["battle"]["level"], pack.levels[1].id.as_str());
    let mut noticed = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("problems.log").unwrap(), &mut noticed).unwrap();
    assert_eq!(noticed, "2026-12-31 something happened in ~/.cache\n", "without the user's name");
    let mut tape = Tape::open(path).unwrap();
    let mut engine = Engine::new(pack.clone());
    while let Some((t, frame)) = tape.next(f64::INFINITY) {
        engine.ingest(&frame, t);
    }
    let world = engine.world().expect("the battle is recognised from the report");
    assert_eq!((world.level, world.my_team, world.era), (1, 2, 5));
    println!("report: {} bytes, {:?} s of battle", done["bytes"], tape.span());
    host.stop();
    std::fs::remove_dir_all(folder).unwrap();
}
