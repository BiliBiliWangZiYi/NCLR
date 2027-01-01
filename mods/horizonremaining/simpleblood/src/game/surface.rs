// Blood on blocks inside Horizon's client: the game as `surface::World`, the surfaces' effects,
// the changes of blocks, and `SurfaceRenderer`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use horizon_client::gfx::{DYNAMIC_TRANSLUCENT_OVERLAY, encode_dynamic_texture_handle};
use horizon_client::mesher::Vertex;
use horizon_core::position::BlockPos;
use horizon_world::registry::BlockStateId;
use mod_api::Identifier;
use mod_simpleblood::config;
use mod_simpleblood::emit::{Kind, Spawn, State as Born};
use mod_simpleblood::kinds::{GLOW_BIT, Rgb};
use mod_simpleblood::particle::{Cue, droplet};
use mod_simpleblood::surface::blocks::{Info, Lid, Moving, Quad, Sprite};
use mod_simpleblood::surface::geom::{Aabb, Dir, beside, swing};
use mod_simpleblood::surface::{Atlas, preview, Effect, Noise, Surfaces, World, sign, store};
use mod_simpleblood::vec::{V3, v3};

use super::simpleblood_blood::{View, block_name, fluid, v};
use crate::game::Game;

pub(super) const CANVAS: &str = "simpleblood:blood_canvas";
const OWNER: Option<&str> = Some("simpleblood");

/// The block states and pictures asked for so far.
#[derive(Default)]
struct Seen {
    info: HashMap<u32, Arc<Info>>,
    sprites: HashMap<u32, Option<Arc<Sprite>>>,
    /// The resources these are from.
    generation: u64,
}

thread_local! {
    static SEEN: RefCell<Seen> = RefCell::default();
}

/// Blocks that changed since the last tick, and what they were.
static CHANGED: Mutex<Vec<([i32; 3], u32)>> = Mutex::new(Vec::new());

pub(crate) fn block_changed(pos: BlockPos, old: BlockStateId) {
    let mut changed = CHANGED.lock().unwrap_or_else(|e| e.into_inner());
    if changed.len() < 1 << 16 {
        changed.push(([pos.x, pos.y, pos.z], old.0.into()));
    }
}

fn id(state: u32) -> BlockStateId {
    BlockStateId(state.try_into().unwrap_or_default())
}

/// A direction of the game's, whose crates have one each.
fn dir(d: impl std::fmt::Debug) -> Dir {
    Dir::parse(&format!("{d:?}").to_lowercase()).unwrap_or(Dir::Up)
}

/// The first frame of a picture in the packs, by its path under `textures/`.
pub(super) fn picture(game: &Game<'_>, name: &str) -> Option<Sprite> {
    let (space, path) = name.split_once(':').unwrap_or(("minecraft", name));
    let file = format!("assets/{space}/textures/{path}.png");
    let (w, h, rgba) = horizon_client::hud::decode_image_bytes(&game.pack.source.read(&file).ok()?).ok()?;
    let (mut fw, mut fh) = (w, h);
    let meta = game.pack.source.read(&format!("{file}.mcmeta")).ok();
    let meta = meta.and_then(|m| serde_json::from_slice::<serde_json::Value>(&m).ok());
    if let Some(animation) = meta.as_ref().and_then(|m| m.get("animation")) {
        let side = |key: &str| animation.get(key).and_then(serde_json::Value::as_u64).map(|n| n as u32);
        (fw, fh) = match (side("width"), side("height")) {
            (Some(fw), Some(fh)) => (fw, fh),
            (Some(fw), None) => (fw, h),
            (None, Some(fh)) => (w, fh),
            (None, None) => (w.min(h), w.min(h)),
        };
    }
    let (fw, fh) = (fw.clamp(1, w), fh.clamp(1, h));
    let rows = (0..fh).flat_map(|y| {
        let from = (y * w * 4) as usize;
        rgba[from..from + (fw * 4) as usize].iter().copied()
    });
    Some(Sprite { w: fw as i32, h: fh as i32, rgba: rows.collect() })
}

/// What the blocks of the settings' scene look like.
pub(super) fn show_blocks(game: &Game<'_>) {
    thread_local!(static SHOWN: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) });
    let generation = game.pack.render.generation as u64;
    if SHOWN.replace(Some(generation)) != Some(generation) {
        preview::set_pictures(preview::TEXTURES.map(|name| picture(game, name).map(std::sync::Arc::new)));
    }
}

fn info(game: &Game<'_>, state: u32) -> Info {
    let Some(block) = game.pack.assets.registry.state(id(state)) else {
        return Info { air: true, ..Info::default() };
    };
    let facts = game.res.facts().get(id(state));
    let name: &str = block.name.as_ref();
    let tagged = |tag: &str| game.items().block_tags.get(tag).is_some_and(|t| t.contains(name));
    let class = |c: &str| facts.classes.iter().any(|k| &**k == c);
    let props: std::collections::BTreeMap<String, String> =
        block.properties.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    let lit = props.get("lit").is_some_and(|v| v == "true");
    Info {
        id: name.to_owned(),
        air: game.world.is_air(id(state)),
        snow: tagged("minecraft:snow"),
        hot: tagged("minecraft:fire")
            || matches!(name, "minecraft:lava" | "minecraft:magma_block" | "minecraft:lava_cauldron")
            || lit && class("CampfireBlock"),
        glass: &*facts.sounds.step == "minecraft:block.glass.step",
        plant: tagged("minecraft:leaves")
            || ["VineBlock", "GrowingPlantBlock", "LanternBlock", "SugarCaneBlock", "VegetationBlock"]
                .into_iter()
                .any(class),
        props,
    }
}

impl World for View<'_, '_> {
    fn state(&self, [x, y, z]: [i32; 3]) -> u32 {
        self.0.world.block(x, y, z).0.into()
    }
    fn info(&self, state: u32) -> Arc<Info> {
        if let Some(known) = SEEN.with_borrow(|s| s.info.get(&state).cloned()) {
            return known;
        }
        let new = Arc::new(info(self.0, state));
        SEEN.with_borrow_mut(|s| s.info.insert(state, new.clone()));
        new
    }
    fn outline(&self, state: u32, pos: [i32; 3]) -> Vec<Aabb> {
        let game = self.0;
        let back = V3::of(pos) * -1.0;
        game.outline_boxes_iter(&game.world, id(state), &game.be_anims, pos, true)
            .map(|b| Aabb::new(b).shifted(back))
            .collect()
    }
    fn collision(&self, state: u32, pos: [i32; 3]) -> Vec<Aabb> {
        let game = self.0;
        let back = V3::of(pos) * -1.0;
        crate::game::native_state_shapes::collision_boxes(&game.world, game.collision, id(state), pos)
            .into_iter()
            .map(|b| Aabb::new(b).shifted(back))
            .collect()
    }
    fn quads(&self, state: u32) -> Vec<Quad> {
        let Ok(models) = self.0.pack.render.model_catalog.collect_seeded(id(state), 42) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (_, model) in models {
            let mut faces: Vec<_> = model.faces.iter().collect();
            faces.sort_by_key(|f| f.quad.cull.map_or(0, |d| dir(d) as i32 + 1));
            out.extend(faces.into_iter().map(|f| Quad {
                corners: f.quad.positions.map(|p| V3(p.map(f64::from))),
                u: f.quad.uv.map(|uv| uv[0]),
                v: f.quad.uv.map(|uv| uv[1]),
                sprite: f.layer,
                culled: f.quad.cull.map(dir),
                translucent: f.translucent,
            }));
        }
        out
    }
    fn sprite(&self, sprite: u32) -> Option<Arc<Sprite>> {
        if let Some(known) = SEEN.with_borrow(|s| s.sprites.get(&sprite).cloned()) {
            return known;
        }
        let new = self.0.pack.layer_names.get(&sprite).and_then(|name| picture(self.0, name)).map(Arc::new);
        SEEN.with_borrow_mut(|s| s.sprites.insert(sprite, new.clone()));
        new
    }
    fn particle_sprite(&self, state: u32) -> Option<u32> {
        self.0.pack.render.model_catalog.particle(id(state))
    }
    fn texture(&self, path: &str) -> Option<Sprite> {
        picture(self.0, path.trim_end_matches(".png"))
    }
    fn offset(&self, state: u32, [x, _, z]: [i32; 3]) -> V3 {
        self.0.pack.context.tables.offset(id(state), x, z).map_or(V3::default(), V3)
    }
    fn loaded(&self, [x, z]: [i32; 2]) -> bool {
        self.0.world.chunks.get(&(x, z)).is_some()
    }
    fn fluid(&self, pos: [i32; 3]) -> Option<f64> {
        fluid(self.0, pos).map(|f| f64::from(f.own_height()))
    }
    fn raining_at(&self, pos: [i32; 3]) -> bool {
        let g = self.0;
        let (rain, _) = g.weather_levels(1.0);
        crate::game::native_level_world::is_raining_at_world(
            &g.world,
            g.res.facts(),
            g.res.biomes(),
            g.res.behaviours(),
            g.dim.level(),
            g.can_have_weather() && rain > 0.2,
            pos,
        )
    }
    fn lid(&self, pos: [i32; 3], partial: f32) -> Option<Lid> {
        let game = self.0;
        let info = self.info(self.state(pos));
        if info.name().ends_with("shulker_box") {
            let at = |s: &horizon_client::block_entity_anim::Shulker| {
                s.progress_old + (s.progress - s.progress_old) * partial
            };
            return Some(Lid::Shulker(game.world.shulkers.get(&pos).map_or(0.0, at)));
        }
        if !info.name().ends_with("chest") {
            return None;
        }
        let mut open = game.be_anims.lid(pos, partial);
        // `ChestBlock.getConnectedDirection`
        let other = match (info.facing(), info.prop("type")) {
            (Some(Dir::North), Some("left")) | (Some(Dir::South), Some("right")) => Some(Dir::East),
            (Some(Dir::East), Some("left")) | (Some(Dir::West), Some("right")) => Some(Dir::South),
            (Some(Dir::South), Some("left")) | (Some(Dir::North), Some("right")) => Some(Dir::West),
            (Some(Dir::West), Some("left")) | (Some(Dir::East), Some("right")) => Some(Dir::North),
            _ => None,
        };
        if let Some(other) = other {
            open = open.max(game.be_anims.lid(beside(pos, other), partial));
        }
        Some(Lid::Chest(open))
    }
    fn moving(&self, pos: [i32; 3]) -> Option<Moving> {
        let world = &self.0.world;
        let all = world.moving_pistons.iter().chain(&world.moving_piston_fallback);
        all.clone().find(|(at, _)| *at == pos).map(|(_, m)| Moving {
            source: m.source,
            direction: dir(m.movement_direction()),
            state: m.moved_state.0.into(),
        })
    }
    fn time(&self) -> i64 {
        self.0.world.game_time as i64
    }
    fn player(&self) -> Option<V3> {
        self.0.player.as_ref().map(|p| v(p.position))
    }
    fn place(&self) -> Option<(String, String)> {
        let game = self.0;
        let world = match game.integrated.as_ref() {
            Some(server) => store::singleplayer(&server.save_folder),
            None => {
                let address = &game.remote.as_ref()?.session.address;
                store::server(Some(address).filter(|a| !a.is_empty() && *a != "local")?)
            }
        };
        Some((world, store::dimension(game.dim.id())))
    }
    fn view_chunks(&self) -> i32 {
        self.0.effective_render_distance()
    }
    fn shaders(&self) -> bool {
        !self.0.settings.horizon.shader_pack.is_empty()
    }
}

/// What a tick of the surfaces leaves for the particles and the sounds.
#[derive(Default)]
pub(super) struct Left {
    pub spawns: Vec<Spawn>,
    pub cues: Vec<(Cue, V3)>,
    pub smoke: Vec<(V3, V3)>,
}

/// `BloodSurfaces.tick`: `alive` is how many particles there are.
/// and `MobBlood.tick`, by `mobs`, whose blood goes into the same texture: `more` when it has any.
pub(super) fn tick(
    game: &mut Game<'_>,
    s: &mut Surfaces,
    alive: usize,
    more: bool,
    mobs: &mut dyn FnMut(&Game<'_>, &mut Surfaces, bool),
) -> Left {
    let config = config::get();
    s.s.clone_from(&config.surfaces);
    let changed = std::mem::take(&mut *CHANGED.lock().unwrap_or_else(|e| e.into_inner()));
    canvas(game, s, more);
    let still = game.is_paused() || !game.clock.runs_normally();
    let generation = game.pack.render.generation;
    let seen = SEEN.with_borrow_mut(|c| std::mem::replace(&mut c.generation, generation));
    let view = View(game);
    if seen != generation {
        SEEN.with_borrow_mut(|c| {
            c.info.clear();
            c.sprites.clear();
        });
        s.resources_changed(&view);
    }
    for (pos, was) in changed {
        s.block_changing(pos, was);
    }
    s.tick(&view, still);
    mobs(game, s, still);
    effects(game, s, alive)
}

/// The world is gone, or another.
pub(super) fn drop_all(s: &mut Surfaces) {
    CHANGED.lock().unwrap_or_else(|e| e.into_inner()).clear();
    s.unload(&name);
}

/// A block's name by its state, as it was last asked for.
fn name(state: u32) -> Option<String> {
    SEEN.with_borrow(|s| s.info.get(&state).map(|i| i.id.clone()))
}

/// The game closes: what lies on the blocks goes into the files.
pub(super) fn stopping(s: &mut Surfaces) {
    s.unload(&name);
    s.saved.settle(std::time::Duration::from_secs(3));
}

/// Makes the shared texture when there is none (at first, and after the screen lost its device).
fn canvas(game: &mut Game<'_>, s: &mut Surfaces, more: bool) {
    if s.tiles.is_empty() && !more || game.dynamic_textures.lookup(CANVAS).is_some() {
        return;
    }
    let Ok(name) = Identifier::parse(CANVAS) else { return };
    let side = Atlas::SIZE as u32;
    let blank = vec![0; (side * side * 4) as usize];
    if let Err(e) = game.dynamic_textures.create(&game.gui.atlas, OWNER, &name, [side, side], &blank) {
        log::error!("Simple Blood: no texture for blood on blocks: {e:?}");
        return;
    }
    for t in s.tiles.values_mut() {
        t.dirty = true;
    }
}

fn effects(game: &mut Game<'_>, s: &mut Surfaces, alive: usize) -> Left {
    let mut left = Left::default();
    let config = config::get();
    let most = config.particle_budget() as usize * 5 / 4;
    let mut water = false;
    for effect in std::mem::take(&mut s.effects) {
        match effect {
            Effect::Droplet(d) => {
                let at = d.at.block();
                let full = game.res.facts().get(game.world.block(at[0], at[1], at[2])).full_collision;
                if !full && alive + left.spawns.len() <= most {
                    left.spawns.push(droplet(&d));
                }
            }
            Effect::Fog { at, colour } => {
                if config.underwater.transform_to_fog {
                    let state = Born {
                        colour: Rgb::hex(colour & 0xff_ffff),
                        glows: colour & GLOW_BIT != 0,
                        ..Born::default()
                    };
                    let vel = v3(0.0, -0.01, 0.0);
                    left.spawns.push(Spawn { what: Kind::Fog, pos: at, vel, state, fog_scale: 1.0 });
                }
            }
            Effect::Smoke { at, up } => left.smoke.push((at, v3(0.0, up, 0.0))),
            Effect::Sound { noise, at } => left.cues.push((
                match noise {
                    Noise::Sizzle => Cue::Sizzle,
                    Noise::Plop(pixels) => Cue::Plop(pixels),
                },
                at,
            )),
            Effect::RedrawWater(pos) => {
                if !std::mem::replace(&mut water, true) {
                    *mod_simpleblood::WATER.write().unwrap_or_else(|e| e.into_inner()) = Some(s.water.clone());
                }
                redraw(game, pos);
            }
            Effect::Upload { slot, w, h, rgba } => {
                canvas(game, s, true);
                let [x, y] = Atlas::origin(slot).map(|c| c as u32);
                if let Ok(name) = Identifier::parse(CANVAS) {
                    let _ = game.dynamic_textures.update_region(OWNER, &name, [x, y], [w as u32, h as u32], &rgba);
                }
            }
        }
    }
    left
}

/// Builds the section a block is in again.
fn redraw(game: &mut Game<'_>, [x, y, z]: [i32; 3]) {
    let key = (x >> 4, z >> 4);
    let Some(section) = game.world.chunks.get_chunk(key.0, key.1).and_then(|c| c.section_index(y)) else { return };
    let mask = horizon_client::section_mask::SectionMask::single(section);
    game.world.dirty_sections.insert_column_mask(key, mask);
}

/// `SurfaceRenderer.render`
pub(super) fn draw(game: &Game<'_>, s: &mut Surfaces, camera: glam::DVec3, partial: f32, out: &mut Vec<Vertex>) {
    if !s.s.enabled || s.tiles.is_empty() {
        return;
    }
    let Some((handle, _)) = game.dynamic_textures.lookup(CANVAS) else { return };
    let (view, camera) = (View(game), V3(camera.to_array()));
    let far = f64::from(s.s.render_distance).powi(2);
    let now = s.now;
    let world = &game.world;
    for t in s.tiles.values_mut() {
        if t.slot < 0 || t.is_empty() {
            continue;
        }
        let distance = t.center().distance_sqr(camera);
        if distance > far {
            continue;
        }
        if now - t.light_tick >= 5 {
            let [x, y, z] = if t.custom { t.pos } else { beside(t.pos, t.face) };
            let stored = world.light(x, y, z);
            t.light = (stored & 0x0F, stored >> 4);
            t.light_tick = now;
        }
        let pose = if t.sway.is_some() { sign::pose(&view, t.pos, partial) } else { sign::Pose::default() };
        let lift = 0.0025 + distance.sqrt() * 0.00012 + if t.sway.is_some() { 0.004 } else { 0.0 };
        let mut origin = camera;
        if t.mover == Some(true)
            && let Some((_, m)) = world.moving_pistons.iter().find(|(at, _)| *at == t.pos)
        {
            origin = camera - V3(m.interpolated_offset(partial).map(f64::from));
        }
        let (mut o, mut u, mut v, mut n) = (t.o, t.u, t.v, t.n);
        if let Some((pivot, axis)) = t.sway {
            if pose.angle != 0.0 {
                o = pivot + swing(o - pivot, axis, pose.angle);
                [u, v, n] = [u, v, n].map(|p| swing(p, axis, pose.angle));
            }
            o = o + axis * pose.slide;
        }
        let centre = o + (u * t.w + v * t.h) * 0.5;
        let behind = (centre - origin).dot(n) >= 0.0;
        if behind && !view.info(t.state).see_through_block() {
            continue;
        }
        let at = o + (n - u - v) * lift - origin;
        let (across, down) = (u * (t.w + 2.0 * lift), v * (t.h + 2.0 * lift));
        let mut normal = n.normalize();
        let mut flip = u.cross(v).dot(n) < 0.0;
        if behind {
            flip = !flip;
            normal = normal * -1.0;
        }
        let texel = 1.0 / Atlas::SIZE as f32;
        let [u0, v0] = Atlas::origin(t.slot).map(|c| c as f32 * texel);
        let (iw, ih) = t.image_size();
        let (u1, v1) = (u0 + iw as f32 * texel, v0 + ih as f32 * texel);
        let mut corners = [(at, [u0, v0]), (at + across, [u1, v0]), (at + across + down, [u1, v1]), (at + down, [u0, v1])];
        if flip {
            corners.swap(1, 3);
        }
        let [nx, ny, nz] = normal.0.map(|c| (c * 127.0).round() as i8);
        let block = u32::from(t.light.0).max(t.glow.clamp(0, 15) as u32) * 16;
        let sky = u32::from(t.light.1) * 16;
        for (pos, uv) in corners {
            out.push(Vertex {
                normal: [nx, ny, nz, 127],
                pos: pos.0.map(|c| c as f32),
                uv,
                layer: DYNAMIC_TRANSLUCENT_OVERLAY,
                color: u32::MAX,
                light: sky | block << 8,
                glint_uv: encode_dynamic_texture_handle(handle),
            });
        }
    }
}
