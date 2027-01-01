// From wasmCraft 0.3.1 (Copyright 2026 botbehavior, Apache-2.0), changed for Mainframe: see NOTICE.
//! Hibernation: a running computer saved whole, to carry on later where it was.
//!
//! The Lua OS waits for events in one place, `pull`, with no Lua running (lua-os runs the event loop and
//! the bios's programs wait in coroutines on Lua's heap). There, the guest's linear memory is its whole
//! state; with the machine's own state beside it (the event queue, timers, the screen, world calls not
//! yet made), a [`Snapshot`] is the computer. A fresh instance given the memory back and entered at
//! `wc_resume` carries on from that wait.
//!
//! A snapshot is only good for the boot image that made it: [`Snapshot::stamp`] names that image and
//! this mod's version, and a snapshot with another stamp is thrown away (the computer boots afresh).

use crate::computers::abi::{self, Value};

/// The file format's first bytes, with its version.
const MAGIC: &[u8; 8] = b"WCHIB\x00\x00\x01";
/// Memory is saved in pages of this size, an all-zero page as one byte.
const PAGE: usize = 4096;

/// A world call the guest made that the world hadn't run yet: it runs after the computer resumes.
#[derive(Clone, Debug, PartialEq)]
pub struct PendingCall {
    pub id: u32,
    pub device: String,
    pub method: String,
    pub args: Vec<Value>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    /// The boot image and mod version this was made by ([`stamp`]).
    pub stamp: u64,
    /// When it was made, in milliseconds since the Unix epoch.
    pub saved_at: u64,
    /// The guest's linear memory.
    pub memory: Vec<u8>,
    /// The computer's clock, in ticks since it booted.
    pub clock: u64,
    pub events: Vec<Vec<Value>>,
    /// Timers: (ID, ticks left).
    pub timers: Vec<(u32, u64)>,
    /// Alarms: (ID, in-game hour).
    pub alarms: Vec<(u32, f64)>,
    /// Finished world calls waiting out their delay: (ticks left, event).
    pub delayed: Vec<(u64, Vec<Value>)>,
    pub next_timer: u32,
    pub next_task: u32,
    pub calls: Vec<PendingCall>,
    pub redstone: [u8; 6],
    /// The screen ([`super::terminal::Terminal::save`]).
    pub screen: Vec<u8>,
    /// Each modem's open channels, by side (the game fills this in; the network isn't the machine's).
    pub channels: Vec<(String, Vec<u32>)>,
}

/// What snapshots made by this boot image, this ROM and this build of the mod are stamped with (FNV-1a).
/// The ROM counts because its programs are running in the saved memory, and an add-on's may have changed.
pub fn stamp(boot_wasm: &[u8], rom: super::fs::Rom) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let rom = rom.iter().flat_map(|(path, contents)| path.as_bytes().iter().chain(*contents));
    for b in boot_wasm.iter().chain(env!("CARGO_PKG_VERSION").as_bytes()).chain(rom) {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

struct SnapshotWriter(Vec<u8>);

impl SnapshotWriter {
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn u64(&mut self, v: u64) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn bytes(&mut self, v: &[u8]) {
        self.u32(v.len() as u32);
        self.0.extend_from_slice(v);
    }
    fn values(&mut self, v: &[Value]) {
        self.bytes(&abi::encode_values(v));
    }
}

struct SnapshotReader<'a>(&'a [u8]);

impl<'a> SnapshotReader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        if self.0.len() < n {
            return None;
        }
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        Some(a)
    }
    fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }
    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn u64(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }
    fn bytes(&mut self) -> Option<&'a [u8]> {
        let n = self.u32()? as usize;
        self.take(n)
    }
    fn string(&mut self) -> Option<String> {
        String::from_utf8(self.bytes()?.to_vec()).ok()
    }
    fn values(&mut self) -> Option<Vec<Value>> {
        abi::decode_values(self.bytes()?).ok()
    }
    /// A count of things that each take at least `min` bytes, refused if there can't be that many.
    fn count(&mut self, min: usize) -> Option<usize> {
        let n = self.u32()? as usize;
        (n.saturating_mul(min) <= self.0.len()).then_some(n)
    }
}

impl Snapshot {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = SnapshotWriter(Vec::with_capacity(self.memory.len() / 2 + 4096));
        w.0.extend_from_slice(MAGIC);
        w.u64(self.stamp);
        w.u64(self.saved_at);
        w.u64(self.clock);
        w.u32(self.next_timer);
        w.u32(self.next_task);
        w.0.extend_from_slice(&self.redstone);
        w.bytes(&self.screen);
        w.u32(self.events.len() as u32);
        for e in &self.events {
            w.values(e);
        }
        w.u32(self.timers.len() as u32);
        for (id, left) in &self.timers {
            w.u32(*id);
            w.u64(*left);
        }
        w.u32(self.alarms.len() as u32);
        for (id, at) in &self.alarms {
            w.u32(*id);
            w.u64(at.to_bits());
        }
        w.u32(self.delayed.len() as u32);
        for (left, e) in &self.delayed {
            w.u64(*left);
            w.values(e);
        }
        w.u32(self.calls.len() as u32);
        for c in &self.calls {
            w.u32(c.id);
            w.bytes(c.device.as_bytes());
            w.bytes(c.method.as_bytes());
            w.values(&c.args);
        }
        w.u32(self.channels.len() as u32);
        for (side, open) in &self.channels {
            w.bytes(side.as_bytes());
            w.u32(open.len() as u32);
            for c in open {
                w.u32(*c);
            }
        }
        // Memory last, page by page: most of a computer's memory is often still zero.
        w.u64(self.memory.len() as u64);
        for page in self.memory.chunks(PAGE) {
            if page.iter().all(|&b| b == 0) {
                w.u8(0);
            } else {
                w.u8(1);
                w.0.extend_from_slice(page);
            }
        }
        w.0
    }

    pub fn decode(bytes: &[u8]) -> Option<Snapshot> {
        let mut r = SnapshotReader(bytes);
        if r.take(MAGIC.len())? != MAGIC {
            return None;
        }
        let mut s = Snapshot {
            stamp: r.u64()?,
            saved_at: r.u64()?,
            clock: r.u64()?,
            next_timer: r.u32()?,
            next_task: r.u32()?,
            redstone: r.take(6)?.try_into().ok()?,
            screen: r.bytes()?.to_vec(),
            ..Snapshot::default()
        };
        for _ in 0..r.count(4)? {
            s.events.push(r.values()?);
        }
        for _ in 0..r.count(12)? {
            s.timers.push((r.u32()?, r.u64()?));
        }
        for _ in 0..r.count(12)? {
            s.alarms.push((r.u32()?, f64::from_bits(r.u64()?)));
        }
        for _ in 0..r.count(12)? {
            s.delayed.push((r.u64()?, r.values()?));
        }
        for _ in 0..r.count(16)? {
            s.calls.push(PendingCall { id: r.u32()?, device: r.string()?, method: r.string()?, args: r.values()? });
        }
        for _ in 0..r.count(8)? {
            let side = r.string()?;
            let open = (0..r.count(4)?).map(|_| r.u32()).collect::<Option<Vec<_>>>()?;
            s.channels.push((side, open));
        }
        let len = usize::try_from(r.u64()?).ok()?;
        if len % PAGE != 0 || len as u64 > (1u64 << 32) {
            return None;
        }
        s.memory = Vec::with_capacity(len);
        for _ in 0..len / PAGE {
            match r.u8()? {
                0 => s.memory.resize(s.memory.len() + PAGE, 0),
                1 => s.memory.extend_from_slice(r.take(PAGE)?),
                _ => return None,
            }
        }
        r.0.is_empty().then_some(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_snapshot_survives_encoding() {
        let mut memory = vec![0u8; PAGE * 3];
        memory[PAGE + 5] = 7;
        let s = Snapshot {
            stamp: 42,
            saved_at: 1_800_000_000_000,
            memory,
            clock: 1234,
            events: vec![vec![Value::str("timer"), Value::from(3u32)]],
            timers: vec![(3, 20)],
            alarms: vec![(4, 6.5)],
            delayed: vec![(8, vec![Value::str("task_complete"), Value::from(9u32), Value::Bool(true)])],
            next_timer: 3,
            next_task: 9,
            calls: vec![PendingCall { id: 9, device: "turtle".into(), method: "forward".into(), args: vec![] }],
            redstone: [0, 15, 0, 0, 3, 0],
            screen: vec![1, 2, 3],
            channels: vec![("left".into(), vec![65533, 7])],
        };
        let bytes = s.encode();
        // The two zero pages take a byte each.
        assert!(bytes.len() < PAGE + 512);
        assert_eq!(Snapshot::decode(&bytes), Some(s));
        assert_eq!(Snapshot::decode(&bytes[..bytes.len() - 1]), None);
        assert_eq!(Snapshot::decode(b"not a snapshot"), None);
    }
}
