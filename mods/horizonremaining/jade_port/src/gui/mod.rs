//! Jade's screens: which one is open, `ConfirmScreen` and `PinScreen`.
mod edit;
mod gfx;
mod home;
mod list;
mod options;
mod scroll;

use crate::overlay::{self, Over};
use crate::text::tr;
use gfx::{Cx, Dim, Gfx, KeyEvent, LINE_HEIGHT, MouseEvent};
use home::Home;
use list::Act;
use mod_api::*;
use options::Options;
use std::cell::RefCell;

/// Where a click or key leads.
pub enum Goto {
    Stay,
    Home,
    Close,
    Child(options::Which),
    Confirm(Confirm),
}

/// What waits for a hook that may change the game.
pub enum Todo {
    Key(usize, String),
    Open(String),
    /// `JadeClient.pleaseWait` at that time.
    PleaseWait(i64),
}

/// `ConfirmScreen`; `act` is what its answer goes to.
pub struct Confirm {
    title: Text,
    message: Text,
    yes: Text,
    no: Text,
    act: Act,
    focus: Option<bool>,
}

impl Confirm {
    /// Title, message lines and the two buttons.
    fn layout(&self, cx: &Cx) -> ([i32; 2], Vec<Text>, i32, [Dim; 2]) {
        let mut lines = cx.split(&self.message, cx.width - 50);
        lines.truncate(15);
        let mh = lines.len() as i32 * LINE_HEIGHT;
        let mw = lines.iter().map(|l| cx.width(l)).max().unwrap_or(0);
        let tw = cx.width(&self.title);
        let w = tw.max(mw).max(304);
        let top = (cx.height - (9 + 8 + mh + 8 + 36)) / 2;
        let left = (cx.width - w) / 2;
        let message = top + 9 + 8;
        let (bx, by) = (left + (w - 304) / 2, message + mh + 8 + 16);
        let title = [left + (w - tw) / 2, top];
        (title, lines, message, [Dim::new(bx, by, 150, 20), Dim::new(bx + 154, by, 150, 20)])
    }
    fn render(&self, g: &mut Gfx, keyboard: bool) {
        let (title, lines, y, [yes, no]) = self.layout(g.cx);
        g.text(&self.title, title[0], title[1], 0xFFFF_FFFF);
        for (i, l) in lines.iter().enumerate() {
            g.centered_text(l, g.cx.width / 2, y + i as i32 * LINE_HEIGHT, 0xFFFF_FFFF);
        }
        list::button(g, yes, &self.yes, true, keyboard && self.focus == Some(true));
        list::button(g, no, &self.no, true, keyboard && self.focus == Some(false));
    }
}

struct Gui {
    home: Home,
    child: Option<Options>,
    confirm: Option<Confirm>,
    pin: bool,
    /// Opened from the mod's entry in Options > Mods.
    from_mods: bool,
    todo: Vec<Todo>,
    close: bool,
    mouse: [f64; 2],
    keyboard: bool,
}

thread_local!(static GUI: RefCell<Option<Gui>> = const { RefCell::new(None) });

fn open(host: &dyn ClientHost, pin: bool, from_mods: bool) {
    let paper = host.item_key(&Identifier::from_parts("minecraft", "paper").expect("a valid id"));
    let icon = paper.and_then(|k| ItemStack::new(k, 1));
    // `maybeLowVisionUser`; no accessibility mod exists for Horizon.
    let low_vision = crate::state::cfg().accessibility.should_enable_tts();
    let home = Home::new(host, low_vision, icon);
    let gui = Gui {
        home,
        child: None,
        confirm: None,
        pin,
        from_mods,
        todo: Vec::new(),
        close: false,
        mouse: [0.0, 0.0],
        keyboard: false,
    };
    GUI.set(Some(gui));
}

/// The config key and `/jadec config`: the config is read again first.
pub fn open_config(host: &mut dyn ClientHost) {
    crate::invalidate_config();
    if host.mod_screen_open(crate::MOD) {
        open(host, false, false);
    }
}

/// `/jadec pin`.
pub fn open_pin(host: &mut dyn ClientHost) {
    if host.mod_screen_open(crate::MOD) {
        open(host, true, false);
    }
}

/// Opens one of them next frame: the chat screen is still open while its command runs.
pub fn ask(pin: bool) {
    ASKED.set(Some(pin));
}

/// The mod's entry in Options > Mods; called from the game (`src/mixin/open_config.rs`).
pub fn opened_from_mods() {
    GUI.set(None);
    FROM_MODS.set(true);
}

thread_local!(static FROM_MODS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });

/// Whether the closing screen goes back to Options > Mods (`src/mixin/close_config.rs`).
pub fn leave_to_mods() -> bool {
    GUI.take().is_some_and(|g| g.from_mods)
}

/// `isPauseScreen`: all of them but the pinned overlay.
pub fn pauses() -> bool {
    GUI.with_borrow(|g| g.as_ref().is_some_and(|g| !g.pin))
}

pub fn closed() {
    let _ = GUI.try_with(|g| g.try_borrow_mut().map(|mut g| *g = None));
    overlay::with(|o| o.over = Over::Nothing);
}

/// The background and frame of a tooltip with its lines, at a fixed place.
fn tooltip(g: &mut Gfx, lines: &[Text], x: i32, y: i32, [w, h]: [i32; 2]) {
    for sprite in ["tooltip/background", "tooltip/frame"] {
        g.blit_sprite(sprite, x - 12, y - 12, w + 24, h + 24);
    }
    let mut at = y;
    for (i, l) in lines.iter().enumerate() {
        g.text(l, x, at, 0xFFFF_FFFF);
        at += if i == 0 { 12 } else { 10 };
    }
}

/// `Blaze3D.openPath`.
fn open_file(path: &std::path::Path) {
    let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let mut command = if cfg!(target_os = "macos") {
        std::process::Command::new("open")
    } else if cfg!(windows) {
        std::process::Command::new("explorer")
    } else {
        std::process::Command::new("xdg-open")
    };
    match command.arg(path).spawn() {
        Ok(mut child) => {
            std::thread::spawn(move || child.wait());
        }
        Err(e) => log::error!("Couldn't open the file: {e}"),
    }
}

impl Gui {
    fn go(&mut self, cx: &Cx, to: Goto) {
        match to {
            Goto::Stay => {}
            Goto::Home => {
                self.child = None;
                self.home.init();
                self.home.keyboard = false;
            }
            Goto::Child(w) => self.child = Some(Options::new(cx, w)),
            Goto::Confirm(c) => self.confirm = Some(c),
            Goto::Close => {
                // `HomeConfigScreen.onClose`.
                crate::save();
                crate::load_hide_lists(cx.host);
                self.close = true;
            }
        }
    }
    fn answer(&mut self, cx: &Cx, yes: bool) {
        let Some(c) = self.confirm.take() else { return };
        if let Some(o) = &mut self.child {
            o.confirmed(cx, c.act, yes, &mut self.todo);
        }
    }
    fn render(&mut self, g: &mut Gfx, in_world: bool) {
        if let Some(c) = &self.confirm {
            return c.render(g, self.keyboard);
        }
        match &mut self.child {
            Some(o) => o.render(g, in_world),
            None => self.home.render(g),
        }
    }
    fn clicked(&mut self, cx: &Cx, e: &MouseEvent) {
        self.keyboard = false;
        if self.pin {
            return;
        }
        if let Some(c) = &self.confirm {
            let (.., buttons) = c.layout(cx);
            if let Some(i) = buttons.iter().position(|b| b.contains(e.x, e.y)).filter(|_| e.button == 0) {
                cx.play_down_sound();
                self.answer(cx, i == 0);
            }
            return;
        }
        let to = match &mut self.child {
            Some(o) => o.mouse_clicked(cx, e, &mut self.todo),
            None => self.home.mouse_clicked(cx, e, &mut self.todo),
        };
        self.go(cx, to);
    }
    fn key(&mut self, cx: &Cx, e: &KeyEvent) {
        if self.pin {
            if e.is_copy() {
                self.copy(cx);
            }
            self.close |= e.name() == "escape";
            return;
        }
        if let Some(c) = &mut self.confirm {
            match e.name() {
                "escape" => self.answer(cx, false),
                "tab" | "left" | "right" => {
                    self.keyboard = true;
                    c.focus = Some(!c.focus.unwrap_or(false));
                }
                _ if e.is_selection() => {
                    if let Some(yes) = c.focus {
                        cx.play_down_sound();
                        self.answer(cx, yes);
                    }
                }
                _ => {}
            }
            return;
        }
        let to = match &mut self.child {
            Some(o) => o.key_pressed(cx, e, &mut self.todo),
            None => self.home.key_pressed(cx, e, &mut self.todo),
        };
        self.go(cx, to);
    }
    /// `ItemStackElement.copyToClipboard`.
    fn copy(&self, cx: &Cx) {
        let item = overlay::with(|o| o.item_at(cx.host, [cx.width as f32, cx.height as f32]));
        let text = item.and_then(|s| cx.host.item_to_snbt(&s)).and_then(|s| command_item(&s));
        let _ = text;
    }
}

/// `ComponentHolders.serialize`: `{id:"a:b",count:1,components:{"c":1}}` as `a:b[c=1]`.
fn command_item(snbt: &str) -> Option<String> {
    let fields = split(snbt.trim().strip_prefix('{')?.strip_suffix('}')?);
    let field = |name: &str| fields.iter().find(|f| f.0 == name).map(|f| f.1);
    let id = field("id")?.trim_matches('"').to_owned();
    let Some(components) = field("components").and_then(|c| c.strip_prefix('{')?.strip_suffix('}')) else {
        return Some(id);
    };
    let part = |(k, v): &(String, &str)| if k.starts_with('!') { k.clone() } else { format!("{k}={v}") };
    let parts: Vec<String> = split(components).iter().map(part).collect();
    Some(if parts.is_empty() { id } else { format!("{id}[{}]", parts.join(",")) })
}

/// The keys and values of a compound's text.
fn split(s: &str) -> Vec<(String, &str)> {
    let (mut out, mut start, mut depth, mut quote, mut escaped, mut colon) = (Vec::new(), 0, 0, None, false, None);
    let mut push = |from: usize, colon: Option<usize>, to: usize| {
        if let Some(c) = colon {
            let key = s[from..c].trim().trim_matches(['"', '\'']);
            out.push((key.to_owned(), s[c + 1..to].trim()));
        }
    };
    for (i, c) in s.char_indices() {
        if let Some(q) = quote {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '"' | '\'' => quote = Some(c),
            '{' | '[' => depth += 1,
            '}' | ']' => depth -= 1,
            ':' if depth == 0 && colon.is_none() => colon = Some(i),
            ',' if depth == 0 => {
                push(start, colon.take(), i);
                start = i + 1;
            }
            _ => {}
        }
    }
    push(start, colon, s.len());
    out
}

/// Runs `f` on the screen while it is the one open.
fn with(host: &dyn ClientHost, f: impl FnOnce(&mut Gui, &Cx)) -> Flow {
    if host.mod_screen() != Some(crate::MOD) {
        return Flow::Continue;
    }
    let [width, height] = SIZE.get();
    let cx = Cx { host, width, height };
    if GUI.with_borrow(Option::is_none) {
        open(host, false, FROM_MODS.replace(false));
    }
    crate::cx::scope(host, || {
        GUI.with_borrow_mut(|g| {
            if let Some(g) = g {
                f(g, &cx);
            }
        });
    });
    Flow::Cancel
}

/// `extractRenderState`, then the overlay over it where the screen shows it.
pub fn render(host: &dyn ClientHost, draw: &mut dyn DrawContext, mouse: [f32; 2], [delta, partial]: [f32; 2]) {
    SIZE.set(draw.size().map(|v| v as i32));
    with(host, |gui, cx| {
        let in_world = host.local_player().is_some();
        let over = if gui.pin { Some(Over::Pinned) } else { gui.child.as_ref().and_then(Options::over) };
        if !gui.pin {
            let [w, h] = draw.size();
            draw.blur_behind();
            draw.draw_menu_background([0.0, 0.0, w as f32, h as f32], in_world);
            let (mouse_x, mouse_y) = (mouse[0] as i32, mouse[1] as i32);
            let mut g = Gfx { cx, draw: &mut *draw, mouse_x, mouse_y, delta, alpha: 1.0, tooltip: None, posed: None };
            gui.render(&mut g, in_world);
            if let Some(t) = g.tooltip.take() {
                let lines = cx.split(&t, 170);
                let _ = draw.gui_tooltip(&lines, mouse);
            }
        }
        let over = over.filter(|_| gui.confirm.is_none());
        overlay::with(|o| {
            o.over = over.unwrap_or_default();
            if over.is_some() {
                o.frame(host, draw, delta, partial, false);
            }
        });
    });
}

pub fn mouse_clicked(host: &dyn ClientHost, at: [f32; 2], button: i32, modifiers: u32) -> Flow {
    with(host, |g, cx| {
        let e = event(at, button, modifiers);
        g.mouse = [e.x, e.y];
        g.clicked(cx, &e);
    })
}
pub fn mouse_released(host: &dyn ClientHost) -> Flow {
    with(host, |g, cx| {
        if let Some(o) = &mut g.child {
            o.mouse_released(cx);
        }
    })
}
pub fn mouse_dragged(host: &dyn ClientHost, at: [f32; 2], button: i32, modifiers: u32) -> Flow {
    with(host, |g, cx| {
        let e = event(at, button, modifiers);
        let dy = e.y - g.mouse[1];
        g.mouse = [e.x, e.y];
        if let Some(o) = g.child.as_mut().filter(|_| g.confirm.is_none()) {
            o.mouse_dragged(cx, &e, dy);
        }
    })
}
pub fn mouse_scrolled(host: &dyn ClientHost, at: [f32; 2], delta: f32) -> Flow {
    with(host, |g, cx| {
        if let Some(o) = g.child.as_mut().filter(|_| g.confirm.is_none()) {
            o.mouse_scrolled(cx, f64::from(at[0]), f64::from(at[1]), f64::from(delta));
        }
    })
}
pub fn key_pressed(host: &dyn ClientHost, key: &str, modifiers: u32) -> Flow {
    with(host, |g, cx| g.key(cx, &KeyEvent { key, modifiers }))
}
pub fn key_released(host: &dyn ClientHost, key: &str, modifiers: u32) -> Flow {
    with(host, |g, cx| {
        if let Some(o) = &mut g.child {
            o.key_released(cx, &KeyEvent { key, modifiers });
        }
    })
}
pub fn char_typed(host: &dyn ClientHost, c: char) -> Flow {
    with(host, |g, cx| {
        if let Some(o) = g.child.as_mut().filter(|_| g.confirm.is_none()) {
            o.char_typed(cx, c);
        }
    })
}

fn event(at: [f32; 2], button: i32, modifiers: u32) -> MouseEvent {
    MouseEvent { x: f64::from(at[0]), y: f64::from(at[1]), button: button.max(0) as u32, modifiers }
}

/// What the screens asked of the game, once a frame.
pub fn run(host: &mut dyn ClientHost) {
    if host.current_screen().is_none() {
        match ASKED.take() {
            Some(true) => open_pin(host),
            Some(false) => open_config(host),
            None => {}
        }
    }
    let (todo, close) = GUI.with_borrow_mut(|g| {
        g.as_mut().map_or((Vec::new(), false), |g| (std::mem::take(&mut g.todo), std::mem::take(&mut g.close)))
    });
    for t in todo {
        match t {
            Todo::Key(i, key) => {
                host.set_keybind(crate::MOD, crate::KEYS[i].0, &key, 0);
            }
            Todo::Open(url) => {
                let _ = &url;
            }
            Todo::PleaseWait(at) => WAIT.set(Some(at)),
        }
    }
    if WAIT.get().is_some_and(|at| crate::now_ms() >= at) {
        WAIT.set(None);
        let toast = ModToast::new(tr("toast.jade.please_wait.1", []))
            .description(tr("toast.jade.please_wait.2", []))
            .token("jade_please_wait");
        if let Err(e) = host.add_toast(toast) {
            log::debug!("no toast: {e:?}");
        }
    }
    if close {
        host.mod_screen_close(crate::MOD);
    }
}

thread_local! {
    /// The screen's size when it was last drawn.
    static SIZE: std::cell::Cell<[i32; 2]> = const { std::cell::Cell::new([0, 0]) };
}
thread_local!(static ASKED: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) });
thread_local!(static WAIT: std::cell::Cell<Option<i64>> = const { std::cell::Cell::new(None) });

#[cfg(test)]
mod tests {
    #[test]
    fn items_as_in_commands() {
        let s = r#"{id:"minecraft:stick",count:1,components:{"minecraft:damage":5,"minecraft:custom_name":{text:"a,b:c"},"!minecraft:lore":{}}}"#;
        let want = r#"minecraft:stick[minecraft:damage=5,minecraft:custom_name={text:"a,b:c"},!minecraft:lore]"#;
        assert_eq!(super::command_item(s).as_deref(), Some(want));
        assert_eq!(super::command_item(r#"{count:1,id:"minecraft:dirt"}"#).as_deref(), Some("minecraft:dirt"));
    }
}
