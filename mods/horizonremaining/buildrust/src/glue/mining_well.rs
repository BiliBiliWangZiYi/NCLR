//! The mining well (`TileMiningWell`).

use super::after::{self, Left};
use super::ground::{can_change, hand_over, is_air};
use super::kept::Kept;
use super::markers::{array, block_pos};
use super::mj;
use bc::BlockPos;
use bc::factory::mining_well::{Action, Around, Cell, MiningWell};
use mod_api::*;
use rekkit_hooks::Game;

const WELL: &str = "buildrust:mining_well";
const PIPE: &str = "buildrust:mining_pipe";

/// Whether it still digs is not saved, as in the original.
static WELLS: Kept<MiningWell> = Kept::new();

pub fn register(r: &mut dyn Registrar) {
    let entity = r.block_entity_type("mining_well").blocks(&["mining_well"]);
    let entity = entity.build();
    if let Err(error) = r.block_entity_part(&entity, WellBlock) {
        log::error!("{WELL}: {error:?}");
    }
    mj::receives(r, &entity);
}

/// `BlockMiningWell`: the pipes go with the well.
pub fn gone(game: &mut Game, pos: [i32; 3]) {
    let [x, mut y, z] = pos;
    y -= 1;
    while game.native_block([x, y, z]) == PIPE {
        game.set_block([x, y, z], "minecraft:air");
        y -= 1;
    }
}

struct World<'a, 'g>(&'a Game<'g>);

impl Around for World<'_, '_> {
    fn now(&self) -> i64 {
        self.0.game_time()
    }

    fn cell_at(&self, pos: BlockPos) -> Cell {
        if pos.1 < self.0.native_world_height().0 {
            return Cell::Floor;
        }
        let block = self.0.native_block(array(pos));
        if block == PIPE {
            Cell::Pipe
        } else if is_air(&block) || block == "minecraft:water" {
            Cell::Soft
        } else if can_change(self.0, array(pos)) {
            Cell::Changeable
        } else {
            Cell::Unchangeable
        }
    }
}

struct WellBlock;

#[mod_api::horizon_part]
impl BlockPart for WellBlock {}

#[mod_api::horizon_part]
impl BlockEntityPart for WellBlock {
    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity(&self, _: LevelSide, _: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::default())
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let Some(mut game) = Game::new(host) else {
            return;
        };
        let (pos, now, level) = (event.pos, game.game_time(), game.level);
        after::here(level, pos, WELL, Left::Pipes);
        let well = WELLS.take(level, pos, now);
        let mut well = well.unwrap_or_else(|| MiningWell::new(block_pos(pos)));
        well.power = mj::load(&event.entity.nbt);
        if let Action::Dig { at, drops } = well.tick(&World(&game)) {
            let at = array(at);
            let stacks = if drops {
                game.block_drops(at)
            } else {
                Vec::new()
            };
            game.set_block(at, PIPE);
            for stack in stacks {
                hand_over(&mut game, pos, stack);
            }
        }
        mj::store(&mut event.entity.nbt, &well.power);
        WELLS.put(level, pos, now, well);
    }
}
