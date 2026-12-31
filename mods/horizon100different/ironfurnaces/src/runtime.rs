// Iron Furnaces: the pure smelting/fuel/upgrade rules of the tiered furnaces.
//
// This file is both the standalone Cargo library and the module injected as
// `crate::game::ironfurnaces`; it must stay free of game types so the tests
// run without staging. The support module does the recipe/item/NBT glue.

/// The three slots the furnace menu shows: input, fuel, output.
pub const INPUT: usize = 0;
pub const FUEL: usize = 1;
pub const OUTPUT: usize = 2;
/// Slots in a furnace.
pub const SLOTS: usize = 3;

/// The cooking recipe family the furnace matches, chosen by the RED augment slot
/// (`checkRecipeType`, `BlockIronFurnaceTileBase.java:220-237`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cooking {
    #[default]
    Smelting,
    Blasting,
    Smoking,
}

impl Cooking {
    /// The vanilla recipe-type id this family asks the game for.
    pub const fn recipe_id(self) -> &'static str {
        match self {
            Self::Smelting => "minecraft:smelting",
            Self::Blasting => "minecraft:blasting",
            Self::Smoking => "minecraft:smoking",
        }
    }
}

/// The cooking family for the item in the RED augment slot: blasting or smoking
/// while its augment sits there, plain smelting for anything else.
pub fn cooking(red_slot: Option<&str>) -> Cooking {
    match red_slot {
        Some("ironfurnaces:augment_blasting") => Cooking::Blasting,
        Some("ironfurnaces:augment_smoking") => Cooking::Smoking,
        _ => Cooking::Smelting,
    }
}

/// The `type` block-state value the RED augment selects (`getStateType`,
/// `BlockIronFurnaceTileBase.java:1642-1651`): `"1"` while the smoking augment sits in the
/// red slot, `"2"` for the blasting one, `"0"` otherwise. Every furnace block declares the
/// property 0..2 and its blockstate maps the value to the smoke/blast models.
pub fn state_type(red_slot: Option<&str>) -> &'static str {
    match red_slot {
        Some("ironfurnaces:augment_smoking") => "1",
        Some("ironfurnaces:augment_blasting") => "2",
        _ => "0",
    }
}

/// What a right click on a furnace with `held` in the main hand does to the `jovial`
/// holiday state (`BlockIronFurnaceBase.useWithoutItem`, `:124-128`): the spooky item
/// sets 1, the xmas item 2 (both only while not sneaking), and a sneaking empty hand
/// resets 0. `None` for every other click, which opens the furnace's menu instead.
///
/// The jar's `interactJovial` guard (`:186-200`) is `!(isSpooky || !isXmas || !isEmpty)`,
/// true for every possible stack, so upstream never writes the state; this is the table
/// the fixed guard intends.
pub fn jovial(held: Option<&str>, sneaking: bool) -> Option<u8> {
    if sneaking {
        return held.is_none().then_some(0);
    }
    match held {
        Some("ironfurnaces:item_spooky") => Some(1),
        Some("ironfurnaces:item_xmas") => Some(2),
        _ => None,
    }
}

/// The `jovial` block-state value for a saved int: `"0"`, `"1"` or `"2"`, clamped to the
/// property's declared range (`IntegerProperty.create("jovial", 0, 2)`).
pub fn state_jovial(saved: i32) -> &'static str {
    match saved.clamp(0, 2) {
        1 => "1",
        2 => "2",
        _ => "0",
    }
}

/// The GREEN augment slot's family: the two augments `getCookTime()`
/// (`BlockIronFurnaceTileBase.java:239-254`) treats specially. One item per slot, so at
/// most one applies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Green {
    #[default]
    None,
    Speed,
    Fuel,
}

/// The GREEN-slot family for an item id: speed or fuel while its augment sits there,
/// none for anything else.
pub fn green(green_slot: Option<&str>) -> Green {
    match green_slot {
        Some("ironfurnaces:augment_speed") => Green::Speed,
        Some("ironfurnaces:augment_fuel") => Green::Fuel,
        _ => Green::None,
    }
}

/// The generator's fuel slot in the furnace container (`GENERATOR_FUEL`,
/// `BlockIronFurnaceTileBase.java:83`), after the three smelting slots and the three augments.
pub const GENERATOR_FUEL: usize = 6;

/// The BLUE augment slot's mode: the jar's `isFurnace`/`isFactory`/`isGenerator`
/// (`BlockIronFurnaceTileBase.java:2165-2175`), one blue augment at a time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Blue {
    #[default]
    Furnace,
    Factory,
    Generator,
}

/// The BLUE-slot mode for an item id: the factory or generator while its augment sits there,
/// the plain furnace for anything else.
pub fn blue(blue_slot: Option<&str>) -> Blue {
    match blue_slot {
        Some("ironfurnaces:augment_factory") => Blue::Factory,
        Some("ironfurnaces:augment_generator") => Blue::Generator,
        _ => Blue::Furnace,
    }
}

/// `getGeneration()` (`BlockIronFurnaceTileBase.java:350-388`): the tier's RF per tick, doubled
/// while the GREEN slot holds the speed augment and cut to three quarters (Java's
/// `(int) (rf * 0.75)`, truncating) for the fuel one.
pub fn generation(base_rf: u32, green: Green) -> u32 {
    match green {
        Green::Speed => base_rf.saturating_mul(2),
        Green::Fuel => (f64::from(base_rf) * 0.75) as u32,
        Green::None => base_rf,
    }
}

/// The GREEN rule at the end of `getGeneratorBurn()` (`BlockIronFurnaceTileBase.java:424-431`):
/// the branch's burn units halved by the speed augment and doubled by the fuel one (Java int
/// math; a one-unit burn halves to zero, which the caller reads as "no burn").
pub fn generator_burn(raw_burn: u32, green: Green) -> u32 {
    match green {
        Green::Speed => raw_burn / 2,
        Green::Fuel => raw_burn.saturating_mul(2),
        Green::None => raw_burn,
    }
}

/// `getSmokingBurnTime` (`BlockIronFurnaceTileBase.java:401-410`): a food item's nutrition
/// times 800 burn units, and nothing for a non-food (or a food with no nutrition).
pub fn smoking_burn(nutrition: i32) -> u32 {
    (nutrition.max(0) as u32).saturating_mul(800)
}

/// The burn units `getGeneratorBurn()` (`BlockIronFurnaceTileBase.java:412-436`) starts from
/// before the GREEN rule: the fuel's burn time in the plain mode, a food's smoking burn while
/// the smoking augment is in RED, or the mod's `GeneratorRecipe` energy over twenty while the
/// blasting augment is (`:418-419`; `recipe_energy` is the matched recipe's energy, `None`
/// when no `ironfurnaces:generator_blasting` recipe matches the fuel).
pub fn generator_raw_burn(
    cooking: Cooking,
    fuel_time: u32,
    nutrition: i32,
    recipe_energy: Option<u32>,
) -> u32 {
    match cooking {
        Cooking::Smoking => smoking_burn(nutrition),
        // Java int division, as the jar's `energy / 20`: a sub-twenty energy is no burn.
        Cooking::Blasting => recipe_energy.map_or(0, |energy| energy / 20),
        Cooking::Smelting => fuel_time,
    }
}

/// The generator mode's saved state: the burn left in twentieths of a tick (the jar keeps a
/// `double generatorBurn` in ticks and subtracts `generation / 20` each tick, so one unit per
/// RF/tick is exact) and the FE buffer, which is the energy capability's saved `energy` int.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Generator {
    pub burn: i32,
    pub energy: i32,
}

/// What one generator tick did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GeneratorStep {
    /// A fuel item is consumed this tick (the slot must be decremented).
    pub consume_fuel: bool,
    /// RF added to the buffer this tick.
    pub generated: u32,
    /// The burn units the consumed fuel started with (the flame's denominator); 0 when no
    /// fuel was consumed.
    pub started: i32,
}

/// One tick of the jar's generator branch (`BlockIronFurnaceTileBase.java:936-980`): while the
/// buffer has room, light the fuel in the generator slot and turn it into RF. The burn is
/// `raw_burn * 20` units, so one fuel item yields exactly `raw_burn * 20` RF (the jar's
/// double bookkeeping plus its `gottenRF` correction comes to the same total); a full buffer
/// stops everything and leaves the fuel in its slot. `raw_burn` is the selected red branch's
/// burn units before the GREEN rule (`generator_raw_burn`).
pub fn generator_tick(
    state: &mut Generator,
    raw_burn: u32,
    generation: u32,
    capacity: i32,
    green: Green,
) -> GeneratorStep {
    let mut step = GeneratorStep::default();
    if generation == 0 || state.energy >= capacity {
        return step;
    }
    if state.burn <= 0 && raw_burn > 0 {
        let burn = generator_burn(raw_burn, green);
        if burn > 0 {
            // Ticks to twentieths: the jar's `generatorBurn` is a tick count in a double and
            // each tick subtracts `generation / 20`, so one RF/tick is one unit here.
            state.burn = (burn * 20) as i32;
            step.consume_fuel = true;
            step.started = state.burn;
        }
    }
    if state.burn > 0 {
        let room = (capacity - state.energy).max(0) as u32;
        let made = generation.min(state.burn as u32).min(room);
        state.energy += made as i32;
        state.burn -= made as i32;
        step.generated = made;
    }
    step
}

/// Whether the generator fuel slot takes this item: only while the generator augment is in
/// BLUE, and only an item with burn units - the jar's `IisItemValidForSlot` generator branch
/// (`BlockIronFurnaceTileBase.java:2002-2016`), which asks the selected red branch (fuel burn
/// time, food nutrition or the `GeneratorRecipe`). `raw_burn` is that branch's answer.
pub fn generator_fuel_fits(blue: Blue, raw_burn: u32) -> bool {
    blue == Blue::Generator && raw_burn > 0
}

/// What one generator's push may offer one neighbour (`energyOut()`,
/// `BlockIronFurnaceTileBase.java:1216-1244`): the jar offers
/// `min(energyStorage.getMaxExtract(), getEnergy())` to every neighbour whose handler
/// `canReceive()` and is not full (`other.getEnergyStored() < other.getMaxEnergyStored()`),
/// and the target's `receiveEnergy` clamps the rest. This rule answers the same offer
/// clamped to the neighbour's room, 0 when the neighbour is full or the source empty.
pub fn generator_push(
    energy: i32,
    max_extract: i32,
    target_amount: i32,
    target_capacity: i32,
) -> u32 {
    let room = target_capacity.saturating_sub(target_amount);
    let offer = energy.max(0).min(max_extract.max(0));
    u32::try_from(offer.min(room)).unwrap_or(0)
}

/// The nine furnace tiers the jar's rainbow check demands, in its check order
/// (`BlockIronFurnaceTileBase.java:729-737` calls `rainbowCheckFurnaceTiers` for iron, gold,
/// diamond, emerald, obsidian, crystal, netherite, copper, silver): one generating furnace of
/// each. The modded tiers and the million furnace itself are not part of the check.
pub const RAINBOW_CHECK_TIERS: [Tier; 9] = [
    Tier::Iron,
    Tier::Gold,
    Tier::Diamond,
    Tier::Emerald,
    Tier::Obsidian,
    Tier::Crystal,
    Tier::Netherite,
    Tier::Copper,
    Tier::Silver,
];

/// `Config.rainbow_furnace.rainbow_generation` (`Config.java:262-264`, default 50,000): the FE
/// per tick `rainbowEnergyOut()` (`BlockIronFurnaceTileBase.java:1188-1213`) hands to the
/// rainbow furnace's output neighbours, split among them. The million furnace's own generator
/// rate is a different config (`rainbow_furnace.generation`, :153-155 = 2,000 RF/t,
/// [`Tier::Million`]'s `generation`).
pub const RAINBOW_GENERATION: u32 = 50_000;

/// What the rainbow scan saw among the owner's listed furnaces.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RainbowScan {
    /// One flag per [`RAINBOW_CHECK_TIERS`] entry, in that order: a listed furnace of the tier
    /// is generating (`rainbowCheckFurnaceTiers`, :615: `generatorBurn > 0 && energy < capacity`).
    pub tiers_generating: [bool; 9],
    /// Generator-mode million furnaces, the ticking one included (the jar's `rainbowGens`,
    /// :713-727; the ticking one cannot read itself at this pin, so its caller counts it).
    pub million_generators: u32,
}

impl RainbowScan {
    /// Count one listed furnace: it feeds its tier's check while generating, and the million
    /// count while it is a generator-mode million furnace (`isGenerator()`).
    pub fn see(&mut self, tier: Tier, generating: bool, generator_mode: bool) {
        if tier == Tier::Million {
            if generator_mode {
                self.million_generators += 1;
            }
            return;
        }
        if let Some(index) = RAINBOW_CHECK_TIERS
            .iter()
            .position(|checked| *checked == tier)
            && generating
        {
            self.tiers_generating[index] = true;
        }
    }
}

/// The jar's rainbow condition (`BlockIronFurnaceTileBase.java:713-738`): at most one
/// generator-mode million furnace, and one generating furnace of each checked tier.
pub fn rainbow_ready(scan: &RainbowScan) -> bool {
    scan.million_generators <= 1 && scan.tiers_generating.iter().all(|generating| *generating)
}

/// The FE one of `targets` output neighbours receives per tick (`rainbowEnergyOut`,
/// `:1204-1207`): the configured total split evenly with Java's int division, 0 with no target.
pub fn rainbow_split(total: u32, targets: u32) -> u32 {
    total.checked_div(targets).unwrap_or(0)
}

/// `rainbowCheckFurnaceTiers`'s per-furnace test (`:615`): burning and not yet full.
pub fn rainbow_generating(burn: i32, energy: i32, capacity: i32) -> bool {
    burn > 0 && energy < capacity
}

/// The jar's per-player furnace list (`Registration.java:100`, the `furnaces_list`
/// attachment): the positions a player placed, added by `BlockIronFurnaceBase.setPlacedBy`
/// (`:106`) and dropped for a broken million furnace by `onRemove` (`:288-292`). The rainbow
/// check scans it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FurnaceList(Vec<[i32; 3]>);

impl FurnaceList {
    /// Take positions back from the saved form.
    pub fn from_entries(entries: Vec<[i32; 3]>) -> Self {
        Self(entries)
    }

    /// Add a placed furnace, as the jar's `furnacesList.add(pos)`: a `List`, so a re-place
    /// without a break keeps both entries.
    pub fn add(&mut self, at: [i32; 3]) {
        self.0.push(at);
    }

    /// Drop a broken furnace's position, as the jar's `furnacesList.remove(pos)` does.
    /// True when something was dropped.
    pub fn remove(&mut self, at: [i32; 3]) -> bool {
        let before = self.0.len();
        self.0.retain(|entry| *entry != at);
        self.0.len() != before
    }

    /// The positions, in order, for the rainbow scan.
    pub fn entries(&self) -> &[[i32; 3]] {
        &self.0
    }
}

/// A UUID as Java's NBT `putUUID` writes it (`BlockIronFurnaceTileBase.java:1867` saves the
/// million furnace's `Owner`): four ints, the most significant long's high and low halves then
/// the least significant long's.
pub fn uuid_int_parts(uuid: u128) -> [i32; 4] {
    let most = (uuid >> 64) as u64;
    let least = uuid as u64;
    [
        (most >> 32) as u32 as i32,
        most as u32 as i32,
        (least >> 32) as u32 as i32,
        least as u32 as i32,
    ]
}

/// The UUID a saved `Owner` int array names; `None` for anything but Java's four ints.
pub fn uuid_from_int_parts(parts: [i32; 4]) -> u128 {
    let most = (u64::from(parts[0] as u32) << 32) | u64::from(parts[1] as u32);
    let least = (u64::from(parts[2] as u32) << 32) | u64::from(parts[3] as u32);
    (u128::from(most) << 64) | u128::from(least)
}

/// The factory's six parallel input slots (`FACTORY_INPUT`, `BlockIronFurnaceTileBase.java:84`).
pub const FACTORY_INPUT: [usize; 6] = [7, 8, 9, 10, 11, 12];
/// The output slot beside each factory input (`slot + 6`, `BlockIronFurnaceTileBase.java:1722`).
pub const FACTORY_OUTPUT: [usize; 6] = [13, 14, 15, 16, 17, 18];
/// The container's slots with the factory: 0-5 (smelting and augments), the generator's fuel 6,
/// six factory inputs and six factory outputs (`super(tileentitytypeIn, pos, state, 19)`).
pub const CONTAINER_SLOTS: usize = 19;

/// One factory slot's saved state: its cook progress, its total and the FE spent on the current
/// item (the jar's `factoryCookTime[i]`, `factoryTotalCookTime[i]` and `usedRF[i]`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FactorySlot {
    pub cook: i32,
    pub total: i32,
    pub used: i32,
}

/// What one factory slot's tick did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FactoryStep {
    /// The slot finished an item: its input is consumed into the output beside it.
    pub smelt: bool,
}

/// The factory input indexes this furnace runs (`BlockIronFurnaceTileBase.java:845-846`):
/// `start..size` over [`FACTORY_INPUT`] - indexes 2..4 at energy tier 0 (two slots), 1..5 at
/// tier 1 (four) and 0..6 at tier 2 (six).
pub fn factory_range(tier: Tier) -> std::ops::Range<usize> {
    match tier.energy_tier() {
        0 => 2..4,
        1 => 1..5,
        _ => 0..6,
    }
}

/// The cook/total each of the six factory progress entries reports: the tier's active slots
/// keep their saved pair, every slot outside [`factory_range`] reads `(0, 0)`. The tick only
/// ever cooks the active range (`BlockIronFurnaceTileBase.java:845-846`), so a saved key on an
/// inactive slot is not progress and the readout must not present it as such.
pub fn factory_progress(tier: Tier, saved: [(i32, i32); 6]) -> [(i32, i32); 6] {
    let range = factory_range(tier);
    std::array::from_fn(|index| {
        if range.contains(&index) {
            saved[index]
        } else {
            (0, 0)
        }
    })
}

/// The slots the jar's comparator counts in factory mode (`getComparatorInputOverride`,
/// `BlockIronFurnaceBase.java:305-343`): the active factory inputs and the output beside each,
/// tier-gated exactly like [`factory_range`]. Tier 0 counts four, tier 1 eight, tier 2 twelve.
/// The list is the jar's own order; the fullness sum does not depend on it.
pub fn factory_comparator_slots(tier: Tier) -> &'static [usize] {
    // The jar's list, tier by tier (`:311-334`): the active inputs and the output beside each.
    const TIER_0: [usize; 4] = [9, 10, 15, 16];
    const TIER_1: [usize; 8] = [9, 10, 15, 16, 8, 11, 14, 17];
    const TIER_2: [usize; 12] = [9, 10, 15, 16, 8, 11, 14, 17, 7, 12, 13, 18];
    match tier.energy_tier() {
        0 => &TIER_0,
        1 => &TIER_1,
        _ => &TIER_2,
    }
}

/// The FE one factory item costs (`BlockIronFurnaceTileBase.java:859-862`): the recipe's cooking
/// time x 20, doubled while the speed augment sits in GREEN and halved for the fuel one.
pub fn factory_energy(recipe_time: u32, green: Green) -> u32 {
    let energy = recipe_time.saturating_mul(20);
    match green {
        Green::None => energy,
        Green::Speed => energy.saturating_mul(2),
        Green::Fuel => energy / 2,
    }
}

/// The cook total of one factory slot (`getFactoryCookTime`, `BlockIronFurnaceTileBase.java:
/// 273-288`): the tier's scaled cook time with the GREEN augment's rule, at least one tick.
pub fn factory_cook_time(base_ticks: u32, recipe_time: u32, green: Green) -> u32 {
    cook_total(base_ticks, recipe_time, green)
}

/// One tick of one factory slot (`BlockIronFurnaceTileBase.java:855-886`) with the FE buffer's
/// amount: `recipe_time` is the slot input's cooking recipe in the RED family, `output_ok`
/// whether the output slot beside it can take the result. A slot starts only when the buffer
/// holds the item's whole cost, and once started it keeps cooking even at 0 FE (the jar's
/// `|| factoryCookTime[i] > 0`, with `FEnergyStorage` clamping at 0).
pub fn factory_tick(
    slot: &mut FactorySlot,
    energy: &mut i32,
    recipe_time: Option<u32>,
    has_input: bool,
    output_ok: bool,
    base_ticks: u32,
    green: Green,
) -> FactoryStep {
    let mut step = FactoryStep::default();
    if !has_input {
        // `:887-888`: an empty slot's cook is dropped; the buffer is untouched.
        slot.cook = 0;
        return step;
    }
    // `:852-854`: the total follows getFactoryCookTime(slot), which is max(1, …) for an item
    // (a slot with no recipe totals one tick and never cooks).
    let total = recipe_time
        .map_or(1, |time| factory_cook_time(base_ticks, time, green))
        .max(1);
    slot.total = total as i32;
    let Some(recipe_time) = recipe_time else {
        return step;
    };
    if !output_ok {
        // `canFactorySmelt` is false: the jar touches neither cook nor energy, so the
        // progress waits for room instead of resetting.
        return step;
    }
    let cost = factory_energy(recipe_time, green);
    if *energy < cost as i32 && slot.cook <= 0 {
        return step;
    }
    slot.cook += 1;
    let per_tick = (cost / total) as i32;
    slot.used = slot.used.saturating_add(per_tick);
    *energy = (*energy - per_tick).max(0);
    if slot.cook >= slot.total.max(1) {
        slot.cook = 0;
        // `:872-876`: the slot pays for the whole item even when the per-tick division
        // rounded it down.
        if slot.used < cost as i32 {
            *energy = (*energy - (cost as i32 - slot.used)).max(0);
        }
        slot.used = 0;
        slot.total = total as i32;
        step.smelt = true;
    }
    step
}

/// One factory input as the auto-split sees it: an item identity (the caller assigns the same
/// value to every stack of the same item) and the stack's count; `None` is an empty slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SplitItem {
    pub item: u32,
    pub count: i32,
}

/// The jar's `split(fullCheck, start, size)` over the tier's active factory inputs
/// (`BlockIronFurnaceTileBase.java:540`, with `fillEmptySlots` at `:504` and `getSplitCounts` at
/// `:467`): one input's items are handed to the empty inputs, then every input holding the item
/// the last non-empty slot held is evened out. `full_check` is the jar's call after a slot
/// finishes, which skips the "is any slot empty" early return. Returns whether any count changed.
pub fn auto_split(slots: &mut [Option<SplitItem>], full_check: bool) -> bool {
    let before = slots.to_vec();
    // `:547-552`: nothing to spread into (the jar returns before reading any item).
    if !full_check && slots.iter().all(|slot| slot.is_some()) {
        return false;
    }
    // `:553-557`: the item to split is the last non-empty slot's (the loop has no break).
    let last = slots.iter().rev().flatten().next().copied();
    let target = match last {
        Some(target) => target,
        None => return false,
    };
    fill_empty_slots(slots);
    let mut mapped: Vec<usize> = Vec::new();
    for (index, slot) in slots.iter().enumerate() {
        if slot.is_some_and(|slot| slot.item == target.item) {
            mapped.push(index);
        }
    }
    if mapped.is_empty() {
        return false;
    }
    let mut sum = 0;
    for index in &mapped {
        sum += slots[*index].map_or(0, |slot| slot.count);
    }
    let len = i32::try_from(mapped.len()).unwrap_or(1);
    let splitted = f64::from(sum) / f64::from(len);
    let mut split: Vec<i32> = Vec::with_capacity(mapped.len());
    if sum % len == 0 {
        split.resize(mapped.len(), sum / len);
    } else {
        // `:481-490`: one extra item to each of the first `sum % len` entries in map order,
        // the rest the truncated average. For these small Integer keys the Java HashMap
        // iterates in ascending slot order, which is the order `mapped` keeps.
        let mut leftover = sum % len;
        for _ in 0..mapped.len() {
            if leftover > 0 {
                leftover -= 1;
                split.push(splitted.ceil() as i32);
            } else {
                split.push(splitted as i32);
            }
        }
    }
    for (index, count) in mapped.into_iter().zip(split) {
        if let Some(slot) = slots[index].as_mut() {
            slot.count = count;
        }
    }
    *slots != before
}

/// `fillEmptySlots` (`BlockIronFurnaceTileBase.java:504`): the first input holding more than one
/// item gives one to every empty input, ascending, and never shrinks itself to nothing.
fn fill_empty_slots(slots: &mut [Option<SplitItem>]) {
    let mut empty = 0;
    for slot in slots.iter() {
        if slot.is_none() {
            empty += 1;
        }
    }
    if empty == 0 {
        return;
    }
    let mut source = None;
    for (index, slot) in slots.iter().enumerate() {
        if slot.is_some_and(|slot| slot.count > 1) {
            source = Some((index, slot.map_or(0, |slot| slot.count)));
            break;
        }
    }
    let (source, count) = match source {
        Some(found) => found,
        None => return,
    };
    let mut amount = empty;
    if amount >= count {
        amount = count - 1;
    }
    let item = slots[source].map_or(0, |slot| slot.item);
    if let Some(slot) = slots[source].as_mut() {
        slot.count -= amount;
    }
    for slot in slots.iter_mut() {
        if amount == 0 {
            break;
        }
        if slot.is_none() {
            *slot = Some(SplitItem { item, count: 1 });
            amount -= 1;
        }
    }
}

/// The thirteen tiers ported here. Silver and the three modded tiers
/// (allthemodium, vibranium, unobtainium — voltzz900's PR #2 on
/// `AdLf0208/iron_furnaces`) are crafted from other mods' metals; the
/// rainbow (million) furnace is the jar's `BlockMillionFurnace`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    Copper,
    Iron,
    Gold,
    Diamond,
    Emerald,
    Obsidian,
    Crystal,
    Netherite,
    Silver,
    Allthemodium,
    Vibranium,
    Unobtainium,
    Million,
}

impl Tier {
    pub const ALL: [Tier; 13] = [
        Tier::Copper,
        Tier::Iron,
        Tier::Gold,
        Tier::Diamond,
        Tier::Emerald,
        Tier::Obsidian,
        Tier::Crystal,
        Tier::Netherite,
        Tier::Silver,
        Tier::Allthemodium,
        Tier::Vibranium,
        Tier::Unobtainium,
        Tier::Million,
    ];

    /// The tier of a block name (`ironfurnaces:iron_furnace`).
    pub fn from_block(block: &str) -> Option<Tier> {
        Tier::ALL.into_iter().find(|tier| tier.block_id() == block)
    }

    /// The tier's block id.
    pub fn block_id(self) -> &'static str {
        match self {
            Tier::Copper => "ironfurnaces:copper_furnace",
            Tier::Iron => "ironfurnaces:iron_furnace",
            Tier::Gold => "ironfurnaces:gold_furnace",
            Tier::Diamond => "ironfurnaces:diamond_furnace",
            Tier::Emerald => "ironfurnaces:emerald_furnace",
            Tier::Obsidian => "ironfurnaces:obsidian_furnace",
            Tier::Crystal => "ironfurnaces:crystal_furnace",
            Tier::Netherite => "ironfurnaces:netherite_furnace",
            Tier::Silver => "ironfurnaces:silver_furnace",
            Tier::Allthemodium => "ironfurnaces:allthemodium_furnace",
            Tier::Vibranium => "ironfurnaces:vibranium_furnace",
            Tier::Unobtainium => "ironfurnaces:unobtainium_furnace",
            Tier::Million => "ironfurnaces:million_furnace",
        }
    }

    /// Ticks to smelt a 200-tick recipe, as `Config.<tier>FurnaceSpeed` ships.
    pub fn base_ticks(self) -> u32 {
        match self {
            Tier::Copper => 180,
            Tier::Iron => 160,
            Tier::Gold => 120,
            Tier::Diamond => 80,
            Tier::Emerald => 40,
            Tier::Obsidian => 20,
            Tier::Crystal => 40,
            Tier::Netherite => 5,
            Tier::Silver => 140,
            Tier::Allthemodium => 5,
            Tier::Vibranium => 3,
            Tier::Unobtainium => 1,
            Tier::Million => 20,
        }
    }

    /// The lowercase name used in commands and the menu title.
    pub fn label(self) -> &'static str {
        match self {
            Tier::Copper => "copper",
            Tier::Iron => "iron",
            Tier::Gold => "gold",
            Tier::Diamond => "diamond",
            Tier::Emerald => "emerald",
            Tier::Obsidian => "obsidian",
            Tier::Crystal => "crystal",
            Tier::Netherite => "netherite",
            Tier::Silver => "silver",
            Tier::Allthemodium => "allthemodium",
            Tier::Vibranium => "vibranium",
            Tier::Unobtainium => "unobtainium",
            Tier::Million => "million",
        }
    }

    /// `Config.<tier>FurnaceGeneration`: the RF per tick the generator mode makes.
    pub fn generation(self) -> u32 {
        match self {
            Tier::Copper => 40,
            Tier::Iron => 40,
            Tier::Gold => 160,
            Tier::Diamond => 240,
            Tier::Emerald => 320,
            Tier::Obsidian => 500,
            Tier::Crystal => 360,
            Tier::Netherite => 1000,
            Tier::Silver => 100,
            Tier::Allthemodium => 2000,
            Tier::Vibranium => 3000,
            Tier::Unobtainium => 5000,
            // Config.java:153-155 `rainbow_furnace.generation`.
            Tier::Million => 2000,
        }
    }

    /// `Config.<tier>FurnaceTier`: the energy tier (`Config.java:180-218`) - 0 for copper and
    /// iron, 1 for gold and silver, 2 for every other furnace. It sizes the FE buffer and decides
    /// how many factory slots the furnace runs (`BlockIronFurnaceTileBase.java:845-846`).
    pub fn energy_tier(self) -> u8 {
        match self {
            Tier::Copper | Tier::Iron => 0,
            Tier::Gold | Tier::Silver => 1,
            Tier::Diamond
            | Tier::Emerald
            | Tier::Obsidian
            | Tier::Crystal
            | Tier::Netherite
            | Tier::Allthemodium
            | Tier::Vibranium
            | Tier::Unobtainium
            // Config.java:216-218 `million_furnace.tier` default 2.
            | Tier::Million => 2,
        }
    }

    /// `getCapacityFromTier()` (`BlockIronFurnaceTileBase.java:1180-1186`) with the jar's
    /// per-furnace tier defaults: the FE buffer's capacity.
    pub fn energy_capacity(self) -> i32 {
        match self.energy_tier() {
            // Tier 0: iron and copper (Config.java:168-170, :182-186).
            0 => 80_000,
            // Tier 1: gold and silver (Config.java:172-174, :188-202).
            1 => 200_000,
            // Tier 2: everything else (Config.java:176-178, :192-218, :303-313).
            _ => 1_000_000,
        }
    }
}

/// The upgrade item that turns one furnace into another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Upgrade {
    pub item: &'static str,
    pub from: &'static str,
    pub to: &'static str,
}

/// Every upgrade whose two ends are ported here, in the jar's registration
/// order. `minecraft:furnace` is the vanilla furnace.
pub const UPGRADES: [Upgrade; 16] = [
    Upgrade {
        item: "ironfurnaces:upgrade_iron",
        from: "minecraft:furnace",
        to: "ironfurnaces:iron_furnace",
    },
    Upgrade {
        item: "ironfurnaces:upgrade_gold",
        from: "ironfurnaces:iron_furnace",
        to: "ironfurnaces:gold_furnace",
    },
    Upgrade {
        item: "ironfurnaces:upgrade_diamond",
        from: "ironfurnaces:gold_furnace",
        to: "ironfurnaces:diamond_furnace",
    },
    Upgrade {
        item: "ironfurnaces:upgrade_emerald",
        from: "ironfurnaces:diamond_furnace",
        to: "ironfurnaces:emerald_furnace",
    },
    Upgrade {
        item: "ironfurnaces:upgrade_obsidian",
        from: "ironfurnaces:emerald_furnace",
        to: "ironfurnaces:obsidian_furnace",
    },
    Upgrade {
        item: "ironfurnaces:upgrade_crystal",
        from: "ironfurnaces:diamond_furnace",
        to: "ironfurnaces:crystal_furnace",
    },
    Upgrade {
        item: "ironfurnaces:upgrade_netherite",
        from: "ironfurnaces:obsidian_furnace",
        to: "ironfurnaces:netherite_furnace",
    },
    Upgrade {
        item: "ironfurnaces:upgrade_copper",
        from: "minecraft:furnace",
        to: "ironfurnaces:copper_furnace",
    },
    Upgrade {
        item: "ironfurnaces:upgrade_obsidian2",
        from: "ironfurnaces:crystal_furnace",
        to: "ironfurnaces:obsidian_furnace",
    },
    Upgrade {
        item: "ironfurnaces:upgrade_iron2",
        from: "ironfurnaces:copper_furnace",
        to: "ironfurnaces:iron_furnace",
    },
    // PR #2's six, appended so the harness chain's first match for a source
    // block is unchanged (copper→iron, iron→gold) for the existing legs.
    Upgrade {
        item: "ironfurnaces:upgrade_silver",
        from: "ironfurnaces:copper_furnace",
        to: "ironfurnaces:silver_furnace",
    },
    Upgrade {
        item: "ironfurnaces:upgrade_silver2",
        from: "ironfurnaces:iron_furnace",
        to: "ironfurnaces:silver_furnace",
    },
    Upgrade {
        item: "ironfurnaces:upgrade_gold2",
        from: "ironfurnaces:silver_furnace",
        to: "ironfurnaces:gold_furnace",
    },
    Upgrade {
        item: "ironfurnaces:upgrade_allthemodium",
        from: "ironfurnaces:netherite_furnace",
        to: "ironfurnaces:allthemodium_furnace",
    },
    Upgrade {
        item: "ironfurnaces:upgrade_vibranium",
        from: "ironfurnaces:allthemodium_furnace",
        to: "ironfurnaces:vibranium_furnace",
    },
    Upgrade {
        item: "ironfurnaces:upgrade_unobtainium",
        from: "ironfurnaces:vibranium_furnace",
        to: "ironfurnaces:unobtainium_furnace",
    },
];

/// The block an upgrade item turns `source` into, or none when the item does
/// not fit that block.
pub fn upgrade_target(source: &str, held_item: &str) -> Option<&'static str> {
    UPGRADES
        .iter()
        .find(|upgrade| upgrade.item == held_item && upgrade.from == source)
        .map(|upgrade| upgrade.to)
}

/// `getCookTime`'s speed for a recipe: the tier's 200-tick base scaled to the
/// recipe's own time, at least one tick (`regular / (200.0 / recipe_time)`).
pub fn cook_ticks(base_ticks: u32, recipe_time: u32) -> u32 {
    // Upstream computes this in `f64`, then casts (truncating); keep that so a
    // value like 2.9999999999999996 stays 2, as Java's `(int)` does.
    let ticks = f64::from(base_ticks) / (200.0 / f64::from(recipe_time));
    ticks.max(1.0) as u32
}

/// `furnaceBurnTime = fuel_time * getCookTime() / 200`.
pub fn fuel_burn_ticks(fuel_time: u32, cook_ticks: u32) -> u32 {
    ((u64::from(fuel_time) * u64::from(cook_ticks)) / 200) as u32
}

/// The cook total one recipe takes: [`cook_ticks`], then the GREEN augment's rule. Upstream
/// (`getCookTime`, `BlockIronFurnaceTileBase.java:239-254`) applies it to the already-scaled
/// speed, so it comes after the recipe scaling and truncates as Java's `(int)` does: the
/// speed augment halves it, the fuel augment raises it by a quarter (rounded up).
fn cook_total(base_ticks: u32, recipe_time: u32, green: Green) -> u32 {
    let ticks = cook_ticks(base_ticks, recipe_time);
    match green {
        Green::None => ticks,
        // `speed = Math.max(1, speed / 2)` - Java's integer division.
        Green::Speed => (ticks / 2).max(1),
        // `speed = Math.max(1, (int) Math.ceil(speed * 1.25))`; 1.25 = 5/4 exactly, so
        // ceil(5n/4) in integers is the same number.
        Green::Fuel => ticks.saturating_mul(5).div_ceil(4).max(1),
    }
}

/// The burn one fuel item gives: [`fuel_burn_ticks`], doubled by the fuel augment and halved
/// by the speed one, in Java's int order (`BlockIronFurnaceTileBase.java:1076-1092`):
/// `(fuel * cook / 200) * 2`, never `fuel * cook * 2 / 200`.
fn augmented_burn(fuel_time: u32, cook_time: u32, green: Green) -> u32 {
    let burn = fuel_burn_ticks(fuel_time, cook_time);
    match green {
        Green::None => burn,
        Green::Speed => burn / 2,
        Green::Fuel => burn.saturating_mul(2),
    }
}

/// The saved furnace state (`BurnTime`, `BurnTimeTotal`, `CookTime`,
/// `CookTimeTotal`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub burn: i32,
    pub burn_total: i32,
    pub progress: i32,
    pub total: i32,
}

impl State {
    pub fn is_burning(self) -> bool {
        self.burn > 0
    }
}

/// What one tick asks the glue to do, besides the state change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Step {
    /// A fuel item is consumed this tick (the slot must be decremented).
    pub consume_fuel: bool,
    /// The input smelts this tick (one item consumed into the output).
    pub smelt: bool,
}

/// One tick's inputs, as the glue read them from the world.
#[derive(Clone, Copy, Debug)]
pub struct Tick {
    /// The tier's 200-tick base.
    pub base_ticks: u32,
    /// Whether the input slot holds an item.
    pub has_input: bool,
    /// The matched recipe's own cooking time, `None` without a recipe.
    pub recipe_time: Option<u32>,
    /// Vanilla burn time of the fuel slot's item, 0 without fuel.
    pub fuel_time: u32,
    /// The output can take one more result (`canSmelt`'s output test).
    pub output_ok: bool,
    /// The GREEN augment slot's family: upstream halves or quarter-raises the cook time for
    /// speed or fuel (`getCookTime`, `BlockIronFurnaceTileBase.java:239-254`).
    pub green: Green,
}

/// `AbstractFurnaceBlockEntity.serverTick`'s furnace branch.
pub fn tick(state: &mut State, input: Tick) -> Step {
    let mut step = Step::default();
    if state.burn > 0 {
        state.burn -= 1;
    }
    // `if (totalCookTime != getCookTime()) totalCookTime = getCookTime();`
    if let Some(recipe_time) = input.recipe_time {
        state.total = cook_total(input.base_ticks, recipe_time, input.green) as i32;
    }
    let burning = state.burn > 0;
    let valid = input.has_input && input.recipe_time.is_some() && input.output_ok;
    if burning || (input.fuel_time > 0 && input.has_input) {
        if !burning && valid {
            let cook_time = state.total.max(1) as u32;
            let burn = augmented_burn(input.fuel_time, cook_time, input.green);
            if burn > 0 {
                state.burn = burn as i32;
                state.burn_total = burn as i32;
                step.consume_fuel = true;
            }
        }
        if state.burn > 0 && valid {
            state.progress += 1;
            if state.progress >= state.total.max(1) {
                state.progress = 0;
                if let Some(recipe_time) = input.recipe_time {
                    state.total = cook_total(input.base_ticks, recipe_time, input.green) as i32;
                }
                step.smelt = true;
            }
        } else {
            state.progress = 0;
        }
    } else if state.burn <= 0 && state.progress > 0 {
        state.progress = (state.progress - 2).clamp(0, state.total.max(0));
    }
    step
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tick_for(state: &mut State, base: u32, recipe: Option<u32>, fuel: u32) -> Step {
        tick(
            state,
            Tick {
                base_ticks: base,
                has_input: true,
                recipe_time: recipe,
                fuel_time: fuel,
                output_ok: true,
                green: Green::None,
            },
        )
    }

    #[test]
    fn the_red_augment_selects_the_cooking_recipe_family() {
        // `checkRecipeType()` (`BlockIronFurnaceTileBase.java:220-237`): BLASTING while an
        // ItemAugmentBlasting sits in RED, SMOKING for ItemAugmentSmoking, SMELTING otherwise.
        // The family is what the recipe lookup asks the game for (26.3 blasting/smoking
        // recipes carry the same 200-tick cooking time as smelting, so the family shows in
        // which input matches, not in a shorter cook).
        assert_eq!(cooking(None), Cooking::Smelting);
        assert_eq!(
            cooking(Some("ironfurnaces:augment_blasting")),
            Cooking::Blasting
        );
        assert_eq!(
            cooking(Some("ironfurnaces:augment_smoking")),
            Cooking::Smoking
        );
        assert_eq!(
            cooking(Some("ironfurnaces:augment_speed")),
            Cooking::Smelting
        );
        assert_eq!(cooking(Some("minecraft:diamond")), Cooking::Smelting);
        assert_eq!(Cooking::Smelting.recipe_id(), "minecraft:smelting");
        assert_eq!(Cooking::Blasting.recipe_id(), "minecraft:blasting");
        assert_eq!(Cooking::Smoking.recipe_id(), "minecraft:smoking");
    }

    #[test]
    fn the_red_augment_selects_the_block_state_type() {
        // `getStateType()` (`BlockIronFurnaceTileBase.java:1642-1651`): the smoking augment in
        // slot 3 shows 1, the blasting one 2, anything else 0. The blockstate uses exactly these
        // strings, so the value is asserted as the property text.
        assert_eq!(state_type(None), "0");
        assert_eq!(state_type(Some("ironfurnaces:augment_smoking")), "1");
        assert_eq!(state_type(Some("ironfurnaces:augment_blasting")), "2");
        assert_eq!(state_type(Some("ironfurnaces:augment_speed")), "0");
        assert_eq!(state_type(Some("minecraft:diamond")), "0");
    }

    #[test]
    fn the_spooky_and_xmas_items_select_the_jovial_state() {
        // `useWithoutItem` (`BlockIronFurnaceBase.java:124-128`): the spooky item sets 1,
        // the xmas item 2 (both only while not sneaking), and a sneaking empty hand resets
        // 0. The jar's `interactJovial` guard is true for every stack (a de Morgan defect),
        // so upstream never writes; this table is the fixed guard's.
        assert_eq!(jovial(Some("ironfurnaces:item_spooky"), false), Some(1));
        assert_eq!(jovial(Some("ironfurnaces:item_xmas"), false), Some(2));
        assert_eq!(jovial(None, true), Some(0));
        assert_eq!(jovial(Some("ironfurnaces:item_spooky"), true), None);
        assert_eq!(jovial(Some("ironfurnaces:item_xmas"), true), None);
        assert_eq!(jovial(None, false), None);
        assert_eq!(jovial(Some("minecraft:stick"), false), None);
        assert_eq!(jovial(Some("minecraft:stick"), true), None);
        // The saved int is written into the 0..2 property, so it is clamped to its range.
        assert_eq!(state_jovial(0), "0");
        assert_eq!(state_jovial(1), "1");
        assert_eq!(state_jovial(2), "2");
        assert_eq!(state_jovial(9), "2");
        assert_eq!(state_jovial(-1), "0");
    }

    #[test]
    fn tier_table_matches_the_upstream_config() {
        assert_eq!(Tier::Copper.base_ticks(), 180);
        assert_eq!(Tier::Iron.base_ticks(), 160);
        assert_eq!(Tier::Gold.base_ticks(), 120);
        assert_eq!(Tier::Diamond.base_ticks(), 80);
        assert_eq!(Tier::Emerald.base_ticks(), 40);
        assert_eq!(Tier::Obsidian.base_ticks(), 20);
        assert_eq!(Tier::Crystal.base_ticks(), 40);
        assert_eq!(Tier::Netherite.base_ticks(), 5);
        assert_eq!(Tier::Silver.base_ticks(), 140);
        assert_eq!(Tier::Allthemodium.base_ticks(), 5);
        assert_eq!(Tier::Vibranium.base_ticks(), 3);
        assert_eq!(Tier::Unobtainium.base_ticks(), 1);
        assert_eq!(Tier::Million.base_ticks(), 20);
    }

    #[test]
    fn the_million_furnace_is_the_rainbow_tier() {
        // The jar's rainbow furnace is `BlockMillionFurnace` (an ordinary orientable
        // furnace). Config.java:216-218 `million_furnace.tier` default 2,
        // :257-259 `rainbow_furnace.speed` default 20 (a 200-tick recipe's base),
        // :153-155 `rainbow_furnace.generation` 2000 RF/tick.
        assert_eq!(
            Tier::from_block("ironfurnaces:million_furnace"),
            Some(Tier::Million)
        );
        assert_eq!(Tier::Million.block_id(), "ironfurnaces:million_furnace");
        assert_eq!(Tier::Million.label(), "million");
        assert_eq!(Tier::Million.base_ticks(), 20);
        assert_eq!(Tier::Million.energy_tier(), 2);
        assert_eq!(Tier::Million.energy_capacity(), 1_000_000);
        assert_eq!(Tier::Million.generation(), 2000);
    }

    #[test]
    fn block_names_map_to_tiers() {
        assert_eq!(
            Tier::from_block("ironfurnaces:iron_furnace"),
            Some(Tier::Iron)
        );
        assert_eq!(
            Tier::from_block("ironfurnaces:netherite_furnace"),
            Some(Tier::Netherite)
        );
        assert_eq!(Tier::from_block("minecraft:furnace"), None);
        assert_eq!(
            Tier::from_block("ironfurnaces:silver_furnace"),
            Some(Tier::Silver)
        );
        assert_eq!(
            Tier::from_block("ironfurnaces:unobtainium_furnace"),
            Some(Tier::Unobtainium)
        );
        assert_eq!(
            Tier::from_block("ironfurnaces:million_furnace"),
            Some(Tier::Million)
        );
    }

    #[test]
    fn cook_time_scales_with_the_recipe_time() {
        // A normal 200-tick smelt takes the tier's base.
        assert_eq!(cook_ticks(160, 200), 160);
        // A 100-tick recipe is half.
        assert_eq!(cook_ticks(160, 100), 80);
        // The result never drops below one tick.
        assert_eq!(cook_ticks(5, 1), 1);
        assert_eq!(cook_ticks(180, 200), 180);
        assert_eq!(cook_ticks(5, 200), 5);
    }

    #[test]
    fn fuel_burn_scales_with_the_cook_time() {
        // Coal (1600) in an iron furnace (160 ticks): 1600*160/200 = 1280.
        assert_eq!(fuel_burn_ticks(1600, 160), 1280);
        // Netherite (5): 1600*5/200 = 40.
        assert_eq!(fuel_burn_ticks(1600, 5), 40);
        // Integer truncation, as Java's int division.
        assert_eq!(fuel_burn_ticks(1600, 3), 24);
    }

    #[test]
    fn the_speed_augment_halves_the_cook_time_and_quarters_the_fuel_it_burns() {
        // Upstream `getCookTime()` halves the already-scaled speed while the GREEN slot
        // holds `ItemAugmentSpeed`, and the burn is `(fuel * cook / 200) / 2`
        // (`BlockIronFurnaceTileBase.java:246-249`, `:1083-1086`): the halved cook time and
        // a second halving of the burn, so speed costs twice the fuel per item.
        let mut state = State::default();
        let step = tick(
            &mut state,
            Tick {
                base_ticks: 160,
                has_input: true,
                recipe_time: Some(200),
                fuel_time: 1600,
                output_ok: true,
                green: Green::Speed,
            },
        );
        assert_eq!(state.total, 80, "iron 160 is halved");
        assert_eq!(state.burn, 320, "burn = (1600 * 80 / 200) / 2");
        assert!(step.consume_fuel);
        // The halving happens after the recipe scaling, then truncates: vibranium 3 on a
        // 400-tick recipe scales to 6 and halves to 3 (a base halved first would give 1).
        let mut state = State::default();
        tick(
            &mut state,
            Tick {
                base_ticks: 3,
                has_input: true,
                recipe_time: Some(400),
                fuel_time: 40,
                output_ok: true,
                green: Green::Speed,
            },
        );
        assert_eq!(state.total, 3);
        // Never below one tick: netherite 5 halves to 2.
        let mut state = State::default();
        tick(
            &mut state,
            Tick {
                base_ticks: 5,
                has_input: true,
                recipe_time: Some(200),
                fuel_time: 40,
                output_ok: true,
                green: Green::Speed,
            },
        );
        assert_eq!(state.total, 2);
    }

    #[test]
    fn the_green_augment_selects_speed_or_fuel() {
        // `getCookTime()` (`BlockIronFurnaceTileBase.java:239-254`) reads GREEN and asks
        // `instanceof ItemAugmentSpeed` / `ItemAugmentFuel`; anything else is the plain rule.
        assert_eq!(green(None), Green::None);
        assert_eq!(green(Some("ironfurnaces:augment_speed")), Green::Speed);
        assert_eq!(green(Some("ironfurnaces:augment_fuel")), Green::Fuel);
        // Only the green family counts here: a red-slot augment in GREEN does nothing.
        assert_eq!(green(Some("ironfurnaces:augment_blasting")), Green::None);
        assert_eq!(green(Some("minecraft:diamond")), Green::None);
    }

    #[test]
    fn the_fuel_augment_raises_the_cook_by_a_quarter_and_doubles_the_burn() {
        // `getCookTime()`: `speed = max(1, ceil(speed * 1.25))` for ItemAugmentFuel; the burn
        // is `(fuel * getCookTime() / 200) * 2` (`BlockIronFurnaceTileBase.java:249-251`,
        // `:1078-1082`). Iron 160 on a 200-tick recipe: cook 200, coal 1600 -> 3200.
        let mut state = State::default();
        let step = tick(
            &mut state,
            Tick {
                base_ticks: 160,
                has_input: true,
                recipe_time: Some(200),
                fuel_time: 1600,
                output_ok: true,
                green: Green::Fuel,
            },
        );
        assert_eq!(state.total, 200, "iron 160 + 25% = 200");
        assert_eq!(state.burn, 3200, "burn = (1600 * 200 / 200) * 2");
        assert!(step.consume_fuel);
        // Java's ceil, not a truncation: netherite 5 -> 7, vibranium 3 -> 4,
        // unobtainium 1 -> 2, diamond 80 -> 100.
        for (base, want) in [(5, 7), (3, 4), (1, 2), (80, 100)] {
            let mut state = State::default();
            tick(
                &mut state,
                Tick {
                    base_ticks: base,
                    has_input: true,
                    recipe_time: Some(200),
                    fuel_time: 40,
                    output_ok: true,
                    green: Green::Fuel,
                },
            );
            assert_eq!(state.total, want, "{base} * 1.25 rounded up");
        }
        // The burn divides before it doubles (Java's int math): netherite 5 with fuel is
        // cook 7, and 100*7/200 = 3, doubled is 6 - not 100*7*2/200 = 7.
        let mut state = State::default();
        tick(
            &mut state,
            Tick {
                base_ticks: 5,
                has_input: true,
                recipe_time: Some(200),
                fuel_time: 100,
                output_ok: true,
                green: Green::Fuel,
            },
        );
        assert_eq!(state.burn, 6);
    }

    #[test]
    fn lights_with_fuel_and_a_valid_recipe() {
        let mut state = State::default();
        let step = tick_for(&mut state, 160, Some(200), 1600);
        assert!(step.consume_fuel, "the fuel item is consumed to light");
        assert!(!step.smelt);
        assert_eq!(state.burn, 1280);
        assert_eq!(state.total, 160);
        // The lighting tick also advances the cooking counter, as upstream.
        assert_eq!(state.progress, 1);
    }

    #[test]
    fn smelts_when_the_cooking_timer_reaches_the_total() {
        let mut state = State {
            burn: 2,
            burn_total: 1280,
            progress: 159,
            total: 160,
        };
        let step = tick_for(&mut state, 160, Some(200), 1600);
        assert!(step.smelt);
        assert!(!step.consume_fuel);
        assert_eq!(state.burn, 1);
        assert_eq!(state.progress, 0);
        assert_eq!(state.total, 160);
    }

    #[test]
    fn no_fuel_does_not_light() {
        let mut state = State::default();
        let step = tick_for(&mut state, 160, Some(200), 0);
        assert!(!step.consume_fuel);
        assert!(!step.smelt);
        assert!(!state.is_burning());
        assert_eq!(state.progress, 0);
    }

    #[test]
    fn no_recipe_resets_the_progress() {
        let mut state = State {
            burn: 100,
            burn_total: 1280,
            progress: 40,
            total: 160,
        };
        let step = tick_for(&mut state, 160, None, 1600);
        assert!(!step.smelt);
        assert_eq!(state.progress, 0);
        assert_eq!(state.burn, 99);
    }

    #[test]
    fn a_blocked_output_resets_the_progress() {
        let mut state = State {
            burn: 100,
            burn_total: 1280,
            progress: 40,
            total: 160,
        };
        let step = tick(
            &mut state,
            Tick {
                base_ticks: 160,
                has_input: true,
                recipe_time: Some(200),
                fuel_time: 1600,
                output_ok: false,
                green: Green::None,
            },
        );
        assert!(!step.smelt);
        assert_eq!(state.progress, 0);
    }

    #[test]
    fn a_stopped_fire_cools_the_progress_by_two() {
        let mut state = State {
            burn: 0,
            burn_total: 0,
            progress: 9,
            total: 160,
        };
        let step = tick(
            &mut state,
            Tick {
                base_ticks: 160,
                has_input: false,
                recipe_time: None,
                fuel_time: 0,
                output_ok: true,
                green: Green::None,
            },
        );
        assert!(!step.smelt);
        assert_eq!(state.progress, 7);
    }

    /// Run one input item (with the recipe and a coal) until it smelts;
    /// returns the tick it smelted on.
    fn ticks_to_first_smelt(tier: Tier) -> u32 {
        let mut state = State::default();
        for tick_no in 1..=2000 {
            let step = tick(
                &mut state,
                Tick {
                    base_ticks: tier.base_ticks(),
                    has_input: true,
                    recipe_time: Some(200),
                    fuel_time: 1600,
                    output_ok: true,
                    green: Green::None,
                },
            );
            if step.smelt {
                return tick_no;
            }
        }
        panic!("{tier:?} never smelted");
    }

    #[test]
    fn a_faster_tier_smelts_sooner() {
        assert_eq!(ticks_to_first_smelt(Tier::Iron), 160);
        assert_eq!(ticks_to_first_smelt(Tier::Gold), 120);
        assert_eq!(ticks_to_first_smelt(Tier::Diamond), 80);
        assert_eq!(ticks_to_first_smelt(Tier::Netherite), 5);
    }

    /// A furnace with `inputs` items and one coal: how many ticks until they
    /// are all smelted (1 item per smelt).
    fn ticks_to_smelt_all(tier: Tier, inputs: u32) -> u32 {
        let mut state = State::default();
        let mut left = inputs;
        for tick_no in 1..=100_000 {
            let step = tick(
                &mut state,
                Tick {
                    base_ticks: tier.base_ticks(),
                    has_input: left > 0,
                    recipe_time: Some(200),
                    fuel_time: 1600,
                    output_ok: true,
                    green: Green::None,
                },
            );
            if step.smelt {
                left -= 1;
                if left == 0 {
                    return tick_no;
                }
            }
        }
        panic!("{tier:?} never finished {inputs} items");
    }

    #[test]
    fn one_coal_smelts_eight_items_on_every_tier() {
        // The burn time scales with the cook time, so fuel efficiency is the
        // same across tiers: 1600/200 = 8 items.
        assert_eq!(ticks_to_smelt_all(Tier::Iron, 8), 160 * 8);
        assert_eq!(ticks_to_smelt_all(Tier::Netherite, 8), 5 * 8);
    }

    #[test]
    fn upgrades_apply_only_to_their_source_block() {
        assert_eq!(
            upgrade_target("ironfurnaces:iron_furnace", "ironfurnaces:upgrade_gold"),
            Some("ironfurnaces:gold_furnace")
        );
        assert_eq!(
            upgrade_target("minecraft:furnace", "ironfurnaces:upgrade_iron"),
            Some("ironfurnaces:iron_furnace")
        );
        assert_eq!(
            upgrade_target("ironfurnaces:copper_furnace", "ironfurnaces:upgrade_iron2"),
            Some("ironfurnaces:iron_furnace")
        );
        assert_eq!(
            upgrade_target(
                "ironfurnaces:crystal_furnace",
                "ironfurnaces:upgrade_obsidian2"
            ),
            Some("ironfurnaces:obsidian_furnace")
        );
        // A wrong source does nothing.
        assert_eq!(
            upgrade_target("ironfurnaces:gold_furnace", "ironfurnaces:upgrade_gold"),
            None
        );
        // A non-upgrade item does nothing.
        assert_eq!(
            upgrade_target("ironfurnaces:iron_furnace", "minecraft:diamond"),
            None
        );
        // Silver sits between copper/iron and gold: upgrade_silver is the
        // copper one, upgrade_silver2 the iron one (the jar's recipes).
        assert_eq!(
            upgrade_target("ironfurnaces:copper_furnace", "ironfurnaces:upgrade_silver"),
            Some("ironfurnaces:silver_furnace")
        );
        assert_eq!(
            upgrade_target("ironfurnaces:iron_furnace", "ironfurnaces:upgrade_silver"),
            None
        );
        assert_eq!(
            upgrade_target("ironfurnaces:iron_furnace", "ironfurnaces:upgrade_silver2"),
            Some("ironfurnaces:silver_furnace")
        );
        assert_eq!(
            upgrade_target("ironfurnaces:silver_furnace", "ironfurnaces:upgrade_gold2"),
            Some("ironfurnaces:gold_furnace")
        );
        // The modded tiers chain on from netherite.
        assert_eq!(
            upgrade_target(
                "ironfurnaces:netherite_furnace",
                "ironfurnaces:upgrade_allthemodium"
            ),
            Some("ironfurnaces:allthemodium_furnace")
        );
        assert_eq!(
            upgrade_target(
                "ironfurnaces:vibranium_furnace",
                "ironfurnaces:upgrade_unobtainium"
            ),
            Some("ironfurnaces:unobtainium_furnace")
        );
    }

    #[test]
    fn every_tier_has_a_block_and_item_id() {
        for tier in Tier::ALL {
            assert!(tier.block_id().starts_with("ironfurnaces:"));
            assert!(tier.block_id().ends_with("_furnace"));
            assert!(tier.base_ticks() >= 1);
        }
    }

    #[test]
    fn the_blue_slot_selects_the_generator_or_factory_or_furnace() {
        // `isFurnace`/`isFactory`/`isGenerator` (`BlockIronFurnaceTileBase.java:2165-2175`): the
        // blue augment's family is the mode; every other item leaves the plain furnace.
        assert_eq!(blue(None), Blue::Furnace);
        assert_eq!(blue(Some("ironfurnaces:augment_factory")), Blue::Factory);
        assert_eq!(
            blue(Some("ironfurnaces:augment_generator")),
            Blue::Generator
        );
        assert_eq!(blue(Some("ironfurnaces:augment_speed")), Blue::Furnace);
        assert_eq!(blue(Some("minecraft:diamond")), Blue::Furnace);
    }

    #[test]
    fn the_generator_makes_its_tier_rf_each_tick_with_the_green_modifiers() {
        // Config.java:132-161 and :293-301 (RF/tick per tier).
        let table = [
            (Tier::Copper, 40),
            (Tier::Iron, 40),
            (Tier::Silver, 100),
            (Tier::Gold, 160),
            (Tier::Diamond, 240),
            (Tier::Emerald, 320),
            (Tier::Obsidian, 500),
            (Tier::Crystal, 360),
            (Tier::Netherite, 1000),
            (Tier::Allthemodium, 2000),
            (Tier::Vibranium, 3000),
            (Tier::Unobtainium, 5000),
            (Tier::Million, 2000),
        ];
        for (tier, want) in table {
            assert_eq!(tier.generation(), want, "{tier:?}");
        }
        assert_eq!(generation(40, Green::None), 40);
        assert_eq!(generation(40, Green::Speed), 80);
        // Java's `(int) (rf * 0.75)` truncates: 40 -> 30, 1000 -> 750, 3 -> 2.
        assert_eq!(generation(40, Green::Fuel), 30);
        assert_eq!(generation(1000, Green::Fuel), 750);
        assert_eq!(generation(3, Green::Fuel), 2);
    }

    #[test]
    fn the_generator_burn_is_the_fuels_burn_time_doubled_or_halved() {
        assert_eq!(generator_burn(1600, Green::None), 1600);
        assert_eq!(generator_burn(1600, Green::Speed), 800);
        assert_eq!(generator_burn(1600, Green::Fuel), 3200);
        // Java int division: a one-tick fuel halves to zero, and zero burn lights nothing.
        assert_eq!(generator_burn(1, Green::Speed), 0);
    }

    #[test]
    fn the_smoking_augment_burns_food_by_its_nutrition() {
        // getSmokingBurnTime (:401-410): nutrition * 800 burn units; a non-food (or a food
        // with no nutrition) is no burn at all.
        assert_eq!(smoking_burn(8), 6400);
        assert_eq!(smoking_burn(3), 2400);
        assert_eq!(smoking_burn(0), 0);
        assert_eq!(smoking_burn(-1), 0);
    }

    #[test]
    fn the_generator_burns_food_by_nutrition_under_smoking_and_fuel_otherwise() {
        // getGeneratorBurn (:412-436) picks the branch from the RED slot's family: the fuel's
        // burn time in the plain mode, the food's nutrition under smoking, and the mod's
        // GeneratorRecipe under blasting (its matched energy; none carried here yet).
        assert_eq!(generator_raw_burn(Cooking::Smelting, 1600, 8, None), 1600);
        assert_eq!(generator_raw_burn(Cooking::Smoking, 1600, 8, None), 6400);
        assert_eq!(generator_raw_burn(Cooking::Smoking, 1600, 0, None), 0);
        assert_eq!(generator_raw_burn(Cooking::Blasting, 1600, 8, None), 0);
    }

    #[test]
    fn a_blasting_generator_recipe_burns_its_energy_over_twenty() {
        // getGeneratorBurn (:418-419): the matched GeneratorRecipe's energy / 20, Java int
        // division (a sub-twenty energy is no burn at all).
        assert_eq!(
            generator_raw_burn(Cooking::Blasting, 0, 0, Some(20_000)),
            1000,
            "the iron ingot recipe: 20,000 FE / 20"
        );
        assert_eq!(
            generator_raw_burn(Cooking::Blasting, 0, 0, Some(1_000_000)),
            50_000,
            "the nether star recipe is the largest carried"
        );
        assert_eq!(generator_raw_burn(Cooking::Blasting, 0, 0, Some(19)), 0);
    }

    #[test]
    fn the_blasting_branch_without_a_recipe_makes_no_burn() {
        // The jar reads `.value()` on a null recipe holder at :418 (a crash); the port answers
        // 0, the value `isItemGeneratorFuel` (:438-443) already implies.
        assert_eq!(generator_raw_burn(Cooking::Blasting, 1600, 8, None), 0);
    }

    #[test]
    fn the_generator_burn_of_a_blasted_ingot_is_its_energy() {
        // One iron ingot is 20,000 FE: 1,000 burn ticks -> 20,000 burn units, one per RF,
        // so the whole recipe energy comes back whatever the tier's RF per tick is.
        let run = |green: Green| {
            let mut state = Generator::default();
            let rf = generation(Tier::Iron.generation(), green);
            let raw = generator_raw_burn(Cooking::Blasting, 0, 0, Some(20_000));
            let mut ticks = 0;
            for _ in 0..10_000 {
                let step = generator_tick(&mut state, raw, rf, 1_000_000, green);
                if step.generated > 0 {
                    ticks += 1;
                }
                if ticks > 0 && state.burn == 0 {
                    break;
                }
            }
            (state.energy, ticks)
        };
        assert_eq!(run(Green::None), (20_000, 500));
        // Speed doubles the RF/tick and halves the burn units: half the energy, a quarter of
        // the ticks (500 ticks of burn at 80 RF/tick is 250 ticks).
        assert_eq!(run(Green::Speed), (10_000, 125));
        // Fuel doubles the burn units at 3/4 the RF/tick: double the energy, 40,000/30 ticks.
        assert_eq!(run(Green::Fuel), (40_000, 1_334));
    }

    #[test]
    fn an_unmatched_item_is_no_generator_fuel_under_blasting() {
        // IisItemValidForSlot (:2006-2016): the blasting branch admits exactly what its
        // recipe matches, so an unmatched item is refused (the jar's hasGeneratorBlastingRecipe).
        let matched = generator_raw_burn(Cooking::Blasting, 0, 0, Some(20_000));
        let unmatched = generator_raw_burn(Cooking::Blasting, 0, 0, None);
        assert!(generator_fuel_fits(Blue::Generator, matched));
        assert!(!generator_fuel_fits(Blue::Generator, unmatched));
    }

    #[test]
    fn the_generator_push_is_what_the_neighbour_has_room_for() {
        // energyOut() (:1216-1244): min(maxExtract, energy) offered, the target's room the rest,
        // nothing to a full neighbour (`getEnergyStored() < getMaxEnergyStored()` is the gate).
        assert_eq!(generator_push(80_000, 80_000, 0, 80_000), 80_000);
        assert_eq!(generator_push(80_000, 80_000, 80_000, 80_000), 0);
        assert_eq!(generator_push(80_000, 80_000, 79_990, 80_000), 10);
        assert_eq!(generator_push(80_000, 640, 0, 80_000), 640);
        assert_eq!(generator_push(0, 80_000, 0, 80_000), 0);
        assert_eq!(generator_push(-5, 80_000, 0, 80_000), 0);
        assert_eq!(generator_push(50, 80_000, 0, 20), 20);
        assert_eq!(generator_push(50, 80_000, 30, 20), 0);
    }

    #[test]
    fn smoked_beef_runs_the_generator_longer_than_plain_beef() {
        // The same 20 ticks: beef with no red augment is not a fuel (0 burn, no RF); under the
        // smoking augment it burns nutrition*800 units, so every tick makes the tier's RF.
        let run = |raw_burn: u32| {
            let mut state = Generator::default();
            for _ in 0..20 {
                generator_tick(&mut state, raw_burn, 40, 80_000, Green::None);
            }
            state.energy
        };
        assert_eq!(run(0), 0);
        assert_eq!(run(smoking_burn(3)), 800);
    }

    #[test]
    fn one_coal_runs_the_generator_for_its_burn_and_makes_its_total_rf() {
        // Coal is 1600 ticks. In burn units (twentieths of a tick, the jar's double exact in
        // ints) that is 32,000 units, one per RF: iron 40 RF/tick -> 800 ticks and 32,000 RF.
        let run = |green: Green| {
            let mut state = Generator::default();
            let rf = generation(Tier::Iron.generation(), green);
            let mut ticks = 0;
            // Bounded by iterations, not by the state: a stub that never burns must fail
            // the assertion below, never spin.
            for _ in 0..10_000 {
                let step = generator_tick(&mut state, 1600, rf, 1_000_000, green);
                if step.generated > 0 {
                    ticks += 1;
                }
                if ticks > 0 && state.burn == 0 {
                    break;
                }
            }
            (state.energy, ticks)
        };
        assert_eq!(run(Green::None), (32_000, 800));
        // Speed doubles RF/tick but halves the burn: the same fuel makes half the RF, twice as fast.
        assert_eq!(run(Green::Speed), (16_000, 200));
        // Fuel is the mirror: +25% burn time at 3/4 the RF/tick, 2,134 ticks (64,000/30 rounded up).
        assert_eq!(run(Green::Fuel), (64_000, 2_134));
    }

    #[test]
    fn the_generator_stops_at_its_capacity_and_keeps_its_fuel() {
        let mut state = Generator {
            burn: 0,
            energy: 90,
        };
        let step = generator_tick(&mut state, 1600, 40, 100, Green::None);
        assert!(step.consume_fuel, "the fuel is taken while there is room");
        assert_eq!(step.generated, 10, "only the room is made");
        assert_eq!(
            step.started,
            1600 * 20,
            "the flame's denominator is the whole burn, not what the first tick left"
        );
        assert_eq!(state.energy, 100);
        // The burn moves by what was made (10), so the leftover keeps its value for later:
        // one fuel item yields exactly its burn units over its life.
        assert_eq!(state.burn, 1600 * 20 - 10);
        // At capacity the whole branch stops: nothing is taken, nothing burns down.
        let step = generator_tick(&mut state, 1600, 40, 100, Green::None);
        assert!(!step.consume_fuel);
        assert_eq!(step.generated, 0);
        assert_eq!(state.burn, 1600 * 20 - 10);
    }

    #[test]
    fn a_generator_without_fuel_makes_nothing() {
        let mut state = Generator::default();
        let step = generator_tick(&mut state, 0, 40, 80_000, Green::None);
        assert!(!step.consume_fuel);
        assert_eq!(step.generated, 0);
        assert_eq!(state, Generator::default());
    }

    #[test]
    fn the_generator_fuel_slot_takes_a_burning_item_only_in_generator_mode() {
        // `IisItemValidForSlot` (`BlockIronFurnaceTileBase.java:2002-2016`): the generator
        // fuel slot answers only while the generator augment is in, and only for fuel.
        assert!(generator_fuel_fits(Blue::Generator, 1600));
        assert!(!generator_fuel_fits(Blue::Generator, 0));
        assert!(!generator_fuel_fits(Blue::Furnace, 1600));
        assert!(!generator_fuel_fits(Blue::Factory, 1600));
    }

    #[test]
    fn the_rainbow_needs_one_generating_furnace_of_each_tier() {
        // `BlockIronFurnaceTileBase.java:728-738`: the million generator scans its owner's
        // furnace list and demands a generating furnace of each of the nine checked tiers.
        let mut scan = RainbowScan::default();
        // The ticking million furnace itself is generator mode by construction; it is in its
        // owner's list and cannot read itself during its tick, so its caller counts it.
        scan.see(Tier::Million, true, true);
        for tier in RAINBOW_CHECK_TIERS {
            scan.see(tier, true, false);
        }
        assert!(
            rainbow_ready(&scan),
            "every checked tier generates: {scan:?}"
        );
    }

    #[test]
    fn a_tier_without_fuel_breaks_the_rainbow() {
        let mut scan = RainbowScan::default();
        scan.see(Tier::Million, true, true);
        for tier in RAINBOW_CHECK_TIERS {
            // Silver is listed but its burn ran out, so it no longer generates.
            scan.see(tier, tier != Tier::Silver, false);
        }
        assert!(
            !rainbow_ready(&scan),
            "a listed tier that is not generating must fail the check: {scan:?}"
        );
        scan.see(Tier::Silver, true, false);
        assert!(
            rainbow_ready(&scan),
            "the same list with silver generating is ready: {scan:?}"
        );
    }

    #[test]
    fn a_second_generating_million_furnace_breaks_the_rainbow() {
        // `:713-727`: more than one generator-mode million furnace in the list refuses both.
        let mut scan = RainbowScan::default();
        scan.see(Tier::Million, true, true);
        for tier in RAINBOW_CHECK_TIERS {
            scan.see(tier, true, false);
        }
        assert!(rainbow_ready(&scan), "one million generator is allowed");
        scan.see(Tier::Million, true, true);
        assert!(
            !rainbow_ready(&scan),
            "a second generator-mode million furnace is refused: {scan:?}"
        );
        // A million furnace that is not in generator mode is not counted.
        scan.million_generators = 1;
        scan.see(Tier::Million, false, false);
        assert!(
            rainbow_ready(&scan),
            "a non-generator million is not a second generator"
        );
    }

    #[test]
    fn the_rainbow_power_is_split_evenly_among_its_targets() {
        // `rainbowEnergyOut` (`:1204-1207`) divides the configured 50,000 by the target count.
        assert_eq!(RAINBOW_GENERATION, 50_000);
        assert_eq!(rainbow_split(RAINBOW_GENERATION, 1), 50_000);
        assert_eq!(rainbow_split(RAINBOW_GENERATION, 2), 25_000);
        assert_eq!(rainbow_split(RAINBOW_GENERATION, 3), 16_666);
        assert_eq!(rainbow_split(RAINBOW_GENERATION, 0), 0);
    }

    #[test]
    fn a_furnace_generates_only_while_burning_below_capacity() {
        // `:615`: `generatorBurn > 0 && getEnergy() < getCapacity()`.
        assert!(rainbow_generating(20, 0, 80_000));
        assert!(!rainbow_generating(0, 0, 80_000), "no burn");
        assert!(!rainbow_generating(20, 80_000, 80_000), "buffer full");
        assert!(!rainbow_generating(20, 90_000, 80_000), "over capacity");
    }

    #[test]
    fn the_furnace_list_keeps_what_was_placed_and_drops_what_was_broken() {
        // The jar's `furnacesList` is a plain `List<BlockPos>`: `add` on every placement,
        // `remove` for a broken million furnace.
        let mut list = FurnaceList::default();
        list.add([1, 64, -20]);
        list.add([2, 64, -20]);
        list.add([2, 64, -20]);
        assert_eq!(list.entries(), &[[1, 64, -20], [2, 64, -20], [2, 64, -20]]);
        assert!(list.remove([2, 64, -20]));
        assert_eq!(list.entries(), &[[1, 64, -20]]);
        assert!(!list.remove([9, 9, 9]), "a position that is not listed");
        assert_eq!(
            FurnaceList::from_entries(vec![[3, 4, 5]]).entries(),
            &[[3, 4, 5]]
        );
    }

    #[test]
    fn the_owner_uuid_round_trips_through_java_nbt_parts() {
        // Java writes a UUID as four ints (its NBT `putUUID`): the most significant long's
        // high and low halves, then the least significant long's.
        let uuid = 0x1234_5678_9abc_def0_1111_2222_3333_4444u128;
        let parts = uuid_int_parts(uuid);
        assert_eq!(
            parts,
            [0x1234_5678, 0x9abc_def0u32 as i32, 0x1111_2222, 0x3333_4444]
        );
        assert_eq!(uuid_from_int_parts(parts), uuid);
        // The all-zero UUID is the absent/default one, and a negative int is a high bit.
        assert_eq!(uuid_from_int_parts([0, 0, 0, 0]), 0);
        assert_eq!(uuid_from_int_parts([-1, -1, -1, -1]), u128::MAX);
        assert_eq!(uuid_from_int_parts(uuid_int_parts(u128::MAX)), u128::MAX);
    }

    #[test]
    fn the_energy_capacity_is_the_jars_tier_table() {
        // getCapacityFromTier() (:1180-1186) with Config.java:180-218's defaults:
        // iron and copper are tier 0 (80,000), gold and silver tier 1 (200,000), the rest 2
        // (1,000,000).
        assert_eq!(Tier::Iron.energy_capacity(), 80_000);
        assert_eq!(Tier::Copper.energy_capacity(), 80_000);
        assert_eq!(Tier::Gold.energy_capacity(), 200_000);
        assert_eq!(Tier::Silver.energy_capacity(), 200_000);
        for tier in [
            Tier::Diamond,
            Tier::Emerald,
            Tier::Obsidian,
            Tier::Crystal,
            Tier::Netherite,
            Tier::Allthemodium,
            Tier::Vibranium,
            Tier::Unobtainium,
        ] {
            assert_eq!(tier.energy_capacity(), 1_000_000, "{tier:?}");
        }
    }

    #[test]
    fn the_factory_runs_two_four_or_six_slots_by_tier() {
        // `:845-846`: `start`/`size` index FACTORY_INPUT - tier 0 runs indexes 2..4 (slots 9,10),
        // tier 1 1..5 (slots 8..11), tier 2 0..6 (slots 7..12). The dispatch said "4/5/6 parallel
        // slots"; the artefact iterates 2/4/6.
        let active = |tier: Tier| {
            factory_range(tier)
                .map(|index| FACTORY_INPUT[index])
                .collect::<Vec<_>>()
        };
        assert_eq!(active(Tier::Iron), vec![9, 10]);
        assert_eq!(active(Tier::Copper), vec![9, 10]);
        assert_eq!(active(Tier::Gold), vec![8, 9, 10, 11]);
        assert_eq!(active(Tier::Silver), vec![8, 9, 10, 11]);
        assert_eq!(active(Tier::Netherite), vec![7, 8, 9, 10, 11, 12]);
        assert_eq!(active(Tier::Diamond), vec![7, 8, 9, 10, 11, 12]);
    }

    #[test]
    fn the_factory_progress_reports_only_the_tiers_active_slots() {
        // The six per-slot cook/total pairs as `run_factory` saves them; the tier's range
        // (`:845-846`) decides which can report. Gold is energy tier 1: slots 8..11
        // (indexes 1..5) report, 7 and 12 (indexes 0 and 5) read 0/0.
        let saved = [(3, 5), (7, 120), (8, 120), (9, 120), (10, 120), (11, 5)];
        let gold = factory_progress(Tier::Gold, saved);
        assert_eq!(gold[0], (0, 0), "slot 7 does not cook on a gold furnace");
        assert_eq!(gold[5], (0, 0), "slot 12 does not cook on a gold furnace");
        assert_eq!(&gold[1..5], &saved[1..5]);
        // Iron and copper are energy tier 0: only 9/10 (indexes 2..4) cook.
        let iron = factory_progress(Tier::Iron, saved);
        assert_eq!(iron, [(0, 0), (0, 0), saved[2], saved[3], (0, 0), (0, 0)]);
        // Netherite is energy tier 2: all six.
        assert_eq!(factory_progress(Tier::Netherite, saved), saved);
    }

    /// The counts of a split slot list, empty slots as 0.
    fn counts(slots: &[Option<SplitItem>]) -> Vec<i32> {
        slots
            .iter()
            .map(|slot| slot.map_or(0, |slot| slot.count))
            .collect()
    }

    #[test]
    fn the_auto_split_spreads_one_input_over_the_empty_slots() {
        // `fillEmptySlots` (`:504`) hands one item to every empty input (the source keeps one),
        // and the average of six over six slots is one each.
        let mut slots = [
            Some(SplitItem { item: 0, count: 6 }),
            None,
            None,
            None,
            None,
            None,
        ];
        assert!(auto_split(&mut slots, false));
        assert_eq!(counts(&slots), vec![1, 1, 1, 1, 1, 1]);
    }

    #[test]
    fn the_auto_split_averages_with_the_jars_rounding() {
        // Ten over six: 10 / 6 = 1.67, so four slots get two and two get one. The extra items
        // go to the map's iteration order, which for these small Integer keys is ascending.
        let mut slots = [
            Some(SplitItem { item: 3, count: 10 }),
            None,
            None,
            None,
            None,
            None,
        ];
        assert!(auto_split(&mut slots, false));
        assert_eq!(counts(&slots), vec![2, 2, 2, 2, 1, 1]);
    }

    #[test]
    fn the_auto_split_leaves_a_lone_item_and_a_full_row_alone() {
        // No slot holds more than one item: `fillEmptySlots` has no source and the average of
        // one item over its one slot changes nothing.
        let mut lone = [Some(SplitItem { item: 1, count: 1 }), None, None];
        assert!(!auto_split(&mut lone, false));
        assert_eq!(counts(&lone), vec![1, 0, 0]);
        // `:547-552`: with no empty slot the partial check returns before reading anything.
        let mut full = [
            Some(SplitItem { item: 1, count: 3 }),
            Some(SplitItem { item: 1, count: 1 }),
        ];
        assert!(!auto_split(&mut full, false));
        assert_eq!(counts(&full), vec![3, 1]);
    }

    #[test]
    fn the_full_check_still_splits_when_no_slot_is_empty() {
        // After a smelt the jar calls split(true, ...): the empty-slot guard is skipped, so
        // uneven counts are evened out even with every slot occupied.
        let mut slots = [
            Some(SplitItem { item: 2, count: 5 }),
            Some(SplitItem { item: 2, count: 1 }),
        ];
        assert!(auto_split(&mut slots, true));
        assert_eq!(counts(&slots), vec![3, 3]);
    }

    #[test]
    fn the_factory_comparator_counts_the_active_inputs_and_their_outputs() {
        // `BlockIronFurnaceBase.java:305-343`: tier 0 adds 9, 10, 15, 16; tier 1 adds
        // 8, 11, 14, 17; tier 2 adds 7, 12, 13, 18 - the active inputs and the output beside each.
        let sorted = |tier: Tier| {
            let mut slots = factory_comparator_slots(tier).to_vec();
            slots.sort_unstable();
            slots
        };
        assert_eq!(sorted(Tier::Iron), vec![9, 10, 15, 16]);
        assert_eq!(sorted(Tier::Copper), vec![9, 10, 15, 16]);
        assert_eq!(sorted(Tier::Gold), vec![8, 9, 10, 11, 14, 15, 16, 17]);
        assert_eq!(sorted(Tier::Silver), vec![8, 9, 10, 11, 14, 15, 16, 17]);
        assert_eq!(sorted(Tier::Netherite), (7..=18).collect::<Vec<_>>());
        // The set is exactly the pairs `factory_range` cooks, so the two can never drift.
        for tier in [Tier::Iron, Tier::Gold, Tier::Netherite] {
            let mut expected: Vec<usize> = factory_range(tier)
                .flat_map(|index| [FACTORY_INPUT[index], FACTORY_OUTPUT[index]])
                .collect();
            expected.sort_unstable();
            assert_eq!(sorted(tier), expected, "{tier:?}");
        }
    }

    #[test]
    fn every_factory_input_has_its_output_six_slots_on() {
        // `canFactorySmelt`: `int outputSlot = slot + 6` (:1722).
        for (index, input) in FACTORY_INPUT.into_iter().enumerate() {
            assert_eq!(FACTORY_OUTPUT[index], input + 6);
            assert!(FACTORY_OUTPUT[index] < CONTAINER_SLOTS);
        }
        // The factory slots start after the seven the furnace already has.
        assert_eq!(FACTORY_INPUT[0], GENERATOR_FUEL + 1);
        assert_eq!(CONTAINER_SLOTS, 19);
    }

    #[test]
    fn a_factory_item_costs_its_cooking_time_times_twenty_fe() {
        // `:859-862`: energyRecipe = cookingTime * 20; x2 for the speed augment, /2 for fuel.
        assert_eq!(factory_energy(200, Green::None), 4_000);
        assert_eq!(factory_energy(200, Green::Speed), 8_000);
        assert_eq!(factory_energy(200, Green::Fuel), 2_000);
        assert_eq!(factory_energy(100, Green::None), 2_000);
        // Java's integer division for an odd cost.
        assert_eq!(factory_energy(5, Green::Fuel), 50);
    }

    #[test]
    fn the_factory_total_is_the_tiers_cook_time_with_the_green_rule() {
        // getFactoryCookTime (:273-288) = getFactorySpeed (the tier's scaled cook, :290-305)
        // then the GREEN rule, exactly the furnace's cook_total.
        assert_eq!(factory_cook_time(160, 200, Green::None), 160);
        assert_eq!(factory_cook_time(160, 200, Green::Speed), 80);
        assert_eq!(factory_cook_time(160, 200, Green::Fuel), 200);
        assert_eq!(factory_cook_time(5, 200, Green::None), 5);
        assert_eq!(factory_cook_time(160, 100, Green::None), 80);
    }

    #[test]
    fn a_factory_slot_cooks_only_with_energy_or_once_started() {
        // `:863`: `if (getEnergy() >= energy || factoryCookTime[i] > 0)`.
        let mut slot = FactorySlot::default();
        let mut energy = 3_999;
        let step = factory_tick(
            &mut slot,
            &mut energy,
            Some(200),
            true,
            true,
            160,
            Green::None,
        );
        assert!(!step.smelt);
        assert_eq!(slot.cook, 0, "a fresh slot below the cost does not start");
        assert_eq!(energy, 3_999);
        // At the cost it starts and pays 4000/160 = 25 FE for the tick.
        energy = 4_000;
        let step = factory_tick(
            &mut slot,
            &mut energy,
            Some(200),
            true,
            true,
            160,
            Green::None,
        );
        assert!(!step.smelt);
        assert_eq!(slot.cook, 1);
        assert_eq!(slot.total, 160);
        assert_eq!(energy, 4_000 - 25);
    }

    #[test]
    fn a_started_factory_slot_finishes_at_zero_energy() {
        // The jar keeps cooking a started slot with no FE, and FEnergyStorage clamps at 0: the
        // item completes for free once the buffer is drained.
        let mut slot = FactorySlot {
            cook: 159,
            total: 160,
            used: 159 * 25,
        };
        let mut energy = 0;
        let step = factory_tick(
            &mut slot,
            &mut energy,
            Some(200),
            true,
            true,
            160,
            Green::None,
        );
        assert!(step.smelt);
        assert_eq!(slot.cook, 0);
        assert_eq!(slot.used, 0);
        assert_eq!(energy, 0, "the buffer never goes negative");
    }

    #[test]
    fn an_empty_factory_slot_forgets_its_cook() {
        // `:887-888`: the empty slot's cook is zeroed; the FE buffer is untouched.
        let mut slot = FactorySlot {
            cook: 7,
            total: 160,
            used: 175,
        };
        let mut energy = 5_000;
        let step = factory_tick(&mut slot, &mut energy, None, false, true, 160, Green::None);
        assert!(!step.smelt);
        assert_eq!(slot.cook, 0);
        assert_eq!(energy, 5_000);
    }

    #[test]
    fn a_full_factory_output_keeps_the_slots_progress() {
        // `canFactorySmelt` refuses a full output, and the jar only touches cook inside `valid`:
        // the progress waits for room (it is not reset).
        let mut slot = FactorySlot {
            cook: 40,
            total: 160,
            used: 1_000,
        };
        let mut energy = 5_000;
        let step = factory_tick(
            &mut slot,
            &mut energy,
            Some(200),
            true,
            false,
            160,
            Green::None,
        );
        assert!(!step.smelt);
        assert_eq!(slot.cook, 40);
        assert_eq!(energy, 5_000);
    }

    #[test]
    fn one_factory_item_drains_exactly_its_cost() {
        let mut slot = FactorySlot::default();
        let mut energy = 100_000;
        let start = energy;
        let mut ticks = 0;
        while ticks < 1_000 {
            ticks += 1;
            if factory_tick(
                &mut slot,
                &mut energy,
                Some(200),
                true,
                true,
                160,
                Green::None,
            )
            .smelt
            {
                break;
            }
        }
        assert_eq!(
            ticks, 160,
            "the iron tier cooks a 200-tick recipe in 160 ticks"
        );
        assert_eq!(start - energy, 4_000, "one item costs cookingTime * 20");
    }

    #[test]
    fn factory_slots_cook_independently() {
        // Each slot has its own recipe and total (:850-886): a 200-tick and a 100-tick item in
        // two slots of the same furnace total 160 and 80.
        let mut first = FactorySlot::default();
        let mut second = FactorySlot::default();
        let mut energy = 10_000;
        factory_tick(
            &mut first,
            &mut energy,
            Some(200),
            true,
            true,
            160,
            Green::None,
        );
        factory_tick(
            &mut second,
            &mut energy,
            Some(100),
            true,
            true,
            160,
            Green::None,
        );
        assert_eq!(first.total, 160);
        assert_eq!(second.total, 80);
        assert_eq!(energy, 10_000 - 25 - 25);
    }
}
