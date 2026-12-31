//! Keeps a battle over a restart of the app: an update in the middle of a
//! battle, a crash or closing the window by mistake must not cost what was
//! already known.
//!
//! What was known is written to a small file every few seconds. After a restart
//! it only counts if the kill feed shows that it is still the same battle: the
//! last line read before has to be there again, word for word.

use crate::world::{Proof, Status, World};
use serde::{Deserialize, Serialize};

/// Older than this, no battle is still going on.
const LONGEST_S: u64 = 4 * 3600;

/// One unit: site, slot, status, proof, and moments on the battle's clock.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeptUnit(u16, u16, u8, u8, bool, Option<f64>, Option<f64>, Option<f64>);

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    /// Seconds since 1970 when it was written.
    pub saved_at: u64,
    pub data: String,
    pub level: String,
    pub variant: String,
    pub era: String,
    pub team: u8,
    /// The battle's clock at that moment.
    pub clock: f64,
    /// The newest line of the kill feed: number, time, text.
    pub line: (i64, f64, String),
    pub units: Vec<KeptUnit>,
    /// Sites that changed hands: site, side, and whether the user said so.
    pub owners: Vec<(u16, u8, bool)>,
}

fn round(seconds: f64) -> Option<f64> {
    seconds.is_finite().then(|| (seconds * 10.0).round() / 10.0)
}

#[cfg(not(target_arch = "wasm32"))]
fn unix_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Inside a web page only the page knows the time; it sets this before it asks for anything.
#[cfg(target_arch = "wasm32")]
pub static UNIX_NOW: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
#[cfg(target_arch = "wasm32")]
fn unix_now() -> u64 {
    UNIX_NOW.load(std::sync::atomic::Ordering::Relaxed)
}

impl Kept {
    pub fn read(path: &std::path::Path) -> Option<Kept> {
        let kept: Kept = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
        kept.clock_now().is_some().then_some(kept)
    }

    /// Replaces the file in one go, so that a crash never leaves half of one.
    pub fn write(&self, path: &std::path::Path) -> std::io::Result<()> {
        let part = path.with_extension("part");
        std::fs::write(&part, serde_json::to_vec(self)?)?;
        std::fs::rename(&part, path)
    }

    /// What the battle's clock shows now, if the battle can still be going on.
    pub fn clock_now(&self) -> Option<f64> {
        let passed = unix_now().checked_sub(self.saved_at)?;
        (passed < LONGEST_S).then(|| self.clock + passed as f64)
    }

    /// `offset`: the app's clock minus the battle's.
    pub fn take(pack: &crate::pack::Pack, world: &World, line: (i64, f64, String), now: f64, offset: f64) -> Kept {
        let level = &pack.levels[world.level];
        let clock = |t: f64| round(t - offset);
        Kept {
            saved_at: unix_now(),
            data: pack.core.game_version.clone(),
            level: level.id.clone(),
            variant: level.variants[world.variant].id.clone(),
            era: pack.core.eras[world.era].id.clone(),
            team: world.my_team,
            clock: now - offset,
            line,
            units: world
                .units
                .iter()
                .filter(|u| u.status != Status::Unknown || u.alive_at.is_finite())
                .map(|u| KeptUnit(u.site, u.slot, u.status as u8, u.proof as u8, u.by_absence, u.destroyed_at.and_then(clock), clock(u.gone_by), clock(u.alive_at)))
                .collect(),
            owners: (0..world.owner.len()).filter(|&i| world.owner[i] != world.original[i]).map(|i| (i as u16, world.owner[i], world.owner_proof[i] == Proof::Manual)).collect(),
        }
    }

    pub fn fits(&self, pack: &crate::pack::Pack, world: &World) -> bool {
        let level = &pack.levels[world.level];
        self.data == pack.core.game_version && self.team == world.my_team && self.level == level.id && self.variant == level.variants[world.variant].id && self.era == pack.core.eras[world.era].id
    }

    /// Puts what was known back into a world that has just been built.
    pub fn give_back(&self, world: &mut World, now: f64, offset: f64) {
        for &(site, team, by_hand) in &self.owners {
            world.set_owner(site, team, if by_hand { Proof::Manual } else { Proof::Confirmed }, now);
        }
        let known: std::collections::HashMap<(u16, u16), &KeptUnit> = self.units.iter().map(|u| ((u.0, u.1), u)).collect();
        for unit in &mut world.units {
            let Some(KeptUnit(_, _, status, proof, by_absence, destroyed_at, gone_by, alive_at)) = known.get(&(unit.site, unit.slot)) else { continue };
            if unit.seen_at.is_finite() {
                continue; // on the map right now: nothing could tell more
            }
            unit.status = [Status::Unknown, Status::Alive, Status::Destroyed][usize::from(*status).min(2)];
            unit.proof = [Proof::None, Proof::Likely, Proof::Confirmed, Proof::Manual][usize::from(*proof).min(3)];
            unit.by_absence = *by_absence;
            unit.destroyed_at = destroyed_at.map(|t| t + offset);
            unit.gone_by = gone_by.map_or(f64::NEG_INFINITY, |t| t + offset);
            unit.alive_at = alive_at.map_or(f64::NEG_INFINITY, |t| t + offset);
            unit.missed_at = now;
        }
        world.resume();
    }
}
