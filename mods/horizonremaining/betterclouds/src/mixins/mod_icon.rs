fn mod_icon(original: (), game: &mut Game<'_>) {
    if let Some(info) = game.settings.mods.info.get_mut("betterclouds")
        && info.icon.is_none()
    {
        info.icon = Some(::std::sync::Arc::from(::mod_betterclouds::ICON_PNG));
    }
    original
}
