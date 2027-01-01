//! Pre-shaded 16×16 block tiles: block colour resolution, biome tinting, shading, fluid overlays,
//! slime chunks and light overlay are baked once per tile and configuration, so composing a view
//! is a cheap texel lookup instead of palette lookups and extra region walks per pixel.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use mod_api::{ClientHost, LevelRef};

use super::compose::ComposeOptions;
use super::palette::{PaletteCache, StateColor};
use crate::model::coords::{self, RegionKey};
use crate::model::shading::{ShadeSettings, SlopeDeltas, combined_factor, light_factor};
use crate::model::slime::is_slime_chunk;
use crate::model::tile::{
    OVERLAY_ICE, OVERLAY_LAVA, OVERLAY_NONE, OVERLAY_POWDER_SNOW, OVERLAY_STAINED_GLASS,
    OVERLAY_TINTED_GLASS, OVERLAY_WATER, OverlayLayer, TILE_CELLS,
};
use crate::store::MapStore;

const WATER_FALLBACK: [f32; 3] = [177.0, 177.0, 177.0];
const LAVA_RGB: [u8; 3] = [207, 92, 20];
const SNOW_RGB: [u8; 3] = [230, 240, 250];
const SLIME_RGB: [u8; 3] = [82, 241, 64];

/// Everything that determines the baked pixels. When it changes the cache is cleared.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BakeConfig {
    palette_version: u64,
    vanilla_colors: bool,
    biome_colors_in_vanilla: bool,
    shade: ShadeSettings,
    cave: Option<(i32, i32, bool, i32)>,
    slime_chunks: bool,
    slime_seed: Option<i64>,
    light_mode: u8,
    light_min: u8,
    light_max: u8,
    light_color: [u8; 3],
    need_tint: bool,
}

impl BakeConfig {
    pub fn from_options(opts: &ComposeOptions, palette_version: u64) -> Self {
        let mut shade = opts.shade;
        if !shade.light_shading {
            shade.brightness = 1.0;
        }
        Self {
            palette_version,
            vanilla_colors: opts.vanilla_colors,
            biome_colors_in_vanilla: opts.biome_colors_in_vanilla,
            shade,
            cave: opts
                .cave
                .map(|c| (c.bottom, c.top, c.full, c.logical_height)),
            slime_chunks: opts.slime_chunks,
            slime_seed: opts.slime_seed,
            light_mode: opts.light_mode,
            light_min: opts.light_min,
            light_max: opts.light_max,
            light_color: opts.light_color,
            need_tint: !opts.vanilla_colors || opts.biome_colors_in_vanilla,
        }
    }
}

/// A chunk tile's final RGBA texels (alpha 0 marks an unknown/missing cell).
pub struct BakedTile {
    pub pixels: [[u8; 4]; TILE_CELLS],
}

struct Entry {
    versions: TileVersions,
    serial: u64,
    live: bool,
    tile: Arc<BakedTile>,
}

/// In-memory region revisions a baked tile depends on: its own region, north/west/north-west
/// neighbours for slopes, and east/south neighbours for biome-border blending.
#[derive(Clone, Copy, PartialEq, Eq)]
struct TileVersions {
    own: u64,
    north: u64,
    west: u64,
    northwest: u64,
    east: u64,
    south: u64,
}

fn neighbour_region_version(store: &MapStore, layer: i32, cx: i32, cz: i32) -> u64 {
    let key = RegionKey::new(
        layer,
        coords::region_of_chunk(cx),
        coords::region_of_chunk(cz),
    );
    store
        .region(&key)
        .map(|region| region.version())
        .unwrap_or(0)
}

/// Bounded cache of baked tiles, keyed by `(region, chunk slot)` and invalidated per region
/// revision.
pub struct BakedCache {
    max_tiles: usize,
    config: Option<BakeConfig>,
    tiles: HashMap<(RegionKey, u16), Entry>,
    order: VecDeque<((RegionKey, u16), u64)>,
    serial: u64,
    pub bakes: u64,
}

impl BakedCache {
    pub fn new(max_tiles: usize) -> Self {
        Self {
            max_tiles,
            config: None,
            tiles: HashMap::new(),
            order: VecDeque::new(),
            serial: 0,
            bakes: 0,
        }
    }

    pub fn clear(&mut self) {
        self.tiles.clear();
        self.order.clear();
        self.config = None;
    }

    pub fn ensure_config(&mut self, config: BakeConfig) {
        if self.config != Some(config) {
            self.tiles.clear();
            self.order.clear();
            self.config = Some(config);
        }
    }

    pub fn get_or_bake(
        &mut self,
        host: &dyn ClientHost,
        store: &MapStore,
        palette: &mut PaletteCache,
        live_level: Option<LevelRef>,
        key: RegionKey,
        slot: u16,
    ) -> Option<Arc<BakedTile>> {
        let map_key = (key, slot);
        let config = self.config?;
        let region = store.region(&key)?;
        region.tile(slot)?;
        let (lx, lz) = coords::slot_local(slot);
        let cx = key.x * coords::REGION_CHUNKS + lx;
        let cz = key.z * coords::REGION_CHUNKS + lz;
        let border_n = lz == 0;
        let border_w = lx == 0;
        let border_e = lx == coords::REGION_CHUNKS - 1;
        let border_s = lz == coords::REGION_CHUNKS - 1;
        let versions = TileVersions {
            own: region.version(),
            north: if border_n && (config.shade.terrain_slopes > 0 || config.need_tint) {
                neighbour_region_version(store, key.layer, cx, cz - 1)
            } else {
                0
            },
            west: if border_w && (config.shade.terrain_slopes > 0 || config.need_tint) {
                neighbour_region_version(store, key.layer, cx - 1, cz)
            } else {
                0
            },
            northwest: if (border_w || border_n) && config.shade.terrain_slopes > 0 {
                neighbour_region_version(store, key.layer, cx - 1, cz - 1)
            } else {
                0
            },
            east: if border_e && config.need_tint {
                neighbour_region_version(store, key.layer, cx + 1, cz)
            } else {
                0
            },
            south: if border_s && config.need_tint {
                neighbour_region_version(store, key.layer, cx, cz + 1)
            } else {
                0
            },
        };
        let mut live_checked = None;
        if let Some(entry) = self.tiles.get_mut(&map_key)
            && entry.versions == versions
        {
            let can_upgrade = if !entry.live {
                let is_live = live_level.is_some_and(|level| host.chunk(level, [cx, cz]).is_some());
                live_checked = Some(is_live);
                is_live
            } else {
                false
            };
            if !can_upgrade {
                self.serial += 1;
                let serial = self.serial;
                entry.serial = serial;
                let tile = entry.tile.clone();
                self.order.push_back((map_key, serial));
                if self.order.len() > self.tiles.len().saturating_mul(2) + 64 {
                    let tiles = &self.tiles;
                    self.order.retain(|(old_key, old_serial)| {
                        tiles.get(old_key).map(|e| e.serial) == Some(*old_serial)
                    });
                }
                return Some(tile);
            }
        }
        let allow_live = live_checked.unwrap_or_else(|| {
            live_level.is_some_and(|level| host.chunk(level, [cx, cz]).is_some())
        });
        let baked = Arc::new(bake_tile(
            host, store, palette, &config, key, slot, allow_live,
        ));
        self.bakes += 1;
        self.serial += 1;
        let serial = self.serial;
        self.tiles.insert(
            map_key,
            Entry {
                versions,
                serial,
                live: allow_live,
                tile: baked.clone(),
            },
        );
        self.order.push_back((map_key, serial));
        while self.tiles.len() > self.max_tiles.max(64) {
            let Some((old_key, old_serial)) = self.order.pop_front() else {
                break;
            };
            if self.tiles.get(&old_key).map(|e| e.serial) == Some(old_serial) {
                self.tiles.remove(&old_key);
            }
        }
        if self.order.len() > self.tiles.len().saturating_mul(2) + 64 {
            let tiles = &self.tiles;
            self.order.retain(|(old_key, old_serial)| {
                tiles.get(old_key).map(|e| e.serial) == Some(*old_serial)
            });
        }
        Some(baked)
    }
}

impl Default for BakedCache {
    fn default() -> Self {
        Self::new(4096)
    }
}

fn chunk_tile(store: &MapStore, layer: i32, cx: i32, cz: i32) -> Option<&crate::model::tile::Tile> {
    let key = RegionKey::new(
        layer,
        coords::region_of_chunk(cx),
        coords::region_of_chunk(cz),
    );
    let slot = coords::chunk_slot(coords::local_chunk(cx), coords::local_chunk(cz));
    store.region(&key)?.tile(slot)
}

fn chunk_tile_with_region(
    store: &MapStore,
    layer: i32,
    cx: i32,
    cz: i32,
) -> Option<(&crate::model::region::RegionData, &crate::model::tile::Tile)> {
    let key = RegionKey::new(
        layer,
        coords::region_of_chunk(cx),
        coords::region_of_chunk(cz),
    );
    let slot = coords::chunk_slot(coords::local_chunk(cx), coords::local_chunk(cz));
    let reg = store.region(&key)?;
    Some((reg, reg.tile(slot)?))
}

#[allow(clippy::too_many_arguments)]
fn water_rgb(
    host: &dyn ClientHost,
    palette: &mut PaletteCache,
    water_base: StateColor,
    biome: &str,
    pos: [i32; 3],
    need_tint: bool,
    same_biome: bool,
    allow_live: bool,
) -> [f32; 4] {
    let mut rgb = if water_base.rgba == StateColor::MISSING.rgba {
        [
            WATER_FALLBACK[0],
            WATER_FALLBACK[1],
            WATER_FALLBACK[2],
            180.0,
        ]
    } else {
        [
            water_base.rgba[0] as f32,
            water_base.rgba[1] as f32,
            water_base.rgba[2] as f32,
            water_base.rgba[3] as f32,
        ]
    };
    if need_tint {
        let tint_index = water_base.tint_index.max(0);
        let tint = if same_biome {
            palette.tint(host, "minecraft:water", biome, tint_index, pos, allow_live)
        } else {
            palette.tint_uncached(host, "minecraft:water", biome, tint_index, pos, allow_live)
        }
        .or(Some(0x3F76E4));
        if let Some(tint) = tint {
            rgb[0] *= ((tint >> 16) & 0xFF) as f32 / 255.0;
            rgb[1] *= ((tint >> 8) & 0xFF) as f32 / 255.0;
            rgb[2] *= (tint & 0xFF) as f32 / 255.0;
        }
    }
    if rgb[3] <= 1.0 {
        rgb[3] = 180.0;
    }
    rgb[3] /= 255.0;
    rgb
}

fn surface_light_multiplier(
    light_shading: bool,
    brightness: f32,
    sky_light: u8,
    block_light: u8,
    legacy_light: u8,
) -> f32 {
    if !light_shading {
        return 1.0;
    }
    if sky_light == 0 && block_light == 0 && legacy_light > 0 {
        // Legacy v3 tiles do not store split sky/block light.
        return light_factor(legacy_light).max(brightness);
    }
    let sky_contrib = (sky_light.min(15) as f32 / 15.0) * brightness;
    light_factor(block_light)
        .max(sky_contrib)
        .max(0.375 * brightness)
}

fn water_overlay_dim(
    cfg: &BakeConfig,
    legible: bool,
    depth: f32,
    ov_block_light: u8,
    cave_light: u8,
) -> f32 {
    let depth_att = (9.0 + (15.0 - depth.max(1.0)).max(0.0)) / 24.0;
    if !cfg.shade.light_shading {
        return depth_att;
    }
    let surface_light = if cfg.cave.is_some() {
        if legible {
            1.0
        } else {
            light_factor(cave_light).max(cfg.shade.brightness)
        }
    } else {
        cfg.shade.brightness.max(light_factor(ov_block_light))
    };
    (depth_att * surface_light).max(light_factor(ov_block_light) * 0.85)
}

fn translucent_overlay_dim(cfg: &BakeConfig, legible: bool, ov_light: u8) -> f32 {
    if !cfg.shade.light_shading || legible {
        return 1.0;
    }
    let surface_sun = if cfg.cave.is_some() {
        ov_light.min(15) as f32
    } else {
        cfg.shade.brightness * 15.0
    };
    ((9.0 + surface_sun.max(ov_light.min(15) as f32)) / 24.0).max(cfg.shade.brightness)
}

fn apply_biome_tint(red: &mut f32, green: &mut f32, blue: &mut f32, tint: u32, vanilla: bool) {
    let tr = ((tint >> 16) & 0xFF) as f32;
    let tg = ((tint >> 8) & 0xFF) as f32;
    let tb = (tint & 0xFF) as f32;
    if vanilla {
        let scale = (red.max(*green).max(*blue) / 255.0).clamp(0.55, 1.0);
        *red = tr * scale;
        *green = tg * scale;
        *blue = tb * scale;
    } else {
        *red *= tr / 255.0;
        *green *= tg / 255.0;
        *blue *= tb / 255.0;
    }
}

fn blend(r: &mut f32, g: &mut f32, b: &mut f32, color: [u8; 3], amount: f32) {
    *r = *r * (1.0 - amount) + color[0] as f32 * amount;
    *g = *g * (1.0 - amount) + color[1] as f32 * amount;
    *b = *b * (1.0 - amount) + color[2] as f32 * amount;
}

fn bake_tile(
    host: &dyn ClientHost,
    store: &MapStore,
    palette: &mut PaletteCache,
    cfg: &BakeConfig,
    key: RegionKey,
    slot: u16,
    allow_live: bool,
) -> BakedTile {
    let mut out = [[0u8; 4]; TILE_CELLS];
    let Some(region) = store.region(&key) else {
        return BakedTile { pixels: out };
    };
    let Some(tile) = region.tile(slot) else {
        return BakedTile { pixels: out };
    };
    let (lx, lz) = coords::slot_local(slot);
    let cx = key.x * coords::REGION_CHUNKS + lx;
    let cz = key.z * coords::REGION_CHUNKS + lz;

    // Prewarm only uncached block states used by this tile in one batched call.
    {
        let block_palette = region.block_palette();
        let mut names: Vec<&str> = Vec::new();
        let mut overlay_names: Vec<&str> = Vec::new();
        for cell in &tile.cells {
            if !cell.unknown()
                && let Some(name) = block_palette.get(cell.state as usize)
                && !palette.is_resolved(name.as_str(), cfg.vanilla_colors, cfg.need_tint)
            {
                names.push(name.as_str());
            }
        }
        for layers in tile.extra_overlays.values() {
            for layer in layers {
                if matches!(
                    layer.kind,
                    OVERLAY_ICE | OVERLAY_STAINED_GLASS | OVERLAY_TINTED_GLASS
                ) && let Some(name) = block_palette.get(layer.state as usize)
                    && !palette.is_resolved(name.as_str(), cfg.vanilla_colors, false)
                {
                    overlay_names.push(name.as_str());
                }
            }
        }
        if !palette.is_resolved("minecraft:water", cfg.vanilla_colors, cfg.need_tint) {
            names.push("minecraft:water");
        }
        if !palette.is_resolved("minecraft:lava", cfg.vanilla_colors, false) {
            overlay_names.push("minecraft:lava");
        }
        if !names.is_empty() {
            palette.prewarm_states(host, &names, cfg.vanilla_colors, cfg.need_tint);
        }
        if !overlay_names.is_empty() {
            palette.prewarm_states(host, &overlay_names, cfg.vanilla_colors, false);
        }
    }

    // Resolve fluid base colours once per tile instead of per pixel.
    let water_base = palette.resolve(host, "minecraft:water", cfg.vanilla_colors, cfg.need_tint);
    let lava_base = palette.resolve(host, "minecraft:lava", cfg.vanilla_colors, false);
    let lava_rgb = if lava_base.rgba == StateColor::MISSING.rgba {
        [LAVA_RGB[0] as f32, LAVA_RGB[1] as f32, LAVA_RGB[2] as f32]
    } else {
        [
            lava_base.rgba[0] as f32,
            lava_base.rgba[1] as f32,
            lava_base.rgba[2] as f32,
        ]
    };

    let slopes = cfg.shade.terrain_slopes > 0;
    let north_pair = chunk_tile_with_region(store, key.layer, cx, cz - 1);
    let west_pair = chunk_tile_with_region(store, key.layer, cx - 1, cz);
    let east_pair = if cfg.need_tint {
        chunk_tile_with_region(store, key.layer, cx + 1, cz)
    } else {
        None
    };
    let south_pair = if cfg.need_tint {
        chunk_tile_with_region(store, key.layer, cx, cz + 1)
    } else {
        None
    };
    let north = north_pair.map(|(_, t)| t);
    let west = west_pair.map(|(_, t)| t);
    let north_west = if slopes {
        chunk_tile(store, key.layer, cx - 1, cz - 1)
    } else {
        None
    };

    let same_biome_neighbor =
        |pair: Option<(&crate::model::region::RegionData, &crate::model::tile::Tile)>,
         nx: usize,
         nz: usize,
         biome: &str|
         -> bool {
            let Some((nreg, ntile)) = pair else {
                return true;
            };
            let nc = ntile.get(nx, nz);
            if nc.unknown() {
                return true;
            }
            nreg.biome_palette()
                .get(nc.biome as usize)
                .map(String::as_str)
                == Some(biome)
        };
    let is_slime = cfg.slime_chunks
        && cfg
            .slime_seed
            .is_some_and(|seed| is_slime_chunk(seed, cx, cz));

    for z in 0..16usize {
        for x in 0..16usize {
            let cell = tile.get(x, z);
            if cell.unknown() {
                continue;
            }
            let Some(name) = region
                .block_palette()
                .get(cell.state as usize)
                .map(String::as_str)
            else {
                continue;
            };
            let biome = region
                .biome_palette()
                .get(cell.biome as usize)
                .map(String::as_str)
                .unwrap_or("");
            let cell_idx = z * 16 + x;
            let extra = tile.get_extra_overlays(cell_idx);
            let has_overlay = cell.overlay != OVERLAY_NONE || extra.is_some();
            let color = palette.resolve(host, name, cfg.vanilla_colors, cfg.need_tint);
            if color.rgba[3] == 0 && !has_overlay {
                continue;
            }
            let bx = cx * 16 + x as i32;
            let bz = cz * 16 + z as i32;
            let pos = [bx, cell.height as i32, bz];
            let same_biome = if cfg.need_tint {
                let same_local =
                    |nc: crate::model::tile::Cell| nc.unknown() || nc.biome == cell.biome;
                let same_w = if x > 0 {
                    same_local(tile.get(x - 1, z))
                } else {
                    same_biome_neighbor(west_pair, 15, z, biome)
                };
                let same_e = if x < 15 {
                    same_local(tile.get(x + 1, z))
                } else {
                    same_biome_neighbor(east_pair, 0, z, biome)
                };
                let same_n = if z > 0 {
                    same_local(tile.get(x, z - 1))
                } else {
                    same_biome_neighbor(north_pair, x, 15, biome)
                };
                let same_s = if z < 15 {
                    same_local(tile.get(x, z + 1))
                } else {
                    same_biome_neighbor(south_pair, x, 0, biome)
                };
                same_w && same_e && same_n && same_s
            } else {
                true
            };
            let tint = if cfg.need_tint && color.tint_index >= 0 {
                if same_biome {
                    palette.tint(host, name, biome, color.tint_index, pos, allow_live)
                } else {
                    palette.tint_uncached(host, name, biome, color.tint_index, pos, allow_live)
                }
            } else {
                None
            };

            let mut red = color.rgba[0] as f32;
            let mut green = color.rgba[1] as f32;
            let mut blue = color.rgba[2] as f32;
            if let Some(tint) = tint {
                apply_biome_tint(&mut red, &mut green, &mut blue, tint, cfg.vanilla_colors);
            }
            let glowing = cell.glowing();
            if glowing {
                let luma = 0.299 * red + 0.587 * green + 0.114 * blue;
                if luma > 0.0 && luma < 155.0 {
                    let boost = 155.0 / luma;
                    red = (red * boost).min(255.0);
                    green = (green * boost).min(255.0);
                    blue = (blue * boost).min(255.0);
                }
            }

            let mut deltas = SlopeDeltas::default();
            if slopes {
                let north_cell = if z > 0 {
                    Some(tile.get(x, z - 1))
                } else {
                    north.map(|t| t.get(x, 15))
                };
                if let Some(north_cell) = north_cell.filter(|c| !c.unknown()) {
                    deltas.vertical = cell.height as i32 - north_cell.height as i32;
                    let diag_cell = match (x, z) {
                        (0, 0) => north_west.map(|t| t.get(15, 15)),
                        (_, 0) => north.map(|t| t.get(x - 1, 15)),
                        (0, _) => west.map(|t| t.get(15, z - 1)),
                        _ => Some(tile.get(x - 1, z - 1)),
                    };
                    if let Some(diag_cell) = diag_cell.filter(|c| !c.unknown()) {
                        deltas.diagonal = cell.height as i32 - diag_cell.height as i32;
                    }
                }
            }
            let light_value = if glowing { 15 } else { cell.light };
            let cave = cfg.cave.or_else(|| {
                if cell.cave() {
                    Some((-64, 320, true, 384))
                } else {
                    None
                }
            });
            // Compute slope + cave/surface depth shading without light first so surface blocks,
            // cave floors, water bathymetry and overlays share one consistent lighting pass.
            let mut unlit = cfg.shade;
            unlit.light_shading = false;
            let factor = combined_factor(
                &unlit,
                light_value,
                cell.height as i32,
                deltas,
                glowing,
                cave,
            );
            red = (red * factor[0]).clamp(0.0, 255.0);
            green = (green * factor[1]).clamp(0.0, 255.0);
            blue = (blue * factor[2]).clamp(0.0, 255.0);

            if !has_overlay && cfg.shade.light_shading && !glowing {
                let lm = if cave.is_some() {
                    if cfg.shade.legible_caves {
                        1.0
                    } else if light_value == 0 {
                        cfg.shade.brightness
                    } else {
                        light_factor(light_value).max(cfg.shade.brightness)
                    }
                } else {
                    surface_light_multiplier(
                        true,
                        cfg.shade.brightness,
                        cell.sky_light,
                        cell.block_light,
                        cell.light,
                    )
                };
                red *= lm;
                green *= lm;
                blue *= lm;
            }

            let mut alpha = color.rgba[3] as f32 / 255.0;
            if let Some(layers) = extra {
                // Multi-layer `.wfd` v4 overlay stack (ice, stained glass, waterlogged, etc.).
                let legible = cfg.shade.legible_caves && cfg.cave.is_some();
                let layer_dim = |layer: &OverlayLayer| -> f32 {
                    match layer.kind {
                        OVERLAY_WATER => water_overlay_dim(
                            cfg,
                            legible,
                            layer.depth.max(1) as f32,
                            layer.light,
                            cell.light,
                        ),
                        OVERLAY_LAVA => 1.0,
                        OVERLAY_POWDER_SNOW
                        | OVERLAY_ICE
                        | OVERLAY_STAINED_GLASS
                        | OVERLAY_TINTED_GLASS => {
                            translucent_overlay_dim(cfg, legible, layer.light)
                        }
                        _ => 1.0,
                    }
                };
                // Apply the light attenuation to the base once instead of once per layer.
                let stack_dim = layers.iter().map(&layer_dim).fold(1.0_f32, f32::min);
                if !glowing {
                    red *= stack_dim;
                    green *= stack_dim;
                    blue *= stack_dim;
                }
                for layer in layers {
                    let dim = layer_dim(layer);
                    let (ov, a) = match layer.kind {
                        OVERLAY_WATER => {
                            let base = water_rgb(
                                host,
                                palette,
                                water_base,
                                biome,
                                pos,
                                cfg.need_tint,
                                same_biome,
                                allow_live,
                            );
                            ([base[0], base[1], base[2]], base[3])
                        }
                        OVERLAY_LAVA => (lava_rgb, 1.0),
                        OVERLAY_POWDER_SNOW => (
                            [SNOW_RGB[0] as f32, SNOW_RGB[1] as f32, SNOW_RGB[2] as f32],
                            0.9,
                        ),
                        OVERLAY_ICE | OVERLAY_STAINED_GLASS | OVERLAY_TINTED_GLASS => {
                            let sname = region
                                .block_palette()
                                .get(layer.state as usize)
                                .map(String::as_str)
                                .unwrap_or("minecraft:ice");
                            let sc = palette.resolve(host, sname, cfg.vanilla_colors, false);
                            let default_a = match layer.kind {
                                OVERLAY_ICE => 0.80,
                                OVERLAY_TINTED_GLASS => 0.72,
                                _ => 0.55,
                            };
                            let a = if sc.rgba[3] > 0 && sc.rgba[3] < 255 {
                                sc.rgba[3] as f32 / 255.0
                            } else {
                                default_a
                            };
                            ([sc.rgba[0] as f32, sc.rgba[1] as f32, sc.rgba[2] as f32], a)
                        }
                        _ => continue,
                    };
                    let a = a.clamp(0.0, 1.0);
                    let ov_r = (ov[0] * factor[0] * dim).clamp(0.0, 255.0);
                    let ov_g = (ov[1] * factor[1] * dim).clamp(0.0, 255.0);
                    let ov_b = (ov[2] * factor[2] * dim).clamp(0.0, 255.0);
                    red = red * (1.0 - a) + ov_r * a;
                    green = green * (1.0 - a) + ov_g * a;
                    blue = blue * (1.0 - a) + ov_b * a;
                    alpha = alpha.max(a);
                }
            } else if has_overlay {
                let depth = cell.depth.max(1) as f32;
                let legible = cfg.shade.legible_caves && cfg.cave.is_some();
                let overlay_light = if cfg.cave.is_some() {
                    cell.light
                } else {
                    cell.block_light
                };
                let (ov, a, dim) = match cell.overlay {
                    OVERLAY_WATER => {
                        let base = water_rgb(
                            host,
                            palette,
                            water_base,
                            biome,
                            pos,
                            cfg.need_tint,
                            same_biome,
                            allow_live,
                        );
                        let ob =
                            water_overlay_dim(cfg, legible, depth, cell.block_light, cell.light);
                        ([base[0], base[1], base[2]], base[3], ob)
                    }
                    OVERLAY_LAVA => (lava_rgb, 1.0, 1.0),
                    OVERLAY_POWDER_SNOW => {
                        let ob = translucent_overlay_dim(cfg, legible, overlay_light);
                        (
                            [SNOW_RGB[0] as f32, SNOW_RGB[1] as f32, SNOW_RGB[2] as f32],
                            0.9,
                            ob,
                        )
                    }
                    OVERLAY_ICE => (
                        [140.0, 178.0, 255.0],
                        0.80,
                        translucent_overlay_dim(cfg, legible, overlay_light),
                    ),
                    OVERLAY_TINTED_GLASS => (
                        [44.0, 38.0, 48.0],
                        0.72,
                        translucent_overlay_dim(cfg, legible, overlay_light),
                    ),
                    OVERLAY_STAINED_GLASS => (
                        [210.0, 210.0, 210.0],
                        0.55,
                        translucent_overlay_dim(cfg, legible, overlay_light),
                    ),
                    _ => {
                        let base = water_rgb(
                            host,
                            palette,
                            water_base,
                            biome,
                            pos,
                            cfg.need_tint,
                            same_biome,
                            allow_live,
                        );
                        ([base[0], base[1], base[2]], base[3], 1.0)
                    }
                };
                let a = a.clamp(0.0, 1.0);
                // Glowing floor blocks stay bright beneath translucent overlays.
                let base_dim = if glowing { 1.0 } else { dim };
                let ov_r = (ov[0] * factor[0] * dim).clamp(0.0, 255.0);
                let ov_g = (ov[1] * factor[1] * dim).clamp(0.0, 255.0);
                let ov_b = (ov[2] * factor[2] * dim).clamp(0.0, 255.0);
                red = red * base_dim * (1.0 - a) + ov_r * a;
                green = green * base_dim * (1.0 - a) + ov_g * a;
                blue = blue * base_dim * (1.0 - a) + ov_b * a;
                alpha = alpha.max(a);
            }

            if is_slime {
                blend(&mut red, &mut green, &mut blue, SLIME_RGB, 0.5);
            }
            let overlay_light = match cfg.light_mode {
                1 => cell.block_light,
                2 => cell.sky_light,
                3 => cell.light,
                _ => 255,
            };
            if cfg.light_mode != 0
                && overlay_light >= cfg.light_min
                && overlay_light <= cfg.light_max
            {
                blend(&mut red, &mut green, &mut blue, cfg.light_color, 0.55);
            }
            out[z * 16 + x] = [
                red.round().clamp(0.0, 255.0) as u8,
                green.round().clamp(0.0, 255.0) as u8,
                blue.round().clamp(0.0, 255.0) as u8,
                (alpha.clamp(0.0, 1.0) * 255.0).round() as u8,
            ];
        }
    }
    BakedTile { pixels: out }
}

/// Sample a baked pixel by tile cell index (`z * 16 + x`) as f32 RGBA (`None` for missing/transparent).
#[cfg(any(not(target_arch = "wasm32"), test))]
pub fn baked_pixel_index(tile: &BakedTile, index: usize) -> Option<[f32; 4]> {
    let px = tile.pixels[index];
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_tracks_relevant_options() {
        let mut opts = ComposeOptions::new(64, 64);
        let a = BakeConfig::from_options(&opts, 1);
        let b = BakeConfig::from_options(&opts, 1);
        assert_eq!(a, b);
        opts.bpp = 2.0;
        opts.rotation_deg = 45.0;
        opts.opacity = 0.5;
        assert_eq!(a, BakeConfig::from_options(&opts, 1));
        opts.vanilla_colors = true;
        assert_ne!(a, BakeConfig::from_options(&opts, 1));
        assert_ne!(a, BakeConfig::from_options(&ComposeOptions::new(64, 64), 2));

        // When light_shading is off, global brightness changes must not invalidate BakeConfig.
        let mut unlit_day = ComposeOptions::new(64, 64);
        unlit_day.shade.light_shading = false;
        unlit_day.shade.brightness = 1.0;
        let mut unlit_night = unlit_day.clone();
        unlit_night.shade.brightness = 0.375;
        assert_eq!(
            BakeConfig::from_options(&unlit_day, 1),
            BakeConfig::from_options(&unlit_night, 1)
        );
    }

    #[test]
    fn surface_light_and_water_bathymetry_and_biome_tint() {
        // Day sky light vs night sky light vs torch vs legacy v3.
        assert!((surface_light_multiplier(true, 1.0, 15, 0, 0) - 1.0).abs() < 1e-4);
        assert!(surface_light_multiplier(true, 0.375, 15, 0, 0) < 0.45);
        assert!(surface_light_multiplier(true, 0.375, 0, 14, 0) > 0.85);
        assert!((surface_light_multiplier(true, 0.375, 0, 0, 15) - 1.0).abs() < 1e-4);
        assert!((surface_light_multiplier(false, 0.2, 0, 0, 0) - 1.0).abs() < 1e-4);

        // Daytime water bathymetry monotonically darkens with depth.
        let opts = ComposeOptions::new(64, 64);
        let cfg = BakeConfig::from_options(&opts, 1);
        let shallow = water_overlay_dim(&cfg, false, 1.0, 0, 0);
        let mid = water_overlay_dim(&cfg, false, 6.0, 0, 0);
        let deep = water_overlay_dim(&cfg, false, 14.0, 0, 0);
        assert!(shallow > mid && mid > deep, "{shallow} > {mid} > {deep}");

        // Vanilla+biome replaces RGB scaled by luminance instead of double-multiplying.
        let (mut vr, mut vg, mut vb) = (200.0f32, 200.0, 200.0);
        apply_biome_tint(&mut vr, &mut vg, &mut vb, 0x00FF_0000, true);
        let (mut tr, mut tg, mut tb) = (200.0f32, 200.0, 200.0);
        apply_biome_tint(&mut tr, &mut tg, &mut tb, 0x00FF_0000, false);
        assert!((vr - tr).abs() < 1.0 && vg < 1.0 && vb < 1.0);
    }
}
