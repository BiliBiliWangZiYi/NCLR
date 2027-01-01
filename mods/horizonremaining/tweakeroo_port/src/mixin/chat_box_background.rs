// `MixinChatScreen`: the input box background (`chatBackgroundColor`).
fn tw_chat_box_background(value: i32) -> i32 {
    use mod_tweakeroo_port::{flags, options::tw};
    if flags::tweak(tw::CHAT_BACKGROUND_COLOR) { flags::color("chatBackgroundColor") as i32 } else { value }
}
