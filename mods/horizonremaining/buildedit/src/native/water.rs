// For Horizon (a module of `game::client_ambient`): how solid water is drawn, as the View menu says.
// Horizon itself has no way to change that. The code below uses `horizon_core::seams`, which a
// Horizon with that addition has; in every other one the stand-in here takes its place at compile
// time, and the menus leave the option out.

use super::Game;
use horizon_world::registry::BlockStateId;
use mod_buildedit::editor::config;
use std::cell::Cell;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// Found only where `horizon_core` brings no `seams` of its own.
#[allow(dead_code)]
mod seams {
    type See = fn([i32; 3], u32, bool) -> bool;
    pub struct Closed<T>(std::marker::PhantomData<T>);
    pub static SEE_THROUGH: Closed<Option<See>> = Closed(std::marker::PhantomData);
    pub static SEE_THROUGH_ALPHA: Closed<u32> = Closed(std::marker::PhantomData);
    impl<T: Default> Closed<T> {
        pub fn get(&self) -> T {
            T::default()
        }
        pub fn set(&self, _: T) {}
    }
}

pub(crate) fn frame(game: &mut Game<'_>) {
    // This glob shadows the stand-in when there is something to shadow it with.
    #[allow(unused_imports)]
    use horizon_core::*;

    static LAVA: AtomicU64 = AtomicU64::new(0);
    fn see(_: [i32; 3], state: u32, fluid: bool) -> bool {
        let l = LAVA.load(Relaxed);
        fluid && !((l >> 32) as u32..=l as u32).contains(&state)
    }
    // Frames since it ended: the number stays until no section drawn with it is left.
    thread_local!(static ENDED: Cell<Option<u32>> = const { Cell::new(None) });
    // Only the stand-in has no size.
    if size_of_val(&seams::SEE_THROUGH) == 0 {
        return;
    }
    config::WATER.store(true, Relaxed);
    let alpha = (config::water().clamp(0.0, 1.0) * 255.0).round() as u32 + 1;
    let now = seams::SEE_THROUGH.get();
    let ours = now.is_some_and(|f| f as usize == see as fn([i32; 3], u32, bool) -> bool as usize);
    if alpha < 256 && game.player.is_some() {
        if ours {
            seams::SEE_THROUGH_ALPHA.set(alpha);
        } else if now.is_none() {
            let registry: &horizon_world::registry::BlockRegistry = game.pack.assets.registry;
            let lava = (0..registry.len() as u32).filter(|i| registry.state(BlockStateId(*i)).is_some_and(|s| s.name == "minecraft:lava"));
            let (first, last) = lava.fold((u32::MAX, 0), |(a, b), i| (a.min(i), b.max(i)));
            LAVA.store(u64::from(first) << 32 | u64::from(last), Relaxed);
            seams::SEE_THROUGH_ALPHA.set(alpha);
            seams::SEE_THROUGH.set(Some(see));
            game.streaming.reload_sections(&mut game.world);
        }
        ENDED.set(None);
    } else if ours {
        seams::SEE_THROUGH.set(None);
        seams::SEE_THROUGH_ALPHA.set(256);
        game.streaming.reload_sections(&mut game.world);
        ENDED.set(Some(0));
    } else if let Some(n) = ENDED.get() {
        let busy = !game.world.dirty_sections.is_empty() || game.streaming.busy();
        ENDED.set((n < 60).then_some(if busy { 0 } else { n + 1 }));
        if n >= 60 && now.is_none() {
            seams::SEE_THROUGH_ALPHA.set(0);
        }
    }
}
