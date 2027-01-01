// From wasmCraft 0.3.1 (Copyright 2026 botbehavior, Apache-2.0), changed for Mainframe: see NOTICE.
//! What a program reaches outside its computer: the peripherals at its sides, and a turtle's body.

use super::*;

/// A peripheral beside a computer or on a turtle: one of ours, by its type, or another mod's.
#[derive(Clone)]
pub(super) enum Found {
    Ours(&'static str),
    Theirs(Arc<dyn PeripheralType>),
}

/// The peripheral blocks on each side of a computer: (side, type).
pub(super) fn scan_peripherals(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3], front: Direction) -> Vec<(&'static str, Found)> {
    let mut out = Vec::new();
    for side in SIDES {
        let Some(dir) = side_dir(side, front) else { continue };
        let block = level
            .block_state(host, offset(pos, dir))
            .and_then(|s| host.block_state_string(s))
            .unwrap_or_default();
        let id = block.split('[').next().unwrap_or("");
        if id == crate::computers::WIRELESS_MODEM {
            out.push((side, Found::Ours("modem")));
        } else if id == crate::computers::MONITOR {
            out.push((side, Found::Ours("monitor")));
        } else if id == crate::computers::DISK_DRIVE {
            out.push((side, Found::Ours("drive")));
        } else if let Some(p) = peripheral::block(id) {
            out.push((side, Found::Theirs(p)));
        }
    }
    out
}

/// What a computer block reaches in the world on the main thread, during its tick: a turtle's body
/// and the blocks around it, and the time of day. Everything else it reaches at once, from its own
/// thread, through [`GameDevices`].
pub(super) struct BlockWorld<'a> {
    pub(super) host: &'a mut dyn ServerHost,
    pub(super) level: LevelRef,
    /// A turtle's body, for a turtle.
    pub(super) turtle: Option<&'a mut Turtle>,
    /// Other mods' peripherals beside it or on it.
    pub(super) theirs: &'a peripheral::Beside,
}

impl World for BlockWorld<'_> {
    /// The answer reaches the program a tick after it's due and what it asks next runs a tick later still, so
    /// one less than the action takes: moves follow each other without a stop.
    fn completion_delay(&self, device: &str, _: &str) -> u64 {
        if device == "turtle" { self.turtle.as_ref().map_or(0, |t| t.busy.saturating_sub(1)) } else { 0 }
    }

    fn call(&mut self, computer: u32, device: &str, method: &str, args: &[Value]) -> Result<Vec<Value>, String> {
        if (device, method) == ("peripheral", "call") {
            return self.theirs.call(self.host, self.level, self.turtle.as_deref_mut(), computer, args);
        }
        match (device, self.turtle.as_deref_mut()) {
            ("turtle", Some(body)) => {
                let mut world = crate::computers::turtle_world::GameTurtle { host: &mut *self.host, level: self.level };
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
    pub(super) hub: Hub,
    pub(super) live: Mutex<Live>,
}

#[derive(Default)]
pub(super) struct Live {
    pub(super) monitors: Monitors,
    pub(super) drives: HashMap<(&'static str, [i32; 3]), Drive>,
    /// Each computer's peripherals, as its last tick found them.
    pub(super) attached: HashMap<u32, ComputerPeripherals>,
}

pub(super) struct ComputerPeripherals {
    pub(super) dimension: &'static str,
    pub(super) peripherals: Vec<Peripheral>,
}

#[derive(Clone)]
pub(super) struct Peripheral {
    pub(super) side: &'static str,
    pub(super) kind: Kind,
    /// Its block. None for what a turtle carries.
    pub(super) pos: Option<[i32; 3]>,
}

#[derive(Clone)]
pub(super) enum Kind {
    Modem,
    /// A monitor block, and the screen it's part of (none until the block has ticked).
    Monitor(Option<Group>),
    /// A drive at `at`, with the name its disk is mounted under.
    Drive { at: [i32; 3], mount: Option<String> },
    /// Another mod's: its calls wait for the computer's tick ([`peripheral::Beside::call`]).
    Theirs(Arc<dyn PeripheralType>),
}

impl Kind {
    pub(super) fn name(&self) -> &'static str {
        match self {
            Kind::Modem => "modem",
            Kind::Monitor(_) => "monitor",
            Kind::Drive { .. } => "drive",
            Kind::Theirs(p) => p.kind(),
        }
    }

    fn methods(&self) -> Vec<Value> {
        match self {
            Kind::Modem => Network::methods(),
            Kind::Monitor(_) => MONITOR_METHODS.iter().map(|m| Value::str(m)).collect(),
            Kind::Drive { .. } => DRIVE_METHODS.iter().map(|m| Value::str(m)).collect(),
            Kind::Theirs(p) => p.methods().iter().map(Value::str).collect(),
        }
    }
}

impl Devices for GameDevices {
    fn call(&self, computer: u32, device: &str, method: &str, args: &[Value]) -> Option<Result<Vec<Value>, String>> {
        if device == "peripheral" {
            return self.peripheral(computer, method, args).transpose();
        }
        crate::computers::addon::call(computer, device, method, args)
    }
}

impl GameDevices {
    /// None for a call another mod answers, at the computer's next tick.
    fn peripheral(&self, id: u32, method: &str, args: &[Value]) -> Result<Option<Vec<Value>>, String> {
        let mut live = self.live.lock().unwrap();
        let Live { monitors, drives, attached } = &mut *live;
        let here = attached.get(&id);
        if method == "getNames" {
            let sides = here.into_iter().flat_map(|a| a.peripherals.iter().map(|p| Value::str(p.side)));
            return Ok(Some(vec![Value::list(sides)]));
        }
        let name = args.first().and_then(Value::as_str).unwrap_or("");
        let Some((dimension, p)) = here.and_then(|a| a.peripherals.iter().find(|p| p.side == name).map(|p| (a.dimension, p.clone())))
        else {
            return Err(format!("No peripheral attached on {name}"));
        };
        match method {
            "getType" => return Ok(Some(vec![Value::str(p.kind.name())])),
            "getMethods" => return Ok(Some(vec![Value::list(p.kind.methods())])),
            "call" => {}
            _ => return Err(format!("No such method {method}")),
        }
        let m = args.get(1).and_then(Value::as_str).unwrap_or("");
        let rest = args.get(2..).unwrap_or_default();
        match p.kind {
            Kind::Theirs(_) => return Ok(None),
            Kind::Modem => {
                drop(live);
                self.hub.modem_call(&ModemKey { computer: id, side: p.side.to_string() }, m, rest)
            }
            Kind::Monitor(group) => {
                let (out, resized) = monitors.call(dimension, group.ok_or("No monitor attached")?, m, rest)?;
                drop(live);
                if resized {
                    self.hub.notify(id, vec![Value::str("monitor_resize"), Value::str(p.side)]);
                }
                Ok(out)
            }
            Kind::Drive { at, mount } => drives.get_mut(&(dimension, at)).ok_or("No drive attached")?.call(mount, m, rest),
        }
        .map(Some)
    }
}
