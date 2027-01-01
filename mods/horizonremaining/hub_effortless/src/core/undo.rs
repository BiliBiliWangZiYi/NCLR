//! Undo and redo (`UndoRedo` in the original): what each build changed, per player.
//!
//! A batch is the blocks one build changed, each with the state before and after (as block state
//! strings, `minecraft:oak_stairs[facing=north,...]`), and the item it cost in survival. Undo puts
//! each block back only where the world still holds what the build left (nobody changed it
//! since), and gives the item back for each block it removed; redo does the reverse, paying again.

use super::shapes::P;
use std::collections::VecDeque;

/// Batches kept per player (`undoStackSize`).
pub const DEPTH: usize = 10;
/// Blocks kept per batch: a bigger build is not undoable past this many.
pub const MAX_CHANGES: usize = 20_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub pos: P,
    pub before: String,
    pub after: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Batch {
    pub dimension: String,
    /// The item paid for each block placed (None in creative: nothing to give back).
    pub paid_with: Option<String>,
    pub changes: Vec<Change>,
}

impl Batch {
    /// The same changes the other way round, for redo after undo (or undo after redo).
    pub fn inverse(&self) -> Batch {
        Batch {
            dimension: self.dimension.clone(),
            paid_with: self.paid_with.clone(),
            changes: self
                .changes
                .iter()
                .rev()
                .map(|c| Change { pos: c.pos, before: c.after.clone(), after: c.before.clone() })
                .collect(),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct History {
    undo: VecDeque<Batch>,
    redo: Vec<Batch>,
}

impl History {
    /// A new build: it can be undone; what was undone before can no longer be redone.
    pub fn push(&mut self, batch: Batch) {
        if batch.changes.is_empty() || batch.changes.len() > MAX_CHANGES {
            return;
        }
        self.redo.clear();
        self.undo.push_back(batch);
        while self.undo.len() > DEPTH {
            self.undo.pop_front();
        }
    }

    /// Adds `batch` to the last build when it is a run of the same kind (single blocks placed
    /// one after another with the use key held): one undo takes the whole run back. False when
    /// there is nothing to add it to.
    pub fn extend_last(&mut self, batch: Batch) -> bool {
        let Some(last) = self.undo.back_mut() else { return false };
        if last.dimension != batch.dimension || last.paid_with != batch.paid_with || last.changes.len() + batch.changes.len() > MAX_CHANGES {
            return false;
        }
        self.redo.clear();
        last.changes.extend(batch.changes);
        true
    }

    /// The last build, to undo (play its [`Batch::inverse`]). Call [`History::undone`] with
    /// what was actually put back, forwards.
    pub fn take_undo(&mut self) -> Option<Batch> {
        self.undo.pop_back()
    }

    /// What an undo took away, forwards (before → after, as far as it went): redo replays it.
    pub fn undone(&mut self, applied: Batch) {
        if !applied.changes.is_empty() {
            self.redo.push(applied);
        }
    }

    pub fn take_redo(&mut self) -> Option<Batch> {
        self.redo.pop()
    }

    /// What a redo placed again, forwards: it can be undone again, without clearing the redo
    /// stack.
    pub fn redone(&mut self, applied: Batch) {
        if !applied.changes.is_empty() {
            self.undo.push_back(applied);
            while self.undo.len() > DEPTH {
                self.undo.pop_front();
            }
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
}

/// Air or what a placed block simply replaces (`BlockState.canBeReplaced` for the common ones),
/// so "Replace only air" still builds through grass and snow layers. A block name without
/// properties.
pub fn replaceable(block: &str) -> bool {
    matches!(
        block,
        "minecraft:air"
            | "minecraft:cave_air"
            | "minecraft:void_air"
            | "minecraft:short_grass"
            | "minecraft:tall_grass"
            | "minecraft:fern"
            | "minecraft:large_fern"
            | "minecraft:dead_bush"
            | "minecraft:snow"
            | "minecraft:vine"
            | "minecraft:glow_lichen"
            | "minecraft:seagrass"
            | "minecraft:tall_seagrass"
            | "minecraft:water"
            | "minecraft:lava"
            | "minecraft:fire"
            | "minecraft:soul_fire"
            | "minecraft:structure_void"
            | "minecraft:light"
            | "minecraft:bush"
            | "minecraft:short_dry_grass"
            | "minecraft:tall_dry_grass"
            | "minecraft:leaf_litter"
            | "minecraft:crimson_roots"
            | "minecraft:warped_roots"
            | "minecraft:nether_sprouts"
            | "minecraft:hanging_roots"
    )
}

/// The block of a state string: `minecraft:oak_stairs[facing=north]` → `minecraft:oak_stairs`.
pub fn block_of(state: &str) -> &str {
    state.split('[').next().unwrap_or(state)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn batch(n: i32) -> Batch {
        Batch {
            dimension: "minecraft:overworld".into(),
            paid_with: Some("minecraft:stone".into()),
            changes: (0..n).map(|i| Change { pos: [i, 0, 0], before: "minecraft:air".into(), after: "minecraft:stone".into() }).collect(),
        }
    }

    #[test]
    fn single_blocks_join_one_undo() {
        let mut h = History::default();
        assert!(!h.extend_last(batch(1)));
        h.push(batch(1));
        assert!(h.extend_last(batch(2)));
        let mut other = batch(1);
        other.paid_with = Some("minecraft:dirt".into());
        assert!(!h.extend_last(other));
        assert_eq!(h.take_undo().map(|b| b.changes.len()), Some(3));
    }


    #[test]
    fn undo_then_redo() {
        let mut h = History::default();
        h.push(batch(3));
        assert!(h.can_undo() && !h.can_redo());
        let b = h.take_undo().unwrap();
        let inv = b.inverse();
        assert_eq!(inv.changes[0].pos, [2, 0, 0]);
        assert_eq!(inv.changes[0].after, "minecraft:air");
        // All of it was put back: the redo stack gets the build forwards.
        h.undone(inv.inverse());
        assert!(!h.can_undo() && h.can_redo());
        let r = h.take_redo().unwrap();
        assert_eq!(r, b);
        h.redone(r);
        assert!(h.can_undo());
    }

    #[test]
    fn new_build_clears_redo_and_depth_is_kept() {
        let mut h = History::default();
        for _ in 0..DEPTH + 5 {
            h.push(batch(1));
        }
        let mut n = 0;
        while h.take_undo().is_some() {
            n += 1;
        }
        assert_eq!(n, DEPTH);
        h.push(batch(1));
        let b = h.take_undo().unwrap();
        h.undone(b.inverse());
        h.push(batch(2));
        assert!(!h.can_redo());
        h.push(batch(0)); // empty: ignored
        assert_eq!(h.take_undo().unwrap().changes.len(), 2);
    }

    #[test]
    fn replaceable_blocks() {
        assert!(replaceable("minecraft:air") && replaceable("minecraft:short_grass"));
        assert!(!replaceable("minecraft:stone"));
        assert_eq!(block_of("minecraft:oak_stairs[facing=north,half=bottom]"), "minecraft:oak_stairs");
        assert_eq!(block_of("minecraft:stone"), "minecraft:stone");
    }
}
