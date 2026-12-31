//! Which colour on the game's map is whose.
//!
//! Usually friends are blue and enemies red, but players can set any colours
//! they like, or have the two the other way round. So icons are sorted by
//! colour first, and what the colours mean is decided from the battle itself:
//! the player's own side is on the map completely, the enemy only where
//! somebody sees them (see `ident.rs`).

use crate::telemetry::{usual_side, Aff, MapObj};
use serde::{Deserialize, Serialize};

/// Colours closer together than this are the same one.
const SAME: i32 = 48;
const MOST: usize = 12;

/// What the user says about the colours.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ColourChoice {
    /// Work it out.
    #[default]
    Auto,
    /// Friends blue, enemies red.
    Usual,
    /// Friends red, enemies blue.
    Swapped,
}

#[derive(Debug, Clone, Default)]
pub struct Palette {
    colours: Vec<[u8; 3]>,
    sides: Vec<Aff>,
    /// The way they are read has proved itself in a battle.
    pub proven: bool,
}

/// One way to read the colours, and how much speaks for it beforehand.
#[derive(Debug, Clone, PartialEq)]
pub struct Reading {
    pub sides: Vec<Aff>,
    pub prior: f64,
}

impl Palette {
    /// The number of a colour; new ones are added.
    pub fn number(&mut self, rgb: [u8; 3]) -> u8 {
        let far = |a: [u8; 3]| (0..3).map(|i| (i32::from(a[i]) - i32::from(rgb[i])).abs()).max().unwrap_or(0);
        if let Some(i) = self.colours.iter().position(|c| far(*c) < SAME) {
            return i as u8;
        }
        if self.colours.len() >= MOST {
            return (0..MOST).min_by_key(|&i| far(self.colours[i])).unwrap_or(0) as u8;
        }
        self.colours.push(rgb);
        self.sides.push(usual_side(rgb));
        self.colours.len() as u8 - 1
    }

    /// Whose icon this is.
    pub fn side(&mut self, obj: &MapObj) -> Aff {
        if obj.is_player() {
            return Aff::Player;
        }
        let number = self.number(obj.rgb);
        self.sides[number as usize]
    }

    pub fn side_of(&self, number: u8) -> Aff {
        self.sides.get(number as usize).copied().unwrap_or(Aff::Unknown)
    }

    /// The colours of the player's side and of the enemy, once they are certain:
    /// the player will have the same ones in the next battle.
    pub fn learned(&self) -> Option<[[u8; 3]; 2]> {
        let of = |side| (0..self.colours.len()).find(|&i| self.sides[i] == side).map(|i| self.colours[i]);
        if self.proven && self.unusual() { of(Aff::Ally).zip(of(Aff::Enemy)).map(|(a, b)| [a, b]) } else { None }
    }

    pub fn remember(&mut self, [own, other]: [[u8; 3]; 2]) {
        for (rgb, side) in [(own, Aff::Ally), (other, Aff::Enemy)] {
            let number = self.number(rgb) as usize;
            self.sides[number] = side;
        }
        self.proven = true;
    }

    pub fn settle(&mut self, sides: Vec<Aff>) {
        self.sides = sides;
    }

    /// The side's colours are not the ones the game normally uses.
    pub fn unusual(&self) -> bool {
        self.colours.iter().zip(&self.sides).any(|(rgb, side)| *side != usual_side(*rgb))
    }

    /// The colour of one side, for the explanation.
    pub fn name(&self, side: Aff, seen: &[u32]) -> Option<&'static str> {
        let best = (0..self.colours.len()).filter(|&i| self.sides[i] == side).max_by_key(|&i| seen.get(i).copied().unwrap_or(0))?;
        Some(name(self.colours[best]))
    }

    /// The ways to read the colours. `fixed` counts, for each colour, the ground
    /// units that stay in one place; `fields` the airfields and zones.
    pub fn readings(&self, choice: ColourChoice, fixed: &[u32], fields: &[u32]) -> Vec<Reading> {
        let usual: Vec<Aff> = self.colours.iter().map(|c| usual_side(*c)).collect();
        let count = |list: &[u32], i: usize| list.get(i).copied().unwrap_or(0);
        // the two colours most of what belongs to a side is painted in
        let mut main: Vec<(u32, usize)> = (0..self.colours.len())
            .filter(|&i| count(fixed, i) >= 4 || (count(fields, i) > 0 && !grey(self.colours[i])))
            .map(|i| (count(fixed, i) * 100 + count(fields, i), i))
            .collect();
        main.sort_by(|a, b| b.cmp(a));
        main.truncate(2);
        if main.is_empty() {
            return vec![Reading { sides: usual, prior: 0.0 }];
        }
        let mut out: Vec<Reading> = [[Aff::Ally, Aff::Enemy], [Aff::Enemy, Aff::Ally]]
            .into_iter()
            .map(|meant| {
                let mut sides = usual.clone();
                let mut prior = 0.0;
                for ((_, i), side) in main.iter().zip(meant) {
                    prior += if usual[*i] == side { 20.0 } else { 0.0 };
                    sides[*i] = side;
                }
                Reading { sides, prior }
            })
            .collect();
        out.sort_by(|a, b| b.prior.total_cmp(&a.prior));
        if out[0].prior > out[1].prior {
            match choice {
                ColourChoice::Auto => {}
                ColourChoice::Usual => out.truncate(1),
                ColourChoice::Swapped => {
                    out.remove(0);
                }
            }
        }
        out
    }
}

fn grey(rgb: [u8; 3]) -> bool {
    let (low, high) = (rgb.iter().min().unwrap(), rgb.iter().max().unwrap());
    high - low < 40
}

fn name(rgb: [u8; 3]) -> &'static str {
    let [r, g, b] = rgb.map(f64::from);
    let (low, high) = (r.min(g).min(b), r.max(g).max(b));
    if high - low < 40.0 {
        return if high > 190.0 { "white" } else if high < 60.0 { "black" } else { "grey" };
    }
    let turn = if high == r { ((g - b) / (high - low)).rem_euclid(6.0) } else if high == g { (b - r) / (high - low) + 2.0 } else { (r - g) / (high - low) + 4.0 };
    match turn * 60.0 {
        h if h < 18.0 => "red",
        h if h < 45.0 => "orange",
        h if h < 70.0 => "yellow",
        h if h < 165.0 => "green",
        h if h < 195.0 => "cyan",
        h if h < 255.0 => "blue",
        h if h < 290.0 => "purple",
        h if h < 340.0 => "pink",
        _ => "red",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLUE: [u8; 3] = [23, 77, 255];
    const RED: [u8; 3] = [250, 12, 0];

    #[test]
    fn colours_are_grouped_and_named() {
        let mut palette = Palette::default();
        let (blue, red) = (palette.number(BLUE), palette.number(RED));
        assert_ne!(blue, red);
        assert_eq!(palette.number([30, 80, 250]), blue);
        assert_eq!((palette.side_of(blue), palette.side_of(red)), (Aff::Ally, Aff::Enemy));
        assert_eq!((name(BLUE), name(RED), name([255, 140, 0]), name([150, 150, 150])), ("blue", "red", "orange", "grey"));
    }

    #[test]
    fn readings_follow_what_the_user_says() {
        let mut palette = Palette::default();
        let (blue, red) = (palette.number(BLUE) as usize, palette.number(RED) as usize);
        let (fixed, fields) = (vec![60, 20], vec![4, 4]);
        let read = |choice| palette.readings(choice, &fixed, &fields);
        assert_eq!(read(ColourChoice::Auto).len(), 2);
        let usual = read(ColourChoice::Usual);
        assert_eq!((usual.len(), usual[0].sides[blue], usual[0].sides[red]), (1, Aff::Ally, Aff::Enemy));
        let swapped = read(ColourChoice::Swapped);
        assert_eq!((swapped.len(), swapped[0].sides[blue], swapped[0].sides[red]), (1, Aff::Enemy, Aff::Ally));
        // colours of the player's own choice: nothing speaks for either beforehand
        let mut own = Palette::default();
        own.number([160, 60, 200]);
        own.number([255, 200, 90]);
        assert!(own.readings(ColourChoice::Usual, &fixed, &fields).iter().all(|r| r.prior == 0.0));
    }
}
