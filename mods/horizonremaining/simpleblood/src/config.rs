//! `SimpleBloodConfig.java`: `config/simpleblood.json`, as Gson reads and writes it.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError, RwLock};

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::kinds::{BloodKind, Rgb};
use crate::mob_table;

const FILE: &str = "config/simpleblood.json";
const LEGACY: &str = "config/bloodmod.json";

/// A settings class: its fields in the Java order, with their defaults.
macro_rules! settings {
    ($name:ident { $($field:ident: $ty:ty = $value:expr,)* }) => {
        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        #[serde(default, rename_all = "camelCase")]
        pub struct $name { $(pub $field: $ty,)* }
        impl Default for $name {
            fn default() -> Self {
                Self { $($field: $value,)* }
            }
        }
    };
}

settings! { GeneralSettings {
    mod_enabled: bool = true,
    blood_amount: i32 = 100,
    particle_budget: i32 = 1500,
    menu_button: bool = true,
    menu_animations: bool = true,
    slider_sounds: bool = true,
    live_previews: bool = true,
    physics_mod_ragdolls: bool = true,
    no_bleed_damage_types: Vec<String> = Vec::new(),
    bleed_damage_types: Vec<String> = Vec::new(),
} }

settings! { PlayerSettings {
    player_bleed: bool = true,
    client_player_blood_color: i32 = 0x660303,
    other_players_blood_color: i32 = 0x660303,
    colour_from_skins: bool = true,
    skin_colour_adopted: i32 = -1,
    client_player_blood_kind: Option<String> = Some("liquid".into()),
    client_player_blood_glows: bool = false,
    skin_kind_adopted: Option<String> = Some("".into()),
} }

settings! { ParticleSettings {
    hit_burst: bool = true,
    death_burst: bool = true,
    low_health_drip: bool = true,
    particle_size: i32 = ParticleSettings::DEFAULT_SIZE,
    particle_lifetime: i32 = 100,
    particle_gravity: i32 = 100,
    particle_drag: i32 = 100,
    throw_speed: i32 = 100,
    throw_up: i32 = 100,
} }

settings! { SurfaceSettings {
    enabled: bool = true,
    resolution: i32 = 16,
    highlight_mode: Option<String> = Some("block".into()),
    amount: i32 = 100,
    opacity: i32 = 92,
    lifetime_seconds: i32 = 60,
    forever_fresh: bool = false,
    max_tiles: i32 = 2048,
    render_distance: i32 = 48,
    rain_washes: bool = true,
    heat_dries: bool = true,
    walls_and_ceilings: bool = true,
    detailed_shapes: bool = true,
    skip_swaying_blocks: bool = true,
    footprints: bool = true,
    footprint_steps: i32 = 6,
    mixing: bool = true,
    marbling: i32 = 60,
    wading: bool = true,
    wade_splash: i32 = 100,
    wakes: bool = true,
    trample: i32 = 100,
    view_bob_steps: bool = true,
    corpse_pools: bool = true,
} }

settings! { HitBurstSettings {
    burst_intensity: i32 = 100,
    burst_duration: i32 = 100,
    burst_spread: i32 = 100,
    damage_cooldown: i32 = 100,
} }

settings! { DeathBurstSettings {
    death_intensity: i32 = 100,
    death_spread: i32 = 100,
} }

settings! { LowHealthSettings {
    threshold: i32 = 50,
    drip_frequency: i32 = 100,
    drip_intensity: i32 = 100,
    drip_duration_seconds: i32 = 15,
} }

settings! { CoughSettings {
    enabled: bool = false,
    threshold: i32 = 30,
    frequency: i32 = 100,
    amount: i32 = 100,
    fit_length: i32 = 2,
    other_players: bool = true,
} }

settings! { AudioSettings {
    sound_enabled: bool = true,
    sound_volume: i32 = 100,
    sound_pitch: i32 = 100,
    landing_sounds: bool = true,
    footstep_sounds: bool = true,
    hit_volume: i32 = 100,
    landing_volume: i32 = 100,
    ledge_drip_volume: i32 = 100,
    wound_drip_volume: i32 = 100,
    slap_volume: i32 = 100,
    water_volume: i32 = 100,
    heat_volume: i32 = 100,
    piece_volume: i32 = 100,
    footstep_volume: i32 = 100,
    armor_volume: i32 = 100,
    tear_volume: i32 = 100,
    cough_volume: i32 = 100,
    muted: Vec<String> = Vec::new(),
} }

settings! { UnderwaterSettings {
    transform_to_fog: bool = true,
    fog_lifetime: i32 = 100,
    fog_opacity: i32 = 100,
    fog_size: i32 = 100,
    shader_cloud_opacity: i32 = 100,
} }

settings! { KindSettings {
    bone_amount: i32 = 100,
    bone_dust_opacity: i32 = 100,
    metal_amount: i32 = 100,
    metal_glint: bool = true,
    wood_amount: i32 = 100,
    resin_share: i32 = 35,
    ember_amount: i32 = 100,
    ember_smoke: bool = true,
    spark_amount: i32 = 100,
    wind_amount: i32 = 100,
    wind_opacity: i32 = 100,
    piece_lifetime: i32 = 100,
    glow: bool = true,
    glow_cloud_opacity: i32 = 100,
} }

settings! { PhysicsModSettings {
    bleed_seconds: i32 = 8,
    drips: i32 = 100,
    splashes: i32 = 100,
    spurts: i32 = 100,
    blood_supply: i32 = 100,
    stains: bool = true,
    stain_size: i32 = 100,
    whole_ragdoll_stains: i32 = 35,
    smears: bool = true,
    smear_amount: i32 = 100,
    pieces: bool = true,
} }

settings! { GoreSettings {
    giblets: bool = false,
    giblet_amount: i32 = 100,
    giblet_trails: bool = true,
} }

settings! { CombatSettings {
    armor_sparks: bool = true,
    armor_shards: bool = true,
    armor_clank: bool = true,
    armor_bleed: i32 = 50,
} }

settings! { MobCoatSettings {
    enabled: bool = false,
    amount: i32 = 100,
    lifetime_seconds: i32 = 45,
    runs: bool = true,
    drips: bool = true,
} }

settings! { DirectionalSettings {
    enabled: bool = true,
    share: i32 = 65,
    weapon_flavour: bool = true,
    sword_wound: Option<String> = Some("blade".into()),
    axe_wound: Option<String> = Some("axe".into()),
    mace_wound: Option<String> = Some("mace".into()),
    arrow_wound: Option<String> = Some("arrow".into()),
    fist_wound: Option<String> = Some("other".into()),
    spear_wound: Option<String> = Some("spear".into()),
    item_wounds: IndexMap<String, String> = IndexMap::new(),
    entry_spatter: bool = true,
} }

impl ParticleSettings {
    pub const DEFAULT_SIZE: i32 = 210;
}

impl SurfaceSettings {
    pub const LIFETIME_MAX_SECONDS: i32 = 600;
    pub const LIFETIME_FOREVER: i32 = Self::LIFETIME_MAX_SECONDS + 5;

    pub fn lasts_forever(&self) -> bool {
        self.lifetime_seconds >= Self::LIFETIME_FOREVER
    }
    pub fn drying_seconds(&self) -> i32 {
        self.lifetime_seconds.min(Self::LIFETIME_MAX_SECONDS)
    }
}

impl AudioSettings {
    pub fn is_muted(&self, sound: &str) -> bool {
        self.muted.iter().any(|m| m == sound)
    }
}

impl KindSettings {
    pub fn amount(&self, kind: BloodKind) -> f32 {
        let percent = match kind {
            BloodKind::Bone | BloodKind::Debris => self.bone_amount,
            BloodKind::Metal => self.metal_amount,
            BloodKind::Wood => self.wood_amount,
            BloodKind::Ember => self.ember_amount,
            BloodKind::Spirit => self.spark_amount,
            BloodKind::Wind => self.wind_amount,
            _ => 100,
        };
        percent.max(0) as f32 / 100.0
    }
    pub fn piece_lifetime_multiplier(&self) -> f32 {
        self.piece_lifetime.max(10) as f32 / 100.0
    }
}

// `VanillaEntities.EntitySettings` and `ModdedEntities.ModdedEntitySettings`, which are alike.
settings! { EntitySettings {
    enabled: bool = true,
    can_drip_at_low_health: bool = true,
    transform_to_stains: bool = true,
    blood_color: i32 = 0x660303,
    kind: Option<String> = Some("liquid".into()),
    glows: bool = false,
    armor: Option<String> = Some("auto".into()),
    giblets: Option<String> = Some("auto".into()),
} }

impl EntitySettings {
    pub fn new(enabled: bool, drips: bool, stains: bool, colour: i32, kind: BloodKind) -> Self {
        Self {
            enabled,
            can_drip_at_low_health: drips,
            transform_to_stains: stains,
            blood_color: colour,
            kind: Some(kind.key().into()),
            ..Self::default()
        }
    }
    pub fn kind(&self) -> BloodKind {
        BloodKind::parse(self.kind.as_deref())
    }
    pub fn colour(&self) -> Rgb {
        Rgb::hex(self.blood_color)
    }
}

const VERSION: i32 = 5;

/// `VanillaEntities.initializeDefaults`: enabled, drips, stains, colour, kind.
const DEFAULTS: [(&str, bool, bool, bool, i32, BloodKind); 94] = [
    ("zombie", true, true, true, 0x4a1414, BloodKind::Liquid),
    ("zombie_villager", true, true, true, 0x4a1414, BloodKind::Liquid),
    ("husk", true, true, true, 0x4a1414, BloodKind::Liquid),
    ("drowned", true, true, true, 0x4a1414, BloodKind::Liquid),
    ("zombie_horse", true, true, true, 0x4a1414, BloodKind::Liquid),
    ("zombified_piglin", true, true, true, 0x4a1414, BloodKind::Liquid),
    ("zoglin", true, true, true, 0x4a1414, BloodKind::Liquid),
    ("giant", true, true, true, 0x4a1414, BloodKind::Liquid),
    ("camel_husk", true, true, true, 0x4a1414, BloodKind::Liquid),
    ("zombie_nautilus", true, true, true, 0x4a1414, BloodKind::Liquid),
    ("phantom", true, true, true, 0x2a3660, BloodKind::Liquid),
    ("skeleton", true, false, false, 0xc9c2a8, BloodKind::Bone),
    ("stray", true, false, false, 0xc9c2a8, BloodKind::Bone),
    ("bogged", true, false, false, 0xc9c2a8, BloodKind::Bone),
    ("skeleton_horse", true, false, false, 0xc9c2a8, BloodKind::Bone),
    ("wither_skeleton", true, false, false, 0x3d3a3a, BloodKind::Bone),
    ("parched", true, false, false, 0xa08c6e, BloodKind::Bone),
    ("warden", true, true, true, 0x0f4b58, BloodKind::Liquid),
    ("ender_dragon", true, true, true, 0x7a22a6, BloodKind::Liquid),
    ("wither", true, false, false, 0x1e1626, BloodKind::Bone),
    ("blaze", true, false, false, 0xf5a623, BloodKind::Ember),
    ("magma_cube", true, false, false, 0xd3540a, BloodKind::Ember),
    ("sulfur_cube", true, false, true, 0xd8d98a, BloodKind::Liquid),
    ("ghast", true, true, true, 0xc9c9d9, BloodKind::Liquid),
    ("happy_ghast", true, true, true, 0xf2bfd9, BloodKind::Liquid),
    ("strider", true, true, true, 0xc93a1a, BloodKind::Liquid),
    ("hoglin", true, true, true, 0x8a1a1a, BloodKind::Liquid),
    ("piglin", true, true, true, 0x8a1a1a, BloodKind::Liquid),
    ("piglin_brute", true, true, true, 0x8a1a1a, BloodKind::Liquid),
    ("enderman", true, true, true, 0x5e1c82, BloodKind::Liquid),
    ("endermite", true, true, true, 0x5e1c82, BloodKind::Liquid),
    ("shulker", true, true, true, 0x8a3aa0, BloodKind::Liquid),
    ("iron_golem", true, false, false, 0xc9c7c1, BloodKind::Metal),
    ("copper_golem", true, false, false, 0xb87333, BloodKind::Metal),
    ("snow_golem", true, false, true, 0xedf4fa, BloodKind::Powder),
    ("creaking", true, false, true, 0xd98b34, BloodKind::Wood),
    ("creaking_transient", true, false, true, 0xd98b34, BloodKind::Wood),
    ("breeze", true, false, false, 0xc8ecf2, BloodKind::Wind),
    ("allay", true, false, false, 0x2cbff0, BloodKind::Spirit),
    ("vex", true, false, false, 0x9fb6dc, BloodKind::Spirit),
    ("slime", true, false, true, 0x7fcf4e, BloodKind::Liquid),
    ("creeper", true, true, true, 0x2f6b1e, BloodKind::Liquid),
    ("silverfish", true, true, true, 0x8f8f80, BloodKind::Liquid),
    ("cow", true, true, true, 0x7a0f0f, BloodKind::Liquid),
    ("mooshroom", true, true, true, 0x7a0f0f, BloodKind::Liquid),
    ("chicken", true, true, true, 0x7a0f0f, BloodKind::Liquid),
    ("pig", true, true, true, 0x7a0f0f, BloodKind::Liquid),
    ("sheep", true, true, true, 0x7a0f0f, BloodKind::Liquid),
    ("horse", true, true, true, 0x7a0f0f, BloodKind::Liquid),
    ("donkey", true, true, true, 0x7a0f0f, BloodKind::Liquid),
    ("mule", true, true, true, 0x7a0f0f, BloodKind::Liquid),
    ("llama", true, true, true, 0x7a0f0f, BloodKind::Liquid),
    ("trader_llama", true, true, true, 0x7a0f0f, BloodKind::Liquid),
    ("camel", true, true, true, 0x7a0f0f, BloodKind::Liquid),
    ("rabbit", true, true, true, 0x7a0f0f, BloodKind::Liquid),
    ("killer_bunny", true, true, true, 0x7a0f0f, BloodKind::Liquid),
    ("turtle", true, true, true, 0x7a0f0f, BloodKind::Liquid),
    ("armadillo", true, true, true, 0x7a0f0f, BloodKind::Liquid),
    ("sniffer", true, true, true, 0x7a0f0f, BloodKind::Liquid),
    ("wolf", true, true, true, 0x7a0f0f, BloodKind::Liquid),
    ("cat", true, true, true, 0x7a0f0f, BloodKind::Liquid),
    ("ocelot", true, true, true, 0x7a0f0f, BloodKind::Liquid),
    ("fox", true, true, true, 0x7a0f0f, BloodKind::Liquid),
    ("parrot", true, true, true, 0x7a0f0f, BloodKind::Liquid),
    ("bat", true, true, true, 0x7a0f0f, BloodKind::Liquid),
    ("panda", true, true, true, 0x7a0f0f, BloodKind::Liquid),
    ("polar_bear", true, true, true, 0x7a0f0f, BloodKind::Liquid),
    ("goat", true, true, true, 0x7a0f0f, BloodKind::Liquid),
    ("dolphin", true, true, true, 0x7a0f0f, BloodKind::Liquid),
    ("cod", true, true, true, 0x7a0f0f, BloodKind::Liquid),
    ("salmon", true, true, true, 0x7a0f0f, BloodKind::Liquid),
    ("tropical_fish", true, true, true, 0x7a0f0f, BloodKind::Liquid),
    ("pufferfish", true, true, true, 0x7a0f0f, BloodKind::Liquid),
    ("axolotl", true, true, true, 0x7a0f0f, BloodKind::Liquid),
    ("tadpole", true, true, true, 0x7a0f0f, BloodKind::Liquid),
    ("frog", true, true, true, 0x7a0f0f, BloodKind::Liquid),
    ("squid", true, true, true, 0x101828, BloodKind::Liquid),
    ("glow_squid", true, true, true, 0x2faf9e, BloodKind::Liquid),
    ("guardian", true, true, true, 0x2e7f86, BloodKind::Liquid),
    ("elder_guardian", true, true, true, 0x2e7f86, BloodKind::Liquid),
    ("nautilus", true, true, true, 0x1e3f7a, BloodKind::Liquid),
    ("bee", true, true, true, 0xc9961a, BloodKind::Liquid),
    ("spider", true, true, true, 0x3b7a2a, BloodKind::Liquid),
    ("cave_spider", true, true, true, 0x3b7a2a, BloodKind::Liquid),
    ("villager", true, true, true, 0x7a0f0f, BloodKind::Liquid),
    ("wandering_trader", true, true, true, 0x7a0f0f, BloodKind::Liquid),
    ("witch", true, true, true, 0x7a0f0f, BloodKind::Liquid),
    ("evoker", true, true, true, 0x7a0f0f, BloodKind::Liquid),
    ("vindicator", true, true, true, 0x7a0f0f, BloodKind::Liquid),
    ("pillager", true, true, true, 0x7a0f0f, BloodKind::Liquid),
    ("ravager", true, true, true, 0x7a0f0f, BloodKind::Liquid),
    ("illusioner", true, true, true, 0x7a0f0f, BloodKind::Liquid),
    ("armor_stand", false, false, false, 0x7a0f0f, BloodKind::Liquid),
    ("mannequin", false, false, false, 0x7a0f0f, BloodKind::Liquid),
];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VanillaEntities {
    pub entities: IndexMap<String, EntitySettings>,
    pub version: i32,
}

impl VanillaEntities {
    fn defaults() -> Self {
        let mut entities: IndexMap<String, EntitySettings> = DEFAULTS
            .iter()
            .map(|(id, enabled, drips, stains, colour, kind)| {
                ((*id).to_owned(), EntitySettings::new(*enabled, *drips, *stains, *colour, *kind))
            })
            .collect();
        if let Some(squid) = entities.get_mut("glow_squid") {
            squid.glows = true;
        }
        Self { entities, version: VERSION }
    }

    fn ensure_defaults(&mut self) {
        let defaults = Self::defaults();
        if self.version < 2 {
            *self = defaults;
            return;
        }
        if self.version < 3 {
            for (id, old) in [("sulfur_cube", 0xe0d040), ("allay", 0x9fb6dc), ("iron_golem", 0x8c8c8c)] {
                if let (Some(now), Some(fresh)) = (self.entities.get_mut(id), defaults.entities.get(id))
                    && now.blood_color == old
                {
                    *now = fresh.clone();
                }
            }
            self.version = 3;
        }
        if self.version < 4 {
            for id in [
                "skeleton", "stray", "bogged", "skeleton_horse", "wither_skeleton", "parched", "wither", "iron_golem",
                "copper_golem", "creaking", "creaking_transient", "breeze", "allay", "vex",
            ] {
                if let (Some(now), Some(fresh)) = (self.entities.get_mut(id), defaults.entities.get(id))
                    && now.kind() == BloodKind::Debris
                {
                    now.kind = fresh.kind.clone();
                    now.transform_to_stains = fresh.transform_to_stains;
                }
            }
            self.version = 4;
        }
        if self.version < 5 {
            if let Some(squid) = self.entities.get_mut("glow_squid") {
                squid.glows = true;
            }
            self.version = 5;
        }
        for (id, settings) in defaults.entities {
            self.entities.entry(id).or_insert(settings);
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ModdedEntities {
    pub custom_entities: IndexMap<String, EntitySettings>,
}

impl ModdedEntities {
    /// The settings of a mob the vanilla table does not cover, guessed from its name if unset.
    pub fn effective(&self, id: &str) -> Option<EntitySettings> {
        static GUESSED: Mutex<Option<HashMap<String, EntitySettings>>> = Mutex::new(None);
        if let Some(set) = self.custom_entities.get(id) {
            return Some(set.clone());
        }
        let (namespace, path) = id.split_once(':')?;
        if namespace == "minecraft" {
            return None;
        }
        let mut guessed = GUESSED.lock().unwrap_or_else(PoisonError::into_inner);
        let guessed = guessed.get_or_insert_default();
        Some(guessed.entry(id.to_owned()).or_insert_with(|| mob_table::guess(path)).clone())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Config {
    pub general: GeneralSettings,
    pub player: PlayerSettings,
    pub particles: ParticleSettings,
    pub surfaces: SurfaceSettings,
    pub hit_burst: HitBurstSettings,
    pub death_burst: DeathBurstSettings,
    pub low_health: LowHealthSettings,
    pub cough: CoughSettings,
    pub audio: AudioSettings,
    pub underwater: UnderwaterSettings,
    pub kinds: KindSettings,
    pub physics_mod: PhysicsModSettings,
    pub gore: GoreSettings,
    pub combat: CombatSettings,
    pub mob_coat: MobCoatSettings,
    pub directional: DirectionalSettings,
    pub vanilla_entities: VanillaEntities,
    pub modded_entities: ModdedEntities,
}

fn percent(value: i32) -> f32 {
    value as f32 / 100.0
}

impl Config {
    pub fn defaults() -> Self {
        Self { vanilla_entities: VanillaEntities::defaults(), ..Self::default() }
    }

    /// The old on/off switches of two sounds became volumes.
    fn fill_gaps(&mut self) {
        let audio = &mut self.audio;
        if !audio.landing_sounds {
            audio.landing_volume = 0;
            audio.piece_volume = 0;
            audio.ledge_drip_volume = 0;
            audio.water_volume = 0;
            audio.landing_sounds = true;
        }
        if !audio.footstep_sounds {
            audio.footstep_volume = 0;
            audio.footstep_sounds = true;
        }
    }

    pub fn master_amount(&self) -> f32 {
        percent(self.general.blood_amount).max(0.0)
    }
    pub fn particle_budget(&self) -> i32 {
        self.general.particle_budget.max(50)
    }
    pub fn surface_amount(&self) -> f32 {
        percent(self.surfaces.amount) * self.master_amount()
    }
    pub fn particle_size_multiplier(&self) -> f32 {
        percent(self.particles.particle_size) * self.chunky_drop_scale()
    }
    pub fn piece_size_multiplier(&self) -> f32 {
        self.particles.particle_size as f32 / ParticleSettings::DEFAULT_SIZE as f32
    }
    pub fn chunky_drop_scale(&self) -> f32 {
        if self.surfaces.enabled && self.surfaces.resolution == 8 { 1.75 } else { 1.0 }
    }
    pub fn chunky_streak_scale(&self) -> f32 {
        if self.surfaces.enabled && self.surfaces.resolution == 8 { 1.3 } else { 1.0 }
    }
    pub fn particle_lifetime_multiplier(&self) -> f32 {
        percent(self.particles.particle_lifetime)
    }
    pub fn particle_gravity_multiplier(&self) -> f32 {
        percent(self.particles.particle_gravity)
    }
    pub fn particle_drag_multiplier(&self) -> f32 {
        percent(self.particles.particle_drag)
    }
    pub fn throw_speed_multiplier(&self) -> f32 {
        percent(self.particles.throw_speed)
    }
    pub fn throw_up_multiplier(&self) -> f32 {
        percent(self.particles.throw_up)
    }
    pub fn reference_drop_size(&self) -> f32 {
        0.12 * ParticleSettings::DEFAULT_SIZE as f32 / 100.0 * self.chunky_drop_scale()
    }
    pub fn burst_intensity_multiplier(&self) -> f32 {
        percent(self.hit_burst.burst_intensity) * self.master_amount()
    }
    pub fn burst_duration_multiplier(&self) -> f32 {
        percent(self.hit_burst.burst_duration)
    }
    pub fn burst_spread_multiplier(&self) -> f32 {
        percent(self.hit_burst.burst_spread)
    }
    pub fn death_intensity_multiplier(&self) -> f32 {
        percent(self.death_burst.death_intensity) * self.master_amount()
    }
    pub fn death_spread_multiplier(&self) -> f32 {
        percent(self.death_burst.death_spread)
    }
    pub fn low_health_threshold(&self) -> f32 {
        percent(self.low_health.threshold)
    }
    pub fn drip_frequency_multiplier(&self) -> f32 {
        percent(self.low_health.drip_frequency)
    }
    pub fn drip_intensity_multiplier(&self) -> f32 {
        percent(self.low_health.drip_intensity) * self.master_amount()
    }
    pub fn drip_window_ms(&self) -> i64 {
        i64::from(self.low_health.drip_duration_seconds) * 1000
    }
    pub fn sound_volume_multiplier(&self) -> f32 {
        percent(self.audio.sound_volume)
    }
    pub fn sound_pitch_multiplier(&self) -> f32 {
        percent(self.audio.sound_pitch)
    }
    pub fn directional_share(&self) -> f32 {
        percent(self.directional.share)
    }
    pub fn fog_lifetime_multiplier(&self) -> f32 {
        percent(self.underwater.fog_lifetime)
    }
    pub fn fog_opacity_multiplier(&self) -> f32 {
        percent(self.underwater.fog_opacity)
    }
    pub fn fog_size_multiplier(&self) -> f32 {
        percent(self.underwater.fog_size)
    }
}

/// What Gson takes and serde does not: a null keeps the default, `5.0` is an int.
fn lenient(value: &mut Value) {
    match value {
        Value::Object(map) => {
            map.retain(|_, v| !v.is_null());
            map.values_mut().for_each(lenient);
        }
        Value::Array(list) => list.iter_mut().for_each(lenient),
        Value::Number(n) => {
            if let Some(whole) = n.as_f64().filter(|f| n.is_f64() && f.fract() == 0.0) {
                *value = Value::from(whole as i64);
            }
        }
        _ => {}
    }
}

pub fn read(text: &str) -> Result<Config, serde_json::Error> {
    let mut value: Value = serde_json::from_str(text)?;
    lenient(&mut value);
    let mut config: Config = serde_json::from_value(value)?;
    config.fill_gaps();
    config.vanilla_entities.ensure_defaults();
    Ok(config)
}

/// `SimpleBloodConfig.load`
fn load() -> Config {
    if !Path::new(FILE).exists() && Path::new(LEGACY).exists() {
        match std::fs::rename(LEGACY, FILE) {
            Ok(()) => log::info!("Simple Blood: moved config bloodmod.json to simpleblood.json"),
            Err(e) => log::warn!("Simple Blood: could not move the old config; starting from defaults: {e}"),
        }
    }
    let Ok(text) = std::fs::read_to_string(FILE) else {
        log::info!("Simple Blood: config file not found, using defaults");
        return Config::defaults();
    };
    read(&text).unwrap_or_else(|e| {
        let kept = std::fs::copy(FILE, format!("{FILE}.broken")).is_ok();
        let note = if kept { "; the unreadable file was kept as simpleblood.json.broken" } else { "" };
        log::error!("Simple Blood: failed to load config, using defaults{note}: {e}");
        Config::defaults()
    })
}

/// `GSON.toJson`: Gson escapes these inside strings, the only place they can be.
pub fn write(config: &Config) -> Result<String, serde_json::Error> {
    let mut text = serde_json::to_string_pretty(config)?;
    for (plain, escaped) in
        [("&", "\\u0026"), ("<", "\\u003c"), (">", "\\u003e"), ("=", "\\u003d"), ("'", "\\u0027")]
    {
        text = text.replace(plain, escaped);
    }
    Ok(text)
}

/// `SimpleBloodConfig.save`
pub fn save(config: &Config) {
    let result = write(config).map_err(|e| e.to_string()).and_then(|text| {
        let _ = std::fs::create_dir_all("config");
        let temporary = format!("{FILE}.tmp");
        std::fs::write(&temporary, text).and_then(|()| std::fs::rename(&temporary, FILE)).map_err(|e| e.to_string())
    });
    if let Err(e) = result {
        log::error!("Simple Blood: failed to save config: {e}");
    }
}

/// `saveOnDisk`: a change to the file alone, not to what is being set in the menu.
pub fn save_on_disk(change: impl FnOnce(&mut Config)) {
    let mut on_disk = load();
    change(&mut on_disk);
    save(&on_disk);
}

static CONFIG: RwLock<Option<Arc<Config>>> = RwLock::new(None);

/// `SimpleBloodClient.getConfig`
pub fn get() -> Arc<Config> {
    if let Some(config) = SHOWN.with_borrow(Clone::clone) {
        return config;
    }
    if let Some(config) = CONFIG.read().unwrap_or_else(PoisonError::into_inner).as_ref() {
        return config.clone();
    }
    let config = Arc::new(load());
    log::info!("Simple Blood: config loaded, mod enabled: {}", config.general.mod_enabled);
    CONFIG.write().unwrap_or_else(PoisonError::into_inner).get_or_insert(config).clone()
}

thread_local! {
    static SHOWN: std::cell::RefCell<Option<Arc<Config>>> = const { std::cell::RefCell::new(None) };
}

/// `Capture.run`: on this thread the settings are `config` while `f` runs.
pub fn with<R>(config: Arc<Config>, f: impl FnOnce() -> R) -> R {
    let before = SHOWN.replace(Some(config));
    let result = f();
    SHOWN.set(before);
    result
}

/// `SimpleBloodClient.setConfig`
pub fn set(config: Config) {
    *CONFIG.write().unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(config));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The file named by `SIMPLEBLOOD_CONFIG` is written back as it was.
    #[test]
    fn a_fabric_file_is_unchanged() {
        let Ok(path) = std::env::var("SIMPLEBLOOD_CONFIG") else { return };
        let text = std::fs::read_to_string(path).unwrap();
        let raw: Value = serde_json::from_str(&text).unwrap();
        let ids = raw["vanillaEntities"]["entities"].as_object().unwrap();
        let here: Vec<&str> = ids.keys().map(String::as_str).filter(|id| !mob_table::NOT_MOBS.contains(id)).collect();
        let mut config = read(&text).unwrap();
        mob_table::sync(&mut config.vanilla_entities.entities, &here);
        assert!(write(&config).unwrap() == text, "the file changed");
    }

    #[test]
    fn defaults_read_back() {
        let defaults = Config::defaults();
        assert_eq!(read(&write(&defaults).unwrap()).unwrap(), defaults);
    }
}
