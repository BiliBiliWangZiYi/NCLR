// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! What is seen as a world is come into and left.
mod arrival;
pub mod cine;
mod cubes;
mod leaving;
mod terrain;
pub mod thrown;
mod track;

pub use track::Kind;

use crate::{config, loading, tips::{self, Tip}};
use arrival::Arrival;
use cine::{Pose, V3};
use cubes::Cubes;
use leaving::Leaving;
use terrain::World;
use mod_api::{CameraType, ClientHost, DrawContext, SoundPlay, WorldDrawContext, WorldRenderView};
use std::{collections::HashSet, sync::{Mutex, MutexGuard}, time::Instant};

/// The player stands for so many ticks before the arrival starts.
const STAND: u32 = 10;
/// Someone who is in the air for so many never lands.
const NEVER_LANDS: u32 = 200;
/// A world so young was just made.
const NEW_WORLD: i64 = 600;

enum Scene {
    Arrival(Arrival),
    Leaving(Leaving),
}

/// Waits until the player is somewhere the camera can fly to.
#[derive(Clone, Copy, Default)]
struct Pending {
    /// Whether the world is someone else's.
    server: bool,
    at: Option<V3>,
    /// For how many ticks the player stood, and was in the air.
    stood: u32,
    flew: u32,
}

impl Pending {
    /// A tick later. In the player's own world hovering is as good as standing: someone who left
    /// while flying, in a boat or on a ladder comes back to where they were.
    fn tick(&mut self, at: V3, stands: bool) {
        let hovers = !self.server && self.at.is_some_and(|last| (at - last).length() < 1e-3);
        self.at = Some(at);
        if stands || hovers { self.stood += 1 } else { self.flew += 1 }
    }
}

#[derive(Default)]
struct State {
    scene: Option<Scene>,
    /// An arrival that still has to start.
    pending: Option<Pending>,
    /// The camera as the game has it.
    seen: Pose,
    /// The keys pressed since the scene began that are still down.
    held: Option<HashSet<String>>,
    frame: Option<Instant>,
    /// Another window has the focus, or a screen is over the world.
    away: bool,
}

impl State {
    /// The seconds since it was last asked.
    fn pass(&mut self) -> f32 {
        let now = Instant::now();
        self.frame.replace(now).map_or(0.0, |last| (now - last).as_secs_f32().min(0.1))
    }

    fn begin(&mut self, scene: Option<Scene>) {
        self.scene = scene;
        self.let_keys_go();
    }

    fn arrival_waits(&self) -> bool {
        self.away && (self.pending.is_some() || matches!(self.scene, Some(Scene::Arrival(_))))
    }

    fn drop_arrival(&mut self) {
        self.pending = None;
        if matches!(self.scene, Some(Scene::Arrival(_))) {
            self.scene = None;
        }
    }

    fn let_keys_go(&mut self) {
        self.held.get_or_insert_default().clear();
    }
}

static STATE: Mutex<State> = Mutex::new(State { scene: None, pending: None, seen: START, held: None, frame: None, away: false });
const START: Pose = Pose { at: V3::new(0.0, 0.0, 0.0), yaw: 0.0, pitch: 0.0, roll: 0.0, fov: 70.0 };

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// A world was loaded; `server` if it is someone else's.
pub fn joined(server: bool) {
    let mut state = state();
    state.scene = None;
    state.pending = config::read(|c| c.enabled && c.arrival_cutscene).then_some(Pending { server, ..Pending::default() });
}

/// Tells whether the player looks at something else than the world. An arrival waits for them.
pub fn set_away(away: bool) {
    state().away = away;
}

/// Nobody arrives any more: they are dead, or not in a world.
pub fn drop_arrival() {
    state().drop_arrival();
}

/// Whether the arrival waits for the player to come back.
pub fn waits() -> bool {
    state().arrival_waits()
}

/// Whether an arrival is still to start, and whether it has.
pub fn arrives() -> [bool; 2] {
    let state = state();
    [state.pending.is_some(), matches!(state.scene, Some(Scene::Arrival(_)))]
}

/// Asked to leave the world. True if the scene for it goes on first: `take_quit` then tells when
/// to ask again. `plain` if the player can't be shown.
pub fn leave(plain: bool) -> bool {
    if !config::read(|c| c.enabled && c.exit_cutscene) {
        return false;
    }
    let mut state = state();
    if let Some(Scene::Leaving(leaving)) = &state.scene {
        return leaving.in_world();
    }
    state.pending = None;
    let leaving = Leaving::new(state.seen, plain);
    state.begin(Some(Scene::Leaving(leaving)));
    true
}

pub fn take_quit() -> bool {
    match &mut state().scene {
        Some(Scene::Leaving(leaving)) => leaving.take_quit(),
        _ => false,
    }
}

/// The world couldn't be closed: the player is back in it.
pub fn let_go() {
    state().scene = None;
}

/// Whether the scene for leaving a world goes on.
pub fn leaves() -> bool {
    matches!(state().scene, Some(Scene::Leaving(_)))
}

/// The menu's scene was drawn.
pub fn menu_frame() {
    if let Some(Scene::Leaving(leaving)) = &mut state().scene {
        leaving.menu_frame();
    }
}

/// Counts the ticks until the arrival can start.
pub fn tick(host: &dyn ClientHost) {
    let mut state = state();
    let Some(mut pending) = state.pending.filter(|_| !state.away) else { return };
    let Some(player) = host.local_player() else { return };
    let (Some(level), Some(at)) = (host.client_session().client_level(), feet(host)) else { return };
    let stands = World { host, level, fallback: 0.0 }.stands(at) || player.entity().is_in_water(host) == Some(true);
    pending.tick(at, stands);
    state.pending = (pending.flew < NEVER_LANDS && health(host) > 0.0).then_some(pending);
    if pending.stood >= STAND && state.pending.take().is_some() {
        let new = host.clock().is_some_and(|clock| clock.game_time < NEW_WORLD);
        let kind = if pending.server { Kind::Server } else if new { Kind::New } else { Kind::Again };
        // The flight ends in the player's eyes.
        host.set_camera_type(CameraType::FirstPerson);
        state.begin(Arrival::new(host, kind).map(Scene::Arrival));
    }
}

/// Moves what plays on, before the frame is drawn.
pub fn frame(host: &mut dyn ClientHost) {
    let mut state = state();
    let dt = state.pass();
    // The game never hears that a key went up while another window had the keyboard, as Alt does
    // after Alt+Tab.
    if !host.window_focused() {
        state.let_keys_go();
    }
    let held = state.held.as_ref().is_some_and(|keys| !keys.is_empty());
    let (fov, away) = (state.seen.fov, state.away);
    let done = match &mut state.scene {
        Some(Scene::Arrival(_)) if away => return,
        Some(Scene::Arrival(arrival)) => {
            arrival.fov = fov;
            arrival.update(host, dt, loading::covers_world(), held);
            let done = arrival.done();
            if done {
                tips::show(Tip::Cutscene);
            }
            done
        }
        Some(Scene::Leaving(leaving)) => {
            leaving.update(host, dt);
            leaving.done()
        }
        None => return,
    };
    if done {
        state.scene = None;
    }
}

impl Scene {
    fn pose(&self) -> Option<Pose> {
        match self {
            Self::Arrival(arrival) => arrival.pose(),
            Self::Leaving(leaving) => leaving.pose(),
        }
    }

    fn holds(&self) -> bool {
        match self {
            Self::Arrival(arrival) => arrival.holds(),
            Self::Leaving(leaving) => leaving.in_world(),
        }
    }
}

/// Where the camera is to be instead of where the game has it.
fn camera(keep: impl FnOnce(&mut Pose)) -> Option<Pose> {
    let mut state = state();
    keep(&mut state.seen);
    state.scene.as_ref().and_then(Scene::pose)
}

pub fn place(at: &mut [f64; 3], yaw: &mut f32, pitch: &mut f32) {
    if let Some(pose) = camera(|seen| (seen.at, seen.yaw, seen.pitch) = (V3(*at), *yaw, *pitch)) {
        (*at, *yaw, *pitch) = (pose.at.0, pose.yaw, pose.pitch);
    }
}

pub fn fov(degrees: &mut f32) {
    if let Some(pose) = camera(|seen| seen.fov = *degrees) {
        *degrees = pose.fov;
    }
}

pub fn roll(degrees: &mut f32) {
    if let Some(pose) = camera(|_| ()) {
        *degrees = pose.roll;
    }
}

/// Whether the camera is out of the player's head.
pub fn detached() -> bool {
    state().scene.as_ref().is_some_and(|scene| scene.pose().is_some())
}

/// Whether the player can't act, and has no HUD.
pub fn holds() -> bool {
    state().scene.as_ref().is_some_and(Scene::holds)
}

/// Whether keys and the mouse do nothing: not over the pause menu, while the arrival waits.
pub fn takes_input() -> bool {
    let state = state();
    !state.arrival_waits() && state.scene.as_ref().is_some_and(Scene::holds)
}

pub fn hides_player() -> bool {
    match &state().scene {
        Some(Scene::Arrival(arrival)) => arrival.hides_player(),
        Some(Scene::Leaving(leaving)) => leaving.hides_player(),
        None => false,
    }
}

/// A key or a button of the mouse goes down or up. Only those that go down during a scene count.
pub fn key(name: &str, down: bool) {
    let mut state = state();
    if down && (state.scene.is_none() || state.arrival_waits() || matches!(name, "key.keyboard.f2" | "key.keyboard.f11")) {
        return;
    }
    let held = state.held.get_or_insert_default();
    if !down {
        held.remove(name);
        return;
    }
    if held.insert(name.to_owned())
        && let Some(Scene::Leaving(leaving)) = &mut state.scene
    {
        leaving.press();
    }
}

/// Whether a screen of that name stays closed. Any other ends the arrival, as it has to be seen.
pub fn keeps_closed(screen: &str) -> bool {
    let mut state = state();
    let away = state.away;
    let Some(scene) = &mut state.scene else { return false };
    // The game pauses when its window loses the focus, and the arrival goes on after that.
    if away && matches!(scene, Scene::Arrival(_)) {
        return false;
    }
    if !scene.holds() || matches!(screen, "" | "playing" | "none" | "level_loading") {
        return false;
    }
    if matches!(screen, "pause" | "inventory" | "creative" | "chat" | "advancements" | "social" | "social_interactions") {
        return true;
    }
    if let Scene::Arrival(arrival) = scene {
        arrival.abort();
    }
    false
}

pub fn draw_world(out: &mut dyn WorldDrawContext, view: &WorldRenderView) {
    let state = state();
    let Some(scene) = &state.scene else { return };
    let mut cubes = Cubes::new(V3(view.camera));
    match scene {
        Scene::Arrival(arrival) => arrival.draw_world(&mut cubes),
        Scene::Leaving(leaving) => leaving.draw_world(&mut cubes),
    }
    cubes.draw(out);
}

pub fn draw_over(out: &mut dyn DrawContext) {
    match &state().scene {
        Some(Scene::Arrival(arrival)) => arrival.draw_over(out),
        Some(Scene::Leaving(leaving)) => leaving.draw_over(out),
        None => {}
    }
}

/// The screen while the game saves the world that is left. False if nothing plays. The game has
/// no other frames then.
pub fn draw_saving(host: &dyn ClientHost, out: &mut dyn DrawContext) -> bool {
    let mut state = state();
    let dt = state.pass();
    let Some(Scene::Leaving(leaving)) = &mut state.scene else { return false };
    leaving.update(host, dt);
    leaving.draw_over(out);
    true
}

/// Fills the whole screen.
fn cover(out: &mut dyn DrawContext, alpha: f32, rgb: u32) {
    if alpha > 0.002 {
        let [w, h] = out.size();
        out.fill([0.0, 0.0, w, h], ((alpha.min(1.0) * 255.0) as u32) << 24 | rgb);
    }
}

fn feet(host: &dyn ClientHost) -> Option<V3> {
    host.local_player()?.entity().position(host).map(V3)
}

fn eye(host: &dyn ClientHost) -> Option<V3> {
    let height = host.local_player()?.entity().eye_height(host).unwrap_or(1.62);
    feet(host).map(|feet| feet.up(height))
}

fn rotation(host: &dyn ClientHost) -> Option<[f32; 2]> {
    host.local_player()?.entity().rotation(host)
}

/// The player's hearts, the golden ones too.
fn health(host: &dyn ClientHost) -> f32 {
    let living = host.local_player().and_then(|player| host.living(player.entity()));
    living.map_or(0.0, |living| living.health(host).unwrap_or(0.0) + living.absorption(host).unwrap_or(0.0))
}

fn face(host: &mut dyn ClientHost, yaw: f32, pitch: f32) {
    if let Err(e) = host.set_local_rotation(yaw, pitch) {
        eprintln!("dreamsmenu: the player can't be turned: {e:?}");
    }
}

fn play(host: &dyn ClientHost, sound: &str, volume: f32, pitch: f32) {
    host.play_local_sound(&SoundPlay::ui(&format!("minecraft:{sound}")).with_volume(volume).with_pitch(pitch), 0);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(server: bool, places: impl Iterator<Item = f64>) -> Pending {
        let mut pending = Pending { server, ..Pending::default() };
        places.for_each(|y| pending.tick(V3::new(0.0, y, 0.0), false));
        pending
    }

    #[test]
    fn hovering_is_enough_in_an_own_world() {
        let hovers = || std::iter::repeat_n(90.0, STAND as usize + 1);
        assert!(after(false, hovers()).stood >= STAND);
        assert_eq!(after(true, hovers()).stood, 0);
    }

    #[test]
    fn someone_who_falls_has_to_land() {
        assert_eq!(after(false, (0..20).map(|i| 90.0 - f64::from(i))).stood, 0);
    }

    #[test]
    fn a_key_from_before_the_scene_skips_nothing() {
        key("key.keyboard.left.alt", true);
        assert!(state().held.as_ref().is_none_or(HashSet::is_empty));
        state().begin(Some(Scene::Leaving(Leaving::new(START, true))));
        key("key.keyboard.f2", true);
        assert!(state().held.as_ref().is_some_and(HashSet::is_empty));
        key("key.keyboard.w", true);
        assert_eq!(state().held.as_ref().map(HashSet::len), Some(1));
        state().begin(None);
        assert!(state().held.as_ref().is_some_and(HashSet::is_empty));
    }

    #[test]
    fn someone_dead_does_not_arrive() {
        let mut state = State { scene: None, pending: Some(Pending::default()), seen: START, held: None, frame: None, away: true };
        state.drop_arrival();
        assert!(!state.arrival_waits() && state.pending.is_none());
        state.scene = Some(Scene::Leaving(Leaving::new(START, true)));
        state.drop_arrival();
        assert!(state.scene.is_some());
    }

    #[test]
    fn the_scene_for_leaving_waits_for_nobody() {
        let mut state = State { scene: None, pending: None, seen: START, held: None, frame: None, away: true };
        assert!(!state.arrival_waits());
        state.scene = Some(Scene::Leaving(Leaving::new(START, true)));
        assert!(!state.arrival_waits());
        (state.scene, state.pending) = (None, Some(Pending::default()));
        assert!(state.arrival_waits());
        state.away = false;
        assert!(!state.arrival_waits());
    }
}
