//! Peripherals other mods add: what one is, which there are, and a program's call to one.

use std::sync::{Arc, RwLock};

use mod_api::{Direction, LevelRef, ServerHost};

use crate::computers::abi::Value;
use crate::computers::machine::turtle::{Stack, Turtle, TurtleWorld};
use crate::computers::turtle_world::GameTurtle;

/// A peripheral another mod adds: a block that works beside a computer, an item a turtle wears, or both.
///
/// Programs find it with `peripheral.find(kind)`. A call reaches it on the server's thread, at the computer's next tick, so it may do
/// what it wants with the world. Computers are locked meanwhile: the functions of `addon` that take a host answer as if there were none.
pub trait PeripheralType: Send + Sync {
    /// Its type, as `peripheral.getType` tells it. One name, one peripheral: the same name again replaces it.
    fn kind(&self) -> &'static str;

    fn methods(&self) -> &'static [&'static str];

    /// The ID of the block that is one, if any.
    fn block(&self) -> Option<&'static str> {
        None
    }

    /// The ID of the item that makes a turtle have one, on its left or right, if any.
    fn upgrade(&self) -> Option<&'static str> {
        None
    }

    /// Whether a turtle that wears it keeps its own chunk loaded, as a chunk anchor does.
    fn keeps_loaded(&self) -> bool {
        false
    }

    /// Server: a program called `method`, one of [`methods`](Self::methods).
    fn call(&self, host: &mut dyn ServerHost, site: &mut Site<'_>, method: &str, args: &[Value]) -> Result<Vec<Value>, String>;
}

/// Where a peripheral is called from.
pub struct Site<'a> {
    pub computer: u32,
    /// The computer's side it's on.
    pub side: &'static str,
    pub level: LevelRef,
    pub dimension: &'static str,
    /// The peripheral's block, or the turtle's that wears it.
    pub pos: [i32; 3],
    /// Which way the computer's or turtle's front looks.
    pub front: Direction,
    /// The turtle that wears it: none for a block. Its slots, fuel, tools and place may change; to move it, use [`Site::warp`].
    pub turtle: Option<&'a mut Turtle>,
}

impl Site<'_> {
    /// Move the turtle that wears this to `to`, in the same dimension: a loaded place with air or a fluid.
    pub fn warp(&mut self, host: &mut dyn ServerHost, to: [i32; 3]) -> Result<(), String> {
        let turtle = self.turtle.as_deref_mut().ok_or("Not a turtle")?;
        let mut world = GameTurtle { host, level: self.level };
        if world.block(to).is_some_and(|b| !b.fluid) {
            return Err("Movement obstructed".into());
        }
        world.move_turtle(turtle.pos, to)?;
        turtle.pos = to;
        self.pos = to;
        Ok(())
    }

    /// The stack this peripheral is, on the turtle that wears it, to keep things in its components.
    pub fn worn(&mut self) -> Option<&mut Option<Stack>> {
        let turtle = self.turtle.as_deref_mut()?;
        Some(if self.side == "left" { &mut turtle.left } else { &mut turtle.right })
    }
}

static PERIPHERALS: RwLock<Vec<Arc<dyn PeripheralType>>> = RwLock::new(Vec::new());

/// Add a kind of peripheral, while the game loads.
pub fn register_peripheral(peripheral: Arc<dyn PeripheralType>) {
    let mut all = PERIPHERALS.write().unwrap();
    all.retain(|p| p.kind() != peripheral.kind());
    all.push(peripheral);
}

fn find_peripheral(ok: impl Fn(&dyn PeripheralType) -> bool) -> Option<Arc<dyn PeripheralType>> {
    PERIPHERALS.read().unwrap().iter().find(|p| ok(&***p)).cloned()
}

pub(crate) fn block(block: &str) -> Option<Arc<dyn PeripheralType>> {
    find_peripheral(|p| p.block() == Some(block))
}

pub(crate) fn upgrade(item: &str) -> Option<Arc<dyn PeripheralType>> {
    find_peripheral(|p| p.upgrade() == Some(item))
}

/// Server: the computers and turtles that are on and have a peripheral of this kind, as (computer, side, the peripheral's block or none for
/// what a turtle wears): whom to tell its events with [`queue_event`](crate::computers::addon::queue_event).
pub fn attached(host: &dyn ServerHost, kind: &str) -> Vec<(u32, &'static str, Option<[i32; 3]>)> {
    crate::computers::server::with(host, |s| s.attached(kind)).unwrap_or_default()
}

/// Other mods' peripherals beside a computer, or on it when it's a turtle, as its tick found them.
pub(crate) struct Beside {
    pub dimension: &'static str,
    pub front: Direction,
    pub pos: [i32; 3],
    /// The side, and the peripheral's block: none for what a turtle wears.
    pub all: Vec<(&'static str, Arc<dyn PeripheralType>, Option<[i32; 3]>)>,
}

impl Beside {
    /// `peripheral.call(side, method, ...)`.
    pub fn call(&self, host: &mut dyn ServerHost, level: LevelRef, turtle: Option<&mut Turtle>, computer: u32, args: &[Value]) -> Result<Vec<Value>, String> {
        let name = args.first().and_then(Value::as_str).unwrap_or("");
        let method = args.get(1).and_then(Value::as_str).unwrap_or("");
        let gone = || format!("No peripheral attached on {name}");
        let (side, p, block) = self.all.iter().find(|(side, ..)| *side == name).ok_or_else(gone)?;
        if !p.methods().contains(&method) {
            return Err(format!("No such method {method}"));
        }
        let front = turtle.as_ref().map_or(self.front, |t| crate::computers::server::to_direction(t.facing));
        let (pos, turtle) = match (block, turtle) {
            // A move or a turn earlier in this tick left the block elsewhere.
            (Some(_), Some(t)) if t.pos != self.pos || front != self.front => return Err(gone()),
            (Some(at), _) => (*at, None),
            // Taken off earlier in this tick.
            (None, Some(t)) if t.equipped(side).map(|s| s.item.as_str()) != p.upgrade() => return Err(gone()),
            (None, Some(t)) => (t.pos, Some(t)),
            (None, None) => return Err(gone()),
        };
        let mut site = Site { computer, side, level, dimension: self.dimension, pos, front, turtle };
        p.call(host, &mut site, method, args.get(2..).unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::computers::machine::turtle::{Facing, Upgrade};

    struct Probe;

    impl PeripheralType for Probe {
        fn kind(&self) -> &'static str {
            "probe"
        }
        fn methods(&self) -> &'static [&'static str] {
            &["read"]
        }
        fn block(&self) -> Option<&'static str> {
            Some("test:probe")
        }
        fn upgrade(&self) -> Option<&'static str> {
            Some("test:probe_item")
        }
        fn keeps_loaded(&self) -> bool {
            true
        }
        fn call(&self, _: &mut dyn ServerHost, _: &mut Site<'_>, _: &str, _: &[Value]) -> Result<Vec<Value>, String> {
            Ok(vec![])
        }
    }

    #[test]
    fn a_registered_peripheral_is_a_block_and_something_to_wear() {
        register_peripheral(Arc::new(Probe));
        register_peripheral(Arc::new(Probe));
        assert_eq!(PERIPHERALS.read().unwrap().iter().filter(|p| p.kind() == "probe").count(), 1, "the same name replaces it");
        assert!(block("test:probe").is_some());
        assert!(block("test:probe_item").is_none());
        assert_eq!(crate::computers::machine::turtle::upgrade("test:probe_item"), Some(Upgrade::Peripheral));
        assert_eq!(crate::computers::machine::turtle::upgrade("test:probe"), None);

        let mut turtle = Turtle::new([0, 0, 0], Facing::North);
        assert!(!turtle.keeps_loaded());
        turtle.right = Some(Stack::new("test:probe_item".into(), 1, 64));
        assert!(turtle.keeps_loaded());
    }
}
