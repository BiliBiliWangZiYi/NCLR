//! Pure domain rules and catalog data for Hellish Trials (`hellish_trials`).
//!
//! Zero Horizon types and zero external crate dependencies so `tests/logic` compiles standalone.
//! Values match `HellishTrials-neoforge-1.0.5.jar` (MC 1.21.1, DataVersion 3955).

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "hellish_trials";

/// Upstream NeoForge version mirrored by this port.
pub const SOURCE_VERSION: &str = "1.0.5";

/// Target Minecraft dimension where Nether Trial Chambers generate.
pub const TARGET_DIMENSION: &str = "minecraft:the_nether";

/// Primary jigsaw structure ID.
pub const STRUCTURE_ID: &str = "hellish_trials:nether_trial";

/// Structure set ID controlling placement.
pub const STRUCTURE_SET_ID: &str = "hellish_trials:minor_structures";

/// Biome tag referenced by `nether_trial.json`.
pub const BIOME_TAG: &str = "#hellish_trials:has_structure/nether_trial_biomes";

/// Vanilla biome tag expanded inside `nether_trial_biomes.json`.
pub const REQUIRED_BIOME_TAG: &str = "#minecraft:is_nether";

/// Processor list ID applied to all structure pool elements.
pub const PROCESSOR_LIST_ID: &str = "hellish_trials:nether_trial_main";

/// Total number of `.nbt` jigsaw structure templates in the upstream jar.
pub const TOTAL_STRUCTURE_TEMPLATES: usize = 47;

/// The 3 `.nbt` templates present in the upstream jar that are not referenced by any template pool.
pub const UNREFERENCED_TEMPLATES: &[&str] = &[
    "hellish_trials:nether_trial/nether_trial_corridor_2_trap",
    "hellish_trials:nether_trial/nether_trial_corridor_center_0",
    "hellish_trials:nether_trial/nether_trial_corridor_center_1",
];

/// Source jar DataVersion (MC 1.21.1).
pub const SOURCE_DATA_VERSION: i32 = 3955;

/// Vanilla trial spawner default `spawn_range` when omitted in NBT.
pub const DEFAULT_SPAWN_RANGE: i32 = 4;

/// Vanilla trial spawner default `total_mobs` when omitted in NBT.
pub const DEFAULT_TOTAL_MOBS: f32 = 6.0;

/// Vanilla trial spawner default `simultaneous_mobs` when omitted in NBT.
pub const DEFAULT_SIMULTANEOUS_MOBS: f32 = 2.0;

/// Jigsaw structure specification matching `worldgen/structure/nether_trial.json`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StructureSpec {
    pub id: &'static str,
    pub start_pool: &'static str,
    pub start_jigsaw_name: &'static str,
    pub size: u32,
    pub max_distance_from_center: u32,
    pub start_height_absolute: i32,
    pub step: &'static str,
    pub terrain_adaptation: &'static str,
    pub liquid_settings: &'static str,
    pub use_expansion_hack: bool,
    pub biomes: &'static str,
}

/// Exact structure spec for `hellish_trials:nether_trial`.
pub const NETHER_TRIAL_STRUCTURE: StructureSpec = StructureSpec {
    id: STRUCTURE_ID,
    start_pool: "hellish_trials:nether_trial/nether_trial_start",
    start_jigsaw_name: "hellish_trials:start",
    size: 6,
    max_distance_from_center: 110,
    start_height_absolute: 10,
    step: "underground_structures",
    terrain_adaptation: "encapsulate",
    liquid_settings: "ignore_waterlogging",
    use_expansion_hack: false,
    biomes: BIOME_TAG,
};

/// `minecraft:random_spread` placement matching `worldgen/structure_set/minor_structures.json`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlacementSpec {
    pub structure_set_id: &'static str,
    pub structure_id: &'static str,
    pub weight: u32,
    pub salt: i32,
    pub spacing: i32,
    pub separation: i32,
    pub exclusion_other_set: &'static str,
    pub exclusion_chunk_count: i32,
}

/// Exact placement spec for `hellish_trials:minor_structures`.
pub const NETHER_TRIAL_PLACEMENT: PlacementSpec = PlacementSpec {
    structure_set_id: STRUCTURE_SET_ID,
    structure_id: STRUCTURE_ID,
    weight: 1,
    salt: 666_888_666,
    spacing: 45,
    separation: 25,
    exclusion_other_set: "minecraft:nether_complexes",
    exclusion_chunk_count: 10,
};

/// Vanilla `LegacyRandomSource` LCG constants used by `RandomSpreadStructurePlacement`.
const LCG_MULT: u64 = 0x5DEE_CE66_D;
const LCG_ADD: u64 = 0xB;
const LCG_MASK: u64 = (1u64 << 48) - 1;

/// Region coordinate `(region_x, region_z)` and deterministic start chunk `(chunk_x, chunk_z)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RegionPlacement {
    pub region_x: i32,
    pub region_z: i32,
    pub chunk_x: i32,
    pub chunk_z: i32,
    pub block_x: i32,
    pub block_z: i32,
}

/// Return the integer region index containing `chunk_coord` for a positive `spacing`.
pub fn region_coord(chunk_coord: i32, spacing: i32) -> i32 {
    chunk_coord.div_euclid(spacing)
}

/// Draw `next_int(bound)` from a masked `LegacyRandomSource` state (matching Java's `Random.nextInt(int)`).
fn lcg_next_int(state: &mut u64, bound: i32) -> i32 {
    debug_assert!(bound > 0);
    let b = bound as i64;
    if (b & -b) == b {
        *state = (state.wrapping_mul(LCG_MULT).wrapping_add(LCG_ADD)) & LCG_MASK;
        let bits = (*state >> 17) as i64;
        return ((b * bits) >> 31) as i32;
    }
    loop {
        *state = (state.wrapping_mul(LCG_MULT).wrapping_add(LCG_ADD)) & LCG_MASK;
        let bits = (*state >> 17) as i32;
        let val = bits % bound;
        if bits.wrapping_sub(val).wrapping_add(bound - 1) >= 0 {
            return val;
        }
    }
}

/// Seed `LegacyRandomSource` as vanilla `WorldgenRandom.setLargeFeatureWithSalt`.
fn large_feature_seed(world_seed: i64, region_x: i32, region_z: i32, salt: i32) -> u64 {
    let s = (region_x as i64)
        .wrapping_mul(341_873_128_712)
        .wrapping_add((region_z as i64).wrapping_mul(132_897_987_541))
        .wrapping_add(world_seed)
        .wrapping_add(salt as i64);
    (s as u64 ^ LCG_MULT) & LCG_MASK
}

/// Compute the deterministic `RandomSpread` candidate chunk inside `(region_x, region_z)`.
pub fn random_spread_chunk(
    spec: &PlacementSpec,
    world_seed: i64,
    region_x: i32,
    region_z: i32,
) -> RegionPlacement {
    let spread = (spec.spacing - spec.separation).max(1);
    let mut state = large_feature_seed(world_seed, region_x, region_z, spec.salt);
    let off_x = lcg_next_int(&mut state, spread);
    let off_z = lcg_next_int(&mut state, spread);
    let chunk_x = region_x * spec.spacing + off_x;
    let chunk_z = region_z * spec.spacing + off_z;
    RegionPlacement {
        region_x,
        region_z,
        chunk_x,
        chunk_z,
        block_x: chunk_x * 16 + 8,
        block_z: chunk_z * 16 + 8,
    }
}

/// Return the candidate start chunk for the region enclosing `(chunk_x, chunk_z)`.
pub fn region_for_chunk(
    spec: &PlacementSpec,
    world_seed: i64,
    chunk_x: i32,
    chunk_z: i32,
) -> RegionPlacement {
    let rx = region_coord(chunk_x, spec.spacing);
    let rz = region_coord(chunk_z, spec.spacing);
    random_spread_chunk(spec, world_seed, rx, rz)
}

/// Return true if `(chunk_x, chunk_z)` falls within Chebyshev distance `exclusion_chunk_count`
/// of any excluded structure start chunk (matching vanilla `ExclusionZone.isPlacementForbidden`).
pub fn is_excluded_by_zone(
    chunk_x: i32,
    chunk_z: i32,
    other_starts: &[(i32, i32)],
    exclusion_chunk_count: i32,
) -> bool {
    other_starts.iter().any(|&(ox, oz)| {
        (chunk_x - ox).abs() <= exclusion_chunk_count
            && (chunk_z - oz).abs() <= exclusion_chunk_count
    })
}

/// Return true if `(chunk_x, chunk_z)` is the exact placement chunk for its region.
pub fn is_candidate_start_chunk(
    spec: &PlacementSpec,
    world_seed: i64,
    chunk_x: i32,
    chunk_z: i32,
) -> bool {
    let p = region_for_chunk(spec, world_seed, chunk_x, chunk_z);
    p.chunk_x == chunk_x && p.chunk_z == chunk_z
}

/// Weighted entry inside a jigsaw template pool.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PoolEntry {
    pub location: &'static str,
    pub weight: u32,
}

/// Jigsaw template pool summary matching `worldgen/template_pool/nether_trial/*.json`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TemplatePoolSpec {
    pub id: &'static str,
    pub fallback: &'static str,
    pub entries: &'static [PoolEntry],
}

impl TemplatePoolSpec {
    /// Sum of all entry weights in this pool.
    pub fn total_weight(&self) -> u32 {
        self.entries.iter().map(|e| e.weight).sum()
    }

    /// Select an entry deterministically for `roll` (wrapped modulo `total_weight()`).
    pub fn pick(&self, roll: u32) -> Option<&'static str> {
        let total = self.total_weight();
        if total == 0 {
            return None;
        }
        let mut target = roll % total;
        for entry in self.entries {
            if target < entry.weight {
                return Some(entry.location);
            }
            target -= entry.weight;
        }
        self.entries.last().map(|e| e.location)
    }
}

const START_ENTRIES: &[PoolEntry] = &[PoolEntry {
    location: "hellish_trials:nether_trial/nether_trial_main_0",
    weight: 1,
}];

const CHAMBER_ENTRIES: &[PoolEntry] = &[
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_corridor_0", weight: 1 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_corridor_1", weight: 1 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_corridor_2", weight: 1 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_corridor_3", weight: 1 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_corridor_4", weight: 1 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_corridor_5", weight: 1 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_corridor_6", weight: 1 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_room_0", weight: 3 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_room_1", weight: 3 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_room_2", weight: 3 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_room_3", weight: 3 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_room_4", weight: 3 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_room_5", weight: 3 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_room_6", weight: 3 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_room_7", weight: 3 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_room_8", weight: 3 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_room_9", weight: 3 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_room_10", weight: 3 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_small_room_0", weight: 4 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_small_room_1", weight: 4 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_small_room_2", weight: 4 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_small_room_3", weight: 4 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_small_room_4", weight: 4 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_small_room_5", weight: 4 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_passage_0", weight: 3 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_passage_1", weight: 3 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_passage_2", weight: 3 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_passage_3", weight: 3 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_elevator_0", weight: 4 },
];

const CORRIDOR_ENTRIES: &[PoolEntry] = &[
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_corridor_0", weight: 4 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_corridor_1", weight: 4 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_corridor_2", weight: 4 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_corridor_3", weight: 1 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_corridor_4", weight: 4 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_corridor_5", weight: 4 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_corridor_6", weight: 1 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_room_7", weight: 3 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_room_8", weight: 3 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_room_9", weight: 3 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_room_10", weight: 3 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_elevator_0", weight: 4 },
];

const SPAWNER_ENTRIES: &[PoolEntry] = &[
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_spawner_0", weight: 1 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_spawner_1", weight: 1 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_spawner_2", weight: 1 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_spawner_3", weight: 1 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_spawner_4", weight: 1 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_spawner_5", weight: 1 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_spawner_6", weight: 1 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_spawner_7", weight: 1 },
];

const TERMINATOR_ENTRIES: &[PoolEntry] = &[
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_terminator_0", weight: 1 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_terminator_1", weight: 1 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_passage_terminator_0", weight: 1 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_passage_terminator_1", weight: 1 },
];

const VAULT_ENTRIES: &[PoolEntry] = &[
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_vault_0_normal", weight: 1 },
    PoolEntry { location: "hellish_trials:nether_trial/nether_trial_vault_1_ominous", weight: 1 },
];

/// All 6 template pools shipped by `hellish_trials`.
pub const TEMPLATE_POOLS: &[TemplatePoolSpec] = &[
    TemplatePoolSpec {
        id: "hellish_trials:nether_trial/nether_trial_start",
        fallback: "hellish_trials:nether_trial/nether_trial_terminators",
        entries: START_ENTRIES,
    },
    TemplatePoolSpec {
        id: "hellish_trials:nether_trial/nether_trial_chambers",
        fallback: "hellish_trials:nether_trial/nether_trial_terminators",
        entries: CHAMBER_ENTRIES,
    },
    TemplatePoolSpec {
        id: "hellish_trials:nether_trial/nether_trial_corridors",
        fallback: "hellish_trials:nether_trial/nether_trial_terminators",
        entries: CORRIDOR_ENTRIES,
    },
    TemplatePoolSpec {
        id: "hellish_trials:nether_trial/nether_trial_spawners",
        fallback: "hellish_trials:nether_trial/nether_trial_spawners",
        entries: SPAWNER_ENTRIES,
    },
    TemplatePoolSpec {
        id: "hellish_trials:nether_trial/nether_trial_terminators",
        fallback: "hellish_trials:nether_trial/nether_trial_terminators",
        entries: TERMINATOR_ENTRIES,
    },
    TemplatePoolSpec {
        id: "hellish_trials:nether_trial/nether_trial_vaults",
        fallback: "hellish_trials:nether_trial/nether_trial_vaults",
        entries: VAULT_ENTRIES,
    },
];

/// All 9 loot table identifiers shipped by `hellish_trials`.
pub const LOOT_TABLES: &[&str] = &[
    "hellish_trials:chests/nether_trial/nether_trial_dispenser_elevator",
    "hellish_trials:chests/nether_trial/nether_trial_dispenser_normal",
    "hellish_trials:chests/nether_trial/nether_trial_normal",
    "hellish_trials:chests/nether_trial/nether_trial_treasure",
    "hellish_trials:chests/nether_trial/nether_trial_vault_normal",
    "hellish_trials:chests/nether_trial/nether_trial_vault_ominous",
    "hellish_trials:pots/nether_trial/nether_trial_pots",
    "hellish_trials:spawners/nether_trial/nether_trial_normal",
    "hellish_trials:spawners/nether_trial/nether_trial_ominous",
];

/// Normal/ominous wave configuration for a Nether Trial spawner template.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpawnerWaveSpec {
    pub mob_id: &'static str,
    pub health: Option<f32>,
    pub spawn_range: Option<i32>,
    pub total_mobs: Option<f32>,
    pub total_mobs_added_per_player: Option<f32>,
    pub simultaneous_mobs: Option<f32>,
    pub simultaneous_mobs_added_per_player: Option<f32>,
    pub ticks_between_spawn: i32,
    pub has_visual_fire: bool,
    pub death_loot_empty: bool,
    pub entity_size: Option<i32>,
}

impl SpawnerWaveSpec {
    /// Effective spawn range after applying vanilla defaults.
    pub fn effective_spawn_range(&self) -> i32 {
        self.spawn_range.unwrap_or(DEFAULT_SPAWN_RANGE)
    }

    /// Effective total mobs after applying vanilla defaults.
    pub fn effective_total_mobs(&self) -> f32 {
        self.total_mobs.unwrap_or(DEFAULT_TOTAL_MOBS)
    }

    /// Effective simultaneous mobs after applying vanilla defaults.
    pub fn effective_simultaneous_mobs(&self) -> f32 {
        self.simultaneous_mobs.unwrap_or(DEFAULT_SIMULTANEOUS_MOBS)
    }
}

/// Complete profile for one of the 8 `nether_trial_spawner_*.nbt` templates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpawnerProfile {
    pub index: u8,
    pub template: &'static str,
    pub normal: SpawnerWaveSpec,
    pub ominous: SpawnerWaveSpec,
}

/// All 8 Nether Trial spawner profiles extracted from upstream NBT inspection.
pub const SPAWNER_PROFILES: &[SpawnerProfile] = &[
    SpawnerProfile {
        index: 0,
        template: "hellish_trials:nether_trial/nether_trial_spawner_0",
        normal: SpawnerWaveSpec { mob_id: "minecraft:skeleton", health: Some(18.0), spawn_range: Some(3), total_mobs: Some(8.0), total_mobs_added_per_player: None, simultaneous_mobs: Some(3.0), simultaneous_mobs_added_per_player: None, ticks_between_spawn: 10, has_visual_fire: false, death_loot_empty: false, entity_size: None },
        ominous: SpawnerWaveSpec { mob_id: "minecraft:skeleton", health: Some(20.0), spawn_range: Some(3), total_mobs: Some(10.0), total_mobs_added_per_player: None, simultaneous_mobs: Some(4.0), simultaneous_mobs_added_per_player: None, ticks_between_spawn: 10, has_visual_fire: false, death_loot_empty: false, entity_size: None },
    },
    SpawnerProfile {
        index: 1,
        template: "hellish_trials:nether_trial/nether_trial_spawner_1",
        normal: SpawnerWaveSpec { mob_id: "minecraft:skeleton", health: Some(16.0), spawn_range: Some(3), total_mobs: Some(8.0), total_mobs_added_per_player: None, simultaneous_mobs: Some(5.0), simultaneous_mobs_added_per_player: None, ticks_between_spawn: 10, has_visual_fire: false, death_loot_empty: false, entity_size: None },
        ominous: SpawnerWaveSpec { mob_id: "minecraft:skeleton", health: Some(20.0), spawn_range: Some(3), total_mobs: Some(10.0), total_mobs_added_per_player: None, simultaneous_mobs: Some(4.0), simultaneous_mobs_added_per_player: None, ticks_between_spawn: 10, has_visual_fire: false, death_loot_empty: false, entity_size: None },
    },
    SpawnerProfile {
        index: 2,
        template: "hellish_trials:nether_trial/nether_trial_spawner_2",
        normal: SpawnerWaveSpec { mob_id: "minecraft:wither_skeleton", health: Some(18.0), spawn_range: Some(3), total_mobs: None, total_mobs_added_per_player: Some(1.0), simultaneous_mobs: Some(3.0), simultaneous_mobs_added_per_player: Some(0.0), ticks_between_spawn: 10, has_visual_fire: false, death_loot_empty: false, entity_size: None },
        ominous: SpawnerWaveSpec { mob_id: "minecraft:wither_skeleton", health: Some(18.0), spawn_range: Some(3), total_mobs: None, total_mobs_added_per_player: Some(1.0), simultaneous_mobs: Some(3.0), simultaneous_mobs_added_per_player: Some(0.0), ticks_between_spawn: 10, has_visual_fire: false, death_loot_empty: false, entity_size: None },
    },
    SpawnerProfile {
        index: 3,
        template: "hellish_trials:nether_trial/nether_trial_spawner_3",
        normal: SpawnerWaveSpec { mob_id: "minecraft:wither_skeleton", health: Some(16.0), spawn_range: Some(3), total_mobs: None, total_mobs_added_per_player: Some(1.0), simultaneous_mobs: None, simultaneous_mobs_added_per_player: Some(0.0), ticks_between_spawn: 10, has_visual_fire: false, death_loot_empty: false, entity_size: None },
        ominous: SpawnerWaveSpec { mob_id: "minecraft:wither_skeleton", health: Some(18.0), spawn_range: Some(3), total_mobs: Some(8.0), total_mobs_added_per_player: Some(1.0), simultaneous_mobs: None, simultaneous_mobs_added_per_player: Some(0.0), ticks_between_spawn: 10, has_visual_fire: false, death_loot_empty: false, entity_size: None },
    },
    SpawnerProfile {
        index: 4,
        template: "hellish_trials:nether_trial/nether_trial_spawner_4",
        normal: SpawnerWaveSpec { mob_id: "minecraft:blaze", health: Some(16.0), spawn_range: None, total_mobs: Some(8.0), total_mobs_added_per_player: None, simultaneous_mobs: Some(3.0), simultaneous_mobs_added_per_player: None, ticks_between_spawn: 10, has_visual_fire: false, death_loot_empty: false, entity_size: None },
        ominous: SpawnerWaveSpec { mob_id: "minecraft:blaze", health: Some(16.0), spawn_range: None, total_mobs: Some(12.0), total_mobs_added_per_player: None, simultaneous_mobs: Some(5.0), simultaneous_mobs_added_per_player: Some(2.0), ticks_between_spawn: 10, has_visual_fire: false, death_loot_empty: false, entity_size: None },
    },
    SpawnerProfile {
        index: 5,
        template: "hellish_trials:nether_trial/nether_trial_spawner_5",
        normal: SpawnerWaveSpec { mob_id: "minecraft:breeze", health: Some(12.0), spawn_range: None, total_mobs: Some(3.0), total_mobs_added_per_player: None, simultaneous_mobs: Some(1.0), simultaneous_mobs_added_per_player: None, ticks_between_spawn: 10, has_visual_fire: true, death_loot_empty: false, entity_size: None },
        ominous: SpawnerWaveSpec { mob_id: "minecraft:breeze", health: Some(12.0), spawn_range: None, total_mobs: Some(4.0), total_mobs_added_per_player: None, simultaneous_mobs: None, simultaneous_mobs_added_per_player: Some(2.0), ticks_between_spawn: 10, has_visual_fire: true, death_loot_empty: false, entity_size: None },
    },
    SpawnerProfile {
        index: 6,
        template: "hellish_trials:nether_trial/nether_trial_spawner_6",
        normal: SpawnerWaveSpec { mob_id: "minecraft:magma_cube", health: None, spawn_range: Some(3), total_mobs: None, total_mobs_added_per_player: None, simultaneous_mobs: Some(3.0), simultaneous_mobs_added_per_player: Some(10.0), ticks_between_spawn: 10, has_visual_fire: false, death_loot_empty: false, entity_size: Some(2) },
        ominous: SpawnerWaveSpec { mob_id: "minecraft:magma_cube", health: None, spawn_range: Some(3), total_mobs: Some(8.0), total_mobs_added_per_player: None, simultaneous_mobs: Some(3.0), simultaneous_mobs_added_per_player: Some(10.0), ticks_between_spawn: 10, has_visual_fire: false, death_loot_empty: false, entity_size: Some(2) },
    },
    SpawnerProfile {
        index: 7,
        template: "hellish_trials:nether_trial/nether_trial_spawner_7",
        normal: SpawnerWaveSpec { mob_id: "minecraft:cave_spider", health: Some(1.0), spawn_range: Some(1), total_mobs: Some(40.0), total_mobs_added_per_player: Some(10.0), simultaneous_mobs: Some(40.0), simultaneous_mobs_added_per_player: Some(0.0), ticks_between_spawn: 2, has_visual_fire: false, death_loot_empty: true, entity_size: None },
        ominous: SpawnerWaveSpec { mob_id: "minecraft:cave_spider", health: Some(1.0), spawn_range: Some(1), total_mobs: Some(50.0), total_mobs_added_per_player: Some(10.0), simultaneous_mobs: Some(50.0), simultaneous_mobs_added_per_player: Some(0.0), ticks_between_spawn: 2, has_visual_fire: true, death_loot_empty: true, entity_size: None },
    },
];

/// Vault template specification matching `nether_trial_vault_*.nbt`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VaultProfile {
    pub template: &'static str,
    pub ominous: bool,
    pub key_item: &'static str,
    pub key_name: &'static str,
    pub key_color: &'static str,
    pub fire_resistant: bool,
    pub loot_table: &'static str,
}

/// Both Nether Trial vault profiles.
pub const VAULT_PROFILES: &[VaultProfile] = &[
    VaultProfile {
        template: "hellish_trials:nether_trial/nether_trial_vault_0_normal",
        ominous: false,
        key_item: "minecraft:trial_key",
        key_name: "Nether Trial Key",
        key_color: "red",
        fire_resistant: true,
        loot_table: "hellish_trials:chests/nether_trial/nether_trial_vault_normal",
    },
    VaultProfile {
        template: "hellish_trials:nether_trial/nether_trial_vault_1_ominous",
        ominous: true,
        key_item: "minecraft:ominous_trial_key",
        key_name: "Nether Trial Ominous Key",
        key_color: "aqua",
        fire_resistant: true,
        loot_table: "hellish_trials:chests/nether_trial/nether_trial_vault_ominous",
    },
];

/// MC 1.21.1 (DataVersion 3955) -> Horizon 26.4.1 schema compatibility item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SchemaGap {
    pub id: &'static str,
    pub runtime_bridged: bool,
    pub summary: &'static str,
}

/// Known format differences between the unmodified ARR jar (1.21.1) and Horizon 26.4.1.
pub const SCHEMA_GAPS: &[SchemaGap] = &[
    SchemaGap {
        id: "loot_table_keys",
        runtime_bridged: true,
        summary: "1.21.1 functions/conditions/function/condition keys, bare item/set_name types, untyped min/max counts, and single-element set_name lists are upgraded via loot_table_load.",
    },
    SchemaGap {
        id: "fire_resistant_component",
        runtime_bridged: true,
        summary: "minecraft:fire_resistant is rewritten to minecraft:damage_resistant (#minecraft:is_fire) in loot tables (loot_table_load) and in vault/spawner block entity NBT at runtime (nbt_compat).",
    },
    SchemaGap {
        id: "spawner_generic_attributes",
        runtime_bridged: true,
        summary: "1.21.1 minecraft:generic.* spawner attributes are renamed to unprefixed 26.4.1 IDs in place via nbt_compat (chunk_load->server_tick + scan) and applied via finalize_spawn.",
    },
    SchemaGap {
        id: "spawner_equipment_and_enchantments",
        runtime_bridged: true,
        summary: "1.21.1 HandItems/ArmorItems/DropChances and nested minecraft:enchantments.levels are migrated to 26.4.1 equipment/drop_chances/flat enchantments in place via nbt_compat.",
    },
    SchemaGap {
        id: "vault_key_custom_name_json",
        runtime_bridged: true,
        summary: "Vault config.key_item JSON-string minecraft:custom_name is converted to a 26.4.1 text component compound (with canonical repair from VAULT_PROFILES if stripped) via nbt_compat.",
    },
];

/// Return true if `id` is a valid Horizon/Minecraft resource identifier character sequence.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':')
        })
}

/// Qualify a bare identifier with `minecraft:`, leaving already-namespaced IDs unchanged.
pub fn qualify_mc_id(id: &str) -> String {
    if id.contains(':') {
        id.to_owned()
    } else {
        format!("minecraft:{id}")
    }
}

/// Map a MC 1.21.1 `minecraft:generic.*` attribute ID to its Horizon 26.4.1 unprefixed ID.
pub fn legacy_attribute_to_modern(id: &str) -> Option<&'static str> {
    match id {
        "minecraft:generic.max_health" | "generic.max_health" => Some("minecraft:max_health"),
        "minecraft:generic.attack_damage" | "generic.attack_damage" => Some("minecraft:attack_damage"),
        "minecraft:generic.knockback_resistance" | "generic.knockback_resistance" => Some("minecraft:knockback_resistance"),
        "minecraft:generic.movement_speed" | "generic.movement_speed" => Some("minecraft:movement_speed"),
        "minecraft:generic.follow_range" | "generic.follow_range" => Some("minecraft:follow_range"),
        "minecraft:generic.scale" | "generic.scale" => Some("minecraft:scale"),
        "minecraft:generic.armor" | "generic.armor" => Some("minecraft:armor"),
        "minecraft:generic.armor_toughness" | "generic.armor_toughness" => Some("minecraft:armor_toughness"),
        "minecraft:generic.attack_knockback" | "generic.attack_knockback" => Some("minecraft:attack_knockback"),
        "minecraft:generic.attack_speed" | "generic.attack_speed" => Some("minecraft:attack_speed"),
        "minecraft:generic.flying_speed" | "generic.flying_speed" => Some("minecraft:flying_speed"),
        "minecraft:generic.gravity" | "generic.gravity" => Some("minecraft:gravity"),
        "minecraft:generic.jump_strength" | "generic.jump_strength" => Some("minecraft:jump_strength"),
        "minecraft:generic.max_absorption" | "generic.max_absorption" => Some("minecraft:max_absorption"),
        "minecraft:generic.safe_fall_distance" | "generic.safe_fall_distance" => Some("minecraft:safe_fall_distance"),
        "minecraft:generic.fall_damage_multiplier" | "generic.fall_damage_multiplier" => Some("minecraft:fall_damage_multiplier"),
        "minecraft:generic.step_height" | "generic.step_height" => Some("minecraft:step_height"),
        _ => None,
    }
}

/// Return true if `dimension` is the Nether.
pub fn is_nether_dimension(dimension: &str) -> bool {
    dimension == TARGET_DIMENSION || dimension == "the_nether"
}

/// Return true if `loot_table_id` belongs to the `hellish_trials` namespace.
pub fn is_hellish_trials_loot_table(loot_table_id: &str) -> bool {
    loot_table_id.starts_with("hellish_trials:")
}

/// Return the canonical [`VaultProfile`] matching a vault `config.loot_table` ID, if any.
pub fn vault_profile_for_loot_table(loot_table_id: &str) -> Option<&'static VaultProfile> {
    VAULT_PROFILES.iter().find(|v| v.loot_table == loot_table_id)
}
