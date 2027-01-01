// Ported from Better Clouds (https://github.com/Qendolin/better-clouds), MPL-2.0.
// Copyright (c) Qendolin and Better Clouds contributors.

//! Zero-dependency PNG decoder (RFC 1950 zlib + RFC 1951 DEFLATE + PNG scanline unfilters)
//! for the bundled cloud noise and lighting gradient textures.
//!
//! Avoiding external crates keeps `Cargo.toml` free of lockfile drift against Horizon's
//! prebuilt dependency graph.

const NOISE_PNG: &[u8] =
    include_bytes!("../../assets/betterclouds/textures/environment/cloud_noise_rgb.png");
const LIGHT_GRADIENT_PNG: &[u8] =
    include_bytes!("../../assets/betterclouds/textures/environment/cloud_light_gradient.png");

/// Decoded RGBA8 image ready for `wgpu::Queue::write_texture`.
#[derive(Clone, Debug)]
pub struct RgbaImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Decodes the bundled 128x128 cloud wind noise texture (`cloud_noise_rgb.png`).
pub fn bundled_noise_texture() -> Result<RgbaImage, String> {
    decode_png_rgba8(NOISE_PNG)
}

/// Decodes the bundled 32x32 cloud lighting gradient texture (`cloud_light_gradient.png`).
pub fn bundled_light_gradient_texture() -> Result<RgbaImage, String> {
    decode_png_rgba8(LIGHT_GRADIENT_PNG)
}

/// Decodes an 8-bit non-interlaced PNG (color types 0, 2, 3, 4, 6) into tightly-packed RGBA8.
pub fn decode_png_rgba8(bytes: &[u8]) -> Result<RgbaImage, String> {
    const SIG: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];
    if bytes.len() < 8 || bytes[..8] != SIG {
        return Err("invalid PNG signature".into());
    }

    let mut pos = 8usize;
    let mut width = 0u32;
    let mut height = 0u32;
    let mut bit_depth = 0u8;
    let mut color_type = 0u8;
    let mut interlace = 0u8;
    let mut saw_ihdr = false;
    let mut palette: Vec<[u8; 3]> = Vec::new();
    let mut trns: Vec<u8> = Vec::new();
    let mut idat = Vec::new();

    while pos + 12 <= bytes.len() {
        let len = u32::from_be_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]]) as usize;
        let kind = &bytes[pos + 4..pos + 8];
        let data_start = pos + 8;
        let data_end = data_start.checked_add(len).ok_or("PNG chunk length overflow")?;
        if data_end + 4 > bytes.len() {
            return Err("truncated PNG chunk".into());
        }
        let data = &bytes[data_start..data_end];
        pos = data_end + 4; // skip CRC

        match kind {
            b"IHDR" => {
                if data.len() != 13 {
                    return Err("invalid IHDR length".into());
                }
                width = u32::from_be_bytes([data[0], data[1], data[2], data[3]]);
                height = u32::from_be_bytes([data[4], data[5], data[6], data[7]]);
                bit_depth = data[8];
                color_type = data[9];
                if data[10] != 0 || data[11] != 0 {
                    return Err("unsupported PNG compression/filter method".into());
                }
                interlace = data[12];
                saw_ihdr = true;
            }
            b"PLTE" => {
                for rgb in data.chunks_exact(3) {
                    palette.push([rgb[0], rgb[1], rgb[2]]);
                }
            }
            b"tRNS" => trns.extend_from_slice(data),
            b"IDAT" => idat.extend_from_slice(data),
            b"IEND" => break,
            _ => {}
        }
    }

    if !saw_ihdr || width == 0 || height == 0 {
        return Err("missing or empty IHDR".into());
    }
    if bit_depth != 8 || interlace != 0 {
        return Err(format!("unsupported PNG format: bit_depth={bit_depth}, interlace={interlace}"));
    }

    let bpp: usize = match color_type {
        0 => 1, // Grayscale
        2 => 3, // RGB
        3 => 1, // Indexed
        4 => 2, // Grayscale + Alpha
        6 => 4, // RGBA
        _ => return Err(format!("unsupported PNG color type {color_type}")),
    };

    let raw = zlib_inflate(&idat)?;
    let w = width as usize;
    let h = height as usize;
    let stride = w * bpp;
    let expected = h * (1 + stride);
    if raw.len() < expected {
        return Err(format!("decompressed PNG too short: {} < {expected}", raw.len()));
    }

    let mut prev = vec![0u8; stride];
    let mut curr = vec![0u8; stride];
    let mut rgba = Vec::with_capacity(w * h * 4);

    for y in 0..h {
        let row_in = &raw[y * (1 + stride)..(y + 1) * (1 + stride)];
        let filter = row_in[0];
        let src = &row_in[1..];

        for i in 0..stride {
            let x = src[i];
            let a = if i >= bpp { curr[i - bpp] } else { 0 };
            let b = prev[i];
            let c = if i >= bpp { prev[i - bpp] } else { 0 };
            curr[i] = match filter {
                0 => x,
                1 => x.wrapping_add(a),
                2 => x.wrapping_add(b),
                3 => x.wrapping_add(((a as u16 + b as u16) >> 1) as u8),
                4 => x.wrapping_add(paeth(a, b, c)),
                _ => return Err(format!("unknown PNG scanline filter {filter}")),
            };
        }

        match color_type {
            0 => {
                for &g in &curr {
                    rgba.extend_from_slice(&[g, g, g, 255]);
                }
            }
            2 => {
                for px in curr.chunks_exact(3) {
                    rgba.extend_from_slice(&[px[0], px[1], px[2], 255]);
                }
            }
            3 => {
                for &idx in &curr {
                    let rgb = *palette.get(idx as usize).ok_or("PNG palette index out of bounds")?;
                    let a = trns.get(idx as usize).copied().unwrap_or(255);
                    rgba.extend_from_slice(&[rgb[0], rgb[1], rgb[2], a]);
                }
            }
            4 => {
                for px in curr.chunks_exact(2) {
                    rgba.extend_from_slice(&[px[0], px[0], px[0], px[1]]);
                }
            }
            6 => rgba.extend_from_slice(&curr),
            _ => unreachable!(),
        }

        std::mem::swap(&mut prev, &mut curr);
    }

    Ok(RgbaImage { width, height, rgba })
}

#[inline]
fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let a = a as i32;
    let b = b as i32;
    let c = c as i32;
    let p = a + b - c;
    let pa = (p - a).abs();
    let pb = (p - b).abs();
    let pc = (p - c).abs();
    if pa <= pb && pa <= pc {
        a as u8
    } else if pb <= pc {
        b as u8
    } else {
        c as u8
    }
}

/// Decompresses an RFC 1950 zlib stream containing RFC 1951 DEFLATE blocks.
fn zlib_inflate(data: &[u8]) -> Result<Vec<u8>, String> {
    if data.len() < 6 {
        return Err("zlib stream too short".into());
    }
    let cmf = data[0];
    let flg = data[1];
    if (cmf & 0x0f) != 8 || (((cmf as u16) << 8) | flg as u16) % 31 != 0 {
        return Err("invalid zlib header".into());
    }
    if (flg & 0x20) != 0 {
        return Err("preset zlib dictionary not supported".into());
    }

    let mut reader = BitReader::new(&data[2..data.len() - 4]);
    let mut out = Vec::new();

    loop {
        let bfinal = reader.read_bits(1)?;
        let btype = reader.read_bits(2)?;
        match btype {
            0 => {
                reader.align_byte();
                let len = reader.read_u16_le()? as usize;
                let nlen = reader.read_u16_le()? as usize;
                if (len ^ 0xffff) != nlen {
                    return Err("corrupt stored DEFLATE block".into());
                }
                let slice = reader.read_bytes(len)?;
                out.extend_from_slice(slice);
            }
            1 => {
                let (lit_len, dist) = fixed_huffman_tables();
                inflate_huffman_block(&mut reader, &lit_len, &dist, &mut out)?;
            }
            2 => {
                let (lit_len, dist) = read_dynamic_huffman_tables(&mut reader)?;
                inflate_huffman_block(&mut reader, &lit_len, &dist, &mut out)?;
            }
            _ => return Err("invalid DEFLATE block type 3".into()),
        }
        if bfinal != 0 {
            break;
        }
    }

    Ok(out)
}

struct BitReader<'a> {
    data: &'a [u8],
    byte_pos: usize,
    bit_buf: u64,
    bit_count: u32,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            byte_pos: 0,
            bit_buf: 0,
            bit_count: 0,
        }
    }

    #[inline]
    fn ensure(&mut self, n: u32) -> Result<(), String> {
        while self.bit_count < n {
            if self.byte_pos >= self.data.len() {
                return Err("unexpected EOF in DEFLATE stream".into());
            }
            self.bit_buf |= (self.data[self.byte_pos] as u64) << self.bit_count;
            self.byte_pos += 1;
            self.bit_count += 8;
        }
        Ok(())
    }

    #[inline]
    fn read_bits(&mut self, n: u32) -> Result<u32, String> {
        if n == 0 {
            return Ok(0);
        }
        self.ensure(n)?;
        let val = (self.bit_buf & ((1u64 << n) - 1)) as u32;
        self.bit_buf >>= n;
        self.bit_count -= n;
        Ok(val)
    }

    fn align_byte(&mut self) {
        let drop = self.bit_count & 7;
        self.bit_buf >>= drop;
        self.bit_count -= drop;
    }

    fn read_u16_le(&mut self) -> Result<u16, String> {
        let lo = self.read_bits(8)? as u16;
        let hi = self.read_bits(8)? as u16;
        Ok(lo | (hi << 8))
    }

    fn read_bytes(&mut self, len: usize) -> Result<&'a [u8], String> {
        // Rewind any whole buffered bytes back into byte_pos.
        let buffered_bytes = (self.bit_count / 8) as usize;
        self.byte_pos -= buffered_bytes;
        self.bit_buf = 0;
        self.bit_count = 0;
        let end = self.byte_pos.checked_add(len).ok_or("DEFLATE stored length overflow")?;
        if end > self.data.len() {
            return Err("truncated stored DEFLATE block".into());
        }
        let slice = &self.data[self.byte_pos..end];
        self.byte_pos = end;
        Ok(slice)
    }
}

struct HuffmanTable {
    counts: [u16; 16],
    symbols: Vec<u16>,
}

impl HuffmanTable {
    fn from_lengths(lengths: &[u8]) -> Result<Self, String> {
        let mut counts = [0u16; 16];
        for &len in lengths {
            if len as usize >= 16 {
                return Err("Huffman code length > 15".into());
            }
            if len > 0 {
                counts[len as usize] += 1;
            }
        }
        let mut offsets = [0u16; 16];
        let mut total = 0u16;
        for bits in 1..16 {
            offsets[bits] = total;
            total += counts[bits];
        }
        let mut symbols = vec![0u16; total as usize];
        for (sym, &len) in lengths.iter().enumerate() {
            if len > 0 {
                let idx = offsets[len as usize] as usize;
                offsets[len as usize] += 1;
                symbols[idx] = sym as u16;
            }
        }
        Ok(Self { counts, symbols })
    }

    #[inline]
    fn decode(&self, reader: &mut BitReader<'_>) -> Result<u16, String> {
        let mut code = 0i32;
        let mut first = 0i32;
        let mut index = 0i32;
        for len in 1..16usize {
            code |= reader.read_bits(1)? as i32;
            let count = self.counts[len] as i32;
            if code - count < first {
                return Ok(self.symbols[(index + (code - first)) as usize]);
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        Err("invalid Huffman code in DEFLATE stream".into())
    }
}

fn fixed_huffman_tables() -> (HuffmanTable, HuffmanTable) {
    let mut lit = [0u8; 288];
    lit[0..144].fill(8);
    lit[144..256].fill(9);
    lit[256..280].fill(7);
    lit[280..288].fill(8);
    let dist = [5u8; 32];
    (
        HuffmanTable::from_lengths(&lit).unwrap(),
        HuffmanTable::from_lengths(&dist).unwrap(),
    )
}

fn read_dynamic_huffman_tables(reader: &mut BitReader<'_>) -> Result<(HuffmanTable, HuffmanTable), String> {
    const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

    let hlit = reader.read_bits(5)? as usize + 257;
    let hdist = reader.read_bits(5)? as usize + 1;
    let hclen = reader.read_bits(4)? as usize + 4;

    let mut code_lens = [0u8; 19];
    for &idx in ORDER.iter().take(hclen) {
        code_lens[idx] = reader.read_bits(3)? as u8;
    }
    let code_table = HuffmanTable::from_lengths(&code_lens)?;

    let total = hlit + hdist;
    let mut lengths = Vec::with_capacity(total);
    while lengths.len() < total {
        let sym = code_table.decode(reader)?;
        match sym {
            0..=15 => lengths.push(sym as u8),
            16 => {
                let prev = *lengths.last().ok_or("repeat length with no previous symbol")?;
                let repeat = reader.read_bits(2)? as usize + 3;
                lengths.resize(lengths.len() + repeat, prev);
            }
            17 => {
                let repeat = reader.read_bits(3)? as usize + 3;
                lengths.resize(lengths.len() + repeat, 0);
            }
            18 => {
                let repeat = reader.read_bits(7)? as usize + 11;
                lengths.resize(lengths.len() + repeat, 0);
            }
            _ => return Err("invalid dynamic code-length symbol".into()),
        }
    }
    if lengths.len() > total {
        return Err("dynamic Huffman length overflow".into());
    }

    let lit_table = HuffmanTable::from_lengths(&lengths[..hlit])?;
    let dist_table = HuffmanTable::from_lengths(&lengths[hlit..])?;
    Ok((lit_table, dist_table))
}

fn inflate_huffman_block(
    reader: &mut BitReader<'_>,
    lit_table: &HuffmanTable,
    dist_table: &HuffmanTable,
    out: &mut Vec<u8>,
) -> Result<(), String> {
    const LEN_BASE: [u16; 29] = [
        3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115,
        131, 163, 195, 227, 258,
    ];
    const LEN_EXTRA: [u32; 29] = [
        0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
    ];
    const DIST_BASE: [u16; 30] = [
        1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
        2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
    ];
    const DIST_EXTRA: [u32; 30] = [
        0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12,
        13, 13,
    ];

    loop {
        let sym = lit_table.decode(reader)?;
        if sym < 256 {
            out.push(sym as u8);
        } else if sym == 256 {
            return Ok(());
        } else {
            let lidx = (sym - 257) as usize;
            if lidx >= LEN_BASE.len() {
                return Err("invalid DEFLATE length symbol".into());
            }
            let length = LEN_BASE[lidx] as usize + reader.read_bits(LEN_EXTRA[lidx])? as usize;

            let dsym = dist_table.decode(reader)? as usize;
            if dsym >= DIST_BASE.len() {
                return Err("invalid DEFLATE distance symbol".into());
            }
            let dist = DIST_BASE[dsym] as usize + reader.read_bits(DIST_EXTRA[dsym])? as usize;
            if dist == 0 || dist > out.len() {
                return Err("DEFLATE distance out of range".into());
            }
            for _ in 0..length {
                let b = out[out.len() - dist];
                out.push(b);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn adler32(bytes: &[u8]) -> u32 {
        let mut a = 1u32;
        let mut b = 0u32;
        for &v in bytes {
            a = (a + v as u32) % 65521;
            b = (b + a) % 65521;
        }
        (b << 16) | a
    }

    #[test]
    fn bundled_textures_decode_bit_exact() {
        let noise = bundled_noise_texture().expect("noise PNG should decode");
        assert_eq!((noise.width, noise.height), (128, 128));
        assert_eq!(noise.rgba.len(), 128 * 128 * 4);
        assert_eq!(&noise.rgba[..4], &[217, 199, 255, 255]);
        assert_eq!(&noise.rgba[noise.rgba.len() - 4..], &[243, 153, 255, 255]);
        assert_eq!(adler32(&noise.rgba), 0x38e77660);

        let light = bundled_light_gradient_texture().expect("light gradient PNG should decode");
        assert_eq!((light.width, light.height), (32, 32));
        assert_eq!(light.rgba.len(), 32 * 32 * 4);
        assert_eq!(&light.rgba[..4], &[253, 252, 250, 255]);
        assert_eq!(&light.rgba[light.rgba.len() - 4..], &[67, 78, 105, 255]);
        assert_eq!(adler32(&light.rgba), 0xe3f0dbd1);
    }
}
