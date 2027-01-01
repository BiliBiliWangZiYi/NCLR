//! Entities in normal play, taken with the crosshair: left chooses and drags, right opens a node's
//! window or brings the chosen ones to a block, middle gives a spawn item, the wheel nudges.
use super::hands::with;
use super::windows::{self, across};
use crate::api::{Cx, Overlay, Phase, Pointer, Ray};
use crate::tuning::entities as t;
use glam::DVec3;
use mod_api::{ClientHost, Flow};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

enum Act {
    Button(i32, bool),
    Wheel(i32),
    Key(char),
}
static ACTS: Mutex<Vec<Act>> = Mutex::new(Vec::new());
/// Something to take is under the crosshair; something is chosen; a part is held.
static OVER: AtomicBool = AtomicBool::new(false);
static CHOSEN: AtomicBool = AtomicBool::new(false);
static HELD: AtomicBool = AtomicBool::new(false);
static WAS_OPEN: AtomicBool = AtomicBool::new(false);
static DRAWS: AtomicBool = AtomicBool::new(false);
fn act(a: Act) {
    ACTS.lock().unwrap_or_else(|e| e.into_inner()).push(a);
}
fn free(host: &dyn ClientHost) -> bool {
    crate::ingame::on() && !crate::editor::is_open() && !crate::ingame::menu_open() && host.playing()
}
pub fn left_world() {
    [&OVER, &CHOSEN, &HELD, &DRAWS].iter().for_each(|f| f.store(false, Relaxed));
}
/// Before the game acts on it.
pub fn mouse(host: &mut dyn ClientHost, e: &mod_api::MouseButtonPreEvent) -> Flow {
    if button(host, e.button, e.pressed, e.cancelled) { Flow::Cancel } else { Flow::Continue }
}
/// True when the game is not to have it.
fn button(host: &dyn ClientHost, n: i32, pressed: bool, taken: bool) -> bool {
    let n = if n < 2 && crate::ingame::settings().swap_entity_clicks { 1 - n } else { n };
    if !pressed {
        // The game hears of every release.
        if n == 0 && HELD.swap(false, Relaxed) {
            act(Act::Button(0, false));
        }
        return false;
    }
    let ours = match n {
        0 | 1 => OVER.load(Relaxed) || CHOSEN.load(Relaxed),
        2 => OVER.load(Relaxed),
        _ => false,
    };
    if taken || !ours || !free(host) {
        return false;
    }
    HELD.store(n == 0, Relaxed);
    act(Act::Button(n, true));
    true
}
/// `/buildedit entity play ...`: what the hooks do, for tests.
pub fn command(words: &[&str], host: &dyn ClientHost) {
    let ours = match words {
        ["button", n, how] => button(host, n.parse().unwrap_or(0), *how == "down", false),
        ["wheel", n] => {
            act(Act::Wheel(n.parse().unwrap_or(1)));
            true
        }
        ["key", k] => {
            act(Act::Key(k.chars().next().unwrap_or(' ')));
            true
        }
        _ => false,
    };
    log::info!("entities: play {words:?} ours {ours}");
}
pub fn scrolled(host: &mut dyn ClientHost, e: &mod_api::MouseScrollingEvent) -> Flow {
    let by = e.accumulated[1].signum();
    if e.cancelled || by == 0 || !CHOSEN.load(Relaxed) || !free(host) {
        return Flow::Continue;
    }
    act(Act::Wheel(by));
    Flow::Cancel
}
/// True for a key that is meant for the chosen ones.
pub fn key(host: &dyn ClientHost, e: &mod_api::InputKeyEvent<'_>) -> bool {
    if e.action == mod_api::KeyAction::Release || !free(host) {
        return false;
    }
    let ctrl = e.modifiers & (2 | 8) != 0;
    let key = match e.layout_key.unwrap_or(e.key).trim_start_matches("key.keyboard.") {
        "c" if ctrl => 'c',
        "v" if ctrl => 'v',
        "z" if ctrl => 'z',
        "delete" | "backspace" => 'x',
        _ => return false,
    };
    if key != 'v' && !CHOSEN.load(Relaxed) {
        return false;
    }
    act(Act::Key(key));
    // Undoing itself is not ours.
    key != 'z'
}
/// Once a frame, before normal play's own acts.
pub fn frame(cx: &mut Cx<'_>) {
    let acts = std::mem::take(&mut *ACTS.lock().unwrap_or_else(|e| e.into_inner()));
    let host = cx.game.host();
    let on = free(host);
    let open_now = crate::editor::is_open();
    if WAS_OPEN.swap(open_now, Relaxed) && !open_now {
        // What was chosen in the editor would take the next click.
        with(|h| {
            h.keep(cx);
            h.chosen.clear();
        });
    }
    let host = cx.game.host();
    let Some(c) = host.camera().filter(|_| on) else {
        if !crate::editor::is_open() {
            with(|h| h.frame(cx, h.eye(), false, true));
        }
        left_world();
        return;
    };
    let m = host.modifiers();
    let modifiers = egui::Modifiers { shift: m.shift(), ctrl: m.control(), command: m.control() || m.super_key(), ..Default::default() };
    let ray = Ray { from: c.position, dir: crate::editor::camera::facing(c.yaw, c.pitch).to_array() };
    let hit = cx.game.ray(ray, t::REACH[1]);
    let at = |phase| Pointer { phase, ray, hit, modifiers };
    let mut open = None;
    with(|h| {
        h.frame(cx, c.position, true, true);
        for a in acts {
            match a {
                Act::Button(0, true) => {
                    if !h.take(&at(Phase::Press), cx) {
                        h.chosen.clear();
                    }
                }
                Act::Button(0, false) => _ = h.take(&at(Phase::Release), cx),
                Act::Button(1, true) => {
                    if h.other(&at(Phase::Press), cx) == Some(true) {
                        open = Some(windows::EDIT);
                    }
                }
                Act::Button(2, true) => {
                    if let Some(s) = h.node().and_then(|n| h.seen().into_iter().find(|s| s.uuid == n)) {
                        windows::spawn_item(cx, &s);
                    }
                }
                Act::Wheel(by) => {
                    let dir = DVec3::from(ray.dir);
                    let along = if dir.y.abs() > 0.7 { DVec3::Y * dir.y.signum() } else { across(c.yaw).0 };
                    h.nudge(cx, along * f64::from(by) * t::STEP);
                }
                Act::Key('c') => _ = h.copy(),
                Act::Key('v') => _ = h.paste(cx),
                Act::Key('x') => h.remove(cx),
                Act::Key(_) => h.keep(cx),
                Act::Button(..) => {}
            }
        }
        _ = h.take(&at(if HELD.load(Relaxed) { Phase::Drag } else { Phase::Hover }), cx);
        OVER.store(h.node().is_some() || h.on_gizmo(), Relaxed);
        CHOSEN.store(!h.chosen.is_empty(), Relaxed);
    });
    if let Some(w) = open {
        show(w);
    }
}
/// Opens the editor with the entities tool and a window.
pub fn show(window: &'static str) {
    crate::editor::command("open");
    windows::show(window);
}
/// While the editor is shut.
pub fn overlay(out: &mut Overlay) -> bool {
    let before = out.lines.len();
    if crate::ingame::on() {
        with(|h| h.draw(out));
    }
    DRAWS.store(out.lines.len() > before, Relaxed);
    drawing()
}
pub fn drawing() -> bool {
    DRAWS.load(Relaxed)
}
