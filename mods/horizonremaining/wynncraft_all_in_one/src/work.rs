//! Gathering and crafting: experience an hour and what the next level still takes.
//! After WynnExtras' profession overlay (GPL-3.0).
use crate::feeds::{clean, short};
use std::collections::BTreeMap;

const NAMES: [&str; 12] = [
    "armouring", "tailoring", "weaponsmithing", "woodworking", "jeweling", "alchemism", "scribing", "cooking", "mining", "woodcutting",
    "farming", "fishing",
];
const SHOWN: u64 = 60_000;
/// Longer pauses don't count as time spent.
const PAUSE: u64 = 30_000;

#[derive(Default)]
struct Session {
    level: Option<u32>,
    percent: f64,
    /// Added up over every gain, levels included.
    climbed: f64,
    xp: f64,
    times: u32,
    active: u64,
    last: u64,
}

#[derive(Default)]
pub struct Work {
    sessions: BTreeMap<&'static str, Session>,
    current: Option<&'static str>,
    /// The label a gain was read from, so one that is sent again counts once.
    labels: BTreeMap<i32, (String, u64)>,
}

/// `+120 Ⓑ Mining XP [45.2%]` as the profession, gain and progress.
fn gain(line: &str) -> Option<(&'static str, f64, f64)> {
    let lower = line.to_lowercase();
    let (_, rest) = lower.split_once('+')?;
    let mut words = rest.split_whitespace();
    let xp: f64 = words.next()?.replace(',', "").parse().ok()?;
    let name = words.by_ref().take(2).find_map(|word| NAMES.iter().find(|name| **name == word))?;
    words.next().filter(|word| word.starts_with("xp") || word.starts_with("experience"))?;
    let (before, _) = lower.split_once('%')?;
    let from = before.rfind(|c: char| !c.is_ascii_digit() && c != '.').map_or(0, |at| at + before[at..].chars().next().map_or(1, char::len_utf8));
    Some((name, xp, before[from..].parse().ok()?))
}

/// The level in `Lv. 75 Mining` or `level 75 in Mining`.
fn level(line: &str) -> Option<(&'static str, u32)> {
    let lower = line.to_lowercase();
    let at = ["level ", "lv. ", "lv "].iter().find_map(|word| lower.find(word).map(|at| at + word.len()))?;
    let mut words = lower[at..].split_whitespace();
    let level = words.next()?.parse().ok()?;
    let name = words.take(3).find_map(|word| {
        let word = word.trim_matches(|c: char| !c.is_ascii_alphabetic());
        NAMES.iter().find(|name| **name == word)
    })?;
    Some((name, level))
}

impl Work {
    pub fn label(&mut self, entity: i32, text: &str, now: u64) {
        let line = clean(&text.replace('\n', " "));
        if gain(&line).is_none() || self.labels.get(&entity).is_some_and(|(old, _)| *old == line) {
            return;
        }
        self.labels.retain(|_, (_, seen)| *seen + SHOWN > now);
        self.hear(&line, now);
        self.labels.insert(entity, (line, now));
    }

    pub fn hear(&mut self, line: &str, now: u64) {
        if let Some((name, xp, percent)) = gain(line) {
            let session = self.sessions.entry(name).or_default();
            // Chat and a label may tell the same gain.
            if session.times > 0 && now < session.last + 500 && session.percent == percent {
                return;
            }
            if session.times > 0 {
                let step = percent - session.percent;
                session.climbed += if step < 0.0 { step + 100.0 } else { step };
                let pause = now - session.last;
                session.active += if pause < PAUSE { pause } else { 0 };
            }
            session.percent = percent;
            session.xp += xp;
            session.times += 1;
            session.last = now;
            self.current = Some(name);
        } else if let Some((name, level)) = level(line) {
            self.sessions.entry(name).or_default().level = Some(level);
        }
    }

    pub fn status(&self, now: u64) -> Option<String> {
        let name = self.current?;
        let session = &self.sessions[name];
        if now > session.last + SHOWN {
            return None;
        }
        let mut line = format!("{}{}", name[..1].to_uppercase(), &name[1..]);
        if let Some(level) = session.level {
            line += &format!(" {level}");
        }
        line += &format!(" {}%", session.percent);
        if session.active > 0 {
            line += &format!("  {} XP an hour", short(session.xp / (session.active as f64 / 3_600_000.0)));
        }
        if session.climbed > 0.0 {
            let each = session.climbed / f64::from(session.times - 1);
            line += &format!("  about {} more", ((100.0 - session.percent) / each).ceil());
        }
        Some(line)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_adds_up() {
        let mut work = Work::default();
        work.hear("You are now level 75 in Ⓑ Mining", 0);
        work.label(4, "§a+1,200 §fⒷ Mining XP §7[50%]", 1000);
        work.label(4, "§a+1,200 §fⒷ Mining XP §7[50%]", 1200);
        work.hear("+1,200 Ⓑ Mining XP [50%]", 1300);
        work.label(5, "+1,200 Ⓑ Mining XP [52.5%]", 11_000);
        assert_eq!(work.status(12_000).as_deref(), Some("Mining 75 52.5%  864.0k XP an hour  about 19 more"));
        assert_eq!(work.status(99_000), None);
        assert_eq!(gain("[+100 Combat XP]"), None);
    }
}
