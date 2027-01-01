//! Remembers what things cost when the player last saw them in the trade market.
//! In the place of Wynnventory's prices, whose server only answers that mod, players of this one
//! tell each other what they saw, through the small server in `server/`.
use crate::chat;
use crate::items::clean;
use crate::json::Json;
use std::collections::{BTreeMap, HashMap};

const DAY: u64 = 86_400;
const SERVER: &str = "https://wynn-party.wynn-all-in-one.workers.dev/v1";
/// The server makes a new list every half an hour.
pub const LIST_TICKS: u32 = 60 * 60 * 20;
pub const TROUBLE_TICKS: u32 = 10 * 60 * 20;
/// All players share the server's free plan.
pub const TELL_TICKS: u32 = 60 * 20;
const AT_ONCE: usize = 40;

#[derive(Default)]
pub struct Market {
    /// By name: the lowest price of the last day it was seen, and that day.
    seen: BTreeMap<String, (u64, u64)>,
    pub changed: bool,
    /// What other players saw, as in `seen`.
    pub told: HashMap<String, (u64, u64)>,
    to_tell: BTreeMap<String, u64>,
}

pub fn list_url() -> String {
    format!("{SERVER}/prices")
}

pub fn told(json: &Json) -> HashMap<String, (u64, u64)> {
    let whole = |value: &Json| value.number().filter(|n| *n >= 1.0).map(|n| n as u64);
    let one = |(name, value): &(String, Json)| {
        let [price, day] = value.items() else { return None };
        Some((name.clone(), (whole(price)?, whole(day)?)))
    };
    json.entries().iter().filter_map(one).collect()
}

/// Whether the maker or owner of such an item names it, so that its name says nothing.
fn named_by_players(lore: &[String]) -> bool {
    lore.iter().any(|line| line.contains("Crafted") || line.contains("Mount"))
}

fn escaped(text: &str) -> String {
    let one = |byte: u8| match byte {
        b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' => char::from(byte).to_string(),
        _ => format!("%{byte:02X}"),
    };
    text.bytes().map(one).collect()
}

/// How many are listed and the price of one, from the lines of something in the trade market:
/// `Price` and under it `2 x 16,262² (…)` or `878² (…)`.
pub fn lot(lore: &[String]) -> Option<(u64, u64)> {
    let at = lore.iter().position(|line| matches!(clean(line).trim_end_matches(':'), "Price"))?;
    let line = lore.get(at + 1)?.split_once('²')?.0;
    let line = line.split_once(" - ").map_or(line, |(_, rest)| rest);
    let digits = |text: &str| text.chars().filter(char::is_ascii_digit).collect::<String>().parse::<u64>().ok();
    let (count, one) = line.split_once("x ").map_or((Some(1), line), |(count, one)| (digits(count), one));
    Some((count?, digits(one).filter(|price| *price > 0)?))
}

pub fn listed(lore: &[String]) -> Option<u64> {
    lot(lore).map(|(_, one)| one)
}

pub fn today() -> u64 {
    chat::unix() / DAY
}

/// `1stx 2¼² 5` as Wynncraft's players count: stacks, liquid emeralds, blocks and emeralds.
pub fn counted(price: u64) -> String {
    let parts = [(price / 262_144, "stx"), (price / 4096 % 64, "le"), (price / 64 % 64, "eb"), (price % 64, "e")];
    parts.iter().filter(|(n, _)| *n > 0).map(|(n, unit)| format!("{n}{unit}")).collect::<Vec<_>>().join(" ")
}

impl Market {
    pub fn load(text: &str) -> Self {
        let row = |line: &str| {
            let mut parts = line.split('\t');
            Some((parts.next()?.to_owned(), (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?)))
        };
        Self { seen: text.lines().filter_map(row).collect(), ..Self::default() }
    }

    pub fn save(&self) -> String {
        self.seen.iter().map(|(name, (price, day))| format!("{name}\t{price}\t{day}\n")).collect()
    }

    pub fn saw(&mut self, name: &str, lore: &[String], price: u64, today: u64) {
        let name = clean(name);
        if name.is_empty() {
            return;
        }
        let new = match self.seen.get(&name) {
            Some((old, day)) if *day == today => (price.min(*old), today),
            _ => (price, today),
        };
        if self.seen.insert(name.clone(), new) != Some(new) {
            self.changed = true;
            if !named_by_players(lore) && name.len() <= 60 {
                self.to_tell.insert(name, new.0);
            }
        }
    }

    /// The address that tells the server what was seen since the last time.
    pub fn telling(&mut self) -> Option<String> {
        let names: Vec<String> = self.to_tell.keys().take(AT_ONCE).cloned().collect();
        let items: Vec<String> = names
            .iter()
            .filter_map(|name| self.to_tell.remove(name).map(|price| escaped(&format!("{name}~{price}"))))
            .collect();
        (!items.is_empty()).then(|| format!("{SERVER}/saw?i={}", items.join("%7C")))
    }

    pub fn forget_telling(&mut self) {
        self.to_tell.clear();
    }

    /// The newest price known, the player's own before that of others.
    pub fn note(&self, name: &str, count: u64, today: u64) -> Option<String> {
        let name = clean(name);
        let own = self.seen.get(&name).map(|(price, day)| (*day, true, price));
        let others = self.told.get(&name).map(|(price, day)| (*day, false, price));
        let (day, _, price) = own.max(others)?;
        let when = match today.saturating_sub(day) {
            0 => "today".to_owned(),
            1 => "yesterday".to_owned(),
            days => format!("{days} days ago"),
        };
        let all = if count > 1 { format!(", all {count}: {}", counted(price * count)) } else { String::new() };
        Some(format!("Market: {}{all} ({when})", counted(*price)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lore(price: &str) -> Vec<String> {
        ["", "Price:", price, ""].map(str::to_owned).to_vec()
    }

    #[test]
    fn a_listing_tells_the_price_of_one() {
        assert_eq!(listed(&lore(" - ✔ 12,288² (3¼²)")), Some(12_288));
        assert_eq!(listed(&lore(" - 64 x ✖ 1,024²")), Some(1024));
        assert_eq!(listed(&lore(" - 500² ✮ 485²")), Some(500));
        assert_eq!(listed(&["Price: a lot".to_owned()]), None);
    }

    #[test]
    fn the_lowest_price_of_the_last_day_is_kept() {
        let mut market = Market::default();
        for (price, day) in [(100, 5), (90, 5), (95, 5)] {
            market.saw("Warp", &[], price, day);
        }
        assert_eq!(market.note("Warp", 1, 5).as_deref(), Some("Market: 1eb 26e (today)"));
        market.saw("Warp", &[], 262_144 + 3 * 4096, 8);
        let again = Market::load(&market.save());
        assert_eq!(again.note("Warp", 1, 10).as_deref(), Some("Market: 1stx 3le (2 days ago)"));
        assert_eq!(again.note("Other", 1, 10), None);
    }

    #[test]
    fn prices_are_told_once() {
        let mut market = Market::default();
        market.saw("Az Rune", &[], 70, 5);
        market.saw("Az Rune", &[], 64, 5);
        market.saw("My Hat", &["Crafted Helmet".to_owned()], 9, 5);
        assert_eq!(market.telling().unwrap().split_once("?i=").unwrap().1, "Az%20Rune%7E64");
        market.saw("Az Rune", &[], 64, 5);
        assert_eq!(market.telling(), None);
        for i in 0..50 {
            market.saw(&format!("Item {i}"), &[], 5, 5);
        }
        let sent = [market.telling().unwrap(), market.telling().unwrap()].map(|url| url.matches("%7E").count());
        assert_eq!((sent, market.telling()), ([40, 10], None));
    }

    #[test]
    fn the_newest_price_counts() {
        let mut market = Market::default();
        market.saw("Az", &[], 64, 5);
        market.told = told(&Json::parse(r#"{"Az":[128,5],"Bull":[2,4],"Bad":[0,1],"Odd":"x"}"#).unwrap());
        assert_eq!(market.told.len(), 2);
        assert_eq!(market.note("Az", 1, 5).as_deref(), Some("Market: 1eb (today)"));
        assert_eq!(market.note("Bull", 64, 5).as_deref(), Some("Market: 2e, all 64: 2eb (yesterday)"));
        market.told.insert("Az".to_owned(), (128, 6));
        assert_eq!(market.note("Az", 1, 6).as_deref(), Some("Market: 2eb (today)"));
    }

    #[test]
    fn todays_price_lines_are_read() {
        let lore = |line: &str| ["\u{E00A} Price".to_owned(), line.to_owned()];
        assert_eq!(lot(&lore("\u{F001} 2 x 16,262² (3²½ 62²)")), Some((2, 16_262)));
        assert_eq!(lot(&lore("\u{F001} 878² (13²½ 46²)")), Some((1, 878)));
    }
}
