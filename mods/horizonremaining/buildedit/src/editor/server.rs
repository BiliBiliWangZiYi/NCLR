//! What the editor asks of the world's own server (single player): rules, time, weather, the
//! player's inventory and place. Runs on the server's thread, from the `server_tick` hook; blocks
//! go through `world/history.rs` instead.
use mod_api::{Flow, GameRuleValue, ItemStack, ServerHost};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};

pub enum Ask {
    /// A command as the server's console runs it, without the slash.
    Command(String),
    Rule(String, GameRuleValue),
    Time { dimension: String, ticks: i64 },
    /// None is clear.
    Weather { dimension: String, thunder: Option<bool> },
    /// Inventory slot 0 to 35 (0 to 8 the hotbar); None empties it.
    Slot(u32, Option<ItemStack>),
    /// Puts the player there, flying if they may; `eye` is the camera's place.
    Goto { dimension: String, eye: [f64; 3], yaw: f32, pitch: f32 },
    /// The player flies and takes no harm while the editor is open; false gives back what was.
    Float(bool),
}
/// The world as the server had it at its last tick.
#[derive(Clone, Default)]
pub struct Seen {
    pub rules: Vec<(String, GameRuleValue)>,
    /// The dimension the player is in, the time of the clock its sky goes by, and rain and thunder.
    pub sky: Option<(String, Option<i64>, [bool; 2])>,
}
static ASKED: Mutex<VecDeque<Ask>> = Mutex::new(VecDeque::new());
static HERE: AtomicBool = AtomicBool::new(false);
static SEEN: Mutex<Option<Seen>> = Mutex::new(None);
/// Switches of the world properties the game has no rule for.
pub static INVULNERABLE: AtomicBool = AtomicBool::new(false);
pub static NO_TRAMPLING: AtomicBool = AtomicBool::new(false);
pub static NO_GRAVITY: AtomicBool = AtomicBool::new(false);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
pub fn ask(a: Ask) {
    lock(&ASKED).push_back(a);
}
pub fn seen() -> Option<Seen> {
    lock(&SEEN).clone()
}
/// The world's server runs in this game: it has ticked.
pub fn here() -> bool {
    HERE.load(Ordering::Acquire)
}
pub fn left_world() {
    HERE.store(false, Ordering::Release);
    lock(&ASKED).clear();
    *lock(&SEEN) = None;
    for s in [&INVULNERABLE, &NO_TRAMPLING, &NO_GRAVITY] {
        s.store(false, Ordering::Release);
    }
}
/// Somebody who may not fly by themself: where they were, and whether they took harm.
static LENT: Mutex<Option<(String, [f64; 3], bool)>> = Mutex::new(None);
fn float(host: &mut dyn ServerHost, p: mod_api::PlayerRef, on: bool) -> bool {
    let Some(mut a) = p.abilities(host) else { return false };
    let mut lent = lock(&LENT);
    if on {
        if !a.may_fly {
            *lent = p.entity().level(host).zip(p.entity().position(host)).map(|(l, at)| (l.dimension_id().to_owned(), at, a.invulnerable));
            (a.may_fly, a.invulnerable) = (true, true);
        }
        a.flying = true;
        return p.set_abilities(host, a);
    }
    // Creative mode may have come meanwhile: then all of it stays.
    let Some((level, at, invulnerable)) = lent.take().filter(|_| !a.instabuild) else { return true };
    (a.may_fly, a.flying, a.invulnerable) = (false, false, invulnerable);
    // They would fall: back to where they stood.
    p.entity().teleport_to_level(host, &level, at, None) && p.set_abilities(host, a)
}
pub fn tick(host: &mut dyn ServerHost) {
    if !HERE.swap(true, Ordering::AcqRel) {
        log::info!("the world's server is here");
    }
    let asked = std::mem::take(&mut *lock(&ASKED));
    let me = host.players().server_players().first().copied();
    for a in asked {
        let ok = match a {
            Ask::Command(line) => host.commands().run_command(&line),
            Ask::Rule(rule, value) => host.level("minecraft:overworld").is_some_and(|l| l.set_game_rule(host, &rule, value)),
            Ask::Time { dimension, ticks } => host.level(&dimension).is_some_and(|l| l.set_clock_time(host, ticks)),
            Ask::Weather { dimension, thunder } => host.level(&dimension).is_some_and(|l| match thunder {
                None => l.set_weather(host, 1_000_000, 0, false, false),
                Some(t) => l.set_weather(host, 0, 1_000_000, true, t),
            }),
            Ask::Slot(n, stack) => me.is_some_and(|p| p.set_inventory_slot(host, n, stack).is_ok()),
            Ask::Goto { dimension, eye, yaw, pitch } => me.is_some_and(|p| {
                let feet = [eye[0], eye[1] - 1.62, eye[2]];
                if let Some(mut a) = p.abilities(host).filter(|a| a.may_fly) {
                    a.flying = true;
                    p.set_abilities(host, a);
                }
                p.entity().teleport_to_level(host, &dimension, feet, Some([yaw, pitch]))
            }),
            Ask::Float(on) => me.is_some_and(|p| float(host, p, on)),
        };
        if !ok {
            log::warn!("the server refused a wish of the editor");
        }
    }
    if super::is_open() {
        let level = me.and_then(|p| p.entity().level(host));
        let sky = level.map(|l| (l.dimension_id().to_owned(), l.clock_time(host), [l.is_raining(host) == Some(true), l.is_thundering(host) == Some(true)]));
        *lock(&SEEN) = Some(Seen { rules: host.game_rules(), sky });
    }
}
/// Blocks whose tick makes them fall; scaffolding stays out, its tick does more.
pub fn falls(block: &str) -> bool {
    let id = block.strip_prefix("minecraft:").unwrap_or(block);
    id.ends_with("_concrete_powder") || id.ends_with("anvil") || ["sand", "red_sand", "gravel", "suspicious_sand", "suspicious_gravel", "dragon_egg", "pointed_dripstone"].contains(&id)
}
pub fn trample() -> Flow {
    if NO_TRAMPLING.load(Ordering::Acquire) { Flow::Cancel } else { Flow::Continue }
}
