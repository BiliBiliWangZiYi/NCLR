use crate::calendar::{self, EVENTS, countdown};
use crate::experiment::{Cell, Game, Mark, Table, titled};
use crate::hud::Hud;
use crate::{minion, places, trade};

fn cell(item: &str, name: &str, shines: bool) -> Option<Cell> {
    Some(Cell { item: item.into(), name: name.into(), shines })
}
/// A menu of 54 whose slot 49 says `says`.
fn menu(says: &str) -> Vec<Option<Cell>> {
    let mut all = vec![None; 54];
    all[49] = cell("clock", says, false);
    all
}

/// As a player filmed it: ten colours, two slots each.
#[test]
fn chronomatron_takes_the_note_that_comes_with_the_timer() {
    let board = |says: &str, lit: Option<&str>| {
        let mut all = menu(says);
        for (n, colour) in [(13, "lime"), (22, "lime"), (30, "green"), (39, "green"), (31, "cyan"), (40, "cyan")] {
            all[n] = cell(&format!("{colour}_stained_glass"), colour, lit == Some(colour));
        }
        all
    };
    let (shows, plays) = ("Remember the pattern!", "Timer: 4s");
    let look = |table: &mut Table, round: usize, says: &str, lit: Option<&str>| {
        table.round = round;
        table.look(Game::Chronomatron, &board(says, lit));
    };
    let (still, mut table) = (board(plays, None), Table::default());
    look(&mut table, 1, shows, None);
    look(&mut table, 1, plays, Some("green"));
    look(&mut table, 1, plays, None);
    assert_eq!(table.marks(&still), [(30, Mark::Now), (39, Mark::Now)]);
    assert!(table.click(30));
    // The button clicked shines after a dark moment, then the first note, then the new one with the timer.
    for (says, lit) in [(plays, None), (shows, None), (shows, Some("green")), (shows, None), (shows, Some("green")), (shows, None), (plays, None), (plays, Some("lime")), (plays, None)] {
        look(&mut table, 2, says, lit);
    }
    assert_eq!(table.marks(&still), [(13, Mark::Then), (22, Mark::Then), (30, Mark::Now), (39, Mark::Now)]);
    assert!(table.click(39) && !table.click(39) && table.click(13));
    // The same note twice in a row.
    for (says, lit) in [(shows, Some("lime")), (shows, None), (shows, Some("green")), (shows, None), (shows, Some("lime")), (shows, None), (plays, Some("lime")), (plays, None)] {
        look(&mut table, 3, says, lit);
    }
    assert!(table.click(30));
    assert_eq!(table.marks(&still), [(13, Mark::Twice), (22, Mark::Twice)]);
    // Clicked to its middle only, as far as is known: the round itself tells the next.
    for (says, lit) in [(shows, Some("lime")), (shows, None), (shows, Some("green")), (shows, None), (shows, Some("lime")), (shows, None), (shows, Some("lime")), (shows, None), (plays, Some("cyan")), (plays, None)] {
        look(&mut table, 4, says, lit);
    }
    assert!([30, 13, 22, 31].into_iter().all(|n| table.click(n)));
}

#[test]
fn a_chronomatron_keeps_its_colours_and_tells_its_prize() {
    let board = |says: &str, lit: Option<usize>, empty: Option<usize>| {
        let mut all = menu(says);
        for (n, colour) in [(20, "red"), (21, "blue")] {
            all[n] = cell(&format!("{colour}_stained_glass"), colour, lit == Some(n)).filter(|_| empty != Some(n));
        }
        all
    };
    let (shows, plays) = ("Remember the pattern!", "Timer: 4s");
    let mut table = Table::default();
    table.goal = 2;
    let look = |table: &mut Table, now: u64, round: usize, cells: Vec<Option<Cell>>| {
        (table.now, table.round) = (now, round);
        table.look(Game::Chronomatron, &cells);
    };
    look(&mut table, 100, 1, board(plays, Some(20), None));
    assert!(table.click(20) && table.marks(&[]).is_empty());
    look(&mut table, 300, 2, board(shows, None, None));
    look(&mut table, 900, 2, board(plays, Some(21), None));
    // The pointer holds the button that was clicked: its slot is empty, and still marked for the next.
    look(&mut table, 1000, 2, board(plays, None, Some(21)));
    assert_eq!(table.marks(&[]), [(20, Mark::Now), (21, Mark::Then)]);
    assert!(table.click(20) && table.click(21) && table.marks(&[]).is_empty());
    // No round came: the last click was lost on the way.
    look(&mut table, 2000, 2, board(plays, None, None));
    assert!(table.marks(&[]).is_empty() && !table.news());
    look(&mut table, 3100, 2, board(plays, None, None));
    assert_eq!(table.marks(&[]), [(21, Mark::Now)]);
    assert!(table.click(21) && !table.news());
    look(&mut table, 3300, 3, board(shows, None, None));
    assert!(table.news() && !table.news(), "once");
    let said = |all: &[&str]| crate::experiment::goal(&all.iter().map(|l| (*l).to_owned()).collect::<Vec<_>>());
    assert_eq!(said(&["Metaphysical Experiment", " Chain of 6: +2 Clicks", " Chain of 9: +3 Clicks"]), Some(9));
    assert_eq!(said(&["High Experiment", " Chain of 2: +1 Click", " Chain of 6: +2 Clicks"]), None);
}
#[test]
fn a_chronomatron_is_not_fooled_by_what_the_pointer_holds() {
    let board = |says: &str, lit: Option<usize>, laid: &[(usize, Option<&str>)]| {
        let mut all = menu(says);
        for (n, colour) in [(20, "red"), (21, "blue"), (22, "lime")] {
            let on = laid.iter().find(|l| l.0 == n).map_or(Some(colour), |l| l.1);
            all[n] = on.and_then(|on| cell(&format!("{on}_stained_glass"), on, lit == Some(n)));
        }
        all
    };
    let (shows, plays) = ("Remember the pattern!", "Timer: 4s");
    let mut table = Table::default();
    let look = |table: &mut Table, round: usize, cells: Vec<Option<Cell>>| {
        table.round = round;
        table.look(Game::Chronomatron, &cells);
    };
    look(&mut table, 1, board(plays, Some(20), &[]));
    assert!(table.strict(20) && !table.strict(49) && table.may(20) && !table.may(21) && table.click(20));
    assert!(!table.may(20), "the round is over");
    look(&mut table, 2, board(shows, Some(20), &[]));
    assert!(!table.may(20) && !table.may(21), "nothing is clicked while it shows");
    look(&mut table, 2, board(shows, None, &[]));
    look(&mut table, 2, board(plays, Some(21), &[]));
    look(&mut table, 2, board(plays, None, &[]));
    assert!(table.may(20) && table.click(20));
    // The red one was picked up and lies on the lime one until the server says otherwise.
    look(&mut table, 2, board(plays, None, &[(20, None), (22, Some("blue")), (21, Some("red"))]));
    assert_eq!(table.marks(&[]), [(21, Mark::Now)]);
    assert!(table.may(21) && !table.may(22) && !table.may(20));
    table.clicks(22, false);
    assert!(table.log.last().unwrap().ends_with("click on 22 lime, wanted blue (2 of 2): kept"));
}

#[test]
fn chronomatron_is_remembered_and_guarded() {
    assert_eq!(titled("Chronomatron (Grand)"), Some(Game::Chronomatron));
    assert!(titled("Chronomatron ➜ Stakes").is_none() && titled("Superpairs Rewards").is_none());
    let mut table = Table::default();
    // In the first round nothing says that the menu is showing yet, and the first note goes at once.
    let mut early = Table::default();
    let first = |says: &str, lit: bool| {
        let mut all = menu(says);
        for (n, colour) in [(20, "Red"), (21, "Blue")] {
            let on = lit && n == 21;
            all[n] = cell(&format!("{}_{}", colour.to_lowercase(), if on { "terracotta" } else { "stained_glass" }), colour, false);
        }
        all
    };
    early.look(Game::Chronomatron, &first("", true));
    early.look(Game::Chronomatron, &first("Remember the pattern!", true));
    early.look(Game::Chronomatron, &first("Timer: 5s", false));
    let shown = first("Timer: 5s", false);
    assert_eq!(early.marks(&shown), [(21, Mark::Now)]);
    // The button clicked last still shines as the next round starts: it is no note of that one.
    assert!(early.click(21));
    early.look(Game::Chronomatron, &first("Remember the pattern!", true));
    early.look(Game::Chronomatron, &first("Remember the pattern!", false));
    early.look(Game::Chronomatron, &first("Remember the pattern!", true));
    early.look(Game::Chronomatron, &first("Remember the pattern!", false));
    let mut red = first("Remember the pattern!", false);
    red[20] = cell("red_terracotta", "Red", true);
    early.look(Game::Chronomatron, &red);
    early.look(Game::Chronomatron, &shown);
    assert_eq!(early.marks(&shown), [(20, Mark::Then), (21, Mark::Now)]);
    let board = |says: &str, lit: Option<usize>| {
        let mut all = menu(says);
        for (n, colour) in [(20, "red"), (21, "blue"), (22, "lime"), (29, "red")] {
            all[n] = if lit == Some(n) { cell(&format!("{colour}_terracotta"), colour, true) } else { cell(&format!("{colour}_stained_glass"), colour, false) };
        }
        all
    };
    let play = |table: &mut Table, lights: &[usize]| {
        for &n in lights {
            table.look(Game::Chronomatron, &board("Remember the pattern!", Some(n)));
            table.look(Game::Chronomatron, &board("Remember the pattern!", Some(n)));
            table.look(Game::Chronomatron, &board("Remember the pattern!", None));
        }
        table.look(Game::Chronomatron, &board("Timer: 9s", None));
    };
    let shown = board("Timer: 9s", None);
    // The same colour twice in a row is two clicks.
    play(&mut table, &[21, 21, 20]);
    assert_eq!(table.marks(&shown), [(21, Mark::Twice)]);
    assert!(!table.click(20) && table.click(21));
    assert_eq!(table.marks(&shown), [(20, Mark::Then), (21, Mark::Now), (29, Mark::Then)]);
    // Either button of a colour will do; what is no button doesn't matter.
    assert!(table.click(21) && table.click(29) && !table.click(29));
    assert!(table.click(49) && table.click(60));
    // The next round shows it all again, and one more.
    play(&mut table, &[21, 21, 20, 22]);
    assert!([21, 21, 20, 22].iter().all(|&n| table.click(n)));
}

#[test]
fn ultrasequencer_has_its_numbers() {
    let mut table = Table::default();
    let mut all = menu("Remember the pattern!");
    for (n, name) in [(30, "1"), (12, "2"), (40, "3"), (13, "Nothing")] {
        all[n] = cell("ink_sac", name, false);
    }
    table.look(Game::Ultrasequencer, &all);
    assert!(table.marks(&all).is_empty() && table.click(40), "nothing is lost while it shows");
    let hidden = menu("Timer: 5s");
    table.look(Game::Ultrasequencer, &hidden);
    assert_eq!(table.marks(&hidden), [(30, Mark::Number(1, true)), (12, Mark::Number(2, false)), (40, Mark::Number(3, false))]);
    assert!(!table.click(12) && table.click(30) && table.click(12));
    assert_eq!(table.marks(&hidden), [(40, Mark::Number(3, true))]);
    // Joined too late to know: no click is held back.
    let mut late = Table::default();
    late.look(Game::Ultrasequencer, &hidden);
    assert!(late.click(12));
}

#[test]
fn superpairs_stay_in_sight() {
    let mut table = Table::default();
    let cover = || cell("cyan_stained_glass", "?", false);
    let mut all = menu("Clicks left: 9");
    (all[10], all[11], all[12]) = (cover(), cover(), cover());
    table.look(Game::Superpairs, &all);
    assert!(table.marks(&all).is_empty());
    for (n, name) in [(10, "+5k XP"), (11, "Growth V"), (12, "+5k XP")] {
        let mut open = all.clone();
        open[n] = cell("experience_bottle", name, false);
        table.look(Game::Superpairs, &open);
        assert!(table.marks(&open).iter().all(|m| m.0 != n), "it is seen as it is");
    }
    assert_eq!(table.marks(&all), [(10, Mark::Hidden(true)), (11, Mark::Hidden(false)), (12, Mark::Hidden(true))]);
}

#[test]
fn the_calendar_is_skyblocks() {
    // 23 December 2026, 12:00:00 UTC.
    let noon = 1_798_027_200;
    assert_eq!(noon % 3600, 0);
    let of = |key: &str| EVENTS.iter().find(|e| e.key == key).unwrap();
    assert_eq!((of("pop_auction").left(noon), of("pop_jacob").left(noon)), (55 * 60, 15 * 60));
    assert_eq!(of("pop_auction").left(noon + 3300), 3600);
    let list = calendar::coming(noon, |n| n < 2);
    assert_eq!(list, [(1, 900), (0, 3300)]);
    assert!(of("pop_jacob").starts(noon + 899, noon + 900) && !of("pop_jacob").starts(noon + 900, noon + 901));
    // The Spooky Festival is five days before the end of Autumn, twice as far as any day apart.
    let year = 446_400;
    for event in &EVENTS {
        let left = event.left(noon);
        assert!(left > 0 && left <= year && event.starts(noon + left - 1, noon + left), "{}", event.name);
        assert!(event.left(noon) % 1200 == of("pop_auction").left(noon) % 1200, "{} starts with a day", event.name);
    }
    assert_eq!((countdown(299, "j"), countdown(7500, "j"), countdown(273_600, "j")), ("04:59".into(), "2h 05m".into(), "3j 04h".into()));
}

#[test]
fn a_minion_gives_the_experience_of_its_items() {
    let given = minion::gives([("WHEAT", 640.0), ("ENCHANTED_SEEDS", 2.0), ("LOG:2", 10.0), ("RAW_FISH:1", 10.0), ("SKYBLOCK_MENU", 1.0)].into_iter());
    assert_eq!(given.len(), 3);
    assert_eq!((given[0].0, given[0].1.round()), ("Farming", 160.0));
    assert_eq!((given[1].0, given[1].1.round(), given[2].0), ("Fishing", 7.0, "Foraging"));
    assert_eq!((0..54).filter(|&n| minion::holds(n)).count(), 15);
    assert!(minion::holds(21) && !minion::holds(19) && !minion::holds(48));
}

#[test]
fn a_trade_has_two_sides() {
    assert_eq!(trade::with("You                  Someone"), Some("Someone"));
    assert!(trade::with("Your Skills").is_none() && trade::with("You").is_none());
    assert_eq!((trade::side(0), trade::side(30), trade::side(4), trade::side(8), trade::side(36)), (Some(0), Some(0), None, Some(1), None));
    assert_eq!((trade::coins("1.5M coins"), trade::coins("250k coins"), trade::coins("1,000 coins")), (Some(1_500_000.0), Some(250_000.0), Some(1000.0)));
    assert_eq!(trade::coins("Coins Talisman"), None);
}

#[test]
fn the_worn_set_is_the_one_marked() {
    let line = |text: &str| vec![text.to_owned()];
    let mut menu: Vec<Vec<String>> = vec![Vec::new(); 54];
    (menu[36], menu[37], menu[38]) = (line("§cSlot 1: Empty"), line("§aSlot 2: Equipped"), line("§7Slot 3: Ready"));
    assert_eq!(places::worn_set(&menu), Some(1));
    menu[37] = vec!["§7Slot 2".into(), "§eClick to unequip this set!".into()];
    assert_eq!(places::worn_set(&menu), Some(1));
    menu[37] = line("§7Slot 2: Not Equipped");
    assert_eq!(places::worn_set(&menu), None);
    // The sets that wait speak of being equipped too.
    let waits = |n: usize| vec![format!("§7Slot {n}: §eReady"), "§7This equipment set is ready to be equipped.".into(), "§eClick to equip this set!".into(), "minecraft:pink_dye".into()];
    (0..9).for_each(|n| menu[36 + n] = waits(n + 1));
    assert_eq!(places::worn_set(&menu), None);
    menu[40] = vec!["§7Slot 5: §aEquipped".into(), "§eClick to unequip this set!".into(), "minecraft:lime_dye".into()];
    assert_eq!(places::worn_set(&menu), Some(4));
    menu[40] = line("minecraft:lime_dye");
    assert_eq!(places::worn_set(&menu), Some(4));
}

#[test]
fn an_event_is_announced_once_as_it_starts() {
    let (mut hud, say) = (Hud::default(), |key: &str| key.to_owned());
    // Jacob's contest, fifteen minutes past the hour; the Cult comes on this day too.
    let start = 1_798_027_200 + 900;
    hud.watch(start - 1, 0, &|_| true, &say);
    assert!(!hud.rings);
    hud.watch(start + 1, 2000, &|key| !["pop_jacob", "pop_cult"].contains(&key), &say);
    assert!(!hud.rings, "not wanted");
    let mut hud = Hud::default();
    hud.watch(start - 1, 0, &|_| true, &say);
    hud.watch(start + 1, 2000, &|_| true, &say);
    assert!(std::mem::take(&mut hud.rings));
    hud.watch(start + 2, 3000, &|_| true, &say);
    assert!(!hud.rings);
}

#[test]
fn the_bobber_says_when() {
    use crate::fishing::{bites, ours};
    assert!(bites("!!!") && bites(" !!! "));
    assert!(!["2.3", "!", "Sea Walker", ""].iter().any(|name| bites(name)), "no countdown any more");
    let bobber = [10.5, 64.0, -3.5];
    assert!(ours([10.4, 64.6, -3.3], bobber) && !ours([12.0, 64.0, -3.5], bobber) && !ours([10.5, 70.0, -3.5], bobber));
}

#[test]
fn a_server_answers_for_the_profiles() {
    let mut p = super::Player::new(640.0, 360.0, 166.0);
    crate::ui::World::keep(&p.world, crate::profile::SERVER_FILE, "https://hql.example/ \n");
    p.ui.show_profile(&p.world, "Someone");
    let number = p.ui.viewer.question();
    assert_eq!(p.world.set.borrow().last().unwrap().1, format!("https://hql.example/pv?name=Someone {number}"));
    assert!(p.world.files.borrow().get(crate::profile::ASK).is_none(), "the program isn't asked too");
    let said = |text: &str| crate::json::Json::parse(text);
    p.ui.viewer.hear(number - 1, said(r#"{"error":"player"}"#));
    assert!(p.look().contains("Lecture du profil"), "an older question's");
    p.ui.viewer.hear(number, said(r#"{"name":"Someone","profiles":[{"name":"Mango","mode":"","selected":true,"bank":5,"member":{},"items":{}}]}"#));
    assert!(p.look().contains("Mango"));
    p.ui.show_profile(&p.world, "Someone");
    p.ui.viewer.hear(p.ui.viewer.question(), None);
    assert!(p.look().contains("Le serveur du /pv ne répond pas"));
}

#[test]
fn what_comes_and_goes_is_told_for_ten_seconds() {
    let mut hud = Hud::default();
    let bag = |all: &[(&str, i64)]| all.iter().map(|(n, c)| ((*n).to_owned(), *c)).collect();
    hud.carry(bag(&[("§fCobblestone", 10), ("§6Terminator", 1)]), 1000);
    assert!(hud.moves().is_empty(), "what was there already is no news");
    hud.carry(bag(&[("§fCobblestone", 14), ("§6Terminator", 1)]), 1100);
    hud.carry(bag(&[("§fCobblestone", 20)]), 1200);
    assert_eq!(hud.moves(), ["§a+10 §fCobblestone", "§c-1 §6Terminator"]);
    hud.expire(11_250);
    assert!(hud.moves().is_empty());
    // Another server empties the inventory and fills it again.
    hud.carry(bag(&[]), 20_000);
    hud.carry(bag(&[("§fCobblestone", 20)]), 20_500);
    hud.carry(bag(&[("§fCobblestone", 20), ("§6Terminator", 1)]), 21_000);
    assert!(hud.moves().is_empty());
    hud.carry(bag(&[("§fCobblestone", 21), ("§6Terminator", 1)]), 25_000);
    assert_eq!(hud.moves(), ["§a+1 §fCobblestone"]);
    // Thrown and picked up again, both are told; only passing through the pointer, neither.
    hud.carry(bag(&[("§fCobblestone", 21)]), 40_000);
    hud.expire(40_000);
    hud.carry(bag(&[("§fCobblestone", 21), ("§6Terminator", 1)]), 42_500);
    assert_eq!(hud.moves(), ["§c-1 §6Terminator", "§a+1 §6Terminator"]);
    hud.carry(bag(&[("§fCobblestone", 1), ("§6Terminator", 1)]), 60_000);
    hud.expire(60_000);
    hud.carry(bag(&[("§fCobblestone", 21), ("§6Terminator", 1)]), 60_250);
    assert!(hud.moves().is_empty());
}
