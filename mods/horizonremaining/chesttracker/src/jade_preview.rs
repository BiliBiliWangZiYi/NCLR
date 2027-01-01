//! `compat.mods.jade`: what is remembered of the block under the crosshair, in Jade's box.
use crate::{memory, providers, storage};
use jade::{Block, BlockPlugin, Tip};
use mod_api::*;

/// `ChestTrackerJadePlugin` and `JadeClientContentsPreview`.
static PLUGIN: BlockPlugin = BlockPlugin {
    uid: "chesttracker:memory_preview",
    class: "red.jackf.chesttracker.impl.compat.mods.jade.ChestTrackerJadePlugin",
    provider: "red.jackf.chesttracker.impl.compat.mods.jade.JadeClientContentsPreview",
    run: append,
};

pub fn register(h: &dyn ClientHost) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| jade::register_block(h, &PLUGIN));
}

/// `possiblyAddItems`.
fn add_items(tip: &mut Tip<'_>, block: &Block<'_>, items: Vec<ItemStack>) {
    const STORAGE: &str = "minecraft:item_storage";
    const FURNACE: &str = "minecraft:furnace";
    let sent = |old: &str, new: &str| block.has_data(old) || block.has_data(new);
    if block.on(STORAGE) && sent("JadeItemStorage", STORAGE) {
        return;
    }
    if block.on(FURNACE) && block.is_furnace() && sent("furnace", FURNACE) {
        return;
    }
    let mut stacks = memory::flatten(items);
    stacks.sort_by_key(|s| std::cmp::Reverse(s.count()));
    let max = block.int(if block.details() {
        "minecraft:item_storage.detailed_amount"
    } else {
        "minecraft:item_storage.normal_amount"
    });
    let per_line = block.int("minecraft:item_storage.items_per_line");
    stacks.truncate(usize::try_from(max).unwrap_or(0));
    for line in stacks.chunks(usize::try_from(per_line).unwrap_or(0).max(1)) {
        tip.add_items(line.to_vec());
        tip.set_line_margin_down(-1, -1);
    }
}

/// `appendTooltip`.
fn append(block: &Block<'_>, tip: &mut Tip<'_>) {
    let h = block.host();
    let found: Option<(Vec<ItemStack>, _)> = crate::cx::scope(h, || {
        let pos = block.pos()?;
        let state = h.client_session().client_level()?.block_state(h, pos.into())?;
        let at = providers::location(h, providers::BlockSource { pos: pos.into(), state })?;
        storage::with_bank(|b| {
            let key = b.keys.get(&at.key)?;
            let memory = key.get(at.pos)?;
            let name = key.render_name(h, &b.metadata, key.root(at.pos), memory);
            Some((memory.items().cloned().collect(), name))
        })?
    });
    let Some((items, name)) = found else { return };
    add_items(tip, block, items);
    if let Some(name) = name {
        tip.replace_title("jade:object_name", name);
    }
}
