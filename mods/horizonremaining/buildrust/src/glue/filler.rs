//! The filler (`TileFiller`, `GuiFiller`): runs its pattern over the box of the land marks beside
//! it, 25 MJ a block.

use super::ground::{can_change, is_air, is_soft};
use super::markers::{area_beside, array, block_pos, take};
use super::pipe_kit::MODE;
use super::{beams, mj, pipe_filters};
use bc::Stack;
use bc::builders::filler::{Act, Filler, ID as FILLER};
use bc::builders::filler_patterns::{Cell, Pattern};
use bc::builders::marker;
use bc::factory::quarry_area::Area;
use mod_api::*;
use rekkit_hooks::page::{LABEL, Page};
use rekkit_hooks::{Entity, Game, bridge, machine};

const SIZE: [f32; 2] = [175.0, 240.0];
/// Nine pattern slots on top (the up side), then 27 storage slots (`getStartInventorySide`).
const PATTERN: usize = 9;
const SLOTS: usize = 36;
/// What the clients draw: the box's edges and the pattern's icon.
const SHOWN: &str = "shown";
/// Set once the filler has finished; the gates read it.
const DONE: &str = "done";

type Line = ([i32; 3], [i32; 3]);
/// The box's edges and the icon's tile of `blocks.png`, if a pattern is picked.
type Shown = (Vec<Line>, Option<u8>);

pub fn register(r: &mut dyn Registrar) {
    let block = r.block_key(FILLER);
    let entity = r.block_entity_type("filler").blocks(&["filler"]).build();
    if let Err(error) = r.block_entity_part(&entity, FillerBlock) {
        log::error!("{FILLER}: {error:?}");
    }
    mj::receives(r, &entity);
    let own: Vec<_> = (0..SLOTS).map(|slot| slot as _).collect();
    let pattern: Vec<_> = (0..PATTERN).map(|slot| slot as _).collect();
    let storage: Vec<_> = (PATTERN..SLOTS).map(|slot| slot as _).collect();
    r.block_container(
        &block,
        ModContainer {
            facing: None,
            slots: SLOTS as _,
            menu: Some("buildrust:generic_9x4".into()),
            inputs: own.clone(),
            outputs: own,
            faces: std::array::from_fn(|i| {
                if bc::Direction::ALL[i] == bc::Direction::Up {
                    pattern.clone()
                } else {
                    storage.clone()
                }
            }),
        },
    );
}

/// The `blocks.png` tile of each pattern's icon (`FillerFill*.getTextureIndex`).
fn icon(pattern: Pattern) -> u8 {
    match pattern {
        Pattern::FillAll => 67,
        Pattern::Remover => 68,
        Pattern::Flattener => 69,
        Pattern::FillWalls => 70,
        Pattern::FillPyramid => 71,
        Pattern::FillStairs => 72,
    }
}

/// The lines `Box.createLasers` draws along the edges of the box.
fn outline(area: Option<([i32; 3], [i32; 3])>) -> Vec<Line> {
    let Some((min, max)) = area else {
        return Vec::new();
    };
    let area = Area {
        min: block_pos(min),
        max: block_pos(max),
    };
    marker::box_lines(area)
        .into_iter()
        .map(|(a, b)| (array(a), array(b)))
        .filter(|(a, b)| a != b)
        .collect()
}

/// `TileFiller.q_` and `doWork`: each block placed or broken costs 25 MJ; it goes on while the
/// power lasts.
fn work(game: &mut Game, pos: [i32; 3], entity: &mut Entity) {
    let mut filler: Filler = machine::load(&entity.nbt).unwrap_or_default();
    filler.power = mj::load(&entity.nbt);
    // `initialize`: the box comes from a land mark beside the filler, once; none means done.
    if filler.area.is_none() && !filler.done {
        match area_beside(game, pos) {
            Some((area, mark)) => {
                filler.area = Some((array(area.min), array(area.max)));
                take(game, mark);
                game.sync(pos);
            }
            None => filler.done = true,
        }
    }
    let mut own = slots(game, entity);
    let ids: Vec<Option<String>> = own
        .iter()
        .take(PATTERN)
        .map(|item| item.as_ref().map(|item| item.item_id.clone()))
        .collect();
    let grid: [Option<&str>; 9] = std::array::from_fn(|i| ids.get(i).and_then(|id| id.as_deref()));
    filler.set_recipe(&grid);
    // The gate's mode (`actionActivated`): loop starts a finished pattern over; off stops it.
    let mode = entity.nbt.get(&MODE.into()).cloned();
    if mode == Some(Tag::Byte(3))
        && filler.done
        && filler.area.is_some()
        && filler.pattern.is_some()
    {
        filler.done = false;
    }
    let off = mode == Some(Tag::Byte(2));

    // `doWork` runs once per latency, and goes on while the MJ lasts (`doWork` calls itself).
    let now = game.game_time();
    let config = bc::power::config(FILLER);
    let ready = !off
        && config.is_some_and(|config| {
            filler.power.works(&config)
                && bc::power::due(&mut filler.work_at, now, bc::power::latency(FILLER))
        });
    loop {
        if !ready {
            break;
        }
        let slot = material(game, &own);
        let act = {
            let view: &Game = game;
            filler.tick(pos, &|at| cell(view, at), slot.is_some())
        };
        match (act, slot) {
            (Act::Place(at), Some(slot)) => place(game, &mut own, slot, at),
            (Act::Break(at), _) => breaks(game, at),
            _ => break,
        }
    }
    write(game, entity, &own);

    if let Some(config) = config {
        filler.power.fade(&config, now);
    }
    mj::store(&mut entity.nbt, &filler.power);
    machine::store(&mut entity.nbt, &filler);
    flag(&mut entity.nbt, filler.done);
    let shown: Shown = (outline(filler.area), filler.pattern.map(icon));
    show(game, pos, &mut entity.nbt, &shown);
}

/// The stacks of the block entity's slots, as the rules see them.
fn slots(game: &Game, entity: &Entity) -> Vec<Option<Stack>> {
    entity
        .items
        .iter()
        .map(|item| item.as_ref().map(|item| bridge::stack(&game.stack(item))))
        .collect()
}

fn write(game: &Game, entity: &mut Entity, own: &[Option<Stack>]) {
    for (item, slot) in entity.items.iter_mut().zip(own) {
        *item = slot
            .as_ref()
            .filter(|stack| stack.count > 0)
            .and_then(|stack| game.engine(&bridge::engine_stack(stack)));
    }
}

/// `TileFiller.doWork`: the first material slot that holds a block.
fn material(game: &Game, own: &[Option<Stack>]) -> Option<usize> {
    own.iter()
        .enumerate()
        .skip(PATTERN)
        .find(|(_, item)| {
            item.as_ref()
                .is_some_and(|item| game.is_block(&item.item_id))
        })
        .map(|(slot, _)| slot)
}

/// What the filler sees at `at`, as `IFillerPattern` asks.
fn cell(game: &Game, at: [i32; 3]) -> Cell {
    if is_air(&game.native_block(at)) {
        Cell::Empty
    } else if is_soft(game, at) {
        Cell::Soft
    } else if can_change(game, at) {
        Cell::Solid
    } else {
        Cell::Unbreakable
    }
}

/// One item out of the material slot becomes the block at `at`.
fn place(game: &mut Game, own: &mut [Option<Stack>], slot: usize, at: [i32; 3]) {
    let Some(item) = own[slot].as_mut() else {
        return;
    };
    let id = item.item_id.clone();
    item.count -= 1;
    if item.count == 0 {
        own[slot] = None;
    }
    game.set_block(at, &id);
}

/// `BlockUtil.breakBlock`: the drops fall at the block, which becomes air.
fn breaks(game: &mut Game, at: [i32; 3]) {
    for stack in game.block_drops(at) {
        game.pop_resource(at, stack);
    }
    game.set_block(at, "minecraft:air");
}

fn flag(nbt: &mut Compound, done: bool) {
    if done {
        nbt.insert(DONE.into(), Tag::Byte(1));
    } else {
        nbt.remove(&DONE.into());
    }
}

/// Tells the clients what the filler shows; they are sent again only when it changes.
fn show<T: serde::Serialize>(game: &mut Game, pos: [i32; 3], nbt: &mut Compound, what: &T) {
    let Ok(text) = ::serde_json::to_string(what) else {
        return;
    };
    let text = Tag::String(text.as_str().into());
    if nbt.get(&SHOWN.into()) != Some(&text) {
        nbt.insert(SHOWN.into(), text);
        game.sync(pos);
    }
}

fn shown<T: serde::de::DeserializeOwned>(nbt: &Compound) -> Option<T> {
    match nbt.get(&SHOWN.into()) {
        Some(Tag::String(text)) => ::serde_json::from_str(&text.to_string_lossy()).ok(),
        _ => None,
    }
}

#[derive(Clone, Copy)]
struct FillerBlock;

#[mod_api::horizon_part]
impl BlockPart for FillerBlock {}

#[mod_api::horizon_part]
impl BlockEntityPart for FillerBlock {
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
        work(&mut game, event.pos, &mut entity);
        if *entity != *event.entity {
            *event.entity = (*entity).clone();
        }
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let mut sent = Compound::default();
        for key in [SHOWN, DONE] {
            if let Some(tag) = event.entity.nbt.get(&key.into()) {
                sent.insert(key.into(), tag.clone());
            }
        }
        Some(sent)
    }

    fn block_entity_submit(&self, _: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let (lines, _) = shown::<Shown>(&event.entity.nbt).unwrap_or_default();
        for (a, b) in lines {
            beams::line(event.draw, beams::STRIPES, event.pos, a, b);
        }
    }

    fn screen(&self, _: &dyn Host, _: &mut ScreenEvent<'_>) -> Option<Screen> {
        let place = |slot: usize| {
            let position = if slot < PATTERN {
                [
                    31.0 + (slot % 3) as f32 * 18.0,
                    16.0 + (slot / 3) as f32 * 18.0,
                ]
            } else {
                let at = slot - PATTERN;
                [8.0 + (at % 9) as f32 * 18.0, 85.0 + (at / 9) as f32 * 18.0]
            };
            Some(ScreenSlot { position, no_item_icon: None })
        };
        Some(Screen {
            width: SIZE[0],
            height: SIZE[1],
            slots: (0..SLOTS).map(place).collect(),
            inventory_x: 8.0,
            inventory_y: 153.0,
            own_labels: true,
            ..Screen::default()
        })
    }

    fn screen_draw_v2(&self, host: &dyn ClientHost, event: &mut ScreenDrawV2Event<'_>) {
        let nbt = pipe_filters::behind(host, event.pos).unwrap_or_default();
        let mut page = Page::new(event.draw, event.origin, "buildrust:gui/filler", SIZE);
        page.title("Filler", SIZE[0], 6.0);
        page.text("Inventory", [8.0, SIZE[1] - 97.0], LABEL);
        if let Some((_, Some(tile))) = shown::<Shown>(&nbt) {
            let texture = format!("buildrust:block/blocks_{tile:03}");
            page.sprite(&texture, [0.0, 0.0, 16.0, 16.0], [125.0, 34.0], None);
        }
    }
}
