//! The Heart of the Mountain: what each perk took of powder, what it takes to the end, and which
//! are on.

use crate::data::{long, plain};

pub const MENU: &str = "Heart of the Mountain";
/// A perk: its name, its last level, and what the powder of a level is the power of.
struct Perk(&'static str, u32, f64, Powder);
#[derive(Clone, Copy, PartialEq)]
enum Powder {
    Mithril,
    Gemstone,
    Glacite,
}
use Powder::*;
const PERKS: [Perk; 32] = [
    Perk("Mining Speed", 50, 3.0, Mithril), Perk("Mining Fortune", 50, 3.05, Mithril), Perk("Titanium Insanium", 50, 3.1, Mithril), Perk("Luck of the Cave", 45, 3.07, Mithril),
    Perk("Efficient Miner", 100, 2.6, Mithril), Perk("Quick Forge", 20, 3.2, Mithril),
    Perk("Old-School", 20, 4.0, Gemstone), Perk("Professional", 140, 2.3, Gemstone), Perk("Mole", 200, 2.17883, Gemstone), Perk("Gem Lover", 20, 4.0, Gemstone),
    Perk("Seasoned Mineman", 100, 2.3, Gemstone), Perk("Fortunate Mineman", 50, 3.2, Gemstone), Perk("Blockhead", 20, 4.0, Gemstone), Perk("Keep It Cool", 50, 3.07, Gemstone),
    Perk("Lonesome Miner", 45, 3.07, Gemstone), Perk("Great Explorer", 20, 4.0, Gemstone), Perk("Powder Buff", 50, 3.2, Gemstone), Perk("Speedy Mineman", 50, 3.2, Gemstone),
    Perk("Subterranean Fisher", 40, 3.07, Gemstone),
    Perk("No Stone Unturned", 50, 3.05, Glacite), Perk("Strong Arm", 100, 2.3, Glacite), Perk("Steady Hand", 100, 2.6, Glacite), Perk("Warm Heart", 50, 3.1, Glacite),
    Perk("Surveyor", 20, 4.0, Glacite), Perk("Metal Head", 20, 4.0, Glacite), Perk("Rags to Riches", 50, 3.05, Glacite), Perk("Eager Adventurer", 100, 2.3, Glacite),
    Perk("Crystalline", 50, 3.3, Glacite), Perk("Gifts from the Departed", 100, 2.45, Glacite), Perk("Mining Master", 10, 5.0, Glacite), Perk("Dead Man's Chest", 50, 3.2, Glacite),
    Perk("Vanguard Seeker", 50, 3.1, Glacite),
];
impl Perk {
    /// The powder from level 1, which takes a token, to `level`.
    fn powder(&self, level: u32) -> f64 {
        let more = if self.0 == "Mining Master" { 7 } else { 1 };
        (1..level.min(self.1)).map(|n| f64::from(n + more).powf(self.2).floor()).sum()
    }
}
/// Whether a perk is on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    On,
    Off,
}
/// Whether the item of these lines is a perk the player has, and on.
pub fn state(lines: &[String]) -> Option<State> {
    lines.iter().skip(1).find_map(|line| match plain(line).trim() {
        "ENABLED" | "SELECTED" => Some(State::On),
        "DISABLED" | "Click to select!" => Some(State::Off),
        _ => None,
    })
}
/// Its level: "Level 12", or "Level 12/50".
pub fn level(lines: &[String]) -> Option<u32> {
    lines.iter().skip(1).take(2).find_map(|line| {
        let line = plain(line);
        let rest = line.trim().strip_prefix("Level ")?;
        rest.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
    })
}
/// What is told more under a perk.
pub fn tip(lines: &[String], say: &dyn Fn(&str) -> String) -> Vec<String> {
    let name = lines.first().map(|l| plain(l)).unwrap_or_default();
    let Some(perk) = PERKS.iter().find(|p| p.0 == name.trim()) else { return Vec::new() };
    // Not unlocked, it still says "Level 1".
    let level = if state(lines).is_some() { level(lines).unwrap_or(1) } else { 0 };
    let (spent, all) = (perk.powder(level), perk.powder(perk.1));
    let (colour, powder) = match perk.3 {
        Mithril => ('2', "Mithril Powder"),
        Gemstone => ('d', "Gemstone Powder"),
        Glacite => ('b', "Glacite Powder"),
    };
    let part = format!("{:.1}", if all > 0.0 { spent / all * 100.0 } else { 0.0 }).replace('.', ",");
    let mut out = vec![String::new(), format!("§7{}: §{colour}{}§7/§{colour}{} §7({part}%)", say("hql.hotm.spent"), long(spent), long(all))];
    if spent < all {
        out.push(format!("§7{}: §{colour}{} {powder}", say("hql.hotm.left"), long(all - spent)));
    }
    out
}
/// What Sky Mall gives today, when the chat tells it.
pub fn sky_mall(line: &str) -> Option<&str> {
    line.trim().strip_prefix("New buff: ").map(|b| b.trim_end_matches('.')).filter(|b| {
        ["Mining Speed", "Mining Fortune", "Powder", "Pickaxe Ability", "Goblins", "Titanium"].iter().any(|w| b.contains(w))
    })
}