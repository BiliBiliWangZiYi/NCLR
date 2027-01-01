//! Block / chunk / region coordinate conversions.

/// Blocks per chunk side.
pub const CHUNK_SIZE: i32 = 16;
/// Chunks per region side (32 × 32 chunks = 512 × 512 blocks).
pub const REGION_CHUNKS: i32 = 32;

/// The chunk coordinate holding block `b`.
pub fn chunk_of(b: i32) -> i32 {
    b >> 4
}

/// The region coordinate holding chunk `c`.
pub fn region_of_chunk(c: i32) -> i32 {
    c >> 5
}

/// The chunk's local index inside its region, `0..32`.
pub fn local_chunk(c: i32) -> i32 {
    c & 31
}

/// The storage key of a cave layer: exact top Ys share one layer per 16 blocks
/// (`top_y >> 4`); the surface and full-cave keys stay as they are.
pub fn cave_layer_key(layer: i32) -> i32 {
    if layer == i32::MAX || layer == i32::MIN {
        layer
    } else {
        layer >> 4
    }
}

/// Where a map sample lives: a cave layer key (`i32::MAX` surface, `i32::MIN` full cave, else the
/// cave top Y) and a region coordinate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RegionKey {
    pub layer: i32,
    pub x: i32,
    pub z: i32,
}

impl RegionKey {
    pub fn new(layer: i32, x: i32, z: i32) -> Self {
        Self { layer, x, z }
    }
}

/// A chunk's local slot inside its region file, `0..1024`, in z-major order.
pub fn chunk_slot(local_x: i32, local_z: i32) -> u16 {
    (local_z as u16) * (REGION_CHUNKS as u16) + local_x as u16
}

/// The local `(x, z)` chunk coordinates of a region slot.
pub fn slot_local(slot: u16) -> (i32, i32) {
    let s = slot as i32;
    let lx = s % REGION_CHUNKS;
    let lz = s / REGION_CHUNKS;
    (lx, lz)
}

/// Whether a block belongs to the region `(rx, rz)` and which local chunk cell it is.
pub fn block_in_region(layer: i32, bx: i32, bz: i32) -> (RegionKey, u16, usize) {
    let cx = bx >> 4;
    let cz = bz >> 4;
    let rx = cx >> 5;
    let rz = cz >> 5;
    let slot = (((cz & 31) << 5) | (cx & 31)) as u16;
    let cell = (((bz & 15) << 4) | (bx & 15)) as usize;
    (RegionKey::new(layer, rx, rz), slot, cell)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn negative_coordinates_floor() {
        assert_eq!(chunk_of(-1), -1);
        assert_eq!(chunk_of(-16), -1);
        assert_eq!(chunk_of(-17), -2);
        assert_eq!(region_of_chunk(-1), -1);
        assert_eq!(local_chunk(-1), 31);
        assert_eq!(chunk_of(16), 1);
        assert_eq!(local_chunk(32), 0);
    }

    #[test]
    fn slots_round_trip() {
        for lz in 0..REGION_CHUNKS {
            for lx in 0..REGION_CHUNKS {
                let s = chunk_slot(lx, lz);
                assert_eq!(slot_local(s), (lx, lz));
            }
        }
    }

    #[test]
    fn block_maps_to_region_slot_and_cell() {
        let (key, slot, cell) = block_in_region(i32::MAX, -1, 511);
        assert_eq!(key, RegionKey::new(i32::MAX, -1, 0));
        // chunk (-1, 31) → local chunk (31, 31) → slot 31*32 + 31 = 1023
        assert_eq!(slot, 1023);
        // block (-1, 511) → local cell (15, 15) → 255
        assert_eq!(cell, 255);
    }
}
