//! Waypoints in the rooms: of their secrets, and the player's own. After NoammAddons'
//! DungeonWaypoints.

use crate::cfg::{Cat, Feature, argb, choice, color, feature, head, is, num, on, pick, slide, toggle};
use crate::clear::MODES;
use crate::mark::{Marks, Style};
use crate::rooms::{Block, Blocks, Secret, State};
use crate::world::{Ground, What, World};
use mod_api::{ClientHost, CrosshairTarget};
use std::collections::{HashMap, HashSet};

pub const FEATURES: &[Feature] = &[feature(
    Cat::Dungeon,
    "waypoints",
    "Dungeon Waypoints",
    ["Marks the secrets of the room, and your own places: /ndw add while looking at a block.", "Marque les secrets de la salle, et vos propres endroits : /ndw add en regardant un bloc."],
    &[
        head("Secret Waypoints"),
        toggle("waypoints.secrets", "Secret Waypoints", true),
        pick("waypoints.mode", "Mode", 0, &["Fill", "Outline", "Filled Outline"]).on("waypoints.secrets"),
        slide("waypoints.opacity", "Opacity", 40.0, 0.0, 100.0, 1.0, "%").on("waypoints.secrets"),
        slide("waypoints.width", "Line Width", 1.5, 1.0, 10.0, 0.1, "").on("waypoints.secrets"),
        head("Toggles"),
        toggle("waypoints.chest", "Chest Waypoints", true).on("waypoints.secrets"),
        toggle("waypoints.item", "Item Waypoints", true).on("waypoints.secrets"),
        toggle("waypoints.bat", "Bat Waypoints", true).on("waypoints.secrets"),
        toggle("waypoints.essence", "Essence Waypoints", true).on("waypoints.secrets"),
        toggle("waypoints.key", "Redstone Key Waypoints", true).on("waypoints.secrets"),
        toggle("waypoints.lever", "Lever Waypoints", true).on("waypoints.secrets"),
        head("Colors"),
        color("waypoints.chest_color", "Chest Color", 0xFFFF_00FF, false).on("waypoints.secrets"),
        color("waypoints.item_color", "Item Color", 0xFF63_B0D9, false).on("waypoints.secrets"),
        color("waypoints.bat_color", "Bat Color", 0xFF00_FF00, false).on("waypoints.secrets"),
        color("waypoints.essence_color", "Essence Color", 0xFF00_0000, false).on("waypoints.secrets"),
        color("waypoints.key_color", "Redstone Key Color", 0xFFFF_0000, false).on("waypoints.secrets"),
        color("waypoints.lever_color", "Lever Color", 0xFFFF_FF00, false).on("waypoints.secrets"),
        head("New Waypoints"),
        color("waypoints.new_color", "Color", 0x6463_B0D9, true).tip("What /ndw add and /ndw edit give the block you look at.", "Ce que /ndw add et /ndw edit donnent au bloc regardé."),
        pick("waypoints.new_mode", "Mode", 2, MODES),
    ],
)];

#[derive(Clone, Copy, Debug, PartialEq)]
struct Spot {
    at: Block,
    argb: u32,
    mode: usize,
}
#[derive(Debug, Default)]
pub struct Spots {
    /// The player's own, by room, from its corner.
    own: HashMap<String, Vec<Spot>>,
    pub dirty: bool,
    /// The secrets found, by the first place of their room.
    done: HashSet<(usize, Block)>,
}
impl Spots {
    pub fn read(said: &str) -> Self {
        let mut own: HashMap<String, Vec<Spot>> = HashMap::new();
        for line in said.lines() {
            let parts: Vec<&str> = line.split('\t').collect();
            let [room, x, y, z, argb, mode, ..] = parts[..] else { continue };
            let (Ok(x), Ok(y), Ok(z), Ok(argb), Ok(mode)) = (x.parse(), y.parse(), z.parse(), u32::from_str_radix(argb, 16), mode.parse()) else { continue };
            own.entry(room.to_owned()).or_default().push(Spot { at: [x, y, z], argb, mode });
        }
        Self { own, ..Self::default() }
    }
    pub fn write(&self) -> String {
        let mut lines: Vec<String> = Vec::new();
        for (room, all) in &self.own {
            lines.extend(all.iter().map(|s| format!("{room}\t{}\t{}\t{}\t{:08x}\t{}\t0\n", s.at[0], s.at[1], s.at[2], s.argb, s.mode)));
        }
        lines.sort();
        lines.concat()
    }
}
fn named(kind: Secret) -> [&'static str; 2] {
    match kind {
        Secret::Chest => ["waypoints.chest", "waypoints.chest_color"],
        Secret::Item => ["waypoints.item", "waypoints.item_color"],
        Secret::Bat => ["waypoints.bat", "waypoints.bat_color"],
        Secret::Wither => ["waypoints.essence", "waypoints.essence_color"],
        Secret::Key => ["waypoints.key", "waypoints.key_color"],
        Secret::Lever => ["waypoints.lever", "waypoints.lever_color"],
    }
}
pub fn hear(w: &mut World, _: &dyn ClientHost, what: &What) {
    match what {
        What::Left => w.all.spots.done.clear(),
        What::Secret { kind, at } => {
            let Some(room) = w.room() else { return };
            let away = |s: &Block| (0..3).map(|n| i64::from(s[n] - at[n]).pow(2)).sum::<i64>();
            let most = match kind {
                Secret::Item => 25,
                Secret::Bat => 144,
                _ => 0,
            };
            let found = room.secrets.iter().filter(|s| s.0 == *kind).map(|s| s.1).filter(|s| away(s) <= most).min_by_key(away);
            let main = room.main;
            w.all.spots.done.extend(found.map(|at| (main, at)));
        }
        _ => {}
    }
}
pub fn mark(w: &World, host: &dyn ClientHost, marks: &mut Marks) {
    if !on("waypoints") || !w.dungeon {
        return;
    }
    let spots = &w.all.spots;
    let mut put = |at: Block, spot: &Spot, width: f32| {
        let low = at.map(f64::from);
        marks.bounds(low, low.map(|n| n + 1.0), spot.argb, Style { mode: spot.mode, width });
    };
    if w.boss {
        spots.own.get(&format!("B{}", w.floor)).into_iter().flatten().for_each(|s| put(s.at, s, 2.0));
        return;
    }
    let Some(room) = w.room() else { return };
    for spot in spots.own.get(&room.data.name).into_iter().flatten() {
        if let Some(at) = room.real(spot.at) {
            put(at, spot, 2.0);
        }
    }
    if !is("waypoints.secrets") || w.grid.state(room) == State::Green {
        return;
    }
    // The modes are listed from the fill here, from the outline elsewhere.
    let mode = [1, 0, 2][choice("waypoints.mode").min(2)];
    let alpha = if mode == 0 { 255 } else { (num("waypoints.opacity") * 2.55) as u32 };
    for (kind, at) in &room.secrets {
        let [shown, tint] = named(*kind);
        if !is(shown) || spots.done.contains(&(room.main, *at)) {
            continue;
        }
        if *kind == Secret::Key && Ground::of(host).and_then(|g| g.name(*at)) != Some("player_head") {
            continue;
        }
        let argb = argb(tint) & 0xFF_FFFF | alpha << 24;
        put(*at, &Spot { at: *at, argb, mode }, num("waypoints.width") as f32);
    }
}

/// `/ndw add` and the like.
pub fn command(w: &mut World, host: &dyn ClientHost, word: &str) {
    if !on("waypoints") {
        return w.out.tell("&cEnable the Dungeon Waypoints feature to use /ndw.");
    }
    let looked = match host.crosshair_target() {
        Some(CrosshairTarget::Block { pos, .. }) => Some([pos.x, pos.y, pos.z]),
        _ => None,
    };
    apply(w, looked, word);
}
fn apply(w: &mut World, looked: Option<Block>, word: &str) {
    if !matches!(word, "add" | "edit" | "remove" | "clear") {
        return w.out.tell("&bUsage: /ndw <add|edit|remove|clear>");
    }
    if !w.dungeon {
        return w.out.tell("&cYou must be in a dungeon to edit waypoints!");
    }
    let (name, at) = if w.boss {
        (format!("B{}", w.floor), looked)
    } else {
        let Some(room) = w.room() else { return w.out.tell("&cYou must be in a dungeon room to edit waypoints!") };
        if room.corner.is_none() {
            return w.out.tell("&cRoom rotation not scanned yet, try again in a moment.");
        }
        (room.data.name.clone(), looked.and_then(|at| room.relative(at)))
    };
    let spots = &mut w.all.spots;
    let all = spots.own.entry(name.clone()).or_default();
    if word == "clear" {
        let said = if all.is_empty() { "&cNo waypoints set for this room.".to_owned() } else { format!("&aAll waypoints cleared for room: {name}") };
        spots.dirty |= !all.is_empty();
        spots.own.remove(&name);
        return w.out.tell(said);
    }
    let Some(at) = at else { return w.out.tell("&cYou must be looking at a block!") };
    let old = all.iter().position(|s| s.at == at);
    let new = Spot { at, argb: argb("waypoints.new_color"), mode: choice("waypoints.new_mode") };
    let place = looked.unwrap_or(at).map(|n| n.to_string()).join(", ");
    let said = match (word, old) {
        ("add", Some(_)) => "&cA waypoint already exists here. Use /ndw edit.".to_owned(),
        ("add", None) => {
            all.push(new);
            format!("&a{name}: Waypoint added at {place}.")
        }
        (_, None) => "&cNo waypoint found at that block.".to_owned(),
        ("edit", Some(n)) => {
            all[n] = new;
            format!("&e{name}: Waypoint updated at {place}.")
        }
        (_, Some(n)) => {
            all.remove(n);
            "&aWaypoint removed.".to_owned()
        }
    };
    spots.dirty |= !said.starts_with("&c");
    w.out.tell(said);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{Fake, alone};

    #[test]
    fn own_waypoints_are_kept() {
        let _alone = alone();
        let mut w = World::default();
        (w.dungeon, w.boss, w.floor) = (true, true, 7);
        apply(&mut w, Some([50, 110, 60]), "add");
        apply(&mut w, Some([50, 110, 60]), "add");
        apply(&mut w, Some([-3, 110, 60]), "add");
        assert_eq!(w.all.spots.own["B7"].len(), 2);
        let said = w.all.spots.write();
        assert_eq!(Spots::read(&said).write(), said);
        apply(&mut w, Some([50, 110, 60]), "remove");
        assert_eq!(w.all.spots.own["B7"].len(), 1);
        apply(&mut w, None, "clear");
        assert!(w.all.spots.own.is_empty() && w.all.spots.dirty);
    }
    #[test]
    fn found_secrets_are_done() {
        let _alone = alone();
        let mut w = World::default();
        w.dungeon = true;
        let data = crate::rooms::by_name("Fairy").unwrap();
        let mut room = crate::rooms::Room::new(data, 0);
        room.secrets = vec![(Secret::Bat, [0, 70, 0]), (Secret::Chest, [5, 70, 5])];
        w.grid.rooms.push(room);
        w.room = Some(0);
        hear(&mut w, &Fake::default(), &What::Secret { kind: Secret::Bat, at: [4, 72, 3] });
        hear(&mut w, &Fake::default(), &What::Secret { kind: Secret::Chest, at: [5, 70, 6] });
        assert_eq!(w.all.spots.done.len(), 1);
    }
}
