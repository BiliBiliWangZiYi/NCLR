//! Per block-state colour resolution: averaged top-face texture colours (with biome tints), the
//! vanilla map-colour fallback mode, and per-version invalidation on resource reloads.

use mod_api::HostBlockStates;
use std::collections::HashMap;

use mod_api::{BlockState, ClientHost, SpriteRef};

/// Resolved paint of one block state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StateColor {
    /// Averaged RGBA of the state's top face (or particle sprite).
    pub rgba: [u8; 4],
    /// Tint index for `ClientHost::block_tint_color`, -1 for untinted.
    pub tint_index: i32,
    /// The face is drawn translucent (water/ice/glass-like).
    pub translucent: bool,
}

impl StateColor {
    pub const MISSING: StateColor = StateColor {
        rgba: [255, 0, 255, 255],
        tint_index: -1,
        translucent: false,
    };
}

#[inline]
fn mode_index(vanilla: bool, need_tint: bool) -> usize {
    ((vanilla as usize) << 1) | (need_tint as usize)
}

pub struct PaletteCache {
    version: u64,
    /// Per `(vanilla, need_tint)` mode map so hot-path lookups borrow `&str` with zero allocation.
    resolved: [HashMap<String, StateColor>; 4],
    blocks: HashMap<String, Option<BlockState>>,
    sprites: HashMap<(u32, u32), Option<[u8; 4]>>,
    /// Biome tint colours: state name -> biome id -> tint.
    tints: HashMap<String, HashMap<String, Option<u32>>>,
    /// Vanilla map palette decoded per MapColor id.
    vanilla_ids: HashMap<u8, Option<[u8; 4]>>,
}

fn vanilla_alpha_for(name: &str) -> u8 {
    let base = name.split('[').next().unwrap_or(name);
    if base == "minecraft:water" || base == "minecraft:lava" {
        191
    } else if base == "minecraft:ice" || base == "minecraft:frosted_ice" {
        216
    } else {
        255
    }
}

/// Deterministic vanilla biome tint fallback used when a chunk is unloaded or from another
/// dimension, so `tints` is never poisoned and biome borders avoid grey untinted seams.
fn fallback_biome_tint(name: &str, biome: &str) -> Option<u32> {
    let base = name.split('[').next().unwrap_or(name);
    if base == "minecraft:water" || base.contains("water") {
        return Some(match biome {
            "minecraft:warm_ocean" => 0x43D5EE,
            "minecraft:lukewarm_ocean" | "minecraft:deep_lukewarm_ocean" => 0x45ADF2,
            "minecraft:cold_ocean" | "minecraft:deep_cold_ocean" => 0x3D57D6,
            "minecraft:frozen_ocean" | "minecraft:deep_frozen_ocean" | "minecraft:frozen_river" => {
                0x3938C9
            }
            "minecraft:swamp" => 0x617B64,
            "minecraft:mangrove_swamp" => 0x3A7A6A,
            "minecraft:cherry_grove" => 0x5DB7EF,
            "minecraft:pale_garden" => 0x76889D,
            "minecraft:badlands" | "minecraft:eroded_badlands" | "minecraft:wooded_badlands" => {
                0x90814D
            }
            _ => 0x3F76E4,
        });
    }
    let is_foliage = base.ends_with("_leaves") || base == "minecraft:vine";
    let grass = match biome {
        "minecraft:desert"
        | "minecraft:savanna"
        | "minecraft:savanna_plateau"
        | "minecraft:windswept_savanna"
        | "minecraft:the_nether"
        | "minecraft:nether_wastes"
        | "minecraft:crimson_forest"
        | "minecraft:warped_forest"
        | "minecraft:soul_sand_valley"
        | "minecraft:basalt_deltas" => 0xBFB755,
        "minecraft:badlands" | "minecraft:eroded_badlands" | "minecraft:wooded_badlands" => {
            0x90814D
        }
        "minecraft:swamp" | "minecraft:mangrove_swamp" => 0x6A7039,
        "minecraft:dark_forest" => 0x507A32,
        "minecraft:jungle" | "minecraft:sparse_jungle" | "minecraft:bamboo_jungle" => 0x59C93C,
        "minecraft:forest" | "minecraft:flower_forest" | "minecraft:birch_forest" => 0x79C05A,
        "minecraft:taiga" | "minecraft:old_growth_pine_taiga" | "minecraft:snowy_taiga" => 0x86B783,
        "minecraft:snowy_plains" | "minecraft:ice_spikes" | "minecraft:frozen_peaks" => 0x80B497,
        "minecraft:meadow" => 0x83BB6D,
        "minecraft:cherry_grove" => 0xB6DB61,
        "minecraft:pale_garden" => 0x778272,
        "minecraft:mushroom_fields" => 0x55C93F,
        _ => 0x91BD59,
    };
    if is_foliage {
        Some(match biome {
            "minecraft:forest" | "minecraft:flower_forest" => 0x59AE30,
            "minecraft:birch_forest" | "minecraft:old_growth_birch_forest" => 0x6BA941,
            "minecraft:jungle" | "minecraft:sparse_jungle" | "minecraft:bamboo_jungle" => 0x30BB0B,
            "minecraft:desert" | "minecraft:savanna" | "minecraft:savanna_plateau" => 0xAEA42A,
            "minecraft:badlands" | "minecraft:eroded_badlands" | "minecraft:wooded_badlands" => {
                0x9E814D
            }
            "minecraft:swamp" | "minecraft:mangrove_swamp" => 0x6A7039,
            "minecraft:taiga" | "minecraft:old_growth_pine_taiga" | "minecraft:snowy_taiga" => {
                0x68A464
            }
            "minecraft:cherry_grove" => 0xB6DB61,
            "minecraft:pale_garden" => 0x878D76,
            _ => 0x77AB2F,
        })
    } else {
        Some(grass)
    }
}

fn known_tinted_particle(name: &str) -> bool {
    let base = name.split('[').next().unwrap_or(name);
    matches!(
        base,
        "minecraft:grass_block"
            | "minecraft:short_grass"
            | "minecraft:tall_grass"
            | "minecraft:fern"
            | "minecraft:large_fern"
            | "minecraft:sugar_cane"
            | "minecraft:vine"
            | "minecraft:lily_pad"
            | "minecraft:water"
            | "minecraft:oak_leaves"
            | "minecraft:jungle_leaves"
            | "minecraft:acacia_leaves"
            | "minecraft:dark_oak_leaves"
            | "minecraft:mangrove_leaves"
            | "minecraft:spruce_leaves"
            | "minecraft:birch_leaves"
    )
}

impl PaletteCache {
    pub fn new() -> Self {
        Self {
            version: u64::MAX,
            resolved: std::array::from_fn(|_| HashMap::new()),
            blocks: HashMap::new(),
            sprites: HashMap::new(),
            tints: HashMap::new(),
            vanilla_ids: HashMap::new(),
        }
    }

    pub fn clear(&mut self) {
        for map in &mut self.resolved {
            map.clear();
        }
        self.blocks.clear();
        self.sprites.clear();
        self.tints.clear();
        self.vanilla_ids.clear();
    }

    #[inline]
    pub fn is_resolved(&self, name: &str, vanilla_mode: bool, need_tint_index: bool) -> bool {
        self.resolved[mode_index(vanilla_mode, need_tint_index)].contains_key(name)
    }

    /// Drop caches when the resource pack generation changed.
    pub fn ensure_version(&mut self, host: &dyn ClientHost) {
        let version = host.block_sprites_version();
        if version != self.version {
            self.clear();
            self.version = version;
        }
    }

    pub(crate) fn current_version(&self) -> u64 {
        self.version
    }

    pub fn block_state(&mut self, host: &dyn ClientHost, name: &str) -> Option<BlockState> {
        if let Some(found) = self.blocks.get(name) {
            return *found;
        }
        let state = host.block_state_id(name);
        self.blocks.insert(name.to_owned(), state);
        state
    }

    fn sprite_average(&mut self, host: &dyn ClientHost, sprite: &SpriteRef) -> Option<[u8; 4]> {
        let key = (sprite.array, sprite.layer);
        if let Some(found) = self.sprites.get(&key) {
            return *found;
        }
        let pixels = host.sprite_pixels(std::slice::from_ref(sprite));
        let color = match pixels {
            Ok(mut list) => list
                .pop()
                .flatten()
                .and_then(|rgba| average_sprite_rgba(&rgba)),
            Err(e) => {
                eprintln!("wayfinder: cannot read sprite pixels: {e}");
                None
            }
        };
        self.sprites.insert(key, color);
        color
    }

    fn vanilla_color(&mut self, host: &dyn ClientHost, map_id: u8) -> Option<[u8; 4]> {
        if map_id == 0 || map_id >= 64 {
            return None;
        }
        if let Some(found) = self.vanilla_ids.get(&map_id) {
            return *found;
        }
        // Shade 2 is MapColor.Brightness.HIGH (255/255 = unshaded base colour).
        let packed = (map_id << 2) | 2;
        let color = host.block_states().map_color_rgba(packed).and_then(|rgba| {
            if rgba[3] == 0 {
                None
            } else {
                Some([rgba[0], rgba[1], rgba[2], 255])
            }
        });
        self.vanilla_ids.insert(map_id, color);
        color
    }

    /// Choose the best face sprite for a block's top appearance (largest up face, else particle).
    fn choose_top_sprite(name: &str, bs: &mod_api::BlockSprites) -> (Option<SpriteRef>, i32, bool) {
        let up_side = &bs.sides[1]; // Direction::ALL order: down, up, north, south, west, east
        let area = |face: &&mod_api::FaceSprite| {
            let r = face.rect;
            (r[2] - r[0]).max(0.0) * (r[3] - r[1]).max(0.0)
        };
        let chosen = up_side
            .iter()
            .fold(None::<&mod_api::FaceSprite>, |best, face| match best {
                None => Some(face),
                Some(b) => {
                    let (ba, fa) = (area(&b), area(&face));
                    if fa > ba + 1e-6
                        || ((fa - ba).abs() <= 1e-6 && b.translucent && !face.translucent)
                    {
                        Some(face)
                    } else {
                        Some(b)
                    }
                }
            });
        if let Some(face) = chosen {
            (Some(face.sprite), face.tint_index, face.translucent)
        } else if let Some(particle) = bs.particle {
            let tint_index = if known_tinted_particle(name) { 0 } else { -1 };
            (Some(particle), tint_index, false)
        } else {
            (None, -1, false)
        }
    }

    /// Resolve a batch of block-state names in one `block_sprites` call and one `sprite_pixels`
    /// call (chunked at 2048 sprites), avoiding repeated full-atlas decompressions per block.
    pub fn prewarm_states(
        &mut self,
        host: &dyn ClientHost,
        names: &[&str],
        vanilla_mode: bool,
        need_tint_index: bool,
    ) {
        use std::collections::HashSet;
        let idx = mode_index(vanilla_mode, need_tint_index);
        let mut missing_names: Vec<String> = Vec::new();
        let mut seen_names: HashSet<&str> = HashSet::new();
        for &name in names {
            if !seen_names.insert(name) {
                continue;
            }
            if !self.resolved[idx].contains_key(name) {
                missing_names.push(name.to_owned());
            }
        }
        if missing_names.is_empty() {
            return;
        }
        let mut state_list: Vec<BlockState> = Vec::with_capacity(missing_names.len());
        let mut name_for_state: Vec<String> = Vec::with_capacity(missing_names.len());
        for name in missing_names {
            if let Some(state) = self.block_state(host, &name) {
                state_list.push(state);
                name_for_state.push(name);
            } else {
                self.resolved[idx].insert(name, StateColor::MISSING);
            }
        }
        if state_list.is_empty() {
            return;
        }
        let fetch_sprites = !vanilla_mode || need_tint_index;
        let sprites_per_state = if fetch_sprites {
            host.block_sprites(&state_list)
        } else {
            vec![None; state_list.len()]
        };
        let mut meta: Vec<(String, BlockState, Option<SpriteRef>, i32, bool)> =
            Vec::with_capacity(state_list.len());
        let mut sprites_to_fetch: Vec<SpriteRef> = Vec::new();
        let mut seen_sprites: HashSet<(u32, u32)> = HashSet::new();
        for ((name, state), bs_opt) in name_for_state
            .into_iter()
            .zip(state_list)
            .zip(sprites_per_state)
        {
            let (sprite, tint_index, translucent) = match bs_opt.as_ref() {
                Some(bs) => Self::choose_top_sprite(&name, bs),
                None => (None, -1, false),
            };
            if !vanilla_mode && let Some(s) = sprite {
                let sk = (s.array, s.layer);
                if !self.sprites.contains_key(&sk) && seen_sprites.insert(sk) {
                    sprites_to_fetch.push(s);
                }
            }
            meta.push((name, state, sprite, tint_index, translucent));
        }
        let mut failed_sprites: HashSet<(u32, u32)> = HashSet::new();
        fn fetch_sprite_batch(
            host: &dyn ClientHost,
            batch: &[SpriteRef],
            sprites: &mut HashMap<(u32, u32), Option<[u8; 4]>>,
            failed: &mut HashSet<(u32, u32)>,
        ) {
            if batch.is_empty() {
                return;
            }
            match host.sprite_pixels(batch) {
                Ok(pixels_list) => {
                    for (sprite, rgba_opt) in batch.iter().zip(pixels_list) {
                        let color = rgba_opt.and_then(|rgba| average_sprite_rgba(&rgba));
                        sprites.insert((sprite.array, sprite.layer), color);
                    }
                }
                Err(e) => {
                    if batch.len() > 1 {
                        let mid = batch.len() / 2;
                        fetch_sprite_batch(host, &batch[..mid], sprites, failed);
                        fetch_sprite_batch(host, &batch[mid..], sprites, failed);
                    } else {
                        eprintln!("wayfinder: cannot read sprite pixels: {e}");
                        failed.insert((batch[0].array, batch[0].layer));
                    }
                }
            }
        }
        for chunk in sprites_to_fetch.chunks(256) {
            fetch_sprite_batch(host, chunk, &mut self.sprites, &mut failed_sprites);
        }
        for (name, state, sprite, tint_index, translucent) in meta {
            let vanilla_fallback = host
                .block_states()
                .map_color(state)
                .and_then(|id| self.vanilla_color(host, id));
            let color = if vanilla_mode {
                let Some(mut rgba) = vanilla_fallback else {
                    self.resolved[idx].insert(
                        name,
                        StateColor {
                            rgba: [0, 0, 0, 0],
                            tint_index: -1,
                            translucent: true,
                        },
                    );
                    continue;
                };
                rgba[3] = vanilla_alpha_for(&name);
                StateColor {
                    rgba,
                    tint_index: if need_tint_index { tint_index } else { -1 },
                    translucent: rgba[3] < 255,
                }
            } else {
                let sprite_failed =
                    sprite.is_some_and(|s| failed_sprites.contains(&(s.array, s.layer)));
                let base =
                    sprite.and_then(|s| self.sprites.get(&(s.array, s.layer)).copied().flatten());
                match base {
                    Some(rgba) => StateColor {
                        rgba,
                        tint_index: if need_tint_index { tint_index } else { -1 },
                        translucent,
                    },
                    None => {
                        let fallback = StateColor {
                            rgba: vanilla_fallback.unwrap_or([255, 0, 255, 255]),
                            tint_index: if need_tint_index { tint_index } else { -1 },
                            translucent: false,
                        };
                        if sprite_failed {
                            continue;
                        }
                        fallback
                    }
                }
            };
            self.resolved[idx].insert(name, color);
        }
    }

    /// Resolve `name` (a canonical block-state string from the palette).
    /// Callers must call [`ensure_version`](Self::ensure_version) before a resolve batch.
    pub fn resolve(
        &mut self,
        host: &dyn ClientHost,
        name: &str,
        vanilla_mode: bool,
        need_tint_index: bool,
    ) -> StateColor {
        let idx = mode_index(vanilla_mode, need_tint_index);
        if let Some(found) = self.resolved[idx].get(name) {
            return *found;
        }
        let Some(state) = self.block_state(host, name) else {
            self.resolved[idx].insert(name.to_owned(), StateColor::MISSING);
            return StateColor::MISSING;
        };
        let vanilla_fallback = host
            .block_states()
            .map_color(state)
            .and_then(|id| self.vanilla_color(host, id));

        let (sprite, tint_index, translucent) = if !vanilla_mode || need_tint_index {
            let mut sprites = host.block_sprites(&[state]);
            match sprites.pop().flatten().as_ref() {
                Some(bs) => Self::choose_top_sprite(name, bs),
                None => (None, -1, false),
            }
        } else {
            (None, -1, false)
        };
        let base = if !vanilla_mode {
            sprite.and_then(|s| self.sprite_average(host, &s))
        } else {
            None
        };

        let color = if vanilla_mode {
            let Some(mut rgba) = vanilla_fallback else {
                let transparent = StateColor {
                    rgba: [0, 0, 0, 0],
                    tint_index: -1,
                    translucent: true,
                };
                self.resolved[idx].insert(name.to_owned(), transparent);
                return transparent;
            };
            let tint_index = if need_tint_index { tint_index } else { -1 };
            rgba[3] = vanilla_alpha_for(name);
            StateColor {
                rgba,
                tint_index,
                translucent: rgba[3] < 255,
            }
        } else {
            match base {
                Some(rgba) => StateColor {
                    rgba,
                    tint_index: if need_tint_index { tint_index } else { -1 },
                    translucent,
                },
                None => {
                    let rgba = vanilla_fallback.unwrap_or([255, 0, 255, 255]);
                    StateColor {
                        rgba,
                        tint_index: if need_tint_index { tint_index } else { -1 },
                        translucent: false,
                    }
                }
            }
        };
        self.resolved[idx].insert(name.to_owned(), color);
        color
    }

    /// Query the live biome-blended tint colour directly without storing it in the biome cache.
    pub fn tint_uncached(
        &mut self,
        host: &dyn ClientHost,
        name: &str,
        biome: &str,
        tint_index: i32,
        pos: [i32; 3],
        allow_live: bool,
    ) -> Option<u32> {
        if tint_index < 0 {
            return None;
        }
        if allow_live {
            let state = self.block_state(host, name)?;
            if let Some(color) = host.block_tint_color(state, tint_index, pos) {
                return Some(color);
            }
        }
        if let Some(by_biome) = self.tints.get(name)
            && let Some(Some(cached)) = by_biome.get(biome)
        {
            return Some(*cached);
        }
        fallback_biome_tint(name, biome)
    }

    /// The biome/block tint colour for `name` at `pos`, cached by `(name, biome)`.
    /// When `!allow_live` (unloaded chunk or viewing another dimension), never calls the live
    /// host tint API and never poisons the cache.
    pub fn tint(
        &mut self,
        host: &dyn ClientHost,
        name: &str,
        biome: &str,
        tint_index: i32,
        pos: [i32; 3],
        allow_live: bool,
    ) -> Option<u32> {
        if tint_index < 0 {
            return None;
        }
        // Swamp grass/foliage tints vary per (x, z) via vanilla noise, so skip caching them.
        if biome == "minecraft:swamp" || biome == "minecraft:mangrove_swamp" {
            if allow_live
                && let Some(state) = self.block_state(host, name)
                && let Some(color) = host.block_tint_color(state, tint_index, pos)
            {
                return Some(color);
            }
            return fallback_biome_tint(name, biome);
        }
        if let Some(by_biome) = self.tints.get(name)
            && let Some(found) = by_biome.get(biome)
        {
            return *found;
        }
        if !allow_live {
            return fallback_biome_tint(name, biome);
        }
        let state = self.block_state(host, name)?;
        let color = host.block_tint_color(state, tint_index, pos);
        if let Some(c) = color {
            self.tints
                .entry(name.to_owned())
                .or_default()
                .insert(biome.to_owned(), Some(c));
            return Some(c);
        }
        fallback_biome_tint(name, biome)
    }
}

impl Default for PaletteCache {
    fn default() -> Self {
        Self::new()
    }
}

/// Average opaque pixels (`alpha > 10`) of an RGBA8 sprite weighted by alpha.
pub fn average_rgba(rgba: &[u8]) -> Option<[u8; 4]> {
    if rgba.len() < 4 {
        return None;
    }
    let mut red = 0u64;
    let mut green = 0u64;
    let mut blue = 0u64;
    let mut alpha_sum = 0u64;
    let mut count = 0u64;
    for px in rgba.as_chunks::<4>().0 {
        let a = px[3];
        if a <= 10 {
            continue;
        }
        let w = a as u64;
        red += px[0] as u64 * w;
        green += px[1] as u64 * w;
        blue += px[2] as u64 * w;
        alpha_sum += w;
        count += 1;
    }
    if count == 0 || alpha_sum == 0 {
        return None;
    }
    Some([
        (red / alpha_sum) as u8,
        (green / alpha_sum) as u8,
        (blue / alpha_sum) as u8,
        (alpha_sum / count) as u8,
    ])
}

/// Average opaque pixels (`alpha > 10`) of a square sprite, sampling every pixel for small
/// textures (`<= 16 px`) and every second pixel in each axis for larger ones (falling back to a
/// full scan if stride-2 misses every opaque pixel).
pub fn average_sprite_rgba(rgba: &[u8]) -> Option<[u8; 4]> {
    let count = rgba.len() / 4;
    let side = (count as f64).sqrt().round() as usize;
    if side == 0 || side * side != count || rgba.len() < 4 {
        return average_rgba(rgba);
    }
    let stride = if side <= 16 { 1 } else { 2 };
    let mut red = 0u64;
    let mut green = 0u64;
    let mut blue = 0u64;
    let mut alpha_sum = 0u64;
    let mut samples = 0u64;
    for y in (0..side).step_by(stride) {
        for x in (0..side).step_by(stride) {
            let idx = (y * side + x) * 4;
            let a = rgba[idx + 3];
            if a <= 10 {
                continue;
            }
            let w = a as u64;
            red += rgba[idx] as u64 * w;
            green += rgba[idx + 1] as u64 * w;
            blue += rgba[idx + 2] as u64 * w;
            alpha_sum += w;
            samples += 1;
        }
    }
    if samples == 0 || alpha_sum == 0 {
        return if stride > 1 { average_rgba(rgba) } else { None };
    }
    Some([
        (red / alpha_sum) as u8,
        (green / alpha_sum) as u8,
        (blue / alpha_sum) as u8,
        (alpha_sum / samples) as u8,
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn averages_skip_transparent_pixels() {
        let mut rgba = Vec::new();
        for _ in 0..10 {
            rgba.extend_from_slice(&[100, 200, 50, 255]);
        }
        for _ in 0..10 {
            rgba.extend_from_slice(&[0, 0, 0, 0]);
        }
        assert_eq!(average_rgba(&rgba), Some([100, 200, 50, 255]));
    }

    #[test]
    fn average_of_empty_is_none() {
        assert_eq!(average_rgba(&[0, 0, 0, 0]), None);
        assert_eq!(average_rgba(&[]), None);
    }

    #[test]
    fn average_keeps_alpha() {
        let rgba = [10u8, 20, 30, 200, 10, 20, 30, 100];
        assert_eq!(average_rgba(&rgba), Some([10, 20, 30, 150]));
    }

    #[test]
    fn palette_cache_keys_isolate_modes() {
        let mut cache = PaletteCache::new();
        cache.resolved[mode_index(false, true)].insert(
            "minecraft:grass_block".into(),
            StateColor {
                rgba: [1, 2, 3, 255],
                tint_index: 0,
                translucent: false,
            },
        );
        cache.resolved[mode_index(true, false)].insert(
            "minecraft:grass_block".into(),
            StateColor {
                rgba: [4, 5, 6, 255],
                tint_index: -1,
                translucent: false,
            },
        );
        cache.resolved[mode_index(true, true)].insert(
            "minecraft:grass_block".into(),
            StateColor {
                rgba: [7, 8, 9, 255],
                tint_index: 0,
                translucent: false,
            },
        );
        assert_eq!(
            cache.resolved[mode_index(false, true)]["minecraft:grass_block"].rgba,
            [1, 2, 3, 255]
        );
        assert_eq!(
            cache.resolved[mode_index(true, false)]["minecraft:grass_block"].rgba,
            [4, 5, 6, 255]
        );
        assert_eq!(
            cache.resolved[mode_index(true, true)]["minecraft:grass_block"].rgba,
            [7, 8, 9, 255]
        );
    }

    #[test]
    fn vanilla_alpha_and_fallback_biome_tint() {
        assert_eq!(vanilla_alpha_for("minecraft:water"), 191);
        assert_eq!(vanilla_alpha_for("minecraft:ice"), 216);
        assert_eq!(vanilla_alpha_for("minecraft:packed_ice"), 255);
        assert_eq!(vanilla_alpha_for("minecraft:blue_ice"), 255);
        assert_eq!(
            fallback_biome_tint("minecraft:water", "minecraft:warm_ocean"),
            Some(0x43D5EE)
        );
        assert!(fallback_biome_tint("minecraft:grass_block", "minecraft:plains").is_some());
    }
}
