//! Land marks and path markers (`BlockMarker`, `TileMarker`, `TilePathMarker`).

use super::{beams, facing, pipes::next};
use bc::builders::marker::{self, Around, Marker};
use bc::builders::path_marker::{self, PathMarker, PathMarkers};
use bc::factory::quarry_area::Area;
use bc::{BlockPos, Direction as Side};
use mod_api::*;
use rekkit_hooks::{Game, Stack, game, machine};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

const MARKER: &str = "buildrust:marker";
const PATH: &str = "buildrust:path_marker";
/// The lines the clients draw: the box in red, the signals in blue.
const LINES: &str = "lines";

type Lines = (Vec<Line>, Vec<Line>);
type Line = ([i32; 3], [i32; 3]);
type Seen = HashMap<(DimensionKey, [i32; 3]), i64>;

/// `availableMarkers`: when each path marker last ticked.
static PATHS: LazyLock<Mutex<Seen>> = LazyLock::new(Mutex::default);

pub fn register(r: &mut dyn Registrar) {
    for name in ["marker", "path_marker"] {
        let path = name == "path_marker";
        let entity = r.block_entity_type(name).blocks(&[name]).build();
        if let Err(error) = r.block_entity_part(&entity, Mark { path }) {
            log::error!("buildrust:{name}: {error:?}");
        }
    }
}

struct Mark {
    path: bool,
}

/// The ways it can point, in the order `onBlockAdded` looks for something behind it.
const SUPPORTS: [Side; 6] = [
    Side::East,
    Side::West,
    Side::South,
    Side::North,
    Side::Up,
    Side::Down,
];

/// `dropTorchIfCantStay`: it falls when the block it stands on goes.
fn falls(game: &mut Game, pos: [i32; 3], name: &str) -> bool {
    let at = next(pos, facing(game, pos).opposite());
    let state = game.level.block_state(&*game.host, at);
    if !game.is_loaded(at)
        || state.and_then(|state| game.host.block_states().is_solid_render(state)) != Some(false)
    {
        return false;
    }
    let own = Stack {
        item: name.into(),
        count: 1,
        damage: 0,
        extra: None,
    };
    game.set_block(pos, "minecraft:air") && {
        game.pop_resource(pos, own);
        true
    }
}

pub fn block_pos([x, y, z]: [i32; 3]) -> BlockPos {
    BlockPos(x, y, z)
}

pub fn array(BlockPos(x, y, z): BlockPos) -> [i32; 3] {
    [x, y, z]
}

/// The second is the marker whose tick this is: the engine finds no entity where one is ticking.
struct World<'a, 'g>(&'a Game<'g>, Option<Marker>);

impl Around for World<'_, '_> {
    fn loaded(&self, pos: BlockPos) -> bool {
        self.0.is_loaded(array(pos))
    }

    fn marker_at(&self, pos: BlockPos) -> Option<Marker> {
        if self.0.native_block(array(pos)) != MARKER {
            return None;
        }
        if let Some(own) = self.1.as_ref().filter(|own| own.pos == pos) {
            return Some(own.clone());
        }
        let entity = self.0.host.block_entity(self.0.level, array(pos))?;
        let state = machine::load(&entity.data(&*self.0.host)?);
        Some(state.unwrap_or_else(|| Marker::new(pos)))
    }
}

impl World<'_, '_> {
    /// Whether everyone in the group of `mark` still stands. A broken one dissolves the group
    /// (`TileMarker.destroy`): the others notice here.
    fn stands(&self, mark: &Marker) -> bool {
        let Some(origin) = mark.origin else {
            return true;
        };
        if !self.loaded(origin) {
            return true;
        }
        let Some(first) = self.marker_at(origin).filter(|m| m.origin == Some(origin)) else {
            return false;
        };
        let mut others = first.links.into_iter().flatten();
        others.all(|at| !self.loaded(at) || self.native_mark(at))
    }

    fn native_mark(&self, at: BlockPos) -> bool {
        self.0.native_block(array(at)) == MARKER
    }
}

/// `Utils.getNearbyAreaProvider`: the box of a land mark beside `pos`, and that mark.
pub fn area_beside(game: &Game, pos: [i32; 3]) -> Option<(Area, [i32; 3])> {
    let sides = [
        [1, 0, 0],
        [-1, 0, 0],
        [0, 0, 1],
        [0, 0, -1],
        [0, 1, 0],
        [0, -1, 0],
    ];
    let mut places = sides
        .map(|side| std::array::from_fn(|i| pos[i] + side[i]))
        .into_iter();
    let at = places.find(|&at| game.native_block(at) == MARKER)?;
    Some((marker::area(&World(game, None), block_pos(at)), at))
}

/// `TileMarker.removeFromWorld`: the whole group drops.
pub fn take(game: &mut Game, pos: [i32; 3]) {
    for at in marker::remove_from_world(&World(game, None), block_pos(pos)) {
        let at = array(at);
        for stack in game.block_drops(at) {
            game.pop_resource(at, stack);
        }
        game.set_block(at, "minecraft:air");
    }
}

fn click(game: &mut Game, pos: [i32; 3]) {
    let changes = marker::try_connection(&World(game, None), block_pos(pos));
    for (at, mark) in changes {
        game.native_with_mod_block_entity(array(at), |entity| {
            machine::store(&mut entity.nbt, &mark);
        });
    }
}

fn click_path(game: &mut Game, pos: [i32; 3]) {
    let searching = game.native_with_mod_block_entity(pos, |entity| {
        let state = machine::load(&entity.nbt);
        let mut state = state.unwrap_or_else(|| PathMarker::new(block_pos(pos)));
        state.click();
        machine::store(&mut entity.nbt, &state);
        state.searching
    });
    look(game, pos, searching == Some(true));
}

fn look(game: &mut Game, pos: [i32; 3], searching: bool) {
    let linking = if searching { "true" } else { "false" };
    if game.native_block_property(pos, "linking").as_deref() != Some(linking) {
        game.native_set_block_property(pos, "linking", linking);
    }
}

/// The path markers of this dimension that are loaded, with their states.
pub fn paths(game: &Game) -> PathMarkers {
    let now = game.game_time();
    let here = game.level.dimension();
    let mut places = Vec::new();
    if let Ok(mut paths) = PATHS.lock() {
        paths.retain(|&(dimension, _), &mut at| dimension != here || at >= now - 1);
        let here = paths.keys().filter(|(dimension, _)| *dimension == here);
        places.extend(here.map(|&(_, pos)| pos));
    }
    let state = |pos: [i32; 3]| {
        let entity = game.host.block_entity(game.level, pos)?;
        let state = machine::load(&entity.data(&*game.host)?);
        let state = state.unwrap_or_else(|| PathMarker::new(block_pos(pos)));
        (game.native_block(pos) == PATH).then_some((block_pos(pos), state))
    };
    places.into_iter().filter_map(state).collect()
}

fn tick(game: &mut Game, pos: [i32; 3], nbt: &mut Compound) {
    let mut mark = machine::load(nbt).unwrap_or_else(|| Marker::new(block_pos(pos)));
    let mut world = World(game, Some(mark.clone()));
    if !world.stands(&mark) {
        mark = Marker::new(block_pos(pos));
        machine::store(nbt, &mark);
        world.1 = Some(mark.clone());
    }
    let lines = |from: Vec<(BlockPos, BlockPos)>| -> Vec<Line> {
        let line = |(a, b)| (array(a), array(b));
        from.into_iter().map(line).filter(|(a, b)| a != b).collect()
    };
    let powered = game.native_neighbor_signal(pos) > 0;
    let boxed = if mark.origin == Some(mark.pos) {
        lines(marker::box_lines(marker::area(&world, mark.pos)))
    } else {
        Vec::new()
    };
    let signals = lines(marker::signal_lines(&world, mark.pos, powered));
    show(game, pos, nbt, &(boxed, signals));
}

fn tick_path(game: &mut Game, pos: [i32; 3], nbt: &mut Compound) {
    if let Ok(mut paths) = PATHS.lock() {
        paths.insert((game.level.dimension(), pos), game.game_time());
    }
    let state = machine::load(nbt);
    let mut own = state.unwrap_or_else(|| PathMarker::new(block_pos(pos)));
    let before = own.clone();
    for link in &mut own.links {
        let gone = |at: BlockPos| game.is_loaded(array(at)) && game.native_block(array(at)) != PATH;
        if link.is_some_and(gone) {
            *link = None;
        }
    }
    if own.searching {
        let mut markers = paths(game);
        markers.insert(own.pos, own.clone());
        if let Some((_, other)) = path_marker::tick(&mut markers, own.pos) {
            if let Some(other) = markers.get(&other) {
                game.native_with_mod_block_entity(array(other.pos), |entity| {
                    machine::store(&mut entity.nbt, other);
                });
            }
            own = markers.remove(&own.pos).unwrap_or(own);
            look(game, pos, false);
        }
    }
    if own != before {
        machine::store(nbt, &own);
    }
    // One beam a pair, drawn by the lower end.
    let links = own.links.into_iter().flatten().filter(|&to| own.pos < to);
    let beams = links.map(|to| (pos, array(to))).collect();
    show(game, pos, nbt, &(beams, Vec::new()));
}

fn show(game: &mut Game, pos: [i32; 3], nbt: &mut Compound, lines: &Lines) {
    if read(nbt) == *lines {
        return;
    }
    if let Ok(text) = ::serde_json::to_string(lines) {
        nbt.insert(LINES.into(), Tag::String(text.as_str().into()));
        game.sync(pos);
    }
}

fn read(nbt: &Compound) -> Lines {
    match nbt.get(&LINES.into()) {
        Some(Tag::String(text)) => {
            ::serde_json::from_str(&text.to_string_lossy()).unwrap_or_default()
        }
        _ => Lines::default(),
    }
}

#[mod_api::horizon_part]
impl BlockPart for Mark {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let at = event.context.pos;
        let stands = |side: &Side| {
            let state = level.block_state(next([at.x, at.y, at.z], side.opposite()));
            state.and_then(|state| level.state_block(state)).is_some_and(|name| name != "minecraft:air")
        };
        let clicked = SUPPORTS
            .into_iter()
            .find(|&side| game::face(side) == event.context.face);
        // `canPlaceBlockAt`: beside no full block it can't be placed.
        let side = clicked
            .filter(stands)
            .or_else(|| SUPPORTS.into_iter().find(stands));
        Some(side.and_then(|side| level.state_with_property(event.state, "facing", super::label(side))))
    }

    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        self.used(host, event.click.hand, event.click.pos)
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        self.used(host, event.click.hand, event.click.pos)
    }
}

impl Mark {
    fn used(
        &self,
        host: &mut dyn ServerHost,
        hand: Hand,
        pos: [i32; 3],
    ) -> Option<InteractionResult> {
        // The client sends the click once for each hand, and a second one would undo the first.
        if hand != Hand::Main {
            return Some(InteractionResult::Success);
        }
        let mut game = Game::new(host)?;
        if self.path {
            click_path(&mut game, pos);
        } else {
            click(&mut game, pos);
        }
        Some(InteractionResult::Success)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for Mark {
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
        if falls(&mut game, event.pos, if self.path { PATH } else { MARKER }) {
            return;
        }
        let mut nbt = event.entity.nbt.clone();
        if self.path {
            tick_path(&mut game, event.pos, &mut nbt);
        } else {
            tick(&mut game, event.pos, &mut nbt);
        }
        if nbt != event.entity.nbt {
            event.entity.nbt = nbt;
        }
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let mut sent = Compound::default();
        if let Some(lines) = event.entity.nbt.get(&LINES.into()) {
            sent.insert(LINES.into(), lines.clone());
        }
        Some(sent)
    }

    fn block_entity_render_bounding_box(
        &self,
        _: &dyn ClientHost,
        event: &mut BlockEntityRenderBoundingBoxEvent<'_>,
    ) {
        let (red, blue) = read(&event.entity.nbt);
        for (a, b) in red.into_iter().chain(blue) {
            reach(event.bounds, event.pos, a, b);
        }
    }

    fn block_entity_submit(&self, _: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let (red, blue) = read(&event.entity.nbt);
        if self.path {
            for (a, b) in red {
                let end =
                    |at: [i32; 3]| std::array::from_fn(|i| (at[i] - event.pos[i]) as f32 + 0.5);
                beams::beam(event.draw, "buildrust:block/laser_1", end(a), end(b), 0.0);
            }
            return;
        }
        for (a, b) in red {
            beams::line(event.draw, beams::RED, event.pos, a, b);
        }
        for (a, b) in blue {
            beams::line(event.draw, beams::BLUE, event.pos, a, b);
        }
    }
}

/// Widens the drawn box of the block entity at `pos` to hold the blocks `a` and `b`.
pub fn reach(bounds: &mut [f32; 6], pos: [i32; 3], a: [i32; 3], b: [i32; 3]) {
    for i in 0..3 {
        bounds[i] = bounds[i].min((a[i].min(b[i]) - pos[i]) as f32);
        bounds[i + 3] = bounds[i + 3].max((a[i].max(b[i]) - pos[i]) as f32 + 1.0);
    }
}
