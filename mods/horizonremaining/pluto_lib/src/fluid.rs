//! A1a — the fluid face: storage & transfer over Capabilities.
//!
//! Classification Part 2 row A1a (VERIFIED-A in the catalog pass): fluid
//! storage is public API on this line via the `horizon:fluids` capability
//! (`FLUIDS`, horizon-mod-vocab/src/block/fluid_capability.rs:236), the
//! `ResourceHandler` trait and `move_resources`
//! (horizon-mod-vocab/src/content/resource.rs:488 and :590), and tank
//! declarations via `Registrar::block_fluids`
//! (horizon-mod-vocab/src/parts/default_capabilities.rs:38).
//!
//! REQUIREMENT R1 (CLASSIFICATION.md §4) is baked into the shape of this
//! module: the only trade entry point takes the click itself and answers at
//! the CLICKED block, through that block's own capability. There is no
//! neighbour scan and no placement-target route anywhere in this file —
//! the old line's `fill_bucket_trade` unique-neighbour probe is the exact
//! failure this design refuses to re-create. The shape follows the API's
//! own canonical example (horizon-mod-vocab/src/block/fluid_util.rs:19-52):
//! a tank block's Part calls `fluid_util::interact_with_fluid_handler`
//! with `click.pos`.

use mod_api::{
    BlockClick, BlockSide, Capability, Direction, FluidResource, LevelRef, ModFluidTanks,
    ResourceHandler, ServerHost, fluid_util, move_resources, FLUIDS, Transaction,
};

/// Build a tank declaration for `Registrar::block_fluids`: one tank per
/// capacity (millibuckets), every tank reachable from every face, fillable
/// and drainable. Contents are NOT part of the declaration — they live in
/// the block entity's saved compound under `fluids`
/// (horizon-mod-vocab/src/item/containers.rs, `ModFluidTanks`).
pub fn tank_declaration(capacities: &[i32]) -> ModFluidTanks {
    let all: Vec<usize> = (0..capacities.len()).collect();
    let mut tanks = ModFluidTanks::default();
    tanks.tanks = capacities.to_vec();
    tanks.faces = [
        all.clone(),
        all.clone(),
        all.clone(),
        all.clone(),
        all.clone(),
        all.clone(),
    ];
    tanks.inputs = all.clone();
    tanks.outputs = all;
    tanks
}

/// The declaration for one block: the capacities its pure block
/// entity type declares (`fluid_tanks`, the same source
/// production's `block_entity_fluids` receiver read at hooks.rs
/// 4567, pin 441f49d5), or the skeleton tank's 16,000 mB default
/// when the registry has no type for the block yet.
pub fn tank_declaration_for(block: &str) -> ModFluidTanks {
    match crate::pure::block_entity_api_v1::fluid_tanks(block) {
        Some(capacities) => {
            let capacities: Vec<i32> = capacities
                .iter()
                .map(|capacity| i32::try_from(*capacity).unwrap_or(i32::MAX))
                .collect();
            tank_declaration(&capacities)
        }
        None => tank_declaration(&[16_000]),
    }
}

/// The clicked block's OWN fluid storage, asked at the clicked position
/// through the clicked face — and nowhere else. This is the whole lookup:
/// if the clicked block has no tanks, the answer is `None` and the click
/// falls through untouched (R1: no neighbour decides the route instead).
pub fn clicked_storage(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    side: Option<Direction>,
) -> Option<Capability<dyn ResourceHandler<FluidResource>>> {
    level.capability(host, &FLUIDS, pos, side)
}

/// Answer a bucket/container click at the clicked block: fill the held
/// container from the clicked block's tanks, or empty it into them,
/// whichever moves first, in the helper's own transaction. Returns true
/// when fluid moved (the caller — a block Part's `use_item_on` — then
/// answers `InteractionResult::Success`).
///
/// The click supplies everything: the player, the hand, the clicked
/// position and the clicked face. Nothing is probed around the position.
pub fn trade_at_clicked_block(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> bool {
    let Some(player) = host.player(click.player) else {
        return false;
    };
    let Some(level) = player.level(host) else {
        return false;
    };
    let side = Direction::ALL
        .into_iter()
        .find(|d| d.normal() == click.hit.face);
    fluid_util::interact_with_fluid_handler(host, player, click.hand, level, click.pos, side)
}

/// Move fluid between two handlers (e.g. the clicked block's tanks and a
/// second handler a consumer names explicitly), inside the caller's
/// transaction. This is the operations half of A1a for non-click moves;
/// it takes both ends from the caller and never searches for an end.
pub fn move_fluids(
    host: &mut dyn ServerHost,
    from: &Capability<dyn ResourceHandler<FluidResource>>,
    to: &Capability<dyn ResourceHandler<FluidResource>>,
    filter: impl Fn(&FluidResource) -> bool,
    max: u32,
    tx: &Transaction,
) -> Result<u32, mod_api::Overanswered> {
    move_resources(host, from, to, filter, max, tx)
}

/// A typed handle to one block's fluid position (see handles.rs for the
/// general handle set). Kept here because its one operation is the A1a
/// lookup above.
pub struct TankHandle {
    /// The position (and face) this handle answers for.
    pub at: BlockSide,
}

impl TankHandle {
    /// The handle for the block at `pos` in `level`, reached through `side`.
    pub fn new(level: LevelRef, pos: [i32; 3], side: Option<Direction>) -> Self {
        TankHandle {
            at: BlockSide { level, pos, side },
        }
    }

    /// This block's fluid storage, if it has any.
    pub fn fluids(
        &self,
        host: &mut dyn ServerHost,
    ) -> Option<Capability<dyn ResourceHandler<FluidResource>>> {
        clicked_storage(host, self.at.level, self.at.pos, self.at.side)
    }
}
