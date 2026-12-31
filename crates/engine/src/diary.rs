//! Keeps the last battles, to look at them again afterwards.
//!
//! Not the game's pages (those are big) but the picture the app had: the same
//! small sections a phone gets (`lite.rs`), and only what changed, about once
//! every two seconds. A forty-minute battle takes about a megabyte.
//!
//! A file is a row of blocks: four bytes with the length, then so many packed
//! bytes. Each block holds half a minute as JSON lines and can be read without
//! the others, so a battle that was cut off by a crash is still there up to then.

use crate::engine::Snapshot;
use crate::lite;
use flate2::write::{DeflateDecoder, DeflateEncoder};
use flate2::Compression;
use serde_json::{json, Value};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

const EVERY_S: f64 = 1.9;
const BLOCK_S: f64 = 30.0;
/// Older battles make room for new ones.
const KEEP: usize = 12;
/// A battle shorter than this was only a visit.
const SHORTEST_S: f64 = 90.0;
/// No battle goes on longer; and no file gets bigger.
const MOST_BYTES: u64 = 12 * 1024 * 1024;
const ENDING: &str = "ntb";

struct Open {
    path: PathBuf,
    /// Map, side and bracket: another one is another battle.
    what: (String, String, u8),
    began: f64,
    noted: f64,
    flushed: f64,
    lines: String,
    last: Vec<(&'static str, String)>,
    /// The battle's clock: when it goes back, this is a new battle.
    clock: Option<f64>,
    written: u64,
}

#[derive(Default)]
pub struct Diary {
    dir: Option<PathBuf>,
    open: Option<Open>,
}

fn unix_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Names of battle files, the newest first.
fn files(dir: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir).map(|e| e.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == ENDING)).collect()).unwrap_or_default();
    found.sort();
    found.reverse();
    found
}

fn unpack(block: &[u8]) -> Option<String> {
    let mut out = DeflateDecoder::new(Vec::new());
    out.write_all(block).ok()?;
    Some(String::from_utf8_lossy(&out.finish().ok()?).into_owned())
}

/// Where the complete blocks of a file are, without reading them.
fn blocks(file: &mut std::fs::File) -> std::io::Result<Vec<(u64, usize)>> {
    let size = file.metadata()?.len();
    let (mut found, mut at) = (Vec::new(), 0u64);
    while at + 4 <= size {
        let mut head = [0; 4];
        file.seek(SeekFrom::Start(at))?;
        file.read_exact(&mut head)?;
        let length = u64::from(u32::from_le_bytes(head));
        if at + 4 + length > size {
            break;
        }
        found.push((at + 4, length as usize));
        at += 4 + length;
    }
    Ok(found)
}

fn block(file: &mut std::fs::File, (at, length): (u64, usize)) -> Option<String> {
    let mut bytes = vec![0; length];
    file.seek(SeekFrom::Start(at)).ok()?;
    file.read_exact(&mut bytes).ok()?;
    unpack(&bytes)
}

/// All battles in this folder, the newest first, except the one that is going on.
/// Only the ends of the files are read: there can be megabytes between them.
pub fn list(dir: &Path, going_on: Option<&Path>) -> Value {
    files(dir)
        .into_iter()
        .filter(|p| Some(p.as_path()) != going_on)
        .filter_map(|path| {
            let mut file = std::fs::File::open(&path).ok()?;
            let all = blocks(&mut file).ok()?;
            let mut head: Value = serde_json::from_str(block(&mut file, *all.first()?)?.lines().next()?).ok()?;
            let last: Value = serde_json::from_str(block(&mut file, *all.last()?)?.lines().next_back()?).ok()?;
            head["id"] = json!(path.file_name()?.to_str()?);
            head["seconds"] = last["t"].clone();
            head["bytes"] = json!(file.metadata().ok()?.len());
            Some(head)
        })
        .collect()
}

fn file(dir: &Path, id: &str) -> Result<PathBuf, String> {
    let plain = id.ends_with(&format!(".{ENDING}")) && !id.contains(['/', '\\', ':']) && !id.contains("..");
    let path = dir.join(id);
    if plain && path.is_file() { Ok(path) } else { Err("There is no such battle.".into()) }
}

/// A whole battle: its first line, then one line per moment.
pub fn load(dir: &Path, id: &str) -> Result<String, String> {
    let mut file = std::fs::File::open(file(dir, id)?).map_err(|e| e.to_string())?;
    let all = blocks(&mut file).map_err(|e| e.to_string())?;
    Ok(all.into_iter().map_while(|b| block(&mut file, b)).collect())
}

pub fn delete(dir: &Path, id: &str) -> Result<(), String> {
    std::fs::remove_file(file(dir, id)?).map_err(|e| e.to_string())
}

impl Diary {
    pub fn new(dir: Option<PathBuf>) -> Diary {
        Diary { dir, open: None }
    }

    /// Takes in the current picture. `now`: the app's clock.
    pub fn note(&mut self, now: f64, s: &Snapshot) {
        let Some(dir) = self.dir.clone() else { return };
        let battle = &s.battle;
        let (Some(level), Some(era), Some(team), "battle") = (&battle.level, &battle.era, battle.team, s.link) else {
            // a moment without the map is not the end; a minute is
            if self.open.as_ref().is_some_and(|o| now - o.noted > 60.0) {
                self.close();
            }
            return;
        };
        let what = (level.clone(), era.clone(), team);
        let new = self.open.as_ref().is_some_and(|o| o.what != what || o.clock.zip(battle.clock_s).is_some_and(|(old, clock)| clock < old - 60.0));
        if new {
            self.close();
        }
        let open = self.open.get_or_insert_with(|| {
            let head = json!({ "battle": 1, "unix": unix_now(), "level": level, "era": era, "team": team, "variant": battle.variant });
            Open { path: dir.join(format!("{}-{level}.{ENDING}", unix_now())), what, began: now, noted: f64::NEG_INFINITY, flushed: now, lines: format!("{head}\n"), last: Vec::new(), clock: None, written: 0 }
        });
        if now - open.noted < EVERY_S || open.written > MOST_BYTES {
            return;
        }
        open.noted = now;
        open.clock = battle.clock_s.or(open.clock);
        let mut set = String::new();
        for (name, text) in lite::sections(s, None) {
            match open.last.iter_mut().find(|l| l.0 == name) {
                Some(known) if known.1 == text => continue,
                Some(known) => known.1.clone_from(&text),
                None => open.last.push((name, text.clone())),
            }
            set.push_str(&format!("{}\"{name}\":{text}", if set.is_empty() { "" } else { "," }));
        }
        open.lines.push_str(&format!("{{\"t\":{:.1},\"set\":{{{set}}}}}\n", now - open.began));
        if now - open.flushed >= BLOCK_S {
            open.flushed = now;
            open.flush();
        }
    }

    /// The battle is over, or the app is.
    pub fn close(&mut self) {
        let Some(mut open) = self.open.take() else { return };
        if open.noted - open.began < SHORTEST_S {
            let _ = std::fs::remove_file(&open.path);
            return;
        }
        open.flush();
        if let Some(dir) = &self.dir {
            for old in files(dir).into_iter().skip(KEEP) {
                let _ = std::fs::remove_file(old);
            }
        }
    }

    /// Where the battles are, and the file of the one that is going on.
    pub fn place(&self) -> Option<(PathBuf, Option<PathBuf>)> {
        Some((self.dir.clone()?, self.open.as_ref().map(|o| o.path.clone())))
    }
}

impl Open {
    fn flush(&mut self) {
        let mut out = DeflateEncoder::new(Vec::new(), Compression::default());
        let _ = out.write_all(self.lines.as_bytes());
        let Ok(block) = out.finish() else { return };
        self.lines.clear();
        let _ = std::fs::create_dir_all(self.path.parent().unwrap_or(Path::new(".")));
        if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(&self.path) {
            let head = (block.len() as u32).to_le_bytes();
            if file.write_all(&[&head[..], &block].concat()).is_ok() {
                self.written += block.len() as u64 + 4;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::Sim;
    use crate::{Engine, Pack};
    use std::sync::Arc;

    #[test]
    fn a_battle_can_be_looked_at_again() {
        let pack = Arc::new(Pack::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")).unwrap());
        let dir = std::env::temp_dir().join(format!("ntl-diary-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut diary = Diary::new(Some(dir.clone()));
        let play = |diary: &mut Diary, level: usize, from: f64, seconds: f64| {
            let mut sim = Sim::new(pack.clone(), level, 0, 5, 1, 3);
            sim.kill_every = (3.0, 6.0);
            let mut engine = Engine::new(pack.clone());
            let mut read = 0;
            while sim.t < seconds {
                sim.step(0.5);
                engine.ingest(&sim.frame(read), from + sim.t);
                read = sim.last_hud_id();
                diary.note(from + sim.t, &engine.snapshot());
            }
            engine.snapshot()
        };
        let end = play(&mut diary, 0, 100.0, 600.0);
        play(&mut diary, 1, 800.0, 40.0); // only a visit
        play(&mut diary, 2, 900.0, 200.0); // still going on
        let list = super::list(&dir, diary.place().unwrap().1.as_deref());
        assert_eq!(list.as_array().unwrap().len(), 1, "{list}");
        diary.close();
        let list = super::list(&dir, diary.place().unwrap().1.as_deref());
        assert_eq!(list.as_array().unwrap().len(), 2, "{list}");
        let first = list.as_array().unwrap().iter().find(|b| b["level"] == pack.levels[0].id.as_str()).unwrap();
        println!("ten minutes take {} bytes", first["bytes"]);
        assert!((first["seconds"].as_f64().unwrap() - 598.0).abs() < 6.0 && first["bytes"].as_u64().unwrap() < 600_000, "{first}");

        // put together again it ends the way it ended
        let text = load(&dir, first["id"].as_str().unwrap()).unwrap();
        let mut last = std::collections::HashMap::new();
        for line in text.lines().skip(1) {
            let line: Value = serde_json::from_str(line).unwrap();
            for (name, value) in line["set"].as_object().unwrap() {
                last.insert(name.clone(), value.clone());
            }
        }
        let dead = end.units.iter().filter(|u| u.2 == crate::world::Status::Destroyed).count();
        assert!(dead > 20 && last["dead"].as_array().unwrap().len().abs_diff(dead) <= 2);

        // a file that was cut off is read up to there
        let path = dir.join(first["id"].as_str().unwrap());
        let bytes = std::fs::read(&path).unwrap();
        std::fs::write(&path, &bytes[..bytes.len() / 2]).unwrap();
        assert!(load(&dir, first["id"].as_str().unwrap()).unwrap().lines().count() > 50);
        for bad in ["../secret.ntb", "/etc/passwd", "x.txt", "c:\\x.ntb", "missing.ntb"] {
            assert!(load(&dir, bad).is_err(), "{bad}");
        }
        delete(&dir, first["id"].as_str().unwrap()).unwrap();
        assert_eq!(super::list(&dir, diary.place().unwrap().1.as_deref()).as_array().unwrap().len(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
