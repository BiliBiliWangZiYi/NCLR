use super::Player;
use super::hud_tests::picture;
use crate::diana::{self, Diana, Kind, Puff};
use crate::hud::Hud;
use crate::mytho::{Mytho, Span, mob, purse};
use crate::party::{self, Ask, Order, Party, Said};
use crate::price::Prices;

const IDS: [i32; 5] = [30, 200, 31, 9, 60];
/// The body of a packet of particles.
fn body(kind: usize, at: [f64; 3], spread: [f32; 3], speed: f32, count: u8) -> Vec<u8> {
    let mut out = if IDS[kind] > 127 { vec![(IDS[kind] & 0x7F | 0x80) as u8, (IDS[kind] >> 7) as u8] } else { vec![IDS[kind] as u8] };
    out.extend([0, 1]);
    at.iter().for_each(|n| out.extend(n.to_be_bytes()));
    spread.iter().chain(&[speed; 3]).for_each(|n| out.extend(n.to_be_bytes()));
    out.extend([count, 0]);
    out
}
fn puff(kind: usize, at: [f64; 3], spread: [f32; 3], speed: f32, count: u8) -> Puff {
    Puff::read(&body(kind, at, spread, speed, count), &IDS).unwrap()
}
const ON: [f64; 3] = [10.5, 71.0, -19.5];
const BLOCK: [i32; 3] = [10, 70, -20];
const FAR: [f64; 3] = [500.0, 70.0, 500.0];

#[test]
fn particles_tell_a_burrow_and_its_kind() {
    assert_eq!(Puff::read(&[5, 0, 0], &IDS), None);
    assert_eq!(Puff::read(&body(2, ON, [0.5, 0.1, 0.5], 0.01, 3)[..20], &IDS), None);
    let mut all = Diana::default();
    all.puff(&puff(0, ON, [0.5, 0.4, 0.5], 0.05, 5), 1);
    assert_eq!((all.burrows()[0].block, all.burrows()[0].kind), (BLOCK, Kind::Unknown));
    for (kind, spread, count, is) in [(1, [0.5, 0.1, 0.5], 4, Kind::Start), (3, [0.35, 0.1, 0.35], 2, Kind::Treasure), (2, [0.5, 0.1, 0.5], 3, Kind::Mob)] {
        all.puff(&puff(kind, ON, spread, 0.01, count), 2);
        assert_eq!((all.burrows().len(), all.burrows()[0].kind), (1, is));
    }
    // The enchantment shows over all of them, and says no more; a footstep or a blow is none.
    all.puff(&puff(0, ON, [0.5, 0.4, 0.5], 0.05, 5), 3);
    all.puff(&puff(2, [50.5, 71.0, 0.5], [0.05, 0.0, 0.05], 0.0, 1), 3);
    assert_eq!((all.burrows().len(), all.burrows()[0].kind), (1, Kind::Mob));
    let colours = [Kind::Unknown, Kind::Start, Kind::Treasure, Kind::Mob].map(Kind::rgb);
    assert_eq!(colours, [0x30_FF50, 0x30_FF50, 0xFF_C21E, 0xFF_3030]);
    // Smoke: it is gone, and what is still in the air doesn't bring it back.
    all.puff(&puff(4, ON, [0.0; 3], 0.01, 5), 10);
    all.puff(&puff(2, ON, [0.5, 0.1, 0.5], 0.01, 3), 500);
    assert!(all.burrows().is_empty());
    all.puff(&puff(2, ON, [0.5, 0.1, 0.5], 0.01, 3), 1500);
    assert_eq!(all.burrows().len(), 1);
    all.clear();
    assert!(all.next(ON).is_none());
}

#[test]
fn a_burrow_goes_once_it_is_dug() {
    let mut all = Diana::default();
    all.puff(&puff(0, ON, [0.5, 0.4, 0.5], 0.05, 5), 1);
    all.puff(&puff(1, [13.5, 71.0, -19.5], [0.5, 0.1, 0.5], 0.01, 4), 1);
    // The first blow frees what is inside, the second ends it.
    all.click(BLOCK, 100);
    all.hear("§c§lOh! §eYou dug out a §2Minos Hunter§e!", [13.5, 72.0, -19.5], 200);
    assert_eq!(all.burrows().iter().find(|b| b.block == BLOCK).unwrap().kind, Kind::Mob);
    all.hear("Party > [MVP+] Someone: You dug out a Griffin Burrow! (2/4)", ON, 250);
    assert_eq!(all.burrows().len(), 2);
    all.hear("§eYou dug out a Griffin Burrow! §7(2/4)", [13.5, 72.0, -19.5], 300);
    assert_eq!(all.burrows().iter().map(|b| b.block[0]).collect::<Vec<_>>(), [13]);
    // Without a click on one, the nearest; none that is far.
    all.hear("You finished the Griffin burrow chain! (4/4)", FAR, 9000);
    assert_eq!(all.burrows().len(), 1);
    all.hear("You finished the Griffin burrow chain! (4/4)", [14.0, 72.0, -19.0], 9000);
    assert!(all.burrows().is_empty());
}

/// The particles of a spade used at `eye` towards `look`, for a burrow at `block`.
fn throw(eye: [f64; 3], look: [f64; 3], block: [i32; 3], many: usize) -> Vec<[f64; 3]> {
    let first: [f64; 3] = std::array::from_fn(|n| eye[n] + look[n]);
    let end = [f64::from(block[0]) + 0.5, f64::from(block[1]) + 1.0, f64::from(block[2]) + 0.5];
    let (one, two) = ([first[0] + 4.0 * look[0], first[1] + 4.0 * look[1] + 3.0, first[2] + 4.0 * look[2]], [end[0], end[1] + 3.0, end[2]]);
    let on = |t: f64| -> [f64; 3] { std::array::from_fn(|n| (1.0 - t).powi(3) * first[n] + 3.0 * (1.0 - t).powi(2) * t * one[n] + 3.0 * (1.0 - t) * t * t * two[n] + t.powi(3) * end[n]) };
    let away = |a: [f64; 3], b: [f64; 3]| (0..3).map(|n| (a[n] - b[n]).powi(2)).sum::<f64>().sqrt();
    let long: f64 = (0..19).map(|n| away(on(f64::from(n) * 0.05), on(f64::from(n + 1) * 0.05))).sum();
    (0..many).map(|i| on(i as f64 / (long / 1.8875))).collect()
}
#[test]
fn the_spade_points_to_the_very_block() {
    let eye = [-2.3, 71.62, 14.8];
    for (block, angles) in [([90, 68, -140], [-147.0, 4.0]), ([-160, 80, 30], [80.0, -12.0]), ([12, 70, 40], [-20.0, 25.0]), ([-3, 74, -190], [60.0, 10.0])] {
        let look = crate::etherwarp::look(angles);
        let points = throw(eye, look, block, 12);
        assert_eq!(diana::exact(&points, eye, look), Some(block));
        // About there, from the shape alone.
        let about = diana::rough(&throw(eye, look, block, 14)).unwrap();
        let off = (0..3).map(|n| f64::from(about[n] - block[n]).powi(2)).sum::<f64>().sqrt();
        assert!(off < 12.0, "{about:?} for {block:?}");
        // As the game hears them, another player's among them.
        let mut all = Diana::default();
        all.throws(eye, look, 1000);
        for (n, at) in points.iter().enumerate() {
            all.puff(&puff(3, *at, [0.0; 3], -0.5, 2), 1000 + n as u64 * 50);
            all.puff(&puff(3, FAR, [0.0; 3], -0.5, 2), 1000 + n as u64 * 50);
        }
        assert_eq!(all.burrows().iter().map(|b| (b.block, b.kind)).collect::<Vec<_>>(), [(block, Kind::Guess)]);
        // The real one takes its place; without any, it goes once the player has been there.
        let top = block.map(|n| f64::from(n) + 0.5);
        all.tick(top, 5000, &|_| Some(true));
        assert_eq!(all.burrows().len(), 1);
        all.tick(top, 9000, &|_| Some(true));
        assert!(all.burrows().is_empty());
    }
    // Points of no such curve don't pass for one.
    let straight: Vec<_> = (0..12).map(|n| [f64::from(n) * 1.9, 70.0, 0.0]).collect();
    assert_eq!(diana::exact(&straight, [-1.0, 70.0, 0.0], [1.0, 0.0, 0.0]), None);
}

#[test]
fn marks_are_in_the_colour_of_the_burrow() {
    let mut all = Diana::default();
    all.puff(&puff(3, ON, [0.35, 0.1, 0.35], 0.01, 2), 1);
    all.puff(&puff(2, [40.5, 71.0, -19.5], [0.5, 0.1, 0.5], 0.01, 3), 1);
    let next = all.next([12.0, 72.0, -19.0]).unwrap();
    assert_eq!(next.block, BLOCK);
    let (quads, lines) = diana::shape(next);
    assert_eq!((quads.len(), quads[0].color & 0xFF_FFFF, lines.len()), (6, 0xFF_C21E, 13));
    let line = diana::line(next, [12.0, 72.0, -19.0], [0.0, 0.0, 1.0]);
    assert_eq!((line.from, line.to), ([12.0, 72.0, -18.0], ON));
    assert_eq!(diana::label(next, "Trésor", [10.5, 71.0, -9.5]).0, "Trésor 10m");
}

#[test]
fn the_warp_is_the_one_that_saves_most() {
    let usable = diana::WARPS.each_ref().map(|w| w.on);
    let place = |all: &mut Diana, x: f64, z: f64| all.puff(&puff(2, [x, 71.0, z], [0.5, 0.1, 0.5], 0.01, 3), 1);
    let named = |n: Option<usize>| n.map(|n| diana::WARPS[n].command());
    let mut all = Diana::default();
    let far = [100.5, 72.0, -150.5];
    assert_eq!(all.warp(far, &usable), None);
    place(&mut all, -230.5, 40.5);
    assert_eq!(named(all.warp(far, &usable)).as_deref(), Some("warp castle"));
    // Without it, the Hub; near the burrow, or near where the warp lands, none.
    let none = std::array::from_fn(|n| n == 0);
    assert_eq!(named(all.warp([190.5, 72.0, -150.5], &none)).as_deref(), Some("warp hub"));
    assert_eq!(all.warp([-190.5, 72.0, 40.5], &usable), None);
    assert_eq!(all.warp([-250.0, 130.0, 60.0], &usable), None);
    // Too few blocks saved.
    let mut other = Diana::default();
    place(&mut other, 0.5, -90.5);
    assert_eq!(other.warp([0.5, 72.0, -180.5], &usable), None);
    // The Crypt is slow to leave: only when chosen, and for more.
    let mut crypt = Diana::default();
    place(&mut crypt, -150.5, -110.5);
    let every = [true; 8];
    assert_eq!(named(crypt.warp([100.5, 72.0, -110.5], &every)).as_deref(), Some("warp crypt"));
    assert_ne!(named(crypt.warp([100.5, 72.0, -110.5], &usable)).as_deref(), Some("warp crypt"));
    let mut draw = super::Screen { clips: Vec::new(), size: [640.0, 360.0], log: "B\n".into() };
    diana::draw_warp(&mut draw, "Castle", "V");
    picture("hql-warp", &draw.log);
    assert!(draw.log.contains("Castle") && draw.log.contains("V"));
}

#[test]
fn party_commands_are_the_leaders() {
    let said = |line| party::message(line).and_then(|(from, said)| party::command(from, said));
    assert_eq!(said("Party > [MVP++] Steve_1: !ptme"), Some(Said::Order(Order::Transfer("Steve_1".into()))));
    assert_eq!(said("Party > Alex: !WARP"), Some(Said::Order(Order::Warp)));
    assert_eq!(said("Party > Alex: !allinvit"), Some(Said::Order(Order::AllInvite)));
    assert_eq!(said("Party > Alex: !invit Bob"), Some(Said::Order(Order::Invite("Bob".into()))));
    assert_eq!(said("Party > Alex: !since chim"), Some(Said::Ask(Ask::Since("chim".into()))));
    for no in ["Party > Alex: !invite", "Party > Alex: !invite a;b", "Party > Alex: !invite Bob now", "Party > Alex: warp", "Party > Alex: !ptme Bob", "Guild > Alex: !warp", "Alex: !warp"] {
        assert_eq!(said(no), None, "{no}");
    }
    for (line, sends) in [("!T 1", "joininstance KUUDRA_NORMAL"), ("!t5", "joininstance KUUDRA_INFERNAL")] {
        let Some(Said::Order(order)) = party::command("Alex", line) else { panic!("{line}") };
        let mut p = Party::default();
        p.hear("You have joined Bob's party!", "Me", 0);
        p.order(order.clone(), "Me", 0);
        assert!(p.due(1000).is_empty(), "only the leader's game does");
        p.hear("The party was transferred to Me by Bob", "Me", 1000);
        p.order(order, "Me", 1000);
        assert_eq!(p.due(2000), [sends]);
    }
    for no in ["!f7", "!m7", "!t0", "!t6", "!f", "!f77", "!f7 7", "!é7", "!7", "!dt"] {
        assert_eq!(party::command("Alex", no), None, "{no}");
    }
    let mut p = Party::default();
    // Who leads isn't known: Hypixel is asked, and the order waits for the answer.
    p.order(Order::Warp, "Me", 0);
    assert_eq!((p.due(100), p.due(400)), (vec![], vec!["p list".to_owned()]));
    p.hear("Party Leader: [MVP+] Me ●", "Me", 600);
    assert_eq!(p.due(2000), ["p warp"]);
    // Said twice, done once.
    p.order(Order::Warp, "Me", 5000);
    p.order(Order::Warp, "Me", 5200);
    p.order(Order::Transfer("Me".into()), "Me", 5200);
    p.order(Order::Transfer("Alex".into()), "Me", 5300);
    assert_eq!(p.due(9000), ["p warp", "p transfer Alex"]);
    p.hear("The party was transferred to [VIP] Alex by [MVP+] Me", "Me", 9000);
    assert_eq!(p.leader(), Some("Alex"));
    p.order(Order::AllInvite, "Me", 9100);
    assert!(p.due(20_000).is_empty());
    for (line, leader) in [
        ("Party > Alex: The party was transferred to Me by Alex", Some("Alex")),
        ("[VIP] Alex has promoted [MVP+] Me to Party Leader", Some("Me")),
        ("You left the party.", None),
        ("You have joined [MVP+] Bob's party!", Some("Bob")),
        ("[MVP+] Bob has disbanded the party!", None),
        ("[MVP+] Me invited Bob to the party! They have 60 seconds to accept.", Some("Me")),
        ("The party was transferred to Bob because Me left", Some("Bob")),
    ] {
        p.hear(line, "Me", 30_000);
        assert_eq!(p.leader(), leader, "{line}");
    }
    // The player asks to lead, and warps once they do; at last all the same.
    p.call(31_000);
    p.follow("Me", 31_000);
    assert_eq!(p.due(31_000), ["pc !ptme"]);
    p.follow("Me", 32_000);
    assert!(p.due(32_000).is_empty());
    p.hear("The party was transferred to [MVP+] Me by Bob", "Me", 32_100);
    p.follow("Me", 32_100);
    assert_eq!(p.due(32_100), ["p warp"]);
    p.hear("The party was transferred to Bob by Me", "Me", 33_000);
    p.call(34_000);
    p.follow("Me", 36_900);
    assert_eq!(p.due(36_900), ["pc !ptme"]);
    p.follow("Me", 37_000);
    p.follow("Me", 37_100);
    assert_eq!(p.due(37_100), ["p warp"]);
    // Answers go one after the other.
    p.answer("one", 40_000);
    p.answer("two", 40_000);
    assert_eq!((p.due(40_400), p.due(40_800)), (vec!["pc one".to_owned()], vec!["pc two".to_owned()]));
}

#[test]
fn trackers_count_what_the_chat_says() {
    assert_eq!(mob("Uh oh! You dug out a Minos Inquisitor!"), Some("Minos Inquisitor"));
    assert_eq!(mob("Yikes! You dug out Siamese Lynxes!"), Some("Siamese Lynxes"));
    assert_eq!(mob("Woah! You dug out King Minos!"), Some("King Minos"));
    assert_eq!(mob("RARE DROP! You dug out a Griffin Feather!"), None);
    assert_eq!((purse("§fPurse: §61,234,567 §e(+12)"), purse("Bank: 5M")), (Some(1_234_567), None));
    let world = Player::new(640.0, 360.0, 166.0).world;
    let mut all = Mytho::default();
    all.at(&world, "storage/a/diana.json".into(), 7);
    let mut now = 1000;
    let mut say = |all: &mut Mytho, line: &str| {
        now += 5000;
        all.hear(line, "Me", now);
        now
    };
    for line in [
        "You dug out a Griffin Burrow! (1/4)",
        "Woah! You dug out a Minos Hunter!",
        "You dug out a Griffin Burrow! (2/4)",
        "Wow! You dug out 12,500 coins!",
        "RARE DROP! You dug out a Griffin Feather!",
        "Uh oh! You dug out a Minos Inquisitor!",
        "RARE DROP! Enchanted Book (Chimera I) (+312% ✯ Magic Find)",
        "Woah! You dug out a Minotaur!",
        "Woah! You dug out a Minotaur!",
        "CHARM! You charmed the Harpy and received 2 Harpy Shards!",
        "LOOT SHARE You received a Harpy Shard for assisting Someone!",
        "RARE DROP! Some Other Thing (+10% ✯ Magic Find)",
        "Party > Alex: RARE DROP! You dug out a Griffin Feather!",
    ] {
        say(&mut all, line);
    }
    let of = |all: &Mytho, what| all.count(Span::Event, what);
    for (what, n) in [("burrows", 2), ("mobs", 4), ("Coins", 12_500), ("Griffin Feather", 1), ("Chimera", 1), ("Minotaur", 2), ("Harpy Shard", 3)] {
        assert_eq!(of(&all, what), n, "{what}");
    }
    assert_eq!(all.tell_since("inq").unwrap(), "Mobs since Inq: 2");
    assert_eq!(all.tell_since("chimera").unwrap(), "Inqs since Chimera: 0");
    assert_eq!(all.tell_since("stick").unwrap(), "Minotaurs since Stick: 2");
    assert!(all.tell_since("cake").is_none() && all.tell_since("").unwrap().contains(" | "));
    assert_eq!(all.tell_inquisitors(Span::Event), "Inquisitors: 1 (25,0%)");
    assert_eq!(all.tell_chimeras(Span::Event), "Chimeras: 1 (100,0%)");
    // Another's kill: the creature that was near, and what it leaves.
    let at = say(&mut all, "nothing");
    all.see("Minos Inquisitor", at + 4000);
    say(&mut all, "LOOT SHARE You received loot for assisting Alex!");
    all.hear("RARE DROP! Enchanted Book (Chimera I) (+312% ✯ Magic Find)", "Me", at + 5100);
    assert_eq!((of(&all, "Minos Inquisitor LS"), of(&all, "Chimera LS"), of(&all, "Chimera")), (1, 1, 1));
    assert_eq!(all.tell_chimeras(Span::Event), "Chimeras: 1 (100,0%) +1 LS");
    // The sacks, the inventory and the purse; not what a menu gives.
    let at = at + 6000;
    all.sacks(&[("ANCIENT_CLAW".into(), 12.0), ("BONE".into(), 5.0), ("ENCHANTED_GOLD".into(), -3.0)], at);
    all.carry([0, 3, 0], Some(1000), false, at);
    all.carry([0, 5, 0], Some(1500), false, at + 250);
    all.carry([0, 60, 0], Some(90_000), true, at + 500);
    all.carry([0, 60, 0], Some(9_000_000), false, at + 750);
    assert_eq!((of(&all, "Ancient Claw"), of(&all, "Coins")), (14, 13_000));
    for n in 0..=720 {
        all.tick(at + n * 100);
    }
    assert!((70..=72).contains(&of(&all, "seconds")), "{}", of(&all, "seconds"));
    // Kept with the profile; a new mayor starts over, the total and the counts since stay.
    all.save(&world, at + 90_000);
    let mut again = Mytho::default();
    again.at(&world, "storage/a/diana.json".into(), 7);
    assert_eq!((again.count(Span::Session, "mobs"), again.count(Span::Event, "mobs"), again.count(Span::Total, "mobs")), (0, 4, 4));
    again.at(&world, "storage/a/diana.json".into(), 8);
    assert_eq!((again.count(Span::Event, "mobs"), again.count(Span::Total, "mobs")), (0, 4));
    assert_eq!(again.tell_since("inq").unwrap(), "Mobs since Inq: 2");
    all.restart();
    assert_eq!((all.count(Span::Session, "mobs"), all.count(Span::Event, "mobs")), (0, 4));

    // On the screen.
    let mut hud = Hud::default();
    hud.diana = all.lines(Span::Event, &Prices::default(), &|key| if key == "hql.diana.event" { "Event".into() } else { key.rsplit('.').next().unwrap().to_owned() });
    // The last of the three starts hidden.
    assert_eq!(crate::hud::DIANA.map(|n| hud.has(n)), [true, true, false]);
    hud.flip(&world, crate::hud::DIANA[2]);
    let mut draw = super::Screen { clips: Vec::new(), size: [640.0, 360.0], log: "B\n".into() };
    hud.draw(&mut draw, 1, true, true);
    picture("hql-diana", &draw.log);
    assert!(draw.log.contains("Minos Inquisitor") && draw.log.contains("Chimera") && draw.log.contains("Diana Since"));
    hud.forget();
    assert!(hud.diana.iter().all(Vec::is_empty));
}

#[test]
fn a_mayor_reigns_from_the_end_of_the_election() {
    // Election Over, late in Early Summer of each of SkyBlock's years.
    let unix = 1_798_027_200;
    let next = unix + crate::calendar::EVENTS.iter().find(|e| e.key == "pop_mayor").unwrap().left(unix);
    assert_eq!(crate::calendar::reign(next - 1), crate::calendar::reign(unix));
    assert_eq!(crate::calendar::reign(next), crate::calendar::reign(unix) + 1);
}
#[test]
fn the_theme_is_told_to_mod_menu() {
    use crate::paint::{PRESETS, VANILLA, told};
    assert_eq!((PRESETS[VANILLA].0, told(VANILLA, 0).as_str(), told(0, 0).as_str()), ("vanilla", "vanilla", "own"));
    assert_eq!(told(PRESETS.len(), crate::paint::UNMIXED), "vanilla", "a colour not mixed yet looks like the default");
    assert_eq!((told(2, 0), told(PRESETS.len(), 0xFF12_AB34)), ("#e0453a".to_owned(), "#12ab34".to_owned()));
}

#[test]
fn rare_bosses_are_told_and_left() {
    use crate::boss::{self, Bosses};
    let all = |_: &str| true;
    let mut list = Bosses::default();
    let hear = |list: &mut Bosses, line: &str| list.hear(line, "Me", 1000);
    assert_eq!(hear(&mut list, "Party > [MVP+] Alex: x: -231, y: 73, z: 40 | Minos Inquisitor"), Some("Minos Inquisitor"));
    // Told twice, one's own, the guild's, or no place: nothing new.
    for no in [
        "Party > [MVP+] Alex: x: -230, y: 73, z: 41 | Minos Inquisitor",
        "Party > [MVP+] Me: x: 1, y: 73, z: 40 | Sphinx",
        "Guild > Bob: x: 1, y: 73, z: 40 | Sphinx",
        "Party > Bob: x: 1, y: 73, z: 40",
        "Party > Bob: x: NaN, y: 73, z: 40 | Sphinx",
        "Party > Bob: a Minos Inquisitor!",
    ] {
        assert_eq!(hear(&mut list, no), None, "{no}");
    }
    let first = list.last(all).unwrap().clone();
    assert_eq!((first.from.as_str(), first.at), ("Alex", [-231.0, 73.0, 40.0]));
    // A warp that brings nearer; none once there.
    let usable = diana::WARPS.each_ref().map(|w| w.on);
    assert_eq!(diana::shorter([100.0, 72.0, -150.0], first.at, &usable).map(|n| diana::WARPS[n].command()).as_deref(), Some("warp castle"));
    assert_eq!(diana::shorter([-200.0, 72.0, 40.0], first.at, &usable), None);
    assert_eq!(hear(&mut list, "[VIP] Bob: [SBO] x: 5, y: 70, z: 9 | King Minos"), Some("King Minos"));
    assert_eq!((list.last(all).unwrap().mob, list.last(|m| m != "King Minos").unwrap().mob), ("King Minos", "Minos Inquisitor"));
    // Its owner dies, and it goes; so does one that is no longer where it was.
    hear(&mut list, " ☠ Bob was killed by King Minos.");
    assert_eq!(list.last(all).unwrap().mob, "Minos Inquisitor");
    let there = [-231.0, 74.0, 45.0];
    list.tick(there, &["Minos Inquisitor"], 2000);
    list.tick(there, &[], 3000);
    list.tick(there, &["Minos Inquisitor"], 5000);
    list.tick(there, &[], 8000);
    assert!(list.any());
    list.tick(there, &[], 11_000);
    assert!(!list.any());
    // What we tell is read as it is written, and one far away is forgotten in time.
    assert_eq!(hear(&mut list, &format!("Party > Alex: {}", boss::tell("Sphinx", [1.6, 70.0, -3.2]))), Some("Sphinx"));
    assert_eq!(list.last(all).unwrap().at, [2.0, 70.0, -3.0]);
    list.tick(FAR, &[], 45_000);
    assert!(list.any());
    list.tick(FAR, &[], 46_000);
    assert!(!list.any());

    let mut draw = super::Screen { clips: Vec::new(), size: [427.0, 240.0], log: "B\n".into() };
    boss::draw(&mut draw, &first, FAR, false, 9000);
    assert_eq!(draw.log, "B\n");
    boss::draw(&mut draw, &first, FAR, true, 9000);
    diana::draw_warp(&mut draw, "Castle", "V");
    picture("hql-boss", &draw.log);
    assert!(draw.log.contains("Minos Inquisitor") && draw.log.contains("Alex - ") && draw.log.contains("Castle"));
}