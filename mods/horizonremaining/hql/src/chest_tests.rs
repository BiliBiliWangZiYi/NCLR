use super::hud_tests::picture;
use super::{DATA, Player, Screen};
use crate::chest::Chest;
use crate::finder::Thing;
use crate::paint::Painter;
use crate::price::News;

fn thing(name: &str, second: &str, count: f64, each: f64) -> Thing {
    Thing::new(&DATA, None, None, vec![name.to_owned(), second.to_owned()], count, each)
}
fn drawn(p: &Player, chest: &mut Chest, taken: &[[f32; 4]], long: f32) -> String {
    let mut draw = Screen { clips: Vec::new(), size: p.size, log: "B\n".into() };
    let mut zones = Vec::<([f32; 4], ())>::new();
    let mut painter = Painter { draw: &mut draw, mouse: [0.0; 2], zones: &mut zones, plain: false };
    painter.framed(p.window, crate::paint::ORANGE, crate::paint::WINDOW);
    painter.text("Large Chest", p.window[0] + 8.0, p.window[1] + 6.0, crate::paint::PEACH);
    chest.draw_total(&mut painter, p.window, long);
    chest.draw_rows(&mut painter, &p.world, p.window, taken);
    draw.log
}
/// Where a text was written.
fn at(log: &str, text: &str) -> [f32; 2] {
    let line = log.lines().find(|l| l.ends_with(&format!("\t{text}"))).unwrap_or_else(|| panic!("no {text} in {log}"));
    let mut parts = line.split('\t').skip(1).map(|n| n.parse().unwrap());
    [parts.next().unwrap(), parts.next().unwrap()]
}

#[test]
fn a_chest_tells_its_items_the_dearest_first() {
    let p = Player::new(640.0, 360.0, 222.0);
    let mut chest = Chest::default();
    assert!(chest.looks("a".into(), 1000) && !chest.looks("a".into(), 1100) && chest.looks("a".into(), 1300));
    let things = || vec![
        thing("§9Enchanted Diamond", "", 64.0, 1_300.0),
        thing("§6Hyperion", "", 1.0, 812_000_000.0),
        thing("§9Enchanted Diamond", "", 32.0, 1_300.0),
        thing("§fEnchanted Book", "§9Sharpness VII", 1.0, 4_500_000.0),
        thing("§fEnchanted Book", "§9Growth VI", 1.0, 2_100_000.0),
        thing("§fNobody Knows", "", 3.0, 0.0),
    ];
    chest.learn(things(), true);
    assert_eq!(chest.total, Some(818_724_800.0));
    let log = drawn(&p, &mut chest, &[], 60.0);
    let tops: Vec<_> = ["Hyperion", "Sharpness VII", "Growth VI", "Enchanted Diamond", "Nobody Knows", "Total"].iter().map(|n| at(&log, n)[1]).collect();
    assert!(tops.is_sorted() && log.contains("\tx96"), "{log}");
    assert_eq!(at(&log, "819M Coins")[1], p.window[1] + 6.0);
    assert!(at(&log, "Hyperion")[0] < p.window[0] && at(&log, "819M Coins")[0] > p.window[0] + 80.0);
    picture("hql-chest", &log);
    // A long title leaves no room beside it.
    assert!(at(&drawn(&p, &mut chest, &[], 130.0), "819M Coins")[1] < p.window[1]);
    // Beside the player's own buttons, not over them.
    let near = [p.window[0] - 20.0, p.window[1] + 100.0, 18.0, 18.0];
    let log = drawn(&p, &mut chest, &[near], 60.0);
    assert!(at(&log, "?")[0] < near[0]);
    // The storage and the vault tell the whole alone.
    chest.learn(things(), false);
    let log = drawn(&p, &mut chest, &[], 60.0);
    assert!(log.contains("819M Coins") && !log.contains("Hyperion"));
    chest.leave();
    assert!(chest.total.is_none());
}

#[test]
fn a_full_chest_scrolls() {
    for size in [[640.0, 360.0], [427.0, 240.0], [960.0, 540.0]] {
        let p = Player::new(size[0], size[1], 222.0);
        let mut chest = Chest::default();
        chest.looks("a".into(), 1000);
        chest.learn((0..54).map(|n| thing(&format!("§5Something With A Long Name {n}."), "", 64.0, f64::from(1000 - n) * 1e4)).collect(), true);
        let log = drawn(&p, &mut chest, &[], 60.0);
        picture(&format!("hql-chest-{}", size[0]), &log);
        let rows = |log: &str| log.lines().filter(|l| l.contains("\tx64")).count();
        assert!(rows(&log) >= 15);
        for line in log.lines().filter(|l| l.starts_with('T')) {
            let place: Vec<f32> = line.split('\t').skip(1).take(2).map(|n| n.parse().unwrap()).collect();
            assert!(place[0] >= 0.0 && place[1] >= 0.0 && place[1] + 8.0 <= size[1], "{line}");
        }
        let total = at(&log, "Total");
        assert!(!chest.wheel([size[0] - 5.0, total[1]], -1.0));
        (0..30).for_each(|_| assert!(chest.wheel([total[0] + 5.0, total[1] - 20.0], -1.0)));
        let end = drawn(&p, &mut chest, &[], 60.0);
        assert!(end.contains("/54") && rows(&end) == rows(&log) && end != log);
    }
}

#[test]
fn the_storage_tells_what_each_page_is_worth() {
    let mut p = super::storage_tests::stocked(853.0, 480.0);
    crate::ui::World::keep(&p.world, "storage/11111111-2222/1.json", "{\"slots\":[\"Hyperion|1|812000000\",null,\"Diamond|64|100\"]}");
    p.ui.storage.enter_menu(&p.world, crate::storage::Shown::Page(0), 54);
    p.ui.storage.values = true;
    assert!(!p.look().contains("Coins"), "no price came yet");
    p.ui.prices.learn(News::Bins([("X".to_owned(), 1.0)].into()));
    p.look();
    let log = p.look();
    assert_eq!(at(&log, "812M Coins")[1], at(&log, "Ender Chest 2")[1]);
    assert!(at(&log, "812M Coins")[0] > at(&log, "Ender Chest 2")[0] + 80.0);
    picture("hql-storage-value", &log);
    p.ui.storage.values = false;
    assert!(!p.look().contains("Coins"));
}
