//! The tanks of a column (`TileTank`): fill from the bottom up, draw from the bottom, settle downwards.
//! A column is the slice of tanks, bottom first.

use rekkit_core::fluid::{FluidStack, FluidTank};

/// What one tank holds (`TileTank.tank`).
pub const CAPACITY_MB: u32 = 16_000;

/// Fills the column from the bottom up; what one tank does not take goes to the next (`TileTank.fill`).
/// A bottom tank holding another fluid takes nothing. Returns the mB that went in.
pub fn fill(column: &mut [FluidTank], fluid_id: &str, amount_mb: u32) -> u32 {
    let Some(bottom) = column.first() else {
        return 0;
    };
    if bottom.amount_mb() > 0 && bottom.fluid_id().is_some_and(|id| id != fluid_id) {
        return 0;
    }
    let mut total = 0;
    for tank in column.iter_mut() {
        let left = amount_mb - total;
        if left == 0 {
            break;
        }
        total += tank.fill(FluidStack::new(fluid_id, left), true);
    }
    total
}

/// Draws up to `max_mb` from the bottom tank, where a bucket draws (`TileTank.drain`).
pub fn drain(column: &mut [FluidTank], max_mb: u32) -> Option<FluidStack> {
    column.first_mut()?.drain(max_mb, true)
}

/// Each tank pours into the one below as far as that takes it (`TileTank.moveLiquidBelow`).
/// The original's tanks each do this in their own tick.
pub fn settle(column: &mut [FluidTank]) {
    for i in 1..column.len() {
        let (lower, upper) = column.split_at_mut(i);
        let (Some(below), Some(this)) = (lower.last_mut(), upper.first_mut()) else {
            continue;
        };
        let Some(fluid_id) = this.fluid_id().map(String::from) else {
            continue;
        };
        let used = below.fill(FluidStack::new(fluid_id, this.amount_mb()), true);
        if used > 0 {
            this.drain(used, true);
        }
    }
}
