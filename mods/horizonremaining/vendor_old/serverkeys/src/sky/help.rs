//! The keys overview over the perk screen: every server key with the key it is bound to now and
//! what it does, the perk screen's own keys, and the game's keys the server's mods use. The
//! «Клавіші» button in the top bar opens it; Esc or a click closes it.
//!
//! On a small screen (a high GUI scale) the rows lose their second line, and the hovered row's
//! text shows along the bottom of the panel instead.

use super::{alpha, diamond, rule, text_c};
use crate::{KEYS, MOD_ID, inside, text_w, wrap};
use mod_api::*;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use crate::clock::Instant;

/// The top bar button's message: it opens the overview here, nothing goes to the server.
pub const MESSAGE: &str = "serverkeys:help";

/// (Ukrainian, English, Russian).
type W = (&'static str, &'static str, &'static str);

const LABEL: W = ("Клавіші", "Keys", "Клавиши");
const TITLE: W = ("Клавіші", "Keys", "Клавиши");
const SUBTITLE: W = (
    "Що робить кожна клавіша · дії перків працюють, коли перк вивчено",
    "What each key does · perk actions work once the perk is learnt",
    "Что делает каждая клавиша · действия перков работают, когда перк изучен",
);
const SERVER: W = ("Клавіші сервера", "Server keys", "Клавиши сервера");
const SCREEN: W = ("На екрані перків", "On the perk screen", "На экране перков");
const MODS: W = ("Карта, будівництво, Create", "Map, building, Create", "Карта, стройка, Create");
const GAME: W = ("Клавіші гри", "Game keys", "Клавиши игры");
const FOOTER: W = (
    "Перепризначити: налаштування керування   ·   Esc або клік: назад",
    "Rebind them in the Controls settings   ·   Esc or click: back",
    "Переназначить: настройки управления   ·   Esc или клик: назад",
);
const CLASH: W = ("Ця клавіша стоїть на кількох діях", "This key is bound to several actions", "Эта клавиша стоит на нескольких действиях");
const UNBOUND: W = ("Клавішу не призначено", "No key bound", "Клавиша не назначена");

/// What each of [`KEYS`] does.
const ABOUT: &[(&str, W)] = &[
    ("progression.perks", ("Відкрити дерево перків", "Open the perk tree", "Открыть дерево перков")),
    ("progression.dash_forward", ("Ривок туди, куди дивишся", "Dash where you look", "Рывок туда, куда смотришь")),
    ("progression.dash_up", ("Ривок угору", "Dash upward", "Рывок вверх")),
    ("progression.spirit", ("Вийти з тіла духом або повернутися", "Leave the body as a spirit, or return", "Выйти из тела духом или вернуться")),
    ("progression.lab", ("Зона для тестів редстоуну", "A zone to test redstone in", "Зона для тестов редстоуна")),
    ("progression.anchor", ("Поставити або зняти якір чанків", "Place or remove a chunk anchor", "Поставить или снять якорь чанков")),
    ("progression.horse", ("Твій кінь прибіжить до тебе", "Your horse runs to you", "Твоя лошадь прибежит к тебе")),
    ("progression.bags", ("Сумки твого коня, коли він поруч", "Your horse's bags, when it is near", "Сумки твоей лошади, когда она рядом")),
    ("progression.dig", ("Копання площею: увімк. / вимк.", "Area digging: on / off", "Копание площадью: вкл. / выкл.")),
    ("progression.clearcut", ("Зрубати дерева навколо", "Fell the trees around you", "Срубить деревья вокруг")),
    ("progression.flatten", ("Вирівняти землю навколо", "Level the ground around you", "Выровнять землю вокруг")),
    ("global_storage.open", ("Відкрити спільний склад", "Open the shared storage", "Открыть общий склад")),
];

/// The keys of the server's other mods, as they are bound: (mod, key's id, name, what it does).
const OTHERS: &[(&str, &str, W, W)] = &[
    ("hub_atlas", "map", ("Карта світу", "World map", "Карта мира"), ("Перк «Картограф»", "The perk \"Cartographer\"", "Перк «Картограф»")),
    ("hub_atlas", "minimap", ("Мінікарта", "Minimap", "Миникарта"), ("Показати або сховати", "Show or hide", "Показать или скрыть")),
    ("hub_atlas", "waypoint", ("Нова мітка", "New waypoint", "Новая метка"), ("Там, куди дивишся", "Where you look", "Там, куда смотришь")),
    ("hub_effortless", "menu", ("Режими будування", "Build modes", "Режимы стройки"), ("Тримати; перк «Будівельник»", "Hold; the perk \"Builder\"", "Держать; перк «Строитель»")),
    ("hub_effortless", "undo", ("Скасувати побудову", "Undo a build", "Отменить постройку"), NONE),
    ("horizonmatica", "open_menu", ("Схеми", "Schematics", "Схемы"), ("Перк «Принтер»", "The perk \"Printer\"", "Перк «Принтер»")),
    ("serverkeys", "create_ponder", ("Довідка Create", "Create's Ponder", "Справка Create"), ("Як працюють механізми", "How the machines work", "Как работают механизмы")),
];
/// Create reads this one itself: it can't be bound to another key.
const TOOLBELT: (W, W, W) = (("Alt", "Alt", "Alt"), ("Пояс інструментів", "Toolboxes", "Пояс инструментов"), ("Тримати біля ящика Create", "Hold near Create's toolbox", "Держать у ящика Create"));

const NONE: W = ("", "", "");

/// The perk screen's own keys: (key, what it does, more about it).
const SCREEN_KEYS: &[(W, W, W)] = &[
    (("← →  A D", "← →  A D", "← →  A D"), ("Гортати гілки", "Turn branches", "Листать ветки"), NONE),
    (("Колесо", "Wheel", "Колесо"), ("Гортати гілки", "Turn branches", "Листать ветки"), ("Над зіркою: її радіус", "Over a star: its radius", "Над звездой: её радиус")),
    (("ЛКМ", "LMB", "ЛКМ"), ("Вивчити перк", "Learn a perk", "Изучить перк"), ("Клік по його зірці", "Click its star", "Клик по его звезде")),
];

/// The game's keys (their defaults) the server's mods use.
const GAME_KEYS: &[(W, W, W)] = &[
    (("F", "F", "F"), ("Ривок", "Dash", "Рывок"), ("Зміна рук, коли ривок вивчено", "Swap hands, once a dash is learnt", "Смена рук, когда рывок изучен")),
    (("Shift+F", "Shift+F", "Shift+F"), ("Ривок угору", "Dash up", "Рывок вверх"), ("Якщо вивчено", "If learnt", "Если изучен")),
    (("G", "G", "G"), ("Швидкі дії", "Quick actions", "Быстрые действия"), ("Меню прогресії", "The progression menu", "Меню прогрессии")),
];

static OPEN: AtomicBool = AtomicBool::new(false);
static DRAWN: Mutex<Option<Instant>> = Mutex::new(None);

pub fn shown() -> bool {
    OPEN.load(Ordering::Relaxed)
}

pub fn show() {
    OPEN.store(true, Ordering::Relaxed);
}

pub fn hide() {
    OPEN.store(false, Ordering::Relaxed);
}

/// Called each frame the perk screen is drawn: a gap means the screen was closed in between, and
/// the overview went with it (it opens again closed).
pub fn frame() {
    let mut drawn = DRAWN.lock().unwrap_or_else(|p| p.into_inner());
    if drawn.is_none_or(|t| t.elapsed().as_secs_f32() > 0.5) {
        hide();
    }
    *drawn = Some(Instant::now());
}

/// The player's language, as the shared labels say it (0 Ukrainian, 1 English, 2 Russian).
fn lang() -> u8 {
    match crate::words::t("Ціна") {
        "Price" => 1,
        "Цена" => 2,
        _ => 0,
    }
}

fn w(words: &W) -> &'static str {
    match lang() {
        1 => words.1,
        2 => words.2,
        _ => words.0,
    }
}

/// The top bar button's label.
pub fn label() -> &'static str {
    w(&LABEL)
}

/// `key.keyboard.left.shift` -> `Shift`, `key.keyboard.k` -> `K`, `key.mouse.left` -> `ЛКМ`.
pub fn key_name(key: &str) -> String {
    if let Some(button) = key.strip_prefix("key.mouse.") {
        return match button {
            "left" => w(&("ЛКМ", "LMB", "ЛКМ")).to_owned(),
            "right" => w(&("ПКМ", "RMB", "ПКМ")).to_owned(),
            "middle" => w(&("СКМ", "MMB", "СКМ")).to_owned(),
            n => format!("M{n}"),
        };
    }
    let k = key.strip_prefix("key.keyboard.").unwrap_or(key);
    let named = match k {
        "unknown" | "" => "—",
        "left.shift" | "right.shift" => "Shift",
        "left.control" | "right.control" => "Ctrl",
        "left.alt" | "right.alt" => "Alt",
        "left.win" | "right.win" => "Win",
        "space" => "Space",
        "tab" => "Tab",
        "enter" => "Enter",
        "escape" => "Esc",
        "backspace" => "Bksp",
        "caps.lock" => "Caps",
        "left" => "←",
        "right" => "→",
        "up" => "↑",
        "down" => "↓",
        "grave.accent" => "`",
        "minus" => "-",
        "equal" => "=",
        "left.bracket" => "[",
        "right.bracket" => "]",
        "semicolon" => ";",
        "apostrophe" => "'",
        "comma" => ",",
        "period" => ".",
        "slash" => "/",
        "backslash" => "\\",
        "insert" => "Ins",
        "delete" => "Del",
        "home" => "Home",
        "end" => "End",
        "page.up" => "PgUp",
        "page.down" => "PgDn",
        _ => "",
    };
    if !named.is_empty() {
        return named.to_owned();
    }
    if let Some(n) = k.strip_prefix("keypad.") {
        return match n {
            "add" => "Num +".to_owned(),
            "subtract" => "Num -".to_owned(),
            "multiply" => "Num *".to_owned(),
            "divide" => "Num /".to_owned(),
            "decimal" => "Num .".to_owned(),
            n => format!("Num {}", n.to_uppercase()),
        };
    }
    k.replace('.', " ").to_uppercase()
}

/// One line of the overview.
#[derive(Clone, Debug, PartialEq)]
enum Item {
    Head(&'static str),
    Row {
        key: String,
        name: String,
        about: &'static str,
        /// The key is bound to another server key too.
        clash: bool,
        unbound: bool,
    },
}

/// Every line, with the server keys as `bound` says they are bound now.
fn items(bound: &[String], others: &[Option<String>]) -> Vec<Item> {
    let taken = |key: &str| bound.iter().chain(others.iter().flatten()).filter(|b| b.as_str() == key).count() > 1;
    let mut out = vec![Item::Head(w(&SERVER))];
    for (i, (name, label, _)) in KEYS.iter().enumerate() {
        let key = bound.get(i).map_or("key.keyboard.unknown", String::as_str);
        let unbound = key == "key.keyboard.unknown" || key.is_empty();
        let clash = !unbound && taken(key);
        let about = ABOUT.iter().find(|(n, _)| n == name).map_or("", |(_, a)| w(a));
        out.push(Item::Row { key: key_name(key), name: crate::words::t(label).to_owned(), about, clash, unbound });
    }
    if others.iter().any(Option::is_some) {
        out.push(Item::Head(w(&MODS)));
        for ((_, id, name, about), key) in OTHERS.iter().zip(others) {
            // The mod is not here: no line.
            let Some(key) = key else { continue };
            let unbound = key == "key.keyboard.unknown" || key.is_empty();
            out.push(Item::Row { key: key_name(key), name: w(name).to_owned(), about: w(about), clash: !unbound && taken(key), unbound });
            if *id == crate::PONDER_KEY {
                let (key, name, about) = &TOOLBELT;
                out.push(Item::Row { key: w(key).to_owned(), name: w(name).to_owned(), about: w(about), clash: false, unbound: false });
            }
        }
    }
    for (head, keys) in [(&SCREEN, SCREEN_KEYS), (&GAME, GAME_KEYS)] {
        out.push(Item::Head(w(head)));
        for (key, name, about) in keys {
            out.push(Item::Row { key: w(key).to_owned(), name: w(name).to_owned(), about: w(about), clash: false, unbound: false });
        }
    }
    out
}

const HEAD_H: f32 = 16.0;
const ROW_H: f32 = 13.0;
/// A row's name line when its text follows under it.
const FULL_ROW_H: f32 = 11.0;
const LINE_H: f32 = 10.0;
/// The panel's title part and footer.
const TOP_H: f32 = 44.0;
const FOOT_H: f32 = 20.0;
const PAD: f32 = 14.0;
const GUTTER: f32 = 18.0;

/// Where the overview's parts are on a screen `rect`.
struct Layout {
    panel: [f32; 4],
    cols: usize,
    col_w: f32,
    /// The keycaps' column.
    cap_w: f32,
    /// Rows show their text under the name (else the hovered row's along the bottom).
    full: bool,
    /// (item, column, y from the body's top, height).
    placed: Vec<(usize, usize, f32, f32)>,
}

/// The text of a row under its name, wrapped into the room beside the keycap.
fn about_lines(about: &str, room: f32) -> Vec<String> {
    if about.is_empty() {
        return Vec::new();
    }
    let mut lines = wrap(about, ((room / 6.0) as usize).max(10));
    lines.truncate(2);
    lines
}

fn layout(rect: [f32; 4], items: &[Item]) -> Layout {
    let [x0, y0, w, h] = rect;
    let pw = (w - 24.0).clamp(120.0, 620.0);
    // Two columns even on the smallest GUI (320 wide): a name that does not fit is cut short.
    let cols = if pw >= 260.0 { 2 } else { 1 };
    let col_w = (pw - 2.0 * PAD - GUTTER * (cols - 1) as f32) / cols as f32;
    let cap_w = items
        .iter()
        .filter_map(|i| match i {
            Item::Row { key, .. } => Some(text_w(key) + 8.0),
            Item::Head(_) => None,
        })
        .fold(16.0f32, f32::max)
        .min(56.0);
    let room = col_w - cap_w - 8.0;
    // `together`: a section stays in one column (a new column starts only at a heading).
    let flow = |full: bool, together: bool| {
        let heights: Vec<f32> = items
            .iter()
            .map(|i| match i {
                Item::Head(_) if full => HEAD_H,
                Item::Head(_) => HEAD_H - 2.0,
                Item::Row { about, .. } if full => (FULL_ROW_H + LINE_H * about_lines(about, room).len() as f32).max(ROW_H),
                Item::Row { .. } => ROW_H - 1.0,
            })
            .collect();
        let total: f32 = heights.iter().sum();
        let mut target = total / cols as f32;
        if together {
            // No column can be shorter than the longest section.
            let mut section = 0.0f32;
            for (k, &ih) in heights.iter().enumerate() {
                if matches!(items[k], Item::Head(_)) {
                    section = 0.0;
                }
                section += ih;
                target = target.max(section);
            }
        }
        let (mut col, mut y, mut tallest) = (0usize, 0.0f32, 0.0f32);
        let mut placed = Vec::new();
        for (k, &ih) in heights.iter().enumerate() {
            let head = matches!(items[k], Item::Head(_));
            let need = if together && head {
                // The whole section.
                heights[k..].iter().zip(&items[k..]).enumerate().take_while(|(n, (_, i))| *n == 0 || !matches!(i, Item::Head(_))).map(|(_, (h, _))| *h).sum()
            } else if head {
                // A heading takes its first row with it.
                ih + heights.get(k + 1).copied().unwrap_or(0.0)
            } else {
                ih
            };
            if col + 1 < cols && y > 0.0 && (head || !together) && y + need > target + 4.0 {
                col += 1;
                y = 0.0;
            }
            placed.push((k, col, y, ih));
            y += ih;
            tallest = tallest.max(y);
        }
        (placed, tallest)
    };
    let room_h = h - 8.0 - TOP_H - FOOT_H;
    // The roomiest way that fits: whole sections with their second lines, then split sections,
    // then the compact rows.
    let tries = [(true, true), (true, false), (false, true), (false, false)];
    let (mut full, mut placed, mut body) = (false, Vec::new(), 0.0);
    for (k, (f, together)) in tries.iter().enumerate() {
        (placed, body) = flow(*f, *together);
        full = *f;
        let foot = if full { 0.0 } else { LINE_H + 2.0 };
        if body + foot <= room_h || k + 1 == tries.len() {
            break;
        }
    }
    // The compact panel keeps a line along the bottom for the hovered row's text.
    let foot = if full { FOOT_H } else { FOOT_H + LINE_H + 2.0 };
    // Still too tall (a high GUI scale): the rows move closer together.
    let squeeze = ((h - 8.0 - TOP_H - foot) / body).min(1.0);
    for p in &mut placed {
        p.2 *= squeeze;
        p.3 *= squeeze;
    }
    let ph = TOP_H + body * squeeze + foot;
    let panel = [x0 + (w - pw) / 2.0, y0 + ((h - ph) / 2.0).max(4.0), pw, ph];
    Layout { panel, cols, col_w, cap_w, full, placed }
}

/// `s` cut to `room` pixels, with an ellipsis where it was cut.
fn fit(s: &str, room: f32) -> String {
    if text_w(s) <= room {
        return s.to_owned();
    }
    let keep = ((room / 6.0) as usize).saturating_sub(1);
    let mut out: String = s.chars().take(keep).collect();
    out.push('…');
    out
}

/// A keycap: a dark key with a lighter rim, its label in the middle.
fn keycap(host: &dyn ClientHost, batch: &mut dyn DrawContext, x: f32, y: f32, label: &str, rim: u32, text: u32) {
    let kw = (text_w(label) + 8.0).max(16.0);
    batch.fill([x, y - 2.0, kw, 12.0], rim);
    batch.fill([x + 1.0, y - 1.0, kw - 2.0, 10.0], 0xFF12_1722);
    batch.fill([x + 1.0, y - 1.0, kw - 2.0, 1.0], 0xFF2A_3346);
    batch.text(label, [(x + (kw - text_w(label)) / 2.0).round(), y.round()], crate::opaque(text), true);
}

/// The overview over the perk screen `rect`.
pub fn draw(host: &dyn ClientHost, batch: &mut dyn DrawContext, rect: [f32; 4], mouse: [f32; 2]) {
    let bound: Vec<String> = KEYS.iter().map(|(n, _, d)| host.mod_key(MOD_ID, &crate::key_id(n)).map_or_else(|| (*d).to_owned(), |(k, _)| k)).collect();
    let others: Vec<Option<String>> = OTHERS.iter().map(|(m, id, ..)| host.mod_key(m, id).map(|(k, _)| k)).collect();
    let items = items(&bound, &others);
    let lay = layout(rect, &items);
    let [px, py, pw, ph] = lay.panel;
    let cx = px + pw / 2.0;
    // The sky dims behind the panel.
    batch.fill(rect, 0xA802_0308);
    // The panel: a faint rim, a dark body that is a little lighter at the top.
    batch.fill([px - 1.0, py - 1.0, pw + 2.0, ph + 2.0], 0x60C8_D0DC);
    batch.fill([px, py, pw, ph], 0xF406_080E);
    for k in 0..10 {
        let f = k as f32 / 10.0;
        batch.fill([px, py + 4.0 * k as f32, pw, 4.0], alpha(0xFF1E_2840, 0.45 * (1.0 - f)));
    }
    diamond(host, batch, [px, py], 3.0, 0xFFC8_D0DC);
    diamond(host, batch, [px + pw, py], 3.0, 0xFFC8_D0DC);
    diamond(host, batch, [px, py + ph], 3.0, 0xFFC8_D0DC);
    diamond(host, batch, [px + pw, py + ph], 3.0, 0xFFC8_D0DC);
    text_c(host, batch, &w(&TITLE).to_uppercase(), cx, py + 9.0, 0xFFFF_FF);
    rule(host, batch, cx, py + 21.0, pw * 0.3, 0xFFC8_D0DC);
    let sub = w(&SUBTITLE);
    if text_w(sub) <= pw - 2.0 * PAD {
        text_c(host, batch, sub, cx, py + 28.0, 0x8C96_A8);
    }
    let body_y = py + TOP_H;
    let mut hovered: Option<&'static str> = None;
    for &(k, col, y, ih) in &lay.placed {
        let x = px + PAD + col as f32 * (lay.col_w + GUTTER);
        let y = body_y + y;
        match &items[k] {
            Item::Head(text) => {
                batch.text(&text.to_uppercase(), [x.round(), (y + 3.0).round()], crate::opaque(0xE8C8_7A), true);
                for s in 0..8 {
                    let a = 1.0 - s as f32 / 8.0;
                    let seg = lay.col_w / 8.0;
                    batch.fill([x + seg * s as f32, y + 12.0, seg, 1.0], alpha(0xFFC8_A860, 0.5 * a));
                }
            }
            Item::Row { key, name, about, clash, unbound } => {
                let row = [x - 3.0, y - 1.0, lay.col_w + 6.0, ih];
                let over = inside(row, mouse);
                if over {
                    batch.fill(row, 0x1CFF_FFFF);
                    hovered = Some(if *clash {
                        w(&CLASH)
                    } else if *unbound {
                        w(&UNBOUND)
                    } else {
                        about
                    });
                }
                let (rim, text) = if *clash {
                    (0xFFE0_8C80, 0xFFB4_AA)
                } else if *unbound {
                    (0xFF3A_4252, 0x5A64_78)
                } else {
                    (0xFF6A_7690, 0xF2F4_F8)
                };
                // The keycaps line up on the right of their column.
                let kw = (text_w(key) + 8.0).max(16.0).min(lay.cap_w);
                let top = y + if lay.full { 1.0 } else { 2.0 };
                keycap(host, batch, x + lay.cap_w - kw, top, key, rim, text);
                let nx = x + lay.cap_w + 8.0;
                let name = &fit(name, lay.col_w - lay.cap_w - 8.0);
                batch.text(name, [nx.round(), top.round()], crate::opaque(if over { 0xFFFF_FF } else { 0xDCE4_F0 }), true);
                if lay.full {
                    for (l, line) in about_lines(about, lay.col_w - lay.cap_w - 8.0).iter().enumerate() {
                        batch.text(line, [nx.round(), (top + LINE_H * (l + 1) as f32).round()], crate::opaque(0x8C96_A8), true);
                    }
                }
            }
        }
    }
    let _ = lay.cols;
    // The footer: the hovered row's text (on a small screen), how to rebind and how to close.
    let foot_y = py + ph - 13.0;
    if !lay.full
        && let Some(text) = hovered.filter(|t| !t.is_empty())
    {
        text_c(host, batch, text, cx, foot_y - LINE_H - 2.0, 0xC4CA_D4);
    }
    let foot = w(&FOOTER);
    let foot = if text_w(foot) <= pw - 2.0 * PAD { foot } else { foot.rsplit("   ·   ").next().unwrap_or(foot) };
    text_c(host, batch, foot, cx, foot_y, 0x5A64_78);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bound() -> Vec<String> {
        KEYS.iter().map(|(_, _, d)| (*d).to_owned()).collect()
    }

    #[test]
    fn key_names() {
        assert_eq!(key_name("key.keyboard.k"), "K");
        assert_eq!(key_name("key.keyboard.left.shift"), "Shift");
        assert_eq!(key_name("key.keyboard.f5"), "F5");
        assert_eq!(key_name("key.keyboard.keypad.1"), "Num 1");
        assert_eq!(key_name("key.keyboard.unknown"), "—");
        assert_eq!(key_name("key.mouse.4"), "M4");
    }

    #[test]
    fn every_key_is_described() {
        for (name, _, _) in KEYS {
            assert!(ABOUT.iter().any(|(n, _)| n == name), "{name} has no text in the overview");
        }
    }

    #[test]
    fn clashes_and_unbound() {
        let mut b = bound();
        b[1] = b[0].clone();
        b[2] = "key.keyboard.unknown".to_owned();
        let rows: Vec<(bool, bool)> = items(&b, &[])
            .into_iter()
            .filter_map(|i| match i {
                Item::Row { clash, unbound, .. } => Some((clash, unbound)),
                Item::Head(_) => None,
            })
            .collect();
        assert_eq!(&rows[..4], &[(true, false), (true, false), (false, true), (false, false)]);
    }

    #[test]
    fn fits_on_small_and_large_screens() {
        let others: Vec<Option<String>> = (0..OTHERS.len()).map(|i| Some(format!("key.keyboard.f{i}"))).collect();
        let items = items(&bound(), &others);
        // The smallest GUI (320 × 240), 720p and 1080p at scales 3 and 4, and bigger.
        for rect in [[0.0, 0.0, 320.0, 240.0], [0.0, 0.0, 427.0, 240.0], [0.0, 0.0, 480.0, 270.0], [0.0, 0.0, 640.0, 360.0], [0.0, 0.0, 960.0, 540.0]] {
            let lay = layout(rect, &items);
            let [px, py, pw, ph] = lay.panel;
            assert!(px >= rect[0] && px + pw <= rect[0] + rect[2], "{rect:?}: {:?}", lay.panel);
            assert!(py >= rect[1] && py + ph <= rect[1] + rect[3] + 0.5, "{rect:?}: {:?}", lay.panel);
            assert_eq!(lay.placed.len(), items.len());
            assert!(lay.placed.iter().all(|p| p.1 < lay.cols));
            // Every name fits beside its keycap (on the smallest GUI some are cut short).
            for i in items.iter().filter(|_| rect[2] >= 400.0) {
                if let Item::Row { name, .. } = i {
                    assert!(text_w(name) <= lay.col_w - lay.cap_w - 8.0, "{rect:?}: «{name}» is too wide");
                }
            }
        }
        // A big screen has room for the second lines.
        assert!(layout([0.0, 0.0, 960.0, 540.0], &items).full);
        // At 1080p (GUI scale 3) the server keys stay in one column, under their heading; the texts
        // are along the bottom, for the row under the mouse.
        let lay = layout([0.0, 0.0, 640.0, 360.0], &items);
        assert!(lay.placed[..=KEYS.len()].iter().all(|p| p.1 == 0), "{:?}", lay.placed);
    }
}
