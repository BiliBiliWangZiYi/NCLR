fn wrap_render(value: [f32; 2], game: &Game<'_>) -> [f32; 2] {
    mod_chatanimation::mixin::chat_component_mixin::wrap_render(value, game.ui.chat.options.line_height())
}
