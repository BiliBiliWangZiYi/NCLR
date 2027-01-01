// Ported from Better Clouds (https://github.com/Qendolin/better-clouds), MPL-2.0.
// Copyright (c) Qendolin and Better Clouds contributors.

//! Chunked asynchronous cloud point generator matching `ChunkedGenerator.java`.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};

use crate::core::hash::hash_to_float;
use crate::core::path::RandomPath;
use crate::core::sampler::Sampler;
use crate::core::settings::CloudConfig;

/// Single cloud cube position relative to the task's origin chunk (`ChunkedGenerator.Point`).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

/// Axis-aligned bounding box in double precision (`net.minecraft.world.phys.AABB`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aabb {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

impl Aabb {
    /// Degenerate point box `[x, y, z]..[x, y, z]`.
    #[inline]
    pub fn point(x: f64, y: f64, z: f64) -> Self {
        Self {
            min: [x, y, z],
            max: [x, y, z],
        }
    }

    /// Component-wise union matching `AABB#minmax`.
    #[inline]
    pub fn union(&self, other: &Self) -> Self {
        Self {
            min: [
                self.min[0].min(other.min[0]),
                self.min[1].min(other.min[1]),
                self.min[2].min(other.min[2]),
            ],
            max: [
                self.max[0].max(other.max[0]),
                self.max[1].max(other.max[1]),
                self.max[2].max(other.max[2]),
            ],
        }
    }

    /// Returns a copy shifted by `(dx, dy, dz)` (`AABB#move`).
    #[inline]
    pub fn translate(&self, dx: f64, dy: f64, dz: f64) -> Self {
        Self {
            min: [self.min[0] + dx, self.min[1] + dy, self.min[2] + dz],
            max: [self.max[0] + dx, self.max[1] + dy, self.max[2] + dz],
        }
    }

    /// Returns a copy expanded by `(dx, dy, dz)` on each side (`AABB#inflate`).
    #[inline]
    pub fn inflate(&self, dx: f64, dy: f64, dz: f64) -> Self {
        Self {
            min: [self.min[0] - dx, self.min[1] - dy, self.min[2] - dz],
            max: [self.max[0] + dx, self.max[1] + dy, self.max[2] + dz],
        }
    }
}

/// Range of points belonging to a single non-empty cloud chunk (`ChunkedGenerator.ChunkIndex`).
#[derive(Clone, Debug, PartialEq)]
pub struct ChunkIndex {
    pub start: usize,
    pub count: usize,
    pub bounds: Aabb,
}

impl ChunkIndex {
    /// Computes the world-space chunk bounds inflated by the cloud cube dimensions and shifted
    /// by `cloud_height` (`ChunkIndex#bounds`).
    #[inline]
    pub fn expanded_bounds(&self, cloud_height: f32, size_xz: f32, size_y: f32) -> Aabb {
        self.bounds
            .translate(0.0, cloud_height as f64, 0.0)
            .inflate(size_xz as f64, size_y as f64, size_xz as f64)
    }
}

/// Cached points (stored in global/world coordinates before origin subtraction) for one chunk.
#[derive(Clone, Debug)]
pub struct SamplePoints {
    pub bounds: Option<Aabb>,
    pub points: Vec<[f64; 3]>,
}

/// Packs a 2D chunk coordinate into a 64-bit cache key (`ChunkedGenerator#cacheHash`).
#[inline]
pub fn cache_hash(x: i32, z: i32) -> u64 {
    ((x as i64 as u64) << 32) | ((z as u32) as u64)
}

#[inline]
fn floor_f32(v: f32) -> i32 {
    let i = v as i32;
    if v < i as f32 { i - 1 } else { i }
}

#[inline]
fn ceil_f32(v: f32) -> i32 {
    let i = v as i32;
    if v > i as f32 { i + 1 } else { i }
}

#[inline]
fn ceil_div(a: i32, b: i32) -> i32 {
    debug_assert!(b > 0);
    let q = a / b;
    let r = a % b;
    if r > 0 { q + 1 } else { q }
}

#[inline]
fn floor_cloud_chunk(coord: f64, chunk_size: i32) -> i32 {
    (coord / (chunk_size as f64)).floor() as i32
}

/// Generates the global-coordinate sample points and bounding box for a single chunk
/// (`ChunkedGenerator.Task#genSamplePoints`).
pub fn generate_chunk_points(
    sampler: &Sampler,
    config: &CloudConfig,
    cloudiness: f32,
    chunk_x: i32,
    chunk_z: i32,
    grid_min: i32,
    grid_max: i32,
    grid_origin_x: i32,
    grid_origin_z: i32,
) -> SamplePoints {
    let spacing = config.spacing;
    let chunk_size = config.chunk_size;

    let chunk_grid_min_x = chunk_x.max(grid_min);
    let chunk_grid_min_z = chunk_z.max(grid_min);
    let chunk_grid_max_x = (chunk_x + chunk_size).min(grid_max);
    let chunk_grid_max_z = (chunk_z + chunk_size).min(grid_max);

    let mut bounds: Option<Aabb> = None;
    let mut points = Vec::with_capacity(100);

    for grid_x in chunk_grid_min_x..chunk_grid_max_x {
        for grid_z in chunk_grid_min_z..chunk_grid_max_z {
            let global_grid_x = grid_x + grid_origin_x;
            let global_grid_z = grid_z + grid_origin_z;

            if config.sparsity > 0.0
                && hash_to_float(sampler.seed(), &[b'G' as i32, global_grid_x, global_grid_z]) < config.sparsity
            {
                continue;
            }

            let sample_x = floor_f32((global_grid_x as f32) * spacing);
            let sample_z = floor_f32((global_grid_z as f32) * spacing);

            let value = sampler.sample(sample_x, sample_z, cloudiness, config.fuzziness, config.sampling_scale);
            if value <= 0.0 {
                continue;
            }

            for pass in 0..=1 {
                let mut cloud_height = value * value * config.y_range;
                if pass == 1 {
                    cloud_height *= -0.3;
                }

                let x = (sample_x as f32)
                    + sampler.random_offset_x(sample_x, sample_z, pass) * config.random_placement * spacing;
                let y = cloud_height;
                let z = (sample_z as f32)
                    + sampler.random_offset_z(sample_x, sample_z, pass) * config.random_placement * spacing;

                let p_box = Aabb::point(x as f64, y as f64, z as f64);
                bounds = Some(match bounds {
                    Some(b) => b.union(&p_box),
                    None => p_box,
                });
                points.push([x as f64, y as f64, z as f64]);

                if value < 1.0 - config.bottom_sparsity {
                    break;
                }
            }
        }
    }

    SamplePoints { bounds, points }
}

/// Two-map LRU cache matching `ChunkedGenerator.ChunkCache`: hits move entries from `read_map`
/// to `write_map` so fresh entries never evict entries needed later in the same generation pass.
struct ChunkCache {
    enabled: bool,
    capacity: usize,
    read_map: HashMap<u64, SamplePoints>,
    write_map: HashMap<u64, SamplePoints>,
    write_order: VecDeque<u64>,
}

impl ChunkCache {
    fn new(enabled: bool, capacity: usize) -> Self {
        let cap = if enabled { capacity.max(1) } else { 0 };
        Self {
            enabled,
            capacity: cap,
            read_map: HashMap::with_capacity(cap),
            write_map: HashMap::with_capacity(cap),
            write_order: VecDeque::with_capacity(cap),
        }
    }

    fn get(&mut self, key: u64) -> Option<SamplePoints> {
        if !self.enabled {
            return None;
        }
        let val = self.read_map.remove(&key)?;
        self.put(key, val.clone());
        Some(val)
    }

    fn put(&mut self, key: u64, value: SamplePoints) {
        if !self.enabled {
            return;
        }
        if self.write_map.insert(key, value).is_none() {
            self.write_order.push_front(key);
            if self.write_map.len() > self.capacity {
                if let Some(evicted) = self.write_order.pop_back() {
                    self.write_map.remove(&evicted);
                }
            }
        }
    }

    fn swap(&mut self) {
        if !self.enabled {
            return;
        }
        std::mem::swap(&mut self.read_map, &mut self.write_map);
        self.write_map.clear();
        self.write_order.clear();
    }

    fn clear(&mut self) {
        self.read_map.clear();
        self.write_map.clear();
        self.write_order.clear();
    }
}

/// Parameters describing one generation request.
#[derive(Clone, Debug)]
struct TaskSpec {
    id: u64,
    chunk_x: i32,
    chunk_z: i32,
    config: CloudConfig,
    cloudiness: f32,
    clear_cache: bool,
}

/// Completed batch ready to be swapped into the active render state.
struct CompletedBatch {
    spec: TaskSpec,
    points: Vec<Point>,
    chunks: Vec<ChunkIndex>,
}

/// Shared synchronization state between the main thread and the worker thread.
struct WorkerShared {
    pending: Option<(TaskSpec, Arc<AtomicBool>)>,
    running: bool,
    completed: Option<CompletedBatch>,
    shutdown: bool,
}

/// Worker-owned mutable state (sampler and chunk cache never touched by the main thread).
struct WorkerContext {
    seed: i64,
    sampler: Sampler,
    cache: ChunkCache,
}

impl WorkerContext {
    fn new(seed: i64, config: &CloudConfig) -> Self {
        let sampler = Sampler::new(seed, &config.noise_octaves);
        let cache = ChunkCache::new(config.use_sampler_caching, cache_capacity(config));
        Self { seed, sampler, cache }
    }

    fn refresh(&mut self, config: &CloudConfig) {
        self.cache.clear();
        self.cache = ChunkCache::new(config.use_sampler_caching, cache_capacity(config));
        self.sampler = Sampler::new(self.seed, &config.noise_octaves);
    }

    fn run_task(&mut self, spec: &TaskSpec, cancelled: &AtomicBool) -> Option<CompletedBatch> {
        if spec.clear_cache {
            self.refresh(&spec.config);
        }

        let distance = spec.config.block_distance();
        let spacing = spec.config.spacing;
        let chunk_size = spec.config.chunk_size.max(1);

        let grid_min = -floor_f32((distance as f32) / spacing);
        let grid_max = ceil_f32((distance as f32) / spacing);

        let chunk_min = grid_min.div_euclid(chunk_size) * chunk_size;
        let chunk_max = ceil_div(grid_max, chunk_size) * chunk_size;

        let grid_origin_x = floor_f32(((spec.chunk_x * chunk_size) as f32) / spacing);
        let grid_origin_z = floor_f32(((spec.chunk_z * chunk_size) as f32) / spacing);

        let mut points = Vec::new();
        let mut chunks = Vec::new();
        let mut cloud_count: usize = 0;

        let origin_block_x = (spec.chunk_x * chunk_size) as f64;
        let origin_block_z = (spec.chunk_z * chunk_size) as f64;

        let mut chunk_x = chunk_min;
        while chunk_x < chunk_max {
            let mut chunk_z = chunk_min;
            while chunk_z < chunk_max {
                let chunk_cloud_index = cloud_count;

                let global_chunk_x = chunk_x + grid_origin_x;
                let global_chunk_z = chunk_z + grid_origin_z;
                let key = cache_hash(
                    global_chunk_x.div_euclid(chunk_size),
                    global_chunk_z.div_euclid(chunk_size),
                );

                let sample_points = match self.cache.get(key) {
                    Some(cached) => cached,
                    None => {
                        let generated = generate_chunk_points(
                            &self.sampler,
                            &spec.config,
                            spec.cloudiness,
                            chunk_x,
                            chunk_z,
                            grid_min,
                            grid_max,
                            grid_origin_x,
                            grid_origin_z,
                        );
                        self.cache.put(key, generated.clone());
                        generated
                    }
                };

                for p in &sample_points.points {
                    points.push(Point {
                        x: (p[0] - origin_block_x) as f32,
                        y: p[1] as f32,
                        z: (p[2] - origin_block_z) as f32,
                    });
                }
                cloud_count += sample_points.points.len();

                if chunk_cloud_index != cloud_count {
                    if let Some(bounds) = sample_points.bounds {
                        chunks.push(ChunkIndex {
                            start: chunk_cloud_index,
                            count: cloud_count - chunk_cloud_index,
                            bounds,
                        });
                    }
                }

                if cancelled.load(Ordering::Relaxed) {
                    return None;
                }

                chunk_z += chunk_size;
            }
            chunk_x += chunk_size;
        }

        self.cache.swap();

        Some(CompletedBatch {
            spec: spec.clone(),
            points,
            chunks,
        })
    }
}

fn cache_capacity(config: &CloudConfig) -> usize {
    let half_grid_width =
        ((config.block_distance() as f64) / (config.spacing as f64) / (config.chunk_size.max(1) as f64)).ceil()
            as usize;
    (half_grid_width * half_grid_width * 4).max(16)
}

/// Asynchronous chunked cloud generator matching `ChunkedGenerator.java`.
pub struct ChunkedGenerator {
    seed: i64,
    path: RandomPath,
    origin_x: f64,
    origin_z: f64,
    last_cloud_ticks: i64,
    last_client_ticks: i64,
    last_tick_increment: f32,
    next_task_id: u64,
    queue_cache_clear: bool,
    queued_task: Option<TaskSpec>,
    last_submitted_spec: Option<TaskSpec>,
    active_cancel: Option<Arc<AtomicBool>>,
    swapped: Option<CompletedBatch>,
    worker_state: Arc<(Mutex<WorkerShared>, Condvar)>,
    worker_handle: Option<JoinHandle<()>>,
}

impl ChunkedGenerator {
    /// Creates a generator using the bundled `path.bin` and initial `config`.
    pub fn new(seed: i64, config: &CloudConfig) -> Self {
        Self::with_path(seed, config, RandomPath::bundled())
    }

    /// Creates a generator with an explicit [`RandomPath`].
    pub fn with_path(seed: i64, config: &CloudConfig, path: RandomPath) -> Self {
        let worker_state = Arc::new((
            Mutex::new(WorkerShared {
                pending: None,
                running: false,
                completed: None,
                shutdown: false,
            }),
            Condvar::new(),
        ));

        let mut ctx = WorkerContext::new(seed, config);
        let shared = Arc::clone(&worker_state);
        let handle = thread::Builder::new()
            .name("betterclouds-gen".to_string())
            .spawn(move || {
                let (lock, cvar) = &*shared;
                loop {
                    let (spec, cancel) = {
                        let mut guard = lock.lock().unwrap();
                        while guard.pending.is_none() && !guard.shutdown {
                            guard = cvar.wait(guard).unwrap();
                        }
                        if guard.shutdown {
                            return;
                        }
                        let task = guard.pending.take().unwrap();
                        guard.running = true;
                        task
                    };

                    let result = ctx.run_task(&spec, &cancel);

                    {
                        let mut guard = lock.lock().unwrap();
                        guard.running = false;
                        if let Some(batch) = result {
                            if !cancel.load(Ordering::Relaxed) {
                                guard.completed = Some(batch);
                            }
                        }
                        cvar.notify_all();
                    }
                }
            })
            .expect("failed to spawn betterclouds-gen worker thread");

        Self {
            seed,
            path,
            origin_x: 0.0,
            origin_z: 0.0,
            last_cloud_ticks: 0,
            last_client_ticks: 0,
            last_tick_increment: 1.0,
            next_task_id: 1,
            queue_cache_clear: false,
            queued_task: None,
            last_submitted_spec: None,
            active_cancel: None,
            swapped: None,
            worker_state,
            worker_handle: Some(handle),
        }
    }

    /// World biome-zoom seed this generator was created with.
    #[inline]
    pub fn seed(&self) -> i64 {
        self.seed
    }

    /// Current horizontal X drift origin in world blocks (`ChunkedGenerator#originX`).
    #[inline]
    pub fn origin_x(&self) -> f64 {
        self.origin_x
    }

    /// Current horizontal Z drift origin in world blocks (`ChunkedGenerator#originZ`).
    #[inline]
    pub fn origin_z(&self) -> f64 {
        self.origin_z
    }

    /// X render origin relative to camera (`ChunkedGenerator#renderOriginX`).
    #[inline]
    pub fn render_origin_x(&self, camera_x: f64) -> f64 {
        match &self.swapped {
            Some(batch) => {
                (batch.spec.chunk_x * batch.spec.config.chunk_size) as f64 - camera_x + self.origin_x
            }
            None => 0.0,
        }
    }

    /// Z render origin relative to camera (`ChunkedGenerator#renderOriginZ`).
    #[inline]
    pub fn render_origin_z(&self, camera_z: f64) -> f64 {
        match &self.swapped {
            Some(batch) => {
                (batch.spec.chunk_z * batch.spec.config.chunk_size) as f64 - camera_z + self.origin_z
            }
            None => 0.0,
        }
    }

    /// Active cloud points from the most recently swapped batch.
    #[inline]
    pub fn points(&self) -> &[Point] {
        match &self.swapped {
            Some(batch) => &batch.points,
            None => &[],
        }
    }

    /// Active chunk ranges and bounds from the most recently swapped batch.
    #[inline]
    pub fn chunks(&self) -> &[ChunkIndex] {
        match &self.swapped {
            Some(batch) => &batch.chunks,
            None => &[],
        }
    }

    /// Monotonic task ID of the currently swapped batch (`0` if none has been swapped yet).
    #[inline]
    pub fn generation_id(&self) -> u64 {
        self.swapped.as_ref().map_or(0, |b| b.spec.id)
    }

    /// Configuration snapshot used to generate the currently swapped batch.
    #[inline]
    pub fn swapped_config(&self) -> Option<&CloudConfig> {
        self.swapped.as_ref().map(|b| &b.spec.config)
    }

    /// Returns `true` when a new generation task is queued and waiting for [`Self::generate`].
    #[inline]
    pub fn can_generate(&self) -> bool {
        self.queued_task.is_some()
    }

    /// Returns `true` while the worker thread is actively generating a batch.
    pub fn generating(&self) -> bool {
        let (lock, _) = &*self.worker_state;
        let guard = lock.lock().unwrap();
        guard.running || guard.pending.is_some()
    }

    /// Returns `true` when a newly completed batch is ready to be swapped via [`Self::swap`].
    pub fn can_swap(&self) -> bool {
        let (lock, _) = &*self.worker_state;
        let guard = lock.lock().unwrap();
        guard.completed.is_some()
    }

    /// Marks the chunk cache for clearing on the next generation pass.
    pub fn queue_cache_clear(&mut self) {
        self.queue_cache_clear = true;
    }

    /// Updates drift origins and checks whether regeneration is required (`ChunkedGenerator#update`).
    ///
    /// Triggers regeneration when:
    /// - No task has ever been queued/run, OR
    /// - Manhattan chunk distance `|dx| + |dz| > 2`, OR
    /// - Generator-affecting config fields changed, OR
    /// - `ceil(cloudiness * 100)` changed.
    pub fn update(
        &mut self,
        camera: [f64; 3],
        cloud_ticks: i64,
        client_ticks: i64,
        tick_delta: f32,
        config: &CloudConfig,
        cloudiness: f32,
    ) {
        let speed = config.travel_speed as f64;
        self.origin_x = self.path.path_x(cloud_ticks, tick_delta * self.last_tick_increment, speed);
        self.origin_z = self.path.path_z(cloud_ticks, tick_delta * self.last_tick_increment, speed);

        if client_ticks != self.last_client_ticks {
            self.last_tick_increment = (cloud_ticks - self.last_cloud_ticks) as f32;
            self.last_cloud_ticks = cloud_ticks;
            self.last_client_ticks = client_ticks;
        }

        let world_origin_x = camera[0] - self.origin_x;
        let world_origin_z = camera[2] - self.origin_z;
        let chunk_size = config.chunk_size.max(1);
        let chunk_x = floor_cloud_chunk(world_origin_x, chunk_size);
        let chunk_z = floor_cloud_chunk(world_origin_z, chunk_size);

        let prev_spec = self
            .queued_task
            .as_ref()
            .or(self.last_submitted_spec.as_ref())
            .or_else(|| self.swapped.as_ref().map(|b| &b.spec));

        let update_geometry = if let Some(prev) = prev_spec {
            let chunk_changed = (prev.chunk_x - chunk_x).abs() + (prev.chunk_z - chunk_z).abs() > 2;
            let options_changed = !config.generator_params_eq(&prev.config);
            let cloudiness_changed = ((cloudiness as f64) * 100.0).ceil() != ((prev.cloudiness as f64) * 100.0).ceil();

            if options_changed || cloudiness_changed {
                self.queue_cache_clear = true;
            }
            chunk_changed || options_changed || cloudiness_changed
        } else {
            true
        };

        if update_geometry {
            let id = self.next_task_id;
            self.next_task_id += 1;
            self.queued_task = Some(TaskSpec {
                id,
                chunk_x,
                chunk_z,
                config: config.clone(),
                cloudiness,
                clear_cache: false,
            });
        }
    }

    /// Dispatches the queued generation task to the worker thread (`ChunkedGenerator#generate`).
    pub fn generate(&mut self) {
        let Some(mut spec) = self.queued_task.take() else {
            return;
        };

        if let Some(cancel) = self.active_cancel.take() {
            cancel.store(true, Ordering::Relaxed);
        }

        if self.queue_cache_clear {
            self.queue_cache_clear = false;
            spec.clear_cache = true;
        }

        let cancel = Arc::new(AtomicBool::new(false));
        self.active_cancel = Some(Arc::clone(&cancel));
        self.last_submitted_spec = Some(spec.clone());

        let (lock, cvar) = &*self.worker_state;
        let mut guard = lock.lock().unwrap();
        guard.pending = Some((spec, cancel));
        cvar.notify_one();
    }

    /// Swaps the latest completed batch into [`Self::points`] / [`Self::chunks`] (`ChunkedGenerator#swap`).
    ///
    /// Returns `true` if a new batch was swapped in.
    pub fn swap(&mut self) -> bool {
        let (lock, _) = &*self.worker_state;
        let mut guard = lock.lock().unwrap();
        if let Some(batch) = guard.completed.take() {
            self.swapped = Some(batch);
            true
        } else {
            false
        }
    }

    /// Blocks until the worker finishes any pending/running task (helpful for deterministic tests).
    pub fn wait_idle(&self) {
        let (lock, cvar) = &*self.worker_state;
        let mut guard = lock.lock().unwrap();
        while guard.running || guard.pending.is_some() {
            guard = cvar.wait(guard).unwrap();
        }
    }

    /// Cancels in-flight work and clears all queued, completed, and swapped point buffers.
    pub fn clear(&mut self) {
        if let Some(cancel) = self.active_cancel.take() {
            cancel.store(true, Ordering::Relaxed);
        }
        {
            let (lock, cvar) = &*self.worker_state;
            let mut guard = lock.lock().unwrap();
            guard.pending = None;
            while guard.running {
                guard = cvar.wait(guard).unwrap();
            }
            guard.completed = None;
        }
        self.queued_task = None;
        self.last_submitted_spec = None;
        self.swapped = None;
    }

    /// Cancels work, shuts down the worker thread, and joins it cleanly.
    pub fn close(&mut self) {
        self.clear();
        if let Some(handle) = self.worker_handle.take() {
            {
                let (lock, cvar) = &*self.worker_state;
                let mut guard = lock.lock().unwrap();
                guard.shutdown = true;
                cvar.notify_all();
            }
            let _ = handle.join();
        }
    }
}

impl Drop for ChunkedGenerator {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_chunk_points_match_java_oracle_bit_exact() {
        // Chunk (0,0), seed 1337, default settings, cloudiness 0.5, distance 512.
        // Expected values generated by Oracle.java (JDK 21).
        let sampler = Sampler::with_default_octaves(1337);
        let config = CloudConfig::default();
        let res = generate_chunk_points(&sampler, &config, 0.5, 0, 0, -97, 98, 0, 0);

        assert_eq!(res.points.len(), 191);
        let bounds = res.bounds.expect("chunk (0,0) should be non-empty");
        assert_eq!(bounds.min[0].to_bits(), 0x3ffb3c2a00000000);
        assert_eq!(bounds.min[1].to_bits(), 0x3ff1d9f040000000);
        assert_eq!(bounds.min[2].to_bits(), 0x3fe15396c0000000);
        assert_eq!(bounds.max[0].to_bits(), 0x4074d1e1c0000000);
        assert_eq!(bounds.max[1].to_bits(), 0x40408121a0000000);
        assert_eq!(bounds.max[2].to_bits(), 0x40741b73e0000000);

        let expected_first: &[(u32, u32, u32)] = &[
            (0x404b0384, 0x411735ba, 0x42e3da54),
            (0x40810b02, 0x41d53a46, 0x430c89b6),
            (0x3fd9e150, 0x4204090d, 0x4319778b),
            (0x4096d6fa, 0x41fa1ce2, 0x43254506),
            (0x4105ba08, 0x416f9885, 0x42e237b2),
        ];
        for (i, &(ex, ey, ez)) in expected_first.iter().enumerate() {
            let p = res.points[i];
            assert_eq!((p[0] as f32).to_bits(), ex, "first[{i}].x mismatch");
            assert_eq!((p[1] as f32).to_bits(), ey, "first[{i}].y mismatch");
            assert_eq!((p[2] as f32).to_bits(), ez, "first[{i}].z mismatch");
        }

        let expected_last: &[(u32, u32, u32)] = &[
            (0x43a36397, 0x40904835, 0x4394dd1c),
            (0x43a46528, 0x403c5018, 0x439af222),
            (0x43a68f0e, 0x40d3db90, 0x438d9d6c),
        ];
        let n = res.points.len();
        for (i, &(ex, ey, ez)) in expected_last.iter().enumerate() {
            let p = res.points[n - 3 + i];
            assert_eq!((p[0] as f32).to_bits(), ex, "last[{i}].x mismatch");
            assert_eq!((p[1] as f32).to_bits(), ey, "last[{i}].y mismatch");
            assert_eq!((p[2] as f32).to_bits(), ez, "last[{i}].z mismatch");
        }
    }

    #[test]
    fn async_generator_lifecycle_triggers_and_swap() {
        let mut config = CloudConfig::default();
        config.cloud_range_chunks = 8; // 128-block radius for fast unit test
        let mut generator = ChunkedGenerator::new(1337, &config);

        // Initial update queues generation
        generator.update([0.0, 200.0, 0.0], 0, 1, 0.0, &config, 0.65);
        assert!(generator.can_generate());
        generator.generate();
        generator.wait_idle();
        assert!(generator.can_swap());
        assert!(generator.swap());
        assert!(!generator.can_swap());
        let initial_points = generator.points().len();
        assert!(initial_points > 0);
        assert!(!generator.chunks().is_empty());

        // Small camera move (<= 2 chunks Manhattan) does NOT trigger regeneration
        generator.update([100.0, 200.0, 0.0], 0, 2, 0.0, &config, 0.65);
        assert!(!generator.can_generate());

        // Move > 2 chunks Manhattan (> 192 blocks with chunk_size = 64) triggers regeneration
        generator.update([256.0, 200.0, 0.0], 0, 3, 0.0, &config, 0.65);
        assert!(generator.can_generate());
        generator.generate();
        generator.wait_idle();
        assert!(generator.swap());

        // Cloudiness change across ceil(c * 100) boundary triggers regeneration & cache clear
        generator.update([256.0, 200.0, 0.0], 0, 4, 0.0, &config, 0.80);
        assert!(generator.can_generate());
        generator.generate();
        generator.wait_idle();
        assert!(generator.swap());
        assert!(generator.points().len() >= initial_points / 2);

        // Clean shutdown
        assert!(generator.generation_id() >= 3);
        generator.close();
        assert_eq!(generator.generation_id(), 0);
        assert!(generator.points().is_empty());
        assert!(generator.chunks().is_empty());
    }

    #[test]
    fn bottom_sparsity_and_sparsity_modifiers() {
        let sampler = Sampler::with_default_octaves(1337);
        let mut config = CloudConfig::default();

        // With bottom_sparsity = 1.0, every valid point emits a second pass with negative y
        config.bottom_sparsity = 1.0;
        let res = generate_chunk_points(&sampler, &config, 0.5, 0, 0, -97, 98, 0, 0);
        assert_eq!(res.points.len(), 191 * 2);
        let neg_y = res.points.iter().filter(|p| p[1] < 0.0).count();
        assert_eq!(neg_y, 191);

        // With sparsity = 0.5, roughly half of the points are skipped
        config.bottom_sparsity = 0.0;
        config.sparsity = 0.5;
        let sparse = generate_chunk_points(&sampler, &config, 0.5, 0, 0, -97, 98, 0, 0);
        assert!(sparse.points.len() > 0 && sparse.points.len() < 191);
    }
}
