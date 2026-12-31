//! Measures how good the engine is, against simulated battles where the truth
//! is known: how fast and how surely the battle is recognised, and how many of
//! the destroyed targets are found, how soon, and how many calls are wrong.
//!
//!   cargo run --release -p ntl-engine --example measure -- [battle|dead|speed] [all] [-v]
//!
//! Without "all" it takes every fourth battle, which is enough to see a change.

use ntl_engine::sim::{Buildings, Sim, ALLY, ENEMY};
use ntl_engine::world::{Status, BUILDING_SLOT};
use ntl_engine::{Engine, Pack};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

type Setup = fn(&mut Sim);

fn real(sim: &mut Sim) {
    sim.spot_delay_s = 8.0;
    sim.blind_chance = 0.03;
    sim.position_error_m = 25.0;
    sim.kill_every = (10.0, 26.0);
    sim.raids = true;
    sim.visible_kill_bias = 0.4;
    sim.nuke_every = 170.0;
    sim.own_attacks = true;
    sim.ai_killers = 0.2;
    sim.shot_down_every = 20.0;
    sim.placeholders = 1;
}
fn swapped(sim: &mut Sim) {
    real(sim);
    sim.colours = [ENEMY, ALLY];
}
fn custom(sim: &mut Sim) {
    real(sim);
    sim.colours = [[250, 250, 250], [200, 60, 220]]; // white friends, purple enemies
}
fn grey_airfields(sim: &mut Sim) {
    real(sim);
    sim.neutral_airfields = true;
}

/// (seconds until right for good, seconds spent wrong after the first answer)
fn recognise(pack: &Arc<Pack>, case: (usize, usize, u8, usize), join: f64, setup: Setup) -> (Option<f64>, f64, String) {
    let (level, variant, team, era) = case;
    let mut sim = Sim::new(pack.clone(), level, variant, era, team, (level * 100 + variant * 10 + era) as u64 + team as u64);
    setup(&mut sim);
    while sim.t < join {
        sim.step(1.0);
    }
    let mut engine = Engine::new(pack.clone());
    let mut hud = 0;
    let (mut right_since, mut wrong) = (None, 0.0);
    while sim.t < join + 40.0 {
        sim.step(0.4);
        engine.ingest(&sim.frame(hud), sim.t + 1000.0);
        hud = sim.last_hud_id();
        let shown = engine.world().map(|w| (w.level, w.variant, w.my_team, w.era));
        if shown == Some((level, variant, team, era)) {
            right_since.get_or_insert(sim.t - join);
        } else {
            right_since = None;
            if shown.is_some() {
                wrong += 0.4;
            }
        }
    }
    (right_since, wrong, engine.identity().why.join(" "))
}

struct Dead {
    known: usize,
    could: usize,
    found: usize,
    wrong: usize,
    soon: usize,
    own: usize,
    own_found: usize,
    /// Losses per site, when it does not matter which unit it was: (right, all).
    sites: (usize, usize),
    /// (how it was decided, vehicle or building) -> (right, wrong)
    how: std::collections::BTreeMap<(&'static str, bool), (usize, usize)>,
    /// (in sight when destroyed, the player's own kill, building) -> (all, found)
    kind: std::collections::BTreeMap<(bool, bool, bool), (usize, usize)>,
}

fn battle(pack: &Arc<Pack>, seed: u64, join: f64, play: f64, mode: Buildings) -> Dead {
    let team = 1 + (seed % 2) as u8;
    let mut sim = Sim::new(pack.clone(), (seed as usize) % pack.levels.len(), 0, 3 + (seed % 5) as usize, team, seed);
    real(&mut sim);
    sim.buildings = mode;
    while sim.t < join {
        sim.step(1.0);
    }
    sim.forget_ranges();
    let mut engine = Engine::new(pack.clone());
    // the game hands out the feed's past as well
    let mut hud = 0;
    let mut died: HashMap<(u16, u16), f64> = HashMap::new();
    let mut soon = 0;
    let mut own: Vec<(u16, u16)> = Vec::new();
    while sim.t < join + play {
        let before = sim.last_hud_id();
        sim.step(0.5);
        let frame = sim.frame(hud);
        let mine = frame.hud.iter().filter(|l| l.id > before && l.text.starts_with("=NTL=")).count();
        for unit in sim.units.iter().filter(|u| u.team != team) {
            let key = (unit.site, unit.slot);
            if unit.alive {
                died.remove(&key);
            } else if !died.contains_key(&key) && unit.died_at >= join {
                died.insert(key, sim.t);
                if mine > 0 && unit.died_at >= sim.t - 0.6 {
                    own.push(key);
                }
            }
        }
        hud = sim.last_hud_id();
        engine.ingest(&frame, sim.t + 1000.0);
        let Some(world) = engine.world() else { continue };
        for (key, at) in &died {
            if (sim.t - at - 20.0).abs() < 0.26 && world.units.iter().any(|u| (u.site, u.slot) == *key && u.status == Status::Destroyed) {
                soon += 1;
            }
        }
    }
    let mut out = Dead { known: 0, could: 0, found: 0, wrong: 0, soon, own: 0, own_found: 0, sites: (0, 0), how: Default::default(), kind: Default::default() };
    let Some(world) = engine.world() else { return out };
    for unit in sim.units.iter().filter(|u| u.team != team) {
        let ours = world.units.iter().find(|u| (u.site, u.slot) == (unit.site, unit.slot) && u.status == Status::Destroyed);
        let called = ours.is_some();
        if let (Some(ours), true, true) = (ours, unit.alive, std::env::args().any(|a| a == "why")) {
            let index = world.units.iter().position(|u| std::ptr::eq(u, ours)).unwrap();
            println!("  wrong: {:<9} {}", world.how(ours), world.explain(index, sim.t + 1000.0));
        }
        if let (None, false, true, true) = (ours, unit.alive, unit.died_in_sight, std::env::args().any(|a| a == "why")) {
            if let Some(u) = world.units.iter().find(|u| (u.site, u.slot) == (unit.site, unit.slot)) {
                println!("  not found: {} died {:.1} s ago, last seen {:.1} s ago, {:?}, lost {:?}, chance {}", unit.id, sim.t - unit.died_at, sim.t + 1000.0 - u.seen_at, u.status, u.lost_at.map(|l| sim.t + 1000.0 - l), world.chance_of(u.site, u.slot));
            }
        }
        if let Some(ours) = ours {
            let entry = out.how.entry((world.how(ours), ours.building)).or_default();
            *(if unit.alive { &mut entry.1 } else { &mut entry.0 }) += 1;
        }
        out.known += usize::from(!unit.alive);
        if !unit.alive {
            let entry = out.kind.entry((unit.died_in_sight, own.contains(&(unit.site, unit.slot)), unit.slot >= BUILDING_SLOT)).or_default();
            entry.0 += 1;
            entry.1 += usize::from(called);
        }
        out.could += usize::from(!unit.alive && (unit.in_range_s >= 40.0 || unit.slot >= BUILDING_SLOT));
        out.found += usize::from(!unit.alive && called);
        out.wrong += usize::from(unit.alive && called);
        if own.contains(&(unit.site, unit.slot)) && !unit.alive {
            out.own += 1;
            out.own_found += usize::from(called);
        }
    }
    let vague = world.vague_losses();
    let count = |site: u16, called: bool| {
        if called {
            world.units.iter().filter(|u| u.site == site && u.status == Status::Destroyed).count() + vague.iter().filter(|v| v.0 == site).map(|v| v.1 as usize).sum::<usize>()
        } else {
            sim.units.iter().filter(|u| u.site == site && !u.alive).count()
        }
    };
    for site in 0..pack.levels[sim.level].variants[0].sites.len() as u16 {
        if sim.units.iter().any(|u| u.site == site && u.team != team) {
            let (dead, told) = (count(site, false), count(site, true));
            out.sites.0 += dead.min(told);
            out.sites.1 += dead;
        }
    }
    out.could = died.len().max(out.could);
    out
}

fn parallel<T: Send, R: Send>(items: Vec<T>, work: impl Fn(T) -> R + Sync) -> Vec<R> {
    let queue = std::sync::Mutex::new(items.into_iter().enumerate().collect::<Vec<_>>());
    let done = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()) {
            scope.spawn(|| loop {
                let Some((index, item)) = queue.lock().unwrap().pop() else { break };
                let result = work(item);
                done.lock().unwrap().push((index, result));
            });
        }
    });
    let mut done = done.into_inner().unwrap();
    done.sort_by_key(|d| d.0);
    done.into_iter().map(|d| d.1).collect()
}

fn main() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let pack = Arc::new(Pack::load(&dir).expect("data pack loads"));
    let asked = |word: &str| std::env::args().skip(1).any(|a| a == word);
    let (verbose, every) = (asked("-v"), if asked("all") { 1 } else { 4 });
    let everything = !["battle", "dead", "speed"].into_iter().any(asked);
    if everything || asked("speed") {
        speed(&pack);
    }
    if everything || asked("battle") {
        recognising(&pack, verbose, every);
    }
    if everything || asked("dead") {
        destroyed(&pack, verbose, 24 / every as u64 * 2);
    }
}

/// How long the engine works on one answer of the game, over a 40-minute battle.
fn speed(pack: &Arc<Pack>) {
    let mut sim = Sim::new(pack.clone(), 1, 0, 7, 1, 5);
    real(&mut sim);
    let mut engine = Engine::new(pack.clone());
    let (mut hud, mut took, mut drawn) = (0, Vec::new(), Vec::new());
    while sim.t < 2400.0 {
        sim.step(0.4);
        let frame = sim.frame(hud);
        hud = sim.last_hud_id();
        let from = std::time::Instant::now();
        engine.ingest(&frame, sim.t + 1000.0);
        took.push(from.elapsed().as_secs_f64() * 1000.0);
        let from = std::time::Instant::now();
        std::hint::black_box(serde_json::to_string(&engine.snapshot()).unwrap().len());
        drawn.push(from.elapsed().as_secs_f64() * 1000.0);
    }
    for (what, list) in [("one answer of the game", &mut took), ("one picture for the interface", &mut drawn)] {
        let mean = list.iter().sum::<f64>() / list.len() as f64;
        list.sort_by(f64::total_cmp);
        println!("{what:<34} {mean:.2} ms on average, {:.2} ms for the slowest in a hundred, {:.2} ms at most", list[list.len() * 99 / 100], list[list.len() - 1]);
    }
}

fn recognising(pack: &Arc<Pack>, verbose: bool, every: usize) {
    println!("RECOGNISING THE BATTLE                               right   median    90 %   wrong shown");
    let setups: [(&str, f64, Setup); 6] = [
        ("joined at the start", 0.0, real),
        ("joined after 30 minutes", 1800.0, real),
        ("friend and enemy colours swapped, at the start", 0.0, swapped),
        ("colours of the player's own choice", 0.0, custom),
        ("own colours, after 30 minutes", 1800.0, custom),
        ("grey airfields, after 30 minutes", 1800.0, grey_airfields),
    ];
    for (name, join, setup) in setups {
        let mut cases = Vec::new();
        for level in 0..pack.levels.len() {
            for variant in 0..2 {
                for team in 1..=2u8 {
                    for era in 0..pack.core.eras.len() {
                        cases.push((level, variant, team, era));
                    }
                }
            }
        }
        let cases: Vec<_> = cases.into_iter().enumerate().filter(|(i, _)| (i + i / 8) % every == 0).map(|c| c.1).collect();
        let all = cases.len();
        let results = parallel(cases.clone(), |case| recognise(pack, case, join, setup));
        let mut times: Vec<f64> = results.iter().filter_map(|r| r.0).collect();
        times.sort_by(f64::total_cmp);
        let at = |share: f64| times.get((all as f64 * share) as usize).map_or("  -".into(), |t| format!("{t:>5.1} s"));
        println!("{name:<50} {:>3}/{all}  {}  {}  {:>5.1} s", times.len(), at(0.5), at(0.9), results.iter().map(|r| r.1).sum::<f64>() / all as f64);
        if verbose {
            for (case, r) in cases.iter().zip(&results).filter(|(_, r)| r.0.is_none()).take(6) {
                println!("      {case:?}: {}", r.2);
            }
        }
    }
}

fn destroyed(pack: &Arc<Pack>, verbose: bool, battles: u64) {
    println!("DESTROYED ENEMY TARGETS                              found   of all   per site   in 20 s   own kills   wrong calls");
    for (name, join, play, mode) in [
        ("from the start, 20 minutes", 0.0, 1200.0, Buildings::Detected),
        ("joined after 20 minutes, 7 minutes later", 1200.0, 420.0, Buildings::Detected),
        ("from the start, the game draws no buildings", 0.0, 1200.0, Buildings::Hidden),
    ] {
        let results = parallel((0..battles).collect(), |k| battle(pack, 300 + k, join, play, mode));
        let sum = |f: fn(&Dead) -> usize| results.iter().map(f).sum::<usize>();
        let (known, found, wrong, could, soon, own, own_found) = (sum(|d| d.known), sum(|d| d.found), sum(|d| d.wrong), sum(|d| d.could), sum(|d| d.soon), sum(|d| d.own), sum(|d| d.own_found));
        println!(
            "{name:<50} {found:>5}   {:>4.0} %   {:>6.0} %   {:>5.0} %   {:>6.0} %   {:>4.1} % ({wrong})",
            100.0 * found as f64 / known.max(1) as f64,
            100.0 * sum(|d| d.sites.0) as f64 / sum(|d| d.sites.1).max(1) as f64,
            100.0 * soon as f64 / could.max(1) as f64,
            100.0 * own_found as f64 / own.max(1) as f64,
            100.0 * wrong as f64 / (found + wrong).max(1) as f64
        );
        if verbose {
            let mut how: std::collections::BTreeMap<(&str, bool), (usize, usize)> = Default::default();
            for (key, (right, wrong)) in results.iter().flat_map(|r| &r.how) {
                let entry = how.entry(*key).or_default();
                entry.0 += right;
                entry.1 += wrong;
            }
            let mut kind: std::collections::BTreeMap<(bool, bool, bool), (usize, usize)> = Default::default();
            for (key, (all, found)) in results.iter().flat_map(|r| &r.kind) {
                let entry = kind.entry(*key).or_default();
                entry.0 += all;
                entry.1 += found;
            }
            for ((sight, own, building), (all, found)) in kind {
                println!("      {} {} {} {found:>4} of {all:>4} found", if sight { "in sight    " } else { "out of sight" }, if own { "own   " } else { "others" }, if building { "buildings" } else { "vehicles " });
            }
            for ((how, building), (right, wrong)) in how {
                println!("      {how:<9} {:<9} right {right:>4}  wrong {wrong:>3}", if building { "buildings" } else { "vehicles" });
            }
        }
    }
}
