//! Pipe wires (`Pipe#updateSignalState`, `readNearbyPipesSignal`, `receiveSignal`): four colours, each carrying a strength that drops by one per pipe.

use super::connect::{Family, Neighbour, Pipe};
use rekkit_core::side::Direction;
use serde::{Deserialize, Serialize};

/// `Pipe#updateSignalStateForColor`: the strength a gate's signal action puts on a wire (`receiveSignal(255, color)`).
pub const SOURCE: u8 = 255;

/// `IPipe.WireColor`, in ordinal order: the index of a pipe's wire arrays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WireColor {
    Red,
    Blue,
    Green,
    Yellow,
}

impl WireColor {
    pub const ALL: [WireColor; 4] = [
        WireColor::Red,
        WireColor::Blue,
        WireColor::Green,
        WireColor::Yellow,
    ];

    /// The edge of the pipe's core it runs along (`PipeWorldRenderer#renderPipe`).
    const fn edge(self) -> [f32; 3] {
        match self {
            WireColor::Red => [0.25, 0.75, 0.25],
            WireColor::Blue => [0.75, 0.75, 0.75],
            WireColor::Green => [0.75, 0.25, 0.25],
            WireColor::Yellow => [0.25, 0.25, 0.75],
        }
    }

    /// The boxes it is drawn as, going on to the sides in `links` (`pipeWireRender`):
    /// min x, min y, min z, max x, max y, max z in blocks.
    pub fn boxes(self, links: u8) -> Vec<[f32; 6]> {
        let edge = self.edge();
        let on = |side: Direction| links & side.bit() != 0;
        let ends = [
            (on(Direction::West), on(Direction::East)),
            (on(Direction::Down), on(Direction::Up)),
            (on(Direction::North), on(Direction::South)),
        ];
        let thick = |i: usize| match edge[i] {
            0.25 => (0.2, 0.25),
            far => (far, far + 0.05),
        };
        let strip = |axis: usize, (low, high): (f32, f32)| {
            let mut b = [0.0; 6];
            for i in 0..3 {
                (b[i], b[i + 3]) = if i == axis { (low, high) } else { thick(i) };
            }
            b
        };
        let found = links != 0;
        let mut center = !found;
        let mut all = Vec::new();
        for axis in 0..3 {
            let others = (0..3).any(|i| i != axis && (ends[i].0 || ends[i].1));
            let (mut low, mut high) = (0.25, 0.75);
            match ends[axis] {
                (true, true) => (low, high) = (0.0, 1.0),
                (true, false) => {
                    low = 0.0;
                    if others && edge[axis] == 0.25 {
                        high = 0.25;
                    }
                    center |= others && edge[axis] != 0.25;
                }
                (false, true) => {
                    high = 1.0;
                    if others && edge[axis] == 0.75 {
                        low = 0.75;
                    }
                    center |= others && edge[axis] != 0.75;
                }
                (false, false) if found => continue,
                (false, false) => {}
            }
            all.push(strip(axis, (low, high)));
        }
        if center {
            all.push(strip(0, thick(0)));
        }
        all
    }

    /// The ordinal, the index into `Wires::strength`.
    pub const fn index(self) -> usize {
        self as usize
    }
}

/// What a neighbour carries: `Some(strength)` when its wire of `color` joins this pipe, `None` otherwise.
/// The glue answers with `wire_joins` and the neighbour's `wireSet`.
pub trait Nearby {
    fn wire(&self, side: Direction, color: WireColor) -> Option<u8>;
}

/// `Pipe#isWireConnectedTo` for two pipes: a structure pipe on either side joins; otherwise the pipes must connect.
pub fn wire_joins(this: Pipe, other: Pipe, always: bool) -> bool {
    this.family == Family::Structure
        || other.family == Family::Structure
        || this.joins(Neighbour::Pipe(other), always)
}

/// The strength each colour carries in one pipe (`signalStrength`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wires {
    pub strength: [u8; 4],
}

/// What the glue must do after a colour's update.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Spread {
    /// `receiveSignal(strength - 1)` on the neighbour on `side`, for each joined neighbour, while above 1.
    pub send: Vec<(Direction, u8)>,
    /// The strength dropped to 0, so the neighbours must update too (`internalUpdateScheduled`).
    pub settle: bool,
}

impl Wires {
    /// `receiveSignal`: takes `signal` when it is not 0 and not weaker than what is held; true when it took it.
    pub fn receive(&mut self, color: WireColor, signal: u8) -> bool {
        let held = &mut self.strength[color.index()];
        if signal != 0 && signal >= *held {
            *held = signal;
            true
        } else {
            false
        }
    }

    /// `updateSignalStateForColor` for one colour on a pipe that has that wire; call it only then.
    /// `broadcast` is whether a gate's signal action for this colour is on.
    pub fn update(&mut self, color: WireColor, broadcast: bool, near: &impl Nearby) -> Spread {
        let mut out = Spread::default();
        let i = color.index();
        if broadcast {
            self.receive(color, SOURCE);
        } else {
            // `readNearbyPipesSignal`: the strongest neighbour wire, one less each; a 0 does not count.
            let best = Direction::ALL
                .into_iter()
                .filter_map(|side| near.wire(side, color))
                .map(|s| s.saturating_sub(1))
                .filter(|&s| s != 0)
                .max();
            let found = match best {
                Some(s) => self.receive(color, s),
                None => false,
            };
            if !found && self.strength[i] != 0 {
                self.strength[i] = 0;
                out.settle = true;
            }
        }
        // `updateSignalStateForColor`: above 1, the signal goes on to each joined neighbour, one less.
        if self.strength[i] > 1 {
            for side in Direction::ALL {
                if near.wire(side, color).is_some() {
                    out.send.push((side, self.strength[i] - 1));
                }
            }
        }
        out
    }
}
