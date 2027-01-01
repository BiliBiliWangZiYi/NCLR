//! Pure domain rules for Everything is Copper (`everythingcopper`).
//!
//! Zero Horizon types; unit-tested directly in `tests/logic`.
//! Every constant, block ID, item ID, durability, defense, speed modifier,
//! probability, and state transition matches `everythingcopper-1.21.1-2.4.5.jar`.

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "everythingcopper";

/// Custom data component storing an oxidizable copper item's oxidation stage.
pub const COMPONENT_OXIDATION_STATE: &str = "everythingcopper:oxidation_state";

/// Custom data component storing whether an oxidizable copper item is waxed.
pub const COMPONENT_WAXED: &str = "everythingcopper:waxed";

/// Copper tool tier stats (`ICopperItem.COPPER_TIER`).
pub const TOOL_DURABILITY: u32 = 180;
pub const TOOL_MINING_SPEED: f32 = 7.0;
pub const TOOL_ATTACK_DAMAGE_BONUS: f32 = 1.8;
pub const TOOL_ENCHANTABILITY: u32 = 18;
pub const SHEARS_DURABILITY: u32 = 200;

/// Copper armor material stats (`ModArmorMaterials.COPPER_MATERIAL`).
pub const ARMOR_ENCHANTABILITY: u32 = 12;
pub const ARMOR_TOUGHNESS: f32 = 0.0;
pub const ARMOR_KNOCKBACK_RESISTANCE: f32 = 0.1;
pub const ARMOR_DEFENSE_HELMET: u32 = 2;
pub const ARMOR_DEFENSE_CHESTPLATE: u32 = 5;
pub const ARMOR_DEFENSE_LEGGINGS: u32 = 4;
pub const ARMOR_DEFENSE_BOOTS: u32 = 2;
pub const ARMOR_DEFENSE_BODY: u32 = 3;

pub const ARMOR_DURABILITY_HELMET: u32 = 180;
pub const ARMOR_DURABILITY_CHESTPLATE: u32 = 280;
pub const ARMOR_DURABILITY_LEGGINGS: u32 = 250;
pub const ARMOR_DURABILITY_BOOTS: u32 = 210;

/// Item weathering probability per eligible inventory tick (`ICopperItem.weatheringTick`).
pub const ITEM_OXIDATION_CHANCE: f32 = 1.896_296_3e-4;

/// Base block oxidation probability per random tick (vanilla `WeatheringCopper.changeOverTime`).
pub const BLOCK_OXIDATION_BASE_CHANCE: f32 = 0.056_888_89;

/// Copper golem weathering check interval in ticks (`CopperGolem.tick`).
pub const GOLEM_WEATHER_INTERVAL_TICKS: u64 = 369;

/// Copper golem oxidation probability on each check tick (`CopperGolem.tick`).
pub const GOLEM_WEATHER_CHANCE: f32 = 0.005_688_889;

/// Copper golem hitbox dimensions (`ModEntities.COPPER_GOLEM`).
pub const GOLEM_WIDTH: f32 = 1.4;
pub const GOLEM_HEIGHT: f32 = 2.7;

/// Copper golem entity tag used to identify Horizon's copper golem entity proxy.
pub const GOLEM_TAG: &str = "everythingcopper:copper_golem";

/// Weathering Station tank and work parameters (`WeatheringStationBlockEntity`).
pub const STATION_TANK_CAPACITY_MB: u32 = 10_000;
pub const STATION_WATER_BUCKET_MB: u32 = 1_000;
pub const STATION_WATER_COST_MB: u32 = 100;
pub const STATION_WORK_TICKS: u32 = 200;
pub const STATION_SLOT_INPUT: usize = 0;
pub const STATION_SLOT_FUEL: usize = 1;
pub const STATION_SLOT_OUTPUT: usize = 2;
pub const STATION_SLOT_COUNT: usize = 3;

/// Copper poisoning effect color (`ModEffects.COPPER_POISONING`).
pub const COPPER_POISONING_COLOR: u32 = 12_741_452;

/// Default amplifier applied when eating a copper nugget (`ModEffects.NUGGY`).
pub const NUGGET_POISON_AMPLIFIER: u32 = 1;
/// Default duration in ticks applied when eating a copper nugget (`ModEffects.NUGGY`).
pub const NUGGET_POISON_DURATION_TICKS: i32 = 1;

/// Weathering stages for copper blocks, items, and golems.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum WeatherState {
    #[default]
    Unaffected,
    Exposed,
    Weathered,
    Oxidized,
}

impl WeatherState {
    /// Canonical lowercase string matching `ModDataComponents.OXIDATION_STATE`.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Unaffected => "unaffected",
            Self::Exposed => "exposed",
            Self::Weathered => "weathered",
            Self::Oxidized => "oxidized",
        }
    }

    /// Parse a weathering stage string (case-insensitive); defaults to `None` on unknown text.
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "unaffected" | "none" | "" => Some(Self::Unaffected),
            "exposed" => Some(Self::Exposed),
            "weathered" => Some(Self::Weathered),
            "oxidized" => Some(Self::Oxidized),
            _ => None,
        }
    }

    /// Ordinal 0..=3 matching vanilla `WeatheringCopper.WeatherState`.
    pub const fn ordinal(self) -> u8 {
        match self {
            Self::Unaffected => 0,
            Self::Exposed => 1,
            Self::Weathered => 2,
            Self::Oxidized => 3,
        }
    }

    /// Next oxidation stage (`WeatheringUtils.nextState`).
    pub const fn next(self) -> Self {
        match self {
            Self::Unaffected => Self::Exposed,
            Self::Exposed => Self::Weathered,
            Self::Weathered | Self::Oxidized => Self::Oxidized,
        }
    }

    /// Previous oxidation stage (`WeatheringUtils.prevState`).
    pub const fn prev(self) -> Self {
        match self {
            Self::Oxidized => Self::Weathered,
            Self::Weathered => Self::Exposed,
            Self::Exposed | Self::Unaffected => Self::Unaffected,
        }
    }

    /// Prefix used in block/item IDs (`""`, `"exposed_"`, `"weathered_"`, `"oxidized_"`).
    pub const fn id_prefix(self) -> &'static str {
        match self {
            Self::Unaffected => "",
            Self::Exposed => "exposed_",
            Self::Weathered => "weathered_",
            Self::Oxidized => "oxidized_",
        }
    }

    /// Whether this stage can oxidize further (ignoring waxing).
    pub const fn can_advance(self) -> bool {
        !matches!(self, Self::Oxidized)
    }

    /// Whether this stage can be scraped back (ignoring waxing).
    pub const fn can_scrape(self) -> bool {
        !matches!(self, Self::Unaffected)
    }

    /// Copper golem movement speed modifier (`IWeatheringEntity.speedModifier`).
    pub const fn golem_speed_modifier(self) -> f32 {
        match self {
            Self::Unaffected => 1.1,
            Self::Exposed => 1.0,
            Self::Weathered => 0.9,
            Self::Oxidized => 0.8,
        }
    }

    /// Copper button press duration in ticks (`CopperButton.getPressDuration`).
    pub const fn button_press_ticks(self) -> u32 {
        match self {
            Self::Unaffected => 30,
            Self::Exposed => 35,
            Self::Weathered => 40,
            Self::Oxidized => 45,
        }
    }

    /// Vanilla `WeatheringCopper.getChanceModifier()` multiplier.
    pub const fn chance_modifier(self) -> f32 {
        match self {
            Self::Unaffected => 0.75,
            Self::Exposed | Self::Weathered | Self::Oxidized => 1.0,
        }
    }

    /// Numeric float value matching `ICopperItem.getStateAsFloat`.
    pub const fn as_float(self) -> f32 {
        self.ordinal() as f32
    }

    /// All four oxidation stages in chronological order.
    pub const ALL: [Self; 4] = [Self::Unaffected, Self::Exposed, Self::Weathered, Self::Oxidized];
}

/// Validates a Horizon namespaced or bare lowercase identifier.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':')
        })
}

/// Families of copper blocks registered by `ModBlocks`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BlockFamily {
    WeatheringStation,
    Bars,
    PressurePlate,
    Hopper,
    Lantern,
    SoulLantern,
    Anvil,
    ChippedAnvil,
    DamagedAnvil,
    Chain,
    Rail,
    Ladder,
    Button,
}

impl BlockFamily {
    /// Horizon 26.4.1 vanilla template block id for this family.
    pub const fn template(self) -> &'static str {
        match self {
            Self::WeatheringStation => "minecraft:cauldron",
            Self::Bars => "minecraft:iron_bars",
            Self::PressurePlate => "minecraft:heavy_weighted_pressure_plate",
            Self::Hopper => "minecraft:hopper",
            Self::Lantern => "minecraft:lantern",
            Self::SoulLantern => "minecraft:soul_lantern",
            Self::Anvil => "minecraft:anvil",
            Self::ChippedAnvil => "minecraft:chipped_anvil",
            Self::DamagedAnvil => "minecraft:damaged_anvil",
            // Horizon 26.4.1 renamed `minecraft:chain` to `minecraft:iron_chain`.
            Self::Chain => "minecraft:iron_chain",
            Self::Rail => "minecraft:rail",
            Self::Ladder => "minecraft:ladder",
            Self::Button => "minecraft:stone_button",
        }
    }

    /// Valid real block ID used for `"sounds"` in Horizon 26.4.1.
    pub const fn sound_block(self) -> &'static str {
        match self {
            Self::WeatheringStation => "minecraft:oak_planks",
            Self::Anvil | Self::ChippedAnvil | Self::DamagedAnvil => "minecraft:anvil",
            Self::Lantern | Self::SoulLantern => "minecraft:lantern",
            Self::Chain => "minecraft:iron_chain",
            Self::Ladder => "minecraft:copper_block",
            Self::Bars | Self::PressurePlate | Self::Hopper | Self::Rail | Self::Button => {
                "minecraft:copper_block"
            }
        }
    }

    /// Light emission level (0..=15).
    pub const fn light_level(self) -> u8 {
        match self {
            Self::Lantern => 15,
            Self::SoulLantern => 10,
            _ => 0,
        }
    }

    /// Base destroy hardness in seconds (None = inherit template).
    pub const fn hardness(self) -> Option<f32> {
        match self {
            Self::WeatheringStation => Some(2.5),
            _ => None,
        }
    }

    /// Whether drops require the matching tool (None = inherit template).
    pub const fn requires_tool(self) -> Option<bool> {
        match self {
            Self::WeatheringStation => Some(false),
            _ => None,
        }
    }

    /// Whether this family oxidizes and can be waxed.
    pub const fn is_weatherable(self) -> bool {
        !matches!(self, Self::WeatheringStation)
    }

    /// Suffix used in block IDs (`"copper_bars"`, `"chipped_copper_anvil"`, etc.).
    pub const fn suffix(self) -> &'static str {
        match self {
            Self::WeatheringStation => "weathering_station",
            Self::Bars => "copper_bars",
            Self::PressurePlate => "copper_pressure_plate",
            Self::Hopper => "copper_hopper",
            Self::Lantern => "copper_lantern",
            Self::SoulLantern => "copper_soul_lantern",
            Self::Anvil => "copper_anvil",
            Self::ChippedAnvil => "chipped_copper_anvil",
            Self::DamagedAnvil => "damaged_copper_anvil",
            Self::Chain => "copper_chain",
            Self::Rail => "copper_rail",
            Self::Ladder => "copper_ladder",
            Self::Button => "copper_button",
        }
    }

    /// All 12 weatherable families (each yields 4 states × 2 waxed = 8 blocks -> 96 blocks).
    pub const WEATHERABLE: [Self; 12] = [
        Self::Bars,
        Self::PressurePlate,
        Self::Hopper,
        Self::Lantern,
        Self::SoulLantern,
        Self::Anvil,
        Self::ChippedAnvil,
        Self::DamagedAnvil,
        Self::Chain,
        Self::Rail,
        Self::Ladder,
        Self::Button,
    ];
}

/// Specification for one of the 97 blocks in `everythingcopper`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockSpec {
    pub path: String,
    pub id: String,
    pub family: BlockFamily,
    pub state: WeatherState,
    pub waxed: bool,
}

impl BlockSpec {
    /// Whether this block should randomly tick to weather naturally.
    pub const fn random_ticks(&self) -> bool {
        self.family.is_weatherable() && !self.waxed && self.state.can_advance()
    }
}

/// Build the canonical path for a family + weather state + waxed flag.
pub fn block_path(family: BlockFamily, state: WeatherState, waxed: bool) -> String {
    if family == BlockFamily::WeatheringStation {
        return "weathering_station".to_string();
    }
    let wax = if waxed { "waxed_" } else { "" };
    let dmg = match family {
        BlockFamily::ChippedAnvil => "chipped_",
        BlockFamily::DamagedAnvil => "damaged_",
        _ => "",
    };
    let base = match family {
        BlockFamily::ChippedAnvil | BlockFamily::DamagedAnvil => "copper_anvil",
        other => other.suffix(),
    };
    format!("{wax}{dmg}{}{base}", state.id_prefix())
}

/// Full namespaced block ID (`everythingcopper:<path>`).
pub fn block_id(family: BlockFamily, state: WeatherState, waxed: bool) -> String {
    format!("{MOD_ID}:{}", block_path(family, state, waxed))
}

/// All 97 blocks registered by Everything is Copper (`ModBlocks`).
pub fn all_blocks() -> Vec<BlockSpec> {
    let mut out = Vec::with_capacity(97);
    out.push(BlockSpec {
        path: "weathering_station".to_string(),
        id: format!("{MOD_ID}:weathering_station"),
        family: BlockFamily::WeatheringStation,
        state: WeatherState::Unaffected,
        waxed: false,
    });
    for family in BlockFamily::WEATHERABLE {
        for waxed in [false, true] {
            for state in WeatherState::ALL {
                let path = block_path(family, state, waxed);
                let id = format!("{MOD_ID}:{path}");
                out.push(BlockSpec {
                    path,
                    id,
                    family,
                    state,
                    waxed,
                });
            }
        }
    }
    out
}

/// All 8 copper hopper block IDs (for hopper block entity membership).
pub fn copper_hopper_ids() -> Vec<String> {
    let mut out = Vec::with_capacity(8);
    for waxed in [false, true] {
        for state in WeatherState::ALL {
            out.push(block_id(BlockFamily::Hopper, state, waxed));
        }
    }
    out
}

/// Parse a `everythingcopper:*` block ID into `(family, state, waxed)`.
pub fn parse_block_id(id: &str) -> Option<(BlockFamily, WeatherState, bool)> {
    let path = id.strip_prefix("everythingcopper:").unwrap_or(id);
    if path == "weathering_station" {
        return Some((BlockFamily::WeatheringStation, WeatherState::Unaffected, false));
    }
    let (waxed, rest) = match path.strip_prefix("waxed_") {
        Some(r) => (true, r),
        None => (false, path),
    };
    let (is_chipped, is_damaged, rest) = if let Some(r) = rest.strip_prefix("chipped_") {
        (true, false, r)
    } else if let Some(r) = rest.strip_prefix("damaged_") {
        (false, true, r)
    } else {
        (false, false, rest)
    };
    let (state, suffix) = if let Some(r) = rest.strip_prefix("exposed_") {
        (WeatherState::Exposed, r)
    } else if let Some(r) = rest.strip_prefix("weathered_") {
        (WeatherState::Weathered, r)
    } else if let Some(r) = rest.strip_prefix("oxidized_") {
        (WeatherState::Oxidized, r)
    } else {
        (WeatherState::Unaffected, rest)
    };
    let family = match suffix {
        "copper_bars" if !is_chipped && !is_damaged => BlockFamily::Bars,
        "copper_pressure_plate" if !is_chipped && !is_damaged => BlockFamily::PressurePlate,
        "copper_hopper" if !is_chipped && !is_damaged => BlockFamily::Hopper,
        "copper_lantern" if !is_chipped && !is_damaged => BlockFamily::Lantern,
        "copper_soul_lantern" if !is_chipped && !is_damaged => BlockFamily::SoulLantern,
        "copper_anvil" if is_chipped => BlockFamily::ChippedAnvil,
        "copper_anvil" if is_damaged => BlockFamily::DamagedAnvil,
        "copper_anvil" => BlockFamily::Anvil,
        "copper_chain" if !is_chipped && !is_damaged => BlockFamily::Chain,
        "copper_rail" if !is_chipped && !is_damaged => BlockFamily::Rail,
        "copper_ladder" if !is_chipped && !is_damaged => BlockFamily::Ladder,
        "copper_button" if !is_chipped && !is_damaged => BlockFamily::Button,
        _ => return None,
    };
    Some((family, state, waxed))
}

/// Next oxidation stage for an unwaxed oxidizable `everythingcopper:*` block.
pub fn next_oxidized_block(id: &str) -> Option<String> {
    let (family, state, waxed) = parse_block_id(id)?;
    if !family.is_weatherable() || waxed || !state.can_advance() {
        return None;
    }
    Some(block_id(family, state.next(), false))
}

/// Previous oxidation stage for an unwaxed weathered `everythingcopper:*` block.
pub fn prev_oxidized_block(id: &str) -> Option<String> {
    let (family, state, waxed) = parse_block_id(id)?;
    if !family.is_weatherable() || waxed || !state.can_scrape() {
        return None;
    }
    Some(block_id(family, state.prev(), false))
}

/// Waxed equivalent of an unwaxed `everythingcopper:*` block.
pub fn waxed_block(id: &str) -> Option<String> {
    let (family, state, waxed) = parse_block_id(id)?;
    if !family.is_weatherable() || waxed {
        return None;
    }
    Some(block_id(family, state, true))
}

/// Unwaxed equivalent of a waxed `everythingcopper:*` block.
pub fn unwaxed_block(id: &str) -> Option<String> {
    let (family, state, waxed) = parse_block_id(id)?;
    if !family.is_weatherable() || !waxed {
        return None;
    }
    Some(block_id(family, state, false))
}

/// Replace the block ID inside a serialized blockstate string, preserving properties.
/// Example: `("everythingcopper:copper_lantern[hanging=true]", "everythingcopper:exposed_copper_lantern")`
/// -> `"everythingcopper:exposed_copper_lantern[hanging=true]"`.
pub fn replace_block_state_name(state_str: &str, new_block_id: &str) -> String {
    match state_str.find('[') {
        Some(idx) => format!("{new_block_id}{}", &state_str[idx..]),
        None => new_block_id.to_string(),
    }
}

/// Next damaged state for a copper anvil (`CopperAnvil.buildAnvilMap`).
/// Preserves oxidation stage and waxed flag; returns `None` if already `damaged_*` or not an anvil.
pub fn damage_copper_anvil(id: &str) -> Option<String> {
    let (family, state, waxed) = parse_block_id(id)?;
    let next_family = match family {
        BlockFamily::Anvil => BlockFamily::ChippedAnvil,
        BlockFamily::ChippedAnvil => BlockFamily::DamagedAnvil,
        _ => return None,
    };
    Some(block_id(next_family, state, waxed))
}

/// Result of using an axe or honeycomb on a copper block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockTransform {
    pub next_block: String,
    pub action: &'static str,
    pub consumes_item: bool,
    pub damages_tool: bool,
}

/// Compute right-click transformation for a copper block given the held item ID.
pub fn interact_copper_block(block_id: &str, held_item_id: &str) -> Option<BlockTransform> {
    if is_waxing_item(held_item_id) {
        let next_block = waxed_block(block_id)?;
        return Some(BlockTransform {
            next_block,
            action: "wax",
            consumes_item: true,
            damages_tool: false,
        });
    }
    if is_axe_item(held_item_id) {
        if let Some(next_block) = unwaxed_block(block_id) {
            return Some(BlockTransform {
                next_block,
                action: "scrape_wax",
                consumes_item: false,
                damages_tool: true,
            });
        }
        if let Some(next_block) = prev_oxidized_block(block_id) {
            return Some(BlockTransform {
                next_block,
                action: "scrape_oxidation",
                consumes_item: false,
                damages_tool: true,
            });
        }
    }
    None
}

/// Vanilla `ChangeOverTimeBlock.changeOverTime` effective chance for a random tick.
///
/// Returns `0.0` if `base_roll >= BLOCK_OXIDATION_BASE_CHANCE`.
pub fn block_weathering_chance(
    state: WeatherState,
    less_weathered_neighbors: u32,
    more_weathered_neighbors: u32,
) -> f32 {
    if !state.can_advance() {
        return 0.0;
    }
    let m = (more_weathered_neighbors + 1) as f32
        / (more_weathered_neighbors + less_weathered_neighbors + 1) as f32;
    m * m * state.chance_modifier()
}

/// Whether a block random tick should advance oxidation given two uniform [0, 1) rolls.
pub fn should_block_weather(
    state: WeatherState,
    waxed: bool,
    less_weathered_neighbors: u32,
    more_weathered_neighbors: u32,
    base_roll: f32,
    chance_roll: f32,
) -> bool {
    if waxed || !state.can_advance() || base_roll >= BLOCK_OXIDATION_BASE_CHANCE {
        return false;
    }
    let chance = block_weathering_chance(state, less_weathered_neighbors, more_weathered_neighbors);
    chance_roll < chance
}

/// Standalone item specification (`ModItems`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ItemSpec {
    pub path: &'static str,
    pub id: &'static str,
    pub template: &'static str,
    pub max_stack_size: Option<u8>,
    pub max_damage: Option<u32>,
    pub oxidizable: bool,
}

/// All 12 standalone items registered by Everything is Copper (`ModItems`).
pub const STANDALONE_ITEMS: [ItemSpec; 12] = [
    ItemSpec {
        path: "copper_sword",
        id: "everythingcopper:copper_sword",
        template: "minecraft:iron_sword",
        max_stack_size: Some(1),
        max_damage: Some(TOOL_DURABILITY),
        oxidizable: true,
    },
    ItemSpec {
        path: "copper_shovel",
        id: "everythingcopper:copper_shovel",
        template: "minecraft:iron_shovel",
        max_stack_size: Some(1),
        max_damage: Some(TOOL_DURABILITY),
        oxidizable: true,
    },
    ItemSpec {
        path: "copper_pickaxe",
        id: "everythingcopper:copper_pickaxe",
        template: "minecraft:iron_pickaxe",
        max_stack_size: Some(1),
        max_damage: Some(TOOL_DURABILITY),
        oxidizable: true,
    },
    ItemSpec {
        path: "copper_axe",
        id: "everythingcopper:copper_axe",
        template: "minecraft:iron_axe",
        max_stack_size: Some(1),
        max_damage: Some(TOOL_DURABILITY),
        oxidizable: true,
    },
    ItemSpec {
        path: "copper_hoe",
        id: "everythingcopper:copper_hoe",
        template: "minecraft:iron_hoe",
        max_stack_size: Some(1),
        max_damage: Some(TOOL_DURABILITY),
        oxidizable: true,
    },
    ItemSpec {
        path: "copper_helmet",
        id: "everythingcopper:copper_helmet",
        template: "minecraft:iron_helmet",
        max_stack_size: Some(1),
        max_damage: Some(ARMOR_DURABILITY_HELMET),
        oxidizable: true,
    },
    ItemSpec {
        path: "copper_chestplate",
        id: "everythingcopper:copper_chestplate",
        template: "minecraft:iron_chestplate",
        max_stack_size: Some(1),
        max_damage: Some(ARMOR_DURABILITY_CHESTPLATE),
        oxidizable: true,
    },
    ItemSpec {
        path: "copper_leggings",
        id: "everythingcopper:copper_leggings",
        template: "minecraft:iron_leggings",
        max_stack_size: Some(1),
        max_damage: Some(ARMOR_DURABILITY_LEGGINGS),
        oxidizable: true,
    },
    ItemSpec {
        path: "copper_boots",
        id: "everythingcopper:copper_boots",
        template: "minecraft:iron_boots",
        max_stack_size: Some(1),
        max_damage: Some(ARMOR_DURABILITY_BOOTS),
        oxidizable: true,
    },
    ItemSpec {
        path: "copper_nugget",
        id: "everythingcopper:copper_nugget",
        template: "minecraft:iron_nugget",
        max_stack_size: Some(64),
        max_damage: None,
        oxidizable: false,
    },
    ItemSpec {
        path: "copper_shears",
        id: "everythingcopper:copper_shears",
        template: "minecraft:shears",
        max_stack_size: Some(1),
        max_damage: Some(SHEARS_DURABILITY),
        oxidizable: true,
    },
    ItemSpec {
        path: "copper_horse_armor",
        id: "everythingcopper:copper_horse_armor",
        template: "minecraft:iron_horse_armor",
        max_stack_size: Some(1),
        max_damage: None,
        oxidizable: true,
    },
];

/// Whether `item_id` is one of the 11 oxidizable copper items (`ICopperItem`).
pub fn is_oxidizable_item(item_id: &str) -> bool {
    STANDALONE_ITEMS
        .iter()
        .any(|spec| spec.oxidizable && (spec.id == item_id || spec.path == item_id))
}

/// Whether `item_id` is an armor piece that oxidizes in Horizon/vanilla armor slots 100..=103.
pub fn is_copper_armor_item(item_id: &str) -> bool {
    matches!(
        item_id.strip_prefix("everythingcopper:").unwrap_or(item_id),
        "copper_helmet" | "copper_chestplate" | "copper_leggings" | "copper_boots"
    )
}

/// Whether `item_id` can wax copper blocks, items, or golems (`#everythingcopper:waxing_items`).
pub fn is_waxing_item(item_id: &str) -> bool {
    matches!(item_id, "minecraft:honeycomb" | "productivebees:wax")
}

/// Whether `item_id` is an axe capable of scraping wax or oxidation.
pub fn is_axe_item(item_id: &str) -> bool {
    matches!(
        item_id,
        "minecraft:wooden_axe"
            | "minecraft:stone_axe"
            | "minecraft:copper_axe"
            | "minecraft:iron_axe"
            | "minecraft:golden_axe"
            | "minecraft:diamond_axe"
            | "minecraft:netherite_axe"
            | "everythingcopper:copper_axe"
    )
}

/// Whether an item slot triggers `inventoryTick` oxidation.
/// Matches Java classes + Horizon `InventoryTickEvent` slot numbering:
/// - Armor oxidizes in slots `100..=103` (100 feet, 101 legs, 102 chest, 103 head).
/// - Tools & shears oxidize when `selected` or in slot `0`.
pub fn should_slot_weather(item_id: &str, slot: i32, selected: bool) -> bool {
    if !is_oxidizable_item(item_id) {
        return false;
    }
    if is_copper_armor_item(item_id) {
        (100..=103).contains(&slot)
    } else {
        selected || slot == 0
    }
}

/// Copper item oxidation + wax state (`ModDataComponents.OXIDATION_STATE` & `WAXED`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CopperItemState {
    pub age: WeatherState,
    pub waxed: bool,
}

impl CopperItemState {
    pub const fn can_age(self) -> bool {
        !self.waxed && self.age.can_advance()
    }

    /// Apply a single oxidation roll (`ICopperItem.weatheringTick`). Returns true if aged.
    pub fn tick_roll(&mut self, roll: f32) -> bool {
        if self.can_age() && roll < ITEM_OXIDATION_CHANCE {
            self.age = self.age.next();
            true
        } else {
            false
        }
    }

    /// Wax the item (`WaxOnRecipe`). Returns false if already waxed.
    pub fn wax(&mut self) -> bool {
        if self.waxed {
            false
        } else {
            self.waxed = true;
            true
        }
    }

    /// Scrape the item (`ScrapeRecipe`). Removes wax first, otherwise steps back oxidation.
    pub fn scrape(&mut self) -> bool {
        if self.waxed {
            self.waxed = false;
            true
        } else if self.age.can_scrape() {
            self.age = self.age.prev();
            true
        } else {
            false
        }
    }
}

/// Outcome of a completed Weathering Station cycle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WeatheringOutcome {
    pub item_id: String,
    pub age: WeatherState,
    pub waxed: bool,
    pub water_consumed_mb: u32,
}

/// Pure state machine matching `WeatheringStationBlockEntity`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WeatheringStationState {
    pub water_mb: u32,
    pub progress: u32,
    pub is_running: bool,
    pub input_item: Option<String>,
    pub input_age: WeatherState,
    pub input_waxed: bool,
    pub output_item: Option<String>,
    pub output_age: WeatherState,
    pub output_waxed: bool,
}

impl WeatheringStationState {
    /// Create an empty dry station.
    pub fn new() -> Self {
        Self::default()
    }

    /// Add one water bucket (1,000 mB) if tank has room.
    pub fn insert_water_bucket(&mut self) -> bool {
        if self.water_mb + STATION_WATER_BUCKET_MB <= STATION_TANK_CAPACITY_MB {
            self.water_mb += STATION_WATER_BUCKET_MB;
            true
        } else {
            false
        }
    }

    /// Whether the station has enough water and a weatherable input with an empty output slot.
    pub fn can_process(&self) -> bool {
        if self.water_mb < STATION_WATER_COST_MB || self.output_item.is_some() {
            return false;
        }
        let Some(ref item) = self.input_item else {
            return false;
        };
        if next_oxidized_block(item).is_some() {
            return true;
        }
        is_oxidizable_item(item) && !self.input_waxed && self.input_age.can_advance()
    }

    /// Insert an item into the input slot if empty.
    pub fn set_input(&mut self, item_id: String, age: WeatherState, waxed: bool) -> bool {
        if self.input_item.is_some() {
            return false;
        }
        self.input_item = Some(item_id);
        self.input_age = age;
        self.input_waxed = waxed;
        self.progress = 0;
        self.is_running = self.can_process();
        true
    }

    /// Take the output item if present; otherwise take the input item.
    pub fn take_item(&mut self) -> Option<(String, WeatherState, bool)> {
        if let Some(id) = self.output_item.take() {
            let res = (id, self.output_age, self.output_waxed);
            self.output_age = WeatherState::Unaffected;
            self.output_waxed = false;
            self.is_running = self.can_process();
            return Some(res);
        }
        if let Some(id) = self.input_item.take() {
            let res = (id, self.input_age, self.input_waxed);
            self.input_age = WeatherState::Unaffected;
            self.input_waxed = false;
            self.progress = 0;
            self.is_running = false;
            return Some(res);
        }
        None
    }

    /// Whether the block should show its wet state.
    pub const fn is_wet(&self) -> bool {
        self.water_mb >= STATION_WATER_COST_MB
    }

    /// Advance the station by one server tick.
    pub fn tick(&mut self) -> Option<WeatheringOutcome> {
        let ready = self.can_process();
        if !ready {
            self.is_running = false;
            self.progress = 0;
            return None;
        }
        self.is_running = true;
        self.progress += 1;
        if self.progress < STATION_WORK_TICKS {
            return None;
        }
        self.progress = 0;
        self.is_running = false;
        let input = self.input_item.take()?;
        let (out_id, out_age, out_waxed) = if let Some(next_block) = next_oxidized_block(&input) {
            let next_age = parse_block_id(&next_block)
                .map(|(_, s, _)| s)
                .unwrap_or(WeatherState::Unaffected);
            (next_block, next_age, false)
        } else {
            (input, self.input_age.next(), self.input_waxed)
        };
        self.input_age = WeatherState::Unaffected;
        self.input_waxed = false;
        self.water_mb = self.water_mb.saturating_sub(STATION_WATER_COST_MB);
        self.output_item = Some(out_id.clone());
        self.output_age = out_age;
        self.output_waxed = out_waxed;
        Some(WeatheringOutcome {
            item_id: out_id,
            age: out_age,
            waxed: out_waxed,
            water_consumed_mb: STATION_WATER_COST_MB,
        })
    }
}

/// Exact copper poisoning damage formula (`CopperPoisoning.applyEffectTick`: `2 << amplifier`).
pub fn copper_poisoning_damage(amplifier: u32) -> f32 {
    (2u32 << amplifier.min(8)) as f32
}

/// Damage type ID matching `CopperPoisoning.applyEffectTick` (`random.nextInt(4)`).
pub fn copper_poisoning_damage_type(roll: u32) -> &'static str {
    match roll % 4 {
        0 => "everythingcopper:copper_poisoning1",
        1 => "everythingcopper:copper_poisoning2",
        2 => "everythingcopper:copper_poisoning3",
        _ => "everythingcopper:copper_poisoning",
    }
}

/// Result of checking a 4-copper-block T-structure for spawning a Copper Golem.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GolemSpawnInfo {
    pub waxed: bool,
    pub age: WeatherState,
}

/// Whether `block_id` is a full vanilla copper block valid for a Copper Golem T-shape.
pub fn copper_block_golem_info(block_id: &str) -> Option<(WeatherState, bool)> {
    match block_id {
        "minecraft:copper_block" => Some((WeatherState::Unaffected, false)),
        "minecraft:exposed_copper" => Some((WeatherState::Exposed, false)),
        "minecraft:weathered_copper" => Some((WeatherState::Weathered, false)),
        "minecraft:oxidized_copper" => Some((WeatherState::Oxidized, false)),
        "minecraft:waxed_copper_block" => Some((WeatherState::Unaffected, true)),
        "minecraft:waxed_exposed_copper" => Some((WeatherState::Exposed, true)),
        "minecraft:waxed_weathered_copper" => Some((WeatherState::Weathered, true)),
        "minecraft:waxed_oxidized_copper" => Some((WeatherState::Oxidized, true)),
        _ => None,
    }
}

/// Match the 4 body blocks of a Copper Golem T-pattern (`center`, `base`, `left_arm`, `right_arm`).
/// Matches Java `EventHandler.placeCarvedPumpkin`: waxed iff all 4 blocks are waxed.
pub fn match_golem_pattern(body_blocks: [&str; 4]) -> Option<GolemSpawnInfo> {
    let mut waxed_count = 0usize;
    let mut max_age = WeatherState::Unaffected;
    for b in body_blocks {
        let (age, waxed) = copper_block_golem_info(b)?;
        if waxed {
            waxed_count += 1;
        }
        if age.ordinal() > max_age.ordinal() {
            max_age = age;
        }
    }
    Some(GolemSpawnInfo {
        waxed: waxed_count == 4,
        age: max_age,
    })
}

/// Step a Copper Golem's weathering state on a tick (`CopperGolem.tick`).
pub fn golem_weather_step(
    tick_count: u64,
    roll: f32,
    state: WeatherState,
    waxed: bool,
) -> Option<WeatherState> {
    if waxed || !state.can_advance() || tick_count == 0 {
        return None;
    }
    if tick_count % GOLEM_WEATHER_INTERVAL_TICKS == 0 && roll < GOLEM_WEATHER_CHANCE {
        Some(state.next())
    } else {
        None
    }
}

/// Format a clean status/inspect summary for a block or item ID.
pub fn inspect_id(target: &str) -> String {
    if let Some((family, state, waxed)) = parse_block_id(target) {
        let next = next_oxidized_block(target).unwrap_or_else(|| "none".into());
        let prev = prev_oxidized_block(target).unwrap_or_else(|| "none".into());
        let wax = waxed_block(target).unwrap_or_else(|| "none".into());
        let unwax = unwaxed_block(target).unwrap_or_else(|| "none".into());
        return format!(
            "{target} | family={family:?} age={} waxed={waxed} next={next} prev={prev} wax={wax} unwax={unwax}",
            state.as_str()
        );
    }
    if let Some(spec) = STANDALONE_ITEMS
        .iter()
        .find(|s| s.id == target || s.path == target)
    {
        return format!(
            "{} | template={} oxidizable={} durability={:?} stack={:?}",
            spec.id, spec.template, spec.oxidizable, spec.max_damage, spec.max_stack_size
        );
    }
    format!("{target} | not an everythingcopper block or item")
}
