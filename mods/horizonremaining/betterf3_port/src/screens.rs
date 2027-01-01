//! `ModConfigScreen`, `ModulesScreen` with its `ModuleListWidget`, and the three Cloth Config
//! screens (`GeneralOptionsScreen`, `EditModulesScreen`, `AddModuleScreen`), all held in one
//! Horizon mod screen.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use cloth::gfx::{Cx, Dim, Gfx, MouseEvent};
use cloth::widgets::Button;
use cloth::{BooleanToggle, ClothScreen, ConfigBuilder, ConfigEntry, TextField};
use mod_api::{ClientHost, DrawContext, Text};

use crate::config::{self, General};
use crate::modules::{Kind, Line, Module};

const WHITE: u32 = 0xFFFF_FFFF;
/// `ObjectSelectionList` geometry.
const LIST_TOP: i32 = 32;
const ITEM_HEIGHT: i32 = 36;
const ROW_WIDTH: i32 = 220;

fn tr(key: &str) -> Text {
    Text::translate(key, vec![])
}

struct List {
    left_side: bool,
    entries: Vec<Module>,
    selected: Option<usize>,
    /// `Button.active` of Edit and Delete, set by `updateButtons`.
    active: bool,
    scroll: f64,
    /// The mouse's y and the scroll when the bar was taken.
    drag: Option<(f64, f64)>,
}

enum Parent {
    Main,
    Modules(Box<List>),
}

/// What a Cloth screen's Save leaves to be done when it closes.
enum After {
    Nothing,
    Edit(Rc<RefCell<Module>>),
    Add(Rc<Cell<Option<Kind>>>),
}

enum Page {
    Main,
    Modules(Box<List>),
    Cloth(Box<ClothScreen>, Parent, After),
}

struct Ui {
    page: Option<Page>,
    size: (i32, i32),
}

thread_local! {
    static UI: RefCell<Ui> = const { RefCell::new(Ui { page: None, size: (0, 0) }) };
    static FROM_MODS_PAGE: Cell<bool> = const { Cell::new(false) };
}

pub fn opened_from_mods_page() {
    FROM_MODS_PAGE.set(true);
}

pub fn take_opened_from_mods_page() -> bool {
    FROM_MODS_PAGE.take()
}

/// The game closed the mod's screen.
pub fn closed() {
    UI.with_borrow_mut(|ui| ui.page = None);
    FROM_MODS_PAGE.set(false);
}

/// Whether the open page draws BetterF3's lines behind it (`ModulesScreen` only).
pub fn shows_lines() -> bool {
    UI.with_borrow(|ui| matches!(ui.page, Some(Page::Modules(_))))
}

fn open(host: &dyn ClientHost) -> bool {
    host.mod_screen() == Some(crate::MOD_ID)
}

/// The list's bottom: `height - 64 - 32` high from y 32.
fn list_bottom(height: i32) -> i32 {
    LIST_TOP + height - 64 - 32
}

impl List {
    fn new(left_side: bool) -> List {
        let entries = config::with(|c| if left_side { c.left.clone() } else { c.right.clone() });
        List { left_side, entries, selected: None, active: false, scroll: 0.0, drag: None }
    }

    fn max_scroll(&self, height: i32) -> f64 {
        let content = self.entries.len() as i32 * ITEM_HEIGHT + 4;
        f64::from((content - (list_bottom(height) - LIST_TOP)).max(0))
    }

    fn row_left(width: i32) -> i32 {
        width / 2 - ROW_WIDTH / 2
    }

    fn row_top(&self, i: usize) -> i32 {
        LIST_TOP + 2 - self.scroll as i32 + i as i32 * ITEM_HEIGHT
    }

    fn bar_x(width: i32) -> i32 {
        Self::row_left(width) + ROW_WIDTH + 8
    }

    /// The row under the mouse.
    fn row_at(&self, x: f64, y: f64, width: i32, height: i32) -> Option<usize> {
        let left = f64::from(Self::row_left(width));
        if x < left || x >= left + f64::from(ROW_WIDTH) || y < f64::from(LIST_TOP) || y >= f64::from(list_bottom(height)) {
            return None;
        }
        (0..self.entries.len()).find(|&i| {
            let top = f64::from(self.row_top(i));
            y >= top && y < top + f64::from(ITEM_HEIGHT)
        })
    }

    fn thumb(&self, height: i32) -> (i32, i32) {
        let view = list_bottom(height) - LIST_TOP;
        let content = self.entries.len() as i32 * ITEM_HEIGHT + 4;
        let h = (view * view / content.max(1)).clamp(32, (view - 8).max(32));
        let max = self.max_scroll(height);
        let y = if max > 0.0 { (self.scroll / max * f64::from(view - h)) as i32 } else { 0 };
        (LIST_TOP + y, h)
    }

    /// `ModulesScreen.onClose`: the list's order goes back, and the file is saved.
    fn commit(&self) {
        config::with(|c| {
            let target = if self.left_side { &mut c.left } else { &mut c.right };
            target.clone_from(&self.entries);
        });
        config::save();
    }

    /// `ModuleEntry.extractContent`'s example of the module's colours.
    fn example(m: &Module) -> Line {
        match m.kind {
            Kind::Coords => Line::colored("X", m.extra[0])
                .append(Line::colored("Y", m.extra[1]))
                .append(Line::colored("Z", m.extra[2]))
                .append(Line::colored(": ", m.name_color))
                .append(Line::colored("100 ", m.extra[0]))
                .append(Line::colored("200 ", m.extra[1]))
                .append(Line::colored("300", m.extra[2])),
            Kind::Fps => Line::colored("60 fps  ", m.extra[0])
                .append(Line::colored("40 fps  ", m.extra[1]))
                .append(Line::colored("10 fps", m.extra[2])),
            _ => Line::colored("Name: ", m.name_color).append(Line::colored("Value", m.value_color)),
        }
    }

    fn render(&mut self, g: &mut Gfx, width: i32, height: i32, in_world: bool) {
        let bottom = list_bottom(height);
        self.scroll = self.scroll.clamp(0.0, self.max_scroll(height));
        let prefix = if in_world { "gui/inworld_" } else { "gui/" };
        let background = format!("{prefix}menu_list_background");
        g.blit(&background, 0, LIST_TOP, [width as f32, (bottom + self.scroll as i32) as f32], width, bottom - LIST_TOP, [32, 32], WHITE);
        if g.enable_scissor(0, LIST_TOP, width, bottom) {
            let left = Self::row_left(width);
            for (i, m) in self.entries.iter().enumerate() {
                let top = self.row_top(i);
                if top + ITEM_HEIGHT < LIST_TOP || top > bottom {
                    continue;
                }
                if self.selected == Some(i) {
                    g.fill(left, top, left + ROW_WIDTH, top + ITEM_HEIGHT, 0xFF80_8080);
                    g.fill(left + 1, top + 1, left + ROW_WIDTH - 1, top + ITEM_HEIGHT - 1, 0xFF00_0000);
                }
                let (x, y) = (left + 2, top + 2);
                g.text_shadow(&tr(&m.kind.key()), x + 35, y + 1, WHITE, true);
                g.text_shadow(&Self::example(m).to_text(), x + 43, y + 13, WHITE, true);
                let (mx, my) = (g.mouse_x, g.mouse_y);
                if mx >= left && mx < left + ROW_WIDTH && my >= top && my < top + ITEM_HEIGHT && my >= LIST_TOP && my < bottom {
                    g.fill(x, y, x + 32, y + 32, 0xA090_9090);
                    let (v, w) = (mx - x, my - y);
                    if i > 0 {
                        let sprite = if v < 16 && w < 16 { "server_list/move_up_highlighted" } else { "server_list/move_up" };
                        g.blit_sprite(sprite, x, y, 32, 32);
                    }
                    if i + 1 < self.entries.len() {
                        let sprite = if v < 16 && w > 16 { "server_list/move_down_highlighted" } else { "server_list/move_down" };
                        g.blit_sprite(sprite, x, y, 32, 32);
                    }
                }
            }
            g.disable_scissor();
        }
        let [w, h] = [width, 2];
        g.blit(&format!("{prefix}header_separator"), 0, LIST_TOP - 2, [0.0, 0.0], w, h, [32, 2], WHITE);
        g.blit(&format!("{prefix}footer_separator"), 0, bottom, [0.0, 0.0], w, h, [32, 2], WHITE);
        if self.max_scroll(height) > 0.0 {
            let (y, h) = self.thumb(height);
            let x = Self::bar_x(width);
            g.blit_sprite("widget/scroller_background", x, LIST_TOP, 6, bottom - LIST_TOP);
            g.blit_sprite("widget/scroller", x, y, 6, h);
        }
    }
}

/// The buttons of a page with their labels, in the order Java adds them.
fn buttons(page: &Page, width: i32, height: i32) -> Vec<(Button, &'static str)> {
    let at = |x: i32, y: i32, w: i32, active: bool| {
        let mut b = Button::new(w);
        b.dim = Dim::new(x, y, w, 20);
        b.active = active;
        b
    };
    let c = width / 2;
    match page {
        Page::Main => vec![
            (at(c - 130, height / 4, 120, true), "config.betterf3.order_left_button"),
            (at(c + 10, height / 4, 120, true), "config.betterf3.order_right_button"),
            (at(c - 130, height / 4 - 24, 260, true), "config.betterf3.general_settings"),
            (at(c - 130, height - 50, 260, true), "config.betterf3.modules.done_button"),
        ],
        Page::Modules(l) => vec![
            (at(c - 50, height - 50, 100, l.active), "config.betterf3.modules.edit_button"),
            (at(c + 54, height - 50, 100, true), "config.betterf3.modules.add_button"),
            (at(c - 154, height - 50, 100, l.active), "config.betterf3.modules.delete_button"),
            (at(c - 154, height - 26, 308, true), "config.betterf3.modules.done_button"),
        ],
        Page::Cloth(..) => Vec::new(),
    }
}

// --------------------------------------------------------------------------------- Cloth screens

fn general_screen() -> ClothScreen {
    let g = config::general();
    let edited = Rc::new(RefCell::new(g.clone()));
    let mut b = ConfigBuilder::create(tr("config.betterf3.title"));
    let cat = b.get_or_create_category(tr("config.betterf3.title.general"));
    macro_rules! toggle {
        ($key:literal, $field:ident, $default:expr) => {{
            let e = edited.clone();
            BooleanToggle::new(tr(concat!("config.betterf3.", $key)), g.$field)
                .set_default_value($default)
                .set_tooltip([tr(concat!("config.betterf3.", $key, ".tooltip"))])
                .set_save_consumer(move |v| e.borrow_mut().$field = v)
        }};
    }
    let d = General::default();
    b.category(cat).add_entry(toggle!("disable", disable_mod, d.disable_mod));
    b.category(cat).add_entry(toggle!("auto_start", auto_f3, d.auto_f3));
    b.category(cat).add_entry(toggle!("space_modules", space_modules, d.space_modules));
    b.category(cat).add_entry(toggle!("performance_optimizations", performance_optimizations, d.performance_optimizations));
    b.category(cat).add_entry(toggle!("shadow_text", shadow_text, d.shadow_text));
    b.category(cat).add_entry(toggle!("animations", animations, d.animations));
    let e = edited.clone();
    b.category(cat).add_entry(
        TextField::double(tr("config.betterf3.animationSpeed"), g.animation_speed)
            .set_default_double(1.0)
            .set_double_range(1.0, 3.0)
            .set_tooltip([tr("config.betterf3.animationSpeed.tooltip")])
            .save_double(move |v| e.borrow_mut().animation_speed = v),
    );
    let e = edited.clone();
    b.category(cat).add_entry(
        TextField::double(tr("config.betterf3.fontScale"), g.font_scale)
            .set_default_double(1.0)
            .set_double_range(0.1, 2.0)
            .set_tooltip([tr("config.betterf3.fontScale.tooltip")])
            .save_double(move |v| e.borrow_mut().font_scale = v),
    );
    let e = edited.clone();
    b.category(cat).add_entry(
        TextField::alpha_color(tr("config.betterf3.color.background"), g.background_color)
            .set_default_color(d.background_color)
            .set_tooltip([tr("config.betterf3.color.background.tooltip")])
            .save_color(move |v| e.borrow_mut().background_color = v),
    );
    let e = edited.clone();
    b.category(cat).add_entry(
        BooleanToggle::new(tr("config.betterf3.debug_crosshair"), g.hide_debug_crosshair)
            .set_default_value(false)
            .set_tooltip([tr("config.betterf3.debug_crosshair.tooltip")])
            .set_save_consumer(move |v| {
                let mut g = e.borrow_mut();
                g.hide_debug_crosshair = v;
                if !g.disable_mod && v {
                    crate::requests::hide_crosshair();
                }
            }),
    );
    b.category(cat).add_entry(toggle!("sidebar", hide_sidebar, d.hide_sidebar));
    b.category(cat).add_entry(toggle!("bossbar", hide_bossbar, d.hide_bossbar));
    b.category(cat).add_entry(toggle!("always_enable_profiler", always_profiler, d.always_profiler));
    let e = edited.clone();
    b.category(cat).add_entry(
        BooleanToggle::new(tr("config.betterf3.always_enable_tps_graph"), g.always_tps)
            .set_default_value(false)
            .set_tooltip([tr("config.betterf3.always_enable_tps_graph.tooltip")])
            .set_save_consumer(move |v| {
                let mut g = e.borrow_mut();
                if v && g.always_ping {
                    g.always_ping = false;
                    g.always_tps = true;
                } else {
                    g.always_tps = v;
                }
            }),
    );
    let e = edited.clone();
    b.category(cat).add_entry(
        BooleanToggle::new(tr("config.betterf3.always_enable_ping_graph"), g.always_ping)
            .set_default_value(false)
            .set_tooltip([tr("config.betterf3.always_enable_ping_graph.tooltip")])
            .set_save_consumer(move |v| {
                let mut g = e.borrow_mut();
                if v && g.always_tps {
                    g.always_tps = false;
                    g.always_ping = true;
                } else {
                    g.always_ping = v;
                }
            }),
    );
    b.set_saving_runnable(move |_| {
        config::with(|c| c.general = edited.borrow().clone());
        config::save();
    });
    b.set_transparent_background(true);
    b.build()
}

/// The module's translation for a line's switch.
fn line_name(host: &dyn ClientHost, id: &str) -> Text {
    let key = format!("text.betterf3.line.{id}");
    if host.translate(&key).is_some_and(|s| s.is_empty()) {
        let spaced = id.replace('_', " ");
        let mut chars = spaced.chars();
        let name = chars.next().map(|c| c.to_uppercase().chain(chars).collect::<String>()).unwrap_or_default();
        return Text::literal(name);
    }
    tr(&key)
}

/// `BaseModule.module(value).lines`: copy `edited` over the module with its uid.
fn apply_module(edited: &Module) {
    config::with(|c| {
        for m in c.left.iter_mut().chain(c.right.iter_mut()) {
            if m.uid == edited.uid {
                m.clone_from(edited);
            }
        }
    });
}

fn color_field(
    module: &Rc<RefCell<Module>>,
    key: &str,
    value: u32,
    default: u32,
    set: impl Fn(&mut Module, u32) + 'static,
) -> impl ConfigEntry + 'static {
    let m = module.clone();
    TextField::color(tr(&format!("config.betterf3.color.{key}")), value as i32)
        .set_default_color(default as i32)
        .set_tooltip([tr(&format!("config.betterf3.color.{key}.tooltip"))])
        .save_color(move |v| set(&mut m.borrow_mut(), v as u32 & 0xFF_FFFF))
}

fn edit_screen(host: &dyn ClientHost, module: &Module) -> (ClothScreen, After) {
    let edited = Rc::new(RefCell::new(module.clone()));
    let mut b = ConfigBuilder::create(tr("text.cloth-config.config"));
    let cat = b.get_or_create_category(tr("config.betterf3.category.general"));
    let m = edited.clone();
    b.category(cat).add_entry(
        BooleanToggle::new(tr("config.betterf3.module.enable"), module.enabled)
            .set_default_value(true)
            .set_tooltip([tr("config.betterf3.module.enable.tooltip")])
            .set_save_consumer(move |v| m.borrow_mut().enabled = v),
    );
    for (i, (_, key, default)) in module.kind.extra_colors().iter().enumerate() {
        b.category(cat).add_entry(color_field(&edited, key, module.extra[i], *default, move |m, v| m.extra[i] = v));
    }
    if module.kind == Kind::Empty {
        let m = edited.clone();
        b.category(cat).add_entry(
            TextField::int(tr("config.betterf3.empty_lines"), module.empty_lines)
                .set_default_int(1)
                .set_tooltip([tr("config.betterf3.empty_lines.tooltip")])
                .save_int(move |v| m.borrow_mut().empty_lines = v.clamp(1, 20)),
        );
    }
    if module.kind == Kind::System {
        let m = edited.clone();
        b.category(cat).add_entry(
            BooleanToggle::new(tr("config.betterf3.memory_color_toggle"), module.memory_color_toggle)
                .set_default_value(true)
                .set_tooltip([tr("config.betterf3.memory_color_toggle.tooltip")])
                .set_save_consumer(move |v| m.borrow_mut().memory_color_toggle = v),
        );
        let m = edited.clone();
        b.category(cat).add_entry(
            TextField::string(tr("config.betterf3.time_format"), &module.time_format)
                .set_default_str("HH:mm:ss")
                .set_tooltip([tr("config.betterf3.time_format.tooltip")])
                .save_str(move |v| m.borrow_mut().time_format = v),
        );
    }
    let (name, value) = module.kind.default_colors();
    b.category(cat).add_entry(color_field(&edited, "name", module.name_color, name, |m, v| m.name_color = v));
    b.category(cat).add_entry(color_field(&edited, "value", module.value_color, value, |m, v| m.value_color = v));
    // `module.lines().size() > 1`: the separator has twenty "nothing" lines, all skipped.
    let ids = module.kind.line_ids();
    if ids.len() > 1 {
        for (i, id) in ids.iter().enumerate() {
            if id.is_empty() || *id == "nothing" {
                continue;
            }
            let m = edited.clone();
            b.category(cat).add_entry(
                BooleanToggle::new(line_name(host, id), module.lines[i])
                    .set_default_value(true)
                    .set_tooltip([tr("config.betterf3.disable_line.tooltip")])
                    .set_save_consumer(move |v| m.borrow_mut().lines[i] = v),
            );
        }
    }
    let saved = edited.clone();
    b.set_saving_runnable(move |_| {
        apply_module(&saved.borrow());
        config::save();
    });
    b.set_transparent_background(true);
    (b.build(), After::Edit(edited))
}

fn add_screen(host: &dyn ClientHost) -> (ClothScreen, After) {
    let chosen = Rc::new(Cell::new(None));
    // `BaseModule.distinctModules`: one of each name, sorted by it.
    let mut names: Vec<(String, Kind)> = Kind::ALL.into_iter().map(|k| (host.translate(&k.key()).unwrap_or_default(), k)).collect();
    names.sort_by(|a, b| a.0.cmp(&b.0));
    let selections: Vec<Kind> = names.iter().map(|(_, k)| *k).collect();
    let mut b = ConfigBuilder::create(tr("text.cloth-config.config"));
    let cat = b.get_or_create_category(tr("config.betterf3.category.general"));
    let c = chosen.clone();
    b.category(cat).add_entry(
        cloth::Dropdown::new(
            tr("config.betterf3.add_button.module_name"),
            Kind::Empty,
            move |s| names.iter().find(|(n, _)| n == s).map(|(_, k)| *k),
            |k: &Kind| tr(&k.key()),
            selections,
        )
        .set_save_consumer(move |k| c.set(Some(k))),
    );
    b.set_saving_runnable(|_| config::save());
    b.set_transparent_background(true);
    (b.build(), After::Add(chosen))
}

// --------------------------------------------------------------------------------- hooks

/// A click on one of the page's own buttons.
fn press(host: &dyn ClientHost, page: Page, button: usize) -> Option<Page> {
    Some(match (page, button) {
        (Page::Main, 0) => Page::Modules(Box::new(List::new(true))),
        (Page::Main, 1) => Page::Modules(Box::new(List::new(false))),
        (Page::Main, 2) => Page::Cloth(Box::new(general_screen()), Parent::Main, After::Nothing),
        (Page::Main, _) => return None,
        (Page::Modules(mut l), 0) => match l.selected.and_then(|i| l.entries.get(i)).cloned() {
            Some(m) => {
                let (screen, after) = edit_screen(host, &m);
                l.selected = None;
                l.active = false;
                Page::Cloth(Box::new(screen), Parent::Modules(l), after)
            }
            None => Page::Modules(l),
        },
        (Page::Modules(mut l), 1) => {
            let (screen, after) = add_screen(host);
            l.selected = None;
            l.active = false;
            Page::Cloth(Box::new(screen), Parent::Modules(l), after)
        }
        (Page::Modules(mut l), 2) => {
            if let Some(i) = l.selected.take().filter(|i| *i < l.entries.len()) {
                l.entries.remove(i);
            }
            l.active = false;
            Page::Modules(l)
        }
        (Page::Modules(l), _) => {
            l.commit();
            Page::Main
        }
        (page, _) => page,
    })
}

fn list_clicked(l: &mut List, cx: &Cx, e: &MouseEvent) {
    let (width, height) = (cx.width, cx.height);
    let bar = f64::from(List::bar_x(width));
    if l.max_scroll(height) > 0.0 && e.x >= bar && e.x < bar + 6.0 && e.y >= f64::from(LIST_TOP) && e.y < f64::from(list_bottom(height)) {
        l.drag = Some((e.y, l.scroll));
        return;
    }
    let Some(i) = l.row_at(e.x, e.y, width, height) else { return };
    let d = e.x - f64::from(List::row_left(width));
    let up = e.y - f64::from(l.row_top(i));
    if d <= 32.0 && d < 16.0 {
        let swap = if up < 16.0 && i > 0 {
            Some(i - 1)
        } else if up > 16.0 && i + 1 < l.entries.len() {
            Some(i + 1)
        } else {
            None
        };
        if let Some(j) = swap {
            l.entries.swap(i, j);
            l.selected = Some(j);
            l.active = true;
            return;
        }
    }
    l.selected = Some(i);
    l.active = true;
}

fn with_page(host: &dyn ClientHost, f: impl FnOnce(Page, (i32, i32)) -> Option<Page>) -> bool {
    if !open(host) {
        return false;
    }
    UI.with_borrow_mut(|ui| {
        let page = ui.page.take().unwrap_or(Page::Main);
        ui.page = f(page, ui.size);
        if ui.page.is_none() {
            PENDING_CLOSE.set(true);
        }
    });
    true
}

thread_local! {
    static PENDING_CLOSE: Cell<bool> = const { Cell::new(false) };
}

pub fn mouse_clicked(host: &dyn ClientHost, e: &MouseEvent) -> bool {
    with_page(host, |mut page, (width, height)| {
        if let Page::Cloth(s, ..) = &mut page {
            s.mouse_clicked(host, e);
            return Some(page);
        }
        let cx = Cx { host, width, height };
        let hit = buttons(&page, width, height).iter().position(|(b, _)| b.clicked(&cx, e));
        if let Some(i) = hit {
            return press(host, page, i);
        }
        if let Page::Modules(l) = &mut page
            && e.button == 0
        {
            list_clicked(l, &cx, e);
        }
        Some(page)
    })
}

pub fn mouse_released(host: &dyn ClientHost, e: &MouseEvent) -> bool {
    with_page(host, |mut page, _| {
        match &mut page {
            Page::Cloth(s, ..) => s.mouse_released(host, e),
            Page::Modules(l) => l.drag = None,
            Page::Main => {}
        }
        Some(page)
    })
}

pub fn mouse_dragged(host: &dyn ClientHost, e: &MouseEvent) -> bool {
    with_page(host, |mut page, (_, height)| {
        match &mut page {
            Page::Cloth(s, ..) => s.mouse_dragged(host, e),
            Page::Modules(l) => {
                if let Some((from, scroll)) = l.drag {
                    let view = list_bottom(height) - LIST_TOP;
                    let (_, thumb) = l.thumb(height);
                    let ratio = (l.max_scroll(height) / f64::from((view - thumb).max(1))).max(1.0);
                    l.scroll = (scroll + (e.y - from) * ratio).clamp(0.0, l.max_scroll(height));
                }
            }
            Page::Main => {}
        }
        Some(page)
    })
}

pub fn mouse_scrolled(host: &dyn ClientHost, x: f64, y: f64, dy: f64) -> bool {
    with_page(host, |mut page, (_, height)| {
        match &mut page {
            Page::Cloth(s, ..) => s.mouse_scrolled(host, x, y, dy),
            Page::Modules(l) => {
                l.scroll = (l.scroll - dy * f64::from(ITEM_HEIGHT) / 2.0).clamp(0.0, l.max_scroll(height));
            }
            Page::Main => {}
        }
        Some(page)
    })
}

pub fn key_pressed(host: &dyn ClientHost, key: &str, modifiers: u32) -> bool {
    with_page(host, |mut page, _| {
        if let Page::Cloth(s, ..) = &mut page {
            s.key_pressed(host, key, modifiers);
            return Some(page);
        }
        if key != "key.keyboard.escape" {
            return Some(page);
        }
        match page {
            Page::Modules(l) => {
                l.commit();
                Some(Page::Main)
            }
            // `Screen.onClose` closes to the game, not to the Mods page.
            _ => {
                FROM_MODS_PAGE.set(false);
                None
            }
        }
    })
}

pub fn key_released(host: &dyn ClientHost, key: &str) -> bool {
    with_page(host, |mut page, _| {
        if let Page::Cloth(s, ..) = &mut page {
            s.key_released(host, key);
        }
        Some(page)
    })
}

pub fn char_typed(host: &dyn ClientHost, c: char) -> bool {
    with_page(host, |mut page, _| {
        if let Page::Cloth(s, ..) = &mut page {
            s.char_typed(host, c);
        }
        Some(page)
    })
}

pub fn render(host: &dyn ClientHost, draw: &mut dyn DrawContext, mouse: [f32; 2]) {
    if !open(host) {
        return;
    }
    let [w, h] = draw.size();
    let (width, height) = (w as i32, h as i32);
    let ticks = draw.game_time_delta_ticks();
    let in_world = host.local_player().is_some();
    UI.with_borrow_mut(|ui| {
        ui.size = (width, height);
        let page = ui.page.get_or_insert_with(|| {
            // `ModConfigScreen.init` opens the debug screen behind it.
            if in_world {
                crate::requests::show_overlay();
            }
            Page::Main
        });
        if let Page::Cloth(s, ..) = page {
            s.render(host, draw, mouse, ticks, in_world);
            return;
        }
        draw.blur_behind();
        draw.draw_menu_background([0.0, 0.0, w, h], in_world);
        let cx = Cx { host, width, height };
        let (tooltip, hover, lines) = (Cell::new(None), Cell::new(None), Cell::new(None));
        let mut g = Gfx {
            cx: &cx,
            draw,
            mouse_x: mouse[0] as i32,
            mouse_y: mouse[1] as i32,
            a: ticks,
            tooltip: &tooltip,
            hover: &hover,
            lines: &lines,
            list: (0, height),
        };
        // `ModConfigScreen` draws its title in 16777215, which has no alpha, so 26.x shows none.
        let mut title = None;
        if let Page::Modules(l) = page {
            l.render(&mut g, width, height, in_world);
            title = Some(tr("config.betterf3.title.modules"));
        }
        for (button, label) in buttons(page, width, height) {
            button.render(&mut g, &tr(label));
        }
        if let Some(title) = title {
            g.centered_text(&title, width / 2, 20, WHITE);
        }
    });
}

/// A hook that may write (`render_frame_post`): a pending Save and finished screens.
pub fn apply(host: &mut dyn ClientHost) {
    UI.with_borrow_mut(|ui| {
        if let Some(Page::Cloth(s, ..)) = &mut ui.page {
            s.apply(&mut *host);
            if s.is_closed() {
                let Some(Page::Cloth(_, parent, after)) = ui.page.take() else { return };
                ui.page = Some(match parent {
                    Parent::Main => Page::Main,
                    Parent::Modules(mut l) => {
                        match after {
                            After::Edit(edited) => {
                                let edited = edited.borrow();
                                // The save consumers ran only on Save, so a cancel copies it unchanged.
                                for m in l.entries.iter_mut().filter(|m| m.uid == edited.uid) {
                                    m.clone_from(&edited);
                                }
                            }
                            After::Add(chosen) => {
                                if let Some(kind) = chosen.get() {
                                    l.entries.push(Module::new(kind));
                                }
                            }
                            After::Nothing => {}
                        }
                        Page::Modules(l)
                    }
                });
            }
        }
    });
    if PENDING_CLOSE.take() {
        UI.with_borrow_mut(|ui| ui.page = None);
        host.mod_screen_close(crate::MOD_ID);
    }
}
