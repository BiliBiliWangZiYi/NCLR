// From wasmCraft 0.3.1 (Copyright 2026 botbehavior, Apache-2.0), changed for Mainframe: see NOTICE.
//! Computers and turtles as items: broken ones, and those about to be placed.

use super::*;

/// What a broken computer or turtle at `pos` takes with it as an item: its ID and label. As in CC, a
/// computer keeps its ID (and so its files) only when it's labelled; a turtle always does, so its fuel
/// and tools come back with it.
/// The computer at `pos` was broken (it drops as an item): it shuts down when it goes, and isn't saved
/// to carry on, as an unloaded one is.
pub fn broken(dimension: &str, pos: [i32; 3]) {
    if let Ok(mut guard) = SERVER.try_lock()
        && let Some(s) = guard.as_mut()
        && let Some(id) = s.id_at(dimension, pos)
    {
        s.broken.insert(id);
    }
}

pub fn drop_data(dimension: &str, pos: [i32; 3]) -> Option<(u32, Option<String>)> {
    let guard = SERVER.try_lock().ok()?;
    let s = guard.as_ref()?;
    let id = s.id_at(dimension, pos)?;
    let label = s.computers.get(&id)?.machine.label();
    let turtle = s.turtles.contains_key(&id);
    (turtle || label.is_some()).then_some((id, label))
}

/// What a new block entity takes over: a computer's ID and label (a moved turtle, a placed item that
/// remembers one), or only the tools a crafted turtle comes with.
#[derive(Clone, Debug, Default)]
pub struct Handover {
    pub id: Option<u32>,
    pub label: Option<String>,
    pub tools: (Option<String>, Option<String>),
    pub carrying: bool,
}

/// A remembered or pre-equipped item is about to be placed at `pos`.
pub fn expect_placed(host: &dyn ServerHost, dimension: &'static str, positions: [[i32; 3]; 2], handover: Handover) {
    let handover = Arc::new(handover);
    with(host, |s| {
        for pos in positions {
            s.moved.insert((dimension, pos), (Arc::clone(&handover), s.tick));
        }
    });
}
