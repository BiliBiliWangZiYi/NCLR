//! Which guild holds each territory and since when, from Wynncraft's public API.
use crate::json::Json;
use std::collections::HashMap;
use std::sync::{PoisonError, RwLock};

pub const LIST: &str = "/guild/list/territory";

#[derive(Clone, Debug, PartialEq)]
pub struct Owner {
    pub guild: String,
    pub prefix: String,
    /// Seconds since 1970.
    pub since: u64,
}

static OWNERS: RwLock<Option<HashMap<String, Owner>>> = RwLock::new(None);

/// Seconds since 1970 of `2026-12-26T10:56:52.241000Z`.
pub fn seconds(time: &str) -> Option<u64> {
    let n: Vec<i64> = time.split(|c: char| !c.is_ascii_digit()).take(6).map(str::parse).collect::<Result<_, _>>().ok()?;
    let [year, month, day, hour, minute, second] = n[..] else { return None };
    // Years that begin in March, so the odd day comes last.
    let (year, month) = if month > 2 { (year, month - 3) } else { (year - 1, month + 9) };
    let days = year * 365 + year.div_euclid(4) - year.div_euclid(100) + year.div_euclid(400) + (month * 153 + 2) / 5 + day - 719_469;
    u64::try_from(days * 86_400 + hour * 3600 + minute * 60 + second).ok()
}

fn read(json: &Json) -> HashMap<String, Owner> {
    let owner = |place: &Json| {
        let text = |key| Some(place.at(&["guild", key]).text()?.to_owned());
        Some(Owner { guild: text("name")?, prefix: text("prefix")?, since: seconds(place.at(&["acquired"]).text()?)? })
    };
    json.entries().iter().filter_map(|(name, place)| Some((name.clone(), owner(place)?))).collect()
}

pub fn learn(json: &Json) {
    let new = read(json);
    if !new.is_empty() {
        *OWNERS.write().unwrap_or_else(PoisonError::into_inner) = Some(new);
    }
}

pub fn of(place: &str) -> Option<Owner> {
    OWNERS.read().unwrap_or_else(PoisonError::into_inner).as_ref()?.get(place).cloned()
}

/// A colour of its own for each guild, always the same.
pub fn colour(prefix: &str) -> u32 {
    let mix = prefix.bytes().fold(0x811C_9DC5_u32, |mix, b| (mix ^ u32::from(b)).wrapping_mul(0x0100_0193));
    let part = |shift: u32| 80 + (mix >> shift & 0xFF) * 175 / 255;
    part(0) << 16 | part(8) << 8 | part(16)
}

/// `3d 4h`, `4h 12m` or `12m`.
pub fn span(seconds: u64) -> String {
    let (days, hours, minutes) = (seconds / 86_400, seconds / 3600 % 24, seconds / 60 % 60);
    match (days, hours) {
        (0, 0) => format!("{minutes}m"),
        (0, _) => format!("{hours}h {minutes}m"),
        _ => format!("{days}d {hours}h"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_who_holds_a_territory() {
        assert_eq!(seconds("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(seconds("2024-02-29T12:00:05.5Z"), Some(1_709_208_005));
        assert_eq!(seconds("never"), None);
        let json = Json::parse(r#"{"Detlas":{"guild":{"name":"Some Guild","prefix":"SoG"},"acquired":"1970-01-02T00:00:00Z"},"Ragni":{"guild":null}}"#).unwrap();
        let all = read(&json);
        assert_eq!((all.len(), all["Detlas"].since, all["Detlas"].prefix.as_str()), (1, 86_400, "SoG"));
        assert_eq!([span(700), span(15_120), span(273_600)], ["11m", "4h 12m", "3d 4h"]);
    }
}
