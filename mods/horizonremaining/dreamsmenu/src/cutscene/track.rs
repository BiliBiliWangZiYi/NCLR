// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The arrival's shots, planned round what is in the way.
use super::{
    cine::{self, Pose, V3, drift, forward, progress, right, sine, smooth, wrap},
    terrain::Terrain,
};
use crate::mth::lerp;

/// How the player came into the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// For the first time.
    New,
    Again,
    /// To someone's server.
    Server,
}

type Shot = Box<dyn Fn(f32) -> Pose + Send>;

struct Segment {
    start: f32,
    end: f32,
    shot: Shot,
    shake: f32,
}

pub struct Track {
    pub facing: f32,
    /// When the player starts to be built, and when they are there.
    pub forming: f32,
    pub impact: f32,
    head_speed: f32,
    segments: Vec<Segment>,
}

impl Track {
    pub fn plan(terrain: &dyn Terrain, anchor: V3, yaw: f32, open_sky: bool, kind: Kind) -> Self {
        let planner = Planner { terrain, anchor, eye: anchor.up(1.62), chest: anchor.up(1.0) };
        let (forming, length, head_speed) = match kind {
            Kind::New => (7.9, 5.0, 1.0),
            Kind::Again => (2.8, 4.4, 1.3),
            Kind::Server => (2.2, 4.0, 1.5),
        };
        // A place without a view of the sky has nothing for the flight over the land.
        let grand = kind == Kind::New && open_sky;
        let facing = if kind == Kind::New { planner.facing(yaw) } else { wrap(yaw) };
        let (forming, length) = if kind == Kind::New && !grand { (2.8, 4.4) } else { (forming, length) };
        let impact = forming + length;
        let (angle, ground) = planner.ground(facing, open_sky);
        let mut track = Self { facing, forming, impact, head_speed, segments: Vec::new() };
        let end = track.length();
        let mut add = |start, end, shot, shake| track.segments.push(Segment { start, end, shot, shake });
        if grand {
            add(0.0, 3.0, planner.establishing(angle), 0.05);
            add(3.0, 5.4, planner.glide(facing, angle), 0.2);
            add(5.4, 7.6, planner.crane(facing), 0.08);
            add(7.6, impact, ground, 0.15);
        } else {
            let cut = forming - if kind == Kind::Server { 0.0 } else { 0.2 };
            add(0.0, cut, planner.overview(facing), 0.05);
            add(cut, impact, ground, 0.15);
        }
        add(impact, end, planner.portrait(facing), 0.05);
        track
    }

    pub fn length(&self) -> f32 {
        self.impact + 3.3 / self.head_speed
    }

    pub fn camera(&self, t: f32) -> Pose {
        let segment = self.segment(t);
        (segment.shot)(cine::clamp01(progress(t, segment.start, segment.end)))
    }

    fn segment(&self, t: f32) -> &Segment {
        self.segments.iter().find(|s| t < s.end).unwrap_or(&self.segments[self.segments.len() - 1])
    }

    /// How the player's head is turned from where they face.
    pub fn head(&self, t: f32) -> [f32; 2] {
        head((t - self.impact) * self.head_speed)
    }

    pub fn shake(&self, t: f32) -> f32 {
        if t >= self.forming && t < self.impact {
            return 0.15 + 0.85 * progress(t, self.forming, self.impact).powi(3);
        }
        self.segment(t).shake
    }

    /// Where the camera will be, so that the world there can be got ready.
    pub fn places(&self) -> Vec<Pose> {
        self.segments.iter().flat_map(|s| [(s.shot)(0.0), (s.shot)(1.0)]).collect()
    }
}

/// The new player looks up, then to both sides.
fn head(t: f32) -> [f32; 2] {
    const TIMES: [f32; 7] = [0.0, 0.6, 1.15, 1.45, 2.25, 2.5, 3.0];
    const TURNS: [[f32; 2]; 7] = [[0.0, 14.0], [0.0, 2.0], [-48.0, 0.0], [-48.0, 0.0], [48.0, 0.0], [48.0, 0.0], [0.0, 0.0]];
    if t <= 0.0 {
        return TURNS[0];
    }
    let Some(i) = (0..6).find(|&i| t < TIMES[i + 1]) else { return TURNS[6] };
    let e = sine(progress(t, TIMES[i], TIMES[i + 1]));
    [0, 1].map(|k| lerp(e, TURNS[i][k], TURNS[i + 1][k]))
}

struct Planner<'a> {
    terrain: &'a dyn Terrain,
    anchor: V3,
    eye: V3,
    chest: V3,
}

impl Planner<'_> {
    fn round(&self, angle: f32, distance: f32) -> V3 {
        self.anchor + forward(angle) * f64::from(distance)
    }

    fn at_height(&self, at: V3, y: f64) -> V3 {
        V3::new(at.0[0], y, at.0[2])
    }

    /// The way with the best view.
    fn facing(&self, spawn: f32) -> f32 {
        let score = |yaw: f32| {
            let way = forward(yaw);
            let open = self.terrain.open(self.eye, way, 20.0).min(self.terrain.open(self.chest, way, 20.0));
            if open < 3.6 { open - 100.0 } else { open.min(14.0) + f64::from(self.features(yaw)) * 0.25 - f64::from(wrap(yaw - spawn).abs()) / 90.0 }
        };
        wrap(best((0..16).map(|i| spawn + i as f32 * 22.5), |&yaw| Some(score(yaw))).unwrap_or(spawn))
    }

    /// The water and the trees in view.
    fn features(&self, yaw: f32) -> u32 {
        let mut count = 0;
        for turn in [-30.0, -15.0, 0.0, 15.0, 30.0] {
            for step in 0..8 {
                let at = self.round(yaw + turn, 8.0 + step as f32 * 4.0);
                count += u32::from(interest(&self.terrain.top(at.0[0], at.0[2])) > 0);
            }
        }
        count
    }

    /// From near the ground, as the player is built; also from which side.
    fn ground(&self, facing: f32, open_sky: bool) -> (f32, Shot) {
        let above = self.anchor.up(if open_sky { 4.5 } else { 2.2 });
        let (angle, start) = self.ground_place(facing, above).unwrap_or_else(|| (facing + 40.0, self.round(facing + 40.0, 3.0).up(0.3)));
        let toward = self.at_height(self.anchor - start, 0.0).unit_or(V3::default());
        let pushed = start + toward * 0.7;
        let floor = self.terrain.floor(pushed.0[0], pushed.0[2], self.anchor.0[1]);
        let pushed = self.at_height(pushed, floor.map_or(start.0[1], |floor| start.0[1].max(floor + 0.2)));
        let end = if self.terrain.free(pushed) { pushed } else { start };
        let sky = self.anchor.up(if open_sky { 2.7 } else { 2.0 });
        let body = self.anchor.up(1.3);
        let lean = if wrap(angle - facing) >= 0.0 { 1.0 } else { -1.0 };
        let shot = move |u: f32| {
            let e = smooth(u);
            let target = sky.toward(body, smooth(progress(u, 0.55, 1.0)));
            Pose::looking(start.toward(end, e), target, lean * lerp(u, 14.0, 7.0), lerp(e, 64.0, 54.0))
        };
        (angle, Box::new(shot))
    }

    fn ground_place(&self, facing: f32, above: V3) -> Option<(f32, V3)> {
        for lift in [0.2, 1.05] {
            for distance in [5.0, 4.0, 6.0, 3.5, 7.0, 2.6] {
                for turn in (0..9).flat_map(|i| [40.0 + i as f32 * 15.0, -40.0 - i as f32 * 15.0]) {
                    let at = self.round(facing + turn, distance);
                    let Some(floor) = self.terrain.floor(at.0[0], at.0[2], self.anchor.0[1]) else { continue };
                    let at = self.at_height(at, floor + lift);
                    let near = (floor - self.anchor.0[1]).abs() <= 2.5;
                    if near && self.terrain.free(at) && self.terrain.see(at, self.chest) && self.terrain.see(at, above) {
                        return Some((facing + turn, at));
                    }
                }
            }
        }
        None
    }

    /// Round the player from above, where there is room for it.
    fn overview(&self, facing: f32) -> Shot {
        let target = self.anchor.up(0.9);
        let places = [10.0f32, 8.0, 6.0, 4.5, 3.2].into_iter().flat_map(|distance| {
            [6.0f32, 3.5, 1.8].into_iter().flat_map(move |height| (0..16).map(move |k| (distance, height, facing + k as f32 * 22.5)))
        });
        let sees = |at: V3| self.terrain.free(at) && self.terrain.see(at, target);
        let found = best(places, |&(distance, height, angle)| {
            let at = self.round(angle, distance).up(f64::from(height));
            let front = ((wrap(angle - facing).abs() - 40.0).abs()) / 180.0;
            (sees(at) && self.terrain.see(at, self.anchor.up(1.6))).then(|| f64::from(distance + height * 0.5 - front * 2.0))
        });
        let Some((distance, height, angle)) = found else {
            let at = self.eye + forward(facing) * 1.2;
            return Box::new(move |_| Pose::looking(at, target.up(0.5), 0.0, 70.0));
        };
        let sweep = if wrap(angle - facing) > 0.0 { -14.0 } else { 14.0 };
        let anchor = self.anchor;
        let at = move |turn: f32, e: f32| anchor + forward(angle + turn * e) * f64::from(distance * (1.0 - 0.12 * e)) + V3::new(0.0, f64::from(height - 0.5 * e), 0.0);
        let turn = if [0.5, 1.0].iter().all(|&e| sees(at(sweep, e))) { sweep } else { 0.0 };
        Box::new(move |u| Pose::looking(at(turn, drift(u)), target, 0.0, 66.0))
    }

    /// High over the land.
    fn establishing(&self, ground: f32) -> Shot {
        const RADIUS: f32 = 21.0;
        let y = self.anchor.0[1];
        let height = |angle: f32| {
            let mut top = y;
            for i in 0..=6 {
                for r in [RADIUS - 3.0, RADIUS, RADIUS + 3.0] {
                    let at = self.round(angle + i as f32 * 5.0, r);
                    top = top.max(self.terrain.surface(at.0[0], at.0[2]));
                }
            }
            (top + 9.0).clamp(y + 11.0, y + 34.0)
        };
        let sides = (0..8).map(|k| ground + 180.0 + k as f32 * 45.0).map(|angle| (angle, height(angle)));
        let found = best(sides, |&(angle, height)| {
            let clear = |i: &u8| {
                let at = self.at_height(self.round(angle + f32::from(*i) * 5.0, RADIUS), height);
                self.terrain.free(at) && self.terrain.clear(at, self.chest)
            };
            Some((0..=6u8).filter(clear).count() as f64)
        });
        let (angle, height) = found.unwrap_or((ground + 180.0, y + 12.0));
        let (anchor, target) = (self.anchor, self.chest);
        Box::new(move |u| {
            let e = drift(u);
            let at = anchor + forward(angle + 28.0 * e) * f64::from(RADIUS - 2.0 * e);
            Pose::looking(V3::new(at.0[0], height + 2.5 * f64::from(1.0 - e), at.0[2]), target, 0.0, 72.0)
        })
    }

    /// Low over the land toward the player.
    fn glide(&self, facing: f32, ground: f32) -> Shot {
        let ways = (0..12).map(|k| facing + k as f32 * 30.0).filter(|b| wrap(b - ground).abs() >= 35.0);
        let paths = ways.map(|way| self.glide_path(way));
        let (_, [start, end]) = best(paths, |(score, _)| Some(*score)).unwrap_or((0.0, [self.round(facing, 22.0).up(8.0), self.round(facing, 10.0).up(4.0)]));
        let target = self.chest;
        Box::new(move |u| Pose::looking(start.toward(end, lerp(0.35, u, smooth(u))), target, lerp(u, 4.0, -2.0), lerp(u, 78.0, 70.0)))
    }

    /// How good a straight flight is from that way, and its ends.
    fn glide_path(&self, way: f32) -> (f64, [V3; 2]) {
        let side = right(way) * 3.0;
        let mut interesting = 0;
        let places: [V3; 9] = std::array::from_fn(|i| {
            let at = self.round(way, lerp(i as f32 / 8.0, 22.0, 10.0)) + side;
            let [x, _, z] = at.0;
            let near = (-1..=1).flat_map(|dx| (-1..=1).map(move |dz| (f64::from(dx), f64::from(dz))));
            let top = near.map(|(dx, dz)| self.terrain.surface(x + dx, z + dz)).fold(f64::MIN, f64::max);
            interesting += interest(&self.terrain.top(x, z));
            self.at_height(at, top + 1.7)
        });
        let along = |i: usize| i as f64 / 8.0;
        let straight = |i: usize| places[0].0[1] + (places[8].0[1] - places[0].0[1]) * along(i);
        let raise = (0..9).map(|i| places[i].0[1] - straight(i)).fold(0.0, f64::max);
        let path: [V3; 9] = std::array::from_fn(|i| self.at_height(places[i], straight(i) + raise));
        let gap: f64 = (0..9).map(|i| (path[i].0[1] - places[i].0[1]) / 9.0).sum();
        let blocked = path.iter().any(|&p| !self.terrain.free(p)) || path.windows(2).any(|p| !self.terrain.clear(p[0], p[1]));
        let (y0, y1) = (path[0].0[1], path[8].0[1]);
        let score = f64::from(interesting) * 0.6 - gap * 0.9 - (y1 - y0).abs() * 0.3
            - if y0.max(y1) - self.anchor.0[1] > 14.0 { 10.0 } else { 0.0 }
            - if blocked { 50.0 } else { 0.0 }
            + if self.terrain.clear(path[8], self.chest) { 2.0 } else { 0.0 };
        (score, [path[0], path[8]])
    }

    /// Up from beside the player.
    fn crane(&self, facing: f32) -> Shot {
        let y = self.anchor.0[1];
        for side in [100.0f32, -100.0, 150.0, -150.0] {
            let from = self.round(facing + side, 6.5);
            let to = self.round(facing + side + 18.0 * side.signum(), 9.0);
            let start = self.at_height(from, self.terrain.surface(from.0[0], from.0[2]) + 0.9);
            let end = self.at_height(to, (y + 7.5).max(self.terrain.surface(to.0[0], to.0[2]) + 6.5));
            let free = self.terrain.free(start) && self.terrain.free(end);
            if free && self.terrain.clear(start, self.chest) && self.terrain.clear(end, self.chest) && self.terrain.clear(start, end) {
                let (low, high) = (self.anchor.up(0.7), self.anchor.up(0.3));
                return Box::new(move |u| Pose::looking(start.toward(end, drift(u)), low.toward(high, drift(u)), 0.0, 60.0));
            }
        }
        let top = self.terrain.surface(self.anchor.0[0], self.anchor.0[2]) + 6.0;
        let at = self.at_height(self.anchor, (y + 12.0).max(top));
        Box::new(move |u| Pose { at, yaw: facing + 25.0 * u, pitch: 89.0, roll: 0.0, fov: 65.0 })
    }

    /// The player's face.
    fn portrait(&self, facing: f32) -> Shot {
        let face = self.eye.up(-0.12);
        let (way, distance, side) = self.portrait_place(facing, face).unwrap_or((facing, 2.75, 0.35));
        let eye = self.eye;
        let at = move |distance: f64, side: f64, up: f64| (eye + forward(way) * distance + right(way) * side).up(up);
        let (start, end) = (at(distance, side, -0.1), at(distance - 0.45, side * 0.63, -0.08));
        Box::new(move |u| Pose::looking(start.toward(end, sine(u)), face, -1.5 * u, 44.0))
    }

    fn portrait_place(&self, facing: f32, face: V3) -> Option<(f32, f64, f64)> {
        for turn in [0.0, 35.0, -35.0, 70.0, -70.0, 110.0, -110.0] {
            for distance in (0..=9).map(|i| 2.75 - f64::from(i) * 0.15) {
                for side in [0.35, -0.35, 0.7, -0.7] {
                    let way = facing + turn;
                    let at = (self.eye + forward(way) * distance + right(way) * side).up(-0.1);
                    if self.terrain.free(at) && self.terrain.see(at, face) {
                        return Some((way, distance, side));
                    }
                }
            }
        }
        None
    }
}

fn interest(block: &str) -> u32 {
    if block == "minecraft:water" { 2 } else { u32::from(block.ends_with("_leaves")) }
}

/// The first of those with the highest score.
fn best<T>(all: impl IntoIterator<Item = T>, score: impl Fn(&T) -> Option<f64>) -> Option<T> {
    let mut found: Option<(f64, T)> = None;
    for one in all {
        if let Some(score) = score(&one)
            && found.as_ref().is_none_or(|(most, _)| score > *most)
        {
            found = Some((score, one));
        }
    }
    found.map(|(_, one)| one)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Flat land at 64, with a wall before x = -3 if there is one.
    struct Flat {
        wall: bool,
    }

    impl Terrain for Flat {
        fn solid(&self, at: V3) -> bool {
            at.0[1] < 64.0 || self.wall && at.0[0] < -3.0
        }
        fn occupied(&self, at: V3) -> bool {
            self.solid(at)
        }
        fn reach(&self, from: V3, to: V3, _: bool) -> Option<f64> {
            (0..=200).map(|i| from.toward(to, i as f32 / 200.0)).find(|&p| self.solid(p)).map(|p| (p - from).length())
        }
        fn surface(&self, _: f64, _: f64) -> f64 {
            64.0
        }
        fn top(&self, _: f64, _: f64) -> String {
            "minecraft:grass_block".into()
        }
    }

    const ANCHOR: V3 = V3::new(0.5, 64.0, 0.5);

    #[test]
    fn the_camera_is_never_in_a_block() {
        for wall in [false, true] {
            let land = Flat { wall };
            for kind in [Kind::New, Kind::Again, Kind::Server] {
                for sky in [true, false] {
                    let track = Track::plan(&land, ANCHOR, 30.0, sky, kind);
                    for i in 0..=300 {
                        let t = track.length() * i as f32 / 300.0;
                        let pose = track.camera(t);
                        assert!(!land.solid(pose.at), "{kind:?} wall {wall} sky {sky} at {t}: {:?}", pose.at);
                        assert!(pose.at.0.iter().all(|c| c.is_finite()) && (1.0..=179.0).contains(&pose.fov));
                    }
                }
            }
        }
    }

    #[test]
    fn the_player_is_seen_as_they_land() {
        let track = Track::plan(&Flat { wall: false }, ANCHOR, 0.0, true, Kind::New);
        assert_eq!([track.forming, track.impact], [7.9, 12.9]);
        for t in [track.impact - 0.1, track.impact + 0.1] {
            let pose = track.camera(t);
            let [yaw, pitch] = cine::angles(ANCHOR.up(1.4) - pose.at);
            assert!(wrap(yaw - pose.yaw).abs() < 10.0 && (pitch - pose.pitch).abs() < 12.0, "{pose:?}");
        }
    }

    #[test]
    fn the_head_ends_straight() {
        assert_eq!(head(5.0), [0.0, 0.0]);
        assert_eq!(head(1.3), [-48.0, 0.0]);
    }
}
