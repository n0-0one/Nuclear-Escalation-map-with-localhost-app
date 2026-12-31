//! The engine inside a web page: the version of the app that needs no download.
//!
//! The page fetches what War Thunder reports on the player's own computer
//! (127.0.0.1:8111, which allows any page to read it) and hands it to the same
//! engine the app uses, compiled to WebAssembly. Nothing leaves the computer.
//!
//! The page and this library talk in text. `room` makes space for a question,
//! `ask` answers it. A question is one line with the command, then its content:
//!
//! * `file NAME`: one file of the map data, before the start
//! * `start`: `{settings, kept}`
//! * `pages SECONDS UNIX`: `[[path, text], …]`, what the game has just said
//! * `tick SECONDS UNIX`: lets a demo battle go on
//! * `command NAME`: arguments as JSON, as in the desktop app

use ntl_engine::blackbox::BlackBox;
use ntl_engine::keep::Kept;
use ntl_engine::sim::Sim;
use ntl_engine::telemetry::frame_of;
use ntl_engine::{console, report, Engine, Pack};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Default)]
struct Page {
    files: HashMap<String, Vec<u8>>,
    engine: Option<Engine>,
    demo: Option<(Sim, f64, i64)>,
    black_box: BlackBox,
    /// The page's clock at the last question, and seconds since 1970.
    now: f64,
    unix: u64,
    /// Pages of the game are written as constants in the engine.
    names: HashMap<String, &'static str>,
}

thread_local! {
    static PAGE: RefCell<Page> = RefCell::new(Page::default());
    static ANSWER: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

/// Space for a question of this length. `ask` takes it back.
#[no_mangle]
pub extern "C" fn room(length: usize) -> *mut u8 {
    let mut space = vec![0u8; length].into_boxed_slice();
    let place = space.as_mut_ptr();
    std::mem::forget(space);
    place
}

/// Answers a question. The answer starts with its length (four bytes, little
/// endian) and stays valid until the next question.
///
/// # Safety
/// `place` and `length` must come from one call of [`room`].
#[no_mangle]
pub unsafe extern "C" fn ask(place: *mut u8, length: usize) -> *const u8 {
    // SAFETY: the caller promises that this is the box made by `room`
    let question = unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(place, length)) };
    let answer = PAGE.with(|page| page.borrow_mut().answer(&question)).unwrap_or_else(|problem| json!({ "error": problem }).to_string());
    ANSWER.with(|slot| {
        let mut slot = slot.borrow_mut();
        slot.clear();
        slot.extend_from_slice(&(answer.len() as u32).to_le_bytes());
        slot.extend_from_slice(answer.as_bytes());
        slot.as_ptr()
    })
}

impl Page {
    fn answer(&mut self, question: &[u8]) -> Result<String, String> {
        let end = question.iter().position(|b| *b == b'\n').ok_or("Not a question")?;
        let head = std::str::from_utf8(&question[..end]).map_err(|e| e.to_string())?;
        let content = &question[end + 1..];
        let mut words = head.split(' ');
        let what = words.next().unwrap_or("");
        if what == "pages" || what == "tick" {
            self.now = words.next().and_then(|w| w.parse().ok()).ok_or("No time")?;
            self.unix = words.next().and_then(|w| w.parse().ok()).unwrap_or(0);
            #[cfg(target_arch = "wasm32")]
            ntl_engine::keep::UNIX_NOW.store(self.unix, std::sync::atomic::Ordering::Relaxed);
        }
        match what {
            "file" => {
                self.files.insert(words.next().unwrap_or("").to_string(), content.to_vec());
                Ok("null".into())
            }
            "start" => self.start(serde_json::from_slice(content).unwrap_or_default()),
            "pages" => self.take_in(content),
            "tick" => self.tick(),
            "command" => self.command(words.next().unwrap_or(""), serde_json::from_slice(content).unwrap_or_default()),
            _ => Err(format!("Unknown question: {what}")),
        }
    }

    fn engine(&mut self) -> Result<&mut Engine, String> {
        self.engine.as_mut().ok_or_else(|| "Not started".to_string())
    }

    fn start(&mut self, given: Value) -> Result<String, String> {
        let pack = Pack::read(&|name| self.files.get(name).cloned().ok_or_else(|| "missing".into())).map_err(|e| e.0)?;
        self.files.clear();
        self.files.shrink_to_fit();
        let mut engine = Engine::new(Arc::new(pack));
        if let Ok(settings) = serde_json::from_value(given["settings"].clone()) {
            engine.set_settings(settings);
        }
        engine.expect(serde_json::from_value::<Kept>(given["kept"].clone()).ok());
        self.engine = Some(engine);
        self.picture()
    }

    /// What the interface draws, like the desktop app's snapshots.
    fn picture(&mut self) -> Result<String, String> {
        let demo = self.demo.as_ref().map(|(sim, speed, _)| json!({ "speed": speed, "t": sim.t.round() }));
        let mut picture = serde_json::to_value(self.engine()?.snapshot()).map_err(|e| e.to_string())?;
        picture["demo"] = demo.unwrap_or(Value::Null);
        picture["recording"] = Value::Null;
        Ok(picture.to_string())
    }

    fn take_in(&mut self, content: &[u8]) -> Result<String, String> {
        let pages: Vec<(String, String)> = serde_json::from_slice(content).map_err(|e| e.to_string())?;
        let mut frame = frame_of(pages.iter().map(|(path, text)| (path.as_str(), text.as_str())));
        frame.reachable = !pages.is_empty();
        let now = self.now;
        let known: Vec<(&'static str, String)> = pages
            .into_iter()
            .map(|(path, text)| {
                let path = path.split('?').next().unwrap_or("").to_string();
                (*self.names.entry(path).or_insert_with_key(|name| Box::leak(name.clone().into_boxed_str())), text)
            })
            .collect();
        self.black_box.note(now, &known);
        if self.demo.is_none() {
            self.engine()?.ingest(&frame, now);
        }
        self.picture()
    }

    fn tick(&mut self) -> Result<String, String> {
        let now = self.now;
        let engine = self.engine.as_mut().ok_or("Not started")?;
        if let Some((sim, speed, last)) = &mut self.demo {
            console::advance(sim, 0.33 * *speed);
            let frame = sim.frame(*last);
            *last = sim.last_hud_id();
            engine.ingest(&frame, now);
        }
        self.picture()
    }

    fn command(&mut self, name: &str, args: Value) -> Result<String, String> {
        let (now, unix) = (self.now, self.unix);
        let engine = self.engine.as_mut().ok_or("Not started")?;
        if let Some(done) = console::command(engine, name, &args) {
            return done.map(|value| value.to_string());
        }
        match name {
            "snapshot" => return self.picture(),
            "reset_battle" => engine.reset_battle(),
            "keepsake" => return Ok(json!(engine.keepsake()).to_string()),
            "demo_start" => {
                let (sim, speed) = console::demo(&engine.pack, &args, unix.max(1) ^ now.to_bits())?;
                engine.reset_battle();
                self.demo = Some((sim, speed, 0));
            }
            "demo_speed" => {
                if let (Some(demo), Some(speed)) = (&mut self.demo, args["speed"].as_f64()) {
                    demo.1 = speed.clamp(0.25, 20.0);
                }
            }
            "demo_stop" => {
                self.demo = None;
                engine.reset_battle();
            }
            "report_save" => {
                let about = args["about"].clone();
                let told = serde_json::from_value(args).unwrap_or_default();
                let made = report::build(told, about, &engine.snapshot(), None, &self.black_box.write_out(), &[], "")?;
                let name = format!("Nuclear-Thunder-Live-report-{}.zip", report::stamp(unix));
                return Ok(json!({ "name": name, "folder": "Downloads", "path": "", "bytes": made.bytes.len(), "files": made.files, "left_out": made.left_out, "data": report::encode(&made.bytes) }).to_string());
            }
            other => return Err(format!("Only the app can do that: {other}")),
        }
        Ok("null".into())
    }
}
