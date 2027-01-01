// What Chest Tracker asks the game's own code for, and the sidebar its Skyblock support reads.

use super::*;

/// How many bytes one `ItemStack.STREAM_CODEC` value takes.
fn stack_length(bytes: &[u8]) -> Option<usize> {
    use horizon_protocol::buf::{Codec, Reader};
    let mut r = Reader::new(bytes);
    horizon_protocol::item::Slot::read(&mut r).ok()?;
    Some(bytes.len() - r.remaining())
}

/// `Block.BLOCK_STATE_REGISTRY.getId` of every block's default state.
fn block_states(game: &Game<'_>) -> std::collections::HashMap<String, u32> {
    let registry = &game.pack.assets.registry;
    let states = (0..=u32::MAX).map_while(|i| registry.state(horizon_world::registry::BlockStateId(i)));
    let names: std::collections::BTreeSet<String> = states.map(|s| s.name.to_string()).collect();
    names.into_iter().filter_map(|n| Some((n.clone(), u32::from(game.block_state_id(&n)?.0)))).collect()
}

/// One line of the mod for the game's log.
fn write_log(level: u8, line: &str) {
    match level {
        1 => log::error!("{line}"),
        2 => log::warn!("{line}"),
        _ => log::info!("{line}"),
    }
}

/// What the mod's hooks cannot see of the game: if the HUD is hidden, if typed keys go to a text
/// field, and the recipe book's items in the slot under the mouse.
fn publish(game: &mut Game<'_>) {
    let typing = game.with_focused_text_edit(|_, field| field.is_some());
    let ghosts = crate::game::recipe_book::chesttracker_ghosts::hovered(game);
    mod_chesttracker::set_game_view(game.ui.hide_gui, typing, ghosts);
}

pub(in crate::game) fn tick(game: &mut Game<'_>) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        mod_chesttracker::connect_log(write_log);
        let block_states = block_states(game);
        mod_chesttracker::connect(mod_chesttracker::Bridge { stack_length, block_states });
    });
    publish(game);
    let Some(over) = mod_chesttracker::take_open_over() else { return };
    // `openInGame` over the player's own inventory, which Horizon's `mod_screen_open` refuses.
    let creative = over == mod_chesttracker::Over::Creative;
    let screen = if creative { Screen::Creative } else { Screen::Inventory };
    if game.screen != screen {
        return;
    }
    game.native_mod_screen = Some(mod_chesttracker::MOD.to_owned());
    game.native_replaced_screen = None;
    game.set_screen(Screen::Mod);
    if game.screen != Screen::Mod {
        game.native_mod_screen = None;
    }
}
