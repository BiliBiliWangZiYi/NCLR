use crate::Protocol;
use crate::audio::AudioIo;
use crate::net::Conn;
use crate::proto::{COMPAT_26, COMPAT_27, Category, Group, PlayerState, Secret};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// One server visit.
pub(crate) struct Session {
    pub(crate) address: String,
    pub(crate) joined: Instant,
    /// The versions asked so far, and when the next is due.
    pub(crate) asked: Vec<i32>,
    pub(crate) next_ask: Instant,
    /// The version that answered here before.
    pub(crate) remembered: Option<i32>,
    pub(crate) secret: Option<Secret>,
    pub(crate) conn: Option<Conn>,
    pub(crate) audio: Option<AudioIo>,
    pub(crate) states: HashMap<u128, PlayerState>,
    pub(crate) groups: HashMap<u128, Group>,
    pub(crate) group: Option<u128>,
    pub(crate) categories: HashMap<String, Category>,
}

impl Session {
    pub(crate) fn new(address: &str, remembered: Option<i32>) -> Self {
        let now = Instant::now();
        Self {
            address: address.to_owned(),
            joined: now,
            asked: Vec::new(),
            // The server knows the player a moment after the join.
            next_ask: now + Duration::from_secs(1),
            remembered,
            secret: None,
            conn: None,
            audio: None,
            states: HashMap::new(),
            groups: HashMap::new(),
            group: None,
            categories: HashMap::new(),
        }
    }

    pub(crate) fn set_states(&mut self, states: Vec<PlayerState>) {
        self.states = states.into_iter().map(|s| (s.uuid, s)).collect();
    }

    pub(crate) fn insert_state(&mut self, state: PlayerState) {
        self.states.insert(state.uuid, state);
    }

    pub(crate) fn remove_state(&mut self, id: u128) {
        self.states.remove(&id);
    }

    pub(crate) fn memberships(&self) -> HashMap<u128, Vec<String>> {
        let mut members: HashMap<u128, Vec<String>> = HashMap::new();
        for player in self.states.values().filter(|p| !p.disconnected) {
            if let Some(group) = player.group {
                members.entry(group).or_default().push(player.name.clone());
            }
        }
        for names in members.values_mut() {
            names.sort_by_cached_key(|n| n.to_lowercase());
        }
        members
    }

    pub(crate) fn compat(&self) -> i32 {
        self.secret.as_ref().map_or(COMPAT_26, |s| s.compat)
    }

    /// The versions to ask, in order: the one that answered here before, then
    /// the releases', then 2.7's, twice over for a server still starting.
    pub(crate) fn plan(&self, protocol: Protocol) -> Vec<i32> {
        match protocol {
            Protocol::V26 => vec![COMPAT_26, COMPAT_26, COMPAT_26],
            Protocol::V27 => vec![COMPAT_27, COMPAT_27, COMPAT_27],
            Protocol::Auto => match self.remembered {
                Some(COMPAT_27) => vec![COMPAT_27, COMPAT_26, COMPAT_27, COMPAT_26],
                _ => vec![COMPAT_26, COMPAT_27, COMPAT_26, COMPAT_27],
            },
        }
    }
}
