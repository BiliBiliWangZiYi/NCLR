//! Values a mixin sets aside at one point of a game function and puts back at a later one.

use std::any::Any;
use std::cell::RefCell;
use std::collections::HashMap;

thread_local!(static STASH: RefCell<HashMap<&'static str, Box<dyn Any>>> = Default::default());

pub fn put<T: 'static>(key: &'static str, value: T) {
    STASH.with_borrow_mut(|stash| stash.insert(key, Box::new(value)));
}

pub fn take<T: 'static>(key: &'static str) -> Option<T> {
    STASH.with_borrow_mut(|stash| stash.remove(key)).and_then(|value| value.downcast().ok()).map(|value| *value)
}

/// A copy of a value that stays.
pub fn peek<T: 'static + Clone>(key: &'static str) -> Option<T> {
    STASH.with_borrow(|stash| stash.get(key).and_then(|value| value.downcast_ref().cloned()))
}

/// `yyyy-MM-dd HH:mm:ss` in the local time zone.
pub fn local_time(host: &dyn mod_api::ClientHost, at_ms: i64) -> String {
    let offset = host.utc_offset_at(at_ms.div_euclid(1000)).unwrap_or(0);
    let tm = crate::local_civil::from_unix_ms(at_ms, offset);
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", tm.year + 1900, tm.month + 1, tm.day, tm.hour, tm.min, tm.sec)
}
