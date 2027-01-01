//! Pipe boxes in pixels of a 16-pixel block (`BlockGenericPipe:52-180`): the centre box and an arm to each
//! joined face, plus the facade plate. Boxes are `[x0, y0, z0, x1, y1, z1]`.

use rekkit_core::side::Direction;

/// The centre box, 4/16..12/16 on every axis.
const CENTRE: [f32; 6] = [4.0, 4.0, 4.0, 12.0, 12.0, 12.0];

/// The centre box and one arm per joined face; bit `i` of `joined` is `Direction::ALL[i]`.
pub fn boxes(joined: u8) -> Vec<[f32; 6]> {
    let mut out = vec![CENTRE];
    for (bit, side) in Direction::ALL.into_iter().enumerate() {
        if (joined & (1 << bit)) != 0 {
            out.push(arm(side));
        }
    }
    out
}

/// The part of the arm between the centre box and the face on `side`.
fn arm(side: Direction) -> [f32; 6] {
    match side {
        Direction::Down => [4.0, 0.0, 4.0, 12.0, 4.0, 12.0],
        Direction::Up => [4.0, 12.0, 4.0, 12.0, 16.0, 12.0],
        Direction::North => [4.0, 4.0, 0.0, 12.0, 12.0, 4.0],
        Direction::South => [4.0, 4.0, 12.0, 12.0, 12.0, 16.0],
        Direction::West => [0.0, 4.0, 4.0, 4.0, 12.0, 12.0],
        Direction::East => [12.0, 4.0, 4.0, 16.0, 12.0, 12.0],
    }
}

/// The facade plate on `side`: 1/16 thick, over the whole face.
pub fn facade(side: Direction) -> [f32; 6] {
    match side {
        Direction::Down => [0.0, 0.0, 0.0, 16.0, 1.0, 16.0],
        Direction::Up => [0.0, 15.0, 0.0, 16.0, 16.0, 16.0],
        Direction::North => [0.0, 0.0, 0.0, 16.0, 16.0, 1.0],
        Direction::South => [0.0, 0.0, 15.0, 16.0, 16.0, 16.0],
        Direction::West => [0.0, 0.0, 0.0, 1.0, 16.0, 16.0],
        Direction::East => [15.0, 0.0, 0.0, 16.0, 16.0, 16.0],
    }
}
