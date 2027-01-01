// `SpawnParticles` and `SpawnParticlesUtil`: what each interaction spawns. The hooks that call these
// are in `events.rs` and the mixin helpers.

use std::sync::Arc;

use horizon_client::particles::{ParticleOptions, ParticleType};
use horizon_world::fluid::{FluidKind, FluidState};
use horizon_world::registry::BlockStateId;
use mod_eg_particle_interactions::config;
use mod_eg_particle_interactions::data::Components;

use super::pi_emit_eg_particle_interactions::{self as emit, block_preset, fluid_preset, from_rules};
use super::pi_particles_eg_particle_interactions::{
    Context, fluid_at_block, math_random, random_between, random_between_int, spawn_by_id,
};
use super::pi_resources_eg_particle_interactions::Pack;
use super::pi_types_eg_particle_interactions as types;
use crate::game::Game;

pub(super) const RULES: &str = "eg_particle_interactions:";
pub(super) const FLYING_SPARK: &str = "eg_particle_interactions:spark/flying_spark";

/// `EmitterRuleSetIds`
pub(super) fn rules(path: &str) -> String {
    format!("{RULES}{path}")
}

/// `RandomSource.nextFloat`
pub(super) fn float() -> f32 {
    math_random() as f32
}

/// `RandomSource.nextDouble`
pub(super) fn double() -> f64 {
    math_random()
}

/// `RandomSource.nextIntBetweenInclusive`
pub(super) fn int_between(min: i32, max: i32) -> i32 {
    min + (math_random() * f64::from(max - min + 1)) as i32
}

pub(super) fn containing(p: [f64; 3]) -> [i32; 3] {
    std::array::from_fn(|i| p[i].floor() as i32)
}

pub(super) fn offset(pos: [i32; 3], o: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|i| f64::from(pos[i]) + o[i])
}

fn above(pos: [i32; 3]) -> [i32; 3] {
    [pos[0], pos[1] + 1, pos[2]]
}

pub(super) fn below(pos: [i32; 3]) -> [i32; 3] {
    [pos[0], pos[1] - 1, pos[2]]
}

pub(super) fn state_at(game: &Game<'_>, pos: [i32; 3]) -> BlockStateId {
    game.world.block(pos[0], pos[1], pos[2])
}

/// `BlockState.isAir`
pub(super) fn is_air(game: &Game<'_>, state: BlockStateId) -> bool {
    game.res.facts().is_air(state)
}

/// `BlockState.isSolid`
fn is_solid(game: &Game<'_>, pos: [i32; 3]) -> bool {
    game.res.facts().get(state_at(game, pos)).legacy_solid
}

/// `BlockState.shouldSpawnTerrainParticles`
fn terrain_particles(game: &Game<'_>, state: BlockStateId) -> bool {
    !matches!(
        &*game.res.facts().get(state).name,
        "minecraft:barrier" | "minecraft:light" | "minecraft:structure_void"
    )
}

pub(super) fn is_water(fluid: Option<FluidState>) -> bool {
    fluid.is_some_and(|f| matches!(f.kind(), FluidKind::Water | FluidKind::FlowingWater))
}

fn water_at(game: &Game<'_>, pos: [i32; 3]) -> bool {
    is_water(fluid_at_block(game, pos))
}

/// `ParticleCategory`
#[derive(Clone, Copy)]
pub(super) enum Category {
    Interaction,
    Block,
    Ambient,
}

/// `SpawnParticlesUtil.isParticleOutsideRenderDistance`
pub(super) fn too_far(game: &Game<'_>, category: Category, p: [f64; 3]) -> bool {
    let Some(player) = game.player.as_ref() else { return false };
    let at = [player.position.x, player.position.y, player.position.z];
    let distance = (0..3).map(|i| (at[i] / 16.0 - p[i] / 16.0).powi(2)).sum::<f64>().sqrt();
    let option = config::with(|c| match category {
        Category::Interaction => c.general.interaction_render_distance,
        Category::Block => c.general.block_render_distance,
        Category::Ambient => c.general.ambient_render_distance,
    });
    distance >= f64::from(option.min(game.streaming.radius))
}

pub(super) fn too_far_block(game: &Game<'_>, category: Category, pos: [i32; 3]) -> bool {
    too_far(game, category, offset(pos, [0.0; 3]))
}

/// `FluidHelpers.probablyPlacedUnderwater`
pub(super) fn probably_underwater(game: &Game<'_>, pos: [i32; 3]) -> bool {
    let [x, y, z] = pos;
    let sides = [[x, y, z - 1], [x + 1, y, z], [x, y, z + 1], [x - 1, y, z]];
    let wet = sides.into_iter().filter(|p| water_at(game, *p)).count();
    let is_above = water_at(game, above(pos));
    let is_below = water_at(game, below(pos));
    ((is_above || is_below) && wet >= 1) || (!is_above && wet >= 3)
}

/// The bounds' centre of the outline boxes.
fn center(boxes: &[[f64; 6]]) -> [f64; 3] {
    std::array::from_fn(|i| {
        let min = boxes.iter().map(|b| b[i]).fold(f64::INFINITY, f64::min);
        let max = boxes.iter().map(|b| b[i + 3]).fold(f64::NEG_INFINITY, f64::max);
        (min + max) / 2.0
    })
}

/// `VoxelShape.forAllEdges` of the outline shape.
fn edges(game: &Game<'_>, pos: [i32; 3], state: BlockStateId) -> Vec<[f64; 6]> {
    let facts = game.res.facts().get(state);
    let shift = if facts.outline_offset {
        game.pack.context.tables.offset(state, pos[0], pos[2]).unwrap_or([0.0; 3])
    } else {
        [0.0; 3]
    };
    facts.outline_edges.iter().map(|e| std::array::from_fn(|i| e[i] + shift[i % 3])).collect()
}

/// `MathHelper.expandWhenOutOfBound(value, 0, 1)`
fn expand(value: f64) -> f64 {
    if value >= 1.0 {
        value + 0.005
    } else if value <= 0.0 {
        value - 0.005
    } else {
        value
    }
}

/// `spawnBlockPlaceParticle`
pub(super) fn block_place(game: &mut Game<'_>, pos: [i32; 3], state: BlockStateId) {
    let max = config::with(|c| c.blocks.max_on_place);
    if max <= 0 || too_far_block(game, Category::Block, pos) {
        return;
    }
    let pack = emit::pack(game);
    let context = Context::block(state, pos);
    let bubbles = config::with(|c| c.blocks.underwater_bubbles_on_place);
    if bubbles > 0 {
        underwater_bubbles(game, &pack, bubbles, pos, &context, "interaction/block_placed_underwater");
    }
    let preset = block_preset(game, &pack, state, "block/placed");
    if is_air(game, state) || !terrain_particles(game, state) {
        return;
    }
    let boxes = game.particle_shape(pos, state);
    if boxes.is_empty() {
        return;
    }
    let middle = center(&boxes);
    let solid_below = is_solid(game, below(pos));
    let solid_above = is_solid(game, above(pos));
    for edge in edges(game, pos, state) {
        let size: [f64; 3] = std::array::from_fn(|i| (edge[i] - edge[i + 3]).abs());
        let [width, height, depth] = size;
        let (length, axis) = if width > height && width > depth {
            (width, 0)
        } else if height > width && height > depth {
            (height, 1)
        } else {
            (depth, 2)
        };
        let amount = (length * f64::from(max)).ceil().max(1.0) as i32;
        for i in 0..amount {
            let along = (f64::from(i) + 0.5) / f64::from(amount);
            if along > length + 1.0 / 16.0 {
                continue;
            }
            let at: [f64; 3] = std::array::from_fn(|a| if a == axis { along } else { size[a] } + edge[a]);
            let mut expanded: [f64; 3] = std::array::from_fn(|a| expand(at[a]));
            if solid_below && expanded[1] < 0.0 {
                expanded[1] = 0.1;
            } else if solid_above && expanded[1] > 1.0 {
                expanded[1] = 0.9;
            }
            let speed = std::array::from_fn(|a| at[a] - middle[a]);
            preset.spawn(game, &pack, "block/placed", &context, offset(pos, expanded), speed);
        }
    }
}

/// `spawnBlockBreakParticle`
pub(super) fn block_break(game: &mut Game<'_>, pos: [i32; 3], state: BlockStateId) {
    let max = config::with(|c| c.blocks.max_on_break);
    if max <= 0 || too_far_block(game, Category::Block, pos) {
        return;
    }
    let pack = emit::pack(game);
    let context = Context::block(state, pos);
    let bubbles = config::with(|c| c.blocks.underwater_bubbles_on_break);
    if bubbles > 0 {
        underwater_bubbles(game, &pack, bubbles, pos, &context, "interaction/block_broken_underwater");
    }
    let preset = block_preset(game, &pack, state, "block/broken");
    if is_air(game, state) || !terrain_particles(game, state) {
        return;
    }
    let boxes = game.particle_shape(pos, state);
    if boxes.is_empty() {
        return;
    }
    let middle = center(&boxes);
    for b in &boxes {
        let size: [f64; 3] = std::array::from_fn(|i| (b[i] - b[i + 3]).abs());
        let count: [i32; 3] = std::array::from_fn(|i| ((size[i] * f64::from(max)).ceil() as i32).clamp(1, 999));
        for w in 0..count[0] {
            for h in 0..count[1] {
                for d in 0..count[2] {
                    let index = [w, h, d];
                    let at: [f64; 3] = std::array::from_fn(|i| (f64::from(index[i]) + 0.5) / f64::from(count[i]));
                    let position = offset(pos, std::array::from_fn(|i| at[i] * size[i] + b[i]));
                    let speed = std::array::from_fn(|i| at[i] - middle[i]);
                    preset.spawn(game, &pack, "block/broken", &context, position, speed);
                }
            }
        }
    }
}

/// `spawnUnderwaterBubbles`
fn underwater_bubbles(
    game: &mut Game<'_>,
    pack: &Arc<Pack>,
    amount: i32,
    pos: [i32; 3],
    context: &Context,
    set: &str,
) {
    if !probably_underwater(game, pos) {
        return;
    }
    let set = rules(set);
    let mut i = 0;
    while i < (amount + int_between(-2, 0)).max(1) {
        let (x, y, z) = (double(), double(), double());
        let water_above = water_at(game, above(pos));
        let vertical = (y - 0.5) * if water_above { 0.2 } else { 0.0 };
        let horizontal = if water_above { 0.25 } else { 0.35 };
        let up = if is_solid(game, below(pos)) { vertical.abs() + 0.1 } else { vertical };
        let speed = [(x - 0.5) * horizontal, up, (z - 0.5) * horizontal];
        from_rules(game, pack, &set, context, offset(pos, [x, y, z]), speed);
        i += 1;
    }
}

/// `spawnFallingBlockRandomFallParticles`
pub(super) fn falling_random(game: &mut Game<'_>, state: BlockStateId, p: [f64; 3], motion: [f64; 3]) {
    if too_far(game, Category::Ambient, p)
        || !config::with(|c| c.blocks.falling_effect_enabled)
        || is_air(game, state)
    {
        return;
    }
    let pack = emit::pack(game);
    let preset = block_preset(game, &pack, state, "block/falling_block_falling");
    let context = Context::block(state, containing(p));
    let mut i = 0;
    while i < int_between(1, 4) {
        let at = [
            p[0] - 0.5 + f64::from(float()),
            p[1] + f64::from(float()),
            p[2] - 0.5 + f64::from(float()),
        ];
        let speed = std::array::from_fn(|a| motion[a] * -3.0);
        preset.spawn(game, &pack, "block/falling_block_falling", &context, at, speed);
        i += 1;
    }
}

/// `spawnFallingBlockLandParticles`
pub(super) fn falling_land(game: &mut Game<'_>, state: BlockStateId, p: [f64; 3], motion: [f64; 3]) {
    if too_far(game, Category::Ambient, p) || !config::with(|c| c.blocks.falling_effect_enabled) {
        return;
    }
    let pack = emit::pack(game);
    let origin = "block/falling_block_landed";
    let preset = block_preset(game, &pack, state, origin);
    let speed = motion.iter().map(|v| v * v).sum::<f64>().sqrt();
    let height = ((p[1] + motion[1] / 2.0 - 0.1) + 0.5).floor() + 0.0625;
    let context = Context::block(state, containing(p));
    let fast = (speed * 2.0) as f32;
    circle([p[0], height, p[2]], 16, 0.4, 0.9, 1.7 * fast * 0.1, 0.035, 0.0, |at, v| {
        preset.spawn(game, &pack, origin, &context, at, v);
    });
    circle([p[0], height + f64::from(0.7f32), p[2]], 16, 0.3, 0.95, 1.9, -0.4 * fast * 0.3, 0.0, |at, v| {
        preset.spawn(game, &pack, origin, &context, at, v);
    });
}

/// `spawnParticleInCircle`
#[allow(clippy::too_many_arguments)]
pub(super) fn circle(
    middle: [f64; 3],
    amount: i32,
    spread: f32,
    radius: f32,
    outward: f32,
    base: f32,
    multiplier: f32,
    mut spawn: impl FnMut([f64; 3], [f64; 3]),
) {
    let turn = random_between(0.0, 360.0).to_radians();
    let radius = radius / 2.0;
    for i in 0..amount {
        let angle = f64::from((i as f32 / amount as f32 * 360.0).to_radians() + turn);
        let dx = f64::from(radius) * angle.cos() + f64::from(random_between(-(spread / 2.0), spread / 2.0));
        let dz = f64::from(radius) * angle.sin() + f64::from(random_between(-(spread / 2.0), spread / 2.0));
        let from_center = dx.abs().max(dz.abs());
        let up = f64::from(base)
            + (f64::from(radius + spread / 2.0) - from_center).abs() * f64::from(multiplier);
        let speed = [
            dx.clamp(-1.0, 1.0) * f64::from(outward),
            up,
            dz.clamp(-1.0, 1.0) * f64::from(outward),
        ];
        spawn([middle[0] + dx, middle[1], middle[2] + dz], speed);
    }
}

/// A minecart as `spawnSparksAtMinecartWheels` reads it.
pub(super) struct Cart {
    pub position: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub on_rails: bool,
    pub has_passenger: bool,
    pub has_block: bool,
    pub motion: [f64; 3],
    pub max_speed: f64,
}

/// `spawnSparksAtMinecartWheels`
pub(super) fn minecart_sparks(game: &mut Game<'_>, cart: &Cart) {
    let (enabled, chance, only_ridden) = config::with(|c| {
        (
            c.entity.minecart_sparks_enabled,
            c.entity.minecart_sparks_chance,
            c.entity.minecart_sparks_only_with_passenger,
        )
    });
    if too_far(game, Category::Ambient, cart.position) || !enabled || !cart.on_rails {
        return;
    }
    if !(cart.has_block || cart.has_passenger) && only_ridden {
        return;
    }
    let speed = cart.motion.iter().map(|v| f64::from((*v as f32).abs())).fold(0.0, f64::max);
    if speed < 0.05 {
        return;
    }
    let mut per_wheel = (speed.clamp(0.0, cart.max_speed) / cart.max_speed) as f32 - 0.75;
    per_wheel *= chance as f32 / 50.0;
    let turn = (f64::from(cart.yaw) * (std::f64::consts::PI / 180.0)) as f32;
    let tilt = (f64::from(cart.pitch) * (std::f64::consts::PI / 180.0)) as f32;
    let delta = |v: f64| f64::from((-v / 3.0).clamp(-0.7, 0.7) as f32);
    let speed = [delta(cart.motion[0]), 0.17, delta(cart.motion[2])];
    let y = cart.position[1] + 0.0425;
    let context = Context::plain(containing([cart.position[0], y, cart.position[2]]));
    let pack = emit::pack(game);
    let wheels: [[f32; 3]; 4] =
        [[0.45, 0.35, 0.45], [-0.45, -0.35, 0.45], [0.45, 0.35, -0.45], [-0.45, -0.35, -0.45]];
    for [x, h, z] in wheels {
        if float() >= per_wheel {
            continue;
        }
        let (sin, cos) = f64::from(turn).sin_cos();
        let wheel = [
            (f64::from(x) * cos - f64::from(z) * sin) as f32,
            h * tilt,
            (f64::from(z) * cos + f64::from(x) * sin) as f32,
        ];
        let at = [
            f64::from(wheel[0]) + cart.position[0],
            f64::from(wheel[1]) + y,
            f64::from(wheel[2]) + cart.position[2],
        ];
        spawn_by_id(game, &pack, FLYING_SPARK, &Components::default(), context.clone(), at, speed);
    }
}

/// `spawnFlintAndSteelSparkParticle`
pub(super) fn flint_sparks(game: &mut Game<'_>, pos: [i32; 3], lit: bool) {
    let (enabled, amount) = config::with(|c| (c.items.flint_sparks_enabled, c.items.flint_sparks_amount));
    if too_far_block(game, Category::Interaction, pos) || !enabled {
        return;
    }
    let state = state_at(game, pos);
    let context = Context::block(state, pos);
    let set = rules(if lit { "interaction/flint_and_steel_use" } else { "interaction/fire_placed" });
    let small = lit
        && game
            .res
            .behaviours()
            .collision_shape(state)
            .and_then(|shape| shape.bounds())
            .is_some_and(|b| {
                let size = f64::from(0.4f32);
                (b.max.x - b.min.x).abs() < size
                    || (b.max.y - b.min.y).abs() < size
                    || (b.max.z - b.min.z).abs() < size
            });
    let amount = if small { amount / 3 } else { amount };
    let pack = emit::pack(game);
    for _ in 0..amount + 1 {
        let at = offset(pos, std::array::from_fn(|_| 0.5 + f64::from(float() - 0.5) * 0.1));
        let speed = [(double() - 0.5) * 0.25, (double() + 0.8) * 0.25 * 0.8, (double() - 0.5) * 0.25];
        from_rules(game, &pack, &set, &context, at, speed);
    }
}

/// `spawnMostlyUpwardsMotionParticleOption`
fn mostly_upwards(
    game: &mut Game<'_>,
    pack: &Arc<Pack>,
    set: &str,
    context: &Context,
    at: [f64; 3],
    intensity: f64,
) {
    let speed = [
        (double() - 0.5) * intensity * 0.4,
        ((double() - 0.25) * intensity).abs() + 0.25,
        (double() - 0.5) * intensity * 0.4,
    ];
    from_rules(game, pack, set, context, at, speed);
}

/// `spawnAmbientCampfireSparks`
pub(super) fn campfire_sparks(game: &mut Game<'_>, pos: [i32; 3], state: BlockStateId) {
    if too_far_block(game, Category::Ambient, pos) {
        return;
    }
    let c = config::with(|c| c.blocks.clone());
    let pack = emit::pack(game);
    let context = Context::block(state, pos);
    if c.campfire_spark_enabled && float() * 101.0 <= c.campfire_spark_chance as f32 {
        let set = rules("ambient/campfire/sparks");
        let mut i = 0;
        while i < int_between(1, 3) + 1 {
            mostly_upwards(game, &pack, &set, &context, offset(pos, [0.5; 3]), 0.05);
            i += 1;
        }
    }
    if c.campfire_ember_enabled && float() * 101.0 <= c.campfire_ember_chance as f32 {
        let set = rules("ambient/campfire/embers");
        let mut i = 0;
        while i < int_between(1, 4) {
            let at = offset(pos, std::array::from_fn(|_| f64::from(float() * 0.75) + 0.125));
            from_rules(game, &pack, &set, &context, at, [0.0; 3]);
            i += 1;
        }
    }
}

/// `spawnAmbientFireSparks`: `b` is one box of the fire's outline.
pub(super) fn fire_sparks(game: &mut Game<'_>, state: BlockStateId, pos: [i32; 3], b: [f64; 6]) {
    if too_far_block(game, Category::Ambient, pos) {
        return;
    }
    let size: [f64; 3] = std::array::from_fn(|i| (b[i] - b[i + 3]).abs());
    let within = || -> [f64; 3] {
        offset(pos, std::array::from_fn(|i| b[i] + f64::from(float()) * size[i]))
    };
    let c = config::with(|c| c.blocks.clone());
    let pack = emit::pack(game);
    let context = Context::block(state, pos);
    if c.fire_spark_enabled && float() * 101.0 <= c.fire_spark_chance as f32 {
        let set = rules("ambient/fire/sparks");
        let mut i = 0;
        while i < int_between(1, 3) + 1 {
            mostly_upwards(game, &pack, &set, &context, within(), 0.05);
            i += 1;
        }
    }
    if c.fire_ember_enabled && float() * 101.0 <= c.fire_ember_chance as f32 {
        let set = rules("ambient/fire/embers");
        let mut i = 0;
        while i < int_between(1, 4) {
            from_rules(game, &pack, &set, &context, within(), [0.0; 3]);
            i += 1;
        }
    }
}

/// `spawnFireChargeSmokeParticle`
pub(super) fn fire_charge_smoke(game: &mut Game<'_>, pos: [i32; 3]) {
    let (enabled, amount) = config::with(|c| (c.items.fire_charge_enabled, c.items.fire_charge_amount));
    if too_far_block(game, Category::Interaction, pos) || !enabled {
        return;
    }
    let pack = emit::pack(game);
    let set = rules("interaction/fire_charge_use");
    let context = Context::block(state_at(game, pos), pos);
    for _ in 0..amount {
        let at = offset(pos, std::array::from_fn(|_| 0.25 + double() / 2.0));
        let speed = [double() - 0.5, double() + 0.5, double() - 0.5];
        from_rules(game, &pack, &set, &context, at, speed);
    }
}

/// What a tool used on a block did to it.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Tool {
    Till,
    Flatten,
    Strip,
}

/// `spawnHoeTillParticle`, `spawnShovelFlattenParticle` and `spawnAxeStripParticle`: `point` is the
/// click location and `face` the clicked face's normal. `new` is read by the axe only.
pub(super) fn tool_particles(
    game: &mut Game<'_>,
    tool: Tool,
    pos: [i32; 3],
    old: BlockStateId,
    new: BlockStateId,
    point: [f64; 3],
    face: [i32; 3],
) {
    let (enabled, amount) = config::with(|c| match tool {
        Tool::Till => (c.items.hoe_till_enabled, c.items.hoe_till_amount),
        Tool::Flatten => (c.items.shovel_flatten_enabled, c.items.shovel_flatten_amount),
        Tool::Strip => (c.items.axe_strip_enabled, c.items.axe_strip_amount),
    });
    if too_far_block(game, Category::Interaction, pos) || !enabled {
        return;
    }
    let origin = match tool {
        Tool::Till => "block/tilled",
        Tool::Flatten => "block/flattened",
        Tool::Strip => "block/stripped",
    };
    let pack = emit::pack(game);
    let preset = block_preset(game, &pack, old, origin);
    let new_preset = (tool == Tool::Strip).then(|| block_preset(game, &pack, new, origin));
    for _ in 0..amount {
        let spread: [f64; 3] = std::array::from_fn(|i| (double() - 0.5) * 0.5 * f64::from(1 - face[i]));
        let at = std::array::from_fn(|i| point[i] + spread[i]);
        let speed = std::array::from_fn(|i| f64::from(face[i]) + (double() - 0.5));
        match &new_preset {
            Some(stripped) if float() > 0.9 => {
                stripped.spawn(game, &pack, origin, &Context::block(new, pos), at, speed);
            }
            _ => preset.spawn(game, &pack, origin, &Context::block(old, pos), at, speed),
        }
    }
}

/// `spawnFluidPlacedParticle`
pub(super) fn fluid_placed(game: &mut Game<'_>, pos: [i32; 3], fluid: FluidState) {
    if too_far_block(game, Category::Block, pos)
        || (game.dimension_type().water_evaporates && is_water(Some(fluid)))
        || fluid.amount() == 0
    {
        return;
    }
    let pack = emit::pack(game);
    let preset = fluid_preset(&pack, Some(fluid), "fluid/placed");
    let context = Context::fluid(fluid, pos);
    for _ in 0..config::with(|c| c.fluids.amount_on_place) {
        let at = offset(pos, [double(), double() / 1.5 + 0.6, double()]);
        preset.spawn(game, &pack, "fluid/placed", &context, at, [0.0, 0.21, 0.0]);
    }
}

/// `spawnAnvilUseSparkParticles`
pub(super) fn anvil_sparks(game: &mut Game<'_>, pos: [i32; 3]) {
    let (enabled, amount) = config::with(|c| (c.blocks.anvil_sparks_enabled, c.blocks.anvil_sparks_max));
    if too_far_block(game, Category::Interaction, pos) || !enabled {
        return;
    }
    let middle = offset(pos, [0.5, 1.0 + double() / 16.0, 0.5]);
    let pack = emit::pack(game);
    let set = emit::rule_set(&pack, &rules("interaction/anvil_use_emission"));
    circle(middle, amount, 0.32, 0.16, 1.0, 0.2, 1.0, |at, speed| {
        let mut options = types::Distribution::new(3, 7, 1, set.clone());
        options.dimensions = [0.25, 0.0, 0.25];
        types::distribution(game, &pack, options, Context::plain(pos), at, speed);
    });
}

/// `spawnGrindstoneUseSparkParticles`
pub(super) fn grindstone_sparks(game: &mut Game<'_>, pos: [i32; 3]) {
    let (enabled, amount) =
        config::with(|c| (c.blocks.grindstone_sparks_enabled, c.blocks.grindstone_sparks_max));
    if too_far_block(game, Category::Interaction, pos) || !enabled {
        return;
    }
    let state = state_at(game, pos);
    if emit::block_name(game, state) != "minecraft:grindstone" {
        return;
    }
    let facing = emit::property(game, state, "facing").unwrap_or("north").to_owned();
    let face = emit::property(game, state, "face").unwrap_or("wall").to_owned();
    let step = direction_step(&facing);
    let wall = face == "wall";
    let at = if wall {
        offset(pos, [0.5 + f64::from(step[0]) / 1.9, 0.5, 0.5 + f64::from(step[2]) / 1.9])
    } else {
        offset(pos, [0.5, if face == "ceiling" { 0.0 } else { f64::from(1.05f32) }, 0.5])
    };
    // `getGrindstoneSparkEmitter`
    let (small, long) = (0.1f32, 0.8f32);
    let mut width = if wall { 0.0 } else { small };
    let height = if wall { long } else { 0.0 };
    let mut depth = if wall { 0.0 } else { small };
    match facing.as_str() {
        "north" | "south" => {
            width = small;
            depth = if wall { depth } else { long };
        }
        "east" | "west" => {
            width = if wall { width } else { long };
            depth = small;
        }
        _ => {}
    }
    let pack = emit::pack(game);
    let set = emit::rule_set(&pack, &rules("interaction/grindstone_use_emission"));
    let horizontal = if wall { 0.05f32 } else { 0.25 };
    for (sign, up) in [(1.0f32, if wall { 0.3f32 } else { 0.0 }), (-1.0, if wall { -0.1 } else { 0.0 })] {
        let mut options = types::Distribution::new(amount.min(6), 1, (amount + 5) / 6, set.clone());
        options.dimensions = [width, height, depth];
        let speed = [
            f64::from(step[0] as f32 * (sign * horizontal)),
            f64::from(up),
            f64::from(step[2] as f32 * (sign * horizontal)),
        ];
        types::distribution(game, &pack, options, Context::plain(pos), at, speed);
    }
}

/// `Direction.getStep`
pub(super) fn direction_step(name: &str) -> [i32; 3] {
    match name {
        "down" => [0, -1, 0],
        "up" => [0, 1, 0],
        "north" => [0, 0, -1],
        "south" => [0, 0, 1],
        "west" => [-1, 0, 0],
        "east" => [1, 0, 0],
        _ => [0; 3],
    }
}

/// `spawnRedstoneInteractionParticles`
pub(super) fn redstone_dust(game: &mut Game<'_>, state: BlockStateId, at: [f64; 3], spread: [f32; 3]) {
    let (enabled, amount) =
        config::with(|c| (c.blocks.redstone_dust_enabled, c.blocks.redstone_dust_amount));
    if too_far(game, Category::Ambient, at) || !enabled {
        return;
    }
    let pack = emit::pack(game);
    let origin = "block/redstone_interacted_with";
    let preset = block_preset(game, &pack, state, origin);
    let context = Context::block(state, containing(at));
    for _ in 0..amount {
        let p = std::array::from_fn(|i| at[i] + f64::from(random_between(-spread[i] / 2.0, spread[i] / 2.0)));
        let speed = [
            f64::from(random_between(-0.05, 0.05)),
            f64::from(0.2f32),
            f64::from(random_between(-0.05, 0.05)),
        ];
        preset.spawn(game, &pack, origin, &context, p, speed);
    }
}

/// `spawnLavaBubblePopParticles`
pub(super) fn lava_pop(game: &mut Game<'_>, pos: [i32; 3], fluid: FluidState) {
    let (enabled, chance) = config::with(|c| (c.fluids.lava_pop_enabled, c.fluids.lava_pop_chance));
    if too_far_block(game, Category::Ambient, pos) || !enabled || float() >= chance as f32 / 2500.0 {
        return;
    }
    let height = f64::from(f32::from(fluid.amount()) / 9.0);
    let at = offset(pos, [double(), height, double()]);
    let pack = emit::pack(game);
    let set = rules("ambient/lava_surface");
    from_rules(game, &pack, &set, &Context::fluid(fluid, pos), at, [0.0; 3]);
}

/// `ObjectOrTagLocation.doesListContainBlock` for a config list.
pub(super) fn listed(game: &Game<'_>, list: &[String], state: BlockStateId) -> bool {
    let name = emit::block_name(game, state);
    list.iter().any(|entry| match entry.strip_prefix('#') {
        Some(tag) => emit::tag(game, "block", tag).contains(&name),
        None => *entry == name,
    })
}

/// `spawnRandomUnderwaterBubbleStreams`
pub(super) fn bubble_stream(game: &mut Game<'_>, pos: [i32; 3], state: BlockStateId) {
    let (enabled, chance) =
        config::with(|c| (c.fluids.bubble_stream_enabled, c.fluids.bubble_stream_chance));
    if !enabled
        || too_far_block(game, Category::Ambient, pos)
        || !config::with(|c| listed(game, &c.fluids.bubble_stream_blocks, state))
        || !probably_underwater(game, pos)
        || float() >= chance as f32 / 2500.0
    {
        return;
    }
    let x = double();
    let y = if game.res.facts().get(state).legacy_solid { 1.05 } else { double() };
    let at = offset(pos, [x, y, double()]);
    let pack = emit::pack(game);
    let set = emit::rule_set(&pack, &rules("ambient/underwater_bubble_stream"));
    let options =
        types::Distribution::new(random_between_int(9, 20), random_between_int(2, 4), 1, set);
    types::distribution(game, &pack, options, Context::plain(pos), at, [0.0; 3]);
}

/// `spawnBlockDisturbanceParticles`
pub(super) fn disturbance(
    game: &mut Game<'_>,
    pos: [i32; 3],
    state: BlockStateId,
    entity: [f64; 3],
    motion: [f64; 3],
    sprinting: bool,
) {
    if !config::with(|c| c.blocks.rustle_enabled) || too_far_block(game, Category::Interaction, pos) {
        return;
    }
    let speed = motion.iter().map(|v| v * v).sum::<f64>().sqrt();
    if (speed <= 0.1 && !sprinting) || !config::with(|c| listed(game, &c.blocks.rustle_blocks, state)) {
        return;
    }
    let pack = emit::pack(game);
    let origin = "block/walked_through";
    let preset = block_preset(game, &pack, state, origin);
    let context = Context::block(state, pos);
    let amount = if speed > 0.25 || sprinting { 3 } else { 1 };
    for _ in 0..amount {
        let mut around = || f64::from(float()) * 0.5 - 0.25;
        let at = [entity[0] + around(), entity[1] + 0.35 + around(), entity[2] + around()];
        let inside = containing([at[0], f64::from(pos[1]), at[2]]);
        if is_air(game, state_at(game, inside)) {
            continue;
        }
        let out = [motion[0] * 3.0, motion[1].min(0.1) * 3.0 + 0.1, motion[2] * 3.0];
        preset.spawn(game, &pack, origin, &context, at, out);
    }
}

/// `spawnItemFrameInteractionParticles`, but for a frame that was killed (which spawns nothing).
/// `bounds` is the frame's box.
pub(super) fn item_frame(game: &mut Game<'_>, at: [f64; 3], bounds: [f64; 6], step: [i32; 3], glow: bool) {
    let (enabled, amount) = config::with(|c| (c.entity.item_frame_enabled, c.entity.item_frame_amount));
    if !enabled || too_far(game, Category::Interaction, at) {
        return;
    }
    let mut context = Context::plain(containing(at));
    context.entity =
        Some(if glow { "minecraft:glow_item_frame" } else { "minecraft:item_frame" }.to_owned());
    let pack = emit::pack(game);
    let set = rules("interaction/item_frame_emission");
    for _ in 0..amount {
        let random: [f64; 3] = std::array::from_fn(|i| bounds[i] + (bounds[i + 3] - bounds[i]) * double());
        let p = std::array::from_fn(|i| f64::from(step[i]) * 0.15 + at[i]);
        let speed = std::array::from_fn(|i| f64::from(step[i]) * 0.03 + (random[i] - at[i]) * 2.0);
        from_rules(game, &pack, &set, &context, p, speed);
    }
}

/// `spawnSmokerSmokeParticles`
pub(super) fn smoker_smoke(game: &mut Game<'_>, pos: [i32; 3]) {
    if !config::with(|c| c.blocks.smoker_smoke_enabled)
        || too_far_block(game, Category::Ambient, pos)
        || float() <= 0.3
    {
        return;
    }
    let at = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + f64::from(0.8f32), f64::from(pos[2]) + 0.5];
    let options = ParticleOptions::simple(ParticleType::CampfireCosySmoke);
    game.particles.add(&options, at, [0.0, f64::from(0.07f32), 0.0]);
}

/// `spawnAdditionalFurnaceParticles` / `spawnAdditionalBlastFurnaceParticles`
pub(super) fn furnace_front(game: &mut Game<'_>, pos: [i32; 3], state: BlockStateId, blast: bool) {
    let enabled = config::with(|c| {
        if blast { c.blocks.blast_furnace_sparks_enabled } else { c.blocks.furnace_embers_enabled }
    });
    if too_far_block(game, Category::Ambient, pos) || !enabled {
        return;
    }
    // `ParticlePositionHelpers.getRandomFurnaceParticlePosition`
    let step = direction_step(emit::property(game, state, "facing").unwrap_or("north"));
    let side = f64::from(random_between(-0.3, 0.3));
    let height = f64::from(random_between(0.0, 0.375));
    let out = 0.52;
    let at = offset(
        pos,
        [
            0.5 + if step[0] != 0 { f64::from(step[0]) * out } else { side },
            height,
            0.5 + if step[2] != 0 { f64::from(step[2]) * out } else { side },
        ],
    );
    let front = state_at(game, containing(at));
    if game
        .res
        .suffocation()
        .constant(front)
        .unwrap_or_else(|| emit::block_name(game, front).ends_with("shulker_box"))
    {
        return;
    }
    let outward = random_between(0.01, 0.03);
    let speed = [
        f64::from(step[0] as f32 * outward),
        f64::from(0.05f32),
        f64::from(step[2] as f32 * outward),
    ];
    let pack = emit::pack(game);
    let set = rules(if blast {
        "ambient/furnace/blast_furnace_front"
    } else {
        "ambient/furnace/furnace_front"
    });
    from_rules(game, &pack, &set, &Context::block(state, pos), at, speed);
}

/// `spawnLightningImpactSparks`
pub(super) fn lightning(game: &mut Game<'_>, at: [f64; 3]) {
    let (enabled, arcs, sparks) = config::with(|c| {
        (c.entity.lightning_enabled, c.entity.lightning_arcs, c.entity.lightning_sparks)
    });
    if too_far(game, Category::Ambient, at) || !enabled {
        return;
    }
    let pos = containing(at);
    let pack = emit::pack(game);
    let set = emit::rule_set(&pack, &rules("ambient/lightning_arcs"));
    // One set of options for every arc of the strike.
    let length = random_between_int(7, 14);
    let splits = random_between_int(3, 5);
    let repeat = random_between_int(4, 6);
    let angle_x = random_between_int(160, 380);
    circle([at[0], at[1] + 0.5, at[2]], arcs, 0.2, 0.8, 3.0, 0.3, 1.0, |p, _| {
        let mut options = types::Arc_::new(set.clone());
        options.length = length;
        options.splits = splits;
        options.angle_variance = 40;
        options.repeat = repeat;
        options.interval = 1;
        options.angle_x = Some(angle_x);
        options.angle_y = None;
        types::arc(game, &pack, options, Context::plain(pos), p);
    });
    let amount = random_between_int((sparks - 4).max(0), sparks);
    circle([at[0], at[1] + 0.01, at[2]], amount, 0.3, 0.8, 0.25, 0.25, 1.1, |p, v| {
        spawn_by_id(game, &pack, FLYING_SPARK, &Components::default(), Context::plain(pos), p, v);
    });
}

/// `spawnHoneyCollectionParticles`: at a hive's face.
pub(super) fn honey_at_hive(game: &mut Game<'_>, at: [f64; 3], face: [i32; 3]) {
    let (enabled, amount) = config::with(|c| (c.items.honey_enabled, c.items.honey_amount));
    if !enabled {
        return;
    }
    let pack = emit::pack(game);
    let set = rules("interaction/honey_collection");
    let context = Context::plain(containing(at));
    let mut i = 0;
    while i < int_between((amount - 2).max(0), amount.max(1)) {
        let p = std::array::from_fn(|a| {
            at[a] + (double() - 0.5) * 0.5 * f64::from(1 + face[a].abs())
        });
        from_rules(game, &pack, &set, &context, p, [0.0; 3]);
        i += 1;
    }
}

/// `spawnHoneyCollectionParticlesOnPlayer`
pub(super) fn honey_on_player(game: &mut Game<'_>) {
    let (enabled, amount) = config::with(|c| (c.items.honey_enabled, c.items.honey_amount));
    let Some(player) = game.player.as_ref() else { return };
    let at = [player.position.x, player.position.y, player.position.z];
    if !enabled {
        return;
    }
    let pack = emit::pack(game);
    let set = rules("interaction/honey_collection");
    let context = Context::plain(containing(at));
    let mut i = 0;
    while i < int_between((amount / 2).max(0), (amount / 2).max(1)) {
        let p = [
            at[0] - 0.25 + double() / 2.0,
            at[1] + 0.85 + double() / 5.0,
            at[2] - 0.25 + double() / 2.0,
        ];
        from_rules(game, &pack, &set, &context, p, [0.0; 3]);
        i += 1;
    }
}

/// `spawnFallingLeavesParticles`: true when the vanilla leaf is to spawn.
pub(super) fn falling_leaves(game: &mut Game<'_>, pos: [i32; 3]) -> bool {
    match config::with(|c| c.blocks.leaves) {
        "none" => return false,
        "vanilla_only" => return true,
        _ => {}
    }
    let pack = emit::pack(game);
    let origin = "block/ambient_leaves";
    let state = state_at(game, pos);
    let context = Context::block(state, pos);
    let preset = block_preset(game, &pack, state, origin);
    let (_, over) = preset.random(&pack);
    if emit::has_no_emitter(game, &pack, &over, origin, &context) {
        return true;
    }
    // `SpawnParticlesUtil.spawnBelow`
    let at = [f64::from(pos[0]) + double(), f64::from(pos[1]) - 0.05, f64::from(pos[2]) + double()];
    emit::spawn_override(game, &pack, &over, origin, &context, at, [0.0; 3]);
    false
}

/// `spawnSulfurCubeConsumeParticles`: `at` is the cube's position and `bounds` its box.
pub(super) fn sulfur_cube(game: &mut Game<'_>, at: [f64; 3], bounds: [f64; 6], consumed: BlockStateId) {
    let max = config::with(|c| c.entity.sulfur_cube_amount);
    if max <= 0 || is_air(game, consumed) || !terrain_particles(game, consumed) {
        return;
    }
    let pos = containing(at);
    if too_far_block(game, Category::Interaction, pos) {
        return;
    }
    let pack = emit::pack(game);
    let origin = "block/sulfur_cube_consumed";
    let preset = block_preset(game, &pack, consumed, origin);
    let context = Context::block(consumed, pos);
    let relative: [f64; 3] = std::array::from_fn(|i| bounds[i] - at[i]);
    let size: [f64; 3] = std::array::from_fn(|i| (bounds[i] - bounds[i + 3]).abs());
    let corner = [at[0] - size[0] / 2.0, at[1], at[2] - size[2] / 2.0];
    let count: [i32; 3] = std::array::from_fn(|i| ((size[i] * f64::from(max)).ceil() as i32).max(1));
    for w in 0..count[0] {
        for h in 0..count[1] {
            for d in 0..count[2] {
                let index = [w, h, d];
                let along: [f64; 3] =
                    std::array::from_fn(|i| (f64::from(index[i]) + 0.5) / f64::from(count[i]));
                let p = std::array::from_fn(|i| corner[i] + along[i] * size[i]);
                let speed = std::array::from_fn(|i| (along[i] + relative[i]) * 1.3);
                preset.spawn(game, &pack, origin, &context, p, speed);
            }
        }
    }
}
