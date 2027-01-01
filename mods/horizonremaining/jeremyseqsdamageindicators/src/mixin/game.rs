// `events/DamageHandler`, `damage_text/DamageTextHandler`, `damage_text/DamageTextRenderer`,
// `damage_text/HealthBarRenderer` and `mixin/PlayerAttackMixin`, on the client's world.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::Instant;

use horizon_client::hud::{HudBatch, rgba};
use horizon_client::mesher::Vertex;
use horizon_client::text::Text;
use horizon_core::geometry::{Vec3, traverse_blocks};
use horizon_protocol::entity_data::Value;
use horizon_protocol::packets::play::Clientbound;
use mod_jeremyseqsdamageindicators::{config, overlay};

use crate::game::Game;

/// `player.getLastDamageSource()`, per entity: kept 40 ticks.
#[derive(Clone, Copy)]
struct Hurt {
    cause: Option<i32>,
    direct: Option<i32>,
    position: Option<[f64; 3]>,
    stamp: i64,
}

struct DamageText {
    at: [f64; 3],
    damage: f32,
    born: Instant,
}

#[derive(Default)]
struct State {
    /// `DATA_HEALTH_ID` as received: Horizon's client doesn't keep it.
    synced: HashMap<i32, f32>,
    hurt: HashMap<i32, Hurt>,
    /// `CritTracker.lastAttackWasCrit`
    crit: bool,
    last_health: Option<f32>,
    /// The tick the player's health last dropped, until its direction is known.
    took: Option<i64>,
    /// `ClientboundHurtAnimationPacket`'s yaw for the player, and its tick.
    tilt: Option<(f32, i64)>,
    /// `lastHealthForOtherEntities`
    others: HashMap<i32, f32>,
    texts: Vec<DamageText>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    f(STATE.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default())
}

pub(crate) fn packet(game: &Game<'_>, packet: &Clientbound) {
    let time = game.world.game_time as i64;
    match packet {
        Clientbound::Login(_) | Clientbound::Respawn(_) => with(|s| *s = State::default()),
        Clientbound::AddEntity(p) => with(|s| {
            s.synced.remove(&p.id);
            s.hurt.remove(&p.id);
        }),
        Clientbound::RemoveEntities(p) => with(|s| {
            for id in &p.ids {
                s.synced.remove(id);
                s.hurt.remove(id);
            }
        }),
        Clientbound::SetEntityData(p) => with(|s| {
            for (index, _, value) in &p.values {
                if let (9, Value::Float(health)) = (*index, value) {
                    s.synced.insert(p.id, *health);
                }
            }
        }),
        // `handleEntityEvent(3)`: `setHealth(0)`.
        Clientbound::EntityEvent(p) if p.event == 3 => with(|s| {
            s.synced.insert(p.id, 0.0);
        }),
        Clientbound::DamageEvent(p) => with(|s| {
            let hurt = Hurt { cause: p.cause, direct: p.direct, position: p.position, stamp: time };
            s.hurt.insert(p.id, hurt);
        }),
        Clientbound::HurtAnimation(p) if game.remote.as_ref().is_some_and(|r| r.entity_id == p.id) => with(|s| {
            s.tilt = Some((p.yaw, time));
        }),
        _ => {}
    }
}

pub(crate) fn attack(game: &mut Game<'_>) {
    let strength = game.hand_strength.scale(0.5, game.main_hand_attack_speed());
    let blind = game.potions.effects.get("blindness").is_some();
    let passenger = game.riding.is_some();
    let crit = game.player.as_ref().is_some_and(|p| {
        strength > 0.9
            && p.fall_distance > 0.0
            && !p.ground.on_ground
            && !p.on_climbable
            && !p.fluids.was_touching_water
            && !blind
            && !passenger
    });
    with(|s| s.crit = crit);
}

/// A living entity of the client's world.
struct Living {
    id: i32,
    position: [f64; 3],
    bounds: [[f64; 3]; 2],
    eye: f32,
}

fn living(game: &Game<'_>, alpha: f32) -> Vec<Living> {
    let own = game.remote.as_ref().map(|r| r.entity_id);
    let mut found = Vec::new();
    game.for_each_debug_hitbox(alpha, |id, _, parent, shape| {
        let id = id as i32;
        if shape.living && parent.is_none() && Some(id) != own {
            found.push(Living { id, position: shape.position, bounds: shape.bounds, eye: shape.eye });
        }
    });
    found
}

fn max_health(game: &Game<'_>, id: i32) -> f32 {
    if let Some(m) = game.mobs.iter().find(|m| m.id == id as u32) {
        horizon_client::mobs::finalize::max_health(m)
    } else if game.dragon.as_ref().is_some_and(|d| d.id as i32 == id) {
        200.0
    } else {
        20.0
    }
}

fn health(game: &Game<'_>, s: &State, id: i32) -> f32 {
    s.synced.get(&id).copied().unwrap_or_else(|| max_health(game, id))
}

/// `DamageHandler.onClientTick`
pub(crate) fn tick(game: &mut Game<'_>) {
    let Some(own) = game.remote.as_ref().map(|r| r.entity_id) else {
        return;
    };
    let Some(player) = game.player.as_ref() else {
        overlay::set_viewer(None);
        return;
    };
    let position = [player.position.x, player.position.y, player.position.z];
    let current = player.health.health();
    overlay::set_viewer(Some(overlay::Viewer { position, yaw: game.yaw, hud_hidden: game.ui.hide_gui }));
    let config = config::get();
    let time = game.world.game_time as i64;
    let entities = living(game, 1.0);
    let positions: HashMap<i32, [f64; 3]> = entities.iter().map(|e| (e.id, e.position)).collect();

    with(|s| {
        if config.directional {
            if s.last_health.is_some_and(|last| current < last) {
                s.took = Some(time);
            }
            s.last_health = Some(current);
            // The direction can arrive a tick or two after the health.
            if let Some(took) = s.took {
                let source = s.hurt.get(&own).filter(|h| time - h.stamp <= 40).and_then(|h| {
                    h.position.or_else(|| h.direct.and_then(|id| positions.get(&id).copied()))
                });
                // Horizon's server names no source in a player's damage event: the hit's direction
                // is what its hurt tilt carries, 0 (due east exactly) when it has none.
                let source = source.or_else(|| {
                    let (tilt, stamp) = s.tilt?;
                    let angle = f64::from(tilt + game.yaw).rem_euclid(360.0);
                    let none = angle < 0.05 || angle > 359.95;
                    (stamp + 5 >= took && !none).then(|| {
                        let angle = angle.to_radians();
                        // A melee attacker's distance, so moving turns the arrow as theirs would.
                        [position[0] + 3.0 * angle.cos(), position[1], position[2] + 3.0 * angle.sin()]
                    })
                });
                if let Some(source) = source {
                    overlay::trigger_overlay(source);
                    s.took = None;
                    s.tilt = None;
                } else if time - took > 5 {
                    s.took = None;
                }
            }
        }

        let mut in_range = HashSet::new();
        for e in &entities {
            // `level.getEntities(player, aabb)`: the box within 50 blocks each way.
            let near = (0..3).all(|k| e.bounds[0][k] <= position[k] + 50.0 && e.bounds[1][k] >= position[k] - 50.0);
            if !near {
                continue;
            }
            in_range.insert(e.id);
            let now = health(game, s, e.id);
            if let Some(&before) = s.others.get(&e.id)
                && now < before
            {
                let cause = s.hurt.get(&e.id).filter(|h| time - h.stamp <= 40).and_then(|h| h.cause);
                if cause == Some(own) {
                    overlay::trigger_hitmarker(now <= 0.0, s.crit);
                }
                if config.damage_text {
                    s.texts.push(DamageText {
                        at: [e.position[0], e.position[1] + f64::from(e.eye), e.position[2]],
                        damage: before - now,
                        born: Instant::now(),
                    });
                }
            }
            s.others.insert(e.id, now);
        }
        s.others.retain(|id, _| in_range.contains(id));
        s.texts.retain(|t| t.born.elapsed().as_millis() <= 1000);
    });
}

/// `level.clip(..)` from `from` to `to` hits no block's collider (and, with `fluids`, no fluid).
fn clear(game: &Game<'_>, from: [f64; 3], to: [f64; 3], fluids: bool) -> bool {
    let a = Vec3::new(from[0], from[1], from[2]);
    let b = Vec3::new(to[0], to[1], to[2]);
    if game.clip_collider(a, b).is_some() {
        return false;
    }
    !fluids
        || !matches!(
            traverse_blocks(a, b, 512, |p| {
                let state = game.world.block(p.x, p.y, p.z);
                (!matches!(game.res.facts().get(state).fluid, horizon_client::blocks::Fluid::None)).then_some(())
            }),
            Ok(Some(()))
        )
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt()
}

/// One line of `SEE_THROUGH` text, full bright, centred on `at` and facing the camera,
/// `unit` blocks to a text pixel, `lift` text pixels up.
#[allow(clippy::too_many_arguments)]
fn submit(
    game: &Game<'_>,
    batch: &mut HudBatch,
    camera: glam::DVec3,
    at: [f64; 3],
    text: &str,
    color: u32,
    unit: f32,
    lift: f32,
    out: &mut Vec<Vertex>,
) {
    let (right, up, _) = game.name_tag_camera_basis();
    let (right, up) = (right.as_vec3() * unit, up.as_vec3() * unit);
    let origin = (glam::DVec3::from_array(at) - camera).as_vec3();
    let width = game.gui.atlas.font.width_text(&Text::literal(text)).ceil();
    batch.vertices.clear();
    batch.text(&game.gui.atlas, text, -width / 2.0, -4.5 - lift, color, false);
    for quad in batch.vertices.as_chunks::<6>().0 {
        // The corners from the bottom left, as the world draws quads.
        for v in [quad[5], quad[2], quad[1], quad[0]] {
            let pos = origin + right * v.pos[0] - up * v.pos[1];
            out.push(v.world_text_vertex(pos.to_array(), 2, 0));
        }
    }
}

fn damage_color(damage: f32, alpha: f32) -> u32 {
    let (r, g, b) = if damage > 15.0 {
        (0, 0, 0)
    } else if damage > 10.0 {
        (255, 34, 34)
    } else if damage > 7.0 {
        (255, 130, 0)
    } else {
        (255, 240, 0)
    };
    rgba(r, g, b, (alpha * 255.0 + 0.5) as u8)
}

/// `isNametagShowing`
fn name_tag_showing(game: &Game<'_>, e: &Living, picked: bool) -> bool {
    if game.ui.hide_gui {
        return false;
    }
    let mob = game.mobs.iter().find(|m| m.id == e.id as u32);
    let stand = game.armor_stands.iter().find(|a| a.id == e.id as u32);
    let player = mob.is_none() && stand.is_none();
    if mob.is_some_and(|m| m.invisible) {
        return false;
    }
    let ridden = game.remote.as_ref().is_some_and(|r| r.passenger_vehicles.values().any(|s| s.vehicle == e.id as u32));
    if ridden {
        return false;
    }
    let own = game.player.as_ref().map(|p| [p.position.x, p.position.y, p.position.z]);
    if own.is_none_or(|own| distance(own, e.position) >= 64.0) {
        return false;
    }
    player
        || stand.is_some_and(|a| !a.invisible && a.custom_name.is_some() && (a.name_visible || picked))
        || mob.is_some_and(|m| m.custom_name.is_some() && (m.name_visible || picked))
}

pub(crate) fn render(game: &mut Game<'_>, camera: glam::DVec3, alpha: f64, see_through: &mut Vec<Vertex>) {
    if game.remote.is_none() {
        return;
    }
    let Some(player) = game.player.as_ref() else {
        return;
    };
    let config = config::get();
    let eye = game.eye_position().unwrap_or([player.position.x, player.position.y + 1.62, player.position.z]);
    let mut batch = HudBatch::scratch([1, 1]);

    let texts: Vec<([f64; 3], f32, f32)> = with(|s| {
        s.texts
            .iter()
            .map(|t| (t.at, t.damage, t.born.elapsed().as_millis() as f32))
            .collect()
    });
    for (at, damage, age) in texts {
        if age > 1000.0 || distance(at, eye) > 128.0 || !clear(game, at, eye, false) {
            continue;
        }
        let progress = age / 1000.0;
        let alpha8 = ((1.0 - progress) * 255.0 + 0.5) as i32;
        if alpha8 <= 25 {
            continue;
        }
        let scale = 1.0 + 0.5 * (1.0 - progress);
        let color = damage_color(damage, alpha8 as f32 / 255.0);
        // `String.format("%.0f")` rounds a half up, Rust's `{:.0}` to even.
        let text = format!("{}", (damage + 0.5).floor() as i64);
        submit(game, &mut batch, camera, at, &text, color, 0.025 * scale, progress * 25.0, see_through);
    }

    if !config.health_bar || game.ui.hide_gui {
        return;
    }
    let target = match game.crosshair_target() {
        Some(mod_api::CrosshairTarget::Entity { entity, .. }) => Some(entity.id() as i32),
        _ => None,
    };
    let bars: Vec<(i32, f32)> = with(|s| {
        if config.only_show_target {
            target.and_then(|id| s.others.get(&id).map(|h| (id, *h))).into_iter().collect()
        } else {
            s.others.iter().map(|(id, h)| (*id, *h)).collect()
        }
    });
    if bars.is_empty() {
        return;
    }
    let entities = living(game, alpha as f32);
    for (id, health) in bars {
        let Some(e) = entities.iter().find(|e| e.id == id) else {
            continue;
        };
        let height = e.bounds[1][1] - e.bounds[0][1];
        let mut at = [e.position[0], e.position[1] + height + 0.4, e.position[2]];
        if distance(at, eye) > 20.0 || !clear(game, at, eye, true) {
            continue;
        }
        if name_tag_showing(game, e, target == Some(id)) {
            at[1] += 0.3;
        }
        let text = format!("{} / {}", (health + 0.5).floor() as i64, max_health(game, id).ceil() as i64);
        submit(game, &mut batch, camera, at, &text, u32::MAX, 0.025, 0.0, see_through);
    }
}
