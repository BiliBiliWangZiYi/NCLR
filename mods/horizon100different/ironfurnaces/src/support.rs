//! Game-side glue for Iron Furnaces (SDK format).
//!
//! [`crate::runtime`] is the pure truth: the tier table, the cook and burn scaling and the
//! furnace tick, with its tests. This module is the only place that reads the game and writes it
//! back: the block entity declaration, its nineteen-slot container, one server tick (the
//! furnace, generator and factory branches), the tier-upgrade click and the `/ironfurnaces info`
//! readout.
//!
//! The retired `.hnmod`'s `support.rs` and its eight per-hook helper files are folded in here; the
//! mapping is in `notes.md` under `## Migration to the SDK format`.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, OnceLock};

use mod_api::{
    AttachmentCodec, AttachmentError, AttachmentType, BlockEntityRef, BlockEntityTickEvent,
    BlockFace, BlockState, BlockUpdateFlags, Command, CommandArgumentValue, CommandInvocation,
    CommandSource, Compound, Direction, ENERGY, Flow, GameMode, Hand, Holder, Host, HostSide,
    HostTransaction, ITEMS, Identifier, InteractionResult, ItemPart, ItemPlace, ItemResource,
    ItemStack, LevelHost, LevelRef, MenuContainer, ModContainer, NeighbourUpdate,
    OnBlockPlacedByEvent, OnDestroyedByPlayerEvent, RecipeInput, RecipeMatch, Registrar,
    RunModCommandEvent, ServerHost, Tag, Text, move_energy,
};

use crate::runtime::{
    FACTORY_INPUT, FACTORY_OUTPUT, FUEL, FurnaceList, GENERATOR_FUEL, INPUT, OUTPUT, RainbowScan,
    State, Tick, Tier, UPGRADES, upgrade_target,
};

/// The vanilla `furnace` class every tier block uses as its template.
const VANILLA_FURNACE: &str = "minecraft:furnace";
/// The furnace's own menu type, declared in `data/ironfurnaces/horizon/menu/furnace_settings.json`.
/// It carries the same three container slots and four flame/arrow data slots as the vanilla
/// furnace menu, plus two data slots that tell the drawn settings GUI the mode and subtract.
const SETTINGS_MENU: &str = "ironfurnaces:furnace_settings";
/// The menu's data slots: flame (2), arrow (2), the mode, subtract and auto-split, then the
/// factory's six cook counters and six totals (`data[7 + i]`, `data[13 + i]`).
const SETTINGS_DATA_SLOTS: usize = 19;
/// The jar's generator recipe type and serializer id (`Registration.GENERATOR_ID`):
/// `ironfurnaces:generator_blasting`. Its files live in
/// `data/ironfurnaces/recipe/generator_blasting/` as `{energy, ingredient}`.
const GENERATOR_RECIPE_TYPE: &str = "ironfurnaces:generator_blasting";

/// The jar's augment slot indexes (`BlockIronFurnaceTileBase.java:80-82`): red, green, blue.
const AUGMENT_RED: usize = 3;
const AUGMENT_GREEN: usize = 4;
const AUGMENT_BLUE: usize = 5;
/// The container's slots: input, fuel, output, the three augment slots, the generator's fuel,
/// then the factory's six inputs and six outputs (`super(tileentitytypeIn, pos, state, 19)`).
const CONTAINER_SLOTS: usize = crate::runtime::CONTAINER_SLOTS;
/// The jar's six augment items (`items/augments/`), each with the slot colour that accepts it
/// (`SlotIronFurnaceAugment{Red,Green,Blue}.mayPlace`): red takes blasting/smoking, green takes
/// speed/fuel, blue takes factory/generator.
const AUGMENTS: [(&str, usize); 6] = [
    ("ironfurnaces:augment_blasting", AUGMENT_RED),
    ("ironfurnaces:augment_smoking", AUGMENT_RED),
    ("ironfurnaces:augment_speed", AUGMENT_GREEN),
    ("ironfurnaces:augment_fuel", AUGMENT_GREEN),
    ("ironfurnaces:augment_factory", AUGMENT_BLUE),
    ("ironfurnaces:augment_generator", AUGMENT_BLUE),
];
/// The two items of `AbstractFurnaceBlockEntity`'s wet-sponge branch (input and fuel).
const WET_SPONGE: &str = "minecraft:wet_sponge";
const BUCKET: &str = "minecraft:bucket";
/// The bucket a wet sponge leaves in the fuel slot.
const WATER_BUCKET: &str = "minecraft:water_bucket";

/// A furnace's contents as an upgrade moves them from one tier to the next: the three slots and
/// the smelting state.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Contents {
    items: Vec<Option<ItemStack>>,
    state: State,
}

impl Contents {
    /// Three empty slots and a fresh state: what a freshly created replacement holds.
    fn empty() -> Self {
        Self {
            items: vec![None; CONTAINER_SLOTS],
            state: State::default(),
        }
    }
}

/// Upgrades waiting for their replacement's first tick, at most one per position. An upgrade
/// that lands before the previous replacement ticked must carry the *earlier* snapshot, never
/// the intermediate empty block entity. `T` is what one upgrade carries.
struct Queued<T> {
    entries: Vec<(String, [i32; 3], &'static str, T)>,
}

impl<T> Queued<T> {
    const fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    /// The contents queued for one position, if any: an earlier upgrade's replacement has not
    /// ticked yet, so the block entity standing there is that empty replacement and this
    /// snapshot is the truth.
    fn peek(&self, dimension: &str, pos: [i32; 3]) -> Option<&T> {
        self.entries
            .iter()
            .find(|(dim, at, _, _)| dim == dimension && *at == pos)
            .map(|(_, _, _, carried)| carried)
    }

    /// Queue `carried` for one position, replacing any entry already queued there. Two upgrades
    /// before a tick must leave **one** entry carrying the earlier snapshot, never two.
    fn replace(&mut self, dimension: &str, pos: [i32; 3], target: &'static str, carried: T) {
        self.entries
            .retain(|(dim, at, _, _)| !(dim == dimension && *at == pos));
        self.entries
            .push((dimension.to_owned(), pos, target, carried));
    }

    /// Take the entry whose restore is still authoritative: the one queued for the block now
    /// standing at `block`. An entry for another tier stays queued, so a mismatch never
    /// discards contents.
    fn take_for(&mut self, dimension: &str, pos: [i32; 3], block: &str) -> Option<T> {
        let index = self
            .entries
            .iter()
            .position(|(dim, at, target, _)| dim == dimension && *at == pos && *target == block)?;
        Some(self.entries.remove(index).3)
    }
}

/// The contents an upgrade carries: the snapshot an earlier upgrade queued for this position
/// (its replacement has not ticked, so the live block entity is that empty replacement), else
/// the live block entity's.
fn carried<T: Clone>(queued: &Queued<T>, dimension: &str, pos: [i32; 3], live: T) -> T {
    queued.peek(dimension, pos).cloned().unwrap_or(live)
}

/// Whether a player in `mode` may replace a furnace with an upgrade item: a spectator changes
/// nothing, and an adventure player only where the game's own may-use rule allows the item at
/// that block (`Player.mayUseItemAt`, the check `ItemStack.useOn` runs). Survival and creative
/// always may.
fn may_replace(mode: GameMode, may_use: Option<bool>) -> bool {
    match mode {
        GameMode::Spectator => false,
        GameMode::Adventure => may_use == Some(true),
        GameMode::Survival | GameMode::Creative => true,
    }
}

/// Who submitted `/ironfurnaces upgrade`. The command has no held item to authorize a
/// block replacement, so a player's game mode is its only gate; a non-player source
/// (console, command block, function, minecart) is trusted as before.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UpgradeActor {
    Console,
    Spectator,
    Adventure,
    Survival,
    Creative,
    /// A player whose game mode could not be read: fail closed.
    UnknownPlayer,
}

impl UpgradeActor {
    /// The mode a refused reply names.
    fn label(self) -> &'static str {
        match self {
            Self::Console => "console",
            Self::Spectator => "spectator",
            Self::Adventure => "adventure",
            Self::Survival => "survival",
            Self::Creative => "creative",
            Self::UnknownPlayer => "unknown",
        }
    }
}

/// Whether this source may replace a furnace through the **itemless** harness command.
/// Spectator changes nothing; adventure has no held item for `mayUseItemAt` to allow,
/// so the command is refused there too. Survival, creative and non-player sources may run it.
fn may_upgrade_command(actor: UpgradeActor) -> bool {
    !matches!(
        actor,
        UpgradeActor::Spectator | UpgradeActor::Adventure | UpgradeActor::UnknownPlayer
    )
}

/// Reduce a command's source to the rule's pure input. Only a player has a game mode;
/// the console, command blocks, functions and minecarts are all trusted as one kind.
fn upgrade_actor(host: &dyn Host, source: &CommandSource) -> UpgradeActor {
    let CommandSource::Player { player, .. } = source else {
        return UpgradeActor::Console;
    };
    match player.game_mode(host) {
        Some(GameMode::Spectator) => UpgradeActor::Spectator,
        Some(GameMode::Adventure) => UpgradeActor::Adventure,
        Some(GameMode::Survival) => UpgradeActor::Survival,
        Some(GameMode::Creative) => UpgradeActor::Creative,
        None => UpgradeActor::UnknownPlayer,
    }
}

/// Upgrades waiting for their replacement's first tick.
static QUEUED: Mutex<Queued<Contents>> = Mutex::new(Queued::new());

fn queued() -> std::sync::MutexGuard<'static, Queued<Contents>> {
    QUEUED.lock().unwrap_or_else(|poison| poison.into_inner())
}

// ---------------------------------------------------------------------------
// Declarations
// ---------------------------------------------------------------------------

/// Declare what the game answers for the thirteen blocks: one block entity type holding all of them,
/// the Part that ticks it, the furnace container and the energy buffer on every tier.
pub fn declare(r: &mut dyn Registrar) {
    let names = bare_names();
    // The generator's own recipe type and its object-preserving serializer
    // (`Registration.java:128` GENERATOR_ID = "generator_blasting", `:136` the type, `:142` the
    // serializer). The engine publishes each carried recipe file's JSON through
    // `recipes_of_type` and never matches this type itself: the generator branch does.
    r.register_recipe_type(GENERATOR_RECIPE_TYPE);
    r.register_raw_recipe_serializer(GENERATOR_RECIPE_TYPE, GENERATOR_RECIPE_TYPE);
    let kind = r.block_entity_type("furnace").blocks(&names).build();
    for tier in Tier::ALL {
        let block = r.block_key(tier.block_id());
        r.block_container(&block, container());
        // The generator augment's FE buffer (NeoForge's `Capabilities.Energy.BLOCK`): the
        // amount is the block entity's saved `energy` int, which the tick writes.
        r.block_energy(&block, energy_buffer(tier));
        // The block item's placement notice: the player's furnace list and the million
        // furnace's owner (`BlockIronFurnaceBase.setPlacedBy`, :103-111).
        let item = r.item_key(tier.block_id());
        r.item_part(item, FurnacePlaced);
    }
    // `block_entity_part` attaches the Part to every block of the type, so a `block_part`
    // per block here would attach it twice and the game refuses a duplicate
    // ("attached twice, by ironfurnaces and ironfurnaces").
    r.block_entity_part(&kind, crate::Furnace)
        .expect("the furnaces' Part attaches to the type this mod just declared");
    // The augment slots live in the furnace's own menu, so their rule is a menu Part.
    r.menu_part(SETTINGS_MENU, AugmentSlots);
}

/// The energy buffer the generator fills and the factory drains, as the jar declares it per
/// furnace tier (`getCapacityFromTier`, `BlockIronFurnaceTileBase.java:1180-1186`). Upstream sets
/// the transfer limits per mode inside the tick: the factory accepts FE (`:838-843`: maxReceive =
/// capacity, maxExtract = 0) and the generator gives it (`:929-934`, the mirror). One static
/// declaration cannot switch with the mode, so both directions are declared on every face and
/// the mode's tick decides which one it uses - a recorded deviation from the jar's per-mode
/// limits. The amount lives in the saved `energy` int.
fn energy_buffer(tier: Tier) -> mod_api::ModEnergyBuffer {
    mod_api::ModEnergyBuffer { facing: None,
        capacity: tier.energy_capacity(),
        max_insert: tier.energy_capacity(),
        max_extract: tier.energy_capacity(),
        insert_faces: [true; 6],
        extract_faces: [true; 6],
    }
}

/// The furnace menu's augment-slot rules: attached to the furnace's own menu type alone, it
/// refuses an augment of the wrong colour and limits an augment slot to one item.
pub struct AugmentSlots;

#[mod_api::horizon_part]
impl mod_api::MenuPart for AugmentSlots {
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut mod_api::MenuSlotRulesEvent<'_>) {
        let item = event.stack.item().id(host);
        let mut max_stack = event.max_stack;
        if !augment_rule(event.slot, &item, &mut max_stack) {
            event.may_place = false;
        }
        // The generator's fuel slot (6) is the jar's `IisItemValidForSlot` generator branch:
        // only while the generator augment sits in BLUE, and only for an item the selected RED
        // branch can burn (fuel burn time, food nutrition or the GeneratorRecipe). The context
        // is the menu's own read-only slot snapshot, so the blue and red slots are readable.
        if event.slot == GENERATOR_FUEL {
            let blue = event
                .context
                .slot(MenuContainer::Main, AUGMENT_BLUE)
                .map_or(crate::runtime::Blue::Furnace, |stack| {
                    let id = stack.item().id(host);
                    crate::runtime::blue(Some(id.as_str()))
                });
            let red = event
                .context
                .slot(MenuContainer::Main, AUGMENT_RED)
                .map(|stack| stack.item().id(host));
            let fuel_time = host
                .item_burn_time(event.stack.item())
                .map_or(0, |ticks| ticks.max(0) as u32);
            let nutrition = food_nutrition(host, event.stack.item());
            let cooking = crate::runtime::cooking(red.as_deref());
            let recipe_energy = match cooking {
                crate::runtime::Cooking::Blasting => blasting_energy(host, event.stack),
                _ => None,
            };
            let raw_burn =
                crate::runtime::generator_raw_burn(cooking, fuel_time, nutrition, recipe_energy);
            if !crate::runtime::generator_fuel_fits(blue, raw_burn) {
                event.may_place = false;
            }
        }
        // The factory's slots (`IisItemValidForSlot`, `BlockIronFurnaceTileBase.java:2025-2050`):
        // an input takes only a cooking item on the tier's active slots, an output takes nothing.
        if let Some(index) = FACTORY_INPUT.iter().position(|slot| *slot == event.slot) {
            let tier = furnace_tier(host, event.context.pos);
            let active =
                tier.is_some_and(|tier| crate::runtime::factory_range(tier).contains(&index));
            let red = event
                .context
                .slot(MenuContainer::Main, AUGMENT_RED)
                .map(|stack| stack.item().id(host));
            let has_recipe = host.level(host.dimension()).is_some_and(|level| {
                cooking_recipe(host, level, event.stack, red.as_deref()).is_some()
            });
            if !active || !has_recipe {
                event.may_place = false;
            }
        }
        if FACTORY_OUTPUT.contains(&event.slot) {
            event.may_place = false;
        }
        event.max_stack = max_stack;
    }
}

/// The tier furnace a menu's block at `pos` is, when the menu belongs to one.
fn furnace_tier(host: &dyn Host, pos: Option<[i32; 3]>) -> Option<Tier> {
    let level = host.level(host.dimension())?;
    Tier::from_block(&level.block(host, pos?)?.id(host))
}

/// The block ids' bare names, as `block_entity_type(..).blocks(..)` takes them: the type's id is
/// this mod's, so a bare name means `<mod id>:<name>`.
fn bare_names() -> Vec<&'static str> {
    Tier::ALL
        .iter()
        .map(|tier| {
            let id = tier.block_id();
            id.split_once(':').map_or(id, |(_, path)| path)
        })
        .collect()
}

/// The furnace's `WorldlyContainer` as the jar declares it: `placeConfig()`
/// (`BlockIronFurnaceTileBase.java:2150-2161`) gives DOWN the output face, UP the
/// input+fuel face and the four sides the fuel face, and `IgetSlotsForFace`
/// (`:1926-1955`) maps those modes to `{2}`, `{0,1}` and `{1}`. `ModContainer` orders
/// the faces down, up, north, south, west, east. The augment slots 3-5, the generator's
/// fuel slot 6 and the factory's slots 7-18 are never listed, so no hopper or pipe can reach
/// them - the player's menu is their only way in (`IisItemValidForSlot` refuses them too).
/// The generator's and factory's own face maps (`:1944-1948`, `:1943`) switch with the mode and
/// are not expressible in one static declaration; recorded in notes.md. The mod's own menu
/// shows all nineteen.
fn container() -> ModContainer {
    ModContainer { facing: None,
        slots: CONTAINER_SLOTS,
        faces: [
            vec![OUTPUT],
            vec![INPUT, FUEL],
            vec![FUEL],
            vec![FUEL],
            vec![FUEL],
            vec![FUEL],
        ],
        inputs: vec![INPUT, FUEL],
        outputs: vec![OUTPUT],
        menu: Some(SETTINGS_MENU.to_owned()),
    }
}

/// Whether `item` may sit in container slot `slot`: the three augment slots take only their own
/// colour family, one item each (`SlotIronFurnaceAugment{Red,Green,Blue}.mayPlace` and
/// `getMaxStackSize()` = 1); every other slot is the menu engine's own rule.
pub fn augment_rule(slot: usize, item: &str, max_stack: &mut u32) -> bool {
    if !(AUGMENT_RED..=AUGMENT_BLUE).contains(&slot) {
        return true;
    }
    *max_stack = 1;
    AUGMENTS
        .iter()
        .any(|(augment, colour)| *augment == item && *colour == slot)
}

// ---------------------------------------------------------------------------
// The player's furnace list (the rainbow check's input)
// ---------------------------------------------------------------------------

/// The key the million furnace saves its owner's UUID under (`BlockIronFurnaceTileBase.java:
/// 1865-1867`: `tag.putUUID("Owner", owner)`).
const KEY_OWNER: &str = "Owner";

/// The player's placed-furnace list: upstream's `furnaces_list` player attachment
/// (`Registration.java:100-101`, `PlayerFurnacesListProvider`), every position a player placed,
/// saved with the player. The million furnace's rainbow check scans its owner's list.
static FURNACES: AttachmentType<FurnaceList> = AttachmentType {
    namespace: "ironfurnaces",
    name: "furnaces_list",
    default: FurnaceList::default,
    codec: Some(AttachmentCodec {
        encode: encode_furnaces,
        decode: decode_furnaces,
    }),
    copy_on_death: false,
    sync: false,
};

/// The list as upstream's `PlayerFurnacesListProvider.serializeNBT` writes it: a `furnaces`
/// compound of `furnace<i>` `{X,Y,Z}` ints and a `count`.
fn encode_furnaces(list: &FurnaceList) -> Result<Compound, AttachmentError> {
    let mut furnaces = Compound::new();
    for (index, at) in list.entries().iter().enumerate() {
        let mut entry = Compound::new();
        set_int(&mut entry, "X", at[0]);
        set_int(&mut entry, "Y", at[1]);
        set_int(&mut entry, "Z", at[2]);
        furnaces.insert(
            format!("furnace{index}").as_str().into(),
            Tag::Compound(entry),
        );
    }
    let mut out = Compound::new();
    out.insert("furnaces".into(), Tag::Compound(furnaces));
    let count = i32::try_from(list.entries().len()).map_err(|_| AttachmentError::Encode)?;
    out.insert("count".into(), Tag::Int(count));
    Ok(out)
}

/// The list a saved compound holds. Upstream reads `count` entries; a malformed entry is
/// skipped rather than read as (0,0,0), which would make the scan read an unrelated block.
fn decode_furnaces(data: &Compound) -> Result<FurnaceList, AttachmentError> {
    let (Some(Tag::Int(count)), Some(Tag::Compound(furnaces))) =
        (data.get(&"count".into()), data.get(&"furnaces".into()))
    else {
        return Err(AttachmentError::Decode);
    };
    let mut entries = Vec::new();
    for index in 0..(*count).max(0) {
        let key = format!("furnace{index}");
        let Some(Tag::Compound(entry)) = furnaces.get(&key.as_str().into()) else {
            continue;
        };
        entries.push([int(entry, "X"), int(entry, "Y"), int(entry, "Z")]);
    }
    Ok(FurnaceList::from_entries(entries))
}

/// The owner UUID a million furnace's saved compound names, in Java's four-int form.
fn owner_of(data: &Compound) -> Option<u128> {
    match data.get(&KEY_OWNER.into()) {
        Some(Tag::IntArray(parts)) if parts.len() == 4 => {
            Some(crate::runtime::uuid_from_int_parts([
                parts[0], parts[1], parts[2], parts[3],
            ]))
        }
        _ => None,
    }
}

/// The furnace block items' placement notice: upstream's `BlockIronFurnaceBase.setPlacedBy`
/// (`:103-111`) adds every placed furnace to the placer's list and names the placer as a
/// million furnace's owner.
pub struct FurnacePlaced;

#[mod_api::horizon_part]
impl ItemPart for FurnacePlaced {
    fn on_block_placed_by(&self, host: &mut dyn ServerHost, event: &mut OnBlockPlacedByEvent<'_>) {
        let Some(placer) = event.placer else {
            return;
        };
        let holder = Holder::Player(placer.uuid());
        let mut list = FURNACES.get(host.attachments(), holder).unwrap_or_default();
        list.add(event.pos);
        if FURNACES.set(host.attachments(), holder, list).is_err() {
            return;
        }
        // Only the million furnace keeps an owner (`:109`): the rainbow check follows that
        // player's list (`:646-652`).
        let Some(level) = placer.level(&*host) else {
            return;
        };
        if block_id(&*host, level, event.pos)
            .as_deref()
            .and_then(Tier::from_block)
            != Some(Tier::Million)
        {
            return;
        }
        let Some(entity) = host.block_entity(level, event.pos) else {
            return;
        };
        let mut data = Compound::new();
        data.insert(
            KEY_OWNER.into(),
            Tag::IntArray(crate::runtime::uuid_int_parts(placer.uuid()).to_vec()),
        );
        let _ = entity.merge_data(host, data);
    }
}

/// Drop a broken million furnace from its owner's list: upstream's `onRemove`
/// (`BlockIronFurnaceBase.java:288-292`) removes the position only for a furnace with an owner,
/// and only the million furnace has one. Every other tier is untouched.
pub fn forget_furnace(host: &mut dyn ServerHost, event: &OnDestroyedByPlayerEvent<'_>) {
    let Some(player) = host.player(event.player) else {
        return;
    };
    let Some(level) = player.level(&*host) else {
        return;
    };
    let Some(entity) = host.block_entity(level, event.pos) else {
        return;
    };
    let Some(owner) = entity.data(&*host).as_ref().and_then(owner_of) else {
        return;
    };
    let holder = Holder::Player(owner);
    let Ok(mut list) = FURNACES.get(host.attachments(), holder) else {
        return;
    };
    if list.remove(event.pos) {
        let _ = FURNACES.set(host.attachments(), holder, list);
    }
}

// ---------------------------------------------------------------------------
// The saved state
// ---------------------------------------------------------------------------

fn int(nbt: &Compound, key: &str) -> i32 {
    match nbt.get(&key.into()) {
        Some(Tag::Int(value)) => *value,
        _ => 0,
    }
}

fn set_int(nbt: &mut Compound, key: &str, value: i32) {
    nbt.insert(key.into(), Tag::Int(value));
}

/// The saved furnace state (`BurnTime`, `BurnTimeTotal`, `CookTime`, `CookTimeTotal`).
fn read_state(nbt: &Compound) -> State {
    State {
        burn: int(nbt, "BurnTime"),
        burn_total: int(nbt, "BurnTimeTotal"),
        progress: int(nbt, "CookTime"),
        total: int(nbt, "CookTimeTotal"),
    }
}

fn write_state(nbt: &mut Compound, state: State) {
    set_int(nbt, "BurnTime", state.burn);
    set_int(nbt, "BurnTimeTotal", state.burn_total);
    set_int(nbt, "CookTime", state.progress);
    set_int(nbt, "CookTimeTotal", state.total);
}

// ---------------------------------------------------------------------------
// The tick
// ---------------------------------------------------------------------------

/// One server tick of a tier furnace: apply a queued upgrade, then run the pure smelting rules
/// against the game's own smelting recipes and fuel values.
pub fn tick(host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
    let pos = event.pos;
    let dimension = host.dimension();
    let Some(level) = host.level(dimension) else {
        return;
    };
    // The container declares nineteen slots (three smelting, three augments, the generator's
    // fuel, six factory inputs and six factory outputs) and the menu nineteen data slots: four
    // for the flame and arrow, the mode/subtract/auto-split the drawn settings GUI highlights,
    // and the factory's six cook counters and six totals. A block entity made before a slot
    // count changed is padded rather than indexed out of bounds.
    if event.entity.items.len() < CONTAINER_SLOTS {
        event.entity.items.resize(CONTAINER_SLOTS, None);
    }
    if event.entity.data.len() < SETTINGS_DATA_SLOTS {
        event.entity.data.resize(SETTINGS_DATA_SLOTS, 0);
    }
    {
        let entity = &mut *event.entity;
        apply_pending(
            &mut *host,
            level,
            dimension,
            pos,
            &mut entity.nbt,
            &mut entity.items,
        );
    }
    let Some(tier) = block_id(&*host, level, pos)
        .as_deref()
        .and_then(Tier::from_block)
    else {
        return;
    };
    // The RED augment, read once for the block state and the recipe family: `getStateType()`
    // (`BlockIronFurnaceTileBase.java:1642-1651`) writes TYPE from it every 24 ticks in every
    // branch (`:333-335` furnace, `:897-899` factory, `:1008-1010` generator, `:1156-1158` its
    // second place). The property write is a no-op when it already holds the value (the pin's
    // contract, the same guard `sync_lit` relies on), so the jar's cadence needs no clock read.
    let red_augment = event
        .entity
        .items
        .get(AUGMENT_RED)
        .and_then(|slot| slot.as_ref())
        .map(|stack| stack.item().id(&*host));
    let _ = host.set_block_property(
        pos,
        "type",
        crate::runtime::state_type(red_augment.as_deref()),
    );
    // The `jovial` holiday state, set by a spooky/xmas item or a sneaking empty hand
    // (`BlockIronFurnaceBase.useWithoutItem`, `:124-128`) and saved as `Jovial`; the jar's
    // tile syncs the property from the field in every branch
    // (`BlockIronFurnaceTileBase.java:336-338`), which the no-op-on-unchanged write makes
    // cadence-free here too.
    let jovial = int(&event.entity.nbt, KEY_JOVIAL);
    let _ = host.set_block_property(pos, "jovial", crate::runtime::state_jovial(jovial));
    // The BLUE augment selects the mode (`isFurnace`/`isFactory`/`isGenerator`,
    // `BlockIronFurnaceTileBase.java:2165-2175`): a generator turns fuel into FE, a factory
    // cooks its parallel slots out of FE, and the smelting branch below does not run at all in
    // either (the jar's `else if` chain, `:835`/`:927`/`:1017`).
    let blue_augment = event
        .entity
        .items
        .get(AUGMENT_BLUE)
        .and_then(|slot| slot.as_ref())
        .map(|stack| stack.item().id(&*host));
    match crate::runtime::blue(blue_augment.as_deref()) {
        crate::runtime::Blue::Generator => {
            run_generator(&mut *host, level, pos, tier, event);
            return;
        }
        crate::runtime::Blue::Factory => {
            run_factory(&mut *host, level, pos, tier, event);
            return;
        }
        crate::runtime::Blue::Furnace => {}
    }
    let before = read_state(&event.entity.nbt);

    // The RED augment slot also selects the cooking recipe family (upstream `checkRecipeType`,
    // `BlockIronFurnaceTileBase.java:220-237`): blasting or smoking while its augment sits
    // there, plain smelting otherwise.
    let recipe = event
        .entity
        .items
        .get(INPUT)
        .and_then(|slot| slot.as_ref())
        .and_then(|stack| cooking_recipe(&*host, level, stack, red_augment.as_deref()));
    let recipe_time = recipe.as_ref().map(|matched| matched.processing_time);
    let result = recipe.as_ref().map(|matched| matched.output.clone());

    let stored = event
        .entity
        .items
        .get(OUTPUT)
        .and_then(|slot| slot.as_ref());
    let output_ok = match (&result, stored) {
        (Some(_), None) => true,
        (Some(result), Some(stored)) => {
            let max = host.max_stack_size(result.item()).unwrap_or(64).min(64);
            stored.same_item(result)
                && stored.same_components(result)
                && stored.count().saturating_add(result.count()) <= max
        }
        (None, _) => false,
    };
    let fuel_time = event
        .entity
        .items
        .get(FUEL)
        .and_then(|slot| slot.as_ref())
        .and_then(|fuel| host.item_burn_time(fuel.item()))
        .map_or(0, |ticks| ticks.max(0) as u32);
    let input_present = event
        .entity
        .items
        .get(INPUT)
        .is_some_and(|slot| slot.as_ref().is_some_and(|stack| stack.count() > 0));
    // The GREEN augment slot: speed halves the cook time while fuel raises it by a quarter
    // and doubles the burn (`getCookTime`, `BlockIronFurnaceTileBase.java:239-254`, and the
    // burn at `:1076-1092`).
    let green_augment = event
        .entity
        .items
        .get(AUGMENT_GREEN)
        .and_then(|slot| slot.as_ref())
        .map(|stack| stack.item().id(&*host));
    let green = crate::runtime::green(green_augment.as_deref());

    let mut state = before;
    let step = crate::runtime::tick(
        &mut state,
        Tick {
            base_ticks: tier.base_ticks(),
            has_input: input_present,
            recipe_time,
            fuel_time,
            output_ok,
            green,
        },
    );

    if step.consume_fuel {
        consume_fuel(&mut *host, level, pos, &mut event.entity.items, FUEL);
    }
    if step.smelt {
        if let Some(result) = &result {
            smelt_one(&mut *host, &mut event.entity.items, result);
        }
        // Upstream's `setRecipeUsed` (`BlockIronFurnaceTileBase.java:2081-2085`) counts each
        // completed smelt; its experience is kept here in hundredths and awarded on take/break.
        if let Some(matched) = &recipe {
            let stored = int(&event.entity.nbt, KEY_EXPERIENCE);
            set_int(
                &mut event.entity.nbt,
                KEY_EXPERIENCE,
                xp_after_smelt(stored, matched.experience),
            );
        }
    }
    // The result left the furnace (the player took it from the menu, or a hopper pulled it):
    // release the stored experience where the furnace stands, as upstream does when the result
    // slot is taken (`SlotIronFurnace.java:67`). The `menu_slot_take` hook does not reach a mod
    // in this build (measured in run 49774068003: the take left `xp=1.00` stored), so the tick
    // observes the emptied slot instead, which covers a hopper pull as well.
    let output_empty = event
        .entity
        .items
        .get(OUTPUT)
        .is_none_or(|slot| slot.is_none());
    release_experience(&mut *host, level, pos, &mut event.entity.nbt, output_empty);

    write_state(&mut event.entity.nbt, state);
    // The vanilla furnace menu's data slots: the flame's two and the arrow's two.
    event.entity.data[0] = state.burn;
    event.entity.data[1] = state.burn_total;
    event.entity.data[2] = state.progress;
    event.entity.data[3] = state.total;
    sync_lit(&mut *host, pos, state.is_burning());
    // Mirror the gated comparator strength from the live slots; the Part's `analog_output` hook
    // cannot resolve this block entity from its position, so it reads the mirror instead.
    let mode = int(&event.entity.nbt, KEY_REDSTONE_MODE);
    let subtract = int(&event.entity.nbt, KEY_REDSTONE_SUBTRACT);
    let auto_split = int(&event.entity.nbt, KEY_AUTO_SPLIT);
    event.entity.data[4] = mode;
    event.entity.data[5] = subtract;
    event.entity.data[6] = auto_split;
    // The comparator counts the jar's furnace slots [0,1,2] only (`BlockIronFurnaceBase.java:
    // 305-343`), so the augment slots never change the strength.
    publish_signal(
        &mut *host,
        level,
        pos,
        &event.entity.items[..=OUTPUT],
        mode,
        subtract,
    );
}

/// The saved generator burn in twentieths of a tick (the jar's `generatorBurn` is a tick count in
/// a double), the total the current fuel started with (the flame's denominator), and the FE
/// buffer - which is the energy capability's own saved key, `energy`, an int.
const KEY_GENERATOR_BURN: &str = "GeneratorBurn";
const KEY_GENERATOR_BURN_TOTAL: &str = "GeneratorBurnTotal";
const KEY_ENERGY: &str = "energy";

/// An item's food nutrition from its default `minecraft:food` component, 0 when it is no food.
/// The pin's `item_default_component` reads the item prototype (a stack's patched component is
/// not read), which is the same granularity as the jar's per-item `SMOKING_BURNS` cache.
fn food_nutrition(host: &dyn Host, item: mod_api::ItemKey) -> i32 {
    let Some(Tag::Compound(food)) = host.item_default_component(item, "minecraft:food") else {
        return 0;
    };
    match food.get(&"nutrition".into()) {
        Some(Tag::Int(value)) => *value,
        Some(Tag::Long(value)) => i32::try_from(*value).unwrap_or(0),
        Some(Tag::Double(bits)) => f64::from_bits(*bits) as i32,
        _ => 0,
    }
}

/// The FE a `ironfurnaces:generator_blasting` recipe declares for `stack`, from the recipes in
/// force: the jar's `getRecipeGeneratorBlasting` (`BlockIronFurnaceTileBase.java:215-217`),
/// which is `null` when nothing matches. The engine publishes a mod type's file JSON through
/// `recipes_of_type`; the ingredient is normalized from the file's vanilla object form to the
/// text `Host::recipe_ingredient` reads, then tested as `Ingredient.test`.
fn blasting_energy(host: &dyn Host, stack: &ItemStack) -> Option<u32> {
    for recipe in host.recipes_of_type(GENERATOR_RECIPE_TYPE).iter() {
        let json = recipe.json.as_ref();
        let Some(text) = json.get("ingredient").and_then(ingredient_text) else {
            continue;
        };
        let Ok(Some(ingredient)) = host.recipe_ingredient(&text) else {
            continue;
        };
        if ingredient.test(host, stack) {
            let energy = json.get("energy").and_then(|value| value.as_u64());
            return Some(u32::try_from(energy.unwrap_or(0)).unwrap_or(u32::MAX));
        }
    }
    None
}

/// An ingredient as `Host::recipe_ingredient` reads it: one bare item id, a `#tag`, or a list
/// of those. Recipe files write vanilla's object form (`{"item": …}` / `{"tag": …}`), which the
/// host refuses, so flatten it to the text it takes.
fn ingredient_text(json: &mod_api::serde_json::Value) -> Option<String> {
    use mod_api::serde_json::Value;
    fn one(value: &Value) -> Option<Value> {
        match value {
            Value::String(_) => Some(value.clone()),
            Value::Object(fields) => match (fields.get("item"), fields.get("tag")) {
                (Some(item), _) => Some(item.clone()),
                (None, Some(Value::String(tag))) => Some(Value::String(format!("#{tag}"))),
                _ => None,
            },
            _ => None,
        }
    }
    match json {
        Value::Array(entries) => {
            let items: Vec<Value> = entries.iter().filter_map(one).collect();
            if items.is_empty() {
                None
            } else {
                Some(Value::Array(items).to_string())
            }
        }
        other => one(other).map(|value| value.to_string()),
    }
}

/// One server tick of the generator mode (`BlockIronFurnaceTileBase.java:927-1015`), the branch a
/// generator augment in BLUE selects: burn the fuel in the generator slot into the FE buffer the
/// block declares, stop at capacity, and light while burning.
fn run_generator(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    tier: Tier,
    event: &mut BlockEntityTickEvent<'_>,
) {
    let entity = &mut *event.entity;
    let green = crate::runtime::green(
        entity
            .items
            .get(AUGMENT_GREEN)
            .and_then(|slot| slot.as_ref())
            .map(|stack| stack.item().id(&*host))
            .as_deref(),
    );
    // The RED slot selects the burn source (`getGeneratorBurn`, `:412-436`): the fuel's burn
    // time, a food's nutrition under the smoking augment, or the matched GeneratorRecipe's
    // energy / 20 under blasting.
    let red = entity
        .items
        .get(AUGMENT_RED)
        .and_then(|slot| slot.as_ref())
        .map(|stack| stack.item().id(&*host));
    let (fuel_time, nutrition) = entity
        .items
        .get(GENERATOR_FUEL)
        .and_then(|slot| slot.as_ref())
        .map_or((0, 0), |fuel| {
            let time = host
                .item_burn_time(fuel.item())
                .map_or(0, |ticks| ticks.max(0) as u32);
            (time, food_nutrition(&*host, fuel.item()))
        });
    let cooking = crate::runtime::cooking(red.as_deref());
    let recipe_energy = match cooking {
        crate::runtime::Cooking::Blasting => entity
            .items
            .get(GENERATOR_FUEL)
            .and_then(|slot| slot.as_ref())
            .and_then(|fuel| blasting_energy(&*host, fuel)),
        _ => None,
    };
    let raw_burn = crate::runtime::generator_raw_burn(cooking, fuel_time, nutrition, recipe_energy);
    let mut generator = crate::runtime::Generator {
        burn: int(&entity.nbt, KEY_GENERATOR_BURN),
        energy: int(&entity.nbt, KEY_ENERGY),
    };
    let rf = crate::runtime::generation(tier.generation(), green);
    let step =
        crate::runtime::generator_tick(&mut generator, raw_burn, rf, tier.energy_capacity(), green);
    if step.consume_fuel {
        consume_fuel(host, level, pos, &mut entity.items, GENERATOR_FUEL);
        set_int(&mut entity.nbt, KEY_GENERATOR_BURN_TOTAL, step.started);
    }
    set_int(&mut entity.nbt, KEY_GENERATOR_BURN, generator.burn);
    // The capability serves this key: it must be the saved int the pin's docs name.
    set_int(&mut entity.nbt, KEY_ENERGY, generator.energy);
    // The flame data slots show the remaining burn; the arrow has no meaning in this mode.
    entity.data[0] = generator.burn / 20;
    entity.data[1] = int(&entity.nbt, KEY_GENERATOR_BURN_TOTAL) / 20;
    entity.data[2] = 0;
    entity.data[3] = 0;
    sync_lit(host, pos, generator.burn > 0);
    let mode = int(&entity.nbt, KEY_REDSTONE_MODE);
    let subtract = int(&entity.nbt, KEY_REDSTONE_SUBTRACT);
    let auto_split = int(&entity.nbt, KEY_AUTO_SPLIT);
    entity.data[4] = mode;
    entity.data[5] = subtract;
    entity.data[6] = auto_split;
    // The jar's generator branch reads the energy handler for its comparator. Recorded
    // deviation from the jar, which computes container fullness over slots [1, 2, 6]
    // (BlockIronFurnaceBase.java:305-343): the port answers the FE buffer, the generator's
    // meaningful state (the 2026-12-19 notes section measures both).
    publish_strength(
        host,
        level,
        pos,
        energy_signal(generator.energy, tier.energy_capacity()),
        mode,
        subtract,
    );
    // The jar's `energyOut()` (:988): the buffer is offered to the neighbours. A block entity
    // is out of the world during its own tick, so the move waits for `level_tick_post`.
    queue_energy_push(level, pos);
    // The rainbow block (:713-752) runs in the generator branch of the million furnace.
    if tier == Tier::Million {
        rainbow_tick(&mut *host, level, pos, &entity.nbt);
    }
}

/// The jar's rainbow block (`BlockIronFurnaceTileBase.java:713-752`): a generator-mode million
/// furnace with an online owner scans that player's furnace list for one generating furnace of
/// each checked tier (and at most one generator-mode million), writes the `rainbow` state and,
/// when ready, hands `Config.rainbow_furnace.rainbow_generation` (50,000) FE per tick to its
/// output neighbours (`rainbowEnergyOut`, `:1188-1213`).
fn rainbow_tick(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], nbt: &Compound) {
    let owner = owner_of(nbt);
    // Upstream reads the owner's list only while that player is online (`:646-652`).
    let online = owner.filter(|owner| host.player(*owner).is_some());
    let ready = online.is_some_and(|owner| rainbow_ready_of(&mut *host, level, pos, owner));
    let _ = host.set_block_property(pos, "rainbow", if ready { "true" } else { "false" });
    if ready {
        queue_rainbow_push(level, pos);
    }
}

/// Scan the owner's list and answer the jar's rainbow condition. The ticking furnace is in the
/// list but cannot read itself during its tick, so it is counted here: it is generator mode by
/// construction (`rainbow_tick` runs only from the generator branch).
fn rainbow_ready_of(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    owner: u128,
) -> bool {
    let list = FURNACES
        .get(host.attachments(), Holder::Player(owner))
        .unwrap_or_default();
    let mut scan = RainbowScan::default();
    scan.see(Tier::Million, true, true);
    for at in list.entries() {
        if *at == pos {
            continue;
        }
        // An unloaded chunk has no block entity to read. Upstream force-loads the chunk
        // (`level.getChunkAt(pos).setLoaded(true)`, `:671`); the pin has no such write in a
        // block entity's tick, so an unloaded position is skipped (recorded difference).
        let Some(tier) = block_id(&*host, level, *at)
            .as_deref()
            .and_then(Tier::from_block)
        else {
            continue;
        };
        let Some(entity) = host.block_entity(level, *at) else {
            continue;
        };
        let data = entity.data(&*host).unwrap_or_default();
        let generating = crate::runtime::rainbow_generating(
            int(&data, KEY_GENERATOR_BURN),
            int(&data, KEY_ENERGY),
            tier.energy_capacity(),
        );
        let generator_mode = tier == Tier::Million
            && entity
                .item_slot(&*host, AUGMENT_BLUE as u32)
                .ok()
                .flatten()
                .map(|stack| stack.item().id(&*host))
                .is_some_and(|id| id == "ironfurnaces:augment_generator");
        scan.see(tier, generating, generator_mode);
    }
    crate::runtime::rainbow_ready(&scan)
}

/// The comparator signal of an energy buffer, as the pin's `EnergyHandler::comparator_signal`:
/// 0 empty, else `1 + floor(14 * amount / capacity)`.
fn energy_signal(amount: i32, capacity: i32) -> i32 {
    if amount <= 0 || capacity <= 0 {
        return 0;
    }
    let amount = amount.min(capacity) as u64;
    let capacity = capacity as u64;
    (1 + 14 * amount / capacity) as i32
}

/// The factory's saved per-slot keys, one int each: the jar's `FactoryCookTime`/
/// `FactoryTotalCookTime` int arrays (index-suffixed here) and `usedRF` (not saved upstream;
/// kept so the item's FE correction survives a reload).
const KEY_FACTORY_COOK: &str = "FactoryCookTime";
const KEY_FACTORY_TOTAL: &str = "FactoryTotalCookTime";
const KEY_FACTORY_USED: &str = "FactoryUsedRF";

fn factory_key(base: &str, index: usize) -> String {
    format!("{base}{index}")
}

/// One server tick of the factory mode (`BlockIronFurnaceTileBase.java:835-925`), the branch a
/// factory augment in BLUE selects: the tier's active slots (`factory_range`) cook in parallel,
/// each from its own recipe and total, out of the FE buffer the block declares.
fn run_factory(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    tier: Tier,
    event: &mut BlockEntityTickEvent<'_>,
) {
    let entity = &mut *event.entity;
    let red = entity
        .items
        .get(AUGMENT_RED)
        .and_then(|slot| slot.as_ref())
        .map(|stack| stack.item().id(&*host));
    let green = crate::runtime::green(
        entity
            .items
            .get(AUGMENT_GREEN)
            .and_then(|slot| slot.as_ref())
            .map(|stack| stack.item().id(&*host))
            .as_deref(),
    );
    let mut energy = int(&entity.nbt, KEY_ENERGY);
    let auto_split = int(&entity.nbt, KEY_AUTO_SPLIT) == 1;
    if auto_split {
        // `:847-849`: the jar spreads the inputs before cooking each tick.
        split_factory_inputs(&mut entity.items, tier, false);
    }
    for index in crate::runtime::factory_range(tier) {
        let input_slot = FACTORY_INPUT[index];
        let output_slot = FACTORY_OUTPUT[index];
        // The recipe, the output's room and whether an input is there, with every borrow of the
        // item list ended before the smelt writes it.
        let (recipe, output_ok, has_input) = {
            let input = entity.items.get(input_slot).and_then(|slot| slot.as_ref());
            let recipe =
                input.and_then(|stack| cooking_recipe(&*host, level, stack, red.as_deref()));
            let stored = entity.items.get(output_slot).and_then(|slot| slot.as_ref());
            let output_ok = match (recipe.as_ref().map(|matched| &matched.output), stored) {
                (Some(_), None) => true,
                (Some(result), Some(stored)) => {
                    let max = host.max_stack_size(result.item()).unwrap_or(64).min(64);
                    stored.same_item(result)
                        && stored.same_components(result)
                        && stored.count().saturating_add(result.count()) <= max
                }
                (None, _) => false,
            };
            (recipe, output_ok, input.is_some())
        };
        let recipe_time = recipe.as_ref().map(|matched| matched.processing_time);
        let mut slot = crate::runtime::FactorySlot {
            cook: int(&entity.nbt, &factory_key(KEY_FACTORY_COOK, index)),
            total: int(&entity.nbt, &factory_key(KEY_FACTORY_TOTAL, index)),
            used: int(&entity.nbt, &factory_key(KEY_FACTORY_USED, index)),
        };
        let step = crate::runtime::factory_tick(
            &mut slot,
            &mut energy,
            recipe_time,
            has_input,
            output_ok,
            tier.base_ticks(),
            green,
        );
        if step.smelt
            && let Some(matched) = &recipe
        {
            if auto_split {
                // `:878-880`: after a slot completes (before the item is moved) the jar
                // re-splits with the empty-slot guard skipped.
                split_factory_inputs(&mut entity.items, tier, true);
            }
            factory_smelt(&mut entity.items, input_slot, output_slot, &matched.output);
            let stored = int(&entity.nbt, KEY_EXPERIENCE);
            set_int(
                &mut entity.nbt,
                KEY_EXPERIENCE,
                xp_after_smelt(stored, matched.experience),
            );
        }
        set_int(
            &mut entity.nbt,
            &factory_key(KEY_FACTORY_COOK, index),
            slot.cook,
        );
        set_int(
            &mut entity.nbt,
            &factory_key(KEY_FACTORY_TOTAL, index),
            slot.total,
        );
        set_int(
            &mut entity.nbt,
            &factory_key(KEY_FACTORY_USED, index),
            slot.used,
        );
        entity.data[7 + index] = slot.cook;
        entity.data[13 + index] = slot.total;
    }
    set_int(&mut entity.nbt, KEY_ENERGY, energy);
    // The flame is lit while any slot cooks (`isFactoryCooking`, :457-464); the arrow has no
    // meaning in this mode.
    let cooking = (0..6).any(|index| int(&entity.nbt, &factory_key(KEY_FACTORY_COOK, index)) > 0);
    entity.data[0] = 0;
    entity.data[1] = 0;
    entity.data[2] = 0;
    entity.data[3] = 0;
    let mode = int(&entity.nbt, KEY_REDSTONE_MODE);
    let subtract = int(&entity.nbt, KEY_REDSTONE_SUBTRACT);
    entity.data[4] = mode;
    entity.data[5] = subtract;
    entity.data[6] = if auto_split { 1 } else { 0 };
    sync_lit(host, pos, cooking);
    // The jar's comparator in factory mode counts the factory's own slots
    // (`BlockIronFurnaceBase.java:305-343`), not the furnace's three.
    publish_factory_signal(host, level, pos, &entity.items, tier, mode, subtract);
    // The factory takes FE in; its own buffer is out of the world during this tick, so the
    // actual move waits for `level_tick_post`.
    queue_energy_pull(level, pos);
    let outputs_empty = FACTORY_OUTPUT
        .iter()
        .all(|slot| entity.items.get(*slot).is_none_or(|slot| slot.is_none()));
    release_experience(host, level, pos, &mut entity.nbt, outputs_empty);
}

/// The jar's auto-split over the tier's active factory inputs (`split`,
/// `BlockIronFurnaceTileBase.java:540`): the slots are read into [`crate::runtime::SplitItem`]s
/// (an identity per distinct item, in first-seen order), the pure rule runs, and the counts are
/// written back - including the one item the fill puts into an empty input.
fn split_factory_inputs(items: &mut [Option<ItemStack>], tier: Tier, full_check: bool) {
    let slots: Vec<usize> = crate::runtime::factory_range(tier)
        .map(|index| FACTORY_INPUT[index])
        .collect();
    let mut representatives: Vec<ItemStack> = Vec::new();
    let mut model: Vec<Option<crate::runtime::SplitItem>> = Vec::with_capacity(slots.len());
    for slot in &slots {
        match items.get(*slot).and_then(|stack| stack.as_ref()) {
            None => model.push(None),
            Some(stack) => {
                let known = representatives
                    .iter()
                    .position(|known| known.same_item(stack));
                let item = match known {
                    Some(index) => index,
                    None => {
                        representatives.push(stack.clone());
                        representatives.len() - 1
                    }
                };
                model.push(Some(crate::runtime::SplitItem {
                    item: u32::try_from(item).unwrap_or(0),
                    count: i32::try_from(stack.count()).unwrap_or(0),
                }));
            }
        }
    }
    crate::runtime::auto_split(&mut model, full_check);
    for (index, slot) in slots.iter().enumerate() {
        let entry = match model[index] {
            Some(entry) => entry,
            None => continue,
        };
        match items.get_mut(*slot).and_then(|stack| stack.as_mut()) {
            Some(stack) => {
                let count = u32::try_from(entry.count).unwrap_or(0);
                if stack.count() != count {
                    let _ = stack.set_count(count);
                }
            }
            None => {
                if let Some(representative) = representatives.get(entry.item as usize) {
                    let mut stack = representative.clone();
                    let _ = stack.set_count(1);
                    if let Some(target) = items.get_mut(*slot) {
                        *target = Some(stack);
                    }
                }
            }
        }
    }
}

/// Move one factory item from its input into the output beside it (`smeltFactoryItem`, `:1735-
/// 1755`): grow the output, then shrink the input by one.
fn factory_smelt(items: &mut [Option<ItemStack>], input: usize, output: usize, result: &ItemStack) {
    match items.get_mut(output).and_then(|slot| slot.as_mut()) {
        Some(stored) => {
            let _ = stored.set_count(stored.count().saturating_add(result.count()));
        }
        None => {
            if let Some(slot) = items.get_mut(output) {
                *slot = Some(result.clone());
            }
        }
    }
    if let Some(Some(mut stack)) = items.get(input).cloned() {
        let left = stack.count().saturating_sub(1);
        if left == 0 {
            items[input] = None;
        } else if stack.set_count(left).is_ok() {
            items[input] = Some(stack);
        }
    }
}

/// Factory positions queued for an energy pull, by level: a block entity is out of the world
/// during its own tick, so the move happens at `level_tick_post`, where both ends are back (the
/// pin's own rule for cross-block exchange).
static FACTORY_PULL: Mutex<Vec<(LevelRef, [i32; 3])>> = Mutex::new(Vec::new());

/// Generator positions queued for an energy push, by level: the jar's generator branch calls
/// `energyOut()` every tick (`BlockIronFurnaceTileBase.java:988`), and the same
/// out-of-the-world rule waits for `level_tick_post`.
static GENERATOR_PUSH: Mutex<Vec<(LevelRef, [i32; 3])>> = Mutex::new(Vec::new());

/// Million furnaces whose rainbow output is due at their level's `level_tick_post`, once each:
/// the jar's `rainbowEnergyOut()` runs inside the furnace's own tick, where the neighbour is
/// out of reach, so the insert waits for the level tick's end like the generator's push.
static RAINBOW_PUSH: Mutex<Vec<(LevelRef, [i32; 3])>> = Mutex::new(Vec::new());

/// Queue one million furnace for its level's rainbow output, once.
fn queue_rainbow_push(level: LevelRef, pos: [i32; 3]) {
    let mut queue = RAINBOW_PUSH
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    if !queue
        .iter()
        .any(|(queued, at)| *queued == level && *at == pos)
    {
        queue.push((level, pos));
    }
}

/// One million furnace's rainbow output (`rainbowEnergyOut`, `BlockIronFurnaceTileBase.java:
/// 1188-1213`): the configured FE is created and inserted into every output neighbour that can
/// receive and is not full, split evenly among them. The port's default face map (the jar's
/// `placeConfig()`) makes DOWN the one energy-out face; the per-face settings GUI is not
/// carried. Returns what was inserted.
fn push_rainbow(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> u32 {
    let side = Direction::Down;
    let [dx, dy, dz] = side.normal();
    let neighbour = [pos[0] + dx, pos[1] + dy, pos[2] + dz];
    host.transaction(|host, tx| -> Result<u32, ()> {
        let Some(to) = level.capability(&mut *host, &ENERGY, neighbour, Some(side.opposite()))
        else {
            return Ok(0);
        };
        let amount = i32::try_from(to.amount(&mut *host)).unwrap_or(i32::MAX);
        let capacity = i32::try_from(to.capacity(&mut *host)).unwrap_or(0);
        // The jar collects a neighbour only when it can receive and is not full
        // (`:1196-1201`), then splits the total by the number collected.
        let targets = u32::from(amount < capacity);
        let want = crate::runtime::rainbow_split(crate::runtime::RAINBOW_GENERATION, targets);
        if want == 0 {
            return Ok(0);
        }
        Ok(to.insert(&mut *host, tx, want))
    })
    .unwrap_or(0)
}

/// Queue one factory for its level's energy pull, once.
fn queue_energy_pull(level: LevelRef, pos: [i32; 3]) {
    let mut queue = FACTORY_PULL
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    if !queue
        .iter()
        .any(|(queued, at)| *queued == level && *at == pos)
    {
        queue.push((level, pos));
    }
}

/// Queue one generator for its level's energy push, once.
fn queue_energy_push(level: LevelRef, pos: [i32; 3]) {
    let mut queue = GENERATOR_PUSH
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    if !queue
        .iter()
        .any(|(queued, at)| *queued == level && *at == pos)
    {
        queue.push((level, pos));
    }
}

/// After a level's tick: the queued generators push their FE into their neighbours, then every
/// queued factory pulls FE from the energy handlers beside it, through the ENERGY capability
/// (`move_energy`, the counterpart of `native_move_energy`).
///
/// One FE unit moves once per tick: each move is a transaction that extracts before it inserts,
/// so a second move in the same tick sees the debited source. A generator that received a push
/// itself does not push in the same tick (no chain A -> B -> C), and a factory's pull skips a
/// source that pushed this tick (one source, one transfer).
pub fn on_level_tick_post(host: &mut dyn ServerHost, level: LevelRef) {
    let pushes = {
        let mut queue = GENERATOR_PUSH
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        std::mem::take(&mut *queue)
    };
    let mut pushed: Vec<[i32; 3]> = Vec::new();
    let mut received: Vec<[i32; 3]> = Vec::new();
    let mut later_push = Vec::new();
    for (queued_level, generator) in pushes {
        if queued_level != level {
            later_push.push((queued_level, generator));
            continue;
        }
        if received.contains(&generator) {
            continue;
        }
        let Some(tier) = block_id(&*host, level, generator)
            .as_deref()
            .and_then(Tier::from_block)
        else {
            continue;
        };
        if push_energy(host, level, generator, tier) > 0 {
            pushed.push(generator);
            let [dx, dy, dz] = Direction::Down.normal();
            received.push([generator[0] + dx, generator[1] + dy, generator[2] + dz]);
        }
    }
    if !later_push.is_empty() {
        GENERATOR_PUSH
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .extend(later_push);
    }

    let rainbows = {
        let mut queue = RAINBOW_PUSH
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        std::mem::take(&mut *queue)
    };
    let mut later_rainbow = Vec::new();
    for (queued_level, million) in rainbows {
        if queued_level != level {
            later_rainbow.push((queued_level, million));
            continue;
        }
        push_rainbow(host, level, million);
    }
    if !later_rainbow.is_empty() {
        RAINBOW_PUSH
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .extend(later_rainbow);
    }

    let pulls = {
        let mut queue = FACTORY_PULL
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        std::mem::take(&mut *queue)
    };
    if pulls.is_empty() {
        return;
    }
    let mut later = Vec::new();
    for (queued_level, factory) in pulls {
        if queued_level != level {
            later.push((queued_level, factory));
            continue;
        }
        if !block_id(&*host, level, factory)
            .as_deref()
            .is_some_and(|id| Tier::from_block(id).is_some())
        {
            continue;
        }
        pull_energy(host, level, factory, &pushed);
    }
    if !later.is_empty() {
        FACTORY_PULL
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .extend(later);
    }
}

/// One generator's push (`energyOut()`, `BlockIronFurnaceTileBase.java:1216-1244`): offer the FE
/// buffer to the neighbour below - the jar's default energy-out face (`placeConfig()` writes
/// DOWN=2; the per-face settings GUI is not carried) - through the ENERGY capability, only
/// where the neighbour can receive and is not full (the offer is
/// [`crate::runtime::generator_push`]). Returns what moved.
fn push_energy(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], tier: Tier) -> u32 {
    let side = Direction::Down;
    let [dx, dy, dz] = side.normal();
    let neighbour = [pos[0] + dx, pos[1] + dy, pos[2] + dz];
    let capacity = tier.energy_capacity();
    host.transaction(|host, tx| -> Result<u32, ()> {
        let Some(from) = level.capability(&mut *host, &ENERGY, pos, Some(side)) else {
            return Ok(0);
        };
        let Some(to) = level.capability(&mut *host, &ENERGY, neighbour, Some(side.opposite()))
        else {
            return Ok(0);
        };
        let want = crate::runtime::generator_push(
            i32::try_from(from.amount(&mut *host)).unwrap_or(i32::MAX),
            capacity,
            i32::try_from(to.amount(&mut *host)).unwrap_or(i32::MAX),
            i32::try_from(to.capacity(&mut *host)).unwrap_or(0),
        );
        if want == 0 {
            return Ok(0);
        }
        Ok(move_energy(&mut *host, &from, &to, want, tx).unwrap_or(0))
    })
    .unwrap_or(0)
}

/// One factory's six neighbours: move their FE into the factory's own buffer, one transaction per
/// side so a handler that refuses leaves the others untouched. A neighbour that pushed this tick
/// is skipped - one source, one transfer.
fn pull_energy(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], pushed: &[[i32; 3]]) {
    for side in Direction::ALL {
        let [dx, dy, dz] = side.normal();
        let neighbour = [pos[0] + dx, pos[1] + dy, pos[2] + dz];
        if pushed.contains(&neighbour) {
            continue;
        }
        let _ = host.transaction(|host, tx| -> Result<u32, ()> {
            let Some(from) =
                level.capability(&mut *host, &ENERGY, neighbour, Some(side.opposite()))
            else {
                return Ok(0);
            };
            let Some(to) = level.capability(&mut *host, &ENERGY, pos, Some(side)) else {
                return Ok(0);
            };
            Ok(move_energy(&mut *host, &from, &to, u32::MAX, tx).unwrap_or(0))
        });
    }
}

/// Award the stored experience's whole points at the furnace when its result is gone (the take or
/// a hopper pull), keeping the fraction.
fn release_experience(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    nbt: &mut Compound,
    output_empty: bool,
) {
    if let Some((points, kept)) = xp_release(int(nbt, KEY_EXPERIENCE), output_empty) {
        let (x, y, z) = (
            f64::from(pos[0]) + 0.5,
            f64::from(pos[1]) + 0.5,
            f64::from(pos[2]) + 0.5,
        );
        if level.award_experience(&mut *host, x, y, z, points) {
            set_int(nbt, KEY_EXPERIENCE, kept);
        }
    }
}

/// The cooking recipe for `stack` in the family the RED augment slot selects, through the
/// game's own matcher (a data pack's recipe of that type included).
fn cooking_recipe(
    host: &dyn Host,
    level: LevelRef,
    stack: &ItemStack,
    red_augment: Option<&str>,
) -> Option<RecipeMatch> {
    static KINDS: OnceLock<[Option<Identifier>; 3]> = OnceLock::new();
    let kinds = KINDS.get_or_init(|| {
        [
            "minecraft:smelting",
            "minecraft:blasting",
            "minecraft:smoking",
        ]
        .map(|id| Identifier::parse(id).ok())
    });
    let index = match crate::runtime::cooking(red_augment) {
        crate::runtime::Cooking::Smelting => 0,
        crate::runtime::Cooking::Blasting => 1,
        crate::runtime::Cooking::Smoking => 2,
    };
    let kind = kinds[index].as_ref()?;
    let input = RecipeInput::Single(stack.clone());
    level.recipe_for(host, kind, &input).ok().flatten()
}

/// Restore a queued upgrade into the new tier's block entity, when it is that tier.
fn apply_pending(
    host: &mut dyn ServerHost,
    level: LevelRef,
    dimension: &str,
    pos: [i32; 3],
    nbt: &mut Compound,
    items: &mut Vec<Option<ItemStack>>,
) {
    let Some(block) = block_id(&*host, level, pos) else {
        return;
    };
    let Some(contents) = queued().take_for(dimension, pos, &block) else {
        return;
    };
    *items = contents.items;
    if items.len() < CONTAINER_SLOTS {
        items.resize(CONTAINER_SLOTS, None);
    }
    write_state(nbt, contents.state);
}

/// Move `contents` into the block entity at `pos`, all or nothing: every slot and the saved state
/// in one transaction, so a failure leaves the replacement as it was and the caller can queue the
/// contents instead. Returns whether the replacement took them.
fn install_contents(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    contents: &Contents,
) -> bool {
    let mut state = Compound::new();
    write_state(&mut state, contents.state);
    host.transaction(|host, tx| -> Result<bool, ()> {
        let Some(entity) = host.block_entity(level, pos) else {
            return Ok(false);
        };
        for (slot, stack) in contents.items.iter().enumerate() {
            entity
                .set_item_slot(host, tx, slot as u32, stack.clone())
                .map_err(|_| ())?;
        }
        entity.merge_data(host, state.clone()).map_err(|_| ())?;
        Ok(true)
    })
    .unwrap_or(false)
}

/// The block id at `pos`, or none outside a loaded block.
fn block_id(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<String> {
    level.block(host, pos).map(|key| key.id(host))
}

/// `Item.getCraftingRemainder`: take one fuel item from `slot` and keep what it leaves (a lava
/// bucket leaves an empty bucket), dropping the remainder when the slot cannot hold it.
fn consume_fuel(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    items: &mut [Option<ItemStack>],
    slot: usize,
) {
    let Some(fuel) = items.get(slot).and_then(|slot| slot.clone()) else {
        return;
    };
    let remainder = host.item_crafting_remainder(&fuel);
    let Some(target) = items.get_mut(slot) else {
        return;
    };
    let left = target
        .as_ref()
        .map_or(0, |stack| stack.count().saturating_sub(1));
    if left == 0 {
        *target = remainder;
    } else if let Some(mut stack) = target.clone()
        && stack.set_count(left).is_ok()
    {
        *target = Some(stack);
        if let Some(remainder) = remainder {
            let _ = level.spawn_item(
                &mut *host,
                f64::from(pos[0]) + 0.5,
                f64::from(pos[1]) + 1.0,
                f64::from(pos[2]) + 0.5,
                remainder,
                10,
            );
        }
    }
}

/// One item into the result, the wet-sponge rule beside it (`AbstractFurnaceBlockEntity` empties a
/// bucket of water over a wet sponge in the fuel slot).
fn smelt_one(host: &mut dyn ServerHost, items: &mut [Option<ItemStack>], result: &ItemStack) {
    let wet_sponge = items
        .get(INPUT)
        .and_then(|slot| slot.as_ref())
        .is_some_and(|stack| stack.item().id(&*host) == WET_SPONGE);
    let bucket = items
        .get(FUEL)
        .and_then(|slot| slot.as_ref())
        .is_some_and(|stack| stack.item().id(&*host) == BUCKET);
    if wet_sponge
        && bucket
        && let Some(key) = item_key(&*host, WATER_BUCKET)
    {
        items[FUEL] = Some(ItemStack::of(key));
    }
    match items.get_mut(OUTPUT).and_then(|slot| slot.as_mut()) {
        Some(output) => {
            let _ = output.set_count(output.count().saturating_add(result.count()));
        }
        None => items[OUTPUT] = Some(result.clone()),
    }
    if let Some(Some(mut input)) = items.get(INPUT).cloned() {
        let left = input.count().saturating_sub(1);
        if left == 0 {
            items[INPUT] = None;
        } else if input.set_count(left).is_ok() {
            items[INPUT] = Some(input);
        }
    }
}

/// `lit` follows `isBurning`, as `AbstractFurnaceBlockEntity.setLit` writes its block state. The
/// property write is a no-op when it already holds the value, so no read is needed.
fn sync_lit(host: &mut dyn ServerHost, pos: [i32; 3], lit: bool) {
    let _ = host.set_block_property(pos, "lit", if lit { "true" } else { "false" });
}

// ---------------------------------------------------------------------------
// The tier-upgrade click
// ---------------------------------------------------------------------------

/// `ItemUpgrade.useOn`: right-click a compatible furnace with an upgrade item to replace it with
/// the next tier, keeping its contents and smelting state, consuming one item. It runs before the
/// furnace's own use, which would otherwise open its menu.
pub fn right_click(host: HostSide<'_>, event: &mut mod_api::RightClickBlockEvent<'_>) -> Flow {
    if event.cancelled || event.click.hand != Hand::Main {
        return Flow::Continue;
    }
    let click = event.click;
    let pos = click.pos;
    let held = click.stack.cloned();
    let HostSide::Server(server) = host else {
        return Flow::Continue;
    };
    // The holiday interaction first (`useWithoutItem`, `:124-128`): a spooky or xmas item in
    // hand (not sneaking) recolours the furnace, and a sneaking empty hand resets it.
    let held_id = click.stack.map(|stack| stack.item().id(&*server));
    let Some(player) = server.player(click.player) else {
        return Flow::Continue;
    };
    if holiday_click(&mut *server, player, pos, held_id.as_deref()) {
        *event.cancellation_result = InteractionResult::Success;
        return Flow::Cancel;
    }
    // A click that is not a tier upgrade opens the furnace's own settings panel. The engine never
    // opens a mod container's menu by itself, so both an empty hand and an item the upgrade chain
    // does not consume take this route (the stepcrafter pattern).
    let Some(held) = held else {
        return open_furnace_menu(&mut *server, event);
    };
    let Some(level) = player.level(&*server) else {
        return Flow::Continue;
    };
    // The game mode is checked before anything is read, replaced or consumed: a spectator must
    // change nothing, and an adventure player only where the game's own may-use rule allows the
    // item at this block (`Player.mayUseItemAt`, the check `ItemStack.useOn` runs).
    let Some(mode) = player.game_mode(&*server) else {
        return Flow::Continue;
    };
    let may_use = match (mode, face_of(click.hit.face)) {
        (GameMode::Adventure, Some(face)) => player.may_use_item_at(&*server, pos, face, &held),
        (GameMode::Adventure, None) => None,
        _ => Some(true),
    };
    if !may_replace(mode, may_use) {
        return Flow::Continue;
    }
    let Some(source) = block_id(&*server, level, pos) else {
        return Flow::Continue;
    };
    let Some(target) = upgrade_target(&source, &held.item().id(&*server)) else {
        return open_furnace_menu(&mut *server, event);
    };
    // One upgrade item, unless the player is creative (their hand gives without losing any).
    let take = (
        ItemPlace::PlayerHand {
            player: click.player,
            hand: click.hand,
        },
        ItemResource::of(&held),
    );
    if !apply_upgrade(&mut *server, level, pos, target, Some(take)) {
        return Flow::Continue;
    }
    *event.cancellation_result = InteractionResult::Success;
    Flow::Cancel
}

/// Open the clicked furnace's own menu on the server: a mod container is not opened by the engine,
/// so without this call the click would leave the player with no screen at all. A spectator and a
/// dead player cannot open containers, matching the vanilla furnace's own checks.
fn open_furnace_menu(
    server: &mut dyn ServerHost,
    event: &mut mod_api::RightClickBlockEvent<'_>,
) -> Flow {
    let click = event.click;
    let Some(player) = server.player(click.player) else {
        return Flow::Continue;
    };
    if !matches!(
        player.game_mode(&*server),
        Some(GameMode::Survival | GameMode::Creative | GameMode::Adventure)
    ) {
        return Flow::Continue;
    }
    let Some(level) = player.level(&*server) else {
        return Flow::Continue;
    };
    let Some(entity) = server.block_entity(level, click.pos) else {
        return Flow::Continue;
    };
    if !player.open_menu(&mut *server, entity).unwrap_or(false) {
        return Flow::Continue;
    }
    *event.cancellation_result = InteractionResult::Success;
    Flow::Cancel
}

/// The spooky/xmas click: reads the sneak state, applies the jar's rule
/// (`BlockIronFurnaceBase.useWithoutItem`, `:124-128`) and writes the state. A spectator
/// changes nothing (the same modes the menu path allows). Returns whether the click was the
/// holiday interaction.
fn holiday_click(
    host: &mut dyn ServerHost,
    player: mod_api::PlayerRef,
    pos: [i32; 3],
    held: Option<&str>,
) -> bool {
    let sneaking = player.is_secondary_use_active(&*host).unwrap_or(false);
    let Some(value) = crate::runtime::jovial(held, sneaking) else {
        return false;
    };
    if !matches!(
        player.game_mode(&*host),
        Some(GameMode::Survival | GameMode::Creative | GameMode::Adventure)
    ) {
        return false;
    }
    let Some(level) = player.level(&*host) else {
        return false;
    };
    set_jovial(host, level, pos, value)
}

/// Write the saved `Jovial` key and the `jovial` block state in one click: the jar's
/// `setJovial` field (`BlockIronFurnaceTileBase.java:2057-2059`) and the tile's state sync
/// (`:336-338`), done together so the click's effect is visible before the next tick.
/// Returns whether the furnace's block entity took the write.
fn set_jovial(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], value: u8) -> bool {
    let Some(entity) = host.block_entity(level, pos) else {
        return false;
    };
    let mut data = Compound::new();
    set_int(&mut data, KEY_JOVIAL, i32::from(value));
    if entity.merge_data(host, data).is_err() {
        return false;
    }
    let state = crate::runtime::state_jovial(i32::from(value));
    let _ = host.set_block_property(pos, "jovial", state);
    true
}

/// Replace the furnace at `pos` with `target` and move its contents across in the same operation:
/// the contents are written into the replacement's block entity in one transaction, right after
/// the block swap, so no ordering of upgrades can leave them in a snapshot the next upgrade no
/// longer sees. `take` names the hand the upgrade item comes from (one item is consumed unless
/// the player is creative); the harness command passes `None`. Returns whether the block changed.
fn apply_upgrade(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    target: &'static str,
    take: Option<(ItemPlace, ItemResource)>,
) -> bool {
    let Some(current) = level.block_state(&*host, pos) else {
        return false;
    };
    let Some(next) = host
        .block_state_string(current)
        .and_then(|state| target_state_name(&state, target))
        .and_then(|state| host.block_state_id(&state))
    else {
        return false;
    };
    let dimension = host.dimension().to_owned();
    let contents = carried(&queued(), &dimension, pos, capture(host, level, pos));
    if !level
        .set_block(host, pos, next, upgrade_flags())
        .unwrap_or(false)
    {
        return false;
    }
    if !install_contents(host, level, pos, &contents) {
        // The replacement could not take the contents synchronously (no block entity yet, or a
        // stale handle): queue them for its first tick. `replace` keeps one entry per position,
        // so a second upgrade carries this snapshot rather than the empty replacement.
        queued().replace(&dimension, pos, target, contents);
    }
    if let Some((place, resource)) = take {
        let _ = host.transaction(|host, tx| -> Result<u32, ()> {
            Ok(place.extract(host, tx, &resource, 1))
        });
    }
    true
}

/// The flags of an upgrade's block replacement: neighbours and clients see the new block, and the
/// removed block entity's side effects are skipped, so its container does **not** spill its three
/// slots onto the floor while [`apply_upgrade`] moves that same snapshot into the new tier (and
/// [`apply_pending`] is only the fallback for a replacement that could not take it). A spill plus
/// the transfer is the duplicated inventory the reviewer found: every upgrade minted a second copy
/// of everything the furnace held.
fn upgrade_flags() -> BlockUpdateFlags {
    BlockUpdateFlags::NEIGHBORS
        | BlockUpdateFlags::CLIENTS
        | BlockUpdateFlags::SKIP_BLOCK_ENTITY_SIDE_EFFECTS
}

/// The source block's contents. A vanilla furnace keeps only its three slots (upstream starts
/// the new tier with empty ones, and this port keeps them); a mod furnace keeps its saved state
/// too.
fn capture(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Contents {
    let block = block_id(&*host, level, pos);
    if block
        .as_deref()
        .is_some_and(|id| Tier::from_block(id).is_some())
    {
        let Some(entity) = host.block_entity(level, pos) else {
            return Contents::empty();
        };
        let state = entity
            .data(&*host)
            .map_or_else(State::default, |nbt| read_state(&nbt));
        let items = (0..CONTAINER_SLOTS as u32)
            .map(|slot| entity.item_slot(&*host, slot).ok().flatten())
            .collect();
        return Contents { items, state };
    }
    if block.as_deref() == Some(VANILLA_FURNACE) {
        // The vanilla furnace's `WorldlyContainer` sides: up reaches the input, the horizontal
        // faces the fuel, down the output.
        return Contents {
            items: vec![
                furnace_slot(host, level, pos, Direction::Up),
                furnace_slot(host, level, pos, Direction::North),
                furnace_slot(host, level, pos, Direction::Down),
            ],
            state: State::default(),
        };
    }
    Contents::empty()
}

/// Slot 0 of the item handler a face of the block at `pos` reaches, as a stack.
fn furnace_slot(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    side: Direction,
) -> Option<ItemStack> {
    let handler = level.capability(host, &ITEMS, pos, Some(side))?;
    let amount = handler.amount(host, 0);
    handler.resource(host, 0)?.to_stack(amount)
}

/// The `BlockFace` a click's face names. `BlockHit.face` is the clicked face's normal vector.
fn face_of(normal: [i32; 3]) -> Option<BlockFace> {
    Some(match normal {
        [0, -1, 0] => BlockFace::Down,
        [0, 1, 0] => BlockFace::Up,
        [0, 0, -1] => BlockFace::North,
        [0, 0, 1] => BlockFace::South,
        [-1, 0, 0] => BlockFace::West,
        [1, 0, 0] => BlockFace::East,
        _ => return None,
    })
}

/// The state an upgrade writes: the target block, the source's `facing`, unlit and with the jar's
/// `jovial`/`type` cosmetic states back at 0.
fn target_state_name(source_state: &str, target: &str) -> Option<String> {
    let facing = facing_of(source_state)?;
    Some(format!(
        "{target}[facing={facing},jovial=0,lit=false,type=0]"
    ))
}

/// The `facing` property of a serialized block state, when it has one.
fn facing_of(state: &str) -> Option<&str> {
    let (_, properties) = state.split_once('[')?;
    let properties = properties.strip_suffix(']')?;
    properties.split(',').find_map(|entry| {
        let (key, value) = entry.split_once('=')?;
        (key == "facing").then_some(value)
    })
}

/// The item key of an id, when this build knows it.
fn item_key(host: &dyn Host, id: &str) -> Option<mod_api::ItemKey> {
    host.item_key(&Identifier::parse(id).ok()?)
}

// ---------------------------------------------------------------------------
// The readout command
// ---------------------------------------------------------------------------

/// `/ironfurnaces info <pos>`: the harness readout. It names another furnace's input, fuel and
/// output anywhere in the level, so it is registered at the operator level `/data get block`
/// needs (2, game master) and its body asks again before reading anything.
///
/// `/ironfurnaces upgrade <pos> <steps>`: the harness driver for the upgrade path. It applies
/// `steps` tier upgrades at one position inside one server call, which a headless client cannot
/// do with clicks (a click is a client input answered two ticks later, so two of them are always
/// in different ticks). It shares [`apply_upgrade`] with the click, so the ordering it exercises
/// is the click's.
pub fn declare_commands(commands: &mut Vec<Command>) {
    commands.push(Command::op(
        "ironfurnaces info <pos:block_pos>",
        OPERATOR_LEVEL,
    ));
    commands.push(Command::op(
        "ironfurnaces upgrade <pos:block_pos> <steps:integer>",
        OPERATOR_LEVEL,
    ));
    commands.push(Command::op(
        "ironfurnaces redstone <pos:block_pos> <mode:integer> [subtract:integer]",
        OPERATOR_LEVEL,
    ));
}

/// Run `/ironfurnaces info <pos>` and take it.
pub fn run_command(host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
    let invocation = event.command;
    let Some(root) = invocation.literals.first().map(String::as_str) else {
        return Flow::Continue;
    };
    if root != "ironfurnaces" {
        return Flow::Continue;
    }
    let words: Vec<&str> = invocation.literals.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["ironfurnaces", "info"] => {
            if !may_read(event.source.permission()) {
                say(
                    host,
                    &format!(
                        "ironfurnaces info needs an operator (permission level {OPERATOR_LEVEL})"
                    ),
                );
                return Flow::Cancel;
            }
            let Some(pos) = block_pos(invocation, "pos") else {
                say(host, "Usage: /ironfurnaces info <x> <y> <z>");
                return Flow::Cancel;
            };
            let line = readout(host, pos);
            say(host, &line);
        }
        ["ironfurnaces", "upgrade"] => {
            if !may_read(event.source.permission()) {
                say(
                    host,
                    &format!(
                        "ironfurnaces upgrade needs an operator (permission level {OPERATOR_LEVEL})"
                    ),
                );
                return Flow::Cancel;
            }
            let Some(pos) = block_pos(invocation, "pos") else {
                say(host, "Usage: /ironfurnaces upgrade <x> <y> <z> <steps>");
                return Flow::Cancel;
            };
            // Reviewer finding: a spectator operator's command reached `upgrade_steps` →
            // `apply_upgrade` and replaced the block. Gate the source *before* any write;
            // a console command has no game mode and is unaffected.
            let actor = upgrade_actor(&*host, event.source);
            if !may_upgrade_command(actor) {
                say(
                    host,
                    &format!(
                        "ironfurnaces upgrade {} {} {} refused: {} mode cannot replace a furnace",
                        pos[0],
                        pos[1],
                        pos[2],
                        actor.label()
                    ),
                );
                return Flow::Cancel;
            }
            let steps = integer(invocation, "steps").unwrap_or(1);
            let line = upgrade_steps(host, pos, steps);
            say(host, &line);
        }
        ["ironfurnaces", "redstone"] => {
            if !may_read(event.source.permission()) {
                say(
                    host,
                    &format!(
                        "ironfurnaces redstone needs an operator (permission level {OPERATOR_LEVEL})"
                    ),
                );
                return Flow::Cancel;
            }
            let Some(pos) = block_pos(invocation, "pos") else {
                say(
                    host,
                    "Usage: /ironfurnaces redstone <x> <y> <z> <mode> [subtract]",
                );
                return Flow::Cancel;
            };
            let Some(mode) = integer(invocation, "mode") else {
                say(
                    host,
                    "Usage: /ironfurnaces redstone <x> <y> <z> <mode> [subtract]",
                );
                return Flow::Cancel;
            };
            let line = set_redstone(
                host,
                pos,
                mode,
                integer(invocation, "subtract").unwrap_or(0),
            );
            say(host, &line);
        }
        _ => say(host, "Usage: /ironfurnaces info <x> <y> <z>"),
    }
    Flow::Cancel
}

/// `/ironfurnaces upgrade <pos> <steps>`: apply `steps` upgrades of the jar's chain at one
/// position, in this one server call, and report what happened — including the replacement's
/// slots **as they are now**, before any tick. Those slots are what proves the contents moved
/// with the block rather than waiting in a queue for the replacement's first tick.
fn upgrade_steps(host: &mut dyn ServerHost, pos: [i32; 3], steps: i32) -> String {
    let Some(level) = host.level(host.dimension()) else {
        return NO_FURNACE.to_owned();
    };
    let mut done = 0;
    let mut reached = "none".to_owned();
    for _ in 0..steps.clamp(1, Tier::ALL.len() as i32) {
        let Some(block) = block_id(&*host, level, pos) else {
            break;
        };
        let Some(next) = next_tier(&block) else {
            break;
        };
        if !apply_upgrade(host, level, pos, next, None) {
            break;
        }
        done += 1;
        reached = next.to_owned();
    }
    let slots = host.block_entity(level, pos).map_or_else(
        || "no-block-entity".to_owned(),
        |entity| {
            (0..CONTAINER_SLOTS)
                .map(|slot| slot_text(entity, &*host, slot))
                .collect::<Vec<_>>()
                .join(",")
        },
    );
    format!(
        "ironfurnaces upgrade {} {} {} steps={done} block={reached} slots={slots}",
        pos[0], pos[1], pos[2]
    )
}

/// The tier the jar's upgrade chain takes `source` to next: the first registered upgrade whose
/// source is that block. The chain is not a single line (diamond has two), so this follows the
/// jar's registration order.
fn next_tier(source: &str) -> Option<&'static str> {
    UPGRADES
        .iter()
        .find(|upgrade| upgrade.from == source)
        .map(|upgrade| upgrade.to)
}

/// An `integer` argument of a command invocation.
fn integer(invocation: &CommandInvocation, name: &str) -> Option<i32> {
    match invocation.argument(name)? {
        CommandArgumentValue::Integer(value) => Some(*value),
        _ => None,
    }
}

/// The tier, position, burn/cook counters (the generator's own saved burn in generator mode),
/// the slots, the augments, xp, energy and the factory slots, as `/ironfurnaces info` prints them.
fn readout(host: &mut dyn ServerHost, pos: [i32; 3]) -> String {
    let Some(level) = host.level(host.dimension()) else {
        return NO_FURNACE.to_owned();
    };
    let Some(tier) = block_id(&*host, level, pos)
        .as_deref()
        .and_then(Tier::from_block)
    else {
        return NO_FURNACE.to_owned();
    };
    let Some(entity) = host.block_entity(level, pos) else {
        return NO_FURNACE.to_owned();
    };
    let data = entity.data(&*host);
    let state = data.as_ref().map_or_else(State::default, read_state);
    let experience = data.as_ref().map_or(0, |nbt| int(nbt, KEY_EXPERIENCE));
    let energy = data.as_ref().map_or(0, |nbt| int(nbt, KEY_ENERGY));
    // In generator mode the flame is the generator's own saved burn (GeneratorBurn and its
    // total, kept in twentieths of a tick); the furnace keys are not written there.
    let generator_mode =
        slot_text(entity, &*host, AUGMENT_BLUE).starts_with("ironfurnaces:augment_generator");
    let (burn, burn_total) = if generator_mode {
        (
            data.as_ref().map_or(0, |nbt| int(nbt, KEY_GENERATOR_BURN)) / 20,
            data.as_ref()
                .map_or(0, |nbt| int(nbt, KEY_GENERATOR_BURN_TOTAL))
                / 20,
        )
    } else {
        (state.burn, state.burn_total)
    };
    // The factory's twelve slots and six cook counters, for the harness's per-slot parse.
    let factory_in = FACTORY_INPUT
        .iter()
        .map(|slot| slot_text(entity, &*host, *slot))
        .collect::<Vec<_>>()
        .join(",");
    let factory_out = FACTORY_OUTPUT
        .iter()
        .map(|slot| slot_text(entity, &*host, *slot))
        .collect::<Vec<_>>()
        .join(",");
    let saved_progress: [(i32, i32); 6] = std::array::from_fn(|index| {
        let cook = data
            .as_ref()
            .map_or(0, |nbt| int(nbt, &factory_key(KEY_FACTORY_COOK, index)));
        let total = data
            .as_ref()
            .map_or(0, |nbt| int(nbt, &factory_key(KEY_FACTORY_TOTAL, index)));
        (cook, total)
    });
    let factory_progress = crate::runtime::factory_progress(tier, saved_progress)
        .iter()
        .map(|(cook, total)| format!("{cook}/{total}"))
        .collect::<Vec<_>>()
        .join(",");
    let auto_split = data.as_ref().map_or(0, |nbt| int(nbt, KEY_AUTO_SPLIT));
    format!(
        "ironfurnaces {} {} {} {} burn={}/{} cook={}/{} input={} fuel={} output={} red={} green={} blue={} xp={} energy={} factory_in={} factory_out={} factory_progress={} auto_split={} jovial={} time={}",
        tier.label(),
        pos[0],
        pos[1],
        pos[2],
        burn,
        burn_total,
        state.progress,
        state.total,
        slot_text(entity, &*host, INPUT),
        slot_text(entity, &*host, FUEL),
        slot_text(entity, &*host, OUTPUT),
        slot_text(entity, &*host, AUGMENT_RED),
        slot_text(entity, &*host, AUGMENT_GREEN),
        slot_text(entity, &*host, AUGMENT_BLUE),
        xp_text(experience),
        energy,
        factory_in,
        factory_out,
        factory_progress,
        auto_split,
        data.as_ref().map_or(0, |nbt| int(nbt, KEY_JOVIAL)),
        // The level's game time, so a harness can pin a per-tick rate exactly.
        level.game_time(&*host).unwrap_or(-1),
    )
}

/// What the readout says where no tier furnace stands: one generic line, naming no block.
const NO_FURNACE: &str = "No Iron Furnace there.";

/// The level `/ironfurnaces info` is registered at: 2, the game master level `/data get block`
/// needs.
const OPERATOR_LEVEL: u8 = 2;

/// Whether a command source may read a furnace's contents: an operator, or the console (which
/// always carries level 4).
fn may_read(permission: mod_api::PermissionLevel) -> bool {
    permission.level() >= OPERATOR_LEVEL
}

/// One slot as `id:count`, or `none`.
fn slot_text(entity: BlockEntityRef, host: &dyn Host, index: usize) -> String {
    match entity.item_slot(host, index as u32) {
        Ok(Some(stack)) => format!("{}:{}", stack.item().id(host), stack.count()),
        _ => "none".to_owned(),
    }
}

/// A command's feedback line.
fn say(host: &mut dyn ServerHost, line: &str) {
    let _ = host.commands().feedback(Text::literal(line));
}

/// The `pos` block-position argument of a command invocation.
fn block_pos(invocation: &CommandInvocation, name: &str) -> Option<[i32; 3]> {
    match invocation.argument(name)? {
        CommandArgumentValue::BlockPos(pos) => Some(*pos),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Stored experience (the XP a furnace's smelts leave for its owner)
// ---------------------------------------------------------------------------

/// The saved experience, in hundredths of a point: an integer, so the fraction a 0.7-XP smelt
/// leaves survives a save. Upstream keeps a recipe-count map instead and resolves each recipe's
/// experience when it awards (`BlockIronFurnaceTileBase.java:2108-2126`); the total is the same.
const KEY_EXPERIENCE: &str = "Experience";

/// A recipe's experience in hundredths of a point: `0.7` is `70` (the f32 is 0.6999999…).
fn experience_hundredths(experience: f32) -> i32 {
    (experience * 100.0).round().max(0.0) as i32
}

/// The stored experience after one completed smelt.
fn xp_after_smelt(stored: i32, experience: f32) -> i32 {
    stored
        .max(0)
        .saturating_add(experience_hundredths(experience))
}

/// What a take awards (`ExperienceOrb.award`) and what stays saved: whole points out, the
/// fraction kept for the next take.
fn xp_split(stored: i32) -> (u32, i32) {
    let stored = stored.max(0);
    ((stored / 100) as u32, stored % 100)
}

/// The readout's `xp=` value: points and hundredths, `1.70`.
fn xp_text(stored: i32) -> String {
    let (points, hundredths) = xp_split(stored);
    format!("{points}.{hundredths:02}")
}

/// What a tick releases once the result slot is empty (the output was taken or pulled out):
/// whole points to award and the fraction kept. `None` when the result is still there or no
/// whole point is stored.
fn xp_release(stored: i32, output_empty: bool) -> Option<(u32, i32)> {
    if !output_empty {
        return None;
    }
    let (points, kept) = xp_split(stored);
    (points > 0).then_some((points, kept))
}

/// `IBlockExtension.getExpDrop` for a furnace: the saved experience is what a broken furnace
/// hands back, as upstream does at `BlockIronFurnaceBase.java:296`. The block entity is still
/// in the world when the drop is computed, so its saved compound is the source.
pub fn experience_drop(
    level: &dyn LevelHost,
    event: &mut mod_api::ExpDropEvent<'_>,
) -> Option<i32> {
    if !is_furnace_state(level, event.state) {
        return None;
    }
    let data = level.block_entity_data(event.block_entity?)?;
    let (points, _) = xp_split(int(&data, KEY_EXPERIENCE));
    (points > 0).then_some(points as i32)
}

// ---------------------------------------------------------------------------
// Comparator output / settings-gated redstone modes (0.2.4)
// ---------------------------------------------------------------------------

/// `AbstractFurnaceBlockEntity.getMaxStackSize()`: the container half of the artefact's
/// `min(container.getMaxStackSize(), itemstack.getMaxStackSize())`.
const CONTAINER_MAX_STACK: u32 = 64;
/// The strength the jar scales a full container to before adding one for a non-empty slot.
const SIGNAL_SCALE: f32 = 14.0;

/// The jar's `getRedstoneSignalFromContainer` for the furnace branch, on plain fills.
///
/// Each fill is `(count, item_max_stack)`; a slot contributes `count / min(64, item_max)` when
/// non-empty. The sum is divided by the slot count (three for the furnace branch, the jar's
/// factory set in factory mode), scaled by 14 and floored, then one is added when any slot holds
/// an item. This is byte-for-byte the formula at `BlockIronFurnaceBase.java:345-363` of commit
/// `41fde020` (4.3.2); the generator's energy signal is a separate source.
fn comparator_fullness(fills: &[(u32, u32)]) -> i32 {
    if fills.is_empty() {
        return 0;
    }
    let mut filled = 0.0f32;
    let mut occupied = false;
    for &(count, item_max) in fills {
        if count > 0 {
            let denominator = CONTAINER_MAX_STACK.min(item_max).max(1);
            filled += count as f32 / denominator as f32;
            occupied = true;
        }
    }
    let scaled = filled / fills.len() as f32 * SIGNAL_SCALE;
    scaled.floor() as i32 + i32::from(occupied)
}

/// The jar's redstone-mode gate (`getDirectSignal` / `calculateOutput`, lines 401-427 and
/// 378-387): modes 0/1/2 (ignored/low/high) answer 0, mode 4 (comparator sub) subtracts
/// `RedstoneSubtract` and clamps at zero, and every other mode (3 and any future value) answers
/// the fullness unchanged. The pin clamps the result to 0..15 itself.
pub(crate) fn gated_signal(fullness: i32, mode: i32, subtract: i32) -> i32 {
    match mode {
        0..=2 => 0,
        4 => (fullness - subtract).max(0).clamp(0, 15),
        _ => fullness.clamp(0, 15),
    }
}

/// The two saved redstone-setting keys — the jar's `furnaceSettings[8]` (mode) and `[9]`
/// (subtract), which upstream keeps in its `Redstone` int array. Both default to 0, so an
/// unconfigured furnace is in mode 0 and answers no signal, exactly as upstream does.
const KEY_REDSTONE_MODE: &str = "RedstoneMode";
const KEY_REDSTONE_SUBTRACT: &str = "RedstoneSubtract";
/// The jar's `furnaceSettings.autoSplit` (settings index 11): 1 spreads factory inputs.
const KEY_AUTO_SPLIT: &str = "AutoSplit";
/// The jar's saved `Jovial` field (`BlockIronFurnaceTileBase.java:1845` load,
/// `:1884` save): 0 plain, 1 spooky, 2 xmas, synced into the `jovial` block state.
const KEY_JOVIAL: &str = "Jovial";

/// The last gated strength each furnace reported, keyed by level key and position.
///
/// The pin's `analog_output`/`block_signal` hooks receive a `&dyn LevelHost`, which can resolve a
/// block entity but not from a position (only a `Host` can, through `block_entity(level, pos)`),
/// and they are asked from inside the level's update. The furnace's own tick therefore mirrors its
/// strength here and the Part reads the mirror — the pattern actuallyadditions and
/// functionalstorage use for their comparators. A change wakes the comparators with one
/// `OutputSignal` neighbour update; an equal value is free.
type SignalKey = (String, [i32; 3]);
type SignalCache = HashMap<SignalKey, i32>;

static SIGNALS: LazyLock<Mutex<SignalCache>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn signals() -> std::sync::MutexGuard<'static, SignalCache> {
    SIGNALS.lock().unwrap_or_else(|poison| poison.into_inner())
}

/// The mirrored strength at `pos` in `dimension`, or 0 for a furnace that has not ticked here.
pub(crate) fn signal_at(dimension: &str, pos: [i32; 3]) -> i32 {
    signals()
        .get(&(dimension.to_owned(), pos))
        .copied()
        .unwrap_or(0)
        .clamp(0, 15)
}

/// Whether a block state is one of the thirteen tier furnaces this mod declares. The Part is attached
/// to the block entity type, which covers those blocks, so this keeps the hooks scoped to us.
pub(crate) fn is_furnace_block(block: &str) -> bool {
    Tier::from_block(block).is_some()
}

pub(crate) fn is_furnace_state(level: &dyn LevelHost, state: BlockState) -> bool {
    level
        .state_block(state)
        .is_some_and(|block| Tier::from_block(block).is_some())
}

/// Recompute a furnace's gated strength from its live slots and settings, mirror it, and wake its
/// neighbours when it changes. Called once per block-entity tick and by the settings command.
fn publish_signal(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    items: &[Option<ItemStack>],
    mode: i32,
    subtract: i32,
) {
    // The jar's `getRedstoneSignalFromContainer` divides each non-empty slot's count by the
    // smaller of the container's 64 and that item's own max stack (a bucket is 1, not 64).
    let mut fills = Vec::with_capacity(items.len());
    for slot in items {
        fills.push(slot_fill(&*host, slot.as_ref()));
    }
    publish_strength(
        host,
        level,
        pos,
        comparator_fullness(&fills),
        mode,
        subtract,
    );
}

/// One slot's `(count, item max stack)` for the comparator's fullness formula: empty is
/// `(0, 64)`, else the stack's count over `min(64, the item's own max stack)`.
fn slot_fill(host: &dyn ServerHost, stack: Option<&ItemStack>) -> (u32, u32) {
    let Some(stack) = stack else {
        return (0, CONTAINER_MAX_STACK);
    };
    let max = host
        .max_stack_size(stack.item())
        .unwrap_or(CONTAINER_MAX_STACK);
    (stack.count(), max)
}

/// The comparator's source in factory mode (`getComparatorInputOverride`,
/// `BlockIronFurnaceBase.java:305-343`): the active factory inputs and outputs of the tier, not
/// the furnace's three slots. Mirrors the gated strength like [`publish_signal`].
fn publish_factory_signal(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    items: &[Option<ItemStack>],
    tier: Tier,
    mode: i32,
    subtract: i32,
) {
    let slots = crate::runtime::factory_comparator_slots(tier);
    let mut fills = Vec::with_capacity(slots.len());
    for &slot in slots {
        fills.push(slot_fill(
            &*host,
            items.get(slot).and_then(|slot| slot.as_ref()),
        ));
    }
    publish_strength(
        host,
        level,
        pos,
        comparator_fullness(&fills),
        mode,
        subtract,
    );
}

/// Mirror one already-computed source strength through the settings gate and wake the
/// neighbours when it changes. The source is the container's fullness in the furnace mode and
/// the energy handler's signal in the generator mode.
fn publish_strength(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    source: i32,
    mode: i32,
    subtract: i32,
) {
    let strength = gated_signal(source, mode, subtract);
    let dimension = host.dimension().to_owned();
    let changed = signals().insert((dimension, pos), strength) != Some(strength);
    if changed && let Some(state) = level.block_state(&*host, pos) {
        let _ = level.update_neighbors(host, pos, state, NeighbourUpdate::OutputSignal);
    }
}

/// `/ironfurnaces redstone <pos> <mode> [subtract]`: set the jar's redstone setting and re-publish
/// the strength in this same server call. A documented extension for the missing settings GUI
/// (the screen itself stays a client slice), and the harness's way to prove the settings gate.
fn set_redstone(host: &mut dyn ServerHost, pos: [i32; 3], mode: i32, subtract: i32) -> String {
    let Some(level) = host.level(host.dimension()) else {
        return NO_FURNACE.to_owned();
    };
    let Some(tier) = block_id(&*host, level, pos)
        .as_deref()
        .and_then(Tier::from_block)
    else {
        return NO_FURNACE.to_owned();
    };
    let Some(entity) = host.block_entity(level, pos) else {
        return NO_FURNACE.to_owned();
    };
    let mut data = Compound::new();
    set_int(&mut data, KEY_REDSTONE_MODE, mode);
    set_int(&mut data, KEY_REDSTONE_SUBTRACT, subtract);
    let _ = entity.merge_data(host, data);
    let items: Vec<Option<ItemStack>> = (0..CONTAINER_SLOTS)
        .map(|slot| entity.item_slot(&*host, slot as u32).ok().flatten())
        .collect();
    publish_signal(host, level, pos, &items[..=OUTPUT], mode, subtract);
    format!(
        "ironfurnaces redstone {} {} {} tier={} mode={mode} subtract={subtract}",
        pos[0],
        pos[1],
        pos[2],
        tier.label()
    )
}

/// The server half of a click on the drawn settings GUI. Upstream sends
/// `PacketFurnaceSettings(pos, 8/9, value)` from its screen; here the stamped `screen_click` maps
/// the pixel to a menu button id and this hook writes the same two saved keys, re-publishes the
/// comparator strength in this call, and tells the clicking player the value it wrote.
pub fn settings_button(host: &mut dyn ServerHost, event: &mut mod_api::MenuButtonEvent<'_>) {
    let Some(press) = crate::screen::SettingsPress::of(event.context.id) else {
        return;
    };
    if event.entity.data.len() < SETTINGS_DATA_SLOTS {
        event.entity.data.resize(SETTINGS_DATA_SLOTS, 0);
    }
    let mode = int(&event.entity.nbt, KEY_REDSTONE_MODE);
    let subtract = int(&event.entity.nbt, KEY_REDSTONE_SUBTRACT);
    let (mode, subtract) = crate::screen::apply(press, mode, subtract);
    set_int(&mut event.entity.nbt, KEY_REDSTONE_MODE, mode);
    set_int(&mut event.entity.nbt, KEY_REDSTONE_SUBTRACT, subtract);
    let mut auto_split = int(&event.entity.nbt, KEY_AUTO_SPLIT);
    if press == crate::screen::SettingsPress::AutoSplit {
        auto_split = crate::screen::toggle_auto_split(auto_split);
        set_int(&mut event.entity.nbt, KEY_AUTO_SPLIT, auto_split);
    }
    // The client reads the values back from the menu's data slots on the next change.
    event.entity.data[4] = mode;
    event.entity.data[5] = subtract;
    event.entity.data[6] = auto_split;
    let pos = event.context.pos;
    if let Some(level) = host.level(host.dimension()) {
        publish_signal(&mut *host, level, pos, &event.entity.items, mode, subtract);
    }
    if let Some(player) = host.player(event.context.player) {
        let line = format!(
            "ironfurnaces settings {} {} {} mode={mode} subtract={subtract} auto_split={auto_split}",
            pos[0], pos[1], pos[2]
        );
        let _ = player.tell(&mut *host, Text::literal(line));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_furnace_list_codec_is_the_jars_player_attachment_shape() {
        // PlayerFurnacesListProvider: a `furnaces` compound of furnace<i> {X,Y,Z} and a count.
        let mut list = FurnaceList::default();
        list.add([10, 64, -20]);
        list.add([12, 65, -20]);
        let saved = encode_furnaces(&list).expect("a short list encodes");
        assert_eq!(saved.get(&"count".into()), Some(&Tag::Int(2)));
        let Some(Tag::Compound(furnaces)) = saved.get(&"furnaces".into()) else {
            panic!("the furnaces compound is saved");
        };
        let Some(Tag::Compound(first)) = furnaces.get(&"furnace0".into()) else {
            panic!("furnace0 is a compound");
        };
        assert_eq!(first.get(&"X".into()), Some(&Tag::Int(10)));
        assert_eq!(first.get(&"Y".into()), Some(&Tag::Int(64)));
        assert_eq!(first.get(&"Z".into()), Some(&Tag::Int(-20)));
        assert_eq!(decode_furnaces(&saved).expect("round trip"), list);
        // A missing count or furnaces compound is a decode error: the saved value stays.
        assert!(decode_furnaces(&Compound::new()).is_err());
    }

    #[test]
    fn the_owner_uuid_is_saved_as_java_writes_it() {
        let uuid = 0x1234_5678_9abc_def0_1111_2222_3333_4444u128;
        let mut nbt = Compound::new();
        nbt.insert(
            "Owner".into(),
            Tag::IntArray(crate::runtime::uuid_int_parts(uuid).to_vec()),
        );
        assert_eq!(owner_of(&nbt), Some(uuid));
        assert_eq!(owner_of(&Compound::new()), None);
        nbt.insert("Owner".into(), Tag::IntArray(vec![1, 2, 3]));
        assert_eq!(owner_of(&nbt), None, "not Java's four ints");
    }

    #[test]
    fn the_tier_names_are_the_ported_furnaces() {
        assert_eq!(
            bare_names(),
            vec![
                "copper_furnace",
                "iron_furnace",
                "gold_furnace",
                "diamond_furnace",
                "emerald_furnace",
                "obsidian_furnace",
                "crystal_furnace",
                "netherite_furnace",
                "silver_furnace",
                "allthemodium_furnace",
                "vibranium_furnace",
                "unobtainium_furnace",
                "million_furnace",
            ]
        );
    }

    #[test]
    fn the_container_is_the_nineteen_slot_furnace_menu() {
        let declared = container();
        assert_eq!(declared.slots, 19);
        assert_eq!(declared.inputs, vec![0, 1]);
        assert_eq!(declared.outputs, vec![2]);
        // The nineteen slot ids are 300..318: the vanilla furnace's three, the three augments,
        // the generator's fuel, the factory's six inputs and six outputs. The menu type is ours
        // so the drawn settings panel opens on a right click (a mod container is not opened by
        // the engine itself).
        assert_eq!(
            declared.menu.as_deref(),
            Some("ironfurnaces:furnace_settings")
        );
        // Automation reaches the smelting slots only: an augment, the generator's fuel and the
        // factory's slots are the player's, through the menu, never a hopper's. The per-face map
        // is asserted in `the_container_faces_are_the_jars_worldly_container_defaults`.
        for face in &declared.faces {
            assert!(
                face.iter().all(|slot| *slot <= OUTPUT),
                "a face reaches a menu-only slot: {face:?}"
            );
        }
    }

    #[test]
    fn the_container_faces_are_the_jars_worldly_container_defaults() {
        // `placeConfig()` (`BlockIronFurnaceTileBase.java:2150-2161`), read by
        // `IgetSlotsForFace` (`:1926-1955`): down is the output face (mode 2), up takes
        // input and fuel (mode 1), the four sides take fuel (mode 4). `ModContainer`
        // orders the faces down, up, north, south, west, east.
        let declared = container();
        assert_eq!(declared.faces[0], vec![OUTPUT], "down: the output face");
        assert_eq!(declared.faces[1], vec![INPUT, FUEL], "up: input and fuel");
        for (face, slots) in declared.faces.iter().enumerate().skip(2) {
            assert_eq!(*slots, vec![FUEL], "side face {face}: fuel only");
        }
        // No automation path may reach an augment slot (3-5) or the generator's fuel (6): the
        // jar never lists them in `IgetSlotsForFace` for the furnace mode and refuses them in
        // `IisItemValidForSlot`; they are the player's through the menu alone.
        for slots in declared
            .faces
            .iter()
            .chain([&declared.inputs, &declared.outputs])
        {
            for slot in slots {
                assert!(*slot <= OUTPUT, "automation reaches slot {slot}");
            }
        }
    }

    #[test]
    fn the_augment_slots_take_their_own_colour_only_and_one_item() {
        // Upstream: SlotIronFurnaceAugmentRed mayPlace ItemAugmentRed (blasting, smoking),
        // green takes ItemAugmentGreen (speed, fuel), blue takes ItemAugmentBlue
        // (factory, generator); every augment slot is one item. The other slots are the
        // menu engine's own rule and are left untouched.
        for (item, want) in [
            ("ironfurnaces:augment_blasting", 3),
            ("ironfurnaces:augment_smoking", 3),
            ("ironfurnaces:augment_speed", 4),
            ("ironfurnaces:augment_fuel", 4),
            ("ironfurnaces:augment_factory", 5),
            ("ironfurnaces:augment_generator", 5),
        ] {
            for slot in [3, 4, 5] {
                let mut max = 64;
                let fits = augment_rule(slot, item, &mut max);
                assert_eq!(fits, slot == want, "{item} in slot {slot}");
                if slot == want {
                    assert_eq!(max, 1, "{item} is one item in slot {slot}");
                }
            }
        }
        // A non-augment item is refused by every augment slot, and the smelting slots are not
        // this rule's to decide.
        for slot in [3, 4, 5] {
            let mut max = 64;
            assert!(!augment_rule(slot, "minecraft:coal", &mut max));
        }
        for slot in [0, 1, 2] {
            let mut max = 64;
            assert!(augment_rule(slot, "minecraft:coal", &mut max));
            assert_eq!(max, 64, "slot {slot} keeps its own stack limit");
        }
    }

    #[test]
    fn the_saved_state_round_trips_through_the_upstream_keys() {
        let mut nbt = Compound::new();
        let state = State {
            burn: 1258,
            burn_total: 1280,
            progress: 23,
            total: 160,
        };
        write_state(&mut nbt, state);
        assert_eq!(read_state(&nbt), state);
        // An empty compound (a freshly declared block entity) reads as not burning.
        assert_eq!(read_state(&Compound::new()), State::default());
    }

    #[test]
    fn the_saved_state_uses_the_upstream_key_names() {
        let mut nbt = Compound::new();
        write_state(&mut nbt, State::default());
        for key in ["BurnTime", "BurnTimeTotal", "CookTime", "CookTimeTotal"] {
            assert!(
                matches!(nbt.get(&key.into()), Some(Tag::Int(_))),
                "{key} is saved as an int"
            );
        }
    }

    #[test]
    fn the_facing_is_read_from_a_serialized_state() {
        assert_eq!(
            facing_of("ironfurnaces:copper_furnace[facing=west,jovial=0,lit=true,type=0]"),
            Some("west")
        );
        assert_eq!(
            facing_of("minecraft:furnace[facing=north,lit=false]"),
            Some("north")
        );
        assert_eq!(facing_of("minecraft:stone"), None);
    }

    #[test]
    fn the_upgraded_state_keeps_the_facing_and_clears_lit_jovial_and_type() {
        let source = "ironfurnaces:copper_furnace[facing=west,jovial=0,lit=true,type=1]";
        assert_eq!(
            target_state_name(source, "ironfurnaces:iron_furnace").as_deref(),
            Some("ironfurnaces:iron_furnace[facing=west,jovial=0,lit=false,type=0]")
        );
        // A vanilla furnace has no jovial/type properties, but its facing still carries over.
        assert_eq!(
            target_state_name(
                "minecraft:furnace[facing=east,lit=true]",
                "ironfurnaces:iron_furnace"
            )
            .as_deref(),
            Some("ironfurnaces:iron_furnace[facing=east,jovial=0,lit=false,type=0]")
        );
        assert_eq!(
            target_state_name("minecraft:stone", "ironfurnaces:iron_furnace"),
            None
        );
    }

    #[test]
    fn a_slot_reads_as_id_and_count_or_none() {
        assert_eq!(slot_label(None), "none");
        assert_eq!(
            slot_label(Some(("minecraft:raw_iron", 2))),
            "minecraft:raw_iron:2"
        );
    }

    /// `slot_text`'s format without a host: the same string the readout prints.
    fn slot_label(slot: Option<(&str, u32)>) -> String {
        slot.map_or_else(|| "none".to_owned(), |(id, count)| format!("{id}:{count}"))
    }

    #[test]
    fn an_upgrade_replaces_the_block_without_spilling_the_old_container() {
        // The removed block entity's spill is what duplicated the inventory: the snapshot is
        // restored into the new tier, so anything the old one drops is a second copy.
        let flags = upgrade_flags();
        assert!(
            flags.bits() & BlockUpdateFlags::SKIP_BLOCK_ENTITY_SIDE_EFFECTS.bits() != 0,
            "the replacement must skip the removed container's spill"
        );
        assert!(
            flags.bits() & BlockUpdateFlags::NEIGHBORS.bits() != 0,
            "the replacement still updates its neighbours"
        );
        assert!(
            flags.bits() & BlockUpdateFlags::CLIENTS.bits() != 0,
            "the replacement still reaches clients"
        );
    }

    #[test]
    fn the_readout_needs_an_operator() {
        use mod_api::PermissionLevel;
        assert!(!may_read(PermissionLevel::All));
        assert!(!may_read(PermissionLevel::Moderators));
        assert!(may_read(PermissionLevel::Gamemasters));
        assert!(may_read(PermissionLevel::Admins));
        assert!(may_read(PermissionLevel::Owners));
        assert_eq!(OPERATOR_LEVEL, 2);
    }

    #[test]
    fn a_queued_upgrade_is_taken_only_at_its_own_dimension_and_position() {
        let mut queue: Queued<Vec<&str>> = Queued::new();
        queue.replace(
            "minecraft:overworld",
            [1, 64, 2],
            "ironfurnaces:iron_furnace",
            Vec::new(),
        );
        assert!(
            queue
                .take_for("minecraft:the_end", [1, 64, 2], "ironfurnaces:iron_furnace")
                .is_none()
        );
        assert!(
            queue
                .take_for(
                    "minecraft:overworld",
                    [2, 64, 2],
                    "ironfurnaces:iron_furnace"
                )
                .is_none()
        );
        assert_eq!(
            queue.entries.len(),
            1,
            "another position's upgrade is left queued"
        );
        // A different tier at the same position is not this entry's block: it stays queued.
        assert!(
            queue
                .take_for(
                    "minecraft:overworld",
                    [1, 64, 2],
                    "ironfurnaces:gold_furnace"
                )
                .is_none()
        );
        assert_eq!(queue.entries.len(), 1, "a mismatch never discards contents");
        assert!(
            queue
                .take_for(
                    "minecraft:overworld",
                    [1, 64, 2],
                    "ironfurnaces:iron_furnace"
                )
                .is_some()
        );
        assert!(
            queue.entries.is_empty(),
            "the taken upgrade leaves the queue"
        );
    }

    /// Reviewer finding 1 (`src/support.rs:405`): two upgrades before the furnace ticks wiped all
    /// three slots. The second upgrade snapshotted the already-empty replacement, so on tick the
    /// first snapshot was dropped (its tier no longer matched) and the empty one was restored.
    #[test]
    fn a_second_upgrade_before_the_tick_carries_the_first_snapshot() {
        const DIM: &str = "minecraft:the_end";
        const POS: [i32; 3] = [16, 64, -8];
        const IRON: &str = "ironfurnaces:iron_furnace";
        const GOLD: &str = "ironfurnaces:gold_furnace";
        let original = vec![
            "minecraft:raw_iron:2",
            "minecraft:coal:1",
            "minecraft:iron_ingot:1",
        ];

        // The first upgrade (copper -> iron) carries the furnace's contents.
        let mut queue: Queued<Vec<&str>> = Queued::new();
        let first = carried(&queue, DIM, POS, original.clone());
        queue.replace(DIM, POS, IRON, first);

        // The second upgrade (iron -> gold) lands before the replacement ticked: the live block
        // entity is that empty replacement, so the snapshot to carry is the queued one.
        let empty = Vec::new();
        let second = carried(&queue, DIM, POS, empty);
        queue.replace(DIM, POS, GOLD, second.clone());
        assert_eq!(
            second, original,
            "the second upgrade carried the empty replacement instead of the first snapshot"
        );
        assert_eq!(
            queue.entries.len(),
            1,
            "one entry per position: a second upgrade replaces the first"
        );

        // The gold block's first tick restores the contents exactly once.
        let restored = queue.take_for(DIM, POS, GOLD);
        assert_eq!(
            restored,
            Some(original.clone()),
            "the tick restored the stale/empty snapshot"
        );
        assert!(queue.entries.is_empty(), "the restore consumed the entry");
    }

    /// Reviewer finding 2 (`src/support.rs:371`): a spectator holding an upgrade could replace a
    /// furnace, and the hook ran before Adventure mode's may-use check.
    #[test]
    fn a_spectator_or_a_refused_adventure_use_cannot_replace_a_furnace() {
        assert!(!may_replace(GameMode::Spectator, None));
        assert!(
            !may_replace(GameMode::Spectator, Some(true)),
            "a spectator may not replace a furnace even where may-use would pass"
        );
        assert!(!may_replace(GameMode::Adventure, None));
        assert!(!may_replace(GameMode::Adventure, Some(false)));
        assert!(may_replace(GameMode::Adventure, Some(true)));
        assert!(may_replace(GameMode::Survival, None));
        assert!(may_replace(GameMode::Creative, None));
    }

    #[test]
    fn a_console_upgrade_command_is_unaffected_by_the_mode_gate() {
        assert!(
            may_upgrade_command(UpgradeActor::Console),
            "the console has no game mode and stays trusted"
        );
    }

    #[test]
    fn a_spectator_cannot_upgrade_a_furnace_by_command() {
        assert!(!may_upgrade_command(UpgradeActor::Spectator));
    }

    #[test]
    fn an_adventure_player_cannot_upgrade_by_the_itemless_command() {
        assert!(
            !may_upgrade_command(UpgradeActor::Adventure),
            "adventure's may-use check needs a held item; the command has none"
        );
    }

    #[test]
    fn a_survival_operator_can_upgrade_by_command() {
        assert!(may_upgrade_command(UpgradeActor::Survival));
    }

    #[test]
    fn a_creative_operator_can_upgrade_by_command() {
        assert!(may_upgrade_command(UpgradeActor::Creative));
    }

    #[test]
    fn an_unreadable_player_game_mode_fails_closed() {
        assert!(!may_upgrade_command(UpgradeActor::UnknownPlayer));
    }

    #[test]
    fn a_clicks_face_normal_names_the_block_face() {
        assert_eq!(face_of([0, 1, 0]), Some(BlockFace::Up));
        assert_eq!(face_of([0, 0, 1]), Some(BlockFace::South));
        assert_eq!(face_of([1, 0, 0]), Some(BlockFace::East));
        assert_eq!(face_of([0, 0, 0]), None);
    }

    #[test]
    fn the_harness_upgrade_command_follows_the_jars_chain() {
        assert_eq!(
            next_tier("minecraft:furnace"),
            Some("ironfurnaces:iron_furnace")
        );
        assert_eq!(
            next_tier("ironfurnaces:copper_furnace"),
            Some("ironfurnaces:iron_furnace")
        );
        assert_eq!(
            next_tier("ironfurnaces:iron_furnace"),
            Some("ironfurnaces:gold_furnace")
        );
        // Diamond's first registered upgrade is emerald (crystal is the other branch).
        assert_eq!(
            next_tier("ironfurnaces:diamond_furnace"),
            Some("ironfurnaces:emerald_furnace")
        );
        // The modded tiers chain on from netherite; the chain ends at unobtainium.
        assert_eq!(
            next_tier("ironfurnaces:netherite_furnace"),
            Some("ironfurnaces:allthemodium_furnace")
        );
        assert_eq!(
            next_tier("ironfurnaces:allthemodium_furnace"),
            Some("ironfurnaces:vibranium_furnace")
        );
        assert_eq!(next_tier("ironfurnaces:unobtainium_furnace"), None);
        assert_eq!(next_tier("minecraft:stone"), None);
    }

    #[test]
    fn an_empty_furnace_reads_zero() {
        assert_eq!(comparator_fullness(&[(0, 64), (0, 64), (0, 64)]), 0);
    }

    #[test]
    fn one_full_stack_reads_five() {
        // 64/64 / 3 * 14 = 4.67, floor 4, plus one for a non-empty slot.
        assert_eq!(comparator_fullness(&[(64, 64), (0, 64), (0, 64)]), 5);
    }

    #[test]
    fn three_full_stacks_read_fifteen() {
        assert_eq!(comparator_fullness(&[(64, 64), (64, 64), (64, 64)]), 15);
    }

    #[test]
    fn a_single_item_reads_one() {
        assert_eq!(comparator_fullness(&[(1, 64), (0, 64), (0, 64)]), 1);
    }

    #[test]
    fn the_denominator_is_the_items_own_max_stack() {
        // 8/16 / 3 * 14 = 2.33, floor 2, plus one: a half stack of a max-16 item.
        assert_eq!(comparator_fullness(&[(8, 16), (0, 64), (0, 64)]), 3);
        // A max-1 item (a bucket) divides by min(64, 1) = 1, so a single one fills the whole
        // slot unit, exactly as a stack of 64 of a max-64 item does.
        assert_eq!(comparator_fullness(&[(1, 1), (0, 64), (0, 64)]), 5);
    }

    #[test]
    fn only_modes_three_and_four_expose_the_signal() {
        assert_eq!(gated_signal(5, 0, 0), 0); // ignored
        assert_eq!(gated_signal(5, 1, 0), 0); // low
        assert_eq!(gated_signal(5, 2, 0), 0); // high
        assert_eq!(gated_signal(5, 3, 0), 5); // comparator
        assert_eq!(gated_signal(5, 4, 2), 3); // comparator with subtract
        assert_eq!(gated_signal(5, 4, 9), 0); // subtract clamps at zero
        assert_eq!(gated_signal(5, 5, 0), 5); // an unknown mode is the plain path
    }

    #[test]
    fn the_gate_clamps_to_the_pins_range() {
        assert_eq!(gated_signal(20, 3, 0), 15);
        assert_eq!(gated_signal(-3, 3, 0), 0);
    }

    #[test]
    fn a_full_factory_input_reads_the_factory_fullness() {
        // One full 64 stack over the jar's factory slot set: netherite counts twelve
        // (floor(14/12) + 1 = 2), iron counts four (floor(14/4) + 1 = 4). The furnace's
        // three slots read 5 for the same stack, which is the differential the e2e reads.
        let one_full = |slots: &[usize]| {
            let mut fills = vec![(0, 64); slots.len()];
            fills[0] = (64, 64);
            comparator_fullness(&fills)
        };
        let netherite = crate::runtime::factory_comparator_slots(Tier::Netherite);
        let iron = crate::runtime::factory_comparator_slots(Tier::Iron);
        assert_eq!(one_full(netherite), 2);
        assert_eq!(one_full(iron), 4);
        assert_eq!(comparator_fullness(&[(64, 64), (0, 64), (0, 64)]), 5);
    }

    #[test]
    fn a_smelt_stores_its_recipe_experience_in_hundredths() {
        // The f32 of 0.7 is 0.6999999, so a truncation would lose a hundredth: this rounds.
        assert_eq!(experience_hundredths(0.7), 70);
        assert_eq!(experience_hundredths(1.0), 100);
        assert_eq!(xp_after_smelt(0, 0.7), 70);
        assert_eq!(xp_after_smelt(70, 0.7), 140);
    }

    #[test]
    fn a_take_awards_whole_points_and_keeps_the_fraction() {
        assert_eq!(xp_split(0), (0, 0));
        assert_eq!(xp_split(70), (0, 70));
        assert_eq!(xp_split(100), (1, 0));
        assert_eq!(xp_split(170), (1, 70));
    }

    #[test]
    fn a_tick_releases_stored_points_only_once_the_result_is_gone() {
        assert_eq!(xp_release(0, true), None);
        assert_eq!(xp_release(70, true), None, "no whole point yet");
        assert_eq!(xp_release(170, false), None, "the result is still there");
        assert_eq!(xp_release(170, true), Some((1, 70)));
    }

    #[test]
    fn the_xp_readout_is_points_and_hundredths() {
        assert_eq!(xp_text(0), "0.00");
        assert_eq!(xp_text(70), "0.70");
        assert_eq!(xp_text(170), "1.70");
    }

    #[test]
    fn the_energy_buffer_is_the_jars_tier_table_and_moves_both_ways() {
        // `Registrar::block_energy`: the factory branch takes FE in (`:838-843`) and the
        // generator branch gives it out (`:929-934`). One static declaration cannot switch
        // with the mode, so both directions are declared on every face and the mode's tick
        // decides which one it uses (recorded deviation).
        for tier in Tier::ALL {
            let buffer = energy_buffer(tier);
            assert_eq!(buffer.capacity, tier.energy_capacity(), "{tier:?}");
            assert_eq!(buffer.max_insert, tier.energy_capacity(), "{tier:?}");
            assert_eq!(buffer.max_extract, tier.energy_capacity(), "{tier:?}");
            assert_eq!(buffer.insert_faces, [true; 6], "{tier:?}");
            assert_eq!(buffer.extract_faces, [true; 6], "{tier:?}");
        }
    }

    #[test]
    fn the_energy_signal_is_the_pins_comparator_formula() {
        // `EnergyHandler::comparator_signal`: 1 + floor(14 * amount / capacity), 0 empty.
        assert_eq!(energy_signal(0, 80_000), 0);
        assert_eq!(energy_signal(80_000, 80_000), 15);
        assert_eq!(energy_signal(40_000, 80_000), 8);
        assert_eq!(energy_signal(1, 80_000), 1);
        // Never above 15 or below 0, whatever the saved value says.
        assert_eq!(energy_signal(160_000, 80_000), 15);
        assert_eq!(energy_signal(-5, 80_000), 0);
    }
}
