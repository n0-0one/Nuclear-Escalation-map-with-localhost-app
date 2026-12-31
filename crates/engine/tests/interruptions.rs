//! What the game does in the middle of a real battle and a simulator does not
//! by itself: answers get lost, the map is "not valid" for a while, its counter
//! goes up on a change of aircraft, the player leaves and comes back.
//! None of that may cost what the app already knows - and nothing of the last
//! battle may leak into the next one.

use ntl_engine::sim::Sim;
use ntl_engine::telemetry::Frame;
use ntl_engine::world::{Proof, Status};
use ntl_engine::{Engine, Pack};
use std::path::PathBuf;
use std::sync::Arc;

fn pack() -> Arc<Pack> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    Arc::new(Pack::load(&dir).expect("data pack loads"))
}

/// The app next to a running game. The feed's numbers go on from battle to battle.
struct Table {
    pack: Arc<Pack>,
    sim: Sim,
    engine: Engine,
    now: f64,
    /// Added to the simulator's message numbers.
    first_id: i64,
    read: i64,
}

impl Table {
    fn sit_down(seed: u64) -> Table {
        let pack = pack();
        Table { sim: battle(&pack, seed), engine: Engine::new(pack.clone()), pack, now: 5000.0, first_id: 0, read: 0 }
    }

    fn frame(&mut self) -> Frame {
        let mut frame = self.sim.frame(self.read);
        self.read = self.sim.last_hud_id();
        for line in &mut frame.hud {
            line.id += self.first_id;
        }
        frame
    }

    /// Plays on; `edit` changes what the game answers.
    fn play(&mut self, seconds: f64, mut edit: impl FnMut(&mut Frame)) {
        let end = self.now + seconds;
        while self.now < end {
            self.sim.step(0.4);
            self.now += 0.4;
            let mut frame = self.frame();
            edit(&mut frame);
            self.engine.ingest(&frame, self.now);
        }
    }

    /// The battle goes on without the app (or the player) looking.
    fn away(&mut self, seconds: f64) {
        self.play(seconds, |frame| {
            frame.map_info = Some(None);
            frame.objects = Some(Vec::new());
            frame.hud.clear();
        });
    }

    fn next_battle(&mut self, seed: u64) {
        self.first_id += self.sim.last_hud_id();
        self.read = 0;
        self.sim = battle(&self.pack, seed);
    }

    /// (called destroyed, of those really alive, marked by hand)
    fn calls(&self) -> (usize, usize, usize) {
        let Some(world) = self.engine.world() else { return (0, 0, 0) };
        let gone: Vec<_> = world.units.iter().filter(|u| u.status == Status::Destroyed).collect();
        let marked = gone.iter().filter(|u| u.proof == Proof::Manual).count();
        let wrong = gone
            .iter()
            .filter(|u| u.proof != Proof::Manual)
            .filter(|u| self.sim.units.iter().any(|s| s.site == u.site && s.slot == u.slot && s.alive))
            .count();
        (gone.len(), wrong, marked)
    }
}

fn battle(pack: &Arc<Pack>, seed: u64) -> Sim {
    let level = pack.levels.iter().position(|l| l.id == "northern_islands").unwrap();
    let mut sim = Sim::new(pack.clone(), level, 0, pack.core.eras.len() - 1, 2, seed);
    sim.kill_every = (6.0, 14.0);
    sim
}

/// A battle ten minutes in, with one site marked by hand.
fn ten_minutes_in() -> (Table, usize, usize) {
    let mut table = Table::sit_down(5);
    table.play(600.0, |_| {});
    let site = (0..500).find(|&s| table.engine.world().unwrap().units.iter().any(|u| u.site == s && u.team == 1)).unwrap();
    table.engine.mark(site, None, Some(true));
    let (gone, _, marked) = table.calls();
    assert!(gone >= 10 && marked >= 1, "there is something to lose: {gone}, {marked} by hand");
    (table, gone, marked)
}

#[test]
fn lost_and_empty_answers_cost_nothing() {
    let (mut table, gone, marked) = ten_minutes_in();
    let mut first = true;
    table.play(0.4, |frame| frame.objects = Some(Vec::new()));
    assert_eq!(table.calls().0, gone, "one empty list");
    table.play(0.8, |frame| *frame = Frame::default());
    assert_eq!(table.engine.snapshot().link, "battle", "two lost answers do not mean the game was closed");
    table.play(30.0, |frame| {
        if std::mem::take(&mut first) {
            frame.objects.as_mut().unwrap().retain(|o| o.icon == "Player");
        }
    });
    let (after, wrong, by_hand) = table.calls();
    assert!(after >= gone && by_hand == marked, "{gone} -> {after}, by hand {marked} -> {by_hand}");
    assert!(wrong <= 1, "{wrong} wrong calls");
}

#[test]
fn a_map_that_is_not_valid_does_not_end_the_battle() {
    let (mut table, gone, marked) = ten_minutes_in();
    table.play(90.0, |frame| frame.map_info = Some(None));
    let (after, wrong, by_hand) = table.calls();
    assert_eq!(table.engine.snapshot().link, "battle");
    assert!(after >= gone && by_hand == marked, "{gone} -> {after}, by hand {marked} -> {by_hand}");
    assert!(wrong <= 1, "{wrong} wrong calls");
}

#[test]
fn a_change_of_aircraft_keeps_the_battle() {
    let (mut table, gone, marked) = ten_minutes_in();
    table.away(12.0);
    table.sim.generation += 1; // seen in recordings of real battles
    table.play(40.0, |_| {});
    let (after, wrong, by_hand) = table.calls();
    assert!(after >= gone && by_hand == marked, "{gone} -> {after}, by hand {marked} -> {by_hand}");
    assert!(wrong <= 1, "{wrong} wrong calls");
}

#[test]
fn coming_back_to_the_same_battle_brings_everything_back() {
    let (mut table, gone, marked) = ten_minutes_in();
    table.away(100.0);
    assert_eq!(table.engine.snapshot().link, "menu");
    table.play(60.0, |_| {});
    let (after, wrong, by_hand) = table.calls();
    assert!(after >= gone && by_hand == marked, "{gone} -> {after}, by hand {marked} -> {by_hand}");
    assert!(wrong * 10 <= after, "{wrong} of {after} wrong");
}

#[test]
fn nothing_leaks_into_the_next_battle() {
    for (seed, minutes) in [(77, 0.0), (78, 15.0)] {
        let (mut table, _, _) = ten_minutes_in();
        table.away(60.0);
        table.next_battle(seed);
        while table.sim.t < minutes * 60.0 {
            table.sim.step(0.4);
        }
        table.read = 0;
        for limit in [3.0, 27.0, 90.0] {
            table.play(limit, |_| {});
            let (gone, wrong, by_hand) = table.calls();
            assert_eq!(by_hand, 0, "marks belong to one battle");
            assert!(wrong <= 1 + gone / 10, "joined after {minutes} min, {limit} s later: {wrong} of {gone} wrong");
        }
    }
}

/// Closing the app (an update, a crash) and starting it again a minute later.
#[test]
fn restarting_the_app_in_a_battle_loses_nothing() {
    let restart = |table: &mut Table| {
        let kept = serde_json::to_string(&table.engine.keepsake().expect("a battle to keep")).unwrap();
        table.engine = Engine::new(table.pack.clone());
        table.engine.expect(Some(serde_json::from_str(&kept).unwrap()));
        table.now = 3.0; // a new clock
        table.read = 0;
    };
    let (mut table, gone, marked) = ten_minutes_in();
    restart(&mut table);
    table.play(5.0, |_| {});
    let (after, wrong, by_hand) = table.calls();
    println!("{gone} known before the restart, {after} five seconds after it, {wrong} wrong");
    assert!(after * 20 >= gone * 19 && by_hand == marked, "{gone} -> {after}, by hand {marked} -> {by_hand}");
    assert!(wrong * 20 <= after, "{wrong} of {after} wrong");
    table.play(60.0, |_| {});
    assert!(table.calls().0 >= gone, "and it goes on from there");

    // the same file next to another battle
    restart(&mut table);
    table.next_battle(77);
    for limit in [3.0, 60.0] {
        table.play(limit, |_| {});
        let (gone, wrong, by_hand) = table.calls();
        assert_eq!(by_hand, 0, "marks belong to one battle");
        assert!(wrong <= 1 + gone / 10, "{limit} s in: {wrong} of {gone} wrong");
    }
}

/// The app is started in the middle of a battle: the feed still has what happened before.
#[test]
fn reads_what_the_feed_says_about_the_time_before() {
    let known = |with_history: bool| {
        let mut table = Table::sit_down(9);
        while table.sim.t < 900.0 {
            table.sim.step(0.4);
        }
        table.read = if with_history { 0 } else { table.sim.last_hud_id() };
        table.play(60.0, |_| {});
        table.calls()
    };
    let (without, with) = (known(false), known(true));
    println!("a minute after starting the app 15 minutes in: {without:?} without the feed's past, {with:?} with it");
    assert!(with.0 > without.0, "the past helps");
    assert!(with.1 * 10 <= with.0, "{} of {} wrong", with.1, with.0);
}

/// The feed may only hold the last battle's lines when the app starts.
#[test]
fn does_not_blame_this_battle_for_the_last_one() {
    let mut table = Table::sit_down(5);
    while table.sim.t < 900.0 {
        table.sim.step(0.4);
    }
    let old = table.frame().hud;
    assert!(old.len() > 30);
    table.next_battle(99);
    table.sim.kill_every = (40.0, 60.0);
    let mut old = Some(old);
    table.play(35.0, |frame| {
        if let Some(lines) = old.take() {
            frame.hud = lines;
        }
    });
    let (gone, wrong, _) = table.calls();
    assert!(wrong == 0, "{wrong} of {gone} calls come from the battle before");
}

#[test]
fn the_end_of_a_demo_is_the_end_at_once() {
    let mut table = Table::sit_down(5);
    table.play(40.0, |_| {});
    assert_eq!(table.engine.snapshot().link, "battle");
    table.engine.leave_game();
    let after = table.engine.snapshot();
    assert_eq!((after.link, after.unknown_map, after.contacts.len()), ("offline", false, 0));
    // the battle that follows is recognised as ever
    (table.sim, table.read) = (battle(&table.pack, 6), 0);
    table.play(40.0, |_| {});
    assert!(table.engine.snapshot().link == "battle" && table.engine.world().is_some());
}

#[test]
fn a_restarted_game_is_read_from_its_first_message() {
    let (mut table, _, _) = ten_minutes_in();
    let last = table.sim.last_hud_id();
    table.play(20.0, |frame| *frame = Frame::default());
    assert_eq!(table.engine.snapshot().link, "offline");
    table.sim = battle(&table.pack, 31);
    table.read = 0;
    table.first_id = 0;
    table.play(200.0, |_| {});
    assert!(table.sim.last_hud_id() < last, "the numbers started again");
    let (gone, wrong, by_hand) = table.calls();
    assert!(gone >= 5 && by_hand == 0, "{gone} recognised, {by_hand} old marks");
    assert!(wrong <= 1, "{wrong} wrong");
}

/// Started while the game says "no map" although a battle is on.
#[test]
fn finds_the_map_from_its_runways() {
    let mut table = Table::sit_down(5);
    table.play(20.0, |frame| frame.map_info = Some(None));
    let snapshot = table.engine.snapshot();
    assert_eq!(snapshot.battle.level.as_deref(), Some("northern_islands"));
    assert_eq!(snapshot.battle.team, Some(2));
}

/// Lines as the game writes them, invisible marks included.
#[test]
fn reads_kills_from_every_kind_of_client() {
    use ntl_engine::{telemetry::parse_hudmsg, feed::parse_kill};
    let pack = pack();
    for (line, unit) in [
        ("Nick\u{a0}(F-15E) destroyed Gepard 1A2", "germ_flakpz_1a2_gepard"),
        ("Nick\u{a0}(F-15E) zniszczył M48", "us_m48a1_patton_iii"),
        ("Nick\u{a0}(F-15E) уничтожил Pantsir-S1", "ussr_pantsyr_s1"),
        ("Nick\u{a0}(F-15E) 击\u{200b}毁\u{200b}了 T-80BVM", "ussr_t_80bvm"),
        ("Nick\u{a0}(F-15E) 击\u{200b}毁\u{200b}了 铠\u{200b}甲\u{200b}-S1", "ussr_pantsyr_s1"),
    ] {
        let page = serde_json::json!({"events": [], "damage": [{"id": 1, "msg": line, "time": 5}]}).to_string();
        let read = parse_hudmsg(&page).unwrap().remove(0);
        let ids = parse_kill(&read.text, &pack).unwrap_or_default();
        assert!(ids.iter().any(|id| id == unit), "{line}: {ids:?}");
    }
    // missiles shot down are not targets
    for line in ["Nick (F-35A) destroyed 48n6dm", "2S6 shot down weapons/us_agm_154c1_jsow/short", "Nick (Su-30SM2) destroyed 380mm_aster_30"] {
        assert_eq!(parse_kill(line, &pack), None, "{line}");
    }
}

#[test]
fn another_blast_radius_costs_nothing() {
    let (mut table, gone, marked) = ten_minutes_in();
    let mut settings = table.engine.settings().clone();
    settings.strike_radius_m += 1500.0;
    table.engine.set_settings(settings);
    assert_eq!((table.calls().0, table.calls().2), (gone, marked));
}

/// Joined late: what the feed says about the past did not just happen.
#[test]
fn old_kills_keep_their_time() {
    let mut table = Table::sit_down(9);
    while table.sim.t < 900.0 {
        table.sim.step(0.4);
    }
    table.read = 0;
    table.play(20.0, |_| {});
    let oldest = table.engine.snapshot().suspects.iter().map(|s| s.ago_s).fold(0.0, f64::max);
    assert!(oldest > 300.0, "the oldest open kill is {oldest} s old, after 15 minutes of battle");
}
