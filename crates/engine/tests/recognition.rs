//! How well destroyed targets are recognised, measured against what really
//! happened in the simulated battle, with the imperfections of a real one:
//! units take time to be spotted, some are not spotted at all, icons are off,
//! the game may or may not draw buildings, and the app may join late.
//!
//! The limits below are floors, about ten points under the worst of three
//! independent sets of eight battles. These tests also run on every new
//! version of the game's data, where a few moved units change every battle:
//! they have to catch a broken app, not an unlucky one.

use ntl_engine::sim::{Buildings, Sim};
use ntl_engine::world::{Status, BUILDING_SLOT};
use ntl_engine::{Engine, Pack};
use std::path::PathBuf;
use std::sync::Arc;

fn pack() -> Arc<Pack> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    Arc::new(Pack::load(&dir).expect("data pack loads"))
}

#[derive(Default, Debug, Clone, Copy)]
struct Score {
    dead: usize,
    /// Dead units that were in the team's sensor range for a while since, and
    /// how many of those were recognised: the rest nobody could know about.
    knowable: usize,
    known: usize,
    found: usize,
    called: usize,
    wrong: usize,
}
impl Score {
    fn add(&mut self, o: Score) {
        self.dead += o.dead;
        self.knowable += o.knowable;
        self.known += o.known;
        self.found += o.found;
        self.called += o.called;
        self.wrong += o.wrong;
    }
    fn recall(&self) -> f64 {
        self.found as f64 / self.dead.max(1) as f64
    }
    fn known(&self) -> f64 {
        self.known as f64 / self.knowable.max(1) as f64
    }
    fn precision(&self) -> f64 {
        1.0 - self.wrong as f64 / self.called.max(1) as f64
    }
}

/// Plays one battle and scores the engine at the end: (friendly, enemy units,
/// enemy depot buildings).
fn battle(pack: &Arc<Pack>, level: usize, seed: u64, join_at: f64, play: f64, mode: Buildings) -> [Score; 3] {
    let team = 1 + (seed % 2) as u8;
    let mut sim = Sim::new(pack.clone(), level, 0, 4 + (seed % 4) as usize, team, seed);
    sim.buildings = mode;
    sim.spot_delay_s = 8.0;
    sim.blind_chance = 0.03;
    sim.position_error_m = 25.0;
    sim.kill_every = (6.0, 16.0);
    sim.visible_kill_bias = 0.6;
    sim.nuke_every = 150.0;
    while sim.t < join_at {
        sim.step(1.0);
    }
    sim.forget_ranges();
    // the feed only holds lines received since joining
    let mut last_hud = sim.last_hud_id();
    let mut engine = Engine::new(pack.clone());
    let end = join_at + play;
    while sim.t < end {
        sim.step(0.5);
        let frame = sim.frame(last_hud);
        last_hud = sim.last_hud_id();
        engine.ingest(&frame, sim.t + 1000.0);
    }
    let mut out = [Score::default(); 3];
    let Some(world) = engine.world() else { return out };
    for real in &sim.units {
        let group = if real.slot >= BUILDING_SLOT {
            if real.team == team {
                continue;
            }
            2
        } else {
            usize::from(real.team != team)
        };
        let ours = world.units.iter().position(|u| u.site == real.site && u.slot == real.slot);
        let called = ours.is_some_and(|i| world.units[i].status == Status::Destroyed);
        if real.alive && called {
            let i = ours.unwrap();
            println!("wrong: {} {}, {} - {}", if real.team == team { "friendly" } else { "enemy" }, real.id, world.how(&world.units[i]), world.explain(i, sim.t + 1000.0));
        }
        let score = &mut out[group];
        score.dead += usize::from(!real.alive);
        let knowable = !real.alive && (real.in_range_s >= 40.0 || real.team == team);
        score.knowable += usize::from(knowable);
        score.known += usize::from(knowable && called);
        score.found += usize::from(!real.alive && called);
        score.called += usize::from(called);
        score.wrong += usize::from(real.alive && called);
    }
    out
}

fn series(join_at: f64, play: f64, mode: Buildings) -> [Score; 3] {
    let pack = pack();
    let mut handles = Vec::new();
    for k in 0..8u64 {
        let pack = pack.clone();
        handles.push(std::thread::spawn(move || {
            battle(&pack, (k as usize) % pack.levels.len(), 100 + k, join_at, play, mode)
        }));
    }
    let mut total = [Score::default(); 3];
    for handle in handles {
        for (sum, one) in total.iter_mut().zip(handle.join().unwrap()) {
            sum.add(one);
        }
    }
    for (name, s) in ["friendly units", "enemy units", "enemy buildings"].iter().zip(&total) {
        println!(
            "join {join_at:>5} s, buildings {mode:?}: {name:<16} dead {:>4}, recognised {:>3.0} % (of {} that could be known: {:>3.0} %), calls right {:>3.0} % ({} wrong)",
            s.dead, s.recall() * 100.0, s.knowable, s.known() * 100.0, s.precision() * 100.0, s.wrong
        );
    }
    total
}

#[test]
fn recognises_targets_from_the_start() {
    let [friendly, enemy, depots] = series(0.0, 1200.0, Buildings::Detected);
    assert!(friendly.recall() > 0.92 && friendly.precision() > 0.90);
    assert!(enemy.known() > 0.70 && enemy.precision() > 0.90);
    assert!(depots.known() > 0.75 && depots.precision() > 0.80);
}

/// Nobody saw these units die: the app joins a battle that has been running
/// for twenty minutes.
#[test]
fn recognises_targets_after_joining_mid_match() {
    let [friendly, enemy, depots] = series(1200.0, 400.0, Buildings::Detected);
    // Before absence counted as evidence this was 29 %, 13 % and 0 %.
    assert!(friendly.recall() > 0.88 && friendly.precision() > 0.95);
    assert!(enemy.known() > 0.50 && enemy.precision() > 0.90);
    assert!(depots.known() > 0.55 && depots.precision() > 0.70);
}

#[test]
fn copes_when_buildings_are_always_drawn() {
    let [_, enemy, depots] = series(1200.0, 400.0, Buildings::Always);
    assert!(enemy.known() > 0.50 && enemy.precision() > 0.90);
    assert!(depots.recall() > 0.80 && depots.precision() > 0.92);
}

#[test]
fn copes_when_buildings_are_never_drawn() {
    let [_, enemy, depots] = series(0.0, 1200.0, Buildings::Hidden);
    assert!(enemy.known() > 0.70 && enemy.precision() > 0.90);
    // only the kill feed tells, so not many - and a repair goes unnoticed
    assert!(depots.recall() > 0.06 && depots.precision() > 0.60);
}

/// A depot's guards stay dead until its building has been destroyed and
/// repaired; then they are all back.
#[test]
fn guards_return_when_the_depot_is_repaired() {
    let pack = pack();
    let mut sim = Sim::new(pack.clone(), 0, 0, 7, 1, 5);
    sim.kill_every = (1e9, 1e9);
    let mut engine = Engine::new(pack.clone());
    let mut last_hud = 0;
    let mut play = |sim: &mut Sim, engine: &mut Engine, seconds: f64| {
        let end = sim.t + seconds;
        while sim.t < end {
            sim.step(0.5);
            engine.ingest(&sim.frame(last_hud), sim.t + 1000.0);
            last_hud = sim.last_hud_id();
        }
    };
    play(&mut sim, &mut engine, 30.0);
    // a friendly depot with guards
    let building = (0..sim.units.len()).find(|&i| {
        let b = &sim.units[i];
        b.building && b.team == 1 && b.slot == BUILDING_SLOT && sim.units.iter().any(|u| u.site == b.site && !u.building)
    });
    let building = building.expect("a guarded depot");
    let site = sim.units[building].site;
    let guard = sim.units.iter().position(|u| u.site == site && !u.building).unwrap();
    let slot = sim.units[guard].slot;
    let state = |engine: &Engine, slot: u16| {
        engine.snapshot().units.iter().find(|u| u.0 == site && u.1 == slot).map(|u| (u.2, u.5))
    };
    sim.destroy_unit(guard);
    play(&mut sim, &mut engine, 30.0);
    assert_eq!(state(&engine, slot), Some((Status::Destroyed, None)), "no return time while the depot stands");
    sim.destroy_unit(building);
    play(&mut sim, &mut engine, 30.0);
    let (status, eta) = state(&engine, BUILDING_SLOT).expect("the depot is tracked");
    assert_eq!(status, Status::Destroyed);
    assert!(eta.is_some_and(|s| (840..=900).contains(&s)), "repair countdown: {eta:?}");
    assert_eq!(state(&engine, slot).and_then(|s| s.1), eta, "the guard returns with the repair");
    play(&mut sim, &mut engine, 900.0);
    assert_eq!(state(&engine, slot).map(|s| s.0), Some(Status::Alive));
    assert_eq!(state(&engine, BUILDING_SLOT).map(|s| s.0), Some(Status::Alive));
}

/// Strongpoints and depots taken before the app joined show their new owner.
#[test]
fn sites_taken_before_joining_have_the_right_owner() {
    let pack = pack();
    let mut sim = Sim::new(pack.clone(), 1, 0, 5, 1, 9);
    sim.kill_every = (1e9, 1e9);
    let sites = &pack.levels[1].variants[0].sites;
    let taken: Vec<usize> = ["strongpoint", "fuel_factory"]
        .iter()
        .map(|cat| sites.iter().position(|s| s.team == 2 && s.cat == *cat).unwrap())
        .collect();
    for &site in &taken {
        sim.capture_site(site, 1);
    }
    let mut engine = Engine::new(pack.clone());
    for _ in 0..60 {
        sim.step(0.5);
        engine.ingest(&sim.frame(0), sim.t + 1000.0);
    }
    let world = engine.world().expect("battle identified");
    let wrong = (0..sites.len()).filter(|&s| world.owner[s] != sim.site_owner[s]).count();
    for site in taken {
        assert_eq!(world.owner[site], 1, "{}", sites[site].id);
    }
    assert_eq!(wrong, 0, "no other site changed hands");
}

/// The feed names buildings in the game's language, and the killer's aircraft
/// tells whose building it was.
#[test]
fn reads_depot_kills_in_any_language() {
    use ntl_engine::feed::Reader;
    let pack = pack();
    let reader = Reader::new(&pack);
    for line in [
        "Hunter (F-16C) destroyed Fuel depot",
        "=ABC= Nick (F-16C) zniszczył Skład paliw",
        "Ник (F-16C) уничтожил Склад топлива",
    ] {
        let read = reader.read(line, &pack).unwrap_or_else(|| panic!("not understood: {line}"));
        assert!(read.victims.iter().any(|id| id == "nt_fuel_factory"), "{line}: {read:?}");
    }
    let name = |part: &str| pack.core.vehicles.values().find(|v| v.3.starts_with(part)).map(|v| v.3.clone()).unwrap();
    for (plane, side) in [(name("Su-30"), 1), (name("F-15E"), 2)] {
        let by = reader.read(&format!("=A= Nick ({plane}) destroyed Fuel depot"), &pack).unwrap().by;
        assert_eq!((by.team, by.name.as_str()), (Some(side), "=A= Nick"), "{plane}");
    }
    assert_eq!(reader.read("Nick destroyed Fuel depot", &pack).unwrap().by.team, None);
    // units of the mission write no name; which side they are on is known
    for (line, side) in [("T-80BVM destroyed Fuel depot", 1), ("(M1A2 SEPv2) destroyed Ammo depot", 2)] {
        let by = reader.read(line, &pack).unwrap().by;
        assert_eq!((by.team, by.name.as_str()), (Some(side), ""), "{line}");
    }
}

/// Whatever the game calls a building's icon, the app finds out by itself.
#[test]
fn learns_unfamiliar_building_icons() {
    let pack = pack();
    let mut sim = Sim::new(pack.clone(), 2, 0, 1, 2, 21);
    sim.kill_every = (1e9, 1e9);
    sim.building_icon = "bombtarget";
    let mut engine = Engine::new(pack.clone());
    for _ in 0..120 {
        sim.step(0.5);
        engine.ingest(&sim.frame(0), sim.t + 1000.0);
    }
    assert_eq!(engine.identity().era, Some(1), "{:?}", engine.identity().why);
    let seen = engine.world().unwrap().units.iter().filter(|u| u.building && u.status == Status::Alive).count();
    assert!(seen >= 10, "buildings on the map are recognised: {seen}");
}

/// Players can swap the two colours or choose any others.
#[test]
fn finds_out_which_colour_is_whose() {
    use ntl_engine::colours::ColourChoice;
    use ntl_engine::sim::{ALLY, ENEMY};
    let pack = pack();
    let (white, purple, orange) = ([250, 250, 250], [200, 60, 220], [255, 140, 0]);
    // friends, enemies, minutes into the battle, player's team
    for (own, other, minutes, team) in [(ENEMY, ALLY, 0.0, 1), (ENEMY, ALLY, 25.0, 2), (white, purple, 0.0, 2), (orange, white, 25.0, 1), (ALLY, orange, 10.0, 2)] {
        let mut sim = Sim::new(pack.clone(), 1, 0, pack.core.eras.len() - 2, team, 21);
        sim.colours = [own, other];
        while sim.t < minutes * 60.0 {
            sim.step(1.0);
        }
        let mut engine = Engine::new(pack.clone());
        let until = sim.t + 8.0;
        while sim.t < until {
            sim.step(0.4);
            engine.ingest(&sim.frame(0), sim.t + 1000.0);
        }
        let world = engine.world().expect("recognised");
        assert_eq!((world.level, world.variant, world.my_team), (1, 0, team), "{own:?} against {other:?} after {minutes} min: {:?}", engine.identity().why);
        // the next battle, after a restart of the app: right from the first answer
        let mut next = Sim::new(pack.clone(), 0, 0, pack.core.eras.len() - 1, 3 - team, 22);
        next.colours = [own, other];
        let mut again = Engine::new(pack.clone());
        again.set_settings(engine.settings().clone());
        next.step(0.4);
        again.ingest(&next.frame(0), 1.0);
        assert_eq!(again.world().map(|w| (w.level, w.my_team)), Some((0, 3 - team)), "{own:?} against {other:?}, learned");
    }
    // the user's word counts, right or wrong
    let mut sim = Sim::new(pack.clone(), 1, 0, 3, 1, 23);
    let mut engine = Engine::new(pack.clone());
    engine.set_settings(ntl_engine::engine::Settings { colours: ColourChoice::Swapped, ..Default::default() });
    for _ in 0..20 {
        sim.step(0.4);
        engine.ingest(&sim.frame(0), sim.t + 1000.0);
    }
    assert!(engine.identity().why.iter().any(|w| w.contains("your side is red")), "{:?}", engine.identity().why);
}
