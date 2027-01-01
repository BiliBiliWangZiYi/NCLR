use super::hud_tests::picture;
use super::{Player, Screen};
use crate::missing::{Missing, Place, titled};
use crate::price::{Bazaar, News};
use crate::search::{Search, split};
use crate::ui::{Action, World};
use crate::DATA;

fn kept(id: &str) -> String {
    format!("{{id:\"minecraft:player_head\",components:{{\"minecraft:custom_data\":{{id:\"{id}\",uuid:\"ZOMBIE_RING\"}}}}}}")
}
fn count(m: &mut Missing, items: &[(&str, &str)]) {
    let all: Vec<_> = items.iter().map(|(place, id)| (place.to_string(), kept(id))).collect();
    let price = |id: &str| match id {
        "SPEED_ARTIFACT" => Some(400_000.0),
        "SPEED_RING" => Some(50_000.0),
        "ZOMBIE_ARTIFACT" => Some(1_500_000.0),
        "BAT_ARTIFACT" => Some(9_000_000.0),
        "ASPECT_OF_THE_END" => Some(100_000.0),
        "ASPECT_OF_THE_VOID" => Some(7_000_000.0),
        "RECOMBOBULATOR_3000" => Some(10_000_000.0),
        id if id.starts_with("YOUNG_DRAGON_") => Some(1_000_000.0),
        _ => None,
    };
    m.count(&DATA, price, all.iter().map(|(place, snbt)| (place.clone(), snbt.as_str())));
}

#[test]
fn the_bag_tells_what_it_misses() {
    assert_eq!(titled("(1/3) Accessory Bag", false, false), Some(Place::Bag));
    assert_eq!(titled("Accessory Bag", true, false), None);
    let mut m = Missing::default();
    m.enter("(1/2) Accessory Bag", Place::Bag);
    assert!(m.partly && m.looks(5) && !m.looks(900));
    count(&mut m, &[("accessories_1", "SPEED_TALISMAN"), ("accessories_1", "BAT_ARTIFACT"), ("chest_1", "WOLF_RING"), ("inventory", "ZOMBIE_TALISMAN")]);
    let row = |m: &Missing, id: &str| m.rows.iter().find(|r| r.id == id).cloned();
    assert_eq!(m.done, 1);
    // The best that is sold; what is in a chest only has to be put in the bag.
    let speed = row(&m, "SPEED_ARTIFACT").expect("speed");
    assert!(speed.up && !speed.held && speed.price == Some(400_000.0));
    assert!(row(&m, "ZOMBIE_ARTIFACT").is_some_and(|r| r.up));
    assert!(row(&m, "WOLF_RING").is_some_and(|r| r.held && !r.up && r.price.is_none()));
    assert!(!m.rows.iter().any(|r| r.id == "BAT_ARTIFACT" && r.recomb == 0) && m.rows.iter().filter(|r| r.recomb == 0).count() == m.all - 1);
    // One Recombobulator for each that is in the bag: a legendary turns mythic.
    let recombs = |m: &Missing| m.rows.iter().filter(|r| r.recomb > 0).map(|r| (crate::data::plain(&r.name), r.gain)).collect::<Vec<_>>();
    let all = recombs(&m);
    assert_eq!(m.rows.iter().map(|r| r.recomb).sum::<usize>(), 3, "{all:?}");
    assert_eq!(all[0], ("Recomb x1 [LEGENDARY]".to_owned(), 6.0));
    assert!(m.rows.iter().filter(|r| r.recomb > 0).all(|r| r.id == "RECOMBOBULATOR_3000" && r.item.is_some() && r.price == Some(10_000_000.0)));
    assert!(m.lines().iter().any(|l| *l == Err(("hql.miss.recomb", 3))));
    assert_eq!(m.lines().iter().filter(|l| l.is_err()).count(), 4);
    let last = m.rows.iter().position(|r| r.price.is_none() && !r.held).expect("some aren't sold");
    assert!(m.rows[..last].iter().any(|r| r.recomb > 0) && m.rows[last..].iter().all(|r| r.price.is_none()));
    assert_eq!(m.total, 31_900_000.0);
    assert!(m.rows[0].held);
    // From a talisman to an artifact: only what is more counts. By the price of a point, the order changes.
    assert!(speed.gain > 0.0 && speed.gain < 22.0 && speed.each() == Some(400_000.0 / speed.gain), "{speed:?}");
    assert!(m.rows.iter().all(|r| r.gain > 0.0), "{:?}", m.rows.iter().filter(|r| r.gain <= 0.0).map(|r| r.id).collect::<Vec<_>>());
    m.enter("(2/2) Accessory Bag", Place::Bag);
    assert!(!m.partly);
    // All of them are known, once each.
    let mut ids: Vec<_> = m.rows.iter().filter(|r| r.recomb == 0).map(|r| r.id).collect();
    assert!(m.rows.iter().all(|r| r.item.is_some()), "{:?}", m.rows.iter().filter(|r| r.item.is_none()).map(|r| r.id).collect::<Vec<_>>());
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), m.rows.iter().filter(|r| r.recomb == 0).count());
    // One that has its own isn't there.
    let done = kept("SPEED_TALISMAN").replace("uuid", "rarity_upgrades:1,uuid");
    m.count(&DATA, |_| Some(1.0), [("accessories_1".to_owned(), done.as_str())].into_iter());
    assert!(m.rows.iter().all(|r| r.recomb == 0));
    // Two of a rarity share a row, and both are paid for. The old compactors are no accessories.
    count(&mut m, &[("accessories_1", "BAT_ARTIFACT"), ("accessories_1", "PERSONAL_DELETOR_7000"), ("chest_1", "PERSONAL_COMPACTOR_7000")]);
    assert_eq!(recombs(&m), [("Recomb x2 [LEGENDARY]".to_owned(), 6.0)]);
    assert_eq!(m.total, m.rows.iter().filter(|r| r.recomb == 0).filter_map(|r| r.price).sum::<f64>() + 20_000_000.0);
    assert!(!m.rows.iter().any(|r| r.id == "PERSONAL_COMPACTOR_7000"));
}

#[test]
fn the_museum_tells_what_it_misses() {
    assert_eq!(titled("Museum ➜ Combat", false, true), Some(Place::Museum("COMBAT")));
    assert_eq!(titled("Museum ➜ Dungeons", false, true), Some(Place::Museum("DUNGEONEERING")));
    assert_eq!(titled("Museum ➜ Combat", false, false), None);
    assert_eq!(titled("Someone's Museum", false, false), None);
    let mut m = Missing::default();
    m.enter("Your Museum", Place::Museum(""));
    let items = [("museum_combat", "ASPECT_OF_THE_VOID"), ("museum_combat", "ARACHNE_HELMET"), ("wardrobe_1", "HYPERION")];
    count(&mut m, &items);
    let has = |m: &Missing, name: &str| m.rows.iter().any(|r| crate::data::plain(&r.name).contains(name));
    // The higher tier counts for the lower.
    assert!(!has(&m, "Aspect of the End") && !has(&m, "Arachne") && has(&m, "Young Dragon Set"));
    // What the player has isn't there, nor what it counts for.
    assert!(!has(&m, "Hyperion") && !has(&m, "Valkyrie") && m.rows.iter().all(|r| !r.held));
    assert!(m.rows.iter().any(|r| r.price == Some(4_000_000.0)) && m.partly);
    assert!(m.all > 600 && m.done >= 3 && m.done + m.rows.len() < m.all, "{} {}", m.done, m.all);
    let row = |name: &str| m.rows.iter().find(|r| crate::data::plain(&r.name) == name).cloned().unwrap_or_else(|| panic!("no {name}"));
    assert!(row("Young Dragon Set").gain > 0.0);
    // The highest gives what those below it would.
    assert!(row("Hoe of Greatest Tilling").gain > row("Hoe of Greater Tilling").gain);
    let all = m.all;
    m.enter("Museum ➜ Fishing", Place::Museum("FISHING"));
    count(&mut m, &items);
    assert!(m.all < all && m.done == 0);
}

#[test]
fn the_panel_scrolls_and_opens_recipes() {
    let mut p = Player::new(640.0, 360.0, 222.0);
    let all = [("SPEED_ARTIFACT", 4e5), ("BAT_ARTIFACT", 9e6), ("ZOMBIE_ARTIFACT", 1.5e6), ("HYPERION", 9e8), ("RECOMBOBULATOR_3000", 7e6), ("ROD_OF_THE_SEA", 5e7)];
    p.ui.prices.learn(News::Bazaar(all.iter().map(|&(id, buy)| (id.to_owned(), Bazaar { buy, sell: buy })).collect()));
    p.ui.places.put(&p.world, "accessories_1", vec![kept("SPEED_TALISMAN"), kept("WOLF_TALISMAN")]);
    p.ui.places.put(&p.world, "chest_1", vec![kept("RED_CLAW_ARTIFACT")]);
    for (title, place, name) in [("(1/2) Accessory Bag", Place::Bag, "bag"), ("Your Museum", Place::Museum(""), "museum")] {
        p.look();
        p.ui.missing.enter(title, place);
        let look = |p: &mut Player| {
            let log = p.look();
            let mut draw = Screen { clips: Vec::new(), size: p.size, log };
            p.ui.place_missing(&draw, &p.world, &DATA, p.window, &[]);
            p.ui.draw_missing(&mut draw, &p.world, &DATA, p.mouse, false);
            draw.log
        };
        let first = look(&mut p);
        assert!(first.contains("Manquants") && first.contains("Total") && first.contains("Ouvre"), "{first}");
        picture(&format!("hql-missing-{name}"), &first);
        // The other order, kept for the next time.
        let unit = if name == "bag" { "/MP" } else { "/XP" };
        assert!(!first.contains(&format!("{unit}\n")) && !p.ui.missing.by_point());
        p.mouse = p.ui.zones().iter().rfind(|z| z.1 == Action::Missing(true)).map(|z| [z.0[0] + 3.0, z.0[1] + 3.0]).expect("the button");
        assert!(p.click(0) && p.ui.missing.by_point());
        let costs: Vec<_> = p.ui.missing.rows.iter().filter(|r| !r.up && !r.held && r.recomb == 0).map(|r| r.each().unwrap_or(f64::MAX)).collect();
        assert!(costs.is_sorted() && costs[0] < f64::MAX, "{costs:?}");
        p.mouse = [1.0, 1.0];
        let log = look(&mut p);
        assert!(log.lines().any(|l| l.ends_with(unit)), "{log}");
        picture(&format!("hql-missing-{name}-each"), &log);
        assert!(p.world.load("missing.txt").is_some_and(|t| t.contains(name)));
        p.ui.missing.order(&p.world, false);
        let rect = p.ui.missing.panel.as_ref().expect("a panel").rect;
        assert!(rect[0] >= 0.0 && rect[0] + rect[2] <= p.window[0] && rect[1] >= 0.0 && rect[3] <= 180.0, "{rect:?}");
        p.mouse = [rect[0] + 30.0, rect[1] + rect[3] - 40.0];
        assert!(p.ui.wheel(&DATA, p.mouse, -1.0));
        assert_ne!(first, look(&mut p));
        assert_eq!(p.ui.missing.scroll, 3);
        assert!(p.ui.zones().iter().any(|z| matches!(z.1, Action::Slot(_)) && z.0[0] < p.window[0]));
        p.mouse = [1.0, 1.0];
    }
    // Too narrow: nothing.
    p.window[0] = 60.0;
    let draw = Screen { clips: Vec::new(), size: p.size, log: String::new() };
    p.ui.place_missing(&draw, &p.world, &DATA, p.window, &[]);
    assert!(p.ui.missing.panel.is_none());
}

#[test]
fn a_search_goes_on_the_sign() {
    let sign = |b: &str| [String::new(), "^^^^^^^^^^^^^^^".into(), b.to_owned(), String::new()];
    let mut s = Search::default();
    for (title, line, asked) in [("Auctions Browser", "Enter query", true), ("Create BIN Auction", "Your auction", false), ("Museum Browser", "Enter your", true), ("SkyBlock Menu", "Enter your", false)] {
        s.sees(title, 1000);
        assert_eq!(s.asks(&sign(line)), asked, "{title}");
    }
    assert_eq!(split(" hyperion "), ("hyperion".into(), None));
    assert_eq!(split("aspect of the dragons"), ("aspect of the".into(), Some("dragons".into())));
    assert_eq!(split("enchanted lapis b"), ("enchanted lapis".into(), Some("b".into())));
    assert_eq!(split("abcdefghijklmnopqrst"), ("abcdefghijklmno".into(), Some("pqrst".into())));
}

#[test]
fn the_searches_are_kept_and_found_again() {
    let mut p = Player::new(640.0, 360.0, 222.0);
    let mut s = Search::default();
    let look = |s: &mut Search, p: &Player, mouse| {
        p.world.now.set(p.world.now.get() + 16);
        assert!(s.begins(&p.world));
        let mut draw = Screen { clips: Vec::new(), size: p.size, log: "B\n".into() };
        s.draw(&mut draw, &p.world, mouse, false);
        draw.log
    };
    assert!(!s.begins(&p.world), "no market was open");
    s.sees("Bazaar ➜ Farming", p.world.millis());
    assert!(look(&mut s, &p, [0.0; 2]).contains("..."));
    "wheat".chars().for_each(|c| s.typed(c));
    assert_eq!(s.key(&p.world, "backspace", false), None);
    assert_eq!(s.key(&p.world, "enter", false).as_deref(), Some("whea"));
    assert_eq!(s.key(&p.world, "enter", false), None, "sent once");
    for text in ["booster cookie", "WHEA", "enchanted diamond block"] {
        p.world.now.set(p.world.now.get() + 1000);
        s.sees("Bazaar ➜ Farming", p.world.millis());
        look(&mut s, &p, [0.0; 2]);
        text.chars().for_each(|c| s.typed(c));
        assert!(s.key(&p.world, "enter", false).is_some());
    }
    // Another start of the game: they are there, the last first and once each.
    let mut s = Search::default();
    p.world.now.set(p.world.now.get() + 1000);
    s.sees("Bazaar ➜ Farming", p.world.millis());
    let log = look(&mut s, &p, [0.0; 2]);
    picture("hql-search-bz", &log);
    let at = |text: &str| log.find(text).unwrap_or_else(|| panic!("no {text}: {log}"));
    assert!(at("enchanted diamond block") < at("WHEA") && at("WHEA") < at("booster cookie") && !log.contains("whea\t"));
    let place = |log: &str, text: &str| {
        let line = log.lines().find(|l| l.ends_with(text)).expect("a line");
        let mut n = line.split('\t').skip(1).map(|n| n.parse::<f32>().unwrap_or(0.0));
        [n.next().unwrap() + 2.0, n.next().unwrap() + 2.0]
    };
    // A cross takes one away; a click searches again; Escape goes back.
    let row = place(&log, "WHEA");
    let cross = [(640.0 + 240.0) / 2.0 - 12.0, row[1]];
    assert_eq!(s.press(&p.world, cross, 0), None);
    let log = look(&mut s, &p, [0.0; 2]);
    assert!(!log.contains("WHEA"));
    assert_eq!(s.press(&p.world, place(&log, "booster cookie"), 0).as_deref(), Some("booster cookie"));
    p.world.now.set(p.world.now.get() + 1000);
    s.sees("Auctions Browser", p.world.millis());
    let log = look(&mut s, &p, [0.0; 2]);
    assert!(!log.contains("booster cookie") && log.contains("ici."));
    picture("hql-search-ah", &log);
    // The last ten only.
    for n in 0..13 {
        p.world.now.set(p.world.now.get() + 1000);
        s.sees("Auctions Browser", p.world.millis());
        look(&mut s, &p, [0.0; 2]);
        format!("item {n}!").chars().for_each(|c| s.typed(c));
        assert!(s.key(&p.world, "enter", false).is_some());
    }
    p.world.now.set(p.world.now.get() + 1000);
    s.sees("Auctions Browser", p.world.millis());
    let log = look(&mut s, &p, [0.0; 2]);
    assert!(log.contains("item 12!") && log.contains("item 3!") && !log.contains("item 2!"));
    picture("hql-search-ten", &log);
    // The museum has its own.
    p.world.now.set(p.world.now.get() + 1000);
    s.sees("Your Museum", p.world.millis());
    assert!(!look(&mut s, &p, [0.0; 2]).contains("item 12!"));
    "necron".chars().for_each(|c| s.typed(c));
    assert_eq!(s.key(&p.world, "enter", false).as_deref(), Some("necron"));
    assert!(p.world.load("searches.txt").is_some_and(|t| t.contains("museum\tnecron\n") && t.contains("ah\titem 12!\n")));
    p.world.now.set(p.world.now.get() + 1000);
    s.sees("Your Museum", p.world.millis());
    assert!(look(&mut s, &p, [0.0; 2]).contains("necron"));
    assert_eq!(s.key(&p.world, "escape", false).as_deref(), Some(""));
    s.sees("SkyBlock Menu", p.world.millis());
    p.world.now.set(p.world.now.get() + 1000);
    assert!(!s.begins(&p.world));
    p.mouse = [0.0; 2];
}

#[test]
fn a_tooltip_tells_what_was_donated() {
    let mut p = Player::new(640.0, 360.0, 222.0);
    let line = |p: &mut Player, id: &str| {
        p.world.now.set(p.world.now.get() + 2000);
        p.ui.missing.owned.learn(p.world.millis(), p.ui.places.items());
        p.ui.missing.owned.line(id, &|key| p.world.say(key)).map(|l| crate::data::plain(&l))
    };
    assert!(line(&mut p, "ASPECT_OF_THE_END").is_some_and(|l| l.contains("Ouvre")), "never opened");
    assert_eq!(line(&mut p, "ENCHANTED_DIAMOND"), None);
    let dye = kept("HYPERION").replace("player_head", "gray_dye");
    p.ui.places.put(&p.world, "museum_combat", vec![kept("ASPECT_OF_THE_VOID"), kept("ARACHNE_HELMET")]);
    p.ui.places.put(&p.world, "museum_dungeons", vec![dye]);
    let (yes, no) = ("Museum: \u{2714} Donated", "Museum: \u{2716} Not Donated");
    // The higher tier counts for the lower, and one piece tells its set.
    for (id, told) in [("ASPECT_OF_THE_VOID", yes), ("ASPECT_OF_THE_END", yes), ("ARACHNE_BOOTS", yes), ("HYPERION", no), ("YOUNG_DRAGON_HELMET", no)] {
        assert_eq!(line(&mut p, id).as_deref(), Some(told), "{id}");
    }
    // Taken back since: the item itself still says it was given, whatever it holds, and tells its set.
    let back = r#"{components:{"minecraft:custom_data":{donated_museum:1b,hook:{donated:0,id:"SHREDDED_LINE"},note:"}",id:"HYPERION"}},id:"minecraft:iron_sword"}"#.to_owned();
    let never = r#"{components:{"minecraft:custom_data":{donated_museum:0b,id:"YOUNG_DRAGON_HELMET"}},id:"minecraft:player_head"}"#.to_owned();
    p.ui.places.put(&p.world, "chest_1_2_3", vec![back.clone(), never]);
    for (id, told) in [("HYPERION", yes), ("VALKYRIE", yes), ("YOUNG_DRAGON_HELMET", no)] {
        assert_eq!(line(&mut p, id).as_deref(), Some(told), "{id}");
    }
    let mut m = Missing::default();
    m.enter("Your Museum", Place::Museum(""));
    count(&mut m, &[("museum_combat", "ASPECT_OF_THE_VOID")]);
    let before = m.done;
    m.count(&crate::DATA, |_| None, [("museum_combat".to_owned(), kept("ASPECT_OF_THE_VOID").as_str()), ("chest_1_2_3".to_owned(), back.as_str())].into_iter());
    assert!(m.done > before, "{} {before}", m.done);
    p.ui.places.put(&p.world, "chest_1_2_3", Vec::new());
    assert_eq!(line(&mut p, "HYPERION").as_deref(), Some(no));
    p.ui.missing.owned.gave("HYPERION");
    assert!(p.ui.missing.owned.line("HYPERION", &|key| p.world.say(key)).is_some_and(|l| l.contains("Donated") && !l.contains("Not")));
    p.world.now.set(p.world.now.get() + 2000);
    p.ui.missing.owned.learn(p.world.millis(), p.ui.places.items());
    // Right under the prices, else apart.
    let mut tips = [vec!["\u{a7}7Valeur: \u{a7}65 Coins".to_owned()], vec!["\u{a7}6\u{a7}lLEGENDARY SWORD".to_owned()]];
    tips.iter_mut().for_each(|t| p.ui.missing.owned.tell("HYPERION", t, &|_| true, &|key| p.world.say(key)));
    assert_eq!(tips.map(|t| t.len()), [2, 3]);
    // In the list of the items too.
    p.search("hyperion");
    p.point_item("HYPERION");
    let log = p.look();
    assert!(log.contains("Not Donated"), "{log}");
    picture("hql-museum-tip", &log);
}

#[test]
fn a_tooltip_tells_what_is_in_the_bag() {
    let mut p = Player::new(640.0, 360.0, 222.0);
    let line = |p: &mut Player, id: &str| {
        p.world.now.set(p.world.now.get() + 2000);
        p.ui.missing.owned.learn(p.world.millis(), p.ui.places.items());
        p.ui.missing.owned.bagged(id, &|key| p.world.say(key)).map(|l| crate::data::plain(&l))
    };
    p.ui.places.put(&p.world, "rift_accessories_1", vec![kept("BAT_ARTIFACT")]);
    assert!(line(&mut p, "SPEED_RING").is_some_and(|l| l.contains("Ouvre")), "never opened");
    p.ui.places.put(&p.world, "accessories_1", vec![kept("SPEED_RING")]);
    p.ui.places.put(&p.world, "chest_1", vec![kept("WOLF_RING")]);
    let (yes, no) = (Some("Accessory Bag: \u{2714} Collected"), Some("Accessory Bag: \u{2716} Missing"));
    // A higher tier counts for the lower; one in a chest isn't in the bag.
    for (id, told) in [("SPEED_TALISMAN", yes), ("SPEED_RING", yes), ("SPEED_ARTIFACT", no), ("WOLF_RING", no), ("BAT_ARTIFACT", no), ("HYPERION", None), ("PERSONAL_COMPACTOR_7000", None)] {
        assert_eq!(line(&mut p, id).as_deref(), told, "{id}");
    }
    // Each has its switch.
    let mut tip = vec!["\u{a7}65 Coins".to_owned()];
    p.ui.missing.owned.tell("SPEED_RING", &mut tip, &|key| key != "bag_tip", &|key| p.world.say(key));
    assert_eq!(tip.len(), 1);
    p.search("speed artifact");
    p.point_item("SPEED_ARTIFACT");
    assert!(p.look().contains("Missing"));
}

#[test]
fn what_is_written_is_offered_as_names() {
    use crate::price::{News, Prices};
    let data = crate::data::Data::load();
    let unknown = Prices::default();
    let names = |all: Vec<(String, u32)>| all.into_iter().map(|h| h.0).collect::<Vec<_>>();
    let hints = |market, text| names(crate::search::hints(&data, &unknown, market, text));
    // Each name comes with its item, whose icon is drawn.
    let first = crate::search::hints(&data, &unknown, 1, "atomsp")[0].1;
    assert_eq!(data.item(first).id, "ATOMSPLIT_KATANA");
    assert_eq!(hints(1, "atomsp").first().map(String::as_str), Some("Atomsplit Katana"));
    assert!(hints(1, "a").is_empty() && hints(1, "zzzzqq").is_empty());
    let many = hints(1, "katana");
    assert!(many.len() > 1 && many.len() <= 10, "{many:?}");
    assert!(many.iter().all(|n| !n.contains('\u{a7}') && !n.contains('[')), "{many:?}");
    // Once the bazaar's goods are known, each market offers its own.
    let mut prices = Prices::default();
    let body = r#"{"ENCHANTED_DIAMOND":{"buyPrice":2,"sellPrice":1}}"#;
    prices.learn(News::Bazaar(crate::price::read_bazaar(body).expect("a bazaar")));
    let of = |market| names(crate::search::hints(&data, &prices, market, "enchanted diamond"));
    assert_eq!(of(0), ["Enchanted Diamond"]);
    // The museum's search offers any item, traded or not, each with its own.
    assert!(of(2).contains(&"Enchanted Diamond".to_owned()) && hints(2, "atomsp")[0] == "Atomsplit Katana");
    assert!(!of(1).contains(&"Enchanted Diamond".to_owned()), "{:?}", of(1));
}
