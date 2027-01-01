//! What the mixins below the game crate (Horizon's particle engine, its animate tick) hand to the
//! mod's game side. All on the client thread.

use std::any::Any;
use std::cell::{Cell, RefCell};

/// What the particle engine is being asked to add for.
#[derive(Clone, Default)]
pub enum Mode {
    #[default]
    None,
    /// The blocks' `animateTick`.
    BlockTick,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Origin {
    /// `ParticleEngine.createParticle` of a block crumb: `BLOCK_GENERIC`.
    Generic { state: u32 },
    Sprint { state: u32 },
    Splash,
    /// A vanilla falling leaf, to be replaced or let through.
    Leaves { pos: [i32; 3] },
    /// `FallingBlock.animateTick`'s dust.
    FallingDust { pos: [i32; 3] },
    /// Smoke or a flame of a block's `animateTick`, to be dropped if a furnace's.
    Furnace,
    /// `BeehiveBlock.spawnFluidParticle`
    Honey,
    /// A vanilla item crumb or dust pillar, made again with its texture aligned to pixels.
    Crumb,
}

/// A particle the engine was asked to add, held back for the game side.
pub struct Queued {
    pub origin: Origin,
    /// Horizon's `ParticleOptions`, which this crate cannot name.
    pub options: Box<dyn Any>,
    pub position: [f64; 3],
    pub velocity: [f64; 3],
}

thread_local! {
    static MODE: RefCell<Mode> = const { RefCell::new(Mode::None) };
    static QUEUE: RefCell<Vec<Queued>> = const { RefCell::new(Vec::new()) };
    /// Set while the game side adds a held particle back.
    static BYPASS: Cell<bool> = const { Cell::new(false) };
    static SPLASHES: Cell<usize> = const { Cell::new(0) };
    /// The block state whose particle sprite was asked for last.
    static STATE: Cell<Option<u32>> = const { Cell::new(None) };
    /// The render camera of the last frame.
    static CAMERA: Cell<[f64; 3]> = const { Cell::new([0.0; 3]) };
}

pub fn set_mode(mode: Mode) {
    MODE.with(|m| *m.borrow_mut() = mode);
}

pub fn mode() -> Mode {
    MODE.with(|m| m.borrow().clone())
}

pub fn push(queued: Queued) {
    QUEUE.with(|q| {
        let mut q = q.borrow_mut();
        if q.len() < 4096 {
            q.push(queued);
        }
    });
}

pub fn take() -> Vec<Queued> {
    QUEUE.with(|q| std::mem::take(&mut *q.borrow_mut()))
}

pub fn bypass(on: bool) {
    BYPASS.with(|b| b.set(on));
}

pub fn bypassed() -> bool {
    BYPASS.with(Cell::get)
}

/// The next `count` bubbles and splashes added are `Entity.doWaterSplashEffect`'s.
pub fn expect_splashes(count: usize) {
    SPLASHES.with(|s| s.set(count));
}

pub fn take_splash() -> bool {
    SPLASHES.with(|s| {
        let left = s.get();
        s.set(left.saturating_sub(1));
        left > 0
    })
}

pub fn remember_state(state: u32) {
    STATE.with(|s| s.set(Some(state)));
}

/// The block state of the crumbs being added.
pub fn crumb_state() -> Option<u32> {
    STATE.with(Cell::get)
}

pub fn set_camera(camera: [f64; 3]) {
    CAMERA.with(|c| c.set(camera));
}

pub fn camera() -> [f64; 3] {
    CAMERA.with(Cell::get)
}
