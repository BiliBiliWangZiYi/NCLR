//! The Père Fouettard's rules, with no game in them: where and when it may
//! appear, which phase it is in, how its sack takes and lets go of a player.
//! Times are in game ticks (20 a second).

pub const KIND: &str = "pere_fouettard:pere_fouettard";
pub const MAX_HEALTH: f32 = 300.0;
pub const WHIP_DAMAGE: f32 = 8.0;
pub const HUNT_SPEED: f64 = 0.42;

/// The Depths zone: `max(|x|, |z|)` from 2000 to 2999 blocks.
pub const DEPTHS: std::ops::RangeInclusive<i64> = 2000..=2999;
/// At most one within this many blocks of a player.
pub const ONE_PER_RADIUS: f64 = 128.0;
/// Never despawns while a player is this close.
pub const KEEP_RADIUS: f64 = 64.0;
/// Stalking distance.
pub const STALK_MIN: f64 = 20.0;
pub const STALK_MAX: f64 = 40.0;
/// Stalking turns into hunting after 20 seconds.
pub const HUNT_AFTER: u32 = 20 * 20;
/// The sack: once every 15 s, within 3 blocks, for 6 s, 2 damage a second,
/// escaped by dealing a tenth of the boss's maximum health (30 of its own 300;
/// more once Apotheosis writes its tier's health over it).
pub const SACK_COOLDOWN: u32 = 15 * 20;
pub const SACK_REACH: f64 = 3.0;
pub const SACK_HOLD: u32 = 6 * 20;
pub const SACK_DAMAGE: f32 = 2.0;
pub const SACK_ESCAPE_SHARE: f32 = 0.1;

/// The damage that frees a player from the sack of a boss whose maximum
/// health is `max_health`: `SACK_ESCAPE_SHARE` of it, its own 300 when the
/// maximum is unknown.
pub fn sack_escape(max_health: f32) -> f32 {
    let max = if max_health.is_finite() && max_health > 0.0 {
        max_health
    } else {
        MAX_HEALTH
    };
    max * SACK_ESCAPE_SHARE
}

/// A hook's entity kind as its id: Horizon names a mod's mob
/// `minecraft:<mod>:<name>` in some hooks.
pub fn kind_id(kind: &str) -> &str {
    match kind.strip_prefix("minecraft:") {
        Some(rest) if rest.contains(':') => rest,
        _ => kind,
    }
}

pub fn is_boss(kind: &str) -> bool {
    kind_id(kind) == KIND
}

/// Whether a block position is in the Depths zone.
pub fn in_depths(x: f64, z: f64) -> bool {
    let (x, z) = (x.floor() as i64, z.floor() as i64);
    DEPTHS.contains(&x.abs().max(z.abs()))
}

/// Night by the overworld clock, as monsters see it (13000 to 23000).
pub fn is_night(day_time: i64) -> bool {
    (13_000..23_000).contains(&day_time.rem_euclid(24_000))
}

/// What a spawn attempt near a player knows.
#[derive(Clone, Copy, Debug)]
pub struct SpawnCheck {
    pub overworld: bool,
    pub day_time: i64,
    /// Standing on snow, or in a snowy biome.
    pub snowy: bool,
    pub pos: [f64; 3],
    /// Whether one is already within `ONE_PER_RADIUS` of the player.
    pub one_nearby: bool,
    /// Whether this night was drawn as a Père Fouettard night (`night_drawn`).
    pub night_drawn: bool,
}

/// Whether the Père Fouettard may appear here and now.
pub fn may_spawn(c: &SpawnCheck) -> bool {
    c.overworld
        && is_night(c.day_time)
        && c.snowy
        && in_depths(c.pos[0], c.pos[2])
        && !c.one_nearby
        && c.night_drawn
}

/// About one night in three: the draw for a night, the same all night long
/// for a given world seed and day.
pub fn night_drawn(seed: i64, day_time: i64) -> bool {
    let day = day_time.div_euclid(24_000) as u64;
    let mut h = (seed as u64) ^ day.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    h ^= h >> 33;
    h = h.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    h ^= h >> 33;
    h % 3 == 0
}

/// Kept while any player is within `KEEP_RADIUS`.
pub fn keep(nearest_player: Option<f64>) -> bool {
    nearest_player.is_some_and(|d| d < KEEP_RADIUS)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Follows from 20 to 40 blocks, hides while watched.
    Stalk,
    /// Sprints, whips, uses the sack.
    Hunt,
    /// Carries a player in its sack and flees.
    Sack,
}

/// The phase after `age` ticks alive.
pub fn phase(age: u32, was_hit: bool, carrying: bool) -> Phase {
    if carrying {
        Phase::Sack
    } else if was_hit || age >= HUNT_AFTER {
        Phase::Hunt
    } else {
        Phase::Stalk
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StalkMove {
    /// The player looks at it: stand still behind cover.
    Hide,
    /// Too far: come closer.
    Close,
    /// Too close: back away.
    Back,
    /// In the band: wait.
    Hold,
}

pub fn stalk_move(distance: f64, watched: bool) -> StalkMove {
    if watched {
        StalkMove::Hide
    } else if distance > STALK_MAX {
        StalkMove::Close
    } else if distance < STALK_MIN {
        StalkMove::Back
    } else {
        StalkMove::Hold
    }
}

/// Whether a player looking along `look` (a unit vector) from `eye` sees a
/// point: within 30 degrees of the view.
pub fn watched(eye: [f64; 3], look: [f64; 3], at: [f64; 3]) -> bool {
    let d = [at[0] - eye[0], at[1] - eye[1], at[2] - eye[2]];
    let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    if len < 1e-6 {
        return true;
    }
    (d[0] * look[0] + d[1] * look[1] + d[2] * look[2]) / len > 30f64.to_radians().cos()
}

/// Whether the sack may take a player: its cooldown is over and the player
/// is within reach.
pub fn may_grab(ticks_since_last: u32, distance: f64) -> bool {
    ticks_since_last >= SACK_COOLDOWN && distance < SACK_REACH
}

/// A player in the sack.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sack {
    pub victim: u128,
    pub ticks: u32,
    /// Damage the victim dealt to the boss since it was taken.
    pub struck: f32,
    /// Damage that frees the victim (`sack_escape`).
    pub escape: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SackTick {
    /// Still inside; hurt the victim by this much this tick (0 most ticks).
    Hold { hurt: f32 },
    /// Six seconds are up: let go.
    Release,
}

impl Sack {
    /// The sack of a boss whose maximum health is `max_health`.
    pub fn new(victim: u128, max_health: f32) -> Self {
        Sack {
            victim,
            ticks: 0,
            struck: 0.0,
            escape: sack_escape(max_health),
        }
    }

    /// One tick: 2 damage each full second, let go after `SACK_HOLD`.
    pub fn tick(&mut self) -> SackTick {
        self.ticks += 1;
        if self.ticks >= SACK_HOLD {
            return SackTick::Release;
        }
        let hurt = if self.ticks % 20 == 0 {
            SACK_DAMAGE
        } else {
            0.0
        };
        SackTick::Hold { hurt }
    }

    /// The victim hit the boss: true once the escape is earned.
    pub fn struck(&mut self, amount: f32) -> bool {
        if amount.is_finite() && amount > 0.0 {
            self.struck += amount;
        }
        self.struck >= self.escape
    }
}

/// Size of the body (the zombie template's box is replaced with this).
pub const WIDTH: f64 = 0.8;
pub const HEIGHT: f64 = 2.6;
pub const EYE_HEIGHT: f64 = 2.35;
/// Bells ring every two seconds while it stalks.
pub const BELL_EVERY: u32 = 40;
/// XP the boss drops on death, on top of its loot table.
pub const DEATH_XP: i16 = 50;
/// The summoning bell: a bell carrying this custom name.
pub const GRELOT_ITEM: &str = "minecraft:bell";
/// The name's translation key, its English text and its French text.
pub const GRELOT_NAMES: [&str; 3] = [
    "item.pere_fouettard.grelot",
    "Whip Father's Bell",
    "Grelot du Père Fouettard",
];
pub const SACK_NAME: &str = "Whip Father's Sack";

/// What the boss drops (item, count; the bundle is named `SACK_NAME`).
/// `data/pere_fouettard/loot_table/entities/pere_fouettard.json` in the
/// `.hmod` holds the same list.
pub const LOOT: [(&str, u32); 3] = [
    ("minecraft:bundle", 1),
    ("minecraft:coal", 4),
    ("minecraft:diamond", 3),
];

/// Whether a stack used is the summoning bell.
pub fn is_grelot(item: &str, custom_name: Option<&str>) -> bool {
    item == GRELOT_ITEM && custom_name.is_some_and(|n| GRELOT_NAMES.contains(&n.trim()))
}

/// Whether a used bell may summon: at night in the overworld, none alive.
pub fn may_summon(overworld: bool, day_time: i64, one_alive: bool) -> bool {
    overworld && is_night(day_time) && !one_alive
}

/// Snow underfoot or a snowy biome.
pub fn is_snowy(block_below: &str, block_at: &str, biome: Option<&str>) -> bool {
    let snow = |b: &str| {
        matches!(
            kind_id(b),
            "minecraft:snow" | "minecraft:snow_block" | "minecraft:powder_snow"
        )
    };
    snow(block_below)
        || snow(block_at)
        || biome.is_some_and(|b| {
            ["snow", "frozen", "ice", "grove", "jagged_peaks"]
                .iter()
                .any(|k| b.contains(k))
        })
}

/// What the boss knows at the start of a tick.
#[derive(Clone, Copy, Debug)]
pub struct TickInput {
    pub age: u32,
    pub was_hit: bool,
    pub ticks_since_sack: u32,
    /// The nearest player: distance, and whether it looks at the boss.
    pub nearest: Option<(f64, bool)>,
}

/// What the boss does this tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    /// No player around: nothing.
    Idle,
    /// Stalking; `bell` rings the bells this tick.
    Stalk { step: StalkMove, bell: bool },
    /// Hunting at `HUNT_SPEED`; `grab` throws the nearest player in the sack.
    Hunt { grab: bool },
    /// Carrying a player.
    Carry(SackTick),
}

/// One tick of the boss, by phase. `sack` is advanced when it holds a player.
pub fn tick(input: &TickInput, sack: Option<&mut Sack>) -> Action {
    if let Some(sack) = sack {
        return Action::Carry(sack.tick());
    }
    let Some((distance, watched)) = input.nearest else {
        return Action::Idle;
    };
    match phase(input.age, input.was_hit, false) {
        Phase::Stalk => Action::Stalk {
            step: stalk_move(distance, watched),
            bell: input.age % BELL_EVERY == 0,
        },
        _ => Action::Hunt {
            grab: may_grab(input.ticks_since_sack, distance),
        },
    }
}

/// A boss that hasn't ticked for this long is in an unloaded chunk.
pub const UNLOADED_TICKS: u32 = 40;

/// Whether a boss last ticked on `last_seen` is unloaded at `now`.
pub fn unloaded(last_seen: u32, now: u32) -> bool {
    now.wrapping_sub(last_seen) > UNLOADED_TICKS
}

/// A boss already followed, as `arrival` needs it.
#[derive(Clone, Copy, Debug)]
pub struct Known {
    pub id: u32,
    pub uuid: Option<u128>,
    pub last_seen: u32,
}

/// What to do with a boss ticking under an id that isn't followed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrival {
    /// Follow it.
    Fresh,
    /// The same boss as this id, reloaded under a new one.
    Moved(u32),
    /// An old boss reloaded while another took its place: it goes away.
    Duplicate,
}

/// `seen_before` is the mark a boss keeps once it ticked.
pub fn arrival(known: &[Known], uuid: Option<u128>, seen_before: bool, now: u32) -> Arrival {
    if let Some(same) = known.iter().find(|k| uuid.is_some() && k.uuid == uuid) {
        return Arrival::Moved(same.id);
    }
    // Two ticks of slack: the other may not have ticked yet this tick.
    let another = known.iter().any(|k| now.wrapping_sub(k.last_seen) <= 2);
    if seen_before && another {
        Arrival::Duplicate
    } else {
        Arrival::Fresh
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn depths_zone_bounds() {
        assert!(!in_depths(1999.9, 0.0));
        assert!(in_depths(2000.0, 0.0));
        assert!(in_depths(-2999.0, 10.0));
        // Block -3000 holds x = -2999.5.
        assert!(!in_depths(-2999.5, 10.0));
        assert!(in_depths(5.0, -2500.0));
        assert!(!in_depths(3000.0, 0.0));
        assert!(!in_depths(2500.0, 3000.0));
    }

    #[test]
    fn spawn_needs_night_snow_depths_overworld_and_no_other() {
        let ok = SpawnCheck {
            overworld: true,
            day_time: 18_000,
            snowy: true,
            pos: [2100.0, 70.0, -40.0],
            one_nearby: false,
            night_drawn: true,
        };
        assert!(may_spawn(&ok));
        assert!(!may_spawn(&SpawnCheck {
            day_time: 6_000,
            ..ok
        }));
        assert!(may_spawn(&SpawnCheck {
            day_time: 24_000 * 5 + 14_000,
            ..ok
        }));
        assert!(!may_spawn(&SpawnCheck { snowy: false, ..ok }));
        assert!(!may_spawn(&SpawnCheck {
            overworld: false,
            ..ok
        }));
        assert!(!may_spawn(&SpawnCheck {
            pos: [1500.0, 70.0, 0.0],
            ..ok
        }));
        assert!(!may_spawn(&SpawnCheck {
            one_nearby: true,
            ..ok
        }));
        assert!(!may_spawn(&SpawnCheck {
            night_drawn: false,
            ..ok
        }));
    }

    #[test]
    fn about_one_night_in_three() {
        let drawn = (0..3000)
            .filter(|d| night_drawn(12345, d * 24_000 + 15_000))
            .count();
        assert!((800..1200).contains(&drawn), "{drawn} of 3000 nights");
        // The same all night.
        assert_eq!(
            night_drawn(7, 24_000 * 9 + 13_000),
            night_drawn(7, 24_000 * 9 + 22_999)
        );
    }

    #[test]
    fn phase_turns_to_hunt_after_20_s_or_a_hit() {
        assert_eq!(phase(0, false, false), Phase::Stalk);
        assert_eq!(phase(399, false, false), Phase::Stalk);
        assert_eq!(phase(400, false, false), Phase::Hunt);
        assert_eq!(phase(10, true, false), Phase::Hunt);
        assert_eq!(phase(10, true, true), Phase::Sack);
    }

    #[test]
    fn stalking_keeps_its_distance_and_hides_when_watched() {
        assert_eq!(stalk_move(30.0, true), StalkMove::Hide);
        assert_eq!(stalk_move(50.0, false), StalkMove::Close);
        assert_eq!(stalk_move(10.0, false), StalkMove::Back);
        assert_eq!(stalk_move(25.0, false), StalkMove::Hold);
        assert!(watched([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 10.0]));
        assert!(!watched(
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            [0.0, 0.0, -10.0]
        ));
    }

    #[test]
    fn sack_grabs_within_3_blocks_every_15_s() {
        assert!(may_grab(300, 2.5));
        assert!(!may_grab(299, 2.5));
        assert!(!may_grab(300, 3.0));
    }

    #[test]
    fn sack_hurts_each_second_and_releases_after_6_s() {
        let mut sack = Sack::new(1, MAX_HEALTH);
        let mut hurt = 0.0;
        let mut ticks = 0;
        loop {
            ticks += 1;
            match sack.tick() {
                SackTick::Hold { hurt: h } => hurt += h,
                SackTick::Release => break,
            }
        }
        assert_eq!(ticks, 120);
        // Seconds 1 to 5 hurt; the sixth lets go.
        assert_eq!(hurt, 10.0);
    }

    #[test]
    fn escape_counter_needs_30_damage() {
        let mut sack = Sack::new(1, MAX_HEALTH);
        assert!(!sack.struck(12.0));
        assert!(!sack.struck(f32::NAN));
        assert!(!sack.struck(-5.0));
        assert!(!sack.struck(17.9));
        assert!(sack.struck(0.1));
    }

    #[test]
    fn escape_is_a_tenth_of_the_max_health() {
        // Apotheosis writes 1024 (the game's cap) over the boss's 300.
        let mut sack = Sack::new(1, 1024.0);
        assert!(!sack.struck(30.0));
        assert!(!sack.struck(72.0));
        assert!(sack.struck(0.5));
        assert_eq!(sack_escape(300.0), 30.0);
        assert_eq!(sack_escape(0.0), 30.0);
        assert_eq!(sack_escape(f32::NAN), 30.0);
    }

    #[test]
    fn kind_reads_both_spellings() {
        assert!(is_boss("pere_fouettard:pere_fouettard"));
        assert!(is_boss("minecraft:pere_fouettard:pere_fouettard"));
        assert!(!is_boss("minecraft:zombie"));
        assert!(keep(Some(63.0)));
        assert!(!keep(Some(64.0)));
        assert!(!keep(None));
    }

    #[test]
    fn a_tick_follows_the_phase() {
        let base = TickInput {
            age: 40,
            was_hit: false,
            ticks_since_sack: 1000,
            nearest: Some((30.0, false)),
        };
        assert_eq!(
            tick(&base, None),
            Action::Stalk {
                step: StalkMove::Hold,
                bell: true
            }
        );
        assert_eq!(
            tick(
                &TickInput {
                    age: 41,
                    nearest: Some((30.0, true)),
                    ..base
                },
                None
            ),
            Action::Stalk {
                step: StalkMove::Hide,
                bell: false
            }
        );
        assert_eq!(
            tick(
                &TickInput {
                    nearest: None,
                    ..base
                },
                None
            ),
            Action::Idle
        );
        // Hit, or 20 s old: hunts, and grabs only within 3 blocks.
        assert_eq!(
            tick(
                &TickInput {
                    was_hit: true,
                    ..base
                },
                None
            ),
            Action::Hunt { grab: false }
        );
        assert_eq!(
            tick(
                &TickInput {
                    age: 400,
                    nearest: Some((2.0, true)),
                    ..base
                },
                None
            ),
            Action::Hunt { grab: true }
        );
        assert_eq!(
            tick(
                &TickInput {
                    age: 400,
                    ticks_since_sack: 10,
                    nearest: Some((2.0, true)),
                    ..base
                },
                None
            ),
            Action::Hunt { grab: false }
        );
        // Carrying: the sack ticks, whatever the player does.
        let mut sack = Sack::new(9, MAX_HEALTH);
        assert_eq!(
            tick(&base, Some(&mut sack)),
            Action::Carry(SackTick::Hold { hurt: 0.0 })
        );
        assert_eq!(sack.ticks, 1);
    }

    #[test]
    fn loot_is_the_sack_coal_and_three_diamonds() {
        assert!(LOOT.contains(&("minecraft:bundle", 1)));
        assert!(LOOT.contains(&("minecraft:diamond", 3)));
        assert!(
            LOOT.iter()
                .any(|(item, n)| *item == "minecraft:coal" && *n > 0)
        );
        assert_eq!(DEATH_XP, 50);
        assert_eq!(SACK_NAME, "Whip Father's Sack");
    }

    #[test]
    fn the_grelot_is_a_bell_with_its_name() {
        assert!(is_grelot(
            "minecraft:bell",
            Some("Grelot du Père Fouettard")
        ));
        assert!(is_grelot("minecraft:bell", Some("Whip Father's Bell")));
        assert!(is_grelot(
            "minecraft:bell",
            Some("item.pere_fouettard.grelot")
        ));
        assert!(!is_grelot("minecraft:bell", None));
        assert!(!is_grelot("minecraft:bell", Some("Cloche")));
        assert!(!is_grelot(
            "minecraft:coal_block",
            Some("Grelot du Père Fouettard")
        ));
        assert!(may_summon(true, 14_000, false));
        assert!(!may_summon(true, 6_000, false));
        assert!(!may_summon(true, 14_000, true));
        assert!(!may_summon(false, 14_000, false));
    }

    #[test]
    fn snow_or_a_snowy_biome() {
        assert!(is_snowy("minecraft:snow_block", "minecraft:air", None));
        assert!(is_snowy("minecraft:grass_block", "minecraft:snow", None));
        assert!(is_snowy(
            "minecraft:stone",
            "minecraft:air",
            Some("minecraft:snowy_taiga")
        ));
        assert!(!is_snowy(
            "minecraft:grass_block",
            "minecraft:air",
            Some("minecraft:plains")
        ));
    }

    #[test]
    fn an_unloaded_boss_is_let_go() {
        assert!(!unloaded(100, 100));
        assert!(!unloaded(100, 140));
        assert!(unloaded(100, 141));
        // The counter wraps.
        assert!(!unloaded(u32::MAX, 5));
    }

    #[test]
    fn a_reloaded_boss_is_taken_back_never_doubled() {
        let other = Known {
            id: 7,
            uuid: Some(1),
            last_seen: 100,
        };
        // Alone: followed again, whether new or reloaded.
        assert_eq!(arrival(&[], Some(1), true, 100), Arrival::Fresh);
        assert_eq!(arrival(&[], Some(1), false, 100), Arrival::Fresh);
        // The same one under a new id, before it was let go.
        assert_eq!(arrival(&[other], Some(1), true, 110), Arrival::Moved(7));
        // Another was called meanwhile: the old one goes away.
        assert_eq!(arrival(&[other], Some(2), true, 101), Arrival::Duplicate);
        // A second one summoned by hand stays, as before.
        assert_eq!(arrival(&[other], Some(2), false, 101), Arrival::Fresh);
        // The other one is itself unloading.
        assert_eq!(arrival(&[other], Some(2), true, 120), Arrival::Fresh);
        // Unknown identities are never taken for the same boss.
        let nameless = Known {
            uuid: None,
            ..other
        };
        assert_eq!(arrival(&[nameless], None, false, 101), Arrival::Fresh);
    }
}
