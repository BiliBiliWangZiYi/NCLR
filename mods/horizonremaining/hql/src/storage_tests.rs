use super::*;
use crate::storage::{self, Shown, Store};

/// A player whose storage was seen before: three ender chest pages and five backpacks.
pub fn stocked(w: f32, h: f32) -> Player {
    let mut p = Player::new(w, h, 222.0);
    // The screen is open before its menu is read.
    p.look();
    p.world.keep("storage/last.txt", "11111111-2222");
    p.world.keep("storage/11111111-2222/pages.json", "{\"pages\":[0,1,2,9,10,11,12,13]}");
    for (page, rows) in [(0, 5), (1, 5), (9, 1), (10, 3), (11, 4), (12, 5), (13, 5)] {
        let slot = |i: usize| match (i * 7 + page) % 5 {
            0 => "null".to_owned(),
            n => json::quoted(&format!("{{id:\"minecraft:{}\"}}", ["", "bow", "stone", "diamond", "egg"][n])),
        };
        let mut slots: Vec<_> = (0..rows * 9).map(slot).collect();
        if page == 1 || page == 11 {
            slots[4] = json::quoted("{id:\"minecraft:iron_sword\",name:\"hyperion\"}");
        }
        p.world.keep(&format!("storage/11111111-2222/{page}.json"), &format!("{{\"slots\":[{}]}}", slots.join(",")));
    }
    p
}
fn ran(p: &Player) -> Vec<String> {
    p.world.set.borrow().iter().filter(|s| s.0 == "run").map(|s| s.1.clone()).collect()
}

#[test]
fn the_storage_menus_are_known() {
    for (title, is) in [
        ("Storage", Some(Shown::Overview)),
        ("Ender Chest (1/9)", Some(Shown::Page(0))),
        ("Ender Chest ✦ (9/9)", Some(Shown::Page(8))),
        ("Jumbo Backpack (Slot #3)", Some(Shown::Page(11))),
        ("Greater Backpack ✦ (Slot #18)", Some(Shown::Page(26))),
        ("Ender Chest", None),
        ("Ender Chest (0/9)", None),
        ("Large Backpack (Slot #19)", None),
        ("Chest", None),
        ("Auctions Browser (1/9)", None),
        ("", None),
    ] {
        assert_eq!(storage::shown(title), is, "{title}");
    }
    let id = "01234567-89ab-4cde-8f01-23456789abcd";
    assert_eq!(storage::profile(&format!("Profile ID: {id}")), Some(id));
    for no in ["Someone: Profile ID: 09b4fae9-f7b2", "Profile ID: other/folder/x", "Profile ID: "] {
        assert_eq!(storage::profile(no), None);
    }
}

#[test]
fn the_storage_fits_every_screen() {
    for size in [[320.0, 240.0], [427.0, 240.0], [480.0, 270.0], [640.0, 360.0], [853.0, 480.0], [1280.0, 720.0]] {
        for rows in [3, 6] {
            let mut p = stocked(size[0], size[1]);
            let tall = 114.0 + rows as f32 * 18.0;
            p.window = [((size[0] - 176.0) / 2.0).floor(), ((size[1] - tall) / 2.0).floor(), 176.0, tall];
            p.ui.storage.enter_menu(&p.world, Shown::Page(12), rows * 9);
            p.look();
            let rect = p.ui.storage.rect().unwrap();
            let ends = |r: [f32; 4]| [r[0] + r[2], r[1] + r[3]];
            let holds = |a: [f32; 4], b: [f32; 4]| a[0] <= b[0] && a[1] <= b[1] && ends(a)[0] >= ends(b)[0] && ends(a)[1] >= ends(b)[1];
            assert!(holds([0.0, 0.0, size[0], size[1]], rect) && holds(rect, p.window), "{size:?} {rect:?}");
            // Wherever it is scrolled, no two slots meet and none leaves the window.
            for step in 0..12 {
                let slots = p.ui.storage.slots();
                assert_eq!(slots.len(), rows * 9 + 36);
                assert!(slots[..9].iter().all(Option::is_none) && slots[rows * 9..].iter().all(Option::is_some));
                let shown: Vec<_> = slots.iter().flatten().collect();
                for (i, a) in shown.iter().enumerate() {
                    assert!(holds(rect, [a[0] - 1.0, a[1] - 1.0, 18.0, 18.0]), "{size:?}");
                    assert!(shown[..i].iter().all(|b| !overlaps([a[0], a[1], 16.0, 16.0], [b[0], b[1], 16.0, 16.0])), "{size:?}");
                }
                p.mouse = [rect[0] + 30.0, rect[1] + 40.0];
                assert!(p.ui.wheel(&DATA, p.mouse, if step < 6 { -1.0 } else { 1.0 }));
                p.look();
            }
            // The list beside it stays, clear of it.
            if size[0] >= 400.0 {
                let list = p.ui.zones().iter().find(|z| z.1 == Action::List).expect("no list").0;
                assert!(!overlaps(list, rect), "{size:?} {list:?} {rect:?}");
            }
        }
    }
}

#[test]
fn storage_pages_open_and_the_open_one_is_the_games() {
    let mut p = stocked(640.0, 360.0);
    p.ui.storage.enter_menu(&p.world, Shown::Page(0), 54);
    let log = p.look();
    // The game's title is drawn over again.
    let [x, y] = [p.window[0] + 8.0, p.window[1] + 6.0];
    let covered = log[log.find("GAME").unwrap()..].lines().filter_map(|l| l.strip_prefix("F\t")).any(|l| {
        let n: Vec<f32> = l.split('\t').take(4).map(|n| n.parse().unwrap()).collect();
        n[0] <= x && n[1] <= y && n[0] + n[2] >= x + 24.0 && n[1] + n[3] >= y + 9.0
    });
    assert!(covered, "the game's title shows");
    p.point(|a| a == Action::Store(Store::Page(1)));
    assert!(p.click(0) && p.click(0));
    assert_eq!(ran(&p), ["enderchest 2"], "two presses at once ask once");
    p.ui.storage.enter_menu(&p.world, Shown::Page(1), 54);
    p.point(|a| a == Action::Store(Store::Page(9)));
    assert!(p.click(0));
    assert_eq!(ran(&p).last().unwrap(), "backpack 1");
    // Of a press on a slot, the open page's or the player's, the game hears; of one beside, not.
    let slots = p.ui.storage.slots();
    for n in [9, 54, 80, 89] {
        let [x, y] = slots[n].unwrap_or_else(|| panic!("slot {n} hides"));
        p.mouse = [x + 8.0, y + 8.0];
        assert!(!p.click(0) && !p.click(1), "slot {n}");
    }
    let rect = p.ui.storage.rect().unwrap();
    p.mouse = [rect[0] + 2.0, rect[1] + rect[3] - 2.0];
    assert!(p.click(0));
    // The server's own menu, and back.
    p.point(|a| a == Action::Store(Store::Plain));
    assert!(p.click(0));
    p.look();
    assert!(!p.ui.storage.on() && p.ui.storage.off());
    p.point(|a| a == Action::Store(Store::Plain));
    p.click(0);
    p.look();
    assert!(p.ui.storage.on());
}

fn shown(p: &Player) -> Vec<usize> {
    let mut pages: Vec<_> =
        p.ui.zones().iter().filter_map(|z| if let Action::Store(Store::Page(n)) = z.1 { Some(n) } else { None }).collect();
    pages.dedup();
    pages
}

#[test]
fn the_storage_search_leaves_only_pages_that_hold_it() {
    // Wide enough for the two pages to be side by side.
    for size in [[427.0, 240.0], [640.0, 360.0], [853.0, 480.0]] {
        let mut p = stocked(size[0], size[1]);
        p.ui.storage.enter_menu(&p.world, Shown::Page(0), 54);
        p.look();
        let open = p.ui.storage.slots()[9];
        assert!(open.is_some());
        p.point(|a| a == Action::Store(Store::Search));
        assert!(p.click(0) && p.ui.storage.typing(), "{size:?}");
        let list = p.ui.zones().iter().filter(|z| matches!(z.1, Action::Slot(_))).count();
        p.kind("hyperion");
        p.look();
        assert_eq!(shown(&p), [1, 11], "{size:?}");
        assert_eq!(p.ui.zones().iter().filter(|z| matches!(z.1, Action::Slot(_))).count(), list, "the list has its own box");
        // The open page has none: its slots hide too, and the player's stay.
        let slots = p.ui.storage.slots();
        assert!(slots[..54].iter().all(Option::is_none) && slots[54..].iter().all(Option::is_some));
        // A click opens one, and what is searched outlives the menus changing.
        p.point(|a| a == Action::Store(Store::Page(11)));
        assert!(p.click(0) && !p.ui.storage.typing());
        assert_eq!(ran(&p), ["backpack 3"]);
        p.world.now.set(p.world.now.get() + 900);
        p.look();
        p.ui.storage.enter_menu(&p.world, Shown::Page(11), 45);
        p.look();
        assert_eq!(shown(&p), [1]);
        assert!(p.ui.storage.slots()[9].is_some());
        // Taken out of the open page, it leaves the page where it is.
        p.ui.storage.learn(&p.world, vec![None; 36]);
        p.look();
        assert!(p.ui.storage.slots()[9].is_some());
        // Emptied, everything is back.
        p.point(|a| a == Action::Store(Store::Clear));
        assert!(p.click(0));
        p.look();
        assert!(shown(&p).len() > 1);
        p.kind("nothing like it");
        p.look();
        assert!(shown(&p).is_empty());
        // Closed for good, it starts afresh.
        p.world.now.set(p.world.now.get() + 60_000);
        p.look();
        p.ui.storage.enter_menu(&p.world, Shown::Page(0), 54);
        p.look();
        assert!(!shown(&p).is_empty() && !p.ui.storage.typing());
    }
}

#[test]
fn commands_that_open_a_page_are_known() {
    for yes in ["enderchest 1", "backpack 18", "ec", "bp 2", "storage"] {
        assert!(storage::opens(yes), "{yes}");
    }
    for no in ["warp hub", "ec now please", "backpacks", ""] {
        assert!(!storage::opens(no), "{no}");
    }
}

#[test]
fn storage_is_kept_for_each_profile() {
    let mut p = stocked(640.0, 360.0);
    p.ui.storage.enter_menu(&p.world, Shown::Page(10), 36);
    p.look();
    // Emptied by the player: written a moment later, not at once.
    p.ui.storage.learn(&p.world, vec![None; 27]);
    let file = |p: &Player, name: &str| p.world.files.borrow().get(name).cloned();
    p.ui.storage.save(&p.world, false);
    assert!(file(&p, "storage/11111111-2222/10.json").unwrap().contains("minecraft"));
    p.world.now.set(p.world.now.get() + 2000);
    p.ui.storage.save(&p.world, false);
    assert!(!file(&p, "storage/11111111-2222/10.json").unwrap().contains("minecraft"));
    // Another profile starts with nothing, and leaves the first alone.
    p.ui.storage.enter(&p.world, "99999999-8888");
    p.ui.storage.enter_menu(&p.world, Shown::Overview, 54);
    let mut ids = vec![None; 54];
    for (slot, id) in [(9, "ender_chest"), (10, "red_stained_glass_pane"), (27, "player_head"), (28, "brown_stained_glass_pane")] {
        ids[slot] = Some(format!("minecraft:{id}"));
    }
    p.ui.storage.learn_pages(&p.world, &ids);
    p.ui.storage.save(&p.world, true);
    assert_eq!(file(&p, "storage/99999999-8888/pages.json").unwrap().trim(), "{\"pages\":[0,9]}");
    assert!(file(&p, "storage/11111111-2222/pages.json").unwrap().contains("13"));
    assert_eq!(file(&p, "storage/last.txt").unwrap(), "99999999-8888");
    // An overview not filled yet forgets nothing.
    p.look();
    p.ui.storage.enter_menu(&p.world, Shown::Overview, 54);
    p.ui.storage.learn_pages(&p.world, &vec![None; 54]);
    p.look();
    assert!(p.ui.zones().iter().any(|z| z.1 == Action::Store(Store::Page(9))));
}

#[test]
fn an_overview_that_comes_in_parts_forgets_no_page() {
    let mut p = stocked(640.0, 360.0);
    p.ui.storage.enter_menu(&p.world, Shown::Overview, 54);
    let before = p.ui.storage.items().count();
    let there = |slot: usize| Some(format!("minecraft:{}", if slot < 18 { "ender_chest" } else { "player_head" }));
    let whole: Vec<_> = (0..54).map(|slot| if (9..18).contains(&slot) || (27..45).contains(&slot) { there(slot) } else { None }).collect();
    // The first rows came, the backpacks did not yet; then all is there.
    let mut part = whole.clone();
    part[18..].fill(None);
    for slots in [&part, &whole] {
        p.ui.storage.learn_pages(&p.world, slots);
        assert_eq!(p.ui.storage.items().count(), before, "what the pages hold is still known");
    }
    // One the menu says is not there goes.
    let mut less = whole;
    less[27..45].fill(Some("minecraft:gray_dye".into()));
    p.ui.storage.learn_pages(&p.world, &less);
    assert!(p.ui.storage.items().all(|(n, _)| n < 9));
}
#[test]
fn a_kept_item_tells_its_own_lines() {
    let text = |s: &str| Tag::String(s.into());
    let map = |all: Vec<(&str, Tag)>| {
        let mut map = Compound::new();
        for (key, tag) in all {
            map.insert(key.into(), tag);
        }
        map
    };
    let part = |s: &str, colour: &str, bold: i8| {
        Tag::Compound(map(vec![("text", text(s)), ("color", text(colour)), ("bold", Tag::Byte(bold))]))
    };
    let name = Tag::Compound(map(vec![
        ("text", text("")),
        ("italic", Tag::Byte(0)),
        ("color", text("gold")),
        ("bold", Tag::Byte(1)),
        ("extra", Tag::List(vec![part("Hyper", "#FE56FE", 1), part("ion", "gold", 0)].into())),
    ]));
    let patch = map(vec![("minecraft:custom_name", name), ("minecraft:lore", Tag::List(vec![part("Gear", "gray", 0)].into()))]);
    assert_eq!(stack::described(Some(&patch), "x".into()), ["§r§d§lHyper§r§6ion", "§r§7Gear"]);
    assert_eq!(stack::described(None, "Stone".into()), ["Stone"]);
}
