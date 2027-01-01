//! What can be fished, and how the chat, the name tags and the menus tell of it.

use crate::data::{plain, time};
use std::collections::BTreeMap;

/// The sea creatures: their name, what the chat says when one is caught, the colour of their
/// rarity, and whether they are rare ones.
pub const CREATURES: &[(&str, &str, char, bool)] = &[
    ("Sea Walker", "You caught a Sea Walker.", 'f', false),
    ("Sea Archer", "You reeled in a Sea Archer.", 'a', false),
    ("Sea Leech", "Gross! A Sea Leech!", '9', false),
    ("Outpost Protector", "You have awoken the Outpost Protector, prepare for a battle!", '5', false),
    ("Hub Guardian", "You've discovered a Hub Guardian of the sea.", '6', true),
    ("Water Hydra", "The Water Hydra has come to test your strength.", 'd', true),
    ("Night Squid", "Pitch darkness reveals a Night Squid.", 'f', false),
    ("Agarimoo", "Your Chumcap Bucket trembles, it's an Agarimoo.", '9', false),
    ("Carrot King", "Is this even a fish? It's the Carrot King!", '9', true),
    ("Squid", "A Squid appeared.", 'f', false),
    ("Sea Guardian", "You stumbled upon a Sea Guardian.", 'f', false),
    ("Rider of the Deep", "The Rider of the Deep has emerged.", 'a', false),
    ("Sea Witch", "It looks like you've disrupted the Sea Witch's brewing session. Watch out, she's furious!", 'a', false),
    ("Catfish", "Huh? A Catfish!", '9', false),
    ("Frozen Steve", "Frozen Steve fell into the pond long ago, never to resurface...until now!", 'f', false),
    ("Frosty", "It's a snowman! He looks harmless.", 'f', false),
    ("Grinch", "The Grinch stole Jerry's Gifts...get them back!", 'a', false),
    ("Nutcracker", "You found a forgotten Nutcracker laying beneath the ice.", '5', false),
    ("Yeti", "What is this creature!?", '6', true),
    ("Reindrake", "A Reindrake forms from the depths.", 'd', true),
    ("Scarecrow", "Phew! It's only a Scarecrow.", 'f', false),
    ("Nightmare", "You hear trotting from beneath the waves, you caught a Nightmare.", '9', false),
    ("Werewolf", "It must be a full moon, a Werewolf appears.", '5', false),
    ("Phantom Fisher", "The spirit of a long lost Phantom Fisher has come to haunt you.", '6', true),
    ("Grim Reaper", "This can't be! The manifestation of death himself!", '6', true),
    ("Jumpin' Jack", "Watch out! It's Jumpin' Jack.", 'f', false),
    ("Nurse Shark", "A tiny fin emerges from the water, you've caught a Nurse Shark.", 'f', false),
    ("Blue Shark", "You spot a fin as blue as the water it came from, it's a Blue Shark.", 'a', false),
    ("Tiger Shark", "A striped beast bounds from the depths, the wild Tiger Shark!", '5', false),
    ("Great White Shark", "Hide no longer, a Great White Shark has tracked your scent and thirsts for your blood!", '6', true),
    ("Oasis Sheep", "An Oasis Sheep appears from the water.", 'a', false),
    ("Oasis Rabbit", "An Oasis Rabbit appears from the water.", 'a', false),
    ("Small Mithril Grubber", "A leech of the mines surfaces... you've caught a Mithril Grubber.", 'a', false),
    ("Medium Mithril Grubber", "A leech of the mines surfaces... you've caught a Medium Mithril Grubber.", 'a', false),
    ("Large Mithril Grubber", "A leech of the mines surfaces... you've caught a Large Mithril Grubber.", 'a', false),
    ("Bloated Mithril Grubber", "A leech of the mines surfaces... you've caught a Bloated Mithril Grubber.", 'a', false),
    ("Lava Blaze", "A Lava Blaze has surfaced from the depths!", '9', false),
    ("Lava Pigman", "A Lava Pigman arose from the depths!", '9', false),
    ("Flaming Worm", "A Flaming Worm surfaces from the depths!", '9', false),
    ("Water Worm", "A Water Worm surfaces!", '9', false),
    ("Poisoned Water Worm", "A Poisoned Water Worm surfaces!", '9', false),
    ("Abyssal Miner", "An Abyssal Miner breaks out of the water!", '6', true),
    ("Moogma", "You hear a faint Moo from the lava... A Moogma appears.", '9', false),
    ("Magma Slug", "From beneath the lava appears a Magma Slug.", '9', false),
    ("Pyroclastic Worm", "You feel the heat radiating as a Pyroclastic Worm surfaces.", '9', false),
    ("Lava Flame", "A Lava Flame flies out from beneath the lava.", '9', false),
    ("Fire Eel", "A Fire Eel slithers out from the depths.", '9', false),
    ("Lava Leech", "A small but fearsome Lava Leech emerges.", '9', false),
    ("Taurus", "Taurus and his steed emerge.", '9', false),
    ("Thunder", "You hear a massive rumble as Thunder emerges.", 'd', true),
    ("Lord Jawbus", "You have angered a legendary creature... Lord Jawbus has arrived.", 'd', true),
    ("Plhlegblast", "WOAH! A Plhlegblast appeared.", 'd', true),
    ("Trash Gobbler", "The Trash Gobbler is hungry for you!", 'f', false),
    ("Banshee", "The desolate wail of a Banshee breaks the silence.", '9', false),
    ("Alligator", "A long snout breaks the surface of the water. It's an Alligator!", '6', true),
    ("Dumpster Diver", "A Dumpster Diver has emerged from the swamp!", 'a', false),
    ("Bayou Sludge", "A swampy mass of slime emerges, the Bayou Sludge!", '5', false),
    ("Titanoboa", "A massive Titanoboa surfaces. Its body stretches as far as the eye can see.", 'd', true),
    ("Ragnarok", "The sky darkens and the air thickens. The end times are upon us: Ragnarok is here.", 'd', true),
    ("Volcanic Snail", "You feel a burning sensation as you reel in a Volcanic Snail!", 'a', false),
    ("Fireproof Witch", "Trouble's brewing, it's a Fireproof Witch!", '9', false),
    ("Fried Chicken", "Smells of burning. Must be a Fried Chicken.", 'f', false),
    ("Magma Pillar", "A Magma Pillar rises from the lava.", '5', false),
    ("Fiery Scuttler", "A Fiery Scuttler inconspicuously waddles up to you, friends in tow.", '6', true),
    ("Wiki Tiki", "The water bubbles and froths. A massive form emerges- you have disturbed the Wiki Tiki! You shall pay the price.", 'd', true),
    ("Blue Ringed Octopus", "A garish set of tentacles arise. It's a Blue Ringed Octopus!", '6', true),
    ("Snapping Turtle", "A Snapping Turtle is coming your way, and it's ANGRY!", '9', false),
    ("Frog Man", "Is it a frog? Is it a man? Well, yes, sorta, IT'S FROG MAN!!!!!!", 'f', false),
    ("Inkling", "You get an inkling that you've caught... an Inkling!", 'a', false),
    ("Manta Ray", "A majestic creature rises from the water. It's a Manta Ray.", '5', false),
    ("Wetwing", "Look! A Wetwing emerges!", 'a', false),
    ("Ent", "You've hooked an Ent, as ancient as the forest itself.", '5', false),
    ("Tadgang", "A gang of Liltads!", '9', false),
    ("Bogged", "You've hooked a Bogged!", 'f', false),
    ("Stridersurfer", "You caught a Stridersurfer.", '9', false),
    ("The Loch Emperor", "The Loch Emperor arises from the depths.", '6', true),
    ("Nessie", "You've caused a disturbance in the loch. Could it be... Nessie?", 'd', true),
    ("Atoll Croaker", "An inquisitive Atoll Croaker takes the bait!", 'f', false),
    ("Lotus Guardian", "A Lotus Guardian emerges, ready to protect the Atoll.", 'a', false),
    ("gorF", "What even is that?! A... gorF?", '9', false),
    ("Drowned Captain", "A Drowned Captain takes hold of your bobber!", '5', false),
    ("Puddle Jumper", "A Puddle Jumper is preparing for liftoff\u{2014}cast your rod into it and hold on tight!", '6', true),
    ("Frog Prince", "Bow down before the Frog Prince... or pay the hefty price!", 'd', true),
    ("Haggard", "A Haggard stumbles to the shore, ready for a fight!", 'f', false),
    ("Brineling", "A Brineling interrupts you with a stream of bubbles!", 'a', false),
    ("Sprawl", "A Sprawl emerges from the blue, and it's looking for you!", '9', false),
    ("Torrid", "The laughter of a Torrid echoes through the air.", '5', false),
    ("Silkbreeze", "Something zips through the air - it's a Silkbreeze!", '6', true),
    ("Giant Isopod", "A Giant Isopod was dredged up from the depths!", 'd', true),
];
/// The creature the chat says was just caught.
pub fn caught(said: &str) -> Option<usize> {
    CREATURES.iter().position(|c| c.1 == said)
}
/// Whether the chat says that two were hooked at once; the creature comes right after.
pub fn double(said: &str) -> bool {
    said.starts_with("It's a Double Hook!")
}
/// The creature a name tag belongs to: "[Lv400] Yeti 1.2M/2M❤".
pub fn tagged(tag: &str) -> Option<usize> {
    if !tag.contains('❤') {
        return None;
    }
    let edge = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
    // Alone, or after "Corrupted", whose letters touch the name.
    let has = |name: &str| {
        tag.match_indices(name).any(|(at, _)| {
            let (before, after) = (&tag[..at], &tag[at + name.len()..]);
            before.ends_with("Corrupted ") || edge(before.chars().next_back()) && edge(after.chars().next())
        })
    };
    (0..CREATURES.len()).filter(|n| has(CREATURES[*n].0)).max_by_key(|n| CREATURES[*n].0.len())
}

/// What the sharks are of, in the order they are counted, and their colours.
pub const SHARKS: [(&str, char); 4] = [("Nurse Shark", 'a'), ("Blue Shark", '9'), ("Tiger Shark", '5'), ("Great White Shark", '6')];
pub const FESTIVAL_ENDS: &str = "FISHING FESTIVAL The festival has concluded!";

/// The coins of a treasure: "GOOD CATCH! You caught 36,064 Coins!"
pub fn treasure(said: &str) -> Option<i64> {
    let (_, rest) = said.split_once("CATCH! You caught ")?;
    rest.strip_suffix(" Coins!")?.replace(',', "").parse().ok()
}

/// The trophy fish, with the colours of their rarity.
pub const TROPHIES: [(&str, char); 18] = [
    ("Blobfish", 'f'), ("Gusher", 'f'), ("Steaming-Hot Flounder", 'f'), ("Sulphur Skitter", 'f'), ("Obfuscated-1", 'f'), ("Slugfish", 'a'), ("Flyfish", 'a'), ("Obfuscated-2", 'a'), ("Lavahorse", '9'),
    ("Mana Ray", '9'), ("Volcanic Stonefish", '9'), ("Vanille", '9'), ("Obfuscated-3", '9'), ("Skeleton Fish", '5'), ("Moldfin", '5'), ("Soul Fish", '5'), ("Karate Fish", '5'), ("Golden Fish", '6'),
];
/// Their tiers, with their colours.
pub const TIERS: [(&str, char); 4] = [("BRONZE", '8'), ("SILVER", '7'), ("GOLD", '6'), ("DIAMOND", 'b')];
pub type Trophies = BTreeMap<usize, [u32; 4]>;
fn letters(name: &str) -> String {
    name.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_lowercase()
}
/// The trophy fish of that name, however it is written.
pub fn trophy_named(name: &str) -> Option<usize> {
    let name = letters(name);
    TROPHIES.iter().position(|t| letters(t.0) == name)
}
/// "TROPHY FISH! You caught Blobfish BRONZE!": which, and its tier.
pub fn trophy(said: &str) -> Option<(usize, usize)> {
    let (_, rest) = said.split_once("TROPHY FISH! You caught ")?;
    let (name, tier) = rest.trim_end_matches(['!', '.']).trim_end().rsplit_once(' ')?;
    let name = name.strip_prefix("an ").or_else(|| name.strip_prefix("a ")).unwrap_or(name);
    Some((trophy_named(name)?, TIERS.iter().position(|t| t.0 == tier)?))
}
/// The counts under a fish of Odger's menu: "Gold ✔ (12)", "Diamond ✖".
pub fn counts(lines: &[String]) -> Option<[u32; 4]> {
    let mut out = [None; 4];
    for line in lines {
        let line = plain(line);
        let words: Vec<_> = line.split_whitespace().collect();
        let Some(tier) = words.first().and_then(|w| TIERS.iter().position(|t| t.0.eq_ignore_ascii_case(w))) else { continue };
        match words[1..] {
            ["✔", n] => out[tier] = n.trim_matches(['(', ')']).replace(',', "").parse().ok(),
            ["✖"] => out[tier] = Some(0),
            _ => {}
        }
    }
    out.iter().any(Option::is_some).then(|| out.map(|n| n.unwrap_or(0)))
}
/// The lines of the trophy fish; `missing`: only those without a diamond.
pub fn trophy_lines(all: &Trophies, missing: bool, title: &str, done: &str) -> Vec<String> {
    if all.is_empty() {
        return Vec::new();
    }
    let of = |n: usize| all.get(&n).copied().unwrap_or_default();
    let have = |tier: usize| (0..TROPHIES.len()).filter(|n| of(*n)[tier] > 0).count();
    let mut out = vec![format!("§6§l{title}"), TIERS.iter().enumerate().map(|(n, t)| format!("§{}{}", t.1, have(n))).collect::<Vec<_>>().join(" §7- ") + &format!(" §7/ {}", TROPHIES.len())];
    for (n, (name, colour)) in TROPHIES.iter().enumerate() {
        let counts = of(n);
        if missing && counts[3] > 0 {
            continue;
        }
        let part = |(n, t): (usize, &(&str, char))| if counts[n] > 0 { format!("§{}{}", t.1, counts[n]) } else { "§c✖".to_owned() };
        out.push(format!("§{colour}{name}§7: {}", TIERS.iter().enumerate().map(part).collect::<Vec<_>>().join(" ")));
    }
    if out.len() == 2 {
        out.push(format!("§a{done}"));
    }
    out
}
pub fn write_trophies(all: &Trophies) -> String {
    all.iter().map(|(n, c)| format!("{} {} {} {} {}\n", letters(TROPHIES[*n].0), c[0], c[1], c[2], c[3])).collect()
}
pub fn read_trophies(text: &str) -> Trophies {
    let line = |line: &str| {
        let mut words = line.split_whitespace();
        let fish = trophy_named(words.next()?)?;
        let counts: Vec<u32> = words.filter_map(|w| w.parse().ok()).collect();
        Some((fish, counts.try_into().ok()?))
    };
    text.lines().filter_map(line).collect()
}

/// The Golden Fish: it may come after eight minutes of fishing in the lava and surely after twelve,
/// as long as the line is thrown again within three.
#[derive(Default)]
pub struct Gold {
    since: Option<u64>,
    pub thrown: Option<u64>,
    /// When it leaves, while it is there, and how often it was hooked.
    pub leaves: Option<u64>,
    pub hits: u32,
}
pub const THROWS: u64 = 180_000;
const LEAVES: u64 = 60_000;
const MAY: u64 = 480_000;
const MUST: u64 = 720_000;
impl Gold {
    pub fn throw(&mut self, now: u64) {
        if self.thrown.is_none_or(|at| now.saturating_sub(at) > THROWS) {
            (self.since, self.leaves) = (Some(now), None);
        }
        self.thrown = Some(now);
    }
    /// What the chat says of it: whether it came, and whether it is weak.
    pub fn hear(&mut self, said: &str, now: u64) -> Option<bool> {
        if said == "You spot a Golden Fish surface from beneath the lava!" {
            (self.leaves, self.hits) = (Some(now + LEAVES), 0);
            return Some(false);
        }
        if said.starts_with("The Golden Fish escapes your hook but looks weakened") {
            (self.leaves, self.hits) = (Some(now + LEAVES), self.hits + 1);
        } else if said == "The Golden Fish is weak!" {
            (self.leaves, self.hits) = (Some(now + LEAVES), 3);
            return Some(true);
        } else if said.starts_with("The Golden Fish swims back beneath the lava") {
            self.gone(now);
        }
        None
    }
    /// It left, or was caught.
    pub fn gone(&mut self, now: u64) {
        (self.leaves, self.hits, self.since) = (None, 0, Some(now));
    }
    /// How many seconds are left to throw the line again, while it counts.
    pub fn again(&self, now: u64) -> Option<u64> {
        self.thrown.and_then(|at| (at + THROWS).checked_sub(now)).map(|left| left / 1000)
    }
    pub fn lines(&self, now: u64, say: &dyn Fn(&str) -> String) -> Vec<String> {
        let Some(again) = self.again(now) else { return Vec::new() };
        let mut out = vec!["§6§lGolden Fish".to_owned()];
        if let Some(left) = self.leaves.and_then(|at| at.checked_sub(now)) {
            out.push(format!("§a§l{} §b{}s §7({}/3)", say("hql.sea.there"), left / 1000, self.hits));
            return out;
        }
        let Some(past) = self.since.map(|at| now.saturating_sub(at)) else { return out };
        out.push(if past < MAY {
            format!("§e{}§7: §b{}", say("hql.sea.may"), time(((MAY - past) / 1000) as f64))
        } else {
            format!("§e{}§7: §a{}%", say("hql.sea.chance"), ((past - MAY) * 100 / (MUST - MAY)).min(100))
        });
        out.push(format!("§e{}§7: {}{}", say("hql.sea.throw"), if again < 30 { "§c" } else { "§f" }, time(again as f64)));
        out
    }
}
/// What is left of a Totem of Corruption, in seconds: "Remaining: 2m 30s".
pub fn remaining(tag: &str) -> Option<u64> {
    crate::plots::seconds(tag.trim().strip_prefix("Remaining: ")?)
}
