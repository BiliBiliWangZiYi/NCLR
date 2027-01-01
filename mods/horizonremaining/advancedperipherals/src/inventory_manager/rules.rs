//! Slots and filters, without the game.

use mainframe::computers::addon::Value;

use crate::shared::nbt;

/// The page's number of a player's slot, as the game's: 36 is the off hand and 100 to 103 the boots to the helmet.
pub fn slot(n: i32) -> Option<u32> {
    match n {
        0..=35 => Some(n as u32),
        36 => Some(40),
        100..=103 => Some(n as u32 - 64),
        _ => None,
    }
}

/// The game's number of a slot, as the page's.
pub fn number(slot: u32) -> u32 {
    match slot {
        36..=39 => slot + 64,
        40 => 36,
        _ => slot,
    }
}

/// Which items to move, how many, and from and to which slots.
#[derive(Debug, PartialEq)]
pub struct Filter {
    name: Option<String>,
    components: Option<Value>,
    pub count: u32,
    pub from: Option<i32>,
    pub to: Option<i32>,
}

impl Filter {
    pub fn read(table: Option<&Value>) -> Result<Self, String> {
        let field = |key: &str| table.and_then(|t| t.field(key)).filter(|v| !matches!(v, Value::Nil));
        let whole = |key: &str| field(key).map(|v| v.as_number().map(|n| n as i32).ok_or_else(|| format!("{key} must be a number"))).transpose();
        if field("fingerprint").is_some() {
            return Err("Fingerprints aren't supported".into());
        }
        let name = field("name").map(|v| v.as_str().map(str::to_string).ok_or("name must be a string")).transpose()?;
        let count = whole("count")?.unwrap_or(64);
        Ok(Self { name, components: field("components").cloned(), count: u32::try_from(count).unwrap_or(0), from: whole("fromSlot")?, to: whole("toSlot")? })
    }

    /// Whether it's an item it asks for, `tags` without `#`.
    pub fn takes(&self, id: &str, tags: impl FnOnce() -> Vec<String>, components: impl FnOnce() -> Value) -> bool {
        let named = match self.name.as_deref() {
            None => true,
            Some(name) => name.strip_prefix('#').map_or_else(|| name == id, |tag| tags().iter().any(|t| t == tag)),
        };
        named && self.components.as_ref().is_none_or(|want| nbt::has(&components(), want))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::table;

    #[test]
    fn slots_go_both_ways() {
        assert_eq!([slot(0), slot(35), slot(36), slot(100), slot(103)], [Some(0), Some(35), Some(40), Some(36), Some(39)]);
        assert_eq!([slot(-1), slot(37), slot(104)], [None; 3]);
        for n in (0..=36).chain(100..=103) {
            assert_eq!(number(slot(n).unwrap()), n as u32);
        }
    }

    #[test]
    fn a_filter_by_name_tag_and_components() {
        let filter = |fields: Vec<(&'static str, Value)>| Filter::read(Some(&table(fields))).unwrap();
        let takes = |f: &Filter| f.takes("minecraft:oak_log", || vec!["minecraft:logs".into()], || table([("minecraft:damage", 3.into())]));
        assert!(takes(&Filter::read(None).unwrap()), "any");
        assert!(takes(&filter(vec![("name", "minecraft:oak_log".into())])));
        assert!(!takes(&filter(vec![("name", "minecraft:stone".into())])));
        assert!(takes(&filter(vec![("name", "#minecraft:logs".into())])));
        assert!(!takes(&filter(vec![("name", "#minecraft:wool".into())])));
        assert!(takes(&filter(vec![("components", table([("minecraft:damage", 3.into())]))])));
        assert!(!takes(&filter(vec![("components", table([("minecraft:damage", 4.into())]))])));
    }

    #[test]
    fn a_filter_s_numbers() {
        let filter = Filter::read(Some(&table([("count", 5.into()), ("fromSlot", 1.into()), ("toSlot", 3.into())]))).unwrap();
        assert_eq!((filter.count, filter.from, filter.to), (5, Some(1), Some(3)));
        assert_eq!(Filter::read(None).unwrap().count, 64);
        assert_eq!(Filter::read(Some(&table([("count", (-5).into())]))).unwrap().count, 0);
        assert!(Filter::read(Some(&table([("count", "many".into())]))).is_err());
        assert!(Filter::read(Some(&table([("fingerprint", "A".into())]))).is_err());
    }
}
