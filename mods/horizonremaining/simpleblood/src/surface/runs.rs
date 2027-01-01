//! `RunSim.java`, and what `BloodSurfaces.java` lets run down walls, over edges and off lids.

use super::blocks::{Hit, World};
use super::geom::{Dir, beside, swing};
use super::sign::{self, Pose};
use super::tile::{CanvasTile, Id, Slope, Snap, clamp_pixel};
use super::{Droplet, Effect, Surfaces};
use crate::vec::{Rng, V3, v3};

const POUR_GATE: i32 = 32;
const BODY_TILES: usize = 6;
pub const MAX_FLOW_DEPTH: i32 = 5;
const STEP_REACH: f64 = 0.5 + 1.0e-3;
const DRIP_POOL: i32 = 24;
const DROP_CLEAR: f64 = 0.04;
const LIP_COOLDOWN: i32 = 12;
const MAX_SURFACE_SPEED: f64 = 1.5;
pub const TURN_DROPS: i32 = 4;
pub const TURN_TRICKLES: i32 = 2;

pub type Source = Option<(Id, i32, i32)>;

#[derive(Clone, Debug)]
pub struct Run {
    serial: u32,
    pub tile: Id,
    pub column: i32,
    row: i32,
    pub remaining: i32,
    volume: i32,
    colour: i32,
    interval: i32,
    next_tick: i32,
    pub source: Source,
    depth: i32,
    travelled: i32,
    water_row: i32,
    floor: Option<Hit>,
    /// On a lid that stands open: it runs along the slope, not down the column.
    free: bool,
    across: bool,
    x: f64,
    y: f64,
    dir_u: f64,
    dir_v: f64,
}

/// What a run still carries.
#[derive(Clone, Copy, Debug)]
pub struct Load {
    pub remaining: i32,
    pub volume: i32,
    pub colour: i32,
    pub depth: i32,
    pub source: Source,
}

impl Run {
    fn new(tile: Id, column: i32, row: i32, load: Load) -> Self {
        Self {
            serial: 0,
            tile,
            column,
            row,
            remaining: load.remaining,
            volume: load.volume,
            colour: load.colour,
            interval: 0,
            next_tick: 0,
            source: load.source,
            depth: load.depth,
            travelled: 0,
            water_row: -1,
            floor: None,
            free: false,
            across: false,
            x: 0.0,
            y: 0.0,
            dir_u: 0.0,
            dir_v: 0.0,
        }
    }
    fn load(&self) -> Load {
        Load {
            remaining: self.remaining,
            volume: self.volume,
            colour: self.colour,
            depth: self.depth,
            source: self.source,
        }
    }
}

/// `FallingShape`: a puddle whose block went, on its way down.
#[derive(Debug)]
pub struct Falling {
    pub pixels: Vec<Snap>,
    pub from: CanvasTile,
    pub land_tick: i32,
}

fn thin(crept: i32, res: i32) -> i32 {
    1 + (crept / (res / 2).max(1)).min(2)
}
/// A lip's own number among the cooldowns, below any column's.
fn lip_cell(pw: i32, x: i32, y: i32) -> i32 {
    -1 - (y * (pw + 2) + x + 1)
}

impl Surfaces {
    fn add_run(&mut self, mut run: Run) {
        let Some(res) = self.tiles.get(&run.tile).map(|t| t.res) else { return };
        self.serial += 1;
        run.serial = self.serial;
        run.interval = ((6 + self.rng.int(4)) * 8 / res).max(2);
        run.next_tick = self.now + run.interval;
        self.runs.push(run);
    }
    fn end(&mut self, run: &Run) {
        self.runs.retain(|r| r.serial != run.serial);
    }
    fn keep(&mut self, run: Run) {
        if let Some(r) = self.runs.iter_mut().find(|r| r.serial == run.serial) {
            *r = run;
        }
    }
    fn cooling(&self, tile: Id, cell: i32) -> bool {
        let Some(t) = self.tiles.get(&tile) else { return true };
        self.cooldown.get(&(t.key, cell)).is_some_and(|&until| until > self.now)
    }
    fn cool(&mut self, tile: Id, cell: i32, ticks: i32) {
        if let Some(t) = self.tiles.get(&tile) {
            self.cooldown.insert((t.key, cell), self.now + ticks);
        }
    }

    /// How much a puddle lets go over its edge; 0 when others drain it already.
    fn pour(&mut self, w: &dyn World, source: Id, px: i32, py: i32) -> i32 {
        let body = self.body(w, source, px, py, BODY_TILES);
        let mass = self.mass(&body).max(1);
        let holds = |id: Id| body.0.iter().any(|(t, _)| *t == id);
        let pouring = self.runs.iter().filter(|r| r.source.is_some_and(|s| holds(s.0))).count() as i32;
        let Some(t) = self.tiles.get(&source) else { return 0 };
        if pouring > 0 && mass < (POUR_GATE * t.pw * t.ph / 256).max(1) * (pouring + 1) {
            return 0;
        }
        (mass / 2).min(3 * t.res).max(2)
    }
    /// The run takes a unit from the puddle it comes from.
    fn drink(&mut self, w: &dyn World, run: &mut Run) -> bool {
        let Some((id, x, y)) = run.source else { return false };
        let lip = self.tiles.get(&id).map(|t| t.pixel_center(x, y));
        let drawn = lip.is_some_and(|lip| {
            let body = self.body(w, id, x, y, BODY_TILES);
            self.draw(&body, lip)
        });
        if !drawn {
            run.source = None;
            let res = self.tiles.get(&run.tile).map_or(16, |t| t.res);
            run.remaining = run.remaining.min((res / 4).max(1));
            return false;
        }
        if run.travelled & 1 == 1 {
            run.volume += 1;
        }
        true
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn pour_over(&mut self, w: &dyn World, id: Id, px: i32, py: i32, side: Id, column: i32, colour: i32, depth: i32) -> bool {
        if self.cooling(side, column) {
            return false;
        }
        let budget = self.pour(w, id, px, py);
        if budget == 0 {
            self.cool(side, column, 20);
            return false;
        }
        let load = Load { remaining: budget, volume: 1, colour, depth, source: Some((id, px, py)) };
        self.start_run(w, side, column, 0, load)
    }
    pub(super) fn start_run(&mut self, w: &dyn World, side: Id, column: i32, row: i32, load: Load) -> bool {
        let Some(t) = self.tiles.get(&side) else { return false };
        if load.depth > MAX_FLOW_DEPTH || load.remaining <= 0 || row >= t.ph || self.cooling(side, column) {
            return false;
        }
        self.cool(side, column, 80);
        let ink = self.ink(load.colour);
        self.paint_thin(w, side, column, row, &ink, 1);
        if load.remaining > 1 {
            let mut run = Run::new(side, column, row + 1, Load { remaining: load.remaining - 1, ..load });
            run.floor = self.floor_ahead(w, side, column, row);
            self.add_run(run);
        }
        true
    }

    // ---- the settings' scene ----

    /// `PreviewScene.startRun`
    pub(super) fn start_staged_run(&mut self, w: &dyn World, side: Id, column: i32, colour: i32, source: (Id, i32, i32)) -> bool {
        let Some(ph) = self.tiles.get(&side).map(|t| t.ph) else { return false };
        if let Some(run) = self.runs.iter_mut().find(|r| r.tile == side && r.column == column) {
            if run.source.is_some() {
                return false;
            }
            run.source = Some(source);
            run.remaining = (run.remaining + 4).min(ph);
            return true;
        }
        if self.runs.len() > 40 {
            return false;
        }
        let budget = self.pour(w, source.0, source.1, source.2);
        if budget == 0 {
            return false;
        }
        let load = Load { remaining: budget, volume: 1, colour, depth: 0, source: Some(source) };
        self.add_run(Run::new(side, column, 0, load));
        let ink = self.ink(colour);
        self.paint_thin(w, side, column, 0, &ink, 1);
        true
    }
    /// `PreviewScene.advanceRuns`; what comes off a wall's bottom: its tile, column, colour and pixels.
    pub(super) fn advance_staged_runs(&mut self, w: &dyn World) -> Vec<(Id, i32, i32, i32)> {
        let mut off = Vec::new();
        let serials: Vec<u32> = self.runs.iter().map(|r| r.serial).collect();
        for serial in serials {
            let Some(mut run) = self.runs.iter().find(|r| r.serial == serial).cloned() else { continue };
            if self.now < run.next_tick {
                continue;
            }
            run.next_tick = self.now + run.interval;
            run.remaining -= 1;
            let Some((ph, res)) = self.tiles.get(&run.tile).map(|t| (t.ph, t.res)).filter(|_| run.remaining >= 0) else {
                self.end(&run);
                continue;
            };
            self.drink(w, &mut run);
            run.travelled += 1;
            run.row += 1;
            if run.row < ph {
                let ink = self.ink(run.colour);
                self.paint_thin(w, run.tile, run.column, run.row, &ink, thin(run.row, res));
                self.keep(run);
            } else {
                off.push((run.tile, run.column, run.colour, run.volume));
                self.end(&run);
            }
        }
        off
    }

    fn floor_ahead(&self, w: &dyn World, wall: Id, column: i32, row: i32) -> Option<Hit> {
        let t = self.tiles.get(&wall)?;
        if t.custom || !t.face.level() {
            return None;
        }
        let start = t.pixel_center(column, row) + t.face.vec() * 0.02 + v3(0.0, 0.5 / f64::from(t.res), 0.0);
        let bottom = t.bounds().min[1];
        let hit = self.shapes.trace(w, start, v3(start.x(), bottom + 0.005, start.z()))?;
        let ground = hit.face == Dir::Up && hit.point.y() >= bottom + 0.02;
        (ground && !self.shapes.cross_model(w, w.state(hit.pos))).then_some(hit)
    }

    pub(super) fn advance_runs(&mut self, w: &dyn World) {
        let serials: Vec<u32> = self.runs.iter().map(|r| r.serial).collect();
        for serial in serials {
            let Some(mut run) = self.runs.iter().find(|r| r.serial == serial).cloned() else { continue };
            if self.now < run.next_tick {
                continue;
            }
            if !self.tiles.contains_key(&run.tile) || run.remaining <= 0 {
                self.end(&run);
                continue;
            }
            let fed = self.drink(w, &mut run);
            self.keep(run.clone());
            self.step(w, run, fed);
        }
        if self.now & 255 == 0 {
            let now = self.now;
            self.cooldown.retain(|_, until| *until >= now);
        }
    }
    fn step(&mut self, w: &dyn World, mut run: Run, fed: bool) {
        if run.across {
            return self.step_across(w, run, fed);
        }
        let Some(t) = self.tiles.get(&run.tile) else { return self.end(&run) };
        if run.free || t.slope.is_some_and(Slope::turned) {
            return self.step_turned(w, run, fed);
        }
        let (ph, res, half) = (t.ph, t.res, 0.5 / f64::from(t.res));
        let at = t.pixel_center(run.column, run.row);
        if run.water_row >= 0 && run.row > run.water_row {
            let at = t.pixel_center(run.column, run.water_row.min(ph - 1));
            let out = t.face.vec() * 0.1;
            self.end(&run);
            self.fog(at + v3(out.x(), -0.05, out.z()), run.colour);
            return;
        }
        if let Some(ground) = run.floor
            && run.row < ph
            && at.y() - half < ground.point.y() - 1.0e-4
        {
            self.end(&run);
            let Some(floor) = self.tile_at(w, ground.pos, Dir::Up, ground.point, true) else { return };
            let level = self.tiles.get(&floor).is_some_and(|f| (f.o.y() - ground.point.y()).abs() < 0.05);
            if level && run.depth < MAX_FLOW_DEPTH && !self.across_step(w, run.tile, floor, ground.point, run.load()) {
                self.stamp_at(w, floor, ground.point, run.colour, run.volume.max(1), run.depth + 1, None);
            }
            return;
        }
        if run.row < ph && !t.paintable(run.column, run.row) {
            let n = t.n;
            self.end(&run);
            if self.lid_run_on(w, run.tile, at, run.load()) {
                return;
            }
            let from = at + v3(n.x() * 0.03, half + 0.02, n.z() * 0.03);
            let ledge = self.shapes.trace(w, from, from.plus(0.0, -0.12, 0.0));
            if let Some(ledge) = ledge.filter(|l| l.face == Dir::Up && run.depth < MAX_FLOW_DEPTH)
                && let Some(top) = self.tile_at(w, ledge.pos, Dir::Up, ledge.point, true)
            {
                self.stamp_at(w, top, ledge.point, run.colour, run.volume.max(1), run.depth + 1, None);
            }
            return;
        }
        if run.row < ph && self.under_water(w, t, run.column, run.row) {
            let out = t.n * 0.1;
            self.end(&run);
            self.fog(at + v3(out.x(), 0.0, out.z()), run.colour);
            return;
        }
        if run.row < ph {
            let ink = self.ink(run.colour);
            self.paint_thin(w, run.tile, run.column, run.row, &ink, thin(run.travelled, res));
            run.row += 1;
            self.crept(run, fed);
        } else {
            self.end(&run);
            self.flow_off_wall_bottom(w, run.tile, run.column, run.load(), &mut false);
        }
    }
    /// True while the run goes on.
    fn crept(&mut self, mut run: Run, fed: bool) -> bool {
        let Some(res) = self.tiles.get(&run.tile).map(|t| t.res) else {
            self.end(&run);
            return false;
        };
        run.travelled += 1;
        if !fed {
            run.remaining -= 1;
        }
        run.next_tick = self.now + run.interval;
        if run.remaining <= 0 && run.volume > 1 {
            run.volume -= 1;
            run.remaining = (res / 4).max(1);
        }
        if run.remaining <= 0 {
            self.end(&run);
            return false;
        }
        self.keep(run);
        true
    }

    /// Over a stair or other narrow step, to run down its front too.
    fn across_step(&mut self, w: &dyn World, wall: Id, floor: Id, at: V3, load: Load) -> bool {
        let (Some(wall), Some(t)) = (self.tiles.get(&wall), self.tiles.get(&floor)) else { return false };
        if t.custom || !t.faces_up() || load.remaining <= 0 || load.depth + 1 > MAX_FLOW_DEPTH {
            return false;
        }
        let away = Dir::of_axis(wall.n);
        if !away.level() {
            return false;
        }
        let (du, dv) = (away.vec().dot(t.u), away.vec().dot(t.v));
        let (a, b) = ((at - t.o).dot(t.u), (at - t.o).dot(t.v));
        let reach = if du > 0.5 {
            t.w - a
        } else if du < -0.5 {
            a
        } else if dv > 0.5 {
            t.h - b
        } else if dv < -0.5 {
            b
        } else {
            f64::MAX
        };
        if reach > STEP_REACH || !self.open_beyond(w, t, away) {
            return false;
        }
        let (x, y) = t.pixel(at);
        let along = |d: f64| if d.abs() > 0.5 { d.signum() } else { 0.0 };
        let mut run = Run::new(floor, 0, 0, Load { depth: load.depth + 1, ..load });
        run.across = true;
        (run.dir_u, run.dir_v) = (along(du), along(dv));
        run.x = f64::from(x) + 0.5 + run.dir_u;
        run.y = f64::from(y) + 0.5 + run.dir_v;
        let ink = self.ink(load.colour);
        self.paint_thin(w, floor, x, y, &ink, 1);
        self.add_run(run);
        true
    }
    fn step_across(&mut self, w: &dyn World, mut run: Run, fed: bool) {
        let Some(t) = self.tiles.get(&run.tile) else { return self.end(&run) };
        let (px, py) = (run.x.floor() as i32, run.y.floor() as i32);
        let ink = self.ink(run.colour);
        if !t.inside(px, py) {
            let (ex, ey) = (clamp_pixel(px, t.pw), clamp_pixel(py, t.ph));
            let s = t.u * run.dir_u + t.v * run.dir_v;
            let s = v3(s.x(), 0.0, s.z());
            let edge = t.pixel_center(ex, ey) + s * (0.5 / f64::from(t.res));
            let pos = t.pos;
            self.end(&run);
            if self.s.walls_and_ceilings
                && let Some(side) = self.tile_at(w, pos, Dir::of_axis(s), edge, true)
            {
                let column = self.tiles.get(&side).map_or(0, |s| s.pixel(edge).0);
                if self.start_run(w, side, column, 0, Load { remaining: run.remaining.max(1), ..run.load() }) {
                    return;
                }
            }
            self.let_go(w, run.tile, edge.plus(0.0, -0.02, 0.0), run.colour, run.volume.max(1), f64::NAN);
            return;
        }
        if !t.paintable(px, py) {
            let bx = clamp_pixel((run.x - run.dir_u).floor() as i32, t.pw);
            let by = clamp_pixel((run.y - run.dir_v).floor() as i32, t.ph);
            self.end(&run);
            for _ in 0..run.volume.max(1) {
                self.paint_thin(w, run.tile, bx, by, &ink, 0);
            }
            return;
        }
        let res = t.res;
        self.paint_thin(w, run.tile, px, py, &ink, thin(run.travelled, res));
        run.x += run.dir_u;
        run.y += run.dir_v;
        let id = run.tile;
        // the last step takes one off the volume first, as `crept` does
        let volume = if !fed && run.remaining <= 1 && run.volume > 1 { run.volume - 1 } else { run.volume };
        if !self.crept(run, fed) {
            for _ in 0..volume.max(1) - 1 {
                self.paint_thin(w, id, px, py, &ink, 0);
            }
        }
    }
    fn step_turned(&mut self, w: &dyn World, mut run: Run, fed: bool) {
        let id = run.tile;
        let slope = self.tiles.get(&id).and_then(|t| t.slope).or_else(|| self.slope_now(w, id));
        let (Some(slope), Some(t)) = (slope, self.tiles.get(&id)) else { return self.end(&run) };
        if !run.free {
            run.free = true;
            run.x = f64::from(run.column) + 0.5;
            run.y = f64::from(run.row) + 0.5;
        }
        let (px, py) = (run.x.floor() as i32, run.y.floor() as i32);
        let carried = run.volume.max(1);
        let ink = self.ink(run.colour);
        if slope.drips() {
            let at = t.pixel_center(clamp_pixel(px, t.pw), clamp_pixel(py, t.ph));
            self.end(&run);
            return self.drop_from(w, id, at, run.colour, carried);
        }
        if !slope.slides() {
            let on = t.paintable(px, py);
            self.end(&run);
            for _ in 0..if on { carried } else { 0 } {
                self.paint_thin(w, id, px, py, &ink, 0);
            }
            return;
        }
        let at = t.pixel_center(px, py);
        if !t.inside(px, py) {
            let (custom, below) = (t.custom, py >= t.ph && (0..t.pw).contains(&px));
            self.end(&run);
            if !slope.turned() && below {
                return self.flow_off_wall_bottom(w, id, px, run.load(), &mut false);
            }
            let on = if custom { self.round_lid_edge(w, &run) } else { self.onto_next_block(w, &run, px, py) };
            if !on {
                self.drop_from(w, id, at, run.colour, carried);
            }
            return;
        }
        if !t.paintable(px, py) {
            self.end(&run);
            if slope.turned() || !self.lid_run_on(w, id, at, run.load()) {
                self.drop_from(w, id, at, run.colour, carried);
            }
            return;
        }
        let res = t.res;
        self.paint_thin(w, id, px, py, &ink, thin(run.travelled, res));
        run.x += slope.step_u();
        run.y += slope.step_v();
        self.crept(run, fed);
    }
    fn onto_next_block(&mut self, w: &dyn World, run: &Run, px: i32, py: i32) -> bool {
        let Some((next, x, y)) = self.across(w, run.tile, px, py, true) else { return false };
        let Some(t) = self.tiles.get(&next).filter(|t| t.paintable(x, y)) else { return false };
        let cell = lip_cell(t.pw, x, y);
        let to = (f64::from(x) + run.x - run.x.floor(), f64::from(y) + run.y - run.y.floor());
        self.start_free_run(w, next, to, run.load(), cell)
    }
    /// From one face of an open lid round its edge to the next.
    fn round_lid_edge(&mut self, w: &dyn World, run: &Run) -> bool {
        let Some(t) = self.tiles.get(&run.tile) else { return false };
        let (Some(sway), Some(slope)) = (t.sway, t.slope) else { return false };
        let edge = t.at(
            run.x.clamp(0.0, f64::from(t.pw)) / f64::from(t.pw) * t.w,
            run.y.clamp(0.0, f64::from(t.ph)) / f64::from(t.ph) * t.h,
        );
        let goes = t.u * slope.step_u() + t.v * slope.step_v();
        let eps = 0.5 / f64::from(t.res);
        let (pos, state) = (t.pos, t.state);
        for other in self.sign_tiles(w, pos, state) {
            let Some(o) = self.tiles.get(&other) else { continue };
            if other == run.tile || o.sway.map(|s| s.0) != Some(sway.0) || o.n.dot(goes) < 0.3 {
                continue;
            }
            let (a, b) = ((edge - o.o).dot(o.u), (edge - o.o).dot(o.v));
            let on = (-eps..=o.w + eps).contains(&a) && (-eps..=o.h + eps).contains(&b);
            if o.off(edge).abs() > 1.0e-3 || !on {
                continue;
            }
            let x = (a / o.w * f64::from(o.pw)).min(f64::from(o.pw) - 0.5).max(0.5);
            let y = (b / o.h * f64::from(o.ph)).min(f64::from(o.ph) - 0.5).max(0.5);
            if !o.paintable(x as i32, y as i32) {
                continue;
            }
            let cell = lip_cell(o.pw, x as i32, y as i32);
            self.slope_now(w, other);
            let load = Load { remaining: run.remaining.max(1), ..run.load() };
            if self.start_free_run(w, other, (x, y), load, cell) {
                return true;
            }
        }
        false
    }
    /// From a shut lid on to the box under it.
    fn lid_run_on(&mut self, w: &dyn World, wall: Id, at: V3, load: Load) -> bool {
        let Some(t) = self.tiles.get(&wall) else { return false };
        if t.sway.is_none() || load.remaining <= 0 || !self.shapes.lidded(w, t.state) {
            return false;
        }
        if sign::pose(w, t.pos, 1.0) != Pose::default() {
            return false;
        }
        let (pos, state, facing, o, n) = (t.pos, t.state, Dir::of_axis(t.n), t.o, t.n);
        for id in self.sign_tiles(w, pos, state) {
            let Some(t) = self.tiles.get(&id) else { continue };
            if id == wall || t.sway.is_some() || Dir::of_axis(t.n) != facing || (t.o - o).dot(n).abs() > 1.0e-3 {
                continue;
            }
            let (a, b) = ((at - t.o).dot(t.u), (at - t.o).dot(t.v));
            let (column, row) = t.pixel(at);
            if !(0.0..=t.w).contains(&a) || !(0.0..=t.h).contains(&b) || !t.paintable(column, row) {
                continue;
            }
            return self.start_run(w, id, column, row, load);
        }
        false
    }

    pub(super) fn flow_off_wall_bottom(&mut self, w: &dyn World, wall: Id, column: i32, load: Load, dropped: &mut bool) {
        let Some(t) = self.tiles.get(&wall) else { return };
        let (face, pos, res, custom) = (t.face, t.pos, f64::from(t.res), t.custom);
        let out = face.vec();
        let mut bottom = t.pixel_center(column, t.ph - 1).plus(0.0, -0.5 / res, 0.0);
        let (colour, volume, depth) = (load.colour, load.volume.max(1), load.depth);
        if self.lid_run_on(w, wall, bottom.plus(0.0, -0.5 / res, 0.0), load) {
            return;
        }
        let near = |s: &Self, id: Id| s.tiles.get(&id).is_some_and(|f| (f.o.y() - bottom.y()).abs() < 0.05);
        if custom {
            let floor = self.tile_at(w, beside(pos, Dir::Down), Dir::Up, bottom, true);
            if let Some(floor) = floor.filter(|&f| near(self, f) && depth < MAX_FLOW_DEPTH) {
                self.stamp_at(w, floor, bottom, colour, volume, depth + 1, None);
            } else if !*dropped {
                *dropped = true;
                self.let_go(w, wall, bottom.plus(0.0, -0.05, 0.0), colour, volume, f64::NAN);
            }
            return;
        }
        let Some(t) = self.tiles.get(&wall) else { return };
        let (boundary, quad) = (t.plane_at_boundary(), t.is_quad());
        let (low_edge, plane) = (t.edge_at_boundary(Dir::Down), t.plane_coord(face));
        let in_front = if boundary { beside(pos, face) } else { pos };
        let into_water = bottom + v3(out.x() * 0.1, -0.05, out.z() * 0.1);
        if w.fluid(in_front).is_some() {
            return self.fog(into_water, colour);
        }
        let water = beside(in_front, Dir::Down);
        let water_below = w.fluid(water);
        let foot = bottom + out * 0.04;
        let ground = self.shapes.trace(w, foot.plus(0.0, 0.06, 0.0), foot.plus(0.0, -0.08, 0.0));
        if let Some(ground) = ground.filter(|g| g.face == Dir::Up && (g.point.y() - bottom.y()).abs() < 0.05) {
            let floor = self.tile_at(w, ground.pos, Dir::Up, ground.point, true);
            if let Some(floor) = floor.filter(|&f| near(self, f)) {
                if depth < MAX_FLOW_DEPTH && !self.across_step(w, wall, floor, ground.point, load) {
                    self.stamp_at(w, floor, ground.point, colour, volume, depth + 1, None);
                }
                return;
            }
        }
        let probe = bottom.plus(0.0, -0.02, 0.0);
        let flush = |s: &Self, id: Id| s.tiles.get(&id).is_some_and(|l| (l.plane_coord(face) - plane).abs() < 1.0e-3);
        if load.remaining > 0 && quad && !low_edge {
            let lower = self.tile_at(w, pos, face, probe, true).filter(|&l| l != wall && flush(self, l));
            if let Some(lower) = lower {
                let l = &self.tiles[&lower];
                let (col, row) = (l.pixel_x(probe), l.pixel_y(probe));
                if l.inside(col, row) && self.start_run(w, lower, col, row, load) {
                    return;
                }
            }
        }
        if load.remaining > 0 || water_below.is_some() {
            let below = beside(pos, Dir::Down);
            if (!boundary || self.shapes.exposed(w, below, face))
                && let Some(lower) = self.tile_at(w, below, face, probe, true)
                && flush(self, lower)
            {
                let l = &self.tiles[&lower];
                let col = l.pixel(probe).0;
                let mut budget = load.remaining;
                let mut water_row = -1;
                if let Some(height) = water_below {
                    let surface = f64::from(water[1]) + height;
                    water_row = ((l.o.y() - surface) * f64::from(l.res)).floor() as i32;
                    if water_row < 0 {
                        return self.fog(into_water, colour);
                    }
                    budget = budget.max(water_row + 2);
                }
                if self.start_run(w, lower, col, 0, Load { remaining: budget, ..load }) {
                    if water_row >= 0 {
                        for r in self.runs.iter_mut().filter(|r| r.tile == lower && r.column == col) {
                            r.water_row = water_row;
                        }
                    }
                    return;
                }
            }
            if water_below.is_some() {
                return self.fog(into_water, colour);
            }
        }
        if (!low_edge || self.shapes.exposed(w, pos, Dir::Down))
            && let Some(under) = self.tile_at(w, pos, Dir::Down, bottom, true)
            && near(self, under)
        {
            let step = 1.0 / f64::from(self.tiles[&under].res);
            for i in 0..2 {
                let p = bottom - out * (step * (f64::from(i) + 0.5));
                let Some((x, y)) = self.tiles.get(&under).map(|u| u.pixel(p)) else { break };
                self.paint(w, under, x, y, colour);
            }
            bottom = bottom - out * step;
        }
        if !*dropped {
            *dropped = true;
            self.let_go(w, wall, bottom.plus(0.0, -0.05, 0.0), colour, volume, f64::NAN);
        }
    }

    // ---- lids ----

    /// Blood on a lid that opens drips off it or runs along it.
    pub(super) fn tilt(&mut self, w: &dyn World, id: Id) {
        let slope = self.slope_now(w, id);
        let now = self.now;
        let Some(t) = self.tiles.get_mut(&id) else { return };
        let turned = slope.is_some_and(Slope::turned);
        if turned && !t.turning {
            t.turn_drips = TURN_DROPS;
            t.turn_pours = TURN_TRICKLES;
        }
        t.turning = turned;
        let Some(slope) = slope.filter(|_| turned && !t.is_empty()) else { return };
        if slope.drips() {
            if t.turn_drips <= 0 || self.rng.int(DRIP_POOL) >= t.count {
                return;
            }
            let Some((x, y, colour)) = t.release_lowest(slope, now, &mut self.rng) else { return };
            let at = t.pixel_center(x, y);
            t.turn_drips -= 1;
            let last = t.turn_drips == 0;
            self.drop_from(w, id, at, colour, 1);
            if last && let Some(t) = self.tiles.get_mut(&id) {
                t.settle_excess(now);
            }
        } else if slope.slides()
            && self.s.walls_and_ceilings
            && t.turn_pours > 0
            && let Some((x, y)) = t.downhill_rim(slope, now, &mut self.rng)
            && self.spill(w, id, slope, x, y)
            && let Some(t) = self.tiles.get_mut(&id)
        {
            t.turn_pours -= 1;
        }
    }
    fn spill(&mut self, w: &dyn World, id: Id, slope: Slope, x: i32, y: i32) -> bool {
        let to = (f64::from(x) + 0.5 + slope.step_u(), f64::from(y) + 0.5 + slope.step_v());
        let Some(t) = self.tiles.get(&id) else { return false };
        let (cell, colour) = (lip_cell(t.pw, to.0.floor() as i32, to.1.floor() as i32), t.colour_at(x, y));
        if self.cooling(id, cell) {
            return false;
        }
        let body = self.body(w, id, x, y, BODY_TILES);
        if self.excess(&body) <= 0 {
            return false;
        }
        let budget = self.pour(w, id, x, y);
        if budget == 0 {
            self.cool(id, cell, 20);
            return false;
        }
        let load = Load { remaining: budget, volume: 1, colour, depth: 0, source: Some((id, x, y)) };
        self.start_free_run(w, id, to, load, cell)
    }
    fn start_free_run(&mut self, w: &dyn World, id: Id, (mut x, mut y): (f64, f64), mut load: Load, cell: i32) -> bool {
        if load.depth > MAX_FLOW_DEPTH || load.remaining <= 0 || self.cooling(id, cell) {
            return false;
        }
        self.cool(id, cell, LIP_COOLDOWN);
        let (px, py) = (x.floor() as i32, y.floor() as i32);
        let slope = self.tiles.get(&id).and_then(|t| t.slope).or_else(|| self.slope_now(w, id));
        if self.tiles.get(&id).is_some_and(|t| t.paintable(px, py)) {
            let ink = self.ink(load.colour);
            self.paint_thin(w, id, px, py, &ink, 1);
            if let Some(slope) = slope {
                x += slope.step_u();
                y += slope.step_v();
            }
            load.remaining -= 1;
            if load.remaining <= 0 {
                return true;
            }
        }
        let mut run = Run::new(id, px, py, load);
        run.free = true;
        (run.x, run.y) = (x, y);
        self.add_run(run);
        true
    }
    pub(super) fn slope_now(&mut self, w: &dyn World, id: Id) -> Option<Slope> {
        let t = self.tiles.get(&id)?;
        let (_, axis) = t.sway?;
        if !self.shapes.lidded(w, t.state) {
            return None;
        }
        let angle = sign::pose(w, t.pos, 1.0).angle;
        let turned = |v: V3| if angle == 0.0 { v } else { swing(v, axis, angle) };
        let slope =
            Slope::new(turned(t.u).y(), turned(t.v).y(), turned(t.n).y(), [t.u.y(), t.v.y(), t.n.y()]);
        self.tiles.get_mut(&id)?.slope = Some(slope);
        Some(slope)
    }
    /// Where a point of the tile is now, or was a tick ago.
    fn posed(&self, w: &dyn World, t: &CanvasTile, rest: V3, before: bool) -> V3 {
        let Some((pivot, axis)) = t.sway.filter(|_| self.shapes.lidded(w, t.state)) else { return rest };
        let pose = sign::pose(w, t.pos, if before { 0.0 } else { 1.0 });
        let at = if pose.angle == 0.0 { rest } else { pivot + swing(rest - pivot, axis, pose.angle) };
        at + axis * pose.slide
    }
    pub(super) fn let_go(&mut self, w: &dyn World, id: Id, rest: V3, colour: i32, carried: i32, floor: f64) {
        let Some(t) = self.tiles.get(&id) else { return };
        let at = self.posed(w, t, rest, false);
        let pos = at.block();
        let local = at - V3::of(pos);
        if self.shapes.collision(w, w.state(pos), pos).iter().any(|b| b.contains(local)) {
            return;
        }
        let v = at - self.posed(w, t, rest, true);
        let speed = v.length();
        let moving = (1.0e-4..=MAX_SURFACE_SPEED).contains(&speed);
        self.effects.push(Effect::Droplet(Droplet {
            at,
            colour,
            carried,
            floor,
            life_share: 0.0,
            velocity: moving.then(|| v.plus(0.0, -0.02, 0.0)),
            vanishes: false,
        }));
    }
    pub(super) fn drop_from(&mut self, w: &dyn World, id: Id, rest: V3, colour: i32, volume: i32) {
        let Some(n) = self.tiles.get(&id).map(|t| t.n) else { return };
        self.let_go(w, id, rest + n * DROP_CLEAR, colour, volume.max(1), f64::NAN);
    }
    pub(super) fn drip_from_ceiling(&mut self, w: &dyn World, id: Id) {
        let Some(t) = self.tiles.get_mut(&id) else { return };
        if t.face != Dir::Down || t.is_empty() || self.rng.double() > (f64::from(t.count) / 100.0).min(0.5) {
            return;
        }
        if t.slope.is_some_and(Slope::turned) {
            return;
        }
        let Some((x, y, colour)) = t.release_unit(&mut self.rng) else { return };
        let at = t.pixel_center(x, y).plus(0.0, -0.03, 0.0);
        self.let_go(w, id, at, colour, 1, f64::NAN);
    }
}
