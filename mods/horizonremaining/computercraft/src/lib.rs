//! CC: Tweaked for Horizon — the computer block family, its block entity, the terminal it draws
//! and the four `/computercraft` usages.
//!
//! CC: Tweaked's computer is a Lua 5.2 machine (`data/computercraft/lua/bios.lua` and a ROM
//! of 104 files). The port runs a documented **subset**, kept in [`runtime`] with its tests;
//! [`commands`] owns the command surface and the JSON readout, [`family`] the three blocks that
//! are computers, [`screen`] the geometry of the drawn terminal. This file is the glue: one
//! `BlockEntityPart` for the computers and one `impl Hooks` for the registration and the
//! commands.
//!
//! What each part of the old bundle became, and what the pinned API cannot express, is in
//! `notes.md` §"Migration to the SDK format".
use std::sync::{Mutex, OnceLock};

use mod_api::{
    BlockEntityEvent, BlockEntityPart, BlockEntitySubmitEvent, BlockEntityTickEvent,
    BlockEntityTicksEvent, BlockEntityUpdateTagEvent, BlockPart, BlockState, Capability,
    ClientHost, Command, CommandArgumentValue, Compound, Direction, Flow, Hooks, LevelHost,
    LevelRef, LevelSide, PayloadId, Registrar, RegistrationContext, RunModCommandEvent, ServerHost,
    StateForPlacementEvent, Tag, Text, ToClient,
};

pub mod clock;
pub mod commands;
pub mod drive;
pub mod events;
pub mod family;
pub mod modem;
pub mod modem_net;
pub mod monitor;
pub mod peripheral;
pub mod printer;
pub mod rednet;
pub mod relay;
pub mod runtime;
pub mod screen;
pub mod speaker;
pub mod timers;

/// The computer's block entity's type, declared in code: the client sees this id, as it did
/// upstream. One type covers the whole family (`family::PATHS`).
pub const ENTITY: &str = "computercraft:computer";
/// The program a fresh computer runs: there is no ROM in this slice, so it reports the
/// version the ROM's `os.version()` answers and how to load one
/// (`data/computercraft/lua/bios.lua:38-40`).
const DEFAULT_PROGRAM: &str =
    "print(\"CraftOS 1.9\") print(\"no ROM: see\") print(\"/computercraft\")";
/// The terminal's ink: vanilla's sign-text grey, 0xRRGGBB (the API's text colour).
const TERMINAL_INK: u32 = 0x00d8_d8d8;

/// The registered clientbound channel a modem packet travels on (play, version `"1"`).
pub const MODEM_CHANNEL: &str = "computercraft:modem";

/// The modem token, kept from registration so a transmitter can send on it.
static MODEM_DOWNLINK: OnceLock<ToClient<modem_net::ModemPacket>> = OnceLock::new();

/// Every receiver the last `modemsend` found, kept so a later command could read it back.
fn last_send() -> &'static Mutex<Vec<[i32; 3]>> {
    static LAST: OnceLock<Mutex<Vec<[i32; 3]>>> = OnceLock::new();
    LAST.get_or_init(|| Mutex::new(Vec::new()))
}

/// What a computer keeps in its saved compound: the program, the terminal it printed and
/// the two flags the tick and the commands act on.
#[derive(Debug, Clone, PartialEq)]
struct Computer {
    program: String,
    buffer: Vec<String>,
    running: bool,
    powered: bool,
    /// The events a modem packet delivered to this program, in arrival order. Kept whole
    /// for the program invocation: a resume replays the chunk over this prefix.
    events: Vec<events::Event>,
    /// The filter a suspended program is waiting on (`Some(None)` waits for any event), or
    /// `None` when it is not suspended.
    waiting: Option<Option<String>>,
    /// Where the suspended scan stopped: a matching event at or after here resumes it.
    wait_cursor: usize,
    /// A timed wait's own timer id (`rednet.receive`/`lookup` with a timeout):
    /// the run also resumes when that timer's event arrives.
    wait_timer: Option<i64>,
    /// This computer's persistent rednet id ([`os.getComputerID`]), allocated
    /// once from the world counter file and kept in the saved compound, so it
    /// survives a relaunch. `None` until its first powered tick allocates one.
    id: Option<i64>,
    /// The sides rednet is open on, as the program named them (`rednet.open`).
    rednet_open: Vec<String>,
    /// The (protocol, hostname) pairs this computer hosts (`rednet.host`).
    rednet_hosts: Vec<(String, String)>,
    /// Dedup keys of rednet sends this computer already made, so a replayed
    /// run does not deliver the same send twice.
    rednet_sent: Vec<String>,
    /// This invocation's timers and alarms ([`timers::Timers`]): pending
    /// remainders in ticks, started/cancelled ids for replay, next ids.
    timers: timers::Timers,
    /// The recorded clock state (slice 31): the powered tick counter and
    /// the call-order samples `os.clock` and the ingame clock reads replay
    /// from.
    clock: clock::Clock,
    /// `os.queueEvent` calls recorded this invocation, by call order.
    queued: events::Queued,
    /// This computer's label (`os.getComputerLabel`/`setComputerLabel`),
    /// persisted across invocations like the artefact's.
    label: Option<String>,
    /// The invocation snapshot of the monitors this program touched
    /// (slice 35): each monitor's state as its first touch this
    /// invocation found it, keyed by block position. A suspended pass
    /// replays from these copies, so a monitor write re-derives exactly
    /// once; cleared when the invocation ends.
    monitor_snapshot: Vec<([i32; 3], monitor::MonitorState)>,
}

impl Computer {
    /// A freshly placed computer: the boot program, an empty terminal, powered on.
    fn fresh() -> Self {
        Self {
            program: DEFAULT_PROGRAM.to_owned(),
            buffer: Vec::new(),
            running: false,
            powered: true,
            events: Vec::new(),
            waiting: None,
            wait_cursor: 0,
            wait_timer: None,
            id: None,
            rednet_open: Vec::new(),
            rednet_hosts: Vec::new(),
            rednet_sent: Vec::new(),
            timers: timers::Timers::default(),
            clock: clock::Clock::default(),
            queued: events::Queued::default(),
            label: None,
            monitor_snapshot: Vec::new(),
        }
    }

    /// The computer in `nbt`, with the defaults for anything a saved computer lacks (an
    /// older save, or a client's copy before the first tag arrives).
    fn read(nbt: &Compound) -> Self {
        let program = match nbt.get(&"Program".into()) {
            Some(Tag::String(text)) => text.to_string_lossy(),
            _ => DEFAULT_PROGRAM.to_owned(),
        };
        let buffer = match nbt.get(&"Buffer".into()) {
            Some(Tag::List(entries)) => entries
                .iter()
                .filter_map(|entry| match entry {
                    Tag::String(text) => Some(text.to_string_lossy()),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        };
        let flag = |name: &str, default: bool| match nbt.get(&name.into()) {
            Some(Tag::Byte(value)) => *value != 0,
            _ => default,
        };
        let events = match nbt.get(&"Events".into()) {
            Some(Tag::List(entries)) => entries.iter().filter_map(decode_event).collect(),
            _ => Vec::new(),
        };
        let waiting = match nbt.get(&"Waiting".into()) {
            Some(Tag::Byte(1)) => Some(None),
            Some(Tag::Byte(2)) => Some(Some(match nbt.get(&"WaitFilter".into()) {
                Some(Tag::String(text)) => text.to_string_lossy(),
                _ => String::new(),
            })),
            _ => None,
        };
        let wait_cursor = match nbt.get(&"WaitCursor".into()) {
            Some(Tag::Int(value)) => (*value).max(0) as usize,
            _ => 0,
        };
        let wait_timer = match nbt.get(&"WaitTimer".into()) {
            Some(Tag::Int(value)) if *value >= 0 => Some(i64::from(*value)),
            _ => None,
        };
        let id = match nbt.get(&"ComputerId".into()) {
            Some(Tag::Int(value)) if *value >= 0 => Some(i64::from(*value)),
            _ => None,
        };
        let string_list = |name: &str| match nbt.get(&name.into()) {
            Some(Tag::List(entries)) => entries
                .iter()
                .filter_map(|entry| match entry {
                    Tag::String(text) => Some(text.to_string_lossy()),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        };
        let rednet_hosts = match nbt.get(&"RednetHosts".into()) {
            Some(Tag::List(entries)) => entries
                .iter()
                .filter_map(|entry| {
                    let Tag::Compound(saved) = entry else {
                        return None;
                    };
                    let text = |name: &str| match saved.get(&name.into()) {
                        Some(Tag::String(value)) => Some(value.to_string_lossy()),
                        _ => None,
                    };
                    Some((text("P")?, text("S")?))
                })
                .collect(),
            _ => Vec::new(),
        };
        let int_list = |name: &str| match nbt.get(&name.into()) {
            Some(Tag::List(entries)) => entries
                .iter()
                .filter_map(|entry| match entry {
                    Tag::Int(value) => Some(i64::from(*value)),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        };
        let mut timers = timers::Timers::default();
        timers.pending = match nbt.get(&"TimersPending".into()) {
            Some(Tag::List(entries)) => entries
                .iter()
                .filter_map(|entry| {
                    let Tag::Compound(saved) = entry else {
                        return None;
                    };
                    let id = match saved.get(&"I".into()) {
                        Some(Tag::Int(value)) => i64::from(*value),
                        _ => return None,
                    };
                    let left = match saved.get(&"L".into()) {
                        Some(Tag::Long(value)) => (*value).max(0),
                        _ => return None,
                    };
                    let alarm = matches!(saved.get(&"A".into()), Some(Tag::Byte(1)));
                    #[allow(clippy::cast_sign_loss)]
                    Some(timers::Pending {
                        id,
                        left: left as u64,
                        alarm,
                    })
                })
                .collect(),
            _ => Vec::new(),
        };
        timers.started = int_list("TimersStarted");
        timers.cancelled = int_list("TimersCancelled");
        timers.next_timer = match nbt.get(&"TimersNext".into()) {
            Some(Tag::Int(value)) => i64::from(*value).max(0),
            _ => 0,
        };
        timers.alarms_started = int_list("AlarmsStarted");
        timers.alarms_cancelled = int_list("AlarmsCancelled");
        timers.next_alarm = match nbt.get(&"AlarmsNext".into()) {
            Some(Tag::Int(value)) => i64::from(*value).max(0),
            _ => 0,
        };
        let long_list = |name: &str| match nbt.get(&name.into()) {
            Some(Tag::List(entries)) => entries
                .iter()
                .filter_map(|entry| match entry {
                    Tag::Long(value) => Some(*value),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        };
        let mut clock = clock::Clock::default();
        clock.ticks = match nbt.get(&"ClockTicks".into()) {
            Some(Tag::Long(value)) => (*value).max(0),
            _ => 0,
        };
        clock.clock_samples = long_list("ClockSamples");
        clock.day_samples = long_list("DaySamples");
        let mut queued = events::Queued::default();
        queued.recorded = match nbt.get(&"QueuedCalls".into()) {
            Some(Tag::Int(value)) => (*value).max(0) as usize,
            _ => 0,
        };
        let label = match nbt.get(&"Label".into()) {
            Some(Tag::String(text)) => Some(text.to_string_lossy()),
            _ => None,
        };
        let monitor_snapshot = match nbt.get(&"MonitorSnapshot".into()) {
            Some(Tag::List(entries)) => entries
                .iter()
                .filter_map(|entry| {
                    let Tag::Compound(saved) = entry else {
                        return None;
                    };
                    let pos = match (
                        saved.get(&"X".into()),
                        saved.get(&"Y".into()),
                        saved.get(&"Z".into()),
                    ) {
                        (Some(Tag::Int(x)), Some(Tag::Int(y)), Some(Tag::Int(z))) => [*x, *y, *z],
                        _ => return None,
                    };
                    let advanced = matches!(saved.get(&"Advanced".into()), Some(Tag::Byte(1)));
                    Some((pos, monitor::state_in(saved, advanced)))
                })
                .collect(),
            _ => Vec::new(),
        };
        Self {
            program,
            buffer,
            running: flag("Running", false),
            powered: flag("Powered", true),
            events,
            waiting,
            wait_cursor,
            wait_timer,
            id,
            rednet_open: string_list("RednetOpen"),
            rednet_hosts,
            rednet_sent: string_list("RednetSent"),
            timers,
            clock,
            queued,
            label,
            monitor_snapshot,
        }
    }

    /// Writes the whole computer into `nbt`, the saved compound the tick and the commands
    /// read back.
    fn write(&self, nbt: &mut Compound) {
        nbt.insert("Program".into(), Tag::String(self.program.as_str().into()));
        nbt.insert(
            "Buffer".into(),
            Tag::List(
                self.buffer
                    .iter()
                    .map(|line| Tag::String(line.as_str().into()))
                    .collect(),
            ),
        );
        nbt.insert("Running".into(), Tag::Byte(i8::from(self.running)));
        nbt.insert("Powered".into(), Tag::Byte(i8::from(self.powered)));
        nbt.insert(
            "Events".into(),
            Tag::List(self.events.iter().map(encode_event).collect()),
        );
        let (waiting, filter) = match &self.waiting {
            None => (0, String::new()),
            Some(None) => (1, String::new()),
            Some(Some(name)) => (2, name.clone()),
        };
        nbt.insert("Waiting".into(), Tag::Byte(waiting));
        nbt.insert("WaitFilter".into(), Tag::String(filter.as_str().into()));
        nbt.insert(
            "WaitCursor".into(),
            Tag::Int(i32::try_from(self.wait_cursor).unwrap_or(i32::MAX)),
        );
        match self.wait_timer {
            Some(id) => {
                nbt.insert(
                    "WaitTimer".into(),
                    Tag::Int(i32::try_from(id).unwrap_or(i32::MAX)),
                );
            }
            None => {
                nbt.remove(&"WaitTimer".into());
            }
        }
        match self.id {
            Some(id) => {
                nbt.insert(
                    "ComputerId".into(),
                    Tag::Int(i32::try_from(id).unwrap_or(i32::MAX)),
                );
            }
            None => {
                nbt.remove(&"ComputerId".into());
            }
        }
        let strings = |values: &[String]| {
            Tag::List(
                values
                    .iter()
                    .map(|value| Tag::String(value.as_str().into()))
                    .collect(),
            )
        };
        nbt.insert("RednetOpen".into(), strings(&self.rednet_open));
        nbt.insert("RednetSent".into(), strings(&self.rednet_sent));
        nbt.insert(
            "RednetHosts".into(),
            Tag::List(
                self.rednet_hosts
                    .iter()
                    .map(|(protocol, hostname)| {
                        let mut saved = Compound::new();
                        saved.insert("P".into(), Tag::String(protocol.as_str().into()));
                        saved.insert("S".into(), Tag::String(hostname.as_str().into()));
                        Tag::Compound(saved)
                    })
                    .collect(),
            ),
        );
        let ints = |values: &[i64]| {
            Tag::List(
                values
                    .iter()
                    .map(|value| Tag::Int(i32::try_from(*value).unwrap_or(i32::MAX)))
                    .collect(),
            )
        };
        nbt.insert(
            "TimersPending".into(),
            Tag::List(
                self.timers
                    .pending
                    .iter()
                    .map(|entry| {
                        let mut saved = Compound::new();
                        saved.insert(
                            "I".into(),
                            Tag::Int(i32::try_from(entry.id).unwrap_or(i32::MAX)),
                        );
                        saved.insert(
                            "L".into(),
                            Tag::Long(i64::try_from(entry.left).unwrap_or(i64::MAX)),
                        );
                        saved.insert("A".into(), Tag::Byte(i8::from(entry.alarm)));
                        Tag::Compound(saved)
                    })
                    .collect(),
            ),
        );
        nbt.insert("TimersStarted".into(), ints(&self.timers.started));
        nbt.insert("TimersCancelled".into(), ints(&self.timers.cancelled));
        nbt.insert(
            "TimersNext".into(),
            Tag::Int(i32::try_from(self.timers.next_timer).unwrap_or(i32::MAX)),
        );
        nbt.insert("AlarmsStarted".into(), ints(&self.timers.alarms_started));
        nbt.insert(
            "AlarmsCancelled".into(),
            ints(&self.timers.alarms_cancelled),
        );
        nbt.insert(
            "AlarmsNext".into(),
            Tag::Int(i32::try_from(self.timers.next_alarm).unwrap_or(i32::MAX)),
        );
        nbt.insert("ClockTicks".into(), Tag::Long(self.clock.ticks));
        let longs =
            |values: &[i64]| Tag::List(values.iter().map(|value| Tag::Long(*value)).collect());
        nbt.insert("ClockSamples".into(), longs(&self.clock.clock_samples));
        nbt.insert("DaySamples".into(), longs(&self.clock.day_samples));
        nbt.insert(
            "QueuedCalls".into(),
            Tag::Int(i32::try_from(self.queued.recorded).unwrap_or(i32::MAX)),
        );
        match &self.label {
            Some(label) => {
                nbt.insert("Label".into(), Tag::String(label.as_str().into()));
            }
            None => {
                nbt.remove(&"Label".into());
            }
        }
        nbt.insert(
            "MonitorSnapshot".into(),
            Tag::List(
                self.monitor_snapshot
                    .iter()
                    .map(|(pos, state)| {
                        let mut saved = Compound::new();
                        saved.insert("X".into(), Tag::Int(pos[0]));
                        saved.insert("Y".into(), Tag::Int(pos[1]));
                        saved.insert("Z".into(), Tag::Int(pos[2]));
                        saved.insert("Advanced".into(), Tag::Byte(i8::from(state.advanced())));
                        monitor::write_state(&mut saved, state);
                        Tag::Compound(saved)
                    })
                    .collect(),
            ),
        );
    }

    /// What clients get of the computer (`BlockEntity.getUpdateTag`): the terminal and the
    /// power flag, so the screen draws what the server ran.
    fn client_tag(&self) -> Compound {
        let mut tag = Compound::new();
        tag.insert(
            "Buffer".into(),
            Tag::List(
                self.buffer
                    .iter()
                    .map(|line| Tag::String(line.as_str().into()))
                    .collect(),
            ),
        );
        tag.insert("Powered".into(), Tag::Byte(i8::from(self.powered)));
        tag
    }
}

/// The world counter file holding the next computer id
/// (`horizon-mod-data/computercraft/computer-ids.txt` in the save). The pin has
/// no saved-data allocator, so the counter lives in the mod's per-world data
/// file (`host.world_data_files()`, the `solcarrot`/`rftoolsutility` route);
/// the id itself is then kept in the computer's own saved compound, so a
/// stored id is never reallocated even if the counter file is lost.
const COMPUTER_IDS_FILE: &str = "computer-ids.txt";

/// Allocates the next computer id from the world counter file, writing the
/// incremented counter back. `None` when the world file cannot be read or
/// written (no world open): the computer retries on a later tick and a
/// program asking meanwhile sees id -1.
fn allocate_computer_id(host: &dyn ServerHost) -> Option<i64> {
    let path = mod_api::ConfigPath::new(COMPUTER_IDS_FILE).ok()?;
    let next = match host.world_data_files().read(&path) {
        Ok(bytes) => rednet::parse_next_id(&String::from_utf8_lossy(&bytes)),
        Err(_) => 0,
    };
    host.world_data_files()
        .write(&path, rednet::format_next_id(next + 1).as_bytes())
        .ok()?;
    Some(next)
}

/// How deep a saved table may nest before decoding stops: a queued event is
/// written by this package, and a hand-edited save must not recurse unbounded.
const MAX_SAVED_TABLE_DEPTH: usize = 64;

/// One Lua value as a saved compound: its kind in `t`, its payload in `v` (a
/// number's bits in a `Long`, so no formatting round-trip can change it; a table
/// is a list of `{k, v}` compounds, key order deterministic). The scalar shapes
/// are the pre-table ones, so a save written before tables still decodes.
fn encode_value(value: &runtime::LuaValue) -> Compound {
    let mut arg = Compound::new();
    match value {
        runtime::LuaValue::Nil => {
            arg.insert("t".into(), Tag::String("z".into()));
        }
        runtime::LuaValue::Bool(flag) => {
            arg.insert("t".into(), Tag::String("b".into()));
            arg.insert("v".into(), Tag::Byte(i8::from(*flag)));
        }
        runtime::LuaValue::Number(number) => {
            arg.insert("t".into(), Tag::String("n".into()));
            arg.insert("v".into(), Tag::Long(number.to_bits() as i64));
        }
        runtime::LuaValue::Str(text) => {
            arg.insert("t".into(), Tag::String("s".into()));
            arg.insert("v".into(), Tag::String(text.as_str().into()));
        }
        // A function has no snapshot form in this subset
        // (`blocked(function-snapshot)`): it encodes as nil rather than
        // inventing a serialised body. Senders refuse functions outright
        // (rednet), so this is only the safety net for a queued event.
        // A minted builtin iterator value (`pairs`/`ipairs`) is a
        // function for this purpose and encodes the same way; it is
        // re-minted by replay, never carried in a snapshot.
        runtime::LuaValue::Function(_)
        | runtime::LuaValue::Builtin(_)
        | runtime::LuaValue::Thread(_) => {
            arg.insert("t".into(), Tag::String("z".into()));
        }
        runtime::LuaValue::Table(_) => {
            arg.insert("t".into(), Tag::String("t".into()));
            let entries = value
                .entries()
                .iter()
                .map(|(key, entry)| {
                    let mut saved = Compound::new();
                    saved.insert("k".into(), Tag::Compound(encode_value(key)));
                    saved.insert("v".into(), Tag::Compound(encode_value(entry)));
                    Tag::Compound(saved)
                })
                .collect();
            arg.insert("v".into(), Tag::List(entries));
            // Slice 26: the metatable rides the same recursive encoding in
            // its own `m` compound, so a data-only metatable (a table-form
            // `__index` of plain data) survives the saved queue
            // deterministically. A metamethod function inside it encodes
            // as nil, exactly like a bare function value above: senders
            // refuse such a value outright (`contains_function` now walks
            // metatables), and a suspended program's metatable is re-minted
            // identically by deterministic replay, never read back here.
            // A save written before metatables has no `m` and decodes to a
            // table with none, as before.
            if let Some(metatable) = value.metatable() {
                arg.insert("m".into(), Tag::Compound(encode_value(&metatable)));
            }
        }
    }
    arg
}

/// The Lua value in a saved `encode_value` compound (`nil` for anything else).
fn decode_value(tag: &Tag, depth: usize) -> runtime::LuaValue {
    let Tag::Compound(arg) = tag else {
        return runtime::LuaValue::Nil;
    };
    let kind = match arg.get(&"t".into()) {
        Some(Tag::String(text)) => text.to_string_lossy(),
        _ => return runtime::LuaValue::Nil,
    };
    match (kind.as_str(), arg.get(&"v".into())) {
        ("n", Some(Tag::Long(bits))) => runtime::LuaValue::Number(f64::from_bits(*bits as u64)),
        ("s", Some(Tag::String(text))) => runtime::LuaValue::Str(text.to_string_lossy()),
        ("b", Some(Tag::Byte(flag))) => runtime::LuaValue::Bool(*flag != 0),
        ("t", Some(Tag::List(entries))) if depth < MAX_SAVED_TABLE_DEPTH => {
            let pairs: Vec<(runtime::LuaValue, runtime::LuaValue)> = entries
                .iter()
                .filter_map(|entry| {
                    let Tag::Compound(saved) = entry else {
                        return None;
                    };
                    Some((
                        decode_value(saved.get(&"k".into())?, depth + 1),
                        decode_value(saved.get(&"v".into())?, depth + 1),
                    ))
                })
                .collect();
            let mut value = runtime::LuaValue::table(pairs).unwrap_or(runtime::LuaValue::Nil);
            // The metatable companion shape (`m`), when the save carries
            // one: decoded at the same depth bound and attached only when
            // it decodes to a table.
            if let Some(metatable_tag) = arg.get(&"m".into()) {
                let metatable = decode_value(metatable_tag, depth + 1);
                if matches!(metatable, runtime::LuaValue::Table(_)) {
                    let _ = value.set_metatable(Some(metatable));
                }
            }
            value
        }
        _ => runtime::LuaValue::Nil,
    }
}

/// One queued event as a saved compound: its name, and each argument encoded by
/// [`encode_value`].
fn encode_event(event: &events::Event) -> Tag {
    let args = event
        .args
        .iter()
        .map(|value| Tag::Compound(encode_value(value)))
        .collect();
    let mut saved = Compound::new();
    saved.insert("Name".into(), Tag::String(event.name.as_str().into()));
    saved.insert("Args".into(), Tag::List(args));
    Tag::Compound(saved)
}

/// The queued event in `tag`, or `None` when it is not one of this package's compounds.
fn decode_event(tag: &Tag) -> Option<events::Event> {
    let Tag::Compound(saved) = tag else {
        return None;
    };
    let name = match saved.get(&"Name".into()) {
        Some(Tag::String(text)) => text.to_string_lossy(),
        _ => return None,
    };
    let mut args = Vec::new();
    if let Some(Tag::List(entries)) = saved.get(&"Args".into()) {
        for entry in entries {
            if matches!(entry, Tag::Compound(_)) {
                args.push(decode_value(entry, 0));
            }
        }
    }
    Some(events::Event { name, args })
}

/// The computer's block entity: created for `computercraft:computer_normal`, ticked by the
/// server, sent to clients as its terminal, and drawn on its front face.
struct ComputerPart;

#[mod_api::horizon_part]
impl BlockPart for ComputerPart {
    /// `AbstractComputerBlock.getStateForPlacement`: the placed computer faces the player.
    /// A block entity Part is registered as a block Part for its blocks too, which is where
    /// a block moment like this one is asked.
    fn state_for_placement(
        &self,
        host: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        if host
            .state_block(event.state)
            .is_none_or(|block| !family::is_computer(block))
        {
            return None;
        }
        let facing = runtime::facing_for_placement(event.context.yaw);
        let placed = host.state_with_property(event.state, "facing", facing)?;
        Some(Some(placed))
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for ComputerPart {
    /// `EntityBlock.newBlockEntity`: a computer block gets this port's entity, holding the
    /// boot program. On a client this creates the copy the server's tag is merged into.
    fn block_entity(
        &self,
        _level: LevelSide,
        _event: &mut BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        let mut nbt = Compound::new();
        Computer::fresh().write(&mut nbt);
        Some(nbt)
    }

    /// `EntityBlock.getTicker`: the computer ticks.
    fn block_entity_ticks(&self, _host: &dyn mod_api::Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    /// One server tick: a powered computer that has not run its program yet runs it now —
    /// with its neighbours answering `peripheral.*` — keeps the terminal, lights `state=on` and
    /// pushes both to clients.
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let mut computer = Computer::read(&event.entity.nbt);
        if !computer.powered {
            return;
        }
        // A computer with no id yet takes the next one from the world counter
        // (its first powered tick; the stored id then persists in its compound).
        if computer.id.is_none()
            && let Some(id) = allocate_computer_id(host)
        {
            computer.id = Some(id);
        }
        // Timers advance one tick per powered tick, before the resume gate, so a
        // due timer's event is in the queue the same tick it fires and can wake
        // the program now. Remainders are persisted (written back below on every
        // path), so a timer survives a save/reload mid-flight; a powered-off or
        // unloaded computer's timers simply do not advance.
        computer.timers.begin_run();
        computer.clock.begin_run();
        computer.queued.begin_run();
        // Slice 31: the os.clock tick counter advances once per powered
        // tick, beside the timers, and persists with them (written back
        // below on every early-return path).
        computer.clock.tick();
        let mut due_events = Vec::new();
        for due in computer.timers.tick() {
            due_events.push(match due {
                timers::Due::Timer(id) => events::Event::timer(id),
                timers::Due::Alarm(id) => events::Event::alarm(id),
            });
        }
        for due in due_events {
            events::enqueue(&mut computer.events, due);
        }
        // The tick's own writes, when no run follows: the decremented remainders,
        // the advanced clock counter and any fired events must reach the saved
        // compound even though this tick runs nothing (clients are not synced —
        // their tag carries no timers). The clock counter advances every
        // powered tick, so the write is unconditional now.
        let mut persist_timers = |computer: &Computer| {
            computer.write(&mut event.entity.nbt);
        };
        if computer.running && computer.waiting.is_none() {
            persist_timers(&computer);
            return;
        }
        // The resume gate (the brief's stop condition, answered): a suspended program whose
        // queue has not gained a matching event does not run at all this tick, so a
        // `pullEvent` that never receives cannot wedge the server tick. A run that does
        // happen is bounded by `RUN_STEP_LIMIT` like every other run — a per-tick resume,
        // not a step budget shared across ticks.
        if let Some(filter) = &computer.waiting
            && !events::ready_to_run(
                &computer.events,
                computer.wait_cursor,
                filter.as_deref(),
                computer.wait_timer,
            )
        {
            persist_timers(&computer);
            return;
        }
        let mut terminal = runtime::Terminal::new(runtime::TERM_WIDTH, runtime::TERM_LINES);
        let mut loopback: Vec<events::Event> = Vec::new();
        let mut power_request: Option<runtime::PowerRequest> = None;
        let mut touched_monitors: Vec<([i32; 3], monitor::MonitorState)> = Vec::new();
        let outcome = match in_place_level(host) {
            Some(level) => {
                let facing = facing_at(host, level, event.pos);
                let mut world = Lookup {
                    host: &mut *host,
                    level,
                    pos: event.pos,
                    facing,
                    computer_id: computer.id.unwrap_or(-1),
                    rednet_open: computer.rednet_open.clone(),
                    rednet_hosts: computer.rednet_hosts.clone(),
                    rednet_sent: computer.rednet_sent.clone(),
                    timers: computer.timers.clone(),
                    clock: computer.clock.clone(),
                    queued: computer.queued.clone(),
                    label: computer.label.clone(),
                    power: None,
                    loopback: Vec::new(),
                    monitors: computer.monitor_snapshot.iter().cloned().collect(),
                    monitor_initial: computer.monitor_snapshot.iter().cloned().collect(),
                };
                let outcome = runtime::run_events_with(
                    &computer.program,
                    &mut terminal,
                    &mut world,
                    &computer.events,
                );
                // Fold the run's rednet state back into the record this tick
                // writes: the open sides, host registrations and sent dedup
                // keys a program changed, plus any loopback message it queued
                // to itself (its own block entity is out of the world during
                // its tick, so the loopback lands here instead).
                computer.rednet_open = std::mem::take(&mut world.rednet_open);
                computer.rednet_hosts = std::mem::take(&mut world.rednet_hosts);
                computer.rednet_sent = std::mem::take(&mut world.rednet_sent);
                computer.timers = std::mem::take(&mut world.timers);
                computer.clock = std::mem::take(&mut world.clock);
                computer.queued = std::mem::take(&mut world.queued);
                computer.label = world.label.take();
                power_request = world.power;
                loopback = std::mem::take(&mut world.loopback);
                touched_monitors = world
                    .monitors
                    .iter()
                    .map(|(at, state)| (*at, state.clone()))
                    .collect();
                computer.monitor_snapshot = world
                    .monitor_initial
                    .iter()
                    .map(|(at, state)| (*at, state.clone()))
                    .collect();
                outcome
            }
            // The level is not in place (a parked level): the program still runs, and every side
            // then reaches no peripheral, which is what the lookup answers without a level.
            None => runtime::run_events_with(
                &computer.program,
                &mut terminal,
                &mut runtime::NoPeripherals,
                &computer.events,
            ),
        };
        if let Err(error) = &outcome {
            terminal.write_line(&format!("error: {error}"));
        }
        computer.buffer = terminal.lines().to_vec();
        computer.running = true;
        match outcome {
            Ok(runtime::Outcome::Done) => {
                computer.waiting = None;
                computer.wait_cursor = 0;
                computer.wait_timer = None;
                computer.timers.clear_invocation();
                computer.clock.clear_invocation();
                computer.monitor_snapshot.clear();
            }
            Ok(runtime::Outcome::Awaiting {
                filter,
                cursor,
                timer,
            }) => {
                computer.waiting = Some(filter);
                computer.wait_cursor = cursor;
                computer.wait_timer = timer;
            }
            Err(_) => {
                computer.waiting = None;
                computer.wait_cursor = 0;
                computer.wait_timer = None;
                computer.timers.clear_invocation();
                computer.clock.clear_invocation();
                computer.monitor_snapshot.clear();
            }
        }
        // Slice 31: a shutdown/reboot halt folds back here. Shutdown powers
        // the computer off; reboot clears the invocation (events and
        // loopback included) and leaves `running` false so the next tick
        // reruns the program from the top. A parked level has no Lookup, so
        // its power request is dropped (the halt still stopped the pass).
        match power_request {
            Some(runtime::PowerRequest::Shutdown) => {
                computer.powered = false;
                computer.running = false;
            }
            Some(runtime::PowerRequest::Reboot) => {
                computer.events.clear();
                loopback.clear();
                computer.running = false;
                computer.waiting = None;
                computer.wait_cursor = 0;
                computer.wait_timer = None;
                computer.timers.clear_invocation();
                computer.clock.clear_invocation();
                computer.queued.clear();
                computer.rednet_sent.clear();
                computer.monitor_snapshot.clear();
                computer.monitor_snapshot.clear();
            }
            None => {}
        }
        for queued in loopback {
            events::enqueue(&mut computer.events, queued);
        }
        computer.write(&mut event.entity.nbt);
        let _ = host.set_block_property(event.pos, "state", "on");
        // `Level.sendBlockUpdated`: a client's copy of the block entity only gets a new tag
        // when its block changes, so the terminal is pushed explicitly.
        host.block_entity_sync(event.pos);
        // The artefact's `ModemState` lives on the modem block, not the computer, so the channel
        // set is mirrored onto the modem beside this computer: a modem asked through the
        // read-only capability can then answer `isOpen` from a neighbour it may write for.
        mirror_channels(host, event.pos, &modem::channels_in(&event.entity.nbt));
        // Slice 35: the pass's monitor writes land on the monitors'
        // block entities now the run is over (a monitor beside this
        // computer is a different entity, writable during its tick).
        for (at, state) in &touched_monitors {
            write_monitor_state(host, *at, state);
        }
    }

    /// `BlockEntity.getUpdateTag`: clients get the terminal, so the screen draws what the
    /// server ran.
    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        Some(Computer::read(&event.entity.nbt).client_tag())
    }

    /// `BlockEntityRenderer.submit`: the terminal's lines, drawn on the block's `facing`
    /// face with the font atlas.
    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let lines = Computer::read(&event.entity.nbt).buffer;
        if lines.is_empty() {
            return;
        }
        // The API reads a *position's* state property (`level_block_property`), not a
        // `BlockState`'s, so the state's own string is parsed (a tested helper:
        // `screen::facing_of`).
        let state = host.block_state_string(event.state);
        let facing = state
            .as_deref()
            .and_then(screen::facing_of)
            .unwrap_or("north");
        let (origin, degrees) = screen::pose(facing);
        event.draw.push();
        event.draw.translate(origin);
        event
            .draw
            .rotate_about([0.0, 1.0, 0.0], degrees, [0.0, 0.0, 0.0]);
        event
            .draw
            .scale([screen::FONT_SCALE, -screen::FONT_SCALE, screen::FONT_SCALE]);
        for (index, line) in lines.iter().enumerate() {
            let _ = event.draw.text(
                &Text::literal(line.as_str()),
                screen::line_origin(index),
                TERMINAL_INK,
                true,
                None,
            );
        }
        event.draw.pop();
    }
}

/// The monitor blocks answer the same capability the computer asks through. The pure rules live in
/// [`monitor`]; this is the pinned trait's thin adapter, as the harness's is in [`peripheral`].
impl peripheral::Peripheral for monitor::Monitor {
    fn peripheral_type(&self) -> String {
        monitor::Monitor::peripheral_type(self)
    }

    fn methods(&self) -> Vec<String> {
        monitor::Monitor::methods(self)
    }

    fn call(
        &self,
        _host: &mut dyn ServerHost,
        _at: [i32; 3],
        method: &str,
        arguments: &[runtime::LuaValue],
    ) -> Option<Result<runtime::LuaValue, String>> {
        self.answer(method, arguments)
    }
}

/// The disk drive answers the same capability the computer asks through. The pure rules live in
/// [`drive`]; this is the pinned trait's thin adapter, as the monitor's and the probe's are.
impl peripheral::Peripheral for drive::Drive {
    fn peripheral_type(&self) -> String {
        drive::Drive::peripheral_type(self)
    }

    fn methods(&self) -> Vec<String> {
        drive::Drive::methods(self)
    }

    fn call(
        &self,
        _host: &mut dyn ServerHost,
        _at: [i32; 3],
        method: &str,
        arguments: &[runtime::LuaValue],
    ) -> Option<Result<runtime::LuaValue, String>> {
        self.answer(method, arguments)
    }
}

/// The speaker block answers the same capability the computer asks through. The pure rules live in
/// [`speaker`]; this is the pinned trait's thin adapter, as the other answering blocks' are.
impl peripheral::Peripheral for speaker::Speaker {
    fn peripheral_type(&self) -> String {
        speaker::Speaker::peripheral_type(self)
    }

    fn methods(&self) -> Vec<String> {
        speaker::Speaker::methods(self)
    }

    fn call(
        &self,
        _host: &mut dyn ServerHost,
        _at: [i32; 3],
        method: &str,
        arguments: &[runtime::LuaValue],
    ) -> Option<Result<runtime::LuaValue, String>> {
        self.answer(method, arguments)
    }
}

/// The printer block answers the same capability the computer asks through. The pure rules live in
/// [`printer`]; this is the pinned trait's thin adapter, as the other answering blocks' are.
impl peripheral::Peripheral for printer::Printer {
    fn peripheral_type(&self) -> String {
        printer::Printer::peripheral_type(self)
    }

    fn methods(&self) -> Vec<String> {
        printer::Printer::methods(self)
    }

    fn call(
        &self,
        _host: &mut dyn ServerHost,
        _at: [i32; 3],
        method: &str,
        arguments: &[runtime::LuaValue],
    ) -> Option<Result<runtime::LuaValue, String>> {
        self.answer(method, arguments)
    }
}

/// The redstone relay block answers the same capability the computer asks through. The pure rules
/// live in [`relay`]; this is the pinned trait's thin adapter, as the other answering blocks' are.
impl peripheral::Peripheral for relay::Relay {
    fn peripheral_type(&self) -> String {
        relay::Relay::peripheral_type(self)
    }

    fn methods(&self) -> Vec<String> {
        relay::Relay::methods(self)
    }

    fn call(
        &self,
        _host: &mut dyn ServerHost,
        _at: [i32; 3],
        method: &str,
        arguments: &[runtime::LuaValue],
    ) -> Option<Result<runtime::LuaValue, String>> {
        self.answer(method, arguments)
    }
}

/// The four modem blocks answer the same capability the computer asks through. The pure rules
/// live in [`modem`]; this is the pinned trait's thin adapter, as the other answering blocks' are.
impl peripheral::Peripheral for modem::Modem {
    fn peripheral_type(&self) -> String {
        modem::Modem::peripheral_type(self)
    }

    fn methods(&self) -> Vec<String> {
        modem::Modem::methods(self)
    }

    /// A modem's methods are answered over its **computer's** saved channel list: the pin hands
    /// the handler out read-only, so the modem reads the computer beside it. A modem standing
    /// beside no computer holds no channel and says so.
    fn call(
        &self,
        host: &mut dyn ServerHost,
        at: [i32; 3],
        method: &str,
        arguments: &[runtime::LuaValue],
    ) -> Option<Result<runtime::LuaValue, String>> {
        if computer_beside(host, at).is_none() {
            return modem::Modem::with_channels(self.wireless, Vec::new())
                .answer(method, arguments);
        }
        // A modem's channels are the set mirrored from its computer, in the modem's own saved
        // compound: the pin hands this handler out read-only and inside a tick, when the
        // computer's own entity is out of the world and cannot be read.
        let levels = host.levels().list_levels();
        let channels = levels
            .iter()
            .find_map(|level| {
                Some(modem::channels_in(
                    &host.block_entity(*level, at)?.data(host)?,
                ))
            })
            .unwrap_or_default();
        modem::Modem::with_channels(self.wireless, channels).answer(method, arguments)
    }
}

/// The mod: no settings, only the two hooks and the Part's registration.
#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    /// Once, at startup: declare the computers' block entity type over the whole family, attach the
    /// Part to it, and let the probe block answer the peripheral key.
    fn register(&self, r: &mut dyn Registrar, _context: &RegistrationContext) {
        let kind = r
            .block_entity_type("computer")
            .blocks(&family::PATHS)
            .build();
        r.block_entity_part(&kind, ComputerPart)
            .expect("computercraft: the computer Part attaches to the type declared beside it");
        // The four modem blocks answer `isOpen` from a channel set their adjacent computer keeps
        // on them: they carry a block entity of this package too, so a computer's tick can write
        // a neighbour's saved compound (its own is out of the world for that tick).
        let _modem = r.block_entity_type("modem").blocks(&modem::PATHS).build();
        // The two monitors carry a block entity too (slice 35): their
        // terminal state lives in its saved compound, written by the
        // computer beside them after its run and read back by the next
        // invocation and by `/computercraft screen`.
        let _monitor = r
            .block_entity_type("monitor")
            .blocks(&monitor::PATHS)
            .build();
        let harness = r.block_key(peripheral::HARNESS_BLOCK);
        r.block_capability(
            &peripheral::PERIPHERAL,
            &harness,
            |_host, _at, _state, _entity| Some(Box::new(peripheral::Harness)),
        );
        // The two upstream monitors are real answering peripherals, not just the probe: a
        // computer asks the same key and both report the one type the artefact documents.
        for (id, advanced) in [(monitor::MONITORS[0], false), (monitor::MONITORS[1], true)] {
            let block = r.block_key(id);
            r.block_capability(
                &peripheral::PERIPHERAL,
                &block,
                move |_host, _at, _state, _entity| Some(Box::new(monitor::Monitor::new(advanced))),
            );
        }
        // The jar's disk drive is a real answering peripheral too. The artefact's `state` property
        // (`empty`/`full`/`invalid`) is upstream's disk-present signal, so the provider reads the
        // neighbour's own state and hands the pure `Drive` the presence flag; the six-side lookup
        // and the 16-column wrap are the ones already proved for the probe and the monitors.
        let drive_block = r.block_key(drive::DRIVE_BLOCK);
        r.block_capability(
            &peripheral::PERIPHERAL,
            &drive_block,
            |host, _at, state, _entity| {
                let present = host
                    .block_state_string(state)
                    .is_some_and(|text| text.contains("state=full"));
                Some(Box::new(drive::Drive::new(present)))
            },
        );
        // The jar's speaker is a real answering peripheral too. The artefact's own block state is
        // only `facing`, so the provider needs no world read: it hands the pure `Speaker`, whose
        // only answer is the artefact's type (`getType`). Every sound method is blocked(lua-disk-media)
        // and `getVolume`/`setVolume` are not artefact methods, so none is carried.
        let speaker_block = r.block_key(speaker::SPEAKER_BLOCK);
        r.block_capability(
            &peripheral::PERIPHERAL,
            &speaker_block,
            |_host, _at, _state, _entity| Some(Box::new(speaker::Speaker::new())),
        );
        // The jar's printer is a real answering peripheral too. Its block state only describes the
        // two paper trays (`top`/`bottom`) and the facing, so the provider needs no world read: it
        // hands the pure `Printer`, whose one answer is the artefact's type. Every ink/paper/page
        // method is blocked(lua-item-surface), and `startPrint`/`getPaper` are not artefact methods.
        let printer_block = r.block_key(printer::PRINTER_BLOCK);
        r.block_capability(
            &peripheral::PERIPHERAL,
            &printer_block,
            |_host, _at, _state, _entity| Some(Box::new(printer::Printer::new())),
        );
        // The jar's redstone relay is a real answering peripheral too. Its block state is only
        // `facing`, so the provider needs no world read: it hands the pure `Relay`, whose one
        // answer is the artefact's `redstone_relay` type (javap's own string constant). The ten
        // inherited redstone methods take a `ComputerSide` this shared handler is never told,
        // so they are blocked(no-computer-side-redstone-access) and none is carried.
        let relay_block = r.block_key(relay::RELAY_BLOCK);
        r.block_capability(
            &peripheral::PERIPHERAL,
            &relay_block,
            |_host, _at, _state, _entity| Some(Box::new(relay::Relay::new())),
        );
        // The jar's four modem blocks are the same answering peripheral. `javap -c -p
        // ModemPeripheral.class` gives every one the literal type `modem`; the artefact's
        // `isWireless()` answer is a fact of which block is seen, so the provider hands the pure
        // `Modem` that flag. The five channel/network methods need a `PacketNetwork` and the
        // `modem_message` event queue, so they are blocked(no-modem-network-events), not invented.
        // A cable answers only with a modem attached (the jar's `modem` property is not `none`),
        // as in `CableBlockEntity.getPeripheral(Direction)`.
        for block in modem::BLOCKS {
            let key = r.block_key(block);
            let wireless = modem::is_wireless_block(block);
            let cable = block == modem::CABLE;
            r.block_capability(
                &peripheral::PERIPHERAL,
                &key,
                move |host, _at, state, _entity| {
                    if cable
                        && !host.block_state_string(state).is_some_and(|text| {
                            // The last property carries the state string's closing `]`.
                            text.split(',')
                                .find_map(|property| property.strip_prefix("modem="))
                                .is_some_and(|value| value.trim_end_matches(']') != "none")
                        })
                    {
                        return None;
                    }
                    Some(Box::new(modem::Modem::new(wireless)))
                },
            );
        }
        // 0.2.11: the modem network's clientbound channel. One typed declaration carries a
        // `ModemPacket` to every player's client (play, version "1"); the client hook below
        // applies the same routing rule the server command reports. A transport that cannot be
        // negotiated does not stop the computer from loading: the channel is `optional()`, so a
        // peer without it just receives nothing, and `modemsend` still answers the routing.
        let mut payloads = r.payload_handlers();
        let mut view = payloads.registrar("1");
        let _ = &mut view;
        let token = view
            .optional()
            .play_to_client_typed::<modem_net::ModemPacket>(
                PayloadId(MODEM_CHANNEL.to_owned()),
                |_packet, _context| Ok(()),
            );
        let _ = MODEM_DOWNLINK.set(token);
    }

    /// The four usages. `load`'s program is its last, greedy argument, so it can hold spaces
    /// (a chat line cannot hold a newline: separate statements with `;`).
    fn register_commands(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut mod_api::RegisterCommandsEvent<'_>,
    ) {
        for (usage, level) in commands::usages() {
            event.commands.push(Command::op(usage, level));
        }
    }

    /// A player ran one of our usages: the server parsed it, so the arguments are typed and
    /// the permission check is done. Answer it and take it.
    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        let invocation = event.command;
        if invocation.literals.first().map(String::as_str) != Some("computercraft") {
            return Flow::Continue;
        }
        let sub = invocation.literals.get(1).map_or("", String::as_str);
        let program = match invocation.argument("program") {
            Some(CommandArgumentValue::String(text)) => Some(text.as_str()),
            _ => None,
        };
        let switch = match invocation.argument("switch") {
            Some(CommandArgumentValue::String(word)) => Some(word.as_str()),
            _ => None,
        };
        let channel = match invocation.argument("channel") {
            Some(CommandArgumentValue::Integer(value)) => Some(value.to_string()),
            _ => None,
        };
        let side = match invocation.argument("side") {
            Some(CommandArgumentValue::String(word)) => Some(word.as_str()),
            _ => None,
        };
        let message = match invocation.argument("message") {
            Some(CommandArgumentValue::String(text)) => Some(text.as_str()),
            _ => None,
        };
        let asked = commands::asked(sub, program, switch, channel.as_deref(), side, message);
        let action = match asked {
            commands::Asked::Do(action) => action,
            commands::Asked::Refused(hint) => {
                let _ = host.commands().feedback(Text::literal(hint));
                return Flow::Cancel;
            }
            commands::Asked::Unknown => {
                let _ = host.commands().feedback(Text::literal(format!(
                    "Unknown usage: /computercraft {sub}"
                )));
                return Flow::Cancel;
            }
        };
        let Some(at) = invocation.argument("pos").and_then(|value| match value {
            CommandArgumentValue::BlockPos(at) => Some(*at),
            _ => None,
        }) else {
            let _ = host
                .commands()
                .feedback(Text::literal("Usage: /computercraft <usage> <x> <y> <z>"));
            return Flow::Cancel;
        };
        act(host, invocation.dimension, action, at);
        Flow::Cancel
    }
}

/// Runs one answered command against the computer at `at` in `dimension`, answering the
/// player through the command's own feedback channel.
/// `on_modem_packet`, the receiving half, on the server: every computer that heard `packet` (the
/// same [`modem_net::route`] the command reports) shows the artefact's `modem_message` line on its
/// terminal, in its saved `Buffer`, and every player sees it because the growing terminal is
/// pushed to clients like any other change. The clientbound payload carries the same packet, so a
/// client's own copy could draw it too; the buffer is where `/computercraft screen` reads it.
fn receive(
    host: &mut dyn ServerHost,
    level: LevelRef,
    heard: &[([i32; 3], f64)],
    packet: &modem_net::ModemPacket,
) {
    for (at, distance) in heard {
        let Some(entity) = host.block_entity(level, *at) else {
            continue;
        };
        let Some(data) = entity.data(host) else {
            continue;
        };
        let mut computer = Computer::read(&data);
        // The packet is always queued for the program: a suspended `os.pullEvent` resumes
        // on the next tick and prints the arguments itself. The 0.2.11 terminal line is
        // written only when no program is waiting, so a program that hears the packet
        // shows exactly what it printed, and one that does not keeps 0.2.11's line.
        events::enqueue(
            &mut computer.events,
            events::Event::modem_message(
                packet.channel,
                packet.reply_channel,
                &packet.message,
                *distance,
            ),
        );
        if computer.waiting.is_none() {
            for line in modem::message_lines(packet, *distance) {
                computer.buffer.push(line);
            }
            // A terminal holds its own rows: the artefact scrolls an older line off the top and the
            // run's own terminal (and `print`) keeps its lines, so the packet never erases them.
            let rows = computer.buffer.len().max(runtime::TERM_LINES);
            let overflow = computer.buffer.len().saturating_sub(rows);
            if overflow > 0 {
                computer.buffer.drain(..overflow);
            }
        }
        let mut saved = data;
        computer.write(&mut saved);
        let _ = entity.merge_data(host, saved);
        host.block_entity_sync(*at);
    }
}

fn act(
    host: &mut dyn ServerHost,
    dimension: mod_api::DimensionKey,
    action: commands::Action,
    at: [i32; 3],
) {
    let Some(name) = dimension.id(host) else {
        let _ = host
            .commands()
            .feedback(Text::literal("That dimension could not be read."));
        return;
    };
    let Some(level) = host.level(&name) else {
        let _ = host
            .commands()
            .feedback(Text::literal("That dimension is not loaded."));
        return;
    };
    // Slice 35: `screen` also answers a monitor position, from the
    // terminal its block entity holds — the same diagnostic readout a
    // computer answers, naming the block it read.
    if matches!(action, commands::Action::Screen)
        && let Some(answer) = monitor_screen(host, dimension, at)
    {
        let _ = host.commands().feedback(Text::literal(answer));
        return;
    }
    let Some((block, entity)) = computer_at(host, dimension, at) else {
        let _ = host.commands().feedback(Text::literal(format!(
            "No computer at {},{},{}.",
            at[0], at[1], at[2]
        )));
        return;
    };

    let Some(data) = entity.data(host) else {
        let _ = host
            .commands()
            .feedback(Text::literal("That computer could not be read."));
        return;
    };
    let mut computer = Computer::read(&data);
    let mut wrote = data.clone();
    let answer = match &action {
        commands::Action::Screen => commands::screen_json(
            &block,
            at,
            computer.powered,
            computer.running,
            &computer.buffer,
            computer.id,
        ),
        commands::Action::Load { program } => {
            computer.program.clone_from(program);
            computer.buffer.clear();
            computer.running = false;
            computer.events.clear();
            computer.waiting = None;
            computer.wait_cursor = 0;
            computer.wait_timer = None;
            computer.timers.clear_invocation();
            computer.clock.clear_invocation();
            computer.queued.clear();
            // A fresh program invocation may send the same rednet message again.
            computer.rednet_sent.clear();
            computer.monitor_snapshot.clear();
            "Program loaded; it runs on the next tick.".to_owned()
        }
        commands::Action::Run => {
            computer.buffer.clear();
            computer.running = false;
            computer.events.clear();
            computer.waiting = None;
            computer.wait_cursor = 0;
            computer.wait_timer = None;
            computer.timers.clear_invocation();
            computer.clock.clear_invocation();
            computer.queued.clear();
            // A fresh program invocation may send the same rednet message again.
            computer.rednet_sent.clear();
            computer.monitor_snapshot.clear();
            "Running again.".to_owned()
        }
        commands::Action::RunProgram { program } => {
            computer.program.clone_from(program);
            computer.buffer.clear();
            computer.running = false;
            computer.events.clear();
            computer.waiting = None;
            computer.wait_cursor = 0;
            computer.wait_timer = None;
            computer.timers.clear_invocation();
            computer.clock.clear_invocation();
            computer.queued.clear();
            // A fresh program invocation may send the same rednet message again.
            computer.rednet_sent.clear();
            computer.monitor_snapshot.clear();
            "Program loaded and running; the terminal updates on the next tick.".to_owned()
        }
        commands::Action::Power { on } => {
            computer.powered = *on;
            computer.buffer.clear();
            computer.running = false;
            computer.events.clear();
            computer.waiting = None;
            computer.wait_cursor = 0;
            computer.wait_timer = None;
            computer.timers.clear_invocation();
            computer.clock.clear_invocation();
            computer.queued.clear();
            // A fresh program invocation may send the same rednet message again.
            computer.rednet_sent.clear();
            computer.monitor_snapshot.clear();
            if *on {
                "Computer powered on.".to_owned()
            } else {
                "Computer powered off.".to_owned()
            }
        }
        commands::Action::ModemOpen { .. } | commands::Action::ModemClose { .. } => {
            let Some((method, channel, number)) = commands::channel_request(&action) else {
                let _ = host
                    .commands()
                    .feedback(Text::literal("That channel could not be read."));
                return;
            };
            // The sending computer's own modem stands beside it: its channel set lives there
            // (mirrored), not in the computer's compound.
            let sending_levels = host.levels().list_levels();
            let owned: Vec<i32> = Direction::ALL
                .iter()
                .filter_map(|direction| {
                    let normal = direction.normal();
                    let beside = [at[0] + normal[0], at[1] + normal[1], at[2] + normal[2]];
                    sending_levels.iter().find_map(|level| {
                        let block = level.block(host, beside)?;
                        modem::is_modem(&block.id(host)).then_some(())?;
                        host.block_entity(*level, beside)
                            .and_then(|entity| entity.data(host))
                            .map(|data| modem::channels_in(&data))
                    })
                })
                .flatten()
                .collect();
            let mut modem = modem::Modem::with_channels(false, owned);
            match modem.apply(method, &[runtime::LuaValue::Number(channel)]) {
                Some(Ok(_)) => {
                    modem::write_channels(&mut wrote, &modem.channels);
                    // The artefact keeps the channel on the modem: the change is mirrored now, so
                    // the modem answers `isOpen` before the computer's next tick.
                    mirror_channels(host, at, &modem.channels);
                    let open: Vec<String> = modem.channels.iter().map(i32::to_string).collect();
                    format!(
                        "Modem channel {number} {}; open: [{}].",
                        if method == "open" { "opened" } else { "closed" },
                        open.join(", ")
                    )
                }
                Some(Err(message)) => message,
                None => "That channel could not be read.".to_owned(),
            }
        }
        commands::Action::ModemSend {
            side,
            channel,
            message,
        } => modem_send(
            host,
            level,
            at,
            &data,
            &ModemSend {
                side,
                channel: *channel,
                message,
            },
        ),
    };
    if matches!(
        action,
        commands::Action::Load { .. }
            | commands::Action::Run
            | commands::Action::RunProgram { .. }
            | commands::Action::Power { .. }
    ) {
        computer.write(&mut wrote);
    }
    if wrote != data {
        // `merge_data` writes the compound and sends the block update, so the new terminal
        // reaches clients the way a changed block does upstream.
        let _ = entity.merge_data(host, wrote);
    }
    if matches!(action, commands::Action::Power { .. }) {
        // Off while it boots: the tick that runs the program lights it again.
        let _ = host.set_block_property(at, "state", "off");
        host.block_entity_sync(at);
    }
    let _ = host.commands().feedback(Text::literal(answer));
}

/// Writes the computer's channel set onto every modem block beside it, under
/// [`modem::CHANNELS_KEY`]. The artefact keeps its `ModemState` on the modem, so the modem is what
/// `isOpen` answers from: it is a block entity this package owns, written after the computer's own
/// tick has run (the computer's live entity is out of the world during that tick).
fn mirror_channels(host: &mut dyn ServerHost, computer: [i32; 3], channels: &[i32]) {
    let levels = host.levels().list_levels();
    for direction in Direction::ALL {
        let normal = direction.normal();
        let at = [
            computer[0] + normal[0],
            computer[1] + normal[1],
            computer[2] + normal[2],
        ];
        for level in &levels {
            let Some(block) = level.block(host, at) else {
                continue;
            };
            if !modem::is_modem(&block.id(host)) {
                continue;
            }
            // The pin refuses a block entity at a position that was not declared for it, so the
            // modem family is registered as one entity type beside the computer's: a neighbour's
            // entity is a different object and is read and written normally during a tick.
            if let Some(entity) = host.block_entity(*level, at) {
                let Some(mut data) = entity.data(host) else {
                    continue;
                };
                if modem::channels_in(&data) == channels {
                    continue;
                }
                modem::write_channels(&mut data, channels);
                let _ = entity.merge_data(host, data);
            }
        }
    }
}

/// The level a block at `every` is in, and the computer it answers for: the adjacent computer
/// beside a modem block, looked up through its position and the six neighbours.
/// The level a block at `every` is in, and the computer it answers for: the adjacent computer
/// beside a modem block, looked up through its position and the six neighbours.
/// Writes one monitor's terminal state into its block entity's saved
/// compound (slice 35), the commit a computer's tick makes after its run
/// touched that monitor — the artefact keeps the terminal on the monitor
/// block, so the screen readout and later invocations read it there.
fn write_monitor_state(host: &mut dyn ServerHost, at: [i32; 3], state: &monitor::MonitorState) {
    for level in host.levels().list_levels() {
        let Some(entity) = host.block_entity(level, at) else {
            continue;
        };
        let Some(mut data) = entity.data(host) else {
            continue;
        };
        if monitor::state_in(&data, state.advanced()) == *state {
            return;
        }
        monitor::write_state(&mut data, state);
        let _ = entity.merge_data(host, data);
        host.block_entity_sync(at);
        return;
    }
}

fn computer_beside(host: &mut dyn ServerHost, at: [i32; 3]) -> Option<(LevelRef, [i32; 3])> {
    for direction in Direction::ALL {
        let normal = direction.normal();
        let neighbour = [at[0] + normal[0], at[1] + normal[1], at[2] + normal[2]];
        for level in host.levels().list_levels() {
            let Some(block) = level.block(host, neighbour) else {
                continue;
            };
            if family::is_computer(&block.id(host)) {
                return Some((level, neighbour));
            }
        }
    }
    None
}

/// The side of a computer at `at` facing `facing` the modem stands on, and that modem, when the
/// block beside it is one of this package's four modem blocks.
fn adjacent_modem(
    host: &mut dyn ServerHost,
    level: LevelRef,
    at: [i32; 3],
    facing: &str,
    side: &str,
) -> Option<(modem::Modem, [i32; 3])> {
    let (position, _normal) = peripheral::neighbour(at, facing, side)?;
    let block = level.block(host, position)?.id(host);
    modem::is_modem(&block).then(|| {
        (
            modem::Modem::with_channels(modem::is_wireless_block(&block), Vec::new()),
            position,
        )
    })
}

/// The three parts of `/computercraft modemsend`, borrowed together so the helper keeps a small
/// signature (the glue already threads `host`, `level`, `at` and the computer's compound).
struct ModemSend<'a> {
    side: &'a str,
    channel: i64,
    message: &'a str,
}

/// `/computercraft modemsend`: transmit `message` on `channel` from the modem on the computer's
/// `side`, through the pin's typed clientbound payload, and say what the pure routing rule says
/// heard it.
///
/// The two halves are both real: the payload route carries the packet to clients (the pin's
/// registered-payload transport, `Queued`), and the routing rule is what decides the answer —
/// each receiving computer shows the artefact's `modem_message` line on its terminal
/// ([`receive`]). A computer with no modem on `side`, a wired modem for a wireless rule, and an
/// unopened channel are all reported, never pretended.
fn modem_send(
    host: &mut dyn ServerHost,
    level: LevelRef,
    at: [i32; 3],
    data: &Compound,
    send: &ModemSend<'_>,
) -> String {
    let ModemSend {
        side,
        channel,
        message,
    } = *send;
    let facing = facing_at(host, level, at);
    let Some((modem, modem_at)) = adjacent_modem(host, level, at, &facing, side) else {
        return format!("No computercraft modem on the computer's {side} side (facing {facing}).");
    };
    let mut sender = modem::Modem::with_channels(modem.wireless, modem::channels_in(data));
    let Some(Ok(_)) = sender.apply("open", &[runtime::LuaValue::Number(channel as f64)]) else {
        return "Invalid channel number".to_owned();
    };
    // The transmitter's channel set is mirrored onto its modem, where `isOpen(pos)` reads it.
    mirror_channels(host, at, &sender.channels);
    let _ = data;
    let packet = modem_net::ModemPacket {
        channel: i32::try_from(channel).unwrap_or(i32::MAX),
        reply_channel: channel
            .checked_add(1)
            .and_then(|next| i32::try_from(next).ok())
            .unwrap_or(i32::MAX),
        message: message.to_owned(),
        origin: modem_at,
        wireless: modem.wireless,
    };
    if !modem_net::is_sendable(&packet) {
        return format!(
            "The message is too long: at most {} bytes.",
            modem_net::MAX_MESSAGE_BYTES
        );
    }
    let transmission = modem_net::Transmission {
        sender: at,
        packet: packet.clone(),
    };
    let mut heard = Vec::new();
    let levels = host.levels().list_levels();
    if let Some(world) = modem_world(host, &levels, level, &transmission, &packet) {
        heard = modem_net::route(&transmission, &world);
    }
    // The receiving half: each computer that the rule says heard the packet shows the
    // `modem_message` line on its terminal, so `/computercraft screen` reads it back.
    receive(host, level, &heard, &packet);
    // The pin's registered-payload send: the same packet crosses to every player's client on
    // `computercraft:modem` (the typed declaration stays the transport of record; a client that
    // has it can draw the line itself, the buffer above is the observable proof).
    if let Some(token) = MODEM_DOWNLINK.get() {
        let level_players = level.online_players(host).unwrap_or_default();
        for player in level_players {
            let _ = token.send(host, player, &packet);
        }
    }
    last_send()
        .lock()
        .map(|mut last| last.extend(heard.iter().map(|(at, _)| *at)))
        .ok();
    if heard.is_empty() {
        // The artefact's own silence, with the reason this slice can measure: a wireless packet
        // is heard by a computer with that channel open on a modem within range.
        let modems = modem_blocks_beside(host, level, at);
        modem_net::silence(&packet, &modems)
    } else {
        let lines: Vec<String> = heard
            .iter()
            .map(|(receiver, distance)| {
                format!(
                    "{},{},{} at {distance:.2} blocks",
                    receiver[0], receiver[1], receiver[2]
                )
            })
            .collect();
        format!(
            "Packet sent on channel {channel}: {} receiver(s): {}.",
            heard.len(),
            lines.join("; ")
        )
    }
}

/// Every computer near the transmission, with the channels it holds: the receivers the pure rule
/// decides over. A computer is "near" when it stands in the levels player-loaded chunks the
/// sender's position reaches ([`modem_net::WIRELESS_RANGE`] blocks), which is the same set the
/// artefact's wireless network samples; a wired packet considers the same set.
fn modem_world(
    host: &mut dyn ServerHost,
    levels: &[LevelRef],
    level: LevelRef,
    transmission: &modem_net::Transmission,
    packet: &modem_net::ModemPacket,
) -> Option<std::collections::BTreeMap<[i32; 3], modem_net::ModemState>> {
    use std::collections::BTreeMap;
    let radius = if packet.wireless {
        modem_net::WIRELESS_RANGE as i32
    } else {
        1
    };
    let mut world = BTreeMap::new();
    let origin = transmission.sender;
    for dx in -radius..=radius {
        for dy in -radius..=radius {
            for dz in -radius..=radius {
                let at = [origin[0] + dx, origin[1] + dy, origin[2] + dz];
                // A block-entity read made here, in the sending command, finds nothing; the
                // computer's compound is read from the level that reports it (see `read_at`).
                let (Some(block), Some((read_level, data))) =
                    (level.block(host, at), read_at(host, levels, at))
                else {
                    continue;
                };
                let id = block.id(host);
                if !family::is_computer(&id) {
                    continue;
                }
                let _ = read_level;
                let channels = modem::channels_in(&data);
                if channels.is_empty() {
                    continue;
                }
                // A computer hears on its modems: the nearest modem block decides wired/wireless.
                let wireless = modem_beside(host, level, at);
                world.insert(
                    at,
                    modem_net::ModemState::at(wireless, at).with_channels(channels),
                );
            }
        }
    }
    Some(world)
}

/// A block entity's compound at `at`, read from whichever open level reports one: the same entity
/// can be addressable from more than one level handle, and the sending command must not assume
/// the first answers.
fn read_at(
    host: &mut dyn ServerHost,
    levels: &[LevelRef],
    at: [i32; 3],
) -> Option<(LevelRef, Compound)> {
    for level in levels {
        if let Some(data) = host
            .block_entity(*level, at)
            .and_then(|entity| entity.data(host))
        {
            return Some((*level, data));
        }
    }
    None
}

/// Whether each of the six sides of the computer at `at` holds one of this package's modem
/// blocks, as the silence message names them.
fn modem_blocks_beside(host: &mut dyn ServerHost, level: LevelRef, at: [i32; 3]) -> Vec<String> {
    Direction::ALL
        .iter()
        .filter_map(|direction| {
            let normal = direction.normal();
            let beside = [at[0] + normal[0], at[1] + normal[1], at[2] + normal[2]];
            let id = level.block(host, beside)?.id(host);
            modem::is_modem(&id).then_some(id)
        })
        .collect()
}

/// Whether the computer at `at` has a wireless modem beside it (any of its six neighbours with a
/// wireless modem block counts).
fn modem_beside(host: &mut dyn ServerHost, level: LevelRef, at: [i32; 3]) -> bool {
    Direction::ALL.iter().any(|direction| {
        let normal = direction.normal();
        let neighbour = [at[0] + normal[0], at[1] + normal[1], at[2] + normal[2]];
        level
            .block(host, neighbour)
            .is_some_and(|block| modem::is_wireless_block(&block.id(host)))
    })
}

/// The computer at `at`, with the block it is: a vanilla block entity or another mod's is
/// refused before its data is read.
fn computer_at(
    host: &mut dyn ServerHost,
    dimension: mod_api::DimensionKey,
    at: [i32; 3],
) -> Option<(String, mod_api::BlockEntityRef)> {
    let name = dimension.id(host)?;
    let level = host.level(&name)?;
    let block = level.block(host, at)?;
    let id = block.id(host).to_string();
    if !family::is_computer(&id) {
        return None;
    }
    let entity = host.block_entity(level, at)?;
    Some((id, entity))
}

// ---------------------------------------------------------------------------
// The peripheral lookup a running program performs
// ---------------------------------------------------------------------------

/// The level a computer is in, for a tick that is given no level: the one `in_place` names (the
/// levels the game is acting on, after parked ones), the same helper `bigreactors` and
/// `pneumaticcraft` use. A tick fires for one level, so the first level in place is that one.
fn in_place_level(host: &dyn ServerHost) -> Option<LevelRef> {
    host.levels()
        .list_levels()
        .into_iter()
        .find(|level| level.in_place(host))
}

/// The `facing` of the computer at `pos`, read from its block state: the API reads a *position's*
/// property, and this glue has the state string (`screen::facing_of` is the tested parser).
fn facing_at(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> String {
    level
        .block_state(host, pos)
        .and_then(|state| host.block_state_string(state))
        .as_deref()
        .and_then(screen::facing_of)
        .unwrap_or("north")
        .to_owned()
}

/// The [`Direction`] a normal is, for the capability lookup's `side`.
fn direction_of(normal: [i32; 3]) -> Option<Direction> {
    Direction::ALL
        .into_iter()
        .find(|direction| direction.normal() == normal)
}

/// The monitor at `at` in `dimension`, with its block id, when one is
/// there: the `screen` readout's monitor half (slice 35).
fn monitor_screen(
    host: &mut dyn ServerHost,
    dimension: mod_api::DimensionKey,
    at: [i32; 3],
) -> Option<String> {
    let name = dimension.id(host)?;
    let level = host.level(&name)?;
    let block = level.block(host, at)?;
    let id = block.id(host).to_string();
    if !monitor::is_monitor(&id) {
        return None;
    }
    let entity = host.block_entity(level, at)?;
    let data = entity.data(host)?;
    let state = monitor::state_in(&data, id == monitor::MONITORS[1]);
    Some(commands::screen_json(
        &id,
        at,
        true,
        false,
        state.lines(),
        None,
    ))
}

/// The world a running program sees: the six blocks beside the computer, asked for
/// `computercraft:peripheral`.
struct Lookup<'a> {
    host: &'a mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    facing: String,
    /// This computer's persistent id (-1 until allocated).
    computer_id: i64,
    /// The sides rednet is open on (folded back into the record after the run).
    rednet_open: Vec<String>,
    /// The (protocol, hostname) pairs this computer hosts.
    rednet_hosts: Vec<(String, String)>,
    /// Dedup keys of sends already delivered (replay must not re-deliver).
    rednet_sent: Vec<String>,
    /// This invocation's timers/alarms, seeded from the saved compound and
    /// folded back after the run.
    timers: timers::Timers,
    /// The recorded clock state, seeded from the saved compound and folded
    /// back after the run (slice 31).
    clock: clock::Clock,
    /// `os.queueEvent` calls recorded this invocation, likewise.
    queued: events::Queued,
    /// This computer's label, likewise.
    label: Option<String>,
    /// A shutdown/reboot request from the run, folded back after it.
    power: Option<runtime::PowerRequest>,
    /// Rednet messages this program queued to itself (loopback), applied to
    /// its own event queue after the tick's run.
    loopback: Vec<events::Event>,
    /// The working copies of the monitors this pass touched, by block
    /// position, seeded from the invocation snapshot (slice 35) and
    /// committed to their block entities when the pass ends.
    monitors: std::collections::BTreeMap<[i32; 3], monitor::MonitorState>,
    /// Each touched monitor's state as this invocation first found it:
    /// folded into the computer's snapshot only while the invocation
    /// suspends, so a replay re-derives its writes exactly once.
    monitor_initial: std::collections::BTreeMap<[i32; 3], monitor::MonitorState>,
}

/// One rednet peer a scan found: a computer with an id and rednet open,
/// and the modem kinds its open sides currently reach.
struct RednetPeer {
    pos: [i32; 3],
    id: i64,
    hosts: Vec<(String, String)>,
    wireless: bool,
    wired: bool,
}

impl Lookup<'_> {
    /// The modem kinds the computer at `at` (facing `facing`) reaches on its
    /// rednet-open sides right now: (wireless, wired). A side whose neighbour
    /// is no modem block, or answers no peripheral (an idle cable), counts
    /// for neither, matching `rednet.isOpen`'s modem check.
    fn modem_kinds(&mut self, at: [i32; 3], facing: &str, sides: &[String]) -> (bool, bool) {
        let (mut wireless, mut wired) = (false, false);
        for side in sides {
            let Some((neighbour_at, _)) = peripheral::neighbour(at, facing, side) else {
                continue;
            };
            let Some(block) = self.level.block(&*self.host, neighbour_at) else {
                continue;
            };
            let id = block.id(&*self.host);
            if !modem::is_modem(&id) {
                continue;
            }
            let normal = [
                neighbour_at[0] - at[0],
                neighbour_at[1] - at[1],
                neighbour_at[2] - at[2],
            ];
            let Some(direction) = direction_of(normal) else {
                continue;
            };
            if self
                .level
                .capability(
                    &mut *self.host,
                    &peripheral::PERIPHERAL,
                    neighbour_at,
                    Some(direction.opposite()),
                )
                .is_none()
            {
                continue;
            }
            if modem::is_wireless_block(&id) {
                wireless = true;
            } else {
                wired = true;
            }
        }
        (wireless, wired)
    }

    /// Every rednet peer in wireless range of this computer: computers with
    /// a persistent id and rednet open on some side, with the modem kinds
    /// those sides reach. The scan mirrors `modem_world`'s radius walk; the
    /// computers are read from whichever level reports their block entity.
    fn rednet_peers(&mut self) -> Vec<RednetPeer> {
        let radius = modem_net::WIRELESS_RANGE as i32;
        let levels = self.host.levels().list_levels();
        let mut peers = Vec::new();
        for dx in -radius..=radius {
            for dy in -radius..=radius {
                for dz in -radius..=radius {
                    let at = [self.pos[0] + dx, self.pos[1] + dy, self.pos[2] + dz];
                    if at == self.pos {
                        continue;
                    }
                    let Some(block) = self.level.block(&*self.host, at) else {
                        continue;
                    };
                    if !family::is_computer(&block.id(&*self.host)) {
                        continue;
                    }
                    let Some((_, data)) = read_at(&mut *self.host, &levels, at) else {
                        continue;
                    };
                    let peer = Computer::read(&data);
                    let (Some(id), false) = (peer.id, peer.rednet_open.is_empty()) else {
                        continue;
                    };
                    let facing = facing_at(&*self.host, self.level, at);
                    let (wireless, wired) = self.modem_kinds(at, &facing, &peer.rednet_open);
                    if !wireless && !wired {
                        continue;
                    }
                    peers.push(RednetPeer {
                        pos: at,
                        id,
                        hosts: peer.rednet_hosts,
                        wireless,
                        wired,
                    });
                }
            }
        }
        peers
    }

    /// Enqueues `event` on the peer computer at `at` (whoever reports its
    /// block entity), the same write the modem router's `receive` performs.
    fn deliver_rednet(&mut self, at: [i32; 3], event: events::Event) {
        for level in self.host.levels().list_levels() {
            let Some(entity) = self.host.block_entity(level, at) else {
                continue;
            };
            let Some(data) = entity.data(&*self.host) else {
                continue;
            };
            let mut peer = Computer::read(&data);
            events::enqueue(&mut peer.events, event);
            let mut saved = data;
            peer.write(&mut saved);
            let _ = entity.merge_data(&mut *self.host, saved);
            self.host.block_entity_sync(at);
            return;
        }
    }

    /// The peripheral `side` reaches, asked through the face of it the computer touches (a
    /// neighbour is reached from the side that looks back at us, as a pipe asks a tank).
    fn peripheral(&mut self, side: &str) -> Option<Capability<dyn peripheral::Peripheral>> {
        self.neighbour_block(side)
            .and_then(|(at, capability)| capability.map(|found| (at, found)))
            .map(|(_, found)| found)
    }

    /// The working state of the monitor at `at`, loading it on first
    /// touch this invocation: from the invocation snapshot when one
    /// exists (a replayed pass), else from the monitor's block entity.
    /// The initial state is captured into `monitor_initial` so a
    /// suspended invocation replays from the same starting point.
    fn monitor_state(&mut self, at: [i32; 3], advanced: bool) -> &mut monitor::MonitorState {
        if !self.monitors.contains_key(&at) {
            let initial = self
                .monitor_initial
                .get(&at)
                .cloned()
                .unwrap_or_else(|| self.load_monitor(at, advanced));
            self.monitor_initial
                .entry(at)
                .or_insert_with(|| initial.clone());
            self.monitors.insert(at, initial);
        }
        self.monitors
            .get_mut(&at)
            .expect("the monitor state was just inserted")
    }

    /// A monitor's persisted state from its block entity, or a fresh
    /// state where no entity answers (a monitor placed before the type
    /// existed).
    fn load_monitor(&mut self, at: [i32; 3], advanced: bool) -> monitor::MonitorState {
        for level in self.host.levels().list_levels() {
            if let Some(data) = self
                .host
                .block_entity(level, at)
                .and_then(|entity| entity.data(&*self.host))
            {
                return monitor::state_in(&data, advanced);
            }
        }
        monitor::MonitorState::new(advanced)
    }

    /// The peripheral `side` reaches, with the block position it stood at.
    fn neighbour_block(&mut self, side: &str) -> Option<(BlockPos, FoundPeripheral)> {
        let (at, normal) = peripheral::neighbour(self.pos, &self.facing, side)?;
        let direction = direction_of(normal)?;
        Some((
            at,
            self.level.capability(
                &mut *self.host,
                &peripheral::PERIPHERAL,
                at,
                Some(direction.opposite()),
            ),
        ))
    }
}

/// A block position in the world a program looks out at.
type BlockPos = [i32; 3];

/// What the capability lookup answered at one neighbour: a peripheral, or nothing that answers.
type FoundPeripheral = Option<Capability<dyn peripheral::Peripheral>>;

impl runtime::World for Lookup<'_> {
    fn peripheral_type(&mut self, side: &str) -> Option<String> {
        self.peripheral(side).map(|found| found.peripheral_type())
    }

    fn peripheral_methods(&mut self, side: &str) -> Option<Vec<String>> {
        self.peripheral(side).map(|found| found.methods())
    }

    fn peripheral_call(
        &mut self,
        side: &str,
        method: &str,
        arguments: &[runtime::LuaValue],
    ) -> Result<runtime::LuaValue, String> {
        Ok(self
            .peripheral_call_multi(side, method, arguments)?
            .into_iter()
            .next()
            .unwrap_or(runtime::LuaValue::Nil))
    }

    fn peripheral_call_multi(
        &mut self,
        side: &str,
        method: &str,
        arguments: &[runtime::LuaValue],
    ) -> Result<Vec<runtime::LuaValue>, String> {
        let Some((at, Some(found))) = self.neighbour_block(side) else {
            return Ok(vec![runtime::LuaValue::Nil]);
        };
        // Slice 35: a monitor's term methods run over its own terminal
        // state, which the read-only handler cannot hold. The state
        // machine owns every method it recognises; anything else falls
        // through to the handler's one-value answer (and its refusal).
        if found.peripheral_type() == monitor::MONITOR_TYPE {
            let advanced = self
                .level
                .block(&*self.host, at)
                .is_some_and(|block| block.id(&*self.host) == monitor::MONITORS[1]);
            let answered = {
                let state = self.monitor_state(at, advanced);
                state.apply(method, arguments)
            };
            if let Some(result) = answered {
                return result;
            }
        }
        match found.call(&mut *self.host, at, method, arguments) {
            Some(Ok(value)) => Ok(vec![value]),
            Some(Err(error)) => Err(error),
            None => Err(format!(
                "attempt to call a nil value (method '{method}' of {})",
                found.peripheral_type()
            )),
        }
    }

    fn computer_id(&mut self) -> i64 {
        self.computer_id
    }

    fn rednet_open(&mut self, side: &str) -> Result<(), String> {
        // The artefact: a side reaching no modem is `No such modem: <side>`.
        // This port's modem type is namespaced (`computercraft:modem`, as
        // `peripheral.getType` answers it everywhere in this package).
        if self.peripheral_type(side).as_deref() != Some(modem::MODEM_TYPE) {
            return Err(format!("No such modem: {side}"));
        }
        if !self.rednet_open.iter().any(|open| open == side) {
            self.rednet_open.push(side.to_owned());
        }
        Ok(())
    }

    fn rednet_close(&mut self, side: Option<&str>) -> Result<(), String> {
        match side {
            Some(side) => {
                if self.peripheral_type(side).as_deref() != Some(modem::MODEM_TYPE) {
                    return Err(format!("No such modem: {side}"));
                }
                self.rednet_open.retain(|open| open != side);
                Ok(())
            }
            None => {
                self.rednet_open.clear();
                Ok(())
            }
        }
    }

    fn rednet_is_open(&mut self, side: Option<&str>) -> bool {
        match side {
            Some(side) => {
                self.rednet_open.iter().any(|open| open == side)
                    && self.peripheral_type(side).as_deref() == Some(modem::MODEM_TYPE)
            }
            None => {
                // Any open side whose modem is still there (upstream checks
                // every attached modem the same way).
                let sides = self.rednet_open.clone();
                sides.iter().any(|open| self.rednet_is_open(Some(open)))
            }
        }
    }

    fn rednet_send(
        &mut self,
        recipient: i64,
        message: &runtime::LuaValue,
        protocol: Option<&str>,
    ) -> bool {
        if self.rednet_open.is_empty() || self.computer_id < 0 {
            return false;
        }
        let (sender_wireless, sender_wired) =
            self.modem_kinds(self.pos, &self.facing.clone(), &self.rednet_open.clone());
        if !sender_wireless && !sender_wired {
            return false;
        }
        // Deterministic replay: a run that resumes re-runs this send; the
        // saved dedup key answers "sent" again without delivering twice.
        let key = rednet::sent_key(recipient, message, protocol);
        if self.rednet_sent.contains(&key) {
            return true;
        }
        self.rednet_sent.push(key);
        if self.rednet_sent.len() > 64 {
            self.rednet_sent.remove(0);
        }
        let event = events::Event::rednet_message(self.computer_id, message.clone(), protocol);
        if recipient == self.computer_id {
            // Loopback: the artefact queues the event to itself; this tick
            // folds it into the computer's own queue after the run.
            self.loopback.push(event);
            return true;
        }
        let broadcast = recipient == rednet::CHANNEL_BROADCAST;
        for peer in self.rednet_peers() {
            if !broadcast && peer.id != recipient {
                continue;
            }
            let travelled = {
                let from = [
                    f64::from(self.pos[0]) + 0.5,
                    f64::from(self.pos[1]) + 0.5,
                    f64::from(self.pos[2]) + 0.5,
                ];
                let to = [
                    f64::from(peer.pos[0]) + 0.5,
                    f64::from(peer.pos[1]) + 0.5,
                    f64::from(peer.pos[2]) + 0.5,
                ];
                let (dx, dy, dz) = (to[0] - from[0], to[1] - from[1], to[2] - from[2]);
                (dx * dx + dy * dy + dz * dz).sqrt()
            };
            if !rednet::delivery_eligible(
                sender_wireless,
                sender_wired,
                peer.wireless,
                peer.wired,
                travelled,
            ) {
                continue;
            }
            self.deliver_rednet(peer.pos, event.clone());
        }
        // The artefact's `sent`: an open modem transmitted, whether or not a
        // peer was in reach to hear it.
        true
    }

    fn rednet_host(&mut self, protocol: &str, hostname: &str) -> Result<(), String> {
        if hostname == "localhost" {
            return Err("Reserved hostname".to_owned());
        }
        let already = self
            .rednet_hosts
            .iter()
            .any(|(registered, host)| registered == protocol && host == hostname);
        if already {
            return Ok(());
        }
        // The artefact checks the network before registering; a peer already
        // hosting this name for this protocol is `Hostname in use`.
        let in_use = self
            .rednet_lookup(protocol, Some(hostname))
            .iter()
            .any(|id| *id != self.computer_id);
        if in_use {
            return Err("Hostname in use".to_owned());
        }
        self.rednet_hosts
            .retain(|(registered, _)| registered != protocol);
        self.rednet_hosts
            .push((protocol.to_owned(), hostname.to_owned()));
        Ok(())
    }

    fn rednet_unhost(&mut self, protocol: &str) {
        self.rednet_hosts
            .retain(|(registered, _)| registered != protocol);
    }

    fn start_timer(&mut self, seconds: f64) -> Result<i64, String> {
        self.timers.start(seconds)
    }

    fn cancel_timer(&mut self, id: i64) -> bool {
        self.timers.cancel(id)
    }

    fn set_alarm(&mut self, time: f64) -> Result<i64, String> {
        // The remaining ticks are read from the level's clock once, when the
        // alarm is set; a later `/time set` does not retarget it (recorded).
        let now = self
            .level
            .day_time(&*self.host)
            .ok_or_else(|| "the world clock is not available".to_owned())?;
        self.timers.set_alarm(time, now)
    }

    fn cancel_alarm(&mut self, id: i64) -> bool {
        self.timers.cancel_alarm(id)
    }

    fn queue_event(&mut self, event: events::Event) -> Result<(), String> {
        self.queued.offer(event, &mut self.loopback);
        Ok(())
    }

    fn computer_label(&mut self) -> Option<String> {
        self.label.clone()
    }

    fn set_computer_label(&mut self, label: Option<String>) {
        self.label = label;
    }

    fn os_clock(&mut self) -> Result<f64, String> {
        Ok(self.clock.clock())
    }

    fn ingame_day_time(&mut self) -> Result<i64, String> {
        // The same level clock `set_alarm` reads; the recorded sample wins
        // on replay, so the host read only matters for a new sample.
        let now = self.level.day_time(&*self.host);
        self.clock
            .day_time(now)
            .ok_or_else(|| "the world clock is not available".to_owned())
    }

    fn shutdown_computer(&mut self) {
        self.power = Some(runtime::PowerRequest::Shutdown);
    }

    fn reboot_computer(&mut self) {
        self.power = Some(runtime::PowerRequest::Reboot);
    }

    fn rednet_lookup(&mut self, protocol: &str, hostname: Option<&str>) -> Vec<i64> {
        let mut ids = Vec::new();
        if rednet::host_matches(&self.rednet_hosts, protocol, hostname) {
            ids.push(self.computer_id);
        }
        if self.rednet_open.is_empty() {
            return ids;
        }
        let (sender_wireless, sender_wired) =
            self.modem_kinds(self.pos, &self.facing.clone(), &self.rednet_open.clone());
        if !sender_wireless && !sender_wired {
            return ids;
        }
        let from = [
            f64::from(self.pos[0]) + 0.5,
            f64::from(self.pos[1]) + 0.5,
            f64::from(self.pos[2]) + 0.5,
        ];
        for peer in self.rednet_peers() {
            if !rednet::host_matches(&peer.hosts, protocol, hostname) {
                continue;
            }
            let to = [
                f64::from(peer.pos[0]) + 0.5,
                f64::from(peer.pos[1]) + 0.5,
                f64::from(peer.pos[2]) + 0.5,
            ];
            let (dx, dy, dz) = (to[0] - from[0], to[1] - from[1], to[2] - from[2]);
            let travelled = (dx * dx + dy * dy + dz * dz).sqrt();
            if rednet::delivery_eligible(
                sender_wireless,
                sender_wired,
                peer.wireless,
                peer.wired,
                travelled,
            ) {
                ids.push(peer.id);
            }
        }
        ids
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_argument_survives_the_saved_event_encoding() {
        let table = runtime::LuaValue::array(vec![
            runtime::LuaValue::Number(1.0),
            runtime::LuaValue::Str("x".to_owned()),
        ]);
        let event = events::Event {
            name: "rednet_message".to_owned(),
            args: vec![table, runtime::LuaValue::Number(2.0)],
        };
        assert_eq!(decode_event(&encode_event(&event)), Some(event));
    }

    #[test]
    fn timer_state_survives_the_saved_compound() {
        let mut computer = Computer::fresh();
        let mut timers = timers::Timers::default();
        let first = timers.start(2.0).expect("a timer starts");
        let second = timers.start(1.0).expect("a timer starts");
        assert!(timers.cancel(second));
        timers.set_alarm(6.1, 0).expect("an alarm sets");
        for _ in 0..7 {
            timers.tick();
        }
        timers.begin_run();
        computer.timers = timers;
        computer.wait_timer = Some(first);
        let mut nbt = Compound::new();
        computer.write(&mut nbt);
        let back = Computer::read(&nbt);
        assert_eq!(back.timers, computer.timers);
        assert_eq!(back.wait_timer, Some(first));
        // The remaining ticks are the deadline that survives: 40 - 7 left.
        assert_eq!(back.timers.pending[0].left, 33);
    }

    #[test]
    fn os_state_survives_the_saved_compound() {
        // Slice 31: the label, the clock tick counter and samples, and the
        // queueEvent call count ride the saved compound like the timers.
        let mut computer = Computer::fresh();
        computer.label = Some("osprobe".to_owned());
        computer.clock.ticks = 123;
        computer.clock.clock_samples = vec![0, 100];
        computer.clock.day_samples = vec![1_000];
        computer.queued.recorded = 2;
        let mut nbt = Compound::new();
        computer.write(&mut nbt);
        let back = Computer::read(&nbt);
        assert_eq!(back.label.as_deref(), Some("osprobe"));
        assert_eq!(back.clock.ticks, 123);
        assert_eq!(back.clock.clock_samples, [0, 100]);
        assert_eq!(back.clock.day_samples, [1_000]);
        assert_eq!(back.queued.recorded, 2);
        // A cleared label removes the key rather than saving an empty one.
        let cleared = Computer::fresh();
        cleared.write(&mut nbt);
        assert_eq!(Computer::read(&nbt).label, None);
    }

    #[test]
    fn a_data_metatable_survives_the_saved_event_encoding() {
        // Slice 26: a metatable holding only data (here a table-form
        // `__index`) round-trips the saved queue deterministically, entries
        // and metatable alike. A metamethod function has no snapshot form
        // (see `encode_value`); replay re-mints it instead.
        let prototype = runtime::LuaValue::table(vec![(
            runtime::LuaValue::Str("y".to_owned()),
            runtime::LuaValue::Number(2.0),
        )])
        .expect("a prototype table");
        let metatable = runtime::LuaValue::table(vec![(
            runtime::LuaValue::Str("__index".to_owned()),
            prototype,
        )])
        .expect("a metatable");
        let mut table = runtime::LuaValue::table(vec![(
            runtime::LuaValue::Str("x".to_owned()),
            runtime::LuaValue::Number(1.0),
        )])
        .expect("a table");
        table
            .set_metatable(Some(metatable))
            .expect("the metatable attaches");
        let event = events::Event {
            name: "rednet_message".to_owned(),
            args: vec![table],
        };
        assert_eq!(decode_event(&encode_event(&event)), Some(event));
    }

    #[test]
    fn a_monitor_snapshot_survives_the_saved_compound() {
        // Slice 35: the invocation snapshot a suspended program replays
        // from rides the computer's saved compound like the timers.
        let mut computer = Computer::fresh();
        let mut state = monitor::MonitorState::new(true);
        state.apply("write", &[runtime::LuaValue::Str("hi".to_owned())]);
        state.apply("setTextScale", &[runtime::LuaValue::Number(2.0)]);
        computer.monitor_snapshot = vec![([214, 101, -6], state)];
        let mut nbt = Compound::new();
        computer.write(&mut nbt);
        let back = Computer::read(&nbt);
        assert_eq!(back.monitor_snapshot, computer.monitor_snapshot);
        assert_eq!(back.monitor_snapshot[0].1.lines(), ["hi"]);
        assert_eq!(back.monitor_snapshot[0].1.cursor_pos(), (3, 1));
        assert_eq!(back.monitor_snapshot[0].1.scale(), 2.0);
        assert!(Computer::fresh().monitor_snapshot.is_empty());
    }

    #[test]
    fn scalar_arguments_keep_their_saved_encoding() {
        // The pre-table shapes (`t`/`v` compounds) decode back to the same scalars.
        let event = events::Event::modem_message(65_536, 65_537, "hello", 3.0);
        assert_eq!(decode_event(&encode_event(&event)), Some(event));
    }
}
