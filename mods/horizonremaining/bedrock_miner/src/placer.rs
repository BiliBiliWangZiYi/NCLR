//! `BlockPlacer.kt` and `BlockBreaker.kt`.
use std::cell::RefCell;

use crate::flow::{self, OutOfRange, Reached};
use crate::inventory::{self, PISTON};
use crate::mc::{self, *};
use crate::options::REMOVE_GHOST_BLOCKS;

thread_local!(static GHOSTS: RefCell<Vec<Pos>> = const { RefCell::new(Vec::new()) });

fn check_range(p: Pos) -> Reached {
    if mc::in_range(p) { Ok(()) } else { Err(OutOfRange) }
}

pub fn place(p: Pos, item: &str) -> Reached {
    check_range(p)?;
    if mc::player().is_some() && inventory::switch_to_offhand(item) {
        let [x, y, z] = p.map(f64::from);
        mc::use_offhand_on(p, DOWN, [x + 0.5, y, z + 0.5]);
    }
    Ok(())
}

/// The look that places a piston facing `direction`.
pub fn yaw_pitch(direction: Dir) -> (f32, f32) {
    match direction {
        UP => (0.0, 90.0),
        DOWN => (0.0, -90.0),
        SOUTH => (180.0, 0.0),
        EAST => (90.0, 0.0),
        WEST => (-90.0, 0.0),
        _ => (0.0, 0.0),
    }
}

/// `vanillaPistonPlacement1`: tells the server the look.
pub fn face(direction: Dir) -> (f32, f32) {
    let (yaw, pitch) = yaw_pitch(direction);
    mc::send_look(yaw, pitch);
    (yaw, pitch)
}

/// `vanillaPistonPlacement2`.
pub fn place_piston(p: Pos, direction: Dir) -> Reached {
    check_range(p)?;
    let Some(player) = mc::player() else { return Ok(()) };
    if inventory::switch_to_offhand(PISTON) {
        let step = STEPS[direction].map(f64::from);
        let at = add(center(rel(p, direction ^ 1)), scale(step, 0.5));
        let (yaw, pitch) = yaw_pitch(direction);
        mc::set_look(yaw, pitch);
        mc::send_look(yaw, pitch);
        mc::use_offhand_on(p, direction, at);
        mc::set_look(player.yaw, player.pitch);
    }
    Ok(())
}

/// Carpet's accurate placement: the facing is in the hit's x.
pub fn place_piston_carpet(p: Pos, direction: Dir) -> Reached {
    check_range(p)?;
    let Some(player) = mc::player() else { return Ok(()) };
    if inventory::switch_to_offhand(PISTON) {
        let [x, y, z] = p.map(f64::from);
        let (yaw, pitch) = yaw_pitch(direction);
        mc::set_look(yaw, pitch);
        mc::use_offhand_on(p, direction, [x + 2.0 + direction as f64 * 2.0, y, z]);
        mc::set_look(player.yaw, player.pitch);
    }
    Ok(())
}

pub async fn break_block(p: Pos) -> Reached {
    check_range(p)?;
    if !inventory::switch_to_pickaxe().await || inventory::selected_protected() {
        mc::action_bar(inventory::worn());
        return Ok(());
    }
    flow::internal_break(|| mc::start_destroy(p, UP));
    if REMOVE_GHOST_BLOCKS.get() {
        GHOSTS.with_borrow_mut(|g| {
            if !g.contains(&p) {
                g.push(p);
            }
        });
    }
    Ok(())
}

/// `removeAllGhostBlock`: the sections are built again two ticks on.
pub fn remove_ghosts() {
    let ghosts = GHOSTS.take();
    if !ghosts.is_empty() {
        flow::launch_task(async move {
            flow::ticks(2).await;
            ghosts.into_iter().for_each(mc::remesh);
        });
    }
}
