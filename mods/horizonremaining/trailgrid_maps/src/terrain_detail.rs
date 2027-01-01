// SPDX-License-Identifier: GPL-3.0-only
use super::{Game, minimap_pages};
use ::trailgrid_maps::{
    radar::resource_id,
    runtime::{profiling, maps::{AtlasPage, Coverage, Frame, RELIEF_HEIGHT_LIMIT, Tile}},
};
use horizon_client::{chunk::Chunk, hud::{self, HudBatch, pictures::Picture}};
use horizon_core::geometry::Direction;
use horizon_world::registry::BlockStateId;
use std::{
    collections::{BTreeMap, HashMap},
    sync::{Arc, Weak},
    time::{Duration, Instant},
};

const DETAIL: usize = 4;
const CHUNK: usize = 16;
const SIZE: usize = CHUNK * DETAIL;

struct DetailTile {
    page: Weak<AtlasPage>,
    terrain: Weak<Tile>,
    live: Weak<Chunk>,
    slot: usize,
    picture: Arc<Picture>,
}

#[derive(Default)]
pub struct DetailCache {
    resource_version: Option<u64>,
    layers: HashMap<u32, String>,
    names: BTreeMap<u32, Option<Arc<str>>>,
    textures: BTreeMap<Arc<str>, Option<[i16; DETAIL * DETAIL]>>,
    tiles: BTreeMap<[i32; 2], DetailTile>,
    sheet: Option<ReliefSheet>,
}

struct ReliefSheet {
    picture: Arc<Picture>,
    pages: Vec<(Weak<AtlasPage>, usize)>,
    tiles: BTreeMap<[i32; 2], (u64, [usize; 2])>,
    updated: Instant,
}

impl ReliefSheet {
    fn base_row(&self, page: &Arc<AtlasPage>) -> Option<usize> {
        self.pages.iter().find(|(old, _)| old.as_ptr() == Arc::as_ptr(page)).map(|(_, row)| *row)
    }
}

impl DetailCache {
    pub fn clear(&mut self) { self.tiles.clear(); }

    pub fn refresh_relief_sheet(&mut self, frame: &Frame) {
        let Some(atlas) = frame.atlas.as_ref().filter(|atlas| frame.view.relief.is_some()
            && !atlas.pages.is_empty() && atlas.height <= 2048) else {
            self.sheet = None;
            return;
        };
        if let Some(sheet) = &self.sheet {
            let unchanged = sheet.pages.len() == atlas.pages.len()
                && sheet.pages.iter().zip(&atlas.pages).all(|((old, _), new)| old.as_ptr() == Arc::as_ptr(new))
                && sheet.tiles.len() == self.tiles.len()
                && self.tiles.iter().all(|(chunk, tile)| {
                    sheet.tiles.get(chunk).is_some_and(|(id, _)| *id == tile.picture.id)
                });
            if unchanged || sheet.updated.elapsed() < Duration::from_millis(140) { return; }
        }

        let _timing = profiling::measure("relief-sheet");
        let width = atlas.width;
        let columns = width / SIZE;
        let height = atlas.height + self.tiles.len().div_ceil(columns) * SIZE;
        let mut pixels = vec![0; width * height * 4];
        let mut base_row = 0;
        let mut pages = Vec::with_capacity(atlas.pages.len());
        for page in &atlas.pages {
            let start = base_row * width * 4;
            pixels[start..start + page.pixels.len()].copy_from_slice(&page.pixels);
            pages.push((Arc::downgrade(page), base_row));
            base_row += page.height;
        }
        debug_assert_eq!(base_row, atlas.height);
        let mut tiles = BTreeMap::new();
        for (slot, (chunk, tile)) in self.tiles.iter().enumerate() {
            let [x, z] = [(slot % columns) * SIZE, base_row + (slot / columns) * SIZE];
            for row in 0..SIZE {
                let at = ((z + row) * width + x) * 4;
                pixels[at..at + SIZE * 4].copy_from_slice(&tile.picture.pixels[row * SIZE * 4..(row + 1) * SIZE * 4]);
            }
            tiles.insert(*chunk, (tile.picture.id, [x, z]));
        }
        profiling::record("texture-transfer", Duration::ZERO, 1, ((height + 1) * width * 4) as u64);
        self.sheet = Some(ReliefSheet {
            picture: minimap_pages::terrain(width as u32, height as u32, pixels, false),
            pages,
            tiles,
            updated: Instant::now(),
        });
    }

    pub fn picture(&self, chunk: [i32; 2], page: &Arc<AtlasPage>, slot: usize) -> Option<&Arc<Picture>> {
        let entry = self.tiles.get(&chunk)?;
        (entry.slot == slot && entry.page.as_ptr() == Arc::as_ptr(page)).then_some(&entry.picture)
    }

    pub fn refresh(&mut self, game: &Game<'_>, frame: &Frame, coverage: &Coverage) {
        let _timing = profiling::measure("detail-tiles");
        let Some(atlas) = frame.atlas.as_ref().filter(|atlas| !atlas.pages.is_empty()) else {
            self.clear();
            return;
        };
        let version = game.block_sprites_version();
        if self.resource_version != Some(version) {
            self.clear();
            self.textures.clear();
            self.names.clear();
            self.layers = horizon_client::block_sprites::texture_names(&game.pack.context.render.sprite_layers);
            self.resource_version = Some(version);
        }
        let view = &frame.view;
        let extent = view.relief.as_ref().map_or(view.span.map(|size| size / 2.), |relief| {
            let (s, c) = view.angle.sin_cos();
            let width = view.span[0] / 2.;
            let height = (view.span[1] / 2. + RELIEF_HEIGHT_LIMIT * relief.pitch.sin()) / relief.pitch.cos();
            [width * c.abs() + height * s.abs(), width * s.abs() + height * c.abs()]
        });
        let distance = |chunk: [i32; 2]| {
            [0, 1].map(|axis| (f64::from(chunk[axis]) * 16. + 8. - view.center[axis]).abs())
        };
        self.tiles.retain(|&chunk, _| {
            let [dx, dz] = distance(chunk);
            dx < extent[0] + 32. && dz < extent[1] + 32.
                && game.world.chunks.contains_key(&(chunk[0], chunk[1]))
        });
        let mut pending = Vec::new();
        for (&chunk, &slot) in atlas.chunks.iter().zip(&atlas.slots) {
            let [dx, dz] = distance(chunk);
            if dx >= extent[0] + 9. || dz >= extent[1] + 9. { continue; }
            let Some(live) = game.world.chunks.get(&(chunk[0], chunk[1])) else { continue; };
            let Some(terrain) = coverage.detailed_tile(view.dimension, view.layer, chunk) else { continue; };
            let Some(page) = atlas.pages.get(slot / 256) else { continue; };
            if let Some(entry) = self.tiles.get_mut(&chunk) {
                if entry.live.as_ptr() == Arc::as_ptr(live) && entry.terrain.as_ptr() == Arc::as_ptr(terrain) {
                    if entry.slot == slot && entry.page.as_ptr() == Arc::as_ptr(page) {
                        continue;
                    }
                    if entry.page.upgrade().is_some_and(|old| same_tile_color(&old, entry.slot, page, slot)) {
                        entry.page = Arc::downgrade(page);
                        entry.slot = slot;
                        continue;
                    }
                }
            }
            pending.push((dx * dx + dz * dz, chunk, slot, page, live, terrain));
        }
        pending.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        let started = Instant::now();
        for (index, (distance_squared, chunk, slot, page, live, terrain)) in pending.into_iter().take(4).enumerate() {
            if index > 0 && started.elapsed() >= Duration::from_micros(1500) { break; }
            if self.tiles.len() >= 160 && !self.tiles.contains_key(&chunk) {
                let farthest = self.tiles.keys().copied().max_by_key(|&key| {
                    let [dx, dz] = distance(key);
                    (dx * dx + dz * dz) as u64
                }).unwrap();
                let [dx, dz] = distance(farthest);
                if dx * dx + dz * dz <= distance_squared { break; }
                self.tiles.remove(&farthest);
            }
            let pixels = self.tile_pixels(game, live, terrain, page, slot);
            self.tiles.insert(chunk, DetailTile {
                page: Arc::downgrade(page), terrain: Arc::downgrade(terrain), live: Arc::downgrade(live), slot,
                picture: minimap_pages::terrain(SIZE as u32, SIZE as u32, pixels, false),
            });
        }
    }

    fn tile_pixels(&mut self, game: &Game<'_>, chunk: &Chunk, terrain: &Tile, page: &AtlasPage, slot: usize) -> Vec<u8> {
        let origin = tile_origin(slot);
        let lookup = horizon_client::block_sprites::Lookup::new(&game.pack.context,
            game.renderer.as_ref().map_or(u32::MAX, |renderer| renderer.sprite_split()), &self.layers);
        let mut out = vec![0; SIZE * SIZE * 4];
        for z in 0..CHUNK {
            for x in 0..CHUNK {
                let index = ((origin[1] + z) * page.width + origin[0] + x) * 4;
                let color = &page.pixels[index..index + 4];
                if color[3] == 0 { continue; }
                let y = terrain.heights[z * CHUNK + x];
                let id = chunk.block(x as i32, y, z as i32);
                let name = self.names.entry(id.0).or_insert_with(|| {
                    let state = game.res.facts().states.get(id.0 as usize)?;
                    if !matches!(state.fluid, horizon_client::blocks::Fluid::None)
                        || state.name.contains("glass") || state.name.contains("portal") { return None; }
                    let sprites = lookup.state(BlockStateId(id.0));
                    let face = sprites.sides[Direction::Up as usize].first()?;
                    Some(Arc::from(face.texture.as_str()))
                });
                let pattern = name.as_ref().and_then(|name| {
                    self.textures.entry(name.clone()).or_insert_with(|| texture_pattern(game, name)).as_ref()
                });
                for dz in 0..DETAIL {
                    for dx in 0..DETAIL {
                        let pixel = ((z * DETAIL + dz) * SIZE + x * DETAIL + dx) * 4;
                        let shade = pattern.map_or(0, |pattern| pattern[dz * DETAIL + dx]);
                        for channel in 0..3 {
                            let value = i32::from(color[channel]);
                            out[pixel + channel] = (value + value * i32::from(shade) / 128).clamp(0, 255) as u8;
                        }
                        out[pixel + 3] = color[3];
                    }
                }
            }
        }
        out
    }
}

fn tile_origin(slot: usize) -> [usize; 2] {
    [(slot % 64) * CHUNK, (slot / 64 * CHUNK) % 64]
}

fn same_tile_color(old: &AtlasPage, old_slot: usize, page: &AtlasPage, slot: usize) -> bool {
    let [old_x, old_z] = tile_origin(old_slot);
    let [x, z] = tile_origin(slot);
    (0..CHUNK).all(|row| {
        let a = ((old_z + row) * old.width + old_x) * 4;
        let b = ((z + row) * page.width + x) * 4;
        old.pixels[a..a + CHUNK * 4] == page.pixels[b..b + CHUNK * 4]
    })
}

fn texture_pattern(game: &Game<'_>, name: &str) -> Option<[i16; DETAIL * DETAIL]> {
    let id = resource_id(name)?;
    let (namespace, path) = id.split_once(':')?;
    let path = path.strip_prefix("textures/").unwrap_or(path);
    let path = path.strip_suffix(".png").unwrap_or(path);
    let bytes = game.pack.source.read_limited(&format!("assets/{namespace}/textures/{path}.png"), 512 * 1024).ok()?;
    if bytes.get(..8)? != b"\x89PNG\r\n\x1a\n" || bytes.get(12..16)? != b"IHDR" { return None; }
    let width = u32::from_be_bytes(bytes.get(16..20)?.try_into().ok()?) as usize;
    let height = u32::from_be_bytes(bytes.get(20..24)?.try_into().ok()?) as usize;
    if !(DETAIL..=1024).contains(&width) || !(DETAIL..=2048).contains(&height) { return None; }
    let (_, _, pixels) = hud::decode_bytes(&bytes).ok()?;
    let frame_height = width.min(height);
    let luminance: [i16; DETAIL * DETAIL] = std::array::from_fn(|i| {
        let (x, z) = (i % DETAIL, i / DETAIL);
        let mut total = 0;
        let mut alpha = 0;
        for row in z * frame_height / DETAIL..(z + 1) * frame_height / DETAIL {
            for col in x * width / DETAIL..(x + 1) * width / DETAIL {
                let index = (row * width + col) * 4;
                let pixel = &pixels[index..index + 4];
                let luma = (3 * u32::from(pixel[0]) + 6 * u32::from(pixel[1]) + u32::from(pixel[2])) / 10;
                total += luma * u32::from(pixel[3]);
                alpha += u32::from(pixel[3]);
            }
        }
        total.checked_div(alpha).map_or(-1, |value| value as i16)
    });
    let mut lit = luminance.into_iter().filter(|&value| value >= 0).peekable();
    lit.peek()?;
    let (sum, count) = lit.fold((0, 0), |(sum, count), value| (sum + value, count + 1));
    let mean = sum / count;
    Some(luminance.map(|value| if value < 0 { 0 } else { (value - mean).clamp(-36, 36) }))
}

/// Paint the visible height field back-to-front. The atlas still owns the
/// colors, so resource textures and biome shading match the flat map.
pub fn paint_surface(
    game: &Game<'_>, batch: &mut HudBatch, frame: &Frame, detail: &DetailCache,
    pages: &[(Arc<AtlasPage>, Arc<Picture>)], rect: [f32; 4],
    claim_color: impl Fn([i32; 2]) -> Option<(u32, u32)>,
) -> bool {
    let view = &frame.view;
    let (Some(relief), Some(atlas)) = (&view.relief, &frame.atlas) else { return false; };
    let _timing = profiling::measure("relief-geometry");
    let stride = relief.stride as usize;
    let (sin, cos) = view.angle.sin_cos();
    let (pitch_sin, pitch_cos) = relief.pitch.sin_cos();
    let scale = [f64::from(rect[2]) / view.span[0], f64::from(rect[3]) / view.span[1]];
    let center = [f64::from(rect[0] + rect[2] / 2.), f64::from(rect[1] + rect[3] / 2.)];
    let lift = |height: i32| {
        (f64::from(height) - relief.reference).clamp(-RELIEF_HEIGHT_LIMIT, RELIEF_HEIGHT_LIMIT)
            * pitch_sin * scale[1]
    };
    let face_margin = (2. * RELIEF_HEIGHT_LIMIT * pitch_sin * scale[1]) as f32;
    let ground = |x: i32, z: i32| {
        let dx = f64::from(x) - view.center[0];
        let dz = f64::from(z) - view.center[1];
        let depth = -dx * sin + dz * cos;
        [center[0] + (dx * cos + dz * sin) * scale[0], center[1] + depth * pitch_cos * scale[1], depth]
    };
    let quad_from = |[sx, sy]: [f64; 2], size: usize| {
        let size = size as f64;
        let east = [size * cos * scale[0], -size * sin * pitch_cos * scale[1]];
        let south = [size * sin * scale[0], size * cos * pitch_cos * scale[1]];
        [ [sx, sy], [sx + east[0], sy + east[1]], [sx + east[0] + south[0], sy + east[1] + south[1]],
            [sx + south[0], sy + south[1]] ].map(|point| point.map(|p| p as f32))
    };
    let bounds = |quad: [[f32; 2]; 4]| {
        let min = [0, 1].map(|i| quad.iter().map(|p| p[i]).fold(f32::INFINITY, f32::min));
        let max = [0, 1].map(|i| quad.iter().map(|p| p[i]).fold(f32::NEG_INFINITY, f32::max));
        (min, max)
    };
    let intersects = |min: [f32; 2], max: [f32; 2]| {
        max[0] >= rect[0] && min[0] <= rect[0] + rect[2]
            && max[1] >= rect[1] && min[1] <= rect[1] + rect[3]
    };
    let visible = |quad| {
        let (min, max) = bounds(quad);
        intersects(min, max)
    };
    let x_dir = if sin <= 0. { 1 } else { -1 };
    let z_dir = if cos >= 0. { 1 } else { -1 };
    let x_face = if x_dir > 0 { (1, 2) } else { (3, 0) };
    let z_face = if z_dir > 0 { (2, 3) } else { (0, 1) };
    struct Source<'a> {
        picture: &'a Arc<Picture>,
        page: &'a AtlasPage,
        origin: [usize; 2],
        uv_origin: [usize; 2],
        texture_scale: usize,
        claim: Option<(u32, u32)>,
        tile: &'a Tile,
        east_or_west: Option<&'a Tile>,
        north_or_south: Option<&'a Tile>,
    }
    struct Cell {
        source: usize,
        local: [usize; 2],
        height: i32,
        quad: [[f32; 2]; 4],
        depth: f64,
        top_visible: bool,
    }
    let sheet = detail.sheet.as_ref();
    if let Some(sheet) = sheet {
        batch.pictures.push(sheet.picture.clone());
    }
    let mut sources = Vec::new();
    let mut cells = Vec::new();
    for (&chunk, &slot) in atlas.chunks.iter().zip(&atlas.slots) {
        let [x, z] = chunk.map(|axis| axis * 16);
        let [sx, sy, _] = ground(x, z);
        let (mut min, mut max) = bounds(quad_from([sx, sy], 16));
        min[1] -= face_margin / 2.;
        max[1] += face_margin / 2.;
        if !intersects(min, max) { continue; }
        let lookup = |key| relief.coverage.detailed_tile(view.dimension, view.layer, key).map(Arc::as_ref);
        let Some(tile) = lookup(chunk) else { continue; };
        let Some((page, image)) = pages.get(slot / 256) else { continue; };
        let texture = detail.picture(chunk, page, slot);
        let origin = tile_origin(slot);
        let (picture, uv_origin, texture_scale) = if let Some((sheet, y)) =
            sheet.and_then(|sheet| Some((sheet, sheet.base_row(page)?)))
        {
            if let Some((_, offset)) = sheet.tiles.get(&chunk)
                .filter(|(id, _)| texture.is_some_and(|p| p.id == *id))
            {
                (&sheet.picture, *offset, DETAIL)
            } else {
                (&sheet.picture, [origin[0], y + origin[1]], 1)
            }
        } else if let Some(texture) = texture {
            if !batch.pictures.iter().any(|p| p.id == texture.id) {
                batch.pictures.push(texture.clone());
            }
            (texture, [0; 2], DETAIL)
        } else {
            (image, origin, 1)
        };
        let source = sources.len();
        sources.push(Source {
            picture, page, origin, uv_origin, texture_scale, claim: claim_color(chunk),
            tile,
            east_or_west: lookup([chunk[0] + x_dir, chunk[1]]),
            north_or_south: lookup([chunk[0], chunk[1] + z_dir]),
        });
        for dz in (0..16).step_by(stride) {
            for dx in (0..16).step_by(stride) {
                let index = dz * 16 + dx;
                if tile.pixels.get(index * 4 + 3).is_none_or(|&alpha| alpha == 0) { continue; }
                let height = tile.heights[index];
                let [sx, sy, depth] = ground(x + dx as i32, z + dz as i32);
                let quad = quad_from([sx, sy - lift(height)], stride);
                let (min, max) = bounds(quad);
                let top_visible = intersects(min, max);
                if !top_visible && !intersects(min, [max[0], max[1] + face_margin]) { continue; }
                cells.push(Cell { source, local: [dx, dz], height, quad, depth, top_visible });
            }
        }
    }
    cells.sort_unstable_by(|a, b| a.depth.total_cmp(&b.depth));
    let neighbor = |tile: &Tile, adjacent: Option<&Tile>, x: i32, z: i32| {
        let tile = if (0..16).contains(&x) && (0..16).contains(&z) { tile } else { adjacent? };
        let i = (z.rem_euclid(16) * 16 + x.rem_euclid(16)) as usize;
        (tile.pixels.get(i * 4 + 3).copied()? != 0).then_some(tile.heights[i])
    };
    let first_run = batch.blends.len();
    for cell in &cells {
        let source = &sources[cell.source];
        let [x, z] = cell.local;
        let color = ((source.origin[1] + z) * source.page.width + source.origin[0] + x) * 4;
        let pixel = &source.page.pixels[color..color + 4];
        let uv_white = [0.5 / source.picture.width as f32,
            1. - 0.5 / source.picture.height as f32];
        let mut start = batch.vertices.len();
        for ((a, b), height, shade) in [
            (x_face, neighbor(source.tile, source.east_or_west, x as i32 + x_dir * stride as i32, z as i32), 70),
            (z_face, neighbor(source.tile, source.north_or_south, x as i32, z as i32 + z_dir * stride as i32), 83),
        ] {
            let lower = height.unwrap_or(cell.height.saturating_sub(1));
            if lower >= cell.height { continue; }
            let delta = (lift(cell.height) - lift(lower)) as f32;
            if delta <= 0. { continue; }
            let [left, right] = [cell.quad[a], cell.quad[b]];
            let side = [left, right, [right[0], right[1] + delta], [left[0], left[1] + delta]];
            if visible(side) {
                let shade = |value| (u16::from(value) * shade / 100) as u8;
                batch.quad(side, [uv_white; 4], hud::rgba(shade(pixel[0]), shade(pixel[1]), shade(pixel[2]), 255));
            }
        }
        if cell.top_visible {
            let uv_origin = source.uv_origin;
            let factor = source.texture_scale;
            let width = source.picture.width as f32;
            let height = source.picture.height as f32;
            let u = (uv_origin[0] + x * factor) as f32 / width;
            let v = (uv_origin[1] + z * factor) as f32 / height;
            let du = (stride * factor) as f32 / width;
            let dv = (stride * factor) as f32 / height;
            batch.quad(cell.quad, [[u, v], [u + du, v], [u + du, v + dv], [u, v + dv]], u32::MAX);
            if let Some((fill, border)) = source.claim {
                let [a, r, g, b] = fill.to_be_bytes();
                batch.quad(cell.quad, [uv_white; 4], hud::rgba(r, g, b, a));
                batch.blend_since(start, hud::Blend::Picture(source.picture.id));
                for (at_edge, a, b) in [(z == 0, 0, 1), (x + stride == 16, 1, 2),
                    (z + stride == 16, 2, 3), (x == 0, 3, 0)] {
                    if at_edge {
                        super::reworked_maps::draw_line(game, batch, cell.quad[a], cell.quad[b], rect, border);
                    }
                }
                start = batch.vertices.len();
            }
        }
        batch.blend_since(start, hud::Blend::Picture(source.picture.id));
    }
    profiling::record("relief-runs", Duration::ZERO, (batch.blends.len() - first_run) as u64, 0);
    !cells.is_empty()
}
