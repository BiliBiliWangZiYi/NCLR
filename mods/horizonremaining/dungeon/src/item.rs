//! What a stack of items says of itself.

use mod_api::{ClientHost, Compound, ItemStack, LevelRef, Tag};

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
/// SkyBlock's own data on a stack: its id is there.
pub fn tag(stack: &ItemStack) -> Option<&Compound> {
    match entry(stack.components()?.as_nbt(), "minecraft:custom_data")? {
        Tag::Compound(data) => Some(data),
        _ => None,
    }
}
/// The SkyBlock id of a stack, empty when it has none.
pub fn id(stack: &ItemStack) -> String {
    tag(stack).and_then(|t| text(t, "id")).unwrap_or_default()
}
/// The game's own id of it, without `minecraft:`.
pub fn plain_id(host: &dyn ClientHost, stack: &ItemStack) -> String {
    stack.item().id(host).to_string().trim_start_matches("minecraft:").to_owned()
}
/// Its name and description, with `§` codes.
pub fn lines(host: &dyn ClientHost, stack: &ItemStack) -> Vec<String> {
    let plain = stack.display_name_plain(host).unwrap_or_default();
    described(stack.components().map(|c| c.as_nbt()), plain)
}
pub fn name(host: &dyn ClientHost, stack: &ItemStack) -> String {
    lines(host, stack).swap_remove(0)
}
/// What it is called in English, whatever the language of the game: its own name, or that of the item.
/// The API's `display_name` says nothing of an item without a name of its own.
pub fn english(host: &dyn ClientHost, stack: &ItemStack) -> String {
    let own = crate::text::plain(&name(host, stack));
    if !own.trim().is_empty() {
        return own;
    }
    if host.translate("language.code").is_none_or(|code| code.starts_with("en")) {
        let shown = host.hover_name(stack);
        if !shown.is_empty() {
            return shown;
        }
    }
    by_id(&plain_id(host, stack))
}
/// The English name of an item by its id, near enough for how it starts.
pub fn by_id(id: &str) -> String {
    match id {
        "experience_bottle" => "bottle o' enchanting".into(),
        "writable_book" => "book and quill".into(),
        _ => id.replace('_', " "),
    }
}
/// Whether it shines as an enchanted one.
pub fn shines(stack: &ItemStack) -> bool {
    let Some(data) = stack.components().map(|c| c.as_nbt()) else { return false };
    match entry(data, "minecraft:enchantment_glint_override").and_then(whole) {
        Some(n) => n != 0,
        None => matches!(entry(data, "minecraft:enchantments"), Some(Tag::Compound(all)) if all.iter().next().is_some()),
    }
}
/// The number of the map it shows.
pub fn map(stack: &ItemStack) -> Option<i32> {
    whole(entry(stack.components()?.as_nbt(), "minecraft:map_id")?).map(|n| n as i32)
}
/// Whose head this is.
fn owner(profile: &Tag) -> Option<u128> {
    let Tag::Compound(profile) = profile else { return None };
    let Tag::IntArray(id) = entry(profile, "id")? else { return None };
    (id.len() == 4).then(|| id.iter().fold(0, |all, n| all << 32 | u128::from(*n as u32)))
}
pub fn owner_at(host: &dyn ClientHost, level: LevelRef, at: [i32; 3]) -> Option<u128> {
    owner(entry(&host.block_entity(level, at)?.data(host)?, "profile")?)
}/// The stack an SNBT text says; tests have no game to ask.
pub fn made(host: &dyn ClientHost, snbt: &str) -> Option<ItemStack> {
    if cfg!(test) { None } else { host.item_from_snbt(snbt) }
}
/// A head that looks as its texture on Mojang's servers.
pub fn head(host: &dyn ClientHost, texture: &str) -> Option<ItemStack> {
    let said = format!("{{\"textures\":{{\"SKIN\":{{\"url\":\"http://textures.minecraft.net/texture/{texture}\"}}}}}}");
    made(host, &format!("{{id:\"minecraft:player_head\",count:1,components:{{\"minecraft:profile\":{{properties:[{{name:\"textures\",value:\"{}\"}}]}}}}}}", crate::text::base64(said.as_bytes())))
}
/// Every item of the game, without `minecraft:`.
pub fn all(host: &dyn ClientHost) -> Vec<String> {
    if cfg!(test) { Vec::new() } else { host.item_ids().iter().map(|id| id.to_string().trim_start_matches("minecraft:").to_owned()).collect() }
}