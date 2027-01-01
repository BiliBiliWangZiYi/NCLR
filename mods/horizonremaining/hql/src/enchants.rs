//! The enchantments of an item: their colour by level, and those it could still have.

use crate::data::plain;
use crate::price::roman;
use crate::stack::{entry, whole};
use mod_api::{Compound, Tag};
use std::collections::BTreeMap;

/// Each one as the server names it, as the player reads it, the highest level the enchanting table
/// gives (0 for none) and the highest there is. `ultimate_` ones have a colour of their own.
/// The levels, the kinds and what doesn't go together are those of SkyHanni's and NEU's tables, December 2026.
const ALL: &str = "angler=Angler=5/6|aqua_affinity=Aqua Affinity=1/1|bane_of_arthropods=Bane of Arthropods=5/7|big_brain=Big Brain=2/5|blast_protection=Blast Protection=5/7|blessing=Blessing=5/6|bug_blender=Bug Blender=0/5|butcher=Butcher=5/7|caster=Caster=5/6|cayenne=Cayenne=3/5|chance=Chance=3/5|cleave=Cleave=5/6|counter_strike=Counter-Strike=2/5|critical=Critical=5/7|cubism=Cubism=5/6|charm=Charm=0/6|corruption=Corruption=0/5|dedication=Dedication=0/4|delicate=Delicate=4/5|depth_strider=Depth Strider=3/3|aiming=Dragon Tracer=5/5|syphon=Drain=3/5|efficiency=Efficiency=5/10|ender_slayer=Ender Slayer=5/7|execute=Execute=5/6|experience=Experience=3/5|feast=Feast=0/5|feather_falling=Feather Falling=5/10|fire_aspect=Fire Aspect=2/3|fire_protection=Fire Protection=5/7|first_strike=First Strike=4/5|flame=Flame=2/2|fortune=Fortune=3/4|frail=Frail=5/7|frost_walker=Frost Walker=2/2|ferocious_mana=Vivacious Vitality=0/10|forest_pledge=Forest Pledge=2/6|giant_killer=Giant Killer=5/7|dragon_hunter=Gravity=5/6|great_spook=Great Spook=0/1|green_thumb=Green Thumb=0/5|growth=Growth=5/7|harvesting=Harvesting=5/6|hardened_mana=Hardened Vitality=0/10|ice_cold=Ice Cold=0/5|impaling=Impaling=5/5|infinite_quiver=Infinite Quiver=5/10|karma=Karma=0/6|knockback=Knockback=2/2|lapidary=Lapidary=0/5|lethality=Lethality=5/6|life_steal=Life Steal=3/5|looting_new=Looting=5/7|luck_of_the_sea=Luck of the Sea=5/7|lure=Lure=5/6|magnet=Magnet=5/6|mana_steal=Mana Steal=0/3|mana_vampire=Vampiric Vitality=0/10|overload=Overload=0/5|paleontologist=Paleontologist=0/5|pesterminator=Pesterminator=0/6|petalfall=Petalfall=0/5|piercing=Piercing=1/1|piscary=Piscary=5/7|power=Power=5/7|pristine=Prismatic=0/5|projectile_protection=Projectile Protection=5/7|prosecute=Prosecute=5/6|prosperity=Prosperity=0/5|protection=Protection=5/7|punch=Punch=2/2|magmarizer=Pyroclasm=5/6|quantum=Quantum=2/5|quick_bite=Quick Bite=0/5|rainbow=Rainbow=1/3|reflection=Reflection=0/5|rejuvenate=Rejuvenate=0/5|replenish=Replenish=0/1|respiration=Respiration=3/4|respite=Respite=0/5|scavenger=Scavenger=3/6|scuba=Scuba=0/6|sharpness=Sharpness=5/7|silk_touch=Silk Touch=1/1|small_brain=Small Brain=2/5|smarty_pants=Smarty Pants=0/5|smelting_touch=Smelting Touch=1/1|smite=Smite=5/7|snipe=Snipe=3/4|spiked_hook=Spiked Hook=5/7|sugar_rush=Sugar Rush=0/3|sunder=Sunder=0/6|smoldering=Smoldering=5/6|stealth=Stealth=0/6|strong_mana=Strong Vitality=0/10|tabasco=Tabasco=1/3|thorns=Thorns=3/4|thunderbolt=Thunderbolt=5/7|thunderlord=Thunderlord=5/7|tidal=Tidal=0/3|titan_killer=Titan Killer=5/7|transylvanian=Transylvanian=3/5|triple_strike=Triple-Strike=4/5|true_protection=True Protection=0/1|turbo_cactus=Turbo-Cacti=0/7|turbo_cane=Turbo-Cane=0/7|turbo_carrot=Turbo-Carrot=0/7|turbo_coco=Turbo-Cocoa=0/7|turbo_melon=Turbo-Melon=0/7|turbo_mushrooms=Turbo-Mushrooms=0/7|turbo_potato=Turbo-Potato=0/7|turbo_pumpkin=Turbo-Pumpkin=0/7|turbo_warts=Turbo-Warts=0/7|turbo_wheat=Turbo-Wheat=0/7|turbo_rose=Turbo-Rose=0/7|turbo_moonflower=Turbo-Moonflower=0/7|turbo_sunflower=Turbo-Sunflower=0/7|vampirism=Vampirism=5/6|venomous=Venomous=5/7|vicious=Vicious=0/5|arcane=Woodsplitter=5/6|absorb=Absorb=0/10|compact=Compact=0/10|cultivating=Cultivating=0/10|expertise=Expertise=0/10|hecatomb=Hecatomb=0/10|champion=Champion=0/10|toxophilite=Toxophilite=0/10|ultimate_bank=Bank=0/5|ultimate_bobbin_time=Bobbin' Time=0/5|ultimate_chimera=Chimera=0/5|ultimate_combo=Combo=0/5|ultimate_reiterate=Duplex=0/5|ultimate_first_impression=First Impression=0/5|ultimate_flash=Flash=0/5|ultimate_flowstate=Flowstate=0/3|ultimate_last_stand=Last Stand=0/5|ultimate_fatal_tempo=Fatal Tempo=0/5|ultimate_habanero_tactics=Habanero Tactics=4/5|ultimate_inferno=Inferno=0/5|ultimate_jerry=Ultimate Jerry=0/5|ultimate_legion=Legion=0/5|ultimate_missile=Missile=0/5|ultimate_no_pain_no_gain=No Pain No Gain=0/5|ultimate_one_for_all=One For All=0/1|ultimate_refrigerate=Refrigerate=0/5|ultimate_rend=Rend=0/5|ultimate_soul_eater=Soul Eater=0/5|ultimate_sunset=Sunset=0/5|ultimate_the_one=The One=0/5|ultimate_swarm=Swarm=0/5|ultimate_wise=Ultimate Wise=0/5|ultimate_wisdom=Wisdom=0/5|ultimate_crop_fever=Crop Fever=0/5";

const MELEE: &str = "bane_of_arthropods cleave critical cubism dragon_hunter ender_slayer execute experience fire_aspect first_strike giant_killer impaling knockback lethality life_steal looting_new mana_steal prosecute scavenger sharpness smite syphon titan_killer thunderlord thunderbolt triple_strike vampirism venomous vicious ultimate_one_for_all ultimate_soul_eater ultimate_chimera ultimate_combo ultimate_swarm ultimate_wise smoldering ultimate_inferno ultimate_fatal_tempo tabasco champion magmarizer";
const MINE: &str = "compact efficiency experience fortune silk_touch pristine paleontologist ultimate_flowstate lapidary looting_new";
const ROD: &str = "angler blessing caster expertise frail looting_new luck_of_the_sea lure magnet spiked_hook impaling charm corruption ultimate_inferno ultimate_fatal_tempo ultimate_flash tabasco piscary quick_bite magmarizer";
const FARM: &str = "replenish harvesting turbo_wheat turbo_cactus turbo_cane turbo_warts turbo_carrot turbo_potato turbo_mushrooms turbo_rose turbo_moonflower turbo_sunflower turbo_coco turbo_melon turbo_pumpkin cultivating delicate dedication ultimate_sunset feast";
/// What any piece of armour takes.
const WORN: &str = "protection blast_protection fire_protection projectile_protection growth rejuvenate respite thorns ultimate_bank ultimate_last_stand ultimate_legion ultimate_no_pain_no_gain ultimate_wisdom hardened_mana strong_mana mana_vampire ferocious_mana ultimate_habanero_tactics ultimate_bobbin_time pesterminator ultimate_refrigerate ice_cold";
const TORSO: &str = "counter_strike true_protection reflection";
const JEWEL: &str = "cayenne prosperity green_thumb";
/// The kinds as an item's last line names them, and what each takes.
const KINDS: [(&str, &[&str]); 23] = [
    ("SWORD", &[MELEE]),
    ("LONGSWORD", &[MELEE]),
    ("GAUNTLET", &[MELEE, MINE, "efficiency fortune silk_touch"]),
    ("FISHING WEAPON", &[MELEE, "angler blessing caster expertise frail luck_of_the_sea lure magnet spiked_hook ultimate_flash piscary"]),
    ("BOW", &["aiming chance cubism dragon_hunter flame impaling infinite_quiver looting_new piercing overload power punch snipe ultimate_soul_eater ultimate_chimera ultimate_swarm ultimate_wise ultimate_rend ultimate_reiterate smoldering ultimate_inferno ultimate_fatal_tempo tabasco vicious toxophilite"]),
    ("AXE", &["efficiency looting_new silk_touch absorb karma petalfall ultimate_first_impression ultimate_missile"]),
    ("PICKAXE", &[MINE]),
    ("DRILL", &[MINE]),
    ("SHOVEL", &["efficiency silk_touch"]),
    ("FISHING ROD", &[ROD]),
    ("HOE", &[FARM]),
    ("FARMING TOOL", &[FARM]),
    ("HELMET", &[WORN, "big_brain small_brain aqua_affinity respiration hecatomb transylvanian"]),
    ("CHESTPLATE", &[WORN, TORSO]),
    ("LEGGINGS", &[WORN, "smarty_pants tidal"]),
    ("BOOTS", &[WORN, "sugar_rush feather_falling depth_strider frost_walker"]),
    ("CARNIVAL MASK", &[WORN, TORSO]),
    ("NECKLACE", &[JEWEL, "quantum ultimate_the_one"]),
    ("CLOAK", &[JEWEL]),
    ("BELT", &[JEWEL]),
    ("BRACELET", &[JEWEL]),
    ("GLOVES", &["cayenne prosperity"]),
    ("WAND", &[]),
];
/// Of each of these an item has one at most; so it is with the ultimate ones and with the turbo ones.
const EITHER: [&str; 12] = [
    "silk_touch fortune", "protection blast_protection fire_protection projectile_protection", "rejuvenate respite", "thunderlord thunderbolt",
    "syphon life_steal mana_steal", "execute prosecute", "depth_strider frost_walker", "first_strike triple_strike", "giant_killer titan_killer",
    "hardened_mana strong_mana mana_vampire ferocious_mana", "reflection thorns", "big_brain small_brain",
];
const ALONE: &str = "ultimate_one_for_all";
const TIERS: [&str; 9] = ["COMMON", "UNCOMMON", "RARE", "EPIC", "LEGENDARY", "MYTHIC", "DIVINE", "SPECIAL", "SUPREME"];

struct One {
    id: &'static str,
    name: &'static str,
    table: i64,
    most: i64,
}
fn all() -> impl Iterator<Item = One> {
    ALL.split('|').filter_map(|part| {
        let mut parts = part.split('=');
        let (id, name, (table, most)) = (parts.next()?, parts.next()?, parts.next()?.split_once('/')?);
        Some(One { id, name, table: table.parse().ok()?, most: most.parse().ok()? })
    })
}
/// The ones that can't be together have the same family.
fn family(id: &str) -> Option<usize> {
    match id {
        _ if id.starts_with("ultimate_") => Some(100),
        _ if id.starts_with("turbo_") => Some(101),
        _ => EITHER.iter().position(|e| e.split(' ').any(|one| one == id)),
    }
}
/// The enchantments the server says are on it, in small letters.
fn on(tag: &Compound) -> BTreeMap<String, i64> {
    let Some(Tag::Compound(map)) = entry(tag, "enchantments") else { return BTreeMap::new() };
    let mut has: BTreeMap<_, _> = map.iter().filter_map(|(name, n)| Some((name.to_string_lossy().to_lowercase(), whole(n)?))).collect();
    // What Looting was called until it gave Magic Find: an item may still say so.
    if let Some(n) = has.remove("looting") {
        has.entry("looting_new".into()).or_insert(n);
    }
    has
}
/// The place of the line with the rarity, and what kind of item it says this is.
fn kind(lines: &[String]) -> Option<(usize, &'static [&'static str])> {
    let (at, line) = lines.iter().enumerate().rev().find(|(_, line)| line.split(' ').any(|w| TIERS.contains(&w)))?;
    let words = line.split_whitespace().skip_while(|w| !TIERS.contains(w)).skip(1);
    // One whose rarity was raised has a dancing letter at each end.
    let words: Vec<_> = words.filter(|w| w.len() > 1 && !["DUNGEON", "SPECIAL"].contains(w)).collect();
    let named = words.join(" ");
    KINDS.iter().find(|k| k.0 == named).map(|k| (at, k.1))
}

/// Those it could have besides what it has. What can't be together counts once, as a choice.
pub fn missing(tag: &Compound, lines: &[String]) -> Vec<String> {
    let has = on(tag);
    let id = crate::stack::text(tag, "id").unwrap_or_default();
    let Some((_, takes)) = kind(lines).filter(|_| id != "ENCHANTED_BOOK") else { return Vec::new() };
    let alone = has.contains_key(ALONE);
    let had: Vec<usize> = has.keys().filter_map(|id| family(id)).collect();
    let mut found: Vec<(Option<usize>, Vec<String>)> = Vec::new();
    for one in all() {
        let fits = takes.iter().any(|t| t.split(' ').any(|t| t == one.id));
        let family = family(one.id);
        // One For All throws out the melee ones, and doesn't go on a sword that has some.
        let barred = MELEE.split(' ').any(|t| t == one.id) && alone && !["champion", "tabasco", "magmarizer"].contains(&one.id)
            || one.id == ALONE && has.keys().any(|h| !h.starts_with("ultimate_") && MELEE.split(' ').any(|m| m == h));
        if !fits || barred || has.contains_key(one.id) || family.is_some_and(|f| had.contains(&f)) {
            continue;
        }
        let name = one.name.to_owned();
        match found.iter_mut().find(|f| f.0.is_some() && f.0 == family) {
            Some(choice) => choice.1.push(name),
            None => found.push((family, vec![name])),
        }
    }
    found.sort_by_key(|f| f.0 != Some(100));
    found.into_iter().map(|(family, names)| format!("{}{}", if family == Some(100) { "§d" } else { "§7" }, names.join(" §8/ §7"))).collect()
}

/// The colour of an enchantment of this level.
fn colour(one: &One, n: i64) -> &'static str {
    match n {
        _ if one.id.starts_with("ultimate_") => "§d§l",
        n if n >= one.most => "§6",
        n if n > one.table => "§5",
        n if n == one.table => "§9",
        _ => "§f",
    }
}
/// `line` in the colours of the levels, when it is nothing but enchantments that are on the item.
fn coloured(line: &str, has: &BTreeMap<String, i64>) -> Option<String> {
    let (text, comma) = line.trim().strip_suffix(',').map_or((line.trim(), ""), |t| (t, "§9,"));
    let parts = text.split(", ").map(|part| {
        let (name, level) = part.trim().rsplit_once(' ')?;
        let one = all().find(|one| one.name == name)?;
        let n = *has.get(one.id)?;
        (roman(n) == level || n.to_string() == level).then(|| format!("{}{part}", colour(&one, n)))
    });
    Some(parts.collect::<Option<Vec<_>>>()?.join("§9, ") + comma)
}

/// What changes in a tooltip.
#[derive(Debug, Default, PartialEq)]
pub struct Change {
    /// Lines to replace.
    pub lines: Vec<(usize, String)>,
    /// Where to put more, and what.
    pub more: Option<(usize, Vec<String>)>,
}
/// `lines` is the tooltip without its colours; `whole` when what is missing is to be listed.
pub fn change(tag: &Compound, lines: &[String], colours: bool, counts: bool, whole: bool) -> Change {
    let lines: Vec<String> = lines.iter().map(|l| plain(l)).collect();
    let has = on(tag);
    let found: Vec<_> = lines.iter().enumerate().skip(1).filter_map(|(n, l)| Some((n, coloured(l, &has)?))).collect();
    let missing = if counts { missing(tag, &lines) } else { Vec::new() };
    let more = (!missing.is_empty()).then(|| {
        // After the paragraph of the enchantments, or over the rarity.
        let end = found.last().map(|last| (last.0..lines.len()).find(|&n| lines[n].trim().is_empty()).unwrap_or(lines.len()));
        let mut more = if whole {
            let title = format!("§cMissing enchantments ({}):", missing.len());
            std::iter::once(title).chain(missing.iter().flat_map(|m| broken(m))).collect()
        } else {
            vec![format!("§c{} missing enchantment{}", missing.len(), if missing.len() > 1 { "s" } else { "" })]
        };
        let at = end.unwrap_or_else(|| {
            more.push(String::new());
            kind(&lines).map_or(lines.len(), |k| k.0)
        });
        // A paragraph of its own under theirs.
        if end.is_some() {
            more.insert(0, String::new());
        }
        (at, more)
    });
    Change { lines: if colours { found } else { Vec::new() }, more }
}
/// A choice of many in lines that a tooltip has room for.
fn broken(line: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let code: String = line.chars().take(2).collect();
    for name in line.split(" §8/ §7").map(plain) {
        match lines.last_mut().filter(|l| l.chars().count() + name.chars().count() < 52) {
            Some(last) => *last += &format!(" §8/ {code}{name}"),
            None => lines.push(format!("{} {code}{name}", if lines.is_empty() { "§8-" } else { "  " })),
        }
    }
    lines
}
impl Change {
    /// The same for lines with their colours.
    pub fn apply(self, lines: &mut Vec<String>) {
        for (n, line) in self.lines {
            lines[n] = line;
        }
        if let Some((at, more)) = self.more {
            lines.splice(at..at, more);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(on: &[(&str, i32)]) -> Compound {
        let mut tag = Compound::new();
        let mut map = Compound::new();
        on.iter().for_each(|(name, n)| drop(map.insert((*name).into(), Tag::Int(*n))));
        tag.insert("id".into(), Tag::String("HYPERION".into()));
        tag.insert("enchantments".into(), Tag::Compound(map));
        tag
    }
    fn lines(all: &[&str]) -> Vec<String> {
        all.iter().map(|l| (*l).to_owned()).collect()
    }

    #[test]
    fn the_tables_agree() {
        let ids: Vec<_> = all().map(|one| one.id).collect();
        assert_eq!(ids.len(), ALL.split('|').count());
        let known = |list: &str| list.split(' ').for_each(|id| assert!(ids.contains(&id), "{id}"));
        KINDS.iter().flat_map(|k| k.1).chain(&EITHER).for_each(|list| known(list));
    }

    #[test]
    fn levels_have_their_colours() {
        let tag = item(&[("sharpness", 7), ("smite", 6), ("cleave", 5), ("looting", 3), ("ultimate_wise", 5), ("champion", 4)]);
        let text = lines(&["§6Hyperion", "", "§d§lUltimate Wise V§9, §9Sharpness VII§9, §9Smite VI,", "§9Cleave V, §9Looting III, §9Champion IV", "", "§7Sharpness VII is good", "", "§6§lLEGENDARY DUNGEON SWORD"]);
        let mut out = text.clone();
        change(&tag, &text, true, false, false).apply(&mut out);
        assert_eq!(out[2], "§d§lUltimate Wise V§9, §6Sharpness VII§9, §5Smite VI§9,");
        assert_eq!(out[3], "§9Cleave V§9, §fLooting III§9, §5Champion IV");
        assert_eq!((out.len(), &out[5]), (text.len(), &text[5]));
    }

    #[test]
    fn looting_is_known_by_both_its_names() {
        let kinds = ["SWORD", "BOW", "AXE", "DRILL", "FISHING ROD"];
        for name in ["looting", "looting_new"] {
            for (n, level, colour) in [(4, "IV", "§f"), (5, "V", "§9"), (6, "VI", "§5"), (7, "VII", "§6")] {
                let (tag, text) = (item(&[(name, n)]), lines(&["Blade", &format!("Looting {level}"), "LEGENDARY SWORD"]));
                assert_eq!(change(&tag, &text, true, false, false).lines, [(1, format!("{colour}Looting {level}"))]);
                assert!(kinds.iter().all(|k| !missing(&tag, &lines(&[&format!("LEGENDARY {k}")])).join("").contains("Looting")));
            }
        }
        assert!(kinds.iter().all(|k| missing(&item(&[]), &lines(&[&format!("LEGENDARY {k}")])).join("").contains("Looting")));
    }

    #[test]
    fn what_is_missing_is_counted_then_listed() {
        let tag = item(&[("sharpness", 7), ("ultimate_wise", 5), ("life_steal", 3), ("first_strike", 4)]);
        let text = lines(&["§6Hyperion", "", "§d§lUltimate Wise V§9, §9Sharpness VII§9, §9Life Steal III", "§9First Strike IV", "", "§6§l§ka§r §6§lMYTHIC DUNGEON SWORD §6§l§ka"]);
        let gone = missing(&tag, &text.iter().map(|l| plain(l)).collect::<Vec<_>>());
        let said = gone.join("\n");
        for no in ["Chimera", "One For All", "Drain", "Mana Steal", "Triple-Strike", "Sharpness", "§d"] {
            assert!(!said.contains(no), "{no} in {said}");
        }
        assert!(said.contains("Smite") && said.contains("Thunderbolt §8/ §7Thunderlord") && said.contains("Champion"));
        let mut out = text.clone();
        change(&tag, &text, false, true, false).apply(&mut out);
        assert!(out[4].is_empty() && out[6].is_empty());
        assert_eq!(out[5], format!("§c{} missing enchantments", gone.len()));
        let mut out = text.clone();
        change(&tag, &text, false, true, true).apply(&mut out);
        assert!(out[4].is_empty() && out[5].contains("Missing") && !out.iter().any(|l| l.contains(" missing ")) && out.len() > text.len() + gone.len());
        // With One For All, nothing of what it replaces; with nothing on it, the ultimate ones are one choice.
        assert!(!missing(&item(&[("ultimate_one_for_all", 1)]), &lines(&["LEGENDARY SWORD"])).join("").contains("Smite"));
        // Gone from the game.
        assert!(["SWORD", "BOW"].iter().all(|k| !missing(&item(&[]), &lines(&[&format!("LEGENDARY {k}")])).join("").contains("Divine Gift")));
        let bare = missing(&item(&[]), &lines(&["Boots", "RARE BOOTS"]));
        assert!(bare[0].starts_with("§dBank") && bare[0].contains("Wisdom"));
        assert_eq!(bare.iter().filter(|l| l.contains("Protection")).count(), 1);
        let mut out = lines(&["Boots", "", "RARE BOOTS"]);
        change(&item(&[]), &out.clone(), true, true, false).apply(&mut out);
        assert!(out[2].contains("missing") && out[3].is_empty() && out[4] == "RARE BOOTS");
        // What takes none says nothing.
        assert!(missing(&item(&[]), &lines(&["Bone", "COMMON"])).is_empty() && missing(&item(&[]), &lines(&["RARE ACCESSORY"])).is_empty());
    }
}