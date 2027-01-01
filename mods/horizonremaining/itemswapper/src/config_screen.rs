//! `ConfigScreenProvider` on TRender's `AbstractConfigScreen`: the widgets it uses, laid out and
//! drawn as LibGui's do in the `VANILLA_MODERN` style (TRender's default).

use mod_api::{ClientHost, DrawContext, Flow, GuiDraw, Identifier, SoundPlay, Text};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use crate::config::{self, Config, PickBlockMode};
use crate::{render, MOD};

const ROOT: [i32; 2] = [294, 238];
const PANEL: [i32; 4] = [7, 35, 280, 180];
const TAB_Y: i32 = 15;
const DONE: [i32; 4] = [7, 215, 48, 16];
const RESET: [i32; 4] = [239, 215, 48, 16];
/// `StyleConstants`: the dark style's title text, and button text.
const TEXT: u32 = 0xFFBC_BCBC;
const BUTTON_TEXT: u32 = 0xFFE0_E0E0;

enum Row {
    Split(&'static str),
    Toggle(&'static str, fn(&mut Config) -> &mut bool),
    Slider(&'static str, f32, f32, fn(&mut Config) -> &mut f32),
    PickBlock(&'static str),
}

use Row::{PickBlock, Slider, Split, Toggle};

#[rustfmt::skip]
const OPTIONS: &[Row] = &[
    Split("category.visuals"),
    Toggle("showCursor", |c| &mut c.show_cursor),
    Toggle("showTooltips", |c| &mut c.show_tooltips),
    Split("category.controls"),
    Toggle("toggleMode", |c| &mut c.toggle_mode),
    Toggle("unlockListMouse", |c| &mut c.unlock_list_mouse),
    Slider("controllerSpeed", 1.0, 16.0, |c| &mut c.controller_speed),
    Slider("mouseSpeed", 0.1, 3.0, |c| &mut c.mouse_speed),
    Split("category.behavior"),
    Toggle("creativeCheatMode", |c| &mut c.creative_cheat_mode),
    Toggle("ignoreHotbar", |c| &mut c.ignore_hotbar),
    Toggle("disableShulkers", |c| &mut c.disable_shulkers),
    Toggle("showOpenInventoryButton", |c| &mut c.show_open_inventory_button),
    Toggle("fallbackInventory", |c| &mut c.fallback_inventory),
    PickBlock("disablePickblockOnToolsWeapons"),
    Toggle("allowWalkingWithUI", |c| &mut c.allow_walking_with_ui),
    Toggle("startOnItem", |c| &mut c.start_on_item),
    Toggle("alwaysInventory", |c| &mut c.always_inventory),
    Toggle("showHotbar", |c| &mut c.show_hotbar),
    Toggle("rememberPalette", |c| &mut c.remember_palette),
    Toggle("autoPalette", |c| &mut c.experimental_auto_palette),
    Toggle("listsAsPalette", |c| &mut c.lists_as_palette),
    Toggle("sortWithAllPalettes", |c| &mut c.sort_with_all_palettes),
    Split("category.misc"),
    Toggle("editMode", |c| &mut c.edit_mode),
];

const TABS: [&str; 3] = ["key.itemswapper.tab.options", "text.itemswapper.blacklist", "text.itemswapper.whitelist"];

#[derive(Clone, Copy, PartialEq)]
enum Widget {
    Tab(usize),
    Done,
    Reset,
    ScrollBar,
    Toggle(usize),
    Slider(usize),
    Enum(usize),
    Remove(usize),
}

#[derive(Default)]
struct Screen {
    tab: usize,
    scroll: [usize; 3],
    /// The widget the button went down on (`lastResponder`).
    pressed: Option<Widget>,
    /// `requestFocus`: a slider or the scroll bar.
    focus: Option<Widget>,
    dragging: bool,
    anchor: (f32, usize),
    close: bool,
}

static SCREEN: Mutex<Option<Screen>> = Mutex::new(None);
static FROM_MODS: AtomicBool = AtomicBool::new(false);

fn screen() -> std::sync::MutexGuard<'static, Option<Screen>> {
    SCREEN.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn opened_from_mods_page() {
    FROM_MODS.store(true, Ordering::Release);
    *screen() = Some(Screen::default());
}

pub fn take_opened_from_mods_page() -> bool {
    FROM_MODS.swap(false, Ordering::AcqRel)
}

pub fn is_open(host: &dyn ClientHost) -> bool {
    host.mod_screen() == Some(MOD) && screen().is_some()
}

fn key(name: &str) -> Text {
    Text::translate(format!("text.itemswapper.{name}"), Vec::new())
}

/// `DecimalFormat("###.##")`.
fn decimal(v: f64) -> String {
    let text = format!("{v:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn inside(rect: [i32; 4], at: [f32; 2]) -> bool {
    let [x, y] = [at[0] as i32, at[1] as i32];
    x >= rect[0] && y >= rect[1] && x < rect[0] + rect[2] && y < rect[1] + rect[3]
}

fn addresses(tab: usize) -> Vec<String> {
    let servers = config::servers();
    if tab == 1 { servers.disable_on_ip } else { servers.enable_on_ip }
}

/// Entries of the tab's list, and how many fit (`cellsHigh`).
fn list_size(tab: usize) -> (usize, usize) {
    if tab == 0 { (OPTIONS.len(), 9) } else { (addresses(tab).len(), 8) }
}

/// The scroll bar's handle: its size, how far it can move, and where it is.
fn handle(tab: usize, value: usize) -> (i32, i32, i32) {
    let (max, window) = list_size(tab);
    let bar = PANEL[3] - 2;
    let share = if window >= max { 1.0 } else { window as f32 / max as f32 };
    let size = ((share * bar as f32) as i32).max(6);
    let movable = bar - size;
    let position = (value as f32 / max.saturating_sub(window).max(1) as f32 * movable as f32) as i32;
    (size, movable, position)
}

struct Layout {
    origin: [i32; 2],
    tabs: [[i32; 4]; 3],
}

impl Layout {
    fn new(host: &dyn ClientHost) -> Option<Self> {
        let [w, h] = crate::ui::gui_size(host)?;
        let origin = [(w - ROOT[0]) / 2, (h - ROOT[1]) / 2];
        let mut x = origin[0] + PANEL[0];
        let tabs = TABS.map(|title| {
            let text = Text::translate(title, Vec::new());
            let width = (28 + host.text_width(&text).unwrap_or(0) - 16).max(28);
            let rect = [x, origin[1] + TAB_Y, width, 20];
            x += width + 1;
            rect
        });
        Some(Self { origin, tabs })
    }

    fn at(&self, rect: [i32; 4]) -> [i32; 4] {
        [self.origin[0] + rect[0], self.origin[1] + rect[1], rect[2], rect[3]]
    }

    fn scroll_bar(&self) -> [i32; 4] {
        self.at([PANEL[0] + PANEL[2] - 8, PANEL[1], 8, PANEL[3]])
    }

    /// The widgets on screen, in drawing order, with their bounds.
    fn widgets(&self, host: &dyn ClientHost, state: &Screen) -> Vec<(Widget, [i32; 4])> {
        let mut widgets: Vec<_> = (0..3).map(|i| (Widget::Tab(i), self.tabs[i])).collect();
        widgets.push((Widget::ScrollBar, self.scroll_bar()));
        let (size, window) = list_size(state.tab);
        let first = state.scroll[state.tab];
        let [x, y, ..] = self.at(PANEL);
        for (row, i) in (first..size.min(first + window)).enumerate() {
            let row = row as i32;
            if state.tab != 0 {
                widgets.push((Widget::Remove(i), [x + 4, y + 4 + 20 * row, 19, 19]));
                continue;
            }
            let cell = [x + 4, y + 4 + 19 * row];
            match OPTIONS[i] {
                Split(_) => {}
                Toggle(..) => widgets.push((Widget::Toggle(i), [cell[0] + 2, cell[1], 180, 18])),
                Slider(..) => widgets.push((Widget::Slider(i), [cell[0] + 2, cell[1], 180, 18])),
                PickBlock(name) => {
                    let width = host.text_width(&key(name)).unwrap_or(0);
                    let column = (f64::from(width) / 4.7) as i32;
                    widgets.push((Widget::Enum(i), [cell[0] + column * 5 + 2, cell[1], 103, 18]));
                }
            }
        }
        widgets.push((Widget::Done, self.at(DONE)));
        widgets.push((Widget::Reset, self.at(RESET)));
        widgets
    }

    fn hit(&self, host: &dyn ClientHost, state: &Screen, mouse: [f32; 2]) -> Option<(Widget, [i32; 4])> {
        self.widgets(host, state).into_iter().rev().find(|(_, rect)| inside(*rect, mouse))
    }
}

/// `UISound.playButtonClick`, played with the next frame (it needs the host that may change things).
fn click_sound() {
    CLICK.store(true, Ordering::Release);
}

static CLICK: AtomicBool = AtomicBool::new(false);

/// `WAbstractDoubleSlider.moveSlider`.
fn slide(row: usize, rect: [i32; 4], x: f32) {
    let Slider(_, min, max, field) = OPTIONS[row] else { return };
    let (min, max, step) = (f64::from(min), f64::from(max), f64::from(0.1_f32));
    let ratio = ((max - min) / f64::from(rect[2] - 8)) as f32;
    let position = x as i32 - rect[0] - 4;
    let raw = min + f64::from(ratio * position as f32);
    let value = (((raw / step) + 0.5).floor() * step).clamp(min, max);
    config::set_general(|c| *field(c) = value as f32);
}

fn finish(state: &mut Screen) {
    config::save();
    config::save_servers();
    state.close = true;
}

fn activate(state: &mut Screen, widget: Widget, rect: [i32; 4], mouse: [f32; 2]) {
    match widget {
        // Tabs and toggles take the click wherever the button comes up.
        Widget::Tab(i) => {
            click_sound();
            state.tab = i;
        }
        Widget::Toggle(i) => {
            if let Toggle(_, field) = OPTIONS[i] {
                click_sound();
                config::set_general(|c| {
                    let value = field(c);
                    *value = !*value;
                });
            }
        }
        Widget::Slider(i) => slide(i, rect, mouse[0]),
        Widget::Enum(_) if inside(rect, mouse) => {
            click_sound();
            config::set_general(|c| {
                let all = PickBlockMode::ALL;
                let at = all.iter().position(|m| *m == c.pickblock_on_tools_weapons).unwrap_or(0);
                c.pickblock_on_tools_weapons = all[(at + 1) % all.len()];
            });
        }
        Widget::Done if inside(rect, mouse) => {
            click_sound();
            finish(state);
        }
        Widget::Reset if inside(rect, mouse) => {
            click_sound();
            config::reset();
        }
        Widget::Remove(i) if inside(rect, mouse) => {
            click_sound();
            let tab = state.tab;
            config::set_servers(|s| {
                let list = if tab == 1 { &mut s.disable_on_ip } else { &mut s.enable_on_ip };
                if i < list.len() {
                    list.remove(i);
                }
            });
            config::save();
            config::save_servers();
            let (size, window) = list_size(tab);
            state.scroll[tab] = state.scroll[tab].min(size.saturating_sub(window));
        }
        _ => {}
    }
}

pub fn pressed(host: &dyn ClientHost, mouse: [f32; 2]) -> Flow {
    let Some(layout) = Layout::new(host) else { return Flow::Cancel };
    let mut guard = screen();
    let Some(state) = guard.as_mut() else { return Flow::Continue };
    if state.pressed.is_some() {
        return Flow::Cancel;
    }
    let hit = layout.hit(host, state, mouse);
    state.focus = state.focus.filter(|f| hit.is_some_and(|(w, _)| w == *f));
    if let Some((widget, rect)) = hit {
        state.pressed = Some(widget);
        if matches!(widget, Widget::Slider(_) | Widget::ScrollBar) {
            state.focus = Some(widget);
        }
        if widget == Widget::ScrollBar {
            state.anchor = (mouse[1] - rect[1] as f32, state.scroll[state.tab]);
            state.dragging = true;
        }
    }
    Flow::Cancel
}

pub fn dragged(host: &dyn ClientHost, mouse: [f32; 2]) -> Flow {
    let Some(layout) = Layout::new(host) else { return Flow::Cancel };
    let mut guard = screen();
    let Some(state) = guard.as_mut() else { return Flow::Continue };
    match state.pressed {
        Some(Widget::Slider(i)) => {
            if let Some((_, rect)) = layout.widgets(host, state).into_iter().find(|(w, _)| *w == Widget::Slider(i)) {
                state.dragging = true;
                slide(i, rect, mouse[0]);
            }
        }
        Some(Widget::ScrollBar) => {
            let rect = layout.scroll_bar();
            let (_, movable, _) = handle(state.tab, state.scroll[state.tab]);
            let (size, window) = list_size(state.tab);
            let furthest = size.saturating_sub(window) as i32;
            if movable > 0 {
                let delta = (mouse[1] - rect[1] as f32 - state.anchor.0) as i32;
                let moved = (delta as f32 / movable as f32 * furthest as f32) as i32;
                state.scroll[state.tab] = (state.anchor.1 as i32 + moved).clamp(0, furthest) as usize;
            }
        }
        _ => {}
    }
    Flow::Cancel
}

pub fn released(host: &dyn ClientHost, mouse: [f32; 2]) -> Flow {
    let Some(layout) = Layout::new(host) else { return Flow::Cancel };
    let mut guard = screen();
    let Some(state) = guard.as_mut() else { return Flow::Continue };
    state.dragging = false;
    if let Some(widget) = state.pressed.take()
        && let Some((_, rect)) = layout.widgets(host, state).into_iter().find(|(w, _)| *w == widget)
    {
        activate(state, widget, rect, mouse);
    }
    Flow::Cancel
}

pub fn scrolled(host: &dyn ClientHost, mouse: [f32; 2], scroll: [f32; 2]) -> Flow {
    let Some(layout) = Layout::new(host) else { return Flow::Cancel };
    let mut guard = screen();
    let Some(state) = guard.as_mut() else { return Flow::Continue };
    if inside(layout.at(PANEL), mouse) {
        let (size, window) = list_size(state.tab);
        let step = (f64::from(scroll[0]) - f64::from(scroll[1])) as i32 * 4;
        let furthest = size.saturating_sub(window) as i32;
        state.scroll[state.tab] = (state.scroll[state.tab] as i32 + step).clamp(0, furthest) as usize;
    }
    Flow::Cancel
}

/// Escape: `onClose` saves and returns to where the screen came from.
pub fn key_pressed(key: &str) -> Flow {
    let mut guard = screen();
    let Some(state) = guard.as_mut() else { return Flow::Continue };
    if key == "key.keyboard.escape" {
        finish(state);
    }
    Flow::Cancel
}

/// Every frame: the click sound and the close, which need the host that may change things.
pub fn frame(host: &mut dyn ClientHost) {
    if CLICK.swap(false, Ordering::AcqRel) {
        host.play_local_sound(&SoundPlay::ui("minecraft:ui.button.click"), 0);
    }
    let closing = screen().as_ref().is_some_and(|s| s.close);
    if closing {
        host.mod_screen_close(MOD);
    }
    if screen().is_some() && host.mod_screen() != Some(MOD) {
        // Closed by something else than Done or Escape: the edits are kept, as `onClose` does.
        if !closing {
            config::save();
            config::save_servers();
        }
        *screen() = None;
        FROM_MODS.store(false, Ordering::Release);
    }
}

fn sprite(draw: &mut dyn DrawContext, name: &'static str, rect: [i32; 4]) {
    render::paint(
        draw,
        &[GuiDraw::Sprite {
            sprite: name.into(),
            x: rect[0],
            y: rect[1],
            w: rect[2],
            h: rect[3],
            region: None,
            color: 0xFFFF_FFFF,
            blend: mod_api::client::hud_layout::Blend::Textured,
        }],
    );
}

/// `blitSpriteLegacy`: a 16x16 nine patch with a border of 4 and a tiled middle.
fn nine_patch(draw: &mut dyn DrawContext, name: &str, rect: [i32; 4]) {
    let Some(id) = Identifier::parse_namespaced(name) else { return };
    let [x, y, w, h] = rect;
    // (offset on screen, length, offset in the texture)
    let cuts = |length: i32| {
        let edge = 4.min(length / 2);
        let mut cuts = vec![(0, edge, 0), (length - edge, edge, 16 - edge)];
        let mut at = edge;
        while at < length - edge {
            let step = 8.min(length - edge - at);
            cuts.push((at, step, edge));
            at += step;
        }
        cuts
    };
    let mut ops = Vec::new();
    for (dy, sh, v) in cuts(h) {
        for (dx, sw, u) in cuts(w) {
            ops.push(GuiDraw::Texture {
                id: id.clone(),
                x: x + dx,
                y: y + dy,
                w: sw,
                h: sh,
                uv: [u as f32, v as f32],
                src: [sw, sh],
                tex: [16, 16],
                color: 0xFFFF_FFFF,
            });
        }
    }
    render::paint(draw, &ops);
}

fn label(draw: &mut dyn DrawContext, text: Text, x: i32, y: i32, color: u32, shadow: bool) {
    render::paint(draw, &[GuiDraw::Text { text, x, y, color, shadow }]);
}

fn centred(host: &dyn ClientHost, draw: &mut dyn DrawContext, text: Text, x: i32, y: i32, width: i32, color: u32) {
    let w = host.text_width(&text).unwrap_or(0);
    label(draw, text, x + width / 2 - w / 2, y, color, true);
}

fn button(draw: &mut dyn DrawContext, rect: [i32; 4], mouse: [f32; 2]) {
    let name = if inside(rect, mouse) { "itemswapper_trender:widget/button_highlighted_dark" } else { "itemswapper_trender:widget/button_dark" };
    sprite(draw, name, rect);
}

pub fn render(host: &dyn ClientHost, draw: &mut dyn DrawContext, mouse: [f32; 2]) {
    let Some(layout) = Layout::new(host) else { return };
    let guard = screen();
    let Some(state) = guard.as_ref() else { return };
    let [ox, oy] = layout.origin;
    sprite(draw, "itemswapper_trender:widget/panel_vanilla_modern", [ox, oy, ROOT[0], ROOT[1]]);
    sprite(draw, "itemswapper_trender:widget/panel_vanilla_modern", layout.at(PANEL));
    let mut tooltip = None;
    let hovered = layout.hit(host, state, mouse).map(|(w, _)| w);
    let [px, py, ..] = layout.at(PANEL);
    if state.tab == 0 {
        let first = state.scroll[0];
        for (row, option) in OPTIONS.iter().skip(first).take(9).enumerate() {
            let [cx, cy] = [px + 4, py + 4 + 19 * row as i32];
            match option {
                Split(name) => label(draw, key(name), cx + 3, cy + 6, TEXT, true),
                PickBlock(name) => label(draw, key(name), cx + 2, cy + 5, TEXT, true),
                _ => {}
            }
        }
    } else {
        let first = state.scroll[state.tab];
        for (row, address) in addresses(state.tab).into_iter().skip(first).take(8).enumerate() {
            label(draw, Text::literal(address), px + 4 + 23, py + 4 + 20 * row as i32 + 5, TEXT, true);
        }
    }
    for (widget, rect) in layout.widgets(host, state) {
        let [x, y, w, h] = rect;
        match widget {
            Widget::Tab(i) => {
                let selected = state.tab == i;
                let texture = if selected {
                    "itemswapper_trender:textures/widget/tab/selected_vanilla_modern.png"
                } else {
                    "itemswapper_trender:textures/widget/tab/unselected_vanilla_modern.png"
                };
                nine_patch(draw, texture, rect);
                let color = if selected { 0xFFEE_EEEE } else { 0xFF77_7777 };
                centred(host, draw, Text::translate(TABS[i], Vec::new()), x, y + 8, w, color);
            }
            Widget::Done | Widget::Reset => {
                button(draw, rect, mouse);
                let name = if widget == Widget::Done { "gui.done" } else { "controls.reset" };
                centred(host, draw, Text::translate(name, Vec::new()), x, y + (h - 8) / 2, w, BUTTON_TEXT);
            }
            Widget::ScrollBar => {
                sprite(draw, "itemswapper_trender:widget/scroll_bar/background_dark", rect);
                let (size, _, position) = handle(state.tab, state.scroll[state.tab]);
                if list_size(state.tab).0 > 0 {
                    let thumb = [x + 1, y + 1 + position, w - 2, size];
                    let name = if state.dragging && state.pressed == Some(widget) {
                        "itemswapper_trender:widget/scroll_bar/thumb_pressed_dark"
                    } else if inside(rect, mouse) {
                        "itemswapper_trender:widget/scroll_bar/thumb_hovered_dark"
                    } else {
                        "itemswapper_trender:widget/scroll_bar/thumb_dark"
                    };
                    sprite(draw, name, thumb);
                    if state.focus == Some(widget) {
                        sprite(draw, "itemswapper_trender:widget/scroll_bar/thumb_hovered_dark", thumb);
                    }
                }
            }
            Widget::Toggle(i) => {
                let Toggle(name, field) = OPTIONS[i] else { continue };
                let mut c = config::general();
                let texture = if *field(&mut c) {
                    "minecraft:textures/gui/sprites/widget/checkbox_selected.png"
                } else {
                    "minecraft:textures/gui/sprites/widget/checkbox.png"
                };
                if let Some(id) = Identifier::parse_namespaced(texture) {
                    render::paint(
                        draw,
                        &[GuiDraw::Texture { id, x, y, w: 18, h: 18, uv: [0.0, 0.0], src: [20, 20], tex: [20, 20], color: 0xFFFF_FFFF }],
                    );
                }
                label(draw, key(name), x + 22, y + 6, TEXT, false);
                if hovered == Some(widget) {
                    tooltip = Some(name);
                }
            }
            Widget::Slider(i) => {
                let Slider(name, min, max, field) = OPTIONS[i] else { continue };
                let mut c = config::general();
                let value = f64::from(*field(&mut c));
                let focused = state.focus == Some(widget);
                sprite(draw, if focused { "widget/slider_highlighted" } else { "widget/slider" }, rect);
                let per_value = 1.0 / (((f64::from(max) - f64::from(min)) / f64::from(w - 8)) as f32);
                let thumb = x + (f64::from(per_value) * (value - f64::from(min)) + 0.5).floor() as i32;
                let on_thumb = inside([thumb, y, 8, h], mouse) || (state.dragging && state.pressed == Some(widget));
                let handle = if on_thumb {
                    "itemswapper_trender:widget/slider_handle_highlighted_dark"
                } else {
                    "itemswapper_trender:widget/slider_handle_dark"
                };
                sprite(draw, handle, [thumb, y, 8, h]);
                let text = key(name).append(Text::literal(format!(": {}", decimal(value))));
                let color = if inside(rect, mouse) { 0xFFFF_FFA0 } else { BUTTON_TEXT };
                centred(host, draw, text, x + 2, y + h / 2 - 4, w - 4, color);
                if hovered == Some(widget) {
                    tooltip = Some(name);
                }
            }
            Widget::Enum(i) => {
                let PickBlock(name) = OPTIONS[i] else { continue };
                button(draw, rect, mouse);
                let value = config::general().pickblock_on_tools_weapons.name();
                centred(host, draw, key(&format!("{name}.{value}")), x, y + (h - 8) / 2, w, BUTTON_TEXT);
                if hovered == Some(widget) {
                    tooltip = Some(name);
                }
            }
            Widget::Remove(_) => {
                button(draw, rect, mouse);
                if let Some(barrier) = crate::items::default_stack(host, "minecraft:barrier") {
                    draw.item(barrier.item(), [(x + 2) as f32, (y + (h - 16) / 2) as f32], 16.0);
                }
                if hovered == Some(widget) {
                    tooltip = Some("remove");
                }
            }
        }
    }
    label(draw, key("title"), ox + 8, oy + 6, TEXT, true);
    if let Some(name) = tooltip {
        let text = if name == "remove" { key(name) } else { key(&format!("{name}.tooltip")) };
        let lines = host.text_split(&text, 170).unwrap_or_else(|_| vec![text.clone()]);
        let _ = draw.gui_tooltip(&lines, mouse);
    }
}
