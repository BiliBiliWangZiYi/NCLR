//! Slice 10: the tube junction's pure rules.
//!
//! `runtime.rs` is slice 1's file, `tubes.rs` slice 2's, `wrench.rs` slice 4's,
//! `overpressure.rs` slice 5's, `safety_valve.rs` slice 6's, `gauge.rs` slice 7's,
//! `regulator.rs` slice 8's and `flow.rs` slice 9's; each slice's pure part is its own
//! small, tested module.
//!
//! Upstream (`PneumaticCraft: Repressurized`, `pnc-repressurized` `1.21` @ `0206d00`,
//! `TubeJunctionBlockEntity`, `TubeJunctionBlock`, `MachineAirHandler`, read 2026-12-17):
//!
//! * one block entity holds **two** `MachineAirHandler(TIER_TWO, 4_000)`s (`airHandler` and
//!   `tube2Handler`), each with its own air, its own overpressure check and its own saved
//!   payload (the second under `tube2`);
//! * the block state's `axis` is the one axis **no** side connects through
//!   (`canConnectPneumatic(side)` is `side.getAxis() != AXIS`), so the other two axes are the
//!   two channels crossing in one block: a line along one passes a line along the other
//!   without mixing;
//! * which handler a connected face reaches is `getAirHandler`'s condition:
//!   `(axis == X && dir == Y) || (axis == Y && dir == Z) || (axis == Z && dir == X)` is
//!   `tube2Handler`, every other connectable face the main one;
//! * the plain wrench click rotates `AXIS` to the next axis (`Axis.values()[(ordinal + 1) % 3]`)
//!   and both handlers keep their air - they only serve different faces afterwards;
//! * a junction's handlers never vent: nothing in `TubeJunctionBlockEntity` ever sets a leak
//!   direction (unlike the tube's own `tickServer`).

use crate::tubes::{Side, Sides};

/// The volume of each of the junction's two handlers (`new MachineAirHandler(TIER_TWO, 4000)`).
pub const VOLUME: i32 = 4_000;
/// `PressureTier.TIER_TWO.getDangerPressure`.
pub const DANGER_PRESSURE: f32 = 20.0;

/// One of the three axes a block state's `axis` property names (vanilla's `Direction.Axis`,
/// in its own order X, Y, Z).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Axis {
    /// East and west.
    X,
    /// Up and down.
    Y,
    /// North and south.
    Z,
}

impl Axis {
    /// All three, in `Axis.values()` order.
    pub const ALL: [Self; 3] = [Self::X, Self::Y, Self::Z];

    /// The axis a side lies on (`Direction.getAxis`).
    #[must_use]
    pub const fn of_side(side: Side) -> Self {
        match side {
            Side::East | Side::West => Self::X,
            Side::Up | Side::Down => Self::Y,
            Side::North | Side::South => Self::Z,
        }
    }

    /// The axis an `axis` block state property value names.
    #[must_use]
    pub fn of_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|axis| axis.name() == name)
    }

    /// The property value, as `/setblock` writes it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::X => "x",
            Self::Y => "y",
            Self::Z => "z",
        }
    }

    /// The next axis, which is what a plain wrench click on the junction rotates to
    /// (`Axis.values()[(ordinal + 1) % Axis.values().length]`).
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::X => Self::Y,
            Self::Y => Self::Z,
            Self::Z => Self::X,
        }
    }

    /// The four sides the junction connects through: every side off this axis
    /// (`canConnectPneumatic`).
    #[must_use]
    pub fn crossing_sides(self) -> Sides {
        Sides::of(
            Side::ALL
                .into_iter()
                .filter(|side| Axis::of_side(*side) != self),
        )
    }
}

/// Which of the junction's two air handlers a side reaches (`getAirHandler`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    /// The main handler, saved as the tube's ordinary `air`.
    Main,
    /// The second handler (`tube2Handler` upstream), saved under its own key.
    Second,
}

impl Channel {
    /// Both, in the order their airs are kept.
    pub const ALL: [Self; 2] = [Self::Main, Self::Second];

    /// The index into a `[main, second]` pair.
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::Main => 0,
            Self::Second => 1,
        }
    }

    /// The name the readout uses.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Main => "main",
            Self::Second => "second",
        }
    }
}

/// Whether the junction accepts a connection on `side` (`canConnectPneumatic`): every side
/// off the block state's `axis`.
#[must_use]
pub fn connects(axis: Axis, side: Side) -> bool {
    Axis::of_side(side) != axis
}

/// The handler a side reaches, `None` where the junction does not connect
/// (`getAirHandler`: the second handler on the axis after `AXIS`, the main one on the other).
#[must_use]
pub fn channel(axis: Axis, side: Side) -> Option<Channel> {
    if !connects(axis, side) {
        return None;
    }
    if Axis::of_side(side) == axis.next() {
        Some(Channel::Second)
    } else {
        Some(Channel::Main)
    }
}

/// The axis a channel serves: the second handler is on `AXIS`'s next axis, the main one on
/// the remaining axis.
#[must_use]
pub fn channel_axis(axis: Axis, channel: Channel) -> Axis {
    match channel {
        Channel::Second => axis.next(),
        Channel::Main => axis.next().next(),
    }
}

/// The handler and its saved air a side reaches.
#[must_use]
pub fn handler_air(
    axis: Axis,
    side: Side,
    main_air: i32,
    second_air: i32,
) -> Option<(Channel, i32)> {
    let channel = channel(axis, side)?;
    let air = match channel {
        Channel::Main => main_air,
        Channel::Second => second_air,
    };
    Some((channel, air))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_junction_connects_on_every_side_but_its_axis() {
        // canConnectPneumatic(side) = side.getAxis() != AXIS.
        for axis in Axis::ALL {
            for side in Side::ALL {
                assert_eq!(
                    connects(axis, side),
                    Axis::of_side(side) != axis,
                    "{axis:?} {side:?}"
                );
            }
            assert_eq!(
                axis.crossing_sides().count(),
                4,
                "four sides connect on {axis:?}"
            );
            for side in Side::ALL {
                assert_eq!(axis.crossing_sides().has(side), connects(axis, side));
            }
        }
        assert_eq!(Axis::of_side(Side::East), Axis::X);
        assert_eq!(Axis::of_side(Side::West), Axis::X);
        assert_eq!(Axis::of_side(Side::Up), Axis::Y);
        assert_eq!(Axis::of_side(Side::Down), Axis::Y);
        assert_eq!(Axis::of_side(Side::North), Axis::Z);
        assert_eq!(Axis::of_side(Side::South), Axis::Z);
        for axis in Axis::ALL {
            assert_eq!(Axis::of_name(axis.name()), Some(axis));
        }
        assert_eq!(Axis::of_name("sideways"), None);
    }

    #[test]
    fn each_crossing_channel_owns_one_axis() {
        // getAirHandler: (X, Y), (Y, Z), (Z, X) are the second handler; the rest the main one.
        for (axis, second, main) in [
            (Axis::X, Side::Up, Side::North),
            (Axis::Y, Side::South, Side::East),
            (Axis::Z, Side::East, Side::Up),
        ] {
            assert_eq!(channel(axis, second), Some(Channel::Second), "{axis:?}");
            assert_eq!(
                channel(axis, second.opposite()),
                Some(Channel::Second),
                "both sides of one axis reach the same handler"
            );
            assert_eq!(channel(axis, main), Some(Channel::Main), "{axis:?}");
            assert_eq!(
                channel(axis, main.opposite()),
                Some(Channel::Main),
                "both sides of one axis reach the same handler"
            );
            assert_eq!(
                channel_axis(axis, Channel::Second),
                Axis::of_side(second),
                "the second channel is on the axis after AXIS"
            );
            assert_eq!(channel_axis(axis, Channel::Main), Axis::of_side(main));
            // The AXIS's own sides connect nowhere.
            for side in Side::ALL {
                if Axis::of_side(side) == axis {
                    assert_eq!(channel(axis, side), None, "{axis:?} {side:?}");
                }
            }
        }
        assert_eq!(Channel::Main.index(), 0);
        assert_eq!(Channel::Second.index(), 1);
        assert_eq!(Channel::Main.name(), "main");
        assert_eq!(Channel::Second.name(), "second");
    }

    #[test]
    fn a_side_reaches_only_its_channel_s_air() {
        // The two handlers keep their own air: a side reads its channel's, never the other's.
        assert_eq!(
            handler_air(Axis::Y, Side::East, 500, 900),
            Some((Channel::Main, 500)),
            "east is the main (X) channel at axis Y"
        );
        assert_eq!(
            handler_air(Axis::Y, Side::North, 500, 900),
            Some((Channel::Second, 900)),
            "north is the second (Z) channel at axis Y"
        );
        assert_eq!(
            handler_air(Axis::Y, Side::Up, 500, 900),
            None,
            "the axis refuses"
        );
        assert_eq!(
            handler_air(Axis::X, Side::Up, 500, 900),
            Some((Channel::Second, 900))
        );
        assert_eq!(
            handler_air(Axis::X, Side::North, 500, 900),
            Some((Channel::Main, 500))
        );
        assert_eq!(
            handler_air(Axis::Z, Side::East, 500, 900),
            Some((Channel::Second, 900))
        );
        assert_eq!(
            handler_air(Axis::Z, Side::Up, 500, 900),
            Some((Channel::Main, 500)),
            "up is the main (Y) channel at axis Z"
        );
    }

    #[test]
    fn the_wrench_rotates_the_axis_through_three() {
        // Axis.values()[(ordinal + 1) % 3]: X -> Y -> Z -> X.
        assert_eq!(Axis::X.next(), Axis::Y);
        assert_eq!(Axis::Y.next(), Axis::Z);
        assert_eq!(Axis::Z.next(), Axis::X);
        let mut axis = Axis::Y;
        for _ in 0..3 {
            axis = axis.next();
        }
        assert_eq!(axis, Axis::Y, "three clicks return to the start");
    }
}
