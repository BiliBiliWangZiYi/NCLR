//! What the zones, the factory, the market and the aids read of the game's words.

use crate::zones::Book;
use crate::{DATA, aids, combat, crimson, factory, market, rift};
use std::collections::HashMap;

fn lines(text: &str) -> Vec<String> {
    text.split('/').map(|l| l.replace('~', "/")).collect()
}

#[test]
fn the_rift_is_read() {
    assert_eq!(rift::left("§a12m30sф Left"), Some(750));
    assert_eq!(rift::left("no time"), None);
    assert_eq!(rift::cube("SPLIT! You need to wait 2h before you can play again."), Some(7200));
    assert_eq!(rift::vermin("You vacuumed a Silverfish!"), Some(0));
    assert!(rift::SOULS.len() > 40 && rift::BUTTONS.len() > 10 && rift::DANCE.len() > 40);
    assert!(rift::WAYS.iter().all(|w| w.points.len() > 5));
    let mut snakes = rift::Snakes::default();
    for x in 0..4 {
        snakes.comes([x, 0, 0], 10);
    }
    snakes.goes([0, 0, 0]);
    assert_eq!((snakes.0.len(), snakes.0[0].body.last()), (1, Some(&[3, 0, 0])));
}
#[test]
fn the_isle_is_read() {
    assert_eq!(crimson::quest("✖ Gusher x3"), Some((false, "Gusher".into(), 3)));
    assert_eq!(crimson::quest("✔ Magmafish x20"), Some((true, "Magmafish".into(), 20)));
    assert_eq!(crimson::belt(3999), ("Green", Some(("Blue", 1))));
    assert_eq!(crimson::belt(7000), ("Black", None));
    assert_eq!(crimson::tier("Kuudra's Hollow (T3)"), Some(3));
    assert_eq!(crimson::loot(&lines("Kuudra Teeth x12")), Some(("Kuudra Teeth".into(), 12.0)));
}
#[test]
fn the_fights_are_read() {
    assert_eq!(combat::mob("[Lv55] Zealot 13,000/13,000❤"), Some(("Zealot".into(), 13_000.0, 13_000.0)));
    assert_eq!(combat::weight(8, 1, 100.0, 100.0), 1100.0);
    assert_eq!(combat::weight(0, 2, 50.0, 100.0), 225.0);
    assert_eq!(combat::beast("Zealot 12: 1,204/2,500"), Some(("Zealot".into(), "Zealot 12".into(), Some((1204.0, 2500.0)))));
    assert_eq!(combat::drop("RARE DROP! Sorrow (+134% ✯ Magic Find)"), Some(("Sorrow".into(), 1)));
    assert_eq!(combat::cast("§b-150 Mana (§6Instant Transmission§b)").as_deref(), Some("Instant Transmission"));
    let sword = lines("Hyperion/Ability: Wither Impact RIGHT CLICK/Teleport/Mana Cost: 300/Cooldown: 5s");
    assert_eq!(combat::abilities(&sword), [("Wither Impact".to_owned(), 5.0, true)]);
}
#[test]
fn damage_is_made_short() {
    let short = combat::damage("✧1,234,567✧").unwrap();
    assert!(short.starts_with("§e✧1") && short.ends_with('✧') && !short.contains("234,567"), "{short}");
    assert!(combat::damage("12,345").unwrap().starts_with("§7"));
    for text in ["999", "Zealot", "13,000/13,000❤", "[Lv55] Zealot", ""] {
        assert_eq!(combat::damage(text), None, "{text}");
    }
}
#[test]
fn the_factory_is_read() {
    let items = [
        lines("1,000,000 Chocolate/1,000 per second"),
        lines("Chocolate Factory VI/Chocolate this Prestige: 4,000,000/Max Chocolate: 60B/Requires 10B Chocolate this Prestige"),
        lines("Rabbit Bro - [120] Director/Cost/1,000 Chocolate"),
        lines("Rabbit Dog - [20] Employee/Cost/1,000 Chocolate"),
        lines("Time Tower VIII/Charges: 1~3/Next Charge: 2h"),
        lines("Chocolate Production/Total Multiplier: 2x"),
    ];
    let works = factory::read(&items).unwrap();
    assert_eq!((works.has, works.rate, works.times, works.most), (1e6, 1000.0, 2.0, 60e9));
    assert_eq!((works.charges, works.charge), (Some((1, 3)), Some(7200)));
    // The same cost: what adds the most comes first.
    assert_eq!(works.raises[0].name, "Rabbit Dog");
    assert_eq!(factory::read(&items[1..]), None);
    // Charges come back one by one, and stop at the most.
    assert_eq!(factory::charged(0, 3, 1000, 500), (0, Some(500)));
    assert_eq!(factory::charged(0, 3, 1000, 1000), (1, Some(8 * 3600)));
    assert_eq!(factory::charged(0, 3, 1000, 1_000_000), (3, None));
    assert_eq!(factory::missing(&lines("Zest/You have not found this rabbit yet!")), Some((0x55_FF55, "hql.choc.any")));
    assert_eq!(factory::missing(&lines("Zest/Found: 3")), None);
    assert_eq!(factory::per_million(3e6, 1e6, 4e6), 500_000.0);
}
#[test]
fn the_factory_goes_on_while_away() {
    let mut book = Book::default();
    assert!(factory::lines(&book, 100, &str::to_owned).is_empty());
    for (key, value) in [("choc.at", 100.0), ("choc.has", 1000.0), ("choc.rate", 10.0), ("choc.most", 2000.0)] {
        book.put(key, value);
    }
    let at = |unix| factory::lines(&book, unix, &str::to_owned).join("\n");
    assert!(at(150).contains("hql.choc.full") && !at(150).contains("hql.choc.now"), "{}", at(150));
    assert!(at(500).contains("hql.choc.now"));
}
#[test]
fn every_minion_gives_something_known() {
    let mut without = Vec::new();
    for n in 0..DATA.items.len() as u32 {
        let id = DATA.item(n).id;
        if !id.ends_with("_GENERATOR_1") {
            continue;
        }
        let name = crate::data::plain(DATA.item(n).name);
        match market::minion(&name).and_then(|m| market::yields(m.0)) {
            None => without.push(name),
            Some(all) => without.extend(all.iter().filter(|d| market::known(&DATA, d.0).is_none()).map(|d| format!("{name}: {}", d.0))),
        }
    }
    assert!(without.is_empty(), "{without:?}");
}
#[test]
fn the_market_is_read() {
    let order = market::Order::read(10, &lines("BUY Enchanted Coal/Worth 1k coins/Order amount: 640x/Filled: 320~640 50%/Price per unit: 1,500.5 coins")).unwrap();
    assert_eq!((order.sells, order.name.as_str(), order.amount, order.done, order.price), (false, "Enchanted Coal", 640.0, 0.5, 1500.5));
    let now = |buy, sell| crate::price::Bazaar { buy, sell };
    assert!(order.beaten(now(2000.0, 1600.0)) && !order.beaten(now(2000.0, 1500.5)));
    let placed = market::placed("[Bazaar] Sell Offer Setup! 64x Enchanted Coal for 6,400 coins.").unwrap();
    assert_eq!((placed.sells, placed.price), (true, 100.0));
    assert!(placed.beaten(now(99.0, 50.0)) && !placed.beaten(now(100.0, 50.0)));
    assert_eq!(market::filled("[Bazaar] Your Buy Order for 64x Enchanted Coal was filled!"), Some((false, "Enchanted Coal")));
    assert_eq!(market::purse("§fPurse: §61,234,567"), Some(1_234_567.0));
    assert_eq!(market::banked("You have withdrawn 500,000 coins! You now have 2 coins in your account!"), Some(-500_000.0));
    assert_eq!(market::bits(&lines("God Potion/Cost/1,500 Bits")), Some(1500.0));
    assert_eq!(market::unmade(&lines("Coal Minion/✔ Tier I/✖ Tier II/✖ Tier III")), Some(2));
    assert_eq!(market::went(r#"[{"avg":5,"time":"2026-12-02"},{"avg":4,"time":"2026-12-01"}]"#), Some(vec![4.0, 5.0]));
    assert!(market::takes("Ophelia", &[lines("Sell Item/Click items in your inventory to sell/them to this Shop!")]) && !market::takes("Backpack", &[lines("Coal")]));
}
#[test]
fn an_npc_is_found_and_pinned() {
    let andrea = aids::stands("ANDREA_NPC");
    assert_eq!(andrea, [("Torrhus Canyon", [-712, 108, 178])]);
    assert!(aids::stands("ANDREA").is_empty() && aids::stands("NOBODY_NPC").is_empty());
    // Every island of the list has its name, every NPC its page.
    let list = include_str!("../assets/hql/npcs.txt");
    for part in list.split('@').skip(1) {
        for npc in part.split_whitespace().skip(1) {
            let id = format!("{}_NPC", npc.split(':').next().unwrap());
            assert!(!aids::stands(&id).is_empty() && DATA.find(&id).is_some(), "{id}");
        }
    }
    aids::turn_pin("ANDREA_NPC");
    assert!(aids::pinned("ANDREA_NPC"));
    aids::turn_pin("ANDREA_NPC");
    assert!(!aids::pinned("ANDREA_NPC"));
}
#[test]
fn tia_trevor_and_the_harp() {
    assert_eq!(aids::relay("[NPC] Tia the Fairy: ✆ The next relay is in the castle ruins!"), Some(1));
    assert_eq!(aids::relay("[NPC] Tia the Fairy: ✆ Hello!"), None);
    assert_eq!(aids::order(&HashMap::from([(10, 1.2), (12, 0.5)])), Vec::<usize>::new());
    assert_eq!(aids::order(&HashMap::from([(10, 1.2), (12, 0.5), (14, 2.0), (16, 0.8)])), [12, 16, 10, 14]);
    assert_eq!(aids::quarry("[NPC] Trevor: You can find your ELUSIVE animal near the Desert Mountain."), Some(("ELUSIVE".into(), "Desert Mountain".into())));
    assert_eq!(aids::theodolite("The target is around 10 blocks above, at a 45 degrees angle!"), Some((10.0, 45.0)));
    assert_eq!(aids::theodolite("The target is around 10 blocks below, at a 45 degrees angle!"), Some((-10.0, 45.0)));
    assert!((aids::around(10.0, 45.0).unwrap() - 10.0).abs() < 1e-6);
    assert_eq!(aids::around(0.0, 0.0), None);
    let mut kinds = vec!["minecraft:black_stained_glass_pane".to_owned(); 54];
    (kinds[39], kinds[30], kinds[20]) = ("minecraft:quartz_block".into(), "minecraft:lime_wool".into(), "minecraft:red_wool".into());
    assert_eq!(aids::harp(&kinds), (vec![39], vec![30]));
    assert!(aids::real(0x1234_5678_9abc_4def_8123_4567_89ab_cdef) && !aids::real(0x1234_5678_9abc_2def_8123_4567_89ab_cdef));
}
#[test]
fn the_hands_of_old() {
    assert_eq!(aids::hand("minecraft:stick", true, 0.0), None);
    assert_eq!(aids::hand("minecraft:bow", true, 0.0), None);
    let (up, turn) = aids::hand("minecraft:bow", false, 0.5).unwrap();
    assert!((up[1] - 0.3).abs() < 1e-6 && turn == [0.0; 3]);
    // However low the game has the hand, the sword is held up in the same place.
    let grip = |equip: f32| {
        let (at, turn) = aids::hand("minecraft:diamond_sword", true, equip).unwrap();
        let held = aids::turned([0.56, -0.52 - equip * 0.6, -0.72], turn);
        [at[0] + held[0], at[1] + held[1], at[2] + held[2]]
    };
    for equip in [0.0, 0.4, 1.0] {
        let at = grip(equip);
        for (is, wanted) in at.into_iter().zip([0.41858, -0.44, -0.57858]) {
            assert!((is - wanted).abs() < 1e-4, "{equip}: {at:?}");
        }
    }
}
