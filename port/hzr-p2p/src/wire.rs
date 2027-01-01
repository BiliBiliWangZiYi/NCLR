//! NCLR Direct v1/v2/v3. Only typed negotiation messages cross the
//! trust boundary. SDP is built locally, never carried as opaque text.
use serde::{Deserialize, Serialize};
use std::net::IpAddr;

/// Largest WebSocket text frame and server-originated event accepted by both
/// sides. A full 1024-mod room list with 64-byte ids, versions and JSON
/// escaping remains below this bound.
pub const MAX: usize = 524_288;
pub const MAX_REQUIRED: usize = 1024;
pub const MAX_MOD_TEXT: usize = 64;
pub const MAX_REQUIRED_ENTRY: usize = MAX_MOD_TEXT * 2 + 1;
pub type Id = u64;
pub type Key = [u8; 32];

#[derive(Serialize, Deserialize, Clone, Copy, Default)]
#[serde(deny_unknown_fields)]
pub struct Extensions {
    pub predict: bool,
    pub tcp: Option<Key>,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Version {
    pub wire: u8,
    pub protocol: i32,
    pub game: String,
    pub required: Vec<String>,
}
impl Version {
    pub fn valid(&self) -> bool {
        let mut ids = std::collections::BTreeSet::new();
        (1..=3).contains(&self.wire)
            && self.protocol > 0
            && label(&self.game, 32)
            && self.required.len() <= MAX_REQUIRED
            && self.required.iter().all(|x| required_entry(x))
            && self.required.iter().all(|x| {
                x.split_once(':')
                    .is_some_and(|(id, _)| ids.insert(id))
            })
    }
}
/// A rejected Join, only for clients that requested diagnostics. The host
/// supplies labels, never a message to render or a list of matching mods.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub enum Mismatch {
    Game { game: String, protocol: i32 },
    Hmods { required: Vec<String> },
}
impl Mismatch {
    pub fn valid(&self) -> bool {
        match self {
            Self::Game { game, protocol } => *protocol > 0 && label(game, 32),
            Self::Hmods { required } => {
                let mut ids = std::collections::BTreeSet::new();
                (1..=MAX_REQUIRED).contains(&required.len())
                    && required.iter().all(|entry| {
                        required_entry(entry)
                            && entry.split_once(':').is_some_and(|(id, version)| {
                                (1..=MAX_MOD_TEXT).contains(&version.len()) && ids.insert(id)
                            })
                    })
            }
        }
    }
}
fn required_entry(entry: &str) -> bool {
    entry.len() <= MAX_REQUIRED_ENTRY
        && entry.split_once(':').is_some_and(|(id, version)| {
            mod_text(id) && mod_text(version)
        })
}
fn mod_text(value: &str) -> bool {
    (1..=MAX_MOD_TEXT).contains(&value.len()) && !value.chars().any(char::is_control)
}
pub fn label(s: &str, max: usize) -> bool {
    !s.is_empty()
        && s.len() <= max
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.-+:".contains(&b))
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Path {
    pub ip: IpAddr,
    pub port: u16,
    pub priority: u32,
    pub reflexive: bool,
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Ice {
    pub user: String,
    pub password: String,
    pub sha256: Key,
    pub paths: Vec<Path>,
    pub max: u32,
}
impl Ice {
    pub fn valid(&self, trickle: bool) -> bool {
        let field = |s: &str, min| {
            (min..=64).contains(&s.len())
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"+/".contains(&b))
        };
        field(&self.user, 4)
            && field(&self.password, 22)
            && self.sha256 != [0; 32]
            && (trickle || !self.paths.is_empty())
            && self.paths.len() <= 32
            && (1024..=65536).contains(&self.max)
            && self.paths.iter().all(Path::valid)
    }
}
impl Path {
    pub fn valid(&self) -> bool {
        let ip = self.ip.to_canonical();
        !ip.is_unspecified()
            && !ip.is_multicast()
            && !ip.is_loopback()
            && !matches!(ip,IpAddr::V4(x) if x.is_broadcast())
            && self.port >= 1024
            && self.priority > 0
    }
}

// One approved attempt per member. Observation proofs bind the issuing
// server, a per-side challenge, and the exact endpoint. Each observation slot has a distinct MAC domain.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sample {
    pub addr: std::net::SocketAddrV4,
    pub proof: Key,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Observed {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub samples: Option<[Sample; 2]>,
    pub addr: std::net::SocketAddrV4,
    pub proof: Key,
    pub cert: Vec<u8>,
    pub variable: bool,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Extra {
    Candidates { paths: Vec<Path>, done: bool },
    Endpoint(Observed),
    Tcp(Observed),
}
#[derive(Serialize, Deserialize)]
#[serde(tag = "t", deny_unknown_fields)]
pub enum Request {
    // Explicitly opt in on both ends. Legacy invite messages keep their wire shape.
    LobbyHost {
        version: Version,
    },
    LobbyJoin {
        version: Version,
        code: String,
        name: String,
        ticket: String,
    },
    Host {
        version: Version,
    },
    Join {
        version: Version,
        code: String,
        name: String,
    },
    Admit {
        id: Id,
    },
    Remove {
        id: Id,
    },
    Offer {
        key: Key,
        ice: Ice,
    },
    Answer {
        id: Id,
        key: Key,
        ice: Ice,
    },
    Extra {
        id: Id,
        extra: Extra,
    },
    Ready {},
    Leave {},
    Beat {},
}
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    Missing,
    Denied,
    Full,
    Closed,
    Version,
    Busy,
    Invalid,
    Timeout,
    Kicked,
}
#[derive(Serialize, Deserialize)]
#[serde(tag = "t", deny_unknown_fields)]
pub enum Event {
    Created {
        code: String,
    },
    Waiting {},
    LobbyPending {
        id: Id,
        name: String,
        ticket: String,
    },
    Pending {
        id: Id,
        name: String,
    },
    Go {
        id: Id,
        key: Key,
    },
    Begin {
        id: Id,
        key: Key,
        challenge: Option<Key>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        extensions: Option<Extensions>,
    },
    Extra {
        id: Id,
        extra: Extra,
    },
    Offer {
        id: Id,
        key: Key,
        ice: Ice,
    },
    Answer {
        key: Key,
        ice: Ice,
    },
    Left {
        id: Id,
    },
    Incompatible {
        detail: Mismatch,
    },
    End {
        reason: Failure,
    },
    Beat {},
}
