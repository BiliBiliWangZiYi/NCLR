//! The fishing: what the chat and the name tags say.

use crate::catches::{self, CREATURES, Gold, TROPHIES};
use crate::haul::{DOUBLE, Hauls, Kind, RUNS};
use crate::waters;

fn texts(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|l| (*l).to_owned()).collect()
}
fn name(which: Option<usize>) -> &'static str {
    which.map_or("", |n| CREATURES[n].0)
}

#[test]
fn a_creature_is_known_by_its_message_and_its_tag() {
    for (n, (creature, said, ..)) in CREATURES.iter().enumerate() {
        assert_eq!(catches::caught(said), Some(n), "{creature}");
        assert_eq!(catches::tagged(&format!("[Lv10] {creature} 1,200/5,000❤")), Some(n), "{creature}");
    }
    assert_eq!(catches::caught("A Squid appeared. lol"), None);
    // The longest name wins, and a word is a whole one.
    assert_eq!(name(catches::tagged("[Lv6] Night Squid 100/100❤")), "Night Squid");
    assert_eq!(name(catches::tagged("[Lv250] Poisoned Water Worm 1/2❤")), "Poisoned Water Worm");
    assert_eq!(name(catches::tagged("[Lv400] aCorrupted Yetia 1.2M/2M❤")), "Yeti");
    assert_eq!(name(catches::tagged("[Lv5] Enter 1/1❤")), "");
    assert_eq!(catches::tagged("Squid shop"), None);
    assert!(catches::double("It's a Double Hook! Woot woot!") && !catches::double("Double Hook"));
}

#[test]
fn trophies_and_treasures_are_read() {
    let fish = |said: &str| catches::trophy(said).map(|(n, tier)| (TROPHIES[n].0, tier));
    assert_eq!(fish("\u{E02A} TROPHY FISH! You caught Blobfish BRONZE!"), Some(("Blobfish", 0)));
    assert_eq!(fish("TROPHY FISH! You caught an Obfuscated 1 DIAMOND!"), Some(("Obfuscated-1", 3)));
    assert_eq!(fish("TROPHY FISH! You caught a Steaming-Hot Flounder GOLD!"), Some(("Steaming-Hot Flounder", 2)));
    assert_eq!(fish("You caught Blobfish BRONZE!"), None);
    assert_eq!(catches::treasure("\u{26C3} GOOD CATCH! You caught 36,064 Coins!"), Some(36_064));
    assert_eq!(catches::treasure("GOOD CATCH! You caught a Cod!"), None);
    assert_eq!(catches::counts(&texts(&["§7Diamond §c✖", "§7Gold §a✔ §7(3)", "§7Silver §a✔ §7(1,024)", "§7Bronze §a✔ §7(12)"])), Some([12, 1024, 3, 0]));
    assert_eq!(catches::counts(&texts(&["Go Back"])), None);
    let mut all = catches::Trophies::default();
    assert!(catches::trophy_lines(&all, true, "T", "D").is_empty());
    all.insert(0, [12, 5, 2, 1]);
    all.insert(17, [1, 0, 0, 0]);
    assert_eq!(catches::read_trophies(&catches::write_trophies(&all)), all);
    let lines = catches::trophy_lines(&all, true, "T", "D");
    assert!(!lines.iter().any(|l| l.contains("Blobfish")) && lines.last().unwrap().contains("Golden Fish"));
    assert_eq!(catches::trophy_lines(&all, false, "T", "D").len(), 20);
    all.extend((0..18).map(|n| (n, [1; 4])));
    assert!(catches::trophy_lines(&all, true, "T", "D").last().unwrap().ends_with('D'));
}

#[test]
fn the_golden_fish_has_its_time() {
    let say = |key: &str| key.to_owned();
    let mut gold = Gold::default();
    assert!(gold.lines(0, &say).is_empty());
    for at in 0..=5 {
        gold.throw(at * 120_000);
    }
    // Ten minutes: half way between may and must.
    assert!(gold.lines(600_000, &say)[1].contains("50%"));
    assert_eq!(gold.again(600_000), Some(180));
    assert_eq!(gold.hear("You spot a Golden Fish surface from beneath the lava!", 600_000), Some(false));
    assert!(gold.lines(610_000, &say)[1].contains("50s"));
    assert_eq!(gold.hear("The Golden Fish escapes your hook but looks weakened.", 610_000), None);
    assert_eq!((gold.hits, gold.hear("The Golden Fish is weak!", 620_000), gold.hits), (1, Some(true), 3));
    gold.hear("The Golden Fish swims back beneath the lava...", 630_000);
    assert!(gold.lines(630_000, &say)[1].contains("hql.sea.may"));
    // Too long without a throw, it begins again.
    assert!(gold.lines(900_000, &say).is_empty());
    gold.throw(900_000);
    assert!(gold.lines(900_000, &say)[1].contains("8m"));
    assert_eq!((catches::remaining("Remaining: 2m 30s"), catches::remaining("Remaining: 5s"), catches::remaining("Owner: x")), (Some(150), Some(5), None));
}

#[test]
fn an_item_has_its_name() {
    let name = |lines: &[&str]| waters::named(&texts(lines));
    assert_eq!(name(&["§fEnchanted Book", "§9Magnet VI", "§7Grants"]).as_deref(), Some("Enchanted Book (Magnet VI)"));
    assert_eq!(name(&["§7[Lvl 1] §6Squid"]).as_deref(), Some("Squid"));
    assert_eq!((name(&["§7[Lvl 57] §6Squid"]), name(&[])), (None, None));
    assert_eq!(name(&["§fRaw Fish"]).as_deref(), Some("Raw Fish"));
}

#[test]
fn creatures_are_counted_rare_ones_first() {
    let mut hauls = Hauls::default();
    for (what, n) in [("Squid", 7), ("Yeti", 1), ("Sea Witch", 2), (RUNS, 9), (DOUBLE, 1)] {
        hauls.add(Kind::Creatures, what, n, 1000);
    }
    let lines = hauls.lines(Kind::Creatures, true, &Default::default(), &crate::DATA, &|key| key.to_owned());
    assert!(lines[1].contains("§b10") && lines[2].contains("(11%)"), "{lines:?}");
    assert!(lines[3].contains("Yeti") && lines[3].contains("10,0%") && lines[4].contains("Squid"), "{lines:?}");
}