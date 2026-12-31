//! Plays back what the game reported: a recorded battle, or the last minutes
//! out of a problem report. Every line is one page of the game with its time;
//! lines of the same moment belong to one poll.

use crate::link::frame_of;
use crate::telemetry::Frame;
use serde::Deserialize;
use serde_json::Value;
use std::path::Path;

#[derive(Deserialize)]
struct Line {
    t: f64,
    path: String,
    body: Value,
}

pub struct Tape {
    /// Moment, page, text; in the order of time.
    pages: Vec<(f64, String, String)>,
    next: usize,
}

impl Tape {
    pub fn read(text: &str) -> Tape {
        let mut pages: Vec<(f64, String, String)> = text
            .lines()
            .filter_map(|line| serde_json::from_str::<Line>(line).ok())
            .map(|line| {
                // a page that was not proper JSON is kept as a string
                let text = match line.body {
                    Value::String(raw) => raw,
                    body => body.to_string(),
                };
                (line.t, line.path, text)
            })
            .collect();
        pages.sort_by(|a, b| a.0.total_cmp(&b.0));
        Tape { pages, next: 0 }
    }

    /// Opens a recording (`.jsonl`) or a problem report (`.zip`).
    #[cfg(feature = "serve")]
    pub fn open(path: &Path) -> std::io::Result<Tape> {
        use std::io::Read;
        let bytes = std::fs::read(path)?;
        if !bytes.starts_with(b"PK") {
            return Ok(Tape::read(&String::from_utf8_lossy(&bytes)));
        }
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes))?;
        let mut text = String::new();
        zip.by_name("battle.jsonl")?.read_to_string(&mut text)?;
        Ok(Tape::read(&text))
    }

    #[cfg(not(feature = "serve"))]
    pub fn open(path: &Path) -> std::io::Result<Tape> {
        Ok(Tape::read(&std::fs::read_to_string(path)?))
    }

    /// From when until when it goes.
    pub fn span(&self) -> (f64, f64) {
        (self.pages.first().map_or(0.0, |p| p.0), self.pages.last().map_or(0.0, |p| p.0))
    }

    /// The next poll that lies before `until`, and its moment.
    pub fn next(&mut self, until: f64) -> Option<(f64, Frame)> {
        let from = self.next;
        let t = self.pages.get(from)?.0;
        if t > until {
            return None;
        }
        while self.pages.get(self.next).is_some_and(|p| p.0 <= t) {
            self.next += 1;
        }
        let mut frame = frame_of(self.pages[from..self.next].iter().map(|(_, path, text)| (path.as_str(), text.as_str())));
        frame.reachable = true; // a page was answered, even if it was not the map
        Some((t, frame))
    }
}
