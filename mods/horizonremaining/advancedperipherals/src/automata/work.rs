//! Doing something in the world with a core: its wait, its fuel and its wear.

use mod_api::{RandomSource, ServerHost, Tag};
use mainframe::computers::addon::Site;

use super::Core;
use super::rules::{BREAK_CHANCE, Operation};
use crate::shared::{cooldown, custom};

const RATE: &str = "rate";

/// How fast the core was told to work.
pub fn rate(site: &mut Site<'_>) -> u32 {
    match site.worn().and_then(|worn| worn.as_ref()).and_then(|core| custom::get(&core.components, RATE)) {
        Some(Tag::Int(rate)) => u32::try_from(*rate).unwrap_or(1).max(1),
        _ => 1,
    }
}

pub fn set_rate(site: &mut Site<'_>, core: &Core, rate: i32) -> Result<(), String> {
    if rate < 1 || rate as u32 > core.max_rate {
        return Err(format!("The rate must be from 1 to {}", core.max_rate));
    }
    keep(site, RATE, (rate > 1).then_some(Tag::Int(rate)));
    Ok(())
}

/// Keep something on the core.
pub fn keep(site: &mut Site<'_>, key: &str, value: Option<Tag>) {
    if let Some(Some(core)) = site.worn() {
        custom::set(&mut core.components, key, value);
    }
}

/// What the core keeps.
pub fn kept(site: &mut Site<'_>, key: &str) -> Option<Tag> {
    custom::get(&site.worn()?.as_ref()?.components, key).cloned()
}

/// Do `f` if the core has waited and the turtle has the fuel. What fails is free.
pub fn work<T>(
    host: &mut dyn ServerHost, site: &mut Site<'_>, core: &Core, operation: Operation, times: u32,
    f: impl FnOnce(&mut dyn ServerHost, &mut Site<'_>) -> Result<T, String>,
) -> Result<T, String> {
    cooldown::check(site, operation.name)?;
    let rate = rate(site).min(core.max_rate);
    let cost = operation.cost(times, rate);
    if site.turtle.as_ref().is_none_or(|t| t.fuel < cost) {
        return Err(format!("Not enough fuel, {cost} needed"));
    }
    let done = f(host, site)?;
    if let Some(turtle) = site.turtle.as_deref_mut() {
        turtle.fuel = turtle.fuel.saturating_sub(cost);
    }
    cooldown::start(site, operation.name, operation.wait_at(rate));
    if core.overpowered && site.level.with_random(host, |r| r.next_float()).is_some_and(|n| n < BREAK_CHANCE)
        && let Some(worn) = site.worn()
    {
        *worn = None;
    }
    Ok(done)
}
