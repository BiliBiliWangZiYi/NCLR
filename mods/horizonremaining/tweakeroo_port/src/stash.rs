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
/// Whether something is set aside under this name.
pub fn has(key: &'static str) -> bool {
    STASH.with_borrow(|s| s.contains_key(key))
}
