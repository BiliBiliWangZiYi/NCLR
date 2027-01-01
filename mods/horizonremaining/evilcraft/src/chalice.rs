//! The Entangled Chalice (`BlockEntangledChalice`, `BlockEntityEntangledChalice`,
//! `ItemEntangledChalice`, `WorldSharedTankCache`): one tank shared by every chalice
//! carrying the same id.
//!
//! Upstream keeps the tank's contents once per id in a world-level cache
//! (`WorldSharedTankCache`, saved by `WorldSharedTank.TankData`), and both the block entity
//! and the item carry only the id: the block entity mirrors the shared tank in its saved
//! `fluids` list, the item carries the id in its `minecraft:custom_data`, and the two special
//! crafting serializers mint a fresh id (`_new`) or copy one (`_copy`). Horizon's level
//! attachment is that world storage; [`TANKS`] is the cache. The rules are
//! [`crate::runtime`] (`tank_name`, `reconciled`, `chalice_transfer`, `next_chalice_id`,
//! `shaped_matches`); this file reads and writes the game.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use mod_api::{
    self, AttachmentCodec, AttachmentError, AttachmentType, BlockDropsEvent, BlockEntityEvent,
    BlockEntityPart, BlockEntitySubmitEvent, BlockEntityTickEvent, BlockEntityTicksEvent,
    BlockEntityUpdateTagEvent, BlockPart, ClientHost, CommandInvocation, CommandSource, Component,
    Compound, CraftingGrid, CraftingRecipeCodec, CraftingRecipeKind, CubeFace, Direction, Flow,
    FluidResource, FluidStack, Hand, Holder, Host, HostSide, InteractionResult, InventoryTickEvent,
    ItemKey, ItemPart, ItemPlace, ItemStack, LevelSide, OnBlockPlacedByEvent, Registrar,
    ResourceHandler, ServerHost, Tag, Text, TooltipEvent, Transaction, UseItemEvent,
    UseItemOnEvent, UseWithoutItemEvent, fluid_util,
};

use crate::runtime::{
    AUTOFILL_PER_TICK, BLOOD, CHALICE, CHALICE_TANK, EXTRACTOR_CAPACITY, SharedTank, autofill,
    chalice_transfer, handler_extract, handler_insert, next_chalice_id, reconciled, shaped_matches,
    tank_name,
};

/// The block entity type: a bare name, so the mod's namespace qualifies it.
pub const CHALICE_ENTITY: &str = "entangled_chalice";
/// The block the type belongs to, as the declaration builder takes it.
pub const CHALICE_BLOCK: &str = "entangled_chalice";

/// `minecraft:custom_data`, the component the chalice's id travels in.
const CUSTOM_DATA: &str = "minecraft:custom_data";
/// The item's tank id under `minecraft:custom_data` (upstream's own component).
const TANK_ID_KEY: &str = "evilcraft:tank";
/// The autofill's activation flag under `minecraft:custom_data` (upstream's own
/// `evilcraft:activated` data component, `RegistryEntries.COMPONENT_ACTIVATED`).
const ACTIVATED_KEY: &str = "evilcraft:activated";
/// The block entity's saved tank id.
const TANK_KEY: &str = "tank";
/// The amount the block entity last mirrored, so an outside write is told from its own.
const LAST_KEY: &str = "last";
/// The saved fluid list of a mod block's tanks.
const FLUIDS: &str = "fluids";
/// The chalice's fluid surface sprite: the jar's `block/blood_still` (animated 16x512 strip).
const BLOOD_STILL: &str = "evilcraft:block/blood_still";

// ---------------------------------------------------------------------------
// The world-shared tanks
// ---------------------------------------------------------------------------

/// The world-shared tanks: upstream's `WorldSharedTankCache`, saved with the level as its
/// `WorldStorage` is. One entry per id that holds fluid; an empty id has none.
pub static TANKS: AttachmentType<BTreeMap<String, SharedTank>> = AttachmentType {
    namespace: "evilcraft",
    name: "world_shared_tanks",
    default: BTreeMap::new,
    codec: Some(AttachmentCodec {
        encode: encode_tanks,
        decode: decode_tanks,
    }),
    copy_on_death: false,
    sync: false,
};

/// The id counter of the `_new` recipe, saved with the level (upstream's global counters).
static NEXT_ID_SAVED: AttachmentType<u32> = AttachmentType {
    namespace: "evilcraft",
    name: "chalice_next_id",
    default: || 0,
    codec: Some(AttachmentCodec {
        encode: |next| {
            let mut saved = Compound::new();
            saved.insert("next".into(), Tag::Int(*next as i32));
            Ok(saved)
        },
        decode: |saved| match field(saved, "next") {
            Some(Tag::Int(next)) => Ok(*next as u32),
            _ => Err(AttachmentError::Decode),
        },
    }),
    copy_on_death: false,
    sync: false,
};

/// The next id a `_new` craft takes. Seeded from the level once, saved back with it.
static NEXT_ID: AtomicU32 = AtomicU32::new(0);
/// Whether [`NEXT_ID`] was seeded from the level's saved counter.
static SEEDED: AtomicBool = AtomicBool::new(false);

fn encode_tanks(tanks: &BTreeMap<String, SharedTank>) -> Result<Compound, AttachmentError> {
    let mut saved = Compound::new();
    let mut list = Vec::new();
    for (id, tank) in tanks {
        let mut entry = Compound::new();
        entry.insert("id".into(), Tag::String(id.as_str().into()));
        entry.insert("fluid".into(), Tag::String(tank.fluid.as_str().into()));
        entry.insert("amount".into(), Tag::Int(tank.amount));
        list.push(Tag::Compound(entry));
    }
    saved.insert("tanks".into(), Tag::List(list));
    Ok(saved)
}

fn decode_tanks(saved: &Compound) -> Result<BTreeMap<String, SharedTank>, AttachmentError> {
    let mut tanks = BTreeMap::new();
    match field(saved, "tanks") {
        None => Ok(tanks),
        Some(Tag::List(list)) => {
            for entry in list {
                let Tag::Compound(entry) = entry else {
                    return Err(AttachmentError::Decode);
                };
                let (Some(Tag::String(id)), Some(Tag::String(fluid)), Some(Tag::Int(amount))) = (
                    field(entry, "id"),
                    field(entry, "fluid"),
                    field(entry, "amount"),
                ) else {
                    return Err(AttachmentError::Decode);
                };
                tanks.insert(
                    id.to_string_lossy(),
                    SharedTank {
                        fluid: fluid.to_string_lossy(),
                        amount: *amount,
                    },
                );
            }
            Ok(tanks)
        }
        Some(_) => Err(AttachmentError::Decode),
    }
}

/// The saved tanks of the level in place, when its storage is open.
fn saved_tanks(host: &mut dyn ServerHost) -> Option<BTreeMap<String, SharedTank>> {
    TANKS.get(host.attachments(), Holder::Level).ok()
}

/// What the shared tank of `id` holds (nothing for an id never used).
fn shared(host: &mut dyn ServerHost, id: &str) -> SharedTank {
    saved_tanks(host)
        .and_then(|tanks| tanks.get(id).cloned())
        .unwrap_or_else(|| SharedTank::blood(0))
}

/// Write a shared tank back. An emptied tank keeps its id with 0 mB rather than removing
/// it: a missing id is "never seen", which the tick seeds from the mirror, and removing an
/// entry would make a drained chalice refill itself from its own stale mirror.
fn set_shared(host: &mut dyn ServerHost, id: &str, tank: SharedTank) {
    let Some(mut tanks) = saved_tanks(host) else {
        return;
    };
    tanks.insert(id.to_owned(), tank.clamped(CHALICE_TANK));
    let _ = TANKS.set(host.attachments(), Holder::Level, tanks);
}

/// Seed the `_new` counter from the level once (the first hook that has a host does it).
fn ensure_seeded(host: &mut dyn ServerHost) {
    if SEEDED.load(Ordering::Relaxed) {
        return;
    }
    if let Ok(saved) = NEXT_ID_SAVED.get(host.attachments(), Holder::Level) {
        let now = NEXT_ID.load(Ordering::Relaxed);
        if saved > now {
            NEXT_ID.store(saved, Ordering::Relaxed);
        }
    }
    SEEDED.store(true, Ordering::Relaxed);
}

/// Save the `_new` counter with the level (`level_save`).
pub fn on_level_save(host: &mut dyn ServerHost) {
    let next = NEXT_ID.load(Ordering::Relaxed);
    let _ = NEXT_ID_SAVED.set(host.attachments(), Holder::Level, next);
}

// ---------------------------------------------------------------------------
// The tank id on items and in the block entity
// ---------------------------------------------------------------------------

/// `minecraft:custom_data`, as a component the stack's patch is read from.
struct TankId;

impl Component for TankId {
    type Value = Compound;

    fn id(&self) -> &str {
        CUSTOM_DATA
    }

    fn decode(&self, value: &Tag) -> Option<Compound> {
        match value {
            Tag::Compound(data) => Some(data.clone()),
            _ => None,
        }
    }

    fn encode(&self, value: Compound) -> Tag {
        Tag::Compound(value)
    }
}

/// The tank id a chalice stack carries, empty when it carries none.
pub fn stack_tank_id(stack: &ItemStack) -> String {
    let Some(data) = stack.get(&TankId) else {
        return String::new();
    };
    match field(&data, TANK_ID_KEY) {
        Some(Tag::String(id)) => id.to_string_lossy(),
        _ => String::new(),
    }
}

/// `stack` carrying `id`.
fn with_tank_id(stack: &ItemStack, id: &str) -> ItemStack {
    let mut one = stack.clone();
    let mut data = one.get(&TankId).unwrap_or_default();
    data.insert(TANK_ID_KEY.into(), Tag::String(id.into()));
    let _ = one.set(&TankId, data);
    one
}

/// Write `id` onto `stack` in place.
fn stamp_tank_id(stack: &mut ItemStack, id: &str) {
    let mut data = stack.get(&TankId).unwrap_or_default();
    data.insert(TANK_ID_KEY.into(), Tag::String(id.into()));
    let _ = stack.set(&TankId, data);
}

/// Whether a chalice stack is activated: only an activated chalice autofills
/// (`ItemBlockFluidContainer.inventoryTick` reads the component first).
pub fn stack_activated(stack: &ItemStack) -> bool {
    let Some(data) = stack.get(&TankId) else {
        return false;
    };
    matches!(field(&data, ACTIVATED_KEY), Some(Tag::Byte(1)))
}

/// Flip `stack`'s activation flag (upstream's `ItemHelpers.toggleActivation`:
/// the component is removed when it is there, and set when it is not).
fn toggle_activated(stack: &mut ItemStack) {
    let mut data = stack.get(&TankId).unwrap_or_default();
    if stack_activated(stack) {
        let key = ACTIVATED_KEY.into();
        data.remove(&key);
    } else {
        data.insert(ACTIVATED_KEY.into(), Tag::Byte(1));
    }
    let _ = stack.set(&TankId, data);
}

/// Whether a stack is a container the autofill fills: one Blood Extractor, the
/// only carried fluid container this package has (upstream fills buckets too,
/// but blood is a tank id here, not a world fluid, and no foreign item handler
/// exists at this pin).
fn fillable(host: &dyn Host, stack: &ItemStack) -> bool {
    stack.count() == 1 && stack.item().id(host) == crate::runtime::EXTRACTOR
}

/// The `(held, capacity)` of every fillable slot, in inventory order.
fn carried_containers(host: &dyn Host, slots: &[(u32, ItemStack)]) -> Vec<(i32, i32)> {
    slots
        .iter()
        .filter(|(_, stack)| fillable(host, stack))
        .map(|(_, stack)| (crate::blood::extractor_blood(stack), EXTRACTOR_CAPACITY))
        .collect()
}

/// The block entity's saved tank, in the pin's `fluids` shape.
fn mirror_of(nbt: &Compound) -> Option<SharedTank> {
    let Some(Tag::List(list)) = field(nbt, FLUIDS) else {
        return None;
    };
    let Some(Tag::Compound(entry)) = list.first() else {
        return None;
    };
    let Some(Tag::String(fluid)) = field(entry, "Fluid") else {
        return None;
    };
    let Some(Tag::Int(amount)) = field(entry, "Amount") else {
        return None;
    };
    Some(SharedTank {
        fluid: fluid.to_string_lossy(),
        amount: *amount,
    })
}

/// The block entity's saved tank id.
fn entity_tank_id(nbt: &Compound) -> String {
    match field(nbt, TANK_KEY) {
        Some(Tag::String(id)) => id.to_string_lossy(),
        _ => String::new(),
    }
}

/// The fields a client needs of the chalice: the tank id, the mirror and the last amount.
fn mirror_tag(nbt: &Compound) -> Compound {
    let mut tag = Compound::new();
    for name in [TANK_KEY, FLUIDS, LAST_KEY] {
        if let Some(value) = field(nbt, name) {
            tag.insert(name.into(), value.clone());
        }
    }
    tag
}

/// The tag under `name` by its plain name.
fn field<'a>(nbt: &'a Compound, name: &str) -> Option<&'a Tag> {
    crate::blood::field(nbt, name)
}

// ---------------------------------------------------------------------------
// The block and its entity
// ---------------------------------------------------------------------------

/// The chalice block and block entity: the shared tank's mirror and the two clicks.
pub struct Chalice;

#[mod_api::horizon_part]
impl BlockPart for Chalice {
    /// A click holding a blood container moves blood between it and the shared tank
    /// (`FluidUtil.interactWithFluidHandler` in upstream's `useItemOn`).
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = *event.click;
        if click.hand != Hand::Main {
            return None;
        }
        let player = host.player(click.player)?;
        let level = player.level(&*host)?;
        // Upstream hands the click to the fluid handler first
        // (`BlockEntangledChalice.useItemOn`): any fluid-container item - the
        // chalice item itself included - moves blood with the block's tank
        // before the extractor's own click below.
        if click.stack.is_some()
            && let Some(handler) =
                level.capability(host, &mod_api::FLUIDS, click.pos, Some(Direction::Up))
            && fluid_util::interact_with_handler(
                host,
                player,
                click.hand,
                Some(click.pos),
                &handler,
            )
        {
            return Some(InteractionResult::Success);
        }
        let stack = click.stack?;
        if stack.item().id(&*host) != crate::runtime::EXTRACTOR {
            return None;
        }
        let entity = host.block_entity(level, click.pos)?;
        let data = entity.data(&*host)?;
        let id = entity_tank_id(&data);
        ensure_seeded(host);
        let tank = shared(host, &id);
        let (tank, extractor) = chalice_transfer(
            tank,
            crate::blood::extractor_blood(stack),
            CHALICE_TANK,
            EXTRACTOR_CAPACITY,
        );
        set_shared(host, &id, tank);
        let slot = crate::blood::hand_slot(&*host, player, click.hand)?;
        let _ = player.set_inventory_slot(
            host,
            slot,
            Some(crate::blood::with_extractor_blood(stack, extractor)),
        );
        Some(InteractionResult::Success)
    }

    /// An empty-hand click shows the tank's name, as upstream shows it in the action bar.
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = *event.click;
        if click.hand != Hand::Main {
            return None;
        }
        let player = host.player(click.player)?;
        let level = player.level(&*host)?;
        let entity = host.block_entity(level, click.pos)?;
        let data = entity.data(&*host)?;
        let id = entity_tank_id(&data);
        let tank = shared(host, &id);
        // A block click has no command source for `feedback` to route to, so the line
        // goes to the chat every player sees (upstream shows it to the clicker alone,
        // on the action bar - a deviation, the pin has no per-player message service).
        let _ = host.messages().broadcast(Text::literal(format!(
            "Entangled Chalice: {} ({id}), {}/{} mB",
            tank_name(&id),
            tank.amount,
            CHALICE_TANK
        )));
        None
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for Chalice {
    /// The entity starts with an empty saved compound; the id arrives from the item.
    fn block_entity(
        &self,
        _level: LevelSide,
        _event: &mut BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        None
    }

    /// The chalice ticks on the server: its mirror follows the shared tank.
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    /// One server tick: reconcile this mirror with the shared tank (a pipe's write moved it
    /// since the last mirror) and write the shared value back.
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        ensure_seeded(host);
        let entity = &mut *event.entity;
        let id = entity_tank_id(&entity.nbt);
        let mirror = mirror_of(&entity.nbt);
        let last = crate::blood::read_int(&entity.nbt, LAST_KEY).unwrap_or(0);
        let stored = saved_tanks(host).and_then(|tanks| tanks.get(&id).cloned());
        let (store_write, settled) = reconciled(stored, mirror.clone(), last, CHALICE_TANK);
        if let Some(tank) = store_write {
            set_shared(host, &id, tank);
        }
        let Some(amount) = settled else {
            return;
        };
        let mirror_amount = mirror.as_ref().map(|seen| seen.amount);
        let mut patch = Compound::new();
        if mirror_amount != Some(amount) {
            crate::blood::write_tank_with(&mut entity.nbt, amount, CHALICE_TANK);
            crate::blood::write_tank_with(&mut patch, amount, CHALICE_TANK);
        }
        if last != amount {
            crate::blood::write_int(&mut entity.nbt, LAST_KEY, amount);
            crate::blood::write_int(&mut patch, LAST_KEY, amount);
        }
        // The client draws the tank from its copy of the mirror; a tick's own write is no
        // block change, so it is sent as the one-shot update fields.
        if !patch.is_empty() {
            event.entity.set_client_update_fields(patch);
            host.block_entity_sync(event.pos);
        }
    }

    /// What the client gets of this chalice (`BlockEntity.getUpdateTag`): the tank id and
    /// the mirror, the data the BER draws and reads the fill ratio from.
    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let tag = mirror_tag(&event.entity.nbt);
        if tag.is_empty() { None } else { Some(tag) }
    }

    /// The drawn tank level (`RenderBlockEntityEntangledChalice`; the dynamic block model
    /// draws the same quad): one surface spanning the bowl, its height the fill ratio.
    fn block_entity_submit(&self, _host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let Some(tank) = mirror_of(&event.entity.nbt) else {
            return;
        };
        let Some(height) = crate::runtime::chalice_surface(tank.amount, CHALICE_TANK) else {
            return;
        };
        let faces = [
            None,
            Some(CubeFace::new(BLOOD_STILL).with_uv([0.0, 0.0, 16.0, 16.0])),
            None,
            None,
            None,
            None,
        ];
        let _ = event.draw.cube(
            [3.0, 13.0, 3.0],
            [13.0, height * 16.0, 13.0],
            faces,
            0xFFFFFF,
        );
    }
}

// ---------------------------------------------------------------------------
// The item
// ---------------------------------------------------------------------------

/// The chalice item: its tooltip and the id it puts back on placement.
pub struct ChaliceItem;

#[mod_api::horizon_part]
impl ItemPart for ChaliceItem {
    /// The tank's name, as upstream's `appendHoverText` shows it.
    fn tooltip(&self, _host: &dyn mod_api::ClientHost, event: &mut TooltipEvent<'_>) {
        let id = stack_tank_id(event.stack);
        if id.is_empty() {
            return;
        }
        event.lines.push((
            Text::literal(format!("Tank: {}", tank_name(&id))),
            0xFF80_2020,
        ));
    }

    /// The placed chalice takes the item's id (`ItemEntangledChalice.itemStackDataToTile`);
    /// an id-less one (a fresh `_new` pair) mints its id here, and the held stack is
    /// stamped with it, so the chalices of one stack stay entangled.
    fn on_block_placed_by(&self, host: &mut dyn ServerHost, event: &mut OnBlockPlacedByEvent<'_>) {
        let Some(player) = event.placer else {
            return;
        };
        let Some(level) = player.level(&*host) else {
            return;
        };
        let Some(entity) = host.block_entity(level, event.pos) else {
            return;
        };
        let mut id = stack_tank_id(event.stack);
        if id.is_empty() {
            ensure_seeded(host);
            let (minted, next) = next_chalice_id(NEXT_ID.load(Ordering::Relaxed));
            NEXT_ID.store(next, Ordering::Relaxed);
            id = minted;
            if let Some(slot) = player.selected_slot(host) {
                let slot = i32::try_from(slot).unwrap_or(0);
                let place = mod_api::ItemPlace::PlayerSlot {
                    player: player.uuid(),
                    slot,
                };
                if let Some(stack) = place.stack(host) {
                    let mut stamped = stack.clone();
                    stamp_tank_id(&mut stamped, &id);
                    let _ = player.set_inventory_slot(host, slot as u32, Some(stamped));
                }
            }
        }
        let mut patch = Compound::new();
        patch.insert(TANK_KEY.into(), Tag::String(id.as_str().into()));
        let _ = entity.merge_data(host, patch);
    }

    /// A crouching right-click toggles the chalice's autofill, as upstream's
    /// `BlockEntangledChalice.toggleActivation` does: the held stack is rewritten
    /// through its own slot (the hand's inventory write).
    fn use_item(
        &self,
        host: HostSide<'_>,
        event: &mut UseItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let player = host.player(event.player)?;
        if !player.entity().is_crouching(&*host).unwrap_or(false) {
            return None;
        }
        let slot = crate::blood::hand_slot(&*host, player, event.hand)?;
        let place = mod_api::ItemPlace::PlayerSlot {
            player: player.uuid(),
            slot: i32::try_from(slot).unwrap_or(0),
        };
        let stack = place.stack(host)?;
        let mut toggled = stack.clone();
        toggle_activated(&mut toggled);
        let _ = player.set_inventory_slot(host, slot, Some(toggled));
        None
    }

    /// One server tick of a carried chalice: an activated one tops up every Blood
    /// Extractor the player carries from its shared tank, `mbFlowRate` (100 mB)
    /// per container per tick - upstream's `ItemEntangledChalice.autofill` over
    /// the whole extended inventory, refused while the player is using an item.
    fn inventory_tick(&self, host: &mut dyn ServerHost, event: &mut InventoryTickEvent<'_>) {
        if !stack_activated(event.stack) {
            return;
        }
        let Some(player) = host.players().acting_player() else {
            return;
        };
        // `tryFillContainerForPlayer` refuses while `getUseItemRemainingTicks() != 0`.
        if host
            .living(player.entity())
            .and_then(|living| living.used_item_hand(&*host))
            .is_some()
        {
            return;
        }
        let id = stack_tank_id(event.stack);
        ensure_seeded(host);
        let tank = shared(host, &id);
        let Some(slots) = player.inventory_slots(&*host) else {
            return;
        };
        let containers = carried_containers(&*host, &slots);
        if containers.is_empty() {
            return;
        }
        let before = tank.amount;
        let (planned, amounts) = autofill(true, tank, &containers, AUTOFILL_PER_TICK);
        // The containers are written first and the tank only by what they took:
        // a refused slot write loses no blood.
        let mut moved = 0;
        let mut filled = amounts.into_iter();
        for (slot, stack) in slots {
            if !fillable(&*host, &stack) {
                continue;
            }
            let Some(amount) = filled.next() else {
                break;
            };
            let held = crate::blood::extractor_blood(&stack);
            if amount == held {
                continue;
            }
            if player
                .set_inventory_slot(
                    host,
                    slot,
                    Some(crate::blood::with_extractor_blood(&stack, amount)),
                )
                .is_ok()
            {
                moved += amount - held;
            }
        }
        if moved > 0 {
            let amount = before.saturating_sub(moved).max(0);
            set_shared(host, &id, SharedTank { amount, ..planned });
        }
    }
}

// ---------------------------------------------------------------------------
// The item's fluid-handler capability
// ---------------------------------------------------------------------------

/// The chalice item as a fluid container: upstream's `ItemEntangledChalice.FluidHandler`,
/// one tank over the world-shared store the stack's id names. The item stack itself is
/// never rewritten - the tank is world data - so a fill or drain leaves the stack as it is
/// (upstream's wrapper writes `WorldSharedTankCache`, not the container).
struct ChaliceFluidHandler {
    place: ItemPlace,
}

impl ChaliceFluidHandler {
    /// The item's tank id (none for an id-less chalice: it has no tank yet) and the
    /// shared tank it holds.
    fn tank(&self, host: &mut dyn ServerHost) -> Option<(String, SharedTank)> {
        let id = stack_tank_id(&self.place.stack(host)?);
        if id.is_empty() {
            return None;
        }
        ensure_seeded(host);
        let tank = shared(host, &id);
        Some((id, tank))
    }
}

impl ResourceHandler<FluidResource> for ChaliceFluidHandler {
    fn size(&self, _host: &mut dyn ServerHost) -> usize {
        1
    }

    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<FluidResource> {
        if index != 0 {
            return None;
        }
        let (_, tank) = self.tank(host)?;
        let amount = u32::try_from(tank.amount)
            .ok()
            .filter(|&amount| amount > 0)?;
        let key = host.fluid_key(&tank.fluid)?;
        Some(FluidResource::of(&FluidStack::new(key, amount)))
    }

    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        if index != 0 {
            return 0;
        }
        self.tank(host)
            .and_then(|(_, tank)| u32::try_from(tank.amount).ok())
            .unwrap_or(0)
    }

    fn capacity(&self, _host: &mut dyn ServerHost, index: usize, _resource: &FluidResource) -> u32 {
        if index == 0 { CHALICE_TANK as u32 } else { 0 }
    }

    fn insert(
        &self,
        host: &mut dyn ServerHost,
        _tx: &Transaction,
        index: usize,
        resource: &FluidResource,
        amount: u32,
    ) -> u32 {
        if index != 0 {
            return 0;
        }
        let Some((id, tank)) = self.tank(host) else {
            return 0;
        };
        let Some(key) = resource.fluid().key() else {
            return 0;
        };
        // The tank keeps its fluid's name; an empty one takes only the mod's own
        // blood, the one fluid this port can name (the pin has no key-to-id read).
        let fluid = match tank.amount > 0 {
            true if host.fluid_key(&tank.fluid) == Some(key) => tank.fluid.clone(),
            true => return 0,
            false if host.fluid_key(BLOOD) == Some(key) => BLOOD.to_owned(),
            false => return 0,
        };
        let amount = i32::try_from(amount).unwrap_or(i32::MAX);
        let (tank, moved) = handler_insert(tank, CHALICE_TANK, &fluid, amount);
        if moved > 0 {
            set_shared(host, &id, tank);
        }
        u32::try_from(moved).unwrap_or(0)
    }

    fn extract(
        &self,
        host: &mut dyn ServerHost,
        _tx: &Transaction,
        index: usize,
        resource: &FluidResource,
        amount: u32,
    ) -> u32 {
        if index != 0 {
            return 0;
        }
        let Some((id, tank)) = self.tank(host) else {
            return 0;
        };
        let Some(key) = resource.fluid().key() else {
            return 0;
        };
        if tank.amount <= 0 || host.fluid_key(&tank.fluid) != Some(key) {
            return 0;
        }
        let held = tank.fluid.clone();
        let amount = i32::try_from(amount).unwrap_or(i32::MAX);
        let (tank, moved) = handler_extract(tank, &held, amount);
        if moved > 0 {
            set_shared(host, &id, tank);
        }
        u32::try_from(moved).unwrap_or(0)
    }
}

/// `block_drops`: the broken chalice's item carries the block entity's tank id
/// (`LootFunctionCopyEntangledChaliceData` on the jar's loot table).
pub fn on_drops(level: &dyn mod_api::LevelHost, event: &mut BlockDropsEvent<'_>) -> Flow {
    let Some(block) = level.state_block(event.state) else {
        return Flow::Continue;
    };
    if block != CHALICE {
        return Flow::Continue;
    }
    let Some(entity) = event.block_entity else {
        return Flow::Continue;
    };
    let Some(saved) = level.block_entity_data(entity) else {
        return Flow::Continue;
    };
    let id = entity_tank_id(&saved);
    if id.is_empty() {
        return Flow::Continue;
    }
    let Some(item) = CHALICE_ITEM.get().copied() else {
        return Flow::Continue;
    };
    for drop in event.drops.iter_mut() {
        if drop.stack.item() == item {
            drop.stack = with_tank_id(&drop.stack, &id);
        }
    }
    Flow::Continue
}

/// The chalice's item key, resolved at registration (a drop hook cannot name one).
static CHALICE_ITEM: std::sync::OnceLock<ItemKey> = std::sync::OnceLock::new();

// ---------------------------------------------------------------------------
// The two crafting kinds
// ---------------------------------------------------------------------------

/// One ingredient of a drawn pattern: an item id or a tag.
#[derive(Clone, Debug, PartialEq, Eq, mod_api::Wire)]
pub enum Ingredient {
    /// One item id.
    Item(String),
    /// A tag id, resolved to the members this package can name.
    Tag(String),
}

/// A chalice recipe decoded: the jar's shaped pattern and key, and the file's own text.
#[derive(Clone, Debug, PartialEq, Eq, mod_api::Wire)]
pub struct ChaliceRecipe {
    pattern: Vec<String>,
    key: BTreeMap<String, Ingredient>,
}

/// One of the two chalice crafting serializers: `new` mints a fresh tank id, `copy` takes
/// the center chalice's. Both give two chalices, as the jar's serializer does.
pub struct ChaliceCraft {
    /// The serializer's full id, written back for client sync.
    id: &'static str,
    /// The chalice item the recipe makes.
    chalice: ItemKey,
    /// Every item a pattern may name, resolved at registration (`id -> key`).
    known: Vec<(&'static str, ItemKey)>,
    /// Whether the center chalice's id is copied instead of a fresh one minted.
    copy: bool,
}

impl ChaliceCraft {
    /// The serializer id the jar registers for a fresh pair.
    pub const NEW: &'static str = "evilcraft:crafting_shaped_custom_output_entangled_chalice_new";
    /// The serializer id the jar registers for a copied pair.
    pub const COPY: &'static str = "evilcraft:crafting_shaped_custom_output_entangled_chalice_copy";

    /// A new-pair serializer.
    pub fn new(chalice: ItemKey, known: Vec<(&'static str, ItemKey)>) -> Self {
        Self {
            id: Self::NEW,
            chalice,
            known,
            copy: false,
        }
    }

    /// A copy-pair serializer.
    pub fn copy(chalice: ItemKey, known: Vec<(&'static str, ItemKey)>) -> Self {
        Self {
            id: Self::COPY,
            chalice,
            known,
            copy: true,
        }
    }

    /// The keys an ingredient accepts: an item by id, a tag by the members this package
    /// can name (`c:ingots/gold` is the vanilla gold ingot in 26.3).
    fn accepted(&self, ingredient: &Ingredient) -> Vec<ItemKey> {
        let ids: &[&str] = match ingredient {
            Ingredient::Item(id) => return self.key_of(id).into_iter().collect(),
            Ingredient::Tag(tag) if tag == "c:ingots/gold" => &["minecraft:gold_ingot"],
            Ingredient::Tag(_) => &[],
        };
        ids.iter().filter_map(|id| self.key_of(id)).collect()
    }

    /// The item key `id` names, once registration resolved it.
    fn key_of(&self, id: &str) -> Option<ItemKey> {
        self.known
            .iter()
            .find(|(known, _)| *known == id)
            .map(|(_, key)| *key)
    }
}

impl CraftingRecipeKind for ChaliceCraft {
    type Value = ChaliceRecipe;

    fn codec(&self) -> Option<CraftingRecipeCodec<Self::Value>> {
        Some(CraftingRecipeCodec::wire())
    }

    fn decode(&self, json: &str) -> Result<Self::Value, String> {
        use mod_api::serde_json::Value;
        let value: Value = mod_api::serde_json::from_str(json).map_err(|e| e.to_string())?;
        let pattern = value
            .get("pattern")
            .and_then(Value::as_array)
            .ok_or("the recipe has no pattern")?
            .iter()
            .map(|row| {
                row.as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| "a pattern row is not a string".to_owned())
            })
            .collect::<Result<Vec<_>, _>>()?;
        let object = value
            .get("key")
            .and_then(Value::as_object)
            .ok_or("the recipe has no key")?;
        let mut key = BTreeMap::new();
        for (symbol, entry) in object {
            // 26.3's crafting dialect is a bare string (`"minecraft:gold_ingot"`,
            // `"#c:ingots/gold"`); the 1.21.1 object form is read too.
            let ingredient = match entry {
                Value::String(text) => match text.strip_prefix('#') {
                    Some(tag) => Ingredient::Tag(tag.to_owned()),
                    None => Ingredient::Item(text.clone()),
                },
                Value::Object(object) => {
                    if let Some(item) = object.get("item").and_then(Value::as_str) {
                        Ingredient::Item(item.to_owned())
                    } else if let Some(tag) = object.get("tag").and_then(Value::as_str) {
                        Ingredient::Tag(tag.to_owned())
                    } else {
                        return Err(format!("pattern key {symbol:?} is not an item or a tag"));
                    }
                }
                _ => return Err(format!("pattern key {symbol:?} is not an item or a tag")),
            };
            key.insert(symbol.clone(), ingredient);
        }
        Ok(ChaliceRecipe { pattern, key })
    }

    fn write(&self, value: &Self::Value) -> Result<String, String> {
        use mod_api::serde_json::{Map, Value};
        let mut root = Map::new();
        root.insert("type".into(), Value::String(self.id.to_owned()));
        root.insert(
            "pattern".into(),
            Value::Array(
                value
                    .pattern
                    .iter()
                    .map(|row| Value::String(row.clone()))
                    .collect(),
            ),
        );
        let mut key = Map::new();
        for (symbol, ingredient) in &value.key {
            let entry = match ingredient {
                Ingredient::Item(id) => Value::String(id.clone()),
                Ingredient::Tag(tag) => Value::String(format!("#{tag}")),
            };
            key.insert(symbol.clone(), entry);
        }
        root.insert("key".into(), Value::Object(key));
        Ok(Value::Object(root).to_string())
    }

    fn matches(&self, value: &Self::Value, grid: CraftingGrid) -> bool {
        // Each pattern cell lists the keys it accepts; each grid cell is its item.
        let accepted: Vec<Vec<Option<Vec<ItemKey>>>> = value
            .pattern
            .iter()
            .map(|row| {
                row.chars()
                    .map(|symbol| {
                        if symbol == ' ' {
                            return None;
                        }
                        value
                            .key
                            .get(&symbol.to_string())
                            .map(|ingredient| self.accepted(ingredient))
                    })
                    .collect()
            })
            .collect();
        let view: Vec<Vec<Option<&[ItemKey]>>> = accepted
            .iter()
            .map(|row| row.iter().map(|cell| cell.as_deref()).collect())
            .collect();
        let cells: Vec<Option<ItemKey>> = grid
            .cells
            .iter()
            .map(|cell| cell.as_ref().map(ItemStack::item))
            .collect();
        shaped_matches(&view, &cells, grid.width, grid.height)
    }

    fn assemble(&self, _value: &Self::Value, grid: CraftingGrid) -> Option<ItemStack> {
        // Deterministic on purpose: the engine re-assembles before a take and refuses
        // one whose result differs from the shown stack (`crafting_result_is_current`),
        // so no callback may mint a fresh value. The `_new` pair is made with no id, and
        // the first placement mints one onto the held stack (both chalices then share it).
        let mut output = ItemStack::new(self.chalice, 2)?;
        if self.copy {
            let id = grid
                .cells
                .iter()
                .flatten()
                .find(|stack| stack.item() == self.chalice)
                .map(stack_tank_id)
                .unwrap_or_default();
            if !id.is_empty() {
                let mut data = output.get(&TankId).unwrap_or_default();
                data.insert(TANK_ID_KEY.into(), Tag::String(id.as_str().into()));
                output.set(&TankId, data).ok()?;
            }
        }
        Some(output)
    }
}

// ---------------------------------------------------------------------------
// Registration and the command
// ---------------------------------------------------------------------------

/// Declare the block entity type, its Part, the tank capability, the item Part, the
/// item's fluid-handler capability and both crafting serializers (called from
/// `Hooks::register`).
pub fn register(r: &mut dyn Registrar) {
    // The blood fluid: a tank id with no world form, but a fluid a handler item must
    // be able to name (`ItemEntangledChalice.FluidHandler` returns blood stacks).
    r.declare_fluid("blood");
    let chalice = r.block_key(CHALICE);
    let kind = r
        .block_entity_type(CHALICE_ENTITY)
        .blocks(&[CHALICE_BLOCK])
        .build();
    r.block_entity_part(&kind, Chalice)
        .expect("evilcraft declares the entangled chalice's own block entity type");
    r.block_fluids(&chalice, tanks());
    let item = r.item_key(CHALICE);
    let _ = CHALICE_ITEM.set(item);
    r.item_part(item, ChaliceItem);
    // The item is a fluid container whose one tank is the world-shared store (upstream's
    // `ItemEntangledChalice.FluidHandler` over `WorldSharedTankCache`); the game's own
    // `ITEM_FLUIDS` provider carries only its buckets, so the port answers the same key.
    r.item_capability(&mod_api::ITEM_FLUIDS, CHALICE, |_host, place| {
        Some(Box::new(ChaliceFluidHandler {
            place: place.clone(),
        }) as Box<dyn ResourceHandler<FluidResource>>)
    });
    let gold = r.item_key("minecraft:gold_ingot");
    let tear = r.item_key(crate::runtime::CORRUPTED_TEAR);
    let gem = r.item_key(crate::runtime::DARK_GEM);
    let known = vec![
        ("evilcraft:entangled_chalice", item),
        ("minecraft:gold_ingot", gold),
        (crate::runtime::CORRUPTED_TEAR, tear),
        (crate::runtime::DARK_GEM, gem),
    ];
    r.register_crafting_recipe_serializer(
        "crafting_shaped_custom_output_entangled_chalice_new",
        ChaliceCraft::new(item, known.clone()),
    );
    r.register_crafting_recipe_serializer(
        "crafting_shaped_custom_output_entangled_chalice_copy",
        ChaliceCraft::copy(item, known),
    );
}

/// The chalice's one four-bucket tank, every face reaching it, for pipes both ways.
pub fn tanks() -> mod_api::ModFluidTanks {
    let all = vec![0];
    let mut tanks = mod_api::ModFluidTanks::default();
    tanks.tanks = vec![CHALICE_TANK];
    tanks.faces = [
        all.clone(),
        all.clone(),
        all.clone(),
        all.clone(),
        all.clone(),
        all,
    ];
    tanks.inputs = vec![0];
    tanks.outputs = vec![0];
    tanks
}

/// `/evilcraft chalice <pos>`: the id, its name, the shared tank and the saved mirror.
pub fn readout(host: &mut dyn ServerHost, source: &CommandSource, invocation: &CommandInvocation) {
    let Some(pos) = crate::blood::block_pos(invocation) else {
        crate::blood::say(host, "usage: /evilcraft chalice <x> <y> <z>".to_owned());
        return;
    };
    let Some(level) = crate::blood::level_of(host, source) else {
        return;
    };
    let ours = level
        .block(&*host, pos)
        .map(|key| key.id(&*host))
        .is_some_and(|id| id == CHALICE);
    let Some(entity) = host.block_entity(level, pos).filter(|_| ours) else {
        crate::blood::say(host, format!("{pos:?} is not an Entangled Chalice."));
        return;
    };
    let Some(data) = entity.data(&*host) else {
        crate::blood::say(host, format!("{pos:?} is not an Entangled Chalice."));
        return;
    };
    let id = entity_tank_id(&data);
    ensure_seeded(host);
    let tank = shared(host, &id);
    let mirror = mirror_of(&data).map_or(0, |saved| saved.amount);
    let surface = crate::runtime::chalice_surface(mirror, CHALICE_TANK).map_or_else(
        || "none".to_owned(),
        |height| format!("{:.3}", height * 16.0),
    );
    let time = level.game_time(host).unwrap_or(0);
    crate::blood::say(
        host,
        format!(
            "Entangled Chalice {pos:?}: tank '{id}' ({}), shared {}/{} mB, saved {mirror} mB, surface {surface} texels, t={time}",
            tank_name(&id),
            tank.amount,
            CHALICE_TANK
        ),
    );
}

/// `/evilblood blood <pos> <amount>` on a chalice: set the shared tank of its id, so every
/// chalice carrying it reads the same. Answers whether the block was a chalice.
pub fn set_tank(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    pos: [i32; 3],
    amount: i32,
) -> bool {
    let Some(level) = crate::blood::level_of(host, source) else {
        return false;
    };
    let ours = level
        .block(&*host, pos)
        .map(|key| key.id(&*host))
        .is_some_and(|id| id == CHALICE);
    if !ours {
        return false;
    }
    let Some(entity) = host.block_entity(level, pos) else {
        return false;
    };
    let Some(data) = entity.data(&*host) else {
        return false;
    };
    let id = entity_tank_id(&data);
    ensure_seeded(host);
    let amount = amount.clamp(0, CHALICE_TANK);
    set_shared(host, &id, SharedTank::blood(amount));
    let mut patch = Compound::new();
    crate::blood::write_tank_with(&mut patch, amount, CHALICE_TANK);
    crate::blood::write_int(&mut patch, LAST_KEY, amount);
    let _ = entity.merge_data(host, patch);
    crate::blood::say(
        host,
        format!(
            "Shared tank '{id}' ({}): {amount}/{CHALICE_TANK} mB.",
            tank_name(&id)
        ),
    );
    true
}

/// The fluid id a shared tank holds, for the readout.
#[must_use]
pub fn fluid_of(tank: &SharedTank) -> &str {
    if tank.fluid.is_empty() {
        BLOOD
    } else {
        &tank.fluid
    }
}
