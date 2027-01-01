//! Small things from several mods: the name of a place you enter (as WynnWanderer shows it), the
//! server's speed, worn gear's durability (as WynnExtras lists it) and sums of emeralds.
use crate::feeds;
use std::collections::VecDeque;

const BANNER: u64 = 4000;
const FADE: f32 = 600.0;

/// The large name of a place just entered.
#[derive(Default)]
pub struct Banner(Option<(String, u64)>);

impl Banner {
    /// Hears `[You are now entering Cinfras]`.
    pub fn hear(&mut self, line: &str, now: u64) {
        let place = line.trim().strip_prefix("[You are now entering ").and_then(|rest| rest.strip_suffix(']'));
        if let Some(place) = place {
            self.0 = Some((place.to_owned(), now));
        }
    }

    /// The name and how strongly it shows.
    pub fn shown(&self, now: u64) -> Option<(&str, f32)> {
        let (place, since) = self.0.as_ref()?;
        let age = now.checked_sub(*since).filter(|age| *age < BANNER)? as f32;
        Some((place, (age / FADE).min((BANNER as f32 - age) / FADE).min(1.0)))
    }
}

/// How fast the server runs, from the time it sends once a second.
#[derive(Default)]
pub struct Pace(VecDeque<(u64, i64)>);

impl Pace {
    const KEPT: usize = 11;

    pub fn hear(&mut self, body: &[u8], now: u64) {
        let Some(time) = body.first_chunk::<8>().map(|bytes| i64::from_be_bytes(*bytes)) else { return };
        // Another world has its own time.
        if self.0.back().is_some_and(|(_, last)| !(0..200).contains(&(time - last))) {
            self.0.clear();
        }
        self.0.push_back((now, time));
        if self.0.len() > Self::KEPT {
            self.0.pop_front();
        }
    }

    /// Ticks a second, 20 at most.
    pub fn ticks(&self) -> Option<f64> {
        let ((from, first), (to, last)) = (self.0.front()?, self.0.back()?);
        let span = to.saturating_sub(*from);
        (span >= 3000).then(|| ((last - first) as f64 * 1000.0 / span as f64).min(20.0))
    }
}

/// `2stx 5le 3eb 1e` for a number of emeralds.
pub fn emeralds(mut sum: u64) -> String {
    let mut out = Vec::new();
    for (unit, size) in [("stx", 262_144), ("le", 4096), ("eb", 64), ("e", 1)] {
        if sum >= size {
            out.push(format!("{}{unit}", sum / size));
            sum %= size;
        }
    }
    if out.is_empty() { "0e".to_owned() } else { out.join(" ") }
}

/// The answer to `/wynntils emeralds <sum>`: either way round.
pub fn convert(typed: &str) -> Option<String> {
    let sum = typed.trim().replace([',', ' '], "").parse().ok().or_else(|| feeds::price(typed))?;
    Some(format!("{sum} emeralds = {}", emeralds(sum)))
}

/// Yellow from half, red from a tenth.
pub fn wear_colour(now: u32, most: u32) -> u32 {
    match now * 10 {
        left if left <= most => 0xFFFF_7070,
        left if left <= most * 5 => 0xFFFF_E070,
        _ => 0xFFC0_C0C0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entering_a_place_shows_its_name_for_a_while() {
        let mut banner = Banner::default();
        banner.hear("[You are now leaving Cinfras]", 1000);
        assert_eq!(banner.shown(1000), None);
        banner.hear("[You are now entering Cinfras]", 1000);
        assert_eq!(banner.shown(3000), Some(("Cinfras", 1.0)));
        assert!(banner.shown(4900).unwrap().1 < 0.2 && banner.shown(5000).is_none());
    }

    #[test]
    fn a_slow_server_is_seen() {
        let mut pace = Pace::default();
        for i in 0..8_i64 {
            pace.hear(&(500 + i * 20).to_be_bytes(), 1000 + i as u64 * 2000);
        }
        assert_eq!(pace.ticks(), Some(10.0));
        pace.hear(&9_i64.to_be_bytes(), 20_000);
        assert_eq!(pace.ticks(), None, "another world");
        pace.hear(&[1, 2], 21_000);
    }

    #[test]
    fn emeralds_convert_both_ways() {
        assert_eq!(emeralds(262_144 * 2 + 4096 * 5 + 1), "2stx 5le 1e");
        assert_eq!(convert("1,000").as_deref(), Some("1000 emeralds = 15eb 40e"));
        assert_eq!(convert("1.5le").as_deref(), Some("6144 emeralds = 1le 32eb"));
        assert_eq!((convert("0").as_deref(), convert("cheap")), (Some("0 emeralds = 0e"), None));
    }
}
