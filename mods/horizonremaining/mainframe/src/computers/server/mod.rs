// From wasmCraft 0.3.1 (Copyright 2026 botbehavior, Apache-2.0), changed for Mainframe: see NOTICE.
//! The server half: every loaded computer's machine, driven by its block entity's tick, and the players
//! looking at terminals.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use mod_api::{Direction, LevelRef, NeighbourUpdate, ServerHost, VarInt};
use crate::computers::machine::network::{Hub, ModemKey, Network, Reach, WIRELESS_RANGE};
use crate::computers::monitor::{self, Group, Screens};
use crate::computers::machine::turtle::{Facing, Stack, Turtle};
use crate::computers::machine::machine::Hibernate;
use crate::computers::machine::{rom, Devices, Host, Machine, MachineConfig, Snapshot, Value, World, SIDES};

use crate::computers::peripheral::{self, PeripheralType};
use crate::computers::protocol::{self, Frame};

mod saves;
mod sides;
mod redstone;
mod devices;
mod drives;
mod monitors;
mod chunks;
mod tick;
mod items;
mod viewers;

use saves::*;
pub use sides::*;
pub use redstone::*;
pub use devices::*;
pub use drives::*;
pub use monitors::*;
pub use chunks::*;
pub use tick::*;
pub use items::*;
pub use viewers::*;

/// A computer whose block entity hasn't ticked for this long (unloaded or broken) is shut down, or
/// hibernated (saved whole, to carry on when its chunk loads again) if it was unloaded.
const FORGET_AFTER_TICKS: u64 = 20;
/// How often a running computer is also saved, so a server crash loses at most this much (5 minutes).
const CHECKPOINT_TICKS: u64 = 5 * 60 * 20;
/// How long the server waits for one computer to reach a wait for an event so it can be saved.
const HIBERNATE_WAIT: Duration = Duration::from_millis(500);

pub struct Entry {
    pub machine: Machine,
    pub pos: [i32; 3],
    front: Direction,
    dimension: &'static str,
    last_seen: u64,
    /// The power flag this entry last saved; a saved flag that differs was changed from outside (a
    /// `/data` command, another mod), and the computer follows it.
    last_saved_on: Option<bool>,
    last_inputs: [u8; 6],
    /// The disk in each drive beside it last tick, by side: `disk` and `disk_eject` events when they change.
    last_disks: HashMap<&'static str, u32>,
    /// Which boot of the machine the snapshot file on disk was taken in, if there is one.
    checkpoint: Option<u32>,
    /// The start ([`Machine::starts`]) add-ons last heard of, or none while it wasn't running ([`crate::computers::addon::Addon::computer_reset`]).
    addons_know: Option<u32>,
}

pub struct Server {
    host: Host,
    root: PathBuf,
    next_id: Option<u32>,
    pub computers: HashMap<u32, Entry>,
    /// The network, monitors and drives, which computers reach from their own threads.
    devices: Arc<GameDevices>,
    /// Each turtle's view for players, with a version that goes up when it changes.
    turtle_views: HashMap<u32, (protocol::TurtleView, u64)>,
    turtle_sent: HashMap<(u128, u32), u64>,
    next_disk_id: Option<u32>,
    /// Turtle bodies, by computer ID, shared with their computers.
    turtles: HashMap<u32, Arc<Mutex<Turtle>>>,
    /// A turtle that moved this tick, or a remembered computer a player is placing: the ID (and label)
    /// its new block entity takes.
    moved: HashMap<(&'static str, [i32; 3]), (Arc<Handover>, u64)>,
    /// Which computer each player has open, and the terminal version they last got.
    viewers: HashMap<u128, (u32, Option<u64>)>,
    tick: u64,
    /// `MAINFRAME_TRACE=1`: when the last input arrived, to log how long until its frame went out.
    trace: Option<std::time::Instant>,
    /// The chunks that turtles' anchors hold, by turtle.
    held: HashMap<u32, Held>,
    /// Computers whose block was broken (not unloaded) since they last ticked: shut down, not saved.
    broken: HashSet<u32>,
}

fn tracing() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("MAINFRAME_TRACE").is_some())
}

pub static SERVER: Mutex<Option<Server>> = Mutex::new(None);

impl Server {
    fn new(world: PathBuf) -> Self {
        let root = world.join("mainframe");
        let _ = std::fs::create_dir_all(root.join("computer"));
        let next_id = read_next_id(&root, "next_id");
        let next_disk_id = read_next_id(&root, "next_disk_id");
        let host = Host::new(rom::lua_os(), rom::with_addons()).expect("mainframe: the Lua OS failed to compile");
        Server {
            host,
            root,
            next_id,
            computers: HashMap::new(),
            devices: Arc::default(),
            turtle_views: HashMap::new(),
            turtle_sent: HashMap::new(),
            next_disk_id,
            turtles: HashMap::new(),
            moved: HashMap::new(),
            viewers: HashMap::new(),
            tick: 0,
            trace: None,
            held: HashMap::new(),
            broken: HashSet::new(),
        }
    }

    fn forget_computer(&mut self, id: u32) {
        if let Some(entry) = self.computers.remove(&id) {
            if entry.addons_know.is_some() {
                crate::computers::addon::all().iter().for_each(|a| a.computer_reset(id));
            }
            set_outputs(entry.dimension, entry.pos, [0; 6]);
        }
        self.turtles.remove(&id);
        self.turtle_views.remove(&id);
        self.turtle_sent.retain(|(_, computer), _| *computer != id);
        self.viewers.retain(|_, (computer, _)| *computer != id);
        self.devices.live.lock().unwrap().attached.remove(&id);
        self.devices.hub.disconnect(id);
    }

    /// See [`crate::computers::peripheral::attached`].
    pub fn attached(&self, kind: &str) -> Vec<(u32, &'static str, Option<[i32; 3]>)> {
        let live = self.devices.live.lock().unwrap();
        let on = |id: &u32| self.computers.get(id).is_some_and(|e| e.machine.is_on());
        let all = live.attached.iter().filter(|(id, _)| on(id));
        all.flat_map(|(id, a)| a.peripherals.iter().filter(|p| p.kind.name() == kind).map(|p| (*id, p.side, p.pos))).collect()
    }

    /// Every loaded computer, for add-ons ([`crate::computers::addon::computers`]).
    pub fn list(&self) -> Vec<crate::computers::addon::Computer> {
        let mut all: Vec<_> = self
            .computers
            .iter()
            .map(|(id, e)| crate::computers::addon::Computer {
                id: *id,
                label: e.machine.label(),
                on: e.machine.is_on(),
                dimension: e.dimension,
                pos: e.pos,
                front: to_facing(e.front).name(),
                turtle: self.turtles.get(id).map(|t| t.lock().unwrap().clone()),
                peripherals: {
                    let live = self.devices.live.lock().unwrap();
                    live.attached.get(id).map(|a| a.peripherals.iter().map(|p| crate::computers::addon::Peripheral { side: p.side, kind: p.kind.name(), pos: p.pos }).collect()).unwrap_or_default()
                },
                reaches: self.devices.hub.with_network(|n| n.reachable(*id)),
            })
            .collect();
        all.sort_by_key(|c| c.id);
        all
    }

    /// A loaded turtle: its dimension, its block and its body, and whether it just moved there, with its items
    /// still in its body and not in its new block.
    #[allow(clippy::type_complexity)]
    pub fn turtle(&self, id: u32) -> Option<(&'static str, [i32; 3], Arc<Mutex<Turtle>>, bool)> {
        let e = self.computers.get(&id)?;
        let carrying = self.moved.get(&(e.dimension, e.pos)).is_some_and(|(h, _)| h.id == Some(id) && h.carrying);
        Some((e.dimension, e.pos, Arc::clone(self.turtles.get(&id)?), carrying))
    }

    pub fn id_at(&self, dimension: &str, pos: [i32; 3]) -> Option<u32> {
        self.computers.iter().find(|(_, e)| e.dimension == dimension && e.pos == pos).map(|(id, _)| *id)
    }
}

/// Run `f` on the server state, making it on first use from the world's folder.
pub fn with<R>(host: &dyn ServerHost, f: impl FnOnce(&mut Server) -> R) -> Option<R> {
    let world = host.world_dir();
    with_world(world, f)
}

/// [`with`], given the world's folder up front, so `f` may borrow the host itself.
fn with_world<R>(world: Option<PathBuf>, f: impl FnOnce(&mut Server) -> R) -> Option<R> {
    let _inside = Inside::enter()?;
    let mut guard = SERVER.lock().unwrap();
    if guard.is_none() {
        *guard = Some(Server::new(world?));
    }
    Some(f(guard.as_mut().unwrap()))
}

thread_local! {
    static INSIDE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// This thread has the server's computers. What a computer does to the world can come back here, such as a peripheral that clicks on
/// another computer: that finds no computers, where waiting for itself would stop the game.
struct Inside;

impl Inside {
    fn enter() -> Option<Self> {
        (!INSIDE.replace(true)).then_some(Inside)
    }
}

impl Drop for Inside {
    fn drop(&mut self) {
        INSIDE.set(false);
    }
}

#[cfg(test)]
mod tests;

/// Once per server tick: advance every machine's interruption clock, forget unloaded computers, and
/// send changed terminals to the players looking at them.
pub fn server_tick(host: &mut dyn ServerHost) {
    hold_chunks(host);
    let frames = with(host, |s| {
        s.host.tick();
        s.tick += 1;
        s.forget_what_is_gone();
        s.save_some();
        s.tell_addons();
        s.new_frames()
    });
    for (player, frame) in frames.unwrap_or_default() {
        crate::computers::send_frame(host, player, &frame);
    }
    sync_monitors(host);
}

impl Server {
    /// Let go of the blocks that haven't ticked for a while: unloaded ones are saved, broken ones aren't.
    fn forget_what_is_gone(&mut self) {
        let now = self.tick;
        // Handovers nobody took within two seconds (the other candidate spot of a placement).
        self.moved.retain(|_, (_, at)| now.saturating_sub(*at) <= 40);
        {
            let mut live = self.devices.live.lock().unwrap();
            live.monitors.forget_old(now);
            live.drives.retain(|_, d| now.saturating_sub(d.last_seen) <= FORGET_AFTER_TICKS);
        }
        let old = |e: &Entry| now.saturating_sub(e.last_seen) > FORGET_AFTER_TICKS;
        let gone: Vec<u32> = self.computers.iter().filter(|(_, e)| old(e)).map(|(id, _)| *id).collect();
        for id in gone {
            // Unloaded, not broken: save it to carry on when its chunk loads again.
            if !self.broken.remove(&id) {
                self.hibernate_computer(id, Hibernate::Freeze, HIBERNATE_WAIT);
            }
            self.forget_computer(id);
        }
        self.broken.retain(|id| self.computers.contains_key(id));
    }

    /// Every few minutes each running computer is saved as a backstop against a crash (spread out
    /// over the interval by ID); a saved snapshot from before a reboot or shutdown goes.
    fn save_some(&mut self) {
        let now = self.tick;
        let due = |id: u32, e: &Entry| e.machine.is_on() && (now + u64::from(id) * 7919) % CHECKPOINT_TICKS == 0;
        let due: Vec<u32> = self.computers.iter().filter(|(id, e)| due(**id, e)).map(|(id, _)| *id).collect();
        for id in due {
            self.hibernate_computer(id, Hibernate::Checkpoint, Duration::from_millis(50));
        }
        for (id, e) in &mut self.computers {
            if e.checkpoint.is_some_and(|boots| !e.machine.is_on() || boots != e.machine.boots()) {
                let _ = std::fs::remove_file(snapshot_path(&self.root, *id));
                e.checkpoint = None;
            }
        }
    }

    /// A computer that stopped, crashed, started over or gave way to a program left its add-ons' screens and devices behind.
    fn tell_addons(&mut self) {
        for (id, e) in &mut self.computers {
            let running = (e.machine.status() == crate::computers::machine::Status::Running).then(|| e.machine.starts());
            if e.addons_know != running {
                if e.addons_know.is_some() {
                    crate::computers::addon::all().iter().for_each(|a| a.computer_reset(*id));
                }
                e.addons_know = running;
            }
        }
    }
}

/// A player joined: they have no screens yet, whatever they had before.
pub fn player_joined(uuid: u128) {
    if let Some(s) = SERVER.lock().unwrap().as_mut() {
        s.devices.live.lock().unwrap().monitors.sent.retain(|(p, _), _| *p != uuid);
        s.turtle_sent.retain(|(p, _), _| *p != uuid);
        s.viewers.remove(&uuid);
    }
}

/// The world closed: save every running computer to carry on next time, and turn them all off.
pub fn stop() {
    if let Some(s) = SERVER.lock().unwrap().as_mut() {
        s.hibernate_all();
    }
    *SERVER.lock().unwrap() = None;
    *OUTPUTS.lock().unwrap() = None;
}
