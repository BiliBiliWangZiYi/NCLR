// SPDX-License-Identifier: MPL-2.0
// A port to Horizon of Elytra Contrails by dbrighthd (https://github.com/dbrighthd/elytratrails).

//! The trails themselves: the points each wingtip leaves (the original's `Trail` and
//! `TrailManager`) and the ribbon drawn through them (`TrailRenderer`). No game code here: the
//! client hands in wingtips, the clock and the camera, and draws the quads this gives back.

use crate::config::{Side, TrailConfig};
use crate::geom::{
    V3, add, catmull_rom, catmull_rom_tangent, cross, distance, finite, length_sqr, normalize,
    scale, sub,
};
use std::collections::{HashMap, HashSet};

/// The settings every trail shares (the original's `ModConfig`, the parts the trails read).
#[derive(Clone, Debug, PartialEq)]
pub struct Global {
    pub enable_all_trails: bool,
    pub max_sample_per_second: f64,
    pub fade_first_person_trail: bool,
    pub first_person_fade_time: f64,
    pub always_snap_trail: bool,
    pub try_near_trail_fade: bool,
    pub use_splines: bool,
    pub apply_wind: bool,
    pub wind_time_scale: f64,
    pub wind_scale: f64,
    pub wind_speed: f64,
    pub skip_length_check: bool,
    pub debug_render: bool,
    pub hide_trail_during_debug_render: bool,
}

impl Default for Global {
    fn default() -> Self {
        Self {
            enable_all_trails: true,
            max_sample_per_second: 60.0,
            fade_first_person_trail: true,
            first_person_fade_time: 0.2,
            always_snap_trail: true,
            try_near_trail_fade: false,
            use_splines: true,
            apply_wind: false,
            wind_time_scale: 0.5,
            wind_scale: 1.0,
            wind_speed: 1.0,
            skip_length_check: false,
            debug_render: false,
            hide_trail_during_debug_render: true,
        }
    }
}

/// How fast and at what angle the player flew when a point was left (`PlayerSpeedData`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SpeedData {
    pub speed: f64,
    /// Degrees.
    pub aoa: f64,
    pub aoa_provided: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub pos: V3,
    /// Trail time, milliseconds.
    pub epoch: i64,
    pub speed: SpeedData,
    pub visible: bool,
    /// How lit the point is, 0 to 1 (the light the original samples at each point).
    pub light: f64,
}

#[derive(Clone, Debug)]
pub struct Trail {
    pub id: u64,
    pub entity: u32,
    pub left: bool,
    pub emitter: usize,
    pub config: TrailConfig,
    pub side: Side,
    pub points: Vec<Point>,
}

/// An emitter this frame: a wingtip and whether its owner is visible.
#[derive(Clone, Copy, Debug)]
pub struct Emitter {
    pub pos: V3,
    pub visible: bool,
}

/// Every trail this client knows (the original's `TrailManager`).
#[derive(Default)]
pub struct Manager {
    pub trails: Vec<Trail>,
    /// The trails each entity is drawing now, by trail id.
    active: HashMap<u32, Vec<u64>>,
    /// How far the points that aged out had reached, so the texture does not slide.
    dead_distance: HashMap<u64, f64>,
    next_id: u64,
    last_sample: f64,
    to_remove: HashSet<u64>,
    noise: Perlin,
}

/// What one frame of [`Manager::begin_frame`] decided.
pub struct FrameStart {
    /// Whether points are added this frame, or the trails only snap to the wingtips.
    pub record: bool,
    /// Whether trails are gathered at all this frame.
    pub gather: bool,
}

impl Manager {
    /// The start of `END_EXTRACTION`: the wind, then whether this frame samples.
    pub fn begin_frame(&mut self, global: &Global, now: f64, delta_ms: f64) -> FrameStart {
        if global.apply_wind {
            self.wind(global, now, delta_ms);
        }
        let mut record = true;
        let every = 1000.0 / global.max_sample_per_second.max(1.0);
        if now - self.last_sample < every {
            if global.always_snap_trail {
                record = false;
            } else {
                return FrameStart { record: false, gather: false };
            }
        } else {
            self.last_sample = now;
        }
        if !global.enable_all_trails {
            self.remove_all();
            return FrameStart { record: false, gather: false };
        }
        FrameStart { record, gather: true }
    }

    fn wind(&mut self, global: &Global, now: f64, delta_ms: f64) {
        let t = now * (global.wind_time_scale * 0.0001);
        let noise = &self.noise;
        for trail in &mut self.trails {
            for point in &mut trail.points {
                let c = scale(point.pos, 0.02 * global.wind_scale);
                let a1 = noise.value(c[0], c[1], c[2] + t) * std::f64::consts::TAU;
                let a2 = noise.value(c[0] + 100.0, c[1] + 50.0, c[2] - 100.0 + t)
                    * std::f64::consts::TAU;
                let v = [a1.sin() * a2.cos(), a1.cos(), a1.sin() * a2.sin()];
                let offset = scale(v, 0.0005 * delta_ms * global.wind_speed);
                if finite(offset) {
                    point.pos = add(point.pos, offset);
                }
            }
        }
    }

    pub fn is_active(&self, trail: &Trail) -> bool {
        self.active.get(&trail.entity).is_some_and(|ids| ids.contains(&trail.id))
    }

    pub fn stop(&mut self, entity: u32) {
        self.active.remove(&entity);
    }

    pub fn stop_all(&mut self) {
        self.active.clear();
    }

    pub fn remove_all(&mut self) {
        self.trails.clear();
        self.active.clear();
        self.dead_distance.clear();
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn trail_count(&self) -> usize {
        self.trails.len()
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn active_count(&self) -> usize {
        self.active.values().map(Vec::len).sum()
    }

    /// Adds this frame's points of one player whose trail is valid (`gatherPlayerTrails`).
    /// `left_right` says which emitter is a left wing.
    pub fn add_points(
        &mut self,
        entity: u32,
        config: &TrailConfig,
        emitters: &[Emitter],
        left_right: &[bool],
        speed: SpeedData,
        light: f64,
        now: i64,
    ) {
        if emitters.is_empty() {
            self.active.remove(&entity);
            return;
        }
        if !self.active.contains_key(&entity) {
            let mut ids = Vec::new();
            for (index, _) in emitters.iter().enumerate() {
                let left = left_right.get(index).copied().unwrap_or(index == 0);
                let id = self.next_id;
                self.next_id += 1;
                self.trails.push(Trail {
                    id,
                    entity,
                    left,
                    emitter: index,
                    config: config.clone(),
                    side: config.side(left),
                    points: Vec::new(),
                });
                ids.push(id);
            }
            self.active.insert(entity, ids);
        }
        let ids = self.active.get(&entity).cloned().unwrap_or_default();
        if ids.len() != emitters.len() {
            self.active.remove(&entity);
            return;
        }
        for (id, emitter) in ids.iter().zip(emitters) {
            if let Some(trail) = self.trails.iter_mut().find(|t| t.id == *id) {
                trail.points.push(Point {
                    pos: emitter.pos,
                    epoch: now,
                    speed,
                    visible: emitter.visible,
                    light,
                });
            }
        }
    }

    /// `removeDeadPoints`, once a client tick.
    pub fn remove_dead_points(&mut self, now: i64) {
        let to_remove = std::mem::take(&mut self.to_remove);
        self.trails.retain(|t| !to_remove.contains(&t.id));
        let mut gone = Vec::new();
        self.trails.retain(|t| {
            let life = (t.config.trail_lifetime * 1000.0) as i64;
            let dead = t.points.is_empty() || t.points.iter().all(|p| now - p.epoch > life);
            if dead {
                gone.push((t.id, t.entity));
            }
            !dead
        });
        for (id, entity) in gone {
            self.dead_distance.remove(&id);
            if self.active.get(&entity).is_some_and(|ids| ids.contains(&id)) {
                self.active.remove(&entity);
            }
        }
        for trail in &mut self.trails {
            if trail.points.len() < 2 {
                continue;
            }
            let life = (trail.config.trail_lifetime * 1000.0) as i64;
            let mut removed = 0.0;
            let mut cut = 0;
            while trail.points.len() - cut > 1 {
                if now - trail.points[cut].epoch <= life {
                    break;
                }
                removed += distance(trail.points[cut].pos, trail.points[cut + 1].pos);
                cut += 1;
            }
            if cut > 0 {
                trail.points.drain(..cut);
            }
            if removed > 0.0 {
                *self.dead_distance.entry(trail.id).or_insert(0.0) += removed;
            }
        }
    }
}

/// `TrailManager.isPlayerTrailValid`.
pub fn is_valid(config: &TrailConfig, gliding: bool, rolling: bool, velocity: V3) -> bool {
    if !gliding {
        return false;
    }
    (rolling && config.always_show_trail_during_twirl)
        || !config.speed_dependent_trail
        || length_sqr(velocity) > config.trail_min_speed * config.trail_min_speed
}

/// One piece of ribbon to draw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quad {
    pub corners: [V3; 4],
    /// Along the trail, then across it. Across runs 2 to 3 (or -2 to -3) on an edge-faded
    /// quad, which the shader fades toward 2 and 3.
    pub uv: [[f32; 2]; 4],
    /// `0xAARRGGBB`.
    pub color: u32,
    /// Index into `config::TEXTURES`.
    pub texture: usize,
    pub wireframe: bool,
    /// A debug dot, drawn plain.
    pub debug: bool,
}

/// What the renderer needs to know of the frame.
pub struct View<'a> {
    pub camera: V3,
    pub now: i64,
    pub global: &'a Global,
    /// This frame's wingtips by entity, for the snap.
    pub snapped: &'a HashMap<u32, Vec<Emitter>>,
    /// The entity whose trail is seen from its own eyes, if any.
    pub first_person: Option<u32>,
}

const CAMERA_FADE_ZERO: f64 = 0.5;
const CAMERA_FADE_FULL: f64 = 0.7;

/// The per-trail state of `TrailRenderer` while one trail is drawn.
struct Run<'a> {
    view: &'a View<'a>,
    trail: &'a Trail,
    total: f64,
    accum: f64,
    end_correction: f64,
    first_person: bool,
    dead: f64,
    noise: &'a Perlin,
    out: &'a mut Vec<Quad>,
    too_long: bool,
}

impl Manager {
    /// `TrailRenderer.render`: every trail's quads, oldest point first.
    pub fn render(&mut self, view: &View<'_>) -> Vec<Quad> {
        let mut out = Vec::new();
        let mut stop = Vec::new();
        for trail in &self.trails {
            let size = trail.points.len();
            if size < 4 && !view.global.debug_render {
                continue;
            }
            let last = size.saturating_sub(1);
            let Some(mut effective_last) = trail.points.last().copied() else {
                continue;
            };
            if view.global.always_snap_trail
                && let Some(emitters) = view.snapped.get(&trail.entity)
                && self.is_active(trail)
            {
                match emitters.get(trail.emitter) {
                    Some(e) => {
                        effective_last.pos = e.pos;
                        effective_last.visible = e.visible;
                    }
                    None => stop.push(trail.entity),
                }
            }
            let _ = last;
            if view.global.debug_render {
                for i in 0..=size {
                    let p = if i == size { effective_last } else { trail.points[i] };
                    let color = if i + 1 == size { 0xFFFF_0000 } else { 0xFF00_FF00 };
                    out.push(dot(view.camera, p.pos, color, 0.03));
                }
                if size < 4 {
                    continue;
                }
            }
            let mut run = Run {
                view,
                trail,
                total: 0.0,
                accum: 0.0,
                end_correction: 0.0,
                first_person: view.first_person == Some(trail.entity),
                dead: self.dead_distance.get(&trail.id).copied().unwrap_or(0.0),
                noise: &self.noise,
                out: &mut out,
                too_long: false,
            };
            let at = |i: usize| -> Point {
                if i >= size { effective_last } else { trail.points[i] }
            };
            for i in 0..size {
                let [p0, p1, p2, p3] = [at(i.saturating_sub(1)), at(i), at(i + 1), at((i + 2).min(size))]
                    .map(|p| p.pos);
                let (s, e) = ends(view.global, p0, p1, p2, p3);
                run.measure(p0, p1, p2, p3, 0.0, 1.0, s, e);
            }
            run.total = (run.total - trail.config.distance_till_trail_start).max(0.0);
            for i in 0..size {
                let pts = [at(i.saturating_sub(1)), at(i), at(i + 1)];
                let [p0, p1, p2, p3] = [at(i.saturating_sub(1)), at(i), at(i + 1), at((i + 2).min(size))]
                    .map(|p| p.pos);
                let (s, e) = ends(view.global, p0, p1, p2, p3);
                let (la, lb) = (pts[1].light, pts[2].light);
                run.segment(pts, 0.0, 1.0, [p0, p1, p2, p3], s, e, la, lb, true);
                if run.too_long {
                    break;
                }
            }
            if run.too_long {
                stop.push(trail.entity);
                self.to_remove.insert(trail.id);
            }
        }
        for entity in stop {
            self.active.remove(&entity);
        }
        out
    }
}

fn ends(global: &Global, p0: V3, p1: V3, p2: V3, p3: V3) -> (V3, V3) {
    if global.use_splines {
        (catmull_rom(p0, p1, p2, p3, 0.0), catmull_rom(p0, p1, p2, p3, 1.0))
    } else {
        (p1, p2)
    }
}

/// A dot facing the camera (`debugSplineRender`).
fn dot(camera: V3, pos: V3, color: u32, size: f64) -> Quad {
    let to = normalize(sub(pos, camera));
    let mut right = normalize(cross(to, [0.0, 1.0, 0.0]));
    if right == [0.0; 3] {
        right = [1.0, 0.0, 0.0];
    }
    let up = normalize(cross(right, to));
    let (r, u) = (scale(right, size), scale(up, size));
    Quad {
        corners: [
            add(add(pos, r), u),
            add(sub(pos, r), u),
            sub(sub(pos, r), u),
            sub(add(pos, r), u),
        ],
        uv: [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        color,
        texture: 0,
        wireframe: false,
        debug: true,
    }
}

fn split(global: &Global, s: V3, e: V3, mid: V3, t0: f64, t1: f64) -> bool {
    if !global.use_splines {
        return false;
    }
    let chord = sub(e, s);
    let len = length_sqr(chord);
    if len <= 0.0001 {
        return false;
    }
    let off = length_sqr(cross(sub(mid, s), chord)) / len;
    off > 0.0004 && (t1 - t0) > 0.05
}

impl Run<'_> {
    #[allow(clippy::too_many_arguments)]
    fn measure(&mut self, p0: V3, p1: V3, p2: V3, p3: V3, t0: f64, t1: f64, s: V3, e: V3) {
        let mid_t = (t0 + t1) / 2.0;
        let mid = catmull_rom(p0, p1, p2, p3, mid_t);
        if split(self.view.global, s, e, mid, t0, t1) {
            self.measure(p0, p1, p2, p3, t0, mid_t, s, mid);
            self.measure(p0, p1, p2, p3, mid_t, t1, mid, e);
        } else {
            self.total += distance(s, e);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn segment(
        &mut self,
        pts: [Point; 3],
        t0: f64,
        t1: f64,
        ctrl: [V3; 4],
        s: V3,
        e: V3,
        light_start: f64,
        light_end: f64,
        at_point: bool,
    ) {
        if self.too_long {
            return;
        }
        let [p0, p1, p2, p3] = ctrl;
        let global = self.view.global;
        let mid_t = (t0 + t1) / 2.0;
        let mid = catmull_rom(p0, p1, p2, p3, mid_t);
        let chord = sub(e, s);
        if !global.skip_length_check && length_sqr(chord) > 400.0 {
            self.too_long = true;
            return;
        }
        if split(global, s, e, mid, t0, t1) {
            let light_mid = (light_start + light_end) / 2.0;
            self.segment(pts, t0, mid_t, ctrl, s, mid, light_start, light_mid, at_point);
            self.segment(pts, mid_t, t1, ctrl, mid, e, light_mid, light_end, false);
            return;
        }
        let cfg = &self.trail.config;
        let [point0, point1, point2] = pts;
        let segment_length = distance(s, e) * 2.0;
        let mut v1 = self.accum / 2.0;
        let mut v2 = (self.accum + segment_length) / 2.0;
        let now = self.view.now as f64;
        let start = point1.epoch as f64 + t0 * (point2.epoch - point1.epoch) as f64;
        let end = point1.epoch as f64 + t1 * (point2.epoch - point1.epoch) as f64;
        let life = if cfg.enable_trail { (cfg.trail_lifetime * 1000.0) as i64 } else { 0 };
        let mut alpha_end = if cfg.life_time_fade { lifetime_fade(end, now, life) } else { 1.0 };
        let mut alpha_start = if cfg.life_time_fade { lifetime_fade(start, now, life) } else { 1.0 };
        if now - end >= life as f64 {
            self.end_correction = v2;
        }
        let corrected_end = self.end_correction + cfg.distance_till_trail_end;
        let mut scale_start = width_scaling(self.total - v1, v1 - corrected_end, cfg);
        let mut scale_end = width_scaling(self.total - v2, v2 - corrected_end, cfg);
        if cfg.start_ramp_distance == 0.0 && scale_end == 0.0 {
            scale_end = scale_start;
        }
        if cfg.end_ramp_distance == 0.0 && scale_start == 0.0 {
            scale_start = scale_end;
        }
        if self.first_person && global.fade_first_person_trail && global.first_person_fade_time > 0.0 {
            scale_start *= first_person_fade(start, now, global.first_person_fade_time);
            scale_end *= first_person_fade(end, now, global.first_person_fade_time);
        }
        if cfg.enable_random_width {
            scale_start *= cfg.random_width_variation * (self.noise.value(s[0], s[1], s[2]) + 1.0);
            scale_end *= cfg.random_width_variation * (self.noise.value(e[0], e[1], e[2]) + 1.0);
        }
        if cfg.increase_width_over_time {
            scale_start *= width_over_time(start, now, life, cfg);
            scale_end *= width_over_time(end, now, life, cfg);
        }
        if cfg.fade_start && cfg.translucent_trails {
            alpha_start *= start_fade(self.total - v1, cfg);
            alpha_end *= start_fade(self.total - v2, cfg);
        }
        if cfg.end_distance_fade && cfg.translucent_trails {
            alpha_start *= slow_start_ramp(v1 - corrected_end, cfg.end_distance_fade_amount);
            alpha_end *= slow_start_ramp(v2 - corrected_end, cfg.end_distance_fade_amount);
        }
        if cfg.speed_based_alpha {
            alpha_start *= inverse_lerp(point0.speed.speed, cfg.min_alpha_speed, cfg.max_alpha_speed);
            alpha_end *= inverse_lerp(point1.speed.speed, cfg.min_alpha_speed, cfg.max_alpha_speed);
        }
        if cfg.speed_based_width {
            scale_start *= inverse_lerp(point0.speed.speed, cfg.min_width_speed, cfg.max_width_speed);
            scale_end *= inverse_lerp(point1.speed.speed, cfg.min_width_speed, cfg.max_width_speed);
        }
        if point0.speed.aoa_provided && cfg.aoa_based_alpha {
            alpha_start *= inverse_lerp(point0.speed.aoa, cfg.min_alpha_aoa, cfg.max_alpha_aoa);
            alpha_end *= inverse_lerp(point1.speed.aoa, cfg.min_alpha_aoa, cfg.max_alpha_aoa);
        }
        if point0.speed.aoa_provided && cfg.aoa_based_width {
            scale_start *= inverse_lerp(point0.speed.aoa, cfg.min_width_aoa, cfg.max_width_aoa);
            scale_end *= inverse_lerp(point1.speed.aoa, cfg.min_width_aoa, cfg.max_width_aoa);
        }
        if global.try_near_trail_fade {
            alpha_start *= camera_fade(distance(s, self.view.camera));
            alpha_end *= camera_fade(distance(e, self.view.camera));
        }
        let half_start = cfg.max_width / 2.0 * scale_start;
        let half_end = cfg.max_width / 2.0 * scale_end;
        if !point0.visible {
            alpha_start = 0.0;
        }
        if !point1.visible {
            alpha_end = 0.0;
        }
        if (scale_start != 0.0 || scale_end != 0.0)
            && (alpha_end != 0.0 || alpha_start != 0.0)
            && cfg.max_width > 0.0
        {
            if !cfg.translucent_trails {
                alpha_start = 1.0;
                alpha_end = 1.0;
            }
            let camera = self.view.camera;
            let tan_s = normalize(catmull_rom_tangent(p0, p1, p2, p3, t0));
            let tan_e = normalize(catmull_rom_tangent(p0, p1, p2, p3, t1));
            let side_a = normalize(cross(tan_s, normalize(sub(s, camera))));
            let side_b = normalize(cross(tan_e, normalize(sub(e, camera))));
            v1 = (v1 + self.dead) / cfg.max_width;
            v2 = (v2 + self.dead) / cfg.max_width;
            self.quad(
                s, e, side_a, side_b, half_start, half_end, v1, v2, alpha_start, alpha_end,
                light_start, light_end, at_point,
            );
        }
        self.accum += segment_length;
    }

    #[allow(clippy::too_many_arguments)]
    fn quad(
        &mut self,
        a: V3,
        b: V3,
        side_a: V3,
        side_b: V3,
        half_start: f64,
        half_end: f64,
        v1: f64,
        v2: f64,
        alpha_start: f64,
        alpha_end: f64,
        light_start: f64,
        light_end: f64,
        at_point: bool,
    ) {
        let global = self.view.global;
        if global.debug_render {
            if !at_point {
                self.out.push(dot(self.view.camera, a, 0xFF00_00FF, 0.03));
            }
            if global.hide_trail_during_debug_render {
                return;
            }
        }
        let cfg = &self.trail.config;
        let p1 = add(a, scale(side_a, half_start));
        let p2 = add(b, scale(side_b, half_end));
        let p3 = sub(b, scale(side_b, half_end));
        let p4 = sub(a, scale(side_a, half_start));
        let corners = [p1, p2, p3, p4];
        if !corners.iter().all(|c| finite(*c)) || !(v1.is_finite() && v2.is_finite()) {
            return;
        }
        let flip = self.trail.left;
        let light = if cfg.glowing_trails { 1.0 } else { (light_start + light_end) / 2.0 };
        let alpha = ((alpha_start.max(0.0) + alpha_end.max(0.0)) / 2.0).min(1.0);
        let color = shade(self.trail.side.color, alpha, light);
        let (u1, u2) = (v1 as f32, v2 as f32);
        let uv = if cfg.edge_fade {
            let (ea, eb) = if flip { (3.0, 2.0) } else { (2.0, 3.0) };
            [[u1, ea], [u2, ea], [u2, eb], [u1, eb]]
        } else {
            let ws = if half_start <= 0.0 { 0.5 } else { 1.0 };
            let we = if half_end <= 0.0 { 0.5 } else { 1.0 };
            let (ws, we) = if flip { (ws, we) } else { (-ws, -we) };
            [[u1, 0.0], [u2, 0.0], [u2, we], [u1, ws]]
        };
        self.out.push(Quad {
            corners,
            uv,
            color,
            texture: self.trail.side.texture,
            wireframe: cfg.wireframe_trails,
            debug: false,
        });
    }
}

/// The colour with `alpha` laid over its own and its light dimmed by `light`.
pub fn shade(color: u32, alpha: f64, light: f64) -> u32 {
    let a = ((color >> 24) & 0xFF) as f64 * alpha.clamp(0.0, 1.0);
    let l = light.clamp(0.0, 1.0);
    let ch = |shift: u32| ((((color >> shift) & 0xFF) as f64 * l).round() as u32).min(255);
    ((a.round() as u32).min(255) << 24) | (ch(16) << 16) | (ch(8) << 8) | ch(0)
}

fn lifetime_fade(epoch: f64, now: f64, life: i64) -> f64 {
    let age = (now - epoch) as i64;
    if age >= life {
        0.0
    } else {
        (1.0 - age as f64 / life as f64).powi(2)
    }
}

fn width_over_time(epoch: f64, now: f64, life: i64, cfg: &TrailConfig) -> f64 {
    let age = (now - epoch) as i64;
    let t = if life == 0 { 0.0 } else { age as f64 / life as f64 };
    cfg.starting_width_multiplier + t * (cfg.ending_width_multiplier - cfg.starting_width_multiplier)
}

fn first_person_fade(epoch: f64, now: f64, fade_time: f64) -> f64 {
    let fade = (now - epoch) / 1000.0;
    let full = fade_time + 0.2;
    let range = full - fade_time;
    if range <= 1e-6 {
        return if fade >= full { 1.0 } else { 0.0 };
    }
    ((fade - fade_time) / range).clamp(0.0, 1.0)
}

fn inverse_lerp(t: f64, a: f64, b: f64) -> f64 {
    if a == b {
        return 1.0;
    }
    ((t - a) / (b - a)).clamp(0.0, 1.0)
}

/// `computeWidthScaling`: the ramp up from the wingtip and down to the old end.
pub fn width_scaling(from_start: f64, to_end: f64, cfg: &TrailConfig) -> f64 {
    if from_start <= 0.0 {
        return 0.0;
    }
    let (start_ramp, end_ramp) = (cfg.start_ramp_distance, cfg.end_ramp_distance);
    let up = if start_ramp < 1e-6 || from_start >= start_ramp {
        1.0
    } else {
        ((from_start / start_ramp) * std::f64::consts::FRAC_PI_2).sin()
    };
    let down = if to_end <= 0.0 {
        0.0
    } else if to_end >= end_ramp {
        1.0
    } else {
        ((to_end / end_ramp) * std::f64::consts::FRAC_PI_2).sin()
    };
    up.min(down)
}

fn start_fade(from_start: f64, cfg: &TrailConfig) -> f64 {
    if cfg.fade_start_distance <= 0.0 {
        return 1.0;
    }
    slow_start_ramp(from_start, cfg.fade_start_distance)
}

fn slow_start_ramp(dist: f64, ramp: f64) -> f64 {
    if ramp <= 0.0 {
        return if dist > 0.0 { 1.0 } else { 0.0 };
    }
    let t = (dist / ramp).clamp(0.0, 1.0);
    t * t
}

fn camera_fade(dist: f64) -> f64 {
    let t = ((dist - CAMERA_FADE_ZERO) / (CAMERA_FADE_FULL - CAMERA_FADE_ZERO)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Ken Perlin's improved noise, -1 to 1 (the original uses the game's `PerlinNoise`).
pub struct Perlin {
    perm: [u8; 512],
}

impl Default for Perlin {
    fn default() -> Self {
        let mut p: [u8; 256] = std::array::from_fn(|i| i as u8);
        let mut seed: u64 = 0x5DEE_CE66_D1CE_4E5B;
        for i in (1..256).rev() {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            let j = ((seed >> 33) % (i as u64 + 1)) as usize;
            p.swap(i, j);
        }
        Self { perm: std::array::from_fn(|i| p[i & 255]) }
    }
}

impl Perlin {
    pub fn value(&self, x: f64, y: f64, z: f64) -> f64 {
        if !(x.is_finite() && y.is_finite() && z.is_finite()) {
            return 0.0;
        }
        let fade = |t: f64| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
        let lerp = |t: f64, a: f64, b: f64| a + t * (b - a);
        let grad = |h: u8, x: f64, y: f64, z: f64| {
            let h = h & 15;
            let u = if h < 8 { x } else { y };
            let v = if h < 4 {
                y
            } else if h == 12 || h == 14 {
                x
            } else {
                z
            };
            (if h & 1 == 0 { u } else { -u }) + (if h & 2 == 0 { v } else { -v })
        };
        let (fx, fy, fz) = (x.floor(), y.floor(), z.floor());
        let (xi, yi, zi) = (
            (fx.rem_euclid(256.0)) as usize,
            (fy.rem_euclid(256.0)) as usize,
            (fz.rem_euclid(256.0)) as usize,
        );
        let (x, y, z) = (x - fx, y - fy, z - fz);
        let (u, v, w) = (fade(x), fade(y), fade(z));
        let p = &self.perm;
        let a = p[xi] as usize + yi;
        let aa = p[a] as usize + zi;
        let ab = p[a + 1] as usize + zi;
        let b = p[xi + 1] as usize + yi;
        let ba = p[b] as usize + zi;
        let bb = p[b + 1] as usize + zi;
        lerp(
            w,
            lerp(
                v,
                lerp(u, grad(p[aa], x, y, z), grad(p[ba], x - 1.0, y, z)),
                lerp(u, grad(p[ab], x, y - 1.0, z), grad(p[bb], x - 1.0, y - 1.0, z)),
            ),
            lerp(
                v,
                lerp(u, grad(p[aa + 1], x, y, z - 1.0), grad(p[ba + 1], x - 1.0, y, z - 1.0)),
                lerp(
                    u,
                    grad(p[ab + 1], x, y - 1.0, z - 1.0),
                    grad(p[bb + 1], x - 1.0, y - 1.0, z - 1.0),
                ),
            ),
        )
        .clamp(-1.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fly(manager: &mut Manager, cfg: &TrailConfig, from: i64, to: i64) {
        let mut t = from;
        while t <= to {
            let z = t as f64 / 1000.0 * 30.0;
            let emitters = [
                Emitter { pos: [1.0, 64.0, z], visible: true },
                Emitter { pos: [-1.0, 64.0, z], visible: true },
            ];
            let speed = SpeedData { speed: 1.5, aoa: 0.0, aoa_provided: false };
            manager.add_points(7, cfg, &emitters, &[true, false], speed, 1.0, t);
            t += 50;
        }
    }

    fn view<'a>(global: &'a Global, snapped: &'a HashMap<u32, Vec<Emitter>>, now: i64) -> View<'a> {
        View { camera: [10.0, 70.0, 0.0], now, global, snapped, first_person: None }
    }

    #[test]
    fn a_straight_flight_draws_a_ribbon_tapered_at_both_ends() {
        let mut m = Manager::default();
        let cfg = TrailConfig::default();
        fly(&mut m, &cfg, 0, 1000);
        assert_eq!(m.trail_count(), 2);
        let global = Global::default();
        let snapped = HashMap::new();
        let quads = m.render(&view(&global, &snapped, 1000));
        assert!(!quads.is_empty());
        let width = |q: &Quad| distance(q.corners[0], q.corners[3]);
        let widest = quads.iter().map(width).fold(0.0, f64::max);
        assert!((widest - cfg.max_width).abs() < 1e-6, "{widest}");
        assert!(width(&quads[0]) < widest);
        assert!(quads.iter().all(|q| q.color >> 24 > 0));
    }

    #[test]
    fn old_points_age_out_and_trails_end() {
        let mut m = Manager::default();
        let cfg = TrailConfig::default();
        fly(&mut m, &cfg, 0, 1000);
        m.stop(7);
        m.remove_dead_points(3000);
        assert!(m.trails.iter().all(|t| t.points.len() < 21));
        m.remove_dead_points(10_000);
        assert_eq!(m.trail_count(), 0);
    }

    #[test]
    fn a_teleport_drops_the_trail() {
        let mut m = Manager::default();
        let cfg = TrailConfig::default();
        fly(&mut m, &cfg, 0, 500);
        let far = [Emitter { pos: [500.0, 64.0, 0.0], visible: true }; 2];
        m.add_points(7, &cfg, &far, &[true, false], SpeedData::default(), 1.0, 550);
        let global = Global::default();
        let snapped = HashMap::new();
        let _ = m.render(&view(&global, &snapped, 550));
        assert_eq!(m.active_count(), 0);
        m.remove_dead_points(560);
        assert_eq!(m.trail_count(), 0);
    }

    #[test]
    fn validity_follows_speed_and_twirls() {
        let cfg = TrailConfig::default();
        assert!(!is_valid(&cfg, false, false, [0.0, 0.0, 2.0]));
        assert!(is_valid(&cfg, true, false, [0.0, 0.0, 2.0]));
        assert!(!is_valid(&cfg, true, false, [0.0, 0.0, 0.5]));
        let mut c = cfg.clone();
        c.always_show_trail_during_twirl = true;
        assert!(is_valid(&c, true, true, [0.0; 3]));
    }

    #[test]
    fn width_ramps() {
        let cfg = TrailConfig::default();
        assert_eq!(width_scaling(0.0, 5.0, &cfg), 0.0);
        assert_eq!(width_scaling(20.0, 20.0, &cfg), 1.0);
        assert!((width_scaling(2.0, 20.0, &cfg) - (std::f64::consts::FRAC_PI_4).sin()).abs() < 1e-12);
    }

    #[test]
    fn shading_keeps_colour_and_scales_alpha() {
        assert_eq!(shade(0xFFFF_FFFF, 0.5, 1.0), 0x80FF_FFFF);
        assert_eq!(shade(0x80FF_0000, 1.0, 0.5), 0x8080_0000);
    }

    #[test]
    fn noise_is_bounded_and_smooth() {
        let n = Perlin::default();
        for i in 0..200 {
            let v = n.value(i as f64 * 0.37, 1.3, -i as f64 * 0.11);
            assert!((-1.0..=1.0).contains(&v));
        }
        assert!((n.value(0.5, 0.5, 0.5) - n.value(0.5001, 0.5, 0.5)).abs() < 0.01);
    }

    #[test]
    fn edge_fade_marks_the_across_coordinate() {
        let mut m = Manager::default();
        let mut cfg = TrailConfig::default();
        cfg.edge_fade = true;
        fly(&mut m, &cfg, 0, 1000);
        let global = Global::default();
        let snapped = HashMap::new();
        let quads = m.render(&view(&global, &snapped, 1000));
        assert!(quads.iter().all(|q| q.uv.iter().all(|uv| uv[1] >= 2.0)));
    }
}
