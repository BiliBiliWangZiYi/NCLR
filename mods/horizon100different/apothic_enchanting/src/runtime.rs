// Apothic Enchanting's enchanting-table engine, pure and game-free.
//
// Everything here comes from Apothic Enchanting 1.6.4 (branch `1.21`,
// commit `3df39de4a564941b5b8856745467682ae8974e16`) — `EnchantmentTableStats`,
// `EnchantingStatRegistry`, `ApothEnchantmentHelper`, `Arcana`,
// `LegacyRarity` and `MiscUtil` — read for behaviour, not copied. The jar's
// own `data/apothic_enchanting/enchanting_stats/*.json` supply the shelf
// numbers; `FINDINGS.md` records each source.
//
// The module is injected into `crate::game::apothic_enchanting` and is also
// the standalone crate's library, so it must never name a game type.

/// The table block this slice adds.
pub const TABLE_BLOCK: &str = "apothic_enchanting:apothic_enchanting_table";
/// Its content menu type.
pub const TABLE_MENU: &str = "apothic_enchanting:enchanting_table";
/// The fuel the second slot takes (`Tags.Items.ENCHANTING_FUELS` in 1.21.1,
/// whose only member is lapis lazuli).
pub const LAPIS: &str = "minecraft:lapis_lazuli";
/// The item being enchanted.
pub const ITEM_SLOT: usize = 0;
/// The fuel slot.
pub const LAPIS_SLOT: usize = 1;
/// How many slots the table's block entity has.
pub const SLOT_COUNT: usize = 2;
/// How many data slots its menu syncs.
pub const DATA_SLOTS: usize = 7;

/// `data[0]`: the table's Eterna, rounded.
pub const DATA_ETERNA: usize = 0;
/// `data[1]`: Quanta, rounded.
pub const DATA_QUANTA: usize = 1;
/// `data[2]`: Arcana, rounded.
pub const DATA_ARCANA: usize = 2;
/// `data[3]`: clues shown (`EnchantmentTableStats.clues`, 1 by default).
pub const DATA_CLUES: usize = 3;
/// `data[4..7]`: the three offers' levels (`ApothEnchantmentMenu.costs`).
pub const DATA_COST: usize = 4;

/// The most Eterna a table may reach (`EnchantmentTableStats`' clamp).
pub const MAX_STAT: f32 = 100.0;
/// The Eterna a table with no shelves is treated as (`slotsChanged`: "Allow
/// for enchanting with no bookshelves as vanilla does").
pub const FLOOR_ETERNA: f32 = 1.5;
/// The most power an offer may roll (`Mth.clamp(..., 1, 200)`).
pub const MAX_POWER: i32 = 200;
/// Quanta every table starts with (`EnchantmentTableStats.Builder`).
pub const BASE_QUANTA: f32 = 15.0;
/// Clues every table starts with (`EnchantmentTableStats.Builder`).
pub const BASE_CLUES: i32 = 1;
/// A shelf's default Eterna cap (`EnchantingStatRegistry.Stats.CODEC`).
pub const DEFAULT_MAX_ETERNA: f32 = 30.0;

/// The Hellshelf's contribution, from the jar's
/// `data/apothic_enchanting/enchanting_stats/hellshelf.json`
/// (`maxEterna` 45, `eterna` 3, `quanta` 3, `arcana` 0; no flags).
pub const HELLSHELF_STATS: ShelfStats = ShelfStats::new(45.0, 3.0, 3.0, 0.0);

/// The Seashelf's contribution, from the jar's
/// `data/apothic_enchanting/enchanting_stats/seashelf.json`
/// (`maxEterna` 45, `eterna` 3, `quanta` 0, `arcana` 3; no flags).
pub const SEASHELF_STATS: ShelfStats = ShelfStats::new(45.0, 3.0, 0.0, 3.0);

/// The Deepshelf's contribution, from the jar's
/// `data/apothic_enchanting/enchanting_stats/deepshelf.json`
/// (`maxEterna` 70, `eterna` 5, `quanta` 5, `arcana` 5; no flags).
pub const DEEPSHELF_STATS: ShelfStats = ShelfStats::new(70.0, 5.0, 5.0, 5.0);

/// A shelf's answer on the pin's `enchant_power_bonus` hook
/// (`IBlockExtension.getEnchantPowerBonus`): Apothic's Eterna in NeoForge's
/// enchant-power unit, where one unit is one bookshelf.
///
/// `EnchantingStatRegistry.getEterna` doubles the power of a block with no stat
/// file, so one unit of power is two Eterna and a shelf answers half its
/// Eterna. A vanilla table adds the answers, truncates the sum and caps it at
/// 15, so a single Hellshelf (`1.5`) counts as one bookshelf there; the
/// Apothic table reads the stat file itself and uses the full `3`.
#[must_use]
pub fn enchant_power(stats: ShelfStats) -> f32 {
    stats.eterna / 2.0
}

/// One shelf's contribution, as `enchanting_stats/<name>.json` writes it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ShelfStats {
    /// The most Eterna this block may contribute up to.
    pub max_eterna: f32,
    /// The Eterna it contributes.
    pub eterna: f32,
    /// The Quanta it contributes (may be negative).
    pub quanta: f32,
    /// The Arcana it contributes.
    pub arcana: f32,
    /// The extra clues it shows.
    pub clues: i32,
    /// Whether it allows treasure enchantments (`allowsTreasure`).
    pub treasure: bool,
    /// Whether it stabilises the table (`providesStability`).
    pub stable: bool,
}

impl ShelfStats {
    /// The contribution of a vanilla bookshelf: `BlockState.getEnchantPowerBonus`
    /// is 1, which `EnchantingStatRegistry.getEterna` doubles, and a block with
    /// no stat file keeps the default cap of 30 (`EnchantmentStatBlock`).
    #[must_use]
    pub const fn vanilla_bookshelf() -> Self {
        Self {
            max_eterna: DEFAULT_MAX_ETERNA,
            eterna: 2.0,
            quanta: 0.0,
            arcana: 0.0,
            clues: 0,
            treasure: false,
            stable: false,
        }
    }

    /// A block from the jar's stat files.
    #[must_use]
    pub const fn new(max_eterna: f32, eterna: f32, quanta: f32, arcana: f32) -> Self {
        Self {
            max_eterna,
            eterna,
            quanta,
            arcana,
            clues: 0,
            treasure: false,
            stable: false,
        }
    }
}

/// The table's computed stats (`EnchantmentTableStats`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TableStats {
    /// Eterna: 1 point is 1 offer level.
    pub eterna: f32,
    /// Quanta: 1 point is 1 % of power variance.
    pub quanta: f32,
    /// Arcana: 1 threshold grants one more enchantment.
    pub arcana: f32,
    /// Clues shown to the player.
    pub clues: i32,
    /// Treasure enchantments may roll (`allowsTreasure`).
    pub treasure: bool,
    /// The table is stable: no negative Quanta (`providesStability`).
    pub stable: bool,
}

impl TableStats {
    /// `EnchantmentTableStats.Builder.build`: the base Quanta and clue, then
    /// every shelf, then the step-ladder that caps contributions by each
    /// block's own maximum — lowest maxima are counted first.
    #[must_use]
    pub fn from_shelves(shelves: &[ShelfStats]) -> Self {
        let (mut eterna, mut quanta) = (0.0_f32, BASE_QUANTA);
        let (mut arcana, mut clues) = (0.0_f32, BASE_CLUES);
        let (mut treasure, mut stable) = (false, false);
        // One entry per distinct cap, as `Float2FloatOpenHashMap` groups them.
        let mut by_cap: Vec<(f32, f32)> = Vec::new();
        for shelf in shelves {
            quanta += shelf.quanta;
            arcana += shelf.arcana;
            clues += shelf.clues;
            treasure |= shelf.treasure;
            stable |= shelf.stable;
            match by_cap.iter_mut().find(|(cap, _)| *cap == shelf.max_eterna) {
                Some((_, sum)) => *sum += shelf.eterna,
                None => by_cap.push((shelf.max_eterna, shelf.eterna)),
            }
        }
        // Lowest caps first: a block can only carry the table up to its own
        // maximum, so a 30-cap shelf cannot push past 30 before a 45-cap one
        // has contributed (`Builder.build`).
        by_cap.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (cap, sum) in by_cap {
            eterna = if cap > 0.0 {
                (eterna + sum).min(cap)
            } else {
                eterna + sum
            };
        }
        Self::clamped(eterna, quanta, arcana, clues, treasure, stable)
    }

    /// `Mth.clamp` of each float and `Math.max(clues, 0)`, as the record's
    /// constructor does.
    fn clamped(
        eterna: f32,
        quanta: f32,
        arcana: f32,
        clues: i32,
        treasure: bool,
        stable: bool,
    ) -> Self {
        Self {
            eterna: eterna.clamp(0.0, MAX_STAT),
            quanta: quanta.clamp(0.0, MAX_STAT),
            arcana: arcana.clamp(0.0, MAX_STAT),
            clues: clues.max(0),
            treasure,
            stable,
        }
    }

    /// `Math.round(eterna)` — the level slot 2 offers.
    #[must_use]
    pub fn eterna_level(&self) -> i32 {
        // `Math.round(float)` is `floor(x + 0.5)`.
        (self.eterna + 0.5).floor() as i32
    }

    /// The seven `data` slots the menu syncs; `costs` are the three offers.
    #[must_use]
    pub fn data(&self, costs: [i32; 3]) -> [i32; DATA_SLOTS] {
        [
            self.eterna_level(),
            round_i32(self.quanta),
            round_i32(self.arcana),
            self.clues,
            costs[0],
            costs[1],
            costs[2],
        ]
    }
}

/// The random draws the engine needs, so the rules stay pure and the game's
/// own `LegacyRandom` supplies them (`RandomSource`).
pub trait Random {
    /// `RandomSource.nextFloat`: a float in `[0, 1)`.
    fn next_float(&mut self) -> f32;
    /// `RandomSource.nextGaussian`: a standard normal draw.
    fn next_gaussian(&mut self) -> f32;
    /// `RandomSource.nextInt(bound)`: an int in `[0, bound)`.
    fn next_int(&mut self, bound: i32) -> i32;
}

/// `ApothEnchantmentHelper.getEnchantmentCost` for the three offers, plus the
/// menu's `if (costs[slot] < slot + 1) costs[slot]++`.
///
/// Slot 2 receives `round(eterna)`; slot 1 receives 60–80 % of it and slot 0
/// 20–40 %, each at least its own slot number.
#[must_use]
pub fn costs<R: Random>(random: &mut R, eterna: f32) -> [i32; 3] {
    let level = round_i32(eterna);
    let mut out = [0_i32; 3];
    for (slot, cost) in out.iter_mut().enumerate() {
        *cost = if slot == 2 {
            level
        } else {
            // Slot 1 rolls 60–80 % of the level, slot 0 20–40 %.
            let low = 0.6 - 0.4 * (1 - slot) as f32;
            let high = 0.8 - 0.4 * (1 - slot) as f32;
            let factor = low + (high - low) * random.next_float();
            round_i32(level as f32 * factor)
        };
        // The menu raises a short offer to its slot number.
        *cost = (*cost).max(slot as i32 + 1);
    }
    out
}

/// `ApothEnchantmentHelper.getQuantaFactor`: one plus Quanta times a draw in
/// `[-1, 1]`, or `[0, 1]` when a shelf stabilises the table.
#[must_use]
pub fn quanta_factor<R: Random>(random: &mut R, quanta: f32, stable: bool) -> f32 {
    if stable {
        return 1.0 + quanta * random.next_float() / 100.0;
    }
    // Dividing the normal draw by three gives a workable uniform-ish spread
    // over [-1, 1], as upstream does.
    let factor = (random.next_gaussian() / 3.0).clamp(-1.0, 1.0);
    1.0 + quanta * factor / 100.0
}

/// `Mth.clamp(Math.round(level * factor), 1, 200)`.
#[must_use]
pub fn power(level: i32, factor: f32) -> i32 {
    round_i32(level as f32 * factor).clamp(1, MAX_POWER)
}

/// How many enchantments Arcana guarantees: one at 0, a second at 25 and a
/// third at 75 (`selectEnchantment`'s threshold loop).
#[must_use]
pub fn arcana_picks(arcana: f32) -> usize {
    [0.0, 25.0, 75.0]
        .iter()
        .filter(|threshold| arcana >= **threshold)
        .count()
}

/// The extra picks of `selectEnchantment`'s loop: draws `nextInt(max(50,
/// level*1.15))` while it is at most the halving level, up to `available`.
#[must_use]
pub fn extra_picks<R: Random>(random: &mut R, level: i32, available: usize) -> usize {
    // `Math.max(50, (int) (level * 1.15F))`; the draw needs a positive bound.
    let bound = ((level as f32 * 1.15) as i32).max(50);
    let mut picks = 0;
    let mut level = level;
    while picks < available && random.next_int(bound) <= level {
        picks += 1;
        level /= 2;
    }
    picks
}

/// The chance that each chosen enchantment's level is raised by one
/// (`selectEnchantment`'s item-enchantability pass).
#[must_use]
pub fn level_up_chance(enchantability: u32) -> f32 {
    let mut chance = (enchantability as f32 / 100.0).min(0.80);
    if enchantability > 80 {
        // Diminishing returns above 80, capped at another 20 points.
        let extra = 3.5 * ((enchantability - 80) as f32).ln() / 100.0;
        chance += extra.clamp(0.0, 0.20);
    }
    chance.min(1.0)
}

/// `Arcana`'s weight table: the four legacy rarities' weights at the Arcana
/// tier the table has reached.
#[must_use]
pub fn arcana_weight(arcana: f32, weight: u32) -> u32 {
    // (threshold, common, uncommon, rare, very rare) — `Arcana`'s rows.
    const TIERS: [(f32, [u32; 4]); 11] = [
        (0.0, [10, 5, 2, 1]),
        (10.0, [8, 5, 3, 1]),
        (20.0, [7, 5, 4, 2]),
        (30.0, [5, 5, 4, 2]),
        (40.0, [5, 5, 4, 3]),
        (50.0, [5, 5, 5, 5]),
        (60.0, [3, 4, 5, 5]),
        (70.0, [2, 4, 5, 5]),
        (80.0, [2, 4, 5, 7]),
        (90.0, [1, 3, 5, 8]),
        (99.0, [1, 2, 5, 10]),
    ];
    // `LegacyRarity.byWeight`.
    let rarity = match weight {
        w if w > 10 => 0,
        w if w > 5 => 1,
        w if w > 2 => 2,
        _ => 3,
    };
    TIERS
        .iter()
        .rev()
        .find(|(threshold, _)| arcana >= *threshold)
        .map_or(TIERS[0].1[rarity], |(_, weights)| weights[rarity])
}

/// The total experience points vanilla needs to reach `level`
/// (`ExperienceHelper.getXpNeededForLevel`, the sum the levels require).
#[must_use]
pub fn xp_for_level(level: i32) -> u32 {
    let level = i64::from(level.max(0));
    let points = if level <= 16 {
        level * level + 6 * level
    } else if level <= 31 {
        (5 * level * level - 81 * level + 720) / 2
    } else {
        (9 * level * level - 325 * level + 4440) / 2
    };
    u32::try_from(points).unwrap_or(u32::MAX)
}

/// `MiscUtil.getExpCostForSlot`: the points one click of `slot` at offer
/// `level` takes — the levels from `level` down to `level - slot`, minus one.
#[must_use]
pub fn xp_cost(level: i32, slot: usize) -> u32 {
    (0..=slot)
        .map(|below| xp_for_level(level - below as i32))
        .fold(0_u32, u32::saturating_add)
        .saturating_sub(1)
}

/// The experience the next level needs (`ExperienceHelper.getXpNeededForNextLevel`).
#[must_use]
pub fn points_to_next_level(level: u32) -> u32 {
    if level <= 15 {
        level * 2 + 7
    } else if level <= 30 {
        level * 5 - 38
    } else {
        level * 9 - 158
    }
}

/// A player's total experience points from their level and bar progress
/// (`ExperienceHelper.getExperiencePoints` as the client shows it).
#[must_use]
pub fn total_points(level: i32, progress: f32) -> u64 {
    if level < 0 {
        return 0;
    }
    let level = u32::try_from(level).unwrap_or(0);
    let next = u64::from(points_to_next_level(level));
    let extra = (f64::from(progress.clamp(0.0, 1.0)) * next as f64).round() as u64;
    u64::from(xp_for_level(i32::try_from(level).unwrap_or(i32::MAX))) + extra
}

/// Why a click on an offer does nothing (`clickMenuButton`'s guards).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The offer's level is zero or negative.
    NoOffer,
    /// Fewer lapis than `slot + 1`.
    NotEnoughLapis,
    /// A lower level than the offer needs.
    NotEnoughLevels,
}

/// Whether a click on `slot` at offer `level` goes ahead, with `lapis` in the
/// fuel slot, the player at `player_level` and `creative` bypassing both
/// costs (`clickMenuButton`).
///
/// # Errors
/// The first guard that refuses the click, in upstream's order.
pub fn click_allowed(
    level: i32,
    slot: usize,
    lapis: u32,
    player_level: i32,
    creative: bool,
) -> Result<(), Refusal> {
    let needs = slot as i32 + 1;
    if level <= 0 {
        return Err(Refusal::NoOffer);
    }
    if creative {
        return Ok(());
    }
    if u32::try_from(needs).is_ok_and(|needs| lapis < needs) {
        return Err(Refusal::NotEnoughLapis);
    }
    if player_level < needs || player_level < level {
        return Err(Refusal::NotEnoughLevels);
    }
    Ok(())
}

/// `Math.round(f32)`: `floor(x + 0.5)`, as Java's `Math.round`.
fn round_i32(value: f32) -> i32 {
    (value + 0.5).floor() as i32
}

/// What a slot of the table's menu takes (`ApothEnchantmentMenu`'s slots):
/// the item slot holds one, the fuel slot takes only enchanting fuel, which
/// 1.21.1's `Tags.Items.ENCHANTING_FUELS` fills with lapis lazuli alone.
///
/// Called from `horizon-client-lib`'s `menu.rs` too, so it names no game type.
pub fn slot_rule(menu: &str, slot: usize, item: &str, may_place: &mut bool, max_stack: &mut u32) {
    if menu != TABLE_MENU {
        return;
    }
    match slot {
        ITEM_SLOT => *max_stack = 1,
        LAPIS_SLOT => {
            *may_place = item == LAPIS;
            // The fuel slot keeps the stack size `menu_slot_rules` came in with
            // (upstream's `SlotItemHandler` over the block entity's handler).
            *max_stack = (*max_stack).max(1);
        }
        _ => *may_place = false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A scripted source: floats and gaussians in order, integers in order.
    #[derive(Default)]
    struct Script {
        floats: Vec<f32>,
        gaussians: Vec<f32>,
        ints: Vec<i32>,
    }

    impl Script {
        fn with_floats(floats: &[f32]) -> Self {
            Self {
                floats: floats.to_vec(),
                ..Self::default()
            }
        }

        fn with_gaussians(gaussians: &[f32]) -> Self {
            Self {
                gaussians: gaussians.to_vec(),
                ..Self::default()
            }
        }
    }

    impl Random for Script {
        fn next_float(&mut self) -> f32 {
            assert!(!self.floats.is_empty(), "the script ran out of floats");
            self.floats.remove(0)
        }

        fn next_gaussian(&mut self) -> f32 {
            assert!(
                !self.gaussians.is_empty(),
                "the script ran out of gaussians"
            );
            self.gaussians.remove(0)
        }

        fn next_int(&mut self, bound: i32) -> i32 {
            assert!(bound > 0, "nextInt needs a positive bound: {bound}");
            assert!(!self.ints.is_empty(), "the script ran out of ints");
            let value = self.ints.remove(0);
            assert!((0..bound).contains(&value), "{value} is outside {bound}");
            value
        }
    }

    fn shelves(count: usize) -> Vec<ShelfStats> {
        vec![ShelfStats::vanilla_bookshelf(); count]
    }

    #[test]
    fn no_shelves_leave_the_base_quanta_and_one_clue() {
        let stats = TableStats::from_shelves(&[]);
        assert_eq!(
            stats,
            TableStats {
                eterna: 0.0,
                quanta: 15.0,
                arcana: 0.0,
                clues: 1,
                treasure: false,
                stable: false,
            }
        );
    }

    #[test]
    fn fifteen_bookshelves_reach_thirty_eterna() {
        let stats = TableStats::from_shelves(&shelves(15));
        assert_eq!(stats.eterna, 30.0);
        assert_eq!(stats.eterna_level(), 30);
        assert_eq!(stats.quanta, 15.0);
        assert_eq!(stats.arcana, 0.0);
    }

    #[test]
    fn the_ladder_counts_the_lowest_cap_first() {
        // Four bookshelves (cap 30, 2 each) then ten hellshelves (cap 45, 3
        // each): 8 under the 30 cap, then min(45, 8 + 30) = 38 — not 45.
        let mut all = shelves(4);
        for _ in 0..10 {
            all.push(ShelfStats::new(45.0, 3.0, 3.0, 0.0));
        }
        let stats = TableStats::from_shelves(&all);
        assert_eq!(stats.eterna, 38.0);
        assert_eq!(stats.quanta, 15.0 + 30.0);
        assert_eq!(stats.arcana, 0.0);
    }

    #[test]
    fn a_negative_quanta_block_lowers_quanta() {
        // amethyst_cluster.json: maxEterna 40, eterna 1, quanta -1.
        let shelf = ShelfStats::new(40.0, 1.0, -1.0, 0.0);
        let stats = TableStats::from_shelves(&[shelf, shelf]);
        assert_eq!(stats.eterna, 2.0);
        assert_eq!(stats.quanta, 13.0);
    }

    #[test]
    fn every_stat_is_clamped_to_its_range() {
        // Wither skulls: quanta 10 each, cap 0 (contributes no Eterna).
        let skull = ShelfStats::new(0.0, 0.0, 10.0, 0.0);
        let stats = TableStats::from_shelves(&vec![skull; 12]);
        assert_eq!(stats.quanta, 100.0, "Quanta stops at 100");
        assert_eq!(stats.eterna, 0.0);
        assert!(stats.clues >= 0);
    }

    #[test]
    fn slots_zero_and_one_roll_within_their_bounds() {
        // Eterna 30, draw 0.0: slot2 = 30, slot1 = 30*0.6 = 18,
        // slot0 = 30*0.2 = 6.
        let mut random = Script::with_floats(&[0.0, 0.0, 0.0]);
        assert_eq!(costs(&mut random, 30.0), [6, 18, 30]);
        // Draw 0.999: slot1 = round(30*0.8-ε) = 24, slot0 = round(30*0.4-ε) = 12.
        let mut random = Script::with_floats(&[0.999, 0.999, 0.999]);
        assert_eq!(costs(&mut random, 30.0), [12, 24, 30]);
    }

    #[test]
    fn an_empty_table_still_offers_three_levels() {
        // Eterna 1.5 rounds to 2: slot0 rounds to 0 but is raised to 1, slot1
        // to 2, slot2 to 3 — vanilla's no-shelf offers.
        let mut random = Script::with_floats(&[0.0, 0.0, 0.0]);
        assert_eq!(costs(&mut random, FLOOR_ETERNA), [1, 2, 3]);
    }

    #[test]
    fn quanta_stretches_power_both_ways() {
        // Unstable: gaussian / 3 clamped, so ±100 % at most.
        let mut random = Script::with_gaussians(&[-3.0]);
        assert_eq!(quanta_factor(&mut random, 15.0, false), 0.85);
        let mut random = Script::with_gaussians(&[3.0]);
        assert_eq!(quanta_factor(&mut random, 15.0, false), 1.15);
        // A gaussian past the clamp is held at ±1.
        let mut random = Script::with_gaussians(&[99.0]);
        assert_eq!(quanta_factor(&mut random, 100.0, false), 2.0);
        // Stable: only upwards.
        let mut random = Script::with_floats(&[0.5]);
        assert_eq!(quanta_factor(&mut random, 20.0, true), 1.1);
    }

    #[test]
    fn power_is_held_between_one_and_two_hundred() {
        assert_eq!(power(30, 1.0), 30);
        assert_eq!(power(30, 0.0), 1);
        assert_eq!(power(100, 2.0), 200);
        assert_eq!(power(0, 1.0), 1);
    }

    #[test]
    fn arcana_guarantees_one_two_or_three_picks() {
        assert_eq!(arcana_picks(0.0), 1);
        assert_eq!(arcana_picks(24.9), 1);
        assert_eq!(arcana_picks(25.0), 2);
        assert_eq!(arcana_picks(74.9), 2);
        assert_eq!(arcana_picks(75.0), 3);
        assert_eq!(arcana_picks(100.0), 3);
    }

    #[test]
    fn extra_picks_stop_at_the_available_enchantments() {
        // Three draws of 0 are all <= 30, so the loop would run on; the list
        // of two available enchantments ends it after two.
        let mut random = Script {
            ints: vec![0, 0, 0],
            ..Script::default()
        };
        assert_eq!(extra_picks(&mut random, 30, 2), 2);
        // A draw above the level ends it at once.
        let mut random = Script {
            ints: vec![40],
            ..Script::default()
        };
        assert_eq!(extra_picks(&mut random, 30, 5), 0);
        // The level halves each time: 30 → 15 → 7 → 3, so draws of 10 and 7
        // keep going until the draw of 7 is above 3.
        let mut random = Script {
            ints: vec![10, 7, 7, 7],
            ..Script::default()
        };
        assert_eq!(extra_picks(&mut random, 30, 5), 3);
    }

    #[test]
    fn level_up_chance_rises_then_stops_at_one() {
        assert_eq!(level_up_chance(0), 0.0);
        assert_eq!(level_up_chance(25), 0.25);
        assert_eq!(level_up_chance(80), 0.80);
        assert!((level_up_chance(100) - 0.904_8).abs() < 0.001);
        assert_eq!(level_up_chance(100_000), 1.0);
    }

    #[test]
    fn experience_for_a_level_matches_vanilla() {
        assert_eq!(xp_for_level(0), 0);
        assert_eq!(xp_for_level(1), 7);
        assert_eq!(xp_for_level(16), 352);
        assert_eq!(xp_for_level(17), 394);
        assert_eq!(xp_for_level(30), 1395);
        assert_eq!(xp_for_level(32), 1628);
    }

    #[test]
    fn a_click_charges_the_levels_of_every_slot_up_to_it() {
        // level 30: 1395 - 1, +1288, +1186.
        assert_eq!(xp_cost(30, 0), 1394);
        assert_eq!(xp_cost(30, 1), 2682);
        assert_eq!(xp_cost(30, 2), 3868);
        assert_eq!(xp_cost(0, 0), 0);
    }

    #[test]
    fn a_click_needs_lapis_levels_and_an_offer() {
        assert_eq!(click_allowed(30, 2, 3, 30, false), Ok(()));
        assert_eq!(
            click_allowed(30, 2, 2, 30, false),
            Err(Refusal::NotEnoughLapis)
        );
        assert_eq!(
            click_allowed(30, 2, 3, 29, false),
            Err(Refusal::NotEnoughLevels)
        );
        assert_eq!(
            click_allowed(1, 0, 0, 5, false),
            Err(Refusal::NotEnoughLapis)
        );
        assert_eq!(click_allowed(0, 0, 9, 99, false), Err(Refusal::NoOffer));
        // Creative pays neither.
        assert_eq!(click_allowed(30, 2, 0, 0, true), Ok(()));
    }

    #[test]
    fn rarity_and_arcana_follow_the_legacy_tables() {
        // LegacyRarity.byWeight: >10 common, >5 uncommon, >2 rare, else very
        // rare. Weight 10 itself is uncommon, as vanilla's table has it.
        assert_eq!(arcana_weight(0.0, 11), 10);
        assert_eq!(arcana_weight(0.0, 10), 5);
        assert_eq!(arcana_weight(0.0, 6), 5);
        assert_eq!(arcana_weight(0.0, 5), 2);
        assert_eq!(arcana_weight(0.0, 3), 2);
        assert_eq!(arcana_weight(0.0, 2), 1);
        assert_eq!(arcana_weight(0.0, 1), 1);
        // Arcana 50 ("MEDIUM") flattens every rarity to 5.
        for weight in [11, 10, 5, 2, 1] {
            assert_eq!(arcana_weight(50.0, weight), 5);
        }
        // Arcana 99 ("MAX"): 1 common, 2 uncommon, 5 rare, 10 very rare.
        assert_eq!(arcana_weight(99.0, 11), 1);
        assert_eq!(arcana_weight(99.0, 10), 2);
        assert_eq!(arcana_weight(99.0, 5), 5);
        assert_eq!(arcana_weight(99.0, 1), 10);
    }

    #[test]
    fn the_data_slots_carry_the_stats_and_the_offers() {
        let stats = TableStats::from_shelves(&shelves(15));
        assert_eq!(stats.data([1, 2, 3]), [30, 15, 0, 1, 1, 2, 3]);
    }

    #[test]
    fn experience_barriers_match_vanilla() {
        assert_eq!(points_to_next_level(0), 7);
        assert_eq!(points_to_next_level(15), 37);
        assert_eq!(points_to_next_level(16), 42);
        assert_eq!(points_to_next_level(30), 112);
        assert_eq!(points_to_next_level(31), 121);
    }

    #[test]
    fn a_players_total_points_come_from_level_and_progress() {
        assert_eq!(total_points(0, 0.0), 0);
        assert_eq!(total_points(9, 0.0), 135);
        assert_eq!(total_points(30, 0.0), 1395);
        assert_eq!(total_points(30, 0.5), 1451);
        assert_eq!(total_points(-1, 0.9), 0);
    }

    #[test]
    fn the_hellshelf_carries_the_jars_numbers() {
        // data/apothic_enchanting/enchanting_stats/hellshelf.json in 1.6.4.
        assert_eq!(HELLSHELF_STATS.max_eterna, 45.0);
        assert_eq!(HELLSHELF_STATS.eterna, 3.0);
        assert_eq!(HELLSHELF_STATS.quanta, 3.0);
        assert_eq!(HELLSHELF_STATS.arcana, 0.0);
    }

    #[test]
    fn the_seashelf_carries_the_jars_numbers() {
        // data/apothic_enchanting/enchanting_stats/seashelf.json in 1.6.4.
        assert_eq!(SEASHELF_STATS.max_eterna, 45.0);
        assert_eq!(SEASHELF_STATS.eterna, 3.0);
        assert_eq!(SEASHELF_STATS.quanta, 0.0);
        assert_eq!(SEASHELF_STATS.arcana, 3.0);
        assert_eq!(enchant_power(SEASHELF_STATS), 1.5);
        let stats = TableStats::from_shelves(&[SEASHELF_STATS; 2]);
        assert_eq!(stats.eterna, 6.0);
        assert_eq!(stats.quanta, 15.0);
        assert_eq!(stats.arcana, 6.0);
    }

    #[test]
    fn the_deepshelf_carries_the_jars_numbers() {
        // data/apothic_enchanting/enchanting_stats/deepshelf.json in 1.6.4.
        assert_eq!(DEEPSHELF_STATS.max_eterna, 70.0);
        assert_eq!(DEEPSHELF_STATS.eterna, 5.0);
        assert_eq!(DEEPSHELF_STATS.quanta, 5.0);
        assert_eq!(DEEPSHELF_STATS.arcana, 5.0);
        assert_eq!(enchant_power(DEEPSHELF_STATS), 2.5);
        let stats = TableStats::from_shelves(&[DEEPSHELF_STATS; 2]);
        assert_eq!(stats.eterna, 10.0);
        assert_eq!(stats.quanta, 25.0);
        assert_eq!(stats.arcana, 10.0);
        assert_eq!(stats.clues, 1);
    }

    #[test]
    fn a_shelf_answers_the_power_hook_in_bookshelf_units() {
        // One unit of enchant power is two Eterna
        // (`EnchantingStatRegistry.getEterna`'s fallback), so a shelf answers
        // its Eterna over two.
        assert_eq!(enchant_power(HELLSHELF_STATS), 1.5);
        assert_eq!(enchant_power(ShelfStats::vanilla_bookshelf()), 1.0);
        // Three Hellshelves: 9 Eterna under the 45 cap, and 9 Quanta on the
        // base 15.
        let stats = TableStats::from_shelves(&[HELLSHELF_STATS; 3]);
        assert_eq!(stats.eterna, 9.0);
        assert_eq!(stats.quanta, 24.0);
        assert_eq!(stats.arcana, 0.0);
    }

    #[test]
    fn the_item_slot_holds_one_and_the_fuel_slot_only_lapis() {
        let mut may_place = true;
        let mut max_stack = 64;
        slot_rule(
            TABLE_MENU,
            ITEM_SLOT,
            "minecraft:diamond_sword",
            &mut may_place,
            &mut max_stack,
        );
        assert!(may_place);
        assert_eq!(max_stack, 1);
        // The fuel slot refuses anything but lapis and keeps it stackable.
        let mut may_place = true;
        let mut max_stack = 64;
        slot_rule(
            TABLE_MENU,
            LAPIS_SLOT,
            "minecraft:diamond",
            &mut may_place,
            &mut max_stack,
        );
        assert!(!may_place);
        let mut may_place = false;
        let mut max_stack = 99;
        slot_rule(
            TABLE_MENU,
            LAPIS_SLOT,
            LAPIS,
            &mut may_place,
            &mut max_stack,
        );
        assert!(may_place);
        assert_eq!(max_stack, 99, "the fuel slot keeps the engine's limit");
        // Another mod's menu is left alone.
        let mut may_place = false;
        let mut max_stack = 1;
        slot_rule(
            "other:menu",
            ITEM_SLOT,
            "minecraft:book",
            &mut may_place,
            &mut max_stack,
        );
        assert!(!may_place);
        assert_eq!(max_stack, 1);
    }
}
