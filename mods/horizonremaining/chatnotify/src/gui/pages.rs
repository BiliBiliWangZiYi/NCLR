//! The screens: `gui/screen/{Root,Notif,Trigger}Screen.java` and the lists under `gui/widget/list/`.

use std::cell::RefCell;
use std::rc::Rc;

use cloth::gfx::{Cx, colored};
use mod_api::Text;

use super::overlay::Overlay;
use super::widgets::{Act, Field, Validator, Widget, act};
use super::{Bounds, HANGING, Item, Page as Built, Row, SPACE, Screen, Ui, footer_button, rebuild, tab_row};
use crate::config::{self, *};

const CROSS: &str = "\u{274C}";
const UP_DOWN: &str = "\u{2191}\u{2193}";
const EDIT: &str = "\u{270E}";
const PAINT: &str = "\u{1F322}";
const SOUND: &str = "\u{1F50A}";
const RESET: &str = "\u{267B}";
const INFO: &str = "\u{2139}";
/// `ENTRY_HEIGHT`, `smallWidgetWidth`, `tinyWidgetWidth`, `SPACE_SMALL`.
const H: i32 = 20;
const SMALL: i32 = 20;
const TINY: i32 = 16;
const NARROW: i32 = 2;

#[derive(Clone, Copy, PartialEq)]
pub enum Which {
    Main,
    Inclusion,
    Exclusion,
}

pub enum Page {
    Root { tab: usize },
    Notif { n: usize, tab: usize },
    Trigger { n: usize, which: Which, t: usize, tab: usize, editing: bool, editor: Rc<RefCell<Editor>> },
    Confirm { title: Text, message: Text, yes: Act },
}

/// `TriggerEditorList`'s state.
#[derive(Default)]
pub struct Editor {
    pub filter: bool,
    pub restyle: bool,
    pub text: String,
    pub keys: String,
}

// --- text ----------------------------------------------------------------------------------------

fn tr(key: String) -> Text {
    Text::translate(key, vec![])
}
/// `localized("option", key)`.
fn t(key: &str) -> Text {
    tr(format!("option.chatnotify.{key}"))
}
fn ta(key: &str, arg: Text) -> Text {
    Text::translate(format!("option.chatnotify.{key}"), vec![arg])
}
fn lit(s: impl Into<String>) -> Text {
    Text::literal(s.into())
}
fn info(key: &str) -> Text {
    ta(key, lit(INFO))
}
fn rgb(text: Text, color: i32) -> Text {
    colored(text, &format!("#{:06X}", color & 0xFF_FFFF))
}
fn join(parts: Vec<Text>) -> Text {
    parts.into_iter().fold(lit(""), Text::append)
}
fn on_off(on: bool) -> Text {
    if on { colored(tr("options.on".into()), "green") } else { colored(tr("options.off".into()), "red") }
}
fn cross() -> Text {
    colored(lit(CROSS), "red")
}
fn named(name: Text, value: Text) -> Text {
    Text::translate("options.generic_value", vec![name, value])
}
/// `Double.toString` of a value rounded to two places.
fn number(v: f64) -> String {
    let v = (v * 100.0).round() / 100.0;
    if v.fract() == 0.0 { format!("{v:.1}") } else { format!("{v}") }
}

// --- colour ---------------------------------------------------------------------------------------

/// `TextColor.parseColor`.
pub fn parse_color(s: &str) -> Option<i32> {
    if let Some(hex) = s.strip_prefix('#') {
        return i32::from_str_radix(hex, 16).ok().filter(|v| (0..=0xFF_FFFF).contains(v));
    }
    const NAMES: [(&str, i32); 16] = [
        ("black", 0), ("dark_blue", 0x0000AA), ("dark_green", 0x00AA00), ("dark_aqua", 0x00AAAA), ("dark_red", 0xAA0000),
        ("dark_purple", 0xAA00AA), ("gold", 0xFFAA00), ("gray", 0xAAAAAA), ("dark_gray", 0x555555), ("blue", 0x5555FF),
        ("green", 0x55FF55), ("aqua", 0x55FFFF), ("red", 0xFF5555), ("light_purple", 0xFF55FF), ("yellow", 0xFFFF55),
        ("white", 0xFFFFFF),
    ];
    NAMES.iter().find(|(n, _)| *n == s).map(|(_, c)| *c)
}

/// The colour a hex field writes its text in.
fn field_color(value: &str) -> u32 {
    match parse_color(value) {
        Some(c) if [c >> 16, c >> 8, c].iter().any(|v| (v & 0xFF) as f32 / 255.0 >= 0.1) => 0xFF00_0000 | c as u32,
        _ => 0xFFFF_FFFF,
    }
}

fn hex_field(width: i32, value: i32, set: impl Fn(i32) + 'static) -> Field {
    let check: Validator = Rc::new(|s| parse_color(s).is_none().then(|| colored(tr("ui.chatnotify.field.error.color".into()), "red")));
    Field::new(&format!("#{:06X}", value & 0xFF_FFFF), width, H, move |s| {
        if let Some(c) = parse_color(s) {
            set(c);
        }
    })
    .max(7)
    .check(check)
    .strict()
    .color(field_color)
}

// --- validators ----------------------------------------------------------------------------------

fn regex_check() -> Validator {
    Rc::new(|s| fancy_regex::Regex::new(s).err().map(|e| colored(lit(e.to_string()), "red")))
}
fn pos_int_check() -> Validator {
    Rc::new(|s| {
        (!s.parse::<i32>().is_ok_and(|v| v >= 0)).then(|| colored(tr("ui.chatnotify.field.error.pos_int".into()), "red"))
    })
}
fn sound_check(sounds: Rc<Vec<String>>) -> Validator {
    Rc::new(move |s| {
        let known = sounds.iter().any(|k| k == s || (!s.contains(':') && k.strip_prefix("minecraft:") == Some(s)));
        (!known).then(|| colored(tr("ui.chatnotify.field.error.sound".into()), "red"))
    })
}
fn sounds(cx: &Cx) -> Vec<String> {
    let mut all: Vec<String> = cx.host.sound_events().iter().map(|i| i.to_string()).collect();
    all.sort();
    all
}

/// `TextField.Validator.UniqueTrigger`.
fn unique(n: usize, which: Which, at: usize) -> Validator {
    Rc::new(move |s| {
        if s.trim().is_empty() {
            return None;
        }
        config::with(|c| {
            let notif = c.notifications.get(n)?;
            let kind = list(notif, which).get(at)?.kind;
            let gold = |i: usize| colored(lit((i + 1).to_string()), "gold");
            let mut errors = Vec::new();
            let mut here = |triggers: &[Trigger], own: bool, key: &str| {
                if let Some(i) = triggers.iter().enumerate().position(|(i, t)| !(own && i == at) && t.kind == kind && t.string == s) {
                    let key = format!("ui.chatnotify.field.error.trigger.duplicate.here{key}");
                    errors.push(Text::translate(key, vec![gold(i)]));
                }
            };
            here(&notif.triggers, which == Which::Main, "");
            if notif.inclusion_enabled {
                here(&notif.inclusion_triggers, which == Which::Inclusion, ".inclusion");
            }
            if notif.exclusion_enabled {
                here(&notif.exclusion_triggers, which == Which::Exclusion, ".exclusion");
            }
            let open = |n: &Notification| {
                (!n.inclusion_enabled || n.inclusion_triggers.is_empty()) && (!n.exclusion_enabled || n.exclusion_triggers.is_empty())
            };
            if which == Which::Main && open(notif) {
                'other: for (i, other) in c.notifications.iter().enumerate() {
                    if i != n && other.enabled && open(other) {
                        for (j, t) in other.triggers.iter().enumerate() {
                            if t.kind == kind && t.string == s {
                                let key = "ui.chatnotify.field.error.trigger.duplicate";
                                errors.push(Text::translate(key, vec![gold(j), gold(i)]));
                                break 'other;
                            }
                        }
                    }
                }
            }
            let text = errors.into_iter().enumerate().fold(lit(""), |all, (i, e)| {
                if i > 0 { all.append(lit("\n")).append(e) } else { all.append(e) }
            });
            (!text.children.is_empty()).then(|| colored(text, "red"))
        })
    })
}

// --- config access -------------------------------------------------------------------------------

fn notif<T: Default>(n: usize, f: impl FnOnce(&mut Notification) -> T) -> T {
    config::with(|c| c.notifications.get_mut(n).map(f).unwrap_or_default())
}
fn list(n: &Notification, which: Which) -> &Vec<Trigger> {
    match which {
        Which::Main => &n.triggers,
        Which::Inclusion => &n.inclusion_triggers,
        Which::Exclusion => &n.exclusion_triggers,
    }
}
fn list_mut(n: &mut Notification, which: Which) -> &mut Vec<Trigger> {
    match which {
        Which::Main => &mut n.triggers,
        Which::Inclusion => &mut n.inclusion_triggers,
        Which::Exclusion => &mut n.exclusion_triggers,
    }
}
fn trigger<T: Default>(n: usize, which: Which, at: usize, f: impl FnOnce(&mut Trigger) -> T) -> T {
    notif(n, |x| list_mut(x, which).get_mut(at).map(f).unwrap_or_default())
}
fn moved<T>(v: &mut Vec<T>, from: usize, to: usize) {
    if from < v.len() {
        let e = v.remove(from);
        v.insert(to.min(v.len()), e);
    }
}

// --- widgets -------------------------------------------------------------------------------------

/// `CycleButton`: a press goes forward, with shift back.
fn cycle(x: i32, w: i32, label: Text, at: usize, len: usize, set: impl Fn(usize) + 'static) -> Widget {
    Widget::button(x, w, label, act(move |ui, _| {
        let step = if ui.shift { len - 1 } else { 1 };
        set((at + step) % len);
    }))
}
fn toggle(x: i32, w: i32, name: Option<Text>, on: bool, set: impl Fn(bool) + 'static) -> Widget {
    let value = on_off(on);
    let label = match name {
        Some(name) => named(name, value),
        None => value,
    };
    cycle(x, w, label, usize::from(on), 2, move |i| set(i == 1))
}
/// A cycle button over an enum of the config, with its value's tooltip.
fn choice<T: Copy + PartialEq + 'static>(
    x: i32,
    w: i32,
    name: &str,
    key: &str,
    all: &'static [T],
    value: T,
    wire: impl Fn(T) -> &'static str,
    set: impl Fn(&mut Config, T) + 'static,
) -> Widget {
    let at = all.iter().position(|v| *v == value).unwrap_or(0);
    let word = wire(value);
    let label = named(t(name), t(&format!("{key}.status.{word}")));
    cycle(x, w, label, at, all.len(), move |i| config::with(|c| set(c, all[i])))
}
fn text_row(b: &Bounds, text: Text, tip: Option<Text>) -> Row {
    let mut w = Widget::label(b.entry_x, b.entry_width, text);
    w.tooltip = tip;
    Row::new(vec![w])
}
fn button_row(b: &Bounds, label: Text, press: Act) -> Row {
    Row::new(vec![Widget::button(b.entry_x, b.entry_width, label, press)])
}

fn volume_slider(x: i32, w: i32, value: f32, set: impl Fn(f32) + 'static, get: impl Fn() -> f32 + 'static) -> Widget {
    let label = Rc::new(move || {
        let v = f64::from(get());
        let shown = if v <= 0.0 { tr("options.off".into()) } else { lit(number(v)) };
        join(vec![t("notif.sound.volume"), shown])
    });
    Widget::slider(x, w, f64::from(value), label, Rc::new(move |v| set(((v * 100.0).round() / 100.0) as f32)))
}
fn pitch_slider(x: i32, w: i32, value: f32, set: impl Fn(f32) + 'static, get: impl Fn() -> f32 + 'static) -> Widget {
    let label = Rc::new(move || join(vec![t("notif.sound.pitch"), lit(number(f64::from(get())))]));
    let at = (f64::from(value) - 0.5) / 1.5;
    Widget::slider(x, w, at, label, Rc::new(move |v| set((((v * 1.5 + 0.5) * 100.0).round() / 100.0) as f32)))
}

fn source_button(x: i32, w: i32) -> Widget {
    let value = config::with(|c| c.sound_source);
    let at = SoundSource::ALL.iter().position(|v| *v == value).unwrap_or(0);
    // `SoundSource.getName`, which the game's own translation keys use.
    let name = match value {
        SoundSource::Records => "record".to_owned(),
        SoundSource::Blocks => "block".to_owned(),
        SoundSource::Players => "player".to_owned(),
        other => other.name().to_lowercase(),
    };
    let label = named(t("notif.sound.source"), tr(format!("soundCategory.{name}")));
    cycle(x, w, label, at, SoundSource::ALL.len(), |i| config::with(|c| c.sound_source = SoundSource::ALL[i]))
        .tip(t("notif.sound.source.tooltip"))
}

fn sound_dropdown(cx: &Cx, ui: &mut Ui, b: &Bounds, get: Rc<dyn Fn() -> String>, set: Rc<dyn Fn(&str)>) {
    let w = Overlay::MIN_DROPDOWN_WIDTH.max(b.wide_width);
    let h = Overlay::MIN_DROPDOWN_HEIGHT.max(cx.height - 64);
    ui.overlay = Some(Overlay::dropdown(cx, cx.width / 2 - w / 2, 32, w, h, get, set, sounds(cx), true));
}

/// `new SoundOptionsScreen(list.screen, options)`: this screen stays as it is behind it.
fn volume_screen() {
    super::keep();
    crate::request_volume();
}

fn play(cx: &Cx, id: &str, volume: f32, pitch: f32) {
    crate::effects::preview(cx.host, id, volume, pitch);
}

// --- pages ---------------------------------------------------------------------------------------

pub fn on_close(page: &Page) {
    match page {
        Page::Root { .. } => config::save(),
        Page::Notif { n, .. } => notif(*n, |x| x.editing = false),
        Page::Trigger { n, editing: true, .. } => notif(*n, |x| x.editing = false),
        _ => {}
    }
}

fn blank() -> Built {
    Built { tabs: Vec::new(), rows: Vec::new(), footer: Vec::new(), title: None, mover: None }
}

fn switch(tab: usize) -> Act {
    act(move |ui, _| {
        let screen = ui.screen();
        match &mut screen.page {
            Page::Root { tab: now } | Page::Notif { tab: now, .. } | Page::Trigger { tab: now, .. } => *now = tab,
            Page::Confirm { .. } => {}
        }
        screen.scroll = 0.0;
        screen.search.borrow_mut().clear();
    })
}

fn tabs(cx: &Cx, titles: Vec<Text>, chosen: usize) -> Vec<Widget> {
    let titles = titles.into_iter().enumerate().map(|(i, t)| (t, switch(i))).collect();
    tab_row(cx, titles, chosen)
}

fn done(cx: &Cx, b: &Bounds) -> Widget {
    footer_button(cx, b.entry_x, b.entry_width, tr("gui.done".into()), act(|ui, cx| ui.close(cx)))
}

fn counted(key: &str, count: usize) -> Text {
    let title = t(key);
    if count == 0 {
        return title;
    }
    let count = Text::translate("common.chatnotify.count", vec![lit(count.to_string())]);
    join(vec![title, lit(" "), count])
}

pub fn build(cx: &Cx, screen: &Screen, b: Bounds) -> Built {
    match &screen.page {
        Page::Root { tab } => root(cx, screen, b, *tab),
        Page::Notif { n, tab } => notif_page(cx, screen, b, *n, *tab),
        Page::Trigger { n, which, t, tab, editor, .. } => {
            let mut page = blank();
            page.tabs = tabs(cx, vec![self::t("notif.trigger.editor"), self::t("notif.trigger.selector")], *tab);
            page.rows = if *tab == 0 {
                editor_list(cx, b, *n, *which, *t, editor)
            } else {
                key_list(b, *n, *which, *t)
            };
            page.footer = vec![done(cx, &b)];
            page
        }
        Page::Confirm { title, message, yes } => {
            let mut page = blank();
            page.title = Some(title.clone());
            page.rows = vec![Row::space(), Row::space(), Row::new(vec![Widget::label(b.wide_x, b.wide_width, message.clone())])];
            let w = 150;
            let yes = yes.clone();
            let mut a = Widget::button(cx.width / 2 - w - 4, w, tr("gui.yes".into()), yes);
            let mut no = Widget::button(cx.width / 2 + 4, w, tr("gui.no".into()), act(|ui, cx| ui.close(cx)));
            a.dim.y = cx.height / 2 + 20;
            no.dim.y = cx.height / 2 + 20;
            page.footer = vec![a, no];
            page
        }
    }
}

fn confirm(ui: &mut Ui, title: &str, message: &str, yes: Act) {
    ui.open(Page::Confirm { title: t(title), message: t(message), yes });
}

fn root(cx: &Cx, screen: &Screen, b: Bounds, tab: usize) -> Built {
    let mut page = blank();
    let count = config::with(|c| c.notifications.len());
    page.tabs = tabs(cx, vec![counted("notif", count), t("control"), t("default"), t("detection")], tab);
    match tab {
        0 => {
            notification_list(cx, screen, b, &mut page.rows);
            page.mover = Some(Rc::new(|_, from, to| {
                config::with(|c| {
                    c.move_notif(from + 1, to + 1);
                })
            }));
        }
        1 => control_list(b, &mut page.rows),
        2 => default_list(cx, b, &mut page.rows),
        _ => detection_list(b, &mut page.rows),
    }
    let w = b.entry_width / 2 - 4;
    let cancel = act(|ui, _| {
        let yes = act(|ui, cx| {
            config::reload(cx.host);
            ui.stack.truncate(1);
            ui.closed = true;
        });
        confirm(ui, "root.exit_without_saving", "root.exit_without_saving.confirm", yes);
    });
    page.footer = vec![
        footer_button(cx, cx.width / 2 - w - 2, w, tr("gui.cancel".into()), cancel),
        footer_button(cx, cx.width / 2 + 2, w, tr("gui.done".into()), act(|ui, cx| ui.close(cx))),
    ];
    page
}

/// `FilterList.Entry.ListHeader`.
fn header(cx: &Cx, screen: &Screen, b: &Bounds, title: Text, tip: Text, status: Option<(bool, Rc<dyn Fn(bool)>)>) -> Row {
    let (mut x, mut width) = (b.dyn_x, b.dyn_width);
    let capped = width.min(320);
    if capped < width {
        x += (width - capped) / 2;
        width = capped;
    }
    let mut title_width = cx.width(&title) + 8;
    let status_width = 25;
    let mut search_width = width - title_width - SPACE;
    if status.is_some() {
        search_width -= status_width + SPACE;
    }
    if search_width < 50 {
        let diff = 50 - search_width;
        search_width += diff;
        title_width -= diff;
    }
    let mut widgets = vec![Widget::label(x, title_width, title).tip(tip)];
    x += title_width + SPACE;
    if let Some((on, set)) = status {
        widgets.push(toggle(x, status_width, None, on, move |v| set(v)));
        x += status_width + SPACE;
    }
    let search = screen.search.clone();
    let value = search.borrow().clone();
    let field = Field::new(&value, search_width, H, move |s| {
        *search.borrow_mut() = s.to_owned();
        rebuild();
    })
    .max(64)
    .keep(1)
    .hint(tr("common.chatnotify.search".into()));
    widgets.push(Widget::field(x, search_width, field));
    Row::new(widgets)
}

fn matches(screen: &Screen, text: &str) -> bool {
    let filter = screen.search.borrow().to_lowercase();
    filter.trim().is_empty() || text.to_lowercase().contains(&filter)
}

fn add_row(b: &Bounds, add: impl Fn() + 'static) -> Row {
    button_row(b, lit("+"), act(move |ui, _| {
        add();
        ui.screen().search.borrow_mut().clear();
        ui.scroll_to_end();
    }))
}

/// `NotifOptions.createLabel`.
fn label(cx: &Cx, n: &Notification, max: i32) -> String {
    if n.triggers.first().is_none_or(|t| t.string.trim().is_empty()) {
        return String::new();
    }
    let mut used = std::collections::BTreeSet::new();
    let mut parts: Vec<String> = Vec::new();
    for (i, t) in n.triggers.iter().take(10).enumerate() {
        let s = crate::matching::strip_codes(&t.string);
        if used.insert(s.clone()) {
            parts.push(if i == 0 { s } else { format!(", {s}") });
        }
    }
    if n.triggers.len() > 10 {
        parts.push(format!(" [+{}]", n.triggers.len() - 10));
    }
    let count = |p: &str| p.starts_with(" [+") && p.ends_with(']');
    while cx.str_width(&parts.concat()) > max && parts.len() != 1 && !(parts.len() == 2 && count(&parts[1])) {
        if parts.pop().is_some_and(|p| count(&p)) {
            parts.pop();
        }
        let hidden = used.len().saturating_sub(parts.len());
        parts.push(format!(" [+{hidden}]"));
    }
    while cx.str_width(&parts.concat()) > max {
        let first: Vec<char> = parts[0].chars().collect();
        if first.len() < 5 {
            break;
        }
        let shorter = format!("{} ...", first[..first.len() - 5].iter().collect::<String>());
        if shorter.chars().count() >= first.len() {
            break;
        }
        parts[0] = shorter;
    }
    parts.concat()
}

fn color_picker(cx: &Cx, ui: &mut Ui, x: i32, value: i32, set: Rc<dyn Fn(i32)>) {
    ui.overlay = Some(Overlay::color(cx, x - Overlay::COLOR_WIDTH / 2, cx.height / 2 - Overlay::COLOR_HEIGHT / 2, value, set));
}

fn open_notif(n: usize, tab: usize) -> Act {
    act(move |ui, _| {
        notif(n, |x| x.editing = true);
        ui.open(Page::Notif { n, tab });
    })
}

fn open_trigger(n: usize, which: Which, at: usize, editing: bool) -> Act {
    act(move |ui, _| {
        if editing {
            notif(n, |x| x.editing = true);
        }
        ui.open(Page::Trigger { n, which, t: at, tab: 0, editing, editor: Rc::default() });
    })
}

fn type_button(x: i32, n: usize, which: Which, at: usize, kind: TriggerType) -> Widget {
    let icon = match kind {
        TriggerType::Normal => "~",
        TriggerType::Regex => ".*",
        TriggerType::Key => "\u{1F511}",
    };
    let now = TriggerType::ALL.iter().position(|v| *v == kind).unwrap_or(0);
    cycle(x, TINY, lit(icon), now, TriggerType::ALL.len(), move |i| trigger(n, which, at, |t| t.kind = TriggerType::ALL[i]))
        .tip(t(&format!("notif.trigger.type.{}.tooltip", kind.name())))
}

fn handle(x: i32, item: Item, on: bool) -> Widget {
    let w = Widget::button(x, SMALL, lit(UP_DOWN), act(move |ui, _| ui.start_drag(item)));
    if on { w } else { w.off() }
}

fn notification_list(cx: &Cx, screen: &Screen, b: Bounds, rows: &mut Vec<Row>) {
    rows.push(header(cx, screen, &b, info("notif.list"), t("notif.list.tooltip"), None));
    let all: Vec<Notification> = config::with(|c| c.notifications.clone());
    let filtering = !screen.search.borrow().trim().is_empty();
    for (n, x) in all.iter().enumerate() {
        if !matches(screen, &x.string()) {
            continue;
        }
        let mut row = notification_row(cx, &b, n, x, filtering);
        if n > 0 {
            row.item = Some(Item { list: 0, index: n - 1 });
        }
        rows.push(row);
    }
    rows.push(add_row(&b, || config::with(|c| c.add_notif())));
}

/// `FilterList.Entry.NotifOptions`.
fn notification_row(cx: &Cx, b: &Bounds, n: usize, x_: &Notification, filtering: bool) -> Row {
    let (x, width) = (b.wide_x, b.wide_width);
    let single = (x_.triggers.len() == 1).then(|| x_.triggers[0].clone());
    let status_width = 24;
    let min_field = cx.str_width("#FFAAFF++");
    let mut sound_width = min_field;
    let sound_max = cx.str_width("block.note_block.chime++");
    let (mut show_color, mut show_sound) = (false, false);
    let mut trigger_width = width - NARROW - SMALL - NARROW - TINY - NARROW - TINY - NARROW - status_width;
    let nominal = 220;
    if trigger_width - nominal > min_field && x_.sound.enabled {
        show_sound = true;
        trigger_width -= sound_width;
    }
    if trigger_width - nominal > min_field && x_.text_style.do_color {
        show_color = true;
        trigger_width -= min_field;
    }
    if show_sound {
        let excess = trigger_width - nominal;
        trigger_width -= excess;
        let mut bonus = (excess as f64 * 0.7) as i32;
        let margin = (sound_width + bonus - 100).max(0);
        bonus -= (margin as f64 * 0.5) as i32;
        let margin = (sound_width + bonus - sound_max).max(0);
        bonus -= margin;
        sound_width += bonus;
        trigger_width += excess - bonus;
    }
    let field_width = trigger_width - if single.is_some() { TINY * 2 } else { 0 };
    let mut w = Vec::new();
    let mut at = x;
    if n != 0 {
        w.push(Widget::button(x - SMALL - SPACE - TINY, TINY, lit((n + 1).to_string()), act(|_, _| {})).off());
        w.push(handle(x - SMALL - SPACE, Item { list: 0, index: n - 1 }, !filtering));
    }
    if let Some(one) = &single {
        w.push(type_button(at, n, Which::Main, 0, one.kind));
        at += TINY;
        w.push(Widget::button(at, TINY, lit(EDIT), open_trigger(n, Which::Main, 0, true)).tip(t("notif.trigger.open.trigger_editor.tooltip")));
        at += TINY;
        let mut field = Field::new(&one.string, field_width, H, move |s| {
            trigger(n, Which::Main, 0, |t| t.string = s.trim().to_owned());
        })
        .max(240)
        .hint(t("notif.trigger.field.hint"));
        if one.kind == TriggerType::Regex {
            field = field.check(regex_check());
        }
        w.push(Widget::field(at, field_width, field.check(unique(n, Which::Main, 0))));
    } else {
        let empty = x_.triggers.first().is_none_or(|t| t.string.trim().is_empty());
        let shown = if empty { String::new() } else { label(cx, x_, field_width - 10) };
        let mut field = Field::new(&shown, field_width, H, |_| {}).max(240);
        if empty {
            field.hint = join(vec![colored(lit("> "), "yellow"), colored(t("notif.label.configure"), "white"), colored(lit(" <"), "yellow")]);
        }
        field.click = Some(open_notif(n, 0));
        let color = x_.text_style.clone();
        if color.is_enabled() {
            let c = 0xFF00_0000 | color.color as u32;
            field = field.color(move |_| c);
        }
        w.push(Widget::field(at, field_width, field));
    }
    at += field_width + NARROW;
    w.push(Widget::image(at, SMALL, open_notif(n, 0)).tip(t("notif.open.options.tooltip")));
    at += SMALL + NARROW;
    let style = x_.text_style.clone();
    let swatch = move |color: i32| rgb(lit(PAINT), if style.do_color { color } else { 0xFF_FFFF });
    let pick: Act = {
        let center = x + width / 2;
        act(move |ui, cx| {
            let value = notif(n, |x| x.text_style.color);
            color_picker(cx, ui, center, value, Rc::new(move |c| notif(n, |x| x.text_style.color = c)));
        })
    };
    let tip = |key: &str, on: bool| {
        join(vec![t(&format!("{key}.{}", if on { "enabled" } else { "disabled" })), lit("\n"), t("notif.click_edit")])
    };
    let color_at = if show_color { at + min_field } else { at };
    if show_color {
        let field = hex_field(min_field, style.color, move |c| notif(n, |x| x.text_style.color = c));
        w.push(Widget::field(at, min_field, field).tip(t("notif.color.field.tooltip")));
    }
    w.push(
        Widget::button(color_at, TINY, swatch(style.color), pick)
            .live(move || swatch(notif(n, |x| x.text_style.color)))
            .right(act(move |_, _| notif(n, |x| x.text_style.do_color = !x.text_style.do_color)))
            .tip(tip("notif.color.status.tooltip", style.do_color)),
    );
    at = color_at + TINY + NARROW;
    if show_sound {
        let list = Rc::new(sounds(cx));
        let field = Field::new(&x_.sound.id, sound_width, H, move |s| notif(n, |x| x.sound.set_id(s))).max(240).check(sound_check(list));
        w.push(Widget::field(at, sound_width, field).tip(t("notif.sound.field.tooltip")));
        at += sound_width;
    }
    let on = x_.sound.enabled;
    w.push(
        Widget::button(at, TINY, colored(lit(SOUND), if on { "white" } else { "red" }), open_notif(n, 2))
            .right(act(move |_, _| {
                notif(n, |x| {
                    let on = !x.sound.enabled;
                    x.sound.set_enabled(on)
                })
            }))
            .tip(tip("notif.sound.status.tooltip", on)),
    );
    w.push(toggle(x + width - status_width, status_width, None, x_.enabled, move |v| notif(n, |x| x.enabled = v)));
    if n != 0 {
        let remove = act(move |_, _| {
            config::with(|c| {
                c.remove_notif(n);
            })
        });
        w.push(Widget::button(x + width + SPACE, SMALL, lit(CROSS), remove).confirm(cross()));
    }
    Row::new(w)
}

fn control_list(b: Bounds, rows: &mut Vec<Row>) {
    let (x, width) = (b.dyn_x, b.dyn_width);
    let w = (width - SPACE) / 2;
    let c = config::with(|c| (c.send_mode, c.debug_mode, c.notif_mode, c.restyle_mode));
    let tip = |key: &str, word: &str| t(&format!("control.{key}.status.{word}.tooltip"));
    let send = join(vec![tip("send_mode", c.0.name()), lit("\n\n"), t("control.send_mode.tooltip")]);
    rows.push(Row::new(vec![
        choice(x, w, "control.send_mode", "control.send_mode", SendMode::ALL, c.0, SendMode::name, |c, v| c.send_mode = v).tip(send),
        choice(x + width - w, w, "control.debug_mode", "control.debug_mode", DebugMode::ALL, c.1, DebugMode::name, |c, v| c.debug_mode = v)
            .tip(tip("debug_mode", c.1.name())),
    ]));
    rows.push(Row::new(vec![
        choice(x, w, "control.notif_mode", "control.notif_mode", NotifMode::ALL, c.2, NotifMode::name, |c, v| c.notif_mode = v)
            .tip(tip("notif_mode", c.2.name())),
        choice(x + width - w, w, "control.restyle_mode", "control.restyle_mode", RestyleMode::ALL, c.3, RestyleMode::name, |c, v| c.restyle_mode = v)
            .tip(tip("restyle_mode", c.3.name())),
    ]));
}

fn default_list(cx: &Cx, b: Bounds, rows: &mut Vec<Row>) {
    let (x, width) = (b.entry_x, b.entry_width);
    rows.push(text_row(&b, info("default.list"), Some(t("default.list.tooltip"))));
    let (color, sound) = config::with(|c| (c.default_color, c.default_sound.clone()));
    let field_width = cx.str_width("#FFAAFF+++");
    let pick = act(move |ui, cx| {
        let value = config::with(|c| c.default_color);
        color_picker(cx, ui, x + width / 2, value, Rc::new(|v| config::with(|c| c.default_color = v)));
    });
    let field = hex_field(field_width, color, |v| config::with(|c| c.default_color = v));
    rows.push(Row::new(vec![
        Widget::button(x, width - field_width - SPACE, rgb(t("default.color"), color), pick)
            .live(|| rgb(t("default.color"), config::with(|c| c.default_color))),
        Widget::field(x + width - field_width, field_width, field),
    ]));
    let choose = act(move |ui, cx| {
        sound_dropdown(
            cx,
            ui,
            &b,
            Rc::new(|| config::with(|c| c.default_sound.id.clone())),
            Rc::new(|s| config::with(|c| c.default_sound.set_id(s))),
        );
    });
    rows.push(button_row(&b, ta("default.sound", lit(sound.id.clone())), choose));
    rows.push(Row::new(vec![volume_slider(
        x, width, sound.volume,
        |v| config::with(|c| c.default_sound.set_volume(v)),
        || config::with(|c| c.default_sound.volume),
    )]));
    rows.push(Row::new(vec![pitch_slider(
        x, width, sound.pitch,
        |v| config::with(|c| c.default_sound.set_pitch(v)),
        || config::with(|c| c.default_sound.pitch),
    )]));
    rows.push(Row::new(vec![
        source_button(x, width - SMALL - SPACE),
        Widget::button(x + width - SMALL, SMALL, lit(SOUND), act(|_, _| volume_screen())).tip(t("notif.sound.open.minecraft_volume")),
    ]));
}

fn detection_list(b: Bounds, rows: &mut Vec<Row>) {
    let (x, width) = (b.dyn_x, b.dyn_width);
    let c = config::with(|c| {
        (c.detection_mode, c.action_bar_detection_mode, c.title_detection_mode, c.subtitle_detection_mode, c.check_own_messages, c.sender_detection_mode, c.prefixes.clone())
    });
    rows.push(text_row(&b, info("detection.message"), Some(t("detection.message.tooltip"))));
    let word = c.0.name();
    rows.push(Row::new(vec![
        choice(x, width, "detection.message.chat.mode", "detection.message.chat.mode", ChatDetectionMode::ALL, c.0, ChatDetectionMode::name, |c, v| c.detection_mode = v)
            .tip(t(&format!("detection.message.chat.mode.status.{word}.tooltip"))),
    ]));
    let common: [(&str, CommonDetectionMode, fn(&mut Config, CommonDetectionMode)); 3] = [
        ("action_bar", c.1, |c, v| c.action_bar_detection_mode = v),
        ("title", c.2, |c, v| c.title_detection_mode = v),
        ("subtitle", c.3, |c, v| c.subtitle_detection_mode = v),
    ];
    for (name, value, set) in common {
        let at = CommonDetectionMode::ALL.iter().position(|v| *v == value).unwrap_or(0);
        let status = |w: &str| format!("detection.message.common.mode.status.{w}");
        let label = named(t(&format!("detection.message.{name}.mode")), t(&status(value.name())));
        let button = cycle(x, width, label, at, CommonDetectionMode::ALL.len(), move |i| config::with(|c| set(c, CommonDetectionMode::ALL[i])));
        rows.push(Row::new(vec![button.tip(t(&format!("{}.tooltip", status(value.name()))))]));
    }
    rows.push(text_row(&b, info("detection.sender"), Some(t("detection.sender.tooltip"))));
    rows.push(Row::new(vec![
        toggle(x, width, Some(t("detection.self_notify")), c.4, |v| config::with(|c| c.check_own_messages = v)).tip(t("detection.self_notify.tooltip")),
    ]));
    let word = c.5.name();
    rows.push(Row::new(vec![
        choice(x, width, "detection.sender.mode", "detection.sender.mode", SenderDetectionMode::ALL, c.5, SenderDetectionMode::name, |c, v| c.sender_detection_mode = v)
            .tip(t(&format!("detection.sender.mode.status.{word}.tooltip"))),
    ]));
    rows.push(text_row(&b, info("detection.prefix.list"), Some(t("detection.prefix.list.tooltip"))));
    let (x, width) = (b.entry_x, b.entry_width);
    for (i, prefix) in c.6.iter().enumerate() {
        let field = Field::new(prefix, width, H, move |s| {
            config::with(|c| {
                if let Some(p) = c.prefixes.get_mut(i) {
                    *p = s.trim().to_owned();
                }
            })
        })
        .max(30);
        let remove = act(move |_, _| {
            config::with(|c| {
                if i < c.prefixes.len() {
                    c.prefixes.remove(i);
                }
            })
        });
        rows.push(Row::new(vec![Widget::field(x, width, field), Widget::button(x + width + SPACE, SMALL, cross(), remove)]));
    }
    rows.push(button_row(&b, lit("+"), act(|_, _| config::with(|c| c.prefixes.push(String::new())))));
}

fn notif_page(cx: &Cx, screen: &Screen, b: Bounds, n: usize, tab: usize) -> Built {
    let mut page = blank();
    let Some(x) = config::with(|c| c.notifications.get(n).cloned()) else { return page };
    let shown = |on: bool, len: usize| if on { len } else { 0 };
    page.tabs = tabs(
        cx,
        vec![
            counted("notif.trigger", x.triggers.len()),
            t("notif.format"),
            t("notif.sound"),
            counted("notif.inclusion", shown(x.inclusion_enabled, x.inclusion_triggers.len())),
            counted("notif.exclusion", shown(x.exclusion_enabled, x.exclusion_triggers.len())),
            counted("notif.response", shown(x.response_enabled, x.responses.len())),
            t("notif.misc"),
        ],
        tab,
    );
    match tab {
        0 => {
            page.rows.push(header(cx, screen, &b, info("notif.trigger.list"), t("notif.trigger.list.tooltip"), None));
            trigger_list(screen, &b, n, &x, Which::Main, &mut page.rows);
            page.rows.push(add_row(&b, move || notif(n, |x| x.triggers.push(Trigger::new("")))));
            let skip = if n == 0 { 2 } else { 0 };
            page.mover = Some(Rc::new(move |_, from, to| notif(n, |x| moved(&mut x.triggers, from + skip, to + skip))));
        }
        1 => format_list(cx, b, n, &x, &mut page.rows),
        2 => sound_list(cx, b, n, &x, &mut page.rows),
        3 | 4 => {
            let (which, name, on) = if tab == 3 {
                (Which::Inclusion, "inclusion", x.inclusion_enabled)
            } else {
                (Which::Exclusion, "exclusion", x.exclusion_enabled)
            };
            let set: Rc<dyn Fn(bool)> = Rc::new(move |v| {
                notif(n, |x| match which {
                    Which::Inclusion => x.inclusion_enabled = v,
                    _ => x.exclusion_enabled = v,
                })
            });
            let title = info(&format!("notif.{name}.list"));
            let tip = t(&format!("notif.{name}.list.tooltip"));
            page.rows.push(header(cx, screen, &b, title, tip, Some((on, set))));
            trigger_list(screen, &b, n, &x, which, &mut page.rows);
            page.rows.push(add_row(&b, move || notif(n, |x| list_mut(x, which).push(Trigger::new("")))));
            page.mover = Some(Rc::new(move |_, from, to| notif(n, |x| moved(list_mut(x, which), from, to))));
        }
        5 => {
            response_list(cx, screen, b, n, &x, &mut page.rows);
            page.mover = Some(Rc::new(move |_, from, to| notif(n, |x| moved(&mut x.responses, from, to))));
        }
        _ => misc_list(cx, b, n, &x, &mut page.rows),
    }
    page.footer = vec![done(cx, &b)];
    page
}

/// `FilterList.Entry.TriggerOptions`, `LockedTriggerOptions` and `StyleTargetOptions`.
fn trigger_list(screen: &Screen, b: &Bounds, n: usize, x_: &Notification, which: Which, rows: &mut Vec<Row>) {
    let (x, width) = (b.wide_x, b.wide_width);
    let user = n == 0 && which == Which::Main;
    let styled = which == Which::Main;
    let filtering = !screen.search.borrow().trim().is_empty();
    for (i, one) in list(x_, which).iter().enumerate() {
        if !matches(screen, &one.string) {
            continue;
        }
        if user && i <= 1 {
            let key = if i == 0 { "notif.trigger.list.special.profile_name" } else { "notif.trigger.list.special.display_name" };
            let field = Field::new(&one.string, width, H, |_| {}).max(240).read_only();
            rows.push(Row::new(vec![Widget::field(x, width, field).tip(t(key)).off()]));
            continue;
        }
        let item = Item { list: 0, index: i - if user { 2 } else { 0 } };
        let field_width = width - TINY * 2 - if styled { TINY } else { 0 };
        let mut w = Vec::new();
        let mut at = x;
        w.push(Widget::button(x - SMALL - SPACE - TINY, TINY, lit((i + 1).to_string()), act(|_, _| {})).off());
        w.push(handle(x - SMALL - SPACE, item, !filtering));
        w.push(type_button(at, n, which, i, one.kind));
        at += TINY;
        w.push(Widget::button(at, TINY, lit(EDIT), open_trigger(n, which, i, false)).tip(t("notif.trigger.open.trigger_editor.tooltip")));
        at += TINY;
        let mut field = Field::new(&one.string, field_width, H, move |s| trigger(n, which, i, |t| t.string = s.trim().to_owned()))
            .max(240)
            .hint(t("notif.trigger.field.hint"))
            .check(unique(n, which, i));
        if one.kind == TriggerType::Regex {
            field = field.check(regex_check());
        }
        w.push(Widget::field(at, field_width, field));
        at += field_width;
        if styled {
            let add = Widget::button(at, TINY, lit("+"), act(move |_, _| trigger(n, which, i, |t| t.style_target.enabled = true)));
            w.push(if one.style_target.enabled { add.off() } else { add.tip(t("notif.trigger.style_target.add.tooltip")) });
        }
        let remove = act(move |_, _| {
            notif(n, |x| {
                let v = list_mut(x, which);
                if i < v.len() {
                    v.remove(i);
                }
            })
        });
        w.push(Widget::button(x + width + SPACE, SMALL, cross(), remove));
        let mut row = Row::new(w);
        row.item = Some(item);
        rows.push(row);
        if styled && one.style_target.enabled {
            let mut row = style_row(b, n, which, i, &one.style_target, 0);
            row.item = Some(item);
            row.trailer = true;
            rows.push(row);
        }
    }
}

fn style_row(b: &Bounds, n: usize, which: Which, i: usize, target: &StyleTarget, keep: u8) -> Row {
    let (x, width) = (b.wide_x, b.wide_width);
    let field_width = width - TINY * 4;
    let mut at = x + TINY;
    let mut w = vec![Widget::label(at, TINY, lit(INFO)).tip(t("notif.trigger.style_target.tooltip"))];
    at += TINY;
    let kind = target.kind;
    let icon = match kind {
        TargetType::Normal => "~",
        TargetType::Regex => ".*",
        TargetType::Capturing => "()",
    };
    let now = TargetType::ALL.iter().position(|v| *v == kind).unwrap_or(0);
    w.push(
        cycle(at, TINY, lit(icon), now, TargetType::ALL.len(), move |j| trigger(n, which, i, |t| t.style_target.kind = TargetType::ALL[j]))
            .tip(t(&format!("notif.trigger.style_target.type.{}.tooltip", kind.name()))),
    );
    at += TINY;
    let mut field = Field::new(&target.string, field_width, H, move |s| {
        trigger(n, which, i, |t| t.style_target.string = s.trim().to_owned());
        if keep > 0 {
            rebuild();
        }
    })
    .max(240)
    .keep(keep)
    .hint(t("notif.trigger.style_target.field.hint"));
    if kind == TargetType::Regex {
        field = field.check(regex_check());
    }
    w.push(Widget::field(at, field_width, field));
    w.push(Widget::button(x + width - TINY, TINY, cross(), act(move |_, _| trigger(n, which, i, |t| t.style_target.enabled = false))));
    Row::new(w)
}

fn response_list(cx: &Cx, screen: &Screen, b: Bounds, n: usize, x_: &Notification, rows: &mut Vec<Row>) {
    let set: Rc<dyn Fn(bool)> = Rc::new(move |v| notif(n, |x| x.response_enabled = v));
    let title = info("notif.response.list");
    rows.push(header(cx, screen, &b, title, t("notif.response.list.tooltip"), Some((x_.response_enabled, set))));
    let (x, width) = (b.wide_x, b.wide_width);
    let time_width = cx.str_width("00000");
    let message_width = width - time_width * 2 - TINY - 2;
    fn response<T: Default>(n: usize, i: usize, f: impl FnOnce(&mut Response) -> T) -> T {
        notif(n, |x| x.responses.get_mut(i).map(f).unwrap_or_default())
    }
    for (i, r) in x_.responses.iter().enumerate() {
        if !matches(screen, &r.string) {
            continue;
        }
        let item = Item { list: 0, index: i };
        let mut w = vec![handle(x - SMALL - SPACE, item, true)];
        let kind = r.kind;
        let icon = match kind {
            ResponseType::Normal => "~",
            ResponseType::Regex => ".*",
            ResponseType::CommandKeys => "K",
        };
        let now = ResponseType::ALL.iter().position(|v| *v == kind).unwrap_or(0);
        w.push(
            cycle(x, TINY, lit(icon), now, ResponseType::ALL.len(), move |j| response(n, i, |r| r.kind = ResponseType::ALL[j]))
                .tip(t(&format!("notif.response.type.{}.tooltip", kind.name()))),
        );
        let at = x + TINY + 1;
        if kind == ResponseType::CommandKeys {
            // CommandKeys is another mod that is not on Horizon: the two key names are kept as text.
            let field = Field::new(&r.string, message_width, H, move |s| response(n, i, |r| r.string = s.trim().to_owned()))
                .max(240)
                .hint(t("notif.response.commandkeys.key"));
            w.push(Widget::field(at, message_width, field).tip(t("notif.response.commandkeys.key.tooltip")));
        } else {
            let field = Field::new(&r.string, message_width, H, move |s| response(n, i, |r| r.string = s.trim().to_owned())).lines(H * 2, 256);
            w.push(Widget::field(at, message_width, field));
        }
        for (offset, value, tip, delay) in [
            (time_width * 2, r.delay_ticks, "notif.response.time.tooltip", true),
            (time_width, r.cooldown_ticks, "notif.response.cooldown.tooltip", false),
        ] {
            let field = Field::new(&value.to_string(), time_width, H, move |s| {
                if let Ok(v) = s.trim().parse::<i32>() {
                    response(n, i, |r| if delay { r.delay_ticks = v } else { r.cooldown_ticks = v });
                }
            })
            .max(5)
            .check(pos_int_check())
            .strict();
            w.push(Widget::field(x + width - offset, time_width, field).tip(t(tip)));
        }
        let remove = act(move |_, _| {
            notif(n, |x| {
                if i < x.responses.len() {
                    x.responses.remove(i);
                }
            })
        });
        w.push(Widget::button(x + width + SPACE, SMALL, cross(), remove));
        let mut row = Row::new(w);
        row.item = Some(item);
        rows.push(row);
        let mut space = Row::space();
        space.item = Some(item);
        space.trailer = true;
        rows.push(space);
    }
    rows.push(add_row(&b, move || notif(n, |x| x.responses.push(Response::default()))));
}

fn format_list(cx: &Cx, b: Bounds, n: usize, x_: &Notification, rows: &mut Vec<Row>) {
    let (x, width) = (b.entry_x, b.entry_width);
    rows.push(text_row(&b, info("notif.format.list"), Some(t("notif.format.list.tooltip"))));
    let style = x_.text_style.clone();
    let status_width = 24;
    let field_width = cx.str_width("#FFAAFF+++");
    let main_width = width - field_width - status_width - SPACE * 2;
    let pick = act(move |ui, cx| {
        let value = notif(n, |x| x.text_style.color);
        color_picker(cx, ui, x + width / 2, value, Rc::new(move |v| notif(n, |x| x.text_style.color = v)));
    });
    let field = hex_field(field_width, style.color, move |v| notif(n, |x| x.text_style.color = v));
    rows.push(Row::new(vec![
        Widget::button(x, main_width, rgb(t("notif.format.color"), style.color), pick)
            .live(move || rgb(t("notif.format.color"), notif(n, |x| x.text_style.color))),
        Widget::field(x + main_width + SPACE, field_width, field),
        toggle(x + width - status_width, status_width, None, style.do_color, move |v| notif(n, |x| x.text_style.do_color = v)),
    ]));
    let format = |x: i32, w: i32, name: &str, code: &str, value: FormatMode, set: fn(&mut TextStyle, FormatMode)| {
        let shown = match value {
            FormatMode::On => colored(join(vec![lit(code), tr("options.on".into())]), "green"),
            FormatMode::Off => colored(tr("options.off".into()), "red"),
            FormatMode::Disabled => colored(lit("/"), "gray"),
        };
        let at = FormatMode::ALL.iter().position(|v| *v == value).unwrap_or(0);
        let button = cycle(x, w, named(t(&format!("notif.format.{name}")), shown), at, FormatMode::ALL.len(), move |i| {
            notif(n, |x| set(&mut x.text_style, FormatMode::ALL[i]))
        });
        if value == FormatMode::Disabled { button.tip(t("notif.format.disabled.tooltip")) } else { button }
    };
    let w = (width - SPACE * 2) / 3;
    rows.push(Row::new(vec![
        format(x, w, "bold", "\u{a7}l", style.bold, |s, v| s.bold = v),
        format(x + width / 2 - w / 2, w, "italic", "\u{a7}o", style.italic, |s, v| s.italic = v),
        format(x + width - w, w, "underline", "\u{a7}n", style.underlined, |s, v| s.underlined = v),
    ]));
    let w = (width - SPACE) / 2;
    rows.push(Row::new(vec![
        format(x, w, "strikethrough", "\u{a7}m", style.strikethrough, |s, v| s.strikethrough = v),
        format(x + width - w, w, "obfuscate", "\u{a7}k", style.obfuscated, |s, v| s.obfuscated = v),
    ]));
}

const SOUND_GROUPS: [(&str, &[&str]); 5] = [
    ("noteblock", &[
        "block.note_block.banjo", "block.note_block.bass", "block.note_block.basedrum", "block.note_block.bell",
        "block.note_block.bit", "block.note_block.chime", "block.note_block.cow_bell", "block.note_block.didgeridoo",
        "block.note_block.flute", "block.note_block.guitar", "block.note_block.harp", "block.note_block.hat",
        "block.note_block.iron_xylophone", "block.note_block.pling", "block.note_block.snare", "block.note_block.trumpet",
        "block.note_block.trumpet_exposed", "block.note_block.trumpet_oxidized", "block.note_block.trumpet_weathered",
        "block.note_block.xylophone",
    ]),
    ("power", &[
        "block.beacon.activate", "block.beacon.deactivate", "block.beacon.power_select", "block.conduit.activate",
        "block.conduit.deactivate", "block.end_portal_frame.fill", "block.portal.travel", "block.portal.trigger",
        "entity.enderman.teleport", "item.trident.return", "entity.elder_guardian.curse", "entity.warden.sonic_boom",
        "entity.evoker.cast_spell", "entity.evoker.prepare_summon", "entity.evoker.prepare_attack",
        "entity.zombie_villager.converted",
    ]),
    ("explosion", &[
        "entity.tnt.primed", "entity.generic.explode", "entity.lightning_bolt.thunder", "item.firecharge.use",
        "block.fire.extinguish", "entity.firework_rocket.blast", "entity.firework_rocket.large_blast",
        "entity.firework_rocket.twinkle",
    ]),
    ("illager", &[
        "entity.villager.ambient", "entity.villager.yes", "entity.villager.no", "entity.villager.trade",
        "entity.pillager.ambient", "entity.vindicator.ambient", "entity.vindicator.celebrate", "entity.evoker.ambient",
    ]),
    ("misc", &[
        "entity.arrow.hit_player", "block.bell.use", "block.amethyst_block.hit", "block.amethyst_cluster.place",
        "entity.allay.item_thrown", "entity.iron_golem.repair", "block.anvil.land", "item.shield.block",
        "item.shield.break", "entity.player.death", "entity.goat.screaming.prepare_ram", "ui.button.click",
    ]),
];

fn sound_list(cx: &Cx, b: Bounds, n: usize, x_: &Notification, rows: &mut Vec<Row>) {
    let (x, width) = (b.entry_x, b.entry_width);
    let sound = &x_.sound;
    let status_width = 25;
    let field_width = width - status_width - NARROW;
    let choose = act(move |ui, cx| {
        sound_dropdown(
            cx,
            ui,
            &b,
            Rc::new(move || notif(n, |x| x.sound.id.clone())),
            Rc::new(move |s| notif(n, |x| x.sound.set_id(s))),
        );
    });
    let mut field = Field::new(&sound.id, field_width, H, |_| {}).max(240).check(sound_check(Rc::new(sounds(cx))));
    field.click = Some(choose);
    rows.push(Row::new(vec![
        Widget::field(x, field_width, field),
        toggle(x + width - status_width, status_width, None, sound.enabled, move |v| notif(n, |x| x.sound.set_enabled(v))),
    ]));
    rows.push(Row::new(vec![volume_slider(
        x, width, sound.volume,
        move |v| notif(n, |x| x.sound.set_volume(v)),
        move || notif(n, |x| x.sound.volume),
    )]));
    rows.push(Row::new(vec![pitch_slider(
        x, width, sound.pitch,
        move |v| notif(n, |x| x.sound.set_pitch(v)),
        move || notif(n, |x| x.sound.pitch),
    )]));
    let test = join(vec![colored(lit("> "), "yellow"), colored(t("notif.sound.test"), "white"), colored(lit(" <"), "yellow")]);
    let preview = act(move |_, cx| {
        let s = notif(n, |x| (x.sound.id.clone(), x.sound.volume, x.sound.pitch));
        play(cx, &s.0, s.1, s.2);
    });
    rows.push(Row::new(vec![Widget::button(x, width, test, preview).silent()]));
    rows.push(Row::new(vec![
        source_button(x, width - SMALL - 1),
        Widget::button(x + width - SMALL, SMALL, lit(SOUND), act(|_, _| volume_screen())).tip(t("notif.sound.open.minecraft_volume.tooltip")),
    ]));
    for (group, ids) in SOUND_GROUPS {
        rows.push(text_row(&b, tr(format!("sound.chatnotify.group.{group}")), None));
        let w = (width - 1) / 2;
        for pair in ids.chunks(2) {
            let mut widgets = Vec::new();
            for (k, id) in pair.iter().enumerate() {
                let pick = act(move |_, cx| {
                    notif(n, |x| x.sound.set_id(id));
                    let s = notif(n, |x| (x.sound.volume, x.sound.pitch));
                    play(cx, id, s.0, s.1);
                });
                let left = if k == 0 { x } else { x + width - w };
                widgets.push(Widget::button(left, w, tr(format!("sound.chatnotify.id.{id}")), pick).silent());
            }
            rows.push(Row::new(widgets));
        }
    }
}

fn misc_list(cx: &Cx, b: Bounds, n: usize, x_: &Notification, rows: &mut Vec<Row>) {
    let (x, width) = (b.wide_x, b.wide_width);
    let status_width = 24;
    let defaults = Notification::blank(Sound::default(), TextStyle::default());
    let heading = |key: &str| t(key);
    rows.push(text_row(&b, heading("notif.misc.control"), None));
    let own = x_.check_own_mode;
    let at = CheckOwnMode::ALL.iter().position(|v| *v == own).unwrap_or(0);
    let status = format!("notif.misc.control.self_notify.status.{}", own.name());
    rows.push(Row::new(vec![
        cycle(b.entry_x, b.entry_width, named(t("detection.self_notify"), t(&status)), at, CheckOwnMode::ALL.len(), move |i| {
            notif(n, |x| x.check_own_mode = CheckOwnMode::ALL[i])
        })
        .tip(t(&format!("{status}.tooltip"))),
    ]));
    let names = [
        "notif.misc.control.cooldown", "notif.misc.control.restartCooldownOnTrigger", "notif.misc.timing.delay",
        "notif.misc.timing.title_fade_in", "notif.misc.timing.title_stay", "notif.misc.timing.title_fade_out",
        "notif.misc.timing.status_bar_stay", "notif.misc.timing.toast_stay",
    ];
    // `registerLabel`: the widest label sets the column (some are measured under keys the mod has no text for).
    let longest = names
        .iter()
        .enumerate()
        .map(|(i, key)| {
            let domain = if i < 3 { "options" } else { "option" };
            cx.width(&join(vec![tr(format!("{domain}.chatnotify.{key}")), lit(": ")]))
        })
        .max()
        .unwrap_or(0);
    let number_row = |key: &str, value: i32, default: i32, set: fn(&mut Notification, i32)| {
        let label_width = if 0.7 < longest as f64 / width as f64 { (0.7 * width as f64).floor() as i32 } else { longest };
        let field_width = width - status_width - label_width - 2 * SPACE;
        let hint = t(key);
        let tip = join(vec![t(key), lit(".\n"), t(&format!("{key}.tooltip"))]);
        let field = Field::new(&value.to_string(), field_width, H, move |s| {
            if let Ok(v) = s.trim().parse::<i32>() {
                notif(n, |x| set(x, v));
            }
        })
        .max(256)
        .check(pos_int_check())
        .strict()
        .hint(hint.clone());
        Row::new(vec![
            Widget::label(x, label_width, join(vec![hint, lit(": ")])),
            Widget::field(x + label_width + SPACE, field_width, field).tip(tip),
            Widget::button(x + width - status_width, status_width, lit(RESET), act(move |_, _| notif(n, |x| set(x, default)))),
        ])
    };
    rows.push(number_row("notif.misc.control.cooldown", x_.cooldown, defaults.cooldown, |x, v| x.cooldown = v));
    let restart = x_.restart_cooldown_on_trigger;
    rows.push(Row::new(vec![
        toggle(x, width, Some(t("notif.misc.control.restartCooldownOnTrigger")), restart, move |v| {
            notif(n, |x| x.restart_cooldown_on_trigger = v)
        })
        .tip(t("notif.misc.control.restartCooldownOnTrigger.tooltip")),
    ]));
    let codes = join(vec![t("notif.misc.msg.tooltip.format_codes"), lit("\n\n"), t("notif.misc.msg.tooltip.regex_groups")]);
    rows.push(text_row(&b, info("notif.misc.msg"), Some(codes)));
    type Get = fn(&Notification) -> (String, bool);
    type SetText = fn(&mut Notification, String);
    type SetOn = fn(&mut Notification, bool);
    let messages: [(&str, &str, Get, SetText, SetOn); 7] = [
        ("replacement", "blank_hide", |x| (x.replacement_msg.clone(), x.replacement_msg_enabled), |x, v| x.replacement_msg = v, |x, v| x.replacement_msg_enabled = v),
        ("status_bar", "blank_original", |x| (x.status_bar_msg.clone(), x.status_bar_msg_enabled), |x, v| x.status_bar_msg = v, |x, v| x.status_bar_msg_enabled = v),
        ("title", "blank_original", |x| (x.title_msg.clone(), x.title_msg_enabled), |x, v| x.title_msg = v, |x, v| x.title_msg_enabled = v),
        ("subtitle", "blank_original", |x| (x.subtitle_msg.clone(), x.subtitle_msg_enabled), |x, v| x.subtitle_msg = v, |x, v| x.subtitle_msg_enabled = v),
        ("toast", "blank_original", |x| (x.toast_msg.clone(), x.toast_msg_enabled), |x, v| x.toast_msg = v, |x, v| x.toast_msg_enabled = v),
        ("typed", "blank_original", |x| (x.typed_msg.clone(), x.typed_msg_enabled), |x, v| x.typed_msg = v, |x, v| x.typed_msg_enabled = v),
        ("clipboard", "blank_original", |x| (x.clipboard_msg.clone(), x.clipboard_msg_enabled), |x, v| x.clipboard_msg = v, |x, v| x.clipboard_msg_enabled = v),
    ];
    for (name, blank_key, get, set, on) in messages {
        let (value, enabled) = get(x_);
        let field_width = width - status_width - SPACE;
        let hint = t(&format!("notif.misc.msg.{name}"));
        let tip = join(vec![
            hint.clone(), lit(".\n"), t(&format!("notif.misc.msg.{name}.tooltip")), lit("\n\n"),
            t(&format!("notif.misc.msg.tooltip.{blank_key}")),
        ]);
        let field = Field::new(&value, field_width, H, move |s| notif(n, |x| set(x, s.to_owned()))).max(256).hint(hint);
        rows.push(Row::new(vec![
            Widget::field(x, field_width, field).tip(tip),
            toggle(x + width - status_width, status_width, None, enabled, move |v| notif(n, |x| on(x, v))),
        ]));
    }
    rows.push(text_row(&b, info("notif.misc.timing"), Some(t("notif.misc.timing.tooltip"))));
    let sync = x_.sound_sync;
    let sync_tip = if sync { "notif.misc.timing.sound_delay.tooltip.on" } else { "notif.misc.timing.sound_delay.tooltip.off" };
    rows.push(Row::new(vec![
        toggle(x, width, Some(t("notif.misc.timing.sound_delay")), sync, move |v| notif(n, |x| x.sound_sync = v)).tip(t(sync_tip)),
    ]));
    rows.push(number_row("notif.misc.timing.delay", x_.delay, defaults.delay, |x, v| x.delay = v));
    rows.push(number_row("notif.misc.timing.title_fade_in", x_.title_fade_in, defaults.title_fade_in, |x, v| x.title_fade_in = v));
    rows.push(number_row("notif.misc.timing.title_stay", x_.title_stay, defaults.title_stay, |x, v| x.title_stay = v));
    rows.push(number_row("notif.misc.timing.title_fade_out", x_.title_fade_out, defaults.title_fade_out, |x, v| x.title_fade_out = v));
    rows.push(number_row("notif.misc.timing.status_bar_stay", x_.status_bar_stay, defaults.status_bar_stay, |x, v| x.status_bar_stay = v));
    rows.push(number_row("notif.misc.timing.toast_stay", x_.toast_stay, defaults.toast_stay, |x, v| x.toast_stay = v));
    rows.push(text_row(&b, heading("notif.misc.reset"), None));
    let reset = act(|ui, _| {
        let yes = act(|ui, _| {
            config::reset_and_save();
            ui.stack.truncate(1);
            ui.closed = true;
        });
        confirm(ui, "notif.misc.reset", "notif.misc.reset.confirm", yes);
    });
    rows.push(Row::new(vec![
        Widget::button(b.entry_x, b.entry_width, t("notif.misc.reset.button"), reset).tip(t("notif.misc.reset.tooltip")),
    ]));
}

// --- trigger editor ------------------------------------------------------------------------------

/// A widget over two rows (`entryHeight + defaultEntryHeight`).
fn tall(mut widget: Widget) -> Widget {
    widget.dim.height = H + 25;
    widget
}

fn editor_list(cx: &Cx, b: Bounds, n: usize, which: Which, at: usize, editor: &Rc<RefCell<Editor>>) -> Vec<Row> {
    let mut rows = Vec::new();
    let Some((one, style)) = config::with(|c| {
        let x = c.notifications.get(n)?;
        Some((list(x, which).get(at)?.clone(), x.text_style.clone()))
    }) else {
        return rows;
    };
    let (x, width) = (b.wide_x, b.wide_width);
    let field_width = width - TINY * 2;
    let mut field = Field::new(&one.string, field_width, H, move |s| {
        trigger(n, which, at, |t| t.string = s.trim().to_owned());
        rebuild();
    })
    .lines(H + 25, 32500)
    .keep(2)
    .hint(t("notif.trigger.field.hint"));
    if one.kind == TriggerType::Regex {
        field = field.check(regex_check());
    }
    let add = Widget::button(x + TINY + field_width, TINY, lit("+"), act(move |_, _| trigger(n, which, at, |t| t.style_target.enabled = true)));
    let add = if one.style_target.enabled { add.off() } else { add.tip(t("notif.trigger.style_target.add.tooltip")) };
    rows.push(Row::new(vec![type_button(x, n, which, at, one.kind), Widget::field(x + TINY, field_width, field), add]));
    rows.push(Row::space());
    if one.style_target.enabled {
        rows.push(style_row(&b, n, which, at, &one.style_target, 3));
    }
    let (filter, restyle, text, keys) = {
        let e = editor.borrow();
        (e.filter, e.restyle, e.text.clone(), e.keys.clone())
    };
    let label_width = 40;
    let display_width = width - label_width - SPACE;
    for (name, value, hint) in [
        ("notif.trigger.editor.display.text", text, Some("notif.trigger.editor.display.text.hint")),
        ("notif.trigger.editor.display.key", keys, None),
    ] {
        let mut field = Field::new(&value, display_width, H, |_| {}).lines(H + 25, 32500);
        if let Some(hint) = hint {
            field = field.hint(t(hint));
        }
        rows.push(Row::new(vec![
            tall(Widget::button(x, label_width, t(name), act(|_, _| {})).off()),
            Widget::field(x + width - display_width, display_width, field),
        ]));
        rows.push(Row::space());
    }
    let w = (width - SPACE * 2) / 3;
    let (a, c) = (editor.clone(), editor.clone());
    let pick = act(move |ui, cx| {
        color_picker(cx, ui, x + width / 2, style.color, Rc::new(move |v| notif(n, |x| x.text_style.color = v)));
    });
    rows.push(Row::new(vec![
        toggle(x, w, Some(t("notif.trigger.editor.filter")), filter, move |v| a.borrow_mut().filter = v),
        toggle(x + w + SPACE, w, Some(t("notif.trigger.editor.restyle")), restyle, move |v| c.borrow_mut().restyle = v),
        Widget::button(x + width - w, w, rgb(t("notif.format.color"), style.color), pick),
    ]));
    let all = config::with(|c| c.restyle_mode == RestyleMode::AllInstances);
    let mut shown = 0;
    for line in crate::matching::preview(&crate::matching::remembered(), &one, &style, restyle, all).iter().rev() {
        if filter && !line.hit {
            continue;
        }
        let height = 9 * cx.split(&line.text, width).len().max(1) as i32;
        let (editor, plain, line_keys) = (editor.clone(), line.plain.clone(), line.keys.clone());
        let none = cx.string(&t("notif.trigger.editor.display.key.none"));
        let click = act(move |ui, _| {
            let mut e = editor.borrow_mut();
            e.text = plain.clone();
            e.keys = if line_keys.is_empty() { none.clone() } else { line_keys.join("\n") };
            ui.screen().scroll = 0.0;
        });
        rows.push(Row::new(vec![Widget::message(x, width, height, line.text.clone(), click)]));
        for _ in 0..(height - 1) / 25 {
            rows.push(Row::space());
        }
        shown += 1;
    }
    if shown == 0 {
        rows.push(Row::new(vec![Widget::label(x, width, t("notif.trigger.editor.recent_messages.none"))]));
    }
    rows
}

/// `KeySelectorList`.
fn key_list(b: Bounds, n: usize, which: Which, at: usize) -> Vec<Row> {
    const GROUPS: [(&str, &[&str]); 4] = [
        ("chat", &[".", "chat.type", "chat.type.text", "chat.type.announcement", "chat.type.admin", "chat.type.emote", "chat.type.team.sent", "chat.type.team.text"]),
        ("player", &["multiplayer.player.joined", "multiplayer.player.left", "death."]),
        ("advancement", &["chat.type.advancement", "chat.type.advancement.task", "chat.type.advancement.goal", "chat.type.advancement.challenge"]),
        ("command", &["commands.", "commands.message.display", "commands.message.display.incoming", "commands.message.display.outgoing"]),
    ];
    let (x, width) = (b.entry_x, b.entry_width);
    let mut rows = vec![text_row(&b, info("notif.trigger.selector.list"), Some(t("notif.trigger.selector.list.tooltip")))];
    let (value, kind) = trigger(n, which, at, |t| (t.string.clone(), Some(t.kind)));
    let mut field = Field::new(&value, b.wide_width, H, move |s| trigger(n, which, at, |t| t.string = s.trim().to_owned()))
        .max(240)
        .hint(t("notif.trigger.field.hint"));
    if kind == Some(TriggerType::Regex) {
        field = field.check(regex_check());
    }
    rows.push(Row::new(vec![Widget::field(b.wide_x, b.wide_width, field)]));
    for (group, keys) in GROUPS {
        rows.push(text_row(&b, tr(format!("key.chatnotify.group.{group}")), None));
        let w = (width - 1) / 2;
        for pair in keys.chunks(2) {
            let mut widgets = Vec::new();
            for (k, key) in pair.iter().enumerate() {
                let pick = act(move |ui, _| {
                    trigger(n, which, at, |t| t.string = (*key).to_owned());
                    ui.screen().scroll = 0.0;
                });
                let left = if k == 0 { x } else { x + width - w };
                widgets.push(Widget::button(left, w, tr(format!("key.chatnotify.id.{key}")), pick).tip(lit(*key)));
            }
            rows.push(Row::new(widgets));
        }
    }
    let _ = HANGING;
    rows
}
