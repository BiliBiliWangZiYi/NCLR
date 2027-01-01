//! How long a peripheral waits before it does the same again.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::Instant;

use mainframe::computers::addon::Site;

/// Whose wait it is: a block's, or a turtle's.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Owner {
    Block(&'static str, [i32; 3]),
    Turtle(u32),
}

impl Owner {
    pub fn of(site: &Site<'_>) -> Self {
        if site.turtle.is_some() { Self::Turtle(site.computer) } else { Self::Block(site.dimension, site.pos) }
    }
}

/// When each may do each thing again, in milliseconds.
#[derive(Default)]
pub struct Cooldowns(HashMap<(Owner, &'static str), u64>);

impl Cooldowns {
    /// How long until it may.
    pub fn left(&self, now: u64, owner: &Owner, what: &'static str) -> u64 {
        self.0.get(&(owner.clone(), what)).map_or(0, |until| until.saturating_sub(now))
    }

    pub fn start(&mut self, now: u64, owner: Owner, what: &'static str, wait: u64) {
        self.0.retain(|_, until| *until > now);
        self.0.insert((owner, what), now + wait);
    }
}

static COOLDOWNS: LazyLock<Mutex<Cooldowns>> = LazyLock::new(Mutex::default);
static START: LazyLock<Instant> = LazyLock::new(Instant::now);

fn now() -> u64 {
    START.elapsed().as_millis() as u64
}

/// How long until what's at `site` may do `what` again, in milliseconds.
pub fn left(site: &Site<'_>, what: &'static str) -> u64 {
    COOLDOWNS.lock().unwrap().left(now(), &Owner::of(site), what)
}

/// An error while it has to wait.
pub fn check(site: &Site<'_>, what: &'static str) -> Result<(), String> {
    match left(site, what) {
        0 => Ok(()),
        ms => Err(format!("{what} is on cooldown for {ms} ms")),
    }
}

pub fn start(site: &Site<'_>, what: &'static str, wait: u64) {
    COOLDOWNS.lock().unwrap().start(now(), Owner::of(site), what, wait);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_waits_for_itself_and_for_each_thing() {
        let mut all = Cooldowns::default();
        let block = Owner::Block("minecraft:overworld", [1, 2, 3]);
        all.start(100, block.clone(), "scan", 2000);
        assert_eq!(all.left(100, &block, "scan"), 2000);
        assert_eq!(all.left(2099, &block, "scan"), 1);
        assert_eq!(all.left(2100, &block, "scan"), 0);
        assert_eq!(all.left(100, &block, "chat"), 0);
        assert_eq!(all.left(100, &Owner::Turtle(1), "scan"), 0);
        all.start(5000, Owner::Turtle(1), "scan", 1);
        assert_eq!(all.0.len(), 1, "what's over is forgotten");
    }
}
