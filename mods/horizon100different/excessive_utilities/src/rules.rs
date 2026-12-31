//! Pure domain rules for Excessive Utilities (zero Horizon types; unit-tested in tests/logic).
//!
//! All numeric defaults, formulas, and enum variants are matched against
//! `excessive-utilities-1.21.1-1.11.0-build.69.jar` (`ServerConfig.kt`, `SpikeBlock.kt`,
//! `UnstableIngotItem.kt`, `SpeedUpgradeItem.kt`, `WindMillBlockEntity.kt`, `GeneratorType.kt`).

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::TAU;

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "excessive_utilities";

// --- Exact ServerConfig.kt defaults ---
pub const MANUAL_MILL_GP: f64 = 15.0;
pub const SOLAR_PANEL_GP: f64 = 1.0;
pub const LUNAR_PANEL_GP: f64 = 1.0;
pub const LAVA_MILL_GP: f64 = 2.0;
pub const FIRE_MILL_GP: f64 = 4.0;
pub const WATER_MILL_GP_PER_SIDE: f64 = 4.0;
pub const DRAGON_EGG_MILL_GP: f64 = 500.0;
pub const CREATIVE_MILL_GP: f64 = 10_000.0;

pub const RED_COAL_GP_COST: f64 = 4.0;
pub const RED_COAL_BURN_TIME_MULT: f64 = 8.0;
pub const VANILLA_COAL_BURN_TICKS: u32 = 1600;

pub const CHICKEN_WING_RING_GP: f64 = 1.0;
pub const CHICKEN_WING_FALL_SPEED: f64 = 0.1;
pub const CHICKEN_WING_DURATION_TICKS: u32 = 200;
pub const CHICKEN_WING_RECHARGE_TICKS: u32 = 100;

pub const FLYING_SQUID_RING_GP: f64 = 16.0;
pub const FLYING_SQUID_THRUST_MULT: f64 = 1.1;
pub const FLYING_SQUID_MAX_UPWARD_SPEED: f64 = 1.0;
pub const FLYING_SQUID_DURATION_TICKS: u32 = 300;
pub const FLYING_SQUID_RECHARGE_TICKS: u32 = 200;

pub const ANGEL_RING_GP: f64 = 64.0;

pub const WIRELESS_FE_GP_PER_CONN: f64 = 1.0;
pub const WIRELESS_FE_RANGE: i32 = 4;
pub const WIRELESS_FE_RATE: u32 = 80;

pub const CHANDELIER_RADIUS: i32 = 16;
pub const MAGNUM_TORCH_RADIUS: i32 = 64;
pub const SOUND_MUFFLER_RADIUS: f64 = 8.0;

pub const UNSTABLE_MAX_COUNTDOWN: i32 = 200;
pub const UNSTABLE_EXPLOSION_RADIUS: f32 = 2.0;

pub const SURVIVALIST_FE_PER_TICK: u32 = 5;
pub const SURVIVALIST_BURN_MULT: f64 = 100.0;
pub const FURNACE_GEN_FE_PER_TICK: u32 = 40;
pub const FURNACE_GEN_BURN_MULT: f64 = 2.5;
pub const OVERCLOCKED_FE_PER_BURN_TICK: u32 = 40;
pub const NETHER_STAR_GEN_RADIUS: f64 = 10.0;
pub const DEATH_GEN_RADIUS: f64 = 3.0;
pub const RAINBOW_GEN_FE_PER_TICK: u64 = 25_000_000;

pub const STONE_DRUM_MB: u64 = 16_000;
pub const IRON_DRUM_MB: u64 = 256_000;
pub const REINFORCED_LARGE_DRUM_MB: u64 = 4_096_000;
pub const DEMON_DRUM_MB: u64 = 65_536_000;
pub const BEDROCKIUM_DRUM_MB: u64 = 1_048_576_000;

pub const CURSED_EARTH_CHECK_RADIUS: f64 = 8.0;
pub const CURSED_EARTH_MAX_MOBS: usize = 10;
pub const CURSED_EARTH_BONUS_STRENGTH: f64 = 1.5;
pub const CURSED_EARTH_BONUS_SPEED: f64 = 0.2;

pub const HEALTH_PER_SOUL_FRAGMENT: f64 = 2.0;
pub const HEALING_AXE_FOOD: i32 = 1;
pub const HEALING_AXE_SATURATION: f32 = 0.2;
pub const HEALING_AXE_HEALTH_TRANSFER: f32 = 4.0;

pub const CONVEYOR_BELT_SPEED: f64 = 0.1;
pub const REDSTONE_CLOCK_PERIOD: u64 = 20;
pub const MANUAL_MILL_CRANK_TICKS: u64 = 40;

pub const WATERING_CAN_RADIUS: i32 = 3;
pub const WATERING_CAN_TICK_CHANCE: f64 = 0.3;
pub const WATERING_CAN_WATER_MB: u32 = 10;
pub const REINFORCED_WATERING_CAN_RADIUS: i32 = 5;
pub const REINFORCED_WATERING_CAN_TICK_CHANCE: f64 = 0.5;

pub const INVERSION_RITUAL_INTERVAL: u32 = 20;
pub const INVERSION_RITUAL_SPAWNS_PER: u32 = 1;
pub const INVERSION_RITUAL_MAX_MONSTERS: u32 = 100;
pub const INVERSION_RITUAL_KILLS_PER: u32 = 100;

pub const DEEP_DARK_DAMAGE: f32 = 1.0;
pub const DEEP_DARK_INTERVAL: u32 = 100;
pub const DEEP_DARK_SAFE_LIGHT: u8 = 4;

pub const ENDER_QUARRY_FE_PER_BLOCK: f64 = 10.0;
pub const ENDER_QUARRY_BLOCKS_PER_TICK: f64 = 0.5;
pub const QUANTUM_QUARRY_FE_PER_BLOCK: f64 = 20_000.0;
pub const QUANTUM_QUARRY_BLOCKS_PER_TICK: f64 = 2.0;

pub const HEATING_COIL_BURN_TIME: u32 = 20;
pub const HEATING_COIL_BURN_COST: u32 = 50;
pub const HEATING_COIL_MAX_ENERGY: u32 = 1_500_000;

pub const BASIC_FILING_CABINET_CAP: u32 = 270;
pub const ADVANCED_FILING_CABINET_CAP: u32 = 540;

pub const FLAT_ITEM_TRANSFER_SPEED: u32 = 1;
pub const FLAT_FLUID_TRANSFER_SPEED: u32 = 50;

pub const MILL_BLOCKS: &[&str] = &[
    "excessive_utilities:manual_mill",
    "excessive_utilities:solar_panel",
    "excessive_utilities:lunar_panel",
    "excessive_utilities:lava_mill",
    "excessive_utilities:fire_mill",
    "excessive_utilities:water_mill",
    "excessive_utilities:wind_mill",
    "excessive_utilities:dragon_egg_mill",
    "excessive_utilities:creative_mill",
];

pub const GENERATOR_BLOCKS: &[&str] = &[
    "excessive_utilities:culinary_generator",
    "excessive_utilities:disenchantment_generator",
    "excessive_utilities:ender_generator",
    "excessive_utilities:explosive_generator",
    "excessive_utilities:frosty_generator",
    "excessive_utilities:furnace_generator",
    "excessive_utilities:halitosis_generator",
    "excessive_utilities:heated_redstone_generator",
    "excessive_utilities:magmatic_generator",
    "excessive_utilities:nether_star_generator",
    "excessive_utilities:overclocked_generator",
    "excessive_utilities:pink_generator",
    "excessive_utilities:potion_generator",
    "excessive_utilities:slimy_generator",
    "excessive_utilities:survivalist_generator",
    "excessive_utilities:death_generator",
    "excessive_utilities:rainbow_generator",
];

pub const SPIKE_BLOCKS: &[&str] = &[
    "excessive_utilities:wooden_spike",
    "excessive_utilities:stone_spike",
    "excessive_utilities:iron_spike",
    "excessive_utilities:golden_spike",
    "excessive_utilities:diamond_spike",
    "excessive_utilities:netherite_spike",
    "excessive_utilities:creative_spike",
];

pub const DRUM_BLOCKS: &[&str] = &[
    "excessive_utilities:stone_drum",
    "excessive_utilities:iron_drum",
    "excessive_utilities:reinforced_large_drum",
    "excessive_utilities:demonically_gargantuan_drum",
    "excessive_utilities:bedrockium_drum",
    "excessive_utilities:creative_drum",
];

pub const TRASH_CAN_BLOCKS: &[&str] = &[
    "excessive_utilities:trash_can",
    "excessive_utilities:trash_can_fluid",
    "excessive_utilities:trash_can_energy",
    "excessive_utilities:trash_can_chest",
];

pub const SUPPRESSOR_BLOCKS: &[&str] = &[
    "excessive_utilities:chandelier",
    "excessive_utilities:magnum_torch",
    "excessive_utilities:sound_muffler",
];

pub const MACHINE_BLOCKS: &[&str] = &[
    "excessive_utilities:crusher",
    "excessive_utilities:resonator",
    "excessive_utilities:qed",
    "excessive_utilities:enchanter",
    "excessive_utilities:furnace",
];

pub const ANGEL_RING_ITEMS: &[&str] = &[
    "excessive_utilities:angel_ring",
    "excessive_utilities:angel_ring_bat",
    "excessive_utilities:angel_ring_butterfly",
    "excessive_utilities:angel_ring_demon",
    "excessive_utilities:angel_ring_feather",
    "excessive_utilities:angel_ring_gold",
    "excessive_utilities:angel_ring_invisible",
];

pub const ALL_RING_ITEMS: &[&str] = &[
    "excessive_utilities:angel_ring",
    "excessive_utilities:angel_ring_bat",
    "excessive_utilities:angel_ring_butterfly",
    "excessive_utilities:angel_ring_demon",
    "excessive_utilities:angel_ring_feather",
    "excessive_utilities:angel_ring_gold",
    "excessive_utilities:angel_ring_invisible",
    "excessive_utilities:chicken_wing_ring",
    "excessive_utilities:ring_of_the_flying_squid",
];

/// Validate a namespaced or bare resource identifier.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':')
        })
}

/// Exact Speed Upgrade GP cost formula from `SpeedUpgradeItem.kt`:
/// `if (count <= 0) 0.0 else (count * (122 + 4 * count)) / 126.0`
pub fn speed_upgrade_gp_cost(count: i32) -> f64 {
    if count <= 0 {
        0.0
    } else {
        let c = i64::from(count);
        (c * (122 + 4 * c)) as f64 / 126.0
    }
}

/// Exact Wind Mill GP output formula from `WindMillBlockEntity.kt`.
pub fn wind_mill_gp(
    game_time: i64,
    is_raining: bool,
    is_thundering: bool,
    north_empty: bool,
    south_empty: bool,
) -> f64 {
    if !north_empty || !south_empty {
        return 0.0;
    }
    let wave = ((game_time as f32 * TAU as f32) as f64 / 6000.0).sin();
    let weather = if is_thundering {
        2.0
    } else if is_raining {
        1.0
    } else {
        0.0
    };
    (0.5 + wave + weather).max(0.0)
}

/// Burn time in ticks for Red Coal (`8.0 * vanilla_coal`).
pub fn red_coal_burn_ticks() -> u32 {
    (f64::from(VANILLA_COAL_BURN_TICKS) * RED_COAL_BURN_TIME_MULT) as u32
}

/// GP cost of holding/wearing a ring item, or `None` if not a GP ring.
pub fn ring_gp_cost(item_id: &str) -> Option<f64> {
    if is_angel_ring(item_id) {
        Some(ANGEL_RING_GP)
    } else if item_id == "excessive_utilities:flying_squid_ring"
        || item_id == "excessive_utilities:ring_of_the_flying_squid"
    {
        Some(FLYING_SQUID_RING_GP)
    } else if item_id == "excessive_utilities:chicken_wing_ring" {
        Some(CHICKEN_WING_RING_GP)
    } else {
        None
    }
}

/// Whether `item_id` is any variant of the Angel Ring.
pub fn is_angel_ring(item_id: &str) -> bool {
    ANGEL_RING_ITEMS.contains(&item_id)
}

/// Grid Power mill kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MillKind {
    Manual,
    Solar,
    Lunar,
    Lava,
    Fire,
    Water,
    Wind,
    DragonEgg,
    Creative,
}

impl MillKind {
    pub fn from_block_id(id: &str) -> Option<Self> {
        match id {
            "excessive_utilities:manual_mill" => Some(Self::Manual),
            "excessive_utilities:solar_panel" => Some(Self::Solar),
            "excessive_utilities:lunar_panel" => Some(Self::Lunar),
            "excessive_utilities:lava_mill" => Some(Self::Lava),
            "excessive_utilities:fire_mill" => Some(Self::Fire),
            "excessive_utilities:water_mill" => Some(Self::Water),
            "excessive_utilities:wind_mill" => Some(Self::Wind),
            "excessive_utilities:dragon_egg_mill" => Some(Self::DragonEgg),
            "excessive_utilities:creative_mill" => Some(Self::Creative),
            _ => None,
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Manual => "Manual Mill",
            Self::Solar => "Solar Panel",
            Self::Lunar => "Lunar Panel",
            Self::Lava => "Lava Mill",
            Self::Fire => "Fire Mill",
            Self::Water => "Water Mill",
            Self::Wind => "Wind Mill",
            Self::DragonEgg => "Dragon Egg Mill",
            Self::Creative => "Creative Mill",
        }
    }
}

/// Environment snapshot around a mill block for pure GP calculation.
#[derive(Debug, Clone, Copy, Default)]
pub struct MillEnv {
    pub game_time: i64,
    pub day_time: i64,
    pub can_see_sky: bool,
    pub is_raining: bool,
    pub is_thundering: bool,
    pub north_empty: bool,
    pub south_empty: bool,
    pub adjacent_lava_sides: u8,
    pub fire_below: bool,
    pub adjacent_water_sides: u8,
    pub dragon_egg_above: bool,
    pub manual_crank_active: bool,
}

impl MillKind {
    /// Compute instantaneous GP output from local environment.
    pub fn compute_gp(self, env: &MillEnv) -> f64 {
        let time_of_day = env.day_time.rem_euclid(24_000);
        let is_day = time_of_day < 12_542 || time_of_day >= 23_460;
        match self {
            Self::Manual => {
                if env.manual_crank_active {
                    MANUAL_MILL_GP
                } else {
                    0.0
                }
            }
            Self::Solar => {
                if env.can_see_sky && is_day && !env.is_raining {
                    SOLAR_PANEL_GP
                } else {
                    0.0
                }
            }
            Self::Lunar => {
                if env.can_see_sky && !is_day {
                    LUNAR_PANEL_GP
                } else {
                    0.0
                }
            }
            Self::Lava => {
                if env.adjacent_lava_sides > 0 {
                    LAVA_MILL_GP
                } else {
                    0.0
                }
            }
            Self::Fire => {
                if env.fire_below {
                    FIRE_MILL_GP
                } else {
                    0.0
                }
            }
            Self::Water => f64::from(env.adjacent_water_sides.min(4)) * WATER_MILL_GP_PER_SIDE,
            Self::Wind => wind_mill_gp(
                env.game_time,
                env.is_raining,
                env.is_thundering,
                env.north_empty,
                env.south_empty,
            ),
            Self::DragonEgg => {
                if env.dragon_egg_above {
                    DRAGON_EGG_MILL_GP
                } else {
                    0.0
                }
            }
            Self::Creative => CREATIVE_MILL_GP,
        }
    }
}

/// Snapshot of a Grid Power network's capacity and usage.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct GridSnapshot {
    pub capacity: f64,
    pub usage: f64,
}

impl GridSnapshot {
    pub fn is_overloaded(self) -> bool {
        self.usage > self.capacity
    }

    /// Fraction in `[0.0, 1.0]` representing grid efficiency when overloaded.
    pub fn efficiency(self) -> f64 {
        if self.usage <= 0.0 || self.usage <= self.capacity {
            1.0
        } else if self.capacity <= 0.0 {
            0.0
        } else {
            (self.capacity / self.usage).clamp(0.0, 1.0)
        }
    }

    pub fn net_available(self) -> f64 {
        self.capacity - self.usage
    }
}

/// Result status for Grid Power group management commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridGroupStatus {
    Ok,
    SelfInvite,
    AlreadyMember,
    TargetGrouped,
    NotOwner,
    NotInGroup,
    NoInvite,
}

/// Pure-Rust Grid Power group & network registry keyed by player UUID.
#[derive(Debug, Default)]
pub struct GridNetwork {
    /// Mapping: member UUID -> group owner UUID.
    member_to_owner: BTreeMap<u128, u128>,
    /// Mapping: owner UUID -> set of member UUIDs (always includes owner when formed).
    groups: BTreeMap<u128, BTreeSet<u128>>,
    /// Pending invite: invitee UUID -> owner UUID.
    pending_invites: BTreeMap<u128, u128>,
    /// Per-source GP generation: `(dimension, pos) -> (owner_uuid, gp)`.
    sources: BTreeMap<(String, [i32; 3]), (u128, f64)>,
    /// Per-consumer GP usage: `(player_uuid, key) -> gp`.
    consumers: BTreeMap<(u128, String), f64>,
}

impl GridNetwork {
    pub fn group_owner(&self, player: u128) -> u128 {
        self.member_to_owner.get(&player).copied().unwrap_or(player)
    }

    pub fn group_members(&self, player: u128) -> Vec<u128> {
        let owner = self.group_owner(player);
        self.groups
            .get(&owner)
            .map(|s| s.iter().copied().collect())
            .unwrap_or_else(|| vec![owner])
    }

    pub fn invite(&mut self, inviter: u128, target: u128) -> GridGroupStatus {
        if inviter == target {
            return GridGroupStatus::SelfInvite;
        }
        let owner = self.group_owner(inviter);
        if owner != inviter {
            return GridGroupStatus::NotOwner;
        }
        if self.group_owner(target) == owner && self.groups.contains_key(&owner) {
            return GridGroupStatus::AlreadyMember;
        }
        if self.member_to_owner.contains_key(&target) || self.groups.contains_key(&target) {
            return GridGroupStatus::TargetGrouped;
        }
        self.pending_invites.insert(target, owner);
        GridGroupStatus::Ok
    }

    pub fn accept_invite(&mut self, player: u128) -> GridGroupStatus {
        let Some(owner) = self.pending_invites.remove(&player) else {
            return GridGroupStatus::NoInvite;
        };
        if self.member_to_owner.contains_key(&player) || self.groups.contains_key(&player) {
            return GridGroupStatus::TargetGrouped;
        }
        let members = self.groups.entry(owner).or_insert_with(|| {
            let mut s = BTreeSet::new();
            s.insert(owner);
            s
        });
        members.insert(player);
        self.member_to_owner.insert(owner, owner);
        self.member_to_owner.insert(player, owner);
        GridGroupStatus::Ok
    }

    pub fn leave_group(&mut self, player: u128) -> GridGroupStatus {
        let Some(owner) = self.member_to_owner.get(&player).copied() else {
            return GridGroupStatus::NotInGroup;
        };
        if player == owner {
            // Owner leaving dissolves the group.
            if let Some(members) = self.groups.remove(&owner) {
                for m in members {
                    self.member_to_owner.remove(&m);
                }
            }
        } else {
            self.member_to_owner.remove(&player);
            if let Some(members) = self.groups.get_mut(&owner) {
                members.remove(&player);
                if members.len() <= 1 {
                    for m in members.clone() {
                        self.member_to_owner.remove(&m);
                    }
                    self.groups.remove(&owner);
                }
            }
        }
        GridGroupStatus::Ok
    }

    pub fn set_source(&mut self, dim: &str, pos: [i32; 3], owner: u128, gp: f64) {
        self.sources
            .insert((dim.to_string(), pos), (owner, gp.max(0.0)));
    }

    pub fn remove_source(&mut self, dim: &str, pos: [i32; 3]) {
        self.sources.remove(&(dim.to_string(), pos));
    }

    pub fn set_consumer(&mut self, player: u128, key: &str, gp: f64) {
        if gp <= 0.0 {
            self.consumers.remove(&(player, key.to_string()));
        } else {
            self.consumers.insert((player, key.to_string()), gp);
        }
    }

    pub fn clear_player_consumers_with_prefix(&mut self, player: u128, prefix: &str) {
        self.consumers
            .retain(|(p, k), _| !(*p == player && k.starts_with(prefix)));
    }

    pub fn snapshot_for(&self, player: u128) -> GridSnapshot {
        let owner = self.group_owner(player);
        let mut capacity = 0.0;
        for (src_owner, gp) in self.sources.values() {
            if self.group_owner(*src_owner) == owner {
                capacity += *gp;
            }
        }
        let mut usage = 0.0;
        for ((p, _), gp) in &self.consumers {
            if self.group_owner(*p) == owner {
                usage += *gp;
            }
        }
        GridSnapshot { capacity, usage }
    }

    pub fn source_count_for(&self, player: u128) -> usize {
        let owner = self.group_owner(player);
        self.sources
            .values()
            .filter(|(src_owner, _)| self.group_owner(*src_owner) == owner)
            .count()
    }
}

/// All 17 generator types from `GeneratorType.kt` (16 non-rainbow + Rainbow).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum GeneratorType {
    Culinary,
    Disenchantment,
    Ender,
    Explosive,
    Frosty,
    Furnace,
    Halitosis,
    HeatedRedstone,
    Magmatic,
    NetherStar,
    Overclocked,
    Pink,
    Potion,
    Slimy,
    Survivalist,
    Death,
    Rainbow,
}

impl GeneratorType {
    pub const NON_RAINBOW: [Self; 16] = [
        Self::Culinary,
        Self::Disenchantment,
        Self::Ender,
        Self::Explosive,
        Self::Frosty,
        Self::Furnace,
        Self::Halitosis,
        Self::HeatedRedstone,
        Self::Magmatic,
        Self::NetherStar,
        Self::Overclocked,
        Self::Pink,
        Self::Potion,
        Self::Slimy,
        Self::Survivalist,
        Self::Death,
    ];

    pub fn from_block_id(id: &str) -> Option<Self> {
        match id {
            "excessive_utilities:culinary_generator" => Some(Self::Culinary),
            "excessive_utilities:disenchantment_generator" => Some(Self::Disenchantment),
            "excessive_utilities:ender_generator" => Some(Self::Ender),
            "excessive_utilities:explosive_generator" => Some(Self::Explosive),
            "excessive_utilities:frosty_generator" => Some(Self::Frosty),
            "excessive_utilities:furnace_generator" => Some(Self::Furnace),
            "excessive_utilities:halitosis_generator" => Some(Self::Halitosis),
            "excessive_utilities:heated_redstone_generator" => Some(Self::HeatedRedstone),
            "excessive_utilities:magmatic_generator" => Some(Self::Magmatic),
            "excessive_utilities:nether_star_generator" => Some(Self::NetherStar),
            "excessive_utilities:overclocked_generator" => Some(Self::Overclocked),
            "excessive_utilities:pink_generator" => Some(Self::Pink),
            "excessive_utilities:potion_generator" => Some(Self::Potion),
            "excessive_utilities:slimy_generator" => Some(Self::Slimy),
            "excessive_utilities:survivalist_generator" => Some(Self::Survivalist),
            "excessive_utilities:death_generator" => Some(Self::Death),
            "excessive_utilities:rainbow_generator" => Some(Self::Rainbow),
            _ => None,
        }
    }

    pub fn base_fe_per_tick(self) -> u64 {
        match self {
            Self::Survivalist => u64::from(SURVIVALIST_FE_PER_TICK),
            Self::Furnace => u64::from(FURNACE_GEN_FE_PER_TICK),
            Self::Overclocked => u64::from(OVERCLOCKED_FE_PER_BURN_TICK) * 100,
            Self::Rainbow => RAINBOW_GEN_FE_PER_TICK,
            Self::NetherStar => 4000,
            Self::Death => 120,
            Self::Halitosis => 160,
            Self::Magmatic => 40,
            Self::Ender => 40,
            Self::Explosive => 160,
            Self::Frosty => 40,
            Self::Culinary => 40,
            Self::Disenchantment => 40,
            Self::HeatedRedstone => 160,
            Self::Pink => 40,
            Self::Potion => 40,
            Self::Slimy => 40,
        }
    }
}

/// Tracks active generator types per player for Rainbow Generator synergy.
#[derive(Debug, Default)]
pub struct RainbowNetwork {
    active_by_pos: BTreeMap<(String, [i32; 3]), (u128, GeneratorType, bool)>,
}

impl RainbowNetwork {
    pub fn set_generator(
        &mut self,
        dim: &str,
        pos: [i32; 3],
        owner: u128,
        kind: GeneratorType,
        active: bool,
    ) {
        self.active_by_pos
            .insert((dim.to_string(), pos), (owner, kind, active));
    }

    pub fn remove_generator(&mut self, dim: &str, pos: [i32; 3]) {
        self.active_by_pos.remove(&(dim.to_string(), pos));
    }

    pub fn active_non_rainbow_types(&self, owner: u128) -> BTreeSet<GeneratorType> {
        self.active_by_pos
            .values()
            .filter(|(o, k, active)| *o == owner && *active && *k != GeneratorType::Rainbow)
            .map(|(_, k, _)| *k)
            .collect()
    }

    pub fn is_rainbow_active(&self, owner: u128) -> bool {
        self.active_non_rainbow_types(owner).len() == GeneratorType::NON_RAINBOW.len()
    }

    pub fn rainbow_output_fe_per_tick(&self, owner: u128) -> u64 {
        if self.is_rainbow_active(owner) {
            RAINBOW_GEN_FE_PER_TICK
        } else {
            0
        }
    }
}

/// Exact spike tier stats extracted from `ModBlocks.kt` and `SpikeBlock.kt`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpikeSpec {
    pub damage: f32,
    pub can_kill: bool,
    pub drops_xp: bool,
    pub kills_as_player: bool,
}

impl SpikeSpec {
    pub fn from_block_id(id: &str) -> Option<Self> {
        match id {
            "excessive_utilities:wooden_spike" => Some(Self {
                damage: 1.0,
                can_kill: false,
                drops_xp: false,
                kills_as_player: false,
            }),
            "excessive_utilities:stone_spike" => Some(Self {
                damage: 2.0,
                can_kill: true,
                drops_xp: false,
                kills_as_player: false,
            }),
            "excessive_utilities:iron_spike" => Some(Self {
                damage: 4.0,
                can_kill: true,
                drops_xp: false,
                kills_as_player: false,
            }),
            "excessive_utilities:golden_spike" => Some(Self {
                damage: 2.0,
                can_kill: true,
                drops_xp: true,
                kills_as_player: false,
            }),
            "excessive_utilities:diamond_spike" => Some(Self {
                damage: 8.0,
                can_kill: true,
                drops_xp: true,
                kills_as_player: true,
            }),
            "excessive_utilities:netherite_spike" => Some(Self {
                damage: 10.0,
                can_kill: true,
                drops_xp: true,
                kills_as_player: true,
            }),
            "excessive_utilities:creative_spike" => Some(Self {
                damage: f32::MAX,
                can_kill: true,
                drops_xp: true,
                kills_as_player: true,
            }),
            _ => None,
        }
    }

    /// Returns `(actual_damage_to_apply, would_kill)`.
    /// Wooden spikes never reduce health below 1.0.
    pub fn compute_damage(self, current_health: f32) -> (f32, bool) {
        if current_health <= 0.0 {
            return (0.0, false);
        }
        if !self.can_kill {
            let max_dmg = (current_health - 1.0).max(0.0);
            let dmg = self.damage.min(max_dmg);
            (dmg, false)
        } else {
            let lethal = self.damage >= current_health;
            (self.damage, lethal)
        }
    }
}

/// Fluid drum capacities in millibuckets (exact `ServerConfig.kt` values).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrumTier {
    Stone,
    Iron,
    ReinforcedLarge,
    DemonicallyGargantuan,
    Bedrockium,
    Creative,
}

impl DrumTier {
    pub fn from_block_id(id: &str) -> Option<Self> {
        match id {
            "excessive_utilities:stone_drum" => Some(Self::Stone),
            "excessive_utilities:iron_drum" => Some(Self::Iron),
            "excessive_utilities:reinforced_large_drum" => Some(Self::ReinforcedLarge),
            "excessive_utilities:demonically_gargantuan_drum" => Some(Self::DemonicallyGargantuan),
            "excessive_utilities:bedrockium_drum" => Some(Self::Bedrockium),
            "excessive_utilities:creative_drum" => Some(Self::Creative),
            _ => None,
        }
    }

    pub fn capacity_mb(self) -> u64 {
        match self {
            Self::Stone => STONE_DRUM_MB,
            Self::Iron => IRON_DRUM_MB,
            Self::ReinforcedLarge => REINFORCED_LARGE_DRUM_MB,
            Self::DemonicallyGargantuan => DEMON_DRUM_MB,
            Self::Bedrockium => BEDROCKIUM_DRUM_MB,
            Self::Creative => u64::MAX,
        }
    }
}

/// Spawn / sound suppressor blocks with exact `ServerConfig.kt` radii.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SuppressorKind {
    Chandelier,
    MagnumTorch,
    SoundMuffler,
}

impl SuppressorKind {
    pub fn from_block_id(id: &str) -> Option<Self> {
        match id {
            "excessive_utilities:chandelier" => Some(Self::Chandelier),
            "excessive_utilities:magnum_torch" => Some(Self::MagnumTorch),
            "excessive_utilities:sound_muffler" => Some(Self::SoundMuffler),
            _ => None,
        }
    }

    pub fn radius(self) -> f64 {
        match self {
            Self::Chandelier => f64::from(CHANDELIER_RADIUS),
            Self::MagnumTorch => f64::from(MAGNUM_TORCH_RADIUS),
            Self::SoundMuffler => SOUND_MUFFLER_RADIUS,
        }
    }

    pub fn suppresses_hostile_spawns(self) -> bool {
        matches!(self, Self::Chandelier | Self::MagnumTorch)
    }

    pub fn covers(self, origin: [i32; 3], target: [i32; 3]) -> bool {
        let dx = f64::from(target[0] - origin[0]);
        let dy = f64::from(target[1] - origin[1]);
        let dz = f64::from(target[2] - origin[2]);
        let r = self.radius();
        dx * dx + dy * dy + dz * dz <= r * r
    }
}

/// Pure-Rust tracker for placed Chandeliers, Magnum Torches, and Sound Mufflers.
#[derive(Debug, Default)]
pub struct SuppressorRegistry {
    entries: BTreeMap<(String, [i32; 3]), SuppressorKind>,
}

impl SuppressorRegistry {
    pub fn insert(&mut self, dim: &str, pos: [i32; 3], kind: SuppressorKind) {
        self.entries.insert((dim.to_string(), pos), kind);
    }

    pub fn remove(&mut self, dim: &str, pos: [i32; 3]) {
        self.entries.remove(&(dim.to_string(), pos));
    }

    pub fn is_spawn_blocked(&self, dim: &str, pos: [i32; 3]) -> bool {
        self.entries.iter().any(|((d, origin), kind)| {
            d == dim && kind.suppresses_hostile_spawns() && kind.covers(*origin, pos)
        })
    }

    pub fn is_sound_muffled(&self, dim: &str, pos: [i32; 3]) -> bool {
        self.entries.iter().any(|((d, origin), kind)| {
            d == dim && *kind == SuppressorKind::SoundMuffler && kind.covers(*origin, pos)
        })
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Whether an entity type id is considered a hostile mob suppressed by Chandelier/Magnum Torch.
pub fn is_hostile_mob_id(kind: &str) -> bool {
    matches!(
        kind,
        "minecraft:zombie"
            | "minecraft:zombie_villager"
            | "minecraft:husk"
            | "minecraft:drowned"
            | "minecraft:skeleton"
            | "minecraft:stray"
            | "minecraft:bogged"
            | "minecraft:creeper"
            | "minecraft:spider"
            | "minecraft:cave_spider"
            | "minecraft:enderman"
            | "minecraft:witch"
            | "minecraft:slime"
            | "minecraft:phantom"
            | "minecraft:pillager"
            | "minecraft:vindicator"
            | "minecraft:evoker"
            | "minecraft:ravager"
            | "minecraft:blaze"
            | "minecraft:ghast"
            | "minecraft:magma_cube"
            | "minecraft:wither_skeleton"
            | "minecraft:piglin_brute"
            | "minecraft:hoglin"
            | "minecraft:zoglin"
            | "minecraft:silverfish"
            | "minecraft:endermite"
            | "minecraft:warden"
            | "minecraft:breeze"
            | "minecraft:guardian"
            | "minecraft:elder_guardian"
    )
}

/// Unstable Ingot countdown state machine (`MAX_COUNTDOWN = 200` ticks).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnstableCountdown {
    pub ticks_left: i32,
}

impl Default for UnstableCountdown {
    fn default() -> Self {
        Self {
            ticks_left: UNSTABLE_MAX_COUNTDOWN,
        }
    }
}

impl UnstableCountdown {
    pub fn new(ticks_left: i32) -> Self {
        Self {
            ticks_left: ticks_left.clamp(0, UNSTABLE_MAX_COUNTDOWN),
        }
    }

    /// Advance one tick; returns `true` if the ingot explodes this tick.
    pub fn tick(&mut self) -> bool {
        if self.ticks_left <= 0 {
            return true;
        }
        self.ticks_left -= 1;
        self.ticks_left == 0
    }

    pub fn remaining_seconds(&self) -> f32 {
        self.ticks_left.max(0) as f32 / 20.0
    }
}

/// Redstone Clock state machine (1 pulse every 20 ticks when enabled and unpowered).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RedstoneClock {
    pub enabled: bool,
    pub powered: bool,
    pub ticks: u64,
}

impl Default for RedstoneClock {
    fn default() -> Self {
        Self {
            enabled: true,
            powered: false,
            ticks: 0,
        }
    }
}

impl RedstoneClock {
    pub fn toggle(&mut self) -> bool {
        self.enabled = !self.enabled;
        if !self.enabled {
            self.powered = false;
        }
        self.enabled
    }

    /// Advance one server tick. Returns `(output_signal, signal_changed)`.
    pub fn tick(&mut self, externally_powered: bool) -> (i32, bool) {
        let prev = self.powered;
        if !self.enabled || externally_powered {
            self.powered = false;
            return (0, prev != self.powered);
        }
        let phase = self.ticks % REDSTONE_CLOCK_PERIOD;
        self.powered = phase == 0;
        self.ticks = self.ticks.wrapping_add(1);
        let signal = if self.powered { 15 } else { 0 };
        (signal, prev != self.powered)
    }

    pub fn signal(&self) -> i32 {
        if self.enabled && self.powered { 15 } else { 0 }
    }
}

/// Charge/recharge state machine for Chicken Wing Ring and Ring of the Flying Squid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RingCharge {
    pub duration_ticks: u32,
    pub recharge_ticks: u32,
    pub remaining: u32,
}

impl RingCharge {
    pub fn chicken_wing() -> Self {
        Self {
            duration_ticks: CHICKEN_WING_DURATION_TICKS,
            recharge_ticks: CHICKEN_WING_RECHARGE_TICKS,
            remaining: CHICKEN_WING_DURATION_TICKS,
        }
    }

    pub fn flying_squid() -> Self {
        Self {
            duration_ticks: FLYING_SQUID_DURATION_TICKS,
            recharge_ticks: FLYING_SQUID_RECHARGE_TICKS,
            remaining: FLYING_SQUID_DURATION_TICKS,
        }
    }

    pub fn tick(&mut self, using: bool) -> bool {
        if using && self.remaining > 0 {
            self.remaining -= 1;
            true
        } else {
            let regen_per_tick = (self.duration_ticks / self.recharge_ticks).max(1);
            self.remaining = (self.remaining + regen_per_tick).min(self.duration_ticks);
            false
        }
    }
}

/// Ender Quarry upgrade multipliers matching exact `ServerConfig.kt` values.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EnderQuarryUpgrades {
    pub speed_tier: u8,
    pub fortune_tier: u8,
    pub silk_touch: bool,
    pub world_hole: bool,
}

impl EnderQuarryUpgrades {
    pub fn speed_multiplier(self) -> f64 {
        match self.speed_tier {
            1 => 1.5,
            2 => 2.0,
            3.. => 3.0,
            _ => 1.0,
        }
    }

    pub fn speed_cost_multiplier(self) -> f64 {
        match self.speed_tier {
            1 => 1.0,
            2 => 1.5,
            3.. => 2.0,
            _ => 1.0,
        }
    }

    pub fn fortune_cost_multiplier(self) -> f64 {
        match self.fortune_tier {
            1 => 5.0,
            2 => 20.0,
            3.. => 80.0,
            _ => 1.0,
        }
    }

    pub fn blocks_per_tick(self) -> f64 {
        ENDER_QUARRY_BLOCKS_PER_TICK * self.speed_multiplier()
    }

    pub fn fe_per_block(self) -> f64 {
        let mut mult = self.speed_cost_multiplier() * self.fortune_cost_multiplier();
        if self.silk_touch {
            mult *= 1.5;
        }
        ENDER_QUARRY_FE_PER_BLOCK * mult
    }
}

/// Tracks Soul Fragment surplus/debt per player (`2.0` health per fragment).
#[derive(Debug, Default)]
pub struct SoulRegistry {
    balance: BTreeMap<u128, i32>,
}

impl SoulRegistry {
    pub fn add_fragment(&mut self, player: u128, delta: i32) -> i32 {
        let entry = self.balance.entry(player).or_insert(0);
        *entry = (*entry + delta).clamp(-20, 20);
        *entry
    }

    pub fn balance(&self, player: u128) -> i32 {
        self.balance.get(&player).copied().unwrap_or(0)
    }

    pub fn health_delta(&self, player: u128) -> f64 {
        f64::from(self.balance(player)) * HEALTH_PER_SOUL_FRAGMENT
    }

    /// Upstream `REMOVE_NEGATIVE` death policy: keep surplus, reset debt to 0.
    pub fn on_death_remove_negative(&mut self, player: u128) {
        if let Some(v) = self.balance.get_mut(&player)
            && *v < 0
        {
            *v = 0;
        }
    }
}

/// Simple machine processing state scaled by Grid Power efficiency.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MachineJob {
    pub progress: f64,
    pub total_ticks: f64,
}

impl MachineJob {
    pub fn new(total_ticks: f64) -> Self {
        Self {
            progress: 0.0,
            total_ticks: total_ticks.max(1.0),
        }
    }

    /// Advance one tick at `gp_efficiency` in `[0.0, 1.0]`. Returns `true` when complete.
    pub fn tick(&mut self, gp_efficiency: f64) -> bool {
        if gp_efficiency <= 0.0 {
            return false;
        }
        self.progress += gp_efficiency.clamp(0.0, 1.0);
        if self.progress >= self.total_ticks {
            self.progress = 0.0;
            true
        } else {
            false
        }
    }
}

/// Parsed `/excessive-utilities ...` command action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandAction {
    Info,
    GridStatus,
    GridInvite(String),
    GridAccept,
    GridLeave,
    SetCursed(Option<bool>),
    Unknown,
}

/// Parse subcommand arguments after `/excessive-utilities`.
pub fn parse_command(args: &[&str]) -> CommandAction {
    match args {
        [] | ["info"] => CommandAction::Info,
        ["grid"] | ["grid", "info"] => CommandAction::GridStatus,
        ["grid", "invite", target] => CommandAction::GridInvite((*target).to_string()),
        ["grid", "accept"] => CommandAction::GridAccept,
        ["grid", "leave"] => CommandAction::GridLeave,
        ["set-cursed"] => CommandAction::SetCursed(None),
        ["set-cursed", "true"] => CommandAction::SetCursed(Some(true)),
        ["set-cursed", "false"] => CommandAction::SetCursed(Some(false)),
        _ => CommandAction::Unknown,
    }
}
