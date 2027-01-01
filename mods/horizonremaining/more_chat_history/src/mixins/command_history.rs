// SPDX-License-Identifier: LGPL-3.0-or-later
// Copyright (c) Ludovic Marie, the Horizon Team and its contributors, for the function body copied from Horizon
// (crates/horizon-client-render/src/chat.rs). Changes (c) 2026 Mateusz Korniak. See LICENSE-LGPL-3.0.txt.
// Chat::add_recent as in Horizon 11cd443, except that the saved command history
// (command_history.txt) keeps 1000 commands instead of 50.
fn more_chat_history_recent(chat: &mut Chat, message: &str) -> ::core::ops::ControlFlow<()> {
    const COMMANDS: usize = 1000;
    if chat.recent.back().map(String::as_str) != Some(message) {
        if chat.recent.len() >= chat.history_capacity() {
            chat.recent.pop_front();
        }
        chat.recent.push_back(message.to_owned());
    }
    if message.starts_with('/') && chat.commands.last().map(String::as_str) != Some(message) {
        if chat.commands.len() >= COMMANDS {
            chat.commands.remove(0);
        }
        chat.commands.push(message.to_owned());
        if let Some(file) = &chat.history_file {
            let mut text = chat.commands.join("\n");
            text.push('\n');
            if let Err(e) = std::fs::write(file, text) {
                log::error!(
                    "Failed to write {COMMAND_HISTORY_FILE}, command history will be missing: {e}"
                );
            }
        }
    }
    ::core::ops::ControlFlow::Break(())
}
