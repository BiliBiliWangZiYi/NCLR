// `MixinChatScreen.<init>`: the kept text comes back.
fn tw_chat_open(game: &mut Game<'_>, initial: &str, is_draft: bool, direct: bool) -> ::core::ops::ControlFlow<()> {
    match mod_tweakeroo_port::flags::kept_chat_text() {
        Some(last) if last != initial => {
            game.begin_chat_screen_inner(&last, is_draft, direct);
            ::core::ops::ControlFlow::Break(())
        }
        _ => ::core::ops::ControlFlow::Continue(()),
    }
}
