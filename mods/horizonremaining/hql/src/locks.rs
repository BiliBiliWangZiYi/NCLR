//! The items the player locked: they can't be thrown nor moved until they are unlocked.

use crate::stack;
use crate::ui::World;
use mod_api::{Compound, DrawContext, ItemStack};
use std::collections::BTreeSet;
use std::ops::Range;

const FILE: &str = "locked.txt";

pub struct Locks {
    /// `None` until the file was read.
    all: Option<BTreeSet<String>>,
}
impl Locks {
    pub const fn new() -> Self {
        Self { all: None }
    }
    fn all(&mut self, world: &dyn World) -> &mut BTreeSet<String> {
        self.all.get_or_insert_with(|| {
            let kept = world.load(FILE).unwrap_or_default();
            kept.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_owned).collect()
        })
    }
    pub fn any(&mut self, world: &dyn World) -> bool {
        !self.all(world).is_empty()
    }
    pub fn has(&mut self, world: &dyn World, name: &str) -> bool {
        self.all(world).contains(name)
    }
    /// Locks or unlocks `name`: whether it is locked now.
    pub fn turn(&mut self, world: &dyn World, name: String) -> bool {
        let all = self.all(world);
        let on = !all.remove(&name);
        if on {
            all.insert(name);
        }
        let text: String = all.iter().map(|name| format!("{name}\n")).collect();
        world.keep(FILE, &text);
        on
    }
}

/// What a lock is on: the one item the server gave a number of its own, else every stack of its
/// kind, for nothing tells those apart. `item` is the game's own id of it.
pub fn name(data: Option<&Compound>, item: &str) -> String {
    if let Some(uuid) = data.and_then(|d| stack::text(d, "uuid")).filter(|u| !u.is_empty()) {
        return format!("uuid {uuid}");
    }
    let id = data.and_then(|d| stack::ids(d).into_iter().next());
    format!("kind {}", id.as_deref().unwrap_or(item))
}
pub fn of(host: &dyn mod_api::ClientHost, stack: &ItemStack) -> String {
    name(stack::tag(stack), &stack.item().id(host).to_string())
}

/// Which of a menu's `count` slots are the player's own: the last 36, and in the inventory itself,
/// the only one of 46, the armour and the off hand too.
pub fn own(count: usize) -> Range<usize> {
    if count == 46 { 5..46 } else { count.saturating_sub(36)..if count < 36 { 0 } else { count } }
}
/// Where the hotbar draws its item `n` in a window this large.
pub fn hotbar([w, h]: [f32; 2], n: usize) -> [f32; 2] {
    [(w / 2.0).floor() - 88.0 + n as f32 * 20.0, h - 19.0]
}

/// The padlock, over the top left of an item at `x`, `y`.
pub fn draw(draw: &mut dyn DrawContext, [x, y]: [f32; 2]) {
    const DARK: u32 = 0xFF1A_0E09;
    for (part, colour) in [
        ([0.0, 3.0, 8.0, 6.0], DARK),
        ([1.0, 0.0, 6.0, 3.0], DARK),
        ([2.0, 1.0, 4.0, 1.0], 0xFFE8_E8E8),
        ([2.0, 2.0, 1.0, 2.0], 0xFFE8_E8E8),
        ([5.0, 2.0, 1.0, 2.0], 0xFFE8_E8E8),
        ([1.0, 4.0, 6.0, 4.0], 0xFFFF_B52E),
        ([3.0, 5.0, 2.0, 2.0], DARK),
    ] {
        draw.fill([x + part[0], y + part[1], part[2], part[3]], colour);
    }
}
