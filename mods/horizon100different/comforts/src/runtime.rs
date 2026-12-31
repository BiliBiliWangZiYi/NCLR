// Comforts' sleep rules as a pure, testable library: the time-of-day window a
// sleeping bag may be used in, the wake time after a night (or day) sleep, the
// phantom-rest and bag-break rules, and the config file. This file is both the
// standalone Cargo library and the injected `crate::game::comforts` module.
//
// Ported from Comforts 9.0.5+1.21.1 (LGPL-3.0-or-later, local-only until the
// maintainer approves publishing). Behaviour extracted from the mod's public
// source (`ComfortsEvents.checkTime`/`getWakeTime`/`onSleep`, `ComfortsConfig`,
// `SleepingBagBlock.canRest`), reimplemented in Rust.

/// The mod id its config file and block ids use.
pub const MOD_ID: &str = "comforts";

/// The default server config, as `config/comforts-server.toml`: upstream's
/// own defaults and key spelling (`ComfortsConfig.java:68-152`).
pub const DEFAULT_CONFIG: &str = "\
# Comforts — server rules. Disabled features are upstream's own defaults.
# The time of day a sleeping bag can be used: NONE, DAY, NIGHT or DAY_OR_NIGHT.
sleepingBagUse = \"NIGHT\"
# The time of day a hammock can be used: NONE, DAY, NIGHT or DAY_OR_NIGHT.
hammockUse = \"DAY\"
# What percentage of players must sleep to skip the day. -1 uses the
# playersSleepingPercentage game rule.
daySleepingPercentage = -1
# Ticks added to (or removed from) the time players wake at after sleeping
# through the night.
dayWakeTimeOffset = 0
# Ticks added to (or removed from) the time players wake at after sleeping
# through the day.
nightWakeTimeOffset = 0
# Refuse another sleep for a while after one.
restrictSleeping = false
# How much of a sleep counts as tired time: after a sleep the next one is
# refused for sleeptime / restMultiplier ticks (1 to 20; larger sleeps sooner).
restMultiplier = 2.0
# A sleep in a sleeping bag resets the time since rest (phantoms).
sleepingBagsStopPhantoms = true
# A sleep in a hammock resets the time since rest (phantoms).
hammocksStopPhantoms = true
# Percent chance a sleeping bag breaks when its sleeper wakes.
sleepingBagBreakChance = 0
# Multiplied by a player's luck and subtracted from the break chance
# (upstream's code; positive luck lowers it). Clamped to -1..1.
sleepingBagBreakChanceLuckMultiplier = 0.0
# The status effects to apply to players after using the sleeping bag.
# Format: effect;duration(secs);power
sleepingBagEffects = []
";

/// Which hours a block may be slept in (`ComfortsConfig.ComfortsTimeUse`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeUse {
    /// Never.
    None,
    /// Inside the day span only.
    Day,
    /// Vanilla's own rule (night or a thunderstorm).
    Night,
    /// The day span, and vanilla's rule at night.
    DayOrNight,
}

impl TimeUse {
    /// The value upstream's file spells, case-insensitively.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().trim_matches('"').to_ascii_uppercase().as_str() {
            "NONE" => Some(Self::None),
            "DAY" => Some(Self::Day),
            "NIGHT" => Some(Self::Night),
            "DAY_OR_NIGHT" => Some(Self::DayOrNight),
            _ => None,
        }
    }

    /// The value [`format_config`] writes.
    #[cfg(test)]
    fn as_str(self) -> &'static str {
        match self {
            Self::None => "NONE",
            Self::Day => "DAY",
            Self::Night => "NIGHT",
            Self::DayOrNight => "DAY_OR_NIGHT",
        }
    }
}

/// What the port's sleep check says about a time of day
/// (`ComfortsEvents.Result`): grant the sleep, refuse it, or let vanilla's
/// own checks decide.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SleepCheck {
    /// Let the player sleep even where vanilla would refuse.
    Allow,
    /// Leave vanilla's answer alone.
    Default,
    /// Refuse with the "not possible now" message.
    Deny,
}

/// One configured wake effect (`sleepingBagEffects`):
/// `<effect>;<duration(secs)>;<power>`, as `ComfortsEvents.initializeEffects`
/// reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WakeEffect {
    /// The effect's registry id (`minecraft:speed`), resolved at the wake.
    pub id: String,
    /// The duration in ticks: the configured seconds (clamped to 1..1600) x 20.
    pub duration_ticks: i32,
    /// The amplifier: the configured power (clamped to 1..4) - 1.
    pub amplifier: i32,
}

/// The port's config, with upstream's defaults.
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub sleeping_bag_use: TimeUse,
    pub hammock_use: TimeUse,
    pub day_wake_time_offset: i64,
    pub night_wake_time_offset: i64,
    pub restrict_sleeping: bool,
    /// `restMultiplier`: how many ticks of sleep count as one tick of tired
    /// time (`ComfortsEvents.onWakeUp`).
    pub rest_multiplier: f64,
    pub sleeping_bags_stop_phantoms: bool,
    pub hammocks_stop_phantoms: bool,
    /// Percent, 0 to 100.
    pub sleeping_bag_break_chance: f64,
    /// `sleepingBagBreakChanceLuckMultiplier`: multiplied by the player's
    /// luck and subtracted from the break chance (`ComfortsEvents.onWakeUp`).
    pub sleeping_bag_break_chance_luck_multiplier: f64,
    /// `sleepingBagEffects`: the effects a long bag sleep applies on waking.
    pub sleeping_bag_effects: Vec<WakeEffect>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            sleeping_bag_use: TimeUse::Night,
            hammock_use: TimeUse::Day,
            day_wake_time_offset: 0,
            night_wake_time_offset: 0,
            restrict_sleeping: false,
            rest_multiplier: 2.0,
            sleeping_bags_stop_phantoms: true,
            hammocks_stop_phantoms: true,
            sleeping_bag_break_chance: 0.0,
            sleeping_bag_break_chance_luck_multiplier: 0.0,
            sleeping_bag_effects: Vec::new(),
        }
    }
}

/// The day span upstream measures before its offsets: `(100, 11900)`.
const DAY_START: i64 = 100;
const DAY_END: i64 = 11_900;

/// Upstream's clamp on both wake offsets (`defineInRange(…, -2000, 2000)`).
const WAKE_OFFSET_LIMIT: i64 = 2_000;

/// Upstream's clamp on `restMultiplier` (`defineInRange(…, 2.0, 1.0, 20.0)`).
const REST_MULTIPLIER_MIN: f64 = 1.0;
const REST_MULTIPLIER_MAX: f64 = 20.0;

fn clamp_i64(value: i64, low: i64, high: i64) -> i64 {
    value.clamp(low, high)
}

/// One `key = value` line's value, with a trailing comment and quotes removed.
fn value_of(line: &str) -> Option<(&str, &str)> {
    let (key, rest) = line.split_once('=')?;
    let mut value = rest.trim();
    if let Some(at) = value.find('#') {
        value = value[..at].trim();
    }
    Some((key.trim(), value.trim_matches('"')))
}

/// The port's config file. Unknown keys and values that cannot be read keep
/// the default; numbers are clamped to upstream's ranges, so a hand-edited
/// file can never make every sleep fail.
#[must_use]
pub fn parse_config(text: &str) -> Config {
    let mut config = Config::default();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with('[') {
            continue;
        }
        let Some((key, value)) = value_of(line) else {
            continue;
        };
        match key {
            "sleepingBagUse" | "sleeping_bag_use" => {
                if let Some(use_) = TimeUse::parse(value) {
                    config.sleeping_bag_use = use_;
                }
            }
            "hammockUse" | "hammock_use" => {
                if let Some(use_) = TimeUse::parse(value) {
                    config.hammock_use = use_;
                }
            }
            // Accepted for upstream parity. The day-sleep slice is deferred
            // and the pin has no sleep-count override, so nothing reads it.
            "daySleepingPercentage" | "day_sleeping_percentage" => {}
            "dayWakeTimeOffset" | "day_wake_time_offset" => {
                if let Ok(n) = value.parse::<i64>() {
                    config.day_wake_time_offset =
                        clamp_i64(n, -WAKE_OFFSET_LIMIT, WAKE_OFFSET_LIMIT);
                }
            }
            "nightWakeTimeOffset" | "night_wake_time_offset" => {
                if let Ok(n) = value.parse::<i64>() {
                    config.night_wake_time_offset =
                        clamp_i64(n, -WAKE_OFFSET_LIMIT, WAKE_OFFSET_LIMIT);
                }
            }
            "restrictSleeping" | "restrict_sleeping" => {
                if let Ok(b) = value.parse::<bool>() {
                    config.restrict_sleeping = b;
                }
            }
            "restMultiplier" | "rest_multiplier" => {
                if let Ok(n) = value.parse::<f64>()
                    && n.is_finite()
                {
                    config.rest_multiplier = n.clamp(REST_MULTIPLIER_MIN, REST_MULTIPLIER_MAX);
                }
            }
            "sleepingBagsStopPhantoms" | "sleeping_bags_stop_phantoms" => {
                if let Ok(b) = value.parse::<bool>() {
                    config.sleeping_bags_stop_phantoms = b;
                }
            }
            "hammocksStopPhantoms" | "hammocks_stop_phantoms" => {
                if let Ok(b) = value.parse::<bool>() {
                    config.hammocks_stop_phantoms = b;
                }
            }
            "sleepingBagBreakChance" | "sleeping_bag_break_chance" | "break_chance" => {
                if let Ok(n) = value.parse::<f64>()
                    && n.is_finite()
                {
                    config.sleeping_bag_break_chance = n.clamp(0.0, 100.0);
                }
            }
            "sleepingBagBreakChanceLuckMultiplier"
            | "sleeping_bag_break_chance_luck_multiplier" => {
                if let Ok(n) = value.parse::<f64>()
                    && n.is_finite()
                {
                    config.sleeping_bag_break_chance_luck_multiplier = n.clamp(-1.0, 1.0);
                }
            }
            "sleepingBagEffects" | "sleeping_bag_effects" => {
                config.sleeping_bag_effects = parse_effect_list(value);
            }
            _ => {}
        }
    }
    config
}

/// A `sleepingBagEffects` list (`["effect;secs;power", …]`; a bare entry works
/// too). Entries upstream's validator would refuse are skipped.
fn parse_effect_list(value: &str) -> Vec<WakeEffect> {
    let inner = value
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
        .unwrap_or(value);
    inner
        .split(',')
        .filter_map(|entry| parse_wake_effect(entry.trim()))
        .collect()
}

/// One `effect;duration(secs);power` entry, clamped as
/// `ComfortsEvents.initializeEffects` does. A field may be quoted
/// (`"minecraft:speed";10;1`, the list's written form).
fn parse_wake_effect(text: &str) -> Option<WakeEffect> {
    let mut parts = text.split(';');
    let id = parts.next()?.trim().trim_matches('"');
    let duration = parts.next()?.trim().trim_matches('"').parse::<i32>().ok()?;
    let power = parts.next()?.trim().trim_matches('"').parse::<i32>().ok()?;
    if parts.next().is_some() || id.is_empty() {
        return None;
    }
    Some(WakeEffect {
        id: id.to_owned(),
        duration_ticks: duration.clamp(1, 1600) * 20,
        amplifier: power.clamp(1, 4) - 1,
    })
}

/// The config file in upstream's key spelling, parsed back by
/// [`parse_config`].
#[cfg(test)]
fn format_config(config: &Config) -> String {
    let effects = config
        .sleeping_bag_effects
        .iter()
        .map(wake_effect_line)
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "\
# Comforts — server rules. Disabled features are upstream's own defaults.
# The time of day a sleeping bag can be used: NONE, DAY, NIGHT or DAY_OR_NIGHT.
sleepingBagUse = \"{}\"
# The time of day a hammock can be used: NONE, DAY, NIGHT or DAY_OR_NIGHT.
hammockUse = \"{}\"
# What percentage of players must sleep to skip the day. -1 uses the
# playersSleepingPercentage game rule.
daySleepingPercentage = -1
# Ticks added to (or removed from) the time players wake at after sleeping
# through the night.
dayWakeTimeOffset = {}
# Ticks added to (or removed from) the time players wake at after sleeping
# through the day.
nightWakeTimeOffset = {}
# Refuse another sleep for a while after one.
restrictSleeping = {}
# How much of a sleep counts as tired time: after a sleep the next one is
# refused for sleeptime / restMultiplier ticks (1 to 20; larger sleeps sooner).
restMultiplier = {:?}
# A sleep in a sleeping bag resets the time since rest (phantoms).
sleepingBagsStopPhantoms = {}
# A sleep in a hammock resets the time since rest (phantoms).
hammocksStopPhantoms = {}
# Percent chance a sleeping bag breaks when its sleeper wakes.
sleepingBagBreakChance = {}
# Multiplied by a player's luck and subtracted from the break chance
# (upstream's code; positive luck lowers it). Clamped to -1..1.
sleepingBagBreakChanceLuckMultiplier = {:?}
# The status effects to apply to players after using the sleeping bag.
# Format: effect;duration(secs);power
sleepingBagEffects = [{effects}]
",
        config.sleeping_bag_use.as_str(),
        config.hammock_use.as_str(),
        config.day_wake_time_offset,
        config.night_wake_time_offset,
        config.restrict_sleeping,
        config.rest_multiplier,
        config.sleeping_bags_stop_phantoms,
        config.hammocks_stop_phantoms,
        config.sleeping_bag_break_chance,
        config.sleeping_bag_break_chance_luck_multiplier,
    )
}

/// One `sleepingBagEffects` entry as the config file spells it.
#[cfg(test)]
fn wake_effect_line(effect: &WakeEffect) -> String {
    format!(
        "\"{};{};{}\"",
        effect.id,
        effect.duration_ticks / 20,
        effect.amplifier + 1
    )
}

/// The day span `(start, end)`, both exclusive, after upstream's two offsets
/// (`ComfortsEvents.checkTime`): the start never drops below one tick and the
/// span always keeps one.
#[must_use]
pub fn day_span(config: &Config) -> (i64, i64) {
    let start = (DAY_START + config.day_wake_time_offset).max(1);
    let end = (DAY_END + config.night_wake_time_offset).max(start + 1);
    (start, end)
}

/// Whether the port grants, refuses or defers a sleep at `time_of_day`
/// (`0` to `23999`).
#[must_use]
pub fn time_check(config: &Config, time_of_day: i64) -> SleepCheck {
    block_time_check(config, false, time_of_day)
}

/// `checkTime` by block class (`ComfortsEvents.checkTime`): a hammock reads
/// `hammockUse`, a sleeping bag reads `sleepingBagUse`; the day span and the
/// ALLOW/DEFAULT/DENY mapping are the same.
#[must_use]
pub fn block_time_check(config: &Config, hammock: bool, time_of_day: i64) -> SleepCheck {
    let (start, end) = day_span(config);
    let in_day = time_of_day > start && time_of_day < end;
    let use_ = if hammock {
        config.hammock_use
    } else {
        config.sleeping_bag_use
    };
    match use_ {
        TimeUse::None => SleepCheck::Deny,
        TimeUse::Night => SleepCheck::Default,
        TimeUse::Day if in_day => SleepCheck::Allow,
        TimeUse::Day => SleepCheck::Deny,
        TimeUse::DayOrNight if in_day => SleepCheck::Allow,
        TimeUse::DayOrNight => SleepCheck::Default,
    }
}

/// `Level.isDay`: the Overworld clock before `13_000` of its day.
#[must_use]
pub fn is_day(day_time: i64) -> bool {
    day_time.rem_euclid(24_000) < 13_000
}

/// The time everyone wakes at (`ComfortsEvents.getWakeTime`): a day sleeper
/// wakes at the coming night (`11_999`) plus the night offset, everyone else
/// at vanilla's morning plus the day offset. Never before `current`.
#[must_use]
pub fn wake_time(
    config: &Config,
    day_sleeping: bool,
    day: bool,
    current: i64,
    vanilla_target: i64,
) -> i64 {
    if day_sleeping && day {
        let next_day = current + 24_000;
        let dusk = (next_day - next_day.rem_euclid(24_000)) - 12_001;
        (dusk + config.night_wake_time_offset).max(current)
    } else {
        (vanilla_target + config.day_wake_time_offset).max(current)
    }
}

/// Whether a sleeping bag breaks on this wake, from the configured percent
/// chance and a roll in `0..1` (`ComfortsEvents.onWakeUp`).
#[must_use]
pub fn break_roll(chance_percent: f64, roll: f64) -> bool {
    chance_percent / 100.0 > roll
}

/// The break chance after luck (`ComfortsEvents.onWakeUp`): the configured
/// percent minus `luckMultiplier x luck`, as a percentage that may leave
/// 0..100. Upstream adjusts only when the multiplier is positive.
#[must_use]
pub fn break_chance_percent(chance_percent: f64, luck_multiplier: f64, luck: f64) -> f64 {
    let mut chance = chance_percent / 100.0;
    if luck_multiplier > 0.0 {
        chance -= luck_multiplier * luck;
    }
    chance * 100.0
}

/// Whether `block` is one of this port's sleeping beds. The pin recognises a
/// bed by an id ending in `_bed` (and so does the port's content), so the
/// family is the mod's namespace plus that suffix.
#[must_use]
pub fn is_sleeping_bed(block: &str) -> bool {
    block.starts_with("comforts:") && block.ends_with("_bed")
}

/// Whether `block` is one of this port's hammocks (`<colour>_hammock_bed`):
/// a sleeping bed whose time rule and phantom rule are the hammock keys'.
#[must_use]
pub fn is_hammock_bed(block: &str) -> bool {
    block.starts_with("comforts:") && block.ends_with("_hammock_bed")
}

/// Whether `item` is one of this port's hammock items: the placement hook
/// answers for the whole family, not one colour. A hammock block's item id is
/// the block id, so this is the same family rule as [`is_hammock_bed`].
#[must_use]
pub fn is_hammock_item(item: &str) -> bool {
    is_hammock_bed(item)
}

/// Whether a click face is vertical (`[0, 1, 0]` or `[0, -1, 0]`): a rope
/// mounts on wall faces only (`RopeAndNailBlock.getStateForPlacement` returns
/// null for a floor or ceiling click).
#[must_use]
pub fn is_vertical_face(face: [i32; 3]) -> bool {
    face[1] != 0
}

/// The unit step a horizontal `facing` name points along, or `None` for a
/// vertical or unknown name (a hammock never faces up or down).
#[must_use]
pub fn facing_vec(facing: &str) -> Option<[i32; 3]> {
    match facing {
        "north" => Some([0, 0, -1]),
        "south" => Some([0, 0, 1]),
        "west" => Some([-1, 0, 0]),
        "east" => Some([1, 0, 0]),
        _ => None,
    }
}

fn step(pos: [i32; 3], vec: [i32; 3], times: i32) -> [i32; 3] {
    [
        pos[0] + vec[0] * times,
        pos[1] + vec[1] * times,
        pos[2] + vec[2] * times,
    ]
}

/// The partner rope's cell: three steps along the first rope's facing from
/// the rope (`HammockItem.useOn`).
#[must_use]
pub fn partner_pos(rope: [i32; 3], facing: &str) -> Option<[i32; 3]> {
    facing_vec(facing).map(|vec| step(rope, vec, 3))
}

/// The hammock's two cells between partnered ropes, foot first.
#[must_use]
pub fn hammock_cells(rope: [i32; 3], facing: &str) -> Option<([i32; 3], [i32; 3])> {
    facing_vec(facing).map(|vec| (step(rope, vec, 1), step(rope, vec, 2)))
}

/// `hasPartneredRopes`: the facings are opposite horizontals and neither rope
/// is already supporting a hammock.
#[must_use]
pub fn ropes_partner(
    facing_a: &str,
    facing_b: &str,
    supporting_a: bool,
    supporting_b: bool,
) -> bool {
    !supporting_a
        && !supporting_b
        && match (facing_vec(facing_a), facing_vec(facing_b)) {
            (Some(a), Some(b)) => a == [-b[0], -b[1], -b[2]],
            _ => false,
        }
}

/// `dropRopeSupport`: from one broken half (its `part` and the bed's
/// `facing`), the two rope cells beyond the foot and beyond the head.
#[must_use]
pub fn rope_ends(half: [i32; 3], part: &str, facing: &str) -> Option<([i32; 3], [i32; 3])> {
    let vec = facing_vec(facing)?;
    let foot = match part {
        "foot" => half,
        "head" => step(half, vec, -1),
        _ => return None,
    };
    Some((step(foot, vec, -1), step(foot, vec, 2)))
}

/// `RopeAndNailBlock.canSurvive` -> `dropHammock`: whether a hammock half must
/// break because the neighbour that changed at `changed` is one of the two rope
/// cells it hangs from and no longer holds a rope.
#[must_use]
pub fn rope_support_gone(
    half: [i32; 3],
    part: &str,
    facing: &str,
    changed: [i32; 3],
    neighbour_is_rope: bool,
) -> bool {
    if neighbour_is_rope {
        return false;
    }
    rope_ends(half, part, facing)
        .is_some_and(|(first, second)| changed == first || changed == second)
}

/// `restrictSleeping`: a player whose tired time has not passed is refused
/// (`ComfortsEvents.onSleep`).
#[must_use]
pub fn may_sleep(restrict: bool, tired_until: i64, day_time: i64) -> bool {
    !restrict || tired_until <= day_time
}

/// The clock time another sleep is refused until, after a sleep of `slept`
/// ticks ending at `now` (`ComfortsEvents.onWakeUp`:
/// `wakeTime + timeSlept / restMultiplier`; a larger multiplier sleeps
/// sooner). `multiplier` comes from the clamped config, so it is at least 1.
#[must_use]
pub fn tired_until_after(now: i64, slept: i64, multiplier: f64) -> i64 {
    let window = (slept as f64 / multiplier).max(0.0);
    now.saturating_add(window as i64)
}

/// `RopeAndNailBlock.isSupporting`: a rope's support claim counts only while
/// a complete hammock hangs between the pair, so a claim left behind by a
/// shape-driven removal never blocks the next hammock.
#[must_use]
pub fn support_holds(claimed: bool, foot_half: bool, head_half: bool) -> bool {
    claimed && foot_half && head_half
}

/// `dropHammock`: whether a rope that claims support must drop the claim now
/// that `changed` (one of its neighbours) moved and no complete hammock stands
/// between the pair any more.
#[must_use]
pub fn support_clears(
    supporting: bool,
    rope: [i32; 3],
    facing: &str,
    changed: [i32; 3],
    foot_half: bool,
    head_half: bool,
) -> bool {
    if !supporting || support_holds(true, foot_half, head_half) {
        return false;
    }
    hammock_cells(rope, facing).is_some_and(|(foot, head)| changed == foot || changed == head)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every default is upstream's (`ComfortsConfig.java:68-152`).
    #[test]
    fn the_defaults_are_upstreams() {
        let config = Config::default();
        assert_eq!(config.sleeping_bag_use, TimeUse::Night);
        assert_eq!(config.day_wake_time_offset, 0);
        assert_eq!(config.night_wake_time_offset, 0);
        assert!(!config.restrict_sleeping);
        assert!(config.sleeping_bags_stop_phantoms);
        assert_eq!(config.sleeping_bag_break_chance, 0.0);
        assert_eq!(parse_config(DEFAULT_CONFIG), Config::default());
    }

    /// Upstream's file spells its keys in camelCase.
    #[test]
    fn parsing_reads_upstream_camel_case_keys() {
        let text = "\
sleepingBagUse = \"DAY\"
daySleepingPercentage = 50
dayWakeTimeOffset = -100
nightWakeTimeOffset = 200
restrictSleeping = true
sleepingBagsStopPhantoms = false
sleepingBagBreakChance = 25
";
        let config = parse_config(text);
        assert_eq!(config.sleeping_bag_use, TimeUse::Day);
        assert_eq!(config.day_wake_time_offset, -100);
        assert_eq!(config.night_wake_time_offset, 200);
        assert!(config.restrict_sleeping);
        assert!(!config.sleeping_bags_stop_phantoms);
        assert_eq!(config.sleeping_bag_break_chance, 25.0);
    }

    /// snake_case is accepted too, so a hand-written file works.
    #[test]
    fn parsing_also_reads_snake_case_keys() {
        let text = "\
sleeping_bag_use = \"DAY_OR_NIGHT\"
break_chance = 10
";
        let config = parse_config(text);
        assert_eq!(config.sleeping_bag_use, TimeUse::DayOrNight);
        assert_eq!(config.sleeping_bag_break_chance, 10.0);
    }

    /// A broken or out-of-range file falls back to the defaults and known
    /// ranges; it never makes the game refuse everything.
    #[test]
    fn parsing_ignores_unknown_keys_and_clamps_values() {
        let text = "\
unknownKey = 3
sleepingBagUse = \"SOMETIMES\"
daySleepingPercentage = 500
dayWakeTimeOffset = -9000
nightWakeTimeOffset = 9000
sleepingBagBreakChance = 250
";
        let config = parse_config(text);
        assert_eq!(config.sleeping_bag_use, TimeUse::Night);
        assert_eq!(config.day_wake_time_offset, -2000);
        assert_eq!(config.night_wake_time_offset, 2000);
        assert_eq!(config.sleeping_bag_break_chance, 100.0);
    }

    /// The written default file is what the parser reads back.
    #[test]
    fn the_written_config_round_trips() {
        assert_eq!(format_config(&Config::default()), DEFAULT_CONFIG);
        let mut config = parse_config("sleepingBagEffects = [\"minecraft:speed;10;1\"]\n");
        config.sleeping_bag_use = TimeUse::Day;
        config.sleeping_bag_break_chance = 12.5;
        config.sleeping_bag_break_chance_luck_multiplier = 0.5;
        config.day_wake_time_offset = -40;
        config.restrict_sleeping = true;
        assert_eq!(parse_config(&format_config(&config)), config);
    }

    /// `sleepingBagEffects` is the upstream list of `effect;duration(secs);power`
    /// entries: `ComfortsEvents.initializeEffects` parses each, clamps the seconds
    /// to 1..1600 and the power to 1..4, stores power - 1 as the amplifier and
    /// multiplies the seconds by 20. An entry it cannot read is skipped.
    #[test]
    fn parsing_reads_and_clamps_the_wake_effects() {
        let text = "sleepingBagEffects = [\"minecraft:speed;10;1\", \"minecraft:regeneration;5;4\", \"broken\", \"minecraft:haste;nope;1\"]\n";
        let config = parse_config(text);
        assert_eq!(config.sleeping_bag_effects.len(), 2, "two readable entries");
        assert_eq!(config.sleeping_bag_effects[0].id, "minecraft:speed");
        assert_eq!(config.sleeping_bag_effects[0].duration_ticks, 200);
        assert_eq!(config.sleeping_bag_effects[0].amplifier, 0);
        assert_eq!(config.sleeping_bag_effects[1].id, "minecraft:regeneration");
        assert_eq!(config.sleeping_bag_effects[1].duration_ticks, 100);
        assert_eq!(config.sleeping_bag_effects[1].amplifier, 3);
        let clamped_text =
            "sleepingBagEffects = [\"minecraft:speed;0;0\", \"minecraft:haste;5000;9\"]\n";
        let clamped = parse_config(clamped_text);
        assert_eq!(clamped.sleeping_bag_effects[0].duration_ticks, 20);
        assert_eq!(clamped.sleeping_bag_effects[0].amplifier, 0);
        assert_eq!(clamped.sleeping_bag_effects[1].duration_ticks, 32_000);
        assert_eq!(clamped.sleeping_bag_effects[1].amplifier, 3);
        assert!(
            parse_config("sleepingBagEffects = []\n")
                .sleeping_bag_effects
                .is_empty()
        );
    }

    /// `ComfortsEvents.onWakeUp` subtracts `luckMultiplier x luck` from the break
    /// fraction, only when the multiplier is positive; the key is clamped to
    /// upstream's -1..1 (`defineInRange(..., 0.0, -1.0, 1.0)`).
    #[test]
    fn the_luck_multiplier_moves_the_break_chance() {
        assert_eq!(break_chance_percent(100.0, 1.0, 1.0), 0.0);
        assert!(!break_roll(break_chance_percent(100.0, 1.0, 1.0), 0.0));
        assert_eq!(break_chance_percent(100.0, 0.0, 1.0), 100.0);
        assert_eq!(break_chance_percent(100.0, -1.0, 1.0), 100.0);
        assert_eq!(break_chance_percent(50.0, 1.0, -1.0), 150.0);
        assert!(break_roll(break_chance_percent(50.0, 1.0, -1.0), 0.999));
        let high = parse_config("sleepingBagBreakChanceLuckMultiplier = 3\n");
        assert_eq!(high.sleeping_bag_break_chance_luck_multiplier, 1.0);
        let low = parse_config("sleeping_bag_break_chance_luck_multiplier = -3\n");
        assert_eq!(low.sleeping_bag_break_chance_luck_multiplier, -1.0);
    }

    /// Neither new key changes the defaults: no effects, no luck multiplier.
    #[test]
    fn the_default_wake_effects_and_luck_multiplier_are_upstreams() {
        let config = Config::default();
        assert!(config.sleeping_bag_effects.is_empty());
        assert_eq!(config.sleeping_bag_break_chance_luck_multiplier, 0.0);
        assert!(DEFAULT_CONFIG.contains("sleepingBagEffects = []"));
        assert!(DEFAULT_CONFIG.contains("sleepingBagBreakChanceLuckMultiplier = 0.0"));
    }

    /// A sleeping bag defaults to NIGHT: vanilla's own rule decides, so the
    /// hook never refuses a night sleep and never grants a day one.
    #[test]
    fn the_night_use_defers_to_vanilla_at_night_and_day() {
        let config = Config::default();
        assert_eq!(time_check(&config, 18_000), SleepCheck::Default);
        assert_eq!(time_check(&config, 6_000), SleepCheck::Default);
    }

    /// A DAY block (a hammock) may sleep inside the day span and is refused
    /// outside it, which is the opposite of a bed.
    #[test]
    fn the_day_use_allows_the_day_span_and_refuses_the_night() {
        let config = Config {
            sleeping_bag_use: TimeUse::Day,
            ..Config::default()
        };
        assert_eq!(time_check(&config, 6_000), SleepCheck::Allow);
        assert_eq!(time_check(&config, 18_000), SleepCheck::Deny);
        // The span is exclusive at both ends (`ComfortsEvents.checkTime`).
        assert_eq!(time_check(&config, 100), SleepCheck::Deny);
        assert_eq!(time_check(&config, 11_900), SleepCheck::Deny);
        assert_eq!(time_check(&config, 101), SleepCheck::Allow);
    }

    /// `NONE` refuses every hour, as upstream's `ComfortsTimeUse.NONE`.
    #[test]
    fn the_none_use_never_sleeps() {
        let config = Config {
            sleeping_bag_use: TimeUse::None,
            ..Config::default()
        };
        assert_eq!(time_check(&config, 6_000), SleepCheck::Deny);
        assert_eq!(time_check(&config, 18_000), SleepCheck::Deny);
    }

    /// `DAY_OR_NIGHT` grants the day span and leaves the night to vanilla.
    #[test]
    fn the_day_or_night_use_grants_the_day_and_defers_at_night() {
        let config = Config {
            sleeping_bag_use: TimeUse::DayOrNight,
            ..Config::default()
        };
        assert_eq!(time_check(&config, 6_000), SleepCheck::Allow);
        assert_eq!(time_check(&config, 18_000), SleepCheck::Default);
    }

    /// The two offsets move the day span's ends (upstream clamps the start
    /// above zero and keeps the span at least one tick).
    #[test]
    fn the_day_span_follows_the_offsets() {
        assert_eq!(day_span(&Config::default()), (100, 11_900));
        let moved = Config {
            day_wake_time_offset: -500,
            night_wake_time_offset: 300,
            ..Config::default()
        };
        assert_eq!(day_span(&moved), (1, 12_200));
        let collapsed = Config {
            day_wake_time_offset: -2_000,
            night_wake_time_offset: -2_000,
            ..Config::default()
        };
        assert_eq!(day_span(&collapsed), (1, 9_900));
    }

    /// `getWakeTime`: a night sleep wakes at the morning plus the day offset;
    /// a day sleep at the coming night plus the night offset; never before now.
    #[test]
    fn the_wake_time_uses_the_matching_offset() {
        // A night sleeper at 18 000: vanilla's next morning is 24 000.
        assert_eq!(
            wake_time(&Config::default(), false, false, 18_000, 24_000),
            24_000
        );
        let later = Config {
            day_wake_time_offset: 500,
            ..Config::default()
        };
        assert_eq!(wake_time(&later, false, false, 18_000, 24_000), 24_500);
        let earlier = Config {
            day_wake_time_offset: -24_000,
            ..Config::default()
        };
        assert_eq!(
            wake_time(&earlier, false, false, 18_000, 24_000),
            18_000,
            "never before the current time"
        );
        // A day sleeper at 6 000 wakes at 11 999 (the coming night).
        let dusk = Config {
            night_wake_time_offset: -1,
            ..Config::default()
        };
        assert_eq!(wake_time(&dusk, true, true, 6_000, 24_000), 11_998);
        let later_dusk = Config {
            night_wake_time_offset: 200,
            ..Config::default()
        };
        assert_eq!(wake_time(&later_dusk, true, true, 6_000, 24_000), 12_199);
        // A day sleeper whose day has already ended uses the night rule.
        assert_eq!(wake_time(&later_dusk, true, false, 18_000, 24_000), 24_000);
    }

    /// A sleeping bag breaks after a long sleep with the configured chance.
    #[test]
    fn the_break_roll_uses_the_percentage() {
        assert!(!break_roll(0.0, 0.0));
        assert!(break_roll(100.0, 0.999));
        assert!(break_roll(50.0, 0.49));
        assert!(!break_roll(50.0, 0.5));
    }

    /// Only the port's own bag blocks are heard; a vanilla bed never is.
    #[test]
    fn only_comforts_beds_are_recognised() {
        assert!(is_sleeping_bed("comforts:sleeping_bed"));
        assert!(!is_sleeping_bed("minecraft:white_bed"));
        assert!(!is_sleeping_bed("comforts:sleeping_bag_white"));
        assert!(!is_sleeping_bed("comforts:hammock"));
    }

    /// `restrictSleeping`: a player who just slept is told to wait.
    #[test]
    fn the_restriction_refuses_until_the_tired_time() {
        assert!(may_sleep(false, 30_000, 20_000));
        assert!(!may_sleep(true, 30_000, 20_000));
        assert!(may_sleep(true, 20_000, 20_000));
        assert!(may_sleep(true, 0, 20_000));
    }

    /// `Level.isDay` splits the Overworld clock at 13 000.
    #[test]
    fn the_day_splits_at_thirteen_thousand() {
        assert!(is_day(6_000));
        assert!(is_day(12_999));
        assert!(!is_day(13_000));
        assert!(!is_day(18_000));
        assert!(!is_day(23_999));
        assert!(is_day(24_000));
    }

    /// Upstream's hammock defaults: `hammockUse = DAY`, `hammocksStopPhantoms = true`
    /// (`ComfortsConfig.java`, `FINDINGS.md` time-of-day rules), and the written
    /// default file carries both keys.
    #[test]
    fn the_hammock_defaults_are_upstreams() {
        let config = Config::default();
        assert_eq!(config.hammock_use, TimeUse::Day);
        assert!(config.hammocks_stop_phantoms);
        assert!(DEFAULT_CONFIG.contains("hammockUse = \"DAY\""));
        assert!(DEFAULT_CONFIG.contains("hammocksStopPhantoms = true"));
    }

    /// The hammock keys parse in upstream camelCase and snake_case spellings.
    #[test]
    fn parsing_reads_the_hammock_keys() {
        let config = parse_config("hammockUse = \"NIGHT\"\nhammocksStopPhantoms = false\n");
        assert_eq!(config.hammock_use, TimeUse::Night);
        assert!(!config.hammocks_stop_phantoms);
        let snake = parse_config("hammock_use = \"DAY_OR_NIGHT\"\n");
        assert_eq!(snake.hammock_use, TimeUse::DayOrNight);
        assert!(snake.hammocks_stop_phantoms, "unset key keeps the default");
    }

    /// `checkTime` branches by block class: at the defaults a hammock allows the
    /// day span and refuses the night, while a sleeping bag defers both hours.
    #[test]
    fn the_hammock_time_check_uses_hammock_use_not_the_bags() {
        let config = Config::default();
        assert_eq!(block_time_check(&config, true, 6_000), SleepCheck::Allow);
        assert_eq!(block_time_check(&config, true, 18_000), SleepCheck::Deny);
        assert_eq!(block_time_check(&config, false, 6_000), SleepCheck::Default);
        assert_eq!(
            block_time_check(&config, false, 18_000),
            SleepCheck::Default
        );
        let flipped = Config {
            hammock_use: TimeUse::None,
            ..Config::default()
        };
        assert_eq!(block_time_check(&flipped, true, 6_000), SleepCheck::Deny);
        assert_eq!(
            block_time_check(&flipped, false, 6_000),
            SleepCheck::Default,
            "the bag rule is untouched by the hammock key"
        );
    }

    /// Only the port's hammock ids are hammocks: `<colour>_hammock_bed` in the
    /// comforts namespace (the `_bed` suffix the sleep path needs).
    #[test]
    fn only_hammock_beds_are_recognised_as_hammocks() {
        assert!(is_hammock_bed("comforts:white_hammock_bed"));
        assert!(!is_hammock_bed("comforts:sleeping_bed"));
        assert!(!is_hammock_bed("comforts:red_sleeping_bed"));
        assert!(!is_hammock_bed("minecraft:white_bed"));
        assert!(!is_hammock_bed("comforts:hammock_white"));
    }

    /// Every hammock colour is one family for the placement hook: the held
    /// item's id is the block's id, so all 16 colours answer, and the bags,
    /// the rope and another mod's ids never do.
    #[test]
    fn every_hammock_colour_is_a_hammock_item() {
        for colour in [
            "white",
            "orange",
            "magenta",
            "light_blue",
            "yellow",
            "lime",
            "pink",
            "gray",
            "light_gray",
            "cyan",
            "purple",
            "blue",
            "brown",
            "green",
            "red",
            "black",
        ] {
            assert!(
                is_hammock_item(&format!("comforts:{colour}_hammock_bed")),
                "{colour} is a hammock"
            );
        }
        assert!(!is_hammock_item("comforts:sleeping_bed"));
        assert!(!is_hammock_item("comforts:red_sleeping_bed"));
        assert!(!is_hammock_item("comforts:rope_and_nail"));
        assert!(!is_hammock_item("foo:white_hammock_bed"));
    }

    /// `HammockItem.useOn` geometry: the partner rope stands three cells along
    /// the first rope's facing, and the hammock halves fill the two cells between.
    #[test]
    fn the_partner_rope_and_hammock_cells_follow_the_facing() {
        assert_eq!(partner_pos([0, 64, 0], "east"), Some([3, 64, 0]));
        assert_eq!(partner_pos([0, 64, 0], "west"), Some([-3, 64, 0]));
        assert_eq!(partner_pos([0, 64, 0], "north"), Some([0, 64, -3]));
        assert_eq!(partner_pos([0, 64, 0], "south"), Some([0, 64, 3]));
        assert_eq!(partner_pos([0, 64, 0], "up"), None);
        assert_eq!(
            hammock_cells([0, 64, 0], "east"),
            Some(([1, 64, 0], [2, 64, 0]))
        );
        assert_eq!(hammock_cells([0, 64, 0], "down"), None);
    }

    /// `hasPartneredRopes`: opposite facings and neither rope supporting yet.
    #[test]
    fn partnered_ropes_need_opposite_facings_and_no_support() {
        assert!(ropes_partner("east", "west", false, false));
        assert!(ropes_partner("north", "south", false, false));
        assert!(!ropes_partner("east", "east", false, false));
        assert!(!ropes_partner("east", "west", true, false));
        assert!(!ropes_partner("east", "west", false, true));
        assert!(!ropes_partner("east", "up", false, false));
    }

    /// `RopeAndNailBlock.getStateForPlacement` returns null for a floor or
    /// ceiling click: the rope mounts on wall faces only, and the click is
    /// refused (nothing placed, the stack kept) on both sides.
    #[test]
    fn a_vertical_click_face_is_refused_for_the_rope() {
        assert!(is_vertical_face([0, 1, 0]), "the top face");
        assert!(is_vertical_face([0, -1, 0]), "the bottom face");
        assert!(!is_vertical_face([1, 0, 0]), "the east face");
        assert!(!is_vertical_face([-1, 0, 0]), "the west face");
        assert!(!is_vertical_face([0, 0, 1]), "the south face");
        assert!(!is_vertical_face([0, 0, -1]), "the north face");
    }

    /// `dropRopeSupport`: from either broken half, the ropes stand one cell
    /// beyond the foot and one beyond the head.
    #[test]
    fn the_rope_ends_stand_beyond_both_halves() {
        assert_eq!(
            rope_ends([2, 64, 0], "head", "east"),
            Some(([0, 64, 0], [3, 64, 0]))
        );
        assert_eq!(
            rope_ends([1, 64, 0], "foot", "east"),
            Some(([0, 64, 0], [3, 64, 0]))
        );
        assert_eq!(
            rope_ends([5, 64, 5], "foot", "north"),
            Some(([5, 64, 6], [5, 64, 3]))
        );
        assert_eq!(rope_ends([0, 64, 0], "head", "up"), None);
        assert_eq!(rope_ends([0, 64, 0], "middle", "east"), None);
    }

    /// `RopeAndNailBlock.canSurvive` -> `dropHammock`: a hammock half breaks
    /// when the neighbour that changed is one of its two rope cells and no
    /// longer holds a rope.
    #[test]
    fn a_hammock_half_loses_support_when_its_rope_changed_away() {
        // The foot at [1,64,0] facing east hangs from the ropes at [0,64,0] and [3,64,0].
        assert!(rope_support_gone(
            [1, 64, 0],
            "foot",
            "east",
            [0, 64, 0],
            false
        ));
        assert!(
            rope_support_gone([1, 64, 0], "foot", "east", [3, 64, 0], false),
            "the far rope counts too"
        );
        assert!(
            !rope_support_gone([1, 64, 0], "foot", "east", [0, 64, 0], true),
            "a rope still there keeps the hammock"
        );
        assert!(
            !rope_support_gone([1, 64, 0], "foot", "east", [1, 64, -1], false),
            "another neighbour is not a rope cell"
        );
        // The head at [2,64,0] hangs from the same two ropes.
        assert!(rope_support_gone(
            [2, 64, 0],
            "head",
            "east",
            [3, 64, 0],
            false
        ));
        assert!(!rope_support_gone(
            [2, 64, 0],
            "middle",
            "east",
            [3, 64, 0],
            false
        ));
    }

    /// `RopeAndNailBlock.isSupporting`: a rope's claim counts only while a
    /// complete hammock hangs between the pair, so a claim left behind by a
    /// shape-driven removal never blocks the next hammock.
    #[test]
    fn a_support_claim_holds_only_while_a_hammock_hangs() {
        assert!(support_holds(true, true, true));
        assert!(
            !support_holds(true, false, true),
            "a stale claim is not support"
        );
        assert!(!support_holds(true, true, false));
        assert!(
            !support_holds(false, true, true),
            "an unclaimed rope does not support"
        );
    }

    /// `restMultiplier` scales the tired window after a sleep
    /// (`ComfortsEvents.onWakeUp`: `wakeTime + timeSlept / restMultiplier`):
    /// a slept-away night (~6000 ticks) leaves a player tired for ~3000 ticks
    /// at the default 2.0 and ~300 at upstream's maximum 20.
    #[test]
    fn the_rest_multiplier_scales_the_tired_window() {
        assert_eq!(tired_until_after(24_000, 6_000, 2.0), 27_000);
        assert_eq!(tired_until_after(24_000, 6_000, 20.0), 24_300);
        assert_eq!(tired_until_after(24_000, 6_000, 1.0), 30_000);
        assert_eq!(tired_until_after(24_000, 0, 2.0), 24_000);
        assert_eq!(
            tired_until_after(i64::MAX - 1, 10, 1.0),
            i64::MAX,
            "saturates instead of overflowing"
        );
    }

    /// The `restMultiplier` key parses in both spellings and clamps to
    /// upstream's range (`defineInRange("restMultiplier", 2.0, 1.0, 20.0)`),
    /// like every other numeric key: a broken file never makes every sleep fail.
    #[test]
    fn parsing_reads_and_clamps_the_rest_multiplier() {
        assert_eq!(parse_config("restMultiplier = 5\n").rest_multiplier, 5.0);
        assert_eq!(
            parse_config("rest_multiplier = 10.5\n").rest_multiplier,
            10.5
        );
        assert_eq!(
            parse_config("restMultiplier = 1000\n").rest_multiplier,
            20.0,
            "upstream's maximum"
        );
        assert_eq!(parse_config("restMultiplier = 0.5\n").rest_multiplier, 1.0);
        assert_eq!(
            parse_config("restMultiplier = nope\n").rest_multiplier,
            2.0,
            "an unreadable value keeps the default"
        );
        assert_eq!(parse_config("restMultiplier = NaN\n").rest_multiplier, 2.0);
    }

    /// `dropHammock`: a rope that claims support drops the claim when one of
    /// its hammock cells changed and no complete hammock stands there any more.
    #[test]
    fn a_rope_drops_its_claim_when_a_hammock_cell_changes() {
        let rope = [3, 64, 5];
        let (foot, head) = hammock_cells(rope, "east").expect("east is horizontal");
        assert!(support_clears(true, rope, "east", foot, false, false));
        assert!(
            support_clears(true, rope, "east", head, true, false),
            "either cell changed"
        );
        assert!(
            !support_clears(true, rope, "east", foot, true, true),
            "a hung hammock keeps the claim"
        );
        assert!(
            !support_clears(false, rope, "east", foot, false, false),
            "nothing claimed, nothing to clear"
        );
        assert!(
            !support_clears(true, rope, "east", [9, 64, 9], false, false),
            "another neighbour is not a hammock cell"
        );
        assert!(
            !support_clears(true, rope, "up", foot, false, false),
            "a vertical facing has no hammock cells"
        );
    }
}
