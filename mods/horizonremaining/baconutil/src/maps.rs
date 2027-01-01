use super::*;
mod controls;
mod font;
mod palette;
mod render;
mod storage;
mod texture;
use controls::Layer;
pub use render::{draw, map_rotation};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{LazyLock, MutexGuard};
use storage::tile_folder;

// One color per block, 0 means we haven't been there yet
const TILE_SIDE: i32 = 256;
const TILE_BYTES: usize = (TILE_SIDE * TILE_SIDE) as usize;
const IMAGE: &str = "baconutil:terrain";
const MAP_SPAN: i32 = 512;
const MINIMAP_SPAN: i32 = 112;
const MINIMAP_TEXTURE_SIZE: i32 = 224;
const WORLD_TEXTURE_SIZE: i32 = 768;

type Position = [f64; 2];

type GridPosition = [i32; 2];

#[derive(Clone, Copy, PartialEq, Eq)]
struct Viewport {
    anchor: GridPosition,
    zoom: i32,
    full: bool,
}

struct Tile {
    pixels: Vec<u8>,
    dirty: bool,
    last: u64,
}

#[derive(Default)]
struct Atlas {
    writer: Option<crate::map_writer::Writer>,
    priority_chunk: Option<GridPosition>,
    world: String,
    local: bool,
    caves_allowed: bool,
    palette: Option<palette::Palette>,
    dim: String,
    tile_folder: String,
    band: Option<i32>,
    feet: i32,
    auto_top: Option<i32>,
    top: i32,
    last_switch: u64,
    layer: Layer,
    hide_points: bool,
    follow: bool,
    grid: bool,
    options: bool,
    cave_work: Vec<GridPosition>,
    sampled: Vec<(GridPosition, [u8; 256])>,
    cursor: Option<ChunkDeltaCursor>,
    queue: VecDeque<GridPosition>,
    pending: HashSet<GridPosition>,
    tiles: HashMap<GridPosition, Tile>,
    tick: u64,
    texture_dirty: bool,
    save_failed: bool,
    open: bool,
    center: Position,
    previous: Position,
    location: Position,
    pixel_scale: f32,
    player: GridPosition,
    zoom: i32,
    drag: Option<([f32; 2], Position)>,
    rect: [f32; 4],
    texture_ready: bool,
    font_ready: bool,
    uploaded_view: Option<Viewport>,
}

static MAP: LazyLock<Mutex<Atlas>> = LazyLock::new(Default::default);

fn atlas() -> MutexGuard<'static, Atlas> {
    MAP.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn open() -> bool {
    atlas().open
}

pub fn close() {
    let mut map = atlas();
    map.open = false;
    map.layer = if map.caves_allowed {
        Layer::Auto
    } else {
        Layer::Surface
    };
    map.options = false;
    map.drag = None;
}

pub fn show(host: &mut dyn ClientHost) {
    if host.mod_screen_open(ID) {
        let mut map = atlas();
        map.open = true;
        map.center = map.location;
        map.uploaded_view = None;
        map.texture_ready = false;
    }
}

pub fn disconnect(host: &dyn ClientHost) {
    let mut map = atlas();
    map.save(host, usize::MAX);
    if let Some(writer) = map.writer.take() {
        writer.finish(|file, pixels| {
            host.data_files()
                .write(&ConfigPath::new(file).unwrap(), pixels)
                .is_ok()
        });
    }
    *map = Atlas::default();
}

pub fn scan_caves(
    dim: &str,
    private_world: bool,
    mut sample: impl FnMut(GridPosition, i32) -> Option<[u8; 256]>,
) {
    let mut map = atlas();
    let allowed = crate::caves::allowed(map.local, private_world, map.dim == dim);
    if allowed != map.caves_allowed {
        map.caves_allowed = allowed;
        map.layer = if allowed { Layer::Auto } else { Layer::Surface };
        map.auto_top = None;
        map.last_switch = 0;
        map.cave_work.clear();
        map.sampled.clear();
    }
    if !allowed || map.band.is_none() {
        return;
    }
    for key in std::mem::take(&mut map.cave_work) {
        if let Some(pixels) = sample(key, map.top) {
            map.sampled.push((key, pixels));
        }
    }
}

fn detect_cave_ceiling(
    host: &dyn ClientHost,
    level: LevelRef,
    [x, y, z]: [i32; 3],
) -> Option<Option<i32>> {
    let cols: [_; 9] = std::array::from_fn(|i| (x + i as i32 % 3 - 1, z + i as i32 / 3 - 1));
    let heights = host
        .client_surface_heights(&cols, Heightmap::MotionBlockingNoLeaves)
        .ok()?;
    let facts = host.block_states();
    let mut roofs = [None; 9];
    for (i, (bx, bz)) in cols.into_iter().enumerate() {
        let height = heights.get(i).copied().flatten()?;
        if height <= y + 2 {
            return Some(None);
        }
        // Check distant roofs from above so we skip the empty space
        // Only the low ceiling in the middle sets the top
        for by in (y + 2..height.min(y + 5)).chain((y + 5..height).rev()) {
            let state = level.block_state(host, [bx, by, bz])?;
            if facts.is_solid_render(state) == Some(true) {
                roofs[i] = Some(by);
                break;
            }
        }
        if roofs[i].is_none() {
            return Some(None);
        }
    }
    Some(crate::caves::ceiling(y, roofs))
}

pub fn world_id(host: &dyn ClientHost) -> Option<(bool, String)> {
    let server = host.client_session().client_server()?;
    let name = server.save_folder.or(server.address).or(server.name)?;
    Some((
        server.integrated_local,
        name.replace(['\n', '\t', '\r'], " "),
    ))
}

pub fn tick(host: &mut dyn ClientHost) {
    let Some(player) = host.local_player() else {
        return;
    };
    let (Some(level), Some(position), Some(dim), Some((local, world))) = (
        player.level(host),
        player.entity().position(host),
        player.dimension(host),
        world_id(host),
    ) else {
        return;
    };

    let dim = dim.to_string();
    let mut map = atlas();
    if local != map.local || world != map.world || dim != map.dim {
        map.save(host, usize::MAX);
        *map = Atlas {
            writer: map.writer.take(),
            tile_folder: tile_folder(local, &world, &dim),
            local,
            layer: Layer::Surface,
            world,
            dim,
            ..Default::default()
        };
    }
    map.tick += 1;

    map.update_location(host, position);
    map.update_layer(host, level);
    map.queue_changes(host, level);
    map.process_chunks(host);
    map.refresh_tiles(host);
}

impl Atlas {
    fn update_location(&mut self, host: &dyn ClientHost, pos: [f64; 3]) {
        let current = [pos[0], pos[2]];
        self.previous = if self.tick == 1
            || (current[0] - self.location[0]).hypot(current[1] - self.location[1]) > 12.
        {
            current
        } else {
            self.location
        };
        self.location = current;
        self.player = current.map(|n| n.floor() as i32);
        for (key, pixels) in std::mem::take(&mut self.sampled) {
            self.store_cave(host, key, pixels);
        }
        self.feet = pos[1].floor() as i32;
        if self.follow && self.open {
            self.center = current;
        }
    }

    fn update_layer(&mut self, host: &dyn ClientHost, level: LevelRef) {
        let y = self.feet;
        let [x, z] = self.player;
        let nether = self.dim == "minecraft:the_nether";
        if !self.caves_allowed {
            self.layer = Layer::Surface;
            self.auto_top = None;
        } else if nether {
            self.auto_top = (y < 128).then_some((y + 4).min(127));
        } else if (self.tick == 1 || self.tick % 4 == 0)
            && let Some(top) = detect_cave_ceiling(host, level, [x, y, z])
        {
            let switch = top.is_some() != self.auto_top.is_some();
            if !switch || self.last_switch == 0 || self.tick - self.last_switch >= 20 {
                if switch {
                    self.last_switch = self.tick;
                }
                self.auto_top = top;
            }
        }
        let top = match self.layer {
            Layer::Auto => self.auto_top,
            Layer::Surface => None,
            Layer::Manual(t) => Some(t),
        };
        let band = top.map(|t| crate::caves::band(t - 4, self.band));
        if band != self.band {
            self.save(host, usize::MAX);
            self.tiles.clear();
            self.cave_work.clear();
            self.cursor = None;
            self.pending.clear();
            self.queue.clear();
            self.uploaded_view = None;
            self.texture_ready = false;
            self.tile_folder = tile_folder(self.local, &self.world, &self.dim);
            if let Some(by) = band {
                self.tile_folder.push_str(&format!("/cave_{by}"));
            }
            self.band = band;
        }
        // Don't queue the entire map again every time you go up a stair
        if let Some(t) = top
            && self.top != t
            && (self.cursor.is_none() || (self.top - t).abs() >= 3 || self.tick % 12 == 0)
        {
            self.top = t;
            self.cave_work.clear();
            self.cursor = None;
        }
    }

    fn queue_changes(&mut self, host: &dyn ClientHost, level: LevelRef) {
        if let Some(delta) = host.level_chunk_deltas(level, self.cursor) {
            self.cursor = Some(delta.cursor);
            if delta.full {
                self.pending.clear();
                self.queue.clear();
            }
            let [x, z] = self.player.map(|v| v >> 4);
            let mut changes = delta.changes;
            changes.sort_unstable_by_key(|change| {
                (change.pos[0] - x).abs() + (change.pos[1] - z).abs()
            });
            if changes.iter().any(|change| !change.loaded) {
                for change in changes.iter().filter(|change| !change.loaded) {
                    self.pending.remove(&change.pos);
                }
                let Atlas { queue, pending, .. } = self;
                queue.retain(|chunk| pending.contains(chunk));
            }
            for change in changes {
                if change.loaded && self.pending.insert(change.pos) {
                    self.queue.push_back(change.pos);
                }
            }
        }
        // Load nearby chunks first after a teleport
        let [x, z] = self.player.map(|v| v >> 4);
        if self.tick % 10 == 0 && self.queue.len() > 40 && self.priority_chunk != Some([x, z]) {
            self.priority_chunk = Some([x, z]);
            self.queue
                .make_contiguous()
                .sort_unstable_by_key(|[cx, cz]| (cx - x).abs().max((cz - z).abs()));
        }
    }

    fn process_chunks(&mut self, host: &dyn ClientHost) {
        // Spread the surface reads over a few ticks
        let start = Instant::now();
        const CHUNKS_PER_TICK: usize = 4;
        const BUDGET: std::time::Duration = std::time::Duration::from_micros(700);
        for i in 0..CHUNKS_PER_TICK {
            if i > 0 && start.elapsed() >= BUDGET {
                break;
            }
            let Some(chunk) = self.queue.pop_front() else {
                break;
            };
            self.pending.remove(&chunk);
            if self.band.is_some() {
                if self.cave_work.len() < 8 {
                    self.cave_work.push(chunk);
                } else {
                    self.pending.insert(chunk);
                    self.queue.push_front(chunk);
                    break;
                }
            } else {
                self.record_surface(host, chunk);
            }
        }
    }

    fn refresh_tiles(&mut self, host: &mut dyn ClientHost) {
        if self.tick % 5 == 0 {
            self.save(host, 1);
        }
        if self.tiles.len() > 180 {
            self.save(host, 2);
            let now = self.tick;
            self.tiles.retain(|_, t| t.dirty || now - t.last < 60);
        }
        if (self.open || on(MiniMap))
            && (self.uploaded_view != Some(self.viewport())
                || (self.texture_dirty && self.tick % 3 == 0))
        {
            self.upload(host);
        }
    }
}

impl Atlas {
    fn blocks_per_pixel(&self) -> f32 {
        let scale = self.pixel_scale.max(1.);
        let texels_per_block = 2f32.powi(-self.zoom);
        let span = self.rect[2].max(self.rect[3]) * scale;
        // Leave half a stride on each side
        let pixels = (span / MAP_SPAN as f32)
            .round()
            .max((span / (WORLD_TEXTURE_SIZE - 128) as f32).ceil())
            .max(1.);
        scale / (pixels * texels_per_block)
    }

    fn offset(&self, [mx, my]: [f32; 2]) -> [f32; 2] {
        let [x, y, w, host] = self.rect;
        [mx - x - w / 2., my - y - host / 2.]
    }
}

pub fn key(host: &dyn ClientHost, k: &str) {
    if k == "key.keyboard.escape"
        || host
            .mod_key(ID, WorldMap.id())
            .is_some_and(|(key, _)| key == k)
    {
        data().close = true;
    } else if k == "key.keyboard.space" {
        let mut map = atlas();
        map.center = map.location;
    }
}

pub fn press(mouse: [f32; 2], button: i32) {
    let mut map = atlas();
    if button == 0
        && let Some(action) = map.button_at(mouse)
    {
        map.action(action);
        return;
    }
    if button == 0 {
        map.follow = false;
        map.drag = Some((mouse, map.center));
    }
    if button == 1 {
        map.drag = None;
        map.center = map.location;
    }
}

pub fn release() {
    atlas().drag = None;
}

pub fn drag(mouse: [f32; 2]) {
    let mut map = atlas();
    if let Some((origin, start)) = map.drag {
        map.center = std::array::from_fn(|i| {
            (start[i] + ((origin[i] - mouse[i]) * map.blocks_per_pixel()) as f64)
                .clamp(-30000000., 30000000.)
        });
    }
}

pub fn scroll(mouse: [f32; 2], amount: f64) {
    let mut map = atlas();
    if amount == 0. || !amount.is_finite() {
        return;
    }
    let next = (map.zoom - amount.signum() as i32).clamp(-4, 2);
    if next == map.zoom {
        return;
    }
    map.follow = false;
    let before = map.blocks_per_pixel();
    map.zoom = next;
    let diff = before - map.blocks_per_pixel();
    let offset = map.offset(mouse);
    map.center = std::array::from_fn(|i| {
        (map.center[i] + (offset[i] * diff) as f64).clamp(-30000000., 30000000.)
    });
    map.drag = None;
}
