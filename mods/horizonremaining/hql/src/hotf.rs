//! The Heart of the Forest: what each perk took of whispers and what it still takes, and what the
//! perks that change every day give.

use crate::data::{long, plain};
use crate::hotm;

pub const MENU: &str = "Heart of the Forest";
/// A perk: its name, its last level, and what the whispers of a level are the power of.
struct Perk(&'static str, u32, f64);
/// This one costs a little more each time instead.
const WISHES: &str = "Daily Wishes";
const PERKS: [Perk; 18] = [
    Perk("Sweep", 50, 3.0), Perk("Foraging Fortune", 50, 3.105), Perk("Strength Boost", 50, 3.1), Perk("Speed Boost", 50, 3.1), Perk("Luck of the Forest", 40, 3.07), Perk("250 Gifts", 40, 3.07),
    Perk(WISHES, 100, 0.0), Perk("Deep Waters", 50, 2.9), Perk("Collector", 50, 2.9), Perk("Efficient Forager", 100, 2.6), Perk("Forest Strength", 50, 3.4), Perk("Forest Speed", 50, 3.4),
    Perk("Hunter's Luck", 50, 3.2), Perk("Galatea's Might", 50, 3.2), Perk("Essence Fortune", 50, 3.2), Perk("Half Empty", 25, 4.1), Perk("Half Full", 25, 4.1), Perk("Ricochet", 10, 5.5),
];
impl Perk {
    /// The whispers from level `from` to `to`; the first level takes a token.
    fn cost(&self, from: u32, to: u32) -> f64 {
        let next = |n: u32| if self.0 == WISHES { 200.0 + 18.0 * f64::from(n) } else { f64::from(n + 1).powf(self.2).floor() };
        (from.max(1)..to.min(self.1)).map(next).sum()
    }
}
/// What is told more under a perk.
pub fn tip(lines: &[String], say: &dyn Fn(&str) -> String) -> Vec<String> {
    let name = lines.first().map(|l| plain(l)).unwrap_or_default();
    let Some(perk) = PERKS.iter().find(|p| p.0 == name.trim()) else { return Vec::new() };
    let Some(said) = hotm::level(lines) else { return Vec::new() };
    let level = if hotm::state(lines).is_some() { said } else { 0 };
    let (spent, all) = (perk.cost(0, level), perk.cost(0, perk.1));
    let part = format!("{:.1}", spent / all * 100.0).replace('.', ",");
    let mut out = vec![String::new(), format!("§7{}: §3{}§7/§3{} §7({part}%)", say("hql.hotf.spent"), long(spent), long(all))];
    if spent < all {
        if level + 10 < perk.1 {
            out.push(format!("§7{}: §3{} Forest Whispers", say("hql.hotf.ten"), long(perk.cost(level, level.max(1) + 10))));
        }
        out.push(format!("§7{}: §3{} Forest Whispers", say("hql.hotf.left"), long(all - spent)));
    }
    out
}
/// The number after `label` in a description.
pub fn told(lines: &[String], label: &str) -> Option<u32> {
    lines.iter().find_map(|line| {
        let line = plain(line);
        let rest = line.trim().strip_prefix(label)?.trim().trim_start_matches(|c: char| !c.is_ascii_digit()).to_owned();
        rest.split(|c: char| !c.is_ascii_digit() && c != ',').next()?.replace(',', "").parse().ok()
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Daily {
    Lottery,
    Beekeeper,
}
/// What one of the perks that change every day gives now, short: from the chat or from the menu.
pub fn daily(line: &str) -> Option<(Daily, String)> {
    let line = plain(line);
    let said = line.trim();
    let said = said.strip_prefix("New buff: ").unwrap_or(said).trim_end_matches('.');
    if let Some(rest) = said.strip_prefix("Gain +") {
        return (rest.ends_with("Sweep") || ["Mangrove Fortune", "Fig Fortune", "Helix Fortune"].iter().any(|f| rest.ends_with(f))).then(|| (Daily::Lottery, format!("+{rest}")));
    }
    let bees = [
        ("Honeyhives refill", "Honeyhives +20%"),
        ("Trees lathered with Honeycomb attract Critters", "Critters +20%"),
        ("Gain 2x Honeycomb", "2x Honeycomb"),
        ("Trees lathered with Honeycomb have a 25%", "25% 2x Critter"),
    ];
    bees.iter().find(|b| said.starts_with(b.0)).map(|b| (Daily::Beekeeper, b.1.to_owned()))
}