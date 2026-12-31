//! Reads the kill feed: what was destroyed, and who did it.
//!
//! A line is always `<who> <verb> <whom>`, in every language the game has.
//! Players are written as `[TAG] Name (Aircraft)`, units of the mission as
//! their name alone or in brackets. The feed never says where it happened.

use crate::pack::Pack;
use std::collections::HashMap;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Killer {
    /// The player's name; empty when a unit of the mission did it.
    pub name: String,
    /// The aircraft in brackets as [`vehicle_key`] writes it.
    pub vehicle: String,
    /// Which side it fights for, when that is certain.
    pub team: Option<u8>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    /// The unit types this can be about (some share a name).
    pub victims: Vec<String>,
    pub by: Killer,
}

/// What the feed's words mean, looked up once.
pub struct Reader {
    /// Aircraft name -> side; `None` when both sides fly it.
    planes: HashMap<String, Option<u8>>,
    /// Unit type -> side.
    units: HashMap<String, u8>,
}

/// A vehicle's name reduced to what is the same in every language: "Су-30СМ2",
/// "苏-30SM2" and "Su-30SM2" all become "su30sm2".
pub fn vehicle_key(name: &str) -> String {
    let mut text = name.to_lowercase();
    for (from, to) in [
        ("миг", "mig"), ("米格", "mig"), ("ミグ", "mig"), ("미그", "mig"), ("苏", "su"), ("蘇", "su"), ("歼轰", "jh"), ("歼", "j"), ("轰", "h"), ("强", "q"),
        ("图", "tu"), ("雅克", "yak"), ("як", "yak"), ("су", "su"), ("ту", "tu"), ("ка", "ka"), ("ми", "mi"), ("ил", "il"),
    ] {
        text = text.replace(from, to);
    }
    text.chars()
        .filter_map(|c| {
            Some(match c {
                'а' => 'a', 'в' => 'v', 'б' => 'b', 'г' => 'g', 'д' => 'd', 'е' => 'e', 'з' => 'z', 'и' => 'i', 'к' => 'k', 'л' => 'l', 'м' => 'm',
                'н' => 'n', 'о' => 'o', 'п' => 'p', 'р' => 'r', 'с' => 's', 'т' => 't', 'у' => 'u', 'ф' => 'f', 'х' => 'h', 'э' => 'e', 'ч' => 'c',
                c if c.is_alphanumeric() => c,
                _ => return None,
            })
        })
        .collect()
}

fn side_of(country: &str) -> u8 {
    if matches!(country, "ussr" | "china") { 1 } else { 2 }
}

impl Reader {
    pub fn new(pack: &Pack) -> Reader {
        let mut planes: HashMap<String, Option<u8>> = HashMap::new();
        for (_, country, _, name) in pack.core.vehicles.values().filter(|v| !v.3.is_empty()) {
            let side = Some(side_of(country));
            planes.entry(vehicle_key(name)).and_modify(|known| *known = known.filter(|_| *known == side)).or_insert(side);
        }
        let mut units = HashMap::new();
        for level in &pack.levels {
            for variant in &level.variants {
                for site in &variant.sites {
                    for unit in &site.units {
                        units.insert(unit.u.clone(), site.team);
                    }
                }
            }
        }
        Reader { planes, units }
    }

    /// Reads one line; `None` when it is not about a ground unit the mission has.
    pub fn read(&self, text: &str, pack: &Pack) -> Option<Line> {
        let victims = parse_kill(text, pack)?;
        let lower = text.to_lowercase();
        let verbs = pack.core.hud.verbs.get("ground")?;
        let at = verbs.iter().filter_map(|verb| lower.find(verb.as_str())).min()?;
        // lower-casing can change a text's length in some alphabets
        let who = if lower.len() == text.len() { text.get(..at) } else { None }.unwrap_or(&lower[..at]).trim();
        Some(Line { victims, by: self.killer(who, pack) })
    }

    fn killer(&self, who: &str, pack: &Pack) -> Killer {
        // "Nick (F-15E)", "[TAG] Nick (F-15E)", "(T-80BVM)", "\"Smerch\" MLRS", "\"S-300\" (5N63S)"
        let bare = who.trim_matches(|c: char| c == '(' || c == ')').to_lowercase();
        for name in [who.to_lowercase(), bare] {
            if let Some(ids) = pack.core.hud.names.get(name.trim()) {
                return Killer { team: ids.iter().find_map(|id| self.units.get(id)).copied(), ..Killer::default() };
            }
        }
        let Some((name, vehicle)) = last_brackets(who) else { return Killer { name: who.to_string(), ..Killer::default() } };
        let vehicle = vehicle_key(vehicle);
        let team = self.planes.get(&vehicle).copied().flatten();
        Killer { name: name.trim().to_string(), vehicle, team }
    }

    /// The aircraft's name in the feed, from the game's own id for it.
    pub fn plane_of(pack: &Pack, id: &str) -> Option<String> {
        let vehicles = &pack.core.vehicles;
        vehicles.get(id).or_else(|| vehicles.get(&id.replace('-', "_"))).map(|v| vehicle_key(&v.3)).filter(|key| !key.is_empty())
    }
}

/// Splits "Nick (MiG-29 (9-13))" into the name and what is in the last brackets.
fn last_brackets(text: &str) -> Option<(&str, &str)> {
    let end = text.rfind(')')?;
    let mut depth = 0;
    for (at, c) in text[..=end].char_indices().rev() {
        match c {
            ')' => depth += 1,
            '(' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return Some((&text[..at], &text[at + 1..end]));
        }
    }
    None
}

/// Reads one kill-feed line. Returns the ids of the destroyed ground unit
/// type, or `None` when the line is not a ground kill we recognise.
pub fn parse_kill(text: &str, pack: &Pack) -> Option<Vec<String>> {
    let lower = text.to_lowercase();
    let hud = &pack.core.hud;
    let verbs = hud.verbs.get("ground").map(Vec::as_slice).unwrap_or(&[]);
    // "<killer> destroyed <victim>": the victim follows the verb.
    let mut victim_part: Option<&str> = None;
    for verb in verbs {
        if let Some(at) = lower.find(verb.as_str()) {
            victim_part = Some(&lower[at + verb.len()..]);
            break;
        }
    }
    let victim = victim_part?
        .trim()
        .trim_matches(|c: char| c == '.' || c == '!' || c == ':')
        .trim();
    if victim.is_empty() {
        return None;
    }
    if let Some(ids) = hud.names.get(victim).or_else(|| hud.names.get(victim.trim_matches(|c: char| c == '(' || c == ')'))) {
        return Some(ids.clone());
    }
    // Otherwise the longest known name contained in the victim part.
    hud.names
        .iter()
        .filter(|(name, _)| name.len() >= 3 && victim.contains(name.as_str()))
        .max_by_key(|(name, _)| name.len())
        .map(|(_, ids)| ids.clone())
}

/// Works out which name in the feed is the player's own. The game's page does
/// not say it, but the player can only be somebody who flies what the player
/// flies, and whose victims stood where the player had put the mark.
#[derive(Debug, Default)]
pub struct Pilot {
    /// The player's aircraft: (name in the feed, from, until).
    planes: Vec<(String, f64, f64)>,
    odds: HashMap<String, f64>,
}

/// Weapons that are still flying when the player has already changed aircraft.
const FLIGHT_S: f64 = 240.0;

impl Pilot {
    pub fn flies(&mut self, plane: Option<String>, now: f64) {
        let Some(plane) = plane else { return };
        match self.planes.last_mut() {
            Some(last) if last.0 == plane => last.2 = now,
            _ => self.planes.push((plane, now, now)),
        }
    }

    /// One more line by `killer`. `on_mark`: whether a unit of that type stood where
    /// the player's mark had been (`None` when there was no mark).
    pub fn saw(&mut self, killer: &Killer, at: f64, on_mark: Option<bool>) {
        if killer.name.is_empty() || self.planes.is_empty() {
            return;
        }
        // a few other people fly the same aircraft
        let odds = self.odds.entry(killer.name.clone()).or_insert(-1.4);
        let mine = self.planes.iter().any(|(plane, from, until)| *plane == killer.vehicle && at > *from - 5.0 && at < *until + FLIGHT_S);
        *odds += match (mine, on_mark) {
            (false, _) => -8.0,
            // others hit a type the player had marked too, but not every time
            (true, Some(true)) => 1.2,
            (true, Some(false)) => -1.8,
            (true, None) => 0.1,
        };
        *odds = odds.clamp(-12.0, 8.0);
    }

    /// How likely each name is the player's (0..1).
    pub fn chance(&self, name: &str) -> f64 {
        let Some(odds) = self.odds.get(name) else { return if self.planes.is_empty() { 0.0 } else { 0.1 } };
        // there is only one player
        let rivals: f64 = self.odds.iter().filter(|(n, _)| *n != name).map(|(_, o)| o.exp()).sum();
        let weight = odds.exp();
        weight / (weight + rivals + 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aircraft_names_are_the_same_in_every_language() {
        for name in ["Su-30SM2", "Су-30СМ2", "苏-30SM2", "SU 30SM2"] {
            assert_eq!(vehicle_key(name), "su30sm2", "{name}");
        }
        assert_eq!(vehicle_key("МиГ-29СМТ"), "mig29smt");
        assert_eq!(vehicle_key("歼-16"), vehicle_key("J-16"));
        assert_eq!(vehicle_key("☢F-15E"), "f15e");
    }

    #[test]
    fn brackets_inside_brackets_belong_to_the_aircraft() {
        assert_eq!(last_brackets("=A= Nick (MiG-29 (9-13))"), Some(("=A= Nick ", "MiG-29 (9-13)")));
        assert_eq!(last_brackets("(T-80BVM)"), Some(("", "T-80BVM")));
        assert_eq!(last_brackets("Nick"), None);
    }

    #[test]
    fn finds_the_player_among_people_with_the_same_aircraft() {
        let mut pilot = Pilot::default();
        pilot.flies(Some("f15e".into()), 0.0);
        let by = |name: &str, vehicle: &str| Killer { name: name.into(), vehicle: vehicle.into(), team: Some(2) };
        for t in 0..5 {
            pilot.flies(Some("f15e".into()), 60.0 * t as f64);
            pilot.saw(&by("me", "f15e"), 60.0 * t as f64, Some(true));
            pilot.saw(&by("wingman", "f15e"), 60.0 * t as f64, Some(t == 2));
            pilot.saw(&by("somebody", "f16c"), 60.0 * t as f64, Some(true));
        }
        assert!(pilot.chance("me") > 0.9, "{}", pilot.chance("me"));
        assert!(pilot.chance("wingman") < 0.1 && pilot.chance("somebody") < 0.01);
        // the same name in another aircraft, which the player now flies too
        pilot.flies(Some("f16c".into()), 400.0);
        pilot.saw(&by("me", "f16c"), 420.0, None);
        assert!(pilot.chance("me") > 0.9);
        // somebody seen in an aircraft the player does not fly is somebody else
        pilot.saw(&by("wingman", "a10c"), 430.0, None);
        assert!(pilot.chance("wingman") < 0.01);
    }
}
