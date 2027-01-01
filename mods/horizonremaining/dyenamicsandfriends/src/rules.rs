//! Pure domain rules for Dyenamics and Friends (`dyenamicsandfriends`).
//!
//! Zero Horizon types live here so every rule, ID table, dyeing transition,
//! elevator search, and dye-blending formula is unit-tested in `tests/logic/`.

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "dyenamicsandfriends";

/// Default maximum vertical search distance for dyed elevator teleportation (blocks).
pub const MAX_ELEVATOR_DISTANCE: i32 = 20;

/// Vanilla dye namespace used by the parent `dyenamics` mod.
pub const DYENAMICS_NS: &str = "dyenamics";

/// Light emission for bright Luminax blocks.
pub const LUMINAX_BRIGHT_LIGHT: u8 = 15;

/// Light emission for dim Luminax blocks.
pub const LUMINAX_DIM_LIGHT: u8 = 0;

/// All 18 custom Dyenamics dye colors in canonical registration order (IDs 16..=33).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum DyenamicColor {
    Peach,
    Aquamarine,
    Fluorescent,
    Mint,
    Maroon,
    Bubblegum,
    Lavender,
    Persimmon,
    Cherenkov,
    Amber,
    Honey,
    Ultramarine,
    SpringGreen,
    Rose,
    Navy,
    IcyBlue,
    Wine,
    Conifer,
}

impl DyenamicColor {
    /// All 18 Dyenamics colors in canonical enum order.
    pub const ALL: [DyenamicColor; 18] = [
        DyenamicColor::Peach,
        DyenamicColor::Aquamarine,
        DyenamicColor::Fluorescent,
        DyenamicColor::Mint,
        DyenamicColor::Maroon,
        DyenamicColor::Bubblegum,
        DyenamicColor::Lavender,
        DyenamicColor::Persimmon,
        DyenamicColor::Cherenkov,
        DyenamicColor::Amber,
        DyenamicColor::Honey,
        DyenamicColor::Ultramarine,
        DyenamicColor::SpringGreen,
        DyenamicColor::Rose,
        DyenamicColor::Navy,
        DyenamicColor::IcyBlue,
        DyenamicColor::Wine,
        DyenamicColor::Conifer,
    ];

    /// Numeric color ID matching `DyenamicDyeColor.getId()` (16..=33).
    pub const fn id_num(self) -> u8 {
        match self {
            Self::Peach => 16,
            Self::Aquamarine => 17,
            Self::Fluorescent => 18,
            Self::Mint => 19,
            Self::Maroon => 20,
            Self::Bubblegum => 21,
            Self::Lavender => 22,
            Self::Persimmon => 23,
            Self::Cherenkov => 24,
            Self::Amber => 25,
            Self::Honey => 26,
            Self::Ultramarine => 27,
            Self::SpringGreen => 28,
            Self::Rose => 29,
            Self::Navy => 30,
            Self::IcyBlue => 31,
            Self::Wine => 32,
            Self::Conifer => 33,
        }
    }

    /// Lowercase serialized name (`peach`, `spring_green`, etc.).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Peach => "peach",
            Self::Aquamarine => "aquamarine",
            Self::Fluorescent => "fluorescent",
            Self::Mint => "mint",
            Self::Maroon => "maroon",
            Self::Bubblegum => "bubblegum",
            Self::Lavender => "lavender",
            Self::Persimmon => "persimmon",
            Self::Cherenkov => "cherenkov",
            Self::Amber => "amber",
            Self::Honey => "honey",
            Self::Ultramarine => "ultramarine",
            Self::SpringGreen => "spring_green",
            Self::Rose => "rose",
            Self::Navy => "navy",
            Self::IcyBlue => "icy_blue",
            Self::Wine => "wine",
            Self::Conifer => "conifer",
        }
    }

    /// Primary RGB color value (`0xRRGGBB`).
    pub const fn color_rgb(self) -> u32 {
        match self {
            Self::Peach => 0xbf9873,
            Self::Aquamarine => 0x2c7d7f,
            Self::Fluorescent => 0xeee9b6,
            Self::Mint => 0x89e8b8,
            Self::Maroon => 0x910000,
            Self::Bubblegum => 0xf771c6,
            Self::Lavender => 0xdd99ff,
            Self::Persimmon => 0xd24119,
            Self::Cherenkov => 0x0198cf,
            Self::Amber => 0xd37319,
            Self::Honey => 0xffb446,
            Self::Ultramarine => 0x5649ff,
            Self::SpringGreen => 0xc3ff99,
            Self::Rose => 0xff2865,
            Self::Navy => 0x1c2871,
            Self::IcyBlue => 0x9eeaff,
            Self::Wine => 0x721e5b,
            Self::Conifer => 0xbada55,
        }
    }

    /// Firework RGB color value (`0xRRGGBB`).
    pub const fn firework_rgb(self) -> u32 {
        self.color_rgb()
    }

    /// Sign/label text RGB color value (`0xRRGGBB`).
    pub const fn text_rgb(self) -> u32 {
        match self {
            Self::Peach => 0xb08c74,
            Self::Aquamarine => 0x297678,
            Self::Fluorescent => 0xf5f0bf,
            Self::Mint => 0x78cfa3,
            Self::Maroon => 0x910000,
            Self::Bubblegum => 0xde64b1,
            Self::Lavender => 0xcb8aeb,
            Self::Persimmon => 0xba3713,
            Self::Cherenkov => 0x0088ba,
            Self::Amber => 0xc3570e,
            Self::Honey => 0xffa850,
            Self::Ultramarine => 0x3c31ff,
            Self::SpringGreen => 0x8fff99,
            Self::Rose => 0xd92865,
            Self::Navy => 0x121f6b,
            Self::IcyBlue => 0x77dbff,
            Self::Wine => 0x6b1762,
            Self::Conifer => 0xa8ca38,
        }
    }

    /// Inherent block light emission for this color (`fluorescent` = 15, `cherenkov` = 8, else 0).
    pub const fn light_level(self) -> u8 {
        match self {
            Self::Fluorescent => 15,
            Self::Cherenkov => 8,
            _ => 0,
        }
    }

    /// Nearest vanilla `DyeColor` analogue.
    pub const fn analogue_vanilla(self) -> &'static str {
        match self {
            Self::Peach => "orange",
            Self::Aquamarine => "cyan",
            Self::Fluorescent => "yellow",
            Self::Mint => "lime",
            Self::Maroon => "red",
            Self::Bubblegum => "pink",
            Self::Lavender => "magenta",
            Self::Persimmon => "orange",
            Self::Cherenkov => "light_blue",
            Self::Amber => "orange",
            Self::Honey => "yellow",
            Self::Ultramarine => "blue",
            Self::SpringGreen => "lime",
            Self::Rose => "red",
            Self::Navy => "blue",
            Self::IcyBlue => "blue",
            Self::Wine => "purple",
            Self::Conifer => "lime",
        }
    }

    /// Parse a serialized color name (case-insensitive, trims whitespace).
    pub fn from_name(name: &str) -> Option<Self> {
        let lower = name.trim().to_ascii_lowercase();
        Self::ALL.into_iter().find(|c| c.as_str() == lower)
    }

    /// Parse a `dyenamics:<color>_dye` item identifier.
    pub fn from_dye_item_id(item_id: &str) -> Option<Self> {
        let rest = item_id.strip_prefix("dyenamics:")?;
        let name = rest.strip_suffix("_dye")?;
        Self::from_name(name)
    }

    /// Canonical dye item ID (`dyenamics:<color>_dye`).
    pub fn dye_item_id(self) -> String {
        format!("{DYENAMICS_NS}:{}_dye", self.as_str())
    }
}

/// The 12 compatibility modules present in ATM10 Aeronautics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CompatModule {
    BotanyPots,
    Comforts,
    ConnectedGlass,
    CookingForBlockheads,
    Create,
    ElevatorId,
    Handcrafted,
    Luminax,
    ProductiveBees,
    ProductiveMetalworks,
    RegionsUnexplored,
    SophisticatedBackpacks,
}

impl CompatModule {
    /// All 12 active ATM10A compat modules in deterministic order.
    pub const ALL: [CompatModule; 12] = [
        Self::BotanyPots,
        Self::Comforts,
        Self::ConnectedGlass,
        Self::CookingForBlockheads,
        Self::Create,
        Self::ElevatorId,
        Self::Handcrafted,
        Self::Luminax,
        Self::ProductiveBees,
        Self::ProductiveMetalworks,
        Self::RegionsUnexplored,
        Self::SophisticatedBackpacks,
    ];

    /// Upstream mod ID string.
    pub const fn mod_id(self) -> &'static str {
        match self {
            Self::BotanyPots => "botanypots",
            Self::Comforts => "comforts",
            Self::ConnectedGlass => "connectedglass",
            Self::CookingForBlockheads => "cookingforblockheads",
            Self::Create => "create",
            Self::ElevatorId => "elevatorid",
            Self::Handcrafted => "handcrafted",
            Self::Luminax => "luminax",
            Self::ProductiveBees => "productivebees",
            Self::ProductiveMetalworks => "productivemetalworks",
            Self::RegionsUnexplored => "regions_unexplored",
            Self::SophisticatedBackpacks => "sophisticatedbackpacks",
        }
    }

    /// Human-readable display name.
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::BotanyPots => "Botany Pots",
            Self::Comforts => "Comforts",
            Self::ConnectedGlass => "Connected Glass",
            Self::CookingForBlockheads => "Cooking for Blockheads",
            Self::Create => "Create",
            Self::ElevatorId => "OpenBlocks Elevator",
            Self::Handcrafted => "Handcrafted",
            Self::Luminax => "Luminax",
            Self::ProductiveBees => "Productive Bees",
            Self::ProductiveMetalworks => "Productive Metalworks",
            Self::RegionsUnexplored => "Regions Unexplored",
            Self::SophisticatedBackpacks => "Sophisticated Backpacks",
        }
    }

    /// Number of blocks registered per color for this module.
    pub const fn blocks_per_color(self) -> usize {
        match self {
            Self::BotanyPots => 9,
            Self::Comforts => 2,
            Self::ConnectedGlass => 7,
            Self::CookingForBlockheads => 8,
            Self::Create => 2,
            Self::ElevatorId => 1,
            Self::Handcrafted => 1,
            Self::Luminax => 12,
            Self::ProductiveBees => 1,
            Self::ProductiveMetalworks => 6,
            Self::RegionsUnexplored => 3,
            Self::SophisticatedBackpacks => 0,
        }
    }

    /// Number of standalone items registered per color for this module.
    pub const fn items_per_color(self) -> usize {
        match self {
            Self::Handcrafted => 1,
            _ => 0,
        }
    }
}

/// Complete specification of a single block declared by `dyenamicsandfriends`.
#[derive(Clone, Debug, PartialEq)]
pub struct BlockSpec {
    /// Full Horizon ID (`dyenamicsandfriends:<path>`).
    pub id: String,
    /// Registry path without namespace.
    pub path: String,
    /// Owning compatibility module.
    pub module: CompatModule,
    /// Dyenamics dye color.
    pub color: DyenamicColor,
    /// Variant suffix within the module.
    pub variant: &'static str,
    /// Vanilla template block ID (`minecraft:*`).
    pub template: &'static str,
    /// Destroy time (hardness).
    pub hardness: f32,
    /// Explosion resistance.
    pub explosion_resistance: f32,
    /// Static light emission (0..=15).
    pub light: u8,
    /// Whether the block requires the correct tool for drops.
    pub requires_tool: bool,
    /// Real vanilla block ID providing sound events (never sound group names).
    pub sounds: &'static str,
    /// Whether this block occludes neighboring faces (`false` for glass, carpet, pots, etc.).
    pub occludes: bool,
    /// Optional mining tool tag (`"pickaxe"` or `"axe"`).
    pub mineable_tag: Option<&'static str>,
}

/// Complete specification of a standalone item declared by `dyenamicsandfriends`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemSpec {
    /// Full Horizon ID (`dyenamicsandfriends:<path>`).
    pub id: String,
    /// Registry path without namespace.
    pub path: String,
    /// Owning compatibility module.
    pub module: CompatModule,
    /// Dyenamics dye color.
    pub color: DyenamicColor,
    /// Vanilla item template ID (`minecraft:*`).
    pub template: &'static str,
}

/// Botany Pots variant suffixes (9 per color).
pub const BOTANY_POT_VARIANTS: [&str; 9] = [
    "terracotta_botany_pot",
    "terracotta_hopper_botany_pot",
    "terracotta_waxed_botany_pot",
    "concrete_botany_pot",
    "concrete_hopper_botany_pot",
    "concrete_waxed_botany_pot",
    "glazed_terracotta_botany_pot",
    "glazed_terracotta_hopper_botany_pot",
    "glazed_terracotta_waxed_botany_pot",
];

/// Cooking for Blockheads kitchen appliance variants (8 per color).
pub const CFB_VARIANTS: [&str; 8] = [
    "oven",
    "fridge",
    "connector",
    "kitchen_floor",
    "cooking_table",
    "counter",
    "cabinet",
    "sink",
];

/// Productive Metalworks block variants (6 per color).
pub const PMW_VARIANTS: [&str; 6] = [
    "foundry_controller",
    "foundry_drain",
    "foundry_tank",
    "foundry_capacitor",
    "foundry_window",
    "fire_bricks",
];

/// Connected Glass types matching `CGGlassType` (3 with panes, 1 tinted without pane).
/// Tuples: `(variant_id, glass_type_prefix, is_tinted, is_pane)`.
/// Upstream IDs are `connectedglass_<glass_type>_<color>[_pane]`.
pub const CG_VARIANTS: [(&str, &str, bool, bool); 7] = [
    ("borderless_glass", "borderless_glass", false, false),
    ("borderless_glass_pane", "borderless_glass", false, true),
    ("clear_glass", "clear_glass", false, false),
    ("clear_glass_pane", "clear_glass", false, true),
    ("scratched_glass", "scratched_glass", false, false),
    ("scratched_glass_pane", "scratched_glass", false, true),
    (
        "tinted_borderless_glass",
        "tinted_borderless_glass",
        true,
        false,
    ),
];

/// Luminax shape variants paired with their vanilla templates and sound block.
pub const LUMINAX_SHAPES: [(&str, &str); 6] = [
    ("luminax_block", "minecraft:stone"),
    ("luminax_stairs", "minecraft:stone_stairs"),
    ("luminax_slab", "minecraft:stone_slab"),
    ("luminax_wall", "minecraft:stone_brick_wall"),
    ("luminax_pressure_plate", "minecraft:stone_pressure_plate"),
    ("luminax_button", "minecraft:stone_button"),
];

fn make_block(
    module: CompatModule,
    color: DyenamicColor,
    path: String,
    variant: &'static str,
    template: &'static str,
    hardness: f32,
    explosion_resistance: f32,
    light: u8,
    requires_tool: bool,
    sounds: &'static str,
    occludes: bool,
    mineable_tag: Option<&'static str>,
) -> BlockSpec {
    BlockSpec {
        id: format!("{MOD_ID}:{path}"),
        path,
        module,
        color,
        variant,
        template,
        hardness,
        explosion_resistance,
        light,
        requires_tool,
        sounds,
        occludes,
        mineable_tag,
    }
}

/// Generate all 936 ATM10A compatibility blocks in deterministic order.
pub fn all_blocks() -> Vec<BlockSpec> {
    let mut out = Vec::with_capacity(936);

    for color in DyenamicColor::ALL {
        let c = color.as_str();
        let cl = color.light_level();

        // 1. Botany Pots (9 per color, hardness 1.25, blast 4.2)
        for v in BOTANY_POT_VARIANTS {
            let sounds = if v.starts_with("concrete") {
                "minecraft:white_concrete"
            } else {
                "minecraft:terracotta"
            };
            out.push(make_block(
                CompatModule::BotanyPots,
                color,
                format!("botanypots_{c}_{v}"),
                v,
                "minecraft:terracotta",
                1.25,
                4.2,
                cl,
                true,
                sounds,
                false,
                Some("pickaxe"),
            ));
        }

        // 2. Comforts (2 per color: hammock, sleeping_bag)
        out.push(make_block(
            CompatModule::Comforts,
            color,
            format!("comforts_{c}_hammock"),
            "hammock",
            "minecraft:white_carpet",
            0.2,
            0.2,
            cl,
            false,
            "minecraft:white_wool",
            false,
            None,
        ));
        out.push(make_block(
            CompatModule::Comforts,
            color,
            format!("comforts_{c}_sleeping_bag"),
            "sleeping_bag",
            "minecraft:white_carpet",
            0.2,
            0.2,
            cl,
            false,
            "minecraft:white_wool",
            false,
            None,
        ));

        // 3. Connected Glass (7 per color: 3 normal + 3 panes + 1 tinted)
        // Upstream registry format: connectedglass_<glass_type>_<color>[_pane]
        for (v, glass_type, is_tinted, is_pane) in CG_VARIANTS {
            let template = if is_tinted {
                "minecraft:tinted_glass"
            } else if is_pane {
                "minecraft:glass_pane"
            } else {
                "minecraft:glass"
            };
            let path = if is_pane {
                format!("connectedglass_{glass_type}_{c}_pane")
            } else {
                format!("connectedglass_{glass_type}_{c}")
            };
            out.push(make_block(
                CompatModule::ConnectedGlass,
                color,
                path,
                v,
                template,
                0.3,
                0.3,
                if is_tinted { 0 } else { cl },
                false,
                "minecraft:glass",
                is_tinted,
                None,
            ));
        }

        // 4. Cooking for Blockheads (8 per color)
        for v in CFB_VARIANTS {
            let (sounds, hardness, resistance) = if v == "oven" || v == "fridge" {
                ("minecraft:iron_block", 5.0, 6.0)
            } else {
                ("minecraft:stone", 2.5, 6.0)
            };
            out.push(make_block(
                CompatModule::CookingForBlockheads,
                color,
                format!("cookingforblockheads_{c}_{v}"),
                v,
                "minecraft:stone",
                hardness,
                resistance,
                cl,
                true,
                sounds,
                true,
                Some("pickaxe"),
            ));
        }

        // 5. Create (2 per color: seat, sail)
        out.push(make_block(
            CompatModule::Create,
            color,
            format!("create_{c}_seat"),
            "seat",
            "minecraft:white_wool",
            0.8,
            0.8,
            cl,
            false,
            "minecraft:white_wool",
            false,
            Some("axe"),
        ));
        out.push(make_block(
            CompatModule::Create,
            color,
            format!("create_{c}_sail"),
            "sail",
            "minecraft:white_wool",
            0.8,
            0.8,
            cl,
            false,
            "minecraft:scaffolding",
            false,
            Some("axe"),
        ));

        // 6. ElevatorID (1 per color)
        out.push(make_block(
            CompatModule::ElevatorId,
            color,
            format!("elevatorid_{c}_elevator"),
            "elevator",
            "minecraft:white_wool",
            0.8,
            0.8,
            cl,
            false,
            "minecraft:white_wool",
            true,
            None,
        ));

        // 7. Handcrafted (1 block per color: cushion; sheet is an item)
        out.push(make_block(
            CompatModule::Handcrafted,
            color,
            format!("handcrafted_{c}_cushion"),
            "cushion",
            "minecraft:white_carpet",
            0.5,
            0.5,
            cl,
            false,
            "minecraft:white_wool",
            false,
            None,
        ));

        // 8. Luminax (12 per color: 6 bright light=15 + 6 dim light=0)
        for (v, template) in LUMINAX_SHAPES {
            out.push(make_block(
                CompatModule::Luminax,
                color,
                format!("luminax_{c}_{v}"),
                v,
                template,
                1.5,
                6.0,
                LUMINAX_BRIGHT_LIGHT,
                true,
                "minecraft:stone",
                v == "luminax_block",
                Some("pickaxe"),
            ));
            out.push(make_block(
                CompatModule::Luminax,
                color,
                format!("luminax_dim_{c}_{v}"),
                v,
                template,
                1.5,
                6.0,
                LUMINAX_DIM_LIGHT,
                true,
                "minecraft:stone",
                v == "luminax_block",
                Some("pickaxe"),
            ));
        }

        // 9. Productive Bees (1 per color: petrified_honey, strength 0.3, bone block sounds)
        out.push(make_block(
            CompatModule::ProductiveBees,
            color,
            format!("productivebees_{c}_petrified_honey"),
            "petrified_honey",
            "minecraft:bone_block",
            0.3,
            0.3,
            cl,
            false,
            "minecraft:bone_block",
            true,
            Some("pickaxe"),
        ));

        // 10. Productive Metalworks (6 per color, nether bricks sound)
        for v in PMW_VARIANTS {
            let is_window = v == "foundry_window";
            let template = if is_window {
                "minecraft:glass"
            } else {
                "minecraft:nether_bricks"
            };
            let light = if v == "fire_bricks" { cl } else { 0 };
            out.push(make_block(
                CompatModule::ProductiveMetalworks,
                color,
                format!("productivemetalworks_{c}_{v}"),
                v,
                template,
                2.0,
                6.0,
                light,
                true,
                if is_window {
                    "minecraft:glass"
                } else {
                    "minecraft:nether_bricks"
                },
                !is_window,
                Some("pickaxe"),
            ));
        }

        // 11. Regions Unexplored (3 per color: planks, stairs, slab; blast 3.0)
        out.push(make_block(
            CompatModule::RegionsUnexplored,
            color,
            format!("regions_unexplored_{c}_painted_planks"),
            "painted_planks",
            "minecraft:oak_planks",
            2.0,
            3.0,
            cl,
            false,
            "minecraft:oak_planks",
            true,
            Some("axe"),
        ));
        out.push(make_block(
            CompatModule::RegionsUnexplored,
            color,
            format!("regions_unexplored_{c}_painted_stairs"),
            "painted_stairs",
            "minecraft:oak_stairs",
            2.0,
            3.0,
            cl,
            false,
            "minecraft:oak_planks",
            false,
            Some("axe"),
        ));
        out.push(make_block(
            CompatModule::RegionsUnexplored,
            color,
            format!("regions_unexplored_{c}_painted_slab"),
            "painted_slab",
            "minecraft:oak_slab",
            2.0,
            3.0,
            cl,
            false,
            "minecraft:oak_planks",
            false,
            Some("axe"),
        ));
    }

    out
}

/// Generate all 18 standalone items (Handcrafted dyed sheets).
pub fn all_items() -> Vec<ItemSpec> {
    DyenamicColor::ALL
        .into_iter()
        .map(|color| {
            let path = format!("handcrafted_{}_sheet", color.as_str());
            ItemSpec {
                id: format!("{MOD_ID}:{path}"),
                path,
                module: CompatModule::Handcrafted,
                color,
                template: "minecraft:paper",
            }
        })
        .collect()
}

/// Check if a Horizon identifier is syntactically valid (`[a-z0-9_.-:]+`).
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':')
        })
}

/// Extract the color if `block_id` is a `dyenamicsandfriends:elevatorid_<color>_elevator`.
pub fn parse_elevator_block(block_id: &str) -> Option<DyenamicColor> {
    let path = block_id.strip_prefix("dyenamicsandfriends:elevatorid_")?;
    let color = path.strip_suffix("_elevator")?;
    DyenamicColor::from_name(color)
}

/// Direction of elevator travel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ElevatorDir {
    Up,
    Down,
}

/// Find the destination elevator block Y coordinate in the same `(x, z)` column.
///
/// Mirrors `Elevatorid`: scans `1..=max_distance` blocks in `dir` for a matching
/// color elevator whose two headroom blocks (`y + 1`, `y + 2`) are passable.
pub fn find_elevator_destination<F, P>(
    origin_y: i32,
    color: DyenamicColor,
    dir: ElevatorDir,
    max_distance: i32,
    mut block_at: F,
    mut is_passable: P,
) -> Option<i32>
where
    F: FnMut(i32) -> Option<String>,
    P: FnMut(i32) -> bool,
{
    if max_distance <= 0 {
        return None;
    }
    let step = match dir {
        ElevatorDir::Up => 1,
        ElevatorDir::Down => -1,
    };
    for dist in 1..=max_distance {
        let y = origin_y.checked_add(dist.checked_mul(step)?)?;
        let Some(id) = block_at(y) else {
            continue;
        };
        if parse_elevator_block(&id) == Some(color) && is_passable(y + 1) && is_passable(y + 2) {
            return Some(y);
        }
    }
    None
}

/// Determine the recolored Create sail block ID when right-clicking a sail with a dye.
///
/// Returns `None` for sail frames, non-sail blocks, non-dyenamic dyes, or matching color.
pub fn sail_dye_target(block_id: &str, dye_item_id: &str) -> Option<String> {
    let target_color = DyenamicColor::from_dye_item_id(dye_item_id)?;
    let (ns, path) = block_id.split_once(':')?;
    let is_sail = match ns {
        "create" => path.contains("sail") && !path.contains("frame"),
        MOD_ID => path.starts_with("create_") && path.ends_with("_sail"),
        _ => false,
    };
    if !is_sail {
        return None;
    }
    let target_id = format!("{MOD_ID}:create_{}_sail", target_color.as_str());
    if block_id == target_id {
        None
    } else {
        Some(target_id)
    }
}

/// Determine the recolored Create seat block ID when right-clicking a seat with a dye.
pub fn seat_dye_target(block_id: &str, dye_item_id: &str) -> Option<String> {
    let target_color = DyenamicColor::from_dye_item_id(dye_item_id)?;
    let (ns, path) = block_id.split_once(':')?;
    let is_seat = match ns {
        "create" => path.ends_with("_seat"),
        MOD_ID => path.starts_with("create_") && path.ends_with("_seat"),
        _ => false,
    };
    if !is_seat {
        return None;
    }
    let target_id = format!("{MOD_ID}:create_{}_seat", target_color.as_str());
    if block_id == target_id {
        None
    } else {
        Some(target_id)
    }
}

/// Determine the recolored Cooking for Blockheads block ID when right-clicking with a dye.
///
/// Matches upstream `CookingForBlockheadsCompat.recolorBlock`: `kitchen_floor` is not
/// a `BaseKitchenBlock` appliance and is dyed via crafting only.
pub fn kitchen_dye_target(block_id: &str, dye_item_id: &str) -> Option<String> {
    let target_color = DyenamicColor::from_dye_item_id(dye_item_id)?;
    let (ns, path) = block_id.split_once(':')?;
    let variant = match ns {
        "cookingforblockheads" => CFB_VARIANTS
            .iter()
            .copied()
            .filter(|v| *v != "kitchen_floor")
            .find(|v| path == *v || path.ends_with(&format!("_{v}"))),
        MOD_ID => {
            let rest = path.strip_prefix("cookingforblockheads_")?;
            CFB_VARIANTS
                .iter()
                .copied()
                .filter(|v| *v != "kitchen_floor")
                .find(|v| rest.ends_with(&format!("_{v}")))
        }
        _ => None,
    }?;
    let target_id = format!(
        "{MOD_ID}:cookingforblockheads_{}_{variant}",
        target_color.as_str()
    );
    if block_id == target_id {
        None
    } else {
        Some(target_id)
    }
}

/// Evaluate any right-click block dyeing interaction.
///
/// Returns `(target_block_id, consume_dye)`.
/// Mirrors upstream:
/// - `CreateCompat.playerRightClick`: consumes 1 dye when recoloring parent `create:*_sail`.
/// - `DyenamicsSailBlock.useItemOn`: does NOT consume dye when recoloring `dyenamicsandfriends:create_*_sail`.
/// - `CookingForBlockheadsCompat.playerRightClick`: consumes 1 dye for kitchen appliances.
pub fn dye_interaction(block_id: &str, item_id: &str) -> Option<(String, bool)> {
    if let Some(target) = sail_dye_target(block_id, item_id) {
        let consume = block_id.starts_with("create:");
        return Some((target, consume));
    }
    if let Some(target) = seat_dye_target(block_id, item_id) {
        return Some((target, false));
    }
    if let Some(target) = kitchen_dye_target(block_id, item_id) {
        return Some((target, true));
    }
    None
}

/// Clean-room port of `SophisticatedBackpacksCompat$ColorHelper` ARGB dye-blending algorithm.
///
/// Averages RGB channels across an optional existing color and all supplied Dyenamic dyes,
/// then scales brightness to the mean per-sample maximum channel. Returns opaque `0xFFRRGGBB`.
pub fn blend_backpack_color(base_argb: Option<u32>, dyes: &[DyenamicColor]) -> Option<u32> {
    if base_argb.is_none() && dyes.is_empty() {
        return None;
    }
    let mut sum = [0i32; 3];
    let mut max_sum = 0i32;
    let mut count = 0i32;

    if let Some(base) = base_argb {
        let r = ((base >> 16) & 0xFF) as f32;
        let g = ((base >> 8) & 0xFF) as f32;
        let b = (base & 0xFF) as f32;
        max_sum += r.max(g).max(b) as i32;
        sum[0] += r as i32;
        sum[1] += g as i32;
        sum[2] += b as i32;
        count += 1;
    }

    for dye in dyes {
        let rgb = dye.color_rgb();
        let r = ((rgb >> 16) & 0xFF) as i32;
        let g = ((rgb >> 8) & 0xFF) as i32;
        let b = (rgb & 0xFF) as i32;
        max_sum += r.max(g).max(b);
        sum[0] += r;
        sum[1] += g;
        sum[2] += b;
        count += 1;
    }

    if count == 0 {
        return None;
    }

    let mut r = sum[0] / count;
    let mut g = sum[1] / count;
    let mut b = sum[2] / count;
    let avg_max = max_sum as f32 / count as f32;
    let cur_max = r.max(g).max(b) as f32;

    if cur_max > 0.0 {
        r = ((r as f32 * avg_max) / cur_max) as i32;
        g = ((g as f32 * avg_max) / cur_max) as i32;
        b = ((b as f32 * avg_max) / cur_max) as i32;
    }

    let rgb = ((r.clamp(0, 255) as u32) << 16)
        | ((g.clamp(0, 255) as u32) << 8)
        | (b.clamp(0, 255) as u32);
    Some(0xFF00_0000 | rgb)
}

/// Vanilla color-mixing recipe included by `dyenamicsandfriends`:
/// blue dye + yellow dye -> 2x green dye.
pub fn green_dye_mix_result(first: &str, second: &str) -> Option<(&'static str, u32)> {
    let pair = (first, second);
    if pair == ("minecraft:blue_dye", "minecraft:yellow_dye")
        || pair == ("minecraft:yellow_dye", "minecraft:blue_dye")
    {
        Some(("minecraft:green_dye", 2))
    } else {
        None
    }
}

/// Parsed `/dyenamicsandfriends` command action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CommandAction {
    Info,
    Colors,
    Modules,
    ColorDetail(String),
    BlendColors(String, String),
}

/// Execute a parsed command action into a clean plain-text message.
pub fn format_command_output(action: &CommandAction) -> String {
    match action {
        CommandAction::Info => {
            let blocks = CompatModule::ALL
                .iter()
                .map(|m| m.blocks_per_color() * DyenamicColor::ALL.len())
                .sum::<usize>();
            let items = CompatModule::ALL
                .iter()
                .map(|m| m.items_per_color() * DyenamicColor::ALL.len())
                .sum::<usize>();
            format!(
                "Dyenamics and Friends: {} colors, {} active ATM10A compat modules, {} blocks, {} items (elevator range: {}).",
                DyenamicColor::ALL.len(),
                CompatModule::ALL.len(),
                blocks,
                items,
                MAX_ELEVATOR_DISTANCE
            )
        }
        CommandAction::Colors => {
            let parts: Vec<String> = DyenamicColor::ALL
                .iter()
                .map(|c| {
                    if c.light_level() > 0 {
                        format!("{} (#{:06X}, light {})", c.as_str(), c.color_rgb(), c.light_level())
                    } else {
                        format!("{} (#{:06X})", c.as_str(), c.color_rgb())
                    }
                })
                .collect();
            format!("Dyenamics colors ({}): {}", DyenamicColor::ALL.len(), parts.join(", "))
        }
        CommandAction::Modules => {
            let parts: Vec<String> = CompatModule::ALL
                .iter()
                .map(|m| {
                    let b = m.blocks_per_color() * DyenamicColor::ALL.len();
                    let i = m.items_per_color() * DyenamicColor::ALL.len();
                    if i > 0 {
                        format!("{} [{}]({b}b/{i}i)", m.mod_id(), m.display_name())
                    } else if b > 0 {
                        format!("{} [{}]({b}b)", m.mod_id(), m.display_name())
                    } else {
                        format!("{} [{}](recipe)", m.mod_id(), m.display_name())
                    }
                })
                .collect();
            format!("ATM10A compat modules ({}): {}", CompatModule::ALL.len(), parts.join(", "))
        }
        CommandAction::ColorDetail(name) => match DyenamicColor::from_name(name) {
            Some(c) => format!(
                "Color {} (id {}): rgb=#{:06X}, firework=#{:06X}, text=#{:06X}, light={}, vanilla={}",
                c.as_str(),
                c.id_num(),
                c.color_rgb(),
                c.firework_rgb(),
                c.text_rgb(),
                c.light_level(),
                c.analogue_vanilla()
            ),
            None => format!("Unknown Dyenamics color: {name}"),
        },
        CommandAction::BlendColors(a, b) => {
            let (Some(ca), Some(cb)) = (DyenamicColor::from_name(a), DyenamicColor::from_name(b))
            else {
                return format!("Unknown Dyenamics color in blend: {a}, {b}");
            };
            match blend_backpack_color(None, &[ca, cb]) {
                Some(argb) => format!(
                    "Blend({} + {}) = #{:06X}",
                    ca.as_str(),
                    cb.as_str(),
                    argb & 0x00FF_FFFF
                ),
                None => "Blend produced no color".to_string(),
            }
        }
    }
}
