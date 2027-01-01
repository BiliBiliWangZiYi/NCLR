//! The mod's client: the server's messages and which of its screens is shown.

pub mod data;
pub mod dialogs;
pub mod glow;
pub mod list;
pub mod poses;
pub mod presets;
pub mod send;
pub mod stand;
pub mod state;
pub mod widgets;

use std::cell::{Cell, RefCell};
use std::sync::{Mutex, PoisonError};

use cloth::gfx::{Cx, Gfx, KeyEvent, MouseEvent};
use mod_api::{ClientHost, DrawContext, Flow, IPayloadContext, IPayloadHandler, PayloadBytes, PayloadHandleError, Text};

use crate::config::MOD_ID;
use crate::net::{self, In};

/// The server's three messages, kept until a tick can act on them.
static INBOX: Mutex<Vec<(&'static str, Vec<u8>)>> = Mutex::new(Vec::new());

pub struct Receive(pub &'static str);

impl IPayloadHandler for Receive {
    fn handle(&self, payload: PayloadBytes, _context: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        INBOX.lock().unwrap_or_else(PoisonError::into_inner).push((self.0, payload.0));
        Ok(())
    }
}

enum View {
    Stand,
    Poses(poses::PosesScreen),
    Save(dialogs::SaveScreen),
    Delete(dialogs::DeleteScreen),
    Glow(glow::GlowScreen),
}

struct Session {
    stand: stand::StandScreen,
    view: View,
    closing: bool,
}

thread_local! {
    static SESSION: RefCell<Option<Session>> = const { RefCell::new(None) };
}

/// Whether the mod screen that is open is one of the armor stand's.
pub fn is_open(host: &dyn ClientHost) -> bool {
    host.mod_screen() == Some(MOD_ID) && SESSION.with_borrow(Option::is_some)
}

fn cx(host: &dyn ClientHost, size: [f32; 2]) -> Cx<'_> {
    Cx { host, width: size[0] as i32, height: size[1] as i32 }
}

/// The size of the last frame drawn, for the input that follows it.
static SIZE: Mutex<[f32; 2]> = Mutex::new([320.0, 240.0]);

fn size() -> [f32; 2] {
    *SIZE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The server's messages, in the order it sent them.
pub fn receive(host: &mut dyn ClientHost) {
    let messages = std::mem::take(&mut *INBOX.lock().unwrap_or_else(PoisonError::into_inner));
    for (kind, bytes) in messages {
        let _ = apply(host, kind, In(&bytes));
    }
}

fn apply(host: &mut dyn ClientHost, kind: &str, mut packet: In) -> Option<()> {
    match kind {
        net::LOCKED => {
            let (id, locked) = (packet.int()?, packet.boolean()?);
            state::set_locked(id as u32, locked);
        }
        net::SCREEN => {
            let id = packet.int()? as u32;
            let disabled = packet.strings()?;
            let (min, max) = (packet.double()?, packet.double()?);
            let stand = state::stand(id)?;
            let screen = stand::StandScreen::new(&cx(host, size()), stand, disabled, min, max);
            SESSION.set(Some(Session { stand: screen, view: View::Stand, closing: false }));
            if !host.mod_screen_open(MOD_ID) {
                SESSION.set(None);
            }
        }
        net::SYNC_GROUP => {
            let count = packet.var_int()?;
            let mut stands = Vec::new();
            for _ in 0..count {
                stands.push((packet.uuid()?, packet.strings()?));
            }
            state::groups::sync(stands);
        }
        _ => {}
    }
    Some(())
}

/// What needs a writable host: the stand's look, the overlay line, closing.
pub fn frame(host: &mut dyn ClientHost) {
    if let Some(text) = state::take_overlay() {
        let _ = host.show_action_bar(text);
    }
    if let Some((yaw, pitch)) = state::take_look() {
        let _ = host.set_local_rotation(yaw, pitch);
    }
    if SESSION.with_borrow(|s| s.as_ref().is_some_and(|s| s.closing)) {
        SESSION.set(None);
        host.mod_screen_close(MOD_ID);
    }
}

pub fn closed() {
    SESSION.set(None);
}

pub fn render(host: &dyn ClientHost, draw: &mut dyn DrawContext, mouse: [f32; 2]) {
    let size = draw.size();
    *SIZE.lock().unwrap_or_else(PoisonError::into_inner) = size;
    let cx = cx(host, size);
    let (tooltip, hover, lines) = (Cell::new(None), Cell::new(None), Cell::new(None));
    let mut g = Gfx {
        cx: &cx,
        draw,
        mouse_x: mouse[0] as i32,
        mouse_y: mouse[1] as i32,
        a: 1.0,
        tooltip: &tooltip,
        hover: &hover,
        lines: &lines,
        list: (0, cx.height),
    };
    SESSION.with_borrow_mut(|session| {
        let Some(s) = session else { return };
        let mut hovered: Option<Text> = None;
        match &mut s.view {
            View::Stand => {
                s.stand.resize(g.cx, g.cx.width, g.cx.height);
                s.stand.render(&mut g, &mut hovered);
            }
            View::Poses(screen) => screen.render(&mut g, &mut hovered),
            View::Save(screen) => screen.render(&mut g, &mut hovered),
            View::Delete(screen) => screen.render(&mut g, &mut hovered),
            View::Glow(screen) => screen.render(&mut g, &mut hovered, &s.stand.group),
        }
        if let Some(text) = hovered {
            widgets::tooltip(&mut g, &text);
        }
    });
}

impl Session {
    /// `setScreenAndShow(parentScreen)`: `init` builds the pose screen's widgets again.
    fn back(&mut self) {
        self.view = View::Stand;
        self.stand.reset();
    }

    fn stand_nav(&mut self, cx: &Cx, nav: stand::Nav) {
        match nav {
            stand::Nav::Stay => {}
            stand::Nav::Poses => self.view = View::Poses(poses::PosesScreen::new(cx)),
            stand::Nav::Save => self.view = View::Save(dialogs::SaveScreen::new(&mut self.stand)),
            stand::Nav::Glow { groups } => self.view = View::Glow(glow::GlowScreen::new(cx, groups)),
            stand::Nav::Close => self.closing = true,
        }
    }

    fn poses_nav(&mut self, nav: poses::Nav) {
        match nav {
            poses::Nav::Stay => {}
            poses::Nav::Back => self.back(),
            poses::Nav::Delete(pose) => self.view = View::Delete(dialogs::DeleteScreen { pose }),
        }
    }

    fn dialog_nav(&mut self, nav: dialogs::Nav) {
        match nav {
            dialogs::Nav::Stay => {}
            dialogs::Nav::Back => self.back(),
            dialogs::Nav::Close => self.closing = true,
        }
    }

    fn glow_nav(&mut self, cx: &Cx, nav: glow::Nav) {
        match nav {
            glow::Nav::Stay => {}
            glow::Nav::Back => self.back(),
            glow::Nav::Pose { stand, group } => {
                let old = &self.stand;
                let mut screen =
                    stand::StandScreen::new(cx, stand, old.disabled.clone(), old.min_scale, old.max_scale);
                if !group.is_empty() {
                    screen.set_group(&group);
                }
                self.stand = screen;
                self.view = View::Stand;
            }
        }
    }
}

/// An input hook: `Cancel` while one of the screens is open, so the game never acts on the input.
fn input(host: &dyn ClientHost, f: impl FnOnce(&mut Session, &Cx)) -> Flow {
    if host.mod_screen() != Some(MOD_ID) {
        return Flow::Continue;
    }
    let cx = cx(host, size());
    SESSION.with_borrow_mut(|session| match session {
        Some(s) => {
            if !s.closing {
                f(s, &cx);
            }
            Flow::Cancel
        }
        None => Flow::Continue,
    })
}

pub fn mouse_clicked(host: &dyn ClientHost, e: MouseEvent) -> Flow {
    input(host, |s, cx| match &mut s.view {
        View::Stand => {
            let nav = s.stand.mouse_clicked(cx, &e);
            s.stand_nav(cx, nav);
        }
        View::Poses(screen) => {
            let nav = screen.mouse_clicked(cx, &e, &mut s.stand);
            s.poses_nav(nav);
        }
        View::Save(screen) => {
            let nav = screen.mouse_clicked(cx, &e, &mut s.stand);
            s.dialog_nav(nav);
        }
        View::Delete(screen) => {
            let nav = screen.mouse_clicked(cx, &e);
            s.dialog_nav(nav);
        }
        View::Glow(screen) => {
            let nav = screen.mouse_clicked(cx, &e, &mut s.stand);
            s.glow_nav(cx, nav);
        }
    })
}

pub fn mouse_released(host: &dyn ClientHost) -> Flow {
    input(host, |s, _| match &mut s.view {
        View::Poses(screen) => screen.mouse_released(),
        View::Glow(screen) => screen.mouse_released(),
        _ => {}
    })
}

pub fn mouse_dragged(host: &dyn ClientHost, e: MouseEvent, drag_y: f64) -> Flow {
    input(host, |s, cx| match &mut s.view {
        View::Stand => s.stand.mouse_dragged(cx, &e),
        View::Poses(screen) => screen.mouse_dragged(cx, &e, drag_y),
        View::Glow(screen) => screen.mouse_dragged(cx, &e, drag_y),
        _ => {}
    })
}

pub fn mouse_scrolled(host: &dyn ClientHost, x: f64, y: f64, amount: f64) -> Flow {
    input(host, |s, cx| match &mut s.view {
        View::Stand => s.stand.mouse_scrolled(cx, amount),
        View::Poses(screen) => screen.mouse_scrolled(x, y, amount),
        View::Glow(screen) => screen.mouse_scrolled(x, y, amount),
        _ => {}
    })
}

pub fn key_pressed(host: &dyn ClientHost, key: &str, modifiers: u32) -> Flow {
    let e = KeyEvent { key, modifiers };
    input(host, |s, cx| match &mut s.view {
        View::Stand => {
            let nav = s.stand.key_pressed(cx, &e);
            s.stand_nav(cx, nav);
        }
        View::Poses(screen) => {
            let nav = screen.key_pressed(cx, &e);
            s.poses_nav(nav);
        }
        View::Save(screen) => {
            let nav = screen.key_pressed(cx, &e);
            s.dialog_nav(nav);
        }
        // `DeletePoseScreen` has only Escape, which closes everything.
        View::Delete(_) => {
            if e.name() == "escape" {
                s.closing = true;
            }
        }
        View::Glow(screen) => {
            let nav = screen.key_pressed(cx, &e);
            s.glow_nav(cx, nav);
        }
    })
}

pub fn char_typed(host: &dyn ClientHost, c: char) -> Flow {
    input(host, |s, cx| match &mut s.view {
        View::Stand => s.stand.char_typed(cx, c),
        View::Poses(screen) => screen.char_typed(cx, c),
        View::Save(screen) => screen.char_typed(cx, c),
        View::Glow(screen) => screen.char_typed(cx, c),
        View::Delete(_) => {}
    })
}
