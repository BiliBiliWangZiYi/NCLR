//! Pure domain rules for Illager-Warship (zero Horizon types; unit-tested in tests/logic).
//!
//! Upstream (`illagerwarship-1.0.1-neoforge-1.21.1.jar`) is a worldgen structure mod whose
//! Java entrypoint only provides an MCreator `workQueue` server-tick scheduler and an unused
//! network-message registry. This module encodes the exact structure metadata, placement math,
//! biome rules, and a clean-room `WorkQueue` matching upstream `IllagerwarshipMod`.

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "illagerwarship";

/// Jigsaw structure identifier.
pub const STRUCTURE_ID: &str = "illagerwarship:warship";

/// Structure set identifier.
pub const STRUCTURE_SET_ID: &str = "illagerwarship:warship";

/// Start template pool identifier.
pub const TEMPLATE_POOL_ID: &str = "illagerwarship:warship";

/// Active NBT template referenced by `template_pool/warship.json`.
pub const TEMPLATE_ID: &str = "illagerwarship:warshipfix";

/// Legacy/unused NBT template also bundled in the upstream jar.
pub const LEGACY_TEMPLATE_ID: &str = "illagerwarship:illager-warship";

/// Jigsaw depth (`size`) from `worldgen/structure/warship.json`.
pub const JIGSAW_SIZE: u32 = 1;

/// Horizontal `max_distance_from_center` from `worldgen/structure/warship.json`.
pub const MAX_DISTANCE_FROM_CENTER: u32 = 64;

/// `random_spread` spacing in chunks from `worldgen/structure_set/warship.json`.
pub const PLACEMENT_SPACING: i32 = 45;

/// `random_spread` separation in chunks from `worldgen/structure_set/warship.json`.
pub const PLACEMENT_SEPARATION: i32 = 35;

/// `random_spread` salt from `worldgen/structure_set/warship.json`.
pub const PLACEMENT_SALT: i32 = 1_421_089_960;

/// Active template (`warshipfix.nbt`) bounding dimensions `[x, y, z]`.
pub const TEMPLATE_SIZE: [i32; 3] = [25, 48, 48];

/// Active template (`warshipfix.nbt`) non-air block count.
pub const TEMPLATE_NON_AIR_BLOCKS: usize = 2_823;

/// Active template crew counts by vanilla entity id.
pub const CREW_PILLAGERS: u32 = 16;
pub const CREW_VINDICATORS: u32 = 3;
pub const CREW_ILLUSIONERS: u32 = 2;

/// Entity spawned by the warship's single monster spawner.
pub const SPAWNER_ENTITY: &str = "minecraft:pillager";

/// Exact nine ocean biomes where `illagerwarship:warship` generates.
pub const OCEAN_BIOMES: [&str; 9] = [
    "minecraft:cold_ocean",
    "minecraft:deep_cold_ocean",
    "minecraft:deep_frozen_ocean",
    "minecraft:deep_lukewarm_ocean",
    "minecraft:deep_ocean",
    "minecraft:frozen_ocean",
    "minecraft:lukewarm_ocean",
    "minecraft:ocean",
    "minecraft:warm_ocean",
];

/// Returns `true` if `id` contains only valid namespaced identifier characters.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase()
                || b.is_ascii_digit()
                || matches!(b, b'_' | b'-' | b'.' | b':' | b'/')
        })
}

/// Qualify a bare biome ID with `minecraft:`.
pub fn normalize_biome_id(biome: &str) -> String {
    if biome.contains(':') {
        biome.to_owned()
    } else {
        format!("minecraft:{biome}")
    }
}

/// Returns `true` if `biome` (qualified or bare) is one of the nine warship ocean biomes.
pub fn is_warship_biome(biome: &str) -> bool {
    let qualified = normalize_biome_id(biome);
    OCEAN_BIOMES.contains(&qualified.as_str())
}

/// Returns the valid in-region chunk offset range width (`spacing - separation`).
pub const fn placement_spread_range() -> i32 {
    PLACEMENT_SPACING - PLACEMENT_SEPARATION
}

/// Returns `true` when `(dx, dz)` is a valid `random_spread` offset inside a warship cell.
pub fn is_valid_placement_offset(dx: i32, dz: i32) -> bool {
    let limit = placement_spread_range();
    (0..limit).contains(&dx) && (0..limit).contains(&dz)
}

/// Computes the `random_spread` region coordinates for `(chunk_x, chunk_z)` using Euclidean
/// floor division by `PLACEMENT_SPACING`.
pub const fn region_coords(chunk_x: i32, chunk_z: i32) -> [i32; 2] {
    [
        chunk_x.div_euclid(PLACEMENT_SPACING),
        chunk_z.div_euclid(PLACEMENT_SPACING),
    ]
}

/// Returns a concise human-readable summary of the warship structure and placement rules.
pub fn structure_summary() -> String {
    format!(
        "Illager-Warship: structure={STRUCTURE_ID}, template={TEMPLATE_ID} ({}x{}x{}, {} blocks), \
         placement=random_spread(spacing={PLACEMENT_SPACING}, separation={PLACEMENT_SEPARATION}, salt={PLACEMENT_SALT}), \
         biomes={} ocean biomes, crew={CREW_PILLAGERS} pillagers/{CREW_VINDICATORS} vindicators/{CREW_ILLUSIONERS} illusioners, \
         spawner={SPAWNER_ENTITY}",
        TEMPLATE_SIZE[0],
        TEMPLATE_SIZE[1],
        TEMPLATE_SIZE[2],
        TEMPLATE_NON_AIR_BLOCKS,
        OCEAN_BIOMES.len(),
    )
}

/// A queued delayed task entry inside [`WorkQueue`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueuedWork {
    pub id: u64,
    pub remaining_ticks: u32,
    pub label: String,
}

/// Pure-Rust equivalent of upstream `IllagerwarshipMod`'s `workQueue` server-tick scheduler.
///
/// Upstream decrements every queued entry by 1 per `ServerTickEvent.Post` and executes entries
/// when their counter reaches `0`. Tasks with `delay_ticks == 0` are rejected (`None`) to avoid
/// upstream's unsigned/underflow leak where `0 -> -1` never triggers.
#[derive(Debug, Default)]
pub struct WorkQueue {
    next_id: u64,
    entries: Vec<QueuedWork>,
}

impl WorkQueue {
    /// Creates an empty work queue.
    pub fn new() -> Self {
        Self::default()
    }

    /// Enqueues a task to fire after `delay_ticks` (>= 1) server ticks.
    pub fn enqueue(&mut self, delay_ticks: u32, label: impl Into<String>) -> Option<u64> {
        if delay_ticks == 0 {
            return None;
        }
        self.next_id += 1;
        let id = self.next_id;
        self.entries.push(QueuedWork {
            id,
            remaining_ticks: delay_ticks,
            label: label.into(),
        });
        Some(id)
    }

    /// Advances every entry by one tick and returns all tasks that reached zero, in FIFO order.
    pub fn tick(&mut self) -> Vec<QueuedWork> {
        let mut due = Vec::new();
        let mut pending = Vec::with_capacity(self.entries.len());
        for mut entry in self.entries.drain(..) {
            entry.remaining_ticks -= 1;
            if entry.remaining_ticks == 0 {
                due.push(entry);
            } else {
                pending.push(entry);
            }
        }
        self.entries = pending;
        due
    }

    /// Number of tasks still waiting in the queue.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` when no tasks are pending.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}
