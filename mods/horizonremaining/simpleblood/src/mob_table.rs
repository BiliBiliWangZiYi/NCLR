//! `MobTable.java`: settings guessed for a mob from the words of its name.

use crate::config::EntitySettings;
use crate::kinds::BloodKind;

/// Whole words, parts of words, kind, colour, drips, stains.
type Rule = (&'static str, &'static str, BloodKind, i32, bool, bool);
const RULES: [Rule; 15] = [
    ("skeleton skeletal bone bones skull lich", "skelet skull", BloodKind::Bone, 0xc9c2a8, false, false),
    ("golem robot construct automaton mech android drone turret sentinel clockwork", "golem robot automaton", BloodKind::Metal, 0xc9c7c1, false, false),
    ("blaze fire flame flaming magma lava inferno infernal ember cinder pyro molten", "blaze fire flame magma lava infern cinder pyro molten", BloodKind::Ember, 0xf5a623, false, false),
    ("ghost spirit wraith specter spectre wisp soul vex allay fairy pixie phantasm apparition banshee", "ghost spirit wraith spectr phantasm banshee", BloodKind::Spirit, 0x9fb6dc, false, false),
    ("breeze wind storm tornado gust whirlwind cloud", "breeze storm tornado whirlwind", BloodKind::Wind, 0xc8ecf2, false, false),
    ("snow frost ice icy frozen glacial yeti", "snow frost frozen glacia", BloodKind::Powder, 0xedf4fa, false, true),
    ("treant ent tree wood wooden bark dryad creaking stump", "treant dryad creaking", BloodKind::Wood, 0xd98b34, false, true),
    ("stone rock crystal gem gargoyle statue boulder obsidian", "gargoyle crystal boulder obsidian", BloodKind::Debris, 0x8a8a8a, false, false),
    ("slime ooze blob jelly gel goo", "slime", BloodKind::Liquid, 0x7fcf4e, false, true),
    ("zombie zombified undead ghoul mummy revenant husk drowned draugr corpse", "zomb undead ghoul mummy revenant draugr", BloodKind::Liquid, 0x4a1414, true, true),
    ("ender end void shulker", "enderm shulker", BloodKind::Liquid, 0x5e1c82, true, true),
    ("spider beetle ant bug insect scorpion mantis wasp bee mosquito tick termite worm crawler centipede firefly fly moth butterfly dragonfly", "spider beetle insect scorpion mantis mosquito termite centipede", BloodKind::Liquid, 0x3b7a2a, true, true),
    ("squid octopus kraken cuttlefish ink", "squid octopus kraken cuttlefish", BloodKind::Liquid, 0x1a1a2a, true, true),
    ("piglin hoglin boar", "piglin hoglin", BloodKind::Liquid, 0x8a1a1a, true, true),
    ("sculk warden", "sculk", BloodKind::Liquid, 0x0f4b58, true, true),
];
const ARMOURED: [&str; 6] = ["knight", "paladin", "templar", "armored", "armoured", "juggernaut"];
/// Never in the mob list.
pub const NOT_MOBS: [&str; 3] = ["player", "armor_stand", "mannequin"];

pub fn guess(path: &str) -> EntitySettings {
    let path = path.to_lowercase();
    let words: Vec<&str> = path.split(['_', '/', '.', '-']).filter(|w| !w.is_empty()).collect();
    let whole = RULES.iter().find(|r| r.0.split(' ').any(|w| words.contains(&w)));
    let rule = whole.or_else(|| RULES.iter().find(|r| r.1.split(' ').any(|s| words.iter().any(|w| w.contains(s)))));
    let mut out = match rule {
        Some((_, _, kind, colour, drips, stains)) => EntitySettings::new(true, *drips, *stains, *colour, *kind),
        None => EntitySettings::new(true, true, true, 0x7a0f0f, BloodKind::Liquid),
    };
    out.glows = words.iter().any(|w| ["glow", "glowing", "luminous", "radiant"].contains(w));
    if rule.is_none_or(|r| r.2 != BloodKind::Metal) && words.iter().any(|w| ARMOURED.iter().any(|a| w.contains(a))) {
        out.armor = Some("armor".into());
    }
    out
}

/// `MobTable.sync`: the vanilla table keeps the mobs this game has (`here`, paths only) and
/// gains guessed settings for the ones it did not know. Returns how many it dropped and added.
pub fn sync(entities: &mut indexmap::IndexMap<String, EntitySettings>, here: &[&str]) -> (usize, usize) {
    if here.is_empty() {
        return (0, 0);
    }
    let before = entities.len();
    entities.retain(|id, _| here.contains(&id.as_str()) || NOT_MOBS.contains(&id.as_str()));
    let dropped = before - entities.len();
    let kept = entities.len();
    for id in here {
        if !entities.contains_key(*id) {
            entities.insert((*id).to_owned(), guess(id));
        }
    }
    (dropped, entities.len() - kept)
}
