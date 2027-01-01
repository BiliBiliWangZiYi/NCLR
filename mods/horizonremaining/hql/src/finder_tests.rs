use super::*;
use crate::finder::{Find, sign};
use crate::places::{self, Places};
use crate::sacks::{self, Stored};

/// A player with something everywhere.
pub fn owner(w: f32, h: f32) -> Player {
    let mut p = Player::new(w, h, 166.0);
    p.look();
    p.world.keep("storage/last.txt", "11111111-2222");
    p.world.keep("storage/11111111-2222/pages.json", "{\"pages\":[0,10]}");
    p.world.keep("storage/11111111-2222/0.json", "{\"slots\":[\"§5Aspect of the End|1|100000|§7Teleport 8 blocks\",null,\"§fBone|64|2\"]}");
    p.world.keep("storage/11111111-2222/10.json", "{\"slots\":[\"§fBone|32|2\"]}");
    *p.world.area.borrow_mut() = "Hub".into();
    p.ui.storage.load(&p.world);
    let file = p.ui.storage.file("sacks");
    p.ui.sacks.at(&p.world, file);
    p.ui.sacks.open = sacks::shown("Combat Sack");
    p.ui.sacks.learn(0, &[Stored { label: String::new(), id: "BONE".into(), count: 1000.0 }]);
    p.ui.places.at(&p.world, "storage/11111111-2222/".into());
    for (place, item) in [
        ("inventory", "§6Hyperion|1|900000000|§7Wither Impact"),
        ("chest_1_70_-5", "§fBone|16|2"),
        ("museum_weapons", "§9Savanna Bow|1|5000"),
        ("rift_storage_1", "§5Leech Sword|1|0"),
        ("vault", "§6Terminator|1|600000000"),
    ] {
        p.ui.places.put(&p.world, place, vec![item.into()]);
    }
    p
}
fn texts(log: &str) -> Vec<&str> {
    log.lines().filter_map(|l| l.strip_prefix("T\t")?.splitn(4, '\t').nth(3)).collect()
}
fn ran(p: &Player) -> Vec<String> {
    p.world.set.borrow().iter().filter(|s| s.0 == "run").map(|s| s.1.clone()).collect()
}
fn find(p: &mut Player, query: &str) -> String {
    p.ui.find(&p.world, String::new());
    p.world.now.set(p.world.now.get() + 200);
    p.look();
    p.kind(query);
    p.look()
}

#[test]
fn the_menus_that_keep_items_are_known() {
    for (title, rift, place) in [
        ("(1/3) Accessory Bag", false, Some("accessories_1")),
        ("Accessory Bag (2/3)", false, Some("accessories_2")),
        ("(2/2) Armor Sets", false, Some("wardrobe_2")),
        ("(1/2) Equipment Sets", false, Some("sets_1")),
        ("Your Equipment and Stats", false, Some("equipment")),
        ("Stats & Equipment", true, Some("rift_equipment")),
        ("Rift Storage", true, Some("rift_storage_1")),
        ("Rift Storage (2/2)", true, Some("rift_storage_2")),
        ("Personal Vault", false, Some("vault")),
        ("Museum ➜ Armor Sets", false, Some("museum_armor_sets")),
        ("Your Museum", false, None),
        ("Ender Chest (1/9)", false, None),
        ("Bazaar ➜ (1/2", false, None),
        ("", false, None),
    ] {
        assert_eq!(places::titled(title, rift).as_deref(), place, "{title}");
    }
}

#[test]
fn a_large_chest_is_one_place() {
    let at = |state: &str, pos| places::chest(state, pos);
    // North of the player: the left half has the other one to the east.
    let left = at("minecraft:chest[facing=north,type=left,waterlogged=false]", [4, 70, -5]).unwrap();
    let right = at("minecraft:chest[facing=north,type=right,waterlogged=false]", [5, 70, -5]).unwrap();
    assert_eq!((left.0.as_str(), left.1.as_deref()), ("chest_4_70_-5", Some("chest_5_70_-5")));
    assert_eq!(left, right);
    let (a, b) = (at("minecraft:trapped_chest[facing=west,type=left]", [0, 1, 0]), at("minecraft:trapped_chest[facing=west,type=right]", [0, 1, -1]));
    assert!(a.is_some() && a == b);
    assert_eq!(at("minecraft:chest[facing=south,type=single]", [1, 2, 3]), Some(("chest_1_2_3".into(), None)));
    assert_eq!(at("minecraft:ender_chest[facing=south]", [1, 2, 3]), None);
    assert_eq!(at("minecraft:stone", [1, 2, 3]), None);
    assert_eq!([places::position("chest_-4_70_-5"), places::position("vault"), places::position("chest")], [Some([-4, 70, -5]), None, None]);
}

#[test]
fn places_are_kept_for_each_profile() {
    let world = Player::new(640.0, 360.0, 166.0).world;
    let mut all = Places::default();
    all.at(&world, "storage/a/".into());
    all.put(&world, "vault", vec!["x \"1\"".into()]);
    all.put(&world, "museum_weapons", vec!["b".into()]);
    all.put(&world, "museum_weapons", vec!["a".into()]);
    all.put(&world, "chest_1_2_3", vec!["y".into()]);
    all.put(&world, "chest_1_2_9", vec!["z".into()]);
    all.put(&world, "chest_9_9_9", vec!["far".into()]);
    all.put(&world, "chest_7_7_7", vec!["w".into()]);
    // On an island where none of them stand, none is forgotten.
    all.prune(&world, |_| Some(false));
    all.prune(&world, |pos| (pos != [9, 9, 9]).then_some(pos != [1, 2, 9]));
    all.at(&world, "storage/b/".into());
    assert_eq!(all.items().count(), 0);
    let mut again = Places::default();
    again.at(&world, "storage/a/".into());
    let items: Vec<_> = again.items().collect();
    assert_eq!(items, [("chest_1_2_3", "y"), ("chest_7_7_7", "w"), ("chest_9_9_9", "far"), ("museum_weapons", "a"), ("museum_weapons", "b"), ("vault", "x \"1\"")]);
}

#[test]
fn the_search_finds_everything_and_leads_there() {
    let mut p = owner(640.0, 360.0);
    let log = find(&mut p, "");
    let said = texts(&log);
    // The dearest first, and what is in several places once.
    let at = |name: &str| said.iter().position(|t| t.contains(name)).unwrap_or_else(|| panic!("no {name} in {said:?}"));
    assert!(at("Hyperion") < at("Terminator") && at("Terminator") < at("Aspect of the End"));
    assert_eq!(said.iter().filter(|t| **t == "Bone").count(), 1);
    assert!(said.contains(&"x1,112") && said.contains(&"▶ 4 endroits") && said.contains(&"6 items"), "{said:?}");
    let log = find(&mut p, "aote");
    assert!(texts(&log).contains(&"1 items") && log.contains("Ender Chest 1"), "by its first letters");
    assert!(texts(&find(&mut p, "impact")).contains(&"Hyperion"), "by its description");
    assert!(texts(&find(&mut p, "zzz")).contains(&"Aucun objet"));
    // One place: straight there.
    find(&mut p, "aote");
    p.point(|a| a == Action::Find(Find::Row(0)));
    assert!(p.click(0) && !p.ui.covers());
    assert_eq!(ran(&p), ["enderchest 1"]);
    let target = p.ui.target.clone().unwrap();
    assert!(target.is("§5Aspect of the End") && !target.is("Bone"));
    // Several: they show first, those with the most before the others.
    find(&mut p, "bone");
    p.point(|a| a == Action::Find(Find::Row(0)));
    p.click(0);
    let log = p.look();
    assert!(p.ui.covers() && log.contains("Combat Sack") && log.contains("Coffre 1, 70, -5") && log.contains("Backpack 2"));
    p.point(|a| a == Action::Find(Find::Spot(0, 0)));
    p.click(0);
    assert!(p.ui.target.clone().unwrap().is("§5Large Combat Sack") && !p.ui.covers());
    // A chest is on the island: there, a mark is enough.
    for (area, runs) in [("Hub", 1), ("Private Island", 0)] {
        *p.world.area.borrow_mut() = area.into();
        p.world.set.borrow_mut().clear();
        find(&mut p, "bone");
        p.point(|a| a == Action::Find(Find::Row(0)));
        p.click(0);
        p.point(|a| a == Action::Find(Find::Spot(0, 3)));
        p.click(0);
        assert_eq!(ran(&p).len(), runs, "{area}");
        assert_eq!(p.ui.target.clone().unwrap().place, "chest_1_70_-5");
    }
    // What can't be reached says so, and the window stays.
    for (item, why) in [("leech", "Cet item est dans le Rift"), ("hyperion", "Tu portes cet item sur toi")] {
        find(&mut p, item);
        p.point(|a| a == Action::Find(Find::Row(0)));
        p.click(0);
        assert!(p.ui.covers() && p.look().contains(why));
    }
    assert!(p.key("escape", false, None) && !p.ui.covers());
    // In the Rift, its own things first.
    *p.world.area.borrow_mut() = "The Rift".into();
    let log = find(&mut p, "");
    assert!(texts(&log).contains(&"Leech Sword") && !texts(&log).contains(&"Bone"));
}

#[test]
fn every_way_is_known() {
    for (place, area, way) in [
        ("page_10", "Hub", Ok(Some("backpack 2"))),
        ("sack_combat sack", "Hub", Ok(Some("sacks"))),
        ("museum_weapons", "Hub", Ok(Some("warp museum"))),
        ("chest_1_2_3", "Hub", Ok(Some("warp island"))),
        ("chest_1_2_3", "Private Island", Ok(None)),
        ("wardrobe_2", "Hub", Ok(Some("wd 2"))),
        ("vault", "Hub", Ok(Some("bank"))),
        ("vault", "The Rift", Err("hql.find.not_in_rift")),
        ("rift_storage_2", "The Rift", Ok(Some("enderchest 2"))),
        ("rift_storage_2", "Hub", Err("hql.find.in_rift")),
        ("armor", "Hub", Err("hql.find.here")),
        ("rift_inventory", "The Rift", Err("hql.find.here")),
    ] {
        let found = places::way(place, area);
        assert_eq!(found.as_ref().map(|w| w.as_deref()).map_err(|e| *e), way, "{place} from {area}");
    }
    let world = Player::new(640.0, 360.0, 166.0).world;
    // Each kind of place has a name in both languages.
    for place in ["inventory", "armor", "equipment", "vault", "accessories_1", "wardrobe_1", "sets_1", "rift_storage_1", "rift_inventory", "museum_armor_sets", "sack_combat sack", "page_3", "chest_1_2_3"] {
        assert!(!places::label(&world, place).is_empty());
    }
    let size = [640.0, 360.0];
    assert_eq!(sign(Some([0.0, 0.0, 0.5]), 0.0, size), ([320.0, 180.0], ""));
    assert_eq!([sign(None, 170.0, size).1, sign(None, -10.0, size).1, sign(None, 350.0, size).1], ["▶", "◀", "◀"]);
}

#[test]
fn the_search_fits_every_screen() {
    for size in [[320.0, 240.0], [427.0, 240.0], [640.0, 360.0], [1280.0, 720.0]] {
        let mut p = owner(size[0], size[1]);
        let many: Vec<String> = (0..300).map(|n| format!("§6Withered Something With A Long Name {n}|{n}|{}", n * 1000)).collect();
        p.ui.places.put(&p.world, "chest_-1000_100_-1000", many);
        find(&mut p, "");
        for _ in 0..40 {
            p.look();
            p.ui.wheel(&DATA, [size[0] / 2.0, size[1] / 2.0], -1.0);
        }
        for (rect, _) in p.ui.zones() {
            assert!(rect[0] >= 0.0 && rect[1] >= 0.0 && rect[0] + rect[2] <= size[0] && rect[1] + rect[3] <= size[1], "{size:?} {rect:?}");
        }
        p.point(|a| a == Action::Find(Find::Bar));
        p.click(0);
        assert!(p.ui.finder.drag([0.0, 0.0]));
        p.ui.finder.release();
        assert!(p.look().contains("Hyperion"), "back at the top");
    }
}
