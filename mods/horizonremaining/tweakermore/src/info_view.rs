//! `impl/features/infoView`: floating text over blocks (beacon effects, command block content,
//! comparator level, hopper cooldown, growth speed, dust update order, structure block content,
//! the damage of an exploding bed or respawn anchor).
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use mod_api::client::hud_layout::{Blend, PoseOp};
use mod_api::{CameraType, ClientHost, ClipBlock, ClipFluid, Direction, EquipmentSlot, GuiDraw, Host, LevelRef, LightLayer, ServerHost, Tag, Text};

use crate::malilib::config::ConfigFile;
use crate::options::OPTIONS;

/// `TextRenderer.DEFAULT_FONT_SCALE`: blocks per font pixel.
const FONT_SCALE: f64 = 0.025;
const MARGIN: i32 = 5;
const ICON: i32 = 9;
const LINE: i32 = 10;
const BACKGROUND: u32 = 0x3F00_0000;
const WHITE: u32 = 0xFFFF_FFFF;

fn value(c: &ConfigFile, name: &str) -> String {
    OPTIONS.iter().find(|o| o.name == name).map_or_else(String::new, |o| o.string(c).to_string())
}

fn number(c: &ConfigFile, name: &str) -> f64 {
    OPTIONS.iter().find(|o| o.name == name).map_or(0.0, |o| o.double(c))
}

fn integer(c: &ConfigFile, name: &str) -> i32 {
    OPTIONS.iter().find(|o| o.name == name).map_or(0, |o| o.int(c) as i32)
}

pub fn flag(c: &ConfigFile, name: &str) -> bool {
    OPTIONS.iter().find(|o| o.name == name).is_some_and(|o| o.bool(c))
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Beacon,
    CommandBlock,
    Comparator,
    Dust,
    Growth,
    Hopper,
    Structure,
    Respawn,
}

const KINDS: [(Kind, &str); 8] = [
    (Kind::Beacon, "infoViewBeacon"),
    (Kind::CommandBlock, "infoViewCommandBlock"),
    (Kind::Comparator, "infoViewComparator"),
    (Kind::Hopper, "infoViewHopper"),
    (Kind::Growth, "infoViewGrowthSpeed"),
    (Kind::Dust, "infoViewRedstoneDustUpdateOrder"),
    (Kind::Structure, "infoViewStructureBlock"),
    (Kind::Respawn, "infoViewRespawnBlockExplosion"),
];

impl Kind {
    fn matches(self, id: &str) -> bool {
        let id = id.strip_prefix("minecraft:").unwrap_or(id);
        match self {
            Kind::Beacon => id == "beacon",
            Kind::CommandBlock => id.ends_with("command_block"),
            Kind::Comparator => id == "comparator",
            Kind::Dust => id == "redstone_wire",
            Kind::Growth => crop(id).is_some() || mushroom(id) || copper(id).is_some(),
            Kind::Hopper => id == "hopper",
            Kind::Structure => id == "structure_block",
            Kind::Respawn => id.ends_with("_bed") || id == "respawn_anchor",
        }
    }

    fn has_block_entity(self) -> bool {
        // Horizon lists no block entity for a comparator, so those are looked for by block.
        !matches!(self, Kind::Comparator | Kind::Dust | Kind::Growth | Kind::Respawn)
    }
}

/// The crop a stem or crop block grows as (`CropGrowthSpeedRendererHandler`).
fn crop(id: &str) -> Option<&'static str> {
    Some(match id {
        "wheat" => "wheat",
        "carrots" => "carrots",
        "potatoes" => "potatoes",
        "beetroots" => "beetroots",
        "torchflower_crop" => "torchflower_crop",
        "melon_stem" | "attached_melon_stem" => "melon_stem",
        "pumpkin_stem" | "attached_pumpkin_stem" => "pumpkin_stem",
        _ => return None,
    })
}

fn mushroom(id: &str) -> bool {
    matches!(id, "brown_mushroom" | "red_mushroom")
}

/// A block that weathers: its shape and how far it is (`WeatheringCopper`).
fn copper(id: &str) -> Option<(&str, usize)> {
    let (rest, age) = ["exposed_", "weathered_", "oxidized_"]
        .iter()
        .enumerate()
        .find_map(|(i, p)| Some((id.strip_prefix(p)?, i + 1)))
        .unwrap_or((id, 0));
    let whole = if age == 0 { rest == "copper_block" } else { rest == "copper" };
    let shapes = [
        "cut_copper", "cut_copper_stairs", "cut_copper_slab", "chiseled_copper", "copper_grate", "copper_bulb", "copper_door",
        "copper_trapdoor", "copper_bars", "copper_chain", "copper_lantern", "copper_chest", "copper_golem_statue", "lightning_rod",
    ];
    (whole || shapes.contains(&rest)).then_some((rest, age))
}

#[derive(Clone, Copy)]
struct Pick {
    kind: Kind,
    pos: [i32; 3],
    crosshair: bool,
}

/// Which blocks a viewer wants.
#[derive(Clone, Copy, PartialEq)]
enum Strategy {
    Pointed,
    Beam,
    Range,
}

#[derive(Clone, Default)]
struct Request {
    dimension: String,
    viewers: Vec<(Kind, Strategy)>,
    reach: f64,
    eye: [f64; 3],
    view: [f64; 3],
    cone: f64,
    crosshair: Option<[i32; 3]>,
    dust_alpha: f64,
    explosion_alpha: f64,
    victim: Option<Victim>,
    widths: [i32; 2],
    scales: [f64; 8],
}

/// How a row is cut to the option's width.
#[derive(Clone)]
enum Row {
    Plain(String),
    /// Cut with `...` after it.
    Trimmed(String, i32),
    /// A command, cut, with its arguments coloured.
    Command(String, i32),
    /// A structure's name, cut and then coloured.
    StructureName(String, i32),
    /// The words for these are the client's to look up, when drawn.
    Effect(String, u32),
    Mode(String),
    Component(Tag, i32),
}

pub struct Label {
    centre: [f64; 3],
    rows: Vec<Row>,
    scale: f64,
    color: u32,
    background: u32,
    shadow: bool,
}

impl Label {
    /// Lines of text in the middle of a block, without a background.
    pub fn plain(pos: [i32; 3], rows: Vec<String>, scale: f64, color: u32, shadow: bool) -> Self {
        let centre = pos.map(|v| f64::from(v) + 0.5);
        Label { centre, rows: rows.into_iter().map(Row::Plain).collect(), scale, color, background: 0, shadow }
    }
}

static PISTONS: Mutex<Vec<Label>> = Mutex::new(Vec::new());

/// The pistorder texts within `range` of the player, the farthest first.
pub fn show_pistons(mut labels: Vec<Label>, player: [f64; 3], range: f64) {
    let far = |l: &Label| (0..3).map(|i| (l.centre[i] - player[i]).powi(2)).sum::<f64>();
    labels.retain(|l| far(l) <= range * range);
    labels.sort_by(|a, b| far(b).total_cmp(&far(a)));
    *lock(&PISTONS) = labels;
}

static REQUEST: Mutex<Option<Request>> = Mutex::new(None);
static FOUND: Mutex<Vec<Label>> = Mutex::new(Vec::new());
/// Ticks left during which the server side is taken to be there to answer.
static SERVED: AtomicU32 = AtomicU32::new(0);

fn lock<T>(m: &'static Mutex<T>) -> std::sync::MutexGuard<'static, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn forward(yaw: f32, pitch: f32) -> [f64; 3] {
    let (yaw, pitch) = (f64::from(yaw).to_radians(), f64::from(pitch).to_radians());
    [-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos()]
}

fn block_id(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<String> {
    Some(level.block_state(host, pos)?.block().id(host))
}

/// What the viewers that are on look for.
fn request(host: &dyn ClientHost, c: &ConfigFile, rendering_key: bool) -> Option<Request> {
    if !flag(c, "infoView") {
        return None;
    }
    let reach = number(c, "infoViewTargetDistance");
    // `InfoViewCameraUtils.getCameraEntity`: the player, or the free camera if the option says so.
    let camera = host.camera().filter(|_| flag(c, "infoViewFollowFreecam") && host.camera_type() == CameraType::FirstPerson);
    let (eye, view, crosshair) = match camera {
        Some(camera) => {
            let hit = host.raycast(reach as f32).map(|hit| [hit.block_x, hit.block_y, hit.block_z]);
            (camera.position, forward(camera.yaw, camera.pitch), hit)
        }
        None => {
            let player = host.local_player()?.entity();
            let [yaw, pitch] = player.rotation(host)?;
            let (eye, view) = (player.eye_position(host)?, forward(yaw, pitch));
            let end = std::array::from_fn(|i| eye[i] + view[i] * reach);
            let level = host.client_session().client_level()?;
            let hit = level.clip(host, eye, end, ClipBlock::Outline, ClipFluid::None).filter(|hit| !hit.miss);
            (eye, view, hit.map(|hit| hit.block))
        }
    };
    let mut request = Request {
        dimension: host.dimension().to_string(),
        viewers: Vec::new(),
        reach,
        eye,
        view,
        cone: (number(c, "infoViewBeamAngle") / 2.0).to_radians().cos(),
        crosshair,
        dust_alpha: number(c, "infoViewRedstoneDustUpdateOrderTextAlpha"),
        explosion_alpha: number(c, "infoViewRespawnBlockExplosionTextAlpha"),
        victim: flag(c, "infoViewRespawnBlockExplosion").then(|| Victim::of(host)).flatten(),
        widths: [integer(c, "infoViewCommandBlockMaxWidth"), integer(c, "infoViewStructureBlockMaxWidth")],
        scales: [1.0; 8],
    };
    for (kind, name) in KINDS {
        if !matches!(kind, Kind::Beacon | Kind::Respawn) {
            request.scales[kind as usize] = number(c, &format!("{name}TextScale"));
        }
        if !flag(c, name) || value(c, &format!("{name}RenderStrategy")) == "hotkey_held" && !rendering_key {
            continue;
        }
        let strategy = match value(c, &format!("{name}TargetStrategy")).as_str() {
            _ if kind == Kind::Dust => Strategy::Pointed,
            "beam" => Strategy::Beam,
            "range" => Strategy::Range,
            _ => Strategy::Pointed,
        };
        request.viewers.push((kind, strategy));
    }
    (!request.viewers.is_empty()).then_some(request)
}

/// `CommonScannerInfoViewer.scanForRender`.
fn scan(host: &dyn Host, level: LevelRef, request: &Request) -> Vec<Pick> {
    let Request { reach, eye, view, cone, crosshair, .. } = *request;
    let lo = eye.map(|v| (v - reach).floor() as i32);
    let hi = eye.map(|v| (v + reach).ceil() as i32);
    let inside = |pos: [i32; 3], beam: bool| {
        let to: [f64; 3] = std::array::from_fn(|i| f64::from(pos[i]) + 0.5 - eye[i]);
        let distance = to.iter().map(|v| v * v).sum::<f64>().sqrt();
        let along: f64 = to.iter().zip(view).map(|(a, b)| a * b).sum();
        distance <= reach && if beam { along >= distance * cone } else { along > 0.0 }
    };
    let mut block_entities = None;
    let mut picks: Vec<Pick> = Vec::new();
    for &(kind, strategy) in &request.viewers {
        let mut found: Vec<[i32; 3]> = Vec::new();
        if strategy == Strategy::Pointed {
            found.extend(crosshair);
        } else {
            let beam = strategy == Strategy::Beam;
            if kind.has_block_entity() {
                let all = block_entities
                    .get_or_insert_with(|| level.block_entities(host, lo, hi).into_iter().flatten().map(|b| b.pos).collect::<Vec<_>>());
                found.extend(all.iter().copied().filter(|&p| inside(p, beam)));
            } else {
                for x in lo[0]..=hi[0] {
                    for y in lo[1]..=hi[1] {
                        for z in lo[2]..=hi[2] {
                            if inside([x, y, z], beam) {
                                found.push([x, y, z]);
                            }
                        }
                    }
                }
            }
            // Range takes the crosshair's block only as far as it is in the range itself.
            if beam && let Some(pos) = crosshair && !found.contains(&pos) {
                found.push(pos);
            }
        }
        for pos in found {
            if block_id(host, level, pos).is_some_and(|id| kind.matches(&id)) {
                picks.push(Pick { kind, pos, crosshair: crosshair == Some(pos) });
            }
        }
    }
    // Far to near, so that the nearer text is drawn over the farther.
    let far = |p: &Pick| (0..3).map(|i| (f64::from(p.pos[i]) + 0.5 - eye[i]).powi(2)).sum::<f64>();
    picks.sort_by(|a, b| far(b).total_cmp(&far(a)));
    picks
}

/// The viewers' text for the picked blocks.
fn build(host: &dyn Host, level: LevelRef, request: &Request) -> Vec<Label> {
    let mut labels = Vec::new();
    let mut exploding = Vec::new();
    for pick in &scan(host, level, request) {
        let centre: [f64; 3] = std::array::from_fn(|i| f64::from(pick.pos[i]) + 0.5);
        let Some(id) = block_id(host, level, pick.pos).filter(|id| pick.kind.matches(id)) else { continue };
        let scale = request.scales[pick.kind as usize];
        let mut label = Label { centre, rows: Vec::new(), scale, color: WHITE, background: BACKGROUND, shadow: true };
        // `RenderVisitorWorldViewMixin`; what a server said is only there while serverDataSyncer may ask one.
        if matches!(pick.kind, Kind::Beacon | Kind::CommandBlock | Kind::Comparator | Kind::Hopper | Kind::Structure) {
            crate::syncer::sync_block(pick.pos);
        }
        let synced = crate::syncer::block(pick.pos);
        let data = || -> Vec<(String, Tag)> {
            if let Some(d) = &synced {
                return d.iter().map(|(k, v)| (k.to_string_lossy(), v.clone())).collect();
            }
            host.block_entity(level, pick.pos)
                .and_then(|be| be.data(host))
                .map_or_else(Vec::new, |d| d.iter().map(|(k, v)| (k.to_string_lossy(), v.clone())).collect())
        };
        match pick.kind {
            Kind::Beacon => beacon(host, level, pick.pos, &data(), &mut label),
            Kind::Comparator => {
                // `ComparatorBlockEntity.getOutputSignal` is what the comparator gives out in front.
                let facing = match property(host, level, pick.pos, "facing").as_deref() {
                    Some("north") => Direction::North,
                    Some("south") => Direction::South,
                    Some("west") => Direction::West,
                    _ => Direction::East,
                };
                let told = synced.as_ref().map(|_| get(&data(), "OutputSignal").and_then(int).unwrap_or(0));
                let signal = told.map_or_else(|| level.signal(host, pick.pos, facing).unwrap_or(0).to_string(), |s| s.to_string());
                label.rows.push(Row::Plain(signal));
            }
            Kind::Hopper => {
                let Some(cooldown) = get(&data(), "TransferCooldown").and_then(int).filter(|v| *v >= 0) else { continue };
                label.rows.push(Row::Plain(cooldown.to_string()));
                label.color = 0x00CC_CCCC | if cooldown > 0 { 0xFF00_0000 } else { 0x3300_0000 };
                label.background = 0;
            }
            Kind::CommandBlock => {
                let data = data();
                let Some(command) = get(&data, "Command").and_then(string) else { continue };
                label.rows.push(Row::Command(command, request.widths[0]));
                if let Some(output) = get(&data, "LastOutput") {
                    label.rows.push(Row::Component(output.clone(), request.widths[0]));
                }
            }
            Kind::Structure => {
                let data = data();
                let Some(mode) = get(&data, "mode").and_then(string) else { continue };
                label.rows.push(Row::Mode(mode.to_lowercase()));
                if let Some(name) = get(&data, "name").and_then(string).filter(|n| !n.is_empty()) {
                    label.rows.push(Row::StructureName(name, request.widths[1]));
                }
            }
            Kind::Growth => growth(host, level, pick, &id, &mut label),
            Kind::Respawn => {
                let Some(victim) = &request.victim else { continue };
                let Some(key) = explosion(host, level, pick.pos, &id, victim, &mut label) else { continue };
                if exploding.contains(&key) || request.explosion_alpha <= 0.0 {
                    continue;
                }
                exploding.push(key);
                let alpha = |of: f64| (((of * request.explosion_alpha).round() as u32) & 0xFF) << 24;
                label.color = 0x00FF_FFFF | alpha(255.0);
                label.background = alpha(31.0);
            }
            Kind::Dust => {
                let alpha = (255.0 * request.dust_alpha).round() as u32;
                if alpha == 0 {
                    continue;
                }
                for (i, pos) in dust_order(pick.pos).into_iter().enumerate() {
                    labels.push(Label {
                        centre: std::array::from_fn(|k| f64::from(pos[k]) + 0.5),
                        rows: vec![Row::Plain((i + 1).to_string())],
                        scale,
                        color: 0x00FF_5555 | alpha << 24,
                        background: 0,
                        shadow: true,
                    });
                }
                continue;
            }
        }
        if !label.rows.is_empty() {
            labels.push(label);
        }
    }
    labels
}

fn get<'a>(data: &'a [(String, Tag)], key: &str) -> Option<&'a Tag> {
    data.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

fn int(tag: &Tag) -> Option<i32> {
    match tag {
        Tag::Byte(v) => Some(i32::from(*v)),
        Tag::Short(v) => Some(i32::from(*v)),
        Tag::Int(v) => Some(*v),
        _ => None,
    }
}

fn string(tag: &Tag) -> Option<String> {
    match tag {
        Tag::String(s) => Some(s.to_string_lossy()),
        _ => None,
    }
}

/// The formatting code of a named text colour.
fn code(color: &str) -> Option<char> {
    const NAMES: [&str; 16] = [
        "black", "dark_blue", "dark_green", "dark_aqua", "dark_red", "dark_purple", "gold", "gray", "dark_gray",
        "blue", "green", "aqua", "red", "light_purple", "yellow", "white",
    ];
    NAMES.iter().position(|n| *n == color).and_then(|i| "0123456789abcdef".chars().nth(i))
}

/// `Component.getColoredString`: a saved text component with its colours as formatting codes.
fn legacy(host: &dyn ClientHost, tag: &Tag, inherited: &str) -> String {
    match tag {
        Tag::String(s) => format!("{inherited}{}", s.to_string_lossy()),
        Tag::List(parts) => parts.iter().map(|p| legacy(host, p, inherited)).collect(),
        Tag::Compound(c) => {
            let data: Vec<(String, Tag)> = c.iter().map(|(k, v)| (k.to_string_lossy(), v.clone())).collect();
            let style = get(&data, "color")
                .and_then(string)
                .and_then(|name| code(&name))
                .map_or_else(|| inherited.to_string(), |c| format!("\u{a7}{c}"));
            let mut out = String::new();
            if let Some(text) = get(&data, "text").or_else(|| get(&data, "")) {
                out = legacy(host, text, &style);
            } else if let Some(key) = get(&data, "translate").and_then(string) {
                let template = host
                    .translate(&key)
                    .filter(|t| *t != key)
                    .or_else(|| get(&data, "fallback").and_then(string))
                    .unwrap_or(key);
                let arguments: Vec<String> = match get(&data, "with") {
                    Some(Tag::List(with)) => with.iter().map(|a| legacy(host, a, &style)).collect(),
                    _ => Vec::new(),
                };
                out = format!("{style}{}", fill(&template, &arguments, &style));
            }
            if let Some(extra) = get(&data, "extra") {
                out.push_str(&legacy(host, extra, &style));
            }
            out
        }
        Tag::Byte(v) => format!("{inherited}{v}"),
        Tag::Int(v) => format!("{inherited}{v}"),
        _ => String::new(),
    }
}

/// `%s` and `%1$s` of a translation.
fn fill(template: &str, arguments: &[String], style: &str) -> String {
    let mut out = String::new();
    let mut next = 0;
    let mut rest = template;
    while let Some(at) = rest.find('%') {
        out.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        if let Some(tail) = rest.strip_prefix('%') {
            out.push('%');
            rest = tail;
            continue;
        }
        let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let index = match rest[digits..].strip_prefix("$s") {
            Some(tail) if digits > 0 => {
                let index = rest[..digits].parse::<usize>().unwrap_or(1).saturating_sub(1);
                rest = tail;
                index
            }
            _ => match rest.strip_prefix('s') {
                Some(tail) => {
                    rest = tail;
                    next += 1;
                    next - 1
                }
                None => {
                    out.push('%');
                    continue;
                }
            },
        };
        if let Some(argument) = arguments.get(index) {
            out.push_str(argument);
            out.push_str(style);
        }
    }
    out.push_str(rest);
    out
}

/// The levels of the pyramid under a beacon.
fn pyramid(host: &dyn Host, level: LevelRef, [x, y, z]: [i32; 3]) -> i32 {
    let Some((min_y, _)) = level.height(host) else { return 0 };
    let base = |p: [i32; 3]| {
        block_id(host, level, p).is_some_and(|id| {
            ["iron_block", "gold_block", "diamond_block", "emerald_block", "netherite_block"]
                .iter()
                .any(|b| id.strip_prefix("minecraft:") == Some(b))
        })
    };
    let mut tiers = 0;
    for r in 1..=4 {
        if y - r < min_y || !(-r..=r).all(|dx| (-r..=r).all(|dz| base([x + dx, y - r, z + dz]))) {
            break;
        }
        tiers = r;
    }
    tiers
}

fn beacon(host: &dyn Host, level: LevelRef, pos: [i32; 3], data: &[(String, Tag)], label: &mut Label) {
    let Some(primary) = get(data, "primary_effect").and_then(string) else { return };
    let secondary = get(data, "secondary_effect").and_then(string);
    let tiers = pyramid(host, level, pos);
    let mut effects = vec![(primary.clone(), u32::from(tiers >= 4 && secondary.as_ref() == Some(&primary)))];
    if tiers >= 4 && secondary.as_ref().is_some_and(|s| *s != primary) {
        effects.extend(secondary.map(|s| (s, 0)));
    }
    label.background = 0;
    for (id, amplifier) in effects {
        let path = id.strip_prefix("minecraft:").unwrap_or(&id).to_string();
        label.rows.push(Row::Effect(path, amplifier));
    }
}

/// `RedstoneDustUpdateOrderRenderer.getDustUpdateOrderAt`: the order a Java `HashSet` of the wire
/// and its six neighbours is walked in.
fn dust_order([x, y, z]: [i32; 3]) -> Vec<[i32; 3]> {
    let mut all = vec![
        [x, y, z],
        [x, y - 1, z],
        [x, y + 1, z],
        [x, y, z - 1],
        [x, y, z + 1],
        [x - 1, y, z],
        [x + 1, y, z],
    ];
    all.sort_by_key(|p| {
        let hash = p[2].wrapping_mul(31).wrapping_add(p[1]).wrapping_mul(31).wrapping_add(p[0]) as u32;
        (hash ^ hash >> 16) & 15
    });
    all
}

/// A state property of the block at `pos`.
fn property(host: &dyn Host, level: LevelRef, pos: [i32; 3], name: &str) -> Option<String> {
    let full = host.block_state_string(level.block_state(host, pos)?)?;
    let (_, properties) = full.split_once('[')?;
    let properties = properties.trim_end_matches(']');
    properties.split(',').find_map(|p| p.strip_prefix(name)?.strip_prefix('=').map(str::to_string))
}

/// `CropBlock.getGrowthSpeed`.
fn growth_speed(host: &dyn Host, level: LevelRef, [x, y, z]: [i32; 3], crop: &str) -> f32 {
    let mut speed = 1.0;
    for dx in -1..=1 {
        for dz in -1..=1 {
            let below = [x + dx, y - 1, z + dz];
            let mut from = 0.0;
            if block_id(host, level, below).is_some_and(|id| id == "minecraft:farmland") {
                from = if property(host, level, below, "moisture").is_some_and(|m| m != "0") { 3.0 } else { 1.0 };
            }
            if dx != 0 || dz != 0 {
                from /= 4.0;
            }
            speed += from;
        }
    }
    let same = |dx: i32, dz: i32| {
        block_id(host, level, [x + dx, y, z + dz]).is_some_and(|id| id.strip_prefix("minecraft:") == Some(crop))
    };
    let row = same(-1, 0) || same(1, 0);
    let column = same(0, -1) || same(0, 1);
    if row && column || same(-1, -1) || same(1, -1) || same(1, 1) || same(-1, 1) {
        speed /= 2.0;
    }
    speed
}

/// `round(value, 6)` as Java prints a double.
fn round6(value: f64) -> String {
    let v = (value * 1e6).round() / 1e6;
    if v.fract() == 0.0 { format!("{v:.1}") } else { v.to_string() }
}

fn growth(host: &dyn Host, level: LevelRef, pick: &Pick, id: &str, label: &mut Label) {
    let name = id.strip_prefix("minecraft:").unwrap_or(id);
    let check = |ok: bool| if ok { "\u{221a}" } else { "x" };
    if let Some(crop) = crop(name) {
        let speed = growth_speed(host, level, pick.pos, crop);
        let heat = match speed / 10.0 {
            v if v >= 0.8 => 'a',
            v if v >= 0.5 => 'e',
            v if v >= 0.2 => '6',
            _ => 'c',
        };
        let base = format!("\u{a7}{heat}{}", round6(f64::from(speed)));
        let chance = format!("\u{a7}{heat}1/{}", (25.0 / speed) as i32 + 1);
        // `getBaseLightLevel(pos, 0)`.
        let light = [LightLayer::Block, LightLayer::Sky]
            .into_iter()
            .filter_map(|layer| level.brightness(host, layer, pick.pos))
            .max()
            .unwrap_or(0);
        let (live, grow) = (light >= 8, light >= 9);
        let ok = live && grow;
        let tint = if ok { 'a' } else if live { '6' } else { 'c' };
        let light = format!("\u{a7}{tint}{light} {}", check(ok));
        if pick.crosshair {
            for (key, value) in [("Base speed", base), ("Growth chance", chance), ("Light level", light)] {
                label.rows.push(Row::Plain(format!("{key}\u{a7}7: \u{a7}r{value}")));
            }
        } else {
            let mut line = vec![base, chance];
            if !ok {
                line.push(light);
            }
            label.rows.push(Row::Plain(line.join(" ")));
        }
    } else if let Some((shape, age)) = copper(name) {
        copper_growth(host, level, pick, shape, age, label);
    } else if mushroom(name) {
        let [x, y, z] = pick.pos;
        let mut count = 0;
        for dx in -4..=4 {
            for dy in -1..=1 {
                for dz in -4..=4 {
                    count += i32::from(block_id(host, level, [x + dx, y + dy, z + dz]).is_some_and(|other| other == id));
                }
            }
        }
        let can = count < 5;
        let tint = if can { 'a' } else { 'c' };
        if pick.crosshair {
            label.rows.push(Row::Plain(format!("Count\u{a7}7: \u{a7}6{count}")));
            label.rows.push(Row::Plain(format!("Can grow\u{a7}7: \u{a7}{tint}{}", check(can))));
        } else {
            label.rows.push(Row::Plain(format!("\u{a7}{tint}{}", check(can))));
        }
    }
}

/// `DamageCalculator`'s player.
#[derive(Clone, Default)]
struct Victim {
    feet: [f64; 3],
    bounds: [[f64; 3]; 2],
    health: f32,
    max_health: f32,
    absorption: f32,
    armor: f32,
    toughness: f32,
    resistance: i32,
    protection: u32,
}

impl Victim {
    fn of(host: &dyn ClientHost) -> Option<Self> {
        let player = host.local_player()?;
        let living = host.living(player.entity())?;
        // Read enchantments stored on the equipped stack. NCLR ABI 1 does not expose
        // a per-slot level query that applies listeners to the worn item.
        let level = |slot, id: &str| {
            living.equipment(host, slot)
                .and_then(|stack| stack.enchantments().into_iter().find(|(key, _)| key == id).map(|(_, level)| level))
                .unwrap_or(0)
        };
        let armor = [EquipmentSlot::Head, EquipmentSlot::Chest, EquipmentSlot::Legs, EquipmentSlot::Feet];
        Some(Victim {
            feet: player.entity().position(host)?,
            bounds: player.entity().bounding_box(host)?,
            health: living.health(host)?,
            max_health: living.max_health(host)?,
            absorption: living.absorption(host).unwrap_or(0.0),
            armor: living.attribute_value(host, "minecraft:armor").unwrap_or(0.0).floor() as f32,
            toughness: living.attribute_value(host, "minecraft:armor_toughness").unwrap_or(0.0) as f32,
            resistance: host
                .effect_key("minecraft:resistance")
                .and_then(|key| living.effect(host, key))
                .map_or(0, |e| e.amplifier + 1),
            protection: armor
                .into_iter()
                .map(|slot| level(slot, "minecraft:protection") + 2 * level(slot, "minecraft:blast_protection"))
                .sum(),
        })
    }
}

/// `Explosion.getSeenPercent` with the blocks at `gone` taken away.
fn exposure(host: &dyn Host, level: LevelRef, centre: [f64; 3], bounds: [[f64; 3]; 2], gone: &[[i32; 3]]) -> f32 {
    let [lo, hi] = bounds;
    let step: [f64; 3] = std::array::from_fn(|i| 1.0 / ((hi[i] - lo[i]) * 2.0 + 1.0));
    let offset = |i: usize| (1.0 - (1.0 / step[i]).floor() * step[i]) / 2.0;
    if step.iter().any(|s| *s < 0.0) {
        return 0.0;
    }
    let (mut seen, mut all) = (0, 0);
    let mut at = [0.0; 3];
    while at[0] <= 1.0 {
        at[1] = 0.0;
        while at[1] <= 1.0 {
            at[2] = 0.0;
            while at[2] <= 1.0 {
                let from: [f64; 3] = std::array::from_fn(|i| {
                    lo[i] + (hi[i] - lo[i]) * at[i] + if i == 1 { 0.0 } else { offset(i) }
                });
                seen += i32::from(clear(host, level, from, centre, gone));
                all += 1;
                at[2] += step[2];
            }
            at[1] += step[1];
        }
        at[0] += step[0];
    }
    seen as f32 / all as f32
}

/// Whether no collision shape but those of `gone` is on the way.
fn clear(host: &dyn Host, level: LevelRef, mut from: [f64; 3], to: [f64; 3], gone: &[[i32; 3]]) -> bool {
    // Each turn leaves one of the removed cells behind.
    for _ in 0..=gone.len() {
        let Some(hit) = level.clip(host, from, to, ClipBlock::Collider, ClipFluid::None) else { return false };
        if hit.miss {
            return true;
        }
        if !gone.contains(&hit.block) {
            return false;
        }
        // On to where the ray leaves the cell.
        let way: [f64; 3] = std::array::from_fn(|i| to[i] - from[i]);
        let out = (0..3)
            .filter(|&i| way[i] != 0.0)
            .map(|i| (f64::from(hit.block[i]) + if way[i] > 0.0 { 1.0 } else { 0.0 } - from[i]) / way[i])
            .fold(f64::INFINITY, f64::min)
            + 1e-7;
        if out >= 1.0 {
            return true;
        }
        from = std::array::from_fn(|i| from[i] + way[i] * out);
    }
    false
}

/// `RespawnBlockExplosionViewer.render`: the block the text belongs to, if using it blows up.
fn explosion(host: &dyn Host, level: LevelRef, pos: [i32; 3], id: &str, victim: &Victim, label: &mut Label) -> Option<[i32; 3]> {
    let rules = level.dimension_type(host)?;
    let centre_of = |p: [i32; 3]| p.map(|v| f64::from(v) + 0.5);
    let (head, gone) = if id == "minecraft:respawn_anchor" {
        if rules.respawn_anchor_works {
            return None;
        }
        (pos, vec![pos])
    } else {
        if !rules.bed_destroy_on_use {
            return None;
        }
        let is_head = property(host, level, pos, "part")? == "head";
        let (dx, dz) = match property(host, level, pos, "facing")?.as_str() {
            "north" => (0, -1),
            "south" => (0, 1),
            "west" => (-1, 0),
            _ => (1, 0),
        };
        let side = if is_head { -1 } else { 1 };
        let other = [pos[0] + dx * side, pos[1], pos[2] + dz * side];
        let whole = block_id(host, level, other).is_some_and(|o| o == id);
        if !is_head && !whole {
            return None;
        }
        let head = if is_head { pos } else { other };
        label.centre = centre_of(head);
        label.centre[0] -= f64::from(dx) * 0.5;
        label.centre[2] -= f64::from(dz) * 0.5;
        (head, if whole { vec![pos, other] } else { vec![pos] })
    };
    let centre = centre_of(head);
    let distance = (0..3).map(|i| (victim.feet[i] - centre[i]).powi(2)).sum::<f64>().sqrt() / 10.0;
    let mut amount = 0.0;
    if distance <= 1.0 {
        let factor = (1.0 - distance) * f64::from(exposure(host, level, centre, victim.bounds, &gone));
        amount = ((factor * factor + factor) / 2.0 * 7.0 * 10.0 + 1.0) as i32 as f32;
    }
    let difficulty = level.difficulty(host).unwrap_or("normal");
    let scaled = |v: f32| match difficulty {
        "peaceful" => 0.0,
        "easy" => (v / 2.0 + 1.0).min(v),
        "hard" => v * 1.5,
        _ => v,
    };
    let base = scaled(amount);
    let hardness = 2.0 + victim.toughness / 4.0;
    let armor = (victim.armor - base / hardness).clamp(victim.armor * 0.2, 20.0_f32.max(victim.armor * 0.2));
    let mut applied = base * (1.0 - armor / 25.0);
    applied = (applied * (1.0 - victim.resistance as f32 / 5.0)).max(0.0);
    applied *= 1.0 - (victim.protection as f32).clamp(0.0, 20.0) / 25.0;
    let left = (victim.health - (applied - victim.absorption).max(0.0)).max(0.0);
    let tint = if left <= 0.0 {
        Some('c')
    } else if left <= victim.max_health * 0.2 {
        Some('6')
    } else {
        None
    };
    let whole = match tint {
        None if base <= 1e-6 => "\u{a7}8",
        None if base <= scaled(1.0) => "\u{a7}7",
        _ => "",
    };
    let value = |v: f32| tint.map_or_else(|| format!("{v:.2}"), |t| format!("\u{a7}{t}{v:.2}\u{a7}r"));
    label.rows.push(Row::Plain(format!("{whole}Damage: {}", value(applied))));
    label.rows.push(Row::Plain(format!("{whole}-> {}HP", value(left))));
    Some(head)
}

/// `CopperGrowthSpeedRendererHandler`.
fn copper_growth(host: &dyn Host, level: LevelRef, pick: &Pick, name: &str, age: usize, label: &mut Label) {
    if name == "copper_door" && property(host, level, pick.pos, "half").as_deref() != Some("lower") {
        return;
    }
    let [x, y, z] = pick.pos;
    let (mut lower, mut same, mut higher) = (0, 0, 0);
    for dx in -4_i32..=4 {
        for dy in -4_i32..=4 {
            for dz in -4_i32..=4 {
                let far = dx.abs() + dy.abs() + dz.abs();
                if far == 0 || far > 4 {
                    continue;
                }
                let Some(id) = block_id(host, level, [x + dx, y + dy, z + dz]) else { continue };
                match copper(id.strip_prefix("minecraft:").unwrap_or(&id)).map(|(_, other)| other.cmp(&age)) {
                    Some(std::cmp::Ordering::Less) => lower += 1,
                    Some(std::cmp::Ordering::Equal) => same += 1,
                    Some(std::cmp::Ordering::Greater) => higher += 1,
                    None => {}
                }
            }
        }
    }
    let mut chance = 0.0_f32;
    if lower == 0 {
        let part = (higher + 1) as f32 / (higher + same + 1) as f32;
        chance = part * part * if age == 0 { 0.75 } else { 1.0 };
    }
    let percent = (f64::from(chance * 0.056_888_89 * 100.0) * 1e3).round() / 1e3;
    let percent = if percent.fract() == 0.0 { format!("{percent:.1}") } else { percent.to_string() };
    let rows = [
        ("Chance", format!("\u{a7}e{percent}%")),
        ("Lower level", format!("\u{a7}5{}{lower}", if lower > 0 { "\u{a7}n" } else { "" })),
        ("Same level", format!("\u{a7}9{same}")),
        ("Higher level", format!("\u{a7}3{higher}")),
    ];
    if pick.crosshair {
        for (key, value) in rows {
            label.rows.push(Row::Plain(format!("{key}\u{a7}7: \u{a7}r{value}")));
        }
    } else {
        let [first, rest @ ..] = rows.map(|(_, value)| value);
        label.rows.push(Row::Plain(first));
        label.rows.push(Row::Plain(rest.join("\u{a7}r ")));
    }
}

/// Once a client tick: what to look at, and the text itself when no server side answers.
pub fn tick(host: &dyn ClientHost, c: &ConfigFile, rendering_key: bool) {
    let Some(request) = request(host, c, rendering_key) else {
        lock(&FOUND).clear();
        *lock(&REQUEST) = None;
        return;
    };
    let served = SERVED.load(Ordering::Relaxed);
    if served == 0 {
        if let Some(level) = host.client_session().client_level() {
            let labels = build(host, level, &request);
            *lock(&FOUND) = labels;
        }
    } else {
        SERVED.store(served - 1, Ordering::Relaxed);
    }
    *lock(&REQUEST) = Some(request);
}

/// In single player the text comes from the server's level, which has all the block data.
pub fn server_tick(host: &mut dyn ServerHost) {
    SERVED.store(5, Ordering::Relaxed);
    let Some(request) = lock(&REQUEST).clone() else { return };
    if let Some(level) = host.level(&request.dimension) {
        let labels = build(host, level, &request);
        *lock(&FOUND) = labels;
    }
}

/// `Font.plainSubstrByWidth`.
fn trim(text: &str, width: i32, text_width: &dyn Fn(&str) -> f32) -> (String, bool) {
    let mut out = String::new();
    for c in text.chars() {
        out.push(c);
        if text_width(&out).round() as i32 > width {
            out.pop();
            return (out, true);
        }
    }
    (out, false)
}

fn line(host: &dyn ClientHost, row: &Row, text_width: &dyn Fn(&str) -> f32) -> String {
    let dots = |cut: bool| if cut { "\u{a7}8..." } else { "" };
    match row {
        Row::Plain(text) => text.clone(),
        Row::Effect(path, amplifier) => {
            let name = host.translate(&format!("effect.minecraft.{path}")).unwrap_or_default();
            let level = host.translate(&format!("enchantment.level.{}", amplifier + 1)).unwrap_or_default();
            format!("{name} {level}")
        }
        Row::Mode(mode) => {
            let words = host.translate(&format!("structure_block.mode.{mode}"));
            format!("[{}]", words.unwrap_or_else(|| mode.clone()))
        }
        Row::Component(tag, width) => line(host, &Row::Trimmed(legacy(host, tag, ""), *width), text_width),
        Row::Trimmed(text, width) => {
            let (text, cut) = trim(text, *width, text_width);
            format!("{text}{}", dots(cut))
        }
        Row::Command(command, width) => {
            let (text, cut) = trim(command, *width, text_width);
            format!("{}{}", crate::flags::highlighted(command, &text).unwrap_or(text), dots(cut))
        }
        Row::StructureName(name, width) => {
            let (name, cut) = trim(name, *width, text_width);
            let coloured = match name.split_once(':') {
                Some((space, path)) => {
                    let tint = if space == "minecraft" { '7' } else { 'e' };
                    format!("\u{a7}{tint}{space}\u{a7}7:\u{a7}b{path}")
                }
                None => format!("\u{a7}b{name}"),
            };
            format!("{coloured}{}", dots(cut))
        }
    }
}

/// Draws the text where the block's centre is on screen, at the size it would have in the world.
pub fn draw(host: &dyn ClientHost, size: [f32; 2], text_width: &dyn Fn(&str) -> f32, ops: &mut Vec<GuiDraw>) {
    let Some(camera) = host.camera() else { return };
    let view = forward(camera.yaw, camera.pitch);
    let [width, height] = size.map(f64::from);
    let tan = (f64::from(camera.fov_degrees).to_radians() / 2.0).tan();
    for label in lock(&PISTONS).iter().chain(lock(&FOUND).iter()) {
        let centre = label.centre;
        let depth: f64 = (0..3).map(|i| (centre[i] - camera.position[i]) * view[i]).sum();
        let Some([x, y, _]) = host.project(centre).filter(|_| depth > 0.05) else { continue };
        let scale = (FONT_SCALE * label.scale * height / 2.0 / (depth * tan)) as f32;
        let rows: Vec<(Option<&str>, String, i32)> = label
            .rows
            .iter()
            // A command block that has said nothing has no second line.
            .filter(|row| !matches!(row, Row::Component(tag, _) if legacy(host, tag, "").is_empty()))
            .map(|row| {
                let icon = match row {
                    Row::Effect(path, _) => Some(path.as_str()),
                    _ => None,
                };
                let text = line(host, row, text_width);
                let wide = text_width(&text).round() as i32;
                (icon, text, wide)
            })
            .collect();
        // The effects share a left edge beside their icons; other lines are centred each.
        let widest = rows.iter().map(|(_, _, w)| ICON + MARGIN + w).max().unwrap_or(0);
        let left = -widest / 2;
        ops.push(GuiDraw::Push(vec![
            PoseOp::Translate(((f64::from(x) + 1.0) / 2.0 * width) as f32, ((1.0 - f64::from(y)) / 2.0 * height) as f32),
            PoseOp::Scale(scale, scale),
        ]));
        let middle = (rows.len() as f64 - 1.0) / 2.0;
        for (i, (icon, text, wide)) in rows.into_iter().enumerate() {
            let k = i as f64 - middle;
            let top = (f64::from(LINE) * k - 4.0).round() as i32;
            let at = if icon.is_some() { left + ICON + MARGIN } else { -wide / 2 };
            if label.background != 0 {
                ops.push(GuiDraw::Fill { x0: at - 1, y0: top - 1, x1: at + wide + 1, y1: top + 9, color: label.background });
            }
            if let Some(path) = icon {
                ops.push(GuiDraw::Sprite {
                    sprite: format!("mob_effect/{path}").into(),
                    x: left,
                    y: (f64::from(ICON) * (k - 0.5)).round() as i32,
                    w: ICON,
                    h: ICON,
                    region: None,
                    color: WHITE,
                    blend: Blend::Textured,
                });
            }
            ops.push(GuiDraw::Text { text: Text::literal(text), x: at, y: top, color: label.color, shadow: label.shadow });
        }
        ops.push(GuiDraw::Pop);
    }
}
