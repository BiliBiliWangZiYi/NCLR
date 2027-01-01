//! PNG export of the known map area: a self-contained PNG encoder (Sub filter, LZ77 +
//! fixed-Huffman DEFLATE with stored-block fallback) and helpers for the incremental export job.

use mod_api::ClientHost;

use crate::state::AtlasState;

#[path = "export_job.rs"]
mod export_job;
pub use export_job::PendingExport;

/// Result of starting a map export.
pub enum ExportOutcome {
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    Pending(PendingExport),
}

/// Write a file through a sibling temporary file and rename so a crash never leaves half a PNG.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn write_atomic(file: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    let name = file
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "export.png".to_owned());
    let tmp = file.with_file_name(format!("{name}.tmp"));
    std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
    #[cfg(windows)]
    if file.exists() {
        let _ = std::fs::remove_file(file);
    }
    if let Err(e) = std::fs::rename(&tmp, file) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.to_string());
    }
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn unique_export_name(dir: &std::path::Path, stem: &str) -> String {
    let base = format!("{stem}.png");
    if !dir.join(&base).exists() {
        return base;
    }
    for n in 1u32..1000 {
        let candidate = format!("{stem}_{n}.png");
        if !dir.join(&candidate).exists() {
            return candidate;
        }
    }
    format!("{stem}_{}.png", std::process::id())
}

/// Scan persisted `r.<rx>.<rz>.wfd` region filenames in the active map/layer directory to get
/// full cross-session chunk bounds `[min_cx, max_cx, min_cz, max_cz]`.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn disk_region_bounds(
    host: &dyn ClientHost,
    st: &AtlasState,
    layer: i32,
) -> Option<[i32; 4]> {
    let source = st.source.as_ref()?;
    let dim_folder = if st.is_viewing_live_dimension() {
        &st.dim_folder
    } else {
        &st.viewed_dim_folder
    };
    let map_id = st.active_map_store().map_id();
    let base = format!("worlds/{}/{dim_folder}/maps/{map_id}", source.folder);
    let folder = match crate::identity::layer_folder(layer) {
        None => base,
        Some(caves) => format!("{base}/{caves}"),
    };
    let mut bounds: Option<[i32; 4]> = None;
    for name in crate::store::list_folder(host, &folder) {
        let Some(stem) = name.strip_prefix("r.").and_then(|s| s.strip_suffix(".wfd")) else {
            continue;
        };
        let Some((xs, zs)) = stem.split_once('.') else {
            continue;
        };
        let (Ok(rx), Ok(rz)) = (xs.parse::<i32>(), zs.parse::<i32>()) else {
            continue;
        };
        let (min_cx, max_cx) = (
            rx.saturating_mul(32),
            rx.saturating_mul(32).saturating_add(31),
        );
        let (min_cz, max_cz) = (
            rz.saturating_mul(32),
            rz.saturating_mul(32).saturating_add(31),
        );
        bounds = Some(match bounds {
            Some(b) => [
                b[0].min(min_cx),
                b[1].max(max_cx),
                b[2].min(min_cz),
                b[3].max(max_cz),
            ],
            None => [min_cx, max_cx, min_cz, max_cz],
        });
    }
    bounds
}

/// Export the known area of the current map into `screenshots/wayfinder_*.png`.
/// Returns an incremental background job yielding `(width, height, relative path)`.
#[cfg(not(target_arch = "wasm32"))]
pub fn export_map(host: &dyn ClientHost, st: &mut AtlasState) -> Result<ExportOutcome, String> {
    Ok(ExportOutcome::Pending(export_job::start(host, st)?))
}

#[cfg(target_arch = "wasm32")]
pub fn export_map(_host: &dyn ClientHost, _st: &mut AtlasState) -> Result<ExportOutcome, String> {
    Err(crate::i18n::tr(
        _host,
        "wayfinder.msg.export_native_only",
        "PNG export needs the native game",
    ))
}

/// Encode RGBA8 pixels as a PNG (8-bit truecolour with alpha, Sub filter, fixed-Huffman LZ77
/// deflate with stored-block fallback if compression does not shrink the stream).
/// Takes ownership of `rgba` so it can be freed before deflate runs, cutting peak export RAM.
#[cfg(any(not(target_arch = "wasm32"), test))]
pub(super) fn encode_png(width: u32, height: u32, rgba: Vec<u8>) -> Vec<u8> {
    let w = width as usize;
    let h = height as usize;
    debug_assert_eq!(rgba.len(), w * h * 4);
    let stride = w * 4;
    let mut raw = Vec::with_capacity((stride + 1) * h);
    for y in 0..h {
        let row = &rgba[y * stride..(y + 1) * stride];
        raw.push(1); // PNG filter type 1: Sub (bpp = 4)
        for i in 0..stride {
            let left = if i >= 4 { row[i - 4] } else { 0 };
            raw.push(row[i].wrapping_sub(left));
        }
    }
    drop(rgba);

    // Build zlib stream freeing intermediate buffers immediately to limit peak RAM.
    let checksum = adler32(&raw);
    let compressed = deflate_fixed(&raw);
    let stored_len = raw.len() + ((raw.len() / 65_535) + 1) * 5;
    let mut zlib = Vec::with_capacity(2 + compressed.len().min(stored_len) + 4);
    zlib.push(0x78);
    zlib.push(0x01);
    if compressed.len() < stored_len {
        drop(raw);
        zlib.extend_from_slice(&compressed);
        drop(compressed);
    } else {
        drop(compressed);
        let mut offset = 0usize;
        while offset < raw.len() || raw.is_empty() {
            let remaining = raw.len() - offset;
            let len = remaining.min(65_535);
            let last = offset + len >= raw.len();
            zlib.push(if last { 0x01 } else { 0x00 });
            zlib.extend_from_slice(&(len as u16).to_le_bytes());
            zlib.extend_from_slice(&(!(len as u16)).to_le_bytes());
            zlib.extend_from_slice(&raw[offset..offset + len]);
            offset += len;
            if raw.is_empty() {
                break;
            }
        }
        drop(raw);
    }
    zlib.extend_from_slice(&checksum.to_be_bytes());

    let mut png = Vec::with_capacity(8 + 25 + 12 + zlib.len() + 12);
    png.extend_from_slice(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
    let mut ihdr = [0u8; 13];
    ihdr[..4].copy_from_slice(&width.to_be_bytes());
    ihdr[4..8].copy_from_slice(&height.to_be_bytes());
    ihdr[8..13].copy_from_slice(&[8, 6, 0, 0, 0]);
    write_chunk(&mut png, b"IHDR", &ihdr);
    write_chunk(&mut png, b"IDAT", &zlib);
    drop(zlib);
    write_chunk(&mut png, b"IEND", &[]);
    png
}

/// Pure-Rust, safe LZ77 + fixed-Huffman DEFLATE encoder (single final block, BTYPE=01).
#[cfg(any(not(target_arch = "wasm32"), test))]
fn deflate_fixed(data: &[u8]) -> Vec<u8> {
    struct BitWriter {
        out: Vec<u8>,
        acc: u64,
        bits: u32,
    }
    impl BitWriter {
        fn new(cap: usize) -> Self {
            Self {
                out: Vec::with_capacity(cap),
                acc: 0,
                bits: 0,
            }
        }
        fn push_lsb(&mut self, value: u32, count: u32) {
            self.acc |= (value as u64) << self.bits;
            self.bits += count;
            while self.bits >= 8 {
                self.out.push((self.acc & 0xFF) as u8);
                self.acc >>= 8;
                self.bits -= 8;
            }
        }
        fn push_msb(&mut self, code: u32, len: u32) {
            let mut rev = 0u32;
            for i in 0..len {
                rev = (rev << 1) | ((code >> i) & 1);
            }
            self.push_lsb(rev, len);
        }
        fn lit(&mut self, sym: u32) {
            if sym <= 143 {
                self.push_msb(0x30 + sym, 8);
            } else if sym <= 255 {
                self.push_msb(0x190 + (sym - 144), 9);
            } else if sym <= 279 {
                self.push_msb(sym - 256, 7);
            } else {
                self.push_msb(0xC0 + (sym - 280), 8);
            }
        }
        fn match_pair(&mut self, len: usize, dist: usize) {
            const LEN_BASE: [u16; 29] = [
                3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83,
                99, 115, 131, 163, 195, 227, 258,
            ];
            const LEN_EXTRA: [u8; 29] = [
                0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5,
                0,
            ];
            const DIST_BASE: [u16; 30] = [
                1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769,
                1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
            ];
            const DIST_EXTRA: [u8; 30] = [
                0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11,
                12, 12, 13, 13,
            ];
            let mut lidx = 0usize;
            for i in (0..29).rev() {
                if len >= LEN_BASE[i] as usize {
                    lidx = i;
                    break;
                }
            }
            self.lit(257 + lidx as u32);
            if LEN_EXTRA[lidx] > 0 {
                self.push_lsb(
                    (len - LEN_BASE[lidx] as usize) as u32,
                    LEN_EXTRA[lidx] as u32,
                );
            }
            let mut didx = 0usize;
            for i in (0..30).rev() {
                if dist >= DIST_BASE[i] as usize {
                    didx = i;
                    break;
                }
            }
            self.push_msb(didx as u32, 5);
            if DIST_EXTRA[didx] > 0 {
                self.push_lsb(
                    (dist - DIST_BASE[didx] as usize) as u32,
                    DIST_EXTRA[didx] as u32,
                );
            }
        }
        fn finish(mut self) -> Vec<u8> {
            if self.bits > 0 {
                self.out.push((self.acc & 0xFF) as u8);
            }
            self.out
        }
    }

    const HASH_BITS: usize = 14;
    const HASH_SIZE: usize = 1 << HASH_BITS;
    const WINDOW: usize = 32_768;
    const WINDOW_MASK: usize = WINDOW - 1;
    let hash_at = |i: usize| -> usize {
        let v = (data[i] as u32) | ((data[i + 1] as u32) << 8) | ((data[i + 2] as u32) << 16);
        ((v.wrapping_mul(0x1E35_A7BD)) >> (32 - HASH_BITS)) as usize
    };
    let mut head = vec![u32::MAX; HASH_SIZE];
    // Previous-position chain indexed modulo the 32 KiB deflate window, so memory stays constant
    // regardless of how large the exported image is.
    let mut prev = vec![u32::MAX; WINDOW];

    let mut bw = BitWriter::new(data.len() / 2 + 16);
    bw.push_lsb(1, 1); // BFINAL = 1
    bw.push_lsb(1, 2); // BTYPE = 01 (fixed Huffman)

    let mut i = 0usize;
    while i < data.len() {
        let mut best_len = 0usize;
        let mut best_dist = 0usize;
        if i + 3 <= data.len() {
            let h = hash_at(i);
            let mut cand = head[h];
            let mut steps = 0usize;
            while cand != u32::MAX && steps < 16 {
                let ci = cand as usize;
                let dist = i.saturating_sub(ci);
                if dist == 0 || dist > WINDOW {
                    break;
                }
                let max_len = (data.len() - i).min(258);
                let mut mlen = 0usize;
                while mlen < max_len && data[ci + mlen] == data[i + mlen] {
                    mlen += 1;
                }
                if mlen >= 3 && mlen > best_len {
                    best_len = mlen;
                    best_dist = dist;
                    if best_len == 258 {
                        break;
                    }
                }
                cand = prev[ci & WINDOW_MASK];
                steps += 1;
            }
            prev[i & WINDOW_MASK] = head[h];
            head[h] = i as u32;
        }
        if best_len >= 3 {
            bw.match_pair(best_len, best_dist);
            let end = (i + best_len).min(data.len());
            let mut k = i + 1;
            while k < end && k + 3 <= data.len() {
                let h = hash_at(k);
                prev[k & WINDOW_MASK] = head[h];
                head[h] = k as u32;
                k += 1;
            }
            i = end;
        } else {
            bw.lit(data[i] as u32);
            i += 1;
        }
    }
    bw.lit(256); // end of block
    bw.finish()
}

#[cfg(any(not(target_arch = "wasm32"), test))]
fn write_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut crc = Crc32::new();
    crc.update(kind);
    crc.update(data);
    out.extend_from_slice(&crc.finish().to_be_bytes());
}

#[cfg(any(not(target_arch = "wasm32"), test))]
fn adler32(data: &[u8]) -> u32 {
    const MOD: u32 = 65_521;
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for chunk in data.chunks(5552) {
        for &byte in chunk {
            a += byte as u32;
            b += a;
        }
        a %= MOD;
        b %= MOD;
    }
    (b << 16) | a
}

#[cfg(any(not(target_arch = "wasm32"), test))]
const CRC32_TABLE: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
            k += 1;
        }
        table[i] = c;
        i += 1;
    }
    table
};

#[cfg(any(not(target_arch = "wasm32"), test))]
struct Crc32 {
    value: u32,
}

#[cfg(any(not(target_arch = "wasm32"), test))]
impl Crc32 {
    fn new() -> Self {
        Self { value: 0xFFFF_FFFF }
    }

    fn update(&mut self, data: &[u8]) {
        for &byte in data {
            self.value =
                (self.value >> 8) ^ CRC32_TABLE[((self.value ^ byte as u32) & 0xFF) as usize];
        }
    }

    fn finish(self) -> u32 {
        !self.value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc_and_adler_known_values() {
        // "IEND" CRC from the PNG specification is AE 42 60 82.
        let mut crc = Crc32::new();
        crc.update(b"IEND");
        assert_eq!(crc.finish(), 0xAE42_6082);
        assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
    }

    #[test]
    fn encodes_a_valid_png_shell() {
        let png = encode_png(2, 1, vec![255, 0, 0, 255, 0, 255, 0, 128]);
        assert_eq!(&png[..8], &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
        // IHDR width/height big endian at bytes 16..24
        assert_eq!(&png[16..20], &2u32.to_be_bytes());
        assert_eq!(&png[20..24], &1u32.to_be_bytes());
        // ends with an IEND chunk: length 0, type "IEND", CRC AE 42 60 82
        let tail = &png[png.len() - 12..];
        assert_eq!(
            tail,
            &[0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82]
        );
        // zlib header inside IDAT
        let idat = png.windows(4).position(|w| w == b"IDAT").unwrap();
        assert_eq!(png[idat + 4], 0x78);
    }

    #[test]
    fn compresses_repeated_terrain_pixels() {
        let (w, h) = (64u32, 64u32);
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                if x < 32 {
                    rgba.extend_from_slice(&[88, 130, 62, 255]);
                } else {
                    rgba.extend_from_slice(&[58, 92, 178, (200 + (y % 40)) as u8]);
                }
            }
        }
        let png = encode_png(w, h, rgba.clone());
        assert!(
            png.len() < rgba.len() / 4,
            "expected strong compression: {} vs {}",
            png.len(),
            rgba.len()
        );

        #[cfg(not(target_arch = "wasm32"))]
        {
            let idat_pos = png.windows(4).position(|w| w == b"IDAT").unwrap();
            let idat_len = u32::from_be_bytes([
                png[idat_pos - 4],
                png[idat_pos - 3],
                png[idat_pos - 2],
                png[idat_pos - 1],
            ]) as usize;
            let zlib_bytes = &png[idat_pos + 4..idat_pos + 4 + idat_len];
            let tmp = std::env::temp_dir().join("wayfinder_png_test.zlib");
            std::fs::write(&tmp, zlib_bytes).unwrap();
            let out = std::process::Command::new("python3")
                .args([
                    "-c",
                    &format!(
                        "import zlib,sys; raw=zlib.decompress(open({:?},'rb').read()); w,h={w},{h}; s=w*4; rows=[]; \nfor y in range(h):\n f=raw[y*(s+1)]; r=bytearray(raw[y*(s+1)+1:(y+1)*(s+1)])\n if f==1:\n  for i in range(4,s): r[i]=(r[i]+r[i-4])&255\n elif f!=0: sys.exit(2)\n rows.append(bytes(r))\nsys.stdout.buffer.write(b''.join(rows))",
                        tmp
                    ),
                ])
                .output()
                .expect("python3 zlib check");
            let _ = std::fs::remove_file(&tmp);
            assert!(
                out.status.success(),
                "python3 zlib decompress failed: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            assert_eq!(
                out.stdout, rgba,
                "decompressed PNG pixels do not match input!"
            );
        }
    }
}
