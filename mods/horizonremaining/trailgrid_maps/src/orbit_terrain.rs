// SPDX-License-Identifier: GPL-3.0-only
use super::Game;
use ::trailgrid_maps::runtime::{self, Dimension};
use horizon_client::{
    chunk::{Chunk, LevelShape},
    mesher::{Mesher, SectionMesh},
    streaming::WorkerContext,
};
use horizon_core::{nbt::Limits, position::ChunkPos};
use horizon_world::{compression::Compression, region::{ChunkRecord, RegionFile}};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io::{Read, Write},
    path::{Component, Path, PathBuf},
    sync::{Arc, Weak, atomic::{AtomicU64, Ordering}, mpsc},
};

type Column = (i32, i32);
const RADIUS: i32 = 4;
const MAX_RECORD: usize = 4 * 1024 * 1024;
static NEXT_WRITE: AtomicU64 = AtomicU64::new(0);

struct Sources {
    roots: Vec<PathBuf>,
    archive: Option<PathBuf>,
    shape: LevelShape,
}

fn vanilla_shape(dimension: Dimension) -> LevelShape {
    match dimension {
        Dimension::Nether => LevelShape::NETHER,
        Dimension::End => LevelShape::END,
        _ => LevelShape::OVERWORLD,
    }
}

fn archive_world(game: &Game<'_>, world: &str) -> PathBuf {
    let base = game.native_data_dir(runtime::MOD_ID).join("geometry");
    runtime::container::world_path(&base, world).with_extension("")
}

pub(super) fn import_archive(
    game: &Game<'_>, world: &str,
) -> impl Fn(Dimension, &Chunk) -> std::io::Result<()> + Send + use<> {
    let directory = (game.integrated.is_none() && game.remote.is_some()).then(|| archive_world(game, world));
    let ctx = game.worker_context();
    move |dimension, chunk| {
        let Some(directory) = &directory else { return Ok(()) };
        let sources = Sources { roots: Vec::new(), archive: Some(directory.join(dimension.name())), shape: vanilla_shape(dimension) };
        sources.record(chunk, &ctx)
    }
}

fn region_root(save: &Path, dimension: Dimension) -> PathBuf {
    let modern = horizon_client::save::dimension_dir(save, dimension.id()).join("region");
    if modern.is_dir() {
        return modern;
    }
    match dimension {
        Dimension::Nether => save.join("DIM-1/region"),
        Dimension::End => save.join("DIM1/region"),
        _ => save.join("region"),
    }
}

impl Sources {
    fn new(game: &Game<'_>, world: &str, dimension: Dimension) -> Self {
        let mut roots = Vec::new();
        let mut archive = None;
        let mut shape = vanilla_shape(dimension);
        if let Some(server) = &game.integrated {
            let name = Path::new(&server.save_folder);
            let mut parts = name.components();
            if matches!(parts.next(), Some(Component::Normal(_))) && parts.next().is_none()
                && let Ok(dir) = std::env::current_dir()
            {
                roots.push(region_root(&dir.join("saves").join(name), dimension));
            }
        } else if let Some(remote) = &game.remote {
            let dim = &remote.dimension;
            if let Ok(level) = LevelShape::new(dim.min_y, dim.height, dim.height, dim.has_skylight, false) {
                shape = level;
            }
            archive = Some(archive_world(game, world).join(dimension.name()));
            use horizon_client::server_terrain;
            if let Some(root) = server_terrain::bobby_level_dir(
                &server_terrain::minecraft_dir().join(".bobby"),
                &remote.session.address, remote.hashed_seed, &remote.level,
            ) {
                roots.push(root);
            }
        }
        Self { roots, archive, shape }
    }

    fn archive_path(&self, (x, z): Column) -> Option<PathBuf> {
        let directory = self.archive.as_ref()?.join(format!("{}.{}", x.div_euclid(32), z.div_euclid(32)));
        Some(directory.join(format!("{x}.{z}.nbtz")))
    }

    fn load(&self, (x, z): Column, ctx: &WorkerContext) -> Option<Arc<Chunk>> {
        let limits = Limits::saved();
        let decode = |record: ChunkRecord| {
            let nbt = record.nbt(limits).ok()?;
            let mut chunk = horizon_client::save::decode_with(
                &nbt, ctx.assets.registry, &ctx.biomes, None, self.shape.column(),
            )?;
            if (chunk.x, chunk.z) != (x, z) { return None; }
            horizon_client::save::load_light(&nbt.tag, &mut chunk, self.shape.sky_light);
            Some(Arc::new(chunk))
        };
        if let Some(file) = self.archive_path((x, z)).and_then(|path| fs::File::open(path).ok()) {
            let mut compressed = Vec::new();
            if file.take(MAX_RECORD as u64 + 1).read_to_end(&mut compressed).is_ok()
                && compressed.len() <= MAX_RECORD
                && let Some(chunk) = decode(ChunkRecord { compression: Compression::Zlib, compressed, timestamp: 0 })
            {
                return Some(chunk);
            }
        }
        let name = format!("r.{}.{}.mca", x.div_euclid(32), z.div_euclid(32));
        self.roots.iter().find_map(|root| {
            let record = RegionFile::open(root.join(&name)).ok()?.read(ChunkPos::new(x, z)).ok()??;
            decode(record)
        })
    }

    fn record(&self, chunk: &Chunk, ctx: &WorkerContext) -> std::io::Result<()> {
        let Some(path) = self.archive_path((chunk.x, chunk.z)) else { return Ok(()) };
        let root = horizon_client::save::encode_with(
            chunk, ctx.assets.registry, &ctx.biomes, None, self.shape,
        );
        let record = ChunkRecord::from_nbt(&root, Compression::Zlib, 0, Limits::saved())?;
        if record.compressed.len() > MAX_RECORD {
            return Err(std::io::Error::other("Chunk archive record is too large"));
        }
        if let Some(directory) = path.parent() { fs::create_dir_all(directory)?; }
        let nonce = NEXT_WRITE.fetch_add(1, Ordering::Relaxed);
        let staging = path.with_extension(format!("{}.{}.partial", std::process::id(), nonce));
        let result = (|| {
            let mut file = fs::OpenOptions::new().create_new(true).write(true).open(&staging)?;
            file.write_all(&record.compressed)?;
            fs::rename(&staging, &path)
        })();
        if result.is_err() { let _ = fs::remove_file(staging); }
        result
    }
}

type RenderColumn = (Arc<Chunk>, Vec<SectionMesh>);

enum Job {
    Record(Arc<Chunk>, Arc<WorkerContext>),
    Claims(PathBuf, String, u64),
    Mesh(Column, Arc<WorkerContext>, Meshing, [[Option<Arc<Chunk>>; 3]; 3]),
}

struct Meshing {
    nether: bool,
    shader_light: bool,
    separate_ao: bool,
    shaders: bool,
    looks: bool,
    zoom: horizon_core::biome::BiomeZoom,
    blend: i32,
    smooth: bool,
    cutout: bool,
    ice: bool,
    translucent: Arc<[bool]>,
    leaves: horizon_client::graphics::LeafCullingMode,
}
impl Meshing {
    fn from_game(game: &Game<'_>) -> Self {
        let s = &game.streaming;
        Self {
            nether: s.nether_shading, shader_light: s.shader_pack_lighting,
            separate_ao: s.separate_ao, shaders: s.shader_pack, looks: s.looks, zoom: s.biome_zoom,
            blend: s.biome_blend, smooth: s.smooth_lighting, cutout: s.cutout_leaves,
            ice: s.opaque_ice, translucent: s.translucent_layers.clone(), leaves: s.leaf_culling,
        }
    }

    fn build(
        self, sources: &Sources, (x, z): Column, ctx: &WorkerContext,
        mut region: [[Option<Arc<Chunk>>; 3]; 3],
    ) -> Option<RenderColumn> {
        let chunk = sources.load((x, z), ctx)?;
        region[1][1] = Some(chunk.clone());
        for (dz, row) in region.iter_mut().enumerate() {
            for (dx, slot) in row.iter_mut().enumerate() {
                if slot.is_none() {
                    *slot = sources.load((x + dx as i32 - 1, z + dz as i32 - 1), ctx);
                }
            }
        }
        let mut mesh = Mesher {
            nether_shading: self.nether, shader_pack_lighting: self.shader_light,
            separate_ao: self.separate_ao, shader_pack: self.shaders, looks: self.looks,
            hidden_states: &ctx.hidden_states, part_tables: &ctx.part_tables,
            assets: &ctx.assets, render: &ctx.render, tables: &ctx.tables, biomes: &ctx.biomes,
            visibility: ctx.tables.visibility.clone(), zoom: self.zoom, blend_radius: self.blend,
            smooth_lighting: self.smooth, cutout_leaves: self.cutout, opaque_ice: self.ice,
            translucent_layers: &self.translucent, leaf_culling: self.leaves,
        };
        let region = horizon_client::mesher::borrow(&region);
        let meshes = (0..chunk.sections.len() as i32).map(|y| {
            let mut section = mesh.mesh(&region, y);
            section.sort_solid();
            section
        }).collect();
        Some((chunk, meshes))
    }
}

pub(super) struct Geometry {
    dimension: Dimension,
    pack: u64,
    record: bool,
    recorded: BTreeMap<Column, Weak<Chunk>>,
    jobs: mpsc::SyncSender<Job>,
    results: mpsc::Receiver<(Column, Option<RenderColumn>)>,
    waiting: BTreeSet<Column>,
    missing: BTreeSet<Column>,
    resident: BTreeMap<Column, (Arc<Chunk>, Option<i32>)>,
}

impl Geometry {
    pub fn new(game: &Game<'_>, world: &str, dimension: Dimension, pack: u64) -> Option<Self> {
        let sources = Sources::new(game, world, dimension);
        let record = sources.archive.is_some();
        let (jobs, inbox) = mpsc::sync_channel(10);
        let (send, results) = mpsc::sync_channel(6);
        std::thread::Builder::new().name("map-chunk-geometry".into()).spawn(move || {
            let mut last_error = None;
            while let Ok(job) = inbox.recv() {
                match job {
                    Job::Record(chunk, ctx) => {
                        if let Err(error) = sources.record(&chunk, &ctx)
                            && last_error != Some(error.kind())
                        {
                            last_error = Some(error.kind());
                            log::warn!("[trailgrid_maps] Could not archive a world chunk: {error}");
                        }
                    }
                    Job::Claims(path, json, revision) => {
                        if let Err(error) = runtime::write_preferences_file(&path, &json, revision) {
                            log::warn!("[trailgrid_maps] Could not retain surveyed claims: {error}");
                        }
                    }
                    Job::Mesh(key, ctx, meshing, region) => {
                        if send.send((key, meshing.build(&sources, key, &ctx, region))).is_err() {
                            break;
                        }
                    }
                }
            }
        }).ok()?;
        Some(Self {
            dimension, pack, record, recorded: BTreeMap::new(), jobs, results, waiting: BTreeSet::new(),
            missing: BTreeSet::new(), resident: BTreeMap::new(),
        })
    }

    pub fn matches(&self, dimension: Dimension, pack: u64) -> bool {
        self.dimension == dimension && self.pack == pack
    }

    pub fn persist_claims(&self, path: PathBuf, json: String, revision: u64) -> Result<(), String> {
        self.jobs.try_send(Job::Claims(path, json, revision)).map_err(|error| match error {
            mpsc::TrySendError::Full(Job::Claims(_, json, _))
            | mpsc::TrySendError::Disconnected(Job::Claims(_, json, _)) => json,
            _ => unreachable!(),
        })
    }

    pub fn record(&mut self, game: &Game<'_>, key: Column) {
        if !self.record { return; }
        let Some(chunk) = game.world.chunks.get(&key).filter(|chunk| chunk.lit) else { return };
        let weak = Arc::downgrade(chunk);
        if self.recorded.get(&key).is_some_and(|old| Weak::ptr_eq(old, &weak)) { return; }
        if self.jobs.try_send(Job::Record(chunk.clone(), game.worker_context())).is_ok() {
            if self.recorded.len() >= 8_192 {
                self.recorded.retain(|column, _| game.world.chunks.contains_key(column));
            }
            self.recorded.insert(key, weak);
        }
    }

    pub fn chunk(&self, key: Column) -> Option<&Chunk> {
        self.resident.get(&key).map(|(chunk, _)| chunk.as_ref())
    }

    pub fn present(&mut self, game: &mut Game<'_>, center: [f64; 2]) {
        let [cx, cz] = center.map(|v| (v.floor() as i32).div_euclid(16));
        let distance = |(x, z): Column| (x - cx).abs().max((z - cz).abs());
        self.missing.retain(|&key| distance(key) <= RADIUS);
        let stale: Vec<_> = self.resident.iter().filter_map(|(&key, (_, probe))| {
            let evicted = probe.is_some_and(|y| {
                game.renderer.as_ref().is_none_or(|r| !r.has_section((key.0, y, key.1)))
            });
            (distance(key) > RADIUS + 1 || game.world.chunks.contains_key(&key) || evicted).then_some(key)
        }).collect();
        self.release(game, stale);
        for _ in 0..2 {
            let Ok((key, result)) = self.results.try_recv() else { break };
            self.waiting.remove(&key);
            if distance(key) > RADIUS || game.world.chunks.contains_key(&key) { continue; }
            if let Some((chunk, meshes)) = result {
                if let Some(renderer) = game.renderer.as_mut() {
                    for (y, mesh) in meshes.iter().enumerate() {
                        renderer.upload((key.0, y as i32, key.1), mesh);
                    }
                    let probe = meshes.iter().position(|mesh| !mesh.solid.is_empty() || !mesh.translucent.is_empty());
                    self.resident.insert(key, (chunk, probe.map(|y| y as i32)));
                }
            } else {
                self.missing.insert(key);
            }
        }
        for radius in 0..=RADIUS {
            for z in cz - radius..=cz + radius {
                for x in cx - radius..=cx + radius {
                    let key = (x, z);
                    if self.waiting.len() >= 6 { return; }
                    if distance(key) != radius || game.world.chunks.contains_key(&key)
                        || self.waiting.contains(&key) || self.resident.contains_key(&key) || self.missing.contains(&key)
                    {
                        continue;
                    }
                    let neighbors = std::array::from_fn(|dz| std::array::from_fn(|dx| {
                        game.world.chunks.get(&(x + dx as i32 - 1, z + dz as i32 - 1)).cloned()
                    }));
                    let job = Job::Mesh(key, game.worker_context(), Meshing::from_game(game), neighbors);
                    if self.jobs.try_send(job).is_err() { return; }
                    self.waiting.insert(key);
                }
            }
        }
    }

    pub fn ray(&self, game: &Game<'_>, origin: [f64; 3], dir: [f64; 3], reach: f64) -> Option<([i32; 3], f64)> {
        if self.resident.is_empty() { return None; }
        let mut pos = origin.map(|axis| axis.floor() as i32);
        let step = dir.map(|axis| if axis > 0. { 1 } else { -1 });
        let delta = dir.map(|axis| axis.recip().abs());
        let mut next = [0, 1, 2].map(|axis| {
            if dir[axis] == 0. { f64::INFINITY } else {
                (f64::from(pos[axis]) + f64::from(u8::from(step[axis] > 0)) - origin[axis]) / dir[axis]
            }
        });
        let mut distance = 0.;
        while distance <= reach {
            if let Some(chunk) = self.chunk((pos[0].div_euclid(16), pos[2].div_euclid(16)))
                && (chunk.min_y()..chunk.min_y() + chunk.sections.len() as i32 * 16).contains(&pos[1])
                && !game.res.facts().is_air(chunk.block(pos[0].rem_euclid(16), pos[1], pos[2].rem_euclid(16)))
            {
                return Some((pos, distance));
            }
            let axis = (0..3).min_by(|&a, &b| next[a].total_cmp(&next[b]))?;
            distance = next[axis];
            next[axis] += delta[axis];
            pos[axis] += step[axis];
        }
        None
    }

    pub fn suspend(&mut self, game: &mut Game<'_>) {
        let keys = self.resident.keys().copied().collect();
        self.release(game, keys);
    }

    fn release(&mut self, game: &mut Game<'_>, keys: Vec<Column>) {
        let mut remove = Vec::new();
        for key in keys {
            self.resident.remove(&key);
            if !game.world.chunks.contains_key(&key) { remove.push(key); }
        }
        if !remove.is_empty() && let Some(renderer) = game.renderer.as_mut() {
            renderer.remove_columns(remove);
        }
    }
}
