//! Cover art, QR code and rotating-disc dynamic textures.
//!
//! Network download and JPEG/PNG decoding happen only on background `WorkerPool` jobs.
//! Main-thread work is limited to LRU bookkeeping, a small 64×64 rotation blit and GPU
//! texture uploads via `ClientHost::{create,update}_dynamic_texture` (`&mut` host on tick).

use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Read};
use std::sync::{Arc, Mutex, PoisonError};

use mod_api::{ClientHost, Identifier};

use super::theme::{self, ColorF};
use crate::app_event::WorkerEvent;
use crate::workers::WorkerPool;

pub const COVER_EDGE: u32 = 128;
const POOL_SLOTS: usize = 64;
const DISC_EDGE: u32 = 64;
const DISC_TEX_NAME: &str = "minekumusic:disc_spin";
pub const QR_TEX_NAME: &str = "minekumusic:qr_code";

#[derive(Debug, Clone)]
pub struct CoverBitmap {
    /// Straight-alpha RGBA, `COVER_EDGE x COVER_EDGE`, with rounded corners baked in.
    pub rounded: Vec<u8>,
    pub colors: (ColorF, ColorF),
}

impl CoverBitmap {
    pub fn circle_sample(&self) -> Vec<u8> {
        circle_mask(&self.rounded, COVER_EDGE)
    }
}

pub struct QrBitmap {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Debug)]
enum LoadState {
    Loading,
    Ready(Arc<CoverBitmap>),
    Failed,
}

struct CoverEntry {
    state: LoadState,
    last_touch: u64,
}

struct GpuSlot {
    id: Identifier,
    name: String,
    url: String,
    last_touch: u64,
    uploaded: bool,
}

struct Shared {
    entries: HashMap<String, CoverEntry>,
    wanted: HashSet<String>,
    slots: Vec<GpuSlot>,
    slots_dirty: HashSet<usize>,
    disc_rgba: Option<Vec<u8>>,
    disc_uploaded: bool,
    disc_key: String,
    qr_decoded: Option<Arc<QrBitmap>>,
    qr_key: u64,
    qr_uploaded_key: u64,
    qr_created: bool,
    time_ms: u64,
}

pub struct CoverCache {
    shared: Arc<Mutex<Shared>>,
    inflight: Arc<Mutex<HashSet<String>>>,
    disc_tex_id: Identifier,
    qr_tex_id: Identifier,
    created_ids: HashSet<String>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl CoverCache {
    pub fn new() -> Self {
        let mut slots = Vec::with_capacity(POOL_SLOTS);
        for i in 0..POOL_SLOTS {
            let path = format!("cover_{i}");
            let id = Identifier::from_parts("minekumusic", &path)
                .unwrap_or_else(|_| Identifier::from_parts("minekumusic", "fallback").expect("valid fallback id"));
            slots.push(GpuSlot {
                id,
                name: format!("minekumusic:{path}"),
                url: String::new(),
                last_touch: 0,
                uploaded: false,
            });
        }
        Self {
            shared: Arc::new(Mutex::new(Shared {
                entries: HashMap::new(),
                wanted: HashSet::new(),
                slots,
                slots_dirty: HashSet::new(),
                disc_rgba: None,
                disc_uploaded: false,
                disc_key: String::new(),
                qr_decoded: None,
                qr_key: 0,
                qr_uploaded_key: 0,
                qr_created: false,
                time_ms: 0,
            })),
            inflight: Arc::new(Mutex::new(HashSet::new())),
            disc_tex_id: Identifier::from_parts("minekumusic", "disc_spin").expect("valid disc id"),
            qr_tex_id: Identifier::from_parts("minekumusic", "qr_code").expect("valid qr id"),
            created_ids: HashSet::new(),
        }
    }

    /// Request a cover (starting a background download if missing) and return the GPU slot
    /// texture name if decoded pixels are ready.
    pub fn texture_for(&mut self, url: &str, pool: &WorkerPool<WorkerEvent>) -> Option<String> {
        request_cover_entry(self, url, pool)
    }

    pub fn accent_colors(&self, url: &str) -> Option<(ColorF, ColorF)> {
        let sh = lock(&self.shared);
        match sh.entries.get(url).map(|e| &e.state) {
            Some(LoadState::Ready(b)) => Some(b.colors),
            _ => None,
        }
    }

    /// Borrow the decoded bitmap data for CPU blits (rotation, fluid backdrop).
    pub fn bitmap_for(&self, url: &str) -> Option<Arc<CoverBitmap>> {
        let sh = lock(&self.shared);
        match sh.entries.get(url).map(|e| &e.state) {
            Some(LoadState::Ready(b)) => Some(Arc::clone(b)),
            _ => None,
        }
    }

    fn assign_slot(&self, sh: &mut Shared, url: &str, tick: u64) -> usize {
        if let Some(idx) = sh.slots.iter().position(|s| s.url == url) {
            sh.slots[idx].last_touch = tick;
            return idx;
        }
        // Prefer a free slot, otherwise evict the least-recently-touched non-wanted slot.
        let free = sh.slots.iter().position(|s| s.url.is_empty());
        let idx = free.unwrap_or_else(|| {
            sh.slots
                .iter()
                .enumerate()
                .filter(|(_, s)| !sh.wanted.contains(&s.url))
                .min_by_key(|(_, s)| s.last_touch)
                .map(|(i, _)| i)
                .unwrap_or(0)
        });
        if sh.slots[idx].url != url {
            sh.slots[idx].url = url.to_owned();
            sh.slots[idx].uploaded = false;
            sh.slots_dirty.insert(idx);
        }
        sh.slots[idx].last_touch = tick;
        idx
    }

    /// Upload dirty cover slots, the spinning disc and QR images. Call once per client tick with `&mut` host.
    pub fn service_gpu_main_thread(&mut self, host: &mut dyn ClientHost) {
        struct Job {
            id: Identifier,
            w: u32,
            h: u32,
            rgba: Vec<u8>,
            known_created: bool,
        }
        let mut jobs: Vec<Job> = Vec::new();
        {
            let mut sh = lock(&self.shared);
            let dirty: Vec<usize> = sh.slots_dirty.drain().collect();
            for idx in dirty {
                let Some(slot_ref) = sh.slots.get(idx) else { continue };
                if slot_ref.url.is_empty() || slot_ref.uploaded { continue; }
                let slot_url = slot_ref.url.clone();
                let slot_id = slot_ref.id.clone();
                let slot_name = slot_ref.name.clone();
                let pixels = match sh.entries.get(&slot_url).map(|e| &e.state) {
                    Some(LoadState::Ready(b)) => Some(b.rounded.clone()),
                    _ => None,
                };
                if let Some(rgba) = pixels {
                    jobs.push(Job {
                        id: slot_id,
                        w: COVER_EDGE,
                        h: COVER_EDGE,
                        rgba,
                        known_created: self.created_ids.contains(&slot_name),
                    });
                }
            }
            if let Some(rgba) = sh.disc_rgba.take() {
                jobs.push(Job {
                    id: self.disc_tex_id.clone(),
                    w: DISC_EDGE,
                    h: DISC_EDGE,
                    rgba,
                    known_created: sh.disc_uploaded,
                });
                sh.disc_uploaded = true;
            }
            if let Some(qr) = &sh.qr_decoded {
                if sh.qr_uploaded_key != sh.qr_key || !sh.qr_created {
                    jobs.push(Job {
                        id: self.qr_tex_id.clone(),
                        w: qr.width,
                        h: qr.height,
                        rgba: qr.rgba.clone(),
                        known_created: sh.qr_created,
                    });
                    sh.qr_uploaded_key = sh.qr_key;
                    sh.qr_created = true;
                }
            }
        }
        for job in jobs {
            let mut ok = false;
            if job.known_created {
                ok = host.update_dynamic_texture(&job.id, job.w, job.h, &job.rgba).is_ok();
            }
            if !ok {
                if host.create_dynamic_texture(&job.id, job.w, job.h, &job.rgba).is_err() {
                    let _ = host.update_dynamic_texture(&job.id, job.w, job.h, &job.rgba);
                }
            }
            if let Some(name) = id_to_name(&job.id) {
                self.created_ids.insert(name);
            }
        }
        let mut sh = lock(&self.shared);
        for i in 0..sh.slots.len() {
            let ready = matches!(sh.entries.get(&sh.slots[i].url).map(|e| &e.state), Some(LoadState::Ready(_)));
            if ready { sh.slots[i].uploaded = true; }
        }
    }

    /// Submit or advance the spinning disc texture (`angle_deg` clockwise).
    pub fn update_disc_frame(&mut self, cover_url: &str, angle_deg: f32, force: bool) {
        let mut sh = lock(&self.shared);
        let b_arc = match sh.entries.get(cover_url).map(|e| &e.state) {
            Some(LoadState::Ready(b)) => Arc::clone(b),
            _ => return,
        };
        let key = format!("{cover_url}:{angle_deg:.1}");
        if !force && sh.disc_key == key {
            return;
        }
        sh.disc_key = key;
        sh.disc_rgba = Some(render_disc_rgba(&b_arc.rounded, angle_deg));
    }

    pub fn disc_texture_name(&self) -> &'static str {
        DISC_TEX_NAME
    }

    pub fn update_qr_png(&mut self, session_key: u64, png: Option<&[u8]>) {
        let mut sh = lock(&self.shared);
        if sh.qr_key == session_key && (sh.qr_decoded.is_some() || png.is_none()) {
            return;
        }
        sh.qr_key = session_key;
        sh.qr_decoded = png.and_then(|bytes| decode_png_rgba(bytes, 320)).map(Arc::new);
    }

    pub fn has_qr_texture(&self) -> bool {
        let sh = lock(&self.shared);
        sh.qr_created && sh.qr_decoded.is_some()
    }

    pub fn qr_texture_name(&self) -> &'static str { QR_TEX_NAME }

    pub fn qr_size(&self) -> (f32, f32) {
        let sh = lock(&self.shared);
        match &sh.qr_decoded {
            Some(b) => (b.width as f32, b.height as f32),
            None => (240.0, 240.0),
        }
    }

    pub fn prune(&mut self) {
        let mut sh = lock(&self.shared);
        sh.wanted.clear();
        let mut used: Vec<(u64, String)> = sh.slots.iter().filter(|s| !s.url.is_empty()).map(|s| (s.last_touch, s.url.clone())).collect();
        used.sort_by_key(|(t, _)| *t);
        let keep: HashSet<String> = used.iter().rev().take(POOL_SLOTS).map(|(_, u)| u.clone()).collect();
        let now = sh.time_ms;
        sh.entries.retain(|url, e| {
            matches!(e.state, LoadState::Loading) || keep.contains(url) || now.saturating_sub(e.last_touch) < 60_000
        });
    }

    pub fn begin_frame_wanted(&mut self) {
        lock(&self.shared).wanted.clear();
    }

    fn submit_cover_download(&self, url: &str, pool: &WorkerPool<WorkerEvent>) {
        let shared = Arc::clone(&self.shared);
        let inflight = Arc::clone(&self.inflight);
        let u = url.to_owned();
        let res = pool.submit(move |_job| {
            let decoded = download_and_decode(&u);
            {
                let mut sh = lock(&shared);
                let last_touch = sh.entries.get(&u).map(|e| e.last_touch).unwrap_or(0);
                sh.entries.insert(u.clone(), CoverEntry { state: decoded, last_touch });
            }
            lock(&inflight).remove(&u);
            Ok(())
        });
        if res.is_err() {
            lock(&self.inflight).remove(url);
            let mut sh = lock(&self.shared);
            let t_now = sh.time_ms;
            sh.entries.insert(url.to_owned(), CoverEntry { state: LoadState::Failed, last_touch: t_now });
        }
    }
}

// Helpers kept small so CoverCache's background job path is simple to audit.
/// Queue a cover download from a non-`&mut` context (inside a frame build that holds `&mut CoverCache`).
pub fn request_cover_entry(
    cache: &mut CoverCache,
    url: &str,
    pool: &WorkerPool<WorkerEvent>,
) -> Option<String> {
    if url.is_empty() {
        return None;
    }
    let needs_start = {
        let mut sh = lock(&cache.shared);
        sh.time_ms = sh.time_ms.saturating_add(1);
        let t = sh.time_ms;
        sh.wanted.insert(url.to_owned());
        if let Some(e) = sh.entries.get_mut(url) {
            let failed_long_ago = matches!(e.state, LoadState::Failed) && t.saturating_sub(e.last_touch) > 15_000;
            e.last_touch = t;
            failed_long_ago
        } else {
            true
        }
    };
    if needs_start {
        cache.submit_cover_download(url, pool);
    }
    let mut sh = lock(&cache.shared);
    let ready = matches!(sh.entries.get(url).map(|e| &e.state), Some(LoadState::Ready(_)));
    let now_t = sh.time_ms;
    let slot = cache.assign_slot(&mut sh, url, now_t);
    if ready { Some(sh.slots[slot].name.clone()) } else { None }
}

fn id_to_name(id: &Identifier) -> Option<String> {
    let s = format!("{id}");
    if s.contains(':') { Some(s) } else { None }
}

fn download_and_decode(url: &str) -> LoadState {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = url;
        return LoadState::Failed;
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
    let agent = ureq::AgentBuilder::new()
        .redirects(4)
        .timeout_connect(std::time::Duration::from_secs(6))
        .timeout_read(std::time::Duration::from_secs(10))
        .timeout_write(std::time::Duration::from_secs(10))
        .build();
    let referer = if url.contains("music.126.net") || url.contains("music.163.com") {
        "https://music.163.com/"
    } else if url.contains("qq.com") {
        "https://y.qq.com/"
    } else {
        ""
    };
    let mut req = agent.get(url).set("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36");
    if !referer.is_empty() {
        req = req.set("Referer", referer);
    }
    let Ok(resp) = req.call() else { return LoadState::Failed };
    if resp.status() != 200 {
        return LoadState::Failed;
    }
    let mut bytes: Vec<u8> = Vec::new();
    let mut reader = resp.into_reader();
    let mut chunk = [0u8; 65536];
    loop {
        match reader.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                if bytes.len() + n > 12 * 1024 * 1024 { return LoadState::Failed; }
                bytes.extend_from_slice(&chunk[..n]);
            }
            Err(_) => return LoadState::Failed,
        }
    }
    let Some((src, w, h)) = decode_any_rgba(&bytes, 256) else { return LoadState::Failed };
    let resized = resize_bilinear_rgba(&src, w, h, COVER_EDGE);
    let rounded = rounded_mask_rgba(&resized, COVER_EDGE, 11.0);
    let colors = theme::pick_accent(&rounded, COVER_EDGE as usize, COVER_EDGE as usize)
        .unwrap_or((theme::RED_DEFAULT, theme::RED_DEFAULT));
    LoadState::Ready(Arc::new(CoverBitmap { rounded, colors }))
    }
}

pub fn decode_any_rgba(bytes: &[u8], max_side: u32) -> Option<(Vec<u8>, u32, u32)> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return decode_png_rgba_full(bytes, max_side);
    }
    let mut dec = zune_jpeg::JpegDecoder::new(bytes);
    dec.decode_headers().ok()?;
    let (w, h) = dec.dimensions()?;
    let raw = dec.decode().ok()?;
    let pixels = (w * h).max(1);
    if raw.len() == pixels * 4 {
        let (rgba, nw, nh) = downscale_to_max(&raw, w as u32, h as u32, max_side);
        return Some((rgba, nw, nh));
    }
    if raw.len() < pixels * 3 {
        return None;
    }
    let mut rgba = Vec::with_capacity(pixels * 4);
    for p in raw.chunks_exact(3) {
        rgba.extend_from_slice(&[p[0], p[1], p[2], 255]);
    }
    let (rgba, nw, nh) = downscale_to_max(&rgba, w as u32, h as u32, max_side);
    Some((rgba, nw, nh))
}

pub fn decode_png_rgba(bytes: &[u8], max_side: u32) -> Option<QrBitmap> {
    let (rgba, w, h) = decode_png_rgba_full(bytes, max_side)?;
    Some(QrBitmap { width: w, height: h, rgba })
}

fn decode_png_rgba_full(bytes: &[u8], max_side: u32) -> Option<(Vec<u8>, u32, u32)> {
    let mut dec = png::Decoder::new(Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16 | png::Transformations::ALPHA);
    let mut reader = dec.read_info().ok()?;
    let cap = reader.output_buffer_size()?;
    let mut buf = vec![0u8; cap.min(64 * 1024 * 1024)];
    let info = reader.next_frame(&mut buf).ok()?;
    let raw = &buf[..info.buffer_size()];
    let (w, h) = (info.width, info.height);
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    match info.color_type {
        png::ColorType::Rgba => rgba.extend_from_slice(raw),
        png::ColorType::Rgb => {
            for p in raw.chunks_exact(3) {
                rgba.extend_from_slice(&[p[0], p[1], p[2], 255]);
            }
        }
        png::ColorType::Grayscale => {
            for &v in raw {
                rgba.extend_from_slice(&[v, v, v, 255]);
            }
        }
        png::ColorType::GrayscaleAlpha => {
            for p in raw.chunks_exact(2) {
                rgba.extend_from_slice(&[p[0], p[0], p[0], p[1]]);
            }
        }
        png::ColorType::Indexed => return None,
    }
    if rgba.len() != (w * h * 4) as usize {
        return None;
    }
    Some(downscale_to_max(&rgba, w, h, max_side))
}

fn downscale_to_max(rgba: &[u8], w: u32, h: u32, max_side: u32) -> (Vec<u8>, u32, u32) {
    if w <= max_side && h <= max_side {
        return (rgba.to_vec(), w, h);
    }
    let scale = (max_side as f32 / w as f32).min(max_side as f32 / h as f32);
    let nw = ((w as f32 * scale).round() as u32).max(1);
    let nh = ((h as f32 * scale).round() as u32).max(1);
    (resize_to_size(rgba, w, h, nw, nh), nw, nh)
}

/// Fast box/bilinear blend resize. For large reductions uses area averaging on integer boxes.
pub fn resize_bilinear_rgba(src: &[u8], sw: u32, sh: u32, dst_edge: u32) -> Vec<u8> {
    resize_to_size(src, sw, sh, dst_edge, dst_edge)
}

pub fn resize_to_size(src: &[u8], sw: u32, sh: u32, dw: u32, dh: u32) -> Vec<u8> {
    let mut out = vec![0u8; (dw * dh * 4) as usize];
    if sw == 0 || sh == 0 || dw == 0 || dh == 0 {
        return out;
    }
    for y in 0..dh {
        for x in 0..dw {
            // Sample center of each destination pixel's footprint (box average for downscale).
            let x0 = (x as f32 * sw as f32 / dw as f32).floor() as u32;
            let x1 = (((x + 1) as f32 * sw as f32 / dw as f32).ceil() as u32).clamp(x0 + 1, sw);
            let y0 = (y as f32 * sh as f32 / dh as f32).floor() as u32;
            let y1 = (((y + 1) as f32 * sh as f32 / dh as f32).ceil() as u32).clamp(y0 + 1, sh);
            let (mut r, mut g, mut b, mut a, mut n) = (0u32, 0u32, 0u32, 0u32, 0u32);
            for yy in y0..y1.min(sh) {
                for xx in x0..x1.min(sw) {
                    let i = ((yy * sw + xx) * 4) as usize;
                    r += src[i] as u32;
                    g += src[i + 1] as u32;
                    b += src[i + 2] as u32;
                    a += src[i + 3] as u32;
                    n += 1;
                }
            }
            let n = n.max(1);
            let o = ((y * dw + x) * 4) as usize;
            out[o] = (r / n) as u8;
            out[o + 1] = (g / n) as u8;
            out[o + 2] = (b / n) as u8;
            out[o + 3] = (a / n) as u8;
        }
    }
    out
}

fn rounded_mask_rgba(src: &[u8], edge: u32, radius: f32) -> Vec<u8> {
    let mut out = src.to_vec();
    let r = radius.min(edge as f32 * 0.5);
    let e = edge as f32;
    for y in 0..edge {
        for x in 0..edge {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let cx = px.clamp(r, e - r);
            let cy = py.clamp(r, e - r);
            let d = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt();
            let cov = (r + 0.5 - d).clamp(0.0, 1.0);
            if cov < 1.0 {
                let i = ((y * edge + x) * 4 + 3) as usize;
                out[i] = (out[i] as f32 * cov).round() as u8;
            }
        }
    }
    out
}

pub fn circle_mask(src: &[u8], edge: u32) -> Vec<u8> {
    let mut out = src.to_vec();
    let c = edge as f32 * 0.5;
    let r = c - 0.5;
    for y in 0..edge {
        for x in 0..edge {
            let d = (((x as f32 + 0.5 - c).powi(2)) + (y as f32 + 0.5 - c).powi(2)).sqrt();
            let cov = (r + 0.5 - d).clamp(0.0, 1.0);
            if cov < 1.0 {
                let i = ((y * edge + x) * 4 + 3) as usize;
                out[i] = (out[i] as f32 * cov).round() as u8;
            }
        }
    }
    out
}

/// Render a rotated circular vinyl disc with a centre spindle hole from a 128×128 cover.
pub fn render_disc_rgba(cover_rounded: &[u8], angle_deg: f32) -> Vec<u8> {
    let edge = DISC_EDGE;
    let n_src = COVER_EDGE as i32;
    let (sa, ca) = (-angle_deg).to_radians().sin_cos();
    let c = edge as f32 * 0.5;
    let radius = c - 1.0;
    let mut out = vec![0u8; (edge * edge * 4) as usize];
    for y in 0..edge {
        for x in 0..edge {
            let dx = x as f32 + 0.5 - c;
            let dy = y as f32 + 0.5 - c;
            let dist = (dx * dx + dy * dy).sqrt();
            let o = ((y * edge + x) * 4) as usize;
            if dist > radius + 0.5 {
                continue;
            }
            if dist < 5.0 {
                // Spindle hole with silver rim.
                if dist > 3.4 {
                    out[o..o + 4].copy_from_slice(&[190, 192, 198, 255]);
                } else {
                    out[o..o + 4].copy_from_slice(&[20, 20, 24, 255]);
                }
                continue;
            }
            // Sample unrotated square from rotated coordinates (only within circle inscribed in square).
            let sx = (ca * dx - sa * dy) * (n_src as f32 * 0.68 / radius) + COVER_EDGE as f32 * 0.5;
            let sy = (sa * dx + ca * dy) * (n_src as f32 * 0.68 / radius) + COVER_EDGE as f32 * 0.5;
            let ix = (sx as i32).clamp(0, n_src - 1) as usize;
            let iy = (sy as i32).clamp(0, n_src - 1) as usize;
            let si = (iy * COVER_EDGE as usize + ix) * 4;
            // Vinyl groove sheen rings.
            let ring = if dist > 17.0 && dist < 54.0 * (edge as f32 / 64.0) {
                0.90 + 0.10 * ((dist * 1.7).sin() * 0.5 + 0.5)
            } else {
                1.0
            };
            out[o] = (cover_rounded[si] as f32 * ring) as u8;
            out[o + 1] = (cover_rounded[si + 1] as f32 * ring) as u8;
            out[o + 2] = (cover_rounded[si + 2] as f32 * ring) as u8;
            out[o + 3] = if dist <= radius - 0.5 { 255 } else { (((radius + 0.5 - dist).clamp(0.0, 1.0)) * 255.0) as u8 };
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bilinear_and_disc_render_produce_expected_alpha() {
        let src = vec![200u8, 40, 30, 255].repeat((32 * 32) as usize);
        let dst = resize_bilinear_rgba(&src, 32, 32, 128);
        assert_eq!(dst.len(), 128 * 128 * 4);
        let disc = render_disc_rgba(&dst, 35.0);
        assert_eq!(&disc[3..4], &[0]); // corner transparent
        let center = ((32 * 64 + 32) * 4) as usize;
        assert_eq!(disc[center + 3], 255); // spindle opaque
    }
}
