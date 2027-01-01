//! The hopper (`TileHopper`, `RenderHopper`).

use super::is_pipe;
use super::pipes::next;
use bc::Direction;
use bc::factory::hopper::{SLOTS, pick};
use mod_api::*;
use rekkit_hooks::model_box::Quad;
use rekkit_hooks::page::Page;
use rekkit_hooks::{Entity, Game, bridge, game};

const HOPPER: &str = "buildrust:hopper";
const SIZE: [f32; 2] = [176.0, 153.0];

pub fn register(r: &mut dyn Registrar) {
    let hopper = r.block_key(HOPPER);
    let entity = r.block_entity_type("hopper").blocks(&["hopper"]).build();
    if let Err(error) = r.block_entity_part(&entity, HopperBlock) {
        log::error!("{HOPPER}: {error:?}");
    }
    let own: Vec<_> = (0..SLOTS as _).collect();
    r.block_container(
        &hopper,
        ModContainer {
            facing: None,
            slots: 9,
            menu: Some("buildrust:generic_9x1".into()),
            inputs: own.clone(),
            outputs: own.clone(),
            faces: std::array::from_fn(|_| own.clone()),
        },
    );
}

/// `ModelFrustum`: the funnel between the bin and the spout, 8 texels wide at its foot and 16 at
/// its top, on the 64x32 `hopper_middle` texture.
fn funnel() -> [Quad; 4] {
    // The original widens it by a sixteenth of a texel.
    let edge = 0.0625;
    let foot = |x: bool, z: bool| {
        let at = |far: bool| if far { 12.0 + edge } else { 4.0 - edge };
        [at(x), 3.0 - edge, at(z)].map(|c| c / 16.0)
    };
    let top = |x: bool, z: bool| {
        let at = |far: bool| if far { 16.0 + edge } else { -edge };
        [at(x), 10.0 + edge, at(z)].map(|c| c / 16.0)
    };
    let side = |a: (bool, bool), b: (bool, bool), left: f32| {
        let corners = [foot(b.0, b.1), top(b.0, b.1), top(a.0, a.1), foot(a.0, a.1)];
        (corners, [left / 4.0, 8.0, left / 4.0 + 4.0, 11.5])
    };
    // Its texture offset is 32; what runs past the edge of the texture starts over.
    [
        side((true, true), (true, false), 0.0),
        side((false, false), (false, true), 32.0),
        side((true, false), (false, false), 48.0),
        side((false, true), (true, true), 16.0),
    ]
}

struct HopperBlock;

#[mod_api::horizon_part]
impl BlockPart for HopperBlock {
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let held = event.click.stack?;
        let game = Game::new(host)?;
        is_pipe(&game.item_id(held.item())).then_some(InteractionResult::Pass)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for HopperBlock {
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
        let mut entity = Entity::new(event.entity.id().to_string(), (*event.entity).clone());
        if pour(&mut game, event.pos, &mut entity) {
            *event.entity = (*entity).clone();
        }
    }

    fn block_entity_submit(&self, _: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        for (corners, uv) in funnel() {
            let sprite = "buildrust:block/hopper_middle";
            event.draw.quad(sprite, corners, uv, 0x00FF_FFFF);
        }
    }

    fn screen(&self, _: &dyn Host, _: &mut ScreenEvent<'_>) -> Option<Screen> {
        let places = [[62.0, 18.0], [80.0, 18.0], [98.0, 18.0], [80.0, 36.0]];
        let mut slots: Vec<_> = places.into_iter().map(|position| Some(ScreenSlot { position, no_item_icon: None })).collect();
        slots.resize(9, None);
        Some(Screen {
            width: SIZE[0],
            height: SIZE[1],
            slots,
            inventory_x: 8.0,
            inventory_y: 71.0,
            own_labels: true,
            ..Screen::default()
        })
    }

    fn screen_draw_v2(&self, _: &dyn ClientHost, event: &mut ScreenDrawV2Event<'_>) {
        Page::new(event.draw, event.origin, "buildrust:gui/hopper_gui", SIZE);
    }
}

/// One item down; true if one went.
fn pour(game: &mut Game, pos: [i32; 3], entity: &mut Entity) -> bool {
    let (below, face) = (next(pos, Direction::Down), game::face(Direction::Up));
    let stacks: Vec<_> = entity
        .items
        .iter()
        .take(SLOTS)
        .map(|item| Some(bridge::stack(&game.stack(item.as_ref()?))))
        .collect();
    let now = u64::try_from(game.game_time()).unwrap_or(0);
    let picked = {
        let game = std::cell::RefCell::new(&mut *game);
        pick(&stacks, now, |one| {
            let one = bridge::engine_stack(one);
            game.borrow_mut().native_fits(below, face, &one)
        })
    };
    let Some(slot) = picked else {
        return false;
    };
    let Some(mut stack) = stacks[slot].clone() else {
        return false;
    };
    let mut rest = stack.clone();
    stack.count = 1;
    let one = bridge::engine_stack(&stack);
    if game.native_insert_item(below, face, one).is_some() {
        return false;
    }
    rest.count -= 1;
    entity.items[slot] = (rest.count > 0)
        .then(|| game.engine(&bridge::engine_stack(&rest)))
        .flatten();
    true
}
