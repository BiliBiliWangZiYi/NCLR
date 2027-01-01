//! What experience comes to in levels, and dates.

/// What each level takes of a skill, on top of the one before.
const SKILL: [u32; 60] = [
    50, 125, 200, 300, 500, 750, 1000, 1500, 2000, 3500, 5000, 7500, 10_000, 15_000, 20_000, 30_000, 50_000, 75_000, 100_000, 200_000,
    300_000, 400_000, 500_000, 600_000, 700_000, 800_000, 900_000, 1_000_000, 1_100_000, 1_200_000, 1_300_000, 1_400_000, 1_500_000,
    1_600_000, 1_700_000, 1_800_000, 1_900_000, 2_000_000, 2_100_000, 2_200_000, 2_300_000, 2_400_000, 2_500_000, 2_600_000, 2_750_000,
    2_900_000, 3_100_000, 3_400_000, 3_700_000, 4_000_000, 4_300_000, 4_600_000, 4_900_000, 5_200_000, 5_500_000, 5_800_000, 6_100_000,
    6_400_000, 6_700_000, 7_000_000,
];
const RUNES: [u32; 25] = [
    50, 100, 125, 160, 200, 250, 315, 400, 500, 625, 785, 1000, 1250, 1565, 2000, 2500, 3125, 4000, 5000, 6250, 7850, 9800, 12_250,
    15_300, 19_050,
];
const SOCIAL: [u32; 25] = [
    50, 100, 150, 250, 500, 750, 1000, 1250, 1500, 2000, 2500, 3000, 3750, 4500, 6000, 8000, 10_000, 12_500, 15_000, 20_000, 25_000,
    30_000, 35_000, 40_000, 50_000,
];
const CATACOMBS: [u32; 50] = [
    50, 75, 110, 160, 230, 330, 470, 670, 950, 1340, 1890, 2665, 3760, 5260, 7380, 10_300, 14_400, 20_000, 27_600, 38_000, 52_500, 71_500,
    97_000, 132_000, 180_000, 243_000, 328_000, 445_000, 600_000, 800_000, 1_065_000, 1_410_000, 1_900_000, 2_500_000, 3_300_000,
    4_300_000, 5_600_000, 7_200_000, 9_200_000, 12_000_000, 15_000_000, 19_000_000, 24_000_000, 30_000_000, 38_000_000, 48_000_000,
    60_000_000, 75_000_000, 93_000_000, 116_250_000,
];
const MOUNTAIN: [u32; 10] = [0, 3000, 9000, 25_000, 60_000, 100_000, 150_000, 210_000, 290_000, 400_000];
/// A pet's, from the first of a common one; the rarer start further on.
const PET: [u32; 119] = [
    100, 110, 120, 130, 145, 160, 175, 190, 210, 230, 250, 275, 300, 330, 360, 400, 440, 490, 540, 600, 660, 730, 800, 880, 960, 1050,
    1150, 1260, 1380, 1510, 1650, 1800, 1960, 2130, 2310, 2500, 2700, 2920, 3160, 3420, 3700, 4000, 4350, 4750, 5200, 5700, 6300, 7000,
    7800, 8700, 9700, 10_800, 12_000, 13_300, 14_700, 16_200, 17_800, 19_500, 21_300, 23_200, 25_200, 27_400, 29_800, 32_400, 35_200,
    38_200, 41_400, 44_800, 48_400, 52_200, 56_200, 60_400, 64_800, 69_400, 74_200, 79_200, 84_700, 90_700, 97_200, 104_200, 111_700,
    119_700, 128_200, 137_200, 146_700, 156_700, 167_700, 179_700, 192_700, 206_700, 221_700, 237_700, 254_700, 272_700, 291_700, 311_700,
    333_700, 357_700, 383_700, 411_700, 441_700, 476_700, 516_700, 561_700, 611_700, 666_700, 726_700, 791_700, 861_700, 936_700,
    1_016_700, 1_101_700, 1_191_700, 1_286_700, 1_386_700, 1_496_700, 1_616_700, 1_746_700, 1_886_700,
];

/// A level, how far the next one is from 0 to 1, and what is had and needed for it (0 at the end).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Level {
    pub level: u32,
    pub part: f64,
    pub have: f64,
    pub need: f64,
}
fn climb(mut xp: f64, steps: impl Iterator<Item = u32>) -> Level {
    let mut level = 0;
    for step in steps {
        let step = f64::from(step);
        if xp < step {
            return Level { level, part: (xp / step).max(0.0), have: xp.max(0.0), need: step };
        }
        xp -= step;
        level += 1;
    }
    Level { level, part: 0.0, have: xp, need: 0.0 }
}
/// The level of skill `name`, as Hypixel writes it, no higher than `cap`.
pub fn skill(name: &str, xp: f64, cap: usize) -> Level {
    let steps: &[u32] = match name {
        "RUNECRAFTING" => &RUNES,
        "SOCIAL" => &SOCIAL,
        _ => &SKILL,
    };
    climb(xp, steps.iter().copied().take(cap))
}
pub fn catacombs(xp: f64) -> Level {
    climb(xp, CATACOMBS.into_iter())
}
pub fn mountain(xp: f64) -> Level {
    climb(xp, MOUNTAIN.into_iter())
}
fn boss(name: &str) -> &'static [u32] {
    match name {
        "zombie" => &[5, 15, 200, 1000, 5000, 20_000, 100_000, 400_000, 1_000_000],
        "spider" => &[5, 25, 200, 1000, 5000, 20_000, 100_000, 400_000, 1_000_000],
        "vampire" => &[20, 75, 240, 840, 2400],
        _ => &[10, 30, 250, 1500, 5000, 20_000, 100_000, 400_000, 1_000_000],
    }
}
pub fn slayer(name: &str, xp: f64) -> u32 {
    boss(name).iter().filter(|&&s| xp >= f64::from(s)).count() as u32
}
/// The experience the next level takes in all.
pub fn slayer_next(name: &str, xp: f64) -> Option<f64> {
    boss(name).iter().map(|&s| f64::from(s)).find(|s| xp < *s)
}
pub fn forest(xp: f64) -> Level {
    climb(xp, [0, 3000, 9000, 25_000, 60_000, 100_000, 150_000, 200_000].into_iter())
}
pub fn garden(xp: f64) -> Level {
    climb(xp, [0, 70, 70, 140, 240, 600, 1500, 2000, 2500, 3000, 10_000, 10_000, 10_000, 10_000, 10_000].into_iter())
}
/// The milestones of a crop, the last ones all alike; `kind` is how many times wheat's it takes.
pub fn crop(id: &str, kind: &str, have: f64) -> Level {
    const WHEAT: [u32; 24] = [
        30, 50, 80, 200, 350, 700, 1500, 2500, 3500, 5000, 6500, 8000, 10_000, 20_000, 35_000, 50_000, 75_000, 100_000, 175_000, 250_000, 375_000,
        400_000, 450_000, 650_000,
    ];
    const CARROT: [u32; 24] = [
        100, 150, 250, 500, 1000, 2000, 4500, 9000, 12_000, 15_000, 20_000, 25_000, 35_000, 70_000, 120_000, 180_000, 250_000, 350_000, 600_000,
        850_000, 1_100_000, 1_400_000, 1_800_000, 2_200_000,
    ];
    let (steps, last, times) = match kind.strip_prefix('x').and_then(|n| n.parse().ok()) {
        Some(times) => (WHEAT, 800_000, times),
        None => (CARROT, 2_600_000, 1),
    };
    let own = move |(n, step): (usize, u32)| if id == "MOONFLOWER" && n == 4 { 700 } else { step * times };
    climb(have, steps.into_iter().chain([last; 22]).enumerate().map(own))
}
/// How many of a crop the milestone after `tier` takes, or `None` at the end.
pub fn crop_step(id: &str, kind: &str, tier: u32) -> Option<f64> {
    let mut have = 0.0;
    loop {
        let at = crop(id, kind, have);
        if at.need == 0.0 {
            return None;
        }
        if at.level >= tier {
            return Some(at.need);
        }
        have += at.need;
    }
}
/// The rarities of pets, in the order of the item table's ids.
pub const TIERS: [&str; 6] = ["COMMON", "UNCOMMON", "RARE", "EPIC", "LEGENDARY", "MYTHIC"];
pub fn pet(kind: &str, tier: usize, xp: f64) -> Level {
    let from = [0, 6, 11, 16, 20, 20][tier.min(5)];
    let steps = PET.into_iter().skip(from).take(99);
    let more = if ["GOLDEN_DRAGON", "JADE_DRAGON", "ROSE_DRAGON"].contains(&kind) { 100 } else { 0 };
    // Hatched at 100, they go on: the first steps are short.
    let more = [0, 5555].into_iter().chain(std::iter::repeat(1_886_700)).take(more);
    let mut found = climb(xp, steps.chain(more));
    found.level += 1;
    found
}

/// The day of `millis` since 1970, `2019.07.08`.
pub fn day(millis: f64) -> String {
    let days = (millis / 86_400_000.0).floor() as i64 + 719_468;
    let era = days.div_euclid(146_097);
    let of_era = days.rem_euclid(146_097);
    let year = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let shifted = (5 * of_year + 2) / 153;
    let month = if shifted < 10 { shifted + 3 } else { shifted - 9 };
    let year = year + era * 400 + i64::from(month <= 2);
    format!("{year}.{month:02}.{:02}", of_year - (153 * shifted + 2) / 5 + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tables_come_to_the_known_totals() {
        // From Hypixel's own list of skills.
        let sum = |steps: &[u32]| steps.iter().map(|&s| u64::from(s)).sum::<u64>();
        assert_eq!([sum(&SKILL[..25]), sum(&SKILL[..50]), sum(&SKILL)], [3_022_425, 55_172_425, 111_672_425]);
        assert_eq!([sum(&RUNES), sum(&SOCIAL)], [94_450, 272_800]);
        assert_eq!(sum(&CATACOMBS), 569_809_640);
        assert_eq!(sum(&MOUNTAIN), 1_247_000);
        assert_eq!([0, 6, 11, 16, 20].map(|from| sum(&PET[from..from + 99])), [5_624_785, 8_644_220, 12_626_665, 18_608_500, 25_353_230]);
    }

    #[test]
    fn experience_gives_levels() {
        assert_eq!(skill("COMBAT", 0.0, 60), Level { level: 0, part: 0.0, have: 0.0, need: 50.0 });
        assert_eq!((skill("COMBAT", 112.5, 60).level, skill("COMBAT", 112.5, 60).part), (1, 0.5));
        assert_eq!([skill("FARMING", 2e8, 50).level, skill("FARMING", 2e8, 60).level, skill("SOCIAL", 1e9, 25).level], [50, 60, 25]);
        assert_eq!([catacombs(1e9).level, mountain(0.0).level, mountain(1e7).level], [50, 1, 10]);
        assert_eq!([slayer("zombie", 1_000_000.0), slayer("wolf", 9.0), slayer("vampire", 2400.0)], [9, 0, 5]);
        assert_eq!([pet("BAT", 4, 0.0).level, pet("BAT", 4, 25_353_230.0).level, pet("BAT", 0, 5_624_784.0).level], [1, 100, 99]);
        assert_eq!([pet("GOLDEN_DRAGON", 4, 25_353_230.0).level, pet("GOLDEN_DRAGON", 4, 1e9).level], [101, 200]);
        assert_eq!([day(0.0), day(1_562_544_000_000.0), day(1_709_164_800_000.0)], ["1970.01.01", "2019.07.08", "2024.02.29"]);
    }
}
