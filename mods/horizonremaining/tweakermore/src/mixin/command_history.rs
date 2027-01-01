// commandHistoryLimit: `Chat.add_recent` with the limit set for the 50 commands the game keeps.
fn tm_command_history(chat: &mut Chat, message: &str) -> ::core::ops::ControlFlow<()> {
    let Some(limit) = mod_tweakermore::flags::modified("commandHistoryLimit") else {
        return ::core::ops::ControlFlow::Continue(());
    };
    if chat.recent.back().map(String::as_str) != Some(message) {
        if chat.recent.len() >= chat.history_capacity() {
            chat.recent.pop_front();
        }
        chat.recent.push_back(message.to_owned());
    }
    if message.starts_with('/') && chat.commands.last().map(String::as_str) != Some(message) {
        if chat.commands.len() >= limit as usize && !chat.commands.is_empty() {
            chat.commands.remove(0);
        }
        chat.commands.push(message.to_owned());
        if let Some(file) = &chat.history_file {
            let mut text = chat.commands.join("\n");
            text.push('\n');
            let _ = std::fs::write(file, text);
        }
    }
    ::core::ops::ControlFlow::Break(())
}
