//! The wooden conductive pipe (`PipePowerWood`): its own store, what it pushes out of it each tick, and the overheat count.

use super::connect::Material;
use super::power::{Action, Around, PowerPipe};
use crate::power::{config, Config, Power};
use rekkit_core::side::Direction;
use serde::{Deserialize, Serialize};

/// The overheat count stops here (`MAX_OVERHEAT_TICKS`).
pub const MAX_OVERHEAT_TICKS: i32 = 100;

/// The wooden pipe: its store (`pipe_power_wood`: 1000 MJ, `configure(50, 2, 1000, 1, 1000)`,
/// 1 MJ lost every 100 ticks), its overheat count and the conductive part that carries the MJ.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WoodPipe {
    /// The pipe's own store (`powerProvider`), shared by all sides; the glue saves it apart.
    #[serde(skip)]
    pub store: Power,
    /// Ticks the store has been full, up to `MAX_OVERHEAT_TICKS`.
    pub overheat: i32,
    /// The conductive part (`PipeTransportPower`).
    pub pipe: PowerPipe,
}

/// The store's config, from the table in `crate::power`.
fn store_config() -> Config {
    config("buildrust:pipe_power_wood").expect("pipe_power_wood has a config")
}

/// What the wooden pipe pushes to one side this tick, from its store (`energyToRemove`):
/// above 40 MJ a 40th of it plus 4, above 10 MJ a 10th, else 1 MJ.
pub fn push_for(stored: f32) -> f32 {
    if stored > 40.0 {
        stored / 40.0 + 4.0
    } else if stored > 10.0 {
        stored / 10.0
    } else {
        1.0
    }
}

impl WoodPipe {
    /// A wooden pipe placed at game time `now`.
    pub fn new(now: i64) -> Self {
        Self {
            store: Power::default(),
            overheat: 0,
            pipe: PowerPipe::new(Material::Wood, now),
        }
    }

    /// Whether engines and other machines may push into the store (`getPowerProvider` is not null).
    pub fn takes(&self) -> bool {
        self.overheat == 0
    }

    /// One game tick (`updateEntity`): the conductive part first, then perdition, the overheat
    /// count, and the draw from the store to each side with a power pipe.
    pub fn tick(&mut self, now: i64, around: &impl Around) -> Vec<Action> {
        let mut out = self.pipe.tick(now, around);
        if out.iter().any(|a| matches!(a, Action::Explode)) {
            return out;
        }

        let cfg = store_config();
        self.store.fade(&cfg, now);
        if self.store.stored >= cfg.capacity {
            if self.overheat < MAX_OVERHEAT_TICKS {
                self.overheat += 1;
            }
        } else if self.overheat > 0 {
            self.overheat -= 1;
        }

        for side in Direction::ALL {
            if around.pipe(side) {
                let mj = self.store.spend(1.0, push_for(self.store.stored));
                out.push(Action::ToPipe { side, mj });
            }
        }
        out
    }
}
