//! Deeper and Darker for Horizon — Otherside portal formation.
//!
//! Slice 1: the gloomslate stone line and recipes are carried content
//! (declarations under `data/deeperdarker/horizon/`); this crate owns the
//! one native rule — using a Heart of the Deep on a reinforced-deepslate
//! frame fills it with `otherside_portal` blocks. The frame geometry
//! lives in [`runtime`] and is unit-tested without the game.
//!
//! Slice 20 adds the sculk jaw's block entity and in-block behaviour, derived
//! from the upstream v1.4.1 source: the saved `experience` store, the
//! entity-inside bite and the scheduled-tick re-arm. What this pin cannot
//! express is recorded per piece in `notes.md`.
use std::sync::{Arc, Mutex, OnceLock};

use mod_api::{
    self, ArmorHurtEvent, BlockClick, BlockDropsEvent, BlockEntityEvent, BlockEntityPart,
    BlockEntityTickEvent, BlockEntityTickReply, BlockEntityTicksEvent, BlockEntityUpdateTagEvent,
    BlockMetadata, BlockPart, BlockState, BlockUpdateFlags, ClientHost, ClientTickPostEvent,
    Command, CommandArgumentValue, ComponentTypesEvent, Compound, Direction, EffectKey,
    EntityInsideEvent, EntityWrite, EquipmentSlot, ExpDropEvent, Flow, GameEventContext,
    GetEnchantmentLevelEvent, Hand, Hooks, Host, HostBlockStates, HostSide, HostTransaction,
    IPayloadContext, IPayloadHandler, ITEMS, Identifier, InsideEffect, InteractionResult,
    InventoryTickEvent, ItemEnchantments, ItemKey, ItemPart, ItemPlace, ItemResource, ItemStack,
    KeyRegistration, LevelHost, LevelRandomHost, LevelRef, LevelSide, LevelWriteHost, ModContainer,
    OnBlockPlacedByEvent, OnDestroyedByPlayerEvent, PayloadBytes, PayloadHandleError, PayloadId,
    PlayerRef, RegisterCommandsEvent, Registrar, RegistrationContext, ReleaseUsingEvent,
    RunModCommandEvent, ServerHost, SoundSource, StatType, StructureSearch,
    SupportsEnchantmentEvent, Tag, Text, TickBlockEvent, UseAnimation, UseAnimationEvent,
    UseDurationEvent, UseItemOnBlockEvent, UseItemOnEvent, UsePhase, UseWithoutItemEvent,
};

pub mod runtime;

use runtime::{Cell, PortalGeom, find_portal, is_heart};

/// The mod id: the key mapping's owner and the content namespace.
const MOD_ID: &str = "deeperdarker";

/// The sculk jaw block, declared as content; this crate owns its block entity
/// and its in-block behaviour.
const SCULK_JAW: &str = "deeperdarker:sculk_jaw";

/// The sculk jaw's block entity and block behaviour (slice 20), derived from
/// the upstream v1.4.1 `SculkJawBlock` / `SculkJawBlockEntity`: the saved
/// `experience` store, the entity-inside bite and the scheduled-tick re-arm.
/// The step-on bite and the XP steal are blocked at this pin (the
/// `block_step_on` hook has no host, `entity_inside` gets no player handle,
/// and nothing writes a player's total experience) and are recorded in
/// `notes.md`.
struct SculkJaw;

#[mod_api::horizon_part]
impl BlockPart for SculkJaw {
    /// `SculkJawBlock.entityInside`: every living entity inside is hurt for 3.
    /// The jar steals 4 XP from a player in the same call; that half has no
    /// player handle on the level random host (recorded blocked).
    fn entity_inside(&self, level: &mut dyn LevelRandomHost, event: &mut EntityInsideEvent<'_>) {
        let living = level.swept_entity().is_some_and(|swept| swept.living);
        if !runtime::inside_hurts(living) {
            return;
        }
        event.effects.run_after(
            InsideEffect::Freeze,
            EntityWrite::Hurt {
                source: None,
                amount: runtime::SCULKJAW_BITE_DAMAGE,
            },
        );
    }

    /// `SculkJawBlock.tick`: the scheduled tick a bite sets 35 ticks later
    /// clears `biting`.
    fn tick_block(&self, level: &mut dyn LevelWriteHost, event: &mut TickBlockEvent) -> Flow {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let biting = level.state_property(event.state, "biting") == Some("true");
        if let Some(next) = runtime::clears_biting_on_tick(biting) {
            let value = if next { "true" } else { "false" };
            level.set_block_property(
                pos,
                "biting",
                value,
                BlockUpdateFlags::NEIGHBORS.bits() | BlockUpdateFlags::CLIENTS.bits(),
            );
        }
        Flow::Continue
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for SculkJaw {
    /// `SculkJawBlock.newBlockEntity`: the jaw's saved `experience` starts at 0
    /// (`SculkJawBlockEntity.loadAdditional` reads it back).
    fn block_entity(
        &self,
        _level: LevelSide,
        event: &mut BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        (event.block == SCULK_JAW).then(jaw_initial_data)
    }
}

/// The jaw block entity's initial saved data: the upstream `experience` field.
fn jaw_initial_data() -> Compound {
    let mut data = Compound::new();
    data.insert("experience".into(), Tag::Int(0));
    data
}

/// The crystallized amber block, declared as content; this crate owns its
/// block entity and its fossil rule.
const CRYSTALLIZED_AMBER: &str = "deeperdarker:crystallized_amber";

/// The amber block entity and fossil rule (slice 28), derived from upstream
/// v1.4.1 `CrystallizedAmberBlock` / `CrystallizedAmberBlockEntity`:
/// `generateFossil` seeds a Xoroshiro random with `pos.asLong()`, marks the
/// block fossilized (a leech inside, no loot) when the first float is below
/// 0.2, and otherwise rolls the chest table once and stores the first stack;
/// `leech` and `item` are saved and sent to clients. The block runs it from
/// the block entity's tick, gated on the carried `fossilized` state, because
/// the pin's `tick_block` host cannot roll loot (`LevelWriteHost` is not a
/// `ServerHost`).
struct CrystallizedAmber;

/// The block entity type id a dropped amber's `minecraft:block_entity_data`
/// is tagged with: `BlockItem.setBlockEntityData` writes it, and a placed item
/// loads only data whose `id` names the entity it is placed as.
const AMBER_BLOCK_ENTITY_ID: &str = "deeperdarker:crystallized_amber";

/// The crystallized amber item key, resolved once at registration: a
/// `block_drops` level host is read-only and cannot name an item.
static AMBER_ITEM: OnceLock<ItemKey> = OnceLock::new();

/// Whether the breaking tool carries silk touch.
fn silk_touch_on(tool: Option<&ItemStack>) -> bool {
    tool.is_some_and(|stack| runtime::has_silk_touch(&stack_enchantments(stack)))
}

/// The `minecraft:block_entity_data` patch a silk-touch amber break drops:
/// the saved `item`/`leech` pair under the block entity's own type id
/// (upstream `BlockItem.setBlockEntityData`).
fn amber_data_patch(saved: &Compound) -> Compound {
    let mut payload = Compound::new();
    if let Some(item) = saved.get(&"item".into()) {
        payload.insert("item".into(), item.clone());
    }
    let leech = saved.get(&"leech".into()).cloned().unwrap_or(Tag::Byte(0));
    payload.insert("leech".into(), leech);
    payload.insert("id".into(), Tag::String(AMBER_BLOCK_ENTITY_ID.into()));
    let mut patch = Compound::new();
    patch.insert("minecraft:block_entity_data".into(), Tag::Compound(payload));
    patch
}

/// Whether a saved amber compound already holds a generated fossil: a leech
/// flag or a stored item stack (upstream `fossilizedEntity || !loot.isEmpty()`).
fn amber_has_fossil(nbt: &Compound) -> bool {
    let leech = nbt.get(&"leech".into());
    let item = nbt.get(&"item".into());
    matches!(leech, Some(Tag::Byte(value)) if *value != 0)
        || matches!(item, Some(Tag::Compound(data)) if data.contains_key(&"id".into()))
}

/// Whether the block at `pos` carries the jar's `fossilized` state.
fn amber_fossilized(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    let Some(state) = level.block_state(host, pos) else {
        return false;
    };
    let states = host.block_states();
    matches!(state.property(&states, "fossilized"), Ok(Some("true")))
}

#[mod_api::horizon_part]
impl BlockPart for CrystallizedAmber {
    /// Upstream `BreakEvent`'s no-silk-touch half: pop the stored loot. A
    /// silk-touch break is the other branch (`block_drops` drops the amber
    /// item carrying the saved data), so it pops nothing. The leech spawn is
    /// recorded blocked in `notes.md`.
    fn on_destroyed_by_player(
        &self,
        host: &mut dyn ServerHost,
        event: &mut OnDestroyedByPlayerEvent<'_>,
    ) -> Option<bool> {
        if silk_touch_on(event.tool) {
            return None;
        }
        let level = level_in_place(&*host)?;
        let entity = host.block_entity(level, event.pos)?;
        let data = entity.data(&*host)?;
        let stored = match data.get(&"item".into()) {
            Some(Tag::Compound(item)) => ItemStack::from_nbt(&*host, item),
            _ => None,
        }?;
        let _ = level.pop_resource(host, event.pos, stored);
        None
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for CrystallizedAmber {
    /// The amber's block entity ticks: that is where the fossil rule runs.
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        if event.block == CRYSTALLIZED_AMBER {
            event.ticks = true;
        }
    }

    /// Upstream `generateFossil` (guarded by `fossilizedEntity || !loot.isEmpty()`):
    /// one deterministic draw fills `leech` or `item`, once.
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        if amber_has_fossil(&event.entity.nbt) {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        }
        let pos = event.pos;
        let Some(level) = level_in_place(&*host) else {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        };
        let fossilized = amber_fossilized(&*host, level, pos);
        if !fossilized {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        }
        if runtime::amber_is_leech(pos) {
            event.entity.nbt.insert("leech".into(), Tag::Byte(1));
            return;
        }
        let origin = pos.map(|at| f64::from(at) + 0.5);
        let first = level
            .roll_loot(host, runtime::AMBER_LOOT_TABLE, origin, None, None)
            .ok()
            .flatten()
            .and_then(|stacks| stacks.into_iter().next());
        match first.and_then(|stack| stack.to_nbt(&*host)) {
            Some(item) => {
                event.entity.nbt.insert("leech".into(), Tag::Byte(0));
                event.entity.nbt.insert("item".into(), Tag::Compound(item));
            }
            None => {
                event.entity.nbt.insert("leech".into(), Tag::Byte(1));
            }
        }
    }

    /// Upstream `getUpdateTag`: the stored `item` and the `leech` flag.
    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let nbt = &event.entity.nbt;
        let leech = nbt.get(&"leech".into()).cloned().unwrap_or(Tag::Byte(0));
        let item = nbt
            .get(&"item".into())
            .cloned()
            .unwrap_or_else(|| Tag::Compound(Compound::new()));
        let mut tag = Compound::new();
        tag.insert("leech".into(), leech);
        tag.insert("item".into(), item);
        Some(tag)
    }
}

#[mod_api::horizon_part]
impl ItemPart for CrystallizedAmber {
    /// Upstream `CrystallizedAmberBlock.getStateForPlacement`: the placed
    /// amber is fossilized when its item carries
    /// `minecraft:block_entity_data` (the silk-touch drop's saved
    /// `item`/`leech`). The pin's `PlacementContext` carries only the
    /// `ItemKey`, so the carried `fossilized` state cannot be chosen at
    /// placement; this notice runs after the block and its stack data are
    /// placed, and the property write keeps the block entity.
    fn on_block_placed_by(&self, host: &mut dyn ServerHost, event: &mut OnBlockPlacedByEvent<'_>) {
        if !runtime::amber_placed_fossilized(&stack_component_ids(event.stack)) {
            return;
        }
        let Some(level) = level_in_place(&*host) else {
            return;
        };
        let placed = level
            .block(&*host, event.pos)
            .map(|key| key.id(&*host).to_owned())
            .unwrap_or_default();
        if placed != CRYSTALLIZED_AMBER {
            return;
        }
        let _ = host.set_block_property(event.pos, "fossilized", "true");
    }
}

/// The level the server ticks now (a block-entity tick is not told its level).
fn level_in_place(host: &dyn ServerHost) -> Option<LevelRef> {
    host.levels()
        .list_levels()
        .into_iter()
        .find(|level| level.in_place(host))
}

/// The gloomslate pot block, declared as content; this crate owns its block
/// entity and its one-slot container.
const GLOOMSLATE_POT: &str = "deeperdarker:gloomslate_pot";

/// The pot's block entity and container behaviour (slice 29), derived from the
/// upstream v1.4.1 `GloomslatePotBlock` / `GloomslatePotBlockEntity`: one
/// stored stack (`ContainerSingleItem.BlockContainerSingleItem`), inserted by a
/// use while the pot is empty or holds the same stack below max, reachable
/// through the container from every face, and never taken out by an
/// empty-hand click (upstream only wobbles there).
struct GloomslatePot;

/// The insert rule's view of one stack: its item id, a key for its component
/// patch (only compared for equality) and its count.
fn pot_stack(host: &dyn Host, stack: &ItemStack) -> runtime::PotStack {
    runtime::PotStack {
        id: stack.item().id(host).to_owned(),
        components: format!("{:?}", stack.components()),
        count: stack.count(),
    }
}

/// The direction of a clicked face, as vanilla's `BlockHitResult` computes it.
fn click_direction(face: [i32; 3]) -> Option<Direction> {
    match face {
        [0, -1, 0] => Some(Direction::Down),
        [0, 1, 0] => Some(Direction::Up),
        [0, 0, -1] => Some(Direction::North),
        [0, 0, 1] => Some(Direction::South),
        [-1, 0, 0] => Some(Direction::West),
        [1, 0, 0] => Some(Direction::East),
        _ => None,
    }
}

#[mod_api::horizon_part]
impl BlockPart for GloomslatePot {
    /// `GloomslatePotBlock.useItemOn`: while the pot is empty or holds the
    /// same stack below its max, one item moves from the hand into the pot's
    /// slot, the pot wobbles, plays its insert sound and awards the `used`
    /// stat. The dust-plume particles and the wobble's stored fields are
    /// recorded in `notes.md`.
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let held = click.stack?;
        let player = host.player(click.player)?;
        let level = host.level(click.dimension.key().id())?;
        let entity = host.block_entity(level, click.pos)?;
        let Ok(stored) = entity.item_slot(&*host, 0) else {
            return None;
        };
        let max = host.max_stack_size(held.item()).unwrap_or(64);
        let stored_rule = stored.as_ref().map(|stored| pot_stack(&*host, stored));
        let held_rule = pot_stack(&*host, held);
        if !runtime::pot_accepts(stored_rule.as_ref(), &held_rule, max) {
            return None;
        }
        let side = click_direction(click.hit.face)?;
        let mut one = held.clone();
        if one.set_count(1).is_err() {
            return None;
        }
        let inserted = host
            .transaction(|host, tx| {
                let container = level
                    .capability(host, &ITEMS, click.pos, Some(side))
                    .ok_or(())?;
                Ok::<u32, ()>(container.insert(host, tx, 0, &ItemResource::of(&one), 1))
            })
            .unwrap_or(0);
        if inserted == 0 {
            return None;
        }
        let creative = player.is_creative(&*host).unwrap_or(false);
        if runtime::pot_consumes_from_hand(creative)
            && let Some(living) = host.living(player.entity())
        {
            consume_one(host, living, click.hand, click.stack);
        }
        let at = click.pos.map(|at| f64::from(at) + 0.5);
        if let Some(block) = host.block_key(GLOOMSLATE_POT) {
            let _ = level.block_event(host, click.pos, block, 1, 0);
        }
        let count = runtime::pot_after_insert(stored_rule.as_ref(), &held_rule).count;
        let fill = count as f32 / max.max(1) as f32;
        let _ = level.play_sound(
            host,
            "minecraft:block.decorated_pot.insert",
            at,
            SoundSource::Blocks,
            1.0,
            0.7 + 0.5 * fill,
        );
        let affected = level.block_state(&*host, click.pos);
        let _ = level.game_event(
            host,
            "minecraft:block_change",
            at,
            GameEventContext {
                source_entity: Some(player.entity()),
                affected_state: affected,
            },
        );
        let _ = player.award_stat(host, StatType::Used, &held_rule.id, 1);
        Some(InteractionResult::Success)
    }

    /// `GloomslatePotBlock.useWithoutItem`: the pot wobbles negatively and
    /// plays its fail sound; it never takes the stored item out.
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let at = click.pos.map(|at| f64::from(at) + 0.5);
        let source = host.player(click.player).map(|player| player.entity());
        if let Some(level) = host.level(click.dimension.key().id()) {
            let _ = level.play_sound(
                host,
                "minecraft:block.decorated_pot.insert_fail",
                at,
                SoundSource::Blocks,
                1.0,
                1.0,
            );
            if let Some(block) = host.block_key(GLOOMSLATE_POT) {
                let _ = level.block_event(host, click.pos, block, 1, 1);
            }
            let state = level.block_state(&*host, click.pos);
            let _ = level.game_event(
                host,
                "minecraft:block_change",
                at,
                GameEventContext {
                    source_entity: source,
                    affected_state: state,
                },
            );
        }
        Some(InteractionResult::Success)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for GloomslatePot {
    // The container is declared on the block (`Registrar::block_container`)
    // and the item lives in the block entity's saved `Items`, so no Part hook
    // is needed for the stored stack.
}

/// The ancient vase block, declared as content; this crate owns its
/// experience drop.
const ANCIENT_VASE: &str = "deeperdarker:ancient_vase";

/// The ancient vase's experience drop (slice 35), derived from upstream
/// v1.4.1 `AncientVaseBlock.getExpDrop`: every break gives 0 to 3
/// experience, whatever the tool. The pin's `exp_drop` Part carries the
/// answer but lends no random source, so the draw is seeded from the block
/// position (`runtime::vase_experience`; recorded deviation in `notes.md`).
struct AncientVase;

#[mod_api::horizon_part]
impl BlockPart for AncientVase {
    fn exp_drop(&self, _level: &dyn LevelHost, event: &mut ExpDropEvent<'_>) -> Option<i32> {
        Some(runtime::vase_experience([
            event.pos.x,
            event.pos.y,
            event.pos.z,
        ]))
    }
}

/// The ancient compass's temple tracker (slice 37), from upstream v1.4.1
/// `AncientCompassItem.inventoryTick` + `TempleTracker`: a carried compass
/// without the `deeperdarker:temple_tracker` component searches the nearest
/// `#deeperdarker:ancient_temple` start once (radius 5) and keeps the answer
/// for good. Upstream gates the search on the Otherside dimension; that level
/// is not shipped, so the search runs in the player's own level (recorded
/// deviation in `notes.md`). The client needle property is not carried: the
/// compass model stays one generated model.
struct AncientCompassTracker;

/// The component descriptor of `deeperdarker:temple_tracker`, declared to the
/// game through the `component_types` hook (upstream
/// `DDDataComponents.TEMPLE_TRACKER`): upstream `TempleTracker`'s codec shape,
/// `{linked_pos: {dimension, pos}}`, the field absent when the tracker is
/// empty. The component's presence is the "searched once" bit the inventory
/// tick honours.
struct TempleTrackerComponent;

impl mod_api::Component for TempleTrackerComponent {
    /// The linked start (dimension, locate position); none for an empty tracker.
    type Value = Option<(String, [i32; 3])>;

    fn id(&self) -> &str {
        runtime::TEMPLE_TRACKER_COMPONENT
    }

    fn decode(&self, value: &Tag) -> Option<Self::Value> {
        let Tag::Compound(compound) = value else {
            return None;
        };
        let Some(Tag::Compound(linked)) = compound.get(&"linked_pos".into()) else {
            return Some(None);
        };
        let dimension = match linked.get(&"dimension".into()) {
            Some(Tag::String(id)) => id.to_string_lossy(),
            _ => return None,
        };
        let Some(Tag::List(list)) = linked.get(&"pos".into()) else {
            return None;
        };
        let mut pos = [0i32; 3];
        let mut ints = list.iter();
        for out in &mut pos {
            let Tag::Int(value) = ints.next()? else {
                return None;
            };
            *out = *value;
        }
        if ints.next().is_some() {
            return None;
        }
        Some(Some((dimension, pos)))
    }

    fn encode(&self, value: Self::Value) -> Tag {
        let mut compound = Compound::new();
        if let Some((dimension, pos)) = value {
            let mut linked = Compound::new();
            linked.insert("dimension".into(), Tag::String(dimension.as_str().into()));
            linked.insert(
                "pos".into(),
                Tag::List(pos.iter().map(|&v| Tag::Int(v)).collect()),
            );
            compound.insert("linked_pos".into(), Tag::Compound(linked));
        }
        Tag::Compound(compound)
    }
}

/// The tracker a held stack carries, as the readout names it.
fn temple_tracker_of(stack: &ItemStack) -> runtime::TempleTracker {
    match stack.get(&TempleTrackerComponent) {
        None => runtime::TempleTracker::Untracked,
        Some(None) => runtime::TempleTracker::Empty,
        Some(Some((dimension, pos))) => runtime::TempleTracker::Linked { dimension, pos },
    }
}

/// The `player_set_inventory_slot` number for `inventory_tick`'s slot (the
/// numbers `ItemPlace::PlayerSlot` takes): 0..=35 as they are, the armour's
/// 100..=103 as 36..=39 and the off hand's -106 as 40 (the `evilcraft` map).
fn inventory_slot(slot: i32) -> Option<u32> {
    match slot {
        0..=35 => u32::try_from(slot).ok(),
        100..=103 => u32::try_from(slot - 64).ok(),
        -106 => Some(40),
        _ => None,
    }
}

#[mod_api::horizon_part]
impl ItemPart for AncientCompassTracker {
    /// `AncientCompassItem.inventoryTick`: the search runs once per stack and
    /// its answer is written back into the slot, empty when no temple starts
    /// (upstream writes `TempleTracker.empty()` too).
    fn inventory_tick(&self, host: &mut dyn ServerHost, event: &mut InventoryTickEvent<'_>) {
        if event.stack.get(&TempleTrackerComponent).is_some() {
            return;
        }
        let Some(player) = host.players().acting_player() else {
            return;
        };
        let Some(level) = player.level(&*host) else {
            return;
        };
        let Some(origin) = player.entity().block_position(&*host) else {
            return;
        };
        let found = level.find_nearest_structure(
            &*host,
            runtime::ANCIENT_TEMPLE_TAG,
            StructureSearch::new(origin, runtime::TEMPLE_SEARCH_RADIUS),
        );
        let dimension = level.dimension().id(&*host).unwrap_or_default();
        let linked = found.map(|start| (dimension, start.position));
        let mut stack = event.stack.clone();
        if stack.set(&TempleTrackerComponent, linked).is_err() {
            return;
        }
        let Some(slot) = inventory_slot(event.slot) else {
            return;
        };
        let _ = player.update_inventory_slot(host, slot, stack);
    }
}

/// Reply to a command's source (the swapped-in player).
fn feedback(host: &mut dyn ServerHost, line: &str) {
    let _ = host.commands().feedback(Text::literal(line));
}

/// The component ids of a stack's patch (the 26.3 component keys).
fn stack_component_ids(stack: &ItemStack) -> Vec<String> {
    let Some(components) = stack.components() else {
        return Vec::new();
    };
    components
        .as_nbt()
        .keys()
        .map(|key| key.to_string_lossy())
        .collect()
}

/// The stack's own `minecraft:enchantments` component as (id, level) pairs.
/// The 26.3 component is a plain id-to-level compound
/// (`{"minecraft:protection": 4}`); an absent patch or component is empty.
fn stack_enchantments(stack: &ItemStack) -> Vec<(String, u32)> {
    let Some(components) = stack.components() else {
        return Vec::new();
    };
    let Some(Tag::Compound(entries)) = components
        .as_nbt()
        .iter()
        .find_map(|(key, tag)| (key.to_string_lossy() == "minecraft:enchantments").then_some(tag))
    else {
        return Vec::new();
    };
    entries
        .iter()
        .filter_map(|(id, level)| match level {
            Tag::Int(level) if *level > 0 => Some((id.to_string_lossy(), *level as u32)),
            _ => None,
        })
        .collect()
}

/// The sonorous staff's sonic boom (slice 23), derived from upstream v1.4.1
/// `SonorousStaffItem.releaseUsing`: a ray from the eye along the facing, hurt
/// with the charge-scaled damage and quadratic drop-off, knockback, and a
/// 20-tick cooldown. Slice 32 reads the `deeperdarker:volume` /
/// `deeperdarker:reverberation` levels off the stack (their declarations are
/// carried content) instead of pinning them to 0.
struct SonorousStaff;

#[mod_api::horizon_part]
impl ItemPart for SonorousStaff {
    /// `SonorousStaffItem.getUseDuration` is 72000: the staff is used until it
    /// is let go. The item is a mod item with no vanilla use of its own, so the
    /// engine starts that use on a right click.
    fn use_duration(&self, _host: &dyn Host, event: &mut UseDurationEvent<'_>) {
        event.duration = runtime::SONOROUS_USE_DURATION;
    }

    /// `SonorousStaffItem.getUseAnimation` is `UseAnim.BOW`.
    fn use_animation(&self, _host: &dyn mod_api::ClientHost, event: &mut UseAnimationEvent<'_>) {
        *event.animation = UseAnimation::Bow;
    }

    /// `SonorousStaffItem.releaseUsing`: for each cell of the ray, stop at an
    /// occluding block, else hurt every living entity in the cell's
    /// 0.4-inflated box and push it along the facing.
    fn release_using(&self, host: HostSide<'_>, event: &mut ReleaseUsingEvent<'_>) {
        let HostSide::Server(host) = host else {
            return;
        };
        // Upstream acts only for a Player: Horizon passes `None` for the
        // acting player (their PlayerRef is swapped in) and an id for a mob.
        if event.entity.is_some() {
            return;
        }
        let Some(player) = host.players().acting_player() else {
            return;
        };
        let Some(dimension) = player.dimension(&*host) else {
            return;
        };
        let Some(level) = host.level(&dimension.to_string()) else {
            return;
        };
        let me = player.entity();
        let Some(eye) = me.eye_position(&*host) else {
            return;
        };
        let Some(rotation) = me.rotation(&*host) else {
            return;
        };
        let facing = runtime::look_vector(rotation[0], rotation[1]);
        let time_used =
            runtime::sonorous_time_used(runtime::SONOROUS_USE_DURATION, event.time_left);
        // `stack.getEnchantmentLevel(lookup.getOrThrow(DDEnchantments.VOLUME / REVERBERATION))`:
        // start from the stack's own `minecraft:enchantments` component, then
        // let the pin's get_enchantment_level_for listeners adjust it.
        let mut levels = ItemEnchantments::default();
        for (id, level) in stack_enchantments(event.stack) {
            if let Ok(id) = Identifier::parse(&id) {
                levels.set(id, level);
            }
        }
        host.enchantment_level_for(me, None, event.stack, None, &mut levels);
        let entries: Vec<(String, u32)> = levels
            .iter()
            .map(|(id, level)| (id.to_string(), level))
            .collect();
        let (volume, reverberation) = runtime::sonorous_levels(&entries);
        let damage = runtime::sonorous_damage(volume, time_used);
        let range = runtime::sonorous_range(reverberation, time_used);
        for step in 0..range {
            let cell = runtime::sonorous_scan_cell(eye, facing, step);
            let Some(state) = level.block_state(&*host, cell) else {
                break;
            };
            let occludes = {
                let facts: &dyn Host = &*host;
                let states = facts.block_states();
                let name = states.name(state.block()).unwrap_or_default();
                // The pin exposes no `canOcclude`; an opaque full cube is the
                // closest fact (non-full occluders like slabs do not stop it).
                !runtime::is_air_block(name) && states.is_solid_render(state).unwrap_or(true)
            };
            if occludes {
                break;
            }
            let [min, max] = runtime::sonorous_cell_box(cell);
            let Some(targets) = level.entities_in(&*host, min, max) else {
                continue;
            };
            for target in targets {
                if target == me {
                    continue;
                }
                let Some(living) = host.living(target) else {
                    continue;
                };
                let amount = runtime::sonorous_cell_damage(damage, step, range);
                let _ = target.hurt(
                    host,
                    runtime::SONOROUS_DAMAGE_TYPE,
                    amount as f32,
                    Some(me),
                    Some(me),
                );
                let resistance = living
                    .attribute_value(&*host, "minecraft:knockback_resistance")
                    .unwrap_or(0.0);
                let _ = target.push(host, runtime::sonorous_knockback(facing, resistance));
            }
        }
        let group = host.item_cooldown_group(event.stack);
        let _ = player.set_item_cooldown(host, &group, runtime::SONOROUS_COOLDOWN_TICKS);
        // `stack.hurtAndBreak(1, player, slot)`: the release hook names no
        // hand, so damage the hand that holds the staff (a no-op in creative).
        let hand = if host
            .living(me)
            .and_then(|living| living.hand_item(&*host, Hand::Main))
            .is_some_and(|stack| stack.item() == event.stack.item())
        {
            EquipmentSlot::MainHand
        } else {
            EquipmentSlot::OffHand
        };
        if let Some(living) = host.living(me) {
            let _ = living.hurt_and_break(host, hand, 1);
        }
        // Not carried: the staff's own sound event (the port ships no sounds)
        // and the `ITEM_USED` stat award; the client particle trail.
    }
}

/// The warden helmet's effect clearing (slice 24), from upstream v1.4.1
/// `WardenArmorItem.inventoryTick`: a worn helmet removes blindness and
/// darkness from its wearer every tick. `inventory_tick` runs for every
/// carried stack, so the head slot is the guard.
struct WardenHelmet {
    /// The effect keys, resolved once at registration.
    cleared: Vec<EffectKey>,
}

#[mod_api::horizon_part]
impl ItemPart for WardenHelmet {
    fn inventory_tick(&self, host: &mut dyn ServerHost, event: &mut InventoryTickEvent<'_>) {
        if !runtime::warden_helmet_covers_slot(event.slot) {
            return;
        }
        let Some(player) = host.players().acting_player() else {
            return;
        };
        let Some(living) = host.living(player.entity()) else {
            return;
        };
        for effect in &self.cleared {
            living.remove_effect(host, *effect);
        }
    }
}

/// The resonarium armor's enchantment veto (slice 36), from upstream v1.4.1
/// `ResonariumArmorItem.supportsEnchantment`: the enchantments in the carried
/// `#deeperdarker:resonarium_excludes` tag are refused on the four armor
/// pieces (`Some(false)`); every other pair falls through to vanilla's
/// supported-items list (`None`), so a non-excluded enchantment is still
/// limited by what vanilla allows on the item. The pin resolves each pair once
/// when parts install and `/enchant`, both anvil paths and enchantment
/// selection read the stored answer.
struct EnchantVeto {
    /// The piece this part is attached to (one instance per armor piece).
    item: &'static str,
}

#[mod_api::horizon_part]
impl ItemPart for EnchantVeto {
    fn supports_enchantment(
        &self,
        _host: &dyn Host,
        event: &mut SupportsEnchantmentEvent<'_>,
    ) -> Option<bool> {
        runtime::resonarium_enchant_support(self.item, event.enchantment)
    }
}

/// The soul elytra's boost key (slice 25), from upstream v1.4.1
/// `SoulElytraItem` / `SoulElytraBoostPacket`: a press while gliding with the
/// soul elytra worn gives the firework boost and starts the 600-tick cooldown.
/// The key's client half asks the server over this mod's own payload channel;
/// the server applies the boost. The pin's `player_elytra_boost` is a notice
/// fired after a rocket already boosted a gliding player and carries no
/// writable state, so it cannot be the trigger (recorded in `notes.md`).
///
/// The client half: consume the boost key's click and ask the server.
fn soul_elytra_client_tick(host: &mut dyn ClientHost) {
    if !host.playing() || !host.consume_click(MOD_ID, runtime::SOUL_ELYTRA_KEY) {
        return;
    }
    let id = PayloadId(runtime::SOUL_ELYTRA_PAYLOAD.to_owned());
    let _ = host.send_payload_to_server(&id, PayloadBytes(Vec::new()));
}

/// The boost key's server half: the payload handler.
struct BoostPayload;

impl IPayloadHandler for BoostPayload {
    fn handle(
        &self,
        _payload: PayloadBytes,
        context: &mut dyn IPayloadContext,
    ) -> Result<(), PayloadHandleError> {
        let Ok(player) = context.player() else {
            return Ok(());
        };
        let Ok(host) = context.server_host() else {
            return Ok(());
        };
        apply_soul_elytra_boost(host, player);
        Ok(())
    }
}

/// Apply one tick of the rocket boost and start the cooldown when the press
/// may act: gliding, soul elytra worn, no cooldown.
fn apply_soul_elytra_boost(host: &mut dyn ServerHost, player: PlayerRef) {
    let Some(living) = host.living(player.entity()) else {
        return;
    };
    let Some(chest) = living.equipment(&*host, EquipmentSlot::Chest) else {
        return;
    };
    let worn = chest.item().id(&*host);
    let gliding = living.is_gliding(&*host).unwrap_or(false);
    let group = host.item_cooldown_group(&chest);
    let on_cooldown = player.has_item_cooldown(&*host, &group).unwrap_or(true);
    if !runtime::soul_elytra_boosts(gliding, &worn, on_cooldown) {
        return;
    }
    let Some(rotation) = player.entity().rotation(&*host) else {
        return;
    };
    let Some(velocity) = player.entity().velocity(&*host) else {
        return;
    };
    let look = runtime::look_vector(rotation[0], rotation[1]);
    if player.set_velocity(host, runtime::rocket_boost(velocity, look)) {
        let _ = player.set_item_cooldown(host, &group, runtime::SOUL_ELYTRA_COOLDOWN_TICKS);
    }
}

/// The registry keys the slice's rules resolve once at registration.
struct Ids {
    /// The four resonarium armor pieces, in `runtime::RESONARIUM_ARMOR` order.
    resonarium_armor: Vec<ItemKey>,
    /// The parsed `#deeperdarker:resonarium_excludes` enchantment ids.
    resonarium_excludes: Vec<Identifier>,
}

static IDS: OnceLock<Ids> = OnceLock::new();

/// The resonarium pieces worn by the last armor-damaging hit, handed from
/// `armor_hurt` (which sees the worn pieces) to `living_damage_pre` (which
/// sees the hit's post-armor damage but no entity equipment). Both run for the
/// same hit on the server thread, and the entry is consumed on read.
static WORN_RESONARIUM: Mutex<Option<(u32, u8)>> = Mutex::new(None);

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    /// Declare the sculk jaw block entity type and attach its Part.
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        let kind = r.declare_block_entity_type("sculk_jaw", vec![SCULK_JAW.to_owned()]);
        if let Err(error) = r.attach_block_entity_part(&kind, "sculk_jaw", Arc::new(SculkJaw)) {
            eprintln!("Deeper and Darker: the sculk jaw block-entity part was refused: {error}");
        }
        let amber =
            r.declare_block_entity_type("crystallized_amber", vec![CRYSTALLIZED_AMBER.to_owned()]);
        if let Err(error) =
            r.attach_block_entity_part(&amber, "crystallized_amber", Arc::new(CrystallizedAmber))
        {
            eprintln!(
                "Deeper and Darker: the crystallized amber block-entity part was refused: {error}"
            );
        }
        let amber_item = r.item_key("deeperdarker:crystallized_amber");
        let _ = AMBER_ITEM.set(amber_item);
        // The amber item's Part sets the placed state from the carried data
        // (`on_block_placed_by`); the block entity Part above runs the rule.
        r.item_part(amber_item, CrystallizedAmber);
        // The gloomslate pot: its own block entity and a one-slot container
        // (upstream `ContainerSingleItem.BlockContainerSingleItem`, every face
        // reaching slot 0 with insert and take allowed, no menu).
        let pot = r.block_key(GLOOMSLATE_POT);
        r.block_part(pot, GloomslatePot);
        let pot_kind =
            r.declare_block_entity_type("gloomslate_pot", vec![GLOOMSLATE_POT.to_owned()]);
        if let Err(error) =
            r.attach_block_entity_part(&pot_kind, "gloomslate_pot", Arc::new(GloomslatePot))
        {
            eprintln!(
                "Deeper and Darker: the gloomslate pot block-entity part was refused: {error}"
            );
        }
        r.block_container(
            &pot,
            ModContainer {
                slots: 1,
                faces: [vec![0], vec![0], vec![0], vec![0], vec![0], vec![0]],
                inputs: vec![0],
                outputs: vec![0],
                menu: None,
                // The pot has no direction property: its one slot is on every face.
                facing: None,
            },
        );
        // The ancient vase's own Part: only its experience drop (the jar has
        // no block entity or container for it).
        let vase = r.block_key(ANCIENT_VASE);
        r.block_part(vase, AncientVase);
        let staff = r.item_key("deeperdarker:sonorous_staff");
        r.item_part(staff, SonorousStaff);
        let compass = r.item_key(runtime::ANCIENT_COMPASS);
        r.item_part(compass, AncientCompassTracker);
        let helmet = r.item_key("deeperdarker:warden_helmet");
        let cleared = runtime::WARDEN_HELMET_CLEARED_EFFECTS
            .iter()
            .map(|id| r.effect_key(id))
            .collect();
        r.item_part(helmet, WardenHelmet { cleared });
        let resonarium_armor: Vec<ItemKey> = runtime::RESONARIUM_ARMOR
            .iter()
            .map(|id| r.item_key(id))
            .collect();
        // The item-side enchantment veto on each resonarium piece
        // (`supports_enchantment`, upstream `ResonariumArmorItem`).
        for (piece, id) in resonarium_armor
            .iter()
            .zip(runtime::RESONARIUM_ARMOR.iter().copied())
        {
            r.item_part(*piece, EnchantVeto { item: id });
        }
        let resonarium_excludes = runtime::RESONARIUM_EXCLUDES
            .iter()
            .filter_map(|id| Identifier::parse(id).ok())
            .collect();
        let ids = Ids {
            resonarium_armor,
            resonarium_excludes,
        };
        let _ = IDS.set(ids);
        r.register_key_mapping(
            KeyRegistration::new(runtime::SOUL_ELYTRA_KEY, runtime::SOUL_ELYTRA_KEY_DEFAULT)
                .label("key.deeperdarker.boost")
                .category("key.categories.deeperdarker"),
        );
        r.payload_handlers().registrar("1").play_to_server(
            PayloadId(runtime::SOUL_ELYTRA_PAYLOAD.to_owned()),
            Arc::new(BoostPayload),
        );
    }

    /// The boost key's client half (slice 25): consume the click and ask the
    /// server; the server owns the boost and the cooldown.
    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        soul_elytra_client_tick(host);
    }

    /// Declare this crate's item component before content loads: the game
    /// registers `deeperdarker:temple_tracker` as a persistent component, so
    /// commands can name it and it travels with the stack.
    fn component_types(&self, _context: &RegistrationContext, event: &mut ComponentTypesEvent<'_>) {
        event
            .types
            .push(runtime::TEMPLE_TRACKER_COMPONENT.to_owned());
    }

    /// `/deeperdarker compass [nonce]`: the held ancient compass's tracker,
    /// and for a linked one the needle bearing and distance from the player.
    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        event
            .commands
            .push(Command::new("deeperdarker compass [nonce:word]"));
    }

    /// The readout the harness parses: the tracker line, with an optional
    /// nonce so a run can tell a fresh reply from an older one.
    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        let invocation = event.command;
        let literals: Vec<&str> = invocation.literals.iter().map(String::as_str).collect();
        if literals.as_slice() != ["deeperdarker", "compass"] {
            return Flow::Continue;
        }
        let nonce = match invocation.argument("nonce") {
            Some(CommandArgumentValue::String(word)) => format!(" nonce={word}"),
            _ => String::new(),
        };
        let Some(player) = invocation.player() else {
            feedback(host, "deeperdarker: the compass readout needs a player");
            return Flow::Cancel;
        };
        let Some(uuid) = player.entity().uuid(host) else {
            feedback(
                host,
                &format!("deeperdarker: the player is unavailable{nonce}"),
            );
            return Flow::Cancel;
        };
        let held = ItemPlace::PlayerHand {
            player: uuid,
            hand: Hand::Main,
        };
        let Some(stack) = held.stack(host) else {
            feedback(
                host,
                &format!("deeperdarker: hold an ancient compass{nonce}"),
            );
            return Flow::Cancel;
        };
        if stack.item().id(&*host) != runtime::ANCIENT_COMPASS {
            feedback(
                host,
                &format!("deeperdarker: hold an ancient compass{nonce}"),
            );
            return Flow::Cancel;
        }
        let dimension = player
            .level(&*host)
            .and_then(|level| level.dimension().id(&*host))
            .unwrap_or_default();
        let line = runtime::compass_readout(
            &temple_tracker_of(&stack),
            &dimension,
            invocation.position,
            invocation.rotation[0],
        );
        feedback(host, &format!("deeperdarker: {line}{nonce}"));
        Flow::Cancel
    }

    /// `ResonariumArmorItem.supportsEnchantment`: the excluded enchantments
    /// never take effect on resonarium armor. The pin has no item-side
    /// enchant application veto (`/enchant` writes the component directly),
    /// so the exclusion is applied at the gameplay read: a level the stack
    /// carries reads as 0. The blocked command refusal is in `notes.md`.
    fn get_enchantment_level(&self, event: &mut GetEnchantmentLevelEvent<'_>) {
        let Some(ids) = IDS.get() else {
            return;
        };
        if !ids.resonarium_armor.contains(&event.stack.item()) {
            return;
        }
        for id in &ids.resonarium_excludes {
            event.enchantments.set(id.clone(), 0);
        }
    }

    /// `DeeperDarkerEvents.armorHurtEvent`: resonarium armor never takes
    /// durability damage. The pin hands each wearing piece's entry with a
    /// writable `new_damage` (0 means none; Unbreaking applies after). Those
    /// entries are also this hit's only readable list of worn resonarium
    /// pieces: `living_damage_pre` gets the damage but no equipment, so the
    /// count is handed over here.
    fn armor_hurt(&self, host: &mut dyn ServerHost, event: &mut ArmorHurtEvent<'_>) -> Flow {
        let mut worn = 0u8;
        for entry in event.entries.iter_mut() {
            let id = entry.stack.item().id(&*host);
            if runtime::is_resonarium_armor(&id) {
                worn = worn.saturating_add(1);
            }
            entry.new_damage = runtime::armor_hurt_new_damage(&id, entry.new_damage);
        }
        *WORN_RESONARIUM.lock().expect("lock poisoned") = Some((event.entity, worn));
        Flow::Continue
    }

    /// `DeeperDarkerEvents.livingDamageEvent`: each worn resonarium piece
    /// takes a quarter of the hit's post-armor damage. The pin's
    /// `living_damage_pre` is NeoForge's `LivingDamageEvent.Pre`, after armor,
    /// enchantments and mob effects, with a writable `new_damage`; the worn
    /// count comes from this same hit's `armor_hurt`. The manual armor wear
    /// (`hurtAndBreak(original / 2)` per piece) has no living write on this
    /// hook's level host and is recorded blocked in `notes.md`.
    fn living_damage_pre(
        &self,
        _level: &mut dyn LevelRandomHost,
        event: &mut mod_api::LivingDamagePreEvent<'_>,
    ) {
        let handoff = WORN_RESONARIUM.lock().expect("lock poisoned").take();
        let worn_by = u32::try_from(event.entity).ok();
        let pieces = match handoff {
            Some((entity, pieces)) if Some(entity) == worn_by => usize::from(pieces),
            _ => 0,
        };
        if pieces == 0 {
            return;
        }
        let reduced = runtime::resonarium_reduced_damage(event.container.new_damage(), pieces);
        event.container.set_new_damage(reduced);
    }

    /// `DeeperDarkerEvents.breakEvent` for a fossilized crystallized amber:
    /// without silk touch it drops its stored loot (popped by the amber's
    /// `on_destroyed_by_player`) instead of the block, so the block's own
    /// carried drop is cleared; with silk touch the amber item drops carrying
    /// the saved `item`/`leech` as `minecraft:block_entity_data` (upstream's
    /// `BlockItem.setBlockEntityData`), so a placed-back amber restores it.
    fn block_drops(&self, level: &dyn LevelHost, event: &mut BlockDropsEvent<'_>) -> Flow {
        if level.state_block(event.state) != Some(CRYSTALLIZED_AMBER) {
            return Flow::Continue;
        }
        let fossilized = level.state_property(event.state, "fossilized") == Some("true");
        match runtime::amber_break_action(fossilized, silk_touch_on(event.tool)) {
            runtime::AmberBreak::Block => {}
            runtime::AmberBreak::Stored => event.drops.clear(),
            runtime::AmberBreak::SilkData => {
                let Some(entity) = event.block_entity else {
                    return Flow::Continue;
                };
                let Some(saved) = level.block_entity_data(entity) else {
                    return Flow::Continue;
                };
                let Some(amber) = AMBER_ITEM.get().copied() else {
                    return Flow::Continue;
                };
                let Some(mut stack) = ItemStack::new(amber, 1) else {
                    return Flow::Continue;
                };
                let _ = stack.apply_components(&amber_data_patch(&saved));
                let centre = [
                    f64::from(event.pos.x) + 0.5,
                    f64::from(event.pos.y) + 0.5,
                    f64::from(event.pos.z) + 0.5,
                ];
                let (position, velocity, pickup_delay) = match event.drops.first() {
                    Some(drop) => (drop.position, drop.velocity, drop.pickup_delay),
                    None => (centre, [0.0; 3], 10),
                };
                event.drops.clear();
                event.drops.push(mod_api::ItemDrop::new(
                    stack,
                    position,
                    velocity,
                    pickup_delay,
                ));
            }
        }
        Flow::Continue
    }

    /// `WardenHeartItem.useOn`: a Heart of the Deep clicked against a
    /// block tries to spawn the portal in the empty interior cell on the
    /// clicked face. On success the heart is consumed (survival) and the
    /// click is claimed; on failure nothing happens.
    fn use_item_on_block(&self, host: HostSide<'_>, event: &mut UseItemOnBlockEvent<'_>) -> Flow {
        if event.phase != UsePhase::ItemBeforeBlock {
            return Flow::Continue;
        }
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let click = event.click;
        let Some(stack) = click.stack else {
            return Flow::Continue;
        };
        if !is_heart(&stack.item().id(&*host)) {
            // Slices 4-5: an axe strips an echo log/wood or a blooming
            // stem into its stripped form (the pin has no content strip
            // mapping for mod blocks). The heart branch keeps priority.
            if runtime::is_axe(&stack.item().id(&*host)) && strip_wood_block(host, click) {
                *event.cancellation_result = InteractionResult::SuccessServer;
                return Flow::Cancel;
            }
            return Flow::Continue;
        }
        // Upstream only forms portals in the Overworld and the Otherside;
        // this slice has no Otherside level, so the Overworld is the
        // expressible half.
        if click.dimension.key().id() != "minecraft:overworld" {
            return Flow::Continue;
        }
        let Some(level) = host.level(click.dimension.key().id()) else {
            return Flow::Continue;
        };
        let face = click.hit.face;
        let at = [
            click.pos[0] + face[0],
            click.pos[1] + face[1],
            click.pos[2] + face[2],
        ];
        let classify = |pos: [i32; 3]| -> Cell {
            let Some(state) = level.block_state(&*host, pos) else {
                return Cell::Other;
            };
            let facts: &dyn mod_api::Host = &*host;
            let states = facts.block_states();
            match states.name(state.block()) {
                Ok(name) if name == runtime::FRAME_BLOCK => Cell::Frame,
                Ok(name) if name == "minecraft:air" || name == "minecraft:cave_air" => Cell::Empty,
                _ => Cell::Other,
            }
        };
        let Some(geom) = find_portal(at, &classify) else {
            return Flow::Continue;
        };
        if !fill_portal(host, level, &geom) {
            return Flow::Continue;
        }
        // Survival consumption, as upstream (`setItemInHand(EMPTY)` for a
        // stack of one — the heart stacks to 1).
        let creative = host
            .player(click.player)
            .and_then(|player| player.is_creative(&*host))
            .unwrap_or(false);
        if !creative
            && let Some(player) = host.player(click.player)
            && let Some(living) = host.living(player.entity())
        {
            consume_one(host, living, click.hand, click.stack);
        }
        *event.cancellation_result = InteractionResult::SuccessServer;
        Flow::Cancel
    }
}

/// Place `otherside_portal[axis=...]` in every interior cell of `geom`.
fn fill_portal(host: &mut dyn ServerHost, level: LevelRef, geom: &PortalGeom) -> bool {
    let Some(block) = host.block_key(runtime::PORTAL_BLOCK) else {
        return false;
    };
    let Some(default) = host.block_state_default(block) else {
        return false;
    };
    let facts: &dyn mod_api::Host = &*host;
    let states = facts.block_states();
    let Ok(state) = default.with(&states, "axis", geom.axis.property()) else {
        return false;
    };
    let mut placed = true;
    for pos in geom.cells() {
        if level.set_block(host, pos, state, update_flags()).is_err() {
            placed = false;
        }
    }
    placed
}

/// Axe strip (slices 4-5): replace the clicked echo log/wood or
/// blooming stem block with its stripped form, preserving `axis`
/// where the template carries one (the stem's pipe properties reset
/// to the stripped form's defaults). Returns `false` when the clicked
/// block is not strippable. Deviation from vanilla axe use: no tool
/// wear or sound is applied (the hook replaces the block and claims
/// the click before the vanilla axe action runs).
fn strip_wood_block(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> bool {
    let Some(level) = host.level(click.dimension.key().id()) else {
        return false;
    };
    let Some(state) = level.block_state(&*host, click.pos) else {
        return false;
    };
    let facts: &dyn mod_api::Host = &*host;
    let states = facts.block_states();
    let Ok(name) = states.name(state.block()) else {
        return false;
    };
    let Some(target) = runtime::strip_target(name) else {
        return false;
    };
    let Some(block) = host.block_key(target) else {
        return false;
    };
    let Some(default) = host.block_state_default(block) else {
        return false;
    };
    let stripped = match state.property(&states, "axis") {
        Ok(Some(axis)) => default.with(&states, "axis", axis).unwrap_or(default),
        _ => default,
    };
    level
        .set_block(host, click.pos, stripped, update_flags())
        .is_ok()
}

/// Block-update flags for a portal fill (notify neighbours, no re-render
/// semantics beyond the game's normal sync).
fn update_flags() -> BlockUpdateFlags {
    BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS
}

/// Take one of `stack` from `hand`; an emptied hand becomes empty.
fn consume_one(
    host: &mut dyn ServerHost,
    living: mod_api::LivingRef,
    hand: Hand,
    stack: Option<&mod_api::ItemStack>,
) {
    let Some(stack) = stack else {
        return;
    };
    let left = stack.count().saturating_sub(1);
    let held = if left == 0 {
        None
    } else {
        let mut held = stack.clone();
        if held.set_count(left).is_err() {
            return;
        }
        Some(held)
    };
    let _ = living.set_hand_item(host, hand, held);
}

/// The block state at `pos` as a string id, for tests and debugging glue.
#[allow(dead_code)]
fn state_id(host: &dyn ServerHost, state: BlockState) -> String {
    host.block_state_string(state).unwrap_or_default()
}
