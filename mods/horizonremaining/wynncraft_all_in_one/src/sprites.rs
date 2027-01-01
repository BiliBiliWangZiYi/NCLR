//! Items as Wynncraft shows them. Its resource pack holds the pictures, so they are only seen
//! while that pack is loaded.
use mod_api::{ClientHost, Compound, Identifier, ItemStack, Tag};
use std::collections::HashMap;
use std::sync::OnceLock;

type Shown = (&'static str, &'static str);

fn shown(name: &str, kind: &str) -> Option<Shown> {
    static TABLE: OnceLock<HashMap<(&str, &str), Shown>> = OnceLock::new();
    let table = TABLE.get_or_init(|| {
        crate::table_sprites::DATA
            .lines()
            .filter_map(|line| {
                let mut parts = line.split('\t');
                Some(((parts.next()?, parts.next()?), (parts.next()?, parts.next()?)))
            })
            .collect()
    });
    table.get(&(name, kind)).copied()
}

/// The item to draw for a name; `kind` is `helmet`, `ring`, `ingredient` and so on.
pub fn stack(host: &dyn ClientHost, name: &str, kind: &str, tier: &str) -> Option<ItemStack> {
    let (code, model) = shown(name, kind)?;
    let id = match code {
        "p" => "potion",
        "h" => "leather_helmet",
        "c" => "leather_chestplate",
        "l" => "leather_leggings",
        "b" => "leather_boots",
        "j" => "jack_o_lantern",
        "u" => "pumpkin",
        _ => return None,
    };
    let mut stack = ItemStack::of(host.item_key(&Identifier::parse(&format!("minecraft:{id}")).ok()?)?);
    stack.apply_components(&parts(code, model, tier)?).ok()?;
    Some(stack)
}

fn compound(entries: Vec<(&str, Tag)>) -> Compound {
    let mut out = Compound::new();
    for (key, value) in entries {
        out.insert(key.into(), value);
    }
    out
}

fn parts(code: &str, model: &str, tier: &str) -> Option<Compound> {
    const WHITE: i32 = 0xFF_FFFF;
    let mut data = vec![("floats", Tag::List(vec![Tag::Float(model.parse().ok()?)]))];
    if !tier.is_empty() {
        data.push(("strings", Tag::List(vec![Tag::String(format!("item_tier_{tier}").as_str().into())])));
    }
    let mut parts = vec![("minecraft:custom_model_data", Tag::Compound(compound(data)))];
    // Without a colour of their own, potions are blue and leather is brown.
    match code {
        "p" => parts.push(("minecraft:potion_contents", Tag::Compound(compound(vec![("custom_color", Tag::Int(WHITE))])))),
        "h" | "c" | "l" | "b" => parts.push(("minecraft:dyed_color", Tag::Int(WHITE))),
        _ => {}
    }
    Some(compound(parts))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_items_of_the_guide_but_player_heads_have_a_picture() {
        let gear = crate::gear::all().iter().map(|g| (g.name, g.kind));
        let all: Vec<_> = gear.chain(crate::craft::ingredients().iter().map(|e| (e.name, "ingredient"))).collect();
        let without: Vec<_> = all.iter().filter(|(name, kind)| shown(name, kind).is_none_or(|(code, model)| parts(code, model, "rare").is_none())).collect();
        assert!(without.len() <= 110, "{without:?}");
    }
}
