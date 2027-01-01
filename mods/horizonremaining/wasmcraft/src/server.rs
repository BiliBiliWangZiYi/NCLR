//! The server half: every loaded computer's machine, driven by its block entity's tick, and the players
//! looking at terminals.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use mod_api::{Direction, LevelRef, NeighbourUpdate, ServerHost, VarInt};
use crate::machine::network::{Hub, ModemKey, Network, Reach, WIRELESS_RANGE};
use crate::monitor::{self, Group, Screens};
use crate::machine::turtle::{Facing, Stack, Turtle};
use crate::machine::machine::Hibernate;
use crate::machine::{rom, Devices, Host, Machine, MachineConfig, Snapshot, Value, World, SIDES};

use crate::protocol::{self, Frame};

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
    /// `WASMCRAFT_TRACE=1`: when the last input arrived, to log how long until its frame went out.
    trace: Option<std::time::Instant>,
    /// Computers whose block was broken (not unloaded) since they last ticked: shut down, not saved.
    broken: HashSet<u32>,
}

fn tracing() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("WASMCRAFT_TRACE").is_some())
}

pub static SERVER: Mutex<Option<Server>> = Mutex::new(None);

impl Server {
    fn new(world: PathBuf) -> Self {
        let root = world.join("wasmcraft");
        let _ = std::fs::create_dir_all(root.join("computer"));
        let next_id = read_next_id(&root, "next_id");
        let next_disk_id = read_next_id(&root, "next_disk_id");
        let host = Host::new(rom::lua_os(), rom::rom()).expect("wasmCraft: the Lua OS failed to compile");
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
            broken: HashSet::new(),
        }
    }

    /// Save a running computer whole, to carry on when it's loaded again ([`Hibernate`]). Whether it was.
    fn hibernate_computer(&mut self, id: u32, mode: Hibernate, wait: Duration) -> bool {
        let stamp = self.host.stamp();
        let Some(entry) = self.computers.get_mut(&id) else { return false };
        let Some(snapshot) = entry.machine.hibernate(mode, wait) else { return false };
        let boots = entry.machine.boots();
        let saved = self.save_snapshot(id, snapshot, stamp);
        if let Some(entry) = self.computers.get_mut(&id) {
            entry.checkpoint = saved.then_some(boots);
        }
        saved
    }

    fn save_snapshot(&self, id: u32, mut snapshot: Snapshot, stamp: u64) -> bool {
        snapshot.stamp = stamp;
        snapshot.channels = self.devices.hub.with_network(|n| n.open_channels(id));
        let path = snapshot_path(&self.root, id);
        let written = path.parent().is_some_and(|dir| std::fs::create_dir_all(dir).is_ok())
            && write_world_bytes(&path, &snapshot.encode()).is_ok();
        if !written {
            eprintln!("wasmcraft: couldn't save computer {id} to {}", path.display());
        }
        written
    }

    /// Every running computer saved whole and stopped: the server is stopping. Asked all at once, so
    /// they reach their waits together.
    fn hibernate_all(&mut self) {
        let asked: Vec<u32> = self
            .computers
            .iter_mut()
            .filter_map(|(id, e)| e.machine.request_hibernate(Hibernate::Freeze).then_some(*id))
            .collect();
        let stamp = self.host.stamp();
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        for id in asked {
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            let Some(entry) = self.computers.get_mut(&id) else { continue };
            if let Some(snapshot) = entry.machine.finish_hibernate(left) {
                self.save_snapshot(id, snapshot, stamp);
            }
        }
    }

    fn forget_computer(&mut self, id: u32) {
        if let Some(entry) = self.computers.remove(&id) {
            set_outputs(entry.dimension, entry.pos, [0; 6]);
        }
        self.turtles.remove(&id);
        self.turtle_views.remove(&id);
        self.turtle_sent.retain(|(_, computer), _| *computer != id);
        self.viewers.retain(|_, (computer, _)| *computer != id);
        self.devices.live.lock().unwrap().attached.remove(&id);
        self.devices.hub.disconnect(id);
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
    let mut guard = SERVER.lock().unwrap();
    if guard.is_none() {
        *guard = Some(Server::new(world?));
    }
    Some(f(guard.as_mut().unwrap()))
}

/// Commit a world data file before publishing the corresponding in-memory state.
fn write_world_file(path: &std::path::Path, data: &str) -> std::io::Result<()> {
    use std::io::Write;

    let pending = path.with_extension("pending");
    let mut file = std::fs::File::create(&pending)?;
    file.write_all(data.as_bytes())?;
    file.sync_all()?;
    std::fs::rename(pending, path)
}

/// [`write_world_file`] for bytes.
fn write_world_bytes(path: &std::path::Path, data: &[u8]) -> std::io::Result<()> {
    use std::io::Write;

    let pending = path.with_extension("pending");
    let mut file = std::fs::File::create(&pending)?;
    file.write_all(data)?;
    file.sync_all()?;
    std::fs::rename(pending, path)
}

/// Where a hibernating computer is saved: beside the computers' folders, not in one (its files are
/// its own, and a snapshot is the machine's).
fn snapshot_path(root: &std::path::Path, id: u32) -> PathBuf {
    root.join("hibernate").join(format!("{id}.bin"))
}

/// The snapshot to resume computer `id` from, if one was saved by this boot image. Taken: the file
/// goes, so a computer never resumes the same snapshot twice.
fn take_snapshot(root: &std::path::Path, id: u32, stamp: u64) -> Option<Snapshot> {
    let path = snapshot_path(root, id);
    let bytes = std::fs::read(&path).ok()?;
    let _ = std::fs::remove_file(&path);
    let snapshot = Snapshot::decode(&bytes)?;
    if snapshot.stamp != stamp {
        eprintln!("wasmcraft: computer {id} was saved by another version of wasmCraft; booting it");
        return None;
    }
    Some(snapshot)
}

fn read_next_id(root: &std::path::Path, counter: &str) -> Option<u32> {
    match std::fs::read_to_string(root.join(counter)) {
        Ok(data) => match data.trim().parse() {
            Ok(next) => Some(next),
            Err(err) => {
                eprintln!("wasmcraft: invalid {counter} in {}: {err}", root.display());
                None
            }
        },
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Some(0),
        Err(err) => {
            eprintln!("wasmcraft: cannot read {counter} in {}: {err}", root.display());
            None
        }
    }
}

fn allocate_id(root: &std::path::Path, counter: &str, next: &mut Option<u32>) -> Option<u32> {
    let id = (*next)?;
    let incremented = id.checked_add(1).filter(|&n| n <= i32::MAX as u32)?;
    if let Err(err) = write_world_file(&root.join(counter), &incremented.to_string()) {
        eprintln!("wasmcraft: cannot allocate {counter}: {err}");
        return None;
    }
    *next = Some(incremented);
    Some(id)
}

// Turtle bodies on disk: world/wasmcraft/turtle/<id>.txt, a line each for fuel, selected slot,
// facing, then one per filled slot.

fn turtle_path(root: &std::path::Path, id: u32) -> PathBuf {
    root.join("turtle").join(format!("{id}.txt"))
}

fn stack_record(stack: &Stack) -> Result<String, mod_api::NbtError> {
    use std::fmt::Write;

    let mut record = format!("{} {} {}", stack.item, stack.count, stack.max);
    if !stack.components.is_empty() {
        record.push(' ');
        for byte in mod_api::Tag::Compound(stack.components.clone()).to_network_bytes()? {
            let _ = write!(record, "{byte:02x}");
        }
    }
    Ok(record)
}

fn read_stack(fields: &[&str]) -> Option<Stack> {
    let [item, count, max, extra @ ..] = fields else { return None };
    let mut stack = Stack::new(item.to_string(), count.parse().ok()?, max.parse().ok()?);
    match extra {
        [] => {}
        [hex] if hex.is_ascii() && hex.len() % 2 == 0 => {
            let bytes = (0..hex.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&hex[i..i + 2], 16))
                .collect::<Result<Vec<_>, _>>().ok()?;
            match mod_api::Tag::from_network_bytes(&bytes, None).ok()? {
                (mod_api::Tag::Compound(components), used) if used == bytes.len() => stack.components = components,
                _ => return None,
            }
        }
        _ => return None,
    }
    Some(stack)
}

fn save_turtle(root: &std::path::Path, id: u32, t: &Turtle) -> Result<(), Box<dyn std::error::Error>> {
    let mut out = format!("fuel {}\nselected {}\nfacing {}\n", t.fuel, t.selected, t.facing.name());
    for (side, tool) in [("left", &t.left), ("right", &t.right)] {
        if let Some(s) = tool {
            out.push_str(&format!("{side} {}\n", stack_record(s)?));
        }
    }
    for (i, slot) in t.slots.iter().enumerate() {
        if let Some(s) = slot {
            out.push_str(&format!("slot {i} {}\n", stack_record(s)?));
        }
    }
    let path = turtle_path(root, id);
    if std::fs::read_to_string(&path).ok().as_deref() != Some(out.as_str()) {
        std::fs::create_dir_all(path.parent().unwrap())?;
        write_world_file(&path, &out)?;
    }
    Ok(())
}

fn load_turtle(root: &std::path::Path, id: u32, pos: [i32; 3], facing: Facing) -> Turtle {
    let mut t = Turtle::new(pos, facing);
    let Ok(text) = std::fs::read_to_string(turtle_path(root, id)) else {
        return t;
    };
    for line in text.lines() {
        let w: Vec<&str> = line.split_whitespace().collect();
        match w.as_slice() {
            ["fuel", n] => t.fuel = n.parse().unwrap_or(0),
            ["selected", n] => t.selected = n.parse::<usize>().unwrap_or(0).min(15),
            ["facing", f] => t.facing = Facing::from_name(f).unwrap_or(facing),
            ["left", fields @ ..] => t.left = read_stack(fields),
            ["right", fields @ ..] => t.right = read_stack(fields),
            ["slot", i, fields @ ..] => {
                if let Ok(i) = i.parse::<usize>()
                    && let Some(slot) = t.slots.get_mut(i)
                {
                    *slot = read_stack(fields);
                }
            }
            _ => {}
        }
    }
    t
}

fn to_facing(d: Direction) -> Facing {
    match d {
        Direction::North => Facing::North,
        Direction::East => Facing::East,
        Direction::West => Facing::West,
        _ => Facing::South,
    }
}

/// The way a turtle faces when a player places it: away from them, as in CC. Its block, like a
/// computer's, faces the player.
fn placed_facing(block_front: Direction) -> Facing {
    let toward_player = to_facing(block_front);
    toward_player.left().left()
}

fn to_direction(f: Facing) -> Direction {
    match f {
        Facing::North => Direction::North,
        Facing::East => Direction::East,
        Facing::West => Direction::West,
        Facing::South => Direction::South,
    }
}


// Redstone ---------------------------------------------------------------------------------------

/// Every computer's redstone outputs, by level and position, indexed by [`dir_index`]. Kept apart
/// from [`SERVER`] so a neighbour reading our signal while we update it never waits on that lock.
/// Keyed by level and position (`minecraft:overworld`, pos).
static OUTPUTS: Mutex<Option<HashMap<(&'static str, [i32; 3]), [u8; 6]>>> = Mutex::new(None);

pub const DIRS: [Direction; 6] = [
    Direction::Down,
    Direction::Up,
    Direction::North,
    Direction::South,
    Direction::West,
    Direction::East,
];

fn dir_index(d: Direction) -> usize {
    DIRS.iter().position(|&x| x == d).unwrap_or(0)
}

fn offset(pos: [i32; 3], d: Direction) -> [i32; 3] {
    let [x, y, z] = pos;
    match d {
        Direction::Down => [x, y - 1, z],
        Direction::Up => [x, y + 1, z],
        Direction::North => [x, y, z - 1],
        Direction::South => [x, y, z + 1],
        Direction::West => [x - 1, y, z],
        Direction::East => [x + 1, y, z],
    }
}

fn opposite(d: Direction) -> Direction {
    match d {
        Direction::Down => Direction::Up,
        Direction::Up => Direction::Down,
        Direction::North => Direction::South,
        Direction::South => Direction::North,
        Direction::West => Direction::East,
        Direction::East => Direction::West,
    }
}

/// The world direction of a CC side, for a computer whose front faces `front`. Left and right are the
/// computer's own, as if you stood behind it looking out of its screen.
fn side_dir(side: &str, front: Direction) -> Option<Direction> {
    let left_of = |d: Direction| match d {
        Direction::North => Direction::West,
        Direction::West => Direction::South,
        Direction::South => Direction::East,
        Direction::East => Direction::North,
        other => other,
    };
    Some(match side {
        "top" => Direction::Up,
        "bottom" => Direction::Down,
        "front" => front,
        "back" => opposite(front),
        "left" => left_of(front),
        "right" => opposite(left_of(front)),
        _ => return None,
    })
}

/// The power a computer gives on its `face` side: Horizon's `block_signal` names our own side, the one
/// touching the block that reads it (not vanilla's direction from the reader toward us).
pub fn output_signal(dimension: &'static str, pos: [i32; 3], face: Direction) -> i32 {
    let outputs = OUTPUTS.lock().unwrap();
    let side = dir_index(face);
    outputs
        .as_ref()
        .and_then(|o| o.get(&(dimension, pos)))
        .map_or(0, |o| i32::from(o[side]))
}

fn set_outputs(dimension: &'static str, pos: [i32; 3], new: [u8; 6]) -> bool {
    let mut outputs = OUTPUTS.lock().unwrap();
    let map = outputs.get_or_insert_with(HashMap::new);
    let old = map.get(&(dimension, pos)).copied().unwrap_or([0; 6]);
    if new == [0; 6] {
        map.remove(&(dimension, pos));
    } else {
        map.insert((dimension, pos), new);
    }
    old != new
}

fn facing(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Direction {
    let state = level
        .block_state(host, pos)
        .and_then(|s| host.block_state_string(s))
        .unwrap_or_default();
    match state.split("facing=").nth(1).and_then(|r| r.split([',', ']']).next()) {
        Some("north") => Direction::North,
        Some("east") => Direction::East,
        Some("west") => Direction::West,
        _ => Direction::South,
    }
}

/// The peripheral blocks on each side of a computer: (side, type).
fn scan_peripherals(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3], front: Direction) -> Vec<(&'static str, &'static str)> {
    let mut out = Vec::new();
    for side in SIDES {
        let Some(dir) = side_dir(side, front) else { continue };
        let block = level
            .block_state(host, offset(pos, dir))
            .and_then(|s| host.block_state_string(s))
            .unwrap_or_default();
        let id = block.split('[').next().unwrap_or("");
        if id == crate::WIRELESS_MODEM {
            out.push((side, "modem"));
        } else if id == crate::MONITOR {
            out.push((side, "monitor"));
        } else if id == crate::DISK_DRIVE {
            out.push((side, "drive"));
        }
    }
    out
}

fn read_inputs(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> [u8; 6] {
    let mut inputs = [0u8; 6];
    for (i, &d) in DIRS.iter().enumerate() {
        inputs[i] = level.signal(host, offset(pos, d), d).unwrap_or(0).clamp(0, 15) as u8;
    }
    inputs
}

/// What a computer block reaches in the world on the main thread, during its tick: a turtle's body
/// and the blocks around it, and the time of day. Everything else it reaches at once, from its own
/// thread, through [`GameDevices`].
struct BlockWorld<'a> {
    host: &'a mut dyn ServerHost,
    level: LevelRef,
    /// A turtle's body, for a turtle.
    turtle: Option<&'a mut Turtle>,
}

impl World for BlockWorld<'_> {
    fn completion_delay(&self, device: &str, method: &str) -> u64 {
        if device == "turtle" { crate::machine::turtle::action_ticks(method) } else { 0 }
    }

    fn call(&mut self, _: u32, device: &str, method: &str, args: &[Value]) -> Result<Vec<Value>, String> {
        match (device, self.turtle.as_deref_mut()) {
            ("turtle", Some(body)) => {
                let mut world = crate::turtle_world::GameTurtle { host: &mut *self.host, level: self.level };
                body.call(&mut world, method, args)
            }
            _ => Err(format!("No such device {device}")),
        }
    }

    /// Minecraft's day starts at 6:00 (tick 0), so 6000 ticks later is noon and 18000 is midnight.
    fn time_of_day(&mut self) -> Option<(f64, u32)> {
        let ticks = self.level.day_time(&*self.host)? + 6000;
        let day = u32::try_from(ticks.div_euclid(24000) + 1).unwrap_or(u32::MAX);
        Some((ticks.rem_euclid(24000) as f64 / 1000.0, day))
    }
}

/// What computers reach from their own threads, at once, as in CC: the network, and the monitors
/// and drives beside each computer as of its last tick.
#[derive(Default)]
pub struct GameDevices {
    hub: Hub,
    live: Mutex<Live>,
}

#[derive(Default)]
struct Live {
    monitors: Monitors,
    drives: HashMap<(&'static str, [i32; 3]), Drive>,
    /// Each computer's peripherals, as its last tick found them.
    attached: HashMap<u32, ComputerPeripherals>,
}

struct ComputerPeripherals {
    dimension: &'static str,
    peripherals: Vec<Peripheral>,
}

#[derive(Clone)]
struct Peripheral {
    side: &'static str,
    kind: Kind,
}

#[derive(Clone)]
enum Kind {
    Modem,
    /// A monitor block, and the screen it's part of (none until the block has ticked).
    Monitor(Option<Group>),
    /// A drive at `at`, with the name its disk is mounted under.
    Drive { at: [i32; 3], mount: Option<String> },
}

impl Kind {
    fn name(&self) -> &'static str {
        match self {
            Kind::Modem => "modem",
            Kind::Monitor(_) => "monitor",
            Kind::Drive { .. } => "drive",
        }
    }

    fn methods(&self) -> Vec<Value> {
        match self {
            Kind::Modem => Network::methods(),
            Kind::Monitor(_) => MONITOR_METHODS.iter().map(|m| Value::str(m)).collect(),
            Kind::Drive { .. } => DRIVE_METHODS.iter().map(|m| Value::str(m)).collect(),
        }
    }
}

impl Devices for GameDevices {
    fn call(&self, computer: u32, device: &str, method: &str, args: &[Value]) -> Option<Result<Vec<Value>, String>> {
        (device == "peripheral").then(|| self.peripheral(computer, method, args))
    }
}

impl GameDevices {
    fn peripheral(&self, id: u32, method: &str, args: &[Value]) -> Result<Vec<Value>, String> {
        let mut live = self.live.lock().unwrap();
        let Live { monitors, drives, attached } = &mut *live;
        let here = attached.get(&id);
        if method == "getNames" {
            let sides = here.into_iter().flat_map(|a| a.peripherals.iter().map(|p| Value::str(p.side)));
            return Ok(vec![Value::list(sides)]);
        }
        let name = args.first().and_then(Value::as_str).unwrap_or("");
        let Some((dimension, p)) = here.and_then(|a| a.peripherals.iter().find(|p| p.side == name).map(|p| (a.dimension, p.clone())))
        else {
            return Err(format!("No peripheral attached on {name}"));
        };
        match method {
            "getType" => return Ok(vec![Value::str(p.kind.name())]),
            "getMethods" => return Ok(vec![Value::list(p.kind.methods())]),
            "call" => {}
            _ => return Err(format!("No such method {method}")),
        }
        let m = args.get(1).and_then(Value::as_str).unwrap_or("");
        let rest = args.get(2..).unwrap_or_default();
        match p.kind {
            Kind::Modem => {
                drop(live);
                self.hub.modem_call(&ModemKey { computer: id, side: p.side.to_string() }, m, rest)
            }
            Kind::Monitor(group) => {
                let group = group.ok_or("No monitor attached")?;
                let (screen, mut resized) = monitors.screens.get(dimension, group);
                let out = match m {
                    "setTextScale" => {
                        let k = rest.first().and_then(Value::as_number).ok_or("bad argument #1 (number expected)")?;
                        if !(0.5..=5.0).contains(&k) || (k * 2.0).fract() != 0.0 {
                            return Err("Expected number in range 0.5-5".into());
                        }
                        screen.set_scale(k);
                        resized = true;
                        Ok(vec![])
                    }
                    "getTextScale" => Ok(vec![Value::Number(screen.text_scale)]),
                    _ => screen.term.call(m, rest),
                };
                drop(live);
                if resized {
                    self.hub.notify(id, vec![Value::str("monitor_resize"), Value::str(p.side)]);
                }
                out
            }
            Kind::Drive { at, mount } => {
                let drive = drives.get_mut(&(dimension, at)).ok_or("No drive attached")?;
                let disk = drive.disk.clone();
                Ok(match m {
                    "isDiskPresent" | "hasData" => vec![Value::Bool(disk.is_some())],
                    "getMountPath" => vec![mount.map_or(Value::Nil, Value::from)],
                    "getDiskID" => vec![disk.map_or(Value::Nil, |d| Value::from(d.0))],
                    "getDiskLabel" => vec![disk.and_then(|d| d.1).map_or(Value::Nil, Value::from)],
                    "setDiskLabel" => {
                        if disk.is_none() {
                            return Err("No disk in drive".into());
                        }
                        let label = rest.first().and_then(Value::as_str).map(|l| l.chars().take(32).collect::<String>());
                        drive.set_label = Some(label.filter(|l| !l.is_empty()));
                        vec![]
                    }
                    "ejectDisk" => {
                        drive.eject = disk.is_some();
                        vec![]
                    }
                    _ => return Err(format!("No such method {m}")),
                })
            }
        }
    }
}

const DRIVE_METHODS: &[&str] = &[
    "isDiskPresent", "hasData", "getMountPath", "getDiskID", "getDiskLabel", "setDiskLabel", "ejectDisk",
];

/// A disk drive: the disk in it (its ID and label), and what a computer asked of it, which the
/// drive's own tick does to the item.
#[derive(Default)]
pub struct Drive {
    pub disk: Option<(u32, Option<String>)>,
    set_label: Option<Option<String>>,
    eject: bool,
    last_seen: u64,
}

/// What a drive's tick should do to the disk in it.
#[derive(Default)]
pub struct DriveUpdate {
    /// Write this ID and label onto the disk item.
    pub write: Option<(u32, Option<String>)>,
    /// Take the disk out and drop it.
    pub eject: bool,
}

/// A disk drive's tick, with the disk in it (`Some(None)`: a floppy that has no ID yet).
pub fn tick_drive(host: &dyn ServerHost, pos: [i32; 3], disk: Option<(Option<u32>, Option<String>)>) -> DriveUpdate {
    let dimension = host.dimension();
    with(host, |s| {
        let tick = s.tick;
        let mut update = DriveUpdate::default();
        let disk = disk.and_then(|(id, label)| {
            let id = match id {
                Some(id) => id,
                None => {
                    let id = allocate_id(&s.root, "next_disk_id", &mut s.next_disk_id)?;
                    update.write = Some((id, label.clone()));
                    id
                }
            };
            Some((id, label))
        });
        let mut live = s.devices.live.lock().unwrap();
        let drive = live.drives.entry((dimension, pos)).or_default();
        drive.last_seen = tick;
        drive.disk = disk;
        if let (Some(label), Some((id, _))) = (drive.set_label.take(), drive.disk.clone()) {
            drive.disk = Some((id, label.clone()));
            update.write = Some((id, label));
        }
        if std::mem::take(&mut drive.eject) && drive.disk.is_some() {
            update.eject = true;
            drive.disk = None;
        }
        update
    })
    .unwrap_or_default()
}

/// The methods a monitor peripheral has: the terminal's, and its text scale.
const MONITOR_METHODS: &[&str] = &[
    "write", "blit", "clear", "clearLine", "scroll", "getCursorPos", "setCursorPos", "getCursorBlink",
    "setCursorBlink", "getSize", "isColour", "isColor", "getTextColour", "getTextColor", "setTextColour",
    "setTextColor", "getBackgroundColour", "getBackgroundColor", "setBackgroundColour", "setBackgroundColor",
    "getPaletteColour", "getPaletteColor", "setPaletteColour", "setPaletteColor", "getLine", "setTextScale",
    "getTextScale",
];

/// Every monitor block (by level: position, facing, tick last seen), the screens of their groups, and
/// the computers attached to each screen (by side), for their events.
#[derive(Default)]
pub struct Monitors {
    blocks: HashMap<&'static str, HashMap<[i32; 3], (Direction, u64)>>,
    pub screens: Screens,
    links: HashMap<monitor::Key, HashMap<u32, (&'static str, u64)>>,
    /// The screen version each player last got.
    sent: HashMap<(u128, monitor::Key), u64>,
}

impl Monitors {
    fn group(&self, dimension: &'static str, pos: [i32; 3]) -> Option<Group> {
        let blocks = self.blocks.get(dimension)?;
        let facing: HashMap<[i32; 3], Direction> = blocks.iter().map(|(p, (d, _))| (*p, *d)).collect();
        monitor::group_of(&facing, pos)
    }

    fn forget_old(&mut self, now: u64) {
        for blocks in self.blocks.values_mut() {
            blocks.retain(|_, (_, seen)| now.saturating_sub(*seen) <= FORGET_AFTER_TICKS);
        }
        let blocks = &self.blocks;
        self.screens
            .screens
            .retain(|(dim, origin), _| blocks.get(dim).is_some_and(|b| b.contains_key(origin)));
        for links in self.links.values_mut() {
            links.retain(|_, (_, seen)| now.saturating_sub(*seen) <= FORGET_AFTER_TICKS);
        }
    }
}

/// A monitor block's tick: it's here, facing this way.
pub fn tick_monitor(host: &dyn ServerHost, pos: [i32; 3]) {
    let dimension = host.dimension();
    let Some(level) = host.level(dimension) else { return };
    let front = facing(host, level, pos);
    with(host, |s| {
        let tick = s.tick;
        s.devices.live.lock().unwrap().monitors.blocks.entry(dimension).or_default().insert(pos, (front, tick));
    });
}

/// A player right-clicked a monitor at `hit` (world coordinates): the computers attached to its screen
/// get `monitor_touch` with the character there.
pub fn touch_monitor(host: &dyn ServerHost, pos: [i32; 3], hit: [f64; 3]) -> bool {
    let dimension = host.dimension();
    with(host, |s| {
        let mut live = s.devices.live.lock().unwrap();
        let Some(group) = live.monitors.group(dimension, pos) else { return false };
        let (screen, _) = live.monitors.screens.get(dimension, group);
        let o = group.origin.map(f64::from);
        // How far along the screen from its left edge, and down from its top, in blocks.
        let u = match group.front {
            Direction::North => o[0] + 1.0 - hit[0],
            Direction::South => hit[0] - o[0],
            Direction::East => o[2] + 1.0 - hit[2],
            _ => hit[2] - o[2],
        };
        let v = o[1] + 1.0 - hit[1];
        let (w, h) = screen.term.size();
        let cw = monitor::CELL_W * screen.text_scale;
        let ch = monitor::CELL_H * screen.text_scale;
        let x = (((u - monitor::BORDER) / cw).floor() as i64 + 1).clamp(1, w as i64);
        let y = (((v - monitor::BORDER) / ch).floor() as i64 + 1).clamp(1, h as i64);
        let links = live.monitors.links.get(&(dimension, group.origin)).cloned().unwrap_or_default();
        drop(live);
        for (id, (side, _)) in links {
            if let Some(e) = s.computers.get(&id) {
                e.machine.queue_event("monitor_touch", [Value::str(side), Value::from(x), Value::from(y)]);
            }
        }
        true
    })
    .unwrap_or(false)
}

/// The saved state a computer block entity keeps.
pub struct Saved {
    pub id: Option<u32>,
    pub on: bool,
    pub label: Option<String>,
    /// A turtle's 16 slots, as its block entity's container holds them.
    pub slots: Option<Vec<Option<Stack>>>,
    /// The turtle left this block this tick.
    pub moved: bool,
}

/// A computer or turtle block entity's tick: make sure it has an ID and a machine, run the machine one
/// tick, and say what to save.
pub fn tick_machine(host: &mut dyn ServerHost, pos: [i32; 3], saved: &Saved, turtle: bool) -> Option<Saved> {
    let dimension = host.dimension();
    let level = host.level(dimension)?;
    let block_front = facing(host, level, pos);
    let inputs = read_inputs(host, level, pos);
    let world_dir = host.world_dir();
    let result = with_world(world_dir, |s| {
        // A turtle's new block after a move carries on as the same computer, power and all.
        let mut adopted = false;
        let mut carrying_inventory = false;
        let mut adopted_label = None;
        let handover = s.moved.get(&(dimension, pos)).map(|(handover, _)| Arc::clone(handover));
        let id = match saved.id {
            Some(id) => id,
            None => match handover.as_deref() {
                Some(Handover { id: Some(id), label, carrying, .. }) => {
                    adopted = true;
                    carrying_inventory = *carrying;
                    adopted_label = label.clone();
                    *id
                }
                // A crafted turtle that comes with tools: a new computer, already equipped.
                Some(Handover { id: None, tools, .. }) => {
                    let id = allocate_id(&s.root, "next_id", &mut s.next_id)?;
                    let mut body = Turtle::new(pos, placed_facing(block_front));
                    let tool = |t: Option<String>| t.map(|item| Stack::new(item, 1, 1));
                    body.left = tool(tools.0.clone());
                    body.right = tool(tools.1.clone());
                    s.turtles.insert(id, Arc::new(Mutex::new(body)));
                    id
                }
                None => allocate_id(&s.root, "next_id", &mut s.next_id)?,
            },
        };
        if let Some(handover) = handover {
            if saved.id.is_none() {
                s.moved.retain(|_, (candidate, _)| !Arc::ptr_eq(candidate, &handover));
            } else {
                s.moved.remove(&(dimension, pos));
            }
        }
        if s.computers.get(&id).is_none_or(|entry| entry.dimension != dimension || entry.pos != pos)
            && let Some(displaced) = s.id_at(dimension, pos).filter(|old| *old != id)
        {
            s.forget_computer(displaced);
        }
        let tick = s.tick;
        let root = s.root.clone();
        let host_ref = s.host.clone();
        if turtle && !s.turtles.contains_key(&id) {
            let body = load_turtle(&root, id, pos, placed_facing(block_front));
            s.turtles.insert(id, Arc::new(Mutex::new(body)));
        }
        let body = s.turtles.get(&id).cloned();
        let mut front = block_front;
        let mut modem_sides = Vec::new();
        if let Some(body) = &body {
            let mut body = body.lock().unwrap();
            body.pos = pos;
            // A turtle a player just placed again (from its item) faces away from them.
            if turtle && adopted && !carrying_inventory {
                body.facing = placed_facing(block_front);
            }
            // The container is where the turtle's items live (players and hoppers change it); a turtle
            // that just moved brings its items to its new, empty block.
            if let (Some(slots), false) = (saved.slots.as_ref(), carrying_inventory) {
                for (i, slot) in body.slots.iter_mut().enumerate() {
                    *slot = slots.get(i).cloned().flatten();
                }
            }
            if turtle {
                front = to_direction(body.facing);
            }
            // A turtle's equipped modem is a peripheral on its side, in place of any block there.
            for side in ["left", "right"] {
                if body.equipped(side).is_some_and(|t| t.item == crate::WIRELESS_MODEM) {
                    modem_sides.push(side);
                }
            }
        }
        let mut found = scan_peripherals(&*host, level, pos, front);
        found.retain(|(side, _)| !modem_sides.contains(side));
        found.extend(modem_sides.iter().map(|side| (*side, "modem")));

        // What it reaches from its own thread: monitors (which hear its touches and resizes), drives
        // (their disks mounted as disk, disk2...: in side order, as CC names them) and modems.
        let mut mounts = Vec::new();
        let mut disks_now = HashMap::new();
        let mut peripherals = Vec::new();
        {
            let mut live = s.devices.live.lock().unwrap();
            for (side, kind) in &found {
                let Some(dir) = side_dir(side, front) else { continue };
                let at = offset(pos, dir);
                let kind = match *kind {
                    "modem" => Kind::Modem,
                    "monitor" => {
                        let group = live.monitors.group(dimension, at);
                        if let Some(group) = group {
                            live.monitors.links.entry((dimension, group.origin)).or_default().insert(id, (side, tick));
                        }
                        Kind::Monitor(group)
                    }
                    "drive" => {
                        let mount = match live.drives.get(&(dimension, at)) {
                            Some(Drive { disk: Some((disk, _)), .. }) => {
                                let name = if mounts.is_empty() { "disk".to_string() } else { format!("disk{}", mounts.len() + 1) };
                                mounts.push(crate::machine::fs::Mount {
                                    name: name.clone(),
                                    root: root.join("disk").join(disk.to_string()),
                                    capacity: crate::machine::fs::DISK_CAPACITY,
                                });
                                disks_now.insert(*side, *disk);
                                Some(name)
                            }
                            _ => None,
                        };
                        Kind::Drive { at, mount }
                    }
                    _ => continue,
                };
                peripherals.push(Peripheral { side, kind });
            }
            live.attached.insert(id, ComputerPeripherals { dimension, peripherals });
        }
        // Modems attach where they are this tick and leave when they're gone.
        let centre = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + 0.5];
        s.devices.hub.with_network(|network| {
            for side in SIDES {
                let key = ModemKey { computer: id, side: side.to_string() };
                if found.iter().any(|(s, k)| *s == side && *k == "modem") {
                    network.attach(key, dimension, centre, Reach::Range(WIRELESS_RANGE));
                } else if network.has(&key) {
                    network.detach(&key);
                }
            }
        });
        // Redstone by the computer's own sides, which turn with a turtle.
        let by_side = |front: Direction| SIDES.map(|side| side_dir(side, front).map_or(0, dir_index));
        let side_inputs = by_side(front).map(|d| inputs[d]);

        let devices = Arc::clone(&s.devices);
        let Server { computers, moved, turtle_views, .. } = s;
        let entry = computers.entry(id).or_insert_with(|| {
            let mut config = MachineConfig::new(id, root.join("computer").join(id.to_string()));
            config.label = saved.label.clone();
            config.turtle = turtle;
            if turtle {
                config.term_size = crate::machine::terminal::TURTLE_SIZE;
            }
            // Everything it reaches is in place before it boots.
            let mut machine = Machine::new(&host_ref, config);
            machine.set_devices(devices.clone());
            machine.set_turtle(body.clone());
            machine.set_redstone_inputs(side_inputs);
            devices.hub.connect(id, machine.events());
            // A computer that was running when its chunk unloaded (or the server stopped) carries on.
            // One placed again from its item was broken, which shuts a computer down, as in CC.
            let snapshot = take_snapshot(&root, id, host_ref.stamp());
            if let Some(snapshot) = snapshot.filter(|_| saved.on && saved.id.is_some() && !adopted) {
                devices.hub.with_network(|n| n.park(id, &snapshot.channels));
                machine.set_resume(snapshot);
            }
            if saved.on {
                machine.turn_on();
            }
            Entry {
                machine,
                pos,
                dimension,
                last_seen: tick,
                last_saved_on: Some(saved.on),
                last_inputs: side_inputs,
                last_disks: HashMap::new(),
                checkpoint: None,
            }
        });
        entry.pos = pos;
        entry.dimension = dimension;
        entry.last_seen = tick;
        entry.machine.set_turtle(body.clone());
        if adopted_label.is_some() {
            entry.machine.set_label(adopted_label);
        }
        if !adopted && entry.last_saved_on.is_some_and(|was| was != saved.on) {
            if saved.on {
                entry.machine.turn_on();
            } else {
                entry.machine.shutdown();
            }
        }
        entry.machine.set_redstone_inputs(side_inputs);
        if side_inputs != entry.last_inputs {
            entry.last_inputs = side_inputs;
            entry.machine.queue_event("redstone", []);
        }
        entry.machine.set_mounts(mounts);
        for (side, disk) in &disks_now {
            if entry.last_disks.get(side) != Some(disk) {
                entry.machine.queue_event("disk", [Value::str(side)]);
            }
        }
        for side in entry.last_disks.keys() {
            if !disks_now.contains_key(side) {
                entry.machine.queue_event("disk_eject", [Value::str(side)]);
            }
        }
        entry.last_disks = disks_now;
        {
            let mut guard = body.as_ref().map(|b| b.lock().unwrap());
            let mut world = BlockWorld { host: &mut *host, level, turtle: guard.as_deref_mut() };
            entry.machine.tick(&mut world);
        }
        let mut front_after = front;
        let mut slots = None;
        let mut moved_away = false;
        // A turtle that moved: its new block takes this ID, and it's at its new place from now on.
        if let Some(body) = &body {
            let body = body.lock().unwrap();
            if turtle {
                front_after = to_direction(body.facing);
            }
            if body.pos != pos {
                moved.insert((dimension, body.pos), (Arc::new(Handover { id: Some(id), carrying: true, ..Handover::default() }), tick));
                entry.pos = body.pos;
                moved_away = true;
            }
            // Its block shows the way it faces.
            let want = format!("{}[facing={}]", crate::TURTLE, body.facing.name());
            let shown = level.block_state(&*host, body.pos).and_then(|st| host.block_state_string(st));
            if shown.as_deref().is_some_and(|s| s.starts_with(crate::TURTLE) && s != want)
                && let Some(state) = host.block_state_id(&want)
            {
                let _ = level.set_block(host, body.pos, state, mod_api::BlockUpdateFlags::CLIENTS);
            }
            if let Err(err) = save_turtle(&root, id, &body) {
                eprintln!("wasmcraft: cannot save turtle {id}: {err}");
            }
            let name = |t: &Option<Stack>| t.as_ref().map(|t| t.item.clone()).unwrap_or_default();
            let facing = to_direction(body.facing);
            let (left, right) = (name(&body.left), name(&body.right));
            let changed = turtle_views.get(&id).is_none_or(|(v, _)| {
                v.dimension != dimension || v.pos.iter().map(|c| c.0).ne(body.pos) || v.facing.0 != dir_index(facing) as i32 || v.left != left || v.right != right
            });
            if changed {
                let old = turtle_views.get(&id).map(|(v, n)| (v.clone(), *n));
                let (from, turned_from) = match &old {
                    Some((v, _)) if v.dimension == dimension => {
                        let was: Vec<i32> = v.pos.iter().map(|c| c.0).collect();
                        let moved = was.len() == 3 && was != body.pos;
                        let from = if moved { (0..3).map(|i| VarInt(was[i] - body.pos[i])).collect() } else { vec![] };
                        let turned = if v.facing.0 != dir_index(facing) as i32 { v.facing.0 } else { -1 };
                        (from, turned)
                    }
                    _ => (vec![], -1),
                };
                let view = protocol::TurtleView {
                    computer: VarInt(id as i32),
                    dimension: dimension.to_string(),
                    pos: body.pos.iter().map(|c| VarInt(*c)).collect(),
                    facing: VarInt(dir_index(facing) as i32),
                    left,
                    right,
                    from,
                    turned_from: VarInt(turned_from),
                };
                let version = old.map_or(1, |(_, n)| n + 1);
                turtle_views.insert(id, (view, version));
            }
            slots = Some(body.slots.to_vec());
        }
        // A computer that's off gives no power, as in CC.
        let mut outputs = [0u8; 6];
        for (side, level) in by_side(front_after).into_iter().zip(entry.machine.redstone_outputs()) {
            outputs[side] = level;
        }
        let on = entry.machine.is_on();
        let destination = entry.pos;
        entry.last_saved_on = Some(on);
        let label = entry.machine.label();
        Some((Saved { id: Some(id), on, label, slots, moved: moved_away }, outputs, destination))
    });
    let (saved, outputs, destination) = result.flatten()?;
    if destination != pos {
        set_outputs(dimension, pos, [0; 6]);
    }
    if set_outputs(dimension, destination, outputs)
        && let Some(state) = level.block_state(&*host, destination)
    {
        let _ = level.update_neighbors(host, destination, state, NeighbourUpdate::Neighbours);
    }
    Some(saved)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_stack_records_preserve_components_and_read_old_saves() {
        let mut written = Stack::new("minecraft:diamond_pickaxe".into(), 1, 1);
        let legacy = stack_record(&written).unwrap();
        assert_eq!(read_stack(&legacy.split_whitespace().collect::<Vec<_>>()), Some(written.clone()));

        written.components.insert("minecraft:damage".into(), mod_api::Tag::Int(15));
        let record = stack_record(&written).unwrap();
        assert_eq!(read_stack(&record.split_whitespace().collect::<Vec<_>>()), Some(written));
    }

    #[test]
    fn sides_follow_the_computers_facing() {
        assert_eq!(side_dir("front", Direction::North), Some(Direction::North));
        assert_eq!(side_dir("back", Direction::North), Some(Direction::South));
        assert_eq!(side_dir("left", Direction::North), Some(Direction::West));
        assert_eq!(side_dir("right", Direction::North), Some(Direction::East));
        assert_eq!(side_dir("left", Direction::East), Some(Direction::North));
        assert_eq!(side_dir("top", Direction::West), Some(Direction::Up));
        assert_eq!(side_dir("middle", Direction::West), None);
    }

    #[test]
    fn a_neighbour_reads_the_side_facing_it() {
        let pos = [5, 6, 7];
        let mut out = [0u8; 6];
        out[dir_index(Direction::East)] = 9;
        set_outputs("minecraft:overworld", pos, out);
        // Another level at the same coordinates has its own outputs.
        assert_eq!(output_signal("minecraft:the_nether", pos, Direction::East), 0);
        // A wire east of the computer reads our east face.
        assert_eq!(output_signal("minecraft:overworld", pos, Direction::East), 9);
        assert_eq!(output_signal("minecraft:overworld", pos, Direction::West), 0);
        set_outputs("minecraft:overworld", pos, [0; 6]);
    }
}

/// A player right-clicked a computer: turn it on and open its terminal for them. For a turtle
/// (`menu`), the terminal goes inside the container menu the game opens next.
pub fn use_computer(host: &mut dyn ServerHost, pos: [i32; 3], player: u128, menu: bool) -> bool {
    let opened = with(host, |s| {
        let id = s.id_at(host.dimension(), pos)?;
        let entry = s.computers.get_mut(&id)?;
        if !entry.machine.is_on() {
            entry.machine.turn_on();
        }
        let title = entry
            .machine
            .label()
            .unwrap_or_else(|| format!("Computer #{id}"));
        s.viewers.insert(player, (id, None));
        Some((id, title))
    })
    .flatten();
    let Some((id, title)) = opened else {
        return false;
    };
    crate::send_open(
        host,
        player,
        &protocol::Open {
            computer: VarInt(id as i32),
            title,
            menu: VarInt(i32::from(menu)),
        },
    );
    true
}

/// A player's input at a terminal.
pub fn input(host: &dyn ServerHost, player: u128, input: &protocol::Input) {
    with(host, |s| {
        let id = input.computer.0 as u32;
        if input.kind.0 == protocol::kind::CLOSE {
            s.viewers.remove(&player);
            return;
        }
        // Only the player who has this terminal open may type into it.
        if s.viewers.get(&player).map(|v| v.0) != Some(id) {
            return;
        }
        let Some(entry) = s.computers.get_mut(&id) else {
            return;
        };
        if tracing() && s.trace.is_none() {
            s.trace = Some(std::time::Instant::now());
        }
        let m = &mut entry.machine;
        use protocol::kind::*;
        match input.kind.0 {
            KEY | KEY_REPEAT => m.queue_event(
                "key",
                [Value::from(input.code.0), Value::Bool(input.kind.0 == KEY_REPEAT)],
            ),
            KEY_UP => m.queue_event("key_up", [Value::from(input.code.0)]),
            CHAR => {
                // The terminal's character set is 8-bit: printable Latin-1 only.
                if let Some(c) = input.text.chars().next().filter(|c| (' '..='\u{ff}').contains(c) && *c != '\u{7f}') {
                    m.queue_event("char", [Value::String(vec![c as u32 as u8])]);
                }
            }
            PASTE => {
                let text: Vec<u8> = input
                    .text
                    .chars()
                    .filter(|c| (' '..='\u{ff}').contains(c))
                    .take(512)
                    .map(|c| c as u32 as u8)
                    .collect();
                if !text.is_empty() {
                    m.queue_event("paste", [Value::String(text)]);
                }
            }
            TERMINATE => m.queue_event("terminate", []),
            REBOOT => m.reboot(),
            SHUTDOWN => m.shutdown(),
            _ => {}
        }
    });
}

/// Once per server tick: advance every machine's interruption clock, forget unloaded computers, and
/// send changed terminals to the players looking at them.
pub fn server_tick(host: &mut dyn ServerHost) {
    let frames = with(host, |s| {
        s.host.tick();
        s.tick += 1;
        let now = s.tick;
        // Handovers nobody took within two seconds (the other candidate spot of a placement).
        s.moved.retain(|_, (_, at)| now.saturating_sub(*at) <= 40);
        {
            let mut live = s.devices.live.lock().unwrap();
            live.monitors.forget_old(now);
            live.drives.retain(|_, d| now.saturating_sub(d.last_seen) <= FORGET_AFTER_TICKS);
        }
        let gone: Vec<u32> = s
            .computers
            .iter()
            .filter(|(_, e)| now.saturating_sub(e.last_seen) > FORGET_AFTER_TICKS)
            .map(|(id, _)| *id)
            .collect();
        for id in gone {
            // Unloaded, not broken: save it to carry on when its chunk loads again.
            if !s.broken.remove(&id) {
                s.hibernate_computer(id, Hibernate::Freeze, HIBERNATE_WAIT);
            }
            s.forget_computer(id);
        }
        s.broken.retain(|id| s.computers.contains_key(id));
        // Every few minutes each running computer is saved as a backstop against a crash (spread out
        // over the interval by ID); a saved snapshot from before a reboot or shutdown goes.
        let due: Vec<u32> = s
            .computers
            .iter()
            .filter(|(id, e)| e.machine.is_on() && (now + u64::from(**id) * 7919) % CHECKPOINT_TICKS == 0)
            .map(|(id, _)| *id)
            .collect();
        for id in due {
            s.hibernate_computer(id, Hibernate::Checkpoint, Duration::from_millis(50));
        }
        let root = s.root.clone();
        for (id, e) in s.computers.iter_mut() {
            if e.checkpoint.is_some_and(|boots| !e.machine.is_on() || boots != e.machine.boots()) {
                let _ = std::fs::remove_file(snapshot_path(&root, *id));
                e.checkpoint = None;
            }
        }
        let mut frames = Vec::new();
        for (player, (id, sent)) in s.viewers.iter_mut() {
            let Some(entry) = s.computers.get(id) else {
                continue;
            };
            let term = entry.machine.terminal();
            if *sent == Some(term.version()) {
                continue;
            }
            *sent = Some(term.version());
            frames.push((*player, frame(*id, &term, entry.machine.is_on())));
        }
        if !frames.is_empty()
            && let Some(at) = s.trace.take()
        {
            eprintln!("wasmcraft: input to frame {:.1} ms", at.elapsed().as_secs_f64() * 1000.0);
        }
        frames
    });
    for (player, frame) in frames.unwrap_or_default() {
        crate::send_frame(host, player, &frame);
    }
    sync_monitors(host);
}

/// Send each screen to the players within 64 blocks who don't have its latest.
fn sync_monitors(host: &mut dyn ServerHost) {
    let players: Vec<_> = host
        .players()
        .server_players()
        .into_iter()
        .filter_map(|p| {
            let at = p.entity().position(&*host)?;
            let level = p.level(&*host)?;
            Some((p, p.uuid(), at, level))
        })
        .collect();
    let turtle_sends = with(&*host, |s| {
        let mut sends = Vec::new();
        for (id, (view, version)) in &s.turtle_views {
            let Some(level) = host.level(&view.dimension) else { continue };
            let o: Vec<f64> = view.pos.iter().map(|c| f64::from(c.0)).collect();
            for (player, uuid, at, plevel) in &players {
                let near = *plevel == level
                    && (at[0] - o[0]).powi(2) + (at[1] - o[1]).powi(2) + (at[2] - o[2]).powi(2) < 64.0 * 64.0;
                if near && s.turtle_sent.get(&(*uuid, *id)) != Some(version) {
                    s.turtle_sent.insert((*uuid, *id), *version);
                    sends.push((*player, view.clone()));
                }
            }
        }
        sends
    });
    for (player, view) in turtle_sends.unwrap_or_default() {
        crate::send_turtle(host, player, &view);
    }
    let sends = with(&*host, |s| {
        let mut sends = Vec::new();
        let mut live = s.devices.live.lock().unwrap();
        let monitors = &mut live.monitors;
        for ((dim, origin), screen) in &monitors.screens.screens {
            let Some(level) = host.level(dim) else { continue };
            let version = screen.version();
            let o = origin.map(f64::from);
            for (player, uuid, at, plevel) in &players {
                let near = *plevel == level
                    && (at[0] - o[0]).powi(2) + (at[1] - o[1]).powi(2) + (at[2] - o[2]).powi(2) < 64.0 * 64.0;
                let key = (*uuid, (*dim, *origin));
                if near && monitors.sent.get(&key) != Some(&version) {
                    monitors.sent.insert(key, version);
                    sends.push((*player, monitor_frame(dim, screen)));
                }
            }
        }
        sends
    });
    for (player, frame) in sends.unwrap_or_default() {
        crate::send_monitor(host, player, &frame);
    }
}

fn monitor_frame(dim: &str, screen: &monitor::Screen) -> protocol::MonitorFrame {
    let g = screen.group;
    protocol::MonitorFrame {
        dimension: dim.to_string(),
        origin: g.origin.iter().map(|c| VarInt(*c)).collect(),
        width: VarInt(g.w),
        height: VarInt(g.h),
        front: VarInt(dir_index(g.front) as i32),
        scale_halves: VarInt((screen.text_scale * 2.0).round() as i32),
        frame: frame(0, &screen.term, true),
    }
}

/// What a broken computer or turtle at `pos` takes with it as an item: its ID and label. As in CC, a
/// computer keeps its ID (and so its files) only when it's labelled; a turtle always does, so its fuel
/// and tools come back with it.
/// The computer at `pos` was broken (it drops as an item): it shuts down when it goes, and isn't saved
/// to carry on, as an unloaded one is.
pub fn broken(dimension: &str, pos: [i32; 3]) {
    if let Ok(mut guard) = SERVER.try_lock()
        && let Some(s) = guard.as_mut()
        && let Some(id) = s.id_at(dimension, pos)
    {
        s.broken.insert(id);
    }
}

pub fn drop_data(dimension: &str, pos: [i32; 3]) -> Option<(u32, Option<String>)> {
    let guard = SERVER.try_lock().ok()?;
    let s = guard.as_ref()?;
    let id = s.id_at(dimension, pos)?;
    let label = s.computers.get(&id)?.machine.label();
    let turtle = s.turtles.contains_key(&id);
    (turtle || label.is_some()).then_some((id, label))
}

/// What a new block entity takes over: a computer's ID and label (a moved turtle, a placed item that
/// remembers one), or only the tools a crafted turtle comes with.
#[derive(Clone, Debug, Default)]
pub struct Handover {
    pub id: Option<u32>,
    pub label: Option<String>,
    pub tools: (Option<String>, Option<String>),
    pub carrying: bool,
}

/// A remembered or pre-equipped item is about to be placed at `pos`.
pub fn expect_placed(host: &dyn ServerHost, dimension: &'static str, positions: [[i32; 3]; 2], handover: Handover) {
    let handover = Arc::new(handover);
    with(host, |s| {
        for pos in positions {
            s.moved.insert((dimension, pos), (Arc::clone(&handover), s.tick));
        }
    });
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

fn frame(id: u32, t: &crate::machine::terminal::Terminal, on: bool) -> Frame {
    let (w, h) = t.size();
    let hex = |row: &[u8]| -> String { row.iter().map(|&c| b"0123456789abcdef"[c as usize & 15] as char).collect() };
    let (cx, cy) = t.cursor();
    Frame {
        computer: VarInt(id as i32),
        width: VarInt(w as i32),
        height: VarInt(h as i32),
        text: (0..h).map(|y| t.line(y).iter().map(|&b| b as char).collect()).collect(),
        fg: (0..h).map(|y| hex(t.line_fg(y))).collect(),
        bg: (0..h).map(|y| hex(t.line_bg(y))).collect(),
        cursor_x: VarInt(cx),
        cursor_y: VarInt(cy),
        blink: VarInt(i32::from(t.blink())),
        palette: t.palette().iter().map(|&c| VarInt(c as i32)).collect(),
        on: VarInt(i32::from(on)),
        graphics: t.graphics().cloned(),
    }
}
