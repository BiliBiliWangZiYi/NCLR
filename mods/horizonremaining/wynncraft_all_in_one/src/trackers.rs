//! What the player has summoned, the shaman's mask and the damage around, from labels, a
//! subtitle and chat. The wordings are those Wynntils' models know (LGPL-3.0).
use crate::feeds::amount;
use crate::styled;
use mod_api::Text;
use std::collections::{BTreeMap, VecDeque};

const SUMMONS: [(&str, &str); 6] = [
    ("Crow", "Crows"), ("Hound", "Hounds"), ("Snake", "Snakes"),
    ("Puppet", "Puppets"), ("Remnant", "Remnants"), ("Patchwork Abomination", "Abominations"),
];
const MASKS: [(&str, &str, char, u32); 3] = [
    ("Lunatic", "#f4557d", '\u{E024}', 0xFFF4_557D),
    ("Heretic", "#99e9ff", '\u{E022}', 0xFF99_E9FF),
    ("Fanatic", "#ffc251", '\u{E023}', 0xFFFF_C251),
];
/// A label counts its seconds down, so one that has stopped is gone.
const SILENT: u64 = 2500;
const SPAN: u64 = 10_000;
/// The narrow space between the damages of one hit.
const BETWEEN: char = '\u{D000A}';

#[derive(Default)]
pub struct Trackers {
    summons: BTreeMap<i32, (usize, u32, u64)>,
    mask: Option<usize>,
    birds: bool,
    /// What each damage label said last, and when.
    hits: BTreeMap<i32, (f64, u64)>,
    damage: VecDeque<(u64, f64)>,
    fought: Option<u64>,
}

impl Trackers {
    pub fn label(&mut self, entity: i32, text: &str, own: &str, now: u64) {
        if let Some((kind, seconds)) = summon(text, own) {
            self.summons.insert(entity, (kind, seconds, now));
        } else if let Some(sum) = damage(text) {
            // A label grows as more hits land on the same mob.
            let before = self.hits.insert(entity, (sum, now)).map_or(0.0, |(old, _)| if old <= sum { old } else { 0.0 });
            if sum > before {
                self.damage.push_back((now, sum - before));
                self.fought = Some(now);
            }
        }
    }

    pub fn subtitle(&mut self, text: &Text) {
        if text.plain().contains('➤') {
            self.mask = MASKS.iter().position(|(_, colour, sign, _)| styled::has(text, colour, *sign));
        }
    }

    pub fn hear(&mut self, line: &str) {
        if line.ends_with("You sent your hummingbirds to attack!") {
            self.birds = true;
        } else if line.ends_with("Your hummingbirds have returned to you!") {
            self.birds = false;
        }
    }

    pub fn died(&mut self) {
        self.mask = None;
    }

    pub fn forget_old(&mut self, now: u64) {
        self.summons.retain(|_, (_, _, seen)| *seen + SILENT > now);
        self.hits.retain(|_, (_, seen)| *seen + SPAN > now);
        self.damage.retain(|(at, _)| *at + SPAN > now);
    }

    /// Since any damage was last seen nearby.
    pub fn quiet_for(&self, now: u64) -> Option<u64> {
        self.fought.map(|at| now.saturating_sub(at))
    }

    pub fn lines(&self) -> Vec<(String, u32)> {
        const PLAIN: u32 = 0xFFC0_E8A0;
        let mut lines = Vec::new();
        if let Some((name, _, _, colour)) = self.mask.map(|i| MASKS[i]) {
            lines.push((format!("{name} mask"), colour));
        }
        for (i, (_, many)) in SUMMONS.iter().enumerate() {
            let left: Vec<u32> = self.summons.values().filter(|(kind, ..)| *kind == i).map(|(_, left, _)| *left).collect();
            if let (Some(least), Some(most)) = (left.iter().min(), left.iter().max()) {
                let time = if least == most { format!("{most}s") } else { format!("{least}-{most}s") };
                lines.push((format!("{} {many} {time}", left.len()), PLAIN));
            }
        }
        if self.birds {
            lines.push(("Hummingbirds out".to_owned(), PLAIN));
        }
        lines
    }

    /// Damage seen nearby in the last second, and a second's mean over the last ten.
    pub fn damage(&self, now: u64) -> Option<[f64; 2]> {
        let since = |span: u64| self.damage.iter().filter(|(at, _)| at + span > now).map(|(_, d)| d).sum::<f64>();
        (!self.damage.is_empty()).then(|| [since(1000), since(SPAN) * 1000.0 / SPAN as f64])
    }
}

/// `Name's Crow` over `57s`; a puppet's time comes after its other signs.
fn summon(text: &str, own: &str) -> Option<(usize, u32)> {
    let (first, second) = text.split_once('\n')?;
    let rest = first.strip_prefix(own).filter(|_| !own.is_empty())?;
    let name = rest.strip_prefix("'s ").or_else(|| rest.strip_prefix("' "))?;
    let kind = SUMMONS.iter().position(|(one, _)| *one == name.trim())?;
    let time = second.split_whitespace().last()?.strip_suffix('s')?;
    Some((kind, time.parse().ok()?))
}

/// The sum of a hit's damages: numbers and nothing else.
pub fn damage(text: &str) -> Option<f64> {
    let one = |part: &str| part.starts_with(|c: char| c.is_ascii_digit()).then(|| amount(part))?;
    text.split(BETWEEN).filter(|part| !part.is_empty()).map(one).try_fold(0.0, |sum, n| Some(sum + n?)).filter(|sum| *sum > 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::text::TextStyle;

    #[test]
    fn summons_are_counted_with_their_time() {
        let mut t = Trackers::default();
        t.label(1, "Me's Crow\n57s", "Me", 0);
        t.label(2, "Me's Crow\n40s", "Me", 0);
        t.label(3, "Other's Hound\n17s", "Me", 0);
        t.label(4, "Me's Puppet\n\u{E013} 3s \u{E01F} 12s", "Me", 0);
        let lines: Vec<String> = t.lines().into_iter().map(|l| l.0).collect();
        assert_eq!(lines, ["2 Crows 40-57s", "1 Puppets 12s"]);
        t.forget_old(SILENT);
        assert!(t.lines().is_empty());
    }

    #[test]
    fn damage_adds_up_once() {
        let mut t = Trackers::default();
        t.label(1, "2.8k\u{D000A}19.7k", "Me", 0);
        t.label(1, "2.8k\u{D000A}20.7k", "Me", 100);
        t.label(1, "2.8k\u{D000A}20.7k", "Me", 200);
        t.label(2, "Detlas", "Me", 200);
        let [now, mean] = t.damage(300).unwrap();
        assert!((now - 23_500.0).abs() < 1.0 && (mean - 2350.0).abs() < 1.0);
        assert_eq!(t.quiet_for(5100), Some(5000));
        assert!([damage("5 m"), damage(""), damage("1:20")].iter().all(Option::is_none));
    }

    #[test]
    fn the_worn_mask_is_the_coloured_one() {
        let sign = |sign: &str, colour: &str| {
            let mut style = TextStyle::default();
            style.color = Some(colour.to_owned());
            Text::literal(sign).with_style(style)
        };
        let mut t = Trackers::default();
        t.subtitle(&Text::literal("➤").append(sign("\u{E024}", "gray")).append(sign("\u{E022}", "#99E9FF")));
        assert_eq!(t.lines()[0].0, "Heretic mask");
        t.subtitle(&Text::literal("Aura"));
        assert_eq!(t.lines().len(), 1);
        t.died();
        assert!(t.lines().is_empty());
    }
}
