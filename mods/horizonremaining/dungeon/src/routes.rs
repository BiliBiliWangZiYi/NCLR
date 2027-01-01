//! The way to each secret of a room, one after the other: a line, and the blocks to mine, to blow,
//! to warp to and to click. The routes are those of Secret Routes Mod, by yourboykyle, wyannnnn
//! (R-aMcC), zzyyrraa, Itplays and 3ppopka (GPL-3.0); `assets/dungeon/data/routes.json` holds them,
//! with our names of the rooms and turned to our corners.

use crate::cfg::{Cat, Feature, argb, color, feature, head, is, num, on, slide, toggle};
use crate::json::Json;
use crate::mark::{Marks, Style};
use crate::rooms::{Block, Blocks, Point, Room, Secret, State, is_air};
use crate::world::{Ground, What, World};
use mod_api::ClientHost;
use std::collections::HashMap;
use std::sync::LazyLock;

pub const FEATURES: &[Feature] = &[feature(
    Cat::Dungeon,
    "routes",
    "Secret Routes",
    ["Draws the way to the next secret of the room. /de route next, back or reset moves in it.", "Trace le chemin vers le prochain secret de la salle. /de route next, back ou reset pour avancer, reculer ou recommencer."],
    &[
        head("Line"),
        toggle("routes.line", "Path Line", true),
        slide("routes.width", "Line Width", 3.0, 1.0, 10.0, 0.5, "").on("routes.line"),
        color("routes.line_color", "Line Color", 0xFFFF_AA00, false).on("routes.line"),
        toggle("routes.tracer", "Tracer To Secret", true).tip("A line from your crosshair to the secret.", "Un trait du viseur jusqu'au secret."),
        head("Blocks"),
        toggle("routes.labels", "Labels", true),
        color("routes.warp_color", "Etherwarp Color", 0xFFAA_00FF, false),
        color("routes.mine_color", "Mine Color", 0xFF00_FFFF, false),
        color("routes.tnt_color", "Superboom Color", 0xFFFF_3333, false),
        color("routes.click_color", "Click Color", 0xFF33_66FF, false),
        color("routes.secret_color", "Secret Color", 0xFF33_FF33, false),
    ],
)];

/// One secret and the way to it, every place from the room's corner.
#[derive(Debug, Default)]
struct Step {
    path: Vec<Block>,
    warps: Vec<Block>,
    mines: Vec<Block>,
    tnt: Vec<Block>,
    clicks: Vec<Block>,
    pearls: Vec<Block>,
    kind: String,
    at: Block,
}

static TABLE: LazyLock<HashMap<String, Vec<Step>>> = LazyLock::new(|| {
    let json = Json::parse(include_str!("../assets/dungeon/data/routes.json")).expect("the routes are sound");
    let block = |json: &Json| -> Block { std::array::from_fn(|n| json.items().get(n).and_then(Json::number).unwrap_or(0.0).floor() as i32) };
    let blocks = |step: &Json, key: &str| step.get(key).map_or(&[][..], Json::items).iter().map(block).collect();
    let Some(Json::Map(rooms)) = json.get("rooms") else { return HashMap::new() };
    rooms
        .iter()
        .map(|(name, steps)| {
            let steps = steps.items().iter().map(|s| Step {
                path: blocks(s, "path"),
                warps: blocks(s, "warps"),
                mines: blocks(s, "mines"),
                tnt: blocks(s, "tnt"),
                clicks: blocks(s, "clicks"),
                pearls: blocks(s, "pearls"),
                kind: s.get("kind").and_then(Json::text).unwrap_or_default().to_owned(),
                at: s.get("at").map(block).unwrap_or_default(),
            });
            (name.clone(), steps.collect())
        })
        .collect()
});

/// How far the player has come in each room, by its first place.
#[derive(Debug, Default)]
pub struct Routes {
    done: HashMap<usize, usize>,
}

fn away(a: Block, b: Block) -> i64 {
    (0..3).map(|n| i64::from(a[n] - b[n]).pow(2)).sum()
}
fn middle(at: Block) -> Point {
    at.map(|n| f64::from(n) + 0.5)
}
/// The steps of the room the player is in, and the one they are at.
fn here(w: &World) -> Option<(&Room, &'static [Step], usize)> {
    let room = w.room()?;
    let steps = TABLE.get(&room.data.name)?;
    Some((room, steps, w.all.routes.done.get(&room.main).copied().unwrap_or(0)))
}

pub fn hear(w: &mut World, _: &dyn ClientHost, what: &What) {
    if *what == What::Left {
        return w.all.routes.done.clear();
    }
    let Some((room, steps, now)) = here(w) else { return };
    let rest = steps.iter().enumerate().skip(now);
    let reached = match what {
        // A secret found, even one further on: the way goes on from it.
        What::Secret { kind, at } => {
            let most = match kind {
                Secret::Item => 36,
                Secret::Bat => 144,
                _ => 2,
            };
            rest.filter_map(|(n, s)| Some((n, away(room.real(s.at)?, *at))))
                .filter(|(_, far)| *far <= most)
                .min_by_key(|(n, far)| (*far, *n))
                .map(|(n, _)| n)
        }
        // A click on the very block of this step.
        What::Use { at, .. } => rest.take(1).find(|(_, s)| room.real(s.at) == Some(*at)).map(|(n, _)| n),
        // A way out has no secret: being there ends it.
        What::Tick => {
            let feet: Block = w.feet.map(|n| n.floor() as i32);
            rest.take(1)
                .filter(|(_, s)| !matches!(s.kind.as_str(), "interact" | "item" | "bat"))
                .find(|(_, s)| room.real(s.at).is_some_and(|at| away(at, feet) <= 9))
                .map(|(n, _)| n)
        }
        _ => None,
    };
    if let Some(n) = reached {
        let main = room.main;
        w.all.routes.done.insert(main, n + 1);
    }
}

/// `/de route next`, `back` or `reset`.
pub fn command(w: &mut World, word: &str) {
    if !on("routes") {
        return w.out.tell("&cEnable the Secret Routes feature first.");
    }
    let Some((room, steps, now)) = here(w) else { return w.out.tell("&cNo route for this room.") };
    let (main, all) = (room.main, steps.len());
    let new = match word {
        "next" => (now + 1).min(all),
        "back" => now.saturating_sub(1),
        "reset" => 0,
        _ => return w.out.tell("&bUsage: /de route <next|back|reset>"),
    };
    w.all.routes.done.insert(main, new);
    w.out.tell(format!("&aRoute: {}/{all}", (new + 1).min(all)));
}

pub fn mark(w: &World, host: &dyn ClientHost, marks: &mut Marks) {
    if !on("routes") || !w.dungeon || w.boss {
        return;
    }
    let Some((room, steps, now)) = here(w) else { return };
    let Some(step) = steps.get(now) else { return };
    if room.corner.is_none() || w.grid.state(room) == State::Green {
        return;
    }
    let labels = is("routes.labels");
    let real = |all: &[Block]| all.iter().filter_map(|at| room.real(*at)).collect::<Vec<_>>();
    let Some(target) = room.real(step.at) else { return };
    let path = real(&step.path);
    if is("routes.line") {
        let tint = argb("routes.line_color") | 0xFF00_0000;
        let points: Vec<Point> = path.iter().copied().chain([target]).map(middle).collect();
        for pair in points.windows(2) {
            marks.line_over(pair[0], pair[1], tint, num("routes.width") as f32);
        }
    }
    if is("routes.tracer") {
        marks.tracer(middle(target), argb("routes.secret_color") | 0xFF00_0000, 2.0);
    }
    let ground = Ground::of(host);
    let mut boxes = |all: &[Block], tint: &str, label: &str| {
        let rgb = argb(tint) & 0xFF_FFFF;
        for at in all {
            let low = at.map(f64::from);
            marks.bounds(low, low.map(|n| n + 1.0), rgb | 0x4000_0000, Style::BOTH);
            if labels && !label.is_empty() {
                marks.text_in(label, [low[0] + 0.5, low[1] + 1.3, low[2] + 0.5], rgb, 1.0);
            }
        }
    };
    boxes(&real(&step.warps), "routes.warp_color", "Warp");
    // What is mined already is no longer marked.
    let mut mines = real(&step.mines);
    mines.retain(|at| ground.as_ref().and_then(|g| g.name(*at)).is_none_or(|name| !is_air(name)));
    boxes(&mines, "routes.mine_color", "");
    boxes(&real(&step.tnt), "routes.tnt_color", "TNT");
    boxes(&real(&step.clicks), "routes.click_color", "Click");
    boxes(&real(&step.pearls), "routes.warp_color", "Pearl");
    boxes(&path.first().copied().into_iter().collect::<Vec<_>>(), "routes.line_color", "Start");
    let what = match step.kind.as_str() {
        "item" => "Item",
        "bat" => "Bat",
        "interact" => "Secret",
        _ => "Exit",
    };
    boxes(&[target], "routes.secret_color", &format!("{what} {}/{}", now + 1, steps.len()));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{Fake, alone};

    #[test]
    fn every_route_is_of_a_room_we_know() {
        assert_eq!(TABLE.len(), 98);
        for (name, steps) in TABLE.iter() {
            assert!(crate::rooms::by_name(name).is_some(), "{name}");
            assert!(!steps.is_empty(), "{name}");
        }
        assert_eq!(TABLE["Cage"][0].at, [12, 72, 20]);
    }
    #[test]
    fn the_way_goes_on_as_secrets_are_found() {
        let _alone = alone();
        let mut w = World::default();
        w.dungeon = true;
        // A room of several secrets, in the world's corner and not turned.
        let (name, steps) = TABLE.iter().find(|(_, s)| s.len() > 3 && s.iter().take(3).all(|s| s.kind == "interact")).unwrap();
        let mut room = Room::new(crate::rooms::by_name(name).unwrap(), 0);
        room.corner = Some([0, 0, 0]);
        w.grid.rooms.push(room);
        w.room = Some(0);
        let host = Fake::default();
        let at = |w: &World| w.all.routes.done.get(&0).copied().unwrap_or(0);
        hear(&mut w, &host, &What::Use { at: steps[0].at, name: "chest" });
        assert_eq!(at(&w), 1);
        // The same secret told twice moves once.
        hear(&mut w, &host, &What::Secret { kind: Secret::Chest, at: steps[0].at });
        assert_eq!(at(&w), 1);
        hear(&mut w, &host, &What::Secret { kind: Secret::Lever, at: steps[2].at });
        assert_eq!(at(&w), 3);
        command(&mut w, "back");
        assert_eq!(at(&w), 2);
        command(&mut w, "reset");
        assert_eq!(at(&w), 0);
        hear(&mut w, &host, &What::Left);
        assert!(w.all.routes.done.is_empty());
    }
}
