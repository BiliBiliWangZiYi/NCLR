//! A core's hand: the selected slot's item, used by a player who isn't there on what's before the turtle.

use mod_api::{ActionOutcome, BlockHit, EntityRef, Hand, ItemResource, ItemStack, PlayerAction, PlayerActionSetup, ServerHost};
use mainframe::computers::addon::{Facing, Site, from_stack, to_stack};

use super::Core;

/// The game takes a player's name: 16 letters at most.
pub const NAME: &str = "Automata";
pub const PLAYER: u128 = 0x6ad5_1f0c_93b2_4e7a_8d10_27c4_5be8_f391;

/// The place before the turtle.
pub fn ahead(site: &Site<'_>) -> [i32; 3] {
    let by = site.turtle.as_ref().map_or([0; 3], |t| t.facing.offset());
    std::array::from_fn(|i| site.pos[i] + by[i])
}

fn yaw(facing: Facing) -> f32 {
    match facing.offset() {
        [0, _, 1] => 0.0,
        [-1, ..] => 90.0,
        [0, _, -1] => 180.0,
        _ => -90.0,
    }
}

/// Whether there's a block there to dig or use.
fn block(host: &dyn ServerHost, site: &Site<'_>) -> Result<[i32; 3], String> {
    let at = ahead(site);
    let name = site.level.block_state(host, at).map(|s| s.block().id(host));
    if name.is_none_or(|n| n.ends_with(":air") || n.ends_with("_air")) { Err("No block to interact with".into()) } else { Ok(at) }
}

pub fn dig(host: &mut dyn ServerHost, site: &mut Site<'_>, core: &Core) -> Result<(), String> {
    let pos = block(host, site)?;
    match act(host, site, core, PlayerAction::BreakBlock { pos })? {
        ActionOutcome::Consumed => Ok(()),
        _ => Err("The block can't be broken".into()),
    }
}

pub fn use_on_block(host: &mut dyn ServerHost, site: &mut Site<'_>, core: &Core) -> Result<(), String> {
    let pos = block(host, site)?;
    let by = site.turtle.as_ref().map_or([0; 3], |t| t.facing.offset());
    let face = by.map(|n| -n);
    let point = std::array::from_fn(|i| f64::from(pos[i]) + 0.5 + f64::from(face[i]) * 0.5);
    match act(host, site, core, PlayerAction::UseOn { hand: Hand::Main, pos, hit: BlockHit::new(point, face, false) })? {
        ActionOutcome::Consumed => Ok(()),
        _ => Err("PASS".into()),
    }
}

pub fn use_on_entity(host: &mut dyn ServerHost, site: &mut Site<'_>, core: &Core, target: EntityRef) -> Result<(), String> {
    match act(host, site, core, PlayerAction::InteractOn { hand: Hand::Main, target, location: [0.0, 0.5, 0.0] })? {
        ActionOutcome::Consumed => Ok(()),
        _ => Err("PASS".into()),
    }
}

/// Act with the selected item, and take back what's left of it and what came of it.
fn act(host: &mut dyn ServerHost, site: &mut Site<'_>, core: &Core, action: PlayerAction) -> Result<ActionOutcome, String> {
    let level = site.level;
    let turtle = site.turtle.as_deref_mut().ok_or("Not a turtle")?;
    let slot = turtle.selected;
    let item = turtle.slots[slot].as_ref().map(|s| from_stack(host, s).ok_or("The item isn't known")).transpose()?;
    let eye = turtle.pos.map(|n| f64::from(n) + 0.5);
    let player = host.fake_player(level, PLAYER, NAME).ok_or("Nobody to do it")?;
    let setup = PlayerActionSetup::new(item.clone(), eye, yaw(turtle.facing), 0.0, false);
    let result = player.perform_action_scoped(host, action, setup).map_err(|why| format!("{why:?}"))?;
    let held = match item {
        Some(tool) if core.overpowered && wears(host, &tool) => Some(tool),
        _ => result.held,
    };
    turtle.slots[slot] = held.and_then(|s| to_stack(host, &s));
    let over: Vec<_> = result.other.iter().filter_map(|s| to_stack(host, s)).filter_map(|s| turtle.store(s)).collect();
    let at = turtle.pos;
    for stack in over.iter().filter_map(|s| from_stack(host, s)).collect::<Vec<ItemStack>>() {
        let _ = level.pop_resource(host, at, stack);
    }
    Ok(result.outcome)
}

fn wears(host: &dyn ServerHost, tool: &ItemStack) -> bool {
    ItemResource::of(tool).damageable(host)
}
