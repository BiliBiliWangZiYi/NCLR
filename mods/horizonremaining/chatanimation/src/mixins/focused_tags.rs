fn focused_tags(value: (Option<Text>, Vec<horizon_client::hud_layout::GuiDraw>)) -> (Option<Text>, Vec<horizon_client::hud_layout::GuiDraw>) {
    // injectIndicator: a line with no tag has no tooltip and no icon either.
    if mod_chatanimation::mixin::gui_message_line_mixin::inject_indicator() {
        return (None, Vec::new());
    }
    value
}
