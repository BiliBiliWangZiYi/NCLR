// The game lists native mods without an icon (`ModInfo::of(m, None)` in
// `list_native_mods`). This mod's row gets its icon here, right after that
// list is built, so the Mods screen shows it like any content mod's.
//
// Read the `icon.png` of this mod's own package folder, not a copy under
// `horizon-mods/.horizon-mod-data/<id>/`: that folder is the mod's settings
// store, which the game snapshots as text, so a PNG there fails the snapshot
// ("invalid UTF-8") and is left out. The package folder is the one the
// launcher installs (`<home>/horizon-native-mods/<id>/`) and builds beside the
// executable, and the PNG in it is the manifest's own icon, so a player can
// replace it there.
fn bm_native_icon(value: (), game: &mut crate::game::Game<'_>) {
    let _ = value;
    let Some(info) = game.settings.mods.info.get_mut("bodymotion") else {
        return;
    };
    let name = std::path::Path::new("horizon-native-mods")
        .join("bodymotion")
        .join("icon.png");
    let in_home = crate::logging::game_home().join(&name);
    let beside_exe = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join(&name)));
    let found = [Some(in_home), beside_exe]
        .into_iter()
        .flatten()
        .find_map(|path| std::fs::read(path).ok());
    if let Some(bytes) = found {
        info.icon = Some(std::sync::Arc::from(bytes));
    }
}
