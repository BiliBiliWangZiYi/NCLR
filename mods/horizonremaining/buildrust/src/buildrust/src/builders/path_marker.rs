//! The path marker (`TilePathMarker`, Direwolf20 only): a free marker links to the nearest free one within 64 blocks, and the links
//! form a chain. The glue keeps the loaded path markers of one dimension in a map; this file changes that map and touches no world.

use rekkit_core::grid::BlockPos;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// How far a search reaches, 64 blocks (`TilePathMarker.searchSize`, line 28); a marker exactly that far is still taken.
pub const SEARCH_SIZE: f64 = 64.0;

/// The path markers of one dimension, by position.
pub type PathMarkers = BTreeMap<BlockPos, PathMarker>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PathMarker {
    /// The marker's own block.
    pub pos: BlockPos,
    /// The two links, filled in order (`TilePathMarker.links`).
    pub links: [Option<BlockPos>; 2],
    /// Whether a click has started a search (`tryingToConnect`).
    pub searching: bool,
}

impl PathMarker {
    pub fn new(pos: BlockPos) -> Self {
        Self {
            pos,
            links: [None; 2],
            searching: false,
        }
    }

    /// Both links are taken (`isFullyConnected`): it leaves the pool of markers to link to.
    pub fn is_fully_connected(&self) -> bool {
        self.links[0].is_some() && self.links[1].is_some()
    }

    /// A click toggles the search, unless the marker is already full (`tryConnection`).
    pub fn click(&mut self) {
        if !self.is_fully_connected() {
            self.searching = !self.searching;
        }
    }

    /// Takes `other` into the first free link (`connect`); a full marker takes nothing.
    fn connect(&mut self, other: BlockPos) {
        if let Some(slot) = self.links.iter_mut().find(|l| l.is_none()) {
            *slot = Some(other);
        }
    }
}

/// The nearest marker `from` may link to (`findNearestAvailablePathMarker`): not itself, not full, not already linked, and within
/// 64 blocks. The first one met wins a tie, in position order.
pub fn nearest(markers: &PathMarkers, from: &PathMarker) -> Option<BlockPos> {
    let mut best: Option<(f64, BlockPos)> = None;
    for t in markers.values() {
        if t.pos == from.pos || from.links.contains(&Some(t.pos)) || t.is_fully_connected() {
            continue;
        }
        let d = distance(from.pos, t.pos);
        if d > SEARCH_SIZE || best.is_some_and(|(b, _)| d >= b) {
            continue;
        }
        best = Some((d, t.pos));
    }
    best.map(|(_, p)| p)
}

/// Straight-line distance between two blocks, in blocks.
fn distance(a: BlockPos, b: BlockPos) -> f64 {
    let (dx, dy, dz) = (
        f64::from(a.0 - b.0),
        f64::from(a.1 - b.1),
        f64::from(a.2 - b.2),
    );
    (dx * dx + dy * dy + dz * dz).sqrt()
}

/// One tick (`g`): a searching marker takes the nearest free one. Both ends get the link; returns the pair the glue draws between.
/// A full marker stops searching, where the original would draw a laser that links nothing.
pub fn tick(markers: &mut PathMarkers, at: BlockPos) -> Option<(BlockPos, BlockPos)> {
    let from = markers.get(&at)?;
    if !from.searching || from.is_fully_connected() {
        return None;
    }
    let target = nearest(markers, from)?;
    if let Some(m) = markers.get_mut(&at) {
        m.connect(target);
        m.searching = false;
    }
    if let Some(t) = markers.get_mut(&target) {
        t.connect(at);
    }
    Some((at, target))
}

/// The chain from `start` (`getPath`): the marker, then its first link not yet visited, and on until none is left. The first
/// link is followed before the second, as in the original. A link missing from the map ends that branch.
pub fn get_path(markers: &PathMarkers, start: BlockPos) -> Vec<BlockPos> {
    let mut seen = BTreeSet::new();
    let mut path = Vec::new();
    let mut next = markers.get(&start);
    while let Some(m) = next {
        seen.insert(m.pos);
        path.push(m.pos);
        next = m
            .links
            .iter()
            .flatten()
            .filter(|p| !seen.contains(*p))
            .find_map(|p| markers.get(p));
    }
    path
}

/// A path marker is broken: it leaves the map, and each marker it linked to loses that link. Returns the lines to take down.
pub fn break_marker(markers: &mut PathMarkers, at: BlockPos) -> Vec<(BlockPos, BlockPos)> {
    let Some(gone) = markers.remove(&at) else {
        return Vec::new();
    };
    let mut lines = Vec::new();
    for other in gone.links.iter().flatten() {
        lines.push((at, *other));
        if let Some(m) = markers.get_mut(other) {
            for slot in m.links.iter_mut() {
                if *slot == Some(at) {
                    *slot = None;
                }
            }
        }
    }
    lines
}
