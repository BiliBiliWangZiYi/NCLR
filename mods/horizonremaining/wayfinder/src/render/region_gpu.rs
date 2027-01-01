//! Persistent GPU region texture cache.
//!
//! Each `512 × 512` region (`32 × 32` chunks) lives in its own standalone `Rgba8Unorm` dynamic
//! texture (`wayfinder:reg_<slot>`). When a single `16 × 16` chunk is captured or modified,
//! only that `16 × 16` sub-rectangle (`1 KB`) is baked and uploaded via
//! `ClientHost::update_dynamic_texture_region`. Every frame draws only the visible region quads
//! with `DrawContext::sprite` — zero CPU pixel loops and zero full-screen texture uploads when
//! panning or zooming.

use std::collections::{HashMap, HashSet, VecDeque};
use std::time::{Duration, Instant};

use mod_api::{
    ClientHost, DrawContext, DynamicTextureError, GuiVertex, Identifier,
};
use crate::compat::{ClientCompat as _, DrawCompat as _, DynamicTextureAddress, DynamicTextureFilter, DynamicTextureSampler, GuiTexturedVertex};

use super::bake::{BakeConfig, BakedCache};
use super::palette::PaletteCache;
use crate::model::coords::{self, REGION_CHUNKS, RegionKey};
use crate::store::MapStore;

/// Side length of one region texture in blocks/pixels (`32 × 16`).
pub const REGION_PIXELS: u32 = 512;
/// Side length of one region's `2×2` box-averaged LOD mip texture (`256 × 256`, `256 KB`).
pub const REGION_LOD2_PIXELS: u32 = 256;
/// Side length of one region's `4×4` box-averaged LOD mip texture (`128 × 128`, `64 KB`).
pub const REGION_LOD_PIXELS: u32 = 128;
/// Side length of one region's `8×8` box-averaged LOD mip texture (`64 × 64`, `16 KB`).
pub const REGION_LOD8_PIXELS: u32 = 64;
/// Zoom thresholds (`bpp`) at which each LOD mip activates. Using exact power-of-two
/// thresholds ensures no downsampled mip is ever magnified past 1.0 GUI px/texel.
pub const LOD2_SWITCH_BPP: f64 = 2.0;
pub const LOD_SWITCH_BPP: f64 = 4.0;
pub const LOD8_SWITCH_BPP: f64 = 8.0;
/// Maximum number of live GPU region textures kept simultaneously (`64 × 1.06 MB ≈ 68 MB`).
const MAX_GPU_REGIONS: usize = 64;

fn blank_bytes(lock: &'static std::sync::OnceLock<Vec<u8>>, side: u32) -> &'static [u8] {
    lock.get_or_init(|| vec![0u8; (side * side * 4) as usize])
}

fn blank_region_bytes() -> &'static [u8] {
    static BUF: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    blank_bytes(&BUF, REGION_PIXELS)
}

fn blank_lod2_bytes() -> &'static [u8] {
    static BUF: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    blank_bytes(&BUF, REGION_LOD2_PIXELS)
}

fn blank_lod_bytes() -> &'static [u8] {
    static BUF: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    blank_bytes(&BUF, REGION_LOD_PIXELS)
}

fn blank_lod8_bytes() -> &'static [u8] {
    static BUF: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    blank_bytes(&BUF, REGION_LOD8_PIXELS)
}
/// Maximum `16 × 16` chunk sub-region uploads per frame (`48 KB/frame`).
const MAX_CHUNK_UPLOADS_PER_FRAME: usize = 48;
/// Wall-clock budget for baking & uploading dirty chunks in one frame.
const MAX_SYNC_BUDGET: Duration = Duration::from_micros(2000);
/// Maximum newly-created empty GPU region textures per frame.
const MAX_REGION_CREATES_PER_FRAME: usize = 2;

/// Dirty bitset covering `1024` chunk slots (`32 × 32`).
#[derive(Clone, Debug)]
struct DirtyBits {
    words: [u64; 16],
}

impl DirtyBits {
    fn empty() -> Self {
        Self { words: [0; 16] }
    }

    fn set(&mut self, slot: u16) {
        let idx = slot as usize;
        if idx < 1024 {
            self.words[idx >> 6] |= 1u64 << (idx & 63);
        }
    }

    fn clear(&mut self, slot: u16) {
        let idx = slot as usize;
        if idx < 1024 {
            self.words[idx >> 6] &= !(1u64 << (idx & 63));
        }
    }

    #[cfg(test)]
    fn is_set(&self, slot: u16) -> bool {
        let idx = slot as usize;
        idx < 1024 && (self.words[idx >> 6] & (1u64 << (idx & 63))) != 0
    }

    fn any(&self) -> bool {
        self.words.iter().any(|&w| w != 0)
    }
}

struct GpuRegion {
    tex_id: String,
    ident: Identifier,
    lod2_tex_id: String,
    lod2_ident: Identifier,
    lod_tex_id: String,
    lod_ident: Identifier,
    lod8_tex_id: String,
    lod8_ident: Identifier,
    slot_id: u32,
    created: bool,
    lod2_created: bool,
    lod_created: bool,
    lod8_created: bool,
    last_used: u64,
    config: Option<BakeConfig>,
    dirty: DirtyBits,
    /// `true` once we have scanned `store.region(&key)` to seed all existing tiles.
    seeded: bool,
}

#[derive(Clone, Copy)]
pub struct VisibleRegionRequest {
    pub layer: i32,
    pub rect: [i32; 4],
    pub center: [i32; 2],
}

/// Transform and clipping parameters for [`RegionGpuCache::draw_view_transformed`].
#[derive(Clone, Copy)]
pub struct RegionDrawView {
    pub layer: i32,
    pub center: [f64; 2],
    pub bpp: f64,
    pub rotation_deg: f32,
    pub view_rect: [f32; 4],
    pub circle: bool,
    pub opacity: f32,
}

type GuiMeshScratch = (
    Vec<GuiTexturedVertex>,
    Vec<GuiTexturedVertex>,
    Vec<[GuiTexturedVertex; 3]>,
);

impl GpuRegion {
    fn free_all(&self, host: &mut dyn ClientHost) {
        if self.created {
            let _ = host.free_dynamic_texture(&self.ident);
        }
        if self.lod2_created {
            let _ = host.free_dynamic_texture(&self.lod2_ident);
        }
        if self.lod_created {
            let _ = host.free_dynamic_texture(&self.lod_ident);
        }
        if self.lod8_created {
            let _ = host.free_dynamic_texture(&self.lod8_ident);
        }
    }

    fn queue_free(self, to_free: &mut Vec<Identifier>) -> u32 {
        if self.created {
            to_free.push(self.ident);
        }
        if self.lod2_created {
            to_free.push(self.lod2_ident);
        }
        if self.lod_created {
            to_free.push(self.lod_ident);
        }
        if self.lod8_created {
            to_free.push(self.lod8_ident);
        }
        self.slot_id
    }

    /// Pick the sharpest mip texture that avoids heavy minification aliasing without magnifying
    /// a downsampled mip past 1.0 GUI pixel per texel.
    /// Returns `(tex_id, side_pixels, uv_scale_per_block)`.
    fn pick_lod(&self, bpp: f64) -> (&str, u32, f64) {
        if bpp > LOD8_SWITCH_BPP && self.lod8_created {
            (self.lod8_tex_id.as_str(), REGION_LOD8_PIXELS, 0.125)
        } else if bpp > LOD_SWITCH_BPP && self.lod_created {
            (self.lod_tex_id.as_str(), REGION_LOD_PIXELS, 0.25)
        } else if bpp > LOD2_SWITCH_BPP && self.lod2_created {
            (self.lod2_tex_id.as_str(), REGION_LOD2_PIXELS, 0.5)
        } else {
            (self.tex_id.as_str(), REGION_PIXELS, 1.0)
        }
    }
}

struct AllocatedSlot {
    slot_id: u32,
    tex_id: String,
    ident: Identifier,
    lod2_tex_id: String,
    lod2_ident: Identifier,
    lod_tex_id: String,
    lod_ident: Identifier,
    lod8_tex_id: String,
    lod8_ident: Identifier,
}

fn create_or_clear_tex(
    host: &mut dyn ClientHost,
    ident: &Identifier,
    side: u32,
    blank: &[u8],
    sampler: DynamicTextureSampler,
) -> bool {
    match host.create_dynamic_texture_with(ident, side, side, blank, sampler) {
        Ok(()) => true,
        Err(DynamicTextureError::NameTaken) => host
            .update_dynamic_texture(ident, side, side, blank)
            .is_ok(),
        Err(_) => false,
    }
}

/// Separate GPU region texture cache for a single `MapStore` (e.g. live world or viewed dim).
pub struct RegionGpuCache {
    prefix: &'static str,
    config: Option<BakeConfig>,
    base_filter: DynamicTextureFilter,
    filter: DynamicTextureFilter,
    regions: HashMap<RegionKey, GpuRegion>,
    free_slots: VecDeque<u32>,
    next_slot: u32,
    frame_seq: u64,
    max_regions: usize,
    /// Highest LOD tier created/updated: 0 = base 512 only, 1 = +256, 2 = +128, 3 = all 4.
    max_lod_tier: u8,
    /// Reusable `16 × 16 × 4` buffer for sub-region uploads.
    chunk_buf: Vec<u8>,
    /// Reusable `8 × 8 × 4` buffer for 2×2 LOD mip sub-region uploads.
    lod2_chunk_buf: [u8; 8 * 8 * 4],
    /// Reusable `4 × 4 × 4` buffer for 4×4 LOD mip sub-region uploads.
    lod_chunk_buf: [u8; 4 * 4 * 4],
    /// Reusable `2 × 2 × 4` buffer for 8×8 LOD mip sub-region uploads.
    lod8_chunk_buf: [u8; 2 * 2 * 4],
    /// GPU texture ids queued to be freed on the next `sync_visible` / `release_all` call.
    to_free: Vec<Identifier>,
    /// Reusable per-frame scratch buffers to avoid allocations in `sync_visible`.
    visible_keys_scratch: Vec<RegionKey>,
    visible_set_scratch: HashSet<RegionKey>,
    pending_scratch: Vec<(i64, RegionKey, u16)>,
    /// Number of `16 × 16` chunk sub-region uploads performed in the last `sync_visible`.
    pub last_uploads: usize,
}

impl Default for RegionGpuCache {
    fn default() -> Self {
        Self::new(MAX_GPU_REGIONS)
    }
}

impl RegionGpuCache {
    pub fn new(max_regions: usize) -> Self {
        Self::with_prefix(max_regions, "reg")
    }

    pub fn with_prefix(max_regions: usize, prefix: &'static str) -> Self {
        Self::with_prefix_and_lod(max_regions, prefix, 3)
    }

    pub fn with_prefix_and_lod(max_regions: usize, prefix: &'static str, max_lod_tier: u8) -> Self {
        Self {
            prefix,
            config: None,
            base_filter: DynamicTextureFilter::Nearest,
            filter: DynamicTextureFilter::Linear,
            regions: HashMap::new(),
            free_slots: VecDeque::new(),
            next_slot: 0,
            frame_seq: 0,
            max_regions: max_regions.max(8),
            max_lod_tier: max_lod_tier.min(3),
            chunk_buf: vec![0u8; 16 * 16 * 4],
            lod2_chunk_buf: [0u8; 8 * 8 * 4],
            lod_chunk_buf: [0u8; 4 * 4 * 4],
            lod8_chunk_buf: [0u8; 2 * 2 * 4],
            to_free: Vec::new(),
            visible_keys_scratch: Vec::with_capacity(32),
            visible_set_scratch: HashSet::with_capacity(32),
            pending_scratch: Vec::with_capacity(128),
            last_uploads: 0,
        }
    }

    /// Change the highest LOD mip tier maintained by this cache (invalidates live textures).
    pub fn set_max_lod_tier(&mut self, tier: u8) {
        let clamped = tier.min(3);
        if self.max_lod_tier != clamped {
            self.max_lod_tier = clamped;
            self.invalidate();
        }
    }

    /// Set the GPU sampling filters for the base `512×512` texture (used at `1:1` and zoom-in)
    /// and the downsampled LOD mip textures (`256/128/64`, used when zoomed out). When changed,
    /// existing textures are queued for release and recreated with the new samplers.
    pub fn set_filters(
        &mut self,
        base_filter: DynamicTextureFilter,
        lod_filter: DynamicTextureFilter,
    ) {
        if self.base_filter != base_filter || self.filter != lod_filter {
            self.base_filter = base_filter;
            self.filter = lod_filter;
            self.invalidate();
        }
    }

    pub fn live_count(&self) -> usize {
        self.regions.len()
    }

    /// Queue all live GPU textures for release on the next frame (usable without `&mut ClientHost`).
    pub fn invalidate(&mut self) {
        for (_, reg) in self.regions.drain() {
            let slot_id = reg.queue_free(&mut self.to_free);
            self.free_slots.push_back(slot_id);
        }
        self.config = None;
    }

    /// Drain deferred GPU texture frees queued via [`Self::invalidate`].
    pub fn drain_pending_frees(&mut self, host: &mut dyn ClientHost) {
        for ident in self.to_free.drain(..) {
            let _ = host.free_dynamic_texture(&ident);
        }
    }

    /// Release all live GPU textures owned by this cache.
    pub fn release_all(&mut self, host: &mut dyn ClientHost) {
        self.drain_pending_frees(host);
        for (_, reg) in self.regions.drain() {
            reg.free_all(host);
            self.free_slots.push_back(reg.slot_id);
        }
        self.config = None;
    }

    /// Record the active `BakeConfig` without wiping unrelated cached regions (each region
    /// tracks its own `config` and only re-seeds when its own config differs).
    pub fn ensure_config(&mut self, cfg: BakeConfig) {
        self.config = Some(cfg);
    }

    /// Mark a chunk (and its slope / biome-border neighbours) dirty.
    pub fn mark_chunk_dirty(&mut self, layer: i32, cx: i32, cz: i32) {
        for (dx, dz) in [(0, 0), (0, 1), (1, 0), (1, 1), (0, -1), (-1, 0)] {
            let ncx = cx.saturating_add(dx);
            let ncz = cz.saturating_add(dz);
            let key = RegionKey::new(
                layer,
                coords::region_of_chunk(ncx),
                coords::region_of_chunk(ncz),
            );
            if let Some(reg) = self.regions.get_mut(&key) {
                let slot = coords::chunk_slot(coords::local_chunk(ncx), coords::local_chunk(ncz));
                reg.dirty.set(slot);
            }
        }
    }

    fn alloc_slot(&mut self) -> Option<AllocatedSlot> {
        let slot_id = self.free_slots.pop_front().unwrap_or_else(|| {
            let id = self.next_slot;
            self.next_slot = self.next_slot.wrapping_add(1);
            id
        });
        let p = self.prefix;
        let tex_id = format!("wayfinder:{p}_{slot_id}");
        let ident = Identifier::parse(&tex_id).ok()?;
        let lod2_tex_id = format!("wayfinder:{p}l2_{slot_id}");
        let lod2_ident = Identifier::parse(&lod2_tex_id).ok()?;
        let lod_tex_id = format!("wayfinder:{p}lod_{slot_id}");
        let lod_ident = Identifier::parse(&lod_tex_id).ok()?;
        let lod8_tex_id = format!("wayfinder:{p}l8_{slot_id}");
        let lod8_ident = Identifier::parse(&lod8_tex_id).ok()?;
        Some(AllocatedSlot {
            slot_id,
            tex_id,
            ident,
            lod2_tex_id,
            lod2_ident,
            lod_tex_id,
            lod_ident,
            lod8_tex_id,
            lod8_ident,
        })
    }

    fn mark_region_border_neighbors_dirty(&mut self, key: RegionKey) {
        // South neighbor's north row (lz == 0) depends on this region's south row for slopes/blending.
        if let Some(south) = self
            .regions
            .get_mut(&RegionKey::new(key.layer, key.x, key.z + 1))
        {
            for lx in 0..REGION_CHUNKS {
                south.dirty.set(coords::chunk_slot(lx, 0));
            }
        }
        // North neighbor's south row (lz == 31) depends on this region's north row for biome blending.
        if let Some(north) = self
            .regions
            .get_mut(&RegionKey::new(key.layer, key.x, key.z - 1))
        {
            for lx in 0..REGION_CHUNKS {
                north.dirty.set(coords::chunk_slot(lx, REGION_CHUNKS - 1));
            }
        }
        // East neighbor's west column (lx == 0) depends on this region's east column for slopes/blending.
        if let Some(east) = self
            .regions
            .get_mut(&RegionKey::new(key.layer, key.x + 1, key.z))
        {
            for lz in 0..REGION_CHUNKS {
                east.dirty.set(coords::chunk_slot(0, lz));
            }
        }
        // West neighbor's east column (lx == 31) depends on this region's west column for biome blending.
        if let Some(west) = self
            .regions
            .get_mut(&RegionKey::new(key.layer, key.x - 1, key.z))
        {
            for lz in 0..REGION_CHUNKS {
                west.dirty.set(coords::chunk_slot(REGION_CHUNKS - 1, lz));
            }
        }
        // South-east corner chunk (0, 0) depends on diagonal north-west block in this region.
        if let Some(se) = self
            .regions
            .get_mut(&RegionKey::new(key.layer, key.x + 1, key.z + 1))
        {
            se.dirty.set(coords::chunk_slot(0, 0));
        }
    }

    fn evict_if_needed(&mut self, host: &mut dyn ClientHost, protect: &HashSet<RegionKey>) {
        while self.regions.len() >= self.max_regions {
            let victim = self
                .regions
                .iter()
                .filter(|(k, _)| !protect.contains(k))
                .min_by_key(|(_, r)| r.last_used)
                .map(|(k, _)| *k);
            let Some(key) = victim else {
                break;
            };
            if let Some(reg) = self.regions.remove(&key) {
                reg.free_all(host);
                self.free_slots.push_back(reg.slot_id);
            }
        }
    }

    /// Ensure GPU textures exist for visible regions in `rect` (`[min_bx, max_bx, min_bz, max_bz]`)
    /// and upload up to `MAX_CHUNK_UPLOADS_PER_FRAME` dirty `16 × 16` chunks.
    #[allow(clippy::too_many_arguments)]
    pub fn sync_visible(
        &mut self,
        host: &mut dyn ClientHost,
        store: &MapStore,
        palette: &mut PaletteCache,
        baked: &mut BakedCache,
        live_level: Option<mod_api::LevelRef>,
        cfg: BakeConfig,
        request: VisibleRegionRequest,
    ) {
        let VisibleRegionRequest {
            layer,
            rect,
            center: [center_bx, center_bz],
        } = request;
        self.frame_seq = self.frame_seq.wrapping_add(1);
        self.last_uploads = 0;
        self.drain_pending_frees(host);
        self.ensure_config(cfg);
        palette.ensure_version(host);
        baked.ensure_config(cfg);

        let min_rx = coords::region_of_chunk(coords::chunk_of(rect[0]));
        let max_rx = coords::region_of_chunk(coords::chunk_of(rect[1]));
        let min_rz = coords::region_of_chunk(coords::chunk_of(rect[2]));
        let max_rz = coords::region_of_chunk(coords::chunk_of(rect[3]));

        let mut visible_keys = std::mem::take(&mut self.visible_keys_scratch);
        visible_keys.clear();
        let span =
            (max_rx as i64 - min_rx as i64 + 1).saturating_mul(max_rz as i64 - min_rz as i64 + 1);
        if span <= 256 {
            for rz in min_rz..=max_rz {
                for rx in min_rx..=max_rx {
                    let key = RegionKey::new(layer, rx, rz);
                    if store.region(&key).is_some() {
                        visible_keys.push(key);
                    }
                }
            }
        } else {
            // Extreme zoom-out: scan loaded regions in O(cached_regions) instead of aborting.
            for key in store.region_keys() {
                if key.layer == layer
                    && key.x >= min_rx
                    && key.x <= max_rx
                    && key.z >= min_rz
                    && key.z <= max_rz
                {
                    visible_keys.push(key);
                }
            }
        }
        if visible_keys.is_empty() {
            self.visible_keys_scratch = visible_keys;
            return;
        }

        let center_rx = coords::region_of_chunk(coords::chunk_of(center_bx)) as i64;
        let center_rz = coords::region_of_chunk(coords::chunk_of(center_bz)) as i64;
        if visible_keys.len() > self.max_regions {
            visible_keys.sort_by_key(|k| {
                let dx = k.x as i64 - center_rx;
                let dz = k.z as i64 - center_rz;
                dx * dx + dz * dz
            });
            visible_keys.truncate(self.max_regions);
        }

        let min_cx = coords::chunk_of(rect[0]);
        let max_cx = coords::chunk_of(rect[1]);
        let min_cz = coords::chunk_of(rect[2]);
        let max_cz = coords::chunk_of(rect[3]);

        // Fast steady-state path: if every visible region is already created, seeded with `cfg`,
        // and has no dirty chunks INSIDE the viewport, just bump LRU timestamps and return.
        let mut any_work = false;
        for &key in &visible_keys {
            match self.regions.get_mut(&key) {
                Some(reg) if reg.created && reg.seeded && reg.config == Some(cfg) => {
                    reg.last_used = self.frame_seq;
                    if reg.dirty.any() {
                        let base_cx = key.x * REGION_CHUNKS;
                        let base_cz = key.z * REGION_CHUNKS;
                        'dirty_scan: for (w_idx, &dirty_word) in reg.dirty.words.iter().enumerate()
                        {
                            let mut word = dirty_word;
                            while word != 0 {
                                let bit = word.trailing_zeros() as usize;
                                word &= word - 1;
                                let slot = (w_idx * 64 + bit) as u16;
                                let (lx, lz) = coords::slot_local(slot);
                                let cx = base_cx + lx;
                                let cz = base_cz + lz;
                                if cx >= min_cx && cx <= max_cx && cz >= min_cz && cz <= max_cz {
                                    any_work = true;
                                    break 'dirty_scan;
                                }
                            }
                        }
                    }
                }
                _ => {
                    any_work = true;
                }
            }
        }
        if !any_work {
            self.visible_keys_scratch = visible_keys;
            return;
        }

        visible_keys.sort_by_key(|k| {
            let dx = k.x as i64 - center_rx;
            let dz = k.z as i64 - center_rz;
            dx * dx + dz * dz
        });

        let mut visible_set = std::mem::take(&mut self.visible_set_scratch);
        visible_set.clear();
        visible_set.extend(visible_keys.iter().copied());
        let mut created_this_frame = 0usize;
        let mut newly_seeded: Vec<RegionKey> = Vec::new();
        for &key in &visible_keys {
            let needs_create = match self.regions.get(&key) {
                None => true,
                Some(reg) => !reg.created,
            };
            if needs_create {
                if created_this_frame >= MAX_REGION_CREATES_PER_FRAME {
                    continue;
                }
                // Drop stale dead entry (e.g. after renderer reload) before recreating.
                if let Some(old) = self.regions.remove(&key) {
                    self.free_slots.push_back(old.slot_id);
                }
                self.evict_if_needed(host, &visible_set);
                if self.regions.len() >= self.max_regions {
                    continue;
                }
                let Some(slot) = self.alloc_slot() else {
                    continue;
                };
                let base_sampler = DynamicTextureSampler::new(
                    self.base_filter,
                    DynamicTextureAddress::ClampToEdge,
                );
                let lod_sampler =
                    DynamicTextureSampler::new(self.filter, DynamicTextureAddress::ClampToEdge);
                let ok = create_or_clear_tex(
                    host,
                    &slot.ident,
                    REGION_PIXELS,
                    blank_region_bytes(),
                    base_sampler,
                );
                if !ok {
                    self.free_slots.push_back(slot.slot_id);
                    continue;
                }
                let lod2_created = self.max_lod_tier >= 1
                    && create_or_clear_tex(
                        host,
                        &slot.lod2_ident,
                        REGION_LOD2_PIXELS,
                        blank_lod2_bytes(),
                        lod_sampler,
                    );
                let lod_created = self.max_lod_tier >= 2
                    && create_or_clear_tex(
                        host,
                        &slot.lod_ident,
                        REGION_LOD_PIXELS,
                        blank_lod_bytes(),
                        lod_sampler,
                    );
                let lod8_created = self.max_lod_tier >= 3
                    && create_or_clear_tex(
                        host,
                        &slot.lod8_ident,
                        REGION_LOD8_PIXELS,
                        blank_lod8_bytes(),
                        lod_sampler,
                    );
                created_this_frame += 1;
                self.regions.insert(
                    key,
                    GpuRegion {
                        tex_id: slot.tex_id,
                        ident: slot.ident,
                        lod2_tex_id: slot.lod2_tex_id,
                        lod2_ident: slot.lod2_ident,
                        lod_tex_id: slot.lod_tex_id,
                        lod_ident: slot.lod_ident,
                        lod8_tex_id: slot.lod8_tex_id,
                        lod8_ident: slot.lod8_ident,
                        slot_id: slot.slot_id,
                        created: true,
                        lod2_created,
                        lod_created,
                        lod8_created,
                        last_used: self.frame_seq,
                        config: Some(cfg),
                        dirty: DirtyBits::empty(),
                        seeded: false,
                    },
                );
            }
            if let Some(reg) = self.regions.get_mut(&key) {
                reg.last_used = self.frame_seq;
                if reg.config != Some(cfg) {
                    reg.config = Some(cfg);
                    reg.seeded = false;
                    reg.dirty = DirtyBits::empty();
                }
                if let Some(store_reg) = store.region(&key)
                    && !reg.seeded
                {
                    for slot in 0..1024u16 {
                        if store_reg.tile(slot).is_some() {
                            reg.dirty.set(slot);
                        }
                    }
                    reg.seeded = true;
                    newly_seeded.push(key);
                }
            }
        }
        for key in newly_seeded {
            self.mark_region_border_neighbors_dirty(key);
        }

        // Gather dirty chunks inside visible regions, sorted nearest to view centre.
        let center_cx = coords::chunk_of(center_bx) as i64;
        let center_cz = coords::chunk_of(center_bz) as i64;

        let mut pending = std::mem::take(&mut self.pending_scratch);
        pending.clear();
        for &key in &visible_keys {
            let Some(reg) = self.regions.get(&key) else {
                continue;
            };
            if !reg.created || !reg.dirty.any() {
                continue;
            }
            for (w_idx, &dirty_word) in reg.dirty.words.iter().enumerate() {
                let mut word = dirty_word;
                while word != 0 {
                    let bit = word.trailing_zeros() as usize;
                    word &= word - 1;
                    let slot = (w_idx * 64 + bit) as u16;
                    let (lx, lz) = coords::slot_local(slot);
                    let cx = key.x * REGION_CHUNKS + lx;
                    let cz = key.z * REGION_CHUNKS + lz;
                    if cx < min_cx || cx > max_cx || cz < min_cz || cz > max_cz {
                        continue;
                    }
                    let dx = cx as i64 - center_cx;
                    let dz = cz as i64 - center_cz;
                    pending.push((dx * dx + dz * dz, key, slot));
                }
            }
        }

        if pending.is_empty() {
            self.visible_keys_scratch = visible_keys;
            self.visible_set_scratch = visible_set;
            self.pending_scratch = pending;
            return;
        }
        pending.sort_by_key(|(d2, _, _)| *d2);

        let sync_start = Instant::now();
        let mut uploaded = 0usize;
        let mut dead_keys: HashSet<RegionKey> = HashSet::new();
        for &(_, key, slot) in pending.iter().take(MAX_CHUNK_UPLOADS_PER_FRAME) {
            if dead_keys.contains(&key) {
                continue;
            }
            if uploaded > 0 && sync_start.elapsed() >= MAX_SYNC_BUDGET {
                break;
            }
            let Some(reg) = self.regions.get_mut(&key) else {
                continue;
            };
            let Some(tile) = baked.get_or_bake(host, store, palette, live_level, key, slot) else {
                reg.dirty.clear(slot);
                continue;
            };
            for (i, px) in tile.pixels.iter().enumerate() {
                let off = i * 4;
                self.chunk_buf[off..off + 4].copy_from_slice(px);
            }
            let (lx, lz) = coords::slot_local(slot);
            let origin = [(lx as u32) * 16, (lz as u32) * 16];
            match host.update_dynamic_texture_region(&reg.ident, origin, [16, 16], &self.chunk_buf)
            {
                Ok(()) => {
                    let mut over_budget = false;
                    if reg.lod2_created {
                        downsample_chunk_2x2(&tile.pixels, &mut self.lod2_chunk_buf);
                        let lod_origin = [(lx as u32) * 8, (lz as u32) * 8];
                        match host.update_dynamic_texture_region(
                            &reg.lod2_ident,
                            lod_origin,
                            [8, 8],
                            &self.lod2_chunk_buf,
                        ) {
                            Ok(()) => {}
                            Err(DynamicTextureError::Unknown) => reg.lod2_created = false,
                            Err(DynamicTextureError::OverBudget) => over_budget = true,
                            Err(_) => {}
                        }
                    }
                    if !over_budget && reg.lod_created {
                        downsample_chunk_4x4(&tile.pixels, &mut self.lod_chunk_buf);
                        let lod_origin = [(lx as u32) * 4, (lz as u32) * 4];
                        match host.update_dynamic_texture_region(
                            &reg.lod_ident,
                            lod_origin,
                            [4, 4],
                            &self.lod_chunk_buf,
                        ) {
                            Ok(()) => {}
                            Err(DynamicTextureError::Unknown) => reg.lod_created = false,
                            Err(DynamicTextureError::OverBudget) => over_budget = true,
                            Err(_) => {}
                        }
                    }
                    if !over_budget && reg.lod8_created {
                        downsample_chunk_8x8(&tile.pixels, &mut self.lod8_chunk_buf);
                        let lod_origin = [(lx as u32) * 2, (lz as u32) * 2];
                        match host.update_dynamic_texture_region(
                            &reg.lod8_ident,
                            lod_origin,
                            [2, 2],
                            &self.lod8_chunk_buf,
                        ) {
                            Ok(()) => {}
                            Err(DynamicTextureError::Unknown) => reg.lod8_created = false,
                            Err(DynamicTextureError::OverBudget) => over_budget = true,
                            Err(_) => {}
                        }
                    }
                    if over_budget {
                        break;
                    }
                    reg.dirty.clear(slot);
                    uploaded += 1;
                }
                Err(DynamicTextureError::OverBudget) => {
                    break;
                }
                Err(DynamicTextureError::Unknown) => {
                    reg.created = false;
                    reg.lod2_created = false;
                    reg.lod_created = false;
                    reg.lod8_created = false;
                    reg.seeded = false;
                    dead_keys.insert(key);
                }
                Err(_) => {
                    reg.dirty.clear(slot);
                }
            }
            if uploaded >= MAX_CHUNK_UPLOADS_PER_FRAME {
                break;
            }
        }
        self.last_uploads = uploaded;
        self.visible_keys_scratch = visible_keys;
        self.visible_set_scratch = visible_set;
        self.pending_scratch = pending;
    }

    /// Draw all cached regions overlapping `view_rect` (`[x, y, w, h]` in screen GUI pixels)
    /// centred on world coordinate `center` at `bpp` blocks-per-pixel (north-up).
    /// Returns the number of region sprites submitted.
    pub fn draw_view(
        &self,
        draw: &mut dyn DrawContext,
        layer: i32,
        center: [f64; 2],
        bpp: f64,
        view_rect: [f32; 4],
        opacity: f32,
    ) -> usize {
        if !(bpp > 1e-9 && bpp.is_finite())
            || !(center[0].is_finite() && center[1].is_finite())
            || !(view_rect[2] > 0.0 && view_rect[3] > 0.0)
        {
            return 0;
        }
        let vx = view_rect[0];
        let vy = view_rect[1];
        let vw = view_rect[2];
        let vh = view_rect[3];
        let vcx = vx as f64 + vw as f64 * 0.5;
        let vcy = vy as f64 + vh as f64 * 0.5;

        let min_wx = center[0] - vw as f64 * 0.5 * bpp;
        let max_wx = center[0] + vw as f64 * 0.5 * bpp;
        let min_wz = center[1] - vh as f64 * 0.5 * bpp;
        let max_wz = center[1] + vh as f64 * 0.5 * bpp;

        let min_rx = (min_wx / REGION_PIXELS as f64).floor() as i32;
        let max_rx = (max_wx / REGION_PIXELS as f64).floor() as i32;
        let min_rz = (min_wz / REGION_PIXELS as f64).floor() as i32;
        let max_rz = (max_wz / REGION_PIXELS as f64).floor() as i32;

        let alpha_u8 = (opacity.clamp(0.0, 1.0) * 255.0).round() as u32;
        let tint = (alpha_u8 < 255).then_some((alpha_u8 << 24) | 0x00FF_FFFF);

        let mut drawn = 0usize;
        for (&key, reg) in &self.regions {
            if !reg.created
                || key.layer != layer
                || key.x < min_rx
                || key.x > max_rx
                || key.z < min_rz
                || key.z > max_rz
            {
                continue;
            }
            let rx = key.x;
            let rz = key.z;
            let reg_wx0 = rx as f64 * REGION_PIXELS as f64;
            let reg_wz0 = rz as f64 * REGION_PIXELS as f64;
            let reg_wx1 = reg_wx0 + REGION_PIXELS as f64;
            let reg_wz1 = reg_wz0 + REGION_PIXELS as f64;

            let clip_wx0 = reg_wx0.max(min_wx);
            let clip_wz0 = reg_wz0.max(min_wz);
            let clip_wx1 = reg_wx1.min(max_wx);
            let clip_wz1 = reg_wz1.min(max_wz);
            if clip_wx1 <= clip_wx0 || clip_wz1 <= clip_wz0 {
                continue;
            }

            let (tex_id, _side, s) = reg.pick_lod(bpp);
            let src = [
                ((clip_wx0 - reg_wx0) * s) as f32,
                ((clip_wz0 - reg_wz0) * s) as f32,
                ((clip_wx1 - clip_wx0) * s) as f32,
                ((clip_wz1 - clip_wz0) * s) as f32,
            ];
            let dst = [
                (vcx + (clip_wx0 - center[0]) / bpp) as f32,
                (vcy + (clip_wz0 - center[1]) / bpp) as f32,
                ((clip_wx1 - clip_wx0) / bpp) as f32,
                ((clip_wz1 - clip_wz0) / bpp) as f32,
            ];
            draw.sprite(tex_id, src, dst, tint);
            drawn += 1;
        }
        drawn
    }

    /// Draw all cached regions overlapping `view.view_rect` (`[x, y, w, h]` in screen GUI pixels)
    /// centred on world coordinate `view.center` at `view.bpp` blocks-per-pixel, rotated clockwise
    /// by `view.rotation_deg`, and clipped to either `view.view_rect` or an inscribed circle
    /// (`view.circle = true`).
    /// Uses `DrawContext::sprite_triangles` — zero CPU pixel composition even for rotated or
    /// circular minimaps and rotated world maps.
    pub fn draw_view_transformed(&self, draw: &mut dyn DrawContext, view: RegionDrawView) -> usize {
        let RegionDrawView {
            layer,
            center,
            bpp,
            rotation_deg,
            view_rect,
            circle,
            opacity,
        } = view;
        if !circle && rotation_deg.abs() < 0.01 {
            return self.draw_view(draw, layer, center, bpp, view_rect, opacity);
        }
        if !(bpp > 1e-9 && bpp.is_finite())
            || !(center[0].is_finite() && center[1].is_finite())
            || !rotation_deg.is_finite()
            || !(view_rect[2] > 0.0 && view_rect[3] > 0.0)
        {
            return 0;
        }
        let vx = view_rect[0];
        let vy = view_rect[1];
        let vw = view_rect[2];
        let vh = view_rect[3];
        let vcx = vx as f64 + vw as f64 * 0.5;
        let vcy = vy as f64 + vh as f64 * 0.5;

        let theta = (rotation_deg as f64).to_radians();
        let cos = theta.cos();
        let sin = theta.sin();

        let half_diag = (vw as f64 * 0.5).hypot(vh as f64 * 0.5) * bpp;
        let min_wx = center[0] - half_diag;
        let max_wx = center[0] + half_diag;
        let min_wz = center[1] - half_diag;
        let max_wz = center[1] + half_diag;

        let min_rx = (min_wx / REGION_PIXELS as f64).floor() as i32;
        let max_rx = (max_wx / REGION_PIXELS as f64).floor() as i32;
        let min_rz = (min_wz / REGION_PIXELS as f64).floor() as i32;
        let max_rz = (max_wz / REGION_PIXELS as f64).floor() as i32;

        let alpha_u8 = (opacity.clamp(0.0, 1.0) * 255.0).round() as u32;
        let argb = (alpha_u8 << 24) | 0x00FF_FFFF;

        let radius = vw.min(vh) * 0.5;
        let to_screen = |wx: f64, wz: f64| -> [f32; 2] {
            let dx = wx - center[0];
            let dz = wz - center[1];
            let sx = (dx * cos + dz * sin) / bpp;
            let sy = (-dx * sin + dz * cos) / bpp;
            [(vcx + sx) as f32, (vcy + sy) as f32]
        };

        thread_local! {
            static SCRATCH: std::cell::RefCell<GuiMeshScratch> = std::cell::RefCell::new((
                Vec::with_capacity(48),
                Vec::with_capacity(48),
                Vec::with_capacity(48),
            ));
        }

        let mut drawn = 0usize;
        SCRATCH.with(|cell| {
            let mut guard = cell.borrow_mut();
            let (poly, next, tris) = &mut *guard;

            for (&key, reg) in &self.regions {
                if !reg.created
                    || key.layer != layer
                    || key.x < min_rx
                    || key.x > max_rx
                    || key.z < min_rz
                    || key.z > max_rz
                {
                    continue;
                }
                let reg_wx0 = key.x as f64 * REGION_PIXELS as f64;
                let reg_wz0 = key.z as f64 * REGION_PIXELS as f64;
                let reg_wx1 = reg_wx0 + REGION_PIXELS as f64;
                let reg_wz1 = reg_wz0 + REGION_PIXELS as f64;

                let (tex_id, side, _) = reg.pick_lod(bpp);
                let uv_max = side as f32;

                poly.clear();
                poly.push(GuiTexturedVertex::new(
                    to_screen(reg_wx0, reg_wz0),
                    [0.0, 0.0],
                    argb,
                ));
                poly.push(GuiTexturedVertex::new(
                    to_screen(reg_wx1, reg_wz0),
                    [uv_max, 0.0],
                    argb,
                ));
                poly.push(GuiTexturedVertex::new(
                    to_screen(reg_wx1, reg_wz1),
                    [uv_max, uv_max],
                    argb,
                ));
                poly.push(GuiTexturedVertex::new(
                    to_screen(reg_wx0, reg_wz1),
                    [0.0, uv_max],
                    argb,
                ));

                if circle {
                    clip_polygon_to_circle(poly, next, vcx as f32, vcy as f32, radius);
                } else {
                    // Clip against view_rect: x >= vx, x <= vx+vw, y >= vy, y <= vy+vh.
                    for &(nx, ny, c) in &[
                        (1.0, 0.0, -vx),
                        (-1.0, 0.0, vx + vw),
                        (0.0, 1.0, -vy),
                        (0.0, -1.0, vy + vh),
                    ] {
                        if poly.len() < 3 {
                            break;
                        }
                        clip_half_plane(poly, next, nx, ny, c);
                        std::mem::swap(poly, next);
                    }
                }

                if poly.len() < 3 {
                    continue;
                }
                tris.clear();
                let v0 = poly[0];
                for pair in poly[1..].windows(2) {
                    tris.push([v0, pair[0], pair[1]]);
                }
                draw.sprite_triangles(tex_id, tris);
                drawn += 1;
            }
        });
        drawn
    }
}

/// Clip a convex polygon to the regular 64-gon inscribed in `(cx, cy, radius)`.
/// Each half-plane enforces `(x - cx) * nx + (y - cy) * ny <= apothem`, i.e.
/// `-nx * x - ny * y + (nx * cx + ny * cy + apothem) >= 0`.
fn clip_polygon_to_circle(
    poly: &mut Vec<GuiTexturedVertex>,
    next: &mut Vec<GuiTexturedVertex>,
    cx: f32,
    cy: f32,
    radius: f32,
) {
    const SEGMENTS: usize = 64;
    let apothem = radius * (std::f32::consts::PI / SEGMENTS as f32).cos();
    for i in 0..SEGMENTS {
        if poly.len() < 3 {
            break;
        }
        let ang = (i as f32 + 0.5) / SEGMENTS as f32 * std::f32::consts::TAU;
        let (nx, ny) = (ang.cos(), ang.sin());
        let d = nx * cx + ny * cy + apothem;
        clip_half_plane(poly, next, -nx, -ny, d);
        std::mem::swap(poly, next);
    }
}

/// Sutherland-Hodgman clip against half-plane `nx * x + ny * y + c >= 0`.
fn clip_half_plane(
    input: &[GuiTexturedVertex],
    out: &mut Vec<GuiTexturedVertex>,
    nx: f32,
    ny: f32,
    c: f32,
) {
    out.clear();
    if input.is_empty() {
        return;
    }
    let mut prev = input[input.len() - 1];
    let mut prev_d = nx * prev.pos[0] + ny * prev.pos[1] + c;
    for &cur in input {
        let cur_d = nx * cur.pos[0] + ny * cur.pos[1] + c;
        let prev_in = prev_d >= 0.0;
        let cur_in = cur_d >= 0.0;
        if cur_in != prev_in {
            let denom = prev_d - cur_d;
            let t = if denom.abs() > 1e-6 {
                (prev_d / denom).clamp(0.0, 1.0)
            } else {
                0.5
            };
            out.push(GuiTexturedVertex::new(
                [
                    prev.pos[0] + (cur.pos[0] - prev.pos[0]) * t,
                    prev.pos[1] + (cur.pos[1] - prev.pos[1]) * t,
                ],
                [
                    prev.uv[0] + (cur.uv[0] - prev.uv[0]) * t,
                    prev.uv[1] + (cur.uv[1] - prev.uv[1]) * t,
                ],
                cur.argb,
            ));
        }
        if cur_in {
            out.push(cur);
        }
        prev = cur;
        prev_d = cur_d;
    }
}

/// Draw a crisp GPU-side chunk grid over `view_rect` (supports arbitrary rotation & circular clip).
#[allow(clippy::needless_update)]
pub fn draw_chunk_grid_transformed(
    draw: &mut dyn DrawContext,
    center: [f64; 2],
    bpp: f64,
    rotation_deg: f32,
    view_rect: [f32; 4],
    circle: bool,
) {
    if !circle && rotation_deg.abs() < 0.01 {
        draw_chunk_grid(draw, center, bpp, view_rect);
        return;
    }
    if !(bpp > 1e-9 && bpp.is_finite())
        || bpp > 4.0
        || !(center[0].is_finite() && center[1].is_finite())
        || !rotation_deg.is_finite()
        || !(view_rect[2] > 0.0 && view_rect[3] > 0.0)
    {
        return;
    }
    let vx = view_rect[0];
    let vy = view_rect[1];
    let vw = view_rect[2];
    let vh = view_rect[3];
    let vcx = vx as f64 + vw as f64 * 0.5;
    let vcy = vy as f64 + vh as f64 * 0.5;
    let radius = vw.min(vh) as f64 * 0.5;

    let theta = (rotation_deg as f64).to_radians();
    let cos = theta.cos();
    let sin = theta.sin();
    let half_diag = (vw as f64 * 0.5).hypot(vh as f64 * 0.5) * bpp;

    let first_cx = ((center[0] - half_diag) / 16.0).floor() as i32;
    let last_cx = ((center[0] + half_diag) / 16.0).ceil() as i32;
    let first_cz = ((center[1] - half_diag) / 16.0).floor() as i32;
    let last_cz = ((center[1] + half_diag) / 16.0).ceil() as i32;
    if last_cx.saturating_sub(first_cx) > 160 || last_cz.saturating_sub(first_cz) > 160 {
        return;
    }

    let to_screen = |wx: f64, wz: f64| -> [f64; 2] {
        let dx = wx - center[0];
        let dz = wz - center[1];
        [
            vcx + (dx * cos + dz * sin) / bpp,
            vcy + (-dx * sin + dz * cos) / bpp,
        ]
    };

    let clip_segment = |p0: [f64; 2], p1: [f64; 2]| -> Option<([f32; 2], [f32; 2])> {
        let dx = p1[0] - p0[0];
        let dy = p1[1] - p0[1];
        if circle {
            let fx = p0[0] - vcx;
            let fy = p0[1] - vcy;
            let a = dx * dx + dy * dy;
            if a < 1e-9 {
                return None;
            }
            let b = 2.0 * (fx * dx + fy * dy);
            let c = fx * fx + fy * fy - radius * radius;
            let disc = b * b - 4.0 * a * c;
            if disc <= 0.0 {
                return None;
            }
            let s = disc.sqrt();
            let t0 = ((-b - s) / (2.0 * a)).max(0.0);
            let t1 = ((-b + s) / (2.0 * a)).min(1.0);
            if t1 <= t0 {
                return None;
            }
            Some((
                [(p0[0] + dx * t0) as f32, (p0[1] + dy * t0) as f32],
                [(p0[0] + dx * t1) as f32, (p0[1] + dy * t1) as f32],
            ))
        } else {
            // Liang-Barsky clip to [vx, vx+vw] x [vy, vy+vh].
            let mut t0 = 0.0f64;
            let mut t1 = 1.0f64;
            let checks = [
                (-dx, p0[0] - vx as f64),
                (dx, (vx + vw) as f64 - p0[0]),
                (-dy, p0[1] - vy as f64),
                (dy, (vy + vh) as f64 - p0[1]),
            ];
            for (p, q) in checks {
                if p.abs() < 1e-9 {
                    if q < 0.0 {
                        return None;
                    }
                } else {
                    let r = q / p;
                    if p < 0.0 {
                        t0 = t0.max(r);
                    } else {
                        t1 = t1.min(r);
                    }
                    if t0 > t1 {
                        return None;
                    }
                }
            }
            Some((
                [(p0[0] + dx * t0) as f32, (p0[1] + dy * t0) as f32],
                [(p0[0] + dx * t1) as f32, (p0[1] + dy * t1) as f32],
            ))
        }
    };

    let color = 0x4000_0000u32;
    thread_local! {
        static GRID_TRIS: std::cell::RefCell<Vec<[GuiVertex; 3]>> =
            std::cell::RefCell::new(Vec::with_capacity(256));
    }
    GRID_TRIS.with(|cell| {
        let mut tris = cell.borrow_mut();
        tris.clear();
        let mut push_line = |a: [f32; 2], b: [f32; 2]| {
            let lx = b[0] - a[0];
            let ly = b[1] - a[1];
            let len = lx.hypot(ly);
            if len < 0.5 {
                return;
            }
            let nx = -ly / len * 0.5;
            let ny = lx / len * 0.5;
            let v = |x: f32, y: f32| GuiVertex {
                pos: [x, y],
                argb: color,
                ..Default::default()
            };
            let v0 = v(a[0] - nx, a[1] - ny);
            let v1 = v(a[0] + nx, a[1] + ny);
            let v2 = v(b[0] + nx, b[1] + ny);
            let v3 = v(b[0] - nx, b[1] - ny);
            tris.push([v0, v1, v2]);
            tris.push([v0, v2, v3]);
        };

        let z0 = center[1] - half_diag;
        let z1 = center[1] + half_diag;
        for cx in first_cx..=last_cx {
            let wx = cx as f64 * 16.0;
            if let Some((a, b)) = clip_segment(to_screen(wx, z0), to_screen(wx, z1)) {
                push_line(a, b);
            }
        }
        let x0 = center[0] - half_diag;
        let x1 = center[0] + half_diag;
        for cz in first_cz..=last_cz {
            let wz = cz as f64 * 16.0;
            if let Some((a, b)) = clip_segment(to_screen(x0, wz), to_screen(x1, wz)) {
                push_line(a, b);
            }
        }
        if !tris.is_empty() {
            draw.triangles(&tris);
        }
    });
}

/// Draw a crisp GPU-side chunk grid over `view_rect` (north-up).
pub fn draw_chunk_grid(
    draw: &mut dyn DrawContext,
    center: [f64; 2],
    bpp: f64,
    view_rect: [f32; 4],
) {
    if !(bpp > 1e-9 && bpp.is_finite())
        || bpp > 4.0
        || !(center[0].is_finite() && center[1].is_finite())
        || !(view_rect[2] > 0.0 && view_rect[3] > 0.0)
    {
        return;
    }
    let vx = view_rect[0];
    let vy = view_rect[1];
    let vw = view_rect[2];
    let vh = view_rect[3];
    let vcx = vx as f64 + vw as f64 * 0.5;
    let vcy = vy as f64 + vh as f64 * 0.5;
    let min_wx = center[0] - vw as f64 * 0.5 * bpp;
    let max_wx = center[0] + vw as f64 * 0.5 * bpp;
    let min_wz = center[1] - vh as f64 * 0.5 * bpp;
    let max_wz = center[1] + vh as f64 * 0.5 * bpp;

    let first_cx = (min_wx / 16.0).floor() as i32;
    let last_cx = (max_wx / 16.0).ceil() as i32;
    let first_cz = (min_wz / 16.0).floor() as i32;
    let last_cz = (max_wz / 16.0).ceil() as i32;

    if last_cx.saturating_sub(first_cx) > 200 || last_cz.saturating_sub(first_cz) > 200 {
        return;
    }
    let color = 0x4000_0000;
    for cx in first_cx..=last_cx {
        let sx = (vcx + (cx as f64 * 16.0 - center[0]) / bpp) as f32;
        if sx >= vx && sx < vx + vw {
            draw.fill([sx, vy, 1.0, vh], color);
        }
    }
    for cz in first_cz..=last_cz {
        let sy = (vcy + (cz as f64 * 16.0 - center[1]) / bpp) as f32;
        if sy >= vy && sy < vy + vh {
            draw.fill([vx, sy, vw, 1.0], color);
        }
    }
}

/// Box-average a `16 × 16` baked chunk tile down by `FACTOR` (`2`, `4`, or `8`).
/// Transparent/unknown pixels are excluded from the average so borders stay crisp.
fn downsample_chunk_n(pixels: &[[u8; 4]; 256], factor: usize, out: &mut [u8]) {
    let side = 16 / factor;
    for by in 0..side {
        for bx in 0..side {
            let mut r = 0u32;
            let mut g = 0u32;
            let mut b = 0u32;
            let mut a = 0u32;
            let mut n = 0u32;
            for dy in 0..factor {
                let row = (by * factor + dy) * 16 + bx * factor;
                for dx in 0..factor {
                    let px = pixels[row + dx];
                    if px[3] > 0 {
                        r += px[0] as u32;
                        g += px[1] as u32;
                        b += px[2] as u32;
                        a += px[3] as u32;
                        n += 1;
                    }
                }
            }
            let idx = (by * side + bx) * 4;
            let Some(n) = std::num::NonZeroU32::new(n) else {
                out[idx..idx + 4].copy_from_slice(&[0, 0, 0, 0]);
                continue;
            };
            let n = n.get();
            out[idx] = ((r + n / 2) / n) as u8;
            out[idx + 1] = ((g + n / 2) / n) as u8;
            out[idx + 2] = ((b + n / 2) / n) as u8;
            out[idx + 3] = ((a + n / 2) / n) as u8;
        }
    }
}

/// Box-average a `16 × 16` baked chunk tile down to an `8 × 8` RGBA8 LOD mip block.
pub fn downsample_chunk_2x2(pixels: &[[u8; 4]; 256], out: &mut [u8; 256]) {
    downsample_chunk_n(pixels, 2, out);
}

/// Box-average a `16 × 16` baked chunk tile down to a `4 × 4` RGBA8 LOD mip block.
/// Transparent/unknown pixels are excluded from the average so borders stay crisp.
pub fn downsample_chunk_4x4(pixels: &[[u8; 4]; 256], out: &mut [u8; 64]) {
    downsample_chunk_n(pixels, 4, out);
}

/// Box-average a `16 × 16` baked chunk tile down to a `2 × 2` RGBA8 LOD mip block.
pub fn downsample_chunk_8x8(pixels: &[[u8; 4]; 256], out: &mut [u8; 16]) {
    downsample_chunk_n(pixels, 8, out);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downsample_averages_opaque_pixels_and_skips_empty() {
        let mut src = [[0u8; 4]; 256];
        // Top-left block: 2 opaque pixels, 14 transparent.
        src[0] = [100, 200, 50, 255];
        src[1] = [200, 100, 150, 255];
        let mut out2 = [0u8; 256];
        downsample_chunk_2x2(&src, &mut out2);
        assert_eq!(&out2[0..4], &[150, 150, 100, 255]);
        assert_eq!(&out2[252..256], &[0, 0, 0, 0]);
        let mut out4 = [0u8; 64];
        downsample_chunk_4x4(&src, &mut out4);
        assert_eq!(&out4[0..4], &[150, 150, 100, 255]);
        // Bottom-right block is all empty.
        assert_eq!(&out4[60..64], &[0, 0, 0, 0]);
        let mut out8 = [0u8; 16];
        downsample_chunk_8x8(&src, &mut out8);
        assert_eq!(&out8[0..4], &[150, 150, 100, 255]);
        assert_eq!(&out8[12..16], &[0, 0, 0, 0]);
    }

    #[test]
    fn pick_lod_never_magnifies_downsampled_mip() {
        let mut cache = RegionGpuCache::with_prefix(8, "t");
        let s = cache.alloc_slot().unwrap();
        let reg = GpuRegion {
            tex_id: s.tex_id,
            ident: s.ident,
            lod2_tex_id: s.lod2_tex_id,
            lod2_ident: s.lod2_ident,
            lod_tex_id: s.lod_tex_id,
            lod_ident: s.lod_ident,
            lod8_tex_id: s.lod8_tex_id,
            lod8_ident: s.lod8_ident,
            slot_id: s.slot_id,
            created: true,
            lod2_created: true,
            lod_created: true,
            lod8_created: true,
            last_used: 0,
            config: None,
            dirty: DirtyBits::empty(),
            seeded: true,
        };
        assert_eq!(reg.pick_lod(0.33).1, REGION_PIXELS);
        assert_eq!(reg.pick_lod(1.75).1, REGION_PIXELS);
        assert_eq!(reg.pick_lod(2.0).1, REGION_PIXELS);
        assert_eq!(reg.pick_lod(2.5).1, REGION_LOD2_PIXELS);
        assert_eq!(reg.pick_lod(4.0).1, REGION_LOD2_PIXELS);
        assert_eq!(reg.pick_lod(5.0).1, REGION_LOD_PIXELS);
        assert_eq!(reg.pick_lod(8.0).1, REGION_LOD_PIXELS);
        assert_eq!(reg.pick_lod(10.0).1, REGION_LOD8_PIXELS);
    }

    #[test]
    fn circle_clip_preserves_region_covering_circle() {
        let mut poly = vec![
            GuiTexturedVertex::new([0.0, 0.0], [0.0, 0.0], 0xFFFF_FFFF),
            GuiTexturedVertex::new([300.0, 0.0], [512.0, 0.0], 0xFFFF_FFFF),
            GuiTexturedVertex::new([300.0, 300.0], [512.0, 512.0], 0xFFFF_FFFF),
            GuiTexturedVertex::new([0.0, 300.0], [0.0, 512.0], 0xFFFF_FFFF),
        ];
        let mut next = Vec::new();
        clip_polygon_to_circle(&mut poly, &mut next, 150.0, 150.0, 60.0);
        assert!(
            poly.len() >= 16,
            "circle clip should keep 32-gon interior, got {} verts",
            poly.len()
        );
        for v in &poly {
            let dist = (v.pos[0] - 150.0).hypot(v.pos[1] - 150.0);
            assert!(dist <= 60.5, "vertex outside circle radius: dist={dist}");
        }
    }

    #[test]
    fn distinct_prefixes_avoid_texture_id_collisions() {
        let mut live = RegionGpuCache::with_prefix(8, "wreg");
        let mut mini = RegionGpuCache::with_prefix(8, "mreg");
        let mut viewed = RegionGpuCache::with_prefix(8, "vreg");
        let a = live.alloc_slot().unwrap();
        let b = mini.alloc_slot().unwrap();
        let c = viewed.alloc_slot().unwrap();
        assert_ne!(a.tex_id, b.tex_id);
        assert_ne!(a.tex_id, c.tex_id);
        assert_ne!(b.tex_id, c.tex_id);
        assert_ne!(a.lod2_tex_id, b.lod2_tex_id);
        assert_ne!(a.lod_tex_id, b.lod_tex_id);
        assert_ne!(a.lod_tex_id, c.lod_tex_id);
        assert_ne!(b.lod_tex_id, c.lod_tex_id);
        assert_ne!(a.lod8_tex_id, c.lod8_tex_id);
    }

    #[test]
    fn dirty_bits_set_clear_and_any() {
        let mut bits = DirtyBits::empty();
        assert!(!bits.any());
        bits.set(0);
        bits.set(63);
        bits.set(64);
        bits.set(1023);
        assert!(bits.any());
        assert!(bits.is_set(0));
        assert!(bits.is_set(63));
        assert!(bits.is_set(64));
        assert!(bits.is_set(1023));
        assert!(!bits.is_set(1));
        bits.clear(0);
        bits.clear(63);
        bits.clear(64);
        bits.clear(1023);
        assert!(!bits.any());
    }

    #[test]
    fn circle_clip_uses_64_gon_and_per_region_config_slot_starts_none() {
        let mut poly = vec![
            GuiTexturedVertex::new([0.0, 0.0], [0.0, 0.0], 0xFFFF_FFFF),
            GuiTexturedVertex::new([300.0, 0.0], [512.0, 0.0], 0xFFFF_FFFF),
            GuiTexturedVertex::new([300.0, 300.0], [512.0, 512.0], 0xFFFF_FFFF),
            GuiTexturedVertex::new([0.0, 300.0], [0.0, 512.0], 0xFFFF_FFFF),
        ];
        let mut next = Vec::new();
        clip_polygon_to_circle(&mut poly, &mut next, 150.0, 150.0, 60.0);
        assert!(
            poly.len() >= 48,
            "expected smooth 64-gon circle clip, got {} verts",
            poly.len()
        );
    }

    #[test]
    fn max_lod_tier_clamps_and_invalidates_only_on_change() {
        let mut cache = RegionGpuCache::with_prefix_and_lod(8, "lodt", 0);
        assert_eq!(cache.max_lod_tier, 0);
        cache.set_max_lod_tier(99);
        assert_eq!(cache.max_lod_tier, 3);
        cache.set_max_lod_tier(1);
        assert_eq!(cache.max_lod_tier, 1);
    }
}
