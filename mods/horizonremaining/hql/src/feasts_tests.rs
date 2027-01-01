//! The events of the year, and the experimentation table.

use crate::feasts::{self, Kept, Reward};
use crate::haul::{Hauls, Kind, RUNS, XP};

fn texts(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|l| (*l).to_owned()).collect()
}

#[test]
fn the_table_tells_its_rewards() {
    let item = |name: &str| Some(Reward::Goods(name.into()));
    assert_eq!(feasts::reward(" +141k Enchanting Exp"), Some(Reward::Xp(141_000)));
    assert_eq!(feasts::reward(" +1.2M Enchanting Exp"), Some(Reward::Xp(1_200_000)));
    assert_eq!(feasts::reward(" +2,500 Enchanting Exp"), Some(Reward::Xp(2500)));
    assert_eq!(feasts::reward(" +Smite VII"), item("Enchanted Book (Smite VII)"));
    assert_eq!(feasts::reward(" +Titanic Experience Bottle"), item("Titanic Experience Bottle"));
    assert_eq!(feasts::reward(" +[Lvl 1] Guardian"), item("Guardian"));
    assert_eq!((feasts::reward("Hello"), feasts::reward(" +3 Superpairs clicks")), (None, None));
}

#[test]
fn the_player_list_tells_the_event() {
    let tab = texts(&["Info", "§6Event: §fMining Fiesta", " Ends In: §b1h 12m", ""]);
    assert_eq!(feasts::running(&tab), Some(("Mining Fiesta".into(), false, "1h 12m".into())));
    assert_eq!(feasts::running(&texts(&["Event: Spooky Festival", " Starts In: 5m"])), Some(("Spooky Festival".into(), true, "5m".into())));
    assert_eq!((feasts::running(&texts(&["Event: None"])), feasts::running(&[])), (None, None));
}

#[test]
fn the_ice_and_the_menus_are_read() {
    assert_eq!(feasts::treasure("FROZEN TREASURE! You found Packed Ice!"), Some(("Packed Ice".into(), 32)));
    assert_eq!(feasts::treasure("FROZEN TREASURE! You found Red Gift!"), Some(("Red Gift".into(), 1)));
    let mut menu: Vec<Option<Vec<String>>> = vec![None; 54];
    for (at, crop) in [(11, "Wheat"), (12, "Carrot"), (14, "Cactus"), (15, "Nether Wart")] {
        menu[at] = Some(texts(&[crop]));
    }
    menu[30] = Some(texts(&["Pumpkin", "Will be in-season in 20h!"]));
    menu[31] = Some(texts(&["Potato", "Out of season until the next Feast!"]));
    let (crops, left) = feasts::in_season(&menu).unwrap();
    assert_eq!((crops.len(), left), (4, Some(72_000)));
    menu[11] = None;
    assert_eq!(feasts::in_season(&menu), None);
    let card = [Some(texts(&["Fisher", "Personal Goal", "", "Catch a fish", "", "GOAL REACHED"])), None, Some(texts(&["Miner", "Personal Goal"])), Some(texts(&["All together", "Community Goal"]))];
    let goals = feasts::card(&card);
    assert_eq!(goals, vec![("Fisher".into(), true), ("Miner".into(), false)]);
    let lines = feasts::goals(&goals);
    assert!(lines[0].contains("(1/2)") && lines[1].contains("Miner") && lines.len() == 2);
}

#[test]
fn what_is_known_is_kept() {
    let kept = Kept { dry: 9, dry_xp: 4_200_000, ticket: 20_000, cake: 470, gifts: Some(214), jyrre: 99, crops: texts(&["Wheat", "Nether Wart"]), season: 77, goals: vec![("Ink Sac Collector".into(), true), ("Fisher".into(), false)], card: 5 };
    assert_eq!(feasts::read(&feasts::write(&kept)), kept);
    assert_eq!(feasts::read("nonsense\ngifts x"), Kept { gifts: Some(0), ..Kept::default() });
}

#[test]
fn a_month_ends_when_the_next_begins() {
    let now = 1_798_000_000;
    let end = crate::calendar::month_ends(now);
    assert!(end > now && end - now <= 31 * 1200);
    assert_ne!(crate::calendar::day(end) / 31, crate::calendar::day(end - 1) / 31);
}

#[test]
fn the_experience_of_the_table_shows() {
    let mut hauls = Hauls::default();
    hauls.add(Kind::Table, RUNS, 2, 1000);
    hauls.add(Kind::Table, XP, 282_000, 1000);
    let lines = hauls.lines(Kind::Table, true, &Default::default(), &crate::DATA, &|key| key.to_owned());
    assert!(lines.iter().any(|l| l.contains("Enchanting XP") && l.contains("282")), "{lines:?}");
}