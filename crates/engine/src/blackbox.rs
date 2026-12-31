//! Remembers what the game has reported in the last ten minutes.
//!
//! When something goes wrong the user cannot be expected to have recorded it.
//! So the pages the app reads anyway are kept for a while, packed, in memory
//! only. They are written to a file when the user makes a problem report, and
//! can then be played back (`ntl-dev --replay`) to see exactly the same battle.

use flate2::write::{DeflateDecoder, DeflateEncoder};
use flate2::Compression;
use std::collections::{HashMap, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Write;

const KEEP_S: f64 = 600.0;
/// Whatever happens, it does not take more memory than this.
const MOST_BYTES: usize = 8 * 1024 * 1024;
/// The map is read three times a second; twice in three seconds tells the story.
const MAP_EVERY_S: f64 = 1.4;

struct Page {
    at: f64,
    path: &'static str,
    packed: Vec<u8>,
}

#[derive(Default)]
pub struct BlackBox {
    pages: VecDeque<Page>,
    /// What each page said when the ten minutes began: the map's size, the aircraft.
    before: HashMap<&'static str, Page>,
    bytes: usize,
    map_at: Option<f64>,
    last: HashMap<&'static str, u64>,
}

fn pack(text: &str) -> Vec<u8> {
    let mut out = DeflateEncoder::new(Vec::new(), Compression::fast());
    let _ = out.write_all(text.as_bytes());
    out.finish().unwrap_or_default()
}

fn unpack(packed: &[u8]) -> String {
    let mut out = DeflateDecoder::new(Vec::new());
    let _ = out.write_all(packed);
    String::from_utf8(out.finish().unwrap_or_default()).unwrap_or_default()
}

impl BlackBox {
    /// Takes in the pages of one poll.
    pub fn note(&mut self, now: f64, pages: &[(&'static str, String)]) {
        for (path, text) in pages {
            if *path == "/map_obj.json" {
                if self.map_at.is_some_and(|at| now - at < MAP_EVERY_S) {
                    continue;
                }
                self.map_at = Some(now);
            } else {
                // most of these say the same thing again and again
                let mut hasher = DefaultHasher::new();
                text.hash(&mut hasher);
                if self.last.insert(path, hasher.finish()) == Some(hasher.finish()) {
                    continue;
                }
            }
            let packed = pack(text);
            self.bytes += packed.len();
            self.pages.push_back(Page { at: now, path, packed });
        }
        while self.pages.front().is_some_and(|p| now - p.at > KEEP_S) || self.bytes > MOST_BYTES {
            let Some(old) = self.pages.pop_front() else { break };
            self.bytes -= old.packed.len();
            self.before.insert(old.path, old);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.pages.is_empty()
    }

    /// Everything as JSON lines, like a recorded battle.
    pub fn write_out(&self) -> String {
        let mut out = String::new();
        let mut before: Vec<&Page> = self.before.values().collect();
        before.sort_by(|a, b| a.at.total_cmp(&b.at));
        for page in before.into_iter().chain(&self.pages) {
            let body = unpack(&page.packed);
            // the game's own text, if it is proper JSON; otherwise as a string, to see what was wrong with it
            let body = if serde_json::from_str::<serde::de::IgnoredAny>(&body).is_ok() { body } else { serde_json::Value::String(body).to_string() };
            out.push_str(&format!("{{\"t\":{:.2},\"path\":\"{}\",\"body\":{}}}\n", page.at, page.path, body.replace(['\n', '\r'], " ")));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_ten_minutes_and_not_everything_twice() {
        let mut memory = BlackBox::default();
        let map = format!("[{}{{\"type\":\"airfield\"}}]", "{\"type\":\"ground_model\",\"x\":0.5,\"y\":0.5},".repeat(500));
        for tick in 0..4000 {
            let now = f64::from(tick) * 0.35;
            memory.note(now, &[("/map_obj.json", map.clone()), ("/map_info.json", "{\"valid\":true}".into()), ("/state", format!("{{\"n\":{tick}}}"))]);
        }
        let text = memory.write_out();
        let lines: Vec<serde_json::Value> = text.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        let of = |path: &str| lines.iter().filter(|l| l["path"] == path).count();
        assert!((320..=460).contains(&of("/map_obj.json")), "{}", of("/map_obj.json"));
        assert_eq!(of("/map_info.json"), 1, "said once, and still known after a long time");
        assert!(memory.bytes < 300_000, "{}", memory.bytes);
        let (first, last) = (lines[3]["t"].as_f64().unwrap(), lines.last().unwrap()["t"].as_f64().unwrap());
        assert!((last - first - 600.0).abs() < 5.0, "{first} {last}");
    }

    #[test]
    fn broken_pages_are_kept_as_they_were() {
        let mut memory = BlackBox::default();
        memory.note(1.0, &[("/map_obj.json", "<html>\nbusy".into())]);
        assert_eq!(serde_json::from_str::<serde_json::Value>(memory.write_out().trim()).unwrap()["body"], "<html>\nbusy");
    }
}
