// Note whether the anvil combine about to take its result is rename-only, for
// risk_free_anvil_renaming: no right input and the output's custom name differs
// from the left item's. This is the integrated/LAN server take path (the
// singleplayer window's own take and a LAN guest's both go through it), where
// the game's own `only_renaming` is false when the rename also changes the
// formatting. A portable station (mod-opened, no block) never calls
// `anvil_used`, so it must not leave a stale `true` note behind for a later
// take: leave the flag false there (and `wear_reset_on_server_stop` clears it
// when the world stops as well).
fn lan_anvil_note(
    game: &Game<'_>,
    conn: u32,
    gs: &mut GuestStation,
    craft: Option<&AnvilCraft>,
) {
    let only = gs.kind == StationKind::Anvil
        && !game.is_portable_station(conn, gs.window)
        && craft.is_some_and(|craft| {
            let right_empty = craft.right.as_ref().is_none_or(|right| right.count == 0);
            let left_name = craft.left.as_ref().and_then(|left| left.custom_name());
            let no_change_rename = craft
                .left
                .as_ref()
                .is_some_and(|left| *left == craft.output);
            right_empty && (left_name != craft.output.custom_name() || no_change_rename)
        });
    crate::game::native_configs::ws_config::note_rename_only(only);
}
