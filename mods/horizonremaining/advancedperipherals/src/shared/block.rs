//! The blocks: which there are, and how they stand. Each has one state, `orientation`: where its front looks and then where its top does.

use std::collections::BTreeMap;

use mod_api::{Block, BlockPart, BlockState, BlockStateProperty, Direction, HostBlockStates, LevelHost, LevelRef, Registrar, ServerHost, StateForPlacementEvent, Tag};
use mainframe::computers::addon::Value;

use super::{ID, nbt};

const CASING: &str = "advancedperipherals:peripheral_casing";
const BLOCKS: [&str; 9] = [
    CASING,
    crate::chat_box::BLOCK,
    crate::player_detector::BLOCK,
    crate::environment_detector::BLOCK,
    crate::geo_scanner::BLOCK,
    crate::block_reader::BLOCK,
    crate::energy_detector::BLOCK,
    crate::inventory_manager::BLOCK,
    crate::nbt_storage::BLOCK,
];
const ORIENTATIONS: [&str; 12] = [
    "down_east", "down_north", "down_south", "down_west", "up_east", "up_north", "up_south", "up_west", "west_up", "east_up", "north_up", "south_up",
];

pub fn all() -> impl Iterator<Item = Block> {
    BLOCKS.into_iter().map(|id| {
        debug_assert!(id.starts_with(ID));
        let mut block = Block::new(id, "minecraft:iron_block");
        block.state_properties = BTreeMap::from([("orientation".into(), BlockStateProperty::Enum { values: ORIENTATIONS.map(String::from).to_vec() })]);
        block.default_state = BTreeMap::from([("orientation".into(), "north_up".into())]);
        block
    })
}

pub fn register(r: &mut dyn Registrar) {
    for id in BLOCKS {
        let block = r.block_key(id);
        r.block_part(block, Stands);
    }
}

/// The state's name for a block placed by someone who looks this way, in degrees: its front looks back at them.
fn orientation(yaw: f32, pitch: f32) -> &'static str {
    let away = (yaw / 90.0).round().rem_euclid(4.0) as usize;
    // South, west, north and east are 0 to 3 for a yaw.
    if pitch > 45.0 {
        ["up_south", "up_west", "up_north", "up_east"][away]
    } else if pitch < -45.0 {
        ["down_north", "down_east", "down_south", "down_west"][away]
    } else {
        ["north_up", "east_up", "south_up", "west_up"][away]
    }
}

/// How a block stands: where its front and its top look.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stance {
    pub front: Direction,
    top: Direction,
}

impl Stance {
    fn parse(orientation: &str) -> Option<Self> {
        let (front, top) = orientation.split_once('_')?;
        Some(Self { front: cardinal(front)?, top: cardinal(top)? })
    }

    /// A direction by its name, or by the block's own side: its right is the right hand of one who looks as it does.
    pub fn towards(self, name: &str) -> Option<Direction> {
        let (f, t) = (step(self.front), step(self.top));
        let right = [f[1] * t[2] - f[2] * t[1], f[2] * t[0] - f[0] * t[2], f[0] * t[1] - f[1] * t[0]];
        let right = ALL.into_iter().find(|d| step(*d) == right)?;
        Some(match name {
            "front" => self.front,
            "back" => self.front.opposite(),
            "top" => self.top,
            "bottom" => self.top.opposite(),
            "right" => right,
            "left" => right.opposite(),
            _ => return cardinal(name),
        })
    }

    /// The place beside `pos`.
    pub fn beside(self, pos: [i32; 3], towards: Direction) -> [i32; 3] {
        let by = step(towards);
        std::array::from_fn(|i| pos[i] + by[i])
    }
}

const ALL: [Direction; 6] = [Direction::Down, Direction::Up, Direction::North, Direction::South, Direction::West, Direction::East];

fn step(direction: Direction) -> [i32; 3] {
    match direction {
        Direction::Down => [0, -1, 0],
        Direction::Up => [0, 1, 0],
        Direction::North => [0, 0, -1],
        Direction::South => [0, 0, 1],
        Direction::West => [-1, 0, 0],
        Direction::East => [1, 0, 0],
    }
}

fn cardinal(name: &str) -> Option<Direction> {
    Some(match name {
        "down" => Direction::Down,
        "up" => Direction::Up,
        "north" => Direction::North,
        "south" => Direction::South,
        "west" => Direction::West,
        "east" => Direction::East,
        _ => return None,
    })
}

/// How the block of ours at `pos` stands.
pub fn stands(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<Stance> {
    let state = level.block_state(host, pos)?;
    Stance::parse(state.property(&host.block_states(), "orientation").ok()??)
}

/// A block's tags, as the original writes them.
pub fn tags(host: &dyn ServerHost, state: BlockState) -> Value {
    let tags = host.tags().block_tags(state.block()).unwrap_or_default();
    Value::list(tags.into_iter().filter_map(|t| host.tags().name(t)).map(|t| t.to_string()).filter(|t| !super::is_the_game_s_own(t)).map(|t| Value::from(format!("minecraft:block/{t}"))))
}

/// A block's state as a table.
pub fn properties(host: &dyn ServerHost, state: BlockState) -> Value {
    let nbt = host.block_state_nbt(state);
    match nbt.as_ref().and_then(|nbt| nbt.get(&"Properties".into())) {
        Some(Tag::Compound(all)) => nbt::compound(all),
        _ => Value::Table(Vec::new()),
    }
}

/// What the block at `pos` keeps isn't what's saved any more.
pub fn changed(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    if let Some(entity) = host.block_entity(level, pos) {
        let _ = entity.set_changed(host);
    }
}

struct Stands;

#[mod_api::horizon_part]
impl BlockPart for Stands {
    fn state_for_placement(&self, level: &dyn LevelHost, event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        let state = level.state_with_property(event.state, "orientation", orientation(event.context.yaw, event.context.pitch))?;
        Some(Some(state))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_looks_at_who_places_it() {
        assert_eq!(orientation(0.0, 0.0), "north_up", "they look south");
        assert_eq!(orientation(-90.0, 10.0), "west_up", "they look east");
        assert_eq!(orientation(450.0, 0.0), "east_up", "a yaw goes round");
        assert_eq!(orientation(180.0, 80.0), "up_north", "they look down");
        assert_eq!(orientation(180.0, -80.0), "down_south");
        for yaw in 0..8 {
            for pitch in [-90.0, 0.0, 90.0] {
                assert!(ORIENTATIONS.contains(&orientation(yaw as f32 * 45.0, pitch)));
            }
        }
    }

    #[test]
    fn sides_turn_with_the_block() {
        let north = Stance::parse("north_up").unwrap();
        assert_eq!(north.towards("right"), Some(Direction::East));
        assert_eq!(north.towards("back"), Some(Direction::South));
        assert_eq!(north.towards("west"), Some(Direction::West), "by name it doesn't turn");
        assert_eq!(Stance::parse("east_up").unwrap().towards("right"), Some(Direction::South));
        assert_eq!(north.towards("inside"), None);
        assert_eq!(north.beside([1, 2, 3], Direction::North), [1, 2, 2]);
        for name in ORIENTATIONS {
            let stance = Stance::parse(name).unwrap();
            let sides = ["front", "back", "top", "bottom", "left", "right"].map(|s| stance.towards(s).unwrap());
            assert!(ALL.iter().all(|d| sides.contains(d)), "{name}");
        }
    }
}
