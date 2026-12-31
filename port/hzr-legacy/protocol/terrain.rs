//! Per-level holding area for pre-1.14 columns sent before a distant teleport.
//! Keep the server's complete packet and its later edits together. A delta alone
//! never invents a column, and a new full packet supersedes all older edits.
use crate::{
    packets::play::{Clientbound as C, LevelChunkWithLight},
    retained::OwnedHeap,
};
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

type Pos = (i32, i32);
const MAX_COLUMNS: usize = 1024;
const MAX_BYTES: usize = 32 * 1024 * 1024;
const MAX_EDITS: usize = 4096;
const LIFETIME: Duration = Duration::from_secs(30);

/// Vanilla ClientChunkCache.Storage.inRange. Both inputs can span all of i32.
pub fn in_storage_range(view_distance: i32, center: Pos, x: i32, z: i32) -> bool {
    let range = view_distance.max(2).saturating_add(3).unsigned_abs();
    x.abs_diff(center.0) <= range && z.abs_diff(center.1) <= range
}

struct Pending {
    pos: Pos,
    since: Instant,
    bytes: usize,
    full: LevelChunkWithLight,
    edits: Vec<C>,
}

#[derive(Default)]
pub struct PendingTerrain {
    columns: VecDeque<Box<Pending>>,
    bytes: usize,
}

impl PendingTerrain {
    fn remove(&mut self, index: usize) -> Box<Pending> {
        let column = self.columns.remove(index).unwrap();
        self.bytes -= column.bytes;
        column
    }

    fn expire(&mut self, now: Instant) {
        while self
            .columns
            .front()
            .is_some_and(|c| now.saturating_duration_since(c.since) >= LIFETIME)
        {
            self.remove(0);
        }
    }

    pub fn forget(&mut self, pos: Pos) {
        if let Some(index) = self.columns.iter().position(|c| c.pos == pos) {
            self.remove(index);
        }
    }

    pub fn defer(&mut self, full: &LevelChunkWithLight, now: Instant) {
        let pos = (full.x, full.z);
        self.expire(now);
        self.forget(pos);
        let bytes = size_of::<Pending>().saturating_add(full.owned_heap_bytes());
        if bytes > MAX_BYTES {
            return;
        }
        while self.columns.len() >= MAX_COLUMNS || self.bytes > MAX_BYTES - bytes {
            self.remove(0);
        }
        self.columns.push_back(Box::new(Pending {
            pos,
            since: now,
            bytes,
            full: full.clone(),
            edits: Vec::new(),
        }));
        self.bytes += bytes;
    }

    /// Only intercept updates to a buffered base. Normal traffic stays allocation-free.
    pub fn defer_update(&mut self, packet: &C, now: Instant) -> bool {
        let pos = match packet {
            C::BlockUpdate(p) => (p.pos[0] >> 4, p.pos[2] >> 4),
            C::SectionBlocksUpdate(p) => (p.section[0], p.section[2]),
            C::LightUpdate(p) => (p.x, p.z),
            C::BlockEntityData(p) => (p.pos[0] >> 4, p.pos[2] >> 4),
            _ => return false,
        };
        self.expire(now);
        let Some(index) = self.columns.iter().position(|c| c.pos == pos) else {
            return false;
        };
        // Allow for spare Vec capacity. Never replay a partial history on overflow.
        let bytes = (4 * size_of::<C>()).saturating_add(packet.owned_heap_bytes());
        if self.columns[index].edits.len() >= MAX_EDITS || bytes > MAX_BYTES - self.bytes {
            self.remove(index);
            return true;
        }
        let column = &mut self.columns[index];
        column.edits.push(packet.clone());
        column.bytes += bytes;
        self.bytes += bytes;
        true
    }

    /// Closest first, so the landing column and its neighbours precede far terrain.
    pub fn take_ready(
        &mut self,
        center: Pos,
        distance: i32,
        now: Instant,
    ) -> Option<(LevelChunkWithLight, Vec<C>)> {
        self.expire(now);
        let (index, _) = self
            .columns
            .iter()
            .enumerate()
            .filter(|(_, c)| in_storage_range(distance, center, c.pos.0, c.pos.1))
            .min_by_key(|(_, c)| c.pos.0.abs_diff(center.0).max(c.pos.1.abs_diff(center.1)))?;
        let column = self.remove(index);
        Some((column.full, column.edits))
    }

    pub fn is_empty(&self) -> bool {
        self.columns.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        chunk::{ChunkData, LightData},
        packets::play::BlockUpdate,
    };

    fn full(x: i32, z: i32, marker: u8) -> LevelChunkWithLight {
        LevelChunkWithLight {
            x,
            z,
            chunk: ChunkData {
                heightmaps: Vec::new(),
                buffer: vec![marker; 12],
                block_entities: Vec::new(),
            },
            light: LightData {
                sky_mask: Vec::new(),
                block_mask: Vec::new(),
                empty_sky_mask: Vec::new(),
                empty_block_mask: Vec::new(),
                sky: Vec::new(),
                block: Vec::new(),
            },
        }
    }

    fn edit(x: i32, z: i32, state: i32) -> C {
        C::BlockUpdate(BlockUpdate {
            pos: [x * 16 + 1, 70, z * 16 + 2],
            state,
        })
    }

    #[test]
    fn storage_range_matches_the_view_and_its_boundaries() {
        assert!(in_storage_range(10, (0, 0), 13, -13));
        assert!(!in_storage_range(10, (0, 0), 14, 0));
        assert!(!in_storage_range(10, (0, 0), 0, -14));
        assert!(in_storage_range(-5, (100, 100), 105, 95));
        assert!(!in_storage_range(0, (100, 100), 106, 100));
        assert!(in_storage_range(i32::MAX, (0, 0), i32::MAX, i32::MIN + 1));
        assert!(!in_storage_range(10, (i32::MIN, 0), i32::MAX, 0));
        assert!(in_storage_range(10, (i32::MIN, 0), i32::MIN + 13, 0));
    }

    #[test]
    fn early_columns_and_their_edits_wait_for_the_actual_centre() {
        let now = Instant::now();
        let mut pending = PendingTerrain::default();
        for (x, z) in [(41, -20), (40, -20), (40, -19), (80, 80)] {
            pending.defer(&full(x, z, 1), now);
        }
        assert!(pending.defer_update(&edit(40, -20, 9), now));
        assert!(!pending.defer_update(&edit(100, 100, 9), now));
        assert!(pending.take_ready((0, 0), 10, now).is_none());

        let (landing, edits) = pending.take_ready((40, -20), 10, now).unwrap();
        assert_eq!((landing.x, landing.z), (40, -20));
        assert_eq!(edits, [edit(40, -20, 9)]);
        let (neighbour, edits) = pending.take_ready((40, -20), 10, now).unwrap();
        assert!(neighbour.x.abs_diff(40).max(neighbour.z.abs_diff(-20)) == 1);
        assert!(edits.is_empty());
        let (_, edits) = pending.take_ready((40, -20), 10, now).unwrap();
        assert!(edits.is_empty());
        let (far, _) = pending.take_ready((80, 80), 10, now).unwrap();
        assert_eq!((far.x, far.z), (80, 80));
        assert!(pending.is_empty());
    }

    #[test]
    fn a_new_full_column_supersedes_old_terrain_and_edits() {
        let now = Instant::now();
        let mut pending = PendingTerrain::default();
        pending.defer(&full(40, -20, 1), now);
        assert!(pending.defer_update(&edit(40, -20, 7), now));
        pending.defer(&full(40, -20, 2), now);
        let (new, edits) = pending.take_ready((40, -20), 10, now).unwrap();
        assert_eq!(new.chunk.buffer, [2; 12]);
        assert!(edits.is_empty());
        assert!(pending.is_empty());
    }

    #[test]
    fn forget_discards_both_the_base_and_its_edits() {
        let now = Instant::now();
        let mut pending = PendingTerrain::default();
        pending.defer(&full(40, -20, 1), now);
        assert!(pending.defer_update(&edit(40, -20, 7), now));
        pending.forget((40, -20));
        assert!(pending.is_empty());
        assert!(pending.take_ready((40, -20), 10, now).is_none());
    }

    #[test]
    fn expiry_does_not_reset_when_an_edit_arrives() {
        let now = Instant::now();
        let mut pending = PendingTerrain::default();
        pending.defer(&full(40, -20, 1), now);
        assert!(pending.defer_update(&edit(40, -20, 7), now + LIFETIME / 2));
        assert!(pending.take_ready((40, -20), 10, now + LIFETIME).is_none());
        assert!(pending.is_empty());
    }

    #[test]
    fn an_edit_overflow_discards_the_column_instead_of_replaying_part_of_it() {
        let now = Instant::now();
        let mut pending = PendingTerrain::default();
        pending.defer(&full(40, -20, 1), now);
        for state in 0..=MAX_EDITS {
            assert!(pending.defer_update(&edit(40, -20, state as i32), now));
            if pending.is_empty() {
                break;
            }
        }
        assert!(pending.is_empty());
        assert!(pending.take_ready((40, -20), 10, now).is_none());
    }

    #[test]
    fn column_capacity_evicts_the_oldest_complete_history() {
        let now = Instant::now();
        let mut pending = PendingTerrain::default();
        for x in 0..=MAX_COLUMNS as i32 {
            pending.defer(&full(x, 0, 1), now);
            assert!(pending.defer_update(&edit(x, 0, 7), now));
        }
        let (first, edits) = pending.take_ready((0, 0), -5, now).unwrap();
        assert_eq!(first.x, 1);
        assert_eq!(edits.len(), 1);
    }
}
