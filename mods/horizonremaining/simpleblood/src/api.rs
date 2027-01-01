//! `SimpleBloodAPI`: how other mods tell Simple Blood what their entities bleed, or ask for blood.
//!
//! All native mods land in one build, so another mod calls these functions directly. Everything
//! registered here goes before the config and the built-in values; a field left `None` falls through
//! to them. The effects are done on the next client tick, so they answer nothing.
//!
//! Not here: `RagdollSource` and `MovingStructures`, for ragdoll and contraption mods that are not on Horizon.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock, Mutex, RwLock};

use crate::body::Body;
use crate::hit::Source;
use crate::kinds::BloodKind;
use crate::vec::V3;

pub type ColourProvider = Arc<dyn Fn(&Body) -> Option<i32> + Send + Sync>;
pub type BleedPredicate = Arc<dyn Fn(&Body, &Source) -> bool + Send + Sync>;

/// `SimpleBloodAPI.BloodSettings`
#[derive(Clone)]
pub struct BloodSettings {
    /// `0xRRGGBB`
    pub colour: Option<i32>,
    /// Goes before `colour` when it answers.
    pub colour_provider: Option<ColourProvider>,
    pub can_bleed: Option<bool>,
    pub can_drip_at_low_health: Option<bool>,
    pub transform_to_stains: Option<bool>,
    pub creates_fog_underwater: Option<bool>,
    pub particles_despawn_in_water: Option<bool>,
    pub bleed_when_asphyxiating: Option<bool>,
    pub particle_size_multiplier: Option<f32>,
    pub burst_intensity_multiplier: Option<f32>,
    pub drip_intensity_multiplier: Option<f32>,
    pub throw_speed_multiplier: Option<f32>,
    pub throw_up_multiplier: Option<f32>,
    /// A sound event's id.
    pub blood_sound: Option<&'static str>,
    pub sound_enabled: Option<bool>,
    pub bleed_predicate: Option<BleedPredicate>,
    pub blood_kind: Option<BloodKind>,
    pub leaves_footprints: Option<bool>,
    pub glows: Option<bool>,
    pub metal_body: Option<bool>,
    pub blood_on_body: Option<bool>,
    pub leaves_pool: Option<bool>,
    pub giblets: Option<bool>,
    pub giblet_colour: Option<i32>,
}

/// These three are set from the start: a registered mob bleeds, drips and stains even when the user's table says no.
impl Default for BloodSettings {
    fn default() -> Self {
        Self {
            colour: None,
            colour_provider: None,
            can_bleed: Some(true),
            can_drip_at_low_health: Some(true),
            transform_to_stains: Some(true),
            creates_fog_underwater: None,
            particles_despawn_in_water: None,
            bleed_when_asphyxiating: None,
            particle_size_multiplier: None,
            burst_intensity_multiplier: None,
            drip_intensity_multiplier: None,
            throw_speed_multiplier: None,
            throw_up_multiplier: None,
            blood_sound: None,
            sound_enabled: None,
            bleed_predicate: None,
            blood_kind: None,
            leaves_footprints: None,
            glows: None,
            metal_body: None,
            blood_on_body: None,
            leaves_pool: None,
            giblets: None,
            giblet_colour: None,
        }
    }
}

impl BloodSettings {
    /// `resolveColorRGB`
    pub fn resolve_colour(&self, body: &Body) -> Option<i32> {
        self.colour_provider.as_ref().and_then(|p| p(body)).or(self.colour)
    }
}

/// An effect asked for, for `game/blood.rs`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Effect {
    Hit { entity: i32, damage: f32 },
    Death { entity: i32 },
    Paint { from: V3, to: V3, rgb: i32, pixels: i32 },
    Sparks { at: V3, towards: Option<V3> },
    StainBody { entity: i32, at: V3, direction: V3, rgb: i32 },
    Pool { entity: i32 },
    Clear,
    Explosion { centre: V3, radius: f32 },
}

#[derive(Default)]
struct Registry {
    entities: HashMap<String, Arc<BloodSettings>>,
    /// `nonBleedingDamageTypes`, by id.
    no_blood: HashSet<String>,
    /// The shard colour of a hard item, -1 for a soft one.
    items: HashMap<String, i32>,
}

static REGISTRY: LazyLock<RwLock<Registry>> = LazyLock::new(RwLock::default);
static EFFECTS: Mutex<Vec<Effect>> = Mutex::new(Vec::new());

fn read<R>(f: impl FnOnce(&Registry) -> R) -> R {
    f(&REGISTRY.read().unwrap_or_else(|e| e.into_inner()))
}
fn write<R>(f: impl FnOnce(&mut Registry) -> R) -> R {
    f(&mut REGISTRY.write().unwrap_or_else(|e| e.into_inner()))
}
fn ask(effect: Effect) {
    EFFECTS.lock().unwrap_or_else(|e| e.into_inner()).push(effect);
}
pub fn take_effects() -> Vec<Effect> {
    std::mem::take(&mut EFFECTS.lock().unwrap_or_else(|e| e.into_inner()))
}

/// `registerEntityBlood`, by the entity type's full id.
pub fn register_entity_blood(entity: &str, settings: BloodSettings) {
    write(|r| r.entities.insert(entity.to_owned(), Arc::new(settings)));
}
pub fn entity_blood_settings(entity: &str) -> Option<Arc<BloodSettings>> {
    read(|r| r.entities.get(entity).cloned())
}
pub fn unregister_entity_blood(entity: &str) {
    write(|r| r.entities.remove(entity));
}
pub fn clear_all_registrations() {
    write(|r| r.entities.clear());
}
pub fn registered_entities() -> Vec<String> {
    read(|r| r.entities.keys().cloned().collect())
}

pub fn add_non_bleeding_damage_type(id: &str) {
    write(|r| r.no_blood.insert(id.to_owned()));
}
pub fn remove_non_bleeding_damage_type(id: &str) {
    write(|r| r.no_blood.remove(id));
}
pub fn is_non_bleeding_damage_type(id: &str) -> bool {
    read(|r| r.no_blood.contains(id))
}

pub fn register_hard_item(item: &str, flake_rgb: i32) {
    write(|r| r.items.insert(item.to_owned(), flake_rgb & 0xFF_FFFF));
}
pub fn register_soft_item(item: &str) {
    write(|r| r.items.insert(item.to_owned(), -1));
}
pub fn unregister_item(item: &str) {
    write(|r| r.items.remove(item));
}
pub fn item_hardness(item: &str) -> Option<i32> {
    read(|r| r.items.get(item).copied())
}

/// `spawnHit`: a hit burst as if the entity had just taken `damage`.
pub fn spawn_hit(entity: i32, damage: f32) {
    ask(Effect::Hit { entity, damage });
}
pub fn spawn_death(entity: i32) {
    ask(Effect::Death { entity });
}
/// `paint`: blood on the first face between the two points, about `pixels` of it.
pub fn paint(from: V3, to: V3, rgb: i32, pixels: i32) {
    ask(Effect::Paint { from, to, rgb: rgb & 0xFF_FFFF, pixels });
}
/// `spawnSparks`: with the clank; up when no direction is told.
pub fn spawn_sparks(at: V3, towards: Option<V3>) {
    ask(Effect::Sparks { at, towards });
}
/// `stainBody`: like a drop thrown onto the entity.
pub fn stain_body(entity: i32, at: V3, direction: Option<V3>, rgb: i32) {
    let direction = direction.filter(|d| d.length_sqr() >= 1.0e-8).map_or(V3([0.0, -1.0, 0.0]), V3::normalize);
    ask(Effect::StainBody { entity, at, direction, rgb: (rgb & 0xFF_FFFF).max(0x01_0101 * i32::from(rgb & 0xFF_FFFF == 0)) });
}
pub fn spawn_pool(entity: i32) {
    ask(Effect::Pool { entity });
}
pub fn clear_surface_blood() {
    ask(Effect::Clear);
}
/// `spawnExplosion`: a blast the client is not told of by the server.
pub fn spawn_explosion(centre: V3, radius: f32) {
    if radius > 0.0 {
        ask(Effect::Explosion { centre, radius });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_registered_item_goes_before_the_guess() {
        register_hard_item("api:bone_plate", 0x11_2233);
        register_soft_item("api:iron_cloak");
        assert_eq!(item_hardness("api:bone_plate"), Some(0x11_2233));
        assert_eq!(item_hardness("api:iron_cloak"), Some(-1));
        unregister_item("api:iron_cloak");
        assert_eq!(item_hardness("api:iron_cloak"), None);
    }
}
