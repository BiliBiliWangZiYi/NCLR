use super::{Player, Screen};
use crate::hud::{self, Hud, Kind, Move, auction, clock, started};
use crate::ui::Action;

/// For the eye.
pub fn picture(name: &str, log: &str) {
    if let Some(dir) = std::env::var_os("HQL_PREVIEW").map(std::path::PathBuf::from) {
        std::fs::write(dir.join(format!("{name}.txt")), log).unwrap();
    }
}
fn seen(hud: &mut Hud, now: u64, skyblock: bool) -> String {
    let mut draw = Screen { clips: Vec::new(), size: [640.0, 360.0], log: "B\n".into() };
    hud.draw(&mut draw, now, true, skyblock);
    draw.log
}

#[test]
fn what_an_ability_takes_shows_by_the_mana() {
    let mut hud = Hud::default();
    let full = "§c100/100❤     §b500/500✎ Mana";
    let cast = |mana: u32| format!("§c100/100❤     §b-250 Mana (§6Wither Impact§b)     §b{mana}/500✎ Mana");
    hud.read_bar(full);
    assert!(!seen(&mut hud, 1, true).contains("-250"));
    hud.read_bar(&cast(250));
    assert!(seen(&mut hud, 100, true).contains("-250"));
    // The same line again, as the mana comes back, is not another cast.
    hud.read_bar(&cast(260));
    assert!(!seen(&mut hud, 1700, true).contains("-250"));
    hud.read_bar(&cast(270));
    assert!(!seen(&mut hud, 1800, true).contains("-250"));
    // Mana taken again is.
    hud.read_bar(&cast(20));
    assert!(seen(&mut hud, 1900, true).contains("-250"));
}

#[test]
fn the_action_bar_gives_the_bars() {
    let mut hud = Hud::default();
    let line = "§c4766/4766❤     §a436§a❈ Defense     §b1351/1351✎ Mana";
    assert_eq!(hud.read_bar(line), "");
    let all = seen(&mut hud, 1, true);
    for value in ["4766", "436", "1351"] {
        assert!(all.contains(&format!("\t{value}\n")), "no {value} in {all}");
    }
    assert!(hud.replaces(Kind::Health) && !hud.replaces(Kind::Xp));
    // What is no bar stays, colours and all.
    let mixed = "§c1,200/2,400❤     §3+12 Combat (1,234/5,000)     §b90/1,351✎ Mana";
    assert_eq!(hud.read_bar(mixed), "§3+12 Combat (1,234/5,000)");
    assert!(seen(&mut hud, 2, true).contains("\t1200\n"));
    // Vitality, by its sign or by its colour where the sign is Hypixel's own; secrets are neither.
    assert_eq!(hud.read_bar("§c10/20❤     §4117/117♨     §75/10 Secrets"), "§75/10 Secrets");
    assert!(seen(&mut hud, 3, true).contains("\t117\n"));
    assert_eq!(hud.read_bar("§c10/20\u{e010}     §490/117\u{e011}     §a77\u{e012}     §b5/6\u{e013} Mana"), "");
    let all = seen(&mut hud, 4, true);
    assert!(["10", "90", "77", "5"].iter().all(|v| all.contains(&format!("\t{v}\n"))), "{all}");
    assert_eq!(hud.read_bar("§e§lDrill Fuel 3,000/3,000"), "§e§lDrill Fuel 3,000/3,000");
    // Elsewhere there are none.
    assert!(!seen(&mut hud, 5, false).contains("\t90\n"));
    hud.forget();
    assert!(!hud.replaces(Kind::Health));
}

#[test]
fn frames_and_ticks_are_counted() {
    let mut hud = Hud::default();
    (0..=100).for_each(|n| hud.frame(5000 + n * 10));
    assert!(seen(&mut hud, 1, false).contains("\t100\n"));
    // A server at 15 ticks a second: the game counts 20 of its own, put right each second.
    let slow = |hud: &mut Hud, from: i64| (0..12).for_each(|n| hud.age(1000 * n as u64, Some(from + n * 15)));
    slow(&mut hud, 700);
    assert!(seen(&mut hud, 1, false).contains("\t15,0\n"));
    // Another server's world is as old as it is.
    hud.age(12_000, Some(9_000_000));
    assert!(!seen(&mut hud, 1, false).contains("\t15,0\n"));
}

#[test]
fn the_ping_is_the_mean_of_the_last_answers() {
    let mut hud = Hud::default();
    [900, 40, 50, 60].into_iter().for_each(|trip| hud.answered(trip));
    assert!(seen(&mut hud, 1, false).contains("\t50\n"));
    hud.unanswered();
    assert!(!seen(&mut hud, 1, false).contains("\tMS\n"));
}

#[test]
fn the_dark_auction_is_five_minutes_before_the_hour() {
    assert_eq!((auction(0), auction(3299), auction(3300), auction(3301)), (3300, 1, 3600, 3599));
    assert_eq!(clock(auction(7200 + 3000)), "05:00");
    let (mut hud, say) = (Hud::default(), |_: &str| "dans {}".to_owned());
    let all = |_: &str| true;
    hud.watch(7200 + 2999, 100, &all, &say);
    assert!(!hud.rings && !seen(&mut hud, 100, true).contains("Dark"));
    hud.watch(7200 + 3000, 1000, &all, &say);
    assert!(std::mem::take(&mut hud.rings) && seen(&mut hud, 1001, true).contains("dans 05:00"));
    // Once an hour.
    hud.watch(7200 + 3001, 2000, &all, &say);
    assert!(!hud.rings && !seen(&mut hud, 9001, true).contains("Dark"));
    hud.watch(10_800 + 3100, 90_000, &all, &say);
    assert!(hud.rings);
}

#[test]
fn an_event_is_what_the_server_says_starts() {
    assert_eq!(started("     RAFFLE STARTED!"), Some("Raffle"));
    assert_eq!(started("▬▬▬\n   2X POWDER STARTED!\n   Mine!\n▬▬▬"), Some("2x Powder"));
    assert_eq!(started("   RAFFLE ENDED!"), None);
    assert_eq!(started("[MVP+] Someone: RAFFLE STARTED!"), None);
}

#[test]
fn hud_moves_each_block_and_keeps_it() {
    let mut p = Player::new(640.0, 360.0, 166.0);
    p.ui.show_hud();
    let first = p.look();
    picture("hql-hud-edit", &first);
    // All of them have a sample; none is over the edge.
    let mut picks = std::collections::BTreeSet::new();
    let all: Vec<_> = (0..hud::COUNT).filter(|n| !p.ui.hud.has(*n)).collect();
    all.iter().for_each(|n| p.ui.hud.flip(&p.world, *n));
    p.ui.hud.diana[0] = vec!["Profit".into()];
    for (n, area) in ["Hub", "Crystal Hollows", "Dwarven Mines", "Mineshaft", "Galatea", "Critter Safari", "Crimson Isle", "Garden", "Backwater Bayou", "Jerry's Workshop", "Private Island", "The Rift", "The End", "Kuudra", "Spider's Den", "The Farming Islands"].into_iter().enumerate() {
        *p.world.area.borrow_mut() = area.into();
        let log = p.look();
        picks.extend(p.ui.zones().iter().filter_map(|z| if let Action::Hud(Move::Pick(n)) = z.1 { Some(n) } else { None }));
        picture(&format!("hql-hud-area-{n}"), &log);
    }
    assert_eq!(picks.len(), hud::COUNT);
    all.iter().for_each(|n| p.ui.hud.flip(&p.world, *n));
    p.ui.hud.diana = Default::default();
    p.world.area.borrow_mut().clear();
    p.look();
    let place = |p: &Player, n: usize| p.ui.zones().iter().find(|z| z.1 == Action::Hud(Move::Pick(n))).unwrap().0;
    let from = place(&p, 0);
    p.point(|a| a == Action::Hud(Move::Pick(0)));
    p.look();
    assert!(p.click(0));
    p.look();
    assert_eq!(place(&p, 0), from, "taken, it does not jump");
    p.mouse = [639.0, 359.0];
    p.look();
    p.ui.hud.release(&p.world);
    let there = place(&p, 0);
    assert!(there[0] > 590.0 && there[1] > 340.0, "{there:?}");
    // Let go of, it stays; hidden with the other button, and both are kept.
    p.mouse = [300.0, 5.0];
    p.look();
    assert_eq!(place(&p, 0), there);
    p.point(|a| a == Action::Hud(Move::Pick(1)));
    p.look();
    p.click(1);
    let mut again = Hud::default();
    again.load(&p.world);
    (again.ping, again.time) = (Some(50), "14:05".into());
    (0..=100).for_each(|n| again.frame(5000 + n * 10));
    let drawn = seen(&mut again, 1, true);
    assert!(!drawn.contains("\tMS\n") && drawn.contains("\t14:05\n"));
    let x = |end: &str| drawn.lines().find(|l| l.ends_with(end)).unwrap().split('\t').nth(1).unwrap().parse::<f32>().unwrap();
    assert!(x("\t100") < x("\tFPS"), "the number comes before its unit");
    let line = drawn.lines().find(|l| l.ends_with("\tFPS")).unwrap();
    assert!(line.split('\t').nth(1).unwrap().parse::<f32>().unwrap() > 590.0, "{line}");
    p.point(|a| a == Action::Hud(Move::Reset));
    p.click(0);
    p.look();
    assert_eq!(place(&p, 0), from);
    p.point(|a| a == Action::Hud(Move::Shut));
    p.click(0);
    assert!(!p.ui.hud.editing());
}

/// The editor shows what is of use where the player is, and all of that can be moved.
#[test]
fn the_editor_shows_the_blocks_of_the_place() {
    let place = |p: &Player, n: usize| p.ui.zones().iter().find(|z| z.1 == Action::Hud(Move::Pick(n))).map(|z| z.0);
    let mine = |n: usize| hud::MINES_AT + n;
    let wood = |n: usize| hud::WOODS_AT + n;
    let tools = [mine(8), mine(9), mine(10), mine(11)];
    let all: Vec<usize> = (hud::DIANA[0]..hud::ALERT).collect();
    let areas = [("Hub", (0..5).map(|n| hud::SLAY_AT + n).chain((7..16).filter(|n| *n != 10).map(|n| hud::FEST_AT + n)).collect()), ("Crystal Hollows", vec![hud::MAP, mine(0), mine(1), mine(2)]), ("Dwarven Mines", vec![mine(4), mine(5), mine(6), mine(7)]), ("Mineshaft", vec![mine(4), mine(6), mine(7)]), ("Galatea", [0, 1, 2, 4, 5, 7].map(wood).into()), ("Critter Safari", [5, 7, 8].map(wood).into()), ("Garden", (0..crate::garden::TEXTS).filter(|n| ![3, 13].contains(n)).map(|n| hud::FARM_AT + n).chain([hud::FEST_AT + 6]).collect()), ("Crimson Isle", (0..6).map(|n| hud::SLAY_AT + n).chain((0..7).map(|n| hud::SEA_AT + n)).collect()), ("Backwater Bayou", [0, 1, 2, 3, 6, 7, 8].map(|n| hud::SEA_AT + n).into()), ("Jerry's Workshop", (3..6).chain([10]).map(|n| hud::FEST_AT + n).collect()), ("Private Island", vec![hud::FEST_AT])];
    for (at, (area, mut wanted)) in areas.into_iter().enumerate() {
        let mut p = Player::new(640.0, 360.0, 166.0);
        *p.world.area.borrow_mut() = area.into();
        if (1..4).contains(&at) {
            wanted.extend(tools);
            wanted.push(hud::FEST_AT + 2);
        }
        wanted.extend((0..crate::zones::TEXTS).filter(|n| crate::zones::belongs(*n, area) && !crate::zones::OFF.contains(n)).map(|n| hud::ZONE_AT + n));
        p.ui.show_hud();
        let log = p.look();
        picture(&format!("hql-hud-place-{at}"), &log);
        let shown: Vec<_> = all.iter().copied().filter(|n| place(&p, *n).is_some()).collect();
        assert_eq!(shown, wanted, "{area}");
        for n in wanted {
            let from = place(&p, n).unwrap();
            // By its corner: another may lie over its middle.
            p.mouse = [from[0] + 0.5, from[1] + 0.5];
            p.ui.hud.press(&p.world, Some(Move::Pick(n)), [640.0, 360.0], p.mouse, false);
            let by = [if from[0] > 320.0 { -30.0 } else { 30.0 }, if from[1] > 180.0 { -30.0 } else { 30.0 }];
            p.mouse = [p.mouse[0] + by[0], p.mouse[1] + by[1]];
            p.look();
            p.ui.hud.release(&p.world);
            p.look();
            let to = place(&p, n).unwrap();
            assert!((to[0] - from[0] - by[0]).abs() < 1.5 && (to[1] - from[1] - by[1]).abs() < 1.5, "{area} {n}: {from:?} {to:?}");
        }
        // Hidden, it stays there to be brought back until the editor closes.
        if at == 1 {
            p.ui.hud.press(&p.world, Some(Move::Pick(hud::MAP)), [640.0, 360.0], p.mouse, true);
            p.look();
            assert!(place(&p, hud::MAP).is_some() && !p.ui.hud.has(hud::MAP));
            p.ui.show_hud();
            p.look();
            assert!(place(&p, hud::MAP).is_none());
        }
    }
}

#[test]
fn all_of_it_is_shown() {
    let mut hud = Hud::default();
    hud.read_bar("§c4766/4766❤     §a436§a❈ Defense     §4117/117♨     §b1351/1351✎ Mana");
    (hud.ping, hud.time, hud.soulflow, hud.speed, hud.xp) = (Some(48), "21:37".into(), Some("12,345".into()), Some(372.0), Some((137, 0.18)));
    (0..=72).for_each(|n| hud.frame(5000 + n * 7));
    (0..12).for_each(|n| hud.age(1000 * n, Some(n as i64 * 20)));
    hud.announce("pop_mines", "Raffle".into(), "L'event vient de commencer !".into(), 10);
    picture("hql-hud", &seen(&mut hud, 20, true));
    let time = hud::local_time();
    assert!(time.len() == 5 && time.as_bytes()[2] == b':');
}

#[test]
fn each_popup_has_its_switch_and_its_time() {
    use crate::settings::NOTIF;
    let mut p = Player::new(640.0, 360.0, 166.0);
    p.look();
    p.point(|a| a == Action::Settings);
    p.click(0);
    p.ui.menu.pick(NOTIF);
    p.look();
    picture("hql-set-notif", &p.look());
    // The look is chosen from a list, over an example of it.
    p.point(|a| a == Action::Fold("hql.notif.style"));
    assert!(p.click(0));
    p.look();
    p.point(|a| a == Action::Set("notif_style", "1"));
    assert!(p.click(0) && p.world.set.borrow().last() == Some(&("notif_style".into(), "1".into())));
    p.ui.hud.clear = true;
    picture("hql-set-notif-clear", &p.look());
    // Never less than a second.
    p.point(|a| a == Action::Stretch(0, true));
    assert!(p.click(0) && p.click(0) && (p.ui.hud.stay(0), p.ui.hud.stay(1)) == (5, 3));
    p.point(|a| a == Action::Stretch(1, false));
    (0..3).for_each(|_| assert!(p.click(0)));
    p.point(|a| a == Action::Stretch(0, false));
    (0..3).for_each(|_| assert!(p.click(0)));
    assert_eq!((p.ui.hud.stay(0), p.ui.hud.stay(1)), (2, 1));
    p.point(|a| a == Action::Set("pop_auction", "false"));
    assert!(p.click(0));
    // The item of an event: another is looked for and taken, kept, and ours comes back.
    use crate::settings::Emblem;
    p.point(|a| a == Action::Emblem(Emblem::Open(0)));
    assert!(p.click(0));
    p.look();
    p.kind("terminator");
    p.look();
    let found = super::DATA.find("TERMINATOR").unwrap();
    let take = Action::Emblem(Emblem::Take(crate::buttons::Icon::Goods(found)));
    for _ in 0..20 {
        if !p.ui.zones().iter().any(|z| z.1 == take && z.0[3] >= 18.0) {
            p.ui.wheel(&super::DATA, [1.0, 1.0], -1.0);
            p.look();
        }
    }
    picture("hql-set-notif-icon", &p.look());
    p.point(|a| a == take);
    assert!(p.click(0) && p.ui.hud.emblem("Dark Auction") == "TERMINATOR");
    p.look();
    let mut kept = Hud::default();
    kept.load(&p.world);
    assert_eq!((kept.emblem("Dark Auction"), kept.emblem("Raffle")), ("TERMINATOR", "MINING_RAFFLE_TICKET"));
    p.point(|a| a == Action::Emblem(Emblem::Open(0)));
    assert!(p.click(0));
    p.look();
    p.point(|a| a == Action::Emblem(Emblem::Home));
    assert!(p.click(0) && p.ui.hud.emblem("Dark Auction") == "MIDAS_SWORD");
    // Escape puts the list away before the window.
    p.look();
    p.point(|a| a == Action::Emblem(Emblem::Open(0)));
    assert!(p.click(0) && p.key("escape", false, None) && p.ui.covers());
    // A whole group goes off at once, and what is in it stays as it was.
    p.ui.hud.quiet = vec!["hql.notif.events"];
    p.ui.hud.announce("pop_auction", "Dark Auction".into(), String::new(), 0);
    p.ui.hud.announce("pop_mines", "Raffle".into(), String::new(), 0);
    let shown = seen(&mut p.ui.hud, 1, true);
    assert!(!shown.contains("Dark Auction") && shown.contains("Raffle"));
    p.look();
    p.point(|a| matches!(a, Action::Set("notifs_events", _)));
    assert!(p.click(0) && p.world.set.borrow().last().unwrap().0 == "notifs_events");
    p.look();
    assert!(!p.ui.zones().iter().any(|z| z.1 == Action::Stretch(0, true)) || p.ui.zones().iter().any(|z| z.1 == Action::Window));
    picture("hql-set-notif-off", &p.look());
    p.click(0);
    // Every one is there to be found.
    let mut left: Vec<_> = (0..hud::NOTICES.len()).collect();
    for _ in 0..140 {
        p.look();
        left.retain(|n| !p.ui.zones().iter().any(|z| z.1 == Action::Stretch(*n, true)));
        p.ui.wheel(&super::DATA, p.mouse, -1.0);
    }
    assert!(left.is_empty(), "{left:?}");
    // Kept, and the popup goes when its time is over.
    let mut again = Hud::default();
    again.load(&p.world);
    assert_eq!((again.stay(0), again.stay(1)), (2, 1));
    again.announce("pop_auction", "Dark Auction".into(), String::new(), 1000);
    assert!(seen(&mut again, 2900, true).contains("Dark Auction") && !seen(&mut again, 3000, true).contains("Dark Auction"));
}

#[test]
fn events_are_framed_and_alerts_are_large() {
    for (name, id) in hud::ICONS {
        assert!(super::DATA.find(id).is_some(), "no {id} for {name}");
    }
    let named = |name: &str| hud::ICONS.iter().any(|i| i.0 == name);
    assert!(crate::calendar::EVENTS.iter().all(|e| named(e.name)));
    assert!(["GOBLIN RAID", "RAFFLE", "MITHRIL GOURMAND", "BETTER TOGETHER", "2X POWDER", "GONE WITH THE WIND"].iter().all(|n| named(started(&format!("{n} STARTED!")).unwrap())));
    let mut hud = Hud::default();
    hud.announce("pop_jacob", "Jacob's Farming Contest".into(), "L'event vient de commencer !".into(), 0);
    let framed = seen(&mut hud, 1, true);
    assert!(framed.contains("\tL'event vient de commencer !\n"), "{framed}");
    // Both at once: neither waits for the other.
    hud.announce("lasso_alert", "REEL !".into(), "Tire maintenant !".into(), 0);
    let both = seen(&mut hud, 1, true);
    let boxes = |log: &str| log.lines().filter(|l| l.starts_with('F')).count();
    assert!(both.contains("\tREEL !\t3\n") && both.contains("Jacob's") && boxes(&both) == boxes(&framed), "{both}");
    picture("hql-notifs", &both);
    // One too long for the screen is only less large.
    let mut hud = Hud::default();
    hud.announce("tree_title", "PETALFALL!".into(), "A very long line that tells of a tree that fell and of all that the player got from it, on and on and on".into(), 0);
    assert!(seen(&mut hud, 1, true).contains("PETALFALL!\t3"));
}
