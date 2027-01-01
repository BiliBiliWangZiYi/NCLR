//! Non-persistent Far Terrain (LOD Distance) tile cache backed by `ClientHost::client_far_surface`.
//!
//! Tiles are indexed by `(lod_level, tx, tz)`, where each tile covers `16 × 16` cells spaced by
//! `stride = 1 << lod_level` blocks (`16 * stride` blocks per side). Explored `MapStore` cells
//! always take priority; this cache only fills unexplored areas on the surface layer of
//! sky-lit dimensions.

use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

use mod_api::ClientHost;

use super::palette::{PaletteCache, StateColor};
use crate::model::coords;
use crate::model::selection::SURFACE_LAYER;
use crate::model::shading::{ShadeSettings, SlopeDeltas, combined_factor};
use crate::model::tile::TILE_CELLS;
use crate::store::MapStore;

/// Maximum cached LOD tiles kept in memory (`4096 × 1 KB ≈ 4 MB`).
const MAX_TILES: usize = 4096;
/// Maximum `client_far_surface` tile fetches allowed per preload pass.
const MAX_TILES_PER_FRAME: usize = 12;
/// Soft wall-clock budget for fetching and baking far-terrain tiles in one preload pass.
const MAX_FETCH_BUDGET: Duration = Duration::from_micros(1500);
/// Cooldown before retrying a tile where `client_far_surface` returned no data at all.
const EMPTY_RETRY_COOLDOWN: Duration = Duration::from_secs(2);
/// Maximum negative-cache entries kept for empty tiles.
const MAX_EMPTY_ENTRIES: usize = 4096;
/// Maximum Chebyshev ring radius scanned outward from the view center in one pass.
const MAX_SCAN_RING: i32 = 96;
/// Side length of one LOD tile in sampled cells.
pub const FAR_TILE_SIDE: i32 = 16;
/// Padded query side (`1` extra north row + `1` extra west column) for seamless cross-tile slopes.
const PAD_SIDE: usize = (FAR_TILE_SIDE + 1) as usize;
const PAD_CELLS: usize = PAD_SIDE * PAD_SIDE;

const WATER_FALLBACK: [f32; 3] = [177.0, 177.0, 177.0];

struct FarSample {
    height: i32,
    block: String,
    water: Option<i32>,
    biome: String,
}

/// Settings affecting baked far-terrain colours.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FarConfig {
    pub palette_version: u64,
    pub vanilla_colors: bool,
    pub biome_colors_in_vanilla: bool,
    pub shade: ShadeSettings,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FarTileKey {
    pub level: u8,
    pub tx: i32,
    pub tz: i32,
}

struct FarTile {
    /// RGBA texels (0..=255), alpha == 0 means no far-terrain data at that cell.
    pixels: [[u8; 4]; TILE_CELLS],
    serial: u64,
}

/// Choose the LOD level matching `bpp` (blocks per pixel): 0 when zoomed close, 1..=5 when zoomed out.
pub fn lod_level_for_bpp(bpp: f64) -> u8 {
    if bpp < 1.5 {
        0
    } else {
        (bpp.log2().floor() as i32).clamp(1, 5) as u8
    }
}

/// Map a world block coordinate `(bx, bz)` and `level` to `(FarTileKey, cell_index)`.
#[cfg(any(not(target_arch = "wasm32"), test))]
pub fn block_to_far_tile(level: u8, bx: i32, bz: i32) -> (FarTileKey, usize) {
    let shift = level.min(5) as i32;
    let sx = bx >> shift;
    let sz = bz >> shift;
    let tx = sx >> 4;
    let tz = sz >> 4;
    let lx = sx & 15;
    let lz = sz & 15;
    (
        FarTileKey {
            level: shift as u8,
            tx,
            tz,
        },
        (lz * FAR_TILE_SIDE + lx) as usize,
    )
}

/// Bounded, read-only LRU cache of far-terrain LOD tiles.
pub struct FarTerrainCache {
    config: Option<FarConfig>,
    tiles: HashMap<FarTileKey, FarTile>,
    order: VecDeque<(FarTileKey, u64)>,
    level_counts: [usize; 6],
    /// Short-lived negative cache so tiles outside LOD range aren't re-polled every frame.
    empty_retry: HashMap<FarTileKey, Instant>,
    serial: u64,
    max_tiles: usize,
}

impl Default for FarTerrainCache {
    fn default() -> Self {
        Self::new(MAX_TILES)
    }
}

impl FarTerrainCache {
    pub fn new(max_tiles: usize) -> Self {
        Self {
            config: None,
            tiles: HashMap::new(),
            order: VecDeque::new(),
            level_counts: [0; 6],
            empty_retry: HashMap::new(),
            serial: 0,
            max_tiles: max_tiles.max(16),
        }
    }

    pub fn clear(&mut self) {
        self.tiles.clear();
        self.order.clear();
        self.level_counts = [0; 6];
        self.empty_retry.clear();
        self.config = None;
    }

    pub fn len(&self) -> usize {
        self.tiles.len()
    }

    /// Drop cached tiles if shading/palette configuration changed (normalizing brightness when
    /// lighting is disabled).
    pub fn ensure_config(&mut self, mut cfg: FarConfig) {
        if !cfg.shade.light_shading {
            cfg.shade.brightness = 1.0;
        }
        if self.config != Some(cfg) {
            self.tiles.clear();
            self.order.clear();
            self.level_counts = [0; 6];
            self.empty_retry.clear();
            self.config = Some(cfg);
        }
    }

    /// Preload up to `MAX_TILES_PER_FRAME` missing LOD tiles covering `rect` (`[min_x, max_x, min_z, max_z]`),
    /// expanding outward from the center of the view so the center fills first at any zoom level.
    /// Returns `true` if at least one new tile with data was cached.
    pub fn preload_view(
        &mut self,
        host: &dyn ClientHost,
        store: &MapStore,
        palette: &mut PaletteCache,
        mut cfg: FarConfig,
        rect: [i32; 4],
        bpp: f64,
    ) -> bool {
        if !cfg.shade.light_shading {
            cfg.shade.brightness = 1.0;
        }
        palette.ensure_version(host);
        cfg.palette_version = palette.current_version();
        self.ensure_config(cfg);
        let level = lod_level_for_bpp(bpp);
        let stride = 1i32 << level;
        let span = FAR_TILE_SIDE * stride;
        let min_tx = rect[0].div_euclid(span);
        let max_tx = rect[1].div_euclid(span);
        let min_tz = rect[2].div_euclid(span);
        let max_tz = rect[3].div_euclid(span);
        let center_tx = ((min_tx as i64 + max_tx as i64) / 2) as i32;
        let center_tz = ((min_tz as i64 + max_tz as i64) / 2) as i32;
        let now = Instant::now();
        if self.empty_retry.len() > MAX_EMPTY_ENTRIES {
            self.empty_retry.retain(|_, until| *until > now);
            if self.empty_retry.len() > MAX_EMPTY_ENTRIES {
                self.empty_retry.clear();
            }
        }

        let missing = self.collect_missing_center_first(
            store,
            TileSearchBounds {
                level,
                min_tx,
                max_tx,
                min_tz,
                max_tz,
                center_tx,
                center_tz,
            },
            now,
            MAX_TILES_PER_FRAME,
        );
        if missing.is_empty() {
            return false;
        }

        let started = Instant::now();
        let mut loaded_any = false;
        let mut columns = Vec::with_capacity(PAD_CELLS);
        for (fetched, key) in missing.into_iter().enumerate() {
            if fetched > 0 && started.elapsed() >= MAX_FETCH_BUDGET {
                break;
            }
            let origin_x = key.tx.saturating_mul(span);
            let origin_z = key.tz.saturating_mul(span);
            columns.clear();
            for lz in -1..FAR_TILE_SIDE {
                for lx in -1..FAR_TILE_SIDE {
                    columns.push((
                        origin_x.saturating_add(lx * stride),
                        origin_z.saturating_add(lz * stride),
                    ));
                }
            }
            let Ok(data) = host.client_far_surface(&columns) else {
                break;
            };
            if data.len() != PAD_CELLS {
                continue;
            }
            let samples: Vec<Option<FarSample>> = data
                .into_iter()
                .map(|opt| {
                    opt.map(|c| FarSample {
                        height: c.height,
                        block: c.block,
                        water: c.water,
                        biome: c.biome,
                    })
                })
                .collect();

            let tile = bake_far_tile(host, palette, &cfg, &columns, &samples, level);
            let has_pixels = tile.pixels.iter().any(|p| p[3] > 0);
            if has_pixels {
                self.empty_retry.remove(&key);
                self.insert(key, tile);
                loaded_any = true;
            } else {
                self.empty_retry.insert(key, now + EMPTY_RETRY_COOLDOWN);
            }
        }
        loaded_any
    }

    fn collect_missing_center_first(
        &self,
        store: &MapStore,
        bounds: TileSearchBounds,
        now: Instant,
        limit: usize,
    ) -> Vec<FarTileKey> {
        let TileSearchBounds {
            level,
            min_tx,
            max_tx,
            min_tz,
            max_tz,
            center_tx,
            center_tz,
        } = bounds;
        let mut out: Vec<FarTileKey> = Vec::with_capacity(limit);
        let mut ring_hits: Vec<(i64, FarTileKey)> = Vec::new();
        let max_r = max_tx
            .saturating_sub(center_tx)
            .max(center_tx.saturating_sub(min_tx))
            .max(max_tz.saturating_sub(center_tz))
            .max(center_tz.saturating_sub(min_tz))
            .min(MAX_SCAN_RING);
        let check_tile = |tx: i32, tz: i32, ring_hits: &mut Vec<(i64, FarTileKey)>| {
            if tx < min_tx || tx > max_tx || tz < min_tz || tz > max_tz {
                return;
            }
            let key = FarTileKey { level, tx, tz };
            if self.tiles.contains_key(&key) {
                return;
            }
            if let Some(&until) = self.empty_retry.get(&key)
                && until > now
            {
                return;
            }
            if level == 0 {
                let (rkey, slot, _) = coords::block_in_region(SURFACE_LAYER, tx * 16, tz * 16);
                if store.region(&rkey).and_then(|r| r.tile(slot)).is_some() {
                    return;
                }
            }
            let dx = tx as i64 - center_tx as i64;
            let dz = tz as i64 - center_tz as i64;
            ring_hits.push((dx * dx + dz * dz, key));
        };

        for r in 0..=max_r {
            ring_hits.clear();
            if r == 0 {
                check_tile(center_tx, center_tz, &mut ring_hits);
            } else {
                let x0 = center_tx.saturating_sub(r);
                let x1 = center_tx.saturating_add(r);
                let z0 = center_tz.saturating_sub(r);
                let z1 = center_tz.saturating_add(r);
                let cx0 = x0.max(min_tx);
                let cx1 = x1.min(max_tx);
                if z0 >= min_tz && z0 <= max_tz {
                    for tx in cx0..=cx1 {
                        check_tile(tx, z0, &mut ring_hits);
                    }
                }
                if z1 >= min_tz && z1 <= max_tz && z1 != z0 {
                    for tx in cx0..=cx1 {
                        check_tile(tx, z1, &mut ring_hits);
                    }
                }
                let cz0 = z0.saturating_add(1).max(min_tz);
                let cz1 = z1.saturating_sub(1).min(max_tz);
                if cz0 <= cz1 {
                    if x0 >= min_tx && x0 <= max_tx {
                        for tz in cz0..=cz1 {
                            check_tile(x0, tz, &mut ring_hits);
                        }
                    }
                    if x1 >= min_tx && x1 <= max_tx && x1 != x0 {
                        for tz in cz0..=cz1 {
                            check_tile(x1, tz, &mut ring_hits);
                        }
                    }
                }
            }
            if !ring_hits.is_empty() {
                ring_hits.sort_by_key(|(d2, _)| *d2);
                for (_, key) in ring_hits.iter().copied() {
                    out.push(key);
                    if out.len() >= limit {
                        return out;
                    }
                }
            }
        }
        out
    }

    fn insert(&mut self, key: FarTileKey, mut tile: FarTile) {
        self.serial = self.serial.wrapping_add(1);
        let serial = self.serial;
        tile.serial = serial;
        if self.tiles.insert(key, tile).is_none() {
            self.level_counts[key.level.min(5) as usize] += 1;
        }
        self.order.push_back((key, serial));
        while self.tiles.len() > self.max_tiles {
            let Some((old_key, old_serial)) = self.order.pop_front() else {
                break;
            };
            if self.tiles.get(&old_key).map(|t| t.serial) == Some(old_serial) {
                self.tiles.remove(&old_key);
                let lv = old_key.level.min(5) as usize;
                self.level_counts[lv] = self.level_counts[lv].saturating_sub(1);
            }
        }
        if self.order.len() > self.tiles.len().saturating_mul(2) + 64 {
            let tiles = &self.tiles;
            self.order
                .retain(|(k, s)| tiles.get(k).map(|t| t.serial) == Some(*s));
        }
    }

    /// Sample a cached far-terrain RGBA pixel (`[r, g, b, a_0_1]`) for world block `(bx, bz)`.
    #[cfg(any(not(target_arch = "wasm32"), test))]
    pub fn sample(&self, bx: i32, bz: i32, bpp: f64) -> Option<[f32; 4]> {
        if self.tiles.is_empty() {
            return None;
        }
        let pref = lod_level_for_bpp(bpp);
        let check = |level: u8| -> Option<[f32; 4]> {
            if self.level_counts[level.min(5) as usize] == 0 {
                return None;
            }
            let (key, idx) = block_to_far_tile(level, bx, bz);
            let tile = self.tiles.get(&key)?;
            let px = tile.pixels[idx];
            if px[3] == 0 {
                None
            } else {
                Some([
                    px[0] as f32,
                    px[1] as f32,
                    px[2] as f32,
                    px[3] as f32 / 255.0,
                ])
            }
        };
        if let Some(px) = check(pref) {
            return Some(px);
        }
        for dist in 1..=5i32 {
            for lv in [pref as i32 - dist, pref as i32 + dist] {
                if (0..=5).contains(&lv)
                    && let Some(px) = check(lv as u8)
                {
                    return Some(px);
                }
            }
        }
        None
    }

    #[inline]
    fn sample_cell_fast<'a>(
        &'a self,
        level: u8,
        cx: i32,
        cz: i32,
        last: &mut Option<(FarTileKey, &'a FarTile)>,
    ) -> Option<[f32; 4]> {
        let tx = cx >> 4;
        let tz = cz >> 4;
        let idx = (((cz & 15) << 4) | (cx & 15)) as usize;
        let key = FarTileKey { level, tx, tz };
        let tile = match *last {
            Some((lk, lt)) if lk == key => lt,
            _ => {
                let lt = self.tiles.get(&key)?;
                *last = Some((key, lt));
                lt
            }
        };
        let px = tile.pixels[idx];
        if px[3] == 0 {
            None
        } else {
            Some([
                px[0] as f32,
                px[1] as f32,
                px[2] as f32,
                px[3] as f32 / 255.0,
            ])
        }
    }

    /// Sample a cached far-terrain RGBA pixel with premultiplied alpha-aware bilinear filtering
    /// so edges blend cleanly without dark halos. Falls back to other LOD levels if `pref` is empty.
    fn sample_bilinear<'a>(
        &'a self,
        wx: f64,
        wz: f64,
        pref: u8,
        last: &mut Option<(FarTileKey, &'a FarTile)>,
    ) -> Option<[f32; 4]> {
        let inv_stride = 1.0 / (1i32 << pref) as f64;
        let fx = wx * inv_stride - 0.5;
        let fz = wz * inv_stride - 0.5;
        let x0 = fx.floor() as i32;
        let z0 = fz.floor() as i32;
        let tx = (fx - x0 as f64) as f32;
        let tz = (fz - z0 as f64) as f32;

        let mut wr = 0.0f32;
        let mut wg = 0.0f32;
        let mut wb = 0.0f32;
        let mut wa = 0.0f32;
        let lx = x0 & 15;
        let lz = z0 & 15;
        if lx < 15 && lz < 15 {
            // Fast path: all 4 bilinear taps live in the same FarTile (1 lookup per pixel).
            let key = FarTileKey {
                level: pref,
                tx: x0 >> 4,
                tz: z0 >> 4,
            };
            let tile_opt = match *last {
                Some((lk, lt)) if lk == key => Some(lt),
                _ => {
                    let found = self.tiles.get(&key);
                    if let Some(lt) = found {
                        *last = Some((key, lt));
                    }
                    found
                }
            };
            if let Some(tile) = tile_opt {
                let row0 = (lz as usize) * 16 + (lx as usize);
                let taps = [
                    (tile.pixels[row0], (1.0 - tx) * (1.0 - tz)),
                    (tile.pixels[row0 + 1], tx * (1.0 - tz)),
                    (tile.pixels[row0 + 16], (1.0 - tx) * tz),
                    (tile.pixels[row0 + 17], tx * tz),
                ];
                for (px, w) in taps {
                    if px[3] > 0 {
                        let aw = (px[3] as f32 / 255.0) * w;
                        wr += px[0] as f32 * aw;
                        wg += px[1] as f32 * aw;
                        wb += px[2] as f32 * aw;
                        wa += aw;
                    }
                }
            }
        } else {
            let corners = [
                (x0, z0, (1.0 - tx) * (1.0 - tz)),
                (x0.saturating_add(1), z0, tx * (1.0 - tz)),
                (x0, z0.saturating_add(1), (1.0 - tx) * tz),
                (x0.saturating_add(1), z0.saturating_add(1), tx * tz),
            ];
            for (cx, cz, w) in corners {
                if let Some(c) = self.sample_cell_fast(pref, cx, cz, last) {
                    let aw = c[3] * w;
                    wr += c[0] * aw;
                    wg += c[1] * aw;
                    wb += c[2] * aw;
                    wa += aw;
                }
            }
        }
        if wa > 1e-4 {
            return Some([wr / wa, wg / wa, wb / wa, wa]);
        }

        // Fallback to the nearest populated LOD level covering this block.
        let bx = wx.floor() as i32;
        let bz = wz.floor() as i32;
        for dist in 1..=5i32 {
            for cand in [pref as i32 - dist, pref as i32 + dist] {
                if (0..=5).contains(&cand) && self.level_counts[cand as usize] > 0 {
                    let lv = cand as u8;
                    if let Some(c) = self.sample_cell_fast(lv, bx >> lv, bz >> lv, last) {
                        return Some(c);
                    }
                }
            }
        }
        None
    }

    /// Rasterize cached far-terrain LOD tiles into an RGBA8 buffer centered on `view.center` at
    /// `view.bpp` blocks per pixel, rotated counter-clockwise by `view.rotation_deg` (matches
    /// clockwise camera heading) and multiplied by `view.opacity`.
    pub fn render_into(&self, out: &mut Vec<u8>, view: FarRenderView) {
        let FarRenderView {
            width,
            height,
            center,
            bpp,
            rotation_deg,
            opacity,
        } = view;
        let w = width as usize;
        let h = height as usize;
        out.clear();
        let Some(byte_len) = w.checked_mul(h).and_then(|n| n.checked_mul(4)) else {
            return;
        };
        out.resize(byte_len, 0);
        if self.tiles.is_empty()
            || w == 0
            || h == 0
            || !(bpp > 1e-9 && bpp.is_finite())
            || !center[0].is_finite()
            || !center[1].is_finite()
        {
            return;
        }
        let pref = lod_level_for_bpp(bpp);
        let theta = (rotation_deg as f64).to_radians();
        let (cos, sin) = (theta.cos(), theta.sin());
        let half_w = w as f64 * 0.5;
        let half_h = h as f64 * 0.5;
        let a_scale = (opacity.clamp(0.0, 1.0) * 255.0).round();
        let mut last: Option<(FarTileKey, &FarTile)> = None;
        for py in 0..h {
            let dy = (py as f64 + 0.5 - half_h) * bpp;
            let row = py * w * 4;
            for px in 0..w {
                let dx = (px as f64 + 0.5 - half_w) * bpp;
                let wx = center[0] + dx * cos - dy * sin;
                let wz = center[1] + dx * sin + dy * cos;
                if let Some(c) = self.sample_bilinear(wx, wz, pref, &mut last) {
                    let idx = row + px * 4;
                    out[idx] = c[0].round().clamp(0.0, 255.0) as u8;
                    out[idx + 1] = c[1].round().clamp(0.0, 255.0) as u8;
                    out[idx + 2] = c[2].round().clamp(0.0, 255.0) as u8;
                    out[idx + 3] = (c[3] * a_scale).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
}

/// Tile-space viewport bounds used to search for missing far-terrain tiles center-first.
#[derive(Clone, Copy)]
struct TileSearchBounds {
    level: u8,
    min_tx: i32,
    max_tx: i32,
    min_tz: i32,
    max_tz: i32,
    center_tx: i32,
    center_tz: i32,
}

/// View parameters for rasterizing cached far-terrain tiles into an RGBA8 buffer.
#[derive(Clone, Copy)]
pub struct FarRenderView {
    pub width: u32,
    pub height: u32,
    pub center: [f64; 2],
    pub bpp: f64,
    pub rotation_deg: f32,
    pub opacity: f32,
}

fn bake_far_tile(
    host: &dyn ClientHost,
    palette: &mut PaletteCache,
    cfg: &FarConfig,
    columns: &[(i32, i32)],
    data: &[Option<FarSample>],
    level: u8,
) -> FarTile {
    let need_tint = !cfg.vanilla_colors || cfg.biome_colors_in_vanilla;
    let mut names: Vec<&str> = Vec::new();
    for z in 0..FAR_TILE_SIDE as usize {
        for x in 0..FAR_TILE_SIDE as usize {
            let pi = (z + 1) * PAD_SIDE + (x + 1);
            if let Some(col) = &data[pi] {
                names.push(col.block.as_str());
            }
        }
    }
    names.push("minecraft:water");
    palette.prewarm_states(host, &names, cfg.vanilla_colors, need_tint);
    let wc = palette.resolve(host, "minecraft:water", cfg.vanilla_colors, need_tint);
    let water_raw = if wc.rgba == StateColor::MISSING.rgba {
        [
            WATER_FALLBACK[0],
            WATER_FALLBACK[1],
            WATER_FALLBACK[2],
            180.0,
        ]
    } else {
        [
            wc.rgba[0] as f32,
            wc.rgba[1] as f32,
            wc.rgba[2] as f32,
            wc.rgba[3] as f32,
        ]
    };

    let mut pixels = [[0u8; 4]; TILE_CELLS];
    let mut heights = [None::<i32>; PAD_CELLS];
    for (i, col_opt) in data.iter().enumerate() {
        if let Some(col) = col_opt {
            heights[i] = Some(col.water.unwrap_or(col.height) - 1);
        }
    }
    let stride_f = (1u32 << level.min(5)) as f32;
    let light_brightness = if cfg.shade.light_shading {
        cfg.shade.brightness
    } else {
        1.0
    };

    for z in 0..FAR_TILE_SIDE as usize {
        for x in 0..FAR_TILE_SIDE as usize {
            let pi = (z + 1) * PAD_SIDE + (x + 1);
            let i = z * FAR_TILE_SIDE as usize + x;
            let Some(col) = &data[pi] else {
                continue;
            };
            let (bx, bz) = columns[pi];
            let color = palette.resolve(host, &col.block, cfg.vanilla_colors, need_tint);
            if color.rgba[3] == 0 {
                continue;
            }
            let top_y = col.water.unwrap_or(col.height) - 1;
            let pos = [bx, top_y, bz];
            let mut r = color.rgba[0] as f32;
            let mut g = color.rgba[1] as f32;
            let mut b = color.rgba[2] as f32;
            if need_tint
                && color.tint_index >= 0
                && let Some(tint) =
                    palette.tint(host, &col.block, &col.biome, color.tint_index, pos, false)
            {
                if cfg.vanilla_colors {
                    let scale = (r.max(g).max(b) / 255.0).clamp(0.55, 1.0);
                    r = ((tint >> 16) & 0xFF) as f32 * scale;
                    g = ((tint >> 8) & 0xFF) as f32 * scale;
                    b = (tint & 0xFF) as f32 * scale;
                } else {
                    r *= ((tint >> 16) & 0xFF) as f32 / 255.0;
                    g *= ((tint >> 8) & 0xFF) as f32 / 255.0;
                    b *= (tint & 0xFF) as f32 / 255.0;
                }
            }
            let mut deltas = SlopeDeltas::default();
            if cfg.shade.terrain_slopes > 0 {
                if let Some(nh) = heights[z * PAD_SIDE + (x + 1)] {
                    deltas.vertical = ((top_y - nh) as f32 / stride_f).round() as i32;
                }
                if let Some(dh) = heights[z * PAD_SIDE + x] {
                    deltas.diagonal = ((top_y - dh) as f32 / stride_f).round() as i32;
                }
            }
            // Far terrain is open-sky land with no local block light; pass light = 0 so it
            // darkens consistently with explored surface chunks at night.
            let factor = combined_factor(&cfg.shade, 0, top_y, deltas, false, None);
            r = (r * factor[0]).clamp(0.0, 255.0);
            g = (g * factor[1]).clamp(0.0, 255.0);
            b = (b * factor[2]).clamp(0.0, 255.0);
            let mut alpha = color.rgba[3] as f32 / 255.0;

            if let Some(water_top) = col.water {
                let depth = (water_top - col.height).clamp(1, 255) as f32;
                let mut wrgb = water_raw;
                if need_tint {
                    let wtint = palette
                        .tint(
                            host,
                            "minecraft:water",
                            &col.biome,
                            wc.tint_index.max(0),
                            pos,
                            false,
                        )
                        .unwrap_or(0x3F76E4);
                    if cfg.vanilla_colors {
                        let scale = (wrgb[0].max(wrgb[1]).max(wrgb[2]) / 255.0).clamp(0.55, 1.0);
                        wrgb[0] = ((wtint >> 16) & 0xFF) as f32 * scale;
                        wrgb[1] = ((wtint >> 8) & 0xFF) as f32 * scale;
                        wrgb[2] = (wtint & 0xFF) as f32 * scale;
                    } else {
                        wrgb[0] *= ((wtint >> 16) & 0xFF) as f32 / 255.0;
                        wrgb[1] *= ((wtint >> 8) & 0xFF) as f32 / 255.0;
                        wrgb[2] *= (wtint & 0xFF) as f32 / 255.0;
                    }
                }
                let wa = ((wrgb[3] / 255.0).max(0.55) + (depth * 0.02)).clamp(0.55, 0.92);
                let dim = (9.0 + (15.0 - depth).max(0.0)) / 24.0;
                r = r * dim * (1.0 - wa) + wrgb[0] * dim * light_brightness * wa;
                g = g * dim * (1.0 - wa) + wrgb[1] * dim * light_brightness * wa;
                b = b * dim * (1.0 - wa) + wrgb[2] * dim * light_brightness * wa;
                alpha = alpha.max(wa);
            }

            pixels[i] = [
                r.round().clamp(0.0, 255.0) as u8,
                g.round().clamp(0.0, 255.0) as u8,
                b.round().clamp(0.0, 255.0) as u8,
                (alpha.clamp(0.0, 1.0) * 255.0).round() as u8,
            ];
        }
    }

    FarTile { pixels, serial: 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lod_level_tracks_bpp() {
        assert_eq!(lod_level_for_bpp(0.5), 0);
        assert_eq!(lod_level_for_bpp(1.0), 0);
        assert_eq!(lod_level_for_bpp(2.0), 1);
        assert_eq!(lod_level_for_bpp(4.0), 2);
        assert_eq!(lod_level_for_bpp(16.0), 4);
        assert_eq!(lod_level_for_bpp(128.0), 5);
    }

    #[test]
    fn negative_world_coords_map_to_far_tile() {
        let (k, idx) = block_to_far_tile(0, -1, -1);
        assert_eq!(
            k,
            FarTileKey {
                level: 0,
                tx: -1,
                tz: -1
            }
        );
        assert_eq!(idx, 255);

        let (k2, idx2) = block_to_far_tile(2, -1, 0);
        assert_eq!(
            k2,
            FarTileKey {
                level: 2,
                tx: -1,
                tz: 0
            }
        );
        assert_eq!(idx2, 15);
    }

    #[test]
    fn collect_missing_prefers_center_over_top_row() {
        let cache = FarTerrainCache::new(64);
        let store = MapStore::new();
        let now = Instant::now();
        // Simulate a 60 × 34 tile viewport at 0.063x zoom.
        let picked = cache.collect_missing_center_first(
            &store,
            TileSearchBounds {
                level: 4,
                min_tx: -30,
                max_tx: 29,
                min_tz: -17,
                max_tz: 16,
                center_tx: 0,
                center_tz: 0,
            },
            now,
            9,
        );
        assert_eq!(picked.len(), 9);
        assert_eq!(
            picked[0],
            FarTileKey {
                level: 4,
                tx: 0,
                tz: 0
            }
        );
        for key in &picked {
            assert!(
                key.tx.abs() <= 1 && key.tz.abs() <= 1,
                "unexpected far tile {key:?}"
            );
        }
    }

    #[test]
    fn sample_bilinear_blends_without_black_halo() {
        let mut cache = FarTerrainCache::new(64);
        let mut pixels = [[0u8; 4]; TILE_CELLS];
        // Level 0, cell (0,0) red opaque, cell (1,0) blue opaque, rest transparent.
        pixels[0] = [255, 0, 0, 255];
        pixels[1] = [0, 0, 255, 255];
        cache.insert(
            FarTileKey {
                level: 0,
                tx: 0,
                tz: 0,
            },
            FarTile { pixels, serial: 0 },
        );
        let mut last = None;
        // Exact midpoint between cell (0,0) center (0.5,0.5) and (1,0) center (1.5,0.5).
        let mid = cache.sample_bilinear(1.0, 0.5, 0, &mut last).unwrap();
        assert!(
            (mid[0] - 127.5).abs() < 1.0 && (mid[2] - 127.5).abs() < 1.0,
            "{mid:?}"
        );
        assert!((mid[3] - 1.0).abs() < 1e-4, "{mid:?}");
        // Border next to transparent cells: alpha fades, RGB stays pure red (no black halo).
        let edge = cache.sample_bilinear(0.5, 0.0, 0, &mut last).unwrap();
        assert!(
            edge[0] > 254.0 && edge[1] < 1.0 && edge[2] < 1.0,
            "{edge:?}"
        );
        assert!(edge[3] > 0.45 && edge[3] < 0.55, "{edge:?}");
    }
}
