//! Pure-Rust Modular Equipment & Upgrade Module grid rules for Draconic Evolution.

use super::TechLevel;

/// Maximum armor speed bonus multiplier (`DEConfig.armorSpeedLimit = 16.0`, i.e. +1600%).
pub const ARMOR_SPEED_LIMIT: f64 = 16.0;

/// Functional category of a Draconic Evolution equipment module.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModuleCategory {
    Aoe,
    AquaAdapt,
    AutoFeed,
    AutoFire,
    Damage,
    EnderCollection,
    Energy,
    EnergyLink,
    Flight,
    HillStep,
    Jump,
    JunkFilter,
    LargeShieldCapacity,
    MiningStability,
    NightVision,
    ProjAccuracy,
    ProjAntiImmune,
    ProjDamage,
    ProjGravComp,
    ProjPenetration,
    ProjVelocity,
    ShieldCapacity,
    ShieldControl,
    ShieldRecovery,
    Speed,
    TreeHarvest,
    Undying,
}

/// Equipment type supporting modular upgrades.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EquipmentKind {
    Pickaxe,
    Shovel,
    Axe,
    Hoe,
    Sword,
    Staff,
    Bow,
    Chestpiece,
    Capacitor,
}

/// Grid dimensions `(width, height)` for modular items by tier and kind.
pub const fn grid_dimensions(kind: EquipmentKind, tier: TechLevel) -> (u8, u8) {
    match (kind, tier) {
        (EquipmentKind::Chestpiece, TechLevel::Wyvern) => (6, 5),
        (EquipmentKind::Chestpiece, TechLevel::Draconic) => (8, 6),
        (EquipmentKind::Chestpiece, TechLevel::Chaotic) => (10, 8),
        (EquipmentKind::Staff, TechLevel::Draconic) => (8, 6),
        (EquipmentKind::Staff, TechLevel::Chaotic) => (10, 8),
        (EquipmentKind::Capacitor, TechLevel::Wyvern) => (5, 4),
        (EquipmentKind::Capacitor, TechLevel::Draconic) => (7, 5),
        (EquipmentKind::Capacitor, TechLevel::Chaotic) => (9, 6),
        (_, TechLevel::Wyvern) => (6, 4),
        (_, TechLevel::Draconic) => (7, 5),
        (_, TechLevel::Chaotic) => (8, 6),
        (_, TechLevel::Draconium) => (4, 4),
    }
}

/// Base energy capacity for modular equipment by tier and kind.
pub const fn base_energy_capacity(kind: EquipmentKind, tier: TechLevel) -> i64 {
    match (kind, tier) {
        (EquipmentKind::Capacitor, TechLevel::Wyvern) => 64_000_000,
        (EquipmentKind::Capacitor, TechLevel::Draconic) => 256_000_000,
        (EquipmentKind::Capacitor, TechLevel::Chaotic) => 1_024_000_000,
        (EquipmentKind::Staff, TechLevel::Draconic) => 128_000_000,
        (EquipmentKind::Staff, TechLevel::Chaotic) => 512_000_000,
        (_, TechLevel::Wyvern) => 4_000_000,
        (_, TechLevel::Draconic) => 16_000_000,
        (_, TechLevel::Chaotic) => 64_000_000,
        (_, TechLevel::Draconium) => 1_000_000,
    }
}

/// Parsed metadata of a module item (`item_<tier>_<category>`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModuleSpec {
    pub id: &'static str,
    pub tier: TechLevel,
    pub category: ModuleCategory,
}

/// All 71 modular upgrade items in Draconic Evolution 3.1.4.633.
pub const ALL_MODULES: &[ModuleSpec] = &[
    // Draconium (6)
    ModuleSpec { id: "item_draconium_aoe", tier: TechLevel::Draconium, category: ModuleCategory::Aoe },
    ModuleSpec { id: "item_draconium_auto_feed", tier: TechLevel::Draconium, category: ModuleCategory::AutoFeed },
    ModuleSpec { id: "item_draconium_damage", tier: TechLevel::Draconium, category: ModuleCategory::Damage },
    ModuleSpec { id: "item_draconium_energy", tier: TechLevel::Draconium, category: ModuleCategory::Energy },
    ModuleSpec { id: "item_draconium_jump", tier: TechLevel::Draconium, category: ModuleCategory::Jump },
    ModuleSpec { id: "item_draconium_speed", tier: TechLevel::Draconium, category: ModuleCategory::Speed },
    // Wyvern (26)
    ModuleSpec { id: "item_wyvern_aoe", tier: TechLevel::Wyvern, category: ModuleCategory::Aoe },
    ModuleSpec { id: "item_wyvern_aqua_adapt", tier: TechLevel::Wyvern, category: ModuleCategory::AquaAdapt },
    ModuleSpec { id: "item_wyvern_auto_feed", tier: TechLevel::Wyvern, category: ModuleCategory::AutoFeed },
    ModuleSpec { id: "item_wyvern_auto_fire", tier: TechLevel::Wyvern, category: ModuleCategory::AutoFire },
    ModuleSpec { id: "item_wyvern_damage", tier: TechLevel::Wyvern, category: ModuleCategory::Damage },
    ModuleSpec { id: "item_wyvern_ender_collection", tier: TechLevel::Wyvern, category: ModuleCategory::EnderCollection },
    ModuleSpec { id: "item_wyvern_energy", tier: TechLevel::Wyvern, category: ModuleCategory::Energy },
    ModuleSpec { id: "item_wyvern_energy_link", tier: TechLevel::Wyvern, category: ModuleCategory::EnergyLink },
    ModuleSpec { id: "item_wyvern_flight", tier: TechLevel::Wyvern, category: ModuleCategory::Flight },
    ModuleSpec { id: "item_wyvern_hill_step", tier: TechLevel::Wyvern, category: ModuleCategory::HillStep },
    ModuleSpec { id: "item_wyvern_jump", tier: TechLevel::Wyvern, category: ModuleCategory::Jump },
    ModuleSpec { id: "item_wyvern_junk_filter", tier: TechLevel::Wyvern, category: ModuleCategory::JunkFilter },
    ModuleSpec { id: "item_wyvern_large_shield_capacity", tier: TechLevel::Wyvern, category: ModuleCategory::LargeShieldCapacity },
    ModuleSpec { id: "item_wyvern_mining_stability", tier: TechLevel::Wyvern, category: ModuleCategory::MiningStability },
    ModuleSpec { id: "item_wyvern_night_vision", tier: TechLevel::Wyvern, category: ModuleCategory::NightVision },
    ModuleSpec { id: "item_wyvern_proj_accuracy", tier: TechLevel::Wyvern, category: ModuleCategory::ProjAccuracy },
    ModuleSpec { id: "item_wyvern_proj_damage", tier: TechLevel::Wyvern, category: ModuleCategory::ProjDamage },
    ModuleSpec { id: "item_wyvern_proj_grav_comp", tier: TechLevel::Wyvern, category: ModuleCategory::ProjGravComp },
    ModuleSpec { id: "item_wyvern_proj_penetration", tier: TechLevel::Wyvern, category: ModuleCategory::ProjPenetration },
    ModuleSpec { id: "item_wyvern_proj_velocity", tier: TechLevel::Wyvern, category: ModuleCategory::ProjVelocity },
    ModuleSpec { id: "item_wyvern_shield_capacity", tier: TechLevel::Wyvern, category: ModuleCategory::ShieldCapacity },
    ModuleSpec { id: "item_wyvern_shield_control", tier: TechLevel::Wyvern, category: ModuleCategory::ShieldControl },
    ModuleSpec { id: "item_wyvern_shield_recovery", tier: TechLevel::Wyvern, category: ModuleCategory::ShieldRecovery },
    ModuleSpec { id: "item_wyvern_speed", tier: TechLevel::Wyvern, category: ModuleCategory::Speed },
    ModuleSpec { id: "item_wyvern_tree_harvest", tier: TechLevel::Wyvern, category: ModuleCategory::TreeHarvest },
    ModuleSpec { id: "item_wyvern_undying", tier: TechLevel::Wyvern, category: ModuleCategory::Undying },
    // Draconic (21)
    ModuleSpec { id: "item_draconic_aoe", tier: TechLevel::Draconic, category: ModuleCategory::Aoe },
    ModuleSpec { id: "item_draconic_auto_feed", tier: TechLevel::Draconic, category: ModuleCategory::AutoFeed },
    ModuleSpec { id: "item_draconic_damage", tier: TechLevel::Draconic, category: ModuleCategory::Damage },
    ModuleSpec { id: "item_draconic_ender_collection", tier: TechLevel::Draconic, category: ModuleCategory::EnderCollection },
    ModuleSpec { id: "item_draconic_energy", tier: TechLevel::Draconic, category: ModuleCategory::Energy },
    ModuleSpec { id: "item_draconic_energy_link", tier: TechLevel::Draconic, category: ModuleCategory::EnergyLink },
    ModuleSpec { id: "item_draconic_flight", tier: TechLevel::Draconic, category: ModuleCategory::Flight },
    ModuleSpec { id: "item_draconic_jump", tier: TechLevel::Draconic, category: ModuleCategory::Jump },
    ModuleSpec { id: "item_draconic_large_shield_capacity", tier: TechLevel::Draconic, category: ModuleCategory::LargeShieldCapacity },
    ModuleSpec { id: "item_draconic_proj_accuracy", tier: TechLevel::Draconic, category: ModuleCategory::ProjAccuracy },
    ModuleSpec { id: "item_draconic_proj_anti_immune", tier: TechLevel::Draconic, category: ModuleCategory::ProjAntiImmune },
    ModuleSpec { id: "item_draconic_proj_damage", tier: TechLevel::Draconic, category: ModuleCategory::ProjDamage },
    ModuleSpec { id: "item_draconic_proj_grav_comp", tier: TechLevel::Draconic, category: ModuleCategory::ProjGravComp },
    ModuleSpec { id: "item_draconic_proj_penetration", tier: TechLevel::Draconic, category: ModuleCategory::ProjPenetration },
    ModuleSpec { id: "item_draconic_proj_velocity", tier: TechLevel::Draconic, category: ModuleCategory::ProjVelocity },
    ModuleSpec { id: "item_draconic_shield_capacity", tier: TechLevel::Draconic, category: ModuleCategory::ShieldCapacity },
    ModuleSpec { id: "item_draconic_shield_control", tier: TechLevel::Draconic, category: ModuleCategory::ShieldControl },
    ModuleSpec { id: "item_draconic_shield_recovery", tier: TechLevel::Draconic, category: ModuleCategory::ShieldRecovery },
    ModuleSpec { id: "item_draconic_speed", tier: TechLevel::Draconic, category: ModuleCategory::Speed },
    ModuleSpec { id: "item_draconic_tree_harvest", tier: TechLevel::Draconic, category: ModuleCategory::TreeHarvest },
    ModuleSpec { id: "item_draconic_undying", tier: TechLevel::Draconic, category: ModuleCategory::Undying },
    // Chaotic (18)
    ModuleSpec { id: "item_chaotic_aoe", tier: TechLevel::Chaotic, category: ModuleCategory::Aoe },
    ModuleSpec { id: "item_chaotic_damage", tier: TechLevel::Chaotic, category: ModuleCategory::Damage },
    ModuleSpec { id: "item_chaotic_energy", tier: TechLevel::Chaotic, category: ModuleCategory::Energy },
    ModuleSpec { id: "item_chaotic_energy_link", tier: TechLevel::Chaotic, category: ModuleCategory::EnergyLink },
    ModuleSpec { id: "item_chaotic_flight", tier: TechLevel::Chaotic, category: ModuleCategory::Flight },
    ModuleSpec { id: "item_chaotic_jump", tier: TechLevel::Chaotic, category: ModuleCategory::Jump },
    ModuleSpec { id: "item_chaotic_large_shield_capacity", tier: TechLevel::Chaotic, category: ModuleCategory::LargeShieldCapacity },
    ModuleSpec { id: "item_chaotic_proj_accuracy", tier: TechLevel::Chaotic, category: ModuleCategory::ProjAccuracy },
    ModuleSpec { id: "item_chaotic_proj_damage", tier: TechLevel::Chaotic, category: ModuleCategory::ProjDamage },
    ModuleSpec { id: "item_chaotic_proj_grav_comp", tier: TechLevel::Chaotic, category: ModuleCategory::ProjGravComp },
    ModuleSpec { id: "item_chaotic_proj_penetration", tier: TechLevel::Chaotic, category: ModuleCategory::ProjPenetration },
    ModuleSpec { id: "item_chaotic_proj_velocity", tier: TechLevel::Chaotic, category: ModuleCategory::ProjVelocity },
    ModuleSpec { id: "item_chaotic_shield_capacity", tier: TechLevel::Chaotic, category: ModuleCategory::ShieldCapacity },
    ModuleSpec { id: "item_chaotic_shield_control", tier: TechLevel::Chaotic, category: ModuleCategory::ShieldControl },
    ModuleSpec { id: "item_chaotic_shield_recovery", tier: TechLevel::Chaotic, category: ModuleCategory::ShieldRecovery },
    ModuleSpec { id: "item_chaotic_speed", tier: TechLevel::Chaotic, category: ModuleCategory::Speed },
    ModuleSpec { id: "item_chaotic_tree_harvest", tier: TechLevel::Chaotic, category: ModuleCategory::TreeHarvest },
    ModuleSpec { id: "item_chaotic_undying", tier: TechLevel::Chaotic, category: ModuleCategory::Undying },
];

/// Look up a module spec by bare or qualified item id.
pub fn find_module(id: &str) -> Option<&'static ModuleSpec> {
    let bare = id.strip_prefix("draconicevolution:").unwrap_or(id);
    ALL_MODULES.iter().find(|m| m.id == bare)
}

/// Aggregated stat totals computed from installed modules.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct ModuleStats {
    pub energy_bonus: i64,
    pub shield_capacity: f64,
    pub shield_recovery: f64,
    pub damage_bonus: f64,
    pub speed_bonus: f64,
    pub jump_bonus: f64,
    pub aoe_radius: u8,
    pub creative_flight: bool,
    pub elytra_flight: bool,
    pub night_vision: bool,
    pub undying: bool,
    pub tree_harvest: bool,
}

/// Tier-scaled value helper for module aggregation.
const fn tier_scale(tier: TechLevel) -> f64 {
    match tier {
        TechLevel::Draconium => 1.0,
        TechLevel::Wyvern => 2.0,
        TechLevel::Draconic => 4.0,
        TechLevel::Chaotic => 8.0,
    }
}

/// Aggregates stats for a slice of installed module specs against an item tier.
/// Rejects modules whose tier exceeds `host_tier`.
pub fn aggregate_stats(host_kind: EquipmentKind, host_tier: TechLevel, installed: &[ModuleSpec]) -> ModuleStats {
    let mut stats = ModuleStats {
        energy_bonus: base_energy_capacity(host_kind, host_tier),
        ..ModuleStats::default()
    };
    for m in installed {
        if m.tier > host_tier {
            continue;
        }
        let s = tier_scale(m.tier);
        match m.category {
            ModuleCategory::Energy => {
                stats.energy_bonus = stats.energy_bonus.saturating_add((4_000_000.0 * s) as i64);
            }
            ModuleCategory::ShieldCapacity => stats.shield_capacity += 50.0 * s,
            ModuleCategory::LargeShieldCapacity => stats.shield_capacity += 125.0 * s,
            ModuleCategory::ShieldRecovery => stats.shield_recovery += 1.0 * s,
            ModuleCategory::Damage => stats.damage_bonus += 4.0 * s,
            ModuleCategory::Speed => {
                stats.speed_bonus = (stats.speed_bonus + 0.5 * s).min(ARMOR_SPEED_LIMIT);
            }
            ModuleCategory::Jump => stats.jump_bonus += 0.4 * s,
            ModuleCategory::Aoe => {
                let r = match m.tier {
                    TechLevel::Draconium => 1,
                    TechLevel::Wyvern => 2,
                    TechLevel::Draconic => 3,
                    TechLevel::Chaotic => 5,
                };
                stats.aoe_radius = stats.aoe_radius.max(r);
            }
            ModuleCategory::Flight => {
                stats.elytra_flight = true;
                if m.tier >= TechLevel::Draconic {
                    stats.creative_flight = true;
                }
            }
            ModuleCategory::NightVision => stats.night_vision = true,
            ModuleCategory::Undying => stats.undying = true,
            ModuleCategory::TreeHarvest => stats.tree_harvest = true,
            _ => {}
        }
    }
    stats
}
