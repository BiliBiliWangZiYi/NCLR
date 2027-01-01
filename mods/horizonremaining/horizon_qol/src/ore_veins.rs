//! Post-`underground_ores` native worldgen `FeatureType` (`horizon_qol:ore_veins`).
//!
//! Discovers naturally generated vanilla and modded ores in each chunk and reshapes them into
//! sinuous, branching, pinch-and-swell veins aligned to a deterministic world-space 3D
//! geological fracture field. Overlapping distinct ore families braid together while each ore
//! stays strictly clamped to its original vertical band.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::{Arc, RwLock};

use mod_api::{
    BlockKey, BlockState, BlockUpdateFlags, FeatureContext, FeatureError, FeatureType,
    HeightmapType, Identifier, ServerHost, TagKey,
};

use crate::ores::{
    HostKind, TAG_C_ORES, TAG_CUSTOM_ORES, TAG_DEEPSLATE_REPLACEABLES, TAG_END_STONES,
    TAG_FORGE_ORES, TAG_NETHER_REPLACEABLES, TAG_ORE_BLACKLIST, TAG_STONE_REPLACEABLES,
    VANILLA_ORE_TAGS, host_compatible, host_rock_kind_from_block_id, infer_variant_pair_ids,
    is_always_buried_ore, is_ore_id_fallback, is_vanilla_mega_vein_indicator,
    ore_family_from_block_id, ore_family_from_tags,
};
use crate::settings::RuntimeSettings;

/// Minimum cluster size above which vanilla `OreVeinifier` mega-veins are left untouched.
const MAX_SEED_CLUSTER_SIZE: usize = 40;

/// Maximum vertical gap between two clusters to be considered in the same thinning Y-band.
const THINNING_Y_BAND: i32 = 16;

/// Maximum vertical gap between distinct ore families to braid together.
const INTERTWINE_MAX_Y_GAP: i32 = 6;

/// Maximum horizontal centroid distance between distinct ore families to braid together.
const INTERTWINE_MAX_HORIZ_DIST: f32 = 12.0;

/// Wavelength (in blocks) of the smooth world-space geological fracture field.
const FRACTURE_WAVELENGTH: f32 = 32.0;

/// Settings snapshot consumed lock-free by worldgen worker threads.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OreVeinSettings {
    pub enabled: bool,
    pub richness: f32,
    pub thin_blobs: bool,
    pub intertwine_ores: bool,
    pub max_y_drift: i32,
    pub air_exposure_discard: f32,
    pub match_ore_suffix: bool,
}

impl Default for OreVeinSettings {
    fn default() -> Self {
        let rt = RuntimeSettings::default();
        Self::from_runtime(rt)
    }
}

impl OreVeinSettings {
    pub fn from_runtime(settings: RuntimeSettings) -> Self {
        Self {
            enabled: settings.ore_veins_enabled,
            richness: settings.ore_veins_richness as f32,
            thin_blobs: settings.ore_veins_thin_blobs,
            intertwine_ores: settings.ore_veins_intertwine_ores,
            max_y_drift: settings.ore_veins_max_y_drift,
            air_exposure_discard: settings.ore_veins_air_exposure_discard as f32,
            match_ore_suffix: settings.ore_veins_match_ore_suffix,
        }
    }
}

#[derive(Debug, Clone)]
pub struct OreCatalogEntry {
    pub family: String,
    pub stone_variant: Option<BlockKey>,
    pub deepslate_variant: Option<BlockKey>,
    pub always_buried: bool,
}

#[derive(Debug, Clone, Default)]
pub struct OreTagKeys {
    pub c_ores: Option<TagKey>,
    pub forge_ores: Option<TagKey>,
    pub custom_ores: Option<TagKey>,
    pub blacklist: Option<TagKey>,
    pub vanilla_ores: Vec<TagKey>,
    pub stone_replaceables: Option<TagKey>,
    pub deepslate_replaceables: Option<TagKey>,
    pub nether_replaceables: Option<TagKey>,
    pub end_stones: Option<TagKey>,
}

#[derive(Debug, Clone, Copy)]
pub struct HostRockFallbacks<S: Copy> {
    pub stone: Option<S>,
    pub deepslate: Option<S>,
    pub netherrack: Option<S>,
    pub end_stone: Option<S>,
}

impl<S: Copy> Default for HostRockFallbacks<S> {
    fn default() -> Self {
        Self {
            stone: None,
            deepslate: None,
            netherrack: None,
            end_stone: None,
        }
    }
}

impl<S: Copy> HostRockFallbacks<S> {
    fn state_for(&self, host: HostKind) -> Option<S> {
        match host {
            HostKind::Stone => self.stone.or(self.deepslate),
            HostKind::Deepslate => self.deepslate.or(self.stone),
            HostKind::Nether => self.netherrack,
            HostKind::End => self.end_stone,
        }
    }
}

#[derive(Debug, Default)]
pub struct OreVeinsSnapshot {
    pub settings: OreVeinSettings,
    pub tags: OreTagKeys,
    pub catalog: HashMap<BlockKey, OreCatalogEntry>,
    pub host_fallbacks: HostRockFallbacks<BlockKey>,
}

/// Thread-safe snapshot shared between `HorizonQol` and `OreVeinFeature`.
#[derive(Default)]
pub struct OreVeinsSharedState {
    snapshot: RwLock<Arc<OreVeinsSnapshot>>,
}

impl OreVeinsSharedState {
    pub fn snapshot(&self) -> Arc<OreVeinsSnapshot> {
        self.snapshot.read().unwrap().clone()
    }

    pub fn refresh_from_host(&self, host: &dyn ServerHost, settings: RuntimeSettings) {
        let tags_svc = host.tags();
        let resolve_tag = |name: &str| {
            Identifier::parse(name)
                .ok()
                .and_then(|id| tags_svc.key(&id))
        };

        let tags = OreTagKeys {
            c_ores: resolve_tag(TAG_C_ORES),
            forge_ores: resolve_tag(TAG_FORGE_ORES),
            custom_ores: resolve_tag(TAG_CUSTOM_ORES),
            blacklist: resolve_tag(TAG_ORE_BLACKLIST),
            vanilla_ores: VANILLA_ORE_TAGS
                .iter()
                .filter_map(|t| resolve_tag(t))
                .collect(),
            stone_replaceables: resolve_tag(TAG_STONE_REPLACEABLES),
            deepslate_replaceables: resolve_tag(TAG_DEEPSLATE_REPLACEABLES),
            nether_replaceables: resolve_tag(TAG_NETHER_REPLACEABLES),
            end_stones: resolve_tag(TAG_END_STONES),
        };

        let host_fallbacks = HostRockFallbacks {
            stone: host.block_key("minecraft:stone"),
            deepslate: host.block_key("minecraft:deepslate"),
            netherrack: host.block_key("minecraft:netherrack"),
            end_stone: host.block_key("minecraft:end_stone"),
        };

        let blacklisted: HashSet<BlockKey> = tags
            .blacklist
            .and_then(|key| tags_svc.blocks(key))
            .unwrap_or_default()
            .into_iter()
            .collect();

        let mut ore_keys: Vec<BlockKey> = Vec::new();
        let mut seen_keys = HashSet::new();
        for tag_key in [tags.custom_ores, tags.c_ores, tags.forge_ores]
            .into_iter()
            .flatten()
            .chain(tags.vanilla_ores.iter().copied())
        {
            if let Some(members) = tags_svc.blocks(tag_key) {
                for block in members {
                    if !blacklisted.contains(&block) && seen_keys.insert(block) {
                        ore_keys.push(block);
                    }
                }
            }
        }

        // First pass: map every tagged ore to its family and ID.
        let mut key_info: Vec<(BlockKey, String, String)> = Vec::with_capacity(ore_keys.len());
        let mut family_siblings: HashMap<String, (Option<BlockKey>, Option<BlockKey>)> =
            HashMap::new();
        for block in ore_keys {
            let id = block.id(host);
            let tag_family = tags_svc.block_tags(block).and_then(|block_tags| {
                let names: Vec<String> = block_tags
                    .into_iter()
                    .filter_map(|t| tags_svc.name(t).map(|i| i.to_string()))
                    .collect();
                ore_family_from_tags(&names)
            });
            let family = tag_family.unwrap_or_else(|| ore_family_from_block_id(&id));

            let path = id.split_once(':').map_or(id.as_str(), |(_, p)| p);
            let entry = family_siblings.entry(family.clone()).or_default();
            if path.starts_with("deepslate_") {
                entry.1.get_or_insert(block);
            } else if !path.starts_with("nether_") && !path.starts_with("end_") {
                entry.0.get_or_insert(block);
            }
            key_info.push((block, id, family));
        }

        // Second pass: populate catalog with sibling variants and ID fallback lookup.
        let mut catalog = HashMap::with_capacity(key_info.len());
        for (block, id, family) in key_info {
            let (tag_stone, tag_deepslate) = family_siblings
                .get(&family)
                .copied()
                .unwrap_or((None, None));
            let (pair_stone, pair_deepslate) = infer_variant_pair_ids(&id);
            let stone_variant =
                tag_stone.or_else(|| pair_stone.and_then(|sid| host.block_key(&sid)));
            let deepslate_variant =
                tag_deepslate.or_else(|| pair_deepslate.and_then(|did| host.block_key(&did)));
            catalog.insert(
                block,
                OreCatalogEntry {
                    family,
                    stone_variant,
                    deepslate_variant,
                    always_buried: is_always_buried_ore(&id),
                },
            );
        }

        let snapshot = Arc::new(OreVeinsSnapshot {
            settings: OreVeinSettings::from_runtime(settings),
            tags,
            catalog,
            host_fallbacks,
        });
        *self.snapshot.write().unwrap() = snapshot;
    }
}

/// Native worldgen feature reshaping vanilla and modded ore blobs into realistic veins.
pub struct OreVeinFeature {
    shared: Arc<OreVeinsSharedState>,
}

impl OreVeinFeature {
    pub fn new(shared: Arc<OreVeinsSharedState>) -> Self {
        Self { shared }
    }
}

impl FeatureType for OreVeinFeature {
    fn place(
        &self,
        context: &mut dyn FeatureContext,
        origin: [i32; 3],
    ) -> Result<bool, FeatureError> {
        let snapshot = self.shared.snapshot();
        let settings = snapshot.settings;
        if !settings.enabled {
            return Ok(false);
        }

        let x0 = origin[0] & !15;
        let z0 = origin[2] & !15;
        let Some(min_y) = context.min_y() else {
            return Ok(false);
        };
        let Some(max_y) = context.max_y() else {
            return Ok(false);
        };
        let world_seed = context.seed().unwrap_or(0);

        let mut max_surface = min_y;
        let mut has_surface = false;
        for lz in 0..16 {
            for lx in 0..16 {
                if let Some(h) = context.height(HeightmapType::WorldSurfaceWg, x0 + lx, z0 + lz) {
                    max_surface = max_surface.max(h);
                    has_surface = true;
                }
            }
        }
        if !has_surface {
            return Ok(false);
        }
        let max_scan_y = max_surface.clamp(min_y, max_y);
        let height = (max_scan_y - min_y + 1) as usize;
        if height == 0 {
            return Ok(false);
        }

        let mut role_cache: HashMap<BlockKey, CachedBlockRole> = HashMap::new();
        let mut metas: Vec<OreMeta<BlockState>> = Vec::new();
        let mut family_to_meta: HashMap<String, usize> = HashMap::new();
        let mut cells = Vec::with_capacity(16 * 16 * height);

        for y in min_y..=max_scan_y {
            for lz in 0..16 {
                for lx in 0..16 {
                    let pos = [x0 + lx, y, z0 + lz];
                    let Some(state) = context.block(pos) else {
                        return Ok(false);
                    };
                    let key = state.block();
                    let role = if let Some(&cached) = role_cache.get(&key) {
                        cached
                    } else {
                        let classified = classify_block(
                            context,
                            pos,
                            state,
                            &snapshot,
                            &mut metas,
                            &mut family_to_meta,
                        );
                        role_cache.insert(key, classified);
                        classified
                    };
                    let cell = match role {
                        CachedBlockRole::Ore(meta_idx) => GridCell::Ore { meta_idx, state },
                        CachedBlockRole::Replaceable(host) => GridCell::Replaceable { host, state },
                        CachedBlockRole::Air => GridCell::Air,
                        CachedBlockRole::MegaVeinIndicator => GridCell::MegaVeinIndicator,
                        CachedBlockRole::Other => GridCell::Other,
                    };
                    cells.push(cell);
                }
            }
        }

        if metas.is_empty() {
            return Ok(false);
        }

        let fallbacks = HostRockFallbacks {
            stone: snapshot.host_fallbacks.stone.map(|k| context.state(k)),
            deepslate: snapshot.host_fallbacks.deepslate.map(|k| context.state(k)),
            netherrack: snapshot.host_fallbacks.netherrack.map(|k| context.state(k)),
            end_stone: snapshot.host_fallbacks.end_stone.map(|k| context.state(k)),
        };

        let mut grid = ChunkGrid {
            x0,
            z0,
            min_y,
            height,
            cells,
        };

        let diffs = sculpt_chunk_veins(&mut grid, &metas, fallbacks, settings, world_seed, |pos| {
            if pos[1] < min_y || pos[1] > max_y {
                return false;
            }
            context
                .block(pos)
                .is_some_and(|neighbor| context.is_air(neighbor))
        });

        let mut changed = false;
        let flags = BlockUpdateFlags::CLIENTS;
        for (pos, new_state) in diffs {
            if context.ensure_can_write(pos) && context.set_block(pos, new_state, flags) {
                changed = true;
            }
        }

        Ok(changed)
    }
}

#[derive(Debug, Clone, Copy)]
enum CachedBlockRole {
    Ore(usize),
    Replaceable(HostKind),
    Air,
    MegaVeinIndicator,
    Other,
}

fn classify_block(
    context: &mut dyn FeatureContext,
    pos: [i32; 3],
    state: BlockState,
    snapshot: &OreVeinsSnapshot,
    metas: &mut Vec<OreMeta<BlockState>>,
    family_to_meta: &mut HashMap<String, usize>,
) -> CachedBlockRole {
    if context.is_air(state) {
        return CachedBlockRole::Air;
    }

    let key = state.block();
    if let Some(blacklist) = snapshot.tags.blacklist
        && context.block_in_tag(pos, blacklist) == Some(true)
    {
        return CachedBlockRole::Other;
    }

    if let Some(entry) = snapshot.catalog.get(&key) {
        let meta_idx = if let Some(&idx) = family_to_meta.get(&entry.family) {
            idx
        } else {
            let idx = metas.len();
            metas.push(OreMeta {
                stone_variant: entry.stone_variant.map(|k| context.state(k)),
                deepslate_variant: entry.deepslate_variant.map(|k| context.state(k)),
                always_buried: entry.always_buried,
            });
            family_to_meta.insert(entry.family.clone(), idx);
            idx
        };
        return CachedBlockRole::Ore(meta_idx);
    }

    // Check replaceable host-rock tags before fallback name checks.
    if let Some(tag) = snapshot.tags.stone_replaceables
        && context.block_in_tag(pos, tag) == Some(true)
    {
        return CachedBlockRole::Replaceable(HostKind::Stone);
    }
    if let Some(tag) = snapshot.tags.deepslate_replaceables
        && context.block_in_tag(pos, tag) == Some(true)
    {
        return CachedBlockRole::Replaceable(HostKind::Deepslate);
    }
    if let Some(tag) = snapshot.tags.nether_replaceables
        && context.block_in_tag(pos, tag) == Some(true)
    {
        return CachedBlockRole::Replaceable(HostKind::Nether);
    }
    if let Some(tag) = snapshot.tags.end_stones
        && context.block_in_tag(pos, tag) == Some(true)
    {
        return CachedBlockRole::Replaceable(HostKind::End);
    }

    let Ok(name) = context.metadata().name(key).map(str::to_owned) else {
        return CachedBlockRole::Other;
    };

    if is_vanilla_mega_vein_indicator(&name) {
        return CachedBlockRole::MegaVeinIndicator;
    }

    if let Some(host_kind) = host_rock_kind_from_block_id(&name) {
        return CachedBlockRole::Replaceable(host_kind);
    }

    let is_tagged_ore = [
        snapshot.tags.custom_ores,
        snapshot.tags.c_ores,
        snapshot.tags.forge_ores,
    ]
    .into_iter()
    .flatten()
    .chain(snapshot.tags.vanilla_ores.iter().copied())
    .any(|tag| context.block_in_tag(pos, tag) == Some(true));

    if is_tagged_ore || (snapshot.settings.match_ore_suffix && is_ore_id_fallback(&name)) {
        let family = ore_family_from_block_id(&name);
        let (pair_stone, pair_deepslate) = infer_variant_pair_ids(&name);
        let stone_variant = pair_stone
            .filter(|sid| sid == &name)
            .map(|_| context.state(key));
        let deepslate_variant = pair_deepslate
            .filter(|did| did == &name)
            .map(|_| context.state(key));
        let meta_idx = if let Some(&idx) = family_to_meta.get(&family) {
            if let Some(state) = stone_variant {
                metas[idx].stone_variant.get_or_insert(state);
            }
            if let Some(state) = deepslate_variant {
                metas[idx].deepslate_variant.get_or_insert(state);
            }
            idx
        } else {
            let idx = metas.len();
            metas.push(OreMeta {
                stone_variant,
                deepslate_variant,
                always_buried: is_always_buried_ore(&name),
            });
            family_to_meta.insert(family, idx);
            idx
        };
        return CachedBlockRole::Ore(meta_idx);
    }

    CachedBlockRole::Other
}

/// Pure metadata entry describing an ore family for the chunk sculptor.
#[derive(Debug, Clone)]
pub struct OreMeta<S: Copy> {
    pub stone_variant: Option<S>,
    pub deepslate_variant: Option<S>,
    pub always_buried: bool,
}

/// Cell classification inside an in-memory 16×H×16 chunk grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridCell<S: Copy> {
    Ore { meta_idx: usize, state: S },
    Replaceable { host: HostKind, state: S },
    Air,
    MegaVeinIndicator,
    Other,
}

/// Flat 16×H×16 chunk grid storing `[min_y .. min_y + height)`.
pub struct ChunkGrid<S: Copy> {
    pub x0: i32,
    pub z0: i32,
    pub min_y: i32,
    pub height: usize,
    pub cells: Vec<GridCell<S>>,
}

impl<S: Copy> ChunkGrid<S> {
    fn index(&self, lx: i32, y: i32, lz: i32) -> Option<usize> {
        if !(0..16).contains(&lx) || !(0..16).contains(&lz) {
            return None;
        }
        let ly = y.checked_sub(self.min_y)?;
        if ly < 0 || ly as usize >= self.height {
            return None;
        }
        Some(((ly as usize) * 16 + (lz as usize)) * 16 + (lx as usize))
    }

    fn get_local(&self, lx: i32, y: i32, lz: i32) -> Option<GridCell<S>> {
        self.index(lx, y, lz).map(|i| self.cells[i])
    }

    fn set_local(&mut self, lx: i32, y: i32, lz: i32, cell: GridCell<S>) {
        if let Some(i) = self.index(lx, y, lz) {
            self.cells[i] = cell;
        }
    }

    fn world_pos(&self, lx: i32, y: i32, lz: i32) -> [i32; 3] {
        [self.x0 + lx, y, self.z0 + lz]
    }
}

#[derive(Debug, Clone)]
struct SeedCluster<S: Copy> {
    meta_idx: usize,
    sample_state: S,
    host: HostKind,
    positions: Vec<[i32; 3]>,
    orig_size: usize,
    bonus_budget: usize,
    centroid: [f32; 3],
    min_y: i32,
    max_y: i32,
    dissolved: bool,
    paired: bool,
}

const CARDINAL_DIRS: [[i32; 3]; 6] = [
    [1, 0, 0],
    [-1, 0, 0],
    [0, 1, 0],
    [0, -1, 0],
    [0, 0, 1],
    [0, 0, -1],
];

/// Reshapes ore clusters inside `grid` into sinuous, branching, intertwined veins.
///
/// Returns `(world_pos, new_state)` diffs for every block whose state changed.
pub fn sculpt_chunk_veins<S, F>(
    grid: &mut ChunkGrid<S>,
    metas: &[OreMeta<S>],
    fallbacks: HostRockFallbacks<S>,
    settings: OreVeinSettings,
    world_seed: i64,
    mut is_external_air: F,
) -> Vec<([i32; 3], S)>
where
    S: Copy + Eq,
    F: FnMut([i32; 3]) -> bool,
{
    let original_states: Vec<Option<S>> = grid
        .cells
        .iter()
        .map(|cell| match *cell {
            GridCell::Ore { state, .. } | GridCell::Replaceable { state, .. } => Some(state),
            _ => None,
        })
        .collect();

    let mut clusters = collect_seed_clusters(grid, fallbacks);
    if clusters.is_empty() {
        return Vec::new();
    }

    // Step 2: Thin redundant blobs when >= 3 clusters share a family and Y-band.
    if settings.thin_blobs {
        thin_redundant_blobs(grid, &mut clusters, fallbacks, world_seed);
    }

    // Trim oversized spherical blobs around a slim core before extruding into ribbons.
    for cluster in &mut clusters {
        if !cluster.dissolved && cluster.orig_size >= 6 {
            trim_blob_outer_shell(grid, cluster, fallbacks);
        }
    }

    // Step 4: Pair nearby distinct ore families to braid along shared fracture corridors.
    let pairs = if settings.intertwine_ores {
        find_intertwine_pairs(&mut clusters)
    } else {
        Vec::new()
    };

    // Extrude braided pairs first so they share the same curving fracture spine.
    for (a_idx, b_idx) in pairs {
        extrude_intertwined_pair(
            grid,
            metas,
            &clusters[a_idx],
            &clusters[b_idx],
            settings,
            world_seed,
            &mut is_external_air,
        );
    }

    // Extrude remaining unpaired surviving clusters.
    for cluster in &clusters {
        if cluster.dissolved || cluster.paired {
            continue;
        }
        extrude_single_vein(
            grid,
            metas,
            cluster,
            settings,
            world_seed,
            &mut is_external_air,
        );
    }

    // Collect only changed blocks.
    let mut diffs = Vec::new();
    for y in grid.min_y..(grid.min_y + grid.height as i32) {
        for lz in 0..16 {
            for lx in 0..16 {
                let idx = grid.index(lx, y, lz).unwrap();
                let new_state = match grid.cells[idx] {
                    GridCell::Ore { state, .. } | GridCell::Replaceable { state, .. } => {
                        Some(state)
                    }
                    _ => None,
                };
                if let Some(state) = new_state
                    && original_states[idx] != Some(state)
                {
                    diffs.push((grid.world_pos(lx, y, lz), state));
                }
            }
        }
    }

    diffs
}

fn collect_seed_clusters<S: Copy>(
    grid: &ChunkGrid<S>,
    fallbacks: HostRockFallbacks<S>,
) -> Vec<SeedCluster<S>> {
    let mut visited = vec![false; grid.cells.len()];
    let mut clusters = Vec::new();
    let mut queue = VecDeque::new();

    for y in grid.min_y..(grid.min_y + grid.height as i32) {
        for lz in 0..16 {
            for lx in 0..16 {
                let idx = grid.index(lx, y, lz).unwrap();
                if visited[idx] {
                    continue;
                }
                let GridCell::Ore {
                    meta_idx,
                    state: seed_state,
                } = grid.cells[idx]
                else {
                    continue;
                };

                visited[idx] = true;
                queue.push_back([lx, y, lz]);
                let mut positions = Vec::new();
                let mut touches_mega_vein = false;
                let mut host_counts = [0usize; 4]; // Stone, Deepslate, Nether, End
                let mut min_cy = y;
                let mut max_cy = y;
                let mut sum_x = 0f32;
                let mut sum_y = 0f32;
                let mut sum_z = 0f32;

                while let Some([cx, cy, cz]) = queue.pop_front() {
                    let wp = grid.world_pos(cx, cy, cz);
                    positions.push([cx, cy, cz]);
                    min_cy = min_cy.min(cy);
                    max_cy = max_cy.max(cy);
                    sum_x += wp[0] as f32;
                    sum_y += wp[1] as f32;
                    sum_z += wp[2] as f32;

                    for dy in -1..=1 {
                        for dx in -1..=1 {
                            for dz in -1..=1 {
                                if dx == 0 && dy == 0 && dz == 0 {
                                    continue;
                                }
                                let nx = cx + dx;
                                let ny = cy + dy;
                                let nz = cz + dz;
                                let Some(n_idx) = grid.index(nx, ny, nz) else {
                                    continue;
                                };
                                match grid.cells[n_idx] {
                                    GridCell::Ore { meta_idx: nm, .. }
                                        if nm == meta_idx && !visited[n_idx] =>
                                    {
                                        visited[n_idx] = true;
                                        queue.push_back([nx, ny, nz]);
                                    }
                                    GridCell::MegaVeinIndicator => {
                                        touches_mega_vein = true;
                                    }
                                    GridCell::Replaceable { host, .. }
                                        if dx.abs() + dy.abs() + dz.abs() == 1 =>
                                    {
                                        host_counts[host_idx(host)] += 1;
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }
                }

                if touches_mega_vein || positions.len() > MAX_SEED_CLUSTER_SIZE {
                    continue;
                }

                let orig_size = positions.len();
                let host = dominant_host(host_counts, fallbacks);
                clusters.push(SeedCluster {
                    meta_idx,
                    sample_state: seed_state,
                    host,
                    positions,
                    orig_size,
                    bonus_budget: 0,
                    centroid: [
                        sum_x / orig_size as f32,
                        sum_y / orig_size as f32,
                        sum_z / orig_size as f32,
                    ],
                    min_y: min_cy,
                    max_y: max_cy,
                    dissolved: false,
                    paired: false,
                });
            }
        }
    }

    clusters
}

fn host_idx(host: HostKind) -> usize {
    match host {
        HostKind::Stone => 0,
        HostKind::Deepslate => 1,
        HostKind::Nether => 2,
        HostKind::End => 3,
    }
}

fn dominant_host<S: Copy>(counts: [usize; 4], fallbacks: HostRockFallbacks<S>) -> HostKind {
    let hosts = [
        HostKind::Stone,
        HostKind::Deepslate,
        HostKind::Nether,
        HostKind::End,
    ];
    let mut best = 0;
    for i in 1..4 {
        if counts[i] > counts[best] {
            best = i;
        }
    }
    if counts[best] > 0 {
        hosts[best]
    } else if fallbacks.stone.is_some() {
        HostKind::Stone
    } else if fallbacks.deepslate.is_some() {
        HostKind::Deepslate
    } else if fallbacks.netherrack.is_some() {
        HostKind::Nether
    } else {
        HostKind::End
    }
}

fn local_host_replacement<S: Copy>(
    grid: &ChunkGrid<S>,
    local_pos: [i32; 3],
    fallback_host: HostKind,
    fallbacks: HostRockFallbacks<S>,
) -> Option<(HostKind, S)> {
    for [dx, dy, dz] in CARDINAL_DIRS {
        if let Some(GridCell::Replaceable { host, state }) =
            grid.get_local(local_pos[0] + dx, local_pos[1] + dy, local_pos[2] + dz)
            && host_compatible(fallback_host, host)
        {
            return Some((host, state));
        }
    }
    fallbacks
        .state_for(fallback_host)
        .map(|state| (fallback_host, state))
}

fn thin_redundant_blobs<S: Copy>(
    grid: &mut ChunkGrid<S>,
    clusters: &mut [SeedCluster<S>],
    fallbacks: HostRockFallbacks<S>,
    world_seed: i64,
) {
    let mut by_meta: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (idx, cluster) in clusters.iter().enumerate() {
        by_meta.entry(cluster.meta_idx).or_default().push(idx);
    }

    for mut indices in by_meta.into_values() {
        if indices.len() < 3 {
            continue;
        }
        indices.sort_by(|&a, &b| {
            clusters[a].centroid[1]
                .total_cmp(&clusters[b].centroid[1])
                .then_with(|| a.cmp(&b))
        });

        let mut bands: Vec<Vec<usize>> = Vec::new();
        for idx in indices {
            let cy = clusters[idx].centroid[1];
            if let Some(band) = bands.last_mut()
                && (cy - clusters[band[0]].centroid[1]).abs() <= THINNING_Y_BAND as f32
            {
                band.push(idx);
            } else {
                bands.push(vec![idx]);
            }
        }

        for mut band in bands {
            if band.len() < 3 {
                continue;
            }
            // Prefer dissolving smaller blobs first; tie-break deterministically.
            band.sort_by_key(|&idx| {
                let c = &clusters[idx];
                let h = hash_pos(
                    world_seed,
                    c.centroid[0].round() as i32,
                    c.centroid[1].round() as i32,
                    c.centroid[2].round() as i32,
                );
                (c.orig_size, h)
            });

            let max_dissolve = band.len().saturating_sub(2);
            let dissolve_count = ((band.len() as f32) * 0.40)
                .round()
                .max(1.0)
                .min(max_dissolve as f32) as usize;

            let (to_dissolve, survivors) = band.split_at(dissolve_count);
            let mut transferred_budget = 0usize;

            for &idx in to_dissolve {
                clusters[idx].dissolved = true;
                transferred_budget += ((clusters[idx].orig_size as f32) * 0.65).round() as usize;
                let host = clusters[idx].host;
                let positions = clusters[idx].positions.clone();
                for pos in positions {
                    if let Some((rep_host, rep_state)) =
                        local_host_replacement(grid, pos, host, fallbacks)
                    {
                        grid.set_local(
                            pos[0],
                            pos[1],
                            pos[2],
                            GridCell::Replaceable {
                                host: rep_host,
                                state: rep_state,
                            },
                        );
                    }
                }
            }

            if !survivors.is_empty() && transferred_budget > 0 {
                for i in 0..transferred_budget {
                    let target = survivors[i % survivors.len()];
                    clusters[target].bonus_budget += 1;
                }
            }
        }
    }
}

fn trim_blob_outer_shell<S: Copy>(
    grid: &mut ChunkGrid<S>,
    cluster: &SeedCluster<S>,
    fallbacks: HostRockFallbacks<S>,
) {
    let cx = cluster.centroid[0];
    let cy = cluster.centroid[1];
    let cz = cluster.centroid[2];
    let mut ranked: Vec<([i32; 3], f32)> = cluster
        .positions
        .iter()
        .map(|&p| {
            let wp = grid.world_pos(p[0], p[1], p[2]);
            let dx = wp[0] as f32 - cx;
            let dy = wp[1] as f32 - cy;
            let dz = wp[2] as f32 - cz;
            (p, (dx * dx + dy * dy + dz * dz).sqrt())
        })
        .collect();
    ranked.sort_by(|a, b| a.1.total_cmp(&b.1));

    let keep_core = cluster.orig_size.min(3);
    for (i, (pos, dist)) in ranked.into_iter().enumerate() {
        if i >= keep_core
            && dist > 1.35
            && let Some((rep_host, rep_state)) =
                local_host_replacement(grid, pos, cluster.host, fallbacks)
        {
            grid.set_local(
                pos[0],
                pos[1],
                pos[2],
                GridCell::Replaceable {
                    host: rep_host,
                    state: rep_state,
                },
            );
        }
    }
}

fn find_intertwine_pairs<S: Copy>(clusters: &mut [SeedCluster<S>]) -> Vec<(usize, usize)> {
    let mut pairs = Vec::new();
    for i in 0..clusters.len() {
        if clusters[i].dissolved || clusters[i].paired {
            continue;
        }
        let mut best: Option<(usize, f32)> = None;
        for j in (i + 1)..clusters.len() {
            if clusters[j].dissolved
                || clusters[j].paired
                || clusters[j].meta_idx == clusters[i].meta_idx
                || !host_compatible(clusters[i].host, clusters[j].host)
            {
                continue;
            }
            let y_gap = clusters[i]
                .min_y
                .max(clusters[j].min_y)
                .saturating_sub(clusters[i].max_y.min(clusters[j].max_y));
            if y_gap > INTERTWINE_MAX_Y_GAP {
                continue;
            }
            let dx = clusters[i].centroid[0] - clusters[j].centroid[0];
            let dz = clusters[i].centroid[2] - clusters[j].centroid[2];
            let hdist = (dx * dx + dz * dz).sqrt();
            if hdist <= INTERTWINE_MAX_HORIZ_DIST && best.is_none_or(|(_, d)| hdist < d) {
                best = Some((j, hdist));
            }
        }
        if let Some((j, _)) = best {
            clusters[i].paired = true;
            clusters[j].paired = true;
            pairs.push((i, j));
        }
    }
    pairs
}

fn target_budget<S: Copy>(cluster: &SeedCluster<S>, settings: OreVeinSettings) -> usize {
    let scaled = ((cluster.orig_size as f32) * settings.richness.max(0.5)).round() as usize;
    let total = scaled.saturating_add(cluster.bonus_budget);
    if cluster.orig_size <= 3 {
        let cap = if cluster.bonus_budget > 0 { 16 } else { 10 };
        total.max(cluster.orig_size).min(cap)
    } else {
        total.max(cluster.orig_size).min(96)
    }
}

fn extrude_single_vein<S, F>(
    grid: &mut ChunkGrid<S>,
    metas: &[OreMeta<S>],
    cluster: &SeedCluster<S>,
    settings: OreVeinSettings,
    world_seed: i64,
    is_external_air: &mut F,
) where
    S: Copy + Eq,
    F: FnMut([i32; 3]) -> bool,
{
    let budget = target_budget(cluster, settings);
    let mut placed = 0usize;
    let y_lo = (cluster.min_y - settings.max_y_drift).max(grid.min_y);
    let y_hi = (cluster.max_y + settings.max_y_drift).min(grid.min_y + grid.height as i32 - 1);
    let anchor = cluster.centroid;
    let base_dir = fracture_direction(
        world_seed,
        anchor[0].round() as i32,
        anchor[1].round() as i32,
        anchor[2].round() as i32,
    );
    let phase = hash_unit(
        world_seed,
        anchor[0] as i32,
        anchor[1] as i32,
        anchor[2] as i32,
    ) * std::f32::consts::TAU;
    let max_steps = ((budget as f32) * 1.4).ceil().clamp(6.0, 28.0) as usize;

    let mut branch_origins = Vec::new();
    for sign in [1.0f32, -1.0f32] {
        let mut pos = anchor;
        let mut dir = [base_dir[0] * sign, base_dir[1] * sign, base_dir[2] * sign];
        for step in 0..max_steps {
            if placed >= budget {
                break;
            }
            let lx = pos[0].round() as i32 - grid.x0;
            let y = pos[1].round() as i32;
            let lz = pos[2].round() as i32 - grid.z0;
            if !(0..16).contains(&lx) || !(0..16).contains(&lz) || y < grid.min_y {
                break;
            }

            if y >= y_lo && y <= y_hi {
                let radius = pinch_swell_radius(step, phase);
                placed += place_cross_section(
                    grid,
                    metas,
                    cluster,
                    [lx, y, lz],
                    radius,
                    y_lo,
                    y_hi,
                    budget.saturating_sub(placed),
                    settings,
                    world_seed,
                    is_external_air,
                );
                if step >= 3 && step % 5 == 0 {
                    branch_origins.push((pos, dir));
                }
            }

            let next = step_along_fracture(pos, dir, world_seed);
            pos = next.0;
            dir = next.1;
        }
    }

    // Spawn 1-3 side branches on medium/large veins for realistic dendritic feel.
    if budget >= 10 && placed < budget {
        let desired_branches = if budget >= 28 {
            3
        } else if budget >= 16 {
            2
        } else {
            1
        };
        for (idx, (origin, parent_dir)) in branch_origins
            .into_iter()
            .take(desired_branches)
            .enumerate()
        {
            let side = if idx % 2 == 0 { 1.0 } else { -1.0 };
            let yaw = side
                * (0.55
                    + 0.35
                        * hash_unit(
                            world_seed ^ 0x51a7,
                            idx as i32,
                            origin[1] as i32,
                            origin[0] as i32,
                        ));
            let mut dir = rotate_y(parent_dir, yaw);
            let mut pos = origin;
            let branch_steps = 5 + (budget / 12).min(6);
            for step in 0..branch_steps {
                if placed >= budget {
                    break;
                }
                let next = step_along_fracture(pos, dir, world_seed ^ 0x9e37);
                pos = next.0;
                dir = next.1;
                let lx = pos[0].round() as i32 - grid.x0;
                let y = pos[1].round() as i32;
                let lz = pos[2].round() as i32 - grid.z0;
                if !(0..16).contains(&lx) || !(0..16).contains(&lz) || y < grid.min_y {
                    break;
                }
                if y >= y_lo && y <= y_hi {
                    let radius = if step % 3 == 1 { 0.9 } else { 0.0 };
                    placed += place_cross_section(
                        grid,
                        metas,
                        cluster,
                        [lx, y, lz],
                        radius,
                        y_lo,
                        y_hi,
                        budget.saturating_sub(placed),
                        settings,
                        world_seed,
                        is_external_air,
                    );
                }
            }
        }
    }
}

fn extrude_intertwined_pair<S, F>(
    grid: &mut ChunkGrid<S>,
    metas: &[OreMeta<S>],
    a: &SeedCluster<S>,
    b: &SeedCluster<S>,
    settings: OreVeinSettings,
    world_seed: i64,
    is_external_air: &mut F,
) where
    S: Copy + Eq,
    F: FnMut([i32; 3]) -> bool,
{
    let budget_a = target_budget(a, settings);
    let budget_b = target_budget(b, settings);
    let mut placed_a = 0usize;
    let mut placed_b = 0usize;

    let max_y = grid.min_y + grid.height as i32 - 1;
    let y_lo_a = (a.min_y - settings.max_y_drift).max(grid.min_y);
    let y_hi_a = (a.max_y + settings.max_y_drift).min(max_y);
    let y_lo_b = (b.min_y - settings.max_y_drift).max(grid.min_y);
    let y_hi_b = (b.max_y + settings.max_y_drift).min(max_y);

    let anchor = [
        (a.centroid[0] + b.centroid[0]) * 0.5,
        (a.centroid[1] + b.centroid[1]) * 0.5,
        (a.centroid[2] + b.centroid[2]) * 0.5,
    ];
    let base_dir = fracture_direction(
        world_seed,
        anchor[0].round() as i32,
        anchor[1].round() as i32,
        anchor[2].round() as i32,
    );
    let phase0 = hash_unit(
        world_seed,
        anchor[0] as i32,
        anchor[1] as i32,
        anchor[2] as i32,
    ) * std::f32::consts::TAU;
    let max_steps = ((budget_a.max(budget_b) as f32) * 1.4)
        .ceil()
        .clamp(8.0, 28.0) as usize;

    for sign in [1.0f32, -1.0f32] {
        let mut pos = anchor;
        let mut dir = [base_dir[0] * sign, base_dir[1] * sign, base_dir[2] * sign];

        for step in 0..max_steps {
            if placed_a >= budget_a && placed_b >= budget_b {
                break;
            }
            let lx_center = pos[0].round() as i32 - grid.x0;
            let lz_center = pos[2].round() as i32 - grid.z0;
            if !(0..16).contains(&lx_center) || !(0..16).contains(&lz_center) {
                break;
            }

            let (u, v) = orthonormal_basis(dir);
            let theta = phase0 + (step as f32) * 0.65 * sign;
            let braid_r = if step % 4 == 0 { 0.45 } else { 1.15 };
            let off = [
                (u[0] * theta.cos() + v[0] * theta.sin()) * braid_r,
                (u[1] * theta.cos() + v[1] * theta.sin()) * braid_r,
                (u[2] * theta.cos() + v[2] * theta.sin()) * braid_r,
            ];

            if placed_a < budget_a {
                let pa = [
                    (pos[0] + off[0]).round() as i32 - grid.x0,
                    (pos[1] + off[1]).round() as i32,
                    (pos[2] + off[2]).round() as i32 - grid.z0,
                ];
                if pa[1] >= y_lo_a && pa[1] <= y_hi_a {
                    let r = pinch_swell_radius(step, phase0);
                    placed_a += place_cross_section(
                        grid,
                        metas,
                        a,
                        pa,
                        r,
                        y_lo_a,
                        y_hi_a,
                        budget_a - placed_a,
                        settings,
                        world_seed,
                        is_external_air,
                    );
                }
            }

            if placed_b < budget_b {
                let pb = [
                    (pos[0] - off[0]).round() as i32 - grid.x0,
                    (pos[1] - off[1]).round() as i32,
                    (pos[2] - off[2]).round() as i32 - grid.z0,
                ];
                if pb[1] >= y_lo_b && pb[1] <= y_hi_b {
                    let r = pinch_swell_radius(step + 2, phase0);
                    placed_b += place_cross_section(
                        grid,
                        metas,
                        b,
                        pb,
                        r,
                        y_lo_b,
                        y_hi_b,
                        budget_b - placed_b,
                        settings,
                        world_seed,
                        is_external_air,
                    );
                }
            }

            let next = step_along_fracture(pos, dir, world_seed);
            pos = next.0;
            dir = next.1;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn place_cross_section<S, F>(
    grid: &mut ChunkGrid<S>,
    metas: &[OreMeta<S>],
    cluster: &SeedCluster<S>,
    center: [i32; 3],
    radius: f32,
    y_lo: i32,
    y_hi: i32,
    remaining: usize,
    settings: OreVeinSettings,
    world_seed: i64,
    is_external_air: &mut F,
) -> usize
where
    S: Copy + Eq,
    F: FnMut([i32; 3]) -> bool,
{
    if remaining == 0 {
        return 0;
    }
    let meta = &metas[cluster.meta_idx];
    let r_int = radius.ceil() as i32;
    let r2 = radius * radius;
    let mut placed = 0usize;

    for dy in -r_int..=r_int {
        let y = center[1] + dy;
        if y < y_lo || y > y_hi {
            continue;
        }
        for dx in -r_int..=r_int {
            for dz in -r_int..=r_int {
                if placed >= remaining {
                    return placed;
                }
                if (dx * dx + dy * dy + dz * dz) as f32 > r2 + 0.05 {
                    continue;
                }
                let lx = center[0] + dx;
                let lz = center[2] + dz;
                let Some(GridCell::Replaceable {
                    host: target_host, ..
                }) = grid.get_local(lx, y, lz)
                else {
                    continue;
                };
                if !host_compatible(cluster.host, target_host) {
                    continue;
                }

                let world_pos = grid.world_pos(lx, y, lz);
                if is_air_exposed(grid, [lx, y, lz], is_external_air) {
                    let discard = if meta.always_buried {
                        1.0
                    } else if cluster.orig_size <= 4 {
                        settings.air_exposure_discard
                    } else {
                        settings.air_exposure_discard * 0.35
                    };
                    if discard >= 1.0
                        || (discard > 0.0
                            && hash_unit(
                                world_seed ^ 0x4242,
                                world_pos[0],
                                world_pos[1],
                                world_pos[2],
                            ) < discard)
                    {
                        continue;
                    }
                }

                let ore_state = match target_host {
                    HostKind::Deepslate => meta.deepslate_variant.unwrap_or(cluster.sample_state),
                    HostKind::Stone => meta.stone_variant.unwrap_or(cluster.sample_state),
                    _ => cluster.sample_state,
                };
                grid.set_local(
                    lx,
                    y,
                    lz,
                    GridCell::Ore {
                        meta_idx: cluster.meta_idx,
                        state: ore_state,
                    },
                );
                placed += 1;
            }
        }
    }

    placed
}

fn is_air_exposed<S, F>(grid: &ChunkGrid<S>, local_pos: [i32; 3], is_external_air: &mut F) -> bool
where
    S: Copy,
    F: FnMut([i32; 3]) -> bool,
{
    for [dx, dy, dz] in CARDINAL_DIRS {
        let nx = local_pos[0] + dx;
        let ny = local_pos[1] + dy;
        let nz = local_pos[2] + dz;
        match grid.get_local(nx, ny, nz) {
            Some(GridCell::Air) => return true,
            Some(_) => continue,
            None => {
                if is_external_air(grid.world_pos(nx, ny, nz)) {
                    return true;
                }
            }
        }
    }
    false
}

/// Pinch-and-swell radius oscillating between 1-block stringers and small 2-3 block pockets.
fn pinch_swell_radius(step: usize, phase: f32) -> f32 {
    let wave = ((step as f32) * 0.75 + phase).sin();
    if wave > 0.65 {
        1.35
    } else if wave > 0.05 {
        0.95
    } else {
        0.0
    }
}

fn step_along_fracture(pos: [f32; 3], prev_dir: [f32; 3], world_seed: i64) -> ([f32; 3], [f32; 3]) {
    let ix = pos[0].round() as i32;
    let iy = pos[1].round() as i32;
    let iz = pos[2].round() as i32;
    let fdir = fracture_direction(world_seed, ix, iy, iz);
    // Keep heading consistent with prev_dir instead of flipping 180 degrees.
    let dot = prev_dir[0] * fdir[0] + prev_dir[1] * fdir[1] + prev_dir[2] * fdir[2];
    let aligned_fdir = if dot < 0.0 {
        [-fdir[0], -fdir[1], -fdir[2]]
    } else {
        fdir
    };
    let pull = nearest_fracture_pull(world_seed, pos[0], pos[1], pos[2]);
    let mut dir = normalize3([
        prev_dir[0] * 0.72 + aligned_fdir[0] * 0.22 + pull[0] * 0.06,
        (prev_dir[1] * 0.72 + aligned_fdir[1] * 0.22 + pull[1] * 0.06).clamp(-0.35, 0.35),
        prev_dir[2] * 0.72 + aligned_fdir[2] * 0.22 + pull[2] * 0.06,
    ]);
    dir[1] = dir[1].clamp(-0.35, 0.35);
    let dir = normalize3(dir);
    let step_len = 0.85;
    (
        [
            pos[0] + dir[0] * step_len,
            pos[1] + dir[1] * step_len,
            pos[2] + dir[2] * step_len,
        ],
        dir,
    )
}

/// Smooth, seed-deterministic 3D geological strike-and-dip unit vector.
pub fn fracture_direction(world_seed: i64, x: i32, y: i32, z: i32) -> [f32; 3] {
    let angle = value_noise_3d(
        world_seed ^ 0x243f_6a88_85a3_08d3,
        x as f32 / FRACTURE_WAVELENGTH,
        y as f32 / FRACTURE_WAVELENGTH,
        z as f32 / FRACTURE_WAVELENGTH,
    ) * std::f32::consts::TAU;
    let dip = (value_noise_3d(
        world_seed ^ 0x1319_8a2e_0370_7344,
        x as f32 / FRACTURE_WAVELENGTH,
        y as f32 / FRACTURE_WAVELENGTH,
        z as f32 / FRACTURE_WAVELENGTH,
    ) - 0.5)
        * 0.7;
    normalize3([angle.cos(), dip.clamp(-0.35, 0.35), angle.sin()])
}

/// Gentle pull vector aligning veins toward continuous world-space mineral fault ridges.
pub fn nearest_fracture_pull(world_seed: i64, x: f32, y: f32, z: f32) -> [f32; 3] {
    let sx = x / FRACTURE_WAVELENGTH;
    let sy = y / FRACTURE_WAVELENGTH;
    let sz = z / FRACTURE_WAVELENGTH;
    let eps = 0.08;
    let ridge = |px: f32, py: f32, pz: f32| {
        let n = value_noise_3d(world_seed ^ 0x7f4a_7c15_9e37_79b9, px, py, pz) - 0.5;
        -(n * n)
    };
    let gx = ridge(sx + eps, sy, sz) - ridge(sx - eps, sy, sz);
    let gy = ridge(sx, sy + eps, sz) - ridge(sx, sy - eps, sz);
    let gz = ridge(sx, sy, sz + eps) - ridge(sx, sy, sz - eps);
    let len = (gx * gx + gy * gy + gz * gz).sqrt();
    if len < 1e-5 {
        [0.0, 0.0, 0.0]
    } else {
        [gx / len, (gy / len).clamp(-0.35, 0.35), gz / len]
    }
}

fn value_noise_3d(seed: i64, x: f32, y: f32, z: f32) -> f32 {
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let iz = z.floor() as i32;
    let fx = smoothstep(x - x.floor());
    let fy = smoothstep(y - y.floor());
    let fz = smoothstep(z - z.floor());

    let c000 = hash_unit(seed, ix, iy, iz);
    let c100 = hash_unit(seed, ix + 1, iy, iz);
    let c010 = hash_unit(seed, ix, iy + 1, iz);
    let c110 = hash_unit(seed, ix + 1, iy + 1, iz);
    let c001 = hash_unit(seed, ix, iy, iz + 1);
    let c101 = hash_unit(seed, ix + 1, iy, iz + 1);
    let c011 = hash_unit(seed, ix, iy + 1, iz + 1);
    let c111 = hash_unit(seed, ix + 1, iy + 1, iz + 1);

    let x00 = lerp(c000, c100, fx);
    let x10 = lerp(c010, c110, fx);
    let x01 = lerp(c001, c101, fx);
    let x11 = lerp(c011, c111, fx);
    let y0 = lerp(x00, x10, fy);
    let y1 = lerp(x01, x11, fy);
    lerp(y0, y1, fz)
}

fn smoothstep(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn normalize3(v: [f32; 3]) -> [f32; 3] {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if len < 1e-5 {
        [1.0, 0.0, 0.0]
    } else {
        [v[0] / len, v[1] / len, v[2] / len]
    }
}

fn rotate_y(dir: [f32; 3], yaw: f32) -> [f32; 3] {
    let (s, c) = yaw.sin_cos();
    normalize3([dir[0] * c - dir[2] * s, dir[1], dir[0] * s + dir[2] * c])
}

fn orthonormal_basis(dir: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    let ref_axis = if dir[1].abs() > 0.85 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let u = normalize3(cross(dir, ref_axis));
    let v = normalize3(cross(dir, u));
    (u, v)
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn hash_pos(seed: i64, x: i32, y: i32, z: i32) -> u64 {
    let mut h = (seed as u64)
        ^ ((x as u32 as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15))
        ^ ((y as u32 as u64).wrapping_mul(0xbf58_476d_1ce4_e5b9))
        ^ ((z as u32 as u64).wrapping_mul(0x94d0_49bb_1331_11eb));
    h = (h ^ (h >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    h ^ (h >> 31)
}

fn hash_unit(seed: i64, x: i32, y: i32, z: i32) -> f32 {
    ((hash_pos(seed, x, y, z) >> 40) as f32) / ((1u64 << 24) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum B {
        Air,
        Stone,
        Deepslate,
        Netherrack,
        EndStone,
        Water,
        Bedrock,
        Planks,
        RawIronBlock,
        IronOre,
        DeepslateIronOre,
        CopperOre,
        DiamondOre,
        AncientDebris,
        ModCobaltNetherOre,
        ModEnderiumOre,
    }

    fn make_grid(x0: i32, z0: i32, min_y: i32, height: usize, fill: B) -> ChunkGrid<B> {
        let host = match fill {
            B::Stone => HostKind::Stone,
            B::Deepslate => HostKind::Deepslate,
            B::Netherrack => HostKind::Nether,
            B::EndStone => HostKind::End,
            _ => panic!("unexpected fill"),
        };
        ChunkGrid {
            x0,
            z0,
            min_y,
            height,
            cells: vec![GridCell::Replaceable { host, state: fill }; 16 * 16 * height],
        }
    }

    fn fallbacks() -> HostRockFallbacks<B> {
        HostRockFallbacks {
            stone: Some(B::Stone),
            deepslate: Some(B::Deepslate),
            netherrack: Some(B::Netherrack),
            end_stone: Some(B::EndStone),
        }
    }

    fn set_ore(grid: &mut ChunkGrid<B>, lx: i32, y: i32, lz: i32, meta_idx: usize, state: B) {
        grid.set_local(lx, y, lz, GridCell::Ore { meta_idx, state });
    }

    fn count_meta(grid: &ChunkGrid<B>, target: usize) -> Vec<[i32; 3]> {
        let mut out = Vec::new();
        for y in grid.min_y..(grid.min_y + grid.height as i32) {
            for lz in 0..16 {
                for lx in 0..16 {
                    if let Some(GridCell::Ore { meta_idx, .. }) = grid.get_local(lx, y, lz)
                        && meta_idx == target
                    {
                        out.push(grid.world_pos(lx, y, lz));
                    }
                }
            }
        }
        out
    }

    fn iron_meta() -> OreMeta<B> {
        OreMeta {
            stone_variant: Some(B::IronOre),
            deepslate_variant: Some(B::DeepslateIronOre),
            always_buried: false,
        }
    }

    fn copper_meta() -> OreMeta<B> {
        OreMeta {
            stone_variant: Some(B::CopperOre),
            deepslate_variant: None,
            always_buried: false,
        }
    }

    #[test]
    fn sculpting_is_deterministic_for_same_seed() {
        let metas = vec![iron_meta()];
        let settings = OreVeinSettings::default();

        let run = || {
            let mut g = make_grid(0, 0, 0, 32, B::Stone);
            for dx in 0..2 {
                for dy in 0..2 {
                    for dz in 0..2 {
                        set_ore(&mut g, 7 + dx, 15 + dy, 7 + dz, 0, B::IronOre);
                    }
                }
            }
            sculpt_chunk_veins(&mut g, &metas, fallbacks(), settings, 12345, |_| false)
        };

        let first = run();
        let second = run();
        assert!(!first.is_empty());
        assert_eq!(first, second);
    }

    #[test]
    fn reshapes_blob_into_elongated_vein_within_y_band() {
        let metas = vec![iron_meta()];
        let settings = OreVeinSettings {
            max_y_drift: 3,
            ..OreVeinSettings::default()
        };
        let mut g = make_grid(0, 0, 0, 32, B::Stone);
        for dx in 0..2 {
            for dy in 0..2 {
                for dz in 0..2 {
                    set_ore(&mut g, 7 + dx, 15 + dy, 7 + dz, 0, B::IronOre);
                }
            }
        }

        sculpt_chunk_veins(&mut g, &metas, fallbacks(), settings, 777, |_| false);
        let ore_positions = count_meta(&g, 0);
        assert!(ore_positions.len() > 8);
        assert!(ore_positions.iter().all(|p| p[1] >= 12 && p[1] <= 19));

        let min_x = ore_positions.iter().map(|p| p[0]).min().unwrap();
        let max_x = ore_positions.iter().map(|p| p[0]).max().unwrap();
        let min_z = ore_positions.iter().map(|p| p[2]).min().unwrap();
        let max_z = ore_positions.iter().map(|p| p[2]).max().unwrap();
        let horiz_span = (max_x - min_x).max(max_z - min_z);
        assert!(
            horiz_span >= 5,
            "expected elongated horizontal vein span >= 5, got {horiz_span}"
        );
    }

    #[test]
    fn thins_redundant_blobs_but_keeps_rare_clusters() {
        let metas = vec![
            iron_meta(),
            OreMeta {
                stone_variant: Some(B::DiamondOre),
                deepslate_variant: None,
                always_buried: false,
            },
        ];
        let settings = OreVeinSettings {
            thin_blobs: true,
            intertwine_ores: false,
            richness: 1.0,
            max_y_drift: 2,
            ..OreVeinSettings::default()
        };
        let mut g = make_grid(0, 0, 0, 32, B::Stone);
        // Three separate iron blobs in the same Y-band (redundant).
        set_ore(&mut g, 2, 10, 2, 0, B::IronOre);
        set_ore(&mut g, 12, 12, 2, 0, B::IronOre);
        set_ore(&mut g, 7, 11, 13, 0, B::IronOre);
        // One rare diamond cluster far away in Y.
        set_ore(&mut g, 8, 26, 8, 1, B::DiamondOre);

        let diffs = sculpt_chunk_veins(&mut g, &metas, fallbacks(), settings, 42, |_| false);
        let dissolved_any_iron = diffs.iter().any(|(_, state)| *state == B::Stone);
        assert!(
            dissolved_any_iron,
            "expected at least one redundant iron blob to dissolve"
        );

        let diamonds = count_meta(&g, 1);
        assert!(
            !diamonds.is_empty(),
            "rare single cluster must never be dissolved"
        );
    }

    #[test]
    fn intertwines_overlapping_distinct_ores_within_own_y_bands() {
        let metas = vec![iron_meta(), copper_meta()];
        let settings = OreVeinSettings {
            intertwine_ores: true,
            thin_blobs: false,
            max_y_drift: 2,
            ..OreVeinSettings::default()
        };
        let mut g = make_grid(0, 0, 0, 32, B::Stone);
        for dx in 0..2 {
            for dz in 0..2 {
                set_ore(&mut g, 6 + dx, 10, 6 + dz, 0, B::IronOre);
                set_ore(&mut g, 8 + dx, 13, 8 + dz, 1, B::CopperOre);
            }
        }

        sculpt_chunk_veins(&mut g, &metas, fallbacks(), settings, 9001, |_| false);
        let iron = count_meta(&g, 0);
        let copper = count_meta(&g, 1);
        assert!(iron.len() > 4);
        assert!(copper.len() > 4);
        assert!(iron.iter().all(|p| p[1] >= 8 && p[1] <= 12));
        assert!(copper.iter().all(|p| p[1] >= 11 && p[1] <= 15));
    }

    #[test]
    fn never_overwrites_air_water_bedrock_structures_or_mega_veins() {
        let metas = vec![iron_meta()];
        let settings = OreVeinSettings {
            richness: 2.5,
            air_exposure_discard: 0.0,
            ..OreVeinSettings::default()
        };
        let mut g = make_grid(0, 0, 0, 24, B::Stone);
        for dx in 0..2 {
            for dy in 0..2 {
                for dz in 0..2 {
                    set_ore(&mut g, 7 + dx, 10 + dy, 7 + dz, 0, B::IronOre);
                }
            }
        }
        g.set_local(6, 10, 7, GridCell::Air);
        g.set_local(9, 10, 7, GridCell::Other); // e.g. water/bedrock/planks
        g.set_local(7, 9, 7, GridCell::Other);
        g.set_local(7, 12, 7, GridCell::Other);

        sculpt_chunk_veins(&mut g, &metas, fallbacks(), settings, 55, |_| false);
        assert!(matches!(g.get_local(6, 10, 7), Some(GridCell::Air)));
        assert!(matches!(g.get_local(9, 10, 7), Some(GridCell::Other)));
        assert!(matches!(g.get_local(7, 9, 7), Some(GridCell::Other)));
        assert!(matches!(g.get_local(7, 12, 7), Some(GridCell::Other)));

        // Mega-vein indicator skips sculpting completely.
        let mut mega = make_grid(0, 0, 0, 16, B::Stone);
        set_ore(&mut mega, 7, 8, 7, 0, B::IronOre);
        mega.set_local(8, 8, 7, GridCell::MegaVeinIndicator);
        let diffs = sculpt_chunk_veins(&mut mega, &metas, fallbacks(), settings, 55, |_| false);
        assert!(diffs.is_empty());
        // Unused enum variant check for readability.
        let _ = (B::Water, B::Bedrock, B::Planks, B::RawIronBlock, B::Air);
    }

    #[test]
    fn swaps_stone_and_deepslate_variants_across_y_zero() {
        let metas = vec![iron_meta()];
        let settings = OreVeinSettings {
            max_y_drift: 6,
            richness: 2.5,
            thin_blobs: false,
            ..OreVeinSettings::default()
        };
        let mut g = make_grid(0, 0, -8, 16, B::Stone);
        for y in -8..0 {
            for lz in 0..16 {
                for lx in 0..16 {
                    g.set_local(
                        lx,
                        y,
                        lz,
                        GridCell::Replaceable {
                            host: HostKind::Deepslate,
                            state: B::Deepslate,
                        },
                    );
                }
            }
        }
        set_ore(&mut g, 7, 0, 7, 0, B::IronOre);
        set_ore(&mut g, 7, -1, 7, 0, B::DeepslateIronOre);
        set_ore(&mut g, 8, 0, 7, 0, B::IronOre);
        set_ore(&mut g, 8, -1, 7, 0, B::DeepslateIronOre);

        sculpt_chunk_veins(&mut g, &metas, fallbacks(), settings, 314, |_| false);
        for y in -8..8 {
            for lz in 0..16 {
                for lx in 0..16 {
                    if let Some(GridCell::Ore { state, .. }) = g.get_local(lx, y, lz) {
                        if y < 0 {
                            assert_eq!(state, B::DeepslateIronOre);
                        } else {
                            assert_eq!(state, B::IronOre);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn keeps_ancient_debris_strictly_buried_and_supports_modded_nether_end_ores() {
        let metas = vec![
            OreMeta {
                stone_variant: None,
                deepslate_variant: None,
                always_buried: true,
            },
            OreMeta {
                stone_variant: None,
                deepslate_variant: None,
                always_buried: false,
            },
            OreMeta {
                stone_variant: None,
                deepslate_variant: None,
                always_buried: false,
            },
        ];
        let settings = OreVeinSettings {
            air_exposure_discard: 0.0,
            thin_blobs: false,
            ..OreVeinSettings::default()
        };

        // Ancient debris adjacent to air must never place new exposed blocks.
        let mut nether = make_grid(0, 0, 8, 16, B::Netherrack);
        set_ore(&mut nether, 7, 15, 7, 0, B::AncientDebris);
        set_ore(&mut nether, 8, 15, 7, 0, B::AncientDebris);
        // Surround the entire layer at y=15 with air pockets above y=16.
        for lz in 0..16 {
            for lx in 0..16 {
                if (lx, lz) != (7, 7) && (lx, lz) != (8, 7) {
                    nether.set_local(lx, 16, lz, GridCell::Air);
                }
            }
        }
        sculpt_chunk_veins(&mut nether, &metas, fallbacks(), settings, 99, |_| false);
        for p in count_meta(&nether, 0) {
            if p != [7, 15, 7] && p != [8, 15, 7] {
                assert!(!is_air_exposed(&nether, [p[0], p[1], p[2]], &mut |_| false));
            }
        }

        // Modded Nether ore expands only into Netherrack.
        let mut mod_nether = make_grid(0, 0, 8, 16, B::Netherrack);
        for dx in 0..2 {
            for dz in 0..2 {
                set_ore(
                    &mut mod_nether,
                    7 + dx,
                    15,
                    7 + dz,
                    1,
                    B::ModCobaltNetherOre,
                );
            }
        }
        sculpt_chunk_veins(&mut mod_nether, &metas, fallbacks(), settings, 123, |_| {
            false
        });
        assert!(count_meta(&mod_nether, 1).len() > 4);

        // Modded End ore expands only into End Stone.
        let mut mod_end = make_grid(0, 0, 16, 16, B::EndStone);
        for dx in 0..2 {
            for dz in 0..2 {
                set_ore(&mut mod_end, 7 + dx, 24, 7 + dz, 2, B::ModEnderiumOre);
            }
        }
        sculpt_chunk_veins(&mut mod_end, &metas, fallbacks(), settings, 456, |_| false);
        assert!(count_meta(&mod_end, 2).len() > 4);
    }
}
