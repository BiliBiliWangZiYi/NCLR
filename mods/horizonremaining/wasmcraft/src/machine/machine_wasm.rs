//! Horizon WASM compatibility facade for wasmCraft's computer runtime.
//!
//! The upstream runtime embeds Wasmtime 50 to execute a second WebAssembly guest inside the mod.
//! Horizon mods already run as `wasm32-unknown-unknown`; Wasmtime's mmap/JIT layer is unavailable
//! there and cannot be nested by ABI 1. Blocks, terminals, networking metadata, disk models, addon
//! registration, editors and the client protocol remain compiled. Machines report a halted runtime
//! instead of pretending to execute programs.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

use crate::abi::Value;

use super::fs::{Mount, Rom};
use super::hibernate::Snapshot;
use super::terminal::Terminal;

pub const TICKS_PER_SECOND: u64 = 20;
pub const YIELD_TIMEOUT_TICKS: u64 = 7 * TICKS_PER_SECOND;
pub const MAX_EVENTS: usize = 256;
pub const SIDES: [&str; 6] = ["top", "bottom", "left", "right", "front", "back"];

pub const UNAVAILABLE: &str =
    "wasmCraft nested WebAssembly execution is unavailable in Horizon WASM (Wasmtime requires native mmap/JIT)";

pub trait World {
    fn call(&mut self, id: u32, device: &str, method: &str, args: &[Value]) -> Result<Vec<Value>, String>;
    fn completion_delay(&self, _device: &str, _method: &str) -> u64 {
        0
    }
    fn time_of_day(&mut self) -> Option<(f64, u32)> {
        None
    }
}

pub trait Devices: Send + Sync {
    fn call(&self, computer: u32, device: &str, method: &str, args: &[Value]) -> Option<Result<Vec<Value>, String>>;
}

pub struct NoWorld;
impl World for NoWorld {
    fn call(&mut self, _: u32, device: &str, _: &str, _: &[Value]) -> Result<Vec<Value>, String> {
        Err(format!("No such device {device}"))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Redstone {
    pub inputs: [u8; 6],
    pub outputs: [u8; 6],
}

#[derive(Clone)]
pub struct Events(Arc<()>);

impl Events {
    pub fn queue(&self, _event: Vec<Value>) {}
}

#[derive(Clone)]
pub struct Host {
    stamp: u64,
}

impl Host {
    pub fn new(boot_wasm: &[u8], rom: Rom) -> Result<Self, String> {
        Ok(Self {
            stamp: {
                let _ = rom;
                super::hibernate::stamp(boot_wasm)
            },
        })
    }

    pub fn tick(&self) {}

    pub fn stamp(&self) -> u64 {
        self.stamp
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Off,
    Running,
    Halted(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hibernate {
    Freeze,
    Checkpoint,
}

#[derive(Clone, Debug)]
pub struct MachineConfig {
    pub id: u32,
    pub label: Option<String>,
    pub root: PathBuf,
    pub term_size: (usize, usize),
    pub colour: bool,
    pub disk_capacity: u64,
    pub memory_limit: usize,
    pub turtle: bool,
}

impl MachineConfig {
    pub fn new(id: u32, root: impl Into<PathBuf>) -> Self {
        Self {
            id,
            label: None,
            root: root.into(),
            term_size: super::terminal::COMPUTER_SIZE,
            colour: true,
            disk_capacity: super::fs::DEFAULT_CAPACITY,
            memory_limit: 64 << 20,
            turtle: false,
        }
    }
}

struct SharedState {
    label: Option<String>,
    status: Status,
    redstone: Redstone,
    resume_pending: bool,
}

pub struct Machine {
    config: MachineConfig,
    shared: Arc<Mutex<SharedState>>,
    terminal: Mutex<Terminal>,
    events_marker: Arc<()>,
    stop: Arc<(Mutex<bool>, Condvar)>,
    boots: AtomicU64,
    starts: AtomicU64,
    clock: AtomicU64,
    disconnected: AtomicBool,
}

impl Machine {
    pub fn new(_host: &Host, config: MachineConfig) -> Self {
        let label = config.label.clone();
        let term_size = config.term_size;
        let colour = config.colour;
        Self {
            config,
            shared: Arc::new(Mutex::new(SharedState {
                label,
                status: Status::Off,
                redstone: Redstone::default(),
                resume_pending: false,
            })),
            terminal: Mutex::new(Terminal::new(term_size.0, term_size.1, colour)),
            events_marker: Arc::new(()),
            stop: Arc::new((Mutex::new(false), Condvar::new())),
            boots: AtomicU64::new(0),
            starts: AtomicU64::new(0),
            clock: AtomicU64::new(0),
            disconnected: AtomicBool::new(false),
        }
    }

    pub fn id(&self) -> u32 {
        self.config.id
    }
    pub fn label(&self) -> Option<String> {
        self.shared.lock().unwrap().label.clone()
    }
    pub fn set_label(&self, label: Option<String>) {
        self.shared.lock().unwrap().label = label;
    }
    pub fn set_mounts(&self, _mounts: Vec<Mount>) {}
    pub fn status(&self) -> Status {
        self.shared.lock().unwrap().status.clone()
    }
    pub fn is_on(&self) -> bool {
        self.status() != Status::Off
    }
    pub fn terminal(&self) -> MutexGuard<'_, Terminal> {
        self.terminal.lock().unwrap()
    }
    pub fn uptime_ticks(&self) -> u64 {
        self.clock.load(Ordering::Relaxed)
    }
    pub fn queue_event(&self, _name: &str, _args: impl IntoIterator<Item = Value>) {}
    pub fn turn_on(&mut self) {
        let mut state = self.shared.lock().unwrap();
        state.status = Status::Halted(UNAVAILABLE.to_owned());
        let mut terminal = self.terminal.lock().unwrap();
        terminal.reset();
        let text = "wasmCraft computer runtime is unavailable in Horizon WASM.\nWasmtime cannot be nested inside this mod sandbox.";
        terminal.write(text.as_bytes());
    }
    pub fn shutdown(&mut self) {
        let mut state = self.shared.lock().unwrap();
        state.status = Status::Off;
        self.terminal.lock().unwrap().reset();
    }
    pub fn reboot(&mut self) {
        self.shutdown();
        self.turn_on();
    }
    pub fn set_devices(&self, _devices: Arc<dyn Devices>) {}
    pub fn set_turtle(&self, _body: Option<Arc<Mutex<super::turtle::Turtle>>>) {}
    pub fn set_redstone_inputs(&self, inputs: [u8; 6]) {
        self.shared.lock().unwrap().redstone.inputs = inputs;
    }
    pub fn redstone_outputs(&self) -> [u8; 6] {
        if self.is_on() {
            self.shared.lock().unwrap().redstone.outputs
        } else {
            [0; 6]
        }
    }
    pub fn clock_ticks(&self) -> u64 {
        self.clock.load(Ordering::SeqCst)
    }
    pub fn events(&self) -> Events {
        Events(Arc::clone(&self.events_marker))
    }
    pub fn set_resume(&self, _snapshot: Snapshot) {
        self.shared.lock().unwrap().resume_pending = true;
    }
    pub fn boots(&self) -> u32 {
        self.boots.load(Ordering::SeqCst) as u32
    }
    pub fn starts(&self) -> u32 {
        self.starts.load(Ordering::SeqCst) as u32
    }
    pub fn hibernate(&mut self, _mode: Hibernate, _timeout: Duration) -> Option<Snapshot> {
        None
    }
    pub fn request_hibernate(&mut self, _mode: Hibernate) -> bool {
        false
    }
    pub fn finish_hibernate(&mut self, _timeout: Duration) -> Option<Snapshot> {
        None
    }
    pub fn join(&mut self) {
        self.disconnected.store(true, Ordering::SeqCst);
        let (lock, cv) = &*self.stop;
        let mut stopped = lock.lock().unwrap();
        *stopped = true;
        cv.notify_all();
    }
    pub fn tick(&mut self, _world: &mut dyn World) {
        if self.is_on() {
            self.clock.fetch_add(1, Ordering::SeqCst);
        }
    }
}

impl Drop for Machine {
    fn drop(&mut self) {
        self.join();
    }
}
