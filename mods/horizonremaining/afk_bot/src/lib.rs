//! AFK Bot native Rust port for Horizon 26.4.1.
//!
//! Ported from Fabric mod `afk-bot` 1.3.0 (MIT), classes
//! `com/afkbot/AfkBotMod` and `com/afkbot/BotManager`, and extended with:
//! - Horizon farm presence for chunk simulation, natural mob spawning,
//!   despawn protection, and spawner activation.
//! - A frozen, invulnerable `minecraft:mannequin` statue at each bot's
//!   position (toggleable via `showStatue` / Options > Mods) so you can
//!   visually see where your bots stand.
//! - Rebindable shortcuts for the host of a local world, in Options > Controls > AFK Bot Mod:
//!   - Add AFK Bot here (default `J`) -> `/bot quickadd`
//!   - Remove nearest AFK Bot (default `K`) -> `/bot quickremove`
//!   - Show AFK Bots (default `U`) -> `/bot list`
//!
//! Features:
//! - `/bot spawn <name>` — spawn a farm-ready fake player at your position.
//! - `/bot spawn <name> <x> <y> <z>` — spawn at exact (or `~`) coordinates.
//! - `/bot quickadd` — spawn an auto-named bot (`AFK1`, `AFK2`, ...) here.
//! - `/bot quickremove` — remove the nearest bot you own (or nearest if op).
//! - `/bot remove <name>` — remove a bot, its statue, and its chunks.
//! - `/bot list` — list active bots, coordinates, and anchored chunk counts.
//! - `/bot removeall` (operator) — remove every bot, statue, and chunk ticket.
//! - `/bot config` (operator) — show/set `maxPerPlayer` (2), `maxTotal` (10),
//!   `loadRadius` (5 chunks, range 1-8), `autoCleanup` (on), `showStatue` (on).

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use mod_api::command::{CommandArgumentValue, CommandSource};
use mod_api::permission::{NodeDefault, PermissionNode, PermissionNodes, PermissionValueType};
use mod_api::text::TextStyle;
use mod_api::{
    ClientHost, ClientTickPostEvent, Command, Flow, Hooks, KeyConflictContext,
    KeyRegistration, LevelRef, LivingRef, NodeCommand, PermissionLevel, PlayerRef,
    RegisterNodeCommandsEvent, Registrar, RegistrationContext, RunModCommandEvent, ServerHost,
    ServerStartedEvent, ServerStoppingEvent, ServerTickEvent, SettingChangedEvent, SettingSpec,
    Text, TicketController,
};

const MOD_ID: &str = "afk_bot";

const PERM_BASE: &str = "afk_bot.command";
const PERM_REMOVEALL: &str = "afk_bot.command.removeall";
const PERM_CONFIG: &str = "afk_bot.command.config";

const SETTING_MAX_PER_PLAYER: &str = "max_bots_per_player";
const SETTING_MAX_TOTAL: &str = "max_bots_total";
const SETTING_LOAD_RADIUS: &str = "load_radius";
const SETTING_AUTO_CLEANUP: &str = "auto_cleanup";
const SETTING_SHOW_STATUE: &str = "show_statue";

const KEY_CATEGORY: &str = "key.categories.afk_bot";
const KEY_ADD: &str = "add";
const KEY_REMOVE: &str = "remove";
const KEY_LIST: &str = "list";

/// 5 minutes at 20 tps — the original's `AUTO_REMOVE_TICKS`.
const AUTO_REMOVE_TICKS: i64 = 6000;

const DEFAULT_MAX_PER_PLAYER: i64 = 2;
const DEFAULT_MAX_TOTAL: i64 = 10;
const DEFAULT_LOAD_RADIUS: i32 = 5;
const MIN_LOAD_RADIUS: i32 = 1;
const MAX_LOAD_RADIUS: i32 = 8;

/// XOR mask deriving a bot's visible mannequin statue UUID from the bot UUID.
const STATUE_UUID_MASK: u128 = 0x4146_4B5F_5354_4154_5545_5F4D_4152_4B31;
const STATUE_TAG: &str = "afk_bot_statue";

fn ticket_controller_slot() -> &'static OnceLock<TicketController> {
    static CONTROLLER: OnceLock<TicketController> = OnceLock::new();
    &CONTROLLER
}

fn ticket_controller() -> Option<TicketController> {
    ticket_controller_slot().get().copied()
}

struct BotInfo {
    /// Live handle of the spawned fake, used for `remove_fake`.
    player: PlayerRef,
    name: String,
    uuid: u128,
    level: LevelRef,
    dim_id: String,
    pos: [f64; 3],
    rot: [f32; 2],
    /// Exact chunks currently held with transient natural-spawning tickets.
    forced_chunks: Vec<[i32; 2]>,
    owner_uuid: u128,
    owner_name: String,
}

/// A `/bot spawn` deferred to the next `server_tick`.
struct PendingSpawn {
    name: String,
    uuid: u128,
    level: LevelRef,
    dim_id: String,
    pos: [f64; 3],
    rot: [f32; 2],
    owner_uuid: u128,
    owner_name: String,
    notify: PlayerRef,
}

/// A bot whose fake player, mannequin statue, and forced chunks should be cleaned up on `server_tick`.
struct PendingRemove {
    player: PlayerRef,
    uuid: u128,
    level: LevelRef,
    dim_id: String,
    forced_chunks: Vec<[i32; 2]>,
}

struct RuntimeState {
    /// Keyed by lowercase bot name, like the original's `activeBots`.
    bots: HashMap<String, BotInfo>,
    pending_spawns: Vec<PendingSpawn>,
    pending_removes: Vec<PendingRemove>,
    max_bots_per_player: i64,
    max_bots_total: i64,
    load_radius: i32,
    auto_cleanup_enabled: bool,
    show_statue: bool,
    radius_dirty: bool,
    statue_dirty: bool,
    empty_server_ticks: i64,
    /// Previous-frame key states for edge detection in `client_tick_post`.
    key_add_down: bool,
    key_remove_down: bool,
    key_list_down: bool,
}

impl Default for RuntimeState {
    fn default() -> Self {
        Self {
            bots: HashMap::new(),
            pending_spawns: Vec::new(),
            pending_removes: Vec::new(),
            max_bots_per_player: DEFAULT_MAX_PER_PLAYER,
            max_bots_total: DEFAULT_MAX_TOTAL,
            load_radius: DEFAULT_LOAD_RADIUS,
            auto_cleanup_enabled: true,
            show_statue: true,
            radius_dirty: false,
            statue_dirty: false,
            empty_server_ticks: 0,
            key_add_down: false,
            key_remove_down: false,
            key_list_down: false,
        }
    }
}

fn state() -> &'static Mutex<RuntimeState> {
    static STATE: OnceLock<Mutex<RuntimeState>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(RuntimeState::default()))
}

fn circle_chunks(pos: [f64; 3], radius: i32) -> Vec<[i32; 2]> {
    let r = radius.clamp(MIN_LOAD_RADIUS, MAX_LOAD_RADIUS);
    let r2 = r * r;
    let bcx = (pos[0].floor() as i32) >> 4;
    let bcz = (pos[2].floor() as i32) >> 4;
    let mut out = Vec::new();
    for dx in -r..=r {
        for dz in -r..=r {
            if dx * dx + dz * dz <= r2 {
                out.push([bcx + dx, bcz + dz]);
            }
        }
    }
    out
}

fn force_chunks(
    host: &mut dyn ServerHost,
    level: LevelRef,
    op: u128,
    pos: [f64; 3],
    radius: i32,
) -> Vec<[i32; 2]> {
    let Some(controller) = ticket_controller() else {
        return Vec::new();
    };
    let coords = circle_chunks(pos, radius);
    let mut held = Vec::with_capacity(coords.len());
    for chunk_pos in coords {
        if let Some(chunk) = level.chunk_ref(host, chunk_pos) {
            if chunk.set_transient_forced(host, controller, op, true, true) {
                held.push(chunk_pos);
            }
        }
    }
    held
}

fn release_chunks(host: &mut dyn ServerHost, level: LevelRef, op: u128, chunks: &[[i32; 2]]) {
    let Some(controller) = ticket_controller() else {
        return;
    };
    for &chunk_pos in chunks {
        if let Some(chunk) = level.chunk_ref(host, chunk_pos) {
            let _ = chunk.set_transient_forced(host, controller, op, false, true);
        }
    }
}

// --- Visible mannequin statue helpers ----------------------------------

fn statue_uuid(bot_uuid: u128) -> u128 {
    bot_uuid ^ STATUE_UUID_MASK
}

fn uuid_nbt_ints(uuid: u128) -> String {
    let b = uuid.to_be_bytes();
    let i0 = i32::from_be_bytes([b[0], b[1], b[2], b[3]]);
    let i1 = i32::from_be_bytes([b[4], b[5], b[6], b[7]]);
    let i2 = i32::from_be_bytes([b[8], b[9], b[10], b[11]]);
    let i3 = i32::from_be_bytes([b[12], b[13], b[14], b[15]]);
    format!("[I;{i0},{i1},{i2},{i3}]")
}

fn uuid_hyphenated(uuid: u128) -> String {
    let b = uuid.to_be_bytes();
    let hex = |slice: &[u8]| slice.iter().map(|v| format!("{v:02x}")).collect::<String>();
    format!(
        "{}-{}-{}-{}-{}",
        hex(&b[0..4]),
        hex(&b[4..6]),
        hex(&b[6..8]),
        hex(&b[8..10]),
        hex(&b[10..16])
    )
}

fn spawn_statue(
    host: &mut dyn ServerHost,
    dim_id: &str,
    bot_uuid: u128,
    name: &str,
    owner_name: &str,
    pos: [f64; 3],
    rot: [f32; 2],
) {
    // Always clear any existing statue with the same UUID first.
    remove_statue(host, dim_id, bot_uuid);
    let safe_name = if is_valid_bot_name(name) { name } else { "AFK" };
    let profile_part = if is_valid_bot_name(owner_name) {
        format!(",profile:{{name:\"{owner_name}\"}}")
    } else {
        String::new()
    };
    let suuid = statue_uuid(bot_uuid);
    let cmd = format!(
        "execute in {dim_id} run summon minecraft:mannequin {:.3} {:.3} {:.3} {{UUID:{},NoGravity:1b,Invulnerable:1b,Silent:1b,immovable:1b,hide_description:1b,CustomName:\"{safe_name}\",CustomNameVisible:1b,Rotation:[{:.2}f,{:.2}f],Tags:[\"{STATUE_TAG}\"]{profile_part}}}",
        pos[0],
        pos[1],
        pos[2],
        uuid_nbt_ints(suuid),
        rot[0],
        rot[1],
    );
    let _ = host.commands().run_command(&cmd);
}

fn remove_statue(host: &mut dyn ServerHost, dim_id: &str, bot_uuid: u128) {
    let suuid = uuid_hyphenated(statue_uuid(bot_uuid));
    let cmd = format!("execute in {dim_id} run kill {suuid}");
    let _ = host.commands().run_command(&cmd);
}

fn remove_all_statues(host: &mut dyn ServerHost) {
    for dim in [
        "minecraft:overworld",
        "minecraft:the_nether",
        "minecraft:the_end",
    ] {
        let cmd =
            format!("execute in {dim} run kill @e[type=minecraft:mannequin,tag={STATUE_TAG}]");
        let _ = host.commands().run_command(&cmd);
    }
}

fn colored(msg: impl Into<String>, color: &str) -> Text {
    let mut style = TextStyle::default();
    style.color = Some(color.to_owned());
    Text::literal(msg).with_style(style)
}

fn green(msg: impl Into<String>) -> Text {
    colored(msg, "#55FF55")
}
fn red(msg: impl Into<String>) -> Text {
    colored(msg, "#FF5555")
}
fn yellow(msg: impl Into<String>) -> Text {
    colored(msg, "#FFFF55")
}
fn gray(msg: impl Into<String>) -> Text {
    colored(msg, "#AAAAAA")
}

fn perm_node(name: &str) -> PermissionNode {
    PermissionNode::new(name, PermissionValueType::Boolean)
}

fn register_permission_nodes(nodes: &mut dyn PermissionNodes) {
    let _ = nodes.add(
        perm_node(PERM_BASE),
        NodeDefault::Level(PermissionLevel::All),
    );
    let _ = nodes.add(
        perm_node(PERM_REMOVEALL),
        NodeDefault::Level(PermissionLevel::Gamemasters),
    );
    let _ = nodes.add(
        perm_node(PERM_CONFIG),
        NodeDefault::Level(PermissionLevel::Gamemasters),
    );
}

fn is_op(source: &CommandSource) -> bool {
    source.permission() >= PermissionLevel::Gamemasters
}

fn is_valid_bot_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 16
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn bot_key(name: &str) -> String {
    name.to_lowercase()
}

fn next_auto_bot_name(rt: &RuntimeState, online_names: &[String]) -> String {
    for n in 1..=999 {
        let candidate = format!("AFK{n}");
        if !rt.has_bot(&candidate)
            && !online_names
                .iter()
                .any(|on| on.eq_ignore_ascii_case(&candidate))
        {
            return candidate;
        }
    }
    "AFK_Bot".to_owned()
}

fn dist_sq(a: [f64; 3], b: [f64; 3]) -> f64 {
    (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)
}

impl RuntimeState {
    fn has_bot(&self, name: &str) -> bool {
        let key = bot_key(name);
        self.bots.contains_key(&key) || self.pending_spawns.iter().any(|p| bot_key(&p.name) == key)
    }

    fn count_bots_owned_by(&self, owner_uuid: u128) -> i64 {
        let active = self
            .bots
            .values()
            .filter(|b| b.owner_uuid == owner_uuid)
            .count();
        let pending = self
            .pending_spawns
            .iter()
            .filter(|p| p.owner_uuid == owner_uuid)
            .count();
        (active + pending) as i64
    }

    fn total_bots(&self) -> i64 {
        (self.bots.len() + self.pending_spawns.len()) as i64
    }

    fn set_auto_cleanup_enabled(&mut self, enabled: bool) {
        self.auto_cleanup_enabled = enabled;
        self.empty_server_ticks = 0;
    }

    fn set_load_radius(&mut self, radius: i32) {
        let clamped = radius.clamp(MIN_LOAD_RADIUS, MAX_LOAD_RADIUS);
        if self.load_radius != clamped {
            self.load_radius = clamped;
            self.radius_dirty = true;
        }
    }

    fn set_show_statue(&mut self, show: bool) {
        if self.show_statue != show {
            self.show_statue = show;
            self.statue_dirty = true;
        }
    }
}

fn drain_pending_remove(item: PendingRemove, host: &mut dyn ServerHost) {
    remove_statue(host, &item.dim_id, item.uuid);
    release_chunks(host, item.level, item.uuid, &item.forced_chunks);
    let _ = item.player.remove_fake(host);
}

fn remove_all_bots(rt: &mut RuntimeState, host: &mut dyn ServerHost) {
    let count = rt.bots.len();
    let bots: Vec<BotInfo> = rt.bots.drain().map(|(_, info)| info).collect();
    rt.pending_spawns.clear();
    for info in bots {
        remove_statue(host, &info.dim_id, info.uuid);
        release_chunks(host, info.level, info.uuid, &info.forced_chunks);
        let _ = info.player.remove_fake(host);
    }
    remove_all_statues(host);
    rt.empty_server_ticks = 0;
    eprintln!("[{MOD_ID}] Removed all {count} AFK bot(s)");
}

/// Shared enqueue helper for `/bot spawn` and `/bot quickadd`.
fn queue_spawn(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    op: bool,
    name: String,
    explicit_pos: Option<[f64; 3]>,
) {
    if !is_valid_bot_name(&name) {
        let _ = host.commands().failure(red(
            "Bot names must be 1–16 letters, digits, or underscores.",
        ));
        return;
    }
    let name_online = host
        .players()
        .server_players()
        .iter()
        .any(|p| p.name(host).is_some_and(|n| n.eq_ignore_ascii_case(&name)));
    if name_online {
        let _ = host
            .commands()
            .failure(red("A player or bot with that name is already online."));
        return;
    }
    let owner_uuid = player.uuid();
    let level = player.level(host);
    let dim_id = level
        .and_then(|lv| lv.dimension().id(host))
        .unwrap_or_else(|| "minecraft:overworld".to_owned());
    let pos = explicit_pos.or_else(|| player.entity().position(host));
    let rot = player.entity().rotation(host).unwrap_or([0.0, 0.0]);
    let owner_name = player.name(host).unwrap_or_default();

    let mut feedback: Option<Text> = None;
    {
        let mut rt = state().lock().unwrap_or_else(|e| e.into_inner());
        if rt.has_bot(&name) {
            feedback = Some(red(format!("Bot '{name}' already exists!")));
        } else if !op && rt.count_bots_owned_by(owner_uuid) >= rt.max_bots_per_player {
            feedback = Some(red(format!(
                "You already have {} bot(s)! Remove one first.",
                rt.max_bots_per_player
            )));
        } else if !op && rt.total_bots() >= rt.max_bots_total {
            feedback = Some(red(format!(
                "Server bot limit reached ({})! Ask an admin or remove a bot.",
                rt.max_bots_total
            )));
        } else {
            match (level, pos) {
                (Some(level), Some(pos)) => {
                    rt.pending_spawns.push(PendingSpawn {
                        uuid: bot_uuid(&name),
                        name,
                        level,
                        dim_id,
                        pos,
                        rot,
                        owner_uuid,
                        owner_name,
                        notify: player,
                    });
                }
                _ => feedback = Some(red(format!("Failed to spawn bot: {name}"))),
            }
        }
    }
    if let Some(text) = feedback {
        let _ = host.commands().feedback(text);
    }
}

// --- Java `UUID.nameUUIDFromBytes` (MD5, version 3) --------------------

fn md5(input: &[u8]) -> [u8; 16] {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, //
        5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, //
        4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, //
        6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const K: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613,
        0xfd469501, 0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193,
        0xa679438e, 0x49b40821, 0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d,
        0x02441453, 0xd8a1e681, 0xe7d3fbc8, 0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed,
        0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a, 0xfffa3942, 0x8771f681, 0x6d9d6122,
        0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70, 0x289b7ec6, 0xeaa127fa,
        0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665, 0xf4292244,
        0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
        0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb,
        0xeb86d391,
    ];
    let (mut a0, mut b0, mut c0, mut d0): (u32, u32, u32, u32) =
        (0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476);

    let bit_len = (input.len() as u64).wrapping_mul(8);
    let mut msg = input.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_le_bytes());

    for chunk in msg.chunks_exact(64) {
        let mut m = [0u32; 16];
        for (i, word) in m.iter_mut().enumerate() {
            *word = u32::from_le_bytes([
                chunk[4 * i],
                chunk[4 * i + 1],
                chunk[4 * i + 2],
                chunk[4 * i + 3],
            ]);
        }
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i / 16 {
                0 => ((b & c) | (!b & d), i),
                1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                2 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let tmp = f.wrapping_add(a).wrapping_add(K[i]).wrapping_add(m[g]);
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(tmp.rotate_left(S[i]));
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }

    let mut out = [0u8; 16];
    out[0..4].copy_from_slice(&a0.to_le_bytes());
    out[4..8].copy_from_slice(&b0.to_le_bytes());
    out[8..12].copy_from_slice(&c0.to_le_bytes());
    out[12..16].copy_from_slice(&d0.to_le_bytes());
    out
}

fn bot_uuid(name: &str) -> u128 {
    let mut digest = md5(format!("afk-bot:{}", bot_key(name)).as_bytes());
    digest[6] = (digest[6] & 0x0f) | 0x30;
    digest[8] = (digest[8] & 0x3f) | 0x80;
    u128::from_be_bytes(digest)
}

fn arg_string(cmd: &mod_api::command::CommandInvocation, name: &str) -> Option<String> {
    cmd.arguments
        .iter()
        .find(|a| a.name == name)
        .and_then(|a| match &a.value {
            CommandArgumentValue::String(s) => Some(s.clone()),
            _ => None,
        })
}

fn arg_integer(cmd: &mod_api::command::CommandInvocation, name: &str) -> Option<i32> {
    cmd.arguments
        .iter()
        .find(|a| a.name == name)
        .and_then(|a| match &a.value {
            CommandArgumentValue::Integer(i) => Some(*i),
            _ => None,
        })
}

fn arg_vec3(cmd: &mod_api::command::CommandInvocation, name: &str) -> Option<[f64; 3]> {
    cmd.arguments
        .iter()
        .find(|a| a.name == name)
        .and_then(|a| match &a.value {
            CommandArgumentValue::Vec3(v) => Some(*v),
            _ => None,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn md5_vectors() {
        let hex = |d: [u8; 16]| d.iter().map(|b| format!("{b:02x}")).collect::<String>();
        assert_eq!(hex(md5(b"")), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(hex(md5(b"abc")), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(
            hex(md5(b"The quick brown fox jumps over the lazy dog")),
            "9e107d9d372bb6826bd81d3542a419d6"
        );
    }

    #[test]
    fn bot_uuid_matches_java() {
        assert_eq!(bot_uuid("test"), 0x747872219eb33592a85210d74ce592e2);
        assert_eq!(bot_uuid("Bot1"), bot_uuid("bot1"));
        assert_eq!(bot_uuid("Bot1"), 0x35227201e3843b72935df48ac5bb8776);
    }

    #[test]
    fn statue_uuid_formatting() {
        let u = 0x01020304_05060708_090a0b0c_0d0e0f10_u128;
        assert_eq!(uuid_hyphenated(u), "01020304-0506-0708-090a-0b0c0d0e0f10");
        assert_ne!(statue_uuid(u), u);
        assert_eq!(
            uuid_nbt_ints(0x00000141_00000000_00000000_00000001),
            "[I;321,0,0,1]"
        );
    }

    #[test]
    fn circle_chunks_count_and_symmetry() {
        assert_eq!(circle_chunks([0.0, 64.0, 0.0], 1).len(), 5);
        assert_eq!(circle_chunks([0.0, 64.0, 0.0], 5).len(), 81);
        assert_eq!(circle_chunks([0.0, 64.0, 0.0], 8).len(), 197);
    }

    #[test]
    fn auto_name_skips_taken() {
        let rt = RuntimeState::default();
        assert_eq!(next_auto_bot_name(&rt, &[]), "AFK1");
        assert_eq!(next_auto_bot_name(&rt, &["afk1".to_owned()]), "AFK2");
    }
}

#[derive(Default)]
struct AfkBotMod;

#[mod_api::horizon_mod]
impl Hooks for AfkBotMod {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        let controller = r.register_ticket_controller("afk_bot:anchor", false);
        let _ = ticket_controller_slot().set(controller);

        let specs = [
            SettingSpec::range(
                SETTING_MAX_PER_PLAYER,
                "afk_bot.setting.max_bots_per_player",
                1.0,
                100.0,
                1.0,
                DEFAULT_MAX_PER_PLAYER as f64,
            )
            .tooltip("afk_bot.setting.max_bots_per_player.tooltip"),
            SettingSpec::range(
                SETTING_MAX_TOTAL,
                "afk_bot.setting.max_bots_total",
                1.0,
                100.0,
                1.0,
                DEFAULT_MAX_TOTAL as f64,
            )
            .tooltip("afk_bot.setting.max_bots_total.tooltip"),
            SettingSpec::range(
                SETTING_LOAD_RADIUS,
                "afk_bot.setting.load_radius",
                MIN_LOAD_RADIUS as f64,
                MAX_LOAD_RADIUS as f64,
                1.0,
                DEFAULT_LOAD_RADIUS as f64,
            )
            .tooltip("afk_bot.setting.load_radius.tooltip"),
            SettingSpec::toggle(SETTING_SHOW_STATUE, "afk_bot.setting.show_statue", true)
                .tooltip("afk_bot.setting.show_statue.tooltip"),
            SettingSpec::toggle(SETTING_AUTO_CLEANUP, "afk_bot.setting.auto_cleanup", true)
                .tooltip("afk_bot.setting.auto_cleanup.tooltip"),
        ];
        for spec in specs {
            if let Err(error) = r.register_setting(spec) {
                eprintln!("[{MOD_ID}] setting refused: {error:?}");
            }
        }

        // Rebindable shortcuts in Options > Controls > AFK Bot Mod.
        // Defaults J/K/U avoid macOS F-key media bindings and vanilla/mod conflicts.
        r.register_key_mapping(
            KeyRegistration::new(KEY_ADD, "key.keyboard.j")
                .label("key.afk_bot.add")
                .category(KEY_CATEGORY)
                .context(KeyConflictContext::InGame),
        );
        r.register_key_mapping(
            KeyRegistration::new(KEY_REMOVE, "key.keyboard.k")
                .label("key.afk_bot.remove")
                .category(KEY_CATEGORY)
                .context(KeyConflictContext::InGame),
        );
        r.register_key_mapping(
            KeyRegistration::new(KEY_LIST, "key.keyboard.u")
                .label("key.afk_bot.list")
                .category(KEY_CATEGORY)
                .context(KeyConflictContext::InGame),
        );
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        let add_down = host.is_down(MOD_ID, KEY_ADD);
        let remove_down = host.is_down(MOD_ID, KEY_REMOVE);
        let list_down = host.is_down(MOD_ID, KEY_LIST);
        let (prev_add, prev_remove, prev_list) = {
            let mut rt = state().lock().unwrap_or_else(|e| e.into_inner());
            let prev = (rt.key_add_down, rt.key_remove_down, rt.key_list_down);
            rt.key_add_down = add_down;
            rt.key_remove_down = remove_down;
            rt.key_list_down = list_down;
            prev
        };
        if !host.playing()
            || !host.on(MOD_ID)
            || !host
                .client_session()
                .client_server()
                .is_some_and(|server| server.integrated_local)
        {
            return;
        }
        if add_down && !prev_add {
            let _ = host.send_chat("/bot quickadd");
        }
        if remove_down && !prev_remove {
            let _ = host.send_chat("/bot quickremove");
        }
        if list_down && !prev_list {
            let _ = host.send_chat("/bot list");
        }
    }

    fn permission_gather_nodes(&self, event: &mut mod_api::PermissionGatherNodesEvent<'_>) {
        register_permission_nodes(event.nodes);
    }

    fn register_node_commands(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut RegisterNodeCommandsEvent<'_>,
    ) {
        let commands: &mut Vec<NodeCommand> = event.commands;
        let base = perm_node(PERM_BASE);
        let removeall = perm_node(PERM_REMOVEALL);
        let config = perm_node(PERM_CONFIG);

        commands.push(Command::op("bot", 0).with_node(&base));
        commands.push(Command::op("bot spawn <name:word>", 0).with_node(&base));
        commands.push(Command::op("bot spawn <name:word> <pos:vec3>", 0).with_node(&base));
        commands.push(Command::op("bot quickadd", 0).with_node(&base));
        commands.push(Command::op("bot quickremove", 0).with_node(&base));
        commands.push(Command::op("bot remove <name:word>", 0).with_node(&base));
        commands.push(Command::op("bot list", 0).with_node(&base));
        commands.push(Command::op("bot removeall", 2).with_node(&removeall));
        commands.push(Command::op("bot config", 2).with_node(&config));
        commands.push(Command::op("bot config maxPerPlayer <value:integer>", 2).with_node(&config));
        commands.push(Command::op("bot config maxTotal <value:integer>", 2).with_node(&config));
        commands.push(Command::op("bot config loadRadius <value:integer>", 2).with_node(&config));
        commands.push(Command::op("bot config autoCleanup on", 2).with_node(&config));
        commands.push(Command::op("bot config autoCleanup off", 2).with_node(&config));
        commands.push(Command::op("bot config showStatue on", 2).with_node(&config));
        commands.push(Command::op("bot config showStatue off", 2).with_node(&config));
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        let cmd = &event.command;
        let literals = &cmd.literals;
        if literals.first().map(String::as_str) != Some("bot") {
            return Flow::Continue;
        }
        let source = &event.source;
        let op = is_op(source);

        match literals.get(1).map(String::as_str) {
            None => {
                let text = colored(
                    "AFK Bot 1.6.0 | /bot <spawn <name> [x y z]|quickadd|quickremove|remove <name>|list|removeall|config>",
                    "#55FFFF",
                );
                let _ = host.commands().feedback(text);
            }
            Some("spawn") => {
                let player = match source {
                    CommandSource::Player { player, .. } => *player,
                    _ => {
                        let _ = host
                            .commands()
                            .feedback(red("This command can only be used by players."));
                        return Flow::Cancel;
                    }
                };
                let Some(name) = arg_string(cmd, "name") else {
                    let _ = host
                        .commands()
                        .failure(red("Usage: /bot spawn <name> [x y z]"));
                    return Flow::Cancel;
                };
                queue_spawn(host, player, op, name, arg_vec3(cmd, "pos"));
            }
            Some("quickadd") => {
                let player = match source {
                    CommandSource::Player { player, .. } => *player,
                    _ => {
                        let _ = host
                            .commands()
                            .feedback(red("This command can only be used by players."));
                        return Flow::Cancel;
                    }
                };
                let online_names: Vec<String> = host
                    .players()
                    .server_players()
                    .iter()
                    .filter_map(|p| p.name(host))
                    .collect();
                let name = {
                    let rt = state().lock().unwrap_or_else(|e| e.into_inner());
                    next_auto_bot_name(&rt, &online_names)
                };
                queue_spawn(host, player, op, name, None);
            }
            Some("quickremove") => {
                let (source_uuid, player_pos, player_dim) = match source {
                    CommandSource::Player { player, .. } => (
                        Some(player.uuid()),
                        player.entity().position(host),
                        player.level(host).and_then(|lv| lv.dimension().id(host)),
                    ),
                    _ => (None, None, None),
                };
                let mut rt = state().lock().unwrap_or_else(|e| e.into_inner());
                let pos = player_pos.unwrap_or([0.0, 0.0, 0.0]);
                // Prefer the nearest eligible bot in the player's current dimension.
                let target_key = rt
                    .bots
                    .iter()
                    .filter(|(_, info)| op || source_uuid == Some(info.owner_uuid))
                    .min_by(|(_, a), (_, b)| {
                        let a_same = player_dim.as_deref() == Some(a.dim_id.as_str());
                        let b_same = player_dim.as_deref() == Some(b.dim_id.as_str());
                        b_same.cmp(&a_same).then_with(|| {
                            dist_sq(a.pos, pos)
                                .partial_cmp(&dist_sq(b.pos, pos))
                                .unwrap_or(std::cmp::Ordering::Equal)
                        })
                    })
                    .map(|(k, _)| k.clone());
                let Some(key) = target_key else {
                    drop(rt);
                    let _ = host.commands().feedback(gray("No active bots to remove."));
                    return Flow::Cancel;
                };
                if let Some(info) = rt.bots.remove(&key) {
                    let removed_name = info.name.clone();
                    rt.pending_removes.push(PendingRemove {
                        player: info.player,
                        uuid: info.uuid,
                        level: info.level,
                        dim_id: info.dim_id,
                        forced_chunks: info.forced_chunks,
                    });
                    drop(rt);
                    eprintln!("[{MOD_ID}] Quick-removed AFK bot: {removed_name}");
                    let _ = host
                        .commands()
                        .feedback(yellow(format!("Removed nearest bot: {removed_name}")));
                }
            }
            Some("remove") => {
                let Some(name) = arg_string(cmd, "name") else {
                    let _ = host.commands().failure(red("Usage: /bot remove <name>"));
                    return Flow::Cancel;
                };
                let key = bot_key(&name);
                let source_uuid = match source {
                    CommandSource::Player { player, .. } => Some(player.uuid()),
                    _ => None,
                };
                let mut rt = state().lock().unwrap_or_else(|e| e.into_inner());
                let owner = rt.bots.get(&key).map(|info| info.owner_uuid).or_else(|| {
                    rt.pending_spawns
                        .iter()
                        .find(|p| bot_key(&p.name) == key)
                        .map(|p| p.owner_uuid)
                });
                let Some(owner_uuid) = owner else {
                    drop(rt);
                    let _ = host
                        .commands()
                        .feedback(red(format!("No bot found with name: {name}")));
                    return Flow::Cancel;
                };
                if !op && source_uuid != Some(owner_uuid) {
                    drop(rt);
                    let _ = host.commands().feedback(red("You don't own that bot!"));
                    return Flow::Cancel;
                }
                if let Some(info) = rt.bots.remove(&key) {
                    rt.pending_removes.push(PendingRemove {
                        player: info.player,
                        uuid: info.uuid,
                        level: info.level,
                        dim_id: info.dim_id,
                        forced_chunks: info.forced_chunks,
                    });
                }
                rt.pending_spawns.retain(|p| bot_key(&p.name) != key);
                drop(rt);
                eprintln!("[{MOD_ID}] Removed AFK bot: {name}");
                let _ = host
                    .commands()
                    .feedback(yellow(format!("Removed bot: {name}")));
            }
            Some("list") => {
                let rt = state().lock().unwrap_or_else(|e| e.into_inner());
                if rt.bots.is_empty() {
                    let _ = host.commands().feedback(gray("No active bots."));
                } else {
                    let mut entries: Vec<&BotInfo> = rt.bots.values().collect();
                    entries.sort_unstable_by_key(|info| bot_key(&info.name));
                    let summary = entries
                        .iter()
                        .map(|info| {
                            format!(
                                "{} ({:.0}, {:.0}, {:.0}; {} chunks)",
                                info.name,
                                info.pos[0],
                                info.pos[1],
                                info.pos[2],
                                info.forced_chunks.len()
                            )
                        })
                        .collect::<Vec<_>>()
                        .join(", ");
                    let text = colored(
                        format!("Active bots ({}/{}): ", rt.bots.len(), rt.max_bots_total),
                        "#55FFFF",
                    )
                    .append(colored(summary, "#FFFFFF"));
                    let _ = host.commands().feedback(text);
                }
            }
            Some("removeall") => {
                if !op {
                    let _ = host
                        .commands()
                        .failure(red("You don't have permission to use /bot removeall."));
                    return Flow::Cancel;
                }
                let mut rt = state().lock().unwrap_or_else(|e| e.into_inner());
                let count = rt.bots.len();
                let bots: Vec<BotInfo> = rt.bots.drain().map(|(_, info)| info).collect();
                rt.pending_spawns.clear();
                rt.empty_server_ticks = 0;
                for info in bots {
                    rt.pending_removes.push(PendingRemove {
                        player: info.player,
                        uuid: info.uuid,
                        level: info.level,
                        dim_id: info.dim_id,
                        forced_chunks: info.forced_chunks,
                    });
                }
                drop(rt);
                remove_all_statues(host);
                eprintln!("[{MOD_ID}] Removed all {count} AFK bot(s)");
                let _ = host
                    .commands()
                    .feedback(yellow(format!("Removed {count} bot(s).")));
            }
            Some("config") => {
                if !op {
                    let _ = host
                        .commands()
                        .failure(red("You don't have permission to use /bot config."));
                    return Flow::Cancel;
                }
                let mut setting_update: Option<(&'static str, String)> = None;
                let text: Text = {
                    let mut rt = state().lock().unwrap_or_else(|e| e.into_inner());
                    match literals.get(2).map(String::as_str) {
                        None => colored("--- Bot Config ---\n", "#55FFFF")
                            .append(colored("Max per player: ", "#AAAAAA"))
                            .append(colored(format!("{}\n", rt.max_bots_per_player), "#FFFFFF"))
                            .append(colored("Max total: ", "#AAAAAA"))
                            .append(colored(format!("{}\n", rt.max_bots_total), "#FFFFFF"))
                            .append(colored("Load radius: ", "#AAAAAA"))
                            .append(colored(
                                format!(
                                    "{} chunks (~{} blocks)\n",
                                    rt.load_radius,
                                    rt.load_radius * 16
                                ),
                                "#FFFFFF",
                            ))
                            .append(colored("Show statue: ", "#AAAAAA"))
                            .append(colored(
                                if rt.show_statue {
                                    "on\n".to_owned()
                                } else {
                                    "off\n".to_owned()
                                },
                                "#FFFFFF",
                            ))
                            .append(colored("Auto-cleanup: ", "#AAAAAA"))
                            .append(colored(
                                if rt.auto_cleanup_enabled {
                                    "on".to_owned()
                                } else {
                                    "off".to_owned()
                                },
                                "#FFFFFF",
                            )),
                        Some("maxPerPlayer") => {
                            let Some(value) = arg_integer(cmd, "value") else {
                                drop(rt);
                                let _ = host
                                    .commands()
                                    .failure(red("Usage: /bot config maxPerPlayer <value>"));
                                return Flow::Cancel;
                            };
                            if !(1..=100).contains(&value) {
                                drop(rt);
                                let _ = host
                                    .commands()
                                    .failure(red("Value must be between 1 and 100."));
                                return Flow::Cancel;
                            }
                            rt.max_bots_per_player = i64::from(value);
                            setting_update = Some((SETTING_MAX_PER_PLAYER, value.to_string()));
                            green(format!("Max bots per player set to: {value}"))
                        }
                        Some("maxTotal") => {
                            let Some(value) = arg_integer(cmd, "value") else {
                                drop(rt);
                                let _ = host
                                    .commands()
                                    .failure(red("Usage: /bot config maxTotal <value>"));
                                return Flow::Cancel;
                            };
                            if !(1..=100).contains(&value) {
                                drop(rt);
                                let _ = host
                                    .commands()
                                    .failure(red("Value must be between 1 and 100."));
                                return Flow::Cancel;
                            }
                            rt.max_bots_total = i64::from(value);
                            setting_update = Some((SETTING_MAX_TOTAL, value.to_string()));
                            green(format!("Max total bots set to: {value}"))
                        }
                        Some("loadRadius") => {
                            let Some(value) = arg_integer(cmd, "value") else {
                                drop(rt);
                                let _ = host
                                    .commands()
                                    .failure(red("Usage: /bot config loadRadius <1..8>"));
                                return Flow::Cancel;
                            };
                            if !(MIN_LOAD_RADIUS..=MAX_LOAD_RADIUS).contains(&value) {
                                drop(rt);
                                let _ = host
                                    .commands()
                                    .failure(red("Load radius must be between 1 and 8 chunks."));
                                return Flow::Cancel;
                            }
                            rt.set_load_radius(value);
                            setting_update = Some((SETTING_LOAD_RADIUS, value.to_string()));
                            green(format!(
                                "Farm chunk load radius set to: {value} chunks (~{} blocks)",
                                value * 16
                            ))
                        }
                        Some("showStatue") => match literals.get(3).map(String::as_str) {
                            Some("on") => {
                                rt.set_show_statue(true);
                                setting_update = Some((SETTING_SHOW_STATUE, "true".to_owned()));
                                green("Bot statues enabled.")
                            }
                            Some("off") => {
                                rt.set_show_statue(false);
                                setting_update = Some((SETTING_SHOW_STATUE, "false".to_owned()));
                                yellow("Bot statues hidden.")
                            }
                            _ => {
                                drop(rt);
                                let _ = host
                                    .commands()
                                    .failure(red("Usage: /bot config showStatue <on|off>"));
                                return Flow::Cancel;
                            }
                        },
                        Some("autoCleanup") => match literals.get(3).map(String::as_str) {
                            Some("on") => {
                                rt.set_auto_cleanup_enabled(true);
                                setting_update = Some((SETTING_AUTO_CLEANUP, "true".to_owned()));
                                green(
                                    "Auto-cleanup enabled. Bots will be removed after 5 min with no real players.",
                                )
                            }
                            Some("off") => {
                                rt.set_auto_cleanup_enabled(false);
                                setting_update = Some((SETTING_AUTO_CLEANUP, "false".to_owned()));
                                yellow(
                                    "Auto-cleanup disabled. Bots will stay until manually removed.",
                                )
                            }
                            _ => {
                                drop(rt);
                                let _ = host
                                    .commands()
                                    .failure(red("Usage: /bot config autoCleanup <on|off>"));
                                return Flow::Cancel;
                            }
                        },
                        Some(other) => {
                            drop(rt);
                            let _ = host
                                .commands()
                                .failure(red(format!("Unknown config key '{other}'.")));
                            return Flow::Cancel;
                        }
                    }
                };
                if let Some((key, value)) = setting_update {
                    host.set_setting(MOD_ID, key, &value);
                }
                let _ = host.commands().feedback(text);
            }
            Some(other) => {
                let _ = host
                    .commands()
                    .failure(red(format!("Unknown subcommand '{other}'.")));
            }
        }

        Flow::Cancel
    }

    fn server_tick(&self, host: &mut dyn ServerHost, _event: &mut ServerTickEvent<'_>) {
        let mut rt = state().lock().unwrap_or_else(|e| e.into_inner());

        // Deferred removals from /bot remove / quickremove / removeall.
        for item in std::mem::take(&mut rt.pending_removes) {
            drain_pending_remove(item, host);
        }

        // Re-anchor chunk tickets if `load_radius` changed.
        if rt.radius_dirty {
            rt.radius_dirty = false;
            let radius = rt.load_radius;
            for info in rt.bots.values_mut() {
                release_chunks(host, info.level, info.uuid, &info.forced_chunks);
                info.forced_chunks = force_chunks(host, info.level, info.uuid, info.pos, radius);
            }
        }

        // Sync visible statues if `show_statue` changed.
        if rt.statue_dirty {
            rt.statue_dirty = false;
            if rt.show_statue {
                for info in rt.bots.values() {
                    spawn_statue(
                        host,
                        &info.dim_id,
                        info.uuid,
                        &info.name,
                        &info.owner_name,
                        info.pos,
                        info.rot,
                    );
                }
            } else {
                remove_all_statues(host);
            }
        }

        // Deferred spawns from /bot spawn / quickadd.
        let radius = rt.load_radius;
        let show_statue = rt.show_statue;
        for p in std::mem::take(&mut rt.pending_spawns) {
            let key = bot_key(&p.name);
            let name_online = host.players().server_players().iter().any(|pl| {
                pl.name(host)
                    .is_some_and(|n| n.eq_ignore_ascii_case(&p.name))
            });
            let spawned = if name_online || rt.bots.contains_key(&key) {
                None
            } else {
                host.fake_player(p.level, p.uuid, &p.name)
            };
            match spawned {
                Some(fake) => {
                    if !fake.entity().teleport_to(host, p.pos, Some(p.rot)) {
                        let _ = fake.remove_fake(host);
                        let _ = p
                            .notify
                            .tell(host, red(format!("Could not place bot '{}'.", p.name)));
                        continue;
                    }
                    let forced_chunks = force_chunks(host, p.level, p.uuid, p.pos, radius);
                    let chunk_count = forced_chunks.len();
                    if show_statue {
                        spawn_statue(
                            host,
                            &p.dim_id,
                            p.uuid,
                            &p.name,
                            &p.owner_name,
                            p.pos,
                            p.rot,
                        );
                    }
                    rt.bots.insert(
                        key,
                        BotInfo {
                            player: fake,
                            name: p.name.clone(),
                            uuid: p.uuid,
                            level: p.level,
                            dim_id: p.dim_id,
                            pos: p.pos,
                            rot: p.rot,
                            forced_chunks,
                            owner_uuid: p.owner_uuid,
                            owner_name: p.owner_name.clone(),
                        },
                    );
                    eprintln!(
                        "[{MOD_ID}] Spawned AFK bot: {} (owner: {}) at ({:.1}, {:.1}, {:.1}) with {} anchored chunks (radius {}, statue={})",
                        p.name,
                        p.owner_name,
                        p.pos[0],
                        p.pos[1],
                        p.pos[2],
                        chunk_count,
                        radius,
                        show_statue
                    );
                    let _ = p.notify.tell(
                        host,
                        green(format!(
                            "Spawned bot '{}' at ({:.0}, {:.0}, {:.0}) — anchoring {} chunks (player-presence ON).",
                            p.name, p.pos[0], p.pos[1], p.pos[2], chunk_count
                        )),
                    );
                }
                None => {
                    eprintln!("[{MOD_ID}] Failed to spawn bot: {}", p.name);
                    let _ = p
                        .notify
                        .tell(host, red(format!("Failed to spawn bot: {}", p.name)));
                }
            }
        }

        // Remove bots that died.
        let mut to_remove: Vec<String> = Vec::new();
        for (key, info) in &rt.bots {
            let alive = LivingRef::new(info.player.entity())
                .health(host)
                .map_or(true, |h| h > 0.0);
            if !alive {
                to_remove.push(key.clone());
            }
        }
        for key in to_remove {
            if let Some(info) = rt.bots.remove(&key) {
                eprintln!(
                    "[{MOD_ID}] Bot '{}' (owner: {}) died — removing.",
                    info.name, info.owner_name
                );
                remove_statue(host, &info.dim_id, info.uuid);
                release_chunks(host, info.level, info.uuid, &info.forced_chunks);
                let _ = info.player.remove_fake(host);
            }
        }

        // Auto-cleanup: no real players for 5 minutes removes every bot.
        if !rt.auto_cleanup_enabled || rt.bots.is_empty() {
            rt.empty_server_ticks = 0;
            return;
        }
        let real_players = host.players().server_players().len() as i64;
        if real_players > 0 {
            rt.empty_server_ticks = 0;
        } else {
            rt.empty_server_ticks += 1;
            if rt.empty_server_ticks >= AUTO_REMOVE_TICKS {
                eprintln!("[{MOD_ID}] Server empty for 5 minutes — removing all AFK bots.");
                remove_all_bots(&mut rt, host);
            }
        }
    }

    fn server_started(&self, host: &mut dyn ServerHost, _event: &mut ServerStartedEvent) {
        let mut rt = state().lock().unwrap_or_else(|e| e.into_inner());
        rt.bots.clear();
        rt.pending_spawns.clear();
        rt.pending_removes.clear();
        rt.radius_dirty = false;
        rt.statue_dirty = false;
        rt.empty_server_ticks = 0;
        // Clean up any leftover statues from an unclean exit.
        remove_all_statues(host);
        if let Some(v) = host
            .setting(MOD_ID, SETTING_MAX_PER_PLAYER)
            .and_then(|s| s.parse::<f64>().ok())
        {
            rt.max_bots_per_player = (v as i64).clamp(1, 100);
        }
        if let Some(v) = host
            .setting(MOD_ID, SETTING_MAX_TOTAL)
            .and_then(|s| s.parse::<f64>().ok())
        {
            rt.max_bots_total = (v as i64).clamp(1, 100);
        }
        if let Some(v) = host
            .setting(MOD_ID, SETTING_LOAD_RADIUS)
            .and_then(|s| s.parse::<f64>().ok())
        {
            rt.load_radius = (v as i32).clamp(MIN_LOAD_RADIUS, MAX_LOAD_RADIUS);
        }
        if let Some(v) = host.setting(MOD_ID, SETTING_SHOW_STATUE) {
            rt.show_statue = v == "true";
        }
        if let Some(v) = host.setting(MOD_ID, SETTING_AUTO_CLEANUP) {
            rt.auto_cleanup_enabled = v == "true";
        }
    }

    fn server_stopping(&self, host: &mut dyn ServerHost, _event: &mut ServerStoppingEvent) {
        let mut rt = state().lock().unwrap_or_else(|e| e.into_inner());
        for item in std::mem::take(&mut rt.pending_removes) {
            drain_pending_remove(item, host);
        }
        remove_all_bots(&mut rt, host);
    }

    fn setting_changed(
        &self,
        host: &mut dyn mod_api::ClientHost,
        event: &mut SettingChangedEvent<'_>,
    ) {
        if event.mod_id != MOD_ID {
            return;
        }
        let mut rt = state().lock().unwrap_or_else(|e| e.into_inner());
        let Some(value) = host.setting(MOD_ID, event.key) else {
            return;
        };
        match event.key {
            SETTING_MAX_PER_PLAYER => {
                if let Ok(v) = value.parse::<f64>() {
                    rt.max_bots_per_player = (v as i64).clamp(1, 100);
                }
            }
            SETTING_MAX_TOTAL => {
                if let Ok(v) = value.parse::<f64>() {
                    rt.max_bots_total = (v as i64).clamp(1, 100);
                }
            }
            SETTING_LOAD_RADIUS => {
                if let Ok(v) = value.parse::<f64>() {
                    rt.set_load_radius(v as i32);
                }
            }
            SETTING_SHOW_STATUE => rt.set_show_statue(value == "true"),
            SETTING_AUTO_CLEANUP => rt.set_auto_cleanup_enabled(value == "true"),
            _ => {}
        }
    }
}
