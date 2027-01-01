//! The player's own shortcuts.

use super::*;
use crate::settings::SHORT;
use crate::shortcuts::{self, Edit, Shortcut};

/// One test for all of it: there is one list for the whole game.
#[test]
fn a_command_has_its_shortcut_and_its_key() {
    let mut p = Player::new(640.0, 360.0, 166.0);
    let tick = |p: &Player| shortcuts::follow(&p.world, &|key| (key == "key.keyboard.q").then(|| "A".to_owned()));
    tick(&p);
    assert!(shortcuts::all().is_empty(), "nothing is there at first");
    p.look();
    p.point(|a| a == Action::Settings);
    p.click(0);
    p.ui.menu.pick(SHORT);
    p.point(|a| a == Action::Short(Edit::Add));
    assert!(p.click(0));
    // Written at once, the slash or not; then the shorter one.
    p.kind("/warp garden");
    assert!(p.key("tab", false, None));
    p.kind("/g x");
    assert!(p.key("enter", false, None) && p.ui.covers());
    assert_eq!((shortcuts::stands("GX"), shortcuts::stands("/gx a  b")), (Some("warp garden".into()), Some("warp garden a  b".into())));
    assert_eq!((shortcuts::stands("g"), shortcuts::stands("hql")), (None, None));
    // Its key, with what is held; on another keyboard it has another name.
    p.point(|a| a == Action::Short(Edit::Key(0)));
    assert!(p.click(0) && p.look().contains("> ... <"));
    assert!(p.key("left.control", true, None) && p.look().contains("> ... <"));
    assert!(p.key("q", true, None) && p.ui.covers());
    tick(&p);
    assert!(p.look().contains("Ctrl+A"));
    assert_eq!((shortcuts::pressed("key.keyboard.q", 2), shortcuts::pressed("key.keyboard.q", 0)), (Some("warp garden".into()), None));
    assert!(shortcuts::keyed(2) && !shortcuts::keyed(0));
    // A second one takes the key.
    p.point(|a| a == Action::Short(Edit::Add));
    p.click(0);
    p.kind("pets");
    p.point(|a| a == Action::Short(Edit::Key(0)));
    assert!(p.click(0) && p.key("q", true, None));
    assert_eq!(shortcuts::pressed("key.keyboard.q", 2), Some("pets".into()));
    tick(&p);
    hud_tests::picture("hql-set-short", &p.look());
    // Kept, and read again the same.
    let kept = p.world.load("shortcuts.txt").unwrap();
    let bare: Vec<_> = shortcuts::all().into_iter().map(|s| Shortcut { label: String::new(), ..s }).collect();
    assert_eq!((shortcuts::read(&kept), bare.len()), (bare, 2));
    // The warps there are already have their own list, to its end.
    let own = p.mouse;
    p.point(|a| a == Action::Short(Edit::Warps(true)));
    p.click(0);
    let log = p.look();
    assert!(log.contains("\t/dh\n") && log.contains("\t/warp dungeon_hub\n") && !log.contains("\tpets\n"));
    hud_tests::picture("hql-set-warps", &log);
    (0..100).for_each(|_| assert!(p.ui.wheel(&super::DATA, own, -1.0)));
    p.look();
    let last = crate::WARPS.last().unwrap();
    assert!(p.look().contains(&format!("\t/warp {last}\n")));
    (0..100).for_each(|_| assert!(p.ui.wheel(&super::DATA, own, 1.0)));
    p.point(|a| a == Action::Short(Edit::Warps(false)));
    p.click(0);
    p.point(|a| a == Action::Short(Edit::Key(0)));
    // The right button takes the key away, the cross all of it.
    assert!(p.click(1) && shortcuts::pressed("key.keyboard.q", 2).is_none());
    for _ in 0..2 {
        p.point(|a| a == Action::Short(Edit::Remove(0)));
        p.click(0);
    }
    assert!(shortcuts::all().is_empty() && p.key("escape", false, None) && !p.ui.covers());
    use crate::{Show, opens};
    assert_eq!((opens("hql shortcut"), crate::whom("hql shortcut")), (Some(Show::Shortcuts), String::new()));
}
