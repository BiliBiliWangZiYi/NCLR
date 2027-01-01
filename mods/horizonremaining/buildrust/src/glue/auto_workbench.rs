//! The autocrafting table (`TileAutoWorkbench`, `GuiAutoCrafting`): a 3x3 recipe grid that keeps no
//! materials. Its grid's items are the template; the ingredients come from the neighbouring
//! inventories.

use super::is_pipe;
use super::pipe_filters;
use super::pipes::next;
use bc::Direction;
use bc::Stack as Item;
use bc::factory::auto_workbench::{From as Source, GRID, plan};
use mod_api::*;
use rekkit_hooks::page::{LABEL, Page};
use rekkit_hooks::{Entity, Game, Stack, bridge, game};

const BENCH: &str = "buildrust:auto_workbench";
const SIZE: [f32; 2] = [176.0, 166.0];
/// The product is the tenth slot: the crafted-ahead output that pipes pull from.
const OUTPUT: usize = GRID;
/// What the game's own menu for it holds; those after the output are never shown or reached.
const SLOTS: usize = 18;
/// What the clients show: the product the grid makes, while its output is empty.
const SHOWN: &str = "shown";
/// The probe order of `getNearbyItem`.
const PROBE: [Direction; 6] = [
    Direction::West,
    Direction::East,
    Direction::Down,
    Direction::Up,
    Direction::North,
    Direction::South,
];

/// The product's item, count and extra data.
type Made = (String, u32, Option<String>);

pub fn register(r: &mut dyn Registrar) {
    let block = r.block_key(BENCH);
    let entity = r
        .block_entity_type("auto_workbench")
        .blocks(&["auto_workbench"]);
    let entity = entity.build();
    if let Err(error) = r.block_entity_part(&entity, Bench) {
        log::error!("{BENCH}: {error:?}");
    }
    let grid: Vec<_> = (0..GRID).map(|slot| slot as _).collect();
    let output: Vec<_> = vec![OUTPUT as _];
    r.block_container(
        &block,
        ModContainer {
            facing: None,
            slots: SLOTS,
            menu: Some("buildrust:generic_9x2".into()),
            inputs: grid,
            outputs: output.clone(),
            faces: std::array::from_fn(|_| output.clone()),
        },
    );
}

/// The stacks of the block entity's slots, as the rules see them.
fn slots(game: &Game, entity: &Entity) -> Vec<Option<Item>> {
    entity
        .items
        .iter()
        .map(|item| item.as_ref().map(|item| bridge::stack(&game.stack(item))))
        .collect()
}

fn write(game: &Game, entity: &mut Entity, own: &[Option<Item>]) {
    for (item, slot) in entity.items.iter_mut().zip(own) {
        *item = slot
            .as_ref()
            .filter(|stack| stack.count > 0)
            .and_then(|stack| game.engine(&bridge::engine_stack(stack)));
    }
}

/// `TileAutoWorkbench.getNearbyItem`: what the inventory on `side` holds; a pipe or another table
/// holds nothing for it.
fn neighbour(game: &mut Game, pos: [i32; 3], side: Direction) -> Vec<Option<Item>> {
    let at = next(pos, side);
    let block = game.native_block(at);
    if block == BENCH || is_pipe(&block) {
        return Vec::new();
    }
    let slots = game
        .native_container_slots(at, game::face(side.opposite()))
        .unwrap_or_default();
    slots
        .into_iter()
        .map(|view| view.stack.map(|stack| bridge::stack(&stack)))
        .collect()
}

/// `extractItem(false, ...)`, ahead of a pull: when the output is empty, the grid's recipe is made
/// from the grid and the neighbours and put in the output, for the pipes to take.
fn craft_ahead(game: &mut Game, pos: [i32; 3], own: &mut [Option<Item>]) {
    let grid: Vec<Option<Item>> = own[..GRID].to_vec();
    let views: Vec<Vec<Option<Item>>> = PROBE
        .iter()
        .map(|&side| neighbour(game, pos, side))
        .collect();
    let inventories: Vec<&[Option<Item>]> = views.iter().map(Vec::as_slice).collect();
    let Some(takes) = plan(&grid, &inventories, true, |_| false) else {
        return;
    };
    let mut cells: Vec<Option<Stack>> = (0..GRID).map(|_| None).collect();
    for take in &takes {
        let source = match take.from {
            Source::Grid => grid[take.grid_slot].as_ref(),
            Source::Neighbour { inventory, slot } => views[inventory][slot].as_ref(),
        };
        if let Some(source) = source {
            let mut one = source.clone();
            one.count = 1;
            cells[take.grid_slot] = Some(bridge::engine_stack(&one));
        }
    }
    let Some((made, kept)) = game.craft(&cells) else {
        return;
    };
    for take in takes {
        let left = kept
            .get(take.grid_slot)
            .cloned()
            .flatten()
            .map(|stack| bridge::stack(&stack));
        match take.from {
            Source::Grid => {
                take_one(&mut own[take.grid_slot]);
                if let Some(left) = left
                    && own[take.grid_slot].is_none()
                {
                    own[take.grid_slot] = Some(left);
                }
            }
            Source::Neighbour { inventory, slot } => {
                let side = PROBE[inventory];
                let at = next(pos, side);
                game.native_extract_item(at, game::face(side.opposite()), slot, 1);
                if let Some(left) = left {
                    let engine = game.engine(&bridge::engine_stack(&left));
                    game.set_item_slot(at, slot as u32, engine);
                }
            }
        }
    }
    own[OUTPUT] = Some(bridge::stack(&made));
}

/// One item less; an empty slot is cleared.
fn take_one(slot: &mut Option<Item>) {
    if let Some(stack) = slot.as_mut() {
        stack.count = stack.count.saturating_sub(1);
    }
    if slot.as_ref().is_some_and(|stack| stack.count == 0) {
        *slot = None;
    }
}

/// What the grid makes from its own items, for the screen.
fn preview(game: &mut Game, pos: [i32; 3], nbt: &mut Compound, grid: &[Option<Item>]) {
    let cells: Vec<Option<Stack>> = grid
        .iter()
        .map(|cell| {
            cell.as_ref().map(|cell| {
                let mut one = cell.clone();
                one.count = 1;
                bridge::engine_stack(&one)
            })
        })
        .collect();
    let made: Option<Made> = game
        .craft(&cells)
        .map(|(made, _)| (made.item.clone(), made.count, made.extra.clone()));
    show(game, pos, nbt, &made);
}

fn work(game: &mut Game, pos: [i32; 3], entity: &mut Entity) {
    let mut own = slots(game, entity);
    if own[OUTPUT].is_none() {
        craft_ahead(game, pos, &mut own);
    }
    preview(game, pos, &mut entity.nbt, &own[..GRID]);
    write(game, entity, &own);
}

/// Tells the clients what the screen shows; they are sent again only when it changes.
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
struct Bench;

#[mod_api::horizon_part]
impl BlockPart for Bench {}

#[mod_api::horizon_part]
impl BlockEntityPart for Bench {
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
        if let Some(shown) = event.entity.nbt.get(&SHOWN.into()) {
            sent.insert(SHOWN.into(), shown.clone());
        }
        Some(sent)
    }

    fn screen(&self, _: &dyn Host, _: &mut ScreenEvent<'_>) -> Option<Screen> {
        let mut slots: Vec<_> = (0..GRID)
            .map(|slot| {
                Some(ScreenSlot {
                    position: [
                        30.0 + (slot % 3) as f32 * 18.0,
                        17.0 + (slot / 3) as f32 * 18.0,
                    ],
                    no_item_icon: None,
                })
            })
            .collect();
        slots.push(Some(ScreenSlot { position: [124.0, 35.0], no_item_icon: None }));
        slots.resize(SLOTS, None);
        Some(Screen {
            width: SIZE[0],
            height: SIZE[1],
            slots,
            inventory_x: 8.0,
            inventory_y: 84.0,
            own_labels: true,
            ..Screen::default()
        })
    }

    fn screen_draw_v2(&self, host: &dyn ClientHost, event: &mut ScreenDrawV2Event<'_>) {
        let nbt = pipe_filters::behind(host, event.pos).unwrap_or_default();
        let mut page = Page::new(
            event.draw,
            event.origin,
            "minecraft:textures/gui/container/crafting_table.png",
            SIZE,
        );
        page.title("Autocrafting Table", SIZE[0], 6.0);
        page.text("Inventory", [8.0, 72.0], LABEL);
        if let Some(Some((item, count, extra))) = shown::<Option<Made>>(&nbt) {
            let made = Stack {
                item,
                count,
                damage: 0,
                extra,
            };
            pipe_filters::icon(host, event.draw, event.origin, &made, [124.0, 35.0]);
        }
    }
}
