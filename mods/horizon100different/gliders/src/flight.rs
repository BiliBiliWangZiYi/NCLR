// SPDX-License-Identifier: GPL-3.0-or-later
// A port to Horizon of Gliders by Jeryn99 and contributors (https://github.com/Jeryn99/Gliders).

//! The rules of gliding, with nothing of the game in them: the tiers, the upgrades a glider
//! carries, when it may open and must close, how it moves its pilot, where warm air lifts it, how
//! it wears out and when lightning comes for it. Each rule is the original's (its `GliderUtil`,
//! `GliderItem` and events); everything here is unit tested.

/// The fastest an open glider lets its pilot sink, in blocks a tick, before the tick's gravity.
pub const SINK: f64 = -0.05;
/// How fast warm air carries a pilot up, in blocks a tick. It also stops them going sideways.
pub const LIFT: f64 = 0.5;
/// Ticks of the pilot's life between two points of wear.
pub const WEAR_EVERY: i32 = 100;
/// The same in the Nether.
pub const NETHER_WEAR_EVERY: i32 = 40;
/// Ticks of gliding in the rain before lightning may strike.
pub const STORM_GRACE: u32 = 200;
/// After the grace, one tick in this many brings the bolt. Rain and Nether particles come one
/// tick in this many too.
pub const ONE_IN: u32 = 24;
/// A fall this long, in blocks, lets the glider open anywhere.
pub const OPEN_AFTER_FALL: f64 = 2.0;
/// Half the width of the pilot's feet, as ground is looked for under them. A little less than
/// their hitbox's 0.3: a wall or a tree they brush with their side is not ground.
pub const FEET_HALF: f64 = 0.28;
/// Half the width of a player, for where the particles over a glider start.
pub const HALF_WIDTH: f64 = 0.3;

/// The box to ask the world about when looking for ground under feet at `at`.
pub fn feet_area(at: [f64; 3]) -> [f64; 6] {
    let [x, y, z] = at;
    [x - FEET_HALF, y - 0.08, z - FEET_HALF, x + FEET_HALF, y + 0.01, z + FEET_HALF]
}

/// Whether feet at `at` stand on one of the collision boxes `boxes`: its top is at their height
/// and it is under them.
pub fn stands_on(boxes: &[[f64; 6]], at: [f64; 3]) -> bool {
    let area = feet_area(at);
    boxes.iter().any(|b| {
        let under = b[0] < area[3] && b[3] > area[0] && b[2] < area[5] && b[5] > area[2];
        under && b[4] >= area[1] && b[4] <= at[1] + 0.02
    })
}

pub const COPPER_UPGRADE_ID: &str = "gliders:copper_upgrade";
pub const NETHER_UPGRADE_ID: &str = "gliders:nether_upgrade";

/// One of the five paragliders.
#[derive(Debug)]
pub struct Tier {
    /// The paraglider's item id.
    pub glider: &'static str,
    /// The paper it is made of, which also repairs it at an anvil.
    pub paper: &'static str,
    /// The texture its model is drawn with.
    pub texture: &'static str,
    /// Its durability, as its item file declares it.
    pub durability: u32,
}

pub const TIERS: [Tier; 5] = [
    Tier {
        glider: "gliders:paraglider_wood",
        paper: "gliders:reinforced_paper",
        texture: "gliders:entity/glider/paraglider_wood",
        durability: 50,
    },
    Tier {
        glider: "gliders:paraglider_iron",
        paper: "gliders:reinforced_paper_iron",
        texture: "gliders:entity/glider/paraglider_iron",
        durability: 100,
    },
    Tier {
        glider: "gliders:paraglider_gold",
        paper: "gliders:reinforced_paper_gold",
        texture: "gliders:entity/glider/paraglider_gold",
        durability: 200,
    },
    Tier {
        glider: "gliders:paraglider_diamond",
        paper: "gliders:reinforced_paper_diamond",
        texture: "gliders:entity/glider/paraglider_diamond",
        durability: 300,
    },
    Tier {
        glider: "gliders:paraglider_netherite",
        paper: "gliders:reinforced_paper_netherite",
        texture: "gliders:entity/glider/paraglider_netherite",
        durability: 500,
    },
];

/// The place in [`TIERS`] of the paraglider with item id `id`.
pub fn tier_of(id: &str) -> Option<usize> {
    TIERS.iter().position(|tier| tier.glider == id)
}

/// Whether a paraglider called `name` is the X-Wing: the original turns any glider whose name
/// has `xwing` in it into one.
pub fn is_space_name(name: &str) -> bool {
    name.contains("xwing")
}

/// What has been done to one paraglider. It is kept on the stack as one word of its
/// `minecraft:custom_model_data`, which is also what its item model picks its icon by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GliderFlags {
    pub broken: bool,
    pub copper: bool,
    pub nether: bool,
}

impl GliderFlags {
    pub fn read(word: &str) -> Self {
        let mut flags = Self::default();
        for part in word.split('_') {
            match part {
                "broken" => flags.broken = true,
                "copper" => flags.copper = true,
                "nether" => flags.nether = true,
                _ => {}
            }
        }
        flags
    }

    pub fn word(self) -> String {
        let mut parts = Vec::new();
        if self.broken {
            parts.push("broken");
        }
        if self.copper {
            parts.push("copper");
        }
        if self.nether {
            parts.push("nether");
        }
        parts.join("_")
    }

    pub fn bits(self) -> i32 {
        i32::from(self.broken) | i32::from(self.copper) << 1 | i32::from(self.nether) << 2
    }

    pub fn from_bits(bits: i32) -> Self {
        Self {
            broken: bits & 1 != 0,
            copper: bits & 2 != 0,
            nether: bits & 4 != 0,
        }
    }
}

/// What a game tick of gliding does to the glider.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WearOutcome {
    /// Nothing this tick.
    Unharmed,
    /// It loses this much durability and lives on.
    Scuffed(u32),
    /// It is used up, but the Nether leaves the pieces: it stays, broken, until repaired.
    Charred,
    /// It is used up and gone.
    Shredded,
}

/// The wear on a glider at `damage` of `max` on its pilot's tick `tick` (`Entity.tickCount`).
pub fn wear(tick: i32, in_nether: bool, flags: GliderFlags, damage: u32, max: u32) -> WearOutcome {
    let every = if in_nether { NETHER_WEAR_EVERY } else { WEAR_EVERY };
    if tick.rem_euclid(every) != 0 {
        return WearOutcome::Unharmed;
    }
    let loss = if in_nether && !flags.nether {
        max / 2
    } else {
        1
    };
    if damage.saturating_add(loss) < max {
        WearOutcome::Scuffed(loss)
    } else if in_nether {
        WearOutcome::Charred
    } else {
        WearOutcome::Shredded
    }
}

/// Where the pilot is and what they are doing, as far as the glider cares.
#[derive(Clone, Copy, Debug, Default)]
pub struct Surroundings {
    /// On the ground (`Entity.onGround`).
    pub grounded: bool,
    /// In water, under it or swimming.
    pub in_water: bool,
    /// Flying on an elytra.
    pub fall_flying: bool,
    /// Flying as in creative, or spectating.
    pub flying: bool,
    pub riding: bool,
    /// On a ladder, vine or the like.
    pub climbing: bool,
    /// The two blocks under the feet are air.
    pub air_below: bool,
    /// The block under the feet is one warm air rises from.
    pub updraft_below: bool,
    /// Warm air rises nearby (see [`near_updraft`]).
    pub near_updraft: bool,
    /// How far they have fallen, in blocks.
    pub fallen: f64,
}

/// Whether pressing jump now opens the glider. A campfire, fire or magma under or near the
/// pilot opens it even from the ground, and then lifts them.
pub fn may_open(at: &Surroundings) -> bool {
    !at.flying
        && !at.riding
        && !at.climbing
        && !at.in_water
        && !at.fall_flying
        && (at.updraft_below
            || (!at.grounded && at.air_below)
            || at.near_updraft
            || at.fallen > OPEN_AFTER_FALL)
}

/// Whether an open glider folds up by itself now.
pub fn must_close(at: &Surroundings) -> bool {
    at.grounded || at.in_water || at.fall_flying
}

/// Whether an open glider does nothing for now: it stays open while its pilot flies.
pub fn suspended(at: &Surroundings) -> bool {
    at.flying
}

/// The velocity an open glider gives a pilot moving at `velocity`, or none when it leaves it be.
/// Warm air takes the pilot straight up.
pub fn steer(velocity: [f64; 3], lifted: bool) -> Option<[f64; 3]> {
    let [x, y, z] = velocity;
    if !(x.is_finite() && y.is_finite() && z.is_finite()) {
        return None;
    }
    if lifted {
        return Some([0.0, LIFT, 0.0]);
    }
    (y < SINK).then_some([x, SINK, z])
}

/// The blocks warm air rises from, as the original's `updraft` block tag lists them.
pub const UPDRAFT_BLOCKS: [&str; 5] = [
    "minecraft:fire",
    "minecraft:soul_fire",
    "minecraft:magma_block",
    "minecraft:campfire",
    "minecraft:soul_campfire",
];

/// One block, as the warm air rules look at it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Cell {
    /// One of [`UPDRAFT_BLOCKS`].
    pub updraft: bool,
    /// Its `lit` property, if it has one.
    pub lit: Option<bool>,
    pub air: bool,
    /// It has a collision box.
    pub solid: bool,
}

/// The cells under a pilot whose feet are at `at` that lift them, `[x0, y0, z0, x1, y1, z1]`
/// inclusive: the original's `getBoundingBox().contract(2, 20, 2)`. Contracting a 0.6 wide box by
/// 2 turns it inside out, so it lies a little to the north-west of the pilot and reaches about 18
/// blocks down.
pub fn updraft_column(at: [f64; 3]) -> [i32; 6] {
    let [x, y, z] = at;
    let low = |c: f64| (c - 2.0 + HALF_WIDTH).floor() as i32;
    let high = |c: f64| (c - HALF_WIDTH).floor() as i32;
    [low(x), (y + 1.8 - 20.0).floor() as i32, low(z), high(x), y.floor() as i32, high(z)]
}

/// Whether a block of the column lifts: an updraft block, lit if it can be lit.
pub fn column_lifts(cell: &Cell) -> bool {
    cell.updraft && cell.lit.unwrap_or(true)
}

/// The offsets around the feet's block the original looks at for warm air nearby, in its order
/// (`BlockPos.withinManhattan(pos, 2, 3, 2)`): nearest first.
pub fn near_offsets() -> Vec<[i32; 3]> {
    const X: i32 = 2;
    const Y: i32 = 3;
    const Z: i32 = 2;
    let mut all = Vec::new();
    for depth in 0..=X + Y + Z {
        let max_x = X.min(depth);
        for x in -max_x..=max_x {
            let max_y = Y.min(depth - x.abs());
            for y in -max_y..=max_y {
                let z = depth - x.abs() - y.abs();
                if z <= Z {
                    all.push([x, y, z]);
                    if z != 0 {
                        all.push([x, y, -z]);
                    }
                }
            }
        }
    }
    all
}

/// The original's `nearUpdraft`: the nearest updraft block with no solid block on it decides. An
/// unlit campfire nearest stops a lit one further off.
pub fn near_updraft(mut look: impl FnMut([i32; 3]) -> (Cell, Cell)) -> bool {
    for offset in near_offsets() {
        let (cell, above) = look(offset);
        if !cell.updraft {
            continue;
        }
        if !above.air && above.solid {
            continue;
        }
        return cell.lit.unwrap_or(true);
    }
    false
}

/// How likely a snowflake rises from an updraft block `offset` from the player's block this tick.
/// The original spawns them as the game animates blocks around the player: 667 times a tick at a
/// random offset within 16 blocks and 667 times within 32 (each axis the difference of two random
/// numbers), and one time in five of those. Only blocks within 8 blocks are asked.
pub fn snowflake_chance(offset: [i32; 3]) -> f64 {
    let along = |radius: i32| {
        offset
            .iter()
            .map(|d| f64::from((radius - d.abs()).max(0)) / f64::from(radius * radius))
            .product::<f64>()
    };
    667.0 * (along(16) + along(32)) / 5.0
}

/// How long the pilot has been in the rain, one tick on.
pub fn storm_clock(ticks: u32, raining: bool) -> u32 {
    if raining { ticks.saturating_add(1) } else { 0 }
}

/// Whether lightning comes for the pilot this tick. One already struck is left be until it lands.
pub fn strikes(storm_ticks: u32, struck: bool, roll: u32) -> bool {
    storm_ticks > STORM_GRACE && !struck && roll % ONE_IN == 0
}

/// A small random number source (xorshift), enough for lightning and particles.
#[derive(Clone, Debug)]
pub struct Dice(u64);

impl Default for Dice {
    fn default() -> Self {
        Self(0x9E37_79B9_7F4A_7C15)
    }
}

impl Dice {
    #[cfg(test)]
    pub fn seeded(seed: u64) -> Self {
        Self(seed ^ 0x9E37_79B9_7F4A_7C15 | 1)
    }

    pub fn roll(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        (x >> 32) as u32
    }

    /// A number from 0 up to 1.
    pub fn unit(&mut self) -> f64 {
        f64::from(self.roll()) / (f64::from(u32::MAX) + 1.0)
    }

    /// One time in `n`.
    pub fn one_in(&mut self, n: u32) -> bool {
        n > 0 && self.roll() % n == 0
    }

    /// `Entity.getRandomX(0.5)` and its z: within half a player's width of `c`.
    pub fn around(&mut self, c: f64) -> f64 {
        c + (2.0 * self.unit() - 1.0) * HALF_WIDTH
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAIN: GliderFlags = GliderFlags { broken: false, copper: false, nether: false };
    const FIREPROOF: GliderFlags = GliderFlags { broken: false, copper: false, nether: true };

    #[test]
    fn every_tier_is_found_by_its_item() {
        for (i, tier) in TIERS.iter().enumerate() {
            assert_eq!(tier_of(tier.glider), Some(i));
            assert_eq!(tier_of(tier.paper), None);
        }
        assert_eq!(tier_of("minecraft:elytra"), None);
    }

    #[test]
    fn the_x_wing_is_found_by_name() {
        assert!(is_space_name("my xwing"));
        assert!(!is_space_name("Diamond Paraglider"));
        assert!(!is_space_name("XWING"));
    }

    #[test]
    fn flags_survive_their_word_and_their_bits() {
        for bits in 0..8 {
            let flags = GliderFlags::from_bits(bits);
            assert_eq!(GliderFlags::read(&flags.word()), flags);
            assert_eq!(flags.bits(), bits);
        }
    }

    #[test]
    fn flag_words_are_the_ones_the_item_models_select() {
        assert_eq!(PLAIN.word(), "");
        assert_eq!(GliderFlags { copper: true, ..PLAIN }.word(), "copper");
        assert_eq!(FIREPROOF.word(), "nether");
        assert_eq!(GliderFlags { copper: true, ..FIREPROOF }.word(), "copper_nether");
        assert_eq!(GliderFlags { broken: true, ..PLAIN }.word(), "broken");
        assert_eq!(GliderFlags::from_bits(7).word(), "broken_copper_nether");
    }

    #[test]
    fn a_stranger_s_word_means_nothing() {
        assert_eq!(GliderFlags::read("golden"), PLAIN);
        assert_eq!(GliderFlags::read(""), PLAIN);
    }

    #[test]
    fn wears_one_point_every_hundredth_tick_of_life() {
        assert_eq!(wear(99, false, PLAIN, 0, 50), WearOutcome::Unharmed);
        assert_eq!(wear(100, false, PLAIN, 0, 50), WearOutcome::Scuffed(1));
        assert_eq!(wear(1300, false, PLAIN, 10, 50), WearOutcome::Scuffed(1));
        assert_eq!(wear(1301, false, PLAIN, 10, 50), WearOutcome::Unharmed);
    }

    #[test]
    fn the_last_point_shreds_it() {
        assert_eq!(wear(100, false, PLAIN, 48, 50), WearOutcome::Scuffed(1));
        assert_eq!(wear(100, false, PLAIN, 49, 50), WearOutcome::Shredded);
    }

    #[test]
    fn the_nether_eats_a_plain_glider_in_two_helpings() {
        assert_eq!(wear(40, true, PLAIN, 0, 100), WearOutcome::Scuffed(50));
        assert_eq!(wear(80, true, PLAIN, 50, 100), WearOutcome::Charred);
        assert_eq!(wear(60, true, PLAIN, 50, 100), WearOutcome::Unharmed);
    }

    #[test]
    fn the_nether_upgrade_makes_it_ordinary_wear() {
        assert_eq!(wear(40, true, FIREPROOF, 0, 100), WearOutcome::Scuffed(1));
        assert_eq!(wear(41, true, FIREPROOF, 0, 100), WearOutcome::Unharmed);
        assert_eq!(wear(40, true, FIREPROOF, 99, 100), WearOutcome::Charred);
    }

    const GROUND: [f64; 6] = [10.0, 63.0, 10.0, 11.0, 64.0, 11.0];

    #[test]
    fn a_block_under_the_feet_is_ground() {
        assert!(stands_on(&[GROUND], [10.5, 64.0, 10.5]));
        assert!(stands_on(&[GROUND], [10.5, 64.05, 10.5]));
    }

    #[test]
    fn a_block_further_down_is_not_ground_yet() {
        assert!(!stands_on(&[GROUND], [10.5, 64.2, 10.5]));
        assert!(!stands_on(&[], [10.5, 64.0, 10.5]));
    }

    #[test]
    fn a_tree_brushed_with_the_side_is_not_ground() {
        assert!(!stands_on(&[GROUND], [11.3, 64.0, 10.5]));
        assert!(!stands_on(&[GROUND], [11.299_999_999_999_9, 64.0, 10.5]));
        assert!(!stands_on(&[GROUND], [10.5, 64.0, 9.700_000_000_000_1]));
    }

    #[test]
    fn a_slab_and_the_edge_of_a_block_are_ground() {
        let slab = [10.0, 64.0, 10.0, 11.0, 64.5, 11.0];
        assert!(stands_on(&[slab], [10.5, 64.5, 10.5]));
        assert!(stands_on(&[GROUND], [11.2, 64.0, 10.5]));
    }

    #[test]
    fn opens_over_a_drop() {
        assert!(may_open(&Surroundings { air_below: true, ..Default::default() }));
    }

    #[test]
    fn a_hop_on_flat_ground_does_not_open_it() {
        assert!(!may_open(&Surroundings::default()));
        assert!(!may_open(&Surroundings { fallen: 1.2, ..Default::default() }));
        // Air below counts only off the ground.
        assert!(!may_open(&Surroundings { grounded: true, air_below: true, ..Default::default() }));
    }

    #[test]
    fn opens_late_in_a_fall() {
        assert!(may_open(&Surroundings { fallen: 2.5, ..Default::default() }));
    }

    #[test]
    fn warm_air_opens_it_from_the_ground() {
        let ground = Surroundings { grounded: true, ..Default::default() };
        assert!(may_open(&Surroundings { near_updraft: true, ..ground }));
        assert!(may_open(&Surroundings { updraft_below: true, ..ground }));
    }

    #[test]
    fn never_opens_flying_riding_climbing_or_in_water() {
        let good = Surroundings { air_below: true, fallen: 9.0, near_updraft: true, ..Default::default() };
        assert!(may_open(&good));
        assert!(!may_open(&Surroundings { flying: true, ..good }));
        assert!(!may_open(&Surroundings { riding: true, ..good }));
        assert!(!may_open(&Surroundings { climbing: true, ..good }));
        assert!(!may_open(&Surroundings { in_water: true, ..good }));
        assert!(!may_open(&Surroundings { fall_flying: true, ..good }));
    }

    #[test]
    fn closes_on_landing_in_water_and_on_an_elytra_only() {
        assert!(!must_close(&Surroundings::default()));
        assert!(must_close(&Surroundings { grounded: true, ..Default::default() }));
        assert!(must_close(&Surroundings { in_water: true, ..Default::default() }));
        assert!(must_close(&Surroundings { fall_flying: true, ..Default::default() }));
        assert!(!must_close(&Surroundings { flying: true, ..Default::default() }));
        assert!(!must_close(&Surroundings { riding: true, ..Default::default() }));
        assert!(suspended(&Surroundings { flying: true, ..Default::default() }));
    }

    #[test]
    fn caps_a_fall_and_keeps_the_way_it_moves() {
        assert_eq!(steer([0.2, -0.8, -0.1], false), Some([0.2, SINK, -0.1]));
        assert_eq!(steer([0.2, -0.127, 0.0], false), Some([0.2, SINK, 0.0]));
    }

    #[test]
    fn leaves_a_slow_fall_and_a_rise_alone() {
        assert_eq!(steer([0.0, -0.02, 0.0], false), None);
        assert_eq!(steer([0.0, 0.3, 0.0], false), None);
        assert_eq!(steer([0.0, SINK, 0.0], false), None);
    }

    #[test]
    fn warm_air_takes_the_pilot_straight_up() {
        assert_eq!(steer([0.1, -0.3, 0.1], true), Some([0.0, LIFT, 0.0]));
        assert_eq!(steer([0.0, LIFT, 0.0], true), Some([0.0, LIFT, 0.0]));
    }

    #[test]
    fn broken_numbers_are_left_alone() {
        assert_eq!(steer([f64::NAN, -1.0, 0.0], false), None);
        assert_eq!(steer([0.0, f64::INFINITY, 0.0], true), None);
    }

    #[test]
    fn the_column_lies_north_west_and_reaches_eighteen_down() {
        // Feet in the middle of a block: the box runs from x-1.7 to x-0.3.
        assert_eq!(updraft_column([10.5, 70.0, 10.5]), [8, 51, 8, 10, 70, 10]);
        // Near a block's west edge it takes in two blocks the other way.
        assert_eq!(updraft_column([10.1, 70.0, 10.9]), [8, 51, 9, 9, 70, 10]);
    }

    #[test]
    fn only_lit_or_unlightable_blocks_lift_from_below() {
        let fire = Cell { updraft: true, ..Default::default() };
        assert!(column_lifts(&fire));
        assert!(column_lifts(&Cell { lit: Some(true), ..fire }));
        assert!(!column_lifts(&Cell { lit: Some(false), ..fire }));
        assert!(!column_lifts(&Cell::default()));
    }

    #[test]
    fn near_offsets_are_the_whole_box_nearest_first() {
        let all = near_offsets();
        assert_eq!(all.len(), 5 * 7 * 5);
        assert_eq!(all[0], [0, 0, 0]);
        let mut seen = std::collections::HashSet::new();
        let mut last = 0;
        for o in &all {
            assert!(seen.insert(*o));
            let depth = o[0].abs() + o[1].abs() + o[2].abs();
            assert!(depth >= last);
            last = depth;
            assert!(o[0].abs() <= 2 && o[1].abs() <= 3 && o[2].abs() <= 2);
        }
    }

    fn world(cells: Vec<([i32; 3], Cell)>) -> impl FnMut([i32; 3]) -> (Cell, Cell) {
        move |at: [i32; 3]| {
            let find = |p: [i32; 3]| {
                cells.iter().find(|(q, _)| *q == p).map(|(_, c)| *c).unwrap_or(Cell { air: true, ..Default::default() })
            };
            (find(at), find([at[0], at[1] + 1, at[2]]))
        }
    }

    #[test]
    fn a_lit_campfire_nearby_lifts() {
        let fire = Cell { updraft: true, lit: Some(true), ..Default::default() };
        assert!(near_updraft(world(vec![([1, -2, 0], fire)])));
        assert!(!near_updraft(world(vec![])));
    }

    #[test]
    fn a_block_on_the_fire_stops_it_and_the_nearest_decides() {
        let lit = Cell { updraft: true, lit: Some(true), ..Default::default() };
        let out = Cell { lit: Some(false), ..lit };
        let stone = Cell { solid: true, ..Default::default() };
        assert!(!near_updraft(world(vec![([0, -2, 0], lit), ([0, -1, 0], stone)])));
        assert!(!near_updraft(world(vec![([0, -1, 0], out), ([2, -3, 0], lit)])));
        assert!(near_updraft(world(vec![([0, -1, 0], lit), ([2, -3, 0], out)])));
    }

    #[test]
    fn snowflakes_are_rare_and_rarer_further_off() {
        let here = snowflake_chance([0, 0, 0]);
        let off = snowflake_chance([4, -4, 4]);
        assert!(here > 0.03 && here < 0.04, "{here}");
        assert!(off < here && off > 0.0);
    }

    #[test]
    fn rain_counts_and_clear_sky_resets() {
        assert_eq!(storm_clock(0, true), 1);
        assert_eq!(storm_clock(57, true), 58);
        assert_eq!(storm_clock(57, false), 0);
        assert_eq!(storm_clock(u32::MAX, true), u32::MAX);
    }

    #[test]
    fn lightning_waits_ten_seconds_and_leaves_a_struck_glider_be() {
        assert!(!strikes(200, false, 0));
        assert!(strikes(201, false, 0));
        assert!(!strikes(201, false, 1));
        assert!(!strikes(9999, true, 0));
    }

    #[test]
    fn dice_roll_and_stay_in_range() {
        let mut dice = Dice::seeded(42);
        let first = dice.roll();
        assert_ne!(first, dice.roll());
        for _ in 0..10_000 {
            let u = dice.unit();
            assert!((0.0..1.0).contains(&u));
            let x = dice.around(5.0);
            assert!((4.7..=5.3).contains(&x));
        }
    }
}
