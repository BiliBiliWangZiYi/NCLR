//! `api/Requirement`: what `setRequirement` and `setDisplayRequirement` check. An entry hands out
//! its live value with `value_ref()`, which stands where Java passes the entry (`ValueHolder`).

use std::cell::RefCell;
use std::rc::Rc;

pub type Requirement = Box<dyn Fn() -> bool>;

/// The copy of an entry's value that others read, updated on the entry's tick.
pub struct Watch<T>(Option<Rc<RefCell<T>>>);

impl<T> Default for Watch<T> {
    fn default() -> Self {
        Watch(None)
    }
}

impl<T: Clone> Watch<T> {
    pub fn share(&mut self, value: T) -> Rc<RefCell<T>> {
        self.0.get_or_insert_with(|| Rc::new(RefCell::new(value))).clone()
    }
    pub fn set(&self, value: &T) {
        if let Some(shared) = &self.0 {
            shared.borrow_mut().clone_from(value);
        }
    }
}

/// `Requirement.isValue`: the value is one of these.
pub fn is_value<T: PartialEq + 'static>(dependency: Rc<RefCell<T>>, values: impl Into<Vec<T>>) -> Requirement {
    let values = values.into();
    Box::new(move || values.contains(&dependency.borrow()))
}
/// `Requirement.matches`: both have the same value.
pub fn matches<T: PartialEq + 'static>(first: Rc<RefCell<T>>, second: Rc<RefCell<T>>) -> Requirement {
    Box::new(move || *first.borrow() == *second.borrow())
}
pub fn is_true(dependency: Rc<RefCell<bool>>) -> Requirement {
    Box::new(move || *dependency.borrow())
}
pub fn is_false(dependency: Rc<RefCell<bool>>) -> Requirement {
    Box::new(move || !*dependency.borrow())
}
pub fn not(requirement: Requirement) -> Requirement {
    Box::new(move || !requirement())
}
pub fn all(requirements: Vec<Requirement>) -> Requirement {
    Box::new(move || requirements.iter().all(|r| r()))
}
pub fn any(requirements: Vec<Requirement>) -> Requirement {
    Box::new(move || requirements.iter().any(|r| r()))
}
pub fn none(requirements: Vec<Requirement>) -> Requirement {
    Box::new(move || !requirements.iter().any(|r| r()))
}
/// Exactly one holds.
pub fn one(requirements: Vec<Requirement>) -> Requirement {
    Box::new(move || requirements.iter().filter(|r| r()).take(2).count() == 1)
}
