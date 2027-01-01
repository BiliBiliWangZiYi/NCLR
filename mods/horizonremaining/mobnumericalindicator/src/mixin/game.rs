use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::Instant;

use horizon_client::hud::{HudBatch, rgba};
use horizon_client::mesher::Vertex;
use horizon_client::text::Text;
use horizon_core::geometry::Vec3;
use horizon_protocol::entity_data::Value;
use horizon_protocol::packets::play::{self, Clientbound};
use mod_mobnumericalindicator::config::{self, Config};

use crate::game::Game;

const ICON: f32 = 9.0;
const GAP: f32 = 2.0;
const ROW: f32 = 12.0;
const WHITE: u32 = 0xFFFF_FFFF;

/// `ClientEffectCache.CachedEffect`
struct Effect {
    id: i32,
    name: String,
    received: i64,
    duration: i32,
}

impl Effect {
    fn remaining_seconds(&self, time: i64) -> i64 {
        let remaining = i64::from(self.duration) - (time - self.received);
        if remaining <= 0 { 0 } else { (remaining + 19) / 20 }
    }
}

/// What the client was told about an entity. Horizon's client keeps neither a mob's health
/// nor its armour attribute, so they are read here.
#[derive(Default)]
struct Seen {
    health: Option<f32>,
    air: Option<i32>,
    frozen: i32,
    flags: i8,
    armor: Option<i32>,
    effects: Vec<Effect>,
}

/// The renderer's maps: the last shown health and the floating numbers.
#[derive(Default)]
struct Shown {
    health: Option<i32>,
    damage: Option<(String, Instant)>,
    heal: Option<(String, Instant)>,
}

#[derive(Default)]
struct State {
    seen: HashMap<i32, Seen>,
    shown: HashMap<i32, Shown>,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Mutex::default);

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    f(&mut STATE.lock().unwrap_or_else(|e| e.into_inner()))
}

/// `AttributeInstance.getValue`
fn attribute_value(s: &play::AttributeSnapshot) -> f64 {
    let amounts = |op: i32| s.modifiers.iter().filter(move |m| m.operation == op).map(|m| m.amount);
    let base = s.base + amounts(0).sum::<f64>();
    let mut value = base + amounts(1).map(|a| base * a).sum::<f64>();
    for amount in amounts(2) {
        value *= 1.0 + amount;
    }
    value
}

pub(crate) fn packet(game: &Game<'_>, packet: &Clientbound) {
    let time = game.world.game_time as i64;
    match packet {
        Clientbound::Login(_) | Clientbound::Respawn(_) => with(|s| *s = State::default()),
        // `ENTITY_UNLOAD`
        Clientbound::AddEntity(p) => with(|s| {
            s.seen.remove(&p.id);
            s.shown.remove(&p.id);
        }),
        Clientbound::RemoveEntities(p) => with(|s| {
            for id in &p.ids {
                s.seen.remove(id);
                s.shown.remove(id);
            }
        }),
        Clientbound::SetEntityData(p) => with(|s| {
            let seen = s.seen.entry(p.id).or_default();
            for (index, _, value) in &p.values {
                match (*index, value) {
                    (0, Value::Byte(flags)) => seen.flags = *flags,
                    (1, Value::Int(air)) => seen.air = Some(*air),
                    (7, Value::Int(ticks)) => seen.frozen = *ticks,
                    (9, Value::Float(health)) => seen.health = Some(*health),
                    _ => {}
                }
            }
        }),
        Clientbound::EntityEvent(p) if p.event == 3 => with(|s| s.seen.entry(p.id).or_default().health = Some(0.0)),
        Clientbound::UpdateAttributes(p) => {
            let Some(armor) = game.motion.attributes.id("minecraft:armor") else { return };
            if let Some(snapshot) = p.values.iter().find(|v| v.attribute == armor.registry_id()) {
                let value = attribute_value(snapshot).clamp(0.0, 30.0).floor() as i32;
                with(|s| s.seen.entry(p.id).or_default().armor = Some(value));
            }
        }
        // `handleUpdateMobEffect`
        Clientbound::UpdateMobEffect(p) => {
            let name = game
                .remote
                .as_ref()
                .and_then(|r| r.builtin.get("minecraft:mob_effect")?.name(p.effect))
                .map(str::to_owned);
            let Some(name) = name else { return };
            with(|s| {
                let effects = &mut s.seen.entry(p.id).or_default().effects;
                let effect = Effect { id: p.effect, name, received: time, duration: p.duration };
                match effects.iter_mut().find(|e| e.id == p.effect) {
                    Some(old) => *old = effect,
                    None => effects.push(effect),
                }
            });
        }
        Clientbound::RemoveMobEffect(p) => with(|s| {
            if let Some(seen) = s.seen.get_mut(&p.id) {
                seen.effects.retain(|e| e.id != p.effect);
            }
        }),
        _ => {}
    }
}

struct Living {
    id: i32,
    position: [f64; 3],
    bounds: [[f64; 3]; 2],
    eye: f32,
}

/// `ClipContext.Block.VISUAL`: glass, panes, bars and barriers have no visual shape.
fn line_of_sight(game: &Game<'_>, from: [f64; 3], to: [f64; 3]) -> bool {
    let to_v = Vec3::new(to[0], to[1], to[2]);
    let delta = glam::DVec3::from_array(to) - glam::DVec3::from_array(from);
    let length = delta.length();
    if length < 1e-6 {
        return true;
    }
    let step = delta / length;
    let mut at = glam::DVec3::from_array(from);
    for _ in 0..32 {
        let Some(hit) = game.clip_collider(Vec3::new(at.x, at.y, at.z), to_v) else { return true };
        let hit = glam::DVec3::new(hit.x, hit.y, hit.z);
        let inside = hit + step * 1e-4;
        let block = inside.floor();
        let state = game.world.block(block.x as i32, block.y as i32, block.z as i32);
        let name = &game.res.facts().get(state).name;
        if !(name.contains("glass") || name.ends_with("_bars") || name.ends_with(":barrier") || name.ends_with("copper_grate")) {
            return false;
        }
        at = inside;
        while at.floor() == block {
            at += step * 0.05;
        }
        if (at - glam::DVec3::from_array(from)).length() >= length {
            return true;
        }
    }
    false
}

/// `AABB.clip` along the player's look, `maxDistance` long.
fn looked_at(game: &Game<'_>, eye: [f64; 3], e: &Living, reach: f64) -> bool {
    let (yaw, pitch) = (f64::from(game.yaw).to_radians(), f64::from(game.pitch).to_radians());
    let look = [-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos()];
    let half = (e.bounds[1][0] - e.bounds[0][0]) / 2.0;
    let height = e.bounds[1][1] - e.bounds[0][1];
    let low = [e.position[0] - half, e.position[1], e.position[2] - half];
    let high = [e.position[0] + half, e.position[1] + height, e.position[2] + half];
    // `AABB.clip` finds no entry face from inside the box.
    if (0..3).all(|a| eye[a] > low[a] && eye[a] < high[a]) {
        return false;
    }
    let (mut near, mut far) = (0.0f64, reach);
    for axis in 0..3 {
        if look[axis].abs() < 1e-9 {
            if eye[axis] < low[axis] || eye[axis] > high[axis] {
                return false;
            }
            continue;
        }
        let a = (low[axis] - eye[axis]) / look[axis];
        let b = (high[axis] - eye[axis]) / look[axis];
        near = near.max(a.min(b));
        far = far.min(a.max(b));
    }
    near <= far
}

/// What the mob can be asked: `canWearArmor`.
fn can_wear_armor(kind: &str) -> bool {
    matches!(
        kind.trim_start_matches("minecraft:"),
        "zombie" | "zombie_villager" | "husk" | "drowned" | "zombified_piglin" | "skeleton" | "stray"
            | "wither_skeleton" | "bogged" | "parched" | "piglin" | "piglin_brute" | "horse" | "nautilus"
            | "zombie_nautilus" | "wolf" | "armor_stand"
    )
}

struct Snapshot {
    health: f32,
    max_health: f32,
    armor: i32,
    air: i32,
    max_air: i32,
    invisible: bool,
    frozen: bool,
    wearing_armor: bool,
    can_wear: bool,
    on_fire: bool,
    absorbing: bool,
    withered: bool,
    poisoned: bool,
    effects: Vec<(String, i64)>,
}

fn snapshot(game: &Game<'_>, id: i32, time: i64) -> Snapshot {
    use horizon_items::equipment::{CHEST, FEET, HEAD, LEGS};
    let mob = game.mobs.iter().find(|m| m.id == id as u32);
    let stand = game.armor_stands.iter().find(|a| a.id == id as u32);
    let equipment = mob.map(|m| &m.extra.equipment).or_else(|| stand.map(|a| &a.equipment));
    let max_health = match mob {
        Some(m) => horizon_client::mobs::finalize::max_health(m),
        None if game.dragon.as_ref().is_some_and(|d| d.id as i32 == id) => 200.0,
        None => 20.0,
    };
    let max_air = mob.map_or(300, |m| m.max_air_supply());
    let kind: &str = match (mob, stand) {
        (Some(m), _) => &m.kind.id[..],
        (None, Some(_)) => "armor_stand",
        _ => "",
    };
    let worn = equipment.map(|equipment| {
        [HEAD, CHEST, LEGS, FEET].into_iter().any(|slot| {
            equipment
                .get(slot)
                .is_some_and(|stack| horizon_client::item_sync::equippable(stack, game.res.items()).is_some())
        })
    });
    with(|s| {
        let seen = s.seen.entry(id).or_default();
        let has = |name: &str| seen.effects.iter().any(|e| e.name.trim_start_matches("minecraft:") == name);
        let armor = seen.armor.unwrap_or_else(|| mob.map_or(0, |m| m.kind.armor as i32));
        Snapshot {
            health: seen.health.unwrap_or(max_health),
            max_health,
            armor,
            air: seen.air.unwrap_or(max_air),
            max_air,
            invisible: seen.flags & 0x20 != 0 || mob.is_some_and(|m| m.invisible),
            frozen: seen.frozen >= 140,
            // Other players' equipment isn't kept by entity id: their armour points stand in.
            wearing_armor: worn.unwrap_or(armor > 0),
            can_wear: can_wear_armor(kind),
            on_fire: seen.flags & 1 != 0,
            absorbing: has("absorption"),
            withered: has("wither"),
            poisoned: has("poison"),
            effects: seen
                .effects
                .iter()
                .map(|e| (e.name.clone(), e.remaining_seconds(time)))
                .filter(|(_, secs)| *secs != 0)
                .collect(),
        }
    })
}

/// The quads of one indicator, in font pixels with y down, turned to the camera.
struct Canvas<'a> {
    batch: HudBatch,
    out: &'a mut Vec<Vertex>,
    origin: glam::Vec3,
    right: glam::Vec3,
    up: glam::Vec3,
    light: u32,
    layer: u32,
    quads: u32,
}

impl Canvas<'_> {
    fn flush(&mut self) {
        for quad in self.batch.vertices.as_chunks::<6>().0 {
            // Later quads sit a hair nearer, so they cover earlier ones in the same plane.
            let nearer = -self.origin.normalize_or_zero() * (self.quads as f32 * 0.0002);
            self.quads += 1;
            for v in [quad[5], quad[2], quad[1], quad[0]] {
                let pos = self.origin + nearer + self.right * v.pos[0] - self.up * v.pos[1];
                self.out.push(v.world_text_vertex(pos.to_array(), self.layer, self.light));
            }
        }
        self.batch.vertices.clear();
    }

    fn sprite(&mut self, game: &Game<'_>, name: &str, x: f32, y: f32) {
        let sprites = &game.gui.atlas.sprites;
        // The HUD's sprites are kept under their texture path, the effect icons under their id.
        if let Some(rect) = sprites.get(name).or_else(|| sprites.get(&format!("gui/sprites/{name}"))) {
            self.batch.rect_uv(x, y, ICON, ICON, *rect, WHITE);
            self.flush();
        }
    }

    fn text(&mut self, game: &Game<'_>, text: &str, x: f32, y: f32, color: u32, shadow: bool) {
        self.batch.text(&game.gui.atlas, text, x, y, color, shadow);
        self.flush();
    }
}

fn width(game: &Game<'_>, text: &str) -> f32 {
    game.gui.atlas.font.width_text(&Text::literal(text)).ceil()
}

/// `MobIndicatorRenderer.render` for every living entity the level draws.
pub(crate) fn render(game: &mut Game<'_>, camera: glam::DVec3, alpha: f64, out: &mut Vec<Vertex>) {
    let Some(own) = game.remote.as_ref().map(|r| r.entity_id) else { return };
    let Some(player) = game.player.as_ref() else { return };
    let feet = glam::DVec3::new(player.position.x, player.position.y, player.position.z);
    let eye = game.eye_position().unwrap_or([feet.x, feet.y + 1.62, feet.z]);
    let vehicle = game.riding.map(|v| v as i32);
    let cfg: Config = config::get();
    let time = game.world.game_time as i64;
    let hardcore = game.level.hardcore;

    let mut entities = Vec::new();
    game.for_each_debug_hitbox(alpha as f32, |id, _, parent, shape| {
        let id = id as i32;
        if shape.living && parent.is_none() && id != own && Some(id) != vehicle {
            entities.push(Living { id, position: shape.position, bounds: shape.bounds, eye: shape.eye });
        }
    });

    for e in entities {
        let dist = feet.distance(glam::DVec3::from_array(e.position));
        if dist > f64::from(cfg.max_distance) {
            continue;
        }
        let snap = snapshot(game, e.id, time);
        if !cfg.show_when_invisible && snap.invisible {
            continue;
        }
        // `showWhenAggressive` reads `Mob.getTarget()`, which is always null on a client.
        let show = cfg.show_always
            || (cfg.show_when_damaged && snap.health < snap.max_health)
            || (cfg.show_when_looked_at && looked_at(game, eye, &e, f64::from(cfg.max_distance)));
        if !show {
            continue;
        }
        let height = e.bounds[1][1] - e.bounds[0][1];
        let middle = [e.position[0], e.position[1] + height / 2.0, e.position[2]];
        if !line_of_sight(game, camera.to_array(), middle) {
            continue;
        }
        let current = snap.health.ceil() as i32;
        let (damage, heal) = with(|s| {
            let shown = s.shown.entry(e.id).or_default();
            if let Some(prev) = shown.health {
                if current < prev {
                    shown.damage = Some((format!("-{}", prev - current), Instant::now()));
                } else if current > prev {
                    shown.heal = Some((format!("+{}", current - prev), Instant::now()));
                }
            }
            shown.health = Some(current);
            let live = |f: &mut Option<(String, Instant)>| {
                if f.as_ref().is_some_and(|(_, start)| start.elapsed().as_millis() >= 1000) {
                    *f = None;
                }
                f.as_ref().map(|(text, start)| {
                    let elapsed = start.elapsed().as_millis() as f32 / 1000.0;
                    (text.clone(), 7.0 * (1.0 - (1.0 - elapsed).powi(5)))
                })
            };
            (live(&mut shown.damage), live(&mut shown.heal))
        });

        let scale = cfg.scale * (1.0 - (dist / f64::from(cfg.max_distance)) * 0.5) as f32;
        let at = glam::DVec3::new(
            e.position[0],
            e.position[1] + height + 0.5 + f64::from(cfg.y_offset) * 0.1,
            e.position[2],
        );
        let light = game.world.light(
            e.position[0].floor() as i32,
            (e.position[1] + f64::from(e.eye)).floor() as i32,
            e.position[2].floor() as i32,
        );
        let block = if snap.on_fire { 15 } else { light & 15 };
        let (right, up, _) = game.name_tag_camera_basis();
        let unit = 0.025 * scale;
        let layer = if game.gui.atlas.text_shaders.has_normal() { horizon_client::gfx::WORLD_TEXT_OVERLAY } else { 0 };
        game.mark_entity(out.len(), "minecraft:name_tag");
        let mut canvas = Canvas {
            batch: HudBatch::scratch([1, 1]),
            out: &mut *out,
            origin: (at - camera).as_vec3(),
            right: right.as_vec3() * unit,
            up: up.as_vec3() * unit,
            light: (u32::from(light >> 4) * 16) | ((u32::from(block) * 16) << 8),
            layer,
            quads: 0,
        };
        let shadow = cfg.show_text_shadow;

        if !snap.effects.is_empty() {
            let row: f32 =
                snap.effects.iter().map(|(_, secs)| ICON + GAP + width(game, &secs.to_string()) + GAP * 2.0).sum();
            let mut x = -(row / 2.0).trunc();
            for (name, secs) in &snap.effects {
                let sprite = format!("mob_effect/{}", name.trim_start_matches("minecraft:"));
                canvas.sprite(game, &sprite, x, -ROW);
                x += ICON + GAP;
                let secs = secs.to_string();
                canvas.text(game, &secs, x, -ROW + 1.0, WHITE, shadow);
                x += width(game, &secs) + GAP * 2.0;
            }
        }

        let has_armor = snap.wearing_armor || (cfg.show_armor_at_zero && snap.can_wear);
        let has_air = snap.air < snap.max_air;
        let health = current.to_string();
        let armor = snap.armor.to_string();
        let air = (snap.air / 20).max(0).to_string();
        let mut row = ICON + GAP + width(game, &health) + GAP * 2.0;
        if has_armor {
            row += ICON + GAP + width(game, &armor) + GAP * 2.0;
        }
        if has_air {
            row += ICON + GAP + width(game, &air);
        }
        let mut x = -(row / 2.0).trunc();
        let heart_x = x;
        let kind = if snap.absorbing {
            Some("absorbing")
        } else if snap.withered {
            Some("withered")
        } else if snap.poisoned {
            Some("poisoned")
        } else if snap.frozen {
            Some("frozen")
        } else {
            None
        };
        let heart = match (kind, hardcore) {
            (None, false) => "hud/heart/full".to_owned(),
            (None, true) => "hud/heart/hardcore_full".to_owned(),
            (Some(kind), false) => format!("hud/heart/{kind}_full"),
            (Some(kind), true) => format!("hud/heart/{kind}_hardcore_full"),
        };
        let container = if hardcore { "hud/heart/container_hardcore" } else { "hud/heart/container" };
        canvas.sprite(game, container, x, 0.0);
        canvas.sprite(game, &heart, x, 0.0);
        x += ICON + GAP;
        canvas.text(game, &health, x, 1.0, WHITE, shadow);
        x += width(game, &health) + GAP * 2.0;
        if has_armor {
            canvas.sprite(game, if snap.armor > 0 { "hud/armor_full" } else { "hud/armor_empty" }, x, 0.0);
            x += ICON + GAP;
            canvas.text(game, &armor, x, 1.0, WHITE, shadow);
            x += width(game, &armor) + GAP * 2.0;
        }
        if has_air {
            canvas.sprite(game, if snap.air <= 0 { "hud/air_empty" } else { "hud/air" }, x, 0.0);
            x += ICON + GAP;
            canvas.text(game, &air, x, 1.0, WHITE, shadow);
        }
        if let Some((text, rise)) = damage {
            let x = heart_x - GAP - width(game, &text);
            canvas.text(game, &text, x, rise.trunc(), rgba(255, 85, 85, 255), shadow);
        }
        if let Some((text, rise)) = heal {
            let x = heart_x - GAP - width(game, &text);
            canvas.text(game, &text, x, (-rise).trunc(), rgba(85, 255, 85, 255), shadow);
        }
    }
}

struct Sent {
    id: &'static str,
    amplifier: i32,
    flags: i8,
    duration: i32,
}

/// The server's mobs and their effects at the last tick.
#[derive(Default)]
struct Server {
    calls: u64,
    mobs: HashMap<u32, (u64, Vec<Sent>)>,
}

static SERVER: LazyLock<Mutex<Server>> = LazyLock::new(Mutex::default);

/// `onEffectAdded`, `onEffectUpdated` and `onEffectsRemoved`: the players who track the mob are told.
pub(crate) fn sync_effects(game: &mut Game<'_>) {
    let Some(host) = game.lan.as_mut() else { return };
    let mut server = SERVER.lock().unwrap_or_else(|e| e.into_inner());
    server.calls += 1;
    let calls = server.calls;
    for m in game.mobs.iter().filter(|m| !m.removed) {
        let now: Vec<Sent> = (m.extra.effects.iter())
            .map(|e| Sent {
                id: e.id,
                amplifier: e.amplifier,
                flags: i8::from(m.extra.ambient_effects.contains(&e.id))
                    | i8::from(!m.extra.hidden_effects.contains(&e.id)) << 1
                    | i8::from(e.show_icon) << 2,
                duration: e.duration,
            })
            .collect();
        // Effects a mob has when first seen came with it (its saved data), which announces nothing.
        let Some((_, before)) = server.mobs.get(&m.id) else {
            server.mobs.insert(m.id, (calls, now));
            continue;
        };
        let mut packets = Vec::new();
        let registry = |id: &'static str| {
            host.hub.sync.id("minecraft:mob_effect", horizon_client::brewing::namespaced(id))
        };
        for e in &now {
            let changed = before.iter().find(|b| b.id == e.id).is_none_or(|b| {
                b.amplifier != e.amplifier
                    || b.flags != e.flags
                    || e.duration > b.duration
                    || e.duration < b.duration - 1
                    || (e.duration != b.duration && e.duration > 0 && e.duration % 600 == 0)
            });
            if changed && let Some(effect) = registry(e.id) {
                packets.push(Clientbound::UpdateMobEffect(play::UpdateMobEffect {
                    id: m.id as i32,
                    effect,
                    amplifier: e.amplifier,
                    duration: e.duration,
                    flags: e.flags,
                }));
            }
        }
        for b in before {
            if !now.iter().any(|e| e.id == b.id) && let Some(effect) = registry(b.id) {
                packets.push(Clientbound::RemoveMobEffect(play::RemoveMobEffect { id: m.id as i32, effect }));
            }
        }
        if !packets.is_empty() {
            for i in 0..host.hub.guests.len() {
                let g = &host.hub.guests[i];
                if host.hub.here(g) && g.tracker.is_tracking(m.id as i32) {
                    for packet in &packets {
                        g.send(packet);
                    }
                }
            }
        }
        server.mobs.insert(m.id, (calls, now));
    }
    // Mobs of other dimensions aren't listed on every call: forget only the long gone.
    if calls % 1200 == 0 {
        server.mobs.retain(|_, (seen, _)| calls - *seen < 1200);
    }
}
