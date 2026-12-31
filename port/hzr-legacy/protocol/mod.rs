//! Client-only bridge for releases before the configuration state.
//! Each connection owns its translation state. Body framing, compression,
//! encryption and authentication stay in the normal Horizon connection.
use super::ServerVersion::V1_20_2 as INTERMEDIATE;
use crate::ids::configuration::{clientbound as cfg, serverbound as cfg_out};
use crate::{
    Error, Result, State,
    buf::{Reader, Writer},
};
use horizon_core::nbt::Tag;
use std::collections::VecDeque;

mod auxiliary;
pub mod chat;
mod chunk;
mod commands;
mod entities;
mod items;
mod join;
mod menus;
mod metadata;
mod play;
mod recipes;
mod records;
pub mod terrain;
#[cfg(test)]
mod tests;
mod variants;
#[rustfmt::skip]
mod tables;

type Packet = (i32, Vec<u8>);
type Packets = Vec<Packet>;

struct Map(usize, usize);
impl Map {
    #[inline]
    fn get(&self, id: i32) -> Option<i32> {
        if id < 0 || id as usize >= self.1 {
            return None;
        }
        let at = self.0 + 2 * id as usize;
        let value = u16::from_le_bytes([tables::DATA[at], tables::DATA[at + 1]]);
        (value != u16::MAX).then_some(i32::from(value))
    }
}

struct Profile {
    protocol: i32,
    name: &'static str,
    incoming: &'static [&'static str],
    outgoing: &'static [&'static str],
    states: Map,
    blocks: Map,
    items: Map,
    entities: Map,
    biomes: Map,
    stats: Map,
    sounds: Map,
    effects: Map,
    particles: Map,
}

fn profile(p: i32) -> Option<&'static Profile> {
    tables::PROFILES.iter().find(|row| row.protocol == p)
}
fn base() -> &'static Profile {
    tables::PROFILES.last().unwrap()
}

/// Versions a client can join. Does not expand the server-side protocol list.
pub fn supported(p: i32) -> bool {
    super::ServerVersion::from_protocol(p).is_some() || profile(p).is_some()
}
pub fn versions() -> impl Iterator<Item = (i32, &'static str)> {
    super::ServerVersion::ALL
        .iter()
        .map(|v| (v.protocol(), v.name()))
        .chain(
            tables::PROFILES
                .iter()
                .rev()
                .filter(|v| v.protocol < 764)
                .map(|v| (v.protocol, v.name)),
        )
}

/// Keep wire diagnostics useful without logging packet contents or identity data.
pub(super) fn diagnostic(p: i32, state: State, direction: &str, id: i32, e: Error) -> Error {
    let reason = if e.0.starts_with("legacy: ") {
        e.0.as_str()
    } else {
        "invalid packet layout"
    };
    Error::new(format!(
        "NCLR protocol {p} {state:?} {direction} 0x{id:02x}: {reason}"
    ))
}
fn fail(reason: &'static str) -> Error {
    Error::new(format!("legacy: {reason}"))
}

fn by_id(table: &[&'static str], id: i32) -> Option<&'static str> {
    table.get(id as usize).copied().filter(|s| !s.is_empty())
}
fn number(table: &[&str], name: &str) -> Option<i32> {
    table.iter().position(|&s| s == name).map(|v| v as i32)
}
fn packet(name: &str, data: Vec<u8>) -> Packet {
    (
        number(base().incoming, name).expect("unknown 764 clientbound constant"),
        data,
    )
}
// Session consumes 764 wire IDs here, even though the engine uses pinned IDs.
fn config_packet(pinned: i32, data: Vec<u8>) -> Packet {
    (
        INTERMEDIATE
            .clientbound_id_down(State::Configuration, pinned)
            .expect("missing 764 configuration mapping"),
        data,
    )
}

fn one(name: &str, w: Writer) -> Packets {
    vec![packet(name, w.data)]
}
fn body(id: i32, data: &[u8]) -> Vec<u8> {
    let mut w = Writer::new();
    w.varint(id);
    w.bytes(data);
    w.data
}

pub(super) struct Bridge {
    profile: &'static Profile,
    p: i32,
    pub(super) chat: Option<std::sync::Arc<chat::Context>>,
    world: join::World,
    inventory: items::Inventory,
    actors: entities::Actors,
    recipe_settings: [u8; 8],
    // Packets allowed before the server sends Join Game, delivered in play order.
    pending: VecDeque<Packet>,
    pending_bytes: usize,
    last_codec: Option<Tag>,
    replies: Vec<Vec<u8>>,
    before_join: Vec<Vec<u8>>,
    teleport: i32,
    player: i32,
    player_name: String,
    map_scales: std::collections::HashMap<i32, i8>,
    pack_hash: String,
    completion_id: i32,
    completion_text: String,
    ack: Option<i32>,
}

impl Bridge {
    pub(super) fn new(p: i32) -> Result<Self> {
        let profile = profile(p)
            .filter(|v| v.protocol < 764)
            .ok_or_else(|| fail("unsupported server protocol"))?;
        Ok(Self {
            profile,
            p,
            chat: chat::Context::new(p),
            world: Default::default(),
            inventory: Default::default(),
            actors: Default::default(),
            pending: VecDeque::new(),
            pending_bytes: 0,
            last_codec: None,
            recipe_settings: [0; 8],
            replies: Vec::new(),
            before_join: Vec::new(),
            teleport: 0,
            player: 0,
            player_name: String::new(),
            map_scales: Default::default(),
            pack_hash: String::new(),
            completion_id: 0,
            completion_text: String::new(),
            ack: None,
        })
    }
    pub(super) fn take_replies(&mut self) -> Vec<Vec<u8>> {
        std::mem::take(&mut self.replies)
    }
    fn reply(&mut self, name: &str, payload: &[u8]) -> Result<()> {
        let id = number(self.profile.outgoing, name).ok_or_else(|| fail("unsupported reply"))?;
        if self.replies.len() >= 128 || payload.len() > 2048 {
            return Err(fail("reply queue full"));
        }
        self.replies.push(body(id, payload));
        Ok(())
    }
    pub(super) fn incoming(&mut self, state: State, id: i32, payload: Vec<u8>) -> Result<Packets> {
        match state {
            State::Handshake | State::Status => return Ok(vec![(id, payload)]),
            State::Login => return self.login_packet(id, payload),
            State::Configuration | State::Play => {}
        }
        let Some(name) = by_id(self.profile.incoming, id) else {
            return Ok(vec![]);
        };
        if name == "login" {
            let mut packets = self.join(&payload, state == State::Configuration)?;
            while let Some((id, payload)) = self.pending.pop_front() {
                if let Some(name) = by_id(self.profile.incoming, id) {
                    packets.extend(self.receive_play(name, payload)?);
                }
            }
            self.pending_bytes = 0;
            self.replies.append(&mut self.before_join);
            return Ok(packets);
        }
        if state == State::Configuration {
            return match name {
                "kick_disconnect" => Ok(vec![config_packet(cfg::DISCONNECT, payload)]),
                "keep_alive" => Ok(vec![config_packet(
                    cfg::KEEP_ALIVE,
                    self.heartbeat(&payload)?,
                )]),
                "ping" => Ok(vec![config_packet(cfg::PING, payload)]),
                "resource_pack_send" => Ok(vec![config_packet(
                    cfg::RESOURCE_PACK_PUSH,
                    self.pack_offer(&payload)?,
                )]),
                // 1.17 biome tags need the Join Game remap, so remain queued.
                "tags" if self.p >= 757 => Ok(vec![config_packet(
                    cfg::UPDATE_TAGS,
                    self.tags(&mut Reader::new(&payload))?,
                )]),
                "feature_flags" => Ok(vec![config_packet(cfg::UPDATE_ENABLED_FEATURES, payload)]),
                "custom_payload" if self.p >= 393 => {
                    Ok(vec![config_packet(cfg::CUSTOM_PAYLOAD, payload)])
                }
                _ => {
                    self.pending_bytes += payload.len();
                    if self.pending.len() >= 64 || self.pending_bytes > 1024 * 1024 {
                        return Err(fail("too much data before Join Game"));
                    }
                    self.pending.push_back((id, payload));
                    Ok(vec![])
                }
            };
        }
        let mut ready = self.receive_play(name, payload)?;
        if let Some(id) = self.ack.take() {
            let mut w = Writer::new();
            w.varint(id);
            ready.push(packet("acknowledge_player_digging", w.data));
        }
        Ok(ready)
    }

    fn login_packet(&self, id: i32, payload: Vec<u8>) -> Result<Packets> {
        let mut r = Reader::new(&payload);
        let mut w = Writer::new();
        match id {
            1 if self.p < 47 => {
                w.string(&r.string(20)?);
                for _ in 0..2 {
                    let n = usize::from(r.u16()?);
                    w.byte_array(r.bytes(n)?);
                }
            }
            2 if self.p < 759 => {
                let uuid = if self.p < 735 {
                    let s = r.string(36)?.replace('-', "");
                    if s.len() != 32 {
                        return Err(fail("invalid player UUID"));
                    }
                    u128::from_str_radix(&s, 16).map_err(|_| fail("invalid player UUID"))?
                } else {
                    r.uuid()?
                };
                w.uuid(uuid);
                w.string(&r.string(16)?);
                w.varint(0);
            }
            _ => return Ok(vec![(id, payload)]),
        }
        Ok(vec![(id, w.data)])
    }

    pub(super) fn outgoing(&mut self, state: State, bytes: Vec<u8>) -> Result<Option<Vec<u8>>> {
        let mut r = Reader::new(&bytes);
        let id = r.varint()?;
        let name = match state {
            State::Handshake | State::Status => return Ok(Some(bytes)),
            State::Login => {
                let mut w = Writer::new();
                w.varint(id);
                match id {
                    0 => {
                        self.player_name = r.string(16)?;
                        w.string(&self.player_name);
                        let uuid = r.uuid()?;
                        if let Some(chat) = &self.chat {
                            chat.hello(&mut w, uuid);
                        }
                        if self.p >= 760 {
                            w.bool(true);
                            w.uuid(uuid);
                        }
                    }
                    1 if self.p < 47 || matches!(self.p, 759 | 760) => {
                        let secret = r.byte_array(8192)?;
                        let token = r.byte_array(8192)?;
                        if self.p < 47 {
                            for value in [secret, token] {
                                w.i16(value.len() as i16);
                                w.bytes(&value);
                            }
                        } else {
                            w.byte_array(&secret);
                            self.chat.as_ref().unwrap().key(&mut w, &token);
                        }
                    }
                    3 => return Ok(None), // No Login Acknowledged before 764.
                    _ => return Ok(Some(bytes)),
                }
                return Ok(Some(w.data));
            }
            State::Configuration => match INTERMEDIATE.serverbound_id_up(state, id) {
                Some(cfg_out::CLIENT_INFORMATION) => "settings",
                Some(cfg_out::CUSTOM_PAYLOAD) => "custom_payload",
                Some(cfg_out::KEEP_ALIVE) => "keep_alive",
                Some(cfg_out::PONG) => "pong",
                Some(cfg_out::RESOURCE_PACK) => "resource_pack_receive",
                _ => return Ok(None),
            },
            State::Play => {
                let Some(name) = by_id(base().outgoing, id) else {
                    return Ok(None);
                };
                name
            }
        };
        let packet = self.send_play(name, r.rest())?;
        // Login Success can be flushed before the old server installs its play
        // listener. A settings or brand packet then looks like a bad login id.
        if state == State::Configuration
            && matches!(name, "settings" | "custom_payload")
            && self.world.sections == 0
            && let Some(bytes) = packet
        {
            if self.before_join.len() >= 16 || bytes.len() > 32767 {
                return Err(fail("too many client messages before Join Game"));
            }
            self.before_join.push(bytes);
            return Ok(None);
        }
        Ok(packet)
    }
}

/// The server owns hit validation, immunity ticks and damage. This describes
/// only the input order and local prediction expected by its release.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CombatMode {
    Classic,
    Cooldown,
}

impl CombatMode {
    pub fn for_protocol(protocol: i32) -> Self {
        if protocol < 107 {
            Self::Classic
        } else {
            Self::Cooldown
        }
    }
    pub fn swing_first(self) -> bool {
        self == Self::Classic
    }
    pub fn sword_blocks(self, item: &str) -> bool {
        self == Self::Classic
            && matches!(
                item,
                "minecraft:wooden_sword"
                    | "minecraft:stone_sword"
                    | "minecraft:iron_sword"
                    | "minecraft:golden_sword"
                    | "minecraft:diamond_sword"
            )
    }
}
