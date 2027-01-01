//! One 16×16 chunk tile: a column sample per block column.

use super::coords::CHUNK_SIZE;

/// Cells per chunk tile.
pub const TILE_CELLS: usize = (CHUNK_SIZE as usize) * (CHUNK_SIZE as usize);

/// Bytes one cell occupies inside a packed tile.
pub const CELL_BYTES: usize = 12;

/// Overlay kinds stacked over the base block.
pub const OVERLAY_NONE: u8 = 0;
pub const OVERLAY_WATER: u8 = 1;
pub const OVERLAY_LAVA: u8 = 2;
pub const OVERLAY_POWDER_SNOW: u8 = 3;
pub const OVERLAY_ICE: u8 = 4;
pub const OVERLAY_STAINED_GLASS: u8 = 5;
pub const OVERLAY_TINTED_GLASS: u8 = 6;

/// One stacked translucent overlay layer in a `.wfd` v4 tile column (bottom-to-top order).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OverlayLayer {
    /// Block-state palette index inside the owning region.
    pub state: u16,
    /// Overlay kind (`OVERLAY_WATER` ..= `OVERLAY_TINTED_GLASS`).
    pub kind: u8,
    /// Contiguous thickness in blocks (`1..=255`).
    pub depth: u8,
    /// Light level sampled directly above this overlay layer (`0..=15`).
    pub light: u8,
}

/// Maximum number of stacked translucent overlay layers stored per column.
pub const MAX_STACKED_OVERLAYS: usize = 8;

/// Helper that coalesces adjacent identical `(state, kind)` layers into compact runs.
#[cfg(test)]
#[derive(Clone, Debug, Default)]
pub struct OverlayBuilder {
    layers: Vec<OverlayLayer>,
}

#[cfg(test)]
impl OverlayBuilder {
    pub fn new() -> Self {
        Self { layers: Vec::new() }
    }

    pub fn push(&mut self, state: u16, kind: u8, light: u8) {
        if kind == OVERLAY_NONE {
            return;
        }
        if let Some(last) = self.layers.last_mut()
            && last.state == state
            && last.kind == kind
        {
            last.depth = last.depth.saturating_add(1);
            return;
        }
        if self.layers.len() < MAX_STACKED_OVERLAYS {
            self.layers.push(OverlayLayer {
                state,
                kind,
                depth: 1,
                light: light.min(15),
            });
        }
    }

    /// Return layers in bottom-to-top drawing order (reversed from top-down scanning).
    pub fn finish(mut self) -> Vec<OverlayLayer> {
        self.layers.reverse();
        self.layers
    }
}

/// The block is treated as glowing (emissive) when shading.
pub const FLAG_GLOWING: u8 = 1 << 0;
/// The cell was written by a cave layer scan.
pub const FLAG_CAVE: u8 = 1 << 1;
/// The cell has an undiscovered/unloaded surface (air placeholder).
pub const FLAG_UNKNOWN: u8 = 1 << 2;

/// One column sample.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cell {
    /// Index into the owning region's block-state palette (canonical names).
    pub state: u16,
    /// Index into the owning region's biome palette.
    pub biome: u16,
    /// Displayed top block Y (the fluid surface when an overlay is present).
    pub height: i16,
    /// Combined light at the sample (0..15), used for shading.
    pub light: u8,
    /// Block light at the sample (0..15), used by the light overlay.
    pub block_light: u8,
    /// Sky light at the sample (0..15), used by the light overlay.
    pub sky_light: u8,
    /// Overlay kind: none, water, lava or powder snow.
    pub overlay: u8,
    /// Fluid depth in blocks (1..255).
    pub depth: u8,
    /// Emissive / cave / unknown bits.
    pub flags: u8,
}

impl Cell {
    pub const UNKNOWN: Cell = Cell {
        state: 0,
        biome: 0,
        height: 0,
        light: 0,
        block_light: 0,
        sky_light: 0,
        overlay: OVERLAY_NONE,
        depth: 0,
        flags: FLAG_UNKNOWN,
    };

    pub fn new(state: u16, biome: u16, height: i16, light: u8) -> Self {
        Self {
            state,
            biome,
            height,
            light,
            block_light: light,
            sky_light: light,
            overlay: OVERLAY_NONE,
            depth: 0,
            flags: 0,
        }
    }

    pub fn with_overlay(mut self, overlay: u8, depth: u8) -> Self {
        self.overlay = overlay;
        self.depth = depth;
        self
    }

    pub fn with_block_light(mut self, block_light: u8) -> Self {
        self.block_light = block_light.min(15);
        self
    }

    pub fn with_sky_light(mut self, sky_light: u8) -> Self {
        self.sky_light = sky_light.min(15);
        self
    }

    pub fn glowing(self) -> bool {
        self.flags & FLAG_GLOWING != 0
    }

    pub fn cave(self) -> bool {
        self.flags & FLAG_CAVE != 0
    }

    pub fn unknown(self) -> bool {
        self.flags & FLAG_UNKNOWN != 0
    }

    pub fn encode(self, out: &mut [u8; CELL_BYTES]) {
        out[0..2].copy_from_slice(&self.state.to_le_bytes());
        out[2..4].copy_from_slice(&self.biome.to_le_bytes());
        out[4..6].copy_from_slice(&self.height.to_le_bytes());
        out[6] = self.light;
        out[7] = self.overlay;
        out[8] = self.depth;
        out[9] = self.flags;
        out[10] = self.block_light;
        out[11] = self.sky_light;
    }

    pub fn decode(bytes: &[u8; CELL_BYTES]) -> Self {
        Self {
            state: u16::from_le_bytes([bytes[0], bytes[1]]),
            biome: u16::from_le_bytes([bytes[2], bytes[3]]),
            height: i16::from_le_bytes([bytes[4], bytes[5]]),
            light: bytes[6],
            overlay: bytes[7],
            depth: bytes[8],
            flags: bytes[9],
            block_light: bytes[10],
            sky_light: bytes[11],
        }
    }
}

/// One chunk's 16×16 cells in `z * 16 + x` order, plus sparse stacked translucent overlays
/// (`.wfd` v4) and optional cave metadata persisted with the tile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tile {
    pub cells: Vec<Cell>,
    /// Sparse per-column stacked overlays (`cell_index -> bottom-to-top layers`).
    pub extra_overlays: std::collections::BTreeMap<u8, Vec<OverlayLayer>>,
    /// Cave `Top Y` written for this tile (when stored by `.wfd` v4).
    pub written_cave_start: i32,
    /// Cave depth written for this tile (when stored by `.wfd` v4).
    pub written_cave_depth: u8,
}

impl Default for Tile {
    fn default() -> Self {
        Self::new()
    }
}

impl Tile {
    pub fn new() -> Self {
        Self {
            cells: vec![Cell::default(); TILE_CELLS],
            extra_overlays: std::collections::BTreeMap::new(),
            written_cave_start: i32::MAX,
            written_cave_depth: 0,
        }
    }

    /// A tile whose cells are all marked unknown (not yet scanned).
    pub fn unknown() -> Self {
        Self {
            cells: vec![Cell::UNKNOWN; TILE_CELLS],
            extra_overlays: std::collections::BTreeMap::new(),
            written_cave_start: i32::MAX,
            written_cave_depth: 0,
        }
    }

    pub fn get(&self, x: usize, z: usize) -> Cell {
        self.cells[(z & 15) * 16 + (x & 15)]
    }

    pub fn set(&mut self, x: usize, z: usize, cell: Cell) {
        self.cells[(z & 15) * 16 + (x & 15)] = cell;
    }

    pub fn set_extra_overlays(&mut self, cell_idx: usize, layers: Vec<OverlayLayer>) {
        if cell_idx >= TILE_CELLS {
            return;
        }
        if layers.is_empty() {
            self.extra_overlays.remove(&(cell_idx as u8));
        } else {
            self.extra_overlays.insert(cell_idx as u8, layers);
        }
    }

    pub fn get_extra_overlays(&self, cell_idx: usize) -> Option<&[OverlayLayer]> {
        if cell_idx >= TILE_CELLS {
            return None;
        }
        self.extra_overlays
            .get(&(cell_idx as u8))
            .map(Vec::as_slice)
    }

    /// Legacy v3 tile encoding (fixed 3072 bytes).
    #[cfg(test)]
    pub fn encode(&self) -> Vec<u8> {
        let mut out = vec![0u8; TILE_CELLS * CELL_BYTES];
        for (i, cell) in self.cells.iter().enumerate() {
            let mut buf = [0u8; CELL_BYTES];
            cell.encode(&mut buf);
            out[i * CELL_BYTES..(i + 1) * CELL_BYTES].copy_from_slice(&buf);
        }
        out
    }

    /// v4 tile encoding: base 3072 bytes + `written_cave_start i32` + `written_cave_depth u8`
    /// + sparse stacked overlay table.
    pub fn encode_v4(&self) -> Vec<u8> {
        let base_len = TILE_CELLS * CELL_BYTES;
        let extra_bytes: usize = self
            .extra_overlays
            .values()
            .take(TILE_CELLS)
            .map(|layers| 2 + layers.len().min(MAX_STACKED_OVERLAYS) * 5)
            .sum();
        let mut out = Vec::with_capacity(base_len + 7 + extra_bytes);
        let mut buf = [0u8; CELL_BYTES];
        for cell in &self.cells {
            cell.encode(&mut buf);
            out.extend_from_slice(&buf);
        }
        out.extend_from_slice(&self.written_cave_start.to_le_bytes());
        out.push(self.written_cave_depth);
        let count = self.extra_overlays.len().min(TILE_CELLS) as u16;
        out.extend_from_slice(&count.to_le_bytes());
        for (&cell_idx, layers) in self.extra_overlays.iter().take(TILE_CELLS) {
            out.push(cell_idx);
            let n = layers.len().min(MAX_STACKED_OVERLAYS) as u8;
            out.push(n);
            for l in layers.iter().take(MAX_STACKED_OVERLAYS) {
                out.extend_from_slice(&l.state.to_le_bytes());
                out.push(l.kind);
                out.push(l.depth);
                out.push(l.light.min(15));
            }
        }
        out
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() != TILE_CELLS * CELL_BYTES {
            return Err(format!(
                "a tile is {} bytes, got {}",
                TILE_CELLS * CELL_BYTES,
                bytes.len()
            ));
        }
        let mut cells = Vec::with_capacity(TILE_CELLS);
        for chunk in bytes.as_chunks::<CELL_BYTES>().0 {
            let mut buf = [0u8; CELL_BYTES];
            buf.copy_from_slice(chunk);
            cells.push(Cell::decode(&buf));
        }
        Ok(Self {
            cells,
            extra_overlays: std::collections::BTreeMap::new(),
            written_cave_start: i32::MAX,
            written_cave_depth: 0,
        })
    }

    pub fn decode_v4(bytes: &[u8]) -> Result<Self, String> {
        let base_len = TILE_CELLS * CELL_BYTES;
        if bytes.len() < base_len + 7 {
            return Err(format!("truncated v4 tile: {} bytes", bytes.len()));
        }
        let mut tile = Self::decode(&bytes[..base_len])?;
        let mut pos = base_len;
        tile.written_cave_start =
            i32::from_le_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]]);
        pos += 4;
        tile.written_cave_depth = bytes[pos];
        pos += 1;
        let col_count = u16::from_le_bytes([bytes[pos], bytes[pos + 1]]) as usize;
        pos += 2;
        if col_count > TILE_CELLS {
            return Err(format!("invalid v4 overlay column count {col_count}"));
        }
        for _ in 0..col_count {
            if pos + 2 > bytes.len() {
                return Err("truncated v4 overlay header".to_owned());
            }
            let cell_idx = bytes[pos];
            let n = bytes[pos + 1] as usize;
            pos += 2;
            if n == 0 || n > MAX_STACKED_OVERLAYS || pos + n * 5 > bytes.len() {
                return Err("invalid/truncated v4 overlay entry".to_owned());
            }
            let mut layers = Vec::with_capacity(n);
            for _ in 0..n {
                let state = u16::from_le_bytes([bytes[pos], bytes[pos + 1]]);
                let kind = bytes[pos + 2];
                if kind == OVERLAY_NONE || kind > OVERLAY_TINTED_GLASS {
                    return Err(format!("invalid v4 overlay kind {kind}"));
                }
                let depth = bytes[pos + 3];
                let light = bytes[pos + 4].min(15);
                pos += 5;
                layers.push(OverlayLayer {
                    state,
                    kind,
                    depth,
                    light,
                });
            }
            tile.extra_overlays.insert(cell_idx, layers);
        }
        if pos != bytes.len() {
            return Err(format!(
                "trailing bytes in v4 tile: {} extra",
                bytes.len() - pos
            ));
        }
        Ok(tile)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_cells() {
        let mut tile = Tile::new();
        for z in 0..16 {
            for x in 0..16 {
                tile.set(
                    x,
                    z,
                    Cell::new(x as u16 + z as u16, 3, (z as i16) - 4, (x as u8) & 15)
                        .with_overlay(if x == 3 { OVERLAY_WATER } else { OVERLAY_NONE }, x as u8),
                );
            }
        }
        let bytes = tile.encode();
        let back = Tile::decode(&bytes).unwrap();
        assert_eq!(back, tile);
    }

    #[test]
    fn rejects_wrong_size() {
        assert!(Tile::decode(&[0u8; 10]).is_err());
    }

    #[test]
    fn flags_read() {
        let mut c = Cell::new(0, 0, 0, 0);
        assert!(!c.glowing() && !c.cave() && !c.unknown());
        c.flags = FLAG_GLOWING | FLAG_CAVE;
        assert!(c.glowing() && c.cave());
    }

    #[test]
    fn overlay_builder_coalesces_and_reverses_v4_round_trip() {
        let mut ob = OverlayBuilder::new();
        ob.push(5, OVERLAY_ICE, 14);
        ob.push(2, OVERLAY_WATER, 13);
        ob.push(2, OVERLAY_WATER, 10);
        ob.push(2, OVERLAY_WATER, 8);
        let layers = ob.finish();
        assert_eq!(layers.len(), 2);
        // Bottom-to-top: water (depth 3) then ice (depth 1).
        assert_eq!(layers[0].kind, OVERLAY_WATER);
        assert_eq!(layers[0].depth, 3);
        assert_eq!(layers[1].kind, OVERLAY_ICE);
        assert_eq!(layers[1].depth, 1);

        let mut tile = Tile::new();
        tile.written_cave_start = 42;
        tile.written_cave_depth = 28;
        tile.set_extra_overlays(17, layers.clone());
        let back = Tile::decode_v4(&tile.encode_v4()).unwrap();
        assert_eq!(back.written_cave_start, 42);
        assert_eq!(back.written_cave_depth, 28);
        assert_eq!(back.get_extra_overlays(17), Some(layers.as_slice()));
    }

    #[test]
    fn decode_v4_rejects_malformed_and_trailing_bytes() {
        let mut tile = Tile::new();
        tile.set_extra_overlays(
            3,
            vec![OverlayLayer {
                state: 1,
                kind: OVERLAY_WATER,
                depth: 2,
                light: 12,
            }],
        );
        let valid = tile.encode_v4();
        let base_len = TILE_CELLS * CELL_BYTES + 5; // + cave_start(4) + cave_depth(1)

        // Trailing extra byte is rejected.
        let mut trailing = valid.clone();
        trailing.push(0);
        assert!(Tile::decode_v4(&trailing).is_err());

        // n == 0 entry is rejected.
        let mut zero_n = valid[..base_len].to_vec();
        zero_n.extend_from_slice(&1u16.to_le_bytes()); // count = 1
        zero_n.push(0); // cell_idx = 0
        zero_n.push(0); // n = 0 (invalid)
        assert!(Tile::decode_v4(&zero_n).is_err());

        // Invalid kind == OVERLAY_NONE (0) is rejected.
        let mut bad_kind = valid.clone();
        bad_kind[base_len + 2 + 2 + 2] = OVERLAY_NONE;
        assert!(Tile::decode_v4(&bad_kind).is_err());
    }

    #[test]
    fn set_extra_overlays_clears_empty_and_ignores_oob() {
        let mut tile = Tile::new();
        tile.set_extra_overlays(
            5,
            vec![OverlayLayer {
                state: 2,
                kind: OVERLAY_WATER,
                depth: 1,
                light: 15,
            }],
        );
        assert!(tile.get_extra_overlays(5).is_some());
        tile.set_extra_overlays(5, Vec::new());
        assert!(tile.get_extra_overlays(5).is_none());
        tile.set_extra_overlays(TILE_CELLS + 10, Vec::new());
        assert!(tile.get_extra_overlays(TILE_CELLS + 10).is_none());
    }
}
