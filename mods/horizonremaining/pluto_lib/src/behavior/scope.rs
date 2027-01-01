//! The current host, held for the duration of a receiver call.
//!
//! The pure surface's callbacks run inside bridge receivers and read
//! the world through the pure ops scopes (`player_api::with_ops` and
//! friends), which the receiver installs around the dispatch. Some
//! pure entry points installed once (the recipe and block-fact
//! lookups) are plain function pointers with no context parameter;
//! they reach the host through this thread-local instead — the same
//! shape the production crate's `scoped` / `HostHandle` pair used.
//!
//! The host is stored as the two words of its fat pointer: a raw
//! `*const dyn Host` cannot be coerced to a `'static` object
//! lifetime from a receiver's shorter borrow, so the words cross
//! instead and the pointer is rebuilt at each read. This is sound
//! for exactly the dynamic extent the words are installed for: a
//! receiver installs its host, runs the dispatch synchronously on
//! the same thread, and restores the previous words before
//! returning, so no read can observe a pointer whose borrow ended.

use std::cell::Cell;

type Words = [usize; 2];

thread_local! {
    static SERVER: Cell<Option<Words>> = const { Cell::new(None) };
    static CLIENT: Cell<Option<Words>> = const { Cell::new(None) };
}

fn words_of<T: ?Sized>(ptr: *const T) -> Words {
    // SAFETY: a fat pointer is exactly two words (data, vtable).
    unsafe { std::mem::transmute_copy(&ptr) }
}

fn ptr_of<T: ?Sized>(words: Words) -> *const T {
    // SAFETY: the exact inverse of words_of, applied to words a
    // matching with_*_host call produced.
    unsafe { std::mem::transmute_copy(&words) }
}

/// Runs `f` with `host` as the current server host, restoring the
/// previous one afterwards (receivers nest: a pure callback can
/// cause another receiver to fire on the same thread).
pub fn with_server_host<R>(host: &dyn mod_api::ServerHost, f: impl FnOnce() -> R) -> R {
    let previous = SERVER.with(|cell| cell.replace(Some(words_of(host as *const dyn mod_api::ServerHost))));
    let result = f();
    SERVER.with(|cell| cell.set(previous));
    result
}

/// Runs `f` with `host` as the current client host; see
/// [`with_server_host`] for the lifetime argument.
pub fn with_client_host<R>(host: &dyn mod_api::ClientHost, f: impl FnOnce() -> R) -> R {
    let previous = CLIENT.with(|cell| cell.replace(Some(words_of(host as *const dyn mod_api::ClientHost))));
    let result = f();
    CLIENT.with(|cell| cell.set(previous));
    result
}

/// The current server host, when a server receiver is on the stack.
pub fn server_host() -> Option<&'static dyn mod_api::ServerHost> {
    SERVER.with(|cell| cell.get()).map(|words| {
        // SAFETY: see the module doc — the pointer is valid for
        // exactly the dynamic extent of the installing call, which
        // is where every read through this accessor happens.
        unsafe { &*ptr_of::<dyn mod_api::ServerHost>(words) }
    })
}

/// The current client host, when a client receiver is on the stack.
pub fn client_host() -> Option<&'static dyn mod_api::ClientHost> {
    CLIENT.with(|cell| cell.get()).map(|words| unsafe { &*ptr_of::<dyn mod_api::ClientHost>(words) })
}

/// The current host of either side, server first — for lookups the
/// pure surface consults from whichever side is running.
pub fn any_host() -> Option<&'static dyn mod_api::Host> {
    if let Some(host) = server_host() {
        return Some(host);
    }
    client_host().map(|host| host as &dyn mod_api::Host)
}
