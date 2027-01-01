//! Minimal pure-Rust RGBA8 PNG encoder (uncompressed stored DEFLATE blocks).
//!
//! Used to synthesize valid PNG textures for Polytone `color_modifier` colormaps and
//! inline flat/biome-table colormaps so Horizon's native `Colormap::load` can read them
//! everywhere (`biome_modifiers`, `dimension_modifiers`, `block_modifiers`,
//! `fluid_modifiers`, `custom_particles`, `particle_modifiers`, `colors.json`) with zero
//! external crate dependencies and zero `unsafe` code.

/// Encodes an `RGBA8` image (`rgba.len() == width * height * 4`) into valid PNG bytes.
pub fn encode_rgba_png(width: u32, height: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    let w = usize::try_from(width).ok()?;
    let h = usize::try_from(height).ok()?;
    if w == 0 || h == 0 || rgba.len() != w.checked_mul(h)?.checked_mul(4)? {
        return None;
    }

    // Build raw filtered scanlines (filter byte 0 = None per row).
    let row_bytes = w * 4;
    let mut raw = Vec::with_capacity(h * (1 + row_bytes));
    for y in 0..h {
        raw.push(0);
        let start = y * row_bytes;
        raw.extend_from_slice(&rgba[start..start + row_bytes]);
    }

    // Wrap raw scanlines in a valid zlib stream with stored (uncompressed) deflate blocks.
    let zlib = zlib_stored(&raw);

    let mut out = Vec::with_capacity(64 + zlib.len());
    out.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);

    let mut ihdr = [0u8; 13];
    ihdr[0..4].copy_from_slice(&width.to_be_bytes());
    ihdr[4..8].copy_from_slice(&height.to_be_bytes());
    ihdr[8] = 8; // bit depth
    ihdr[9] = 6; // color type: RGBA
    ihdr[10] = 0; // compression: deflate
    ihdr[11] = 0; // filter: standard
    ihdr[12] = 0; // interlace: none
    write_chunk(&mut out, b"IHDR", &ihdr);
    write_chunk(&mut out, b"IDAT", &zlib);
    write_chunk(&mut out, b"IEND", &[]);
    Some(out)
}

/// Encodes a 1-pixel-tall horizontal strip of opaque `0xRRGGBB` colors as a `colors.len() x 1`
/// RGBA8 PNG (alpha = 255).
pub fn encode_rgb_strip_png(colors: &[u32]) -> Option<Vec<u8>> {
    let width = u32::try_from(colors.len()).ok()?;
    if width == 0 {
        return None;
    }
    let mut rgba = Vec::with_capacity(colors.len() * 4);
    for &rgb in colors {
        rgba.push(((rgb >> 16) & 0xFF) as u8);
        rgba.push(((rgb >> 8) & 0xFF) as u8);
        rgba.push((rgb & 0xFF) as u8);
        rgba.push(255);
    }
    encode_rgba_png(width, 1, &rgba)
}

fn write_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    let len = data.len() as u32;
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let crc = crc32_chunks(kind, data);
    out.extend_from_slice(&crc.to_be_bytes());
}

fn zlib_stored(data: &[u8]) -> Vec<u8> {
    const MAX_BLOCK: usize = 65_535;
    let num_blocks = data.len().div_ceil(MAX_BLOCK).max(1);
    let mut out = Vec::with_capacity(2 + data.len() + num_blocks * 5 + 4);
    // Zlib header: CMF=0x78 (deflate, 32K window), FLG=0x01 (no dict, fastest; 0x7801 % 31 == 0).
    out.push(0x78);
    out.push(0x01);

    if data.is_empty() {
        out.push(0x01);
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0xFFFFu16.to_le_bytes());
    } else {
        let mut offset = 0;
        while offset < data.len() {
            let chunk_len = (data.len() - offset).min(MAX_BLOCK);
            let is_last = offset + chunk_len == data.len();
            out.push(u8::from(is_last));
            let len_u16 = chunk_len as u16;
            out.extend_from_slice(&len_u16.to_le_bytes());
            out.extend_from_slice(&(!len_u16).to_le_bytes());
            out.extend_from_slice(&data[offset..offset + chunk_len]);
            offset += chunk_len;
        }
    }

    let adler = adler32(data);
    out.extend_from_slice(&adler.to_be_bytes());
    out
}

fn adler32(data: &[u8]) -> u32 {
    const MOD: u32 = 65_521;
    let mut s1: u32 = 1;
    let mut s2: u32 = 0;
    for &b in data {
        s1 = (s1 + u32::from(b)) % MOD;
        s2 = (s2 + s1) % MOD;
    }
    (s2 << 16) | s1
}

fn crc32_chunks(a: &[u8], b: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &byte in a.iter().chain(b.iter()) {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_valid_png_signature_ihdr_idat_iend() {
        let bytes = encode_rgb_strip_png(&[0xFF0000, 0x00FF00, 0x0000FF]).unwrap();
        assert_eq!(&bytes[0..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
        assert_eq!(&bytes[12..16], b"IHDR");
        // Width = 3, Height = 1
        assert_eq!(u32::from_be_bytes(bytes[16..20].try_into().unwrap()), 3);
        assert_eq!(u32::from_be_bytes(bytes[20..24].try_into().unwrap()), 1);
        // Ends with IEND chunk (length 0 + "IEND" + CRC 0xAE426082)
        let n = bytes.len();
        assert_eq!(&bytes[n - 12..n - 8], &0u32.to_be_bytes());
        assert_eq!(&bytes[n - 8..n - 4], b"IEND");
        assert_eq!(&bytes[n - 4..n], &0xAE42_6082u32.to_be_bytes());
    }
}
