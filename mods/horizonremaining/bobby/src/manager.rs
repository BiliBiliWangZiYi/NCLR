//! The bookkeeping of `FakeChunkManager`: which fake chunks to load (nearest first) and which to
//! unload after `unload-delay-secs`. The game side holds the chunks themselves.

use std::collections::{HashMap, VecDeque};

use crate::tracker::{ChunkPos, Tracker};

#[derive(Default)]
pub struct Manager {
    tracker: Tracker,
    to_be_unloaded: HashMap<ChunkPos, u64>,
    /// In the order they are to go; an entry whose time no longer matches the map is stale.
    unload_queue: VecDeque<(ChunkPos, u64)>,
}

/// What one update asks for.
#[derive(Default, Debug)]
pub struct Changes {
    /// Left the view distance: a load still waiting for them is dropped.
    pub cancel: Vec<ChunkPos>,
    /// Entered it and have no chunk, nearest first.
    pub load: Vec<ChunkPos>,
}

impl Manager {
    /// `shouldBeLoaded`
    pub fn should_be_loaded(&self, pos: ChunkPos) -> bool {
        self.tracker.contains(pos)
    }

    pub fn waiting_to_unload(&self) -> usize {
        self.to_be_unloaded.len()
    }

    /// The tracking half of `update`. `has_chunk`: a real or fake chunk is there already.
    pub fn update(&mut self, center: ChunkPos, view_distance: i32, now_ms: u64, has_chunk: impl Fn(ChunkPos) -> bool) -> Changes {
        let mut changes = Changes::default();
        let (waiting, queue) = (&mut self.to_be_unloaded, &mut self.unload_queue);
        let mut entered = Vec::new();
        self.tracker.update(
            center,
            view_distance,
            |pos| {
                changes.cancel.push(pos);
                waiting.insert(pos, now_ms);
                queue.push_back((pos, now_ms));
            },
            |pos| entered.push(pos),
        );
        for pos in entered {
            // Wanted again; its queue entry goes stale.
            self.to_be_unloaded.remove(&pos);
            if !has_chunk(pos) {
                changes.load.push(pos);
            }
        }
        changes.load.sort_by_key(|p| {
            let (x, z) = (i64::from(p.0 - center.0), i64::from(p.1 - center.1));
            x * x + z * z
        });
        changes
    }

    /// The next chunk whose delay has run out.
    pub fn next_unload(&mut self, now_ms: u64, delay_secs: i32) -> Option<ChunkPos> {
        let due = now_ms.saturating_sub(u64::try_from(delay_secs).unwrap_or(0) * 1000);
        while let Some(&(pos, queued)) = self.unload_queue.front() {
            if queued > due {
                return None;
            }
            self.unload_queue.pop_front();
            if self.to_be_unloaded.get(&pos) == Some(&queued) {
                self.to_be_unloaded.remove(&pos);
                return Some(pos);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_nearest_first_and_unloads_after_the_delay() {
        let mut m = Manager::default();
        let c = m.update((0, 0), 1, 0, |p| p == (1, 1));
        assert_eq!(c.load.len(), 8);
        assert_eq!(c.load[0], (0, 0));
        assert!(m.should_be_loaded((1, 1)) && !m.should_be_loaded((2, 0)));
        let c = m.update((1, 0), 1, 1_000, |_| false);
        assert_eq!(c.cancel, vec![(-1, -1), (-1, 0), (-1, 1)]);
        assert_eq!(m.next_unload(60_999, 60), None);
        assert_eq!(m.next_unload(61_000, 60), Some((-1, -1)));
        // coming back cancels the rest
        m.update((0, 0), 1, 62_000, |_| true);
        assert_eq!(m.next_unload(100_000, 60), None);
        assert_eq!(m.next_unload(122_000, 60), Some((2, -1)));
    }
}
