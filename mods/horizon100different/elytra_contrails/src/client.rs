// SPDX-License-Identifier: MPL-2.0
// A port to Horizon of Elytra Contrails by dbrighthd (https://github.com/dbrighthd/elytratrails).

//! The client's half: it follows the players who glide (and, when asked, arrows, experience orbs
//! and allays), records their wingtips each frame (`TrailManager`), draws the trails with the
//! mod's pipelines (`TrailRenderer`), runs the twirls and their keys, rolls the camera and sends
//! this player's settings to the server.

use crate::config::{TEXTURES, TrailConfig};
use crate::geom::{
    self, ElytraAnimation, Pose, TipSettings, V3, lerp3, signed_aoa_factor, sub, unsigned_aoa,
};
use crate::presets::ENTITY_PRESETS;
use crate::settings::{self, MOD_ID, Prefs};
use crate::trail::{self, Emitter, Manager, Quad, SpeedData, View};
use crate::twirl::{Twirl, TwirlData};
use crate::{ConfigUp, GetAll, NetTwirl, Shared, TwirlUp};
use mod_api::text::{Text, TextStyle};
use mod_api::*;
use std::collections::HashMap;

/// The keys, as the original's `ElytraTrailsKeybind` names them (all unbound at first).
const KEYS: &[(&str, &str)] = &[
    ("twirl_random", "Alternating Twirl One"),
    ("twirl_random_two", "Alternating Twirl Two"),
    ("continuous_twirl_l", "Twirl Left (Twirl One)"),
    ("continuous_twirl_r", "Twirl Right (Twirl One)"),
    ("continuous_twirl_l_two", "Twirl Left (Twirl Two)"),
    ("continuous_twirl_r_two", "Twirl Right (Twirl Two)"),
    ("toggle", "Toggle Elytra Contrails"),
];

pub fn register_keys(r: &mut dyn Registrar) {
    for (id, label) in KEYS {
        r.register_key_mapping(
            KeyRegistration::new(id, "key.keyboard.unknown")
                .label(label)
                .category("Elytra Contrails")
                .context(KeyConflictContext::InGame),
        );
    }
}

fn pipeline_id(texture: usize) -> Option<Identifier> {
    let name = TEXTURES.get(texture)?;
    let id = if name.is_empty() { "elytra_contrails:trail".to_owned() } else { format!("elytra_contrails:trail_{name}") };
    Identifier::parse(&id).ok()
}

pub fn register_pipelines(event: &mut RegisterRenderPipelinesEvent<'_>) {
    for (index, name) in TEXTURES.iter().enumerate() {
        let Some(id) = pipeline_id(index) else {
            continue;
        };
        let pipeline = if name.is_empty() {
            let Ok(shader) = Identifier::parse("elytra_contrails:trail") else {
                continue;
            };
            RenderPipeline::new(id, shader, PipelineBlend::Translucent, WorldDepth::Tested)
        } else {
            let (Ok(shader), Ok(sprite)) = (
                Identifier::parse("elytra_contrails:trail_textured"),
                Identifier::parse(&format!("elytra_contrails:item/trail_{name}")),
            ) else {
                continue;
            };
            RenderPipeline::new(id, shader, PipelineBlend::Translucent, WorldDepth::Tested)
                .textured(PipelineTexture::Sprite(sprite))
        };
        event.pipelines.push(pipeline.optional());
    }
}

pub fn resolve_pipelines(shared: &Shared, host: &dyn ClientHost) {
    let resolved: Vec<Option<RenderPipelineRef>> = (0..TEXTURES.len())
        .map(|i| pipeline_id(i).and_then(|id| host.render_assets().render_pipeline(&id).ok()))
        .collect();
    shared.client().pipelines = resolved;
}

/// What the client knows of one entity it follows, from the last two ticks.
#[derive(Clone, Debug)]
struct Tracked {
    pos_old: V3,
    pos: V3,
    vel_old: V3,
    vel: V3,
    rot_old: [f64; 2],
    rot: [f64; 2],
    gliding: bool,
    glide_ticks: i32,
    crouching: bool,
    wings: ElytraAnimation,
    body_old: f64,
    body: f64,
    /// The body yaw the renderer last drew it with, and the frame.
    drawn_body: Option<(f64, u64)>,
    /// Ticks since it was last seen.
    unseen: u32,
    kind: Kind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Player,
    Arrow,
    SpectralArrow,
    ExpOrb,
    Allay,
}

impl Kind {
    fn of(id: &str) -> Option<Kind> {
        match id {
            "minecraft:player" | "minecraft:mannequin" => Some(Kind::Player),
            "minecraft:arrow" => Some(Kind::Arrow),
            "minecraft:spectral_arrow" => Some(Kind::SpectralArrow),
            "minecraft:experience_orb" => Some(Kind::ExpOrb),
            "minecraft:allay" => Some(Kind::Allay),
            _ => None,
        }
    }
}

/// The built-in entity trail packs' settings: their preset, then the pack's own overrides.
fn entity_config(kind: Kind) -> TrailConfig {
    let (preset, overrides): (&str, &[(&str, &str)]) = match kind {
        Kind::Arrow => ("arrow", &[("speedDependentTrail", "true"), ("trailMinSpeed", "0.05")]),
        Kind::SpectralArrow => ("spectral_arrow", &[("speedDependentTrail", "true"), ("trailMinSpeed", "0.05")]),
        Kind::ExpOrb => ("exp", &[("speedDependentTrail", "true"), ("trailMinSpeed", "0.02")]),
        Kind::Allay | Kind::Player => ("allay", &[]),
    };
    let base = TrailConfig::default();
    let mut c = ENTITY_PRESETS.iter().find(|p| p.name == preset).map_or(base.clone(), |p| p.apply(&base));
    let map = overrides.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect();
    c = c.with_values(&map);
    c
}

#[derive(Default)]
pub struct ClientState {
    pub pipelines: Vec<Option<RenderPipelineRef>>,
    prefs: Option<Prefs>,
    /// Unpaused client ticks (`ElytraTimeUtil`).
    ticks: i64,
    frame: u64,
    past: f64,
    local: Option<u32>,
    /// Ticks until the client asks the server for everyone's settings.
    ask_in: i32,
    last_sent: Option<String>,
    tracked: HashMap<u32, Tracked>,
    /// Other players' own settings, made safe.
    configs: HashMap<u32, TrailConfig>,
    /// Their settings as they came, to make safe again when the limits change.
    raw_configs: HashMap<u32, String>,
    /// The server's `enable_trails` rule is off: only this player's own trail shows.
    server_trails_off: bool,
    twirls: HashMap<u32, TwirlData>,
    to_send: Vec<Twirl>,
    manager: Manager,
    rng: u64,
    /// The entity trails' settings.
    entity_configs: HashMap<u8, TrailConfig>,
}

impl ClientState {
    fn now_ms(&self, partial: f64) -> f64 {
        ((self.ticks as f64 * 1000.0 + partial * 1000.0) / 20.0).floor()
    }

    fn random(&mut self) -> f64 {
        self.rng = self.rng.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.rng >> 11) as f64 / (1u64 << 53) as f64
    }

    pub fn on_config(&mut self, entity: u32, text: &str) {
        self.manager.stop(entity);
        let Some(prefs) = &self.prefs else {
            self.raw_configs.insert(entity, text.to_owned());
            return;
        };
        if !prefs.sync_with_server {
            return;
        }
        self.raw_configs.insert(entity, text.to_owned());
        let config = TrailConfig::decode(text, &TrailConfig::default())
            .made_safe(prefs.max_online_width, prefs.max_online_lifetime);
        self.configs.insert(entity, config);
    }

    pub fn on_forget(&mut self, entity: u32) {
        self.configs.remove(&entity);
        self.raw_configs.remove(&entity);
    }

    pub fn on_status(&mut self, enabled: bool) {
        self.server_trails_off = !enabled;
        if !enabled {
            self.manager.stop_all();
        }
    }

    /// `TwirlManager.receiveTwirlPacket`.
    pub fn on_twirl(&mut self, entity: u32, twirl: Twirl) {
        if Some(entity) == self.local {
            return;
        }
        let now = self.now_ms(0.0) as i64;
        self.twirls.entry(entity).or_insert_with(|| TwirlData::new(now, false)).queue.push(twirl);
    }

    pub fn seen_player(&mut self, entity: u32, body_yaw: f64) {
        if let Some(t) = self.tracked.get_mut(&entity)
            && body_yaw.is_finite()
        {
            t.drawn_body = Some((body_yaw, self.frame));
        }
    }

    pub fn disconnect(&mut self) {
        self.configs.clear();
        self.raw_configs.clear();
        self.server_trails_off = false;
        self.tracked.clear();
        self.twirls.clear();
        self.to_send.clear();
        self.manager.remove_all();
        self.local = None;
        self.last_sent = None;
        self.ask_in = 0;
    }

    /// `ClientPlayerConfigStore.getOrDefault`.
    fn config_for(&self, entity: u32, prefs: &Prefs) -> TrailConfig {
        if Some(entity) == self.local {
            return prefs.mine.clone();
        }
        if let Some(c) = self.configs.get(&entity) {
            return c.clone();
        }
        prefs.others_default().clone()
    }
}

/// How lit a block is, 0 to 1, as the light map makes it (no ambient light).
fn light_factor(host: &dyn Host, level: Option<LevelRef>, pos: V3) -> f64 {
    let Some(level) = level else {
        return 1.0;
    };
    let block = [pos[0].floor() as i32, pos[1].floor() as i32, pos[2].floor() as i32];
    let b = level.brightness(host, LightLayer::Block, block).unwrap_or(15);
    let s = level.brightness(host, LightLayer::Sky, block).unwrap_or(15);
    let darken = level.get_sky_darken(host).unwrap_or(0);
    let l = f64::from(b.max(s - darken).clamp(0, 15)) / 15.0;
    let curve = l / (4.0 - 3.0 * l);
    0.08 + 0.92 * curve
}

fn as_v3(v: [f64; 3]) -> V3 {
    v
}

/// Reads one entity's state this tick.
fn read_entity(host: &dyn Host, entity: EntityRef) -> Option<(V3, V3, [f64; 2], bool, i32, bool)> {
    let pos = entity.position(host)?;
    let vel = entity.velocity(host).unwrap_or([0.0; 3]);
    let rot = entity.rotation(host).map_or([0.0; 2], |r| [f64::from(r[0]), f64::from(r[1])]);
    let living = host.living(entity);
    let gliding = living.and_then(|l| l.is_gliding(host)).unwrap_or(false);
    let ticks = living.and_then(|l| l.gliding_ticks(host)).unwrap_or(0);
    let crouching = entity.is_crouching(host).unwrap_or(false);
    if !(geom::finite(pos) && geom::finite(vel)) {
        return None;
    }
    Some((as_v3(pos), as_v3(vel), rot, gliding, ticks, crouching))
}

fn twirl_key(host: &dyn ClientHost, id: &str) -> bool {
    host.is_down(MOD_ID, id)
}

pub fn tick(shared: &Shared, host: &mut dyn ClientHost) {
    let mut prefs = settings::read(&*host);
    if settings::apply_presets(&*host, &prefs) {
        prefs = settings::read(&*host);
    }
    let local = host.local_player();
    let local_id = local.map(|p| p.entity().id());
    let paused = host.is_paused();
    let mut messages: Vec<String> = Vec::new();
    let mut send_config: Option<String> = None;
    let mut ask_all = false;
    let mut twirls_out: Vec<Twirl> = Vec::new();

    // Keys first: the toggle works on its own setting.
    let mut toggled = None;
    while host.consume_click(MOD_ID, "toggle") {
        let on = !prefs.global.enable_all_trails;
        prefs.global.enable_all_trails = on;
        toggled = Some(on);
    }
    if let Some(on) = toggled {
        let specs = settings::all_specs();
        if let Some(spec) = specs.iter().find(|s| s.key == "enable_all_trails")
            && let Some(text) = spec.store(SettingValue::Toggle(on))
        {
            host.set_setting(MOD_ID, "enable_all_trails", &text);
        }
        messages.push(if on { "ON".into() } else { "OFF".into() });
    }

    // What the world holds: players, and the entity trails' kinds.
    let plain: &dyn Host = &*host;
    let level = local.and_then(|p| p.level(plain));
    let mut seen: Vec<(u32, Kind, (V3, V3, [f64; 2], bool, i32, bool))> = Vec::new();
    if let (Some(level), Some(player)) = (level, local)
        && let Some(at) = player.entity().position(plain)
    {
        let r = 160.0;
        let entities = level
            .entities_in(plain, [at[0] - r, at[1] - r, at[2] - r], [at[0] + r, at[1] + r, at[2] + r])
            .unwrap_or_default();
        let want_entities = prefs.arrow_trails || prefs.xp_trails || prefs.allay_trails;
        for entity in entities {
            let id = entity.id();
            let kind = if Some(id) == local_id {
                Some(Kind::Player)
            } else {
                entity.kind(plain).and_then(|k| Kind::of(&k.id(plain)))
            };
            let Some(kind) = kind else {
                continue;
            };
            let wanted = match kind {
                Kind::Player => true,
                Kind::Arrow | Kind::SpectralArrow => want_entities && prefs.arrow_trails,
                Kind::ExpOrb => want_entities && prefs.xp_trails,
                Kind::Allay => want_entities && prefs.allay_trails,
            };
            if !wanted {
                continue;
            }
            if let Some(state) = read_entity(plain, entity) {
                seen.push((id, kind, state));
            }
        }
    }

    let gliding_local = local_id.is_some_and(|id| seen.iter().any(|(e, _, s)| *e == id && s.3));
    let local_state = local_id.and_then(|id| seen.iter().find(|(e, ..)| *e == id).map(|(_, _, s)| *s));

    {
        let mut state = shared.client();
        // A new world or a respawn: send the settings and ask for everyone's.
        if local_id != state.local {
            state.local = local_id;
            if local_id.is_some() {
                state.last_sent = None;
                state.ask_in = 10;
            }
        }
        if local_id.is_some() && (prefs.share_trail || !prefs.show_trail_to_others) {
            let text = prefs.to_send().encode();
            if state.last_sent.as_deref() != Some(text.as_str()) {
                state.last_sent = Some(text.clone());
                send_config = Some(text);
            }
        }
        if state.ask_in > 0 {
            state.ask_in -= 1;
            if state.ask_in == 0 && level.is_some() {
                ask_all = true;
            }
        }
        // The limits on others' trails apply to what came before too.
        let limits_changed = state
            .prefs
            .as_ref()
            .is_none_or(|p| p.max_online_width != prefs.max_online_width || p.max_online_lifetime != prefs.max_online_lifetime || p.sync_with_server != prefs.sync_with_server);
        state.prefs = Some(prefs.clone());
        if limits_changed {
            let raw: Vec<(u32, String)> = state.raw_configs.iter().map(|(k, v)| (*k, v.clone())).collect();
            state.configs.clear();
            if prefs.sync_with_server {
                for (entity, text) in raw {
                    let c = TrailConfig::decode(&text, &TrailConfig::default())
                        .made_safe(prefs.max_online_width, prefs.max_online_lifetime);
                    state.configs.insert(entity, c);
                }
            }
        }

        if !paused {
            state.ticks += 1;
            // Follow what is seen; forget what has not been seen for a while.
            for t in state.tracked.values_mut() {
                t.unseen += 1;
            }
            for (id, kind, (pos, vel, rot, gliding, ticks, crouching)) in &seen {
                let t = state.tracked.entry(*id).or_insert_with(|| Tracked {
                    pos_old: *pos,
                    pos: *pos,
                    vel_old: *vel,
                    vel: *vel,
                    rot_old: *rot,
                    rot: *rot,
                    gliding: *gliding,
                    glide_ticks: *ticks,
                    crouching: *crouching,
                    wings: ElytraAnimation {
                        old: [std::f64::consts::PI / 12.0, 0.0, -std::f64::consts::PI / 12.0],
                        angles: [std::f64::consts::PI / 12.0, 0.0, -std::f64::consts::PI / 12.0],
                    },
                    body_old: rot[0],
                    body: rot[0],
                    drawn_body: None,
                    unseen: 0,
                    kind: *kind,
                });
                t.pos_old = t.pos;
                t.pos = *pos;
                t.vel_old = t.vel;
                t.vel = *vel;
                t.rot_old = t.rot;
                t.rot = *rot;
                t.gliding = *gliding;
                t.glide_ticks = *ticks;
                t.crouching = *crouching;
                t.unseen = 0;
                t.kind = *kind;
                t.wings.tick(*gliding, *crouching, *vel);
                t.body_old = t.body;
                t.body = geom::body_turn(t.body, rot[0], sub(*pos, t.pos_old));
            }
            state.tracked.retain(|_, t| t.unseen < 40);

            // Twirls: the keys, then every twirl's tick (`ElytraTrailsKeybind`, `TwirlManager`).
            let now = state.now_ms(0.0) as i64;
            if let Some(id) = local_id {
                let can_twirl = gliding_local && prefs.enable_twirls;
                let pressed = [
                    ("twirl_random", 1u8, 0i8),
                    ("twirl_random_two", 2, 0),
                    ("continuous_twirl_l", 1, -1),
                    ("continuous_twirl_r", 1, 1),
                    ("continuous_twirl_l_two", 2, -1),
                    ("continuous_twirl_r_two", 2, 1),
                ];
                let mut out = Vec::new();
                for (key, index, direction) in pressed {
                    if !can_twirl || !twirl_key(&*host, key) {
                        continue;
                    }
                    let setup = prefs.twirl(index);
                    let data = state.twirls.entry(id).or_insert_with(|| TwirlData::new(now, true));
                    data.is_client = true;
                    if direction == 0 {
                        data.alternating(setup, &mut out);
                    } else {
                        data.hold(direction, setup, &mut out);
                    }
                }
                twirls_out.extend(out);
            }
            let mut out = Vec::new();
            let ids: Vec<u32> = state.twirls.keys().copied().collect();
            for id in ids {
                if let Some(data) = state.twirls.get_mut(&id) {
                    data.update(now, &mut out);
                }
            }
            twirls_out.extend(out);
            let gliding: HashMap<u32, bool> = state.tracked.iter().map(|(k, t)| (*k, t.gliding)).collect();
            state.twirls.retain(|id, data| !data.stagnant && gliding.get(id).copied().unwrap_or(true));

            state.manager.remove_dead_points(now);

            // The experience orbs' colour cycles (`ColorOverride.setColor`).
            let age = state.ticks as f64 / 2.0;
            let r = (((age.sin() + 1.0) * 0.5) * 255.0) as u32;
            let b = (((age + 4.188_790_3).sin() + 1.0) * 0.1 * 255.0) as u32;
            let xp = 0xFF00_0000 | (r.min(255) << 16) | (0xFF << 8) | b.min(255);
            let xp_ids: Vec<u32> = state.tracked.iter().filter(|(_, t)| t.kind == Kind::ExpOrb).map(|(k, _)| *k).collect();
            for trail in &mut state.manager.trails {
                if xp_ids.contains(&trail.entity) {
                    trail.side.color = xp;
                }
            }
        }
    }

    // Particles around this player in fast flight (`ParticleHandler`).
    if prefs.particles
        && !paused
        && gliding_local
        && let Some((pos, vel, ..)) = local_state
        && geom::length_sqr(vel) >= 0.01
        && let Some(keys) = shared.particles.get()
        && let Some(key) = keys.get(prefs.particle).copied()
    {
        let center = [
            pos[0] + vel[0] * prefs.particles_velocity_ahead - vel[0] * prefs.particles_velocity_backwards,
            pos[1] + vel[1] * prefs.particles_velocity_ahead - vel[1] * prefs.particles_velocity_backwards,
            pos[2] + vel[2] * prefs.particles_velocity_ahead - vel[2] * prefs.particles_velocity_backwards,
        ];
        let block = center.map(|c| c.floor());
        let radius = f64::from(prefs.particles_block_radius);
        let back = geom::scale(vel, -prefs.particles_velocity_backwards);
        let options = ParticleOptions::simple(key);
        let spots: Vec<V3> = {
            let mut state = shared.client();
            (0..prefs.particle_spawns_per_tick.min(64))
                .map(|_| {
                    std::array::from_fn(|i| {
                        let offset = (state.random() * (2.0 * radius + 1.0)).floor() - radius;
                        block[i] + offset + 0.5 + (state.random() - 0.5) * 2.0
                    })
                })
                .collect()
        };
        for at in spots {
            let _ = host.add_particle(&options, at, back);
        }
    }

    for on in messages {
        let mut style = TextStyle::default();
        style.color = Some(if on == "ON" { "green".into() } else { "red".into() });
        let status = Text::literal(on).with_style(style);
        let _ = host.show_action_bar(Text::translate("elytra_contrails.toggled", vec![status]));
    }
    if let Some(config) = send_config
        && let Some(token) = shared.net.config_up.get()
    {
        let _ = token.send(host, &ConfigUp { config });
    }
    if ask_all && let Some(token) = shared.net.get_all.get() {
        let _ = token.send(host, &GetAll { unused: false });
    }
    if let Some(token) = shared.net.twirl_up.get() {
        for twirl in twirls_out {
            let _ = token.send(host, &TwirlUp { twirl: NetTwirl::from_twirl(&twirl) });
        }
    }
}

/// A frame's pose of one tracked player.
fn pose_of(t: &Tracked, partial: f64, frame: u64, twirl: f64, axis: u8) -> Pose {
    let lerp_angle = |a: f64, b: f64| a + partial * geom::wrap_degrees(b - a);
    let body = match t.drawn_body {
        Some((yaw, seen)) if frame.saturating_sub(seen) <= 2 => yaw,
        _ => lerp_angle(t.body_old, t.body),
    };
    Pose {
        at: lerp3(partial, t.pos_old, t.pos),
        body_yaw: body,
        yaw: lerp_angle(t.rot_old[0], t.rot[0]),
        pitch: t.rot_old[1] + partial * (t.rot[1] - t.rot_old[1]),
        velocity: lerp3(partial, t.vel_old, t.vel),
        glide_ticks: f64::from(t.glide_ticks) + partial,
        wings: t.wings.at(partial),
        crouching: t.crouching,
        scale: 1.0,
        twirl,
        twirl_axis: axis,
    }
}

/// The emitters of a non-player entity: one, where its pack puts it.
fn entity_emitter(t: &Tracked, partial: f64) -> V3 {
    let at = lerp3(partial, t.pos_old, t.pos);
    match t.kind {
        Kind::Arrow | Kind::SpectralArrow => {
            let back = geom::normalize(lerp3(partial, t.vel_old, t.vel));
            geom::sub(at, geom::scale(back, 0.5))
        }
        Kind::Allay => [at[0], at[1] + 0.25, at[2]],
        Kind::ExpOrb => [at[0], at[1] + 0.2, at[2]],
        Kind::Player => at,
    }
}

pub fn draw(shared: &Shared, host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
    let partial = f64::from(event.view.partial_tick).clamp(0.0, 1.0);
    let camera = event.view.camera;
    let plain: &dyn Host = host;
    let first_person_view = host.camera_type().is_first_person();
    let camera_entity = host.camera_entity().map(|e| e.id());
    let level = host.local_player().and_then(|p| p.level(plain));

    let (quads, pipelines) = {
        let mut state = shared.client();
        let Some(prefs) = state.prefs.clone() else {
            return;
        };
        state.frame += 1;
        let frame = state.frame;
        let now = state.now_ms(partial);
        let delta = now - state.past;
        let start = state.manager.begin_frame(&prefs.global, now, delta);
        let mut snapped: HashMap<u32, Vec<Emitter>> = HashMap::new();
        if start.gather {
            let ids: Vec<u32> = state.tracked.keys().copied().collect();
            for id in ids {
                let Some(t) = state.tracked.get(&id).cloned() else {
                    continue;
                };
                if t.kind == Kind::Player {
                    if state.server_trails_off && Some(id) != state.local {
                        continue;
                    }
                    let config = state.config_for(id, &prefs);
                    let (rolling, twirl, axis, twirl_aoa) = match state.twirls.get(&id) {
                        Some(d) => (d.is_rolling(), d.angle(partial), d.axis(), d.aoa_progress()),
                        None => (false, 0.0, 1, 0.0),
                    };
                    if !trail::is_valid(&config, t.gliding, rolling, t.vel) {
                        state.manager.stop(id);
                        continue;
                    }
                    let pose = pose_of(&t, partial, frame, twirl, axis);
                    if geom::fall_flying_scale(pose.glide_ticks) < 1.0 {
                        continue;
                    }
                    let tip = TipSettings {
                        moves_with_elytra_angle: config.trail_moves_with_elytra_angle,
                        moves_with_aoa: config.trail_moves_with_angle_of_attack,
                        vertical: config.wingtip_vertical_position,
                        horizontal: config.wingtip_horizontal_position,
                        depth: config.wingtip_depth_position,
                    };
                    let tips = geom::wingtips(&pose, tip, signed_aoa_factor(pose.velocity, pose.pitch));
                    if !tips.iter().all(|p| geom::finite(*p)) {
                        continue;
                    }
                    let emitters: Vec<Emitter> = tips.iter().map(|p| Emitter { pos: *p, visible: true }).collect();
                    snapped.insert(id, emitters.clone());
                    if !start.record {
                        continue;
                    }
                    let speed = geom::length(t.vel);
                    let aoa = if config.aoa_based_alpha || config.aoa_based_width {
                        let raw = unsigned_aoa(pose.yaw, pose.pitch, t.vel) + twirl_aoa / 1.5;
                        SpeedData { speed, aoa: raw.to_degrees().abs(), aoa_provided: true }
                    } else {
                        SpeedData { speed, aoa: 0.0, aoa_provided: false }
                    };
                    let light = light_factor(plain, level, pose.at);
                    let now_ms = now as i64;
                    state.manager.add_points(id, &config, &emitters, &[true, false], aoa, light, now_ms);
                } else {
                    let key = t.kind as u8;
                    let config = state.entity_configs.entry(key).or_insert_with(|| entity_config(t.kind)).clone();
                    let valid = !config.speed_dependent_trail
                        || geom::length_sqr(t.vel) > config.trail_min_speed * config.trail_min_speed;
                    if !valid {
                        state.manager.stop(id);
                        continue;
                    }
                    let at = entity_emitter(&t, partial);
                    if !geom::finite(at) {
                        continue;
                    }
                    let emitters = vec![Emitter { pos: at, visible: true }];
                    snapped.insert(id, emitters.clone());
                    if !start.record {
                        continue;
                    }
                    let speed = SpeedData { speed: geom::length(t.vel), aoa: 0.0, aoa_provided: false };
                    let light = light_factor(plain, level, at);
                    state.manager.add_points(id, &config, &emitters, &[true], speed, light, now as i64);
                }
            }
        }
        state.past = now;
        let first_person = match (state.local, camera_entity) {
            (Some(local), Some(cam)) if local == cam && first_person_view => Some(local),
            _ => None,
        };
        let view = View { camera, now: now as i64, global: &prefs.global, snapped: &snapped, first_person };
        let quads = state.manager.render(&view);
        (quads, state.pipelines.clone())
    };
    submit(event, &quads, &pipelines);
}

/// Hands the quads to the game, within what is left of the view's 4,096.
fn submit(event: &mut SubmitCustomGeometryEvent<'_>, quads: &[Quad], pipelines: &[Option<RenderPipelineRef>]) {
    let usage = event.draw.usage();
    let mut left = usage.quad_capacity.saturating_sub(usage.quads) as usize;
    let mut lines_left = usage.line_capacity.saturating_sub(usage.lines) as usize;
    let mut plain = Vec::new();
    let mut lines = Vec::new();
    let mut by_texture: HashMap<usize, Vec<PipelineQuad>> = HashMap::new();
    // The newest pieces are the ones the player sees best: they are kept first.
    for q in quads.iter().rev() {
        if q.debug {
            if left > 0 {
                plain.push(WorldQuad::new(q.corners, q.color, WorldDepth::Tested));
                left -= 1;
            }
            continue;
        }
        if q.wireframe {
            let [a, b, c, d] = q.corners;
            for (from, to) in [(a, b), (b, c), (c, d), (d, a), (a, c)] {
                if lines_left > 0 {
                    lines.push(WorldLine::new(from, to, q.color, 1.0, WorldDepth::Tested));
                    lines_left -= 1;
                }
            }
            continue;
        }
        if left == 0 {
            continue;
        }
        let texture = if pipelines.get(q.texture).is_some_and(Option::is_some) { q.texture } else { 0 };
        by_texture.entry(texture).or_default().push(PipelineQuad::new(q.corners, q.uv, q.color));
        left -= 1;
    }
    if !plain.is_empty() {
        let _ = event.draw.quads(&plain);
    }
    if !lines.is_empty() {
        let _ = event.draw.lines(&lines);
    }
    for (texture, batch) in by_texture {
        match pipelines.get(texture).copied().flatten() {
            Some(pipeline) => {
                let _ = event.draw.pipeline_quads(pipeline, &batch);
            }
            None => {
                // No pipeline (its shader was refused): plain quads, without the texture.
                let fallback: Vec<WorldQuad> = batch
                    .iter()
                    .map(|q| WorldQuad::new(q.corners, q.color, WorldDepth::Tested))
                    .collect();
                let _ = event.draw.quads(&fallback);
            }
        }
    }
}

/// `CameraTwirlMixin`: the camera rolls with this player's twirl. Horizon rolls the camera only
/// about the view, so only twirls about the Y axis (the default, a roll along the flight) do.
pub fn camera_roll(shared: &Shared, host: &dyn ClientHost, event: &mut CameraRollEvent) {
    let Some(camera) = host.camera_entity() else {
        return;
    };
    let id = camera.id();
    let kind = host.camera_type();
    let state = shared.client();
    let Some(prefs) = &state.prefs else {
        return;
    };
    if !prefs.enable_twirls || !(prefs.camera_roll_first || prefs.camera_roll_third) {
        return;
    }
    if !state.tracked.get(&id).is_some_and(|t| t.gliding) {
        return;
    }
    let first = kind.is_first_person();
    if (first && !prefs.camera_roll_first) || (!first && !prefs.camera_roll_third) {
        return;
    }
    let Some(data) = state.twirls.get(&id) else {
        return;
    };
    if data.axis() != 1 {
        return;
    }
    let mut extra = data.angle(f64::from(event.partial));
    if kind == CameraType::ThirdPersonFront {
        extra = -extra;
    }
    if extra.is_finite() && extra != 0.0 {
        event.roll += extra.to_degrees() as f32;
    }
}
