//! The games of the Carnival, and what comes once in a while.

use crate::carnival::{self, BOMB, Clue, FRUITS, Field, square};
use crate::years::{self, Kept};

fn texts(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|l| (*l).to_owned()).collect()
}

#[test]
fn the_shovel_is_understood() {
    assert_eq!(carnival::clue("TREASURE! There is a Durian nearby."), Some(Clue::Best(Some(8))));
    assert_eq!(carnival::clue("TREASURE! There is an Apple nearby."), Some(Clue::Best(Some(3))));
    assert_eq!(carnival::clue("ANCHOR! There are no fruits nearby!"), Some(Clue::Least(None)));
    assert_eq!(carnival::clue("MINES! There is 1 bomb hidden nearby."), Some(Clue::Bombs(1)));
    assert_eq!(carnival::clue("MINES! There are 3 bombs hidden nearby."), Some(Clue::Bombs(3)));
    assert_eq!(carnival::clue("You found a Rusty Coin!"), None);
    assert_eq!((square([-112, 72, 19]), square([-106, 72, 25]), square([-105, 72, 25]), square([-113, 72, 19])), (Some(0), Some(48), None, None));
    assert_eq!(FRUITS.iter().map(|f| f.1).sum::<usize>(), 49);
}

#[test]
fn the_field_is_guessed() {
    // The corner has three squares beside it: three bombs there are all of them.
    let mut field = Field::default();
    field.dig(0);
    field.known[0] = Some(2);
    field.hear(Clue::Bombs(3));
    let odds = field.odds();
    assert!([1, 7, 8].iter().all(|s| odds[*s][BOMB] > 0.99), "{:?}", odds[1]);
    let each: f64 = odds.iter().map(|o| o[BOMB]).sum();
    assert!((each - 10.0).abs() < 0.01, "{each}");
    let advice = field.advice(&odds).unwrap();
    assert!(![0, 1, 7, 8].contains(&advice.square) && advice.bomb < 0.4, "{advice:?}");
    // No bomb in the other corner, whose best is the Dragonfruit; two squares of the three are known.
    field.dig(48);
    field.known[48] = Some(3);
    field.hear(Clue::Bombs(0));
    field.hear(Clue::Best(Some(9)));
    field.known[47] = Some(2);
    field.known[41] = Some(2);
    let odds = field.odds();
    assert!(odds[40][9] > 0.99, "{:?}", odds[40]);
    let advice = field.advice(&odds).unwrap();
    assert_eq!((advice.square, advice.fruit), (40, 9));
    let lines = carnival::lines(&field, Some(advice), &|key| key.to_owned());
    assert!(lines[0].contains("2") && lines[1].contains("Dragonfruit") && lines.iter().any(|l| l.contains("Mango §7x7") || l.contains("Mango §7x9")), "{lines:?}");
}

#[test]
fn the_goals_and_the_shops_of_the_carnival_are_read() {
    let items = [
        ("minecraft:sand".to_owned(), texts(&["Goal", "Play 3 games of Fruit Digging.", "", "COMPLETE"])),
        ("minecraft:cod".to_owned(), texts(&["Goal", "Reach 3,000 score in a single game", "of Catch a Fish."])),
        ("minecraft:cod".to_owned(), texts(&["Goal", "Reach a 5 Catch Streak in a single", "game of Catch a Fish."])),
        ("minecraft:stone".to_owned(), texts(&["Back"])),
    ];
    let goals = carnival::goals(&items);
    assert_eq!(goals, vec![("Fruit Digging: Play 3 games".into(), true), ("Catch a Fish: Reach 3,000 score".into(), false), ("Catch a Fish: Reach a 5 Catch Streak".into(), false)]);
    assert!(carnival::reached(&goals[1].0, "- Reach 3,000 score in a single game of Catch a Fish."));
    assert!(!carnival::reached(&goals[1].0, "- Reach 3,000 score in a single game of Fruit Digging."));
    assert_eq!(carnival::goal_lines(&goals, &|k| k.to_owned()).len(), 4);
    let shop = [
        Some(texts(&["Icy Hook III", "", "Cost", "150 Carnival Tokens"])),
        Some(texts(&["Present Connoisseur I"])),
        Some(texts(&["Red Fad III", "UNLOCKED"])),
        None,
        Some(texts(&["Carnival Tokens", "Your Tokens: 1,250"])),
    ];
    let (perks, tokens) = carnival::shop("Season of Jerry", &shop).unwrap();
    assert_eq!((perks[0].1, perks[0].3, perks[1].3, perks[2].3, tokens), (2, 600, 750, 0, 1250));
    assert_eq!(carnival::shop("Large Chest", &shop), None);
}

#[test]
fn a_skin_is_found_in_what_is_written() {
    let text = crate::json::encode(format!("{{\"textures\":{{\"SKIN\":{{\"url\":\"http://textures.minecraft.net/texture/{}\"}}}}}}", FRUITS[4].3).as_bytes());
    assert_eq!(carnival::skin(format!("{{value:\"{text}\"}}").as_bytes()).as_deref(), Some(FRUITS[4].3));
    assert_eq!(carnival::skin(b"{}"), None);
}

#[test]
fn the_eggs_come_and_go() {
    // A day well within the hunt, at noon.
    let mut noon = 1_798_000_000;
    while years::hunt(noon).is_none_or(|left| !(10 * 1200..80 * 1200).contains(&left)) || crate::calendar::clock(noon) != 600 {
        noon += 200 - crate::calendar::clock(noon) % 200;
    }
    for n in 0..6 {
        let (last, next) = (years::came(n, noon, false), years::came(n, noon, true));
        assert!(last <= noon && next > noon && next - last == 2400, "{n}");
        assert_eq!(crate::calendar::clock(last), years::MEALS[n].2 * 50);
        assert!(years::waits(n, 0, noon) && !years::waits(n, noon, noon));
    }
    // Two of an hour are a day apart.
    assert_eq!(years::came(0, noon, false).abs_diff(years::came(3, noon, false)), 1200);
    assert_eq!(years::meal("HOPPITY'S HUNT You found a Chocolate Déjeuner Egg behind a tree!"), Some(4));
    assert_eq!(years::meal("You have already collected this Chocolate Lunch Egg! Try again when it respawns!"), Some(1));
    let mut kept = Kept { rabbits: [2, 5], ..Kept::default() };
    kept.eggs[0] = noon;
    let lines = years::egg_lines(&kept, noon, &|k| k.to_owned());
    assert!(lines.len() == 5 && !lines[1].starts_with("§6Breakfast §a") && lines[2].starts_with("§9Lunch §a"), "{lines:?}");
    assert!(years::spots("Hub").len() == 18 && years::spots("The Park").len() == 15 && years::spots("Jerry's Workshop").is_empty());
}

#[test]
fn only_the_eggs_that_are_there_are_marked() {
    use crate::factory::{Egg, Eggs};
    let spots = years::spots("Hub");
    let stand = |at: [i32; 3]| [f64::from(at[0]) + 0.5, f64::from(at[1]) - 1.9, f64::from(at[2]) + 0.5];
    assert_eq!(years::egg_block(stand(spots[3]), &spots), spots[3]);
    assert_eq!(years::egg_block([1000.5, 70.0, -3.5], &spots), [1000, 72, -4]);
    assert_eq!(years::egg_look("7ae6d2d31d8167bcaf95293b68a4acd872d66e751db5a34f2cbc6766a0356d0a"), Some(1));
    let mut now = 1_798_000_000;
    while crate::calendar::clock(now) != 600 {
        now += 1;
    }
    let (a, b) = (Egg { at: [0, 70, 0], look: 0, unix: now }, Egg { at: [60, 70, 0], look: 1, unix: now });
    let mut eggs = Eggs::default();
    eggs.look(vec![a.clone(), b.clone()], [0.0, 70.0, 0.0], now);
    assert_eq!(eggs.there.len(), 2);
    // Out of sight it is kept; gone from where the player stands it is not.
    eggs.look(vec![a.clone()], [0.0, 70.0, 0.0], now + 1);
    assert_eq!(eggs.there, [b.clone(), a.clone()]);
    eggs.look(vec![a.clone()], [58.0, 70.0, 0.0], now + 2);
    assert_eq!(eggs.there, [a.clone()]);
    // Taken, it still shows and is not marked again.
    eggs.take(0, [1.0, 70.0, 1.0], now + 3);
    eggs.look(vec![a.clone()], [0.0, 70.0, 0.0], now + 4);
    assert!(eggs.there.is_empty());
    // The next day another may be there.
    let next = years::egg_came(0, now + 1200) + 1;
    eggs.look(vec![Egg { unix: next, ..a }], [0.0, 70.0, 0.0], next);
    assert_eq!(eggs.there.len(), 1);
}

#[test]
fn a_run_keeps_the_scoreboard_of_hypixel() {
    use crate::board::in_run;
    let rows = |row: &str| vec!["§712/25/26 §8m147DD".to_owned(), row.to_owned()];
    assert!(in_run("", &rows(" §7⏣ §cThe Catacombs §7(M6)")) && in_run("Catacombs", &[]));
    assert!(!in_run("Dungeon Hub", &rows(" §7⏣ §cCatacombs Gate")) && !in_run("Hub", &rows("Queued: The Catacombs (F7)")));
}

#[test]
fn december_is_told_by_the_date() {
    // The first second of December 2026, the last one, and the one after.
    let first = 1_796_083_200;
    let end = first + 31 * 86_400;
    assert_eq!((years::december(first - 1), years::december(first), years::december(end - 1), years::december(end)), (None, Some(end), Some(end), None));
}

#[test]
fn the_menus_of_the_years_are_read() {
    let lines = texts(&["▶ TOP 100 - Stock of Stonks x25", "   Minimum Bid: 50,000,000 Coins", "▶ TOP 5,000 - Stock of Stonks x2", "   Minimum Bid: 1,400,002 Coins"]);
    assert_eq!(years::stonks(&lines), vec![("TOP 100".into(), 25, 2_000_000.0), ("TOP 5,000".into(), 2, 1_000_000.0)]);
    let mut menu: Vec<Option<Vec<String>>> = vec![None; 54];
    menu[4] = Some(texts(&["Bank Renovation", "City Project"]));
    menu[20] = Some(texts(&["Contribute this component!", "", "Cost", "Enchanted Coal x64", "100 Bits", "", "Click to contribute!"]));
    menu[21] = Some(texts(&["Wall", "Contribute again: 20h"]));
    menu[22] = Some(texts(&["Contribute this component!", "Enchanted Coal x64", "Project is being built!"]));
    assert_eq!(years::project(&menu), Some((vec![("Enchanted Coal".into(), 64)], vec![20], Some(0))));
    menu[20] = None;
    assert_eq!(years::project(&menu), Some((vec![], vec![], Some(72_000))));
    menu[4] = None;
    assert_eq!(years::project(&menu), None);
    let stews = years::stews(&[None, Some(texts(&["Stew", "Requires:", "Enchanted Coal x64", "", "You've already eaten this stew!"])), Some(texts(&["Stew", "Requires:", "Enchanted Coal x3", "Click to give ingredients!"]))]);
    assert_eq!(stews, vec![(1, true, vec![("Enchanted Coal".into(), 64)]), (2, false, vec![("Enchanted Coal".into(), 3)])]);
    assert_eq!(years::wanted(&texts(&["Party", "Level colors missing:", "[80] - [119] Yellow", "[480]+ Dark Red", "", "x"])), vec![[80, 119], [480, u32::MAX]]);
    assert_eq!((years::treats(&texts(&["Cost", "Fishy Treat x25"])), years::treats(&texts(&["1,200 Fishy Treats"])), years::treats(&texts(&["Coins"]))), (Some(25), Some(1200), None));
}

#[test]
fn the_orbs_and_the_balls_are_followed() {
    let one = |name: &str, n| (name.to_owned(), n);
    assert_eq!(years::orb("SHINY! You received a Shiny Token and +1,185,000 Coins from the Shiny Pig's orb!"), Some(vec![one("Coins", 1_185_000)]));
    assert_eq!(years::orb("SHINY! You received a Shiny Token, +19,500 Coins, and Harvesting VI from the Shiny Pig's orb!"), Some(vec![one("Coins", 19_500), one("Harvesting VI", 1)]));
    assert_eq!(years::orb("SHINY! You received a Shiny Token and 16x Enchanted Potato from the Shiny Pig's orb!"), Some(vec![one("Enchanted Potato", 16)]));
    assert_eq!(years::orb("SHINY! You received a Shiny Token and +1,000 Foraging XP from the Shiny Pig's orb!"), Some(vec![]));
    // Thrown up at one block a tick, slowed by a twentieth each.
    let at = |t: f64| [t * 0.1, 70.0 + t - 0.025 * t * t, -0.2 * t];
    let path: Vec<_> = (0..8).map(|t| at(f64::from(t))).collect();
    let end = years::lands(&path, 70.0).unwrap();
    assert!((end[0] - 4.0).abs() < 0.2 && (end[2] + 8.0).abs() < 0.4, "{end:?}");
    assert_eq!((years::lands(&path[..3], 70.0), years::lands(&[[0.0; 3]; 6], 0.0)), (None, None));
}

#[test]
fn the_teams_tell_colours_and_levels() {
    let string = |t: &str| [&(t.len() as u16).to_be_bytes()[..], t.as_bytes()].concat();
    let short = |t: &str| [&[t.len() as u8][..], t.as_bytes()].concat();
    // Its name; made; its title; before the name a compound, after it a plain text; how it is seen; one player.
    let mut body = [short("a1"), vec![0, 8], string("a1"), vec![10, 8], string("text"), string("["), vec![9], string("extra"), vec![10, 0, 0, 0, 1, 8], string("color"), string("yellow"), vec![8], string("text"), string("112"), vec![0, 8], string("text")].concat();
    body.extend([string("] ").as_slice(), &[0, 0], &[8], &string(" §9⛃"), &[0, 0, 1, 7, 3, 1], &short("Steve")].concat());
    let mut teams = years::Teams::default();
    // The second element of a list has its own fields: one is enough here.
    let _ = teams.read(&body);
    let mut plain = [short("b2"), vec![0, 8], string("b2"), vec![8], string("§8[§e112§8] "), vec![8], string(" §9⛃"), vec![0, 0, 0, 3, 1], short("Alex")].concat();
    assert_eq!(teams.read(&plain), Some(()));
    assert_eq!((years::level(teams.around("Alex")), teams.around("Alex").contains("§9⛃"), teams.around("Nobody")), (Some(112), true, ""));
    plain = [short("b2"), vec![4, 1], short("Alex")].concat();
    assert_eq!((teams.read(&plain), teams.around("Alex")), (Some(()), ""));
}

#[test]
fn what_the_years_know_is_kept() {
    let kept = Kept {
        given: ["Steve".to_owned(), "Alex".to_owned()].into(), jerries: [1, 2, 3, 4], jerry: 5, city: 6, stonks: 7, bid: 8, eggs: [1, 2, 3, 4, 5, 6], rabbits: [9, 8], hunt: 7, shop: 6, treats: 5, bounces: 4,
        goals: vec![("Fruit Digging: Play 3 games".into(), true)], carnival: 3,
    };
    assert_eq!(years::read(&years::write(&kept)), kept);
    assert_eq!(years::read("nonsense\neggs x"), Kept::default());
    assert_eq!((years::goal("divan's chance"), years::goal("Nothing")), (Some(24), None));
    let tip = years::wrap("one two three four", 9);
    assert_eq!(tip, vec!["one two", "three", "four"]);
}