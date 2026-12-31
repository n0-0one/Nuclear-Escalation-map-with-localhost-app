//! What the interface can ask of the engine, whatever runs it: the desktop app
//! (`host.rs`) or a web page (`crates/web`).

use crate::engine::Engine;
use crate::pack::Pack;
use crate::sim::Sim;
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;

#[derive(Debug, Deserialize)]
struct DemoArgs {
    level: String,
    #[serde(default)]
    variant: Option<String>,
    #[serde(default)]
    era: Option<String>,
    #[serde(default = "team_one")]
    team: u8,
    #[serde(default = "speed_one")]
    speed: f64,
}
fn team_one() -> u8 {
    1
}
fn speed_one() -> f64 {
    1.0
}

#[derive(Debug, Deserialize)]
struct MarkArgs {
    site: u16,
    #[serde(default)]
    slot: Option<u16>,
    /// true = destroyed, false = alive, absent = forget the manual mark.
    #[serde(default)]
    destroyed: Option<bool>,
}

/// Commands that only concern the engine. None: not one of them.
pub fn command(engine: &mut Engine, name: &str, args: &Value) -> Option<Result<Value, String>> {
    let done = match name {
        "set_settings" => serde_json::from_value(args.clone()).map_err(|e| e.to_string()).map(|settings| {
            engine.set_settings(settings);
            json!(engine.settings())
        }),
        "mark" => MarkArgs::deserialize(args).map_err(|e| e.to_string()).map(|mark| {
            engine.mark(mark.site, mark.slot, mark.destroyed);
            Value::Null
        }),
        "capture" => args.get("site").and_then(Value::as_u64).ok_or_else(|| "site missing".to_string()).map(|site| {
            let team = args.get("team").and_then(Value::as_u64).map(|t| t as u8).filter(|t| (1..=2).contains(t));
            engine.capture(site as u16, team);
            Value::Null
        }),
        _ => return None,
    };
    Some(done)
}

/// A demo battle and how fast it goes.
pub fn demo(pack: &Arc<Pack>, args: &Value, seed: u64) -> Result<(Sim, f64), String> {
    let demo = DemoArgs::deserialize(args).map_err(|e| e.to_string())?;
    let level = pack.levels.iter().position(|l| l.id == demo.level).ok_or("Unknown map")?;
    let variant = demo.variant.as_deref().and_then(|v| pack.levels[level].variants.iter().position(|x| x.id == v)).unwrap_or(0);
    let era = demo.era.as_deref().and_then(|e| pack.era_index(e)).unwrap_or(pack.core.eras.len() - 1);
    let team = if demo.team == 2 { 2 } else { 1 };
    Ok((Sim::new(pack.clone(), level, variant, era, team, seed), demo.speed.clamp(0.25, 20.0)))
}

/// Lets a demo battle go on. In small steps, so that fast-forward stays stable.
pub fn advance(sim: &mut Sim, seconds: f64) {
    let mut left = seconds;
    while left > 0.0 {
        sim.step(left.min(0.4));
        left -= 0.4;
    }
}
