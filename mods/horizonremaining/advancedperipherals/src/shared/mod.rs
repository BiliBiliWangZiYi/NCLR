//! What several peripherals use.

pub mod args;
pub mod block;
pub mod cooldown;
pub mod custom;
pub mod entity;
pub mod events;
pub mod item;
pub mod nbt;
pub mod scan;
pub mod stack;

use mainframe::computers::addon::Value;

pub const ID: &str = "advancedperipherals";

pub type Answer = Result<Vec<Value>, String>;

/// What a function answers when it couldn't: nil and why.
pub fn refused(why: impl AsRef<str>) -> Answer {
    Ok(vec![Value::Nil, Value::str(why.as_ref())])
}

/// One value.
pub fn answer(value: impl Into<Value>) -> Answer {
    Ok(vec![value.into()])
}

/// Whether a tag is one Horizon keeps for itself, which no player knows.
fn is_the_game_s_own(tag: &str) -> bool {
    tag.starts_with("horizon:")
}

/// A table with names.
pub fn table(fields: impl IntoIterator<Item = (&'static str, Value)>) -> Value {
    Value::Table(fields.into_iter().map(|(k, v)| (Value::str(k), v)).collect())
}
