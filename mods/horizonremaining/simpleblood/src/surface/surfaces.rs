//! The rest of `BloodSurfaces.java`: what lands where, which tile that is, and what becomes of
//! it when its block changes.

use std::collections::HashMap;
use std::sync::Arc;

use super::blocks::{Hit, ModelFaces, World};
use super::geom::{Aabb, Dir, beside, full_block, round};
use super::motion::Motion;
use super::runs::{Falling, Load, MAX_FLOW_DEPTH, TURN_DROPS, TURN_TRICKLES};
use super::tile::{Ink, CanvasTile, Id, Key, Lifted, clamp_pixel};
use super::{Atlas, Droplet, Effect, Landing, Noise, Surfaces, Tint, bit};
use crate::kinds::{java_round, mix};
use crate::vec::{Rng, V3, v3};

pub const MAX_FALL: f64 = 10.0;
const QUAD_KEY_BASE: i32 = 200;
const SIGN_KEY_BASE: i32 = 300;
const SLANTED_KEY_BASE: i32 = 400;
const RELAX_BUDGET: usize = 48;
const TINT_PER_DROP: f32 = 0.025;
const TINT_MAX: f32 = 0.5;
const TINT_CLEARS: f32 = 1.0 / 1200.0;
const TINT_STEPS: f32 = 64.0;
const TINT_REDRAW_TICKS: i32 = 5;
const TINT_BLUE_PULL: f32 = 1.6;

impl CanvasTile {
    pub fn is_quad(&self) -> bool {
        !self.custom && self.key.part >= QUAD_KEY_BASE
    }
    fn side(&self, d: Dir) -> f64 {
        f64::from(self.pos[d.axis()]) + if d.positive() { 1.0 } else { 0.0 }
    }
    /// Does it lie on the outside of its block?
    pub fn plane_at_boundary(&self) -> bool {
        (self.plane_coord(self.face) - self.side(self.face)).abs() < 1.0e-3
    }
    pub fn edge_at_boundary(&self, d: Dir) -> bool {
        let b = self.bounds();
        let edge = if d.positive() { b.max } else { b.min };
        (edge[d.axis()] - self.side(d)).abs() < 1.0e-3
    }
    fn inset_edges(&self) -> i32 {
        Dir::LEVEL.into_iter().filter(|&d| !self.edge_at_boundary(d)).map(bit).sum()
    }
    fn on_outer_face(&self, side: Dir) -> bool {
        !self.custom && self.face == side && (self.plane_coord(side) - self.side(side)).abs() < 1.0e-3
    }
}

/// How far `l` lies off the side of a box, four times that along the normal.
fn off_side(b: &Aabb, face: Dir, l: V3) -> f64 {
    let axis = face.axis();
    let plane = if face.positive() { b.max[axis] } else { b.min[axis] };
    (l.0[axis] - plane).abs() * 4.0 + b.outside(l, axis)
}

fn quad_key(face: Dir, b: &Aabb) -> i32 {
    let q = |v: f64| round(v * 32.0).clamp(0, 32);
    let axis = face.axis();
    let [i, j] = [[1, 2], [0, 2], [0, 1]][axis];
    [b.max[i], b.min[j], b.max[j]].iter().fold(q(b.min[axis]) * 33 + q(b.min[i]), |k, &v| k * 33 + q(v)) + QUAD_KEY_BASE
}

fn mix_rgb(a: i32, b: i32, k: [f32; 3]) -> i32 {
    [16, 8, 0].iter().zip(k).fold(0, |rgb, (shift, k)| {
        let c = |v: i32| (v >> shift & 0xff) as f32;
        rgb | java_round(c(a) * (1.0 - k) + c(b) * k) << shift
    })
}

/// What hides pixels in one block.
enum Cover {
    Nothing,
    Drawn(Arc<ModelFaces>),
    Boxes(Vec<Aabb>),
}

struct Carried {
    at: V3,
    normal: V3,
    pixel: Lifted,
    res: i32,
}

struct Move {
    tile: Id,
    to: [i32; 3],
    by: Dir,
    piston: bool,
}

impl Surfaces {
    // ---- landing ----

    /// `depositAged`: blood that lay somewhere before, with that much of its life behind it.
    #[allow(clippy::too_many_arguments)]
    pub fn deposit_aged(&mut self, w: &dyn World, hit: &Hit, colour: i32, pixels: i32, travel: Option<V3>, powder: bool, share: f32) -> Landing {
        let before = self.landing_share;
        if share > 0.0 {
            self.landing_share = share;
        }
        let landing = self.deposit(w, hit, colour, pixels, travel, powder);
        self.landing_share = before;
        landing
    }
    /// Half of what lands on a leaf with holes goes through (`lettingThrough`).
    fn lets_through(&self, w: &dyn World, id: Id) -> bool {
        self.tiles.get(&id).is_some_and(|t| {
            t.custom
                && t.mask.is_some()
                && t.sway.is_none()
                && !self.shapes.hand_drawn(w, t.state)
                && self.shapes.collision(w, t.state, t.pos).is_empty()
        })
    }
    fn pass_through(&mut self, w: &dyn World, id: Id, at: V3, colour: i32, pixels: i32) {
        const DROP_HEIGHT: f64 = 0.3;
        let Some(n) = self.tiles.get(&id).map(|t| t.n) else { return };
        let start = at.plus(n.x() * 0.02, -0.02, n.z() * 0.02);
        let Some(below) = self.shapes.trace(w, start, start.plus(0.0, -MAX_FALL, 0.0)) else { return };
        if start.y() - below.point.y() > DROP_HEIGHT {
            self.droplet(start, colour, pixels, start.y() - MAX_FALL, false, 0.0);
        } else {
            self.deposit(w, &below, colour, pixels, Some(v3(0.0, -1.0, 0.0)), false);
        }
    }
    pub fn deposit(&mut self, w: &dyn World, hit: &Hit, colour: i32, mut pixels: i32, travel: Option<V3>, powder: bool) -> Landing {
        if !self.s.enabled || pixels <= 0 || !self.s.walls_and_ceilings && hit.face != Dir::Up {
            return Landing::Nothing;
        }
        if self.beyond_view(w, hit.point) {
            return Landing::Nothing;
        }
        if !powder && self.shapes.in_cauldron_water(w, hit.point) {
            self.into_cauldron(w, hit.point, colour);
            return Landing::Surface;
        }
        if !powder && w.info(w.state(hit.pos)).snow {
            pixels = java_round(pixels as f32 * 1.4);
        }
        let Some(id) = self.tile_at(w, hit.pos, hit.face, hit.on_paint, true) else { return Landing::Nothing };
        let t = &self.tiles[&id];
        let at = t.pixel(hit.on_paint);
        let landing = if t.depth_at(at.0, at.1) > 0 { Landing::Puddle } else { Landing::Surface };
        if !powder {
            let passed = if pixels >= 2 && self.lets_through(w, id) { pixels / 2 } else { 0 };
            self.stamp_at(w, id, hit.on_paint, colour, pixels - passed, 0, travel);
            if passed > 0 {
                self.pass_through(w, id, hit.point, colour, passed);
            }
            return landing;
        }
        let ink = self.ink(colour);
        for (x, y) in self.stamp_powder(w, id, at, pixels, &ink) {
            let Some(t) = self.tiles.get(&id) else { break };
            let (p, face, own) = (t.pixel_center(x, y), t.face, t.pos);
            let pos = (p - face.vec() * 0.02).block();
            if pos == own {
                continue;
            }
            if let Some(n) = self.neighbour_in_plane(w, id, pos, face, p) {
                let (x, y) = self.tiles[&n].pixel(p);
                self.paint_powder(w, n, x, y, &ink);
            }
        }
        landing
    }
    fn neighbour_in_plane(&mut self, w: &dyn World, id: Id, pos: [i32; 3], face: Dir, p: V3) -> Option<Id> {
        let n = self.tile_at(w, pos, face, p, true)?;
        let (a, b) = (self.tiles.get(&n)?, self.tiles.get(&id)?);
        a.same_plane(b, face).then_some(n)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn stamp_at(&mut self, w: &dyn World, id: Id, point: V3, colour: i32, pixels: i32, depth: i32, travel: Option<V3>) {
        let ink = self.ink(colour);
        let Some(t) = self.tiles.get(&id) else { return };
        let (px, py) = t.pixel(point);
        if t.custom && t.n.y() < 0.99 {
            let board = t.n.y().abs() < 0.3 && t.v.y() < -0.7 && self.shapes.hand_drawn(w, t.state);
            let (painted, _) = self.stamp(w, id, (px, py), pixels, &ink, (0.0, 0.0));
            if painted > 0 && depth == 0 && board {
                self.run_down_board(w, id, px, py, colour, pixels);
            }
            return;
        }
        let lean = travel
            .filter(|v| v.length_sqr() > 1.0e-6)
            .map_or((0.0, 0.0), |v| (v.normalize().dot(t.u), v.normalize().dot(t.v)));
        let (face, pw, ph) = (t.face, t.pw, t.ph);
        let (_, spill) = self.stamp(w, id, (px, py), pixels, &ink, lean);
        let mut dropped = false;
        for (x, y) in spill {
            self.spill_cell(w, id, x, y, colour, &mut dropped, depth);
        }
        self.touch_neighbours(id);
        if depth == 0 && face.level() && pixels >= 3 && self.rng.float() < (pixels as f32 / 8.0).min(1.0) {
            self.run_down_board(w, id, px, py, colour, pixels);
        }
        if face != Dir::Up || pw <= 1 || ph <= 1 {
            return;
        }
        let mut started = 0;
        for dx in -2..=2 {
            for dy in -2..=2 {
                let (ex, ey) = (px + dx, py + dy);
                let over = |e: i32, max: i32| if e == 0 { -1 } else if e == max - 1 { max } else { e };
                let (ox, oy) = (over(ex, pw), over(ey, ph));
                if started >= 2 || (ox, oy) == (ex, ey) || !self.tiles.get(&id).is_some_and(|t| t.filled(ex, ey)) {
                    continue;
                }
                if self.spill_cell(w, id, ox, oy, colour, &mut dropped, depth) {
                    started += 1;
                }
            }
        }
    }
    fn run_down_board(&mut self, w: &dyn World, id: Id, px: i32, py: i32, colour: i32, pixels: i32) {
        let Some((pw, ph)) = self.tiles.get(&id).map(|t| (t.pw, t.ph)) else { return };
        let runs = if pixels >= 6 { 2 } else { 1 };
        let budget = java_round(ph as f32 * (0.25 + pixels as f32 / 24.0)).min(ph).max(2);
        for r in 0..runs {
            let aside = if runs > 1 { (if r == 0 { -1 } else { 1 }) * (1 + self.rng.int(2)) } else { 0 };
            let column = clamp_pixel(px + aside, pw);
            let Some(t) = self.tiles.get(&id) else { return };
            let row = (0..ph).rev().find(|&y| t.filled(column, y)).unwrap_or(py);
            if row + 1 < ph {
                let load = Load { remaining: budget, volume: 1 + pixels / 6, colour, depth: 0, source: None };
                self.start_run(w, id, column, row + 1, load);
            }
        }
    }
    /// A pixel beside the tile: on to the next block, down the side, or off. True when it runs.
    #[allow(clippy::too_many_arguments)]
    fn spill_cell(&mut self, w: &dyn World, id: Id, cx: i32, cy: i32, colour: i32, dropped: &mut bool, depth: i32) -> bool {
        let Some(t) = self.tiles.get(&id) else { return false };
        let (p, face, own) = (t.pixel_center(cx, cy), t.face, t.pos);
        if t.is_quad() && self.shapes.visible_solid_at(w, p + face.vec() * 0.01) {
            return false;
        }
        let pos = (p - face.vec() * 0.02).block();
        if pos != own
            && let Some(n) = self.neighbour_in_plane(w, id, pos, face, p)
        {
            let (x, y) = self.tiles[&n].pixel(p);
            self.paint(w, n, x, y, colour);
            return false;
        }
        let Some(t) = self.tiles.get(&id) else { return false };
        let (out_u, out_v) = (!(0..t.pw).contains(&cx), !(0..t.ph).contains(&cy));
        if !out_u && !out_v {
            return false;
        }
        let u = t.u * if cx < 0 { -1.0 } else { 1.0 };
        let v = t.v * if cy < 0 { -1.0 } else { 1.0 };
        let past_v = out_u
            && out_v
            && face == Dir::Up
            && !self.open_beyond(w, t, Dir::of_axis(u))
            && self.open_beyond(w, t, Dir::of_axis(v));
        let d = if out_u && !past_v { u } else { v };
        let way = Dir::of_axis(d);
        let (ex, ey) = (clamp_pixel(cx, t.pw), clamp_pixel(cy, t.ph));
        let edge = t.pixel_center(ex, ey) + d * (0.5 / f64::from(t.res));
        let up = t.faces_up();
        if up
            && self.s.walls_and_ceilings
            && way.level()
            && self.open_beyond(w, t, way)
            && let Some(side) = self.tile_at(w, own, way, edge, true)
        {
            let column = self.tiles[&side].pixel(edge).0;
            if self.pour_over(w, id, ex, ey, side, column, colour, depth) {
                return true;
            }
        }
        if face.level() && way == Dir::Down {
            let load = Load { remaining: 1, volume: 1, colour, depth, source: None };
            self.flow_off_wall_bottom(w, id, ex, load, dropped);
            return false;
        }
        if up && !*dropped {
            *dropped = true;
            self.let_go(w, id, edge.plus(0.0, -0.02, 0.0), colour, 0, f64::NAN);
        }
        false
    }

    // ---- what is open ----

    fn side_exposure(&self, w: &dyn World, pos: [i32; 3]) -> i32 {
        Dir::LEVEL.into_iter().filter(|&d| self.shapes.exposed(w, pos, d)).map(bit).sum()
    }
    pub(super) fn open_beyond(&self, w: &dyn World, t: &CanvasTile, d: Dir) -> bool {
        !t.edge_at_boundary(d) || self.shapes.exposed(w, t.pos, d) && w.fluid(beside(t.pos, d)).is_none()
    }
    fn run_off_new_edges(&mut self, w: &dyn World, id: Id, open: i32) {
        let mut dropped = false;
        for d in Dir::LEVEL.into_iter().filter(|&d| open & bit(d) != 0) {
            let Some(t) = self.tiles.get(&id) else { return };
            let (du, dv) = (d.vec().dot(t.u), d.vec().dot(t.v));
            let (pw, ph) = (t.pw, t.ph);
            let ends = |d: f64, max: i32| if d > 0.0 { (max - 1, max) } else { (0, -1) };
            let along_u = du.abs() > 0.5;
            if !along_u && dv.abs() <= 0.5 {
                continue;
            }
            let ((edge, over), length) = if along_u { (ends(du, pw), ph) } else { (ends(dv, ph), pw) };
            let mut started = 0;
            for k in (0..length).step_by(2) {
                let ((x, y), (ox, oy)) = if along_u { ((edge, k), (over, k)) } else { ((k, edge), (k, over)) };
                let Some(t) = self.tiles.get(&id) else { return };
                if started >= 4 || !t.filled(x, y) {
                    continue;
                }
                let colour = t.colour_at(x, y);
                if self.spill_cell(w, id, ox, oy, colour, &mut dropped, 0) {
                    started += 1;
                }
            }
        }
    }
    fn cloud_up(&mut self, at: &[(V3, i32)]) {
        for _ in 0..(at.len() / 6 + 1).min(8) {
            let (p, colour) = at[self.rng.int(at.len() as i32) as usize];
            self.fog(p, colour);
        }
    }

    // ---- heat ----

    fn heat(&mut self, w: &dyn World, id: Id) {
        let Some(t) = self.tiles.get(&id).filter(|t| !t.is_empty()) else { return };
        if self.now >> 4 != self.heat_round {
            self.heat_round = self.now >> 4;
            self.heat.clear();
        }
        let pos = t.pos;
        let h = *self.heat.entry(pos).or_insert_with(|| heat_at(w, pos));
        if h == 0 {
            return;
        }
        let (now, hot) = (self.now, h == 2);
        let Some(t) = self.tiles.get_mut(&id) else { return };
        t.accelerate_aging(16 * if hot { 11 } else { 2 }, now, false);
        if !t.sizzled || self.rng.int(if hot { 2 } else { 5 }) == 0 {
            t.sizzled = true;
            let at = t.center() + t.n * 0.05;
            self.sound(Noise::Sizzle, at);
            self.effects.push(Effect::Smoke { at, up: 0.02 });
        }
    }

    // ---- blocks that change ----

    /// Before a block changes: it was `was`.
    pub fn block_changing(&mut self, pos: [i32; 3], was: u32) {
        if self.by_pos.is_empty() {
            return;
        }
        if self.by_pos.contains_key(&pos) {
            self.changed.entry(pos).or_insert(was);
            self.near_changed.insert(pos);
        }
        for d in Dir::ALL {
            let n = beside(pos, d);
            if self.by_pos.contains_key(&n) {
                self.near_changed.insert(n);
            }
        }
    }
    fn follow_changes(&mut self, w: &dyn World) {
        self.follow_moves(w);
        for pos in std::mem::take(&mut self.near_changed) {
            for id in self.tiles_at(pos).to_vec() {
                if self.check_block(w, id, false) && self.tiles.get(&id).is_some_and(CanvasTile::is_empty) {
                    self.remove(id);
                }
            }
        }
    }
    fn follow_moves(&mut self, w: &dyn World) {
        let mut moves = Vec::new();
        for (pos, was) in std::mem::take(&mut self.changed) {
            let is = w.state(pos);
            let here = self.tiles_at(pos).to_vec();
            if was == is || here.is_empty() || self.piston_moves(w, pos, was, is, &here, &mut moves) {
                continue;
            }
            if self.grew_or_shrank(w, pos, was, is, &here) {
                continue;
            }
            if let Some(motion) = Motion::of(&self.shapes, w, pos, was, is) {
                self.carry(w, pos, &here, &motion);
            }
        }
        let taken: Vec<_> = moves.into_iter().filter_map(|m| Some((self.take(m.tile)?, m))).collect();
        for (t, m) in taken {
            self.saved.changed(t.pos);
            let mut copy = t.moved(Key { pos: m.to, ..t.key }, m.by.vec());
            copy.mover = m.piston.then_some(true);
            self.put(copy);
        }
    }
    fn piston_moves(&mut self, w: &dyn World, pos: [i32; 3], was: u32, is: u32, here: &[Id], moves: &mut Vec<Move>) -> bool {
        let (before, after) = (w.info(was), w.info(is));
        let left = after.air || after.is("moving_piston");
        let head = before.is("piston_head");
        if left && !head {
            for d in Dir::ALL {
                let to = beside(pos, d);
                if w.moving(to).is_some_and(|m| !m.source && m.direction == d && m.state == was) {
                    moves.extend(here.iter().map(|&tile| Move { tile, to, by: d, piston: true }));
                    return true;
                }
            }
        }
        let tiles = &self.tiles;
        let outer = |facing: Dir| here.iter().copied().filter(move |t| tiles[t].on_outer_face(facing));
        let base = before.is("piston") || before.is("sticky_piston");
        if base && before.id == after.id && before.prop("extended") == Some("false") && after.prop("extended") == Some("true") {
            let Some(facing) = after.facing() else { return false };
            let to = beside(pos, facing);
            let piston = w.moving(to).is_some();
            moves.extend(outer(facing).map(|tile| Move { tile, to, by: facing, piston }));
            return true;
        }
        if head && left {
            let Some(facing) = before.facing() else { return false };
            let by = facing.opposite();
            let to = beside(pos, by);
            if w.moving(to).is_none() {
                return false;
            }
            moves.extend(outer(facing).map(|tile| Move { tile, to, by, piston: true }));
            return true;
        }
        if after.is("moving_piston") && w.moving(pos).is_some_and(|m| m.source) {
            for id in here {
                if let Some(t) = self.tiles.get_mut(id) {
                    t.mover = Some(false);
                }
            }
            return true;
        }
        false
    }
    fn grew_or_shrank(&mut self, w: &dyn World, pos: [i32; 3], was: u32, is: u32, here: &[Id]) -> bool {
        let (before, after) = (w.info(was), w.info(is));
        if before.id != after.id {
            return false;
        }
        if before.is("snow") {
            let deeper = after.number("layers") > before.number("layers");
            let (buried, rest): (Vec<Id>, Vec<Id>) =
                here.iter().partition(|t| deeper && self.tiles[t].face == Dir::Up);
            for id in buried {
                self.remove(id);
            }
            if !rest.is_empty() {
                self.carry(w, pos, &rest, &Motion::Stay);
            }
            return true;
        }
        if before.is("cake") {
            self.carry(w, pos, here, &Motion::Stay);
            return true;
        }
        false
    }
    /// Moves blood pixel by pixel to where its block has turned.
    fn carry(&mut self, w: &dyn World, pos: [i32; 3], tiles: &[Id], motion: &Motion) {
        let mut carried = Vec::new();
        for &id in tiles {
            let Some(t) = self.take(id) else { continue };
            self.saved.changed(t.pos);
            carried.extend(t.lift().into_iter().map(|pixel| Carried {
                at: t.pixel_center(pixel.px, pixel.py),
                normal: t.n,
                pixel,
                res: t.res,
            }));
        }
        let corner = V3::of(pos);
        let now = self.now;
        let (mut landed, mut lost) = (Vec::new(), Vec::new());
        for c in carried {
            let local = c.at - corner;
            let at = motion.point(local) + corner;
            let n = motion.normal(local, c.normal);
            let id = self.tile_at(w, pos, Dir::of_axis(n), at, true);
            let placed = id.is_some_and(|id| {
                self.tiles.get_mut(&id).is_some_and(|t| {
                    t.off(at).abs() <= 0.03 && t.place(&c.pixel, t.pixel_x(at), t.pixel_y(at), now)
                })
            });
            match id.filter(|_| placed) {
                Some(id) if !landed.contains(&id) => landed.push(id),
                Some(_) => {}
                None => lost.push(c),
            }
        }
        self.let_go_of_turn(w, &landed, &lost);
    }
    fn let_go_of_turn(&mut self, w: &dyn World, landed: &[Id], lost: &[Carried]) {
        let now = self.now;
        let (mut drops, mut trickles) = (0, 0);
        for &id in landed {
            let Some(t) = self.tiles.get_mut(&id).filter(|t| !t.faces_up()) else { continue };
            let Some((excess, (x, y, colour))) = t.settle_excess(now) else { continue };
            let (at, ph) = (t.pixel_center(x, y), t.ph);
            if t.n.y() < -0.5 {
                if drops < TURN_DROPS {
                    drops += 1;
                    self.let_go(w, id, at.plus(0.0, -0.03, 0.0), colour, excess.min(3), f64::NAN);
                }
            } else if t.n.y().abs() < 0.5 && trickles < TURN_TRICKLES && self.s.walls_and_ceilings {
                let load = Load {
                    remaining: ph.min(2 + excess),
                    volume: (1 + excess / 4).min(3),
                    colour,
                    depth: 0,
                    source: None,
                };
                if self.start_run(w, id, x, y + 1, load) {
                    trickles += 1;
                }
            }
        }
        let wet = lost.iter().filter(|c| !c.pixel.powder && mix::wetness(now, c.pixel.born, c.pixel.life) >= 0.5);
        for c in wet.step_by(6).take((TURN_DROPS - drops).max(0) as usize) {
            self.droplet(c.at, c.pixel.rgb, (c.res / 2).min(1 + i32::from(c.pixel.depth)), c.at.y() - MAX_FALL, false, 0.0);
        }
    }
    fn droplet(&mut self, at: V3, colour: i32, carried: i32, floor: f64, vanishes: bool, life_share: f32) {
        self.effects.push(Effect::Droplet(Droplet { at, colour, carried, floor, life_share, velocity: None, vanishes }));
    }
    /// A piston has set the block down.
    fn settle(&mut self, w: &dyn World, id: Id) -> bool {
        let Some(t) = self.tiles.get(&id) else { return false };
        let (pos, state) = (t.pos, w.state(t.pos));
        if state == t.state {
            self.refresh_visibility(w, id);
            return true;
        }
        if w.info(state).air {
            return true;
        }
        self.carry(w, pos, &[id], &Motion::Stay);
        false
    }

    // ---- which tile ----

    /// One of the block's own tiles, unless the state has changed under it.
    fn standing(&mut self, key: &Key, state: u32) -> Option<Id> {
        let id = self.tile_by_key(key)?;
        if self.tiles[&id].state == state {
            return Some(id);
        }
        self.remove(id);
        None
    }
    fn cross_tiles(&mut self, w: &dyn World, pos: [i32; 3], state: u32) -> Vec<Id> {
        let (res, now) = (self.resolution(), self.now);
        let quads = self.shapes.quads(w, state);
        let offset = w.offset(state, pos);
        let mut tiles: Vec<Id> = Vec::new();
        for (q, quad) in quads.iter().filter(|q| q.culled.is_none()).take(8).enumerate() {
            let key = Key { pos, face: Dir::Up, part: 100 + q as i32 };
            let id = self.standing(&key, state).or_else(|| {
                let tile = self.shapes.quad_tile(w, key, state, quad, res, offset, now)?;
                Some(self.add(w, tile))
            });
            tiles.extend(id);
        }
        for (i, &a) in tiles.iter().enumerate() {
            let Some(ta) = self.tiles.get(&a).filter(|t| t.twin.is_none()) else { continue };
            let twin = tiles.iter().enumerate().find(|&(j, b)| {
                i != j
                    && self.tiles.get(b).is_some_and(|tb| {
                        tb.twin.is_none()
                            && ta.n.dot(tb.n) < -0.98
                            && ta.center().distance_sqr(tb.center()) < 1.0e-4
                    })
            });
            if let Some((_, &b)) = twin {
                for (one, other) in [(a, b), (b, a)] {
                    if let Some(t) = self.tiles.get_mut(&one) {
                        t.twin = Some(other);
                    }
                }
            }
        }
        tiles
    }
    pub(super) fn sign_tiles(&mut self, w: &dyn World, pos: [i32; 3], state: u32) -> Vec<Id> {
        let (res, now) = (self.resolution(), self.now);
        let corner = V3::of(pos);
        let mut tiles = Vec::new();
        for (i, r) in self.shapes.rects(w, state).iter().enumerate() {
            let key = Key { pos, face: Dir::Up, part: SIGN_KEY_BASE + i as i32 };
            let id = self.standing(&key, state).unwrap_or_else(|| {
                let side = |v: f64| round(v * f64::from(res)).clamp(1, Atlas::TILE);
                let (pw, ph) = (side(r.w), side(r.h));
                let mask = r.mask(pw, ph);
                let mut t = CanvasTile::plane(key, state, r.origin + corner, r.u, r.v, r.w, r.h, res, now, mask, pw, ph);
                if r.n.dot(t.n) < 0.0 {
                    t.n = t.n * -1.0;
                }
                t.sway = r.hinge.map(|(p, axis)| (p + corner, axis));
                self.add(w, t)
            });
            tiles.push(id);
        }
        tiles
    }
    fn nearest_plane(&self, tiles: &[Id], p: V3, face: Option<Dir>) -> Option<Id> {
        let mut best = None;
        let mut least = f64::MAX;
        for &id in tiles {
            let Some(t) = self.tiles.get(&id) else { continue };
            if face.is_some_and(|f| Dir::of_axis(t.n) != f) {
                continue;
            }
            let off = (p - t.center()).dot(t.n);
            let past = |v: f64, max: f64| (-v).max(v - max).max(0.0);
            let l = p - t.o;
            let d = off.abs() * 4.0
                + if off < 0.0 { 0.01 } else { 0.0 }
                + past(l.dot(t.u), t.w)
                + past(l.dot(t.v), t.h);
            if d < least {
                least = d;
                best = Some(id);
            }
        }
        if best.is_none() && face.is_some() { self.nearest_plane(tiles, p, None) } else { best }
    }

    /// Runs of blood down a dripstone, as `EnvironmentalStains` starts them.
    pub fn coat_dripstone(&mut self, w: &dyn World, pos: [i32; 3], state: u32, colour: i32, amount: f32) {
        if !self.s.enabled || !self.s.walls_and_ceilings || self.beyond_view(w, V3::of(pos).plus(0.5, 0.5, 0.5)) {
            return;
        }
        let res = self.resolution();
        let ink = self.ink(colour);
        for id in self.cross_tiles(w, pos, state) {
            let Some(t) = self.tiles.get(&id) else { continue };
            if t.twin.is_some_and(|twin| twin < id) {
                continue;
            }
            let (pw, ph) = (t.pw, t.ph);
            let px = pw / 2 + self.rng.int(3) - 1;
            let py = ((f64::from(ph) * (0.15 + self.rng.double() * 0.2)) as i32).max(1);
            let pixels = java_round((6.0 + amount * 18.0) * ((res * res) as f32 / 256.0)).max(3);
            self.stamp(w, id, (px, py), pixels, &ink, (0.0, 0.0));
            for _ in 0..2 {
                let column = clamp_pixel(px + self.rng.int(5) - 2, pw);
                let load = Load {
                    remaining: (f64::from(ph) * (0.4 + f64::from(amount) * 0.6)) as i32,
                    volume: 1 + java_round(amount * 2.0),
                    colour,
                    depth: 0,
                    source: None,
                };
                self.start_run(w, id, column, (py + 1).min(ph - 1), load);
            }
        }
    }

    pub fn tile_at(&mut self, w: &dyn World, pos: [i32; 3], face: Dir, point: V3, create: bool) -> Option<Id> {
        let state = w.state(pos);
        if w.info(state).air || self.shapes.sways(w, state) {
            return None;
        }
        let l = point - V3::of(pos);
        if self.shapes.hand_drawn(w, state) {
            if !create || self.shapes.lidded(w, state) && !self.shapes.on_drawn(w, state, l, face) {
                return None;
            }
            let tiles = self.sign_tiles(w, pos, state);
            return self.nearest_plane(&tiles, point, Some(face));
        }
        if self.shapes.is_cross(w, state) {
            if !create {
                return None;
            }
            let tiles = self.cross_tiles(w, pos, state);
            return self.nearest_plane(&tiles, point, None);
        }
        let shape = self.shapes.outline(w, state, pos);
        if shape.is_empty() {
            return None;
        }
        if let Some(faces) = self.shapes.model_faces(w, state, &shape) {
            return self.model_tile(w, pos, state, &faces, face, l, create);
        }
        let mut best = (0, f64::MAX);
        for (i, b) in shape.iter().enumerate() {
            let d = off_side(b, face, l);
            if d < best.1 {
                best = (i, d);
            }
        }
        if best.1 > 0.35 {
            return None;
        }
        self.box_tile(w, Key { pos, face, part: best.0 as i32 }, state, &shape[best.0], create)
    }
    /// The tile on a side of a box, or on a straight face of the model.
    fn box_tile(&mut self, w: &dyn World, key: Key, state: u32, b: &Aabb, create: bool) -> Option<Id> {
        if let Some(id) = self.tile_by_key(&key) {
            if self.tiles[&id].state == state {
                return Some(id);
            }
            if self.rebind(w, id, state) {
                return Some(id);
            }
        }
        if !create {
            return None;
        }
        let mut t = CanvasTile::boxed(key, key.face, state, b, self.resolution(), self.now);
        if !self.pattern() {
            t.set_base_tones(self.shapes.base_tones(w, &t));
        }
        if key.face == Dir::Up {
            t.exposed_mask = self.side_exposure(w, key.pos) | t.inset_edges();
        }
        let id = self.add(w, t);
        self.refresh_visibility(w, id);
        Some(id)
    }
    /// The block is another now: the tile stays if its face does, else its blood falls.
    fn rebind(&mut self, w: &dyn World, id: Id, state: u32) -> bool {
        let Some(t) = self.tiles.get_mut(&id) else { return false };
        let was = t.state;
        t.state = state;
        if self.face_still_exists(w, id) {
            self.refresh_visibility(w, id);
            return true;
        }
        if let Some(t) = self.tiles.get_mut(&id) {
            t.state = was;
        }
        self.release_as_droplets(w, id);
        self.remove(id);
        false
    }
    fn face_still_exists(&self, w: &dyn World, id: Id) -> bool {
        let Some(t) = self.tiles.get(&id).filter(|t| !t.custom) else { return false };
        let shape = self.shapes.outline(w, t.state, t.pos);
        if shape.is_empty() {
            return false;
        }
        let corner = V3::of(t.pos);
        if t.is_quad() {
            let have = t.bounds().shifted(corner * -1.0);
            return self.shapes.model_faces(w, t.state, &shape).is_some_and(|f| f.has_face(t.face, &have));
        }
        let c = t.center() - corner;
        let axis = t.face.axis();
        shape.iter().any(|b| {
            let plane = if t.face.positive() { b.max[axis] } else { b.min[axis] };
            (c.0[axis] - plane).abs() <= 1.0e-3
                && (0..3).filter(|&i| i != axis).all(|i| c.0[i] >= b.min[i] - 1.0e-6 && c.0[i] <= b.max[i] + 1.0e-6)
        })
    }

    fn cover(&self, w: &dyn World, pos: [i32; 3], own: bool) -> Cover {
        let state = w.state(pos);
        if w.info(state).air || own && self.shapes.sways(w, state) {
            return Cover::Nothing;
        }
        let outline = self.shapes.outline(w, state, pos);
        let faces = if outline.is_empty() { None } else { self.shapes.model_faces(w, state, &outline) };
        match faces {
            Some(f) if own || !f.within_outline => Cover::Drawn(f),
            _ if own => Cover::Boxes(outline),
            _ => Cover::Boxes(self.shapes.collision(w, state, pos)),
        }
    }
    fn refresh_visibility(&mut self, w: &dyn World, id: Id) {
        let Some(t) = self.tiles.get(&id).filter(|t| !t.custom) else { return };
        let mut covers: HashMap<[i32; 3], Cover> = HashMap::new();
        let visible: Vec<bool> = (0..t.tone.len())
            .map(|i| {
                let (x, y) = t.xy(i);
                let p = t.pixel_center(x, y) + t.n * 0.01;
                let pos = p.block();
                let l = p - V3::of(pos);
                match covers.entry(pos).or_insert_with(|| self.cover(w, pos, pos == t.pos)) {
                    Cover::Nothing => true,
                    Cover::Drawn(faces) => !faces.inside_solid(l),
                    Cover::Boxes(boxes) => !boxes.iter().any(|b| b.inflate(0.002).contains(l)),
                }
            })
            .collect();
        let visible = visible.contains(&false).then_some(visible);
        if let Some(t) = self.tiles.get_mut(&id) {
            t.apply_visibility(visible);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn model_tile(&mut self, w: &dyn World, pos: [i32; 3], state: u32, faces: &ModelFaces, face: Dir, l: V3, create: bool) -> Option<Id> {
        let least = |a: Option<(usize, f64)>, (i, d): (usize, f64)| if a.is_some_and(|a| a.1 <= d) { a } else { Some((i, d)) };
        let tilted = faces
            .slanted
            .iter()
            .enumerate()
            .filter(|(_, s)| Dir::nearest(s.n) == face)
            .map(|(i, s)| (i, s.score(l)))
            .fold(None, least);
        let flat = faces
            .faces
            .iter()
            .enumerate()
            .filter(|(_, f)| f.dir == face)
            .map(|(i, f)| (i, off_side(&f.bounds, face, l)))
            .fold(None, least);
        let flat_score = flat.map_or(f64::MAX, |f| f.1);
        if let Some((i, score)) = tilted.filter(|t| t.1 <= 0.35 && t.1 < flat_score) {
            debug_assert!(score.is_finite());
            return self.plane_tile(w, pos, state, faces.slanted[i].index, create);
        }
        let flat = &faces.faces[flat.filter(|f| f.1 <= 0.35)?.0];
        if face == Dir::Up && flat.bounds.max[1] <= self.shapes.cauldron_water(w, state) + 1.0e-3 {
            return None;
        }
        let glass_like = || w.info(state).half_transparent() && full_block(&self.shapes.collision(w, state, pos));
        if flat.cut.is_some() && !glass_like() {
            return self.plane_tile(w, pos, state, flat.quad, create);
        }
        self.box_tile(w, Key { pos, face, part: quad_key(face, &flat.bounds) }, state, &flat.bounds, create)
    }
    fn plane_tile(&mut self, w: &dyn World, pos: [i32; 3], state: u32, index: usize, create: bool) -> Option<Id> {
        let key = Key { pos, face: Dir::Up, part: SLANTED_KEY_BASE + index as i32 };
        if let Some(id) = self.standing(&key, state) {
            return Some(id);
        }
        if !create {
            return None;
        }
        let quads = self.shapes.quads(w, state);
        let tile = self.shapes.quad_tile(w, key, state, quads.get(index)?, self.resolution(), V3::default(), self.now)?;
        Some(self.add(w, tile))
    }

    // ---- blood whose block is gone ----

    pub(super) fn release_as_droplets(&mut self, w: &dyn World, id: Id) {
        let Some(t) = self.tiles.get(&id).filter(|t| t.count > 0) else { return };
        let floor = t.o.y() - MAX_FALL;
        if t.face == Dir::Up && !t.custom {
            let c = t.center();
            if let Some(below) = self.ground_below(w, c) {
                let fall = (c.y() - below).max(0.25).sqrt();
                let land_tick = self.now + (4.0 + 4.0 * fall) as i32;
                let from = t.clone();
                let pixels = from.falling_snapshot(self.now);
                if pixels.is_empty() {
                    return;
                }
                for _ in 0..(pixels.len() / 8).clamp(1, 6) {
                    let px = pixels[self.rng.int(pixels.len() as i32) as usize];
                    self.droplet(from.pixel_center(px.0, px.1), px.2, 0, floor, true, 0.0);
                }
                self.falling.push(Falling { pixels, from, land_tick });
                return;
            }
        }
        let wet = t.falling_snapshot(self.now);
        let group = wet.len().div_ceil(8).max(1);
        let carried = (t.res / 2).min(group as i32);
        let drops: Vec<_> =
            wet.iter().step_by(group).map(|p| (t.pixel_center(p.0, p.1), p.2, p.5 as f32 / 1000.0)).collect();
        for (at, colour, share) in drops {
            self.droplet(at, colour, carried, floor, false, share);
        }
    }
    fn ground_below(&self, w: &dyn World, c: V3) -> Option<f64> {
        let hit = self.shapes.trace(w, c.plus(0.0, -0.01, 0.0), c.plus(0.0, -MAX_FALL, 0.0))?;
        (hit.face == Dir::Up).then(|| hit.point.y())
    }
    fn land_falling_shapes(&mut self, w: &dyn World) {
        let now = self.now;
        let (landing, still) = std::mem::take(&mut self.falling).into_iter().partition(|f: &Falling| now >= f.land_tick);
        self.falling = still;
        for f in landing {
            let c = f.from.center();
            let Some(y) = self.ground_below(w, c) else { continue };
            if w.fluid(v3(c.x(), y + 0.05, c.z()).block()).is_some() {
                let at: Vec<_> = f
                    .pixels
                    .iter()
                    .map(|p| {
                        let at = f.from.pixel_center(p.0, p.1);
                        (v3(at.x(), y + 0.3, at.z()), p.2)
                    })
                    .collect();
                self.cloud_up(&at);
                continue;
            }
            let mut centre = None;
            for &(px, py, colour, units, powder, share) in &f.pixels {
                let p = f.from.pixel_center(px, py);
                let at = v3(p.x(), y, p.z());
                let Some(id) = self.tile_at(w, at.plus(0.0, -0.02, 0.0).block(), Dir::Up, at, true) else { continue };
                let t = &self.tiles[&id];
                if (t.o.y() - y).abs() > 0.05 {
                    continue;
                }
                let (tx, ty) = t.pixel(at);
                let ink = self.ink(colour);
                if powder {
                    self.paint_powder(w, id, tx, ty, &ink);
                } else {
                    let ink = Ink { share: share as f32 / 1000.0, ..ink };
                    for _ in 0..units.max(1) {
                        self.paint_thin(w, id, tx, ty, &ink, 0);
                    }
                }
                centre.get_or_insert(id);
                self.touch_neighbours(id);
            }
            let Some(centre) = centre else { continue };
            let at = v3(c.x(), y, c.z());
            if let Some(t) = self.tiles.get_mut(&centre) {
                let (x, y) = t.pixel(at);
                t.add_ripple(x, y, now, f.pixels.len() as i32 * 2);
            }
            self.splash_walls_around(w, &f, y);
            self.sound(Noise::Plop(f.pixels.len()), at);
        }
    }
    fn splash_walls_around(&mut self, w: &dyn World, f: &Falling, y: f64) {
        let step = 1.0 / f64::from(f.from.res);
        for d in Dir::LEVEL {
            let mut splashes = 0;
            for &(px, py, colour, ..) in &f.pixels {
                if splashes >= 2 {
                    break;
                }
                if self.rng.int(3) != 0 {
                    continue;
                }
                let p = f.from.pixel_center(px, py);
                let at = v3(p.x(), y, p.z());
                let floor = at.plus(0.0, -0.02, 0.0).block();
                let next = beside(floor, d);
                let wall = beside(next, Dir::Up);
                let edge = at + d.vec() * step + v3(0.0, -0.02, 0.0);
                if edge.block() != next || !self.shapes.exposed(w, wall, d.opposite()) {
                    continue;
                }
                let mut point = at.plus(0.0, 0.05, 0.0);
                point.0[d.axis()] = f64::from(wall[d.axis()]) + if d.positive() { 0.0 } else { 1.0 };
                let Some(id) = self.tile_at(w, wall, d.opposite(), point, true) else { continue };
                let height = 2 + self.rng.int(3);
                let t = &self.tiles[&id];
                let (pw, row, col) = (t.pw, (t.ph - 1 - height).max(0), t.pixel(point).0);
                self.paint(w, id, col, row, colour);
                if self.rng.coin() {
                    let aside = if self.rng.coin() { 1 } else { -1 };
                    self.paint(w, id, clamp_pixel(col + aside, pw), row, colour);
                }
                let load = Load { remaining: height + 1, volume: 1, colour, depth: 1, source: None };
                self.start_run(w, id, col, row + 1, load);
                splashes += 1;
            }
        }
    }

    // ---- cauldrons ----

    pub fn into_cauldron(&mut self, w: &dyn World, at: V3, colour: i32) {
        let pos = at.block();
        let height = self.shapes.cauldron_water(w, w.state(pos));
        if height <= 0.0 {
            return;
        }
        self.fog(v3(at.x(), at.y().min(f64::from(pos[1]) + height - 0.12), at.z()), colour);
        let t = self.tints.entry(pos).or_insert(Tint { colour: 0, amount: 0.0, shown_step: -1, shown_tick: 0 });
        let was = t.amount;
        t.amount = (was + TINT_PER_DROP).min(TINT_MAX);
        t.colour = if was <= 0.0 {
            colour & 0xff_ffff
        } else {
            mix_rgb(t.colour, colour, [TINT_PER_DROP / (was + TINT_PER_DROP); 3])
        };
    }
    fn tick_tints(&mut self, w: &dyn World) {
        let opacity = self.s.opacity as f32 / 100.0;
        for (pos, mut t) in std::mem::take(&mut self.tints) {
            let loaded = w.loaded([pos[0] >> 4, pos[2] >> 4]);
            let height = if loaded { self.shapes.cauldron_water(w, w.state(pos)) } else { 0.0 };
            t.amount -= t.amount * TINT_CLEARS + 1.0e-5;
            if height <= 0.0 || t.amount <= 0.01 {
                if self.water.remove(&pos).is_some() {
                    self.effects.push(Effect::RedrawWater(pos));
                }
                continue;
            }
            let step = java_round(t.amount * opacity * TINT_STEPS);
            if step != t.shown_step && self.now - t.shown_tick >= TINT_REDRAW_TICKS {
                t.shown_step = step;
                t.shown_tick = self.now;
                let amount = java_round(step as f32 * 255.0 / TINT_STEPS).min(255);
                self.water.insert(pos, (amount as u32) << 24 | (t.colour & 0xff_ffff) as u32);
                self.effects.push(Effect::RedrawWater(pos));
            }
            self.tints.insert(pos, t);
        }
    }

    // ---- a tick ----

    /// The block models are others: blood stays where they still have a face for it.
    pub fn resources_changed(&mut self, w: &dyn World) {
        self.shapes.clear();
        let ids: Vec<Id> = self.tiles.keys().copied().collect();
        for id in ids {
            if !self.still_drawn(w, id) {
                self.release_as_droplets(w, id);
                self.remove(id);
            } else if !self.pattern()
                && let Some(t) = self.tiles.get(&id).filter(|t| !t.custom)
            {
                let tones = self.shapes.base_tones(w, t);
                if let Some(t) = self.tiles.get_mut(&id) {
                    t.set_base_tones(tones);
                    t.dirty = true;
                }
            }
        }
    }
    fn still_drawn(&self, w: &dyn World, id: Id) -> bool {
        let t = &self.tiles[&id];
        if t.is_quad() {
            return self.face_still_exists(w, id);
        }
        if !t.custom {
            let shape = self.shapes.outline(w, t.state, t.pos);
            return !shape.is_empty() && self.shapes.model_faces(w, t.state, &shape).is_none();
        }
        if (SIGN_KEY_BASE..SLANTED_KEY_BASE).contains(&t.key.part) {
            return true;
        }
        let want = [t.o, t.o + t.u * t.w, t.o + t.v * t.h];
        let corner = V3::of(t.pos);
        self.shapes.quads(w, t.state).iter().any(|q| {
            q.corners.iter().any(|&c| {
                let shift = t.o - c - corner;
                shift.length_sqr() <= 0.25
                    && want
                        .iter()
                        .all(|p| q.corners.iter().any(|&d| p.distance_sqr(d + corner + shift) < 1.0e-5))
            })
        })
    }

    /// `tickTimed`, with a level. `still` while the game is paused or its ticks are frozen.
    pub fn tick(&mut self, w: &dyn World, still: bool) {
        self.tick_tints(w);
        if still {
            return self.flush(w);
        }
        self.now += 1;
        if !self.s.enabled {
            if !self.tiles.is_empty() || !self.falling.is_empty() || !self.runs.is_empty() || self.saved.active() {
                self.unload(&|state| Some(w.info(state).id.clone()));
            }
            return;
        }
        self.tick_saved(w);
        if self.tiles.is_empty() && self.falling.is_empty() && self.runs.is_empty() {
            return;
        }
        self.follow_changes(w);
        self.advance_runs(w);
        self.land_falling_shapes(w);
        self.relax_puddles(w);
        let (now, fresh) = (self.now, self.s.forever_fresh);
        let ids: Vec<Id> = self.tiles.keys().copied().collect();
        for (i, id) in ids.into_iter().enumerate() {
            let i = i as i32;
            if !self.tiles.contains_key(&id) || i & 15 == now & 15 && !self.check_block(w, id, true) {
                continue;
            }
            if now & 1 == 0 {
                self.tilt(w, id);
            }
            let Some(t) = self.tiles.get_mut(&id) else { continue };
            if (i + 1 + now) & 7 == 0 && t.age(now, &mut self.rng, fresh) || !t.ripples.is_empty() {
                t.dirty = true;
            }
            if t.is_empty() {
                self.remove(id);
            }
        }
        self.flush(w);
    }
    fn check_block(&mut self, w: &dyn World, id: Id, timed: bool) -> bool {
        let Some(t) = self.tiles.get_mut(&id) else { return false };
        let pos = t.pos;
        if !w.loaded([pos[0] >> 4, pos[2] >> 4]) {
            self.chunk_gone(w, pos);
            return false;
        }
        if t.mover.is_some() {
            if w.moving(pos).is_some() {
                return false;
            }
            t.mover = None;
            if !self.settle(w, id) {
                return false;
            }
        }
        let state = w.state(pos);
        if self.tiles.get(&id).is_some_and(|t| t.state != state) && !self.rebind(w, id, state) {
            return false;
        }
        let Some(t) = self.tiles.get(&id) else { return false };
        let flush = !t.custom && t.plane_at_boundary();
        if flush && !self.shapes.exposed(w, pos, t.face) {
            self.remove(id);
            return false;
        }
        let (n, face) = (t.n, t.face);
        let wet_at = if flush { beside(pos, face) } else { pos };
        if w.fluid(wet_at).is_some() || self.shapes.cauldron_water(w, state) > 0.0 {
            let washed = self.wash_under_water(w, id);
            if !washed.is_empty() {
                let at: Vec<_> = washed.into_iter().map(|(p, colour)| (p + n * 0.15, colour)).collect();
                self.cloud_up(&at);
            }
            if self.tiles.get(&id).is_none_or(CanvasTile::is_empty) {
                self.remove(id);
                return false;
            }
        }
        self.drip_from_ceiling(w, id);
        let Some(t) = self.tiles.get(&id) else { return false };
        if !t.custom && face == Dir::Up && !t.is_empty() {
            let mask = self.side_exposure(w, pos) | t.inset_edges();
            let was = t.exposed_mask;
            if mask != was {
                self.refresh_visibility(w, id);
            }
            if let Some(t) = self.tiles.get_mut(&id) {
                t.exposed_mask = mask;
            }
            if mask & !was != 0 {
                self.run_off_new_edges(w, id, mask & !was);
            }
        }
        if timed && self.s.rain_washes && w.raining_at(beside(pos, face)) {
            let now = self.now;
            if let Some(t) = self.tiles.get_mut(&id) {
                t.accelerate_aging(16 * 6, now, true);
            }
        }
        if timed && self.s.heat_dries {
            self.heat(w, id);
        }
        true
    }
    fn relax_puddles(&mut self, w: &dyn World) {
        if self.now & 3 != 0 || self.tiles.is_empty() {
            return;
        }
        let all: Vec<Id> = self.tiles.keys().copied().collect();
        let mut done = 0;
        for k in 0..all.len() {
            if done >= RELAX_BUDGET {
                break;
            }
            let id = all[(self.relax_cursor + k) % all.len()];
            if !self.tiles.get(&id).is_some_and(|t| t.active && !t.custom && t.face == Dir::Up) {
                continue;
            }
            done += 1;
            if self.relax(w, id) {
                self.touch_neighbours(id);
            } else if let Some(t) = self.tiles.get_mut(&id) {
                t.active = false;
            }
        }
        self.relax_cursor = (self.relax_cursor + done.max(1)) % all.len();
    }
    /// Draws what changed.
    fn flush(&mut self, w: &dyn World) {
        let due: Vec<Id> =
            self.tiles.iter().filter(|(_, t)| t.dirty || t.reshade || t.slot < 0).map(|(&id, _)| id).collect();
        for id in due {
            let changed = self.tiles.get(&id).is_some_and(|t| t.dirty);
            if self.refresh(w, id) && changed {
                self.reshade_around(id);
            }
            if let Some(t) = self.tiles.get(&id) {
                self.saved.changed(t.pos);
            }
        }
    }

    /// Water about a point takes the blood along.
    pub fn wash_around(&mut self, at: V3, radius: f64, ticks: i32) {
        let now = self.now;
        for t in self.tiles.values_mut() {
            if V3::of(t.pos).plus(0.5, 0.5, 0.5).distance_sqr(at) <= radius * radius {
                t.accelerate_aging(ticks, now, true);
            }
        }
    }
    pub fn moving_count(&self) -> usize {
        self.runs.len() + self.falling.len()
    }
    /// A stamp may flow this many times from one surface to the next.
    pub const FLOW_DEPTH: i32 = MAX_FLOW_DEPTH;
}

/// 2 on or against something hot, 1 near it.
fn heat_at(w: &dyn World, pos: [i32; 3]) -> u8 {
    let hot = |p: [i32; 3]| w.info(w.state(p)).hot;
    if hot(pos) {
        return 2;
    }
    let mut warm = 0;
    for dx in -2i32..=2 {
        for dy in -2i32..=2 {
            for dz in -2i32..=2 {
                if hot([pos[0] + dx, pos[1] + dy, pos[2] + dz]) {
                    if dx.abs() + dy.abs() + dz.abs() <= 1 {
                        return 2;
                    }
                    warm = 1;
                }
            }
        }
    }
    warm
}

/// `cauldronWaterColour`: the water's own colour with the blood in it.
pub fn water_colour(tint: u32, base: i32) -> i32 {
    let k = (tint >> 24) as f32 / 255.0;
    base & !0xff_ffff | mix_rgb(base, tint as i32, [k, k, (k * TINT_BLUE_PULL).min(1.0)])
}
