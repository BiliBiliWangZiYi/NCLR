//! Create: Connected — the one `impl Hooks` at the crate root.
//!
//! Slices 1–3: the shear pin, a coaxial connector bound to the landed parent
//! surface of `create_reborn` (every landed kinetic node, read here by its
//! block-state string — never upstream `create:` ids), and the crank family,
//! player-driven sources that turn a coaxial line for a short window. The
//! rules live in [`runtime`] (pure, unit-tested); this module is only the glue:
//!
//! | Hook | When it runs | What the glue does |
//! |---|---|---|
//! | [`BlockPart::state_for_placement`] | a crank wheel is about to take its placed state | derives its `axis` and handle side (`facing`) from the clicked face |
//! | [`Hooks::right_click_block`] | a player right-clicks a block | encases a cross connector with a casing (a sneak wrench strips the casing or dismantles a junction), turns a cross or gearbox with the wrench, and arms a crank wheel's turn window (and writes its forward speed class) |
//! | [`Hooks::block_changed`] | a block state was committed | tracks shear pins per dimension and marks the dimension dirty when a pin, a crank wheel or a parent kinetic block changes |
//! | [`Hooks::block_drops`] | a block's drops are about to spawn | a horizontal gearbox drops its vertical item variant (upstream `getDrops`) |
//! | [`Hooks::level_tick_post`] | after a level's tick pass, that level in place | ticks crank-wheel windows down (expiry stops the wheel), then re-solves each tracked pin from its two coaxial neighbours and writes the speed class into its `speed` property |
//! | [`Hooks::server_tick`] | start of a running server tick | drops all state when the world epoch changes |
//! | [`Hooks::player_command`] | a player typed `/ccp speed …` | replies with the exact solved state + RPM for one pin |
//!
//! The pin's overstress snap is not wired: the parent solver carries speed
//! only, with no stress/capacity model to snap against (recorded in
//! `notes.md` as `blocked(parent-surface: create_reborn stress model)`).
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, MutexGuard};

use mod_api::{
    self, BlockChangedEvent, BlockDropsEvent, BlockUpdateFlags, Command, Flow, Hand, Hooks, Host,
    HostBlockStates, HostSide, ItemKey, ItemStack, LevelHost, LevelKey, LevelRef,
    LevelTickPostEvent, PlayerCommandEvent, PlayerRef, RegisterCommandsEvent, Registrar,
    RegistrationContext, RightClickBlockEvent, ServerHost, ServerTickEvent, ServerTickPhase, Text,
    WorldEpoch,
};

pub mod runtime;

use runtime::{Axis, SpeedClass};

const PIN: &str = runtime::SHEAR_PIN;

#[derive(Default)]
struct Core {
    epoch: Option<WorldEpoch>,
    /// Dimensions that changed under us and owe a re-solve at the next pass.
    dirty: HashSet<LevelKey>,
    /// Shear pins seen per dimension, as `(dimension, pos)`.
    pins: HashSet<(LevelKey, [i32; 3])>,
    /// Kinetic bridge sources seen per dimension; each owns the destination
    /// in front of it.
    bridges: HashSet<(LevelKey, [i32; 3])>,
    /// Kinetic bridge destinations seen per dimension; each follows its
    /// source.
    destinations: HashSet<(LevelKey, [i32; 3])>,
    /// Crank wheels a player turned, and the ticks left in their window; the
    /// expiry writes the stopped class and seeds one settle pass.
    cranking: HashMap<(LevelKey, [i32; 3]), u32>,
    /// The gearbox items as registration resolved them: block id, the item its
    /// loot table drops, and the vertical variant a horizontal block drops
    /// instead (upstream `getDrops`).
    gearbox_items: Vec<(&'static str, ItemKey, ItemKey)>,
}

#[derive(Default)]
struct Mod {
    core: Mutex<Core>,
}

impl Mod {
    fn core(&self) -> MutexGuard<'_, Core> {
        self.core
            .lock()
            .expect("createconnected state lock poisoned")
    }
}

/// One kinetic block read from a state string: its id, axis, speed class and
/// whether its `waterlogged` state holds water.
struct Live {
    name: String,
    axis: Axis,
    speed: SpeedClass,
    waterlogged: bool,
}

fn parse_state(text: &str) -> Option<Live> {
    let get = |key: &str| runtime::state_property(text, key).unwrap_or_default();
    let name = runtime::block_name(text);
    let axis = if name == PIN || runtime::is_crank_wheel(name) {
        runtime::axis_property(get("axis"))
    } else {
        // The large water wheel's 3x3 frame filler states are not kinetic
        // nodes: the parent participates only at extension=false.
        if name == "create_reborn:large_water_wheel" && get("extension") == "true" {
            return None;
        }
        runtime::parent_axis(name, get("axis"), get("facing"))?
    };
    Some(Live {
        name: name.to_owned(),
        axis,
        speed: SpeedClass::from_state(get("speed")),
        waterlogged: runtime::holds_water(runtime::state_property(text, "waterlogged")),
    })
}

fn read_live(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<Live> {
    let state = level.block_state(host, pos)?;
    let text = host.block_state_string(state)?;
    parse_state(&text)
}

/// One block met while resolving a pin's connection, from its state string:
/// our junction blocks by kind, everything else through [`parse_state`].
fn met_from_state(text: &str) -> runtime::Met {
    use runtime::Met;
    let get = |key: &str| runtime::state_property(text, key).unwrap_or_default();
    let name = runtime::block_name(text);
    let axis = runtime::axis_property(get("axis"));
    let facing = runtime::face_step(get("facing")).unwrap_or([0, 0, 1]);
    match name {
        id if runtime::is_cross_like(id) => Met::Cross { axis },
        runtime::PARALLEL_GEARBOX => Met::Parallel { axis },
        runtime::SIX_WAY_GEARBOX => Met::SixWay { axis },
        runtime::KINETIC_BRIDGE => Met::BridgeSource { facing },
        runtime::KINETIC_BRIDGE_DESTINATION => Met::BridgeDestination { facing },
        _ => match parse_state(text) {
            Some(live) => Met::Kinetic {
                axis: live.axis,
                speed: live.speed,
            },
            None => Met::Nothing,
        },
    }
}

/// The kinetic block a pin's end at `pos` connects to, walking `step` through
/// any junction blocks in between (bounded by [`runtime::MAX_FORWARD_DEPTH`]).
fn resolve_side(
    host: &dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    step: [i32; 3],
) -> Option<runtime::Landed> {
    runtime::walk(step, runtime::MAX_FORWARD_DEPTH, |offset| {
        let at = [pos[0] + offset[0], pos[1] + offset[1], pos[2] + offset[2]];
        let state = level.block_state(host, at);
        let text = state.and_then(|state| host.block_state_string(state));
        match text {
            Some(text) => met_from_state(&text),
            None => runtime::Met::Nothing,
        }
    })
}

/// The block-state direction name of a clicked face (`down` … `east`).
fn direction_name(face: mod_api::Direction) -> &'static str {
    use mod_api::Direction::{Down, East, North, South, Up, West};
    match face {
        Down => "down",
        Up => "up",
        North => "north",
        South => "south",
        West => "west",
        East => "east",
    }
}

/// The placer's view for the placement rules: a player's look direction and
/// sneak state, or a directional placer's facing (`DirectionalPlaceContext`),
/// as upstream reads `BlockPlaceContext.getPlayer()` and
/// `getNearestLookingDirection()`. The SDK moved the player fields off
/// `PlacementContext` into `PlacementSource`.
fn placement_view(context: &mod_api::PlacementContext) -> (bool, &'static str) {
    let _ = direction_name(context.face);
    (context.sneaking, runtime::nearest_looking(context.yaw, context.pitch))
}

/// Solves one pin at `pos` from its two live connections
/// (`[positive step, negative step]` along the pin's axis).
fn solve_pin_at(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<Live> {
    let pin = read_live(host, level, pos)?;
    if pin.name != PIN {
        return None;
    }
    let step = pin.axis.step();
    let neighbour = |sign: i32| -> Option<SpeedClass> {
        let step = [step[0] * sign, step[1] * sign, step[2] * sign];
        resolve_side(host, level, pos, step).map(|landed| landed.speed)
    };
    let solved = runtime::solve_pin([neighbour(1), neighbour(-1)]);
    Some(Live {
        speed: solved,
        ..pin
    })
}

/// The crank wheels' placement part: the game asks it for those blocks only.
#[derive(Clone, Copy, Debug)]
struct CrankPlacement;

/// The rotation axis of every cogwheel-like neighbour of `pos`, in
/// [`runtime::SIDES`] order: our crank wheels and the landed parent cogwheels,
/// read from their `axis` property.
fn cogwheel_neighbours(level: &dyn LevelHost, pos: [i32; 3]) -> [Option<Axis>; 6] {
    let mut axes = [None; 6];
    for (i, (_, step)) in runtime::SIDES.iter().enumerate() {
        let at = [pos[0] + step[0], pos[1] + step[1], pos[2] + step[2]];
        let Some(state) = level.block_state(at) else {
            continue;
        };
        let Some(id) = level.state_block(state) else {
            continue;
        };
        if !runtime::is_cogwheel(id) {
            continue;
        }
        let Some(axis) = level.state_property(state, "axis") else {
            continue;
        };
        axes[i] = Some(runtime::axis_property(axis));
    }
    axes
}

#[mod_api::horizon_part]
impl mod_api::BlockPart for CrankPlacement {
    /// A crank wheel is about to be placed: a neighbouring cogwheel whose
    /// rotation axis differs from the side it sits on prefers that axis, and
    /// the handle side then follows it (upstream's
    /// `CrankWheelBlock.getStateForPlacement` + `getPreferredFacing`); with no
    /// preference, or while sneaking, the clicked face is both the wheel's
    /// rotation axis and the handle side.
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut mod_api::StateForPlacementEvent<'_>,
    ) -> Option<Option<mod_api::BlockState>> {
        let context = event.context;
        let (sneaking, look) = placement_view(context);
        let preferred = if sneaking {
            None
        } else {
            let pos = [context.pos.x, context.pos.y, context.pos.z];
            runtime::preferred_axis(cogwheel_neighbours(level, pos))
        };
        let (axis, facing) = match preferred {
            Some(preferred) => runtime::placement_shape_preferred(preferred, look),
            None => runtime::placement_shape(direction_name(context.face)),
        };
        let state = level.state_with_property(event.state, "facing", facing)?;
        let state = level.state_with_property(state, "axis", axis.state())?;
        // Upstream's crank wheels are SimpleWaterloggedBlocks: a placement into
        // water keeps it (getStateForPlacement). The property is this port's own
        // (declared in the block data); the engine's per-state fluid facts do
        // not derive from a content-declared property (measured by enderio), so
        // the part reads the position's fluid here.
        let water = level
            .block_state_id("minecraft:water")
            .and_then(|water| level.state_fluid_state(water));
        let into_water =
            !event.fluid.is_empty() && water.is_some_and(|water| water.fluid == event.fluid.fluid);
        level
            .state_with_property(state, "waterlogged", runtime::waterlogged_value(into_water))
            .map(Some)
    }

    /// A removed wheel leaves the water its `waterlogged` state held:
    /// upstream's `SimpleWaterloggedBlock` hands vanilla's removal the state's
    /// fluid, and the engine derives that fluid from the template's facts, not
    /// from a content-declared property, so the answer names water itself.
    fn remove_block(
        &self,
        level: &dyn LevelHost,
        event: &mut mod_api::RemoveBlockEvent,
    ) -> Option<mod_api::BlockState> {
        if runtime::holds_water(level.state_property(event.state, "waterlogged")) {
            level.block_state_id("minecraft:water")
        } else {
            None
        }
    }
}

/// The cross connector's placement part: upstream's axis preference from the
/// neighbouring rotating blocks, then the looking axis (or the clicked face
/// while sneaking with a preference).
#[derive(Clone, Copy, Debug)]
struct CrossPlacement;

#[mod_api::horizon_part]
impl mod_api::BlockPart for CrossPlacement {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut mod_api::StateForPlacementEvent<'_>,
    ) -> Option<Option<mod_api::BlockState>> {
        let context = event.context;
        let (sneaking, look) = placement_view(context);
        let pos = [context.pos.x, context.pos.y, context.pos.z];
        let preferred = preferred_shaft_axis(level, pos);
        let looking = runtime::axis_of(look);
        let clicked = runtime::axis_of(direction_name(context.face));
        let axis = runtime::cross_placement_axis(preferred, looking, sneaking, clicked);
        level
            .state_with_property(event.state, "axis", axis.state())
            .map(Some)
    }
}

/// The kinetic bridge source's placement part: the facing is preferred from a
/// neighbouring shaft, else the nearest look (reversed while sneaking), and
/// the placement is refused when the destination position is taken.
#[derive(Clone, Copy, Debug)]
struct BridgePlacement;

#[mod_api::horizon_part]
impl mod_api::BlockPart for BridgePlacement {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut mod_api::StateForPlacementEvent<'_>,
    ) -> Option<Option<mod_api::BlockState>> {
        let context = event.context;
        let (sneaking, look) = placement_view(context);
        let pos = [context.pos.x, context.pos.y, context.pos.z];
        let preferred = preferred_shaft_side(level, pos);
        let facing = match preferred {
            Some(side) if !sneaking => {
                let step = runtime::face_step(side).unwrap_or([0, 0, 1]);
                runtime::negate(step)
            }
            _ => {
                let step = runtime::face_step(look).unwrap_or([0, 0, 1]);
                if sneaking {
                    runtime::negate(step)
                } else {
                    step
                }
            }
        };
        let front = runtime::offset(pos, facing);
        let taken = level.block_state(front);
        let free = taken.is_none_or(|state| is_replaceable(level, state));
        if !free {
            return Some(None);
        }
        let facing = runtime::step_face(facing)?;
        level
            .state_with_property(event.state, "facing", facing)
            .map(Some)
    }
}

/// The bridge source behind the destination at `pos`, when the destination is
/// still valid: the source is a kinetic bridge facing the same way (upstream
/// `KineticBridgeDestinationBlock.stillValid`). A sneak wrench on such a
/// destination destroys the source instead of the destination.
fn bridge_source_at(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<[i32; 3]> {
    let state = level.block_state(host, pos)?;
    let text = host.block_state_string(state)?;
    if runtime::block_name(&text) != runtime::KINETIC_BRIDGE_DESTINATION {
        return None;
    }
    let facing = runtime::state_property(&text, "facing")?;
    let step = runtime::face_step(facing)?;
    let source = runtime::offset(pos, runtime::negate(step));
    let source_state = level.block_state(host, source)?;
    let source_text = host.block_state_string(source_state)?;
    (runtime::block_name(&source_text) == runtime::KINETIC_BRIDGE
        && runtime::state_property(&source_text, "facing") == Some(facing))
    .then_some(source)
}

/// The bridge pair's removal part: breaking the destination takes the source
/// with it (upstream `KineticBridgeDestinationBlock.onRemove`), without a
/// second drop.
#[derive(Clone, Copy, Debug)]
struct BridgeLink;

#[mod_api::horizon_part]
impl mod_api::BlockPart for BridgeLink {
    fn on_destroyed_by_player(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::OnDestroyedByPlayerEvent<'_>,
    ) -> Option<bool> {
        let player = host.player(event.player)?;
        let level = player.level(&*host)?;
        if let Some(source) = bridge_source_at(&*host, level, event.pos) {
            level.remove_block(host, source, false);
        }
        None
    }
}

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn register(&self, r: &mut dyn Registrar, _context: &RegistrationContext) {
        // The placement part is attached to our two crank wheels only: the
        // game asks a Part for its own blocks, never for another mod's.
        for block in runtime::CRANK_WHEELS {
            let key = r.block_key(block);
            r.block_part(key, CrankPlacement);
        }
        let key = r.block_key(runtime::CROSS_CONNECTOR);
        r.block_part(key, CrossPlacement);
        let key = r.block_key(runtime::KINETIC_BRIDGE);
        r.block_part(key, BridgePlacement);
        r.block_part(key, BridgeLink);
        let key = r.block_key(runtime::KINETIC_BRIDGE_DESTINATION);
        r.block_part(key, BridgeLink);
        let gearbox_items = [
            (
                runtime::PARALLEL_GEARBOX,
                r.item_key(runtime::PARALLEL_GEARBOX),
                r.item_key(runtime::VERTICAL_PARALLEL_GEARBOX),
            ),
            (
                runtime::SIX_WAY_GEARBOX,
                r.item_key(runtime::SIX_WAY_GEARBOX),
                r.item_key(runtime::VERTICAL_SIX_WAY_GEARBOX),
            ),
        ];
        self.core().gearbox_items = gearbox_items.to_vec();
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        event.commands.push(Command::new(
            "ccp speed <x:integer> <y:integer> <z:integer>",
        ));
    }

    /// A committed block change: remember pins, forget broken cranks, and mark
    /// our dimensions for a re-solve at the next pass. Other blocks' changes
    /// are ignored.
    fn block_changed(&self, level: &dyn LevelHost, event: &mut BlockChangedEvent) {
        let new_name = level.state_block(event.new).unwrap_or_default();
        let old_name = level.state_block(event.old).unwrap_or_default();
        let relevant = |name: &str| {
            name == PIN
                || runtime::is_parent_kinetic(name)
                || runtime::is_crank_wheel(name)
                || runtime::is_junction(name)
        };
        if !relevant(new_name) && !relevant(old_name) {
            return;
        }
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let dimension = event.dimension.key();
        let mut core = self.core();
        if new_name == PIN {
            core.pins.insert((dimension, pos));
        } else if old_name == PIN {
            core.pins.remove(&(dimension, pos));
        }
        if old_name != new_name {
            if old_name == runtime::KINETIC_BRIDGE {
                core.bridges.remove(&(dimension, pos));
            } else if old_name == runtime::KINETIC_BRIDGE_DESTINATION {
                core.destinations.remove(&(dimension, pos));
            }
            if new_name == runtime::KINETIC_BRIDGE {
                core.bridges.insert((dimension, pos));
            } else if new_name == runtime::KINETIC_BRIDGE_DESTINATION {
                core.destinations.insert((dimension, pos));
            }
        }
        if old_name != new_name && runtime::is_crank_wheel(old_name) {
            // A broken or replaced crank stops turning; its window would
            // otherwise write the stopped class into whatever took its place.
            core.cranking.remove(&(dimension, pos));
        }
        core.dirty.insert(dimension);
    }

    /// A block's drops are about to spawn: a horizontal gearbox drops its
    /// vertical item variant, upstream `ParallelGearboxBlock`/
    /// `SixWayGearboxBlock.getDrops`; a vertical one keeps the loot table's
    /// own item. The drop's stack is rebuilt as the variant, keeping its
    /// count (the position, motion and delay stay the event's).
    fn block_drops(&self, level: &dyn LevelHost, event: &mut BlockDropsEvent<'_>) -> Flow {
        let name = level.state_block(event.state).unwrap_or_default();
        let axis = level
            .state_property(event.state, "axis")
            .unwrap_or_default();
        if runtime::vertical_gearbox_variant(name, axis).is_none() {
            return Flow::Continue;
        }
        let mapped = {
            let core = self.core();
            core.gearbox_items
                .iter()
                .find(|entry| entry.0 == name)
                .map(|entry| (entry.1, entry.2))
        };
        let Some((own, vertical)) = mapped else {
            return Flow::Continue;
        };
        for drop in event.drops.iter_mut() {
            if drop.stack.item() != own {
                continue;
            }
            if let Some(stack) = ItemStack::new(vertical, drop.stack.count()) {
                drop.stack = stack;
            }
        }
        Flow::Continue
    }

    /// Start of a running server tick: a new world epoch drops every tracked
    /// pin from the closed world.
    fn server_tick(&self, _host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        let ServerTickPhase::ServerTickStart {
            world_running: true,
        } = event.phase
        else {
            return;
        };
        let epoch = event.context.epoch;
        let mut core = self.core();
        if core.epoch != Some(epoch) {
            core.epoch = Some(epoch);
            core.dirty.clear();
            core.pins.clear();
            core.bridges.clear();
            core.destinations.clear();
            // Crank windows are deliberately kept across an epoch change: the
            // positions are still drained by the next level ticks (100 at
            // most), so an armed crank cannot stick turned forever in a save.
        }
    }

    /// A player right-clicks a block: a crank wheel is turned, refreshing its
    /// window and writing its forward class; the next pass re-solves the line
    /// with it as a source. Any other block is left to the game.
    fn right_click_block(&self, host: HostSide<'_>, event: &mut RightClickBlockEvent<'_>) -> Flow {
        if event.cancelled {
            return Flow::Continue;
        }
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        // The event hears a click once per hand; one arm per click is enough.
        if event.click.hand != Hand::Main {
            return Flow::Continue;
        }
        let pos = event.click.pos;
        let dimension = event.click.dimension.key();
        let Some(level) = host.level(dimension.id()) else {
            return Flow::Continue;
        };
        // Owned so the casing write (a mutable host borrow) does not conflict
        // with the item id's borrow of the host.
        let held_item = event
            .click
            .stack
            .map(|stack| stack.item().id(&*host).to_owned());
        // Slice 11: a casing click encases the cross connector and a sneak
        // wrench click strips the casing again (upstream EncasableBlock /
        // EncasedBlock). The block is replaced in place, so its axis is read
        // first and carried over.
        let player = host.player(event.click.player);
        let secondary_use = player
            .and_then(|player| player.is_secondary_use_active(&*host))
            .unwrap_or(false);
        let clicked = level
            .block_state(&*host, pos)
            .and_then(|state| host.block_state_string(state))
            .map(|text| {
                (
                    runtime::block_name(&text).to_owned(),
                    runtime::state_property(&text, "axis")
                        .unwrap_or_default()
                        .to_owned(),
                )
            });
        if let Some((block, axis)) = clicked {
            match runtime::casing_action(&block, held_item.as_deref(), secondary_use) {
                runtime::CasingAction::Encase(target) => {
                    if replace_cross(&mut *host, level, pos, &axis, target) {
                        let creative = player
                            .and_then(|player| player.has_infinite_materials(&*host))
                            == Some(true);
                        if !creative {
                            shrink_hand(host, event.click);
                        }
                        *event.cancellation_result = mod_api::InteractionResult::Success;
                        return Flow::Cancel;
                    }
                }
                runtime::CasingAction::Unencase => {
                    if replace_cross(&mut *host, level, pos, &axis, runtime::CROSS_CONNECTOR) {
                        *event.cancellation_result = mod_api::InteractionResult::Success;
                        return Flow::Cancel;
                    }
                }
                runtime::CasingAction::None => {}
            }
            // Slices 12/15: a non-sneak wrench click turns a pillar block's
            // axis around the clicked face (upstream IWrenchable, inherited by
            // the encased variant and the gearbox derivatives, which are
            // RotatedPillarKineticBlock); sneaking stays the casing/dismantle
            // path above.
            let clicked_axis =
                runtime::step_axis(event.click.hit.face).unwrap_or(runtime::axis_property(&axis));
            if let runtime::WrenchAction::Rotate(turned) = runtime::wrench_action(
                &block,
                held_item.as_deref(),
                secondary_use,
                runtime::axis_property(&axis),
                clicked_axis,
            ) {
                if turned.state() != axis.as_str() {
                    host.set_block_property(pos, "axis", turned.state());
                }
                *event.cancellation_result = mod_api::InteractionResult::Success;
                return Flow::Cancel;
            }
            // Slices 13-14: a sneak wrench click dismantles a junction
            // (upstream IWrenchable.onSneakWrenched): a survival player is
            // given its drops, a creative player gets none. The encased
            // variant stripped its casing above. A bridge destination
            // retargets its still-valid source (upstream
            // KineticBridgeDestinationBlock.onSneakWrenched), and the source
            // is then the block destroyed.
            let creative = player.and_then(|player| player.is_creative(&*host)) == Some(true);
            let source = if block == runtime::KINETIC_BRIDGE_DESTINATION {
                bridge_source_at(&*host, level, pos)
            } else {
                None
            };
            match runtime::dismantle_action(
                &block,
                held_item.as_deref(),
                secondary_use,
                creative,
                source.is_some(),
            ) {
                runtime::DismantleAction::DestroyWithDrops => {
                    if dismantle_with_drops(&mut *host, level, pos, event.click.stack, player) {
                        *event.cancellation_result = mod_api::InteractionResult::Success;
                        return Flow::Cancel;
                    }
                }
                runtime::DismantleAction::DestroyWithoutDrops => {
                    let removed = level.destroy_block(&mut *host, pos, false, None, false);
                    if matches!(removed, Ok(Some(_))) {
                        *event.cancellation_result = mod_api::InteractionResult::Success;
                        return Flow::Cancel;
                    }
                }
                runtime::DismantleAction::DestroySourceWithDrops => {
                    if let Some(source) = source
                        && dismantle_with_drops(
                            &mut *host,
                            level,
                            source,
                            event.click.stack,
                            player,
                        )
                    {
                        *event.cancellation_result = mod_api::InteractionResult::Success;
                        return Flow::Cancel;
                    }
                }
                runtime::DismantleAction::DestroySourceWithoutDrops => {
                    if let Some(source) = source {
                        let removed = level.destroy_block(&mut *host, source, false, None, false);
                        if matches!(removed, Ok(Some(_))) {
                            *event.cancellation_result = mod_api::InteractionResult::Success;
                            return Flow::Cancel;
                        }
                    }
                }
                runtime::DismantleAction::None => {}
            }
        }
        let Some(live) = read_live(&*host, level, pos) else {
            return Flow::Continue;
        };
        if !runtime::is_crank_wheel(&live.name) {
            return Flow::Continue;
        }
        // A bucket on a wheel is the engine's SimpleWaterloggedBlock
        // interaction at this pin: the block declares `waterlogged`, so the
        // engine gives it that interface and runs the bucket pair itself.
        // Pass the click on (neither the crank turn nor a second bucket).
        if runtime::bucket_action(live.waterlogged, held_item.as_deref())
            != runtime::BucketAction::None
        {
            return Flow::Continue;
        }
        {
            let mut core = self.core();
            core.cranking.insert((dimension, pos), runtime::CRANK_TICKS);
            core.dirty.insert(dimension);
        }
        let speed = runtime::crank_speed(runtime::CRANK_TICKS);
        host.set_block_property(pos, "speed", speed.state());
        Flow::Cancel
    }

    /// After this level's tick pass, with the level in place: re-solve every
    /// tracked pin in it and write the speed classes. Our own writes re-enter
    /// `block_changed`, marking the dimension dirty again; the settle pass
    /// then writes nothing (every class already matches) and the loop ends.
    fn level_tick_post(&self, host: HostSide<'_>, event: &mut LevelTickPostEvent) {
        let HostSide::Server(host) = host else {
            return;
        };
        let Some(dimension_id) = event.level.dimension().id(&*host) else {
            return;
        };
        let Ok(dimension) = LevelKey::parse(&dimension_id) else {
            return;
        };
        // Crank-wheel windows tick down once per level tick; an expiry writes
        // the stopped class and seeds one settle pass so the line drains.
        let expired: Vec<[i32; 3]> = {
            let mut core = self.core();
            let mut expired = Vec::new();
            core.cranking.retain(|(dim, pos), remaining| {
                if dim != &dimension {
                    return true;
                }
                match runtime::tick_window(*remaining) {
                    Some(next) => {
                        *remaining = next;
                        true
                    }
                    None => {
                        expired.push(*pos);
                        false
                    }
                }
            });
            if !expired.is_empty() {
                core.dirty.insert(dimension);
            }
            expired
        };
        for pos in expired {
            host.set_block_property(pos, "speed", runtime::crank_speed(0).state());
        }
        let (bridges, destinations, pins) = {
            let mut core = self.core();
            if !core.dirty.contains(&dimension) {
                return;
            }
            core.dirty.remove(&dimension);
            let of = |set: &HashSet<(LevelKey, [i32; 3])>| -> Vec<[i32; 3]> {
                set.iter()
                    .filter(|(dim, _)| dim == &dimension)
                    .map(|(_, pos)| *pos)
                    .collect()
            };
            (of(&core.bridges), of(&core.destinations), of(&core.pins))
        };
        // Kinetic bridge pairs: the source owns the destination in front of it
        // and a lost half takes the other with it (upstream's scheduled tick,
        // settled here because the pair has no block entity to tick).
        for pos in bridges {
            sync_bridge_source(&mut *host, event.level, pos);
        }
        for pos in destinations {
            sync_bridge_destination(&mut *host, event.level, pos);
        }
        for pos in pins {
            if let Some(solved) = solve_pin_at(&*host, event.level, pos)
                && solved.speed.state() != current_speed(&*host, event.level, pos)
            {
                host.set_block_property(pos, "speed", solved.speed.state());
            }
        }
    }

    /// `/ccp speed <x> <y> <z>`: the exact solved readout for one pin in the
    /// acting player's level. A non-pin position is refused by name, never
    /// answered with a guessed speed.
    fn player_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut PlayerCommandEvent<'_>,
    ) -> Flow {
        let words: Vec<&str> = event.command.split_whitespace().collect();
        let ["ccp", "speed", x, y, z] = words.as_slice() else {
            return Flow::Continue;
        };
        let (Ok(x), Ok(y), Ok(z)) = (x.parse::<i32>(), y.parse::<i32>(), z.parse::<i32>()) else {
            event.replies.push(Text::literal("ccp speed needs x y z"));
            return Flow::Cancel;
        };
        let pos = [x, y, z];
        let Some(player) = host.player(event.player) else {
            return Flow::Cancel;
        };
        let Some(level) = player.level(&*host) else {
            return Flow::Cancel;
        };
        let Some(solved) = solve_pin_at(&*host, level, pos) else {
            event.replies.push(Text::literal(format!(
                "ccp_speed refused: no shear pin at {x} {y} {z}"
            )));
            return Flow::Cancel;
        };
        event.replies.push(Text::literal(format!(
            "ccp_speed {} at {x} {y} {z} rpm={} class={}",
            solved.name,
            solved.speed.rpm(),
            solved.speed.state()
        )));
        Flow::Cancel
    }
}

/// The off-hand slot in the numbering `PlayerRef::inventory_slots` uses (the
/// game's off hand index, 40; the `ctl inventory` JSON numbers differently).
const OFF_HAND_SLOT: usize = 40;

/// The inventory slot a click's hand is: the selected hotbar slot for the main
/// hand, [`OFF_HAND_SLOT`] for the other.
fn hand_slot(host: &dyn Host, player: PlayerRef, hand: Hand) -> Option<u32> {
    let slot = match hand {
        Hand::Main => player.selected_slot(host)?,
        Hand::Off => OFF_HAND_SLOT,
    };
    u32::try_from(slot).ok()
}

/// The state of block `id` with state property `axis`, or `None` when the
/// block is not registered at this pin.
fn cross_state(host: &dyn Host, id: &str, axis: &str) -> Option<mod_api::BlockState> {
    let states = host.block_states();
    let key = host.block_key(id)?;
    let constraint = mod_api::StateConstraint::new("axis", axis);
    mod_api::BlockState::of(&states, key, &[constraint]).ok()
}

/// Replace the cross connector at `pos` with `target`, keeping its `axis`.
fn replace_cross(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    axis: &str,
    target: &str,
) -> bool {
    let Some(wanted) = cross_state(&*host, target, axis) else {
        return false;
    };
    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
    level.set_block(host, pos, wanted, flags).unwrap_or(false)
}

/// Take one item from the clicking hand, clearing the slot when the last one
/// goes: upstream's `stack.shrink(1)` when a casing encases a block.
fn shrink_hand(host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>) {
    let Some(player) = host.player(click.player) else {
        return;
    };
    let Some(slot) = hand_slot(&*host, player, click.hand) else {
        return;
    };
    let Some(stack) = click.stack else {
        return;
    };
    let Some(count) = stack.count().checked_sub(1) else {
        return;
    };
    let next = if count == 0 {
        None
    } else {
        let mut stack = stack.clone();
        if stack.set_count(count).is_err() {
            return;
        }
        Some(stack)
    };
    let _ = player.set_inventory_slot(host, slot, next);
}

/// Give the clicked block's loot to the player and destroy it without a second
/// drop: upstream's `Block.getDrops` + `Inventory.placeItemBackInInventory` +
/// `Level.destroyBlock(pos, false)`. The block is destroyed before the loot is
/// handed over, so a refused write never duplicates it. False when the loot
/// could not be rolled or the block did not break.
fn dismantle_with_drops(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    tool: Option<&ItemStack>,
    player: Option<PlayerRef>,
) -> bool {
    let Some(player) = player else {
        return false;
    };
    let entity = mod_api::EntityRef::from(player);
    let Ok(Some(stacks)) = level.block_drops(host, pos, tool, Some(entity)) else {
        return false;
    };
    let removed = level.destroy_block(host, pos, false, None, false);
    if !matches!(removed, Ok(Some(_))) {
        return false;
    }
    for stack in stacks {
        let _ = player.give_stack(host, stack);
    }
    true
}

fn current_speed(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> &'static str {
    read_live(host, level, pos)
        .map(|live| live.speed.state())
        .unwrap_or("stop")
}

/// Whether a block id is one a placement may go into (air and fluids; the
/// engine's own replaceable test is not reachable from the level host a
/// placement part gets).
fn replaceable(id: &str) -> bool {
    matches!(
        id,
        "minecraft:air"
            | "minecraft:cave_air"
            | "minecraft:void_air"
            | "minecraft:water"
            | "minecraft:lava"
    )
}

/// [`replaceable`] for a block state.
fn is_replaceable(level: &dyn LevelHost, state: mod_api::BlockState) -> bool {
    replaceable(level.state_block(state).unwrap_or_default())
}

/// The first side whose block has a kinetic shaft towards `pos`, in vanilla's
/// direction order (upstream `DirectionalKineticBlock.getPreferredFacing`).
fn preferred_shaft_side(level: &dyn LevelHost, pos: [i32; 3]) -> Option<&'static str> {
    for (side, step) in runtime::SIDES {
        let at = runtime::offset(pos, step);
        let Some(state) = level.block_state(at) else {
            continue;
        };
        let Some(id) = level.state_block(state) else {
            continue;
        };
        let axis = level.state_property(state, "axis").unwrap_or_default();
        let facing = level.state_property(state, "facing").unwrap_or_default();
        if runtime::shaft_towards(id, axis, facing, runtime::negate(step)) {
            return Some(side);
        }
    }
    None
}

/// The axis neighbouring rotating blocks prefer for a block placed at `pos`,
/// upstream `CrossConnectorBlock.getPreferredAxis`: two different axes cancel.
fn preferred_shaft_axis(level: &dyn LevelHost, pos: [i32; 3]) -> Option<Axis> {
    let mut preferred = None;
    for (side, step) in runtime::SIDES {
        let at = runtime::offset(pos, step);
        let Some(state) = level.block_state(at) else {
            continue;
        };
        let Some(id) = level.state_block(state) else {
            continue;
        };
        let axis = level.state_property(state, "axis").unwrap_or_default();
        let facing = level.state_property(state, "facing").unwrap_or_default();
        if !runtime::shaft_towards(id, axis, facing, runtime::negate(step)) {
            continue;
        }
        let side_axis = runtime::axis_of(side);
        match preferred {
            Some(seen) if seen != side_axis => return None,
            _ => preferred = Some(side_axis),
        }
    }
    preferred
}

/// Keep one bridge source's front true: a destination with its facing, made
/// when the front is free, and the source destroyed **with its drops** when it
/// is not (upstream's scheduled tick, `destroyBlock(pos, true)`). A
/// wrong-facing destination is corrected in place.
fn sync_bridge_source(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    let Some(state) = level.block_state(host, pos) else {
        return;
    };
    let Some(text) = host.block_state_string(state) else {
        return;
    };
    if runtime::block_name(&text) != runtime::KINETIC_BRIDGE {
        return;
    }
    let facing = runtime::state_property(&text, "facing").unwrap_or_default();
    let Some(step) = runtime::face_step(facing) else {
        return;
    };
    let front = runtime::offset(pos, step);
    let Some(wanted) = destination_state(&*host, facing) else {
        return;
    };
    let front_state = level.block_state(host, front);
    let front_text = front_state.and_then(|state| host.block_state_string(state));
    let front_name = match &front_text {
        Some(text) => runtime::block_name(text),
        None => "",
    };
    let is_destination = front_name == runtime::KINETIC_BRIDGE_DESTINATION;
    let free = match front_state {
        Some(state) => host.block_states().replaceable(state).unwrap_or(false),
        None => true,
    };
    match runtime::bridge_front_action(front_state == Some(wanted), is_destination || free) {
        runtime::BridgeFrontAction::Keep => {}
        runtime::BridgeFrontAction::MakeDestination => {
            let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
            let _ = level.set_block(host, front, wanted, flags);
        }
        runtime::BridgeFrontAction::DestroySourceWithDrops => {
            // Upstream KineticBridgeBlock.tick: destroyBlock(pos, true) - the
            // source's own loot drops as item entities (no tool, no collecting).
            // The destination's own removal below stays drop-free, as upstream's
            // onRemove is.
            let _ = level.destroy_block(host, pos, true, None, false);
        }
    }
}

/// The destination state a bridge source facing `facing` wants in front of it.
fn destination_state(host: &dyn Host, facing: &str) -> Option<mod_api::BlockState> {
    let states = host.block_states();
    let key = host.block_key(runtime::KINETIC_BRIDGE_DESTINATION)?;
    let constraint = mod_api::StateConstraint::new("facing", facing);
    mod_api::BlockState::of(&states, key, &[constraint]).ok()
}

/// Keep one bridge destination honest: it goes when its source is gone or no
/// longer faces it.
fn sync_bridge_destination(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    let Some(state) = level.block_state(host, pos) else {
        return;
    };
    let Some(text) = host.block_state_string(state) else {
        return;
    };
    if runtime::block_name(&text) != runtime::KINETIC_BRIDGE_DESTINATION {
        return;
    }
    let facing = runtime::state_property(&text, "facing").unwrap_or_default();
    let Some(step) = runtime::face_step(facing) else {
        return;
    };
    let source = runtime::offset(pos, runtime::negate(step));
    let source_ok = match level.block_state(host, source) {
        Some(source_state) => {
            let source_text = host.block_state_string(source_state);
            source_text.is_some_and(|text| {
                runtime::block_name(&text) == runtime::KINETIC_BRIDGE
                    && runtime::state_property(&text, "facing") == Some(facing)
            })
        }
        None => false,
    };
    if !source_ok {
        level.remove_block(host, pos, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pin_state_parses_axis_and_speed() {
        let live = parse_state("createconnected:shear_pin[axis=z,speed=rev]").expect("pin");
        assert_eq!(live.name, PIN);
        assert_eq!(live.axis, Axis::Z);
        assert_eq!(live.speed, SpeedClass::Rev);
    }

    #[test]
    fn parent_kinetic_states_parse_by_create_reborn_id() {
        let shaft = parse_state("create_reborn:shaft[axis=x,speed=fwd]").expect("shaft");
        assert_eq!(shaft.axis, Axis::X);
        assert_eq!(shaft.speed, SpeedClass::Fwd);
        let motor =
            parse_state("create_reborn:creative_motor[facing=south,speed=stop]").expect("motor");
        assert_eq!(motor.axis, Axis::Z);
    }

    #[test]
    fn a_crank_wheel_state_parses_as_a_kinetic_neighbour() {
        let state = "createconnected:crank_wheel[axis=x,facing=east,speed=fwd]";
        let crank = parse_state(state).expect("crank wheel");
        assert_eq!(crank.axis, Axis::X);
        assert_eq!(crank.speed, SpeedClass::Fwd);
        let state = "createconnected:large_crank_wheel[axis=z,facing=down,speed=stop]";
        let large = parse_state(state).expect("large crank wheel");
        assert_eq!(large.axis, Axis::Z);
        assert_eq!(large.speed, SpeedClass::Stop);
    }

    #[test]
    fn upstream_create_ids_and_vanilla_are_not_kinetics_here() {
        assert!(parse_state("create:shaft[axis=x]").is_none());
        assert!(parse_state("minecraft:iron_block").is_none());
        assert!(parse_state("minecraft:stone").is_none());
    }

    #[test]
    fn every_landed_parent_kinetic_state_parses() {
        let gearbox = parse_state("create_reborn:gearbox[axis=x,speed=fwd]").expect("gearbox");
        assert_eq!(gearbox.axis, Axis::X);
        assert_eq!(gearbox.speed, SpeedClass::Fwd);
        let gauge =
            parse_state("create_reborn:speedometer[facing=up,speed=rev]").expect("speedometer");
        assert_eq!(gauge.axis, Axis::Y);
        assert_eq!(gauge.speed, SpeedClass::Rev);
    }

    #[test]
    fn belt_runs_bind_and_water_wheel_fillers_do_not() {
        let belt = parse_state("create_reborn:belt[axis=x,speed=fwd]").expect("belt run");
        assert_eq!(belt.axis, Axis::X);
        assert_eq!(belt.speed, SpeedClass::Fwd);
        assert!(
            parse_state("create_reborn:large_water_wheel[axis=x,extension=true,speed=fwd]")
                .is_none()
        );
        assert!(
            parse_state("create_reborn:large_water_wheel[axis=x,extension=false,speed=fwd]")
                .is_some()
        );
    }

    #[test]
    fn an_encased_cross_state_is_met_as_a_cross() {
        for id in [
            runtime::ANDESITE_ENCASED_CROSS,
            runtime::BRASS_ENCASED_CROSS,
        ] {
            let state = format!("{id}[axis=y]");
            assert_eq!(
                met_from_state(&state),
                runtime::Met::Cross { axis: Axis::Y },
                "{id} forwards like the plain cross"
            );
        }
    }

    #[test]
    fn the_placement_view_reads_player_look_and_sneak() {
        use mod_api::{BlockPos, Direction, PlacementContext};
        let mut context = PlacementContext::new(BlockPos::new(0, 100, 0), Direction::East, None);
        context.sneaking = true;
        context.yaw = 90.0;
        context.pitch = 0.0;
        assert_eq!(placement_view(&context), (true, "west"));
        context.sneaking = false;
        context.yaw = 0.0;
        context.pitch = 0.0;
        assert_eq!(placement_view(&context), (false, "south"));
        // ABI 1 PlacementContext carries only player look angles. The SDK has no
        // PlacementSource::Directional, so directional-placer placement cannot be represented here.
    }
}
