use super::*;
use crate::price::{BASE, FEES, Prices, Worth, coins, read, read_bazaar, read_bins};

fn tag(entries: Vec<(&str, Tag)>) -> Compound {
    entries.into_iter().map(|(k, v)| (k.into(), v)).collect()
}
fn text(s: &str) -> Tag {
    Tag::String(s.into())
}
fn list(all: &[&str]) -> Tag {
    Tag::List(all.iter().map(|s| text(s)).collect())
}
fn levels(all: &[(&str, i32)]) -> Tag {
    Tag::Compound(tag(all.iter().map(|(k, n)| (*k, Tag::Int(*n))).collect()))
}
/// Made-up prices, round enough to add up by hand.
pub fn prices() -> Prices {
    let bins = r#"{"HYPERION":498000000,"MUSIC_RUNE_3":2000000,"LVL_1_LEGENDARY_BAT":300000,"LVL_100_LEGENDARY_BAT":5000000,"NOTHING":0,
        "WITHER_SHIELD_SCROLL":130000000,"IMPLOSION_SCROLL":125000000,"SHADOW_WARP_SCROLL":120000000}"#;
    let each = [
        ("RECOMBOBULATOR_3000", 9_000_000.0), ("HOT_POTATO_BOOK", 90_000.0), ("FUMING_POTATO_BOOK", 1_200_000.0),
        ("WITHER_BLOOD", 3_000_000.0), ("ESSENCE_WITHER", 3_000.0), ("FIRST_MASTER_STAR", 14_000_000.0),
        ("PERFECT_JASPER_GEM", 12_000_000.0), ("PERFECT_SAPPHIRE_GEM", 11_000_000.0), ("FLAWLESS_JASPER_GEM", 5e6),
        ("FLAWLESS_SAPPHIRE_GEM", 1e6), ("FLAWLESS_RUBY_GEM", 1e6), ("FLAWLESS_AMETHYST_GEM", 1e6),
        ("ENCHANTMENT_SHARPNESS_7", 60_000_000.0), ("ENCHANTMENT_ULTIMATE_WISE_1", 100_000.0), ("ENCHANTMENT_ULTIMATE_WISE_5", 2_000_000.0),
        ("ENCHANTMENT_CHAMPION_1", 400_000.0), ("ENCHANTMENT_CHAMPION_10", 200_000_000.0), ("ENCHANTMENT_EFFICIENCY_5", 50_000.0),
        ("SIL_EX", 4_000_000.0), ("ENCHANTED_DIAMOND", 1_300.0), ("SHARD_HIDEONRING", 25_000.0), ("INK_SACK:4", 5.5),
    ];
    let bazaar: Vec<String> = each.iter().map(|(id, sell)| format!(r#""{id}":{{"id":"{id}","buyPrice":{},"sellPrice":{sell}}}"#, sell + 100.0)).collect();
    let mut prices = Prices::default();
    prices.learn(read(0, bins).unwrap());
    prices.learn(read(1, &format!("{{{}}}", bazaar.join(","))).unwrap());
    prices.learn(read(2, r#"{"ENCHANTED_DIAMOND":1280,"INK_SACK:4":0.5}"#).unwrap());
    prices
}
pub fn hyperion() -> (Compound, Vec<String>) {
    let gems = tag(vec![
        ("COMBAT_0", Tag::Compound(tag(vec![("quality", text("PERFECT"))]))),
        ("COMBAT_0_gem", text("JASPER")),
        ("SAPPHIRE_0", text("PERFECT")),
        ("unlocked_slots", list(&["COMBAT_0", "SAPPHIRE_0"])),
    ]);
    let it = tag(vec![
        ("id", text("HYPERION")),
        ("modifier", text("withered")),
        ("rarity_upgrades", Tag::Int(1)),
        ("hot_potato_count", Tag::Int(15)),
        ("upgrade_level", Tag::Int(6)),
        ("ability_scroll", list(&["WITHER_SHIELD_SCROLL", "IMPLOSION_SCROLL", "SHADOW_WARP_SCROLL"])),
        ("enchantments", levels(&[("sharpness", 7), ("ultimate_wise", 5), ("champion", 10), ("not_sold", 1)])),
        ("runes", levels(&[("MUSIC", 3)])),
        ("gems", Tag::Compound(gems)),
    ]);
    (it, vec!["§dWithered Hyperion §6✪✪✪✪✪§c➊".into(), "§7Damage: §c+300".into(), "§d§l§ka§r §d§lMYTHIC DUNGEON SWORD".into()])
}
fn total(worth: &Worth, name: &str) -> f64 {
    let part = worth.parts.iter().find(|p| plain(&p.name).contains(name));
    part.unwrap_or_else(|| panic!("no {name} in {worth:#?}")).total()
}

#[test]
fn everything_on_an_item_counts_the_dearest_first() {
    let (it, lines) = hyperion();
    let worth = prices().worth(&DATA, &it, &lines).unwrap();
    let is = |name: &str, n: f64| assert_eq!(total(&worth, name), n, "{name}");
    is(BASE, 498e6);
    is("Recombobulator", 9e6);
    is("Hot Potato Book", 900_000.0);
    is("Fuming Potato Book", 6e6);
    is("Wither Shield", 130e6);
    is("Sharpness VII", 60e6);
    // Sixteen of the first level are cheaper than one of the fifth.
    is("Wise V", 1_600_000.0);
    is("Champion X", 400_000.0);
    is("Music Rune", 2e6);
    is("Wither Essence", 3350.0 * 3000.0);
    is("First Master Star", 14e6);
    is("Perfect Jasper", 12e6);
    // One for the first slot, four for the second.
    is("Flawless Sapphire", 5e6);
    // Stars 4 and 5, two slots, and the reforge of a mythic.
    let fee = include_str!("../assets/hql/values.tsv").lines().find(|l| l.starts_with("R\twithered\t")).unwrap();
    let fee: f64 = fee.split([',', '\t']).nth(8).unwrap().parse().unwrap();
    assert!(fee > 0.0);
    is(FEES, 35_000.0 + 500_000.0 + fee);
    assert!(worth.parts.is_sorted_by(|a, b| a.total() >= b.total()));
    let icon = |name: &str| worth.parts.iter().find(|p| plain(&p.name).contains(name)).unwrap().item.map(|i| DATA.item(i).id);
    assert_eq!(icon(BASE), Some("HYPERION"));
    assert_eq!(icon("Sharpness VII"), Some("SHARPNESS;7"));
    assert_eq!(icon("Music Rune"), Some("MUSIC_RUNE;3"));
    assert_eq!(icon(FEES), Some("SKYBLOCK_COIN"));
    assert!(worth.parts.iter().all(|p| p.item.is_some() || p.name.contains("Not Sold")), "each has its icon");
    let last = worth.parts.last().unwrap();
    assert!(last.each.is_none() && last.name.contains("Not Sold"), "what has no price is told, last");
    assert_eq!(worth.total, worth.parts.iter().map(|p| p.total()).sum::<f64>());
}

#[test]
fn a_tooltip_says_what_a_stack_sells_for() {
    let prices = prices();
    let say = |key: &str| key.to_owned();
    let lines = |it: &Compound, name: &str, count: f64| -> Vec<String> {
        let mut all: Vec<String> = prices.stack(&DATA, Some(it), &[name.to_owned()], count, &say).iter().map(|l| plain(l)).collect();
        assert!(all.is_empty() || all.remove(0).is_empty(), "an empty line comes first");
        all
    };
    let one = |id: &str| tag(vec![("id", text(id))]);
    assert_eq!(lines(&one("HYPERION"), "Hyperion", 1.0), ["hql.price.bin: 498,000,000 Coins"]);
    assert_eq!(lines(&one("ENCHANTED_DIAMOND"), "", 64.0), ["hql.price.npc: 81,920 Coins (1,280 x64)", "hql.price.buy: 89,600 Coins (1,400 x64)", "hql.price.sell: 83,200 Coins (1,300 x64)"]);
    assert_eq!(lines(&one("INK_SACK:4"), "", 1.0), ["hql.price.npc: 0,5 Coins", "hql.price.buy: 106 Coins", "hql.price.sell: 5,5 Coins"]);
    assert!(lines(&one("SOMETHING_ELSE"), "", 1.0).is_empty());
    let pet = |info: &str| tag(vec![("id", text("PET")), ("petInfo", text(info))]);
    let bat = pet(r#"{"type":"BAT","tier":"LEGENDARY","exp":1.0}"#);
    assert_eq!(lines(&bat, "§7[Lvl 100] §6Bat", 1.0), ["hql.price.bin: 5,000,000 Coins"]);
    assert_eq!(lines(&bat, "§7[Lvl 99] §6Bat", 1.0), ["hql.price.bin: 300,000 Coins"]);
    let book = |all: &[(&str, i32)]| tag(vec![("id", text("ENCHANTED_BOOK")), ("enchantments", levels(all))]);
    assert_eq!(lines(&book(&[("sharpness", 7)]), "", 1.0)[1], "hql.price.sell: 60,000,000 Coins");
    assert_eq!(lines(&book(&[("sharpness", 7), ("champion", 1)]), "", 1.0), ["hql.price.value: 60,400,000 Coins"]);
    let shard = tag(vec![("id", text("ATTRIBUTE_SHARD")), ("attributes", levels(&[("accessory_size", 1)]))]);
    assert_eq!(lines(&shard, "", 1.0)[1], "hql.price.sell: 25,000 Coins");
    let (it, name) = hyperion();
    let both = lines(&it, &name[0], 1.0);
    assert!(both.len() == 3 && both[0].starts_with("Champion ") && both[1].starts_with("hql.price.bin") && both[2].starts_with("hql.price.value: 1,0"), "{both:?}");
    // Before the first answer no price is said.
    assert!(!Prices::default().stack(&DATA, Some(&it), &name, 1.0, &say).iter().any(|l| l.contains("hql.price")));
}

#[test]
fn tools_past_efficiency_five_took_silex() {
    let worth = |id: &str| prices().worth(&DATA, &tag(vec![("id", text(id)), ("enchantments", levels(&[("efficiency", 10)]))]), &[]).unwrap();
    assert_eq!(total(&worth("DIAMOND_PICKAXE"), "Silex"), 20e6);
    assert_eq!(total(&worth("STONK_PICKAXE"), "Silex"), 16e6);
}

#[test]
fn a_bad_answer_keeps_the_old_prices() {
    for bad in ["", "<html>", "[]", "{}", "{\"A\":", "null", "{\"A\":\"b\"}"] {
        assert!(read_bins(bad).is_none() && read_bazaar(bad).is_none(), "{bad}");
    }
    let prices = prices();
    assert!(prices.known() && prices.stack(&DATA, Some(&tag(vec![("id", text("HYPERION"))])), &[], 1.0, &|k| k.into()).len() == 2);
}

#[test]
fn the_real_lists_are_read() {
    let Some(dir) = std::env::var_os("HQL_PRICES").map(std::path::PathBuf::from) else { return };
    let file = |n: &str| std::fs::read_to_string(dir.join(n)).unwrap();
    let start = std::time::Instant::now();
    let (bins, bazaar) = (read_bins(&file("1.json")).unwrap(), read_bazaar(&file("2.json")).unwrap());
    println!("PRICES {} and {} in {:?}", bins.len(), bazaar.len(), start.elapsed());
    let mut prices = Prices::default();
    prices.learn(crate::price::News::Bins(bins));
    prices.learn(crate::price::News::Bazaar(bazaar));
    prices.learn(read(2, &file("npc.json")).unwrap());
    let priced = |kind: Kind| {
        let all: Vec<u32> = (0..DATA.items.len() as u32).filter(|&i| DATA.item(i).kind == kind).collect();
        let got = all.iter().filter(|&&i| !prices.listed(&DATA, i, 1.0, &|k| k.into()).is_empty()).count();
        println!("PRICES {kind:?} {got} of {}", all.len());
        got
    };
    assert!(priced(Kind::Goods) > 2000 && priced(Kind::Pet) > 100 && priced(Kind::Book) > 300 && priced(Kind::Being) == 0);
    let (it, lines) = hyperion();
    let start = std::time::Instant::now();
    let worth = prices.worth(&DATA, &it, &lines).unwrap();
    println!("PRICES worked out in {:?}", start.elapsed());
    for part in &worth.parts {
        println!("PRICES {:>14} {} x{}", coins(part.total()), plain(&part.name), part.count);
    }
    println!("PRICES {:>14} total", coins(worth.total));
}

#[test]
fn round_amounts_are_short_and_the_others_dotted() {
    for (n, said) in [
        (130e6, "130M"), (10_050_000.0, "10,05M"), (595e3, "595K"), (1500.0, "1,5K"), (2e9, "2B"), (999.0, "999"), (5.5, "5,5"),
        (170_477_741.2, "170,477,741"), (1_015_545_000.0, "1,015,545,000"), (3350.0, "3,35K"), (1935.4, "1,935"), (999_999.9, "1M"),
    ] {
        assert_eq!(crate::price::figure(n), said);
    }
    for (n, said) in [
        (170_477_741.2, "170M"), (87_999_999.0, "88M"), (1_600_000.0, "2M"), (999_500.0, "1M"), (999_499.0, "999K"),
        (594_600.0, "595K"), (2_120_000_000.0, "2120M"), (850.4, "850"),
    ] {
        assert_eq!(crate::price::rounded(n), said);
    }
}

#[test]
fn the_detail_goes_to_the_top_left() {
    let mut p = Player::new(640.0, 360.0, 166.0);
    p.ui.prices = prices();
    let (it, lines) = hyperion();
    let draw = |p: &mut Player, it: &Compound, mouse: [f32; 2], size: [f32; 2]| {
        let mut draw = Screen { clips: Vec::new(), size, log: String::new() };
        let window = [((size[0] - 176.0) / 2.0).floor(), 97.0, 176.0, 166.0];
        p.ui.begin(p.world.millis());
        p.ui.weigh(&mut draw, &p.world, &DATA, (it, &lines), window, mouse);
        p.ui.draw_sheet(&mut draw, &p.world, &DATA, mouse, !p.options.colours);
        let own = draw.log.len();
        p.ui.draw_list(&mut draw, &p.world, &DATA, &p.options, window, &[], mouse);
        let list = draw.log.split_off(own);
        (draw.log, list)
    };
    let texts = |log: &str| -> Vec<(f32, f32, String)> {
        let of = |l: &str| { let c: Vec<_> = l.split('\t').collect(); (c[1].parse().unwrap(), c[2].parse().unwrap(), c[4].to_owned()) };
        log.lines().filter(|l| l.starts_with("T\t")).map(of).collect()
    };
    let (log, list) = draw(&mut p, &it, [240.0, 200.0], [640.0, 360.0]);
    let all = texts(&log);
    let has = |what: &str| all.iter().any(|t| t.2 == what);
    assert!(all[0].2.contains("Withered Hyperion") && has("Hyperion") && has("498M") && has("10M") && !has("10,05M") && has("1,015,545,000 Coins"), "{all:?}");
    assert_eq!(all[all.len() - 2].2, "Total");
    assert!(all[0].0 == 4.0 && all.iter().all(|t| t.0 + t.2.chars().map(wide).sum::<f32>() <= 228.0), "beside the window");
    // The icons have their room left of the names.
    let at = |what: &str| all.iter().find(|t| t.2.contains(what)).unwrap();
    let (name, many) = (at("Fuming Potato"), at("x5 (1,2M)"));
    let end = name.0 + name.2.chars().map(wide).sum::<f32>();
    assert!(name.1 == many.1 && many.0 - end == 4.0 && name.0 == 17.0, "{name:?} {many:?}");
    assert!(!has("?") && !log.contains("Not Sold"), "what has no price stays out");
    // Two lines are all there is of a box, and the list is whole.
    assert!(log.lines().filter(|l| l.starts_with("F\t")).all(|l| l.split('\t').nth(4) == Some("1")), "{log}");
    let bottom = all.last().unwrap().1;
    assert!(texts(&list).iter().any(|t| t.1 < 20.0), "{list}");
    // Never under the pointer: then it is over the list, of which nothing shows through.
    let (right, under) = draw(&mut p, &it, [20.0, 20.0], [640.0, 360.0]);
    assert!(texts(&right).iter().all(|t| t.0 >= 412.0) && texts(&under).iter().all(|t| t.1 > bottom), "{right}{under}");
    // And never past the bottom.
    let (low, _) = draw(&mut p, &it, [240.0, 100.0], [427.0, 140.0]);
    assert!(texts(&low).iter().all(|t| t.1 + 8.0 <= 140.0) && texts(&low).iter().any(|t| t.2.starts_with('+')), "{low}");
    // Small enchantments are not listed, but count.
    let sword = |all: &[(&str, i32)]| tag(vec![("id", text("HYPERION")), ("enchantments", levels(all))]);
    let (some, _) = draw(&mut p, &sword(&[("efficiency", 5), ("sharpness", 7)]), [1.0, 1.0], [640.0, 360.0]);
    assert!(some.contains("Sharpness VII") && !some.contains("Efficiency") && some.contains("\t558,05M"), "{some}");
    // Nothing worth listing on it, nothing to show, and the list is whole.
    for none in [tag(vec![("id", text("HYPERION"))]), sword(&[("efficiency", 5)])] {
        let (log, list) = draw(&mut p, &none, [1.0, 1.0], [640.0, 360.0]);
        assert!(log.is_empty() && texts(&list).iter().any(|t| t.1 < 20.0));
    }
    p.options.colours = false;
    let (grey, plain) = draw(&mut p, &it, [240.0, 200.0], [640.0, 360.0]);
    assert!(["FF704B39", "FFE57E2E", "FFF7DCC9"].iter().all(|c| log.contains(c) && !grey.contains(c)));
    if let Some(dir) = std::env::var_os("HQL_PREVIEW").map(std::path::PathBuf::from) {
        std::fs::write(dir.join("hql-value.txt"), format!("B\n{list}{log}")).unwrap();
        std::fs::write(dir.join("hql-value-plain.txt"), format!("B\n{plain}{grey}")).unwrap();
    }
}
#[test]
fn the_list_tells_prices_and_no_keys() {
    let mut p = Player::new(640.0, 360.0, 166.0);
    p.ui.prices = prices();
    p.search("@hyperion");
    p.point_item("HYPERION");
    let log = p.look();
    let tip: Vec<&str> = log.lines().filter(|l| l.starts_with("TIP")).collect();
    // The museum's line is under the price.
    let (museum, tip) = tip.split_last().unwrap();
    assert!(museum.contains("Museum: ") && tip.last().unwrap().ends_with("498,000,000 Coins"), "{tip:?}");
    assert!(tip[tip.len() - 2].ends_with('\t'), "an empty line before the price");
    assert!(!tip.iter().any(|l| l.contains("R: ") || l.contains("U: ")));
    p.options.prices = false;
    assert!(!p.look().contains("498,000,000"));
}

#[test]
fn sacks_tell_what_is_in_them() {
    use crate::sacks::{Open, Sacks, moves, shown, stored};
    let mut prices = prices();
    prices.learn(read(1, r#"{"BONE":{"buyPrice":5,"sellPrice":2},"ENCHANTED_BONE":{"buyPrice":500,"sellPrice":400},"ROUGH_RUBY_GEM":{"buyPrice":4,"sellPrice":3},"FINE_RUBY_GEM":{"buyPrice":2000,"sellPrice":1000}}"#).unwrap());
    prices.learn(read(2, r#"{"BONE":2,"ENCHANTED_BONE":320,"ROTTEN_FLESH":2}"#).unwrap());
    let say = |k: &str| k.rsplit('.').next().unwrap().to_owned();
    let lines = |all: &[&str]| all.iter().map(|s| (*s).to_owned()).collect::<Vec<String>>();
    let world = Player::new(640.0, 360.0, 166.0).world;
    assert_eq!(shown("Sack of Sacks"), Some(Open::All));
    assert_eq!(shown("Gemstones Sack"), Some(Open::One("gemstone sack".into())));
    assert_eq!(shown("Large Chest"), None);
    let mut sacks = Sacks::default();
    sacks.at(&world, "storage/p/sacks.json".into());
    let tip = |sacks: &Sacks, all: &[&str]| sacks.tip(&DATA, &prices, None, &lines(all), &say).map(|t| t.iter().map(|l| plain(l)).collect::<Vec<_>>());
    let bone = ["§fBone", "§8Combat Sack", "", "§7Stored: §e20,160§7/20.2k", "", "§eClick to pickup!"];
    assert_eq!(tip(&sacks, &bone), None, "no sack is open");
    sacks.open = shown("Combat Sack");
    assert_eq!(tip(&sacks, &bone).unwrap(), ["", "npc: 40,320 Coins (2 x20,160)", "buy: 100,800 Coins (5 x20,160)", "sell: 40,320 Coins (2 x20,160)"]);
    let none = ["§fBone", "§7Stored: §e0§7/20.2k"];
    assert_eq!(tip(&sacks, &none).unwrap()[1], "npc: 2 Coins");
    assert_eq!(tip(&sacks, &["§aGo Back", "§7To Sack of Sacks"]), None);
    // Its own content, then each sack in the Sack of Sacks.
    for item in [&bone[..], &["§fRotten Flesh", "§7Stored: §e1.5k§7/20.2k"]] {
        sacks.learn(0, &stored(&DATA, None, &lines(item)));
    }
    sacks.open = shown("Gemstones Sack");
    let ruby = ["§c❤ Ruby Gemstones", " §fRough: §e1,000 §7(1,000)", " §aFlawed: §e0 §7(0)", " §9Fine: §e2 §7(12,800)"];
    assert_eq!(tip(&sacks, &ruby).unwrap(), ["", "Rough: 3,000 Coins (3 x1,000)", "Fine: 2,000 Coins (1,000 x2)", "Total: 5,000 Coins"]);
    sacks.learn(0, &stored(&DATA, None, &lines(&ruby)));
    let runes = stored(&DATA, None, &lines(&["§b◆ Music Rune", "§fI: §e3§7/64", "§fII: §e0§7/64", "§fIII: §e1§7/64"]));
    assert_eq!(runes.iter().map(|r| (r.id.as_str(), r.count)).collect::<Vec<_>>(), [("MUSIC_RUNE_1", 3.0), ("MUSIC_RUNE_2", 0.0), ("MUSIC_RUNE_3", 1.0)]);
    sacks.open = Some(Open::All);
    let combat = ["§5Large Combat Sack", "§eClick to open!"];
    // Here only the shops buy flesh.
    assert_eq!(tip(&sacks, &combat).unwrap(), ["", "npc: 43,320 Coins", "value: 43,320 Coins"]);
    assert_eq!(tip(&sacks, &["§5Large Gemstone Sack"]).unwrap(), ["", "value: 5,000 Coins"]);
    assert_eq!(tip(&sacks, &["§5Large Mining Sack"]).unwrap(), ["", "unknown"]);
    assert_eq!(tip(&sacks, &["§aGo Back"]), None);
    // The chat tells what came and went since.
    let news = moves(&DATA, "§aAdded items:\n  §a+1,000 §fBone §8(Combat Sack)\n  §c-1,500 §fRotten Flesh §8(Combat Sack)\n§7This message can be disabled");
    assert_eq!(news, [("BONE".to_owned(), 1000.0), ("ROTTEN_FLESH".to_owned(), -1500.0)]);
    sacks.shift(0, &news);
    assert_eq!(tip(&sacks, &combat).unwrap()[2], "value: 42,320 Coins");
    // Kept for the next time, each profile apart.
    sacks.save(&world, true);
    let mut again = Sacks::default();
    again.at(&world, "storage/p/sacks.json".into());
    again.open = Some(Open::All);
    assert_eq!(tip(&again, &combat), tip(&sacks, &combat));
    again.at(&world, "storage/q/sacks.json".into());
    assert_eq!(tip(&again, &combat).unwrap()[1], "unknown");
}

#[test]
fn enchantments_that_grow_tell_how_far_they_are() {
    let lines = |entries: Vec<(&str, Tag)>, prices: &Prices| -> Vec<String> {
        prices.stack(&DATA, Some(&tag(entries)), &[], 1.0, &|k| k.rsplit('.').next().unwrap().to_owned()).iter().map(|l| plain(l)).collect()
    };
    let axe = |n: i32, done: Tag| vec![("id", text("HYPERION")), ("enchantments", levels(&[("absorb", n)])), ("absorb_logs_chopped", done)];
    let all = lines(axe(8, Tag::Int(9_272_839)), &prices());
    // Under the rarity and an empty line, over the prices.
    assert_eq!(all[..3], ["", "Absorb VIII: 9,272,839/10,000,000 logs", "bin: 498,000,000 Coins"]);
    // Before any price is known too.
    assert_eq!(lines(axe(10, Tag::Int(31_000_000)), &Prices::default()), ["", "Absorb X: 31,000,000 logs (max)"]);
    let bow = vec![("id", text("BOW")), ("enchantments", levels(&[("toxophilite", 9), ("power", 7)])), ("toxophilite_combat_xp", Tag::Double(2_790_881.35f64.to_bits()))];
    assert_eq!(lines(bow, &Prices::default()), ["", "Toxophilite IX: 2,790,881/3,000,000 combat"]);
    let new = vec![("id", text("ROD")), ("enchantments", levels(&[("expertise", 1)]))];
    assert_eq!(lines(new, &Prices::default()), ["", "Expertise I: 0/50 creatures"]);
}
