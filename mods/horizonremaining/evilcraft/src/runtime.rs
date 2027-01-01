// The pure rules of EvilCraft's blood repair loop (slice 1).
//
// Upstream runs a Blood Chest's ten repair slots through
// `RepairItemTickAction`/`BloodChestRepairActionRegistry` and its Blood Extractor
// through `ItemBloodExtractor.fillForAllBloodExtractors`. Those rules are stated
// here as plain functions so they can be tested without the game:
//
// - `BloodChestRepairActionRegistry` (DamageableItemRepairAction, AnvilRepairAction)
// - `BlockBloodChestConfig.mBPerDamage = 5`, `.ticksPerDamage = 2`,
//   `.randomBadEnchantsChance = 10000`, `.itemBlacklist = ["minecraft:stick"]`
// - `BlockEntityBloodChest.LIQUID_PER_SLOT = FluidHelpers.BUCKET_VOLUME * 10`
// - `ItemBloodExtractorConfig.containerSize = 5000`, `.minimumMobMultiplier = 5`,
//   `.maximumMobMultiplier = 40`
//
// See `FINDINGS.md` for the file each number was read from.

/// One bucket, as the pin counts fluids (`FluidHelpers.BUCKET_VOLUME`).
pub const BUCKET: i32 = 1_000;
/// Upstream `BlockEntityBloodChest.LIQUID_PER_SLOT`: ten buckets of blood.
pub const TANK_CAPACITY: i32 = 10 * BUCKET;
/// Upstream `BlockBloodChestConfig.mBPerDamage`.
pub const MB_PER_DAMAGE: i32 = 5;
/// Upstream `BlockBloodChestConfig.ticksPerDamage`.
pub const TICKS_PER_DAMAGE: u32 = 2;
/// Upstream `AnvilRepairAction.repair` returns the multiplier `25F`, which
/// `RepairItemTickAction` scales by `mBPerDamage`: an anvil step costs 125 mB.
pub const ANVIL_MULTIPLIER: i32 = 25;
/// `ceil(mBPerDamage × ANVIL_MULTIPLIER)`, the anvil step's price.
pub const ANVIL_MB: i32 = MB_PER_DAMAGE * ANVIL_MULTIPLIER;
/// Upstream `ItemBloodExtractorConfig.containerSize`.
pub const EXTRACTOR_CAPACITY: i32 = 5_000;
/// The Blood Infuser, this slice's second machine (upstream `BlockBloodInfuser`).
pub const INFUSER: &str = "evilcraft:blood_infuser";
/// The infuser's own recipe type: `data/evilcraft/recipe/blood_infuser/*.json`, read at
/// run time through `Host::recipes_of_type` (`RecipeBloodInfuser`, `RecipeSerializerBloodInfuser`).
pub const INFUSION_TYPE: &str = "evilcraft:blood_infuser";
/// Upstream `BlockEntityBloodInfuser.SLOT_CONTAINER`.
pub const INFUSER_CONTAINER_SLOT: usize = 0;
/// Upstream `BlockEntityBloodInfuser.SLOT_INFUSE`.
pub const INFUSER_INPUT_SLOT: usize = 1;
/// Upstream `BlockEntityBloodInfuser.SLOT_INFUSE_RESULT`.
pub const INFUSER_OUTPUT_SLOT: usize = 2;
/// Upstream `BlockEntityBloodInfuser.LIQUID_PER_SLOT`: ten buckets, as the chest's tank.
pub const INFUSER_TANK: i32 = 10 * BUCKET;
/// Upstream `BlockEntityWorking.INVENTORY_SIZE_UPGRADES`.
pub const UPGRADE_SLOTS: usize = 4;
/// The infuser's slots: its three machine slots, then the four upgrade slots.
pub const INFUSER_SLOTS: usize = 3 + UPGRADE_SLOTS;
/// Upstream `ItemPromise`'s tier upgrades (`Upgrades.UPGRADE_TIER1..3`), the machine's tier.
pub const TIER_PROMISES: &[(&str, u32)] = &[
    ("evilcraft:promise_tier_1", 1),
    ("evilcraft:promise_tier_2", 2),
    ("evilcraft:promise_tier_3", 3),
];

/// One `evilcraft:blood_infuser` recipe, as its own file states it
/// (`RecipeBloodInfuser`): an item, the blood it costs, what it becomes, and how long.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Infusion {
    /// The recipe's file id, `<namespace>:<path>`, for the readout.
    pub id: String,
    /// The item the infusion slot must hold. Empty when the file names a **tag** instead
    /// (`input_item.tag`, the jar's `convenience/evilcraft_blood_waxed_coal.json`); the
    /// slot then accepts any member of `input_tag`.
    pub input: String,
    /// The item tag the infusion slot must hold, when the file names one instead of an
    /// item (`input_item.tag`). `None` for an item-keyed file.
    pub input_tag: Option<String>,
    /// What the output slot receives.
    pub output: String,
    /// How many of it (`output_item.count`, one when the file leaves it out).
    pub output_count: u32,
    /// `input_fluid.amount`, spent once when the infusion completes.
    pub blood: i32,
    /// `duration`, the ticks the infusion takes.
    pub ticks: u32,
    /// `tier`, the machine tier the recipe needs (0/absent for none).
    pub tier: u32,
}

impl Infusion {
    /// Whether this recipe's slot takes `item`, given whether the game says `item` is a
    /// member of the tag this file names (`None` for an item-keyed file).
    ///
    /// The membership answer is the **caller's**: [`crate::runtime`] holds no game handle,
    /// so the infuser's tick asks `Tags::is_in_tag` and passes the answer in. A tag is data
    /// — a hard-coded member list would be wrong the day a pack adds a member — so this
    /// never guesses one.
    #[must_use]
    pub fn accepts(&self, item: &str, in_tag: Option<bool>) -> bool {
        match &self.input_tag {
            Some(_) => in_tag.unwrap_or(false),
            None => self.input == item,
        }
    }
}

/// The recipe for `input` on a machine of `tier`, or nothing. Upstream's
/// `RecipeBloodInfuser.matches` compares the recipe's tier with the machine's, and
/// the machine's own `Metadata.getTier` reads it from a promise in an upgrade slot.
///
/// Two files may infuse the same item (`minecraft:rotten_flesh` makes leather and
/// spider eyes); the one with the highest tier wins, as upstream's `getRecipe` takes
/// the highest-tier match.
#[must_use]
pub fn infusion_for<'a>(recipes: &'a [Infusion], input: &str, tier: u32) -> Option<&'a Infusion> {
    infusion_for_where(recipes, input, tier, &|_, _| None)
}

/// The recipe for `input`, with the game's tag answers supplied by `in_tag`.
///
/// A tag-keyed file (`input_tag`) matches when `in_tag` says the item is a member; an
/// item-keyed file matches by name. The answer is the caller's because this module holds
/// no game handle — the infuser's tick asks `Tags::is_in_tag` once per tag the carried
/// files name, then calls this.
#[must_use]
pub fn infusion_for_where<'a>(
    recipes: &'a [Infusion],
    input: &str,
    tier: u32,
    in_tag: &dyn Fn(&str, &str) -> Option<bool>,
) -> Option<&'a Infusion> {
    recipes
        .iter()
        .filter(|recipe| recipe.tier <= tier)
        .filter(|recipe| match &recipe.input_tag {
            Some(tag) => recipe.accepts(input, in_tag(tag, input)),
            None => recipe.input == input,
        })
        .max_by_key(|recipe| recipe.tier)
}

/// One tick of an infusion: `(progress after the tick, whether it completed)`.
///
/// Upstream's `TickComponent.tick` adds one to the action's tick, runs it, and resets
/// the tick to 0 once it reaches the recipe's duration; `InfuseItemTickAction.canTick`
/// refuses to tick while the tank cannot pay the recipe's blood, which resets the
/// progress. `None` is that refusal.
///
/// `duration` is checked to be at least one: `RecipeSerializerBloodInfuser` refuses a
/// zero duration, so a file that got here has one.
#[must_use]
pub fn infuse_tick(progress: u32, recipe: &Infusion, tank: i32) -> Option<(u32, bool)> {
    if tank < recipe.blood {
        return None;
    }
    let next = progress.saturating_add(1);
    if next >= recipe.ticks.max(1) {
        Some((0, true))
    } else {
        Some((next, false))
    }
}

/// The machine's tier: the highest promise in its upgrade slots, 0 without one
/// (upstream `BlockEntityWorking.Metadata.getTier` + `ItemPromise.isTierUpgrade`).
///
/// Upstream also gates which upgrade slot a tier fits in; this port carries only the
/// three tier promises, so the slot index does not change the answer and is not modelled.
#[must_use]
pub fn machine_tier<'a>(upgrades: impl IntoIterator<Item = &'a str>) -> u32 {
    upgrades
        .into_iter()
        .filter_map(|item| {
            TIER_PROMISES
                .iter()
                .find(|(id, _)| *id == item)
                .map(|(_, tier)| *tier)
        })
        .max()
        .unwrap_or(0)
}
/// Upstream `ItemBloodExtractorConfig.minimumMobMultiplier`.
pub const MIN_MOB_MULTIPLIER: f64 = 5.0;
/// Upstream `ItemBloodExtractorConfig.maximumMobMultiplier`.
pub const MAX_MOB_MULTIPLIER: f64 = 40.0;
/// Upstream `BlockBloodChestConfig.randomBadEnchantsChance` (1 in this many).
/// `DamageableItemRepairAction.repair` draws `nextInt(chance)` and curses on **0** only.
pub const BAD_ENCHANT_CHANCE: u32 = 10_000;

/// The domain of `random.nextInt(randomBadEnchantsChance)`: `[0, chance)`.
/// The caller draws with `next_int_bound(BAD_ENCHANT_CHANCE)`, so this is also the
/// boundary a forced harness roll must respect.
#[must_use]
pub fn curse_roll_domain(roll: u32) -> bool {
    roll < BAD_ENCHANT_CHANCE
}

/// Upstream's roll gate in `DamageableItemRepairAction.repair` (line 41), reduced to
/// its random half: `!isBulk && addRandomBadEnchants && chance >= 0` are established
/// by the caller (this is the ordinary Blood Chest, the flags are config constants),
/// and `random.nextInt(chance) == 0` is the condition here — **roll 0 only**, a
/// one-in-10,000 event, not any roll below the chance.
#[must_use]
pub fn bad_enchant_roll(roll: u32) -> bool {
    curse_roll_domain(roll) && roll == 0
}

/// The enchantment a winning roll adds. Upstream picks a random element of the
/// `EnchantmentTags.CURSE` (`#minecraft:curse`) registry tag, not a hardcoded id; at
/// this pin that is vanilla's two curses, the same [`CURSES`] slice 9 read for the
/// Purifier. `index` is the caller's `nextInt(curses.size())`.
#[must_use]
pub fn rolled_curse(index: u32) -> Option<&'static str> {
    CURSES.get(index as usize).copied()
}

/// The level `ItemStack.enchant` is given:
/// `minLevel + nextInt(maxLevel - minLevel + 1) - 1`. Both vanilla curses declare
/// `minLevel == maxLevel == 1`, so the draw is `nextInt(1) == 0` and the level is
/// always 1 — one roll for the index and one for the level, as upstream does.
#[must_use]
pub fn curse_level(_level_roll: u32) -> u32 {
    1
}

/// `ItemStack.enchant`: add `curse` at `level`, or raise a curse the stack already
/// carries. An existing enchantment is never duplicated (the 26.3 component is a
/// map from id to level), and every other enchantment keeps its level and order.
#[must_use]
pub fn add_curse(levels: &[(String, u32)], curse: &str, level: u32) -> Vec<(String, u32)> {
    let mut out = levels.to_vec();
    if let Some((_, current)) = out.iter_mut().find(|(id, _)| id == curse) {
        *current = (*current).max(level);
    } else {
        out.push((curse.to_owned(), level));
    }
    out
}

/// Upstream `BlockEntityBloodChest.SLOTS_CHEST`: `2 rows × 5 columns`.
pub const CHEST_SLOTS: usize = 10;
/// Upstream `BlockEntityBloodChest.SLOT_CONTAINER`.
pub const CONTAINER_SLOT: usize = CHEST_SLOTS;
/// Upstream `BlockEntityBloodChest.SLOTS`.
pub const SLOT_COUNT: usize = CHEST_SLOTS + 1;

/// The block this port carries.
pub const CHEST: &str = "evilcraft:blood_chest";
/// The item this port carries.
pub const EXTRACTOR: &str = "evilcraft:blood_extractor";
/// The Blood Stain: the splash a mob's fall leaves, and an extractor's source.
pub const STAIN: &str = "evilcraft:blood_stain";
/// `ItemBlookConfig`: a Book infused with Blood (`ItemBlookConfig` registers a plain item).
pub const BLOOK: &str = "evilcraft:blook";
/// `ItemVengeancePickaxe`: the tool the Purifier's curse action refuses to touch.
pub const VENGEANCE_PICKAXE: &str = "evilcraft:vengeance_pickaxe";
/// `ItemBloodWaxedCoalConfig`: a piece of coal doubled in burn value by a blood waxing.
pub const BLOOD_WAXED_COAL: &str = "evilcraft:blood_waxed_coal";
/// `BlockBloodWaxedCoalConfig`: the nine-coal block the waxed coal packs into.
pub const BLOOD_WAXED_COAL_BLOCK: &str = "evilcraft:blood_waxed_coal_block";
/// `ItemBloodPotashConfig`: bone meal doubled in bonemealing efficiency.
pub const BLOOD_POTASH: &str = "evilcraft:blood_potash";
/// `ItemCorruptedTearConfig`: a Ghast Tear corrupted in the Blood Infuser (0.2.18).
pub const CORRUPTED_TEAR: &str = "evilcraft:corrupted_tear";
/// `BlockBloodyCobblestoneConfig`: mossy cobblestone soaked in blood (0.2.18).
pub const BLOODY_COBBLESTONE: &str = "evilcraft:bloody_cobblestone";
/// `ItemPromiseAcceptor` (iron): an infusion ingredient, not a placeable block (0.2.18).
pub const PROMISE_ACCEPTOR_IRON: &str = "evilcraft:promise_acceptor_iron";
/// `BlockDarkOreConfig`: the stone-host dark ore the `ore_dark` worldgen feature places (0.2.19).
pub const DARK_ORE: &str = "evilcraft:dark_ore";
/// `BlockDarkOreConfig` (deepslate host): the `ore_dark` feature's second target (0.2.19).
pub const DARK_ORE_DEEPSLATE: &str = "evilcraft:dark_ore_deepslate";
/// `ItemDarkGemConfig`: what a mined dark ore drops (0.2.19).
pub const DARK_GEM: &str = "evilcraft:dark_gem";
/// `ItemDarkGemCrushedConfig`: the Fortune-only second drop of a dark ore (0.2.19).
pub const DARK_GEM_CRUSHED: &str = "evilcraft:dark_gem_crushed";
/// `ItemDarkPowerGemConfig`: a Dark Gem charged with blood in the Blood Infuser (0.2.20).
pub const DARK_POWER_GEM: &str = "evilcraft:dark_power_gem";
/// `BlockDarkConfig`: the Dark Gem's 9-gem storage block (0.2.22).
pub const DARK_BLOCK: &str = "evilcraft:dark_block";
/// `BlockDarkPowerGemConfig`: the Dark Power Gem's 9-gem storage block (0.2.22).
pub const DARK_POWER_GEM_BLOCK: &str = "evilcraft:dark_power_gem_block";
/// `BlockDarkBrickConfig`: the brick stone bricks and a Dark Block make (0.2.23).
pub const DARK_BRICK: &str = "evilcraft:dark_brick";
/// `BlockDarkBrickStairsConfig`: the Dark Brick's stairs (0.2.23).
pub const DARK_BRICK_STAIRS: &str = "evilcraft:dark_brick_stairs";
/// `BlockDarkBloodBrickConfig`: the Dark Brick infused with blood (0.2.23).
pub const DARK_BLOOD_BRICK: &str = "evilcraft:dark_blood_brick";
/// `BlockDarkBloodBrickStairsConfig`: the Dark Blood Brick's stairs (0.2.23).
pub const DARK_BLOOD_BRICK_STAIRS: &str = "evilcraft:dark_blood_brick_stairs";
/// `ItemBowlOfPromisesConfig` (empty): three Dark Power Gems in a bowl shape (0.2.21).
pub const BOWL_OF_PROMISES_EMPTY: &str = "evilcraft:bowl_of_promises_empty";
/// `ItemBowlOfPromisesConfig` (dusted): the empty bowl plus two Crushed Dark Gems (0.2.21).
pub const BOWL_OF_PROMISES_DUSTED: &str = "evilcraft:bowl_of_promises_dusted";
/// `ItemBowlOfPromisesConfig` (tier 0): the promise-less dusted bowl's infusion product.
pub const BOWL_OF_PROMISES_TIER0: &str = "evilcraft:bowl_of_promises_tier0";
/// `ItemBowlOfPromisesConfig` (tier 1): needs a tier-1 machine.
pub const BOWL_OF_PROMISES_TIER1: &str = "evilcraft:bowl_of_promises_tier1";
/// `ItemBowlOfPromisesConfig` (tier 2): needs a tier-2 machine.
pub const BOWL_OF_PROMISES_TIER2: &str = "evilcraft:bowl_of_promises_tier2";
/// `ItemBowlOfPromisesConfig` (tier 3): needs a tier-3 machine.
pub const BOWL_OF_PROMISES_TIER3: &str = "evilcraft:bowl_of_promises_tier3";
/// Every item id this package registers besides vanilla's: the extractor, the blook, the
/// Vengeance Pickaxe, the three tier promises (`data/evilcraft/horizon/item/`) and the three
/// undead-wood ids the two `base/` infusions name (slices 7 and 14), plus the dark-gem chain's
/// items (0.2.19/0.2.20) and the six bowls of promises (0.2.21). A carried recipe may name
/// these or `minecraft:`; nothing else is an item the game or the package has.
pub const CARRIED_ITEMS: &[&str] = &[
    EXTRACTOR,
    BLOOK,
    VENGEANCE_PICKAXE,
    "evilcraft:promise_tier_1",
    "evilcraft:promise_tier_2",
    "evilcraft:promise_tier_3",
    "evilcraft:undead_sapling",
    "evilcraft:undead_planks",
    "evilcraft:reinforced_undead_planks",
    BLOOD_WAXED_COAL,
    BLOOD_WAXED_COAL_BLOCK,
    BLOOD_POTASH,
    CORRUPTED_TEAR,
    BLOODY_COBBLESTONE,
    PROMISE_ACCEPTOR_IRON,
    DARK_ORE,
    DARK_ORE_DEEPSLATE,
    DARK_GEM,
    DARK_GEM_CRUSHED,
    DARK_POWER_GEM,
    DARK_BLOCK,
    DARK_POWER_GEM_BLOCK,
    DARK_BRICK,
    DARK_BRICK_STAIRS,
    DARK_BLOOD_BRICK,
    DARK_BLOOD_BRICK_STAIRS,
    CHALICE,
    BOWL_OF_PROMISES_EMPTY,
    BOWL_OF_PROMISES_DUSTED,
    BOWL_OF_PROMISES_TIER0,
    BOWL_OF_PROMISES_TIER1,
    BOWL_OF_PROMISES_TIER2,
    BOWL_OF_PROMISES_TIER3,
];
/// Upstream `BlockEntityBloodStain.CAPACITY`: five buckets of blood.
pub const STAIN_TANK: i32 = 5 * BUCKET;
/// The tank's fluid id. Horizon has no blood block or bucket, so this is a tank id.
pub const BLOOD: &str = "evilcraft:blood";

/// Upstream `BlockBloodChestConfig.itemBlacklist`.
pub const BLACKLIST: &[&str] = &["minecraft:stick"];

/// The three anvil states, as `AnvilRepairAction` names them.
pub const ANVIL: &str = "minecraft:anvil";
pub const CHIPPED_ANVIL: &str = "minecraft:chipped_anvil";
pub const DAMAGED_ANVIL: &str = "minecraft:damaged_anvil";

/// The number of values `nextInt` is asked for at a kill:
/// `max(1, floor(hp × 40) − floor(hp × 5))`.
#[must_use]
pub fn kill_span(max_health: f32) -> u32 {
    let minimum = (f64::from(max_health) * MIN_MOB_MULTIPLIER) as i32;
    let maximum = (f64::from(max_health) * MAX_MOB_MULTIPLIER) as i32;
    (maximum - minimum).max(1) as u32
}

/// How much blood a player kill puts into the extractors:
/// `floor(hp × 5) + nextInt(max(1, floor(hp × 40) − floor(hp × 5)))`.
///
/// `roll` stands in for `RandomSource.nextInt`: the caller gives a number from
/// the level's random and this reduces it, so the arithmetic stays pure.
#[must_use]
pub fn blood_from_kill(max_health: f32, roll: u32) -> i32 {
    let minimum = (f64::from(max_health) * MIN_MOB_MULTIPLIER) as i32;
    minimum + (roll % kill_span(max_health)) as i32
}

/// Whether this tick repairs a damage point (upstream `ticksPerDamage`).
#[must_use]
pub fn repair_due(ticks: u32) -> bool {
    ticks.is_multiple_of(TICKS_PER_DAMAGE)
}

/// Whether a stack may sit in a repair slot: damageable and damaged, or an
/// anvil state, and never the blacklist (`isItemValidForSlot` + `canRepair`).
#[must_use]
pub fn can_hold(item: &str, damage: i32) -> bool {
    if BLACKLIST.contains(&item) {
        return false;
    }
    damage > 0 || anvil_target(item).is_some()
}

/// One damage point for `MB_PER_DAMAGE` mB: `(damage, tank)` after the repair,
/// or nothing when the item is whole or the tank cannot pay.
#[must_use]
pub fn repair(damage: i32, tank: i32) -> Option<(i32, i32)> {
    if damage <= 0 || tank < MB_PER_DAMAGE {
        return None;
    }
    Some((damage - 1, tank - MB_PER_DAMAGE))
}

/// The item a broken anvil becomes (`AnvilRepairAction`).
fn anvil_target(item: &str) -> Option<&'static str> {
    match item {
        CHIPPED_ANVIL => Some(ANVIL),
        DAMAGED_ANVIL => Some(CHIPPED_ANVIL),
        _ => None,
    }
}

/// One anvil step for `ANVIL_MB` mB: `(item it becomes, tank)` after the step,
/// or nothing when it is not a broken anvil or the tank cannot pay.
#[must_use]
pub fn anvil_step(item: &str, tank: i32) -> Option<(&'static str, i32)> {
    anvil_stack_step(item, 1, tank)
}

/// One step for a **stack** of `count` broken anvils: `(item each becomes, tank)` after
/// the step, or nothing when it is not a broken anvil or the tank cannot pay for all of
/// them.
///
/// Upstream's `AnvilRepairAction.repair` answers a fresh `ItemStack` of **one** item, so a
/// stack of anvils lost every item but the first (and every component on it) — a data-loss
/// defect this port does not reproduce (AGENTS.md, "Upstream defects"). The price stays
/// upstream's: `ANVIL_MB` for each anvil converted. A tank that cannot pay for the whole
/// stack leaves it untouched, so no step can ever drop an anvil.
#[must_use]
pub fn anvil_stack_step(item: &str, count: u32, tank: i32) -> Option<(&'static str, i32)> {
    if count == 0 {
        return None;
    }
    let price = ANVIL_MB.checked_mul(i32::try_from(count).ok()?)?;
    if tank < price {
        return None;
    }
    anvil_target(item).map(|next| (next, tank - price))
}

/// What a broken machine's own item carries (`LootFunctionCopyTankData`): the tank's
/// amount, or nothing when the tank is empty.
///
/// Upstream inserts the fluid into the item only when it is not empty
/// (`if (!resource.isEmpty())`), so a broken empty machine drops a plain item that needs
/// no restoring on placement. A negative amount is not a tank either.
/// The tank a broken machine's item carries, clamped to the machine's own capacity, or
/// nothing at all: an empty tank travels on no item, and a negative amount is not a tank.
#[must_use]
pub fn carried_tank_with(tank: i32, capacity: i32) -> Option<i32> {
    (tank > 0).then(|| tank.min(capacity))
}

/// The tank a broken ten-bucket machine's item carries.
#[must_use]
pub fn carried_tank(tank: i32) -> Option<i32> {
    carried_tank_with(tank, TANK_CAPACITY)
}

/// The tank a placed item's payload restores, clamped to the machine's capacity
/// (upstream sets the item's tank capacity first, so the insert cannot pass it; a
/// `/give`d item naming 20,000 mB places a full machine).
#[must_use]
pub fn restored_tank_with(carried: i32, capacity: i32) -> i32 {
    carried.clamp(0, capacity)
}

/// The tank a placed ten-bucket machine's payload restores.
#[must_use]
pub fn restored_tank(carried: i32) -> i32 {
    restored_tank_with(carried, TANK_CAPACITY)
}

/// Who a mob's death is credited to, as the extractor's rule reads it.
///
/// Upstream (`ItemBloodExtractor.bloodObtainEvent`) fills only when the killing blow's
/// damage source names a `ServerPlayer` as its causing entity: a player's melee blow and a
/// player's arrow do, a skeleton's arrow does not (its causing entity is the skeleton), and
/// neither do a fall, lava, the void or `/kill`, whose source names no entity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Credit {
    /// A player is credited with the kill.
    Player,
    /// Nobody is: a mob's blow or arrow, the environment, `/kill`.
    Nobody,
}

impl Credit {
    /// Whether this death fills the killer's extractors: only a player's kill does.
    #[must_use]
    pub fn fills(self) -> bool {
        matches!(self, Self::Player)
    }
}

/// Empty a blood container into a tank of `capacity`, never past it.
/// Returns `(tank, what the container keeps)`.
#[must_use]
pub fn drain_container_into(tank: i32, container: i32, capacity: i32) -> (i32, i32) {
    let room = (capacity - tank).max(0);
    let moved = container.clamp(0, room);
    (tank + moved, container - moved)
}

/// Empty a blood container into the chest's tank, never past its capacity.
/// Returns `(tank, what the container keeps)`.
#[must_use]
pub fn drain_container(tank: i32, container: i32) -> (i32, i32) {
    drain_container_into(tank, container, TANK_CAPACITY)
}

/// Fill one Blood Extractor from the kill's pool, never past its capacity.
/// Returns `(what the extractor holds, what the pool keeps)`.
#[must_use]
pub fn fill_extractor(held: i32, pool: i32) -> (i32, i32) {
    let room = (EXTRACTOR_CAPACITY - held).max(0);
    let moved = pool.clamp(0, room);
    (held + moved, pool - moved)
}

/// Whether a stack of `count` Blood Extractors may be filled or drained as it stands.
///
/// The amount is stored **once per stack** (`minecraft:custom_data.evilcraft:blood`), so a
/// stack of two is one amount, not two: a fill on it is counted once for two items (loss),
/// and every later split of the stack copies the amount onto each item (duplication). The
/// item is therefore unstackable (`max_stack_size = 1`), and only a single extractor is a
/// container; a larger stack is a save from before that fix and is resolved first
/// ([`legacy_extractors`]).
#[must_use]
pub fn one_extractor(count: u32) -> bool {
    count == 1
}

/// How a stack of `count` extractors holding `blood` is resolved: one amount per item, the
/// **first** taking the whole stored amount (clamped to the item's own 5,000 mB) and the
/// rest empty. `None` for a single extractor, which needs no resolution.
///
/// The sum is the amount the stack stored — the rule conserves blood exactly, and the item
/// count travels unchanged: nothing is duplicated and nothing is lost.
#[must_use]
pub fn legacy_extractors(count: u32, blood: i32) -> Option<Vec<i32>> {
    if count <= 1 {
        return None;
    }
    let mut amounts = vec![0; usize::try_from(count).ok()?];
    amounts[0] = blood.clamp(0, EXTRACTOR_CAPACITY);
    Some(amounts)
}

/// One crouching click with a Blood Extractor on a Blood Stain, as upstream's
/// `ItemBloodExtractor.onItemUseFirst` performs it: the click moves the stain's blood
/// into the extractor itself, so nothing reads or writes a block on the way.
///
/// The stain keeps what the extractor has no room for, and the extractor takes no more
/// than the stain holds (`move(source, .., Integer.MAX_VALUE, ..)` bounded by the item's
/// tank): the click is one transfer, never a spill.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StainDraw {
    /// What the stain keeps.
    pub stain: i32,
    /// What the extractor holds afterwards.
    pub extractor: i32,
    /// How much moved from the stain into the extractor.
    pub moved: i32,
}

impl StainDraw {
    /// Whether the click emptied the stain: upstream's block entity removes its block as
    /// soon as a committed change leaves the tank at 0 (`BlockEntityBloodStain.setAmount`).
    #[must_use]
    pub fn drains_the_stain(self) -> bool {
        self.moved > 0 && self.stain == 0
    }
}

/// The blood a crouching click moves from a stain into an extractor: as much as the
/// extractor has room for, never more than the stain holds. A stain never holds more
/// than its own 5-bucket tank, whatever a `/give`d payload or a config says.
#[must_use]
pub fn stain_draw(stain: i32, extractor: i32) -> StainDraw {
    let stain = stain.clamp(0, STAIN_TANK);
    let extractor = extractor.clamp(0, EXTRACTOR_CAPACITY);
    let room = (EXTRACTOR_CAPACITY - extractor).max(0);
    let moved = stain.min(room);
    StainDraw {
        stain: stain - moved,
        extractor: extractor + moved,
        moved,
    }
}

// ---------------------------------------------------------------------------
// Slice 6: a fall death leaves a Blood Stain (`BlockBloodStain.bloodStainedBlockEvent`)
// ---------------------------------------------------------------------------

/// Upstream `BlockBloodStainConfig.bloodMBPerHP`: 20 mB of blood for each point of max health.
pub const BLOOD_MB_PER_HP: i32 = 20;

/// Where a fall death's blood goes and what the cell holds afterwards.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FallStain {
    /// The cell the blood belongs to: the stain below the mob, or the mob's own cell.
    pub cell: [i32; 3],
    /// Whether that cell needs a fresh stain first (it was empty).
    pub place: bool,
    /// The tank afterwards, never above [`STAIN_TANK`].
    pub tank: i32,
}

/// What the mob's own cell holds — the cell its feet are in, which is where a stain that
/// killed it before stands (upstream's `get(pos, BlockEntityBloodStain.class)`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    /// Empty, and standing on a floor a stain can rest on (upstream's `isEmptyBlock` +
    /// `canSurvive`): a fresh stain goes here.
    Free,
    /// Already a stain, holding this much blood: this death tops it up.
    Stain(i32),
    /// Anything else: no stain can be placed and there is none to top up.
    Taken,
}

/// The blood a mob's fall leaves: `bloodMBPerHP x max health`, clamped to the stain's tank.
///
/// Upstream truncates the float product to an `int` and the block entity's `addAmount`
/// clamps the sum to `CAPACITY`; a mob with no health leaves nothing.
#[must_use]
pub fn stain_blood(max_health: f32) -> i32 {
    let amount = f64::from(max_health) * f64::from(BLOOD_MB_PER_HP);
    (amount as i32).clamp(0, STAIN_TANK)
}

/// Which cell a fall death stains, and what it holds afterwards.
///
/// Upstream's `bloodStainedBlockEvent` reads the block **below** the dying mob first: when it
/// is already a stain the blood goes to that cell. Otherwise it moves to the mob's own cell:
/// a stain already standing there (the mob died on top of it) is topped up, an empty cell
/// gets a fresh stain, and anything else is left alone. `below` is the tank of the stain
/// below, when there is one.
#[must_use]
pub fn fall_stain(
    victim: [i32; 3],
    max_health: f32,
    below: Option<i32>,
    own: Cell,
) -> Option<FallStain> {
    let blood = stain_blood(max_health);
    if blood == 0 {
        return None;
    }
    let topped_up = |existing: i32| (existing.clamp(0, STAIN_TANK) + blood).clamp(0, STAIN_TANK);
    if let Some(existing) = below {
        return Some(FallStain {
            cell: [victim[0], victim[1] - 1, victim[2]],
            place: false,
            tank: topped_up(existing),
        });
    }
    let tank = match own {
        Cell::Stain(existing) => topped_up(existing),
        Cell::Free => topped_up(0),
        Cell::Taken => return None,
    };
    Some(FallStain {
        cell: victim,
        place: own == Cell::Free,
        tank,
    })
}

// ---------------------------------------------------------------------------
// Slice 7: the Colossal Blood Chest (`BlockColossalBloodChest`)
// ---------------------------------------------------------------------------

/// `BlockColossalBloodChest`: the controller of the 3×3×3 structure.
pub const COLOSSAL: &str = "evilcraft:colossal_blood_chest";
/// `BlockReinforcedUndeadPlank`: the block the rest of the shell is built from.
pub const REINFORCED_PLANKS: &str = "evilcraft:reinforced_undead_planks";
/// `ContainerColossalBloodChest.CHEST_INVENTORY_ROWS × …_COLUMNS` = 5 × 9.
pub const COLOSSAL_SLOTS: usize = 45;
/// `BlockEntityColossalBloodChest.SLOT_CONTAINER`: the fluid-container slot.
pub const COLOSSAL_CONTAINER_SLOT: usize = COLOSSAL_SLOTS;
/// `BlockEntityColossalBloodChest.SLOTS`: the repair slots and the container slot.
pub const COLOSSAL_SLOT_COUNT: usize = COLOSSAL_SLOTS + 1;
/// The machine's whole inventory: its own slots and `BlockEntityWorking.INVENTORY_SIZE_UPGRADES`.
pub const COLOSSAL_INVENTORY: usize = COLOSSAL_SLOT_COUNT + UPGRADE_SLOTS;
/// `BlockEntityColossalBloodChest.exactSizeValidator`'s `ExactSizeValidator(new Vec3i(2, 2, 2))`:
/// the inner size of a hollow cube, so the cube a controller sits in is 3×3×3.
pub const COLOSSAL_SIZE: i32 = 3;
/// The shell's cells: the cube's 27 cells less the one air cell in its middle.
pub const COLOSSAL_SHELL: usize = 26;

/// What one cell of the 3×3×3 cube holds, as `CubeDetector` reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shell {
    /// The controller itself (`evilcraft:colossal_blood_chest`).
    Chest,
    /// A reinforced undead plank.
    Planks,
    /// Air: allowed in the cube's middle, nowhere else.
    Air,
    /// Anything else.
    Other,
}

/// The cell a block id is. Upstream's detector allows exactly two blocks in the cube's
/// shell (`getCubeDetector`) and calls everything else invalid; its hollow rule lets only
/// air into the middle.
#[must_use]
pub fn structure_cell(id: &str) -> Shell {
    match id {
        COLOSSAL => Shell::Chest,
        REINFORCED_PLANKS => Shell::Planks,
        "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air" => Shell::Air,
        _ => Shell::Other,
    }
}

/// The minimum corner and the cell count of the material `controller` sits in, found by
/// walking the structure's own blocks out from it — upstream's `HollowCubeDetector`,
/// which flood-fills the allowed blocks rather than guessing a corner at each axis.
///
/// The walk stops as soon as the region is bigger than a 3×3×3 cube could be, so a wall
/// of planks costs 28 cells and no more: `ExactSizeValidator`'s rule is that the region
/// must be exactly one cube, never a piece of a larger mass.
#[must_use]
fn colossal_region(
    controller: [i32; 3],
    cell: &impl Fn([i32; 3]) -> Shell,
) -> Option<([i32; 3], usize)> {
    let material = |pos: [i32; 3]| matches!(cell(pos), Shell::Chest | Shell::Planks);
    if !material(controller) {
        return None;
    }
    let mut seen: Vec<[i32; 3]> = Vec::with_capacity(COLOSSAL_SHELL + 1);
    let mut stack = vec![controller];
    let mut min = controller;
    let mut max = controller;
    while let Some(pos) = stack.pop() {
        if seen.contains(&pos) || !material(pos) {
            continue;
        }
        seen.push(pos);
        if seen.len() > COLOSSAL_SHELL {
            return None;
        }
        for axis in 0..3 {
            min[axis] = min[axis].min(pos[axis]);
            max[axis] = max[axis].max(pos[axis]);
        }
        for axis in 0..3 {
            for step in [-1, 1] {
                let mut next = pos;
                next[axis] += step;
                stack.push(next);
            }
        }
    }
    Some((min, seen.len()))
}

/// The structure a controller at `controller` forms: its minimum corner when the blocks
/// reachable from it are exactly the 26 cells of a 3×3×3 cube's shell, the cube's middle is
/// air (`HollowCubeDetector` + `ExactSizeValidator(2, 2, 2)`), and the controller is the
/// shell's **only** `colossal_blood_chest` (`ExactBlockCountValidator(1)`).
/// `None` for every other arrangement.
#[must_use]
pub fn colossal_formed(controller: [i32; 3], cell: impl Fn([i32; 3]) -> Shell) -> Option<[i32; 3]> {
    let (anchor, cells) = colossal_region(controller, &cell)?;
    if cells != COLOSSAL_SHELL {
        return None;
    }
    let mut chests = 0;
    for x in 0..COLOSSAL_SIZE {
        for y in 0..COLOSSAL_SIZE {
            for z in 0..COLOSSAL_SIZE {
                let pos = [anchor[0] + x, anchor[1] + y, anchor[2] + z];
                match ((x, y, z) == (1, 1, 1), cell(pos)) {
                    (true, Shell::Air) => {}
                    (false, Shell::Chest) => chests += 1,
                    (false, Shell::Planks) => {}
                    _ => return None,
                }
            }
        }
    }
    (chests == 1).then_some(anchor)
}

// ---------------------------------------------------------------------------
// Slice 8: the Dark Tank (`BlockDarkTank`, `BlockEntityDarkTank`)
// ---------------------------------------------------------------------------

/// `BlockEntityDarkTank.BASE_CAPACITY`: sixteen buckets of blood.
pub const DARK_TANK_CAPACITY: i32 = 16 * BUCKET;
/// `BlockDarkTank`: the block, its block entity type and its item's id.
pub const DARK_TANK: &str = "evilcraft:dark_tank";

/// What one crouching click with a filled Blood Extractor leaves behind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TankFill {
    /// The tank afterwards, never above [`DARK_TANK_CAPACITY`].
    pub tank: i32,
    /// What the extractor keeps.
    pub extractor: i32,
    /// How much moved from the extractor into the tank.
    pub moved: i32,
}

/// The blood one crouching click moves from a filled Blood Extractor into a Dark Tank, as
/// upstream's `BlockDarkTank.useItemOn` fills a tank from a held fluid container
/// (`FluidUtil.interactWithFluidHandler`): as much as the tank has room for, never more
/// than the extractor holds, so a full tank leaves the extractor untouched and a partly
/// filled one keeps what did not fit.
#[must_use]
pub fn tank_fill(tank: i32, extractor: i32) -> TankFill {
    let tank = tank.clamp(0, DARK_TANK_CAPACITY);
    let extractor = extractor.clamp(0, EXTRACTOR_CAPACITY);
    let (filled, keeps) = drain_container_into(tank, extractor, DARK_TANK_CAPACITY);
    TankFill {
        tank: filled,
        extractor: keeps,
        moved: extractor - keeps,
    }
}

// ---------------------------------------------------------------------------
// Slice 9: the Purifier (`BlockPurifier`, `ToolBadEnchantPurifyAction`)
// ---------------------------------------------------------------------------

/// `BlockPurifier`: the block, its block entity type and its item's id.
pub const PURIFIER: &str = "evilcraft:purifier";
/// `BlockEntityPurifier.SLOT_PURIFY`: the stack the machine works on.
pub const PURIFIER_PURIFY_SLOT: usize = 0;
/// `BlockEntityPurifier.SLOT_ADDITIONAL`: upstream's book/bottle/head slot, which only the
/// three actions this package does not carry ever fill.
pub const PURIFIER_ADDITIONAL_SLOT: usize = 1;
/// `BlockEntityPurifier.SLOTS`.
pub const PURIFIER_SLOTS: usize = 2;
/// `BlockEntityPurifier.MAX_BUCKETS`: three buckets of blood, the smallest machine tank.
pub const PURIFIER_TANK: i32 = 3 * BUCKET;
/// `ToolBadEnchantPurifyAction.PURIFY_DURATION`: the ticks one curse level takes.
pub const PURIFY_DURATION: u32 = 60;
/// `EnchantmentTags.CURSE` (`#minecraft:curse`): vanilla's two curses, named here because the
/// pin's tag reads cover the block, item and fluid registries only ([`crate::purifier`]).
pub const CURSES: &[&str] = &["minecraft:binding_curse", "minecraft:vanishing_curse"];

/// Whether an enchantment is one this action removes (`EnchantmentTags.CURSE`).
#[must_use]
pub fn is_curse(enchantment: &str) -> bool {
    CURSES.contains(&enchantment)
}

/// One tick of the purifier's curse action: `(tick after this one, whether it completed)`.
///
/// Upstream's `BlockEntityPurifier.Ticker` adds one to the component's tick and then runs
/// the action, and `ToolBadEnchantPurifyAction.canWork` refuses a machine with no cursed
/// stack or with less than one bucket of blood (`getBucketsFloored() > 0`). `None` is that
/// refusal, which resets the clock. `PURIFY_DURATION` is checked to be at least one.
#[must_use]
pub fn purify_tick(tick: u32, curses: usize, tank: i32) -> Option<(u32, bool)> {
    if curses == 0 || tank < BUCKET {
        return None;
    }
    let next = tick.saturating_add(1);
    if next >= PURIFY_DURATION.max(1) {
        Some((0, true))
    } else {
        Some((next, false))
    }
}

/// What a completed purify writes, and how many curses it stripped: every curse loses one
/// level (and is gone at level 0), every other enchantment is untouched.
///
/// `ToolBadEnchantPurifyAction.work` runs `EnchantmentHelpers.runIterationOnItem` over the
/// stack and, on the duration tick, sets each curse's level to `level - 1`. One bucket of
/// blood pays for each curse it touched (`setBuckets(getBucketsFloored() - 1, rest)`), so
/// the returned count is also the buckets the caller must spend.
#[must_use]
pub fn purified(levels: &[(String, u32)]) -> (Vec<(String, u32)>, i32) {
    let mut curses = 0;
    let kept = levels
        .iter()
        .filter_map(|(id, level)| {
            if !is_curse(id) {
                return Some((id.clone(), *level));
            }
            curses += 1;
            (*level > 1).then(|| (id.clone(), level - 1))
        })
        .collect();
    (kept, curses)
}

/// The curses `ToolBadEnchantPurifyAction` will act on for this stack.
///
/// Both `canWork` and `work` guard every curse with
/// `!(purifyItem.getItem() instanceof ItemVengeancePickaxe)`, so a Vengeance Pickaxe's curses
/// are never counted: `canWork` refuses the machine (the clock resets, no blood is spent) and
/// `work` would not touch the stack. Upstream crafts this pickaxe with the `evilcraft:vengeance`
/// curse precisely so it survives its own Purifier.
#[must_use]
pub fn purifiable_curses(item: &str, levels: &[(String, u32)]) -> usize {
    if item == VENGEANCE_PICKAXE {
        return 0;
    }
    levels.iter().filter(|(id, _)| is_curse(id)).count()
}

/// A completed action applied to this stack, with the same immunity as `purifiable_curses`.
///
/// The caller only reaches this on the duration tick, which a refused item never sees; keeping
/// the guard here too means a stack swapped mid-tick cannot lose its curses either.
#[must_use]
pub fn purified_for(item: &str, levels: &[(String, u32)]) -> (Vec<(String, u32)>, i32) {
    if item == VENGEANCE_PICKAXE {
        return (levels.to_vec(), 0);
    }
    purified(levels)
}

// ---------------------------------------------------------------------------
// Slice 12: the tank blocks' analogue (comparator) output
// ---------------------------------------------------------------------------

/// Upstream's comparator reading for a tank block: `BlockPurifier.getAnalogOutputSignal`,
/// `BlockDarkTank.getAnalogOutputSignal` and `BlockWithEntityGuiTank.getAnalogOutputSignal`
/// (the blood chest, the infuser and the colossal chest) all compute
/// `(int)Math.ceil(MinecraftHelpers.COMPARATOR_MULTIPLIER * amount / capacity)` with
/// `COMPARATOR_MULTIPLIER = 15` (CyclopsCore `MinecraftHelpersCommon.getComparatorMultiplier`).
///
/// The hook that asks for this can only read the block's state, not its block entity, so the game
/// side publishes the strength from the machine's tick into a cache ([`crate::redstone`]); this
/// rule is the pure arithmetic the publisher uses. An empty tank reads 0, a full one 15.
#[must_use]
pub fn comparator_strength(stored: i32, capacity: i32) -> i32 {
    if capacity <= 0 || stored <= 0 {
        return 0;
    }
    // The ceiling without floating point, so a fraction exactly on an integer stays on it:
    // ceil(15 * stored / capacity). Wide intermediates cannot overflow two i32s.
    let numerator = 15i64 * i64::from(stored);
    let strength = (numerator + i64::from(capacity) - 1) / i64::from(capacity);
    strength.clamp(0, 15) as i32
}

// ---- Slice 14: the undead wood set (the jar's own ids and seven crafting recipes) ----

/// The ids this slice adds. `reinforced_undead_planks` is not here: slice 7 already
/// carries it for the Colossal Blood Chest's shell.
#[must_use]
pub fn carried_wood_ids() -> &'static [&'static str] {
    &[
        "evilcraft:undead_log",
        "evilcraft:undead_log_stripped",
        "evilcraft:undead_wood",
        "evilcraft:undead_wood_stripped",
        "evilcraft:undead_planks",
        "evilcraft:undead_planks_stairs",
        "evilcraft:undead_slab",
        "evilcraft:undead_fence",
        "evilcraft:undead_fence_gate",
        "evilcraft:undead_leaves",
        "evilcraft:undead_sapling",
    ]
}

/// The four members of the jar's `evilcraft:undead_logs` block and item tags.
#[must_use]
pub fn undead_logs_tag() -> &'static [&'static str] {
    &[
        "evilcraft:undead_log",
        "evilcraft:undead_wood",
        "evilcraft:undead_log_stripped",
        "evilcraft:undead_wood_stripped",
    ]
}

/// A carried wood recipe's declared output: `(id, count)` by the recipe's file stem.
/// Every entry is the jar's own `data/evilcraft/recipe/crafting/<file>.json` result.
#[must_use]
pub fn wood_recipe(file: &str) -> Option<(&'static str, u32)> {
    const RECIPES: &[(&str, &str, u32)] = &[
        ("undead_planks", "evilcraft:undead_planks", 4),
        ("undead_wood", "evilcraft:undead_wood", 3),
        ("undead_wood_stripped", "evilcraft:undead_wood_stripped", 3),
        ("undead_planks_stairs", "evilcraft:undead_planks_stairs", 4),
        ("undead_slab", "evilcraft:undead_slab", 6),
        ("undead_fence", "evilcraft:undead_fence", 3),
        ("undead_fence_gate", "evilcraft:undead_fence_gate", 1),
    ];
    RECIPES
        .iter()
        .find(|(stem, _, _)| *stem == file)
        .map(|(_, id, count)| (*id, *count))
}

/// The ingredient a carried wood recipe declares, as the bare 26.3 string the data
/// uses (`#tag` for a tag ingredient). One entry per recipe's distinct ingredient;
/// the shaped fences and the gate take sticks as their other ingredient.
#[must_use]
pub fn wood_recipe_input(file: &str) -> Option<&'static str> {
    match file {
        "undead_planks" => Some("#evilcraft:undead_logs"),
        "undead_wood" => Some("evilcraft:undead_log"),
        "undead_wood_stripped" => Some("evilcraft:undead_log_stripped"),
        "undead_planks_stairs" | "undead_slab" | "undead_fence" | "undead_fence_gate" => {
            Some("evilcraft:undead_planks")
        }
        _ => None,
    }
}

// ---- Slice 22: the dark-gem block pair (the jar's 9-to-1 storage blocks) ----

/// The gems one storage block holds: the jar's crafting pairs are a full 3x3 (9) into
/// one block, and one block back into 9.
pub const GEMS_PER_BLOCK: u32 = 9;

/// The jar's 9-to-1 storage pairs, `(gem, block)`: `crafting/dark_block.json` with
/// `crafting/dark_gem.json`, and `crafting/dark_power_gem_block.json` with
/// `crafting/dark_power_gem.json`.
pub const DARK_GEM_PAIRS: &[(&str, &str)] = &[
    (DARK_GEM, DARK_BLOCK),
    (DARK_POWER_GEM, DARK_POWER_GEM_BLOCK),
];

/// The block a full 3x3 of `gem` packs into, or `None` for an item with no block.
#[must_use]
pub fn packed_block(gem: &str) -> Option<&'static str> {
    DARK_GEM_PAIRS
        .iter()
        .find(|(pair_gem, _)| *pair_gem == gem)
        .map(|(_, block)| *block)
}

/// The gem a storage block unpacks into, or `None` for a block that is not one.
#[must_use]
pub fn unpacked_gem(block: &str) -> Option<&'static str> {
    DARK_GEM_PAIRS
        .iter()
        .find(|(_, pair_block)| *pair_block == block)
        .map(|(gem, _)| *gem)
}

// ---- Slice 23 (0.2.23): the dark brick set ----

/// The brick-to-stairs pairs: each brick crafts four stairs
/// (`crafting/<brick>_stairs.json`) and stonecuts one (`stonecutting/<brick>_stairs.json`).
pub const BRICK_STAIRS: &[(&str, &str)] = &[
    (DARK_BRICK, DARK_BRICK_STAIRS),
    (DARK_BLOOD_BRICK, DARK_BLOOD_BRICK_STAIRS),
];

/// The stairs a carried brick makes, or `None` for an id that is not one.
#[must_use]
pub fn stairs_for_brick(brick: &str) -> Option<&'static str> {
    BRICK_STAIRS
        .iter()
        .find(|(pair_brick, _)| *pair_brick == brick)
        .map(|(_, stairs)| *stairs)
}

// ---------------------------------------------------------------------------
// Slice 24 (0.2.24): the Entangled Chalice
// ---------------------------------------------------------------------------

/// `BlockEntangledChalice` / `BlockEntityEntangledChalice`: the chalice block.
pub const CHALICE: &str = "evilcraft:entangled_chalice";
/// `BlockEntityEntangledChalice.BASE_CAPACITY`: four buckets in the shared tank.
pub const CHALICE_TANK: i32 = 4 * BUCKET;

/// One world-shared tank's contents (upstream's `WorldSharedTankCache` value).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SharedTank {
    /// The fluid id the tank holds (`evilcraft:blood`, or another mod's via a pipe).
    pub fluid: String,
    /// How much, in mB.
    pub amount: i32,
}

impl SharedTank {
    /// A blood tank.
    #[must_use]
    pub fn blood(amount: i32) -> Self {
        Self {
            fluid: BLOOD.to_owned(),
            amount,
        }
    }

    /// Whether it holds nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.amount <= 0
    }

    /// The same contents clamped to `capacity`.
    #[must_use]
    pub fn clamped(mut self, capacity: i32) -> Self {
        self.amount = self.amount.clamp(0, capacity);
        self
    }
}

/// The words a tank id is named with. The algorithm is upstream's
/// (`ItemEntangledChalice.tankIdToNameParts`); this list is the port's own, so the names
/// differ from the jar's (recorded deviation).
pub const CHALICE_WORDS: &[&str] = &[
    "ashen", "birch", "cedar", "dusk", "ember", "fern", "gale", "heron", "ivory", "jade", "kelp",
    "lumen", "moss", "nettle", "onyx", "pine", "quill", "reed", "soot", "thorn", "umber", "vine",
    "willow", "yarrow", "zephyr",
];

/// The display name of a tank id: three words picked from the id's number, or the id
/// itself when it is not one. The arithmetic wraps like Java's `int` (upstream's
/// `(i + 3) % n`, `(i * 3 + 5) % n`, `(i * 13 + 7) % n`), so no id can panic.
#[must_use]
pub fn tank_name(id: &str) -> String {
    let Ok(number) = id.parse::<i32>() else {
        return id.to_owned();
    };
    // The i32 arithmetic wraps exactly as Java's int does; the modulo then reads it
    // unsigned, where upstream would throw on a negative index.
    let number = number as u32;
    let words = CHALICE_WORDS.len() as u32;
    let pick = |index: u32| CHALICE_WORDS[(index % words) as usize];
    format!(
        "{} {} {}",
        pick(number.wrapping_add(3)),
        pick(number.wrapping_mul(3).wrapping_add(5)),
        pick(number.wrapping_mul(13).wrapping_add(7))
    )
}

/// The chalice tick's rule, against the world-shared store.
///
/// `stored` is the shared value for this chalice's id, `mirror` what the block entity's
/// own saved tank holds, and `last` the amount it mirrored on its previous tick (so a
/// difference is somebody else's write, a pipe's). Returns the store's new value (only
/// when it moves) and the amount the mirror settles on (the caller writes it as the
/// mirror and as `last`, and the mirror's fluids only when they differ) - so a mirror
/// written from outside is counted once, not again on the next tick. A mirror holding
/// another fluid is left exactly as it is, as the machines' foreign fluid is: no data
/// loss, and this chalice reads no blood until it is drained.
#[must_use]
pub fn reconciled(
    stored: Option<SharedTank>,
    mirror: Option<SharedTank>,
    last: i32,
    capacity: i32,
) -> (Option<SharedTank>, Option<i32>) {
    let stored = stored.map(|tank| tank.clamped(capacity));
    match (&stored, &mirror) {
        (None, None) => (None, None),
        // The first read of an id: the mirror is all we know of it.
        (None, Some(seen)) => {
            let seen = seen.clone().clamped(capacity);
            (Some(seen.clone()), Some(seen.amount))
        }
        (Some(shared), None) => (None, Some(shared.amount)),
        // Another mod's fluid is not ours to move or overwrite (the machines' rule). A
        // mirror with nothing in it is not a foreign claim: the block writes
        // `minecraft:empty` when its tank is drained, and that is our own empty.
        (Some(shared), Some(seen)) if seen.amount > 0 && seen.fluid != shared.fluid => (None, None),
        (Some(shared), Some(seen)) => {
            // A mirror that moved since it last mirrored was written from outside (a pipe):
            // its delta is the shared tank's delta.
            let moved = shared
                .amount
                .saturating_add(seen.amount.saturating_sub(last))
                .clamp(0, capacity);
            let store_write = (moved != shared.amount).then(|| SharedTank {
                fluid: shared.fluid.clone(),
                amount: moved,
            });
            (store_write, Some(moved))
        }
    }
}

/// A click with a blood container on a chalice (`FluidUtil.interactWithFluidHandler`):
/// the container pours into the tank first, then the tank fills it, each move bounded by
/// both the source and the destination's room. Returns the tank and the container.
#[must_use]
pub fn chalice_transfer(
    tank: SharedTank,
    extractor: i32,
    capacity: i32,
    extractor_capacity: i32,
) -> (SharedTank, i32) {
    let mut tank = tank.clamped(capacity);
    let mut extractor = extractor.clamp(0, extractor_capacity);
    // Upstream's `FluidUtil.interactWithFluidHandler`: pour the container into the tank
    // first, and only fill the container when that moved nothing.
    if tank.fluid == BLOOD || tank.is_empty() {
        let moved = extractor.min(capacity - tank.amount);
        if moved > 0 {
            tank = SharedTank::blood(tank.amount + moved);
            return (tank, extractor - moved);
        }
    }
    if tank.fluid == BLOOD {
        let moved = tank.amount.min(extractor_capacity - extractor);
        if moved > 0 {
            tank = SharedTank::blood(tank.amount - moved);
            extractor += moved;
        }
    }
    (tank, extractor)
}

/// The tank id a `_new` craft takes, and the counter after it: the id is the counter as a
/// decimal string (never empty - the empty id is "no link"), and the counter saturates
/// instead of wrapping back onto ids old chalices may still use.
#[must_use]
pub fn next_chalice_id(next: u32) -> (String, u32) {
    (next.to_string(), next.saturating_add(1))
}

/// Whether a shaped pattern matches a crafting grid, vanilla's rule: the pattern is
/// trimmed to its occupied rows and columns, and may sit anywhere in the grid, but every
/// cell outside it must be empty. Each pattern cell lists the item ids it accepts (an
/// item's own, or a tag's members resolved by the caller); each grid cell is the item id
/// it holds, if any.
#[must_use]
pub fn shaped_matches<T: PartialEq>(
    pattern: &[Vec<Option<&[T]>>],
    grid: &[Option<T>],
    width: u32,
    height: u32,
) -> bool {
    let (width, height) = (width as usize, height as usize);
    if grid.len() != width * height {
        return false;
    }
    // The pattern's occupied bounds: vanilla trims it before matching.
    let mut bounds: Option<(usize, usize, usize, usize)> = None;
    for (row, cells) in pattern.iter().enumerate() {
        for (col, cell) in cells.iter().enumerate() {
            if cell.is_some() {
                bounds = Some(match bounds {
                    None => (row, row, col, col),
                    Some((top, bottom, left, right)) => {
                        (top.min(row), bottom.max(row), left.min(col), right.max(col))
                    }
                });
            }
        }
    }
    let Some((top, bottom, left, right)) = bounds else {
        return grid.iter().all(Option::is_none);
    };
    let (pattern_height, pattern_width) = (bottom - top + 1, right - left + 1);
    if pattern_width > width || pattern_height > height {
        return false;
    }
    for at_row in 0..=(height - pattern_height) {
        for at_col in 0..=(width - pattern_width) {
            let fits = (0..height).all(|row| {
                (0..width).all(|col| {
                    let cell = &grid[row * width + col];
                    let inside = row >= at_row
                        && row < at_row + pattern_height
                        && col >= at_col
                        && col < at_col + pattern_width;
                    if !inside {
                        return cell.is_none();
                    }
                    match pattern[row - at_row + top][col - at_col + left] {
                        // A pattern cell must be there, holding one of its ids ...
                        Some(accepted) => cell.as_ref().is_some_and(|item| accepted.contains(item)),
                        // ... and an empty pattern cell must be empty.
                        None => cell.is_none(),
                    }
                })
            });
            if fits {
                return true;
            }
        }
    }
    false
}

// ---------------------------------------------------------------------------
// Slice 25 (0.2.25): the chalice's autofill
// ---------------------------------------------------------------------------

/// `GeneralConfig.mbFlowRate`'s default: the most one container takes from a
/// chalice's shared tank per inventory tick (`ItemHelpers.MB_FILL_PERTICK`; the
/// port has no config surface, so the upstream default is the constant).
pub const AUTOFILL_PER_TICK: i32 = 100;

/// One autofill tick (`ItemEntangledChalice.autofill`): the shared tank and
/// every carried container's new amount, in slot order.
///
/// Only an activated chalice fills (`ItemBlockFluidContainer.inventoryTick`
/// checks the `evilcraft:activated` component), only blood moves, and each
/// container takes at most `per_tick` (`ItemHelpers.tryFillContainerForPlayer`,
/// upstream's `mbFlowRate`), at most its own room, and the pass stops when the
/// tank is empty. `containers` are `(held, capacity)` for each fillable slot,
/// in inventory order.
#[must_use]
pub fn autofill(
    active: bool,
    tank: SharedTank,
    containers: &[(i32, i32)],
    per_tick: i32,
) -> (SharedTank, Vec<i32>) {
    let mut tank = tank;
    tank.amount = tank.amount.max(0);
    let mut amounts: Vec<i32> = containers
        .iter()
        .map(|&(held, capacity)| held.clamp(0, capacity.max(0)))
        .collect();
    if !active || tank.fluid != BLOOD {
        return (tank, amounts);
    }
    let per_tick = per_tick.max(0);
    for ((_, capacity), amount) in containers.iter().zip(amounts.iter_mut()) {
        if tank.is_empty() {
            break;
        }
        let moved = per_tick.min(tank.amount).min((capacity - *amount).max(0));
        if moved > 0 {
            tank.amount -= moved;
            *amount += moved;
        }
    }
    (tank, amounts)
}

// ---------------------------------------------------------------------------
// Slice 26 (0.2.26): the chalice item as a fluid container
// ---------------------------------------------------------------------------

/// One insert into the chalice item's fluid handler (`ItemEntangledChalice.FluidHandler`
/// over `WorldSharedTankCache`): the shared tank `tank` of `capacity` and how much of
/// `resource` went in.
///
/// The handler is one tank: an empty tank takes any fluid up to its capacity, a tank
/// holding `resource` takes up to its room, and another fluid is refused (NeoForge's
/// `IFluidHandlerItem.fill`).
#[must_use]
pub fn handler_insert(
    tank: SharedTank,
    capacity: i32,
    resource: &str,
    amount: i32,
) -> (SharedTank, i32) {
    let capacity = capacity.max(0);
    let mut tank = tank.clamped(capacity);
    if amount <= 0 || resource.is_empty() {
        return (tank, 0);
    }
    // A tank with contents takes only its own fluid; an empty one takes any.
    if tank.amount > 0 && tank.fluid != resource {
        return (tank, 0);
    }
    let moved = amount.min(capacity - tank.amount);
    if moved > 0 {
        tank.fluid = resource.to_owned();
        tank.amount += moved;
    }
    (tank, moved)
}

/// One extract from the chalice item's fluid handler: the shared tank and how much of
/// `resource` came out. Only the fluid the tank holds, and never more than it has.
#[must_use]
pub fn handler_extract(tank: SharedTank, resource: &str, amount: i32) -> (SharedTank, i32) {
    let mut tank = tank;
    if amount <= 0 || tank.amount <= 0 || tank.fluid != resource {
        return (tank, 0);
    }
    let moved = amount.min(tank.amount);
    tank.amount -= moved;
    (tank, moved)
}

// ---------------------------------------------------------------------------
// Slice 27 (0.2.27): the chalice's drawn fluid surface
// ---------------------------------------------------------------------------

/// The height in blocks of the fluid drawn in the chalice's bowl, or `None` when the
/// tank holds nothing to draw.
///
/// Upstream's formula, shared by the BER (`RenderBlockEntityEntangledChalice`) and the
/// dynamic block model (`ModelEntangledChaliceBaked.getFluidQuads`):
/// `min(0.95, amount / capacity) * 0.1875 + 0.8125` - the basin's inner floor is at
/// 13/16 and its rim at 1, so the surface rises through the bowl and stops just under it.
#[must_use]
pub fn chalice_surface(amount: i32, capacity: i32) -> Option<f32> {
    if amount <= 0 || capacity <= 0 {
        return None;
    }
    let ratio = (amount as f32 / capacity as f32).min(0.95);
    Some(0.8125 + ratio * 0.1875)
}

// ---------------------------------------------------------------------------
// Slice 28 (0.2.28): the Environmental Accumulator
// ---------------------------------------------------------------------------

/// The block (`BlockEnvironmentalAccumulatorConfig`).
pub const ACCUMULATOR: &str = "evilcraft:environmental_accumulator";
/// The recipe type its data files are written in (`RecipeTypeEnvironmentalAccumulatorConfig`):
/// `data/evilcraft/recipe/environmental_accumulator/*.json`.
pub const ACCUMULATOR_TYPE: &str = "evilcraft:environmental_accumulator";
/// The machine's one slot (`BlockEntityEnvironmentalAccumulator.Inventory`: `super(1, 64)`).
pub const ACCUMULATOR_SLOT: usize = 0;
/// The slots its internal inventory has.
pub const ACCUMULATOR_SLOTS: usize = 1;
/// `BlockEnvironmentalAccumulatorConfig.defaultProcessItemTickCount`.
pub const ACCUMULATOR_DURATION: u32 = 100;
/// `BlockEnvironmentalAccumulatorConfig.defaultTickCooldown`: `MINECRAFT_DAY / 20`.
pub const ACCUMULATOR_COOLDOWN: u32 = 1_200;
/// `BlockEnvironmentalAccumulatorConfig.defaultProcessItemSpeed`: `0.3 / 20`.
pub const ACCUMULATOR_SPEED: f32 = 0.015;
/// The item scan's box above the block (`WEATHER_CONTAINER_MIN_DROP_HEIGHT`).
pub const ACCUMULATOR_MIN_DROP_HEIGHT: f64 = 0.0;
/// The item scan's box above the block (`WEATHER_CONTAINER_MAX_DROP_HEIGHT`).
pub const ACCUMULATOR_MAX_DROP_HEIGHT: f64 = 2.0;
/// Where the product drops: `defaultProcessItemTickCount * defaultProcessItemSpeed + 1`.
pub const ACCUMULATOR_DROP_HEIGHT: f64 = 2.5;
/// The four states (`BlockEnvironmentalAccumulator.STATE_*`).
pub const ACCUMULATOR_IDLE: u32 = 0;
pub const ACCUMULATOR_PROCESSING: u32 = 1;
pub const ACCUMULATOR_COOLING: u32 = 2;
pub const ACCUMULATOR_FINISHED: u32 = 3;
/// The weather container item (`ItemWeatherContainerConfig`).
pub const WEATHER_CONTAINER: &str = "evilcraft:weather_container";
/// The key the container's type travels under. Upstream has its own registered component
/// (`evilcraft:weather_container_type`); the pin has no route to register one, so the type
/// lives inside `minecraft:custom_data` under upstream's own key (the chalice's id
/// precedent).
pub const WEATHER_TYPE_KEY: &str = "evilcraft:weather_container_type";
/// The vanilla component the port's carrier uses.
pub const CUSTOM_DATA: &str = "minecraft:custom_data";
/// The core the block drops (`data/evilcraft/loot_table/blocks/environmental_accumulator.json`).
pub const ACCUMULATOR_CORE: &str = "evilcraft:environmental_accumulation_core";
/// The weather duration the pin's `/weather`-shaped write uses (the only weather write
/// the pin has; upstream flips one boolean and leaves the timers alone).
pub const WEATHER_TICKS: i32 = 6_000;

/// The four weather types (`WeatherType`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weather {
    /// `WeatherTypeClear`.
    Clear,
    /// `WeatherTypeRain`.
    Rain,
    /// `WeatherTypeLightning`.
    Lightning,
    /// `WeatherTypeAny`: always active, and it changes nothing.
    Any,
}

impl Weather {
    /// The type a recipe file names (`WeatherType.CODEC`'s spelling, upper case).
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        match name.to_ascii_uppercase().as_str() {
            "CLEAR" => Some(Self::Clear),
            "RAIN" => Some(Self::Rain),
            "LIGHTNING" => Some(Self::Lightning),
            "ANY" => Some(Self::Any),
            _ => None,
        }
    }

    /// The name the recipe files and the readout use.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Clear => "clear",
            Self::Rain => "rain",
            Self::Lightning => "lightning",
            Self::Any => "any",
        }
    }

    /// `WeatherType.isActive`: clear is the absence of both, rain is raining without
    /// thunder, lightning is thundering, any is always.
    #[must_use]
    pub const fn is_active(self, raining: bool, thundering: bool) -> bool {
        match self {
            Self::Clear => !(raining || thundering),
            Self::Rain => raining && !thundering,
            Self::Lightning => thundering,
            Self::Any => true,
        }
    }

    /// `WeatherType.activate`.
    #[must_use]
    pub const fn activate(self, raining: bool, thundering: bool) -> (bool, bool) {
        match self {
            Self::Clear => (false, false),
            Self::Rain => (true, thundering),
            Self::Lightning => (true, true),
            Self::Any => (raining, thundering),
        }
    }

    /// `WeatherType.deactivate`.
    #[must_use]
    pub const fn deactivate(self, raining: bool, thundering: bool) -> (bool, bool) {
        match self {
            Self::Clear => (true, thundering),
            Self::Rain => (false, thundering),
            Self::Lightning => (raining, false),
            Self::Any => (raining, thundering),
        }
    }
}

/// What a completed recipe leaves behind: upstream's
/// `inputWeather.deactivate(level); outputWeather.activate(level);`.
#[must_use]
pub fn weather_after(
    input: Weather,
    output: Weather,
    raining: bool,
    thundering: bool,
) -> (bool, bool) {
    let (raining, thundering) = input.deactivate(raining, thundering);
    output.activate(raining, thundering)
}

/// The weather the level is in now (`WeatherType.getActiveWeather`), if any is.
#[must_use]
pub fn active_weather(raining: bool, thundering: bool) -> Option<Weather> {
    [Weather::Clear, Weather::Rain, Weather::Lightning]
        .into_iter()
        .find(|weather| weather.is_active(raining, thundering))
}

/// What one tick of the accumulator's clock must do in the world.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Due {
    /// Idle: look for a dropped item.
    Scan,
    /// Processing: the item is still on its way.
    Working,
    /// The finished state is still on screen.
    Waiting,
    /// Processing done: drop the product and change the weather.
    Product,
    /// The finished state is over: clear the slot and start the cooldown.
    BeginCooldown,
    /// Cooling down.
    Cooling,
    /// The cooldown is over.
    Idle,
}

/// The accumulator's clock: `state` and `tick`, exactly as
/// `BlockEntityEnvironmentalAccumulator.Ticker` keeps them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clock {
    /// One of the `ACCUMULATOR_*` states.
    pub state: u32,
    /// The ticks left in the state.
    pub tick: u32,
}

impl Clock {
    /// One tick: the countdown first, then the state's own transition. The caller sets
    /// `tick` to a recipe's duration when it starts processing.
    #[must_use]
    pub fn step(self, cooldown: u32) -> (Self, Due) {
        let tick = self.tick.saturating_sub(1);
        match self.state {
            ACCUMULATOR_PROCESSING => {
                if tick == 0 {
                    (
                        Self {
                            state: ACCUMULATOR_FINISHED,
                            tick: 1,
                        },
                        Due::Product,
                    )
                } else {
                    (
                        Self {
                            state: ACCUMULATOR_PROCESSING,
                            tick,
                        },
                        Due::Working,
                    )
                }
            }
            ACCUMULATOR_FINISHED => {
                if tick == 0 {
                    (
                        Self {
                            state: ACCUMULATOR_COOLING,
                            tick: cooldown,
                        },
                        Due::BeginCooldown,
                    )
                } else {
                    (
                        Self {
                            state: ACCUMULATOR_FINISHED,
                            tick,
                        },
                        Due::Waiting,
                    )
                }
            }
            ACCUMULATOR_COOLING => {
                if tick == 0 {
                    (
                        Self {
                            state: ACCUMULATOR_IDLE,
                            tick: 0,
                        },
                        Due::Idle,
                    )
                } else {
                    (
                        Self {
                            state: ACCUMULATOR_COOLING,
                            tick,
                        },
                        Due::Cooling,
                    )
                }
            }
            // Idle (and an unknown saved state, which upstream's switch would leave alone):
            // look for an item.
            _ => (
                Self {
                    state: ACCUMULATOR_IDLE,
                    tick,
                },
                Due::Scan,
            ),
        }
    }
}

/// One `evilcraft:environmental_accumulator` recipe, as its file states it
/// (`RecipeEnvironmentalAccumulator`): the item and weather it reads, the item and weather
/// it leaves, and its optional timings.
#[derive(Clone, Debug, PartialEq)]
pub struct Accumulation {
    /// The recipe's file id, `<namespace>:<path>`, for the readout and the saved state.
    pub id: String,
    /// The item the beam must hold. Empty when the file names a **tag** instead.
    pub input: String,
    /// The item tag the beam must hold, when the file names one instead of an item.
    pub input_tag: Option<String>,
    /// The weather the machine must be in to take it (`input_weather`).
    pub input_weather: Weather,
    /// What the product is.
    pub output: String,
    /// How many of it (`output_item.count`, one when the file leaves it out).
    pub output_count: u32,
    /// The weather-container type the product carries (`output_item.components`), when the
    /// file names one.
    pub output_type: Option<String>,
    /// The weather the machine leaves behind (`output_weather`).
    pub output_weather: Weather,
    /// `duration`, the ticks the item takes.
    pub duration: Option<u32>,
    /// `cooldown_time`, the ticks after it.
    pub cooldown: Option<u32>,
    /// `processing_speed`, the item's rise per tick.
    pub speed: Option<f32>,
}

impl Accumulation {
    /// Whether this recipe takes `item` now: the ingredient matches (the caller answers a
    /// tag question) and the weather the file reads is active.
    #[must_use]
    pub fn accepts(
        &self,
        item: &str,
        in_tag: Option<bool>,
        raining: bool,
        thundering: bool,
    ) -> bool {
        let known = match &self.input_tag {
            Some(_) => in_tag.unwrap_or(false),
            None => self.input == item,
        };
        known && self.input_weather.is_active(raining, thundering)
    }

    /// The ticks the item takes: the file's `duration`, else the config default.
    #[must_use]
    pub fn duration(&self) -> u32 {
        self.duration.unwrap_or(ACCUMULATOR_DURATION)
    }

    /// The ticks after it: the file's `cooldown_time`, else the config default.
    #[must_use]
    pub fn cooldown(&self) -> u32 {
        self.cooldown.unwrap_or(ACCUMULATOR_COOLDOWN)
    }

    /// The item's rise per tick: the file's `processing_speed`, else the config default.
    #[must_use]
    pub fn speed(&self) -> f32 {
        self.speed.unwrap_or(ACCUMULATOR_SPEED)
    }
}

/// The first recipe, in file order, that takes `item` now (upstream's
/// `updateEnvironmentalAccumulatorIdle` walks the recipe list and tests each ingredient
/// against each dropped stack).
#[must_use]
pub fn accumulation_for<'a>(
    recipes: &'a [Accumulation],
    item: &str,
    in_tag: &dyn Fn(&str, &str) -> Option<bool>,
    raining: bool,
    thundering: bool,
) -> Option<&'a Accumulation> {
    recipes.iter().find(|recipe| {
        let answer = recipe
            .input_tag
            .as_deref()
            .and_then(|tag| in_tag(tag, item));
        recipe.accepts(item, answer, raining, thundering)
    })
}

// ---------------------------------------------------------------------------
// Slice 29 (0.2.29): the Sanguinary Environmental Accumulator
// ---------------------------------------------------------------------------

/// The block (`BlockSanguinaryEnvironmentalAccumulatorConfig`).
pub const SANGUINARY: &str = "evilcraft:sanguinary_environmental_accumulator";
/// The accumulate slot (`BlockEntitySanguinaryEnvironmentalAccumulator.SLOT_ACCUMULATE`).
pub const SANGUINARY_INPUT_SLOT: usize = 0;
/// The result slot (`SLOT_ACCUMULATE_RESULT`).
pub const SANGUINARY_OUTPUT_SLOT: usize = 1;
/// The machine's own slots: the two above plus four upgrade slots
/// (`BlockEntityWorking.INVENTORY_SIZE_UPGRADES`).
pub const SANGUINARY_SLOTS: usize = 2 + UPGRADE_SLOTS;
/// The eight blood tanks the virtual tank is drawn from (`tankOffsets`).
pub const SANGUINARY_TANKS: usize = 8;
/// `BlockSanguinaryEnvironmentalAccumulatorConfig.baseUsage`: the mB each cooldown
/// tick costs.
pub const SANGUINARY_BASE_USAGE: i32 = 50;
/// The eight tank positions relative to the machine, in upstream's order
/// (`BlockEntitySanguinaryEnvironmentalAccumulator.tankOffsets`).
pub const SANGUINARY_TANK_OFFSETS: [[i32; 3]; SANGUINARY_TANKS] = [
    [-3, 0, -1],
    [-3, 0, 1],
    [3, 0, -1],
    [3, 0, 1],
    [-1, 0, -3],
    [-1, 0, 3],
    [1, 0, -3],
    [1, 0, 3],
];

/// The virtual tank's amount (`VirtualTank.getFluid` with `spreadEvenly`): the smallest
/// non-empty child amount times the number of children. Empty (and negative) children
/// are skipped, as upstream's loop skips them, so the ring with one empty tank still
/// names an amount - [`can_work`] is what refuses that ring.
#[must_use]
pub fn virtual_amount(amounts: &[i32; SANGUINARY_TANKS]) -> i32 {
    amounts
        .iter()
        .copied()
        .filter(|amount| *amount > 0)
        .min()
        .map_or(0, |min| min.saturating_mul(SANGUINARY_TANKS as i32))
}

/// Whether the machine may work at all: every one of the eight positions holds a
/// blood tank (`getVirtualTankChildren` returns `null` when any is invalid).
#[must_use]
pub fn can_work(valid: &[bool; SANGUINARY_TANKS]) -> bool {
    valid.iter().all(|valid| *valid)
}

/// The share of a drain of `max` each of the eight children takes. Upstream's
/// `VirtualTank.drain` is `max / tanks + (i <= max % tanks ? 1 : 0)`, which gives the +1
/// to the first child even when the remainder is zero: a 60,000 mB request drained
/// 60,001 mB (and its `== maxDrain` early return could never fire). The port spreads
/// exactly (`i < remainder`), so the shares always sum to `max`.
#[must_use]
pub fn drain_shares(max: i32) -> [i32; SANGUINARY_TANKS] {
    let max = max.max(0);
    let tanks = SANGUINARY_TANKS as i32;
    let share = max / tanks;
    let remainder = max % tanks;
    let mut shares = [share; SANGUINARY_TANKS];
    for (index, slot) in shares.iter_mut().enumerate() {
        if (index as i32) < remainder {
            *slot += 1;
        }
    }
    shares
}

/// The blood one operation costs: `cooldownTime x baseUsage`, at least 1
/// (`AccumulateItemTickAction.getUsage` and `getRequiredFluidAmount`'s `Math.max(1, …)`).
#[must_use]
pub fn blood_usage(cooldown: u32) -> i32 {
    i32::try_from(cooldown)
        .unwrap_or(i32::MAX)
        .saturating_mul(SANGUINARY_BASE_USAGE)
        .max(1)
}

/// One tick of the accumulate action (`TickComponent.tick` over
/// `AccumulateItemTickAction`): `progress` counts the ticks already done, a tick that
/// can run advances it, and the tick that reaches `duration` completes the operation
/// and resets. A tick that cannot run resets the progress (`resetTickWhenCantTick`).
#[must_use]
pub fn accumulate_tick(progress: u32, duration: u32, can_tick: bool) -> (u32, bool) {
    if !can_tick {
        return (0, false);
    }
    let next = progress.saturating_add(1);
    if next >= duration {
        (0, true)
    } else {
        (next, false)
    }
}

/// Whether the result slot takes the product: empty, or the same item with room for
/// its count (`AccumulateItemTickAction.canTick`'s precondition).
#[must_use]
pub fn result_fits(
    result_item: Option<&str>,
    result_count: u32,
    product_item: &str,
    product_count: u32,
    max_stack: u32,
) -> bool {
    match result_item {
        None => true,
        Some(item) => {
            item == product_item && result_count.saturating_add(product_count) <= max_stack
        }
    }
}

// ---------------------------------------------------------------------------
// Slice 30: the Spirit Furnace (`BlockSpiritFurnace`, `BlockEntitySpiritFurnace`)
// ---------------------------------------------------------------------------

/// `BlockSpiritFurnace`: the controller of the hollow-cube structure.
pub const SPIRIT_FURNACE: &str = "evilcraft:spirit_furnace";
/// `BlockBoxOfEternalClosure`: the spirit-filled item the furnace cooks.
pub const ETERNAL_CLOSURE: &str = "evilcraft:box_of_eternal_closure";
/// `BlockEntitySpiritFurnace.SLOT_CONTAINER`: the fluid-container slot.
pub const SPIRIT_CONTAINER_SLOT: usize = 0;
/// `BlockEntitySpiritFurnace.SLOT_BOX`: the spirit-filled box.
pub const SPIRIT_BOX_SLOT: usize = 1;
/// `BlockEntitySpiritFurnace.SLOTS_DROP[0]`: the first of the four drop slots.
pub const SPIRIT_DROP_SLOT: usize = 2;
/// `BlockEntitySpiritFurnace.SLOTS_DROP.len()`.
pub const SPIRIT_DROP_SLOTS: usize = 4;
/// `BlockEntitySpiritFurnace.SLOTS`: the two machine slots and the four drop slots.
pub const SPIRIT_SLOTS: usize = SPIRIT_DROP_SLOT + SPIRIT_DROP_SLOTS;
/// The machine's whole inventory: its own slots and `BlockEntityWorking.INVENTORY_SIZE_UPGRADES`.
pub const SPIRIT_INVENTORY: usize = SPIRIT_SLOTS + UPGRADE_SLOTS;
/// `BlockEntitySpiritFurnace.LIQUID_PER_SLOT`: ten buckets of blood.
pub const SPIRIT_TANK_CAPACITY: i32 = 10_000;
/// `BoxCookTickAction`'s `BlockSpiritFurnaceConfig.mBPerTick`.
pub const SPIRIT_MB_PER_TICK: i32 = 25;
/// `BoxCookTickAction`'s `BlockSpiritFurnaceConfig.requiredTicksPerHp`.
pub const SPIRIT_TICKS_PER_HP: i32 = 10;
/// `MinimumSizeValidator(new Vec3i(2, 2, 2))`: the least inner air edge, so the
/// smallest cube is 3×3×3.
pub const SPIRIT_MIN_INNER: i32 = 2;
/// The port's scan guard: the detector walks a row at most this far, so a mass of
/// bricks cannot cost an unbounded walk. Upstream's walk is unbounded; a cube
/// bigger than this is refused rather than accepted partly.
pub const SPIRIT_MAX_OUTER: i32 = 15;

/// What one cell of a candidate cube holds, as `CubeDetector` reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpiritCell {
    /// A Dark Blood Brick, the shell's ordinary block.
    Brick,
    /// The Spirit Furnace controller (at most one in the whole shell).
    Controller,
    /// Air: allowed inside the shell, nowhere on it.
    Air,
    /// Anything else.
    Other,
}

/// A formed Spirit Furnace cube: its minimum corner and its inner air size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpiritStructure {
    /// The cube's minimum corner (the cell the scan started from is somewhere on its shell).
    pub origin: [i32; 3],
    /// The inner air size: the distance between the shell's opposite faces per axis.
    pub size: [i32; 3],
}

impl SpiritStructure {
    /// The middle cell of the inner air, where the spirit is cooked (the centre of
    /// the air volume, on the floor of the middle row).
    #[must_use]
    pub fn center(self) -> [i32; 3] {
        [
            self.origin[0] + (self.size[0] + 1) / 2,
            self.origin[1] + (self.size[1] + 1) / 2,
            self.origin[2] + (self.size[2] + 1) / 2,
        ]
    }
}

/// The cell a block id is: the detector allows exactly the two shell blocks and
/// lets only air into the middle (`HollowCubeDetector`).
#[must_use]
pub fn spirit_cell(id: &str) -> SpiritCell {
    match id {
        SPIRIT_FURNACE => SpiritCell::Controller,
        DARK_BLOOD_BRICK => SpiritCell::Brick,
        "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air" => SpiritCell::Air,
        _ => SpiritCell::Other,
    }
}

/// Whether `pos` is on the shell of the cube `size` (its inner air size): a cell
/// with one coordinate at either end of an axis.
fn on_shell(pos: [i32; 3], size: [i32; 3]) -> bool {
    (0..3).any(|axis| pos[axis] == 0 || pos[axis] == size[axis])
}

/// The last cell of the row from `from` along `axis` in `direction` that is still
/// shell material, or `None` when the row runs past [`SPIRIT_MAX_OUTER`] cells.
fn spirit_border(
    from: [i32; 3],
    axis: usize,
    direction: i32,
    material: &impl Fn([i32; 3]) -> bool,
) -> Option<[i32; 3]> {
    let mut pos = from;
    let mut steps = 0;
    while material(pos) {
        steps += 1;
        if steps > SPIRIT_MAX_OUTER {
            return None;
        }
        pos[axis] += direction;
    }
    pos[axis] -= direction;
    Some(pos)
}

/// The inner air size of the hollow cube the controller at `controller` sits on,
/// as upstream's `HollowCubeDetector` reads it: walk from the controller to the
/// positive corner in z, y, x, then to the origin in x, y, z, then to the far
/// corner along each axis; every shell cell must be a Dark Blood Brick or the
/// controller (exactly one), every inner cell air, and the inner air at least
/// [`SPIRIT_MIN_INNER`] per axis.
///
/// The returned size is the distance between the cube's corners, which is the
/// inner air size (`CubeDetector.detect`: "a 1x1x1 structure will return a size
/// of 0 in each dimension").
#[must_use]
pub fn spirit_formed(
    controller: [i32; 3],
    cell: impl Fn([i32; 3]) -> SpiritCell,
) -> Option<SpiritStructure> {
    let material = |pos: [i32; 3]| matches!(cell(pos), SpiritCell::Brick | SpiritCell::Controller);
    if !material(controller) {
        return None;
    }
    let mut corner = controller;
    for axis in [2, 1, 0] {
        corner = spirit_border(corner, axis, 1, &material)?;
    }
    let mut origin = corner;
    for axis in [0, 1, 2] {
        origin = spirit_border(origin, axis, -1, &material)?;
    }
    let mut size = [0; 3];
    for (axis, edge) in size.iter_mut().enumerate() {
        let far = spirit_border(origin, axis, 1, &material)?;
        *edge = far[axis] - origin[axis];
    }
    let mut controllers = 0;
    for x in 0..=size[0] {
        for y in 0..=size[1] {
            for z in 0..=size[2] {
                let pos = [origin[0] + x, origin[1] + y, origin[2] + z];
                let edge = on_shell([x, y, z], size);
                match (edge, cell(pos)) {
                    (true, SpiritCell::Brick) => {}
                    (true, SpiritCell::Controller) => controllers += 1,
                    (true, _) => return None,
                    (false, SpiritCell::Air) => {}
                    (false, _) => return None,
                }
            }
        }
    }
    if size.iter().any(|edge| *edge < SPIRIT_MIN_INNER) {
        return None;
    }
    (controllers == 1).then_some(SpiritStructure { origin, size })
}

/// `BlockEntitySpiritFurnace.getInnerSize`: the stored (inner) size less one per
/// axis. Upstream's subtraction is one short of the air volume; it is kept
/// because the mod's own gametests assert it (a zombie needs a 4×4×4 cube).
#[must_use]
pub fn spirit_inner_size(size: [i32; 3]) -> [i32; 3] {
    [size[0] - 1, size[1] - 1, size[2] - 1]
}

/// `BlockEntitySpiritFurnace.isSizeValidForEntity`: the inner size holds the
/// entity's whole-block size on every axis.
#[must_use]
pub fn spirit_fits(inner: [i32; 3], entity: [i32; 3]) -> bool {
    inner[0] >= entity[0] && inner[1] >= entity[1] && inner[2] >= entity[2]
}

/// `EntityHelpers.getEntitySize`: the block size of an entity's bounding box
/// span, `ceil` per axis, with the z axis as wide as the x axis.
#[must_use]
pub fn entity_size(span: [f64; 3]) -> [i32; 3] {
    let x = span[0].ceil().max(0.0) as i32;
    let y = span[1].ceil().max(0.0) as i32;
    [x, y, x]
}

/// `BoxCookTickAction.getRequiredTicks`: `(health + armor) x requiredTicksPerHp`,
/// truncated to whole ticks.
#[must_use]
pub fn spirit_required_ticks(health: f32, armor: f32) -> u32 {
    ((health.max(0.0) + armor.max(0.0)) * SPIRIT_TICKS_PER_HP as f32) as u32
}

/// The blood one cook cycle spends: one tick's `mBPerTick` per required tick.
#[must_use]
pub fn spirit_cycle_cost(ticks: u32) -> i32 {
    i32::try_from(ticks)
        .unwrap_or(i32::MAX)
        .saturating_mul(SPIRIT_MB_PER_TICK)
}

/// The loot table a spirit's drops are rolled from: vanilla's
/// `entities/<path>` convention (`LivingEntity.getLootTable`), in the spirit's
/// own namespace. The pin exposes no getter for the entity's table, so the
/// convention is the whole rule.
#[must_use]
pub fn spirit_loot_table(entity: &str) -> String {
    match entity.split_once(':') {
        Some((namespace, path)) => format!("{namespace}:entities/{path}"),
        None => format!("minecraft:entities/{entity}"),
    }
}

/// One tick of the box-cook clock (`TickComponent` over `BoxCookTickAction`):
/// `progress` counts the ticks already done. A tick that can run advances it and
/// reports the cycle complete at the duration; the caller resets it once the
/// drops were placed. A tick that cannot run keeps the progress (this ticker is
/// built with `resetTickWhenCantTick = false`); an empty box resets it in the
/// caller.
#[must_use]
pub fn spirit_cook(progress: u32, duration: u32, can_tick: bool) -> (u32, bool) {
    if !can_tick {
        return (progress, false);
    }
    if duration == 0 {
        return (0, true);
    }
    let next = progress.saturating_add(1).min(duration);
    (next, next >= duration)
}

/// Whether one drop can join a drop slot: empty, or the same item with room for
/// its count (`BlockEntitySpiritFurnace.onItemDrop`).
#[must_use]
pub fn drop_fits(
    held_item: Option<&str>,
    held_count: u32,
    drop_item: &str,
    drop_count: u32,
    max_stack: u32,
) -> bool {
    match held_item {
        None => true,
        Some(item) => item == drop_item && held_count.saturating_add(drop_count) <= max_stack,
    }
}

// ---------------------------------------------------------------------------
// Slice 31: the Spirit Reanimator (`BlockSpiritReanimator`,
// `BlockEntitySpiritReanimator`, `ReanimateTickAction`)
// ---------------------------------------------------------------------------

/// `BlockSpiritReanimator`: the machine that reanimates a boxed spirit into an egg.
pub const REANIMATOR: &str = "evilcraft:spirit_reanimator";
/// This port's one spawn egg: `SpawnEggItem.byId(type)` has no pin counterpart, so
/// one item carries the spirit type in `minecraft:entity_data` (the component
/// `SpawnEggItem.getType` reads).
pub const SPIRIT_EGG: &str = "evilcraft:spirit_spawn_egg";
/// `BlockEntitySpiritReanimator.SLOT_CONTAINER`: the fluid-container slot.
pub const REANIMATOR_CONTAINER_SLOT: usize = 0;
/// `BlockEntitySpiritReanimator.SLOT_BOX`: the spirit-filled box.
pub const REANIMATOR_BOX_SLOT: usize = 1;
/// `BlockEntitySpiritReanimator.SLOT_EGG`: the vanilla egg a reanimation consumes.
pub const REANIMATOR_EGG_SLOT: usize = 2;
/// `BlockEntitySpiritReanimator.SLOTS_OUTPUT`: the produced spawn egg.
pub const REANIMATOR_OUTPUT_SLOT: usize = 3;
/// `BlockEntitySpiritReanimator.SLOTS`: the four machine slots.
pub const REANIMATOR_SLOTS: usize = 4;
/// The machine's whole inventory: its four slots and `BlockEntityWorking.INVENTORY_SIZE_UPGRADES`.
pub const REANIMATOR_INVENTORY: usize = REANIMATOR_SLOTS + UPGRADE_SLOTS;
/// `BlockEntitySpiritReanimator.LIQUID_PER_SLOT`: ten buckets of blood.
pub const REANIMATOR_TANK: i32 = 10 * BUCKET;
/// `BlockSpiritReanimatorConfig.mBPerTick`.
pub const REANIMATOR_MB_PER_TICK: i32 = 5;
/// `BlockSpiritReanimatorConfig.requiredTicks`: the reanimation clock.
pub const REANIMATOR_TICKS: u32 = 500;
/// `Items.EGG`: the only item the egg slot takes (`SlotSingleItem`).
pub const REANIMATOR_EGG: &str = "minecraft:egg";

/// The blood one reanimation spends: `MathHelpers.factorToBursts(5.0, tick)`
/// pays its ceiling every tick (`value >= 1`), so 500 ticks cost 2,500 mB.
#[must_use]
pub fn reanimation_cost(ticks: u32) -> i32 {
    i32::try_from(ticks)
        .unwrap_or(i32::MAX)
        .saturating_mul(REANIMATOR_MB_PER_TICK)
}

/// One tick of the reanimator's clock (`TickComponent` over `ReanimateTickAction`):
/// `progress` counts the ticks already done. A tick that can run advances it and
/// reports the reanimation at [`REANIMATOR_TICKS`]; the caller places the egg and
/// resets it. A tick that cannot run keeps the progress (this ticker is built with
/// `resetTickWhenCantTick = false`); an empty box resets it in the caller.
#[must_use]
pub fn reanimate(progress: u32, can_tick: bool) -> (u32, bool) {
    if !can_tick {
        return (progress, false);
    }
    let next = progress.saturating_add(1).min(REANIMATOR_TICKS);
    (next, next >= REANIMATOR_TICKS)
}

/// `ReanimateTickAction.canTick`: a box with a spirit, an egg in its slot, an
/// output slot that takes the egg, and a tank that pays one tick.
#[must_use]
pub fn can_reanimate(tank: i32, egg: bool, spirit: Option<&str>, output_fits: bool) -> bool {
    spirit.is_some() && egg && output_fits && tank >= REANIMATOR_MB_PER_TICK
}

/// Whether the produced egg joins the output slot. Upstream compares the
/// spawn-egg item and the stack limit (`SpawnEggItem.byId(type) == output`); this
/// port has one egg item for every spirit, so the contained entity must match too
/// or a zombie egg would merge into a chicken stack and lose its type.
#[must_use]
pub fn egg_fits(held: Option<(&str, u32, Option<&str>)>, spirit: &str, max_stack: u32) -> bool {
    match held {
        None => true,
        Some((item, count, entity)) => {
            item == SPIRIT_EGG && entity == Some(spirit) && count < max_stack
        }
    }
}

// ---------------------------------------------------------------------------
// Slice 32 (0.2.32): the Vengeance Spirit and the Box of Eternal Closure
// ---------------------------------------------------------------------------

/// `EntityVengeanceSpirit`: the spirit entity, declared as a general entity.
pub const VENGEANCE_SPIRIT: &str = "evilcraft:vengeance_spirit";
/// `BlockBoxOfEternalClosure`: the box that captures a frozen spirit.
pub const ETERNAL_BOX: &str = "evilcraft:box_of_eternal_closure";
/// `BlockEntityBoxOfEternalClosure.TARGET_RADIUS`: the box's search reach, in blocks.
pub const SPIRIT_SEARCH_RADIUS: i32 = 10;
/// `BlockEntityBoxOfEternalClosure.ABSORB_RADIUS`: what the spirit's box grows by before
/// the box's shape is tested against it.
pub const SPIRIT_ABSORB_RADIUS: f64 = 0.5;
/// `EntityVengeanceSpirit.REMAININGLIFE_MIN` / `REMAININGLIFE_MAX`: a fresh spirit's life.
pub const SPIRIT_REMAINING_MIN: i32 = 250;
/// The longest a fresh spirit lives, in ticks.
pub const SPIRIT_REMAINING_MAX: i32 = 1_000;
/// This port's spawn default: the middle of upstream's span, so a scenario is repeatable.
pub const SPIRIT_REMAINING: i32 = (SPIRIT_REMAINING_MIN + SPIRIT_REMAINING_MAX) / 2;
/// How far one box tick draws a spirit toward the box, in blocks. Upstream changes the
/// spirit's delta movement; a general entity has no movement of its own at this pin, so
/// the port teleports it this step instead (a recorded deviation).
pub const SPIRIT_PULL_STEP: f64 = 0.25;

/// One tick of a spirit's life (`EntityVengeanceSpirit.aiStep`): a frozen spirit spends
/// one tick of its frost and keeps its life; otherwise its remaining life falls by one.
/// The third value says whether it is removed (its life reached zero).
#[must_use]
pub fn spirit_tick(frozen: i32, remaining: i32) -> (i32, i32, bool) {
    if frozen > 0 {
        (frozen - 1, remaining, false)
    } else {
        let next = remaining - 1;
        (0, next, next <= 0)
    }
}

/// `BlockEntityBoxOfEternalClosure.findNextEntity`: the box takes only a spirit that is
/// frozen (a vengeance focus froze it) and no swarm.
#[must_use]
pub fn box_takes(frozen: i32, swarm: bool) -> bool {
    frozen > 0 && !swarm
}

/// `BlockEntityBoxOfEternalClosure.pullEntity`'s absorb test: the spirit's bounding box
/// (min corner, max corner), grown by [`SPIRIT_ABSORB_RADIUS`] on every side, intersects
/// the box block's unit cube at `pos`.
#[must_use]
pub fn box_absorbs(bounding_box: [[f64; 3]; 2], pos: [i32; 3]) -> bool {
    (0..3).all(|axis| {
        let min = bounding_box[0][axis] - SPIRIT_ABSORB_RADIUS;
        let max = bounding_box[1][axis] + SPIRIT_ABSORB_RADIUS;
        let low = f64::from(pos[axis]);
        min <= low + 1.0 && max >= low
    })
}

/// Whether `point` lies in the search cube of `center` and half-size `reach` (upstream's
/// `AABB.inflate(area)` around the box, whose faces are inclusive).
#[must_use]
pub fn within_reach(point: [f64; 3], center: [f64; 3], reach: f64) -> bool {
    (0..3).all(|axis| (point[axis] - center[axis]).abs() <= reach)
}

/// One step of the box's pull: from `from` toward `to`, at most [`SPIRIT_PULL_STEP`]
/// blocks, never past the target.
#[must_use]
pub fn pull_step(from: [f64; 3], to: [f64; 3]) -> [f64; 3] {
    let delta = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
    let distance = (delta[0] * delta[0] + delta[1] * delta[1] + delta[2] * delta[2]).sqrt();
    if distance == 0.0 || distance <= SPIRIT_PULL_STEP {
        return to;
    }
    let scale = SPIRIT_PULL_STEP / distance;
    [
        from[0] + delta[0] * scale,
        from[1] + delta[1] * scale,
        from[2] + delta[2] * scale,
    ]
}

// ---------------------------------------------------------------------------
// Slice 33 (0.2.33): the box's chest shape, facing and drawn spirit
// ---------------------------------------------------------------------------

/// A contained spirit's model: the entity layer baked for it and the sprite its faces
/// read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoxDisplay {
    /// The vanilla entity model layer (`minecraft:zombie#main`), as `bake_layer` names it.
    pub layer: &'static str,
    /// The entity-atlas sprite (`entity/zombie/zombie`).
    pub sprite: &'static str,
}

/// The models the box draws, one row per inner entity: the id, its vanilla layer and its
/// entity-atlas sprite. An inner entity not listed has no model to draw.
const BOX_DISPLAYS: &[(&str, &str, &str)] = &[
    (
        "minecraft:zombie",
        "minecraft:zombie#main",
        "entity/zombie/zombie",
    ),
    (
        "minecraft:chicken",
        "minecraft:chicken#main",
        "entity/chicken",
    ),
    ("minecraft:cow", "minecraft:cow#main", "entity/cow/cow"),
    ("minecraft:pig", "minecraft:pig#main", "entity/pig/pig"),
    (
        "minecraft:sheep",
        "minecraft:sheep#main",
        "entity/sheep/sheep",
    ),
    (
        "minecraft:skeleton",
        "minecraft:skeleton#main",
        "entity/skeleton/skeleton",
    ),
    (
        "minecraft:creeper",
        "minecraft:creeper#main",
        "entity/creeper/creeper",
    ),
    (
        "minecraft:spider",
        "minecraft:spider#main",
        "entity/spider/spider",
    ),
];

/// `BlockBoxOfEternalClosure.getStateForPlacement`: the horizontal facing vanilla gives
/// a placer's yaw (`Direction.fromYRot`: south at 0 degrees, turning clockwise).
#[must_use]
pub fn horizontal_facing(yaw: f32) -> &'static str {
    // `Direction.fromYRot`: the quarter nearest the yaw, then south, west, north, east.
    let quarter = (yaw / 90.0 + 0.5).floor() as i32;
    match quarter.rem_euclid(4) {
        0 => "south",
        1 => "west",
        2 => "north",
        _ => "east",
    }
}

/// The model the box draws for the contained spirit `inner` (its inner entity id), or
/// `None` when the game has no model for it.
#[must_use]
pub fn box_display(inner: &str) -> Option<BoxDisplay> {
    BOX_DISPLAYS
        .iter()
        .find(|(id, _, _)| *id == inner)
        .map(|&(_, layer, sprite)| BoxDisplay { layer, sprite })
}

/// The number of spirit models the box's renderer submits for `inner`: one when
/// [`box_display`] has one, none otherwise.
#[must_use]
pub fn box_draw_count(inner: &str) -> u32 {
    u32::from(box_display(inner).is_some())
}

/// The y rotation of the drawn spirit for the box's `facing`, in degrees
/// (`RenderBlockEntityBoxOfEternalClosure`: east 0, south -90, west 180, north 90).
#[must_use]
pub fn display_rotation(facing: &str) -> f32 {
    match facing {
        "south" => -90.0,
        "north" => 90.0,
        "west" => 180.0,
        _ => 0.0,
    }
}

/// The id as the readout prints it: vanilla's namespace dropped, a mod's kept.
#[must_use]
pub fn short_id(id: &str) -> &str {
    id.strip_prefix("minecraft:").unwrap_or(id)
}

// ---------------------------------------------------------------------------
// Slice 34 (0.2.34): the box's lid
// ---------------------------------------------------------------------------

/// `BlockEntityBoxOfEternalClosure.START_LID_ANGLE`: the lid's fully open angle, in degrees.
pub const BOX_LID_OPEN_ANGLE: f32 = 65.0;
/// `BlockEntityBoxOfEternalClosure.LID_STEP`: the degrees one tick adds or removes while the
/// lid is opening or closing (six ticks from end to end).
pub const BOX_LID_STEP: f32 = 11.5;

/// The lid's state: upstream's `BlockEntityBoxOfEternalClosure.State` without the initial
/// `UNKNOWN` (the saved data names the end it is moving to, the angle where it is).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoxLid {
    /// Fully open (`lidAngle >= START_LID_ANGLE`).
    Open,
    /// Moving open.
    Opening,
    /// Moving closed.
    Closing,
    /// Fully closed (`lidAngle <= 0`).
    Closed,
}

/// The lid a box starts with or reads from its save (`initializeState` +
/// `initializeLidAngle`): a box holding a spirit is closed at 0 degrees, an empty one open at
/// [`BOX_LID_OPEN_ANGLE`]. The first value is the end it moves to (true = open).
#[must_use]
pub fn box_lid_initial(has_spirit: bool) -> (bool, f32) {
    if has_spirit {
        (false, 0.0)
    } else {
        (true, BOX_LID_OPEN_ANGLE)
    }
}

/// The lid's state for the end it moves to (`open`) and where it is (`angle`).
#[must_use]
pub fn box_lid_state(open: bool, angle: f32) -> BoxLid {
    if open {
        if angle >= BOX_LID_OPEN_ANGLE {
            BoxLid::Open
        } else {
            BoxLid::Opening
        }
    } else if angle <= 0.0 {
        BoxLid::Closed
    } else {
        BoxLid::Closing
    }
}

/// One tick of the lid (`updateLidAngle`): an opening or closing lid moves one
/// [`BOX_LID_STEP`] and settles at the end it reaches; a settled lid does not move.
#[must_use]
pub fn box_lid_tick(state: BoxLid, angle: f32) -> (BoxLid, f32) {
    let angle = match state {
        BoxLid::Opening => (angle + BOX_LID_STEP).min(BOX_LID_OPEN_ANGLE),
        BoxLid::Closing => (angle - BOX_LID_STEP).max(0.0),
        BoxLid::Open | BoxLid::Closed => angle.clamp(0.0, BOX_LID_OPEN_ANGLE),
    };
    let state = if angle <= 0.0 {
        BoxLid::Closed
    } else if angle >= BOX_LID_OPEN_ANGLE {
        BoxLid::Open
    } else {
        state
    };
    (state, angle)
}

/// `BlockBoxOfEternalClosure.useWithoutItem`: an empty-hand click opens a closed box, and
/// does nothing to any other state.
#[must_use]
pub fn box_lid_opens_on_click(state: BoxLid) -> bool {
    state == BoxLid::Closed
}

/// The lid's fraction of its open angle: 0 closed, 1 open - what the readout prints and the
/// renderer turns by. A reading outside the range clamps.
#[must_use]
pub fn box_lid_fraction(angle: f32) -> f32 {
    (angle / BOX_LID_OPEN_ANGLE).clamp(0.0, 1.0)
}

/// The readout's lid text: the fraction with the whole ends bare (`0`, `1`) and two decimals
/// between them (`0.35`).
#[must_use]
pub fn box_lid_text(angle: f32) -> String {
    let text = format!("{:.2}", box_lid_fraction(angle));
    let trimmed = text.trim_end_matches('0');
    trimmed.trim_end_matches('.').to_owned()
}

/// The y rotation of the drawn lid, in degrees: the blockstate's own rotation for the box's
/// `facing` (east 0, south 90, west 180, north 270), so the lid lines up with the box model.
#[must_use]
pub fn box_lid_rotation(facing: &str) -> f32 {
    match facing {
        "south" => 90.0,
        "west" => 180.0,
        "north" => 270.0,
        _ => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_zombies_twenty_hp_is_one_hundred_to_seven_hundred_ninety_nine_mb() {
        assert_eq!(kill_span(20.0), 700);
        assert_eq!(blood_from_kill(20.0, 0), 100);
        assert_eq!(blood_from_kill(20.0, 699), 799);
    }

    #[test]
    fn a_cows_ten_hp_is_fifty_to_three_hundred_ninety_nine_mb() {
        assert_eq!(blood_from_kill(10.0, 0), 50);
        assert_eq!(blood_from_kill(10.0, 349), 399);
    }

    #[test]
    fn every_roll_of_a_kill_stays_inside_the_multipliers() {
        for roll in 0..2_000 {
            let blood = blood_from_kill(20.0, roll);
            assert!(
                (100..=799).contains(&blood),
                "roll {roll} gave {blood} mB, outside 100..=799"
            );
        }
    }

    #[test]
    fn one_damage_point_costs_five_mb_and_leaves_the_tank_short() {
        assert_eq!(repair(10, 5), Some((9, 0)));
        assert_eq!(repair(1, 1_000), Some((0, 995)));
    }

    #[test]
    fn a_tank_under_five_mb_repairs_nothing() {
        assert_eq!(repair(10, 4), None);
        assert_eq!(repair(10, 0), None);
    }

    #[test]
    fn an_undamaged_item_is_never_repaired() {
        assert_eq!(repair(0, 1_000), None);
        assert_eq!(repair(-1, 1_000), None);
    }

    #[test]
    fn a_repair_is_due_every_second_tick() {
        assert!(repair_due(0));
        assert!(!repair_due(1));
        assert!(repair_due(2));
        assert!(!repair_due(3));
        assert!(repair_due(4));
    }

    #[test]
    fn a_chipped_anvil_becomes_an_anvil_for_one_hundred_twenty_five_mb() {
        assert_eq!(anvil_step(CHIPPED_ANVIL, ANVIL_MB), Some((ANVIL, 0)));
        assert_eq!(anvil_step(CHIPPED_ANVIL, ANVIL_MB - 1), None);
    }

    #[test]
    fn a_damaged_anvil_becomes_a_chipped_one() {
        assert_eq!(anvil_step(DAMAGED_ANVIL, 130), Some((CHIPPED_ANVIL, 5)));
    }

    #[test]
    fn a_sound_anvil_or_an_ordinary_item_has_no_step() {
        assert_eq!(anvil_step(ANVIL, 1_000), None);
        assert_eq!(anvil_step("minecraft:stone", 1_000), None);
    }

    #[test]
    fn a_stick_is_never_taken_for_repair() {
        assert!(!can_hold("minecraft:stick", 3));
    }

    #[test]
    fn a_damaged_tool_and_a_broken_anvil_are_taken() {
        assert!(can_hold("minecraft:diamond_pickaxe", 3));
        assert!(can_hold(CHIPPED_ANVIL, 0));
        assert!(can_hold(DAMAGED_ANVIL, 0));
        assert!(!can_hold("minecraft:diamond_pickaxe", 0));
        assert!(!can_hold("minecraft:stone", 0));
    }

    #[test]
    fn the_tank_holds_ten_buckets_of_blood() {
        assert_eq!(TANK_CAPACITY, 10 * BUCKET);
        assert_eq!(drain_container(9_000, 5_000), (TANK_CAPACITY, 4_000));
    }

    #[test]
    fn a_full_tank_keeps_what_the_container_holds() {
        assert_eq!(drain_container(TANK_CAPACITY, 500), (TANK_CAPACITY, 500));
        assert_eq!(drain_container(TANK_CAPACITY, 0), (TANK_CAPACITY, 0));
    }

    #[test]
    fn an_extractor_takes_the_whole_kill_when_it_fits() {
        assert_eq!(fill_extractor(0, 700), (700, 0));
        assert_eq!(fill_extractor(100, 0), (100, 0));
    }

    #[test]
    fn an_extractor_keeps_the_blood_that_does_not_fit() {
        assert_eq!(fill_extractor(4_800, 700), (EXTRACTOR_CAPACITY, 500));
        assert_eq!(
            fill_extractor(EXTRACTOR_CAPACITY, 700),
            (EXTRACTOR_CAPACITY, 700)
        );
    }

    #[test]
    fn the_slot_layout_matches_upstream() {
        assert_eq!((CHEST_SLOTS, CONTAINER_SLOT, SLOT_COUNT), (10, 10, 11));
    }

    // -----------------------------------------------------------------------
    // Slice 3: the tank on the broken machine's own item
    // -----------------------------------------------------------------------

    #[test]
    fn a_broken_machine_carries_its_tank_and_an_empty_one_carries_nothing() {
        assert_eq!(carried_tank(6_500), Some(6_500));
        assert_eq!(carried_tank(TANK_CAPACITY), Some(TANK_CAPACITY));
        assert_eq!(carried_tank(0), None, "an empty tank travels on no item");
        assert_eq!(carried_tank(-40), None, "a negative amount is not a tank");
    }

    #[test]
    fn a_carried_tank_comes_back_whole() {
        for amount in [1, 3_500, TANK_CAPACITY] {
            let carried = carried_tank(amount).expect("a filled tank travels");
            assert_eq!(
                restored_tank(carried),
                amount,
                "{amount} mB did not survive"
            );
        }
    }

    #[test]
    fn a_doctored_tank_is_clamped_to_the_capacity_when_it_is_placed() {
        assert_eq!(restored_tank(20_000), TANK_CAPACITY);
        assert_eq!(restored_tank(TANK_CAPACITY + 1), TANK_CAPACITY);
        assert_eq!(restored_tank(-1), 0);
        assert_eq!(restored_tank(0), 0);
        assert_eq!(restored_tank(6_500), 6_500);
    }

    // -----------------------------------------------------------------------
    // Slice 4: a projectile kill fills the extractor (`living_drops`)
    // -----------------------------------------------------------------------

    #[test]
    fn a_players_word_or_arrow_kill_fills_the_extractor() {
        // The death is credited to the player who swung or fired.
        assert!(Credit::Player.fills());
    }

    #[test]
    fn a_mobs_arrow_kills_but_fills_nothing() {
        // The same shape with the credit on a skeleton: a death, not the player's.
        assert!(!Credit::Nobody.fills());
    }

    #[test]
    fn the_environment_and_kill_command_fill_nothing() {
        // A fall, lava, the void, `/kill`: the source names no causing entity.
        assert!(!Credit::Nobody.fills());
    }

    // -----------------------------------------------------------------------
    // Slice 5: the Blood Stain, and the extractor's crouching click
    // -----------------------------------------------------------------------

    #[test]
    fn a_crouching_click_moves_only_the_room_the_extractor_has() {
        let draw = stain_draw(3_500, 4_000);
        assert_eq!(draw.moved, 1_000, "the extractor had room for 1,000 mB");
        assert_eq!(draw.stain, 2_500, "the stain keeps the rest");
        assert_eq!(draw.extractor, EXTRACTOR_CAPACITY);
        assert!(!draw.drains_the_stain());
    }

    #[test]
    fn a_stain_with_less_than_the_room_empties_into_the_extractor() {
        let draw = stain_draw(1_000, 0);
        assert_eq!((draw.moved, draw.stain, draw.extractor), (1_000, 0, 1_000));
        assert!(draw.drains_the_stain(), "an emptied stain is removed");
    }

    #[test]
    fn a_full_extractor_takes_nothing_and_leaves_the_stain_alone() {
        let draw = stain_draw(3_500, EXTRACTOR_CAPACITY);
        assert_eq!(draw.moved, 0);
        assert_eq!(draw.stain, 3_500);
        assert_eq!(draw.extractor, EXTRACTOR_CAPACITY);
        assert!(!draw.drains_the_stain());
    }

    #[test]
    fn a_stain_never_holds_more_than_five_buckets() {
        assert_eq!(STAIN_TANK, 5 * BUCKET);
        assert_eq!(STAIN, "evilcraft:blood_stain");
        let draw = stain_draw(9_000, 0);
        assert_eq!(
            (draw.moved, draw.stain, draw.extractor),
            (STAIN_TANK, 0, STAIN_TANK),
            "a doctored stain gives at most its own tank"
        );
    }

    // -----------------------------------------------------------------------
    // Slice 6: a fall death leaves a Blood Stain
    // -----------------------------------------------------------------------

    #[test]
    fn a_twenty_hp_zombies_fall_leaves_four_hundred_mb_in_its_own_cell() {
        // Upstream's `bloodMBPerHP = 20` times the mob's max health, in the cell it died in:
        // a stain rests *on* the floor, so the blood is the mob's own block position.
        assert_eq!(stain_blood(20.0), 400);
        assert_eq!(stain_blood(10.0), 200);
        assert_eq!(
            fall_stain([10, 101, 20], 20.0, None, Cell::Free),
            Some(FallStain {
                cell: [10, 101, 20],
                place: true,
                tank: 400,
            })
        );
    }

    #[test]
    fn a_second_fall_tops_the_stain_it_lands_on_up_instead_of_placing_another() {
        // The mob's own cell already holds the first death's stain (`Cell::Stain`): the
        // second death adds to it in place, and no block is placed.
        assert_eq!(
            fall_stain([10, 101, 20], 20.0, None, Cell::Stain(400)),
            Some(FallStain {
                cell: [10, 101, 20],
                place: false,
                tank: 800,
            })
        );
    }

    #[test]
    fn a_fall_one_cell_above_a_stain_tops_that_stain_up() {
        // Upstream reads the block *below* the mob first; a stain there takes the blood.
        assert_eq!(
            fall_stain([10, 101, 20], 20.0, Some(400), Cell::Free),
            Some(FallStain {
                cell: [10, 100, 20],
                place: false,
                tank: 800,
            })
        );
        // The mob's own cell does not matter when the stain below takes it.
        assert_eq!(
            fall_stain([10, 101, 20], 20.0, Some(400), Cell::Taken).map(|landing| landing.tank),
            Some(800)
        );
    }

    #[test]
    fn a_fall_never_fills_a_stain_past_its_five_buckets() {
        // Eight buckets of blood from one death, and a stain that already holds 4,800 mB.
        assert_eq!(
            stain_blood(400.0),
            STAIN_TANK,
            "an 8,000 mB fall fits 5,000"
        );
        assert_eq!(
            fall_stain([10, 101, 20], 20.0, None, Cell::Stain(4_800)).map(|landing| landing.tank),
            Some(STAIN_TANK)
        );
    }

    #[test]
    fn a_fall_with_no_cell_to_stain_leaves_the_level_alone() {
        // No stain below, and the mob's own cell holds neither air nor a stain: nothing is
        // written (a mob that dies inside a block leaves no stain).
        assert_eq!(fall_stain([10, 101, 20], 20.0, None, Cell::Taken), None);
        // A death with no health to give is not blood either.
        assert_eq!(stain_blood(0.0), 0);
        assert_eq!(stain_blood(-5.0), 0);
        assert_eq!(fall_stain([10, 101, 20], 0.0, None, Cell::Free), None);
    }

    // -----------------------------------------------------------------------
    // Slice 7: the Colossal Blood Chest's structure
    // -----------------------------------------------------------------------

    /// A 3×3×3 cube at `anchor`: 25 reinforced planks, air in the middle, `controller` a chest.
    fn cube(
        anchor: [i32; 3],
        controller: [i32; 3],
    ) -> std::collections::BTreeMap<[i32; 3], &'static str> {
        let mut cells = std::collections::BTreeMap::new();
        for x in 0..COLOSSAL_SIZE {
            for y in 0..COLOSSAL_SIZE {
                for z in 0..COLOSSAL_SIZE {
                    cells.insert(
                        [anchor[0] + x, anchor[1] + y, anchor[2] + z],
                        REINFORCED_PLANKS,
                    );
                }
            }
        }
        cells.insert(
            [anchor[0] + 1, anchor[1] + 1, anchor[2] + 1],
            "minecraft:air",
        );
        cells.insert(controller, COLOSSAL);
        cells
    }

    /// The cube's cells as a reader; anything the map does not hold is stone, as the world
    /// outside a structure is.
    fn reader<'a>(
        cells: &'a std::collections::BTreeMap<[i32; 3], &'static str>,
    ) -> impl Fn([i32; 3]) -> Shell + 'a {
        move |pos| structure_cell(cells.get(&pos).copied().unwrap_or("minecraft:stone"))
    }

    /// One tick of the machine's repair loop over the repair slots, when it is formed:
    /// `(damage, tank)` after `ticks` ticks.
    fn repair_ticks(formed: bool, mut damage: i32, mut tank: i32, ticks: u32) -> (i32, i32) {
        for tick in 0..ticks {
            if formed
                && repair_due(tick)
                && let Some((left, tank_left)) = repair(damage, tank)
            {
                damage = left;
                tank = tank_left;
            }
        }
        (damage, tank)
    }

    #[test]
    fn the_structure_is_a_three_cube_with_one_air_cell() {
        assert_eq!(COLOSSAL_SIZE, 3);
        assert_eq!(COLOSSAL_SHELL, 26);
        assert_eq!(
            COLOSSAL_SHELL as i32,
            COLOSSAL_SIZE * COLOSSAL_SIZE * COLOSSAL_SIZE - 1
        );
        assert_eq!(COLOSSAL, "evilcraft:colossal_blood_chest");
        assert_eq!(REINFORCED_PLANKS, "evilcraft:reinforced_undead_planks");
    }

    #[test]
    fn every_shell_cell_of_the_cube_can_be_the_controller() {
        let anchor = [10, 101, -20];
        for x in 0..COLOSSAL_SIZE {
            for y in 0..COLOSSAL_SIZE {
                for z in 0..COLOSSAL_SIZE {
                    if (x, y, z) == (1, 1, 1) {
                        continue;
                    }
                    let controller = [anchor[0] + x, anchor[1] + y, anchor[2] + z];
                    let cells = cube(anchor, controller);
                    assert_eq!(
                        colossal_formed(controller, reader(&cells)),
                        Some(anchor),
                        "a chest at {controller:?} is a shell cell of the cube"
                    );
                }
            }
        }
    }

    #[test]
    fn a_missing_shell_block_breaks_the_structure() {
        let anchor = [10, 101, -20];
        let controller = [10, 101, -20];
        let mut cells = cube(anchor, controller);
        // One plank of the shell removed: the counterfactual the in-game leg performs.
        for corner in [[10, 103, -20], [11, 101, -18]] {
            let removed = cells.remove(&corner).expect("the shell held the plank");
            assert_eq!(
                colossal_formed(controller, reader(&cells)),
                None,
                "the shell is open at {corner:?}"
            );
            cells.insert(corner, removed);
            assert_eq!(
                colossal_formed(controller, reader(&cells)),
                Some(anchor),
                "putting the plank back at {corner:?} forms the cube again"
            );
        }
    }

    #[test]
    fn a_filled_middle_breaks_the_structure() {
        let anchor = [10, 101, -20];
        let controller = [10, 101, -20];
        let mut cells = cube(anchor, controller);
        cells.insert([11, 102, -19], REINFORCED_PLANKS);
        assert_eq!(
            colossal_formed(controller, reader(&cells)),
            None,
            "the hollow cube's middle is not hollow"
        );
    }

    #[test]
    fn a_second_colossal_chest_breaks_the_structure() {
        // `ExactBlockCountValidator(1)`: exactly one colossal chest in the cube.
        let anchor = [10, 101, -20];
        let controller = [10, 101, -20];
        let mut cells = cube(anchor, controller);
        cells.insert([12, 103, -18], COLOSSAL);
        assert_eq!(colossal_formed(controller, reader(&cells)), None);
    }

    #[test]
    fn a_chest_in_the_middle_is_no_structure() {
        // The middle cell must be air: a controller there is not a shell cell at all.
        let anchor = [10, 101, -20];
        let middle = [11, 102, -19];
        let cells = cube(anchor, middle);
        assert_eq!(colossal_formed(middle, reader(&cells)), None);
    }

    #[test]
    fn a_lone_chest_and_a_wall_of_planks_do_not_form() {
        // A fresh controller in the world: its shell is air, so nothing forms.
        let mut lone = std::collections::BTreeMap::new();
        lone.insert([10, 101, -20], COLOSSAL);
        assert_eq!(colossal_formed([10, 101, -20], reader(&lone)), None);
        // A solid 5×3×3 mass of planks with a chest in it: the candidate cube's middle is
        // planks, not air, so the detector refuses it.
        let mut wall = std::collections::BTreeMap::new();
        for x in 0..5 {
            for y in 0..3 {
                for z in 0..3 {
                    wall.insert([10 + x, 101 + y, -20 + z], REINFORCED_PLANKS);
                }
            }
        }
        wall.insert([12, 101, -20], COLOSSAL);
        assert_eq!(colossal_formed([12, 101, -20], reader(&wall)), None);
    }

    #[test]
    fn a_cube_that_is_not_exactly_three_wide_does_not_form() {
        // A valid cube with one more plank layer beside it: the corner walk stops at the
        // outer shell, whose middle is planks, so the exact-size rule refuses it.
        let anchor = [10, 101, -20];
        let controller = [10, 101, -20];
        let mut cells = cube(anchor, controller);
        for y in 0..3 {
            for z in 0..3 {
                cells.insert([9, 101 + y, -20 + z], REINFORCED_PLANKS);
            }
        }
        assert_eq!(colossal_formed(controller, reader(&cells)), None);
    }

    #[test]
    fn the_machine_has_forty_five_repair_slots_one_container_and_four_upgrades() {
        assert_eq!(COLOSSAL_SLOTS, 45);
        assert_eq!(COLOSSAL_CONTAINER_SLOT, 45);
        assert_eq!(COLOSSAL_SLOT_COUNT, 46);
        assert_eq!(COLOSSAL_INVENTORY, 50);
        assert_eq!(TANK_CAPACITY, 10 * BUCKET);
    }

    #[test]
    fn a_formed_colossal_repairs_one_point_every_two_ticks_for_five_mb() {
        // The brief's own assertion, as the machine's loop: 250 damage, 1,000 mB, 40 ticks.
        assert_eq!(
            repair_ticks(true, 250, 1_000, 40),
            (230, 900),
            "20 points in 40 ticks at 5 mB a point"
        );
        // And it keeps going until the tank is empty: 1,000 mB is 200 points, 400 ticks.
        assert_eq!(repair_ticks(true, 250, 1_000, 400), (50, 0));
    }

    #[test]
    fn an_unformed_colossal_repairs_nothing() {
        // The same tank, the same pickaxe, the same 40 ticks: a shell that is not whole
        // leaves the item and the blood alone (`BulkRepairItemTickAction.canTick` asks
        // `canWork()` first).
        assert_eq!(repair_ticks(false, 250, 1_000, 40), (250, 1_000));
        // And a formed one with less than one point's blood stops exactly where a point
        // no longer fits, which is the plain chest's own `repair` rule.
        assert_eq!(repair_ticks(true, 250, 4, 40), (250, 4));
    }

    // -----------------------------------------------------------------------
    // Slice 2: the Blood Infuser
    // -----------------------------------------------------------------------

    /// The recipes this port carries, decoded from the files it ships.
    fn carried() -> Vec<Infusion> {
        crate::infuser::CARRIED
            .iter()
            .map(|(name, json)| {
                crate::infuser::decode_infusion(name, json).expect("a carried recipe decodes")
            })
            .collect()
    }

    #[test]
    fn a_bone_becomes_a_blaze_rod_for_two_and_a_half_thousand_mb() {
        let recipes = carried();
        let bone = infusion_for(&recipes, "minecraft:bone", 3).expect("a bone is infused");
        assert_eq!(bone.output, "minecraft:blaze_rod");
        assert_eq!(bone.output_count, 1);
        assert_eq!(bone.blood, 2_500);
        assert_eq!(bone.ticks, 500);
    }

    #[test]
    fn a_rotten_flesh_makes_eight_spider_eyes() {
        let recipes = carried();
        let eyes = infusion_for(&recipes, "minecraft:rotten_flesh", 3).expect("rotten flesh");
        // Two jar files infuse rotten flesh at the same 375 mB: this one, tier 2, makes
        // eight spider eyes, and `minecraft_leather.json`, tier 1, would make leather.
        // Upstream's `getRecipe` takes the highest tier, so it can never pick the
        // leather one (an upstream defect, recorded in `notes.md`); the port does not
        // carry dead data, and this asserts the winner is the eye recipe.
        assert_eq!(
            (eyes.output.as_str(), eyes.output_count, eyes.blood),
            ("minecraft:spider_eye", 8, 375)
        );
        assert!(
            recipes
                .iter()
                .all(|recipe| recipe.output != "minecraft:leather"),
            "the jar's shadowed leather recipe is carried"
        );
    }

    #[test]
    fn an_unknown_item_has_no_infusion() {
        let recipes = carried();
        assert!(infusion_for(&recipes, "minecraft:diamond", 3).is_none());
    }

    #[test]
    fn a_tier_three_recipe_needs_a_tier_three_machine() {
        let recipes = carried();
        // Upstream's convenience recipes declare the tier of the machine they need.
        assert!(infusion_for(&recipes, "minecraft:bone", 2).is_none());
        assert!(infusion_for(&recipes, "minecraft:bone", 3).is_some());
        assert!(infusion_for(&recipes, "minecraft:dirt", 0).is_none());
        assert!(infusion_for(&recipes, "minecraft:dirt", 1).is_some());
    }

    #[test]
    fn the_infusion_completes_on_its_duration_tick() {
        let bone = infusion_for(&carried(), "minecraft:bone", 3)
            .cloned()
            .expect("a bone is infused");
        assert_eq!(infuse_tick(0, &bone, 10_000), Some((1, false)));
        assert_eq!(infuse_tick(498, &bone, 10_000), Some((499, false)));
        assert_eq!(infuse_tick(499, &bone, 10_000), Some((0, true)));
    }

    #[test]
    fn a_tank_that_cannot_pay_its_blood_stalls_the_infusion() {
        let bone = infusion_for(&carried(), "minecraft:bone", 3)
            .cloned()
            .expect("a bone is infused");
        assert_eq!(infuse_tick(10, &bone, 2_499), None);
        assert_eq!(infuse_tick(10, &bone, 2_500), Some((11, false)));
    }

    #[test]
    fn every_carried_recipe_fits_its_tank_and_names_a_tier() {
        let recipes = carried();
        assert_eq!(recipes.len(), crate::infuser::CARRIED.len());
        for recipe in &recipes {
            assert!(
                recipe.blood > 0 && recipe.blood <= INFUSER_TANK,
                "{} costs {} mB of a {INFUSER_TANK} mB tank",
                recipe.id,
                recipe.blood
            );
            assert!(recipe.ticks > 0, "{} takes no time", recipe.id);
            // Tier 0 is legal: the jar's `base/undead_sapling.json` omits `tier`, which
            // `RecipeSerializerBloodInfuser` reads as 0, so a machine with no promise runs it.
            assert!(
                (0..=3).contains(&recipe.tier),
                "{} names tier {}",
                recipe.id,
                recipe.tier
            );
            assert_ne!(
                recipe.input, recipe.output,
                "{} infuses into itself",
                recipe.id
            );
        }
    }

    #[test]
    fn a_tier_promise_is_the_machines_tier() {
        assert_eq!(machine_tier([]), 0);
        assert_eq!(machine_tier(["minecraft:stone"]), 0);
        assert_eq!(machine_tier(["evilcraft:promise_tier_1"]), 1);
        assert_eq!(machine_tier(["evilcraft:promise_tier_3"]), 3);
        assert_eq!(
            machine_tier(["evilcraft:promise_tier_2", "evilcraft:promise_tier_3"]),
            3
        );
        assert_eq!((INFUSER_SLOTS, UPGRADE_SLOTS), (7, 4));
    }

    // -----------------------------------------------------------------------
    // Slice 8: the Dark Tank
    // -----------------------------------------------------------------------

    #[test]
    fn a_dark_tank_holds_sixteen_buckets() {
        // `BlockEntityDarkTank.BASE_CAPACITY = 16000`, twice the machines' ten buckets.
        assert_eq!(DARK_TANK_CAPACITY, 16_000);
        assert_eq!(DARK_TANK, "evilcraft:dark_tank");
        assert_eq!(DARK_TANK_CAPACITY, 2 * TANK_CAPACITY - 4_000);
    }

    #[test]
    fn a_filled_extractor_empties_into_a_dark_tank() {
        let fill = tank_fill(0, EXTRACTOR_CAPACITY);
        assert_eq!(
            (fill.moved, fill.tank, fill.extractor),
            (EXTRACTOR_CAPACITY, EXTRACTOR_CAPACITY, 0),
            "a 5,000 mB extractor fits a fresh 16,000 mB tank whole"
        );
    }

    #[test]
    fn a_dark_tank_takes_only_its_room_and_the_extractor_keeps_the_rest() {
        let fill = tank_fill(14_000, 5_000);
        assert_eq!(fill.moved, 2_000, "the tank had room for 2,000 mB");
        assert_eq!(fill.tank, DARK_TANK_CAPACITY);
        assert_eq!(
            fill.extractor, 3_000,
            "the extractor keeps what did not fit"
        );
    }

    #[test]
    fn a_full_dark_tank_or_an_empty_extractor_moves_nothing() {
        let full = tank_fill(DARK_TANK_CAPACITY, EXTRACTOR_CAPACITY);
        assert_eq!(
            (full.moved, full.tank, full.extractor),
            (0, DARK_TANK_CAPACITY, EXTRACTOR_CAPACITY)
        );
        let empty = tank_fill(1_000, 0);
        assert_eq!((empty.moved, empty.tank, empty.extractor), (0, 1_000, 0));
    }

    #[test]
    fn a_doctored_dark_tank_is_read_at_its_own_capacity() {
        // A saved amount above its capacity (a `/give`d payload) is the capacity, and a
        // click can add nothing to a tank that is already full.
        let fill = tank_fill(20_000, 5_000);
        assert_eq!((fill.moved, fill.tank), (0, DARK_TANK_CAPACITY));
    }

    #[test]
    fn a_dark_tank_payload_carries_sixteen_buckets_and_comes_back_clamped() {
        assert_eq!(carried_tank_with(12_000, DARK_TANK_CAPACITY), Some(12_000));
        assert_eq!(
            carried_tank_with(20_000, DARK_TANK_CAPACITY),
            Some(DARK_TANK_CAPACITY)
        );
        assert_eq!(carried_tank_with(0, DARK_TANK_CAPACITY), None);
        assert_eq!(
            restored_tank_with(20_000, DARK_TANK_CAPACITY),
            DARK_TANK_CAPACITY
        );
        assert_eq!(restored_tank_with(12_000, DARK_TANK_CAPACITY), 12_000);
        // The ten-bucket machines keep their own clamp.
        assert_eq!(carried_tank(20_000), Some(TANK_CAPACITY));
    }

    // -----------------------------------------------------------------------
    // Slice 9: the Purifier's curse action, and the Blook
    // -----------------------------------------------------------------------

    /// One stack's enchantments, as the component states them: `(id, level)` in file order.
    fn levels(entries: &[(&str, u32)]) -> Vec<(String, u32)> {
        entries
            .iter()
            .map(|(id, level)| ((*id).to_owned(), *level))
            .collect()
    }

    #[test]
    fn a_book_becomes_a_blook_for_five_hundred_mb() {
        // `data/evilcraft/recipe/blood_infuser/base/blook.json`, the jar's own file: an
        // `evilcraft:blood_infuser` recipe of tier 1 that costs 500 mB over 500 ticks.
        let recipes = carried();
        let blook = infusion_for(&recipes, "minecraft:book", 1).expect("a book is infused");
        assert_eq!(blook.output, BLOOK);
        assert_eq!(blook.output_count, 1);
        assert_eq!((blook.blood, blook.ticks, blook.tier), (500, 500, 1));
        // And a tier-1 machine is the least that runs it, as the file's tier says.
        assert_eq!(infusion_for(&recipes, "minecraft:book", 0), None);
    }

    // -----------------------------------------------------------------------
    // Slice 15: the two undead-tree `base/` infusions
    // -----------------------------------------------------------------------

    #[test]
    fn the_infuser_carries_twenty_six_recipes() {
        // The ten `convenience/` files, `base/blook`, the two undead-tree `base/` files
        // (0.2.16), the three waxed-coal/potash convenience files (0.2.17), the three
        // files carried in 0.2.18 (`base/corrupted_tear`, `base/bloody_cobblestone`,
        // `core/promise_acceptor_iron`), `base/dark_power_gem` (0.2.20), the four
        // `core/bowl_of_promises_tier0..3` files (0.2.21), `base/dark_power_gem_block`
        // (0.2.22) and `base/dark_blood_brick` (0.2.23).
        // `recipes_of_type` must hand the game all twenty-six, not just the decoded ones.
        assert_eq!(crate::infuser::CARRIED.len(), 26);
        assert_eq!(crate::infuser::CARRIED.len(), crate::infuser::CARRIED_COUNT);
        assert_eq!(carried().len(), 26);
    }

    // -----------------------------------------------------------------------
    // Slice 16: the fermented-spider-eye `convenience/` infusion
    // -----------------------------------------------------------------------

    // -----------------------------------------------------------------------
    // Slice 17: the two waxed-coal `convenience/` infusions
    // -----------------------------------------------------------------------

    #[test]
    fn a_coal_tag_becomes_a_blood_waxed_coal_at_tier_one() {
        // `convenience/evilcraft_blood_waxed_coal.json`, the jar's own file: **any** item of
        // the `minecraft:coals` tag becomes one blood-waxed coal for 375 mB in 100 ticks at
        // tier 1. The input is a tag, not an item, so the decoder must keep the tag and the
        // match must accept a member of it — and refuse a non-member.
        let recipes = carried();
        let waxed = recipes
            .iter()
            .find(|recipe| recipe.output == "evilcraft:blood_waxed_coal")
            .expect("the waxed-coal file is carried");
        assert_eq!(waxed.input_tag.as_deref(), Some("minecraft:coals"));
        assert_eq!((waxed.blood, waxed.ticks, waxed.tier), (375, 100, 1));
        // The tag's membership is the game's answer, so the test supplies it: a coal is a
        // `#minecraft:coals` member, a stick is not. The unit test proves the **rule** — a
        // tag-keyed file accepts a member and refuses a non-member — while the in-game phase
        // proves the game really lists a coal under that tag.
        assert!(waxed.accepts("minecraft:coal", Some(true)));
        assert!(
            !waxed.accepts("minecraft:stick", Some(false)),
            "a non-member of the tag is refused"
        );
        assert!(
            !waxed.accepts("minecraft:coal", Some(false)),
            "a tag-keyed file does not fall back to a name match"
        );
        assert!(
            !waxed.accepts("minecraft:coal", None),
            "an unavailable tag table accepts nothing rather than guessing"
        );
        // Tier 1 is the promise gate: a machine with no promise refuses it. The lookup is
        // given the game's answer for the tag this file names, as the tick gives it — so the
        // answer is membership **of the item**, not of the tag.
        let in_coals = |tag: &str, item: &str| -> Option<bool> {
            Some(tag == "minecraft:coals" && item == "minecraft:coal")
        };
        assert_eq!(
            infusion_for_where(&recipes, "minecraft:coal", 0, &in_coals),
            None
        );
        let coal =
            infusion_for_where(&recipes, "minecraft:coal", 1, &in_coals).expect("coal at tier 1");
        assert_eq!(coal.output, "evilcraft:blood_waxed_coal");
        // A stick is not a member, so the file does not match it at any tier.
        assert_eq!(
            infusion_for_where(&recipes, "minecraft:stick", 3, &in_coals),
            None
        );
    }

    #[test]
    fn a_coal_block_becomes_a_waxed_coal_block_for_three_thousand_three_hundred_seventy_five_mb() {
        // `convenience/evilcraft_blood_waxed_coal_block.json`: 3,375 mB over 900 ticks at
        // tier 1 — exactly nine times the single coal's 375, as the jar's own block recipe
        // is nine coals.
        let recipes = carried();
        let block = infusion_for(&recipes, "minecraft:coal_block", 1)
            .expect("a coal block is infused at tier 1");
        assert_eq!(block.output, "evilcraft:blood_waxed_coal_block");
        assert_eq!((block.blood, block.ticks, block.tier), (3_375, 900, 1));
    }

    #[test]
    fn a_bone_meal_becomes_blood_potash_at_tier_one() {
        // `convenience/evilcraft_blood_potash.json`: 800 mB over 50 ticks at tier 1.
        let recipes = carried();
        assert_eq!(infusion_for(&recipes, "minecraft:bone_meal", 0), None);
        let potash = infusion_for(&recipes, "minecraft:bone_meal", 1)
            .expect("bone meal is infused at tier 1");
        assert_eq!(potash.output, "evilcraft:blood_potash");
        assert_eq!(potash.output_count, 1);
        assert_eq!((potash.blood, potash.ticks, potash.tier), (800, 50, 1));
    }

    // -----------------------------------------------------------------------
    // Slice 18 (0.2.18): the three remaining vanilla-input `base/`/`core/` files whose
    // output this package can register by template (the slice-17 precedent)
    // -----------------------------------------------------------------------

    #[test]
    fn a_ghast_tear_becomes_a_corrupted_tear_at_tier_three() {
        // `base/corrupted_tear.json`: 10,000 mB over 500 ticks at tier 3 — exactly a
        // full tank, so it fits `every_carried_recipe_fits_its_tank_and_names_a_tier`.
        let recipes = carried();
        assert_eq!(infusion_for(&recipes, "minecraft:ghast_tear", 2), None);
        let tear = infusion_for(&recipes, "minecraft:ghast_tear", 3)
            .expect("a ghast tear is infused at tier 3");
        assert_eq!(tear.output, "evilcraft:corrupted_tear");
        assert_eq!(tear.output_count, 1);
        assert_eq!((tear.blood, tear.ticks, tear.tier), (10_000, 500, 3));
    }

    #[test]
    fn a_mossy_cobblestone_becomes_bloody_cobblestone_at_tier_zero() {
        // `base/bloody_cobblestone.json`: 500 mB over 250 ticks, no `tier` field, so the
        // decoder's default tier 0 applies — a promise-less machine runs it.
        let recipes = carried();
        let bloody = infusion_for(&recipes, "minecraft:mossy_cobblestone", 0)
            .expect("a mossy cobblestone is infused at tier 0");
        assert_eq!(bloody.output, "evilcraft:bloody_cobblestone");
        assert_eq!(bloody.output_count, 1);
        assert_eq!((bloody.blood, bloody.ticks, bloody.tier), (500, 250, 0));
    }

    #[test]
    fn an_iron_block_becomes_a_promise_acceptor_iron_at_tier_zero() {
        // `core/promise_acceptor_iron.json`: 10,000 mB over 500 ticks at tier 0. The gold
        // (40,000 mB) and diamond (160,000 mB) files stay uncarried: neither fits the
        // 10,000 mB tank. The iron acceptor is an ingredient item upstream, not a block.
        let recipes = carried();
        let acceptor = infusion_for(&recipes, "minecraft:iron_block", 0)
            .expect("an iron block is infused at tier 0");
        assert_eq!(acceptor.output, "evilcraft:promise_acceptor_iron");
        assert_eq!(acceptor.output_count, 1);
        assert_eq!(
            (acceptor.blood, acceptor.ticks, acceptor.tier),
            (10_000, 500, 0)
        );
    }

    // -----------------------------------------------------------------------
    // Slice 19 (0.2.19): the dark-ore family the worldgen root hangs off
    // -----------------------------------------------------------------------

    #[test]
    fn the_dark_ore_family_is_carried() {
        // `data/evilcraft/worldgen/feature/ore_dark.json` places `evilcraft:dark_ore` and
        // `evilcraft:dark_ore_deepslate`; their loot tables drop `evilcraft:dark_gem`
        // (and, under Fortune, `evilcraft:dark_gem_crushed`). All four ids must be items
        // this package registers, or the carried-id gate refuses any recipe naming them.
        for id in [
            "evilcraft:dark_ore",
            "evilcraft:dark_ore_deepslate",
            "evilcraft:dark_gem",
            "evilcraft:dark_gem_crushed",
        ] {
            assert!(
                CARRIED_ITEMS.contains(&id),
                "{id} is registered by this package"
            );
        }
    }

    #[test]
    fn a_spider_eye_becomes_a_fermented_spider_eye_at_tier_two() {
        // `convenience/minecraft_fermented_spider_eye.json`, the jar's own file: a spider eye
        // becomes one fermented spider eye for 1,500 mB in 500 ticks at tier 2. Both ids are
        // vanilla, so this is the cheapest remaining file that passes the carried-id gate.
        let recipes = carried();
        assert_eq!(infusion_for(&recipes, "minecraft:spider_eye", 0), None);
        assert_eq!(infusion_for(&recipes, "minecraft:spider_eye", 1), None);
        let eye = infusion_for(&recipes, "minecraft:spider_eye", 2)
            .expect("a spider eye is infused at tier 2");
        assert_eq!(eye.output, "minecraft:fermented_spider_eye");
        assert_eq!(eye.output_count, 1);
        assert_eq!((eye.blood, eye.ticks, eye.tier), (1_500, 500, 2));
    }

    #[test]
    fn a_dead_bush_becomes_an_undead_sapling_at_tier_zero() {
        // `data/evilcraft/recipe/blood_infuser/base/undead_sapling.json`, the jar's own file:
        // 800 mB over 200 ticks, and *no* `tier` field — upstream reads that as tier 0.
        let recipes = carried();
        let sapling = infusion_for(&recipes, "minecraft:dead_bush", 0)
            .expect("a dead bush is infused at tier 0");
        assert_eq!(sapling.output, "evilcraft:undead_sapling");
        assert_eq!(sapling.output_count, 1);
        assert_eq!((sapling.blood, sapling.ticks, sapling.tier), (800, 200, 0));
    }

    #[test]
    fn undead_planks_become_reinforced_planks_at_tier_two() {
        // `data/evilcraft/recipe/blood_infuser/base/reinforced_undead_planks.json`: 1,000 mB
        // over 250 ticks at tier 2, so a machine with no promise must refuse it.
        let recipes = carried();
        assert_eq!(infusion_for(&recipes, "evilcraft:undead_planks", 0), None);
        assert_eq!(infusion_for(&recipes, "evilcraft:undead_planks", 1), None);
        let planks = infusion_for(&recipes, "evilcraft:undead_planks", 2)
            .expect("undead planks are infused at tier 2");
        assert_eq!(planks.output, "evilcraft:reinforced_undead_planks");
        assert_eq!(planks.output_count, 1);
        assert_eq!((planks.blood, planks.ticks, planks.tier), (1_000, 250, 2));
    }

    #[test]
    fn every_carried_recipe_names_items_this_package_or_the_game_has() {
        // The infuser's files are data: a recipe naming an id nobody registers is dead data
        // (the jar's own 40 include exactly that class of defect). Every input and product
        // is vanilla's or one of this package's own items.
        let recipes = carried();
        assert!(!recipes.is_empty());
        for recipe in &recipes {
            // A tag-keyed file names a tag instead of an item: its membership is the game's
            // to answer, so the gate checks that the tag is a namespaced id and lets the
            // in-game phase prove a member resolves (`a_coal_tag_becomes_…` proves the rule).
            if let Some(tag) = &recipe.input_tag {
                assert!(
                    tag.contains(':'),
                    "{} names tag {tag}, which is not a namespaced id",
                    recipe.id
                );
                assert!(
                    tag.starts_with("minecraft:") || tag.starts_with("c:"),
                    "{} names tag {tag}, which neither the game nor this package defines",
                    recipe.id
                );
            } else {
                let id = &recipe.input;
                assert!(
                    id.starts_with("minecraft:") || CARRIED_ITEMS.contains(&id.as_str()),
                    "{} names {id}, which neither the game nor this package registers",
                    recipe.id
                );
            }
            let id = &recipe.output;
            assert!(
                id.starts_with("minecraft:") || CARRIED_ITEMS.contains(&id.as_str()),
                "{} names {id}, which neither the game nor this package registers",
                recipe.id
            );
        }
        // The blook is one of the ids the test above relies on.
        assert!(CARRIED_ITEMS.contains(&BLOOK));
    }

    #[test]
    fn a_curse_takes_sixty_ticks_and_one_bucket_of_blood() {
        // `ToolBadEnchantPurifyAction.PURIFY_DURATION` = 60; the ticker adds one before the
        // action runs, so the sixtieth tick is the one that finishes it.
        assert_eq!(purify_tick(0, 1, PURIFIER_TANK), Some((1, false)));
        assert_eq!(purify_tick(58, 1, PURIFIER_TANK), Some((59, false)));
        assert_eq!(purify_tick(59, 1, PURIFIER_TANK), Some((0, true)));
        assert_eq!(PURIFY_DURATION, 60);
    }

    #[test]
    fn a_clean_stack_or_a_tank_under_one_bucket_never_works() {
        // `canWork`: `!getPurifyItem().isEmpty() && getBucketsFloored() > 0` and a curse.
        assert_eq!(
            purify_tick(10, 0, PURIFIER_TANK),
            None,
            "no curse to remove"
        );
        assert_eq!(
            purify_tick(10, 1, BUCKET - 1),
            None,
            "a tank under one bucket cannot pay"
        );
        assert_eq!(purify_tick(10, 1, BUCKET), Some((11, false)));
    }

    #[test]
    fn a_finished_purify_strips_one_level_of_every_curse_and_keeps_the_rest() {
        // A level-1 curse is gone; every other enchantment is untouched, and one bucket a
        // curse is spent.
        let (kept, curses) = purified(&levels(&[
            ("minecraft:vanishing_curse", 1),
            ("minecraft:sharpness", 3),
        ]));
        assert_eq!(kept, levels(&[("minecraft:sharpness", 3)]));
        assert_eq!(curses, 1);
        // A level-2 curse loses one level and stays, as `setEnchantmentLevel(level - 1)` says.
        let (kept, curses) = purified(&levels(&[("minecraft:binding_curse", 2)]));
        assert_eq!(kept, levels(&[("minecraft:binding_curse", 1)]));
        assert_eq!(curses, 1);
        // Two curses cost two buckets in the one tick, as upstream's iteration does.
        let (kept, curses) = purified(&levels(&[
            ("minecraft:binding_curse", 1),
            ("minecraft:vanishing_curse", 1),
            ("minecraft:mending", 1),
        ]));
        assert_eq!(kept, levels(&[("minecraft:mending", 1)]));
        assert_eq!(curses, 2);
        // And a stack with no curse is written back unchanged.
        let plain = levels(&[("minecraft:sharpness", 2)]);
        assert_eq!(purified(&plain), (plain.clone(), 0));
    }

    #[test]
    fn a_vengeance_pickaxes_curse_is_immune_to_the_purifier() {
        // `ToolBadEnchantPurifyAction.canWork` and `.work` both guard every curse with
        // `!(purifyItem.getItem() instanceof ItemVengeancePickaxe)`: a cursed Vengeance Pickaxe
        // is refused, so the clock resets and not one bucket of blood is spent.
        let cursed = levels(&[("minecraft:vanishing_curse", 1)]);
        assert_eq!(purifiable_curses(VENGEANCE_PICKAXE, &cursed), 0);
        assert_eq!(
            purified_for(VENGEANCE_PICKAXE, &cursed),
            (cursed.clone(), 0),
            "the pickaxe keeps its curse and the tank is untouched"
        );
        // The same rule must also refuse a level-2 curse (the action strips one level).
        let deeper = levels(&[("minecraft:binding_curse", 2)]);
        assert_eq!(purifiable_curses(VENGEANCE_PICKAXE, &deeper), 0);
        assert_eq!(purified_for(VENGEANCE_PICKAXE, &deeper), (deeper, 0));
    }

    #[test]
    fn the_immunity_is_only_for_the_vengeance_pickaxe() {
        // The differential: an ordinary pickaxe with the same curse is purified as slice 9
        // proved in game (one level gone, one bucket spent). The immunity is an item check,
        // not a change to what counts as a curse.
        let cursed = levels(&[("minecraft:vanishing_curse", 1)]);
        assert_eq!(purifiable_curses("minecraft:diamond_pickaxe", &cursed), 1);
        assert_eq!(
            purified_for("minecraft:diamond_pickaxe", &cursed),
            (Vec::new(), 1)
        );
        // Carrying the item means the id is one this package actually registers.
        assert!(CARRIED_ITEMS.contains(&VENGEANCE_PICKAXE));
    }

    #[test]
    fn only_vanillas_two_curses_are_curses() {
        assert!(is_curse("minecraft:binding_curse"));
        assert!(is_curse("minecraft:vanishing_curse"));
        assert!(!is_curse("minecraft:sharpness"));
        assert!(!is_curse("minecraft:fortune"));
        assert_eq!(CURSES.len(), 2);
    }

    #[test]
    fn the_purifier_has_two_slots_and_three_buckets() {
        // `BlockEntityPurifier.SLOTS` and `.MAX_BUCKETS`.
        assert_eq!((PURIFIER_SLOTS, PURIFIER_ADDITIONAL_SLOT), (2, 1));
        assert_eq!(PURIFIER_PURIFY_SLOT, 0);
        assert_eq!(PURIFIER_TANK, 3 * BUCKET);
        assert_eq!(PURIFIER, "evilcraft:purifier");
    }

    #[test]
    fn a_stack_of_broken_anvils_is_repaired_whole_for_one_hundred_twenty_five_mb_each() {
        // Review finding 1: `AnvilRepairAction` answers a fresh stack of **one** anvil, so the
        // port must not reproduce it — a stack of N becomes N of the next state, at 125 mB each.
        assert_eq!(
            anvil_stack_step(CHIPPED_ANVIL, 2, 2 * ANVIL_MB),
            Some((ANVIL, 0)),
            "two chipped anvils become two anvils for 250 mB"
        );
        assert_eq!(
            anvil_stack_step(DAMAGED_ANVIL, 3, 3 * ANVIL_MB + 5),
            Some((CHIPPED_ANVIL, 5)),
            "three damaged anvils become three chipped ones for 375 mB"
        );
        // A tank that cannot pay for **all** of them leaves the stack alone: no partial
        // replacement and no lost anvil.
        assert_eq!(
            anvil_stack_step(CHIPPED_ANVIL, 2, 2 * ANVIL_MB - 1),
            None,
            "249 mB cannot convert two anvils"
        );
        // One item is the upstream price, unchanged, and a whole or ordinary item has no step.
        assert_eq!(
            anvil_stack_step(CHIPPED_ANVIL, 1, ANVIL_MB),
            Some((ANVIL, 0))
        );
        assert_eq!(anvil_stack_step(ANVIL, 2, 1_000), None);
        assert_eq!(anvil_stack_step("minecraft:stone", 2, 1_000), None);
        // A zero count is no stack at all.
        assert_eq!(anvil_stack_step(CHIPPED_ANVIL, 0, 1_000), None);
    }

    #[test]
    fn a_legacy_stack_of_extractors_resolves_to_the_first_holding_all_the_blood() {
        // Review finding 2: the amount is stored once per stack, so resolving a stack of N
        // must give the whole amount to the first extractor and nothing to the rest.
        let amounts = legacy_extractors(2, 4_000).expect("a stack of two resolves");
        assert_eq!(
            amounts,
            vec![4_000, 0],
            "the first takes the stack's 4,000 mB"
        );
        assert_eq!(
            amounts.iter().sum::<i32>(),
            4_000,
            "the resolved stack holds exactly the blood it stored"
        );
        assert_eq!(
            legacy_extractors(3, 0),
            Some(vec![0, 0, 0]),
            "an empty stack of three resolves to three empty extractors"
        );
        // A stored amount above the item's own tank (a `/give`d payload) clamps on the item
        // that keeps it, exactly as `extractor_blood` reads it.
        assert_eq!(
            legacy_extractors(2, EXTRACTOR_CAPACITY + 500),
            Some(vec![EXTRACTOR_CAPACITY, 0])
        );
        // One extractor is already a container and resolves to nothing.
        assert_eq!(legacy_extractors(1, 4_000), None);
        assert_eq!(legacy_extractors(0, 4_000), None);
        // And no drain may treat a stack of more than one as a container.
        assert!(one_extractor(1));
        assert!(!one_extractor(2));
        assert!(!one_extractor(0));
    }

    #[test]
    fn a_full_tank_reads_fifteen_and_an_empty_one_reads_zero() {
        assert_eq!(comparator_strength(PURIFIER_TANK, PURIFIER_TANK), 15);
        assert_eq!(comparator_strength(0, PURIFIER_TANK), 0);
        assert_eq!(comparator_strength(6_000, TANK_CAPACITY), 9);
    }

    #[test]
    fn the_comparator_rounds_up_the_tank_fraction() {
        // `ceil(15 * amount / capacity)`: 2,000 of 3,000 is ceil(10.0) = 10, not 9; the 9 is
        // a 6,000/10,000 tank (asserted above). Every non-empty fraction rounds up.
        assert_eq!(comparator_strength(2_000, PURIFIER_TANK), 10);
        assert_eq!(comparator_strength(1_000, PURIFIER_TANK), 5);
        assert_eq!(comparator_strength(1, PURIFIER_TANK), 1);
        assert_eq!(comparator_strength(1_500, TANK_CAPACITY), 3);
        assert_eq!(comparator_strength(2_999, PURIFIER_TANK), 15);
    }

    #[test]
    fn a_doctored_tank_reading_is_clamped_into_zero_to_fifteen() {
        assert_eq!(comparator_strength(PURIFIER_TANK + 500, PURIFIER_TANK), 15);
        assert_eq!(comparator_strength(-1, PURIFIER_TANK), 0);
        assert_eq!(comparator_strength(5_000, 0), 0);
        assert_eq!(comparator_strength(5_000, -100), 0);
    }

    // ---- Slice 13: the Blood Chest's curse roll on a non-bulk damage repair ----

    #[test]
    fn a_roll_of_zero_is_the_only_one_in_ten_thousand_that_curses() {
        assert!(
            bad_enchant_roll(0),
            "upstream's nextInt(randomBadEnchantsChance) == 0"
        );
        for roll in 1..BAD_ENCHANT_CHANCE {
            assert!(!bad_enchant_roll(roll), "roll {roll} must not add a curse");
        }
    }

    #[test]
    fn the_roll_is_bounded_by_bad_enchant_chance() {
        // `nextInt(chance)` never returns `chance` or above; only rolls inside that
        // domain can be the winning roll 0.
        assert!(curse_roll_domain(0));
        assert!(curse_roll_domain(BAD_ENCHANT_CHANCE - 1));
        assert!(!curse_roll_domain(BAD_ENCHANT_CHANCE));
        assert!(!curse_roll_domain(BAD_ENCHANT_CHANCE + 1));
        assert!(!curse_roll_domain(u32::MAX));
        assert!(!bad_enchant_roll(BAD_ENCHANT_CHANCE));
        assert!(!bad_enchant_roll(u32::MAX));
    }

    #[test]
    fn the_rolled_curse_is_a_vanilla_curse_tag_entry_at_level_one() {
        assert_eq!(rolled_curse(0), Some("minecraft:binding_curse"));
        assert_eq!(rolled_curse(1), Some("minecraft:vanishing_curse"));
        assert_eq!(rolled_curse(2), None);
        assert_eq!(curse_level(0), 1);
        assert_eq!(curse_level(9_999), 1);
    }

    #[test]
    fn a_roll_of_zero_adds_the_curse_to_a_clean_stack() {
        let before = vec![("minecraft:sharpness".to_owned(), 3)];
        let after = add_curse(&before, "minecraft:vanishing_curse", 1);
        assert_eq!(
            after,
            vec![
                ("minecraft:sharpness".to_owned(), 3),
                ("minecraft:vanishing_curse".to_owned(), 1),
            ]
        );
        // `ItemStack.enchant` raises an existing curse, it does not duplicate it.
        assert_eq!(add_curse(&after, "minecraft:vanishing_curse", 1), after);
    }

    // ---- Slice 14: the undead wood set ----

    #[test]
    fn the_planks_recipe_yields_four_from_one_log() {
        assert_eq!(
            wood_recipe("undead_planks"),
            Some(("evilcraft:undead_planks", 4))
        );
        assert_eq!(
            wood_recipe_input("undead_planks"),
            Some("#evilcraft:undead_logs")
        );
        assert!(
            undead_logs_tag().contains(&"evilcraft:undead_log"),
            "the tag must resolve to the carried log"
        );
    }

    #[test]
    fn every_carried_wood_recipe_yields_its_jar_count() {
        for (file, id, count) in [
            ("undead_planks", "evilcraft:undead_planks", 4),
            ("undead_wood", "evilcraft:undead_wood", 3),
            ("undead_wood_stripped", "evilcraft:undead_wood_stripped", 3),
            ("undead_planks_stairs", "evilcraft:undead_planks_stairs", 4),
            ("undead_slab", "evilcraft:undead_slab", 6),
            ("undead_fence", "evilcraft:undead_fence", 3),
            ("undead_fence_gate", "evilcraft:undead_fence_gate", 1),
        ] {
            assert_eq!(wood_recipe(file), Some((id, count)), "{file}");
        }
    }

    #[test]
    fn the_undead_logs_tag_names_exactly_the_four_logs() {
        assert_eq!(
            undead_logs_tag(),
            &[
                "evilcraft:undead_log",
                "evilcraft:undead_wood",
                "evilcraft:undead_log_stripped",
                "evilcraft:undead_wood_stripped",
            ]
        );
    }

    #[test]
    fn the_wood_set_adds_eleven_ids_and_no_reinforced_planks_duplicate() {
        assert_eq!(carried_wood_ids().len(), 11);
        assert!(carried_wood_ids().contains(&"evilcraft:undead_log"));
        assert!(carried_wood_ids().contains(&"evilcraft:undead_sapling"));
        assert!(
            !carried_wood_ids().contains(&"evilcraft:reinforced_undead_planks"),
            "reinforced planks are already carried by slice 7"
        );
    }

    // -----------------------------------------------------------------------
    // Slice 20 (0.2.20): the dark-gem consumption chain - the dark_power_gem infusion
    // -----------------------------------------------------------------------

    #[test]
    fn a_dark_gem_becomes_a_dark_power_gem_for_two_hundred_and_fifty_mb() {
        // `base/dark_power_gem.json`: dark gem -> dark power gem for 250 mB over 200 ticks.
        // It has no `tier` field, which `RecipeSerializerBloodInfuser` reads as 0, so a
        // machine with no promise runs it (the undead sapling's rule).
        let recipes = carried();
        let gem = infusion_for(&recipes, "evilcraft:dark_gem", 0).expect("a dark gem is infused");
        assert_eq!(gem.output, "evilcraft:dark_power_gem");
        assert_eq!(gem.output_count, 1);
        assert_eq!((gem.blood, gem.ticks, gem.tier), (250, 200, 0));
    }

    // -----------------------------------------------------------------------
    // Slice 21 (0.2.21): the bowl chain - the four bowl_of_promises_tier infusions
    // -----------------------------------------------------------------------

    #[test]
    fn a_dusted_bowl_becomes_the_bowl_of_its_tier() {
        // `core/bowl_of_promises_tier0..3.json`: one input, four files, 5,000 mB over
        // 1,000 ticks each. Upstream's `getRecipe` takes the highest tier the machine can
        // run, so the same dusted bowl is a tier-0 bowl in a promise-less machine and a
        // tier-3 bowl once a Promise of Tenacity III tiers it.
        let recipes = carried();
        for (machine, output) in [
            (0, "evilcraft:bowl_of_promises_tier0"),
            (1, "evilcraft:bowl_of_promises_tier1"),
            (2, "evilcraft:bowl_of_promises_tier2"),
            (3, "evilcraft:bowl_of_promises_tier3"),
        ] {
            let bowl = infusion_for(&recipes, "evilcraft:bowl_of_promises_dusted", machine)
                .expect("a dusted bowl is infused");
            assert_eq!(bowl.output, output, "at tier {machine}");
            assert_eq!(bowl.output_count, 1);
            assert_eq!((bowl.blood, bowl.ticks), (5_000, 1_000));
        }
    }

    // -----------------------------------------------------------------------
    // Slice 22 (0.2.22): the dark-gem block pair - the two 9-to-1 storage blocks
    // -----------------------------------------------------------------------

    #[test]
    fn a_dark_block_packs_nine_gems_and_unpacks_to_nine() {
        // `crafting/dark_block.json` (3x3 of dark_gem -> one block) and
        // `crafting/dark_gem.json` (the block back into nine).
        assert_eq!(GEMS_PER_BLOCK, 9);
        assert_eq!(packed_block(DARK_GEM), Some(DARK_BLOCK));
        assert_eq!(unpacked_gem(DARK_BLOCK), Some(DARK_GEM));
    }

    #[test]
    fn the_power_gem_block_is_the_other_nine_to_one_pair() {
        assert_eq!(packed_block(DARK_POWER_GEM), Some(DARK_POWER_GEM_BLOCK));
        assert_eq!(unpacked_gem(DARK_POWER_GEM_BLOCK), Some(DARK_POWER_GEM));
        // A gem with no block, and a block that is not a storage block, answer nothing.
        assert_eq!(packed_block("minecraft:diamond"), None);
        assert_eq!(unpacked_gem("minecraft:diamond_block"), None);
    }

    #[test]
    fn the_block_pair_adds_two_ids_to_the_carried_items() {
        // The `base/dark_power_gem_block` infusion names both blocks, so the carried-id
        // gate (`every_carried_recipe_names_items_this_package_or_the_game_has`) needs
        // them declared.
        assert!(CARRIED_ITEMS.contains(&DARK_BLOCK));
        assert!(CARRIED_ITEMS.contains(&DARK_POWER_GEM_BLOCK));
    }

    #[test]
    fn a_dark_block_becomes_a_dark_power_gem_block_for_two_and_a_quarter_buckets() {
        // `base/dark_power_gem_block.json`: dark_block -> dark_power_gem_block for
        // 2,250 mB over 1,800 ticks. It has no `tier` field, so a promise-less machine
        // runs it.
        let recipes = carried();
        let block = infusion_for(&recipes, DARK_BLOCK, 0).expect("a dark block is infused");
        assert_eq!(block.output, DARK_POWER_GEM_BLOCK);
        assert_eq!(block.output_count, 1);
        assert_eq!((block.blood, block.ticks, block.tier), (2_250, 1_800, 0));
    }

    // -----------------------------------------------------------------------
    // Slice 23 (0.2.23): the dark brick set - the four bricks and their stairs
    // -----------------------------------------------------------------------

    #[test]
    fn a_dark_brick_makes_its_stairs_and_the_blood_brick_its_own() {
        // `crafting/dark_brick_stairs.json` (4) + `stonecutting/dark_brick_stairs.json` (1),
        // and the same pair for the infused brick.
        assert_eq!(stairs_for_brick(DARK_BRICK), Some(DARK_BRICK_STAIRS));
        assert_eq!(
            stairs_for_brick(DARK_BLOOD_BRICK),
            Some(DARK_BLOOD_BRICK_STAIRS)
        );
        // A brick with no carried stairs, and a stairs id, answer nothing.
        assert_eq!(stairs_for_brick("minecraft:stone_bricks"), None);
        assert_eq!(stairs_for_brick(DARK_BRICK_STAIRS), None);
    }

    #[test]
    fn the_brick_set_adds_four_ids_to_the_carried_items() {
        // `crafting/dark_brick.json` names dark_block, the infusion names the two blood
        // bricks and the stairs recipes name the two stairs, so the carried-id gate
        // (`every_carried_recipe_names_items_this_package_or_the_game_has`) needs all four.
        for id in [
            DARK_BRICK,
            DARK_BRICK_STAIRS,
            DARK_BLOOD_BRICK,
            DARK_BLOOD_BRICK_STAIRS,
        ] {
            assert!(CARRIED_ITEMS.contains(&id), "{id} is declared");
        }
    }

    #[test]
    fn a_dark_brick_becomes_a_dark_blood_brick_for_one_bucket_in_two_hundred_ticks() {
        // `base/dark_blood_brick.json`: dark_brick -> dark_blood_brick for 1,000 mB over
        // 250 ticks at tier 2.
        let recipes = carried();
        let brick = infusion_for(&recipes, DARK_BRICK, 2).expect("a dark brick is infused");
        assert_eq!(brick.output, DARK_BLOOD_BRICK);
        assert_eq!(brick.output_count, 1);
        assert_eq!((brick.blood, brick.ticks, brick.tier), (1_000, 250, 2));
        // The tier gate: a tier-1 machine is one short and runs nothing.
        assert_eq!(infusion_for(&recipes, DARK_BRICK, 1), None);
    }

    // -----------------------------------------------------------------------
    // Slice 24 (0.2.24): the Entangled Chalice
    // -----------------------------------------------------------------------

    /// The `_copy` pattern's cells, each with the ids it accepts: GTG / DCD / GGG.
    fn chalice_copy_pattern() -> Vec<Vec<Option<&'static [&'static str]>>> {
        let gold: &'static [&'static str] = &["minecraft:gold_ingot"];
        let gem: &'static [&'static str] = &["evilcraft:dark_gem"];
        let tear: &'static [&'static str] = &["evilcraft:corrupted_tear"];
        let chalice: &'static [&'static str] = &["evilcraft:entangled_chalice"];
        vec![
            vec![Some(gold), Some(tear), Some(gold)],
            vec![Some(gem), Some(chalice), Some(gem)],
            vec![Some(gold), Some(gold), Some(gold)],
        ]
    }

    /// A grid from rows of letters (`. ` is an empty cell), and its shape.
    fn chalice_grid(rows: &[&str]) -> (Vec<Option<&'static str>>, u32, u32) {
        let mut cells = Vec::new();
        for row in rows {
            for letter in row.chars() {
                cells.push(match letter {
                    'G' => Some("minecraft:gold_ingot"),
                    'T' => Some("evilcraft:corrupted_tear"),
                    'D' => Some("evilcraft:dark_gem"),
                    'C' => Some("evilcraft:entangled_chalice"),
                    _ => None,
                });
            }
        }
        (cells, rows[0].len() as u32, rows.len() as u32)
    }

    #[test]
    fn a_tank_id_names_three_words_and_a_non_number_names_itself() {
        let five = tank_name("5");
        assert_eq!(
            five.split(' ').count(),
            3,
            "the name is three words: {five}"
        );
        assert_ne!(tank_name("5"), tank_name("6"));
        assert_eq!(tank_name("creative"), "creative");
        // The arithmetic wraps as Java's int does: no id can panic.
        let big = tank_name("2147483647");
        assert_eq!(big.split(' ').count(), 3);
    }

    #[test]
    fn a_shaped_pattern_matches_only_its_own_arrangement() {
        let pattern = chalice_copy_pattern();
        let (cells, width, height) = chalice_grid(&["GTG", "DCD", "GGG"]);
        assert!(shaped_matches(&pattern, &cells, width, height));
        // A missing center chalice is not the pattern.
        let (wrong, width, height) = chalice_grid(&["GTG", "GDG", "GGG"]);
        assert!(!shaped_matches(&pattern, &wrong, width, height));
        // An EMPTY grid is not the pattern either (every pattern cell must be there):
        // this is what a take loop reads after the grid is consumed.
        let empty = vec![None; 9];
        assert!(!shaped_matches(&pattern, &empty, 3, 3));
        // One missing ingredient is not the pattern.
        let (mut short, width, height) = chalice_grid(&["GTG", "DCD", "GGG"]);
        short[0] = None;
        assert!(!shaped_matches(&pattern, &short, width, height));
        // A 2x2 pattern sits anywhere in a 3x3 grid, as vanilla's shaped recipes do ...
        let small: Vec<Vec<Option<&[&str]>>> = vec![
            vec![Some(&["a"][..]), Some(&["b"][..])],
            vec![Some(&["c"][..]), None],
        ];
        let corner = [
            None,
            None,
            None,
            None,
            Some("a"),
            Some("b"),
            None,
            Some("c"),
            None,
        ];
        assert!(shaped_matches(&small, &corner, 3, 3));
        // ... but an item outside it spoils the match ...
        let mut dirty = corner;
        dirty[0] = Some("x");
        assert!(!shaped_matches(&small, &dirty, 3, 3));
        // ... and a wrong item inside does too.
        let mut wrong = corner;
        wrong[4] = Some("x");
        assert!(!shaped_matches(&small, &wrong, 3, 3));
        // An alternative list accepts every member (a tag's members).
        let tagged: Vec<Vec<Option<&[&str]>>> = vec![vec![Some(&["a", "z"][..])]];
        assert!(shaped_matches(&tagged, &[Some("z")], 1, 1));
        assert!(!shaped_matches(&tagged, &[Some("y")], 1, 1));
    }

    #[test]
    fn a_first_mirror_seeds_the_shared_tank_clamped() {
        let mirror = Some(SharedTank::blood(6_000));
        assert_eq!(
            reconciled(None, mirror, 0, CHALICE_TANK),
            (Some(SharedTank::blood(CHALICE_TANK)), Some(CHALICE_TANK))
        );
        // Nothing on either side changes nothing.
        assert_eq!(reconciled(None, None, 0, CHALICE_TANK), (None, None));
    }

    #[test]
    fn an_external_fill_moves_the_shared_tank_by_its_delta() {
        let stored = Some(SharedTank::blood(1_000));
        // The mirror was 500 when it last mirrored; a pipe added 1,500.
        assert_eq!(
            reconciled(stored, Some(SharedTank::blood(2_000)), 500, CHALICE_TANK),
            (Some(SharedTank::blood(2_500)), Some(2_500))
        );
        // The other way: a pipe drained 800 from a 500-mB mirror.
        assert_eq!(
            reconciled(
                Some(SharedTank::blood(2_000)),
                Some(SharedTank::blood(400)),
                1_200,
                CHALICE_TANK
            ),
            (Some(SharedTank::blood(1_200)), Some(1_200))
        );
    }

    #[test]
    fn an_external_write_is_counted_once() {
        // A pipe filled this chalice's mirror to 1,000 while the shared tank still read 0:
        // one tick moves the store to 1,000 and settles the mirror's record on it; the
        // next tick, with the same mirror, must move nothing.
        let mirror = Some(SharedTank::blood(1_000));
        let (store, settled) =
            reconciled(Some(SharedTank::blood(0)), mirror.clone(), 0, CHALICE_TANK);
        assert_eq!(store, Some(SharedTank::blood(1_000)));
        assert_eq!(settled, Some(1_000));
        let (store, settled) =
            reconciled(Some(SharedTank::blood(1_000)), mirror, 1_000, CHALICE_TANK);
        assert_eq!(store, None);
        assert_eq!(settled, Some(1_000));
    }

    #[test]
    fn another_chalices_write_reaches_this_mirror() {
        let stored = Some(SharedTank::blood(2_500));
        assert_eq!(
            reconciled(stored.clone(), Some(SharedTank::blood(0)), 0, CHALICE_TANK),
            (None, Some(2_500))
        );
        // The mirror already holds the shared value: the fluids stay, the record settles.
        assert_eq!(
            reconciled(stored, Some(SharedTank::blood(2_500)), 2_500, CHALICE_TANK),
            (None, Some(2_500))
        );
        // A missing mirror is created from the store.
        assert_eq!(
            reconciled(Some(SharedTank::blood(700)), None, 0, CHALICE_TANK),
            (None, Some(700))
        );
    }

    #[test]
    fn an_emptied_mirror_drains_the_shared_tank() {
        // A click drained the block's tank: the game writes `minecraft:empty` with no
        // amount. That empty is our own, not a foreign fluid, so the store follows the
        // mirror down to 0 instead of keeping blood that nothing holds.
        let emptied = Some(SharedTank {
            fluid: "minecraft:empty".to_owned(),
            amount: 0,
        });
        assert_eq!(
            reconciled(Some(SharedTank::blood(1_000)), emptied, 1_000, CHALICE_TANK),
            (Some(SharedTank::blood(0)), Some(0))
        );
    }

    #[test]
    fn a_foreign_fluid_is_left_alone() {
        let stored = Some(SharedTank::blood(1_000));
        let mirror = Some(SharedTank {
            fluid: "minecraft:water".to_owned(),
            amount: 1_000,
        });
        assert_eq!(reconciled(stored, mirror, 0, CHALICE_TANK), (None, None));
    }

    #[test]
    fn a_chalice_click_moves_exactly_the_room() {
        // A 3,000 mB tank and an extractor holding 4,500 of 5,000: the tank takes 1,000.
        assert_eq!(
            chalice_transfer(
                SharedTank::blood(3_000),
                4_500,
                CHALICE_TANK,
                EXTRACTOR_CAPACITY
            ),
            (SharedTank::blood(CHALICE_TANK), 3_500)
        );
        // An empty extractor takes a 1,000 mB tank dry.
        assert_eq!(
            chalice_transfer(
                SharedTank::blood(1_000),
                0,
                CHALICE_TANK,
                EXTRACTOR_CAPACITY
            ),
            (SharedTank::blood(0), 1_000)
        );
        // A full tank and a full extractor move nothing.
        assert_eq!(
            chalice_transfer(
                SharedTank::blood(CHALICE_TANK),
                EXTRACTOR_CAPACITY,
                CHALICE_TANK,
                EXTRACTOR_CAPACITY
            ),
            (SharedTank::blood(CHALICE_TANK), EXTRACTOR_CAPACITY)
        );
        // A foreign fluid in the tank is not moved into the extractor.
        let water = SharedTank {
            fluid: "minecraft:water".to_owned(),
            amount: 1_000,
        };
        assert_eq!(
            chalice_transfer(water, 0, CHALICE_TANK, EXTRACTOR_CAPACITY),
            (
                SharedTank {
                    fluid: "minecraft:water".to_owned(),
                    amount: 1_000
                },
                0
            )
        );
    }

    #[test]
    fn a_new_chalice_id_is_the_counter_and_saturates() {
        assert_eq!(next_chalice_id(7), ("7".to_owned(), 8));
        assert_eq!(next_chalice_id(0), ("0".to_owned(), 1));
        assert_eq!(next_chalice_id(u32::MAX), (u32::MAX.to_string(), u32::MAX));
    }

    // Slice 25 (0.2.25): the chalice's autofill

    #[test]
    fn an_inactive_chalice_fills_nothing() {
        // Upstream's `ItemBlockFluidContainer.inventoryTick` gate: the component is read
        // before any transfer, so a tank with blood and an empty container stay apart.
        let (tank, amounts) = autofill(
            false,
            SharedTank::blood(2_000),
            &[(0, EXTRACTOR_CAPACITY)],
            AUTOFILL_PER_TICK,
        );
        assert_eq!(tank, SharedTank::blood(2_000));
        assert_eq!(amounts, vec![0]);
    }

    #[test]
    fn a_chalice_fills_a_container_by_the_tick_rate() {
        // `tryFillContainerForPlayer` caps one container at `mbFlowRate` (100), not at the
        // tank's whole 2,000.
        let (tank, amounts) = autofill(
            true,
            SharedTank::blood(2_000),
            &[(0, EXTRACTOR_CAPACITY)],
            AUTOFILL_PER_TICK,
        );
        assert_eq!(tank, SharedTank::blood(1_900));
        assert_eq!(amounts, vec![100]);
    }

    #[test]
    fn a_chalice_fills_every_container_it_can_reach() {
        // The chalice's own override walks the whole inventory: 250 mB and two empty
        // extractors give each 100 and leave 50 in the tank.
        let (tank, amounts) = autofill(
            true,
            SharedTank::blood(250),
            &[(0, EXTRACTOR_CAPACITY), (0, EXTRACTOR_CAPACITY)],
            AUTOFILL_PER_TICK,
        );
        assert_eq!(tank, SharedTank::blood(50));
        assert_eq!(amounts, vec![100, 100]);
        // A third container sees the empty tank and takes nothing.
        let (tank, amounts) = autofill(
            true,
            SharedTank::blood(50),
            &[(0, EXTRACTOR_CAPACITY), (0, EXTRACTOR_CAPACITY)],
            AUTOFILL_PER_TICK,
        );
        assert_eq!(tank, SharedTank::blood(0));
        assert_eq!(amounts, vec![50, 0]);
    }

    #[test]
    fn a_chalice_stops_when_its_tank_is_empty() {
        // Below the tick rate the tank is the bound, not the container's cap.
        let (tank, amounts) = autofill(
            true,
            SharedTank::blood(50),
            &[(0, EXTRACTOR_CAPACITY)],
            AUTOFILL_PER_TICK,
        );
        assert_eq!(tank, SharedTank::blood(0));
        assert_eq!(amounts, vec![50]);
    }

    #[test]
    fn a_full_container_takes_nothing() {
        let (tank, amounts) = autofill(
            true,
            SharedTank::blood(1_000),
            &[(EXTRACTOR_CAPACITY, EXTRACTOR_CAPACITY)],
            AUTOFILL_PER_TICK,
        );
        assert_eq!(tank, SharedTank::blood(1_000));
        assert_eq!(amounts, vec![EXTRACTOR_CAPACITY]);
    }

    #[test]
    fn a_chalice_never_moves_another_fluid() {
        let water = SharedTank {
            fluid: "minecraft:water".to_owned(),
            amount: 1_000,
        };
        let (tank, amounts) = autofill(
            true,
            water.clone(),
            &[(0, EXTRACTOR_CAPACITY)],
            AUTOFILL_PER_TICK,
        );
        assert_eq!(tank, water);
        assert_eq!(amounts, vec![0]);
    }

    // Slice 26 (0.2.26): the chalice item as a fluid container

    #[test]
    fn a_chalice_handler_fills_an_empty_shared_tank() {
        // The item's handler is the world-shared tank its id names: an empty one takes
        // the resource whole up to the chalice's capacity.
        let (tank, moved) = handler_insert(SharedTank::blood(0), CHALICE_TANK, BLOOD, 1_000);
        assert_eq!(tank, SharedTank::blood(1_000));
        assert_eq!(moved, 1_000);
    }

    #[test]
    fn a_chalice_handler_insert_is_bounded_by_the_tanks_room() {
        // A tank with 3,500 of 4,000 takes only 500 of an offered 1,000.
        let (tank, moved) = handler_insert(SharedTank::blood(3_500), CHALICE_TANK, BLOOD, 1_000);
        assert_eq!(tank, SharedTank::blood(4_000));
        assert_eq!(moved, 500);
        // A full tank takes nothing.
        let (tank, moved) = handler_insert(SharedTank::blood(4_000), CHALICE_TANK, BLOOD, 1_000);
        assert_eq!(tank, SharedTank::blood(4_000));
        assert_eq!(moved, 0);
    }

    #[test]
    fn a_chalice_handler_never_overfills() {
        // More offered than the tank's whole capacity: the tank clamps, the move does not
        // exceed it.
        let (tank, moved) = handler_insert(SharedTank::blood(0), CHALICE_TANK, BLOOD, 9_000);
        assert_eq!(tank, SharedTank::blood(4_000));
        assert_eq!(moved, 4_000);
    }

    #[test]
    fn a_chalice_handler_refuses_another_fluid() {
        let water = SharedTank {
            fluid: "minecraft:water".to_owned(),
            amount: 1_000,
        };
        let (tank, moved) = handler_insert(water.clone(), CHALICE_TANK, BLOOD, 1_000);
        assert_eq!(tank, water);
        assert_eq!(moved, 0);
        // An emptied tank holds no fluid, so it takes the new one.
        let (tank, moved) = handler_insert(water.clamped(0), CHALICE_TANK, BLOOD, 500);
        assert_eq!(tank, SharedTank::blood(500));
        assert_eq!(moved, 500);
    }

    #[test]
    fn a_chalice_handler_extracts_what_it_holds() {
        let (tank, moved) = handler_extract(SharedTank::blood(2_000), BLOOD, 1_000);
        assert_eq!(tank, SharedTank::blood(1_000));
        assert_eq!(moved, 1_000);
        // Never more than the tank has.
        let (tank, moved) = handler_extract(SharedTank::blood(300), BLOOD, 1_000);
        assert_eq!(tank, SharedTank::blood(0));
        assert_eq!(moved, 300);
        // An empty tank gives nothing.
        let (tank, moved) = handler_extract(SharedTank::blood(0), BLOOD, 1_000);
        assert_eq!(tank, SharedTank::blood(0));
        assert_eq!(moved, 0);
    }

    #[test]
    fn a_chalice_handler_extract_refuses_another_fluid() {
        let water = SharedTank {
            fluid: "minecraft:water".to_owned(),
            amount: 1_000,
        };
        let (tank, moved) = handler_extract(water.clone(), BLOOD, 1_000);
        assert_eq!(tank, water);
        assert_eq!(moved, 0);
    }

    #[test]
    fn a_chalice_draws_nothing_with_an_empty_tank() {
        assert_eq!(chalice_surface(0, CHALICE_TANK), None);
        assert_eq!(chalice_surface(-5, CHALICE_TANK), None);
        assert_eq!(chalice_surface(1_000, 0), None);
    }

    #[test]
    fn a_chalice_surface_rises_with_its_fill() {
        let quarter = chalice_surface(1_000, CHALICE_TANK).expect("a quarter tank draws");
        let half = chalice_surface(2_000, CHALICE_TANK).expect("a half tank draws");
        let full = chalice_surface(4_000, CHALICE_TANK).expect("a full tank draws");
        assert!((quarter - 0.859_375).abs() < 1e-6, "a quarter is {quarter}");
        assert!((half - 0.906_25).abs() < 1e-6, "half is {half}");
        assert!(quarter < half && half < full, "{quarter} {half} {full}");
    }

    #[test]
    fn a_chalice_surface_stops_at_the_ratio_cap() {
        let full = chalice_surface(4_000, CHALICE_TANK).expect("a full tank draws");
        let over = chalice_surface(9_000, CHALICE_TANK).expect("an over-full tank draws");
        let crammed = chalice_surface(9_000, 1_000).expect("a crammed tank draws");
        assert!((full - 0.990_625).abs() < 1e-6, "full is {full}");
        assert_eq!(full, over, "past the cap the surface stops");
        assert!((crammed - 0.990_625).abs() < 1e-6, "crammed is {crammed}");
    }

    // -----------------------------------------------------------------------
    // Slice 28: the Environmental Accumulator
    // -----------------------------------------------------------------------

    #[test]
    fn clear_rain_and_lightning_follow_upstreams_is_active() {
        // WeatherTypeClear: !(RAIN.isActive || LIGHTNING.isActive), and RAIN is
        // isRaining && !isThundering (WeatherTypeRain), LIGHTNING is isThundering.
        assert!(Weather::Clear.is_active(false, false));
        assert!(!Weather::Clear.is_active(true, false));
        assert!(!Weather::Clear.is_active(false, true));
        assert!(!Weather::Clear.is_active(true, true));
        assert!(!Weather::Rain.is_active(false, false));
        assert!(Weather::Rain.is_active(true, false));
        assert!(!Weather::Rain.is_active(true, true));
        assert!(!Weather::Rain.is_active(false, true));
        assert!(!Weather::Lightning.is_active(false, false));
        assert!(Weather::Lightning.is_active(false, true));
        assert!(Weather::Lightning.is_active(true, true));
        assert!(Weather::Any.is_active(false, false));
        assert!(Weather::Any.is_active(true, true));
    }

    #[test]
    fn a_weather_change_follows_upstreams_deactivate_then_activate() {
        // weather_container_rain.json: input CLEAR, output RAIN -> it rains.
        assert_eq!(
            weather_after(Weather::Clear, Weather::Rain, false, false),
            (true, false)
        );
        // ... whatever the sky was: Clear.deactivate sets rain, Rain.activate keeps it.
        assert_eq!(
            weather_after(Weather::Clear, Weather::Rain, true, false),
            (true, false)
        );
        // weather_container_clear.json: input RAIN, output CLEAR -> clear.
        assert_eq!(
            weather_after(Weather::Rain, Weather::Clear, true, false),
            (false, false)
        );
        // A thunderstorm reads LIGHTNING, so Clear.activate stops it too.
        assert_eq!(
            weather_after(Weather::Any, Weather::Clear, true, true),
            (false, false)
        );
        // The lightning-input recipes (not carried): LIGHTNING -> RAIN clears thunder.
        assert_eq!(
            weather_after(Weather::Lightning, Weather::Rain, true, true),
            (true, false)
        );
        // Any changes nothing, on either side.
        assert_eq!(
            weather_after(Weather::Any, Weather::Any, true, true),
            (true, true)
        );
    }

    #[test]
    fn the_accumulator_clock_walks_idle_processing_finished_cooldown() {
        let idle = Clock {
            state: ACCUMULATOR_IDLE,
            tick: 0,
        };
        assert_eq!(
            idle.step(ACCUMULATOR_COOLDOWN),
            (idle, Due::Scan),
            "idle looks for an item every tick"
        );
        let working = Clock {
            state: ACCUMULATOR_PROCESSING,
            tick: 3,
        };
        assert_eq!(
            working.step(ACCUMULATOR_COOLDOWN),
            (
                Clock {
                    state: ACCUMULATOR_PROCESSING,
                    tick: 2
                },
                Due::Working
            )
        );
        let last = Clock {
            state: ACCUMULATOR_PROCESSING,
            tick: 1,
        };
        assert_eq!(
            last.step(ACCUMULATOR_COOLDOWN),
            (
                Clock {
                    state: ACCUMULATOR_FINISHED,
                    tick: 1
                },
                Due::Product
            ),
            "the hundredth tick drops the product and stays one tick more"
        );
        let finished = Clock {
            state: ACCUMULATOR_FINISHED,
            tick: 1,
        };
        assert_eq!(
            finished.step(ACCUMULATOR_COOLDOWN),
            (
                Clock {
                    state: ACCUMULATOR_COOLING,
                    tick: ACCUMULATOR_COOLDOWN
                },
                Due::BeginCooldown
            ),
            "the recipe's cooldown starts after the finished state"
        );
        let finished = Clock {
            state: ACCUMULATOR_FINISHED,
            tick: 2,
        };
        assert_eq!(
            finished.step(ACCUMULATOR_COOLDOWN).1,
            Due::Waiting,
            "the finished state waits for the client effect"
        );
        let cooling = Clock {
            state: ACCUMULATOR_COOLING,
            tick: 2,
        };
        assert_eq!(
            cooling.step(ACCUMULATOR_COOLDOWN),
            (
                Clock {
                    state: ACCUMULATOR_COOLING,
                    tick: 1
                },
                Due::Cooling
            )
        );
        let last = Clock {
            state: ACCUMULATOR_COOLING,
            tick: 1,
        };
        assert_eq!(
            last.step(ACCUMULATOR_COOLDOWN),
            (
                Clock {
                    state: ACCUMULATOR_IDLE,
                    tick: 0
                },
                Due::Idle
            )
        );
    }

    /// One recipe as a file would state it, for the matching tests.
    fn accumulation(
        id: &str,
        weather: Weather,
        output_type: Option<&str>,
        leaves: Weather,
    ) -> Accumulation {
        Accumulation {
            id: id.to_owned(),
            input: WEATHER_CONTAINER.to_owned(),
            input_tag: None,
            input_weather: weather,
            output: WEATHER_CONTAINER.to_owned(),
            output_count: 1,
            output_type: output_type.map(str::to_owned),
            output_weather: leaves,
            duration: None,
            cooldown: None,
            speed: None,
        }
    }

    #[test]
    fn a_dropped_container_is_accumulated_only_in_the_weather_it_names() {
        let recipes = [
            accumulation(
                "evilcraft:environmental_accumulator/weather_container_rain",
                Weather::Clear,
                Some("CLEAR"),
                Weather::Rain,
            ),
            accumulation(
                "evilcraft:environmental_accumulator/weather_container_clear",
                Weather::Rain,
                Some("RAIN"),
                Weather::Clear,
            ),
        ];
        // Clear weather takes the clear-sky recipe, which captures CLEAR and brings rain.
        let taken = accumulation_for(&recipes, WEATHER_CONTAINER, &|_, _| None, false, false)
            .expect("clear weather takes the clear recipe");
        assert_eq!(taken.output_type.as_deref(), Some("CLEAR"));
        assert_eq!(taken.output_weather, Weather::Rain);
        // Rain takes the other one, which captures RAIN and clears the sky.
        let taken = accumulation_for(&recipes, WEATHER_CONTAINER, &|_, _| None, true, false)
            .expect("rain takes the rain recipe");
        assert_eq!(taken.output_type.as_deref(), Some("RAIN"));
        assert_eq!(taken.output_weather, Weather::Clear);
        // A thunderstorm is neither: both files read a weather that is not active.
        assert_eq!(
            accumulation_for(&recipes, WEATHER_CONTAINER, &|_, _| None, true, true),
            None
        );
        // And an item no file names is taken by none of them.
        assert_eq!(
            accumulation_for(&recipes, "minecraft:stick", &|_, _| None, false, false),
            None
        );
        // A file's defaults are the config's.
        assert_eq!(recipes[0].duration(), ACCUMULATOR_DURATION);
        assert_eq!(recipes[0].cooldown(), ACCUMULATOR_COOLDOWN);
        assert_eq!(recipes[0].speed(), ACCUMULATOR_SPEED);
    }

    #[test]
    fn a_tag_keyed_accumulation_asks_the_game_for_membership() {
        let mut recipe = accumulation(
            "evilcraft:environmental_accumulator/tagged",
            Weather::Any,
            None,
            Weather::Any,
        );
        recipe.input = String::new();
        recipe.input_tag = Some("minecraft:coals".to_owned());
        let in_tag = |tag: &str, item: &str| match (tag, item) {
            ("minecraft:coals", "minecraft:coal") => Some(true),
            ("minecraft:coals", _) => Some(false),
            _ => None,
        };
        assert!(recipe.accepts(
            "minecraft:coal",
            in_tag("minecraft:coals", "minecraft:coal"),
            false,
            false
        ));
        assert!(!recipe.accepts(
            "minecraft:stick",
            in_tag("minecraft:coals", "minecraft:stick"),
            false,
            false
        ));
        // No tag table: matches nothing rather than guessing a member list.
        assert!(!recipe.accepts("minecraft:coal", None, false, false));
    }

    #[test]
    fn the_active_weather_is_the_one_that_reads_active() {
        assert_eq!(active_weather(false, false), Some(Weather::Clear));
        assert_eq!(active_weather(true, false), Some(Weather::Rain));
        assert_eq!(active_weather(true, true), Some(Weather::Lightning));
        // Thundering implies rain in the game; the rule reads thunder alone.
        assert_eq!(active_weather(false, true), Some(Weather::Lightning));
    }

    #[test]
    fn the_carried_accumulator_recipes_decode_and_name_their_weather() {
        let recipes: Vec<Accumulation> = crate::accumulator::CARRIED
            .iter()
            .map(|(name, json)| {
                crate::accumulator::decode_accumulation(name, json)
                    .expect("a carried recipe decodes")
            })
            .collect();
        assert_eq!(recipes.len(), 3);
        for recipe in &recipes {
            assert_eq!(recipe.input, WEATHER_CONTAINER);
            assert_eq!(recipe.output, WEATHER_CONTAINER);
            assert_eq!(recipe.output_count, 1);
            assert!(recipe.output_type.is_some(), "{} names a type", recipe.id);
            assert_eq!(recipe.duration(), ACCUMULATOR_DURATION);
            assert_eq!(recipe.cooldown(), ACCUMULATOR_COOLDOWN);
        }
        let find = |name: &str| {
            recipes
                .iter()
                .find(|recipe| recipe.id.ends_with(name))
                .unwrap_or_else(|| panic!("{name} is carried"))
        };
        // In clear weather it captures CLEAR and brings rain...
        let rain = find("weather_container_rain");
        assert_eq!(rain.input_weather, Weather::Clear);
        assert_eq!(rain.output_type.as_deref(), Some("CLEAR"));
        assert_eq!(rain.output_weather, Weather::Rain);
        // ... in rain it captures RAIN and clears the sky ...
        let clear = find("weather_container_clear");
        assert_eq!(clear.input_weather, Weather::Rain);
        assert_eq!(clear.output_type.as_deref(), Some("RAIN"));
        assert_eq!(clear.output_weather, Weather::Clear);
        // ... and the lightning one needs a thunderstorm.
        let lightning = find("weather_container_lightning");
        assert_eq!(lightning.input_weather, Weather::Lightning);
        assert_eq!(lightning.output_type.as_deref(), Some("LIGHTNING"));
        assert_eq!(lightning.output_weather, Weather::Rain);
    }

    #[test]
    fn an_accumulation_file_the_serializer_cannot_read_is_refused() {
        let json = crate::accumulator::CARRIED[0].1;
        // Another recipe type.
        let other = json.replace(
            "\"evilcraft:environmental_accumulator\"",
            "\"evilcraft:blood_infuser\"",
        );
        assert!(crate::accumulator::decode_accumulation("x", &other).is_err());
        // An unknown weather.
        let unknown = json.replace("\"CLEAR\"", "\"STORM\"");
        assert!(crate::accumulator::decode_accumulation("x", &unknown).is_err());
    }

    /// One NBT compound from the `Tag::compound` builder, unwrapped.
    fn compound(value: mod_api::Tag) -> mod_api::Compound {
        match value {
            mod_api::Tag::Compound(data) => data,
            other => panic!("{other:?} is not a compound"),
        }
    }

    #[test]
    fn a_captured_container_keeps_every_component_but_its_type() {
        use mod_api::Tag;

        let input = compound(Tag::compound([
            (
                CUSTOM_DATA,
                Tag::compound([
                    (WEATHER_TYPE_KEY, Tag::String("RAIN".into())),
                    ("evilcraft:other", Tag::Int(7)),
                ]),
            ),
            ("minecraft:damage", Tag::Int(3)),
        ]));
        let patch = crate::accumulator::capture_patch(Some(&input), None, Some("CLEAR"));
        let expected = compound(Tag::compound([
            ("minecraft:damage", Tag::Int(3)),
            (
                CUSTOM_DATA,
                Tag::compound([
                    ("evilcraft:other", Tag::Int(7)),
                    (WEATHER_TYPE_KEY, Tag::String("CLEAR".into())),
                ]),
            ),
        ]));
        assert_eq!(
            patch, expected,
            "the input's keys survive, its type is replaced"
        );
        // No type on the output: the input's type is never copied.
        let patch = crate::accumulator::capture_patch(Some(&input), None, None);
        let expected = compound(Tag::compound([
            ("minecraft:damage", Tag::Int(3)),
            (
                CUSTOM_DATA,
                Tag::compound([("evilcraft:other", Tag::Int(7))]),
            ),
        ]));
        assert_eq!(patch, expected);
        // A plain input gets the output's type alone.
        let patch = crate::accumulator::capture_patch(None, None, Some("LIGHTNING"));
        let expected = compound(Tag::compound([(
            CUSTOM_DATA,
            Tag::compound([(WEATHER_TYPE_KEY, Tag::String("LIGHTNING".into()))]),
        )]));
        assert_eq!(patch, expected);
        // An output with no type and an input with nothing leaves no component.
        assert!(crate::accumulator::capture_patch(None, None, None).is_empty());
    }

    // -----------------------------------------------------------------------
    // Slice 29: the Sanguinary Environmental Accumulator
    // -----------------------------------------------------------------------

    #[test]
    fn the_virtual_tank_is_its_smallest_nonempty_child_times_eight() {
        assert_eq!(virtual_amount(&[16_000; SANGUINARY_TANKS]), 128_000);
        assert_eq!(virtual_amount(&[0; SANGUINARY_TANKS]), 0);
        let mut amounts = [16_000; SANGUINARY_TANKS];
        amounts[3] = 4_000;
        assert_eq!(virtual_amount(&amounts), 32_000);
        // An empty child is skipped, as upstream's spread-even loop skips it ...
        let mut amounts = [16_000; SANGUINARY_TANKS];
        amounts[0] = 0;
        assert_eq!(virtual_amount(&amounts), 128_000);
        // ... and a negative saved amount is not blood either.
        amounts[0] = -5;
        assert_eq!(virtual_amount(&amounts), 128_000);
        // The ring must be whole before the machine runs at all.
        let mut valid = [true; SANGUINARY_TANKS];
        assert!(can_work(&valid));
        valid[7] = false;
        assert!(!can_work(&valid));
    }

    #[test]
    fn a_sixty_thousand_mb_drain_takes_seventy_five_hundred_from_each_tank() {
        let shares = drain_shares(60_000);
        assert_eq!(shares, [7_500; SANGUINARY_TANKS]);
        assert_eq!(shares.iter().sum::<i32>(), 60_000);
    }

    #[test]
    fn an_uneven_drain_spreads_its_remainder_without_losing_a_mb() {
        let shares = drain_shares(60_001);
        assert_eq!(shares[0], 7_501);
        for share in &shares[1..] {
            assert_eq!(*share, 7_500);
        }
        assert_eq!(shares.iter().sum::<i32>(), 60_001);
        // The defect this fixes: upstream gives the +1 to the first child for a zero
        // remainder too, draining 60,001 mB for a 60,000 mB request.
        assert_eq!(drain_shares(60_000).iter().sum::<i32>(), 60_000);
        assert_eq!(drain_shares(0), [0; SANGUINARY_TANKS]);
        // A negative request asks nothing.
        assert_eq!(drain_shares(-5), [0; SANGUINARY_TANKS]);
    }

    #[test]
    fn one_operation_costs_the_cooldown_times_fifty_mb() {
        assert_eq!(blood_usage(1_200), 60_000);
        assert_eq!(blood_usage(100), 5_000);
        assert_eq!(blood_usage(0), 1, "upstream takes at least one mB");
    }

    #[test]
    fn the_accumulate_clock_completes_on_its_hundredth_tick() {
        assert_eq!(accumulate_tick(0, 100, true), (1, false));
        assert_eq!(accumulate_tick(98, 100, true), (99, false));
        assert_eq!(accumulate_tick(99, 100, true), (0, true));
        // A tick that cannot run loses the progress.
        assert_eq!(accumulate_tick(52, 100, false), (0, false));
        // A zero duration completes at once (the speed upgrade's edge upstream).
        assert_eq!(accumulate_tick(0, 0, true), (0, true));
    }

    #[test]
    fn the_result_slot_takes_the_product_only_when_it_fits() {
        assert!(result_fits(None, 0, WEATHER_CONTAINER, 1, 64));
        assert!(result_fits(
            Some(WEATHER_CONTAINER),
            63,
            WEATHER_CONTAINER,
            1,
            64
        ));
        assert!(!result_fits(
            Some(WEATHER_CONTAINER),
            64,
            WEATHER_CONTAINER,
            1,
            64
        ));
        assert!(!result_fits(
            Some("minecraft:stick"),
            1,
            WEATHER_CONTAINER,
            1,
            64
        ));
    }

    // -- Slice 30: the Spirit Furnace -------------------------------------

    /// A `dimension` cube of Dark Blood Bricks with the controller at `[0, 0, 0]`,
    /// `excluded` cells emptied to air, as the mod's own gametest lays it out.
    fn spirit_cube(dimension: i32, excluded: &[[i32; 3]]) -> impl Fn([i32; 3]) -> SpiritCell {
        let excluded: Vec<[i32; 3]> = excluded.to_vec();
        move |pos| {
            if excluded.contains(&pos) {
                return SpiritCell::Air;
            }
            let [x, y, z] = pos;
            if (0..dimension).contains(&x)
                && (0..dimension).contains(&y)
                && (0..dimension).contains(&z)
            {
                let edge = x == 0
                    || y == 0
                    || z == 0
                    || x == dimension - 1
                    || y == dimension - 1
                    || z == dimension - 1;
                if pos == [0, 0, 0] {
                    SpiritCell::Controller
                } else if edge {
                    SpiritCell::Brick
                } else {
                    SpiritCell::Air
                }
            } else {
                SpiritCell::Other
            }
        }
    }

    #[test]
    fn the_shell_is_dark_blood_bricks_and_the_middle_is_air() {
        assert_eq!(spirit_cell(SPIRIT_FURNACE), SpiritCell::Controller);
        assert_eq!(spirit_cell(DARK_BLOOD_BRICK), SpiritCell::Brick);
        assert_eq!(spirit_cell("minecraft:air"), SpiritCell::Air);
        assert_eq!(spirit_cell("minecraft:stone"), SpiritCell::Other);
    }

    #[test]
    fn a_three_by_three_cube_forms_with_two_blocks_of_air_inside() {
        assert_eq!(
            spirit_formed([0, 0, 0], spirit_cube(3, &[])),
            Some(SpiritStructure {
                origin: [0, 0, 0],
                size: [2, 2, 2]
            })
        );
        // The middle of the air is one in from the shell on every axis.
        assert_eq!(
            SpiritStructure {
                origin: [0, 0, 0],
                size: [2, 2, 2]
            }
            .center(),
            [1, 1, 1]
        );
    }

    #[test]
    fn a_four_by_four_cube_forms_with_three_blocks_of_air_inside() {
        // The mod's own gametest builds 3 and 5; 4 is the one a zombie needs.
        assert_eq!(
            spirit_formed([0, 0, 0], spirit_cube(4, &[])),
            Some(SpiritStructure {
                origin: [0, 0, 0],
                size: [3, 3, 3]
            })
        );
    }

    #[test]
    fn a_two_by_two_cube_is_too_small_to_form() {
        assert_eq!(spirit_formed([0, 0, 0], spirit_cube(2, &[])), None);
    }

    #[test]
    fn a_missing_brick_unforms_the_cube() {
        assert_eq!(spirit_formed([0, 0, 0], spirit_cube(3, &[[0, 1, 0]])), None);
    }

    #[test]
    fn a_second_controller_unforms_the_cube() {
        let base = spirit_cube(3, &[]);
        let two = |pos: [i32; 3]| {
            if pos == [2, 0, 0] {
                SpiritCell::Controller
            } else {
                base(pos)
            }
        };
        assert_eq!(spirit_formed([0, 0, 0], two), None);
    }

    #[test]
    fn a_brick_inside_the_hollow_cube_unforms_it() {
        let base = spirit_cube(3, &[]);
        let blocked = |pos: [i32; 3]| {
            if pos == [1, 1, 1] {
                SpiritCell::Brick
            } else {
                base(pos)
            }
        };
        assert_eq!(spirit_formed([0, 0, 0], blocked), None);
    }

    #[test]
    fn a_zombie_needs_a_four_by_four_cube_but_a_chicken_fits_a_three() {
        let zombie = entity_size([0.6, 1.95, 0.6]);
        assert_eq!(zombie, [1, 2, 1]);
        let chicken = entity_size([0.4, 0.7, 0.4]);
        assert_eq!(chicken, [1, 1, 1]);
        // The mod's gametest: a zombie is disallowed in a 3x3x3 and allowed in 4x4x4.
        assert!(!spirit_fits(spirit_inner_size([2, 2, 2]), zombie));
        assert!(spirit_fits(spirit_inner_size([3, 3, 3]), zombie));
        assert!(spirit_fits(spirit_inner_size([2, 2, 2]), chicken));
    }

    #[test]
    fn a_chicken_cooks_in_forty_ticks_for_one_thousand_mb() {
        assert_eq!(spirit_required_ticks(4.0, 0.0), 40);
        assert_eq!(spirit_cycle_cost(40), 1_000);
    }

    #[test]
    fn a_zombie_cooks_in_two_hundred_ticks_for_five_thousand_mb() {
        assert_eq!(spirit_required_ticks(20.0, 0.0), 200);
        assert_eq!(spirit_cycle_cost(200), 5_000);
        // Armour lengthens the cook, as upstream's (health + armor) does.
        assert_eq!(spirit_required_ticks(20.0, 2.0), 220);
    }

    #[test]
    fn the_cook_clock_completes_at_the_duration_and_keeps_a_stalled_progress() {
        assert_eq!(spirit_cook(0, 40, true), (1, false));
        assert_eq!(spirit_cook(39, 40, true), (40, true));
        // Held at the end until the caller places the drops and resets it.
        assert_eq!(spirit_cook(40, 40, true), (40, true));
        // A tick that cannot run keeps what was done (resetTickWhenCantTick = false).
        assert_eq!(spirit_cook(17, 40, false), (17, false));
        // A zero duration completes at once (the speed upgrade's edge upstream).
        assert_eq!(spirit_cook(0, 0, true), (0, true));
    }

    #[test]
    fn a_drop_joins_only_its_own_slot_with_room() {
        assert!(drop_fits(None, 0, "minecraft:feather", 1, 64));
        assert!(drop_fits(
            Some("minecraft:feather"),
            63,
            "minecraft:feather",
            1,
            64
        ));
        assert!(!drop_fits(
            Some("minecraft:feather"),
            64,
            "minecraft:feather",
            1,
            64
        ));
        assert!(!drop_fits(
            Some("minecraft:chicken"),
            1,
            "minecraft:feather",
            1,
            64
        ));
    }

    #[test]
    fn a_spirits_loot_table_is_its_own_namespaces_entities_table() {
        assert_eq!(
            spirit_loot_table("minecraft:chicken"),
            "minecraft:entities/chicken"
        );
        assert_eq!(
            spirit_loot_table("evilcraft:vengeance_spirit"),
            "evilcraft:entities/vengeance_spirit"
        );
        assert_eq!(spirit_loot_table("chicken"), "minecraft:entities/chicken");
    }

    // -- Slice 31: the Spirit Reanimator ----------------------------------

    #[test]
    fn a_zombie_reanimation_costs_two_and_a_half_thousand_mb() {
        assert_eq!(reanimation_cost(0), 0);
        assert_eq!(reanimation_cost(1), 5);
        assert_eq!(reanimation_cost(500), 2_500);
        assert_eq!(
            reanimation_cost(REANIMATOR_TICKS),
            REANIMATOR_MB_PER_TICK * REANIMATOR_TICKS as i32
        );
    }

    #[test]
    fn the_reanimation_clock_completes_on_its_five_hundredth_tick() {
        assert_eq!(reanimate(0, true), (1, false));
        assert_eq!(reanimate(499, true), (500, true));
        // Held at the end until the caller places the egg and resets it.
        assert_eq!(reanimate(500, true), (500, true));
        // A tick that cannot run keeps what was done (resetTickWhenCantTick = false).
        assert_eq!(reanimate(17, false), (17, false));
    }

    #[test]
    fn a_reanimation_needs_a_spirit_an_egg_room_and_five_mb() {
        assert!(can_reanimate(5, true, Some("minecraft:zombie"), true));
        assert!(can_reanimate(2_500, true, Some("minecraft:zombie"), true));
        assert!(!can_reanimate(4, true, Some("minecraft:zombie"), true));
        assert!(!can_reanimate(5, false, Some("minecraft:zombie"), true));
        assert!(!can_reanimate(5, true, None, true));
        assert!(!can_reanimate(5, true, Some("minecraft:zombie"), false));
    }

    #[test]
    fn the_egg_joins_only_its_own_spirits_stack_with_room() {
        assert!(egg_fits(None, "minecraft:zombie", 64));
        assert!(egg_fits(
            Some((SPIRIT_EGG, 63, Some("minecraft:zombie"))),
            "minecraft:zombie",
            64
        ));
        assert!(!egg_fits(
            Some((SPIRIT_EGG, 64, Some("minecraft:zombie"))),
            "minecraft:zombie",
            64
        ));
        // One egg item for every spirit: a chicken egg never merges into a zombie stack.
        assert!(!egg_fits(
            Some((SPIRIT_EGG, 1, Some("minecraft:chicken"))),
            "minecraft:zombie",
            64
        ));
        // A different egg item is not this port's.
        assert!(!egg_fits(
            Some(("minecraft:zombie_spawn_egg", 1, Some("minecraft:zombie"))),
            "minecraft:zombie",
            64
        ));
    }

    // -- Slice 32: the Vengeance Spirit and the Box of Eternal Closure --

    #[test]
    fn a_frozen_spirit_spends_its_frost_and_keeps_its_life() {
        // EntityVengeanceSpirit.aiStep: frozen, the life does not fall.
        assert_eq!(spirit_tick(3, 600), (2, 600, false));
        assert_eq!(spirit_tick(1, 600), (0, 600, false));
        // The tick that ends the frost is still a frozen tick.
        assert_eq!(spirit_tick(0, 600), (0, 599, false));
    }

    #[test]
    fn an_unfrozen_spirit_loses_a_life_tick_and_expires_at_zero() {
        assert_eq!(spirit_tick(0, 2), (0, 1, false));
        assert_eq!(spirit_tick(0, 1), (0, 0, true));
        assert_eq!(spirit_tick(0, 0), (0, -1, true));
        // A frozen spirit never expires, however long the frost lasts.
        assert_eq!(spirit_tick(500, 1), (499, 1, false));
    }

    #[test]
    fn the_box_takes_only_a_frozen_non_swarm_spirit() {
        assert!(box_takes(1, false));
        assert!(box_takes(200, false));
        assert!(!box_takes(0, false));
        assert!(!box_takes(-5, false));
        assert!(!box_takes(200, true));
        assert!(!box_takes(0, true));
    }

    #[test]
    fn the_box_absorbs_when_the_grown_spirit_box_reaches_it() {
        // A player-sized spirit standing on the box: its box grown by 0.5 covers the cube.
        let on_the_box = [[5.2, 101.0, 2.2], [5.8, 101.9, 2.8]];
        assert!(box_absorbs(on_the_box, [5, 101, 2]));
        // The same spirit one block above: its grown minimum (100.5) is under the cube's top
        // (102) but its grown maximum (102.4) clears the cube's floor (101) too: absorbed.
        let one_above = [[5.2, 102.0, 2.2], [5.8, 102.9, 2.8]];
        assert!(box_absorbs(one_above, [5, 101, 2]));
        // Three blocks above: the grown minimum (103.5) is past the cube's top (102).
        let three_above = [[5.2, 104.0, 2.2], [5.8, 104.9, 2.8]];
        assert!(!box_absorbs(three_above, [5, 101, 2]));
        // Face contact counts (upstream's AABB.intersects is inclusive): the spirit's grown
        // box ends exactly on the cube's west face.
        let touching_west = [[4.5, 101.0, 2.0], [5.0, 102.0, 3.0]];
        assert!(box_absorbs(touching_west, [5, 101, 2]));
        // A spirit two blocks west is out of reach.
        let two_west = [[2.0, 101.0, 2.0], [3.0, 102.0, 3.0]];
        assert!(!box_absorbs(two_west, [5, 101, 2]));
    }

    #[test]
    fn the_search_cube_takes_its_faces_inclusive() {
        let center = [0.5, 101.5, 0.5];
        assert!(within_reach([9.5, 101.5, 0.5], center, 10.0));
        assert!(within_reach([10.5, 101.5, 0.5], center, 10.0));
        assert!(!within_reach([10.6, 101.5, 0.5], center, 10.0));
        // Every axis counts: a point in x and z but far in y is out.
        assert!(!within_reach([0.5, 112.5, 0.5], center, 10.0));
    }

    #[test]
    fn the_pull_step_never_overshoots_and_moves_at_most_its_speed() {
        // Far: exactly one step long.
        let step = pull_step([0.0; 3], [10.0, 0.0, 0.0]);
        assert_eq!(step, [SPIRIT_PULL_STEP, 0.0, 0.0]);
        // The step is a length, whatever the direction.
        let diagonal = pull_step([0.0; 3], [3.0, 4.0, 0.0]);
        let length = (diagonal[0] * diagonal[0] + diagonal[1] * diagonal[1]).sqrt();
        assert!((length - SPIRIT_PULL_STEP).abs() < 1e-9, "{diagonal:?}");
        // Near: lands exactly on the target instead of passing it.
        assert_eq!(pull_step([0.0, 0.0, 0.0], [0.1, 0.0, 0.0]), [0.1, 0.0, 0.0]);
        // Already there.
        assert_eq!(pull_step([1.0; 3], [1.0; 3]), [1.0; 3]);
    }

    #[test]
    fn a_yaw_turns_into_vanillas_horizontal_facing() {
        // Direction.fromYRot: south at 0, west at 90, north at 180, east at 270, the
        // quarter nearest the yaw.
        assert_eq!(horizontal_facing(0.0), "south");
        assert_eq!(horizontal_facing(44.0), "south");
        assert_eq!(horizontal_facing(45.0), "west");
        assert_eq!(horizontal_facing(90.0), "west");
        assert_eq!(horizontal_facing(135.0), "north");
        assert_eq!(horizontal_facing(180.0), "north");
        assert_eq!(horizontal_facing(225.0), "east");
        assert_eq!(horizontal_facing(270.0), "east");
        assert_eq!(horizontal_facing(315.0), "south");
        assert_eq!(horizontal_facing(359.0), "south");
        // A negative yaw wraps, as the player's -90 (looking east) does.
        assert_eq!(horizontal_facing(-90.0), "east");
    }

    #[test]
    fn a_contained_spirit_draws_only_the_models_the_game_has() {
        let zombie = box_display("minecraft:zombie").expect("the zombie has a model");
        assert_eq!(zombie.layer, "minecraft:zombie#main");
        assert_eq!(zombie.sprite, "entity/zombie/zombie");
        // An unknown entity, and the box's own "none": nothing to draw.
        assert_eq!(box_display("minecraft:not_a_mob"), None);
        assert_eq!(box_display("none"), None);
    }

    #[test]
    fn the_box_counts_one_model_per_drawn_spirit() {
        assert_eq!(box_draw_count("minecraft:zombie"), 1);
        assert_eq!(box_draw_count("minecraft:chicken"), 1);
        assert_eq!(box_draw_count("minecraft:not_a_mob"), 0);
        assert_eq!(box_draw_count("none"), 0);
    }

    #[test]
    fn the_spirit_turns_with_the_box() {
        assert_eq!(display_rotation("east"), 0.0);
        assert_eq!(display_rotation("south"), -90.0);
        assert_eq!(display_rotation("west"), 180.0);
        assert_eq!(display_rotation("north"), 90.0);
        // A facing the block never has: unturned rather than a made-up angle.
        assert_eq!(display_rotation("sideways"), 0.0);
    }

    #[test]
    fn the_readout_drops_only_vanillas_namespace() {
        assert_eq!(short_id("minecraft:zombie"), "zombie");
        assert_eq!(
            short_id("evilcraft:box_of_eternal_closure"),
            "evilcraft:box_of_eternal_closure"
        );
        assert_eq!(short_id("none"), "none");
    }

    #[test]
    fn a_fresh_box_opens_when_empty_and_closes_holding_a_spirit() {
        assert_eq!(box_lid_initial(true), (false, 0.0));
        assert_eq!(box_lid_initial(false), (true, BOX_LID_OPEN_ANGLE));
    }

    #[test]
    fn the_lid_is_named_by_where_it_stands_and_where_it_goes() {
        assert_eq!(box_lid_state(true, 0.0), BoxLid::Opening);
        assert_eq!(box_lid_state(true, 23.0), BoxLid::Opening);
        assert_eq!(box_lid_state(true, BOX_LID_OPEN_ANGLE), BoxLid::Open);
        assert_eq!(box_lid_state(false, BOX_LID_OPEN_ANGLE), BoxLid::Closing);
        assert_eq!(box_lid_state(false, 23.0), BoxLid::Closing);
        assert_eq!(box_lid_state(false, 0.0), BoxLid::Closed);
    }

    #[test]
    fn the_lid_eases_open_in_six_ticks_and_stops() {
        let (mut state, mut angle) = (BoxLid::Opening, 0.0);
        for expected in [11.5, 23.0, 34.5, 46.0, 57.5, BOX_LID_OPEN_ANGLE] {
            (state, angle) = box_lid_tick(state, angle);
            assert_eq!(angle, expected);
        }
        assert_eq!(state, BoxLid::Open);
        // Settled: no further movement.
        assert_eq!(
            box_lid_tick(state, angle),
            (BoxLid::Open, BOX_LID_OPEN_ANGLE)
        );
    }

    #[test]
    fn the_lid_eases_closed_again_and_stops_at_zero() {
        let (mut state, mut angle) = (BoxLid::Closing, BOX_LID_OPEN_ANGLE);
        for expected in [53.5, 42.0, 30.5, 19.0, 7.5, 0.0] {
            (state, angle) = box_lid_tick(state, angle);
            assert_eq!(angle, expected);
        }
        assert_eq!(state, BoxLid::Closed);
        assert_eq!(box_lid_tick(state, angle), (BoxLid::Closed, 0.0));
    }

    #[test]
    fn only_a_closed_box_opens_on_a_click() {
        assert!(box_lid_opens_on_click(BoxLid::Closed));
        assert!(!box_lid_opens_on_click(BoxLid::Open));
        assert!(!box_lid_opens_on_click(BoxLid::Opening));
        assert!(!box_lid_opens_on_click(BoxLid::Closing));
    }

    #[test]
    fn the_lid_fraction_runs_from_closed_zero_to_open_one() {
        assert_eq!(box_lid_fraction(0.0), 0.0);
        assert_eq!(box_lid_fraction(32.5), 0.5);
        assert_eq!(box_lid_fraction(BOX_LID_OPEN_ANGLE), 1.0);
        // Out of range readings clamp.
        assert_eq!(box_lid_fraction(-1.0), 0.0);
        assert_eq!(box_lid_fraction(80.0), 1.0);
    }

    #[test]
    fn the_lid_readout_prints_whole_ends_and_two_decimals_between() {
        assert_eq!(box_lid_text(0.0), "0");
        assert_eq!(box_lid_text(BOX_LID_OPEN_ANGLE), "1");
        assert_eq!(box_lid_text(23.0), "0.35");
    }

    #[test]
    fn the_lid_turns_with_the_blockstates_own_rotation() {
        assert_eq!(box_lid_rotation("east"), 0.0);
        assert_eq!(box_lid_rotation("south"), 90.0);
        assert_eq!(box_lid_rotation("west"), 180.0);
        assert_eq!(box_lid_rotation("north"), 270.0);
        // A facing the block never has: unturned rather than a made-up angle.
        assert_eq!(box_lid_rotation("sideways"), 0.0);
    }
}
