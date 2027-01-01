//! What a machine works out and does not save (`visitList`, `blocksToPump`), kept while it ticks.

use mod_api::{DimensionKey, LevelRef};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

type Machines<T> = HashMap<(DimensionKey, [i32; 3]), (i64, T)>;

pub struct Kept<T>(LazyLock<Mutex<Machines<T>>>);

impl<T> Kept<T> {
    pub const fn new() -> Self {
        Self(LazyLock::new(Mutex::default))
    }

    /// What was put here in the tick before `now`. Anything older is of a machine that stopped
    /// ticking since, maybe in another world, and starts over from its saved state.
    pub fn take(&self, level: LevelRef, pos: [i32; 3], now: i64) -> Option<T> {
        let mut machines = self.0.lock().ok()?;
        let (at, machine) = machines.remove(&(level.dimension(), pos))?;
        (at == now - 1).then_some(machine)
    }

    /// Reads what another machine put here in this tick or the one before.
    pub fn look<R>(
        &self,
        level: LevelRef,
        pos: [i32; 3],
        now: i64,
        read: impl FnOnce(&T) -> R,
    ) -> Option<R> {
        let machines = self.0.lock().ok()?;
        let (at, machine) = machines.get(&(level.dimension(), pos))?;
        (now - 1..=now).contains(at).then(|| read(machine))
    }

    /// The saved state of the machine was changed: read it again.
    pub fn forget(&self, level: LevelRef, pos: [i32; 3]) {
        if let Ok(mut machines) = self.0.lock() {
            machines.remove(&(level.dimension(), pos));
        }
    }

    pub fn put(&self, level: LevelRef, pos: [i32; 3], now: i64, machine: T) {
        if let Ok(mut machines) = self.0.lock() {
            if now % 1200 == 0 {
                machines.retain(|_, (at, _)| (now - 1..=now).contains(at));
            }
            machines.insert((level.dimension(), pos), (now, machine));
        }
    }
}
