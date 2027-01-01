// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! One scene as it plays: its clock, its camera's opening flight and what glows in it.
use super::{
    fnr_dreams_animals::Animals,
    fnr_dreams_camera::{Camera, Pose},
    fnr_dreams_fx::{Vertex, View},
    fnr_dreams_layout::Layout,
    fnr_dreams_monitor::{self as monitor, Monitor},
    fnr_dreams_particles::{EMBERS, Emitter, Particles, SNOWFALL},
    fnr_dreams_player::Player,
    fnr_dreams_sparks::{self as sparks, Dust},
    fnr_dreams_throw::{Aim, Ball, Ground},
};
use glam::Vec3;
use mod_dreamsmenu::ui::View as Look;
use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq)]
enum Place {
    Title,
    Monitor,
    /// Before the player, whose looks are being changed.
    Looks(Look),
}

pub struct Stage {
    pub room: Layout,
    pub camera: Camera,
    pub time: f32,
    pub player: Player,
    /// Only the campfire has them.
    pub animals: Option<Animals>,
    pub monitor: Monitor,
    /// Where the camera is, or on its way to.
    place: Place,
    /// How dark all but the player is, while their looks are changed.
    pub dim: f32,
    aspect: f32,
    /// The view of the player's looks an open page wants.
    wanted: Option<Look>,
    /// Until the player waves hello, once the camera is there.
    hello: f32,
    mouse: [f32; 2],
    /// How long the mouse has lain still.
    mouse_idle: f32,
    dust: Option<Dust>,
    pub particles: Particles,
    /// What snowballs hit, once the scene's blocks are known.
    pub ground: Option<Ground>,
    /// The player is not here but on the way to space.
    pub is_left: bool,
    /// Seconds into the flight along the scene's own path.
    path: Option<f32>,
}

impl Stage {
    /// `intro`: fly in, as the first scene after the game starts does.
    pub fn new(room: Layout, intro: bool) -> Self {
        let title = room.title_pose();
        let mut camera = Camera::new(title);
        let mut path = None;
        if intro && let Some([eye, target]) = room.intro_path.first() {
            path = Some(0.0);
            camera.snap_to(Pose::look_at((*eye).into(), (*target).into(), 55.0));
        } else if intro {
            let from: Vec3 = room.intro_eye.into();
            let (pose, seconds) = match room.intro_target {
                Some(target) => (Pose::look_at(from, target.into(), 55.0), 3.4),
                None => (Pose { pos: from, yaw: 0.0, pitch: 0.0, fov: 50.0 }, 2.6),
            };
            camera.snap_to(pose);
            camera.fly_to(title, seconds, 0.0);
        }
        let dust = room.dust.then(|| Dust::new(&room));
        let [feet, eye] = [room.player_pos, room.title_eye].map(Vec3::from);
        let animals = room
            .campfire
            .filter(|_| room.id == "campfire_night")
            .map(|fire| Animals::new(fire.into(), feet, eye, ground_level(&room)));
        let mut particles = Particles::new();
        if room.snow {
            particles.spawn(Emitter::new(&SNOWFALL, Vec3::new(1.0, 11.0, -4.0)));
        }
        if let Some(fire) = room.campfire {
            particles.spawn(Emitter::new(&EMBERS, fire.into()));
        }
        Self {
            player: Player::new(feet, eye, room.snow),
            animals,
            monitor: Monitor::default(),
            place: Place::Title,
            dim: 0.0,
            aspect: 0.0,
            wanted: None,
            hello: 2.2,
            mouse: [0.0; 2],
            mouse_idle: 0.0,
            room,
            camera,
            time: 0.0,
            dust,
            particles,
            ground: None,
            is_left: false,
            path,
        }
    }

    /// Shows another scene from where this one was seen.
    pub fn swap(&mut self, room: Layout, aspect: f32) {
        let old = std::mem::replace(self, Self::new(room, false));
        (self.monitor, self.place, self.dim) = (old.monitor, old.place, old.dim);
        self.player.spin_goal = old.player.spin_goal;
        (self.time, self.mouse, self.mouse_idle) = (old.time, old.mouse, old.mouse_idle);
        self.hello = 0.0;
        if self.place != Place::Title {
            self.camera.snap_to(self.pose(aspect));
        }
        self.tell_animals();
    }

    fn tell_animals(&mut self) {
        if let Some(animals) = &mut self.animals {
            animals.allow_pets(self.place == Place::Title);
            animals.set_close_up(matches!(self.place, Place::Looks(_)));
        }
    }

    /// Where the camera rests now.
    fn pose(&self, aspect: f32) -> Pose {
        match self.place {
            Place::Title => self.room.title_pose(),
            Place::Monitor => monitor::pose(&self.room, aspect),
            Place::Looks(Look::Center) => self.framed(4.2, 40.0, [0.0, 0.06], aspect),
            Place::Looks(Look::Face) => self.framed(3.4, 42.0, [0.72, -0.42], aspect),
            Place::Looks(_) => {
                let feet = Vec3::from(self.room.player_pos);
                let (way, _) = self.toward_title();
                let right = Vec3::new(way.z, 0.0, -way.x);
                Pose::look_at(feet + way * 3.1 + Vec3::Y * 1.25, feet + Vec3::Y * 0.95 - right * 0.62, 42.0)
            }
        }
    }

    /// From the player to the title's camera on the ground, and how far that is.
    fn toward_title(&self) -> (Vec3, f32) {
        let mut way = Vec3::from(self.room.title_eye) - Vec3::from(self.room.player_pos);
        way.y = 0.0;
        (way.normalize(), way.length())
    }

    /// Before the player, who is then seen at a point of the picture, -1 to 1 right and up.
    fn framed(&self, distance: f32, fov: f32, [x, y]: [f32; 2], aspect: f32) -> Pose {
        let feet = Vec3::from(self.room.player_pos);
        let (way, reach) = self.toward_title();
        let d = distance.min(reach);
        let right = Vec3::new(way.z, 0.0, -way.x);
        let half = (fov / 2.0).to_radians().tan() * d;
        let target = feet + Vec3::Y * (0.95 - y * half) - right * (x * half * aspect);
        Pose::look_at(feet + way * d + Vec3::Y * 1.1, target, fov)
    }

    /// The view an open page wants.
    pub fn look(&mut self, view: Look) {
        self.wanted = view.is_looks().then_some(view);
    }

    pub fn shows_name(&self) -> bool {
        !matches!(self.place, Place::Looks(_))
    }

    /// `mouse` runs from -1 to 1, right and up; `aspect` is the picture's width by its height.
    pub fn update(&mut self, dt: f32, mouse: [f32; 2], aspect: f32) {
        self.time += dt;
        if let Some(dust) = &mut self.dust {
            dust.update(dt);
        }
        let place = match self.wanted {
            Some(view) => Place::Looks(view),
            None if self.monitor.used => Place::Monitor,
            None => Place::Title,
        };
        if place != self.place {
            let before = std::mem::replace(&mut self.place, place);
            self.path = None;
            let (seconds, arc) = match (before, place) {
                (_, Place::Monitor) => (1.5, 0.15),
                (Place::Looks(_), Place::Looks(_)) => (1.0, 0.04),
                (_, Place::Looks(_)) => (1.1, 0.05),
                (_, Place::Title) => (1.35, 0.15),
            };
            self.camera.fly_to(self.pose(aspect), seconds, arc);
            if place == Place::Title {
                self.hello = 1.3;
            }
            if place == Place::Looks(Look::Face) {
                self.player.spin_goal = 45.0;
            } else if place == Place::Title || before == Place::Looks(Look::Face) {
                self.player.spin_goal = 0.0;
            }
            self.tell_animals();
        } else if place != Place::Title && (aspect - self.aspect).abs() > 0.001 {
            self.camera.retarget(self.pose(aspect));
        }
        let dim = match place {
            Place::Looks(Look::Face) => 0.25,
            Place::Looks(_) => 0.45,
            _ => 0.0,
        };
        self.dim += (dim - self.dim).clamp(-dt * 1.2, dt * 1.2);
        self.aspect = aspect;
        self.fly_path(dt);
        self.mouse_idle = if mouse == self.mouse { self.mouse_idle + dt } else { 0.0 };
        self.mouse = mouse;
        let mouse = mouse.map(|m| m.clamp(-1.0, 1.0));
        let sways = self.place == Place::Title && mod_dreamsmenu::config::read(|c| c.mouse_parallax);
        self.camera.update(dt, mouse, sways);
        if let Some(animals) = &mut self.animals {
            animals.update(dt, self.ground.as_ref());
            animals.take_puffs().into_iter().for_each(|puff| self.particles.spawn(puff));
        }
        self.update_player(dt, mouse, aspect);
        self.particles.update(dt);
    }

    fn update_player(&mut self, dt: f32, mouse: [f32; 2], aspect: f32) {
        let animals = self.animals.as_ref().filter(|_| self.place == Place::Title);
        let petted = animals.and_then(Animals::petted);
        let coming = animals.and_then(Animals::approaching);
        let eye = self.camera.pose().pos;
        let (look_at, idle) = match coming.or(petted) {
            _ if self.place == Place::Monitor => (self.room.monitor_center.into(), None),
            _ if self.place != Place::Title => (eye, None),
            Some(head) => (head, None),
            None if self.player.is_waving() => (eye, None),
            None => {
                let [from, way] = self.camera.ray(mouse, aspect);
                (from + way * 2.5, Some(self.mouse_idle))
            }
        };
        self.player.pet(petted);
        if self.hello > 0.0 && self.camera.arrived() {
            self.hello -= dt;
            if self.hello <= 0.0 && petted.is_none() && self.place == Place::Title {
                self.player.wave();
            }
        }
        let balls = self.balls();
        let mut puffs = Vec::new();
        self.player.update(dt, look_at, idle, &balls, self.ground.as_ref(), &mut puffs);
        puffs.into_iter().for_each(|puff| self.particles.spawn(puff));
        if let Some(animals) = &mut self.animals {
            self.player.news().into_iter().for_each(|news| animals.hear(news));
        }
    }

    fn balls(&self) -> Vec<Ball> {
        self.animals.as_ref().map(|a| a.balls().to_vec()).unwrap_or_default()
    }

    /// The mouse is over the scene itself, not over a button; whether a click there picks up snow.
    pub fn point(&mut self, mouse: [f32; 2], aspect: f32) -> bool {
        if self.place != Place::Title || !self.camera.arrived() || self.on_monitor(mouse, aspect) {
            return false;
        }
        let [from, way] = self.camera.ray(mouse, aspect);
        let balls = self.balls();
        let Some(ground) = &self.ground else { return false };
        self.player.point_at(ground, Aim::cast(ground, &balls, from, way))
    }

    /// Where the player's feet are in a window of this size, while the camera rests on the title.
    pub fn feet_seen(&self, view: &View, [w, h]: [f32; 2]) -> Option<[f32; 2]> {
        if self.place != Place::Title || !self.camera.arrived() || self.path.is_some() {
            return None;
        }
        let feet = Vec3::from(self.room.player_pos) - Vec3::Y * 0.08;
        let clip = view.projection * view.view * feet.extend(1.0);
        (clip.w > 0.0).then(|| [(clip.x / clip.w + 1.0) * 0.5 * w, (1.0 - clip.y / clip.w) * 0.5 * h])
    }

    /// Whether the mouse can use what is on the monitor.
    pub fn monitor_ready(&self) -> bool {
        self.place == Place::Monitor && self.camera.progress() > 0.97
    }

    /// Whether the mouse is on the monitor and nothing else is under way: a click there uses it.
    pub fn on_monitor(&self, mouse: [f32; 2], aspect: f32) -> bool {
        if self.place != Place::Title || !self.camera.arrived() || self.player.aims() {
            return false;
        }
        let [from, way] = self.camera.ray(mouse, aspect);
        monitor::hit(&self.room, from, way)
    }

    /// Throws the snowball in the hand, calls the animal under the mouse, or picks up snow.
    pub fn click(&mut self, mouse: [f32; 2], aspect: f32) {
        if !self.camera.arrived() || self.place != Place::Title {
            return;
        }
        let [from, way] = self.camera.ray(mouse, aspect);
        if !self.player.aims() && self.animals.as_mut().is_some_and(|animals| animals.click(from, way)) {
            return;
        }
        let balls = self.balls();
        if let Some(ground) = &self.ground {
            self.player.click(ground, Aim::cast(ground, &balls, from, way));
        }
    }

    fn fly_path(&mut self, dt: f32) {
        let Some(at) = self.path.map(|at| at + dt) else { return };
        let total = self.room.intro_path_seconds;
        if at >= total {
            self.path = None;
            self.camera.snap_to(self.room.title_pose());
            return;
        }
        self.path = Some(at);
        let p = at / total;
        let p = p * p * (3.0 - 2.0 * p);
        let mut path: Vec<[Vec3; 2]> = self.room.intro_path.iter().map(|p| p.map(Vec3::from)).collect();
        if let Some(last) = path.last_mut() {
            *last = [self.room.title_eye.into(), self.room.title_target.into()];
        }
        if path.len() < 2 {
            path.insert(0, self.room.intro_path[0].map(Vec3::from));
        }
        let k = p * (path.len() - 1) as f32;
        let i = (k as usize).min(path.len() - 2);
        let [eye, target] = [0, 1].map(|which| spline(&path, i, k - i as f32, which));
        self.camera.snap_to(Pose::look_at(eye, target, 55.0 - 5.0 * p));
    }

    pub fn view(&self, aspect: f32) -> View {
        View {
            view: self.camera.view(),
            projection: self.camera.projection(aspect),
            eye: self.camera.pose().pos,
            time: self.time,
            monitor: self.monitor.power,
            space: 0.0,
        }
    }

    /// What covers the picture last, and what glows over that. `used` are lists of an earlier frame, whose memory is taken again.
    pub fn sparks(&self, used: [Vec<Vertex>; 2]) -> [Vec<Vertex>; 2] {
        let [mut solid, mut out] = used;
        solid.clear();
        out.clear();
        if let Some(dust) = &self.dust {
            dust.draw(&self.room, self.camera.view(), 1.0 - self.monitor.power, &mut out);
        }
        self.particles.draw(self.camera.pose().pos, &mut solid, &mut out);
        if self.dim > 0.002 {
            // The embers; the falling snow is darkened by its light.
            for vertex in &mut out {
                let part = |c: u8| (f32::from(c) * (1.0 - self.dim)) as u8;
                let [r, g, b, a] = vertex.color;
                vertex.color = [part(r), part(g), part(b), a];
            }
        }
        sparks::bulbs(&self.room, self.time, &mut out);
        [solid, out]
    }
}

/// The places at ground level that nothing can walk through, and those with ground under them.
fn ground_level(room: &Layout) -> [HashSet<[i32; 2]>; 2] {
    let kinds: Vec<[bool; 2]> = room
        .palette
        .iter()
        .map(|state| {
            let name = state.split('[').next().unwrap_or(state);
            [!matches!(name, "air" | "light" | "snow") && !name.ends_with("_carpet"), name != "air"]
        })
        .collect();
    let blocks = room.blocks.as_chunks::<4>().0;
    let level = |y: i32, which: usize| blocks.iter().filter(move |b| b[1] == y).filter(|b| kinds[b[3] as usize][which]).map(|b| [b[0], b[2]]).collect();
    [level(0, 0), level(-1, 1)]
}

/// A Catmull-Rom curve through the path's eyes (0) or targets (1).
fn spline(path: &[[Vec3; 2]], i: usize, t: f32, which: usize) -> Vec3 {
    let at = |i: usize| path[i.min(path.len() - 1)][which];
    let (p0, p1, p2, p3) = (at(i.saturating_sub(1)), at(i), at(i + 1), at(i + 2));
    let (t2, t3) = (t * t, t * t * t);
    0.5 * (2.0 * p1
        + (p2 - p0) * t
        + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
        + (3.0 * p1 - p0 - 3.0 * p2 + p3) * t3)
}
