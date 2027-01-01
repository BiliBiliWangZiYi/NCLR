//! `BaseModule` and its subclasses: the colours, the per-line switches and each module's lines.

use mod_api::text::TextStyle;
use mod_api::Text;

use crate::data::{GameData, ServerData};

pub const DARK_GREEN: u32 = 0x00AA00;
pub const DARK_AQUA: u32 = 0x00AAAA;
pub const GOLD: u32 = 0xFFAA00;
pub const GRAY: u32 = 0xAAAAAA;
pub const GREEN: u32 = 0x55FF55;
pub const AQUA: u32 = 0x55FFFF;
pub const RED: u32 = 0xFF5555;
pub const YELLOW: u32 = 0xFFFF55;

/// A `Component`: runs of text, each with its own colour or the renderer's.
#[derive(Clone, Default, PartialEq)]
pub struct Line(pub Vec<(String, Option<u32>)>);

impl Line {
    pub fn colored(text: impl Into<String>, rgb: u32) -> Line {
        Line(vec![(text.into(), Some(rgb))])
    }
    pub fn plain(text: impl Into<String>) -> Line {
        Line(vec![(text.into(), None)])
    }
    pub fn append(mut self, other: Line) -> Line {
        self.0.extend(other.0);
        self
    }
    pub fn string(&self) -> String {
        self.0.iter().map(|s| s.0.as_str()).collect()
    }
    pub fn to_text(&self) -> Text {
        let mut text = Text::literal("");
        for (run, color) in &self.0 {
            let mut style = TextStyle::default();
            if let Some(rgb) = color {
                style.color = Some(format!("#{:06X}", rgb & 0xFF_FFFF));
            }
            text = text.append(Text::literal(run.clone()).with_style(style));
        }
        text
    }
}

/// A legacy colour code inside a value (`ChatFormatting.RED + "100%"`) over the value colour.
fn value(text: impl Into<String>, color: u32) -> Line {
    Line::colored(text, color)
}

/// `format.betterf3.default_format`.
fn kv(name: &str, v: Line, nc: u32) -> Line {
    Line::colored(name, nc).append(Line::plain(": ")).append(v)
}

/// `format.betterf3.total` (`%s %s/%s: %s/%s`): custom lines colour their literals as the name.
fn total(name: &str, a: (&str, u32), b: (&str, u32), va: String, vb: String, nc: u32) -> Line {
    Line(vec![
        (name.into(), Some(nc)),
        (" ".into(), Some(nc)),
        (a.0.into(), Some(a.1)),
        ("/".into(), Some(nc)),
        (b.0.into(), Some(b.1)),
        (": ".into(), Some(nc)),
        (va, Some(a.1)),
        ("/".into(), Some(nc)),
        (vb, Some(b.1)),
    ])
}

/// `format.betterf3.coords` (`%s: %s  %s  %s`).
fn coords(name: Line, v: [String; 3], xyz: [u32; 3], nc: u32) -> Line {
    let [x, y, z] = v;
    name.append(Line(vec![
        (": ".into(), Some(nc)),
        (x, Some(xyz[0])),
        ("  ".into(), Some(nc)),
        (y, Some(xyz[1])),
        ("  ".into(), Some(nc)),
        (z, Some(xyz[2])),
    ]))
}

/// `Utils.formattedFromString`: `name: value` split at the first colon.
fn formatted(s: &str, nc: u32, vc: u32) -> Line {
    match s.split_once(':') {
        Some((name, rest)) => Line::colored(name, nc).append(Line::plain(":")).append(value(rest, vc)),
        None => Line::plain(s),
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Minecraft,
    Fps,
    Graphics,
    Server,
    Coords,
    Chunks,
    Location,
    Entity,
    Sound,
    Help,
    Empty,
    MiscLeft,
    System,
    MiscRight,
    Target,
}

impl Kind {
    pub const ALL: [Kind; 15] = [
        Kind::Minecraft,
        Kind::Fps,
        Kind::Graphics,
        Kind::Server,
        Kind::Coords,
        Kind::Chunks,
        Kind::Location,
        Kind::Entity,
        Kind::Sound,
        Kind::Help,
        Kind::Empty,
        Kind::MiscLeft,
        Kind::System,
        Kind::MiscRight,
        Kind::Target,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Kind::Minecraft => "minecraft",
            Kind::Fps => "fps",
            Kind::Graphics => "graphics",
            Kind::Server => "server",
            Kind::Coords => "coords",
            Kind::Chunks => "chunks",
            Kind::Location => "location",
            Kind::Entity => "entity",
            Kind::Sound => "sound",
            Kind::Help => "help",
            Kind::Empty => "empty",
            Kind::MiscLeft => "miscleft",
            Kind::System => "system",
            Kind::MiscRight => "miscright",
            Kind::Target => "target",
        }
    }

    pub fn by_id(id: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.id() == id)
    }

    /// `toString`: the translation key of the module's name.
    pub fn key(self) -> String {
        format!("text.betterf3.module.{}", self.id())
    }

    pub fn default_colors(self) -> (u32, u32) {
        match self {
            Kind::Minecraft => (0xA0522D, DARK_GREEN),
            Kind::Fps | Kind::Empty => (0xFFFFFF, 0xFFFFFF),
            Kind::Graphics | Kind::Sound | Kind::System => (GOLD, AQUA),
            Kind::Server => (GRAY, YELLOW),
            Kind::Coords => (RED, 0xFFFFFF),
            Kind::Chunks | Kind::Target => (0x00AAFF, YELLOW),
            Kind::Location => (DARK_GREEN, AQUA),
            Kind::Entity => (RED, YELLOW),
            Kind::Help | Kind::MiscLeft | Kind::MiscRight => (0xFDFD96, AQUA),
        }
    }

    /// The module's own colour settings: the JSON key, the screen's key and the default.
    pub fn extra_colors(self) -> &'static [(&'static str, &'static str, u32)] {
        match self {
            Kind::Coords => &[("color_x", "x", RED), ("color_y", "y", GREEN), ("color_z", "z", AQUA)],
            Kind::Fps => &[("color_high", "fps.high", GREEN), ("color_med", "fps.medium", YELLOW), ("color_low", "fps.low", RED)],
            Kind::Chunks => &[
                ("chunks_enabled_color", "chunks.enabled", GREEN),
                ("chunks_disabled_color", "chunks.disabled", RED),
                ("total_chunks_color", "chunks.total", GOLD),
            ],
            Kind::Entity => &[("total_entities_color", "entities.total", GOLD)],
            Kind::Help => &[("enabled_color", "help.enabled", GREEN), ("disabled_color", "help.disabled", RED)],
            Kind::Sound => &[("maximum_color", "sound.maximum", DARK_AQUA)],
            _ => &[],
        }
    }

    /// The `DebugLine` ids, in order.
    pub fn line_ids(self) -> &'static [&'static str] {
        match self {
            Kind::Minecraft => &["minecraft"],
            Kind::Fps => &["fps"],
            Kind::Graphics => &["render_distance", "graphics", "clouds", "biome_blend_radius", "shader"],
            Kind::Server => &["server_tick", "packets_sent", "packets_received", "tick_manager_status"],
            Kind::Coords => &[
                "player_coords",
                "block_coords",
                "chunk_relative_coords",
                "chunk_coords",
                "velocity",
                "absolute_velocity",
                "horizontal_velocity",
            ],
            Kind::Chunks => &[
                "chunk_sections",
                "chunk_culling",
                "pending_chunks",
                "pending_uploads",
                "available_buffers",
                "client_chunk_cache",
                "loaded_chunks",
                "loaded_chunks_server",
                "forceloaded_chunks",
                "spawn_chunks",
                "chunk_file",
            ],
            Kind::Location => &[
                "dimension",
                "facing",
                "rotation",
                "light",
                "light_server",
                "highest_block",
                "highest_block_server",
                "biome",
                "local_difficulty",
                "day_ticks",
                "days_played",
                "slime_chunk",
            ],
            Kind::Entity => &[
                "particles",
                "entities",
                "monster",
                "creature",
                "ambient",
                "axolotls",
                "underground_water_creature",
                "water_creature",
                "water_ambient",
                "misc",
            ],
            Kind::Sound => &["sounds", "ambient_sounds", "mood"],
            Kind::Help => &["pie_graph_new", "fps_tps_new", "ping", "help"],
            // Twenty "nothing" lines: one entry, as they share the id.
            Kind::Empty => &["nothing"],
            Kind::MiscLeft => &["misc_left"],
            Kind::MiscRight => &["misc_right"],
            Kind::System => &[
                "time",
                "java_version",
                "memory_usage",
                "allocation_rate",
                "allocated_memory",
                "cpu",
                "display",
                "gpu",
                "gpu_utilization",
                "graphics_api",
                "gpu_driver",
            ],
            Kind::Target => &[
                "targeted_block",
                "id_block",
                "block_states",
                "block_tags",
                "nothing",
                "targeted_fluid",
                "id_fluid",
                "fluid_states",
                "fluid_tags",
                "nothing2",
                "targeted_entity",
            ],
        }
    }

    /// The lines Java marks `inReducedDebug`.
    fn reduced(self, line: usize) -> bool {
        match self {
            Kind::Minecraft | Kind::Fps | Kind::Server | Kind::Help | Kind::Empty | Kind::System => true,
            Kind::MiscLeft | Kind::MiscRight => true,
            Kind::Graphics => line == 0 || line == 3,
            Kind::Coords => line == 2,
            Kind::Chunks => matches!(line, 0 | 2 | 3 | 4 | 5),
            Kind::Entity => line < 2,
            _ => false,
        }
    }
}

static NEXT_UID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

#[derive(Clone, PartialEq)]
pub struct Module {
    /// Tells a module apart from another of its kind.
    pub uid: u64,
    pub kind: Kind,
    pub name_color: u32,
    pub value_color: u32,
    pub enabled: bool,
    /// [`Kind::extra_colors`], in order.
    pub extra: [u32; 3],
    pub empty_lines: i32,
    pub memory_color_toggle: bool,
    pub time_format: String,
    pub lines: Vec<bool>,
}

impl Module {
    pub fn new(kind: Kind) -> Module {
        let (name_color, value_color) = kind.default_colors();
        let mut extra = [0; 3];
        for (slot, (_, _, color)) in extra.iter_mut().zip(kind.extra_colors()) {
            *slot = *color;
        }
        Module {
            uid: NEXT_UID.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            kind,
            name_color,
            value_color,
            enabled: true,
            extra,
            empty_lines: 1,
            memory_color_toggle: true,
            time_format: "HH:mm:ss".into(),
            lines: vec![true; kind.line_ids().len()],
        }
    }
}

/// Everything a module's `update` reads.
pub struct Snapshot<'a> {
    pub game: &'a GameData,
    pub server: Option<ServerData>,
    pub reduced: bool,
    pub fps: i32,
    pub game_version: String,
    pub brand: String,
    pub in_world: bool,
    /// The camera entity's position, rotation and feet block.
    pub pos: Option<[f64; 3]>,
    pub rotation: [f32; 2],
    pub velocity: [f64; 3],
    pub mod_version: &'a str,
    pub lang: &'a dyn Fn(&str) -> String,
    pub time: &'a dyn Fn(&str) -> Option<String>,
    pub allocation_rate: i64,
}

fn java_round(v: f32) -> i64 {
    (f64::from(v) + 0.5).floor() as i64
}

fn wrap_degrees(a: f32) -> f32 {
    let mut f = a % 360.0;
    if f >= 180.0 {
        f -= 360.0;
    }
    if f < -180.0 {
        f += 360.0;
    }
    f
}

/// `Direction.fromYRot`: the direction's id and the axis it looks along.
fn facing(yaw: f32) -> (&'static str, &'static str) {
    match ((yaw / 90.0 + 0.5).floor() as i32).rem_euclid(4) {
        0 => ("south", "positive_z"),
        1 => ("west", "negative_x"),
        2 => ("north", "negative_z"),
        _ => ("east", "positive_x"),
    }
}

/// `"%s: %s"` lines of a `SC:` spawn state: the chunk count, then each category's.
fn spawn_counts(line: &str) -> Vec<i64> {
    line.split(',').filter_map(|p| p.rsplit(' ').next()?.parse().ok()).collect()
}

/// `Module.linesFormatted`: the module's update, then the active and enabled lines.
pub fn lines(m: &Module, s: &Snapshot) -> Vec<Line> {
    let (nc, vc) = (m.name_color, m.value_color);
    let g = s.game;
    let lang = s.lang;
    let name = |id: &str| lang(&format!("text.betterf3.line.{id}"));
    let ids = m.kind.line_ids();
    let mut out = Vec::new();
    let shown = |i: usize| m.lines.get(i).copied().unwrap_or(true) && (!s.reduced || m.kind.reduced(i));
    // A line with its default format: hidden when it was never given a value.
    let mut push = |i: usize, v: Option<Line>| {
        if let Some(v) = v
            && shown(i)
        {
            out.push(kv(&name(ids[i]), v, nc));
        }
    };
    let val = |t: String| Some(value(t, vc));
    let feet = s.pos.map(|p| p.map(|v| v.floor() as i32));
    match m.kind {
        Kind::Minecraft => {
            if shown(0) {
                let v = &s.game_version;
                out.push(
                    Line::colored(name("minecraft"), nc)
                        .append(Line::plain(" "))
                        .append(value(format!("{v} ({v}/horizon)"), vc)),
                );
            }
        }
        Kind::Fps => {
            if shown(0) {
                let limit = if g.max_fps >= 260 { name("fps.unlimited") } else { g.max_fps.to_string() };
                let vsync = if g.vsync { name("fps.vsync") } else { String::new() };
                let text = format!("{} fps / {limit} fps {vsync}", s.fps);
                let color = m.extra[if s.fps >= 60 { 0 } else if s.fps >= 20 { 1 } else { 2 }];
                out.push(Line::colored(text.trim(), color));
            }
        }
        Kind::Graphics => {
            push(0, val(g.render_distance.to_string()));
            let mut preset = g.graphics_preset.to_lowercase();
            if let Some(first) = preset.get_mut(0..1) {
                first.make_ascii_uppercase();
            }
            push(1, val(preset));
            let clouds = match g.clouds.as_str() {
                "false" => "off",
                "fast" => "fast",
                _ => "fancy",
            };
            push(2, val(name(clouds)));
            push(3, val(g.biome_blend.to_string()));
            push(4, (!g.post_effects.is_empty()).then(|| value(g.post_effects.join(", "), vc)));
        }
        Kind::Server => {
            if shown(0) {
                if g.integrated {
                    let text = format!("{} at {} ms ticks", name("integrated_server"), java_round(g.tick_ms));
                    out.push(Line::colored(text, nc));
                } else {
                    out.push(Line::colored(s.brand.clone(), nc));
                }
            }
            let mut push = |i: usize, t: String| {
                if shown(i) {
                    out.push(kv(&name(ids[i]), value(t, vc), nc));
                }
            };
            push(1, java_round(g.packets[0]).to_string());
            push(2, java_round(g.packets[1]).to_string());
            if s.in_world {
                let status = if g.sprinting {
                    "sprinting"
                } else if g.stepping {
                    "stepping"
                } else if g.frozen {
                    "frozen"
                } else {
                    "normal"
                };
                push(3, name(&format!("tick_manager_status.{status}")));
            }
        }
        Kind::Coords => {
            let (Some(p), Some(b)) = (s.pos, feet) else { return out };
            let xyz = [m.extra[0], m.extra[1], m.extra[2]];
            let header = Line(vec![("X".into(), Some(xyz[0])), ("Y".into(), Some(xyz[1])), ("Z".into(), Some(xyz[2]))]);
            let fmt = |v: [f64; 3]| v.map(|x| format!("{x:.3}"));
            let ints = |v: [i32; 3]| v.map(|x| x.to_string());
            let mult = f64::from(s.fps.min(20));
            let v = s.velocity.map(|x| x * mult);
            let rows = [
                (header, [format!("{:.3}", p[0]), format!("{:.5}", p[1]), format!("{:.3}", p[2])]),
                (Line::colored(name(ids[1]), nc), ints(b)),
                (Line::colored(name(ids[2]), nc), ints(b.map(|v| v & 15))),
                (Line::colored(name(ids[3]), nc), ints(b.map(|v| v >> 4))),
                (Line::colored(name(ids[4]), nc), fmt(v)),
            ];
            for (i, (head, values)) in rows.into_iter().enumerate() {
                if shown(i) {
                    out.push(coords(head, values, xyz, nc));
                }
            }
            let abs = (s.velocity[0].powi(2) + s.velocity[1].powi(2) + s.velocity[2].powi(2)).sqrt() * mult;
            let hor = (s.velocity[0].powi(2) + s.velocity[2].powi(2)).sqrt() * mult;
            let dn = m.kind.default_colors().0;
            for (i, v) in [(5, abs), (6, hor)] {
                if shown(i) {
                    out.push(kv(&name(ids[i]), value(format!("{v:.3}"), dn), nc));
                }
            }
        }
        Kind::Chunks => {
            if shown(0) {
                out.push(total(
                    &name("chunk_sections"),
                    (&name("rendered"), vc),
                    (&name("total"), m.extra[2]),
                    g.rendered_sections.to_string(),
                    g.total_sections.to_string(),
                    nc,
                ));
            }
            let mut push = |i: usize, v: Option<Line>| {
                if let Some(v) = v
                    && shown(i)
                {
                    out.push(kv(&name(ids[i]), v, nc));
                }
            };
            // `smartCull` is always on; Horizon has no buffer pool.
            push(1, Some(value(name("enabled"), m.extra[0])));
            push(2, val(g.pending_sections.to_string()));
            push(3, val(g.pending_sections.to_string()));
            push(4, val("0".into()));
            push(5, val(g.chunk_cache.to_string()));
            push(6, val(g.loaded_chunks.to_string()));
            let server_loaded = g
                .server_chunks_line
                .as_deref()
                .and_then(|l| l.split("W: ").nth(1)?.split(' ').next())
                .filter(|_| g.integrated);
            push(7, server_loaded.map(|t| value(t, vc)));
            push(8, val(g.forced_chunks.to_string()));
            let spawn = g.spawn_line.as_deref().and_then(|l| spawn_counts(l).first().copied());
            push(9, spawn.map(|n| value(n.to_string(), vc)));
            if let Some(b) = feet {
                let (cx, cz) = (b[0] >> 4, b[2] >> 4);
                push(10, val(format!("r.{}.{}.mca ({}, {})", cx >> 5, cz >> 5, cx & 31, cz & 31)));
            }
        }
        Kind::Location => {
            if feet.is_none() || !s.in_world {
                return out;
            }
            let chunk;
            let mut server_light = String::new();
            let (mut highest, mut highest_server) = (String::new(), String::new());
            let (mut difficulty, mut slime) = (String::new(), String::new());
            if !g.chunk_loaded {
                chunk = name("waiting_chunk");
            } else {
                let total = g.sky_light.max(g.block_light);
                chunk = format!("Total: {total}  Sky: {}  Block: {}", g.sky_light, g.block_light);
                // A server's own level in single player, the client's otherwise.
                let (sky, block) = match s.server.filter(|_| g.integrated) {
                    Some(sv) => (sv.sky, sv.block),
                    None => (g.sky_light, g.block_light),
                };
                server_light = format!("Sky: {sky}  Block: {block}");
                let join = |names: &[&str], values: &[i32]| {
                    let parts: Vec<String> =
                        names.iter().zip(values).filter(|(_, y)| **y > -1).map(|(n, y)| format!("{n}: {y}")).collect();
                    parts.join("  ")
                };
                highest = join(&["S", "M", "ML"], &g.heights);
                if let Some(h) = g.server_heights.filter(|_| g.integrated) {
                    highest_server = join(&["S", "O", "M", "ML"], &h);
                }
                if let Some(effective) = g.difficulty {
                    let special = if effective < 2.0 { 0.0 } else if effective > 4.0 { 1.0 } else { (effective - 2.0) / 2.0 };
                    difficulty = format!("{effective:.2}  {}: {special:.2}", name("clamped"));
                }
                slime = if g.integrated {
                    name(if s.server.is_some_and(|sv| sv.slime) { "slime_chunk.true" } else { "slime_chunk.false" })
                } else {
                    name("slime_chunk.unknown")
                };
            }
            let dir = g.dimension.clone();
            let (face, axis) = facing(s.rotation[0]);
            let yaw = format!("{:.1}", wrap_degrees(s.rotation[0]));
            let pitch = format!("{:.1}", wrap_degrees(s.rotation[1]));
            // Values set every update show even when empty, as in Java.
            push(0, val(dir));
            push(1, val(format!("{} ({})", name(face), name(axis))));
            push(2, val(format!("Yaw: {yaw}  Pitch: {pitch}")));
            push(3, val(chunk));
            push(4, val(server_light));
            push(5, val(highest));
            push(6, val(highest_server));
            push(7, val(g.biome.clone()));
            push(8, val(difficulty));
            push(9, val((g.day_time % 24000).to_string()));
            push(10, val((g.day_time / 24000).to_string()));
            push(11, val(slime));
        }
        Kind::Entity => {
            push(0, val(g.particles.to_string()));
            if shown(1) {
                out.push(total(
                    &name("entities"),
                    (&name("rendered"), vc),
                    (&name("total"), m.extra[0]),
                    g.entities_rendered.to_string(),
                    g.entities_total.to_string(),
                    nc,
                ));
            }
            if g.integrated
                && let Some(counts) = g.spawn_line.as_deref().map(spawn_counts)
            {
                for i in 2..ids.len() {
                    if let Some(n) = counts.get(i - 1)
                        && shown(i)
                    {
                        out.push(kv(&name(ids[i]), value(n.to_string(), vc), nc));
                    }
                }
            }
        }
        Kind::Sound => {
            for (i, used, max) in [(0, g.sounds[0], g.sounds[1]), (1, g.sounds[2], g.sounds[3])] {
                if shown(i) {
                    out.push(total(
                        &name(ids[i]),
                        (&name("playing"), vc),
                        (&name("maximum"), m.extra[0]),
                        used.to_string(),
                        max.to_string(),
                        nc,
                    ));
                }
            }
            if s.in_world && shown(2) {
                out.push(kv(&name("mood"), value(format!("{}%", java_round(g.mood * 100.0)), vc), nc));
            }
        }
        Kind::Help => {
            let vis = |on: bool| {
                Some(if on { value(name("visible"), m.extra[0]) } else { value(name("hidden"), m.extra[1]) })
            };
            // Horizon has no profiler pie chart.
            push(0, vis(false));
            push(1, vis(g.fps_chart));
            push(2, vis(g.network_chart));
            push(3, val(name("help_press")));
        }
        Kind::Empty => {
            for _ in 0..m.empty_lines.clamp(0, 20) {
                out.push(Line::default());
            }
        }
        // `DebugMixin` leaves only BetterF3's own empty debug entry running, so neither list gets a
        // vanilla line: Misc Left has none and Misc Right has the version.
        Kind::MiscLeft => {}
        Kind::MiscRight => {
            if shown(0) {
                out.push(formatted(&format!("BetterF3 Version: {}", s.mod_version), nc, vc));
            }
        }
        Kind::System => {
            push(0, (s.time)(&m.time_format).map(|t| value(t, vc)));
            // 1, "Java Version": Horizon runs no Java.
            if let Some([used, allocated, max]) = g.memory {
                let mib = |b: u64| b / 1024 / 1024;
                let percent = used * 100 / max.max(1);
                let color = if !m.memory_color_toggle {
                    vc
                } else if percent >= 90 {
                    RED
                } else if percent >= 60 {
                    YELLOW
                } else {
                    GREEN
                };
                push(2, Some(value(format!(" {percent}% {:03}/{:03} MB", mib(used), mib(max)), color)));
                let mut push = |i: usize, t: String| {
                    if shown(i) {
                        out.push(kv(&name(ids[i]), value(t, vc), nc));
                    }
                };
                push(3, format!(" {} MB/s", s.allocation_rate / 1024 / 1024));
                push(4, format!(" {}% {:03}MB", allocated * 100 / max.max(1), mib(allocated)));
            }
            let mut push = |i: usize, t: String, color: u32| {
                if shown(i) && !t.is_empty() {
                    out.push(kv(&name(ids[i]), value(t, color), nc));
                }
            };
            push(5, g.cpu.clone(), vc);
            push(6, format!("{} x {} ({})", g.framebuffer[0], g.framebuffer[1], g.vendor), vc);
            push(7, g.gpu.clone(), vc);
            let used = g.gpu_utilization;
            if used > 100.0 {
                push(8, "100%".into(), RED);
            } else if used > 0.0 {
                push(8, format!("{}%", (used + 0.5).floor() as i64), vc);
            } else {
                push(8, "N/A".into(), vc);
            }
            push(9, g.graphics_api.clone(), vc);
            push(10, g.gpu_driver.clone(), vc);
        }
        Kind::Target => {
            let mut target = |base: usize, t: &Option<crate::data::Target>| {
                let Some(t) = t else { return };
                if shown(base) {
                    let at = format!("{}, {}, {}", t.pos[0], t.pos[1], t.pos[2]);
                    out.push(kv(&name(ids[base]), value(at, vc), nc));
                }
                if shown(base + 1) {
                    out.push(kv(&name(ids[base + 1]), value(t.id.clone(), vc), nc));
                }
                if shown(base + 2) {
                    for (k, v) in &t.properties {
                        let color = match v.as_str() {
                            "true" => GREEN,
                            "false" => RED,
                            _ => vc,
                        };
                        out.push(Line::colored(k.clone(), nc).append(Line::plain(":")).append(value(format!(" {v}"), color)));
                    }
                }
                if shown(base + 3) {
                    out.extend(t.tags.iter().map(|tag| formatted(tag, nc, vc)));
                }
            };
            target(0, &g.target_block);
            target(5, &g.target_fluid);
            if let Some(entity) = &g.target_entity
                && shown(10)
            {
                out.push(kv(&name("targeted_entity"), value(entity.clone(), vc), nc));
            }
        }
    }
    out
}
