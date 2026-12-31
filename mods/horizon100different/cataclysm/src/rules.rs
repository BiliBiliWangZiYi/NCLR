//! Pure domain rules for L_Ender's Cataclysm 1.21.1 (`cataclysm`).
//!
//! Zero Horizon types — unit-tested directly in `tests/logic/`.
//! All numeric stats are extracted directly from `L_Ender's Cataclysm 1.21.1-3.33.jar`
//! (`CMCommonConfig`, `ModEffect`, `Entity` attribute builders, and `data/cataclysm/recipe/`).

use std::collections::BTreeMap;

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "cataclysm";

/// Check if an identifier matches Horizon's `[a-z0-9_.-:]` rules.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':')
        })
}

/// Strip an optional `cataclysm:` namespace prefix for lookups.
pub fn strip_ns(id: &str) -> &str {
    id.strip_prefix("cataclysm:").unwrap_or(id)
}

// ---------------------------------------------------------------------------
// Bosses & Exact Stats (from Entity attribute builders + CMCommonConfig)
// ---------------------------------------------------------------------------

/// All 8 main bosses and 4 minibosses registered by Cataclysm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BossKind {
    NetheriteMonstrosity,
    Ignis,
    AncientRemnant,
    Maledictus,
    TheLeviathan,
    TheHarbinger,
    Scylla,
    EnderGuardian,
    Clawdian,
    AmethystCrab,
    EnderGolem,
    IgnitedRevenant,
}

/// Static specification of a Cataclysm boss or miniboss.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BossSpec {
    pub kind: BossKind,
    pub id: &'static str,
    pub display_name: &'static str,
    pub max_health: f32,
    pub armor: f32,
    pub toughness: f32,
    pub attack_damage: f32,
    pub damage_cap: f32,
    pub dps_cap: f32,
    pub dps_limit_ticks: u64,
    pub range_cap: f32,
    pub structure_id: Option<&'static str>,
    pub dimension: &'static str,
    pub eye_id: Option<&'static str>,
    pub altar_block: Option<&'static str>,
    pub summon_item: Option<&'static str>,
    pub is_main_boss: bool,
    pub phase2_name: &'static str,
}

pub const BOSS_SPECS: &[BossSpec] = &[
    BossSpec {
        kind: BossKind::NetheriteMonstrosity,
        id: "cataclysm:netherite_monstrosity",
        display_name: "Netherite Monstrosity",
        max_health: 600.0,
        armor: 12.0,
        toughness: 5.0,
        attack_damage: 25.0,
        damage_cap: 25.0,
        dps_cap: 20.0,
        dps_limit_ticks: 20,
        range_cap: 18.0,
        structure_id: Some("cataclysm:soul_black_smith"),
        dimension: "minecraft:the_nether",
        eye_id: Some("cataclysm:monstrous_eye"),
        altar_block: Some("cataclysm:boss_respawner"),
        summon_item: Some("cataclysm:monstrous_eye"),
        is_main_boss: true,
        phase2_name: "Lava Frenzy",
    },
    BossSpec {
        kind: BossKind::Ignis,
        id: "cataclysm:ignis",
        display_name: "Ignis",
        max_health: 450.0,
        armor: 10.0,
        toughness: 0.0,
        attack_damage: 14.0,
        damage_cap: 20.0,
        dps_cap: 14.0,
        dps_limit_ticks: 20,
        range_cap: 15.0,
        structure_id: Some("cataclysm:burning_arena"),
        dimension: "minecraft:the_nether",
        eye_id: Some("cataclysm:flame_eye"),
        altar_block: Some("cataclysm:altar_of_fire"),
        summon_item: Some("cataclysm:burning_ashes"),
        is_main_boss: true,
        phase2_name: "Soul Fire",
    },
    BossSpec {
        kind: BossKind::AncientRemnant,
        id: "cataclysm:ancient_remnant",
        display_name: "Ancient Remnant",
        max_health: 450.0,
        armor: 12.0,
        toughness: 4.0,
        attack_damage: 25.0,
        damage_cap: 21.0,
        dps_cap: 14.0,
        dps_limit_ticks: 20,
        range_cap: 14.0,
        structure_id: Some("cataclysm:cursed_pyramid"),
        dimension: "minecraft:overworld",
        eye_id: Some("cataclysm:desert_eye"),
        altar_block: None,
        summon_item: Some("cataclysm:necklace_of_the_desert"),
        is_main_boss: true,
        phase2_name: "Cursed Sandstorm",
    },
    BossSpec {
        kind: BossKind::Maledictus,
        id: "cataclysm:maledictus",
        display_name: "Maledictus",
        max_health: 420.0,
        armor: 10.0,
        toughness: 0.0,
        attack_damage: 13.0,
        damage_cap: 20.0,
        dps_cap: 13.0,
        dps_limit_ticks: 20,
        range_cap: 14.0,
        structure_id: Some("cataclysm:frosted_prison"),
        dimension: "minecraft:overworld",
        eye_id: Some("cataclysm:cursed_eye"),
        altar_block: Some("cataclysm:cursed_tombstone"),
        summon_item: Some("cataclysm:cursed_eye"),
        is_main_boss: true,
        phase2_name: "Phantom Enrage",
    },
    BossSpec {
        kind: BossKind::TheLeviathan,
        id: "cataclysm:the_leviathan",
        display_name: "The Leviathan",
        max_health: 400.0,
        armor: 10.0,
        toughness: 0.0,
        attack_damage: 15.0,
        damage_cap: 20.0,
        dps_cap: 15.0,
        dps_limit_ticks: 20,
        range_cap: 38.0,
        structure_id: Some("cataclysm:sunken_city"),
        dimension: "minecraft:overworld",
        eye_id: Some("cataclysm:abyss_eye"),
        altar_block: Some("cataclysm:altar_of_abyss"),
        summon_item: Some("cataclysm:abyssal_sacrifice"),
        is_main_boss: true,
        phase2_name: "Abyssal Rift",
    },
    BossSpec {
        kind: BossKind::TheHarbinger,
        id: "cataclysm:the_harbinger",
        display_name: "The Harbinger",
        max_health: 390.0,
        armor: 12.0,
        toughness: 0.0,
        attack_damage: 9.0,
        damage_cap: 22.0,
        dps_cap: 14.0,
        dps_limit_ticks: 20,
        range_cap: 35.0,
        structure_id: Some("cataclysm:ancient_factory"),
        dimension: "minecraft:overworld",
        eye_id: Some("cataclysm:mech_eye"),
        altar_block: None,
        summon_item: Some("cataclysm:witherite_ingot"),
        is_main_boss: true,
        phase2_name: "Laser Overcharge",
    },
    BossSpec {
        kind: BossKind::Scylla,
        id: "cataclysm:scylla",
        display_name: "Scylla",
        max_health: 390.0,
        armor: 12.0,
        toughness: 0.0,
        attack_damage: 18.0,
        damage_cap: 21.0,
        dps_cap: 13.0,
        dps_limit_ticks: 20,
        range_cap: 12.0,
        structure_id: Some("cataclysm:acropolis"),
        dimension: "minecraft:overworld",
        eye_id: Some("cataclysm:storm_eye"),
        altar_block: None,
        summon_item: Some("cataclysm:storm_eye"),
        is_main_boss: true,
        phase2_name: "Tempest Fury",
    },
    BossSpec {
        kind: BossKind::EnderGuardian,
        id: "cataclysm:ender_guardian",
        display_name: "Ender Guardian",
        max_health: 333.0,
        armor: 20.0,
        toughness: 0.0,
        attack_damage: 16.0,
        damage_cap: 22.0,
        dps_cap: 13.0,
        dps_limit_ticks: 20,
        range_cap: 12.0,
        structure_id: Some("cataclysm:ruined_citadel"),
        dimension: "minecraft:the_end",
        eye_id: Some("cataclysm:void_eye"),
        altar_block: Some("cataclysm:altar_of_void"),
        summon_item: Some("cataclysm:void_core"),
        is_main_boss: true,
        phase2_name: "Void Unbound",
    },
    BossSpec {
        kind: BossKind::Clawdian,
        id: "cataclysm:clawdian",
        display_name: "Clawdian",
        max_health: 225.0,
        armor: 12.0,
        toughness: 3.0,
        attack_damage: 16.0,
        damage_cap: 21.0,
        dps_cap: 12.0,
        dps_limit_ticks: 20,
        range_cap: 12.0,
        structure_id: Some("cataclysm:acropolis"),
        dimension: "minecraft:overworld",
        eye_id: None,
        altar_block: None,
        summon_item: None,
        is_main_boss: false,
        phase2_name: "Shell Break",
    },
    BossSpec {
        kind: BossKind::AmethystCrab,
        id: "cataclysm:amethyst_crab",
        display_name: "Amethyst Crab",
        max_health: 200.0,
        armor: 10.0,
        toughness: 0.0,
        attack_damage: 13.0,
        damage_cap: 999_999.0,
        dps_cap: 999_999.0,
        dps_limit_ticks: 20,
        range_cap: 999.0,
        structure_id: None,
        dimension: "minecraft:overworld",
        eye_id: None,
        altar_block: None,
        summon_item: None,
        is_main_boss: false,
        phase2_name: "Crystal Tremor",
    },
    BossSpec {
        kind: BossKind::EnderGolem,
        id: "cataclysm:ender_golem",
        display_name: "Ender Golem",
        max_health: 150.0,
        armor: 12.0,
        toughness: 0.0,
        attack_damage: 10.0,
        damage_cap: 999_999.0,
        dps_cap: 999_999.0,
        dps_limit_ticks: 20,
        range_cap: 8.0,
        structure_id: Some("cataclysm:ruined_citadel"),
        dimension: "minecraft:the_end",
        eye_id: None,
        altar_block: None,
        summon_item: None,
        is_main_boss: false,
        phase2_name: "Rune Surge",
    },
    BossSpec {
        kind: BossKind::IgnitedRevenant,
        id: "cataclysm:ignited_revenant",
        display_name: "Ignited Revenant",
        max_health: 80.0,
        armor: 12.0,
        toughness: 0.0,
        attack_damage: 6.0,
        damage_cap: 999_999.0,
        dps_cap: 999_999.0,
        dps_limit_ticks: 20,
        range_cap: 999.0,
        structure_id: Some("cataclysm:burning_arena"),
        dimension: "minecraft:the_nether",
        eye_id: None,
        altar_block: None,
        summon_item: None,
        is_main_boss: false,
        phase2_name: "Ashen Guard",
    },
];

/// Look up a boss specification by entity id (with or without `cataclysm:` prefix).
pub fn boss_spec_by_id(id: &str) -> Option<&'static BossSpec> {
    let bare = strip_ns(id);
    BOSS_SPECS.iter().find(|s| strip_ns(s.id) == bare)
}

/// Look up a boss specification by eye item id.
pub fn boss_spec_by_eye(eye_id: &str) -> Option<&'static BossSpec> {
    let bare = strip_ns(eye_id);
    BOSS_SPECS
        .iter()
        .find(|s| s.eye_id.map(strip_ns) == Some(bare))
}

/// Damage types that bypass Cataclysm boss damage/DPS caps.
pub fn bypasses_boss_cap(damage_type: &str) -> bool {
    matches!(
        damage_type,
        "minecraft:out_of_world" | "minecraft:generic_kill" | "out_of_world" | "generic_kill"
    )
}

// ---------------------------------------------------------------------------
// Damage Cap + Rolling DPS Cap + Phase Transition State Machine
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
struct BossTrack {
    hits: Vec<(u64, f32)>,
    phase2_triggered: bool,
    last_tick: u64,
}

/// Outcome of passing an incoming hit through Cataclysm's boss limiter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DamageDecision {
    pub final_damage: f32,
    pub hit_capped: bool,
    pub dps_capped: bool,
    pub range_reduced: bool,
    pub entered_phase2: bool,
}

/// Tracks per-boss rolling DPS windows and phase transitions (deterministic `BTreeMap`).
#[derive(Debug, Clone, Default)]
pub struct DamageLimiter {
    tracks: BTreeMap<i32, BossTrack>,
}

impl DamageLimiter {
    pub fn new() -> Self {
        Self::default()
    }

    /// Active tracked boss entity count.
    pub fn tracked_count(&self) -> usize {
        self.tracks.len()
    }

    /// Check whether a boss entity has already entered phase 2.
    pub fn is_phase2(&self, entity_id: i32) -> bool {
        self.tracks
            .get(&entity_id)
            .is_some_and(|t| t.phase2_triggered)
    }

    /// Remove tracking data when a boss dies or leaves.
    pub fn clear_boss(&mut self, entity_id: i32) {
        self.tracks.remove(&entity_id);
    }

    /// Prune boss records idle for more than `max_idle_ticks` (default e.g. 6000 = 5 min).
    pub fn prune_stale(&mut self, now_tick: u64, max_idle_ticks: u64) {
        self.tracks
            .retain(|_, t| now_tick.saturating_sub(t.last_tick) <= max_idle_ticks);
    }

    /// Apply per-hit `damage_cap`, sliding `dps_limit_ticks` `dps_cap`, and `range_cap` check.
    ///
    /// Also checks whether the remaining health triggers the boss's 50% HP phase-2 transition.
    pub fn evaluate_hit(
        &mut self,
        entity_id: i32,
        spec: &BossSpec,
        incoming_damage: f32,
        damage_type: &str,
        distance: Option<f32>,
        current_health: f32,
        max_health: f32,
        now_tick: u64,
    ) -> DamageDecision {
        if incoming_damage <= 0.0 || bypasses_boss_cap(damage_type) {
            return DamageDecision {
                final_damage: incoming_damage.max(0.0),
                hit_capped: false,
                dps_capped: false,
                range_reduced: false,
                entered_phase2: false,
            };
        }

        let track = self.tracks.entry(entity_id).or_default();
        track.last_tick = now_tick;
        track
            .hits
            .retain(|&(tick, _)| now_tick.saturating_sub(tick) < spec.dps_limit_ticks);

        let mut dmg = incoming_damage;
        let mut range_reduced = false;
        let mut hit_capped = false;
        let mut dps_capped = false;

        // Range cap check: hits from beyond range_cap are reduced by 50% before caps.
        if let Some(d) = distance {
            if d > spec.range_cap {
                dmg *= 0.5;
                range_reduced = true;
            }
        }

        // Per-hit cap.
        if dmg > spec.damage_cap {
            dmg = spec.damage_cap;
            hit_capped = true;
        }

        // Sliding DPS window cap.
        let recent_total: f32 = track.hits.iter().map(|&(_, a)| a).sum();
        let remaining_budget = (spec.dps_cap - recent_total).max(0.0);
        if dmg > remaining_budget {
            dmg = remaining_budget;
            dps_capped = true;
        }

        if dmg > 0.0 {
            track.hits.push((now_tick, dmg));
        }

        let hp_after = (current_health - dmg).max(0.0);
        let threshold = max_health.max(1.0) * 0.5;
        let entered_phase2 = !track.phase2_triggered && hp_after > 0.0 && hp_after <= threshold;
        if entered_phase2 {
            track.phase2_triggered = true;
        }

        DamageDecision {
            final_damage: dmg,
            hit_capped,
            dps_capped,
            range_reduced,
            entered_phase2,
        }
    }

    /// Check phase-2 transition using observed post-hit health (used in `living_damage_post`).
    pub fn check_phase2_post(&mut self, entity_id: i32, health: f32, max_health: f32) -> bool {
        let track = self.tracks.entry(entity_id).or_default();
        if !track.phase2_triggered && health > 0.0 && health <= max_health.max(1.0) * 0.5 {
            track.phase2_triggered = true;
            true
        } else {
            false
        }
    }
}

// ---------------------------------------------------------------------------
// 12 Status Effects (exact colors/categories/modifiers from javap)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StatusEffectKind {
    Monstrous,
    BlazingBrand,
    Stun,
    AbyssalBurn,
    BoneFracture,
    AbyssalFear,
    AbyssalCurse,
    BlessingOfAmethyst,
    CurseOfDesert,
    GhostForm,
    GhostSickness,
    Wetness,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EffectSpec {
    pub kind: StatusEffectKind,
    pub id: &'static str,
    pub beneficial: bool,
    pub color: u32,
    pub dot_interval_ticks: u64,
    pub base_dot_damage: f32,
    pub blocks_heal: bool,
    pub heal_multiplier: f32,
    pub armor_mult_per_level: f32,
}

pub const EFFECT_SPECS: &[EffectSpec] = &[
    EffectSpec {
        kind: StatusEffectKind::Monstrous,
        id: "cataclysm:monstrous",
        beneficial: true,
        color: 8_803_127,
        dot_interval_ticks: 0,
        base_dot_damage: 0.0,
        blocks_heal: false,
        heal_multiplier: 1.0,
        armor_mult_per_level: 0.0,
    },
    EffectSpec {
        kind: StatusEffectKind::BlazingBrand,
        id: "cataclysm:blazing_brand",
        beneficial: false,
        color: 14_423_100,
        dot_interval_ticks: 0,
        base_dot_damage: 0.0,
        blocks_heal: false,
        heal_multiplier: 1.0,
        armor_mult_per_level: -0.20,
    },
    EffectSpec {
        kind: StatusEffectKind::Stun,
        id: "cataclysm:stun",
        beneficial: false,
        color: 16_747_520,
        dot_interval_ticks: 0,
        base_dot_damage: 0.0,
        blocks_heal: false,
        heal_multiplier: 1.0,
        armor_mult_per_level: 0.0,
    },
    EffectSpec {
        kind: StatusEffectKind::AbyssalBurn,
        id: "cataclysm:abyssal_burn",
        beneficial: false,
        color: 6_619_391,
        dot_interval_ticks: 20,
        base_dot_damage: 2.0,
        blocks_heal: false,
        heal_multiplier: 1.0,
        armor_mult_per_level: 0.0,
    },
    EffectSpec {
        kind: StatusEffectKind::BoneFracture,
        id: "cataclysm:bone_fracture",
        beneficial: false,
        color: 11_381_677,
        dot_interval_ticks: 0,
        base_dot_damage: 0.0,
        blocks_heal: false,
        heal_multiplier: 1.0,
        armor_mult_per_level: 0.0,
    },
    EffectSpec {
        kind: StatusEffectKind::AbyssalFear,
        id: "cataclysm:abyssal_fear",
        beneficial: false,
        color: 7_609_087,
        dot_interval_ticks: 0,
        base_dot_damage: 0.0,
        blocks_heal: false,
        heal_multiplier: 1.0,
        armor_mult_per_level: 0.0,
    },
    EffectSpec {
        kind: StatusEffectKind::AbyssalCurse,
        id: "cataclysm:abyssal_curse",
        beneficial: false,
        color: 9_060_095,
        dot_interval_ticks: 40,
        base_dot_damage: 1.5,
        blocks_heal: false,
        heal_multiplier: 0.65,
        armor_mult_per_level: 0.0,
    },
    EffectSpec {
        kind: StatusEffectKind::BlessingOfAmethyst,
        id: "cataclysm:blessing_of_amethyst",
        beneficial: true,
        color: 16_698_342,
        dot_interval_ticks: 0,
        base_dot_damage: 0.0,
        blocks_heal: false,
        heal_multiplier: 1.25,
        armor_mult_per_level: 0.0,
    },
    EffectSpec {
        kind: StatusEffectKind::CurseOfDesert,
        id: "cataclysm:curse_of_desert",
        beneficial: false,
        color: 16_773_835,
        dot_interval_ticks: 30,
        base_dot_damage: 1.0,
        blocks_heal: false,
        heal_multiplier: 0.85,
        armor_mult_per_level: 0.0,
    },
    EffectSpec {
        kind: StatusEffectKind::GhostForm,
        id: "cataclysm:ghost_form",
        beneficial: true,
        color: 3_789_490,
        dot_interval_ticks: 0,
        base_dot_damage: 0.0,
        blocks_heal: false,
        heal_multiplier: 1.0,
        armor_mult_per_level: 0.0,
    },
    EffectSpec {
        kind: StatusEffectKind::GhostSickness,
        id: "cataclysm:ghost_sickness",
        beneficial: false,
        color: 9_722_673,
        dot_interval_ticks: 40,
        base_dot_damage: 1.5,
        blocks_heal: true,
        heal_multiplier: 0.0,
        armor_mult_per_level: 0.0,
    },
    EffectSpec {
        kind: StatusEffectKind::Wetness,
        id: "cataclysm:wetness",
        beneficial: false,
        color: 5_928_654,
        dot_interval_ticks: 0,
        base_dot_damage: 0.0,
        blocks_heal: false,
        heal_multiplier: 1.0,
        armor_mult_per_level: 0.0,
    },
];

pub fn effect_spec(kind: StatusEffectKind) -> &'static EffectSpec {
    EFFECT_SPECS
        .iter()
        .find(|e| e.kind == kind)
        .expect("all StatusEffectKind variants are in EFFECT_SPECS")
}

pub fn effect_spec_by_id(id: &str) -> Option<&'static EffectSpec> {
    let bare = strip_ns(id);
    EFFECT_SPECS.iter().find(|e| strip_ns(e.id) == bare)
}

/// Compute periodic DoT damage for an effect tick (0.0 when the effect is non-DoT).
pub fn effect_dot_damage(kind: StatusEffectKind, amplifier: u8) -> f32 {
    let spec = effect_spec(kind);
    if spec.base_dot_damage <= 0.0 {
        return 0.0;
    }
    let scale = 1.0 + 0.5 * f32::from(amplifier.min(4));
    (spec.base_dot_damage * scale).min(8.0)
}

/// Compute Ignis lifesteal amount when hitting a target bearing `blazing_brand`.
pub fn ignis_lifesteal(damage_dealt: f32, brand_amplifier: u8, healing_multiplier: f32) -> f32 {
    let stack = f32::from(brand_amplifier.min(4) + 1);
    (damage_dealt * 0.12 * stack * healing_multiplier).max(0.0)
}

/// Compute modified healing amount under Cataclysm status effects.
pub fn modify_healing(
    amount: f32,
    has_ghost_sickness: bool,
    has_abyssal_curse: bool,
    has_curse_of_desert: bool,
    has_amethyst_blessing: bool,
) -> f32 {
    if amount <= 0.0 || has_ghost_sickness {
        return 0.0;
    }
    let mut mult = 1.0_f32;
    if has_abyssal_curse {
        mult *= 0.65;
    }
    if has_curse_of_desert {
        mult *= 0.85;
    }
    if has_amethyst_blessing {
        mult *= 1.25;
    }
    amount * mult
}

// ---------------------------------------------------------------------------
// Weapons (exact javap values from CMCommonConfig)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeaponSpec {
    pub id: &'static str,
    pub display_name: &'static str,
    pub attack_damage: f32,
    pub attack_speed: f32,
    pub cooldown_ticks: u64,
    pub ability_name: &'static str,
    pub ability_damage: f32,
    pub ability_radius: f32,
    pub on_hit_effect: Option<StatusEffectKind>,
    pub effect_duration_ticks: i32,
    pub effect_amplifier: u8,
}

pub const WEAPON_SPECS: &[WeaponSpec] = &[
    WeaponSpec {
        id: "cataclysm:the_incinerator",
        display_name: "The Incinerator",
        attack_damage: 14.0,
        attack_speed: 1.4,
        cooldown_ticks: 400,
        ability_name: "Flame Strike",
        ability_damage: 14.0,
        ability_radius: 6.0,
        on_hit_effect: Some(StatusEffectKind::BlazingBrand),
        effect_duration_ticks: 160,
        effect_amplifier: 1,
    },
    WeaponSpec {
        id: "cataclysm:soul_render",
        display_name: "Soul Render",
        attack_damage: 15.0,
        attack_speed: 1.05,
        cooldown_ticks: 100,
        ability_name: "Phantom Halberd",
        ability_damage: 12.0,
        ability_radius: 5.5,
        on_hit_effect: Some(StatusEffectKind::GhostSickness),
        effect_duration_ticks: 100,
        effect_amplifier: 0,
    },
    WeaponSpec {
        id: "cataclysm:the_annihilator",
        display_name: "The Annihilator",
        attack_damage: 8.5,
        attack_speed: 1.6,
        cooldown_ticks: 120,
        ability_name: "Earthshock Slam",
        ability_damage: 10.0,
        ability_radius: 4.5,
        on_hit_effect: Some(StatusEffectKind::Stun),
        effect_duration_ticks: 40,
        effect_amplifier: 0,
    },
    WeaponSpec {
        id: "cataclysm:the_immolator",
        display_name: "The Immolator",
        attack_damage: 8.5,
        attack_speed: 1.6,
        cooldown_ticks: 250,
        ability_name: "Blazing Shockwave",
        ability_damage: 14.0,
        ability_radius: 6.0,
        on_hit_effect: Some(StatusEffectKind::BlazingBrand),
        effect_duration_ticks: 140,
        effect_amplifier: 1,
    },
    WeaponSpec {
        id: "cataclysm:infernal_forge",
        display_name: "Infernal Forge",
        attack_damage: 13.0,
        attack_speed: 0.9,
        cooldown_ticks: 80,
        ability_name: "Earth Tremor",
        ability_damage: 11.0,
        ability_radius: 5.0,
        on_hit_effect: Some(StatusEffectKind::BoneFracture),
        effect_duration_ticks: 80,
        effect_amplifier: 0,
    },
    WeaponSpec {
        id: "cataclysm:void_forge",
        display_name: "Void Forge",
        attack_damage: 13.0,
        attack_speed: 0.9,
        cooldown_ticks: 100,
        ability_name: "Void Rune Eruption",
        ability_damage: 7.0,
        ability_radius: 6.0,
        on_hit_effect: Some(StatusEffectKind::AbyssalFear),
        effect_duration_ticks: 80,
        effect_amplifier: 0,
    },
    WeaponSpec {
        id: "cataclysm:gauntlet_of_guard",
        display_name: "Gauntlet of Guard",
        attack_damage: 11.0,
        attack_speed: 1.6,
        cooldown_ticks: 60,
        ability_name: "Gravity Pull",
        ability_damage: 8.0,
        ability_radius: 6.0,
        on_hit_effect: None,
        effect_duration_ticks: 0,
        effect_amplifier: 0,
    },
    WeaponSpec {
        id: "cataclysm:gauntlet_of_bulwark",
        display_name: "Gauntlet of Bulwark",
        attack_damage: 11.0,
        attack_speed: 1.6,
        cooldown_ticks: 80,
        ability_name: "Flame Charge",
        ability_damage: 10.0,
        ability_radius: 5.0,
        on_hit_effect: Some(StatusEffectKind::BlazingBrand),
        effect_duration_ticks: 100,
        effect_amplifier: 0,
    },
    WeaponSpec {
        id: "cataclysm:gauntlet_of_maelstrom",
        display_name: "Gauntlet of Maelstrom",
        attack_damage: 11.0,
        attack_speed: 1.6,
        cooldown_ticks: 180,
        ability_name: "Sandstorm Vortex",
        ability_damage: 9.0,
        ability_radius: 6.5,
        on_hit_effect: Some(StatusEffectKind::CurseOfDesert),
        effect_duration_ticks: 120,
        effect_amplifier: 0,
    },
    WeaponSpec {
        id: "cataclysm:tidal_claws",
        display_name: "Tidal Claws",
        attack_damage: 8.0,
        attack_speed: 1.6,
        cooldown_ticks: 60,
        ability_name: "Abyssal Hook",
        ability_damage: 8.0,
        ability_radius: 5.0,
        on_hit_effect: Some(StatusEffectKind::Wetness),
        effect_duration_ticks: 120,
        effect_amplifier: 0,
    },
    WeaponSpec {
        id: "cataclysm:meat_shredder",
        display_name: "Meat Shredder",
        attack_damage: 8.5,
        attack_speed: 1.4,
        cooldown_ticks: 40,
        ability_name: "Sawblade Rend",
        ability_damage: 9.0,
        ability_radius: 3.5,
        on_hit_effect: Some(StatusEffectKind::BoneFracture),
        effect_duration_ticks: 60,
        effect_amplifier: 0,
    },
    WeaponSpec {
        id: "cataclysm:astrape",
        display_name: "Astrape",
        attack_damage: 10.5,
        attack_speed: 1.4,
        cooldown_ticks: 60,
        ability_name: "Lightning Spear",
        ability_damage: 11.0,
        ability_radius: 4.5,
        on_hit_effect: Some(StatusEffectKind::Wetness),
        effect_duration_ticks: 80,
        effect_amplifier: 0,
    },
    WeaponSpec {
        id: "cataclysm:ceraunus",
        display_name: "Ceraunus",
        attack_damage: 16.0,
        attack_speed: 0.7,
        cooldown_ticks: 150,
        ability_name: "Stormbringer Wave",
        ability_damage: 6.0,
        ability_radius: 6.5,
        on_hit_effect: Some(StatusEffectKind::Stun),
        effect_duration_ticks: 50,
        effect_amplifier: 0,
    },
    WeaponSpec {
        id: "cataclysm:brontes",
        display_name: "Brontes",
        attack_damage: 13.0,
        attack_speed: 0.9,
        cooldown_ticks: 120,
        ability_name: "Thunder Quake",
        ability_damage: 10.0,
        ability_radius: 6.5,
        on_hit_effect: Some(StatusEffectKind::Stun),
        effect_duration_ticks: 40,
        effect_amplifier: 0,
    },
    WeaponSpec {
        id: "cataclysm:ancient_spear",
        display_name: "Ancient Spear",
        attack_damage: 9.5,
        attack_speed: 1.4,
        cooldown_ticks: 80,
        ability_name: "Desert Lance",
        ability_damage: 6.0,
        ability_radius: 5.0,
        on_hit_effect: Some(StatusEffectKind::CurseOfDesert),
        effect_duration_ticks: 100,
        effect_amplifier: 0,
    },
    WeaponSpec {
        id: "cataclysm:bulwark_of_the_flame",
        display_name: "Bulwark of the Flame",
        attack_damage: 6.0,
        attack_speed: 1.2,
        cooldown_ticks: 80,
        ability_name: "Flame Bash",
        ability_damage: 7.0,
        ability_radius: 3.5,
        on_hit_effect: Some(StatusEffectKind::BlazingBrand),
        effect_duration_ticks: 100,
        effect_amplifier: 0,
    },
];

pub fn weapon_spec_by_id(id: &str) -> Option<&'static WeaponSpec> {
    let bare = strip_ns(id);
    WEAPON_SPECS.iter().find(|w| strip_ns(w.id) == bare)
}

// ---------------------------------------------------------------------------
// Weapon Fusion & Amethyst Blessing Recipes (exact 8+1 from data/cataclysm/recipe/)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FusionRecipe {
    pub base: &'static str,
    pub addition: &'static str,
    pub result: &'static str,
}

pub const FUSION_RECIPES: &[FusionRecipe] = &[
    FusionRecipe {
        base: "cataclysm:infernal_forge",
        addition: "cataclysm:astrape",
        result: "cataclysm:brontes",
    },
    FusionRecipe {
        base: "cataclysm:gauntlet_of_guard",
        addition: "cataclysm:bulwark_of_the_flame",
        result: "cataclysm:gauntlet_of_bulwark",
    },
    FusionRecipe {
        base: "cataclysm:gauntlet_of_guard",
        addition: "cataclysm:sandstorm_in_a_bottle",
        result: "cataclysm:gauntlet_of_maelstrom",
    },
    FusionRecipe {
        base: "cataclysm:ignitium_chestplate",
        addition: "minecraft:elytra",
        result: "cataclysm:ignitium_elytra_chestplate",
    },
    FusionRecipe {
        base: "cataclysm:the_annihilator",
        addition: "cataclysm:ignitium_ingot",
        result: "cataclysm:the_immolator",
    },
    FusionRecipe {
        base: "cataclysm:wither_assault_shoulder_weapon",
        addition: "cataclysm:void_core",
        result: "cataclysm:void_assault_shoulder_weapon",
    },
    FusionRecipe {
        base: "cataclysm:infernal_forge",
        addition: "cataclysm:void_core",
        result: "cataclysm:void_forge",
    },
    FusionRecipe {
        base: "cataclysm:cursed_bow",
        addition: "cataclysm:sandstorm_in_a_bottle",
        result: "cataclysm:wrath_of_the_desert",
    },
];

/// Match a Mechanical Fusion Anvil recipe in either (main, off) or (off, main) order.
pub fn match_fusion(first: &str, second: &str) -> Option<(&'static FusionRecipe, bool)> {
    for r in FUSION_RECIPES {
        if r.base == first && r.addition == second {
            return Some((r, false));
        }
        if r.base == second && r.addition == first {
            return Some((r, true));
        }
    }
    None
}

/// Duration in ticks for `cataclysm:amethyst_bless` (`data/cataclysm/recipe/amethyst_bless/`).
pub const AMETHYST_BLESS_TICKS: u64 = 120;

/// Match an Altar of Amethyst blessing recipe.
pub fn match_amethyst_bless(item_id: &str) -> Option<(&'static str, u64)> {
    if strip_ns(item_id) == "amethyst_crab_meat" {
        Some(("cataclysm:blessed_amethyst_crab_meat", AMETHYST_BLESS_TICKS))
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Altar / Functional Block Interactions
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AltarAction {
    SummonBoss(BossKind),
    StartBlessing { output: &'static str, ticks: u64 },
    FuseWeapon { recipe: &'static FusionRecipe, swapped: bool },
    UnlockDoorOfSeal,
    TriggerEmp,
    Reject { reason: &'static str },
}

/// Resolve right-clicking a Cataclysm altar/station block with mainhand/offhand items.
pub fn resolve_station_interaction(
    block_id: &str,
    mainhand: &str,
    offhand: &str,
) -> Option<AltarAction> {
    match strip_ns(block_id) {
        "altar_of_fire" => {
            if strip_ns(mainhand) == "burning_ashes" {
                Some(AltarAction::SummonBoss(BossKind::Ignis))
            } else {
                Some(AltarAction::Reject {
                    reason: "Offer Burning Ashes to awaken Ignis.",
                })
            }
        }
        "altar_of_abyss" => {
            if strip_ns(mainhand) == "abyssal_sacrifice" {
                Some(AltarAction::SummonBoss(BossKind::TheLeviathan))
            } else {
                Some(AltarAction::Reject {
                    reason: "Offer an Abyssal Sacrifice to summon The Leviathan.",
                })
            }
        }
        "altar_of_void" => {
            if matches!(strip_ns(mainhand), "void_core" | "void_eye") {
                Some(AltarAction::SummonBoss(BossKind::EnderGuardian))
            } else {
                Some(AltarAction::Reject {
                    reason: "Offer a Void Core or Void Eye to summon the Ender Guardian.",
                })
            }
        }
        "cursed_tombstone" => {
            if strip_ns(mainhand) == "cursed_eye" {
                Some(AltarAction::SummonBoss(BossKind::Maledictus))
            } else {
                Some(AltarAction::Reject {
                    reason: "Use a Cursed Eye to awaken Maledictus.",
                })
            }
        }
        "boss_respawner" => {
            if let Some(spec) = boss_spec_by_eye(mainhand) {
                Some(AltarAction::SummonBoss(spec.kind))
            } else {
                Some(AltarAction::Reject {
                    reason: "Present a Cataclysm Boss Eye to respawn its guardian.",
                })
            }
        }
        "altar_of_amethyst" => {
            if let Some((out, ticks)) = match_amethyst_bless(mainhand) {
                Some(AltarAction::StartBlessing { output: out, ticks })
            } else {
                Some(AltarAction::Reject {
                    reason: "Place Amethyst Crab Meat on the Altar of Amethyst to bless it.",
                })
            }
        }
        "mechanical_fusion_anvil" => {
            if let Some((recipe, swapped)) = match_fusion(mainhand, offhand) {
                Some(AltarAction::FuseWeapon { recipe, swapped })
            } else {
                Some(AltarAction::Reject {
                    reason: "Hold a base weapon and its fusion catalyst in mainhand and offhand.",
                })
            }
        }
        "door_of_seal" => {
            if strip_ns(mainhand) == "strange_key" {
                Some(AltarAction::UnlockDoorOfSeal)
            } else {
                Some(AltarAction::Reject {
                    reason: "The Door of Seal requires a Strange Key.",
                })
            }
        }
        "emp" => Some(AltarAction::TriggerEmp),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Active Amethyst Blessing Jobs & Cooldowns
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlessingJob {
    pub dimension: String,
    pub pos: [i32; 3],
    pub output: &'static str,
    pub finish_tick: u64,
    pub owner: u128,
}

#[derive(Debug, Clone, Default)]
pub struct BlessingQueue {
    jobs: Vec<BlessingJob>,
}

impl BlessingQueue {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_busy(&self, pos: [i32; 3]) -> bool {
        self.jobs.iter().any(|j| j.pos == pos)
    }

    pub fn start(
        &mut self,
        dimension: impl Into<String>,
        pos: [i32; 3],
        output: &'static str,
        owner: u128,
        now_tick: u64,
        duration: u64,
    ) -> bool {
        if self.is_busy(pos) {
            return false;
        }
        self.jobs.push(BlessingJob {
            dimension: dimension.into(),
            pos,
            output,
            finish_tick: now_tick.saturating_add(duration),
            owner,
        });
        true
    }

    pub fn pop_finished(&mut self, now_tick: u64) -> Vec<BlessingJob> {
        let mut ready = Vec::new();
        let mut pending = Vec::new();
        for j in self.jobs.drain(..) {
            if j.finish_tick <= now_tick {
                ready.push(j);
            } else {
                pending.push(j);
            }
        }
        self.jobs = pending;
        ready
    }

    pub fn len(&self) -> usize {
        self.jobs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.jobs.is_empty()
    }
}

/// Deterministic per-player, per-ability cooldown tracker.
#[derive(Debug, Clone, Default)]
pub struct CooldownTracker {
    entries: BTreeMap<(u128, String), u64>,
}

impl CooldownTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn remaining(&self, player: u128, key: &str, now_tick: u64) -> u64 {
        self.entries
            .get(&(player, key.to_owned()))
            .map_or(0, |&until| until.saturating_sub(now_tick))
    }

    pub fn is_ready(&self, player: u128, key: &str, now_tick: u64) -> bool {
        self.remaining(player, key, now_tick) == 0
    }

    pub fn trigger(&mut self, player: u128, key: &str, now_tick: u64, duration_ticks: u64) {
        self.entries
            .insert((player, key.to_owned()), now_tick.saturating_add(duration_ticks));
    }

    pub fn clear_player(&mut self, player: u128) {
        self.entries.retain(|(p, _), _| *p != player);
    }

    pub fn prune(&mut self, now_tick: u64) {
        self.entries.retain(|_, &mut until| until > now_tick);
    }
}

// ---------------------------------------------------------------------------
// Armor Sets & Relics (Curios fallback documented honestly in STATUS.json)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ArmorSetStatus {
    pub ignitium_pieces: u8,
    pub cursium_pieces: u8,
    pub bone_reptile_pieces: u8,
    pub bloom_stone_pieces: u8,
    pub has_monstrous_helm: bool,
    pub has_ignitium_elytra: bool,
}

impl ArmorSetStatus {
    pub fn from_equipped<'a>(items: impl IntoIterator<Item = &'a str>) -> Self {
        let mut s = Self::default();
        for item in items {
            match strip_ns(item) {
                "ignitium_helmet" | "ignitium_chestplate" | "ignitium_leggings"
                | "ignitium_boots" => s.ignitium_pieces += 1,
                "ignitium_elytra_chestplate" => {
                    s.ignitium_pieces += 1;
                    s.has_ignitium_elytra = true;
                }
                "cursium_helmet" | "cursium_chestplate" | "cursium_leggings"
                | "cursium_boots" => s.cursium_pieces += 1,
                "bone_reptile_helmet" | "bone_reptile_chestplate" => s.bone_reptile_pieces += 1,
                "bloom_stone_pauldrons" => s.bloom_stone_pieces += 1,
                "monstrous_helm" => s.has_monstrous_helm = true,
                _ => {}
            }
        }
        s
    }

    pub fn full_ignitium(&self) -> bool {
        self.ignitium_pieces >= 4
    }

    pub fn full_cursium(&self) -> bool {
        self.cursium_pieces >= 4
    }

    pub fn full_bone_reptile(&self) -> bool {
        self.bone_reptile_pieces >= 2
    }
}

/// Carried-inventory relic bonuses (fallback while Horizon 0342a42 lacks Curios slots).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RelicBonuses {
    pub vitality_ankh: bool,
    pub belt_of_monstrosity: bool,
    pub berserker_soul_amulet: bool,
    pub blazing_grips: bool,
    pub sturdy_boots: bool,
    pub unbreakable_skull: bool,
}

impl RelicBonuses {
    pub fn from_inventory<'a>(items: impl IntoIterator<Item = &'a str>) -> Self {
        let mut r = Self::default();
        for item in items {
            match strip_ns(item) {
                "vitality_ankh" => r.vitality_ankh = true,
                "belt_of_monstrosity" => r.belt_of_monstrosity = true,
                "berserker_soul_amulet" => r.berserker_soul_amulet = true,
                "blazing_grips" => r.blazing_grips = true,
                "sturdy_boots" => r.sturdy_boots = true,
                "unbreakable_skull" => r.unbreakable_skull = true,
                _ => {}
            }
        }
        r
    }
}

/// Compute effective incoming damage multiplier from Cataclysm armor, relics, and effects.
pub fn compute_defense_multiplier(
    damage_type: &str,
    armor: ArmorSetStatus,
    relics: RelicBonuses,
    target_wet: bool,
    target_ghost_form: bool,
    target_brand_amp: Option<u8>,
) -> f32 {
    let mut mult = 1.0_f32;
    let is_fire = matches!(
        damage_type,
        "minecraft:on_fire" | "minecraft:in_fire" | "minecraft:lava" | "minecraft:hot_floor"
            | "cataclysm:flame_strike"
    );
    let is_lightning = matches!(
        damage_type,
        "minecraft:lightning_bolt" | "cataclysm:lightning" | "cataclysm:storm_bringer"
    );
    let is_fall = damage_type == "minecraft:fall";
    let is_magic = matches!(
        damage_type,
        "minecraft:magic" | "minecraft:indirect_magic" | "cataclysm:abyssal_burn"
    );

    if is_fire && armor.full_ignitium() {
        mult *= 0.25;
    }
    if is_fall && relics.sturdy_boots {
        mult *= 0.5;
    }
    if target_wet && is_lightning {
        mult *= 1.5;
    }
    if target_ghost_form && !is_magic {
        mult *= 0.5;
    }
    if let Some(amp) = target_brand_amp {
        mult *= 1.0 + 0.08 * f32::from(amp.min(4) + 1);
    }
    if armor.full_bone_reptile() && matches!(damage_type, "minecraft:cactus" | "minecraft:arrow") {
        mult *= 0.85;
    }
    if relics.belt_of_monstrosity && !is_magic {
        mult *= 0.92;
    }
    mult
}

/// Compute outgoing damage bonus from attacker's Cataclysm relics.
pub fn compute_offense_multiplier(relics: RelicBonuses, attacker_hp_fraction: f32) -> f32 {
    if relics.berserker_soul_amulet && attacker_hp_fraction <= 0.5 {
        1.25
    } else {
        1.0
    }
}

// ---------------------------------------------------------------------------
// Dungeon Trap Constants
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrapSpec {
    pub block_id: &'static str,
    pub damage: f32,
    pub damage_type: &'static str,
    pub radius: f32,
    pub cooldown_ticks: u64,
    pub effect: Option<StatusEffectKind>,
    pub effect_ticks: i32,
}

pub const TRAP_SPECS: &[TrapSpec] = &[
    TrapSpec {
        block_id: "cataclysm:purpur_void_rune_trap_block",
        damage: 7.0,
        damage_type: "minecraft:magic",
        radius: 2.5,
        cooldown_ticks: 80,
        effect: Some(StatusEffectKind::AbyssalFear),
        effect_ticks: 60,
    },
    TrapSpec {
        block_id: "cataclysm:end_stone_teleport_trap_bricks",
        damage: 4.0,
        damage_type: "minecraft:magic",
        radius: 2.0,
        cooldown_ticks: 100,
        effect: None,
        effect_ticks: 0,
    },
    TrapSpec {
        block_id: "cataclysm:obsidian_explosion_trap_bricks",
        damage: 12.0,
        damage_type: "minecraft:explosion",
        radius: 3.5,
        cooldown_ticks: 120,
        effect: Some(StatusEffectKind::Stun),
        effect_ticks: 40,
    },
    TrapSpec {
        block_id: "cataclysm:sandstone_poison_dart_trap",
        damage: 4.0,
        damage_type: "minecraft:magic",
        radius: 4.0,
        cooldown_ticks: 60,
        effect: Some(StatusEffectKind::CurseOfDesert),
        effect_ticks: 100,
    },
    TrapSpec {
        block_id: "cataclysm:sandstone_ignite_trap",
        damage: 6.0,
        damage_type: "minecraft:on_fire",
        radius: 2.5,
        cooldown_ticks: 80,
        effect: Some(StatusEffectKind::BlazingBrand),
        effect_ticks: 80,
    },
    TrapSpec {
        block_id: "cataclysm:sandstone_falling_trap",
        damage: 8.0,
        damage_type: "minecraft:falling_block",
        radius: 2.0,
        cooldown_ticks: 100,
        effect: Some(StatusEffectKind::BoneFracture),
        effect_ticks: 60,
    },
    TrapSpec {
        block_id: "cataclysm:sandstone_spear_trap",
        damage: 6.0,
        damage_type: "minecraft:cactus",
        radius: 1.5,
        cooldown_ticks: 40,
        effect: Some(StatusEffectKind::CurseOfDesert),
        effect_ticks: 60,
    },
    TrapSpec {
        block_id: "cataclysm:spear_block",
        damage: 5.0,
        damage_type: "minecraft:cactus",
        radius: 1.0,
        cooldown_ticks: 30,
        effect: Some(StatusEffectKind::CurseOfDesert),
        effect_ticks: 60,
    },
];

pub fn trap_spec_by_block(block_id: &str) -> Option<&'static TrapSpec> {
    let bare = strip_ns(block_id);
    TRAP_SPECS.iter().find(|t| strip_ns(t.block_id) == bare)
}
