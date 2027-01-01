//! Client-side terrain capture: chunk delta polling, surface chunk scanning, cave layer scanning,
//! player tracking, recent path footprints and the entity radar list.
use crate::compat::ClientCompat as _;

use mod_api::HostBlockStates;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use mod_api::{
    BlockState, ChunkDeltaCursor, ClientHost, EntityRef, Heightmap, LevelRef, LightLayer,
};

use crate::model::coords;
use crate::model::selection::{FULL_CAVE_LAYER, SURFACE_LAYER};
use crate::model::tile::{
    Cell, FLAG_CAVE, FLAG_GLOWING, OVERLAY_ICE, OVERLAY_LAVA, OVERLAY_NONE, OVERLAY_POWDER_SNOW,
    OVERLAY_STAINED_GLASS, OVERLAY_TINTED_GLASS, OVERLAY_WATER, OverlayLayer, TILE_CELLS, Tile,
};
use crate::store::MapStore;

/// Time budget for scanning chunks in one client tick.
const SCAN_BUDGET: Duration = Duration::from_micros(1500);
/// At most this many chunks scanned in one tick regardless of the clock.
const MAX_CHUNKS_PER_TICK: usize = 16;
/// Deltas are polled every this many ticks.
const DELTA_POLL_INTERVAL: u64 = 2;
/// Radar refresh interval in ticks.
const RADAR_INTERVAL: u64 = 1;
/// Footprints are recorded every this many ticks.
const FOOTPRINT_INTERVAL: u64 = 20;
/// How many recent path points are kept.
pub const MAX_FOOTPRINTS: usize = 64;
/// Radar search half-extent in blocks.
const RADAR_RADIUS: f64 = 128.0;
const SCAN_SURFACE: u8 = 1;
const SCAN_CAVE: u8 = 2;
const MAX_SCAN_RETRIES: u8 = 5;
const GLOWING_THRESHOLD: u8 = 8;
type FluidSlot = (usize, u8, i32, bool, Option<Arc<str>>, String, u8, u8);
type OverlayLayers = Vec<(Arc<str>, u8, u8, u8)>;
type IndexedOverlayLayers = (usize, OverlayLayers);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RadarCategory {
    Player,
    Hostile,
    Friendly,
    Item,
    Other,
}

#[derive(Clone, Debug)]
pub struct RadarDot {
    pub pos: [f64; 3],
    pub category: RadarCategory,
    pub name: Option<String>,
    pub entity: Option<EntityRef>,
    pub uuid: Option<u128>,
    pub kind_id: String,
    pub hidden: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct PlayerTrack {
    pub pos: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub entity: Option<EntityRef>,
    pub alive: bool,
}

#[derive(Clone)]
struct Prepared {
    state: Option<Arc<str>>,
    biome: String,
    height: i16,
    light: u8,
    block_light: u8,
    sky_light: u8,
    overlay: u8,
    depth: u8,
    glowing: bool,
    cave: bool,
    unknown: bool,
}

impl Prepared {
    fn unknown() -> Self {
        Self {
            state: None,
            biome: String::new(),
            height: 0,
            light: 0,
            block_light: 0,
            sky_light: 0,
            overlay: OVERLAY_NONE,
            depth: 0,
            glowing: false,
            cave: false,
            unknown: true,
        }
    }
}

#[derive(Default, Clone, Copy)]
struct StateClass {
    air: bool,
    invisible: bool,
    emission: bool,
    fluid: u8,
    waterlogged_solid: bool,
    skip_as_ground: bool,
}

pub struct Capture {
    pub level: Option<LevelRef>,
    pub dimension: String,
    cursor: Option<ChunkDeltaCursor>,
    loaded: HashSet<[i32; 2]>,
    pending: Vec<[i32; 2]>,
    pending_set: HashMap<[i32; 2], u8>,
    pending_retries: HashMap<[i32; 2], u8>,
    pending_unsorted: bool,
    /// The cave layer currently being scanned alongside the surface.
    pub active_layer: i32,
    /// The cave layer used for the last triggered rescan (avoids 1-block drift).
    scanned_layer: i32,
    /// Active cave mode scan depth in blocks.
    pub active_depth: u8,
    /// Whether the active dimension has skylight (false in the Nether/End).
    pub has_skylight: bool,
    pub min_y: i32,
    pub max_y: i32,
    pub logical_height: i32,
    pub player: Option<PlayerTrack>,
    pub footprints: Vec<[f64; 2]>,
    pub radar: Vec<RadarDot>,
    pub tick: u64,
    tick_counter: u64,
    last_radar_tick: u64,
    last_footprint_tick: u64,
    pub pending_death: Option<[i32; 3]>,
    /// Chunk bounds of every chunk scanned in this session: [min_x, max_x, min_z, max_z].
    pub known_bounds: Option<[i32; 4]>,
    state_names: HashMap<BlockState, Option<Arc<str>>>,
    class_cache: HashMap<String, StateClass>,
    /// Tracks the `(layer, depth)` last scanned for each loaded chunk so changing cave
    /// `Top Y` / `depth` only rescans chunks that are actually outdated.
    written_cave: HashMap<[i32; 2], (i32, u8)>,
    /// Cached `detect_cave_start` result keyed by `(player block [x,y,z], tick)` to avoid
    /// scanning 9 columns up to sky height every 3 ticks when the player hasn't moved.
    cave_detect_cache: Option<([i32; 3], u64, Option<i32>)>,
}

impl Default for Capture {
    fn default() -> Self {
        Self {
            level: None,
            dimension: String::new(),
            cursor: None,
            loaded: HashSet::new(),
            pending: Vec::new(),
            pending_set: HashMap::new(),
            pending_retries: HashMap::new(),
            pending_unsorted: false,
            active_layer: SURFACE_LAYER,
            scanned_layer: SURFACE_LAYER,
            active_depth: 30,
            has_skylight: true,
            min_y: -64,
            max_y: 320,
            logical_height: 384,
            player: None,
            footprints: Vec::new(),
            radar: Vec::new(),
            tick: 0,
            tick_counter: 0,
            last_radar_tick: 0,
            last_footprint_tick: 0,
            pending_death: None,
            known_bounds: None,
            state_names: HashMap::new(),
            class_cache: HashMap::new(),
            written_cave: HashMap::new(),
            cave_detect_cache: None,
        }
    }
}

impl Capture {
    pub fn reset(&mut self) {
        self.level = None;
        self.dimension.clear();
        self.cursor = None;
        self.loaded.clear();
        self.pending.clear();
        self.pending_set.clear();
        self.pending_retries.clear();
        self.pending_unsorted = false;
        self.scanned_layer = SURFACE_LAYER;
        self.has_skylight = true;
        self.min_y = -64;
        self.max_y = 320;
        self.logical_height = 384;
        self.player = None;
        self.footprints.clear();
        self.radar.clear();
        self.tick = 0;
        self.pending_death = None;
        self.known_bounds = None;
        self.state_names.clear();
        self.class_cache.clear();
        self.written_cave.clear();
        self.cave_detect_cache = None;
    }

    pub fn start_level(&mut self, host: &dyn ClientHost, dimension: &str) {
        self.reset();
        self.dimension = dimension.to_owned();
        self.level = host
            .level(dimension)
            .or_else(|| host.client_session().client_level());
        if let Some(level) = self.level {
            if let Some((min_y, height)) = level.height(host) {
                self.min_y = min_y;
                self.max_y = min_y.saturating_add(height.max(1));
            }
            self.logical_height = level
                .logical_height(host)
                .unwrap_or(self.max_y - self.min_y)
                .max(1);
            self.has_skylight = level
                .dimension_type(host)
                .map(|d| d.has_skylight)
                .unwrap_or(true);
        }
        self.poll_deltas(host, true);
    }

    pub fn current_tick(&self) -> u64 {
        self.tick_counter
    }

    fn current_scan_mask(&self) -> u8 {
        if self.active_layer != SURFACE_LAYER {
            SCAN_SURFACE | SCAN_CAVE
        } else {
            SCAN_SURFACE
        }
    }

    pub fn on_chunk_load(&mut self, dimension: &str, chunk: [i32; 2]) {
        if dimension != self.dimension || self.level.is_none() {
            return;
        }
        self.loaded.insert(chunk);
        self.enqueue(chunk, self.current_scan_mask());
    }

    pub fn on_chunk_unload(&mut self, dimension: &str, chunk: [i32; 2]) {
        if dimension == self.dimension {
            self.loaded.remove(&chunk);
            self.written_cave.remove(&chunk);
            self.pending_retries.remove(&chunk);
        }
    }

    pub fn on_block_changed(&mut self, dimension: &str, pos: [i32; 3]) {
        if dimension != self.dimension || self.level.is_none() {
            return;
        }
        let chunk = [coords::chunk_of(pos[0]), coords::chunk_of(pos[2])];
        self.written_cave.remove(&chunk);
        self.pending_retries.remove(&chunk);
        self.enqueue(chunk, self.current_scan_mask());
        // Invalidate cave ceiling cache if a block changed near the player.
        if let Some((ppos, _, _)) = self.cave_detect_cache
            && (pos[0] - ppos[0]).abs() <= 2
            && (pos[2] - ppos[2]).abs() <= 2
        {
            self.cave_detect_cache = None;
        }
    }

    fn note_chunk(&mut self, chunk: [i32; 2]) {
        match self.known_bounds.as_mut() {
            Some(b) => {
                b[0] = b[0].min(chunk[0]);
                b[1] = b[1].max(chunk[0]);
                b[2] = b[2].min(chunk[1]);
                b[3] = b[3].max(chunk[1]);
            }
            None => self.known_bounds = Some([chunk[0], chunk[0], chunk[1], chunk[1]]),
        }
    }

    fn enqueue(&mut self, chunk: [i32; 2], mask: u8) {
        if mask == 0 {
            return;
        }
        if let Some(existing) = self.pending_set.get_mut(&chunk) {
            *existing |= mask;
        } else {
            self.pending_set.insert(chunk, mask);
            self.pending.push(chunk);
            self.pending_unsorted = true;
        }
    }

    /// Re-queue every loaded chunk (e.g. after a resource reload or cave layer change).
    pub fn requeue_all(&mut self) {
        self.pending.clear();
        self.pending_set.clear();
        self.pending_retries.clear();
        self.written_cave.clear();
        let mask = self.current_scan_mask();
        for chunk in &self.loaded {
            self.pending_set.insert(*chunk, mask);
            self.pending.push(*chunk);
        }
        self.pending_unsorted = true;
    }

    /// Set the active cave layer and depth (`low_y = max(min_y, layer + 1 - depth)`).
    /// When `force` is true (manual `Top Y` / mode / depth change), any change re-scans
    /// immediately; otherwise tiny 1-block auto hops are skipped unless crossing a section
    /// boundary or moving at least 2 blocks relative to `scanned_layer`.
    pub fn set_layer_and_depth(&mut self, layer: i32, depth: u8, force: bool) {
        let prev_layer = self.active_layer;
        let prev_depth = self.active_depth;
        let base_layer = self.scanned_layer;
        let prev_key = coords::cave_layer_key(base_layer);
        let next_key = coords::cave_layer_key(layer);
        self.active_layer = layer;
        self.active_depth = depth.max(1);
        if layer == SURFACE_LAYER {
            self.scanned_layer = SURFACE_LAYER;
            return;
        }
        let need_rescan = force
            || prev_layer == SURFACE_LAYER
            || base_layer == SURFACE_LAYER
            || prev_key != next_key
            || prev_depth != self.active_depth
            || (layer != FULL_CAVE_LAYER
                && base_layer != FULL_CAVE_LAYER
                && layer.saturating_sub(base_layer).abs() >= 2);
        if need_rescan {
            self.scanned_layer = layer;
            let target = (layer, self.active_depth);
            for chunk in self.loaded.iter().copied() {
                if force || self.written_cave.get(&chunk) != Some(&target) {
                    if let Some(existing) = self.pending_set.get_mut(&chunk) {
                        *existing |= SCAN_CAVE;
                    } else {
                        self.pending_set.insert(chunk, SCAN_CAVE);
                        self.pending.push(chunk);
                    }
                }
            }
            self.pending_unsorted = true;
        }
    }

    pub fn poll_deltas(&mut self, host: &dyn ClientHost, full: bool) {
        let Some(level) = self.level else {
            return;
        };
        let since = if full { None } else { self.cursor };
        let Some(deltas) = host.level_chunk_deltas(level, since) else {
            return;
        };
        self.cursor = Some(deltas.cursor);
        let mask = self.current_scan_mask();
        if deltas.full {
            let mut seen = HashSet::with_capacity(deltas.changes.len());
            for delta in &deltas.changes {
                if delta.loaded {
                    seen.insert(delta.pos);
                    self.loaded.insert(delta.pos);
                    self.enqueue(delta.pos, mask);
                }
            }
            // Drop queued chunks no longer loaded.
            self.pending.retain(|c| seen.contains(c));
            self.pending_set.retain(|c, _| seen.contains(c));
            self.pending_retries.retain(|c, _| seen.contains(c));
            self.loaded.retain(|c| seen.contains(c));
            self.written_cave.retain(|c, _| seen.contains(c));
        } else {
            for delta in &deltas.changes {
                if delta.loaded {
                    self.loaded.insert(delta.pos);
                    self.enqueue(delta.pos, mask);
                } else {
                    self.loaded.remove(&delta.pos);
                    self.written_cave.remove(&delta.pos);
                    self.pending_retries.remove(&delta.pos);
                }
            }
        }
    }

    /// Smooth, partial-tick interpolated player/camera pose for per-frame HUD rendering
    /// (minimap scrolling/rotation and 3D world markers at full monitor refresh rate instead of
    /// stepping at 20 TPS).
    pub fn interpolated_player(&self, host: &dyn ClientHost) -> Option<(PlayerTrack, f32)> {
        let base = self.player?;
        let cam_snap = host.camera();
        let partial = cam_snap
            .as_ref()
            .map(|c| c.partial_tick.clamp(0.0, 1.0))
            .unwrap_or(1.0);
        let cam_entity = host.camera_entity().or(base.entity);
        let pos = cam_entity
            .and_then(|e| e.position_at(host, partial).or_else(|| e.position(host)))
            .or_else(|| cam_snap.as_ref().map(|c| c.position))
            .unwrap_or(base.pos);
        let (yaw, pitch) = if let Some(ref c) = cam_snap {
            (c.yaw, c.pitch)
        } else if let Some(e) = cam_entity {
            let cur = e.rotation(host).unwrap_or([base.yaw, base.pitch]);
            if let Some(prev) = e.previous_rotation(host) {
                let mut dyaw = (cur[0] - prev[0]) % 360.0;
                if dyaw > 180.0 {
                    dyaw -= 360.0;
                } else if dyaw < -180.0 {
                    dyaw += 360.0;
                }
                (
                    prev[0] + dyaw * partial,
                    prev[1] + (cur[1] - prev[1]) * partial,
                )
            } else {
                (cur[0], cur[1])
            }
        } else {
            (base.yaw, base.pitch)
        };
        Some((
            PlayerTrack {
                pos,
                yaw,
                pitch,
                ..base
            },
            partial,
        ))
    }

    pub fn update_player(&mut self, host: &dyn ClientHost) -> Option<PlayerTrack> {
        let player = host.local_player()?;
        let entity = player.entity();
        let cam = host.camera_entity().unwrap_or(entity);
        let pos = cam.position(host).or_else(|| entity.position(host))?;
        let rotation = cam
            .rotation(host)
            .or_else(|| entity.rotation(host))
            .unwrap_or([0.0, 0.0]);
        let snapshot = host.client_living_snapshot(entity);
        let alive = snapshot.as_ref().and_then(|s| s.alive).unwrap_or(true);
        let was_alive = self.player.map(|old| old.alive).unwrap_or(true);
        let track = PlayerTrack {
            pos,
            yaw: rotation[0],
            pitch: rotation[1],
            entity: Some(entity),
            alive,
        };
        if was_alive && !track.alive {
            let old = self.player.unwrap_or(track);
            self.pending_death = Some([
                old.pos[0].floor() as i32,
                old.pos[1].floor() as i32,
                old.pos[2].floor() as i32,
            ]);
        }
        self.player = Some(track);
        Some(track)
    }

    /// One client tick's capture work: player tracking, delta polling, budgeted chunk scanning,
    /// radar and footprints. Returns true when any chunk was scanned or saved state changed.
    pub fn tick(
        &mut self,
        host: &dyn ClientHost,
        store: &mut MapStore,
        radar_names: bool,
        radar_hide_invisible: bool,
        radar_mask: u8,
        radar_height_limit: f64,
    ) -> bool {
        self.tick_counter = self.tick_counter.wrapping_add(1);
        self.update_player(host);
        let Some(level) = self.level else {
            return false;
        };
        if self.tick_counter.is_multiple_of(DELTA_POLL_INTERVAL) {
            self.poll_deltas(host, false);
        }
        let mut did_work = false;

        // Nearest-first ordering: sort descending so `pop()` takes the closest chunk. Re-sort
        // only when the pending set actually changed.
        if self.pending_unsorted && self.pending.len() > 1 {
            let player_chunk = self
                .player
                .map(|p| {
                    (
                        coords::chunk_of(p.pos[0].floor() as i32),
                        coords::chunk_of(p.pos[2].floor() as i32),
                    )
                })
                .unwrap_or((0, 0));
            self.pending.sort_by_key(|c| {
                let dx = (c[0] - player_chunk.0).abs().min(10_000);
                let dz = (c[1] - player_chunk.1).abs().min(10_000);
                -((dx * dx + dz * dz) as i64)
            });
            self.pending_unsorted = false;
        } else if self.pending.len() <= 1 {
            self.pending_unsorted = false;
        }

        let start = Instant::now();
        let mut scanned = 0usize;
        let mut retry_later: Vec<([i32; 2], u8)> = Vec::new();
        while scanned < MAX_CHUNKS_PER_TICK && start.elapsed() < SCAN_BUDGET {
            let Some(chunk) = self.pending.pop() else {
                break;
            };
            let mask = self.pending_set.remove(&chunk).unwrap_or(0);
            if mask == 0 || !self.loaded.contains(&chunk) {
                self.pending_retries.remove(&chunk);
                continue;
            }
            if mask & SCAN_SURFACE != 0 {
                let ok = scan_surface_chunk(
                    host,
                    store,
                    level,
                    &mut self.state_names,
                    self.min_y,
                    self.max_y,
                    chunk[0],
                    chunk[1],
                );
                if !ok {
                    let tries = self.pending_retries.entry(chunk).or_insert(0);
                    if *tries < MAX_SCAN_RETRIES {
                        *tries += 1;
                        retry_later.push((chunk, mask));
                    } else {
                        self.pending_retries.remove(&chunk);
                    }
                    continue;
                }
            }
            let cave_ok = if mask & SCAN_CAVE != 0 && self.active_layer != SURFACE_LAYER {
                scan_cave_chunk(
                    host,
                    store,
                    &mut self.class_cache,
                    CaveScanParams {
                        level,
                        layer: self.active_layer,
                        cave_depth: self.active_depth,
                        has_skylight: self.has_skylight,
                        min_y: self.min_y,
                        max_y: self.max_y,
                        chunk,
                    },
                )
            } else {
                true
            };
            if !cave_ok {
                let tries = self.pending_retries.entry(chunk).or_insert(0);
                if *tries < MAX_SCAN_RETRIES {
                    *tries += 1;
                    retry_later.push((chunk, SCAN_CAVE));
                } else {
                    self.pending_retries.remove(&chunk);
                }
                continue;
            }
            self.pending_retries.remove(&chunk);
            if mask & SCAN_CAVE != 0 && self.active_layer != SURFACE_LAYER {
                self.written_cave
                    .insert(chunk, (self.active_layer, self.active_depth));
            }
            self.note_chunk(chunk);
            scanned += 1;
            did_work = true;
        }
        for (chunk, retry_mask) in retry_later {
            if self.loaded.contains(&chunk) {
                self.enqueue(chunk, retry_mask);
            }
        }

        if self.tick_counter.wrapping_sub(self.last_radar_tick) >= RADAR_INTERVAL {
            self.last_radar_tick = self.tick_counter;
            self.update_radar(
                host,
                level,
                radar_names,
                radar_hide_invisible,
                radar_mask,
                radar_height_limit,
            );
        }
        if self.tick_counter.is_multiple_of(FOOTPRINT_INTERVAL)
            && let Some(track) = self.player
            && self.tick_counter.wrapping_sub(self.last_footprint_tick) >= FOOTPRINT_INTERVAL
        {
            self.last_footprint_tick = self.tick_counter;
            self.footprints.push([track.pos[0], track.pos[2]]);
            if self.footprints.len() > MAX_FOOTPRINTS {
                let excess = self.footprints.len() - MAX_FOOTPRINTS;
                self.footprints.drain(..excess);
            }
        }
        self.tick = self.tick_counter;
        did_work
    }

    fn update_radar(
        &mut self,
        host: &dyn ClientHost,
        level: LevelRef,
        want_names: bool,
        hide_invisible: bool,
        radar_mask: u8,
        height_limit: f64,
    ) {
        if radar_mask == 0 {
            self.radar.clear();
            return;
        }
        let Some(track) = self.player else {
            self.radar.clear();
            return;
        };
        let center = track.pos;
        let half_y = height_limit.max(64.0) + 4.0;
        let entities = level.entities_in(
            host,
            [
                center[0] - RADAR_RADIUS,
                center[1] - half_y,
                center[2] - RADAR_RADIUS,
            ],
            [
                center[0] + RADAR_RADIUS,
                center[1] + half_y,
                center[2] + RADAR_RADIUS,
            ],
        );
        let mut dots = std::mem::take(&mut self.radar);
        dots.clear();
        if let Some(list) = entities {
            for entity in list {
                if Some(entity) == track.entity {
                    continue;
                }
                let kind_id = entity.kind(host).map(|k| k.id(host)).unwrap_or_default();
                let category = classify_entity(host, entity, &kind_id);
                let cat_bit = match category {
                    RadarCategory::Player => 1u8,
                    RadarCategory::Hostile => 2u8,
                    RadarCategory::Friendly => 4u8,
                    RadarCategory::Item => 8u8,
                    RadarCategory::Other => 16u8,
                };
                if radar_mask & cat_bit == 0 {
                    continue;
                }
                let Some(pos) = entity.position(host) else {
                    continue;
                };
                let name = if want_names { entity.name(host) } else { None };
                let uuid = if category == RadarCategory::Player {
                    entity.known_uuid(host)
                } else {
                    None
                };
                let hidden = if hide_invisible {
                    entity.is_invisible(host).unwrap_or(false)
                } else {
                    false
                };
                dots.push(RadarDot {
                    pos,
                    category,
                    name,
                    entity: Some(entity),
                    uuid,
                    kind_id,
                    hidden,
                });
            }
        }
        let rank = |c: RadarCategory| match c {
            RadarCategory::Other => 0,
            RadarCategory::Item => 1,
            RadarCategory::Friendly => 2,
            RadarCategory::Hostile => 3,
            RadarCategory::Player => 4,
        };
        // Sort by category priority and then stable entity id (never distance to player) so
        // overlapping icons keep consistent Z-order and never flicker/swap as the player moves.
        dots.sort_by(|a, b| {
            rank(a.category)
                .cmp(&rank(b.category))
                .then_with(|| {
                    let ida = a.entity.map(|e| e.id()).unwrap_or(u32::MAX);
                    let idb = b.entity.map(|e| e.id()).unwrap_or(u32::MAX);
                    ida.cmp(&idb)
                })
                .then_with(|| a.kind_id.cmp(&b.kind_id))
        });
        self.radar = dots;
    }

    /// Take the position of a death that happened since the last call.
    pub fn take_death_position(&mut self) -> Option<[i32; 3]> {
        self.pending_death.take()
    }

    /// Can a cave map be shown here? Look for a 3×3 roof above the player: reject when any column
    /// has full sky light, bound the scan by the world-surface heightmap, and accept only when
    /// every roof column finds a solid, non-transparent block.
    pub fn detect_cave_start(&mut self, host: &dyn ClientHost, level: LevelRef) -> Option<i32> {
        let track = self.player?;
        let x = track.pos[0].floor() as i32;
        let y = (track.pos[1].floor() as i32).saturating_add(1);
        let z = track.pos[2].floor() as i32;
        if y < self.min_y || y > self.max_y {
            return None;
        }
        let key_pos = [x, y, z];
        if let Some((cached_pos, cached_tick, cached_res)) = self.cave_detect_cache
            && cached_pos == key_pos
            && self.tick_counter.wrapping_sub(cached_tick) < 20
        {
            return cached_res;
        }
        let mut columns = Vec::with_capacity(9);
        for dz in -1..=1 {
            for dx in -1..=1 {
                columns.push((x + dx, z + dz));
            }
        }
        for &(cx, cz) in &columns {
            let sky = level
                .brightness(host, LightLayer::Sky, [cx, y, cz])
                .unwrap_or(0);
            if sky >= 15 {
                self.cave_detect_cache = Some((key_pos, self.tick_counter, None));
                return None;
            }
        }
        let Ok(surface) = host.client_surface_columns(&columns, Heightmap::WorldSurface) else {
            return None;
        };
        if surface.len() != columns.len() {
            return None;
        }
        let default_cave_start = y + 3;
        let mut potential = None;
        for (i, &(cx, cz)) in columns.iter().enumerate() {
            let Some(col) = surface.get(i).and_then(|entry| entry.as_ref()) else {
                self.cave_detect_cache = Some((key_pos, self.tick_counter, None));
                return None;
            };
            let top = (col.height - 1).min(self.max_y - 1);
            if top < self.min_y {
                self.cave_detect_cache = Some((key_pos, self.tick_counter, None));
                return None;
            }
            let mut roof = None;
            for yy in y..=top {
                let Some(state) = level.block_state(host, [cx, yy, cz]) else {
                    continue;
                };
                if host.block_states().is_air(state).unwrap_or(true) {
                    continue;
                }
                let name = state_name(host, state, &mut self.state_names);
                let name_str = name.as_deref().unwrap_or("");
                let base = name_str.split('[').next().unwrap_or("");
                let skipped = base == "minecraft:barrier"
                    || base == "minecraft:leaves"
                    || base.ends_with("_leaves")
                    || fluid_kind(name_str) != OVERLAY_NONE
                    || invisible_block(name_str)
                    || is_short_block(name_str)
                    || base == "minecraft:ice"
                    || base == "minecraft:frosted_ice";
                if skipped {
                    continue;
                }
                // Accept non-transparent, non-fluid, non-leaf solid/partial roofs (slabs, stairs,
                // trapdoors, etc.), not only full opaque cubes (`is_solid_render`).
                roof = Some(yy);
                break;
            }
            let Some(roof_y) = roof else {
                self.cave_detect_cache = Some((key_pos, self.tick_counter, None));
                return None;
            };
            if cx == x && cz == z {
                potential = Some(roof_y.min(default_cave_start));
            }
        }
        self.cave_detect_cache = Some((key_pos, self.tick_counter, potential));
        potential
    }
}

fn is_friendly_non_animal(kind_id: &str) -> bool {
    let bare = kind_id.strip_prefix("minecraft:").unwrap_or(kind_id);
    matches!(
        bare,
        "villager"
            | "wandering_trader"
            | "iron_golem"
            | "snow_golem"
            | "copper_golem"
            | "squid"
            | "glow_squid"
            | "dolphin"
            | "cod"
            | "salmon"
            | "pufferfish"
            | "tropical_fish"
            | "tadpole"
            | "bat"
            | "allay"
            | "nautilus"
            | "happy_ghast"
            | "axolotl"
            | "turtle"
            | "frog"
            | "camel"
            | "sniffer"
            | "armadillo"
            | "parrot"
    )
}

fn classify_entity(host: &dyn ClientHost, entity: EntityRef, kind_id: &str) -> RadarCategory {
    if kind_id == "minecraft:player" {
        return RadarCategory::Player;
    }
    if kind_id == "minecraft:item" || host.item_entity(entity).is_some() {
        return RadarCategory::Item;
    }
    if host.entity_type_is_enemy(kind_id) {
        return RadarCategory::Hostile;
    }
    if host.entity_type_is_animal(kind_id) || is_friendly_non_animal(kind_id) {
        return RadarCategory::Friendly;
    }
    RadarCategory::Other
}

fn fluid_kind(name: &str) -> u8 {
    let base = name.split('[').next().unwrap_or(name);
    match base {
        "minecraft:water"
        | "minecraft:kelp"
        | "minecraft:kelp_plant"
        | "minecraft:seagrass"
        | "minecraft:tall_seagrass"
        | "minecraft:bubble_column" => OVERLAY_WATER,
        "minecraft:lava" => OVERLAY_LAVA,
        "minecraft:powder_snow" => OVERLAY_POWDER_SNOW,
        "minecraft:ice" | "minecraft:frosted_ice" => OVERLAY_ICE,
        "minecraft:tinted_glass" => OVERLAY_TINTED_GLASS,
        _ if base.ends_with("_stained_glass") || base.ends_with("_stained_glass_pane") => {
            OVERLAY_STAINED_GLASS
        }
        _ if name.contains("waterlogged=true") => OVERLAY_WATER,
        _ => OVERLAY_NONE,
    }
}

fn is_waterlogged_solid(name: &str) -> bool {
    if !name.contains("waterlogged=true") {
        return false;
    }
    let base = name.split('[').next().unwrap_or(name);
    !matches!(
        base,
        "minecraft:water"
            | "minecraft:kelp"
            | "minecraft:kelp_plant"
            | "minecraft:seagrass"
            | "minecraft:tall_seagrass"
            | "minecraft:bubble_column"
            | "minecraft:air"
            | "minecraft:cave_air"
            | "minecraft:void_air"
    )
}

fn push_coalesced_layer(stack: &mut OverlayLayers, name: Arc<str>, kind: u8, light: u8) {
    if kind == OVERLAY_NONE {
        return;
    }
    if let Some(last) = stack.last_mut()
        && last.1 == kind
    {
        last.3 = last.3.saturating_add(1);
        return;
    }
    if stack.len() < crate::model::tile::MAX_STACKED_OVERLAYS {
        stack.push((name, kind, light.min(15), 1));
    }
}

fn build_overlay_layers(
    region: &mut crate::model::region::RegionData,
    stack: OverlayLayers,
) -> Vec<OverlayLayer> {
    let mut out = Vec::with_capacity(stack.len());
    for (sname, kind, light, depth) in stack.into_iter().rev() {
        let sidx = region.intern_block(&sname);
        out.push(OverlayLayer {
            state: sidx,
            kind,
            depth: depth.max(1),
            light: light.min(15),
        });
    }
    out
}

fn state_name(
    host: &dyn ClientHost,
    state: BlockState,
    cache: &mut HashMap<BlockState, Option<Arc<str>>>,
) -> Option<Arc<str>> {
    if let Some(found) = cache.get(&state) {
        return found.clone();
    }
    let name = host
        .block_state_string(state)
        .map(|name| Arc::from(name.as_str()));
    cache.insert(state, name.clone());
    name
}

fn invisible_block(name: &str) -> bool {
    let base = name.split('[').next().unwrap_or(name);
    matches!(
        base,
        "minecraft:air"
            | "minecraft:cave_air"
            | "minecraft:void_air"
            | "minecraft:barrier"
            | "minecraft:structure_void"
            | "minecraft:light"
            | "minecraft:torch"
            | "minecraft:wall_torch"
            | "minecraft:soul_torch"
            | "minecraft:soul_wall_torch"
            | "minecraft:redstone_torch"
            | "minecraft:redstone_wall_torch"
            | "minecraft:short_grass"
            | "minecraft:tall_grass"
            | "minecraft:fern"
            | "minecraft:large_fern"
            | "minecraft:glass"
            | "minecraft:glass_pane"
    )
}

/// Blocks whose shape is at most a quarter block tall: treated as one block lower for slope and
/// depth shading (carpets, thin snow, redstone, rails, pressure plates).
fn is_short_block(name: &str) -> bool {
    let base = name.split('[').next().unwrap_or(name);
    if base.ends_with("_carpet")
        || base == "minecraft:moss_carpet"
        || base == "minecraft:pale_moss_carpet"
    {
        return true;
    }
    if base == "minecraft:snow" || base == "minecraft:snow_layer" {
        return !name.contains("layers=") || name.contains("layers=1]");
    }
    base.ends_with("_pressure_plate")
        || base == "minecraft:redstone_wire"
        || base == "minecraft:tripwire"
        || base == "minecraft:lily_pad"
        || base.ends_with("_rail")
        || base == "minecraft:rail"
        || base == "minecraft:candle"
}

#[allow(clippy::too_many_arguments)]
fn scan_surface_chunk(
    host: &dyn ClientHost,
    store: &mut MapStore,
    level: LevelRef,
    state_names: &mut HashMap<BlockState, Option<Arc<str>>>,
    min_y: i32,
    max_y: i32,
    cx: i32,
    cz: i32,
) -> bool {
    if host.chunk(level, [cx, cz]).is_none() {
        return false;
    }
    let mut columns = Vec::with_capacity(TILE_CELLS);
    for z in 0..16 {
        for x in 0..16 {
            columns.push((cx * 16 + x, cz * 16 + z));
        }
    }
    // Start at the highest non-air block (WORLD_SURFACE), so flowers and snow layers show up, and
    // skip invisible blocks (short grass, torches, glass) downward.
    let Ok(surface) = host.client_surface_columns(&columns, Heightmap::WorldSurface) else {
        return false;
    };
    if surface.len() != TILE_CELLS || surface.iter().all(|e| e.is_none()) {
        return false;
    }

    let max_steps = max_y.saturating_sub(min_y).max(256);
    let mut prepared: Vec<Prepared> = Vec::with_capacity(TILE_CELLS);
    let mut fluid_slots: Vec<FluidSlot> = Vec::new();
    let mut surface_overlays: Vec<IndexedOverlayLayers> = Vec::new();
    for (i, entry) in surface.into_iter().enumerate() {
        let Some(col) = entry else {
            prepared.push(Prepared::unknown());
            continue;
        };
        let wx = cx * 16 + (i % 16) as i32;
        let wz = cz * 16 + (i / 16) as i32;
        let mut y = col.height.saturating_sub(1);
        let mut state = col.block;
        let mut name = state_name(host, state, state_names);
        let mut biome = col.biome;
        let mut sky_light = col.sky_light.min(15);
        let mut block_light = col.block_light.min(15);
        let mut steps = 0;
        let mut descended = false;
        while (host.block_states().is_air(state).unwrap_or(false)
            || name.as_deref().map(invisible_block).unwrap_or(true))
            && steps < max_steps
            && y > min_y
        {
            steps += 1;
            let Some(lower) = level.block_state(host, [wx, y - 1, wz]) else {
                break;
            };
            y -= 1;
            state = lower;
            descended = true;
            if host.block_states().is_air(state).unwrap_or(false) {
                name = None;
                continue;
            }
            name = state_name(host, state, state_names);
        }
        if host.block_states().is_air(state).unwrap_or(false) || name.is_none() {
            prepared.push(Prepared::unknown());
            continue;
        }
        // Always query sky & block light directly above the final visible block so surface
        // lighting is accurate even without descending (e.g. flat grass under open sky).
        sky_light = level
            .brightness(host, LightLayer::Sky, [wx, y.saturating_add(1), wz])
            .map(|v| v.clamp(0, 15) as u8)
            .unwrap_or(sky_light);
        block_light = level
            .brightness(host, LightLayer::Block, [wx, y.saturating_add(1), wz])
            .map(|v| v.clamp(0, 15) as u8)
            .unwrap_or(block_light);
        if descended && let Some(updated) = level.client_biome(host, [wx, y, wz]) {
            biome = updated;
        }
        let emission = host.block_states().light_emission(state).unwrap_or(0) >= GLOWING_THRESHOLD;
        let name_str = name.as_deref().unwrap_or("");
        if is_waterlogged_solid(name_str) {
            prepared.push(Prepared {
                state: name,
                biome,
                height: clamp_height(y),
                light: sky_light.max(block_light).min(15),
                block_light: block_light.min(15),
                sky_light: sky_light.min(15),
                overlay: OVERLAY_WATER,
                depth: 1,
                glowing: emission,
                cave: false,
                unknown: false,
            });
            continue;
        }
        let kind = fluid_kind(name_str);
        if kind != OVERLAY_NONE {
            // Walk downward through stacked translucent blocks (ice/stained glass), air gaps and
            // deep water until reaching real solid ground.
            if matches!(
                kind,
                OVERLAY_ICE | OVERLAY_STAINED_GLASS | OVERLAY_TINTED_GLASS
            ) {
                let mut stack: OverlayLayers = Vec::new();
                let mut cur_y = y;
                let mut cur_state = state;
                let mut cur_name = name.clone();
                let mut cur_kind = kind;
                let mut depth_steps = 0i32;
                let mut water_depth = 0u8;
                while depth_steps < max_steps && cur_y > min_y {
                    if cur_kind != OVERLAY_NONE {
                        let cur_is_wl_solid = cur_name.as_deref().is_some_and(is_waterlogged_solid);
                        let bl = level
                            .brightness(host, LightLayer::Block, [wx, cur_y.saturating_add(1), wz])
                            .unwrap_or(block_light as i32)
                            .clamp(0, 15) as u8;
                        if cur_kind == OVERLAY_WATER {
                            water_depth = water_depth.saturating_add(1);
                        }
                        if let Some(ref cn) = cur_name {
                            push_coalesced_layer(&mut stack, cn.clone(), cur_kind, bl);
                        }
                        if cur_is_wl_solid {
                            break;
                        }
                    } else if !host.block_states().is_air(cur_state).unwrap_or(false)
                        && cur_name.as_deref().is_some_and(|n| !invisible_block(n))
                    {
                        break;
                    }
                    depth_steps += 1;
                    let Some(lower) = level.block_state(host, [wx, cur_y - 1, wz]) else {
                        break;
                    };
                    cur_y -= 1;
                    cur_state = lower;
                    if host.block_states().is_air(cur_state).unwrap_or(false) {
                        cur_name = None;
                        cur_kind = OVERLAY_NONE;
                        continue;
                    }
                    cur_name = state_name(host, cur_state, state_names);
                    cur_kind = cur_name.as_deref().map(fluid_kind).unwrap_or(OVERLAY_NONE);
                }
                let hit_solid = !host.block_states().is_air(cur_state).unwrap_or(false)
                    && cur_name.as_deref().is_some_and(|n| {
                        !invisible_block(n)
                            && (fluid_kind(n) == OVERLAY_NONE || is_waterlogged_solid(n))
                    });
                let base_name = if hit_solid {
                    cur_name.clone()
                } else {
                    name.clone()
                };
                let em = if hit_solid {
                    host.block_states().light_emission(cur_state).unwrap_or(0) >= GLOWING_THRESHOLD
                } else {
                    emission
                };
                if !stack.is_empty() {
                    surface_overlays.push((i, stack));
                }
                prepared.push(Prepared {
                    state: base_name,
                    biome,
                    height: clamp_height(y),
                    light: sky_light.max(block_light).min(15),
                    block_light: block_light.min(15),
                    sky_light: sky_light.min(15),
                    overlay: if hit_solid && water_depth > 0 {
                        OVERLAY_WATER
                    } else if hit_solid {
                        OVERLAY_NONE
                    } else {
                        kind
                    },
                    depth: water_depth.max(if hit_solid { 0 } else { 1 }),
                    glowing: em,
                    cave: false,
                    unknown: false,
                });
                continue;
            }
            fluid_slots.push((i, kind, y, emission, name, biome, sky_light, block_light));
            prepared.push(Prepared::unknown());
            continue;
        }
        let height_y = y - if is_short_block(name_str) { 1 } else { 0 };
        prepared.push(Prepared {
            state: name,
            biome,
            height: clamp_height(height_y),
            light: sky_light.max(block_light).min(15),
            block_light: block_light.min(15),
            sky_light: sky_light.min(15),
            overlay: OVERLAY_NONE,
            depth: 0,
            glowing: emission,
            cave: false,
            unknown: false,
        });
    }

    if !fluid_slots.is_empty() {
        let floor_columns: Vec<(i32, i32)> =
            fluid_slots.iter().map(|slot| columns[slot.0]).collect();
        let floors = host
            .client_surface_columns(&floor_columns, Heightmap::OceanFloor)
            .ok();
        for (j, (i, kind, surface_top, emission, fluid_name, biome, sky_light, block_light)) in
            fluid_slots.into_iter().enumerate()
        {
            let (wx, wz) = columns[i];
            let light = sky_light.max(block_light).min(15);
            let block_light = block_light.min(15);
            let sky_light = sky_light.min(15);
            let floor = floors
                .as_ref()
                .and_then(|list| list.get(j))
                .and_then(|entry| entry.as_ref());
            let (base_name, depth, floor_emission) = match floor {
                Some(floor_col) => {
                    let floor_is_air = host.block_states().is_air(floor_col.block).unwrap_or(false);
                    let floor_top = floor_col.height.saturating_sub(1);
                    if floor_is_air {
                        (fluid_name.clone(), 1, emission)
                    } else if floor_top >= surface_top {
                        // OceanFloor stopped on glass/barrier/waterlogged block above the real
                        // floor; walk downward from just below the fluid surface.
                        let mut fy = surface_top;
                        let mut fstate = None;
                        let mut fname = None;
                        let mut walked = 0i32;
                        while walked < max_steps && fy > min_y {
                            walked += 1;
                            fy -= 1;
                            let Some(st) = level.block_state(host, [wx, fy, wz]) else {
                                break;
                            };
                            if host.block_states().is_air(st).unwrap_or(false) {
                                continue;
                            }
                            let n = state_name(host, st, state_names);
                            let ns = n.as_deref().unwrap_or("");
                            if invisible_block(ns)
                                || (fluid_kind(ns) != OVERLAY_NONE && !is_waterlogged_solid(ns))
                            {
                                continue;
                            }
                            fstate = Some(st);
                            fname = n;
                            break;
                        }
                        if let Some(st) = fstate {
                            let d = (surface_top - fy).clamp(1, 255) as u8;
                            let fem = host.block_states().light_emission(st).unwrap_or(0)
                                >= GLOWING_THRESHOLD;
                            (fname, d, fem)
                        } else {
                            (fluid_name.clone(), walked.clamp(1, 255) as u8, emission)
                        }
                    } else {
                        let fname = state_name(host, floor_col.block, state_names);
                        let depth = (surface_top - floor_top).clamp(1, 255) as u8;
                        let floor_emission = host
                            .block_states()
                            .light_emission(floor_col.block)
                            .unwrap_or(0)
                            >= GLOWING_THRESHOLD;
                        (fname, depth, floor_emission)
                    }
                }
                None => (None, 1, emission),
            };
            let base_name = base_name.or(fluid_name);
            prepared[i] = Prepared {
                state: base_name,
                biome,
                height: clamp_height(surface_top),
                light,
                block_light,
                sky_light,
                overlay: kind,
                depth,
                glowing: floor_emission,
                cave: false,
                unknown: false,
            };
        }
    }

    if host.chunk(level, [cx, cz]).is_none() {
        return false;
    }
    store.write_tile(host, SURFACE_LAYER, cx, cz, move |region| {
        let mut tile = Tile::unknown();
        for (i, p) in prepared.into_iter().enumerate() {
            let x = i % 16;
            let z = i / 16;
            if p.unknown {
                tile.set(x, z, Cell::UNKNOWN);
                continue;
            }
            let state_idx = p
                .state
                .as_deref()
                .map(|s| region.intern_block(s))
                .unwrap_or(0);
            let biome_idx = region.intern_biome(&p.biome);
            let mut cell = Cell::new(state_idx, biome_idx, p.height, p.light)
                .with_block_light(p.block_light)
                .with_sky_light(p.sky_light)
                .with_overlay(p.overlay, p.depth);
            if p.glowing {
                cell.flags |= FLAG_GLOWING;
            }
            if p.cave {
                cell.flags |= FLAG_CAVE;
            }
            tile.set(x, z, cell);
        }
        for (idx, stack) in surface_overlays {
            tile.set_extra_overlays(idx, build_overlay_layers(region, stack));
        }
        tile
    })
}

fn clamp_height(h: i32) -> i16 {
    h.clamp(i16::MIN as i32, i16::MAX as i32) as i16
}

/// Pure cave-column state machine:
/// - In normal cave mode (`!full_cave`), start with `found_open_space = false` and ignore solid
///   ceiling blocks until hitting air or fluid.
/// - In full cave mode (`full_cave`), start with `found_open_space = true, awaiting_ceiling = true`:
///   skip sky air, enter the ground/bedrock roof on the first solid block, then skip rock until
///   hitting cave air.
#[derive(Clone, Copy, Debug)]
struct CaveColumnScanner {
    found_open_space: bool,
    awaiting_ceiling: bool,
    full_cave: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CaveStep {
    Skip,
    StartFluid,
    HitFloor,
}

impl CaveColumnScanner {
    fn new(full_cave: bool) -> Self {
        Self {
            found_open_space: full_cave,
            awaiting_ceiling: full_cave,
            full_cave,
        }
    }

    fn step(&mut self, air: bool, fluid: bool, invisible: bool) -> CaveStep {
        if fluid {
            if self.awaiting_ceiling {
                return CaveStep::Skip;
            }
            self.found_open_space = true;
            return CaveStep::StartFluid;
        }
        if air {
            self.found_open_space = true;
            return CaveStep::Skip;
        }
        if invisible {
            if !self.awaiting_ceiling {
                self.found_open_space = true;
            }
            return CaveStep::Skip;
        }
        if !self.found_open_space {
            return CaveStep::Skip;
        }
        if self.full_cave && self.awaiting_ceiling {
            self.awaiting_ceiling = false;
            self.found_open_space = false;
            return CaveStep::Skip;
        }
        CaveStep::HitFloor
    }
}

/// Read `(block_light, sky_light)` from the block directly above `(x, y, z)` (`y + 1`) so
/// solid cave floors are never stuck at light 0.
fn light_above(
    section_by_y: &HashMap<i32, &mod_api::SectionData>,
    x: usize,
    y: i32,
    z: usize,
    has_skylight: bool,
) -> (u8, u8) {
    let ya = y.saturating_add(1);
    let sec_y = ya.div_euclid(16);
    let ly = ya.rem_euclid(16) as usize;
    let idx = (ly << 8) | (z << 4) | x;
    if let Some(sec) = section_by_y.get(&sec_y).copied() {
        let block = nibble(&sec.block_light, idx).min(15);
        let sky = if has_skylight {
            nibble(&sec.sky_light, idx).min(15)
        } else {
            0
        };
        (block, sky)
    } else if has_skylight {
        // If no section exists at `sec_y`, inspect the nearest section above (omitted all-air
        // interior sections inherit sky light from above); above the top section is full sky light.
        let above = section_by_y
            .values()
            .copied()
            .filter(|s| s.y > sec_y)
            .min_by_key(|s| s.y);
        match above {
            Some(sec) => {
                let top_idx = (z << 4) | x; // ly = 0 of section directly above
                let sky = nibble(&sec.sky_light, top_idx).min(15);
                (0, sky)
            }
            None => (0, 15),
        }
    } else {
        (0, 0)
    }
}

/// Parameters for scanning a single chunk's cave layer.
#[derive(Clone, Copy)]
struct CaveScanParams {
    level: LevelRef,
    layer: i32,
    cave_depth: u8,
    has_skylight: bool,
    min_y: i32,
    max_y: i32,
    chunk: [i32; 2],
}

/// Scan one chunk's cached sections using cave layer rules (ceiling detection,
/// `cave_depth`, and `y + 1` lighting).
fn scan_cave_chunk(
    host: &dyn ClientHost,
    store: &mut MapStore,
    class_cache: &mut HashMap<String, StateClass>,
    params: CaveScanParams,
) -> bool {
    let CaveScanParams {
        level,
        layer,
        cave_depth,
        has_skylight,
        min_y,
        max_y,
        chunk: [cx, cz],
    } = params;
    let Some(chunk) = host.chunk(level, [cx, cz]) else {
        return false;
    };
    let Some(sections) = chunk.sections(host) else {
        return false;
    };
    let full_cave = layer == FULL_CAVE_LAYER;
    let max_top = max_y.saturating_sub(1).max(min_y);
    let top_y = if full_cave {
        max_top
    } else {
        layer.clamp(min_y, max_top)
    };
    let low_y = if full_cave {
        min_y
    } else {
        top_y
            .saturating_add(1)
            .saturating_sub(cave_depth.max(1) as i32)
            .max(min_y)
    };
    let top_sec = top_y.div_euclid(16);
    let low_sec = low_y.div_euclid(16);
    let section_by_y: HashMap<i32, &mod_api::SectionData> =
        sections.iter().map(|s| (s.y, s)).collect();
    // Build `Arc<str>` once per section palette entry rather than once per column.
    let section_arcs: HashMap<i32, Vec<Arc<str>>> = sections
        .iter()
        .filter(|s| s.y >= low_sec && s.y <= top_sec)
        .map(|s| {
            let arcs = s
                .block_palette
                .iter()
                .map(|n| Arc::from(n.as_str()))
                .collect();
            (s.y, arcs)
        })
        .collect();

    let mut prepared = vec![Prepared::unknown(); TILE_CELLS];
    let mut cave_overlays: Vec<IndexedOverlayLayers> = Vec::new();

    for z in 0..16usize {
        for x in 0..16usize {
            let mut scanner = CaveColumnScanner::new(full_cave);
            let mut overlay = OVERLAY_NONE;
            let mut depth = 0u8;
            let mut stack: OverlayLayers = Vec::new();
            let mut first_fluid: Option<(Arc<str>, i32, u8, u8, String)> = None;
            let mut base: Option<(Arc<str>, i32, u8, u8, u8, String)> = None;
            'sections: for sec_y in (low_sec..=top_sec).rev() {
                let Some(section) = section_by_y.get(&sec_y).copied() else {
                    // Omitted empty all-air section unlocks cave floor detection.
                    scanner.step(true, false, false);
                    continue;
                };
                let sec_bottom = section.y * 16;
                let sec_top = sec_bottom + 15;
                let from = top_y.min(sec_top);
                let to = low_y.max(sec_bottom);
                if from < to {
                    continue;
                }
                let palette_arcs = section_arcs.get(&sec_y);
                for y in (to..=from).rev() {
                    let ly = y - sec_bottom;
                    let idx = ((ly << 8) | ((z as i32) << 4) | (x as i32)) as usize;
                    let Some(state_idx) = section.blocks.get(idx).copied() else {
                        continue;
                    };
                    let Some(palette_name) = section.block_palette.get(state_idx as usize) else {
                        continue;
                    };
                    let sname_arc = || {
                        palette_arcs
                            .and_then(|v| v.get(state_idx as usize))
                            .cloned()
                            .unwrap_or_else(|| Arc::from(palette_name.as_str()))
                    };
                    let class = if let Some(c) = class_cache.get(palette_name) {
                        *c
                    } else {
                        let state = host.block_state_id(palette_name);
                        let class = match state {
                            Some(state) => {
                                let base = palette_name.split('[').next().unwrap_or(palette_name);
                                StateClass {
                                    air: host.block_states().is_air(state).unwrap_or(true),
                                    invisible: invisible_block(palette_name)
                                        || base == "minecraft:barrier",
                                    emission: host
                                        .block_states()
                                        .light_emission(state)
                                        .unwrap_or(0)
                                        >= GLOWING_THRESHOLD,
                                    fluid: fluid_kind(palette_name),
                                    waterlogged_solid: is_waterlogged_solid(palette_name),
                                    skip_as_ground: base == "minecraft:leaves"
                                        || base.ends_with("_leaves")
                                        || is_short_block(palette_name),
                                }
                            }
                            None => StateClass {
                                air: true,
                                invisible: true,
                                emission: false,
                                fluid: OVERLAY_NONE,
                                waterlogged_solid: false,
                                skip_as_ground: true,
                            },
                        };
                        class_cache.insert(palette_name.to_owned(), class);
                        class
                    };
                    if class.waterlogged_solid && !scanner.awaiting_ceiling {
                        let (bl, sl) = light_above(&section_by_y, x, y, z, has_skylight);
                        let sname = sname_arc();
                        let biome = section
                            .biomes
                            .get(
                                ((ly >> 2) << 4 | ((z as i32 >> 2) << 2) | (x as i32 >> 2))
                                    as usize,
                            )
                            .and_then(|bi| section.biome_palette.get(*bi as usize))
                            .cloned()
                            .unwrap_or_default();
                        if overlay == OVERLAY_NONE {
                            overlay = OVERLAY_WATER;
                            first_fluid = Some((sname.clone(), y, bl, sl, biome.clone()));
                            depth = 1;
                        } else if overlay == OVERLAY_WATER {
                            depth = depth.saturating_add(1);
                        }
                        push_coalesced_layer(&mut stack, sname.clone(), OVERLAY_WATER, bl);
                        let (block_light, sky_light) =
                            if let Some((_, _, fbl, fsl, _)) = &first_fluid {
                                (*fbl, *fsl)
                            } else {
                                (bl, sl)
                            };
                        base = Some((
                            sname,
                            y,
                            block_light.max(sky_light).min(15),
                            block_light.min(15),
                            sky_light.min(15),
                            biome,
                        ));
                        break 'sections;
                    }
                    match scanner.step(
                        class.air,
                        class.fluid != OVERLAY_NONE,
                        class.invisible || (scanner.awaiting_ceiling && class.skip_as_ground),
                    ) {
                        CaveStep::Skip => {}
                        CaveStep::StartFluid => {
                            let (bl, sl) = light_above(&section_by_y, x, y, z, has_skylight);
                            let sname = sname_arc();
                            if overlay == OVERLAY_NONE {
                                overlay = class.fluid;
                                let biome = section
                                    .biomes
                                    .get(
                                        ((ly >> 2) << 4 | ((z as i32 >> 2) << 2) | (x as i32 >> 2))
                                            as usize,
                                    )
                                    .and_then(|bi| section.biome_palette.get(*bi as usize))
                                    .cloned()
                                    .unwrap_or_default();
                                first_fluid = Some((sname.clone(), y, bl, sl, biome));
                                depth = 1;
                            } else if class.fluid == overlay {
                                depth = depth.saturating_add(1);
                            }
                            push_coalesced_layer(&mut stack, sname, class.fluid, bl);
                        }
                        CaveStep::HitFloor => {
                            let biome = section
                                .biomes
                                .get(
                                    ((ly >> 2) << 4 | ((z as i32 >> 2) << 2) | (x as i32 >> 2))
                                        as usize,
                                )
                                .and_then(|bi| section.biome_palette.get(*bi as usize))
                                .cloned()
                                .unwrap_or_default();
                            // If an overlay covers the floor, use the light above the fluid
                            // surface; otherwise read light directly above the floor.
                            let (block_light, sky_light) =
                                if let Some((_, _, fbl, fsl, _)) = &first_fluid {
                                    (*fbl, *fsl)
                                } else {
                                    light_above(&section_by_y, x, y, z, has_skylight)
                                };
                            let light = block_light.max(sky_light).min(15);
                            base = Some((
                                sname_arc(),
                                y,
                                light,
                                block_light.min(15),
                                sky_light.min(15),
                                biome,
                            ));
                            break 'sections;
                        }
                    }
                }
            }
            let has_extra = stack.len() > 1
                || stack.iter().any(|(_, k, _, _)| {
                    matches!(
                        *k,
                        OVERLAY_ICE | OVERLAY_STAINED_GLASS | OVERLAY_TINTED_GLASS
                    )
                });
            if let Some((name, y, light, block_light, sky_light, biome)) = base {
                let emission = class_cache.get(&*name).map(|c| c.emission).unwrap_or(false);
                let short = is_short_block(&name);
                // Store fluid surface Y when an overlay is present so cave lakes stay flat
                // and match surface mode & tile.rs documentation.
                let height_y = if let Some((_, fy, _, _, _)) = &first_fluid {
                    *fy
                } else {
                    y - if short { 1 } else { 0 }
                };
                prepared[z * 16 + x] = Prepared {
                    state: Some(name),
                    biome,
                    height: clamp_height(height_y),
                    light,
                    block_light,
                    sky_light,
                    overlay,
                    depth,
                    glowing: emission,
                    cave: true,
                    unknown: false,
                };
                if has_extra {
                    cave_overlays.push((z * 16 + x, stack));
                }
            } else if let Some((fname, fy, bl, sl, biome)) = first_fluid {
                // Deep underground lake/lava extending past `low_y`: keep the fluid visible.
                let emission = class_cache
                    .get(&*fname)
                    .map(|c| c.emission)
                    .unwrap_or(false);
                prepared[z * 16 + x] = Prepared {
                    state: Some(fname),
                    biome,
                    height: clamp_height(fy),
                    light: bl.max(sl).min(15),
                    block_light: bl.min(15),
                    sky_light: sl.min(15),
                    overlay,
                    depth: depth.max(1),
                    glowing: emission,
                    cave: true,
                    unknown: false,
                };
                if has_extra {
                    cave_overlays.push((z * 16 + x, stack));
                }
            }
        }
    }

    store.write_tile(
        host,
        crate::model::coords::cave_layer_key(layer),
        cx,
        cz,
        move |region| {
            let mut tile = Tile::unknown();
            tile.written_cave_start = layer;
            tile.written_cave_depth = cave_depth;
            for (i, p) in prepared.into_iter().enumerate() {
                let x = i % 16;
                let z = i / 16;
                if p.unknown {
                    tile.set(x, z, Cell::UNKNOWN);
                    continue;
                }
                let state_idx = p
                    .state
                    .as_deref()
                    .map(|s| region.intern_block(s))
                    .unwrap_or(0);
                let biome_idx = region.intern_biome(&p.biome);
                let mut cell = Cell::new(state_idx, biome_idx, p.height, p.light)
                    .with_block_light(p.block_light)
                    .with_sky_light(p.sky_light)
                    .with_overlay(p.overlay, p.depth);
                cell.flags |= FLAG_CAVE;
                if p.glowing {
                    cell.flags |= FLAG_GLOWING;
                }
                tile.set(x, z, cell);
            }
            for (idx, stack) in cave_overlays {
                tile.set_extra_overlays(idx, build_overlay_layers(region, stack));
            }
            tile
        },
    )
}

fn nibble(light: &Option<Vec<u8>>, idx: usize) -> u8 {
    let Some(bytes) = light else {
        return 0;
    };
    let Some(byte) = bytes.get(idx / 2).copied() else {
        return 0;
    };
    if idx.is_multiple_of(2) {
        byte & 0x0F
    } else {
        (byte >> 4) & 0x0F
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normal_cave_skips_solid_roof_and_finds_floor() {
        let mut s = CaveColumnScanner::new(false);
        // Solid stone roof at top_y must be skipped (never treated as cave floor).
        assert_eq!(s.step(false, false, false), CaveStep::Skip);
        assert_eq!(s.step(false, false, false), CaveStep::Skip);
        // Open cave air unlocks floor detection.
        assert_eq!(s.step(true, false, false), CaveStep::Skip);
        // Torch / invisible block inside cave air is skipped.
        assert_eq!(s.step(false, false, true), CaveStep::Skip);
        // First solid block after cave air is the cave floor.
        assert_eq!(s.step(false, false, false), CaveStep::HitFloor);
    }

    #[test]
    fn normal_cave_starting_in_fluid_hits_floor_underneath() {
        let mut s = CaveColumnScanner::new(false);
        assert_eq!(s.step(false, true, false), CaveStep::StartFluid);
        assert_eq!(s.step(false, true, false), CaveStep::StartFluid);
        assert_eq!(s.step(false, false, false), CaveStep::HitFloor);
    }

    #[test]
    fn normal_cave_solid_column_never_hits_floor() {
        let mut s = CaveColumnScanner::new(false);
        for _ in 0..32 {
            assert_eq!(s.step(false, false, false), CaveStep::Skip);
        }
    }

    #[test]
    fn full_cave_enters_ground_roof_before_finding_cave_floor() {
        let mut s = CaveColumnScanner::new(true);
        // Sky air above terrain.
        assert_eq!(s.step(true, false, false), CaveStep::Skip);
        // Surface ocean above ground is skipped while still waiting to enter ground.
        assert_eq!(s.step(false, true, false), CaveStep::Skip);
        // First solid block (surface / Nether bedrock roof) enters ground.
        assert_eq!(s.step(false, false, false), CaveStep::Skip);
        // Solid rock beneath roof is skipped.
        assert_eq!(s.step(false, false, false), CaveStep::Skip);
        // First cave air pocket unlocks floor detection.
        assert_eq!(s.step(true, false, false), CaveStep::Skip);
        // Underground water is recorded as overlay.
        assert_eq!(s.step(false, true, false), CaveStep::StartFluid);
        // Solid floor beneath underground water is recorded.
        assert_eq!(s.step(false, false, false), CaveStep::HitFloor);
    }

    #[test]
    fn light_above_crosses_section_boundary() {
        let mut bl = vec![0u8; 2048];
        let mut sl = vec![0u8; 2048];
        // In section y=1, local (2, 0, 3) => idx = (0 << 8) | (3 << 4) | 2 = 50 (even -> low nibble).
        bl[50 / 2] = 12;
        sl[50 / 2] = 9;
        let sections = [
            mod_api::SectionData {
                y: 0,
                block_light: Some(vec![0u8; 2048]),
                sky_light: Some(vec![0u8; 2048]),
                ..Default::default()
            },
            mod_api::SectionData {
                y: 1,
                block_light: Some(bl),
                sky_light: Some(sl),
                ..Default::default()
            },
        ];
        let section_by_y: HashMap<i32, &mod_api::SectionData> =
            sections.iter().map(|s| (s.y, s)).collect();
        assert_eq!(light_above(&section_by_y, 2, 15, 3, true), (12, 9));
        assert_eq!(light_above(&section_by_y, 2, 15, 3, false), (12, 0));
        // Above top section: full sky light when skylight is enabled.
        assert_eq!(light_above(&section_by_y, 2, 31, 3, true), (0, 15));
    }

    #[test]
    fn friendly_non_animals_and_waterlogged_helpers() {
        assert!(is_friendly_non_animal("minecraft:villager"));
        assert!(is_friendly_non_animal("minecraft:iron_golem"));
        assert!(is_friendly_non_animal("minecraft:allay"));
        assert!(!is_friendly_non_animal("minecraft:zombie"));
        assert!(!is_friendly_non_animal("minecraft:creeper"));

        assert_eq!(fluid_kind("minecraft:kelp"), OVERLAY_WATER);
        assert_eq!(fluid_kind("minecraft:kelp_plant"), OVERLAY_WATER);
        assert_eq!(fluid_kind("minecraft:seagrass"), OVERLAY_WATER);
        assert_eq!(fluid_kind("minecraft:bubble_column"), OVERLAY_WATER);
        assert!(is_waterlogged_solid("minecraft:chest[waterlogged=true]"));
        assert!(!is_waterlogged_solid("minecraft:kelp"));
    }

    #[test]
    fn cave_scanner_invisible_block_opens_space_when_not_awaiting_ceiling() {
        let mut s = CaveColumnScanner::new(false);
        assert_eq!(s.step(false, false, false), CaveStep::Skip); // roof
        assert_eq!(s.step(false, false, true), CaveStep::Skip); // torch / air-like invisible opens space
        assert_eq!(s.step(false, false, false), CaveStep::HitFloor);
    }
}
