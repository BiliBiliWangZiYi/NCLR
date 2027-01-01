// From wasmCraft 0.3.1 (Copyright 2026 botbehavior, Apache-2.0), changed for Mainframe: see NOTICE.
//! Boot a real computer on the Lua OS, drive it like the game does, and read its screen.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use crate::computers::machine::{rom, Host, Machine, MachineConfig, NoWorld, Value, World};

static N: AtomicU32 = AtomicU32::new(0);

pub struct TempDir(pub PathBuf);
impl TempDir {
    pub fn new() -> Self {
        let p = std::env::temp_dir().join(format!(
            "mainframe-test-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        TempDir(p)
    }
    pub fn path(&self) -> &Path {
        &self.0
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn host() -> Host {
    Host::new(rom::lua_os(), rom::rom()).expect("compile the Lua OS")
}

pub struct Rig {
    pub host: Host,
    pub machine: Machine,
    pub dir: TempDir,
    pub world: Box<dyn World>,
}

impl Rig {
    pub fn new() -> Self {
        Self::with_world(Box::new(NoWorld))
    }
    pub fn with_world(world: Box<dyn World>) -> Self {
        Self::with_config(world, |_| {})
    }
    pub fn with_config(world: Box<dyn World>, edit: impl FnOnce(&mut MachineConfig)) -> Self {
        let host = host();
        let dir = TempDir::new();
        let mut config = MachineConfig::new(1, dir.path());
        edit(&mut config);
        let machine = Machine::new(&host, config);
        Rig { host, machine, dir, world }
    }
    /// Put a file on the computer's drive before it boots.
    pub fn file(&self, name: &str, contents: &str) -> &Self {
        let p = self.dir.path().join(name);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, contents).unwrap();
        self
    }
    pub fn boot(&mut self) -> &mut Self {
        self.machine.turn_on();
        self
    }
    /// One game tick.
    pub fn tick(&mut self) {
        self.host.tick();
        self.machine.tick(self.world.as_mut());
        std::thread::sleep(Duration::from_millis(2));
    }
    pub fn screen(&self) -> String {
        self.machine.terminal().text_dump()
    }
    /// Tick until the screen contains `text`, or panic with the screen after `secs` of real time.
    pub fn wait_for(&mut self, text: &str, secs: u64) -> String {
        let start = Instant::now();
        loop {
            let s = self.screen();
            if s.contains(text) {
                return s;
            }
            if start.elapsed() > Duration::from_secs(secs) {
                panic!("timed out waiting for {text:?}; screen:\n{s}\nstatus: {:?}", self.machine.status());
            }
            self.tick();
        }
    }
    /// Tick until the screen satisfies `ok`.
    pub fn wait_until(&mut self, ok: impl Fn(&str) -> bool, secs: u64) -> String {
        let start = Instant::now();
        loop {
            let s = self.screen();
            if ok(&s) {
                return s;
            }
            if start.elapsed() > Duration::from_secs(secs) {
                panic!("timed out; screen:\n{s}\nstatus: {:?}", self.machine.status());
            }
            self.tick();
        }
    }
    pub fn ticks(&mut self, n: u32) {
        for _ in 0..n {
            self.tick();
        }
    }
    /// Type text as `char` events; a newline presses Enter.
    pub fn type_text(&mut self, text: &str) {
        for c in text.chars() {
            if c == '\n' {
                self.key(257);
            } else {
                self.machine.queue_event("char", [Value::from(c.to_string())]);
            }
            self.tick();
        }
    }
    pub fn key(&mut self, code: u32) {
        self.machine.queue_event("key", [Value::from(code), Value::Bool(false)]);
        self.machine.queue_event("key_up", [Value::from(code)]);
    }
}
