//! Server keys ("Клавіші сервера"): one Horizon client mod for every server mod's keys.
//!
//! The keys are listed in [`KEYS`]: `<server mod>.<action>`, a label and a default key. The
//! player rebinds them in Options > Mods > Server keys. A press sends `<server mod>:<action>` on
//! the channel `serverkeys:action`; the server mod with that id acts on it (and checks
//! everything: the client only says which key was pressed). On a server without those mods the
//! message goes nowhere.
//!
//! The server can also send a perk tree (`serverkeys:tree`), which this mod draws as a screen of
//! its own in the manner of Skyrim's (see `sky`): a turning night sky, every branch a
//! constellation. A click on a star sends `progression:buy:<id>`, and the server answers with
//! the tree as it is now. A land skill's star has a radius: the wheel (or + / -) over it changes
//! it, sending `progression:radius:<id>:<n>`.
//!
//! To add keys for another server mod: add lines to [`KEYS`], rebuild the client, and in that
//! server mod read `serverkeys::drain("<mod id>")` each tick.
//!
//! 0.14 (Horizon 11cd443): the mod runs on both sides. It declares every channel (optional, so
//! vanilla clients and clients without it still join); on the server it queues what clients send
//! for the server mods ([`drain`]) and sends for them ([`send`]). The keys are registered Controls
//! bindings (Options > Controls, under this mod), read with `consume_click`.

use mod_api::*;
use std::sync::{Arc, Mutex};

mod panel;
mod sky;
mod terminal;
mod words;
use words::t as tr;
use terminal::Terminal;
use std::time::Duration;
use crate::clock::Instant;

const MOD_ID: &str = "serverkeys";
const CHANNEL: &str = "serverkeys:action";
/// What the hello says: this client draws the tree (protocol 3).
/// Protocol 4: it also draws the Global Storage terminal.
/// Protocol 5: and the progression altar and lab as screens like the perk map (see `panel`).
const HELLO: &[u8] = b"hello:5";

/// name (`<server mod>.<action>`), label, default key. The number pad holds what is not needed in
/// a fight (0-2 and + - . are the map's, see `hub_atlas`); R, V and ` stay under the left hand.
const KEYS: &[(&str, &str, &str)] = &[
    ("progression.perks", "Меню перків", "key.keyboard.keypad.3"),
    ("progression.dash_forward", "Ривок вперед", "key.keyboard.r"),
    ("progression.dash_up", "Ривок вгору", "key.keyboard.v"),
    ("progression.spirit", "Вихід з тіла", "key.keyboard.keypad.4"),
    ("progression.lab", "Лабораторія", "key.keyboard.keypad.5"),
    ("progression.anchor", "Якір чанків", "key.keyboard.keypad.6"),
    ("progression.horse", "Покликати коня", "key.keyboard.keypad.7"),
    ("progression.bags", "Сідельні сумки", "key.keyboard.keypad.8"),
    ("progression.dig", "Копання 3×3 / 7×7", "key.keyboard.grave.accent"),
    ("progression.clearcut", "Вирубка дерев", "key.keyboard.keypad.multiply"),
    ("progression.flatten", "Вирівняти землю", "key.keyboard.keypad.divide"),
    ("global_storage.open", "Відкрити склад", "key.keyboard.keypad.9"),
];

/// Create opens its Ponder library on a key it reads itself, which no settings screen shows. This
/// Controls binding stands for it: [`ponder_key`] turns the bound key into Create's.
pub(crate) const PONDER_KEY: &str = "create_ponder";
const PONDER_FIXED: &str = "key.keyboard.k";

/// What the other mods see as `key`: the bound key is Create's own, Create's own key is nothing
/// once Ponder sits elsewhere.
fn ponder_key<'a>(key: &'a str, bound: &str) -> &'a str {
    if key == bound {
        PONDER_FIXED
    } else if key == PONDER_FIXED {
        "key.keyboard.unknown"
    } else {
        key
    }
}

/// From the server: a push for the local player (three f32, little-endian).
const PUSH_CHANNEL: &str = "serverkeys:push";
/// From the server: the client-side perks this player owns, comma separated.
const PERKS_CHANNEL: &str = "serverkeys:perks";
/// From the server: the perk tree to draw (see [`Tree::parse`]).
const TREE_CHANNEL: &str = "serverkeys:tree";
/// The server tells the stats of the horse whose inventory is open: base speed, jump
/// strength, max health and the top a bred horse can reach, tab-separated.
const MOUNT_CHANNEL: &str = "serverkeys:mount";
/// The client says hello this often, so the server knows it has this mod (and sends the perks).
const HELLO_EVERY: Duration = Duration::from_secs(10);

/// A radius the player just chose stands over the server's trees this long (the answers to the
/// earlier steps of the wheel come in after it).
const WISH_HOLDS: Duration = Duration::from_millis(1500);


/// The panel channel (the altar and the lab) and the storage terminal's, from `panel` and
/// `terminal`: every channel the mod declares, with its direction.
const TO_CLIENT: [&str; 6] = [PUSH_CHANNEL, PERKS_CHANNEL, TREE_CHANNEL, MOUNT_CHANNEL, panel::CHANNEL, terminal::TO_CLIENT];
const TO_SERVER: [&str; 2] = [CHANNEL, terminal::TO_SERVER];
/// The payloads' schema version: both sides must declare the same one.
const PAYLOAD_VERSION: &str = "1";

/// A key's Controls id: its name with `_` for the dot (`progression_perks`).
pub(crate) fn key_id(name: &str) -> String {
    name.replace('.', "_")
}

#[derive(Default)]
struct State {
    /// The last hello the server took.
    hello_at: Option<Instant>,
    /// Client-side perks the server says this player owns (`progression:lava_vision`).
    perks: Vec<String>,
    /// A perk list came from this server (progression is there): perks it leaves out are locked.
    perks_known: bool,
    /// The perk tree the server sent last.
    tree: Option<Tree>,
    /// The branch the perk screen turns to (its root's id), and where the turning sky stands
    /// now (a branch's place, with fractions while it turns).
    sel: Option<String>,
    view: f32,
    /// When the perk screen was last drawn (the sky turns by the time since).
    drawn: Option<Instant>,
    /// Messages for the server from the tree screen (clicks), sent on the next tick.
    outgoing: Vec<String>,
    /// Close the tree screen on the next tick (a button opened a server menu).
    close: bool,
    /// Open the perk screen on the next tick (the server sent a tree to show).
    open: bool,
    /// The open horse inventory's horse: speed, jump strength, health, breeding top.
    mount: Option<[f64; 4]>,
    /// The Global Storage terminal, while the server says it is open.
    term: Option<Terminal>,
    /// Actions for the storage, sent on the next tick.
    storage_out: Vec<String>,
    /// The terminal took the last mouse press: it takes its release too.
    press_ours: bool,
    /// The radius the player last chose on the perk screen: (perk id, radius, when).
    wish: Option<(String, u32, Instant)>,
    /// A push the server sent for the local player, applied on the next tick.
    push: Option<[f32; 3]>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
static STARTED: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();

fn state() -> std::sync::MutexGuard<'static, Option<State>> {
    STATE.lock().unwrap_or_else(|p| p.into_inner())
}

/// The client state, made on first use.
fn with<T>(f: impl FnOnce(&mut State) -> T) -> T {
    let mut s = state();
    f(s.get_or_insert_with(State::default))
}

fn started() -> Instant {
    *STARTED.get_or_init(Instant::now)
}

// ---- the server half: what the server mods call -------------------------------------------

/// A message a client sent: on `serverkeys:action` (`<mod>:<action>`, `hello:<n>`) or the
/// storage terminal's channel.
#[derive(Clone, Debug, PartialEq)]
pub struct Incoming {
    pub player: u128,
    pub channel: &'static str,
    pub text: String,
}

#[derive(Default)]
struct Server {
    /// Messages for each server mod that asked (`drain`), by its id.
    queues: std::collections::HashMap<String, Vec<Incoming>>,
    /// The protocol each player's client said hello with.
    clients: std::collections::HashMap<u128, u32>,
}

static SERVER: Mutex<Option<Server>> = Mutex::new(None);
/// Something waits in a queue: one atomic load a tick when nothing does.
static WAITING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn server<T>(f: impl FnOnce(&mut Server) -> T) -> T {
    let mut s = SERVER.lock().unwrap_or_else(|p| p.into_inner());
    f(s.get_or_insert_with(Server::default))
}

/// The messages for server mod `owner` since its last call: `owner:<action>` key presses, every
/// hello, and (for `global_storage`) the storage terminal's actions. A mod starts getting them
/// from its first call; one atomic load when nothing waits.
pub fn drain(owner: &str) -> Vec<Incoming> {
    if !WAITING.load(std::sync::atomic::Ordering::Relaxed) {
        // Still make the queue so that the next messages are kept for this mod.
        server(|s| {
            s.queues.entry(owner.to_owned()).or_default();
        });
        return Vec::new();
    }
    server(|s| {
        let out = std::mem::take(s.queues.entry(owner.to_owned()).or_default());
        if s.queues.values().all(Vec::is_empty) {
            WAITING.store(false, std::sync::atomic::Ordering::Relaxed);
        }
        out
    })
}

/// The protocol player `uuid`'s client said hello with (5 for this version), None without this
/// mod (a vanilla client) or before its first hello.
pub fn client_version(uuid: u128) -> Option<u32> {
    server(|s| s.clients.get(&uuid).copied())
}

/// Sends `bytes` to player `uuid` on one of this mod's channels (`serverkeys:tree`,
/// `global_storage:term`...). False when the player is gone or their client lacks the mod.
pub fn send(host: &mut dyn ServerHost, uuid: u128, channel: &str, bytes: &[u8]) -> bool {
    let Some(player) = host.player(uuid) else { return false };
    player
        .send_payload(host, &PayloadId(channel.to_owned()), PayloadBytes(bytes.to_vec()))
        .is_ok()
}

/// Forgets a player who left.
pub fn forget(uuid: u128) {
    server(|s| {
        s.clients.remove(&uuid);
    });
}

/// What a client sent: queued for every server mod it is for.
struct FromClient(&'static str);

impl IPayloadHandler for FromClient {
    fn handle(&self, payload: PayloadBytes, cx: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        let Ok(player) = cx.player() else { return Ok(()) };
        let uuid = player.uuid();
        // A client says at most a short line; anything else is dropped.
        let Ok(text) = String::from_utf8(payload.0) else { return Ok(()) };
        if text.len() > 512 {
            return Ok(());
        }
        let channel = self.0;
        server(|s| {
            if channel == CHANNEL
                && let Some(v) = text.strip_prefix("hello:").and_then(|v| v.parse::<u32>().ok())
            {
                s.clients.insert(uuid, v);
            }
            let hello = channel == CHANNEL && text.starts_with("hello");
            for (owner, queue) in s.queues.iter_mut() {
                let ours = hello
                    || (channel == CHANNEL && text.split(':').next() == Some(owner.as_str()))
                    || (channel == terminal::TO_SERVER && owner == "global_storage");
                if ours && queue.len() < 256 {
                    queue.push(Incoming { player: uuid, channel, text: text.clone() });
                    WAITING.store(true, std::sync::atomic::Ordering::Relaxed);
                }
            }
        });
        Ok(())
    }
}

/// What the server sent: kept for the next client tick (or read at once).
struct FromServer(&'static str);

impl IPayloadHandler for FromServer {
    fn handle(&self, payload: PayloadBytes, cx: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        let Ok(host) = cx.client_host() else { return Ok(()) };
        receive(&*host, self.0, &payload.0);
        Ok(())
    }
}

/// One perk on the tree.
#[derive(Clone, Debug, PartialEq)]
struct Node {
    id: String,
    parent: Option<String>,
    /// Where it is: units from the centre (one ring per step out).
    x: f32,
    y: f32,
    icon: String,
    level: u32,
    max: u32,
    /// `max`, `owned`, `buy`, `poor`, `locked` (needs a higher level) or `branch` (a branch's
    /// root, not a perk).
    state: String,
    name: String,
    about: String,
    price: Option<u32>,
    hint: String,
    /// A land skill's radius: (chosen, least, most). The wheel over its star changes it.
    radius: Option<(u32, u32, u32)>,
}

/// `chosen/least/most` (`8/2/16`); `-`, empty or anything else: none.
fn parse_radius(s: &str) -> Option<(u32, u32, u32)> {
    let mut it = s.split('/').map(|v| v.trim().parse::<u32>().ok());
    let (chosen, least, most) = (it.next()??, it.next()??, it.next()??);
    if it.next().is_some() || least > most || most > 1000 {
        return None;
    }
    Some((chosen.clamp(least, most), least, most))
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Tree {
    title: String,
    points: u32,
    /// The progression level, its XP and the XP the next level needs (0: the last level).
    level: u32,
    xp: u32,
    need: u32,
    nodes: Vec<Node>,
}

impl Tree {
    /// Lines of tab-separated fields: `T` title, points, open (1/0) and, from server 2.0, level,
    /// xp, need; `N` id, parent (`-` the
    /// centre), x, y, icon, level, max, state, name, about, price (`-` none), hint and, from
    /// progression 3.0, the radius (`chosen/least/most`, `-` none; may be absent). Returns the
    /// tree and whether to open the screen.
    fn parse(text: &str) -> Option<(Tree, bool)> {
        let mut tree = Tree::default();
        let mut open = false;
        let mut header = false;
        for line in text.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            match f.first().copied() {
                Some("T") if f.len() >= 4 => {
                    tree.title = f[1].chars().take(40).collect();
                    tree.points = f[2].parse().ok()?;
                    open = f[3] == "1";
                    if f.len() >= 7 {
                        tree.level = f[4].parse().unwrap_or(0);
                        tree.xp = f[5].parse().unwrap_or(0);
                        tree.need = f[6].parse().unwrap_or(0);
                    }
                    header = true;
                }
                Some("N") if f.len() >= 13 && tree.nodes.len() < 256 => {
                    let x: f32 = f[3].parse().ok()?;
                    let y: f32 = f[4].parse().ok()?;
                    if !x.is_finite() || !y.is_finite() || x.abs() > 50.0 || y.abs() > 50.0 {
                        return None;
                    }
                    tree.nodes.push(Node {
                        id: f[1].to_owned(),
                        parent: (f[2] != "-").then(|| f[2].to_owned()),
                        x,
                        y,
                        icon: f[5].to_owned(),
                        level: f[6].parse().ok()?,
                        max: f[7].parse().ok()?,
                        state: f[8].to_owned(),
                        name: f[9].chars().take(48).collect(),
                        about: f[10].chars().take(1500).collect(),
                        price: f[11].parse().ok(),
                        hint: f[12].chars().take(80).collect(),
                        radius: f.get(13).and_then(|r| parse_radius(r)),
                    });
                }
                _ => {}
            }
        }
        header.then_some((tree, open))
    }
}

fn inside(r: [f32; 4], p: [f32; 2]) -> bool {
    p[0] >= r[0] && p[0] < r[0] + r[2] && p[1] >= r[1] && p[1] < r[1] + r[3]
}

/// About how wide a line of the game's font is (most letters are 5 pixels and a gap).
fn text_w(s: &str) -> f32 {
    (s.chars().count() as f32 * 6.0 - 1.0).max(0.0)
}

/// Words into lines of at most `max` characters.
fn wrap(s: &str, max: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in s.split_whitespace() {
        if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > max {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// A number with a decimal comma.
fn comma(v: f64, digits: usize) -> String {
    format!("{v:.digits$}").replace('.', ",")
}


/// The horse's speed, jump and health in a box over its inventory panel `rect`.
fn draw_mount(batch: &mut dyn DrawContext, m: [f64; 4], rect: [f32; 4]) {
    let [speed, jump, health, top] = m;
    // Metres a second at a gallop, and the wiki's fit of the height a jump clears.
    let mps = |v: f64| v * 42.16;
    let height = (-0.181_758_495_2 * jump.powi(3) + 3.689_713_992 * jump.powi(2) + 2.128_599_134 * jump - 0.343_930_367).max(0.0);
    let lines = [
        (format!("{}: {} {} ({})", tr("Швидкість"), comma(mps(speed), 1), tr("м/с"), comma(speed, 4)), 0xFFA8_E8A0),
        (format!("{}: {} {}", tr("Стрибок"), comma(height, 1), tr("бл.")), 0xFFA8_CCEC),
        (format!("{}: {} ({} {})", tr("Здоров'я"), comma(health, 0), comma(health / 2.0, 1), tr("сердець")), 0xFFE0_8C80),
        (format!("{}: {} {}", tr("Межа розведення"), comma(mps(top), 1), tr("м/с")), 0xFF8C_96A8),
    ];
    let w = lines.iter().map(|(l, _)| text_w(l)).fold(0.0f32, f32::max) + 10.0;
    let h = lines.len() as f32 * 10.0 + 6.0;
    let x = rect[0] + (rect[2] - w) / 2.0;
    let y = (rect[1] - h - 4.0).max(2.0);
    // Dark glass with a thin silver edge, as the perk screen's cards.
    batch.fill([x - 1.0, y - 1.0, w + 2.0, h + 2.0], 0xFF3A_4458);
    batch.fill([x, y, w, h], 0xF60A_0E16);
    for (i, (l, color)) in lines.iter().enumerate() {
        batch.text(l, [x + 5.0, y + 4.0 + i as f32 * 10.0], crate::opaque(*color), true);
    }
}

fn set_perks_known(perks: Vec<String>) {
    with(|s| s.perks_known = true);
    set_perks(perks);
}

/// Client side, for other mods (the perk gates of Effortless and Horizonmatica): the tier of the
/// progression perk sent to clients as `name` (`client = "<name>"` in progression's table).
/// `None`: no perk list from this server (single player, a server without progression), so
/// nothing is locked; `Some(0)`: the server's list leaves it out.
pub fn client_perk_tier(name: &str) -> Option<u32> {
    with(|s| {
        if !s.perks_known {
            return None;
        }
        let base = format!("progression:{name}");
        let tier = s.perks.iter().fold(0u32, |tier, p| {
            if *p == base {
                tier.max(1)
            } else if let Some(t) = p.strip_prefix(&base).and_then(|r| r.strip_prefix('#')) {
                tier.max(t.parse().unwrap_or(1))
            } else {
                tier
            }
        });
        Some(tier)
    })
}

fn set_perks(perks: Vec<String>) {
    // The player's language, from progression 2.8 ("lang:en_us").
    if let Some(code) = perks.iter().find_map(|p| p.strip_prefix("lang:")) {
        words::set(code);
    }
    // 0.14: swimming in lava and the horse perks moved the player in the game's own movement
    // code (mixins the prebuilt 11cd443 client can't take); only the fog perk is drawn here.
    with(|s| s.perks = perks);
}

/// What the server sent on `channel`.
fn receive(host: &dyn ClientHost, channel: &str, data: &[u8]) {
    let text = std::str::from_utf8(data).unwrap_or("");
    match channel {
        terminal::TO_CLIENT => with(|s| {
            let open = s.term.get_or_insert_with(Terminal::default).apply(host, text);
            if !open {
                s.term = None;
            }
        }),
        PUSH_CHANNEL if data.len() == 12 => {
            let f = |i: usize| {
                let b: [u8; 4] = data[i * 4..i * 4 + 4].try_into().unwrap_or([0; 4]);
                f32::from_le_bytes(b)
            };
            with(|s| s.push = Some([f(0), f(1), f(2)]));
        }
        MOUNT_CHANNEL => {
            let v: Vec<f64> = text.split('\t').filter_map(|x| x.parse().ok()).collect();
            with(|s| s.mount = (v.len() == 4).then(|| [v[0], v[1], v[2], v[3]]));
        }
        PERKS_CHANNEL => set_perks_known(text.split(',').filter(|p| !p.is_empty()).map(str::to_owned).collect()),
        TREE_CHANNEL => {
            let Some((mut tree, open)) = Tree::parse(text) else {
                eprintln!("[serverkeys] the server sent a perk tree this version can't read");
                return;
            };
            with(|s| {
                // The answer to an earlier step of the wheel: the radius chosen since stands.
                s.wish = s.wish.take().filter(|(_, _, at)| at.elapsed() < WISH_HOLDS);
                if let Some((id, r, _)) = &s.wish
                    && let Some(n) = tree.nodes.iter_mut().find(|n| &n.id == id)
                    && let Some((chosen, least, most)) = n.radius
                {
                    if chosen == *r {
                        s.wish = None;
                    } else {
                        n.radius = Some(((*r).clamp(least, most), least, most));
                    }
                }
                s.tree = Some(tree);
                s.open |= open;
            });
            if open {
                // The map takes the screen back from the altar or the lab.
                panel::hide();
            }
        }
        panel::CHANNEL => {
            // "X": the click did its work out in the world (a fill started): close.
            if text == "X" {
                if panel::shown() && host.mod_screen() == Some(MOD_ID) {
                    with(|s| s.close = true);
                }
                panel::hide();
            } else if panel::receive(text) {
                sky::help::hide();
                // Over the perk map it just takes its place on the same screen.
                if host.mod_screen() != Some(MOD_ID) {
                    with(|s| s.open = true);
                }
            }
        }
        _ => {}
    }
}

/// Sends what was pressed while playing and what the screens clicked; says hello now and then.
fn flush(host: &mut dyn ClientHost) {
    let send = |host: &mut dyn ClientHost, channel: &str, message: &[u8]| {
        host.send_payload_to_server(&PayloadId(channel.to_owned()), PayloadBytes(message.to_vec())).is_ok()
    };
    let hello_due = with(|s| s.hello_at.is_none_or(|t| t.elapsed() >= HELLO_EVERY));
    if hello_due {
        if send(host, CHANNEL, HELLO) {
            with(|s| s.hello_at = Some(Instant::now()));
        } else {
            // Not on a server with this mod (or not joined yet): no perks here.
            let had = with(|s| {
                let had = s.tree.is_some() || !s.perks.is_empty();
                s.hello_at = None;
                s.tree = None;
                s.perks_known = false;
                had
            });
            if had {
                panel::clear();
                set_perks(Vec::new());
            }
            return;
        }
    }
    let (close, open, outgoing, storage, push) = with(|s| {
        (
            std::mem::take(&mut s.close),
            std::mem::take(&mut s.open),
            std::mem::take(&mut s.outgoing),
            std::mem::take(&mut s.storage_out),
            s.push.take(),
        )
    });
    for message in outgoing {
        send(host, CHANNEL, message.as_bytes());
    }
    for message in storage {
        send(host, terminal::TO_SERVER, message.as_bytes());
    }
    if let Some(p) = push {
        host.push_player(p);
    }
    if close {
        host.mod_screen_close(MOD_ID);
    }
    if open && host.mod_screen() != Some(MOD_ID) && !host.mod_screen_open(MOD_ID) {
        panel::hide();
    }
    // The keys: a press with no screen open is a click on its Controls binding.
    for (name, _, _) in KEYS {
        while host.consume_click(MOD_ID, &key_id(name)) {
            send(host, CHANNEL, name.replacen('.', ":", 1).as_bytes());
        }
    }
}

/// The branch the perk screen turns to: its place among the branches (the first when the
/// chosen one is gone), and how many there are.
fn chosen(tree: &Tree, sel: Option<&str>) -> (usize, usize) {
    let branches = sky::branches(tree);
    let at = sel.and_then(|id| branches.iter().position(|b| tree.nodes[b.root].id == id)).unwrap_or(0);
    (at, branches.len())
}

/// Changes the radius of the star under `mouse` by `delta` (within its least..most): the card
/// shows it at once and the server is told. False when no star with a radius is there.
fn nudge_radius(rect: [f32; 4], mouse: [f32; 2], delta: i32) -> bool {
    with(|s| {
        let view = s.view;
        let Some(tree) = s.tree.as_mut() else { return false };
        let Some(i) = sky::Sky::new(tree, rect, view).hit(mouse) else { return false };
        let n = &mut tree.nodes[i];
        let Some((chosen, least, most)) = n.radius else { return false };
        let to = (chosen as i64 + delta as i64).clamp(least as i64, most as i64) as u32;
        if to == chosen {
            return true;
        }
        n.radius = Some((to, least, most));
        let id = n.id.clone();
        // One message a tick is enough: a newer step for the same perk replaces the older one.
        let prefix = format!("progression:radius:{id}:");
        s.outgoing.retain(|m| !m.starts_with(&prefix));
        s.outgoing.push(format!("{prefix}{to}"));
        s.wish = Some((id, to, Instant::now()));
        true
    })
}

/// Turns the perk screen `step` branches on (negative: back), round the wheel.
fn step(step: i32) {
    with(|s| {
        let Some(tree) = s.tree.as_ref() else { return };
        let branches = sky::branches(tree);
        if branches.is_empty() {
            return;
        }
        let (at, n) = chosen(tree, s.sel.as_deref());
        let to = (at as i32 + step).rem_euclid(n as i32) as usize;
        s.sel = Some(tree.nodes[branches[to].root].id.clone());
    })
}

#[derive(Default)]
struct ServerKeys;

/// Set by a resource reload until the next tick.
static RELOADED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Ticks, to look at the game's language now and then.
static LANG_POLL: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

#[mod_api::horizon_mod]
impl Hooks for ServerKeys {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        let mut payloads = r.payload_handlers();
        // Optional: a vanilla client (or one without this mod) still joins.
        let mut view = payloads.registrar(PAYLOAD_VERSION).optional();
        for channel in TO_SERVER {
            view.play_to_server(PayloadId(channel.to_owned()), Arc::new(FromClient(channel)));
        }
        for channel in TO_CLIENT {
            view.play_to_client(PayloadId(channel.to_owned()), Some(Arc::new(FromServer(channel))));
        }
        drop(view);
        drop(payloads);
        for (name, _, key) in KEYS {
            r.register_key_mapping(
                KeyRegistration::new(&key_id(name), key)
                    .label(&format!("key.{MOD_ID}.{}", key_id(name)))
                    .context(KeyConflictContext::InGame),
            );
        }
        r.register_key_mapping(
            KeyRegistration::new(PONDER_KEY, PONDER_FIXED)
                .label(&format!("key.{MOD_ID}.{PONDER_KEY}"))
                .context(KeyConflictContext::InGame),
        );
    }

    fn player_logged_out(&self, _host: &mut dyn ServerHost, event: &mut PlayerLoggedOutEvent<'_>) {
        forget(event.player);
    }

    // ---- client ---------------------------------------------------------------------------

    fn client_player_logging_in(&self, host: &mut dyn ClientHost, _: &mut ClientPlayerLoggingInEvent) {
        clock::sync(host);
        if let Some(code) = host.client_session().client_language() {
            words::set(&code);
        }
        with(|s| s.hello_at = None);
    }

    fn client_disconnecting(&self, _: &dyn ClientHost, _: &mut ClientDisconnectingEvent) {
        let mut s = state();
        *s = None;
        drop(s);
        panel::clear();
    }

    /// The language screen reloads the resources. The session can't be read during the reload, so
    /// the next tick takes the language.
    fn client_resources_reloaded(&self, _: &mut dyn ClientHost, _: &mut mod_api::ClientResourcesReloadedEvent) {
        RELOADED.store(true, std::sync::atomic::Ordering::Relaxed);
    }

    /// Before Create's own listener: its Ponder key where the player bound it.
    #[listener(priority = 100)]
    fn input_key(&self, host: &mut dyn ClientHost, event: &mut InputKeyEvent<'_>) {
        if host.playing()
            && let Some((bound, _)) = host.mod_key(MOD_ID, PONDER_KEY)
        {
            event.key = ponder_key(event.key, &bound);
        }
    }

    /// Once a tick: send what was pressed and clicked.
    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        clock::sync(host);
        // After the language screen's reload, and every two seconds besides: a language set
        // another way (options.txt, a control command) reloads nothing.
        let poll = LANG_POLL.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 40 == 0;
        if RELOADED.swap(false, std::sync::atomic::Ordering::Relaxed) || poll {
            if let Some(code) = host.client_session().client_language() {
                words::set(&code);
            }
        }
        flush(host);
    }

    /// A key on the perk screen, the altar, the lab or the terminal.
    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, event: &mut ScreenKeyPressedPreEvent<'_>) -> Flow {
        clock::sync(host);
        if host.mod_screen() == Some(MOD_ID) && panel::shown() {
            // The altar's or the lab's screen: ← → (A D) turn it.
            if panel::key(event.key) {
                return Flow::Cancel;
            }
        } else if host.mod_screen() == Some(MOD_ID) {
            // The keys overview takes every key; Esc closes it (not the screen).
            if sky::help::shown() {
                if event.key == "key.keyboard.escape" {
                    sky::help::hide();
                }
                return Flow::Cancel;
            }
            let delta = match event.key {
                "key.keyboard.equal" | "key.keyboard.keypad.add" | "key.keyboard.right.bracket" => 1,
                "key.keyboard.minus" | "key.keyboard.keypad.subtract" | "key.keyboard.left.bracket" => -1,
                _ => 0,
            };
            if delta != 0 && nudge_radius(event.screen.rect, event.screen.mouse, delta) {
                return Flow::Cancel;
            }
            let turn = match event.key {
                "key.keyboard.left" | "key.keyboard.a" => -1,
                "key.keyboard.right" | "key.keyboard.d" => 1,
                _ => 0,
            };
            if turn != 0 {
                step(turn);
                return Flow::Cancel;
            }
        }
        let screen = event.screen;
        let took = with(|s| match s.term.as_mut() {
            Some(t) => t.on(screen) && t.key(event.key, event.modifiers),
            None => false,
        });
        if took { Flow::Cancel } else { Flow::Continue }
    }

    /// Typing goes to the terminal's search box.
    fn screen_char_typed_pre(&self, _host: &dyn ClientHost, event: &mut ScreenCharTypedPreEvent<'_>) -> Flow {
        let screen = event.screen;
        let c = event.c;
        let took = with(|s| match s.term.as_mut() {
            Some(t) if t.on(screen) => {
                t.typed(c);
                true
            }
            _ => false,
        });
        if took { Flow::Cancel } else { Flow::Continue }
    }

    fn screen_mouse_scrolled_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseScrolledPreEvent<'_>) -> Flow {
        clock::sync(host);
        // The wheel over a star with a radius changes it; anywhere else it turns the sky.
        if host.mod_screen() == Some(MOD_ID) && panel::shown() {
            let dy = event.scroll[1];
            if dy != 0.0 {
                panel::step(if dy > 0.0 { -1 } else { 1 });
            }
            return Flow::Cancel;
        }
        if host.mod_screen() == Some(MOD_ID) {
            let dy = event.scroll[1];
            if sky::help::shown() {
                return Flow::Cancel;
            }
            if dy != 0.0 && !nudge_radius(event.screen.rect, event.screen.mouse, if dy > 0.0 { 1 } else { -1 }) {
                step(if dy > 0.0 { -1 } else { 1 });
            }
            return Flow::Cancel;
        }
        let screen = event.screen;
        let dy = event.scroll[1];
        let took = with(|s| match s.term.as_mut() {
            Some(t) => t.on(screen) && t.wheel(screen, dy),
            None => false,
        });
        if took { Flow::Cancel } else { Flow::Continue }
    }

    fn screen_mouse_button_released_pre(
        &self,
        _host: &dyn ClientHost,
        _event: &mut ScreenMouseButtonReleasedPreEvent<'_>,
    ) -> Flow {
        if with(|s| std::mem::take(&mut s.press_ours)) { Flow::Cancel } else { Flow::Continue }
    }

    fn screen_closing(&self, _host: &dyn ClientHost, _event: &mut ScreenClosingEvent<'_>) {
        with(|s| s.mount = None);
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        clock::sync(host);
        let screen = event.screen;
        if screen.menu.is_some_and(|m| m.starts_with("horizon:mount")) {
            if let Some(m) = with(|s| s.mount) {
                draw_mount(event.draw, m, screen.rect);
            }
            return;
        }
        if host.mod_screen().is_none() {
            let mut st = state();
            if let Some(t) = st.as_mut().and_then(|s| s.term.as_mut())
                && t.on(screen)
            {
                t.draw(host, event.draw, screen);
                return;
            }
        }
        if host.mod_screen() != Some(MOD_ID) {
            return;
        }
        let t = started().elapsed().as_secs_f32();
        if panel::shown() {
            panel::draw(host, event.draw, screen.rect, screen.mouse, t);
            return;
        }
        // The sky turns toward the chosen branch by the time since the last frame.
        let Some((tree, view)) = with(|s| {
            let tree = s.tree.clone()?;
            let dt = s.drawn.map_or(1.0, |d| d.elapsed().as_secs_f32());
            s.drawn = Some(Instant::now());
            let (at, n) = chosen(&tree, s.sel.as_deref());
            // Opened again after a while: it stands at the chosen branch at once.
            s.view = if dt >= 1.0 { at as f32 } else { sky::turn(s.view, at, n, dt) };
            Some((tree, s.view))
        }) else {
            return;
        };
        let view_sky = sky::Sky::new(&tree, screen.rect, view);
        sky::draw(host, event.draw, &view_sky, screen.mouse, t);
    }

    fn screen_mouse_button_pressed_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        clock::sync(host);
        let screen = event.screen;
        if host.mod_screen().is_none() {
            let took = with(|s| {
                let t = s.term.as_mut()?;
                if !t.on(screen) {
                    return None;
                }
                let (message, ours) = t.click(screen, event.button, event.modifiers);
                if let Some(m) = message {
                    s.storage_out.push(m);
                }
                if ours {
                    s.press_ours = true;
                }
                Some(ours)
            });
            match took {
                Some(true) => return Flow::Cancel,
                Some(false) => return Flow::Continue,
                None => {}
            }
        }
        if host.mod_screen() != Some(MOD_ID) {
            return Flow::Continue;
        }
        if panel::shown() {
            if event.button == 0
                && let Some(message) = panel::click(screen.rect, screen.mouse)
            {
                with(|s| s.outgoing.push(message));
            }
            return Flow::Cancel;
        }
        // A click anywhere closes the keys overview.
        if sky::help::shown() {
            sky::help::hide();
            return Flow::Cancel;
        }
        if event.button != 0 {
            return Flow::Cancel;
        }
        let turn = with(|s| {
            let Some(tree) = s.tree.as_ref() else { return 0 };
            let view = sky::Sky::new(tree, screen.rect, s.view);
            let mouse = screen.mouse;
            let (left, right) = view.arrows();
            let mut turn_to: Option<String> = None;
            let mut turn = 0;
            let message = if let Some(i) = view.hit(mouse) {
                let n = &tree.nodes[i];
                (n.state != "branch").then(|| (format!("progression:buy:{}", n.id), false))
            } else if let Some((_, _, m)) = view.buttons().into_iter().find(|(r, _, _)| inside(*r, mouse)) {
                // The keys button opens the overview here; the others ask the server for a menu.
                if m == sky::help::MESSAGE {
                    sky::help::show();
                    None
                } else {
                    Some((m.to_owned(), true))
                }
            } else {
                if inside(left, mouse) {
                    turn = -1;
                } else if inside(right, mouse) {
                    turn = 1;
                } else if let Some(b) = view.branch_at(mouse) {
                    turn_to = Some(tree.nodes[view.branches[b].root].id.clone());
                }
                None
            };
            if turn_to.is_some() {
                s.sel = turn_to;
            }
            if let Some((message, close)) = message {
                s.outgoing.push(message);
                s.close |= close;
            }
            turn
        });
        if turn != 0 {
            step(turn);
        }
        Flow::Cancel
    }

    /// "Бачення під лавою": in lava the fog is as far as under water with night vision.
    fn render_fog(&self, _host: &dyn ClientHost, event: &mut RenderFogEvent<'_>) {
        if !matches!(event.fog_type, mod_api::client::fog::FogType::Lava) {
            return;
        }
        if !with(|s| s.perks.iter().any(|p| p == "progression:lava_vision")) {
            return;
        }
        let end = event.fog.render_distance_end.clamp(16.0, 64.0);
        event.fog.environmental_start = 0.0;
        event.fog.environmental_end = end;
    }
}

/// A text colour with its alpha: the game takes text colours as `argb`, and one with no alpha
/// byte (`0xFFFFFF`) is fully transparent, so draws nothing (or only a faint shadow).
pub(crate) fn opaque(c: u32) -> u32 {
    if c >> 24 == 0 { c | 0xFF00_0000 } else { c }
}

mod clock;
