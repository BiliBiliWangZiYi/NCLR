//! The mod's own screens: the five bars, the food finder and the food browser.
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use mod_api::client::widgets::{Outcome, TextField, WidgetId, Widgets};
use mod_api::{ClientHost, DrawContext, Flow, Identifier, ItemStack, ScreenView, SoundPlay, Text};

use crate::client::{client, filled, picture};
use crate::finder::Finder;
use crate::nutrient::{ALL, COUNT, FAT, MAX};
use crate::{ID, effects, lock, text};

pub const PAD: i32 = 8;
pub const GAP: i32 = 4;
pub const LINE: i32 = 9;
pub const ICON: i32 = 16;
pub const TEXT: u32 = 0xFF3F_3F3F;
pub const HOVER: u32 = 0x3000_0000;
const BAR: [i32; 2] = [101, 5];
const BARS_SIZE: [i32; 2] = [101, 50];
const ROW: i32 = 22;
const LOW: u32 = 0xFFE0_5A5A;
const TARGET: u32 = 0xFF6A_DE6A;
const PASSED: u32 = 0xFFFF_FFFF;
const MEAL: u32 = 0x70FF_FFFF;
const KETOSIS: u32 = 0xFFF2_F200;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn has(&self, [x, y]: [i32; 2]) -> bool {
        (self.x..self.x + self.w).contains(&x) && (self.y..self.y + self.h).contains(&y)
    }

    pub fn floats(&self) -> [f32; 4] {
        [self.x, self.y, self.w, self.h].map(|v| v as f32)
    }
}

/// A draw context with the few calls the screens make.
pub struct Painter<'a> {
    pub draw: &'a mut dyn DrawContext,
    pub host: &'a dyn ClientHost,
}

impl Painter<'_> {
    pub fn panel(&mut self, at: Rect) {
        // This call wants the sprite's whole name, unlike `sprite`.
        self.draw.gui_nine_slice("dynamicnutrition:gui/sprites/panel", at.floats(), u32::MAX);
    }

    pub fn fill(&mut self, at: Rect, color: u32) {
        self.draw.fill(at.floats(), color);
    }

    pub fn text(&mut self, text: &str, [x, y]: [i32; 2], color: u32) {
        self.draw.text(text, [x as f32, y as f32], color, false);
    }

    pub fn width(&self, text: &str) -> i32 {
        self.draw.text_width(text).ceil() as i32
    }

    /// As much of `text` as fits.
    pub fn cut(&self, text: &str, room: i32) -> String {
        let mut end = text.len();
        while end > 0 && self.width(&text[..end]) > room {
            end = text[..end].char_indices().next_back().map_or(0, |(at, _)| at);
        }
        text[..end].to_owned()
    }

    pub fn item(&mut self, id: &str, [x, y]: [i32; 2]) {
        let key = Identifier::parse(id).ok().and_then(|id| self.host.item_key(&id));
        if let Some(key) = key {
            self.draw.item_stack(&ItemStack::of(key), [x as f32, y as f32], ICON as f32);
        }
    }

    pub fn string(&self, key: &str) -> String {
        self.host.text_string(&text::say(key)).unwrap_or_else(|_| key.to_owned())
    }

    pub fn tooltip(&mut self, lines: &[Text], [x, y]: [i32; 2]) {
        let _ = self.draw.gui_tooltip(lines, [x as f32, y as f32]);
    }

    /// One of the small buttons, lit while the pointer is on it.
    pub fn button(&mut self, button: &ImageButton, lit: bool, mouse: [i32; 2]) {
        let on = button.at.has(mouse);
        let Rect { x, y, w, h } = button.at;
        let from = if on || lit { w + 1 } else { 0 };
        picture(self.draw, button.image, [x, y], [from, 0], [w, h], [w * 2 + 1, h]);
        if on {
            self.tooltip(&[text::say(button.tip)], mouse);
        }
    }
}

pub struct ImageButton {
    pub at: Rect,
    image: &'static str,
    tip: &'static str,
}

impl ImageButton {
    pub fn back(x: i32, y: i32) -> Self {
        let at = Rect { x, y, w: 10, h: 8 };
        Self { at, image: "dynamicnutrition:textures/gui/arrows.png", tip: "gui.back" }
    }

    /// The others end at `right`.
    fn help(right: i32, y: i32) -> Self {
        let at = Rect { x: right - 7, y: y - 1, w: 7, h: 9 };
        let tip = "screen.dynamicnutrition.finder.suggest";
        Self { at, image: "dynamicnutrition:textures/gui/help.png", tip }
    }

    pub fn crate_(right: i32, y: i32) -> Self {
        let at = Rect { x: right - 8, y: y - 1, w: 8, h: 9 };
        let tip = "screen.dynamicnutrition.finder.browse";
        Self { at, image: "dynamicnutrition:textures/gui/crate.png", tip }
    }

    pub fn star(right: i32, y: i32) -> Self {
        let at = Rect { x: right - 9, y: y - 1, w: 9, h: 9 };
        let tip = "screen.dynamicnutrition.finder.best";
        Self { at, image: "dynamicnutrition:textures/gui/star.png", tip }
    }
}

/// Where everything of the bars' screen is; it depends on the language.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Bars {
    panel: Rect,
    bar_x: i32,
    value_x: i32,
}

impl Bars {
    fn new([width, height]: [i32; 2], label: i32, value: i32) -> Self {
        let w = PAD + ICON + GAP + label + GAP + BAR[0] + GAP + value + PAD;
        let h = PAD + LINE + GAP + COUNT as i32 * ROW + PAD;
        let panel = Rect { x: (width - w) / 2, y: (height - h) / 2, w, h };
        let bar_x = panel.x + PAD + ICON + GAP + label + GAP;
        Self { panel, bar_x, value_x: bar_x + BAR[0] + GAP }
    }

    fn row(&self, n: usize) -> i32 {
        self.panel.y + PAD + LINE + GAP + n as i32 * ROW
    }

    /// The part of a row that opens the finder.
    fn name(&self, n: usize) -> Rect {
        let x = self.panel.x + PAD;
        Rect { x, y: self.row(n), w: self.bar_x - GAP - x, h: ROW }
    }

    fn back(&self) -> ImageButton {
        ImageButton::back(self.panel.x + PAD, self.panel.y + PAD)
    }

    fn help(&self) -> ImageButton {
        ImageButton::help(self.panel.x + self.panel.w - PAD, self.panel.y + PAD)
    }
}

fn draw_bars(painter: &mut Painter<'_>, mouse: [i32; 2]) -> Bars {
    let names = ALL.each_ref().map(|nutrient| painter.string(&nutrient.label()));
    let label = names.iter().map(|name| painter.width(name)).max().unwrap_or(0);
    let most = painter.width("100%");
    let bars = Bars::new(painter.draw.size().map(|v| v as i32), label, most);
    painter.panel(bars.panel);
    let title = painter.string("screen.dynamicnutrition.title");
    let title_x = bars.panel.x + (bars.panel.w - painter.width(&title)) / 2;
    painter.text(&title, [title_x, bars.panel.y + PAD], TEXT);
    let (nutrition, meal, strong) = {
        let client = client();
        let strong: [f32; COUNT * 2] = std::array::from_fn(|effect| client.fraction(effect));
        (client.nutrition.clone().unwrap_or_default(), client.meal, strong)
    };
    let mut tip = Vec::new();
    for (n, nutrient) in ALL.iter().enumerate() {
        let row = bars.row(n);
        let text_y = row + (ROW - LINE) / 2;
        let bar = Rect { x: bars.bar_x, y: row + (ROW - BAR[1]) / 2, w: BAR[0], h: BAR[1] };
        painter.item(nutrient.icon, [bars.panel.x + PAD, row + (ROW - ICON) / 2]);
        painter.text(&names[n], [bars.panel.x + PAD + ICON + GAP, text_y], TEXT);
        if bars.name(n).has(mouse) {
            painter.fill(bars.name(n), HOVER);
            tip = vec![text::say("screen.dynamicnutrition.finder.hint")];
        }
        let value = nutrition.shown(n);
        draw_bar(painter, n, bar, value as f32, meal[n]);
        let ketosis = n == FAT && nutrition.ketosis;
        let shown = format!("{value}%");
        let width = painter.width(&shown);
        let at = [bars.value_x + most - width, text_y];
        let color = if ketosis { KETOSIS } else { TEXT };
        painter.draw.text(&shown, at.map(|v| v as f32), color, ketosis);
        if ketosis && (Rect { x: at[0], y: row, w: width, h: ROW }).has(mouse) {
            tip = vec![text::say("screen.dynamicnutrition.ketosis")];
        }
        if bar.has(mouse) {
            let line = |good: bool, key: &str, at: f32| {
                let effect = effects::of(n, good);
                let at = Text::literal((at.round() as i32).to_string());
                let key = format!("screen.dynamicnutrition.effect_{key}");
                (strong[effect] > 0.0).then(|| Text::translate(key, vec![at, effects::name(effect)]))
            };
            let above = line(true, "above", nutrient.target);
            tip = above.into_iter().chain(line(false, "below", nutrient.low)).collect();
        }
    }
    painter.button(&bars.back(), false, mouse);
    painter.button(&bars.help(), false, mouse);
    if !tip.is_empty() {
        painter.tooltip(&tip, mouse);
    }
    bars
}

fn draw_bar(painter: &mut Painter<'_>, n: usize, at: Rect, value: f32, gain: i32) {
    let image = "dynamicnutrition:textures/gui/bars.png";
    let track = n as i32 * BAR[1] * 2;
    picture(painter.draw, image, [at.x, at.y], [0, track], BAR, BARS_SIZE);
    let now = filled(BAR[0], value);
    if now > 0 {
        picture(painter.draw, image, [at.x, at.y], [0, track + BAR[1]], [now, BAR[1]], BARS_SIZE);
    }
    let then = filled(BAR[0], value + gain as f32);
    if then > now {
        painter.fill(Rect { x: at.x + now, y: at.y + 1, w: then - now, h: at.h - 2 }, MEAL);
    }
    for (line, color) in [(ALL[n].low, LOW), (ALL[n].target, TARGET)] {
        let x = at.x + (BAR[0] as f32 * line / MAX).round() as i32;
        let color = if value >= line { PASSED } else { color };
        painter.fill(Rect { x, w: 1, ..at }, color);
    }
}

enum Page {
    Bars(Option<Bars>),
    Finder(Box<Finder>, Widgets, WidgetId),
}

impl Page {
    fn finder(finder: Finder) -> Self {
        let mut widgets = Widgets::new();
        let mut field = TextField::new([0.0, 0.0, 10.0, 16.0], 64);
        field.message = "Search".into();
        let field = widgets.add_text_field(field);
        Self::Finder(Box::new(finder), widgets, field)
    }
}

/// What a hook that may only read the game asks the next tick to do.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Ask {
    Open,
    Close,
}

/// The open pages, the one on top last.
static PAGES: Mutex<Vec<Page>> = Mutex::new(Vec::new());
static ASKED: Mutex<Option<Ask>> = Mutex::new(None);
/// The bars were opened from the inventory, so leaving them goes back to it.
static FROM_INVENTORY: AtomicBool = AtomicBool::new(false);

pub fn ask_open() {
    *lock(&ASKED) = Some(Ask::Open);
}

fn back(pages: &mut Vec<Page>) {
    pages.pop();
    if pages.is_empty() {
        *lock(&ASKED) = Some(Ask::Close);
    }
}

/// Our screen is the one open.
pub fn ours(host: &dyn ClientHost) -> bool {
    host.mod_screen() == Some(ID)
}

pub fn tick(host: &mut dyn ClientHost) {
    if host.consume_click(ID, crate::KEY) {
        ask_open();
    }
    let asked = lock(&ASKED).take();
    match asked {
        Some(Ask::Open) => {
            // A mod's screen does not open over another one.
            let covered = host.current_screen().is_some() && host.close_screen();
            FROM_INVENTORY.store(covered, Ordering::Relaxed);
            *lock(&PAGES) = vec![Page::Bars(None)];
            if !host.mod_screen_open(ID) {
                lock(&PAGES).clear();
            }
        }
        Some(Ask::Close) => {
            host.mod_screen_close(ID);
            go_back_to_inventory(host);
        }
        None => {}
    }
    if !ours(host) {
        // Escape: from the bars it goes back too, from the finder it closes everything.
        let left = lock(&PAGES).split_off(0);
        if matches!(left.last(), Some(Page::Bars(_))) {
            go_back_to_inventory(host);
        }
    }
}

fn go_back_to_inventory(host: &mut dyn ClientHost) {
    if FROM_INVENTORY.swap(false, Ordering::Relaxed) {
        host.open_inventory();
    }
}

fn point(screen: &ScreenView<'_>) -> [i32; 2] {
    screen.mouse.map(|v| v.floor() as i32)
}

pub fn draw(host: &dyn ClientHost, draw: &mut dyn DrawContext, screen: &ScreenView<'_>) {
    let mouse = point(screen);
    let mut painter = Painter { draw, host };
    match lock(&PAGES).last_mut() {
        Some(Page::Bars(bars)) => *bars = Some(draw_bars(&mut painter, mouse)),
        Some(Page::Finder(finder, widgets, field)) => {
            finder.draw(&mut painter, (widgets, *field), screen.mouse, mouse);
        }
        None => {}
    }
}

pub fn pressed(host: &dyn ClientHost, screen: &ScreenView<'_>, button: i32, modifiers: u32) -> Flow {
    let mouse = point(screen);
    let mut pages = lock(&PAGES);
    let mut next = None;
    let mut leave = false;
    match pages.last_mut() {
        Some(Page::Bars(Some(bars))) if button == 0 => {
            leave = bars.back().at.has(mouse);
            if bars.help().at.has(mouse) {
                next = Some(Finder::new(None));
            } else if let Some(n) = (0..COUNT).find(|n| bars.name(*n).has(mouse)) {
                next = Some(Finder::new(Some(n)));
            }
        }
        Some(Page::Finder(finder, widgets, _)) => {
            if button == 0 && !finder.covers(mouse) {
                leave = finder.back().at.has(mouse);
                if finder.browse().is_some_and(|browse| browse.at.has(mouse)) {
                    next = Some(Finder::browser());
                }
            }
            if !leave && next.is_none() {
                if button == 0 && finder.press(mouse) {
                    widgets.set_focus(host, None);
                } else {
                    widgets.mouse_pressed(host, screen.mouse, button, modifiers);
                }
            }
        }
        _ => {}
    }
    if leave || next.is_some() {
        click(host);
    }
    if leave {
        back(&mut pages);
    }
    pages.extend(next.map(Page::finder));
    Flow::Cancel
}

fn click(host: &dyn ClientHost) {
    host.play_local_sound(&SoundPlay::ui("minecraft:ui.button.click"), 0);
}

pub fn dragged(host: &dyn ClientHost, screen: &ScreenView<'_>, button: i32) -> Flow {
    if let Some(Page::Finder(finder, widgets, _)) = lock(&PAGES).last_mut()
        && !finder.drag(point(screen)[1])
    {
        widgets.mouse_dragged(host, screen.mouse, button);
    }
    Flow::Cancel
}

pub fn released(button: i32) -> Flow {
    if let Some(Page::Finder(finder, widgets, _)) = lock(&PAGES).last_mut() {
        finder.release();
        widgets.mouse_released(button);
    }
    Flow::Cancel
}

pub fn scrolled(by: f64) -> Flow {
    if let Some(Page::Finder(finder, ..)) = lock(&PAGES).last_mut() {
        finder.scroll(by);
    }
    Flow::Cancel
}

/// The mod's key and the inventory's go back a page; Escape is the game's, and closes them all.
pub fn key(host: &dyn ClientHost, key: &str, modifiers: u32) -> Flow {
    let mut pages = lock(&PAGES);
    if let Some(Page::Finder(finder, widgets, _)) = pages.last_mut()
        && widgets.focused().is_some()
    {
        if key == "key.keyboard.escape" {
            return Flow::Continue;
        }
        if let Outcome::Changed(field) = widgets.key_pressed(host, key, modifiers) {
            finder.search(widgets.text_field(field).map_or("", |field| field.value()));
        }
        return Flow::Cancel;
    }
    let ours = host.mod_key(ID, crate::KEY).is_some_and(|(bound, _)| bound == key);
    if ours || is_inventory_key(host, key) {
        back(&mut pages);
        return Flow::Cancel;
    }
    Flow::Continue
}

fn is_inventory_key(host: &dyn ClientHost, key: &str) -> bool {
    let binds = host.all_keybinds();
    binds.iter().any(|bind| bind.owner.is_empty() && bind.id == "key.inventory" && bind.key == key)
}

pub fn typed(host: &dyn ClientHost, c: char) -> Flow {
    if let Some(Page::Finder(finder, widgets, _)) = lock(&PAGES).last_mut()
        && let Outcome::Changed(field) = widgets.char_typed(host, c)
    {
        finder.search(widgets.text_field(field).map_or("", |field| field.value()));
    }
    Flow::Cancel
}

const BUTTON: i32 = 9;
const INVENTORY: [i32; 2] = [176, 166];

/// The small button on the inventory.
fn inventory_button([left, top]: [i32; 2], nudge: [i32; 2]) -> Rect {
    let x = (163 + nudge[0]).clamp(0, INVENTORY[0] - BUTTON);
    let y = (4 + nudge[1]).clamp(0, INVENTORY[1] - BUTTON);
    Rect { x: left + x, y: top + y, w: BUTTON, h: BUTTON }
}

fn on_inventory(screen: &ScreenView<'_>) -> Option<Rect> {
    use crate::settings::{BUTTON, BUTTON_X, BUTTON_Y};
    let [x, y, ..] = screen.rect.map(|v| v as i32);
    let shown = screen.id == "inventory" && screen.menu.is_none_or(|menu| menu.ends_with("inventory"));
    (shown && BUTTON.on()).then(|| inventory_button([x, y], [BUTTON_X.get(), BUTTON_Y.get()]))
}

pub fn draw_button(draw: &mut dyn DrawContext, screen: &ScreenView<'_>) {
    let Some(at) = on_inventory(screen) else {
        return;
    };
    draw.sprite("minecraft:hud/food_full", [0.0, 0.0, 9.0, 9.0], at.floats(), None);
    if at.has(point(screen)) {
        draw.fill(at.floats(), 0x50FF_FFFF);
        let _ = draw.gui_tooltip(&[text::say("screen.dynamicnutrition.title")], screen.mouse);
    }
}

pub fn press_button(host: &dyn ClientHost, screen: &ScreenView<'_>, button: i32) -> Flow {
    if button == 0 && on_inventory(screen).is_some_and(|at| at.has(point(screen))) {
        click(host);
        ask_open();
        return Flow::Cancel;
    }
    Flow::Continue
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bars_are_laid_out_as_in_java() {
        let bars = Bars::new([427, 240], 40, 24);
        assert_eq!(bars.panel, Rect { x: 109, y: 50, w: 209, h: 139 });
        assert_eq!((bars.bar_x, bars.value_x), (109 + 8 + 16 + 4 + 40 + 4, 286));
        assert_eq!(bars.row(4), 50 + 8 + 9 + 4 + 88);
        assert!(bars.name(0).has([117, 71]) && !bars.name(0).has([bars.bar_x, 71]));
    }

    #[test]
    fn the_inventory_button_stays_on_the_inventory() {
        let at = |nudge| inventory_button([100, 50], nudge);
        assert_eq!(at([0, 0]), Rect { x: 263, y: 54, w: 9, h: 9 });
        assert_eq!(at([50, 500]), Rect { x: 267, y: 207, w: 9, h: 9 });
    }
}
