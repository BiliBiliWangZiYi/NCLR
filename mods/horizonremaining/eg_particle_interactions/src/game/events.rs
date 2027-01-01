// The game side of the mod's mixins: what each hooked Horizon method, and each tick, hands to
// `spawn.rs`.

use std::collections::HashMap;
use std::ops::ControlFlow;
use std::sync::Mutex;

use horizon_client::items::ItemStack;
use horizon_client::particles::{ParticleOptions, ParticleType};
use horizon_core::position::BlockPos;
use horizon_world::fluid::{FluidKind, FluidState};
use horizon_world::registry::BlockStateId;
use horizon_core::random::RandomSource;
use mod_eg_particle_interactions::bridge::{self, Origin, Queued};
use mod_eg_particle_interactions::config;

use super::pi_emit_eg_particle_interactions::{self as emit, block_preset, fluid_preset};
use super::pi_particles_eg_particle_interactions::{
    Context, fluid_at_block, fluid_of, random_between_int,
};
use super::pi_spawn_eg_particle_interactions::{self as spawn, containing, offset};
use crate::game::{Game, Hit, InteractTarget};
use crate::game::remote_vehicles::PickKind;
use horizon_client::first_person::Hand;

fn hidden(game: &Game<'_>) -> bool {
    game.settings.extras.hide_block_particles
}

/// `ClientLevel.addDestroyBlockEffect`: the mod's particles instead of the vanilla boxes.
pub(crate) fn destroy(game: &mut Game<'_>, pos: [i32; 3], state: BlockStateId) -> ControlFlow<()> {
    // The integrated server runs these too; particles are the client's.
    if !game.options.execution_role.is_client() {
        return ControlFlow::Continue(());
    }
    if hidden(game) {
        return ControlFlow::Continue(());
    }
    spawn::block_break(game, pos, state);
    ControlFlow::Break(())
}

/// `ClientLevel.addBreakingParticles`
pub(crate) fn crack(
    game: &mut Game<'_>,
    pos: [i32; 3],
    face: [i32; 3],
    state: BlockStateId,
) -> ControlFlow<()> {
    // The integrated server runs these too; particles are the client's.
    if !game.options.execution_role.is_client() {
        return ControlFlow::Continue(());
    }
    if hidden(game) || spawn::is_air(game, state) {
        return ControlFlow::Continue(());
    }
    let pack = emit::pack(game);
    let preset = block_preset(game, &pack, state, "block/crack");
    let (id, over) = preset.random(&pack);
    if id == emit::VANILLA {
        // The game's own crumb, made here so that its texture can be aligned to pixels.
        if !config::with(|c| c.general.pixel_consistent_terrain_particles) {
            return ControlFlow::Continue(());
        }
        emit::crack_crumb(game, pos, face, state);
        return ControlFlow::Break(());
    }
    let boxes = game.particle_shape(pos, state);
    let random = game.particles.random();
    if let Some(at) = horizon_client::particles::breaking_position(random, pos, face, &boxes) {
        let context = Context::block(state, pos);
        emit::spawn_override(game, &pack, &over, "block/crack", &context, at, [0.0; 3]);
    }
    ControlFlow::Break(())
}

/// Level events 1030 (`AnvilBlock`) and 1042 (`GrindstoneBlock`).
pub(crate) fn level_events(game: &mut Game<'_>, events: &[horizon_world::level::LevelEvent]) {
    // The integrated server runs these too; particles are the client's.
    if !game.options.execution_role.is_client() {
        return;
    }
    for event in events {
        if let horizon_world::level::LevelEvent::LevelEvent { id, pos, .. } = event {
            match id {
                1030 => spawn::anvil_sparks(game, [pos.x, pos.y, pos.z]),
                1042 => spawn::grindstone_sparks(game, [pos.x, pos.y, pos.z]),
                _ => {}
            }
        }
    }
}

/// `ParticleUtils.spawnSmashAttackParticles`, each dust pillar replaced by the block's override.
pub(crate) fn smash(game: &mut Game<'_>, pos: BlockPos, count: i32) -> ControlFlow<()> {
    // The integrated server runs these too; particles are the client's.
    if !game.options.execution_role.is_client() {
        return ControlFlow::Continue(());
    }
    let state = game.world.block(pos.x, pos.y, pos.z);
    if game.particle_sprite(state, [pos.x, pos.y, pos.z]).is_none() {
        return ControlFlow::Break(());
    }
    let center = [f64::from(pos.x) + 0.5, f64::from(pos.y) + 1.0, f64::from(pos.z) + 0.5];
    let pack = emit::pack(game);
    let accurate = config::with(|c| c.items.accurate_mace_smash);
    let dust = |game: &mut Game<'_>, at: [f64; 3], velocity: [f64; 3]| {
        let block = containing(at);
        let under = spawn::state_at(game, spawn::below(block));
        let shown = if accurate && !spawn::is_air(game, under) { under } else { state };
        let origin = "block/mace_smash";
        let preset = block_preset(game, &pack, shown, origin);
        let (id, over) = preset.random(&pack);
        let spread = if id == emit::VANILLA { 1.0 } else { 3.5 };
        let up = velocity[1] + game.particles.level_random().next_gaussian() * spread;
        let close = at[1] - at[1].floor() < 0.01;
        let y = if close { at[1] + 0.1 } else { at[1] };
        let context = Context::block(shown, block);
        let speed = [velocity[0], up, velocity[2]];
        emit::spawn_override(game, &pack, &over, origin, &context, [at[0], y, at[2]], speed);
    };
    for (amount, spread, ring) in [(count as f32 / 3.0, f64::from(0.2f32), 0.0), (count as f32 / 1.5, f64::from(0.05f32), 3.5)] {
        let mut i = 0;
        while (i as f32) < amount {
            let r = game.particles.random();
            let angle = f64::from(i);
            let x = center[0] + ring * angle.cos() + r.next_gaussian() / 2.0;
            let z = center[2] + ring * angle.sin() + r.next_gaussian() / 2.0;
            let v = [
                r.next_gaussian() * spread,
                r.next_gaussian() * spread,
                r.next_gaussian() * spread,
            ];
            dust(game, [x, center[1], z], v);
            i += 1;
        }
    }
    ControlFlow::Break(())
}

/// `FallingBlock.isFree`
fn is_free(game: &Game<'_>, state: BlockStateId) -> bool {
    let facts = game.res.facts().get(state);
    spawn::is_air(game, state)
        || facts.replaceable
        || fluid_of(game, state).is_some_and(|_| facts.has_class("LiquidBlock"))
        || emit::tag(game, "block", "minecraft:fire").contains(&*facts.name)
}

/// `Block.isFaceFull(collisionShape, UP)`
fn top_full(game: &Game<'_>, state: BlockStateId) -> bool {
    game.res.behaviours().collision_shape(state).is_some_and(|shape| {
        shape.boxes().iter().any(|b| {
            b.max.y >= 1.0 && b.min.x <= 0.0 && b.max.x >= 1.0 && b.min.z <= 0.0 && b.max.z >= 1.0
        })
    })
}

/// The `animateTick` injects of the fire, campfire, furnace, smoker, leaves, falling, seagrass and
/// lava mixins.
pub(crate) fn animate(game: &mut Game<'_>, state: BlockStateId, pos: [i32; 3]) {
    // The integrated server runs these too; particles are the client's.
    if !game.options.execution_role.is_client() {
        return;
    }
    let facts = game.res.facts().get(state);
    let name = facts.name.clone();
    let fire = facts.has_class("BaseFireBlock");
    let campfire = facts.has_class("CampfireBlock");
    let leaves = facts.has_class("LeavesBlock") && !facts.has_class("FallingParticlesLeavesBlock");
    let falling = facts.has_class("FallingBlock");
    let lit = emit::property(game, state, "lit") == Some("true");

    if fire {
        for b in game.particle_shape([0; 3], state) {
            spawn::fire_sparks(game, state, pos, b);
        }
    }
    if campfire && lit {
        spawn::campfire_sparks(game, pos, state);
    }
    match &*name {
        "minecraft:furnace" => spawn::furnace_front(game, pos, state, false),
        "minecraft:blast_furnace" if lit => spawn::furnace_front(game, pos, state, true),
        "minecraft:smoker" if lit => spawn::smoker_smoke(game, pos),
        _ => {}
    }
    if leaves && spawn::float() < 0.01 {
        let under = spawn::state_at(game, spawn::below(pos));
        if !top_full(game, under) {
            spawn::falling_leaves(game, pos);
        }
    }
    if falling {
        let under = spawn::below(pos);
        let below = spawn::state_at(game, under);
        if !is_free(game, below)
            && !game.res.behaviours().is_face_sturdy_rigid(below, horizon_core::geometry::Direction::Up)
            && spawn::int_between(0, 15) == 0
        {
            let at = [
                f64::from(pos[0]) + spawn::double(),
                f64::from(pos[1]) - f64::from(0.05f32),
                f64::from(pos[2]) + spawn::double(),
            ];
            unstable(game, state, pos, at);
        }
    }
    spawn::bubble_stream(game, pos, state);
    let fluid = fluid_at_block(game, pos);
    if let Some(fluid) = fluid
        && matches!(fluid.kind(), FluidKind::Lava | FluidKind::FlowingLava)
    {
        let above = spawn::state_at(game, [pos[0], pos[1] + 1, pos[2]]);
        if spawn::is_air(game, above) {
            // The inject sits on both `nextInt` calls of `LavaFluid.animateTick`.
            spawn::lava_pop(game, pos, fluid);
            spawn::lava_pop(game, pos, fluid);
        }
    }
}

/// `FallingBlockMixin.overrideParticles`
fn unstable(game: &mut Game<'_>, state: BlockStateId, pos: [i32; 3], at: [f64; 3]) {
    let pack = emit::pack(game);
    let origin = "block/falling_block_unstable";
    let preset = block_preset(game, &pack, state, origin);
    preset.spawn(game, &pack, origin, &Context::block(state, pos), at, [0.0, f64::from(-0.1f32), 0.0]);
}

fn add_back(game: &mut Game<'_>, options: &ParticleOptions, at: [f64; 3], velocity: [f64; 3]) {
    bridge::bypass(true);
    if !(config::with(|c| c.general.pixel_consistent_terrain_particles) && emit::push_crumb(game, options, at, velocity)) {
        game.particles.add(options, at, velocity);
    }
    bridge::bypass(false);
}

/// `ParticleEngineMixin`: a block crumb replaced by the block's `BLOCK_GENERIC` override.
fn generic(game: &mut Game<'_>, state: BlockStateId, options: &ParticleOptions, at: [f64; 3], velocity: [f64; 3]) {
    let pack = emit::pack(game);
    let origin = "block/generic";
    let preset = block_preset(game, &pack, state, origin);
    let (id, over) = preset.random(&pack);
    if id == emit::VANILLA {
        add_back(game, options, at, velocity);
        return;
    }
    let close = at[1] - at[1].floor() < 0.01;
    let y = if close { at[1] + 0.1 } else { at[1] };
    let context = Context::block(state, containing(at));
    emit::spawn_override(game, &pack, &over, origin, &context, [at[0], y, at[2]], velocity);
}

/// `FluidBubbles_EntityMixin`
fn splash(game: &mut Game<'_>, options: &ParticleOptions, at: [f64; 3], velocity: [f64; 3]) {
    let origin = if options.ty == ParticleType::Bubble {
        "fluid/water/entity_entered_bubbles"
    } else {
        "fluid/water/entity_entered"
    };
    let pack = emit::pack(game);
    let preset = fluid_preset(&pack, Some(FluidState::WATER), origin);
    let (id, over) = preset.random(&pack);
    let context = Context::fluid(FluidState::WATER, containing(at));
    if id == emit::VANILLA || emit::has_no_emitter(game, &pack, &over, origin, &context) {
        add_back(game, options, at, velocity);
        return;
    }
    let up = if velocity[1] == 0.0 && (velocity[0] != 0.0 || velocity[2] != 0.0) {
        0.1
    } else {
        f64::from(spawn::float()) * 0.2 + 0.05
    };
    emit::spawn_override(game, &pack, &over, origin, &context, at, [velocity[0], up, velocity[2]]);
}

/// The particles the engine's mixins held back.
fn drain(game: &mut Game<'_>) {
    for Queued { origin, options, position: at, velocity } in bridge::take() {
        let options = match options.downcast::<ParticleOptions>() {
            Ok(options) => *options,
            Err(other) => match other.downcast_ref::<&'static str>() {
                Some(&"bubble") => ParticleOptions::simple(ParticleType::Bubble),
                _ => ParticleOptions::simple(ParticleType::Splash),
            },
        };
        match origin {
            Origin::Crumb => add_back(game, &options, at, velocity),
            Origin::Generic { state } => generic(game, BlockStateId(state), &options, at, velocity),
            Origin::Sprint { state } => {
                let state = BlockStateId(state);
                let pack = emit::pack(game);
                let name = "block/sprinted_on";
                let preset = block_preset(game, &pack, state, name);
                let (id, over) = preset.random(&pack);
                if id == emit::VANILLA {
                    generic(game, state, &options, at, velocity);
                    continue;
                }
                // The block under the feet (`getOnPosLegacy`); the crumb starts 0.1 above them.
                let on = containing([at[0], at[1] - 0.3, at[2]]);
                let speed = velocity.map(|v| v * 0.5);
                emit::spawn_override(game, &pack, &over, name, &Context::block(state, on), at, speed);
            }
            Origin::Splash => splash(game, &options, at, velocity),
            Origin::Leaves { pos } => {
                if spawn::falling_leaves(game, pos) {
                    add_back(game, &options, at, velocity);
                }
            }
            Origin::FallingDust { pos } => {
                let state = spawn::state_at(game, pos);
                if game.res.facts().get(state).has_class("FallingBlock") {
                    // The mod's `isFree` is "the block below cannot support a rigid block".
                    let under = spawn::state_at(game, spawn::below(pos));
                    let rigid = horizon_core::geometry::Direction::Up;
                    if !game.res.behaviours().is_face_sturdy_rigid(under, rigid) {
                        unstable(game, state, pos, at);
                    }
                } else {
                    add_back(game, &options, at, velocity);
                }
            }
            Origin::Furnace => {
                // `FurnaceBlock.animateTick`: up to 0.52 from the middle, so just outside the block's face.
                let furnace = [[0.0, 0.0], [0.03, 0.0], [-0.03, 0.0], [0.0, 0.03], [0.0, -0.03]].iter().any(|d| {
                    let pos = containing([at[0] + d[0], at[1], at[2] + d[1]]);
                    let state = spawn::state_at(game, pos);
                    &*game.res.facts().get(state).name == "minecraft:furnace"
                });
                if !furnace {
                    add_back(game, &options, at, velocity);
                }
            }
            Origin::Honey => {
                let pos = containing(at);
                let context = Context::block(spawn::state_at(game, pos), pos);
                let pack = emit::pack(game);
                let set = spawn::rules("ambient/beehive_drip");
                let at = [at[0], at[1] + 0.047, at[2]];
                emit::from_rules(game, &pack, &set, &context, at, velocity);
            }
        }
    }
}

// Right clicks: the states around the clicked block before, compared after.

struct Snapshot {
    pos: [i32; 3],
    beside: [i32; 3],
    face: [i32; 3],
    point: [f64; 3],
    old: BlockStateId,
    old_beside: BlockStateId,
    fluid: Option<FluidState>,
    fluid_beside: Option<FluidState>,
    held: Option<ItemStack>,
    /// Ticks waited for the click's change: a server's answer comes later.
    waited: u8,
}

static CLICK: Mutex<Option<Snapshot>> = Mutex::new(None);

/// Before `use_target_then_item` or `remote_use_item_on`.
pub(crate) fn before_use(game: &mut Game<'_>, hit: Option<&Hit>) {
    // The integrated server runs these too; particles are the client's.
    if !game.options.execution_role.is_client() {
        return;
    }
    after_use(game);
    let mut click = CLICK.lock().unwrap_or_else(|e| e.into_inner());
    let picked;
    let hit = match hit {
        Some(hit) => hit,
        None => match game.pick() {
            Some(found) => {
                picked = found;
                &picked
            }
            None => return,
        },
    };
    let (pos, beside) = (hit.pos, hit.beside());
    *click = Some(Snapshot {
        pos,
        beside,
        face: hit.face,
        point: hit.point,
        old: spawn::state_at(game, pos),
        old_beside: spawn::state_at(game, beside),
        fluid: fluid_at_block(game, pos),
        fluid_beside: fluid_at_block(game, beside),
        held: game.held().cloned(),
        waited: 0,
    });
}

/// The tick after it: what `BlockItem`, `BucketItem`, `FlintAndSteelItem`, `FireChargeItem`,
/// `BlockTransformer`, the cauldron, TNT and redstone mixins spawn.
fn after_use(game: &mut Game<'_>) {
    let mut click = CLICK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(s) = click.as_mut() else { return };
    let new = spawn::state_at(game, s.pos);
    let new_beside = spawn::state_at(game, s.beside);
    if new == s.old
        && new_beside == s.old_beside
        && fluid_at_block(game, s.pos) == s.fluid
        && fluid_at_block(game, s.beside) == s.fluid_beside
    {
        s.waited += 1;
        if s.waited > 10 {
            *click = None;
        }
        return;
    }
    let Some(s) = click.take() else { return };
    drop(click);
    if let Some(held) = &s.held {
        item_used(game, &s, &held.item.clone(), new, new_beside);
    }
    if new != s.old {
        redstone(game, s.pos, s.old, new);
    }
}

fn item_used(game: &mut Game<'_>, s: &Snapshot, item: &str, new: BlockStateId, new_beside: BlockStateId) {
    let old_name = emit::block_name(game, s.old);
    let changed = new != s.old;
    let lit = changed
        && emit::property(game, s.old, "lit") == Some("false")
        && emit::property(game, new, "lit") == Some("true");

    if old_name == "minecraft:tnt" && changed {
        match item {
            "minecraft:flint_and_steel" => spawn::flint_sparks(game, s.pos, true),
            "minecraft:fire_charge" => spawn::fire_charge_smoke(game, s.pos),
            _ => {}
        }
        return;
    }
    match item {
        "minecraft:flint_and_steel" => {
            if lit {
                spawn::flint_sparks(game, s.pos, true);
            } else if new_beside != s.old_beside {
                spawn::flint_sparks(game, s.beside, false);
            }
            return;
        }
        "minecraft:fire_charge" => {
            if lit {
                spawn::fire_charge_smoke(game, s.pos);
            } else if new_beside != s.old_beside {
                spawn::fire_charge_smoke(game, s.beside);
            }
            return;
        }
        _ => {}
    }

    if old_name.ends_with("cauldron") && changed {
        match item {
            "minecraft:water_bucket" => spawn::fluid_placed(game, s.pos, FluidState::WATER),
            "minecraft:lava_bucket" => {
                spawn::fluid_placed(game, s.pos, FluidState::new(FluidKind::Lava, 8, false));
            }
            _ => {
                if let Some(state) = game.items().get(item).and_then(|i| i.block) {
                    spawn::block_place(game, s.pos, state);
                }
            }
        }
        return;
    }

    let name = game.pack.assets.registry.state(new).map(|n| n.name.to_string());
    let tool = changed && name.is_some_and(|n| n != old_name);
    if tool {
        let tagged = |game: &Game<'_>, tag: &str| emit::tag(game, "item", tag).contains(item);
        let kind = if tagged(game, "minecraft:axes") {
            Some(spawn::Tool::Strip)
        } else if tagged(game, "minecraft:hoes") {
            Some(spawn::Tool::Till)
        } else if tagged(game, "minecraft:shovels") {
            Some(spawn::Tool::Flatten)
        } else {
            None
        };
        if let Some(kind) = kind {
            spawn::tool_particles(game, kind, s.pos, s.old, new, s.point, s.face);
            return;
        }
    }

    if item.ends_with("_bucket") && item != "minecraft:powder_snow_bucket" && item != "minecraft:milk_bucket" {
        let now = fluid_at_block(game, s.pos);
        let now_beside = fluid_at_block(game, s.beside);
        if let Some(fluid) = now
            && now != s.fluid
        {
            spawn::fluid_placed(game, s.pos, fluid);
        } else if let Some(fluid) = now_beside
            && now_beside != s.fluid_beside
        {
            spawn::fluid_placed(game, s.beside, fluid);
        }
        return;
    }

    // `BlockItem`: the block the held item places appeared at the clicked block or beside it.
    let placed = |game: &Game<'_>, state: BlockStateId| &*game.res.facts().get(state).item == item;
    if changed && placed(game, new) {
        spawn::block_place(game, s.pos, new);
    } else if new_beside != s.old_beside && placed(game, new_beside) {
        spawn::block_place(game, s.beside, new_beside);
    }
}

/// `ParticlePositionHelpers.getRedstoneRepeaterInteractionPos` / `…Comparator…`
fn diode_position(facing: &str, delay: Option<i32>) -> [f64; 2] {
    let along = match delay {
        Some(delay) => [9.0, 7.0, 5.0, 3.0][(delay.clamp(1, 4) - 1) as usize] / 16.0,
        None => 13.0 / 16.0,
    };
    match (facing, delay.is_some()) {
        ("north", _) => [0.5, along],
        ("east", _) => [1.0 - along, 0.5],
        ("south", _) => [0.5, 1.0 - along],
        _ => [along, 0.5],
    }
}

/// The repeater, comparator and redstone wire mixins.
fn redstone(game: &mut Game<'_>, pos: [i32; 3], old: BlockStateId, new: BlockStateId) {
    let name = emit::block_name(game, new);
    if name != emit::block_name(game, old) {
        return;
    }
    let differs = |game: &Game<'_>, key: &str| emit::property(game, old, key) != emit::property(game, new, key);
    let facing = emit::property(game, new, "facing").unwrap_or("north").to_owned();
    let delay = emit::property(game, new, "delay").and_then(|d| d.parse::<i32>().ok());
    let used = match name.as_str() {
        "minecraft:repeater" if differs(game, "delay") => Some(diode_position(&facing, delay)),
        "minecraft:comparator" if differs(game, "mode") => Some(diode_position(&facing, None)),
        _ => None,
    };
    if let Some([x, z]) = used {
        let at = offset(pos, [x, f64::from(0.4f32), z]);
        spawn::redstone_dust(game, new, at, [0.15; 3]);
    }
    // `updatesOnShapeChange` follows only a click that turned a cross into a dot or back.
    let sides = |game: &Game<'_>, state, connected: bool| {
        ["north", "east", "south", "west"]
            .iter()
            .all(|side| (emit::property(game, state, side) != Some("none")) == connected)
    };
    if name == "minecraft:redstone_wire"
        && ((sides(game, old, false) && sides(game, new, true))
            || (sides(game, old, true) && sides(game, new, false)))
    {
        spawn::redstone_dust(game, new, offset(pos, [0.5, f64::from(0.1f32), 0.5]), [0.5, 0.0, 0.5]);
    }
}

/// `BeehiveBlockMixin`: a bottle filled with honey.
pub(crate) fn bottled_honey(game: &mut Game<'_>, pos: [i32; 3]) {
    // The integrated server runs these too; particles are the client's.
    if !game.options.execution_role.is_client() {
        return;
    }
    let state = spawn::state_at(game, pos);
    if emit::property(game, state, "honey_level") != Some("5") {
        return;
    }
    spawn::honey_on_player(game);
    let Some(face) = game.pick().filter(|hit| hit.pos == pos).map(|hit| hit.face) else { return };
    let at = offset(pos, std::array::from_fn(|i| 0.5 + f64::from(face[i]) * 0.55));
    spawn::honey_at_hive(game, at, face);
}

/// `BeehiveBlockMixin` on a client with a server, whose clicks do not reach `use_beehive`.
pub(crate) fn remote_honey(game: &mut Game<'_>, hand: Hand) {
    if !game.options.execution_role.is_client() {
        return;
    }
    let held = game.with_hand(hand, |g| g.held().cloned());
    if !held.is_some_and(|stack| &*stack.item == "minecraft:glass_bottle") {
        return;
    }
    // Sneaking with something in a hand passes the block by.
    if game.remote_shift_down() {
        return;
    }
    let Some(pos) = game.pick().map(|hit| hit.pos) else { return };
    bottled_honey(game, pos);
}

/// `BrushItem.spawnDustParticles` with the mod's wrap.
pub(crate) fn brush(game: &mut Game<'_>, hit: &Hit, off_hand: bool) -> ControlFlow<()> {
    // The integrated server runs these too; particles are the client's.
    if !game.options.execution_role.is_client() {
        return ControlFlow::Continue(());
    }
    let behaviour = config::with(|c| c.items.brush);
    if behaviour == "none" {
        return ControlFlow::Break(());
    }
    let state = spawn::state_at(game, hit.pos);
    if game.particle_sprite(state, hit.pos).is_none() {
        return ControlFlow::Break(());
    }
    let arm = if off_hand == game.settings.main_hand_left { 1.0 } else { -1.0 };
    let view = crate::game::view_vector(game.yaw, game.pitch);
    let (dx, dz) = match hit.face {
        [0, _, 0] => (view[2], -view[0]),
        [0, 0, -1] => (1.0, -0.1),
        [0, 0, 1] => (-1.0, 0.1),
        [-1, 0, 0] => (-0.1, -1.0),
        _ => (0.1, 1.0),
    };
    let count = 7 + game.particles.level_random().next_int_bound(5).unwrap_or(0);
    let pack = emit::pack(game);
    let origin = "block/brushed";
    let preset = block_preset(game, &pack, state, origin);
    let context = Context::block(state, hit.pos);
    let step = hit.face.map(f64::from);
    let at: [f64; 3] = std::array::from_fn(|i| hit.point[i] + step[i] * 0.05);
    for _ in 0..count {
        let speed = [
            dx * arm * spawn::double() + step[0] * 0.05,
            spawn::double() * step[1],
            dz * arm * spawn::double() + step[2] * 0.05,
        ];
        let (id, over) = preset.random(&pack);
        let plain = id == emit::VANILLA || id == emit::EMPTY;
        if behaviour == "block_override_or_vanilla" || !plain {
            emit::spawn_override(game, &pack, &over, origin, &context, at, speed);
        } else {
            let set = spawn::rules("interaction/brush_dust_emission");
            emit::from_rules(game, &pack, &set, &context, at, speed);
        }
    }
    ControlFlow::Break(())
}

// Item frames.

fn frame_particles(game: &mut Game<'_>, i: usize) {
    let frame = &game.item_frames[i];
    let (low, high) = frame.bounds();
    let step = spawn::direction_step(
        ["down", "up", "north", "south", "west", "east"][usize::from(frame.facing.min(5))],
    );
    let glow = frame.glow;
    let at = std::array::from_fn(|a| (low[a] + high[a]) / 2.0);
    let bounds = [low[0], low[1], low[2], high[0], high[1], high[2]];
    spawn::item_frame(game, at, bounds, step, glow);
}

/// `ItemFrameMixin.spawnParticlesOnInteract`
pub(crate) fn frame_interact(game: &mut Game<'_>, target: Option<InteractTarget>) {
    // The integrated server runs these too; particles are the client's.
    if !game.options.execution_role.is_client() {
        return;
    }
    let found = match target {
        Some(t) => game.item_frames.iter().position(|f| f.id as i64 == i64::from(t.id)).map(|i| (i, 0.0)),
        None => game.frame_hit(),
    };
    let Some((i, distance)) = found else { return };
    if (target.is_none() && !game.before_block(distance)) || game.item_frames[i].fixed {
        return;
    }
    if game.item_frames[i].item.is_some() || game.held().is_some() {
        frame_particles(game, i);
    }
}

/// The same, on the click path of a client with a server: the frame under the crosshair.
pub(crate) fn frame_used(game: &mut Game<'_>, hand: Hand) {
    // The integrated server runs these too; particles are the client's.
    if !game.options.execution_role.is_client() {
        return;
    }
    let Some(pick) = game.crosshair_entity(false) else { return };
    if pick.kind != PickKind::Object {
        return;
    }
    let id = pick.object_hit().id;
    let Some(i) = game.item_frames.iter().position(|f| f.id as i32 == id) else { return };
    let frame = &game.item_frames[i];
    // `interact` answers `SUCCESS` with an item in the frame or in the hand.
    if !frame.fixed && (frame.item.is_some() || game.with_hand(hand, |g| g.held().is_some())) {
        frame_particles(game, i);
    }
}

/// `ItemFrameMixin.spawnParticlesOnDamage`: the held item knocked out.
pub(crate) fn frame_hurt(game: &mut Game<'_>, i: usize) {
    // The integrated server runs these too; particles are the client's.
    if !game.options.execution_role.is_client() {
        return;
    }
    if game.item_frames.get(i).is_some_and(|f| f.item.is_some() && !f.fixed) {
        frame_particles(game, i);
    }
}

pub(crate) fn frame_attacked(game: &mut Game<'_>, id: i32) {
    // The integrated server runs these too; particles are the client's.
    if !game.options.execution_role.is_client() {
        return;
    }
    if let Some(i) = game.item_frames.iter().position(|f| f.id as i32 == id) {
        frame_hurt(game, i);
    }
}

/// `ProjectileBreakingParticles` velocity fix: a thrown item's crumbs fly out as `ItemParticle`'s do.
pub(crate) fn burst(game: &mut Game<'_>, at: [f64; 3], stack: ItemStack, egg: bool) {
    // The integrated server runs these too; particles are the client's.
    if !game.options.execution_role.is_client() {
        return;
    }
    let options = game.item_particle(&stack);
    let spread = if egg { 0.05 } else { 0.1 };
    for _ in 0..8 {
        let base: [f64; 3] = if egg {
            let r = game.particles.random();
            std::array::from_fn(|_| (f64::from(r.next_float()) - 0.5) * 0.08)
        } else {
            [0.0; 3]
        };
        let velocity = std::array::from_fn(|i| {
            let sign = if spawn::double() < 0.5 { spread } else { -spread };
            base[i] + (spawn::double() - 0.5) * spread + sign
        });
        game.particles.add(&options, at, velocity);
    }
}

// Every client tick: the entities whose ticks the mod injects into.

struct Watch {
    /// The level the particles are in: its dimension and the engine's tick count.
    dimension: String,
    engine_ticks: u64,
    /// Falling blocks: position, velocity, state.
    falling: HashMap<u32, ([f64; 3], [f64; 3], BlockStateId)>,
    bolts: Vec<u32>,
    /// The block each sulfur cube holds.
    cubes: HashMap<u32, Option<BlockStateId>>,
    rustle: i32,
}

static WATCH: Mutex<Option<Watch>> = Mutex::new(None);

fn watch() -> Watch {
    Watch { dimension: String::new(), engine_ticks: 0, falling: HashMap::new(), bolts: Vec::new(), cubes: HashMap::new(), rustle: 0 }
}

pub(crate) fn tick(game: &mut Game<'_>) {
    // The integrated server runs these too; particles are the client's.
    if !game.options.execution_role.is_client() {
        return;
    }
    let mut stored = WATCH.lock().unwrap_or_else(|e| e.into_inner());
    let seen = stored.get_or_insert_with(watch);
    // `ParticleEngine.setLevel`: another dimension, or another engine (its tick count starts over).
    let dimension = game.dim.id();
    let ticks = game.particles.polytone_ticks;
    if seen.dimension != dimension || ticks < seen.engine_ticks {
        *seen = watch();
        seen.dimension = dimension.to_owned();
        super::pi_particles_eg_particle_interactions::clear();
        bridge::take();
        emit::forget_tags();
    }
    seen.engine_ticks = ticks;
    after_use(game);
    drain(game);
    falling_blocks(game, seen);
    bolts(game, seen);
    minecarts(game);
    sulfur_cubes(game, seen);
    rustle(game, seen);
    let pack = emit::pack(game);
    super::pi_particles_eg_particle_interactions::tick(game, &pack);
}

fn falling_blocks(game: &mut Game<'_>, seen: &mut Watch) {
    let now: HashMap<u32, ([f64; 3], [f64; 3], BlockStateId)> = game
        .falling
        .iter()
        .map(|f| {
            let p = [f.position.x, f.position.y, f.position.z];
            (f.id, (p, [f.velocity.x, f.velocity.y, f.velocity.z], f.state))
        })
        .collect();
    for (id, (at, motion, state)) in &seen.falling {
        let brushable = game.res.facts().get(*state).has_class("BrushableBlock");
        if !now.contains_key(id) && !brushable {
            spawn::falling_land(game, *state, *at, *motion);
        }
    }
    for (at, motion, state) in now.values() {
        let speed = motion.iter().map(|v| v * v).sum::<f64>().sqrt() as f32;
        if spawn::float() < speed.clamp(0.0, 0.98) {
            spawn::falling_random(game, *state, *at, *motion);
        }
    }
    seen.falling = now;
}

fn bolts(game: &mut Game<'_>, seen: &mut Watch) {
    let now: Vec<(u32, [f64; 3])> = game.bolts.iter().map(|b| (b.id, b.at)).collect();
    for (id, at) in &now {
        if !seen.bolts.contains(id) {
            spawn::lightning(game, *at);
        }
    }
    seen.bolts = now.into_iter().map(|b| b.0).collect();
}

/// `Entity.isInWater` for a minecart's 0.98 by 0.7 box.
fn touching_water(game: &mut Game<'_>, [x, y, z]: [f64; 3]) -> bool {
    let low = containing([x - 0.489, y + 0.001, z - 0.489]);
    let high = containing([x + 0.489, y + 0.699, z + 0.489]);
    (low[0]..=high[0]).any(|bx| {
        (low[1]..=high[1]).any(|by| {
            (low[2]..=high[2]).any(|bz| {
                let fluid = fluid_at_block(game, [bx, by, bz]);
                spawn::is_water(fluid)
                    && fluid.is_some_and(|f| f64::from(by) + f64::from(f.amount()) / 9.0 > y + 0.001)
            })
        })
    })
}

fn minecarts(game: &mut Game<'_>) {
    let carts: Vec<(u32, spawn::Cart)> = game
        .carts
        .iter()
        .map(|c| {
            let position = [c.position.x, c.position.y, c.position.z];
            let cart = spawn::Cart {
                position,
                yaw: c.yaw,
                pitch: c.pitch,
                on_rails: false,
                has_passenger: false,
                has_block: c.kind != horizon_gameplay::minecarts::CartKind::Rideable
                    || c.custom_display.is_some(),
                motion: [c.velocity.x, c.velocity.y, c.velocity.z],
                max_speed: 0.4,
            };
            (c.id, cart)
        })
        .collect();
    for (id, mut cart) in carts {
        let pos = containing(cart.position);
        if spawn::is_water(fluid_at_block(game, pos)) {
            continue;
        }
        let state = spawn::state_at(game, pos);
        cart.on_rails = game.res.facts().get(state).has_class("BaseRailBlock");
        // `isInWater() ? 0.2 : 0.4`: the cart can touch water from the block next to it.
        if touching_water(game, cart.position) {
            cart.max_speed = 0.2;
        }
        cart.has_passenger = game.cart_is_vehicle(id);
        spawn::minecart_sparks(game, &cart);
    }
}

/// `SulfurCubeMixin.equipItem`: a cube took a block in.
fn sulfur_cubes(game: &mut Game<'_>, seen: &mut Watch) {
    let now: Vec<(u32, Option<BlockStateId>, [f64; 3], f64, f64)> = game
        .mobs
        .iter()
        .filter(|m| m.species() == horizon_client::mobs::Species::SulfurCube)
        .map(|m| {
            let p = [m.position.x, m.position.y, m.position.z];
            (m.id, game.sulfur_cube_contained_block(m), p, f64::from(m.width()), f64::from(m.height()))
        })
        .collect();
    for (id, block, at, width, height) in &now {
        if let (Some(before), Some(block)) = (seen.cubes.get(id), block)
            && *before != Some(*block)
        {
            let half = width / 2.0;
            let bounds = [at[0] - half, at[1], at[2] - half, at[0] + half, at[1] + height, at[2] + half];
            spawn::sulfur_cube(game, *at, bounds, *block);
        }
    }
    seen.cubes = now.into_iter().map(|c| (c.0, c.1)).collect();
}

/// `LocalPlayer_EntityMixin`: the player brushing through the blocks it stands in.
fn rustle(game: &mut Game<'_>, seen: &mut Watch) {
    let Some(player) = game.player.as_ref() else { return };
    if player.spectator {
        return;
    }
    let bounds = player.bounds();
    let at = [player.position.x, player.position.y, player.position.z];
    let motion = [player.velocity.x, player.velocity.y, player.velocity.z];
    let sprinting = player.sprinting;
    let low = containing([bounds.min.x + 1.0e-5, bounds.min.y + 1.0e-5, bounds.min.z + 1.0e-5]);
    let high = containing([bounds.max.x - 1.0e-5, bounds.max.y - 1.0e-5, bounds.max.z - 1.0e-5]);
    for x in low[0]..=high[0] {
        for y in low[1]..=high[1] {
            for z in low[2]..=high[2] {
                let inside = spawn::state_at(game, [x, y, z]);
                if spawn::is_air(game, inside) {
                    continue;
                }
                if seen.rustle > 0 {
                    seen.rustle -= 1;
                    continue;
                }
                seen.rustle = random_between_int(3, 10);
                let pos = containing([f64::from(x), at[1] + 0.1, f64::from(z)]);
                let state = spawn::state_at(game, pos);
                spawn::disturbance(game, pos, state, at, motion, sprinting);
            }
        }
    }
}

/// The mod's quads, after the engine's.
pub(crate) fn draw(game: &mut Game<'_>, camera: glam::DVec3, partial: f64, out: &mut Vec<horizon_client::mesher::Vertex>) {
    // The integrated server runs these too; particles are the client's.
    if !game.options.execution_role.is_client() {
        return;
    }
    bridge::set_camera(camera.to_array());
    if super::pi_particles_eg_particle_interactions::count() == 0 {
        return;
    }
    let (y_rot, x_rot) = game.posed_rotation.unwrap_or((game.view.y_rot, game.view.x_rot));
    let start = out.len();
    game.mark_motion(start, 0);
    game.mark_material(start, "", horizon_client::gfx::native_entity::EntityKind::Particle);
    super::pi_particles_eg_particle_interactions::draw(game, camera.to_array(), y_rot, x_rot, partial as f32, out);
    game.lit_particles(start..out.len());
}
