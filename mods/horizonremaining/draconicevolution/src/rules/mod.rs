//! Pure domain rules for Draconic Evolution (zero Horizon types; unit-tested in tests/logic).

pub mod energy;
pub mod fusion;
pub mod modules;
pub mod reactor;
pub mod world;

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "draconicevolution";

/// All 51 block identifiers (unqualified) in Draconic Evolution 3.1.4.633.
pub const DE_BLOCKS: &[&str] = &[
    "awakened_crafting_injector",
    "awakened_draconium_block",
    "basic_crafting_injector",
    "basic_io_crystal",
    "basic_relay_crystal",
    "basic_wireless_crystal",
    "celestial_manipulator",
    "chaos_crystal",
    "chaos_crystal_part",
    "chaotic_crafting_injector",
    "comet_spawner",
    "crafting_core",
    "creative_op_capacitor",
    "deepslate_draconium_ore",
    "disenchanter",
    "dislocation_inhibitor",
    "dislocator_pedestal",
    "dislocator_receptacle",
    "draconic_io_crystal",
    "draconic_relay_crystal",
    "draconic_wireless_crystal",
    "draconium_block",
    "draconium_chest",
    "end_draconium_ore",
    "energy_core",
    "energy_core_stabilizer",
    "energy_pylon",
    "energy_transfuser",
    "entity_detector",
    "entity_detector_advanced",
    "fluid_gate",
    "flux_gate",
    "generator",
    "grinder",
    "infused_obsidian",
    "nether_draconium_ore",
    "overworld_draconium_ore",
    "particle_generator",
    "placed_item",
    "portal",
    "potentiometer",
    "rain_sensor",
    "reactor_core",
    "reactor_injector",
    "reactor_stabilizer",
    "stabilized_spawner",
    "structure_block",
    "wyvern_crafting_injector",
    "wyvern_io_crystal",
    "wyvern_relay_crystal",
    "wyvern_wireless_crystal",
];

/// Count of non-block standalone items (62) + modular upgrade chips (71).
pub const DE_NON_BLOCK_ITEM_COUNT: usize = 133;

/// Technology tier used across fusion crafting, energy crystals, tools, armor, and modules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TechLevel {
    Draconium = 0,
    Wyvern = 1,
    Draconic = 2,
    Chaotic = 3,
}

impl TechLevel {
    pub const ALL: [TechLevel; 4] = [
        TechLevel::Draconium,
        TechLevel::Wyvern,
        TechLevel::Draconic,
        TechLevel::Chaotic,
    ];

    /// Parse a tech level string from recipe JSONs or commands.
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "draconium" | "basic" => Some(Self::Draconium),
            "wyvern" => Some(Self::Wyvern),
            "draconic" | "awakened" => Some(Self::Draconic),
            "chaotic" | "chaos" => Some(Self::Chaotic),
            _ => None,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Draconium => "draconium",
            Self::Wyvern => "wyvern",
            Self::Draconic => "draconic",
            Self::Chaotic => "chaotic",
        }
    }

    /// Fusion crafting charging phase duration in ticks (`DEConfig.fusionChargeTime`).
    pub const fn fusion_charge_ticks(self) -> u32 {
        match self {
            Self::Draconium => 300,
            Self::Wyvern => 220,
            Self::Draconic => 140,
            Self::Chaotic => 60,
        }
    }

    /// Fusion crafting crafting phase duration in ticks (`DEConfig.fusionCraftTime`).
    pub const fn fusion_craft_ticks(self) -> u32 {
        match self {
            Self::Draconium => 300,
            Self::Wyvern => 220,
            Self::Draconic => 140,
            Self::Chaotic => 60,
        }
    }
}

/// Validates a namespaced or unqualified lowercase resource identifier.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':'))
}

/// Ensures an identifier carries the `draconicevolution:` namespace when unqualified.
pub fn qualify_id(id: &str) -> String {
    if id.contains(':') {
        id.to_owned()
    } else {
        format!("{MOD_ID}:{id}")
    }
}

/// Returns whether an unqualified or qualified block ID belongs to Draconic Evolution.
pub fn is_de_block(id: &str) -> bool {
    let bare = id.strip_prefix("draconicevolution:").unwrap_or(id);
    DE_BLOCKS.binary_search(&bare).is_ok()
}
