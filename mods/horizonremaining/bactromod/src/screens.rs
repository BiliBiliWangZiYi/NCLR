//! `config/ConfigScreen.java`: the settings screen and the item scaling screen, both
//! `OptionsSubScreen`s with a two-column `OptionsList`.

use std::cell::{Cell, RefCell};

use mod_api::Tag;
use mod_api::{ClientHost, CursorShape, DrawContext, SoundPlay, Text};

use crate::config::{self, Config};
use crate::gui::gfx::{Cx, Dim, Gfx, KeyEvent, MouseEvent, colored, italic};
use crate::gui::widgets::{Button, EditBox};

const WHITE: u32 = 0xFFFF_FFFF;
/// `OptionsList`'s row height.
const ROW: f32 = 25.0;
/// `Tooltip`'s line width.
const TOOLTIP_WIDTH: i32 = 170;

/// The `translate` key of an `item_name` component.
pub(crate) fn translation_key(tag: &Tag) -> Option<String> {
    let Tag::Compound(entries) = tag else { return None };
    entries.iter().find(|(k, _)| k.to_string_lossy() == "translate").and_then(|(_, v)| match v {
        Tag::String(s) => Some(s.to_string_lossy()),
        _ => None,
    })
}

#[derive(Clone, Copy)]
enum Kind {
    Toggle(fn(&Config) -> bool, fn(&mut Config, bool)),
    /// `IntRange(min, max)`.
    Slider(i32, i32, fn(&Config) -> i32, fn(&mut Config, i32)),
}

struct Opt {
    name: &'static str,
    kind: Kind,
}

macro_rules! toggle {
    ($name:literal, $field:ident) => {
        Opt { name: $name, kind: Kind::Toggle(|c| c.$field, |c, v| c.$field = v) }
    };
}
macro_rules! slider {
    ($name:literal, $field:ident, $min:literal, $max:literal) => {
        Opt { name: $name, kind: Kind::Slider($min, $max, |c| c.$field, |c, v| c.$field = v) }
    };
}

/// `ConfigData`'s options, in declaration order.
const OPTIONS: [Opt; 14] = [
    slider!("gammaMultiplier", gamma_multiplier, 1, 15),
    toggle!("pumpkinBlur", pumpkin_blur),
    slider!("fireOffset", fire_offset, -100, 100),
    slider!("shieldOffset", shield_offset, -100, 100),
    toggle!("blindnessFog", blindness_fog),
    toggle!("darknessFog", darkness_fog),
    toggle!("lavaFog", lava_fog),
    toggle!("powderSnowFog", powder_snow_fog),
    toggle!("waterFog", water_fog),
    toggle!("atmosphericFog", atmospheric_fog),
    toggle!("showMapWhileInBoat", show_map_while_in_boat),
    toggle!("fixShieldRiptideTrident", fix_shield_riptide_trident),
    toggle!("nightVision", night_vision),
    toggle!("ignoreOpGamemodeSwitcher", ignore_op_gamemode_switcher),
];
/// The "Item Scaling" button's place among the list's widgets.
const SCALING: usize = OPTIONS.len();

/// `IntRange.toSliderValue`.
fn to_slider(value: i32, min: i32, max: i32) -> f64 {
    if value == min {
        0.0
    } else if value == max {
        1.0
    } else {
        (f64::from(value) + 0.5 - f64::from(min)) / f64::from(max + 1 - min)
    }
}

/// `IntRange.fromSliderValue`.
fn from_slider(position: f64, min: i32, max: i32) -> i32 {
    let position = if position >= 1.0 { 0.99999 } else { position };
    (f64::from(min) + position * f64::from(max + 1 - min)).floor() as i32
}

fn key(name: &str) -> String {
    format!("bactromod.options.{name}")
}

fn tr(key: &str) -> Text {
    Text::translate(key, Vec::new())
}

/// `Options.genericValueLabel` and `CycleButton`'s "caption: value".
fn value_label(caption: Text, value: Text) -> Text {
    Text::translate("options.generic_value", vec![caption, value])
}

struct Item {
    description_id: String,
    name: String,
    lower: [String; 3],
}

struct ItemScaling {
    items: Vec<Item>,
    /// The items the search box leaves, as indices into `items`.
    shown: Vec<usize>,
    search: EditBox,
    filter: String,
}

/// `String.CASE_INSENSITIVE_ORDER`'s key.
fn fold(text: &str) -> String {
    text.chars()
        .map(|c| {
            let upper = c.to_uppercase().next().unwrap_or(c);
            upper.to_lowercase().next().unwrap_or(upper)
        })
        .collect()
}

impl ItemScaling {
    /// `loadItems`.
    fn new(host: &dyn ClientHost) -> Self {
        let mut all: Vec<(String, String)> = crate::with_items(|items| {
            items
                .all
                .iter()
                .filter(|(id, _)| id != "minecraft:air")
                .map(|(id, d)| (d.clone(), id.split_once(':').map_or(id.as_str(), |(_, p)| p).to_owned()))
                .collect()
        })
        .unwrap_or_default();
        config::read(|c| all.extend(c.item_scaling_factors.keys().map(|d| (d.clone(), d.clone()))));
        let mut seen = std::collections::HashSet::new();
        let mut items: Vec<Item> = all
            .into_iter()
            .filter(|(d, _)| seen.insert(d.clone()))
            .map(|(description_id, path)| {
                let text = tr(&description_id);
                let name = host.text_string(&text).unwrap_or_else(|_| description_id.clone());
                let lower = [name.to_lowercase(), path.to_lowercase(), description_id.to_lowercase()];
                Item { description_id, name, lower }
            })
            .collect();
        items.sort_by_cached_key(|i| fold(&i.name));
        let shown = (0..items.len()).collect();
        ItemScaling { items, shown, search: EditBox::new("", 200, 20), filter: String::new() }
    }

    /// `filterOptions`, when the search box's text changed. True when it did.
    fn refilter(&mut self) -> bool {
        let mut value = self.search.value();
        // `EditBox`'s default `maxLength`.
        if value.chars().count() > 32 {
            value = value.chars().take(32).collect();
            self.search.set_value(&value);
        }
        if value == self.filter {
            return false;
        }
        self.filter = value;
        let filter = self.filter.trim_matches(|c: char| c <= ' ').to_lowercase();
        self.shown = (0..self.items.len())
            .filter(|&i| filter.is_empty() || self.items[i].lower.iter().any(|s| s.contains(&filter)))
            .collect();
        true
    }
}

/// A list widget's state and value: a config option or an item's scale.
#[derive(Clone, Copy)]
enum Entry {
    Option(usize),
    Scaling,
    Item(usize),
}

#[derive(Default)]
struct Screens {
    items: Option<ItemScaling>,
    scroll: f32,
    /// The pointer's last y while the scrollbar is held.
    bar: Option<f32>,
    /// The focused widget, in Tab order.
    focus: Option<usize>,
    /// `canChangeValue` of a focused slider.
    editing: bool,
    /// The slider being dragged (a list widget) and where its handle is.
    dragging: Option<(usize, f64)>,
    size: [f32; 2],
    closing: bool,
}

impl Screens {
    fn top(&self) -> f32 {
        if self.items.is_some() { 48.0 } else { 33.0 }
    }

    fn bottom(&self) -> f32 {
        self.size[1] - 33.0
    }

    /// The list's widgets, two to a row except the scaling button.
    fn entries(&self) -> usize {
        match &self.items {
            Some(items) => items.shown.len(),
            None => SCALING + 1,
        }
    }

    fn entry(&self, i: usize) -> Entry {
        match &self.items {
            Some(items) => Entry::Item(items.shown[i]),
            None if i == SCALING => Entry::Scaling,
            None => Entry::Option(i),
        }
    }

    fn content(&self) -> f32 {
        (self.entries().div_ceil(2)) as f32 * ROW + 4.0
    }

    fn max_scroll(&self) -> f32 {
        (self.content() - (self.bottom() - self.top())).max(0.0)
    }

    fn scroll_to(&mut self, scroll: f32) {
        self.scroll = scroll.clamp(0.0, self.max_scroll());
    }

    fn dim(&self, i: usize) -> Dim {
        let cx = (self.size[0] / 2.0).floor() as i32;
        let x = if i % 2 == 0 { cx - 155 } else { cx + 5 };
        let y = (self.top() + 2.0 - self.scroll) as i32 + (i / 2) as i32 * ROW as i32;
        Dim::new(x, y, 150, 20)
    }

    fn done_dim(&self) -> Dim {
        Dim::new((self.size[0] / 2.0).floor() as i32 - 100, self.size[1] as i32 - 27, 200, 20)
    }

    fn scrollbar_x(&self) -> f32 {
        (self.size[0] / 2.0).floor() + 163.0
    }

    /// The scroller's y and height, when the list scrolls.
    fn thumb(&self) -> Option<(f32, f32)> {
        let (height, content) = (self.bottom() - self.top(), self.content());
        if content <= height {
            return None;
        }
        let bar = (height * height / content).trunc().max(32.0).min(height - 8.0).floor();
        Some((self.top() + (self.scroll / (content - height) * (height - bar)).floor(), bar))
    }

    /// The first focus index of the list's widgets: the search box comes before them.
    fn first_entry(&self) -> usize {
        usize::from(self.items.is_some())
    }

    fn done_focus(&self) -> usize {
        self.first_entry() + self.entries()
    }

    /// The list widget under the pointer.
    fn hovered(&self, x: f64, y: f64) -> Option<usize> {
        if y < f64::from(self.top()) || y >= f64::from(self.bottom()) {
            return None;
        }
        (0..self.entries()).find(|&i| self.dim(i).contains(x, y))
    }

    /// A slider's range and value.
    fn range(&self, entry: Entry) -> Option<(i32, i32, i32)> {
        match entry {
            Entry::Option(o) => match OPTIONS[o].kind {
                Kind::Slider(min, max, get, _) => Some((min, max, config::read(get))),
                Kind::Toggle(..) => None,
            },
            Entry::Item(i) => {
                let description_id = &self.items.as_ref()?.items[i].description_id;
                Some((1, 100, config::read(|c| c.item_scaling_factors.get(description_id).copied().unwrap_or(100))))
            }
            Entry::Scaling => None,
        }
    }

    /// `OptionInstance.set`: only a changed value is stored and saved.
    fn set_slider(&mut self, entry: Entry, value: i32) {
        let Some((min, max, old)) = self.range(entry) else { return };
        let value = value.clamp(min, max);
        if value == old {
            return;
        }
        match entry {
            Entry::Option(o) => {
                if let Kind::Slider(_, _, _, set) = OPTIONS[o].kind {
                    config::change(|c| set(c, value));
                }
            }
            Entry::Item(i) => {
                if let Some(items) = &self.items {
                    let description_id = items.items[i].description_id.clone();
                    config::change(|c| {
                        c.item_scaling_factors.insert(description_id, value);
                    });
                }
            }
            Entry::Scaling => {}
        }
    }

    fn drag_slider(&mut self, i: usize, mouse_x: f64) {
        let dim = self.dim(i);
        let position = ((mouse_x - f64::from(dim.x + 4)) / f64::from(dim.width - 8)).clamp(0.0, 1.0);
        self.dragging = Some((i, position));
        let entry = self.entry(i);
        if let Some((min, max, _)) = self.range(entry) {
            self.set_slider(entry, from_slider(position, min, max));
        }
    }

    fn open_items(&mut self, host: &dyn ClientHost) {
        *self = Screens { items: Some(ItemScaling::new(host)), size: self.size, ..Screens::default() };
    }

    /// `onClose`: the item screen goes back to the settings, the settings to their parent.
    fn leave(&mut self) {
        if self.items.is_some() {
            *self = Screens { size: self.size, ..Screens::default() };
        } else {
            self.closing = true;
        }
    }

    /// A press on the list widget `i`: a left click, or Enter or Space on the focused one.
    fn activate(&mut self, host: &dyn ClientHost, i: usize) {
        match self.entry(i) {
            Entry::Option(o) => match OPTIONS[o].kind {
                Kind::Toggle(get, set) => {
                    click(host);
                    let value = !config::read(get);
                    config::change(|c| set(c, value));
                }
                // `AbstractSliderButton`: Enter turns the arrow keys on and off.
                Kind::Slider(..) => self.editing = !self.editing,
            },
            Entry::Item(_) => self.editing = !self.editing,
            Entry::Scaling => {
                click(host);
                self.open_items(host);
            }
        }
    }

    fn label(&self, entry: Entry) -> (Text, Text) {
        match entry {
            Entry::Option(o) => {
                let option = &OPTIONS[o];
                let value = match option.kind {
                    Kind::Toggle(get, _) => tr(if config::read(get) { "options.on" } else { "options.off" }),
                    Kind::Slider(_, _, get, _) => Text::literal(config::read(get).to_string()),
                };
                (value_label(tr(&key(option.name)), value), tr(&key(&format!("{}.desc", option.name))))
            }
            Entry::Scaling => (tr(&key("itemScalingFactors")), tr(&key("itemScalingFactors.desc"))),
            Entry::Item(i) => {
                let description_id = self.items.as_ref().map_or("", |s| s.items[i].description_id.as_str());
                let value = self.range(entry).map_or(100, |(_, _, v)| v);
                (
                    value_label(tr(description_id), Text::literal(value.to_string())),
                    Text::translate("bactromod.options.itemScalingFactors.itemDesc", vec![tr(description_id)]),
                )
            }
        }
    }

    fn render(&mut self, g: &mut Gfx, in_world: bool) -> Option<Text> {
        let [width, height] = self.size;
        let w = width as i32;
        let (top, bottom) = (self.top(), self.bottom());
        self.scroll_to(self.scroll);

        g.draw.blur_behind();
        g.draw.draw_menu_background([0.0, 0.0, width, height], in_world);
        let prefix = if in_world { "inworld_" } else { "" };
        let list_height = bottom as i32 - top as i32;
        g.blit(
            &format!("gui/{prefix}menu_list_background"),
            0,
            top as i32,
            [width, bottom + self.scroll.floor()],
            w,
            list_height,
            [32, 32],
            WHITE,
        );

        let (mouse_x, mouse_y) = (g.mouse_x, g.mouse_y);
        let in_list = (mouse_y as f32) >= top && (mouse_y as f32) < bottom;
        let hovered = self.hovered(f64::from(mouse_x), f64::from(mouse_y));
        let mut tooltip = None;
        if g.enable_scissor(0, top as i32, w, bottom as i32) {
            if !in_list {
                g.mouse_y = -1;
            }
            let first = self.first_entry();
            for i in 0..self.entries() {
                let dim = self.dim(i);
                if dim.y_limit() <= top as i32 || dim.y >= bottom as i32 {
                    continue;
                }
                let entry = self.entry(i);
                let focused = self.focus == Some(first + i);
                let (label, description) = self.label(entry);
                match self.range(entry) {
                    Some((min, max, value)) => {
                        let position = match self.dragging {
                            Some((slider, position)) if slider == i => position,
                            _ => to_slider(value, min, max),
                        };
                        let dragging = self.dragging.is_some_and(|(slider, _)| slider == i);
                        render_slider(g, dim, position, &label, focused, focused && self.editing, dragging);
                    }
                    None => Button { dim, active: true, focused }.render(g, &label),
                }
                if hovered == Some(i) {
                    tooltip = Some(description);
                }
            }
            g.mouse_y = mouse_y;
            g.disable_scissor();
        }

        g.blit(&format!("gui/{prefix}header_separator"), 0, top as i32 - 2, [0.0, 0.0], w, 2, [32, 2], WHITE);
        g.blit(&format!("gui/{prefix}footer_separator"), 0, bottom as i32, [0.0, 0.0], w, 2, [32, 2], WHITE);
        if let Some((y, size)) = self.thumb() {
            let x = self.scrollbar_x() as i32;
            g.blit_sprite("widget/scroller_background", x, top as i32, 6, list_height);
            g.blit_sprite("widget/scroller", x, y as i32, 6, size as i32);
            if Dim::new(x, top as i32, 6, list_height).contains(f64::from(mouse_x), f64::from(mouse_y)) {
                g.request_cursor(if self.bar.is_some() { CursorShape::ResizeNs } else { CursorShape::PointingHand });
            }
        }

        match &mut self.items {
            Some(items) => {
                let title = tr("bactromod.options.title").append(Text::literal(" - ")).append(tr(&key("itemScalingFactors")));
                g.centered_text(&title, w / 2, 7, WHITE);
                items.search.dim = Dim::new(w / 2 - 100, 20, 200, 20);
                items.search.render(g, None);
                if items.search.value().is_empty() && !items.search.is_focused() {
                    let hint = italic(colored(tr(&key("search")), "gray"));
                    g.text(&hint, w / 2 - 100 + 4, 20 + 6, WHITE);
                }
            }
            None => g.centered_text(&tr("bactromod.options.title"), w / 2, 12, WHITE),
        }
        let done = self.done_dim();
        Button { dim: done, active: true, focused: self.focus == Some(self.done_focus()) }.render(g, &tr("gui.done"));
        tooltip
    }

    fn press(&mut self, cx: &Cx, e: &MouseEvent) {
        if e.button == 0
            && self.thumb().is_some()
            && e.x >= f64::from(self.scrollbar_x())
            && e.x <= f64::from(self.scrollbar_x() + 6.0)
            && e.y >= f64::from(self.top())
            && e.y < f64::from(self.bottom())
        {
            self.bar = Some(e.y as f32);
            return;
        }
        if let Some(items) = &mut self.items {
            if e.button == 0 && items.search.dim.contains(e.x, e.y) {
                items.search.set_focused(cx, true);
                items.search.mouse_clicked(cx, e);
                self.focus = Some(0);
                self.editing = false;
                return;
            }
        }
        if e.button != 0 {
            return;
        }
        let target = if self.done_dim().contains(e.x, e.y) {
            Some(self.done_focus())
        } else {
            self.hovered(e.x, e.y).map(|i| self.first_entry() + i)
        };
        let Some(target) = target else { return };
        self.set_focus(cx, Some(target));
        self.editing = false;
        if target == self.done_focus() {
            click(cx.host);
            self.leave();
            return;
        }
        let i = target - self.first_entry();
        if self.range(self.entry(i)).is_some() {
            self.drag_slider(i, e.x);
        } else {
            self.activate(cx.host, i);
        }
    }

    fn set_focus(&mut self, cx: &Cx, focus: Option<usize>) {
        self.focus = focus;
        if let Some(items) = &mut self.items {
            items.search.set_focused(cx, focus == Some(0));
        }
    }

    fn key(&mut self, cx: &Cx, e: &KeyEvent) {
        match e.name() {
            "escape" => self.leave(),
            "tab" => {
                let count = self.done_focus() + 1;
                let next = match (self.focus, e.has_shift_down()) {
                    (None, false) => 0,
                    (None, true) => count - 1,
                    (Some(f), false) => (f + 1) % count,
                    (Some(f), true) => (f + count - 1) % count,
                };
                self.set_focus(cx, Some(next));
                let first = self.first_entry();
                if next >= first && next < self.done_focus() {
                    let i = next - first;
                    self.editing = self.range(self.entry(i)).is_some();
                    // `ensureVisible`
                    let dim = self.dim(i);
                    let (top, bottom) = (self.top() as i32, self.bottom() as i32);
                    if dim.y < top {
                        self.scroll_to(self.scroll - (top - dim.y) as f32 - 2.0);
                    } else if dim.y_limit() > bottom {
                        self.scroll_to(self.scroll + (dim.y_limit() - bottom) as f32 + 2.0);
                    }
                } else {
                    self.editing = false;
                }
            }
            _ => {
                if self.items.is_some() && self.focus == Some(0) {
                    let changed = self.items.as_mut().is_some_and(|items| {
                        items.search.key_pressed(cx, e);
                        items.refilter()
                    });
                    if changed {
                        self.scroll = 0.0;
                    }
                    return;
                }
                let Some(focus) = self.focus else { return };
                if e.is_selection() {
                    if focus == self.done_focus() {
                        click(cx.host);
                        self.leave();
                    } else {
                        self.activate(cx.host, focus - self.first_entry());
                    }
                    return;
                }
                let step = match e.name() {
                    "left" => -1,
                    "right" => 1,
                    _ => return,
                };
                if self.editing && focus >= self.first_entry() && focus < self.done_focus() {
                    let entry = self.entry(focus - self.first_entry());
                    if let Some((_, _, value)) = self.range(entry) {
                        self.set_slider(entry, value + step);
                    }
                }
            }
        }
    }

    fn typed(&mut self, cx: &Cx, c: char) {
        let changed = self.items.as_mut().is_some_and(|items| {
            items.search.char_typed(cx, c);
            items.refilter()
        });
        if changed {
            self.scroll = 0.0;
        }
    }
}

/// `AbstractSliderButton.extractWidgetRenderState`.
fn render_slider(g: &mut Gfx, d: Dim, position: f64, label: &Text, focused: bool, editing: bool, dragging: bool) {
    let hovered = g.mouse_over(d);
    let background = if focused && !editing { "widget/slider_highlighted" } else { "widget/slider" };
    g.blit_sprite(background, d.x, d.y, d.width, d.height);
    let handle =
        if hovered || dragging || editing { "widget/slider_handle_highlighted" } else { "widget/slider_handle" };
    g.blit_sprite(handle, d.x + (position * f64::from(d.width - 8)) as i32, d.y, 8, d.height);
    g.scrolling_text(label, d.x + 2, d.x_limit() - 2, d.y, d.y_limit(), WHITE);
    if hovered {
        g.request_cursor(if dragging { CursorShape::ResizeEw } else { CursorShape::PointingHand });
    }
}

fn click(host: &dyn ClientHost) {
    host.play_local_sound(&SoundPlay::ui("minecraft:ui.button.click"), 0);
}

thread_local! {
    static SCREENS: RefCell<Option<Screens>> = const { RefCell::new(None) };
}

fn with<R>(host: &dyn ClientHost, f: impl FnOnce(&mut Screens, &Cx) -> R) -> Option<R> {
    SCREENS.with(|screens| {
        let mut screens = screens.try_borrow_mut().ok()?;
        let screens = screens.get_or_insert_with(Screens::default);
        let size = screens.size;
        let cx = Cx { host, width: size[0] as i32, height: size[1] as i32 };
        Some(f(screens, &cx))
    })
}

pub(crate) fn render(host: &dyn ClientHost, draw: &mut dyn DrawContext, mouse: [f32; 2]) {
    crate::read_items(host);
    if crate::take_button_sound() {
        click(host);
    }
    let size = draw.size();
    let in_world = host.local_player().is_some();
    let ticks = draw.game_time_delta_ticks();
    with(host, |screens, _| {
        screens.size = [size[0] as f32, size[1] as f32];
        let cx = Cx { host, width: screens.size[0] as i32, height: screens.size[1] as i32 };
        let unused = Cell::new(None);
        let (hover, lines) = (Cell::new(None), Cell::new(None));
        let tooltip = {
            let mut g = Gfx {
                cx: &cx,
                draw: &mut *draw,
                mouse_x: mouse[0] as i32,
                mouse_y: mouse[1] as i32,
                a: ticks,
                tooltip: &unused,
                hover: &hover,
                lines: &lines,
                list: (screens.top() as i32, screens.bottom() as i32),
            };
            screens.render(&mut g, in_world)
        };
        if let Some(tooltip) = tooltip {
            let lines = cx.split(&tooltip, TOOLTIP_WIDTH);
            if let Err(e) = draw.gui_tooltip(&lines, mouse) {
                eprintln!("[BactroMod] WARN tooltip refused: {e:?}");
            }
        }
    });
}

fn event(at: [f32; 2], button: i32, modifiers: u32) -> MouseEvent {
    MouseEvent { x: f64::from(at[0]), y: f64::from(at[1]), button: button.max(0) as u32, modifiers }
}

pub(crate) fn mouse_pressed(host: &dyn ClientHost, at: [f32; 2], button: i32, modifiers: u32) {
    with(host, |screens, cx| screens.press(cx, &event(at, button, modifiers)));
}

pub(crate) fn mouse_released(host: &dyn ClientHost, button: i32) {
    if button != 0 {
        return;
    }
    let slid = SCREENS.with(|screens| {
        screens.borrow_mut().as_mut().is_some_and(|screens| {
            screens.bar = None;
            screens.dragging.take().is_some()
        })
    });
    // `AbstractSliderButton.onRelease` plays the click.
    if slid {
        click(host);
    }
}

pub(crate) fn mouse_dragged(host: &dyn ClientHost, at: [f32; 2], button: i32, modifiers: u32) {
    with(host, |screens, cx| {
        let e = event(at, button, modifiers);
        if let Some(last) = screens.bar {
            // `AbstractScrollArea.mouseDragged`
            let (top, bottom) = (screens.top(), screens.bottom());
            let y = e.y as f32;
            if y < top {
                screens.scroll = 0.0;
            } else if y > bottom {
                screens.scroll = screens.max_scroll();
            } else if let Some((_, size)) = screens.thumb() {
                let rate = (screens.max_scroll().max(1.0) / (bottom - top - size)).max(1.0);
                screens.scroll_to(screens.scroll + (y - last) * rate);
            }
            screens.bar = Some(y);
        } else if let Some((i, _)) = screens.dragging {
            screens.drag_slider(i, e.x);
        } else if let Some(items) = &mut screens.items {
            items.search.mouse_dragged(cx, &e);
        }
    });
}

pub(crate) fn scrolled(by: f32) {
    SCREENS.with(|screens| {
        if let Some(screens) = screens.borrow_mut().as_mut() {
            screens.scroll_to(screens.scroll - by * ROW / 2.0);
        }
    });
}

pub(crate) fn key_pressed(host: &dyn ClientHost, key: &str, modifiers: u32) {
    with(host, |screens, cx| screens.key(cx, &KeyEvent { key, modifiers }));
}

pub(crate) fn char_typed(host: &dyn ClientHost, c: char) {
    with(host, |screens, cx| screens.typed(cx, c));
}

/// Closes a finished screen, and forgets one the game has closed.
pub(crate) fn frame(host: &mut dyn ClientHost) {
    let open = host.mod_screen() == Some(crate::MOD_ID);
    let closing = SCREENS.with(|screens| {
        let mut screens = screens.borrow_mut();
        let closing = screens.as_ref().is_some_and(|s| s.closing);
        if closing || !open {
            *screens = None;
        }
        closing
    });
    if closing && open {
        host.mod_screen_close(crate::MOD_ID);
    }
}
