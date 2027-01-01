// From wasmCraft 0.3.1 (Copyright 2026 botbehavior, Apache-2.0), changed for Mainframe: see NOTICE.
//! Chunks that turtles keep loaded.

use super::*;

/// A chunk an anchor holds loaded.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Held {
    pub(super) dimension: String,
    pub(super) chunk: [i32; 2],
    /// Held since before the world closed: until when its turtle may still load and take it on.
    pub(super) until: Option<u64>,
}

/// How long a turtle has to load after the world opened, before its chunk is let go.
pub(super) const HELD_WAIT: u64 = 60 * 20;
/// The owner of a turtle's chunk is made of its ID, so that it stays the same as the turtle moves.
pub(super) const HOLDER: u128 = 0x7761_736d_6372_6166_745f_7475_0000_0000;

/// What to hold and what to let go so that the turtles hold what they `want`: (dimension, chunk, turtle, hold).
pub(super) fn hold(held: &mut HashMap<u32, Held>, want: &HashMap<u32, (&'static str, [i32; 2])>, now: u64) -> Vec<(String, [i32; 2], u32, bool)> {
    let mut changes = Vec::new();
    for (&id, &(dimension, chunk)) in want {
        let new = Held { dimension: dimension.into(), chunk, until: None };
        let old = held.insert(id, new.clone());
        if old.as_ref().is_some_and(|old| old.dimension == dimension && old.chunk == chunk) {
            continue;
        }
        // The new one first, so that it's never without any.
        changes.push((new.dimension, chunk, id, true));
        changes.extend(old.map(|old| (old.dimension, old.chunk, id, false)));
    }
    held.retain(|id, h| {
        let keep = want.contains_key(id) || h.until.is_some_and(|until| now < until);
        if !keep {
            changes.push((h.dimension.clone(), h.chunk, *id, false));
        }
        keep
    });
    changes
}

/// Once per server tick: turtles that are on, with an anchor, keep the chunk they're in loaded.
pub(super) fn hold_chunks(host: &mut dyn ServerHost) {
    let Some(controller) = crate::computers::ANCHORS.get().copied() else { return };
    let changes = with(host, |s| {
        let mut want = HashMap::new();
        for (id, e) in s.computers.iter().filter(|(_, e)| e.machine.is_on()) {
            let Some(body) = s.turtles.get(id) else { continue };
            let body = body.lock().unwrap();
            if body.keeps_loaded() {
                want.insert(*id, (e.dimension, [body.pos[0] >> 4, body.pos[2] >> 4]));
            }
        }
        hold(&mut s.held, &want, s.tick)
    });
    for (dimension, chunk, id, forced) in changes.unwrap_or_default() {
        if let Some(chunk) = host.level(&dimension).and_then(|level| level.chunk_ref(host, chunk)) {
            chunk.set_mod_forced(host, controller, mod_api::TicketOwner::Entity(HOLDER | u128::from(id)), forced, false);
        }
    }
}

/// The world opened with these chunks held: their turtles load and take them on, or they're let go.
pub fn validate_tickets(host: &dyn ServerHost, dimension: &str, tickets: &mut dyn mod_api::TicketValidation) {
    for (owner, set) in tickets.entity_tickets() {
        let mut chunks = set.non_natural_spawning.into_iter().chain(set.natural_spawning);
        let first = chunks.next().filter(|_| owner & !0xffff_ffff == HOLDER);
        let Some(chunk) = first else {
            tickets.remove_entity_tickets(owner);
            continue;
        };
        // Two, when it closed as the turtle crossed from one to the other: the one it's in holds its neighbours too.
        let both: Vec<_> = chunks.collect();
        for extra in both {
            tickets.remove_entity_ticket(owner, extra, false);
        }
        with(host, |s| s.held.insert(owner as u32, Held { dimension: dimension.into(), chunk, until: Some(s.tick + HELD_WAIT) }));
    }
}
