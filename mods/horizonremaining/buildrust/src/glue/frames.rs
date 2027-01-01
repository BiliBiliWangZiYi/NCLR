//! The quarry's frame (`BlockFrame`): it joins as a pipe does, and decays once its quarry is gone.

use super::label;
use super::pipes::next;
use bc::factory::frame;
use mod_api::*;
use rekkit_hooks::{Game, game};

pub const FRAME: &str = "buildrust:frame";

pub fn register(r: &mut dyn Registrar) {
    let frame = r.block_key(FRAME);
    r.block_part(frame, FrameBlock);
}

/// `Utils.checkLegacyPipesConnections`: frames join frames.
pub fn place(game: &mut Game, pos: [i32; 3]) {
    game.set_block(pos, FRAME);
    for side in bc::Direction::ALL {
        if game.native_block(next(pos, side)) == FRAME {
            game.native_set_block_property(pos, label(side), "true");
        }
    }
}

struct FrameBlock;

#[mod_api::horizon_part]
impl BlockPart for FrameBlock {
    fn update_shape(
        &self,
        level: &mut dyn LevelTicksHost,
        event: &mut UpdateShapeEvent,
    ) -> Option<BlockState> {
        let other = level.state_block(event.neighbour)?;
        let toward = |side: &bc::Direction| game::face(*side) == event.direction;
        let side = label(bc::Direction::ALL.into_iter().find(toward)?);
        let joined = if other == FRAME { "true" } else { "false" };
        level.state_with_property(event.state, side, joined)
    }

    fn random_tick(&self, level: &mut dyn LevelWriteHost, event: &mut RandomTickEvent) -> Flow {
        let decaying = level.state_property(event.state, "decaying") == Some("true");
        if !decaying {
            return Flow::Continue;
        }
        let Some(mut random) = level.random() else {
            return Flow::Continue;
        };
        let roll = random.next_int_bound(frame::ROLLS as i32).unwrap_or(0);
        level.set_random(random);
        if frame::decays(frame::DECAYING, roll as u32) {
            let at = [event.pos.x, event.pos.y, event.pos.z];
            level.remove_block(at, false);
        }
        Flow::Cancel
    }
}
