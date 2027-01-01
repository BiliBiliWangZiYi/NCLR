//! What of `CanvasTile.java` goes on from one tile to the next: painting, stamps, puddles
//! spreading, and the picture of a tile, which needs its neighbours.

use std::collections::{HashSet, VecDeque};

use super::blocks::World;
use super::geom::{Dir, beside};
use super::tile::{
    BASE, CanvasTile, Candidates, EMPTY, Id, Ink, LIGHT, MAX_DEPTH, OVERFLOW_REACH, RIPPLE_TICKS, SPREAD_DEPTH,
    TONE_FACTOR, clamp_pixel, neighbour,
};
use super::{Effect, Surfaces, bit, shading};
use crate::kinds::{GLOW_BIT, java_round};
use crate::vec::{Rng, V3};

/// How far past its own edge a tile looks to shade its puddle.
pub const HALO: i32 = 6;

/// `CanvasTile.Body`: joined puddles, each with the pixels that belong.
#[derive(Debug, Default)]
pub struct Body(pub Vec<(Id, Vec<usize>)>);

impl Surfaces {
    fn units(&self, body: &Body, of: impl Fn(i32) -> i32) -> i32 {
        body.0
            .iter()
            .filter_map(|(id, pool)| Some((self.tiles.get(id)?, pool)))
            .flat_map(|(t, pool)| pool.iter().map(|&i| of(i32::from(t.depth[i]))))
            .sum()
    }
    pub fn mass(&self, body: &Body) -> i32 {
        self.units(body, |d| d)
    }
    pub fn excess(&self, body: &Body) -> i32 {
        self.units(body, |d| (d - 1).max(0))
    }
    /// Takes a unit where the puddle is deepest, and nearest to `lip`.
    pub fn draw(&mut self, body: &Body, lip: V3) -> bool {
        let (mut deepest, mut best, mut score) = (1, None, f64::MAX);
        for (id, pool) in &body.0 {
            let Some(t) = self.tiles.get(id) else { continue };
            let jitter = 2.5 / f64::from(t.res);
            for &i in pool {
                let d = t.depth[i];
                if d < 2 || d < deepest {
                    continue;
                }
                let (x, y) = t.xy(i);
                let s = t.pixel_center(x, y).distance_sqr(lip) + self.rng.double() * jitter * jitter;
                if d > deepest || s < score {
                    (deepest, best, score) = (d, Some((*id, i)), s);
                }
            }
        }
        let Some((id, i)) = best else { return false };
        if let Some(t) = self.tiles.get_mut(&id) {
            t.take_unit(i);
            t.active = true;
        }
        true
    }

    /// `CanvasTile.body`
    pub fn body(&mut self, w: &dyn World, start: Id, px: i32, py: i32, max: usize) -> Body {
        let mut body = Body::default();
        let mut seen = vec![start];
        let mut queue = VecDeque::from([(start, px, py)]);
        while body.0.len() < max {
            let Some((id, px, py)) = queue.pop_front() else { break };
            let Some(t) = self.tiles.get(&id) else { continue };
            let pool = t.pool(px, py);
            if pool.is_empty() {
                continue;
            }
            let (pw, ph) = (t.pw, t.ph);
            let mut edges = Vec::new();
            for &i in &pool {
                let (x, y) = t.xy(i);
                if x == 0 {
                    edges.push((-1, y));
                }
                if x == pw - 1 {
                    edges.push((pw, y));
                }
                if y == 0 {
                    edges.push((x, -1));
                }
                if y == ph - 1 {
                    edges.push((x, ph));
                }
            }
            body.0.push((id, pool));
            for (x, y) in edges {
                let Some((n, nx, ny)) = self.across(w, id, x, y, false) else { continue };
                if !seen.contains(&n) && self.tiles.get(&n).is_some_and(|n| n.liquid(nx, ny)) {
                    seen.push(n);
                    queue.push_back((n, nx, ny));
                }
            }
        }
        body
    }

    // ---- FLOW ----

    /// The block and point a pixel past the tile's edge lies on.
    fn over_edge(&self, id: Id, px: i32, py: i32) -> Option<([i32; 3], Dir, V3)> {
        let t = self.tiles.get(&id)?;
        let p = t.pixel_center(px, py);
        let pos = (p - t.face.vec() * 0.02).block();
        (pos != t.pos).then_some((pos, t.face, p))
    }
    fn in_plane(&self, a: Id, b: Id, face: Dir) -> bool {
        let (Some(a), Some(b)) = (self.tiles.get(&a), self.tiles.get(&b)) else { return false };
        a.same_plane(b, face)
    }
    pub fn across(&mut self, w: &dyn World, id: Id, px: i32, py: i32, create: bool) -> Option<(Id, i32, i32)> {
        let (pos, face, p) = self.over_edge(id, px, py)?;
        let n = self.tile_at(w, pos, face, p, create)?;
        if !self.in_plane(n, id, face) {
            return None;
        }
        let (x, y) = self.tiles.get(&n)?.pixel(p);
        Some((n, x, y))
    }
    /// A tile that is there already, in the same plane, the point on it.
    pub fn beside(&self, id: Id, px: i32, py: i32) -> Option<(Id, i32, i32)> {
        let (pos, face, p) = self.over_edge(id, px, py)?;
        let tile = &self.tiles[&id];
        self.tiles_at(pos).iter().find_map(|n| {
            let t = self.tiles.get(n)?;
            if t.custom || t.face != face || !t.same_plane(tile, face) {
                return None;
            }
            let (x, y) = (t.pixel_x(p), t.pixel_y(p));
            t.inside(x, y).then_some((*n, x, y))
        })
    }
    fn filled_across(&mut self, w: &dyn World, id: Id, px: i32, py: i32) -> bool {
        let Some((pos, face, p)) = self.over_edge(id, px, py) else { return false };
        let Some(n) = self.tile_at(w, pos, face, p, false) else { return false };
        self.in_plane(n, id, face) && self.tiles.get(&n).is_some_and(|t| t.filled(t.pixel_x(p), t.pixel_y(p)))
    }
    fn continues(&mut self, w: &dyn World, id: Id, px: i32, py: i32) -> bool {
        let Some((pos, face, p)) = self.over_edge(id, px, py) else { return false };
        let top = self.tiles[&id].o.y() - f64::from(pos[1]);
        if self.tile_at(w, pos, face, p, false).is_some() {
            return true;
        }
        let state = w.state(pos);
        if self.shapes.sways(w, state) {
            return false;
        }
        let l = p - V3::of(pos);
        self.shapes.outline(w, state, pos).iter().any(|b| {
            (b.max[1] - top).abs() < 1.0e-3 && [0, 2].iter().all(|&i| (b.min[i]..=b.max[i]).contains(&l.0[i]))
        })
    }
    pub(super) fn edge_direction(t: &CanvasTile, px: i32, py: i32) -> Option<Dir> {
        let d = if px < 0 {
            t.u * -1.0
        } else if px >= t.pw {
            t.u
        } else if py < 0 {
            t.v * -1.0
        } else if py >= t.ph {
            t.v
        } else {
            return None;
        };
        Some(Dir::of_axis(d))
    }
    fn can_drain(&self, w: &dyn World, id: Id, px: i32, py: i32) -> bool {
        let Some(t) = self.tiles.get(&id) else { return false };
        t.face == Dir::Up
            && self.s.walls_and_ceilings
            && Self::edge_direction(t, px, py)
                .is_some_and(|d| d.level() && t.exposed_mask & bit(d) != 0 && self.open_beyond(w, t, d))
    }
    fn drain(&mut self, w: &dyn World, id: Id, px: i32, py: i32, colour: i32) -> bool {
        let Some(t) = self.tiles.get(&id) else { return false };
        let Some(d) = Self::edge_direction(t, px, py) else { return false };
        let (x, y) = (clamp_pixel(px, t.pw), clamp_pixel(py, t.ph));
        let edge = t.pixel_center(x, y) + d.vec() * (0.5 / f64::from(t.res));
        let Some(side) = self.tile_at(w, t.pos, d, edge, true) else { return false };
        let Some(s) = self.tiles.get(&side) else { return false };
        let (column, res) = (clamp_pixel(s.pixel_x(edge), s.pw), s.res);
        if self.stage_life != 0 {
            return self.start_staged_run(w, side, column, colour, (id, x, y));
        }
        if let Some(run) = self.runs.iter_mut().find(|r| r.tile == side && r.column == column) {
            if run.source.is_some() {
                return false;
            }
            run.source = Some((id, x, y));
            run.remaining += (res / 4).max(2);
            return true;
        }
        self.pour_over(w, id, x, y, side, column, colour, 0)
    }

    // ---- painting ----

    /// The nearest pixel with room, on this tile or on through the puddle.
    fn room_across(&mut self, w: &dyn World, id: Id, start: usize) -> Option<(Id, i32, i32)> {
        let mut queue = vec![(id, start)];
        let mut head = 0;
        while head < queue.len() {
            let (at, i) = queue[head];
            head += 1;
            let Some((x, y)) = self.tiles.get(&at).map(|t| t.xy(i)) else { continue };
            for d in 0..4 {
                let (nx, ny) = neighbour(x, y, d);
                let (mut t, mut tx, mut ty) = (at, nx, ny);
                if !self.tiles.get(&at)?.inside(nx, ny) {
                    if let Some(over) = self.across(w, at, nx, ny, false) {
                        (t, tx, ty) = over;
                    } else {
                        let Some((o, ox, oy)) = self.across(w, at, nx, ny, true) else { continue };
                        let there = self.tiles.get(&o)?;
                        if !there.paintable(ox, oy) || there.filled(ox, oy) {
                            continue;
                        }
                        return Some((o, ox, oy));
                    }
                }
                let Some(there) = self.tiles.get(&t) else { continue };
                if !there.paintable(tx, ty) {
                    continue;
                }
                let j = there.cell(tx, ty);
                if queue.contains(&(t, j)) {
                    continue;
                }
                if there.tone[j] == EMPTY || !there.powder[j] && there.depth[j] < MAX_DEPTH {
                    return Some((t, tx, ty));
                }
                if !there.powder[j] && queue.len() < OVERFLOW_REACH {
                    queue.push((t, j));
                }
            }
        }
        None
    }

    pub fn paint_thin(&mut self, w: &dyn World, id: Id, px: i32, py: i32, ink: &Ink, thin: i32) {
        let Some(t) = self.tiles.get_mut(&id) else { return };
        if !t.inside(px, py) {
            return;
        }
        if let Some(twin) = t.twin
            && !t.propagating
        {
            t.propagating = true;
            let p = t.pixel_center(px, py);
            if let Some((x, y)) = self.tiles.get(&twin).map(|o| (o.pixel_x(p), o.pixel_y(p))) {
                self.paint_thin(w, twin, x, y, ink, thin);
            }
            if let Some(t) = self.tiles.get_mut(&id) {
                t.propagating = false;
            }
        }
        let Some(t) = self.tiles.get(&id) else { return };
        if !t.paintable(px, py) {
            return;
        }
        let i = t.cell(px, py);
        let full = t.tone[i] != EMPTY && !t.powder[i] && t.depth[i] >= MAX_DEPTH;
        if full
            && !t.custom
            && t.face == Dir::Up
            && let Some((there, x, y)) = self.room_across(w, id, i)
            && there != id
        {
            self.paint_thin(w, there, x, y, ink, thin);
            return;
        }
        if let Some(t) = self.tiles.get_mut(&id) {
            t.paint_here(px, py, ink, thin, &mut self.rng);
        }
    }
    pub fn paint(&mut self, w: &dyn World, id: Id, px: i32, py: i32, colour: i32) {
        let ink = self.ink(colour);
        self.paint_thin(w, id, px, py, &ink, 0);
    }
    pub fn paint_powder(&mut self, w: &dyn World, id: Id, px: i32, py: i32, ink: &Ink) {
        if !self.tiles.get(&id).is_some_and(|t| t.inside(px, py)) {
            return;
        }
        self.paint_thin(w, id, px, py, &Ink { pattern: true, ..*ink }, 0);
        let Some(t) = self.tiles.get_mut(&id) else { return };
        let i = t.cell(px, py);
        if t.tone[i] != EMPTY {
            t.powder[i] = true;
            t.depth[i] = 1;
            t.tone[i] = BASE;
            t.active = false;
        }
    }
    /// A pixel of a print, only where there is nothing yet.
    pub fn paint_print(&mut self, w: &dyn World, id: Id, px: i32, py: i32, ink: &Ink, powder: bool) {
        if !self.tiles.get(&id).is_some_and(|t| t.inside(px, py) && !t.filled(px, py)) {
            return;
        }
        if powder {
            self.paint_powder(w, id, px, py, ink);
        } else {
            self.paint_thin(w, id, px, py, ink, 1);
            if let Some(t) = self.tiles.get_mut(&id) {
                t.active = false;
            }
        }
    }
    /// Blood carried over from `born`, `life` of another pixel.
    pub fn carry_pixel(&mut self, w: &dyn World, id: Id, at: [i32; 2], ink: &Ink, from: [i32; 2], thin: i32) -> bool {
        let Some(t) = self.tiles.get(&id) else { return false };
        if !t.paintable(at[0], at[1]) {
            return false;
        }
        let i = t.cell(at[0], at[1]);
        let i = t.room_for(i).unwrap_or(i);
        let ((x, y), was, born, old_thin) = (t.xy(i), t.tone[i] != EMPTY, t.born[i], t.thin[i]);
        self.paint_thin(w, id, x, y, ink, thin);
        let Some(t) = self.tiles.get_mut(&id) else { return false };
        if t.tone[i] == EMPTY {
            return false;
        }
        if was {
            t.born[i] = born.max(from[0]);
            t.thin[i] = i32::from(old_thin).min(thin) as u8;
        } else {
            t.born[i] = from[0];
            t.life[i] = from[1];
        }
        true
    }

    fn goes_on(&mut self, w: &dyn World, id: Id, x: i32, y: i32, asked: &mut [Option<bool>; 9]) -> bool {
        let Some(t) = self.tiles.get(&id) else { return false };
        if t.custom || t.face != Dir::Up {
            return false;
        }
        let part = |v: i32, max: i32| if v < 0 { 0 } else if v >= max { 2 } else { 1 };
        let side = part(y, t.ph) * 3 + part(x, t.pw);
        if asked[side].is_none() {
            asked[side] = Some(self.continues(w, id, x, y));
        }
        asked[side] == Some(true)
    }

    /// `stamp`: `n` pixels about (px, py), growing on what is there; what fell beside the tile.
    /// `lean` is the way it splashed, along u and v.
    pub fn stamp(&mut self, w: &dyn World, id: Id, at: (i32, i32), n: i32, ink: &Ink, lean: (f64, f64)) -> (i32, Vec<(i32, i32)>) {
        let (px, py) = at;
        let now = self.now;
        let Some(t) = self.tiles.get_mut(&id) else { return (0, Vec::new()) };
        if t.face == Dir::Up && t.filled(px, py) {
            t.add_ripple(px, py, now, n);
            self.add_volume(w, id, at, n, ink);
            return (n, Vec::new());
        }
        if t.filled_neighbours(px, py) > 0 {
            t.add_ripple(px, py, now, n);
        }
        let t = &self.tiles[&id];
        let vertical = t.custom || t.face.level();
        let (pw, ph, res) = (t.pw, t.ph, t.res);
        let mut blob: HashSet<(i32, i32)> = (0..t.tone.len()).filter(|&i| t.tone[i] != EMPTY).map(|i| t.xy(i)).collect();
        if !t.custom && t.face == Dir::Up {
            for (rx, ry) in around(pw, ph) {
                let Some((n, x, y)) = self.beside(id, rx, ry) else { continue };
                let n = &self.tiles[&n];
                if n.res == res && n.count > 0 {
                    let (dx, dy) = (x - rx, y - ry);
                    blob.extend((0..n.tone.len()).filter(|&j| n.tone[j] != EMPTY).map(|j| {
                        let (x, y) = n.xy(j);
                        (x - dx, y - dy)
                    }));
                }
            }
        }
        let mut chosen = Vec::with_capacity(n as usize);
        if blob.insert(at) {
            chosen.push(at);
        }
        let r = (f64::from(n).sqrt() * 0.9).max(1.2);
        let (mut bu, mut bv) = lean;
        let mut bias = bu.hypot(bv);
        if bias > 1.0e-6 {
            bu /= bias;
            bv /= bias;
        }
        bias = bias.min(1.0);
        let mut near = Candidates::default();
        let mut asked = [None; 9];
        for _ in 0..n * 8 {
            if chosen.len() as i32 >= n {
                break;
            }
            let t = &self.tiles[&id];
            near.clear();
            for &(x, y) in &chosen {
                near.beside(t, x, y, &blob);
            }
            if near.cells.is_empty() {
                near.beside(t, px, py, &blob);
            }
            if near.cells.is_empty() {
                break;
            }
            let mut total = 0.0;
            let mut weights = Vec::with_capacity(near.cells.len());
            for &((x, y), touching) in &near.cells {
                let (dx, dy) = (f64::from(x - px), f64::from(y - py));
                let mut dist2 = dx * dx + dy * dy;
                if bias > 0.05 {
                    let along = dx * bu + dy * bv;
                    let across = (dist2 - along * along).max(0.0);
                    let stretched = along / (1.0 + 2.0 * bias);
                    dist2 = stretched * stretched + across;
                    if along < 0.0 {
                        dist2 *= 1.0 + bias;
                    }
                }
                let mut weight = f64::from(touching * touching) * (-dist2 / (r * r) * 0.8).exp();
                if vertical {
                    weight *= if dy > 0.0 { 1.8 } else if dy < 0.0 { 0.45 } else { 1.0 };
                }
                if !(0..pw).contains(&x) || !(0..ph).contains(&y) {
                    if !self.goes_on(w, id, x, y, &mut asked) {
                        weight *= 0.6;
                    }
                }
                total += weight;
                weights.push(weight);
            }
            if !self.tiles.contains_key(&id) {
                return (0, Vec::new());
            }
            let mut roll = self.rng.double() * total;
            let mut pick = 0;
            while pick < weights.len() - 1 {
                roll -= weights[pick];
                if roll <= 0.0 {
                    break;
                }
                pick += 1;
            }
            let cell = near.cells[pick].0;
            blob.insert(cell);
            chosen.push(cell);
        }
        let (inside, spill): (Vec<_>, Vec<_>) =
            chosen.into_iter().partition(|&(x, y)| (0..pw).contains(&x) && (0..ph).contains(&y));
        for &(x, y) in &inside {
            self.paint_thin(w, id, x, y, ink, 0);
        }
        if !inside.is_empty()
            && let Some(t) = self.tiles.get_mut(&id)
        {
            t.dirty = true;
            t.last_touched = now;
        }
        (inside.len() as i32, spill)
    }
    fn add_volume(&mut self, w: &dyn World, id: Id, (px, py): (i32, i32), units: i32, ink: &Ink) {
        for u in 0..units {
            let mut at = (px, py);
            if u > 0 {
                let d = self.rng.int(5);
                let to = if d == 4 { at } else { neighbour(px, py, d) };
                if self.tiles.get(&id).is_some_and(|t| t.filled(to.0, to.1)) {
                    at = to;
                }
            }
            self.paint_thin(w, id, at.0, at.1, ink, 0);
        }
    }
    /// `stampPowder`; what fell beside the tile.
    pub fn stamp_powder(&mut self, w: &dyn World, id: Id, (px, py): (i32, i32), n: i32, ink: &Ink) -> Vec<(i32, i32)> {
        let Some(t) = self.tiles.get(&id) else { return Vec::new() };
        let mut blob: HashSet<(i32, i32)> = (0..t.tone.len()).filter(|&i| t.tone[i] != EMPTY).map(|i| t.xy(i)).collect();
        let mut cells = Vec::new();
        if blob.insert((px, py)) {
            cells.push((px, py));
        }
        let r = (f64::from(n).sqrt() * 0.9).max(1.2);
        let mut near = Candidates::default();
        for _ in 0..n * 8 {
            if cells.len() as i32 >= n {
                break;
            }
            near.clear();
            for &(x, y) in &cells {
                near.beside(t, x, y, &blob);
            }
            if near.cells.is_empty() {
                near.beside(t, px, py, &blob);
            }
            let mut best = None;
            let mut most = -1.0;
            for &((x, y), touching) in &near.cells {
                let (dx, dy) = (f64::from(x - px), f64::from(y - py));
                let mut weight = (f64::from(touching * touching) + 0.2)
                    * (-(dx * dx + dy * dy) / (r * r) * 0.8).exp()
                    * (0.5 + self.rng.double());
                if !t.inside(x, y) {
                    weight *= 0.6;
                }
                if weight > most {
                    most = weight;
                    best = Some((x, y));
                }
            }
            let Some(cell) = best else { break };
            blob.insert(cell);
            cells.push(cell);
        }
        let (inside, spill): (Vec<_>, Vec<_>) = cells.into_iter().partition(|&(x, y)| t.inside(x, y));
        for (x, y) in inside {
            self.paint_powder(w, id, x, y, ink);
        }
        spill
    }

    // ---- puddles ----

    /// Deep pixels give to shallow ones beside them, and over the edge. False when it lies still.
    pub fn relax(&mut self, w: &dyn World, id: Id) -> bool {
        const STRIDES: [i32; 8] = [1, 3, 5, 7, 11, 13, 17, 19];
        let Some(t) = self.tiles.get(&id) else { return false };
        if t.custom || t.face != Dir::Up || t.count == 0 {
            return false;
        }
        let n = t.tone.len() as i32;
        let start = self.rng.int(n);
        let gcd = |mut a: i32, mut b: i32| {
            while b != 0 {
                (a, b) = (b, a % b);
            }
            a
        };
        let stride = (0..8).map(|_| STRIDES[self.rng.int(8) as usize]).find(|&s| gcd(s, n) == 1).unwrap_or(1);
        enum To {
            Cell(usize),
            Tile(Id, i32, i32),
            Edge(i32, i32),
        }
        let mut moved = vec![false; n as usize];
        let mut any = false;
        for k in 0..n {
            let i = ((start + k * stride) % n) as usize;
            let Some(t) = self.tiles.get(&id) else { return any };
            let d = i32::from(t.depth[i]);
            if d < 2 || moved[i] || t.powder[i] {
                continue;
            }
            let (x, y) = t.xy(i);
            let colour = t.rgb[i];
            let first = self.rng.int(4);
            let mut best = None;
            let mut lowest = i32::MAX;
            let gives = |nd: i32| if nd == 0 { d >= SPREAD_DEPTH } else { d - nd >= 2 };
            for q in 0..4 {
                let (nx, ny) = neighbour(x, y, (first + q) & 3);
                let Some(t) = self.tiles.get(&id) else { return any };
                if t.inside(nx, ny) {
                    let nd = t.depth_at(nx, ny);
                    if t.paintable(nx, ny) && gives(nd) && nd < lowest {
                        lowest = nd;
                        best = Some(To::Cell(t.cell(nx, ny)));
                    }
                    continue;
                }
                let over = self.across(w, id, nx, ny, d >= SPREAD_DEPTH);
                let over = over.filter(|&(o, x, y)| self.tiles.get(&o).is_some_and(|o| o.paintable(x, y)));
                if let Some((o, ox, oy)) = over {
                    let nd = self.tiles[&o].depth_at(ox, oy);
                    if gives(nd) && nd < lowest {
                        lowest = nd;
                        best = Some(To::Tile(o, ox, oy));
                    }
                } else if lowest > -1 && self.can_drain(w, id, nx, ny) {
                    lowest = -1;
                    best = Some(To::Edge(nx, ny));
                }
            }
            let ink = self.ink(colour);
            match best {
                None => continue,
                Some(To::Edge(ex, ey)) => {
                    if !self.drain(w, id, ex, ey, colour) {
                        continue;
                    }
                    self.take_from(id, i);
                }
                Some(To::Tile(o, ox, oy)) => {
                    self.take_from(id, i);
                    self.paint_thin(w, o, ox, oy, &ink, 0);
                    if let Some(o) = self.tiles.get_mut(&o) {
                        o.active = true;
                    }
                }
                Some(To::Cell(j)) => {
                    self.take_from(id, i);
                    let (x, y) = ((j as i32) % self.width(id), (j as i32) / self.width(id));
                    self.paint_thin(w, id, x, y, &ink, 0);
                    moved[j] = true;
                }
            }
            any = true;
        }
        any
    }
    fn width(&self, id: Id) -> i32 {
        self.tiles.get(&id).map_or(1, |t| t.pw)
    }
    fn take_from(&mut self, id: Id, i: usize) {
        if let Some(t) = self.tiles.get_mut(&id) {
            t.take_unit(i);
        }
    }

    pub fn under_water(&self, w: &dyn World, t: &CanvasTile, px: i32, py: i32) -> bool {
        let p = t.pixel_center(px, py) + t.n * 0.05;
        let pos = p.block();
        match w.fluid(pos) {
            Some(height) => p.y() < f64::from(pos[1]) + height,
            None => self.shapes.in_cauldron_water(w, p),
        }
    }
    /// What the water took: where it was, and its colour.
    pub fn wash_under_water(&mut self, w: &dyn World, id: Id) -> Vec<(V3, i32)> {
        let Some(t) = self.tiles.get(&id) else { return Vec::new() };
        let wet: Vec<usize> = (0..t.tone.len())
            .filter(|&i| {
                let (x, y) = t.xy(i);
                t.tone[i] != EMPTY && self.under_water(w, t, x, y)
            })
            .collect();
        let Some(t) = self.tiles.get_mut(&id) else { return Vec::new() };
        if !wet.is_empty() {
            t.dirty = true;
            t.active = true;
        }
        wet.into_iter()
            .map(|i| {
                t.depth[i] = 0;
                t.tone[i] = EMPTY;
                t.count -= 1;
                let (x, y) = t.xy(i);
                (t.pixel_center(x, y), t.rgb[i])
            })
            .collect()
    }

    // ---- the picture ----

    fn view(&mut self, w: &dyn World, id: Id) -> Option<View> {
        let t = self.tiles.get(&id)?;
        let now = self.now;
        let (pw, ph, res, face, custom) = (t.pw, t.ph, t.res, t.face, t.custom);
        let mut v = View::new(pw, ph);
        for i in (0..t.tone.len()).filter(|&i| t.tone[i] != EMPTY) {
            let (x, y) = t.xy(i);
            v.take(x, y, t, i, now);
        }
        if custom {
            return Some(v);
        }
        for (rx, ry) in around(pw, ph) {
            let span = |r: i32, size: i32| {
                if r < 0 {
                    -HALO..0
                } else if r >= size {
                    size..size + HALO
                } else {
                    0..size
                }
            };
            let (xs, ys) = (span(rx, pw), span(ry, ph));
            let near = self.beside(id, rx, ry).filter(|(n, ..)| self.tiles[n].res == res && self.tiles[n].face == face);
            if let Some((n, bx, by)) = near {
                let n = &self.tiles[&n];
                let (dx, dy) = (bx - rx, by - ry);
                for y in ys {
                    for x in xs.clone().filter(|x| n.filled(x + dx, y + dy)) {
                        v.take(x, y, n, n.cell(x + dx, y + dy), now);
                    }
                }
            } else {
                for y in ys.start.max(-1)..ys.end.min(ph + 1) {
                    for x in xs.start.max(-1)..xs.end.min(pw + 1) {
                        let c = v.at(x, y);
                        if !v.filled[c] && self.filled_across(w, id, x, y) {
                            v.filled[c] = true;
                            v.count += 1;
                        }
                    }
                }
            }
        }
        Some(v)
    }

    /// Draws the tile into its slot. True when what its neighbours see of it changed.
    pub fn refresh(&mut self, w: &dyn World, id: Id) -> bool {
        let Some(t) = self.tiles.get_mut(&id) else { return false };
        if t.slot < 0 {
            let Some(slot) = self.atlas.acquire() else { return false };
            t.slot = slot;
        }
        let Some(view) = self.view(w, id) else { return false };
        let Some(t) = self.tiles.get_mut(&id) else { return false };
        let (now, opacity) = (self.now, self.s.opacity as f32 / 100.0);
        let puddle = !t.custom && t.face == Dir::Up && view.count > 2;
        let class = if puddle { view.edge_classes() } else { Vec::new() };
        let distance = if puddle { view.edge_distances(&class) } else { Vec::new() };
        t.ripples.retain(|r| now - r[2] < RIPPLE_TICKS);
        let snow = w.info(t.state).snow;
        let mut glow = 0.0f32;
        let mut rgba = vec![0u8; t.tone.len() * 4];
        let byte = |v: f32| (v as i32).clamp(0, 255) as u8;
        for i in (0..t.tone.len()).filter(|&i| t.tone[i] != EMPTY) {
            let (x, y) = t.xy(i);
            let c = t.rgb[i];
            let channel = |shift: i32| (c >> shift & 0xff) as f32;
            let part = (now - t.born[i]) as f32 / t.span(i).max(1) as f32;
            if t.powder[i] {
                let mut alpha = opacity;
                if part > 0.6 {
                    alpha *= 1.0 - (part - 0.6) / 0.4;
                }
                rgba[i * 4..i * 4 + 4].copy_from_slice(&[
                    byte(channel(16)),
                    byte(channel(8)),
                    byte(channel(0)),
                    byte(alpha * 255.0),
                ]);
                continue;
            }
            let shade = view.smooth_age(x, y);
            let dry = ((shade - 0.35) / 0.35).clamp(0.0, 1.0);
            if c & GLOW_BIT != 0 {
                glow += 1.0 - dry;
            }
            let depth = view.smooth_depth(x, y).unwrap_or_else(|| f32::from(t.depth[i]));
            let deep = ((depth - 1.0) / 3.0).min(1.0);
            let at = view.at(x, y);
            let edge = if puddle { shading::pixels(distance[at]) } else { 0.0 };
            let mut f = match class.get(at) {
                Some(1) => 1.0 - 0.22 * (deep * (1.0 - 0.5 * dry)),
                Some(2) => 1.0 + 0.30 * (deep * (1.0 - 0.5 * dry)),
                Some(&c) if c != 3 => 1.0,
                _ => TONE_FACTOR[usize::from(t.tone[i])],
            };
            let mut rich = 1.0;
            if puddle {
                f *= shading::depth_tone(edge, deep, dry);
                rich = shading::depth_richness(edge, deep, dry);
            }
            f *= if snow {
                1.04
            } else if puddle {
                shading::ring_tone(edge, dry)
            } else {
                1.0 - 0.16 * dry
            };
            let mut ripple = 1.0;
            for r in &t.ripples {
                let age = now - r[2];
                let radius = f64::from(age) * 0.45 + 0.5;
                let reach = f64::from(r[4]) / 10.0;
                if radius > reach {
                    continue;
                }
                let part = age as f32 / RIPPLE_TICKS as f32;
                let away = f64::from((x - r[0]).pow(2) + (y - r[1]).pow(2)).sqrt();
                if (away - radius).abs() < 0.6 + f64::from(part) * 0.4 {
                    let k = (1.0 - part) * (r[3] as f32 / 1000.0) * (1.0 - 0.6 * radius / reach) as f32;
                    f = f.max(f + (TONE_FACTOR[usize::from(LIGHT)] - f) * 0.22 * k);
                    ripple = 1.0 - 0.1 * k;
                    break;
                }
            }
            let mut alpha = opacity * (0.62 + 0.38 * ((depth - 1.0) / 2.0).min(1.0));
            alpha *= 1.0 - 0.18 * f32::from(t.thin[i]);
            alpha *= ripple;
            if puddle {
                alpha *= shading::depth_alpha(edge, deep, dry);
                if !snow {
                    alpha *= shading::ring_alpha(edge, dry);
                }
            }
            if snow {
                alpha = opacity.min(alpha * 1.35);
            }
            if shade > 0.75 {
                alpha *= 1.0 - ((shade - 0.75) / 0.25).min(1.0);
            }
            rgba[i * 4..i * 4 + 4].copy_from_slice(&[
                byte(channel(16) * f),
                byte(channel(8) * f * rich),
                byte(channel(0) * f * rich),
                byte(alpha * 255.0),
            ]);
        }
        t.glow = if t.count == 0 { 0 } else { java_round(15.0 * (glow / t.count as f32).min(1.0)) };
        t.dirty = false;
        t.reshade = false;
        let seams = t.seam_signature();
        let changed = seams != t.seams;
        t.seams = seams;
        let (w, h) = t.image_size();
        self.effects.push(Effect::Upload { slot: t.slot, w, h, rgba: t.cut_out(rgba) });
        changed
    }
    pub(super) fn reshade_around(&mut self, id: Id) {
        let Some(t) = self.tiles.get(&id) else { return };
        if t.custom {
            return;
        }
        let (pos, face) = (t.pos, t.face);
        let (i, j) = ((face.axis() + 1) % 3, (face.axis() + 2) % 3);
        for (a, b) in [(-1, -1), (-1, 0), (-1, 1), (0, -1), (0, 1), (1, -1), (1, 0), (1, 1)] {
            let mut at = pos;
            at[i] += a;
            at[j] += b;
            for n in self.tiles_at(at).to_vec() {
                if let Some(n) = self.tiles.get_mut(&n)
                    && n.face == face
                    && !n.custom
                    && !n.is_empty()
                {
                    n.reshade = true;
                }
            }
        }
    }
    pub(super) fn touch_neighbours(&mut self, id: Id) {
        let Some(t) = self.tiles.get(&id) else { return };
        if t.custom || t.face != Dir::Up {
            return;
        }
        let pos = t.pos;
        for d in Dir::LEVEL {
            let key = super::tile::Key { pos: beside(pos, d), face: Dir::Up, part: 0 };
            if let Some(n) = self.by_key.get(&key)
                && let Some(n) = self.tiles.get_mut(n)
                && !n.is_empty()
            {
                n.dirty = true;
            }
        }
    }
}

/// A pixel in each of the eight fields about a tile.
fn around(pw: i32, ph: i32) -> impl Iterator<Item = (i32, i32)> {
    let at = |s: i32, size: i32| match s {
        -1 => -1,
        0 => size / 2,
        _ => size,
    };
    (-1..=1)
        .flat_map(|sy| (-1..=1).map(move |sx| (sx, sy)))
        .filter(|&s| s != (0, 0))
        .map(move |(sx, sy)| (at(sx, pw), at(sy, ph)))
}

/// The tile's pixels and those about it.
struct View {
    w: i32,
    h: i32,
    pw: i32,
    ph: i32,
    filled: Vec<bool>,
    depth: Vec<u8>,
    age: Vec<f32>,
    count: i32,
}

impl View {
    fn new(pw: i32, ph: i32) -> Self {
        let (w, h) = (pw + 2 * HALO, ph + 2 * HALO);
        let n = (w * h) as usize;
        Self { w, h, pw, ph, filled: vec![false; n], depth: vec![0; n], age: vec![-1.0; n], count: 0 }
    }
    fn at(&self, x: i32, y: i32) -> usize {
        ((y + HALO) * self.w + x + HALO) as usize
    }
    fn take(&mut self, x: i32, y: i32, t: &CanvasTile, i: usize, now: i32) {
        let c = self.at(x, y);
        self.filled[c] = true;
        self.count += 1;
        if !t.powder[i] {
            self.depth[c] = t.depth[i];
            self.age[c] = (now - t.born[i]) as f32 / t.span(i).max(1) as f32;
        }
    }
    /// 1 a rim, 2 beside a rim, 3 within, 4 a corner.
    fn edge_classes(&self) -> Vec<u8> {
        let w = self.w as usize;
        let mut class = vec![0u8; self.filled.len()];
        let m = HALO - 1;
        let cells = || (-m..self.ph + m).flat_map(move |y| (-m..self.pw + m).map(move |x| (x, y)));
        let sides = |c: usize| [c + 1, c - 1, c + w, c - w];
        for (x, y) in cells() {
            let c = self.at(x, y);
            if self.filled[c] {
                class[c] = match sides(c).iter().filter(|&&s| !self.filled[s]).count() {
                    0 => 3,
                    1 => 1,
                    _ => 4,
                };
            }
        }
        for (x, y) in cells() {
            let c = self.at(x, y);
            if class[c] == 3 && sides(c).iter().any(|&s| class[s] == 1 || class[s] == 4) {
                class[c] = 2;
            }
        }
        class
    }
    fn edge_distances(&self, class: &[u8]) -> Vec<i32> {
        let mut dist: Vec<i32> = (0..class.len())
            .map(|c| match class[c] {
                _ if !self.filled[c] => 0,
                1 | 4 => shading::STEP,
                _ => shading::UNSET,
            })
            .collect();
        shading::edge_distances(&mut dist, self.w as usize, self.h as usize);
        dist
    }
    fn smooth_depth(&self, x: i32, y: i32) -> Option<f32> {
        let (mut sum, mut weight) = (0.0, 0.0);
        for dy in -2..=2 {
            for dx in -2..=2 {
                let d = self.depth[self.at(x + dx, y + dy)];
                if d > 0 {
                    let w = 1.0 / (1 + dx * dx + dy * dy) as f32;
                    sum += f32::from(d) * w;
                    weight += w;
                }
            }
        }
        (weight > 0.0).then(|| sum / weight)
    }
    fn smooth_age(&self, x: i32, y: i32) -> f32 {
        let (mut sum, mut weight) = (0.0, 0.0);
        for dy in -1..=1 {
            for dx in -1..=1 {
                let a = self.age[self.at(x + dx, y + dy)];
                if a >= 0.0 {
                    let w = if dx == 0 && dy == 0 { 2.0 } else { 1.0 };
                    sum += a * w;
                    weight += w;
                }
            }
        }
        if weight == 0.0 { self.age[self.at(x, y)].max(0.0) } else { sum / weight }
    }
}
