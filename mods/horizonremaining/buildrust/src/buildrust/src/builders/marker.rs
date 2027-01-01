//! The land mark (`BlockMarker`, `TileMarker`): markers linked along the three axes share one box. The glue asks what a click,
//! a break or a redstone change does; this file works out the markers that change and the lines to draw, and touches no world.

use crate::factory::quarry_area::Area;
use rekkit_core::grid::BlockPos;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// How far a link may reach along an axis, 64 blocks (`TileMarker.maxSize`, line 15).
pub const MAX_SIZE: i32 = 64;

/// The axis links, by axis x, y, z (`Origin.vect`): the marker on each axis, once it is set.
pub type Links = [Option<BlockPos>; 3];

/// The markers a click changed, by position, for the glue to store and draw.
pub type Changes = BTreeMap<BlockPos, Marker>;

/// What the marker asks of the world; the glue answers from the level.
pub trait Around {
    /// Whether the chunk holding `pos` is loaded; only loaded markers take part (`TileWrapper.getMarker`).
    fn loaded(&self, pos: BlockPos) -> bool;
    /// The marker at `pos`, `None` for any other block.
    fn marker_at(&self, pos: BlockPos) -> Option<Marker>;
}

/// A land mark's state. The group's links sit on its origin marker, as the original keeps them on one shared `Origin`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Marker {
    /// The marker's own block.
    pub pos: BlockPos,
    /// The origin marker of its group (`TileMarker.origin`); `None` while it stands alone. The origin names itself.
    pub origin: Option<BlockPos>,
    /// The axis links, kept on the origin only (`Origin.vect`).
    pub links: Links,
}

impl Marker {
    /// A marker on its own, with nothing linked yet.
    pub fn new(pos: BlockPos) -> Self {
        Self {
            pos,
            origin: None,
            links: [None; 3],
        }
    }
}

/// The markers as a click sees them: the world, with this click's edits laid over it.
struct Edit<'a, W> {
    world: &'a W,
    changed: Changes,
}

impl<'a, W: Around> Edit<'a, W> {
    fn new(world: &'a W) -> Self {
        Self {
            world,
            changed: Changes::new(),
        }
    }

    /// The marker at `pos` with this click's edits applied; unloaded chunks give nothing.
    fn get(&self, pos: BlockPos) -> Option<Marker> {
        match self.changed.get(&pos) {
            Some(m) => Some(m.clone()),
            None if self.world.loaded(pos) => self.world.marker_at(pos),
            None => None,
        }
    }

    fn put(&mut self, m: Marker) {
        self.changed.insert(m.pos, m);
    }

    /// The links the origin at `origin` holds; all unset when that origin is gone.
    fn links_at(&self, origin: BlockPos) -> Links {
        self.get(origin).map_or([None; 3], |m| m.links)
    }

    /// The links of the group `m` belongs to (`origin.vect`, read only once `origin.isSet()`).
    fn links_of(&self, m: &Marker) -> Links {
        m.origin.map_or([None; 3], |o| self.links_at(o))
    }

    fn links_around(&self, pos: BlockPos) -> Links {
        self.get(pos).map_or([None; 3], |m| self.links_of(&m))
    }

    fn finish(self) -> Changes {
        self.changed
    }
}

/// The box a marker belongs to (`xMin`..`zMax`): the origin with each link's axis run out to it. A marker with no origin
/// spans only its own block (`xMin` gives `this.l` when the origin is not set).
pub fn area<W: Around>(world: &W, pos: BlockPos) -> Area {
    let edit = Edit::new(world);
    match edit.get(pos).and_then(|m| m.origin) {
        Some(origin) => area_of(origin, edit.links_at(origin)),
        None => Area { min: pos, max: pos },
    }
}

/// The min and max on each axis from the origin out to its set links (`TileMarker.createLasers`).
fn area_of(origin: BlockPos, links: Links) -> Area {
    let (mut min, mut max) = (origin, origin);
    for (n, link) in links.into_iter().enumerate() {
        if let Some(p) = link {
            min = with(min, n, coord(min, n).min(coord(p, n)));
            max = with(max, n, coord(max, n).max(coord(p, n)));
        }
    }
    Area { min, max }
}

/// The twelve red edges of a box, each as two corners (`Utils.createLaserBox`, `createLasers`).
pub fn box_lines(area: Area) -> Vec<(BlockPos, BlockPos)> {
    let mut lines = Vec::with_capacity(12);
    for axis in 0..3 {
        let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
        for bits in 0..4 {
            let mut high = [false; 3];
            high[u] = bits & 1 == 1;
            high[v] = bits & 2 == 2;
            let from = corner(area, high);
            high[axis] = true;
            lines.push((from, corner(area, high)));
        }
    }
    lines
}

/// The blue beacons a marker shows while it has a redstone signal (`switchSignals`): on each axis with no link yet, one
/// segment each way, 63 blocks long (`maxSize - 1`). Nothing without the signal (`showSignals`).
pub fn signal_lines<W: Around>(
    world: &W,
    pos: BlockPos,
    powered: bool,
) -> Vec<(BlockPos, BlockPos)> {
    if !powered {
        return Vec::new();
    }
    let links = Edit::new(world).links_around(pos);
    let mut lines = Vec::new();
    for (n, link) in links.into_iter().enumerate() {
        if link.is_none() {
            lines.push((pos, step(pos, n, MAX_SIZE - 1)));
            lines.push((step(pos, n, 1 - MAX_SIZE), pos));
        }
    }
    lines
}

/// A click (`tryConnection`): for each axis the group has no link on, search for a marker along it and link to the first found.
/// Returns the markers it changed.
pub fn try_connection<W: Around>(world: &W, pos: BlockPos) -> Changes {
    let mut edit = Edit::new(world);
    for n in 0..3 {
        if edit.links_around(pos)[n].is_none() {
            set_vect(&mut edit, pos, n);
        }
    }
    edit.finish()
}

/// Searches axis `n` one block at a time, out to 63 blocks, the `+` side before the `-` side (`setVect`).
fn set_vect<W: Around>(edit: &mut Edit<'_, W>, pos: BlockPos, n: usize) {
    for j in 1..MAX_SIZE {
        for d in [j, -j] {
            let other = step(pos, n, d);
            if link_to(edit, pos, other, n) {
                return;
            }
        }
    }
}

/// Joins `pos` and `other` on axis `n` (`linkTo`). Refused when both already belong to a group, or when `other` is no marker.
fn link_to<W: Around>(edit: &mut Edit<'_, W>, pos: BlockPos, other: BlockPos, n: usize) -> bool {
    let (Some(this), Some(that)) = (edit.get(pos), edit.get(other)) else {
        return false;
    };
    if this.origin.is_some() && that.origin.is_some() {
        return false;
    }
    // The group keeps the origin it has; a new pair makes `pos` the origin (`vectO`).
    let origin = this.origin.or(that.origin).unwrap_or(pos);
    // The marker that was alone is the new endpoint: `pos` when `other` already belonged, else `other`.
    let endpoint = if that.origin.is_some() { pos } else { other };
    let joined = |m: Marker| Marker {
        origin: Some(origin),
        ..m
    };
    edit.put(joined(this));
    edit.put(joined(that));
    // Written after the members, so the origin is not overwritten with a stale copy of itself.
    if let Some(mut root) = edit.get(origin) {
        root.links[n] = Some(endpoint);
        edit.put(root);
    }
    true
}

/// A marker is broken (`destroy`): every other marker of its group loses its origin and stands alone again.
/// Returns those markers as they now are.
pub fn destroy<W: Around>(world: &W, pos: BlockPos) -> Changes {
    let edit = Edit::new(world);
    let Some(origin) = edit.get(pos).and_then(|m| m.origin) else {
        return Changes::new();
    };
    std::iter::once(origin)
        .chain(edit.links_at(origin).into_iter().flatten())
        .filter(|p| *p != pos)
        .filter_map(|p| edit.get(p))
        .map(|m| (m.pos, Marker::new(m.pos)))
        .collect()
}

/// The blocks a broken marker takes with it (`removeFromWorld`): the origin and every linked marker, each dropping a marker.
/// A marker with no group drops only itself.
pub fn remove_from_world<W: Around>(world: &W, pos: BlockPos) -> Vec<BlockPos> {
    let edit = Edit::new(world);
    match edit.get(pos).and_then(|m| m.origin) {
        Some(origin) => std::iter::once(origin)
            .chain(edit.links_at(origin).into_iter().flatten())
            .collect(),
        None => vec![pos],
    }
}

/// The corner of `area` picked per axis: the max where `high` is set, else the min.
fn corner(area: Area, high: [bool; 3]) -> BlockPos {
    let pick = |n: usize| {
        if high[n] {
            coord(area.max, n)
        } else {
            coord(area.min, n)
        }
    };
    BlockPos::new(pick(0), pick(1), pick(2))
}

fn coord(p: BlockPos, n: usize) -> i32 {
    [p.0, p.1, p.2][n]
}

fn with(p: BlockPos, n: usize, v: i32) -> BlockPos {
    let mut c = [p.0, p.1, p.2];
    c[n] = v;
    BlockPos::new(c[0], c[1], c[2])
}

fn step(p: BlockPos, n: usize, d: i32) -> BlockPos {
    with(p, n, coord(p, n) + d)
}
