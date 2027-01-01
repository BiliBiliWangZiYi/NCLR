// The biomes the finders ask about: a name and the id it goes by here, nothing else. A biome that is not listed is the void.

pub mod biomes {
    pub const OCEAN: i32 = 0;
    pub const PLAINS: i32 = 1;
    pub const DESERT: i32 = 2;
    pub const MOUNTAINS: i32 = 3;
    pub const TAIGA: i32 = 5;
    pub const SWAMP: i32 = 6;
    pub const NETHER_WASTES: i32 = 8;
    pub const THE_END: i32 = 9;
    pub const FROZEN_OCEAN: i32 = 10;
    pub const SNOWY_TUNDRA: i32 = 12;
    pub const BEACH: i32 = 16;
    pub const DESERT_HILLS: i32 = 17;
    pub const MOUNTAIN_EDGE: i32 = 20;
    pub const JUNGLE: i32 = 21;
    pub const JUNGLE_HILLS: i32 = 22;
    pub const DEEP_OCEAN: i32 = 24;
    pub const SNOWY_BEACH: i32 = 26;
    pub const SNOWY_TAIGA: i32 = 30;
    pub const WOODED_MOUNTAINS: i32 = 34;
    pub const SAVANNA: i32 = 35;
    pub const SMALL_END_ISLANDS: i32 = 40;
    pub const END_MIDLANDS: i32 = 41;
    pub const END_HIGHLANDS: i32 = 42;
    pub const END_BARRENS: i32 = 43;
    pub const WARM_OCEAN: i32 = 44;
    pub const LUKEWARM_OCEAN: i32 = 45;
    pub const COLD_OCEAN: i32 = 46;
    pub const DEEP_WARM_OCEAN: i32 = 47;
    pub const DEEP_LUKEWARM_OCEAN: i32 = 48;
    pub const DEEP_COLD_OCEAN: i32 = 49;
    pub const DEEP_FROZEN_OCEAN: i32 = 50;
    pub const THE_VOID: i32 = 127;
    pub const DESERT_LAKES: i32 = 130;
    pub const GRAVELLY_MOUNTAINS: i32 = 131;
    pub const SWAMP_HILLS: i32 = 134;
    pub const MODIFIED_GRAVELLY_MOUNTAINS: i32 = 162;
    pub const BAMBOO_JUNGLE: i32 = 168;
    pub const BAMBOO_JUNGLE_HILLS: i32 = 169;
    pub const SOUL_SAND_VALLEY: i32 = 170;
    pub const CRIMSON_FOREST: i32 = 171;
    pub const WARPED_FOREST: i32 = 172;
    pub const BASALT_DELTAS: i32 = 173;
}

/// The name the game gives a biome, where it still has one of that name.
const NAMES: [(&str, i32); 30] = [
    ("ocean", biomes::OCEAN),
    ("plains", biomes::PLAINS),
    ("desert", biomes::DESERT),
    ("taiga", biomes::TAIGA),
    ("swamp", biomes::SWAMP),
    ("nether_wastes", biomes::NETHER_WASTES),
    ("the_end", biomes::THE_END),
    ("frozen_ocean", biomes::FROZEN_OCEAN),
    ("beach", biomes::BEACH),
    ("jungle", biomes::JUNGLE),
    ("deep_ocean", biomes::DEEP_OCEAN),
    ("snowy_beach", biomes::SNOWY_BEACH),
    ("snowy_taiga", biomes::SNOWY_TAIGA),
    ("savanna", biomes::SAVANNA),
    ("small_end_islands", biomes::SMALL_END_ISLANDS),
    ("end_midlands", biomes::END_MIDLANDS),
    ("end_highlands", biomes::END_HIGHLANDS),
    ("end_barrens", biomes::END_BARRENS),
    ("warm_ocean", biomes::WARM_OCEAN),
    ("lukewarm_ocean", biomes::LUKEWARM_OCEAN),
    ("cold_ocean", biomes::COLD_OCEAN),
    ("deep_lukewarm_ocean", biomes::DEEP_LUKEWARM_OCEAN),
    ("deep_cold_ocean", biomes::DEEP_COLD_OCEAN),
    ("deep_frozen_ocean", biomes::DEEP_FROZEN_OCEAN),
    ("the_void", biomes::THE_VOID),
    ("bamboo_jungle", biomes::BAMBOO_JUNGLE),
    ("soul_sand_valley", biomes::SOUL_SAND_VALLEY),
    ("crimson_forest", biomes::CRIMSON_FOREST),
    ("warped_forest", biomes::WARPED_FOREST),
    ("basalt_deltas", biomes::BASALT_DELTAS),
];

pub fn by_name(name: &str) -> Option<i32> {
    NAMES.iter().find(|(n, _)| *n == name).map(|(_, id)| *id)
}

/// By the name: every ocean of the game is called one.
pub fn is_ocean(id: i32) -> bool {
    NAMES.iter().any(|(n, i)| *i == id && n.ends_with("ocean"))
}
