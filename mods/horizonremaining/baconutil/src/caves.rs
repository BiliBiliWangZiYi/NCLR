pub fn allowed(owns_world: bool, private_world: bool, same_dimension: bool) -> bool {
    owns_world && private_world && same_dimension
}

// Don't swap layers on every stair
pub fn band(y: i32, previous: Option<i32>) -> i32 {
    previous
        .filter(|old| (y - old).abs() <= 5)
        .unwrap_or_else(|| (y + 4).div_euclid(8) * 8)
}

// All 9 columns need a roof but the heights can differ
// Stop just below the ceiling
pub fn ceiling(y: i32, roofs: [Option<i32>; 9]) -> Option<i32> {
    if roofs.iter().any(Option::is_none) {
        return None;
    }
    Some(roofs[4]?.min(y + 4))
}

const DEPTH: i32 = 30;
const LAVA: u8 = 4;
const WATER: u8 = 12;

fn floor(top: i32, mut block: impl FnMut(i32) -> u8) -> Option<(i32, u8)> {
    // Skip the ceiling and take the first floor with room above it
    let mut air_blocks = 0;
    for y in (top - DEPTH..top).rev() {
        let color = block(y);
        if color == 0 {
            air_blocks += 1;
        } else if air_blocks >= 2 || (air_blocks > 0 && matches!(color, LAVA | WATER)) {
            return Some((y, color));
        } else {
            air_blocks = 0;
        }
    }
    None
}

pub fn scan(
    top: i32,
    mut block: impl FnMut(i32, i32, i32) -> u8,
    mut light: impl FnMut(i32, i32, i32) -> u8,
) -> [u8; 256] {
    let mut pixels = [1; 256];
    let mut north_heights = [None; 16];
    for z in 0..16 {
        for x in 0..16 {
            let spot = floor(top, |block_y| block(x, block_y, z));
            if let Some((floor_y, color)) = spot {
                let packed = light(x, floor_y + 1, z);
                let brightness = (packed & 15).max(packed >> 4);
                let slope =
                    north_heights[x as usize].map_or(0, |prev: i32| (floor_y - prev).signum());
                let shade = if color == LAVA {
                    3
                } else {
                    (1 + i32::from(brightness >= 6) + i32::from(brightness >= 12) + slope
                        - i32::from(top - floor_y > 12))
                    .clamp(0, 3) as u8
                };
                pixels[(z * 16 + x) as usize] = (color & 63) * 4 + shade;
            }
            north_heights[x as usize] = spot.map(|(floor_y, _)| floor_y);
        }
    }
    pixels
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layers() {
        assert_eq!(band(-13, None), -16);
        assert_eq!(band(-11, Some(-16)), -16);
        assert_eq!(band(-10, Some(-16)), -8);
    }

    #[test]
    fn roof_requires_all_columns() {
        let mut roofs = [Some(80); 9];
        assert_eq!(ceiling(10, roofs), Some(14));
        roofs[4] = Some(12);
        assert_eq!(ceiling(10, roofs), Some(12));
        roofs[8] = None;
        assert_eq!(ceiling(10, roofs), None);
    }

    #[test]
    fn stacked_passages() {
        let blocks = |y| match y {
            30..=31 | 36..=39 => 0,
            29 => 11,
            35 => 35,
            _ => 9,
        };
        assert_eq!(floor(32, blocks), Some((29, 11)));
        assert_eq!(floor(34, blocks), Some((29, 11)));
        assert_eq!(floor(40, blocks), Some((35, 35)));
        assert_eq!(floor(50, blocks), Some((35, 35)));
        assert_eq!(floor(66, blocks), None);
        assert_eq!(floor(42, |y| if y == 40 { 0 } else { 9 }), None);
        assert_eq!(floor(34, |y| if y <= 3 { 4 } else { 0 }), None);
    }

    #[test]
    fn lighting_and_lava() {
        let p = scan(
            50,
            |x, y, _| {
                if x == 0 {
                    9
                } else if y > 45 {
                    0
                } else if x == 1 {
                    4
                } else {
                    11
                }
            },
            |x, _, _| if x == 2 { 0 } else { 14 },
        );
        assert_eq!(&p[..4], &[1, 19, 45, 47]);
    }
}
