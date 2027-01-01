// Kotost Roulette («Рулетка»): stake a stack of game items, spin a wheel, win a dearer item or lose the stake.
// - Every item of the table has a price in points (`config/kotost_roulette.txt`, the server's; 2,878 prices).
// - The screen (a mod screen over the world): the wheel, the stake slot, the reward slot (a click opens a search
//   of the table), x2 / x4 / x5 / x8 / x10 (the table's item nearest the stake's points times N), the chance
//   (0.996 / multiplier) before the spin, the player's inventory below (a click stakes that stack).
// - The roll is the server's: it takes the stake when it rolls and sends the client only the outcome, which the
//   wheel then shows over 3 s. The reward reaches the inventory when the wheel stops (on the ground when it is
//   full; queued when they leave). Leaving mid-spin changes nothing: the stake is already gone.
// SDK port (0.2): the same code over the mod API; `compat.rs` keeps 0.1's calls (`game.native_*`).

use crate::compat::{Game, ItemStack, NativeInventoryKind, NativeScreenView, NativeServerPlayer, WithColor};
use mod_api::{Command as NativeCommand, DrawContext, Text};
use mod_api::client::hud_layout::PoseOp;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

pub const MOD: &str = "kotost_roulette";
pub const CH_OPEN: &str = "kotost_roulette:open";
/// Parts of the table, sent before `open` (a message holds at most 30 000 bytes).
pub const CH_TABLE: &str = "kotost_roulette:table";
pub const CH_SPIN: &str = "kotost_roulette:spin";
pub const CH_RESULT: &str = "kotost_roulette:result";
/// How long the wheel turns; the reward waits as long on the server.
const SPIN_SECS: f32 = 3.0;
const MULTS: [u32; 5] = [2, 4, 5, 8, 10];
/// The item «Рулетка» is: a clock named so.
const WHEEL_ITEM: &str = "minecraft:clock";
const WHEEL_NAMES: [&str; 2] = ["Рулетка", "Roulette"];

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

// ===================================================================================================
// The table
// ===================================================================================================

#[derive(Clone, Debug)]
struct Price {
    id: String,
    pts: u64,
    name: String,
}

#[derive(Clone, Debug)]
struct Table {
    /// The chance of x1: 0.996 (the house keeps 0.4 %).
    edge: f64,
    min_mult: f64,
    max_mult: f64,
    prices: Vec<Price>,
}

impl Default for Table {
    fn default() -> Self {
        Self { edge: 0.996, min_mult: 1.05, max_mult: 1000.0, prices: Vec::new() }
    }
}

/// An item's name in English, from its id: `minecraft:diamond_sword` → `Diamond Sword`.
fn english(id: &str) -> String {
    id.rsplit(':')
        .next()
        .unwrap_or(id)
        .split('_')
        .map(|w| {
            let mut c = w.chars();
            c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
        })
        .collect::<Vec<_>>()
        .join(" ")
}

impl Price {
    /// The table's (Russian) name in Russian, else the English one.
    fn shown(&self, ru: bool) -> String {
        if ru { self.name.clone() } else { english(&self.id) }
    }
}

/// The window's game is in Russian (the client's texts); set each tick from its language.
static CLIENT_RU: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn ru() -> bool {
    CLIENT_RU.load(std::sync::atomic::Ordering::Relaxed)
}

/// The client's text in its language.
fn tr(r: &'static str, e: &'static str) -> &'static str {
    if ru() { r } else { e }
}

impl Table {
    fn price(&self, id: &str) -> Option<&Price> {
        self.prices.iter().find(|p| p.id == id)
    }
}

/// `id = points ; Имя` lines, `#` comments, and `edge`, `min_mult`, `max_mult`. A later line of an item wins.
fn parse(text: &str) -> Table {
    let mut t = Table::default();
    let mut prices = std::collections::BTreeMap::new();
    for line in DEFAULT_TABLE.lines().chain(text.lines()) {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (body, name) = line.split_once(';').map_or((line, ""), |(b, n)| (b.trim(), n.trim()));
        let Some((k, v)) = body.split_once('=') else { continue };
        let (k, v) = (k.trim(), v.trim());
        let num = v.replace(',', ".").parse::<f64>().ok().filter(|x| x.is_finite());
        match k {
            "edge" => t.edge = num.map_or(t.edge, |x| x.clamp(0.5, 1.0)),
            "min_mult" => t.min_mult = num.map_or(t.min_mult, |x| x.clamp(1.01, 100.0)),
            "max_mult" => t.max_mult = num.map_or(t.max_mult, |x| x.clamp(2.0, 1_000_000.0)),
            _ => {
                let Ok(pts) = v.parse::<u64>() else { continue };
                if pts > 1_000_000_000 {
                    continue;
                }
                let id = if k.contains(':') { k.to_owned() } else { format!("minecraft:{k}") };
                if restricted(&id) { continue; }
                if pts == 0 {
                    prices.remove(&id);
                    continue;
                }
                let name = if name.is_empty() {
                    id.rsplit(':').next().unwrap_or(&id).replace('_', " ")
                } else {
                    name.chars().take(40).collect()
                };
                prices.insert(id.clone(), Price { id, pts, name });
            }
        }
    }
    t.max_mult = t.max_mult.max(t.min_mult);
    t.prices = prices.into_values().collect();
    t.prices.sort_by(|a, b| a.pts.cmp(&b.pts).then_with(|| a.name.cmp(&b.name)));
    t
}

/// The table as the server sends it: parts of `id\tpoints\tname` lines (`minecraft:` left out), then the
/// head, `edge\tmin\tmax`.
fn encode_table(t: &Table) -> (Vec<Vec<u8>>, Vec<u8>) {
    let mut parts = Vec::new();
    let mut s = String::new();
    for p in &t.prices {
        let id = p.id.strip_prefix("minecraft:").unwrap_or(&p.id);
        let line = format!("{id}\t{}\t{}\n", p.pts, p.name);
        if s.len() + line.len() > 24_000 {
            parts.push(std::mem::take(&mut s).into_bytes());
        }
        s.push_str(&line);
    }
    if !s.is_empty() {
        parts.push(s.into_bytes());
    }
    (parts, format!("{}\t{}\t{}", t.edge, t.min_mult, t.max_mult).into_bytes())
}

fn decode_prices(data: &[u8], into: &mut Vec<Price>) {
    let Ok(text) = std::str::from_utf8(data) else { return };
    for line in text.lines() {
        let mut f = line.splitn(3, '\t');
        let (Some(id), Some(pts), Some(name)) = (f.next(), f.next(), f.next()) else { continue };
        let Ok(pts) = pts.parse::<u64>() else { continue };
        let id = if id.contains(':') { id.to_owned() } else { format!("minecraft:{id}") };
        if into.len() < 5000 {
            into.push(Price { id, pts, name: name.to_owned() });
        }
    }
}

fn decode_head(data: &[u8], prices: Vec<Price>) -> Option<Table> {
    let text = std::str::from_utf8(data).ok()?;
    let mut head = text.split('\t').map(|v| v.parse::<f64>().ok());
    Some(Table { edge: head.next()??, min_mult: head.next()??, max_mult: head.next()??, prices })
}

fn config_path() -> std::path::PathBuf {
    crate::instance_dir().join("config").join("kotost_roulette.txt")
}

// ===================================================================================================
// Server
// ===================================================================================================

struct Pending {
    uuid: u128,
    item: String,
    count: u32,
    due: Instant,
}

#[derive(Default)]
struct Server {
    /// The table, the file's time when read, when it was last looked at.
    table: Option<(Table, Option<SystemTime>, Instant)>,
    rng: u64,
    /// When each player's last spin began.
    busy: HashMap<u128, Instant>,
    /// Rewards waiting for the wheel to stop (or for their player to come back).
    pending: Vec<Pending>,
    queue_error: bool,
}

static SERVER: Mutex<Option<Server>> = Mutex::new(None);
/// Spins asked for by clients, waiting for the next server tick: (player, message, when).
static QUEUE: Mutex<Vec<(u128, Vec<u8>, Instant)>> = Mutex::new(Vec::new());

/// The server's table: read again when the file changed (looked at every 5 s at most); written with the
/// defaults when there is none. Items this game does not have are left out.
fn table(game: &Game<'_>, s: &mut Server) -> Table {
    let path = config_path();
    if let Some((t, _, at)) = &s.table {
        if at.elapsed() < Duration::from_secs(5) {
            return t.clone();
        }
    }
    let time = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
    if let Some((t, was, at)) = &mut s.table {
        if *was == time && time.is_some() {
            *at = Instant::now();
            return t.clone();
        }
    }
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(_) if path.exists() => DEFAULT_TABLE.to_owned(),
        Err(_) => {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(&path, DEFAULT_TABLE);
            DEFAULT_TABLE.to_owned()
        }
    };
    let mut t = parse(&text);
    t.prices.retain(|p| game.native_max_stack_size(&p.id).is_some());
    let time = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
    s.table = Some((t.clone(), time, Instant::now()));
    t
}

fn rand01(rng: &mut u64, salt: u128) -> f64 {
    if *rng == 0 {
        use std::hash::{BuildHasher, Hasher};
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u128(salt);
        h.write_u128(SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(1, |d| d.as_nanos()));
        *rng = h.finish() | 1;
    }
    // xorshift64*, mixed with the time of each spin.
    *rng ^= SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos() as u64) << 20;
    *rng ^= *rng >> 12;
    *rng ^= *rng << 25;
    *rng ^= *rng >> 27;
    let v = rng.wrapping_mul(0x2545_F491_4F6C_DD1D);
    (v >> 11) as f64 / (1u64 << 53) as f64
}

fn tell(game: &mut Game<'_>, uuid: u128, line: &str, color: u32) {
    let _ = game.native_tell(uuid, Text::literal(line).with_color(color));
}

/// Whether that player's game is in Russian (else English).
fn is_ru(game: &Game<'_>, uuid: u128) -> bool {
    game.native_player_client(uuid).is_some_and(|i| i.language.to_lowercase().starts_with("ru"))
}

fn refuse(game: &mut Game<'_>, uuid: u128, ru: &str, en: &str) {
    let why = if is_ru(game, uuid) { ru } else { en };
    let mut data = vec![0u8];
    data.extend_from_slice(why.as_bytes());
    let _ = game.native_net_send_to_player(uuid, CH_RESULT, &data);
}

/// Opens the screen on that player's client: sends the table.
fn open_for(game: &mut Game<'_>, uuid: u128) {
    let t = {
        let mut guard = lock(&SERVER);
        let s = guard.get_or_insert_with(Server::default);
        table(game, s)
    };
    let (parts, head) = encode_table(&t);
    let sent = parts.iter().all(|p| game.native_net_send_to_player(uuid, CH_TABLE, p).is_ok())
        && game.native_net_send_to_player(uuid, CH_OPEN, &head).is_ok();
    if !sent {
        let line = if is_ru(game, uuid) {
            "Рулетке нужен клиент Horizon с модом kotost_roulette"
        } else {
            "The roulette needs a Horizon client with the kotost_roulette mod"
        };
        tell(game, uuid, line, 0xFF5555);
    }
}

/// `native_register_commands`.
pub fn register_commands(commands: &mut Vec<NativeCommand>) {
    commands.push(NativeCommand::new("roulette"));
    commands.push(NativeCommand::new("roulette give"));
    commands.push(NativeCommand::new("roulette spin [args:text]"));
}

/// Result lines of `/roulette spin`, shown when the wheel would have stopped: (when, to whom, line, colour).
static LINES: Mutex<Vec<(Instant, Vec<u128>, String, u32)>> = Mutex::new(Vec::new());

fn full_id(id: &str) -> String {
    if id.contains(':') { id.to_owned() } else { format!("minecraft:{id}") }
}

/// `/roulette spin BET N TARGET M`: the same server roll without the screen (for bots and scripts).
/// The stake is the first plain stack of BET with at least N items. Players within 32 blocks see the bet
/// at once and the result when the wheel would have stopped.
fn spin_command(game: &mut Game<'_>, player: &NativeServerPlayer, args: &[&str], ru: bool) {
    let tr = |r: String, e: String| if ru { r } else { e };
    let usage = || tr("/roulette spin <ставка> <сколько> <награда> <сколько>".into(), "/roulette spin <stake> <count> <reward> <count>".into());
    let (Some(bet), Some(bc), Some(target), Some(tc)) = (args.first(), args.get(1), args.get(2), args.get(3)) else {
        return game.native_feedback(Text::literal(usage()).with_color(0xFFFF55));
    };
    let (Ok(bc), Ok(tc)) = (bc.parse::<u32>(), tc.parse::<u32>()) else {
        return game.native_feedback(Text::literal(usage()).with_color(0xFFFF55));
    };
    let (bet, target) = (full_id(bet), full_id(target));
    let slot = game.native_inventory(player.uuid, NativeInventoryKind::Player).ok().and_then(|inv| {
        inv.slots.iter().take(36).position(|st| {
            st.as_ref().is_some_and(|st| *st.item == *bet && st.count >= bc && st.damage == 0 && st.extra.is_none())
        })
    });
    let Some(slot) = slot else {
        return game.native_feedback(Text::literal(tr("Рулетка: нет такой ставки в инвентаре".into(), "Roulette: no such stake in the inventory".into())).with_color(0xFF5555));
    };
    let ask = Ask { slot, bet_count: bc, target_count: tc, bet: bet.clone(), target: target.clone() };
    let (res, t) = {
        let mut guard = lock(&SERVER);
        let s = guard.get_or_insert_with(Server::default);
        (spin_core(game, s, player.uuid, &ask), table(game, s))
    };
    let (win, chance) = match res {
        Ok((w, _, c)) => (w, c),
        Err((r, e)) => {
            return game.native_feedback(Text::literal(format!("{}: {}", tr("Рулетка".into(), "Roulette".into()), if ru { r } else { e })).with_color(0xFF5555));
        }
    };
    let name = |id: &str, ru: bool| t.price(id).map_or_else(|| english(id), |p| p.shown(ru));
    let near: Vec<(u128, bool)> = game
        .native_server_players()
        .iter()
        .filter(|q| {
            q.dimension == player.dimension
                && (0..3).map(|i| (q.position[i] - player.position[i]).powi(2)).sum::<f64>() < 32.0 * 32.0
        })
        .map(|q| (q.uuid, is_ru(game, q.uuid)))
        .collect();
    let pct = (chance * 1000.0).round() / 10.0;
    let mut lines = lock(&LINES);
    for (uuid, ru) in near {
        let bet_line = if ru {
            format!("Рулетка: {} ставит {bc} × {} на {tc} × {} (шанс {pct} %)…", player.name, name(&bet, true), name(&target, true))
        } else {
            format!("Roulette: {} stakes {bc} × {} on {tc} × {} ({pct} % chance)…", player.name, name(&bet, false), name(&target, false))
        };
        tell(game, uuid, &bet_line, 0xFFAA00);
        let (line, color) = match (win, ru) {
            (true, true) => (format!("Рулетка: {} выиграла {tc} × {}!", player.name, name(&target, true)), 0x55FF55),
            (true, false) => (format!("Roulette: {} won {tc} × {}!", player.name, name(&target, false)), 0x55FF55),
            (false, true) => (format!("Рулетка: {} проиграла ставку", player.name), 0xFF5555),
            (false, false) => (format!("Roulette: {} lost the stake", player.name), 0xFF5555),
        };
        lines.push((Instant::now() + Duration::from_secs_f32(SPIN_SECS), vec![uuid], line, color));
    }
}

fn flush_lines(game: &mut Game<'_>) {
    let due: Vec<_> = {
        let mut l = lock(&LINES);
        if l.is_empty() {
            return;
        }
        let now = Instant::now();
        let (due, keep): (Vec<_>, Vec<_>) = std::mem::take(&mut *l).into_iter().partition(|x| x.0 <= now);
        *l = keep;
        due
    };
    for (_, to, line, color) in due {
        for uuid in to {
            tell(game, uuid, &line, color);
        }
    }
}

/// `native_perform_command`: /roulette opens the screen, /roulette give gives the item «Рулетка».
pub fn perform_command(game: &mut Game<'_>, player: &NativeServerPlayer, command: &str, ran: &mut bool) {
    let mut words = command.split_whitespace();
    if words.next() != Some("roulette") {
        return;
    }
    *ran = true;
    let ru = is_ru(game, player.uuid);
    let tr = |r: &'static str, e: &'static str| if ru { r } else { e };
    match words.next() {
        None => open_for(game, player.uuid),
        Some("spin") => {
            let rest: Vec<&str> = words.collect();
            spin_command(game, player, &rest, ru);
        }
        Some("give") => {
            if let Ok(inv) = game.native_inventory(player.uuid, NativeInventoryKind::Player) {
                if inv.slots.iter().flatten().any(|st| is_wheel(game, st)) {
                    open_for(game, player.uuid);
                    return;
                }
            } else {
                return;
            }
            let Some(stack) = wheel_stack(game, ru) else {
                game.native_feedback(Text::literal(tr("Используй /roulette", "Use /roulette")));
                return;
            };
            if game.native_give_stack(player.uuid, stack).is_some() {
                game.native_feedback(Text::literal(tr("Нет места в инвентаре", "No room in the inventory")).with_color(0xFF5555));
            } else {
                game.native_feedback(
                    Text::literal(tr("Рулетка в инвентаре: ПКМ с ней — открыть колесо", "Roulette is in your inventory: right-click with it to open the wheel")).with_color(0xFFAA00),
                );
            }
        }
        _ => game.native_feedback(
            Text::literal(tr("/roulette — открыть Рулетку, /roulette give — получить предмет «Рулетка»", "/roulette opens the Roulette, /roulette give gives the Roulette item"))
                .with_color(0xFFFF55),
        ),
    }
}

fn wheel_stack(game: &Game<'_>, ru: bool) -> Option<ItemStack> {
    let (name, lore) = if ru { ("Рулетка", "ПКМ — открыть колесо") } else { ("Roulette", "Right-click to open the wheel") };
    let fancy = format!(
        r#"{{id:"minecraft:clock",count:1,components:{{"minecraft:custom_name":{{text:"{name}",color:"gold",italic:false}},"minecraft:lore":[{{text:"{lore}",color:"gray",italic:false}}],"minecraft:enchantment_glint_override":true}}}}"#
    );
    let plain = format!(r#"{{id:"minecraft:clock",count:1,components:{{"minecraft:custom_name":"{name}"}}}}"#);
    [fancy, plain]
        .iter()
        .find_map(|snbt| game.native_item_from_snbt(snbt))
        .filter(|s| is_wheel(game, s))
}

fn is_wheel(game: &Game<'_>, stack: &ItemStack) -> bool {
    if &*stack.item != WHEEL_ITEM || stack.extra.is_none() {
        return false;
    }
    let name = game.stack_display_name(stack);
    WHEEL_NAMES.contains(&name.as_str())
}

/// `native_use_item` (server): a right click with «Рулетка» opens the screen.
pub fn use_item(game: &mut Game<'_>, player: u128, stack: &ItemStack, claimed: &mut bool) {
    if &*stack.item != WHEEL_ITEM || stack.extra.is_none() {
        return;
    }
    if !is_wheel(game, stack) {
        return;
    }
    *claimed = true;
    open_for(game, player);
}

/// `native_net_from_client`: a client asks for a spin; it waits for the next tick.
pub fn net_from_client(player: u128, channel: &str, data: &[u8]) {
    if channel != CH_SPIN || data.len() > 512 {
        return;
    }
    let mut q = lock(&QUEUE);
    if q.len() < 256 {
        q.push((player, data.to_vec(), Instant::now()));
    }
}

/// A spin as the client asks for it.
struct Ask {
    slot: usize,
    bet_count: u32,
    target_count: u32,
    bet: String,
    target: String,
}

fn encode_ask(a: &Ask) -> Vec<u8> {
    let mut d = vec![a.slot as u8];
    d.extend_from_slice(&(a.bet_count as u16).to_le_bytes());
    d.extend_from_slice(&(a.target_count as u16).to_le_bytes());
    for s in [&a.bet, &a.target] {
        d.push(s.len().min(255) as u8);
        d.extend_from_slice(&s.as_bytes()[..s.len().min(255)]);
    }
    d
}

fn decode_ask(d: &[u8]) -> Option<Ask> {
    let slot = usize::from(*d.first()?);
    let bet_count = u32::from(u16::from_le_bytes([*d.get(1)?, *d.get(2)?]));
    let target_count = u32::from(u16::from_le_bytes([*d.get(3)?, *d.get(4)?]));
    let mut at = 5;
    let mut read = || {
        let n = usize::from(*d.get(at)?);
        let s = std::str::from_utf8(d.get(at + 1..at + 1 + n)?).ok()?.to_owned();
        at += 1 + n;
        Some(s)
    };
    let bet = read()?;
    let target = read()?;
    Some(Ask { slot, bet_count, target_count, bet, target })
}

/// `native_tick` on the server: the spins asked for, then the rewards whose wheel has stopped.
/// Players who joined or respawned: each gets one «Рулетка» when they have none (tried for 10 s).
static ARRIVED: Mutex<Vec<(u128, Instant)>> = Mutex::new(Vec::new());

/// `native_player_logged_in` / `native_player_respawned`.
pub fn arrived(player: u128) {
    let mut a = lock(&ARRIVED);
    if a.len() < 256 && !a.iter().any(|(u, _)| *u == player) {
        a.push((player, Instant::now()));
    }
}

/// One «Рулетка» for each player who arrived and carries none (nothing while they are dead or logging in).
fn hand_out(game: &mut Game<'_>) {
    let list: Vec<(u128, Instant)> = std::mem::take(&mut *lock(&ARRIVED));
    let mut keep = Vec::new();
    for (uuid, at) in list {
        let Ok(inv) = game.native_inventory(uuid, NativeInventoryKind::Player) else {
            if at.elapsed() < Duration::from_secs(10) {
                keep.push((uuid, at));
            }
            continue;
        };
        if !inv.online {
            continue;
        }
        if inv.slots.iter().flatten().any(|st| is_wheel(game, st)) {
            continue;
        }
        let ru = is_ru(game, uuid);
        if let Some(stack) = wheel_stack(game, ru) {
            let _ = game.native_give_stack(uuid, stack);
        }
    }
    lock(&ARRIVED).extend(keep);
}

pub fn server_tick(game: &mut Game<'_>) {
    flush_lines(game);
    if !lock(&ARRIVED).is_empty() {
        hand_out(game);
    }
    let asks: Vec<(u128, Vec<u8>)> = {
        let mut q = lock(&QUEUE);
        if q.is_empty() && lock(&SERVER).as_ref().is_none_or(|s| s.pending.is_empty()) {
            return;
        }
        q.drain(..).filter(|(_, _, at)| at.elapsed() < Duration::from_secs(5)).map(|(u, d, _)| (u, d)).collect()
    };
    let mut guard = lock(&SERVER);
    let s = guard.get_or_insert_with(Server::default);
    let players = game.native_server_players();
    for (uuid, data) in asks {
        if let Some(ask) = decode_ask(&data) {
            if players.iter().any(|p| p.uuid == uuid) {
                spin(game, s, uuid, &ask);
            }
        }
    }
    deliver(game, s, &players);
}

fn spin(game: &mut Game<'_>, s: &mut Server, uuid: u128, a: &Ask) {
    match spin_core(game, s, uuid, a) {
        Ok((win, roll, chance)) => {
            let mut data = vec![1u8, u8::from(win)];
            data.extend_from_slice(&(roll as f32).to_le_bytes());
            data.extend_from_slice(&(chance as f32).to_le_bytes());
            let _ = game.native_net_send_to_player(uuid, CH_RESULT, &data);
        }
        Err((r, e)) => refuse(game, uuid, &r, &e),
    }
}

/// The roll itself: takes the stake, queues the reward. Ok((won, roll, chance)) or Err((ru, en)).
fn spin_core(game: &mut Game<'_>, s: &mut Server, uuid: u128, a: &Ask) -> Result<(bool, f64, f64), (String, String)> {
    if s.queue_error {
        return Err(("Не прочитана очередь выигрышей".into(), "Reward queue unavailable".into()));
    }
    if s.busy.get(&uuid).is_some_and(|t| t.elapsed().as_secs_f32() < SPIN_SECS + 0.2) {
        return Err(("Колесо ещё крутится".into(), "The wheel is still turning".into()));
    }
    let t = table(game, s);
    let Some(bp) = t.price(&a.bet).map(|p| p.pts) else {
        return Err(("У этого предмета нет цены — его нельзя поставить".into(), "This item has no price: it can't be staked".into()));
    };
    let Some(tp) = t.price(&a.target).map(|p| p.pts) else {
        return Err(("У награды нет цены".into(), "The reward has no price".into()));
    };
    let max = game.native_max_stack_size(&a.target).unwrap_or(64).max(1);
    if a.bet_count == 0 || a.target_count == 0 || a.target_count > max * 36 || a.slot >= 36 {
        return Err(("Неверная ставка".into(), "Wrong stake".into()));
    }
    let Ok(inv) = game.native_inventory(uuid, NativeInventoryKind::Player) else {
        return Err(("Сейчас нельзя".into(), "Not now".into()));
    };
    let Some(stack) = inv.slots.get(a.slot).cloned().flatten() else {
        return Err(("Слот ставки пуст".into(), "The stake slot is empty".into()));
    };
    if *stack.item != *a.bet || stack.count < a.bet_count {
        return Err(("Ставка изменилась".into(), "The stake changed".into()));
    }
    if stack.damage != 0 || stack.extra.is_some() {
        return Err(("Только обычные предметы: без чар, имён и износа".into(), "Plain items only: no enchantments, names or wear".into()));
    }
    let mult = (tp * u64::from(a.target_count)) as f64 / (bp * u64::from(a.bet_count)) as f64;
    if mult < t.min_mult {
        return Err(("Награда должна быть дороже ставки".into(), "The reward must be worth more than the stake".into()));
    }
    if mult > t.max_mult {
        return Err((format!("Слишком большой множитель: не больше x{}", t.max_mult), format!("Multiplier too high: x{} at most", t.max_mult)));
    }
    let chance = (t.edge / mult).min(1.0);
    let rest = (stack.count > a.bet_count).then(|| ItemStack { count: stack.count - a.bet_count, ..stack.clone() });
    if game.native_set_inventory_slot(uuid, NativeInventoryKind::Player, a.slot, Some(&stack), rest).is_err() {
        return Err(("Ставка изменилась".into(), "The stake changed".into()));
    }
    let roll = rand01(&mut s.rng, uuid);
    let win = roll < chance;
    s.busy.insert(uuid, Instant::now());
    if win {
        s.pending.push(Pending {
            uuid,
            item: a.target.clone(),
            count: a.target_count,
            due: Instant::now() + Duration::from_secs_f32(SPIN_SECS + 0.1),
        });
    }
    Ok((win, roll, chance))
}

fn deliver(game: &mut Game<'_>, s: &mut Server, players: &[NativeServerPlayer]) {
    if s.pending.is_empty() {
        return;
    }
    let now = Instant::now();
    s.busy.retain(|_, t| t.elapsed() < Duration::from_secs(10));
    let mut keep = Vec::new();
    for pd in std::mem::take(&mut s.pending) {
        if pd.due > now {
            keep.push(pd);
            continue;
        }
        let Some(max) = game.native_max_stack_size(&pd.item).filter(|n| *n > 0) else {
            keep.push(Pending { due: now + Duration::from_secs(30), ..pd });
            continue;
        };
        let mut left = pd.count;
        match players.iter().find(|p| p.uuid == pd.uuid) {
            Some(p) if p.health > 0.0 => {
                while left > 0 {
                    let n = left.min(max);
                    left -= n;
                    if let Some(back) = game.native_give_stack(p.uuid, ItemStack::new(&pd.item, n)) {
                        if !drop_at(game, p, &pd.item, back.count) {
                            left += back.count;
                            break;
                        }
                    }
                }
                if left < pd.count {
                    let ru = is_ru(game, p.uuid);
                    let name = table(game, s).price(&pd.item).map_or_else(|| english(&pd.item), |p| p.shown(ru));
                    let line = if ru {
                        format!("Рулетка: выигрыш — {} × {name}", pd.count - left)
                    } else {
                        format!("Roulette: you won {} × {name}", pd.count - left)
                    };
                    tell(game, p.uuid, &line, 0x55FF55);
                }
            }
            Some(_) => {}
            None => {}
        }
        if left > 0 {
            keep.push(Pending { count: left, due: now + Duration::from_secs(2), ..pd });
        }
    }
    s.pending = keep;
}

/// What did not fit, on the ground at the player's feet. False when it could not be dropped.
fn drop_at(game: &mut Game<'_>, p: &NativeServerPlayer, item: &str, count: u32) -> bool {
    game.native_drop(p.uuid, ItemStack::new(item, count))
}

const REWARDS: &str = "pending_rewards.txt";

// Read only a complete queue belonging to this world. A malformed file stays
// untouched and disables new spins until the operator repairs it.
fn read_queue(h: &mut dyn mod_api::ServerHost) -> Option<Vec<Pending>> {
    let path = mod_api::ConfigPath::new(REWARDS).ok()?;
    let data = h.world_data_files();
    if data.stat(&path).ok()?.is_none() {
        return Some(Vec::new());
    }
    let bytes = data.read(&path).ok()?;
    let mut list = Vec::new();
    for row in std::str::from_utf8(&bytes).ok()?.lines() {
        let mut fields = row.split_ascii_whitespace();
        let uuid = u128::from_str_radix(fields.next()?, 16).ok()?;
        let item = fields.next()?;
        let count = fields.next()?.parse::<u32>().ok()?;
        if fields.next().is_some() || !(1..=3564).contains(&count) || restricted(item)
            || mod_api::Identifier::parse(item).is_err() {
            return None;
        }
        list.push(Pending { uuid, item: item.to_owned(), count, due: Instant::now() });
    }
    // Consume this clean-shutdown snapshot before it can be paid out twice.
    if !list.is_empty() { data.write(&path, b"").ok()?; }
    Some(list)
}

pub fn restore(h: &mut dyn mod_api::ServerHost) {
    let pending = read_queue(h);
    let server = Server {
        queue_error: pending.is_none(),
        pending: pending.unwrap_or_default(),
        ..Server::default()
    };
    *lock(&SERVER) = Some(server);
}

pub fn save(h: &mut dyn mod_api::ServerHost) {
    let mut text = String::new();
    {
        let guard = lock(&SERVER);
        let Some(s) = guard.as_ref() else { return };
        if s.queue_error || s.pending.is_empty() { return; }
        for p in &s.pending {
            text.push_str(&format!("{:032x} {} {}\n", p.uuid, p.item, p.count));
        }
    }
    if let Ok(path) = mod_api::ConfigPath::new(REWARDS) {
        if h.world_data_files().write(&path, text.as_bytes()).is_err() {
            eprintln!("Kotost Roulette failed to save pending rewards");
        }
    }
}

pub fn reset_server() {
    *lock(&SERVER) = None;
    lock(&QUEUE).clear();
    lock(&ARRIVED).clear();
    lock(&LINES).clear();
    *lock(&crate::compat::LANGS) = None;
}

// ===================================================================================================
// Client: the screen
// ===================================================================================================

const W: f32 = 302.0;
const H: f32 = 250.0;
const SLOT: f32 = 18.0;
/// The top block: two item panels and the ring between them.
const TOP_Y: f32 = 20.0;
const TOP_H: f32 = 96.0;
const PANEL_W: f32 = 90.0;
const LEFT: [f32; 4] = [6.0, TOP_Y, PANEL_W, TOP_H];
const RIGHT: [f32; 4] = [W - 6.0 - PANEL_W, TOP_Y, PANEL_W, TOP_H];
/// The ring: its centre and radii.
const WX: f32 = W / 2.0;
const WY: f32 = TOP_Y + TOP_H / 2.0;
const WR: f32 = 40.0;
const WI: f32 = 30.0;
/// The button row: the spin button, then x2 x4 x5 x8 x10 and 30 % 50 % 70 %.
const SPIN_BTN: [f32; 4] = [6.0, 121.0, 84.0, 18.0];
const CHANCES: [f64; 3] = [0.3, 0.5, 0.7];
const NBTN: usize = 8;
/// The inventory: three rows of the main inventory, then the hotbar.
const INV_X: f32 = (W - 9.0 * SLOT) / 2.0;
const INV_Y: f32 = 152.0;
/// The search over the right side.
const SEARCH: [f32; 4] = [146.0, 18.0, 150.0, 226.0];
const ROW: f32 = 18.0;
const ROWS: usize = 11;

struct Spin {
    start: Instant,
    from: f32,
    to: f32,
    win: bool,
    chance: f32,
    /// The stake and the reward as they were when it began.
    stake: (String, u32),
    reward: (String, u32),
    ticks: i32,
    over: bool,
}

#[derive(Default)]
struct Client {
    table: Table,
    /// The table's parts come before `open`.
    incoming: Vec<Price>,
    /// The staked slot (0..36), its item and how many of it.
    bet: Option<(usize, String, u32)>,
    target: Option<(String, u32)>,
    /// The button (x2.. or 30 %..) the reward was picked with; it is picked again for a new stake.
    mode: Option<usize>,
    search: Option<(String, usize)>,
    /// An inventory slot pressed and not yet let go (slot, mouse button): dropped on the stake panel it is staked.
    drag: Option<(usize, i32)>,
    spin: Option<Spin>,
    /// Where the needle rests, in turns.
    rot: f32,
    outcome: Option<(bool, String)>,
    hint: Option<(String, Instant)>,
    waiting: Option<Instant>,
    outbox: Vec<Vec<u8>>,
    sounds: Vec<(&'static str, f32, f32)>,
}

static CLIENT: Mutex<Option<Client>> = Mutex::new(None);

fn mine(game: &Game<'_>, screen: &NativeScreenView<'_>) -> bool {
    screen.id == "mod" && game.native_mod_screen() == Some(MOD)
}

fn origin(w: f32, h: f32) -> (f32, f32) {
    (((w - W) / 2.0).floor(), ((h - H) / 2.0).floor().max(0.0))
}

/// The GUI's size in GUI pixels, as the last frame of the screen drew it.
static GUI_SIZE: Mutex<Option<[f32; 2]>> = Mutex::new(None);

fn gui_origin(_game: &Game<'_>) -> Option<(f32, f32)> {
    let [w, h] = (*lock(&GUI_SIZE))?;
    Some(origin(w, h))
}

fn inside(p: [f32; 2], r: [f32; 4]) -> bool {
    p[0] >= r[0] && p[0] < r[0] + r[2] && p[1] >= r[1] && p[1] < r[1] + r[3]
}

fn slot_rect(i: usize) -> [f32; 4] {
    let (col, y) = if i < 9 { (i, INV_Y + 3.0 * SLOT + 4.0) } else { ((i - 9) % 9, INV_Y + ((i - 9) / 9) as f32 * SLOT) };
    [INV_X + col as f32 * SLOT, y, SLOT, SLOT]
}

fn btn_rect(i: usize) -> [f32; 4] {
    [96.0 + i as f32 * 25.0, 121.0, 23.0, 18.0]
}

/// The panel's item box, and its quantity widgets: minus, plus, the slider.
fn item_box(p: [f32; 4]) -> [f32; 4] {
    [p[0] + p[2] / 2.0 - 10.0, p[1] + 8.0, 20.0, 20.0]
}

fn qty_boxes(p: [f32; 4]) -> ([f32; 4], [f32; 4], [f32; 4]) {
    (
        [p[0] + 6.0, p[1] + 55.0, 14.0, 14.0],
        [p[0] + p[2] - 20.0, p[1] + 55.0, 14.0, 14.0],
        [p[0] + 8.0, p[1] + 76.0, p[2] - 16.0, 6.0],
    )
}

fn inv<'a>(game: &'a Game<'_>, i: usize) -> Option<&'a ItemStack> {
    game.inventory.get(i).and_then(Option::as_ref).filter(|s| s.count > 0 && &*s.item != "minecraft:air")
}

fn points(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

fn percent(p: f64) -> String {
    let v = p * 100.0;
    let s = if v >= 10.0 { format!("{v:.1}") } else if v >= 1.0 { format!("{v:.2}") } else { format!("{v:.3}") };
    if ru() { format!("{}%", s.replace('.', ",")) } else { format!("{s}%") }
}

impl Client {
    fn hint(&mut self, s: &str) {
        self.hint = Some((s.to_owned(), Instant::now()));
    }

    fn busy(&self) -> bool {
        self.waiting.is_some_and(|t| t.elapsed() < Duration::from_secs(3)) || self.spin.as_ref().is_some_and(|s| !s.over)
    }

    /// The stake's points, when it is a priced item still in its slot.
    fn bet_value(&self, game: &Game<'_>) -> Option<u64> {
        let (slot, id, n) = self.bet.as_ref()?;
        let s = inv(game, *slot).filter(|s| *s.item == **id)?;
        Some(self.table.price(id)?.pts * u64::from((*n).min(s.count)))
    }

    fn target_value(&self) -> Option<u64> {
        let (id, n) = self.target.as_ref()?;
        Some(self.table.price(id)?.pts * u64::from(*n))
    }

    fn mult_now(&self, game: &Game<'_>) -> Option<f64> {
        Some(self.target_value()? as f64 / self.bet_value(game)? as f64)
    }

    /// How many of the stake or the reward there can be at most.
    fn max_of(&self, game: &Game<'_>, is_bet: bool) -> u32 {
        if is_bet {
            self.bet.as_ref().and_then(|(slot, id, _)| inv(game, *slot).filter(|s| *s.item == **id)).map_or(1, |s| s.count)
        } else {
            self.target.as_ref().map_or(1, |(id, _)| game.native_max_stack_size(id).unwrap_or(64).max(1) * 36)
        }
    }

    fn qty_of(&self, is_bet: bool) -> Option<u32> {
        if is_bet { self.bet.as_ref().map(|b| b.2) } else { self.target.as_ref().map(|t| t.1) }
    }

    fn set_qty(&mut self, game: &Game<'_>, is_bet: bool, n: i64) {
        let n = n.clamp(1, i64::from(self.max_of(game, is_bet))) as u32;
        if is_bet {
            if let Some(b) = &mut self.bet {
                b.2 = n;
            }
            self.repick(game);
        } else {
            if let Some(t) = &mut self.target {
                t.1 = n;
            }
            self.mode = None;
        }
        self.outcome = None;
    }

    /// The button `m`'s reward: the table's item (and count) whose points come nearest the stake's times the
    /// multiplier (x`n`, or the chance's `edge / p`); within 2 %, the fewest of the dearest.
    fn pick_btn(&mut self, game: &Game<'_>, m: usize) {
        let Some(v) = self.bet_value(game) else {
            return self.hint(tr("Сначала поставь предмет из инвентаря", "Stake an item from your inventory first"));
        };
        let n = if m < MULTS.len() { f64::from(MULTS[m]) } else { self.table.edge / CHANCES[m - MULTS.len()] };
        let want = v as f64 * n;
        let mut best: Option<(f64, u32, &Price)> = None;
        for p in &self.table.prices {
            let max = game.native_max_stack_size(&p.id).unwrap_or(64).max(1);
            let c = (want / p.pts as f64).round().clamp(1.0, f64::from(max)) as u32;
            let got = (p.pts * u64::from(c)) as f64;
            if !(self.table.min_mult..=self.table.max_mult).contains(&(got / v as f64)) {
                continue;
            }
            let err = ((got - want) / want).abs();
            let better = match best {
                None => true,
                Some((e, bc, _)) => {
                    let (a, b) = (err <= 0.02, e <= 0.02);
                    if a && b { c < bc || (c == bc && err < e) } else { err < e }
                }
            };
            if better {
                best = Some((err, c, p));
            }
        }
        match best.map(|(_, c, p)| (c, p.id.clone())) {
            Some((c, id)) => {
                self.target = Some((id, c));
                self.mode = Some(m);
                self.outcome = None;
            }
            None => self.hint(tr("Нет подходящей награды", "No fitting reward")),
        }
    }

    fn repick(&mut self, game: &Game<'_>) {
        if let Some(m) = self.mode {
            self.pick_btn(game, m);
        }
    }

    fn stake(&mut self, game: &Game<'_>, slot: usize, one: bool) {
        let Some(s) = inv(game, slot) else { return };
        if self.table.price(&s.item).is_none() {
            return self.hint(tr("У этого предмета нет цены — его нельзя поставить", "This item has no price: it can't be staked"));
        }
        if s.damage != 0 || s.extra.is_some() {
            return self.hint(tr("Только обычные предметы: без чар, имён и износа", "Plain items only: no enchantments, names or wear"));
        }
        let n = if one { 1 } else { s.count };
        self.bet = Some((slot, s.item.to_string(), n));
        self.outcome = None;
        self.repick(game);
    }

    fn ask(&mut self, game: &Game<'_>) {
        if self.busy() {
            return;
        }
        let (Some((slot, bet, n)), Some((target, tn))) = (self.bet.clone(), self.target.clone()) else {
            return self.hint(tr("Нужны ставка и награда", "Pick a stake and a reward"));
        };
        let Some(s) = inv(game, slot).filter(|s| *s.item == *bet) else {
            self.bet = None;
            return self.hint(tr("Ставка изменилась", "The stake changed"));
        };
        let n = n.min(s.count);
        let Some(m) = self.mult_now(game) else { return };
        if m < self.table.min_mult {
            return self.hint(tr("Награда должна быть дороже ставки", "The reward must be worth more than the stake"));
        }
        if m > self.table.max_mult {
            return self.hint(&if ru() {
                format!("Слишком большой множитель: не больше x{}", self.table.max_mult)
            } else {
                format!("Multiplier too high: x{} at most", self.table.max_mult)
            });
        }
        self.outbox.push(encode_ask(&Ask { slot, bet_count: n, target_count: tn, bet, target }));
        self.waiting = Some(Instant::now());
        self.outcome = None;
    }

    fn matches(&self, query: &str) -> Vec<&Price> {
        let q = query.to_lowercase();
        self.table
            .prices
            .iter()
            .filter(|p| q.is_empty() || p.name.to_lowercase().contains(&q) || p.id.contains(&q) || english(&p.id).to_lowercase().contains(&q))
            .collect()
    }

    /// A reward picked in the search: as few as make it dearer than the stake.
    fn choose(&mut self, game: &Game<'_>, id: &str) {
        let Some(p) = self.table.price(id) else { return };
        let max = game.native_max_stack_size(id).unwrap_or(64).max(1);
        let c = match self.bet_value(game) {
            Some(v) => {
                let n = ((v as f64 * self.table.min_mult / p.pts as f64).ceil() as u32).max(1);
                if n > max * 36 || p.pts as f64 * n as f64 > v as f64 * self.table.max_mult {
                    return self.hint(tr("Измени размер ставки", "Change the stake size"));
                }
                n
            },
            None => 1,
        };
        self.target = Some((p.id.clone(), c));
        self.mode = None;
        self.search = None;
        self.outcome = None;
    }
}

// --- drawing ---------------------------------------------------------------------------------------

const PANEL_BG: u32 = 0xFF121823;
const PANEL_EDGE: u32 = 0xFF3A4558;
const CELL: u32 = 0xFF0C1018;
const CELL_EDGE: u32 = 0xFF2A3342;
const GOLD: u32 = 0xFFFFD54F;

fn fill(game: &Game<'_>, b: &mut dyn DrawContext, r: [f32; 4], argb: u32) {
    game.native_fill(b, r, argb);
}

fn frame(game: &Game<'_>, b: &mut dyn DrawContext, r: [f32; 4], face: u32, edge: u32) {
    fill(game, b, r, edge);
    fill(game, b, [r[0] + 1.0, r[1] + 1.0, r[2] - 2.0, r[3] - 2.0], face);
}

fn text(game: &Game<'_>, b: &mut dyn DrawContext, s: &str, x: f32, y: f32, rgb: u32) {
    game.native_text(b, s, [x, y], rgb, true);
}

fn centered(game: &Game<'_>, b: &mut dyn DrawContext, s: &str, cx: f32, y: f32, rgb: u32) {
    let w = game.native_text_width(s);
    text(game, b, s, (cx - w / 2.0).round(), y, rgb);
}

/// Text centred and scaled `k` times about its top-centre.
fn big(game: &Game<'_>, b: &mut dyn DrawContext, s: &str, cx: f32, y: f32, rgb: u32, k: f32) {
    let w = game.native_text_width(s);
    let x = (cx - w / 2.0).round();
    let _ = b.gui_paint(&[
        mod_api::GuiDraw::Push(vec![PoseOp::Translate(cx, y), PoseOp::Scale(k, k), PoseOp::Translate(-cx, -y)]),
        mod_api::GuiDraw::Text { text: Text::literal(s), x: x as i32, y: y as i32, color: 0xFF00_0000 | (rgb & 0xFF_FFFF), shadow: true },
        mod_api::GuiDraw::Pop,
    ]);
}

/// An item's icon and its count, as a slot shows them.
fn icon(game: &Game<'_>, b: &mut dyn DrawContext, id: &str, n: u32, x: f32, y: f32) {
    let _ = game.native_item(b, id, [x, y], 16.0);
    if n > 1 {
        let s = n.to_string();
        let w = game.native_text_width(&s);
        text(game, b, &s, x + 17.0 - w, y + 9.0, 0xFFFFFF);
    }
}

fn wrap(game: &Game<'_>, s: &str, w: f32) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for word in s.split(' ') {
        let t = if cur.is_empty() { word.to_owned() } else { format!("{cur} {word}") };
        if cur.is_empty() || game.native_text_width(&t) <= w {
            cur = t;
        } else {
            out.push(std::mem::replace(&mut cur, word.to_owned()));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn mix(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let ch = |s: u32| (a >> s & 0xFF, b >> s & 0xFF);
    let m = |s: u32| {
        let (x, y) = ch(s);
        (x as f32 + (y as f32 - x as f32) * t).round() as u32
    };
    m(24) << 24 | m(16) << 16 | m(8) << 8 | m(0)
}

/// A line of width `w` from `p0` to `p1`.
fn bar(game: &Game<'_>, b: &mut dyn DrawContext, p0: [f32; 2], p1: [f32; 2], w: f32, argb: u32) {
    let d = [p1[0] - p0[0], p1[1] - p0[1]];
    let l = (d[0] * d[0] + d[1] * d[1]).sqrt().max(1e-3);
    let n = [-d[1] / l * w / 2.0, d[0] / l * w / 2.0];
    game.native_quad(
        b,
        [[p0[0] + n[0], p0[1] + n[1]], [p1[0] + n[0], p1[1] + n[1]], [p1[0] - n[0], p1[1] - n[1]], [p0[0] - n[0], p0[1] - n[1]]],
        argb,
    );
}

/// A faint honeycomb over a panel, as a backdrop.
fn hexes(game: &Game<'_>, b: &mut dyn DrawContext, r: [f32; 4]) {
    let s = 7.0f32;
    let (dx, dy) = (1.5 * s, 1.732_050_8 * s);
    let ok = |p: [f32; 2]| p[0] >= r[0] + 2.0 && p[0] <= r[0] + r[2] - 2.0 && p[1] >= r[1] + 2.0 && p[1] <= r[1] + r[3] - 2.0;
    let cols = (r[2] / dx) as i32 + 2;
    let rows = (r[3] / dy) as i32 + 2;
    for i in 0..cols {
        for j in 0..rows {
            let cx = r[0] + i as f32 * dx;
            let cy = r[1] + j as f32 * dy + if i % 2 == 1 { dy / 2.0 } else { 0.0 };
            let v: Vec<[f32; 2]> = (0..6)
                .map(|k| {
                    let a = std::f32::consts::FRAC_PI_3 * k as f32;
                    [cx + s * a.cos(), cy + s * a.sin()]
                })
                .collect();
            for k in 0..6 {
                if ok(v[k]) && ok(v[(k + 1) % 6]) {
                    bar(game, b, v[k], v[(k + 1) % 6], 0.7, 0x2EA88A4A);
                }
            }
        }
    }
}

/// A piece of the ring about `c` between radii `r0` and `r1`, from turn `f0` to `f1` (clockwise from the top).
fn piece(game: &Game<'_>, b: &mut dyn DrawContext, c: [f32; 2], f: [f32; 2], r: [f32; 2], argb: u32) {
    use std::f32::consts::TAU;
    let p = |f: f32, r: f32| [c[0] + r * (f * TAU).sin(), c[1] - r * (f * TAU).cos()];
    game.native_quad(b, [p(f[0], r[0]), p(f[0], r[1]), p(f[1], r[1]), p(f[1], r[0])], argb);
}

fn arc(game: &Game<'_>, b: &mut dyn DrawContext, c: [f32; 2], f: [f32; 2], r: [f32; 2], colour: impl Fn(f32) -> u32) {
    let step = 1.0 / 64.0;
    let mut at = f[0];
    while at < f[1] - 1e-5 {
        let e = (at + step).min(f[1]);
        piece(game, b, c, [at, e + 0.0015], r, colour(at));
        at = e;
    }
}

/// The ring: a track, the winning arc (gold to orange) over `[0, chance)`, ticks, and the needle at `needle`.
fn ring(game: &Game<'_>, b: &mut dyn DrawContext, c: [f32; 2], chance: f32, needle: f32) {
    use std::f32::consts::TAU;
    arc(game, b, c, [0.0, 1.0], [WI - 1.5, WR + 1.5], |_| 0xFF0A0E15);
    arc(game, b, c, [0.0, 1.0], [WI, WR], |_| 0xFF1F2733);
    let chance = chance.clamp(0.0, 1.0);
    if chance > 0.0 {
        arc(game, b, c, [0.0, chance], [WI, WR], |f| mix(0xFFFFD54F, 0xFFF28C1A, f / chance));
    }
    let spoke = |game: &Game<'_>, b: &mut dyn DrawContext, f: f32, r0: f32, r1: f32, w: f32, argb: u32| {
        let (s, co) = ((f * TAU).sin(), (f * TAU).cos());
        bar(game, b, [c[0] + r0 * s, c[1] - r0 * co], [c[0] + r1 * s, c[1] - r1 * co], w, argb);
    };
    for k in 0..40 {
        let major = k % 5 == 0;
        spoke(game, b, k as f32 / 40.0, WR + 3.0, WR + if major { 9.0 } else { 6.0 }, 1.0, if major { 0xFF8A94A6 } else { 0xFF4A5568 });
    }
    spoke(game, b, needle, WI + 2.0, WR + 2.0, 1.6, 0xFFF4F4F4);
    // The head: a gold wedge past the ring, its point toward the centre.
    let (s, co) = ((needle * TAU).sin(), (needle * TAU).cos());
    let at = |r: f32, side: f32| [c[0] + r * s + side * co, c[1] - r * co + side * s];
    game.native_quad(b, [at(WR + 1.0, 0.0), at(WR + 9.0, -3.5), at(WR + 9.0, 3.5), at(WR + 1.0, 0.0)], GOLD);
}

fn button(game: &Game<'_>, b: &mut dyn DrawContext, r: [f32; 4], label: &str, hot: bool, on: bool, off: bool, ink: u32) {
    let face = if off { 0xFF161C28 } else if on { 0xFF2A3A52 } else if hot { 0xFF2E394B } else { 0xFF1E2636 };
    frame(game, b, r, face, if on { GOLD } else { CELL_EDGE });
    centered(game, b, label, r[0] + r[2] / 2.0, r[1] + (r[3] - 8.0) / 2.0, if off { 0x59627A } else { ink });
}

fn ease(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

impl Spin {
    fn t(&self) -> f32 {
        self.start.elapsed().as_secs_f32() / SPIN_SECS
    }
    fn rot(&self) -> f32 {
        self.from + (self.to - self.from) * ease(self.t())
    }
}

/// One item panel: the backdrop, its item box, and under it the value and quantity widgets (or a prompt).
fn side(
    game: &Game<'_>,
    b: &mut dyn DrawContext,
    o: (f32, f32),
    m: [f32; 2],
    p: [f32; 4],
    what: &Option<(String, u32)>,
    max: u32,
    table: &Table,
    prompt: (&str, &str),
    busy: bool,
) {
    let at = |r: [f32; 4]| [o.0 + r[0], o.1 + r[1], r[2], r[3]];
    let pr = at(p);
    frame(game, b, pr, 0xFF141B27, 0xFF2C3646);
    hexes(game, b, pr);
    let bx = at(item_box(p));
    frame(game, b, bx, if inside(m, bx) && !busy { 0xFF1C2535 } else { CELL }, CELL_EDGE);
    let cx = pr[0] + pr[2] / 2.0;
    match what {
        Some((id, n)) => {
            icon(game, b, id, 1, bx[0] + 2.0, bx[1] + 2.0);
            let v = table.price(id).map_or(0, |pc| pc.pts * u64::from(*n));
            centered(game, b, &format!("{} {}", tr("Ценность:", "Value:"), points(v)), cx, pr[1] + 33.0, 0xE7E9EE);
            centered(game, b, tr("Количество", "Amount"), cx, pr[1] + 44.0, 0xA7AFBF);
            let (mi, pl, sl) = qty_boxes(p);
            for (r, s) in [(mi, "−"), (pl, "+")] {
                let r = at(r);
                frame(game, b, r, if inside(m, r) && !busy { 0xFF2E394B } else { 0xFF1A2231 }, CELL_EDGE);
                centered(game, b, s, r[0] + r[2] / 2.0, r[1] + 3.0, 0xFFFFFF);
            }
            centered(game, b, &n.to_string(), cx, pr[1] + 58.0, GOLD);
            let sl = at(sl);
            fill(game, b, sl, 0xFF1F2733);
            let frac = if max > 1 { (*n as f32 - 1.0) / (max as f32 - 1.0) } else { 1.0 };
            fill(game, b, [sl[0], sl[1], (sl[2] * frac).max(3.0), sl[3]], GOLD);
        }
        None => {
            let mut y = pr[1] + 33.0;
            for line in wrap(game, prompt.0, pr[2] - 8.0) {
                centered(game, b, &line, cx, y, 0xE7E9EE);
                y += 10.0;
            }
            y += 3.0;
            for line in wrap(game, prompt.1, pr[2] - 8.0) {
                centered(game, b, &line, cx, y, 0x6F7A90);
                y += 10.0;
            }
        }
    }
}

/// `native_screen_render_post`: the screen.
pub fn render(game: &Game<'_>, b: &mut dyn DrawContext, screen: &NativeScreenView<'_>) {
    if !mine(game, screen) {
        return;
    }
    let guard = lock(&CLIENT);
    let Some(c) = guard.as_ref() else { return };
    let [bw, bh] = b.size();
    *lock(&GUI_SIZE) = Some([bw, bh]);
    let (ox, oy) = origin(bw, bh);
    let m = screen.mouse;
    let at = |r: [f32; 4]| [ox + r[0], oy + r[1], r[2], r[3]];
    let hot = |r: [f32; 4]| inside(m, at(r));
    let busy = c.busy();
    // The window.
    fill(game, b, [0.0, 0.0, bw, bh], 0x80000000);
    frame(game, b, [ox, oy, W, H], PANEL_BG, PANEL_EDGE);
    big(game, b, tr("РУЛЕТКА", "ROULETTE"), ox + W / 2.0, oy + 5.0, 0xFFFFFF, 1.7);
    // The stake and the reward panels.
    let spinning = c.spin.as_ref().filter(|s| !s.over);
    let stake = spinning.map(|s| s.stake.clone()).or_else(|| {
        let (slot, id, n) = c.bet.as_ref()?;
        let s = inv(game, *slot).filter(|s| *s.item == **id)?;
        Some((id.clone(), (*n).min(s.count)))
    });
    let reward = spinning.map(|s| s.reward.clone()).or_else(|| c.target.clone());
    let (bmax, tmax) = (c.max_of(game, true), c.max_of(game, false));
    side(
        game,
        b,
        (ox, oy),
        m,
        LEFT,
        &stake,
        bmax,
        &c.table,
        (tr("Выбери предмет для ставки", "Pick an item to stake"), tr("Перетащи из инвентаря", "Drag it from your inventory")),
        busy,
    );
    side(
        game,
        b,
        (ox, oy),
        m,
        RIGHT,
        &reward,
        tmax,
        &c.table,
        (tr("Выбери желаемый предмет", "Pick the item you want"), tr("Нажми, чтобы открыть каталог", "Click to open the catalog")),
        busy,
    );
    // The ring, and in it the chance and what became of the spin.
    let (chance, needle) = match c.spin.as_ref() {
        Some(s) => (s.chance, if s.over { s.to.fract() } else { s.rot().fract() }),
        None => (c.mult_now(game).map_or(0.0, |x| (c.table.edge / x).min(1.0) as f32), c.rot),
    };
    let wc = [ox + WX, oy + WY];
    ring(game, b, wc, chance, needle);
    let col = if chance >= 0.5 { 0x55FF55 } else if chance >= 0.25 { 0xFFFF55 } else if chance > 0.0 { 0xFF8855 } else { 0xFF5555 };
    big(game, b, &percent(f64::from(chance)), wc[0], wc[1] - 13.0, col, 1.35);
    match &c.outcome {
        Some((true, _)) => big(game, b, tr("УСПЕХ!", "SUCCESS!"), wc[0], wc[1] + 5.0, 0x55FF55, 1.0),
        Some((false, _)) => big(game, b, tr("ПРОВАЛ", "FAILED"), wc[0], wc[1] + 5.0, 0xFF5555, 1.0),
        None => centered(game, b, tr("шанс", "chance"), wc[0], wc[1] + 5.0, 0x8A94A6),
    }
    // The buttons.
    let ready = c.mult_now(game).is_some_and(|x| x >= c.table.min_mult && x <= c.table.max_mult) && !busy;
    let sr = at(SPIN_BTN);
    let sface = if !ready { 0xFF1B2230 } else if hot(SPIN_BTN) { 0xFFE0A82A } else { 0xFFC8941A };
    frame(game, b, sr, sface, if ready { 0xFF6B4A0A } else { CELL_EDGE });
    let label = if c.waiting.is_some() { "..." } else if busy { tr("Крутится...", "Spinning...") } else { tr("Крутить", "Spin") };
    centered(game, b, label, sr[0] + sr[2] / 2.0, sr[1] + 5.0, if ready { 0xFFFFFF } else { 0x59627A });
    for i in 0..NBTN {
        let r = btn_rect(i);
        let (label, ink) = if i < MULTS.len() {
            (format!("x{}", MULTS[i]), 0xFFFFFF)
        } else {
            let p = CHANCES[i - MULTS.len()];
            (format!("{}%", (p * 100.0) as u32), [0xFF5555, 0xFFFF55, 0x55FF55][i - MULTS.len()])
        };
        button(game, b, at(r), &label, hot(r), c.mode == Some(i), busy || c.bet.is_none(), ink);
    }
    // The inventory.
    text(game, b, tr("Инвентарь", "Inventory"), ox + INV_X, oy + INV_Y - 11.0, 0xA7AFBF);
    let mut under: Option<(String, u32)> = None;
    for i in 0..36 {
        let r = slot_rect(i);
        let staked = c.bet.as_ref().is_some_and(|(s, _, _)| *s == i);
        let dragged = c.drag.is_some_and(|(s, _)| s == i);
        let face = if hot(r) { 0xFF2A3342 } else { CELL };
        frame(game, b, at(r), face, if staked { GOLD } else { CELL_EDGE });
        if let Some(s) = inv(game, i) {
            if !dragged {
                let _ = game.native_item_stack(b, s, [ox + r[0] + 1.0, oy + r[1] + 1.0], 16.0);
                if s.count > 1 {
                    let n = s.count.to_string();
                    let w = game.native_text_width(&n);
                    text(game, b, &n, ox + r[0] + 18.0 - w, oy + r[1] + 10.0, 0xFFFFFF);
                }
            }
            if hot(r) && c.search.is_none() && c.drag.is_none() {
                under = Some(match c.table.price(&s.item) {
                    Some(p) => (format!("{} — {} {}", p.shown(ru()), points(p.pts), tr("очк. за шт.", "pts each")), 0xFFE082),
                    None => (tr("Нет цены — нельзя поставить", "No price: can't be staked").into(), 0xFF7777),
                });
            }
        }
    }
    // The line under the inventory: what is under the pointer, a hint, the outcome, or what to do next.
    let line = under.or(match (&c.outcome, &c.hint) {
        (_, Some((h, at))) if at.elapsed() < Duration::from_secs(4) => Some((h.clone(), 0xFF8855)),
        (Some((true, s)), _) => Some((s.clone(), 0x55FF55)),
        (Some((false, s)), _) => Some((s.clone(), 0xFF5555)),
        _ if c.bet.is_none() => Some((tr("Перетащи предмет из инвентаря на панель слева (ПКМ — 1 шт.)", "Drag an item onto the left panel (right drag: one)").into(), 0x8A94A6)),
        _ if c.target.is_none() => Some((tr("Выбери награду: x2…x10, шанс или каталог справа", "Pick a reward: x2…x10, a chance, or the catalog").into(), 0x8A94A6)),
        _ => None,
    });
    if let Some((s, rgb)) = line {
        centered(game, b, &s, ox + W / 2.0, oy + H - 14.0, rgb);
    }
    // The search.
    if let Some((q, scroll)) = &c.search {
        let r = at(SEARCH);
        frame(game, b, r, 0xF0101620, GOLD);
        frame(game, b, [r[0] + 3.0, r[1] + 3.0, r[2] - 6.0, 12.0], 0xFF05070B, CELL_EDGE);
        let ms = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_millis());
        let caret = if (ms / 500) % 2 == 0 { "_" } else { "" };
        let shown = if q.is_empty() { format!("{}{caret}", tr("Поиск…", "Search…")) } else { format!("{q}{caret}") };
        text(game, b, &shown, r[0] + 6.0, r[1] + 5.0, if q.is_empty() { 0x6F7A90 } else { 0xFFFFFF });
        let list = c.matches(q);
        let v = c.bet_value(game);
        for (k, p) in list.iter().skip(*scroll).take(ROWS).enumerate() {
            let y = r[1] + 18.0 + k as f32 * ROW;
            let row = [r[0] + 2.0, y, r[2] - 4.0, ROW];
            let dear = v.is_none_or(|v| {
                let cap = game.native_max_stack_size(&p.id).unwrap_or(0) * 36;
                let need = (v as f64 * c.table.min_mult / p.pts as f64).ceil().max(1.0);
                need <= cap as f64 && need * p.pts as f64 <= v as f64 * c.table.max_mult
            });
            if inside(m, row) {
                fill(game, b, row, 0x30FFFFFF);
            }
            let _ = game.native_item(b, &p.id, [row[0] + 1.0, y + 1.0], 16.0);
            let mut name = p.shown(ru());
            while game.native_text_width(&name) > r[2] - 62.0 && name.chars().count() > 3 {
                name.pop();
            }
            text(game, b, &name, row[0] + 20.0, y + 5.0, if dear { 0xFFFFFF } else { 0x6F7A90 });
            let pts = points(p.pts);
            let w = game.native_text_width(&pts);
            text(game, b, &pts, row[0] + row[2] - w - 2.0, y + 5.0, 0xFFE082);
        }
        if list.is_empty() {
            centered(game, b, tr("Ничего нет", "Nothing found"), r[0] + r[2] / 2.0, r[1] + 24.0, 0x6F7A90);
        }
    }
    // A stack being dragged, under the pointer.
    if let Some((slot, _)) = c.drag {
        if let Some(s) = inv(game, slot) {
            let _ = game.native_item_stack(b, s, [m[0] - 8.0, m[1] - 8.0], 16.0);
        }
    }
}

fn qty_click(c: &mut Client, game: &Game<'_>, is_bet: bool, panel: [f32; 4], m: [f32; 2], button: i32) -> bool {
    if c.qty_of(is_bet).is_none() {
        return false;
    }
    let (mi, pl, sl) = qty_boxes(panel);
    let step = if button == 1 { 10 } else { 1 };
    let n = i64::from(c.qty_of(is_bet).unwrap_or(1));
    if inside(m, mi) {
        c.set_qty(game, is_bet, n - step);
    } else if inside(m, pl) {
        c.set_qty(game, is_bet, n + step);
    } else if inside(m, [sl[0], sl[1] - 3.0, sl[2], sl[3] + 6.0]) {
        let frac = ((m[0] - sl[0]) / sl[2]).clamp(0.0, 1.0);
        let max = c.max_of(game, is_bet);
        c.set_qty(game, is_bet, 1 + (frac * (max as f32 - 1.0)).round() as i64);
    } else {
        return false;
    }
    true
}

/// `native_screen_mouse_button_pressed_pre`.
pub fn press(game: &Game<'_>, screen: &NativeScreenView<'_>, button: i32, canceled: &mut bool) {
    if !mine(game, screen) {
        return;
    }
    *canceled = true;
    let Some((ox, oy)) = gui_origin(game) else { return };
    let m = [screen.mouse[0] - ox, screen.mouse[1] - oy];
    let mut guard = lock(&CLIENT);
    let Some(c) = guard.as_mut() else { return };
    if let Some((q, scroll)) = c.search.clone() {
        if !inside(m, SEARCH) {
            c.search = None;
            return;
        }
        let k = ((m[1] - SEARCH[1] - 18.0) / ROW).floor();
        if k >= 0.0 {
            let id = c.matches(&q).get(scroll + k as usize).map(|p| p.id.clone());
            if let Some(id) = id {
                c.choose(game, &id);
            }
        }
        return;
    }
    if c.busy() {
        return;
    }
    // An inventory slot is picked up; where it is let go decides (the release).
    if let Some(i) = (0..36).find(|&i| inside(m, slot_rect(i))) {
        if inv(game, i).is_some() {
            c.drag = Some((i, button));
        }
        return;
    }
    if inside(m, item_box(LEFT)) {
        c.bet = None;
        c.outcome = None;
        return;
    }
    if qty_click(c, game, true, LEFT, m, button) || qty_click(c, game, false, RIGHT, m, button) {
        return;
    }
    if inside(m, RIGHT) {
        c.search = Some((String::new(), 0));
        return;
    }
    if let Some(i) = (0..NBTN).find(|&i| inside(m, btn_rect(i))) {
        return c.pick_btn(game, i);
    }
    if inside(m, SPIN_BTN) {
        c.ask(game);
    }
}

/// `native_screen_mouse_button_released_pre`: a stack let go over the stake panel (or on its own slot, a click)
/// becomes the stake.
pub fn release(game: &Game<'_>, screen: &NativeScreenView<'_>, canceled: &mut bool) {
    if !mine(game, screen) {
        return;
    }
    *canceled = true;
    let Some((ox, oy)) = gui_origin(game) else { return };
    let m = [screen.mouse[0] - ox, screen.mouse[1] - oy];
    let mut guard = lock(&CLIENT);
    let Some(c) = guard.as_mut() else { return };
    let Some((slot, button)) = c.drag.take() else { return };
    if c.busy() || c.search.is_some() {
        return;
    }
    if inside(m, LEFT) || inside(m, slot_rect(slot)) {
        c.stake(game, slot, button == 1);
    }
}

/// `native_screen_mouse_scrolled_pre`: the list scrolls; over a panel, its amount changes.
pub fn scroll(game: &Game<'_>, screen: &NativeScreenView<'_>, delta: [f64; 2], modifiers: u32, canceled: &mut bool) {
    if !mine(game, screen) {
        return;
    }
    *canceled = true;
    let Some((ox, oy)) = gui_origin(game) else { return };
    let m = [screen.mouse[0] - ox, screen.mouse[1] - oy];
    let step: i64 = if delta[1] > 0.0 { 1 } else if delta[1] < 0.0 { -1 } else { return };
    let big = if modifiers & 1 != 0 { 10 } else { 1 };
    let mut guard = lock(&CLIENT);
    let Some(c) = guard.as_mut() else { return };
    if let Some((q, scroll)) = c.search.clone() {
        let n = c.matches(&q).len();
        let s = (scroll as i64 - step * 3).clamp(0, n.saturating_sub(ROWS) as i64);
        c.search = Some((q, s as usize));
        return;
    }
    if c.busy() {
        return;
    }
    for (is_bet, panel) in [(true, LEFT), (false, RIGHT)] {
        if inside(m, panel) {
            if let Some(n) = c.qty_of(is_bet) {
                c.set_qty(game, is_bet, i64::from(n) + step * big);
            }
        }
    }
}

/// `native_screen_key_pressed_pre`: while the search is open, its keys are its own.
pub fn key(game: &Game<'_>, screen: &NativeScreenView<'_>, key: &str, canceled: &mut bool) {
    if !mine(game, screen) {
        return;
    }
    let mut guard = lock(&CLIENT);
    let Some(c) = guard.as_mut() else { return };
    let Some((q, _)) = c.search.clone() else { return };
    *canceled = true;
    match key {
        "key.keyboard.escape" => c.search = None,
        "key.keyboard.backspace" => {
            let mut q = q;
            q.pop();
            c.search = Some((q, 0));
        }
        "key.keyboard.enter" | "key.keyboard.keypad.enter" => {
            let first = c.matches(&q).first().map(|p| p.id.clone());
            if let Some(id) = first {
                c.choose(game, &id);
            }
        }
        _ => {}
    }
}

/// `native_screen_char_typed_pre`: typing into the search.
pub fn typed(game: &Game<'_>, screen: &NativeScreenView<'_>, ch: char, canceled: &mut bool) {
    if !mine(game, screen) {
        return;
    }
    let mut guard = lock(&CLIENT);
    let Some(c) = guard.as_mut() else { return };
    if let Some((q, scroll)) = c.search.as_mut() {
        *canceled = true;
        if !ch.is_control() && q.chars().count() < 24 {
            q.push(ch);
            *scroll = 0;
        }
    }
}

/// `native_net_from_server`: the table (open the screen) and the outcome of a spin.
/// Set by the table's last message: the next client tick opens the screen.
static OPEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn net_from_server(channel: &str, data: &[u8]) {
    match channel {
        CH_TABLE => {
            let mut guard = lock(&CLIENT);
            let c = guard.get_or_insert_with(Client::default);
            decode_prices(data, &mut c.incoming);
        }
        CH_OPEN => {
            {
                let mut guard = lock(&CLIENT);
                let c = guard.get_or_insert_with(Client::default);
                let Some(t) = decode_head(data, std::mem::take(&mut c.incoming)) else { return };
                c.table = t;
                c.search = None;
                c.hint = None;
                if c.spin.as_ref().is_some_and(|s| s.over) {
                    c.spin = None;
                }
                if c.target.as_ref().is_some_and(|(id, _)| c.table.price(id).is_none()) {
                    c.target = None;
                }
            }
            OPEN.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        CH_RESULT => {
            let mut guard = lock(&CLIENT);
            let Some(c) = guard.as_mut() else { return };
            c.waiting = None;
            match data.first() {
                Some(1) if data.len() >= 10 => {
                    let win = data[1] == 1;
                    let roll = f32::from_le_bytes([data[2], data[3], data[4], data[5]]).clamp(0.0, 0.9999);
                    let chance = f32::from_le_bytes([data[6], data[7], data[8], data[9]]).clamp(0.0, 1.0);
                    // The pointer must stop inside the right colour, clear of the edge between them.
                    let roll = if win { roll.min(chance - 0.002).max(0.001) } else { roll.max(chance + 0.002).min(0.999) };
                    let from = c.rot;
                    let to = from.floor() + 4.0 + roll;
                    let stake = c.bet.as_ref().map(|(_, id, n)| (id.clone(), *n)).unwrap_or_default();
                    let reward = c.target.clone().unwrap_or_default();
                    c.spin = Some(Spin {
                        start: Instant::now(),
                        from,
                        to,
                        win,
                        chance,
                        stake,
                        reward,
                        ticks: (from * 20.0).floor() as i32,
                        over: false,
                    });
                    c.outcome = None;
                }
                Some(0) => {
                    let why = String::from_utf8_lossy(&data[1..]).into_owned();
                    c.hint(&why);
                }
                _ => {}
            }
        }
        _ => {}
    }
}

/// The window's tick: the clicks sent, the wheel's ticks heard, its stop.
pub fn client_tick(game: &mut Game<'_>) {
    let lang_ru = game.settings.language.to_lowercase().starts_with("ru");
    CLIENT_RU.store(lang_ru, std::sync::atomic::Ordering::Relaxed);
    if OPEN.swap(false, std::sync::atomic::Ordering::Relaxed) {
        let _ = game.native_mod_screen_open(MOD);
    }
    let (out, sounds) = {
        let mut guard = lock(&CLIENT);
        let Some(c) = guard.as_mut() else { return };
        if game.native_mod_screen() != Some(MOD) {
            c.search = None;
        }
        if let Some(s) = c.spin.as_mut() {
            if !s.over {
                let k = (s.rot() * 20.0).floor() as i32;
                if k != s.ticks {
                    s.ticks = k;
                    let speed = 1.0 - ease(s.t());
                    c.sounds.push(("minecraft:block.note_block.hat", 0.5, 1.6 - 0.6 * (1.0 - speed)));
                }
                if s.t() >= 1.0 {
                    s.over = true;
                    c.rot = s.to.fract();
                    let name = |(id, n): &(String, u32)| {
                        let name = c.table.price(id).map_or_else(|| english(id), |p| p.shown(ru()));
                        format!("{n} × {name}")
                    };
                    if s.win {
                        c.outcome = Some((true, format!("{} {}", tr("Победа! Награда:", "You win! Reward:"), name(&s.reward))));
                        c.sounds.push(("minecraft:entity.player.levelup", 0.8, 1.0));
                        c.sounds.push(("minecraft:block.note_block.chime", 0.7, 1.4));
                    } else {
                        c.outcome = Some((false, format!("{} ({})", tr("Мимо: ставка сгорела", "Miss: the stake is lost"), name(&s.stake))));
                        c.sounds.push(("minecraft:block.note_block.bass", 1.0, 0.6));
                        c.sounds.push(("minecraft:entity.villager.no", 0.6, 1.0));
                    }
                    c.bet = None;
                }
            }
        }
        (std::mem::take(&mut c.outbox), std::mem::take(&mut c.sounds))
    };
    for msg in out {
        if game.native_net_send_to_server(CH_SPIN, &msg).is_err() {
            let mut guard = lock(&CLIENT);
            if let Some(c) = guard.as_mut() {
                c.waiting = None;
                c.hint(tr("Этот сервер без мода Рулетка", "This server has no Roulette mod"));
            }
        }
    }
    if !sounds.is_empty() {
        if let Some(p) = game.native_player() {
            for (s, vol, pitch) in sounds {
                let _ = game.native_play_local_sound(s, [p.x, p.y, p.z], vol, pitch, 0);
            }
        }
    }
}

// ===================================================================================================
// The default table (written to config/kotost_roulette.txt when there is none)
// ===================================================================================================

fn restricted(id: &str) -> bool {
    id.ends_with("_spawn_egg") || matches!(id,
        "create:creative_blaze_cake" |
        "create:creative_crate" |
        "create:creative_fluid_tank" |
        "create:creative_motor" |
        "create:handheld_worldshaper" |
        "create:incomplete_precision_mechanism" |
        "create:incomplete_track" |
        "create:linked_controller" |
        "create:schematic" |
        "create:schematic_and_quill" |
        "create:wand_of_symmetry" |
        "createaddition:creative_energy" |
        "kotost_nightmares:drain_spawn_egg" |
        "kotost_nightmares:echo_spawn_egg" |
        "kotost_nightmares:usher_spawn_egg" |
        "minecraft:abandoned_camp_map" |
        "minecraft:air" |
        "minecraft:allay_spawn_egg" |
        "minecraft:armadillo_spawn_egg" |
        "minecraft:axolotl_spawn_egg" |
        "minecraft:barrier" |
        "minecraft:bat_spawn_egg" |
        "minecraft:bedrock" |
        "minecraft:bee_spawn_egg" |
        "minecraft:blaze_spawn_egg" |
        "minecraft:bogged_spawn_egg" |
        "minecraft:breeze_spawn_egg" |
        "minecraft:budding_amethyst" |
        "minecraft:buried_ancient_city_map" |
        "minecraft:buried_mineshaft_map" |
        "minecraft:buried_treasure_map" |
        "minecraft:buried_trial_chambers_map" |
        "minecraft:camel_husk_spawn_egg" |
        "minecraft:camel_spawn_egg" |
        "minecraft:cat_spawn_egg" |
        "minecraft:cave_spider_spawn_egg" |
        "minecraft:chain_command_block" |
        "minecraft:chicken_spawn_egg" |
        "minecraft:chorus_plant" |
        "minecraft:cod_spawn_egg" |
        "minecraft:command_block" |
        "minecraft:command_block_minecart" |
        "minecraft:copper_golem_spawn_egg" |
        "minecraft:cow_spawn_egg" |
        "minecraft:creaking_spawn_egg" |
        "minecraft:creeper_spawn_egg" |
        "minecraft:debug_stick" |
        "minecraft:desert_pyramid_map" |
        "minecraft:desert_village_map" |
        "minecraft:dirt_path" |
        "minecraft:dolphin_spawn_egg" |
        "minecraft:donkey_spawn_egg" |
        "minecraft:drowned_spawn_egg" |
        "minecraft:elder_guardian_spawn_egg" |
        "minecraft:enchanted_book" |
        "minecraft:end_portal_frame" |
        "minecraft:ender_dragon_spawn_egg" |
        "minecraft:enderman_spawn_egg" |
        "minecraft:endermite_spawn_egg" |
        "minecraft:evoker_spawn_egg" |
        "minecraft:farmland" |
        "minecraft:filled_map" |
        "minecraft:fox_spawn_egg" |
        "minecraft:frog_spawn_egg" |
        "minecraft:frogspawn" |
        "minecraft:ghast_spawn_egg" |
        "minecraft:glow_squid_spawn_egg" |
        "minecraft:goat_spawn_egg" |
        "minecraft:guardian_spawn_egg" |
        "minecraft:happy_ghast_spawn_egg" |
        "minecraft:hoglin_spawn_egg" |
        "minecraft:horse_spawn_egg" |
        "minecraft:husk_spawn_egg" |
        "minecraft:infested_chiseled_stone_bricks" |
        "minecraft:infested_cobblestone" |
        "minecraft:infested_cracked_stone_bricks" |
        "minecraft:infested_deepslate" |
        "minecraft:infested_mossy_stone_bricks" |
        "minecraft:infested_stone" |
        "minecraft:infested_stone_bricks" |
        "minecraft:iron_golem_spawn_egg" |
        "minecraft:jigsaw" |
        "minecraft:jungle_pyramid_map" |
        "minecraft:knowledge_book" |
        "minecraft:light" |
        "minecraft:lingering_potion" |
        "minecraft:llama_spawn_egg" |
        "minecraft:magma_cube_spawn_egg" |
        "minecraft:mooshroom_spawn_egg" |
        "minecraft:mule_spawn_egg" |
        "minecraft:nautilus_spawn_egg" |
        "minecraft:ocean_monument_map" |
        "minecraft:ocelot_spawn_egg" |
        "minecraft:ominous_bottle" |
        "minecraft:panda_spawn_egg" |
        "minecraft:parched_spawn_egg" |
        "minecraft:parrot_spawn_egg" |
        "minecraft:petrified_oak_slab" |
        "minecraft:phantom_spawn_egg" |
        "minecraft:pig_spawn_egg" |
        "minecraft:piglin_brute_spawn_egg" |
        "minecraft:piglin_spawn_egg" |
        "minecraft:pillager_spawn_egg" |
        "minecraft:plains_village_map" |
        "minecraft:player_head" |
        "minecraft:polar_bear_spawn_egg" |
        "minecraft:potion" |
        "minecraft:pufferfish_spawn_egg" |
        "minecraft:rabbit_spawn_egg" |
        "minecraft:ravager_spawn_egg" |
        "minecraft:reinforced_deepslate" |
        "minecraft:repeating_command_block" |
        "minecraft:salmon_spawn_egg" |
        "minecraft:savanna_village_map" |
        "minecraft:sheep_spawn_egg" |
        "minecraft:shulker_spawn_egg" |
        "minecraft:silverfish_spawn_egg" |
        "minecraft:skeleton_horse_spawn_egg" |
        "minecraft:skeleton_spawn_egg" |
        "minecraft:slime_spawn_egg" |
        "minecraft:sniffer_spawn_egg" |
        "minecraft:snow_golem_spawn_egg" |
        "minecraft:snowy_village_map" |
        "minecraft:spawner" |
        "minecraft:spider_spawn_egg" |
        "minecraft:splash_potion" |
        "minecraft:squid_spawn_egg" |
        "minecraft:stray_spawn_egg" |
        "minecraft:strider_spawn_egg" |
        "minecraft:structure_block" |
        "minecraft:structure_void" |
        "minecraft:sulfur_cube_spawn_egg" |
        "minecraft:suspicious_gravel" |
        "minecraft:suspicious_sand" |
        "minecraft:suspicious_stew" |
        "minecraft:swamp_hut_map" |
        "minecraft:tadpole_spawn_egg" |
        "minecraft:taiga_village_map" |
        "minecraft:test_block" |
        "minecraft:test_instance_block" |
        "minecraft:tipped_arrow" |
        "minecraft:trader_llama_spawn_egg" |
        "minecraft:trial_spawner" |
        "minecraft:tropical_fish_spawn_egg" |
        "minecraft:turtle_spawn_egg" |
        "minecraft:vault" |
        "minecraft:vex_spawn_egg" |
        "minecraft:villager_spawn_egg" |
        "minecraft:vindicator_spawn_egg" |
        "minecraft:wandering_trader_spawn_egg" |
        "minecraft:warden_spawn_egg" |
        "minecraft:warm_ocean_ruins_map" |
        "minecraft:witch_spawn_egg" |
        "minecraft:wither_skeleton_spawn_egg" |
        "minecraft:wither_spawn_egg" |
        "minecraft:wolf_spawn_egg" |
        "minecraft:woodland_mansion_map" |
        "minecraft:written_book" |
        "minecraft:zoglin_spawn_egg" |
        "minecraft:zombie_horse_spawn_egg" |
        "minecraft:zombie_nautilus_spawn_egg" |
        "minecraft:zombie_spawn_egg" |
        "minecraft:zombie_villager_spawn_egg" |
        "minecraft:zombified_piglin_spawn_egg" |
        "sophisticatedbackpacks:infinity_upgrade" |
        "sophisticatedbackpacks:survival_infinity_upgrade" |
        "sophisticatedstorage:debug_tool" |
        "sophisticatedstorage:infinity_upgrade" |
        "sophisticatedstorage:survival_infinity_upgrade"
    )
}

const DEFAULT_TABLE: &str = r#"# Kotost Roulette · 26.3
# id = points ; name. Set the price to 0 to disable an item.
edge = 0.996
min_mult = 1.05
max_mult = 1000
additional_lights:al_lamp_acacia_planks = 3
additional_lights:al_lamp_birch_planks = 3
additional_lights:al_lamp_blackstone = 3
additional_lights:al_lamp_cobblestone = 3
additional_lights:al_lamp_crimson_planks = 3
additional_lights:al_lamp_dark_oak_planks = 3
additional_lights:al_lamp_diamond_block = 228
additional_lights:al_lamp_end_stone = 3
additional_lights:al_lamp_glass = 3
additional_lights:al_lamp_gold_block = 43
additional_lights:al_lamp_iron_block = 23
additional_lights:al_lamp_jungle_planks = 3
additional_lights:al_lamp_magenta_wool = 18
additional_lights:al_lamp_mossy_cobblestone = 3
additional_lights:al_lamp_nether_bricks = 18
additional_lights:al_lamp_oak_planks = 3
additional_lights:al_lamp_packed_ice = 4
additional_lights:al_lamp_pink_wool = 18
additional_lights:al_lamp_quartz_block = 9
additional_lights:al_lamp_red_nether_bricks = 18
additional_lights:al_lamp_sandstone = 4
additional_lights:al_lamp_spruce_planks = 3
additional_lights:al_lamp_stone = 3
additional_lights:al_lamp_warped_planks = 3
additional_lights:al_torch_acacia_planks = 2
additional_lights:al_torch_birch_planks = 2
additional_lights:al_torch_blackstone = 2
additional_lights:al_torch_cobblestone = 2
additional_lights:al_torch_crimson_planks = 2
additional_lights:al_torch_dark_oak_planks = 2
additional_lights:al_torch_diamond_block = 227
additional_lights:al_torch_end_stone = 2
additional_lights:al_torch_end_stone_bricks = 2
additional_lights:al_torch_glass = 2
additional_lights:al_torch_gold_block = 42
additional_lights:al_torch_iron_block = 22
additional_lights:al_torch_jungle_planks = 2
additional_lights:al_torch_magenta_wool = 18
additional_lights:al_torch_mossy_cobblestone = 2
additional_lights:al_torch_mossy_stone_bricks = 2
additional_lights:al_torch_nether_bricks = 18
additional_lights:al_torch_oak_planks = 2
additional_lights:al_torch_packed_ice = 3
additional_lights:al_torch_pink_wool = 18
additional_lights:al_torch_quartz_block = 8
additional_lights:al_torch_red_nether_bricks = 18
additional_lights:al_torch_sandstone = 3
additional_lights:al_torch_smooth_stone = 2
additional_lights:al_torch_spruce_planks = 2
additional_lights:al_torch_stone = 2
additional_lights:al_torch_stone_bricks = 2
additional_lights:al_torch_warped_planks = 2
create:acacia_window = 18
create:acacia_window_pane = 18
create:adjustable_chain_gearshift = 18
create:analog_lever = 4
create:andesite_alloy = 18
create:andesite_alloy_block = 18
create:andesite_bars = 18
create:andesite_casing = 18
create:andesite_door = 18
create:andesite_encased_cogwheel = 18
create:andesite_encased_large_cogwheel = 18
create:andesite_encased_shaft = 4
create:andesite_funnel = 18
create:andesite_ladder = 18
create:andesite_pillar = 18
create:andesite_scaffolding = 18
create:andesite_table_cloth = 18
create:andesite_tunnel = 18
create:asurine = 18
create:asurine_pillar = 18
create:attribute_filter = 18
create:bamboo_window = 18
create:bamboo_window_pane = 18
create:bar_of_chocolate = 18
create:basin = 18
create:belt_connector = 6
create:birch_window = 18
create:birch_window_pane = 18
create:black_postbox = 18
create:black_seat = 18
create:black_table_cloth = 18
create:black_toolbox = 18
create:black_valve_handle = 18
create:blaze_burner = 18
create:blaze_cake = 18
create:blaze_cake_base = 18
create:blue_postbox = 18
create:blue_seat = 18
create:blue_table_cloth = 18
create:blue_toolbox = 18
create:blue_valve_handle = 18
create:bound_cardboard_block = 18
create:brass_bars = 36
create:brass_block = 36
create:brass_casing = 36
create:brass_door = 36
create:brass_encased_cogwheel = 36
create:brass_encased_large_cogwheel = 36
create:brass_encased_shaft = 36
create:brass_funnel = 36
create:brass_hand = 36
create:brass_ingot = 36
create:brass_ladder = 36
create:brass_nugget = 36
create:brass_scaffolding = 36
create:brass_sheet = 36
create:brass_table_cloth = 36
create:brass_tunnel = 36
create:brown_postbox = 18
create:brown_seat = 18
create:brown_table_cloth = 18
create:brown_toolbox = 18
create:brown_valve_handle = 18
create:builders_tea = 18
create:calcite_pillar = 18
create:cardboard = 18
create:cardboard_block = 18
create:cardboard_package_10x12 = 18
create:cardboard_package_10x8 = 18
create:cardboard_package_12x10 = 18
create:cardboard_package_12x12 = 18
create:cardboard_sword = 48
create:cart_assembler = 18
create:chain_conveyor = 18
create:cherry_window = 18
create:cherry_window_pane = 18
create:chest_minecart_contraption = 18
create:chocolate_glazed_berries = 18
create:chromatic_compound = 18
create:chute = 18
create:cinder_flour = 18
create:clipboard = 18
create:clockwork_bearing = 18
create:clutch = 18
create:cogwheel = 18
create:content_observer = 18
create:contraption_controls = 18
create:controller_rail = 18
create:controls = 18
create:copper_backtank = 4
create:copper_bars = 4
create:copper_casing = 4
create:copper_diving_boots = 48
create:copper_diving_helmet = 48
create:copper_door = 4
create:copper_ladder = 4
create:copper_nugget = 4
create:copper_scaffolding = 4
create:copper_sheet = 4
create:copper_shingle_slab = 4
create:copper_shingle_stairs = 4
create:copper_shingles = 4
create:copper_table_cloth = 4
create:copper_tile_slab = 4
create:copper_tile_stairs = 4
create:copper_tiles = 4
create:copper_valve_handle = 4
create:copycat_panel = 18
create:copycat_step = 18
create:crafter_slot_cover = 18
create:crafting_blueprint = 10
create:crimsite = 18
create:crimsite_pillar = 18
create:crimson_window = 18
create:crimson_window_pane = 18
create:crushed_raw_aluminum = 18
create:crushed_raw_copper = 4
create:crushed_raw_gold = 24
create:crushed_raw_iron = 12
create:crushed_raw_lead = 18
create:crushed_raw_nickel = 18
create:crushed_raw_osmium = 18
create:crushed_raw_platinum = 18
create:crushed_raw_quicksilver = 18
create:crushed_raw_silver = 18
create:crushed_raw_tin = 18
create:crushed_raw_uranium = 18
create:crushed_raw_zinc = 12
create:crushing_wheel = 18
create:cuckoo_clock = 18
create:cut_andesite = 18
create:cut_andesite_brick_slab = 2
create:cut_andesite_brick_stairs = 2
create:cut_andesite_brick_wall = 2
create:cut_andesite_bricks = 18
create:cut_andesite_slab = 2
create:cut_andesite_stairs = 2
create:cut_andesite_wall = 2
create:cut_asurine = 18
create:cut_asurine_brick_slab = 2
create:cut_asurine_brick_stairs = 2
create:cut_asurine_brick_wall = 2
create:cut_asurine_bricks = 18
create:cut_asurine_slab = 2
create:cut_asurine_stairs = 2
create:cut_asurine_wall = 2
create:cut_calcite = 18
create:cut_calcite_brick_slab = 2
create:cut_calcite_brick_stairs = 2
create:cut_calcite_brick_wall = 2
create:cut_calcite_bricks = 18
create:cut_calcite_slab = 2
create:cut_calcite_stairs = 2
create:cut_calcite_wall = 2
create:cut_crimsite = 18
create:cut_crimsite_brick_slab = 2
create:cut_crimsite_brick_stairs = 2
create:cut_crimsite_brick_wall = 2
create:cut_crimsite_bricks = 18
create:cut_crimsite_slab = 2
create:cut_crimsite_stairs = 2
create:cut_crimsite_wall = 2
create:cut_deepslate = 18
create:cut_deepslate_brick_slab = 2
create:cut_deepslate_brick_stairs = 2
create:cut_deepslate_brick_wall = 2
create:cut_deepslate_bricks = 18
create:cut_deepslate_slab = 2
create:cut_deepslate_stairs = 2
create:cut_deepslate_wall = 2
create:cut_diorite = 18
create:cut_diorite_brick_slab = 2
create:cut_diorite_brick_stairs = 2
create:cut_diorite_brick_wall = 2
create:cut_diorite_bricks = 18
create:cut_diorite_slab = 2
create:cut_diorite_stairs = 2
create:cut_diorite_wall = 2
create:cut_dripstone = 18
create:cut_dripstone_brick_slab = 2
create:cut_dripstone_brick_stairs = 2
create:cut_dripstone_brick_wall = 2
create:cut_dripstone_bricks = 18
create:cut_dripstone_slab = 2
create:cut_dripstone_stairs = 2
create:cut_dripstone_wall = 2
create:cut_granite = 18
create:cut_granite_brick_slab = 2
create:cut_granite_brick_stairs = 2
create:cut_granite_brick_wall = 2
create:cut_granite_bricks = 18
create:cut_granite_slab = 2
create:cut_granite_stairs = 2
create:cut_granite_wall = 2
create:cut_limestone = 18
create:cut_limestone_brick_slab = 2
create:cut_limestone_brick_stairs = 2
create:cut_limestone_brick_wall = 2
create:cut_limestone_bricks = 18
create:cut_limestone_slab = 2
create:cut_limestone_stairs = 2
create:cut_limestone_wall = 2
create:cut_ochrum = 18
create:cut_ochrum_brick_slab = 2
create:cut_ochrum_brick_stairs = 2
create:cut_ochrum_brick_wall = 2
create:cut_ochrum_bricks = 18
create:cut_ochrum_slab = 2
create:cut_ochrum_stairs = 2
create:cut_ochrum_wall = 2
create:cut_scorchia = 18
create:cut_scorchia_brick_slab = 2
create:cut_scorchia_brick_stairs = 2
create:cut_scorchia_brick_wall = 2
create:cut_scorchia_bricks = 18
create:cut_scorchia_slab = 2
create:cut_scorchia_stairs = 2
create:cut_scorchia_wall = 2
create:cut_scoria = 18
create:cut_scoria_brick_slab = 2
create:cut_scoria_brick_stairs = 2
create:cut_scoria_brick_wall = 2
create:cut_scoria_bricks = 18
create:cut_scoria_slab = 2
create:cut_scoria_stairs = 2
create:cut_scoria_wall = 2
create:cut_tuff = 18
create:cut_tuff_brick_slab = 2
create:cut_tuff_brick_stairs = 2
create:cut_tuff_brick_wall = 2
create:cut_tuff_bricks = 18
create:cut_tuff_slab = 2
create:cut_tuff_stairs = 2
create:cut_tuff_wall = 2
create:cut_veridium = 18
create:cut_veridium_brick_slab = 2
create:cut_veridium_brick_stairs = 2
create:cut_veridium_brick_wall = 2
create:cut_veridium_bricks = 18
create:cut_veridium_slab = 2
create:cut_veridium_stairs = 2
create:cut_veridium_wall = 2
create:cyan_postbox = 18
create:cyan_seat = 18
create:cyan_table_cloth = 18
create:cyan_toolbox = 18
create:cyan_valve_handle = 18
create:dark_oak_window = 18
create:dark_oak_window_pane = 18
create:deepslate_pillar = 18
create:deepslate_zinc_ore = 12
create:deployer = 18
create:depot = 18
create:desk_bell = 18
create:diorite_pillar = 18
create:display_board = 18
create:display_link = 18
create:dough = 18
create:dripstone_pillar = 18
create:electron_tube = 18
create:elevator_contact = 18
create:elevator_pulley = 18
create:empty_blaze_burner = 18
create:empty_schematic = 18
create:encased_chain_drive = 18
create:encased_fan = 18
create:experience_block = 18
create:experience_nugget = 18
create:exposed_copper_shingle_slab = 4
create:exposed_copper_shingle_stairs = 4
create:exposed_copper_shingles = 4
create:exposed_copper_tile_slab = 4
create:exposed_copper_tile_stairs = 4
create:exposed_copper_tiles = 4
create:extendo_grip = 18
create:factory_gauge = 18
create:filter = 18
create:fluid_pipe = 18
create:fluid_tank = 18
create:fluid_valve = 18
create:flywheel = 18
create:framed_glass = 18
create:framed_glass_door = 18
create:framed_glass_pane = 18
create:framed_glass_trapdoor = 18
create:furnace_minecart_contraption = 18
create:gantry_carriage = 18
create:gantry_shaft = 4
create:gearbox = 18
create:gearshift = 18
create:goggles = 18
create:golden_sheet = 24
create:granite_pillar = 18
create:gray_postbox = 18
create:gray_seat = 18
create:gray_table_cloth = 18
create:gray_toolbox = 18
create:gray_valve_handle = 18
create:green_postbox = 18
create:green_seat = 18
create:green_table_cloth = 18
create:green_toolbox = 18
create:green_valve_handle = 18
create:hand_crank = 18
create:haunted_bell = 18
create:honeyed_apple = 18
create:horizontal_framed_glass = 18
create:horizontal_framed_glass_pane = 18
create:hose_pulley = 18
create:industrial_iron_block = 12
create:industrial_iron_window = 12
create:industrial_iron_window_pane = 12
create:iron_sheet = 12
create:item_drain = 18
create:item_hatch = 18
create:item_vault = 18
create:jungle_window = 18
create:jungle_window_pane = 18
create:large_cogwheel = 18
create:large_water_wheel = 18
create:layered_andesite = 18
create:layered_asurine = 18
create:layered_calcite = 18
create:layered_crimsite = 18
create:layered_deepslate = 18
create:layered_diorite = 18
create:layered_dripstone = 18
create:layered_granite = 18
create:layered_limestone = 18
create:layered_ochrum = 18
create:layered_scorchia = 18
create:layered_scoria = 18
create:layered_tuff = 18
create:layered_veridium = 18
create:light_blue_postbox = 18
create:light_blue_seat = 18
create:light_blue_table_cloth = 18
create:light_blue_toolbox = 18
create:light_blue_valve_handle = 18
create:light_gray_postbox = 18
create:light_gray_seat = 18
create:light_gray_table_cloth = 18
create:light_gray_toolbox = 18
create:light_gray_valve_handle = 18
create:lime_postbox = 18
create:lime_seat = 18
create:lime_table_cloth = 18
create:lime_toolbox = 18
create:lime_valve_handle = 18
create:limestone = 18
create:limestone_pillar = 18
create:linear_chassis = 18
create:magenta_postbox = 18
create:magenta_seat = 18
create:magenta_table_cloth = 18
create:magenta_toolbox = 18
create:magenta_valve_handle = 18
create:mangrove_window = 18
create:mangrove_window_pane = 18
create:mechanical_arm = 18
create:mechanical_bearing = 18
create:mechanical_crafter = 18
create:mechanical_drill = 18
create:mechanical_harvester = 18
create:mechanical_mixer = 18
create:mechanical_piston = 18
create:mechanical_plough = 18
create:mechanical_press = 18
create:mechanical_pump = 18
create:mechanical_roller = 18
create:mechanical_saw = 18
create:metal_bracket = 18
create:metal_girder = 18
create:millstone = 18
create:minecart_contraption = 18
create:minecart_coupling = 18
create:mysterious_cuckoo_clock = 18
create:netherite_backtank = 1250
create:netherite_diving_boots = 1250
create:netherite_diving_helmet = 1250
create:nixie_tube = 18
create:nozzle = 18
create:oak_window = 18
create:oak_window_pane = 18
create:ochrum = 18
create:ochrum_pillar = 18
create:orange_postbox = 18
create:orange_seat = 18
create:orange_table_cloth = 18
create:orange_toolbox = 18
create:orange_valve_handle = 18
create:ornate_iron_window = 12
create:ornate_iron_window_pane = 12
create:oxidized_copper_shingle_slab = 4
create:oxidized_copper_shingle_stairs = 4
create:oxidized_copper_shingles = 4
create:oxidized_copper_tile_slab = 4
create:oxidized_copper_tile_stairs = 4
create:oxidized_copper_tiles = 4
create:package_filter = 18
create:package_frogport = 18
create:packager = 18
create:peculiar_bell = 18
create:pink_postbox = 18
create:pink_seat = 18
create:pink_table_cloth = 18
create:pink_toolbox = 18
create:pink_valve_handle = 18
create:piston_extension_pole = 18
create:placard = 18
create:polished_cut_andesite = 18
create:polished_cut_andesite_slab = 2
create:polished_cut_andesite_stairs = 2
create:polished_cut_andesite_wall = 2
create:polished_cut_asurine = 18
create:polished_cut_asurine_slab = 2
create:polished_cut_asurine_stairs = 2
create:polished_cut_asurine_wall = 2
create:polished_cut_calcite = 18
create:polished_cut_calcite_slab = 2
create:polished_cut_calcite_stairs = 2
create:polished_cut_calcite_wall = 2
create:polished_cut_crimsite = 18
create:polished_cut_crimsite_slab = 2
create:polished_cut_crimsite_stairs = 2
create:polished_cut_crimsite_wall = 2
create:polished_cut_deepslate = 18
create:polished_cut_deepslate_slab = 2
create:polished_cut_deepslate_stairs = 2
create:polished_cut_deepslate_wall = 2
create:polished_cut_diorite = 18
create:polished_cut_diorite_slab = 2
create:polished_cut_diorite_stairs = 2
create:polished_cut_diorite_wall = 2
create:polished_cut_dripstone = 18
create:polished_cut_dripstone_slab = 2
create:polished_cut_dripstone_stairs = 2
create:polished_cut_dripstone_wall = 2
create:polished_cut_granite = 18
create:polished_cut_granite_slab = 2
create:polished_cut_granite_stairs = 2
create:polished_cut_granite_wall = 2
create:polished_cut_limestone = 18
create:polished_cut_limestone_slab = 2
create:polished_cut_limestone_stairs = 2
create:polished_cut_limestone_wall = 2
create:polished_cut_ochrum = 18
create:polished_cut_ochrum_slab = 2
create:polished_cut_ochrum_stairs = 2
create:polished_cut_ochrum_wall = 2
create:polished_cut_scorchia = 18
create:polished_cut_scorchia_slab = 2
create:polished_cut_scorchia_stairs = 2
create:polished_cut_scorchia_wall = 2
create:polished_cut_scoria = 18
create:polished_cut_scoria_slab = 2
create:polished_cut_scoria_stairs = 2
create:polished_cut_scoria_wall = 2
create:polished_cut_tuff = 18
create:polished_cut_tuff_slab = 2
create:polished_cut_tuff_stairs = 2
create:polished_cut_tuff_wall = 2
create:polished_cut_veridium = 18
create:polished_cut_veridium_slab = 2
create:polished_cut_veridium_stairs = 2
create:polished_cut_veridium_wall = 2
create:polished_rose_quartz = 18
create:portable_fluid_interface = 18
create:portable_storage_interface = 18
create:potato_cannon = 18
create:powdered_obsidian = 18
create:powered_latch = 18
create:powered_toggle_latch = 18
create:precision_mechanism = 36
create:propeller = 18
create:pulp = 18
create:pulse_extender = 18
create:pulse_repeater = 18
create:pulse_timer = 18
create:purple_postbox = 18
create:purple_seat = 18
create:purple_table_cloth = 18
create:purple_toolbox = 18
create:purple_valve_handle = 18
create:radial_chassis = 18
create:railway_casing = 18
create:rare_creeper_package = 18
create:rare_darcy_package = 18
create:rare_evan_package = 18
create:rare_jinx_package = 18
create:rare_kryppers_package = 18
create:rare_simi_package = 18
create:rare_starlotte_package = 18
create:rare_thunder_package = 18
create:rare_up_package = 18
create:rare_vector_package = 18
create:raw_zinc = 12
create:raw_zinc_block = 12
create:red_postbox = 18
create:red_sand_paper = 18
create:red_seat = 18
create:red_table_cloth = 18
create:red_toolbox = 18
create:red_valve_handle = 18
create:redstone_contact = 18
create:redstone_link = 18
create:redstone_requester = 18
create:refined_radiance = 18
create:refined_radiance_casing = 18
create:repackager = 18
create:rope_pulley = 18
create:rose_quartz = 18
create:rose_quartz_block = 18
create:rose_quartz_lamp = 18
create:rose_quartz_tiles = 18
create:rotation_speed_controller = 18
create:sail_frame = 18
create:sand_paper = 18
create:schedule = 18
create:schematic_table = 18
create:schematicannon = 18
create:scorchia = 18
create:scorchia_pillar = 18
create:scoria = 18
create:scoria_pillar = 18
create:secondary_linear_chassis = 18
create:sequenced_gearshift = 18
create:shadow_steel = 18
create:shadow_steel_casing = 18
create:shaft = 4
create:shopping_list = 18
create:small_andesite_brick_slab = 2
create:small_andesite_brick_stairs = 2
create:small_andesite_brick_wall = 2
create:small_andesite_bricks = 18
create:small_asurine_brick_slab = 2
create:small_asurine_brick_stairs = 2
create:small_asurine_brick_wall = 2
create:small_asurine_bricks = 18
create:small_calcite_brick_slab = 2
create:small_calcite_brick_stairs = 2
create:small_calcite_brick_wall = 2
create:small_calcite_bricks = 18
create:small_crimsite_brick_slab = 2
create:small_crimsite_brick_stairs = 2
create:small_crimsite_brick_wall = 2
create:small_crimsite_bricks = 18
create:small_deepslate_brick_slab = 2
create:small_deepslate_brick_stairs = 2
create:small_deepslate_brick_wall = 2
create:small_deepslate_bricks = 18
create:small_diorite_brick_slab = 2
create:small_diorite_brick_stairs = 2
create:small_diorite_brick_wall = 2
create:small_diorite_bricks = 18
create:small_dripstone_brick_slab = 2
create:small_dripstone_brick_stairs = 2
create:small_dripstone_brick_wall = 2
create:small_dripstone_bricks = 18
create:small_granite_brick_slab = 2
create:small_granite_brick_stairs = 2
create:small_granite_brick_wall = 2
create:small_granite_bricks = 18
create:small_limestone_brick_slab = 2
create:small_limestone_brick_stairs = 2
create:small_limestone_brick_wall = 2
create:small_limestone_bricks = 18
create:small_ochrum_brick_slab = 2
create:small_ochrum_brick_stairs = 2
create:small_ochrum_brick_wall = 2
create:small_ochrum_bricks = 18
create:small_rose_quartz_tiles = 18
create:small_scorchia_brick_slab = 2
create:small_scorchia_brick_stairs = 2
create:small_scorchia_brick_wall = 2
create:small_scorchia_bricks = 18
create:small_scoria_brick_slab = 2
create:small_scoria_brick_stairs = 2
create:small_scoria_brick_wall = 2
create:small_scoria_bricks = 18
create:small_tuff_brick_slab = 2
create:small_tuff_brick_stairs = 2
create:small_tuff_brick_wall = 2
create:small_tuff_bricks = 18
create:small_veridium_brick_slab = 2
create:small_veridium_brick_stairs = 2
create:small_veridium_brick_wall = 2
create:small_veridium_bricks = 18
create:smart_chute = 18
create:smart_fluid_pipe = 18
create:speedometer = 18
create:spout = 18
create:spruce_window = 18
create:spruce_window_pane = 18
create:steam_engine = 120
create:steam_whistle = 18
create:sticker = 18
create:sticky_mechanical_piston = 18
create:stock_link = 18
create:stock_ticker = 18
create:stockpile_switch = 18
create:stressometer = 18
create:sturdy_sheet = 18
create:super_glue = 18
create:sweet_roll = 18
create:tiled_glass = 18
create:tiled_glass_pane = 18
create:track = 18
create:track_observer = 18
create:track_signal = 18
create:track_station = 18
create:train_door = 18
create:train_trapdoor = 18
create:transmitter = 18
create:tree_fertilizer = 18
create:tuff_pillar = 18
create:turntable = 18
create:unprocessed_obsidian_sheet = 18
create:veridium = 18
create:veridium_pillar = 18
create:vertical_framed_glass = 18
create:vertical_framed_glass_pane = 18
create:vertical_gearbox = 18
create:warped_window = 18
create:warped_window_pane = 18
create:water_wheel = 18
create:waxed_copper_shingle_slab = 48
create:waxed_copper_shingle_stairs = 48
create:waxed_copper_shingles = 48
create:waxed_copper_tile_slab = 48
create:waxed_copper_tile_stairs = 48
create:waxed_copper_tiles = 48
create:waxed_exposed_copper_shingle_slab = 48
create:waxed_exposed_copper_shingle_stairs = 48
create:waxed_exposed_copper_shingles = 48
create:waxed_exposed_copper_tile_slab = 48
create:waxed_exposed_copper_tile_stairs = 48
create:waxed_exposed_copper_tiles = 48
create:waxed_oxidized_copper_shingle_slab = 48
create:waxed_oxidized_copper_shingle_stairs = 48
create:waxed_oxidized_copper_shingles = 48
create:waxed_oxidized_copper_tile_slab = 48
create:waxed_oxidized_copper_tile_stairs = 48
create:waxed_oxidized_copper_tiles = 48
create:waxed_weathered_copper_shingle_slab = 48
create:waxed_weathered_copper_shingle_stairs = 48
create:waxed_weathered_copper_shingles = 48
create:waxed_weathered_copper_tile_slab = 48
create:waxed_weathered_copper_tile_stairs = 48
create:waxed_weathered_copper_tiles = 48
create:weathered_copper_shingle_slab = 4
create:weathered_copper_shingle_stairs = 4
create:weathered_copper_shingles = 4
create:weathered_copper_tile_slab = 4
create:weathered_copper_tile_stairs = 4
create:weathered_copper_tiles = 4
create:weathered_iron_block = 12
create:weathered_iron_window = 12
create:weathered_iron_window_pane = 12
create:weighted_ejector = 18
create:wheat_flour = 18
create:whisk = 18
create:white_postbox = 18
create:white_sail = 18
create:white_seat = 18
create:white_table_cloth = 18
create:white_toolbox = 18
create:white_valve_handle = 18
create:windmill_bearing = 18
create:wooden_bracket = 4
create:wrench = 18
create:yellow_postbox = 18
create:yellow_seat = 18
create:yellow_table_cloth = 18
create:yellow_toolbox = 18
create:yellow_valve_handle = 18
create:zinc_block = 12
create:zinc_ingot = 12
create:zinc_nugget = 12
create:zinc_ore = 12
createaddition:connector = 18
createaddition:copper_spool = 4
createaddition:copper_wire = 4
createaddition:electrum_spool = 18
createaddition:electrum_wire = 18
createaddition:festive_spool = 18
createaddition:gold_spool = 24
createaddition:gold_wire = 24
createaddition:iron_wire = 12
createaddition:large_connector = 18
createaddition:modular_accumulator = 18
createaddition:redstone_relay = 18
createaddition:small_light_connector = 18
createaddition:spool = 18
createconnected:andesite_encased_cross_connector = 18
createconnected:brass_encased_cross_connector = 36
createconnected:crank_wheel = 18
createconnected:cross_connector = 18
createconnected:kinetic_bridge = 18
createconnected:large_crank_wheel = 18
createconnected:parallel_gearbox = 18
createconnected:shear_pin = 18
createconnected:six_way_gearbox = 18
createconnected:vertical_parallel_gearbox = 18
createconnected:vertical_six_way_gearbox = 18
createdeco:brass_coin = 3
createdeco:brass_coinstack = 12
createdeco:copper_bars = 2
createdeco:copper_bars_overlay = 2
createdeco:copper_catwalk = 2
createdeco:copper_catwalk_railing = 1
createdeco:copper_catwalk_stairs = 3
createdeco:copper_coin = 1
createdeco:copper_coinstack = 4
createdeco:copper_hull = 4
createdeco:copper_mesh_fence = 2
createdeco:copper_support = 9
createdeco:copper_support_wedge = 2
createdeco:copper_window = 4
createdeco:copper_window_pane = 4
createdeco:corner_red_brick_slab = 3
createdeco:corner_red_brick_stairs = 6
createdeco:corner_red_brick_wall = 6
createdeco:corner_red_bricks = 6
createdeco:cracked_red_brick_slab = 2
createdeco:cracked_red_brick_stairs = 2
createdeco:cracked_red_brick_wall = 2
createdeco:cracked_red_bricks = 18
createdeco:gold_coin = 2
createdeco:gold_coinstack = 8
createdeco:industrial_iron_coin = 2
createdeco:industrial_iron_coinstack = 8
createdeco:iron_bars_overlay = 2
createdeco:iron_catwalk = 2
createdeco:iron_catwalk_railing = 1
createdeco:iron_catwalk_stairs = 3
createdeco:iron_coin = 1
createdeco:iron_coinstack = 4
createdeco:iron_hull = 12
createdeco:iron_ladder = 4
createdeco:iron_mesh_fence = 2
createdeco:iron_support = 9
createdeco:iron_support_wedge = 2
createdeco:iron_window = 12
createdeco:iron_window_pane = 12
createdeco:locked_copper_door = 22
createdeco:long_red_brick_slab = 3
createdeco:long_red_brick_stairs = 6
createdeco:long_red_brick_wall = 6
createdeco:long_red_bricks = 6
createdeco:mossy_red_brick_slab = 3
createdeco:mossy_red_brick_stairs = 7
createdeco:mossy_red_brick_wall = 7
createdeco:mossy_red_bricks = 7
createdeco:netherite_coin = 111
createdeco:netherite_coinstack = 444
createdeco:netherite_nugget = 111
createdeco:short_red_brick_slab = 3
createdeco:short_red_brick_stairs = 6
createdeco:short_red_brick_wall = 6
createdeco:short_red_bricks = 6
createdeco:tiled_red_brick_slab = 3
createdeco:tiled_red_brick_stairs = 6
createdeco:tiled_red_brick_wall = 6
createdeco:tiled_red_bricks = 6
createdeco:zinc_coin = 1
createdeco:zinc_coinstack = 4
createdieselgenerators:andesite_girder = 18
createdieselgenerators:asphalt_block = 9
createdieselgenerators:asphalt_slab = 4
createdieselgenerators:asphalt_stairs = 13
createdieselgenerators:biodiesel_bucket = 56
createdieselgenerators:burner = 18
createdieselgenerators:canister = 18
createdieselgenerators:chemical_sprayer = 18
createdieselgenerators:chemical_sprayer_lighter = 18
createdieselgenerators:chemical_turret = 18
createdieselgenerators:chip_wood_beam = 4
createdieselgenerators:chip_wood_block = 4
createdieselgenerators:chip_wood_slab = 4
createdieselgenerators:chip_wood_stairs = 4
createdieselgenerators:crude_oil_bucket = 70
createdieselgenerators:diesel_bucket = 86
createdieselgenerators:diesel_engine = 120
createdieselgenerators:ethanol_bucket = 46
createdieselgenerators:gasoline_bucket = 85
createdieselgenerators:huge_diesel_engine = 120
createdieselgenerators:large_diesel_engine = 120
createdieselgenerators:lighter = 18
createdieselgenerators:oil_barrel = 18
createdieselgenerators:oil_scanner = 18
createdieselgenerators:plant_oil_bucket = 38
createdieselgenerators:sheet_metal_panel = 18
createenchantmentindustry:ender_woven_bag = 18
createenchantmentindustry:experience_cake = 18
createenchantmentindustry:experience_cake_base = 18
createenchantmentindustry:experience_cake_slice = 18
createenchantmentindustry:experience_hatch = 18
createenchantmentindustry:experience_lantern = 18
createenchantmentindustry:super_experience_block = 18
createenchantmentindustry:super_experience_nugget = 18
createnewage:basic_energiser = 18
createnewage:basic_motor = 120
createnewage:carbon_brushes = 18
createnewage:copper_wire = 4
createnewage:copper_wire_block = 4
createnewage:electrical_connector = 18
createnewage:fluxuated_magnetite = 93
createnewage:layered_magnet = 18
createnewage:magnetite_block = 81
createnewage:netherite_magnet = 1250
createnewage:redstone_magnet = 17
createnewage:thorium = 18
createnewage:thorium_ore = 18
factory_blocks:bcircuit = 18
factory_blocks:bwireframe = 18
factory_blocks:cables = 18
factory_blocks:caution = 18
factory_blocks:circuit = 18
factory_blocks:engineer = 120
factory_blocks:exhaust = 18
factory_blocks:factory = 1
factory_blocks:fan = 18
factory_blocks:fan_four = 18
factory_blocks:fan_four_on = 18
factory_blocks:fan_malfunction = 18
factory_blocks:fan_malfunction_on = 18
factory_blocks:fan_on = 18
factory_blocks:fan_side = 18
factory_blocks:gcircuit = 18
factory_blocks:gears = 18
factory_blocks:grate = 18
factory_blocks:grinder = 18
factory_blocks:gvent = 18
factory_blocks:hazard = 18
factory_blocks:hazardo = 18
factory_blocks:hex = 18
factory_blocks:ice = 18
factory_blocks:insulation = 18
factory_blocks:large_pipes = 18
factory_blocks:large_plating = 18
factory_blocks:medium_fan = 18
factory_blocks:megacell = 18
factory_blocks:metalbox = 18
factory_blocks:mosaic = 18
factory_blocks:old_vents = 18
factory_blocks:pgcircuit = 18
factory_blocks:piping = 18
factory_blocks:pwireframe = 18
factory_blocks:rgrate = 18
factory_blocks:rust = 18
factory_blocks:rust_bplates = 18
factory_blocks:rust_plates = 18
factory_blocks:rusty_scaffold = 18
factory_blocks:scaffold = 18
factory_blocks:small_pipes = 18
factory_blocks:srust = 18
factory_blocks:sturdy = 18
factory_blocks:vent = 18
factory_blocks:vrust = 18
factory_blocks:wgpanel = 18
factory_blocks:wireframe = 18
factory_blocks:wopanel = 18
farmersdelight:acacia_cabinet = 12
farmersdelight:apple_cider = 5
farmersdelight:apple_pie = 5
farmersdelight:apple_pie_slice = 5
farmersdelight:bacon = 5
farmersdelight:bacon_and_eggs = 5
farmersdelight:bacon_sandwich = 5
farmersdelight:baked_cod_stew = 5
farmersdelight:bamboo_cabinet = 5
farmersdelight:barbecue_stick = 5
farmersdelight:basket = 5
farmersdelight:beef_patty = 5
farmersdelight:beef_stew = 5
farmersdelight:beetroot_crate = 18
farmersdelight:birch_cabinet = 12
farmersdelight:black_canvas_sign = 5
farmersdelight:black_hanging_canvas_sign = 5
farmersdelight:blue_canvas_sign = 5
farmersdelight:blue_hanging_canvas_sign = 5
farmersdelight:bone_broth = 5
farmersdelight:brown_canvas_sign = 5
farmersdelight:brown_hanging_canvas_sign = 5
farmersdelight:brown_mushroom_colony = 5
farmersdelight:cabbage = 5
farmersdelight:cabbage_crate = 5
farmersdelight:cabbage_leaf = 5
farmersdelight:cabbage_rolls = 5
farmersdelight:cabbage_seeds = 5
farmersdelight:cake_slice = 5
farmersdelight:canvas = 5
farmersdelight:canvas_rug = 5
farmersdelight:canvas_sign = 5
farmersdelight:carrot_crate = 18
farmersdelight:cherry_cabinet = 12
farmersdelight:chicken_cuts = 5
farmersdelight:chicken_sandwich = 5
farmersdelight:chicken_soup = 5
farmersdelight:chocolate_pie = 5
farmersdelight:chocolate_pie_slice = 5
farmersdelight:cod_roll = 5
farmersdelight:cod_slice = 5
farmersdelight:cooked_bacon = 5
farmersdelight:cooked_chicken_cuts = 5
farmersdelight:cooked_cod_slice = 5
farmersdelight:cooked_mutton_chops = 5
farmersdelight:cooked_rice = 5
farmersdelight:cooked_salmon_slice = 5
farmersdelight:cooking_pot = 5
farmersdelight:crimson_cabinet = 12
farmersdelight:cutting_board = 5
farmersdelight:cyan_canvas_sign = 5
farmersdelight:cyan_hanging_canvas_sign = 5
farmersdelight:dark_oak_cabinet = 12
farmersdelight:diamond_knife = 101
farmersdelight:dog_food = 5
farmersdelight:dumplings = 5
farmersdelight:egg_sandwich = 5
farmersdelight:fish_stew = 5
farmersdelight:flint_knife = 3
farmersdelight:fried_egg = 5
farmersdelight:fried_rice = 5
farmersdelight:fruit_salad = 5
farmersdelight:full_tatami_mat = 5
farmersdelight:glow_berry_custard = 5
farmersdelight:golden_knife = 19
farmersdelight:gray_canvas_sign = 5
farmersdelight:gray_hanging_canvas_sign = 5
farmersdelight:green_canvas_sign = 5
farmersdelight:green_hanging_canvas_sign = 5
farmersdelight:grilled_salmon = 5
farmersdelight:half_tatami_mat = 5
farmersdelight:ham = 5
farmersdelight:hamburger = 5
farmersdelight:hanging_canvas_sign = 5
farmersdelight:honey_cookie = 1
farmersdelight:honey_glazed_ham = 5
farmersdelight:honey_glazed_ham_block = 5
farmersdelight:horse_feed = 5
farmersdelight:hot_cocoa = 5
farmersdelight:iron_knife = 12
farmersdelight:jungle_cabinet = 12
farmersdelight:kelp_roll = 5
farmersdelight:kelp_roll_slice = 5
farmersdelight:light_blue_canvas_sign = 5
farmersdelight:light_blue_hanging_canvas_sign = 5
farmersdelight:light_gray_canvas_sign = 5
farmersdelight:light_gray_hanging_canvas_sign = 5
farmersdelight:lime_canvas_sign = 5
farmersdelight:lime_hanging_canvas_sign = 5
farmersdelight:magenta_canvas_sign = 5
farmersdelight:magenta_hanging_canvas_sign = 5
farmersdelight:mangrove_cabinet = 12
farmersdelight:melon_juice = 7
farmersdelight:melon_popsicle = 9
farmersdelight:milk_bottle = 4
farmersdelight:minced_beef = 5
farmersdelight:mixed_salad = 5
farmersdelight:mushroom_rice = 5
farmersdelight:mutton_chops = 5
farmersdelight:mutton_wrap = 5
farmersdelight:nether_salad = 13
farmersdelight:netherite_knife = 1250
farmersdelight:noodle_soup = 5
farmersdelight:oak_cabinet = 12
farmersdelight:onion = 5
farmersdelight:onion_crate = 5
farmersdelight:orange_canvas_sign = 5
farmersdelight:orange_hanging_canvas_sign = 5
farmersdelight:organic_compost = 5
farmersdelight:pasta_with_meatballs = 5
farmersdelight:pasta_with_mutton_chop = 5
farmersdelight:pie_crust = 5
farmersdelight:pink_canvas_sign = 5
farmersdelight:pink_hanging_canvas_sign = 5
farmersdelight:potato_crate = 18
farmersdelight:pumpkin_slice = 5
farmersdelight:pumpkin_soup = 5
farmersdelight:purple_canvas_sign = 5
farmersdelight:purple_hanging_canvas_sign = 5
farmersdelight:ratatouille = 5
farmersdelight:raw_pasta = 5
farmersdelight:red_canvas_sign = 5
farmersdelight:red_hanging_canvas_sign = 5
farmersdelight:red_mushroom_colony = 5
farmersdelight:rice = 5
farmersdelight:rice_bag = 5
farmersdelight:rice_bale = 5
farmersdelight:rice_panicle = 5
farmersdelight:rice_roll_medley_block = 5
farmersdelight:rich_soil = 5
farmersdelight:rich_soil_farmland = 5
farmersdelight:roast_chicken = 5
farmersdelight:roast_chicken_block = 5
farmersdelight:roasted_mutton_chops = 5
farmersdelight:rope = 5
farmersdelight:rotten_tomato = 5
farmersdelight:safety_net = 5
farmersdelight:salmon_roll = 5
farmersdelight:salmon_slice = 5
farmersdelight:sandy_shrub = 5
farmersdelight:shepherds_pie = 5
farmersdelight:shepherds_pie_block = 5
farmersdelight:skillet = 5
farmersdelight:smoked_ham = 5
farmersdelight:spruce_cabinet = 12
farmersdelight:squid_ink_pasta = 5
farmersdelight:steak_and_potatoes = 5
farmersdelight:stove = 5
farmersdelight:straw = 5
farmersdelight:straw_bale = 5
farmersdelight:stuffed_potato = 5
farmersdelight:stuffed_pumpkin = 5
farmersdelight:stuffed_pumpkin_block = 5
farmersdelight:sweet_berry_cheesecake = 5
farmersdelight:sweet_berry_cheesecake_slice = 5
farmersdelight:sweet_berry_cookie = 1
farmersdelight:tatami = 5
farmersdelight:tomato = 5
farmersdelight:tomato_crate = 5
farmersdelight:tomato_sauce = 5
farmersdelight:tomato_seeds = 5
farmersdelight:tree_bark = 5
farmersdelight:vegetable_noodles = 5
farmersdelight:vegetable_soup = 5
farmersdelight:warped_cabinet = 12
farmersdelight:wheat_dough = 5
farmersdelight:white_canvas_sign = 5
farmersdelight:white_hanging_canvas_sign = 5
farmersdelight:wild_beetroots = 5
farmersdelight:wild_cabbages = 5
farmersdelight:wild_carrots = 5
farmersdelight:wild_onions = 5
farmersdelight:wild_potatoes = 5
farmersdelight:wild_rice = 5
farmersdelight:wild_tomatoes = 5
farmersdelight:yellow_canvas_sign = 5
farmersdelight:yellow_hanging_canvas_sign = 5
kingdoms:mage_dress = 360
kingdoms:mage_hat = 39
kingdoms:mage_staff = 25
kingdoms:paladin_armor = 74
kingdoms:paladin_circlet = 47
kingdoms:paladin_shield = 360
kingdoms:paladin_sword = 140
kotost_alchemy:alchemy_table = 80
kotost_alchemy:poison_vial = 80
kotost_gems:citrine_0 = 36
kotost_gems:citrine_1 = 108
kotost_gems:citrine_2 = 324
kotost_gems:citrine_3 = 972
kotost_gems:citrine_4 = 2916
kotost_gems:citrine_5 = 8748
kotost_gems:iriscite_0 = 36
kotost_gems:iriscite_1 = 108
kotost_gems:iriscite_2 = 324
kotost_gems:iriscite_3 = 972
kotost_gems:iriscite_4 = 2916
kotost_gems:iriscite_5 = 8748
kotost_gems:jade_0 = 36
kotost_gems:jade_1 = 108
kotost_gems:jade_2 = 324
kotost_gems:jade_3 = 972
kotost_gems:jade_4 = 2916
kotost_gems:jade_5 = 8748
kotost_gems:ruby_0 = 36
kotost_gems:ruby_1 = 108
kotost_gems:ruby_2 = 324
kotost_gems:ruby_3 = 972
kotost_gems:ruby_4 = 2916
kotost_gems:ruby_5 = 8748
kotost_gems:sapphire_0 = 36
kotost_gems:sapphire_1 = 108
kotost_gems:sapphire_2 = 324
kotost_gems:sapphire_3 = 972
kotost_gems:sapphire_4 = 2916
kotost_gems:sapphire_5 = 8748
kotost_gems:vacucite_3 = 972
kotost_highlands:amber_leaves = 80
kotost_highlands:blush_leaves = 80
kotost_highlands:rowan_leaves = 80
kotost_jewelry:armored_quiver = 48
kotost_jewelry:arsonist_necklace = 160
kotost_jewelry:assassin_necklace = 16
kotost_jewelry:bone_quiver = 27
kotost_jewelry:copper_ring = 4
kotost_jewelry:diamond_quiver = 321
kotost_jewelry:fiery_quiver = 57
kotost_jewelry:fisherman_necklace = 20
kotost_jewelry:gilded_quiver = 75
kotost_jewelry:golden_ring = 8
kotost_jewelry:healer_necklace = 74
kotost_jewelry:healing_quiver = 201
kotost_jewelry:iron_ring = 4
kotost_jewelry:quiver = 21
kotost_jewelry:scholar_necklace = 39
kotost_jewelry:silent_quiver = 27
kotost_jewelry:simple_necklace = 16
kotost_jewelry:toxic_quiver = 45
kotost_jewelry:traveler_necklace = 16
kotost_keepsakes:bunny_hoppers = 662
kotost_keepsakes:feral_claws = 1042
kotost_keepsakes:shock_pendant = 654
kotost_mage_items:mage_dress = 2500
kotost_mage_items:mage_hat = 1500
kotost_mage_items:mage_staff = 2000
kotost_mill:gear = 37
kotost_mill:mill = 9
kotost_mill:shaft = 37
kotost_mill:wheel = 5
kotost_skilltree:armored_quiver = 48
kotost_skilltree:arsonist_necklace = 160
kotost_skilltree:assassin_necklace = 16
kotost_skilltree:bone_quiver = 27
kotost_skilltree:copper_ring = 4
kotost_skilltree:diamond_quiver = 321
kotost_skilltree:fiery_quiver = 57
kotost_skilltree:fisherman_necklace = 20
kotost_skilltree:gilded_quiver = 75
kotost_skilltree:golden_ring = 8
kotost_skilltree:healer_necklace = 74
kotost_skilltree:healing_quiver = 201
kotost_skilltree:iron_ring = 4
kotost_skilltree:quiver = 21
kotost_skilltree:scholar_necklace = 39
kotost_skilltree:silent_quiver = 27
kotost_skilltree:simple_necklace = 16
kotost_skilltree:toxic_quiver = 45
kotost_skilltree:traveler_necklace = 16
minecraft:acacia_boat = 5
minecraft:acacia_button = 1
minecraft:acacia_chest_boat = 13
minecraft:acacia_door = 2
minecraft:acacia_fence = 2
minecraft:acacia_fence_gate = 6
minecraft:acacia_hanging_sign = 5
minecraft:acacia_leaves = 1
minecraft:acacia_log = 4 ; Акациевое бревно
minecraft:acacia_planks = 1 ; Акациевые доски
minecraft:acacia_pressure_plate = 2
minecraft:acacia_sapling = 3 ; Саженец акации
minecraft:acacia_shelf = 5
minecraft:acacia_sign = 2
minecraft:acacia_slab = 1
minecraft:acacia_stairs = 1
minecraft:acacia_trapdoor = 3
minecraft:acacia_wood = 5
minecraft:activator_rail = 10
minecraft:allium = 10 ; Лук-слизун
minecraft:amethyst_block = 24 ; Аметистовый блок
minecraft:amethyst_cluster = 5
minecraft:amethyst_shard = 6 ; Осколок аметиста
minecraft:ancient_debris = 230 ; Древние обломки
minecraft:andesite = 1 ; Андезит
minecraft:andesite_slab = 1
minecraft:andesite_stairs = 1
minecraft:andesite_wall = 1
minecraft:angler_pottery_sherd = 5
minecraft:anvil = 300 ; Наковальня
minecraft:apple = 4 ; Яблоко
minecraft:archer_pottery_sherd = 5
minecraft:armadillo_scute = 20 ; Щиток броненосца
minecraft:armor_stand = 10 ; Стойка для брони
minecraft:arms_up_pottery_sherd = 5
minecraft:arrow = 1 ; Стрела
minecraft:axolotl_bucket = 5
minecraft:azalea = 6 ; Азалия
minecraft:azalea_leaves = 1
minecraft:azure_bluet = 8 ; Хаустония серая
minecraft:baked_potato = 4 ; Печёный картофель
minecraft:bamboo = 1 ; Бамбук
minecraft:bamboo_block = 9
minecraft:bamboo_button = 2
minecraft:bamboo_chest_raft = 5
minecraft:bamboo_door = 5
minecraft:bamboo_fence = 2
minecraft:bamboo_fence_gate = 5
minecraft:bamboo_hanging_sign = 5
minecraft:bamboo_mosaic = 5
minecraft:bamboo_mosaic_slab = 2
minecraft:bamboo_mosaic_stairs = 2
minecraft:bamboo_planks = 1
minecraft:bamboo_pressure_plate = 5
minecraft:bamboo_raft = 5
minecraft:bamboo_shelf = 5
minecraft:bamboo_sign = 5
minecraft:bamboo_slab = 2
minecraft:bamboo_stairs = 2
minecraft:bamboo_trapdoor = 5
minecraft:barrel = 8 ; Бочка
minecraft:basalt = 1 ; Базальт
minecraft:beacon = 9000 ; Маяк
minecraft:bee_nest = 5
minecraft:beef = 4 ; Сырая говядина
minecraft:beehive = 5
minecraft:beetroot = 2 ; Свёкла
minecraft:beetroot_seeds = 1 ; Семена свёклы
minecraft:beetroot_soup = 10 ; Борщ
minecraft:bell = 400 ; Колокол
minecraft:big_dripleaf = 5
minecraft:birch_boat = 5
minecraft:birch_button = 1
minecraft:birch_chest_boat = 13
minecraft:birch_door = 2
minecraft:birch_fence = 2
minecraft:birch_fence_gate = 6
minecraft:birch_hanging_sign = 5
minecraft:birch_leaves = 1
minecraft:birch_log = 4 ; Берёзовое бревно
minecraft:birch_planks = 1 ; Берёзовые доски
minecraft:birch_pressure_plate = 2
minecraft:birch_sapling = 3 ; Саженец берёзы
minecraft:birch_shelf = 5
minecraft:birch_sign = 2
minecraft:birch_slab = 1
minecraft:birch_stairs = 1
minecraft:birch_trapdoor = 3
minecraft:birch_wood = 5
minecraft:black_banner = 5
minecraft:black_bed = 5
minecraft:black_bundle = 5
minecraft:black_candle = 13
minecraft:black_carpet = 2
minecraft:black_concrete = 5
minecraft:black_concrete_powder = 1
minecraft:black_concrete_slab = 2
minecraft:black_concrete_stairs = 2
minecraft:black_cushion = 5
minecraft:black_dye = 3 ; Чёрный краситель
minecraft:black_glazed_terracotta = 5
minecraft:black_harness = 5
minecraft:black_shulker_box = 350
minecraft:black_stained_glass = 2
minecraft:black_stained_glass_pane = 1
minecraft:black_terracotta = 2
minecraft:black_wool = 5
minecraft:black_wool_slab = 2
minecraft:black_wool_stairs = 2
minecraft:blackstone = 1 ; Чернокамень
minecraft:blackstone_slab = 1
minecraft:blackstone_stairs = 1
minecraft:blackstone_wall = 1
minecraft:blade_pottery_sherd = 5
minecraft:blast_furnace = 60 ; Плавильная печь
minecraft:blaze_powder = 12 ; Огненный порошок
minecraft:blaze_rod = 25 ; Огненный стержень
minecraft:blue_banner = 5
minecraft:blue_bed = 5
minecraft:blue_bundle = 5
minecraft:blue_candle = 16
minecraft:blue_carpet = 2
minecraft:blue_concrete = 5
minecraft:blue_concrete_powder = 1
minecraft:blue_concrete_slab = 2
minecraft:blue_concrete_stairs = 2
minecraft:blue_cushion = 5
minecraft:blue_dye = 6 ; Синий краситель
minecraft:blue_egg = 5
minecraft:blue_glazed_terracotta = 5
minecraft:blue_harness = 5
minecraft:blue_ice = 20 ; Синий лёд
minecraft:blue_orchid = 10 ; Синяя орхидея
minecraft:blue_shulker_box = 350
minecraft:blue_stained_glass = 2
minecraft:blue_stained_glass_pane = 1
minecraft:blue_terracotta = 2
minecraft:blue_wool = 5
minecraft:blue_wool_slab = 2
minecraft:blue_wool_stairs = 2
minecraft:bolt_armor_trim_smithing_template = 640
minecraft:bone = 2 ; Кость
minecraft:bone_block = 9
minecraft:bone_meal = 1 ; Костная мука
minecraft:book = 6 ; Книга
minecraft:bookshelf = 20 ; Книжная полка
minecraft:bordure_indented_banner_pattern = 2
minecraft:bow = 10 ; Лук
minecraft:bowl = 1 ; Миска
minecraft:brain_coral = 5
minecraft:brain_coral_block = 5
minecraft:brain_coral_fan = 5
minecraft:bread = 6 ; Хлеб
minecraft:breeze_rod = 40 ; Стержень вихря
minecraft:brewer_pottery_sherd = 5
minecraft:brewing_stand = 40 ; Варочная стойка
minecraft:brick = 1 ; Кирпич
minecraft:brick_slab = 3
minecraft:brick_stairs = 6
minecraft:brick_wall = 6
minecraft:bricks = 6 ; Кирпичи
minecraft:brown_banner = 5
minecraft:brown_bed = 5
minecraft:brown_bundle = 5
minecraft:brown_candle = 13
minecraft:brown_carpet = 2
minecraft:brown_concrete = 5
minecraft:brown_concrete_powder = 1
minecraft:brown_concrete_slab = 2
minecraft:brown_concrete_stairs = 2
minecraft:brown_cushion = 5
minecraft:brown_dye = 3 ; Коричневый краситель
minecraft:brown_egg = 5
minecraft:brown_glazed_terracotta = 5
minecraft:brown_harness = 5
minecraft:brown_mushroom = 4 ; Коричневый гриб
minecraft:brown_mushroom_block = 5
minecraft:brown_shulker_box = 350
minecraft:brown_stained_glass = 2
minecraft:brown_stained_glass_pane = 1
minecraft:brown_terracotta = 2
minecraft:brown_wool = 5
minecraft:brown_wool_slab = 2
minecraft:brown_wool_stairs = 2
minecraft:brush = 12
minecraft:bubble_coral = 5
minecraft:bubble_coral_block = 5
minecraft:bubble_coral_fan = 5
minecraft:bucket = 30 ; Ведро
minecraft:bundle = 7
minecraft:burn_pottery_sherd = 5
minecraft:bush = 5
minecraft:cactus = 3 ; Кактус
minecraft:cactus_flower = 5
minecraft:cake = 30 ; Торт
minecraft:calcite = 2 ; Кальцит
minecraft:calibrated_sculk_sensor = 5
minecraft:campfire = 10 ; Костёр
minecraft:candle = 10
minecraft:carrot = 2 ; Морковь
minecraft:carrot_on_a_stick = 8
minecraft:cartography_table = 5
minecraft:carved_pumpkin = 5 ; Вырезанная тыква
minecraft:cauldron = 70 ; Котёл
minecraft:chainmail_boots = 48
minecraft:chainmail_chestplate = 48
minecraft:chainmail_helmet = 48
minecraft:chainmail_leggings = 48
minecraft:charcoal = 4 ; Древесный уголь
minecraft:cherry_boat = 5
minecraft:cherry_button = 1
minecraft:cherry_chest_boat = 13
minecraft:cherry_door = 2
minecraft:cherry_fence = 2
minecraft:cherry_fence_gate = 6
minecraft:cherry_hanging_sign = 5
minecraft:cherry_leaves = 1
minecraft:cherry_log = 5 ; Вишнёвое бревно
minecraft:cherry_planks = 1 ; Вишнёвые доски
minecraft:cherry_pressure_plate = 2
minecraft:cherry_sapling = 6 ; Саженец вишни
minecraft:cherry_shelf = 5
minecraft:cherry_sign = 2
minecraft:cherry_slab = 1
minecraft:cherry_stairs = 1
minecraft:cherry_trapdoor = 3
minecraft:cherry_wood = 6
minecraft:chest = 8 ; Сундук
minecraft:chest_minecart = 58
minecraft:chicken = 3 ; Сырая курица
minecraft:chipped_anvil = 5
minecraft:chiseled_bookshelf = 5
minecraft:chiseled_cinnabar = 5
minecraft:chiseled_copper = 20
minecraft:chiseled_deepslate = 1
minecraft:chiseled_nether_bricks = 5
minecraft:chiseled_polished_blackstone = 1
minecraft:chiseled_quartz_block = 24
minecraft:chiseled_red_sandstone = 4
minecraft:chiseled_resin_bricks = 5
minecraft:chiseled_sandstone = 4
minecraft:chiseled_stone_bricks = 2
minecraft:chiseled_sulfur = 5
minecraft:chiseled_tuff = 1
minecraft:chiseled_tuff_bricks = 1
minecraft:chorus_flower = 5
minecraft:chorus_fruit = 6 ; Плод хоруса
minecraft:cinnabar = 5
minecraft:cinnabar_brick_slab = 2
minecraft:cinnabar_brick_stairs = 2
minecraft:cinnabar_brick_wall = 2
minecraft:cinnabar_bricks = 5
minecraft:cinnabar_slab = 2
minecraft:cinnabar_stairs = 2
minecraft:cinnabar_wall = 2
minecraft:clay = 4 ; Глина
minecraft:clay_ball = 1 ; Комок глины
minecraft:clock = 65 ; Часы
minecraft:closed_eyeblossom = 5
minecraft:coal = 5 ; Уголь
minecraft:coal_block = 45 ; Угольный блок
minecraft:coal_ore = 6 ; Угольная руда
minecraft:coarse_dirt = 1 ; Каменистая земля
minecraft:coast_armor_trim_smithing_template = 640
minecraft:cobbled_deepslate = 1 ; Глубинный булыжник
minecraft:cobbled_deepslate_slab = 1
minecraft:cobbled_deepslate_stairs = 1
minecraft:cobbled_deepslate_wall = 1
minecraft:cobblestone = 1 ; Булыжник
minecraft:cobblestone_slab = 1
minecraft:cobblestone_stairs = 1
minecraft:cobblestone_wall = 1
minecraft:cobweb = 5
minecraft:cocoa_beans = 3 ; Какао-бобы
minecraft:cod = 3 ; Сырая треска
minecraft:cod_bucket = 5
minecraft:comparator = 20 ; Компаратор
minecraft:compass = 45 ; Компас
minecraft:composter = 5
minecraft:conduit = 5000 ; Морской источник
minecraft:cooked_beef = 6 ; Стейк
minecraft:cooked_chicken = 5 ; Жареная курица
minecraft:cooked_cod = 5 ; Жареная треска
minecraft:cooked_mutton = 5 ; Жареная баранина
minecraft:cooked_porkchop = 6 ; Жареная свинина
minecraft:cooked_rabbit = 6 ; Жареная крольчатина
minecraft:cooked_salmon = 6 ; Жареный лосось
minecraft:cookie = 3 ; Печенье
minecraft:copper_axe = 48
minecraft:copper_bars = 3
minecraft:copper_block = 81 ; Медный блок
minecraft:copper_boots = 36
minecraft:copper_bulb = 30 ; Медная лампа
minecraft:copper_chain = 11
minecraft:copper_chest = 80
minecraft:copper_chestplate = 72
minecraft:copper_door = 18
minecraft:copper_golem_statue = 4
minecraft:copper_grate = 20
minecraft:copper_helmet = 45
minecraft:copper_hoe = 4
minecraft:copper_horse_armor = 48
minecraft:copper_ingot = 9 ; Медный слиток
minecraft:copper_lantern = 4
minecraft:copper_leggings = 63
minecraft:copper_nautilus_armor = 48
minecraft:copper_nugget = 1
minecraft:copper_ore = 4 ; Медная руда
minecraft:copper_pickaxe = 48
minecraft:copper_shovel = 4
minecraft:copper_spear = 48
minecraft:copper_sword = 48
minecraft:copper_torch = 4
minecraft:copper_trapdoor = 36
minecraft:cornflower = 8 ; Василёк
minecraft:cracked_deepslate_bricks = 5
minecraft:cracked_deepslate_tiles = 5
minecraft:cracked_nether_bricks = 5
minecraft:cracked_polished_blackstone_bricks = 5
minecraft:cracked_stone_bricks = 5
minecraft:crafter = 120 ; Автокрафтер
minecraft:crafting_table = 4 ; Верстак
minecraft:creaking_heart = 5
minecraft:creeper_banner_pattern = 301
minecraft:creeper_head = 300 ; Голова крипера
minecraft:crimson_button = 1
minecraft:crimson_door = 2
minecraft:crimson_fence = 2
minecraft:crimson_fence_gate = 6
minecraft:crimson_fungus = 6 ; Багровый гриб
minecraft:crimson_hanging_sign = 5
minecraft:crimson_hyphae = 5
minecraft:crimson_nylium = 5
minecraft:crimson_planks = 1 ; Багровые доски
minecraft:crimson_pressure_plate = 2
minecraft:crimson_roots = 5
minecraft:crimson_shelf = 5
minecraft:crimson_sign = 2
minecraft:crimson_slab = 1
minecraft:crimson_stairs = 1
minecraft:crimson_stem = 4 ; Багровый стебель
minecraft:crimson_trapdoor = 3
minecraft:crossbow = 25 ; Арбалет
minecraft:crying_obsidian = 20 ; Плачущий обсидиан
minecraft:cut_copper = 20
minecraft:cut_copper_slab = 10
minecraft:cut_copper_stairs = 20
minecraft:cut_red_sandstone = 4
minecraft:cut_red_sandstone_slab = 2
minecraft:cut_sandstone = 4
minecraft:cut_sandstone_slab = 2
minecraft:cyan_banner = 5
minecraft:cyan_bed = 5
minecraft:cyan_bundle = 5
minecraft:cyan_candle = 15
minecraft:cyan_carpet = 2
minecraft:cyan_concrete = 5
minecraft:cyan_concrete_powder = 1
minecraft:cyan_concrete_slab = 2
minecraft:cyan_concrete_stairs = 2
minecraft:cyan_cushion = 5
minecraft:cyan_dye = 5 ; Бирюзовый краситель
minecraft:cyan_glazed_terracotta = 5
minecraft:cyan_harness = 5
minecraft:cyan_shulker_box = 350
minecraft:cyan_stained_glass = 2
minecraft:cyan_stained_glass_pane = 1
minecraft:cyan_terracotta = 2
minecraft:cyan_wool = 5
minecraft:cyan_wool_slab = 2
minecraft:cyan_wool_stairs = 2
minecraft:damaged_anvil = 5
minecraft:dandelion = 8 ; Одуванчик
minecraft:danger_pottery_sherd = 5
minecraft:dark_oak_boat = 5
minecraft:dark_oak_button = 1
minecraft:dark_oak_chest_boat = 13
minecraft:dark_oak_door = 2
minecraft:dark_oak_fence = 2
minecraft:dark_oak_fence_gate = 6
minecraft:dark_oak_hanging_sign = 5
minecraft:dark_oak_leaves = 1
minecraft:dark_oak_log = 4 ; Бревно тёмного дуба
minecraft:dark_oak_planks = 1 ; Доски тёмного дуба
minecraft:dark_oak_pressure_plate = 2
minecraft:dark_oak_sapling = 4 ; Саженец тёмного дуба
minecraft:dark_oak_shelf = 5
minecraft:dark_oak_sign = 2
minecraft:dark_oak_slab = 1
minecraft:dark_oak_stairs = 1
minecraft:dark_oak_trapdoor = 3
minecraft:dark_oak_wood = 5
minecraft:dark_prismarine = 43
minecraft:dark_prismarine_slab = 21
minecraft:dark_prismarine_stairs = 43
minecraft:daylight_detector = 30 ; Датчик дневного света
minecraft:dead_brain_coral = 5
minecraft:dead_brain_coral_block = 5
minecraft:dead_brain_coral_fan = 5
minecraft:dead_bubble_coral = 5
minecraft:dead_bubble_coral_block = 5
minecraft:dead_bubble_coral_fan = 5
minecraft:dead_bush = 1 ; Мёртвый куст
minecraft:dead_fire_coral = 5
minecraft:dead_fire_coral_block = 5
minecraft:dead_fire_coral_fan = 5
minecraft:dead_horn_coral = 5
minecraft:dead_horn_coral_block = 5
minecraft:dead_horn_coral_fan = 5
minecraft:dead_tube_coral = 5
minecraft:dead_tube_coral_block = 5
minecraft:dead_tube_coral_fan = 5
minecraft:decorated_pot = 4
minecraft:deepslate = 2 ; Глубинный сланец
minecraft:deepslate_brick_slab = 1
minecraft:deepslate_brick_stairs = 1
minecraft:deepslate_brick_wall = 1
minecraft:deepslate_bricks = 1
minecraft:deepslate_coal_ore = 5
minecraft:deepslate_copper_ore = 4
minecraft:deepslate_diamond_ore = 240
minecraft:deepslate_emerald_ore = 90
minecraft:deepslate_gold_ore = 24
minecraft:deepslate_iron_ore = 12
minecraft:deepslate_lapis_ore = 5
minecraft:deepslate_redstone_ore = 5
minecraft:deepslate_tile_slab = 1
minecraft:deepslate_tile_stairs = 1
minecraft:deepslate_tile_wall = 1
minecraft:deepslate_tiles = 1
minecraft:detector_rail = 10
minecraft:diamond = 100 ; Алмаз
minecraft:diamond_axe = 302 ; Алмазный топор
minecraft:diamond_block = 900 ; Алмазный блок
minecraft:diamond_boots = 400 ; Алмазные ботинки
minecraft:diamond_chestplate = 800 ; Алмазный нагрудник
minecraft:diamond_helmet = 500 ; Алмазный шлем
minecraft:diamond_hoe = 202 ; Алмазная мотыга
minecraft:diamond_horse_armor = 600 ; Алмазная конская броня
minecraft:diamond_leggings = 700 ; Алмазные поножи
minecraft:diamond_nautilus_armor = 240
minecraft:diamond_ore = 110 ; Алмазная руда
minecraft:diamond_pickaxe = 302 ; Алмазная кирка
minecraft:diamond_shovel = 102 ; Алмазная лопата
minecraft:diamond_spear = 240
minecraft:diamond_sword = 201 ; Алмазный меч
minecraft:diorite = 1 ; Диорит
minecraft:diorite_slab = 1
minecraft:diorite_stairs = 1
minecraft:diorite_wall = 1
minecraft:dirt = 1 ; Земля
minecraft:disc_fragment_5 = 300 ; Фрагмент пластинки
minecraft:dispenser = 15 ; Раздатчик
minecraft:dragon_breath = 120 ; Дыхание дракона
minecraft:dragon_egg = 50000 ; Яйцо дракона
minecraft:dragon_head = 5000 ; Голова дракона
minecraft:dried_ghast = 482
minecraft:dried_kelp = 1 ; Сушёная ламинария
minecraft:dried_kelp_block = 9
minecraft:dripstone_block = 2 ; Блок капельника
minecraft:dropper = 10 ; Выбрасыватель
minecraft:dune_armor_trim_smithing_template = 640
minecraft:echo_shard = 400 ; Осколок эха
minecraft:egg = 2 ; Яйцо
minecraft:elytra = 12000 ; Элитры
minecraft:emerald = 60 ; Изумруд
minecraft:emerald_block = 540 ; Изумрудный блок
minecraft:emerald_ore = 70 ; Изумрудная руда
minecraft:enchanted_golden_apple = 3000 ; Зачарованное золотое яблоко
minecraft:enchanting_table = 450 ; Стол зачарований
minecraft:end_crystal = 300 ; Кристалл Края
minecraft:end_rod = 30 ; Стержень Края
minecraft:end_stone = 2 ; Эндерняк
minecraft:end_stone_brick_slab = 1
minecraft:end_stone_brick_stairs = 2
minecraft:end_stone_brick_wall = 2
minecraft:end_stone_bricks = 2
minecraft:ender_chest = 150 ; Эндер-сундук
minecraft:ender_eye = 40 ; Око Края
minecraft:ender_pearl = 25 ; Жемчуг Края
minecraft:experience_bottle = 30 ; Пузырёк опыта
minecraft:explorer_pottery_sherd = 5
minecraft:exposed_chiseled_copper = 4
minecraft:exposed_copper = 4
minecraft:exposed_copper_bars = 4
minecraft:exposed_copper_bulb = 4
minecraft:exposed_copper_chain = 4
minecraft:exposed_copper_chest = 4
minecraft:exposed_copper_door = 4
minecraft:exposed_copper_golem_statue = 4
minecraft:exposed_copper_grate = 4
minecraft:exposed_copper_lantern = 4
minecraft:exposed_copper_trapdoor = 4
minecraft:exposed_cut_copper = 4
minecraft:exposed_cut_copper_slab = 4
minecraft:exposed_cut_copper_stairs = 4
minecraft:exposed_lightning_rod = 5
minecraft:eye_armor_trim_smithing_template = 640
minecraft:feather = 2 ; Перо
minecraft:fermented_spider_eye = 8 ; Приготовленный паучий глаз
minecraft:fern = 1 ; Папоротник
minecraft:field_masoned_banner_pattern = 7
minecraft:fire_charge = 5
minecraft:fire_coral = 5
minecraft:fire_coral_block = 5
minecraft:fire_coral_fan = 5
minecraft:firefly_bush = 5
minecraft:firework_rocket = 2
minecraft:firework_star = 5
minecraft:fishing_rod = 6 ; Удочка
minecraft:fletching_table = 5
minecraft:flint = 2 ; Кремень
minecraft:flint_and_steel = 12 ; Огниво
minecraft:flow_armor_trim_smithing_template = 640
minecraft:flow_banner_pattern = 5
minecraft:flow_pottery_sherd = 5
minecraft:flower_banner_pattern = 9
minecraft:flower_pot = 3
minecraft:flowering_azalea = 8 ; Цветущая азалия
minecraft:flowering_azalea_leaves = 1
minecraft:friend_pottery_sherd = 5
minecraft:furnace = 8 ; Печь
minecraft:furnace_minecart = 58
minecraft:ghast_tear = 60 ; Слеза гаста
minecraft:gilded_blackstone = 5
minecraft:glass = 2 ; Стекло
minecraft:glass_bottle = 1 ; Стеклянная бутылка
minecraft:glass_pane = 1
minecraft:glistering_melon_slice = 20 ; Сверкающий ломтик арбуза
minecraft:globe_banner_pattern = 5
minecraft:glow_berries = 4 ; Светящиеся ягоды
minecraft:glow_ink_sac = 8 ; Светящийся чернильный мешок
minecraft:glow_item_frame = 14
minecraft:glow_lichen = 2 ; Светящийся лишайник
minecraft:glowstone = 12 ; Светокамень
minecraft:glowstone_dust = 3 ; Светопыль
minecraft:goat_horn = 250 ; Козий рог
minecraft:gold_block = 162 ; Золотой блок
minecraft:gold_ingot = 18 ; Золотой слиток
minecraft:gold_nugget = 2 ; Золотой самородок
minecraft:gold_ore = 14 ; Золотая руда
minecraft:golden_apple = 140 ; Золотое яблоко
minecraft:golden_axe = 48
minecraft:golden_boots = 72
minecraft:golden_carrot = 25 ; Золотая морковь
minecraft:golden_chestplate = 120 ; Золотой нагрудник
minecraft:golden_dandelion = 24
minecraft:golden_helmet = 75 ; Золотой шлем
minecraft:golden_hoe = 24
minecraft:golden_horse_armor = 150 ; Золотая конская броня
minecraft:golden_leggings = 126
minecraft:golden_nautilus_armor = 48
minecraft:golden_pickaxe = 46 ; Золотая кирка
minecraft:golden_shovel = 24
minecraft:golden_spear = 48
minecraft:golden_sword = 48
minecraft:granite = 1 ; Гранит
minecraft:granite_slab = 1
minecraft:granite_stairs = 1
minecraft:granite_wall = 1
minecraft:grass_block = 2 ; Блок травы
minecraft:gravel = 1 ; Гравий
minecraft:gray_banner = 5
minecraft:gray_bed = 5
minecraft:gray_bundle = 5
minecraft:gray_candle = 13
minecraft:gray_carpet = 2
minecraft:gray_concrete = 5
minecraft:gray_concrete_powder = 1
minecraft:gray_concrete_slab = 2
minecraft:gray_concrete_stairs = 2
minecraft:gray_cushion = 5
minecraft:gray_dye = 3 ; Серый краситель
minecraft:gray_glazed_terracotta = 5
minecraft:gray_harness = 5
minecraft:gray_shulker_box = 350
minecraft:gray_stained_glass = 2
minecraft:gray_stained_glass_pane = 1
minecraft:gray_terracotta = 2
minecraft:gray_wool = 5
minecraft:gray_wool_slab = 2
minecraft:gray_wool_stairs = 2
minecraft:green_banner = 5
minecraft:green_bed = 5
minecraft:green_bundle = 5
minecraft:green_candle = 14
minecraft:green_carpet = 2
minecraft:green_concrete = 5
minecraft:green_concrete_powder = 1
minecraft:green_concrete_slab = 2
minecraft:green_concrete_stairs = 2
minecraft:green_cushion = 5
minecraft:green_dye = 4 ; Зелёный краситель
minecraft:green_glazed_terracotta = 5
minecraft:green_harness = 5
minecraft:green_shulker_box = 350
minecraft:green_stained_glass = 2
minecraft:green_stained_glass_pane = 1
minecraft:green_terracotta = 2
minecraft:green_wool = 5
minecraft:green_wool_slab = 2
minecraft:green_wool_stairs = 2
minecraft:grindstone = 5
minecraft:gunpowder = 5 ; Порох
minecraft:guster_banner_pattern = 5
minecraft:guster_pottery_sherd = 5
minecraft:hanging_roots = 5
minecraft:hay_block = 18 ; Сноп сена
minecraft:heart_of_the_sea = 600 ; Сердце моря
minecraft:heart_pottery_sherd = 5
minecraft:heartbreak_pottery_sherd = 5
minecraft:heavy_core = 1500 ; Тяжёлое ядро
minecraft:heavy_weighted_pressure_plate = 18
minecraft:honey_block = 32 ; Блок мёда
minecraft:honey_bottle = 8 ; Бутылочка мёда
minecraft:honeycomb = 8 ; Пчелиные соты
minecraft:honeycomb_block = 32
minecraft:hopper = 60 ; Воронка
minecraft:hopper_minecart = 110
minecraft:horn_coral = 5
minecraft:horn_coral_block = 5
minecraft:horn_coral_fan = 5
minecraft:host_armor_trim_smithing_template = 640
minecraft:howl_pottery_sherd = 5
minecraft:ice = 2 ; Лёд
minecraft:ink_sac = 3 ; Чернильный мешок
minecraft:iron_axe = 31 ; Железный топор
minecraft:iron_bars = 3
minecraft:iron_block = 81 ; Железный блок
minecraft:iron_boots = 40 ; Железные ботинки
minecraft:iron_chain = 11
minecraft:iron_chestplate = 80 ; Железный нагрудник
minecraft:iron_door = 18
minecraft:iron_helmet = 50 ; Железный шлем
minecraft:iron_hoe = 22 ; Железная мотыга
minecraft:iron_horse_armor = 120 ; Железная конская броня
minecraft:iron_ingot = 9 ; Железный слиток
minecraft:iron_leggings = 70 ; Железные поножи
minecraft:iron_nautilus_armor = 48
minecraft:iron_nugget = 1 ; Железный самородок
minecraft:iron_ore = 10 ; Железная руда
minecraft:iron_pickaxe = 32 ; Железная кирка
minecraft:iron_shovel = 12 ; Железная лопата
minecraft:iron_spear = 48
minecraft:iron_sword = 21 ; Железный меч
minecraft:iron_trapdoor = 36
minecraft:item_frame = 6 ; Рамка
minecraft:jack_o_lantern = 7 ; Светильник Джека
minecraft:jukebox = 120 ; Проигрыватель
minecraft:jungle_boat = 5
minecraft:jungle_button = 1
minecraft:jungle_chest_boat = 13
minecraft:jungle_door = 2
minecraft:jungle_fence = 2
minecraft:jungle_fence_gate = 6
minecraft:jungle_hanging_sign = 5
minecraft:jungle_leaves = 1
minecraft:jungle_log = 4 ; Бревно тропического дерева
minecraft:jungle_planks = 1 ; Доски тропического дерева
minecraft:jungle_pressure_plate = 2
minecraft:jungle_sapling = 4 ; Саженец тропического дерева
minecraft:jungle_shelf = 5
minecraft:jungle_sign = 2
minecraft:jungle_slab = 1
minecraft:jungle_stairs = 1
minecraft:jungle_trapdoor = 3
minecraft:jungle_wood = 5
minecraft:kelp = 1 ; Ламинария
minecraft:ladder = 2 ; Лестница
minecraft:lantern = 12 ; Фонарь
minecraft:lapis_block = 54 ; Лазуритовый блок
minecraft:lapis_lazuli = 6 ; Лазурит
minecraft:lapis_ore = 20 ; Лазуритовая руда
minecraft:large_amethyst_bud = 5
minecraft:large_fern = 5
minecraft:lava_bucket = 40 ; Ведро лавы
minecraft:lead = 10 ; Поводок
minecraft:leaf_litter = 5
minecraft:leather = 5 ; Кожа
minecraft:leather_boots = 20
minecraft:leather_chestplate = 40 ; Кожаная куртка
minecraft:leather_helmet = 25 ; Кожаная шапка
minecraft:leather_horse_armor = 35
minecraft:leather_leggings = 35
minecraft:lectern = 5
minecraft:lever = 2
minecraft:light_blue_banner = 5
minecraft:light_blue_bed = 5
minecraft:light_blue_bundle = 5
minecraft:light_blue_candle = 14
minecraft:light_blue_carpet = 2
minecraft:light_blue_concrete = 5
minecraft:light_blue_concrete_powder = 1
minecraft:light_blue_concrete_slab = 2
minecraft:light_blue_concrete_stairs = 2
minecraft:light_blue_cushion = 5
minecraft:light_blue_dye = 4 ; Голубой краситель
minecraft:light_blue_glazed_terracotta = 5
minecraft:light_blue_harness = 5
minecraft:light_blue_shulker_box = 350
minecraft:light_blue_stained_glass = 2
minecraft:light_blue_stained_glass_pane = 1
minecraft:light_blue_terracotta = 2
minecraft:light_blue_wool = 5
minecraft:light_blue_wool_slab = 2
minecraft:light_blue_wool_stairs = 2
minecraft:light_gray_banner = 5
minecraft:light_gray_bed = 5
minecraft:light_gray_bundle = 5
minecraft:light_gray_candle = 13
minecraft:light_gray_carpet = 2
minecraft:light_gray_concrete = 5
minecraft:light_gray_concrete_powder = 1
minecraft:light_gray_concrete_slab = 2
minecraft:light_gray_concrete_stairs = 2
minecraft:light_gray_cushion = 5
minecraft:light_gray_dye = 3 ; Светло-серый краситель
minecraft:light_gray_glazed_terracotta = 5
minecraft:light_gray_harness = 5
minecraft:light_gray_shulker_box = 350
minecraft:light_gray_stained_glass = 2
minecraft:light_gray_stained_glass_pane = 1
minecraft:light_gray_terracotta = 2
minecraft:light_gray_wool = 5
minecraft:light_gray_wool_slab = 2
minecraft:light_gray_wool_stairs = 2
minecraft:light_weighted_pressure_plate = 36
minecraft:lightning_rod = 12 ; Громоотвод
minecraft:lilac = 12 ; Сирень
minecraft:lily_of_the_valley = 10 ; Ландыш
minecraft:lily_pad = 4 ; Кувшинка
minecraft:lime_banner = 5
minecraft:lime_bed = 5
minecraft:lime_bundle = 5
minecraft:lime_candle = 14
minecraft:lime_carpet = 2
minecraft:lime_concrete = 5
minecraft:lime_concrete_powder = 1
minecraft:lime_concrete_slab = 2
minecraft:lime_concrete_stairs = 2
minecraft:lime_cushion = 5
minecraft:lime_dye = 4 ; Лаймовый краситель
minecraft:lime_glazed_terracotta = 5
minecraft:lime_harness = 5
minecraft:lime_shulker_box = 350
minecraft:lime_stained_glass = 2
minecraft:lime_stained_glass_pane = 1
minecraft:lime_terracotta = 2
minecraft:lime_wool = 5
minecraft:lime_wool_slab = 2
minecraft:lime_wool_stairs = 2
minecraft:lodestone = 1100 ; Магнетит
minecraft:loom = 5
minecraft:mace = 2500 ; Булава
minecraft:magenta_banner = 5
minecraft:magenta_bed = 5
minecraft:magenta_bundle = 5
minecraft:magenta_candle = 14
minecraft:magenta_carpet = 2
minecraft:magenta_concrete = 5
minecraft:magenta_concrete_powder = 1
minecraft:magenta_concrete_slab = 2
minecraft:magenta_concrete_stairs = 2
minecraft:magenta_cushion = 5
minecraft:magenta_dye = 4 ; Пурпурный краситель
minecraft:magenta_glazed_terracotta = 5
minecraft:magenta_harness = 5
minecraft:magenta_shulker_box = 350
minecraft:magenta_stained_glass = 2
minecraft:magenta_stained_glass_pane = 1
minecraft:magenta_terracotta = 2
minecraft:magenta_wool = 5
minecraft:magenta_wool_slab = 2
minecraft:magenta_wool_stairs = 2
minecraft:magma_block = 4 ; Магмовый блок
minecraft:magma_cream = 12 ; Сгусток магмы
minecraft:mangrove_boat = 5
minecraft:mangrove_button = 1
minecraft:mangrove_chest_boat = 13
minecraft:mangrove_door = 2
minecraft:mangrove_fence = 2
minecraft:mangrove_fence_gate = 6
minecraft:mangrove_hanging_sign = 5
minecraft:mangrove_leaves = 1
minecraft:mangrove_log = 4 ; Мангровое бревно
minecraft:mangrove_planks = 1 ; Мангровые доски
minecraft:mangrove_pressure_plate = 2
minecraft:mangrove_propagule = 5
minecraft:mangrove_roots = 5
minecraft:mangrove_shelf = 5
minecraft:mangrove_sign = 2
minecraft:mangrove_slab = 1
minecraft:mangrove_stairs = 1
minecraft:mangrove_trapdoor = 3
minecraft:mangrove_wood = 5
minecraft:map = 50 ; Карта
minecraft:medium_amethyst_bud = 5
minecraft:melon = 8 ; Арбуз
minecraft:melon_seeds = 1 ; Семена арбуза
minecraft:melon_slice = 1 ; Ломтик арбуза
minecraft:milk_bucket = 14 ; Ведро молока
minecraft:minecart = 50 ; Вагонетка
minecraft:miner_pottery_sherd = 5
minecraft:mojang_banner_pattern = 3001
minecraft:moss_block = 2 ; Блок мха
minecraft:moss_carpet = 1
minecraft:mossy_cobblestone = 3 ; Замшелый булыжник
minecraft:mossy_cobblestone_slab = 1
minecraft:mossy_cobblestone_stairs = 3
minecraft:mossy_cobblestone_wall = 3
minecraft:mossy_stone_brick_slab = 1
minecraft:mossy_stone_brick_stairs = 3
minecraft:mossy_stone_brick_wall = 3
minecraft:mossy_stone_bricks = 3
minecraft:mourner_pottery_sherd = 5
minecraft:mud = 1 ; Грязь
minecraft:mud_brick_slab = 1
minecraft:mud_brick_stairs = 3
minecraft:mud_brick_wall = 3
minecraft:mud_bricks = 3
minecraft:muddy_mangrove_roots = 5
minecraft:mushroom_stem = 5
minecraft:mushroom_stew = 10 ; Грибной суп
minecraft:music_disc_11 = 600 ; Пластинка «11»
minecraft:music_disc_13 = 500 ; Пластинка «13»
minecraft:music_disc_5 = 2000 ; Пластинка «5»
minecraft:music_disc_blocks = 500 ; Пластинка «blocks»
minecraft:music_disc_bounce = 600
minecraft:music_disc_cat = 500 ; Пластинка «cat»
minecraft:music_disc_chirp = 500 ; Пластинка «chirp»
minecraft:music_disc_creator = 600
minecraft:music_disc_creator_music_box = 600
minecraft:music_disc_far = 500 ; Пластинка «far»
minecraft:music_disc_lava_chicken = 600
minecraft:music_disc_mall = 500 ; Пластинка «mall»
minecraft:music_disc_mellohi = 500 ; Пластинка «mellohi»
minecraft:music_disc_otherside = 1500 ; Пластинка «otherside»
minecraft:music_disc_pigstep = 1500 ; Пластинка «Pigstep»
minecraft:music_disc_precipice = 600
minecraft:music_disc_relic = 1500 ; Пластинка «Relic»
minecraft:music_disc_stal = 500 ; Пластинка «stal»
minecraft:music_disc_strad = 500 ; Пластинка «strad»
minecraft:music_disc_tears = 600
minecraft:music_disc_wait = 500 ; Пластинка «wait»
minecraft:music_disc_ward = 500 ; Пластинка «ward»
minecraft:mutton = 3 ; Сырая баранина
minecraft:mycelium = 6 ; Мицелий
minecraft:name_tag = 120 ; Бирка
minecraft:nautilus_shell = 80 ; Раковина наутилуса
minecraft:nether_brick = 5
minecraft:nether_brick_fence = 2
minecraft:nether_brick_slab = 2
minecraft:nether_brick_stairs = 2
minecraft:nether_brick_wall = 2
minecraft:nether_bricks = 5
minecraft:nether_gold_ore = 10 ; Незерская золотая руда
minecraft:nether_quartz_ore = 8 ; Кварцевая руда
minecraft:nether_sprouts = 5
minecraft:nether_star = 8000 ; Звезда Незера
minecraft:nether_wart = 6 ; Незерский нарост
minecraft:nether_wart_block = 54
minecraft:netherite_axe = 1400 ; Незеритовый топор
minecraft:netherite_block = 9000 ; Незеритовый блок
minecraft:netherite_boots = 1600 ; Незеритовые ботинки
minecraft:netherite_chestplate = 2000 ; Незеритовый нагрудник
minecraft:netherite_helmet = 1700 ; Незеритовый шлем
minecraft:netherite_hoe = 1250
minecraft:netherite_horse_armor = 1250
minecraft:netherite_ingot = 1000 ; Незеритовый слиток
minecraft:netherite_leggings = 1900 ; Незеритовые поножи
minecraft:netherite_nautilus_armor = 1250
minecraft:netherite_pickaxe = 1400 ; Незеритовая кирка
minecraft:netherite_scrap = 232 ; Незеритовый лом
minecraft:netherite_shovel = 1200 ; Незеритовая лопата
minecraft:netherite_spear = 1250
minecraft:netherite_sword = 1300 ; Незеритовый меч
minecraft:netherite_upgrade_smithing_template = 1500 ; Шаблон «Незеритовое улучшение»
minecraft:netherrack = 1 ; Незерак
minecraft:note_block = 12 ; Нотный блок
minecraft:oak_boat = 5
minecraft:oak_button = 1
minecraft:oak_chest_boat = 13
minecraft:oak_door = 2
minecraft:oak_fence = 2
minecraft:oak_fence_gate = 6
minecraft:oak_hanging_sign = 5
minecraft:oak_leaves = 1 ; Дубовая листва
minecraft:oak_log = 4 ; Дубовое бревно
minecraft:oak_planks = 1 ; Дубовые доски
minecraft:oak_pressure_plate = 2
minecraft:oak_sapling = 3 ; Саженец дуба
minecraft:oak_shelf = 5
minecraft:oak_sign = 2
minecraft:oak_slab = 1
minecraft:oak_stairs = 1
minecraft:oak_trapdoor = 3
minecraft:oak_wood = 5
minecraft:observer = 15 ; Наблюдатель
minecraft:obsidian = 12 ; Обсидиан
minecraft:ochre_froglight = 5
minecraft:ominous_trial_key = 500 ; Зловещий ключ испытаний
minecraft:open_eyeblossom = 5
minecraft:orange_banner = 5
minecraft:orange_bed = 5
minecraft:orange_bundle = 5
minecraft:orange_candle = 13
minecraft:orange_carpet = 2
minecraft:orange_concrete = 5
minecraft:orange_concrete_powder = 1
minecraft:orange_concrete_slab = 2
minecraft:orange_concrete_stairs = 2
minecraft:orange_cushion = 5
minecraft:orange_dye = 3 ; Оранжевый краситель
minecraft:orange_glazed_terracotta = 5
minecraft:orange_harness = 5
minecraft:orange_poplar_leaves = 1
minecraft:orange_shulker_box = 350
minecraft:orange_stained_glass = 2
minecraft:orange_stained_glass_pane = 1
minecraft:orange_terracotta = 2
minecraft:orange_tulip = 8 ; Оранжевый тюльпан
minecraft:orange_wool = 5
minecraft:orange_wool_slab = 2
minecraft:orange_wool_stairs = 2
minecraft:oxeye_daisy = 8 ; Нивяник
minecraft:oxidized_chiseled_copper = 4
minecraft:oxidized_copper = 4
minecraft:oxidized_copper_bars = 4
minecraft:oxidized_copper_bulb = 4
minecraft:oxidized_copper_chain = 4
minecraft:oxidized_copper_chest = 4
minecraft:oxidized_copper_door = 4
minecraft:oxidized_copper_golem_statue = 4
minecraft:oxidized_copper_grate = 4
minecraft:oxidized_copper_lantern = 4
minecraft:oxidized_copper_trapdoor = 4
minecraft:oxidized_cut_copper = 4
minecraft:oxidized_cut_copper_slab = 4
minecraft:oxidized_cut_copper_stairs = 4
minecraft:oxidized_lightning_rod = 5
minecraft:packed_ice = 6 ; Плотный лёд
minecraft:packed_mud = 3
minecraft:painting = 6 ; Картина
minecraft:pale_hanging_moss = 5
minecraft:pale_moss_block = 5
minecraft:pale_moss_carpet = 2
minecraft:pale_oak_boat = 5
minecraft:pale_oak_button = 2
minecraft:pale_oak_chest_boat = 5
minecraft:pale_oak_door = 5
minecraft:pale_oak_fence = 2
minecraft:pale_oak_fence_gate = 5
minecraft:pale_oak_hanging_sign = 5
minecraft:pale_oak_leaves = 1
minecraft:pale_oak_log = 5 ; Бревно бледного дуба
minecraft:pale_oak_planks = 1
minecraft:pale_oak_pressure_plate = 5
minecraft:pale_oak_sapling = 5
minecraft:pale_oak_shelf = 5
minecraft:pale_oak_sign = 5
minecraft:pale_oak_slab = 2
minecraft:pale_oak_stairs = 2
minecraft:pale_oak_trapdoor = 5
minecraft:pale_oak_wood = 6
minecraft:paper = 1 ; Бумага
minecraft:pearlescent_froglight = 5
minecraft:peony = 12 ; Пион
minecraft:phantom_membrane = 20 ; Мембрана фантома
minecraft:piglin_banner_pattern = 5
minecraft:piglin_head = 5
minecraft:pink_banner = 5
minecraft:pink_bed = 5
minecraft:pink_bundle = 5
minecraft:pink_candle = 13
minecraft:pink_carpet = 2
minecraft:pink_concrete = 5
minecraft:pink_concrete_powder = 1
minecraft:pink_concrete_slab = 2
minecraft:pink_concrete_stairs = 2
minecraft:pink_cushion = 5
minecraft:pink_dye = 3 ; Розовый краситель
minecraft:pink_glazed_terracotta = 5
minecraft:pink_harness = 5
minecraft:pink_petals = 6 ; Розовые лепестки
minecraft:pink_shulker_box = 350
minecraft:pink_stained_glass = 2
minecraft:pink_stained_glass_pane = 1
minecraft:pink_terracotta = 2
minecraft:pink_tulip = 8 ; Розовый тюльпан
minecraft:pink_wool = 5
minecraft:pink_wool_slab = 2
minecraft:pink_wool_stairs = 2
minecraft:piston = 20 ; Поршень
minecraft:pitcher_plant = 30 ; Кувшиночник
minecraft:pitcher_pod = 5
minecraft:plenty_pottery_sherd = 5
minecraft:podzol = 2 ; Подзол
minecraft:pointed_dripstone = 1 ; Капельник
minecraft:poisonous_potato = 1 ; Ядовитый картофель
minecraft:polished_andesite = 1
minecraft:polished_andesite_slab = 1
minecraft:polished_andesite_stairs = 1
minecraft:polished_basalt = 1
minecraft:polished_blackstone = 1
minecraft:polished_blackstone_brick_slab = 1
minecraft:polished_blackstone_brick_stairs = 1
minecraft:polished_blackstone_brick_wall = 1
minecraft:polished_blackstone_bricks = 1
minecraft:polished_blackstone_button = 1
minecraft:polished_blackstone_pressure_plate = 2
minecraft:polished_blackstone_slab = 1
minecraft:polished_blackstone_stairs = 1
minecraft:polished_blackstone_wall = 1
minecraft:polished_cinnabar = 5
minecraft:polished_cinnabar_slab = 2
minecraft:polished_cinnabar_stairs = 2
minecraft:polished_cinnabar_wall = 2
minecraft:polished_deepslate = 1
minecraft:polished_deepslate_slab = 1
minecraft:polished_deepslate_stairs = 1
minecraft:polished_deepslate_wall = 1
minecraft:polished_diorite = 1
minecraft:polished_diorite_slab = 1
minecraft:polished_diorite_stairs = 1
minecraft:polished_granite = 1
minecraft:polished_granite_slab = 1
minecraft:polished_granite_stairs = 1
minecraft:polished_sulfur = 5
minecraft:polished_sulfur_slab = 2
minecraft:polished_sulfur_stairs = 2
minecraft:polished_sulfur_wall = 2
minecraft:polished_tuff = 1
minecraft:polished_tuff_slab = 1
minecraft:polished_tuff_stairs = 1
minecraft:polished_tuff_wall = 1
minecraft:poplar_boat = 5
minecraft:poplar_button = 2
minecraft:poplar_chest_boat = 5
minecraft:poplar_door = 5
minecraft:poplar_fence = 2
minecraft:poplar_fence_gate = 5
minecraft:poplar_hanging_sign = 5
minecraft:poplar_log = 4
minecraft:poplar_planks = 1
minecraft:poplar_pressure_plate = 5
minecraft:poplar_sapling = 5
minecraft:poplar_shelf = 5
minecraft:poplar_sign = 5
minecraft:poplar_slab = 2
minecraft:poplar_stairs = 2
minecraft:poplar_trapdoor = 5
minecraft:poplar_wood = 4
minecraft:popped_chorus_fruit = 5
minecraft:poppy = 8 ; Мак
minecraft:porkchop = 4 ; Сырая свинина
minecraft:potato = 2 ; Картофель
minecraft:potent_sulfur = 5
minecraft:powder_snow_bucket = 5
minecraft:powered_rail = 20 ; Энергорельсы
minecraft:prismarine = 20 ; Призмарин
minecraft:prismarine_brick_slab = 22
minecraft:prismarine_brick_stairs = 45
minecraft:prismarine_bricks = 45
minecraft:prismarine_crystals = 6 ; Кристаллы призмарина
minecraft:prismarine_shard = 5 ; Осколок призмарина
minecraft:prismarine_slab = 10
minecraft:prismarine_stairs = 20
minecraft:prismarine_wall = 20
minecraft:prize_pottery_sherd = 5
minecraft:pufferfish = 6 ; Иглобрюх
minecraft:pufferfish_bucket = 5
minecraft:pumpkin = 4 ; Тыква
minecraft:pumpkin_pie = 10 ; Тыквенный пирог
minecraft:pumpkin_seeds = 1 ; Семена тыквы
minecraft:purple_banner = 5
minecraft:purple_bed = 5
minecraft:purple_bundle = 5
minecraft:purple_candle = 15
minecraft:purple_carpet = 2
minecraft:purple_concrete = 5
minecraft:purple_concrete_powder = 1
minecraft:purple_concrete_slab = 2
minecraft:purple_concrete_stairs = 2
minecraft:purple_cushion = 5
minecraft:purple_dye = 5 ; Фиолетовый краситель
minecraft:purple_glazed_terracotta = 5
minecraft:purple_harness = 5
minecraft:purple_shulker_box = 350
minecraft:purple_stained_glass = 2
minecraft:purple_stained_glass_pane = 1
minecraft:purple_terracotta = 2
minecraft:purple_wool = 5
minecraft:purple_wool_slab = 2
minecraft:purple_wool_stairs = 2
minecraft:purpur_block = 5
minecraft:purpur_pillar = 5
minecraft:purpur_slab = 2
minecraft:purpur_stairs = 2
minecraft:quartz = 6 ; Кварц Незера
minecraft:quartz_block = 24 ; Кварцевый блок
minecraft:quartz_bricks = 24
minecraft:quartz_pillar = 24
minecraft:quartz_slab = 12
minecraft:quartz_stairs = 24
minecraft:rabbit = 4 ; Сырая крольчатина
minecraft:rabbit_foot = 20 ; Кроличья лапка
minecraft:rabbit_hide = 2 ; Кроличья шкурка
minecraft:rabbit_stew = 20 ; Тушёный кролик
minecraft:rail = 4 ; Рельсы
minecraft:raiser_armor_trim_smithing_template = 640
minecraft:raw_copper = 3 ; Сырая медь
minecraft:raw_copper_block = 27
minecraft:raw_gold = 12 ; Сырое золото
minecraft:raw_gold_block = 108 ; Блок сырого золота
minecraft:raw_iron = 8 ; Сырое железо
minecraft:raw_iron_block = 72 ; Блок сырого железа
minecraft:recovery_compass = 2500 ; Компас восстановления
minecraft:red_banner = 5
minecraft:red_bed = 5
minecraft:red_bundle = 5
minecraft:red_candle = 13
minecraft:red_carpet = 2
minecraft:red_concrete = 5
minecraft:red_concrete_powder = 1
minecraft:red_concrete_slab = 2
minecraft:red_concrete_stairs = 2
minecraft:red_cushion = 5
minecraft:red_dye = 3 ; Красный краситель
minecraft:red_glazed_terracotta = 5
minecraft:red_harness = 5
minecraft:red_mushroom = 4 ; Красный гриб
minecraft:red_mushroom_block = 5
minecraft:red_nether_brick_slab = 2
minecraft:red_nether_brick_stairs = 2
minecraft:red_nether_brick_wall = 2
minecraft:red_nether_bricks = 5
minecraft:red_poplar_leaves = 1
minecraft:red_sand = 1 ; Красный песок
minecraft:red_sandstone = 4 ; Красный песчаник
minecraft:red_sandstone_slab = 2
minecraft:red_sandstone_stairs = 4
minecraft:red_sandstone_wall = 4
minecraft:red_shrub = 5
minecraft:red_shulker_box = 350
minecraft:red_stained_glass = 2
minecraft:red_stained_glass_pane = 1
minecraft:red_terracotta = 2
minecraft:red_tulip = 8 ; Красный тюльпан
minecraft:red_wool = 5
minecraft:red_wool_slab = 2
minecraft:red_wool_stairs = 2
minecraft:redstone = 3 ; Редстоун
minecraft:redstone_block = 27 ; Блок редстоуна
minecraft:redstone_lamp = 20 ; Редстоуновая лампа
minecraft:redstone_ore = 12 ; Редстоуновая руда
minecraft:redstone_torch = 4 ; Редстоуновый факел
minecraft:repeater = 10 ; Повторитель
minecraft:resin_block = 5
minecraft:resin_brick = 5
minecraft:resin_brick_slab = 2
minecraft:resin_brick_stairs = 2
minecraft:resin_brick_wall = 2
minecraft:resin_bricks = 5
minecraft:resin_clump = 5
minecraft:respawn_anchor = 200 ; Якорь возрождения
minecraft:rib_armor_trim_smithing_template = 640
minecraft:rooted_dirt = 5
minecraft:rose_bush = 12 ; Розовый куст
minecraft:rotten_flesh = 1 ; Гнилая плоть
minecraft:saddle = 150 ; Седло
minecraft:salmon = 4 ; Сырой лосось
minecraft:salmon_bucket = 5
minecraft:sand = 1 ; Песок
minecraft:sandstone = 4 ; Песчаник
minecraft:sandstone_slab = 2
minecraft:sandstone_stairs = 4
minecraft:sandstone_wall = 4
minecraft:scaffolding = 2 ; Строительные леса
minecraft:scrape_pottery_sherd = 5
minecraft:sculk = 5
minecraft:sculk_catalyst = 5
minecraft:sculk_sensor = 5
minecraft:sculk_shrieker = 5
minecraft:sculk_vein = 5
minecraft:sea_lantern = 50 ; Морской фонарь
minecraft:sea_pickle = 4 ; Морской огурец
minecraft:seagrass = 1 ; Морская трава
minecraft:sentry_armor_trim_smithing_template = 640
minecraft:shaper_armor_trim_smithing_template = 640
minecraft:sheaf_pottery_sherd = 5
minecraft:shears = 20 ; Ножницы
minecraft:shelf_mushroom = 5
minecraft:shelter_pottery_sherd = 5
minecraft:shield = 20 ; Щит
minecraft:short_dry_grass = 1
minecraft:short_grass = 1 ; Трава
minecraft:shroomlight = 5
minecraft:shulker_box = 320 ; Шалкеровый ящик
minecraft:shulker_shell = 150 ; Панцирь шалкера
minecraft:silence_armor_trim_smithing_template = 640
minecraft:skeleton_skull = 200 ; Череп скелета
minecraft:skull_banner_pattern = 601
minecraft:skull_pottery_sherd = 5
minecraft:slime_ball = 8 ; Слизь
minecraft:slime_block = 72 ; Блок слизи
minecraft:small_amethyst_bud = 5
minecraft:small_dripleaf = 5
minecraft:smithing_table = 5
minecraft:smoker = 15 ; Коптильня
minecraft:smooth_basalt = 5
minecraft:smooth_quartz = 5
minecraft:smooth_quartz_slab = 2
minecraft:smooth_quartz_stairs = 2
minecraft:smooth_red_sandstone = 5
minecraft:smooth_red_sandstone_slab = 2
minecraft:smooth_red_sandstone_stairs = 2
minecraft:smooth_sandstone = 5
minecraft:smooth_sandstone_slab = 2
minecraft:smooth_sandstone_stairs = 2
minecraft:smooth_stone = 3 ; Гладкий камень
minecraft:smooth_stone_slab = 1
minecraft:sniffer_egg = 800 ; Яйцо нюхача
minecraft:snort_pottery_sherd = 5
minecraft:snout_armor_trim_smithing_template = 640
minecraft:snow = 1
minecraft:snow_block = 2 ; Снежный блок
minecraft:snowball = 1 ; Снежок
minecraft:soul_campfire = 5
minecraft:soul_lantern = 5
minecraft:soul_sand = 2 ; Песок душ
minecraft:soul_soil = 2 ; Почва душ
minecraft:soul_torch = 5
minecraft:spectral_arrow = 5 ; Спектральная стрела
minecraft:spider_eye = 3 ; Паучий глаз
minecraft:spire_armor_trim_smithing_template = 640
minecraft:sponge = 60 ; Губка
minecraft:spore_blossom = 30 ; Спороцвет
minecraft:spruce_boat = 5
minecraft:spruce_button = 1
minecraft:spruce_chest_boat = 13
minecraft:spruce_door = 2
minecraft:spruce_fence = 2
minecraft:spruce_fence_gate = 6
minecraft:spruce_hanging_sign = 5
minecraft:spruce_leaves = 1
minecraft:spruce_log = 4 ; Еловое бревно
minecraft:spruce_planks = 1 ; Еловые доски
minecraft:spruce_pressure_plate = 2
minecraft:spruce_sapling = 3 ; Саженец ели
minecraft:spruce_shelf = 5
minecraft:spruce_sign = 2
minecraft:spruce_slab = 1
minecraft:spruce_stairs = 1
minecraft:spruce_trapdoor = 3
minecraft:spruce_wood = 5
minecraft:spyglass = 30 ; Подзорная труба
minecraft:stick = 1 ; Палка
minecraft:sticky_piston = 28 ; Липкий поршень
minecraft:stone = 2 ; Камень
minecraft:stone_axe = 48
minecraft:stone_brick_slab = 1
minecraft:stone_brick_stairs = 2
minecraft:stone_brick_wall = 2
minecraft:stone_bricks = 2 ; Каменные кирпичи
minecraft:stone_button = 2
minecraft:stone_hoe = 5
minecraft:stone_pickaxe = 4 ; Каменная кирка
minecraft:stone_pressure_plate = 4
minecraft:stone_shovel = 5
minecraft:stone_slab = 1
minecraft:stone_spear = 48
minecraft:stone_stairs = 2
minecraft:stone_sword = 3 ; Каменный меч
minecraft:stonecutter = 15
minecraft:straw_bed = 13
minecraft:string = 2 ; Нить
minecraft:stripped_acacia_log = 4
minecraft:stripped_acacia_wood = 4
minecraft:stripped_bamboo_block = 5
minecraft:stripped_birch_log = 4
minecraft:stripped_birch_wood = 4
minecraft:stripped_cherry_log = 4
minecraft:stripped_cherry_wood = 4
minecraft:stripped_crimson_hyphae = 5
minecraft:stripped_crimson_stem = 5
minecraft:stripped_dark_oak_log = 4
minecraft:stripped_dark_oak_wood = 4
minecraft:stripped_jungle_log = 4
minecraft:stripped_jungle_wood = 4
minecraft:stripped_mangrove_log = 4
minecraft:stripped_mangrove_wood = 4
minecraft:stripped_oak_log = 4
minecraft:stripped_oak_wood = 4
minecraft:stripped_pale_oak_log = 4
minecraft:stripped_pale_oak_wood = 4
minecraft:stripped_poplar_log = 4
minecraft:stripped_poplar_wood = 4
minecraft:stripped_spruce_log = 4
minecraft:stripped_spruce_wood = 4
minecraft:stripped_warped_hyphae = 5
minecraft:stripped_warped_stem = 5
minecraft:sugar = 2 ; Сахар
minecraft:sugar_cane = 2 ; Сахарный тростник
minecraft:sulfur = 5
minecraft:sulfur_brick_slab = 2
minecraft:sulfur_brick_stairs = 2
minecraft:sulfur_brick_wall = 2
minecraft:sulfur_bricks = 5
minecraft:sulfur_cube_bucket = 5
minecraft:sulfur_slab = 2
minecraft:sulfur_spike = 5
minecraft:sulfur_stairs = 2
minecraft:sulfur_wall = 2
minecraft:sunflower = 12 ; Подсолнух
minecraft:sweet_berries = 2 ; Сладкие ягоды
minecraft:tadpole_bucket = 5
minecraft:tall_dry_grass = 1
minecraft:tall_grass = 1
minecraft:target = 8 ; Мишень
minecraft:terracotta = 2 ; Терракота
minecraft:tide_armor_trim_smithing_template = 640
minecraft:tinted_glass = 13
minecraft:tnt = 30 ; Динамит
minecraft:tnt_minecart = 80
minecraft:torch = 2 ; Факел
minecraft:torchflower = 30 ; Факелоцвет
minecraft:torchflower_seeds = 5
minecraft:totem_of_undying = 1500 ; Тотем бессмертия
minecraft:trapped_chest = 5
minecraft:trial_key = 150 ; Ключ испытаний
minecraft:trident = 3000 ; Трезубец
minecraft:tripwire_hook = 5
minecraft:tropical_fish = 6 ; Тропическая рыба
minecraft:tropical_fish_bucket = 5
minecraft:tube_coral = 5
minecraft:tube_coral_block = 5
minecraft:tube_coral_fan = 5
minecraft:tuff = 1 ; Туф
minecraft:tuff_brick_slab = 1
minecraft:tuff_brick_stairs = 1
minecraft:tuff_brick_wall = 1
minecraft:tuff_bricks = 1
minecraft:tuff_slab = 1
minecraft:tuff_stairs = 1
minecraft:tuff_wall = 1
minecraft:turtle_egg = 5
minecraft:turtle_helmet = 300 ; Черепаший панцирь
minecraft:turtle_scute = 60 ; Щиток черепахи
minecraft:twisting_vines = 5
minecraft:verdant_froglight = 5
minecraft:vex_armor_trim_smithing_template = 640
minecraft:vine = 1 ; Лианы
minecraft:ward_armor_trim_smithing_template = 640
minecraft:warped_button = 1
minecraft:warped_door = 2
minecraft:warped_fence = 2
minecraft:warped_fence_gate = 6
minecraft:warped_fungus = 6 ; Искажённый гриб
minecraft:warped_fungus_on_a_stick = 12
minecraft:warped_hanging_sign = 5
minecraft:warped_hyphae = 5
minecraft:warped_nylium = 5
minecraft:warped_planks = 1 ; Искажённые доски
minecraft:warped_pressure_plate = 2
minecraft:warped_roots = 5
minecraft:warped_shelf = 5
minecraft:warped_sign = 2
minecraft:warped_slab = 1
minecraft:warped_stairs = 1
minecraft:warped_stem = 4 ; Искажённый стебель
minecraft:warped_trapdoor = 3
minecraft:warped_wart_block = 5
minecraft:water_bucket = 31 ; Ведро воды
minecraft:waxed_chiseled_copper = 23
minecraft:waxed_copper_bars = 6
minecraft:waxed_copper_block = 84
minecraft:waxed_copper_bulb = 33
minecraft:waxed_copper_chain = 14
minecraft:waxed_copper_chest = 83
minecraft:waxed_copper_door = 21
minecraft:waxed_copper_golem_statue = 7
minecraft:waxed_copper_grate = 23
minecraft:waxed_copper_lantern = 7
minecraft:waxed_copper_trapdoor = 39
minecraft:waxed_cut_copper = 23
minecraft:waxed_cut_copper_slab = 13
minecraft:waxed_cut_copper_stairs = 23
minecraft:waxed_exposed_chiseled_copper = 7
minecraft:waxed_exposed_copper = 7
minecraft:waxed_exposed_copper_bars = 7
minecraft:waxed_exposed_copper_bulb = 7
minecraft:waxed_exposed_copper_chain = 7
minecraft:waxed_exposed_copper_chest = 7
minecraft:waxed_exposed_copper_door = 7
minecraft:waxed_exposed_copper_golem_statue = 7
minecraft:waxed_exposed_copper_grate = 7
minecraft:waxed_exposed_copper_lantern = 7
minecraft:waxed_exposed_copper_trapdoor = 7
minecraft:waxed_exposed_cut_copper = 7
minecraft:waxed_exposed_cut_copper_slab = 7
minecraft:waxed_exposed_cut_copper_stairs = 7
minecraft:waxed_exposed_lightning_rod = 8
minecraft:waxed_lightning_rod = 15
minecraft:waxed_oxidized_chiseled_copper = 7
minecraft:waxed_oxidized_copper = 7
minecraft:waxed_oxidized_copper_bars = 7
minecraft:waxed_oxidized_copper_bulb = 7
minecraft:waxed_oxidized_copper_chain = 7
minecraft:waxed_oxidized_copper_chest = 7
minecraft:waxed_oxidized_copper_door = 7
minecraft:waxed_oxidized_copper_golem_statue = 7
minecraft:waxed_oxidized_copper_grate = 7
minecraft:waxed_oxidized_copper_lantern = 7
minecraft:waxed_oxidized_copper_trapdoor = 7
minecraft:waxed_oxidized_cut_copper = 7
minecraft:waxed_oxidized_cut_copper_slab = 7
minecraft:waxed_oxidized_cut_copper_stairs = 7
minecraft:waxed_oxidized_lightning_rod = 8
minecraft:waxed_weathered_chiseled_copper = 7
minecraft:waxed_weathered_copper = 7
minecraft:waxed_weathered_copper_bars = 7
minecraft:waxed_weathered_copper_bulb = 7
minecraft:waxed_weathered_copper_chain = 7
minecraft:waxed_weathered_copper_chest = 7
minecraft:waxed_weathered_copper_door = 7
minecraft:waxed_weathered_copper_golem_statue = 7
minecraft:waxed_weathered_copper_grate = 7
minecraft:waxed_weathered_copper_lantern = 7
minecraft:waxed_weathered_copper_trapdoor = 7
minecraft:waxed_weathered_cut_copper = 7
minecraft:waxed_weathered_cut_copper_slab = 7
minecraft:waxed_weathered_cut_copper_stairs = 7
minecraft:waxed_weathered_lightning_rod = 8
minecraft:wayfinder_armor_trim_smithing_template = 640
minecraft:weathered_chiseled_copper = 4
minecraft:weathered_copper = 4
minecraft:weathered_copper_bars = 4
minecraft:weathered_copper_bulb = 4
minecraft:weathered_copper_chain = 4
minecraft:weathered_copper_chest = 4
minecraft:weathered_copper_door = 4
minecraft:weathered_copper_golem_statue = 4
minecraft:weathered_copper_grate = 4
minecraft:weathered_copper_lantern = 4
minecraft:weathered_copper_trapdoor = 4
minecraft:weathered_cut_copper = 4
minecraft:weathered_cut_copper_slab = 4
minecraft:weathered_cut_copper_stairs = 4
minecraft:weathered_lightning_rod = 5
minecraft:weeping_vines = 5
minecraft:wet_sponge = 5
minecraft:wheat = 2 ; Пшеница
minecraft:wheat_seeds = 1 ; Семена пшеницы
minecraft:white_banner = 26 ; Белый флаг
minecraft:white_bed = 16 ; Белая кровать
minecraft:white_bundle = 5
minecraft:white_candle = 12
minecraft:white_carpet = 2
minecraft:white_concrete = 5
minecraft:white_concrete_powder = 1
minecraft:white_concrete_slab = 2
minecraft:white_concrete_stairs = 2
minecraft:white_cushion = 6
minecraft:white_dye = 2 ; Белый краситель
minecraft:white_glazed_terracotta = 5
minecraft:white_harness = 23
minecraft:white_shulker_box = 350
minecraft:white_stained_glass = 2
minecraft:white_stained_glass_pane = 1
minecraft:white_terracotta = 2
minecraft:white_tulip = 8 ; Белый тюльпан
minecraft:white_wool = 4 ; Белая шерсть
minecraft:white_wool_slab = 2
minecraft:white_wool_stairs = 6
minecraft:wild_armor_trim_smithing_template = 640
minecraft:wildflowers = 5
minecraft:wind_charge = 6 ; Заряд ветра
minecraft:wither_rose = 60 ; Роза визера
minecraft:wither_skeleton_skull = 600 ; Череп визер-скелета
minecraft:wolf_armor = 120
minecraft:wooden_axe = 48
minecraft:wooden_hoe = 4
minecraft:wooden_pickaxe = 4 ; Деревянная кирка
minecraft:wooden_shovel = 4
minecraft:wooden_spear = 48
minecraft:wooden_sword = 48
minecraft:writable_book = 10 ; Книга и перо
minecraft:yellow_banner = 5
minecraft:yellow_bed = 5
minecraft:yellow_bundle = 5
minecraft:yellow_candle = 13
minecraft:yellow_carpet = 2
minecraft:yellow_concrete = 5
minecraft:yellow_concrete_powder = 1
minecraft:yellow_concrete_slab = 2
minecraft:yellow_concrete_stairs = 2
minecraft:yellow_cushion = 5
minecraft:yellow_dye = 3 ; Жёлтый краситель
minecraft:yellow_glazed_terracotta = 5
minecraft:yellow_harness = 5
minecraft:yellow_poplar_leaves = 1
minecraft:yellow_shulker_box = 350
minecraft:yellow_stained_glass = 2
minecraft:yellow_stained_glass_pane = 1
minecraft:yellow_terracotta = 2
minecraft:yellow_wool = 5
minecraft:yellow_wool_slab = 2
minecraft:yellow_wool_stairs = 2
minecraft:zombie_head = 250 ; Голова зомби
sophisticatedbackpacks:advanced_compacting_upgrade = 180
sophisticatedbackpacks:advanced_deposit_upgrade = 180
sophisticatedbackpacks:advanced_feeding_upgrade = 180
sophisticatedbackpacks:advanced_filter_upgrade = 180
sophisticatedbackpacks:advanced_jukebox_upgrade = 335
sophisticatedbackpacks:advanced_magnet_upgrade = 180
sophisticatedbackpacks:advanced_pickup_upgrade = 180
sophisticatedbackpacks:advanced_pump_upgrade = 180
sophisticatedbackpacks:advanced_refill_upgrade = 180
sophisticatedbackpacks:advanced_restock_upgrade = 180
sophisticatedbackpacks:advanced_tool_swapper_upgrade = 180
sophisticatedbackpacks:advanced_void_upgrade = 180
sophisticatedbackpacks:anvil_upgrade = 180
sophisticatedbackpacks:auto_blasting_upgrade = 180
sophisticatedbackpacks:auto_smelting_upgrade = 180
sophisticatedbackpacks:auto_smoking_upgrade = 180
sophisticatedbackpacks:backpack = 75
sophisticatedbackpacks:battery_upgrade = 180
sophisticatedbackpacks:blasting_upgrade = 148
sophisticatedbackpacks:compacting_upgrade = 153
sophisticatedbackpacks:copper_backpack = 115
sophisticatedbackpacks:crafting_upgrade = 180
sophisticatedbackpacks:deposit_upgrade = 180
sophisticatedbackpacks:diamond_backpack = 1130
sophisticatedbackpacks:everlasting_upgrade = 33249
sophisticatedbackpacks:feeding_upgrade = 259
sophisticatedbackpacks:filter_upgrade = 69
sophisticatedbackpacks:gold_backpack = 330
sophisticatedbackpacks:inception_upgrade = 8509
sophisticatedbackpacks:iron_backpack = 185
sophisticatedbackpacks:jukebox_upgrade = 190
sophisticatedbackpacks:magnet_upgrade = 180
sophisticatedbackpacks:netherite_backpack = 2130
sophisticatedbackpacks:pickup_upgrade = 90
sophisticatedbackpacks:pump_upgrade = 180
sophisticatedbackpacks:refill_upgrade = 180
sophisticatedbackpacks:restock_upgrade = 180
sophisticatedbackpacks:smelting_upgrade = 96
sophisticatedbackpacks:smithing_upgrade = 180
sophisticatedbackpacks:smoking_upgrade = 103
sophisticatedbackpacks:stack_downgrade_tier_1 = 60
sophisticatedbackpacks:stack_downgrade_tier_2 = 61
sophisticatedbackpacks:stack_downgrade_tier_3 = 62
sophisticatedbackpacks:stack_upgrade_omega_tier = 730737
sophisticatedbackpacks:stack_upgrade_starter_tier = 697
sophisticatedbackpacks:stack_upgrade_tier_1 = 697
sophisticatedbackpacks:stack_upgrade_tier_2 = 1993
sophisticatedbackpacks:stack_upgrade_tier_3 = 9193
sophisticatedbackpacks:stack_upgrade_tier_4 = 81193
sophisticatedbackpacks:stonecutter_upgrade = 85
sophisticatedbackpacks:tank_upgrade = 180
sophisticatedbackpacks:tool_swapper_upgrade = 180
sophisticatedbackpacks:upgrade_base = 49
sophisticatedbackpacks:void_upgrade = 116
sophisticatedbackpacks:xp_pump_upgrade = 180
sophisticatedstorage:advanced_compacting_upgrade = 180
sophisticatedstorage:advanced_feeding_upgrade = 180
sophisticatedstorage:advanced_filter_upgrade = 180
sophisticatedstorage:advanced_hopper_upgrade = 180
sophisticatedstorage:advanced_jukebox_upgrade = 180
sophisticatedstorage:advanced_magnet_upgrade = 180
sophisticatedstorage:advanced_pickup_upgrade = 180
sophisticatedstorage:advanced_pump_upgrade = 180
sophisticatedstorage:advanced_void_upgrade = 180
sophisticatedstorage:auto_blasting_upgrade = 180
sophisticatedstorage:auto_smelting_upgrade = 180
sophisticatedstorage:auto_smoking_upgrade = 180
sophisticatedstorage:barrel = 18
sophisticatedstorage:basic_tier_upgrade = 8
sophisticatedstorage:basic_to_copper_tier_upgrade = 76
sophisticatedstorage:basic_to_diamond_tier_upgrade = 1020
sophisticatedstorage:basic_to_gold_tier_upgrade = 220
sophisticatedstorage:basic_to_iron_tier_upgrade = 76
sophisticatedstorage:basic_to_netherite_tier_upgrade = 2020
sophisticatedstorage:blasting_upgrade = 180
sophisticatedstorage:chest = 18
sophisticatedstorage:compacting_upgrade = 180
sophisticatedstorage:compression_upgrade = 180
sophisticatedstorage:controller = 18
sophisticatedstorage:copper_barrel = 4
sophisticatedstorage:copper_chest = 4
sophisticatedstorage:copper_shulker_box = 350
sophisticatedstorage:copper_to_diamond_tier_upgrade = 984
sophisticatedstorage:copper_to_gold_tier_upgrade = 184
sophisticatedstorage:copper_to_iron_tier_upgrade = 40
sophisticatedstorage:copper_to_netherite_tier_upgrade = 1984
sophisticatedstorage:crafting_upgrade = 180
sophisticatedstorage:decoration_table = 18
sophisticatedstorage:diamond_barrel = 240
sophisticatedstorage:diamond_chest = 240
sophisticatedstorage:diamond_shulker_box = 240
sophisticatedstorage:diamond_to_netherite_tier_upgrade = 1004
sophisticatedstorage:feeding_upgrade = 180
sophisticatedstorage:filter_upgrade = 180
sophisticatedstorage:gold_barrel = 24
sophisticatedstorage:gold_chest = 24
sophisticatedstorage:gold_shulker_box = 350
sophisticatedstorage:gold_to_diamond_tier_upgrade = 804
sophisticatedstorage:gold_to_netherite_tier_upgrade = 1804
sophisticatedstorage:hopper_upgrade = 180
sophisticatedstorage:iron_barrel = 12
sophisticatedstorage:iron_chest = 12
sophisticatedstorage:iron_shulker_box = 350
sophisticatedstorage:iron_to_diamond_tier_upgrade = 948
sophisticatedstorage:iron_to_gold_tier_upgrade = 148
sophisticatedstorage:iron_to_netherite_tier_upgrade = 1948
sophisticatedstorage:jukebox_upgrade = 180
sophisticatedstorage:limited_barrel_1 = 18
sophisticatedstorage:limited_barrel_2 = 18
sophisticatedstorage:limited_barrel_3 = 18
sophisticatedstorage:limited_barrel_4 = 18
sophisticatedstorage:limited_copper_barrel_1 = 4
sophisticatedstorage:limited_copper_barrel_2 = 4
sophisticatedstorage:limited_copper_barrel_3 = 4
sophisticatedstorage:limited_copper_barrel_4 = 4
sophisticatedstorage:limited_diamond_barrel_1 = 240
sophisticatedstorage:limited_diamond_barrel_2 = 240
sophisticatedstorage:limited_diamond_barrel_3 = 240
sophisticatedstorage:limited_diamond_barrel_4 = 240
sophisticatedstorage:limited_gold_barrel_1 = 24
sophisticatedstorage:limited_gold_barrel_2 = 24
sophisticatedstorage:limited_gold_barrel_3 = 24
sophisticatedstorage:limited_gold_barrel_4 = 24
sophisticatedstorage:limited_iron_barrel_1 = 12
sophisticatedstorage:limited_iron_barrel_2 = 12
sophisticatedstorage:limited_iron_barrel_3 = 12
sophisticatedstorage:limited_iron_barrel_4 = 12
sophisticatedstorage:limited_netherite_barrel_1 = 1250
sophisticatedstorage:limited_netherite_barrel_2 = 1250
sophisticatedstorage:limited_netherite_barrel_3 = 1250
sophisticatedstorage:limited_netherite_barrel_4 = 1250
sophisticatedstorage:magnet_upgrade = 180
sophisticatedstorage:netherite_barrel = 1250
sophisticatedstorage:netherite_chest = 1250
sophisticatedstorage:netherite_shulker_box = 1250
sophisticatedstorage:packing_tape = 9
sophisticatedstorage:paintbrush = 18
sophisticatedstorage:pickup_upgrade = 180
sophisticatedstorage:pump_upgrade = 180
sophisticatedstorage:shulker_box = 350
sophisticatedstorage:smelting_upgrade = 180
sophisticatedstorage:smoking_upgrade = 180
sophisticatedstorage:stack_downgrade_tier_1 = 18
sophisticatedstorage:stack_downgrade_tier_2 = 18
sophisticatedstorage:stack_downgrade_tier_3 = 18
sophisticatedstorage:stack_upgrade_omega_tier = 180
sophisticatedstorage:stack_upgrade_tier_1 = 180
sophisticatedstorage:stack_upgrade_tier_1_plus = 180
sophisticatedstorage:stack_upgrade_tier_2 = 180
sophisticatedstorage:stack_upgrade_tier_3 = 180
sophisticatedstorage:stack_upgrade_tier_4 = 180
sophisticatedstorage:stack_upgrade_tier_5 = 180
sophisticatedstorage:stonecutter_upgrade = 180
sophisticatedstorage:storage_input = 18
sophisticatedstorage:storage_io = 18
sophisticatedstorage:storage_link = 18
sophisticatedstorage:storage_output = 18
sophisticatedstorage:storage_tool = 40
sophisticatedstorage:upgrade_base = 180
sophisticatedstorage:void_upgrade = 180
sophisticatedstorage:xp_pump_upgrade = 180
create:chocolate_bucket = 54 ; Ведро шоколада
create:honey_bucket = 48 ; Ведро мёда
createdieselgenerators:black_cement_bucket = 38 ; Ведро цемента · чёрный
createdieselgenerators:blue_cement_bucket = 38 ; Ведро цемента · синий
createdieselgenerators:brown_cement_bucket = 38 ; Ведро цемента · коричневый
createdieselgenerators:cyan_cement_bucket = 38 ; Ведро цемента · бирюзовый
createdieselgenerators:gray_cement_bucket = 38 ; Ведро цемента · серый
createdieselgenerators:green_cement_bucket = 38 ; Ведро цемента · зелёный
createdieselgenerators:light_blue_cement_bucket = 38 ; Ведро цемента · голубой
createdieselgenerators:light_gray_cement_bucket = 38 ; Ведро цемента · светло-серый
createdieselgenerators:lime_cement_bucket = 38 ; Ведро цемента · лаймовый
createdieselgenerators:magenta_cement_bucket = 38 ; Ведро цемента · пурпурный
createdieselgenerators:orange_cement_bucket = 38 ; Ведро цемента · оранжевый
createdieselgenerators:pink_cement_bucket = 38 ; Ведро цемента · розовый
createdieselgenerators:purple_cement_bucket = 38 ; Ведро цемента · фиолетовый
createdieselgenerators:red_cement_bucket = 38 ; Ведро цемента · красный
createdieselgenerators:white_cement_bucket = 38 ; Ведро цемента · белый
createdieselgenerators:yellow_cement_bucket = 38 ; Ведро цемента · жёлтый
deepbore_quarry:area_upgrade = 172 ; Улучшение площади
deepbore_quarry:chunk_upgrade = 184 ; Загрузчик чанков
deepbore_quarry:fluids_upgrade = 160 ; Улучшение жидкостей
deepbore_quarry:quarry = 537 ; Карьер
deepbore_quarry:speed_upgrade = 86 ; Улучшение скорости
wayfarer_stones:wayfarer_stone = 41 ; Камень странника
wayfarer_stones:wayfarers_scroll = 26 ; Свиток странника
"#;
