//! What BetterF3's modules read from the game that the mod API has no call for. The mixin
//! `debug_lines` fills [`GameData`] from Horizon's own `DebugEntry*` sources every frame the
//! debug overlay is drawn; `server_debug` adds what only the server thread knows.

use std::sync::Mutex;
use std::time::Instant;

/// A targeted block or fluid: position, id, properties and tags (`#namespace:path`).
#[derive(Clone, Default)]
pub struct Target {
    pub pos: [i32; 3],
    pub id: String,
    pub properties: Vec<(String, String)>,
    pub tags: Vec<String>,
}

#[derive(Clone, Default)]
pub struct GameData {
    /// The debug overlay is open (it stays open while BetterF3 slides out).
    pub overlay: bool,
    /// No screen, or the chat (`DebugRenderer.newText`).
    pub screen_ok: bool,
    pub render_distance: i32,
    pub graphics_preset: String,
    pub clouds: String,
    pub biome_blend: i32,
    pub max_fps: u32,
    pub vsync: bool,
    pub post_effects: Vec<String>,
    pub integrated: bool,
    /// `IntegratedServer.getCurrentSmoothedTickTime`.
    pub tick_ms: f32,
    /// Average packets sent and received.
    pub packets: [f32; 2],
    pub sprinting: bool,
    pub stepping: bool,
    pub frozen: bool,
    pub rendered_sections: usize,
    pub total_sections: usize,
    pub pending_sections: usize,
    pub chunk_cache: usize,
    pub loaded_chunks: usize,
    pub forced_chunks: usize,
    pub server_chunks_line: Option<String>,
    pub spawn_line: Option<String>,
    pub entities_rendered: usize,
    pub entities_total: usize,
    pub particles: usize,
    /// Static used, static max, streaming used, streaming max.
    pub sounds: [usize; 4],
    pub mood: f32,
    pub fps_chart: bool,
    pub network_chart: bool,
    pub dimension: String,
    /// The player's chunk is loaded on the client.
    pub chunk_loaded: bool,
    pub sky_light: u8,
    pub block_light: u8,
    /// `LevelChunk.getHeight` for WORLD_SURFACE, MOTION_BLOCKING, MOTION_BLOCKING_NO_LEAVES.
    pub heights: [i32; 3],
    /// The server chunk's WORLD_SURFACE, OCEAN_FLOOR, MOTION_BLOCKING, MOTION_BLOCKING_NO_LEAVES.
    pub server_heights: Option<[i32; 4]>,
    pub biome: String,
    /// Effective difficulty at the feet, inside the build height.
    pub difficulty: Option<f32>,
    pub day_time: i64,
    /// Used, allocated and maximum bytes, where Horizon reads them.
    pub memory: Option<[u64; 3]>,
    pub cpu: String,
    pub framebuffer: [i32; 2],
    pub vendor: String,
    pub gpu: String,
    pub graphics_api: String,
    pub gpu_driver: String,
    pub gpu_utilization: f64,
    pub target_block: Option<Target>,
    pub target_fluid: Option<Target>,
    pub target_entity: Option<String>,
}

/// What the server thread reports: sky and block light and the slime chunk, at the feet.
#[derive(Clone, Copy, Default)]
pub struct ServerData {
    pub sky: u8,
    pub block: u8,
    pub slime: bool,
}

static DATA: Mutex<Option<(Instant, Box<GameData>)>> = Mutex::new(None);
static SERVER: Mutex<Option<ServerData>> = Mutex::new(None);

pub fn set(data: GameData) {
    if let Ok(mut d) = DATA.lock() {
        *d = Some((Instant::now(), Box::new(data)));
    }
}

/// The last frame's data, unless the overlay has stopped being drawn.
pub fn latest() -> Option<Box<GameData>> {
    let d = DATA.lock().ok()?;
    d.as_ref().filter(|(at, _)| at.elapsed().as_millis() < 250).map(|(_, d)| d.clone())
}

/// The overlay is being drawn and is open.
pub fn overlay_open() -> bool {
    DATA.lock().is_ok_and(|d| d.as_ref().is_some_and(|(at, d)| d.overlay && at.elapsed().as_millis() < 250))
}

pub fn set_server(data: ServerData) {
    if let Ok(mut s) = SERVER.lock() {
        *s = Some(data);
    }
}

pub fn server() -> Option<ServerData> {
    SERVER.lock().ok().and_then(|s| *s)
}

/// The CPU's name, asked for once.
pub fn cpu(read: impl FnOnce() -> String) -> String {
    static CPU: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    CPU.get_or_init(read).clone()
}
