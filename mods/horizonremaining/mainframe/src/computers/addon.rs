// From wasmCraft 0.3.1 (Copyright 2026 botbehavior, Apache-2.0), changed for Mainframe: see NOTICE.
//! What other mods add to computers. A mod that depends on Mainframe implements [`Addon`] and hands it to
//! [`register`] in its own `register` hook, or [`PeripheralType`] and [`register_peripheral`] for a peripheral.
//!
//! - **ROM files**: programs every computer has. One under `rom/autorun/` runs when a computer boots.
//! - **A device**: Lua calls it with `addon.call(device, method, ...)`, and it answers at once, on the
//!   computer's own thread.
//! - **The screen**: it may draw a computer's screen in place of the terminal, and take the mouse and keys.
//!
//! None of the computers' locks are held while an add-on is called, except where a method says so.

use std::sync::{Arc, RwLock};

use mod_api::{BlockEntityDrawContext, ClientHost, DrawContext, PlayerRef, ServerHost};

pub use crate::computers::abi::Value;
pub use crate::computers::machine::turtle::{Facing, Stack, Turtle};
pub use crate::computers::monitor::Group;
pub use crate::computers::peripheral::{PeripheralType, Site, attached, register_peripheral};
pub use crate::computers::turtle_world::{from_stack, to_stack};


/// A mouse action on a computer's screen, in GUI pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mouse {
    /// A button went down: 0 left, 1 right, 2 middle.
    Down { at: [f32; 2], button: i32 },
    Up { at: [f32; 2], button: i32 },
    /// The pointer moved with a button held.
    Drag { at: [f32; 2], button: i32 },
    /// The wheel turned: positive away from the player.
    Scroll { at: [f32; 2], by: f64 },
}

/// A key on a computer's screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key<'a> {
    /// `code` is the key's number in Lua's `keys`. `modifiers` are GLFW's bits (1 Shift, 2 Control, 4 Alt).
    Down { code: i32, repeat: bool, modifiers: u32 },
    Up { code: i32 },
    Char(char),
    Paste(&'a str),
}

pub trait Addon: Send + Sync {
    /// The device's name in `addon.call`.
    fn device(&self) -> &str;

    /// Files to add to every computer's ROM: (path under `rom/`, contents). Asked once per world.
    fn rom(&self) -> Vec<(String, Vec<u8>)> {
        Vec::new()
    }

    /// Lua called the device, from `computer`'s own thread. It must not wait for the game.
    fn call(&self, computer: u32, method: &str, args: &[Value]) -> Result<Vec<Value>, String> {
        let _ = (computer, args);
        Err(format!("No such method {method}"))
    }

    /// `computer` stopped, halted with an error, started over or runs a program in place of its OS: whatever its programs set up is gone.
    /// Runs with the server's computers locked: don't call this module's functions from it.
    fn computer_reset(&self, computer: u32) {
        let _ = computer;
    }

    /// Whether this player may see and use `computer`. One that may not gets nothing of its terminal, and what they do there is
    /// dropped; its screen still opens, for an add-on to draw why. Runs with the server's computers locked.
    fn may_use(&self, player: u128, computer: u32) -> bool {
        let _ = (player, computer);
        true
    }

    /// Whether this add-on draws all of a turtle's screen. Otherwise the turtle opens as a menu, its terminal beside its slots.
    fn whole_screen(&self, turtle: u32) -> bool {
        let _ = turtle;
        false
    }

    /// Whether `computer` may have the files of a turtle that stands against it. Runs with the server's computers locked.
    fn may_mount(&self, computer: u32, turtle: u32) -> bool {
        let _ = (computer, turtle);
        true
    }

    /// Client: draw `computer`'s screen. Answering false leaves it to the next add-on, then the terminal.
    fn draw(&self, host: &dyn ClientHost, draw: &mut dyn DrawContext, computer: u32) -> bool {
        let _ = (host, draw, computer);
        false
    }

    /// Client: the mouse, over a screen. True when this add-on took it.
    fn mouse(&self, host: &dyn ClientHost, computer: u32, mouse: Mouse) -> bool {
        let _ = (host, computer, mouse);
        false
    }

    /// Client: a key, over a screen. True when this add-on took it. Escape and the held Control
    /// shortcuts (terminate, reboot, shut down) never come here.
    fn key(&self, host: &dyn ClientHost, computer: u32, key: Key<'_>) -> bool {
        let _ = (host, computer, key);
        false
    }

    /// Server: a player right-clicked a monitor, `at` blocks right and down of its screen's top left corner. True when this add-on
    /// took it: then no computer gets `monitor_touch`.
    fn touch_monitor(&self, host: &mut dyn ServerHost, player: u128, monitor: &Group, at: [f64; 2]) -> bool {
        let _ = (host, player, monitor, at);
        false
    }

    /// Client: draw what a monitor shows, one of its blocks at a time: `cell` is the block's column and row from the top left. The pose
    /// is that block's, turned so that its screen is the plane z = 1, with x to the viewer's right and y up. Answering false leaves it
    /// to the next add-on, then the terminal.
    fn draw_monitor(&self, host: &dyn ClientHost, draw: &mut dyn BlockEntityDrawContext, monitor: &Group, cell: (i32, i32)) -> bool {
        let _ = (host, draw, monitor, cell);
        false
    }

    /// Client: the player closed `computer`'s screen.
    fn closed(&self, computer: u32) {
        let _ = computer;
    }
}

static ADDONS: RwLock<Vec<Arc<dyn Addon>>> = RwLock::new(Vec::new());

/// Add an add-on, once, while the game loads. One with the same device name is replaced.
pub fn register(addon: Arc<dyn Addon>) {
    let mut all = ADDONS.write().unwrap();
    all.retain(|a| a.device() != addon.device());
    all.push(addon);
}

pub(crate) fn all() -> Vec<Arc<dyn Addon>> {
    ADDONS.read().unwrap().clone()
}

pub(crate) fn may_use(player: u128, computer: u32) -> bool {
    all().iter().all(|a| a.may_use(player, computer))
}

pub(crate) fn whole_screen(turtle: u32) -> bool {
    all().iter().any(|a| a.whole_screen(turtle))
}

/// The device call, for the add-on that has that device.
pub(crate) fn call(computer: u32, device: &str, method: &str, args: &[Value]) -> Option<Result<Vec<Value>, String>> {
    let addon = ADDONS.read().unwrap().iter().find(|a| a.device() == device).cloned()?;
    Some(addon.call(computer, method, args))
}

/// Server: queue an event on a running computer, as `os.queueEvent` does. False when it isn't running.
pub fn queue_event(host: &dyn ServerHost, computer: u32, name: &str, args: Vec<Value>) -> bool {
    crate::computers::server::with(host, |s| {
        let machine = s.computers.get(&computer).map(|e| &e.machine).filter(|m| m.is_on());
        machine.map(|m| m.queue_event(name, args)).is_some()
    })
    .unwrap_or(false)
}

/// What touches a computer, or a turtle has equipped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Peripheral {
    pub side: &'static str,
    pub kind: &'static str,
    /// Its block. None for what a turtle carries.
    pub pos: Option<[i32; 3]>,
}

/// A computer or turtle in a loaded chunk, as it is this tick.
#[derive(Clone, Debug)]
pub struct Computer {
    pub id: u32,
    pub label: Option<String>,
    pub on: bool,
    pub dimension: &'static str,
    pub pos: [i32; 3],
    /// Which way its screen looks: "north", "east", "south" or "west".
    pub front: &'static str,
    /// Its body, if it's a turtle.
    pub turtle: Option<Turtle>,
    pub peripherals: Vec<Peripheral>,
    /// The computers its modems reach directly, with their distance (none across dimensions).
    pub reaches: Vec<(u32, Option<f64>)>,
}

/// Server: every loaded computer and turtle, by ID.
pub fn computers(host: &dyn ServerHost) -> Vec<Computer> {
    crate::computers::server::with(host, |s| s.list()).unwrap_or_default()
}

/// Server: every loaded monitor, with its dimension. Blocks side by side are one.
pub fn monitors(host: &dyn ServerHost) -> Vec<(&'static str, Group)> {
    crate::computers::server::with(host, |s| s.monitors()).unwrap_or_default()
}

/// Where an item is, for [`move_item`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// One of the turtle's 16 slots, from 0.
    Slot(usize),
    /// On the turtle's left or right.
    Left,
    Right,
    /// What makes the turtle faster.
    Processor,
    /// What keeps its chunk loaded.
    Anchor,
    /// The player's inventory, 0 to 35 (0 to 8 is the hotbar).
    Player(u32),
}

/// Server: move an item (`one`, or all there are) between a loaded turtle's slots, what it wears and a player's
/// inventory, as dragging it does: see [`transfer`](crate::computers::machine::turtle::transfer). All of it happens or none,
/// with the reason. With `keep_modem`, a turtle isn't left without its only modem. Whether the player may is for
/// the caller to know.
pub fn move_item(host: &mut dyn ServerHost, turtle: u32, player: PlayerRef, from: Place, to: Place, one: bool, keep_modem: bool) -> Result<(), String> {
    crate::computers::items::move_item(host, turtle, player, from, to, one, keep_modem)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Power {
    On,
    Off,
    Reboot,
}

/// Server: turn a loaded computer on or off, or restart it. False when there's none with that ID.
pub fn power(host: &dyn ServerHost, computer: u32, power: Power) -> bool {
    crate::computers::server::with(host, |s| {
        let machine = s.computers.get_mut(&computer).map(|e| &mut e.machine);
        machine
            .map(|m| match power {
                Power::On if m.is_on() => {}
                Power::On => m.turn_on(),
                Power::Off => m.shutdown(),
                Power::Reboot => m.reboot(),
            })
            .is_some()
    })
    .unwrap_or(false)
}

/// Server: the players with a computer's screen open now, as (player, computer).
pub fn viewers(host: &dyn ServerHost) -> Vec<(u128, u32)> {
    crate::computers::server::with(host, |s| s.viewers()).unwrap_or_default()
}
