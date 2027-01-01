//! `ItemBERProvider`: the block entity's own look put on its item.
use crate::accessor::{BlockAcc, field};
use mod_api::*;

/// `applyComponents(blockEntity.collectComponents())` for heads and decorated pots.
pub fn apply(host: &dyn Host, stack: &mut ItemStack, b: &BlockAcc, nbt: Compound) {
    let keys: &[(&str, &str)] = if b.is_be("skull") {
        &[
            ("profile", "minecraft:profile"),
            ("note_block_sound", "minecraft:note_block_sound"),
            ("custom_name", "minecraft:custom_name"),
        ]
    } else {
        &[("sherds", "minecraft:pot_decorations")]
    };
    let found = keys.iter().filter_map(|(k, c)| Some(((*c).into(), field(&nbt, k)?.clone())));
    let patch: Compound = found.collect();
    if let Some(mut whole) = stack.to_nbt(host).filter(|_| !patch.is_empty()) {
        let mut all = match field(&whole, "components") {
            Some(Tag::Compound(c)) => c.clone(),
            _ => Compound::new(),
        };
        all.extend(patch);
        whole.insert("components".into(), Tag::Compound(all));
        if let Some(s) = ItemStack::from_nbt(host, &whole) {
            *stack = s;
        }
    }
}
