//! Blood on blocks: the `surface` package. Everything here is plain data; the game module gives
//! it a [`World`] and carries out its [`Effect`]s.

pub mod blocks;
pub mod environment;
pub mod flow;
pub mod footprints;
pub mod geom;
pub mod motion;
pub mod preview;
pub mod runs;
pub mod saved;
pub mod shading;
pub mod sign;
pub mod store;
pub mod surfaces;
pub mod tile;

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::config::SurfaceSettings;
use crate::vec::{JRandom, V3};
pub use blocks::{Hit, World};
use blocks::Shapes;
use geom::Dir;
use runs::{Falling, Run};
use tile::{CanvasTile, Id, Ink, Key};

/// `BloodCanvasAtlas`: which slot of the shared texture each tile draws to.
#[derive(Debug, Default)]
pub struct Atlas {
    free: Vec<i32>,
    next: i32,
}

impl Atlas {
    pub const TILE: i32 = 16;
    /// A tile and a pixel around it, so that nothing bleeds in from beside.
    pub const SLOT: i32 = Self::TILE + 2;
    pub const SIZE: i32 = 1024;
    pub const PER_ROW: i32 = Self::SIZE / Self::SLOT;

    pub(crate) fn acquire(&mut self) -> Option<i32> {
        self.free.pop().or_else(|| {
            let slot = self.next;
            (slot < Self::PER_ROW * Self::PER_ROW).then(|| {
                self.next += 1;
                slot
            })
        })
    }
    pub(crate) fn release(&mut self, slot: i32) {
        if slot >= 0 {
            self.free.push(slot);
        }
    }
    /// The slot's first pixel, past the gutter.
    pub fn origin(slot: i32) -> [i32; 2] {
        [slot % Self::PER_ROW * Self::SLOT + 1, slot / Self::PER_ROW * Self::SLOT + 1]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Landing {
    Nothing,
    Surface,
    Puddle,
}

/// `BloodParticle.spawnDroplet` and `spawnMoving`
#[derive(Clone, Copy, Debug)]
pub struct Droplet {
    pub at: V3,
    pub colour: i32,
    /// Pixels it paints where it lands; 0 for as many as a drop of its size does.
    pub carried: i32,
    /// It is gone below this.
    pub floor: f64,
    /// How much of its life the blood has behind it (`spawnLifeShare`).
    pub life_share: f32,
    /// Thrown off by a moving lid, exactly this fast.
    pub velocity: Option<V3>,
    pub vanishes: bool,
}

#[derive(Clone, Copy, Debug)]
pub enum Noise {
    Sizzle,
    /// A whole puddle fell: its pixels.
    Plop(usize),
}

/// What the surfaces want done in the game.
#[derive(Clone, Debug)]
pub enum Effect {
    Droplet(Droplet),
    Fog { at: V3, colour: i32 },
    Smoke { at: V3, up: f64 },
    Sound { noise: Noise, at: V3 },
    /// The water of a cauldron changed colour.
    RedrawWater([i32; 3]),
    /// Pixels for a slot of the texture: slot, width, height, RGBA.
    Upload { slot: i32, w: i32, h: i32, rgba: Vec<u8> },
}

/// Blood in a cauldron's water.
#[derive(Clone, Copy, Debug)]
struct Tint {
    colour: i32,
    amount: f32,
    shown_step: i32,
    shown_tick: i32,
}

/// `BloodSurfaces`
#[derive(Default)]
pub struct Surfaces {
    pub s: SurfaceSettings,
    pub shapes: Shapes,
    pub tiles: BTreeMap<Id, CanvasTile>,
    by_key: HashMap<Key, Id>,
    by_pos: HashMap<[i32; 3], Vec<Id>>,
    next: Id,
    pub rng: JRandom,
    pub now: i32,
    pub atlas: Atlas,
    pub effects: Vec<Effect>,
    pub runs: Vec<Run>,
    serial: u32,
    /// Set while blood lands that was on a block before.
    landing_share: f32,
    /// Until when nothing runs down a column again.
    cooldown: HashMap<(Key, i32), i32>,
    falling: Vec<Falling>,
    changed: HashMap<[i32; 3], u32>,
    near_changed: HashSet<[i32; 3]>,
    tints: HashMap<[i32; 3], Tint>,
    /// What the cauldrons' water looks like: the share in the top byte.
    pub water: HashMap<[i32; 3], u32>,
    heat: HashMap<[i32; 3], u8>,
    heat_round: i32,
    relax_cursor: usize,
    pub saved: saved::Stains,
    /// How often all of it was cleared: a drop born before leaves nothing.
    pub clears: u32,
    /// How long blood stays in the settings' scene; 0 in the world.
    pub stage_life: i32,
}

impl Surfaces {
    pub fn pattern(&self) -> bool {
        self.s.highlight_mode.as_deref() != Some("block")
    }
    pub fn resolution(&self) -> i32 {
        if self.s.resolution == 16 { 16 } else { 8 }
    }
    /// `lifetimeTicks`
    pub fn lifetime(&self, min: i32) -> i32 {
        if self.stage_life != 0 {
            return self.stage_life;
        }
        if self.s.lasts_forever() { tile::FOREVER } else { (self.s.lifetime_seconds * 20).max(min) }
    }
    pub fn ink(&self, colour: i32) -> Ink {
        Ink { colour, now: self.now, lifetime: self.lifetime(0), pattern: self.pattern(), share: self.landing_share }
    }
    pub fn tile_by_key(&self, key: &Key) -> Option<Id> {
        self.by_key.get(key).copied()
    }
    pub fn tiles_at(&self, pos: [i32; 3]) -> &[Id] {
        self.by_pos.get(&pos).map_or(&[], Vec::as_slice)
    }

    /// Makes room if there are too many, and puts the tile in.
    fn add(&mut self, w: &dyn World, tile: CanvasTile) -> Id {
        if self.tiles.len() as i64 >= i64::from(self.s.max_tiles) {
            self.evict_oldest(w);
        }
        self.put(tile)
    }
    fn put(&mut self, mut tile: CanvasTile) -> Id {
        tile.made_detailed = blocks::detailed();
        if let Some(old) = self.tile_by_key(&tile.key) {
            self.remove(old);
        }
        self.next += 1;
        let id = self.next;
        self.by_key.insert(tile.key, id);
        self.by_pos.entry(tile.pos).or_default().push(id);
        self.tiles.insert(id, tile);
        id
    }
    /// Out of the maps; its slot is free again.
    fn take(&mut self, id: Id) -> Option<CanvasTile> {
        let mut tile = self.tiles.remove(&id)?;
        self.by_key.remove(&tile.key);
        if let Some(at) = self.by_pos.get_mut(&tile.pos) {
            at.retain(|&o| o != id);
            if at.is_empty() {
                self.by_pos.remove(&tile.pos);
            }
        }
        self.atlas.release(tile.slot);
        tile.slot = -1;
        Some(tile)
    }
    pub fn remove(&mut self, id: Id) {
        if let Some(tile) = self.take(id) {
            self.saved.changed(tile.pos);
        }
    }
    fn evict_oldest(&mut self, w: &dyn World) {
        let oldest = self.tiles.iter().min_by_key(|(_, t)| t.last_touched).map(|(&id, _)| id);
        if let Some(id) = oldest {
            self.park(id, &|state| Some(w.info(state).id.clone()));
            self.remove(id);
        }
    }

    /// `clearAround`: how many tiles went.
    pub fn clear_around(&mut self, at: V3, radius: f64) -> usize {
        let near = |t: &CanvasTile| (V3::of(t.pos) + V3([0.5; 3])).distance_sqr(at) <= radius * radius;
        let gone: Vec<Id> = self.tiles.iter().filter(|(_, t)| near(t)).map(|(&id, _)| id).collect();
        gone.iter().for_each(|&id| self.remove(id));
        gone.len()
    }
    /// `clearBlock`
    pub fn clear_block(&mut self, pos: [i32; 3]) -> usize {
        let gone = self.tiles_at(pos).to_vec();
        gone.iter().for_each(|&id| self.remove(id));
        gone.len()
    }

    /// `clear`: everything off the blocks, and out of the world's files.
    pub fn clear(&mut self, w: &dyn World) {
        self.wipe(w);
        self.drop_all();
    }
    /// `unloadAll`: off the blocks, and into the files.
    pub fn unload(&mut self, name: &dyn Fn(u32) -> Option<String>) {
        self.leave(name);
        self.drop_all();
    }
    /// Everything off the blocks.
    pub fn drop_all(&mut self) {
        self.clears += 1;
        let ids: Vec<Id> = self.tiles.keys().copied().collect();
        for id in ids {
            self.take(id);
        }
        for (pos, _) in self.water.drain() {
            self.effects.push(Effect::RedrawWater(pos));
        }
        self.tints.clear();
        self.changed.clear();
        self.near_changed.clear();
        self.falling.clear();
        self.runs.clear();
        self.cooldown.clear();
        self.shapes.clear();
    }

    fn sound(&mut self, noise: Noise, at: V3) {
        self.effects.push(Effect::Sound { noise, at });
    }
    fn fog(&mut self, at: V3, colour: i32) {
        self.effects.push(Effect::Fog { at, colour });
    }
    fn wide_view(&self) -> f64 {
        f64::from(self.s.render_distance).powi(2)
    }
    fn beyond_view(&self, w: &dyn World, p: V3) -> bool {
        w.player().is_some_and(|at| at.distance_sqr(p) > self.wide_view())
    }
}

/// A level direction as a bit of `exposed_mask`.
fn bit(d: Dir) -> i32 {
    1 << d as i32
}
