//! The sky and the names of dimensions, without the game.

const MOONS: [&str; 8] = ["Full moon", "Waning gibbous", "Third quarter", "Waning crescent", "New moon", "Waxing crescent", "First quarter", "Waxing gibbous"];

pub fn moon_name(id: u32) -> &'static str {
    MOONS[id as usize % 8]
}

/// A dimension's ID in two: who adds it, and its name.
pub fn dimension(id: &str) -> (&str, &str) {
    id.split_once(':').unwrap_or(("minecraft", id))
}

/// Whether `asked` is this dimension, with or without who adds it.
pub fn is_dimension(id: &str, asked: &str) -> bool {
    id == asked || dimension(id).1 == asked
}

/// The day's light, from how much the sky is darkened by the hour and the weather.
pub fn day_light(darkened: i32) -> i32 {
    (15 - darkened).clamp(0, 15)
}

/// The sky's light at a place that gets `sky` of it.
pub fn sky_light(sky: i32, darkened: i32) -> i32 {
    (sky - darkened).clamp(0, 15)
}

/// Sunny: daytime, with neither rain nor thunder.
pub fn sunny(time: Option<i64>, raining: bool, thunder: bool) -> bool {
    !raining && !thunder && time.is_some_and(|t| t.rem_euclid(24000) < 12000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dimensions_go_by_either_name() {
        assert_eq!(dimension("twilightforest:twilight_forest"), ("twilightforest", "twilight_forest"));
        assert!(is_dimension("minecraft:the_nether", "the_nether") && is_dimension("minecraft:the_nether", "minecraft:the_nether"));
        assert!(!is_dimension("minecraft:the_nether", "minecraft"));
    }

    #[test]
    fn the_sky() {
        assert_eq!([moon_name(0), moon_name(4), moon_name(7)], ["Full moon", "New moon", "Waxing gibbous"]);
        assert_eq!([day_light(0), day_light(11), sky_light(15, 4), sky_light(3, 11)], [15, 4, 11, 0]);
        assert!(sunny(Some(24000 * 3 + 6000), false, false));
        assert!(!sunny(Some(18000), false, false) && !sunny(Some(6000), true, false) && !sunny(None, false, false));
    }
}
