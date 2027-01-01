//! What a scan of the surroundings costs: free up to a radius, then by the block, and nothing beyond another.

use mainframe::computers::addon::Site;

use super::cooldown;

pub const COOLDOWN: u64 = 2000;
pub const FREE_RADIUS: i32 = 8;
pub const MAX_RADIUS: i32 = 16;
const BLOCK_COST: f64 = 0.17;
/// How much energy a turtle's fuel point is worth.
pub const ENERGY_PER_FUEL: u32 = 575;

fn blocks(radius: i32) -> f64 {
    f64::from(2 * radius + 1).powi(3)
}

/// The cost in energy, or none when it's too far.
pub fn cost(radius: i32) -> Option<u32> {
    match radius {
        r if r <= FREE_RADIUS => Some(0),
        r if r <= MAX_RADIUS => Some(((blocks(radius) - blocks(FREE_RADIUS)) * BLOCK_COST).floor() as u32),
        _ => None,
    }
}

pub fn fuel(energy: u32) -> u32 {
    energy.div_ceil(ENERGY_PER_FUEL)
}

/// Pay for a scan, and start its wait. An error says why there can't be one now.
pub fn pay(site: &mut Site<'_>, what: &'static str, radius: i32) -> Result<(), String> {
    if radius < 0 {
        return Err("Radius can't be negative".into());
    }
    let energy = cost(radius).ok_or_else(|| format!("Radius can't be more than {MAX_RADIUS}"))?;
    cooldown::check(site, what)?;
    if energy > 0 {
        let turtle = site.turtle.as_deref_mut().ok_or_else(|| format!("Only a turtle has the fuel for a radius of more than {FREE_RADIUS}"))?;
        let need = fuel(energy);
        turtle.fuel = turtle.fuel.checked_sub(need).ok_or_else(|| format!("Not enough fuel, {need} needed"))?;
    }
    cooldown::start(site, what, COOLDOWN);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scan_is_free_then_paid_then_too_far() {
        assert_eq!([cost(0), cost(8)], [Some(0), Some(0)]);
        // 19^3 - 17^3 blocks more.
        assert_eq!(cost(9), Some((1946.0_f64 * 0.17) as u32));
        assert_eq!(cost(16), Some(5274));
        assert_eq!(cost(17), None);
        assert_eq!([fuel(0), fuel(1), fuel(575), fuel(576), fuel(5274)], [0, 1, 1, 2, 10]);
    }
}
