//! The context menu held open with Left Alt, the picker of the builder tools, and what stands over
//! the hotbar. The world goes on and the player keeps walking; only the pointer is free meanwhile.
use super::hotbars::Hotbars;
use super::pictures::{self, Picture};
use super::tools::NAMES;
use super::{MENU, MENU_OPEN, SWITCHES, Settings, State, order, slot};
use crate::api::Cx;
use crate::editor::config;
use crate::editor::theme::{self, argb};
use crate::editor::server::{self, Ask};
use crate::{ID, tuning};
use mod_api::client::hud_layout::PoseOp;
use mod_api::{ClientHost, DrawContext, GameMode, GuiDraw, Text};
use std::sync::atomic::Ordering::Relaxed;

#[derive(Default)]
pub struct Menu {
    /// The room for the menu, in its own points: more than the game's where it is drawn smaller.
    size: [f32; 2],
    /// The size of one of its points in the game's.
    scale: f32,
    mouse: [f32; 2],
    page: Page,
    bars: Hotbars,
    /// Hotbars taken over from other worlds, for the toolbox.
    others: Vec<String>,
    /// The row to become the hotbar.
    chosen: usize,
    /// The item to move.
    picked: Option<(usize, usize)>,
    clicks: Vec<[f32; 2]>,
    /// The flight slider is held.
    sliding: bool,
    pub world: String,
    /// Its save folder.
    pub folder: String,
}
#[derive(Clone, Copy, PartialEq, Default)]
enum Page {
    #[default]
    Main,
    Toolbox,
    Attributes,
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum What {
    Switch(usize),
    Mode(GameMode),
    Display,
    Attributes,
    Slot(usize, usize),
    Slider,
    Faster(f64),
    Toolbox,
    Clear,
    Row(usize, i32),
    Tool(usize),
    Three(usize),
    Fill(usize),
    Take(usize),
}
pub(super) type Rect = [i32; 4];
pub(super) fn inside(r: Rect, p: [f32; 2]) -> bool {
    let [x, y] = p.map(|v| v.floor() as i32);
    x >= r[0] && y >= r[1] && x < r[0] + r[2] && y < r[1] + r[3]
}

/// A line of the toolbox or the attributes: a switch, or a number with - and +. Each with its name
/// and the sentence of its card.
enum Line {
    Switch(&'static str, &'static str, fn(&mut Settings) -> &mut bool),
    Number(&'static str, &'static str, fn(&Settings) -> String, fn(&mut Settings, i32)),
}
fn percent(v: f32) -> String {
    format!("{:.0}%", v * 100.0)
}
fn tenth(v: f32, by: i32) -> f32 {
    ((v * 10.0).round() + by as f32).clamp(0.0, 10.0) / 10.0
}
const TOOLBOX: &[Line] = &[
    Line::Switch("Show key hints", "Shows the keys of the builder tool in hand over the hotbar.", |s| &mut s.key_hints),
    Line::Number("Infinite reach limit", "How many blocks far Infinite reach goes. Lower it to avoid edits in the distance.", |s| if s.reach_limit < 5 { "none".into() } else { s.reach_limit.to_string() }, |s, by| {
        // From "none" down to 100, from 100 up to "none".
        s.reach_limit = match (s.reach_limit, by) {
            (..5, 1..) => -1,
            (..5, _) => 100,
            (l, _) if l + by * 5 > 100 => -1,
            (l, _) => (l + by * 5).max(5),
        }
    }),
    Line::Switch("Type replace", "Replacing keeps the shape of the old block: stairs become stairs of the new material.", |s| &mut s.type_replace),
    Line::Switch("Ghost block", "In replace mode and in the air you see the block before you place it.", |s| &mut s.ghost),
    Line::Switch("Ghost block everywhere", "The block to come is shown on the ground too.", |s| &mut s.ghost_always),
    Line::Number("Minimum brightness", "Lights up dark places for you alone. The world itself stays dark.", |_| percent(config::with(|c| c.min_brightness)), |_, by| config::with(|c| c.min_brightness = tenth(c.min_brightness, by))),
    Line::Number("Liquid opacity", "How much water hides what lies below it.", |_| if config::WATER.load(std::sync::atomic::Ordering::Relaxed) { percent(config::with(|c| c.fluid_opacity)) } else { "not here".into() }, |_, by| config::with(|c| c.fluid_opacity = tenth(c.fluid_opacity, by))),
    Line::Switch("Fly where you look", "Flying forward follows the crosshair up and down.", |s| &mut s.fly_camera),
    Line::Number("Flight momentum", "How long you glide on after you let go of the keys. Lower stops faster.", |s| s.momentum.map_or("game".into(), |m| format!("{:.0}%", m * 100.0)), |s, by| {
        s.momentum = match s.momentum {
            None => (by < 0).then_some(1.0),
            Some(m) if m + f64::from(by) * 0.1 > 1.01 => None,
            Some(m) => Some(((m + f64::from(by) * 0.1).max(0.0) * 10.0).round() / 10.0),
        }
    }),
    Line::Switch("Builder tool slot", "Adds a slot right of the hotbar that holds the builder tools.", |s| &mut s.tool_slot),
    Line::Switch("Tool direction lock", "Keeps the direction of a builder tool for a moment, so a small turn of the head does not change it.", |s| &mut s.direction_lock),
    Line::Switch("Middle click takes connected", "Middle click takes the connected blocks of one kind in their own shape, up to the limit below. Off, it grows the box to the block.", |s| &mut s.middle_connected),
    Line::Number("Connected blocks at most", "How many blocks a middle click with a builder tool takes at once.", |s| s.connected_limit.to_string(), |s, by| s.connected_limit = doubled(s.connected_limit, by)),
    Line::Number("Symmetry reaches", "How many blocks from its middle the symmetry still works.", |s| s.symmetry_range.to_string(), |s, by| s.symmetry_range = doubled(s.symmetry_range, by)),
    Line::Switch("Swap clicks on displays", "Right click takes and drags displays and markers, left click opens their window. Off, it is the other way round.", |s| &mut s.swap_entity_clicks),
    Line::Switch("Same hotbars in all worlds", "One set of saved hotbars for every world. Off, each world has its own.", |s| &mut s.shared_hotbars),
    Line::Switch("Key opens and shuts this menu", "One press opens the menu, the next one shuts it. Off, you hold the key.", |s| &mut s.menu_toggles),
    Line::Switch("Menu switches to creative", "Opening this menu in another game mode takes you to creative.", |s| &mut s.auto_creative),
    Line::Switch("Enter adds in creative search", "Enter puts the first item found in the creative search in your hand.", |s| &mut s.search_add),
    Line::Switch("Colour picker tab", "A tab in the creative inventory that finds blocks by colour.", |s| &mut s.color_tab),
    Line::Switch("Gradient helper tab", "A tab in the creative inventory that lists the blocks between two blocks.", |s| &mut s.gradient_tab),
];
fn doubled(n: i32, by: i32) -> i32 {
    if by > 0 { (n * 2).min(65_536) } else { (n / 2).max(16) }
}
const ATTRIBUTES: &[Line] = &[
    Line::Switch("Show collision mesh", "Outlines the shape you bump into, for each block near you.", |s| &mut s.show_collision),
    Line::Switch("Show light blocks", "Outlines light blocks, which cannot be seen otherwise.", |s| &mut s.show_light),
    Line::Switch("Show structure voids", "Outlines structure voids, which cannot be seen otherwise.", |s| &mut s.show_voids),
    Line::Switch("Show moving pistons", "Outlines blocks a piston is moving at the moment.", |s| &mut s.show_moving),
    Line::Switch("Expand hitboxes to full cube", "Small blocks such as buttons can be hit anywhere in their cube.", |s| &mut s.expand_hitboxes),
    Line::Switch("Make fluid hitboxes solid", "The crosshair stops at water and lava, so you can build on them.", |s| &mut s.solid_fluids),
    Line::Switch("Prevent interactions", "A block in hand is placed against a chest instead of opening it.", |s| &mut s.prevent_interactions),
];

/// The picture and the sentence of each of [`SWITCHES`].
const SWITCH_LOOKS: [(Picture, &str); SWITCHES.len()] = [
    (pictures::BULLDOZER, "Hold left click to break blocks very fast. Good for clearing rough shapes."),
    (pictures::REPLACE, "Right click swaps the block you look at for the one in your hand."),
    (pictures::FORCE, "Places blocks where the game would not allow it, such as a torch in the air."),
    (pictures::UPDATES, "Blocks around an edit do not react: sand stays up, fences do not connect."),
    (pictures::TINKER, "Right click with an empty hand turns a block to its next state."),
    (pictures::REACH, "Build at any distance, up to the limit set in the toolbox."),
    (pictures::FAST, "Hold right click to place blocks without a pause between them."),
    (pictures::ANGEL, "Places a block in mid-air in front of you, with nothing to hold it."),
    (pictures::NOCLIP, "Fly through walls and floors as if they were not there."),
];
/// What the builder tools do, in the order of [`NAMES`].
const TOOL_LOOKS: [&str; NAMES.len()] = [
    "Moves the blocks in a box somewhere else.",
    "Puts a copy of the blocks in a box somewhere else.",
    "Repeats the blocks in a box side by side in one direction.",
    "Draws the blocks in a box out along the way you scroll.",
    "Grows or shrinks a flat face of blocks by one layer.",
    "Removes the blocks in a box, or all connected ones.",
    "Mirrors or turns everything you build by hand around a point.",
];
const THREE_LOOKS: [&str; 3] = [
    "Leaves blocks standing that are already there, and fills only the air.",
    "Takes item frames, armour stands and other entities along.",
    "Air in the copy also clears what stands in its place.",
];
impl Menu {
    fn at(&self, cursor: [f32; 2]) -> [f32; 2] {
        if self.scale > 0.0 { cursor.map(|v| v / self.scale) } else { cursor }
    }
    /// `at` in the game's points.
    pub fn mouse(&mut self, at: [f32; 2], button: i32, down: bool) {
        let at = self.at(at);
        self.mouse = at;
        if button == 0 {
            if down {
                self.clicks.push(at);
            } else {
                self.sliding = false;
            }
        }
    }
    /// The card of a button: its name and what it does. Slots with items speak for themselves.
    fn about(&self, what: What, settings: &mut Settings) -> Option<(String, &'static str)> {
        let state = |on: bool| if on { "on" } else { "off" };
        Some(match what {
            What::Switch(i) => (format!("{}: {}", SWITCHES[i].0, state(*(SWITCHES[i].1)(settings))), SWITCH_LOOKS[i].1),
            What::Mode(m) => (format!("{m:?} mode"), match m {
                GameMode::Survival => "Health, hunger and mining as in a normal game.",
                GameMode::Creative => "All blocks, flight, and no damage.",
                GameMode::Adventure => "Like survival, but blocks cannot be broken by hand.",
                _ => "Fly through everything and look around without touching anything.",
            }),
            What::Display => ("Create display entity".into(), "Puts a block, an item or a text into the world that can have any size and turn."),
            What::Attributes => ("Block attributes".into(), "Makes hidden blocks and shapes visible, and sets what the crosshair meets."),
            What::Slider | What::Faster(_) => ("Flight speed".into(), "Drag it, or click + and -. 100% is the game's own speed."),
            What::Toolbox => ("Toolbox".into(), "Settings for building by hand: reach, flight, brightness and extra tabs."),
            What::Clear => ("Clear hotbars".into(), "Empties every saved hotbar and the one you hold. This cannot be undone."),
            What::Take(i) => (format!("Hotbars of {}", self.others.get(i)?), "Adds the hotbars saved in that world to the ones here."),
            What::Row(i, _) => match self.lines().get(i)? {
                Line::Switch(name, about, f) => (format!("{name}: {}", state(*f(settings))), *about),
                Line::Number(name, about, show, _) => (format!("{name}: {}", show(settings)), *about),
            },
            What::Tool(i) => (NAMES[i].into(), TOOL_LOOKS[i]),
            What::Three(i) => {
                let (name, on) = three(settings, i);
                (format!("{name}: {}", state(*on)), THREE_LOOKS[i])
            }
            What::Slot(row, c) => {
                let filled = self.bars.rows.get(row).is_some_and(|r| r[c].is_some());
                if self.picked.is_some() || filled { return None }
                (format!("Hotbar {}, slot {}", row + 1, c + 1), "Empty. Click an item in another slot and then here to move it.")
            }
            What::Fill(_) => ("Fill".into(), "Fills the box you marked with the block in this slot."),
        })
    }
    fn lines(&self) -> &'static [Line] {
        match self.page {
            Page::Main => &[],
            Page::Toolbox => TOOLBOX,
            Page::Attributes => ATTRIBUTES,
        }
    }
    /// Where everything stands; the drawing and the clicks both go by it.
    fn places(&self) -> Vec<(Rect, What)> {
        let [w, h] = self.size.map(|v| v as i32);
        let (mid, bar) = (w / 2, h - 22);
        let mut out = Vec::new();
        if slot() {
            for i in 0..NAMES.len() {
                out.push(([mid + 89, h - 48 - 22 * i as i32, 22, 22], What::Tool(i)));
            }
            out.extend((0..3).map(|i| ([mid - 124 + 83 * i as i32, bar - 42, 82, 16], What::Three(i))));
            out.extend((0..9).map(|i| ([mid - 91 + 20 * i as i32, bar, 20, 22], What::Fill(i))));
            return out;
        }
        let top = (h / 2 - 130).max(4);
        match self.page {
            Page::Main => {
                out.push(([mid - 91, top, 182, 18], What::Display));
                out.push(([mid - 91, top + 21, 182, 18], What::Attributes));
                let modes = [GameMode::Survival, GameMode::Creative, GameMode::Spectator, GameMode::Adventure];
                for (i, m) in modes.into_iter().filter(|m| *m != GameMode::Creative).enumerate() {
                    out.push(([mid - 91 + 61 * i as i32, top + 42, 60, 18], What::Mode(m)));
                }
                let first = self.chosen / 9 * 9;
                for r in 0..9 {
                    out.extend((0..9).map(|c| ([mid - 91 + 20 * c + 1, top + 66 + 20 * r, 20, 20], What::Slot(first + 8 - r as usize, c as usize))));
                }
            }
            _ => {
                for i in 0..self.lines().len() {
                    let y = top + 18 * i as i32;
                    out.push(([mid + 74, y, 16, 16], What::Row(i, 1)));
                    out.push(([mid + 18, y, 16, 16], What::Row(i, -1)));
                }
                if self.page == Page::Toolbox {
                    out.extend((0..self.others.len().min(3)).map(|i| ([mid - 91, top + 18 * (TOOLBOX.len() + i) as i32, 181, 16], What::Take(i))));
                }
            }
        }
        for i in 0..SWITCHES.len() {
            out.push(([mid - 122, top + 26 * i as i32, 24, 24], What::Switch(i)));
        }
        out.push(([mid + 98, top + 12, 24, 14], What::Faster(10.0)));
        out.push(([mid + 98, top + 28, 24, 120], What::Slider));
        out.push(([mid + 98, top + 150, 24, 14], What::Faster(-10.0)));
        out.push(([mid + 98, top + 170, 24, 24], What::Toolbox));
        out.push(([mid + 98, top + 198, 24, 24], What::Clear));
        out
    }
}
/// The wheel: rows of the swapper, or the builder tools.
pub(super) fn scroll(s: &mut State, by: i32) {
    if slot() {
        let to = s.tools.tool as i32 + by;
        s.tools.choose(to);
    } else {
        s.menu.chosen = (s.menu.chosen as i32 + by).max(0) as usize;
    }
}
fn open(s: &mut State, cx: &mut Cx<'_>) {
    let host = cx.game.host();
    host.set_mouse_grabbed(false);
    MENU_OPEN.store(true, Relaxed);
    let world = s.menu.world.clone();
    let folder = s.menu.folder.clone();
    let bars = if s.settings.shared_hotbars { super::hotbars::SHARED } else { &*world };
    s.menu.bars.load(host, bars, &folder);
    s.menu.others = super::hotbars::others(&world, &folder);
    s.menu.chosen = s.menu.bars.active;
    (s.menu.page, s.menu.picked, s.menu.sliding) = (Page::Main, None, false);
    s.menu.clicks.clear();
}
pub(super) fn close(s: &mut State, cx: &mut Cx<'_>) {
    MENU_OPEN.store(false, Relaxed);
    let host = cx.game.host();
    if host.playing() {
        host.set_mouse_grabbed(true);
    }
    let m = &mut s.menu;
    if m.chosen != m.bars.active {
        let now = m.bars.active;
        *m.bars.row(now) = super::hotbars::live(host);
        m.bars.active = m.chosen;
        give(m.bars.row(m.chosen));
    }
    m.bars.save(host);
}
fn give(row: &super::hotbars::Row) {
    row.iter().enumerate().for_each(|(i, item)| server::ask(Ask::Slot(i as u32, item.clone())));
}
pub(super) fn frame(s: &mut State, cx: &mut Cx<'_>, key: bool) {
    let host = cx.game.host();
    let (down, playing) = (host.is_down(ID, MENU), host.playing());
    match super::menu_open() {
        false if key && playing => open(s, cx),
        true if !playing || if s.settings.menu_toggles { key } else { !down } => close(s, cx),
        _ => {}
    }
    if !super::menu_open() {
        return;
    }
    s.menu.mouse = s.menu.at(cx.game.host().cursor());
    if s.menu.sliding {
        slide(s, s.menu.mouse);
    }
    for at in std::mem::take(&mut s.menu.clicks) {
        if let Some((_, what)) = s.menu.places().into_iter().find(|p| inside(p.0, at)) {
            press(s, cx, what, at);
        }
    }
}
fn slide(s: &mut State, at: [f32; 2]) {
    if let Some((r, _)) = s.menu.places().into_iter().find(|p| p.1 == What::Slider) {
        let part = 1.0 - (f64::from(at[1]) - f64::from(r[1])) / f64::from(r[3]);
        s.settings.fly_speed = (part.clamp(0.0, 1.0) * tuning::FLY_SLIDER).round();
        // 100 % is easy to find again.
        if (s.settings.fly_speed - 100.0).abs() < 9.0 {
            s.settings.fly_speed = 100.0;
        }
    }
}
fn press(s: &mut State, cx: &mut Cx<'_>, what: What, at: [f32; 2]) {
    match what {
        What::Switch(i) => *(SWITCHES[i].1)(&mut s.settings) ^= true,
        What::Mode(m) => order(move |h| {
            if let Some(p) = h.players().server_players().first().copied() {
                p.set_game_mode(h, m);
            }
        }),
        What::Display => crate::entities::play::show(crate::entities::windows::CREATE),
        What::Attributes => s.menu.page = Page::Attributes,
        What::Toolbox => s.menu.page = if s.menu.page == Page::Main { Page::Toolbox } else { Page::Main },
        What::Faster(by) => s.settings.fly_speed = (s.settings.fly_speed + by).max(0.0),
        What::Slider => {
            s.menu.sliding = true;
            slide(s, at);
        }
        What::Clear => {
            s.menu.bars.rows.iter_mut().for_each(|r| *r = Default::default());
            give(&Default::default());
        }
        What::Slot(row, slot) => match s.menu.picked.take() {
            None => s.menu.picked = Some((row, slot)),
            Some((r, c)) => {
                let bars = &mut s.menu.bars;
                let a = bars.row(r)[c].take();
                let b = std::mem::replace(&mut bars.row(row)[slot], a);
                bars.row(r)[c] = b;
                if [r, row].contains(&bars.active) {
                    let n = bars.active;
                    give(bars.row(n));
                }
            }
        },
        What::Row(i, by) => match s.menu.lines().get(i) {
            Some(Line::Switch(_, _, f)) if by > 0 => *f(&mut s.settings) ^= true,
            Some(Line::Number(_, _, _, f)) => f(&mut s.settings, by),
            _ => {}
        },
        What::Take(i) => {
            if let Some(row) = s.menu.others.get(i).cloned().and_then(|n| s.menu.bars.take(cx.game.host(), &n)) {
                (s.menu.page, s.menu.chosen) = (Page::Main, row);
            }
        }
        What::Tool(i) => s.tools.choose(i as i32),
        What::Three(i) => *three(&mut s.settings, i).1 ^= true,
        What::Fill(i) => {
            let item = super::hotbars::live(cx.game.host())[i].clone();
            let id = item.map(|i| i.item().id(cx.game.host()).to_string());
            if let Some(state) = id.and_then(|id| cx.states.block(&id).map(|b| b.default)) {
                s.tools.fill(cx, state);
            }
        }
    }
}
fn three(s: &mut Settings, i: usize) -> (&'static str, &mut bool) {
    match i {
        0 => ("Keep existing", &mut s.keep_existing),
        1 => ("Copy entities", &mut s.copy_entities),
        _ => ("Copy air", &mut s.copy_air),
    }
}

/// How wide the text of a card may be.
const CARD: i32 = 150;
/// Where a card of `size` stands: right of `thing`, else left, below or above, in the `window`.
fn beside(thing: Rect, [w, h]: [i32; 2], window: [i32; 2]) -> Rect {
    let [x, y, tw, th] = thing;
    let inside = |v: i32, size: i32, all: i32| v.min(all - size - 2).max(2);
    let right = x + tw + 4;
    let left = x - w - 4;
    if right + w + 2 <= window[0] {
        [right, inside(y, h, window[1]), w, h]
    } else if left >= 2 {
        [left, inside(y, h, window[1]), w, h]
    } else if y + th + 4 + h + 2 <= window[1] {
        [inside(x, w, window[0]), y + th + 4, w, h]
    } else {
        [inside(x, w, window[0]), y - h - 4, w, h]
    }
}
pub(super) struct Paint<'a>(pub &'a mut dyn DrawContext, pub f32);
/// The largest whole step of the GUI scale `gui`, as a part of it, at which `need` points fit.
fn fit(size: [f32; 2], gui: u32, need: [f32; 2]) -> f32 {
    let gui = gui.max(1);
    (1..=gui).rev().map(|n| n as f32 / gui as f32).find(|k| (0..2).all(|i| size[i] / k >= need[i])).unwrap_or(1.0 / gui as f32)
}
impl Paint<'_> {
    pub fn paint(&mut self, d: GuiDraw) {
        let _ = if self.1 == 1.0 { self.0.gui_paint(&[d]) } else { self.0.gui_paint(&[GuiDraw::Push(vec![PoseOp::Scale(self.1, self.1)]), d, GuiDraw::Pop]) };
    }
    pub fn item(&mut self, item: &mod_api::ItemStack, at: [i32; 2]) {
        self.0.item_stack(item, at.map(|v| v as f32 * self.1), 16.0 * self.1);
    }
    pub fn fill(&mut self, [x, y, w, h]: Rect, color: u32) {
        self.paint(GuiDraw::Fill { x0: x, y0: y, x1: x + w, y1: y + h, color });
    }
    pub fn frame(&mut self, [x, y, w, h]: Rect, color: u32) {
        for r in [[x, y, w, 1], [x, y + h - 1, w, 1], [x, y + 1, 1, h - 2], [x + w - 1, y + 1, 1, h - 2]] {
            self.fill(r, color);
        }
    }
    pub fn text(&mut self, text: &str, x: i32, y: i32, color: u32) {
        self.paint(GuiDraw::Text { text: Text::literal(text), x, y, color, shadow: true });
    }
    /// Its middle at `x`.
    pub fn middle(&mut self, text: &str, x: i32, y: i32, color: u32) {
        let w = self.0.text_width(text) as i32;
        self.text(text, x - w / 2, y, color);
    }
    /// The face all buttons have: on, off, and under the mouse.
    pub fn face(&mut self, r: Rect, on: bool, hot: bool) -> u32 {
        let t = theme::now();
        // The colours of the editor's panels, and the lighter ones of its controls over that.
        self.fill(r, argb(t.ground));
        self.fill(r, argb(if on { t.accent } else if hot { t.press } else { t.field }));
        argb(if on { t.on_accent } else { t.text })
    }
    pub fn button(&mut self, r: Rect, text: &str, on: bool, hot: bool) {
        let color = self.face(r, on, hot);
        self.middle(text, r[0] + r[2] / 2, r[1] + r[3] / 2 - 4, color);
    }
    /// A button with a picture in its middle.
    pub fn icon(&mut self, r: Rect, p: Picture, on: bool, hot: bool) {
        let color = self.face(r, on, hot);
        self.picture(p, r[0] + (r[2] - p[0].len() as i32) / 2, r[1] + (r[3] - p.len() as i32) / 2, color);
    }
    /// One line at the pointer, for the creative inventory.
    pub fn tip(&mut self, text: &str, mouse: [f32; 2]) {
        let t = theme::now();
        let w = self.0.text_width(text) as i32 + 8;
        let size = self.0.size().map(|v| (v as f32 / self.1) as i32);
        let [x, y] = mouse.map(|v| v as i32);
        let r = [(x + 10).min(size[0] - w - 2).max(0), (y - 4).min(size[1] - 18).max(0), w, 16];
        self.fill(r, argb(t.card));
        self.text(text, r[0] + 4, r[1] + 4, argb(t.text));
    }
    /// The card of what the mouse is on: its name, and below what it does. It stands beside
    /// `thing`, never over it.
    pub fn card(&mut self, name: &str, what: &str, thing: Rect) {
        let t = theme::now();
        let mut lines = vec![String::new()];
        for word in what.split_whitespace() {
            let last = lines.last_mut().expect("one at least");
            let longer = if last.is_empty() { word.to_owned() } else { format!("{last} {word}") };
            if last.is_empty() || self.0.text_width(&longer) as i32 <= CARD {
                *last = longer;
            } else {
                lines.push(word.to_owned());
            }
        }
        let w = lines.iter().map(String::as_str).chain([name]).map(|l| self.0.text_width(l) as i32).max().unwrap_or(0) + 12;
        let h = 21 + 10 * lines.len() as i32;
        let size = self.0.size().map(|v| (v as f32 / self.1) as i32);
        let r = beside(thing, [w, h], size);
        // Corners a point rounder than those of the buttons.
        let color = argb(t.card);
        self.fill([r[0] + 1, r[1], w - 2, 1], color);
        self.fill([r[0], r[1] + 1, w, h - 2], color);
        self.fill([r[0] + 1, r[1] + h - 1, w - 2, 1], color);
        self.text(name, r[0] + 6, r[1] + 6, argb(t.text));
        for (i, l) in lines.iter().enumerate() {
            self.text(l, r[0] + 6, r[1] + 18 + 10 * i as i32, argb(t.weak));
        }
    }
    pub fn picture(&mut self, p: Picture, x: i32, y: i32, color: u32) {
        let faint = color & 0xFF_FFFF | 0x5000_0000;
        for (row, line) in p.iter().enumerate() {
            let mut from = 0;
            for run in line.as_bytes().chunk_by(|a, b| a == b) {
                let long = run.len() as i32;
                if run[0] != b'.' {
                    self.fill([x + from, y + row as i32, long, 1], if run[0] == b'#' { color } else { faint });
                }
                from += long;
            }
        }
    }
}
pub(super) const WHITE: u32 = 0xFFFF_FFFF;

pub(super) fn draw(s: &mut State, host: &dyn ClientHost, batch: &mut dyn DrawContext) {
    let size = batch.size();
    // The context menu is drawn smaller where the game's points are too few for it; the picker and
    // the slot stand by the hotbar and are as large as that.
    let lines = (TOOLBOX.len() + s.menu.others.len().min(3)) as f32 * 18.0;
    s.menu.scale = if super::menu_open() && !slot() { fit(size, host.gui_scale().unwrap_or(1), [260.0, 250f32.max(lines) + 8.0]) } else { 1.0 };
    s.menu.size = size.map(|v| v / s.menu.scale);
    let [w, h] = size.map(|v| v as i32);
    let mut p = Paint(batch, 1.0);
    let mid = w / 2;
    if s.settings.tool_slot {
        // The slot right of the hotbar.
        let r = [mid + 90, h - 22, 21, 22];
        let sprite = |id: &'static str, [x, y, w, h]: Rect, region| GuiDraw::Sprite { sprite: id.into(), x, y, w, h, region, color: WHITE, blend: mod_api::client::hud_layout::Blend::Textured };
        // The last slot of the game's hotbar once more, and its mark on it.
        let _ = p.0.gui_paint(&[sprite("hud/hotbar", r, Some([182, 22, 161, 0]))]);
        if slot() {
            let _ = p.0.gui_paint(&[sprite("hud/hotbar_selection", [mid + 88, h - 23, 24, 23], None)]);
        }
        p.picture(pictures::TOOLS[s.tools.tool], r[0] + 5, r[1] + 5, if slot() { WHITE } else { 0xFFB0_B0B0 });
    }
    if s.tools.node.is_some_and(|n| n.active()) {
        p.picture(pictures::SYMMETRY, mid + 118, h - 17, argb(theme::now().error));
    }
    let mut y = h - 62;
    if slot() && !super::menu_open() {
        if let Some(t) = s.tools.status() {
            p.middle(&t, mid, y, WHITE);
            y -= 11;
        }
        if s.settings.key_hints {
            let hints = if s.settings.middle_connected { s.tools.hints().replace("Middle click: extend", "Middle click: connected blocks") } else { s.tools.hints().to_owned() };
            p.middle(&hints, mid, y, 0xFFB8_B8B8);
            y -= 11;
        }
    }
    if let Some((t, _)) = s.message.as_ref().filter(|m| m.1.elapsed().as_secs_f32() < 2.0) {
        p.middle(t, mid, y, WHITE);
    }
    if !super::menu_open() {
        return;
    }
    let places = s.menu.places();
    let mouse = s.menu.mouse;
    let card = places.iter().find(|p| inside(p.0, mouse)).copied().and_then(|(r, what)| Some((r, s.menu.about(what, &mut s.settings)?)));
    if slot() {
        for (r, what) in places {
            let hot = inside(r, mouse);
            match what {
                What::Tool(i) => {
                    let now = i == s.tools.tool;
                    p.icon(r, pictures::TOOLS[i], now, hot);
                    if now && !hot {
                        let long = p.0.text_width(NAMES[i]) as i32;
                        p.text(NAMES[i], if r[0] + 28 + long > w { r[0] - 6 - long } else { r[0] + 28 }, r[1] + 7, WHITE);
                    }
                }
                What::Three(i) => {
                    let (name, on) = three(&mut s.settings, i);
                    let on = *on;
                    p.button(r, name, on, hot);
                }
                _ => {}
            }
        }
        if let Some((r, (name, what))) = card {
            p.card(&name, what, r);
        }
        return;
    }
    p.fill([0, 0, w, h], 0x9000_0000);
    p.1 = s.menu.scale;
    let mid = (s.menu.size[0] / 2.0) as i32;
    let t = theme::now();
    let mut row_now = None;
    for (r, what) in places {
        let hot = inside(r, mouse);
        match what {
            What::Switch(i) => {
                let on = *(SWITCHES[i].1)(&mut s.settings);
                p.icon(r, SWITCH_LOOKS[i].0, on, hot);
            }
            What::Mode(m) => p.button(r, &format!("{m:?}"), false, hot),
            What::Display => p.button(r, "Create display entity", false, hot),
            What::Attributes => p.button(r, "Block attributes", false, hot),
            What::Slot(row, c) => {
                let picked = s.menu.picked == Some((row, c));
                p.fill([r[0], r[1], r[2] - 1, r[3] - 1], argb(t.ground));
                p.fill([r[0], r[1], r[2] - 1, r[3] - 1], argb(if picked { t.accent } else if hot { t.press } else { t.field }));
                if let Some(item) = s.menu.bars.rows.get(row).and_then(|r| r[c].as_ref()) {
                    p.item(item, [r[0] + 2, r[1] + 2]);
                }
                if c == 8 && row == s.menu.chosen {
                    row_now = Some([r[0] + 20 - 181, r[1] - 1, 182, 22]);
                }
            }
            What::Slider => {
                p.face(r, false, hot);
                let part = (s.settings.fly_speed / tuning::FLY_SLIDER).clamp(0.0, 1.0);
                let at = r[1] + ((1.0 - part) * f64::from(r[3] - 4)) as i32;
                p.fill([r[0] + 1, at + 2, r[2] - 2, r[1] + r[3] - at - 3], argb(t.accent));
                p.fill([r[0] + 1, at, r[2] - 2, 4], argb(t.text));
                p.middle(&format!("{:.0}%", s.settings.fly_speed), r[0] + r[2] / 2, r[1] - 28, WHITE);
            }
            What::Faster(by) => p.icon(r, if by > 0.0 { pictures::PLUS } else { pictures::MINUS }, false, hot),
            What::Toolbox => {
                p.icon(r, pictures::OPTIONS, s.menu.page == Page::Toolbox, hot);
            }
            What::Clear => {
                p.icon(r, pictures::DELETE, false, hot);
                if hot {
                    p.frame(r, argb(t.error));
                }
            }
            What::Take(i) => p.button(r, &format!("Load hotbars of {}", s.menu.others[i]), false, hot),
            What::Row(i, by) => match &s.menu.lines()[i] {
                Line::Switch(name, _, f) if by > 0 => {
                    let on = *f(&mut s.settings);
                    p.text(name, mid - 90, r[1] + 4, WHITE);
                    if on {
                        p.icon(r, pictures::TICK, true, hot);
                    } else {
                        p.face(r, false, hot);
                    }
                }
                Line::Switch(..) => {}
                Line::Number(name, _, show, _) => {
                    p.icon(r, if by > 0 { pictures::PLUS } else { pictures::MINUS }, false, hot);
                    if by > 0 {
                        p.text(name, mid - 90, r[1] + 4, WHITE);
                        p.middle(&show(&s.settings), mid + 54, r[1] + 4, WHITE);
                    }
                }
            },
            _ => {}
        }
    }
    if let Some(r) = row_now {
        p.frame(r, WHITE);
    }
    if let Some((r, (name, what))) = card {
        // A line of the toolbox is one thing, with its name and both buttons.
        p.card(&name, what, r);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_button_has_a_card_that_leaves_it_free() {
        use super::*;
        let mut settings = Settings::default();
        for page in [Page::Main, Page::Toolbox, Page::Attributes] {
            let menu = Menu { size: [320.0, 322.0], page, others: vec!["Old world".into()], ..Default::default() };
            let all = menu.places();
            for (r, what) in all.into_iter().chain((0..NAMES.len()).map(|i| ([0; 4], What::Tool(i)))).chain((0..3).map(|i| ([0; 4], What::Three(i)))) {
                let (name, about) = menu.about(what, &mut settings).unwrap_or_else(|| panic!("{what:?} says nothing"));
                assert!(!name.is_empty() && about.split_whitespace().count() > 3 && about.ends_with('.'), "{what:?}: {about}");
                let card = beside(r, [CARD + 12, 51], [320, 322]);
                let apart = card[0] >= r[0] + r[2] || card[0] + card[2] <= r[0] || card[1] >= r[1] + r[3] || card[1] + card[3] <= r[1];
                assert!(apart, "{what:?} {r:?} is under its card {card:?}");
            }
        }
    }
    #[test]
    fn the_menu_fits_every_window_and_scale() {
        for window in [[1280u32, 720], [1512, 905], [1920, 1080], [2560, 1440], [3024, 1898]] {
            for asked in 1..=6 {
                // The game takes no scale that leaves less than 320 x 240.
                let gui = (1..=asked).rev().find(|g| window[0] / g >= 320 && window[1] / g >= 240).unwrap_or(1);
                let size = window.map(|v| v as f32 / gui as f32);
                let need = [260.0, 314.0];
                let k = super::fit(size, gui, need);
                assert!((0..2).all(|i| size[i] / k >= need[i]), "{window:?} {gui} {k}");
                assert!((k * gui as f32).fract() < 1e-3);
            }
        }
    }
}
