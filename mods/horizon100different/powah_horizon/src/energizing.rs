//! Energizing: upstream's `EnergizingOrbBlock`, `EnergizingOrbBlockEntity`,
//! `EnergizingRodBlock`, `EnergizingRodBlockEntity`, `EnergizingRecipe`, their
//! renderers (`EnergizingOrbRenderer`, `EnergizingRodRenderer`, `OrbModel`) and
//! HUDs (`EnergizingOrbHudRenderer`, `EnergizingRodHudRenderer`).
//!
//! The orb holds up to six ingredients (one each, slots 1..=6) and the result
//! (slot 0). While its ingredients match a `powah:energizing` recipe it takes
//! that recipe's energy into a buffer; once full, the ingredients become the
//! result. Rods within 4 blocks, each linked to one orb, charge from an energy
//! block on their face and, after a 20-tick warm-up, pour their transfer into
//! the orb each tick.
//!
//! Horizon differences: a rod pours into the orb's saved buffer and the orb
//! makes the result on its own next tick (upstream does both in the rod's
//! tick); a rod whose orb is gone looks for another itself, on its tick
//! (upstream: the orb's `preRemoveSideEffects` unlinks it and lets the other
//! orbs around search).

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockEntityTickReply, BlockEntityTicksEvent, BlockState, ClientHost, Compound,
    Direction, ENERGY, EnergyHandler, Host, HostTransaction, InteractionResult, ItemKey, ItemPlace, ItemStack,
    ServerHost, Tag,
};

use crate::compat;
use crate::ender_cell::{self, GateBlock, facing, offset, survives};
use crate::energy_block;
use crate::machine::{self, ALL, ENERGY_KEY, PowahEnergy, Spec};
use crate::screen::{self, Tex, add_commas, num_format};
use crate::tier::{COLORS, ENERGIZING_CAPACITY, ENERGIZING_TRANSFER, NORMAL, TIERS};

pub(crate) const ORB: &str = "powah:energizing_orb";
const ROD_PREFIX: &str = "powah:energizing_rod_";
const RECIPE_TYPE: &str = "powah:energizing";
/// `general.energizing_range`.
pub(crate) const RANGE: i32 = 4;
/// `DefaultEnergies.energizingRatio()`.
const ENERGY_RATIO: f64 = 1.0;
/// Slot 0 the result, 1..=6 the ingredients.
const SLOTS: usize = 7;
/// The rod's `coolDown` ticker.
const COOL_DOWN: i32 = 20;

// The orb's saved data (`writeSync`).
const BUFFER_STORED: &str = "buffer_stored";
const BUFFER_CAPACITY: &str = "buffer_capacity";
const CONTAIN_RECIPE: &str = "contain_recipe";
/// The orb's stacks as clients draw them (their copy has no item slots), and
/// how the orb tells its slots changed (`onSlotChanged`).
const ITEMS_KEY: &str = "orb_items";

// The rod's.
const ORB_POS: &str = "OrbPos";
const COOL_TICKS: &str = "cool_down_ticks";
/// Clients draw the beam while it is set (`coolDown.ended()`).
const BEAM: &str = "beam";

const HUD_LAYER: &str = "powah:energizing_hud";
/// `lollipop:textures/gui/ov_energy.png`.
const OV_ENERGY: &str = "powah:gui/lollipop/ov_energy";
const OV_BG: Tex = Tex::new(OV_ENERGY, 74.0, 9.0, 0.0, 0.0);
const OV_GAUGE: Tex = Tex::new(OV_ENERGY, 72.0, 16.0, 0.0, 9.0);

static ROD_ITEMS: OnceLock<Vec<ItemKey>> = OnceLock::new();
/// What a comparator reads of each orb: its non-empty stacks, by level and
/// position (`analog_output` can't reach the block entity).
static COUNTS: Mutex<Option<HashMap<(String, [i32; 3]), i32>>> = Mutex::new(None);

thread_local! {
    /// The rod a tick is dropping, so its drop carries it (it has no loot table).
    static POPPING: Cell<Option<[i32; 3]>> = const { Cell::new(None) };
}

fn rod_id(tier: usize) -> String {
    format!("{ROD_PREFIX}{}", TIERS[tier])
}

/// `devices.energizing_rods`.
fn rod_spec(tier: usize) -> Spec {
    Spec {
        capacity: ENERGIZING_CAPACITY.get(tier),
        transfer: ENERGIZING_TRANSFER.get(tier),
        transfer_type: ALL,
        creative: false,
        redstone_gates_io: false,
        down_only: false,
    }
}

pub(crate) fn declare(registrar: &mut dyn mod_api::Registrar, context: &mod_api::RegistrationContext) {
    // The orb.
    {
        let key = registrar.block_key(ORB);
        registrar.block_container(
            &key,
            compat::container(SLOTS, (0..SLOTS).collect(), (1..SLOTS).collect(), vec![0], None),
        );
        registrar.block_part(key, OrbBlock);
        let kind = registrar.block_entity_type(ORB).blocks(&[ORB]).build();
        if let Err(error) = registrar.block_entity_part(&kind, OrbPart) {
            context.refuse(&error.to_string());
        }
        let item = registrar.item_key(ORB);
        registrar.item_part(item, OrbItem);
    }
    // The rods.
    let mut items = Vec::new();
    for tier in 0..NORMAL {
        let id = rod_id(tier);
        let key = registrar.block_key(&id);
        let s = rod_spec(tier);
        // `isEnergyPresent`: only through its face.
        let present = |asked: &compat::Asked<'_>| crate::ender_cell::through_face(asked).then_some(());
        compat::provide(registrar, &ENERGY, &key, false, present, move |at, ()| {
            Box::new(PowahEnergy { side: at, spec: s }) as Box<dyn EnergyHandler>
        });
        registrar.block_part(key, GateBlock);
        let kind = registrar.block_entity_type(&id).blocks(&[id.as_str()]).build();
        if let Err(error) = registrar.block_entity_part(&kind, RodPart { tier }) {
            context.refuse(&error.to_string());
        }
        energy_block::register_with(registrar, &id, s, None, Some(place_rod));
        items.push(registrar.item_key(&id));
    }
    let _ = ROD_ITEMS.set(items);
}

/// The client's HUD layer (`HudHandler`).
pub(crate) fn register_gui_layers(event: &mut mod_api::RegisterGuiLayersEvent<'_>) {
    event.layers.push(mod_api::GuiLayer { id: HUD_LAYER.into(), placement: mod_api::GuiLayerPlacement::AboveAll });
}

fn block_of(host: &dyn Host, state: BlockState) -> Option<String> {
    let s = host.block_state_string(state)?;
    Some(s.split('[').next().unwrap_or_default().to_owned())
}

/// Whether `block` is an energizing rod.
pub(crate) fn is_rod(block: &str) -> bool {
    rod_tier(block).is_some()
}

/// `EnergizingRodBlockEntity.setOrbPos`: the Wrench's link.
pub(crate) fn link(host: &mut dyn ServerHost, level: mod_api::LevelRef, rod: [i32; 3], orb: [i32; 3]) {
    if let Some(entity) = host.block_entity(level, rod) {
        let _ = entity.merge_data(host, Compound::from([(ORB_POS.into(), pos_tag(orb))]));
    }
}

fn rod_tier(block: &str) -> Option<usize> {
    let tier = block.strip_prefix(ROD_PREFIX)?;
    TIERS[..NORMAL].iter().position(|t| *t == tier)
}

/// `BlockPos.betweenClosedStream` over the cube `RANGE` around `pos`: x, then
/// y, then z.
fn around(pos: [i32; 3]) -> impl Iterator<Item = [i32; 3]> {
    (-RANGE..=RANGE).flat_map(move |dz| {
        (-RANGE..=RANGE)
            .flat_map(move |dy| (-RANGE..=RANGE).map(move |dx| [pos[0] + dx, pos[1] + dy, pos[2] + dz]))
    })
}

fn is_block(host: &dyn Host, level: mod_api::LevelRef, pos: [i32; 3], pred: impl Fn(&str) -> bool) -> bool {
    level.block_state(host, pos).and_then(|s| block_of(host, s)).is_some_and(|b| pred(&b))
}

fn read_pos(saved: &Tag, key: &str) -> [i32; 3] {
    match saved.get(key) {
        Some(Tag::IntArray(v)) if v.len() == 3 => [v[0], v[1], v[2]],
        _ => [0; 3],
    }
}

fn pos_tag(pos: [i32; 3]) -> Tag {
    Tag::IntArray(pos.to_vec())
}

fn flag(saved: &Tag, key: &str) -> bool {
    matches!(saved.get(key), Some(Tag::Byte(b)) if *b != 0)
}

fn level_key(dimension: &str) -> String {
    match dimension {
        "minecraft:overworld" | "minecraft:the_nether" | "minecraft:the_end" => dimension.to_owned(),
        _ => "custom".to_owned(),
    }
}

fn set_count(dimension: &str, pos: [i32; 3], count: i32) {
    if let Ok(mut counts) = COUNTS.lock() {
        counts.get_or_insert_with(HashMap::new).insert((level_key(dimension), pos), count);
    }
}

// ---------------------------------------------------------------------------
// The recipe
// ---------------------------------------------------------------------------

/// One `powah:energizing` recipe: its ingredients, result and energy.
struct EnergizingRecipe {
    ingredients: Vec<mod_api::Ingredient>,
    result: ItemStack,
    energy: i64,
}

impl EnergizingRecipe {
    /// `getScaledEnergy`.
    fn scaled_energy(&self) -> i64 {
        ((self.energy as f64 * ENERGY_RATIO) as i64).max(1)
    }

    /// `matches`: each stack in slots 1.. takes the first unused ingredient
    /// it fits; every ingredient must be taken.
    fn matches(&self, host: &dyn Host, items: &[Option<ItemStack>]) -> bool {
        let mut left: Vec<&mod_api::Ingredient> = self.ingredients.iter().collect();
        for stack in items.iter().skip(1).flatten() {
            let Some(at) = left.iter().position(|i| i.test(host, stack)) else {
                return false;
            };
            left.remove(at);
        }
        left.is_empty()
    }
}

/// The recipes in force, read from their JSON (`EnergizingRecipe.CODEC`).
fn recipes(host: &dyn Host) -> Vec<EnergizingRecipe> {
    let mut out = Vec::new();
    for recipe in host.recipes_of_type(RECIPE_TYPE).iter() {
        let json = &recipe.json;
        let Some(energy) = json.get("energy").and_then(|v| v.as_i64()) else {
            continue;
        };
        let Some(list) = json.get("ingredients").and_then(|v| v.as_array()) else {
            continue;
        };
        let ingredients: Option<Vec<_>> =
            list.iter().map(|i| host.recipe_ingredient(&i.to_string()).ok().flatten()).collect();
        let Some(ingredients) = ingredients.filter(|i| !i.is_empty() && i.len() <= 16) else {
            continue;
        };
        let Some(result) = json.get("result").and_then(|r| host.recipe_result(&r.to_string()).ok().flatten()) else {
            continue;
        };
        out.push(EnergizingRecipe { ingredients, result, energy });
    }
    out
}

/// `getRecipeFor`: the first recipe the orb's stacks match.
fn recipe_for(host: &dyn Host, items: &[Option<ItemStack>]) -> Option<EnergizingRecipe> {
    recipes(host).into_iter().find(|r| r.matches(host, items))
}

// ---------------------------------------------------------------------------
// The orb
// ---------------------------------------------------------------------------

/// `EnergizingOrbBlock`.
struct OrbBlock;

/// `Inventory.removeNext`: the last stack, into the player's inventory.
fn take_next(host: &mut dyn ServerHost, pos: [i32; 3], player: u128) -> Option<InteractionResult> {
    let level = host.level(host.dimension())?;
    let entity = host.block_entity(level, pos)?;
    let mut taken = None;
    let _ = host.transaction(|host, tx| -> Result<(), ()> {
        for slot in (0..SLOTS as u32).rev() {
            if let Ok(Some(stack)) = entity.item_slot(&*host, slot) {
                entity.set_item_slot(host, tx, slot, None).map_err(|_| ())?;
                taken = Some(stack);
                return Ok(());
            }
        }
        Err(())
    });
    if let Some(stack) = taken
        && let Some(player) = host.player(player)
    {
        let _ = player.give_stack(host, stack);
    }
    Some(InteractionResult::Success)
}

/// `Inventory.addNext` of one of the held stack: the first ingredient slot
/// that takes it (`canInsert`: slot 0 empty, the slot empty).
fn add_next(host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>, held: &ItemStack) -> Option<InteractionResult> {
    let level = host.level(host.dimension())?;
    let entity = host.block_entity(level, click.pos)?;
    let mut one = held.clone();
    let _ = one.set_count(1);
    let added = host
        .transaction(|host, tx| -> Result<(), ()> {
            if entity.item_slot(&*host, 0).ok().flatten().is_some() {
                return Err(());
            }
            for slot in 1..SLOTS as u32 {
                if entity.item_slot(&*host, slot).ok().flatten().is_none() {
                    entity.set_item_slot(host, tx, slot, Some(one.clone())).map_err(|_| ())?;
                    return Ok(());
                }
            }
            Err(())
        })
        .is_ok();
    let creative = host.player(click.player).and_then(|p| p.is_creative(&*host)) == Some(true);
    if added && !creative {
        let place = ItemPlace::PlayerHand { player: click.player, hand: click.hand };
        let _ = host.transaction(|host, tx| -> Result<(), ()> {
            let resource = place.resource(host).ok_or(())?;
            if place.extract(host, tx, &resource, 1) == 1 { Ok(()) } else { Err(()) }
        });
    }
    Some(InteractionResult::Success)
}

#[mod_api::horizon_part]
impl mod_api::BlockPart for OrbBlock {
    /// `facing(context, true)`: an orb survives anywhere, so the first side
    /// looked at.
    fn state_for_placement(
        &self,
        host: &dyn mod_api::LevelHost,
        event: &mut mod_api::StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let dir = ender_cell::looking_directions(event.context)[0];
        host.state_with_property(event.state, "facing", screen::SIDE_NAMES[machine::dir_index(dir)]).map(Some)
    }

    /// `useItemOn`: empty-handed, or with the result waiting, take the last
    /// stack; otherwise put one of the held stack in.
    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut mod_api::UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        let level = host.level(host.dimension())?;
        let entity = host.block_entity(level, click.pos)?;
        let output = entity.item_slot(&*host, 0).ok().flatten();
        match click.stack.filter(|s| s.count() > 0) {
            Some(held) if output.is_none() => add_next(host, click, held),
            _ => take_next(host, click.pos, click.player),
        }
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        take_next(host, event.click.pos, event.click.player)
    }

    fn has_analog_output(&self, _: &dyn mod_api::LevelHost, event: &mut mod_api::HasAnalogOutputEvent) {
        event.output = true;
    }

    /// `getAnalogOutputSignal`: how many stacks it holds.
    fn analog_output(&self, _: &dyn mod_api::LevelHost, event: &mut mod_api::AnalogOutputEvent) {
        let dimension = match &event.dimension {
            mod_api::LevelDimension::Overworld => "minecraft:overworld",
            mod_api::LevelDimension::Nether => "minecraft:the_nether",
            mod_api::LevelDimension::End => "minecraft:the_end",
            _ => "custom",
        };
        let p = event.pos;
        let key = (dimension.to_owned(), [p.x, p.y, p.z]);
        event.output = COUNTS.lock().ok().and_then(|c| c.as_ref().and_then(|c| c.get(&key).copied())).unwrap_or(0);
    }
}

/// `EnergizingOrbBlock.onPlace`: rods around without an orb take this one.
struct OrbItem;

#[mod_api::horizon_part]
impl mod_api::ItemPart for OrbItem {
    fn on_block_placed_by(&self, host: &mut dyn ServerHost, event: &mut mod_api::OnBlockPlacedByEvent<'_>) {
        let pos = event.pos;
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        for at in around(pos).filter(|p| *p != pos) {
            if !level.is_loaded(&*host, at) || !is_block(&*host, level, at, |b| rod_tier(b).is_some()) {
                continue;
            }
            let Some(rod) = host.block_entity(level, at) else {
                continue;
            };
            let saved = rod.data(&*host).map(Tag::Compound).unwrap_or(Tag::End);
            if !has_orb(&*host, level, read_pos(&saved, ORB_POS)) {
                let _ = rod.merge_data(host, Compound::from([(ORB_POS.into(), pos_tag(pos))]));
            }
        }
    }
}

/// `getOrbTile() != null`.
fn has_orb(host: &dyn Host, level: mod_api::LevelRef, orb: [i32; 3]) -> bool {
    orb != [0; 3] && level.is_loaded(host, orb) && is_block(host, level, orb, |b| b == ORB)
}

/// The orb's stacks as their saved form, for clients and to tell a change.
fn items_tag(host: &dyn Host, items: &[Option<ItemStack>]) -> Tag {
    let list = items
        .iter()
        .enumerate()
        .filter_map(|(slot, stack)| {
            let mut nbt = stack.as_ref()?.to_nbt(host)?;
            nbt.insert("Slot".into(), Tag::Byte(slot as i8));
            Some(Tag::Compound(nbt))
        })
        .collect();
    Tag::List(list)
}

struct OrbPart;

#[mod_api::horizon_part]
impl mod_api::BlockPart for OrbPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for OrbPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let pos = event.pos;
        let e = &mut *event.entity;
        if e.items.len() != SLOTS {
            e.items.resize(SLOTS, None);
        }
        let mut saved = Tag::Compound(e.nbt.clone());
        let original = saved.clone();
        let before_items = e.items.clone();

        // `fillEnergy`'s end, on what the rods poured: full, the ingredients
        // become the result.
        let stored = machine::long(&saved, BUFFER_STORED);
        let capacity = machine::long(&saved, BUFFER_CAPACITY);
        if flag(&saved, CONTAIN_RECIPE) && stored > 0 && stored >= capacity {
            if let Some(recipe) = recipe_for(&*host, &e.items) {
                e.items.iter_mut().for_each(|s| *s = None);
                e.items[0] = Some(recipe.result.clone());
            } else {
                // The recipe went away (a data pack): nothing to make.
                machine::put(&mut saved, CONTAIN_RECIPE, Tag::Byte(0));
                machine::put(&mut saved, BUFFER_STORED, Tag::Long(0));
                machine::put(&mut saved, BUFFER_CAPACITY, Tag::Long(0));
            }
        }

        // `onSlotChanged`: the buffer starts over for what the slots hold now.
        let synced = items_tag(&*host, &e.items);
        let mut sync = false;
        if saved.get(ITEMS_KEY) != Some(&synced) {
            machine::put(&mut saved, ITEMS_KEY, synced);
            let recipe = recipe_for(&*host, &e.items);
            let capacity = recipe.as_ref().map_or(0, EnergizingRecipe::scaled_energy);
            machine::put(&mut saved, BUFFER_STORED, Tag::Long(0));
            machine::put(&mut saved, BUFFER_CAPACITY, Tag::Long(capacity));
            machine::put(&mut saved, CONTAIN_RECIPE, Tag::Byte(i8::from(recipe.is_some())));
            sync = true;
        }
        set_count(host.dimension(), pos, e.items.iter().filter(|s| s.is_some()).count() as i32);
        // `sync(5)` while it fills.
        let game_time = host.level(host.dimension()).and_then(|l| l.game_time(&*host)).unwrap_or(0);
        if flag(&saved, CONTAIN_RECIPE) && game_time % 5 == 0 {
            sync = true;
        }
        if sync {
            host.block_entity_sync(pos);
        }

        let changed = saved != original || e.items != before_items;
        if let Tag::Compound(nbt) = saved {
            e.nbt = nbt;
        }
        if !changed {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }

    fn block_entity_update_tag(&self, event: &mut mod_api::BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let nbt = &event.entity.nbt;
        let mut tag = Compound::new();
        for key in [ITEMS_KEY, BUFFER_STORED, BUFFER_CAPACITY, CONTAIN_RECIPE] {
            if let Some(v) = nbt.get(&key.into()) {
                tag.insert(key.into(), v.clone());
            }
        }
        Some(tag)
    }

    /// `canInsert`: an ingredient slot, while slot 0 and that slot are empty.
    fn can_place_item(&self, event: &mut mod_api::CanPlaceItemEvent<'_>) -> Option<bool> {
        let items = &event.entity.items;
        let empty = |i: usize| items.get(i).is_none_or(|s| s.is_none());
        Some(event.slot != 0 && empty(0) && empty(event.slot as usize))
    }

    /// `EnergizingOrbRenderer`.
    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut mod_api::BlockEntitySubmitEvent<'_>) {
        let host: &dyn Host = host;
        let up = facing(host, event.state).map_or(Direction::Up, Direction::opposite).normal();
        let center = [0.5 + up[0] as f32 * 0.1, 0.5 + up[1] as f32 * 0.1, 0.5 + up[2] as f32 * 0.1];
        let stacks: Vec<(i8, ItemStack)> = match event.entity.nbt.get(&ITEMS_KEY.into()) {
            Some(Tag::List(list)) => list
                .iter()
                .filter_map(|t| match t {
                    Tag::Compound(c) => {
                        let slot = match c.get(&"Slot".into()) {
                            Some(Tag::Byte(b)) => *b,
                            _ => 0,
                        };
                        Some((slot, ItemStack::from_nbt(host, c)?))
                    }
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        };
        let draw = &mut *event.draw;
        let spin = -(draw.animation_time() as f32 / 200.0) * 360.0;
        let output = stacks.iter().find(|(slot, _)| *slot == 0).map(|(_, s)| s);
        if let Some(output) = output {
            draw.push();
            draw.translate(center);
            draw.rotate_about([0.0; 3], spin, [0.0, 1.0, 0.0]);
            draw.scale([0.35; 3]);
            draw.item(output, mod_api::ItemDisplayContext::Fixed, None, 0);
            draw.pop();
        } else if !stacks.is_empty() {
            // `V3d.circled(count, 0.1)`.
            let n = stacks.len();
            for (i, (_, stack)) in stacks.iter().enumerate() {
                let angle = std::f32::consts::TAU / n as f32 * i as f32;
                let at = if n == 1 {
                    center
                } else {
                    [center[0] + 0.1 * angle.cos(), center[1], center[2] + 0.1 * angle.sin()]
                };
                draw.push();
                draw.translate(at);
                draw.scale([0.35; 3]);
                draw.rotate_about([0.0; 3], spin, [0.0, 1.0, 0.0]);
                draw.item(stack, mod_api::ItemDisplayContext::Fixed, None, 0);
                draw.pop();
            }
        }
        // `OrbModel` (a dark cube drawn additively, barely visible) is left
        // out: drawn here it is opaque and hides the items.
    }
}

// ---------------------------------------------------------------------------
// The rods
// ---------------------------------------------------------------------------

/// `EnergizingRodBlock.onPlace` after its facing: the first orb around.
fn place_rod(host: &mut dyn ServerHost, event: &mod_api::OnBlockPlacedByEvent<'_>) {
    if !ender_cell::place_on_energy(host, event) {
        return;
    }
    let pos = event.pos;
    let Some(level) = host.level(host.dimension()) else {
        return;
    };
    if let Some(orb) = find_orb(&*host, level, pos)
        && let Some(rod) = host.block_entity(level, pos)
    {
        let _ = rod.merge_data(host, Compound::from([(ORB_POS.into(), pos_tag(orb))]));
    }
}

/// `setOrbPos(world, pos, tile)`: the first orb block entity around
/// (`BlockPos.ZERO` skipped).
fn find_orb(host: &dyn Host, level: mod_api::LevelRef, pos: [i32; 3]) -> Option<[i32; 3]> {
    around(pos).filter(|p| *p != [0; 3]).find(|p| level.is_loaded(host, *p) && is_block(host, level, *p, |b| b == ORB))
}

/// A rod has no loot table: upstream drops it, energy kept, only when a player
/// breaks it (`playerDestroy`) or what it sits on goes (`updateShape`).
pub(crate) fn rod_drops(host: &dyn mod_api::LevelHost, event: &mut mod_api::BlockDropsEvent<'_>) {
    let Some(state) = host.state_string(event.state) else {
        return;
    };
    let Some(tier) = rod_tier(state.split('[').next().unwrap_or_default()) else {
        return;
    };
    let Some(item) = ROD_ITEMS.get().and_then(|items| items.get(tier).copied()) else {
        return;
    };
    if event.drops.iter().any(|d| d.stack.item() == item) {
        return;
    }
    let p = event.pos;
    let pos = [p.x, p.y, p.z];
    let popping = POPPING.with(Cell::get) == Some(pos);
    let support_gone = host
        .state_property(event.state, "facing")
        .and_then(|f| Direction::ALL.into_iter().find(|d| screen::SIDE_NAMES[machine::dir_index(*d)] == f))
        .and_then(|d| host.block_state(offset(pos, d)))
        .and_then(|s| host.state_block(s))
        .is_some_and(|b| b == "minecraft:air");
    if event.breaker.is_some() || popping || support_gone {
        let at = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + 0.5];
        event.drops.push(mod_api::ItemDrop::new(ItemStack::of(item), at, [0.0; 3], 10));
    }
}

struct RodPart {
    tier: usize,
}

#[mod_api::horizon_part]
impl mod_api::BlockPart for RodPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for RodPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let spec = rod_spec(self.tier);
        let pos = event.pos;
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        let game_time = level.game_time(&*host).unwrap_or(0);
        // `canSurvive` once a second, as the gate.
        if game_time % 20 == 0
            && let Some(dir) = level.block_state(&*host, pos).and_then(|s| facing(&*host, s))
            && !survives(host, level, pos, dir)
        {
            POPPING.with(|p| p.set(Some(pos)));
            let _ = level.destroy_block(host, pos, true, None, false);
            POPPING.with(|p| p.set(None));
            return;
        }
        let e = &mut *event.entity;
        let mut saved = Tag::Compound(e.nbt.clone());
        let original = saved.clone();
        let mut energy = machine::energy(&saved, &spec);
        let mut orb = read_pos(&saved, ORB_POS);
        let mut cool = machine::int(&saved, COOL_TICKS).clamp(0, COOL_DOWN);

        // The orb gone (upstream: its `preRemoveSideEffects`): unlinked, then
        // the next orb around, if any.
        if orb != [0; 3] && level.is_loaded(&*host, orb) && !is_block(&*host, level, orb, |b| b == ORB) {
            orb = find_orb(&*host, level, pos).unwrap_or([0; 3]);
            machine::put(&mut saved, ORB_POS, pos_tag(orb));
        }

        // `postTick`.
        if has_orb(&*host, level, orb)
            && let Some(orb_entity) = host.block_entity(level, orb)
        {
            let orb_saved = orb_entity.data(&*host).map(Tag::Compound).unwrap_or(Tag::End);
            if flag(&orb_saved, CONTAIN_RECIPE) && energy > 0 {
                cool = (cool + 1).min(COOL_DOWN);
            } else if cool > 0 {
                cool -= 1;
            }
            if cool >= COOL_DOWN {
                let fill = energy.min(spec.transfer);
                let stored = machine::long(&orb_saved, BUFFER_STORED);
                let empty = machine::long(&orb_saved, BUFFER_CAPACITY) - stored;
                let filled = empty.min(fill).max(0);
                if filled > 0 && flag(&orb_saved, CONTAIN_RECIPE) {
                    let patch = Compound::from([(BUFFER_STORED.into(), Tag::Long(stored + filled))]);
                    if orb_entity.merge_data(host, patch).is_ok() {
                        energy -= filled;
                    }
                }
            }
        }
        machine::put(&mut saved, ENERGY_KEY, Tag::Long(energy));
        machine::put(&mut saved, COOL_TICKS, Tag::Int(cool));
        machine::put(&mut saved, BEAM, Tag::Byte(i8::from(cool >= COOL_DOWN)));

        // Clients see the beam, the link and (in the HUD) the energy.
        let beam_changed = original.get(BEAM) != saved.get(BEAM) || original.get(ORB_POS) != saved.get(ORB_POS);
        let energy_changed = original.get(ENERGY_KEY) != saved.get(ENERGY_KEY);
        if beam_changed || (energy_changed && game_time % 5 == 0) {
            host.block_entity_sync(pos);
        }
        let changed = saved != original;
        if let Tag::Compound(nbt) = saved {
            e.nbt = nbt;
        }
        if !changed {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }

    fn block_entity_update_tag(&self, event: &mut mod_api::BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let nbt = &event.entity.nbt;
        let mut tag = Compound::new();
        for key in [ORB_POS, BEAM, ENERGY_KEY] {
            if let Some(v) = nbt.get(&key.into()) {
                tag.insert(key.into(), v.clone());
            }
        }
        Some(tag)
    }

    /// `getRenderBoundingBox`: the range around.
    fn block_entity_render_bounding_box(
        &self,
        _: &dyn ClientHost,
        event: &mut mod_api::BlockEntityRenderBoundingBoxEvent<'_>,
    ) {
        let r = RANGE as f32;
        *event.bounds = [-r, -r, -r, 1.0 + r, 1.0 + r, 1.0 + r];
    }

    /// `EnergizingRodRenderer`: a beam in the tier's colour to the orb's
    /// centre while it pours.
    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut mod_api::BlockEntitySubmitEvent<'_>) {
        let nbt = Tag::Compound(event.entity.nbt.clone());
        // Also while the player holds a Wrench in link mode.
        if !flag(&nbt, BEAM) && !crate::wrench::link_mode_held(host) {
            return;
        }
        let orb = read_pos(&nbt, ORB_POS);
        let host: &dyn Host = host;
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        if !has_orb(host, level, orb) {
            return;
        }
        let up = level
            .block_state(host, orb)
            .and_then(|s| facing(host, s))
            .map_or(Direction::Up, Direction::opposite)
            .normal();
        let pos = event.pos;
        let from = [0.5f32; 3];
        let to: [f32; 3] = std::array::from_fn(|i| (orb[i] - pos[i]) as f32 + 0.5 + up[i] as f32 * 0.1);
        draw_beam(&mut *event.draw, from, to, COLORS[self.tier]);
    }
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn norm(a: [f32; 3]) -> [f32; 3] {
    let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
    if l > 0.0 { a.map(|v| v / l) } else { a }
}

/// Two crossed strips 0.24 wide from `from` to `to`, `beam.png` repeated
/// 5.05 times a block, full bright, seen from both sides.
fn draw_beam(draw: &mut dyn mod_api::BlockEntityDrawContext, from: [f32; 3], to: [f32; 3], color: u32) {
    const SPRITE: &str = "powah:block/energizing_beam";
    let d = sub(to, from);
    let length = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    if length <= 0.0 {
        return;
    }
    let dir = norm(d);
    let helper = if dir[1].abs() < 0.99 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] };
    let a = norm(cross(dir, helper));
    let b = norm(cross(dir, a));
    let tile = 1.0 / 5.05;
    let segments = (length / tile).ceil() as i32;
    draw.set_light(0xF0_00F0);
    for side in [a, b] {
        let w = side.map(|v| v * 0.12);
        for i in 0..segments {
            let t0 = i as f32 * tile;
            let t1 = (t0 + tile).min(length);
            let p0: [f32; 3] = std::array::from_fn(|k| from[k] + dir[k] * t0);
            let p1: [f32; 3] = std::array::from_fn(|k| from[k] + dir[k] * t1);
            let v1 = 16.0 * (t1 - t0) / tile;
            let c = |p: [f32; 3], s: f32| -> [f32; 3] { std::array::from_fn(|k| p[k] + w[k] * s) };
            let uv = [0.0, 0.0, 16.0, v1];
            draw.quad(SPRITE, [c(p0, -1.0), c(p1, -1.0), c(p1, 1.0), c(p0, 1.0)], uv, color);
            draw.quad(SPRITE, [c(p0, 1.0), c(p1, 1.0), c(p1, -1.0), c(p0, -1.0)], uv, color);
        }
    }
}

// ---------------------------------------------------------------------------
// The HUD
// ---------------------------------------------------------------------------

/// `EnergizingOrbHudRenderer` and `EnergizingRodHudRenderer`, for the block
/// under the crosshair.
pub(crate) fn draw_hud(host: &dyn ClientHost, event: &mut mod_api::GuiLayerDrawEvent<'_>) {
    if event.layer != HUD_LAYER {
        return;
    }
    let Some(mod_api::CrosshairTarget::Block { pos, state, .. }) = host.crosshair_target() else {
        return;
    };
    let base: &dyn Host = host;
    let Some(block) = block_of(base, state) else {
        return;
    };
    let pos = [pos.x, pos.y, pos.z];
    let Some(level) = base.level(base.dimension()) else {
        return;
    };
    let Some(saved) = base.block_entity(level, pos).and_then(|e| e.data(base)).map(Tag::Compound) else {
        return;
    };
    let draw = &mut *event.draw;
    let [w, h] = draw.size();
    let x = (w / 2.0).floor();
    let centered = |draw: &mut dyn mod_api::DrawContext, s: &str, y: f32, color: u32| {
        let tx = (x - draw.text_width(s) / 2.0).round();
        draw.text(s, [tx, y], color, true);
    };
    let fe_stored = |stored: i64, capacity: i64| {
        screen::tr(host, "info.lollipop.fe.stored", "%s/%s FE")
            .replacen("%s", &add_commas(stored), 1)
            .replacen("%s", &num_format(capacity), 1)
    };
    if block == ORB {
        let capacity = machine::long(&saved, BUFFER_CAPACITY);
        if capacity > 0 {
            let stored = machine::long(&saved, BUFFER_STORED);
            let percent = (stored as f64 / capacity as f64 * 100.0) as i64;
            centered(draw, &format!("{percent}%"), h - 90.0, 0xFF55_FF55);
            centered(draw, &fe_stored(stored, capacity), h - 75.0, 0xFFAA_AAAA);
        }
    } else if let Some(tier) = rod_tier(&block) {
        let spec = rod_spec(tier);
        let stored = machine::energy(&saved, &spec);
        let line = format!("{}: {}", screen::tr(host, "info.lollipop.stored", "Stored"), fe_stored(stored, spec.capacity));
        OV_BG.draw(draw, [x - 38.0, h - 80.0]);
        if spec.capacity > 0 && stored > 0 {
            OV_GAUGE.draw_scalable_w(draw, stored as f32 / spec.capacity as f32, [x - 37.0, h - 79.0]);
        }
        centered(draw, &line, h - 67.0, 0xFFAA_AAAA);
    }
}
