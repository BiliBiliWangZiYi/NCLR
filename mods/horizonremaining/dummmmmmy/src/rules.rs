//! Pure domain rules for MmmMmmMmmMmm (`dummmmmmy`).
//!
//! Zero Horizon types live here so every rule, constant, formula, and state
//! transition is unit-tested independently in `tests/logic/`.

use std::collections::BTreeMap;

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "dummmmmmy";
/// Item identifier for the Target Dummy item.
pub const DUMMY_ITEM_ID: &str = "dummmmmmy:target_dummy";
/// Entity identifier for the Target Dummy entity.
pub const DUMMY_ENTITY_ID: &str = "dummmmmmy:target_dummy";
/// Custom damage type identifier for true damage (unattributed HP loss).
pub const TRUE_DAMAGE_ID: &str = "dummmmmmy:true";
/// Custom damage type identifier for critical damage.
pub const CRITICAL_DAMAGE_ID: &str = "dummmmmmy:critical";

/// Shield disable cooldown in ticks (5 seconds).
pub const SHIELD_COOLDOWN_TICKS: u32 = 100;
/// Boss-mode recharge duration after reaching 0 HP, in ticks (8 seconds).
pub const HEALTH_RECHARGE_TICKS: u32 = 160;
/// How long an attacking player remains tracked after their last hit (15 seconds).
pub const PLAYER_TRACK_TIMEOUT_TICKS: u32 = 300;
/// Maximum distance in blocks at which players receive DPS/HPS action bar readouts.
pub const DPS_BROADCAST_RADIUS: f64 = 64.0;
/// Radius in blocks within which a scarecrow dummy prevents configured spawns.
pub const SCARECROW_SPAWN_BLOCK_RADIUS: f64 = 10.0;
/// Default scarecrow avoidance radius in blocks.
pub const DEFAULT_SCARECROW_RADIUS: i32 = 12;
/// Default boss-mode max health.
pub const DEFAULT_BOSS_HEALTH: u32 = 200;
/// Minimum allowed custom HP from renaming the Target Dummy item.
pub const MIN_CUSTOM_HP: u32 = 1;
/// Maximum allowed custom HP from renaming the Target Dummy item (`< 10000` upstream).
pub const MAX_CUSTOM_HP: u32 = 9999;
/// Maximum animation wobble amplitude.
pub const MAX_ANIMATION_POS: f32 = 60.0;
/// Animation wobble decay per tick.
pub const ANIMATION_DECAY_PER_TICK: f32 = 0.8;
/// Interval in ticks between checking whether the block under a dummy is still present.
pub const GROUND_CHECK_INTERVAL_TICKS: u64 = 20;
/// Duration in ticks for a powered `minecraft:target` block beneath a dummy.
pub const TARGET_BLOCK_RESET_TICKS: u64 = 20;
/// Vanilla powder-snow freeze damage multiplier for `FREEZE_HURTS_EXTRA_TYPES` (Nether mob dummies).
pub const FREEZE_EXTRA_MULTIPLIER: f32 = 5.0;
/// Ticks since last hit after which combat ends automatically (vanilla CombatTracker idle window).
pub const COMBAT_IDLE_TICKS: u64 = 100;

/// Exact RGB colors from upstream `ClientConfigs`.
pub const COLOR_GENERIC: u32 = 0xFFFFFF;
pub const COLOR_CRIT: u32 = 0xFF0000;
pub const COLOR_TRUE: u32 = 0x910038;
pub const COLOR_DRAGON: u32 = 0xE600FF;
pub const COLOR_WITHER: u32 = 0x666666;
pub const COLOR_EXPLOSION: u32 = 0xFFBB29;
pub const COLOR_MAGIC: u32 = 0x844CE7;
pub const COLOR_DROWNING: u32 = 0x1898E3;
pub const COLOR_FREEZING: u32 = 0x09D2FF;
pub const COLOR_TRIDENT: u32 = 0x00FF9D;
pub const COLOR_FIRE: u32 = 0xFF7700;
pub const COLOR_LIGHTNING: u32 = 0xFFF200;
pub const COLOR_THORN: u32 = 0x0FA209;
pub const COLOR_WARDEN: u32 = 0x074550;
pub const COLOR_WIND: u32 = 0xBEF1FF;
pub const COLOR_BLEED: u32 = 0x810A0A;

/// Validate a namespaced or path identifier.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':')
        })
}

/// Strip leading `minecraft:` namespace prefix if present.
pub fn strip_minecraft_ns(id: &str) -> &str {
    id.strip_prefix("minecraft:").unwrap_or(id)
}

/// Mob classification determined by the item worn in the dummy's head slot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DummyMobType {
    #[default]
    Undefined,
    Undead,
    Aquatic,
    Arthropod,
    NetherMob,
    Scarecrow,
    Decoy,
}

impl DummyMobType {
    /// Classify a head item ID into the corresponding `DummyMobType`.
    pub fn from_head_item(item_id: &str) -> Self {
        let short = strip_minecraft_ns(item_id);
        let path = short.split(':').next_back().unwrap_or(short);
        match item_id {
            "minecraft:zombie_head"
            | "minecraft:skeleton_skull"
            | "minecraft:wither_skeleton_skull"
            | "piglinproliferation:zombified_piglin_head" => Self::Undead,
            "minecraft:turtle_helmet" => Self::Aquatic,
            "minecraft:dragon_head" | "moremobheads:spider_head" => Self::Arthropod,
            "minecraft:player_head" => Self::Decoy,
            "minecraft:piglin_head"
            | "piglinproliferation:piglin_alchemist_head"
            | "piglinproliferation:piglin_traveler_head"
            | "piglinproliferation:piglin_brute_head"
            | "moremobheads:magma_cube_head" => Self::NetherMob,
            _ if is_pumpkin_id(path) => Self::Scarecrow,
            _ => Self::Undefined,
        }
    }

    /// True if healing harms this dummy and harming heals it (Undead).
    pub fn is_inverted_heal_and_harm(self) -> bool {
        self == Self::Undead
    }

    /// True if Poison and Regeneration have no effect on this dummy (Undead).
    pub fn ignores_poison_and_regen(self) -> bool {
        self == Self::Undead
    }

    /// True if freezing damage deals extra damage (Nether mob).
    pub fn freeze_hurts_extra(self) -> bool {
        self == Self::NetherMob
    }

    /// True if this dummy acts as a scarecrow (pumpkin head).
    pub fn can_scare(self) -> bool {
        self == Self::Scarecrow
    }

    /// True if this dummy acts as a monster decoy (player head).
    pub fn can_attract(self) -> bool {
        self == Self::Decoy
    }

    /// True if the dummy is vulnerable to the given enchantment ID.
    pub fn is_vulnerable_to(self, enchantment_id: &str) -> bool {
        match strip_minecraft_ns(enchantment_id) {
            "smite" => self == Self::Undead,
            "bane_of_arthropods" => self == Self::Arthropod,
            "impaling" => self == Self::Aquatic,
            _ => false,
        }
    }

    /// Short display label used in `/dummmmmmy info`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Undefined => "undefined",
            Self::Undead => "undead",
            Self::Aquatic => "aquatic",
            Self::Arthropod => "arthropod",
            Self::NetherMob => "nether_mob",
            Self::Scarecrow => "scarecrow",
            Self::Decoy => "decoy",
        }
    }
}

fn is_pumpkin_id(path: &str) -> bool {
    path.contains("pumpkin") || path.contains("jack_o")
}

/// Equipment slot kinds handled during dummy right-click interaction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DummySlot {
    Head,
    Chest,
    Legs,
    Feet,
    MainHand,
    OffHand,
}

impl DummySlot {
    /// Order in which empty-hand fallback checks hands after body height bands.
    pub const ALL: [DummySlot; 6] = [
        DummySlot::Head,
        DummySlot::Chest,
        DummySlot::Legs,
        DummySlot::Feet,
        DummySlot::MainHand,
        DummySlot::OffHand,
    ];
}

/// Determine the armor slot an item naturally belongs in, if any.
pub fn armor_slot_for_item(item_id: &str) -> Option<DummySlot> {
    if DummyMobType::from_head_item(item_id) != DummyMobType::Undefined {
        return Some(DummySlot::Head);
    }
    let short = strip_minecraft_ns(item_id);
    if short.ends_with("_helmet") || short == "carved_pumpkin" || short == "mob_head" || short.ends_with("_head") || short.ends_with("_skull") {
        Some(DummySlot::Head)
    } else if short.ends_with("_chestplate") || short == "elytra" {
        Some(DummySlot::Chest)
    } else if short.ends_with("_leggings") {
        Some(DummySlot::Legs)
    } else if short.ends_with("_boots") {
        Some(DummySlot::Feet)
    } else if short.ends_with("_banner") {
        Some(DummySlot::OffHand)
    } else if short == "shield" {
        Some(DummySlot::MainHand)
    } else {
        None
    }
}

/// True if `item_id` is a banner (activates Boss Mode when placed on a dummy).
pub fn is_banner_item(item_id: &str) -> bool {
    strip_minecraft_ns(item_id).ends_with("_banner")
}

/// True if `item_id` is shears.
pub fn is_shears_item(item_id: &str) -> bool {
    strip_minecraft_ns(item_id) == "shears"
}

/// True if `item_id` is a shield.
pub fn is_shield_item(item_id: &str) -> bool {
    strip_minecraft_ns(item_id) == "shield"
}

/// True if `item_id` is an axe (disables a blocking shield for 100 ticks).
pub fn is_axe_item(item_id: &str) -> bool {
    strip_minecraft_ns(item_id).ends_with("_axe")
}

/// True if `entity_kind` is a Wither boss (dismantles target dummies with drops).
pub fn is_wither_boss_entity(entity_kind: &str) -> bool {
    entity_kind == "minecraft:wither"
}

/// True if `effect_id` is Poison or Regeneration (ignored by Undead dummies).
pub fn is_poison_or_regen_effect(effect_id: &str) -> bool {
    matches!(strip_minecraft_ns(effect_id), "poison" | "regeneration")
}

/// Offset a block coordinate by a unit face vector (e.g. `[0, 1, 0]` for top).
pub fn offset_pos_vec(pos: [i32; 3], face: [i32; 3]) -> [i32; 3] {
    [pos[0] + face[0], pos[1] + face[1], pos[2] + face[2]]
}

/// Yaw rotation matching vanilla `Direction.toYRot()` for dispenser-spawned dummies.
/// South (+Z)=0, West (-X)=90, North (-Z)=180, East (+X)=-90, vertical=0.
pub fn dispense_yaw(dx: i32, dz: i32) -> f32 {
    match (dx, dz) {
        (0, 1) => 0.0,
        (-1, 0) => 90.0,
        (0, -1) => 180.0,
        (1, 0) => -90.0,
        _ => 0.0,
    }
}

/// True if the block id is air or replaceable vegetation/fluid for dummy placement.
pub fn is_replaceable_block_id(id: &str) -> bool {
    matches!(
        id,
        "minecraft:air"
            | "minecraft:cave_air"
            | "minecraft:void_air"
            | "minecraft:short_grass"
            | "minecraft:tall_grass"
            | "minecraft:fern"
            | "minecraft:large_fern"
            | "minecraft:dead_bush"
            | "minecraft:seagrass"
            | "minecraft:tall_seagrass"
            | "minecraft:vine"
            | "minecraft:glow_lichen"
            | "minecraft:snow"
            | "minecraft:water"
            | "minecraft:lava"
    )
}

/// Compute effective freeze damage on a dummy (`LivingEntityMixin.dummy$hurtDummyFromFreeze` +
/// vanilla `FREEZE_HURTS_EXTRA_TYPES` 5x damage multiplier for Nether mob dummies).
pub fn freeze_damage_amount(base_damage: f32, mob_type: DummyMobType, damage_type: &str) -> f32 {
    if mob_type.freeze_hurts_extra()
        && strip_minecraft_ns(damage_type) == "freeze"
        && base_damage.is_finite()
        && base_damage > 0.0
    {
        base_damage * FREEZE_EXTRA_MULTIPLIER
    } else {
        base_damage
    }
}

/// True if tool/weapon durability loss should be cancelled for hitting a target dummy.
pub fn should_cancel_durability(
    cfg: &DummyConfig,
    last_dummy_attack: Option<(u64, &str)>,
    current_tick: u64,
    stack_item_id: &str,
) -> bool {
    if !cfg.disable_equipment_damage {
        return false;
    }
    matches!(last_dummy_attack, Some((tick, id)) if tick == current_tick && id == stack_item_id)
}

/// Exact hit-height band slot selection matching `TargetDummyEntity.getClickedSlot`.
pub fn clicked_slot(local_y: f64, has_slot: impl Fn(DummySlot) -> bool) -> DummySlot {
    if (0.1..0.55).contains(&local_y) && has_slot(DummySlot::Feet) {
        DummySlot::Feet
    } else if (0.9..1.6).contains(&local_y) && has_slot(DummySlot::Chest) {
        DummySlot::Chest
    } else if (0.4..1.2).contains(&local_y) && has_slot(DummySlot::Legs) {
        DummySlot::Legs
    } else if local_y >= 1.6 && has_slot(DummySlot::Head) {
        DummySlot::Head
    } else if has_slot(DummySlot::MainHand) {
        DummySlot::MainHand
    } else {
        DummySlot::OffHand
    }
}

/// How DPS/HPS messages update for attacking players.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DpsMode {
    #[default]
    Dynamic,
    Static,
    Off,
}

impl DpsMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Dynamic => "dynamic",
            Self::Static => "static",
            Self::Off => "off",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "dynamic" => Some(Self::Dynamic),
            "static" => Some(Self::Static),
            "off" => Some(Self::Off),
            _ => None,
        }
    }
}

/// Who receives damage or healing numbers for non-dummy living entities.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NumberDisplayMode {
    AllEntities,
    AllPlayers,
    LocalPlayer,
    #[default]
    None,
}

impl NumberDisplayMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::AllEntities => "all_entities",
            Self::AllPlayers => "all_players",
            Self::LocalPlayer => "local_player",
            Self::None => "none",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "all_entities" => Some(Self::AllEntities),
            "all_players" => Some(Self::AllPlayers),
            "local_player" => Some(Self::LocalPlayer),
            "none" => Some(Self::None),
            _ => None,
        }
    }
}

/// Recipients computed for a non-dummy damage/healing number notification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NumberRecipients {
    None,
    AllTracking,
    AttackerOnly,
}

/// Determine who should see a damage number for a non-dummy living entity.
pub fn damage_number_recipients(
    mode: NumberDisplayMode,
    attacker_is_player: bool,
) -> NumberRecipients {
    match mode {
        NumberDisplayMode::AllEntities => NumberRecipients::AllTracking,
        NumberDisplayMode::AllPlayers => {
            if attacker_is_player {
                NumberRecipients::AllTracking
            } else {
                NumberRecipients::None
            }
        }
        NumberDisplayMode::LocalPlayer => {
            if attacker_is_player {
                NumberRecipients::AttackerOnly
            } else {
                NumberRecipients::None
            }
        }
        NumberDisplayMode::None => NumberRecipients::None,
    }
}

/// Determine who should see a healing number for a non-dummy living entity.
pub fn healing_number_recipients(
    mode: NumberDisplayMode,
    target_is_player: bool,
) -> NumberRecipients {
    match mode {
        NumberDisplayMode::AllEntities => NumberRecipients::AllTracking,
        NumberDisplayMode::AllPlayers => {
            if target_is_player {
                NumberRecipients::AllTracking
            } else {
                NumberRecipients::None
            }
        }
        NumberDisplayMode::LocalPlayer => {
            if target_is_player {
                NumberRecipients::AttackerOnly
            } else {
                NumberRecipients::None
            }
        }
        NumberDisplayMode::None => NumberRecipients::None,
    }
}

/// How critical hits are visually displayed in damage numbers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CritMode {
    Off,
    Color,
    #[default]
    ColorAndMultiplier,
}

impl CritMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Color => "color",
            Self::ColorAndMultiplier => "color_and_multiplier",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "off" => Some(Self::Off),
            "color" => Some(Self::Color),
            "color_and_multiplier" => Some(Self::ColorAndMultiplier),
            _ => None,
        }
    }

    /// Pack an integer flag and float multiplier into an `f64` (matches upstream `CritMode`).
    pub fn encode_int_float_to_double(int_part: i32, float_part: f32) -> f64 {
        let bits = ((float_part.to_bits() as u64) << 32) | ((int_part as u32) as u64);
        f64::from_bits(bits)
    }

    /// Extract the lower 32-bit integer from a packed `f64`.
    pub fn extract_int_part(packed: f64) -> i32 {
        (packed.to_bits() & 0xFFFF_FFFF) as i32
    }

    /// Extract the upper 32-bit float from a packed `f64`.
    pub fn extract_float_part(packed: f64) -> f32 {
        f32::from_bits((packed.to_bits() >> 32) as u32)
    }
}

/// Boss health bar color matching vanilla `BossEvent.BossBarColor`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BossColor {
    Pink,
    Blue,
    Red,
    Green,
    #[default]
    Yellow,
    Purple,
    White,
}

impl BossColor {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pink => "pink",
            Self::Blue => "blue",
            Self::Red => "red",
            Self::Green => "green",
            Self::Yellow => "yellow",
            Self::Purple => "purple",
            Self::White => "white",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "pink" => Some(Self::Pink),
            "blue" => Some(Self::Blue),
            "red" => Some(Self::Red),
            "green" => Some(Self::Green),
            "yellow" => Some(Self::Yellow),
            "purple" => Some(Self::Purple),
            "white" => Some(Self::White),
            _ => None,
        }
    }
}

/// Runtime configuration matching upstream `CommonConfigs` + `ClientConfigs`.
#[derive(Clone, Debug, PartialEq)]
pub struct DummyConfig {
    pub scarecrow: bool,
    pub scare_radius: i32,
    pub mobs_whitelist: Vec<String>,
    pub mobs_blacklist: Vec<String>,
    pub dps_mode: DpsMode,
    pub disable_equipment_damage: bool,
    pub xp_per_damage_on_hit: f32,
    pub dummy_decoy: bool,
    pub boss_health: u32,
    pub boss_health_color: BossColor,
    pub damage_mode: NumberDisplayMode,
    pub healing_mode: NumberDisplayMode,
    pub show_hearts: bool,
    pub crit_mode: CritMode,
    pub crit_bold: bool,
}

impl Default for DummyConfig {
    fn default() -> Self {
        Self {
            scarecrow: true,
            scare_radius: DEFAULT_SCARECROW_RADIUS,
            mobs_whitelist: Vec::new(),
            mobs_blacklist: Vec::new(),
            dps_mode: DpsMode::Dynamic,
            disable_equipment_damage: true,
            xp_per_damage_on_hit: 0.0,
            dummy_decoy: false,
            boss_health: DEFAULT_BOSS_HEALTH,
            boss_health_color: BossColor::Yellow,
            damage_mode: NumberDisplayMode::None,
            healing_mode: NumberDisplayMode::None,
            show_hearts: false,
            crit_mode: CritMode::ColorAndMultiplier,
            crit_bold: false,
        }
    }
}

/// Apply a key/value update from `/dummmmmmy config <key> <value>`.
pub fn apply_config_setting(cfg: &mut DummyConfig, key: &str, value: &str) -> Result<String, String> {
    let parse_bool = |v: &str| match v.to_ascii_lowercase().as_str() {
        "true" | "on" | "1" | "yes" => Ok(true),
        "false" | "off" | "0" | "no" => Ok(false),
        _ => Err(format!("Expected boolean for '{key}', got '{v}'")),
    };
    match key.to_ascii_lowercase().as_str() {
        "dps_mode" => {
            let m = DpsMode::parse(value)
                .ok_or_else(|| "Expected dps_mode: dynamic | static | off".to_string())?;
            cfg.dps_mode = m;
            Ok(format!("dps_mode = {}", m.as_str()))
        }
        "damage_mode" => {
            let m = NumberDisplayMode::parse(value).ok_or_else(|| {
                "Expected damage_mode: all_entities | all_players | local_player | none".to_string()
            })?;
            cfg.damage_mode = m;
            Ok(format!("damage_mode = {}", m.as_str()))
        }
        "healing_mode" => {
            let m = NumberDisplayMode::parse(value).ok_or_else(|| {
                "Expected healing_mode: all_entities | all_players | local_player | none"
                    .to_string()
            })?;
            cfg.healing_mode = m;
            Ok(format!("healing_mode = {}", m.as_str()))
        }
        "crit_mode" => {
            let m = CritMode::parse(value)
                .ok_or_else(|| "Expected crit_mode: off | color | color_and_multiplier".to_string())?;
            cfg.crit_mode = m;
            Ok(format!("crit_mode = {}", m.as_str()))
        }
        "crit_bold" => {
            cfg.crit_bold = parse_bool(value)?;
            Ok(format!("crit_bold = {}", cfg.crit_bold))
        }
        "show_hearts" => {
            cfg.show_hearts = parse_bool(value)?;
            Ok(format!("show_hearts = {}", cfg.show_hearts))
        }
        "scarecrow" => {
            cfg.scarecrow = parse_bool(value)?;
            Ok(format!("scarecrow = {}", cfg.scarecrow))
        }
        "scare_radius" => {
            let r: i32 = value
                .parse()
                .map_err(|_| format!("Invalid integer for scare_radius: '{value}'"))?;
            if !(0..=100).contains(&r) {
                return Err("scare_radius must be between 0 and 100".to_string());
            }
            cfg.scare_radius = r;
            Ok(format!("scare_radius = {r}"))
        }
        "decoy" | "dummy_decoy" => {
            cfg.dummy_decoy = parse_bool(value)?;
            Ok(format!("dummy_decoy = {}", cfg.dummy_decoy))
        }
        "boss_health" => {
            let hp: u32 = value
                .parse()
                .map_err(|_| format!("Invalid integer for boss_health: '{value}'"))?;
            if !(1..=1_000_000).contains(&hp) {
                return Err("boss_health must be between 1 and 1000000".to_string());
            }
            cfg.boss_health = hp;
            Ok(format!("boss_health = {hp}"))
        }
        "boss_color" | "boss_health_color" => {
            let c = BossColor::parse(value).ok_or_else(|| {
                "Expected boss_color: pink | blue | red | green | yellow | purple | white"
                    .to_string()
            })?;
            cfg.boss_health_color = c;
            Ok(format!("boss_health_color = {}", c.as_str()))
        }
        "disable_equipment_damage" => {
            cfg.disable_equipment_damage = parse_bool(value)?;
            Ok(format!(
                "disable_equipment_damage = {}",
                cfg.disable_equipment_damage
            ))
        }
        "xp_per_damage" | "xp_per_damage_on_hit" => {
            let xp: f32 = value
                .parse()
                .map_err(|_| format!("Invalid number for xp_per_damage: '{value}'"))?;
            if !xp.is_finite() || !(0.0..=100.0).contains(&xp) {
                return Err("xp_per_damage must be between 0 and 100".to_string());
            }
            cfg.xp_per_damage_on_hit = xp;
            Ok(format!("xp_per_damage_on_hit = {xp}"))
        }
        "mobs_whitelist" => {
            let list = parse_entity_list(value)?;
            cfg.mobs_whitelist = list;
            Ok(format!("mobs_whitelist = {}", format_entity_list(&cfg.mobs_whitelist)))
        }
        "mobs_blacklist" => {
            let list = parse_entity_list(value)?;
            cfg.mobs_blacklist = list;
            Ok(format!("mobs_blacklist = {}", format_entity_list(&cfg.mobs_blacklist)))
        }
        _ => Err(format!("Unknown config key '{key}'")),
    }
}

fn parse_entity_list(value: &str) -> Result<Vec<String>, String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("none") || trimmed.eq_ignore_ascii_case("clear") {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for part in trimmed.split(',') {
        let id = part.trim();
        if id.is_empty() {
            continue;
        }
        if !is_valid_id(id) {
            return Err(format!("Invalid entity id '{id}'"));
        }
        if !out.iter().any(|existing: &String| existing == id) {
            out.push(id.to_string());
        }
    }
    Ok(out)
}

fn format_entity_list(list: &[String]) -> String {
    if list.is_empty() {
        "none".to_string()
    } else {
        list.join(",")
    }
}

/// Format a human-readable summary of all config fields.
pub fn format_config_summary(cfg: &DummyConfig) -> String {
    format!(
        "dps_mode={} damage_mode={} healing_mode={} crit_mode={} crit_bold={} show_hearts={} scarecrow={} scare_radius={} whitelist={} blacklist={} decoy={} boss_health={} boss_color={} disable_equipment_damage={} xp_per_damage={}",
        cfg.dps_mode.as_str(),
        cfg.damage_mode.as_str(),
        cfg.healing_mode.as_str(),
        cfg.crit_mode.as_str(),
        cfg.crit_bold,
        cfg.show_hearts,
        cfg.scarecrow,
        cfg.scare_radius,
        format_entity_list(&cfg.mobs_whitelist),
        format_entity_list(&cfg.mobs_blacklist),
        cfg.dummy_decoy,
        cfg.boss_health,
        cfg.boss_health_color.as_str(),
        cfg.disable_equipment_damage,
        format_decimal(cfg.xp_per_damage_on_hit, 2),
    )
}

/// Exact RGB color for a damage type ID, matching upstream `ClientConfigs` order.
pub fn damage_type_color(damage_type: &str, is_crit: bool, crit_mode: CritMode) -> u32 {
    if is_crit && crit_mode != CritMode::Off {
        return COLOR_CRIT;
    }
    if damage_type == TRUE_DAMAGE_ID {
        return COLOR_TRUE;
    }
    if damage_type == CRITICAL_DAMAGE_ID {
        return COLOR_CRIT;
    }
    if damage_type == "attributeslib:bleeding" {
        return COLOR_BLEED;
    }
    match strip_minecraft_ns(damage_type) {
        "generic" => COLOR_GENERIC,
        "trident" => COLOR_TRIDENT,
        "dragon_breath" => COLOR_DRAGON,
        "sonic_boom" => COLOR_WARDEN,
        "wind_charge" => COLOR_WIND,
        "thorns" | "cactus" | "sweet_berry_bush" | "sting" => COLOR_THORN,
        "in_fire" | "on_fire" | "lava" | "hot_floor" | "fireball" | "unattributed_fireball"
        | "campfire" => COLOR_FIRE,
        "explosion" | "player_explosion" | "bad_respawn_point" => COLOR_EXPLOSION,
        "freeze" => COLOR_FREEZING,
        "wither" | "wither_skull" => COLOR_WITHER,
        "lightning_bolt" => COLOR_LIGHTNING,
        "drown" => COLOR_DROWNING,
        "magic" | "indirect_magic" => COLOR_MAGIC,
        _ => COLOR_GENERIC,
    }
}

/// Wrap angle in degrees into `[-180, 180)`.
pub fn wrap_degrees(mut deg: f32) -> f32 {
    deg %= 360.0;
    if deg >= 180.0 {
        deg -= 360.0;
    }
    if deg < -180.0 {
        deg += 360.0;
    }
    deg
}

/// Snap target dummy yaw rotation to 22.5-degree increments facing the placer.
/// Matches `TargetDummyItem.useOn`: `floor((wrap(yaw - 180) + 11.25) / 22.5) * 22.5`.
pub fn snap_dummy_yaw(player_yaw: f32) -> f32 {
    let wrapped = wrap_degrees(player_yaw - 180.0) as f64;
    ((wrapped + 11.25) / 22.5).floor() as f32 * 22.5
}

/// Parse an item's custom name into a custom max HP (`1..=9999`), matching `TargetDummyItem.useOn`.
pub fn parse_custom_max_health(name: &str) -> Option<u32> {
    let parsed: i64 = name.trim().parse().ok()?;
    if parsed >= MIN_CUSTOM_HP as i64 && parsed < (MAX_CUSTOM_HP as i64 + 1) {
        Some(parsed as u32)
    } else {
        None
    }
}

/// Compute redstone signal strength (1..=15) for a `minecraft:target` block beneath a dummy.
pub fn target_block_power(damage: f32, health: f32) -> i32 {
    if health <= 0.0 || !damage.is_finite() || !health.is_finite() {
        return 1;
    }
    ((damage / health) * 15.0).clamp(1.0, 15.0) as i32
}

/// Compute experience points awarded on hit (`floor(damage * xp_per_damage)`).
pub fn xp_drop_amount(damage: f32, xp_per_damage: f32) -> u32 {
    if damage <= 0.0 || xp_per_damage <= 0.0 {
        return 0;
    }
    let raw = damage * xp_per_damage;
    if raw <= 0.0 || !raw.is_finite() {
        0
    } else {
        raw.floor().min(1_000_000.0) as u32
    }
}

/// Format a floating-point number with `.` separator and up to `max_decimals` digits,
/// stripping trailing zeros and decimal point (matching `DecimalFormat("#.#")` / `"#.##"`).
pub fn format_decimal(value: f32, max_decimals: usize) -> String {
    if !value.is_finite() {
        return "0".to_string();
    }
    let mut s = format!("{value:.max_decimals$}");
    if s.contains('.') {
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    if s == "-0" {
        "0".to_string()
    } else {
        s
    }
}

/// Format a damage/healing number readout matching upstream `DamageNumberParticle`.
pub fn format_damage_number(
    amount: f32,
    show_hearts: bool,
    crit_mult: Option<f32>,
    crit_mode: CritMode,
) -> String {
    let is_heal = amount < 0.0;
    let mut mag = amount.abs();
    if show_hearts {
        mag *= 0.5;
    }
    let num = format_decimal(mag, 2);
    if is_heal {
        format!("+{num}")
    } else if let Some(mult) = crit_mult
        && crit_mode == CritMode::ColorAndMultiplier
        && mult > 0.0
    {
        format!("{num} x{}", format_decimal(mult, 2))
    } else {
        num
    }
}

/// Format DPS/HPS action bar readout matching `message.dummmmmmy.double` / `single`.
pub fn format_combat_readout(name: &str, dps: f32, hps: f32) -> Option<String> {
    if dps > 0.0 && hps > 0.0 {
        Some(format!(
            "{name}: DPS: {} | HPS: {}",
            format_decimal(dps, 1),
            format_decimal(hps, 1)
        ))
    } else if dps > 0.0 {
        Some(format!("{name}: DPS: {}", format_decimal(dps, 1)))
    } else if hps > 0.0 {
        Some(format!("{name}: HPS: {}", format_decimal(hps, 1)))
    } else {
        None
    }
}

/// Determine whether a mob entity is scared by a scarecrow dummy.
pub fn can_be_scared_by_scarecrow(entity_id: &str, is_animal: bool, cfg: &DummyConfig) -> bool {
    if !cfg.scarecrow {
        return false;
    }
    let listed_in = |list: &[String]| {
        list.iter()
            .any(|entry| !entry.is_empty() && entry == entity_id)
    };
    (is_animal || listed_in(&cfg.mobs_whitelist)) && !listed_in(&cfg.mobs_blacklist)
}

/// True if two 3D points are within `radius` blocks (inclusive Euclidean distance).
pub fn is_within_radius(a: [f64; 3], b: [f64; 3], radius: f64) -> bool {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    dx * dx + dy * dy + dz * dz <= radius * radius
}

/// Actions emitted by a single tick of `DummyState::tick`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DummyTickActions {
    /// Action bar DPS/HPS messages to send: `(player_uuid, message)`.
    pub dps_messages: Vec<(u128, String)>,
    /// True if the dummy should perform its 20-tick ground block support check.
    pub check_ground: bool,
    /// True if the dummy's health changed and should be written back to the entity.
    pub sync_health: Option<f32>,
    /// True if the boss bar should be updated to `(visible, progress_0_to_1)`.
    pub boss_bar: Option<(bool, f32)>,
    /// True if a `minecraft:target` block beneath the dummy should be reset to power 0.
    pub reset_target_block: bool,
    /// True if the nameplate should be cleared (combat ended / recharge finished).
    pub clear_nameplate: bool,
    /// Optional updated nameplate text.
    pub set_nameplate: Option<String>,
}

/// Result returned when recording a hit on a `DummyState`.
#[derive(Clone, Debug, PartialEq)]
pub struct HitOutcome {
    /// Formatted floating hit text (e.g. `"8"` or `"12 x1.5"`).
    pub display_text: String,
    /// RGB color matching `ClientConfigs` for the damage type.
    pub color: u32,
    /// Whether the hit was a critical strike.
    pub is_crit: bool,
    /// Experience points to drop at the dummy.
    pub xp_to_drop: u32,
    /// Target block redstone power (1..=15) if standing on one.
    pub target_power: i32,
    /// True when the target block pulse should be written (false while already scheduled, matching upstream).
    pub update_target_block: bool,
    /// New entity health to apply (`max_health` in infinite-health mode).
    pub new_health: f32,
    /// True if the hit depleted a boss-mode dummy and started recharging.
    pub started_recharge: bool,
}

/// Pure-Rust per-dummy simulation state.
#[derive(Clone, Debug)]
pub struct DummyState {
    pub entity_id: u32,
    pub dimension: String,
    pub pos: [f64; 3],
    pub sheared: bool,
    pub boss: bool,
    pub unbreakable: bool,
    pub has_shield: bool,
    pub mob_type: DummyMobType,
    pub max_health: f32,
    pub current_health: f32,
    pub health_recharge_timer: u32,
    pub shield_cooldown: u32,
    pub last_tick_damaged: Option<u64>,
    pub combat_start_tick: Option<u64>,
    pub total_damage: f32,
    pub total_healing: f32,
    pub animation_pos: f32,
    pub shake_amount: f32,
    pub pending_crit_mult: Option<f32>,
    pub damage_number_seq: u32,
    pub trackers: BTreeMap<u128, u32>,
    pub target_block_reset_tick: Option<u64>,
    pub custom_base_name: Option<String>,
    pub last_dps: f32,
    pub last_hps: f32,
    pub last_display_text: Option<String>,
    pub nameplate_dirty: bool,
    /// Last tick when the dummy was hit/healed (used to reset combat cleanly).
    pub last_combat_activity_tick: Option<u64>,
}

impl DummyState {
    /// Create a fresh dummy state with the given entity id, dimension, position, and max health.
    pub fn new(entity_id: u32, dimension: impl Into<String>, pos: [f64; 3], max_health: f32) -> Self {
        let hp = if max_health.is_finite() && max_health > 0.0 {
            max_health
        } else {
            DEFAULT_BOSS_HEALTH as f32
        };
        Self {
            entity_id,
            dimension: dimension.into(),
            pos,
            sheared: false,
            boss: false,
            unbreakable: false,
            has_shield: false,
            mob_type: DummyMobType::Undefined,
            max_health: hp,
            current_health: hp,
            health_recharge_timer: 0,
            shield_cooldown: 0,
            last_tick_damaged: None,
            combat_start_tick: None,
            total_damage: 0.0,
            total_healing: 0.0,
            animation_pos: 0.0,
            shake_amount: 0.0,
            pending_crit_mult: None,
            damage_number_seq: 0,
            trackers: BTreeMap::new(),
            target_block_reset_tick: None,
            custom_base_name: None,
            last_dps: 0.0,
            last_hps: 0.0,
            last_display_text: None,
            nameplate_dirty: false,
            last_combat_activity_tick: None,
        }
    }

    /// True while the dummy is recharging after a boss-mode defeat (invulnerable).
    pub fn is_recharging(&self) -> bool {
        self.health_recharge_timer > 0
    }

    /// True when the dummy keeps full health (not in boss mode, or no players attacking).
    pub fn has_infinite_health(&self) -> bool {
        !self.boss || self.trackers.is_empty()
    }

    /// True when the dummy can block using a shield.
    pub fn is_blocking(&self, has_shield_in_main_hand: bool) -> bool {
        self.shield_cooldown == 0 && has_shield_in_main_hand
    }

    /// Trigger shield disable cooldown (100 ticks).
    pub fn disable_shield(&mut self) {
        self.shield_cooldown = SHIELD_COOLDOWN_TICKS;
    }

    /// Display name used in DPS messages and boss bar.
    pub fn display_name(&self) -> &str {
        self.custom_base_name
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or("Target Dummy")
    }

    /// Register or refresh a player attacking this dummy (300-tick timeout).
    pub fn track_player(&mut self, player_uuid: u128) {
        self.trackers.insert(player_uuid, PLAYER_TRACK_TIMEOUT_TICKS);
    }

    /// Return current combat DPS/HPS given `current_tick`.
    pub fn current_rates(&self, current_tick: u64) -> (f32, f32) {
        let Some(start) = self.combat_start_tick else {
            return (0.0, 0.0);
        };
        let duration_ticks = current_tick.saturating_sub(start) as f32;
        let denom = duration_ticks / 20.0 + 1.0;
        (self.total_damage / denom, self.total_healing / denom)
    }

    /// Reset combat statistics and timers, restoring full health.
    pub fn reset(&mut self) {
        self.health_recharge_timer = 0;
        self.shield_cooldown = 0;
        self.last_tick_damaged = None;
        self.combat_start_tick = None;
        self.last_combat_activity_tick = None;
        self.total_damage = 0.0;
        self.total_healing = 0.0;
        self.animation_pos = 0.0;
        self.shake_amount = 0.0;
        self.pending_crit_mult = None;
        self.current_health = self.max_health;
        self.trackers.clear();
        self.last_dps = 0.0;
        self.last_hps = 0.0;
        self.last_display_text = None;
        self.nameplate_dirty = true;
    }

    /// Enter boss recharge state (160 ticks, ending the current fight).
    pub fn start_recharge(&mut self) {
        self.health_recharge_timer = HEALTH_RECHARGE_TICKS;
        self.current_health = 0.0;
        self.combat_start_tick = None;
        self.last_combat_activity_tick = None;
        for rem in self.trackers.values_mut() {
            *rem = 0;
        }
        self.nameplate_dirty = true;
    }

    /// Record a hit on the dummy at `current_tick`.
    /// Returns `None` if recharging or damage is non-positive/non-finite.
    pub fn record_hit(
        &mut self,
        current_tick: u64,
        damage: f32,
        damage_type: &str,
        crit_mult: Option<f32>,
        cfg: &DummyConfig,
    ) -> Option<HitOutcome> {
        if self.is_recharging() || !damage.is_finite() || damage <= 0.0 {
            return None;
        }
        let is_crit = crit_mult.is_some_and(|m| m > 0.0);
        if self.combat_start_tick.is_none() {
            self.combat_start_tick = Some(current_tick);
        }
        if self.last_tick_damaged != Some(current_tick) {
            self.animation_pos = 0.0;
        }
        self.animation_pos = (self.animation_pos + damage).min(MAX_ANIMATION_POS);
        self.last_tick_damaged = Some(current_tick);
        self.last_combat_activity_tick = Some(current_tick);
        self.total_damage += damage;
        self.damage_number_seq = self.damage_number_seq.wrapping_add(1);

        let health_for_target = self.current_health.max(1.0);
        let target_power = target_block_power(damage, health_for_target);
        let update_target_block = self.target_block_reset_tick.is_none();
        if update_target_block {
            self.target_block_reset_tick = Some(current_tick + TARGET_BLOCK_RESET_TICKS);
        }

        let xp_to_drop = xp_drop_amount(damage, cfg.xp_per_damage_on_hit);
        let color = damage_type_color(damage_type, is_crit, cfg.crit_mode);
        let display_text = format_damage_number(damage, cfg.show_hearts, crit_mult, cfg.crit_mode);
        self.last_display_text = Some(display_text.clone());

        let (dps, hps) = self.current_rates(current_tick);
        self.last_dps = dps;
        self.last_hps = hps;
        self.nameplate_dirty = true;

        let mut started_recharge = false;
        let new_health = if self.has_infinite_health() {
            self.max_health
        } else {
            let next = (self.current_health - damage).max(0.0);
            self.current_health = next;
            if next <= 0.0 {
                self.start_recharge();
                started_recharge = true;
            }
            next
        };

        Some(HitOutcome {
            display_text,
            color,
            is_crit,
            xp_to_drop,
            target_power,
            update_target_block,
            new_health,
            started_recharge,
        })
    }

    /// Record healing applied to the dummy at `current_tick`.
    pub fn record_heal(&mut self, current_tick: u64, amount: f32, cfg: &DummyConfig) -> Option<String> {
        if self.is_recharging() || !amount.is_finite() || amount <= 0.0 {
            return None;
        }
        if self.combat_start_tick.is_none() {
            self.combat_start_tick = Some(current_tick);
        }
        self.last_combat_activity_tick = Some(current_tick);
        self.total_healing += amount;
        if !self.has_infinite_health() {
            self.current_health = (self.current_health + amount).min(self.max_health);
        }
        let (dps, hps) = self.current_rates(current_tick);
        self.last_dps = dps;
        self.last_hps = hps;
        let text = format_damage_number(-amount, cfg.show_hearts, None, cfg.crit_mode);
        self.last_display_text = Some(text.clone());
        self.nameplate_dirty = true;
        Some(text)
    }

    /// Advance the dummy by one server tick.
    pub fn tick(&mut self, current_tick: u64, cfg: &DummyConfig) -> DummyTickActions {
        let mut actions = DummyTickActions::default();

        if self.shield_cooldown > 0 {
            self.shield_cooldown -= 1;
        }

        // Animation decay (kept server-side for inspection & state parity).
        if self.animation_pos > 0.0 {
            self.shake_amount += 1.0;
            self.animation_pos -= ANIMATION_DECAY_PER_TICK;
            if self.animation_pos <= 0.0 {
                self.animation_pos = 0.0;
                self.shake_amount = 0.0;
            }
        }

        // Periodic ground support check.
        if current_tick.is_multiple_of(GROUND_CHECK_INTERVAL_TICKS) {
            actions.check_ground = true;
        }

        // Target block redstone pulse reset.
        if let Some(reset_at) = self.target_block_reset_tick
            && current_tick >= reset_at
        {
            self.target_block_reset_tick = None;
            actions.reset_target_block = true;
        }

        // Boss recharge tick.
        if self.health_recharge_timer > 0 {
            self.health_recharge_timer -= 1;
            let step = self.max_health / HEALTH_RECHARGE_TICKS as f32;
            self.current_health = (self.current_health + step).min(self.max_health);
            actions.sync_health = Some(self.current_health);
            actions.boss_bar = Some((self.boss, (self.current_health / self.max_health).clamp(0.0, 1.0)));

            if self.health_recharge_timer == 0 {
                self.current_health = self.max_health;
                self.trackers.clear();
                self.total_damage = 0.0;
                self.total_healing = 0.0;
                self.last_dps = 0.0;
                self.last_hps = 0.0;
                self.last_display_text = None;
                actions.sync_health = Some(self.max_health);
                actions.boss_bar = Some((self.boss, 1.0));
                actions.clear_nameplate = true;
                self.nameplate_dirty = false;
            } else if self.nameplate_dirty {
                let pct = ((self.current_health / self.max_health) * 100.0).round() as i32;
                actions.set_nameplate = Some(format!("{} (Recharging {}%)", self.display_name(), pct));
                self.nameplate_dirty = false;
            }
            return actions;
        }

        // Active combat DPS/HPS tracking and timeout.
        if let Some(last_act) = self.last_combat_activity_tick {
            let in_combat = current_tick.saturating_sub(last_act) <= COMBAT_IDLE_TICKS;
            if in_combat {
                let (dps, hps) = self.current_rates(current_tick);
                self.last_dps = dps;
                self.last_hps = hps;

                let mut expired = Vec::new();
                let should_send_dynamic = self.last_tick_damaged.is_some_and(|t| t + 1 == current_tick);
                let readout = format_combat_readout(self.display_name(), dps, hps);

                for (&uuid, rem) in &mut self.trackers {
                    let finish_now = if *rem == 0 {
                        true
                    } else {
                        *rem -= 1;
                        *rem == 0
                    };
                    if finish_now {
                        expired.push(uuid);
                    }
                    let send = match cfg.dps_mode {
                        DpsMode::Off => false,
                        DpsMode::Dynamic => should_send_dynamic,
                        DpsMode::Static => finish_now,
                    };
                    if send
                        && let Some(ref line) = readout
                    {
                        actions.dps_messages.push((uuid, line.clone()));
                    }
                }
                for uuid in expired {
                    self.trackers.remove(&uuid);
                }
            } else {
                // Combat timed out: emit final Static DPS readout if configured and reset counters.
                let (dps, hps) = (self.last_dps, self.last_hps);
                if cfg.dps_mode == DpsMode::Static
                    && let Some(line) = format_combat_readout(self.display_name(), dps, hps)
                {
                    for &uuid in self.trackers.keys() {
                        actions.dps_messages.push((uuid, line.clone()));
                    }
                }
                self.combat_start_tick = None;
                self.last_combat_activity_tick = None;
                self.total_damage = 0.0;
                if self.trackers.is_empty() {
                    self.total_healing = 0.0;
                }
                self.last_display_text = None;
                actions.clear_nameplate = true;
                self.nameplate_dirty = false;
            }
        } else if !self.trackers.is_empty() {
            // Tick down player tracker timers even while idle.
            let mut expired = Vec::new();
            for (&uuid, rem) in &mut self.trackers {
                if *rem <= 1 {
                    expired.push(uuid);
                } else {
                    *rem -= 1;
                }
            }
            for uuid in expired {
                self.trackers.remove(&uuid);
            }
        }

        // Update floating nameplate when a new hit/heal occurred.
        if self.nameplate_dirty {
            if let Some(ref last) = self.last_display_text {
                if self.last_dps > 0.0 {
                    actions.set_nameplate = Some(format!(
                        "{last} | DPS: {}",
                        format_decimal(self.last_dps, 1)
                    ));
                } else {
                    actions.set_nameplate = Some(last.clone());
                }
            } else {
                actions.clear_nameplate = true;
            }
            self.nameplate_dirty = false;
        }

        // Keep boss bar in sync.
        if self.boss {
            actions.boss_bar = Some((true, (self.current_health / self.max_health).clamp(0.0, 1.0)));
        }

        actions
    }
}
