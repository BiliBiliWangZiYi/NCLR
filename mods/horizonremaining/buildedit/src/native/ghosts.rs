// Parts of this file (`Look` and the setup of the mesher) follow the Horizon port of Litematica.
// Copyright (C) masa, sakura-ryoko and the authors of the Horizon port. Those parts are under the
// GNU Lesser General Public License, version 3 only (SPDX: LGPL-3.0-only); see LICENSE and NOTICE.

// For Horizon (a module of `game::client_ambient`): makes the quads of blocks not placed yet
// (`world/ghosts.rs`) with the game's own mesher, so they look as they will in the world.

use super::Game;
use horizon_client::chunk::{Chunk, ColumnLayout, Light, Section};
use horizon_client::mesher::{Mesher, TerrainVertex};
use horizon_client::streaming::WorkerContext;
use horizon_world::registry::BlockStateId;
use mod_buildedit::world::ghosts::{self, Column, Indexed, Key, Make};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Mutex};

/// How the world is drawn now.
struct Look {
    context: Arc<WorkerContext>,
    nether: bool,
    zoom: horizon_core::biome::BiomeZoom,
    blend: i32,
    cutout_leaves: bool,
    /// Grass and water take this biome's colour.
    biome: u16,
    /// Outline boxes of the blocks a block entity draws (chests, signs, beds): their models are
    /// not the mesher's, so these stand for them.
    boxes: Arc<Mutex<HashMap<u32, Vec<[f32; 6]>>>>,
}

fn chunk(clip: &Indexed, at: Key, sections: std::ops::RangeInclusive<i32>, layout: ColumnLayout, low: i32, biome: u16) -> Chunk {
    let mut out = Chunk::with_layout(at.0, at.1, layout);
    let mut bright = Section { light: Light::Uniform(0xFF), ..Default::default() };
    for i in 0..64 {
        bright.biomes.set(i, u32::from(biome));
    }
    let empty = Arc::new(bright.clone());
    out.sections.iter_mut().for_each(|s| *s = empty.clone());
    let mut states = Box::new([0u32; 4096]);
    for y in sections {
        states.fill(0);
        if let Some(to) = out.sections.get_mut((y - low) as usize)
            && clip.unpack([at.0, y, at.1], &mut states)
        {
            *to = Arc::new(Section { blocks: Section::from_blocks(&states), ..bright.clone() });
        }
    }
    out
}

fn column(clip: &Indexed, at: Key, look: &Look) -> Column {
    let mine: Vec<i32> = clip.clip.edit.sections.iter().filter(|s| (s.at[0], s.at[2]) == at).map(|s| s.at[1]).collect();
    let (Some(&lo), Some(&hi)) = (mine.iter().min(), mine.iter().max()) else { return Column::default() };
    if lo < -127 || hi > 125 {
        return Column::default();
    }
    let layout = ColumnLayout::of_level((lo - 1) * 16, (hi - lo + 3) * 16);
    let low = (lo - 1).min(-4);
    let made: Vec<Chunk> = (0..9).map(|n| chunk(clip, (at.0 + n % 3 - 1, at.1 + n / 3 - 1), lo - 1..=hi + 1, layout, low, look.biome)).collect();
    let region: [[Option<&Chunk>; 3]; 3] = std::array::from_fn(|z| std::array::from_fn(|x| Some(&made[z * 3 + x])));
    let c = &look.context;
    let mut quads: Vec<u8> = Vec::new();
    for y in mine {
        let mesh = Mesher {
            nether_shading: look.nether,
            shader_pack_lighting: false,
            separate_ao: false,
            shader_pack: false,
            looks: false,
            zoom: look.zoom,
            blend_radius: look.blend,
            smooth_lighting: true,
            cutout_leaves: look.cutout_leaves,
            opaque_ice: false,
            translucent_layers: &[],
            leaf_culling: Default::default(),
            hidden_states: &[],
            part_tables: &c.part_tables,
            model_data: &[],
            assets: &c.assets,
            render: &c.render,
            tables: &c.tables,
            biomes: &c.biomes,
            visibility: c.tables.visibility.clone(),
        }
        .mesh(&region, y - low);
        for v in mesh.solid.iter().chain(&mesh.translucent) {
            let mut v = *v;
            v.pos[1] += (y * 16) as f32;
            quads.extend_from_slice(bytemuck::bytes_of(&v));
        }
        let shapes = look.boxes.lock().unwrap_or_else(|e| e.into_inner());
        for (p, state) in &mesh.block_entities {
            let Some(layer) = c.render.model_catalog.particle(BlockStateId(*state)) else { continue };
            let own = [p[0] - at.0 * 16, p[1], p[2] - at.1 * 16].map(|v| v as f32);
            for b in shapes.get(state).into_iter().flatten() {
                cube(own, b, layer as u16, &mut quads);
            }
        }
    }
    Column { at, quads }
}

/// The six sides of a box with one sprite on it, shaded as the game shades sides.
fn cube(p: [f32; 3], b: &[f32; 6], layer: u16, out: &mut Vec<u8>) {
    for axis in 0..3 {
        // Two directions whose cross product points along the axis.
        let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
        for high in [false, true] {
            let mut corners = [(0, 0), (1, 0), (1, 1), (0, 1)];
            if !high {
                corners.reverse();
            }
            let shade = match (axis, high) {
                (1, true) => 255,
                (1, false) => 128,
                (2, _) => 204,
                _ => 153u32,
            };
            for (a, c) in corners {
                let mut at = [0.0f32; 3];
                at[axis] = b[axis + if high { 3 } else { 0 }];
                at[u] = b[u + 3 * a];
                at[v] = b[v + 3 * c];
                // The sprite upright on the sides.
                let uv = match axis {
                    0 => [at[2], 1.0 - at[1]],
                    1 => [at[0], at[2]],
                    _ => [at[0], 1.0 - at[1]],
                };
                let vertex = TerrainVertex::new(std::array::from_fn(|i| p[i] + at[i]), uv, layer, 0xFF00_0000 | shade * 0x01_0101, 0xF0F0);
                out.extend_from_slice(bytemuck::bytes_of(&vertex));
            }
        }
    }
}

/// Once a frame after the editor: how the world looks now, and the shapes the clips need.
pub(crate) fn frame(game: &Game<'_>) {
    if !ghosts::wanted() {
        return;
    }
    static BOXES: Mutex<Option<Arc<Mutex<HashMap<u32, Vec<[f32; 6]>>>>>> = Mutex::new(None);
    let boxes = BOXES.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default().clone();
    let facts = game.res.facts();
    {
        use horizon_world::collision_context::EntityContextKind;
        static ASKED: Mutex<Vec<usize>> = Mutex::new(Vec::new());
        let mut asked = ASKED.lock().unwrap_or_else(|e| e.into_inner());
        let clips = ghosts::clips();
        let now: Vec<usize> = clips.iter().map(|c| Arc::as_ptr(c) as usize).collect();
        if *asked != now {
            let mut boxes = boxes.lock().unwrap_or_else(|e| e.into_inner());
            for s in clips.iter().flat_map(|c| &c.clip.edit.sections) {
                for &state in s.states.palette() {
                    if facts.get(BlockStateId(state)).block_entity && !boxes.contains_key(&state) {
                        let shape = game.collision.cached_shapes().context_outline_shape(BlockStateId(state), EntityContextKind::Other);
                        let list = shape.map(|s| s.boxes().iter().map(|b| (b.min_position(), b.max_position())).map(|(a, b)| [a.x, a.y, a.z, b.x, b.y, b.z]).collect::<Vec<_>>()).unwrap_or_default();
                        boxes.insert(state, list.iter().map(|b| b.map(|v| v as f32)).collect());
                    }
                }
            }
            *asked = now;
        }
    }
    let context = game.worker_context();
    let eye = mod_buildedit::editor::pose().map_or([0; 3], |p| p.0.map(|v| v.floor() as i32));
    let biome = game.world.chunks.get(&(eye[0] >> 4, eye[2] >> 4)).map_or(0, |c| c.biome(eye[0], eye[1], eye[2]));
    // A new biome is taken only with new blocks: flying must not make ghosts anew.
    static BIOME: Mutex<Option<u16>> = Mutex::new(None);
    let mut kept = BIOME.lock().unwrap_or_else(|e| e.into_inner());
    if ghosts::fresh() || kept.is_none() {
        *kept = Some(biome);
    }
    let biome = kept.unwrap_or(biome);
    let s = &game.streaming;
    let mut h = DefaultHasher::new();
    (Arc::as_ptr(&context.render) as usize, Arc::as_ptr(&context.biomes) as usize, s.nether_shading, s.biome_blend, s.cutout_leaves, biome).hash(&mut h);
    ghosts::meshed_by(h.finish(), || {
        let look = Look { context: context.clone(), nether: s.nether_shading, zoom: s.biome_zoom, blend: s.biome_blend, cutout_leaves: s.cutout_leaves, biome, boxes };
        let make: Make = Arc::new(move |clip: &Indexed, at: Key| column(clip, at, &look));
        make
    });
}
