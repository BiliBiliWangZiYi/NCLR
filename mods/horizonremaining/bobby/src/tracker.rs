//! `VisibleChunksTracker`: the square of chunks around a centre, and what enters and leaves it.

pub type ChunkPos = (i32, i32);

#[derive(Clone, Copy, Debug)]
pub struct Tracker {
    center: ChunkPos,
    view_distance: i32,
}

impl Default for Tracker {
    fn default() -> Self {
        Tracker { center: (0, 0), view_distance: -1 }
    }
}

impl Tracker {
    pub const fn new() -> Self {
        Tracker { center: (0, 0), view_distance: -1 }
    }

    pub fn update_center(&mut self, center: ChunkPos, unload: impl FnMut(ChunkPos)) {
        self.update(center, self.view_distance, unload, |_| {});
    }

    pub fn update_view_distance(&mut self, view_distance: i32, unload: impl FnMut(ChunkPos)) {
        self.update(self.center, view_distance, unload, |_| {});
    }

    pub fn update(
        &mut self,
        center: ChunkPos,
        view_distance: i32,
        mut unload: impl FnMut(ChunkPos),
        mut load: impl FnMut(ChunkPos),
    ) {
        let old = *self;
        if old.center == center && old.view_distance == view_distance {
            return;
        }
        let new = Tracker { center, view_distance };
        old.for_each(|pos| {
            if !new.contains(pos) {
                unload(pos);
            }
        });
        new.for_each(|pos| {
            if !old.contains(pos) {
                load(pos);
            }
        });
        *self = new;
    }

    pub fn contains(&self, (x, z): ChunkPos) -> bool {
        (x - self.center.0).abs() <= self.view_distance && (z - self.center.1).abs() <= self.view_distance
    }

    pub fn for_each(&self, mut f: impl FnMut(ChunkPos)) {
        for x in self.center.0 - self.view_distance..=self.center.0 + self.view_distance {
            for z in self.center.1 - self.view_distance..=self.center.1 + self.view_distance {
                f((x, z));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moving_one_chunk_swaps_a_row() {
        let mut t = Tracker::new();
        let mut loaded = 0;
        t.update((0, 0), 2, |_| panic!("nothing to unload"), |_| loaded += 1);
        assert_eq!(loaded, 25);
        let (mut out, mut inn) = (Vec::new(), Vec::new());
        t.update((1, 0), 2, |p| out.push(p), |p| inn.push(p));
        assert_eq!(out, (-2..=2).map(|z| (-2, z)).collect::<Vec<_>>());
        assert_eq!(inn, (-2..=2).map(|z| (3, z)).collect::<Vec<_>>());
        let mut gone = 0;
        t.update_view_distance(0, |_| gone += 1);
        assert_eq!(gone, 24);
    }
}
