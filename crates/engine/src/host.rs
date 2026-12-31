//! Runs the engine: polls the game (or the built-in demo battle) on a
//! background thread and publishes snapshots. The desktop app and the
//! development server are both thin wrappers around this.

use crate::blackbox::BlackBox;
use crate::engine::{Engine, Settings};
use crate::keep::Kept;
use crate::link::Link;
use crate::pack::Pack;
use crate::sim::Sim;
use crate::tape::Tape;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Deserialize)]
struct DemoArgs {
    level: String,
    #[serde(default)]
    variant: Option<String>,
    #[serde(default)]
    era: Option<String>,
    #[serde(default = "team_one")]
    team: u8,
    #[serde(default = "speed_one")]
    speed: f64,
}
fn team_one() -> u8 {
    1
}
fn speed_one() -> f64 {
    1.0
}

#[derive(Debug, Deserialize)]
struct MarkArgs {
    site: u16,
    #[serde(default)]
    slot: Option<u16>,
    /// true = destroyed, false = alive, absent = forget the manual mark.
    #[serde(default)]
    destroyed: Option<bool>,
}

/// What is shown instead of the game.
enum Stage {
    Sim(Box<Sim>),
    /// A recorded battle, and where on it we are.
    Tape(Tape, f64),
}

struct Demo {
    stage: Stage,
    speed: f64,
    last_hud: i64,
}

struct Recorder {
    file: std::fs::File,
    path: PathBuf,
    bytes: u64,
    last_objects: f64,
}

/// The latest state of the battle, for everybody who shows it.
pub struct Picture {
    /// Goes up with every new one.
    pub version: u64,
    pub snapshot: crate::engine::Snapshot,
    pub demo: Option<Value>,
    /// All of it as JSON.
    pub text: String,
}

struct Inner {
    engine: Engine,
    demo: Option<Demo>,
    latest: Arc<Picture>,
    settings_path: Option<PathBuf>,
    record_dir: Option<PathBuf>,
    recorder: Option<Recorder>,
    game_base: Option<String>,
    /// When the battle was last written down.
    kept_at: f64,
    black_box: BlackBox,
}

impl Inner {
    /// Where the current battle is kept in case the app is closed.
    fn battle_path(&self) -> Option<PathBuf> {
        self.settings_path.as_ref().map(|path| path.with_file_name("battle.json"))
    }

    fn keep_battle(&self) {
        let kept = if self.demo.is_none() { self.engine.keepsake() } else { None };
        if let (Some(kept), Some(path)) = (kept, self.battle_path()) {
            let _ = std::fs::create_dir_all(path.parent().unwrap_or(&path));
            let _ = kept.write(&path);
        }
    }

    fn save_settings(&self) {
        if let Some(path) = &self.settings_path {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(path, serde_json::to_vec_pretty(self.engine.settings()).unwrap_or_default());
        }
    }
}

/// The engine's snapshot plus what only the host knows.
#[derive(Serialize)]
struct Published<'a> {
    #[serde(flatten)]
    snapshot: &'a crate::engine::Snapshot,
    demo: Option<DemoState>,
    recording: Option<String>,
}

#[derive(Serialize)]
struct DemoState {
    speed: f64,
    t: f64,
}

#[derive(Clone)]
pub struct Host {
    inner: Arc<Mutex<Inner>>,
    /// Number of the latest picture; tells those who wait for a new one.
    published: Arc<(Mutex<u64>, Condvar)>,
    /// The connection to the game has a lock of its own: a page can take the
    /// game a second to answer, and the interface must never wait for that.
    /// Take it before `inner` or without it, never while holding `inner`.
    link: Arc<Mutex<Link>>,
    stop: Arc<AtomicBool>,
}

const RECORD_LIMIT: u64 = 150 * 1024 * 1024;

impl Host {
    /// `settings_path`: where settings are remembered. `record_dir`: where
    /// "record this battle" files go. `game_base` overrides the game address
    /// (tests and development only).
    pub fn start(
        pack: Arc<Pack>,
        settings_path: Option<PathBuf>,
        record_dir: Option<PathBuf>,
        game_base: Option<String>,
        on_snapshot: impl Fn(&str) + Send + 'static,
    ) -> Host {
        let mut engine = Engine::new(pack);
        if let Some(path) = &settings_path {
            if let Ok(bytes) = std::fs::read(path) {
                if let Ok(settings) = serde_json::from_slice::<Settings>(&bytes) {
                    engine.set_settings(settings);
                }
            }
            engine.expect(Kept::read(&path.with_file_name("battle.json")));
        }
        let link = game_base.as_deref().map_or_else(Link::new, Link::with_base);
        let snapshot = engine.snapshot();
        let text = serde_json::to_string(&Published { snapshot: &snapshot, demo: None, recording: None }).unwrap_or_default();
        let latest = Arc::new(Picture { version: 1, snapshot, demo: None, text });
        let host = Host {
            inner: Arc::new(Mutex::new(Inner {
                engine,
                demo: None,
                latest,
                settings_path,
                record_dir,
                recorder: None,
                game_base,
                kept_at: 0.0,
                black_box: BlackBox::default(),
            })),
            published: Arc::new((Mutex::new(1), Condvar::new())),
            link: Arc::new(Mutex::new(link)),
            stop: Arc::new(AtomicBool::new(false)),
        };
        let worker = host.clone();
        std::thread::Builder::new()
            .name("ntl-poll".into())
            .spawn(move || worker.run(on_snapshot))
            .expect("poll thread starts");
        host
    }

    fn run(&self, on_snapshot: impl Fn(&str)) {
        let started = Instant::now();
        let mut last_tick = Instant::now();
        while !self.stop.load(Ordering::Relaxed) {
            let now = started.elapsed().as_secs_f64();
            let dt = last_tick.elapsed().as_secs_f64().min(2.0);
            last_tick = Instant::now();
            // Ask the game first, without holding up the interface.
            let (in_demo, record) = {
                let inner = self.inner.lock().unwrap();
                let due = inner.recorder.as_ref().is_some_and(|r| r.due(now));
                (inner.demo.is_some(), due)
            };
            let polled = (!in_demo).then(|| {
                let mut link = self.link.lock().unwrap();
                let (frame, seen) = link.poll();
                let pages = if record { Recorder::read(&link) } else { Vec::new() };
                (frame, seen, pages)
            });
            let (picture, pause) = {
                let mut guard = self.inner.lock().unwrap();
                let inner = &mut *guard;
                // On a tape the time is the tape's.
                let mut moment = now;
                let frame = match &mut inner.demo {
                    Some(Demo { stage: Stage::Tape(tape, t), speed, .. }) => {
                        *t += dt * *speed;
                        moment = *t;
                        let mut last = None;
                        while let Some((at, frame)) = tape.next(*t) {
                            if let Some((at, frame)) = last.replace((at, frame)) {
                                inner.engine.ingest(&frame, at);
                            }
                        }
                        match last {
                            Some((at, frame)) => {
                                moment = at;
                                frame
                            }
                            None => crate::telemetry::Frame { reachable: true, ..Default::default() },
                        }
                    }
                    Some(Demo { stage: Stage::Sim(sim), speed, last_hud }) => {
                        // Advance in small steps so fast-forward stays stable.
                        let mut remaining = dt * *speed;
                        while remaining > 0.0 {
                            let step = remaining.min(0.4);
                            sim.step(step);
                            remaining -= step;
                        }
                        let frame = sim.frame(*last_hud);
                        *last_hud = sim.last_hud_id();
                        frame
                    }
                    // The demo was stopped a moment ago: ask the game on the next round.
                    None => match polled {
                        None => continue,
                        Some((frame, seen, pages)) => {
                            inner.black_box.note(now, &seen);
                            if let Some(recorder) = &mut inner.recorder {
                                recorder.write(now, pages);
                                if recorder.bytes > RECORD_LIMIT {
                                    inner.recorder = None;
                                }
                            }
                            frame
                        }
                    },
                };
                let colours = inner.engine.settings().learned_colours;
                inner.engine.ingest(&frame, moment);
                if inner.demo.is_none() {
                    if inner.engine.settings().learned_colours != colours {
                        inner.save_settings();
                    }
                    if now - inner.kept_at >= 10.0 {
                        inner.kept_at = now;
                        inner.keep_battle();
                    }
                }
                let snapshot = inner.engine.snapshot();
                let text = serde_json::to_string(&Published {
                    snapshot: &snapshot,
                    demo: inner.demo.as_ref().map(|d| DemoState {
                        speed: d.speed,
                        t: match &d.stage {
                            Stage::Sim(sim) => sim.t.round(),
                            Stage::Tape(_, t) => t.round(),
                        },
                    }),
                    recording: inner
                        .recorder
                        .as_ref()
                        .map(|r| r.path.display().to_string()),
                })
                .unwrap_or_default();
                let pause = match snapshot.link {
                    "battle" => 330,
                    "menu" => 1000,
                    _ => 2000,
                };
                let demo = inner.demo.as_ref().map(|d| json!({ "speed": d.speed }));
                let picture = Arc::new(Picture { version: inner.latest.version + 1, snapshot, demo, text });
                inner.latest = picture.clone();
                (picture, if inner.demo.is_some() { 330 } else { pause })
            };
            {
                let (number, news) = &*self.published;
                *number.lock().unwrap() = picture.version;
                news.notify_all();
            }
            on_snapshot(&picture.text);
            // Sleep in short slices so a command (demo start) takes effect quickly.
            let until = Instant::now() + Duration::from_millis(pause);
            while Instant::now() < until && !self.stop.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(30));
                if pause > 400 && self.inner.lock().unwrap().demo.is_some() {
                    break;
                }
            }
        }
    }

    /// Shows a recorded battle instead of the game.
    pub fn play(&self, tape: Tape, speed: f64) {
        let mut inner = self.inner.lock().unwrap();
        inner.keep_battle();
        let settings = inner.engine.settings().clone();
        inner.engine = Engine::new(inner.engine.pack.clone());
        inner.engine.set_settings(settings);
        let from = tape.span().0;
        inner.demo = Some(Demo { stage: Stage::Tape(tape, from), speed, last_hud: 0 });
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
        self.inner.lock().unwrap().keep_battle();
    }

    pub fn picture(&self) -> Arc<Picture> {
        self.inner.lock().unwrap().latest.clone()
    }

    /// Waits for a newer picture than number `since`. Returns the latest number.
    pub fn wait(&self, since: u64, longest: Duration) -> u64 {
        let (number, news) = &*self.published;
        let number = number.lock().unwrap();
        *news.wait_timeout_while(number, longest, |n| *n <= since).unwrap().0
    }

    /// What the game has reported in the last minutes, as JSON lines.
    pub fn black_box(&self) -> String {
        self.inner.lock().unwrap().black_box.write_out()
    }

    pub fn pack(&self) -> Arc<Pack> {
        self.inner.lock().unwrap().engine.pack.clone()
    }

    /// Runs one command from the interface.
    pub fn command(&self, name: &str, args: Value) -> Result<Value, String> {
        if name == "map_image" {
            // The game's own picture of the current map, for maps without bundled art.
            if self.inner.lock().unwrap().demo.is_some() {
                return Err("Not available in the demo".into());
            }
            let picture = self.link.lock().unwrap().map_image();
            return Ok(json!(picture.ok_or("The game did not return a map picture")?));
        }
        let mut guard = self.inner.lock().unwrap();
        let inner = &mut *guard;
        match name {
            "snapshot" => serde_json::from_str(&inner.latest.text).map_err(|e| e.to_string()),
            "set_settings" => {
                let settings: Settings = serde_json::from_value(args).map_err(|e| e.to_string())?;
                inner.engine.set_settings(settings);
                inner.save_settings();
                Ok(json!(inner.engine.settings()))
            }
            "mark" => {
                let mark: MarkArgs = serde_json::from_value(args).map_err(|e| e.to_string())?;
                inner.engine.mark(mark.site, mark.slot, mark.destroyed);
                Ok(Value::Null)
            }
            "capture" => {
                let site = args
                    .get("site")
                    .and_then(Value::as_u64)
                    .ok_or("site missing")? as u16;
                let team = args
                    .get("team")
                    .and_then(Value::as_u64)
                    .map(|t| t as u8)
                    .filter(|t| (1..=2).contains(t));
                inner.engine.capture(site, team);
                Ok(Value::Null)
            }
            "reset_battle" => {
                inner.engine.reset_battle();
                if let Some(path) = inner.battle_path() {
                    let _ = std::fs::remove_file(path);
                }
                Ok(Value::Null)
            }
            "demo_start" => {
                let demo: DemoArgs = serde_json::from_value(args).map_err(|e| e.to_string())?;
                let pack = inner.engine.pack.clone();
                let level = pack
                    .levels
                    .iter()
                    .position(|l| l.id == demo.level)
                    .ok_or("Unknown map")?;
                let variant = demo
                    .variant
                    .as_deref()
                    .and_then(|v| pack.levels[level].variants.iter().position(|x| x.id == v))
                    .unwrap_or(0);
                let era = demo
                    .era
                    .as_deref()
                    .and_then(|e| pack.era_index(e))
                    .unwrap_or(pack.core.eras.len() - 1);
                let team = if demo.team == 2 { 2 } else { 1 };
                let seed = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(7, |d| d.as_secs());
                inner.keep_battle();
                inner.engine.reset_battle();
                inner.demo = Some(Demo {
                    stage: Stage::Sim(Box::new(Sim::new(pack, level, variant, era, team, seed))),
                    speed: demo.speed.clamp(0.25, 20.0),
                    last_hud: 0,
                });
                Ok(Value::Null)
            }
            "demo_speed" => {
                let speed = args
                    .get("speed")
                    .and_then(Value::as_f64)
                    .ok_or("speed missing")?;
                if let Some(demo) = &mut inner.demo {
                    demo.speed = speed.clamp(0.0, 60.0);
                }
                Ok(Value::Null)
            }
            "demo_stop" => {
                if let Some(demo) = inner.demo.take() {
                    if matches!(demo.stage, Stage::Tape(..)) {
                        // the tape had a time of its own
                        let settings = inner.engine.settings().clone();
                        inner.engine = Engine::new(inner.engine.pack.clone());
                        inner.engine.set_settings(settings);
                    }
                    inner.engine.reset_battle();
                    let kept = inner.battle_path().and_then(|path| Kept::read(&path));
                    inner.engine.expect(kept);
                    let fresh = inner
                        .game_base
                        .as_deref()
                        .map_or_else(Link::new, Link::with_base);
                    drop(guard);
                    *self.link.lock().unwrap() = fresh;
                }
                Ok(Value::Null)
            }
            "record" => {
                let on = args.get("on").and_then(Value::as_bool).unwrap_or(false);
                if !on {
                    let path = inner.recorder.take().map(|r| r.path.display().to_string());
                    return Ok(json!(path));
                }
                let dir = inner
                    .record_dir
                    .clone()
                    .ok_or("Recording is not available here")?;
                std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                let stamp = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs());
                let path = dir.join(format!("battle-{stamp}.jsonl"));
                let file = std::fs::OpenOptions::new()
                    .create_new(true)
                    .write(true)
                    .open(&path)
                    .map_err(|e| e.to_string())?;
                inner.recorder = Some(Recorder {
                    file,
                    path: path.clone(),
                    bytes: 0,
                    last_objects: f64::NEG_INFINITY,
                });
                Ok(json!(path.display().to_string()))
            }
            other => Err(format!("Unknown command: {other}")),
        }
    }
}

impl Recorder {
    /// Once a second is enough to examine a battle later.
    fn due(&self, now: f64) -> bool {
        now - self.last_objects >= 1.0
    }

    /// Every page the game serves about the battle, as it is right now.
    fn read(link: &Link) -> Vec<(&'static str, Value)> {
        [
            "/map_obj.json",
            "/map_info.json",
            "/indicators",
            "/state",
            "/hudmsg?lastEvt=0&lastDmg=0",
            "/mission.json",
        ]
        .into_iter()
        .filter_map(|path| Some((path, serde_json::from_str(&link.raw(path)?).ok()?)))
        .collect()
    }

    /// Saves what the game reported. Nothing leaves the computer.
    fn write(&mut self, now: f64, pages: Vec<(&'static str, Value)>) {
        if pages.is_empty() {
            return;
        }
        self.last_objects = now;
        for (path, parsed) in pages {
            let line = json!({"t": (now * 100.0).round() / 100.0, "path": path, "body": parsed})
                .to_string();
            if self
                .file
                .write_all(line.as_bytes())
                .and_then(|_| self.file.write_all(b"\n"))
                .is_ok()
            {
                self.bytes += line.len() as u64 + 1;
            }
        }
    }
}
