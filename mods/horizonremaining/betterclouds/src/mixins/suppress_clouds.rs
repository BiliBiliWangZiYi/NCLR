fn suppress_clouds(game: &mut Game<'_>, title: bool) {
    if title {
        ::mod_betterclouds::bridge::on_title_screen();
        return;
    }
    let takes_over = ::mod_betterclouds::bridge::can_take_over_dimension(game.dimension())
        && game.settings.clouds != "false"
        && game.renderer.as_ref().is_some_and(|renderer| renderer.shader_pack_kind().is_none());
    if takes_over {
        let original = ::core::mem::replace(&mut game.settings.clouds, ::std::string::String::from("false"));
        ::mod_betterclouds::bridge::begin_takeover(original);
    } else {
        ::mod_betterclouds::bridge::mark_inactive();
    }
}
