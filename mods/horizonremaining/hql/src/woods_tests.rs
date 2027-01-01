//! The forests, the hunt and the sounds.

use super::*;
use crate::haul::{Hauls, Kind, RUNS, WHOLE};
use crate::hotf::{self, Daily};
use crate::hunt::{self, Gain, Goal, Hideyho, Order, Safari, Tour};
use crate::isles::{self, GALATEA, Honey, Ready, TORRHUS, Tuner};
use crate::trees::{self, Details, Gifts, Part, Told, Wood};
use crate::{sounds, woods};

fn world() -> Fake {
    Player::new(640.0, 360.0, 166.0).world
}
fn texts(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|l| (*l).to_owned()).collect()
}

#[test]
fn a_tree_says_how_far_it_is() {
    assert_eq!(trees::progress("§6§lFIG TREE §e42%"), Some(("Fig Tree".into(), 42)));
    assert_eq!(trees::progress("§cMANGROVE TREE §a100%"), Some(("Mangrove Tree".into(), 100)));
    assert_eq!((trees::progress("TREE GIFT"), trees::progress("Lumber Jack")), (None, None));
    assert_eq!(trees::sweep(" Sweep: ∮1,312.5"), Some(1312.5));
    assert!(trees::axe("FIG_AXE") && trees::axe("HELIX_CHOPPER") && !trees::axe("FIG_HUNTAXE") && !trees::axe("DIAMOND_PICKAXE"));
}

#[test]
fn an_axe_cuts_the_logs_that_touch() {
    assert_eq!(trees::wood("stripped_spruce_log", GALATEA), Some(Wood::Fig));
    assert_eq!((trees::wood("stripped_spruce_log", TORRHUS), trees::wood("spruce_planks", "The Park")), (None, None));
    assert_eq!((trees::logs(Wood::Fig, 6.0), trees::logs(Wood::Fig, 21.0), trees::logs(Wood::Helix, 9999.0)), (0, 5, 20));
    // A trunk of ten, and one apart.
    let trunk = |at: [i32; 3]| at[0] == 0 && at[2] == 0 && (0..10).contains(&at[1]) || at == [5, 0, 5];
    let cut = trees::cut([0, 4, 0], 3, &trunk);
    assert_eq!((cut.len(), cut[0]), (3, [0, 4, 0]));
    assert_eq!(trees::cut([0, 4, 0], 100, &trunk).len(), 10);
    // Thrown level, it hits the wall ahead; further than it flies, nothing.
    let wall = |far: i32| move |at: [i32; 3]| at[2] == far;
    assert_eq!(trees::throw([0.5, 70.0, 0.5], [0.0, 0.0, 1.0], 0.0, &wall(10)).map(|b| b[2]), Some(10));
    assert_eq!(trees::throw([0.5, 70.0, 0.5], [0.0, 0.0, 1.0], 0.0, &wall(90)), None);
}

#[test]
fn sweep_details_become_one_line() {
    let mut details = Details::default();
    assert_eq!(details.hear("§eSweep Details: §2442.76∮ Sweep", 1000), Part::Some);
    assert_eq!(details.hear("  §6Fig Tree §7Toughness: §f3.5 §718.04 Logs", 1000), Part::Some);
    let Part::Last(line) = details.hear("  §cAxe throw: §c-50% Sweep §a9.02 Logs", 1001) else { panic!("{:?}", details.logs) };
    let line = plain(&line);
    assert!(line.contains("442.76") && line.contains("Fig Tree") && line.contains("9.02 Logs") && line.contains("Axe throw -50%"), "{line}");
    assert_eq!(details.lines(2000).len(), 3);
    assert!(details.lines(20_000).is_empty());
    assert_eq!(details.hear("Someone: hello", 1002), Part::Other);
}

#[test]
fn a_tree_gift_becomes_one_line() {
    let world = world();
    let bar = format!("§2§l{}", "▬".repeat(64));
    let mut gifts = Gifts::default();
    let over = texts(&["§aForest Essence §8x4\n§9Signal Enhancer §7(0.4%)\n§3+1,200 Foraging Experience"]);
    assert_eq!(gifts.hear(&bar, &[], 1000), Told::Some);
    assert_eq!(gifts.hear("            §2§lTREE GIFT", &[], 1000), Told::Some);
    assert_eq!(gifts.hear("  §7You helped cut §a100% §7of the §6Fig Tree§7.", &[], 1000), Told::Some);
    assert_eq!(gifts.hear("  §e+5 rewards gained!", &over, 1001), Told::Some);
    let Told::Whole(gift) = gifts.hear(&bar, &[], 1001) else { panic!("it is whole") };
    assert_eq!((gift.tree.as_str(), gift.part.as_str(), gift.rewards), ("Fig Tree", "100%", 5));
    assert_eq!(gift.items, [("Forest Essence".to_owned(), 4), ("Signal Enhancer".to_owned(), 1)]);
    let line = plain(&gift.line(&|key| world.say(key)));
    assert_eq!(line, "Fig Tree 100%: 5 récompenses");
    // A bar of something else is given back, at once or when nothing follows.
    assert_eq!(gifts.hear(&bar, &[], 9000), Told::Some);
    assert_eq!(gifts.hear("§eSomething else", &[], 9001), Told::Back(bar.clone()));
    assert_eq!((gifts.hear(&bar, &[], 9100), gifts.late(9200), gifts.late(9500)), (Told::Some, None, Some(bar)));
    assert_eq!(trees::timber("TIMBER! You felled the entire tree!").map(|t| t.0), Some("TIMBER!".into()));
    assert_eq!(trees::timber("Wow! Nice"), None);
}

#[test]
fn the_forests_have_their_trackers() {
    let world = world();
    let mut hauls = Hauls::default();
    hauls.at(&world, "woods.json".into());
    for (kind, name, n) in [(Kind::Trees, RUNS, 2), (Kind::Trees, WHOLE, 1), (Kind::Trees, "Enchanted Book (Missile I)", 1), (Kind::Hunt, RUNS, 1), (Kind::Hunt, "Birries Shard", 3), (Kind::Fusion, RUNS, 1), (Kind::Fusion, "Bolt Shard", 2)] {
        hauls.add(kind, name, n, 1000);
    }
    let prices = Default::default();
    for (kind, words) in [(Kind::Trees, ["Arbres", "Tree Gifts"]), (Kind::Hunt, ["Chasse", "Captures"]), (Kind::Fusion, ["Fusion", "Fusions"])] {
        let all = plain(&hauls.lines(kind, false, &prices, &DATA, &|key| world.say(key)).join("\n"));
        assert!(words.iter().all(|w| all.contains(w)), "{all}");
    }
    assert!(hauls.since(Kind::Trees, 300_000, 200_000) && !hauls.since(Kind::Trees, 300_000, 400_000));
}

#[test]
fn a_perk_tells_what_it_took() {
    let world = world();
    let perk = |level: u32| vec!["§aSweep".to_owned(), format!("§7Level {level}§8/50"), String::new(), "§a§lENABLED".into()];
    let tip = plain(&hotf::tip(&perk(3), &|key| world.say(key)).join("\n"));
    // 2^3 and 3^3.
    assert!(tip.contains("Whispers dépensés: 35/") && tip.contains("10 prochains niveaux") && tip.contains("Jusqu'au max"), "{tip}");
    let full = plain(&hotf::tip(&perk(50), &|key| world.say(key)).join("\n"));
    assert!(full.contains("(100,0%)") && !full.contains("Jusqu'au max"), "{full}");
    assert!(hotf::tip(&texts(&["§aMole", "§7Level 3"]), &|key| world.say(key)).is_empty());
    assert_eq!(hotf::told(&texts(&["§7Forest Whispers: §31,234,567"]), "Forest Whispers:"), Some(1_234_567));
    assert_eq!(hotf::daily("New buff: Gain +10∮ Sweep."), Some((Daily::Lottery, "+10∮ Sweep".into())));
    assert_eq!(hotf::daily("New buff: Gain 2x Honeycomb").map(|d| d.0), Some(Daily::Beekeeper));
}

#[test]
fn the_beacon_is_tuned() {
    let none = || None::<(String, Vec<String>)>;
    let menu = |goal: usize, own: &str, speed: u32| {
        let mut slots: Vec<_> = (0..54).map(|_| none()).collect();
        slots[10 + goal] = Some(("minecraft:lime_stained_glass_pane".into(), vec![]));
        slots[29] = Some((format!("minecraft:{own}_stained_glass_pane"), vec![]));
        slots[46] = Some(("minecraft:dye".into(), vec![]));
        slots[48] = Some(("minecraft:arrow".into(), vec![format!("§7Current speed: §a{speed}")]));
        slots[50] = Some(("minecraft:note_block".into(), texts(&["§7Current pitch: §aLow"])));
        slots
    };
    let mut tuner = Tuner::default();
    assert_eq!(tuner.read(&menu(0, "magenta", 1), 1000).iter().map(|t| t.text.as_str()).collect::<Vec<_>>(), ["+3", "?", "?"]);
    isles::note(1.492_06);
    // It moved after thirty ticks: the third speed.
    let tags = tuner.read(&menu(1, "white", 1), 2500);
    assert_eq!(tags.iter().map(|t| (t.slot, t.text.as_str())).collect::<Vec<_>>(), [(46, "+5"), (48, "+2"), (50, "+2")]);
    assert_eq!(tuner.read(&menu(1, "lime", 3), 2550)[0].text, "OK");
    tuner.close();
    assert!(tuner.read(&[], 1).is_empty());
    let mut draw = Screen { clips: Vec::new(), size: [640.0, 360.0], log: "B\n".into() };
    woods::draw_tags(&mut draw, &tags, &|n| Some([240.0 + 18.0 * (n % 9) as f32, 100.0]));
    let deals = [("§aFig Log".to_owned(), "§612,3k Coins".to_owned()), ("§9Signal Enhancer".to_owned(), "§c-4,1k Coins".to_owned())];
    woods::draw_deals(&mut draw, &deals, "Coins par coupon", [240.0, 60.0, 176.0, 222.0]);
    assert!(draw.log.contains("Signal Enhancer") && draw.log.contains("Coins par coupon"));
    hud_tests::picture("hql-woods", &draw.log);
}

#[test]
fn the_temples_are_solved() {
    assert_eq!(isles::faces("minecraft:lime_glazed_terracotta[facing=south]"), Some(2));
    // As many clicks bring any arrow to its place, never more than two.
    for wall in 0..4 {
        for floor in 0..4 {
            assert!(isles::clicks(wall, floor).abs() <= 2);
        }
        assert_eq!((0..4).filter(|floor| isles::clicks(wall, *floor) == 0).count(), 1);
    }
    let counts = [("red", 12), ("blue", 3), ("lime", 7), ("white", 1)].map(|(c, n)| (c.to_owned(), n)).into();
    let order: Vec<_> = isles::order(&counts).into_iter().map(|(n, at)| (n, isles::BUTTON.iter().find(|b| b.1 == at).unwrap().0)).collect();
    assert_eq!(order, [(1, "blue"), (2, "lime"), (3, "red")]);
}

#[test]
fn the_honey_is_timed_and_kept() {
    let world = world();
    let mut honey = Honey::default();
    honey.at("honey.txt".into(), |_| None);
    assert!(honey.hear("You stick your hand into the honeyhive and find nothing", TORRHUS, [0; 3], 1000));
    assert!(honey.pot("§6Fig Critter in: §e45m 3s", GALATEA, [10, 70, 10], 1000) && !honey.pot("§6Fig Critter in: §e45m 2s", GALATEA, [10, 70, 10], 1001));
    let lines = plain(&honey.lines(1000, &|key| world.say(key)).join("\n"));
    assert!(lines.contains("Honeyhives: ") && lines.contains("(Galatea): 45:03"), "{lines}");
    let mut again = Honey::default();
    let text = honey.text();
    again.at("honey.txt".into(), |_| Some(text));
    assert_eq!((again.refill, &again.pots), (honey.refill, &honey.pots));
    assert!(again.due(1500).is_empty());
    assert_eq!((again.due(3800), again.due(3801), again.due(4700)), (vec![Ready::Pot(GALATEA.into())], vec![], vec![Ready::Hives]));
    assert!(again.hear("HONEY TREE! A Bluebird has appeared near your tree!", GALATEA, [12, 70, 10], 4800) && again.pots.is_empty());
}

#[test]
fn contests_and_quests_are_heard() {
    let left = |line: &str| isles::contest(line).map(|l| l.map(|l| plain(&l)));
    assert_eq!(left("[NPC] Agatha: You reached the GOLD Bracket!"), Some(Some("Agatha: GOLD Bracket".into())));
    assert_eq!((left("[NPC] Agatha: Come see me at the shop"), left("Someone: Keep it up!")), (Some(None), None));
    assert_eq!(isles::quest("You must complete the Into the Woods Quest to use this!").map(|q| (q.0, q.1)), Some(("Charlie", "The Park")));
    assert_eq!(isles::quest("Hello there"), None);
    let mut guide = crate::souls::Guide::new("The Park", isles::QUESTS[4].3).unwrap();
    guide.track([-276.0, 82.0, -17.0]);
    assert!(guide.path().len() > 5);
}

#[test]
fn shards_are_counted_to_the_goal() {
    let gain = |line: &str| hunt::gain(line).map(|g| (g.name, g.n, g.fused));
    assert_eq!(gain("§aYou caught x3 §fBirries Shards§a!"), Some(("Birries".into(), 3, false)));
    assert_eq!(gain("§aYou caught a §fBirries Shard§a!"), Some(("Birries".into(), 1, false)));
    assert_eq!(gain("FUSION! You obtained Bolt Shard x2!"), Some(("Bolt".into(), 2, true)));
    assert_eq!(gain("[MVP+] Someone: You caught a Birries Shard!"), None);
    let Some(Order::Want(mut goal)) = hunt::order("/hql shard birries 4") else { panic!("it is a shard") };
    assert_eq!((goal.name.as_str(), goal.want), ("Birries", 4));
    let one = |n| Gain { name: "Birries".into(), n, fused: false };
    assert!(!goal.count(&one(3)) && goal.count(&one(3)) && !goal.count(&one(1)));
    assert_eq!((plain(&goal.line()), Goal::read(&goal.text())), ("Birries: 7/4".into(), Some(goal)));
    assert_eq!((hunt::order("hql shard stop"), hunt::order("hql shard nothing such 3"), hunt::order("hql shards")), (Some(Order::Stop), Some(Order::Help), None));
}

#[test]
fn the_shulkers_are_visited_once() {
    let mut tour = Tour::default();
    let places = Tour::places(GALATEA);
    let feet = |at: [i32; 3]| at.map(|n| f64::from(n) + 0.5);
    tour.follow(GALATEA, feet(places[0]), &[feet(places[0])]);
    assert_eq!(tour.next, Some(places[0]), "it is there");
    let mut seen = std::collections::BTreeSet::new();
    for _ in places {
        let at = tour.next.unwrap();
        assert!(seen.insert(at));
        tour.follow(GALATEA, feet(at), &[]);
    }
    assert_eq!(seen.len(), places.len());
}

#[test]
fn the_safari_has_its_list() {
    assert_eq!((hunt::biome(" ⏣ Haunted Biome"), hunt::biome("Haunted")), (Some(2), None));
    let mut safari = Safari::default();
    let forest = hunt::BIOMES[1].4;
    let done: Vec<_> = forest.iter().chain(forest).map(|c| safari.catch(c)).collect();
    assert_eq!(done.iter().flatten().count(), 1, "told once: {done:?}");
    let lines = plain(&safari.lines(Some(1)).join("\n"));
    assert!(lines.contains("(9/37)") && lines.contains("Forest: 9/9") && lines.contains("✔ Macaw"), "{lines}");
    let mut hides = Hideyho::default();
    hides.hear("[MOB] Hideyho: Hehe, you found me!", [37.0, 69.0, -16.0], 1000);
    hides.hear("[MOB] Hideyho: No peeking!", [0.0; 3], 1000);
    assert_eq!((hides.places(1500).len(), hides.places(3000).len()), (0, 19));
    hides.follow([1.5, 70.5, -53.5], 3000);
    assert_eq!(hides.places(3000).len(), 18);
    assert_eq!(hunt::beast("minecraft:bat", "Critter Safari", Some(2)).map(|b| b.name), Some("Bloodbat"));
    assert!(hunt::beast("minecraft:bat", GALATEA, None).is_none());
}

#[test]
fn the_fusion_keys_find_their_button() {
    let mut names = vec![String::new(); 54];
    assert_eq!(woods::fuse_slot("Confirm Fusion", &names, false), None);
    (names[33], names[47]) = ("Fuse".into(), "Repeat Previous Fusion".into());
    assert_eq!((woods::fuse_slot("Fusion Box", &names, true), woods::fuse_slot("Fusion Box", &names, false)), (Some(47), None));
    assert_eq!((woods::fuse_slot("Confirm Fusion", &names, false), woods::fuse_slot("Large Chest", &names, true)), (Some(33), None));
}

#[test]
fn the_party_is_known() {
    use crate::party::joined;
    assert_eq!((joined("You left the party."), joined("Someone joined the party."), joined("Someone: party?")), (Some(false), Some(true), None));
}

/// One test for all of it: what is silenced is the game's, not a player's.
#[test]
fn sounds_are_silenced_one_by_one() {
    let world = world();
    let which = |id: &str, loud: f32| sounds::switch(id, loud).map(|n| sounds::SOUNDS[n].0);
    assert_eq!((which("entity.phantom.flap", 1.0), which("entity.firework_rocket.blast", 20.0), which("entity.firework_rocket.blast", 1.0)), (Some("snd_phantom"), Some("snd_fusion"), Some("snd_firework")));
    assert_eq!(which("some.new_sound", 1.0), None);
    // The one that says it best, not one of its kind.
    assert_eq!((which("entity.enderman.teleport", 1.0), which("entity.enderman.scream", 1.0), which("entity.zombie_nautilus.hurt", 1.0), which("entity.cow.step", 1.0)), (Some("snd_teleport"), Some("snd_enderman"), Some("snd_nautilus"), Some("snd_farm")));
    assert_eq!((which("block.oak_door.open", 1.0), which("block.moss.break", 1.0), which("block.ladder.step", 1.0)), (Some("snd_doors"), Some("snd_plants"), Some("snd_steps")));
    let phantom = "minecraft:entity.phantom.flap";
    assert!(!sounds::mutes(phantom, 1.0, false), "not on SkyBlock yet");
    sounds::follow(&world, true, &|key| key != "snd_phantom" && key != "snd_pling");
    assert!(sounds::mutes(phantom, 1.0, false) && !sounds::mutes("minecraft:entity.bat.hurt", 1.0, false));
    assert!(sounds::mutes("block.note_block.pling", 1.0, false) && !sounds::mutes("block.note_block.pling", 1.0, true), "HQL's own still ring");
    assert_eq!(sounds::list(&world)[0], "block.note_block.pling");
    let bat = sounds::list(&world).into_iter().find(|s| *s == "entity.bat.hurt").unwrap();
    // From the settings, where each has its switch.
    let mut p = Player::new(640.0, 360.0, 166.0);
    p.look();
    p.point(|a| a == Action::Settings);
    p.click(0);
    p.ui.menu.pick(crate::settings::SOUND);
    p.look();
    p.point(|a| a == Action::Fold("hql.sound.heard"));
    p.click(0);
    while !p.look().contains("entity.bat.hurt") || !p.ui.zones().iter().any(|z| z.1 == Action::Hush(bat) && z.0[3] >= 15.0) {
        assert!(p.ui.wheel(&crate::DATA, p.mouse, -1.0));
    }
    p.point(|a| a == Action::Hush(bat));
    assert!(p.click(0) && sounds::hushed(bat) && sounds::mutes("minecraft:entity.bat.hurt", 1.0, false));
    assert!(p.world.load("sounds.txt").is_some_and(|t| t.contains(bat)));
    hud_tests::picture("hql-set-heard", &p.look());
    assert!(p.click(0) && !sounds::hushed(bat));
    sounds::follow(&world, false, &|_| true);
    assert!(!sounds::mutes(phantom, 1.0, false));
}

#[test]
fn the_forest_settings_show() {
    use crate::settings::{GALATEA, HUNT, SAFARI, TORRHUS, WOODS};
    for (name, section) in [("woods", WOODS), ("galatea", GALATEA), ("torrhus", TORRHUS), ("hunt", HUNT), ("safari", SAFARI)] {
        let mut p = Player::new(640.0, 360.0, 166.0);
        p.look();
        p.point(|a| a == Action::Settings);
        p.click(0);
        p.ui.menu.pick(section);
        p.look();
        let log = p.look();
        assert!(log.contains("Foraging"), "{log}");
        hud_tests::picture(&format!("hql-set-{name}"), &log);
    }
}
