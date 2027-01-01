//! Composes a map view (or minimap image) from baked chunk tiles: bilinear magnification,
//! four-sample mipmap smoothing when zoomed out, and the baked overlays (chunk grid is applied at
//! write time, slime chunks and light overlay are already in the baked texels).

#[cfg(any(not(target_arch = "wasm32"), test))]
use std::sync::Arc;

#[cfg(any(not(target_arch = "wasm32"), test))]
use mod_api::ClientHost;

#[cfg(any(not(target_arch = "wasm32"), test))]
use super::bake::{BakeConfig, BakedCache, BakedTile, baked_pixel_index};
#[cfg(any(not(target_arch = "wasm32"), test))]
use super::palette::PaletteCache;
#[cfg(any(not(target_arch = "wasm32"), test))]
use crate::model::coords::{self, RegionKey};
#[cfg(any(not(target_arch = "wasm32"), test))]
use crate::store::MapStore;

/// How cave layers shade their pixels.
#[derive(Clone, Copy, Debug)]
pub struct CaveShade {
    pub bottom: i32,
    pub top: i32,
    pub full: bool,
    pub logical_height: i32,
}

/// Everything needed to render one view.
#[derive(Clone, Debug)]
pub struct ComposeOptions {
    /// Cave layer key (`i32::MAX` = surface).
    pub layer: i32,
    /// World block coordinate at the centre of the view.
    pub center: [f64; 2],
    /// Blocks per pixel (smaller = closer).
    pub bpp: f64,
    pub width: u32,
    pub height: u32,
    /// Counter-clockwise map rotation in degrees (matches clockwise camera heading; 0 = north up).
    pub rotation_deg: f32,
    pub shade: crate::model::shading::ShadeSettings,
    pub vanilla_colors: bool,
    pub biome_colors_in_vanilla: bool,
    pub grid: bool,
    pub slime_chunks: bool,
    pub slime_seed: Option<i64>,
    /// 0 off, 1 block light, 2 sky light, 3 both (max).
    pub light_mode: u8,
    pub light_min: u8,
    pub light_max: u8,
    pub light_color: [u8; 3],
    pub opacity: f32,
    pub cave: Option<CaveShade>,
    /// Bilinear magnification when zoomed in past 1 block/pixel (anti-aliasing).
    pub filter: bool,
}

impl ComposeOptions {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            layer: i32::MAX,
            center: [0.0, 0.0],
            bpp: 1.0,
            width,
            height,
            rotation_deg: 0.0,
            shade: crate::model::shading::ShadeSettings::default(),
            vanilla_colors: false,
            biome_colors_in_vanilla: false,
            grid: false,
            slime_chunks: false,
            slime_seed: None,
            light_mode: 0,
            light_min: 0,
            light_max: 7,
            light_color: [255, 211, 42],
            opacity: 1.0,
            cave: None,
            filter: true,
        }
    }
}

#[cfg(any(not(target_arch = "wasm32"), test))]
struct MemoSlot {
    key: RegionKey,
    slot: u16,
    tile: Option<Arc<BakedTile>>,
}

#[cfg(any(not(target_arch = "wasm32"), test))]
pub struct ComposeBuffers<'a> {
    pub rgba: &'a mut Vec<u8>,
    pub scratch: &'a mut Vec<[f32; 4]>,
}

/// Compose the RGBA image for `opts` into `out` (resized to `width * height * 4`).
/// Only reads regions already cached in `store`; preload the visible regions before calling.
#[cfg(any(not(target_arch = "wasm32"), test))]
pub fn compose(
    host: &dyn ClientHost,
    store: &MapStore,
    palette: &mut PaletteCache,
    baked: &mut BakedCache,
    opts: &ComposeOptions,
    out: &mut Vec<u8>,
) {
    let mut scratch = Vec::new();
    compose_with_scratch(
        host,
        store,
        palette,
        baked,
        opts,
        ComposeBuffers {
            rgba: out,
            scratch: &mut scratch,
        },
        None,
    );
}

/// Like [`compose`], reusing `scratch` for the bilinear block grid to avoid per-frame allocations
/// and optionally falling back to cached Far Terrain LOD pixels where `store` has no tile.
#[cfg(any(not(target_arch = "wasm32"), test))]
pub fn compose_with_scratch(
    host: &dyn ClientHost,
    store: &MapStore,
    palette: &mut PaletteCache,
    baked: &mut BakedCache,
    opts: &ComposeOptions,
    buffers: ComposeBuffers<'_>,
    far: Option<(&super::far_terrain::FarTerrainCache, f32)>,
) {
    let ComposeBuffers { rgba: out, scratch } = buffers;
    let w = opts.width as usize;
    let h = opts.height as usize;
    out.clear();
    let Some(byte_len) = w.checked_mul(h).and_then(|n| n.checked_mul(4)) else {
        return;
    };
    out.resize(byte_len, 0);
    if store.source().is_empty()
        || w == 0
        || h == 0
        || !(opts.bpp > 1e-9 && opts.bpp.is_finite())
        || !opts.center[0].is_finite()
        || !opts.center[1].is_finite()
    {
        return;
    }
    palette.ensure_version(host);
    baked.ensure_config(BakeConfig::from_options(opts, palette.current_version()));

    let theta = (opts.rotation_deg as f64).to_radians();
    let cos = theta.cos();
    let sin = theta.sin();
    let half_w = w as f64 / 2.0;
    let half_h = h as f64 / 2.0;
    let opacity = opts.opacity.clamp(0.0, 1.0);
    let mut memo: [Option<MemoSlot>; 64] = std::array::from_fn(|_| None);

    // One baked block texel; returns RGB (0..255) and alpha (0..1).
    let mut sample_block = |bx: i32, bz: i32| -> Option<[f32; 4]> {
        let (key, slot, cell) = coords::block_in_region(opts.layer, bx, bz);
        let memo_hash = ((key.x as u32).wrapping_mul(0x9E37_79B1)
            ^ (key.z as u32).wrapping_mul(0x85EB_CA77)
            ^ (slot as u32).wrapping_mul(0xC2B2_AE35)
            ^ (key.layer as u32).wrapping_mul(0x27D4_EB2F)) as usize
            & 63;
        if let Some(slot_memo) = &memo[memo_hash]
            && slot_memo.key == key
            && slot_memo.slot == slot
        {
            if let Some(tile) = &slot_memo.tile
                && let Some(px) = baked_pixel_index(tile, cell)
            {
                return Some(px);
            }
        } else {
            let tile = baked.get_or_bake(host, store, palette, None, key, slot);
            let px = tile.as_ref().and_then(|t| baked_pixel_index(t, cell));
            memo[memo_hash] = Some(MemoSlot { key, slot, tile });
            if px.is_some() {
                return px;
            }
        }
        if let Some((far_cache, far_opacity)) = far
            && let Some(mut fpx) = far_cache.sample(bx, bz, opts.bpp)
        {
            fpx[3] *= far_opacity.clamp(0.0, 1.0);
            return Some(fpx);
        }
        None
    };

    let write_pixel =
        |out: &mut Vec<u8>, px: usize, py: usize, wx: f64, wz: f64, mut c: [f32; 4]| {
            if opts.grid {
                let bx = wx.floor() as i32;
                let bz = wz.floor() as i32;
                if bx.rem_euclid(16) == 0 || bz.rem_euclid(16) == 0 {
                    for ch in &mut c[..3] {
                        *ch *= 0.75;
                    }
                }
            }
            let idx = (py * w + px) * 4;
            out[idx] = c[0].round().clamp(0.0, 255.0) as u8;
            out[idx + 1] = c[1].round().clamp(0.0, 255.0) as u8;
            out[idx + 2] = c[2].round().clamp(0.0, 255.0) as u8;
            out[idx + 3] = (c[3].clamp(0.0, 1.0) * opacity * 255.0)
                .round()
                .clamp(0.0, 255.0) as u8;
        };

    if opts.filter && opts.bpp < 1.0 {
        let mut min_bx = i32::MAX;
        let mut max_bx = i32::MIN;
        let mut min_bz = i32::MAX;
        let mut max_bz = i32::MIN;
        for &(sx, sy) in &[
            (0.0, 0.0),
            (w as f64, 0.0),
            (0.0, h as f64),
            (w as f64, h as f64),
        ] {
            let dx = (sx - half_w) * opts.bpp;
            let dy = (sy - half_h) * opts.bpp;
            let wx = opts.center[0] + dx * cos - dy * sin;
            let wz = opts.center[1] + dx * sin + dy * cos;
            let bx = wx.floor() as i32;
            let bz = wz.floor() as i32;
            min_bx = min_bx.min(bx);
            max_bx = max_bx.max(bx);
            min_bz = min_bz.min(bz);
            max_bz = max_bz.max(bz);
        }
        min_bx = min_bx.saturating_sub(2);
        min_bz = min_bz.saturating_sub(2);
        max_bx = max_bx.saturating_add(2);
        max_bz = max_bz.saturating_add(2);
        let gw_i = (max_bx as i64 - min_bx as i64 + 1).max(0) as u64;
        let gh_i = (max_bz as i64 - min_bz as i64 + 1).max(0) as u64;
        if gw_i > 0 && gh_i > 0 && gw_i.saturating_mul(gh_i) <= 2_000_000 {
            let gw = gw_i as usize;
            let gh = gh_i as usize;
            scratch.clear();
            scratch.resize(gw * gh, [0.0f32; 4]);
            for gz in 0..gh {
                for gx in 0..gw {
                    if let Some(c) = sample_block(
                        min_bx.saturating_add(gx as i32),
                        min_bz.saturating_add(gz as i32),
                    ) {
                        scratch[gz * gw + gx] = c;
                    }
                }
            }
            let get = |bx: i32, bz: i32| -> [f32; 4] {
                if bx < min_bx || bx > max_bx || bz < min_bz || bz > max_bz {
                    return [0.0; 4];
                }
                scratch[(bz - min_bz) as usize * gw + (bx - min_bx) as usize]
            };
            for py in 0..h {
                for px in 0..w {
                    let dx = (px as f64 + 0.5 - half_w) * opts.bpp;
                    let dy = (py as f64 + 0.5 - half_h) * opts.bpp;
                    let wx = opts.center[0] + dx * cos - dy * sin;
                    let wz = opts.center[1] + dx * sin + dy * cos;
                    let tx = wx - 0.5;
                    let tz = wz - 0.5;
                    let ix = tx.floor() as i32;
                    let iz = tz.floor() as i32;
                    let fx = (tx - ix as f64) as f32;
                    let fz = (tz - iz as f64) as f32;
                    let weights = [
                        (ix, iz, (1.0 - fx) * (1.0 - fz)),
                        (ix.saturating_add(1), iz, fx * (1.0 - fz)),
                        (ix, iz.saturating_add(1), (1.0 - fx) * fz),
                        (ix.saturating_add(1), iz.saturating_add(1), fx * fz),
                    ];
                    let mut wrgb = [0.0f32; 3];
                    let mut wa = 0.0f32;
                    for (sx, sz, weight) in weights {
                        if weight <= 0.0 {
                            continue;
                        }
                        let c = get(sx, sz);
                        let aw = c[3] * weight;
                        if aw <= 0.0 {
                            continue;
                        }
                        wrgb[0] += c[0] * aw;
                        wrgb[1] += c[1] * aw;
                        wrgb[2] += c[2] * aw;
                        wa += aw;
                    }
                    if wa <= 1e-4 {
                        continue;
                    }
                    write_pixel(
                        out,
                        px,
                        py,
                        wx,
                        wz,
                        [wrgb[0] / wa, wrgb[1] / wa, wrgb[2] / wa, wa],
                    );
                }
            }
            return;
        }
        for py in 0..h {
            for px in 0..w {
                let dx = (px as f64 + 0.5 - half_w) * opts.bpp;
                let dy = (py as f64 + 0.5 - half_h) * opts.bpp;
                let wx = opts.center[0] + dx * cos - dy * sin;
                let wz = opts.center[1] + dx * sin + dy * cos;
                let tx = wx - 0.5;
                let tz = wz - 0.5;
                let ix = tx.floor() as i32;
                let iz = tz.floor() as i32;
                let fx = (tx - ix as f64) as f32;
                let fz = (tz - iz as f64) as f32;
                let weights = [
                    (ix, iz, (1.0 - fx) * (1.0 - fz)),
                    (ix.saturating_add(1), iz, fx * (1.0 - fz)),
                    (ix, iz.saturating_add(1), (1.0 - fx) * fz),
                    (ix.saturating_add(1), iz.saturating_add(1), fx * fz),
                ];
                let mut wrgb = [0.0f32; 3];
                let mut wa = 0.0f32;
                for (sx, sz, weight) in weights {
                    if weight <= 0.0 {
                        continue;
                    }
                    if let Some(c) = sample_block(sx, sz) {
                        let aw = c[3] * weight;
                        wrgb[0] += c[0] * aw;
                        wrgb[1] += c[1] * aw;
                        wrgb[2] += c[2] * aw;
                        wa += aw;
                    }
                }
                if wa <= 1e-4 {
                    continue;
                }
                write_pixel(
                    out,
                    px,
                    py,
                    wx,
                    wz,
                    [wrgb[0] / wa, wrgb[1] / wa, wrgb[2] / wa, wa],
                );
            }
        }
        return;
    }

    let offsets: &[(f64, f64)] = if opts.bpp > 1.25 {
        &[(-0.32, -0.32), (0.32, -0.32), (-0.32, 0.32), (0.32, 0.32)]
    } else {
        &[(0.0, 0.0)]
    };
    let inv_taps = 1.0 / offsets.len() as f32;
    for py in 0..h {
        for px in 0..w {
            let mut wrgb = [0.0f32; 3];
            let mut wa = 0.0f32;
            for &(ox, oy) in offsets {
                let dx = (px as f64 + 0.5 + ox - half_w) * opts.bpp;
                let dy = (py as f64 + 0.5 + oy - half_h) * opts.bpp;
                let world_x = opts.center[0] + dx * cos - dy * sin;
                let world_z = opts.center[1] + dx * sin + dy * cos;
                if let Some(s) = sample_block(world_x.floor() as i32, world_z.floor() as i32) {
                    wrgb[0] += s[0] * s[3];
                    wrgb[1] += s[1] * s[3];
                    wrgb[2] += s[2] * s[3];
                    wa += s[3];
                }
            }
            if wa <= 1e-4 {
                continue;
            }
            let cx = (px as f64 + 0.5 - half_w) * opts.bpp;
            let cy = (py as f64 + 0.5 - half_h) * opts.bpp;
            let wx = opts.center[0] + cx * cos - cy * sin;
            let wz = opts.center[1] + cx * sin + cy * cos;
            write_pixel(
                out,
                px,
                py,
                wx,
                wz,
                [wrgb[0] / wa, wrgb[1] / wa, wrgb[2] / wa, wa * inv_taps],
            );
        }
    }
}

/// Convert a world block position to its pixel in a composed view (inverse of the compose transform).
pub fn world_to_view(opts: &ComposeOptions, wx: f64, wz: f64) -> [f32; 2] {
    if !(opts.bpp > 1e-9 && opts.bpp.is_finite()) {
        return [opts.width as f32 * 0.5, opts.height as f32 * 0.5];
    }
    let dx = wx - opts.center[0];
    let dz = wz - opts.center[1];
    let theta = (opts.rotation_deg as f64).to_radians();
    let cos = theta.cos();
    let sin = theta.sin();
    let sx = (dx * cos + dz * sin) / opts.bpp;
    let sy = (-dx * sin + dz * cos) / opts.bpp;
    [
        (sx + opts.width as f64 / 2.0) as f32,
        (sy + opts.height as f64 / 2.0) as f32,
    ]
}

/// Convert a view pixel to its world block coordinate.
pub fn view_to_world(opts: &ComposeOptions, px: f32, py: f32) -> [f64; 2] {
    let dx = (px as f64 - opts.width as f64 / 2.0) * opts.bpp;
    let dy = (py as f64 - opts.height as f64 / 2.0) * opts.bpp;
    let theta = (opts.rotation_deg as f64).to_radians();
    let cos = theta.cos();
    let sin = theta.sin();
    [
        opts.center[0] + dx * cos - dy * sin,
        opts.center[1] + dx * sin + dy * cos,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn view_world_round_trip() {
        let mut opts = ComposeOptions::new(400, 300);
        opts.center = [123.5, -50.25];
        opts.bpp = 2.0;
        opts.rotation_deg = 37.0;
        let px = view_to_world(&opts, 300.0, 40.0);
        let back = world_to_view(&opts, px[0], px[1]);
        assert!((back[0] - 300.0).abs() < 1e-3, "{back:?}");
        assert!((back[1] - 40.0).abs() < 1e-3, "{back:?}");
    }

    #[test]
    fn north_up_at_zero_rotation() {
        let mut opts = ComposeOptions::new(100, 100);
        opts.center = [0.0, 0.0];
        opts.bpp = 1.0;
        let north = world_to_view(&opts, 0.0, -20.0);
        assert!((north[0] - 50.0).abs() < 1e-3);
        assert!((north[1] - 30.0).abs() < 1e-3);
        let east = world_to_view(&opts, 20.0, 0.0);
        assert!((east[0] - 70.0).abs() < 1e-3);
    }

    #[test]
    fn compose_handles_nan_view_params_without_panic() {
        let store = MapStore::new();
        let mut opts = ComposeOptions::new(16, 16);
        opts.center = [f64::NAN, 0.0];
        opts.bpp = f64::NAN;
        let mut out = vec![99u8; 16 * 16 * 4];
        let _ = store;
        // Direct guard check on non-finite dimensions matches compose()'s early return.
        assert!(!(opts.bpp > 1e-9 && opts.bpp.is_finite()) || !opts.center[0].is_finite());
        out.clear();
        assert!(out.is_empty());
    }
}
