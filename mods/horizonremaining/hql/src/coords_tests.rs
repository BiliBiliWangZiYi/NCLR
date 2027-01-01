use crate::coords::{Marks, STAYS, USUAL, block, order, place, tell};

fn heard(line: &str) -> Option<(String, [i32; 3])> {
    let mut marks = Marks::default();
    marks.hear(line, "Me_", "Hub", 0);
    marks.on("Hub").next().map(|m| (m.name.clone(), m.at))
}

#[test]
fn a_place_is_told_and_read_back() {
    assert_eq!((order("sendcoord"), order("/SendCoord ")), (Some(None), Some(None)));
    assert_eq!((order("sendcoord test"), order("sendcoord My [big] base")), (Some(Some("test".into())), Some(Some("My big base".into()))));
    assert_eq!((order("sendcoords"), order("warp hub")), (None, None));
    let at = block([92.7, 84.0, -36.2]);
    assert_eq!(at, [92, 84, -37]);
    assert_eq!(tell(None, [92, 84, 36]), "X: 92 Y: 84 Z: 36");
    assert_eq!(tell(Some("test"), [92, 84, 36]), "[test] X: 92 Y: 84 Z: 36");
    assert_eq!(place(&tell(None, at)), Some(at));
    // On a path the feet are a little under the block over it.
    assert_eq!(block([0.0, 69.9995, 0.0])[1], 70);
}

#[test]
fn the_places_players_write_are_found() {
    for said in ["X: 92 Y: 84 Z: 36", "x: 92, y: 84, z: 36", "come x:92 y:84 z:36 quick", "x92 y84 z36", "x=92, y=84, z=36.", "92 84 36", "(92, 84, 36)", "92.4 / 84.0 / 36.9", "x: 92, y: 84, z: 36 | Minos Inquisitor"] {
        assert_eq!(place(said), Some([92, 84, 36]), "{said}");
    }
    assert_eq!(place("max: 3 x: -12 y: 70 z: -30"), Some([-12, 70, -30]));
    for said in ["1 2 3", "lf 3 more 92 84 36", "x: 92 y: 84", "x: 92 y: 9000 z: 3", "selling 64 x 3 for 500", "exp: 1 y: 2 z: 3", "x", "", "é x: é", "92 84", "x: 1e9 y: 2 z: 3"] {
        assert_eq!(place(said), None, "{said}");
    }
}

#[test]
fn who_wrote_it_is_the_title() {
    let at = [92, 84, 36];
    for line in [
        "Party > [MVP+] Alex_7: X: 92 Y: 84 Z: 36",
        "Party > Alex_7: x: 92, y: 84, z: 36",
        "Guild > [VIP] Alex_7 [Elite Member]: 92 84 36",
        "Co-op > [MVP++] Alex_7: x: 92 y: 84 z: 36",
        "From [MVP+] Alex_7: x: 92 y: 84 z: 36",
        "[312] ⚔ [MVP+] Alex_7: x: 92 y: 84 z: 36",
        "[312] Alex_7 ♲: x: 92 y: 84 z: 36",
        "Alex_7: x: 92 y: 84 z: 36",
    ] {
        assert_eq!(heard(line), Some(("Alex_7".to_owned(), at)), "{line}");
    }
    for line in ["To [MVP+] Alex_7: x: 92 y: 84 z: 36", "[NPC] Rusty: x: 92 y: 84 z: 36", "A chest is near: x: 92 y: 84 z: 36", "x: 92 y: 84 z: 36", "Party > Alex_7: hello"] {
        assert_eq!(heard(line), None, "{line}");
    }
}

#[test]
fn a_title_takes_the_place_of_the_name() {
    let at = [92, 84, 36];
    assert_eq!(heard("Party > [MVP+] Alex_7: [test] X: 92 Y: 84 Z: 36"), Some(("test".to_owned(), at)));
    assert_eq!(heard("Party > Alex_7: [Base 2] X: 92 Y: 84 Z: 36"), Some(("Base 2".to_owned(), at)));
    assert_eq!(heard("Party > Alex_7: [92, 84, 36]"), Some(("Alex_7".to_owned(), at)));
    assert_eq!(heard("Party > Alex_7: [] X: 92 Y: 84 Z: 36"), Some(("Alex_7".to_owned(), at)));
    // Each corpse has its colour, and two of a kind their marks; they are in the Mineshaft.
    let mut marks = Marks::default();
    for (name, x) in [("Lapis", 0), ("Umber", 20), ("Umber", 60), ("Umber", 61)] {
        marks.hear(&format!("Party > Alex_7: {}", tell(Some(&format!("{name} Corpse")), [x, 84, 36])), "Me_", "Hub", 0);
    }
    let shown: Vec<_> = marks.on("Mineshaft").map(|m| m.label([0.0; 3]).1 & 0xFF_FFFF).collect();
    assert_eq!((shown, marks.on("Hub").count()), (vec![0x5555FF, 0xFFAA00, 0xFFAA00], 0));
    marks.settle(|at| at[0] == 0);
    assert_eq!(marks.on("Mineshaft").count(), 2);
}

#[test]
fn a_mark_stays_until_it_is_reached_or_old() {
    let mut marks = Marks::default();
    let count = |marks: &Marks, area: &str| marks.on(area).count();
    // The player's own: they stand on it, it goes when they come back.
    marks.add("Me_", [0, 70, 0], Some("Hub".into()), 0);
    marks.tick([0.5, 70.0, 0.5], "Hub", 50, STAYS[USUAL].1);
    assert_eq!((count(&marks, "Hub"), count(&marks, "The Park")), (1, 0));
    marks.tick([40.0, 70.0, 0.5], "Hub", 100, STAYS[USUAL].1);
    // The same place of another island is not it.
    marks.tick([0.5, 70.0, 0.5], "The Park", 150, STAYS[USUAL].1);
    assert_eq!(count(&marks, "Hub"), 1);
    marks.tick([1.5, 70.0, 0.5], "Hub", 200, STAYS[USUAL].1);
    assert!(!marks.any());
    // One of the party shows on every island, one of the island there only; the last one counts.
    marks.hear("Party > Alex: x: 5 y: 70 z: 5", "Me_", "Hub", 0);
    marks.hear("Party > Alex: x: 9 y: 70 z: 9", "Me_", "Hub", 1000);
    marks.hear("[12] Bob: x: 5 y: 70 z: 5", "Me_", "Hub", 1000);
    marks.hear("Party > Me_: x: 5 y: 70 z: 5", "Me_", "Hub", 1000);
    assert_eq!((count(&marks, "Hub"), count(&marks, "The Park")), (3, 1));
    let alex = marks.on("The Park").next().unwrap();
    assert_eq!(alex.at, [9, 70, 9]);
    assert_eq!(alex.label([9.5, 70.0, 109.5]).0, "Alex 100m");
    assert!(alex.shape().0.len() == 6 && alex.shape().1.len() == 13);
    marks.tick([500.0, 70.0, 0.0], "Hub", 300_999, STAYS[USUAL].1);
    assert_eq!(count(&marks, "Hub"), 3);
    marks.tick([500.0, 70.0, 0.0], "Hub", 301_000, STAYS[USUAL].1);
    assert!(!marks.any());
    (0..100).for_each(|n| marks.add(&format!("P{n}"), [n, 70, 0], None, 0));
    assert_eq!(count(&marks, "Hub"), 20);
}

#[test]
fn how_long_a_mark_stays_is_chosen() {
    for (_, stays) in STAYS {
        let mut marks = Marks::default();
        marks.add("Alex", [0, 70, 0], None, 0);
        marks.tick([500.0, 70.0, 0.0], "Hub", stays - 1, stays);
        assert!(marks.any());
        marks.tick([500.0, 70.0, 0.0], "Hub", stays, stays);
        assert!(!marks.any());
    }
    assert_eq!(STAYS[USUAL].1, 5 * 60 * 1000);
}
