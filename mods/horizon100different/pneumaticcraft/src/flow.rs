//! Slice 9: the flow-detector tube module's pure rules.
//!
//! `runtime.rs` is slice 1's file, `tubes.rs` slice 2's, `wrench.rs` slice 4's,
//! `overpressure.rs` slice 5's, `safety_valve.rs` slice 6's, `gauge.rs` slice 7's and
//! `regulator.rs` slice 8's; each slice's pure part is its own small, tested module.
//!
//! Upstream (`PneumaticCraft: Repressurized`, `pnc-repressurized` `1.21` @ `0206d00`,
//! `FlowDetectorModule`, `AbstractRedstoneEmittingModule`, `IInfluenceDispersing`,
//! `MachineAirHandler.disperseAir` and `PressureTubeBlock.getSignal`, read 2026-12-17):
//!
//! * the flow detector is an **inline** module that counts the air the tube disperses
//!   through its own side (`onAirDispersion` -> `flow += amount`), and every tick it emits
//!   `flow / 5` as its redstone level (`setRedstone`, clamped to 0..15, re-notifying the
//!   neighbours only when the level changed), then resets the count;
//! * its `getMaxDispersion` is `Integer.MAX_VALUE`: it observes the flow, it never caps it;
//! * an inline module answers every query face but the one opposite its own side
//!   (`getSignal`: `side.getOpposite() == face || face != side && tm.isInline()`, with the
//!   hook's `face` being Java's `side.getOpposite()`).

use crate::tubes::{Side, Sides};

/// The redstone level a flow detector emits for the air that moved through its side in one
/// tick (`FlowDetectorModule.tickServer`: `setRedstone(flow / 5)`, clamped by
/// `AbstractRedstoneEmittingModule.setRedstone`).
#[must_use]
pub fn redstone(flow: i32) -> i32 {
    // FlowDetectorModule.tickServer: setRedstone(flow / 5); Java and Rust both truncate.
    (flow / 5).clamp(0, 15)
}

/// The signal a tube gives on `face` (the hook's side, the one touching the reader) when
/// `sides` carries inline flow detectors emitting `level`: an inline module answers every
/// face but the one opposite its own.
#[must_use]
pub fn signal(sides: Sides, face: Side, level: i32) -> i32 {
    // PressureTubeBlock.getSignal: `face != side && tm.isInline()`, where the hook's `face`
    // is Java's `side.getOpposite()`.
    if sides.iter().any(|side| face != side.opposite()) {
        level.clamp(0, 15)
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_redstone_level_is_the_flow_over_five() {
        // FlowDetectorModule.tickServer: setRedstone(flow / 5), integer division.
        assert_eq!(redstone(0), 0);
        assert_eq!(redstone(4), 0, "under 5 mL a tick emits nothing");
        assert_eq!(redstone(5), 1);
        assert_eq!(redstone(16), 3);
        assert_eq!(redstone(74), 14);
        assert_eq!(redstone(75), 15);
    }

    #[test]
    fn the_redstone_level_is_clamped() {
        // AbstractRedstoneEmittingModule.setRedstone: Mth.clamp(level, 0, 15).
        assert_eq!(redstone(76), 15);
        assert_eq!(redstone(10_000), 15);
        assert_eq!(redstone(-7), 0, "a negative count clamps to nothing");
    }

    #[test]
    fn an_inline_module_answers_every_face_but_its_opposite() {
        let south = Sides::of([Side::South]);
        assert_eq!(signal(south, Side::South, 7), 7, "its own face answers");
        assert_eq!(
            signal(south, Side::East, 7),
            7,
            "and every perpendicular one"
        );
        assert_eq!(signal(south, Side::Up, 7), 7);
        assert_eq!(signal(south, Side::Down, 7), 7);
        assert_eq!(signal(south, Side::West, 7), 7);
        assert_eq!(
            signal(south, Side::North, 7),
            0,
            "the face opposite the module is the one it does not answer"
        );
        assert_eq!(
            signal(Sides::NONE, Side::South, 7),
            0,
            "no module, no signal"
        );
        assert_eq!(signal(south, Side::South, 99), 15, "the level is clamped");
    }
}
