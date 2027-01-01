//! Liquid pipes (`PipeTransportLiquids`): six side sections and a centre, each a tank with a delay line of what came
//! in. A side takes fluid from its neighbour, the centre shares it over the output sides, and the output sides push it
//! on to the neighbours that take it. A side that goes unused lets its direction expire.

use super::connect::{Family, Material, Pipe};
use super::mj::Power;
use super::{item_kinds, liquid_kinds};
use crate::fluid::{FluidStack, FluidTank};
use crate::side::Direction;
use serde::{Deserialize, Serialize};

/// `PipeTransportLiquids.LIQUID_IN_PIPE` (`= 250`): what one section holds, in mB.
pub const CAPACITY_MB: u32 = 250;
/// `INPUT_TTL` (`= 60`): ticks a side stays an input after it takes fluid.
const INPUT_TTL: i16 = 60;
/// `OUTPUT_TTL` (`= 80`): ticks a side pushes before it rests.
const OUTPUT_TTL: i16 = 80;
/// `OUTPUT_COOLDOWN` (`= 30`): ticks a resting side waits before it may push again.
const OUTPUT_COOLDOWN: i16 = 30;

/// What the block is, given by the glue on each call: its material and the wrench's side (the iron's output side,
/// the wooden and emerald pipes' source side). Kept out of the state, which holds only numbers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Setup {
    pub material: Material,
    pub facing: Option<Direction>,
}

/// The direction of a side (`TransferState`): nothing, taking in, or pushing out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Transfer {
    Idle,
    Input,
    Output,
}

/// One section (`PipeTransportLiquids.PipeSection`): its tank, and the mB that came in per slot of the delay line.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Section {
    pub tank: FluidTank,
    /// `incomming`: mB that came in during each slot. It counts as on its way until its slot comes round again.
    pub incoming: Vec<u32>,
    /// `currentTime`: this tick's slot.
    pub slot: usize,
}

impl Section {
    fn new(delay: u32) -> Self {
        Self {
            tank: FluidTank::new(CAPACITY_MB),
            incoming: vec![0; delay as usize],
            slot: 0,
        }
    }

    /// `setTime` then `moveLiquids`: this tick's slot, whose earlier arrivals are now due.
    fn advance(&mut self, slot: usize) {
        self.slot = slot;
        self.incoming[slot] = 0;
    }

    /// `getAvailable`: what is in the tank, less what is still on its way.
    fn available(&self) -> u32 {
        self.tank
            .amount_mb()
            .saturating_sub(self.incoming.iter().sum())
    }

    /// `drain(max, false)`: the fluid and the amount a drain would give. A tank that holds fluid gives its fluid even
    /// when nothing is available, as the original's does.
    fn offer(&self, flow: u32, max: u32) -> Option<(&str, u32)> {
        Some((self.tank.fluid_id()?, max.min(flow).min(self.available())))
    }

    /// `PipeSection.fill`: takes up to `flow`, less what this slot took already. `do_fill` false only counts.
    fn fill(&mut self, flow: u32, fluid: &str, amount: u32, do_fill: bool) -> u32 {
        let want = amount.min(flow.saturating_sub(self.incoming[self.slot]));
        if want == 0 {
            return 0;
        }
        let taken = self.tank.fill(FluidStack::new(fluid, want), do_fill);
        if do_fill {
            self.incoming[self.slot] += taken;
        }
        taken
    }

    /// `PipeSection.drain`: gives up to `max`, at most `flow` and what is available.
    fn drain(&mut self, flow: u32, max: u32, do_drain: bool) -> Option<FluidStack> {
        let want = max.min(flow).min(self.available());
        self.tank.drain(want, do_drain)
    }
}

/// A liquid pipe's state (`PipeTransportLiquids`): the sides and the centre, the direction and timers of each side,
/// and the wooden pull buffer (`liquidToExtract`). The fluid itself is in the sections' tanks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiquidPipe {
    /// The six sides, in `Direction::ALL` order.
    pub sides: [Section; 6],
    /// The centre (`internalTanks[UNKNOWN]`).
    pub centre: Section,
    /// `transferState` per side.
    pub transfer: [Transfer; 6],
    /// `inputTTL` per side.
    pub input_ttl: [i16; 6],
    /// `outputTTL` per side.
    pub output_ttl: [i16; 6],
    /// `outputCooldown` per side.
    pub output_cooldown: [i16; 6],
    /// `liquidToExtract`: mB a wooden or emerald pipe holds to push on.
    pub pull_mb: u32,
}

/// What a pipe asks of its neighbours.
pub trait Around {
    /// A tank or a liquid pipe is on this side (`instanceof ITankContainer`).
    fn joined(&self, side: Direction) -> bool;
    /// The neighbour on this side takes liquid from the pipe (`canReceiveLiquid`).
    fn open(&self, side: Direction) -> bool;
    /// How much of `fluid`, up to `amount`, the neighbour on this side would take now (its `fill`).
    fn room(&self, side: Direction, fluid: &str, amount: u32) -> u32;
    /// What the tank on this side would give up, up to `max` (its `drain`, not done).
    fn stock(&self, side: Direction, max: u32) -> Option<FluidStack>;
}

/// What the glue must do after a tick.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// Fill the neighbour on `side` with `mb` of `fluid`, from the side facing back. The amount is already taken
    /// from the pipe, so the neighbour must take all of it.
    Push {
        side: Direction,
        fluid: String,
        mb: u32,
    },
    /// Drain `mb` from the tank on `side`, the wooden pull (`container.drain(..., inserted, true)`).
    Drain { side: Direction, mb: u32 },
}

impl LiquidPipe {
    /// A new pipe (`PipeTransportLiquids` constructor): empty, every side idle.
    pub fn new(material: Material) -> Self {
        let delay = liquid_kinds::travel_delay(material);
        Self {
            sides: std::array::from_fn(|_| Section::new(delay)),
            centre: Section::new(delay),
            transfer: [Transfer::Idle; 6],
            input_ttl: [0; 6],
            output_ttl: [OUTPUT_TTL; 6],
            output_cooldown: [0; 6],
            pull_mb: 0,
        }
    }

    /// `PipeLogic*.outputOpen`: whether what is in the pipe may leave by this side.
    fn output_open(setup: Setup, side: Direction) -> bool {
        let pipe = Pipe {
            family: Family::Liquids,
            material: setup.material,
        };
        item_kinds::open(pipe, setup.facing, side)
    }

    /// One game tick (`updateEntity`): `moveLiquids`, then a wooden or emerald pipe's pull from the tank on its source
    /// side. Returns what the glue must do.
    pub fn tick(&mut self, now: i64, setup: Setup, around: &impl Around) -> Vec<Action> {
        let flow = liquid_kinds::flow_rate(setup.material);
        let delay = i64::from(liquid_kinds::travel_delay(setup.material));
        let slot = now.rem_euclid(delay) as usize;
        let mut out = Vec::new();
        let outputs = self.settle(slot, setup, around);
        self.push_out(flow, outputs, around, &mut out);
        self.share_centre(flow, outputs);
        self.gather(flow);
        self.pull(setup, flow, around, &mut out);
        out
    }

    /// `computeCurrentConnectionStatesAndTickFlows`: every section moves to this slot, and each side's direction and
    /// timers move on. Returns how many sides push this tick.
    fn settle(&mut self, slot: usize, setup: Setup, around: &impl Around) -> u32 {
        let mut outputs = 0;
        self.centre.advance(slot);
        for (i, side) in Direction::ALL.into_iter().enumerate() {
            self.sides[i].advance(slot);
            match self.transfer[i] {
                Transfer::Input => {
                    self.input_ttl[i] -= 1;
                    if self.input_ttl[i] <= 0 {
                        self.transfer[i] = Transfer::Idle;
                    }
                }
                _ if !Self::output_open(setup, side) => self.transfer[i] = Transfer::Idle,
                _ if self.output_cooldown[i] > 0 => self.output_cooldown[i] -= 1,
                _ if self.output_ttl[i] <= 0 => {
                    self.transfer[i] = Transfer::Idle;
                    self.output_cooldown[i] = OUTPUT_COOLDOWN;
                    self.output_ttl[i] = OUTPUT_TTL;
                }
                _ if around.joined(side) && around.open(side) => {
                    self.transfer[i] = Transfer::Output;
                    outputs += 1;
                }
                _ => {}
            }
        }
        outputs
    }

    /// `moveFromPipe`: each output side pushes what its section gives, as much as the neighbour takes. A neighbour that
    /// takes nothing costs the side one tick of its output time.
    fn push_out(&mut self, flow: u32, outputs: u32, around: &impl Around, out: &mut Vec<Action>) {
        if outputs == 0 {
            return;
        }
        for (i, side) in Direction::ALL.into_iter().enumerate() {
            if self.transfer[i] != Transfer::Output || !around.joined(side) {
                continue;
            }
            let (fluid, offer) = match self.sides[i].offer(flow, flow) {
                Some((fluid, amount)) if amount > 0 => (fluid.to_string(), amount),
                _ => continue,
            };
            let filled = around.room(side, &fluid, offer);
            self.sides[i].drain(flow, filled, true);
            if filled == 0 {
                self.output_ttl[i] -= 1;
            } else {
                out.push(Action::Push {
                    side,
                    fluid,
                    mb: filled,
                });
            }
        }
    }

    /// `moveFromCenter`: the centre gives each output side a share of what it holds, by how much that side can take.
    fn share_centre(&mut self, flow: u32, outputs: u32) {
        let total = self.centre.available();
        let Some(fluid) = self.centre.tank.fluid_id().map(String::from) else {
            return;
        };
        if total < 1 {
            return;
        }
        for (i, _) in Direction::ALL.into_iter().enumerate() {
            if self.transfer[i] != Transfer::Output {
                continue;
            }
            let available = self.sides[i].fill(flow, &fluid, flow, false);
            let mut share = (f64::from(available) / f64::from(flow) / f64::from(outputs)
                * f64::from(flow.min(total))) as u32;
            if share < 1 {
                share += 1;
            }
            let give = self
                .centre
                .offer(flow, share)
                .map_or(0, |(_, amount)| amount);
            let filled = self.sides[i].fill(flow, &fluid, give, true);
            self.centre.drain(flow, filled, true);
        }
    }

    /// `moveToCenter`: the centre takes from each side that is not an output, by its share of the room left in the
    /// centre. A side holding another fluid than the centre's is left out.
    fn gather(&mut self, flow: u32) {
        let held = self
            .centre
            .offer(flow, flow)
            .map(|(fluid, amount)| (fluid.to_string(), amount));
        let space = CAPACITY_MB.saturating_sub(held.as_ref().map_or(0, |(_, amount)| *amount));
        let mut input = [0_u32; 6];
        let mut count = 0_u32;
        for (i, _) in Direction::ALL.into_iter().enumerate() {
            if self.transfer[i] == Transfer::Output {
                continue;
            }
            if let Some((fluid, amount)) = self.sides[i].offer(flow, flow) {
                let same = match &held {
                    None => true,
                    Some((held_fluid, _)) => held_fluid.as_str() == fluid,
                };
                if same {
                    input[i] = amount;
                    count += 1;
                }
            }
        }
        for (i, _) in Direction::ALL.into_iter().enumerate() {
            if self.transfer[i] == Transfer::Output || input[i] == 0 {
                continue;
            }
            let mut share = (f64::from(input[i]) / f64::from(flow) / f64::from(count)
                * f64::from(flow.min(space))) as u32;
            if share < 1 {
                share += 1;
            }
            let Some((fluid, give)) = self.sides[i]
                .offer(flow, share)
                .map(|(fluid, amount)| (fluid.to_string(), amount))
            else {
                continue;
            };
            let filled = self.centre.fill(flow, &fluid, give, true);
            self.sides[i].drain(flow, filled, true);
        }
    }

    /// `PipeLiquidsWood.updateEntity`: a wooden or emerald pipe pulls up to `flow` from the tank on its source side,
    /// into that side. The glue then drains what went in.
    fn pull(&mut self, setup: Setup, flow: u32, around: &impl Around, out: &mut Vec<Action>) {
        let Some(side) = setup.facing else {
            return;
        };
        if !liquid_kinds::pulls(setup.material) || self.pull_mb == 0 {
            return;
        }
        let Some(stock) = around.stock(side, flow.min(self.pull_mb)) else {
            return;
        };
        let inserted = self.fill(setup, side, &stock.fluid_id, stock.amount_mb);
        if inserted > 0 {
            self.pull_mb -= inserted;
            out.push(Action::Drain { side, mb: inserted });
        }
    }

    /// `PipeLiquidsWood.doWork`: the pull buffer takes power while the tank in front is there.
    pub fn charge(&mut self, setup: Setup, power: &mut Power, tank_in_front: bool) {
        self.pull_mb = liquid_kinds::charge(setup.material, self.pull_mb, power, tank_in_front);
    }

    /// `fill` from a side (`PipeTransportLiquids.fill`): returns what the side takes. A side that takes marks itself an
    /// input for `INPUT_TTL` ticks. The void pipe takes everything and keeps none of it.
    pub fn fill(&mut self, setup: Setup, side: Direction, fluid: &str, amount: u32) -> u32 {
        let i = side as usize;
        let taken = if liquid_kinds::voids(setup.material) {
            amount
        } else {
            let flow = liquid_kinds::flow_rate(setup.material);
            self.sides[i].fill(flow, fluid, amount, true)
        };
        if taken > 0 {
            self.transfer[i] = Transfer::Input;
            self.input_ttl[i] = INPUT_TTL;
        }
        taken
    }

    /// What `fill` would take, without filling.
    pub fn room(&self, setup: Setup, side: Direction, fluid: &str, amount: u32) -> u32 {
        if liquid_kinds::voids(setup.material) {
            return amount;
        }
        let flow = liquid_kinds::flow_rate(setup.material);
        let mut section = self.sides[side as usize].clone();
        section.fill(flow, fluid, amount, false)
    }

    /// Nothing in it, on its way or about to be pulled, and no side still counting: the same as a new pipe.
    pub fn is_idle(&self) -> bool {
        let sections = self.sides.iter().chain(std::iter::once(&self.centre));
        let dry = sections
            .into_iter()
            .all(|section| section.tank.amount_mb() == 0);
        dry && self.pull_mb == 0 && !self.transfer.contains(&Transfer::Input)
    }

    /// How full each section is, in percent of its capacity, for drawing: the six sides, then the centre.
    pub fn levels(&self) -> [u8; 7] {
        let mut out = [0_u8; 7];
        for (o, section) in self
            .sides
            .iter()
            .chain(std::iter::once(&self.centre))
            .enumerate()
        {
            out[o] = (section.tank.amount_mb() * 100 / CAPACITY_MB) as u8;
        }
        out
    }
}
