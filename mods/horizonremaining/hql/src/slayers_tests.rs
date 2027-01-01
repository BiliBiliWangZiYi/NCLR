//! The slayers.

use super::*;
use crate::haul::{Hauls, Kind, RUNS};
use crate::slay::{self, BOSSES, Book, INFERNO, Kills, Pace, Quest, REVENANT, SVEN, Said, Stage, TARANTULA, VAMPIRE, VOIDGLOOM};
use crate::slayers::{Head, carries, lies, pictured};

fn texts(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|l| (*l).to_owned()).collect()
}
fn world() -> Fake {
    Player::new(640.0, 360.0, 166.0).world
}

#[test]
fn the_scoreboard_tells_the_quest() {
    let read = |lines: &[&str]| Quest::read(&texts(lines));
    let grind = read(&["§7⏣ §cThe End", "", "Slayer Quest", "§5Voidgloom Seraph IV", " §7(§e1,234§7/§c2.4k§7) §7Combat XP", ""]).unwrap();
    assert_eq!((grind.boss, grind.tier, grind.stage), (VOIDGLOOM, 4, Stage::Grind([1234.0, 2400.0])));
    assert_eq!((grind.title().as_str(), grind.cost(), grind.xp(1.25)), ("Voidgloom Seraph IV", 50_000, 625.0));
    let fight = read(&["Slayer Quest", "§4Revenant Horror V", "§eSlay the boss!"]).unwrap();
    assert_eq!((fight.boss, fight.tier, fight.stage), (REVENANT, 5, Stage::Fight));
    assert_eq!(read(&["Slayer Quest", "Inferno Demonlord II", "§aBoss slain!"]).unwrap().stage, Stage::Slain);
    assert_eq!(read(&["Slayer Quest", "Riftstalker Bloodfiend III", "Slay the boss!"]).unwrap().boss, VAMPIRE);
    assert_eq!(read(&["Objective", "Slay the boss!"]), None);
    for boss in &BOSSES {
        assert_eq!(boss.cost.len().max(boss.health.len()), boss.cost.len());
        assert!(boss.health.len() <= boss.xp.len());
    }
}
#[test]
fn the_last_kills_tell_how_many_are_left() {
    let mut kills = Kills::default();
    assert_eq!(kills.left(), None);
    for have in [0.0, 100.0, 200.0, 300.0, 300.0, 400.0] {
        kills.see(Stage::Grind([have, 2400.0]));
    }
    assert_eq!(kills.left(), Some(20));
    // A miniboss gives much more: the others stay the measure.
    kills.see(Stage::Grind([1400.0, 2400.0]));
    assert_eq!(kills.left(), Some(10));
    // Another quest.
    kills.see(Stage::Grind([0.0, 2400.0]));
    assert_eq!(kills.left(), None);
}
#[test]
fn the_names_over_the_mobs_are_read() {
    let tag = slay::tag("§c☠ §bVoidgloom Seraph §e138.5M§c❤").unwrap();
    assert_eq!((tag.boss, tag.health, tag.hits), (VOIDGLOOM, Some(138.5e6), None));
    let tag = slay::tag("☠ Voidgloom Seraph 45 Hits").unwrap();
    assert_eq!((tag.health, tag.hits), (None, Some(45)));
    let tag = slay::tag("✯ ☠ Atoned Horror 9,999,999❤").unwrap();
    assert!(tag.shuriken && !tag.steak && tag.health == Some(9_999_999.0) && tag.boss == REVENANT);
    assert_eq!(slay::tag("☠ Sven Packmaster 0❤").unwrap().health, Some(0.0));
    assert!(slay::tag("Bloodfiend ҉ 480❤").unwrap().steak);
    assert_eq!(slay::tag("[Lv42] Enderman 4,500/4,500❤"), None);
    assert_eq!(slay::mini("§cVoidling Radical §a25M§c❤"), Some((VOIDGLOOM, "Voidling Radical")));
    assert_eq!((slay::owner("Spawned by: Alex"), slay::owner("Alex's SLAYER BOSS"), slay::owner("Alex")), (Some("Alex"), Some("Alex"), None));
    assert_eq!((slay::timer("03:12"), slay::timer("4 02:05"), slay::timer("Alex")), (Some((None, 192)), Some((Some(4), 125)), None));
    assert_eq!((slay::pillar("7s 8 hits"), slay::pillar("7s"), slay::egg("12s 3/5")), (Some([7, 8]), None, Some((12, "3/5".into()))));
    assert!(slay::damage("§f✧§e1§61§c,234✧") && slay::damage("56,789") && !slay::damage("Alex") && !slay::damage("03:12") && !slay::damage("45 Hits"));
    assert_eq!(slay::dull("§8[§7Lv55§8] §cVoidling Fanatic §a8.5M§f/§a8.5M§c❤"), Some(VOIDGLOOM));
    assert_eq!(slay::dull("[Lv55] Voidling Fanatic 2.5M/8.5M❤"), None);
    assert_eq!(slay::dull("[Lv55] Voidling Fanatic 0/8.5M❤"), Some(VOIDGLOOM));
    assert_eq!((slay::dull("[Lv55] Zealot 13k/13k❤"), slay::dull("[Lv30] Crypt Ghoul 2,000/2,000❤")), (None, Some(REVENANT)));
}
#[test]
fn the_chat_tells_of_the_quests() {
    let said = slay::said;
    assert_eq!(said("  §r§5§lSLAYER QUEST STARTED!"), Some(Said::Started));
    assert_eq!((said("  NICE! SLAYER BOSS SLAIN!"), said("  SLAYER QUEST COMPLETE!")), (Some(Said::Slain), Some(Said::Complete)));
    assert_eq!((said("  SLAYER QUEST FAILED!"), said("Your Slayer Quest has been cancelled!")), (Some(Said::Failed), Some(Said::Failed)));
    assert_eq!(said("   Enderman Slayer LVL 7 - Next LVL in 184,500 XP!"), Some(Said::Level(VOIDGLOOM, 7, 184_500.0)));
    assert_eq!(said("   Wolf Slayer LVL 9 - LVL MAXED OUT!"), Some(Said::Level(SVEN, 9, 0.0)));
    assert_eq!(said("LVL UP! ➜ Wolf Slayer LVL 5!"), None);
    assert_eq!(said("   RNG Meter - 412,500 Stored XP"), Some(Said::Meter(412_500.0)));
    assert_eq!(said("You set your Voidgloom Seraph RNG Meter to drop Judgement Core!"), Some(Said::Goal(Some(VOIDGLOOM), "Judgement Core".into())));
    assert_eq!(said("SLAYER MINI-BOSS Voidling Devotee has spawned!"), Some(Said::Mini));
    assert_eq!(said("CRAZY RARE DROP! (Judgement Core) (+345% ✯ Magic Find!)"), Some(Said::Drop("Judgement Core".into(), true)));
    assert_eq!(said("VERY RARE DROP! (3x Twilight Arrow Poison) (+120% ✯ Magic Find)"), Some(Said::Drop("Twilight Arrow Poison".into(), false)));
    assert_eq!((said("Alex: RARE DROP!"), said("Party > Alex: Slayer LVL 5")), (None, None));
}
#[test]
fn the_meter_and_the_menus_are_read() {
    let items = [None, Some(texts(&["§cJudgement Core", "§7Drop: §5Epic", "§7Progress: §d61.8%", "§5§l----- §d412,000§5/§d666,666", "§a§lSELECTED"]))];
    assert_eq!(slay::meter("Voidgloom Seraph RNG Meter", &items), Some((VOIDGLOOM, "Judgement Core".into(), Some([412_000.0, 666_666.0]))));
    let none = [Some(texts(&["§cNull Atom", "§eClick to select!"]))];
    assert_eq!(slay::meter("Voidgloom Seraph RNG Meter", &none), Some((VOIDGLOOM, String::new(), None)));
    assert_eq!((slay::meter("Voidgloom Seraph RNG Meter", &[None]), slay::meter("Slayer", &none)), (None, None));
    assert!(slay::refused(&texts(&["§cRiftstalker Bloodfiend", "§cOnly inside The Rift!"])) && !slay::refused(&texts(&["Revenant Horror"])));
    assert!(slay::waits(&texts(&["LVL 5", "", "§eClick to claim rewards!"])));
    let armour = slay::upgrade(&texts(&["§6Final Destination Helmet", "§7Next Upgrade: §a+20 §8(§a18,240§7/§c25,000§8)"])).unwrap();
    assert_eq!(crate::data::plain(&armour), "Final Destination Helmet: 18,240/25,000 (73%)");
    assert_eq!(slay::dagger("HEARTMAW_DAGGER"), Some([1, 3]));
    assert_eq!((slay::dagger("FIREDUST_DAGGER"), slay::dagger("ASPECT_OF_THE_END")), (Some([0, 2]), None));
    assert_eq!((slay::phase(210e6, 210e6, 6), slay::phase(100e6, 210e6, 6), slay::phase(0.0, 210e6, 6)), (1, 4, 6));
    assert_eq!(slay::effigies(&texts(&["§fEffigies: §c⧯§c⧯§7⧯§7⧯§c⧯§c⧯"])), [slay::EFFIGIES[2], slay::EFFIGIES[3]]);
    assert!(slay::effigies(&texts(&["Motes: 12"])).is_empty());
    assert_eq!((slay::zoned("Void Sepulture"), slay::zoned("Village")), (Some(VOIDGLOOM), None));
}
#[test]
fn the_health_goes_at_its_pace() {
    let mut pace = Pace::default();
    for n in 0..=20 {
        pace.see(1000.0 - 10.0 * f64::from(n), 1000 + 100 * n as u64);
    }
    assert_eq!(pace.each(), Some([100.0, 0.0]));
    pace.see(850.0, 3100);
    assert!(crate::data::plain(&pace.line().unwrap()).contains("| +"));
    assert_eq!(crate::data::plain(&slay::bar(138e6, 210e6)).chars().filter(|c| *c == '|').count(), 24);
}
#[test]
fn records_and_profits_are_kept() {
    let world = world();
    let quest = Quest { boss: INFERNO, tier: 4, stage: Stage::Fight };
    let mut book = Book::default();
    book.at(&world, "slaybook-a.json".into());
    assert!(book.killed(&quest, 60_000) && !book.killed(&quest, 61_000) && book.killed(&quest, 42_300));
    let kept = book.change(INFERNO);
    (kept.goal, kept.meter, kept.needs, kept.level) = (Some("Wilson's \"Plans\"".into()), 100_000.0, 500_000.0, Some(7));
    book.save(&world);
    let mut other = Book::default();
    other.at(&world, "slaybook-a.json".into());
    assert_eq!(other.all, book.all);
    assert_eq!((slay::lasts(42_300), slay::lasts(125_000)), ("42,3s".into(), "2m 05s".into()));
    let lines = other.all[INFERNO].meter_lines(500.0, &|k| world.say(k));
    assert_eq!(crate::data::plain(&lines[2]), "20,0% - 800 boss");
    let mut hauls = Hauls::default();
    hauls.add(Kind::Blaze, "Coins", -150_000, 1000);
    hauls.add(Kind::Blaze, RUNS, 1, 1000);
    let prices = crate::price::Prices::default();
    let lines = hauls.lines(Kind::Blaze, false, &prices, &crate::DATA, &|k| world.say(k));
    let lines: Vec<_> = lines.iter().map(|l| crate::data::plain(l)).collect();
    assert!(lines.contains(&"Boss: 1".to_owned()) && lines.iter().any(|l| l.contains("-150K Coins")), "{lines:?}");
}
#[test]
fn the_packets_tell_heads_and_items() {
    // The place of a skin, in base64 as the game sends it.
    let said = format!("{{\"textures\":{{\"SKIN\":{{\"url\":\"http://textures.minecraft.net/texture/{}\"}}}}}}", "eb07594e2df273921a77c101d0bfdfa1115abed5b9b2029eb496ceba9bdbb4b3");
    let coded = crate::json::encode(said.as_bytes());
    for before in [&[7u8, 5, 1][..], &[7, 5, b'a'], &[7, b'a', b'b']] {
        let body = [before, coded.as_bytes(), &[0, 1]].concat();
        assert_eq!(pictured(&body), Some(Head::Nukekubi), "{before:?}");
    }
    assert_eq!(pictured(&[7, 5, 1, 2]), None);
    let mut body = vec![42, 8, 7, 3, 0x90, 6, 1, 0, 10, 8, 0, 2, b'i', b'd', 0, 11];
    body.extend(b"NULL_SPHERE");
    body.push(0xFF);
    assert_eq!(lies(&body), Some((42, "NULL_SPHERE".into(), 3)));
    assert_eq!(lies(&[42, 8, 7, 3]), None);
    assert_eq!((carries(&[42, 16, 15, 0x90, 6, 0xFF]), carries(&[42, 16, 15, 0]), carries(&[42, 9, 3, 1])), (Some((42, true)), Some((42, false)), None));
    let _ = TARANTULA;
}
