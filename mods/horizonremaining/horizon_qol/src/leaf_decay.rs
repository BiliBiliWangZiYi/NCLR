//! Tick-driven fast leaf decay queue.
//!
//! Pure and generic over the breaker handle `B` so the scheduling, delay, budgets,
//! flood fill, and readiness re-checks are unit tested without a live server.

use std::collections::{HashSet, VecDeque};

/// Maximum pending log seed positions stored per dimension.
pub const MAX_SEEDS: usize = 512;

/// Maximum leaf positions queued in the flood-fill frontier per dimension.
pub const MAX_QUEUED: usize = 4096;

/// Maximum seed positions promoted per tick to avoid tick spikes on huge forests.
const MAX_PROMOTIONS_PER_TICK: usize = 64;

#[derive(Debug, Clone, Copy)]
struct DecaySeed<B: Copy> {
    ready_at: i64,
    center: [i32; 3],
    radius: i32,
    scan_radius: i32,
    breaker: Option<B>,
}

#[derive(Debug, Clone, Copy)]
struct FrontierLeaf<B: Copy> {
    pos: [i32; 3],
    origin_center: [i32; 3],
    radius: i32,
    breaker: Option<B>,
}

/// Per-dimension queue of delayed log seeds and active leaf-decay frontier.
#[derive(Debug)]
pub struct LevelDecayQueue<B: Copy> {
    seeds: VecDeque<DecaySeed<B>>,
    frontier: VecDeque<FrontierLeaf<B>>,
    queued: HashSet<[i32; 3]>,
}

impl<B: Copy> Default for LevelDecayQueue<B> {
    fn default() -> Self {
        Self {
            seeds: VecDeque::new(),
            frontier: VecDeque::new(),
            queued: HashSet::new(),
        }
    }
}

impl<B: Copy> LevelDecayQueue<B> {
    /// Returns `true` when there are no pending seeds or queued leaves.
    pub fn is_empty(&self) -> bool {
        self.seeds.is_empty() && self.frontier.is_empty()
    }

    /// Merges seeds and frontier leaves from `other` into `self`, respecting queue caps.
    pub fn merge_from(&mut self, other: Self) {
        for seed in other.seeds {
            if self.seeds.len() >= MAX_SEEDS {
                break;
            }
            if !self.seeds.iter().any(|s| s.center == seed.center) {
                self.seeds.push_back(seed);
            }
        }
        for leaf in other.frontier {
            if self.queued.len() >= MAX_QUEUED {
                break;
            }
            if self.queued.insert(leaf.pos) {
                self.frontier.push_back(leaf);
            }
        }
    }

    /// Enqueues broken log positions to begin leaf decay after `delay_ticks`.
    pub fn enqueue_logs(
        &mut self,
        now_tick: i64,
        delay_ticks: i64,
        radius: i32,
        logs: &[[i32; 3]],
        breaker: Option<B>,
    ) {
        let ready_at = now_tick.saturating_add(delay_ticks.max(0));
        let radius = radius.max(1);
        // For a single-log break, scan slightly wider in case leaves are not directly adjacent.
        let scan_radius = if logs.len() == 1 { radius.min(3) } else { 2 };

        for &center in logs {
            if self.seeds.len() >= MAX_SEEDS {
                break;
            }
            if self.seeds.iter().any(|s| s.center == center) {
                continue;
            }
            self.seeds.push_back(DecaySeed {
                ready_at,
                center,
                radius,
                scan_radius,
                breaker,
            });
        }
    }

    /// Advances the decay queue for `now_tick`, destroying up to `max_removals` ready leaves.
    ///
    /// Returns the number of leaves destroyed during this tick.
    pub fn tick<C, IsReady, Destroy>(
        &mut self,
        ctx: &mut C,
        now_tick: i64,
        max_removals: usize,
        mut is_ready_leaf: IsReady,
        mut destroy_leaf: Destroy,
    ) -> usize
    where
        IsReady: FnMut(&C, [i32; 3]) -> bool,
        Destroy: FnMut(&mut C, [i32; 3], Option<B>) -> bool,
    {
        // Promote ready seeds into the frontier up to a per-tick budget.
        let mut promoted = 0;
        let mut deferred = VecDeque::new();
        while promoted < MAX_PROMOTIONS_PER_TICK
            && self.queued.len() < MAX_QUEUED
            && let Some(seed) = self.seeds.pop_front()
        {
            if seed.ready_at > now_tick {
                deferred.push_back(seed);
                continue;
            }
            promoted += 1;
            let sr = seed.scan_radius;
            'scan: for dx in -sr..=sr {
                for dy in -sr..=sr {
                    for dz in -sr..=sr {
                        if dx == 0 && dy == 0 && dz == 0 {
                            continue;
                        }
                        if self.queued.len() >= MAX_QUEUED {
                            break 'scan;
                        }
                        let pos = [
                            seed.center[0] + dx,
                            seed.center[1] + dy,
                            seed.center[2] + dz,
                        ];
                        if self.queued.contains(&pos) {
                            continue;
                        }
                        if is_ready_leaf(ctx, pos) {
                            self.queued.insert(pos);
                            self.frontier.push_back(FrontierLeaf {
                                pos,
                                origin_center: seed.center,
                                radius: seed.radius,
                                breaker: seed.breaker,
                            });
                        }
                    }
                }
            }
        }
        // Keep unready seeds at the front so they are checked next tick.
        while let Some(seed) = deferred.pop_back() {
            self.seeds.push_front(seed);
        }

        // Destroy up to `max_removals` ready leaves from the frontier.
        let mut removed = 0;
        while removed < max_removals
            && let Some(entry) = self.frontier.pop_front()
        {
            self.queued.remove(&entry.pos);
            // Re-check readiness: the leaf may have been broken or supported by a new log.
            if !is_ready_leaf(ctx, entry.pos) {
                continue;
            }
            if !destroy_leaf(ctx, entry.pos, entry.breaker) {
                continue;
            }
            removed += 1;

            // Flood-fill 26-connected neighbors within the seed's Chebyshev radius.
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        if dx == 0 && dy == 0 && dz == 0 {
                            continue;
                        }
                        if self.queued.len() >= MAX_QUEUED {
                            break;
                        }
                        let next = [entry.pos[0] + dx, entry.pos[1] + dy, entry.pos[2] + dz];
                        if !within_radius(entry.origin_center, next, entry.radius)
                            || self.queued.contains(&next)
                        {
                            continue;
                        }
                        if is_ready_leaf(ctx, next) {
                            self.queued.insert(next);
                            self.frontier.push_back(FrontierLeaf {
                                pos: next,
                                origin_center: entry.origin_center,
                                radius: entry.radius,
                                breaker: entry.breaker,
                            });
                        }
                    }
                }
            }
        }

        removed
    }
}

fn within_radius(origin: [i32; 3], pos: [i32; 3], radius: i32) -> bool {
    (pos[0] - origin[0]).abs() <= radius
        && (pos[1] - origin[1]).abs() <= radius
        && (pos[2] - origin[2]).abs() <= radius
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_until_delay_expires() {
        let mut queue = LevelDecayQueue::<u32>::default();
        let mut leaves: HashSet<[i32; 3]> = [[1, 64, 0], [2, 64, 0]].into_iter().collect();

        queue.enqueue_logs(100, 10, 7, &[[0, 64, 0]], Some(42));

        assert_eq!(
            queue.tick(&mut leaves, 109, 6, |l, p| l.contains(&p), |_, _, _| true),
            0
        );
        assert_eq!(
            queue.tick(
                &mut leaves,
                110,
                6,
                |l, p| l.contains(&p),
                |l, p, b| {
                    assert_eq!(b, Some(42));
                    l.remove(&p)
                }
            ),
            2
        );
        assert!(leaves.is_empty());
        assert!(queue.is_empty());
    }

    #[test]
    fn respects_per_tick_budget_and_flood_fills() {
        let mut queue = LevelDecayQueue::<()>::default();
        let mut leaves: HashSet<[i32; 3]> = (1..=6).map(|x| [x, 64, 0]).collect();

        queue.enqueue_logs(0, 2, 7, &[[0, 64, 0]], None);

        let r1 = queue.tick(
            &mut leaves,
            2,
            2,
            |l, p| l.contains(&p),
            |l, p, _| l.remove(&p),
        );
        let r2 = queue.tick(
            &mut leaves,
            3,
            2,
            |l, p| l.contains(&p),
            |l, p, _| l.remove(&p),
        );
        let r3 = queue.tick(
            &mut leaves,
            4,
            2,
            |l, p| l.contains(&p),
            |l, p, _| l.remove(&p),
        );
        assert_eq!((r1, r2, r3), (2, 2, 2));
        assert!(leaves.is_empty());
    }

    #[test]
    fn skips_leaves_that_become_unsupported_or_protected() {
        let mut queue = LevelDecayQueue::<()>::default();
        let mut ready_leaves: HashSet<[i32; 3]> = [[1, 64, 0], [2, 64, 0]].into_iter().collect();

        queue.enqueue_logs(0, 2, 5, &[[0, 64, 0]], None);
        // Promote at tick 2 with budget 0 so leaves are queued in frontier.
        assert_eq!(
            queue.tick(
                &mut ready_leaves,
                2,
                0,
                |l, p| l.contains(&p),
                |_, _, _| true
            ),
            0
        );
        // Leaf [1, 64, 0] gets re-supported (e.g. a log placed next to it) before removal.
        ready_leaves.remove(&[1, 64, 0]);

        let mut destroyed = Vec::new();
        let count = queue.tick(
            &mut ready_leaves,
            3,
            10,
            |l, p| l.contains(&p),
            |l, p, _| {
                destroyed.push(p);
                l.remove(&p)
            },
        );
        assert_eq!(count, 1);
        assert_eq!(destroyed, vec![[2, 64, 0]]);
    }

    #[test]
    fn respects_radius_bound() {
        let mut queue = LevelDecayQueue::<()>::default();
        let mut leaves: HashSet<[i32; 3]> = (1..=8).map(|x| [x, 64, 0]).collect();

        queue.enqueue_logs(0, 1, 4, &[[0, 64, 0]], None);
        let mut total = 0;
        for t in 1..=5 {
            total += queue.tick(
                &mut leaves,
                t,
                10,
                |l, p| l.contains(&p),
                |l, p, _| l.remove(&p),
            );
        }
        assert_eq!(total, 4);
        assert!(leaves.contains(&[5, 64, 0]));
    }

    #[test]
    fn caps_seed_queue_size() {
        let mut queue = LevelDecayQueue::<()>::default();
        let logs: Vec<[i32; 3]> = (0..600).map(|x| [x, 64, 0]).collect();
        queue.enqueue_logs(0, 5, 5, &logs, None);
        assert_eq!(queue.seeds.len(), MAX_SEEDS);
    }
}
