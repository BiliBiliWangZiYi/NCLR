// SPDX-License-Identifier: GPL-3.0-or-later
use super::{Game, commands::Target};
use horizon_client::{brewing, effects::EffectInstance, entities::Experience, lan::playerdata};
use horizon_core::nbt::{JavaString,Tag};use horizon_world::{
    attribute_map::ValueKind,

};








#[derive(Clone, Debug, PartialEq)]
pub struct NativeEffect {

    pub id: String,

    pub amplifier: u8,

    pub duration: i32,

    pub ambient: bool,

    pub particles: bool,
}



fn instance(effect: &NativeEffect) -> Option<EffectInstance> {
    let def = brewing::effect(&effect.id)?;
    if effect.duration == 0 || effect.duration < -1 {
        return None;
    }
    let mut e = EffectInstance::new(def.id, effect.duration, i32::from(effect.amplifier));
    e.ambient = effect.ambient;
    e.visible = effect.particles;
    Some(e)
}

fn native_effect(e: &EffectInstance) -> NativeEffect {
    NativeEffect {
        id: brewing::namespaced(e.id).to_owned(),
        amplifier: e.amplifier.clamp(0, 255) as u8,
        duration: e.duration,
        ambient: e.ambient,
        particles: e.visible,
    }
}


fn namespaced(id: &str) -> String {
    if id.contains(':') {
        id.to_owned()
    } else {
        format!("minecraft:{id}")
    }
}










#[derive(Clone, Copy)]
enum Place {

    Acting,

    Guest(usize),
}


pub(crate) trait KstPlayer {
fn native_place(&self, uuid: u128) -> Option<Place>;
fn native_player_turn<T>(&mut self, uuid: u128, f: impl FnOnce(&mut Self) -> T) -> Option<T>;
fn native_player_food(&self, uuid: u128) -> Option<(i32, f32, f32)>;
fn native_set_player_status(
        &mut self,
        uuid: u128,
        health: Option<f32>,
        food: Option<(i32, f32, f32)>,
        xp: Option<(i32, f32, i32)>,
    ) -> bool;
fn native_effects(&self, uuid: u128) -> Option<Vec<NativeEffect>>;
fn native_add_effect(&mut self, uuid: u128, effect: &NativeEffect) -> bool;
fn native_attribute(&mut self, uuid: u128, attribute: &str) -> Option<(f64, f64)>;
}
impl KstPlayer for Game<'_> {
fn native_place(&self, uuid: u128) -> Option<Place> {
        if self.lan_acting.is_some() {
            return (self.lan_acting_uuid == Some(uuid) && self.player.is_some())
                .then_some(Place::Acting);
        }
        let host = self.lan.as_ref()?;
        host.hub
            .guests
            .iter()
            .position(|g| g.uuid == uuid && g.placed && !g.released)
            .map(Place::Guest)
    }
fn native_player_turn<T>(&mut self, uuid: u128, f: impl FnOnce(&mut Self) -> T) -> Option<T> {
        match self.native_place(uuid)? {
            Place::Acting => {
                if self.player.as_ref()?.health.dead_or_dying() {
                    return None;
                }
                Some(f(self))
            }
            Place::Guest(i) => {
                let g = &self.lan.as_ref()?.hub.guests[i];
                if g.dead {
                    return None;
                }
                let conn = g.conn;
                self.for_player(Target::Guest(conn), f)
            }
        }
    }
fn native_player_food(&self, uuid: u128) -> Option<(i32, f32, f32)> {
        match self.native_place(uuid)? {
            Place::Acting => {
                let food = &self.player.as_ref()?.health.food;
                Some((food.food, food.saturation, food.exhaustion))
            }
            Place::Guest(i) => {
                let g = &self.lan.as_ref()?.hub.guests[i];
                let exhaustion = match (&g.motion, &g.loaded_body) {
                    (Some(m), _) => m.health.food.exhaustion,
                    (None, Some(body)) => body.food_exhaustion,
                    (None, None) => 0.0,
                };
                Some((g.food, g.saturation, exhaustion))
            }
        }
    }
fn native_set_player_status(
        &mut self,
        uuid: u128,
        health: Option<f32>,
        food: Option<(i32, f32, f32)>,
        xp: Option<(i32, f32, i32)>,
    ) -> bool {
        let bad_food = food.is_some_and(|(_, s, e)| !s.is_finite() || !e.is_finite());
        let bad_xp = xp.is_some_and(|(l, p, t)| l < 0 || t < 0 || !(0.0..=1.0).contains(&p));
        if health.is_some_and(|h| !h.is_finite()) || bad_food || bad_xp {
            return false;
        }
        let food = food.map(|(level, saturation, exhaustion)| {

            (
                level.clamp(0, 20),
                saturation.max(0.0),
                exhaustion.clamp(0.0, 40.0),
            )
        });
        self.native_player_turn(uuid, |game| {
            if let (Some((level, saturation, exhaustion)), Some(p)) = (food, game.player.as_mut()) {
                p.health.food.food = level;
                p.health.food.saturation = saturation;
                p.health.food.exhaustion = exhaustion;


                if let (Some(conn), Some(host)) = (game.lan_acting, game.lan.as_mut())
{host.hub.guests.update_connection(conn,|g|{g.food=level;g.saturation=saturation;});}
            }
            if let Some((level, progress, total)) = xp {
game.experience=Experience{score:game.experience.score,
                    level,
                    progress,
                    total,
                };
            }
            if let (Some(health), Some(p)) = (health, game.player.as_mut()) {
                if health > 0.0 {
                    let _ = p.set_health(health, false);
                    let _ = p.clamp_health_to_max();
                } else {

                    let _ = p.set_health(0.0, false);
                    game.ui.death_cause = Some("death.attack.generic".into());
                }
            }
        })
        .is_some()
    }
fn native_effects(&self, uuid: u128) -> Option<Vec<NativeEffect>> {
        let list = match self.native_place(uuid)? {
            Place::Acting => &self.potions.effects.list,
            Place::Guest(i) => &self.lan.as_ref()?.hub.guests[i].effects.list,
        };
        Some(list.iter().map(native_effect).collect())
    }
fn native_add_effect(&mut self, uuid: u128, effect: &NativeEffect) -> bool {
        let Some(e) = instance(effect) else {
            return false;
        };
        self.native_player_turn(uuid, |game| game.add_player_effect(e))
            .unwrap_or(false)
    }
fn native_attribute(&mut self, uuid: u128, attribute: &str) -> Option<(f64, f64)> {
        let id = namespaced(attribute);
        let motion = match self.native_place(uuid)? {
            Place::Acting => self.player.as_mut()?,
Place::Guest(i)=>{let guests=&mut self.lan.as_mut()?.hub.guests;let conn=guests[i].conn;guests.motion_mut(conn)?},
        };
        let key = motion.attributes.key(&id)?;
        let base = motion.attributes.value(Some(key.clone()), ValueKind::Base);
        let value = motion.attributes.value(Some(key), ValueKind::Computed);
        Some((base.ok()?, value.ok()?))
    }
}
