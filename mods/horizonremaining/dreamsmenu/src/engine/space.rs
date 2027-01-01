// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! Out in space while a world loads: the stars, the world as a planet that is built up, and the
//! player floating before it.
use super::{
    Game,
    fnr_dreams_camera::{Camera, Pose},
    fnr_dreams_fx::{Vertex, View},
    fnr_dreams_layout::Layout,
    fnr_dreams_mth as mth,
    fnr_dreams_planet::Planet,
    fnr_dreams_player::Player,
    fnr_dreams_worlds::FROM_TITLE,
};
use glam::Vec3;
use horizon_client::{hud::HudBatch, level_loading::Reason, multiplayer, text::Text, title::Mode};
use mod_dreamsmenu::{SCENE, config, cutscene, loading, worlds};
use crate::game::Screen;
use std::{f32::consts::TAU, sync::{Mutex, atomic::{AtomicBool, Ordering}}};

const STARS: usize = 900;
const STAR_COLORS: [[f32; 3]; 4] = [[1.0; 3], [0.75, 0.85, 1.0], [1.0, 0.9, 0.7], [0.85, 0.75, 1.0]];
/// How big the original makes a world that is not one of its planets yet.
const SIDE: f32 = 0.9 + 0.15 * 1.5;

pub struct Star {
    at: Vec3,
    half: f32,
    color: [f32; 3],
    phase: f32,
}

pub struct Space {
    pub player: Player,
    camera: Camera,
    planet: Planet,
    stars: Vec<Star>,
    /// From where the original looks at all the planets.
    overview: Vec3,
    feet: Vec3,
    pose: Pose,
    time: f32,
}

impl Space {
    /// `from`: where the camera and the player come from, if they are in space already.
    pub fn new(room: &Layout, from: Option<(Pose, Vec3)>) -> Self {
        let center = Vec3::from(room.player_pos) + Vec3::new(-3.0, -46.0, -12.0);
        let overview = center + Vec3::new(0.25, 0.8, 1.0).normalize() * (6.0 * 1.3 + 4.5);
        let pose = Pose::look_at(overview, center - Vec3::Y * 0.6, 50.0);
        let (pose, feet) = from.unwrap_or_else(|| (pose, beside(&pose, 4.6, 2.1, 1.45)));
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        let planet = Planet::new(center + Vec3::Y * 7.0, SIDE, now.map_or(0, |t| t.as_nanos() as i64));
        let mut camera = Camera::new(pose);
        camera.far = 400.0;
        let mut player = Player::new(feet, planet.at, false);
        player.float(feet, planet.at, 0.0);
        Self { player, camera, planet, stars: stars(center), overview, feet, pose, time: 0.0 }
    }

    /// `progress` is how much of the world is loaded, from 0 to 1.
    pub fn update(&mut self, dt: f32, progress: f32) {
        self.time += dt;
        self.planet.update(dt, progress);
        let (at, size) = (self.planet.at, self.planet.radius());
        let away = ((self.overview - at).normalize() + Vec3::Y * 0.25).normalize();
        let goal = Pose::look_at(at + away * (size * 4.5 + 2.6), at, 50.0);
        let before = self.feet;
        // A twentieth of the way each sixtieth of a second.
        self.feet = self.feet.lerp(beside(&goal, 3.9, 1.65, 1.55), 1.0 - 0.95f32.powf(dt * 60.0));
        let k = 1.0 - (-dt * 2.4).exp();
        let now = self.pose;
        self.pose = Pose {
            pos: now.pos.lerp(goal.pos, k),
            yaw: now.yaw + mth::wrap_degrees(goal.yaw - now.yaw) * k,
            pitch: mth::lerp(k, now.pitch, goal.pitch),
            fov: goal.fov,
        };
        self.camera.snap_to(self.pose);
        let speed = (self.feet - before).length() / dt.max(1.0e-4);
        self.player.float(self.feet, at, (speed * 2.5).clamp(0.0, 55.0) * 0.6);
        self.player.update(dt, at, None, &[], None, &mut Vec::new());
    }

    /// What covers the picture, and what glows over that.
    pub fn draw(&self) -> [Vec<Vertex>; 2] {
        let (mut solid, mut glow) = (Vec::new(), Vec::new());
        let eye = self.pose.pos;
        for star in &self.stars {
            star.twinkle(eye, self.time, &mut glow);
        }
        self.planet.draw(eye, eye + Vec3::Y * 3.0, &mut solid, &mut glow);
        [solid, glow]
    }

    pub fn view(&self, aspect: f32) -> View {
        View {
            view: self.camera.view(),
            projection: self.camera.projection(aspect),
            eye: self.pose.pos,
            time: self.time,
            monitor: 0.0,
            space: 1.0,
        }
    }
}

impl Star {
    pub fn twinkle(&self, eye: Vec3, time: f32, out: &mut Vec<Vertex>) {
        self.draw(eye, 0.32 + 0.18 * mth::sin(time * (0.8 + self.phase) + self.phase * 5.0), out);
    }

    /// The three sides toward `eye`.
    fn draw(&self, eye: Vec3, light: f32, out: &mut Vec<Vertex>) {
        let color = self.color.map(|c| (c * light * 255.0) as u8);
        for axis in 0..3 {
            let side = if self.at[axis] > eye[axis] { -self.half } else { self.half };
            let corners = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];
            out.extend(corners.map(|[a, b]| {
                let mut pos = self.at;
                pos[axis] += side;
                pos[(axis + 1) % 3] += a * self.half;
                pos[(axis + 2) % 3] += b * self.half;
                Vertex {
                    pos: pos.to_array(),
                    color: [color[0], color[1], color[2], 255],
                    uv: [0.5; 2],
                    light: [240; 2],
                    normal: [0, 127, 0, 0],
                }
            }));
        }
    }
}

pub fn stars(center: Vec3) -> Vec<Star> {
    let mut random = mod_dreamsmenu::mth::Random::new(1234);
    (0..STARS)
        .map(|_| {
            let z = random.float() * 2.0 - 1.0;
            let a = random.float() * TAU;
            let s = (1.0 - z * z).sqrt();
            let far = 95.0 + random.float() * 70.0;
            let at = center + Vec3::new(s * mth::cos(a), z, s * mth::sin(a)) * far;
            let half = 0.1 + random.float().powi(4) * 0.32;
            let color = STAR_COLORS[random.int(STAR_COLORS.len() as i32) as usize];
            Star { at, half, color, phase: random.float() * TAU }
        })
        .collect()
}

/// A place so far before a camera, to its right and below.
pub fn beside(pose: &Pose, before: f32, right: f32, below: f32) -> Vec3 {
    let (yaw, pitch) = (pose.yaw * mth::DEG, pose.pitch * mth::DEG);
    let forward = Vec3::new(-mth::sin(yaw) * mth::cos(pitch), -mth::sin(pitch), mth::cos(yaw) * mth::cos(pitch));
    let side = Vec3::new(-mth::cos(yaw), 0.0, -mth::sin(yaw));
    pose.pos + forward * before + side * right - side.cross(forward) * below
}

/// Whether the world that loads was opened from the title.
static OPENED: AtomicBool = AtomicBool::new(false);

/// How much of a world opened from the title is loaded, while the mod shows that.
pub fn progress(game: &Game<'_>) -> Option<f32> {
    loads(game).filter(|_| !loading::gave_up())
}

/// How much of a world opened from the title is loaded, whoever shows it.
pub fn loads(game: &Game<'_>) -> Option<f32> {
    if game.title.is_some() {
        OPENED.store(true, Ordering::Relaxed);
    }
    if !OPENED.load(Ordering::Relaxed) || !loading::wanted() {
        return None;
    }
    if let Some(starting) = &game.integrated_starting {
        // An old world is brought up to date first, which has a Cancel button.
        return (!starting.handle.upgrade().is_file_fixing()).then(|| starting.handle.load_view().server_progress());
    }
    if game.title.is_some() || !game.remote_screen_up() {
        return None;
    }
    let remote = game.remote.as_ref()?;
    let loads = remote.level_load.is_active();
    let ours = remote.reconfiguring.is_none() && (!loads || remote.level_load.reason == Reason::Other);
    ours.then(|| game.integrated.as_ref().map_or(0.0, |i| i.load_view().server_progress()))
}

/// What the game says while it connects to a server, which can be given up.
fn connecting(game: &Game<'_>) -> Option<Text> {
    let remote = game.remote.as_ref().filter(|r| !r.joined && !r.level_load.is_active())?;
    game.integrated.is_none().then(|| Text::untrusted(remote.status.as_str()))
}

/// The world is on the screen: whatever loads next was not opened from the title.
pub fn arrived() -> bool {
    OPENED.swap(false, Ordering::Relaxed)
}

/// Asked to leave the world. True if that waits for the scene of it.
pub fn leave(game: &mut Game<'_>) -> bool {
    // Only what the player themself pressed: nothing else waits for a scene.
    let dead = game.screen == Screen::Dead;
    if game.replay.playing() || game.title.is_some() || !(dead || game.screen == Screen::Paused) {
        return false;
    }
    if !cutscene::leave(dead || game.spectator()) {
        return false;
    }
    if !dead {
        game.set_screen(Screen::Playing);
        game.capture(true);
    }
    true
}

/// Closes the world once the scene has covered it.
pub fn close(game: &mut Game<'_>) {
    if !cutscene::take_quit() {
        return;
    }
    game.capture(false);
    let from = if game.external_server() { From::Server } else { From::World };
    match game.close_world() {
        Ok(()) => *LEFT.lock().unwrap_or_else(|e| e.into_inner()) = Some(from),
        Err(e) => {
            eprintln!("dreamsmenu: the world can't be closed: {e:#}");
            cutscene::let_go();
        }
    }
}

/// What was left, until the menu is there.
#[derive(Clone, Copy)]
enum From {
    World,
    Server,
}

static LEFT: Mutex<Option<From>> = Mutex::new(None);
/// The camera comes up to the title from the planets that begin next.
static RISES: AtomicBool = AtomicBool::new(false);

pub fn take_rise() -> bool {
    RISES.swap(false, Ordering::Relaxed)
}

/// Goes where the player wants to be after a world: among the planets or the servers' stars, or up
/// from there to the title.
pub fn go_on(game: &mut Game<'_>) {
    let Some(title) = &mut game.title else { return };
    let Some(from) = LEFT.lock().unwrap_or_else(|e| e.into_inner()).take() else { return };
    // An error stays on the screen.
    if !matches!(title.mode, Mode::Main | Mode::Multiplayer(multiplayer::Screen::List { .. })) {
        return;
    }
    let to_planets = config::read(|c| c.exit_to == "worlds");
    if !worlds::wanted() {
        match from {
            From::World if to_planets => title.enter_singleplayer(),
            From::Server if to_planets => {}
            _ => title.set_mode(Mode::Main),
        }
        return game.settle_title_mode();
    }
    FROM_TITLE.store(false, Ordering::Relaxed);
    RISES.store(!to_planets, Ordering::Relaxed);
    match from {
        From::World => title.enter_singleplayer(),
        From::Server => title.open_multiplayer(),
    }
    game.settle_title_mode();
}

/// The picture of the scene over the whole window.
fn picture(game: &Game<'_>, batch: &mut HudBatch) {
    let Some((_, [w, h])) = game.dynamic_textures.lookup(SCENE) else { return };
    let size = [batch.width, batch.height];
    game.native_sprite(batch, SCENE, [0.0, 0.0, w as f32, h as f32], [0.0, 0.0, size[0], size[1]], None);
}

/// The picture and the bar on it.
fn cover(game: &Game<'_>, batch: &mut HudBatch, progress: f32, told: &loading::Told) {
    picture(game, batch);
    let size = [batch.width, batch.height];
    let atlas = &game.gui.atlas;
    let mut bar = loading::bar(size, progress, &told.status, |text| atlas.font.width(text));
    if let Some((why, time)) = &told.slow {
        let (cubes, at) = loading::slow(size, why, *time, |text| atlas.font.width(text));
        bar.fills.extend(cubes);
        batch.text(atlas, why, at[0], at[1], abgr(loading::TEXT), true);
    }
    for ([x, y, w, h], argb) in bar.fills {
        batch.fill(atlas, x, y, w, h, abgr(argb));
    }
    for (text, [x, y]) in bar.texts {
        batch.text(atlas, &text, x, y, abgr(loading::TEXT), true);
    }
}

/// What the batch keeps a colour as.
fn abgr(argb: u32) -> u32 {
    let [a, r, g, b] = argb.to_be_bytes();
    u32::from_le_bytes([r, g, b, a])
}

/// The frame while single player's server starts, in place of the game's.
pub fn starting(game: &mut Game<'_>) -> Option<HudBatch> {
    game.integrated_starting.as_ref()?;
    let progress = progress(game)?;
    let told = loading::follow(progress)?;
    if game.renderer.as_mut()?.display_changed() {
        game.apply_ui_settings();
    }
    game.gui.atlas.font.begin_frame();
    game.observe_screen();
    horizon_client::widgets::begin_screen(|| crate::game::screen_info::level_loading(Some(progress), &crate::game::screen_info::tr));
    let config = &game.renderer.as_ref()?.config;
    let mut batch = HudBatch::new([config.width, config.height], game.settings.gui_scale_inputs());
    cover(game, &mut batch, progress, &told);
    Some(batch)
}

/// Over the game's own loading screen once the server runs.
pub fn over(game: &Game<'_>, batch: &mut HudBatch) {
    let (Some(progress), Some(metrics)) = (progress(game), game.pointer_metrics()) else { return };
    let status = connecting(game);
    let told = if status.is_none() { loading::follow(progress) } else { None };
    if status.is_none() && told.is_none() {
        return;
    }
    batch.reset_with_gui_size(metrics.gui);
    if let Some(status) = status {
        picture(game, batch);
        let cancel = game.connect_cancel((batch.width, batch.height)).is_some();
        horizon_client::level_loading::draw_connecting(batch, &game.gui.atlas, &status, game.cursor.pixel(), cancel);
        return;
    }
    if let Some(told) = told {
        cover(game, batch, progress, &told);
    }
}
