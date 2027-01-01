//! `Minecraft.getInstance()` for the code below a hook: the host is set for the
//! length of one hook call on this thread.
use mod_api::{ClientHost, Text};
use std::cell::Cell;

thread_local! {
    static HOST: Cell<Option<*const (dyn ClientHost + 'static)>> = const { Cell::new(None) };
}

struct Restore(Option<*const (dyn ClientHost + 'static)>);

impl Drop for Restore {
    fn drop(&mut self) {
        HOST.set(self.0);
    }
}

/// Runs `f` with `host` as the current one.
pub fn scope<R>(host: &dyn ClientHost, f: impl FnOnce() -> R) -> R {
    let ptr: *const (dyn ClientHost + '_) = host;
    // SAFETY: only the lifetime changes; `Restore` takes the pointer back before `host` ends.
    let ptr: *const (dyn ClientHost + 'static) = unsafe { std::mem::transmute(ptr) };
    let _restore = Restore(HOST.replace(Some(ptr)));
    f()
}

/// The current host; `None` outside a hook.
pub fn host<R>(f: impl FnOnce(&dyn ClientHost) -> R) -> Option<R> {
    // SAFETY: the pointer is set only while the borrow in `scope` is alive, on this thread.
    HOST.get().map(|p| f(unsafe { &*p }))
}

/// `Font.lineHeight`.
pub const LINE_HEIGHT: i32 = 9;

/// `Font.width`.
pub fn text_width(text: &Text) -> i32 {
    host(|h| h.text_width(text).unwrap_or(0)).unwrap_or(0)
}

/// `Component.getString`.
pub fn string(text: &Text) -> String {
    host(|h| h.text_string(text).ok()).flatten().unwrap_or_else(|| text.plain())
}
