//! Reads the game's local web interface.
//!
//! War Thunder serves a small read-only web page on `127.0.0.1:8111` while
//! it runs (it is what the in-game "browser map" uses). This module only
//! issues GET requests to that fixed address. It never writes to the game,
//! reads its memory or touches its files.

use crate::telemetry::{self, Frame};
use std::io::Read;
use std::time::Duration;

pub const GAME_ADDRESS: &str = "http://127.0.0.1:8111";
const MAX_BODY: u64 = 4 * 1024 * 1024;

pub struct Link {
    agent: ureq::Agent,
    base: String,
    last_dmg: i64,
    tick: u64,
    /// The last poll showed no battle, so the next one may be on another map.
    quiet: bool,
}

impl Link {
    pub fn new() -> Link {
        Link::with_base(GAME_ADDRESS)
    }

    /// `base` exists for tests and the simulator; the app always uses
    /// [`GAME_ADDRESS`].
    pub fn with_base(base: &str) -> Link {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_millis(400))
            .timeout_read(Duration::from_millis(1200))
            .timeout_write(Duration::from_millis(400))
            .redirects(0)
            .build();
        Link {
            agent,
            base: base.trim_end_matches('/').to_string(),
            last_dmg: 0,
            tick: 0,
            quiet: true,
        }
    }

    fn get(&self, path: &str) -> Option<String> {
        let response = self
            .agent
            .get(&format!("{}{}", self.base, path))
            .call()
            .ok()?;
        let mut body = String::new();
        response
            .into_reader()
            .take(MAX_BODY)
            .read_to_string(&mut body)
            .ok()?;
        Some(body)
    }

    /// One page as text, unparsed (used by the battle recorder).
    pub fn raw(&self, path: &str) -> Option<String> {
        self.get(path)
    }

    /// Reads a page and keeps it for the black box.
    fn page(&self, name: &'static str, path: &str, pages: &mut Pages) -> Option<()> {
        pages.push((name, self.get(path)?));
        Some(())
    }

    /// Raw bytes of the game's own map picture, for maps the app has no art for.
    pub fn map_image(&self) -> Option<Vec<u8>> {
        let response = self
            .agent
            .get(&format!("{}/map.img", self.base))
            .call()
            .ok()?;
        let mut body = Vec::new();
        response
            .into_reader()
            .take(16 * 1024 * 1024)
            .read_to_end(&mut body)
            .ok()?;
        if body.len() < 64 {
            return None;
        }
        Some(body)
    }

    /// One poll. Fast-changing pages are read every time, slow ones in turn.
    /// Also returns the pages as they were.
    pub fn poll(&mut self) -> (Frame, Pages) {
        self.tick += 1;
        let mut pages = Pages::new();
        if self.page("/map_obj.json", "/map_obj.json", &mut pages).is_none() {
            // Not running, or too busy to answer. A restarted game numbers its
            // messages from 1 again, so ask for all of them next time; the
            // engine skips the ones it has had.
            self.last_dmg = 0;
            self.quiet = true;
            return (Frame::default(), pages);
        }
        let quiet = telemetry::parse_map_obj(&pages[0].1).map_or(true, |list| list.len() < 2);
        // Positions mean nothing without the bounds of the map they are on.
        if self.tick % 4 == 1 || (self.quiet && !quiet) {
            self.page("/map_info.json", "/map_info.json", &mut pages);
        }
        self.quiet = quiet;
        if self.tick % 2 == 0 {
            self.page("/hudmsg", &format!("/hudmsg?lastEvt=0&lastDmg={}", self.last_dmg), &mut pages);
        }
        match self.tick % 8 {
            3 => self.page("/indicators", "/indicators", &mut pages),
            5 => self.page("/state", "/state", &mut pages),
            7 => self.page("/mission.json", "/mission.json", &mut pages),
            _ => None,
        };
        let frame = frame_of(pages.iter().map(|(name, text)| (*name, text.as_str())));
        if let Some(max) = frame.hud.iter().map(|l| l.id).max() {
            self.last_dmg = self.last_dmg.max(max);
        }
        (frame, pages)
    }
}

/// What the game answered: the page and its text.
pub type Pages = Vec<(&'static str, String)>;

/// Reads the pages of one poll, live ones or recorded ones.
pub fn frame_of<'a>(pages: impl IntoIterator<Item = (&'a str, &'a str)>) -> Frame {
    let mut frame = Frame::default();
    for (path, text) in pages {
        match path.split('?').next().unwrap_or("") {
            "/map_obj.json" => (frame.reachable, frame.objects) = (true, telemetry::parse_map_obj(text)),
            "/map_info.json" => frame.map_info = telemetry::parse_map_info(text),
            "/hudmsg" => frame.hud = telemetry::parse_hudmsg(text).unwrap_or_default(),
            "/indicators" => frame.vehicle = telemetry::parse_indicators(text),
            "/state" => frame.flight = telemetry::parse_state(text),
            "/mission.json" => frame.mission_status = telemetry::parse_mission(text),
            _ => {}
        }
    }
    frame
}

impl Default for Link {
    fn default() -> Self {
        Link::new()
    }
}
