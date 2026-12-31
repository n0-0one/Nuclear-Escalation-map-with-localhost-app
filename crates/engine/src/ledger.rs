//! Works out which units the kill feed is about.
//!
//! The feed names the type of what was destroyed and who did it, never where.
//! So every line is kept with everybody it can still be, and the chances of
//! each are weighed from everything the app knows:
//!
//! * A unit seen on the map after the line was written was not meant.
//! * One of that type left the map just then: most likely that one.
//! * One of that type is missing although its neighbours are on the map.
//! * The player's own kills are where the player's mark had been resting.
//! * What one player destroys within a short time stands close together.
//! * Every line needs a unit of its own: with four lines and four candidates
//!   left, it was all four.
//!
//! As soon as one unit is likely enough the line is laid at it. When a unit
//! shows up again after all, the line goes back among the open ones and is
//! laid at the next best, so a wrong guess repairs itself.

use crate::geo::V2;
use crate::world::{KillOutcome, Proof, Status, Unit, World};

/// The map may still show a unit this long after its line has been written.
const LATE_S: f64 = 1.6;
/// A line this fresh is only settled by what vanished: the map needs a moment.
const FRESH_S: f64 = 3.5;
/// Until then the map may still show by itself which one it was.
const RIPE_S: f64 = 18.0;
/// Weight from which a unit stands out enough not to wait for that.
const STRONG: f64 = 20.0;
/// Lines by the same player closer together than this are one attack.
const ATTACK_S: f64 = 75.0;
/// How sure it has to be: that unit, or at least that site.
const SURE_UNIT: f64 = 0.86;
const SURE_SEEN: f64 = 0.78;
const SURE_SITE: f64 = 0.86;
/// Stands for everybody who is not a target now: a vehicle that was driving in a
/// column, or a unit the mission has brought back since.
const GONE: u32 = u32::MAX;

#[derive(Debug, Clone, Default)]
pub struct Kill {
    /// Unit types the line can mean.
    pub ids: Vec<String>,
    /// Side of the victim, when the line tells.
    pub team: Option<u8>,
    pub at: f64,
    /// The killer's name; empty for a unit of the mission.
    pub by: String,
    /// Where the player's mark had been resting in the minutes before.
    pub aims: Vec<V2>,
    /// All units of these types.
    pub(crate) who: Vec<u32>,
    /// The unit this line is laid at.
    pub unit: Option<u32>,
    /// That was seen on the map, not only worked out.
    pub sure: bool,
    /// Has nothing left to tell: its unit has come back, or it was on the road.
    pub closed: bool,
    /// While open: who it can be, most likely first.
    pub chances: Vec<(u32, f64)>,
    /// The site is certain, but not which of its units of that type.
    pub site: Option<u16>,
}

impl Kill {
    /// Whether a unit of the right type is on the right side; buildings change hands.
    fn may_be(&self, unit: &Unit) -> bool {
        self.team.map_or(true, |t| t == unit.team)
    }
}

impl World {
    /// Takes in one line about a destroyed ground unit.
    pub fn report(&mut self, kill: Kill, now: f64, core: &crate::pack::Core) -> KillOutcome {
        let name = kill.ids.first().map(|id| core.name_of(id).to_string()).unwrap_or_default();
        let Some(kill) = self.with_candidates(kill) else { return KillOutcome::NotFixed };
        self.kills.push(kill);
        let index = self.kills.len() - 1;
        self.reason(now);
        let kill = &self.kills[index];
        match kill.unit {
            Some(unit) => KillOutcome::Located(self.units[unit as usize].site, name),
            None if kill.closed => KillOutcome::NotFixed,
            None => KillOutcome::Unlocated(name),
        }
    }

    /// Notes a kill from before this world existed. Nothing is decided yet: it may
    /// even be the last battle's.
    pub fn recall(&mut self, kill: Kill) {
        if let Some(kill) = self.with_candidates(kill) {
            self.kills.push(kill);
            self.held = true;
        }
    }

    /// None if the line cannot be about any fixed unit.
    fn with_candidates(&self, mut kill: Kill) -> Option<Kill> {
        kill.who = (0..self.units.len() as u32).filter(|&i| kill.ids.contains(&self.units[i as usize].id)).collect();
        kill.who.iter().any(|&i| kill.may_be(&self.units[i as usize])).then_some(kill)
    }

    /// The recalled kills are certain to be this battle's.
    pub fn trust(&mut self) {
        self.held = false;
        self.stirred = true;
    }

    /// How well a unit agrees with a line. 1 = nothing speaks for or against it.
    fn weight(&self, index: u32, kill: &Kill, now: f64) -> f64 {
        let unit = &self.units[index as usize];
        if !kill.may_be(unit) {
            return 0.0;
        }
        if unit.alive_at > kill.at + LATE_S {
            // unless it has been brought back in the meantime
            return if unit.restore_s.is_some_and(|after| unit.alive_at > kill.at + after - 30.0) { 1.0 } else { 0.0 };
        }
        // judged by what was known before any line was laid at it
        let (dead, by_absence, lost_at, destroyed_at, gone_by) = match &unit.before {
            Some(b) if unit.kill.is_some() => (b.status == Status::Destroyed, b.by_absence, b.lost_at, b.destroyed_at, b.gone_by),
            _ => (unit.status == Status::Destroyed, unit.by_absence, unit.lost_at, unit.destroyed_at, unit.gone_by),
        };
        let mine = unit.team == self.my_team;
        let mut weight = 1.0;
        // did it leave the map around then?
        let lost = lost_at.or(destroyed_at.filter(|_| dead && !by_absence));
        match lost.map(|at| (kill.at - at).abs()) {
            // friendly units are always on the map, so leaving it is enough
            Some(d) if d < 4.0 => weight *= if mine || dead || self.witnessed(index, lost.unwrap(), now) { 400.0 } else if d < 2.0 { 90.0 } else { 30.0 },
            Some(d) if d < 12.0 => weight *= 10.0,
            Some(d) if d < 120.0 && dead => weight *= 4.0,
            _ => {}
        }
        if dead && unit.proof == Proof::Manual && unit.kill.is_none() {
            weight *= 30.0; // the user saw it go
        }
        // is it missing now, and was it already missing before?
        if by_absence && dead {
            weight *= if gone_by > kill.at - 5.0 { 40.0 } else { 0.2 };
        } else if let Some((before, after)) = self.missed(index, kill.at, now) {
            weight *= (1.0 + 40.0 * after.min(1.2).powi(2)) * if before >= 1.0 { 0.05 } else if before > 0.5 { 0.3 } else { 1.0 };
        }
        // the player's own kills are where the mark was
        let own = self.own_names.get(&kill.by).copied().unwrap_or(0.0);
        if own > 0.02 && !kill.aims.is_empty() {
            let d = kill.aims.iter().map(|p| p.dist(unit.pos)).fold(f64::INFINITY, f64::min);
            let near = |width: f64| (-(d / width).powi(2)).exp();
            weight *= 1.0 + own * (300.0 * near(30.0) + 40.0 * near(130.0) + 8.0 * near(700.0));
        }
        if kill.unit == Some(index) {
            weight *= 1.6; // changing one's mind takes a reason
        }
        weight
    }

    /// Weighs every line that is not settled for certain. Returns the units newly
    /// found to be destroyed.
    pub(crate) fn reason(&mut self, now: f64) -> Vec<u32> {
        self.stirred = false;
        self.reasoned_at = now;
        if self.held {
            return Vec::new();
        }
        let open: Vec<usize> = (0..self.kills.len()).filter(|&k| !self.kills[k].closed && !self.kills[k].sure).collect();
        if open.is_empty() {
            return Vec::new();
        }
        // a unit that is certain to be another line's is out
        let mut taken = vec![false; self.units.len()];
        for kill in self.kills.iter().filter(|k| k.sure && !k.closed) {
            if let Some(unit) = kill.unit {
                taken[unit as usize] = true;
            }
        }
        let mut base: Vec<Vec<(u32, f64)>> = Vec::with_capacity(open.len());
        for &k in &open {
            let kill = &self.kills[k];
            let mut row: Vec<(u32, f64)> = kill
                .who
                .iter()
                .copied()
                .filter(|&i| !taken[i as usize])
                .map(|i| (i, self.weight(i, kill, now)))
                .filter(|(_, w)| *w > 0.0)
                .collect();
            let driving = kill.ids.iter().filter_map(|id| self.on_road.get(id)).fold(0.0, |a: f64, b| a.max(*b));
            // whoever it was then, by now it would be back
            let mut returned = 0.0;
            row.retain(|(i, w)| {
                let back = self.units[*i as usize].restore_s.is_some_and(|after| now > kill.at + after + 8.0);
                if back {
                    returned += w;
                }
                !back
            });
            if driving + returned > 0.0 {
                row.push((GONE, driving + returned));
            }
            base.push(row);
        }
        let mut chances = share_out(base.clone(), self.units.len());
        let attacks = self.attacks(&open);
        for _ in 0..2 {
            if attacks.iter().all(|others| others.is_empty()) {
                break;
            }
            let mut weighed = base.clone();
            for (r, others) in attacks.iter().enumerate() {
                for (unit, weight) in &mut weighed[r] {
                    for other in others {
                        *weight *= match (*unit, other) {
                            (GONE, _) => 0.4,
                            (unit, Other::At(place)) => 0.12 + 0.88 * together(self.units[unit as usize].pos.dist(*place)),
                            (unit, Other::Open(row)) => {
                                let here = self.units[unit as usize].pos;
                                let near: f64 = chances[*row].iter().filter(|(v, _)| *v != GONE).map(|(v, p)| p * together(self.units[*v as usize].pos.dist(here))).sum();
                                0.12 + 0.88 * near
                            }
                        };
                    }
                }
            }
            chances = share_out(weighed, self.units.len());
        }
        self.decide(&open, chances, &base, now)
    }

    /// For each open line, the other lines of the same attack.
    fn attacks(&self, open: &[usize]) -> Vec<Vec<Other>> {
        let row_of = |k: usize| open.iter().position(|&o| o == k);
        open.iter()
            .map(|&k| {
                let kill = &self.kills[k];
                // the player's own targets are known from the mark, and need not be close together
                if kill.by.is_empty() || self.own_names.get(&kill.by).is_some_and(|own| *own > 0.4) {
                    return Vec::new();
                }
                let mut others: Vec<(f64, Other)> = self
                    .kills
                    .iter()
                    .enumerate()
                    .filter(|(o, other)| *o != k && other.by == kill.by && (other.at - kill.at).abs() < ATTACK_S)
                    .filter_map(|(o, other)| {
                        let what = match (other.sure, other.unit) {
                            (true, Some(unit)) => Other::At(self.units[unit as usize].pos),
                            _ => Other::Open(row_of(o)?),
                        };
                        Some(((other.at - kill.at).abs(), what))
                    })
                    .collect();
                others.sort_by(|a, b| a.0.total_cmp(&b.0));
                others.truncate(6);
                others.into_iter().map(|o| o.1).collect()
            })
            .collect()
    }

    /// Lays each line at a unit when it is likely enough, and takes back what no
    /// longer is.
    fn decide(&mut self, open: &[usize], chances: Vec<Vec<(u32, f64)>>, base: &[Vec<(u32, f64)>], now: f64) -> Vec<u32> {
        let mut total = vec![0.0; self.units.len()];
        for (unit, p) in chances.iter().flatten().filter(|(u, _)| *u != GONE) {
            total[*unit as usize] += p;
        }
        // the clearest lines first
        let mut order: Vec<usize> = (0..open.len()).collect();
        let top = |row: &[(u32, f64)]| row.iter().map(|(_, p)| *p).fold(0.0, f64::max);
        order.sort_by(|&a, &b| top(&chances[b]).total_cmp(&top(&chances[a])));
        let mut used = vec![false; self.units.len()];
        let mut choice: Vec<Option<(u32, f64, bool)>> = vec![None; open.len()];
        for &r in &order {
            let kill = &self.kills[open[r]];
            let row = &chances[r];
            let best = row.iter().filter(|(u, _)| *u != GONE && !used[*u as usize]).max_by(|a, b| a.1.total_cmp(&b.1));
            let Some(&(unit, p)) = best else { continue };
            // seen to vanish at that very moment
            let raw = base[r].iter().find(|(u, _)| *u == unit).map_or(0.0, |(_, w)| *w);
            let seen = raw >= 350.0 && p >= 0.9;
            if now - kill.at < if raw >= STRONG { FRESH_S } else { RIPE_S } && !seen {
                continue;
            }
            // leaving the map at that very moment is good evidence by itself
            if p >= if raw >= 30.0 { SURE_SEEN } else { SURE_UNIT } {
                used[unit as usize] = true;
                choice[r] = Some((unit, p, seen));
            }
        }
        // units that are gone whichever line it was
        for unit in 0..self.units.len() {
            if used[unit] || total[unit] < 0.93 {
                continue;
            }
            let line = (0..open.len())
                .filter(|&r| choice[r].is_none() && now - self.kills[open[r]].at >= RIPE_S)
                .filter_map(|r| chances[r].iter().find(|(u, _)| *u as usize == unit).map(|(_, p)| (r, *p)))
                .max_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((r, _)) = line {
                used[unit] = true;
                choice[r] = Some((unit as u32, 0.9, false));
            }
        }

        // first take back, then lay anew: a unit may pass from one line to another
        for (r, &k) in open.iter().enumerate() {
            if let Some(old) = self.kills[k].unit {
                if choice[r].map(|c| c.0) != Some(old) {
                    self.kills[k].unit = None;
                    self.units[old as usize].withdraw();
                }
            }
        }
        let mut found = Vec::new();
        for (r, mut row) in chances.into_iter().enumerate() {
            let k = open[r];
            row.sort_by(|a, b| b.1.total_cmp(&a.1));
            if row.first().is_some_and(|(u, p)| *u == GONE && *p > 0.6) && now - self.kills[k].at >= FRESH_S {
                self.kills[k].closed = true;
            }
            row.retain(|(u, _)| *u != GONE);
            let least = row.first().map_or(0.0, |(_, p)| (p * 0.08).min(0.02));
            row.retain(|(_, p)| *p > least);
            self.kills[k].site = row.first().map(|(u, _)| self.units[*u as usize].site).filter(|site| {
                row.iter().filter(|(u, _)| self.units[*u as usize].site == *site).map(|(_, p)| p).sum::<f64>() >= SURE_SITE
            });
            self.kills[k].chances = row;
            let Some((index, p, seen)) = choice[r] else { continue };
            let at = self.kills[k].at;
            let unit = &mut self.units[index as usize];
            let fresh = unit.status != Status::Destroyed;
            self.kills[k].unit = Some(index);
            self.kills[k].sure = seen;
            if unit.kill.replace(k as u32).is_none() {
                unit.before = Some(Before { status: unit.status, proof: unit.proof, destroyed_at: unit.destroyed_at, by_absence: unit.by_absence, lost_at: unit.lost_at, gone_by: unit.gone_by });
            }
            let proof = if p >= 0.97 || seen { Proof::Confirmed } else { Proof::Likely };
            if unit.proof != Proof::Manual {
                unit.status = Status::Destroyed;
                unit.proof = proof;
            }
            let when = unit.lost_at.or(unit.destroyed_at).filter(|t| (t - at).abs() < 12.0).unwrap_or(at);
            unit.destroyed_at = Some(when);
            unit.gone_by = when;
            unit.missed_at = now;
            unit.by_absence = false;
            unit.lost_at = None;
            if fresh {
                found.push(index);
            }
        }
        found
    }

    /// A unit that counted as destroyed is on the map: what does that say about
    /// the line that was laid at it?
    pub(crate) fn back(&mut self, index: u32, returned: bool) {
        self.stirred = true;
        self.units[index as usize].before = None;
        if let Some(k) = self.units[index as usize].kill.take() {
            let kill = &mut self.kills[k as usize];
            kill.unit = None;
            kill.sure = false;
            kill.closed = returned; // it was this one, and it has been brought back since
        }
    }

    /// Why a line was laid at this unit, in numbers (for `examples/measure.rs`).
    pub fn explain(&self, index: usize, now: f64) -> String {
        let Some(k) = self.units[index].kill else { return String::new() };
        let kill = &self.kills[k as usize];
        let mut others: Vec<(f64, u32)> = kill.who.iter().map(|&i| (self.weight(i, kill, now), i)).filter(|w| w.0 > 0.0).collect();
        others.sort_by(|a, b| b.0.total_cmp(&a.0));
        let nearest = |i: usize| kill.aims.iter().map(|p| p.dist(self.units[i].pos)).fold(f64::INFINITY, f64::min);
        format!(
            "{} {:.0} s ago by {:?} (own {:.2}, {} aims, nearest {:.0} m): weight {:.1} of {:.1} among {}; chance {:.2}; attack of {}; missed {:?}",
            self.units[index].id, now - kill.at, kill.by, self.own_names.get(&kill.by).copied().unwrap_or(0.0), kill.aims.len(), nearest(index),
            self.weight(index as u32, kill, now), others.iter().map(|w| w.0).sum::<f64>(), others.len(),
            kill.chances.iter().find(|(u, _)| *u as usize == index).map_or(0.0, |c| c.1),
            self.kills.iter().filter(|o| !kill.by.is_empty() && o.by == kill.by && (o.at - kill.at).abs() < ATTACK_S).count(),
            self.missed(index as u32, kill.at, now)
        )
    }

    /// Lines nobody has been found for yet.
    pub fn unlocated_kills(&self) -> usize {
        if self.held { 0 } else { self.kills.iter().filter(|k| !k.closed && k.unit.is_none()).count() }
    }

    /// How open lines see a unit, in words (for `examples/measure.rs`).
    pub fn chance_of(&self, site: u16, slot: u16) -> String {
        let of = |k: &Kill| k.chances.iter().find(|(u, _)| (self.units[*u as usize].site, self.units[*u as usize].slot) == (site, slot)).map(|c| c.1);
        self.kills.iter().filter(|k| k.unit.is_none()).filter_map(|k| of(k).map(|p| format!("{p:.2} of {} (closed {})", k.chances.len(), k.closed))).collect::<Vec<_>>().join(", ")
    }

    /// Losses that are certain for a site although not for one of its units: (site, how many).
    pub fn vague_losses(&self) -> Vec<(u16, u32)> {
        let mut out: Vec<(u16, u32)> = Vec::new();
        if self.held {
            return out;
        }
        for kill in self.kills.iter().filter(|k| !k.closed && k.unit.is_none()) {
            let Some(site) = kill.site else { continue };
            match out.iter_mut().find(|(s, _)| *s == site) {
                Some(entry) => entry.1 += 1,
                None => out.push((site, 1)),
            }
        }
        out
    }

    /// For each such line: type, seconds since, and who it can be with the chance of each.
    pub fn suspects(&self, now: f64) -> Vec<(String, f64, Vec<(u32, f64)>)> {
        if self.held {
            return Vec::new();
        }
        self.kills
            .iter()
            .filter(|k| !k.closed && k.unit.is_none() && now - k.at < 1800.0)
            .map(|k| {
                let who = k.chances.iter().copied().filter(|(u, _)| !self.units[*u as usize].visible(now)).collect();
                (k.ids.first().cloned().unwrap_or_default(), now - k.at, who)
            })
            .collect()
    }
}

/// What was known about a unit before a line was laid at it.
#[derive(Debug, Clone)]
pub(crate) struct Before {
    status: Status,
    proof: Proof,
    destroyed_at: Option<f64>,
    by_absence: bool,
    lost_at: Option<f64>,
    gone_by: f64,
}

impl Unit {
    /// Counts as destroyed only because a line has been laid at it.
    pub(crate) fn only_supposed(&self) -> bool {
        self.before.as_ref().is_some_and(|b| b.status != Status::Destroyed)
    }

    /// It is missing from the map as well, so it stays destroyed even if the line
    /// laid at it was about another one.
    pub(crate) fn missing_too(&mut self, now: f64) {
        if self.only_supposed() {
            let gone_by = self.lost_at.unwrap_or(now);
            self.before = Some(Before { status: Status::Destroyed, proof: Proof::Likely, destroyed_at: None, by_absence: true, lost_at: None, gone_by });
        }
    }

    /// The line laid at it was about another one after all.
    fn withdraw(&mut self) {
        self.kill = None;
        let Some(before) = self.before.take() else { return };
        if self.proof != Proof::Manual {
            self.status = before.status;
            self.proof = before.proof;
            self.destroyed_at = before.destroyed_at;
            self.by_absence = before.by_absence;
            self.lost_at = before.lost_at;
            self.gone_by = before.gone_by;
        }
    }
}

enum Other {
    At(V2),
    Open(usize),
}

/// How well two places fit into one attack.
fn together(metres: f64) -> f64 {
    if metres < 1500.0 { 1.0 } else if metres < 5000.0 { 0.35 } else { 0.0 }
}

/// Turns weights into chances: every line has exactly one unit, and no unit more
/// than one line. Both are evened out in turns until they agree.
fn share_out(mut rows: Vec<Vec<(u32, f64)>>, units: usize) -> Vec<Vec<(u32, f64)>> {
    let mut column = vec![0.0; units];
    for _ in 0..14 {
        column.fill(0.0);
        for row in &mut rows {
            let sum: f64 = row.iter().map(|(_, w)| *w).sum();
            for (unit, w) in row.iter_mut() {
                *w /= sum.max(1e-12);
                if *unit != GONE {
                    column[*unit as usize] += *w;
                }
            }
        }
        for (unit, w) in rows.iter_mut().flatten() {
            if *unit != GONE && column[*unit as usize] > 1.0 {
                *w /= column[*unit as usize];
            }
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn as_many_lines_as_candidates_settle_all_of_them() {
        let rows = vec![vec![(0, 1.0), (1, 1.0)], vec![(0, 1.0), (1, 1.0)]];
        let shared = share_out(rows, 2);
        let of = |unit: u32| shared.iter().flatten().filter(|(u, _)| *u == unit).map(|(_, p)| p).sum::<f64>();
        assert!(of(0) > 0.99 && of(1) > 0.99);
        // one line, two candidates: nobody can tell
        let one = share_out(vec![vec![(0, 1.0), (1, 1.0)]], 2);
        assert!((one[0][0].1 - 0.5).abs() < 0.01);
        // strong evidence for one leaves the other to the second line
        let two = share_out(vec![vec![(0, 400.0), (1, 1.0)], vec![(0, 1.0), (1, 1.0)]], 2);
        assert!(two[0][0].1 > 0.9 && two[1][1].1 > 0.9, "{two:?}");
    }
}
