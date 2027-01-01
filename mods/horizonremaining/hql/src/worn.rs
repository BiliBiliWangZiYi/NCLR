//! What entities wear. The game tells a mod only what its own player wears: for the others, what
//! the server says of it is read as it comes. Only the helmets of the Frozen Corpses and the
//! crystals of the Crystal Hollows count.

use crate::diana::{take, varint};
use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Worn {
    /// Which of `haul::CORPSES`.
    Corpse(usize),
    /// The structure whose crystal it is.
    Crystal(usize),
}
#[derive(Default)]
pub struct Seen {
    worn: BTreeMap<u32, Worn>,
    /// The end crystals, which no list of the game holds.
    crystals: Vec<[f64; 3]>,
}
static SEEN: Mutex<Seen> = Mutex::new(Seen { worn: BTreeMap::new(), crystals: Vec::new() });
/// How many are kept at most.
const MOST: usize = 500;
pub fn seen() -> MutexGuard<'static, Seen> {
    SEEN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether `body` holds the text `id`, whole: its length comes first, on two bytes.
fn holds(body: &[u8], id: &str) -> bool {
    let long = (id.len() as u16).to_be_bytes();
    body.windows(id.len() + 2).any(|w| w[..2] == long && w[2..] == *id.as_bytes())
}
/// Reads the body of a `set_equipment` packet: the entity, and what counts of what it wears.
pub fn wears(mut body: &[u8]) -> Option<(u32, Worn)> {
    let id = varint(&mut body)?;
    let corpse = crate::haul::CORPSES.iter().position(|c| holds(body, c.1)).map(Worn::Corpse);
    let crystal = || {
        let id = |name: &str| format!("{}_CRYSTAL", name.to_uppercase());
        crate::hollows::CRYSTALS.iter().map(|c| id(c.0)).find(|id| holds(body, id)).and_then(|id| crate::hollows::crystal(&id)).map(Worn::Crystal)
    };
    Some((u32::from_ne_bytes(id.to_ne_bytes()), corpse.or_else(crystal)?))
}
/// Reads the body of an `add_entity` packet: where the entity is, if it is of the kind numbered `kind`.
pub fn comes(mut body: &[u8], kind: i32) -> Option<[f64; 3]> {
    let body = &mut body;
    varint(body)?;
    take::<16>(body)?;
    if varint(body)? != kind {
        return None;
    }
    let mut at = [0.0; 3];
    for n in &mut at {
        *n = f64::from_be_bytes(take(body)?);
    }
    Some(at)
}

impl Seen {
    pub fn clear(&mut self) {
        *self = Self::default();
    }
    pub fn wear(&mut self, id: u32, worn: Worn) {
        if self.worn.len() < MOST {
            self.worn.insert(id, worn);
        }
    }
    pub fn come(&mut self, at: [f64; 3]) {
        if self.crystals.len() < MOST {
            self.crystals.push(at);
        }
    }
    pub fn by(&self, id: u32) -> Option<Worn> {
        self.worn.get(&id).copied()
    }
    pub fn crystals(&self) -> &[[f64; 3]] {
        &self.crystals
    }
}
