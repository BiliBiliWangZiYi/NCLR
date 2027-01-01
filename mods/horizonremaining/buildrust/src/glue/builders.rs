//! The builder and the architect table (`TileBuilder`, `TileArchitect`, `GuiBuilder`, `GuiTemplate`).

use super::ground::{can_change, is_soft};
use super::kept::Kept;
use super::markers::{area_beside, array, block_pos, paths, reach, take};
use super::pipe_filters::{behind, icon};
use super::{beams, blueprints, bpt_blocks, facing, is_pipe, is_wrench, mj, turn_sideways};
use bc::Direction;
use bc::builders::architect::{self, Architect, Block, COMPUTE_TICKS, Cell, Dir, Kind};
use bc::builders::builder::{self, Act};
use bc::builders::site::Site;
use bc::builders::{marker, path_marker};
use bc::factory::quarry_area::Area;
use mod_api::*;
use rekkit_hooks::page::{LABEL, Page};
use rekkit_hooks::{Entity, Game, Stack, machine};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

/// The builder's blueprint, then its materials.
const MATERIALS: usize = 27;
/// The missing blocks the builder's screen has room for.
const NEEDS: usize = 28;
const NEEDS_EVERY: i64 = 20;
const NEEDS_SHOWN: &str = "needs";
/// The block the robot works on, for its beam.
const TARGET: &str = "target";
/// The architect's button numbers are the characters typed.
const NAME_LENGTH: usize = 14;
const SIZE: [f32; 2] = [176.0, 225.0];

static SITES: Kept<Site> = Kept::new();

/// Registers a block with its own screen over `own` slots; `menu` is what the game's own menu for it holds.
pub fn screen_block<P: BlockPart + BlockEntityPart + Copy>(
    r: &mut dyn Registrar,
    name: &str,
    own: usize,
    menu: usize,
    part: P,
) -> BlockEntityTypeKey {
    let block = r.block_key(&format!("buildrust:{name}"));
    let entity = r.block_entity_type(name).blocks(&[name]).build();
    if let Err(error) = r.block_entity_part(&entity, part) {
        log::error!("buildrust:{name}: {error:?}");
    }
    let slots: Vec<usize> = (0..own).collect();
    let container = ModContainer {
            facing: None,
        slots: menu,
        menu: Some(format!("buildrust:generic_9x{}", menu / 9)),
        inputs: slots.clone(),
        outputs: slots.clone(),
        faces: std::array::from_fn(|_| slots.clone()),
    };
    r.block_container(&block, container);
    entity
}

/// A screen with its slots at `places` and the player's from `below` down.
pub fn screen(size: [f32; 2], places: &[[f32; 2]], menu: usize, below: f32) -> Screen {
    let mut slots: Vec<_> = places.iter().copied().map(|position| Some(ScreenSlot { position, no_item_icon: None })).collect();
    slots.resize(menu, None);
    Screen {
        width: size[0],
        height: size[1],
        slots,
        inventory_x: 8.0,
        inventory_y: below,
        own_labels: true,
        ..Screen::default()
    }
}

/// These tags of a block entity, for the clients.
pub fn sent(nbt: &Compound, keys: &[&str]) -> Compound {
    let mut sent = Compound::default();
    for &key in keys {
        if let Some(tag) = nbt.get(&key.into()) {
            sent.insert(key.into(), tag.clone());
        }
    }
    sent
}

pub fn register(r: &mut dyn Registrar) {
    let builder = screen_block(r, "builder", 1 + MATERIALS, 36, BuilderBlock);
    mj::receives(r, &builder);
    screen_block(r, "architect_table", 2, 9, ArchitectBlock);
}

/// A click with a wrench turns the block, one with a pipe places it.
fn click(host: &mut dyn ServerHost, event: &UseItemOnEvent<'_>) -> Option<InteractionResult> {
    let (click, held) = (event.click, event.click.stack?);
    let mut game = Game::new(host)?.with_player(click.player, Some(held));
    let id = game.item_id(held.item());
    if game.is_sneaking() || is_pipe(&id) {
        return Some(InteractionResult::Pass);
    }
    if !is_wrench(&id) {
        return None;
    }
    turn_sideways(&mut game, click.pos);
    Some(InteractionResult::Success)
}

struct World<'a, 'g> {
    game: &'a Game<'g>,
    at: [i32; 3],
    /// The blocks of the box as `bpt_blocks::scan` read them, for a blueprint about to be written.
    scanned: HashMap<[i32; 3], Block>,
}

impl<'a, 'g> World<'a, 'g> {
    fn new(game: &'a Game<'g>, at: [i32; 3]) -> Self {
        Self {
            game,
            at,
            scanned: HashMap::new(),
        }
    }

    fn front(&self) -> Dir {
        match facing(self.game, self.at) {
            Direction::South => Dir::South,
            Direction::West => Dir::West,
            Direction::East => Dir::East,
            _ => Dir::North,
        }
    }
}

impl architect::Around for World<'_, '_> {
    fn block(&self, pos: [i32; 3]) -> Option<Block> {
        let scanned = self.scanned.get(&pos).cloned();
        scanned.or_else(|| bpt_blocks::read(self.game, pos))
    }

    fn origin(&self) -> [i32; 3] {
        self.at
    }

    fn facing(&self) -> Dir {
        self.front()
    }

    fn powered(&self) -> bool {
        self.game.native_neighbor_signal(self.at) > 0
    }
}

impl builder::Around for World<'_, '_> {
    fn block(&self, pos: [i32; 3]) -> Option<Block> {
        bpt_blocks::read(self.game, pos)
    }

    fn soft(&self, pos: [i32; 3]) -> bool {
        is_soft(self.game, pos)
    }

    fn solid(&self, id: &str) -> bool {
        let states = self.game.host.block_states();
        let block = self.game.host.block_key(id);
        let state = block.and_then(|block| BlockState::of(&states, block, &[]).ok());
        state.and_then(|state| states.is_solid_render(state)) == Some(true)
    }

    fn is_block(&self, item: &str) -> bool {
        self.game.is_block(item)
    }
}

/// `TileBuilder.initialize`: the path of a path marker next to the builder, whose markers drop.
fn path_beside(game: &mut Game, pos: [i32; 3]) -> Vec<[i32; 3]> {
    let markers = paths(game);
    let beside = |mark: &&bc::BlockPos| (0..3).all(|i| (array(**mark)[i] - pos[i]).abs() <= 1);
    let Some(&first) = markers.keys().find(beside) else {
        return Vec::new();
    };
    let mut path: Vec<_> = path_marker::get_path(&markers, first)
        .into_iter()
        .map(array)
        .collect();
    for &at in &path {
        for stack in game.block_drops(at) {
            game.pop_resource(at, stack);
        }
        game.set_block(at, "minecraft:air");
    }
    if let Some(start) = path.first_mut() {
        *start = pos;
    }
    path
}

fn build(game: &mut Game, pos: [i32; 3], entity: &mut Entity) {
    let (now, level) = (game.game_time(), game.level);
    let kept = SITES.take(level, pos, now);
    let mut site = match kept.or_else(|| machine::load(&entity.nbt)) {
        Some(site) => site,
        None => Site::new(path_beside(game, pos)),
    };
    let was = (site.area, site.target());
    let number = blueprints::number(game, entity.items[0].as_ref());
    let blueprint = number.and_then(|number| blueprints::read(game, number));
    let mut stock: Vec<_> = entity.items[1..=MATERIALS]
        .iter()
        .map(|item| {
            let stack = game.stack(item.as_ref()?);
            Some(builder::Stack {
                item: stack.item,
                count: stack.count,
            })
        })
        .collect();
    let before = stock.clone();
    let mut power = mj::load(&entity.nbt);
    let act = {
        let world = World::new(game, pos);
        let front = world.front();
        let item = (number, blueprint.as_deref());
        site.tick(item, (pos, front), &mut power, now, &world, &mut stock)
    };
    if let Some(config) = bc::power::config(bc::builders::site::ID) {
        power.fade(&config, now);
    }
    for (slot, (old, new)) in before.iter().zip(&stock).enumerate() {
        if old != new {
            let item = &mut entity.items[slot + 1];
            let left = item.as_ref().map(|item| game.stack(item));
            let left = left.zip(new.as_ref()).map(|(stack, new)| Stack {
                count: new.count,
                ..stack
            });
            *item = left.and_then(|left| game.engine(&left));
        }
    }
    match act {
        Some(Act::Break(at)) if can_change(game, at) => {
            game.set_block(at, "minecraft:air");
        }
        Some(Act::Place { pos, cell, item }) if can_change(game, pos) => {
            place(game, pos, &cell, &item);
        }
        _ => {}
    }
    mj::shut(&mut entity.nbt, !site.wants_power());
    mj::store(&mut entity.nbt, &power);
    machine::store(&mut entity.nbt, &site);
    let mut changed = was != (site.area, site.target());
    if now % NEEDS_EVERY == 0 {
        let mut needs = site.needs();
        needs.truncate(NEEDS);
        changed |= machine::put(&mut entity.nbt, NEEDS_SHOWN, &needs);
    }
    changed |= machine::put(&mut entity.nbt, TARGET, &(site.area, site.target()));
    if changed {
        game.sync(pos);
    }
    SITES.put(level, pos, now, site);
}

fn place(game: &mut Game, pos: [i32; 3], cell: &Cell, item: &str) {
    match cell {
        Cell::Empty => {
            game.set_block(pos, "minecraft:air");
        }
        Cell::Full => {
            game.set_block(pos, item);
        }
        Cell::Block(block) => bpt_blocks::build(game, pos, block),
    }
}

#[derive(Clone, Copy)]
struct BuilderBlock;

#[mod_api::horizon_part]
impl BlockPart for BuilderBlock {
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        click(host, event)
    }
}

type Corners = ([i32; 3], [i32; 3]);

fn corners((min, max): Corners) -> Area {
    Area {
        min: block_pos(min),
        max: block_pos(max),
    }
}

/// The striped edges of the box a machine works on.
fn outline(event: &mut BlockEntitySubmitEvent<'_>, area: Corners) {
    for (a, b) in marker::box_lines(corners(area)) {
        beams::line(event.draw, beams::STRIPES, event.pos, array(a), array(b));
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for BuilderBlock {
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
        build(&mut game, event.pos, &mut entity);
        if *entity != *event.entity {
            *event.entity = (*entity).clone();
        }
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        Some(sent(&event.entity.nbt, &[TARGET, NEEDS_SHOWN]))
    }

    fn block_entity_render_bounding_box(
        &self,
        _: &dyn ClientHost,
        event: &mut BlockEntityRenderBoundingBoxEvent<'_>,
    ) {
        let seen: Option<Seen> = machine::get(&event.entity.nbt, TARGET);
        if let Some((Some((min, max)), _)) = seen {
            reach(event.bounds, event.pos, min, max);
        }
    }

    /// The box and the beam to the block being worked on.
    /// shortcut: the robot stays in the middle of the box; make it an entity to have it wander.
    fn block_entity_submit(&self, _: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let seen: Option<Seen> = machine::get(&event.entity.nbt, TARGET);
        let Some((Some(area), target)) = seen else {
            return;
        };
        outline(event, area);
        if let Some(target) = target {
            let middle = |i: usize| ((area.0[i] + area.1[i]) / 2 - event.pos[i]) as f32;
            let head = std::array::from_fn(middle);
            let tail = std::array::from_fn(|i| (target[i] - event.pos[i]) as f32 + 0.5);
            let shift = event.draw.game_time() as f32 % 16.0;
            beams::beam(event.draw, "buildrust:block/laser_1", head, tail, shift);
        }
    }

    fn screen(&self, _: &dyn Host, _: &mut ScreenEvent<'_>) -> Option<Screen> {
        let mut places = vec![[80.0, 27.0]];
        let material = |i: usize| {
            let (column, row) = (i % 9, i / 9);
            [8.0 + column as f32 * 18.0, 72.0 + row as f32 * 18.0]
        };
        places.extend((0..MATERIALS).map(material));
        Some(screen(SIZE, &places, 36, 140.0))
    }

    fn screen_draw_v2(&self, host: &dyn ClientHost, event: &mut ScreenDrawV2Event<'_>) {
        let nbt = behind(host, event.pos).unwrap_or_default();
        let needs: Vec<(String, u32)> = machine::get(&nbt, NEEDS_SHOWN).unwrap_or_default();
        let texture = match needs.is_empty() {
            true => "buildrust:gui/builder",
            false => "buildrust:gui/builder_blueprint",
        };
        let mut page = Page::new(event.draw, event.origin, texture, SIZE);
        if !needs.is_empty() {
            page.part([176.0, 0.0], [176.0, 0.0], [80.0, SIZE[1]]);
            page.text("Needed", [185.0, 7.0], LABEL);
        }
        page.title("Builder", SIZE[0], 12.0);
        page.text("Building Resources", [8.0, 60.0], LABEL);
        page.text("Inventory", [8.0, SIZE[1] - 97.0], LABEL);
        for (i, (item, count)) in needs.iter().enumerate() {
            let stack = Stack {
                item: item.clone(),
                count: (*count).min(99),
                damage: 0,
                extra: None,
            };
            let at = [179.0 + (i % 4) as f32 * 18.0, 18.0 + (i / 4) as f32 * 18.0];
            icon(host, event.draw, event.origin, &stack, at);
        }
    }
}

/// The builder's box and the block it works on, as the clients get them.
type Seen = (Option<Corners>, Option<[i32; 3]>);

/// The architect with the number it last wrote (`lastBptId`).
type Table = (Architect, u32);

fn compute(game: &mut Game, pos: [i32; 3], entity: &mut Entity) {
    let loaded: Option<Table> = machine::load(&entity.nbt);
    let (mut table, mut last) = loaded.unwrap_or_else(|| {
        let mut table = Architect::default();
        if let Some((area, mark)) = area_beside(game, pos) {
            table.area = Some((array(area.min), array(area.max)));
            take(game, mark);
        }
        (table, 0)
    });
    let item = entity.items[0].as_ref();
    let item = item.map(|item| game.item_id(item.item()));
    let kind = item.as_deref().and_then(|item| match item {
        blueprints::TEMPLATE => Some(Kind::Template),
        blueprints::BLUEPRINT => Some(Kind::Blueprint),
        _ => None,
    });
    let mut scanned = HashMap::new();
    if kind == Some(Kind::Blueprint)
        && table.computing_time >= COMPUTE_TICKS
        && let Some(area) = table.area
    {
        scanned = bpt_blocks::scan(game, area);
    }
    let world = World {
        scanned,
        ..World::new(game, pos)
    };
    let act = table.tick(kind, entity.items[1].is_none(), &world);
    if let (architect::Act::Write(blueprint), Some(item)) = (act, item) {
        let old = blueprints::read(game, last).filter(|old| old.same(&blueprint));
        let (name, number) = match old {
            Some(old) => (old.name.clone(), Some(last)),
            None => (blueprint.name.clone(), blueprints::add(game, blueprint)),
        };
        if let Some(number) = number {
            last = number;
            entity.items[0] = None;
            entity.items[1] = game.engine(&blueprints::item(&item, number, &name));
        }
    }
    machine::store(&mut entity.nbt, &(table, last));
}

#[derive(Clone, Copy)]
struct ArchitectBlock;

#[mod_api::horizon_part]
impl BlockPart for ArchitectBlock {
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        click(host, event)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for ArchitectBlock {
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
        compute(&mut game, event.pos, &mut entity);
        if *entity != *event.entity {
            *event.entity = (*entity).clone();
            game.sync(event.pos);
        }
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        Some(sent(&event.entity.nbt, &["state"]))
    }

    fn block_entity_render_bounding_box(
        &self,
        _: &dyn ClientHost,
        event: &mut BlockEntityRenderBoundingBoxEvent<'_>,
    ) {
        let table: Option<Table> = machine::load(&event.entity.nbt);
        if let Some((min, max)) = table.and_then(|(table, _)| table.area) {
            reach(event.bounds, event.pos, min, max);
        }
    }

    fn block_entity_submit(&self, _: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let table: Option<Table> = machine::load(&event.entity.nbt);
        if let Some(area) = table.and_then(|(table, _)| table.area) {
            outline(event, area);
        }
    }

    fn screen(&self, _: &dyn Host, _: &mut ScreenEvent<'_>) -> Option<Screen> {
        let places = [[55.0, 35.0], [114.0, 35.0]];
        Some(screen([175.0, SIZE[1]], &places, 9, 84.0))
    }

    /// A click on the name starts typing it, the next one stops.
    fn screen_click(&self, host: &dyn ClientHost, event: &mut ScreenClickEvent<'_>) -> Option<i32> {
        let [x, y] = event.at;
        let mut typing = TYPING.lock().ok()?;
        let on_name = (50.0..=137.0).contains(&x) && (61.0..=139.0).contains(&y);
        let starts = on_name && !typing.open(host);
        *typing = Typing {
            at: host.screen_pos().filter(|_| starts),
            keys: Vec::new(),
        };
        None
    }

    /// `handleClientInput`.
    fn menu_button(&self, host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>) {
        let typed = u32::try_from(event.context.id)
            .ok()
            .and_then(char::from_u32);
        let table: Option<Table> = machine::load(&event.entity.nbt);
        let (Some(typed), Some((mut table, last))) = (typed, table) else {
            return;
        };
        if typed == '\u{8}' {
            table.name.pop();
        } else if (typed.is_alphanumeric() || typed == ' ')
            && table.name.chars().count() < NAME_LENGTH
        {
            table.name.push(typed);
        }
        machine::store(&mut event.entity.nbt, &(table, last));
        if let Some(mut game) = Game::new(host) {
            game.sync(event.context.pos);
        }
    }

    fn screen_draw_v2(&self, host: &dyn ClientHost, event: &mut ScreenDrawV2Event<'_>) {
        let nbt = behind(host, event.pos).unwrap_or_default();
        let table: Option<Table> = machine::load(&nbt);
        let (table, _) = table.unwrap_or_default();
        let typing = TYPING.lock().is_ok_and(|typing| typing.open(host));
        let texture = "buildrust:gui/template_gui";
        let mut page = Page::new(event.draw, event.origin, texture, [175.0, SIZE[1]]);
        let done = (table.progress() * 24 / COMPUTE_TICKS) as f32;
        page.part([79.0, 34.0], [176.0, 14.0], [done + 1.0, 16.0]);
        page.title("Architect Table", 175.0, 6.0);
        page.text("Inventory", [8.0, SIZE[1] - 152.0], LABEL);
        // The original's cursor: on for 0.4 seconds, off for 0.4.
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        let on = now.is_ok_and(|now| now.as_millis() / 100 % 8 >= 4);
        let cursor = if typing && on { "|" } else { "" };
        page.text(&format!("{}{cursor}", table.name), [51.0, 62.0], LABEL);
    }
}

/// The name being typed on this client, and the characters not yet sent.
#[derive(Default)]
struct Typing {
    at: Option<[i32; 3]>,
    keys: Vec<char>,
}

static TYPING: Mutex<Typing> = Mutex::new(Typing {
    at: None,
    keys: Vec::new(),
});

impl Typing {
    /// Whether the screen that is open is the one being typed in.
    fn open(&self, host: &dyn ClientHost) -> bool {
        self.at.is_some() && self.at == host.screen_pos()
    }
}

/// A key on any screen; true if the name took it.
pub fn key(host: &dyn ClientHost, key: &str) -> bool {
    let Ok(mut typing) = TYPING.lock() else {
        return false;
    };
    if !typing.open(host) || key == "key.keyboard.escape" {
        return false;
    }
    match key {
        "key.keyboard.enter" => typing.at = None,
        "key.keyboard.backspace" => typing.keys.push('\u{8}'),
        _ => {}
    }
    true
}

/// A character on any screen; true if the name took it.
pub fn typed(host: &dyn ClientHost, c: char) -> bool {
    let Ok(mut typing) = TYPING.lock() else {
        return false;
    };
    let open = typing.open(host);
    if open && !c.is_control() {
        typing.keys.push(c);
    }
    open
}

/// Sends what was typed since the last tick.
pub fn send(host: &mut dyn ClientHost) {
    let keys = match TYPING.lock() {
        Ok(mut typing) if !typing.keys.is_empty() => std::mem::take(&mut typing.keys),
        _ => return,
    };
    if let Some(menu) = host.screen_menu() {
        for c in keys {
            menu.click_button(host, c as i32);
        }
    }
}
