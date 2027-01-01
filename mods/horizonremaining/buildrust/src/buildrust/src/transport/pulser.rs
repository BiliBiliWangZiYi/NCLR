//! The autarchic gate's energy pulser (`EnergyPulser`): a progress from 0 to 1 that, once it passes half, sends 1 MJ in from the west side.

use rekkit_core::side::Direction;
use serde::{Deserialize, Serialize};

/// `EnergyPulser#getPulseSpeed`: progress added per game tick.
pub const PULSE_SPEED: f32 = 0.1;
/// `EnergyPulser#update`: the progress at which the MJ goes out (`progress > 0.5`).
pub const SEND_AT: f32 = 0.5;
/// `EnergyPulser#update`: `receiveEnergy(1.0F, ...)`.
pub const PULSE_MJ: f32 = 1.0;
/// `EnergyPulser#update`: `ForgeDirection.WEST`.
pub const PULSE_SIDE: Direction = Direction::West;

/// What a pulse hands to the power store: `mj` in from `side`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pulse {
    pub side: Direction,
    pub mj: f32,
}

/// The pulser's state (`progress`, `progressPart`, `isActive`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct EnergyPulser {
    /// `progress`: 0 to 1 over one pulse.
    pub progress: f32,
    /// `progressPart`: 0 idle, 1 rising, 2 sent.
    pub part: u8,
    /// `isActive`: set by `enablePulse` while the gate's pulse action is on; a pulse starts only from idle.
    pub active: bool,
}

impl EnergyPulser {
    /// `enablePulse`: the gate's pulse action is on this tick.
    pub fn enable(&mut self) {
        self.active = true;
    }

    /// `disablePulse`: cleared at the start of each gate resolution.
    pub fn disable(&mut self) {
        self.active = false;
    }

    /// `update`, once per game tick. `has_store` is whether the pipe has a power store (`powerReceptor != null`).
    /// Returns the pulse on the tick it goes out.
    pub fn update(&mut self, has_store: bool) -> Option<Pulse> {
        if !has_store {
            return None;
        }
        if self.part == 0 {
            if self.active {
                self.part = 1;
            }
            return None;
        }
        self.progress += PULSE_SPEED;
        if self.progress > SEND_AT && self.part == 1 {
            self.part = 2;
            return Some(Pulse {
                side: PULSE_SIDE,
                mj: PULSE_MJ,
            });
        }
        // A pulse that reached 1.0 restarts (`progress >= 1.0`).
        if self.progress >= 1.0 {
            self.progress = 0.0;
            self.part = 0;
        }
        None
    }
}
