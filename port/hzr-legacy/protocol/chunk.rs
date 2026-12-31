//! Minecraft 1.7 split nibble arrays, 1.8 little-endian words, the two
//! packed-long layouts, and 1.18+ section-local biome palettes.
use super::*;
use crate::chunk::{Paletted, Strategy, nibble};
use std::io::Read;

const MAX_RAW: usize = 8 * 1024 * 1024;
const LIGHT: usize = 2048;

fn inflate(bytes: &[u8], size: usize) -> Result<Vec<u8>> {
    if size > MAX_RAW {
        return Err(fail("oversized bulk chunk"));
    }
    let mut plain = Vec::with_capacity(size);
    flate2::read::ZlibDecoder::new(bytes)
        .take(size as u64 + 1)
        .read_to_end(&mut plain)?;
    if plain.len() != size {
        return Err(fail("incorrect inflated chunk length"));
    }
    Ok(plain)
}

fn packed(values: &[i32], bits: usize) -> Vec<i64> {
    let per = 64 / bits;
    let mut data = vec![0; values.len().div_ceil(per)];
    for (i, &v) in values.iter().enumerate() {
        data[i / per] |= i64::from(v) << (bits * (i % per));
    }
    data
}

fn unpack_spanning(data: &[i64], bits: usize, i: usize) -> i32 {
    let at = i * bits;
    let shift = at % 64;
    let mut v = data[at / 64] as u64 >> shift;
    if shift + bits > 64 {
        v |= (data[at / 64 + 1] as u64) << (64 - shift);
    }
    (v & ((1u64 << bits) - 1)) as i32
}

fn write_palette(w: &mut Writer, p: &Paletted) {
    w.u8(p.bits);
    if !p.palette.is_empty() {
        if p.bits != 0 {
            w.varint(p.palette.len() as i32);
        }
        for &v in &p.palette {
            w.varint(v);
        }
    }
    w.long_array(&p.data);
}

fn singleton(w: &mut Writer, id: i32) {
    w.u8(0);
    w.varint(id);
    w.varint(0);
}

fn old_heightmaps(tag: &mut Tag) {
    if let Tag::Compound(entries) = tag {
        for value in entries.values_mut() {
            if let Tag::LongArray(words) = value
                && words.len() == 36
            {
                let columns: Vec<_> = (0..256).map(|i| unpack_spanning(words, 9, i)).collect();
                *words = packed(&columns, 9);
            }
        }
    }
}

fn heightmaps(heights: &[i32]) -> Tag {
    let values = packed(heights, 9);
    Tag::compound([
        ("MOTION_BLOCKING", Tag::LongArray(values.clone())),
        ("WORLD_SURFACE", Tag::LongArray(values)),
    ])
}

pub(super) fn unload(x: i32, z: i32) -> Packet {
    let mut w = Writer::new();
    w.i32(z);
    w.i32(x);
    packet("unload_chunk", w.data)
}

pub(super) fn section_update(x: i32, y: i32, z: i32, records: &[i64]) -> Packet {
    let mut w = Writer::new();
    w.i64(((x as i64 & 0x3fffff) << 42) | ((z as i64 & 0x3fffff) << 20) | (y as i64 & 0xfffff));
    w.varint(records.len() as i32);
    for &v in records {
        w.varlong(v);
    }
    packet("multi_block_change", w.data)
}

#[derive(Default)]
struct Layers<'a> {
    sky: Vec<(usize, &'a [u8])>,
    block: Vec<(usize, &'a [u8])>,
}

impl Layers<'_> {
    fn write(&self, w: &mut Writer, sections: usize, sky: bool, complete: bool) {
        let mut sky_mask = 0i64;
        let mut block_mask = 0i64;
        for &(i, _) in &self.sky {
            sky_mask |= 1 << (i + 1);
        }
        for &(i, _) in &self.block {
            block_mask |= 1 << (i + 1);
        }
        let all = (1i64 << (sections + 2)) - 1;
        let full_sky = sky && complete;
        let from = self.sky.last().map_or(1, |(i, _)| i + 2);
        if full_sky {
            sky_mask |= all & !((1i64 << from) - 1);
        }
        for mask in [
            sky_mask,
            block_mask,
            if complete { all & !sky_mask } else { 0 },
            if complete { all & !block_mask } else { 0 },
        ] {
            if mask == 0 {
                w.varint(0);
            } else {
                w.long_array(&[mask]);
            }
        }
        w.varint(sky_mask.count_ones() as i32);
        for &(_, layer) in &self.sky {
            w.byte_array(layer);
        }
        if full_sky {
            for _ in from..sections + 2 {
                w.byte_array(&[255; LIGHT]);
            }
        }
        w.varint(self.block.len() as i32);
        for &(_, layer) in &self.block {
            w.byte_array(layer);
        }
    }
}

pub(super) fn block_entity_id(p: i32, n: i32) -> i32 {
    // Hanging signs and calibrated sensors were inserted in the middle.
    let n = if p < 761 && n >= 8 {
        n.saturating_add(1)
    } else {
        n
    };
    if p < 763 && n >= 35 {
        n.saturating_add(1)
    } else {
        n
    }
}

pub(super) fn block_entity_name(tag: &Tag) -> Option<i32> {
    let Tag::String(id) = tag.get("id")? else {
        return None;
    };
    let id = id.to_string_lossy();
    let bare = id.trim_start_matches("minecraft:");
    let alias = match bare {
        "MobSpawner" => "mob_spawner",
        "Control" => "command_block",
        "RecordPlayer" => "jukebox",
        "Trap" => "dispenser",
        "Cauldron" => "brewing_stand",
        "EnchantTable" => "enchanting_table",
        "Airportal" => "end_portal",
        "DLDetector" => "daylight_detector",
        "Music" => return None,
        other => other,
    };
    let normalized = alias.replace('_', "").to_ascii_lowercase();
    super::super::v1_20_2_ids::BLOCK_ENTITY_TYPE_NAMES
        .iter()
        .position(|t| t[10..].replace('_', "") == normalized)
        .map(|n| n as i32)
}

fn block_entities(p: i32, r: &mut Reader<'_>, w: &mut Writer) -> Result<()> {
    let n = if p >= 110 { r.count(65536)? } else { 0 };
    let mut list = Writer::new();
    let mut kept = 0;
    for _ in 0..n {
        if p >= 757 {
            list.u8(r.u8()?);
            list.i16(r.i16()?);
            list.varint(block_entity_id(p, r.varint()?));
            list.nbt(&r.named_nbt()?);
        } else {
            let tag = r.named_nbt()?;
            let Some(kind) = block_entity_name(&tag) else {
                continue;
            };
            let (Some(Tag::Int(x)), Some(Tag::Int(y)), Some(Tag::Int(z))) =
                (tag.get("x"), tag.get("y"), tag.get("z"))
            else {
                continue;
            };
            list.u8(((x & 15) << 4 | (z & 15)) as u8);
            list.i16(*y as i16);
            list.varint(kind);
            list.nbt(&tag);
        }
        kept += 1;
    }
    w.varint(kept);
    w.bytes(&list.data);
    Ok(())
}

pub(super) fn view_center(x: i32, z: i32) -> Packet {
    let mut center = Writer::new();
    center.varint(x);
    center.varint(z);
    packet("update_view_position", center.data)
}

impl Bridge {
    // Vanilla 1.13.x sends the entire spawn area before its first teleport.
    // Storage starts at (0, 0), which can otherwise discard even the player's
    // own column. Shift only as the bounding box grows. After login
    // the client holds out-of-range terrain until it knows the actual position.
    pub(super) fn early_center(&mut self, x: i32, z: i32) -> Option<Packet> {
        if self.p >= 477 || self.world.positioned {
            return None;
        }
        fn midpoint((lo, hi): ([i32; 2], [i32; 2])) -> (i32, i32) {
            (lo[0].midpoint(hi[0]), lo[1].midpoint(hi[1]))
        }
        let old = self.world.early_bounds.map(midpoint);
        let (lo, hi) = self.world.early_bounds.get_or_insert(([x, z], [x, z]));
        for (i, v) in [x, z].into_iter().enumerate() {
            lo[i] = lo[i].min(v);
            hi[i] = hi[i].max(v);
        }
        let (cx, cz) = midpoint((*lo, *hi));
        (old != Some((cx, cz))).then(|| view_center(cx, cz))
    }

    pub(super) fn state(&self, id: i32) -> Result<i32> {
        self.profile
            .states
            .get(id)
            .ok_or_else(|| Error::new(format!("legacy: unknown vanilla block state {id}")))
    }

    fn biome(&self, id: i32) -> i32 {
        if self.p >= 751 {
            self.world
                .biome_ids
                .get(id as usize)
                .copied()
                .filter(|v| *v >= 0)
                .unwrap_or(0)
        } else {
            self.profile
                .biomes
                .get(id)
                .unwrap_or_else(|| self.profile.biomes.get(1).unwrap_or(0))
        }
    }

    fn blocks(&self, r: &mut Reader<'_>) -> Result<Paletted> {
        let mut pal = if self.p >= 735 {
            Paletted::read_prefixed(r, Strategy::Blocks, 0)?
        } else {
            let bits = usize::from(r.u8()?);
            if !(4..=16).contains(&bits) {
                return Err(fail("invalid legacy palette width"));
            }
            let mut palette = Vec::new();
            if bits <= 8 || self.p < 393 {
                let n = r.count(if bits > 8 { 0 } else { 1 << bits })?;
                for _ in 0..n {
                    palette.push(r.varint()?);
                }
            }
            let words = r.long_array()?;
            if words.len() != 64 * bits {
                return Err(fail("incorrect spanning palette length"));
            }
            let data = if 64 % bits == 0 {
                words
            } else {
                let values: Vec<_> = (0..4096)
                    .map(|i| unpack_spanning(&words, bits, i))
                    .collect();
                packed(&values, bits)
            };
            Paletted {
                bits: bits as u8,
                palette,
                data,
            }
        };
        if pal.palette.is_empty() {
            if pal.bits <= 8 || pal.bits > 16 {
                return Err(fail("invalid global block palette"));
            }
            let values = (0..4096)
                .map(|i| self.state(pal.get(i)))
                .collect::<Result<Vec<_>>>()?;
            return Ok(Paletted::from_values(&values, Strategy::Blocks, 15));
        }
        // Vanilla 1.9.0 can leave an unregistered trailing -1 in the
        // Nether's local palette. Verify every cell before removing that
        // unused entry. A referenced -1 still fails closed.
        if self.p == 107
            && pal.palette.len() > 1
            && pal.palette.last() == Some(&-1)
            && (0..4096).all(|i| pal.get(i) != -1)
        {
            pal.palette.pop();
        }
        for id in &mut pal.palette {
            *id = self.state(*id)?;
        }
        Ok(pal)
    }

    pub(super) fn map_chunk(&mut self, r: &mut Reader<'_>) -> Result<Packets> {
        let x = r.i32()?;
        let z = r.i32()?;
        if self.p < 757 {
            return self.column(x, z, r);
        }
        let mut w = Writer::new();
        w.i32(x);
        w.i32(z);
        w.nbt(&r.named_nbt()?);
        let size = r.count(MAX_RAW)?;
        let mut sections = Reader::new(r.bytes(size)?);
        let mut data = Writer::new();
        for _ in 0..self.world.sections {
            data.i16(sections.i16()?);
            write_palette(&mut data, &self.blocks(&mut sections)?);
            let start = sections.position();
            Paletted::read_prefixed(&mut sections, Strategy::Biomes, 0)?;
            data.bytes(sections.since(start));
        }
        // Vanilla reserves a byte per singleton container that it may not
        // actually use. Only accept bounded zero padding after all sections.
        if sections.remaining() > self.world.sections * 2 || sections.rest().iter().any(|&b| b != 0)
        {
            return Err(fail("chunk does not fit dimension"));
        }
        w.byte_array(&data.data);
        block_entities(self.p, r, &mut w)?;
        if self.p < 763 {
            r.bool()?;
        }
        w.bytes(r.rest());
        Ok(one("map_chunk", w))
    }

    pub(super) fn light(&mut self, r: &mut Reader<'_>) -> Result<Packets> {
        let x = r.varint()?;
        let z = r.varint()?;
        if (735..763).contains(&self.p) {
            r.bool()?;
        }
        let mut w = Writer::new();
        w.varint(x);
        w.varint(z);
        let at = w.data.len();
        if self.p >= 755 {
            w.bytes(r.rest());
        } else {
            let mut masks = [0i32; 4];
            for m in &mut masks {
                *m = r.varint()?;
                if *m & !0x3ffff != 0 {
                    return Err(fail("invalid light mask"));
                }
                w.long_array(&[i64::from(*m)]);
            }
            for m in &masks[..2] {
                w.varint(m.count_ones() as i32);
                for _ in 0..m.count_ones() {
                    let n = r.count(LIGHT)?;
                    if n != LIGHT {
                        return Err(fail("invalid light array length"));
                    }
                    w.byte_array(r.bytes(n)?);
                }
            }
        }
        // 1.14 through 1.17 usually send the light just before the column.
        if self.p < 757 && !self.world.loaded.contains(&(x, z)) {
            if self.world.lights.len() >= 128 || w.data.len() - at > 1024 * 96 {
                return Err(fail("too much light before terrain"));
            }
            self.world.lights.insert((x, z), w.data.split_off(at));
            return Ok(vec![]);
        }
        Ok(one("update_light", w))
    }

    fn column(&mut self, x: i32, z: i32, r: &mut Reader<'_>) -> Result<Packets> {
        let p = self.p;
        let full = p >= 755 || r.bool()?;
        if (735..751).contains(&p) {
            r.bool()?;
        }
        let mask = if p >= 755 {
            r.long_array()?
        } else if p >= 107 {
            vec![i64::from(r.varint()?)]
        } else {
            vec![i64::from(r.u16()?)]
        };
        let add = if p < 47 { r.u16()? } else { 0 };
        let mut maps = if p >= 477 { r.named_nbt()? } else { Tag::End };
        if p < 735 {
            old_heightmaps(&mut maps);
        }
        let mut biomes = Vec::new();
        if p >= 573 && full {
            let count = if p >= 751 { r.count(64 * 254)? } else { 1024 };
            if count != self.world.sections * 64 {
                return Err(fail("biomes do not fit dimension"));
            }
            for _ in 0..count {
                biomes.push(self.biome(if p >= 751 { r.varint()? } else { r.i32()? }));
            }
        }
        let data_len = if p < 47 {
            r.i32()? as usize
        } else {
            r.count(MAX_RAW)?
        };
        let bytes = r.bytes(data_len)?;
        if p <= 47 && full && mask[0] == 0 {
            return Ok(vec![unload(x, z)]);
        }
        let header = Column {
            x,
            z,
            full,
            mask,
            add,
            sky: self.world.sky,
        };
        let inflated;
        let bytes = if p < 47 {
            inflated = inflate(bytes, header.byte_len(p))?;
            &inflated[..]
        } else {
            bytes
        };
        self.expand(header, bytes, r, biomes, maps)
    }

    pub(super) fn bulk(&mut self, r: &mut Reader<'_>) -> Result<Packets> {
        let p = self.p;
        let n;
        let sky;
        let compressed;
        if p < 47 {
            n = usize::from(r.u16()?);
            let size = r.i32()? as usize;
            sky = r.bool()?;
            compressed = r.bytes(size)?;
        } else {
            sky = r.bool()?;
            n = r.count(64)?;
            compressed = &[];
        }
        if n > 64 {
            return Err(fail("too many bulk columns"));
        }
        let mut headers = Vec::new();
        let mut expected = 0;
        for _ in 0..n {
            let h = Column {
                x: r.i32()?,
                z: r.i32()?,
                full: true,
                mask: vec![i64::from(r.u16()?)],
                add: if p < 47 { r.u16()? } else { 0 },
                sky,
            };
            expected += h.byte_len(p);
            headers.push(h);
        }
        let inflated;
        let mut columns = if p < 47 {
            inflated = inflate(compressed, expected)?;
            Reader::new(&inflated)
        } else {
            Reader::new(r.rest())
        };
        let mut out = vec![];
        for h in headers {
            let data = columns.bytes(h.byte_len(p))?;
            out.extend(self.expand(h, data, &mut Reader::new(&[]), vec![], Tag::End)?);
        }
        if columns.remaining() != 0 {
            return Err(fail("trailing bulk chunk data"));
        }
        Ok(out)
    }

    fn expand(
        &mut self,
        h: Column,
        bytes: &[u8],
        rest: &mut Reader<'_>,
        mut biomes: Vec<i32>,
        mut maps: Tag,
    ) -> Result<Packets> {
        let p = self.p;
        let n = self.world.sections;
        let mut r = Reader::new(bytes);
        let mut layers = Layers::default();
        let mut sections = Vec::with_capacity(n);
        let mut heights = [0i32; 256];
        let mut out = vec![];
        let count = h.mask.first().copied().unwrap_or(0).count_ones() as usize;
        let split = if p < 47 {
            Some((
                r.bytes(count * 4096)?,
                r.bytes(count * LIGHT)?,
                r.bytes(count * LIGHT)?,
                r.bytes(if h.sky { count * LIGHT } else { 0 })?,
                r.bytes(h.add.count_ones() as usize * LIGHT)?,
            ))
        } else {
            None
        };
        let mut index = 0;
        let mut extra = 0;
        for section in 0..n {
            if !h.has(section) {
                sections.push(None);
                continue;
            }
            let mut non_air = if p >= 477 { r.i16()? } else { 0 };
            let states = if let Some((ids, meta, block, sky, add)) = split {
                let more = h.add & (1 << section) != 0;
                let mut values = Vec::with_capacity(4096);
                for i in 0..4096 {
                    let at = index * 4096 + i;
                    let hi = if more {
                        i32::from(nibble(add, extra * 4096 + i))
                    } else {
                        0
                    };
                    let id = hi << 12 | i32::from(ids[at]) << 4 | i32::from(nibble(meta, at));
                    values.push(self.state(id)?);
                }
                layers
                    .block
                    .push((section, &block[index * LIGHT..][..LIGHT]));
                if h.sky {
                    layers.sky.push((section, &sky[index * LIGHT..][..LIGHT]));
                }
                index += 1;
                extra += usize::from(more);
                Paletted::from_values(&values, Strategy::Blocks, 15)
            } else if p == 47 {
                let values = r
                    .bytes(8192)?
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|a| self.state(i32::from(u16::from_le_bytes(*a))))
                    .collect::<Result<Vec<_>>>()?;
                Paletted::from_values(&values, Strategy::Blocks, 15)
            } else {
                let states = self.blocks(&mut r)?;
                if p < 477 {
                    layers.block.push((section, r.bytes(LIGHT)?));
                    if h.sky {
                        layers.sky.push((section, r.bytes(LIGHT)?));
                    }
                }
                states
            };
            if p < 477 {
                for i in 0..4096 {
                    if !matches!(states.get(i), 0 | 12958 | 12959) {
                        non_air += 1;
                        heights[i % 256] = (section * 16 + i / 256 + 1) as i32;
                    }
                }
            }
            if !h.full {
                // A partial column only replaces the selected sections.
                let records: Vec<_> = (0..4096)
                    .map(|i| {
                        let pos = ((i & 15) << 8) | (i & 240) | (i >> 8);
                        (i64::from(states.get(i)) << 12) | pos as i64
                    })
                    .collect();
                out.push(section_update(
                    h.x,
                    self.world.min_y / 16 + section as i32,
                    h.z,
                    &records,
                ));
            }
            sections.push(Some((non_air, states)));
        }
        if p == 47 {
            for s in 0..n {
                if h.has(s) {
                    layers.block.push((s, r.bytes(LIGHT)?));
                }
            }
            if h.sky {
                for s in 0..n {
                    if h.has(s) {
                        layers.sky.push((s, r.bytes(LIGHT)?));
                    }
                }
            }
        }
        if !h.full {
            if p < 477 {
                let mut light = Writer::new();
                light.varint(h.x);
                light.varint(h.z);
                layers.write(&mut light, n, h.sky, false);
                out.push(packet("update_light", light.data));
            }
            return Ok(out);
        }
        if p < 573 {
            let mut plane = [0i32; 256];
            for cell in &mut plane {
                *cell = self.biome(if p >= 393 {
                    r.i32()?
                } else {
                    i32::from(r.u8()?)
                });
            }
            let floor: Vec<_> = (0..16).map(|i| plane[(i / 4) * 64 + (i % 4) * 4]).collect();
            biomes = floor.repeat(n * 4);
        }
        // 1.9.0 pads the allocated buffer with zeroes.
        if r.remaining() != 0 && !(p == 107 && r.rest().iter().all(|&b| b == 0)) {
            return Err(fail("trailing terrain data"));
        }
        let mut data = Writer::new();
        let biome_bits = (usize::BITS - (self.world.biome_count - 1).leading_zeros()) as u8;
        for (s, entry) in sections.iter().enumerate() {
            if let Some((count, states)) = entry {
                data.i16(*count);
                write_palette(&mut data, states);
            } else {
                data.i16(0);
                singleton(&mut data, 0);
            }
            let cells = &biomes[64 * s..][..64];
            if cells.iter().all(|v| *v == cells[0]) {
                singleton(&mut data, cells[0]);
            } else {
                write_palette(
                    &mut data,
                    &Paletted::from_values(cells, Strategy::Biomes, biome_bits),
                );
            }
        }
        let mut w = Writer::new();
        w.i32(h.x);
        w.i32(h.z);
        if p < 477 {
            maps = heightmaps(&heights);
        }
        w.nbt(&maps);
        w.byte_array(&data.data);
        block_entities(p, rest, &mut w)?;
        if p < 477 {
            layers.write(&mut w, n, h.sky, true);
        } else {
            if self.world.loaded.len() < 16384 {
                self.world.loaded.insert((h.x, h.z));
            }
            if let Some(light) = self.world.lights.remove(&(h.x, h.z)) {
                w.bytes(&light);
            } else {
                w.bytes(&[0; 6]);
            }
        }
        if let Some(center) = self.early_center(h.x, h.z) {
            out.push(center);
        }
        out.push(packet("map_chunk", w.data));
        Ok(out)
    }
}

struct Column {
    x: i32,
    z: i32,
    full: bool,
    mask: Vec<i64>,
    add: u16,
    sky: bool,
}
impl Column {
    fn has(&self, i: usize) -> bool {
        self.mask
            .get(i / 64)
            .is_some_and(|v| v & (1 << (i % 64)) != 0)
    }
    fn byte_len(&self, p: i32) -> usize {
        let stride = (if p < 47 { 6144 } else { 8192 }) + LIGHT + usize::from(self.sky) * LIGHT;
        self.mask[0].count_ones() as usize * stride
            + self.add.count_ones() as usize * LIGHT
            + usize::from(self.full) * 256
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nether_190_only_ignores_an_unreferenced_invalid_tail() {
        let section = |first| {
            let mut w = Writer::new();
            w.u8(5);
            w.varint(18);
            for id in 0..17 {
                w.varint(id);
            }
            w.varint(-1);
            let mut words = vec![0i64; 320];
            words[0] = first;
            w.long_array(&words);
            w.data
        };
        let b = Bridge::new(107).unwrap();
        let good = b.blocks(&mut Reader::new(&section(16))).unwrap();
        assert_eq!(good.palette.len(), 17);
        assert_eq!(good.get(0), b.state(16).unwrap());
        assert!(b.blocks(&mut Reader::new(&section(17))).is_err());
        assert!(
            Bridge::new(108)
                .unwrap()
                .blocks(&mut Reader::new(&section(16)))
                .is_err()
        );
    }
}
