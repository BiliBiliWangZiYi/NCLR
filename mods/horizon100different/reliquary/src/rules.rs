//! Pure domain rules for Reliquary Reincarnations (`reliquary`).
//!
//! ZERO Horizon types live here so every rule, table, and state machine can be
//! unit-tested standalone in `tests/logic/`.

pub const MOD_ID: &str = "reliquary";
pub const MOD_VERSION: &str = "0.1.0-alpha.1";

/// Exact default constants from Reliquary Reincarnations 2.0.81 `Config`.
pub mod config {
    // Altar of Light
    pub const ALTAR_REDSTONE_COST: u32 = 3;
    pub const ALTAR_BASE_TIME_MINUTES: u32 = 20;
    pub const ALTAR_MAX_VARIANCE_MINUTES: u32 = 5;
    pub const ALTAR_BASE_TICKS: u32 = ALTAR_BASE_TIME_MINUTES * 60 * 20; // 24_000
    pub const ALTAR_MAX_VARIANCE_TICKS: u32 = ALTAR_MAX_VARIANCE_MINUTES * 60 * 20; // 6_000
    pub const ALTAR_ACTIVE_LIGHT: u8 = 15; // Config says 16, clamped to MC block light max 15

    // Lilypad of Fertility
    pub const LILYPAD_INTERVAL_SECONDS: u32 = 10;
    pub const LILYPAD_INTERVAL_TICKS: u32 = LILYPAD_INTERVAL_SECONDS * 20; // 200
    pub const LILYPAD_TILE_RANGE: i32 = 4;
    pub const LILYPAD_FULL_POTENCY_RANGE: i32 = 1;

    // Interdiction Torch
    pub const INTERDICTION_PUSH_RADIUS: f64 = 5.0;

    // Alkahestry Tome
    pub const TOME_CHARGE_LIMIT: u32 = 1000;

    // Angelheart Vial
    pub const ANGELHEART_HEAL_PERCENT: f32 = 0.25;

    // Angelic Feather
    pub const ANGELIC_FEATHER_HUNGER_COST_PERCENT: f32 = 0.50;
    pub const ANGELIC_FEATHER_LEAPING_POTENCY: u32 = 1;

    // Fortune Coin
    pub const FORTUNE_COIN_PULL_DISTANCE: f64 = 5.0;
    pub const FORTUNE_COIN_LONG_PULL_DISTANCE: f64 = 15.0;

    // Mob Charm
    pub const MOB_CHARM_DURABILITY: u32 = 80;
    pub const MOB_CHARM_DAMAGE_PER_KILL: u32 = 1;
    pub const MOB_CHARM_DROP_REPAIR: u32 = 20;
    pub const MOB_CHARM_PEDESTAL_RANGE: f64 = 21.0;

    // Handgun
    pub const HANDGUN_MAGAZINE_CAPACITY: u8 = 8;
    pub const HANDGUN_MAX_SKILL_LEVEL: u32 = 20;
    pub const HANDGUN_BASE_COOLDOWN_TICKS: u32 = 12;
    pub const HANDGUN_MIN_COOLDOWN_TICKS: u32 = 4;
    pub const HANDGUN_BASE_RELOAD_TICKS: u32 = 40;
    pub const HANDGUN_MIN_RELOAD_TICKS: u32 = 16;

    // Ender Staff
    pub const ENDER_STAFF_PEARL_LIMIT: u32 = 250;
    pub const ENDER_STAFF_CAST_COST: u32 = 1;
    pub const ENDER_STAFF_NODE_WARP_COST: u32 = 1;
    pub const ENDER_STAFF_PEARL_WORTH: u32 = 1;

    // Hero Medallion
    pub const HERO_MEDALLION_REPAIR_COOLDOWN: u32 = 20;
    pub const HERO_MEDALLION_PEDESTAL_RANGE: f64 = 5.0;
    pub const HERO_MEDALLION_REPAIR_STEP_XP: u32 = 5;

    // Twilight Cloak
    pub const TWILIGHT_CLOAK_MAX_LIGHT_LEVEL: u8 = 4;

    // Rending Gale
    pub const RENDING_GALE_CHARGE_LIMIT: u32 = 300;
    pub const RENDING_GALE_FLIGHT_COST: u32 = 1;
    pub const RENDING_GALE_BOLT_COST: u32 = 100;
    pub const RENDING_GALE_FEATHER_WORTH: u32 = 100;

    // Sojourner Staff
    pub const SOJOURNER_TORCH_LIMIT: u32 = 1500;
}

/// All 16 Minecraft dye colors used for Reliquary pedestals.
pub const DYE_COLORS: [&str; 16] = [
    "white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray",
    "light_gray", "cyan", "purple", "blue", "brown", "green", "red", "black",
];

/// Validate a namespaced or path identifier used by Reliquary rules.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':')
        })
}

/// Normalize an item ID to always have a namespace (defaults to `minecraft:` if bare).
pub fn normalize_item_id(id: &str) -> String {
    if id.contains(':') {
        id.to_ascii_lowercase()
    } else {
        format!("minecraft:{}", id.to_ascii_lowercase())
    }
}

/// Return `true` if `entity_kind` is considered undead (for Mercy Cross, Exorcism Shot, Glowing Water).
pub fn is_undead(entity_kind: &str) -> bool {
    matches!(
        entity_kind,
        "minecraft:zombie"
            | "minecraft:zombie_villager"
            | "minecraft:husk"
            | "minecraft:drowned"
            | "minecraft:skeleton"
            | "minecraft:stray"
            | "minecraft:bogged"
            | "minecraft:wither_skeleton"
            | "minecraft:wither"
            | "minecraft:zombified_piglin"
            | "minecraft:zoglin"
            | "minecraft:phantom"
            | "minecraft:skeleton_horse"
            | "minecraft:zombie_horse"
    )
}

/// Return `true` if `damage_type` is fire/lava/magma related.
pub fn is_fire_damage(damage_type: &str) -> bool {
    matches!(
        damage_type,
        "minecraft:in_fire"
            | "minecraft:on_fire"
            | "minecraft:lava"
            | "minecraft:hot_floor"
            | "minecraft:fireball"
            | "minecraft:unattributed_fireball"
    )
}

/// Return `true` if `damage_type` is a fire projectile (for Salamander's Eye).
pub fn is_fire_projectile(damage_type: &str) -> bool {
    matches!(
        damage_type,
        "minecraft:fireball" | "minecraft:unattributed_fireball"
    )
}

/// Return `true` if `damage_type` is drowning (for Kraken Shell & Phoenix Down).
pub fn is_drowning_damage(damage_type: &str) -> bool {
    damage_type == "minecraft:drown"
}

/// Return `true` if `damage_type` is wither damage (for Witherless Rose).
pub fn is_wither_damage(damage_type: &str) -> bool {
    damage_type == "minecraft:wither" || damage_type == "minecraft:wither_skull"
}

/// Return `true` if `damage_type` is fall damage.
pub fn is_fall_damage(damage_type: &str) -> bool {
    damage_type == "minecraft:fall"
}

// ============================================================================
// Alkahestry Tome (charging, crafting, draining)
// ============================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AlkahestryCraftingRecipe {
    pub item_id: &'static str,
    pub charge_cost: u32,
    pub result_count: u32,
}

/// Exact Alkahestry Tome charging values from `data/reliquary/recipe/alkahestry/charging/`.
pub fn alkahestry_charge_value(item_id: &str) -> Option<u32> {
    match item_id {
        "minecraft:redstone" => Some(1),
        "minecraft:glowstone_dust" => Some(1),
        "minecraft:glowstone" => Some(4),
        "minecraft:redstone_block" => Some(9),
        _ => None,
    }
}

/// Exact Alkahestry Tome crafting recipes from `data/reliquary/recipe/alkahestry/crafting/`.
pub const ALKAHESTRY_RECIPES: &[AlkahestryCraftingRecipe] = &[
    AlkahestryCraftingRecipe { item_id: "minecraft:charcoal", charge_cost: 4, result_count: 5 },
    AlkahestryCraftingRecipe { item_id: "minecraft:clay", charge_cost: 4, result_count: 3 },
    AlkahestryCraftingRecipe { item_id: "minecraft:copper_ingot", charge_cost: 8, result_count: 5 },
    AlkahestryCraftingRecipe { item_id: "minecraft:diamond", charge_cost: 64, result_count: 2 },
    AlkahestryCraftingRecipe { item_id: "minecraft:dirt", charge_cost: 4, result_count: 33 },
    AlkahestryCraftingRecipe { item_id: "minecraft:emerald", charge_cost: 32, result_count: 2 },
    AlkahestryCraftingRecipe { item_id: "minecraft:end_stone", charge_cost: 8, result_count: 17 },
    AlkahestryCraftingRecipe { item_id: "minecraft:flint", charge_cost: 8, result_count: 9 },
    AlkahestryCraftingRecipe { item_id: "minecraft:gold_ingot", charge_cost: 32, result_count: 2 },
    AlkahestryCraftingRecipe { item_id: "minecraft:gravel", charge_cost: 4, result_count: 17 },
    AlkahestryCraftingRecipe { item_id: "minecraft:gunpowder", charge_cost: 8, result_count: 3 },
    AlkahestryCraftingRecipe { item_id: "minecraft:iron_ingot", charge_cost: 32, result_count: 2 },
    AlkahestryCraftingRecipe { item_id: "minecraft:lapis_lazuli", charge_cost: 4, result_count: 2 },
    AlkahestryCraftingRecipe { item_id: "minecraft:nether_star", charge_cost: 256, result_count: 2 },
    AlkahestryCraftingRecipe { item_id: "minecraft:netherrack", charge_cost: 4, result_count: 9 },
    AlkahestryCraftingRecipe { item_id: "minecraft:obsidian", charge_cost: 8, result_count: 5 },
    AlkahestryCraftingRecipe { item_id: "minecraft:sand", charge_cost: 4, result_count: 33 },
    AlkahestryCraftingRecipe { item_id: "minecraft:sandstone", charge_cost: 4, result_count: 9 },
    AlkahestryCraftingRecipe { item_id: "minecraft:soul_sand", charge_cost: 8, result_count: 9 },
];

pub fn find_alkahestry_recipe(item_id: &str) -> Option<AlkahestryCraftingRecipe> {
    let norm = normalize_item_id(item_id);
    ALKAHESTRY_RECIPES.iter().copied().find(|r| r.item_id == norm)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlkahestryTomeState {
    pub charge: u32,
}

impl Default for AlkahestryTomeState {
    fn default() -> Self {
        Self { charge: 0 }
    }
}

impl AlkahestryTomeState {
    /// Add charge up to `TOME_CHARGE_LIMIT`, returning the amount actually added.
    pub fn add_charge(&mut self, amount: u32) -> u32 {
        let space = config::TOME_CHARGE_LIMIT.saturating_sub(self.charge);
        let added = amount.min(space);
        self.charge += added;
        added
    }

    /// Charge using a known charging item (redstone/glowstone), returning added charge.
    pub fn charge_with_item(&mut self, item_id: &str, count: u32) -> Option<u32> {
        let per = alkahestry_charge_value(item_id)?;
        let total = per.saturating_mul(count);
        Some(self.add_charge(total))
    }

    /// Execute an Alkahestry crafting recipe if enough charge exists.
    /// Returns the total crafted result count (including the input catalyst).
    pub fn craft(&mut self, item_id: &str) -> Result<AlkahestryCraftingRecipe, &'static str> {
        let recipe = find_alkahestry_recipe(item_id).ok_or("unknown alkahestry recipe")?;
        if self.charge < recipe.charge_cost {
            return Err("insufficient tome charge");
        }
        self.charge -= recipe.charge_cost;
        Ok(recipe)
    }

    /// Drain 1 charge for 1 redstone (Reliquary's `alkahestry_drain` recipe).
    pub fn drain_redstone(&mut self, amount: u32) -> u32 {
        let drained = amount.min(self.charge);
        self.charge -= drained;
        drained
    }
}

// ============================================================================
// Infernal Tear XP table (exact values from Reliquary 2.0.81)
// ============================================================================

/// Returns the XP granted when consuming 1 of `item_id` with an Infernal Tear.
pub fn infernal_tear_xp(item_id: &str) -> Option<u32> {
    let norm = normalize_item_id(item_id);
    match norm.as_str() {
        "minecraft:nether_star" => Some(192),
        "minecraft:netherite_scrap" => Some(96),
        "minecraft:diamond" => Some(32),
        "minecraft:emerald" => Some(16),
        "minecraft:wither_skeleton_skull" => Some(16),
        "minecraft:shulker_shell" => Some(10),
        "minecraft:ghast_tear" => Some(8),
        "minecraft:gold_ingot" | "minecraft:iron_ingot" => Some(6),
        "minecraft:copper_ingot" | "minecraft:quartz" => Some(5),
        "minecraft:blaze_rod"
        | "minecraft:clay"
        | "minecraft:gunpowder"
        | "minecraft:lapis_lazuli"
        | "minecraft:obsidian"
        | "minecraft:prismarine_crystals" => Some(4),
        "minecraft:honeycomb" | "minecraft:magma_cream" | "minecraft:phantom_membrane" => Some(3),
        "minecraft:charcoal"
        | "minecraft:chorus_fruit"
        | "minecraft:ender_pearl"
        | "minecraft:flint"
        | "minecraft:soul_sand" => Some(2),
        "minecraft:end_stone"
        | "minecraft:gravel"
        | "minecraft:netherrack"
        | "minecraft:prismarine_shard"
        | "minecraft:sandstone"
        | "minecraft:slime_ball"
        | "minecraft:spider_eye" => Some(1),
        _ => None,
    }
}

// ============================================================================
// Altar of Light (`alkahestry_altar`) state machine
// ============================================================================

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AltarState {
    pub dimension: String,
    pub pos: [i32; 3],
    pub redstone_inserted: u32,
    pub active: bool,
    pub ticks_remaining: u32,
    pub total_ticks: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AltarTickResult {
    Idle,
    CountingDown { ticks_remaining: u32 },
    Completed,
}

impl AltarState {
    pub fn new(dimension: impl Into<String>, pos: [i32; 3]) -> Self {
        Self {
            dimension: dimension.into(),
            pos,
            redstone_inserted: 0,
            active: false,
            ticks_remaining: 0,
            total_ticks: 0,
        }
    }

    /// Insert 1 redstone into the altar. Activates when reaching `ALTAR_REDSTONE_COST` (3).
    /// `variance_seed` picks a deterministic variance in `0..=ALTAR_MAX_VARIANCE_TICKS`.
    pub fn insert_redstone(&mut self, variance_seed: u64) -> bool {
        if self.active {
            return false;
        }
        self.redstone_inserted += 1;
        if self.redstone_inserted >= config::ALTAR_REDSTONE_COST {
            let variance = (variance_seed % (u64::from(config::ALTAR_MAX_VARIANCE_TICKS) + 1)) as u32;
            let duration = config::ALTAR_BASE_TICKS + variance;
            self.active = true;
            self.redstone_inserted = 0;
            self.total_ticks = duration;
            self.ticks_remaining = duration;
            true
        } else {
            false
        }
    }

    /// Advance the altar by `ticks`. Returns `Completed` when it finishes creating glowstone.
    pub fn tick(&mut self, ticks: u32) -> AltarTickResult {
        if !self.active {
            return AltarTickResult::Idle;
        }
        if ticks >= self.ticks_remaining {
            self.active = false;
            self.ticks_remaining = 0;
            self.total_ticks = 0;
            AltarTickResult::Completed
        } else {
            self.ticks_remaining -= ticks;
            AltarTickResult::CountingDown { ticks_remaining: self.ticks_remaining }
        }
    }

    /// Progress percentage in `0..=100`.
    pub fn progress_pct(&self) -> u32 {
        if !self.active || self.total_ticks == 0 {
            return 0;
        }
        let elapsed = self.total_ticks.saturating_sub(self.ticks_remaining);
        (elapsed.saturating_mul(100)) / self.total_ticks
    }
}

// ============================================================================
// Lilypad of Fertility growth rules
// ============================================================================

/// Returns how many extra growth ticks a crop at horizontal Chebyshev distance `dist`
/// receives from a Lilypad of Fertility pulse (0 if out of range).
pub fn lilypad_growth_potency(dx: i32, dz: i32) -> u32 {
    let dist = dx.abs().max(dz.abs());
    if dist == 0 || dist > config::LILYPAD_TILE_RANGE {
        return 0;
    }
    if dist <= config::LILYPAD_FULL_POTENCY_RANGE {
        3
    } else if dist <= 2 {
        2
    } else {
        1
    }
}

// ============================================================================
// Interdiction Torch & Fortune Coin vector math
// ============================================================================

/// Compute horizontal repulsion velocity for an entity near an Interdiction Torch.
/// Returns `None` if outside `INTERDICTION_PUSH_RADIUS` or right on the center.
pub fn interdiction_push_vector(torch_pos: [f64; 3], entity_pos: [f64; 3]) -> Option<[f64; 3]> {
    let dx = entity_pos[0] - torch_pos[0];
    let dy = entity_pos[1] - torch_pos[1];
    let dz = entity_pos[2] - torch_pos[2];
    let dist_sq = dx * dx + dy * dy + dz * dz;
    let r = config::INTERDICTION_PUSH_RADIUS;
    if dist_sq <= 1e-6 || dist_sq > r * r {
        return None;
    }
    let dist = dist_sq.sqrt();
    let strength = ((r - dist) / r).clamp(0.1, 1.0) * 0.45;
    Some([dx / dist * strength, (dy / dist * strength * 0.35).max(0.04), dz / dist * strength])
}

/// Compute pull velocity for a dropped item/XP orb toward a player with an active Fortune Coin.
pub fn fortune_coin_pull_vector(
    player_pos: [f64; 3],
    target_pos: [f64; 3],
    long_range: bool,
) -> Option<[f64; 3]> {
    let max_r = if long_range {
        config::FORTUNE_COIN_LONG_PULL_DISTANCE
    } else {
        config::FORTUNE_COIN_PULL_DISTANCE
    };
    let dx = player_pos[0] - target_pos[0];
    let dy = (player_pos[1] + 0.5) - target_pos[1];
    let dz = player_pos[2] - target_pos[2];
    let dist_sq = dx * dx + dy * dy + dz * dz;
    if dist_sq <= 0.25 || dist_sq > max_r * max_r {
        return None;
    }
    let dist = dist_sq.sqrt();
    let speed = 0.5;
    Some([dx / dist * speed, dy / dist * speed, dz / dist * speed])
}

// ============================================================================
// Handgun & Magazines
// ============================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BulletType {
    Neutral,
    Sand,
    Storm,
    Blaze,
    Ender,
    Concussive,
    Buster,
    Seeker,
    Exorcism,
    Potion,
}

impl BulletType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Neutral => "neutral",
            Self::Sand => "sand",
            Self::Storm => "storm",
            Self::Blaze => "blaze",
            Self::Ender => "ender",
            Self::Concussive => "concussive",
            Self::Buster => "buster",
            Self::Seeker => "seeker",
            Self::Exorcism => "exorcism",
            Self::Potion => "potion",
        }
    }

    pub fn from_magazine_item(item_id: &str) -> Option<Self> {
        let path = item_id.strip_prefix("reliquary:").unwrap_or(item_id);
        match path {
            "neutral_magazine" => Some(Self::Neutral),
            "sand_magazine" => Some(Self::Sand),
            "storm_magazine" => Some(Self::Storm),
            "blaze_magazine" => Some(Self::Blaze),
            "ender_magazine" => Some(Self::Ender),
            "concussive_magazine" => Some(Self::Concussive),
            "buster_magazine" => Some(Self::Buster),
            "seeker_magazine" => Some(Self::Seeker),
            "exorcism_magazine" => Some(Self::Exorcism),
            "potion_magazine" => Some(Self::Potion),
            _ => None,
        }
    }

    /// Base damage of this shot type before conditional bonuses.
    pub fn base_damage(self) -> f32 {
        match self {
            Self::Neutral => 8.0,
            Self::Sand => 6.0,
            Self::Storm => 8.0,
            Self::Blaze => 8.0,
            Self::Ender => 10.0,
            Self::Concussive => 6.0,
            Self::Buster => 12.0,
            Self::Seeker => 8.0,
            Self::Exorcism => 8.0,
            Self::Potion => 2.0,
        }
    }

    /// Damage against a specific mob kind (Exorcism deals 2.5x to undead).
    pub fn damage_against(self, entity_kind: &str) -> f32 {
        match self {
            Self::Exorcism if is_undead(entity_kind) => 20.0,
            _ => self.base_damage(),
        }
    }
}

/// Handgun firing cooldown scaled linearly from player level 0..=`HANDGUN_MAX_SKILL_LEVEL`.
pub fn handgun_cooldown_ticks(player_level: u32) -> u32 {
    let lvl = player_level.min(config::HANDGUN_MAX_SKILL_LEVEL);
    let span = config::HANDGUN_BASE_COOLDOWN_TICKS - config::HANDGUN_MIN_COOLDOWN_TICKS;
    config::HANDGUN_BASE_COOLDOWN_TICKS - (span * lvl) / config::HANDGUN_MAX_SKILL_LEVEL
}

/// Handgun reload time scaled linearly from player level 0..=`HANDGUN_MAX_SKILL_LEVEL`.
pub fn handgun_reload_ticks(player_level: u32) -> u32 {
    let lvl = player_level.min(config::HANDGUN_MAX_SKILL_LEVEL);
    let span = config::HANDGUN_BASE_RELOAD_TICKS - config::HANDGUN_MIN_RELOAD_TICKS;
    config::HANDGUN_BASE_RELOAD_TICKS - (span * lvl) / config::HANDGUN_MAX_SKILL_LEVEL
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandgunState {
    pub loaded_bullet: Option<BulletType>,
    pub rounds: u8,
    pub cooldown_ticks: u32,
}

impl Default for HandgunState {
    fn default() -> Self {
        Self { loaded_bullet: None, rounds: 0, cooldown_ticks: 0 }
    }
}

impl HandgunState {
    pub fn load_magazine(&mut self, bullet: BulletType, player_level: u32) {
        self.loaded_bullet = Some(bullet);
        self.rounds = config::HANDGUN_MAGAZINE_CAPACITY;
        self.cooldown_ticks = handgun_reload_ticks(player_level);
    }

    pub fn try_fire(&mut self, player_level: u32) -> Option<BulletType> {
        if self.cooldown_ticks > 0 || self.rounds == 0 {
            return None;
        }
        let bullet = self.loaded_bullet?;
        self.rounds -= 1;
        if self.rounds == 0 {
            self.loaded_bullet = None;
        }
        self.cooldown_ticks = handgun_cooldown_ticks(player_level);
        Some(bullet)
    }

    pub fn tick(&mut self) {
        self.cooldown_ticks = self.cooldown_ticks.saturating_sub(1);
    }
}

// ============================================================================
// Melee weapons: Mercy Cross & Magicbane
// ============================================================================

/// Mercy Cross deals double damage against undead mobs.
pub fn mercy_cross_damage_multiplier(target_kind: &str) -> f32 {
    if is_undead(target_kind) { 2.0 } else { 1.0 }
}

/// Magicbane bonus damage from total enchantment levels on the weapon (`+2` per level).
pub fn magicbane_bonus_damage(total_enchantment_levels: u32) -> f32 {
    (total_enchantment_levels as f32) * 2.0
}

// ============================================================================
// Mob Charms (all 14 vanilla definitions from `MobCharmDefinition.java`)
// ============================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MobCharmSpec {
    pub charm_id: &'static str,
    pub entity_kinds: &'static [&'static str],
    pub repair_item: &'static str,
}

pub const MOB_CHARMS: &[MobCharmSpec] = &[
    MobCharmSpec { charm_id: "zombie", entity_kinds: &["minecraft:zombie", "minecraft:husk", "minecraft:drowned", "minecraft:zombie_villager"], repair_item: "reliquary:zombie_heart" },
    MobCharmSpec { charm_id: "skeleton", entity_kinds: &["minecraft:skeleton", "minecraft:stray", "minecraft:bogged"], repair_item: "reliquary:rib_bone" },
    MobCharmSpec { charm_id: "wither_skeleton", entity_kinds: &["minecraft:wither_skeleton"], repair_item: "reliquary:withered_rib" },
    MobCharmSpec { charm_id: "creeper", entity_kinds: &["minecraft:creeper"], repair_item: "reliquary:catalyzing_gland" },
    MobCharmSpec { charm_id: "witch", entity_kinds: &["minecraft:witch"], repair_item: "minecraft:glowstone_dust" },
    MobCharmSpec { charm_id: "zombified_piglin", entity_kinds: &["minecraft:zombified_piglin"], repair_item: "reliquary:zombie_heart" },
    MobCharmSpec { charm_id: "cave_spider", entity_kinds: &["minecraft:cave_spider"], repair_item: "reliquary:chelicerae" },
    MobCharmSpec { charm_id: "spider", entity_kinds: &["minecraft:spider"], repair_item: "reliquary:chelicerae" },
    MobCharmSpec { charm_id: "enderman", entity_kinds: &["minecraft:enderman"], repair_item: "reliquary:nebulous_heart" },
    MobCharmSpec { charm_id: "ghast", entity_kinds: &["minecraft:ghast"], repair_item: "reliquary:catalyzing_gland" },
    MobCharmSpec { charm_id: "slime", entity_kinds: &["minecraft:slime"], repair_item: "reliquary:slime_pearl" },
    MobCharmSpec { charm_id: "magma_cube", entity_kinds: &["minecraft:magma_cube"], repair_item: "reliquary:molten_core" },
    MobCharmSpec { charm_id: "blaze", entity_kinds: &["minecraft:blaze"], repair_item: "reliquary:molten_core" },
    MobCharmSpec { charm_id: "guardian", entity_kinds: &["minecraft:guardian", "minecraft:elder_guardian"], repair_item: "reliquary:guardian_spike" },
];

pub fn mob_charm_for_entity(entity_kind: &str) -> Option<&'static MobCharmSpec> {
    MOB_CHARMS.iter().find(|c| c.entity_kinds.contains(&entity_kind))
}

// ============================================================================
// Mob Drops (authentic Reliquary rare drop table)
// ============================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MobDropRule {
    pub drop_item: &'static str,
    /// Base drop chance in percent (0..=100).
    pub base_chance_pct: u32,
    /// Additional percent per level of Looting.
    pub looting_bonus_pct: u32,
}

pub fn mob_drops_for_entity(entity_kind: &str) -> &'static [MobDropRule] {
    match entity_kind {
        "minecraft:bat" => &[MobDropRule { drop_item: "reliquary:bat_wing", base_chance_pct: 50, looting_bonus_pct: 15 }],
        "minecraft:creeper" => &[MobDropRule { drop_item: "reliquary:catalyzing_gland", base_chance_pct: 20, looting_bonus_pct: 6 }],
        "minecraft:ghast" => &[MobDropRule { drop_item: "reliquary:catalyzing_gland", base_chance_pct: 40, looting_bonus_pct: 10 }],
        "minecraft:spider" | "minecraft:cave_spider" => &[MobDropRule { drop_item: "reliquary:chelicerae", base_chance_pct: 25, looting_bonus_pct: 8 }],
        "minecraft:blaze" => &[MobDropRule { drop_item: "reliquary:molten_core", base_chance_pct: 30, looting_bonus_pct: 8 }],
        "minecraft:magma_cube" => &[MobDropRule { drop_item: "reliquary:molten_core", base_chance_pct: 15, looting_bonus_pct: 5 }],
        "minecraft:enderman" => &[MobDropRule { drop_item: "reliquary:nebulous_heart", base_chance_pct: 15, looting_bonus_pct: 5 }],
        "minecraft:skeleton" | "minecraft:bogged" => &[MobDropRule { drop_item: "reliquary:rib_bone", base_chance_pct: 20, looting_bonus_pct: 6 }],
        "minecraft:stray" => &[
            MobDropRule { drop_item: "reliquary:rib_bone", base_chance_pct: 20, looting_bonus_pct: 6 },
            MobDropRule { drop_item: "reliquary:frozen_core", base_chance_pct: 20, looting_bonus_pct: 6 },
        ],
        "minecraft:wither_skeleton" => &[MobDropRule { drop_item: "reliquary:withered_rib", base_chance_pct: 25, looting_bonus_pct: 8 }],
        "minecraft:slime" => &[MobDropRule { drop_item: "reliquary:slime_pearl", base_chance_pct: 25, looting_bonus_pct: 8 }],
        "minecraft:squid" | "minecraft:glow_squid" => &[MobDropRule { drop_item: "reliquary:squid_beak", base_chance_pct: 35, looting_bonus_pct: 10 }],
        "minecraft:guardian" | "minecraft:elder_guardian" => &[MobDropRule { drop_item: "reliquary:guardian_spike", base_chance_pct: 35, looting_bonus_pct: 10 }],
        "minecraft:zombie" | "minecraft:husk" | "minecraft:drowned" | "minecraft:zombified_piglin" => &[MobDropRule { drop_item: "reliquary:zombie_heart", base_chance_pct: 20, looting_bonus_pct: 6 }],
        "minecraft:snow_golem" => &[MobDropRule { drop_item: "reliquary:frozen_core", base_chance_pct: 20, looting_bonus_pct: 6 }],
        "minecraft:witch" => &[MobDropRule { drop_item: "reliquary:eye_of_the_storm", base_chance_pct: 10, looting_bonus_pct: 4 }],
        _ => &[],
    }
}

/// Deterministic drop roll using a 0..100 bucket from `seed`.
pub fn should_drop_mob_item(rule: MobDropRule, looting_level: u32, seed: u64) -> bool {
    let chance = (rule.base_chance_pct + rule.looting_bonus_pct.saturating_mul(looting_level)).min(100);
    (seed % 100) < u64::from(chance)
}

// ============================================================================
// Protection & Utility Relic States
// ============================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnderStaffMode {
    Cast,
    LongCast,
    NodeWarp,
}

impl EnderStaffMode {
    pub fn next(self) -> Self {
        match self {
            Self::Cast => Self::LongCast,
            Self::LongCast => Self::NodeWarp,
            Self::NodeWarp => Self::Cast,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cast => "cast",
            Self::LongCast => "long_cast",
            Self::NodeWarp => "node_warp",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RendingGaleMode {
    Flight,
    Push,
    Pull,
    Bolt,
}

impl RendingGaleMode {
    pub fn next(self) -> Self {
        match self {
            Self::Flight => Self::Push,
            Self::Push => Self::Pull,
            Self::Pull => Self::Bolt,
            Self::Bolt => Self::Flight,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Flight => "flight",
            Self::Push => "push",
            Self::Pull => "pull",
            Self::Bolt => "bolt",
        }
    }
}

/// Per-player relic state tracked across ticks and commands.
#[derive(Clone, Debug, PartialEq)]
pub struct PlayerRelicState {
    pub tome: AlkahestryTomeState,
    pub handgun: HandgunState,
    pub fortune_coin_enabled: bool,
    pub ender_staff_pearls: u32,
    pub ender_staff_mode: EnderStaffMode,
    pub bound_wraith_node: Option<(String, [i32; 3])>,
    pub hero_medallion_xp: u64,
    pub hero_medallion_enabled: bool,
    pub rending_gale_charge: u32,
    pub rending_gale_mode: RendingGaleMode,
    pub sojourner_torches: u32,
    pub void_tear_item: Option<String>,
    pub void_tear_count: u64,
    pub twilight_cloak_enabled: bool,
    pub angelheart_saves: u32,
    pub phoenix_down_saves: u32,
}

impl Default for PlayerRelicState {
    fn default() -> Self {
        Self {
            tome: AlkahestryTomeState::default(),
            handgun: HandgunState::default(),
            fortune_coin_enabled: false,
            ender_staff_pearls: 0,
            ender_staff_mode: EnderStaffMode::Cast,
            bound_wraith_node: None,
            hero_medallion_xp: 0,
            hero_medallion_enabled: false,
            rending_gale_charge: 0,
            rending_gale_mode: RendingGaleMode::Flight,
            sojourner_torches: 0,
            void_tear_item: None,
            void_tear_count: 0,
            twilight_cloak_enabled: true,
            angelheart_saves: 0,
            phoenix_down_saves: 0,
        }
    }
}

impl PlayerRelicState {
    pub fn add_ender_pearls(&mut self, pearls: u32) -> u32 {
        let added_units = pearls.saturating_mul(config::ENDER_STAFF_PEARL_WORTH);
        let space = config::ENDER_STAFF_PEARL_LIMIT.saturating_sub(self.ender_staff_pearls);
        let actual = added_units.min(space);
        self.ender_staff_pearls += actual;
        actual
    }

    pub fn consume_ender_staff_cost(&mut self) -> Result<EnderStaffMode, &'static str> {
        let cost = match self.ender_staff_mode {
            EnderStaffMode::Cast | EnderStaffMode::LongCast => config::ENDER_STAFF_CAST_COST,
            EnderStaffMode::NodeWarp => config::ENDER_STAFF_NODE_WARP_COST,
        };
        if self.ender_staff_mode == EnderStaffMode::NodeWarp && self.bound_wraith_node.is_none() {
            return Err("no bound wraith node");
        }
        if self.ender_staff_pearls < cost {
            return Err("insufficient ender pearls");
        }
        self.ender_staff_pearls -= cost;
        Ok(self.ender_staff_mode)
    }

    pub fn deposit_medallion_xp(&mut self, xp: u64) {
        self.hero_medallion_xp = self.hero_medallion_xp.saturating_add(xp);
    }

    pub fn withdraw_medallion_xp(&mut self, xp: u64) -> u64 {
        let taken = xp.min(self.hero_medallion_xp);
        self.hero_medallion_xp -= taken;
        taken
    }

    pub fn add_rending_gale_feathers(&mut self, feathers: u32) -> u32 {
        let units = feathers.saturating_mul(config::RENDING_GALE_FEATHER_WORTH);
        let space = config::RENDING_GALE_CHARGE_LIMIT.saturating_sub(self.rending_gale_charge);
        let actual = units.min(space);
        self.rending_gale_charge += actual;
        actual
    }

    pub fn consume_rending_gale(&mut self) -> Result<RendingGaleMode, &'static str> {
        let cost = match self.rending_gale_mode {
            RendingGaleMode::Bolt => config::RENDING_GALE_BOLT_COST,
            RendingGaleMode::Flight | RendingGaleMode::Push | RendingGaleMode::Pull => {
                config::RENDING_GALE_FLIGHT_COST
            }
        };
        if self.rending_gale_charge < cost {
            return Err("insufficient rending gale charge");
        }
        self.rending_gale_charge -= cost;
        Ok(self.rending_gale_mode)
    }

    pub fn void_tear_store(&mut self, item_id: &str, count: u64) -> Result<u64, &'static str> {
        let norm = normalize_item_id(item_id);
        match &self.void_tear_item {
            Some(existing) if existing != &norm && self.void_tear_count > 0 => {
                Err("void tear holds a different item")
            }
            _ => {
                self.void_tear_item = Some(norm);
                self.void_tear_count = self.void_tear_count.saturating_add(count);
                Ok(self.void_tear_count)
            }
        }
    }

    pub fn void_tear_extract(&mut self, count: u64) -> u64 {
        let taken = count.min(self.void_tear_count);
        self.void_tear_count -= taken;
        if self.void_tear_count == 0 {
            self.void_tear_item = None;
        }
        taken
    }
}

/// Angelheart Vial heal calculation (`25%` of `max_health`, minimum 1.0).
pub fn angelheart_heal_amount(max_health: f32) -> f32 {
    (max_health * config::ANGELHEART_HEAL_PERCENT).max(1.0)
}

/// Hunger cost of negating `fall_damage` with an Angelic Feather.
pub fn angelic_feather_hunger_cost(fall_damage: f64) -> f32 {
    ((fall_damage.max(0.0) as f32) * config::ANGELIC_FEATHER_HUNGER_COST_PERCENT).max(0.0)
}

/// Whether Twilight Cloak hides the player at `light_level`.
pub fn twilight_cloak_active(light_level: u8) -> bool {
    light_level <= config::TWILIGHT_CLOAK_MAX_LIGHT_LEVEL
}
