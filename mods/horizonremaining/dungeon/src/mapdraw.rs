//! The map of the dungeon, and how the run goes under it. After NoammAddons' MapRenderer.

use crate::cfg::{Cat, Feature, Set, argb, checks, choice, color, feature, head, is, num, on, pick, slide, toggle};
use crate::hud::{Element, element};
use crate::json::Json;
use crate::pen::{HEIGHT, Pen, WHITE, darker, rgba};
use crate::rooms::{self, Door, Grid, Is, Kind, Room, SIDE, Shape, State, Tile};
use crate::run::Class;
use crate::text::{between, plain};
use crate::world::{What, World};
use mod_api::ClientHost;
use std::collections::HashMap;
use std::sync::LazyLock;

const SETS: &[Set] = &[
    head("General"),
    toggle("map.shown", "Map Enabled", true),
    toggle("map.hide_boss", "Hide In Boss", false),
    toggle("map.extra", "Show Extra Info Under Map", true),
    checks("map.assume", "S+ Helper Assumptions", &[("Full Clear", true), ("Crypts", true), ("Mimic", false), ("Prince", false), ("Bats", false)]).on("map.extra").tip(
        "Counts the secrets left for a score of 300 as if these were already done.",
        "Compte les secrets qu'il reste pour un score de 300 comme si ceux-ci étaient déjà faits.",
    ),
    toggle("map.clear", "Player Clear Info", true).tip("At the end of the run, tells the rooms and the deaths of each player.", "À la fin, donne les salles et les morts de chaque joueur."),
    head("Size & Border"),
    slide("map.text", "Map Text Scale", 1.0, 0.4, 1.5, 0.1, ""),
    slide("map.check", "Map Checkmark Scale", 1.0, 0.3, 1.5, 0.1, ""),
    slide("map.door", "Door Width", 6.0, 6.0, 10.0, 1.0, ""),
    color("map.back", "Map Background Color", rgba(255, 255, 255, 50), true),
    color("map.border", "Map Border Color", WHITE, true),
    slide("map.thick", "Border Thickness", 1.0, 1.0, 5.0, 1.0, ""),
    head("Rooms"),
    pick("map.style", "Checkmark Style", 0, &["Checkmarks", "Secrets", "Room Name", "Room Name + Secrets", "Secrets + Puzzle Name"]),
    toggle("map.centre", "Center Checkmark/Text", true),
    toggle("map.hide_blood", "Hide text/checkmark of Blood room", false),
    toggle("map.hide_question", "Hide Unknown Room Checkmark", false),
    toggle("map.limit", "Limit Room Name Size", true).among("map.style", &[2, 3, 4]),
    toggle("map.predict", "Predict Unopened 1x1s", true),
    head("Players"),
    pick("map.names", "Show Player Names", 2, &["Off", "Holding Leap", "Always"]),
    slide("map.heads", "Player Heads Scale", 1.0, 0.3, 1.5, 0.1, ""),
    toggle("map.animate", "Animate Player Heads", true),
    slide("map.names_size", "Player Name Scale", 0.5, 0.3, 1.5, 0.1, ""),
    color("map.edge", "Head Border", rgba(0, 0, 0, 255), true),
    toggle("map.edge_class", "Head Border Class Base", true),
    toggle("map.name_class", "Player Names Class Base", true),
    toggle("map.marker", "Vanilla Head Marker", false),
    color("map.marker_color", "Vanilla Head Marker", rgba(0, 255, 0, 255), true),
    head("Room Colors"),
    color("map.unopened", "Unopened Room", rgba(65, 65, 65, 255), true),
    color("map.blood", "Blood Room", rgba(255, 0, 0, 255), true),
    color("map.fairy", "Fairy Room", rgba(242, 127, 165, 255), true),
    color("map.rare", "Rare Room", rgba(178, 178, 178, 255), true),
    color("map.champion", "Miniboss Room", rgba(229, 229, 51, 255), true),
    color("map.puzzle", "Puzzle Room", rgba(178, 76, 216, 255), true),
    color("map.trap", "Trap Room", rgba(216, 127, 51, 255), true),
    color("map.normal", "Normal Room", rgba(114, 67, 27, 255), true),
    color("map.entrance", "Entrance Room", rgba(0, 124, 0, 255), true),
    head("Door Colors"),
    color("map.door_unopened", "Unopened Door", rgba(65, 65, 65, 255), true),
    color("map.door_blood", "Blood Door", rgba(255, 0, 0, 255), true),
    color("map.door_wither", "Wither Door", rgba(16, 16, 16, 255), true),
    color("map.door_normal", "Normal Door", rgba(114, 67, 27, 255), true),
    color("map.door_open", "Opened Wither Door", rgba(114, 67, 27, 255), true),
    color("map.door_entrance", "Entrance Door", rgba(0, 124, 0, 255), true),
];
pub const FEATURES: &[Feature] = &[feature(
    Cat::Dungeon,
    "map",
    "Dungeon Map",
    ["The map of the dungeon: its rooms, their secrets, the doors and the party.", "La carte du donjon : ses salles, leurs secrets, les portes et l'équipe."],
    SETS,
)];
pub const HUDS: &[Element] = &[element("map", "Dungeon Map", [10.0, 10.0], || on("map") && is("map.shown"), show)];

fn room_argb(kind: Kind, state: State) -> u32 {
    argb(match kind {
        _ if state == State::Unopened => "map.unopened",
        Kind::Blood => "map.blood",
        Kind::Fairy => "map.fairy",
        Kind::Rare => "map.rare",
        Kind::Champion => "map.champion",
        Kind::Puzzle => "map.puzzle",
        Kind::Trap => "map.trap",
        Kind::Normal => "map.normal",
        Kind::Entrance => "map.entrance",
    })
}
fn door_argb(grid: &Grid, at: usize, door: Door, opened: bool, state: State) -> u32 {
    let beside: Vec<_> = grid.rooms_beside(at).collect();
    let fairy = beside.iter().any(|r| r.1 == Kind::Fairy) && (grid.fairy_door(at, true) || grid.fairy_door(at, false));
    match door {
        _ if state == State::Unopened => argb("map.door_unopened"),
        Door::Blood => argb("map.door_blood"),
        Door::Entrance => argb("map.door_entrance"),
        Door::Wither => argb(if opened { "map.door_open" } else { "map.door_wither" }),
        Door::Normal if fairy => argb(if opened { "map.door_open" } else { "map.door_wither" }),
        Door::Normal => {
            let coloured: Vec<_> = beside.iter().filter(|r| r.1 != Kind::Normal).collect();
            let own = if coloured.len() == 2 { coloured.iter().find(|r| r.1 != Kind::Fairy) } else { coloured.first() };
            own.map_or_else(|| argb("map.door_normal"), |(tile, kind, _)| room_argb(*kind, tile.state))
        }
    }
}

/// A player on the map.
struct Head<'a> {
    name: &'a str,
    class: Class,
    uuid: Option<u128>,
    at: [f32; 2],
    yaw: f32,
    own: bool,
}
struct Sheet<'a> {
    grid: &'a Grid,
    room: f32,
    gap: f32,
    guess: &'a dyn Fn(usize) -> Option<Vec<Kind>>,
    /// The preview shows doors whatever they lead to.
    sample: bool,
}
impl Sheet<'_> {
    fn corner(&self, at: usize) -> [f32; 2] {
        [at % SIDE, at / SIDE].map(|n| (n / 2) as f32 * (self.room + self.gap))
    }
    fn guessed(&self, at: usize, tile: Tile) -> Option<Vec<Kind>> {
        (tile.state == State::Unopened && matches!(tile.is, Is::Room { .. }) && is("map.predict")).then(|| (self.guess)(at))?
    }
    fn rooms(&self, pen: &mut Pen) {
        let (size, gap) = (self.room, self.gap);
        for at in 0..SIDE * SIDE {
            let Some(tile) = self.grid.tile(at).filter(|t| t.state != State::Undiscovered) else { continue };
            let [x, y] = self.corner(at);
            let (across, down) = (at % SIDE % 2 == 1, at / SIDE % 2 == 1);
            match tile.is {
                Is::Room { kind, room, .. } => {
                    let argb = room_argb(kind, tile.state);
                    match (across, down) {
                        (false, false) => {
                            if let Some(kinds) = self.guessed(at, tile) {
                                self.guesses(pen, [x, y], &kinds);
                                continue;
                            }
                            pen.rect([x, y, size, size], argb);
                            if room.is_none() {
                                self.check(pen, tile.state, [x + size / 2.0, y + size / 2.0]);
                            }
                        }
                        (true, true) => pen.rect([x, y, size + gap, size + gap], argb),
                        (true, false) => pen.rect([x + size, y, gap, size], argb),
                        (false, true) => pen.rect([x, y + size, size, gap], argb),
                    }
                }
                Is::Door { door, opened } => {
                    let beside: Vec<_> = self.grid.rooms_beside(at).collect();
                    if !self.sample && (beside.len() != 2 || beside.iter().any(|r| r.0.state == State::Undiscovered)) {
                        continue;
                    }
                    let (argb, wide) = (door_argb(self.grid, at, door, opened, tile.state), num("map.door") as f32);
                    let off = ((size - wide) / 2.0).floor();
                    pen.rect(if across { [x + size, y + off, gap, wide] } else { [x + off, y + size, wide, gap] }, argb);
                }
            }
        }
    }
    fn guesses(&self, pen: &mut Pen, [x, y]: [f32; 2], kinds: &[Kind]) {
        let size = self.room;
        let tint = |kind: &Kind| {
            let argb = room_argb(*kind, State::Discovered);
            if kinds.len() > 1 { darker(darker(argb)) } else { argb }
        };
        let tints: Vec<u32> = kinds.iter().map(tint).collect();
        let mut rect = |[a, b, c, d]: [f32; 4], argb: u32| pen.rect([x + a, y + b, c - a, d - b], argb);
        match tints[..] {
            [one] => rect([0.0, 0.0, size, size], one),
            [one, two] => {
                rect([0.0, 0.0, size, size / 2.0], one);
                rect([0.0, size / 2.0, size, size], two);
            }
            [one, two, three] => {
                // The first in a corner, the second in the other, the third between.
                let outer = (size * 5.0 / 16.0).floor();
                let centre = size - outer;
                rect([0.0, 0.0, size, outer], one);
                rect([0.0, outer, outer, centre], one);
                rect([centre, outer, size, centre], two);
                rect([0.0, centre, size, size], two);
                rect([outer, outer, centre, centre], three);
            }
            _ => {}
        }
    }
    fn check(&self, pen: &mut Pen, state: State, [x, y]: [f32; 2]) {
        let name = match state {
            State::Cleared => "white_check",
            State::Green => "green_check",
            State::Failed => "cross",
            State::Unopened if !is("map.hide_question") => "question",
            _ => return,
        };
        let size = num("map.check") as f32 * 10.0;
        pen.picture(name, 100.0, [x - size / 2.0, y - size / 2.0, size, size], None);
    }
    fn words(&self, pen: &mut Pen) {
        let (style, most, hides) = (choice("map.style"), num("map.text") as f32, is("map.hide_blood"));
        for room in &self.grid.rooms {
            let kind = room.data.kind;
            if hides && kind == Kind::Blood {
                continue;
            }
            let own = room.tiles.iter().copied().filter(|t| t % SIDE % 2 == 0 && t / SIDE % 2 == 0);
            if let Some((at, tile)) = own.filter_map(|at| Some((at, self.grid.tile(at)?))).find(|t| t.1.state == State::Unopened) {
                if self.guessed(at, tile).is_none() {
                    let [x, y] = self.corner(at);
                    self.check(pen, State::Unopened, [x + self.room / 2.0, y + self.room / 2.0]);
                }
                continue;
            }
            let state = self.grid.state(room);
            if matches!(kind, Kind::Entrance | Kind::Fairy) || state == State::Undiscovered {
                continue;
            }
            let centre = if is("map.centre") { room.centre } else { [(room.main % SIDE) as f32, (room.main / SIDE) as f32] };
            let at = centre.map(|n| n / 2.0 * (self.room + self.gap) + self.room / 2.0);
            let argb = match state {
                State::Green => rgba(85, 255, 85, 255),
                State::Failed => rgba(255, 0, 0, 255),
                State::Cleared => WHITE,
                _ => rgba(170, 170, 170, 255),
            };
            let secrets = room.data.secrets;
            let count = if secrets == 0 { "0".to_owned() } else { format!("{}/{secrets}", room.found) };
            match style {
                0 => self.check(pen, state, at),
                2 | 3 => self.name(pen, room, at, argb, most, (style == 3 && secrets > 0).then_some(count)),
                4 if kind == Kind::Puzzle || secrets == 0 => self.name(pen, room, at, argb, most, None),
                _ => pen.middle(&count, [at[0], at[1] - HEIGHT / 2.0], argb, most),
            }
        }
    }
    fn name(&self, pen: &mut Pen, room: &Room, [x, y]: [f32; 2], argb: u32, most: f32, count: Option<String>) {
        let mut lines: Vec<&str> = room.data.name.split(' ').collect();
        lines.extend(count.as_deref());
        let mut scale = most;
        if is("map.limit") {
            let long = |n: usize| n as f32 * self.room + (n as f32 - 1.0) * self.gap;
            let [wide, tall] = match room.data.shape {
                Shape::One => [self.room; 2],
                Shape::L => [self.room * 2.0, self.room],
                Shape::Square => [self.room * 2.0; 2],
                _ => room.span().map(long),
            };
            let longest = lines.iter().map(|l| pen.width(l)).fold(1.0, f32::max);
            scale = (wide / longest).min(tall / (lines.len() as f32 * HEIGHT)).clamp(0.39_f32.min(most), most);
        }
        let from = y - lines.len() as f32 * HEIGHT * scale / 2.0;
        for (n, line) in lines.iter().enumerate() {
            pen.middle(line, [x, from + n as f32 * HEIGHT * scale], argb, scale);
        }
    }
}
fn player(pen: &mut Pen, head: &Head, named: bool) {
    let turn = (head.yaw + 180.0).to_radians();
    let size = num("map.heads") as f32;
    let edge = if is("map.edge_class") { head.class.argb() } else { argb("map.edge") };
    if is("map.marker") && head.own {
        marker(pen, head.at, turn, 12.0 * size, argb("map.marker_color"));
    } else {
        pen.face(head.uuid.unwrap_or(0), head.at, 12.0 * size, turn, edge);
    }
    if named {
        let argb = if is("map.name_class") && head.class != Class::Empty { head.class.argb() } else { WHITE };
        pen.middle(head.name, [head.at[0], head.at[1] + 8.0 * size], argb, num("map.names_size") as f32 * size);
    }
}
/// The arrow the game shows its own player by, drawn from its seven rows.
fn marker(pen: &mut Pen, [x, y]: [f32; 2], turn: f32, size: f32, argb: u32) {
    let (cos, sin) = (turn.cos(), turn.sin());
    let corner = |a: f32, b: f32| [x + (a * cos - b * sin) * size, y + (a * sin + b * cos) * size];
    let mut arrow = |k: f32, argb: u32| {
        let (tip, left, notch, right) = (corner(0.0, -0.5 * k), corner(-0.38 * k, 0.5 * k), corner(0.0, 0.28 * k), corner(0.38 * k, 0.5 * k));
        pen.quad([tip, left, notch, notch], argb);
        pen.quad([tip, notch, right, right], argb);
    };
    arrow(1.0, rgba(0, 0, 0, 255));
    arrow(0.72, argb);
}

fn tall() -> f32 {
    if is("map.extra") { 140.0 } else { 128.0 }
}
fn back(pen: &mut Pen) {
    pen.rect([0.0, 0.0, 128.0, tall()], argb("map.back"));
    pen.border([0.0, 0.0, 128.0, tall()], argb("map.border"), num("map.thick") as f32);
}
/// The colour a share is written in.
pub fn share(have: f64, all: f64, reversed: bool) -> &'static str {
    let part = if all > 0.0 { have / all * 100.0 } else { 0.0 };
    let n = [part > 75.0, part > 50.0, part > 25.0, true].iter().position(|b| *b).unwrap_or(3);
    (if reversed { ["§c", "§6", "§e", "§a"] } else { ["§a", "§e", "§6", "§c"] })[n]
}
pub fn scored(score: u32) -> String {
    format!("{}{score}", if score < 270 { "§c" } else if score < 300 { "§e" } else { "§a" })
}
fn extra(pen: &mut Pen, lines: [&str; 2]) {
    pen.middle(lines[0], [64.0, 124.0], WHITE, 0.7);
    pen.middle(lines[1], [64.0, 130.0], WHITE, 0.7);
}
fn told(w: &World) -> [String; 2] {
    let run = &w.run;
    let (crypts, bats) = (share(f64::from(run.crypts), 6.0, false), if run.bats.is_empty() { "§c" } else { "§a" });
    let mark = |yes: bool| if yes { "§a" } else { "§c" };
    [
        format!("§6Secrets: §b{}§f/§b{}§f/§e{}    {crypts}C{} §f| {bats}B{}", run.secrets, run.until_300(w.floor, w.master), run.all_secrets(), run.crypts, run.bats.len()),
        format!("§eScore: {}   §cDeaths: {}{}   {}M §f| {}P", scored(run.score), share(f64::from(run.deaths), 4.0, true), run.deaths, mark(run.mimic), mark(run.prince)),
    ]
}
/// The map of the dungeon the player is in.
pub fn draw(pen: &mut Pen, w: &World, info: bool) {
    back(pen);
    let grid = &w.grid;
    let sheet = Sheet { grid, room: grid.layout.room as f32, gap: 4.0, guess: &|at| grid.special.guess(grid, at), sample: false };
    pen.moved(grid.layout.from(), 1.0, |pen| {
        sheet.rooms(pen);
        sheet.words(pen);
    });
    if !w.boss {
        let named = match choice("map.names") {
            1 => leaps(&w.held),
            n => n == 2,
        };
        let moves = is("map.animate");
        for mate in w.run.others().filter(|m| !m.dead).chain(w.run.own()) {
            let Some(pin) = (if moves { mate.shown(pen.now) } else { mate.pin }) else { continue };
            player(pen, &Head { name: &mate.name, class: mate.class, uuid: mate.uuid, at: pin.at, yaw: pin.yaw, own: mate.own }, named);
        }
    }
    if info && is("map.extra") && w.run.started {
        let [first, second] = told(w);
        extra(pen, [&first, &second]);
    }
}
/// Whether this item takes one to the others.
pub fn leaps(id: &str) -> bool {
    matches!(id, "SPIRIT_LEAP" | "INFINITE_SPIRIT_LEAP" | "HAUNT_ABILITY")
}
fn show(pen: &mut Pen, w: &World, sample: bool) -> Option<[f32; 2]> {
    if w.dungeon && (!w.boss || !is("map.hide_boss")) {
        draw(pen, w, true);
    } else if sample {
        preview(pen);
    } else {
        return None;
    }
    Some([128.0, tall()])
}

struct Sample {
    grid: Grid,
    guesses: HashMap<usize, Vec<Kind>>,
    heads: Vec<(Class, [f32; 2], f32)>,
}
static SAMPLE: LazyLock<Sample> = LazyLock::new(|| {
    let said = Json::parse(include_str!("../assets/dungeon/data/map-preview.json")).unwrap_or(Json::Null);
    let of = |json: &Json, key: &str| json.get(key).and_then(Json::number).unwrap_or(0.0);
    let state = |json: &Json| match json.get("state").and_then(Json::text) {
        Some("GREEN") => State::Green,
        Some("CLEARED") => State::Cleared,
        Some("DISCOVERED") => State::Discovered,
        Some("FAILED") => State::Failed,
        _ => State::Unopened,
    };
    let all = |key: &str| said.get(key).map(Json::items).unwrap_or_default();
    let doors: Vec<usize> = all("doors").iter().map(|d| of(d, "y") as usize * SIDE + of(d, "x") as usize).collect();
    let (mut grid, mut guesses) = (Grid::new(), HashMap::new());
    for room in all("rooms") {
        let (state, data) = (state(room), room.get("name").and_then(Json::text).and_then(rooms::by_name));
        let kind = room.get("type").and_then(Json::text).and_then(Kind::named).unwrap_or(Kind::Normal);
        let tiles = room.get("tiles").map(Json::items).unwrap_or_default();
        let tiles: Vec<usize> = tiles.iter().filter_map(|t| Some(t.items().get(1)?.number()? as usize * SIDE + t.items().first()?.number()? as usize)).collect();
        for at in &tiles {
            // Of one not opened, only what a door leads to shows.
            if state == State::Unopened && ![at.wrapping_sub(1), at + 1, at.wrapping_sub(SIDE), at + SIDE].iter().any(|n| doors.contains(n)) {
                continue;
            }
            let own = data.map(|data| grid.join(data, *at));
            grid.tiles[*at] = Some(Tile { is: Is::Room { room: own, kind, link: at % SIDE % 2 == 1 || at / SIDE % 2 == 1 }, state });
            if let Some(own) = own {
                grid.rooms[own].found = of(room, "foundSecrets") as u32;
            }
        }
        if let ([at], Some(kinds)) = (&tiles[..], room.get("predicted").and_then(Json::list)) {
            guesses.insert(*at, kinds.iter().filter_map(|k| Kind::named(k.text()?)).collect());
        }
    }
    for (at, door) in doors.into_iter().zip(all("doors")) {
        let kind = match door.get("type").and_then(Json::text) {
            Some("BLOOD") => Door::Blood,
            Some("WITHER") => Door::Wither,
            Some("ENTRANCE") => Door::Entrance,
            _ => Door::Normal,
        };
        grid.tiles[at] = Some(Tile { is: Is::Door { door: kind, opened: door.get("opened").is_some_and(Json::is_true) }, state: state(door) });
    }
    grid.news.clear();
    let head = |p: &Json| {
        let class = Class::named(p.get("clazz").and_then(Json::text).unwrap_or(""));
        (class, ["col", "row"].map(|k| of(p, k) as f32 * 20.0 + 8.0 + 6.0), of(p, "yaw") as f32)
    };
    Sample { heads: all("players").iter().map(head).collect(), grid, guesses }
});
/// An example of the map, as the options make it.
pub fn preview(pen: &mut Pen) {
    back(pen);
    let sample = &*SAMPLE;
    let sheet = Sheet { grid: &sample.grid, room: 16.0, gap: 4.0, guess: &|at| sample.guesses.get(&at).cloned(), sample: true };
    pen.moved([6.0; 2], 1.0, |pen| {
        sheet.rooms(pen);
        sheet.words(pen);
    });
    for (n, (class, at, yaw)) in sample.heads.iter().enumerate().rev() {
        let head = Head { name: class.name(), class: *class, uuid: Some(n as u128), at: *at, yaw: *yaw, own: n == 0 };
        player(pen, &head, choice("map.names") > 0);
    }
    if is("map.extra") {
        extra(pen, ["§6Secrets: §b34§f/§b12§f/§e52    §eC4 §f| §cB0", "§eScore: §e281   §cDeaths: §a0   §aM §f| §cP"]);
    }
}

pub fn hear(w: &mut World, _: &dyn ClientHost, what: &What) {
    if *what != What::Over || !on("map") || !is("map.clear") {
        return;
    }
    let lines: Vec<String> = w.run.team.iter().map(|mate| {
        let (solo, all) = (mate.solo.len(), mate.solo.len() + mate.shared.len());
        let rooms = if solo == all { format!("§e{all} Rooms") } else { format!("§e{solo}-{all} Rooms") };
        let deaths = match mate.deaths.len() {
            0 => String::new(),
            1 => " §f| §c1 Death".into(),
            n => format!(" §f| §c{n} Deaths"),
        };
        format!("{}{}§f: {rooms}{deaths}", mate.class.code(), mate.name)
    }).collect();
    lines.iter().for_each(|line| w.out.tell(line));
}
/// The number a line gives after `key`, as "Secrets: 5".
#[allow(dead_code)]
pub fn after(line: &str, key: &str) -> Option<f64> {
    between(&format!("{} ", plain(line)), key, " ").and_then(|n| n.replace(',', "").parse().ok())
}
