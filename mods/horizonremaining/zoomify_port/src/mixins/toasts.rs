fn toasts(value: bool, game: &Game<'_>) -> bool {
    // Java cancels the HUD only, so toasts keep drawing: `hidden` was set by `show_hud` above.
    value && !(mod_zoomify_port::hooks::hud_hidden() && !game.ui.hide_gui)
}
