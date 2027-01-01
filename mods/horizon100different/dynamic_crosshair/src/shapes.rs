// SPDX-License-Identifier: LGPL-3.0-only
// The shapes are those of Dynamic Crosshair by Crendgrim (LGPL-3.0-only), written out as pixels.

//! Which pixels a crosshair is made of, on vanilla's 15 by 15 grid.

use crate::rules::{Act, Cross};

type Shape = [&'static str; 15];

const E: &str = "...............";

/// The game's own cross, for when it is only drawn bigger.
const PLUS: Shape = [
    E, E, E,
    ".......#.......",
    ".......#.......",
    ".......#.......",
    ".......#.......",
    "...#########...",
    ".......#.......",
    ".......#.......",
    ".......#.......",
    ".......#.......",
    E, E, E,
];

const CROSS_OPEN: Shape = [
    E, E, E,
    ".......#.......",
    ".......#.......",
    ".......#.......",
    E,
    "...###...###...",
    E,
    ".......#.......",
    ".......#.......",
    ".......#.......",
    E, E, E,
];

const CROSS_OPEN_DIAGONAL: Shape = [
    E, E, E,
    "...#.......#...",
    "....#.....#....",
    ".....#...#.....",
    E, E, E,
    ".....#...#.....",
    "....#.....#....",
    "...#.......#...",
    E, E, E,
];

const CROSS_DIAGONAL_SMALL: Shape = [
    E, E, E, E, E,
    ".....#...#.....",
    "......#.#......",
    ".......#.......",
    "......#.#......",
    ".....#...#.....",
    E, E, E, E, E,
];

const DOT: Shape = [E, E, E, E, E, E, E, ".......#.......", E, E, E, E, E, E, E];

const SQUARE: Shape = [
    E, E, E,
    "...#########...",
    "...#.......#...",
    "...#.......#...",
    "...#.......#...",
    "...#.......#...",
    "...#.......#...",
    "...#.......#...",
    "...#.......#...",
    "...#########...",
    E, E, E,
];

const DIAMOND: Shape = [
    E, E,
    ".......#.......",
    "......#.#......",
    ".....#...#.....",
    "....#.....#....",
    "...#.......#...",
    "..#.........#..",
    "...#.......#...",
    "....#.....#....",
    ".....#...#.....",
    "......#.#......",
    ".......#.......",
    E, E,
];

const CIRCLE_LARGE: Shape = [
    ".....#####.....",
    "...##.....##...",
    "..#.........#..",
    ".#...........#.",
    ".#...........#.",
    "#.............#",
    "#.............#",
    "#.............#",
    "#.............#",
    "#.............#",
    ".#...........#.",
    ".#...........#.",
    "..#.........#..",
    "...##.....##...",
    ".....#####.....",
];

const BRACKETS: Shape = [
    "####.......####",
    "#.............#",
    "#.............#",
    "#.............#",
    E, E, E, E, E, E, E,
    "#.............#",
    "#.............#",
    "#.............#",
    "####.......####",
];

const BRACKETS_ROUND: Shape = [
    "..##.......##..",
    ".#...........#.",
    "#.............#",
    "#.............#",
    E, E, E, E, E, E, E,
    "#.............#",
    "#.............#",
    ".#...........#.",
    "..##.......##..",
];

const BRACKETS_BOTTOM: Shape = [
    E, E, E, E, E, E, E, E, E, E, E,
    "#.............#",
    "#.............#",
    "#.............#",
    "####.......####",
];

/// Where a grid drawn `size` times as big starts, on the axis where vanilla's starts at `start`:
/// the middle pixel stays over vanilla's middle pixel.
pub fn origin(start: i32, size: i32) -> i32 {
    start + 7 - 7 * size - (size - 1) / 2
}

/// The game's own cross as a picture.
pub fn plain() -> Picture {
    Picture { inverted: pixels(&PLUS).collect(), coloured: Vec::new() }
}

const GREEN: u32 = 0xFF00_FF00;
const RED: u32 = 0xFFFF_0000;

/// A crosshair ready to draw.
#[derive(Debug, Default, PartialEq)]
pub struct Picture {
    /// Pixels that invert what is under them, each once.
    pub inverted: Vec<(i32, i32)>,
    /// Pixels in a colour of their own, over the rest.
    pub coloured: Vec<(i32, i32, u32)>,
}

fn pixels(shape: &Shape) -> impl Iterator<Item = (i32, i32)> + '_ {
    shape.iter().enumerate().flat_map(|(y, row)| {
        row.bytes()
            .enumerate()
            .filter(|(_, b)| *b == b'#')
            .map(move |(x, _)| (x as i32, y as i32))
    })
}

fn middle(act: Act) -> &'static Shape {
    match act {
        Act::TargetEntity => &CROSS_OPEN_DIAGONAL,
        Act::Tool | Act::CorrectTool | Act::IncorrectTool => &SQUARE,
        _ => &CROSS_OPEN,
    }
}

/// The shape for the second action, and whether it may share the screen with the middle one.
fn around(act: Act) -> Option<(&'static Shape, bool)> {
    match act {
        Act::UseItem => Some((&BRACKETS_ROUND, true)),
        Act::Interact => Some((&BRACKETS, true)),
        Act::Shield => Some((&BRACKETS_BOTTOM, true)),
        Act::Throw => Some((&CIRCLE_LARGE, true)),
        Act::Place => Some((&DIAMOND, false)),
        Act::Ranged => Some((&CROSS_OPEN_DIAGONAL, false)),
        _ => None,
    }
}

pub fn picture(cross: Cross, mark_tool: bool) -> Picture {
    let around = around(cross.secondary);
    let mut shapes: Vec<&Shape> = Vec::new();
    if around.is_none_or(|(_, shares)| shares) {
        shapes.push(middle(cross.primary));
    }
    if let Some((shape, _)) = around {
        shapes.push(shape);
    }
    let mut out = Picture::default();
    for shape in shapes {
        for at in pixels(shape) {
            // Two shapes over one pixel would invert it back.
            if !out.inverted.contains(&at) {
                out.inverted.push(at);
            }
        }
    }
    if mark_tool {
        let mark = match cross.primary {
            Act::CorrectTool => Some((&DOT, GREEN)),
            Act::IncorrectTool => Some((&CROSS_DIAGONAL_SMALL, RED)),
            _ => None,
        };
        if let Some((shape, colour)) = mark {
            out.coloured = pixels(shape).map(|(x, y)| (x, y, colour)).collect();
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cross(primary: Act, secondary: Act) -> Cross {
        Cross { primary, secondary }
    }

    fn all() -> Vec<&'static Shape> {
        vec![
            &PLUS, &CROSS_OPEN, &CROSS_OPEN_DIAGONAL, &CROSS_DIAGONAL_SMALL, &DOT, &SQUARE, &DIAMOND,
            &CIRCLE_LARGE, &BRACKETS, &BRACKETS_ROUND, &BRACKETS_BOTTOM,
        ]
    }

    #[test]
    fn every_shape_is_15_wide() {
        for shape in all() {
            for row in shape {
                assert_eq!(row.len(), 15, "{row}");
            }
        }
    }

    #[test]
    fn every_shape_is_mirror_symmetric() {
        for shape in all() {
            let set: Vec<_> = pixels(shape).collect();
            for &(x, y) in &set {
                assert!(set.contains(&(14 - x, y)));
            }
        }
    }

    #[test]
    fn size_one_is_where_vanilla_draws() {
        assert_eq!(origin(100, 1), 100);
    }

    #[test]
    fn every_size_stays_centred() {
        for size in 1..=4 {
            let middle = origin(100, size) + 7 * size;
            assert!(middle <= 107 && 107 < middle + size, "size {size}");
        }
    }

    #[test]
    fn the_plain_cross_is_vanillas() {
        let p = plain();
        assert_eq!(p.inverted.len(), 17);
        assert!(p.inverted.contains(&(7, 7)));
    }

    #[test]
    fn a_block_is_the_open_cross() {
        let p = picture(cross(Act::TargetBlock, Act::Empty), true);
        assert_eq!(p.inverted, pixels(&CROSS_OPEN).collect::<Vec<_>>());
        assert!(p.coloured.is_empty());
    }

    #[test]
    fn a_mob_is_the_diagonal_cross() {
        let p = picture(cross(Act::TargetEntity, Act::Empty), true);
        assert_eq!(p.inverted, pixels(&CROSS_OPEN_DIAGONAL).collect::<Vec<_>>());
    }

    #[test]
    fn a_chest_has_brackets_round_the_cross() {
        let p = picture(cross(Act::TargetBlock, Act::Interact), true);
        assert!(p.inverted.contains(&(0, 0)));
        assert!(p.inverted.contains(&(7, 3)));
    }

    #[test]
    fn placing_is_the_diamond_alone() {
        let p = picture(cross(Act::TargetBlock, Act::Place), true);
        assert_eq!(p.inverted, pixels(&DIAMOND).collect::<Vec<_>>());
    }

    #[test]
    fn the_tool_marks() {
        let right = picture(cross(Act::CorrectTool, Act::Empty), true);
        assert_eq!(right.coloured, vec![(7, 7, GREEN)]);
        let wrong = picture(cross(Act::IncorrectTool, Act::Empty), true);
        assert!(wrong.coloured.iter().all(|p| p.2 == RED));
        assert_eq!(wrong.coloured.len(), 9);
        assert!(picture(cross(Act::IncorrectTool, Act::Empty), false).coloured.is_empty());
    }

    #[test]
    fn no_pixel_is_inverted_twice() {
        use Act::*;
        for a in [Empty, TargetBlock, TargetEntity, Melee, Tool, CorrectTool, IncorrectTool] {
            for b in [Empty, UseItem, Throw, Place, Interact, Ranged, Shield] {
                let p = picture(cross(a, b), true);
                for (i, at) in p.inverted.iter().enumerate() {
                    assert!(!p.inverted[i + 1..].contains(at));
                }
            }
        }
    }
}
