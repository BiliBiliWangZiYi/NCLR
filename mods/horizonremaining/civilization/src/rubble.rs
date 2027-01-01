//! Slice 1: Natural surface rock and mineral rubble clusters.
//!
//! Spawns loose piles of stone fragments (1-3 shards per block, 4 facings) across Overworld
//! surfaces in cohesive small clusters. Players can break a pile to collect all shards in it or
//! right-click with an empty hand to pick up one shard at a time.

use std::collections::BTreeMap;

use mod_api::{
    BiomeModifier, BiomeModifierOperation, Block, BlockFace, BlockKey, BlockPart, BlockProperties,
    BlockShapes, BlockStateProperty, BlockUpdateFlags, BlocksEvent, CanSurviveEvent, DatapackField,
    DatapackFieldKind, DatapackValue, FeatureContext, FeatureError, FeatureType, HeightmapType,
    InteractionResult, Item, ItemKey, ItemStack, ItemsEvent, LevelHost, PushReaction, Registrar,
    ServerHost, SoundSource, SupportType, UseWithoutItemEvent,
};

pub const SURFACE_RUBBLE_FEATURE_ID: &str = "civilization:surface_rubble_cluster";

const QUARTZITE: &str = "civilization:quartzite_rubble";
const BASALT_CHUNK: &str = "civilization:basalt_chunk";
const QUARTZITE_PEBBLE: &str = "civilization:quartzite_pebble";
pub(crate) const HAMMERSTONES: [&str; 2] = [BASALT_CHUNK, QUARTZITE_PEBBLE];

struct RockDef {
    block_id: &'static str,
    item_id: &'static str,
    /// `None` reuses an existing vanilla item (e.g. `minecraft:flint`).
    custom_item: bool,
    hardness: f32,
    sounds: &'static str,
    map_color: u8,
}

const ROCK_DEFS: &[RockDef] = &[
    RockDef {
        block_id: "civilization:pyrite_rubble",
        item_id: "civilization:pyrite",
        custom_item: true,
        hardness: 0.25,
        sounds: "minecraft:stone",
        map_color: 30,
    },
    RockDef {
        block_id: "civilization:obsidian_rubble",
        item_id: "civilization:obsidian_shard",
        custom_item: true,
        hardness: 0.25,
        sounds: "minecraft:obsidian",
        map_color: 29, // COLOR_BLACK
    },
    RockDef {
        block_id: "civilization:flint_rubble",
        item_id: "minecraft:flint",
        custom_item: false,
        hardness: 0.2,
        sounds: "minecraft:gravel",
        map_color: 11, // STONE
    },
    RockDef {
        block_id: "civilization:limestone_rubble",
        item_id: "civilization:limestone_chunk",
        custom_item: true,
        hardness: 0.15,
        sounds: "minecraft:calcite",
        map_color: 8, // SNOW / pale stone
    },
    RockDef {
        block_id: "civilization:sandstone_rubble",
        item_id: "civilization:sandstone_chunk",
        custom_item: true,
        hardness: 0.18,
        sounds: "minecraft:sandstone",
        map_color: 2, // SAND
    },
    RockDef {
        block_id: "civilization:basalt_rubble",
        item_id: BASALT_CHUNK,
        custom_item: true,
        hardness: 0.25,
        sounds: "minecraft:basalt",
        map_color: 21, // COLOR_GRAY
    },
    RockDef {
        block_id: QUARTZITE,
        item_id: QUARTZITE_PEBBLE,
        custom_item: true,
        hardness: 0.25,
        sounds: "minecraft:stone",
        map_color: 10,
    },
];

pub(crate) const FACINGS: [&str; 4] = ["north", "east", "south", "west"];

// Jungle variants use the ordinary forest's rubble rules. Outcrops have
// separate biome tags, including sandstone which only some forests get.
pub(crate) const FOREST_BIOMES: &[&str] = &[
    "minecraft:forest",
    "minecraft:jungle",
    "minecraft:sparse_jungle",
    "minecraft:bamboo_jungle",
    "minecraft:flower_forest",
    "minecraft:birch_forest",
    "minecraft:old_growth_birch_forest",
    "minecraft:dappled_forest",
    "minecraft:dark_forest",
    "minecraft:pale_garden",
    "minecraft:grove",
];
pub(crate) const TAIGA_BIOMES: &[&str] = &[
    "minecraft:taiga",
    "minecraft:snowy_taiga",
    "minecraft:old_growth_pine_taiga",
    "minecraft:old_growth_spruce_taiga",
];
pub(crate) const SAVANNA_BIOMES: &[&str] = &[
    "minecraft:savanna",
    "minecraft:savanna_plateau",
    "minecraft:windswept_savanna",
];
pub(crate) const MOUNTAIN_BIOMES: &[&str] = &[
    "minecraft:meadow",
    "minecraft:frozen_peaks",
    "minecraft:jagged_peaks",
    "minecraft:stony_peaks",
    "minecraft:snowy_slopes",
    "minecraft:cherry_grove",
];
pub(crate) const HILL_BIOMES: &[&str] = &[
    "minecraft:windswept_hills",
    "minecraft:windswept_forest",
    "minecraft:windswept_gravelly_hills",
];
pub(crate) const BADLANDS_BIOMES: &[&str] = &[
    "minecraft:badlands",
    "minecraft:eroded_badlands",
    "minecraft:wooded_badlands",
];
pub(crate) const BEACH_BIOMES: &[&str] = &["minecraft:beach", "minecraft:snowy_beach"];

pub(crate) const GROUND_BLOCKS: &[&str] = &[
    "minecraft:grass_block",
    "minecraft:dirt",
    "minecraft:coarse_dirt",
    "minecraft:podzol",
    "minecraft:rooted_dirt",
    "minecraft:mycelium",
    "minecraft:mud",
    "minecraft:moss_block",
    "minecraft:sand",
    "minecraft:red_sand",
    "minecraft:gravel",
    "minecraft:clay",
    "minecraft:calcite",
    "minecraft:sandstone",
    "minecraft:red_sandstone",
    "minecraft:stone",
    "minecraft:granite",
    "minecraft:diorite",
    "minecraft:andesite",
    "minecraft:deepslate",
    "minecraft:tuff",
    "minecraft:basalt",
    "minecraft:smooth_basalt",
    "minecraft:terracotta",
    "minecraft:snow_block",
    "minecraft:packed_ice",
];

fn rubble_outline_shapes() -> BlockShapes {
    let mut values = BTreeMap::new();
    values.insert("1".to_owned(), vec![[0.25, 0.0, 0.25, 0.75, 0.1875, 0.75]]);
    values.insert(
        "2".to_owned(),
        vec![[0.125, 0.0, 0.1875, 0.875, 0.1875, 0.8125]],
    );
    values.insert(
        "3".to_owned(),
        vec![[0.125, 0.0, 0.125, 0.875, 0.25, 0.875]],
    );
    BlockShapes {
        properties: vec!["count".to_owned()],
        values,
        default: None,
    }
}

fn rubble_collision_shapes() -> BlockShapes {
    let mut values = BTreeMap::new();
    for count in ["1", "2", "3"] {
        values.insert(count.to_owned(), Vec::new());
    }
    BlockShapes {
        properties: vec!["count".to_owned()],
        values,
        default: None,
    }
}

pub fn declare_blocks(event: &mut BlocksEvent<'_>) {
    for def in ROCK_DEFS {
        let mut block = Block::new(def.block_id, "minecraft:moss_carpet").with_item(false);
        block.properties = BlockProperties {
            hardness: Some(def.hardness),
            explosion_resistance: Some(0.25),
            requires_tool: Some(false),
            map_color: Some(def.map_color),
            sounds: Some(def.sounds.to_owned()),
            push_reaction: Some(PushReaction::Popped),
            occludes: Some(false),
            replaceable: Some(false),
            ..BlockProperties::default()
        };
        block.state_properties.insert(
            "count".to_owned(),
            BlockStateProperty::Enum {
                values: vec!["1".to_owned(), "2".to_owned(), "3".to_owned()],
            },
        );
        block.state_properties.insert(
            "facing".to_owned(),
            BlockStateProperty::Enum {
                values: FACINGS.iter().map(|s| (*s).to_owned()).collect(),
            },
        );
        block
            .default_state
            .insert("count".to_owned(), "1".to_owned());
        block
            .default_state
            .insert("facing".to_owned(), "north".to_owned());
        block.shapes = Some(rubble_outline_shapes());
        block.collision_shapes = Some(rubble_collision_shapes());
        block.block_item = Some(def.item_id.to_owned());
        event.blocks.push(block);
    }
}

pub fn declare_items(event: &mut ItemsEvent<'_>) {
    for def in ROCK_DEFS {
        if !def.custom_item {
            continue;
        }
        let mut item = Item::new(def.item_id, "minecraft:flint");
        item.max_stack_size = Some(64);
        item.block = Some(def.block_id.to_owned());
        event.items.push(item);
    }
}

struct RubbleBlockPart {
    item: ItemKey,
}

#[mod_api::horizon_part]
impl BlockPart for RubbleBlockPart {
    fn can_survive(&self, level: &dyn LevelHost, event: &mut CanSurviveEvent) -> Option<bool> {
        let below = [event.pos.x, event.pos.y - 1, event.pos.z];
        level.face_sturdy(below, BlockFace::Up, SupportType::Full)
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let state_str = host.block_state_string(event.state)?;
        let count = parse_count_property(&state_str)?;
        let player = host.player(event.click.player)?;
        let level = player.level(host)?;
        let pos = event.click.pos;

        let stack = ItemStack::new(self.item, 1)?;
        if player.give_stack(host, stack.clone()).is_err() {
            let _ = level.spawn_item(
                host,
                f64::from(pos[0]) + 0.5,
                f64::from(pos[1]) + 0.25,
                f64::from(pos[2]) + 0.5,
                stack,
                0,
            );
        }

        if count > 1 {
            let next = (count - 1).to_string();
            let _ = host.set_block_property(pos, "count", &next);
        } else {
            let _ = level.remove_block(host, pos, false);
        }

        let _ = level.play_sound(
            host,
            "minecraft:block.stone.break",
            [
                f64::from(pos[0]) + 0.5,
                f64::from(pos[1]) + 0.15,
                f64::from(pos[2]) + 0.5,
            ],
            SoundSource::Blocks,
            0.5,
            1.3,
        );
        Some(InteractionResult::Success)
    }
}

fn parse_count_property(serialized: &str) -> Option<u8> {
    let props = serialized.split_once('[')?.1.strip_suffix(']')?;
    for pair in props.split(',') {
        if let Some(value) = pair.strip_prefix("count=") {
            return value.parse::<u8>().ok().filter(|v| (1..=3).contains(v));
        }
    }
    None
}

struct SurfaceRubbleClusterFeature {
    rubble_blocks: Vec<(&'static str, BlockKey)>,
    ground_blocks: Vec<BlockKey>,
    quartzite: BlockKey,
    water: BlockKey,
}

impl SurfaceRubbleClusterFeature {
    fn new(r: &mut dyn Registrar) -> Self {
        let rubble_blocks = ROCK_DEFS
            .iter()
            .map(|def| (def.block_id, r.block_key(def.block_id)))
            .collect();
        let ground_blocks = GROUND_BLOCKS.iter().map(|id| r.block_key(id)).collect();
        Self {
            rubble_blocks,
            ground_blocks,
            quartzite: r.block_key(QUARTZITE),
            water: r.block_key("minecraft:water"),
        }
    }

    fn resolve_rubble(&self, block_id: &str) -> Option<BlockKey> {
        self.rubble_blocks
            .iter()
            .find_map(|(id, key)| (*id == block_id).then_some(*key))
    }

    fn is_natural_ground(&self, context: &dyn FeatureContext, block: BlockKey) -> bool {
        if self.ground_blocks.contains(&block) {
            return true;
        }
        context
            .metadata()
            .name(block)
            .ok()
            .is_some_and(is_natural_terracotta)
    }

    fn schema() -> Vec<DatapackField> {
        vec![
            DatapackField::required("block", DatapackFieldKind::Identifier),
            DatapackField::with_default(
                "min_piles",
                DatapackFieldKind::Int { min: 1, max: 20 },
                DatapackValue::Int(3),
            ),
            DatapackField::with_default(
                "max_piles",
                DatapackFieldKind::Int { min: 1, max: 24 },
                DatapackValue::Int(7),
            ),
            DatapackField::with_default(
                "radius",
                DatapackFieldKind::Int { min: 1, max: 6 },
                DatapackValue::Int(3),
            ),
        ]
    }
}

fn get_string<'a>(context: &'a dyn FeatureContext, field: &str) -> Option<&'a str> {
    match context.config().get(field)? {
        DatapackValue::Text(text) => Some(text.as_str()),
        _ => None,
    }
}

fn get_int(context: &dyn FeatureContext, field: &str, fallback: i32) -> i32 {
    match context.config().get(field) {
        Some(DatapackValue::Int(value)) => i32::try_from(*value).unwrap_or(fallback),
        _ => fallback,
    }
}

fn try_place_rubble(
    feature: &SurfaceRubbleClusterFeature,
    context: &mut dyn FeatureContext,
    rubble_block: BlockKey,
    x: i32,
    z: i32,
    origin_y: i32,
    min_y: i32,
    max_y: i32,
    count_str: &'static str,
    facing: &'static str,
) -> Option<i32> {
    let y = context.height(HeightmapType::MotionBlockingNoLeaves, x, z)?;
    if y <= min_y || y >= max_y {
        return None;
    }
    if (y - origin_y).abs() > 2 {
        return None;
    }

    let pos = [x, y, z];
    let below = [x, y - 1, z];
    if !context.ensure_can_write(pos) || !context.ensure_can_write(below) {
        return None;
    }

    let current = context.block(pos)?;
    if !context.is_air(current) {
        return None;
    }
    let ground = context.block(below)?;
    if context.is_air(ground) || !feature.is_natural_ground(context, ground.block()) {
        return None;
    }

    // A river biome can extend well up a slope. Keep pebbles within three
    // blocks of water, on dry ground at most one block above the waterline.
    if rubble_block == feature.quartzite {
        let near_water = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(dx, dz)| {
            (1..=3).any(|d| {
                (1..=2).any(|dy| {
                    context
                        .block([x + dx * d, y - dy, z + dz * d])
                        .is_some_and(|s| s.block() == feature.water)
                })
            })
        });
        if !near_water {
            return None;
        }
    }

    let state = context.state_with(rubble_block, &[("count", count_str), ("facing", facing)]);
    if context.set_block(pos, state, BlockUpdateFlags::CLIENTS) {
        Some(y)
    } else {
        None
    }
}

impl FeatureType for SurfaceRubbleClusterFeature {
    fn place(
        &self,
        context: &mut dyn FeatureContext,
        origin: [i32; 3],
    ) -> Result<bool, FeatureError> {
        let Some(block_id) = get_string(context, "block").map(str::to_owned) else {
            return Ok(false);
        };
        let Some(rubble_block) = self.resolve_rubble(&block_id) else {
            return Ok(false);
        };

        let min_piles = get_int(context, "min_piles", 3).max(1);
        let max_piles = get_int(context, "max_piles", 7).max(min_piles);
        let radius = get_int(context, "radius", 3).max(1);

        let min_y = context.min_y().unwrap_or(-64);
        let max_y = context.max_y().unwrap_or(320);

        let (ox, oz) = (origin[0], origin[2]);
        let Some(anchor_y) = context.height(HeightmapType::MotionBlockingNoLeaves, ox, oz) else {
            return Ok(false);
        };
        if anchor_y <= min_y || anchor_y >= max_y {
            return Ok(false);
        }

        let target = context
            .random()
            .next_int_between_inclusive(min_piles, max_piles);
        let mut placed_coords: Vec<(i32, i32)> = Vec::with_capacity(target as usize);

        let center_count = if context.random().next_int_bound(3) == 0 {
            "2"
        } else {
            "3"
        };
        let center_facing = FACINGS[context.random().next_int_bound(4) as usize];
        if try_place_rubble(
            self,
            context,
            rubble_block,
            ox,
            oz,
            anchor_y,
            min_y,
            max_y,
            center_count,
            center_facing,
        )
        .is_some()
        {
            placed_coords.push((ox, oz));
        }

        let max_attempts = target * 5;
        for _ in 0..max_attempts {
            if placed_coords.len() as i32 >= target {
                break;
            }
            // Sum two centered draws for a natural cluster biased toward the center pile.
            let dx = (context.random().next_int_between_inclusive(-radius, radius)
                + context.random().next_int_between_inclusive(-radius, radius))
                / 2;
            let dz = (context.random().next_int_between_inclusive(-radius, radius)
                + context.random().next_int_between_inclusive(-radius, radius))
                / 2;
            let (x, z) = (ox + dx, oz + dz);
            if placed_coords.contains(&(x, z)) {
                continue;
            }

            let dist_sq = dx * dx + dz * dz;
            let count_str = if dist_sq <= 1 {
                match context.random().next_int_bound(3) {
                    0 => "3",
                    1 => "2",
                    _ => "1",
                }
            } else if dist_sq <= 4 {
                if context.random().next_int_bound(3) == 0 {
                    "2"
                } else {
                    "1"
                }
            } else {
                "1"
            };
            let facing = FACINGS[context.random().next_int_bound(4) as usize];

            if try_place_rubble(
                self,
                context,
                rubble_block,
                x,
                z,
                anchor_y,
                min_y,
                max_y,
                count_str,
                facing,
            )
            .is_some()
            {
                placed_coords.push((x, z));
            }
        }

        Ok(!placed_coords.is_empty())
    }
}

pub(crate) fn is_natural_terracotta(name: &str) -> bool {
    name.ends_with("_terracotta") && !name.ends_with("glazed_terracotta")
}

fn collect_unique_biomes(groups: &[&[&str]]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for group in groups {
        for biome in *group {
            if !out.iter().any(|existing| existing == biome) {
                out.push((*biome).to_owned());
            }
        }
    }
    out
}

pub(crate) fn add_surface_features(
    r: &mut dyn Registrar,
    modifier_id: &str,
    biome_groups: &[&[&str]],
    feature: &str,
) {
    let modifier = BiomeModifier {
        biomes: collect_unique_biomes(biome_groups),
        operation: BiomeModifierOperation::AddFeatures {
            features: vec![feature.to_owned()],
            step: "vegetal_decoration".to_owned(),
        },
    };
    if let Err(err) = r.declare_biome_modifier(modifier_id, modifier) {
        eprintln!("[civilization] failed to declare biome modifier {modifier_id}: {err:?}");
    }
}

pub fn register(r: &mut dyn Registrar) {
    for def in ROCK_DEFS {
        let block = r.block_key(def.block_id);
        let item = r.item_key(def.item_id);
        r.block_part(block, RubbleBlockPart { item });
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        let feature = SurfaceRubbleClusterFeature::new(r);
        r.register_feature_type(
            SURFACE_RUBBLE_FEATURE_ID,
            SurfaceRubbleClusterFeature::schema(),
            feature,
        );
    }

    const SURFACE_BASE_BIOMES: &[&str] = &[
        "minecraft:plains",
        "minecraft:sunflower_plains",
        "minecraft:meadow",
        "minecraft:cherry_grove",
        "minecraft:river",
        "minecraft:desert",
        "minecraft:stony_shore",
        "minecraft:swamp",
        "minecraft:mangrove_swamp",
        "minecraft:snowy_plains",
        "minecraft:ice_spikes",
    ];
    const TEMPERATE_BASE_BIOMES: &[&str] = &[
        "minecraft:plains",
        "minecraft:sunflower_plains",
        "minecraft:meadow",
        "minecraft:cherry_grove",
        "minecraft:river",
    ];
    const LIMESTONE_BASE_BIOMES: &[&str] = &[
        "minecraft:plains",
        "minecraft:sunflower_plains",
        "minecraft:meadow",
        "minecraft:cherry_grove",
        "minecraft:river",
        "minecraft:stony_shore",
    ];
    const SANDSTONE_RICH_BASE_BIOMES: &[&str] = &["minecraft:desert", "minecraft:river"];
    const BASALT_RICH_BASE_BIOMES: &[&str] = &["minecraft:stony_shore"];
    const OBSIDIAN_RICH_BASE_BIOMES: &[&str] = &[
        "minecraft:stony_peaks",
        "minecraft:jagged_peaks",
        "minecraft:frozen_peaks",
        "minecraft:stony_shore",
    ];
    const OBSIDIAN_COMMON_BASE_BIOMES: &[&str] = &[
        "minecraft:plains",
        "minecraft:sunflower_plains",
        "minecraft:meadow",
        "minecraft:river",
    ];

    add_surface_features(
        r,
        "quartzite_riverbank",
        &[&["minecraft:river"]],
        "civilization:quartzite_riverbank",
    );
    add_surface_features(
        r,
        "pyrite_rubble_common",
        &[
            &["minecraft:river", "minecraft:stony_shore"],
            HILL_BIOMES,
            MOUNTAIN_BIOMES,
        ],
        "civilization:pyrite_rubble_common",
    );
    // Horizon's data-pack biome modifier loader requires concrete biome IDs in a list (no `#tags`).
    add_surface_features(
        r,
        "flint_rubble_common",
        &[
            SURFACE_BASE_BIOMES,
            FOREST_BIOMES,
            TAIGA_BIOMES,
            SAVANNA_BIOMES,
            MOUNTAIN_BIOMES,
            HILL_BIOMES,
            BADLANDS_BIOMES,
            BEACH_BIOMES,
        ],
        "civilization:flint_rubble_common",
    );
    add_surface_features(
        r,
        "limestone_rubble_common",
        &[
            LIMESTONE_BASE_BIOMES,
            FOREST_BIOMES,
            HILL_BIOMES,
            MOUNTAIN_BIOMES,
        ],
        "civilization:limestone_rubble_common",
    );
    add_surface_features(
        r,
        "sandstone_rubble_rich",
        &[
            SANDSTONE_RICH_BASE_BIOMES,
            BADLANDS_BIOMES,
            BEACH_BIOMES,
            SAVANNA_BIOMES,
        ],
        "civilization:sandstone_rubble_rich",
    );
    add_surface_features(
        r,
        "sandstone_rubble_sparse",
        &[TEMPERATE_BASE_BIOMES, FOREST_BIOMES],
        "civilization:sandstone_rubble_sparse",
    );
    add_surface_features(
        r,
        "basalt_rubble_rich",
        &[
            BASALT_RICH_BASE_BIOMES,
            HILL_BIOMES,
            MOUNTAIN_BIOMES,
            TAIGA_BIOMES,
        ],
        "civilization:basalt_rubble_rich",
    );
    add_surface_features(
        r,
        "basalt_rubble_common",
        &[TEMPERATE_BASE_BIOMES, FOREST_BIOMES],
        "civilization:basalt_rubble_common",
    );
    add_surface_features(
        r,
        "obsidian_rubble_rich",
        &[OBSIDIAN_RICH_BASE_BIOMES, HILL_BIOMES, BADLANDS_BIOMES],
        "civilization:obsidian_rubble_rich",
    );
    add_surface_features(
        r,
        "obsidian_rubble_common",
        &[
            OBSIDIAN_COMMON_BASE_BIOMES,
            FOREST_BIOMES,
            TAIGA_BIOMES,
            SAVANNA_BIOMES,
        ],
        "civilization:obsidian_rubble_common",
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::serde_json;
    use std::fs;

    const JUNGLES: [&str; 3] = [
        "minecraft:jungle",
        "minecraft:sparse_jungle",
        "minecraft:bamboo_jungle",
    ];

    #[test]
    fn jungles_share_the_forest_rubble_group() {
        assert!(FOREST_BIOMES.contains(&"minecraft:forest"));
        for biome in JUNGLES {
            assert!(FOREST_BIOMES.contains(&biome), "{biome}");
        }
    }

    #[test]
    fn jungle_outcrop_tags_match_ordinary_forest() {
        let tags = "data/civilization/tags/worldgen/biome/has_structure";
        for rock in [
            "flint",
            "basalt",
            "limestone",
            "obsidian",
            "sandstone",
            "pyrite",
        ] {
            let path = format!("{tags}/{rock}_outcrop.json");
            let tag: serde_json::Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
            let biomes = tag["values"].as_array().unwrap();
            let includes = |id: &str| biomes.iter().any(|b| b == id);
            let forest = includes("minecraft:forest");
            assert_eq!(forest, rock != "pyrite", "{rock}");
            for biome in JUNGLES {
                assert_eq!(includes(biome), forest, "{biome} / {rock}");
            }
        }
    }
}
