// chatMessageLimit.
fn tm_chat_limit(chat: &mut Chat) {
    use mod_tweakermore::{flags, stash};
    if let Some(limit) = flags::modified("chatMessageLimit") {
        let limit = Some(limit as usize);
        if chat.history_capacity != limit {
            if stash::peek::<Option<usize>>("chat_limit").is_none() {
                stash::put("chat_limit", chat.history_capacity);
            }
            chat.history_capacity = limit;
        }
    } else if let Some(original) = stash::take::<Option<usize>>("chat_limit") {
        chat.history_capacity = original;
    }
}
