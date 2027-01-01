use super::hud_tests::picture;
use crate::DATA;
use super::{Player, Screen};
use mod_api::DrawContext;
use crate::board::{self, Board, Change, Facts, Line, Mayor, Raw};
use crate::price::{Bazaar, News};
use crate::shards::{self, Open, Shards};
use crate::ui::{Action, World};
use crate::{chat, essence, etherwarp, paint};
use mod_api::Text;

fn lines(all: &[&str]) -> Vec<String> {
    all.iter().map(|&l| l.to_owned()).collect()
}
fn prices(p: &mut Player, all: &[(&str, f64)]) {
    let all = all.iter().map(|&(id, buy)| (id.to_owned(), Bazaar { buy, sell: buy * 0.9 })).collect();
    p.ui.prices.learn(News::Bazaar(all));
}
fn markets(p: &mut Player) -> String {
    let log = p.look();
    let mut draw = Screen { clips: Vec::new(), size: p.size, log };
    p.ui.draw_markets(&mut draw, &p.world, p.window, p.mouse, &[], false);
    draw.log
}

#[test]
fn etherwarp_aims_and_marks() {
    let near = |a: [f64; 3], b: [f64; 3]| (0..3).all(|n| (a[n] - b[n]).abs() < 1e-6);
    // South, west, straight down.
    assert!(near(etherwarp::look([0.0, 0.0]), [0.0, 0.0, 1.0]) && near(etherwarp::look([90.0, 0.0]), [-1.0, 0.0, 0.0]));
    assert!(near(etherwarp::look([40.0, 90.0]), [0.0, -1.0, 0.0]));
    assert_eq!(etherwarp::eyes([0.0, 1.5, 0.0], [0.0, 1.62, 0.0]), [0.0, 1.5, 0.0]);
    assert_eq!(etherwarp::eyes([0.0, 1.5, 4.0], [0.0, 1.62, 0.0]), [0.0, 1.62, 0.0]);
    assert_eq!(etherwarp::bounds(&[[0.0, 0.0, 0.0, 1.0, 0.5, 1.0], [0.0, 0.5, 0.5, 1.0, 1.0, 1.0]]), [0.0, 0.0, 0.0, 1.0, 1.0, 1.0]);
    let (quads, edges) = etherwarp::shape([10, 64, -3], [0.0, 0.0, 0.0, 1.0, 0.5, 1.0], true);
    assert_eq!((quads.len(), edges.len()), (6, 12));
    assert!(quads.iter().flat_map(|q| q.corners).all(|c| (9.99..11.01).contains(&c[0]) && (63.99..64.51).contains(&c[1]) && (-3.01..-1.99).contains(&c[2])));
    // Each edge goes along one side only.
    assert!(edges.iter().all(|l| (0..3).filter(|&n| l.from[n] != l.to[n]).count() == 1));
    assert_ne!(quads[0].color, etherwarp::shape([0; 3], [0.0; 6], false).0[0].color);
}

#[test]
fn a_shop_tells_what_is_left() {
    let which = essence::titled("Wither Essence Shop").unwrap();
    assert_eq!((essence::market(which).as_str(), essence::titled("Essence Guide")), ("ESSENCE_WITHER", None));
    assert_eq!((essence::level("Forbidden Speed II"), essence::level("Axed")), (("Forbidden Speed", 2), ("Axed", 1)));
    let items = [
        lines(&["§aForbidden Speed II", "§7Cost", "§d250 Wither Essence"]),
        lines(&["§aForbidden Blessing X", "§7", "§a§lUNLOCKED"]),
        lines(&["§aForbidden Health I", "§7Cost", "§d100 Wither Essence"]),
        lines(&["§aWither Essence", "§7Your Wither Essence: §d1,000"]),
        lines(&["§cClose"]),
    ];
    let mut shop = essence::Shop::read(which, &items, 5).unwrap();
    assert_eq!(shop.left, [("Forbidden Speed", 250.0), ("Forbidden Health", 3350.0)]);
    assert_eq!((shop.total(), shop.owned), (3600.0, 1000.0));
    assert!(essence::Shop::read(which, &[lines(&["§cClose"])], 5).is_none());
    // It follows to the bazaar, not elsewhere, and only through its button.
    assert!(!shop.follows("Bazaar ➜ Wither Essence", 10));
    shop.away = true;
    assert!(shop.follows("Bazaar ➜ Wither Essence", 10) && !shop.follows("Ender Chest (1/9)", 10) && !shop.follows("Bazaar", 100_000));
    assert!(essence::cookie("") && essence::cookie("Cookie Buff\n3d 4h") && !essence::cookie("Cookie Buff\nNot active! Obtain"));

    let mut p = Player::new(640.0, 360.0, 222.0);
    prices(&mut p, &[("ESSENCE_WITHER", 3000.0)]);
    shop.away = false;
    (p.ui.shop, p.ui.shop_shows) = (Some(shop), true);
    let log = markets(&mut p);
    assert!(log.contains("Forbidden Speed") && log.contains("750K") && log.contains("10,8M") && log.contains("7,8M"), "{log}");
    picture("hql-essence", &log);
    let button = p.ui.zones().iter().find(|z| z.1 == Action::Bazaar("Wither Essence")).unwrap().0;
    assert!(button[0] + button[2] <= (640.0 - 176.0) / 2.0, "left of the shop: {button:?}");
    p.mouse = [button[0] + 4.0, button[1] + 4.0];
    assert!(p.click(0) && p.ui.shop.as_ref().unwrap().away);
    assert_eq!(p.world.set.borrow().last(), Some(&("run".into(), "bz Wither Essence".into())));
    p.ui.cookieless = true;
    markets(&mut p);
    assert!(!p.ui.zones().iter().any(|z| matches!(z.1, Action::Bazaar(_))));
    // The longest one has its place on a small screen too.
    let undead = essence::titled("Undead Essence Shop").unwrap();
    let all: Vec<_> = ["Boss Luck I", "Looting I", "Help of the Fairies", "Health Essence I", "Defense Essence I", "Strength Essence I", "Intelligence Essence I", "Critical Essence I"].iter().map(|n| lines(&[n])).collect();
    let mut p = Player::new(427.0, 240.0, 222.0);
    prices(&mut p, &[("ESSENCE_UNDEAD", 1234.0)]);
    p.ui.shop = essence::Shop::read(undead, &all, 5);
    p.ui.shop_shows = true;
    assert_eq!(p.ui.shop.as_ref().unwrap().left.len(), 8);
    let log = markets(&mut p);
    picture("hql-essence-small", &log);
    let button = p.ui.zones().iter().find(|z| matches!(z.1, Action::Bazaar(_))).unwrap().0;
    assert!(button[0] + button[2] <= p.window[0] && log.contains("544M"), "{button:?} {log}");
}

#[test]
fn shards_are_counted_and_priced() {
    assert!(shards::ALL.len() > 320, "{}", shards::ALL.len());
    let sold = |attribute: &str| shards::ALL.iter().find(|s| s.attribute == attribute).unwrap().market.clone();
    assert_eq!([sold("Airborne Ruler"), sold("Airborne Resistance"), sold("Accessory Size")], ["SHARD_BLUEBIRD", "SHARD_BLUE_JAY", "SHARD_HIDEONRING"]);
    assert!(shards::ALL.iter().all(|s| s.name.ends_with(" Shard") && s.name.starts_with(|c: char| c.is_ascii_uppercase()) && s.market.starts_with("SHARD_")));
    let find = |name: &str| shards::ALL.iter().position(|s| s.name == name).unwrap();
    let hide = find("Hideonring Shard");
    let shard = &shards::ALL[hide];
    assert_eq!((shard.attribute.as_str(), shard.tier), ("Accessory Size", 2));
    // Level 3 of a rare: 3 for the next, one of them given, then 4, 4, 5, 6, 8 and 12.
    assert_eq!(shards::missing(&lines(&["§aAccessory Size III", "§7Syphon §b2 §7shards to level up!"])), Some((hide, 2 + 4 + 4 + 5 + 6 + 8 + 12)));
    assert_eq!(shards::missing(&lines(&["§cAccessory Size", "§7Syphon §b1 shard §7to unlock!"])), Some((hide, 48)));
    assert_eq!(shards::missing(&lines(&["§aAccessory Size X", "§a§lMAXED"])), Some((hide, 0)));
    assert_eq!(shards::missing(&lines(&["§aGo Back"])), None);
    assert_eq!(shards::held(&lines(&["§9Hideonring", "§6Accessory Size I", "§7Owned: §b1,234 Shards"])), Some((hide, 1234)));
    assert_eq!(shards::titled("(2/5) Attribute Menu"), Some((Open::Attributes, 2, 5)));
    assert_eq!((shards::titled("Hunting Box"), shards::titled("Storage")), (Some((Open::Box, 1, 1)), None));

    let mut p = Player::new(640.0, 360.0, 222.0);
    let all: Vec<_> = shards::ALL.iter().take(45).enumerate().map(|(n, s)| (s.market.as_str(), 1000.0 * (n * 7 % 45 + 1) as f64)).collect();
    prices(&mut p, &all);
    p.ui.shards.at(&p.world, "storage/x/shards.json".into());
    let menu: Vec<_> = shards::ALL.iter().take(45).map(|s| lines(&[&format!("§a{} II", s.attribute), "§7Syphon §b2 §7shards to level up!"])).collect();
    p.ui.shards.learn((Open::Attributes, 1, 5), &menu);
    let log = markets(&mut p);
    picture("hql-attributes", &log);
    let first = p.ui.zones().iter().find_map(|z| if let Action::Bazaar(name) = z.1 { Some((name, z.0)) } else { None }).unwrap();
    p.mouse = [first.1[0] + 20.0, first.1[1] + 5.0];
    let log = markets(&mut p);
    assert!(log.contains("TIP\t") && log.contains("Clic : ouvrir le bazaar"));
    assert!(p.click(0) && p.world.set.borrow().last() == Some(&("run".into(), format!("bz {}", first.0))));
    assert!(p.ui.wheel(&crate::DATA, p.mouse, -1.0));
    markets(&mut p);
    assert_ne!(p.ui.zones().iter().find_map(|z| if let Action::Bazaar(name) = z.1 { Some(name) } else { None }), Some(first.0));
    // The box: what is there counts off what is missing.
    let held = |n: usize, count: u32| lines(&[&shards::ALL[n].name.replace(" Shard", ""), &format!("§7Owned: §b{count} Shards")]);
    p.ui.shards.learn((Open::Box, 1, 1), &[held(0, 100), held(3, 12)]);
    p.mouse = [1.0, 1.0];
    let log = markets(&mut p);
    assert!(log.contains("112"), "{log}");
    picture("hql-hunting-box", &log);
    p.ui.shards.save(&p.world);
    let mut again = Shards::default();
    again.at(&p.world, "storage/x/shards.json".into());
    again.learn((Open::Attributes, 1, 5), &[]);
    p.ui.shards = again;
    assert!(markets(&mut p).contains("45/"));
}

#[test]
fn the_chat_is_marked_and_filtered() {
    let mut party = Text::literal("").append(paint::styled("§9Party §8> §b[MVP] Someone§f: hello"));
    assert!(chat::change(&mut party, true));
    assert_eq!(party.plain(), "\u{200c}P > [MVP] Someone: hello");
    // The same in one piece with its codes, whose colour goes on.
    let mut guild = Text::literal("§2Guild > §a[VIP] Someone §3[M]§f: hey");
    assert!(chat::change(&mut guild, true));
    assert_eq!(guild.plain(), "\u{200c}G > §a[VIP] Someone §3[M]§f: hey");
    let mut coop = Text::literal("§bCo-op > §7Someone§f: yo");
    assert!(chat::change(&mut coop, false));
    assert_eq!(coop.plain(), "\u{200c}§bCo-op > §7Someone§f: yo");
    let mut other = Text::literal("§7Someone: Party > me");
    assert!(!chat::change(&mut other, true) && other.plain() == "§7Someone: Party > me");
    // What a tab looks for is in its messages alone; the game drops the codes and the capitals.
    let seen = |text: &Text| crate::data::plain(&text.plain()).to_lowercase();
    let mut short = Text::literal("§bCo-op > §7Someone§f: yo");
    chat::change(&mut short, true);
    for (n, (.., wanted)) in chat::TABS.iter().enumerate().skip(1) {
        let wanted = wanted.unwrap();
        let found = [&guild, &party, &coop, &short].map(|t| seen(t).contains(wanted));
        assert_eq!(found, [n == 1, n == 2, n == 3, n == 3], "{n}");
    }

    let high = 360.0;
    let spot = |n: usize| [chat::places(high)[n][0] + 3.0, chat::places(high)[n][1] + 3.0];
    assert_eq!((chat::press(spot(1), high), chat::filter()), (None, None));
    chat::turn(true);
    assert_eq!(chat::press([300.0, 300.0], high), None);
    assert_eq!(chat::press(spot(1), high).as_deref(), Some("chat g"));
    assert_eq!(chat::filter(), Some("\u{200c}g"));
    let mut draw = Screen { clips: Vec::new(), size: [640.0, high], log: "B\n".into() };
    chat::draw(&mut paint::Painter { draw: &mut draw, mouse: [1.0, 1.0], zones: &mut Vec::new(), plain: false });
    picture("hql-chat", &draw.log);
    assert!(["All", "Guild", "Party", "Coop"].iter().all(|t| draw.log.contains(t)));
    // Not in one: all shows again.
    assert!(!chat::refused("You are now in the GUILD channel") && chat::refused("You must be in a guild to join the guild channel!"));
    assert_eq!(chat::filter(), None);
    chat::turn(false);
}

#[test]
fn the_scoreboard_is_in_order() {
    let raw = Raw {
        title: "§e§lSKYBLOCK".into(),
        rows: lines(&[
            "§712/23/26 §8m24F", "", " Late Winter 23rd", " §72:10pm §e☀", " §7⏣ §aVillage", " §7♲ §7Ironman", "", "Purse: §61,234,567 §e(+12)", "Bits: §b1,200", "",
            "Slayer Quest", "§4Voidgloom Seraph IV", "§a(1,200/2,000) Combat XP", "", "Objective", "§eTalk to Jerry", "", "§ewww.hypixel.net",
        ]),
    };
    let tab = lines(&["§e§lArea: §fHub", "§fBank: §65M", " Gems: §a160", "§e§lPet:", " §7[Lvl 87] §6Golden Dragon", " §b1,000/2,000 XP (12.3%)", "", "§9§lPowders:", " §fMithril: §212,345", " §fGemstone: §d1,000"]);
    let mayor = board::mayor(r#"{"mayor":{"name":"Diana","perks":[{"name":"Lucky!"},{"name":"Mythological Ritual"}],"minister":{"name":"Paul","perk":{"name":"Marauder"}}}}"#).unwrap();
    assert_eq!(mayor, Mayor { name: "Diana".into(), perks: lines(&["Lucky!", "Mythological Ritual"]), minister: Some(("Paul".into(), "Marauder".into())) });
    let facts = |raw, small| Facts { raw, tab: &tab, foot: "", area: "Hub", mayor: Some(&mayor), unix: 1_798_027_200, day24: small, small, perks: true };
    let all = board::order(&facts(&raw, false));
    let text: Vec<_> = all.iter().map(|l| l.text.as_str()).collect();
    let after = |line: &str| text[text.iter().position(|t| *t == line).unwrap_or_else(|| panic!("no {line} in {text:?}")) + 1];
    assert_eq!((text[0], text[1]), ("§e§lSKYBLOCK", "§712/23/2026 §8m24F"));
    assert_eq!(after("§712/23/2026 §8m24F"), "");
    assert_eq!(after("§bLate Winter 23rd"), "§702:10pm §e☀");
    assert_eq!(after("§7㋖ §aHub"), "§7⏣ §aVillage");
    assert_eq!(after("§7♲ §7Ironman"), "");
    assert_eq!(after("§fPurse: §61,234,567 §e(+12)"), "§fBank: §65M");
    assert_eq!(after("Slayer Quest"), "§4Voidgloom Seraph IV");
    assert_eq!(after("§4Voidgloom Seraph IV"), "§a(1,200/2,000) Combat XP");
    assert_eq!(after("§fPet: §6Golden Dragon"), "§e Lvl. 87 (12.3%)");
    assert_eq!(after("§9Powder"), "§7 - §2Mithril: 12,345");
    let diana = text.iter().find(|t| t.starts_with("§2Diana §7(§e")).unwrap();
    assert_eq!(after(diana), "§7 - §2Lucky!");
    assert_eq!(text.last(), Some(&"§ewww.hypixel.net"));
    // The empty line over the server's name shows too.
    assert_eq!(text[text.len() - 2], "");
    assert!(!text.windows(2).any(|two| two[0].is_empty() && two[1].is_empty()));
    let short = board::order(&facts(&raw, true));
    assert!(["§714:10 §e☀", "§fPurse: §61,2M §e(+12)"].iter().all(|l| short.iter().any(|s| s.text == *l)), "{short:?}");
    // Without Hypixel's there is none of ours.
    let none = Raw::default();
    assert!(board::order(&facts(&none, false)).is_empty());

    let mut hud = crate::hud::Hud::default();
    hud.board.lines = all.clone();
    let mut draw = Screen { clips: Vec::new(), size: [640.0, 360.0], log: "B\n".into() };
    hud.draw_board(&mut draw);
    picture("hql-board", &draw.log);
    // The powders and the essences one by one: from the player list, else from what a menu said.
    let p = Player::new(640.0, 360.0, 166.0);
    p.world.keep("scoreboard.json", "[\"title\",\"mithril\",\"glacite\",\"essence\",\"-\",\"footer\"]");
    let mut own = Board::default();
    board::holds("Glacite Powder", 5432);
    board::holds("Wither Essence", 1200);
    own.compose(&p.world, &facts(&raw, false));
    let said = |b: &Board| b.lines.iter().map(|l| l.text.clone()).collect::<Vec<_>>();
    assert_eq!(said(&own)[1..5], ["§fMithril Powder: §212,345", "§fGlacite Powder: §b5,432", "§dEssence", "§7 - §dWither: 1,200"]);
    let more: Vec<_> = tab.iter().cloned().chain(lines(&["", "§d§lEssence:", " §fUndead: §d12,345", " §fIce: §d7"])).collect();
    own.compose(&p.world, &Facts { tab: &more, ..facts(&raw, false) });
    assert_eq!(said(&own)[3..6], ["§dEssence", "§7 - §dUndead: 12,345", "§7 - §dIce: 7"]);
    // Those a later version brought stay over the server's name.
    assert_eq!(own.entries().last(), Some(("footer", true)));
}

#[test]
fn the_scoreboard_is_the_players_to_change() {
    let p = Player::new(640.0, 360.0, 166.0);
    let mut board = Board::default();
    let ids = |b: &Board| b.entries().collect::<Vec<_>>();
    let home = ids(&board);
    board.change(&p.world, Change::Up(0));
    assert_eq!(ids(&board), home);
    board.change(&p.world, Change::Down(0));
    board.change(&p.world, Change::Flip(0));
    // Moved down it was, past the one that shows; now it goes from the list, and comes back to its place.
    assert_eq!(ids(&board)[..2], [("lobby", false), ("title", true)]);
    board.change(&p.world, Change::Up(1));
    assert_eq!(ids(&board)[..2], [("lobby", false), ("title", true)], "nothing that shows is over it");
    board.change(&p.world, Change::Gap);
    let mut again = Board::default();
    again.load(&p.world);
    assert_eq!(ids(&again), ids(&board));
    again.change(&p.world, Change::Flip(0));
    assert_eq!(ids(&again)[0].0, "lobby", "an empty line goes away");
    // A line a later version brings comes at the end, as it starts.
    p.world.keep("scoreboard.json", "[\"!purse\",\"-\",\"nonsense\",\"title\"]");
    let mut old = Board::default();
    old.load(&p.world);
    assert_eq!(ids(&old)[..4], [("purse", false), ("", true), ("title", true), ("lobby", true)]);
    old.change(&p.world, Change::Reset);
    assert_eq!(ids(&old), home);
    // Colours of the game's and back.
    assert_eq!(board::coded([('a', Some(0xFFAA00), true), ('b', None, false)].into_iter()), "§6§la§fb");
    assert_eq!(board::flat(&paint::styled("§9Hi §ayou")), "§9Hi §ayou");
    assert_eq!(Line { text: String::new(), centred: false }, Line { text: String::new(), centred: false });
}
#[test]
fn a_line_of_the_scoreboard_is_dragged() {
    let mut p = Player::new(640.0, 360.0, 166.0);
    p.point(|a| a == Action::Settings);
    p.click(0);
    p.ui.menu.pick(crate::settings::SCOREBOARD);
    p.look();
    let shown = |p: &Player, n: usize| p.ui.zones().iter().any(|z| z.1 == Action::Board(Change::Hold(n)) && z.0[3] >= 16.0);
    while !shown(&p, 3) {
        assert!(p.ui.wheel(&crate::DATA, p.mouse, -1.0));
        p.look();
    }
    let ids = |p: &Player| p.ui.hud.board.entries().map(|e| e.0).collect::<Vec<_>>();
    // Taken off, a line is on the list over them, which brings it back.
    assert!(!ids(&p).is_empty() && !shown(&p, ids(&p).iter().position(|i| *i == "level").unwrap()));
    p.point(|a| a == Action::Fold("hql.board.missing"));
    assert!(p.click(0));
    p.look();
    let level = ids(&p).iter().position(|i| *i == "level").unwrap();
    crate::paint::set_theme(crate::paint::Theme::Vanilla);
    let log = p.look();
    crate::paint::set_theme(crate::paint::Theme::Own);
    picture("hql-board-missing", &log);
    p.point(|a| a == Action::Board(Change::Flip(level)));
    assert!(p.click(0) && p.ui.hud.board.entries().nth(level) == Some(("level", true)));
    p.ui.hud.board.change(&p.world, Change::Reset);
    p.look();
    p.point(|a| a == Action::Fold("hql.board.missing"));
    assert!(p.click(0));
    p.look();
    assert_eq!(ids(&p)[..4], ["title", "lobby", "", "date"]);
    p.point(|a| a == Action::Board(Change::Hold(0)));
    assert!(p.click(0));
    p.look();
    assert_eq!(ids(&p)[0], "title", "taken, it stays");
    p.mouse[1] += 36.0;
    p.look();
    assert_eq!(ids(&p)[..4], ["lobby", "", "title", "date"]);
    picture("hql-board-drag", &p.look());
    // Held at the end of what shows, it goes on to the end of the list.
    p.mouse[1] = 315.0;
    (0..600).for_each(|_| drop(p.look()));
    assert_eq!(ids(&p).last(), Some(&"title"));
    p.ui.hud.release(&p.world);
    p.mouse[1] = 100.0;
    p.look();
    assert_eq!(ids(&p).last(), Some(&"title"), "let go of, it stays");
    let mut again = Board::default();
    again.load(&p.world);
    assert_eq!(again.entries().map(|e| e.0).collect::<Vec<_>>(), ids(&p));
}
#[test]
fn the_pet_that_is_out_is_known() {
    use crate::pet::{Out, Pets, Wants, shown};
    let world = Player::new(640.0, 360.0, 166.0).world;
    let all = Wants { name: true, level: true, xp: true, item: true };
    let menu = |name: &str, more: &[&str]| std::iter::once(name).chain(more.iter().copied()).map(str::to_owned).collect::<Vec<_>>();
    let items = vec![
        menu("§e⭐ §7[Lvl 100] §6Golden Dragon§d ✦", &["§8Combat Pet", "§6Held Item: §5Minos Relic", "§b§lMAX LEVEL", "§eLeft-click to summon!"]),
        menu("§7[Lvl 87] §5Bal", &["§8Mining Pet", "§7Progress to Level 88: §e12.3%", "§cClick to despawn!"]),
        menu("§7[Lvl 3] §fBal", &["§8Mining Pet"]),
        menu("§aClose", &[]),
        Vec::new(),
    ];
    assert_eq!(shown(&items[0]).unwrap().0.name, "§6Golden Dragon");
    // One with a number of its own before the name.
    for name in ["§7[Lvl 200] §8[§6152§8§4✦§8] §6Rose Dragon", "§7[Lvl 200] §8[§7152§4✦§8] §6Rose Dragon§d ✦", "[Lvl 200] [152] §6Rose Dragon"] {
        let kept = shown(&menu(name, &["§cClick to despawn!"])).unwrap().0;
        assert_eq!((kept.name.as_str(), kept.level), ("§6Rose Dragon", 200), "{name}");
    }
    world.keep("storage/old/pets.json", r#"{"out":{"name":"§8[152","level":200},"pets":[{"id":"x","name":"§8[152","level":200,"held":"","max":true,"snbt":"y"}]}"#);
    let mut old = Pets::default();
    old.at(&world, "storage/old/pets.json".into());
    assert!(old.out.is_none());
    let mut pets = Pets::default();
    pets.at(&world, "storage/a/pets.json".into());
    pets.learn(1000, items, &|n| (None, format!("snbt{n}")));
    assert_eq!(pets.out, Some(Out { name: "§5Bal".into(), level: 87 }));
    assert_eq!(pets.card(&DATA, all).unwrap(), (vec!["§7[Lvl 87] §5Bal".into()], "snbt1".into()));
    // The chat, then a player list that is behind, then the one that is not.
    pets.hear(2000, "§a§aYou summoned your §r§6Golden Dragon§r§d ✦§a!");
    assert_eq!(pets.out, Some(Out { name: "§6Golden Dragon".into(), level: 100 }));
    pets.list(2500, &["§7[Lvl 87] §5Bal", "§e1,234§6/§e5,000 §6XP §6(12.3%)"]);
    assert_eq!(pets.card(&DATA, all).unwrap().0, ["§7[Lvl 100] §6Golden Dragon", "§aMAX LEVEL", "§5Minos Relic"]);
    pets.list(9000, &["§7[Lvl 87] §5Bal", "§e1,234§6/§e5,000 §6XP §6(12.3%)"]);
    assert_eq!(pets.card(&DATA, all).unwrap().0, ["§7[Lvl 87] §5Bal", "§7XP : §b12,3%"]);
    pets.hear(9100, "§aYour §5Bal §aleveled up to level §988§a!");
    assert_eq!(pets.out.as_ref().unwrap().level, 88);
    pets.hear(9200, "§cAutopet §eequipped your §7[Lvl 100] §6Enderman§e! §a§lVIEW RULE");
    let (lines, looks) = pets.card(&DATA, Wants { name: false, level: true, xp: true, item: true }).unwrap();
    assert!(lines == ["§7[Lvl 100]"] && looks.contains("ENDERMAN") && looks.contains("LEGENDARY"), "{lines:?} {looks}");
    pets.hear(9300, "§7[MVP] Someone: You despawned your Bal!");
    assert!(pets.out.is_some());
    pets.save(&world);
    let mut again = Pets::default();
    again.at(&world, "storage/a/pets.json".into());
    assert!(again.out == pets.out && again.card(&DATA, all) == pets.card(&DATA, all));
    pets.hear(9400, "§aYou despawned your §6Enderman§a!");
    assert!(pets.out.is_none() && pets.card(&DATA, all).is_none());
}

#[test]
fn the_bait_in_use_is_the_one_that_goes_down() {
    use crate::bait::{Bait, favoured, is};
    assert!(is(&DATA, "FISH_BAIT") && is(&DATA, "WHALE_BAIT") && !is(&DATA, "BAIT_RING") && !is(&DATA, "BOX_OF_FISHING_BAIT_FISH"));
    let world = Player::new(640.0, 360.0, 166.0).world;
    let has = |all: &[(&str, i64)]| all.iter().map(|(id, n)| ((*id).to_owned(), *n)).collect::<Vec<_>>();
    let sack = vec![("FISH_BAIT".to_owned(), 1000.0), ("WHALE_BAIT".to_owned(), 7.0)];
    let mut bait = Bait::default();
    bait.at(&world, "storage/a/bait.json".into());
    let full = has(&[("ICE_BAIT", 64), ("FISH_BAIT", 10)]);
    bait.carry(&world, 1000, false, &full);
    assert!(!bait.fishes(1000));
    assert_eq!(bait.now(&full, &sack), Some(("ICE_BAIT".into(), 64.0)));
    bait.carry(&world, 2000, true, &full);
    let less = has(&[("ICE_BAIT", 64), ("FISH_BAIT", 9)]);
    bait.carry(&world, 3000, false, &less);
    assert!(bait.fishes(3000) && !bait.fishes(20_000));
    assert_eq!(bait.now(&less, &sack), Some(("FISH_BAIT".into(), 1009.0)));
    // A stack put away is no bait used.
    bait.carry(&world, 4000, false, &has(&[("FISH_BAIT", 9)]));
    assert_eq!(bait.now(&less, &sack).unwrap().0, "FISH_BAIT");
    bait.sacks(&world, &DATA, 5000, &[("COD".into(), -3.0), ("WHALE_BAIT".into(), -2.0)]);
    assert_eq!(bait.now(&less, &sack), Some(("WHALE_BAIT".into(), 7.0)));
    let mut again = Bait::default();
    again.at(&world, "storage/a/bait.json".into());
    assert_eq!(again.now(&less, &sack).unwrap().0, "WHALE_BAIT");
    // None left of it: the next.
    assert_eq!(bait.now(&less, &[]).unwrap().0, "ICE_BAIT");
    assert_eq!(bait.now(&[], &[]), None);
    let line = |id: &str, more: &str| (id.to_owned(), vec!["§aBait".to_owned(), more.to_owned()]);
    let menu = [line("ICE_BAIT", "§eShift-click to favorite!"), line("FISH_BAIT", "§a§lFAVORITE BAIT")];
    assert_eq!(favoured(&menu), Some("FISH_BAIT"));
    assert_eq!(favoured(&[line("ICE_BAIT", "§aSelected"), line("FISH_BAIT", "§aSelected")]), None);
}

#[test]
fn the_new_blocks_show() {
    use crate::hud::{self, Card, Hud};
    let mut hud = Hud::default();
    assert!(!hud.has(hud::INVENTORY) && hud.has(hud::PET) && hud.has(hud::BAIT));
    hud.pet = Some(Card { stack: None, lines: ["§7[Lvl 187] §6Golden Dragon", "§7XP : §b12,3%", "§5Minos Relic"].map(str::to_owned).into() });
    hud.bait = Some(Card { stack: None, lines: vec!["§6Legendary Bait".into(), "§f1,234".into()] });
    hud.read_bar("§c4766/4766❤     §a436§a❈ Defense     §4117/117♨     §b1351/1351✎ Mana");
    let world = Player::new(640.0, 360.0, 166.0).world;
    hud.flip(&world, hud::INVENTORY);
    for (name, size) in [("hql-blocks", [640.0, 360.0]), ("hql-blocks-small", [427.0, 240.0])] {
        let mut draw = super::Screen { clips: Vec::new(), size, log: "B\n".into() };
        hud.draw(&mut draw, 1, true, true);
        assert!(["Golden Dragon", "Minos Relic", "Legendary Bait", "1,234"].iter().all(|t| draw.log.contains(t)), "{}", draw.log);
        picture(name, &draw.log);
    }
    hud.forget();
    let mut draw = super::Screen { clips: Vec::new(), size: [640.0, 360.0], log: String::new() };
    hud.draw(&mut draw, 1, true, true);
    assert!(!draw.log.contains("Golden Dragon"));
}

#[test]
fn a_line_without_words_is_never_counted() {
    chat::stack(true);
    assert!(chat::stacks("§a32 GEXP §e+ 993 Event EXP") && !chat::stacks("§b§l▬▬▬▬▬▬") && !chat::stacks("  "));
}
#[test]
fn an_open_sack_lists_its_worth() {
    use crate::sacks::{Stored, shown};
    for (name, size) in [("hql-sack", [640.0, 360.0]), ("hql-sack-small", [427.0, 240.0]), ("hql-sack-wide", [960.0, 540.0])] {
        let mut p = Player::new(size[0], size[1], 222.0f32.min(size[1] - 16.0));
        let ids = ["ENCHANTED_DIAMOND", "COAL", "BONE", "ROTTEN_FLESH", "STRING", "ENCHANTED_IRON", "IRON_INGOT", "GOLD_INGOT", "DIAMOND", "EMERALD", "REDSTONE", "INK_SACK:4", "COBBLESTONE", "OBSIDIAN", "QUARTZ", "ENCHANTED_COAL", "GLOWSTONE_DUST", "SULPHUR", "ENDER_PEARL", "BLAZE_ROD", "SLIME_BALL", "MAGMA_CREAM", "GHAST_TEAR", "SPIDER_EYE", "ENCHANTED_GOLD", "ENCHANTED_REDSTONE", "ENCHANTED_EMERALD", "ENCHANTED_COBBLESTONE", "ENCHANTED_OBSIDIAN", "ENCHANTED_QUARTZ"];
        let all: Vec<_> = ids.iter().enumerate().map(|(n, id)| (*id, 3.0 * (n + 1) as f64)).collect();
        prices(&mut p, &all);
        p.look();
        p.ui.sacks.at(&p.world, "storage/x/sacks.json".into());
        p.ui.sacks.open = shown("Mining Sack (1/2)");
        let mut found: Vec<_> = ids.iter().enumerate().map(|(n, id)| Stored { label: String::new(), id: (*id).into(), count: (n * n * 100) as f64 + 1.0 }).collect();
        found.push(Stored { label: String::new(), id: "NOBODY_KNOWS".into(), count: 7.0 });
        found.push(Stored { label: String::new(), id: "SAND".into(), count: 0.0 });
        p.ui.sacks.learn(0, &found);
        let lines = p.ui.sacks.list(&DATA, &p.ui.prices);
        assert!(lines.len() == 31 && lines[0].value > lines[1].value && lines[30].value == 0.0 && lines.iter().filter(|l| l.item.is_none()).count() == 1, "{lines:?}");
        let look = |p: &mut Player| {
            let mut draw = Screen { clips: Vec::new(), size: p.size, log: p.look() };
            let window = p.window;
            let rect = p.ui.place_sacks(&draw, &p.world, &DATA, window, &[], true).expect("has room");
            p.ui.draw_sacks(&mut draw, &p.world, &DATA, p.mouse, false);
            assert!(rect[0] >= window[0] + window[2] && rect[0] + rect[2] <= p.size[0] && rect[1] >= 22.0 && rect[1] + rect[3] <= p.size[1] - 41.0, "{rect:?}");
            (rect, draw.log)
        };
        let (rect, log) = look(&mut p);
        assert!(log.contains("84,101") && !log.contains("NOBODY"), "{log}");
        // Beside its panel, the list of items keeps its other places.
        let mut draw = Screen { clips: Vec::new(), size: p.size, log: String::new() };
        p.ui.draw_sacks(&mut draw, &p.world, &DATA, [rect[0] + 20.0, rect[1] + 34.0], false);
        assert!(draw.log.contains("Nombre") && draw.log.contains("bazaar"), "{}", draw.log);
        picture(name, &log);
        assert!(p.ui.zones().iter().any(|z| matches!(z.1, Action::Bazaar(name) if !name.contains('§'))));
        assert!(!p.ui.sacks.wheel([1.0, 1.0], -1.0));
        (0..40).for_each(|_| assert!(p.ui.wheel(&DATA, [rect[0] + 5.0, rect[1] + 40.0], -1.0)));
        assert!(look(&mut p).1.contains("- 7 "), "the last line is reached");
        // All the sacks at once, from the top again.
        p.ui.sacks.open = shown("Sack of Sacks");
        assert!(look(&mut p).1.contains("- Mining") && p.ui.sacks.scroll == 0);
        let draw = Screen { clips: Vec::new(), size: p.size, log: String::new() };
        assert!(p.ui.place_sacks(&draw, &p.world, &DATA, p.window, &[], false).is_none() && p.ui.sacks.panel.is_none());
    }
}
#[test]
fn a_pet_alone_is_a_picture_and_a_line() {
    use crate::hud::{Card, Hud};
    let mut hud = Hud::default();
    hud.pet = Some(Card { stack: None, lines: vec!["§7[Lvl 100] §dGriffin".into()] });
    let mut draw = Screen { clips: Vec::new(), size: [640.0, 360.0], log: "B\n".into() };
    hud.draw(&mut draw, 1, true, true);
    assert!(draw.log.contains("[Lvl 100] ") && draw.log.contains("Griffin") && !draw.log.lines().any(|l| l.starts_with("F\t")), "no frame: {}", draw.log);
    picture("hql-pet-block", &draw.log);
}
#[test]
fn two_places_are_bound_and_swapped() {
    use crate::binds::{Binds, Said, can, pieces};
    let world = Player::new(640.0, 360.0, 166.0).world;
    let mut binds = Binds::default();
    binds.at(&world, "storage/a/binds.json".into());
    assert!(!can(8) && can(9) && can(43) && !can(44) && !can(45));
    assert_eq!(binds.press(&world, None), Said::Not);
    assert_eq!(binds.press(&world, Some(5)), Said::Not, "armour");
    assert_eq!((binds.press(&world, Some(10)), binds.press(&world, Some(20))), (Said::Starts, Said::Apart));
    assert_eq!((binds.from, binds.press(&world, Some(38)), binds.from), (Some(10), Said::Bound, None));
    // From either of the two, the hotbar's is what the game swaps with.
    assert_eq!([binds.swap(10), binds.swap(38), binds.swap(11)], [Some((10, 2)), Some((10, 2)), None]);
    // Two of the hotbar, begun from there.
    binds.press(&world, Some(36));
    assert_eq!(binds.press(&world, Some(40)), Said::Bound);
    assert_eq!([binds.swap(36), binds.swap(40)], [Some((36, 4)), Some((40, 0))]);
    // Bound anew, a place leaves the one before.
    binds.press(&world, Some(12));
    assert_eq!(binds.press(&world, Some(38)), Said::Bound);
    assert_eq!([binds.of(10), binds.of(12), binds.of(38)], [None, Some(38), Some(12)]);
    let mut again = Binds::default();
    again.at(&world, "storage/a/binds.json".into());
    assert_eq!([again.of(12), again.of(36), again.of(10)], [Some(38), Some(40), None]);
    // One press on either of the two removes the bond, for good; the next starts a line, or gives it up.
    assert_eq!((binds.press(&world, Some(12)), binds.of(38), binds.from), (Said::Free, None, None));
    assert_eq!((binds.press(&world, Some(40)), binds.of(36)), (Said::Free, None));
    let mut after = Binds::default();
    after.at(&world, "storage/a/binds.json".into());
    assert_eq!((after.of(12), after.of(36)), (None, None));
    assert_eq!((binds.press(&world, Some(12)), binds.press(&world, Some(12)), binds.from), (Said::Starts, Said::Stops, None));
    world.keep("storage/b/binds.json", "9 10\n44 9\n9 36\n36 11\nx\n12 12\n");
    again.at(&world, "storage/b/binds.json".into());
    assert_eq!([again.of(9), again.of(36), again.of(11), again.of(44)], [Some(36), Some(9), None, None], "what can't be is not read");
    // A line reaches both of its ends, whichever way it goes.
    for (a, b) in [([0.0, 0.0], [50.0, 20.0]), ([50.0, 20.0], [0.0, 0.0]), ([5.0, 90.0], [9.0, 3.0]), ([7.0, 7.0], [7.0, 7.0]), ([0.0, 4.0], [30.0, 4.0])] {
        let all = pieces(a, b);
        for [x, y] in [a, b] {
            assert!(all.iter().any(|r| x >= r[0] - 1.0 && x <= r[0] + r[2] + 1.0 && y >= r[1] - 1.0 && y <= r[1] + r[3] + 1.0), "{a:?} {b:?}");
        }
    }
    let place = |n: usize| Some([240.0 + (n % 9) as f32 * 18.0, if n >= 36 { 240.0 } else { 164.0 + (n / 9) as f32 * 18.0 }]);
    let picture_of = |over, always| {
        let mut draw = Screen { clips: Vec::new(), size: [640.0, 360.0], log: "B\n".into() };
        again.draw(&mut draw, &place, over, [400.0, 200.0], always);
        draw.log
    };
    assert!(picture_of(None, false).lines().count() == 1 && picture_of(Some(36), false).lines().count() > 8);
    let mut draw = Screen { clips: Vec::new(), size: [640.0, 360.0], log: "B\n".into() };
    for n in 9..45 {
        let [x, y] = place(n).unwrap();
        draw.fill([x, y, 16.0, 16.0], 0xFF40_4048);
    }
    for (a, b) in [(25, 41), (14, 39)] {
        again.press(&world, Some(a));
        again.press(&world, Some(b));
    }
    again.press(&world, Some(20));
    again.draw(&mut draw, &place, Some(25), [395.0, 170.0], true);
    picture("hql-binds", &draw.log);
}