//! The world click / break family — the port of production's
//! interaction receivers (hooks.rs 4648–4766, 5330–5450, 5710–
//! 5950, pin 441f49d5), with the reshapes the new API forces
//! recorded here and in BEHAVIOR2-REPORT.md:
//!
//! - Two production receivers land on the one `right_click_block`:
//!   the v2 block-entity use (server) runs first; a `Pass` outcome
//!   (or no use hook) falls through to the simple `use_block`
//!   dispatch, as the two hooks coexisted in the game. The client
//!   side runs only the simple dispatch (v2 was a server hook).
//! - The block-entity access production's `with_block_entity`
//!   seam provided is rebuilt on `BlockEntityRef`: data through
//!   `data()` / `replace_data`, items read slot by slot until the
//!   host refuses (there is no slot-count read), changed slots
//!   written back in one transaction, and the `pluto:menu_data`
//!   IntArray mirrored into the data slots, as production's
//!   conversion did. `block_entity_sync` follows, as it did.
//! - A use outcome's `give` stacks go through `PlayerRef::give_stack`
//!   (which is `/give` itself: overflow is thrown by the game);
//!   production handed the *leftover* to a summon at the player's
//!   feet. On a refusal the whole stack is spawned at the player's
//!   position instead — the leftover granularity is lost, recorded.
//! - `entity_interact` names no player on this API (production read
//!   the acting player), so both dispatches run with `player: None`
//!   and the on-entity actions, which production applied through
//!   the named player, are counted and dropped with a log line.
//!   A handled interaction answers `InteractionResult::Fail` —
//!   production's Cancel ("nothing happens and the click ends").
//! - `break_block` names neither player nor dimension. The breaker
//!   is the sole logged-in player (single-player worlds name the
//!   breaker exactly; a LAN guest's break is dispatched with
//!   `player: None`, which the pure contexts allow). The mined
//!   block entity is read directly off the still-standing block —
//!   production read it through the break-context pack seam at the
//!   same moment. The experience half production sampled on the
//!   removal path (its `block_exp` LevelHost hook) is folded into
//!   this event, which carries `exp_to_drop`; the breaker note
//!   that only fed that hook is gone with it. There is no
//!   `left_click_block` dig-face problem after all: the receiver
//!   exists (generated trait L2338), so LAST_DIG_FACE is recorded
//!   exactly as production recorded it.
//! - `player_fish` names no hand: the hand is the one holding a
//!   fishing rod (off hand only when it holds the rod and the main
//!   hand does not), defaulting to the main hand, whose stack is
//!   read either way — production read the named hand's stack
//!   unconditionally.
//! - `player_break_speed`'s `state` is a state *index*, unusable
//!   directly; the block is re-read from the level at `pos`. The
//!   blast resistance production took from the block-facts pack
//!   transport (None before its first load) comes from
//!   `block_state_explosion_resistance` (vocab
//!   `src/host/block_states.rs:136`) — a real route the old host
//!   lacked. `requires_tool` has no equivalent and stays None.
//!   The dispatch runs under a tags-only WorldOps, production's
//!   ReadOnlyTags shape. Client side: production's hook was a
//!   read-only host hook on both sides in principle, but every
//!   fact here is read through server handles; the client side is
//!   left unimplemented and recorded.

use std::cell::{Cell, RefCell};
use std::sync::Mutex;

use mod_api::HostBlockStates as _;
use mod_api::HostTransaction as _;

use super::{convert, entities, entity_actions, keys, lifecycle, player_ops, scope, world};
use crate::pure::base::action_result::ActionResult;
use crate::pure::base::{Nbt, NbtCompound};
use crate::pure::block_api_v1::Direction as PureDirection;
use crate::pure::block_entity_api_v1::{BlockEntityTypeRegistry, ItemSlot};
use crate::pure::entity_events_v1;
use crate::pure::events_interaction_v0::{
    self as interaction, BlockBreakContext, BlockExperienceContext, DiggingFacts, DiggingPlayer,
    FishingContext, Hand as PureHand, InteractEntityContext, UseItemContext, UseItemOnEntityContext,
};
use crate::pure::player_api::{ServerPlayer, StackData};
use crate::pure::world_api_v1::{self, BlockState as PureBlockState, WorldOps};

/// The dimension id string of a click's dimension
/// (`horizon_core::Dimension`, vocab `src/world/dimension.rs` via
/// `LevelKey`'s Display).
pub fn dimension_id(dimension: mod_api::LevelDimension) -> String {
    match dimension {
        mod_api::LevelDimension::Overworld => "minecraft:overworld".to_owned(),
        mod_api::LevelDimension::Nether => "minecraft:the_nether".to_owned(),
        mod_api::LevelDimension::End => "minecraft:the_end".to_owned(),
        mod_api::LevelDimension::Custom(key) => key.to_string(),
    }
}

static LAST_DIG_FACE: Mutex<Option<[i32; 3]>> = Mutex::new(None);

/// `left_click_block`: production only recorded the dig face for
/// the break context that follows.
pub fn left_click_block(
    _host: &mut dyn mod_api::ServerHost,
    event: &mut mod_api::LeftClickBlockEvent,
) -> mod_api::Flow {
    if let Ok(mut face) = LAST_DIG_FACE.lock() {
        *face = Some(event.face);
    }
    mod_api::Flow::Continue
}

fn last_dig_face() -> Option<PureDirection> {
    LAST_DIG_FACE
        .lock()
        .ok()
        .and_then(|face| *face)
        .and_then(PureDirection::from_offset)
}

/// A player's inventory as a slot map, with the selected (main
/// hand) and off-hand stacks read out of it.
fn hand_stacks(
    host: &dyn mod_api::Host,
    player: mod_api::PlayerRef,
) -> (Option<StackData>, Option<StackData>) {
    let slots: std::collections::BTreeMap<u32, mod_api::ItemStack> =
        player.inventory_slots(host).unwrap_or_default().into_iter().collect();
    let main = player
        .selected_slot(host)
        .and_then(|selected| slots.get(&(selected as u32)))
        .map(|stack| convert::read_stack(host, stack));
    let off = slots.get(&40).map(|stack| convert::read_stack(host, stack));
    (main, off)
}

fn slot_key(slot: &Option<ItemSlot>) -> Option<(String, u32, u32, NbtCompound)> {
    slot.as_ref().map(|slot| {
        (slot.item.to_string(), slot.count, slot.damage, slot.custom_data.clone())
    })
}

/// The v2 half of `right_click_block`: the block entity's use
/// hook over its data and items. `Some(Pass)` lets the click fall
/// through; any other result is the click's answer.
fn use_block_entity(
    host: &mut dyn mod_api::ServerHost,
    player: mod_api::PlayerRef,
    level: mod_api::LevelRef,
    dimension: &str,
    click: &mod_api::BlockClick<'_>,
    block: &str,
) -> Option<mod_api::InteractionResult> {
    let entity = {
        let host_ref: &dyn mod_api::Host = host;
        host_ref.block_entity(level, click.pos)?
    };
    let (mut data, data_before, mut items, items_before, held, sneaking) = {
        let host_ref: &dyn mod_api::Host = host;
        let data = entity
            .data(host_ref)
            .map(|compound| convert::compound_to_nbt(&compound))
            .unwrap_or_default();
        let data_before = data.clone();
        let mut items: Vec<Option<ItemSlot>> = Vec::new();
        for slot in 0..256u32 {
            match entity.item_slot(host_ref, slot) {
                Ok(Some(stack)) => items.push(convert::slot_of(host_ref, &stack)),
                Ok(None) => items.push(None),
                Err(_) => break,
            }
        }
        let items_before = items.clone();
        let held = click.stack.and_then(|stack| convert::slot_of(host_ref, stack));
        let sneaking = player
            .entity()
            .is_shift_key_down(host_ref)
            .unwrap_or(false);
        (data, data_before, items, items_before, held, sneaking)
    };
    let outcome = world::scoped_all(host, dimension, || {
        BlockEntityTypeRegistry::use_block(block, click.pos, &mut data, &mut items, held, sneaking)
    })??;
    // Write the block entity back, production's conversion rules:
    // the menu-data array mirrors into the data slots, then the
    // data replaces when it changed; changed item slots are
    // written in one transaction.
    if data != data_before {
        if let Some(Nbt::IntArray(values)) = data.get("pluto:menu_data") {
            let _ = entity.set_data_slots(host, values.clone());
        }
        let _ = entity.replace_data(host, convert::nbt_to_compound(&data));
    }
    let changed: Vec<(u32, Option<mod_api::ItemStack>)> = {
        let host_ref: &dyn mod_api::Host = host;
        items
            .iter()
            .enumerate()
            .filter(|(index, now)| {
                slot_key(now) != slot_key(items_before.get(*index).unwrap_or(&None))
            })
            .map(|(index, now)| {
                (index as u32, convert::native_stack(host_ref, now.clone()))
            })
            .collect()
    };
    if !changed.is_empty() {
        let _ = host.transaction(|host, tx| {
            for (slot, stack) in &changed {
                let _ = entity.set_item_slot(host, tx, *slot, stack.clone());
            }
            Ok::<(), ()>(())
        });
    }
    host.block_entity_sync(click.pos);
    // The held stack afterwards goes back into the clicking hand.
    {
        let host_ref: &dyn mod_api::Host = host;
        let number = match click.hand {
            mod_api::Hand::Off => Some(40),
            mod_api::Hand::Main => player.selected_slot(host_ref).map(|slot| slot as u32),
        };
        if let Some(number) = number {
            let native = convert::native_stack(host_ref, outcome.held.clone());
            let _ = player.set_inventory_slot(host, number, native);
        }
    }
    // What the use gives the player.
    for give in &outcome.give {
        let host_ref: &dyn mod_api::Host = host;
        let Some(native) = convert::native_stack(host_ref, Some(give.clone())) else {
            continue;
        };
        if player.give_stack(host, native.clone()).is_err() {
            let host_ref: &dyn mod_api::Host = host;
            if let Some(position) = player.entity().position(host_ref) {
                let _ = level.spawn_item(host, position[0], position[1], position[2], native, 0);
            }
        }
    }
    Some(match outcome.result {
        ActionResult::Pass => mod_api::InteractionResult::Pass,
        ActionResult::Success => mod_api::InteractionResult::Success,
        ActionResult::Consume | ActionResult::ConsumePartial => {
            mod_api::InteractionResult::Consume
        }
        ActionResult::Fail => mod_api::InteractionResult::Fail,
    })
}

/// `right_click_block`: the v2 block-entity use, then the simple
/// `use_block` dispatch (see the module doc).
pub fn right_click_block(
    host: mod_api::HostSide,
    event: &mut mod_api::RightClickBlockEvent<'_>,
) -> mod_api::Flow {
    let host = match host {
        mod_api::HostSide::Server(host) => host,
        mod_api::HostSide::Client(host) => {
            let handled = player_ops::scoped_client(host, || {
                interaction::use_block(event.click.pos, event.click.hit.face)
            });
            if handled {
                event.cancelled = true;
                return mod_api::Flow::Cancel;
            }
            return mod_api::Flow::Continue;
        }
    };
    let click = event.click;
    let dimension = dimension_id(click.dimension);
    // The v2 half, gated on the block having a use hook.
    let player = host.player(click.player);
    if let Some(player) = player {
        let target = {
            let host_ref: &dyn mod_api::Host = host;
            player.level(host_ref).and_then(|level| {
                level
                    .block(host_ref, click.pos)
                    .map(|key| (level, keys::block_id(host_ref, key)))
            })
        };
        if let Some((level, block)) = target {
            if crate::pure::block_entity_api_v1::has_use_hook(&block) {
                if let Some(result) =
                    use_block_entity(host, player, level, &dimension, click, &block)
                {
                    if result != mod_api::InteractionResult::Pass {
                        *event.cancellation_result = result;
                        event.cancelled = true;
                        return mod_api::Flow::Cancel;
                    }
                }
            }
        }
    }
    // The simple half.
    let handled = world::scoped_all(host, &dimension, || {
        interaction::use_block(click.pos, click.hit.face)
    })
    .unwrap_or(false);
    if handled {
        event.cancelled = true;
        return mod_api::Flow::Cancel;
    }
    mod_api::Flow::Continue
}

/// `right_click_item`: production's `use_item`.
pub fn right_click_item(
    host: mod_api::HostSide,
    event: &mut mod_api::RightClickItemEvent<'_>,
) -> mod_api::Flow {
    let click = event.click;
    let dimension = dimension_id(click.dimension);
    let handled = match host {
        mod_api::HostSide::Server(host) => {
            let (player, position, stack) = {
                let host_ref: &dyn mod_api::Host = host;
                let player = host.player(click.player).map(|player| ServerPlayer {
                    uuid: click.player,
                    name: player.name(host_ref).unwrap_or_default(),
                });
                let position = host
                    .player(click.player)
                    .and_then(|player| player.entity().position(host_ref));
                let stack = convert::read_stack(host_ref, click.stack);
                (player, position, stack)
            };
            let context = UseItemContext {
                item: stack.item.clone(),
                count: stack.count,
                stack,
                dimension: dimension.clone(),
                position,
                player,
            };
            entities::scoped_full(host, &dimension, || interaction::use_item(&context))
        }
        mod_api::HostSide::Client(host) => {
            let stack = convert::read_stack(host, click.stack);
            let context = UseItemContext {
                item: stack.item.clone(),
                count: stack.count,
                stack,
                dimension: dimension.clone(),
                position: None,
                player: Some(ServerPlayer { uuid: click.player, name: String::new() }),
            };
            player_ops::scoped_client(host, || interaction::use_item(&context))
        }
    };
    if handled {
        event.cancelled = true;
        return mod_api::Flow::Cancel;
    }
    mod_api::Flow::Continue
}

/// `entity_interact`: production's generic interaction, then the
/// item-on-entity offer (see the module doc for the player reshape).
pub fn entity_interact(
    host: mod_api::HostSide,
    event: &mut mod_api::EntityInteractEvent<'_>,
) -> Option<mod_api::InteractionResult> {
    let mod_api::HostSide::Server(host) = host else { return None };
    let stack = event
        .stack
        .map(|stack| convert::read_stack(host, stack));
    if interaction::entity_interact_heard() {
        let context = InteractEntityContext {
            entity: event.entity,
            kind: event.kind.to_owned(),
            stack: stack.clone(),
            player: None,
        };
        let handled = world::scoped_all(host, event.dimension, || {
            interaction::entity_interact(&context)
        })
        .unwrap_or(false);
        if handled {
            return Some(mod_api::InteractionResult::Fail);
        }
    }
    if interaction::use_item_on_entity_heard() {
        let context = UseItemOnEntityContext {
            entity: event.entity,
            kind: event.kind.to_owned(),
            dimension: event.dimension.to_owned(),
            hand: match event.hand {
                mod_api::Hand::Off => PureHand::Off,
                mod_api::Hand::Main => PureHand::Main,
            },
            held: stack,
            player: None,
            player_dimension: event.dimension.to_owned(),
            creative: false,
            game_mode: -1,
            actions: RefCell::new(Vec::new()),
        };
        let handled = world::scoped_all(host, event.dimension, || {
            interaction::use_item_on_entity(&context)
        })
        .unwrap_or(false);
        let actions = context.actions.take();
        if !actions.is_empty() {
            // Production applied these through the acting player;
            // this event names none (see the module doc).
            eprintln!(
                "pluto_lib: {} entity-interact action(s) dropped: the event names no player",
                actions.len()
            );
        }
        if handled {
            return Some(mod_api::InteractionResult::Fail);
        }
    }
    None
}

struct PendingBreak {
    player: Option<u128>,
    pos: [i32; 3],
    dimension: String,
    state_text: Option<String>,
}

static PENDING_BREAKS: Mutex<Vec<PendingBreak>> = Mutex::new(Vec::new());

const MAX_PENDING_BREAKS: usize = 64;

fn break_context(
    pos: [i32; 3],
    dimension: &str,
    state_text: Option<&str>,
    player: Option<ServerPlayer>,
    held: Option<StackData>,
    equipment: Vec<(String, StackData)>,
    yaw: f32,
    pitch: f32,
    creative: bool,
    may_build: bool,
    offhand: Option<&StackData>,
    mined_block_entity: Option<NbtCompound>,
) -> BlockBreakContext {
    let mut predicates = Vec::new();
    let mut entries: Vec<String> = Vec::new();
    if let Some(offhand) = offhand {
        if let Some(component) = &offhand.can_place_on {
            predicates = interaction::adventure_place_predicates(component);
            entries = predicates
                .iter()
                .flat_map(|predicate| predicate.blocks.clone().unwrap_or_default())
                .collect();
        }
    }
    BlockBreakContext {
        pos,
        dimension: dimension.to_owned(),
        state: state_text.and_then(|text| PureBlockState::parse(text).ok()),
        player,
        held,
        equipment,
        actions: RefCell::new(Vec::new()),
        face: last_dig_face(),
        yaw,
        pitch,
        creative,
        may_build,
        offhand_place_on: entries,
        offhand_place_predicates: predicates,
        mined_block_entity,
        extra_breaks: RefCell::new(Vec::new()),
    }
}

/// `break_block`: production's `destroy_block` (see the module
/// doc for the merged experience half).
pub fn break_block(
    host: &mut dyn mod_api::ServerHost,
    event: &mut mod_api::BreakBlockEvent<'_>,
) -> mod_api::Flow {
    if !interaction::block_break_heard()
        && !interaction::block_experience_heard()
        && !interaction::after_block_break_heard()
    {
        return mod_api::Flow::Continue;
    }
    let breaker = lifecycle::sole_player();
    let player_ref = breaker
        .as_ref()
        .and_then(|(uuid, _)| host.player(*uuid));
    let (
        dimension,
        state_text,
        held,
        offhand,
        mined_block_entity,
        yaw,
        pitch,
        creative,
        may_build,
    ) = {
        let host_ref: &dyn mod_api::Host = host;
        let state_text = host_ref.block_state_string(event.state);
        let mut held = None;
        let mut offhand = None;
        let mut yaw = 0.0;
        let mut pitch = 0.0;
        let mut creative = false;
        let mut may_build = true;
        let mut dimension = String::new();
        let mut mined = None;
        if let Some(player) = player_ref {
            let (main, off) = hand_stacks(host_ref, player);
            held = main;
            offhand = off;
            if let Some(rotation) = player.entity().rotation(host_ref) {
                yaw = rotation[0];
                pitch = rotation[1];
            }
            creative = player.is_creative(host_ref).unwrap_or(false);
            if let Some(mode) = player.game_mode(host_ref) {
                may_build = matches!(mode.id(), 0 | 1);
            }
            if let Some(level) = player.level(host_ref) {
                dimension = level
                    .dimension()
                    .id(host_ref)
                    .unwrap_or_else(|| dimension_id(mod_api::LevelDimension::Overworld));
                mined = host_ref
                    .block_entity(level, event.pos)
                    .and_then(|entity| entity.data(host_ref))
                    .map(|compound| convert::compound_to_nbt(&compound));
            }
        }
        (
            dimension,
            state_text,
            held,
            offhand,
            mined,
            yaw,
            pitch,
            creative,
            may_build,
        )
    };
    let player = breaker
        .as_ref()
        .map(|(uuid, name)| ServerPlayer { uuid: *uuid, name: name.clone() });
    let equipment = breaker
        .as_ref()
        .map(|(uuid, _)| entity_events_v1::equipment_of(*uuid))
        .unwrap_or_default();
    let context = break_context(
        event.pos,
        &dimension,
        state_text.as_deref(),
        player.clone(),
        held.clone(),
        equipment,
        yaw,
        pitch,
        creative,
        may_build,
        offhand.as_ref(),
        mined_block_entity,
    );
    let allowed = world::scoped_all(host, &dimension, || {
        interaction::before_block_break(&context)
    })
    .unwrap_or(true);
    let actions = context.actions.take();
    if let Some(player) = &player {
        if !actions.is_empty() {
            entity_actions::apply_player_actions(host, player.uuid, actions);
        }
    }
    if !allowed {
        event.cancelled = true;
        return mod_api::Flow::Cancel;
    }
    // The experience half, folded into this event (module doc).
    if interaction::block_experience_heard() && player.is_some() && !creative {
        let experience = BlockExperienceContext {
            pos: event.pos,
            dimension: dimension.clone(),
            player: player.clone(),
            player_entity: player_ref.map(|player| player.entity().id() as i32).unwrap_or(0),
            held: held.clone(),
            experience: Cell::new(u32::from(event.exp_to_drop.unwrap_or(0))),
        };
        let result = world::scoped_all(host, &dimension, || {
            interaction::block_experience(&experience)
        })
        .unwrap_or_else(|| experience.experience.get());
        *event.exp_to_drop = Some(result);
    }
    for pos in context.extra_breaks.take() {
        interaction::queue_extra_break(&dimension, pos);
    }
    if interaction::after_block_break_heard() {
        if let Ok(mut pending) = PENDING_BREAKS.lock() {
            if pending.len() >= MAX_PENDING_BREAKS {
                pending.remove(0);
            }
            pending.push(PendingBreak {
                player: player.map(|player| player.uuid),
                pos: event.pos,
                dimension: dimension.clone(),
                state_text: state_text.clone(),
            });
        }
    }
    mod_api::Flow::Continue
}

/// Runs the AFTER half for one player's queued breaks whose block
/// is gone or changed — production's `flush_block_breaks`, called
/// first in the player tick.
pub fn flush_block_breaks(host: &mut dyn mod_api::ServerHost, uuid: u128) {
    let pending: Vec<PendingBreak> = {
        let Ok(mut queue) = PENDING_BREAKS.lock() else { return };
        let (mine, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut *queue)
            .into_iter()
            .partition(|entry| entry.player == Some(uuid));
        *queue = rest;
        mine
    };
    if pending.is_empty() {
        return;
    }
    let Some(player_ref) = host.player(uuid) else { return };
    let name = {
        let host_ref: &dyn mod_api::Host = host;
        player_ref.name(host_ref).unwrap_or_default()
    };
    for entry in pending {
        let (current_text, held, yaw, pitch, creative) = {
            let host_ref: &dyn mod_api::Host = host;
            let current = player_ref
                .level(host_ref)
                .and_then(|level| level.block_state(host_ref, entry.pos))
                .and_then(|state| host_ref.block_state_string(state));
            let (main, _) = hand_stacks(host_ref, player_ref);
            let rotation = player_ref.entity().rotation(host_ref).unwrap_or([0.0, 0.0]);
            (
                current,
                main,
                rotation[0],
                rotation[1],
                player_ref.is_creative(host_ref).unwrap_or(false),
            )
        };
        // Unreadable, or the same state as before: the break did
        // not happen (production's rule).
        match &current_text {
            None => continue,
            Some(text) if entry.state_text.as_ref() == Some(text) => continue,
            _ => {}
        }
        let mut context = BlockBreakContext::at(entry.pos);
        context.dimension = entry.dimension.clone();
        context.state = entry
            .state_text
            .as_deref()
            .and_then(|text| PureBlockState::parse(text).ok());
        context.player = Some(ServerPlayer { uuid, name: name.clone() });
        context.held = held;
        context.equipment = entity_events_v1::equipment_of(uuid);
        context.yaw = yaw;
        context.pitch = pitch;
        context.creative = creative;
        let _ = world::scoped_all(host, &entry.dimension, || {
            interaction::after_block_break(&context);
        });
        let actions = context.actions.take();
        if !actions.is_empty() {
            entity_actions::apply_player_actions(host, uuid, actions);
        }
    }
}

/// `player_fish`: production's scoped fishing dispatch (see the
/// module doc for the hand reshape).
pub fn player_fish(
    host: &mut dyn mod_api::ServerHost,
    event: &mut mod_api::PlayerFishEvent<'_>,
) -> mod_api::Flow {
    if !interaction::fishing_heard() {
        return mod_api::Flow::Continue;
    }
    let Some(player_ref) = host.player(event.player) else {
        return mod_api::Flow::Continue;
    };
    let (dimension, hand, rod) = {
        let host_ref: &dyn mod_api::Host = host;
        let (main, off) = hand_stacks(host_ref, player_ref);
        let is_rod = |stack: &Option<StackData>| {
            stack.as_ref().is_some_and(|stack| stack.item == "minecraft:fishing_rod")
        };
        let hand = if is_rod(&off) && !is_rod(&main) {
            PureHand::Off
        } else {
            PureHand::Main
        };
        let rod = match hand {
            PureHand::Off => off,
            PureHand::Main => main,
        };
        let dimension = player_ref
            .dimension(host_ref)
            .map(|id| id.to_string())
            .unwrap_or_else(|| "minecraft:overworld".to_owned());
        (dimension, hand, rod)
    };
    let context = FishingContext {
        player: ServerPlayer { uuid: event.player, name: event.name.to_owned() },
        state: event.state,
        hand,
        rod,
        cancel: Cell::new(event.cancelled),
        actions: RefCell::new(Vec::new()),
    };
    entities::scoped_full(host, &dimension, || interaction::fishing(&context));
    let actions = context.actions.take();
    if !actions.is_empty() {
        entity_actions::apply_player_actions(host, event.player, actions);
    }
    if context.cancel.get() {
        event.cancelled = true;
        return mod_api::Flow::Cancel;
    }
    mod_api::Flow::Continue
}

/// `attack_entity`: production noted the attack for the damage
/// hooks, then ran the pure dispatch.
pub fn attack_entity(
    host: &mut dyn mod_api::ServerHost,
    event: &mut mod_api::AttackEntityEvent<'_>,
) -> mod_api::Flow {
    let held = lifecycle::sole_player().and_then(|(uuid, _)| {
        let host_ref: &dyn mod_api::Host = host;
        host.player(uuid)
            .and_then(|player| hand_stacks(host_ref, player).0)
    });
    entity_events_v1::attack_started(event.entity, held);
    let handled = entities::scoped_full(host, event.dimension, || {
        interaction::attack_entity(event.entity, event.kind, event.pos)
    });
    if handled {
        event.cancelled = true;
        return mod_api::Flow::Cancel;
    }
    mod_api::Flow::Continue
}

/// Production's ReadOnlyTags: a WorldOps that only answers
/// `block_in_tag`, through the current host the scope installed.
struct TagsOnlyWorld;

impl WorldOps for TagsOnlyWorld {
    fn block_state(&mut self, _dimension: &str, _pos: [i32; 3]) -> Option<String> {
        None
    }

    fn set_block_state(&mut self, _dimension: &str, _pos: [i32; 3], _state: &str) -> bool {
        false
    }

    fn play_sound(
        &mut self,
        _dimension: &str,
        _sound: &str,
        _at: [f64; 3],
        _volume: f32,
        _pitch: f32,
    ) -> bool {
        false
    }

    fn block_in_tag(&mut self, block: &str, tag: &str) -> bool {
        let Some(host) = scope::any_host() else { return false };
        let Some(key) = keys::block_key(host, block) else { return false };
        host.block_in_tag(key, tag).unwrap_or(false)
    }
}

/// `player_break_speed`: production's digging dispatch (see the
/// module doc). Server side only at this pin.
pub fn break_speed(
    host: mod_api::HostSide,
    event: &mut mod_api::PlayerBreakSpeedEvent,
) -> mod_api::Flow {
    let mod_api::HostSide::Server(host) = host else {
        return mod_api::Flow::Continue;
    };
    let Some(entity) = host.entity(event.player) else {
        return mod_api::Flow::Continue;
    };
    let Some(uuid) = entity.uuid(host) else {
        return mod_api::Flow::Continue;
    };
    let Some(player_ref) = host.player(uuid) else {
        return mod_api::Flow::Continue;
    };
    let facts = {
        let host_ref: &dyn mod_api::Host = host;
        let Some(level) = player_ref.level(host_ref) else {
            return mod_api::Flow::Continue;
        };
        let Some(native_state) = level.block_state(host_ref, event.pos) else {
            return mod_api::Flow::Continue;
        };
        let Some(text) = host_ref.block_state_string(native_state) else {
            return mod_api::Flow::Continue;
        };
        let Ok(block) = PureBlockState::parse(&text) else {
            return mod_api::Flow::Continue;
        };
        let dimension = player_ref
            .dimension(host_ref)
            .map(|id| id.to_string())
            .unwrap_or_else(|| "minecraft:overworld".to_owned());
        let (held, _) = hand_stacks(host_ref, player_ref);
        let position = entity.position(host_ref).unwrap_or([0.0, 0.0, 0.0]);
        let feet = [
            position[0].floor() as i32,
            position[1].floor() as i32,
            position[2].floor() as i32,
        ];
        let eye = [feet[0], (position[1] + 1.62).floor() as i32, feet[2]];
        let eyes_in_water = level.block(host_ref, eye).is_some_and(|key| {
            let id = keys::block_id(host_ref, key);
            let waterlogged =
                level.block_property(host_ref, eye, "waterlogged").as_deref() == Some("true");
            entity_events_v1::holds_water(&id, waterlogged)
        });
        let effect_levels: Vec<(String, i32)> = host_ref
            .living(entity)
            .and_then(|living| living.effects(host_ref))
            .unwrap_or_default()
            .into_iter()
            .map(|effect| (effect.id.id(host_ref), i32::from(effect.amplifier)))
            .collect();
        let (rain, thunder) = level.weather(host_ref).unwrap_or((0.0, 0.0));
        let biome = level.biome_at(host_ref, event.pos);
        let sky_light = level
            .brightness(host_ref, mod_api::LightLayer::Sky, feet)
            .unwrap_or(0);
        let digging = DiggingPlayer {
            on_ground: entity.on_ground(host_ref).unwrap_or(false),
            eyes_in_water,
            effect_levels,
            rain_exposed: entity_events_v1::rain_exposed(
                rain > 0.2,
                u8::try_from(sky_light).unwrap_or(0),
                biome.as_deref(),
                feet[1],
            ),
        };
        let facts = DiggingFacts {
            block_light: level
                .brightness(host_ref, mod_api::LightLayer::Block, event.pos)
                .and_then(|value| u8::try_from(value).ok()),
            sky_light: level
                .brightness(host_ref, mod_api::LightLayer::Sky, event.pos)
                .and_then(|value| u8::try_from(value).ok()),
            sky_darken: entity_events_v1::sky_darken(
                rain,
                thunder,
                level.day_time(host_ref).unwrap_or(0),
            ),
            biome_temperature: biome
                .as_deref()
                .and_then(entity_events_v1::biome_climate)
                .map(|(base, _)| entity_events_v1::temperature_at(base, event.pos[1])),
            blast_resistance: host_ref.block_states().explosion_resistance(native_state),
            requires_tool: None,
            build_height: world_api_v1::published_level_height(&dimension)
                .or_else(|| level.height(host_ref).map(|(min, height)| [min, min + height])),
        };
        (block, dimension, held, digging, facts)
    };
    let (block, _dimension, held, digging, facts) = facts;
    let mut tags = TagsOnlyWorld;
    let result = scope::with_server_host(host, || {
        world_api_v1::with_world(&mut tags, || {
            interaction::break_speed(
                event.pos,
                block,
                event.original_speed,
                event.new_speed,
                held,
                Some(digging),
                facts,
            )
        })
    });
    event.new_speed = result;
    mod_api::Flow::Continue
}
