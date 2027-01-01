//! `MessageHolder`.
use std::collections::HashSet;
use std::sync::Mutex;

use crate::opt::{Get, o};

#[derive(Default)]
struct Seen {
    unique: HashSet<String>,
    errors: HashSet<String>,
    order: String,
    /// Lines for the chat and the one over the hotbar, for the end of the tick.
    chat: Vec<String>,
    bar: Option<String>,
}
static SEEN: std::sync::LazyLock<Mutex<Seen>> = std::sync::LazyLock::new(Default::default);
fn seen() -> std::sync::MutexGuard<'static, Seen> {
    SEEN.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn send(s: &str) {
    seen().chat.push(s.into());
}
/// `sendClientMessage(.., true)`.
pub fn bar(s: &str) {
    seen().bar = Some(s.into());
}
pub fn debug(s: impl FnOnce() -> String) {
    if o::DEBUG_EXTRA_MESSAGE.on() {
        send(&s());
    }
}
pub fn order(s: impl FnOnce() -> String) {
    if o::DEBUG_ORDER_PLACEMENTS.on() {
        let s = s();
        let mut m = seen();
        if m.order != s {
            m.order = s.clone();
            m.chat.push(s);
        }
    }
}
/// `sendMessageUncheckedUnique`.
pub fn unchecked(s: &str) {
    let mut m = seen();
    if m.errors.insert(s.into()) {
        m.chat.push(s.into());
    }
}
/// `sendUniqueMessage`.
pub fn unique(s: impl FnOnce() -> String) {
    if !o::DEBUG_MESSAGE.on() {
        return seen().unique.clear();
    }
    let s = s();
    let mut m = seen();
    if m.unique.insert(s.clone()) {
        m.chat.push(s);
    }
}
/// `sendUniqueDebugMessage`.
pub fn unique_debug(s: impl FnOnce() -> String) {
    if o::DEBUG_EXTRA_MESSAGE.on() {
        let s = s();
        let mut m = seen();
        if m.unique.insert(s.clone()) {
            m.chat.push(s);
        }
    }
}
/// `sendUniqueMessageActionBar`.
pub fn unique_bar(s: &str) {
    if o::DEBUG_MESSAGE.on() {
        let mut m = seen();
        if m.unique.insert(s.into()) {
            m.bar = Some(s.into());
        }
    }
}
pub fn flush(n: &mut dyn litematica::native_api::Native) {
    let (chat, bar) = {
        let mut m = seen();
        (std::mem::take(&mut m.chat), m.bar.take())
    };
    for c in chat {
        n.chat_line(&c);
    }
    if let Some(b) = bar {
        let _ = n.host_mut().show_action_bar(mod_api::Text::literal(b));
    }
}
