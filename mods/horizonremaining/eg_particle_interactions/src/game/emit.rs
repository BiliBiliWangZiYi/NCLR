// Emitters, emitter rules and their conditions, predicates, override presets, colour sources, sprites
// and the special particle types.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use horizon_client::hud::Rect;
use horizon_client::particles::{Particle as VanillaParticle, ParticleOptions, ParticleType};
use horizon_core::random::{LegacyRandom, RandomSource};
use horizon_world::fluid::{FluidKind, FluidState};
use horizon_world::registry::BlockStateId;
use mod_eg_particle_interactions::data::{
    BlockPredicate, Colour, Condition, DefinitionRef, Emitter, FluidPredicate, NamedPredicate, ObjectList,
    ObjectPredicate, Override, PaletteType, RuleSet, RulesRef, Special, StatePredicate, colour as parse_colour,
};
use mod_eg_particle_interactions::config;
use mod_eg_particle_interactions::serde_json::Value;

use super::pi_particles_eg_particle_interactions::{
    self as particles, Context, math_random, random_between_int, spawn_by_id, spawn_definition,
};
use super::pi_resources_eg_particle_interactions::Pack;
use super::pi_types_eg_particle_interactions as types;
use crate::game::Game;

pub(super) type Argb = [i32; 4];

fn argb(c: u32) -> Argb {
    [(c >> 24) as i32 & 255, (c >> 16) as i32 & 255, (c >> 8) as i32 & 255, c as i32 & 255]
}

/// `ColourUtil.multiplyColours`
fn multiply(a: Argb, b: Argb) -> Argb {
    std::array::from_fn(|i| ((a[i] as f32 / 255.0 * (b[i] as f32 / 255.0)).clamp(0.0, 255.0) * 255.0) as i32)
}

fn rgb_opaque(c: u32) -> Argb {
    argb(c | 0xff00_0000)
}

pub(super) fn block_name(game: &Game<'_>, state: BlockStateId) -> String {
    game.pack.assets.registry.state(state).map_or_else(|| "minecraft:air".to_owned(), |s| s.name.to_string())
}

pub(super) fn property<'a>(game: &'a Game<'_>, state: BlockStateId, name: &str) -> Option<&'a str> {
    game.pack.assets.registry.state(state)?.properties.get(name).map(String::as_str)
}

pub(super) fn fluid_id(fluid: Option<FluidState>) -> &'static str {
    match fluid.map(|f| f.kind()) {
        Some(FluidKind::Water) => "minecraft:water",
        Some(FluidKind::FlowingWater) => "minecraft:flowing_water",
        Some(FluidKind::Lava) => "minecraft:lava",
        Some(FluidKind::FlowingLava) => "minecraft:flowing_lava",
        _ => "minecraft:empty",
    }
}

/// The block holding a fluid state, for its still or flowing sprite.
pub(super) fn fluid_sprite(fluid: FluidState, flowing: bool) -> String {
    let lava = matches!(fluid.kind(), FluidKind::Lava | FluidKind::FlowingLava);
    match (lava, flowing) {
        (false, false) => "block/water_still",
        (false, true) => "block/water_flow",
        (true, false) => "block/lava_still",
        (true, true) => "block/lava_flow",
    }
    .to_owned()
}

/// `particleMaterial().sprite()` of a block state.
pub(super) fn block_sprite(game: &Game<'_>, state: BlockStateId) -> Option<String> {
    Game::block_particle_sprite(&game.pack, state)
}

pub(super) fn sprite(game: &Game<'_>, name: &str) -> Option<(Rect, bool)> {
    game.particles.atlas.get(name).or_else(|| game.particles.atlas.get("missingno")).copied()
}

pub(super) fn sprite_translucent(game: &Game<'_>, name: Option<String>) -> bool {
    name.and_then(|n| sprite(game, &n)).is_some_and(|(_, translucent)| translucent)
}

static SIZES: Mutex<Option<HashMap<String, (i32, i32)>>> = Mutex::new(None);

/// The sprite's frame size in pixels, from its texture.
pub(super) fn sprite_size(game: &Game<'_>, name: Option<&str>) -> (i32, i32) {
    let Some(name) = name else { return (16, 16) };
    let mut cache = SIZES.lock().unwrap_or_else(|e| e.into_inner());
    let cache = cache.get_or_insert_with(HashMap::new);
    let key = format!("{:p} {name}", Arc::as_ptr(&pack(game)));
    *cache.entry(key).or_insert_with(|| {
        let (ns, path) = name.split_once(':').unwrap_or(("minecraft", name));
        let size = game.pack.source.read(&format!("assets/{ns}/textures/{path}.png")).ok().and_then(|bytes| {
            let number = |at: usize| Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?) as i32);
            let (w, h) = (number(16)?, number(20)?);
            // An animation strip's frames are square.
            Some(if h > w && w > 0 && h % w == 0 { (w, w) } else { (w, h) })
        });
        size.filter(|(w, h)| *w > 0 && *h > 0).unwrap_or((16, 16))
    })
}

pub(super) fn pack(game: &Game<'_>) -> Arc<Pack> {
    super::pi_resources_eg_particle_interactions::ensure(&game.pack.source)
}

static TAGS: Mutex<Option<HashMap<(String, String), Arc<HashSet<String>>>>> = Mutex::new(None);

/// The entries of a data tag, read once.
pub(super) fn tag(game: &Game<'_>, registry: &str, tag: &str) -> Arc<HashSet<String>> {
    let key = (registry.to_owned(), tag.to_owned());
    if let Some(entries) = TAGS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).get(&key) {
        return entries.clone();
    }
    let entries: Arc<HashSet<String>> = Arc::new(game.tag_entries(registry, tag).into_iter().collect());
    TAGS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(key, entries.clone());
    entries
}

pub(super) fn forget_tags() {
    *TAGS.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// `ObjectOrTagLocation.doesListContain…`
fn contains(game: &Game<'_>, list: &ObjectList, registry: &str, id: &str) -> bool {
    list.entries.iter().any(|e| !e.tag && e.id == id)
        || list.entries.iter().any(|e| e.tag && tag(game, registry, &e.id).contains(id))
}

fn block_state_matches(game: &Game<'_>, predicate: &StatePredicate, state: BlockStateId) -> bool {
    predicate.id.as_ref().is_none_or(|id| *id == block_name(game, state))
        && predicate.properties.matches(|name| property(game, state, name))
}

pub(super) fn block_matches(game: &Game<'_>, pack: &Pack, predicate: &BlockPredicate, state: BlockStateId) -> bool {
    match predicate {
        BlockPredicate::State(p) => block_state_matches(game, p, state),
        BlockPredicate::List(reference) => {
            let list = pack.list(&pack.lists.blocks, reference);
            contains(game, &list, "block", &block_name(game, state))
                || list.states.iter().any(|p| block_state_matches(game, p, state))
        }
    }
}

fn fluid_state_matches(predicate: &StatePredicate, fluid: Option<FluidState>) -> bool {
    let level = fluid.map(|f| f.amount().to_string());
    let falling = fluid.map(|f| f.falling().to_string());
    let flowing = matches!(fluid.map(|f| f.kind()), Some(FluidKind::FlowingWater | FluidKind::FlowingLava));
    predicate.id.as_ref().is_none_or(|id| id == fluid_id(fluid))
        && predicate.properties.matches(|name| match name {
            "level" if flowing => level.as_deref(),
            "falling" => falling.as_deref(),
            _ => None,
        })
}

/// A fluid predicate without tag entries; those need the game (`fluid_matches_in`).
pub(super) fn fluid_matches(pack: &Pack, predicate: &FluidPredicate, fluid: Option<FluidState>) -> bool {
    match predicate {
        FluidPredicate::State(p) => fluid_state_matches(p, fluid),
        FluidPredicate::List(reference) => {
            let list = pack.list(&pack.lists.fluids, reference);
            let id = fluid_id(fluid);
            list.entries.iter().any(|e| {
                if !e.tag {
                    return e.id == id;
                }
                // The vanilla fluid tags: each fluid family.
                match e.id.as_str() {
                    "minecraft:water" => id.ends_with("water"),
                    "minecraft:lava" => id.ends_with("lava"),
                    _ => false,
                }
            })
        }
    }
}

/// The name of the biome at a block.
pub(super) fn biome_at(game: &Game<'_>, pos: [i32; 3]) -> String {
    game.biome_at([f64::from(pos[0]), f64::from(pos[1]), f64::from(pos[2])]).to_owned()
}

fn named_matches(game: &Game<'_>, pack: &Pack, predicate: &NamedPredicate, biome: bool, id: &str) -> bool {
    match predicate {
        NamedPredicate::Single(wanted) => wanted == id,
        NamedPredicate::List(reference) => {
            let (lists, registry) = if biome {
                (&pack.lists.biomes, "worldgen/biome")
            } else {
                (&pack.lists.entities, "entity_type")
            };
            contains(game, &pack.list(lists, reference), registry, id)
        }
    }
}

/// `EmitterCondition.matches`
fn holds(game: &Game<'_>, pack: &Pack, condition: &Condition, context: &Context) -> bool {
    let at = |offset: &[i32; 3]| -> [i32; 3] { std::array::from_fn(|i| context.pos[i] + offset[i]) };
    let light = |p: [i32; 3]| game.world.light(p[0], p[1], p[2]);
    match condition {
        // A zero offset asks the context's own block or fluid.
        Condition::Block { offset, predicate } => {
            let Some(own) = context.block else { return false };
            let state = if *offset == [0; 3] {
                own
            } else {
                let p = at(offset);
                game.world.block(p[0], p[1], p[2])
            };
            block_matches(game, pack, predicate, state)
        }
        Condition::Fluid { offset, predicate } => {
            let Some(own) = context.fluid else { return false };
            let fluid = if *offset == [0; 3] { Some(own) } else { particles::fluid_at_block(game, at(offset)) };
            fluid_matches(pack, predicate, fluid)
        }
        Condition::Biome { offset, predicate } => {
            named_matches(game, pack, predicate, true, &biome_at(game, at(offset)))
        }
        Condition::Entity { predicate, .. } => context
            .entity
            .as_ref()
            .is_some_and(|entity| named_matches(game, pack, predicate, false, entity)),
        Condition::Light { offset, sky, block } => {
            let packed = light(at(offset));
            let (s, b) = (i32::from(packed >> 4), i32::from(packed & 15));
            (sky.0..=sky.1).contains(&s) && (block.0..=block.1).contains(&b)
        }
        Condition::RawLight { offset, min, max } => {
            let packed = light(at(offset));
            let sky = i32::from(packed >> 4) - game.sky_darken_in(&game.world, game.dim);
            (*min..=*max).contains(&sky.max(i32::from(packed & 15)))
        }
        Condition::And(all) => all.iter().all(|c| holds(game, pack, c, context)),
        Condition::Or(any) => any.iter().any(|c| holds(game, pack, c, context)),
        Condition::Not(inner) => !holds(game, pack, inner, context),
    }
}

/// `EmitterRuleSet.getEmitter`: the first rule with any matching condition, else the fallback.
pub(super) fn choose<'a>(game: &Game<'_>, pack: &Pack, set: &'a RuleSet, context: &Context) -> &'a Emitter {
    set.rules
        .iter()
        .find(|rule| rule.conditions.iter().any(|c| holds(game, pack, c, context)))
        .map_or(&set.fallback, |rule| &rule.emitter)
}

/// `EmitterRuleSetManager.get`
pub(super) fn rule_set(pack: &Pack, id: &str) -> Arc<RuleSet> {
    let full = if id.contains(':') { id.to_owned() } else { format!("eg_particle_interactions:{id}") };
    pack.rules.get(&full).cloned().unwrap_or_else(|| {
        pack.missing("emitter rule", &full);
        Arc::default()
    })
}

/// The rule set of an `EMITTER_CODEC` value.
fn resolve(pack: &Pack, rules: &RulesRef) -> Arc<RuleSet> {
    match rules {
        RulesRef::Id(id) => rule_set(pack, id),
        RulesRef::Inline(set) => set.clone(),
    }
}

/// `ParticleOverride.getEmitter(origin, context)`, spawned.
pub(super) fn spawn_override(
    game: &mut Game<'_>,
    pack: &Arc<Pack>,
    over: &Override,
    origin: &str,
    context: &Context,
    position: [f64; 3],
    speed: [f64; 3],
) {
    let Some(rules) = over.rules(origin) else { return };
    let set = resolve(pack, rules);
    let emitter = choose(game, pack, &set, context).clone();
    emit(game, pack, &emitter, context, position, speed);
}

/// `ParticleOverride.hasNoEmitter`
pub(super) fn has_no_emitter(game: &Game<'_>, pack: &Pack, over: &Override, origin: &str, context: &Context) -> bool {
    over.rules(origin)
        .is_none_or(|rules| matches!(choose(game, pack, &resolve(pack, rules), context), Emitter::Empty))
}

/// `ParticleOverrides.getOverrideOrFallback`
pub(super) fn override_or_fallback(pack: &Pack, id: &str) -> Arc<Override> {
    pack.overrides.get(id).cloned().unwrap_or_default()
}

/// `OverridePreset`: the overrides an object's rules weigh for an origin.
pub(super) struct Preset(Vec<(String, i32)>);

impl Preset {
    /// `getRandom`, with the override's id; no weights mean the vanilla one.
    pub fn random(&self, pack: &Pack) -> (&str, Arc<Override>) {
        let Some(first) = self.0.first() else { return (VANILLA, override_or_fallback(pack, VANILLA)) };
        let total: i32 = self.0.iter().map(|w| w.1).sum();
        let mut roll = (math_random() * f64::from(total)).round() as i32;
        let mut chosen = first.0.as_str();
        for (id, weight) in &self.0 {
            if roll < *weight {
                chosen = id;
                break;
            }
            roll -= weight;
        }
        (chosen, override_or_fallback(pack, chosen))
    }

    /// `getRandom().spawnParticle(origin, context, …)`
    pub fn spawn(
        &self,
        game: &mut Game<'_>,
        pack: &Arc<Pack>,
        origin: &str,
        context: &Context,
        position: [f64; 3],
        speed: [f64; 3],
    ) {
        let (_, over) = self.random(pack);
        spawn_override(game, pack, &over, origin, context, position, speed);
    }
}

pub(super) const VANILLA: &str = "eg_particle_interactions:vanilla";
pub(super) const EMPTY: &str = "eg_particle_interactions:empty";

/// `BlockOverrideManager.getForBlock(state, origin)`
pub(super) fn block_preset(game: &Game<'_>, pack: &Pack, state: BlockStateId, origin: &str) -> Preset {
    Preset(
        pack.block_rules
            .iter()
            .filter_map(|rule| {
                let weight = rule.weight(origin, |p| match p {
                    ObjectPredicate::Block(p) => block_matches(game, pack, p, state),
                    ObjectPredicate::Fluid(_) => false,
                });
                (weight != 0).then(|| (rule.override_id.clone(), weight))
            })
            .collect(),
    )
}

/// `FluidOverrideManager.getForFluid(state, origin)`
pub(super) fn fluid_preset(pack: &Pack, fluid: Option<FluidState>, origin: &str) -> Preset {
    Preset(
        pack.fluid_rules
            .iter()
            .filter_map(|rule| {
                let weight = rule.weight(origin, |p| match p {
                    ObjectPredicate::Fluid(p) => fluid_matches(pack, p, fluid),
                    ObjectPredicate::Block(_) => false,
                });
                (weight != 0).then(|| (rule.override_id.clone(), weight))
            })
            .collect(),
    )
}

/// `EmitterRuleSetManager.get(id).getEmitter(context).spawnParticle(…)`
pub(super) fn from_rules(
    game: &mut Game<'_>,
    pack: &Arc<Pack>,
    id: &str,
    context: &Context,
    position: [f64; 3],
    speed: [f64; 3],
) {
    let set = rule_set(pack, id);
    let emitter = choose(game, pack, &set, context).clone();
    emit(game, pack, &emitter, context, position, speed);
}

/// `Emitter.spawnParticle`
pub(super) fn emit(
    game: &mut Game<'_>,
    pack: &Arc<Pack>,
    emitter: &Emitter,
    context: &Context,
    position: [f64; 3],
    speed: [f64; 3],
) {
    let moved = |offset: &[f64; 3]| -> [f64; 3] { std::array::from_fn(|i| position[i] + offset[i]) };
    let scaled = |multiplier: &[f64; 3]| -> [f64; 3] { std::array::from_fn(|i| speed[i] * multiplier[i]) };
    match emitter {
        Emitter::Empty => {}
        Emitter::Vanilla { multiplier, offset, particle } => {
            if let Some(options) = vanilla_options(game, particle, context) {
                game.particles.add(&options, moved(offset), scaled(multiplier));
            }
        }
        Emitter::Special { multiplier, offset, particle } => {
            special(game, pack, particle, context, moved(offset), scaled(multiplier));
        }
        Emitter::Mod { multiplier, offset, particle, components } => match particle {
            DefinitionRef::Id(id) => {
                spawn_by_id(game, pack, id, components, context.clone(), moved(offset), scaled(multiplier));
            }
            DefinitionRef::Inline(definition) => {
                let context = context.clone();
                spawn_definition(game, pack, definition, None, components, context, moved(offset), scaled(multiplier));
            }
        },
        Emitter::Random(emitters) => {
            let Some(first) = emitters.first() else { return };
            let total: i32 = emitters.iter().map(|e| e.1).sum();
            let mut roll = (math_random() * f64::from(total)).round() as i32;
            let mut chosen = &first.0;
            for (inner, weight) in emitters {
                if roll < *weight {
                    chosen = inner;
                    break;
                }
                roll -= weight;
            }
            emit(game, pack, chosen, context, position, speed);
        }
    }
}

/// The `ParticleOptions` of a vanilla particle's JSON.
fn vanilla_options(game: &Game<'_>, v: &Value, context: &Context) -> Option<ParticleOptions> {
    let name = v.get("type")?.as_str()?;
    let name = name.strip_prefix("minecraft:").unwrap_or(name);
    let mut options = ParticleOptions::simple(ParticleType::from_name(name)?);
    if let Some(c) = v.get("color").or_else(|| v.get("from_color")).and_then(|c| parse_colour(c).ok()) {
        options.color = [(c >> 16 & 255) as f32 / 255.0, (c >> 8 & 255) as f32 / 255.0, (c & 255) as f32 / 255.0, 1.0];
    }
    if let Some(s) = v.get("scale").and_then(Value::as_f64) {
        options.scale = s as f32;
    }
    if v.get("block_state").is_some() {
        options.block = context.block.and_then(|s| game.particle_sprite(s, context.pos));
    }
    Some(options)
}

fn special(
    game: &mut Game<'_>,
    pack: &Arc<Pack>,
    particle: &Special,
    context: &Context,
    position: [f64; 3],
    speed: [f64; 3],
) {
    match particle {
        Special::Distribution(options) => types::distribution_json(game, pack, options, context, position, speed),
        Special::Arc(options) => types::arc_json(game, pack, options, context, position),
        Special::Block(_) => terrain(game, context, position, speed, false),
        Special::BlockCrack(_) => terrain(game, context, position, speed, true),
        Special::DustPillar(_) => block_option(game, "dust_pillar", context, position, speed),
        Special::FallingDust(_) => block_option(game, "falling_dust", context, position, speed),
    }
}

/// `BlockParticleOptionWrapper`: the vanilla particle of the context's block.
fn block_option(game: &mut Game<'_>, name: &str, context: &Context, position: [f64; 3], speed: [f64; 3]) {
    let Some(state) = context.block else { return };
    let Some(ty) = ParticleType::from_name(name) else { return };
    let mut options = ParticleOptions::simple(ty);
    options.block = game.particle_sprite(state, context.pos);
    if options.block.is_some() {
        game.particles.add(&options, position, speed);
    }
}

/// `CustomMovementTerrainParticle`
fn terrain(game: &mut Game<'_>, context: &Context, position: [f64; 3], speed: [f64; 3], cracking: bool) {
    let Some(state) = context.block else { return };
    let name = block_name(game, state);
    if game.world.is_air(state) || name == "minecraft:moving_piston" {
        return;
    }
    let Some((sprite, tint)) = game.particle_sprite(state, context.pos) else { return };
    let mut random = LegacyRandom::new((math_random() * 9.0e15) as i64);
    let sprite_of = sprite.clone();
    let mut particle = VanillaParticle::terrain(&mut random, position, speed, sprite, tint);
    if cracking {
        particle.set_power(0.2);
        particle.scale(0.6);
    }
    align(game, &mut particle, &sprite_of);
    game.particles.push(particle);
}

/// `TerrainParticle` and `BreakingItemParticle` of the mod: a crumb takes a square of its sprite
/// that starts and ends on pixels, at least as big as its quad.
fn align(game: &Game<'_>, particle: &mut VanillaParticle, sprite: &str) {
    if !config::with(|c| c.general.pixel_consistent_terrain_particles) {
        return;
    }
    let (width, height) = sprite_size(game, Some(sprite));
    let pixels = if particle.size <= 0.04 {
        1.0 / width as f32
    } else {
        (((f64::from(particle.size) + 0.0625) * f64::from(width)).ceil() / f64::from(width)) as f32
    };
    let corner = |size: i32| {
        let at = (math_random() * f64::from(size)).round() as f32 / size as f32;
        if at + pixels > 1.0 { 1.0 - pixels } else { at }
    };
    let (u, v) = (corner(width) + 0.000_000_1, corner(height) + 0.000_000_1);
    particle.uv = [u, v, u + pixels, v + pixels];
}

/// `ClientLevel.addBreakingParticles`' own crumb.
pub(super) fn crack_crumb(game: &mut Game<'_>, pos: [i32; 3], face: [i32; 3], state: BlockStateId) {
    let Some((sprite, tint)) = game.debris_material(state, pos, Some(face)) else { return };
    let boxes = game.particle_shape(pos, state);
    let random = game.particles.random();
    let Some(at) = horizon_client::particles::breaking_position(random, pos, face, &boxes) else { return };
    let mut particle = VanillaParticle::terrain(random, at, [0.0; 3], sprite.clone(), tint);
    particle.set_power(0.2);
    particle.scale(0.6);
    align(game, &mut particle, &sprite);
    game.particles.push(particle);
}

/// `ParticleEngine.createParticle` for the crumbs the engine builds itself (a block's, an item's),
/// so that they can be aligned. `false`: the options are of another particle.
pub(super) fn push_crumb(game: &mut Game<'_>, options: &ParticleOptions, at: [f64; 3], velocity: [f64; 3]) -> bool {
    let ty = options.ty;
    let (sprite, tint) = match ty {
        ParticleType::Block | ParticleType::BlockCrumble | ParticleType::DustPillar => {
            let Some(block) = options.block.clone() else { return false };
            block
        }
        ParticleType::Item => {
            let layers = options.item.as_deref().unwrap_or(&[]);
            if layers.is_empty() {
                return false;
            }
            let at = (math_random() * layers.len() as f64) as usize;
            (layers[at.min(layers.len() - 1)].clone(), 0x00FF_FFFF)
        }
        _ => return false,
    };
    // `ClientLevel.doAddParticle`: 32 blocks around the camera, fewer on lower particle settings.
    let camera = mod_eg_particle_interactions::bridge::camera();
    let distance: f64 = (0..3).map(|i| (at[i] - camera[i]) * (at[i] - camera[i])).sum();
    let mut level = game.particles.particle_level.min(2);
    if level == 1 && math_random() < 1.0 / 3.0 {
        level = 2;
    }
    if distance > 1024.0 || level == 2 {
        return true;
    }
    let item = ty == ParticleType::Item;
    let from = if item { [0.0; 3] } else { velocity };
    let mut particle = VanillaParticle::terrain(game.particles.random(), at, from, sprite.clone(), tint);
    particle.ty = ty;
    if item {
        particle.velocity = std::array::from_fn(|i| particle.velocity[i] * f64::from(0.1f32) + velocity[i]);
        particle.rgba = [1.0, 1.0, 1.0, 1.0];
        if options.color[..3].iter().all(|c| (0.0..=1.0).contains(c)) {
            for i in 0..3 {
                particle.rgba[i] *= options.color[i];
            }
        }
    } else if ty == ParticleType::BlockCrumble {
        particle.velocity = [0.0; 3];
        particle.lifetime = (math_random() * 10.0) as i32 + 1;
    } else if ty == ParticleType::DustPillar {
        let random = game.particles.random();
        let mut gaussian = || random.next_gaussian();
        particle.velocity = [gaussian() / 30.0, velocity[1] + gaussian() / 2.0, gaussian() / 30.0];
        particle.lifetime = (math_random() * 20.0) as i32 + 20;
    }
    align(game, &mut particle, &sprite);
    game.particles.push(particle);
    true
}

/// `ColourSource.getARGB`
pub(super) fn colour(game: &Game<'_>, pack: &Pack, source: &Colour, context: &Context) -> Argb {
    match source {
        Colour::Constant(c) => argb(*c),
        Colour::Variable { base, variation, uniform } => {
            let shade = |c: i32, amount: f32| (c + (amount * 255.0) as i32).clamp(0, 255);
            let base = argb(*base);
            if *uniform {
                let amount = -particles::random_between(0.0, *variation);
                base.map(|c| shade(c, amount))
            } else {
                base.map(|c| shade(c, -particles::random_between(0.0, *variation)))
            }
        }
        Colour::Multiply(sources) => {
            let mut iter = sources.iter();
            let Some(first) = iter.next() else { return [255; 4] };
            let mut out = colour(game, pack, first, context);
            for next in iter {
                out = multiply(colour(game, pack, next, context), out);
            }
            out
        }
        Colour::BlockTint { index, fallback } => match context.block {
            Some(state) if *index >= 0 => {
                game.block_tint_color(state, *index, context.pos).map_or_else(|| argb(*fallback), rgb_opaque)
            }
            _ => argb(*fallback),
        },
        Colour::FluidTint { index, fallback } => match context.fluid {
            Some(fluid) if *index >= 0 => fluid_tint(game, fluid, context.pos).unwrap_or_else(|| argb(*fallback)),
            _ => argb(*fallback),
        },
        Colour::BlockTexture { index, fallback } => {
            let Some(state) = context.block else { return argb(*fallback) };
            let tint = if *index < 0 {
                [255; 4]
            } else {
                game.block_tint_color(state, *index, context.pos).map_or([255; 4], rgb_opaque)
            };
            let name = block_name(game, state);
            let pixels = match pack.block_palettes.get(&name) {
                Some(palette) => {
                    let kind = palette
                        .rules
                        .iter()
                        .find(|(p, _)| block_state_matches(game, p, state))
                        .map_or(&palette.default, |(_, kind)| kind);
                    pack.palette(kind)
                }
                None => block_sprite(game, state)
                    .map_or_else(Default::default, |s| pack.sprite_pixels("minecraft:blocks", &s)),
            };
            multiply(pixel(&pixels), tint)
        }
        Colour::FluidTexture { flowing, index, fallback } => {
            let Some(fluid) = context.fluid else { return argb(*fallback) };
            let tint = if *index < 0 { [255; 4] } else { fluid_tint(game, fluid, context.pos).unwrap_or([255; 4]) };
            let pixels = match pack.fluid_palettes.get(fluid_id(Some(fluid))) {
                Some(palette) => {
                    let kind: &PaletteType = palette
                        .rules
                        .iter()
                        .find(|(p, _)| fluid_state_matches(p, Some(fluid)))
                        .map_or(&palette.default, |(_, kind)| kind);
                    pack.palette(kind)
                }
                None => pack.sprite_pixels("minecraft:blocks", &fluid_sprite(fluid, *flowing)),
            };
            multiply(pixel(&pixels), tint)
        }
        Colour::Redstone { fallback_power } => {
            let power = context.block.map_or(*fallback_power, |state| {
                let value = |name: &str| property(game, state, name);
                let full = |on: bool| if on { 15 } else { 0 };
                if let Some(lit) = value("lit") {
                    full(lit == "true")
                } else if block_name(game, state) == "minecraft:comparator" {
                    full(value("mode") == Some("subtract"))
                } else if let Some(power) = value("power") {
                    power.parse::<i32>().unwrap_or(0).clamp(0, 15)
                } else if let Some(powered) = value("powered") {
                    full(powered == "true")
                } else {
                    *fallback_power
                }
            });
            // `RedStoneWireBlock.COLORS`
            let f = power.clamp(0, 15) as f32 / 15.0;
            let r = f * 0.6 + if f > 0.0 { 0.4 } else { 0.3 };
            let g = (f * f * 0.7 - 0.5).clamp(0.0, 1.0);
            let b = (f * f * 0.6 - 0.7).clamp(0.0, 1.0);
            [255, (r * 255.0) as i32, (g * 255.0) as i32, (b * 255.0) as i32]
        }
    }
}

/// `Palette.getRandomColour`: an empty palette is white.
fn pixel(pixels: &[u32]) -> Argb {
    if pixels.is_empty() {
        return [255; 4];
    }
    argb(pixels[random_between_int(0, pixels.len() as i32 - 1) as usize])
}

/// The fluid model's tint: water's biome colour; lava has none.
fn fluid_tint(game: &Game<'_>, fluid: FluidState, pos: [i32; 3]) -> Option<Argb> {
    if !matches!(fluid.kind(), FluidKind::Water | FluidKind::FlowingWater) {
        return None;
    }
    let (cx, cz) = (pos[0] >> 4, pos[2] >> 4);
    let chunks = &game.world.chunks;
    let region = std::array::from_fn(|dz| {
        std::array::from_fn(|dx| chunks.get(&(cx + dx as i32 - 1, cz + dz as i32 - 1)).map(|c| &**c))
    });
    Some(rgb_opaque(game.pack.context.tables.water_tint(
        pos,
        &region,
        match &game.world_biomes {
            Some(biomes) => biomes,
            None => game.res.biomes(),
        },
        game.streaming.biome_zoom,
        game.streaming.biome_blend,
    )))
}
