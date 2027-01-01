//! Facades: which blocks a facade can copy, what one costs, and the facade state on a pipe's six faces.
//! Rules from `ItemFacade#initialize`/`onItemUseFirst` and `TileGenericPipe#addFacade`/`hasFacade`/`dropFacade`;
//! boxes from `BlockGenericPipe` (collision) and `PipeWorldRenderer#pipeFacadeRenderer` (drawing).

use rekkit_core::side::Direction;
use serde::{Deserialize, Serialize};

/// What the glue knows of a block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Look<'a> {
    /// Modern block id, e.g. `minecraft:stone`.
    pub id: &'a str,
    /// `isOpaqueCube()` and `renderAsNormalBlock()` both true (`ItemFacade#initialize`, `b.c()` and `b.b()`).
    pub full_cube: bool,
    /// `hasTileEntity(0)`.
    pub tile_entity: bool,
    /// The block has an item form, so `new ItemStack(block, 1)` is a real stack.
    pub has_item: bool,
}

/// Blocks left out by `ItemFacade#initialize`: 7 bedrock, 18 leaves, 19 sponge (95, the locked chest, is gone).
fn excluded(id: &str) -> bool {
    matches!(id, "minecraft:bedrock" | "minecraft:sponge") || id.ends_with("leaves")
}

/// Whether a block gets a facade (`ItemFacade#initialize`).
pub fn is_facade(look: &Look<'_>) -> bool {
    // `b.cm == 20`: glass is let in by name, whatever its flags.
    if look.id == "minecraft:glass" {
        return true;
    }
    look.full_cube && !look.tile_entity && look.has_item && !excluded(look.id)
}

/// Facade state on a pipe: the block id on each face, `None` where there is no facade
/// (`TileGenericPipe.facadeBlocks`, where 0 means none).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Facades {
    sides: [Option<String>; 6],
}

impl Facades {
    /// Puts a facade on `side` (`addFacade`): Err if it is there already, else the block of the one it replaces.
    #[allow(clippy::result_unit_err)]
    pub fn add(&mut self, side: Direction, block: &str) -> Result<Option<String>, ()> {
        let slot = &mut self.sides[side as usize];
        if slot.as_deref() == Some(block) {
            return Err(());
        }
        Ok(slot.replace(block.to_string()))
    }

    /// Takes the facade off `side` (`dropFacade`), returning its block id to drop as an item.
    pub fn remove(&mut self, side: Direction) -> Option<String> {
        self.sides[side as usize].take()
    }

    /// The block id on `side`, if a facade is there.
    pub fn block(&self, side: Direction) -> Option<&str> {
        self.sides[side as usize].as_deref()
    }

    /// One item per facade, in side order, for `dropFacade` and `breakBlock`.
    pub fn drops(&self) -> Vec<String> {
        self.sides.iter().flatten().cloned().collect()
    }
}

/// Facade thickness in blocks (`PipeWorldRenderer.facadeThickness`, `BlockGenericPipe`).
const THICKNESS: f32 = 0.0625;
/// The arm hole on a joined face: 0.25..0.75 on both axes across the face (`pipeFacadeRenderer` zeroState).
const HOLE_LO: f32 = 0.25;
const HOLE_HI: f32 = 0.75;

/// The face's normal axis (0 x, 1 y, 2 z) and whether the face is on the far (max) side.
fn axis(side: Direction) -> (usize, bool) {
    match side {
        Direction::Down => (1, false),
        Direction::Up => (1, true),
        Direction::North => (2, false),
        Direction::South => (2, true),
        Direction::West => (0, false),
        Direction::East => (0, true),
    }
}

/// Sets one axis's range on a box.
fn cut(mut b: [f32; 6], axis: usize, lo: f32, hi: f32) -> [f32; 6] {
    b[axis] = lo;
    b[axis + 3] = hi;
    b
}

/// The facade plate on `side`, [min x, min y, min z, max x, max y, max z] in blocks.
pub fn plate(side: Direction) -> [f32; 6] {
    let (n, far) = axis(side);
    let b = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    if far {
        cut(b, n, 1.0 - THICKNESS, 1.0)
    } else {
        cut(b, n, 0.0, THICKNESS)
    }
}

/// The boxes drawn for a facade on `side`. Joined: a plate with a 0.25..0.75 hole, as four strips
/// (`pipeFacadeRenderer`, first loop). Not joined: the plate and a 0.5-wide stub to the core, drawn with
/// the pipe-facade sprite (`pipeFacadeRenderer`, second loop, texture 125).
pub fn pieces(side: Direction, joined: bool) -> Vec<[f32; 6]> {
    let p = plate(side);
    if !joined {
        let (n, far) = axis(side);
        let stub = if far {
            cut(
                [HOLE_LO, HOLE_LO, HOLE_LO, HOLE_HI, HOLE_HI, HOLE_HI],
                n,
                HOLE_HI,
                1.0 - THICKNESS,
            )
        } else {
            cut(
                [HOLE_LO, HOLE_LO, HOLE_LO, HOLE_HI, HOLE_HI, HOLE_HI],
                n,
                THICKNESS,
                HOLE_LO,
            )
        };
        return vec![p, stub];
    }
    let (n, _) = axis(side);
    let (u, v) = match n {
        0 => (1, 2),
        1 => (0, 2),
        _ => (0, 1),
    };
    let mid = cut(p, u, HOLE_LO, HOLE_HI);
    vec![
        cut(p, u, 0.0, HOLE_LO),
        cut(p, u, HOLE_HI, 1.0),
        cut(mid, v, 0.0, HOLE_LO),
        cut(mid, v, HOLE_HI, 1.0),
    ]
}
