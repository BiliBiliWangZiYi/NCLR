//! Pure-Rust tool, weapon, ammo, and armor rules for Immersive Engineering.
//!
//! Zero Horizon types — unit-tested directly in `tests/logic`.

/// All 28 IE damage types from `data/immersiveengineering/damage_type/`.
pub const DAMAGE_TYPES: &[&str] = &[
    "immersiveengineering:acid",
    "immersiveengineering:crushed",
    "immersiveengineering:railgun",
    "immersiveengineering:railgun_turret",
    "immersiveengineering:razor_shock",
    "immersiveengineering:razor_wire",
    "immersiveengineering:revolver_armorpiercing",
    "immersiveengineering:revolver_armorpiercing_turret",
    "immersiveengineering:revolver_buckshot",
    "immersiveengineering:revolver_buckshot_turret",
    "immersiveengineering:revolver_casull",
    "immersiveengineering:revolver_casull_turret",
    "immersiveengineering:revolver_dragonsbreath",
    "immersiveengineering:revolver_dragonsbreath_turret",
    "immersiveengineering:revolver_homing",
    "immersiveengineering:revolver_homing_turret",
    "immersiveengineering:revolver_potion",
    "immersiveengineering:revolver_potion_turret",
    "immersiveengineering:revolver_silver",
    "immersiveengineering:revolver_silver_turret",
    "immersiveengineering:revolver_wolfpack",
    "immersiveengineering:revolver_wolfpack_turret",
    "immersiveengineering:sawblade",
    "immersiveengineering:sawblade_turret",
    "immersiveengineering:sawmill",
    "immersiveengineering:tesla",
    "immersiveengineering:tesla_primary",
    "immersiveengineering:wire_shock",
];

/// Engineer's Hammer crafting-table ore crushing (raw ore/ingot -> dust).
pub fn hammer_crushing_output(item_id: &str) -> Option<&'static str> {
    match item_id {
        "minecraft:raw_iron" | "minecraft:iron_ore" | "minecraft:deepslate_iron_ore" => {
            Some("immersiveengineering:dust_iron")
        }
        "minecraft:raw_gold" | "minecraft:gold_ore" | "minecraft:deepslate_gold_ore" => {
            Some("immersiveengineering:dust_gold")
        }
        "minecraft:raw_copper" | "minecraft:copper_ore" | "minecraft:deepslate_copper_ore" => {
            Some("immersiveengineering:dust_copper")
        }
        "immersiveengineering:raw_lead" | "immersiveengineering:ore_lead" | "immersiveengineering:deepslate_ore_lead" => {
            Some("immersiveengineering:dust_lead")
        }
        "immersiveengineering:raw_silver" | "immersiveengineering:ore_silver" | "immersiveengineering:deepslate_ore_silver" => {
            Some("immersiveengineering:dust_silver")
        }
        "immersiveengineering:raw_nickel" | "immersiveengineering:ore_nickel" | "immersiveengineering:deepslate_ore_nickel" => {
            Some("immersiveengineering:dust_nickel")
        }
        "immersiveengineering:raw_aluminum" | "immersiveengineering:ore_aluminum" | "immersiveengineering:deepslate_ore_aluminum" => {
            Some("immersiveengineering:dust_aluminum")
        }
        "immersiveengineering:raw_uranium" | "immersiveengineering:ore_uranium" | "immersiveengineering:deepslate_ore_uranium" => {
            Some("immersiveengineering:dust_uranium")
        }
        _ => None,
    }
}

/// Revolver cartridge ballistic stats.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CartridgeSpec {
    pub item_id: &'static str,
    pub damage_type: &'static str,
    pub damage: f32,
    pub pellets: u8,
    pub armor_piercing: bool,
    pub incendiary: bool,
}

pub const REVOLVER_CARTRIDGES: &[CartridgeSpec] = &[
    CartridgeSpec { item_id: "immersiveengineering:bullet_casull", damage_type: "immersiveengineering:revolver_casull", damage: 10.0, pellets: 1, armor_piercing: false, incendiary: false },
    CartridgeSpec { item_id: "immersiveengineering:bullet_armor_piercing", damage_type: "immersiveengineering:revolver_armorpiercing", damage: 10.0, pellets: 1, armor_piercing: true, incendiary: false },
    CartridgeSpec { item_id: "immersiveengineering:bullet_buckshot", damage_type: "immersiveengineering:revolver_buckshot", damage: 2.0, pellets: 10, armor_piercing: false, incendiary: false },
    CartridgeSpec { item_id: "immersiveengineering:bullet_silver", damage_type: "immersiveengineering:revolver_silver", damage: 10.0, pellets: 1, armor_piercing: false, incendiary: false },
    CartridgeSpec { item_id: "immersiveengineering:bullet_dragons_breath", damage_type: "immersiveengineering:revolver_dragonsbreath", damage: 1.5, pellets: 12, armor_piercing: false, incendiary: true },
    CartridgeSpec { item_id: "immersiveengineering:bullet_homing", damage_type: "immersiveengineering:revolver_homing", damage: 8.0, pellets: 1, armor_piercing: false, incendiary: false },
    CartridgeSpec { item_id: "immersiveengineering:bullet_wolfpack", damage_type: "immersiveengineering:revolver_wolfpack", damage: 6.0, pellets: 1, armor_piercing: false, incendiary: false },
    CartridgeSpec { item_id: "immersiveengineering:bullet_he", damage_type: "immersiveengineering:revolver_casull", damage: 12.0, pellets: 1, armor_piercing: false, incendiary: true },
];

pub fn find_cartridge(item_id: &str) -> Option<&'static CartridgeSpec> {
    REVOLVER_CARTRIDGES.iter().find(|c| c.item_id == item_id)
}

/// Railgun projectile specs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RailgunAmmoSpec {
    pub item_id: &'static str,
    pub damage: f32,
    pub gravity_mod: f32,
    pub energy_cost: u32,
}

pub const RAILGUN_AMMO: &[RailgunAmmoSpec] = &[
    RailgunAmmoSpec { item_id: "immersiveengineering:stick_iron", damage: 20.0, gravity_mod: 1.0, energy_cost: 800 },
    RailgunAmmoSpec { item_id: "immersiveengineering:stick_steel", damage: 24.0, gravity_mod: 0.9, energy_cost: 800 },
    RailgunAmmoSpec { item_id: "immersiveengineering:stick_aluminum", damage: 16.0, gravity_mod: 0.5, energy_cost: 800 },
    RailgunAmmoSpec { item_id: "immersiveengineering:stick_netherite", damage: 32.0, gravity_mod: 1.1, energy_cost: 800 },
    RailgunAmmoSpec { item_id: "immersiveengineering:graphite_electrode", damage: 22.0, gravity_mod: 1.0, energy_cost: 800 },
];

/// Whether a damage type ID is an IE electrical shock damage type attenuated by Faraday armor.
pub fn is_shock_damage_type(damage_type: &str) -> bool {
    matches!(
        damage_type,
        "immersiveengineering:wire_shock"
            | "immersiveengineering:razor_shock"
            | "immersiveengineering:tesla"
            | "immersiveengineering:tesla_primary"
    )
}

/// Count how many Faraday suit pieces an entity is wearing given equipped armor item IDs.
pub fn count_faraday_pieces(armor_ids: &[&str]) -> u8 {
    armor_ids
        .iter()
        .filter(|id| {
            matches!(
                **id,
                "immersiveengineering:faraday_suit_head"
                    | "immersiveengineering:faraday_suit_chest"
                    | "immersiveengineering:faraday_suit_legs"
                    | "immersiveengineering:faraday_suit_feet"
                    | "immersiveengineering:armor_faraday_helmet"
                    | "immersiveengineering:armor_faraday_chestplate"
                    | "immersiveengineering:armor_faraday_leggings"
                    | "immersiveengineering:armor_faraday_boots"
            )
        })
        .count() as u8
}

/// Format a voltmeter readout for a block/connector.
pub fn format_voltmeter_readout(label: &str, stored: u32, capacity: u32, wire_count: usize) -> String {
    let pct = if capacity == 0 {
        0.0
    } else {
        (f64::from(stored) / f64::from(capacity)) * 100.0
    };
    format!(
        "[IE Voltmeter] {label}: {stored} / {capacity} IF ({pct:.1}%) | Wires: {wire_count}"
    )
}
