//! The quarry (`TileQuarry`, `EntityMechanicalArm`).

use super::after::{self, Left};
use super::ground::{can_change, hand_over, is_soft};
use super::kept::Kept;
use super::markers::{self, array, block_pos, reach};
use super::{beams, facing, frames, is_wrench, mj};
use bc::BlockPos;
use bc::builders::marker;
use bc::factory::quarry::{Action, Around, Quarry, Stage};
use bc::factory::quarry_area::Area;
use mod_api::*;
use rekkit_hooks::{Game, machine};
use std::sync::OnceLock;

const QUARRY: &str = "buildrust:quarry";
/// Forge's `maximumChunksPerTicket`.
const CHUNKS: i32 = 25;
const DRILL: &str = "buildrust:block/blocks_033";
const DRILL_HEAD: &str = "buildrust:block/blocks_042";
const WHITE: u32 = 0x00FF_FFFF;

static QUARRIES: Kept<Quarry> = Kept::new();
static TICKETS: OnceLock<TicketController> = OnceLock::new();

pub fn register(r: &mut dyn Registrar) {
    let _ = TICKETS.set(r.register_ticket_controller("quarry", false));
    let entity = r.block_entity_type("quarry").blocks(&["quarry"]).build();
    if let Err(error) = r.block_entity_part(&entity, QuarryBlock) {
        log::error!("{QUARRY}: {error:?}");
    }
    mj::receives(r, &entity);
}

struct World<'a, 'g>(&'a Game<'g>);

impl Around for World<'_, '_> {
    fn now(&self) -> i64 {
        self.0.game_time()
    }

    fn bottom(&self) -> i32 {
        self.0.native_world_height().0
    }

    fn can_change(&self, at: BlockPos) -> bool {
        can_change(self.0, array(at))
    }

    fn is_soft(&self, at: BlockPos) -> bool {
        is_soft(self.0, array(at))
    }

    fn is_frame(&self, at: BlockPos) -> bool {
        self.0.native_block(array(at)) == frames::FRAME
    }

    fn chunk_depth(&self) -> Option<i32> {
        TICKETS.get().map(|_| CHUNKS)
    }
}

/// The chunks of the quarry and its box (`forceChunkLoading`).
fn chunks(pos: [i32; 3], area: Area) -> Vec<[i32; 2]> {
    let (low, high) = (array(area.min), array(area.max));
    let mut all = vec![[pos[0] >> 4, pos[2] >> 4]];
    for x in low[0] >> 4..=high[0] >> 4 {
        all.extend((low[2] >> 4..=high[2] >> 4).map(|z| [x, z]));
    }
    all.sort_unstable();
    all.dedup();
    all
}

fn hold(game: &mut Game, pos: [i32; 3], area: Area, held: bool) {
    let Some(&tickets) = TICKETS.get() else {
        return;
    };
    let owner = TicketOwner::Block(pos);
    for chunk in chunks(pos, area) {
        let chunk = ChunkRef::new(game.level, chunk);
        chunk.set_mod_forced(game.host, tickets, owner, held, false);
    }
}

/// `BlockQuarry.markFrameForDecay`, and `ForgeChunkManager.releaseTicket`.
pub fn gone(game: &mut Game, pos: [i32; 3], area: Area) {
    for at in area.frame(pos[1]) {
        if game.native_block(array(at)) == frames::FRAME {
            game.native_set_block_property(array(at), "decaying", "true");
        }
    }
    hold(game, pos, area, false);
}

fn start(game: &mut Game, pos: [i32; 3]) -> Quarry {
    let mut quarry = Quarry::new(block_pos(pos), facing(game, pos));
    let beside = markers::area_beside(game, pos);
    let marks = beside.map(|(area, _)| (area.min, area.max));
    quarry.start(&World(game), marks);
    if let Some((area, _)) = beside
        && Area::from_marks(area.min, area.max, CHUNKS).is_none()
    {
        let (x, _, z) = area.size();
        game.native_chat(&format!(
            "Quarry size is outside of chunkloading bounds or too small {x} {z} ({CHUNKS})"
        ));
    }
    if let Some((_, mark)) = beside
        && marks.is_some_and(|(a, b)| Area::from_marks(a, b, CHUNKS).is_some())
    {
        markers::take(game, mark);
    }
    hold(game, pos, quarry.area, true);
    let ([x, y, z], chunks) = (pos, chunks(pos, quarry.area).len());
    game.native_chat(&format!(
        "[BUILDCRAFT] The quarry at {x} {y} {z} will keep {chunks} chunks loaded"
    ));
    quarry
}

fn tick(game: &mut Game, pos: [i32; 3], nbt: &mut Compound) {
    let (now, level) = (game.game_time(), game.level);
    let kept = QUARRIES.take(level, pos, now);
    let fresh = kept.is_none();
    let mut quarry = match kept.or_else(|| machine::load(nbt)) {
        Some(quarry) => quarry,
        None => start(game, pos),
    };
    after::here(level, pos, QUARRY, Left::Quarry(quarry.area));
    let loaded = |[x, z]: [i32; 2]| game.is_loaded([x << 4, pos[1], z << 4]);
    if !chunks(pos, quarry.area).into_iter().all(loaded) {
        machine::store(nbt, &quarry);
        QUARRIES.put(level, pos, now, quarry);
        return;
    }
    quarry.power = mj::load(nbt);
    let stage = quarry.stage;
    let action = quarry.tick(&World(game));
    match action {
        Action::Clear(at) => {
            game.set_block(array(at), "minecraft:air");
        }
        Action::Place(at) => frames::place(game, array(at)),
        Action::Dig(at) => dig(game, pos, array(at)),
        Action::Nothing | Action::MoveHead(_) => {}
    }
    let reached = matches!(action, Action::MoveHead(_)) && !quarry.in_process;
    if reached || matches!(action, Action::Dig(_)) {
        sweep(game, pos, quarry.head);
    }
    mj::framing(
        nbt,
        matches!(quarry.stage, Stage::Clearing | Stage::Framing),
    );
    mj::store(nbt, &quarry.power);
    machine::store(nbt, &quarry);
    let moved = matches!(action, Action::MoveHead(_) | Action::Dig(_));
    if fresh || moved || quarry.stage != stage {
        game.sync(pos);
    }
    QUARRIES.put(level, pos, now, quarry);
}

/// `positionReached`: the block below the head, with its sound and shards.
fn dig(game: &mut Game, pos: [i32; 3], at: [i32; 3]) {
    let stacks = game.block_drops(at);
    let level = game.level;
    if let Err(error) = level.destroy_block(game.host, at, false, None, false) {
        log::error!("the quarry at {pos:?} did not dig {at:?}: {error:?}");
        return;
    }
    for stack in stacks {
        hand_over(game, pos, stack);
    }
}

/// `positionReached`: the items lying round the head.
fn sweep(game: &mut Game, pos: [i32; 3], head: [f64; 3]) {
    let (low, high) = (head.map(|c| c - 2.0), head.map(|c| c + 3.0));
    let found = game.level.entities_in(game.host, low, high);
    for entity in found.unwrap_or_default() {
        let Some(item) = game.host.item_entity(entity) else {
            continue;
        };
        if let Some(lying) = item.stack(game.host) {
            let stack = game.stack(&lying);
            if entity.discard(game.host) {
                hand_over(game, pos, stack);
            }
        }
    }
}

struct QuarryBlock;

#[mod_api::horizon_part]
impl BlockPart for QuarryBlock {
    /// It starts here so the player who placed it hears of it (`placedBy`).
    fn set_placed_by(&self, host: &mut dyn ServerHost, event: &mut SetPlacedByEvent<'_>) {
        let Some(player) = event.placer.and_then(|placer| placer.uuid(host)) else {
            return;
        };
        let mut game = Game::at(host, event.level).with_player(player, None);
        QUARRIES.forget(event.level, event.pos);
        let quarry = start(&mut game, event.pos);
        game.native_with_mod_block_entity(event.pos, |entity| {
            machine::store(&mut entity.nbt, &quarry);
        });
    }

    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let (held, pos) = (event.click.stack?, event.click.pos);
        let mut game = Game::new(host)?.with_player(event.click.player, Some(held));
        if game.is_sneaking() || !is_wrench(&game.item_id(held.item())) {
            return None;
        }
        game.native_with_mod_block_entity(pos, |entity| {
            if let Some(mut quarry) = machine::load::<Quarry>(&entity.nbt) {
                quarry.rebuild();
                machine::store(&mut entity.nbt, &quarry);
            }
        });
        QUARRIES.forget(game.level, pos);
        Some(InteractionResult::Success)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for QuarryBlock {
    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity(&self, _: LevelSide, _: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::default())
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        if let Some(mut game) = Game::new(host) {
            let mut nbt = event.entity.nbt.clone();
            tick(&mut game, event.pos, &mut nbt);
            if nbt != event.entity.nbt {
                event.entity.nbt = nbt;
            }
        }
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let mut sent = Compound::default();
        if let Some(state) = event.entity.nbt.get(&"state".into()) {
            sent.insert("state".into(), state.clone());
        }
        Some(sent)
    }

    fn block_entity_render_bounding_box(
        &self,
        _: &dyn ClientHost,
        event: &mut BlockEntityRenderBoundingBoxEvent<'_>,
    ) {
        if let Some(quarry) = machine::load::<Quarry>(&event.entity.nbt) {
            let [x, y, z] = array(quarry.area.min);
            let low = [x, y.min(quarry.head[1] as i32 - 1), z];
            reach(event.bounds, event.pos, low, array(quarry.area.max));
        }
    }

    fn block_entity_submit(&self, _: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let Some(quarry) = machine::load::<Quarry>(&event.entity.nbt) else {
            return;
        };
        if !quarry.alive() {
            return;
        }
        if matches!(quarry.stage, Stage::Clearing | Stage::Framing) {
            for (a, b) in marker::box_lines(quarry.area) {
                beams::line(event.draw, beams::STRIPES, event.pos, array(a), array(b));
            }
            return;
        }
        // `EntityMechanicalArm.updatePosition`, from the quarry's corner.
        let from = event.pos.map(|c| c as f32);
        let [x, _, z] = array(quarry.area.min).map(|c| c as f32);
        let (wide, high, deep) = quarry.area.size();
        let root = [x + 0.75 - from[0], high as f32 - 0.75, z + 0.75 - from[2]];
        let [hx, hy, hz]: [f32; 3] =
            std::array::from_fn(|i| (quarry.head[i] - f64::from(event.pos[i])) as f32);
        let (long, across) = (wide as f32 - 1.5, deep as f32 - 1.5);
        let parts = [
            (DRILL, [root[0], root[1], hz + 0.25], [long, 0.5, 0.5]),
            (
                DRILL,
                [hx + 0.25, hy + 1.0, hz + 0.25],
                [0.5, root[1] - hy - 1.0, 0.5],
            ),
            (DRILL, [hx + 0.25, root[1], root[2]], [0.5, 0.5, across]),
            (DRILL_HEAD, [hx + 0.4, hy, hz + 0.4], [0.2, 1.0, 0.2]),
        ];
        for (sprite, at, size) in parts {
            beams::solid(event.draw, sprite, at, size, WHITE);
        }
    }
}
