//! Incremental map PNG export: composes strips across ticks and encodes PNG off the game thread.

#[cfg(not(target_arch = "wasm32"))]
use std::collections::VecDeque;
#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::mpsc::{self, Receiver, SyncSender};
#[cfg(not(target_arch = "wasm32"))]
use std::time::{Duration, Instant};

use mod_api::ClientHost;

#[cfg(not(target_arch = "wasm32"))]
use crate::render::compose::ComposeOptions;
use crate::state::AtlasState;

#[cfg(not(target_arch = "wasm32"))]
use super::{disk_region_bounds, encode_png, unique_export_name, write_atomic};

#[cfg(not(target_arch = "wasm32"))]
const STRIP_H_SMALL: u32 = 128;
#[cfg(not(target_arch = "wasm32"))]
const STRIP_H_MEDIUM: u32 = 64;
#[cfg(not(target_arch = "wasm32"))]
const STRIP_H_LARGE: u32 = 32;
#[cfg(not(target_arch = "wasm32"))]
const LOAD_BUDGET: usize = 4;
#[cfg(not(target_arch = "wasm32"))]
const LOAD_TIME_BUDGET: Duration = Duration::from_micros(1500);
#[cfg(not(target_arch = "wasm32"))]
const WORK_BUDGET: Duration = Duration::from_millis(2);

pub struct PendingExport {
    #[cfg(not(target_arch = "wasm32"))]
    live_view: bool,
    #[cfg(not(target_arch = "wasm32"))]
    region_cap: usize,
    #[cfg(not(target_arch = "wasm32"))]
    sub_rgba: Vec<u8>,
    #[cfg(not(target_arch = "wasm32"))]
    state: State,
}

type ExportResult = Result<(u32, u32, String), String>;
#[cfg(not(target_arch = "wasm32"))]
type TileMessage = (u32, u32, Vec<u8>, String);

#[cfg(not(target_arch = "wasm32"))]
enum State {
    Compose(Box<ComposeJob>),
    Waiting(Receiver<ExportResult>),
}

#[cfg(not(target_arch = "wasm32"))]
struct ComposeJob {
    specs: VecDeque<TileSpec>,
    current: Option<TileWork>,
    single: bool,
    worker_tx: Option<SyncSender<TileMessage>>,
    pending_send: Option<TileMessage>,
    done_rx: Option<Receiver<ExportResult>>,
    dir: PathBuf,
    err_dir_tmpl: String,
    err_write_tmpl: String,
}

#[cfg(not(target_arch = "wasm32"))]
struct TileSpec {
    world_min_x: f64,
    world_min_z: f64,
    width: u32,
    height: u32,
    stem: String,
    opts: ComposeOptions,
}

#[cfg(not(target_arch = "wasm32"))]
struct TileWork {
    spec: TileSpec,
    rgba: Vec<u8>,
    next_sy: u32,
    sub_sx: u32,
}

#[cfg(not(target_arch = "wasm32"))]
enum Advance {
    Progress,
    Waiting,
    Done,
}

#[cfg(not(target_arch = "wasm32"))]
impl PendingExport {
    pub fn step(&mut self, host: &dyn ClientHost, st: &mut AtlasState) -> Option<ExportResult> {
        let started = Instant::now();
        loop {
            match &mut self.state {
                State::Waiting(rx) => return poll_receiver(rx, host),
                State::Compose(job) => {
                    if let Some(msg) = job.pending_send.take()
                        && let Some(tx) = job.worker_tx.as_ref()
                    {
                        match tx.try_send(msg) {
                            Ok(()) => {}
                            Err(mpsc::TrySendError::Full(msg)) => {
                                job.pending_send = Some(msg);
                                return None;
                            }
                            Err(mpsc::TrySendError::Disconnected(_)) => {
                                job.worker_tx = None;
                                job.specs.clear();
                                job.current = None;
                            }
                        }
                    }
                    if job.current.is_none() {
                        if let Some(spec) = job.specs.pop_front() {
                            let len = (spec.width as usize)
                                .checked_mul(spec.height as usize)
                                .and_then(|n| n.checked_mul(4))
                                .unwrap_or(0);
                            job.current = Some(TileWork {
                                spec,
                                rgba: vec![0u8; len],
                                next_sy: 0,
                                sub_sx: 0,
                            });
                        } else if job.pending_send.is_some() {
                            return None;
                        } else {
                            let rx = job.done_rx.take()?;
                            job.worker_tx = None;
                            self.state = State::Waiting(rx);
                            continue;
                        }
                    }
                    let tile = job.current.as_mut().expect("current tile");
                    match advance_tile(
                        host,
                        st,
                        self.live_view,
                        self.region_cap,
                        tile,
                        &mut self.sub_rgba,
                    ) {
                        Advance::Waiting => return None,
                        Advance::Progress => {
                            if started.elapsed() >= WORK_BUDGET {
                                return None;
                            }
                        }
                        Advance::Done => {
                            let tile = job.current.take().expect("completed tile");
                            if job.single {
                                let rx = spawn_single_worker(
                                    &job.dir,
                                    &tile.spec.stem,
                                    &job.err_dir_tmpl,
                                    &job.err_write_tmpl,
                                    tile.spec.width,
                                    tile.spec.height,
                                    tile.rgba,
                                );
                                self.state = State::Waiting(rx);
                                return None;
                            }
                            let msg =
                                (tile.spec.width, tile.spec.height, tile.rgba, tile.spec.stem);
                            if let Some(tx) = job.worker_tx.as_ref() {
                                match tx.try_send(msg) {
                                    Ok(()) => {}
                                    Err(mpsc::TrySendError::Full(msg)) => {
                                        job.pending_send = Some(msg);
                                    }
                                    Err(mpsc::TrySendError::Disconnected(_)) => {
                                        job.worker_tx = None;
                                        job.specs.clear();
                                    }
                                }
                            }
                            if started.elapsed() >= WORK_BUDGET {
                                return None;
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(target_arch = "wasm32")]
impl PendingExport {
    pub fn step(&mut self, _host: &dyn ClientHost, _st: &mut AtlasState) -> Option<ExportResult> {
        None
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn poll_receiver(rx: &Receiver<ExportResult>, host: &dyn ClientHost) -> Option<ExportResult> {
    match rx.try_recv() {
        Ok(result) => Some(result),
        Err(mpsc::TryRecvError::Empty) => None,
        Err(mpsc::TryRecvError::Disconnected) => Some(Err(crate::i18n::tr(
            host,
            "wayfinder.msg.export_failed",
            "Map export failed",
        ))),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn advance_tile(
    host: &dyn ClientHost,
    st: &mut AtlasState,
    live_view: bool,
    region_cap: usize,
    tile: &mut TileWork,
    sub_rgba: &mut Vec<u8>,
) -> Advance {
    let TileWork {
        spec,
        rgba,
        next_sy,
        sub_sx,
    } = tile;
    if *next_sy >= spec.height {
        return Advance::Done;
    }
    let bpp = spec.opts.bpp;
    let strip_cap = if spec.width >= 4096 {
        STRIP_H_LARGE
    } else if spec.width >= 1024 {
        STRIP_H_MEDIUM
    } else {
        STRIP_H_SMALL
    };
    let strip_sh = strip_cap.min(spec.height - *next_sy);
    let strip_min_z = spec.world_min_z + (*next_sy as f64) * bpp;
    let strip_max_z = strip_min_z + (strip_sh as f64) * bpp;
    let clamp_i32 = |v: i64| v.clamp(i32::MIN as i64, i32::MAX as i64) as i32;
    let rz_min = crate::model::coords::region_of_chunk(crate::model::coords::chunk_of(clamp_i32(
        strip_min_z.floor() as i64 - 16,
    )));
    let rz_max = crate::model::coords::region_of_chunk(crate::model::coords::chunk_of(clamp_i32(
        strip_max_z.ceil() as i64 + 16,
    )));
    let rz_span = (rz_max as i64 - rz_min as i64 + 1).max(1) as usize;
    let max_rx_per_chunk = (region_cap / rz_span).max(1) as i64;
    let sub_w_blocks = (max_rx_per_chunk.saturating_mul(512) - 32).max(256) as f64;
    let sub_w_px = ((sub_w_blocks / bpp).floor() as u32)
        .max(16)
        .min(spec.width);
    let cw = sub_w_px.min(spec.width - *sub_sx);
    let sub_min_x = spec.world_min_x + (*sub_sx as f64) * bpp;
    let sub_max_x = sub_min_x + (cw as f64) * bpp;
    let mut sub_opts = spec.opts.clone();
    sub_opts.width = cw;
    sub_opts.height = strip_sh;
    sub_opts.center = [
        (sub_min_x + sub_max_x) * 0.5,
        (strip_min_z + strip_max_z) * 0.5,
    ];
    let rect = [
        clamp_i32(sub_min_x.floor() as i64 - 16),
        clamp_i32(sub_max_x.ceil() as i64 + 16),
        clamp_i32(strip_min_z.floor() as i64 - 16),
        clamp_i32(strip_max_z.ceil() as i64 + 16),
    ];
    let (store, baked) = if live_view {
        (&mut st.store, &mut st.map_bake)
    } else {
        (&mut st.viewed_store, &mut st.viewed_bake)
    };
    store.clear_pinned();
    let (complete, _) = store.preload_rect_with_budget(
        host,
        sub_opts.layer,
        rect,
        LOAD_BUDGET,
        region_cap,
        Some(LOAD_TIME_BUDGET),
    );
    if !complete {
        return Advance::Waiting;
    }
    crate::render::compose::compose(host, store, &mut st.palette, baked, &sub_opts, sub_rgba);
    store.clear_pinned();
    let full_stride = (spec.width as usize) * 4;
    let sub_stride = (cw as usize) * 4;
    for row in 0..(strip_sh as usize) {
        let src_start = row * sub_stride;
        let dst_start = (*next_sy as usize + row) * full_stride + (*sub_sx as usize) * 4;
        if src_start + sub_stride <= sub_rgba.len() && dst_start + sub_stride <= rgba.len() {
            rgba[dst_start..dst_start + sub_stride]
                .copy_from_slice(&sub_rgba[src_start..src_start + sub_stride]);
        }
    }
    *sub_sx += cw;
    if *sub_sx >= spec.width {
        *sub_sx = 0;
        *next_sy += strip_sh;
    }
    if *next_sy >= spec.height {
        Advance::Done
    } else {
        Advance::Progress
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[allow(clippy::too_many_arguments)]
fn spawn_single_worker(
    dir: &std::path::Path,
    stem: &str,
    err_dir_tmpl: &str,
    err_write_tmpl: &str,
    width: u32,
    height: u32,
    rgba: Vec<u8>,
) -> Receiver<ExportResult> {
    let (tx, rx) = mpsc::channel();
    let dir = dir.to_path_buf();
    let stem = stem.to_owned();
    let err_dir_tmpl = err_dir_tmpl.to_owned();
    let err_write_tmpl = err_write_tmpl.to_owned();
    std::thread::spawn(move || {
        let result = (|| -> ExportResult {
            std::fs::create_dir_all(&dir)
                .map_err(|e| err_dir_tmpl.replace("{0}", &e.to_string()))?;
            let png = encode_png(width, height, rgba);
            let name = unique_export_name(&dir, &stem);
            write_atomic(&dir.join(&name), &png).map_err(|e| err_write_tmpl.replace("{0}", &e))?;
            Ok((width, height, format!("screenshots/{name}")))
        })();
        let _ = tx.send(result);
    });
    rx
}

#[cfg(not(target_arch = "wasm32"))]
#[allow(clippy::too_many_arguments)]
fn spawn_tiled_worker(
    dir: PathBuf,
    err_dir_tmpl: String,
    err_write_tmpl: String,
    tiles_tmpl: String,
    total_w: u32,
    total_h: u32,
) -> (SyncSender<TileMessage>, Receiver<ExportResult>) {
    let (tile_tx, tile_rx) = mpsc::sync_channel::<TileMessage>(1);
    let (done_tx, done_rx) = mpsc::channel();
    std::thread::spawn(move || {
        let result = (|| -> ExportResult {
            std::fs::create_dir_all(&dir)
                .map_err(|e| err_dir_tmpl.replace("{0}", &e.to_string()))?;
            let mut tiles_written = 0u32;
            let mut last_name = String::new();
            for (tw, th, rgba, stem) in tile_rx {
                let png = encode_png(tw, th, rgba);
                let name = unique_export_name(&dir, &stem);
                write_atomic(&dir.join(&name), &png)
                    .map_err(|e| err_write_tmpl.replace("{0}", &e))?;
                last_name = format!("screenshots/{name}");
                tiles_written += 1;
            }
            Ok((
                total_w,
                total_h,
                tiles_tmpl
                    .replace("{0}", &tiles_written.to_string())
                    .replace("{1}", &last_name),
            ))
        })();
        let _ = done_tx.send(result);
    });
    (tile_tx, done_rx)
}

/// Build the incremental export plan without composing pixels on the calling tick.
#[cfg(not(target_arch = "wasm32"))]
pub fn start(host: &dyn ClientHost, st: &mut AtlasState) -> Result<PendingExport, String> {
    if st.source.is_none() {
        return Err(crate::i18n::tr(
            host,
            "wayfinder.msg.export_empty",
            "No explored map data to export",
        ));
    }
    let active_layer = st.active_map_layer(host);
    let storage_layer = crate::model::coords::cave_layer_key(active_layer);
    let disk_bounds = disk_region_bounds(host, st, storage_layer);
    let session_bounds = if st.is_viewing_live_dimension() {
        st.capture.known_bounds
    } else {
        None
    };
    let bounds = match (disk_bounds, session_bounds) {
        (Some(a), Some(b)) => [
            a[0].min(b[0]),
            a[1].max(b[1]),
            a[2].min(b[2]),
            a[3].max(b[3]),
        ],
        (Some(a), None) => a,
        (None, Some(b)) => b,
        (None, None) => {
            return Err(crate::i18n::tr(
                host,
                "wayfinder.msg.export_empty",
                "No explored map data to export",
            ));
        }
    };
    let min_x = (bounds[0] as i64) * 16;
    let max_x = ((bounds[1] as i64) + 1) * 16;
    let min_z = (bounds[2] as i64) * 16;
    let max_z = ((bounds[3] as i64) + 1) * 16;
    let span_x = (max_x - min_x).max(16) as f64;
    let span_z = (max_z - min_z).max(16) as f64;
    let err_dir_tmpl = crate::i18n::tr(
        host,
        "wayfinder.msg.export_mkdir_failed",
        "Cannot create screenshots folder: {0}",
    );
    let err_write_tmpl = crate::i18n::tr(
        host,
        "wayfinder.msg.export_write_failed",
        "Cannot write export file: {0}",
    );
    let tiles_tmpl = crate::i18n::tr(
        host,
        "wayfinder.msg.exported_tiles",
        "{0} tiles (last: {1})",
    );
    const SINGLE_MAX_SIDE: f64 = 8192.0;
    const TILE_SIDE: i64 = 4096;
    let max_span = span_x.max(span_z);
    let dir = host.instance_dir().join("screenshots");
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let export_map_id = st.active_map_store().map_id().to_owned();
    let id_clean = crate::identity::sanitize_component(&export_map_id);
    let live_view = st.is_viewing_live_dimension();
    let region_cap = st.settings.max_loaded_regions.max(32);
    let mut specs = VecDeque::new();
    let single;
    let mut worker_tx = None;
    let mut done_rx = None;
    let stem_prefix = format!("wayfinder_{id_clean}_{stamp}");
    if max_span > SINGLE_MAX_SIDE && max_span <= (TILE_SIDE * 4) as f64 {
        single = false;
        let total_w = span_x.round() as u32;
        let total_h = span_z.round() as u32;
        let base_opts = st.map_options(1, 1);
        let (tx, rx) = spawn_tiled_worker(
            dir.clone(),
            err_dir_tmpl.clone(),
            err_write_tmpl.clone(),
            tiles_tmpl,
            total_w,
            total_h,
        );
        worker_tx = Some(tx);
        done_rx = Some(rx);
        let mut tz = min_z;
        while tz < max_z {
            let tile_h = TILE_SIDE.min(max_z - tz) as u32;
            let mut tx = min_x;
            while tx < max_x {
                let tile_w = TILE_SIDE.min(max_x - tx) as u32;
                let mut opts = base_opts.clone();
                opts.width = tile_w;
                opts.height = tile_h;
                opts.bpp = 1.0;
                opts.rotation_deg = 0.0;
                opts.opacity = 1.0;
                specs.push_back(TileSpec {
                    world_min_x: tx as f64,
                    world_min_z: tz as f64,
                    width: tile_w,
                    height: tile_h,
                    stem: format!(
                        "{stem_prefix}_{}_{}",
                        (tx - min_x) / TILE_SIDE,
                        (tz - min_z) / TILE_SIDE
                    ),
                    opts,
                });
                tx += TILE_SIDE;
            }
            tz += TILE_SIDE;
        }
    } else {
        single = true;
        let bpp = (max_span / SINGLE_MAX_SIDE).max(1.0);
        let width = ((span_x / bpp).round() as u32).clamp(1, SINGLE_MAX_SIDE as u32);
        let height = ((span_z / bpp).round() as u32).clamp(1, SINGLE_MAX_SIDE as u32);
        let mut opts = st.map_options(width, height);
        opts.center = [
            (min_x as f64 + max_x as f64) / 2.0,
            (min_z as f64 + max_z as f64) / 2.0,
        ];
        opts.bpp = bpp;
        opts.rotation_deg = 0.0;
        opts.opacity = 1.0;
        specs.push_back(TileSpec {
            world_min_x: min_x as f64,
            world_min_z: min_z as f64,
            width,
            height,
            stem: stem_prefix,
            opts,
        });
    }
    Ok(PendingExport {
        live_view,
        region_cap,
        sub_rgba: Vec::new(),
        state: State::Compose(Box::new(ComposeJob {
            specs,
            current: None,
            single,
            worker_tx,
            pending_send: None,
            done_rx,
            dir,
            err_dir_tmpl,
            err_write_tmpl,
        })),
    })
}
