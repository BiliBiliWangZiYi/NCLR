//! The architect (`TileArchitect`): reads the marker box into a template or blueprint, written to slot 1.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// How long computing takes: the count runs to 200, the next tick writes (`TileArchitect.g`, `computingTime < 200`).
pub const COMPUTE_TICKS: u32 = 200;

/// A horizontal direction (`ForgeDirection`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Dir {
    North,
    South,
    West,
    East,
}

impl Dir {
    /// `getOpposite`.
    pub fn opposite(self) -> Dir {
        match self {
            Dir::North => Dir::South,
            Dir::South => Dir::North,
            Dir::West => Dir::East,
            Dir::East => Dir::West,
        }
    }
}

/// A template (full or empty cells only) or a blueprint (the exact blocks).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Template,
    Blueprint,
}

/// One block: its id and its state properties as strings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Block {
    pub id: String,
    pub state: BTreeMap<String, String>,
    /// The items it takes, one entry each (`storedRequirements`, `addRequirements`).
    #[serde(default)]
    pub needs: Vec<String>,
    /// What else it keeps (`cpt`), as the glue wrote it.
    #[serde(default)]
    pub data: String,
}

/// What joins its neighbours by itself; the original kept no metadata of that.
fn joins(id: &str) -> bool {
    ["_fence", "_wall", "_pane"]
        .iter()
        .any(|end| id.ends_with(end))
        || matches!(
            id,
            "minecraft:iron_bars"
                | "minecraft:redstone_wire"
                | "minecraft:tripwire"
                | "buildrust:frame"
        )
}

impl Block {
    /// `ignoreBuilding`: snow, ice, tall grass, a piston's head, the second half of a door or bed, and what flows are
    /// left as they are.
    pub fn ignored(&self) -> bool {
        let is = |key, value| self.state.get(key).is_some_and(|found| found == value);
        match self.id.as_str() {
            "minecraft:snow"
            | "minecraft:ice"
            | "minecraft:short_grass"
            | "minecraft:fern"
            | "minecraft:piston_head"
            | "minecraft:moving_piston" => true,
            "minecraft:water" | "minecraft:lava" | "buildrust:oil" => !is("level", "0"),
            _ => is("half", "upper") || is("part", "head"),
        }
    }

    /// `isValid`: whether `found` will do for it.
    pub fn stands(&self, found: &Block) -> bool {
        if self.id == "minecraft:dirt" {
            return matches!(
                found.id.as_str(),
                "minecraft:dirt" | "minecraft:grass_block" | "minecraft:farmland"
            );
        }
        if self.id != found.id {
            return false;
        }
        if self.id.starts_with("buildrust:pipe_") || self.id.ends_with("rail") {
            return true;
        }
        let joins = joins(&self.id);
        let sides = ["north", "east", "south", "west", "up", "down", "power"];
        let own = |block: &'_ Block| -> Vec<(String, String)> {
            let state = block.state.iter();
            let state = state.filter(|(key, _)| !joins || !sides.contains(&key.as_str()));
            state.map(|(k, v)| (k.clone(), v.clone())).collect()
        };
        own(self) == own(found)
    }

    /// The block a quarter further round, as each kind's `rotateLeft` does it: east becomes south.
    fn turned(&self) -> Self {
        let turn = |(key, value): (&String, &String)| {
            let value = match (key.as_str(), value.as_str()) {
                ("axis", "x") => "z".to_string(),
                ("axis", "z") => "x".to_string(),
                ("rotation", way) => match way.parse::<u8>() {
                    Ok(way) => ((way + 4) % 16).to_string(),
                    Err(_) => way.to_string(),
                },
                (_, value) => turn_words(value),
            };
            (turn_words(key), value)
        };
        Block {
            state: self.state.iter().map(turn).collect(),
            ..self.clone()
        }
    }
}

/// Turns the directions in a name like `north`, `south_east` or `ascending_north`.
fn turn_words(name: &str) -> String {
    let turn = |word| match word {
        "north" => "east",
        "east" => "south",
        "south" => "west",
        "west" => "north",
        word => word,
    };
    let mut words: Vec<&str> = name.split('_').map(turn).collect();
    // North and south come first in the names of the game.
    if let ["east" | "west", "north" | "south"] = words[..] {
        words.reverse();
    }
    // `north_south` and `east_west` are the ways of a rail.
    if words == ["south", "north"] {
        words.reverse();
    }
    words.join("_")
}

/// One cell of the box: nothing (air), a full cell of a template, or a blueprint's block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Cell {
    Empty,
    Full,
    Block(Block),
}

/// A template or blueprint (`BptBase`, `BptTemplate`, `BptBlueprint`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Blueprint {
    pub name: String,
    /// Left empty by the scan; the glue sets it.
    pub author: String,
    pub kind: Kind,
    /// Size x, y, z (`sizeX`, `sizeY`, `sizeZ`).
    pub size: [i32; 3],
    /// Anchor, measured from the box's min corner (`anchorX`, `anchorY`, `anchorZ`).
    pub anchor: [i32; 3],
    /// Index (x * sizeY + y) * sizeZ + z, as `contents[x][y][z]`.
    pub cells: Vec<Cell>,
}

/// What the architect asks of the world.
pub trait Around {
    /// The block at `pos`; None for air.
    fn block(&self, pos: [i32; 3]) -> Option<Block>;
    /// The table's own position (`l`, `m`, `n`).
    fn origin(&self) -> [i32; 3];
    /// The way the table faces.
    fn facing(&self) -> Dir;
    /// A redstone signal on the table (`k.B`); a template then marks air as full and blocks as empty.
    fn powered(&self) -> bool;
}

impl Blueprint {
    /// `new BptBase(sizeX, sizeY, sizeZ)`: every cell empty, no name.
    pub fn new(kind: Kind, size: [i32; 3], anchor: [i32; 3]) -> Self {
        let n = (size[0] * size[1] * size[2]) as usize;
        Blueprint {
            name: String::new(),
            author: String::new(),
            kind,
            size,
            anchor,
            cells: vec![Cell::Empty; n],
        }
    }

    /// `equals`: the same but for its name.
    pub fn same(&self, other: &Self) -> bool {
        let whole = |bp: &Self| (bp.kind, bp.size, bp.anchor);
        whole(self) == whole(other) && self.cells == other.cells
    }

    /// Where cell `p` sits in `cells`.
    pub fn index(&self, p: [i32; 3]) -> usize {
        ((p[0] * self.size[1] + p[1]) * self.size[2] + p[2]) as usize
    }

    /// The cell at `p`.
    pub fn cell(&self, p: [i32; 3]) -> &Cell {
        &self.cells[self.index(p)]
    }

    /// `rotateLeft` applied `quarter_turns` times.
    pub fn turned(&self, quarter_turns: u8) -> Self {
        let mut bp = self.clone();
        for _ in 0..quarter_turns {
            bp = bp.rotated_left();
        }
        bp
    }

    /// One `rotateLeft` (`BptBase.rotateLeft`): x and z swap, the new x is the old z reversed.
    fn rotated_left(&self) -> Self {
        let [sx, sy, sz] = self.size;
        let anchor = [sz - 1 - self.anchor[2], self.anchor[1], self.anchor[0]];
        let mut out = Blueprint::new(self.kind, [sz, sy, sx], anchor);
        out.name = self.name.clone();
        out.author = self.author.clone();
        for x in 0..sz {
            for y in 0..sy {
                for z in 0..sx {
                    let i = out.index([x, y, z]);
                    out.cells[i] = match self.cell([z, y, sz - 1 - x]) {
                        Cell::Block(block) => Cell::Block(block.turned()),
                        cell => cell.clone(),
                    };
                }
            }
        }
        out
    }
}

/// The quarter turns `createBpt` gives a scan: the opposite of the table's way, then east 0, south 3, west 2, north 1.
fn table_turns(facing: Dir) -> u8 {
    match facing.opposite() {
        Dir::East => 0,
        Dir::South => 3,
        Dir::West => 2,
        Dir::North => 1,
    }
}

/// Reads the box `area` (min and max corners, inclusive) around the table, as `createBptTemplate`,
/// `createBptBlueprint` and `createBpt` do, then turns it the way the table faces.
pub fn scan(around: &dyn Around, area: ([i32; 3], [i32; 3]), facing: Dir, kind: Kind) -> Blueprint {
    let (min, max) = area;
    let size = [0, 1, 2].map(|i| max[i] - min[i] + 1);
    let origin = around.origin();
    let anchor = [0, 1, 2].map(|i| origin[i] - min[i]);
    let powered = around.powered();
    let mut bp = Blueprint::new(kind, size, anchor);
    for x in 0..size[0] {
        for y in 0..size[1] {
            for z in 0..size[2] {
                let block = around.block([min[0] + x, min[1] + y, min[2] + z]);
                let cell = match kind {
                    // mask1 / mask0 in createBptTemplate: a full cell is non-air, inverted when powered
                    Kind::Template => {
                        if block.is_some() != powered {
                            Cell::Full
                        } else {
                            Cell::Empty
                        }
                    }
                    Kind::Blueprint => block.map_or(Cell::Empty, Cell::Block),
                };
                let i = bp.index([x, y, z]);
                bp.cells[i] = cell;
            }
        }
    }
    bp.turned(table_turns(facing))
}

/// What the glue does for the architect this tick.
#[derive(Debug, Clone, PartialEq)]
pub enum Act {
    Idle,
    /// Still counting; show `Architect::progress`.
    Computing,
    /// Put this item in slot 1 and empty slot 0 (`createBpt`); the glue stores it in the library.
    Write(Blueprint),
}

/// The architect's state.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Architect {
    /// The marker box (min and max corners), once it is initialized.
    pub area: Option<([i32; 3], [i32; 3])>,
    /// The name typed in; empty keeps the blueprint's own.
    pub name: String,
    pub computing: bool,
    pub computing_time: u32,
}

impl Architect {
    /// Ticks counted so far, out of `COMPUTE_TICKS`.
    pub fn progress(&self) -> u32 {
        self.computing_time
    }

    /// `g` with `initializeComputing`. Starts only with a box and a blueprint-kind item in slot 0 (`input`, its kind)
    /// and slot 1 empty (`output_empty`); writes once the count is done and slot 1 is empty.
    pub fn tick(&mut self, input: Option<Kind>, output_empty: bool, around: &dyn Around) -> Act {
        if self.area.is_some() {
            if !self.computing {
                self.computing = input.is_some() && output_empty;
                self.computing_time = 0;
            } else if input.is_none() {
                self.computing = false;
                self.computing_time = 0;
            }
        }
        if !self.computing {
            return Act::Idle;
        }
        if self.computing_time < COMPUTE_TICKS {
            self.computing_time += 1;
            return Act::Computing;
        }
        let (Some(kind), Some(area)) = (input, self.area) else {
            return Act::Idle;
        };
        if !output_empty {
            return Act::Idle;
        }
        let mut bp = scan(around, area, around.facing(), kind);
        if !self.name.is_empty() {
            bp.name = self.name.clone();
        }
        self.computing = false;
        self.computing_time = 0;
        Act::Write(bp)
    }
}
