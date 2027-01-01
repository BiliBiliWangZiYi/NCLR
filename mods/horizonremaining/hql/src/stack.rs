//! Which SkyBlock item a stack of the game is.

use crate::data::{Data, Words, initials, plain};
use mod_api::{ClientHost, Compound, ItemStack, Tag};

pub fn entry<'a>(data: &'a Compound, key: &str) -> Option<&'a Tag> {
    data.iter().find(|(name, _)| name.to_string_lossy() == key).map(|e| e.1)
}

pub fn text(data: &Compound, key: &str) -> Option<String> {
    match entry(data, key)? {
        Tag::String(s) => Some(s.to_string_lossy().to_string()),
        _ => None,
    }
}
pub fn whole(tag: &Tag) -> Option<i64> {
    Some(match tag {
        Tag::Byte(n) => i64::from(*n),
        Tag::Short(n) => i64::from(*n),
        Tag::Int(n) => i64::from(*n),
        Tag::Long(n) => *n,
        _ => return None,
    })
}
/// The first entry of a compound such as `enchantments: {sharpness: 5}`.
fn first(data: &Compound, key: &str) -> Option<(String, i64)> {
    let Tag::Compound(map) = entry(data, key)? else { return None };
    let (name, level) = map.iter().next()?;
    Some((name.to_string_lossy().to_uppercase(), whole(level)?))
}
/// The value of `key` in a pet's JSON, a flat one.
pub fn field<'a>(json: &'a str, key: &str) -> Option<&'a str> {
    let after = json.split_once(&format!("\"{key}\""))?.1;
    after.trim_start().strip_prefix(':')?.trim_start().strip_prefix('"')?.split('"').next()
}

/// The ids the item table may have this under, the likeliest first.
pub fn ids(data: &Compound) -> Vec<String> {
    let Some(id) = text(data, "id") else { return Vec::new() };
    let special = match id.as_str() {
        "PET" => text(data, "petInfo").and_then(|pet| {
            let tiers = ["COMMON", "UNCOMMON", "RARE", "EPIC", "LEGENDARY", "MYTHIC"];
            let tier = tiers.iter().position(|t| field(&pet, "tier") == Some(t))?;
            Some(format!("{};{tier}", field(&pet, "type")?))
        }),
        "ENCHANTED_BOOK" => first(data, "enchantments").map(|(name, n)| format!("{name};{n}")),
        "RUNE" | "UNIQUE_RUNE" => first(data, "runes").map(|(name, n)| format!("{name}_RUNE;{n}")),
        "ATTRIBUTE_SHARD" => first(data, "attributes").map(|(name, _)| format!("ATTRIBUTE_SHARD_{name};1")),
        "POTION" => text(data, "potion").map(|name| {
            let level = entry(data, "potion_level").and_then(whole).unwrap_or(1);
            format!("POTION_{};{level}", name.to_uppercase())
        }),
        _ => None,
    };
    let mut ids: Vec<String> = special.into_iter().collect();
    ids.push(id.replace(':', "-"));
    if let Some(base) = id.strip_prefix("STARRED_") {
        ids.push(base.to_owned());
    }
    ids
}

/// What the server says of a stack.
pub fn tag(stack: &ItemStack) -> Option<&Compound> {
    match entry(stack.components()?.as_nbt(), "minecraft:custom_data")? {
        Tag::Compound(data) => Some(data),
        _ => None,
    }
}

/// Whether the server marked this as an item of SkyBlock's, which no other game there does.
pub fn marked(table: &Data, stack: &ItemStack) -> bool {
    let data = stack.components().and_then(|c| entry(c.as_nbt(), "minecraft:custom_data"));
    matches!(data, Some(Tag::Compound(data)) if ids(data).iter().any(|id| table.find(id).is_some()))
}
/// The island, or the dungeon, the player list names, which only SkyBlock's does.
pub fn island(mut lines: impl Iterator<Item = String>) -> Option<String> {
    lines.find_map(|line| {
        let line = plain(&line);
        let place = ["Area:", "Dungeon:"].iter().find_map(|key| line.trim_start().strip_prefix(key))?;
        Some(place.trim().to_owned()).filter(|name| !name.is_empty())
    })
}
pub fn names_island(lines: impl Iterator<Item = String>) -> bool {
    island(lines).is_some()
}

pub fn identify(host: &dyn ClientHost, table: &Data, stack: &ItemStack) -> Option<u32> {
    let patch = stack.components().map(|c| c.as_nbt());
    let data = patch.and_then(|p| entry(p, "minecraft:custom_data"));
    if let Some(Tag::Compound(data)) = data
        && let Some(found) = ids(data).iter().find_map(|id| table.find(id))
    {
        return Some(found);
    }
    // The menus show some items with no id: the name says which.
    match stack.display_name_plain(host) {
        Some(name) => table.named(&name),
        None => {
            let id = stack.item().id(host);
            table.find(&id.strip_prefix("minecraft:")?.to_uppercase())
        }
    }
}

/// A text component written with `§` codes, `look` being those of what it is in.
fn coded(tag: &Tag, look: &str, out: &mut String) {
    let put = |text: &str, look: &str, out: &mut String| {
        if !text.is_empty() {
            out.push_str("§r");
            out.push_str(look);
            out.push_str(text);
        }
    };
    match tag {
        Tag::String(s) => put(&s.to_string_lossy(), look, out),
        // The first is what the others are in.
        Tag::List(all) => all.iter().for_each(|t| coded(t, look, out)),
        Tag::Compound(map) => {
            let mut look = look.to_owned();
            if let Some(code) = text(map, "color").and_then(|c| code(&c)) {
                // A colour takes the marks away: they go after it.
                let marks: String = look.chars().collect::<Vec<_>>().chunks(2).filter(|c| "lonmk".contains(c[1])).flatten().collect();
                look = format!("§{code}{marks}");
            }
            for (key, mark) in [("bold", 'l'), ("italic", 'o'), ("underlined", 'n'), ("strikethrough", 'm'), ("obfuscated", 'k')] {
                match entry(map, key).and_then(whole) {
                    Some(0) => look = look.replace(&format!("§{mark}"), ""),
                    Some(_) if !look.contains(&format!("§{mark}")) => look += &format!("§{mark}"),
                    _ => {}
                }
            }
            for key in ["text", ""] {
                if let Some(Tag::String(s)) = entry(map, key) {
                    put(&s.to_string_lossy(), &look, out);
                }
            }
            if let Some(extra) = entry(map, "extra") {
                coded(extra, &look, out);
            }
        }
        _ => {}
    }
}
/// The code of colour `name`, or of the one nearest to `#RRGGBB`.
fn code(name: &str) -> Option<char> {
    const NAMES: [(&str, i32); 16] = [
        ("black", 0), ("dark_blue", 0xAA), ("dark_green", 0xAA00), ("dark_aqua", 0xAAAA),
        ("dark_red", 0xAA_0000), ("dark_purple", 0xAA_00AA), ("gold", 0xFF_AA00), ("gray", 0xAA_AAAA),
        ("dark_gray", 0x55_5555), ("blue", 0x55_55FF), ("green", 0x55_FF55), ("aqua", 0x55_FFFF),
        ("red", 0xFF_5555), ("light_purple", 0xFF_55FF), ("yellow", 0xFF_FF55), ("white", 0xFF_FFFF),
    ];
    let n = match name.strip_prefix('#') {
        Some(hex) => {
            let rgb = i32::from_str_radix(hex, 16).ok()?;
            let far = |other: i32| [16, 8, 0].iter().map(|s| (((rgb >> s) & 255) - ((other >> s) & 255)).pow(2)).sum::<i32>();
            NAMES.iter().enumerate().min_by_key(|(_, c)| far(c.1))?.0
        }
        None => NAMES.iter().position(|c| c.0 == name)?,
    };
    char::from_digit(n as u32, 16)
}
/// A stack's name and description with `§` codes; `plain` is its name when it has none of its own.
pub fn described(patch: Option<&Compound>, plain: String) -> Vec<String> {
    let line = |tag: &Tag, look: &str| {
        let mut out = String::new();
        coded(tag, look, &mut out);
        out
    };
    let own = patch.and_then(|p| entry(p, "minecraft:custom_name").or_else(|| entry(p, "minecraft:item_name")));
    let mut lines = vec![own.map_or(plain, |tag| line(tag, ""))];
    if let Some(Tag::List(lore)) = patch.and_then(|p| entry(p, "minecraft:lore")) {
        lines.extend(lore.iter().map(|tag| line(tag, "§7")));
    }
    lines
}

/// The text of a text component, or of a list of them.
fn read(tag: &Tag, out: &mut String) {
    match tag {
        Tag::String(s) => out.push_str(&s.to_string_lossy()),
        Tag::List(all) => all.iter().for_each(|t| read(t, out)),
        Tag::Compound(map) => ["text", "", "extra"].iter().filter_map(|k| entry(map, k)).for_each(|t| read(t, out)),
        _ => {}
    }
}
pub fn lore(patch: &Compound) -> String {
    let mut out = String::new();
    if let Some(Tag::List(lines)) = entry(patch, "minecraft:lore") {
        for line in lines.iter() {
            read(line, &mut out);
            out.push(' ');
        }
    }
    plain(&out).to_lowercase()
}

/// The rarities, and the colours the server writes them in.
const RARITIES: [(&str, u32); 10] = [
    ("COMMON", 0xFF_FFFF), ("UNCOMMON", 0x55_FF55), ("RARE", 0x55_55FF), ("EPIC", 0xAA_00AA), ("LEGENDARY", 0xFF_AA00),
    ("MYTHIC", 0xFF_55FF), ("DIVINE", 0x55_FFFF), ("SPECIAL", 0xFF_5555), ("ULTIMATE", 0xAA_0000), ("SUPREME", 0xAA_0000),
];
/// The colour of the rarity `line` names, "MYTHIC DUNGEON SWORD", between two scrambled letters
/// on one that was recombobulated; `None` for any other line.
fn rarity_line(line: &str) -> Option<u32> {
    let line = plain(line);
    let mut words = line.split_whitespace().filter(|w| w.chars().count() > 1).peekable();
    if line.chars().any(|c| c.is_ascii_digit() || "!?:.,%+/()".contains(c)) {
        return None;
    }
    while words.next_if(|w| ["SHINY", "VERY"].contains(w)).is_some() {}
    let first = words.next()?;
    let colour = RARITIES.iter().find(|r| r.0 == first)?.1;
    words.all(|w| !w.chars().any(char::is_lowercase)).then_some(colour)
}
/// The colour of an item's rarity, which its description ends with; menus may add lines after it.
pub fn rarity(patch: &Compound) -> Option<u32> {
    if let Some(Tag::List(lore)) = entry(patch, "minecraft:lore") {
        let lines: Vec<&Tag> = lore.iter().collect();
        let found = lines.into_iter().rev().find_map(|line| {
            let mut out = String::new();
            read(line, &mut out);
            rarity_line(&out)
        });
        if found.is_some() {
            return found;
        }
    }
    // The menu of the pets leaves it out.
    let Tag::Compound(data) = entry(patch, "minecraft:custom_data")? else { return None };
    let pet = text(data, "petInfo")?;
    let tier = field(&pet, "tier")?;
    RARITIES.iter().find(|r| r.0 == tier).map(|r| r.1)
}

/// Whether this very stack is what is asked: its own name and lore, as the player sees them.
pub fn wanted(host: &dyn ClientHost, table: &Data, stack: &ItemStack, asked: &[String], in_lore: bool) -> bool {
    let known = identify(host, table, stack).map(|i| table.item(i));
    let name = match (stack.display_name_plain(host), known) {
        (Some(name), _) => plain(&name).trim().to_lowercase(),
        (None, Some(item)) => item.plain_name().to_owned(),
        (None, None) => stack.item().id(host).to_string().trim_start_matches("minecraft:").replace('_', " "),
    };
    let lore = stack.components().map(|c| lore(c.as_nbt())).unwrap_or_default();
    // Not the game's own item: a menu's glass panes would answer to "glass".
    let id = known.map_or("", |item| item.low_id());
    let own = [initials(&name)];
    let short = known.map_or(&own[..], |item| item.short());
    Words { name: &name, lore: &lore, id, short }.closest(asked, in_lore).is_some()
}