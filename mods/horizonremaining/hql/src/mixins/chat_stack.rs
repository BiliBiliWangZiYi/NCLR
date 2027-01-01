// A message the chat already has takes the place of the one before, with the game's own count of how
// many times it came. Neither one signed (a server may delete it) nor another mod's own line.
fn hql_chat_stack(chat: &mut Chat, message: &mut Message, focused: bool) {
    const AGE: u64 = 20 * 60 * 10;
    if message.signature.is_some() || message.key.is_some() || chat.next_key.is_some() || !chat.abilities.shows(message.source) {
        return;
    }
    if !::hql::chat_stacks(&message.content.plain()) {
        return;
    }
    let same = |old: &Message| {
        old.signature.is_none()
            && old.key.is_none()
            && old.source == message.source
            && old.tag == message.tag
            && message.added.saturating_sub(old.added) < AGE
            && old.content == message.content
    };
    let Some(n) = chat.messages.iter().position(same) else {
        return;
    };
    let newer: usize = chat.messages.iter().take(n).map(|m| m.wrapped).sum();
    let Some(old) = chat.messages.remove(n) else {
        return;
    };
    let from = newer.min(chat.lines.len());
    let to = (newer + old.wrapped).min(chat.lines.len());
    chat.lines.drain(from..to);
    // Who reads further up keeps their view.
    if chat.scroll > from {
        let gone = (to - from).min(chat.scroll - from);
        chat.scroll_by(-(gone as i32), focused);
    }
    message.repeats = old.repeats + 1;
}
