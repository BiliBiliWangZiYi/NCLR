//! Diana's rare creatures, the ones a party gathers for: where they are, as the player digs one out
//! or another tells it in the chat. The way they are told, and how long they stay, follow SBO
//! (Apache-2.0).

use crate::diana::far;
use crate::mytho;
use mod_api::DrawContext;

#[derive(Clone, Debug, PartialEq)]
pub struct Boss {
    pub mob: &'static str,
    /// Who found it.
    pub from: String,
    pub at: [f64; 3],
    pub since: u64,
    /// When it was first not seen where it should be, 0 when it was.
    gone: u64,
}
/// How long one stays, how long its name shows, and how long without it means that it is dead.
const STAYS: u64 = 45_000;
const SHOWS: u64 = 5000;
const DEAD: u64 = 3000;

/// Each with the setting that turns its alert off.
pub const SWITCHES: [(&str, &str); 4] = [("Minos Inquisitor", "boss_inq"), ("King Minos", "boss_king"), ("Manticore", "boss_manti"), ("Sphinx", "boss_sphinx")];

#[derive(Default)]
pub struct Bosses(Vec<Boss>);
impl Bosses {
    pub fn any(&self) -> bool {
        !self.0.is_empty()
    }
    /// The last one found of those `wanted`.
    pub fn last(&self, wanted: impl Fn(&str) -> bool) -> Option<&Boss> {
        self.0.iter().rfind(|b| wanted(b.mob))
    }
    pub fn clear(&mut self) {
        self.0.clear();
    }
    /// True when it is a new one.
    pub fn add(&mut self, mob: &'static str, from: &str, at: [f64; 3], now: u64) -> bool {
        if self.0.iter().any(|b| b.mob == mob && b.from == from && far(b.at, at) <= 10.0) {
            return false;
        }
        self.0.push(Boss { mob, from: from.to_owned(), at, since: now, gone: 0 });
        true
    }
    /// Hears a message, without its colours: which new one it tells. Those `own` tells are known.
    pub fn hear(&mut self, line: &str, own: &str, now: u64) -> Option<&'static str> {
        let line = line.trim();
        // The creature of a player who dies goes with them.
        if let Some(dead) = line.strip_prefix('☠').and_then(|l| l.split_whitespace().next()) {
            let dead = if dead == "You" { own } else { dead };
            self.0.retain(|b| b.from != dead);
            return None;
        }
        let (from, mob, at) = shared(line)?;
        (from != own && self.add(mob, from, at, now)).then_some(mob)
    }
    /// The player is at `at` and sees `near`, the rare ones around.
    pub fn tick(&mut self, at: [f64; 3], near: &[&'static str], now: u64) {
        for boss in &mut self.0 {
            if far(boss.at, at) > 20.0 || near.contains(&boss.mob) {
                boss.gone = 0;
            } else if boss.gone == 0 {
                boss.gone = now.max(1);
            }
        }
        self.0.retain(|b| now.saturating_sub(b.since) < STAYS && (b.gone == 0 || now.saturating_sub(b.gone) < DEAD));
    }
}

/// "Party > [MVP+] Alex: x: 12, y: 70, z: -30 | Minos Inquisitor": who, what and where.
fn shared(line: &str) -> Option<(&str, &'static str, [f64; 3])> {
    let (head, said) = line.split_once(": ")?;
    if ["Guild >", "G >", "Officer >", "To "].iter().any(|c| head.starts_with(c)) {
        return None;
    }
    let from = head.split_whitespace().last()?;
    let mut rest = said.trim_start().trim_start_matches("[SBO] ");
    let mut at = [0.0; 3];
    for (n, name) in ["x:", "y:", "z:"].into_iter().enumerate() {
        rest = rest.trim_start_matches([',', ' ']).strip_prefix(name)?.trim_start();
        let end = rest.find([',', ' ', '|']).unwrap_or(rest.len());
        at[n] = rest[..end].parse().ok().filter(|v: &f64| v.abs() < 1000.0)?;
        rest = &rest[end..];
    }
    Some((from, mytho::rare(rest)?, at))
}
pub fn tells(line: &str) -> bool {
    shared(line.trim()).is_some()
}
/// How one of the player's own is told to the party, for SBO to read as well.
pub fn tell(mob: &str, at: [f64; 3]) -> String {
    format!("x: {}, y: {}, z: {} | {mob}", at[0].round(), at[1].round(), at[2].round())
}

/// Writes in the middle of the screen which one it is, whose and how far: at first, and as long as
/// a warp to it is proposed.
pub fn draw(draw: &mut dyn DrawContext, boss: &Boss, at: [f64; 3], warps: bool, now: u64) {
    if !warps && now.saturating_sub(boss.since) >= SHOWS {
        return;
    }
    let [w, h] = draw.size();
    let left = ((w - draw.text_width(boss.mob) * 3.0) / 2.0).floor();
    let top = (h / 2.0 - 94.0).floor();
    draw.text_scaled(boss.mob, [left, top], 0xFFFF_55FF, true, 3.0);
    let under = format!("{} - {:.0}m", boss.from, far(boss.at, at));
    let left = ((w - draw.text_width(&under)) / 2.0).floor();
    draw.text(&under, [left, top + 28.0], 0xFFFF_FFFF, true);
}