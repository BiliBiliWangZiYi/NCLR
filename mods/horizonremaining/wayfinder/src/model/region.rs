//! One 512×512-block region file: sparse chunk tiles plus block-state and biome palettes.
//!
//! Binary layout (little endian):
//! `magic "WFDR" | version u16 | block palette | biome palette | tile count u16 | tiles`
//! where a palette is `count u16` then `count` length-prefixed UTF-8 strings (`len u16`), and a tile
//! is `slot u16 | compressed length u32 | LZ4 block` (a 256-cell tile, size-prepended).

use std::collections::{BTreeMap, HashMap};
use std::fmt;

use lz4_flex::block::{compress_prepend_size, decompress_into, uncompressed_size};

use super::coords::REGION_CHUNKS;
use super::tile::{CELL_BYTES, MAX_STACKED_OVERLAYS, TILE_CELLS, Tile};

pub const REGION_MAGIC: [u8; 4] = *b"WFDR";
pub const REGION_VERSION_LEGACY: u16 = 3;
pub const REGION_VERSION: u16 = 4;
/// 32 × 32 chunks.
pub const MAX_REGION_TILES: usize = (REGION_CHUNKS as usize) * (REGION_CHUNKS as usize);
/// A tile decompresses to 256 cells of 12 bytes.
pub const TILE_RAW_BYTES: usize = TILE_CELLS * CELL_BYTES;
/// Largest valid v4 tile: base cells + cave header + full overlay table.
pub const TILE_V4_MAX_BYTES: usize =
    TILE_RAW_BYTES + 7 + TILE_CELLS * (2 + MAX_STACKED_OVERLAYS * 5);
const MAX_PALETTE: usize = u16::MAX as usize;
const MAX_NAME_BYTES: usize = 4096;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegionError {
    BadMagic,
    UnsupportedVersion(u16),
    Truncated,
    TooLarge,
    BadUtf8,
    BadTileSize(usize),
    Decompress(String),
    StateOutOfPalette,
    BiomeOutOfPalette,
    InvalidSlot(u16),
}

impl fmt::Display for RegionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadMagic => f.write_str("not a Wayfinder region file"),
            Self::UnsupportedVersion(v) => write!(f, "unsupported region version {v}"),
            Self::Truncated => f.write_str("truncated region file"),
            Self::TooLarge => f.write_str("region file field exceeds its limit"),
            Self::BadUtf8 => f.write_str("region palette is not valid UTF-8"),
            Self::BadTileSize(n) => write!(f, "tile decompressed to {n} bytes"),
            Self::Decompress(e) => write!(f, "tile decompression failed: {e}"),
            Self::StateOutOfPalette => {
                f.write_str("tile references a block state outside its palette")
            }
            Self::BiomeOutOfPalette => f.write_str("tile references a biome outside its palette"),
            Self::InvalidSlot(s) => write!(f, "invalid chunk slot {s}"),
        }
    }
}

impl std::error::Error for RegionError {}

/// One tile's decoded cells plus its last encoded (LZ4) form, so flushing a region only
/// re-compresses the tiles that changed since the previous save.
#[derive(Clone, Debug)]
struct TileEntry {
    tile: Tile,
    packed: Option<Vec<u8>>,
}

/// A region's tiles and the palettes their cells index.
#[derive(Clone, Debug, Default)]
pub struct RegionData {
    block_palette: Vec<String>,
    biome_palette: Vec<String>,
    block_index: HashMap<String, u16>,
    biome_index: HashMap<String, u16>,
    tiles: BTreeMap<u16, TileEntry>,
    /// In-memory revision, assigned by [`MapStore`](crate::store::MapStore) whenever the
    /// contents change; baked map tiles compare it to know when to recompose.
    version: u64,
}

impl RegionData {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn set_version(&mut self, version: u64) {
        self.version = version;
    }

    pub fn block_palette(&self) -> &[String] {
        &self.block_palette
    }

    pub fn biome_palette(&self) -> &[String] {
        &self.biome_palette
    }

    pub fn tile(&self, slot: u16) -> Option<&Tile> {
        self.tiles.get(&slot).map(|entry| &entry.tile)
    }

    #[cfg(test)]
    pub fn tile_mut(&mut self, slot: u16) -> Option<&mut Tile> {
        self.tiles.get_mut(&slot).map(|entry| {
            entry.packed = None;
            &mut entry.tile
        })
    }

    pub fn set_tile(&mut self, slot: u16, tile: Tile) {
        self.tiles.insert(slot, TileEntry { tile, packed: None });
    }

    #[cfg(test)]
    pub fn tile_count(&self) -> usize {
        self.tiles.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tiles.is_empty() && self.block_palette.is_empty() && self.biome_palette.is_empty()
    }

    /// Intern a canonical block-state string, returning its palette index.
    pub fn intern_block(&mut self, name: &str) -> u16 {
        if let Some(id) = self.block_index.get(name) {
            return *id;
        }
        if self.block_palette.len() >= MAX_PALETTE {
            return (self.block_palette.len() - 1) as u16;
        }
        let id = self.block_palette.len() as u16;
        self.block_palette.push(name.to_owned());
        self.block_index.insert(name.to_owned(), id);
        id
    }

    /// Intern a biome id, returning its palette index.
    pub fn intern_biome(&mut self, name: &str) -> u16 {
        if let Some(id) = self.biome_index.get(name) {
            return *id;
        }
        if self.biome_palette.len() >= MAX_PALETTE {
            return (self.biome_palette.len() - 1) as u16;
        }
        let id = self.biome_palette.len() as u16;
        self.biome_palette.push(name.to_owned());
        self.biome_index.insert(name.to_owned(), id);
        id
    }

    pub fn encode(&mut self) -> Vec<u8> {
        let est_palette: usize = 4
            + self
                .block_palette
                .iter()
                .map(|s| 2 + s.len().min(MAX_NAME_BYTES))
                .sum::<usize>()
            + self
                .biome_palette
                .iter()
                .map(|s| 2 + s.len().min(MAX_NAME_BYTES))
                .sum::<usize>();
        let est_tiles: usize = self
            .tiles
            .values()
            .map(|e| 6 + e.packed.as_ref().map_or(1024, Vec::len))
            .sum();
        let mut out = Vec::with_capacity(8 + est_palette + est_tiles);
        out.extend_from_slice(&REGION_MAGIC);
        out.extend_from_slice(&REGION_VERSION.to_le_bytes());
        write_palette(&mut out, &self.block_palette);
        write_palette(&mut out, &self.biome_palette);
        out.extend_from_slice(&(self.tiles.len() as u16).to_le_bytes());
        for (slot, entry) in &mut self.tiles {
            if entry.packed.is_none() {
                entry.packed = Some(compress_prepend_size(&entry.tile.encode_v4()));
            }
            let packed = entry.packed.as_ref().expect("just compressed");
            out.extend_from_slice(&slot.to_le_bytes());
            out.extend_from_slice(&(packed.len() as u32).to_le_bytes());
            out.extend_from_slice(packed);
        }
        out
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, RegionError> {
        let mut r = ByteReader::new(bytes);
        if r.take(4)? != REGION_MAGIC {
            return Err(RegionError::BadMagic);
        }
        let version = r.u16()?;
        if version != REGION_VERSION && version != REGION_VERSION_LEGACY {
            return Err(RegionError::UnsupportedVersion(version));
        }
        let block_palette = read_palette(&mut r)?;
        let biome_palette = read_palette(&mut r)?;
        let count = r.u16()? as usize;
        if count > MAX_REGION_TILES {
            return Err(RegionError::TooLarge);
        }
        let mut region = RegionData::new();
        for (i, name) in block_palette.iter().enumerate() {
            region.block_index.insert(name.clone(), i as u16);
        }
        for (i, name) in biome_palette.iter().enumerate() {
            region.biome_index.insert(name.clone(), i as u16);
        }
        region.block_palette = block_palette;
        region.biome_palette = biome_palette;
        for _ in 0..count {
            let slot = r.u16()?;
            if slot as usize >= MAX_REGION_TILES {
                return Err(RegionError::InvalidSlot(slot));
            }
            let len = r.u32()? as usize;
            if len > r.remaining() || len > 1 << 24 {
                return Err(if len > 1 << 24 {
                    RegionError::TooLarge
                } else {
                    RegionError::Truncated
                });
            }
            let packed = r.take(len)?;
            let (declared, body) =
                uncompressed_size(packed).map_err(|e| RegionError::Decompress(e.to_string()))?;
            let limit = if version == REGION_VERSION {
                TILE_V4_MAX_BYTES
            } else {
                TILE_RAW_BYTES
            };
            if declared > limit {
                return Err(RegionError::TooLarge);
            }
            if version == REGION_VERSION_LEGACY && declared != TILE_RAW_BYTES {
                return Err(RegionError::BadTileSize(declared));
            }
            let mut raw = vec![0u8; declared];
            let written = decompress_into(body, &mut raw)
                .map_err(|e| RegionError::Decompress(e.to_string()))?;
            raw.truncate(written);
            let raw = raw;
            let tile = if version == REGION_VERSION {
                Tile::decode_v4(&raw).map_err(|_| RegionError::BadTileSize(raw.len()))?
            } else {
                if raw.len() != TILE_RAW_BYTES {
                    return Err(RegionError::BadTileSize(raw.len()));
                }
                Tile::decode(&raw).map_err(|_| RegionError::BadTileSize(raw.len()))?
            };
            let blocks = region.block_palette.len();
            let biomes = region.biome_palette.len();
            for cell in &tile.cells {
                if cell.unknown() {
                    continue;
                }
                if blocks == 0 || cell.state as usize >= blocks {
                    return Err(RegionError::StateOutOfPalette);
                }
                if biomes != 0 && cell.biome as usize >= biomes {
                    return Err(RegionError::BiomeOutOfPalette);
                }
            }
            for layers in tile.extra_overlays.values() {
                for l in layers {
                    if blocks == 0 || l.state as usize >= blocks {
                        return Err(RegionError::StateOutOfPalette);
                    }
                }
            }
            region.tiles.insert(
                slot,
                TileEntry {
                    tile,
                    // Only reuse compressed bytes when already in the current v4 format;
                    // legacy v3 tiles must be re-encoded as v4 on next save.
                    packed: (version == REGION_VERSION).then(|| packed.to_vec()),
                },
            );
        }
        Ok(region)
    }
}

fn write_palette(out: &mut Vec<u8>, palette: &[String]) {
    out.extend_from_slice(&(palette.len().min(MAX_PALETTE) as u16).to_le_bytes());
    for name in palette.iter().take(MAX_PALETTE) {
        let mut len = name.len().min(MAX_NAME_BYTES);
        while len > 0 && !name.is_char_boundary(len) {
            len -= 1;
        }
        out.extend_from_slice(&(len as u16).to_le_bytes());
        out.extend_from_slice(&name.as_bytes()[..len]);
    }
}

fn read_palette(r: &mut ByteReader<'_>) -> Result<Vec<String>, RegionError> {
    let count = r.u16()? as usize;
    if count > MAX_PALETTE {
        return Err(RegionError::TooLarge);
    }
    let mut palette = Vec::with_capacity(count.min(r.remaining() / 2));
    for _ in 0..count {
        let len = r.u16()? as usize;
        if len > MAX_NAME_BYTES {
            return Err(RegionError::TooLarge);
        }
        let bytes = r.take(len)?;
        let name = std::str::from_utf8(bytes).map_err(|_| RegionError::BadUtf8)?;
        palette.push(name.to_owned());
    }
    Ok(palette)
}

struct ByteReader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> ByteReader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    fn remaining(&self) -> usize {
        self.bytes.len().saturating_sub(self.pos)
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], RegionError> {
        if n > self.remaining() {
            return Err(RegionError::Truncated);
        }
        let out = &self.bytes[self.pos..self.pos + n];
        self.pos += n;
        Ok(out)
    }

    fn u16(&mut self) -> Result<u16, RegionError> {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    fn u32(&mut self) -> Result<u32, RegionError> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tile::{Cell, OVERLAY_WATER};

    fn sample_region() -> RegionData {
        let mut region = RegionData::new();
        let stone = region.intern_block("minecraft:stone");
        let grass = region.intern_block("minecraft:grass_block");
        let water = region.intern_block("minecraft:water[level=0]");
        let plains = region.intern_biome("minecraft:plains");
        let mut tile = Tile::new();
        for z in 0..16 {
            for x in 0..16 {
                let state = if x < 8 {
                    stone
                } else if x < 12 {
                    grass
                } else {
                    water
                };
                let cell = Cell::new(state, plains, 64 + (x as i16), 15)
                    .with_overlay(if state == water { OVERLAY_WATER } else { 0 }, 3);
                tile.set(x, z, cell);
            }
        }
        region.set_tile(0, tile.clone());
        region.set_tile(1023, tile);
        region
    }

    #[test]
    fn round_trip_region() {
        let mut region = sample_region();
        let bytes = region.encode();
        let mut back = RegionData::decode(&bytes).unwrap();
        assert_eq!(back.block_palette(), region.block_palette());
        assert_eq!(back.biome_palette(), region.biome_palette());
        assert_eq!(back.tile_count(), 2);
        assert_eq!(back.tile(0), region.tile(0));
        assert_eq!(back.tile(1023), region.tile(1023));
        // A second encode with no edits reuses the cached packed tiles.
        let again = back.encode();
        assert_eq!(again, bytes);
        assert_eq!(back.intern_block("minecraft:stone"), 0);
        assert_eq!(back.intern_block("minecraft:dirt"), 3);
    }

    #[test]
    fn corrupt_and_truncated_regions_are_errors() {
        let mut region = sample_region();
        let bytes = region.encode();
        assert_eq!(
            RegionData::decode(b"NOPE\x01\x00").unwrap_err(),
            RegionError::BadMagic
        );
        for cut in [0, 3, 4, 10, bytes.len() - 1] {
            assert!(RegionData::decode(&bytes[..cut]).is_err(), "cut {cut}");
        }
        // flipping a compressed byte must fail or decode to something valid, never panic
        let mut mangled = bytes.clone();
        let n = mangled.len();
        mangled[n - 1] ^= 0xFF;
        let _ = RegionData::decode(&mangled);
    }

    #[test]
    fn rejects_bad_palette_reference() {
        let mut region = RegionData::new();
        region.intern_block("minecraft:stone");
        let mut tile = Tile::new();
        let cell = Cell::new(5, 0, 0, 0);
        tile.set(0, 0, cell);
        region.set_tile(0, tile);
        let bytes = region.encode();
        assert_eq!(
            RegionData::decode(&bytes).unwrap_err(),
            RegionError::StateOutOfPalette
        );
    }

    #[test]
    fn rejects_decompression_bomb_size_prefix() {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&REGION_MAGIC);
        bytes.extend_from_slice(&REGION_VERSION.to_le_bytes());
        bytes.extend_from_slice(&0u16.to_le_bytes()); // block palette
        bytes.extend_from_slice(&0u16.to_le_bytes()); // biome palette
        bytes.extend_from_slice(&1u16.to_le_bytes()); // one tile
        bytes.extend_from_slice(&0u16.to_le_bytes()); // slot
        bytes.extend_from_slice(&5u32.to_le_bytes()); // packed length
        bytes.extend_from_slice(&u32::MAX.to_le_bytes()); // declared size
        bytes.push(0);
        assert_eq!(
            RegionData::decode(&bytes).unwrap_err(),
            RegionError::TooLarge
        );
    }

    #[test]
    fn tile_mut_invalidates_cached_packed_bytes() {
        let mut region = sample_region();
        let first = region.encode();
        region.tile_mut(0).unwrap().written_cave_depth = 7;
        let second = region.encode();
        assert_ne!(first, second);
        let back = RegionData::decode(&second).unwrap();
        assert_eq!(back.tile(0).unwrap().written_cave_depth, 7);
    }

    #[test]
    fn v3_decode_clears_packed_cache_and_reencodes_as_v4() {
        let mut region = sample_region();
        let mut v3 = Vec::new();
        v3.extend_from_slice(&REGION_MAGIC);
        v3.extend_from_slice(&3u16.to_le_bytes());
        write_palette(&mut v3, region.block_palette());
        write_palette(&mut v3, region.biome_palette());
        v3.extend_from_slice(&1u16.to_le_bytes()); // 1 tile
        let tile = region.tile_mut(0).unwrap();
        let raw_v3 = tile.encode();
        let packed = compress_prepend_size(&raw_v3);
        v3.extend_from_slice(&0u16.to_le_bytes()); // slot 0
        v3.extend_from_slice(&(packed.len() as u32).to_le_bytes());
        v3.extend_from_slice(&packed);

        let mut decoded = RegionData::decode(&v3).unwrap();
        let reencoded = decoded.encode();
        assert_eq!(&reencoded[4..6], &REGION_VERSION.to_le_bytes());
        let round = RegionData::decode(&reencoded).unwrap();
        assert_eq!(round.tile(0), Some(region.tile(0).unwrap()));
    }

    #[test]
    fn write_palette_truncates_utf8_on_char_boundary() {
        let mut buf = Vec::new();
        let long_utf8 = "ż".repeat(20000);
        write_palette(&mut buf, &[long_utf8]);
        let count = u16::from_le_bytes([buf[0], buf[1]]);
        assert_eq!(count, 1);
        let len = u16::from_le_bytes([buf[2], buf[3]]) as usize;
        assert!(len <= u16::MAX as usize);
        let s = std::str::from_utf8(&buf[4..4 + len]).expect("must be valid UTF-8");
        assert!(!s.is_empty());
    }
}
