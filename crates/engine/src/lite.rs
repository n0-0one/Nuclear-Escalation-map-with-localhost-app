//! The battle for a phone: the same picture as in the app, made small.
//!
//! A full snapshot is over a hundred kilobytes, three times a second. A phone
//! needs a fraction of that, and most of it does not change between two
//! pictures. So the battle is cut into sections of plain numbers, and only the
//! sections that changed since the phone last asked are sent (see `serve.rs`).
//! Moments are given on the battle's clock, so that a running countdown is not
//! a change.

use crate::convoy::{ConvoyState, RouteKind};
use crate::engine::Snapshot;
use crate::geo::V2;
use crate::world::{Proof, Status};
use serde_json::{json, Value};

/// Lines of the battle log a phone gets.
const LOG_LINES: usize = 40;

fn whole(v: f64) -> i64 {
    v.round() as i64
}

/// A direction as two whole numbers up to a hundred.
fn heading(d: V2) -> [i64; 2] {
    [whole(d.0 * 100.0), whole(d.1 * 100.0)]
}

fn side(aff: &str) -> u8 {
    match aff {
        "ally" => 1,
        "enemy" => 2,
        _ => 0,
    }
}

/// All sections of a snapshot, each as finished JSON.
pub fn sections(s: &Snapshot, demo: Option<Value>) -> Vec<(&'static str, String)> {
    let clock = s.battle.clock_s;
    // a moment that lies `ahead` seconds from now, on the battle's clock
    let moment = |ahead: f64| clock.map_or(whole(ahead), |c| whole(c + ahead));
    let me = s.player.as_ref().map(|p| {
        let [dx, dy] = heading(p.dir);
        json!([whole(p.p.0), whole(p.p.1), dx, dy, p.alt_m.map(whole), p.tas_kmh.map(whole), p.vehicle_name, p.grid])
    });
    let mut air = Vec::new();
    let mut ground = Vec::new();
    let mut marks = Vec::new();
    for c in &s.contacts {
        let (x, y) = (whole(c.p.0), whole(c.p.1));
        match c.kind {
            "air" => {
                let [dx, dy] = heading(c.dir);
                air.push(json!([x, y, dx, dy, side(c.aff)]));
            }
            "ground" => ground.push(json!([x, y, side(c.aff)])),
            kind => marks.push(json!([kind, x, y, side(c.aff)])),
        }
    }
    let mut dead = Vec::new();
    let mut seen: Vec<u16> = Vec::new();
    for (site, slot, status, proof, visible, back) in &s.units {
        if *status == Status::Destroyed {
            let proof = match proof {
                Proof::Manual => 3,
                Proof::Confirmed => 2,
                _ => 1,
            };
            dead.push(json!([site, slot, proof, back.map(|b| moment(f64::from(b)))]));
        }
        if *visible && seen.last() != Some(site) {
            seen.push(*site);
        }
    }
    seen.dedup();
    let convoys: Vec<Value> = s
        .convoys
        .iter()
        .map(|c| {
            let [dx, dy] = heading(c.dir);
            let state = match c.state {
                ConvoyState::Observed => 0,
                ConvoyState::Predicted => 1,
                ConvoyState::Scheduled => 2,
            };
            let kind = match c.kind {
                Some(RouteKind::Supply) => 1,
                Some(RouteKind::Armor) => 2,
                None => 0,
            };
            json!([c.id, c.team, c.n, whole(c.p.0), whole(c.p.1), dx, dy, state, kind, c.from, c.to, c.eta_s.map(moment), c.unseen_s.map(|u| moment(-u))])
        })
        .collect();
    let ships: Vec<Value> = s
        .ships
        .iter()
        .map(|ship| {
            let [dx, dy] = heading(ship.dir);
            json!([ship.site, whole(ship.p.0), whole(ship.p.1), dx, dy, ship.state, ship.destroyed])
        })
        .collect();
    let mut battle = serde_json::to_value(&s.battle).unwrap_or_default();
    if let Some(battle) = battle.as_object_mut() {
        battle.remove("clock_s");
        battle.remove("mission_status");
    }
    let suspects: Vec<Value> = s.suspects.iter().map(|x| json!([x.name, moment(-x.ago_s), x.count, x.units])).collect();
    let log: Vec<Value> = s.log.iter().take(LOG_LINES).map(|l| json!([l.battle_t.map(whole), l.kind, l.text, l.site])).collect();
    [
        ("now", json!({ "link": s.link, "clock": clock.map(whole), "me": me })),
        ("map", json!({ "unknown": s.unknown_map, "bounds": s.bounds, "demo": demo })),
        ("battle", battle),
        ("air", json!(air)),
        ("ground", json!(ground)),
        ("marks", json!(marks)),
        ("dead", json!(dead)),
        ("seen", json!(seen)),
        ("owners", json!(s.owners)),
        ("ships", json!(ships)),
        ("convoys", json!(convoys)),
        ("cues", json!(s.cues.iter().map(|c| json!([c.site, whole(c.reach_m), c.alive, c.total])).collect::<Vec<_>>())),
        ("alerts", json!(s.alerts.iter().map(|a| json!({ "id": a.id, "kind": a.kind, "phase": a.phase, "site": a.site, "convoy": a.convoy, "p": [whole(a.p.0), whole(a.p.1)], "r": whole(a.r), "count": a.count, "at": moment(a.eta_s), "uncertain": a.uncertain })).collect::<Vec<_>>())),
        ("crowds", json!(s.opportunities.iter().map(|o| json!({ "p": [whole(o.p.0), whole(o.p.1)], "r": whole(o.r), "count": o.count, "friendly": o.friendly, "site": o.site, "convoys": o.convoys })).collect::<Vec<_>>())),
        ("suspects", json!(suspects)),
        ("log", json!(log)),
    ]
    .into_iter()
    .map(|(name, value)| (name, value.to_string()))
    .collect()
}
