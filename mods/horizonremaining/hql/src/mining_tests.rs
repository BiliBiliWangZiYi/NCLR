//! The mines: the trackers, the Crystal Hollows, the commissions, the fossils and the pickaxe.

use super::*;
use crate::cracks::{self, Dig, Flow};
use crate::dwarven::{self, Kings};
use crate::fossil::{self, Tile};
use crate::haul::{self, Hauls, Kind, Loot, RUNS};
use crate::hollows::{self, Chests, Compass, Crystals, Detector, Fate, Filter, Hollows, PLACES, Region, State, View, Wish};
use crate::price::Prices;
use crate::routes::{self, Order, Routes};
use crate::{digs, hotm};

fn world() -> Fake {
    Player::new(640.0, 360.0, 166.0).world
}
fn bar() -> String {
    "▬".repeat(64)
}
const NEAR: f64 = 0.01;

#[test]
fn powder_chests_are_counted() {
    let world = world();
    let (mut hauls, mut loot) = (Hauls::default(), Loot::default());
    hauls.at(&world, "mining.json".into());
    let chest = [bar(), "  CHEST LOCKPICKED ".into(), String::new(), "  REWARDS".into(), "    Gemstone Powder x1,234".into(), "    ❈ Rough Amethyst Gemstone x24".into(), "    Treasurite".into(), bar()];
    for n in 0..3_u64 {
        chest.iter().for_each(|line| loot.hear(line, &mut hauls, false, 1000 + n * 40_000));
        // After the end nothing more is loot.
        loot.hear("    Oil Barrel x5", &mut hauls, false, 1100 + n * 40_000);
    }
    assert_eq!(hauls.count(Kind::Powder, false, RUNS), 3);
    assert_eq!(hauls.count(Kind::Powder, false, "Gemstone Powder"), 3702);
    assert_eq!(hauls.count(Kind::Powder, false, "Rough Amethyst Gemstone"), 72);
    assert_eq!(hauls.count(Kind::Powder, false, "Oil Barrel"), 0);
    loot.hear("COMPACT! You found an Enchanted Hard Stone!", &mut hauls, false, 90_000);
    loot.hear("COMPACT! You found an Enchanted Hard Stone!", &mut hauls, false, 900_000);
    assert_eq!(hauls.count(Kind::Powder, false, "Enchanted Hard Stone"), 1);
    // Kept, and read again for this profile alone.
    hauls.save(&world, 1_000_000);
    let mut again = Hauls::default();
    again.at(&world, "mining.json".into());
    assert_eq!((again.count(Kind::Powder, true, RUNS), again.count(Kind::Powder, false, RUNS)), (3, 0));
    again.at(&world, "other.json".into());
    assert_eq!(again.count(Kind::Powder, true, RUNS), 0);
}

#[test]
fn every_loot_has_a_price() {
    for name in ["☘ Flawless Jade Gemstone", "Fine Ruby Gemstone", "Diamond Essence", "Goblin Egg", "Green Goblin Egg", "Treasurite", "Jungle Heart", "Oil Barrel", "Sludge Juice", "Ascension Rope", "Pickonimbus 2000", "Prehistoric Egg", "Yoggie", "Suspicious Scrap", "Jungle Key", "Precursor Apparatus", "Tungsten Key", "Umber Key", "Skeleton Key", "Control Switch", "Electron Transmitter", "FTX 3070", "Robotron Reflector", "Superlite Motor", "Synthetic Heart", "Enchanted Hard Stone", "Helix Fossil", "Tusk Fossil"] {
        assert!(haul::id(&DATA, name).is_some(), "{name} is unknown");
    }
    assert_eq!(haul::id(&DATA, "☘ Flawless Jade Gemstone").as_deref(), Some("FLAWLESS_JADE_GEM"));
}

#[test]
fn a_run_of_the_nucleus_costs_its_key() {
    let world = world();
    let (mut hauls, mut loot) = (Hauls::default(), Loot::default());
    for line in ["  CRYSTAL NUCLEUS LOOT BUNDLE", "    Flawless Jade Gemstone x2", &bar()] {
        loot.hear(line, &mut hauls, true, 1000);
    }
    assert_eq!((hauls.count(Kind::Nucleus, false, RUNS), hauls.count(Kind::Nucleus, false, "-Jungle Key"), hauls.count(Kind::Nucleus, false, "-Precursor Apparatus"), hauls.count(Kind::Nucleus, false, "-FTX 3070")), (1, 1, 1, 0));
    let lines = hauls.lines(Kind::Nucleus, false, &Prices::default(), &DATA, &|key| world.say(key));
    assert!(lines[0].contains("Crystal Nucleus") && lines.iter().any(|l| plain(l) == "2x Flawless Jade Gemstone"), "{lines:?}");
    // A corpse takes its key, which the perk may save.
    loot.hear("  UMBER CORPSE LOOT!", &mut hauls, false, 5000);
    loot.hear("    Glacite Powder x500", &mut hauls, false, 5000);
    assert_eq!(hauls.count(Kind::Corpses, false, "-Umber Key"), 1);
    loot.hear("  LUCKY! Your Resourceful perk saved your key from being consumed!", &mut hauls, false, 5001);
    assert_eq!(hauls.count(Kind::Corpses, false, "-Umber Key"), 0);
    loot.hear("PRISTINE! You found ☘ Flawed Jade Gemstone x20!", &mut hauls, false, 6000);
    assert_eq!(hauls.count(Kind::Gems, false, "Flawed Jade Gemstone"), 20);
    loot.hear("MONOLITH! You found a mysterious Dark Monolith and were rewarded 2,500 Coins and 1,000 ᠅ Mithril Powder!", &mut hauls, false, 7000);
    assert_eq!((hauls.count(Kind::Monolith, false, "Coins"), hauls.count(Kind::Monolith, false, "Mithril Powder")), (2500, 1000));
}

/// Beside each item of a corpse its price, and below what is left once the key is paid.
#[test]
fn a_corpse_tells_its_profit() {
    let prices = price_tests::prices();
    assert_eq!(haul::priced(&DATA, &prices, "    ☘ Flawless Ruby Gemstone x2").as_deref(), Some("§8- §62M Coins"));
    assert_eq!(haul::priced(&DATA, &prices, "    Glacite Powder x500"), None);
    assert_eq!(haul::priced(&DATA, &prices, "  REWARDS"), None);
    assert_eq!(haul::opened("LAPIS CORPSE LOOT!"), Some(0));
    let (mut hauls, mut loot) = (Hauls::default(), Loot::default());
    for line in ["  VANGUARD CORPSE LOOT!", "", "  REWARDS", "    ☘ Flawless Ruby Gemstone x2", "    Glacite Powder x500"] {
        loot.hear(line, &mut hauls, false, 5000);
        assert!(loot.corpse() && loot.closed(5010).is_none());
    }
    loot.hear(&bar(), &mut hauls, false, 5020);
    assert!(!loot.corpse() && loot.closed(5100).is_none(), "the key may still be saved");
    let corpse = loot.closed(5500).unwrap();
    assert!(corpse.profit(&DATA, &prices, "key").starts_with("§eProfit Vanguard Corpse§7: §62M Coins"), "{}", corpse.profit(&DATA, &prices, "key"));
    assert!(loot.closed(9000).is_none(), "told once");
    for name in ["Enchanted Book (Ice Cold I)", "Umber Plate", "Tungsten Plate", "Refined Umber", "Refined Tungsten", "Refined Mineral", "Glacite Jewel", "Enchanted Glacite", "Enchanted Umber", "Enchanted Tungsten", "Dwarven O's Metallic Minis", "Mithril Plate", "Frostbitten Dye", "Shattered Locket", "Fine Onyx Gemstone", "Flawless Citrine Gemstone", "Blue Goblin Egg", "Bejeweled Handle", "Opal Crystal", "Suspicious Scrap", "Umber Key", "Tungsten Key"] {
        println!("corpse item {name}: {:?}", haul::id(&DATA, name));
    }
}

#[test]
fn places_are_told_and_heard() {
    let which = |line: &str| hollows::told(line).map(|(n, at)| (PLACES[n].name, at));
    assert_eq!(which("[MVP+] Bob: Jungle Temple: 300, 80, 310"), Some(("Jungle Temple", [300, 80, 310])));
    assert_eq!(which("[234] Bob: khazad 612 45 700"), Some(("Khazad-dûm", [612, 45, 700])));
    assert_eq!(which("Bob: goblin queens den x: 300, y: 90, z: 700"), Some(("Goblin Queen's Den", [300, 90, 700])));
    assert_eq!(which("Bob: king at 400, 100, 650 !"), Some(("King Yolkar", [400, 100, 650])));
    for none in ["Bob: temple?", "Bob: the king has 100 200 300 coins and 5", "Bob: temple 10, 80, 310", "[NPC] King Yolkar: 300 90 300 temple", "Bob: lol 300 90 300"] {
        assert!(!which(none).is_some_and(|w| w.0 != "King Yolkar"), "{none}");
    }
    // What HQL writes is what it reads.
    for n in 0..PLACES.len() {
        assert_eq!(hollows::told(&format!("Bob: {}", hollows::tell(n, [345, 67, 456]))), Some((n, [345, 67, 456])));
    }
    assert_eq!(hollows::place("⏣ Goblin Queen's Den"), Some(2));
    assert_eq!(hollows::speaks("[NPC] Kalhuiki Door Guardian: hello"), Some(0));
    // Each lobby has its own.
    let mut all = Hollows::default();
    assert!(all.find(0, [300, 80, 300]));
    all.enter("m1A");
    assert!(all.all().len() == 1 && !all.find(0, [310, 80, 300]));
    all.enter("m2B");
    assert!(all.all().is_empty());
    all.enter("m1A");
    assert_eq!(all.all().len(), 1);
}

#[test]
fn the_mark_goes_on_the_crystal() {
    use crate::hollows::Sure;
    let mut all = Hollows::default();
    all.enter("m1A");
    all.find(0, [300, 80, 300]);
    all.find(5, [400, 80, 300]);
    let at = |all: &Hollows, n: usize| all.mark(&all.all()[n]);
    assert_eq!(at(&all, 0), [300, 80, 300], "in the middle until it is known");
    all.gem(0, [320, 90, 310], Sure::Taken);
    all.gem(0, [330, 95, 310], Sure::Seen);
    all.gem(0, [340, 90, 310], Sure::Compass);
    all.gem(5, [410, 80, 310], Sure::Seen);
    assert_eq!((at(&all, 0), at(&all, 1)), ([330, 95, 310], [400, 80, 300]), "a grotto has none");
    // The square of the map stays on the middle; another lobby has its own.
    assert_eq!(all.all()[0].at, [300, 80, 300]);
    all.enter("m2B");
    all.find(0, [350, 80, 350]);
    all.gem(0, [513, 106, 513], Sure::Seen);
    assert_eq!(at(&all, 0), [350, 80, 350]);
    let homes = ["Jade Crystal", "AMBER_CRYSTAL", "Amethyst Crystal", "Sapphire Crystal", "Topaz Crystal", "Jade Gemstone"].map(|n| hollows::crystal(n).map(|n| PLACES[n].name));
    assert_eq!(homes, [Some("Mines of Divan"), Some("Goblin Queen's Den"), Some("Jungle Temple"), Some("Lost Precursor City"), Some("Khazad-dûm"), None]);
}

#[test]
fn a_structure_is_as_large_as_it_was_walked() {
    let mut rooms = crate::rooms::Rooms::default();
    let mut now = 0;
    let mut walk = |rooms: &mut crate::rooms::Rooms, inside, x, z| {
        now += 250;
        let inside = rooms.trust(inside, [x, 80, z], now);
        rooms.walk("m1A", inside, [x, 80, z])
    };
    // Just come in, the scoreboard isn't trusted yet.
    for _ in 0..8 {
        assert_eq!(walk(&mut rooms, None, 298, 300), None);
    }
    let mut middle = None;
    for n in 0..=20 {
        middle = walk(&mut rooms, Some(0), 300 + 2 * n, 300 + n);
    }
    // The last step waits for the next one.
    assert_eq!((middle, rooms.walked(0)), (Some((0, [319, 80, 309])), 39));
    // Sent to the Nucleus, the scoreboard is late: nothing of it counts, however late it is.
    assert_eq!(rooms.trust(Some(0), [513, 107, 513], 900_000), None);
    assert_eq!(rooms.trust(Some(0), [320, 80, 310], 1_000_000), None);
    assert_eq!(rooms.trust(Some(0), [321, 80, 310], 1_004_000), None);
    assert_eq!(rooms.trust(Some(0), [321, 80, 310], 1_005_000), Some(0));
    for _ in 0..4 {
        assert_eq!(walk(&mut rooms, Some(0), 513, 513), None);
    }
    assert_eq!(walk(&mut rooms, None, 513, 513), None);
    assert_eq!(rooms.walked(0), 39);
    // A size is kept for the next time.
    let world = world();
    rooms.save(&world, 60_000);
    let mut again = crate::rooms::Rooms::default();
    again.load(&world);
    assert_eq!((again.walked(0), again.walked(1)), (39, 0));
    // On the map each has its size from the start, however little was walked.
    let sizes: Vec<_> = (0..PLACES.len()).map(crate::rooms::size).collect();
    assert!(sizes.iter().all(|n| (30..=120).contains(n)) && sizes[3] == 108 && PLACES[8].name == "King Yolkar" && sizes[8] == 48);
}

#[test]
fn players_of_hql_tell_each_other() {
    use crate::hollows::Found;
    let king = Found { which: 8, at: [300, 90, 400] };
    let mut online = crate::online::Online::default();
    let base = "https://hql.example";
    assert_eq!(online.ask(base, "", 1000), None);
    assert_eq!(online.ask(base, "m1A", 1000).as_deref(), Some("https://hql.example/places?lobby=m1A"));
    assert_eq!(online.ask(base, "m1A", 9000), None);
    let said = r#"{"lobby":"m1A","wait":15,"places":[["temple",301,80,302],["new",1,2,3]]}"#;
    assert_eq!(online.hear(200, said, 1200), Some(("m1A".into(), vec![Found { which: 0, at: [301, 80, 302] }])));
    // What it has isn't told again; what it hasn't goes at once, once.
    online.found("m1A", Found { which: 0, at: [301, 80, 302] });
    assert_eq!(online.ask(base, "m1A", 5000), None);
    online.found("m1A", king);
    online.found("m1A", king);
    let told = "https://hql.example/places?lobby=m1A&place=king&x=300&y=90&z=400";
    assert_eq!(online.ask(base, "m1A", 5000).as_deref(), Some(told));
    // Unanswered, it goes again, but later.
    assert_eq!(online.hear(0, "", 6000), None);
    assert_eq!(online.ask(base, "m1A", 60_000), None);
    assert_eq!(online.ask(base, "m1A", 126_000).as_deref(), Some(told));
    assert_eq!(online.hear(400, "{}", 126_100), None);
    assert_eq!(online.ask(base, "m1A", 300_000).as_deref(), Some("https://hql.example/places?lobby=m1A"));
}

#[test]
fn two_uses_of_the_compass_meet() {
    let target = [345.5, 90.5, 512.5];
    let mut compass = Compass::default();
    let mut shot = |eye: [f64; 3], now: u64| {
        compass.uses(eye, now);
        let way: [f64; 3] = std::array::from_fn(|n| target[n] - eye[n]);
        let long = way.iter().map(|n| n * n).sum::<f64>().sqrt();
        for step in 1..25 {
            compass.puff(std::array::from_fn(|n| eye[n] + way[n] / long * f64::from(step) * 0.5), now + step as u64 * 20);
        }
        assert_eq!(compass.tick(now + 600), None);
        compass.tick(now + 1200)
    };
    assert_eq!(shot([300.0, 80.0, 400.0], 10_000), Some(Wish::More));
    assert_eq!(shot([302.0, 80.0, 402.0], 20_000), Some(Wish::Near));
    assert_eq!(shot([330.0, 85.0, 400.0], 30_000), Some(Wish::There([345, 90, 512])));
    assert_eq!(hollows::region([300.0, 100.0, 300.0]), Region::Jungle);
    assert_eq!(hollows::wished([300.0, 100.0, 300.0], true, false).map(|n| PLACES[n].name), Some("Jungle Temple"));
    assert_eq!(hollows::wished([300.0, 50.0, 300.0], true, false).map(|n| PLACES[n].name), Some("Khazad-dûm"));
}

#[test]
fn the_detector_finds_the_chest() {
    assert_eq!(hollows::treasure("§3§lTREASURE: §b12.3m"), Some(12.3));
    let mut detector = Detector::default();
    // The middle of the four keepers is 33 blocks further than the one of Diamond.
    detector.keeper("Keeper of Diamond", [600, 100, 300]);
    let chest = [633 - 38, 100 - 22, 303 + 26];
    let mut stand = |feet: [f64; 3]| {
        let d: [f64; 3] = std::array::from_fn(|n| f64::from(chest[n]) + if n == 1 { 1.0 } else { 0.0 } - feet[n]);
        let away = (d.iter().map(|n| n * n).sum::<f64>().sqrt() * 10.0).round() / 10.0;
        // The first is while one walks.
        detector.hear(away, feet);
        detector.hear(away, feet);
    };
    stand([620.3, 80.0, 310.7]);
    stand([605.1, 79.0, 335.2]);
    assert_eq!(detector.spots(), &[chest]);
    detector.found();
    assert!(detector.spots().is_empty());
}

#[test]
fn crystals_and_chests_follow_the_game() {
    let mut crystals = Crystals::default();
    assert_eq!(crystals.hear("     ✦ CRYSTAL FOUND (1/5)"), None);
    assert_eq!(crystals.hear("        Amethyst Crystal"), Some(0));
    crystals.hear("✦ You placed the Sapphire Crystal!");
    assert_eq!((crystals.states[2], crystals.states[3]), (State::Found, State::Placed));
    crystals.list(&["Jade: ✔ Placed", "Amber: ✔ Found", "Amethyst: ✖ Not Found"]);
    assert_eq!(crystals.states, [State::Placed, State::Found, State::Missing, State::Placed, State::Missing]);
    let mut chests = Chests::default();
    let feet = [300.5, 80.0, 300.5];
    chests.change([303, 80, 300], true, feet, 1000);
    chests.change([350, 80, 300], true, feet, 1000);
    assert_eq!(chests.all(11_000), vec![([303, 80, 300], 50)]);
    chests.open([300.5, 81.6, 300.5]);
    assert!(chests.all(11_000).is_empty());
    // A clicked one goes at once and stays away; its loot takes no other with it.
    for x in [303, 305] {
        chests.change([x, 80, 300], true, feet, 12_000);
    }
    chests.click([303, 80, 300], 13_000);
    chests.click([303, 79, 300], 13_000);
    chests.change([303, 80, 300], true, feet, 13_050);
    chests.open([303.5, 81.6, 300.5]);
    assert_eq!(chests.all(14_000), vec![([305, 80, 300], 58)]);
    // Gone, another may come at the same place.
    chests.change([303, 80, 300], false, feet, 15_000);
    chests.change([303, 80, 300], true, feet, 16_000);
    assert_eq!(chests.all(16_000).len(), 2);
}

#[test]
fn long_messages_become_one_line() {
    let world = world();
    let say = |key: &str| world.say(key);
    let mut filter = Filter::default();
    let mut hear = |flat: &str, now| filter.hear(flat, &plain(flat), now, &say);
    // A chest stays as it is written.
    for line in [&format!("§e{}", bar()), "§f  §6CHEST LOCKPICKED ", "§f    §9Treasurite", &format!("§e{}", bar()), "§aYou uncovered a treasure chest!"] {
        assert_eq!(hear(line, 500), Fate::Stays, "{line}");
    }
    for line in [&format!("§3{}", bar()), "§f  §6CRYSTAL NUCLEUS LOOT BUNDLE ", "§f", "§f  §aREWARDS", "§f    §dGemstone Powder §8x1,234", "§f    §9Treasurite"] {
        assert_eq!(hear(line, 1000), Fate::Goes, "{line}");
    }
    assert_eq!(hear("§fBob: gg", 1005), Fate::Stays);
    let Fate::Becomes(line) = hear(&format!("§3{}", bar()), 1010) else { panic!("it stays") };
    assert_eq!(plain(&line), format!("{} > Gemstone Powder x1,234, Treasurite", say("hql.mine.nucleus")));
    // Another message between two bars isn't lost.
    assert_eq!(hear("§aHello", 1020), Fate::Stays);
    assert_eq!(hear(&format!("§3{}", bar()), 2000), Fate::Goes);
    assert_eq!(hear("§f  §6Something else", 2000), Fate::Stays);
    assert_eq!(hear("§fBob: hi", 2001), Fate::Stays);
    assert_eq!(hear("§aPICK IT UP!", 2002), Fate::Goes);
}

#[test]
fn commissions_and_riddles() {
    let all = dwarven::commissions(&["Mithril Miner: 45.5%", "Goblin Slayer: DONE", "Not one"]);
    assert_eq!(all.iter().map(|c| c.done).collect::<Vec<_>>(), [false, true]);
    let lines = dwarven::commission_lines(&all, "Commissions", "FINI");
    assert!(lines[1].contains("45,5%") && lines[2].contains("FINI"));
    assert_eq!(dwarven::spots("Lava Springs Mithril"), vec![("Lava Springs", [60, 197, -15])]);
    assert_eq!(dwarven::spots("Onyx Gemstone Collector").len(), 4);
    assert_eq!(dwarven::named("onyx", [-60.0, 130.0, 400.0]).unwrap().1, [-68, 130, 404]);
    assert!(dwarven::targets("Goblin Slayer").is_some_and(|t| !t.mobs.is_empty()) && dwarven::targets("Chest Looter").is_none());
    assert_eq!(dwarven::fetchur("[NPC] Fetchur: its explosive but more than usual"), Some("1x Superboom TNT"));
    assert_eq!(dwarven::puzzler("[NPC] Puzzler: ▲▲▲▶▶◀▼▼▲▲"), Some([180, 195, 138]));
    assert_eq!(dwarven::puzzler("[NPC] Puzzler: Come back later!"), None);
    assert_eq!((dwarven::cold("Cold: -12❄"), dwarven::heat("Heat: 93♨"), dwarven::heat("Heat: IMMUNE")), (Some(12), Some(93), None));
    assert_eq!(dwarven::fuel(&["§6Drill".into(), "§7Fuel: §22,998§8/3k".into()]), Some((2998.0, 3000.0)));
    assert!(dwarven::shaft(&["12/24/26 m1A TOPA_1".into()]).is_some_and(|s| s.contains("Topaz")));
}

#[test]
fn kings_come_one_a_day() {
    let world = world();
    let mut kings = Kings::default();
    let unix = 1_798_027_200;
    assert!(kings.hear("[NPC] King Erren: Hello there", unix));
    let now = |kings: &Kings, unix: u64| plain(&kings.lines(unix, &|key| world.say(key))[1]);
    assert!(now(&kings, unix).contains("Erren"));
    assert!(now(&kings, unix + 1200).contains("Thormyr"));
    assert_eq!(Kings::read(&kings.text()), kings);
    kings.hear("You have received a King Talisman!", unix);
    assert!(kings.done());
}

#[test]
fn the_lamps_write_the_day() {
    // Four rows of five, seen from the south: the left is the west. One more is on another wall.
    let mut all: Vec<_> = (0..4).flat_map(|y| (0..5).map(move |x| ([x - 3, 70 - y, -293], false))).collect();
    all.push(([4, 68, -290], true));
    // Late Autumn 29th of the year 533, and the lamps another solver shows for it.
    let unix = 1_798_091_700 + 600;
    assert_eq!(crate::calendar::day(unix), 198_180);
    let lamps = dwarven::lamps(&all, unix, [-1.0, 70.0, -285.0]);
    let read: String = lamps.iter().map(|l| if l.goal { '1' } else { '0' }).collect();
    assert_eq!(read, "00110000011000100100");
    assert_eq!((lamps[0].at, lamps[19].at), ([-3, 70, -293], [1, 67, -293]));
    let north = dwarven::lamps(&all, unix, [-1.0, 70.0, -300.0]);
    assert_eq!(north[0].at, [1, 70, -293]);
    assert!(dwarven::lamps(&all[..7], unix, [0.0; 3]).is_empty());
}

#[test]
fn the_rocks_are_clicked_in_order() {
    use crate::forge::{ROCKS, Rocks, aimed};
    let next = |r: &Rocks| r.left().next();
    let mut rocks = Rocks::default();
    assert_eq!(next(&rocks), None);
    let eye = [21.5, 68.6, -280.0];
    rocks.follow([21.5, 67.0, -280.0]);
    for (n, rock) in ROCKS.into_iter().enumerate() {
        assert_eq!(next(&rocks), Some((n + 1, rock)));
        // Looking at a rock's middle finds this rock, among all of them.
        let to: [f64; 3] = std::array::from_fn(|n| f64::from(rock[n]) + if n == 1 { 0.35 } else { 0.5 } - eye[n]);
        let long = to.iter().map(|n| n * n).sum::<f64>().sqrt();
        assert_eq!(aimed(eye, to.map(|n| n / long)), Some(rock));
        rocks.click(rock);
        // One click sends several packets.
        rocks.click(rock);
    }
    assert_eq!(next(&rocks), None);
    assert_eq!(aimed(eye, [0.0, 1.0, 0.0]), None);
    // Coming back starts again, and so does a wrong one.
    rocks.follow([60.0, 67.0, -280.0]);
    rocks.follow([21.5, 67.0, -280.0]);
    rocks.click(ROCKS[0]);
    rocks.click(ROCKS[1]);
    rocks.click(ROCKS[7]);
    assert_eq!(next(&rocks), Some((1, ROCKS[0])));
    rocks.click(ROCKS[0]);
    assert_eq!(next(&rocks), Some((2, ROCKS[1])));
}
#[test]
fn fossils_are_found_in_few_clicks() {
    let all = fossil::places();
    println!("{} ways a fossil lies", all.len());
    assert!(all.iter().all(|f| f.1 >> fossil::TILES == 0));
    let (mut most, mut sum) = (0, 0);
    for &(_, bits) in &all {
        let (mut tiles, mut clicks, mut found) = (vec![Tile::Dirt; fossil::TILES], 0, 0);
        while found < bits.count_ones() {
            let advice = fossil::advise(&all, &tiles, None).expect("the true one always fits");
            clicks += 1;
            let hit = bits >> advice.tile & 1 == 1;
            tiles[advice.tile] = if hit { Tile::Fossil } else { Tile::Empty };
            found += u32::from(hit);
        }
        let wasted = clicks - bits.count_ones() as usize;
        (most, sum) = (most.max(wasted), sum + wasted);
    }
    println!("{most} wasted at most, {:.1} on average", sum as f64 / all.len() as f64);
    assert!(sum < all.len() * 7, "too many wasted");
    // What a part counts for tells which it is.
    let mut tiles = vec![Tile::Dirt; fossil::TILES];
    let first = fossil::advise(&all, &tiles, None).unwrap().tile;
    tiles[first] = Tile::Fossil;
    assert_eq!(fossil::advise(&all, &tiles, fossil::progress("Fossil Excavation Progress: 7.1%")).unwrap().left, ["Helix"]);
    assert_eq!(fossil::advise(&all, &tiles, Some(12.5)).unwrap().left, ["Tusk"]);
}

#[test]
fn perks_tell_their_powder() {
    let world = world();
    let lines: Vec<String> = ["§aMining Speed", "§7Level 3§8/50", "", "§aENABLED"].map(str::to_owned).into();
    let tip = hotm::tip(&lines, &|key| world.say(key));
    // From the first to the third: 8 and 27.
    assert!(plain(&tip[1]).starts_with("Powder dépensée: 35/"), "{tip:?}");
    assert_eq!((hotm::state(&lines), hotm::level(&lines)), (Some(hotm::State::On), Some(3)));
    assert_eq!(hotm::sky_mall("New buff: Gain +100 ⸕ Mining Speed."), Some("Gain +100 ⸕ Mining Speed"));
}

#[test]
fn routes_go_on_by_themselves() {
    let world = world();
    let mut routes = Routes::default();
    *world.clipboard.borrow_mut() = r#"[{"x":10,"y":70,"z":10,"r":0,"g":1,"b":0,"options":{"name":1}},{"x":20,"y":70,"z":10,"options":{"name":2}},{"x":30,"y":70,"z":10}]"#.into();
    routes.order(&world, Order::Paste, [0; 3]);
    assert_eq!(routes.places, [[10, 70, 10], [20, 70, 10], [30, 70, 10]]);
    assert_eq!(routes.shown().iter().map(|s| s.0).collect::<Vec<_>>(), [1, 2, 3]);
    routes.track([10.5, 71.0, 10.5]);
    assert_eq!(routes.shown()[0], (2, [20, 70, 10]));
    routes.order(&world, Order::Save("gemmes".into()), [0; 3]);
    routes.order(&world, Order::Clear, [0; 3]);
    let mut again = Routes::default();
    again.order(&world, Order::Load("gemmes".into()), [0; 3]);
    assert_eq!(again.places.len(), 3);
    assert_eq!(routes::read(&routes::write(&again.places)), again.places);
    assert_eq!(routes::read("10 70 10\nx: -5, y: 64, z: 7"), [[10, 70, 10], [-5, 64, 7]]);
    assert_eq!(routes::order("/hql route save Mine"), Some(Order::Save("mine".into())));
    assert_eq!((routes::way("hql way onyx").as_deref(), routes::way("/hql wayne")), (Some("onyx"), None));
}

#[test]
fn cracks_go_as_fast_as_the_block_breaks() {
    assert!((cracks::takes(2300.0, 2300.0) - 1500.0).abs() < NEAR);
    assert_eq!(cracks::name("minecraft:red_stained_glass_pane[east=true]"), "red_stained_glass_pane");
    assert_eq!(cracks::strength("light_blue_stained_glass"), Some(3000.0));
    assert_eq!(cracks::speed(" Mining Speed: ⸕2,300"), Some(2300.0));
    let (mut dig, at) = (Dig::default(), [1, 2, 3]);
    let target = Some((at, "red_stained_glass"));
    dig.step(target, Some(2300.0), 1000);
    assert_eq!(dig.step(target, Some(2300.0), 1750), [(at, 4)]);
    // Letting go takes them away.
    assert_eq!(dig.step(None, Some(2300.0), 1800), [(at, -1)]);
    // The last one took a second: so will the next, whatever the speed says.
    dig.step(target, Some(2300.0), 2000);
    assert!(dig.changed(at, 3000) && !dig.changed(at, 3050));
    let next = Some(([1, 2, 4], "red_stained_glass"));
    dig.step(next, None, 3100);
    assert_eq!(dig.step(next, None, 3600), [([1, 2, 4], 4)]);
    let mut flow = Flow::default();
    (0..5).for_each(|n| flow.broke(1000 + n * 500));
    assert!(plain(&flow.lines(3, 3500)[1]).contains("5 | +15 Mining Speed") && flow.lines(3, 14_000).is_empty());
}

#[test]
fn ways_reach_the_bottom_and_the_gems() {
    for (area, from, goal) in [("Deep Caverns", [0.0, 180.0, -470.0], digs::BOTTOM), ("Dwarven Mines", [-7.0, 126.0, 229.0], [-68, 130, 404])] {
        let mut guide = crate::souls::Guide::new(area, goal).unwrap();
        guide.track(from);
        let path = guide.path();
        let end = path.last().unwrap();
        let away = dwarven::far(goal, *end);
        println!("{area}: {} points, ends {away:.1} blocks from there", path.len());
        assert!(path.len() > 10 && away < 15.0);
    }
}

#[test]
fn the_map_and_the_menus_show() {
    let mut draw = Screen { clips: Vec::new(), size: [640.0, 360.0], log: "B\n".into() };
    let places = [(0, [300, 90, 260]), (10, [270, 90, 420]), (1, [700, 90, 420]), (9, [560, 90, 260]), (3, [740, 100, 740]), (5, [620, 100, 620]), (2, [270, 100, 740]), (8, [420, 100, 640]), (4, [420, 60, 780]), (11, [260, 100, 600])].map(|(n, at)| (n, at, crate::rooms::size(n)));
    for (n, y) in [100.0, 40.0].into_iter().enumerate() {
        hollows::draw_map(&mut draw, &View { feet: [640.0, y, 330.0], places: places.into() }, [20.0 + 100.0 * n as f32, 20.0]);
    }
    for letter in ["T", "D", "Q", "C", "B", "F", "K", "O", "G", "X"] {
        assert_eq!(draw.log.lines().filter(|l| l.starts_with('T') && l.split('\t').nth(4) == Some(letter)).count(), 2, "{letter}");
    }
    let rect = [240.0, 60.0, 176.0, 222.0];
    let place = |n: usize| Some([rect[0] + 8.0 + 18.0 * (n % 9) as f32, rect[1] + 18.0 + 18.0 * (n / 9) as f32]);
    let mut lines: Vec<Option<Vec<String>>> = vec![Some(vec!["§6Dirt".into()]); 54];
    lines[22] = Some(vec!["§fFossil".into(), "§7Fossil Excavation Progress: §a7.7%".into()]);
    let found = digs::read_fossil(&lines).unwrap();
    let digs::Slots::Fossil(advice) = &found else { panic!("it is the excavator") };
    assert_eq!(advice.left, ["Claw", "Footprint"]);
    digs::draw_slots(&mut draw, &found, &place, rect, "Fossiles possibles");
    let perk = |state: &str| Some(vec!["§aMole".to_owned(), "§7Level 12".into(), state.into()]);
    let perks = digs::read_perks(&[perk("§aENABLED"), None, perk("§cDISABLED"), Some(vec!["§cRequires".into()])]);
    assert_eq!(perks, digs::Slots::Perks(vec![(0, hotm::State::On, 12), (2, hotm::State::Off, 12)]));
    digs::draw_slots(&mut draw, &perks, &|n| Some([440.0 + 18.0 * n as f32, 80.0]), rect, "");
    let book = |state: &str| Some(vec!["§6Commission #1".to_owned(), "§9Mithril Miner".into(), String::new(), state.into()]);
    let done = digs::read_done(&[book("§eProgress"), None, book("§a§lCOMPLETED"), book("§eClick to claim rewards!")]);
    assert_eq!(done, digs::Slots::Done(vec![2, 3]));
    digs::draw_slots(&mut draw, &done, &|n| Some([440.0 + 18.0 * n as f32, 120.0]), rect, "");
    hud_tests::picture("hql-mining", &draw.log);
}

#[test]
fn the_mining_settings_show() {
    use crate::settings::{FORGE, GLACITE, HOLLOWS, MINES, TOOLS};
    for (name, section) in [("hollows", HOLLOWS), ("dwarven", MINES), ("glacite", GLACITE), ("tools", TOOLS), ("forge", FORGE)] {
        let mut p = Player::new(640.0, 360.0, 166.0);
        p.look();
        p.point(|a| a == Action::Settings);
        p.click(0);
        p.ui.menu.pick(section);
        p.look();
        hud_tests::picture(&format!("hql-set-{name}"), &p.look());
    }
}

/// What others wear is read from what the server sends.
#[test]
fn a_corpse_is_known_by_its_helmet() {
    use crate::worn::{Worn, comes, wears};
    let packet = |id: &str| {
        // The entity 300, its head slot, and an item with the text of its custom data.
        let mut body = vec![0xAC, 0x02, 5, 1, 0x90, 0x07, 1, 0, 10, 8, 0, 2, b'i', b'd'];
        body.extend((id.len() as u16).to_be_bytes());
        body.extend(id.as_bytes());
        body.push(0);
        body
    };
    for (n, corpse) in haul::CORPSES.iter().enumerate() {
        assert_eq!(wears(&packet(corpse.1)), Some((300, Worn::Corpse(n))));
    }
    assert!(matches!(wears(&packet("JADE_CRYSTAL")), Some((300, Worn::Crystal(_)))));
    assert_eq!((wears(&packet("LAPIS_ARMOR_HELMET_2")), wears(&packet("DIAMOND_HELMET")), wears(&[])), (None, None, None));
    let mut body = vec![7];
    body.extend([0; 16]);
    body.push(45);
    [1.5f64, 70.0, -3.5].iter().for_each(|n| body.extend(n.to_be_bytes()));
    assert_eq!((comes(&body, 45), comes(&body, 44), comes(&body[..20], 45)), (Some([1.5, 70.0, -3.5]), None, None));
}

#[test]
fn the_trackers_have_their_buttons() {
    use crate::hud::{TRACKERS, Track};
    use crate::mytho::Span;
    let mut p = Player::new(640.0, 360.0, 166.0);
    p.world.set("mine_total", "false");
    // It starts hidden.
    p.ui.hud.flip(&p.world, crate::hud::MINES_AT + 13);
    let mut hauls = Hauls::default();
    hauls.add(Kind::Monolith, "Coins", 5000, 1000);
    hauls.restart();
    let monolith = TRACKERS.iter().position(|t| t.1 == Some(Kind::Monolith)).unwrap();
    let block = |p: &Player, hauls: &Hauls, open| p.ui.hud.haul(hauls, Kind::Monolith, p.world.is("mine_total"), open, &Prices::default(), &DATA, &|key| p.world.say(key));
    // An empty session shows nothing, but its title over the inventory, where All Time can be chosen.
    assert!(block(&p, &hauls, false).is_empty());
    assert_eq!(block(&p, &hauls, true).len(), 1);
    p.ui.hud.mining[13] = block(&p, &hauls, true);
    p.ui.hud.mining[1] = vec!["\u{a7}6\u{a7}lPowder".into(), "\u{a7}eProfit\u{a7}7: \u{a7}61,8M Coins".into()];
    p.ui.hud.diana[0] = vec!["\u{a7}6\u{a7}lDiana Profit".into(); 6];
    let look = |p: &mut Player| {
        let log = p.look();
        let mut draw = Screen { clips: Vec::new(), size: p.size, log };
        p.ui.hud.draw(&mut draw, 1, false, true);
        p.ui.draw_trackers(&mut draw, &p.world, &p.options, p.window, &[], p.mouse);
        draw.log
    };
    let press = |p: &mut Player, n: usize, what| {
        look(p);
        let rect = p.ui.zones().iter().rfind(|z| z.1 == Action::Track(n, what)).expect("the button").0;
        p.mouse = [rect[0] + 3.0, rect[1] + 3.0];
        assert!(p.click(0));
        p.mouse = [1.0, 1.0];
    };
    press(&mut p, monolith, Track::All);
    assert!(block(&p, &hauls, false).len() > 1);
    assert_eq!(p.world.load("trackers.txt").as_deref(), Some("mine_monolith 1 0\n"));
    let mut again = crate::hud::Hud::default();
    again.load(&p.world);
    assert!(!again.haul(&hauls, Kind::Monolith, false, false, &Prices::default(), &DATA, &|key| p.world.say(key)).is_empty());
    // The time stands still while it is paused; what comes still counts.
    hauls.add(Kind::Monolith, "Coins", 5000, 2000);
    let run = |hauls: &mut Hauls, from: u64| (0..=100).for_each(|n| hauls.tick(from + n * 100));
    run(&mut hauls, 2000);
    let seconds = hauls.count(Kind::Monolith, false, "#seconds");
    assert!((10..=12).contains(&seconds), "{seconds}");
    press(&mut p, monolith, Track::Pause);
    run(&mut hauls, 12_100);
    assert_eq!(hauls.count(Kind::Monolith, false, "#seconds"), seconds);
    assert!(block(&p, &hauls, false)[0].contains("Pause"));
    let log = {
        let log = p.look();
        let mut draw = Screen { clips: Vec::new(), size: p.size, log };
        p.ui.hud.mining[13] = block(&p, &hauls, true);
        p.ui.hud.draw(&mut draw, 1, false, true);
        p.options.span = Span::Event;
        p.ui.draw_trackers(&mut draw, &p.world, &p.options, p.window, &[], p.mouse);
        draw.log
    };
    super::hud_tests::picture("hql-trackers", &log);
    assert!(["All Time", "This Session", "Mayor", "Pause"].iter().all(|w| log.contains(w)));
    press(&mut p, monolith, Track::Pause);
    run(&mut hauls, 22_300);
    assert!(hauls.count(Kind::Monolith, false, "#seconds") > seconds);
    // Diana's are those of the settings.
    press(&mut p, TRACKERS.len() - 1, Track::All);
    assert!(p.world.set.borrow().contains(&("diana_span".into(), "2".into())));
    press(&mut p, TRACKERS.len() - 1, Track::Now);
    assert!(p.world.set.borrow().contains(&("diana_span".into(), "1".into())));
    // None lies on the inventory, nor on another.
    look(&mut p);
    let rects: Vec<_> = p.ui.zones().iter().filter(|z| matches!(z.1, Action::Track(..))).map(|z| z.0).collect();
    assert_eq!(rects.len(), 9);
    for (n, rect) in rects.iter().enumerate() {
        assert!(!crate::paint::overlaps(*rect, p.window) && rects[..n].iter().all(|r| !crate::paint::overlaps(*r, *rect)), "{rect:?}");
    }
}

#[test]
fn the_cat_is_looked_for_from_place_to_place() {
    use crate::forge::{CATS, Cats, order};
    let mut cats = Cats::read("cats".into(), "");
    let far = [100.0, 60.0, -100.0];
    assert_eq!(cats.next(), Some((1, [14, 90, -283])));
    // Not there yet, then there: it lies a little aside, and the mark goes on it.
    assert!(!cats.follow(far, &[], 1000));
    assert!(!cats.follow(CATS[0], &[[13.4, 90.0, -282.2]], 2000));
    assert_eq!(cats.next(), Some((1, [13, 90, -283])));
    // Gone for a moment only, then for good.
    assert!(!cats.follow(CATS[0], &[], 3000) && !cats.follow(CATS[0], &[], 5000));
    assert!(cats.follow(CATS[0], &[], 5600) && cats.text() == "1");
    // Seen further on: the search goes on from there, and it is kept.
    assert!(cats.follow(CATS[6], &[CATS[6]], 9000));
    let mut cats = Cats::read("cats".into(), &cats.text());
    assert_eq!(cats.next().unwrap().0, 7);
    // Another cat changes nothing. After the last place there is no more.
    assert!(!cats.follow(far, &[far], 9500));
    cats.follow(CATS[9], &[CATS[9]], 10_000);
    assert!(!cats.follow(CATS[9], &[], 10_100) && cats.follow(CATS[9], &[], 13_000));
    assert_eq!((cats.next(), order("/hql cats reset"), order("hql cats all"), order("hql cats")), (None, Some(false), Some(true), None));
    // A way leads to each.
    for at in CATS {
        let mut way = crate::souls::Guide::new("Golemforge", at.map(|n| n.floor() as i32)).unwrap();
        way.track([-59.0, 85.0, -316.0]);
        assert!(way.path().len() > 2, "{at:?}");
    }
}