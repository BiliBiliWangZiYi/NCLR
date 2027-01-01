fn line_init(value: usize, chat: &mut Chat) -> usize {
    use mod_chatanimation::mixin::gui_message_line_mixin as mixin;
    // The lines this call made are the newest `value`, at the front.
    for line in chat.lines.iter().take(value).rev() {
        mixin::after_init(line.content.plain());
    }
    value
}
