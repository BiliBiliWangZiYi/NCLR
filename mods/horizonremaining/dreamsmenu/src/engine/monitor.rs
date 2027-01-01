// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The monitor on the desk: its clock while nobody uses it, and the game's options on it.
use crate::game::{Game, GuiMetrics};
use super::{
    fnr_dreams_camera::Pose,
    fnr_dreams_figures::Picture,
    fnr_dreams_fx::Vertex,
    fnr_dreams_layout::Layout,
    fnr_dreams_kit as kit,
    fnr_dreams_title as title,
    fnr_dreams_mth as mth,
};
use glam::{Mat4, Vec3};
use horizon_client::hud::{Blend, HudBatch};
use mod_dreamsmenu::{config, cutscene::thrown, wallpaper::{H, W}};
use std::sync::Mutex;
use winit::{dpi::PhysicalPosition, event::WindowEvent};

/// The monitor's picture, in blocks.
const SIZE: [f32; 2] = [1.12, 0.63];
/// The clock's picture, in pixels, and how many of them make one of the game's.
const IDLE: [u32; 2] = [960, 540];
const IDLE_SCALE: i32 = 2;

/// Where the camera sits to use the monitor.
pub fn pose(room: &Layout, aspect: f32) -> Pose {
    const FOV: f32 = 40.0;
    const MARGIN: f32 = 1.04;
    let tan = (FOV / 2.0).to_radians().tan();
    let tall = SIZE[1] / 2.0 * MARGIN / tan;
    let wide = SIZE[0] / 2.0 * MARGIN / (tan * aspect);
    let center = Vec3::from(room.monitor_center);
    Pose::look_at(center + Vec3::from(room.monitor_normal) * tall.max(wide), center, FOV)
}

/// A place on the monitor, from the left top (0, 0) to the right bottom (1, 1).
fn spot(room: &Layout, lift: f32, [u, v]: [f32; 2]) -> Vec3 {
    Vec3::from(room.monitor_center)
        + Vec3::from(room.monitor_normal) * lift
        + Vec3::from(room.monitor_right) * ((u - 0.5) * SIZE[0])
        + Vec3::from(room.monitor_up) * ((0.5 - v) * SIZE[1])
}

/// Whether a look from `from` along `way` ends on the front of the monitor.
pub fn hit(room: &Layout, from: Vec3, way: Vec3) -> bool {
    let [center, normal, right, up] = [room.monitor_center, room.monitor_normal, room.monitor_right, room.monitor_up].map(Vec3::from);
    let toward = way.dot(normal);
    let far = (center - from).dot(normal) / toward;
    if toward > -1.0e-4 || far <= 0.0 {
        return false;
    }
    let at = from + way * far - center;
    at.dot(right).abs() <= SIZE[0] / 2.0 && at.dot(up).abs() <= SIZE[1] / 2.0
}

/// The monitor's face as one quad.
pub fn face(room: &Layout) -> Vec<Vertex> {
    let normal = room.monitor_normal;
    [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]]
        .map(|uv| Vertex {
            pos: spot(room, 0.004, uv).to_array(),
            color: [255; 4],
            uv,
            light: [240; 2],
            normal: [(normal[0] * 127.0) as i8, (normal[1] * 127.0) as i8, (normal[2] * 127.0) as i8, 0],
        })
        .to_vec()
}

/// The clock over the wallpaper, as the monitor shows it from afar.
pub fn idle(font: Option<(&Picture, &[f32])>, wallpaper: &[u8], clock: &str, welcome: &str) -> Picture {
    let [width, height] = IDLE;
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let at = ((y * H as u32 / height * W as u32 + x * W as u32 / width) * 4) as usize;
            rgba.extend_from_slice(&wallpaper[at..at + 4]);
        }
    }
    let mut out = Picture { width, height, rgba };
    if let Some((font, widths)) = font {
        centered(&mut out, font, widths, clock, [240, 101], 6, [255; 3]);
        centered(&mut out, font, widths, welcome, [240, 165], 1, [0xB8, 0xC7, 0xE6]);
    }
    out
}

/// Writes text with the game's shadow, its middle at `x`, in the clock picture's own pixels.
fn centered(out: &mut Picture, font: &Picture, widths: &[f32], text: &str, [x, y]: [i32; 2], scale: i32, color: [u8; 3]) {
    let glyphs: Vec<(u32, i32)> = text
        .chars()
        .map(|c| if c.is_ascii() { u32::from(c) } else { u32::from('?') })
        .map(|c| (c, if c == 32 { 4 } else { widths.get(c as usize).map_or(0, |w| *w as i32 + 1) }))
        .collect();
    let left = -glyphs.iter().map(|g| g.1).sum::<i32>() / 2;
    let cell = (font.width / 16) as i32;
    let dot = scale * IDLE_SCALE;
    for (offset, color) in [(1, color.map(|c| c / 4)), (0, color)] {
        let mut pen = left + offset;
        for &(c, wide) in &glyphs {
            let [gx, gy] = [c % 16, c / 16].map(|at| at as i32 * cell);
            for (py, px) in (0..8 * dot).flat_map(|py| (0..8 * dot).map(move |px| (py, px))) {
                let from = (gy + py * cell / (8 * dot)) * font.width as i32 + gx + px * cell / (8 * dot);
                if font.rgba[from as usize * 4 + 3] < 128 {
                    continue;
                }
                let [tx, ty] = [x * IDLE_SCALE + pen * dot + px, y * IDLE_SCALE + offset * dot + py];
                if (0..out.width as i32).contains(&tx) && (0..out.height as i32).contains(&ty) {
                    let to = (ty as usize * out.width as usize + tx as usize) * 4;
                    out.rgba[to..to + 3].copy_from_slice(&color);
                }
            }
            pen += wide;
        }
    }
}

/// How the game's screen lies on the monitor: it keeps its shape and sits in the middle.
#[derive(Clone, Copy)]
pub struct Screen {
    /// From places on the monitor to the window's own, -1 to 1.
    seen: [Vec3; 4],
    to_window: Mat4,
    window: [f32; 2],
    /// The part of the monitor the screen covers.
    fit: [f32; 2],
}

impl Screen {
    /// `seen` takes the scene to the window (OpenGL clip space), `window` is its size in GUI pixels.
    pub fn new(room: &Layout, seen: Mat4, window: [f32; 2]) -> Self {
        let shape = (window[0] / window[1]) / (SIZE[0] / SIZE[1]);
        Self {
            seen: [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]].map(|uv| spot(room, 0.008, uv)),
            to_window: seen,
            window,
            fit: [shape.min(1.0), (1.0 / shape).min(1.0)],
        }
    }

    /// Where a place on the monitor is in the window, in GUI pixels; none behind the camera.
    fn at(&self, [u, v]: [f32; 2]) -> Option<[f32; 2]> {
        let [origin, right, down, _] = self.seen;
        let clip = self.to_window * (origin + (right - origin) * u + (down - origin) * v).extend(1.0);
        (clip.w > 0.01).then(|| {
            let [x, y] = [clip.x / clip.w, clip.y / clip.w];
            [(x + 1.0) / 2.0 * self.window[0], (1.0 - y) / 2.0 * self.window[1]]
        })
    }

    /// Where a point of the game's screen shows in the window.
    fn place(&self, [x, y]: [f32; 2]) -> Option<[f32; 2]> {
        let [u, v] = [x / self.window[0], y / self.window[1]];
        self.at([(u - 0.5) * self.fit[0] + 0.5, (v - 0.5) * self.fit[1] + 0.5])
    }

    /// The point of the game's screen under a point of the window.
    pub fn under(&self, [x, y]: [f64; 2]) -> Option<[f64; 2]> {
        let ndc = [x / f64::from(self.window[0]) * 2.0 - 1.0, 1.0 - y / f64::from(self.window[1]) * 2.0];
        let back = self.to_window.as_dmat4().inverse();
        let [near, far] = [-1.0, 1.0].map(|z| back.project_point3(glam::DVec3::new(ndc[0], ndc[1], z)));
        let [origin, right, down, _] = self.seen.map(|p| p.as_dvec3());
        let (across, along) = (right - origin, down - origin);
        let normal = across.cross(along);
        let way = far - near;
        let t = (origin - near).dot(normal) / way.dot(normal);
        let hit = near + way * t - origin;
        let place = |axis: glam::DVec3, fit: f32, size: f32| {
            ((hit.dot(axis) / axis.length_squared() - 0.5) / f64::from(fit) + 0.5) * f64::from(size)
        };
        (t.is_finite() && t >= 0.0)
            .then(|| [place(across, self.fit[0], self.window[0]), place(along, self.fit[1], self.window[1])])
    }

    /// Lays everything a screen drew on the monitor, `power` of it showing. `scene` and
    /// `wallpaper` are the mod's own pictures: the screen begins after the first, and the second
    /// covers the whole monitor. What came after the wallpaper's second use is over the window.
    pub fn lay(&self, batch: &mut HudBatch, power: f32, scene: u32, wallpaper: u32) {
        let used = |handle: u32| batch.blends.iter().filter(move |b| b.1 == Blend::DynamicTexture(handle));
        let Some(first) = used(scene).next().map(|b| b.0.end) else { return };
        let covers = used(wallpaper).next().map(|b| b.0.clone());
        let last = used(wallpaper).nth(1).map_or(batch.vertices.len() as u32, |b| b.0.start);
        let (first, last) = (first as usize, last as usize);
        if first > last {
            return;
        }
        let [w, h] = self.window;
        for (i, v) in batch.vertices.iter_mut().enumerate().take(last).skip(first) {
            let to = match &covers {
                Some(c) if c.contains(&(i as u32)) => self.at([v.pos[0] / w, v.pos[1] / h]),
                _ => self.place(v.pos),
            };
            let shown = if to.is_some() { power } else { 0.0 };
            v.pos = to.unwrap_or_default();
            v.color = v.color & 0xFF_FFFF | ((((v.color >> 24) as f32 * shown).round() as u32) << 24);
        }
        let scale = batch.scale;
        for (range, blend) in &mut batch.blends {
            if (range.start as usize) < first || range.start as usize >= last {
                continue;
            }
            match blend {
                // Left, top, right and bottom as floats' bits, in GUI pixels.
                Blend::GuiFill(_, Some(clip)) | Blend::PackBlitClipped(_, clip) => {
                    *clip = self.bounds(clip.map(f32::from_bits)).map(f32::to_bits);
                }
                // Left, top, width and height in the window's own pixels.
                Blend::Depth(clip) | Blend::DepthGlint(clip) | Blend::DepthDynamicTexture(clip, ..) | Blend::DepthScene { clip, .. } => {
                    let [x, y, w, h] = clip.map(|c| c as f32 / scale);
                    let [x0, y0, x1, y1] = self.bounds([x, y, x + w, y + h]).map(|v| v * scale);
                    *clip = [x0.floor(), y0.floor(), x1.ceil() - x0.floor(), y1.ceil() - y0.floor()].map(|v| v as u32);
                }
                _ => {}
            }
        }
    }

    /// The box in the window round a box on the game's screen; empty when it is out of sight.
    fn bounds(&self, [x0, y0, x1, y1]: [f32; 4]) -> [f32; 4] {
        let corners = [[x0, y0], [x1, y0], [x0, y1], [x1, y1]].map(|p| self.place(p));
        if corners.iter().any(Option::is_none) {
            return [0.0; 4];
        }
        let edge = |axis: usize, pick: fn(f32, f32) -> f32| corners.iter().flatten().map(|c| c[axis]).reduce(pick);
        [edge(0, f32::min), edge(1, f32::min), edge(0, f32::max), edge(1, f32::max)].map(|v| v.unwrap_or(0.0).max(0.0))
    }
}

/// What the monitor does between frames.
#[derive(Default)]
pub struct Monitor {
    /// The game's options are open, and on it unless the player is looked at.
    pub used: bool,
    options: bool,
    /// From 0, only the clock, to 1, only the options.
    pub power: f32,
    /// The title screen was up, with nothing over it.
    title: bool,
    /// The minute and the wallpaper the clock shows.
    pub shows: (String, &'static str),
}

/// What the game shows outside a world.
#[derive(Clone, Copy, PartialEq)]
pub enum Open {
    Title,
    Options,
    /// Another screen over the title.
    Over,
    /// One of the title's own: worlds, servers.
    Other,
}

impl Open {
    pub fn now(game: &Game<'_>) -> Self {
        use crate::game::Screen;
        match game.screen {
            Screen::Options => Self::Options,
            Screen::Playing if matches!(game.title.as_ref().map(|t| &t.mode), Some(horizon_client::title::Mode::Main)) => Self::Title,
            Screen::Playing => Self::Other,
            _ => Self::Over,
        }
    }
}

impl Monitor {
    /// Options opened from the title go on the monitor, and so does what opens from them.
    pub fn watch(&mut self, open: Open, away: bool, dt: f32) {
        self.options = match open {
            Open::Title | Open::Other => false,
            Open::Options => (self.options || self.title) && config::read(|c| c.monitor_screens),
            Open::Over => self.options,
        };
        self.used = self.options && !away;
        self.title = open == Open::Title;
        let (goal, rate) = if self.used { (1.0, 2.2) } else { (0.0, 5.0) };
        self.power += (goal - self.power) * mth::ease(dt, rate);
    }
}

/// How the open screen lies on the monitor, and how much of it shows.
static LAID: Mutex<Option<(Screen, f32)>> = Mutex::new(None);
/// Where the mouse really is, in the window's own pixels.
static POINTER: Mutex<Option<PhysicalPosition<f64>>> = Mutex::new(None);

/// Lays the open screen this way from now on, and the mouse with it.
pub fn use_screen(game: &mut Game<'_>, laid: Option<(Screen, f32)>) {
    let before = std::mem::replace(&mut *LAID.lock().unwrap_or_else(|e| e.into_inner()), laid);
    let at = *POINTER.lock().unwrap_or_else(|e| e.into_inner());
    if (before.is_some() || laid.is_some() || thrown::is_up() || mod_dreamsmenu::on_options() || mod_dreamsmenu::title_shown())
        && let (Some(at), Some(metrics)) = (at, game.pointer_metrics())
    {
        game.cursor = metrics.project(on_monitor(at, metrics, laid));
    }
}

fn on_monitor(at: PhysicalPosition<f64>, metrics: GuiMetrics, laid: Option<(Screen, f32)>) -> PhysicalPosition<f64> {
    let [w, h] = metrics.screen.map(f64::from);
    let gui = [metrics.width, metrics.height].map(f64::from);
    let mut spot = [at.x / w * gui[0], at.y / h * gui[1]];
    mod_dreamsmenu::set_pointer(spot.map(|v| v as f32));
    if let Some((screen, _)) = laid {
        // Out of sight is out of every button's reach.
        spot = screen.under(spot).unwrap_or([-1.0e4; 2]);
    }
    mod_dreamsmenu::set_mouse(spot.map(|v| v as f32));
    if thrown::is_up() {
        let [x, y] = thrown::pointer(spot);
        return PhysicalPosition::new(x / gui[0] * w, y / gui[1] * h);
    }
    if laid.is_none() && !mod_dreamsmenu::on_options() && !mod_dreamsmenu::title_shown() {
        return at;
    }
    let [x, y] = kit::pointer(title::pointer(spot), gui);
    PhysicalPosition::new(x / gui[0] * w, y / gui[1] * h)
}

/// Says where the mouse really is.
pub fn set_pointer(at: PhysicalPosition<f64>) {
    *POINTER.lock().unwrap_or_else(|e| e.into_inner()) = Some(at);
}

/// Before the game hears of the mouse: moves it from the window to the monitor.
pub fn pointer(game: &Game<'_>, event: &mut WindowEvent) {
    let WindowEvent::CursorMoved { position, .. } = event else { return };
    set_pointer(*position);
    let laid = *LAID.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(metrics) = game.pointer_metrics() {
        *position = on_monitor(*position, metrics, laid);
    }
}

/// After a frame's screens are drawn: gives them the original's buttons and puts them on the monitor.
pub fn lay(game: &Game<'_>, batch: &mut HudBatch) {
    let handle = |name| game.dynamic_textures.lookup(name).map(|(handle, _)| handle);
    if let Some(scene) = handle(mod_dreamsmenu::SCENE).filter(|_| game.title.is_some()) {
        title::lay(batch, scene);
    }
    kit::dress(&game.gui.atlas, kit::wanted(game), game.title.as_ref(), batch);
    let laid = *LAID.lock().unwrap_or_else(|e| e.into_inner());
    if let (Some((screen, power)), Some(scene), Some(wallpaper)) =
        (laid, handle(mod_dreamsmenu::SCENE), handle(mod_dreamsmenu::WALLPAPER))
    {
        screen.lay(batch, power, scene, wallpaper);
    }
}
