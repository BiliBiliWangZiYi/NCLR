//! The rooms as they are cleared: their secrets, their doors, the keys, and the score.
//! After NoammAddons' Secrets, RoomAlerts, DoorESP and ScoreCalculator, and Devonian's KeyPickup.

use crate::cfg::{Cat, Feature, argb, choice, color, feature, head, is, line, num, on, pick, slide, toggle, words};
use crate::hud::{Element, element};
use crate::mapdraw::{scored, share};
use crate::mark::{Marks, Style};
use crate::pen::{HEIGHT, Pen, WHITE};
use crate::rooms::{Block, Door, Is, Kind, SIDE, Secret, State, place};
use crate::text::span;
use crate::wire::Body;
use crate::world::{Out, What, World, sees};
use mod_api::{ClientHost, EntityRef};
use std::collections::HashSet;

/// The sounds an alert can make.
pub const SOUNDS: [&str; 10] = ["Experience Orb", "Pling", "Level Up", "Anvil", "Vault Opening", "Bell", "Blaze Hurt", "Cat Meow", "Ender Dragon Growl", "Amethyst"];
const IDS: [&str; 10] = [
    "entity.experience_orb.pickup", "block.note_block.pling", "entity.player.levelup", "block.anvil.land", "block.vault.open_shutter", "block.note_block.bell", "entity.blaze.hurt", "entity.cat.ambient", "entity.ender_dragon.growl",
    "block.amethyst_block.chime",
];
/// The three options `id` has of its sound.
pub fn ring(out: &mut Out, [sound, volume, pitch]: [&str; 3]) {
    out.sound(&format!("minecraft:{}", IDS[choice(sound).min(9)]), num(volume) as f32, num(pitch) as f32);
}

/// Whether the mayor gives his bonus to the score.
static EZPZ: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Hypixel's page of the elections, which needs no key.
pub const ELECTION: &str = "https://api.hypixel.net/v2/resources/skyblock/election";
/// What the page of the elections says of him.
pub fn elected(body: &str) {
    use crate::json::Json;
    let Some(json) = Json::parse(body) else { return };
    let Some(mayor) = json.get("mayor") else { return };
    let named = |perk: &Json| perk.get("name").and_then(Json::text) == Some("EZPZ");
    let own = mayor.get("perks").is_some_and(|p| p.items().iter().any(named));
    let other = mayor.get("minister").and_then(|m| m.get("perk")).is_some_and(named);
    EZPZ.store(own || other, std::sync::atomic::Ordering::Relaxed);
}
pub fn paul() -> bool {
    match choice("score.paul") {
        1 => true,
        2 => false,
        _ => EZPZ.load(std::sync::atomic::Ordering::Relaxed),
    }
}

pub const MODES: &[&str] = &["Outline", "Fill", "Filled Outline"];
pub const FEATURES: &[Feature] = &[
    feature(
        Cat::Dungeon,
        "secrets",
        "Secrets",
        ["Shows the secrets of the room, and marks and rings each one found.", "Affiche les secrets de la salle, et marque chacun de ceux trouvés avec un son."],
        &[
            head("Secret Clicked"),
            toggle("secrets.mark", "Highlight Clicked Secret", true).tip("Highlights the block of a secret when you interact with it.", "Surligne le bloc d'un secret quand vous l'utilisez."),
            slide("secrets.time", "Highlight Time", 2.0, 0.5, 5.0, 0.1, "s").on("secrets.mark"),
            color("secrets.color", "Highlight Color", 0x3263_B0D9, true).on("secrets.mark"),
            pick("secrets.mode", "Render Mode", 2, MODES).on("secrets.mark"),
            head("Secret Sound"),
            toggle("secrets.ring", "Secret Sound", true).tip("Plays a sound when a secret is found.", "Joue un son quand un secret est trouvé."),
            pick("secrets.sound", "Sound", 0, &SOUNDS).on("secrets.ring"),
            slide("secrets.volume", "Volume", 1.0, 0.0, 2.0, 0.1, "").on("secrets.ring"),
            slide("secrets.pitch", "Pitch", 1.0, 0.0, 2.0, 0.1, "").on("secrets.ring"),
            head("HUD"),
            toggle("secrets.hud", "Secret HUD", true),
            line("secrets.prefix", "HUD Prefix", "Secrets:").on("secrets.hud"),
        ],
    ),
    feature(
        Cat::Dungeon,
        "alerts",
        "Room Alerts",
        ["Alerts when your room is cleared, and when its secrets are done.", "Alerte quand votre salle est finie, et quand ses secrets sont faits."],
        &[
            toggle("alerts.clear", "Cleared", true),
            toggle("alerts.secrets", "Secrets Done", true),
            slide("alerts.time", "Display Time", 2.0, 0.5, 3.0, 0.1, "s"),
            pick("alerts.sound", "Sound", 1, &SOUNDS),
            slide("alerts.volume", "Volume", 1.0, 0.0, 2.0, 0.1, ""),
            slide("alerts.pitch", "Pitch", 1.0, 0.0, 2.0, 0.1, ""),
        ],
    ),
    feature(
        Cat::Dungeon,
        "doors",
        "Door Highlight",
        ["Highlights the doors in sight: those of the blood rush, and those of your room.", "Surligne les portes en vue : celles du chemin vers le sang, et celles de votre salle."],
        &[
            toggle("doors.rush", "Blood rush doors", true),
            toggle("doors.normal", "Normal doors", true),
            head("Colors"),
            color("doors.none", "No Key Color", 0x32FF_0000, true).on("doors.rush"),
            color("doors.key", "Has Key Color", 0x3200_FF00, true).on("doors.rush"),
            color("doors.color", "Normal Door", 0x32FF_FFFF, true).on("doors.normal"),
            head("Extra"),
            toggle("doors.name", "Room Name", true).tip("Shows the name of the room the door leads to, once the map shows it.", "Affiche le nom de la salle derrière la porte, une fois que la carte la montre."),
            toggle("doors.secrets", "Room Secrets", true),
            head("Options"),
            pick("doors.mode", "Mode", 0, MODES),
            slide("doors.width", "Line Width", 2.5, 1.0, 10.0, 0.1, "").among("doors.mode", &[0, 2]),
        ],
    ),
    feature(
        Cat::Dungeon,
        "keys",
        "Key Highlight",
        ["Highlights the wither and blood keys in sight, with a line to them, and tells who takes them.", "Surligne les clés wither et sang en vue, avec une ligne vers elles, et dit qui les prend."],
        &[
            pick("keys.mode", "Render Mode", 2, MODES),
            color("keys.color", "Key Color", 0x40FF_00FF, true),
            slide("keys.width", "Line Width", 3.0, 0.5, 10.0, 0.5, ""),
            toggle("keys.line", "Key Tracer", true).tip("A line from the crosshair to a key in sight.", "Une ligne du viseur vers une clé en vue."),
            slide("keys.line_width", "Key Tracer Width", 2.0, 0.5, 10.0, 0.5, "").on("keys.line"),
            toggle("keys.dynamic", "Key Tracer Dynamic Color", true).on("keys.line").tip("Black for a wither key, red for the blood key.", "Noir pour une clé wither, rouge pour la clé du sang."),
            color("keys.line_color", "Key Tracer Color", 0xFFFF_00FF, true).off("keys.dynamic"),
            head("Alerts"),
            toggle("keys.title", "Key Pickup Title", true),
            slide("keys.time", "Key Pickup Time", 1.0, 0.5, 10.0, 0.5, "s").on("keys.title"),
            toggle("keys.role", "Show the class in place of the name", true).on("keys.title"),
            toggle("keys.ring", "Key Pickup Sound", true),
            toggle("keys.rush", "Only In BloodRush", true).tip("Only alerts when you are on the way to the blood.", "N'alerte que si vous êtes sur le chemin du sang."),
        ],
    ),
    feature(
        Cat::Dungeon,
        "score",
        "Score Calculator",
        ["Shows the score of the run, and tells the party of it.", "Affiche le score de la partie, et en informe l'équipe."],
        &[
            pick("score.paul", "Force Paul", 0, &["Automatic", "Always on", "Always off"]),
            toggle("score.hud", "HUD Element", true),
            toggle("score.hide_boss", "Hide in Boss", false).on("score.hud"),
            toggle("score.mimic", "Send Mimic Message", false),
            toggle("score.prince", "Send Prince Message", false),
            toggle("score.bat", "Send Bat Message", false),
            head("270"),
            toggle("score.say270", "270 score message", false),
            line("score.line270", "Message", "270 Score!").on("score.say270"),
            toggle("score.title270", "270 score Title", true),
            line("score.big270", "Title Message", "&e270 Score!").on("score.title270"),
            head("300"),
            toggle("score.say300", "300 score message", false),
            line("score.line300", "Message", "300 Score!").on("score.say300"),
            toggle("score.title300", "300 score Title", true),
            line("score.big300", "Title Message", "&c300 Score!").on("score.title300"),
        ],
    ),
];

struct KeyAt {
    id: u32,
    blood: bool,
    entity: Option<EntityRef>,
    seen: bool,
}
#[derive(Default)]
pub struct Clear {
    clicked: Vec<(Block, u64)>,
    opened: u64,
    alert: Option<(String, u64)>,
    passed: HashSet<usize>,
    keys: Vec<KeyAt>,
}

pub const HUDS: &[Element] = &[
    element("secrets", "Secret Hud", [440.0, 470.0], || on("secrets") && is("secrets.hud"), secret_hud),
    element("alerts", "Room Alerts", [480.0, 240.0], || on("alerts"), alert_hud).centred().sized(2.5),
    element("score", "Score Calculator", [10.0, 160.0], || on("score") && is("score.hud"), score_hud),
];
fn secret_hud(pen: &mut Pen, w: &World, sample: bool) -> Option<[f32; 2]> {
    let [found, all] = if w.clearing() { w.secrets? } else { sample.then_some([3, 7])? };
    let prefix = words("secrets.prefix");
    let prefix = if prefix.trim().is_empty() { String::new() } else { format!("§7{} ", prefix.trim()) };
    Some(pen.lines(&[format!("{prefix}{}{found}§7/§a{all}", share(f64::from(found), f64::from(all), false))]))
}
fn alert_hud(pen: &mut Pen, w: &World, sample: bool) -> Option<[f32; 2]> {
    let text = match &w.all.clear.alert {
        Some((text, until)) if w.now < *until => text.clone(),
        _ => sample.then(|| "Cleared".to_owned())?,
    };
    Some(pen.centred(&[text]))
}
fn score_hud(pen: &mut Pen, w: &World, sample: bool) -> Option<[f32; 2]> {
    let shows = w.dungeon && !(w.boss && is("score.hide_boss"));
    let score = if shows { w.run.score } else { sample.then_some(300)? };
    let wide = pen.text(&format!("§eScore: {}", scored(score)), [0.0; 2], WHITE);
    Some([wide, HEIGHT])
}

/// Says it to the party, when there is one.
pub fn party(w: &mut World, line: &str) {
    if w.run.team.len() > 1 {
        w.out.party(line);
    }
}
pub fn hear(w: &mut World, host: &dyn ClientHost, what: &What) {
    match what {
        What::Left => w.all.clear = Clear::default(),
        What::Tick if w.dungeon => tick(w, host),
        What::Secret { kind, at } if on("secrets") => {
            let clicked = w.all.clear.clicked.iter().any(|c| c.0 == *at);
            if clicked {
                return;
            }
            // A chest throws its own item at the player.
            let echo = *kind == Secret::Item && w.now.saturating_sub(w.all.clear.opened) < 2000;
            if *kind == Secret::Chest {
                w.all.clear.opened = w.now;
            }
            if is("secrets.ring") && !echo {
                ring(&mut w.out, ["secrets.sound", "secrets.volume", "secrets.pitch"]);
            }
            w.all.clear.clicked.push((*at, w.now));
        }
        What::State { room, new, who, .. } if on("alerts") && who.contains(&w.own) => {
            let data = w.grid.rooms[*room].data;
            let counts = matches!(data.kind, Kind::Normal | Kind::Rare | Kind::Trap) || data.kind == Kind::Puzzle && data.name.contains("Blaze");
            let text = match new {
                State::Cleared if is("alerts.clear") => if data.secrets == 0 { "§aCleared" } else { "Cleared" },
                State::Green if is("alerts.secrets") && data.secrets > 0 => "§aSecrets Done!",
                _ => return,
            };
            if counts {
                w.all.clear.alert = Some((text.into(), w.now + (num("alerts.time") * 1000.0) as u64));
                ring(&mut w.out, ["alerts.sound", "alerts.volume", "alerts.pitch"]);
            }
        }
        What::Room { from: Some(from), to } => {
            let door = (0..SIDE * SIDE).find(|at| matches!(w.grid.tile(*at).map(|t| t.is), Some(Is::Door { .. })) && w.grid.joins(*at).is_some_and(|j| j == [*from, *to] || j == [*to, *from]));
            w.all.clear.passed.extend(door);
        }
        What::Said(_, said) if on("keys") && w.dungeon => tell_key(w, said),
        What::Mimic if on("score") && is("score.mimic") => party(w, "Mimic Killed"),
        What::Prince if on("score") && is("score.prince") => party(w, "Prince Killed"),
        What::Bat if on("score") && is("score.bat") => party(w, "Bat Killed"),
        What::Score { old, new } if on("score") => {
            const MARKS: [(u32, [&str; 4]); 2] = [(270, ["score.say270", "score.line270", "score.title270", "score.big270"]), (300, ["score.say300", "score.line300", "score.title300", "score.big300"])];
            for (score, [says, line, shows, big]) in MARKS {
                if *old >= score || *new < score {
                    continue;
                }
                if is(says) {
                    party(w, &words(line));
                }
                if is(shows) {
                    w.out.title(&words(big), "", 2.0);
                }
                let floor = format!("{}{}", if w.master { "&c" } else { "&a" }, w.floor_name());
                w.out.tell(format!("&e{score}&a score reached in &6{} &f|| {floor}.", span(u64::from(w.run.seconds))));
                (0..2).for_each(|_| w.out.sound("minecraft:entity.experience_orb.pickup", 0.25, 0.5));
            }
        }
        _ => {}
    }
}
fn tick(w: &mut World, host: &dyn ClientHost) {
    let stays = (num("secrets.time") * 1000.0) as u64;
    let now = w.now;
    w.all.clear.clicked.retain(|c| now < c.1 + stays);
    if w.all.clear.keys.is_empty() {
        return;
    }
    let mut keys = std::mem::take(&mut w.all.clear.keys);
    keys.retain_mut(|key| {
        if key.entity.is_none() && let Some(near) = w.near.iter().find(|n| n.id == key.id) {
            // Essence lies this high.
            if (near.at[1].fract() - 0.53125).abs() < 0.0001 {
                return false;
            }
            key.entity = Some(near.entity);
        }
        let Some(entity) = key.entity else { return true };
        let Some(at) = entity.position(host).filter(|_| entity.is_alive(host).unwrap_or(false)) else { return false };
        key.seen = sees(host, w.eye, [at[0], at[1] + 1.7, at[2]]);
        true
    });
    w.all.clear.keys = keys;
}
fn tell_key(w: &mut World, said: &str) {
    let title = match said.trim() {
        "A Wither Key was picked up!" => ["Obtained Wither Key".to_owned(), String::new()],
        "A Blood Key was picked up!" => ["Obtained Blood Key".to_owned(), String::new()],
        said => {
            let (Some(who), below) = (match (said.strip_suffix(" has obtained Wither Key!"), said.strip_suffix(" has obtained Blood Key!")) {
                (Some(who), _) => (Some(who), "&0Wither Key"),
                (_, who) => (who, "&cBlood Key"),
            }) else {
                return;
            };
            let who = who.rsplit(' ').next().unwrap_or(who);
            let name = match w.run.mate(who) {
                Some(mate) if mate.own => "&bYou".to_owned(),
                Some(mate) if is("keys.role") => format!("{}{}", mate.class.code(), mate.class.name()),
                _ => format!("&f{who}"),
            };
            [format!("{name} &fPicked Up"), below.to_owned()]
        }
    };
    let rush = w.run.blood.is_none() && w.room.is_some_and(|r| w.grid.way.is_empty() || w.grid.way.contains(&r));
    if is("keys.rush") && !rush {
        return;
    }
    if is("keys.ring") {
        w.out.sound("minecraft:block.vault.open_shutter", 2.0, 1.0);
    }
    if is("keys.title") {
        w.out.title(&title[0], &title[1], num("keys.time"));
    }
}

/// The owners of the heads the keys are.
const WITHER: u128 = 0x2865274b_3097_394e_8149_ec629c72d850;
const BLOOD: u128 = 0x73f6d1f9_df41_3d1d_b98c_e1442d915885;
pub fn read(w: &mut World, _: &dyn ClientHost, name: &str, body: &[u8]) {
    if name != "set_equipment" || w.boss || w.all.clear.keys.len() > 16 {
        return;
    }
    let mut body = Body(body);
    // The head alone.
    let (Some(id), Some(5)) = (body.id(), body.byte()) else { return };
    let has = |owner: u128| body.0.windows(16).any(|b| b == owner.to_be_bytes());
    let blood = has(BLOOD) && !body.0.windows(9).any(|b| b == b"BLOOD_KEY".as_slice());
    if (blood || has(WITHER)) && w.all.clear.keys.iter().all(|k| k.id != id) {
        w.all.clear.keys.push(KeyAt { id, blood, entity: None, seen: false });
    }
}

pub fn mark(w: &World, host: &dyn ClientHost, marks: &mut Marks) {
    if !w.dungeon {
        return;
    }
    if on("secrets") && is("secrets.mark") {
        let style = Style { mode: choice("secrets.mode"), width: 2.0 };
        w.all.clear.clicked.iter().for_each(|(at, _)| marks.block(*at, argb("secrets.color"), style));
    }
    if w.boss {
        return;
    }
    if on("doors") {
        doors(w, marks);
    }
    if on("keys") {
        for key in w.all.clear.keys.iter().filter(|k| k.seen) {
            let Some([x, y, z]) = key.entity.and_then(|e| e.position_at(host, marks.partial)) else { continue };
            marks.stand([x, y + 1.2, z], 1.0, 1.0, argb("keys.color"), Style { mode: choice("keys.mode"), width: num("keys.width") as f32 });
            if is("keys.line") {
                let tint = match (is("keys.dynamic"), key.blood) {
                    (true, true) => 0xFFFF_0000,
                    (true, false) => 0xFF00_0000,
                    _ => argb("keys.line_color"),
                };
                marks.tracer([x, y + 1.7, z], tint, num("keys.line_width") as f32);
            }
        }
    }
}
fn doors(w: &World, marks: &mut Marks) {
    let (rush, normal) = (is("doors.rush"), is("doors.normal"));
    let style = Style { mode: choice("doors.mode"), width: num("doors.width") as f32 };
    for at in 0..SIDE * SIDE {
        let Some(tile) = w.grid.tile(at).filter(|t| t.state != State::Undiscovered) else { continue };
        let Is::Door { door, opened } = tile.is else { continue };
        if door == Door::Entrance {
            continue;
        }
        let [x, z] = place(at).map(f64::from);
        let (low, high) = ([x - 1.0, 69.0, z - 1.0], [x + 2.0, 73.0, z + 2.0]);
        let barred = matches!(door, Door::Blood | Door::Wither);
        if barred && !opened {
            if rush {
                let keys = if door == Door::Blood { w.run.blood_keys } else { w.run.wither_keys };
                marks.bounds(low, high, argb(if keys > 0 { "doors.key" } else { "doors.none" }), style);
            }
            continue;
        }
        let (Some(room), Some(joins)) = (w.room, w.grid.joins(at)) else { continue };
        if !normal || !joins.contains(&room) || barred && !w.all.clear.passed.contains(&at) {
            continue;
        }
        marks.bounds(low, high, argb("doors.color"), style);
        let next = &w.grid.rooms[if joins[0] == room { joins[1] } else { joins[0] }];
        let state = w.grid.state(next);
        if matches!(state, State::Undiscovered | State::Unopened) {
            continue;
        }
        let mut lines = Vec::new();
        if is("doors.name") {
            lines.push(format!("{}{}", match state { State::Green => "§a", State::Failed => "§c", _ => "§f" }, next.data.name));
        }
        if is("doors.secrets") && next.data.secrets > 0 {
            lines.push(format!("{}{}/{}", share(f64::from(next.found), f64::from(next.data.secrets), false), next.found, next.data.secrets));
        }
        if !lines.is_empty() {
            let longest = next.data.name.chars().count().max(5) as f32 * 6.0;
            marks.text(&lines.join("\n"), [x + 0.5, 71.2, z + 0.5], (2.8 / (longest * 0.025)).min(2.0));
        }
    }
}
