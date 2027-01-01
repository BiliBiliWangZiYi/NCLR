//! The assembly table and the assembly workbench (`TileAssemblyTable`,
//! `TileAssemblyAdvancedWorkbench`), which lasers feed.

use super::ground::{to_inventory, to_neighbours, to_pipe};
use super::kept::Kept;
use super::{is_pipe, pipe_filters, pipe_kit};
use bc::silicon::assembly::{self, Assembly, Output, Product, Workbench};
use bc::transport::facade::{Look, is_facade};
use bc::{Direction, Inventory};
use mod_api::*;
use rekkit_hooks::page::{LABEL, Page};
use rekkit_hooks::{Entity, Game, Stack, bridge, machine};

const ASSEMBLY: &str = "buildrust:assembly_table";
const WORKBENCH: &str = "buildrust:advanced_crafting_table";
/// Set while the table wants a laser (`hasCurrentWork`).
const WORK: &str = "work";
/// The MJ lasers put in since its last tick.
const LASERED: &str = "lasered";
/// What the clients show: the assembly table's outputs, or the workbench's.
const SHOWN: &str = "shown";
/// The outputs on the assembly table's screen, in two columns of four.
const OUTPUTS: usize = 8;
const GRID: usize = 9;
const STORAGE: usize = 27;
/// The part of a facade's custom data that says what it looks like.
const FACADE: &str = "block";

/// An output on the screen: what, and whether it is planned (1) or being made (2).
type Offer = (Product, u8);

/// The workbench's grid and what it makes, so that the recipe is looked up once.
static MADE: Kept<(Vec<Option<bc::Stack>>, Option<Stack>)> = Kept::new();

pub fn register(r: &mut dyn Registrar) {
    for (name, slots, menu) in [
        ("assembly_table", assembly::SLOTS, "buildrust:generic_9x2"),
        ("advanced_crafting_table", STORAGE, "buildrust:generic_9x3"),
    ] {
        let part = Table {
            workbench: slots == STORAGE,
        };
        let block = r.block_key(&format!("buildrust:{name}"));
        let entity = r.block_entity_type(name).blocks(&[name]).build();
        if let Err(error) = r.block_entity_part(&entity, part) {
            log::error!("buildrust:{name}: {error:?}");
        }
        let own: Vec<_> = (0..slots as _).collect();
        r.block_container(
            &block,
            ModContainer {
            facing: None,
                slots: if part.workbench { 27 } else { 18 },
                menu: Some(menu.into()),
                inputs: own.clone(),
                outputs: own.clone(),
                faces: std::array::from_fn(|_| own.clone()),
            },
        );
    }
}

/// Whether the block at `pos` is a table that wants a laser (`ILaserTarget`).
pub fn has_work(game: &Game, pos: [i32; 3]) -> bool {
    if !matches!(game.native_block(pos).as_str(), ASSEMBLY | WORKBENCH) {
        return false;
    }
    let entity = game.host.block_entity(game.level, pos);
    let nbt = entity.and_then(|entity| entity.data(&*game.host));
    nbt.is_some_and(|nbt| nbt.contains_key(&WORK.into()))
}

/// `receiveLaserEnergy`.
pub fn receive(game: &mut Game, pos: [i32; 3], mj: f32) {
    game.native_with_mod_block_entity(pos, |entity| {
        let sum = lasered(&entity.nbt) + mj;
        entity.nbt.insert(LASERED.into(), Tag::Float(sum.to_bits()));
    });
}

fn lasered(nbt: &Compound) -> f32 {
    match nbt.get(&LASERED.into()) {
        Some(Tag::Float(bits)) => f32::from_bits(*bits),
        _ => 0.0,
    }
}

fn set_work(nbt: &mut Compound, work: bool) {
    if work {
        nbt.insert(WORK.into(), Tag::Byte(1));
    } else {
        nbt.remove(&WORK.into());
    }
}

/// The first `count` slots, as the rules see them.
fn slots(game: &Game, entity: &Entity, count: usize) -> Inventory {
    let mut own = Inventory::new(count);
    for (slot, item) in own.slots.iter_mut().zip(&entity.items) {
        *slot = item.as_ref().map(|item| bridge::stack(&game.stack(item)));
    }
    own
}

fn write(game: &Game, entity: &mut Entity, own: &Inventory) {
    for (item, slot) in entity.items.iter_mut().zip(&own.slots) {
        let stack = slot.as_ref().filter(|stack| stack.count > 0);
        *item = stack.and_then(|stack| game.engine(&bridge::engine_stack(stack)));
    }
}

fn take(own: &mut Inventory, slot: usize, count: u32) {
    if let Some(stack) = own.slots.get_mut(slot).and_then(Option::as_mut) {
        stack.count = stack.count.saturating_sub(count);
    }
    if own.slots[slot].as_ref().is_some_and(|s| s.count == 0) {
        own.slots[slot] = None;
    }
}

/// The blocks in the slots that a facade can be made of.
fn facades(game: &Game, own: &Inventory) -> Vec<String> {
    let mut found = Vec::new();
    for stack in own.slots.iter().flatten() {
        let id = stack.item_id.to_string();
        if found.contains(&id) || !game.is_block(&id) {
            continue;
        }
        let mut name = Compound::default();
        name.insert("Name".into(), Tag::String(id.as_str().into()));
        let Some(state) = game.host.block_state_from_nbt(&name) else {
            continue;
        };
        let states = game.host.block_states();
        let look = Look {
            id: &id,
            full_cube: states.is_solid_render(state) == Some(true),
            tile_entity: states.has_block_entity(state) == Some(true),
            has_item: true,
        };
        if is_facade(&look) {
            found.push(id);
        }
    }
    found
}

fn outputs(game: &Game, own: &Inventory) -> Vec<Output> {
    let facades = facades(game, own);
    let facades: Vec<_> = facades.iter().map(String::as_str).collect();
    let mut all = assembly::potential_outputs(own, &facades);
    all.truncate(OUTPUTS);
    all
}

fn stack(product: &Product) -> Stack {
    match &product.block {
        Some(block) => facade(block, product.count),
        None => Stack {
            item: product.item.clone(),
            count: product.count,
            damage: 0,
            extra: None,
        },
    }
}

/// Facades of `block`, which they remember.
pub fn facade(block: &str, count: u32) -> Stack {
    let (mut data, mut patch) = (Compound::default(), Compound::default());
    data.insert(FACADE.into(), Tag::String(block.into()));
    patch.insert("minecraft:custom_data".into(), Tag::Compound(data));
    Stack {
        item: pipe_kit::FACADE.to_string(),
        count,
        damage: 0,
        extra: rekkit_hooks::component_text::write(&patch),
    }
}

/// The block a facade looks like.
pub fn facade_of(stack: &ItemStack) -> Option<String> {
    bridge::custom_data(stack).remove(FACADE)
}

fn assemble(game: &mut Game, pos: [i32; 3], entity: &mut Entity) {
    let mut state: Assembly = machine::load(&entity.nbt).unwrap_or_default();
    let mut own = slots(game, entity, assembly::SLOTS);
    let mj = lasered(&entity.nbt);
    if mj > 0.0 {
        state.receive_laser(mj);
        entity.nbt.remove(&LASERED.into());
    }
    if let Some(craft) = state.tick(&own) {
        for (slot, count) in craft.takes {
            take(&mut own, slot, count);
        }
        write(game, entity, &own);
        let left = to_neighbours(game, pos, stack(&craft.product));
        if let Some(left) = left.and_then(|left| game.engine(&left)) {
            // It is set down on the table, not thrown up as a quarry's (`TileAssemblyTable.g`).
            let [x, y, z] = pos.map(f64::from);
            let level = game.level;
            if let Err(error) = level.spawn_item(game.host, x + 0.5, y + 0.7, z + 0.5, left, 10) {
                log::error!("buildrust: the product at {pos:?} is lost: {error:?}");
            }
        }
    }
    set_work(&mut entity.nbt, state.needs_laser());
    machine::store(&mut entity.nbt, &state);
    entity.data = vec![state.completion(70.0) as i32];
    if game.game_time() % 4 == 0 {
        offer(game, pos, &mut entity.nbt, &state, &own);
    }
}

/// Tells the clients what the assembly table's screen offers.
fn offer(game: &mut Game, pos: [i32; 3], nbt: &mut Compound, state: &Assembly, own: &Inventory) {
    let all = outputs(game, own);
    let offers = all.iter().filter_map(|output| {
        let look = if state.is_assembling(output) {
            2
        } else {
            u8::from(state.is_planned(output))
        };
        Some((output.product()?, look))
    });
    show(game, pos, nbt, &offers.collect::<Vec<Offer>>());
}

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

/// `TileAssemblyAdvancedWorkbench.g`.
fn workbench(game: &mut Game, pos: [i32; 3], entity: &mut Entity) {
    let (now, level) = (game.game_time(), game.level);
    let grid = pipe_filters::read(&entity.nbt);
    let known = MADE.take(level, pos, now).filter(|(of, _)| *of == grid);
    let made = match known {
        Some((_, made)) => made,
        None => {
            let mut cells: Vec<_> = grid
                .iter()
                .map(|cell| Some(bridge::engine_stack(cell.as_ref()?)))
                .collect();
            cells.resize(GRID, None);
            game.craft(&cells).map(|(made, _)| made)
        }
    };
    let output = made
        .as_ref()
        .map(|made| (made.item.clone(), made.count, made.extra.clone()));
    show(game, pos, &mut entity.nbt, &output);

    let mut state: Workbench = machine::load(&entity.nbt).unwrap_or_default();
    let mj = lasered(&entity.nbt);
    if mj > 0.0 {
        state.receive_laser(mj);
        entity.nbt.remove(&LASERED.into());
    }
    let mut own = slots(game, entity, STORAGE);
    let from = made.as_ref().and_then(|_| bind(&grid, &own));
    if state.tick(from.is_some())
        && let (Some(made), Some(from)) = (&made, from)
    {
        craft(game, pos, &mut own, made, &from);
        write(game, entity, &own);
    }
    set_work(&mut entity.nbt, state.needs_laser(made.is_some()));
    machine::store(&mut entity.nbt, &state);
    MADE.put(level, pos, now, (grid, made));
}

/// The storage slot each filled cell of the grid takes its item from; None if one finds none.
fn bind(grid: &[Option<bc::Stack>], own: &Inventory) -> Option<Vec<Option<usize>>> {
    let mut taken = vec![0; own.slots.len()];
    let mut cells = Vec::new();
    for cell in grid {
        let Some(wanted) = cell else {
            cells.push(None);
            continue;
        };
        let slot = own.slots.iter().zip(&taken).position(|(stack, &taken)| {
            stack.as_ref().is_some_and(|stack| {
                let same = stack.item_id == wanted.item_id && stack.damage == wanted.damage;
                same && taken < stack.count
            })
        })?;
        taken[slot] += 1;
        cells.push(Some(slot));
    }
    Some(cells)
}

/// Uses one item for each cell; the product, and what the items leave, go out or into storage.
fn craft(
    game: &mut Game,
    pos: [i32; 3],
    own: &mut Inventory,
    made: &Stack,
    from: &[Option<usize>],
) {
    let one = |slot: &Option<usize>| {
        let stack = own.slots[(*slot)?].as_ref()?;
        let mut one = bridge::engine_stack(stack);
        one.count = 1;
        Some(one)
    };
    let mut cells: Vec<_> = from.iter().map(one).collect();
    cells.resize(GRID, None);
    let left = game.craft(&cells).map_or_else(Vec::new, |(_, left)| left);
    for &slot in from.iter().flatten() {
        take(own, slot, 1);
    }
    // From above: into any pipe but one below.
    let sides: Vec<_> = Direction::ALL
        .into_iter()
        .filter(|&d| d != Direction::Down)
        .collect();
    for stack in std::iter::once(made.clone()).chain(left.into_iter().flatten()) {
        let Some(stack) = to_pipe(game, pos, stack, &sides) else {
            continue;
        };
        let Some(stack) = own.insert_item(bridge::stack(&stack)) else {
            continue;
        };
        if let Some(stack) = to_inventory(game, pos, bridge::engine_stack(&stack)) {
            game.pop_resource(pos, stack);
        }
    }
}

#[derive(Clone, Copy)]
struct Table {
    workbench: bool,
}

#[mod_api::horizon_part]
impl BlockPart for Table {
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

impl Table {
    fn cell(&self, slot: usize) -> [f32; 2] {
        let (column, row) = if self.workbench {
            (slot % 3, slot / 3)
        } else {
            (slot / 4, slot % 4)
        };
        let from = if self.workbench {
            [31.0, 16.0]
        } else {
            [134.0, 36.0]
        };
        [from[0] + column as f32 * 18.0, from[1] + row as f32 * 18.0]
    }

    fn size(&self) -> [f32; 2] {
        [175.0, if self.workbench { 240.0 } else { 207.0 }]
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for Table {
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
        if self.workbench {
            workbench(&mut game, event.pos, &mut entity);
        } else {
            assemble(&mut game, event.pos, &mut entity);
        }
        if *entity != *event.entity {
            *event.entity = (*entity).clone();
        }
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let mut sent = Compound::default();
        pipe_filters::sent(&event.entity.nbt, &mut sent);
        if let Some(shown) = event.entity.nbt.get(&SHOWN.into()) {
            sent.insert(SHOWN.into(), shown.clone());
        }
        Some(sent)
    }

    fn screen(&self, _: &dyn Host, _: &mut ScreenEvent<'_>) -> Option<Screen> {
        let (count, across, top) = if self.workbench {
            (STORAGE, 9, 85.0)
        } else {
            (assembly::SLOTS, 3, 36.0)
        };
        let place = |slot: usize| {
            let (column, row) = ((slot % across) as f32, (slot / across) as f32);
            Some(ScreenSlot { position: [8.0 + column * 18.0, top + row * 18.0], no_item_icon: None })
        };
        let mut slots: Vec<_> = (0..count).map(place).collect();
        slots.resize(if self.workbench { 27 } else { 18 }, None);
        Some(Screen {
            width: self.size()[0],
            height: self.size()[1],
            slots,
            inventory_x: 8.0,
            inventory_y: if self.workbench { 153.0 } else { 123.0 },
            own_labels: true,
            ..Screen::default()
        })
    }

    fn screen_click(&self, _: &dyn ClientHost, event: &mut ScreenClickEvent<'_>) -> Option<i32> {
        let [x, y] = event.at;
        let inside = |slot: &usize| {
            let [left, top] = self.cell(*slot);
            (left..=left + 16.0).contains(&x) && (top..=top + 16.0).contains(&y)
        };
        let count = if self.workbench { GRID } else { OUTPUTS };
        Some((0..count).find(inside)? as i32)
    }

    fn menu_button(&self, host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>) {
        let Some(mut game) = Game::new(host) else {
            return;
        };
        let (pos, id) = (event.context.pos, event.context.id);
        if self.workbench {
            let held = event.carried.as_ref();
            let held = held.map(|stack| bridge::stack(&game.stack(stack)));
            if pipe_filters::set(&mut event.entity.nbt, GRID, id, held) {
                game.sync(pos);
            }
            return;
        }
        // The world does not hold the table while its button is handled.
        let mut slots = Inventory::new(assembly::SLOTS);
        for (slot, item) in slots.slots.iter_mut().zip(&event.entity.items) {
            *slot = item.as_ref().map(|item| bridge::stack(&game.stack(item)));
        }
        let all = outputs(&game, &slots);
        let picked = usize::try_from(id).ok().and_then(|id| all.get(id).cloned());
        if let Some(output) = picked {
            let mut state: Assembly = machine::load(&event.entity.nbt).unwrap_or_default();
            state.click(output);
            machine::store(&mut event.entity.nbt, &state);
            offer(&mut game, pos, &mut event.entity.nbt, &state, &slots);
        }
    }

    fn screen_draw_v2(&self, host: &dyn ClientHost, event: &mut ScreenDrawV2Event<'_>) {
        let nbt = pipe_filters::behind(host, event.pos).unwrap_or_default();
        let (size, origin) = (self.size(), event.origin);
        let (texture, title, top) = if self.workbench {
            (
                "buildrust:gui/assembly_advancedworkbench",
                "Assembly Workbench",
                6.0,
            )
        } else {
            ("buildrust:gui/assembly_table", "Assembly Table", 15.0)
        };
        let offers: Vec<Offer> = shown(&nbt).filter(|_| !self.workbench).unwrap_or_default();
        let done = event.data.first().copied().unwrap_or(0) as f32;
        let mut page = Page::new(event.draw, origin, texture, size);
        for (slot, (_, look)) in offers.iter().enumerate() {
            match look {
                2 => page.part(self.cell(slot), [196.0, 1.0], [16.0, 16.0]),
                1 => page.part(self.cell(slot), [177.0, 1.0], [16.0, 16.0]),
                _ => {}
            }
        }
        if !self.workbench {
            page.part([95.0, 106.0 - done], [176.0, 18.0], [4.0, done]);
        }
        page.title(title, size[0], top);
        page.text("Inventory", [8.0, size[1] - 97.0], LABEL);

        for (slot, (product, _)) in offers.iter().enumerate() {
            pipe_filters::icon(
                host,
                event.draw,
                event.origin,
                &stack(product),
                self.cell(slot),
            );
        }
        if self.workbench {
            for (slot, cell) in pipe_filters::read(&nbt).iter().enumerate() {
                if let Some(cell) = cell {
                    pipe_filters::icon(
                        host,
                        event.draw,
                        event.origin,
                        &bridge::engine_stack(cell),
                        self.cell(slot),
                    );
                }
            }
            let made: Option<Option<(String, u32, Option<String>)>> = shown(&nbt);
            if let Some(Some((item, count, extra))) = made {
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
}
