//! What this mod keeps on an item, in its `minecraft:custom_data`.

use mod_api::{Compound, Tag};

const DATA: &str = "minecraft:custom_data";

pub fn get<'a>(components: &'a Compound, key: &str) -> Option<&'a Tag> {
    match components.get(&DATA.into())? {
        Tag::Compound(data) => data.get(&key.into()),
        _ => None,
    }
}

/// Keep `value`, or nothing under `key` any more. What others keep on the item stays.
pub fn set(components: &mut Compound, key: &str, value: Option<Tag>) {
    let mut data = match components.remove(&DATA.into()) {
        Some(Tag::Compound(data)) => data,
        _ => Compound::new(),
    };
    match value {
        Some(value) => drop(data.insert(key.into(), value)),
        None => drop(data.remove(&key.into())),
    }
    if !data.is_empty() {
        components.insert(DATA.into(), Tag::Compound(data));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_s_kept_comes_back_and_goes() {
        let mut item = Compound::new();
        set(&mut item, "a", Some(Tag::Int(1)));
        set(&mut item, "b", Some(Tag::Int(2)));
        assert_eq!(get(&item, "a"), Some(&Tag::Int(1)));
        set(&mut item, "a", None);
        assert_eq!((get(&item, "a"), get(&item, "b")), (None, Some(&Tag::Int(2))));
        set(&mut item, "b", None);
        assert!(item.is_empty(), "an item with nothing kept stacks with a new one");
    }
}
