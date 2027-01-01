//! `net/`: the channels a server running the mod speaks.
use crate::config::{KINETIC, ServerConfig};

pub const PROTOCOL_VERSION: i32 = 4;
pub const CONFIG_SYNC: &str = "do_a_barrel_roll:config_sync";
pub const CONFIG_RESPONSE: &str = "do_a_barrel_roll:config_response";
pub const ROLL_SYNC: &str = "do_a_barrel_roll:roll_sync";
pub const CONFIG_UPDATE: &str = "do_a_barrel_roll:config_update";
pub const CONFIG_UPDATE_ACK: &str = "do_a_barrel_roll:config_update_ack";

/// A `minecraft:custom_payload` body: the channel, then its bytes.
pub fn body(channel: &str, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    string(&mut out, channel);
    out.extend_from_slice(data);
    out
}

fn string(out: &mut Vec<u8>, s: &str) {
    let mut n = s.len() as u32;
    loop {
        let byte = (n & 0x7f) as u8;
        n >>= 7;
        out.push(if n == 0 { byte } else { byte | 0x80 });
        if n == 0 {
            break;
        }
    }
    out.extend_from_slice(s.as_bytes());
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (head, rest) = self.0.split_first_chunk::<N>()?;
        self.0 = rest;
        Some(*head)
    }
    fn int(&mut self) -> Option<i32> {
        self.take().map(i32::from_be_bytes)
    }
    fn float(&mut self) -> Option<f32> {
        self.take().map(f32::from_be_bytes)
    }
    fn bool(&mut self) -> Option<bool> {
        self.take::<1>().map(|b| b[0] != 0)
    }
    fn string(&mut self) -> Option<String> {
        let mut n = 0usize;
        for i in 0..5 {
            let byte = self.take::<1>()?[0];
            n |= usize::from(byte & 0x7f) << (7 * i);
            if byte & 0x80 == 0 {
                break;
            }
        }
        if n > self.0.len() {
            return None;
        }
        let (head, rest) = self.0.split_at(n);
        self.0 = rest;
        String::from_utf8(head.to_vec()).ok()
    }
}

pub struct Sync {
    pub protocol_version: i32,
    pub allow_thrusting: bool,
    pub force_enabled: bool,
    pub limited: bool,
    pub full: ServerConfig,
}

pub fn read_sync(data: &[u8]) -> Option<Sync> {
    let mut r = Reader(data);
    let protocol_version = r.int()?;
    let allow_thrusting = r.bool()?;
    let force_enabled = r.bool()?;
    let limited = r.bool()?;
    let full = ServerConfig {
        allow_thrusting: r.bool()?,
        force_enabled: r.bool()?,
        force_installed: r.bool()?,
        installed_timeout: r.int()?,
        kinetic_damage: {
            let name = r.string()?;
            KINETIC.iter().position(|k| *k == name)?
        },
    };
    Some(Sync { protocol_version, allow_thrusting, force_enabled, limited, full })
}

pub fn response(protocol_version: i32, success: bool) -> Vec<u8> {
    let mut data = protocol_version.to_be_bytes().to_vec();
    data.push(success.into());
    body(CONFIG_RESPONSE, &data)
}

pub fn roll(rolling: bool, roll: f32) -> Vec<u8> {
    let mut data = vec![u8::from(rolling)];
    data.extend_from_slice(&roll.to_be_bytes());
    body(ROLL_SYNC, &data)
}

/// Another player's roll: entity id, rolling, roll.
pub fn read_roll(data: &[u8]) -> Option<(i32, bool, f32)> {
    let mut r = Reader(data);
    Some((r.int()?, r.bool()?, r.float()?))
}

pub fn update(c: &ServerConfig) -> Vec<u8> {
    let mut data = PROTOCOL_VERSION.to_be_bytes().to_vec();
    data.extend([c.allow_thrusting, c.force_enabled, c.force_installed].map(u8::from));
    data.extend_from_slice(&c.installed_timeout.to_be_bytes());
    string(&mut data, KINETIC[c.kinetic_damage]);
    body(CONFIG_UPDATE, &data)
}

pub fn read_ack(data: &[u8]) -> Option<(i32, bool)> {
    let mut r = Reader(data);
    Some((r.int()?, r.bool()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_config_update_reads_back_as_a_sync() {
        let c = ServerConfig { allow_thrusting: true, installed_timeout: 7, kinetic_damage: 2, ..ServerConfig::DEFAULT };
        let sent = update(&c);
        // channel, protocol, then the config a sync carries after its own three flags
        let data = &sent[1 + CONFIG_UPDATE.len()..];
        let mut sync = data[..4].to_vec();
        sync.extend([1, 0, 0]);
        sync.extend_from_slice(&data[4..]);
        let read = read_sync(&sync).unwrap();
        assert_eq!((read.full, read.allow_thrusting, read.limited, read.protocol_version), (c, true, false, 4));
    }
}
