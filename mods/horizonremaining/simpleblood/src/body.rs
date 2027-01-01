//! What the mod reads of a living entity, and `SimpleBlood.java`'s rules on it.

use crate::config::{self, EntitySettings};
use crate::kinds::{BloodKind, Rgb};
use crate::skin::Carried;
use crate::vec::{Rng, V3, v3};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    Mob,
    /// This client's player.
    Me,
    OtherPlayer,
}

thread_local! {
    /// `Capture.kind`: how everyone bleeds while the settings' scene spawns.
    pub static SHOWN_KIND: std::cell::Cell<Option<BloodKind>> = const { std::cell::Cell::new(None) };
}

/// A `LivingEntity` as it is this tick.
#[derive(Clone, Debug)]
pub struct Body {
    pub id: i32,
    /// Its type, with the namespace.
    pub kind_id: String,
    pub who: Who,
    pub pos: V3,
    /// `position - old position`
    pub moved: V3,
    pub width: f64,
    pub height: f64,
    pub health: f32,
    pub max_health: f32,
    pub in_water: bool,
    pub hurt_time: i32,
    pub hurt_dir: f32,
    pub y_rot: f32,
    pub y_body_rot: f32,
    /// Another player's skin, when it says how they bleed.
    pub skin: Option<Carried>,
}

impl Body {
    pub fn is_player(&self) -> bool {
        self.who != Who::Mob
    }
    pub fn middle(&self) -> V3 {
        self.pos + v3(0.0, self.height * 0.5, 0.0)
    }
    /// `moddedEntities.effective`, else the vanilla table.
    fn settings(&self) -> Option<EntitySettings> {
        let config = config::get();
        config.modded_entities.effective(&self.kind_id).or_else(|| {
            let path = self.kind_id.split_once(':').map_or(self.kind_id.as_str(), |(_, path)| path);
            config.vanilla_entities.entities.get(path).cloned()
        })
    }
    /// `apiSettings`: what another mod registered.
    pub fn api(&self) -> Option<std::sync::Arc<crate::api::BloodSettings>> {
        crate::api::entity_blood_settings(&self.kind_id)
    }
    fn told<T>(&self, field: impl Fn(&crate::api::BloodSettings) -> Option<T>) -> Option<T> {
        self.api().and_then(|s| field(&s))
    }
    /// `armorOf`
    pub fn armour(&self) -> String {
        self.settings().and_then(|s| s.armor).unwrap_or_else(|| "auto".into())
    }
    /// `gibletsOf`
    pub fn giblets(&self) -> String {
        self.settings().and_then(|s| s.giblets).unwrap_or_else(|| "auto".into())
    }
    /// `shouldEntityBleed`
    pub fn bleeds(&self) -> bool {
        self.told(|s| s.can_bleed).unwrap_or_else(|| self.settings().is_none_or(|s| s.enabled))
    }
    pub fn drips_at_low_health(&self) -> bool {
        self.told(|s| s.can_drip_at_low_health)
            .unwrap_or_else(|| self.settings().is_none_or(|s| s.can_drip_at_low_health))
    }
    pub fn stains(&self) -> bool {
        self.told(|s| s.transform_to_stains)
            .unwrap_or_else(|| self.settings().is_none_or(|s| s.transform_to_stains))
    }
    pub fn kind(&self) -> BloodKind {
        if let Some(kind) = SHOWN_KIND.get() {
            return kind;
        }
        if self.who == Who::Me {
            return BloodKind::parse(config::get().player.client_player_blood_kind.as_deref());
        }
        if let Some(kind) = self.skin.and_then(|s| s.kind()) {
            return kind;
        }
        self.told(|s| s.blood_kind)
            .unwrap_or_else(|| self.settings().map_or(BloodKind::Liquid, |s| s.kind()))
    }
    /// `hasFleshBlood`: a slime's gel is no blood.
    pub fn flesh(&self) -> bool {
        self.kind_id != "minecraft:slime" && self.kind() == BloodKind::Liquid
    }
    pub fn glows(&self) -> bool {
        let config = config::get();
        config.kinds.glow
            && (self.who == Who::Me && config.player.client_player_blood_glows
                || self.skin.is_some_and(|s| s.kind().is_some() && s.glows)
                || self.told(|s| s.glows).unwrap_or_else(|| self.settings().is_some_and(|s| s.glows)))
    }
    /// `createsFogUnderwater`
    pub fn makes_fog(&self) -> bool {
        self.told(|s| s.creates_fog_underwater)
            .unwrap_or_else(|| self.kind() == BloodKind::Liquid && self.stains())
    }
    /// `particlesDespawnInWater`
    pub fn melts_in_water(&self) -> bool {
        self.told(|s| s.particles_despawn_in_water)
            .unwrap_or_else(|| matches!(self.kind(), BloodKind::Powder | BloodKind::Ember))
    }
    /// `hasMetalBody`
    pub fn metal(&self) -> bool {
        self.told(|s| s.metal_body).unwrap_or_else(|| {
            let armour = self.armour();
            armour == "metal" || armour != "armor" && self.kind() == BloodKind::Metal
        })
    }
    pub fn takes_blood(&self) -> bool {
        self.told(|s| s.blood_on_body).unwrap_or(true)
    }
    pub fn leaves_pool(&self) -> bool {
        self.told(|s| s.leaves_pool).unwrap_or(true)
    }
    pub fn throws_giblets(&self) -> bool {
        self.told(|s| s.giblets).unwrap_or(true)
    }
    /// `SimpleBloodAPI.gibletColour`
    pub fn giblet_colour(&self) -> Option<i32> {
        self.told(|s| s.giblet_colour).map(|c| c & 0xFFFFFF)
    }
    pub fn particle_size(&self) -> f32 {
        self.told(|s| s.particle_size_multiplier).unwrap_or(1.0)
    }
    pub fn burst_intensity(&self) -> f32 {
        self.told(|s| s.burst_intensity_multiplier).unwrap_or(1.0)
    }
    pub fn drip_intensity(&self) -> f32 {
        self.told(|s| s.drip_intensity_multiplier).unwrap_or(1.0)
    }
    /// `getThrowSpeedMultiplier`, `getThrowUpMultiplier`
    pub fn throw(&self) -> [f32; 2] {
        let clamped = |m: Option<f32>| m.filter(|m| !m.is_nan()).map_or(1.0, |m| m.clamp(0.0, 10.0));
        self.api().map_or([1.0; 2], |s| [clamped(s.throw_speed_multiplier), clamped(s.throw_up_multiplier)])
    }
    /// `BloodColor.getBloodColor`
    pub fn colour(&self, rng: &mut dyn Rng) -> Rgb {
        let player = &config::get().player;
        let base = match self.who {
            Who::Me => Rgb::hex(player.client_player_blood_color),
            Who::OtherPlayer => {
                let carried = self.skin.map(|s| s.colour).filter(|c| *c >= 0);
                Rgb::hex(carried.unwrap_or(player.other_players_blood_color))
            }
            Who::Mob if let Some(rgb) = self.told(|s| s.resolve_colour(self)) => Rgb::hex(rgb),
            Who::Mob => self.settings().filter(|s| s.enabled).map_or(Rgb::DEFAULT, |s| s.colour()),
        };
        base.varied(|| rng.float())
    }
}
