//! `Minecraft.getInstance()` for the code below a hook: the host is set for the
//! length of one hook call on this thread.
use mod_api::*;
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

thread_local! {
    static SERVER: Cell<Option<*const (dyn ServerHost + 'static)>> = const { Cell::new(None) };
}

/// Runs `f` with `host` as the one that knows the server's language.
pub fn server_scope<R>(host: &dyn ServerHost, f: impl FnOnce() -> R) -> R {
    struct Back(Option<*const (dyn ServerHost + 'static)>);
    impl Drop for Back {
        fn drop(&mut self) {
            SERVER.set(self.0);
        }
    }
    let ptr: *const (dyn ServerHost + '_) = host;
    // SAFETY: as in `scope`.
    let ptr: *const (dyn ServerHost + 'static) = unsafe { std::mem::transmute(ptr) };
    let _back = Back(SERVER.replace(Some(ptr)));
    f()
}

/// `Component.getString`.
pub fn string(text: &Text) -> String {
    // SAFETY: the pointer is set only while the borrow in `server_scope` is alive, on this thread.
    let server = SERVER.get().and_then(|p| unsafe { &*p }.text_string(text).ok());
    server.or_else(|| host(|h| h.text_string(text).ok()).flatten()).unwrap_or_else(|| text.plain())
}
