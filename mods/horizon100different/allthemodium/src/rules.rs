//! Pure domain rules for Allthemodium (`allthemodium`).
//!
//! Zero Horizon types — unit-tested directly in `tests/logic`.
//! Every numeric constant and rule matches `allthemodium-3.2.1_mc_1.21.1.jar`.

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "allthemodium";

/// Fire duration applied by `allthemodium:soul_lava` on entity contact (ticks).
pub const SOUL_LAVA_FIRE_TICKS: i32 = 400;

/// Upward lift per tick while standing in lava with ATM/Vibranium/Unobtainium boots.
pub const LAVA_BOOTS_LIFT_Y: f64 = 0.2;

/// Air supply restored by ATM/Vibranium/Unobtainium helmets underwater.
pub const HELMET_WATER_AIR_SUPPLY: i32 = 300;

/// Dolphin's Grace duration refreshed by ATM/Vibranium/Unobtainium leggings underwater (ticks).
pub const LEGGINGS_DOLPHINS_GRACE_TICKS: i32 = 100;

/// Vanilla inventory slot indices used by `ItemPart::inventory_tick`.
pub const SLOT_FEET: i32 = 100;
pub const SLOT_LEGS: i32 = 101;
pub const SLOT_CHEST: i32 = 102;
pub const SLOT_HEAD: i32 = 103;

/// Valid progression tiers for tools and armor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Tier {
    Allthemodium,
    Vibranium,
    Unobtainium,
    Alloy,
}

impl Tier {
    /// Human-readable tier name.
    pub const fn name(self) -> &'static str {
        match self {
            Tier::Allthemodium => "allthemodium",
            Tier::Vibranium => "vibranium",
            Tier::Unobtainium => "unobtainium",
            Tier::Alloy => "alloy",
        }
    }

    /// Tool mining speed from `ATMTier`.
    pub const fn tool_speed(self) -> f32 {
        match self {
            Tier::Allthemodium => 15.0,
            Tier::Vibranium => 16.0,
            Tier::Unobtainium => 18.0,
            Tier::Alloy => 35.0,
        }
    }

    /// Tool base durability from `ATMTier` (all tools are also unbreakable).
    pub const fn tool_uses(self) -> i32 {
        9001
    }

    /// Tool attack damage bonus from `ATMTier`.
    pub const fn attack_damage_bonus(self) -> f32 {
        match self {
            Tier::Allthemodium => 12.0,
            Tier::Vibranium => 25.0,
            Tier::Unobtainium => 35.0,
            Tier::Alloy => 65.0,
        }
    }

    /// Tool enchantability from `ATMTier`.
    pub const fn tool_enchantability(self) -> i32 {
        match self {
            Tier::Allthemodium => 85,
            Tier::Vibranium => 100,
            Tier::Unobtainium => 125,
            Tier::Alloy => 200,
        }
    }

    /// Ore blast resistance from `Allthemodium_Ore` / `Vibranium_Ore` / `Unobtainium_Ore`.
    pub const fn ore_blast_resistance(self) -> f32 {
        match self {
            Tier::Allthemodium => 1500.0,
            Tier::Vibranium => 2500.0,
            Tier::Unobtainium => 5000.0,
            Tier::Alloy => 5000.0,
        }
    }

    /// Magic damage multiplier granted by chestplate in `ArmorEvents.onEntityHurt`.
    pub const fn chestplate_magic_multiplier(self) -> f32 {
        match self {
            Tier::Allthemodium => 0.5,
            Tier::Vibranium => 0.25,
            Tier::Unobtainium => 0.1,
            Tier::Alloy => 0.1,
        }
    }

    /// Parse a tier name (case-insensitive).
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "allthemodium" | "atm" => Some(Tier::Allthemodium),
            "vibranium" | "vib" => Some(Tier::Vibranium),
            "unobtainium" | "unob" => Some(Tier::Unobtainium),
            "alloy" => Some(Tier::Alloy),
            _ => None,
        }
    }
}

/// Armor slot type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArmorPiece {
    Helmet,
    Chestplate,
    Leggings,
    Boots,
}

impl ArmorPiece {
    /// Expected `Inventory` slot index for this armor piece.
    pub const fn inventory_slot(self) -> i32 {
        match self {
            ArmorPiece::Boots => SLOT_FEET,
            ArmorPiece::Leggings => SLOT_LEGS,
            ArmorPiece::Chestplate => SLOT_CHEST,
            ArmorPiece::Helmet => SLOT_HEAD,
        }
    }
}

/// Exact armor material statistics from `ArmorRegistries`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ArmorStats {
    pub helmet: i32,
    pub chestplate: i32,
    pub leggings: i32,
    pub boots: i32,
    pub body: i32,
    pub enchantability: i32,
    pub toughness: f32,
    pub knockback_resistance: f32,
}

impl ArmorStats {
    /// Defense for a single armor piece.
    pub const fn defense_for(self, piece: ArmorPiece) -> i32 {
        match piece {
            ArmorPiece::Helmet => self.helmet,
            ArmorPiece::Chestplate => self.chestplate,
            ArmorPiece::Leggings => self.leggings,
            ArmorPiece::Boots => self.boots,
        }
    }

    /// Sum of defense across helmet, chestplate, leggings, and boots.
    pub const fn total_defense(self) -> i32 {
        self.helmet + self.chestplate + self.leggings + self.boots
    }
}

/// Armor material stats for the three wearable armor tiers (`ArmorRegistries`).
pub const fn armor_stats(tier: Tier) -> Option<ArmorStats> {
    match tier {
        Tier::Allthemodium => Some(ArmorStats {
            helmet: 4,
            chestplate: 9,
            leggings: 7,
            boots: 4,
            body: 8,
            enchantability: 85,
            toughness: 5.0,
            knockback_resistance: 0.5,
        }),
        Tier::Vibranium => Some(ArmorStats {
            helmet: 6,
            chestplate: 11,
            leggings: 9,
            boots: 6,
            body: 10,
            enchantability: 105,
            toughness: 9.0,
            knockback_resistance: 0.8,
        }),
        Tier::Unobtainium => Some(ArmorStats {
            helmet: 8,
            chestplate: 13,
            leggings: 11,
            boots: 8,
            body: 12,
            enchantability: 125,
            toughness: 15.0,
            knockback_resistance: 1.0,
        }),
        Tier::Alloy => None,
    }
}

/// Piglich boss base attributes from `PiglichEntity.createAttributes()`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PiglichStats {
    pub max_health: f64,
    pub attack_damage: f64,
    pub armor: f64,
    pub armor_toughness: f64,
    pub movement_speed: f64,
}

pub const PIGLICH_STATS: PiglichStats = PiglichStats {
    max_health: 9999.0,
    attack_damage: 12.0,
    armor: 24.0,
    armor_toughness: 24.0,
    movement_speed: 0.21,
};

/// Food properties from `ModFoods` and effect grants from item classes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FoodEffect {
    pub effect_id: &'static str,
    pub duration_ticks: i32,
    pub amplifier: i32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FoodSpec {
    pub nutrition: i32,
    pub saturation_modifier: f32,
    pub always_edible: bool,
    pub fast: bool,
    pub effects: &'static [FoodEffect],
}

const ATM_APPLE_EFFECTS: &[FoodEffect] = &[
    FoodEffect {
        effect_id: "minecraft:regeneration",
        duration_ticks: 600,
        amplifier: 1,
    },
    FoodEffect {
        effect_id: "minecraft:absorption",
        duration_ticks: 600,
        amplifier: 1,
    },
];

const ATM_CARROT_EFFECTS: &[FoodEffect] = &[
    FoodEffect {
        effect_id: "minecraft:absorption",
        duration_ticks: 600,
        amplifier: 2,
    },
    FoodEffect {
        effect_id: "minecraft:regeneration",
        duration_ticks: 600,
        amplifier: 2,
    },
];

const SOUL_BERRIES_EFFECTS: &[FoodEffect] = &[FoodEffect {
    effect_id: "minecraft:night_vision",
    duration_ticks: 1200,
    amplifier: 2,
}];

/// Look up food spec for an Allthemodium consumable item id.
pub fn food_spec(item_id: &str) -> Option<FoodSpec> {
    match strip_ns(item_id) {
        "allthemodium_apple" => Some(FoodSpec {
            nutrition: 20,
            saturation_modifier: 2.0,
            always_edible: true,
            fast: true,
            effects: ATM_APPLE_EFFECTS,
        }),
        "allthemodium_carrot" => Some(FoodSpec {
            nutrition: 40,
            saturation_modifier: 4.0,
            always_edible: true,
            fast: true,
            effects: ATM_CARROT_EFFECTS,
        }),
        "ancient_soulberries" => Some(FoodSpec {
            nutrition: 5,
            saturation_modifier: 4.0,
            always_edible: true,
            fast: true,
            effects: SOUL_BERRIES_EFFECTS,
        }),
        _ => None,
    }
}

/// Outcome of evaluating `ArmorEvents` for incoming damage.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DamageDecision {
    /// Leave damage unchanged.
    Unchanged,
    /// Cancel damage completely (0 damage).
    Cancel,
    /// Cancel drowning damage and refill entity air supply.
    CancelAndRefillAir,
    /// Cancel fire/lava damage and extinguish entity fire.
    CancelAndClearFire,
    /// Multiply damage by `factor`.
    Scale(f32),
}

/// Which Allthemodium armor pieces a wearer currently has equipped.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EquippedAtmArmor {
    pub helmet: Option<Tier>,
    pub chestplate: Option<Tier>,
    pub leggings: Option<Tier>,
    pub boots: Option<Tier>,
}

/// Evaluate `ArmorEvents.onEntityHurt` and `ArmorEvents.onPlayerFall` rules.
pub fn evaluate_armor_damage(equipped: EquippedAtmArmor, damage_type: &str) -> DamageDecision {
    let kind = strip_ns(damage_type);

    if kind == "fall" && equipped.boots.is_some() {
        return DamageDecision::Cancel;
    }

    if kind == "magic" {
        if let Some(chest) = equipped.chestplate {
            return DamageDecision::Scale(chest.chestplate_magic_multiplier());
        }
        return DamageDecision::Unchanged;
    }

    if kind == "out_of_world" && equipped.chestplate == Some(Tier::Unobtainium) {
        return DamageDecision::Cancel;
    }

    if equipped.chestplate.is_some()
        && matches!(kind, "in_fire" | "on_fire" | "lava" | "hot_floor")
    {
        return DamageDecision::CancelAndClearFire;
    }

    if equipped.helmet.is_some() {
        if kind == "fly_into_wall" {
            return DamageDecision::Cancel;
        }
        if kind == "drown" {
            return DamageDecision::CancelAndRefillAir;
        }
    }

    DamageDecision::Unchanged
}

/// Side effects an equipped ATM armor piece produces during `inventory_tick`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ArmorTickActions {
    pub refill_air: bool,
    pub remove_darkness: bool,
    pub clear_fire: bool,
    pub remove_wither: bool,
    pub grant_dolphins_grace: bool,
    pub lift_out_of_lava: bool,
}

/// Compute exact `inventory_tick` actions for one equipped armor piece.
pub fn armor_tick_actions(
    piece: ArmorPiece,
    slot: i32,
    in_water: bool,
    in_lava: bool,
    on_fire: bool,
) -> ArmorTickActions {
    if slot != piece.inventory_slot() {
        return ArmorTickActions::default();
    }
    let mut act = ArmorTickActions::default();
    match piece {
        ArmorPiece::Helmet => {
            if in_water {
                act.refill_air = true;
            }
            act.remove_darkness = true;
        }
        ArmorPiece::Chestplate => {
            if on_fire {
                act.clear_fire = true;
            }
        }
        ArmorPiece::Leggings => {
            act.remove_wither = true;
            if in_water {
                act.grant_dolphins_grace = true;
            }
        }
        ArmorPiece::Boots => {
            if in_lava {
                act.lift_out_of_lava = true;
                act.clear_fire = true;
            }
        }
    }
    act
}

/// Ore mining progress formula from `Allthemodium_Ore.getDestroyProgress`.
pub fn ore_destroy_progress(has_correct_tool: bool, dig_speed: f32) -> f32 {
    if dig_speed <= 0.0 || !dig_speed.is_finite() {
        return 0.0;
    }
    let divisor = if has_correct_tool { 250.0 } else { 1500.0 };
    (dig_speed / 2.0) / divisor
}

/// Whether a player/actor may break an Allthemodium-tier ore (`BlockBreak.on`).
pub fn can_break_ore(is_creative: bool, is_fake_player: bool, has_main_hand_item: bool) -> bool {
    if is_creative {
        return true;
    }
    !is_fake_player && has_main_hand_item
}

/// Whether a teleport pad can be harvested when mined (`TeleportPad.canHarvestBlock`).
pub const fn can_harvest_teleport_pad(spawned: bool) -> bool {
    !spawned
}

/// Whether a right-click on a teleport pad triggers a dimension transfer.
pub const fn should_teleport_pad(is_sneaking: bool, main_hand_empty: bool, off_hand_empty: bool) -> bool {
    is_sneaking && main_hand_empty && off_hand_empty
}

/// Bidirectional dimension mapping from `TeleportPad.DEFAULT_PARTNERS`.
pub fn teleport_partner(dimension: &str) -> Option<&'static str> {
    match dimension {
        "minecraft:overworld" => Some("allthemodium:mining"),
        "allthemodium:mining" => Some("minecraft:overworld"),
        "minecraft:the_nether" => Some("allthemodium:the_other"),
        "allthemodium:the_other" => Some("minecraft:the_nether"),
        "minecraft:the_end" => Some("allthemodium:the_beyond"),
        "allthemodium:the_beyond" => Some("minecraft:the_end"),
        _ => None,
    }
}

/// Strip-log mapping from `BlockBreak.onBlockToolMofication`.
pub fn stripped_log_id(block_id: &str) -> Option<&'static str> {
    match strip_ns(block_id) {
        "ancient_log_0" | "ancient_log_1" | "ancient_log_2" => {
            Some("allthemodium:stripped_ancient_log")
        }
        "demonic_log" => Some("allthemodium:stripped_demonic_log"),
        "soul_log" | "soul_log_0" | "soul_log_1" | "soul_log_2" => {
            Some("allthemodium:stripped_soul_log")
        }
        _ => None,
    }
}

/// Identify an Allthemodium armor piece item id.
pub fn parse_armor_item(item_id: &str) -> Option<(Tier, ArmorPiece)> {
    match strip_ns(item_id) {
        "allthemodium_helmet" => Some((Tier::Allthemodium, ArmorPiece::Helmet)),
        "allthemodium_chestplate" => Some((Tier::Allthemodium, ArmorPiece::Chestplate)),
        "allthemodium_leggings" => Some((Tier::Allthemodium, ArmorPiece::Leggings)),
        "allthemodium_boots" => Some((Tier::Allthemodium, ArmorPiece::Boots)),
        "vibranium_helmet" => Some((Tier::Vibranium, ArmorPiece::Helmet)),
        "vibranium_chestplate" => Some((Tier::Vibranium, ArmorPiece::Chestplate)),
        "vibranium_leggings" => Some((Tier::Vibranium, ArmorPiece::Leggings)),
        "vibranium_boots" => Some((Tier::Vibranium, ArmorPiece::Boots)),
        "unobtainium_helmet" => Some((Tier::Unobtainium, ArmorPiece::Helmet)),
        "unobtainium_chestplate" => Some((Tier::Unobtainium, ArmorPiece::Chestplate)),
        "unobtainium_leggings" => Some((Tier::Unobtainium, ArmorPiece::Leggings)),
        "unobtainium_boots" => Some((Tier::Unobtainium, ArmorPiece::Boots)),
        _ => None,
    }
}

/// All 12 wearable armor item IDs.
pub const ARMOR_ITEMS: &[&str] = &[
    "allthemodium:allthemodium_helmet",
    "allthemodium:allthemodium_chestplate",
    "allthemodium:allthemodium_leggings",
    "allthemodium:allthemodium_boots",
    "allthemodium:vibranium_helmet",
    "allthemodium:vibranium_chestplate",
    "allthemodium:vibranium_leggings",
    "allthemodium:vibranium_boots",
    "allthemodium:unobtainium_helmet",
    "allthemodium:unobtainium_chestplate",
    "allthemodium:unobtainium_leggings",
    "allthemodium:unobtainium_boots",
];

/// All 5 unquarryable ore block IDs.
pub const ORE_BLOCKS: &[&str] = &[
    "allthemodium:allthemodium_ore",
    "allthemodium:allthemodium_slate_ore",
    "allthemodium:vibranium_ore",
    "allthemodium:other_vibranium_ore",
    "allthemodium:unobtainium_ore",
];

/// All strippable log block IDs.
pub const STRIPPABLE_LOGS: &[&str] = &[
    "allthemodium:ancient_log_0",
    "allthemodium:ancient_log_1",
    "allthemodium:ancient_log_2",
    "allthemodium:demonic_log",
    "allthemodium:soul_log",
    "allthemodium:soul_log_0",
    "allthemodium:soul_log_1",
    "allthemodium:soul_log_2",
];

/// All indestructible Allthemodium tool/weapon item IDs.
pub const TOOL_ITEMS: &[&str] = &[
    "allthemodium:allthemodium_sword",
    "allthemodium:allthemodium_pickaxe",
    "allthemodium:allthemodium_axe",
    "allthemodium:allthemodium_shovel",
    "allthemodium:allthemodium_hoe",
    "allthemodium:allthemodium_mace",
    "allthemodium:allthemodium_bow",
    "allthemodium:allthemodium_brush",
    "allthemodium:vibranium_sword",
    "allthemodium:vibranium_pickaxe",
    "allthemodium:vibranium_axe",
    "allthemodium:vibranium_shovel",
    "allthemodium:vibranium_hoe",
    "allthemodium:vibranium_mace",
    "allthemodium:vibranium_shield",
    "allthemodium:vibranium_brush",
    "allthemodium:unobtainium_sword",
    "allthemodium:unobtainium_pickaxe",
    "allthemodium:unobtainium_axe",
    "allthemodium:unobtainium_shovel",
    "allthemodium:unobtainium_hoe",
    "allthemodium:unobtainium_mace",
    "allthemodium:unobtainium_crossbow",
    "allthemodium:unobtainium_brush",
    "allthemodium:alloy_sword",
    "allthemodium:alloy_pick",
    "allthemodium:alloy_axe",
    "allthemodium:alloy_shovel",
    "allthemodium:alloy_paxel",
    "allthemodium:alloy_trident",
];

/// Returns true if an item id belongs to Allthemodium's indestructible tools or armor.
pub fn is_indestructible_item(item_id: &str) -> bool {
    let path = strip_ns(item_id);
    if parse_armor_item(path).is_some() {
        return true;
    }
    TOOL_ITEMS.iter().any(|full| strip_ns(full) == path)
}

/// Returns true if a block id is one of Allthemodium's player-mineable-only ores.
pub fn is_atm_ore(block_id: &str) -> bool {
    let path = strip_ns(block_id);
    ORE_BLOCKS.iter().any(|full| strip_ns(full) == path)
}

/// Format response for `/allthemodium [subcommand]` command.
pub fn format_command(args: &[&str]) -> String {
    match args.first().copied().unwrap_or("info") {
        "info" => format!(
            "Allthemodium v3.2.1 (Horizon clean-room port): 3 ore tiers (Allthemodium, Vibranium, Unobtainium), 3 alloys, {} armor pieces, {} tools, Piglich boss (HP {}).",
            ARMOR_ITEMS.len(),
            TOOL_ITEMS.len(),
            PIGLICH_STATS.max_health as i32
        ),
        "dimensions" | "dims" | "pad" => {
            "Teleport Pad pairs (sneak + right-click with both hands empty): overworld <-> allthemodium:mining, the_nether <-> allthemodium:the_other, the_end <-> allthemodium:the_beyond.".to_string()
        }
        "ores" | "ore" => {
            "Ores (player-mineable only, blast-resistant): Allthemodium (Deep Dark cave walls/ceilings, light 15, res 1500), Vibranium (Nether Y64+ & The Other Y0-40, res 2500), Unobtainium (End Highlands, res 5000).".to_string()
        }
        "tier" => {
            let name = args.get(1).copied().unwrap_or("allthemodium");
            match Tier::parse(name) {
                Some(t) => {
                    if let Some(a) = armor_stats(t) {
                        format!(
                            "Tier {}: speed {}, dmg +{}, ench {}, magic mult {}x | Armor {}/{}/{}/{} (total {}), toughness {}, kb res {}.",
                            t.name(),
                            t.tool_speed(),
                            t.attack_damage_bonus(),
                            t.tool_enchantability(),
                            t.chestplate_magic_multiplier(),
                            a.helmet,
                            a.chestplate,
                            a.leggings,
                            a.boots,
                            a.total_defense(),
                            a.toughness,
                            a.knockback_resistance
                        )
                    } else {
                        format!(
                            "Tier {}: speed {}, dmg +{}, ench {} (tools only, no armor set).",
                            t.name(),
                            t.tool_speed(),
                            t.attack_damage_bonus(),
                            t.tool_enchantability()
                        )
                    }
                }
                None => "Unknown tier. Use: allthemodium, vibranium, unobtainium, or alloy.".to_string(),
            }
        }
        "armor" => {
            "Armor perks: Helmet (water breathing, no Darkness, no elytra crash), Chestplate (fire/lava/void[unob] immune, magic resist 50%/25%/10%), Leggings (no Wither, Dolphin's Grace), Boots (no fall damage, lava levitation). All pieces keep Piglins neutral.".to_string()
        }
        _ => "Usage: /allthemodium <info|ores|tier <name>|armor|dimensions>".to_string(),
    }
}

/// Validates a namespaced or path-only Minecraft identifier.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':')
        })
}

/// Strip leading `allthemodium:` or `minecraft:` namespace for matching.
pub fn strip_ns(id: &str) -> &str {
    match id.split_once(':') {
        Some((_, path)) => path,
        None => id,
    }
}
