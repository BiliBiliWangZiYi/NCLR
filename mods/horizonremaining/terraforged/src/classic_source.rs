//! Biome source for the signed SDK's fixed Classic preset. It uses the kernel's
//! climate palette directly, so its landmarks differ from the biome mapper build.
use mod_api::BiomeSource;
use crate::{
    cell::{BiomeType, Cell},
    classic_biomes::{self, VARIANTS},
    kernel_sampler::KernelSampler,
    terrain::{Category, Terrain},
};

pub(super) struct ClassicSource(pub(super) super::BoundTerrain);

// The game resolves these IDs against the player's registry when it opens the world.
const PARENTS: &[&str] = &[
    "minecraft:badlands",
    "minecraft:beach",
    "minecraft:birch_forest",
    "minecraft:cold_ocean",
    "minecraft:dark_forest",
    "minecraft:deep_cold_ocean",
    "minecraft:deep_dark",
    "minecraft:deep_frozen_ocean",
    "minecraft:deep_lukewarm_ocean",
    "minecraft:deep_ocean",
    "minecraft:desert",
    "minecraft:dripstone_caves",
    "minecraft:flower_forest",
    "minecraft:forest",
    "minecraft:frozen_ocean",
    "minecraft:frozen_peaks",
    "minecraft:frozen_river",
    "minecraft:grove",
    "minecraft:jagged_peaks",
    "minecraft:jungle",
    "minecraft:lukewarm_ocean",
    "minecraft:lush_caves",
    "minecraft:meadow",
    "minecraft:ocean",
    "minecraft:old_growth_spruce_taiga",
    "minecraft:plains",
    "minecraft:river",
    "minecraft:savanna",
    "minecraft:savanna_plateau",
    "minecraft:snowy_beach",
    "minecraft:snowy_plains",
    "minecraft:snowy_taiga",
    "minecraft:stony_peaks",
    "minecraft:stony_shore",
    "minecraft:sunflower_plains",
    "minecraft:swamp",
    "minecraft:taiga",
    "minecraft:warm_ocean",
    "minecraft:windswept_savanna",
];

fn biomes() -> impl Iterator<Item = &'static str> {
    PARENTS.iter().copied().chain(VARIANTS)
}

fn parent(cell: &Cell, terrain: &Terrain, elevation: i32) -> &'static str {
    let temp = cell.region_temperature;
    let cold = temp < 0.25;
    let region = cell.macro_biome_id;
    match terrain.category() {
        Category::DeepOcean if cold => "minecraft:deep_frozen_ocean",
        Category::DeepOcean if temp < 0.4 => "minecraft:deep_cold_ocean",
        Category::DeepOcean if temp > 0.68 => "minecraft:deep_lukewarm_ocean",
        Category::DeepOcean => "minecraft:deep_ocean",
        Category::ShallowOcean if cold => "minecraft:frozen_ocean",
        Category::ShallowOcean if temp < 0.4 => "minecraft:cold_ocean",
        Category::ShallowOcean if temp > 0.8 => "minecraft:warm_ocean",
        Category::ShallowOcean if temp > 0.68 => "minecraft:lukewarm_ocean",
        Category::ShallowOcean => "minecraft:ocean",
        Category::Coast => "minecraft:stony_shore",
        Category::Beach if cold => "minecraft:snowy_beach",
        Category::Beach => "minecraft:beach",
        Category::River | Category::Lake if cold => "minecraft:frozen_river",
        Category::River | Category::Lake => "minecraft:river",
        Category::Wetland => "minecraft:swamp",
        _ if terrain.is_volcano() => "minecraft:stony_peaks",
        _ if terrain.is_mountain() && elevation > 145 => match temp {
            t if t < 0.37 => "minecraft:frozen_peaks",
            t if t > 0.65 => "minecraft:stony_peaks",
            _ => "minecraft:jagged_peaks",
        },
        _ if terrain.name() == "badlands" && temp > 0.45 => "minecraft:badlands",
        _ => match cell.biome {
            BiomeType::TropicalRainforest => "minecraft:jungle",
            BiomeType::Savanna if terrain.is_mountain() => "minecraft:windswept_savanna",
            BiomeType::Savanna if elevation > 94 || terrain.name() == "plateau" => {
                "minecraft:savanna_plateau"
            }
            BiomeType::Savanna => "minecraft:savanna",
            BiomeType::Desert if elevation > 90 || region < 0.4 => "minecraft:badlands",
            BiomeType::Desert => "minecraft:desert",
            BiomeType::TemperateRainforest if elevation < 69 => "minecraft:swamp",
            BiomeType::TemperateRainforest if region > 0.55 => "minecraft:dark_forest",
            BiomeType::TemperateRainforest => "minecraft:forest",
            BiomeType::TemperateForest if region < 0.38 => "minecraft:flower_forest",
            BiomeType::TemperateForest if region > 0.72 => "minecraft:birch_forest",
            BiomeType::TemperateForest => "minecraft:forest",
            BiomeType::Grassland | BiomeType::Steppe if elevation > 105 => "minecraft:meadow",
            BiomeType::Grassland if region > 0.8 => "minecraft:sunflower_plains",
            BiomeType::Grassland | BiomeType::Steppe => "minecraft:plains",
            BiomeType::ColdSteppe => "minecraft:old_growth_spruce_taiga",
            BiomeType::Taiga if cold => "minecraft:snowy_taiga",
            BiomeType::Taiga => "minecraft:taiga",
            BiomeType::Tundra if cell.region_moisture > 0.23 => "minecraft:snowy_taiga",
            BiomeType::Tundra => "minecraft:snowy_plains",
            BiomeType::Alpine if elevation > 100 => "minecraft:grove",
            BiomeType::Alpine => "minecraft:old_growth_spruce_taiga",
        },
    }
}

#[derive(Clone, Copy)]
struct Column {
    surface: &'static str,
    cave: &'static str,
    cave_ceiling: i32,
}

impl Column {
    fn at(self, quart_y: i32) -> &'static str {
        if quart_y < self.cave_ceiling {
            self.cave
        } else {
            self.surface
        }
    }
}

fn column(sampler: &KernelSampler, qx: i32, qz: i32) -> Column {
    // Structure searches sample sparse quart grids, far beyond loaded chunks.
    // Resolve climate and rivers without building a full erosion tile for each.
    let map = sampler.heightmap();
    let mut cell = Cell::default();
    map.apply(
        &mut cell,
        qx.wrapping_mul(4) as f32,
        qz.wrapping_mul(4) as f32,
        true,
    )
    .expect("Classic climate sample");
    let terrain = map.terrains.get(cell.terrain).expect("Classic terrain");
    // The normal tile pass assigns beach after erosion. Use a narrow shore
    // band here so isolated structure queries and generated chunks agree.
    let terrain = if (terrain.is_coast() || terrain.is_shallow_ocean())
        && cell.height > map.levels.water
        && cell.height <= map.levels.ground(5)
    {
        map.terrains.named("beach").expect("Classic beach")
    } else {
        terrain
    };
    let base = parent(&cell, terrain, map.levels.scale_f32(cell.height));
    let surface = classic_biomes::select(base, &cell, terrain);
    let (cave, cave_ceiling) = if terrain.is_mountain() && cell.macro_biome_id < 0.35 {
        ("minecraft:deep_dark", -8)
    } else if cell.region_moisture > 0.66 {
        ("minecraft:lush_caves", 0)
    } else if cell.region_moisture < 0.32 {
        ("minecraft:dripstone_caves", 0)
    } else {
        (surface, 0)
    };
    Column {
        surface,
        cave,
        cave_ceiling,
    }
}

fn cached_biome(
    seed: i64,
    [x, y, z]: [i32; 3],
    sample: impl FnOnce(i32, i32) -> Column,
) -> &'static str {
    // One worker asks for the same 4x4 quart columns at every height.
    // Cache only those columns. The source is exclusively for the fixed
    // preset, and no thread keeps a sampler or another world's tiles alive.
    type Slot = std::cell::Cell<Option<((i64, i32, i32), Column)>>;
    thread_local! {
        static COLUMNS: [Slot; 16] = const { [const { Slot::new(None) }; 16] };
    }
    let key = (seed, x, z);
    COLUMNS.with(|slots| {
        let slot = &slots[((z & 3) * 4 + (x & 3)) as usize];
        if let Some((cached, col)) = slot.get()
            && cached == key
        {
            return col.at(y);
        }
        let col = sample(x, z);
        slot.set(Some((key, col)));
        col.at(y)
    })
}

pub(super) fn feature_biome(sampler: &KernelSampler, seed: i64, pos: [i32; 3]) -> &'static str {
    cached_biome(seed, pos, |x, z| column(sampler, x, z))
}

impl BiomeSource for ClassicSource {
    fn possible_biomes(&self) -> Vec<String> {
        biomes().map(str::to_owned).collect()
    }

    fn noise_biome(&self, [x, y, z]: [i32; 3], seed: i64) -> u16 {
        let biome = cached_biome(seed, [x, y, z], |x, z| column(&self.0.sampler(seed), x, z));
        biomes()
            .position(|id| id == biome)
            .expect("declared Classic biome") as u16
    }
}

#[cfg(test)]
mod tests {
    use super::super::TerrainCatalog;
    use super::*;
    use std::collections::BTreeSet;
    use crate::{biome, terrain::TerrainRegistry};

    #[test]
    fn climate_and_landforms_can_reach_every_classic_variant() {
        let terrains = TerrainRegistry::new();
        let declared: BTreeSet<_> = biomes().collect();
        assert_eq!(declared.len(), biomes().count());
        let mut found = BTreeSet::new();
        for terrain in terrains.iter() {
            for biome in biome::ALL {
                for region_temperature in [0.15, 0.32, 0.5, 0.85] {
                    for (elevation, macro_biome_id) in [(67, 0.2), (101, 0.58), (158, 0.9)] {
                        for biome_region_id in [0.1875, 0.375, 0.5] {
                            let cell = Cell {
                                biome,
                                region_temperature,
                                macro_biome_id,
                                biome_region_id,
                                ..Cell::default()
                            };
                            let base = parent(&cell, terrain, elevation);
                            found.insert(classic_biomes::select(base, &cell, terrain));
                        }
                    }
                }
            }
        }
        assert!(found.is_subset(&declared));
        for id in VARIANTS {
            assert!(found.contains(id), "missing {id}");
        }
    }

    #[test]
    fn source_and_placement_agree_across_seeds_heights_and_slot_reuse() {
        let source = ClassicSource(TerrainCatalog::bundled().unwrap().bundled.bind());
        let ids = source.possible_biomes();
        for seed in [8675309, -46, 8675309] {
            let kernel = source.0.sampler(seed);
            for x in [-17, 47, -17] {
                for y in [16, -12, -1, 0, 16] {
                    let quart = [x, y, 21];
                    assert_eq!(
                        ids[source.noise_biome(quart, seed) as usize],
                        column(&kernel, x, 21).at(y)
                    );
                }
            }
        }
    }
}
