//! The Garden: crops, pests, visitors, contests, the Greenhouse and the Composter.

use crate::farm::{self, Known, Pace, Rare, Rows};
use crate::green::{self, Composter, Leaf};
use crate::guests::{self, Jacob, Thanks};
use crate::plots::{self, Names, Said, Tab, Wait};

fn texts(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|l| (*l).to_owned()).collect()
}

#[test]
fn a_crop_is_known_by_its_tool_and_its_block() {
    assert_eq!((farm::named("Wheat"), farm::named("Nether Wart"), farm::named("Dirt")), (Some(0), Some(3), None));
    assert_eq!(farm::tooled("THEORETICAL_HOE_WHEAT_3", false), Some(0));
    assert_eq!(farm::tooled("CACTUS_KNIFE_2", false), Some(8));
    assert_eq!(farm::tooled("DIAMOND_SWORD", false), None);
    assert_eq!(farm::milestone("Wheat 12: 45.3%").map(|m| (m.0, m.1)), Some((0, 12)));
    assert_eq!(farm::milestone("Wheat: 12 friends"), None);
}

#[test]
fn a_pace_counts_the_blocks_of_a_second() {
    let mut pace = Pace::default();
    for n in 0..200 {
        pace.broke(0, [n, 0], 1000 + n as u64 * 50);
    }
    assert!((15.0..=21.0).contains(&pace.speed()), "{}", pace.speed());
    assert!(pace.farming(11_000) && !pace.farming(60_000));
    // Twice the fortune, more crops; without any, one of each.
    assert!(farm::yields(0, 1000.0, 20.0) > farm::yields(0, 100.0, 20.0));
}

#[test]
fn known_crops_are_kept() {
    let mut known: [Known; 13] = std::array::from_fn(|_| Known::default());
    known[2].tier = 14;
    known[2].fortune = 1234.0;
    let back = farm::read(&farm::write(&known));
    assert_eq!((back[2].tier, back[2].fortune, back[0].tier), (14, 1234.0, 0));
}

#[test]
fn a_row_says_when_it_ends() {
    let mut rows = Rows::default();
    let mut told = None;
    // Two rows back and forth, sixty blocks long.
    for turn in 0..4 {
        for n in 0..300 {
            let x = if turn % 2 == 0 { f64::from(n) * 0.2 } else { 60.0 - f64::from(n) * 0.2 };
            if let Some(way) = rows.walk([x, f64::from(turn) * 3.0]) {
                told = rows.left(way, [x, f64::from(turn) * 3.0]).or(told);
            }
        }
    }
    assert!(told.is_none_or(|left| (0.0..=70.0).contains(&left)), "{told:?}");
}

#[test]
fn a_rare_drop_is_read() {
    assert!(matches!(farm::rare("RARE CROP! Cropie (+120)"), Some(Rare::Crop(..))));
    assert!(matches!(farm::rare("WOAH! You caught a case of the CROP FEVER for 60 seconds!"), Some(Rare::Caught(_))));
    assert!(matches!(farm::rare("GONE! Your CROP FEVER has been cured!"), Some(Rare::Cured)));
    assert!(farm::rare("You sold Cropie").is_none());
}

#[test]
fn plots_are_where_they_are() {
    assert_eq!((plots::plot([0.0, 0.0]), plots::plot([0.0, -96.0]), plots::plot([-239.0, -239.0]), plots::plot([500.0, 0.0])), (Some(0), Some(1), Some(21), None));
    for id in 0..plots::PLOTS {
        assert_eq!(plots::plot(plots::centre(id)), Some(id));
        assert_eq!(plots::of_slot(plots::slot(id)), Some(id));
    }
    assert_eq!((plots::slot(0), plots::of_slot(0), plots::of_slot(50)), (22, None, None));
    let mut names = Names::default();
    assert_eq!((names.id("Plot - 4"), names.id("22a"), names.id("The Barn"), names.id("Nowhere")), (Some(4), Some(22), Some(0), None));
    assert!(names.learn(plots::slot(7), "Plot - S 4") && !names.learn(plots::slot(7), "Plot - S 4"));
    assert_eq!((names.id("S 4"), Names::read(&names.text()).id("Plot - S 4")), (Some(7), Some(7)));
    assert_eq!(plots::nearest([0.0, 0.0], &[21, 2, 24]), Some(2));
}

#[test]
fn the_player_list_tells_the_garden() {
    let tab = Tab::read(&texts(&[
        "Garden Level: 15 (34.5%)", "", "Crop Milestones:", " Wheat 20: 45.3%", " Farming Fortune: ☘512", " Wheat Fortune: ☘130", "", "Pests:", " Alive: 8", " Plots: 4, 12", " Cooldown: 1m 58s", " Bonus: +200☘ 29m",
        " Bonus Pest Chance: ൠ70", " Spray: Compost (1m 3s)", "", "Pest Traps: 1/3", " Full Traps: #1, #2", " No Bait: None", "", "Visitors: (2)", " Duke", " Old Man Duke", " Next Visitor: 11m", "", "Composter:",
        " Organic Matter: 34.7k", " Fuel: 1,200", " Time Left: 1h 2m", " Stored Compost: 12", "", "Jacob's Contest: 19m left", " ○ Cactus", " ☘ Wheat", " ○ Cocoa Beans 15m14s",
    ]));
    assert_eq!((tab.level.as_str(), tab.crops.len(), tab.fortune, tab.own), ("15 (34.5%)", 1, 512.0, Some((0, 130.0))));
    assert_eq!((tab.alive, tab.plots.len(), tab.cooldown), (Some(8), 2, Some(Wait::In(118))));
    assert_eq!((tab.bonus, tab.chance, tab.spray), (Some(Some(("+200☘".into(), 1740))), Some((70, true)), Some(Some(("Compost".into(), 63)))));
    assert_eq!((tab.traps.as_deref(), tab.full.len(), tab.bare.len()), (Some("1/3"), 2, 0));
    assert_eq!((tab.guests, tab.next), (Some(texts(&["Duke", "Old Man Duke"])), Some(Wait::In(660))));
    assert_eq!((tab.matter, tab.fuel, tab.composts, tab.stored.as_deref()), (Some(34_700.0), Some(1200.0), Some(3720), Some("12")));
    assert_eq!((tab.contest, tab.grows, tab.boosted), (Some((true, 1140)), vec![8, 0, 6], Some(0)));
    assert_eq!(Tab::read(&texts(&["Pests:", " Cooldown: READY", " Bonus: INACTIVE", " Spray: None"])), Tab { cooldown: Some(Wait::Ready), bonus: Some(None), spray: Some(None), ..Tab::default() });
    assert_eq!((plots::seconds("1h 40m 20s"), plots::seconds("15m14s"), plots::seconds("soon")), (Some(6020), Some(914), None));
}

#[test]
fn messages_tell_of_the_pests() {
    let came = |line: &str| match plots::said(line) {
        Some(Said::Came(n, at)) => (n, at.join("|")),
        other => panic!("{line}: {other:?}"),
    };
    assert_eq!(came("GROSS! A ൠ Pest has appeared in Plot - S 4!"), (1, "S 4".into()));
    assert_eq!(came("GROSS! A ൠ Pest has appeared in The Barn!"), (1, "The Barn".into()));
    assert_eq!(came("YUCK! 4 ൠ Pest have spawned in Plot - 14!"), (4, "14".into()));
    assert_eq!(came("GROSS! While you were offline, ൠ Pest spawned in Plots 12, 9, 5, 11 and 3!"), (5, "12|9|5|11|3".into()));
    assert_eq!(plots::said("You received 7x Enchanted Potato for killing a Locust!"), Some(Said::Loot { item: "Enchanted Potato".into(), n: 7, pest: "Locust".into() }));
    assert_eq!(plots::said("SPRAYONATOR! You sprayed Plot - 6 with Compost!"), Some(Said::Sprayed("6".into(), "Compost".into())));
    assert_eq!(plots::said("SPRAYONATOR! You sprayed Plot - 6 with 3 Plant Matter!"), Some(Said::Sprayed("6".into(), "Plant Matter".into())));
    assert_eq!(plots::said("RARE DROP! Mutant Nether Wart x9 (+134)"), Some(Said::Rare("Mutant Nether Wart".into(), 9)));
    assert_eq!((plots::said("RARE DROP! Tarantula Web"), plots::said("Hello! Pest")), (None, None));
    assert_eq!(plots::bait_tip("§aTasty Cheese", "Attire").len(), 1);
    assert!(plots::bait_tip("Tasty Cheese", "Attire")[0].contains("Rat") && plots::bait_tip("Pretty Fly", "Attire")[0].contains("Fly") && plots::bait_tip("Stone", "Attire").is_empty());
}

#[test]
fn a_visitor_is_read() {
    let offer = guests::offer(&texts(&["Accept Offer", "", "Items Required:", " Enchanted Carrot x12", " Hay Bale", "", "Rewards:", " +4k Farming XP", " +20 Brass", " +30 Garden Experience", " Music Rune I", "", "Missing items to accept!"])).expect("an offer");
    assert_eq!((offer.needs, offer.brass, offer.xp), (vec![("Enchanted Carrot".into(), 12), ("Hay Bale".into(), 1)], 20, 30));
    assert_eq!(guests::offer(&texts(&["Refuse Offer"])), None);
    assert_eq!(guests::arrives("§aDuke §ehas arrived on your §bGarden§e!").as_deref(), Some("Duke"));
    let mut thanks = Thanks::default();
    assert_eq!(thanks.hear("OFFER ACCEPTED with Duke (UNCOMMON)", 0), Some(Some("Duke".into())));
    assert_eq!((thanks.hear("  REWARDS", 10), thanks.hear("    §c+20 Brass", 20), thanks.hear("    §2+30 Garden Experience", 30)), (Some(None), Some(None), Some(None)));
    assert_eq!(thanks.hear("Someone: hi", 40), None);
    assert_eq!(thanks.done(100), None);
    assert_eq!(thanks.done(900).as_deref(), Some("§6§lVISITOR §fDuke§7: §c+20 Brass§7, §2+30 Garden Experience"));
}

#[test]
fn a_contest_is_read() {
    let c = guests::contest(&texts(&["Jacob's Contest", " ☘ Cactus 17m20s", " Collected 12,345"])).expect("a contest");
    assert_eq!((c.crop, c.left, c.count, c.medal), (8, 1040, 12_345.0, None));
    let c = guests::contest(&texts(&["Jacob's Contest", " ○ Wheat 7m", " GOLD with 120k"])).expect("a contest");
    assert_eq!((c.count, c.medal), (120_000.0, Some(2)));
    let menu = texts(&["Wheat Contest", "BRONZE (Top 60%): 10,000", "GOLD (Top 10%): 400,000"]);
    assert_eq!(guests::needs(&menu, &|_| 0.0).len(), 4);
    assert_eq!(guests::medal(&texts(&["You placed in the GOLD bracket!", "Click to claim reward!"])), (Some(2), true));
    let mut jacob = Jacob::default();
    assert_eq!(jacob.hear("[NPC] Jacob: You collected 1,400,000 items! PERSONAL BEST!", Some(2)), None);
    assert_eq!(jacob.hear("[NPC] Jacob: Your previous Personal Best was 1,100,000.", Some(2)).as_deref(), Some("§6Record§7: §a+300,000 §7(§6+10,00☘§7)"));
}

#[test]
fn plans_are_read() {
    let plan = green::plan("https://greenhouse.skyshards.com/designer?layout=M9AxzKjJrknUIx4k6ZEFHAE").expect("a plan");
    assert_eq!((plan[0][0].as_str(), plan[4][4].as_str(), plan[6][6].as_str(), plan[9][9].as_str(), plan[7][4].as_str()), ("Wheat Seeds", "Godseed", "Godseed", "?Gloomgourd", ""));
    let plan = green::plan("zcHXEYJAAEDBht44JgyflPKOzBFNqEPxtuHulh17DhxJOHHmwhUJZOQUlFTUNLREOnoGRibmNa5qMDO3sLSytrE12tk7ODo5e_Puw6cvF99-_AY3fyZNfw").expect("a plan");
    assert_eq!((plan[1][0].as_str(), plan[6][1].as_str(), plan[7][1].as_str(), plan[9][9].as_str()), ("Potato", "Fermento", "Ashwreath", "?Gloomgourd"));
    let sky = "NrBMBoIIgLQewLYCMCuATK4AMBdcZwAWcWRVDbPAgNhPmXU13wgA46zHL9jp7ymVYsVIMKzYMVqiB3SeHYyuE2n07iqtEf2Wbw0nRvy1FhwfnZqx54O23qb7Aw7ntTLiQEZw3qABEAUwBDNAACAAUAGyCAOwAXAGdMTypvaECQiOj4pJ9U8ABmEgBhAEsYtACAJwSACxCA5PyRDLCo2MSm-G8AVhIAMUiAuriqoIAHLuBvaVasjtyU7vAAdhLyypr6yqnvRTn2nN3wAE4SA+zOvJYfc+C2y8WqCCL-e-mj64I+t8zDq6WBDWvweCymEDOII+AKoRV8g2GtVGEymRWgCJGY0mXyKrzKFWqdQaqKIdz+jxJPwxSKxJNm73+T3wRWB+M2RJ2OIUAyGmJRXMh1OR2MBxF8FzBX2Irwln1F4B+sphPFWZNBcqEpzV0KZwD64oZFK+fXShslgL6eI2hO2jWNpKhjKmfSpvJp-It+m1TvtrOtW2J9v2Zo1+D6kKVutoBvJ5r0MpDyuAtEViajqsdRsBtAjaama3hbuF+cgPMRxa+aytBIDnMBaxaecrCrLfJFVDW9NjoeAaz9NY5dvr3KgQtpzcFRfHgPYMfVSfY1fZtqm7Fd5enVHY-eXgZnWszcfwZznOqmZ1N3aTZwTV91Z0bd-PLcPPbOXfn94zkefwafXzOXN-xSHAgA";
    let plan = green::plan(&format!("https://skymutations.eu/greenhouse?layout={sky}&x=true")).or_else(|| green::plan(sky)).expect("a plan");
    assert_eq!((plan[7][2].as_str(), plan[8][3].as_str()), ("?Zombud", "Cindershade"));
    assert!(green::takes(&plan).values().sum::<usize>() > 20);
    assert_eq!((green::plan("hello"), green::plan("")), (None, None));
    let turned = (0..4).fold(plan.clone(), |p, _| green::turned(&p));
    assert!(turned == plan && green::mirrored(&green::mirrored(&plan)) == plan);
    assert_eq!((green::fits("Wheat Seeds", Some("wheat")), green::fits("Red Mushroom", Some("brown_mushroom")), green::fits("Potato", Some("cactus")), green::fits("Potato", None)), (Some(true), Some(true), Some(false), None));
}

#[test]
fn the_analyzer_is_solved() {
    let done = [[0, 1, 2, 3]; 9];
    assert_eq!(green::dna(&done), None);
    let mut mixed = done;
    mixed[4] = [3, 1, 2, 0];
    assert_eq!(green::dna(&mixed), Some((13, 40, 1)));
    // From anything, the swaps it gives end it.
    let mut columns: [[u8; 4]; 9] = [[0, 1, 2, 3], [3, 2, 1, 0], [1, 0, 3, 2], [2, 3, 0, 1], [0, 2, 1, 3], [3, 0, 2, 1], [1, 3, 2, 0], [2, 0, 1, 3], [0, 3, 1, 2]];
    let mut before = usize::MAX;
    while let Some((a, b, left)) = green::dna(&columns) {
        assert!(left < before && a % 9 == b % 9);
        before = left;
        let c = a % 9;
        columns[c].swap(a / 9 - 1, b / 9 - 1);
    }
    assert!(before == 1 && green::dna(&[[0; 4]; 9]).is_none());
}

#[test]
fn the_leaf_that_hides_is_found() {
    let mut leaf = Leaf::default();
    let volume = |at: [f64; 2]| 1.0 - (12.5 - at[0]).hypot(-7.5 - at[1]) / 30.0;
    leaf.rings([0.0, 0.0], volume([0.0, 0.0]));
    assert!(leaf.places().is_empty() && leaf.hear("[CROP] Phantomleaf: Poof! Try and find me!") && !leaf.hear("Someone: Poof!"));
    for at in [[0.31, 0.72], [0.31, 0.72], [5.13, 2.77], [5.13, 2.77]] {
        leaf.rings(at, volume(at));
    }
    assert_eq!(leaf.places(), [[12, -8]]);
    leaf.hear("[CROP] Phantomleaf: You found me!");
    assert!(leaf.places().is_empty() && !leaf.on);
}

#[test]
fn the_composter_says_how_long() {
    let none = Composter::default();
    assert_eq!((none.each(), none.lasts(8000.0, 100_000.0), none.lasts(3000.0, 100_000.0)), (600.0, 1200.0, 0.0));
    let up = Composter { levels: [25, 0, 0, 0, 0] };
    assert_eq!(up.each(), 100.0);
    assert_eq!(Composter::read(&up.text()), up);
    assert!(none.money(&|id| if id == "COMPOST" { 20_000.0 } else { 100.0 }).is_some_and(|(cost, gain)| cost > 0.0 && gain == 120_000.0));
}

/// A pest is known by the name over it, which no other creature has.
#[test]
fn a_pest_is_known_by_its_name() {
    let name = |text: &str| crate::garden::pest(text).map(|p| p.name);
    assert_eq!(name("[Lv100] \u{d60} Field Mouse 5M\u{2764}"), Some("Field Mouse"));
    assert_eq!(name("\u{d60} Lunar Moth 1M/2M\u{2764}"), Some("Lunar Moth"));
    assert_eq!(name("\u{d60} Moth 1M/2M\u{2764}"), Some("Moth"));
    assert_eq!(name("Fly"), None);
    assert_eq!(name("[Lv1] Butterfly 5\u{2764}"), None);
}
/// The levels of the menus, in digits.
#[test]
fn levels_are_numbers() {
    let is = |title: &str, lines: &[&str]| crate::garden::numbered(title, &lines.iter().map(|l| (*l).to_owned()).collect::<Vec<_>>());
    assert_eq!(is("Crop Milestones", &["\u{a7}aWheat XXIV"]).as_deref(), Some("24"));
    assert_eq!(is("Crop Upgrades", &["\u{a7}aWheat", "\u{a7}7Current Tier: \u{a7}e5\u{a7}7/\u{a7}a9"]).as_deref(), Some("5"));
    assert_eq!(is("Composter Upgrades", &["\u{a7}aMulti Drop VII"]).as_deref(), Some("7"));
    assert_eq!(is("Crop Milestones", &["\u{a7}cClose"]), None);
}
