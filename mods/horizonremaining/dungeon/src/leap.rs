//! The menu one leaps to the others with. After NoammAddons' LeapMenu.

use crate::cfg::{Cat, Feature, choice, feature, head, is, key, keyed, line, num, on, pick, slide, toggle, words};
use crate::gui::scale;
use crate::pen::{Pen, WHITE, mix, rgba};
use crate::run::{Class, Mate};
use crate::text::plain;
use crate::world::{What, World, far, within};
use mod_api::{ClientHost, MenuClick, MouseButton};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

const MAP: usize = 1;
const WHEEL: usize = 2;
pub const FEATURES: &[Feature] = &[feature(
    Cat::Dungeon,
    "leapmenu",
    "Leap Menu",
    ["A menu of its own to leap with, and a message to the party.", "Un menu à part pour se téléporter, et un message à l'équipe."],
    &[
        head("Custom Menu"),
        toggle("leapmenu.menu", "Leap Menu", true),
        pick("leapmenu.look", "Render Mode", 0, &["Default", "Map", "Wheel"]).on("leapmenu.menu").tip(
            "Default: the usual grid of two by two. Map: click a head on the dungeon map. Wheel: all five, yourself included, so the order stays whatever your class.",
            "Default : la grille habituelle de deux par deux. Map : cliquez une tête sur la carte du donjon. Wheel : les cinq, vous compris, pour que l'ordre reste le même quelle que soit votre classe.",
        ),
        pick("leapmenu.order", "Leap Order", 0, &["A-Z Class", "A-Z Name", "Odin Sorting", "Custom sorting", "No Sorting"]),
        line("leapmenu.custom", "Custom Order", "").among("leapmenu.order", &[3]).tip("Names or classes, the first one first, with spaces between.", "Des pseudos ou des classes, dans l'ordre, séparés par des espaces."),
        toggle("leapmenu.left", "Left Click Only", false).tip("Only the left button of the mouse leaps.", "Seul le bouton gauche de la souris téléporte."),
        head("Default"),
        slide("leapmenu.scale", "Menu Scale", 50.0, 30.0, 100.0, 1.0, "%").on("leapmenu.menu"),
        toggle("leapmenu.opener", "Show Last Door Opener", true).on("leapmenu.menu"),
        toggle("leapmenu.dead", "Tint Dead Players", true).on("leapmenu.menu"),
        toggle("leapmenu.core", "Highlight Players in core", true).on("leapmenu.menu").tip("Shows in green who is inside the core, at the last section of floor 7.", "Montre en vert ceux qui sont dans le cœur, à la dernière section de l'étage 7."),
        head("Map"),
        slide("leapmenu.map", "Map Leap Scale", 1.5, 0.5, 3.0, 0.1, "").among("leapmenu.look", &[MAP]),
        toggle("leapmenu.blood", "After Blood Only", false).among("leapmenu.look", &[MAP]).tip("The default menu until the blood room opens, then the map.", "Le menu normal jusqu'à l'ouverture de la salle du sang, puis la carte."),
        head("Leap Keybinds"),
        toggle("leapmenu.keys", "Leap Keybinds", false).on("leapmenu.menu"),
        pick("leapmenu.keymode", "Mode", 0, &["Corners", "Class"]).on("leapmenu.keys"),
        key("leapmenu.key1", "Slot 1", "key.keyboard.1").on("leapmenu.keys"),
        key("leapmenu.key2", "Slot 2", "key.keyboard.2").on("leapmenu.keys"),
        key("leapmenu.key3", "Slot 3", "key.keyboard.3").on("leapmenu.keys"),
        key("leapmenu.key4", "Slot 4", "key.keyboard.4").on("leapmenu.keys"),
        key("leapmenu.archer", "Archer", "").on("leapmenu.keys"),
        key("leapmenu.berserk", "Berserk", "").on("leapmenu.keys"),
        key("leapmenu.healer", "Healer", "").on("leapmenu.keys"),
        key("leapmenu.mage", "Mage", "").on("leapmenu.keys"),
        key("leapmenu.tank", "Tank", "").on("leapmenu.keys"),
        head("Extras"),
        toggle("leapmenu.tell", "Announce Leap", false),
        line("leapmenu.words", "Leap Message", "Leaping to {name}").on("leapmenu.tell").tip("{name} is the name of the player.", "{name} est le pseudo du joueur."),
        toggle("leapmenu.hide", "Hide Players", true).tip("Hides the players on you for a moment after a leap.", "Cache un moment les joueurs sur vous après une téléportation."),
        slide("leapmenu.time", "Hide Time", 3.5, 0.5, 5.0, 0.1, "s").on("leapmenu.hide"),
    ],
)];

#[derive(Default)]
pub struct Leap {
    /// The slot of each head of the menu, by the player's name.
    heads: HashMap<String, usize>,
    /// Something of the menu is to be read.
    due: bool,
    owed: Option<usize>,
    hide: u64,
}
static WAITS: AtomicBool = AtomicBool::new(false);

pub fn covers(w: &World) -> bool {
    w.dungeon && !w.menu.is_empty() && on("leapmenu") && is("leapmenu.menu") && {
        let title = w.menu.to_lowercase();
        title.contains("spirit leap") || title.contains("teleport to player")
    }
}
/// Before each frame: the click goes, and the heads are read.
pub fn frame(host: &mut dyn ClientHost) {
    if !WAITS.load(Relaxed) {
        return;
    }
    let Some(mut w) = crate::world::free() else { return };
    WAITS.store(false, Relaxed);
    let covered = covers(&w);
    let Some(menu) = host.screen_menu() else { return };
    let leap = &mut w.all.leap;
    if covered && std::mem::take(&mut leap.due) {
        leap.heads.clear();
        for n in 0..menu.slot_count(host).unwrap_or(0).saturating_sub(36) {
            if let Some(stack) = menu.slot(host, n).flatten() && crate::item::plain_id(host, &stack) == "player_head" {
                let name = plain(&crate::item::name(host, &stack));
                let name = name.rsplit("] ").next().unwrap_or_default().split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).find(|p| !p.is_empty());
                leap.heads.extend(name.map(|name| (name.to_owned(), n)));
            }
        }
    }
    let owed = leap.owed.take().filter(|_| covered);
    drop(w);
    if let Some(slot) = owed {
        menu.click(host, &[MenuClick::Pickup { slot: Some(slot), button: MouseButton::Left }]);
    }
}
pub fn read(w: &mut World, _: &dyn ClientHost, name: &str, _: &[u8]) {
    if name == "open_screen" {
        w.all.leap.heads.clear();
    }
    if name.starts_with("container_set_") && covers(w) {
        w.all.leap.due = true;
        WAITS.store(true, Relaxed);
    }
}
pub fn hear(w: &mut World, _: &dyn ClientHost, what: &What) {
    match what {
        What::Tick if w.now < w.all.leap.hide => {
            let names: Vec<&str> = w.run.others().map(|m| m.name.as_str()).collect();
            let near = w.near.iter().filter(|n| n.kind == "player" && far(n.at, w.feet) <= 2.0 && names.contains(&plain(&n.name).as_str()));
            let ids: Vec<u32> = near.map(|n| n.id).collect();
            w.hidden.extend(ids);
        }
        What::Said(_, said) if on("leapmenu") => {
            let Some(name) = said.strip_prefix("You have teleported to ").and_then(|s| s.strip_suffix('!')) else { return };
            let line = words("leapmenu.words").replace("{name}", name);
            if is("leapmenu.tell") && !line.trim().is_empty() {
                w.out.party(&line);
            }
            if is("leapmenu.hide") {
                w.all.leap.hide = w.now + (num("leapmenu.time") * 1000.0) as u64;
            }
        }
        _ => {}
    }
}

/// The four corners, in the order chosen.
fn sorted<'a>(team: Vec<&'a Mate>, own: Class) -> Vec<Option<&'a Mate>> {
    let mut team = team;
    match choice("leapmenu.order") {
        0 => team.sort_by(|a, b| (a.class, &a.name).cmp(&(b.class, &b.name))),
        1 => team.sort_by(|a, b| a.name.cmp(&b.name)),
        2 => return corners(team, own),
        3 => {
            let order = words("leapmenu.custom").to_lowercase();
            let order: Vec<&str> = order.split_whitespace().collect();
            let place = |m: &Mate| order.iter().position(|o| *o == m.name.to_lowercase() || *o == m.class.name().to_lowercase()).unwrap_or(usize::MAX);
            team.sort_by(|a, b| (place(a), a.name.to_lowercase()).cmp(&(place(b), b.name.to_lowercase())));
        }
        _ => {}
    }
    team.into_iter().map(Some).collect()
}
/// Each class in the corner Odin gives it, seen from one's own.
fn corners(team: Vec<&Mate>, own: Class) -> Vec<Option<&Mate>> {
    use Class::{Archer, Berserk, Healer, Mage, Tank};
    let order = match own {
        Archer => [Mage, Berserk, Healer, Tank],
        Mage => [Archer, Berserk, Healer, Tank],
        Berserk => [Archer, Mage, Healer, Tank],
        Healer => [Archer, Berserk, Mage, Tank],
        Tank => [Archer, Berserk, Healer, Mage],
        Class::Empty => return team.into_iter().map(Some).collect(),
    };
    let (mut out, mut left) = (vec![None; 4], std::collections::VecDeque::new());
    for mate in team {
        match order.iter().position(|c| *c == mate.class) {
            Some(n) if out[n].is_none() => out[n] = Some(mate),
            _ => left.push_back(mate),
        }
    }
    for place in &mut out {
        if place.is_none() {
            *place = left.pop_front();
        }
    }
    out.extend(left.into_iter().map(Some));
    out
}
fn players(w: &World) -> [Option<&Mate>; 4] {
    let all = sorted(w.run.others().collect(), w.run.class());
    std::array::from_fn(|n| all.get(n).copied().flatten().filter(|m| w.all.leap.heads.contains_key(&m.name)))
}
/// The five places of the wheel, oneself among them.
fn wheel(w: &World) -> [Option<&Mate>; 5] {
    let mut team: Vec<&Mate> = w.run.team.iter().collect();
    if !matches!(choice("leapmenu.order"), 0 | 2) {
        let all = sorted(team, w.run.class());
        return std::array::from_fn(|n| all.get(n).copied().flatten());
    }
    team.sort_by(|a, b| a.name.cmp(&b.name));
    let (mut out, mut left) = ([None; 5], Vec::new());
    for mate in team {
        match out.get_mut(mate.class as usize) {
            Some(place @ None) => *place = Some(mate),
            _ => left.push(mate),
        }
    }
    for mate in left {
        if let Some(place) = out.iter_mut().find(|p| p.is_none()) {
            *place = Some(mate);
        }
    }
    out
}

fn by_map(w: &World) -> bool {
    choice("leapmenu.look") == MAP && on("map") && is("map.shown") && !w.boss && (!is("leapmenu.blood") || w.run.blood.is_some())
}
fn tint(w: &World, mate: &Mate, hovered: bool) -> u32 {
    let box_ = rgba(33, 33, 33, 190);
    if is("leapmenu.opener") && w.run.opener.as_ref() == Some(&mate.name) {
        return if hovered { rgba(255, 255, 255, 190) } else { rgba(135, 135, 135, 190) };
    }
    if is("leapmenu.dead") && mate.dead {
        return mix(box_, rgba(255, 0, 0, 190), if hovered { 0.35 } else { 0.2 });
    }
    if is("leapmenu.core") && w.section >= 4 {
        let at = mate.entity.and_then(|e| w.near.iter().find(|n| n.id == e.id())).map(|n| n.at);
        if at.is_some_and(|at| within(at, [68.0, 106.0, 54.0], [42.0, 155.0, 119.0])) {
            return rgba(0, 120, 0, 190);
        }
    }
    if hovered { rgba(67, 67, 67, 190) } else { box_ }
}
fn user() -> f32 {
    num("leapmenu.scale") as f32 / 50.0
}
fn status(mate: &Mate) -> &'static str {
    if mate.dead { "§cDEAD" } else { mate.class.name() }
}
/// Where the map is drawn on a screen of 960 by 540, and how large.
fn map_place([w, h]: [f32; 2]) -> ([f32; 2], f32) {
    let k = num("leapmenu.map") as f32;
    ([(w - 128.0 * k) / 2.0, (h - 136.0 * k) / 2.0], k)
}
/// Who is under the pointer, on a screen this large.
fn hovered<'a>(w: &'a World, mouse: [f32; 2], size: [f32; 2], now: u64) -> Option<&'a Mate> {
    let k = scale(size);
    let (mouse, size) = (mouse.map(|n| n / k), size.map(|n| n / k));
    let [x, y] = [mouse[0] - size[0] / 2.0, mouse[1] - size[1] / 2.0];
    if by_map(w) {
        let (at, k) = map_place(size);
        return players(w).into_iter().flatten().filter(|m| !m.dead).filter(|m| {
            m.shown(now).is_some_and(|pin| (0..2).all(|n| (at[n] + pin.at[n] * k - mouse[n]).abs() <= 7.0 * k))
        }).last();
    }
    if choice("leapmenu.look") == WHEEL {
        if x.hypot(y) <= 5.0 * user() {
            return None;
        }
        let step = std::f32::consts::TAU / 5.0;
        let n = ((y.atan2(x) + std::f32::consts::FRAC_PI_2 + step / 2.0) / step).floor() as i32;
        let mate = wheel(w)[n.rem_euclid(5) as usize]?;
        return players(w).into_iter().flatten().find(|m| m.name == mate.name);
    }
    (x != 0.0 && y != 0.0).then(|| players(w)[usize::from(x > 0.0) + 2 * usize::from(y > 0.0)]).flatten()
}

pub fn draw(pen: &mut Pen, w: &World) -> bool {
    if !covers(w) {
        return false;
    }
    let size = pen.size();
    let over = hovered(w, pen.mouse, size, pen.now).map(|m| m.name.clone());
    let all = players(w);
    pen.moved([0.0; 2], scale(size), |pen| {
        let [sw, sh] = pen.size();
        if all.iter().all(Option::is_none) {
            return pen.middle("§4§lNo players found", [sw / 2.0, sh / 2.0 - 18.0], WHITE, 4.0);
        }
        let is_over = |mate: &Mate| over.as_deref() == Some(mate.name.as_str());
        if by_map(w) {
            pen.rect([0.0, 0.0, sw, sh], rgba(0, 0, 0, 170));
            let (at, k) = map_place([sw, sh]);
            pen.moved(at, k, |pen| crate::mapdraw::draw(pen, w, false));
            if let Some(pin) = all.iter().flatten().find(|m| is_over(m)).and_then(|m| m.shown(pen.now)) {
                pen.border([at[0] + (pin.at[0] - 7.0) * k, at[1] + (pin.at[1] - 7.0) * k, 14.0 * k, 14.0 * k], WHITE, 2.0);
            }
            return;
        }
        let user = user();
        if choice("leapmenu.look") == WHEEL {
            pen.rect([0.0, 0.0, sw, sh], rgba(0, 0, 0, 150));
            return pen.moved([sw / 2.0, sh / 2.0], user, |pen| draw_wheel(pen, w, &all, over.as_deref()));
        }
        let (wide, tall, apart) = (166.4, 64.0, 40.0);
        pen.moved([sw / 2.0, sh / 2.0], user, |pen| {
            for (n, mate) in all.iter().enumerate() {
                let Some(mate) = mate else { continue };
                let x = if n % 2 == 0 { -wide - apart / 2.0 } else { apart / 2.0 };
                let y = if n < 2 { -tall - apart / 2.0 } else { apart / 2.0 };
                pen.rect([x, y, wide, tall], tint(w, mate, is_over(mate)));
                head_of(pen, mate, [x + 35.0, y + tall / 2.0], 50.0);
                let argb = mate.class.argb();
                pen.text(&mate.name, [x + 65.0, y + tall / 2.0 - 7.0], argb);
                pen.text(status(mate), [x + 65.0, y + tall / 2.0 + 3.0], argb);
            }
        });
    });
    true
}
fn head_of(pen: &mut Pen, mate: &Mate, [x, y]: [f32; 2], size: f32) {
    pen.face(mate.uuid.unwrap_or(0), [x, y], size, 0.0, 0);
    pen.border([x - size / 2.0, y - size / 2.0, size, size], mate.class.argb(), 1.0);
}
fn draw_wheel(pen: &mut Pen, w: &World, all: &[Option<&Mate>; 4], over: Option<&str>) {
    const OUTER: f32 = 130.0;
    const INNER: f32 = OUTER * 0.45;
    const PARTS: usize = 12;
    let step = std::f32::consts::TAU / 5.0;
    let at = |angle: f32, far: f32| [angle.cos() * far, angle.sin() * far];
    let first = -std::f32::consts::FRAC_PI_2;
    let known = |mate: &Mate| mate.own || all.iter().flatten().any(|m| m.name == mate.name);
    for (n, mate) in wheel(w).into_iter().enumerate() {
        let Some(mate) = mate.filter(|m| known(m)) else { continue };
        let hovered = over == Some(mate.name.as_str());
        let argb = tint(w, mate, hovered);
        let from = first + (n as f32 - 0.5) * step;
        for part in 0..PARTS {
            let (a, b) = (from + step * part as f32 / PARTS as f32, from + step * (part + 1) as f32 / PARTS as f32);
            pen.quad([at(a, OUTER), at(a, INNER), at(b, INNER), at(b, OUTER)], argb);
        }
        let [x, y] = at(first + n as f32 * step, f32::midpoint(INNER, OUTER));
        head_of(pen, mate, [x, y - 5.0], 32.0);
        pen.middle(if mate.own { "§7You" } else { &mate.name }, [x, y + 14.0], mate.class.argb(), 0.75);
        if hovered {
            pen.middle(&mate.name, [0.0, -9.0], mate.class.argb(), 1.0);
            pen.middle(status(mate), [0.0, 2.0], mate.class.argb(), 0.8);
        }
    }
    for n in 0..5 {
        let angle = first + (n as f32 - 0.5) * step;
        pen.line(at(angle, INNER - 1.0), at(angle, OUTER + 1.0), rgba(255, 255, 255, 40), 2.0);
    }
}

/// Who a key or a button of the mouse stands for.
fn bound(w: &World, name: &str) -> Option<String> {
    if !is("leapmenu.keys") {
        return None;
    }
    let all = players(w);
    if choice("leapmenu.keymode") == 1 {
        let ids = ["leapmenu.archer", "leapmenu.berserk", "leapmenu.healer", "leapmenu.mage", "leapmenu.tank"];
        let class = Class::ALL[ids.iter().position(|id| keyed(id, name))?];
        return all.iter().flatten().find(|m| m.class == class).map(|m| m.name.clone());
    }
    let n = ["leapmenu.key1", "leapmenu.key2", "leapmenu.key3", "leapmenu.key4"].iter().position(|id| keyed(id, name))?;
    if choice("leapmenu.look") == WHEEL {
        return wheel(w).into_iter().flatten().filter(|m| !m.own).nth(n).filter(|m| w.all.leap.heads.contains_key(&m.name)).map(|m| m.name.clone());
    }
    all[n].map(|m| m.name.clone())
}
fn go(w: &mut World, name: &str) {
    if w.run.mate(name).is_some_and(|m| m.dead) {
        return w.out.tell(format!("&3LeapMenu >> &c{name} is dead!"));
    }
    if let Some(slot) = w.all.leap.heads.get(name) {
        w.all.leap.owed = Some(*slot);
        w.out.sound("minecraft:ui.button.click", 0.25, 1.0);
        WAITS.store(true, Relaxed);
    }
}
/// The player presses button `n` of the mouse.
pub fn press(w: &mut World, now: u64, mouse: [f32; 2], button: i32, size: [f32; 2]) {
    let name = match button {
        0 => "key.mouse.left".into(),
        1 => "key.mouse.right".into(),
        2 => "key.mouse.middle".into(),
        n => format!("key.mouse.{}", n + 1),
    };
    let who = bound(w, &name).or_else(|| (button == 0 || !is("leapmenu.left")).then(|| hovered(w, mouse, size, now).map(|m| m.name.clone())).flatten());
    if let Some(who) = who {
        go(w, &who);
    }
}
/// A key: whether it leaps.
pub fn pressed(w: &mut World, key: &str) -> bool {
    let who = bound(w, key);
    if let Some(who) = &who {
        go(w, who);
    }
    who.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{Fake, alone, drawn, picture};

    fn party() -> World {
        cfg_on();
        let mut w = World::default();
        (w.dungeon, w.menu) = (true, "Spirit Leap".into());
        for (n, (name, class)) in [("Me", Class::Berserk), ("Zed", Class::Archer), ("Amy", Class::Mage), ("Bob", Class::Tank), ("Kim", Class::Healer)].into_iter().enumerate() {
            let mut mate = Mate::default();
            (mate.name, mate.class, mate.own, mate.dead, mate.uuid) = (name.into(), class, n == 0, name == "Bob", Some(n as u128));
            w.run.team.push(mate);
            if n > 0 {
                w.all.leap.heads.insert(name.into(), 10 + n);
            }
        }
        w
    }
    fn cfg_on() {
        let mut c = crate::cfg::change();
        c.put("leapmenu.menu", crate::cfg::Value::Bool(true));
        if !c.feature("leapmenu") {
            c.switch("leapmenu");
        }
    }
    fn names(w: &World) -> Vec<&str> {
        players(w).iter().flatten().map(|m| m.name.as_str()).collect()
    }
    #[test]
    fn the_order_is_the_one_chosen() {
        let _alone = alone();
        let w = party();
        assert_eq!(names(&w), ["Zed", "Kim", "Amy", "Bob"]);
        for (order, all) in [(1, ["Amy", "Bob", "Kim", "Zed"]), (2, ["Zed", "Amy", "Kim", "Bob"]), (3, ["Bob", "Kim", "Amy", "Zed"])] {
            crate::cfg::change().put("leapmenu.order", crate::cfg::Value::Pick(order));
            crate::cfg::change().put("leapmenu.custom", crate::cfg::Value::Text("bob Healer".into()));
            assert_eq!(names(&w), all, "{order}");
        }
    }
    #[test]
    fn a_click_leaps_to_who_is_there() {
        let _alone = alone();
        let mut w = party();
        press(&mut w, 0, [900.0, 30.0], 0, [960.0, 540.0]);
        assert_eq!(w.all.leap.owed.take(), Some(14), "Kim is at the top right");
        press(&mut w, 0, [900.0, 500.0], 0, [960.0, 540.0]);
        assert_eq!(w.all.leap.owed, None, "Bob is dead");
        crate::cfg::change().put("leapmenu.keys", crate::cfg::Value::Bool(false));
        assert!(!pressed(&mut w, "key.keyboard.1"), "no keys once turned off");
        crate::cfg::change().put("leapmenu.keys", crate::cfg::Value::Bool(true));
        assert!(pressed(&mut w, "key.keyboard.1"));
        assert_eq!(w.all.leap.owed, Some(11));
    }
    #[test]
    fn looks() {
        let _alone = alone();
        let w = party();
        for (look, name) in [(0, "leap_grid"), (WHEEL, "leap_wheel")] {
            crate::cfg::change().put("leapmenu.look", crate::cfg::Value::Pick(look));
            let log = drawn([960.0, 540.0], &Fake::default(), |pen| {
                pen.mouse = [560.0, 200.0];
                assert!(draw(pen, &w));
            });
            assert!(log.contains("Amy") && log.contains("DEAD") || look == WHEEL && log.contains("You"), "{log}");
            picture(name, &log);
        }
    }
}
