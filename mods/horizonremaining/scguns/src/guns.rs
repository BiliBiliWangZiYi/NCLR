// Core of the guns: loading `data/<ns>/guns/*.json`, firing, reloading, recoil, client prediction, bullet flight and
// block breaking. Linked to: gun_types (presets), the guns/ submodules, bullets (tracers), effects (sounds, smoke),
// animation (first person), lib (hooks).

mod ammo;
mod impact;
pub mod headshot;
pub mod hud;
pub mod mannequin;
mod quirks;
pub mod mobs;
pub mod tooltip;
mod world;

use crate::animation;
use crate::effects;
use crate::gun_types;
use crate::bullets::{self, Tracer};
use mod_api::serde_json::{self, Value};
use mod_api::*;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicU64, AtomicBool, AtomicU32, Ordering as AtomicOrdering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Instant;
use crate::locks::{MutexExt, RwLockExt};
use crate::particles::{muzzle_point, GunParticles, KNOWN};
use crate::sounds::{due, GunSounds};

// Data of a gun, read from `data/<namespace>/guns/<gun>.json` on every world data reload (a datapack
// or add-on adds or replaces a gun with one file). The file name is the gun's item id: `musket.json` in
// `data/scguns/guns/` applies to `scguns:musket`. Every field is optional (defaults apply). Client-only values
// live in the animation files (`assets/.../gun_animations`): zoom, camera recoil and poses.
struct Gun {
    // Gun id: that of the item and of the file.
    id: String,
    // The only ammo accepted (`ammo` field); without it, every ammo that fits the `type`.
    ammo: Option<String>,
    kind: Option<String>,
    // Total damage of the shot (split between pellets).
    damage: f64,
    // Durability spent per shot. Each gun's total is in the item JSON (minecraft:max_damage).
    wear: i32,
    // Interval between shots of one magazine (rate), how many shots it holds (magazine) and reload time
    // (reload), all in ticks.
    rate: i32,
    magazine: u8,
    reload: i32,
    // Bullets per shot (pellets) and their spread, in degrees.
    pellets: u8,
    spread: f64,
    // Initial bullet speed in blocks per tick and how many ticks it lasts.
    speed: f64,
    life: u32,
    // How much the bullet drops, blocks per tick each tick (0: flies straight, as in the original).
    gravity: f64,
    // Heavy gun: also breaks the blocks of the tag scguns:bullet_heavy_only.
    heavy: bool,
    // Ticks in hand before the first shot, targets a bullet goes through, and recoil factor when crouching still.
    draw: i32,
    pierce: u8,
    steady: f64,
    // Against a shield: durability a shot costs and chance (0 to 1) of disabling it, like an axe.
    shield_wear: i32,
    shield_disable: f64,
    // Damage falloff over distance from the shooter: full up to `falloff_start` blocks, then curves down
    // until `falloff_end` blocks, where it stays at `falloff_min` of the damage.
    falloff_start: f64,
    falloff_end: f64,
    falloff_min: f64,
    // Gun sounds (the file's `sounds` block): shot, reload and after-shot ones.
    sounds: GunSounds,
    // Shot particles (flash and smoke) and the muzzle point adjustment they come from.
    particles: GunParticles,
}

// Ammo of a gun without the `ammo` field.
const DEFAULT_AMMO: &str = "scguns:powder_and_ball";

// Guns read from data, by id (`scguns:musket`).
static GUNS: RwLock<BTreeMap<String, Arc<Gun>>> = RwLock::new(BTreeMap::new());

// Builds a gun from the file; a missing or unusable field takes the default (no falloff, 1 shot, 1 pellet).
fn read_gun(id: &str, json: &Value) -> Gun {
    let number = |key: &str, default: f64| json.get(key).and_then(Value::as_f64).unwrap_or(default);
    let fall = |key: &str, default: f64| {
        json.get("falloff")
            .and_then(|object| object.get(key))
            .and_then(Value::as_f64)
            .unwrap_or(default)
    };
    let start = fall("start", 1000.0);
    Gun {
        id: id.to_string(),
        ammo: json.get("ammo").and_then(Value::as_str).map(str::to_string),
        kind: json.get("type").and_then(Value::as_str).map(str::to_string),
        damage: number("damage", 10.0),
        wear: number("wear", 1.0) as i32,
        rate: number("rate", 6.0) as i32,
        magazine: number("magazine", 1.0).clamp(1.0, 255.0) as u8,
        reload: number("reload", 50.0) as i32,
        pellets: number("pellets", 1.0).clamp(1.0, 255.0) as u8,
        spread: number("spread", 0.0),
        speed: number("speed", 5.0).max(0.1),
        life: number("life", 40.0).max(1.0) as u32,
        gravity: number("gravity", 0.0).clamp(0.0, 1.0),
        heavy: json["heavy"].as_bool().unwrap_or(false),
        draw: json["draw"].as_i64().unwrap_or(0).clamp(0, 200) as i32,
        pierce: json["pierce"].as_u64().unwrap_or(0).min(8) as u8,
        steady: json["steady"].as_f64().unwrap_or(1.0).clamp(0.0, 1.0),
        shield_wear: json["shield"]["wear"].as_i64().unwrap_or(5).clamp(0, 1000) as i32,
        shield_disable: json["shield"]["disable_chance"].as_f64().unwrap_or(0.0).clamp(0.0, 1.0),
        falloff_start: start,
        falloff_end: fall("end", 2000.0).max(start + 0.01),
        falloff_min: fall("min", 1.0),
        sounds: GunSounds::read(json),
        particles: GunParticles::read(json),
    }
}

// Reader of the `data/*/guns` folder, registered in lib.rs: loads the guns on every data reload.
struct Listener;

impl ServerReloadListener for Listener {
    fn prepare(
        &self,
        context: &ServerReloadContext,
    ) -> Result<Box<dyn ReloadApply>, ReloadResourceError> {
        let mut guns = BTreeMap::new();
        for id in context.list() {
            // A file that fails to read is left out; the rest goes on.
            let Some(json) = context
                .read(id)
                .and_then(|bytes| serde_json::from_slice::<Value>(bytes).ok())
            else {
                continue;
            };
            let key = format!("{}:{}", id.namespace(), id.path());
            guns.insert(key.clone(), Arc::new(read_gun(&key, &gun_types::expand(&json))));
        }
        Ok(<dyn ReloadApply>::new(move || {
            *GUNS.write_guard() = guns;
            ITEMS.guard().clear();
        }))
    }
}

pub fn register(event: &mut AddServerReloadListenersEvent<'_>) {
    ammo::register(event);
    if let (Ok(id), Ok(converter)) = (
        Identifier::parse("scguns:guns"),
        FileToIdConverter::json("guns"),
    ) {
        let _ = event.listeners.add_listener(id, converter, Arc::new(Listener));
    }
}

// Maximum bullets per shot, for safety.
const MAX_PELLETS: u8 = 32;

// While aiming, pellet spread is this fraction of the normal one.
const AIM_SPREAD: f64 = 0.5;
// Distance from the eyes of the shot particles, before the gun's `muzzle`.
const MUZZLE: f64 = 0.8;

// Bullets break blocks with hardness up to this value (torch 0, glass 0.3, rail 0.7), except those in the tag
// scguns:bullet_unbreakable (dirt, sand, leaves, plants...). Blocks a bullet passes through, like torches and
// rails, are only caught because the server checks its path every tick.
const MAX_HARDNESS: f32 = 0.7;
const BREAKABLE_EXCEPTIONS: &str = "scguns:bullet_unbreakable";
// Blocks only heavy guns break.
const DAMAGE_TYPES: [&str; 5] = [
    "scguns:bullet_killed",
    "scguns:bullet_eliminated",
    "scguns:bullet_executed",
    "scguns:bullet_annihilated",
    "scguns:bullet_decimated",
];
const ALWAYS_BREAKS: &str = "scguns:bullet_always_breaks";
const HEAVY_ONLY: &str = "scguns:bullet_heavy_only";
// Distance between the points checked along the bullet's path, in blocks.
const SWEEP_STEP: f64 = 0.5;

// A bullet in flight, computed by the server (not a game entity).
struct Bullet {
    owner: u128,
    // The mob that fired (none for a player's shot).
    mob: Option<u32>,
    dimension: String,
    gun: Arc<Gun>,
    // Where it came from (for damage falloff) and where the tracer starts (the muzzle).
    origin: [f64; 3],
    muzzle: [f64; 3],
    at: [f64; 3],
    velocity: [f64; 3],
    age: u32,
    // World clock when the bullet last moved: with the world frozen (/tick freeze) it waits.
    clock: Option<i64>,
    // Ticks in a row with the clock stopped.
    stalled: u8,
    // Targets it can still go through, and the one it just went through.
    pierce: u8,
    passed: Option<u128>,
    // Already entered water.
    wet: bool,
    ammo: Option<Arc<ammo::Ammo>>,
    // The shot it came from: a shield pays once per shot, not per pellet.
    shot: u64,
    // Point blank damage of this bullet (the shot's total split between pellets).
    damage: f32,
}

static BULLETS: Mutex<Vec<Bullet>> = Mutex::new(Vec::new());

// A reload in progress: valid while the player holds the same gun in the same slot.
struct Reload {
    player: u128,
    gun: Arc<Gun>,
    slot: usize,
    left: i32,
}

static RELOADS: Mutex<Vec<Reload>> = Mutex::new(Vec::new());

const MOD_ID: &str = "scguns";
// Id of the reload key (registered in lib.rs).
const RELOAD_KEY: &str = "reload";

// How many shots of each magazine each player has fired with each gun. The server only needs this for guns
// with more than one shot (the Doublet): the last of the magazine waits the whole reload.
static MAGAZINES: Mutex<BTreeMap<(u128, String), u8>> = Mutex::new(BTreeMap::new());

// Time until the next shot, in ticks. Single shot guns must reload after each shot, so they wait the
// whole reload (the original's `rate` of 6 ticks only applies between shots of one magazine).
fn next_wait(player: u128, gun: &Gun) -> i32 {
    if gun.magazine <= 1 {
        return gun.reload;
    }
    let mut fired = MAGAZINES.guard();
    let count = fired.entry((player, gun.id.clone())).or_insert(0);
    *count += 1;
    if *count >= gun.magazine {
        *count = 0;
        gun.reload
    } else {
        gun.rate
    }
}

// The "shoot" message, client to server. Its number says whether the player was aiming (1) or not (0).
static FIRE: Mutex<Option<ToServer<VarInt>>> = Mutex::new(None);

// The "reload" message, client to server.
static RELOAD: Mutex<Option<ToServer<VarInt>>> = Mutex::new(None);

pub fn keep(fire: ToServer<VarInt>) {
    *FIRE.guard() = Some(fire);
}

// The "recoil" message, server to client: 1 if the player was aiming, 0 if not.
static RECOIL_MSG: Mutex<Option<ToClient<VarInt>>> = Mutex::new(None);

pub fn keep_recoil(recoil: ToClient<VarInt>) {
    *RECOIL_MSG.guard() = Some(recoil);
}

// The "reload started" message, server to client: the reload length in ticks.
static RELOAD_MSG: Mutex<Option<ToClient<VarInt>>> = Mutex::new(None);

pub fn keep_reload_start(message: ToClient<VarInt>) {
    *RELOAD_MSG.guard() = Some(message);
}

pub fn keep_reload(reload: ToServer<VarInt>) {
    *RELOAD.guard() = Some(reload);
}

// The loaded data of the gun item in hand, if it is one (server).
// Gun items already resolved (item key and gun), rebuilt when data reloads.
static ITEMS: Mutex<Vec<(ItemKey, Arc<Gun>)>> = Mutex::new(Vec::new());

fn gun_for(host: &dyn Host, stack: &ItemStack) -> Option<Arc<Gun>> {
    let key = |name: &str| Identifier::parse(name).ok().and_then(|id| host.item_key(&id));
    {
        let mut items = ITEMS.guard();
        if items.is_empty() {
            *items = GUNS
                .read_guard()
                .values()
                .filter_map(|gun| Some((key(&gun.id)?, gun.clone())))
                .collect();
        }
        if let Some((_, gun)) = items.iter().find(|(item, _)| *item == stack.item()) {
            return Some(gun.clone());
        }
    }
    // Only a crossbow can be a disguised gun; other items do not even have their data read.
    if key("minecraft:crossbow") != Some(stack.item()) {
        return None;
    }
    let tag = mobs::disguised_as(stack)?;
    GUNS.read_guard()
        .values()
        .find(|gun| tag == Tag::String(gun.id.as_str().into()))
        .cloned()
}

// Gun id of an item (client): one of the guns the animations know.
pub fn gun_id(host: &dyn Host, stack: &ItemStack) -> Option<String> {
    animation::find_gun(|id| {
        Identifier::parse(id)
            .ok()
            .and_then(|key| host.item_key(&key))
            == Some(stack.item())
    })
}

// Id of the gun the player holds in the main hand (client), if it is a known one.
// For feel.rs.
pub fn holds_gun(host: &dyn ClientHost) -> bool {
    held_gun(host).is_some()
}

pub fn is_aiming(host: &dyn ClientHost) -> bool {
    aiming(host).is_some()
}

fn held_gun(host: &dyn ClientHost) -> Option<String> {
    let held = host
        .local_player()
        .and_then(|player| host.living(player.entity()))
        .and_then(|living| living.hand_item(host, Hand::Main))?;
    gun_id(host, &held)
}

// Ticks in a row the use (right) button has been held with one of our guns in the main hand.
static USE_HELD: AtomicU32 = AtomicU32::new(0);

// Whether the use button was clicked with the gun in hand since the last tick (the click was cancelled in the hook).
static USE_PRESSED: AtomicBool = AtomicBool::new(false);

// Ticks left in which a replayed click passes the hook without being cancelled.
static USE_REPLAY: AtomicU32 = AtomicU32::new(0);

// Ticks the button must be held to count as aiming: a shorter click is just a click and works
// as usual (open a door, place a block, use the off hand item).
const AIM_DELAY: u32 = 3;

// Whether the player is aiming: use (right) button held for AIM_DELAY ticks, no screen open, with one of
// our guns in the main hand. Returns the gun id.
fn aiming(host: &dyn ClientHost) -> Option<String> {
    if !host.playing() || USE_HELD.load(AtomicOrdering::Relaxed) < AIM_DELAY {
        return None;
    }
    let down = matches!(host.mapping("key.use"), Ok(Some(mapping)) if mapping.down);
    if !down {
        return None;
    }
    held_gun(host)
}

// Every tick: counts how long right click has been held with the gun. The hook cancels every use with
// the gun in hand (aiming uses nothing), so a quick click, released before it becomes aiming, is replayed here to
// work normally.
fn track_use(host: &mut dyn ClientHost) {
    let replay = USE_REPLAY.load(AtomicOrdering::Relaxed);
    if replay > 0 {
        USE_REPLAY.store(replay - 1, AtomicOrdering::Relaxed);
    }
    let using = host.playing()
        && matches!(host.mapping("key.use"), Ok(Some(mapping)) if mapping.down)
        && held_gun(host).is_some();
    if using {
        USE_HELD.fetch_add(1, AtomicOrdering::Relaxed);
        return;
    }
    let held = USE_HELD.swap(0, AtomicOrdering::Relaxed);
    let pressed = USE_PRESSED.swap(false, AtomicOrdering::Relaxed);
    if (held > 0 || pressed) && held < AIM_DELAY && held_gun(host).is_some() {
        USE_REPLAY.store(3, AtomicOrdering::Relaxed);
        let _ = host.click_mapping("key.use");
    }
}

// Field of view while aiming: narrows by the gun's amount. The game already smooths going in and out of aim.
pub fn compute_fov_modifier(host: &dyn ClientHost, event: &mut ComputeFovModifierEvent<'_>) {
    if let Some(gun) = aiming(host) {
        event.modifier *= animation::zoom(&gun);
    }
}

// Camera recoil, client side: degrees still to rise, to turn sideways and to come back.
struct Recoil {
    rise: f32,
    side: f32,
    recover: f32,
    // Ticks the camera stays up before it starts to come down.
    hold: u32,
}

static RECOIL: Mutex<Recoil> = Mutex::new(Recoil {
    rise: 0.0,
    side: 0.0,
    recover: 0.0,
    hold: 0,
});

// Fraction of the remaining rise (and turn) the camera covers each tick.
const RECOIL_CLIMB: f32 = 0.75;

// Time (ticks) the camera stays at the top of the recoil before coming down. Each new shot restarts
// the wait, so a burst keeps climbing.
const RECOIL_HOLD: u32 = 2;

// When fewer degrees than this remain to go up (or down), the camera finishes at once, without the
// slow tail.
const RECOIL_SNAP: f32 = 0.25;

// Fraction of the rise that comes back by itself after the shot (the rest stays: a burst drifts the aim up).
const RECOIL_RECOVER: f32 = 0.5;

// While aiming, recoil is this fraction of the normal one.
const AIM_RECOIL: f32 = 0.5;

// The server reported that a reload started (and how many ticks it takes). The client plays the reload clip of the
// gun held, with that length.
static PENDING_RELOAD: Mutex<Option<i32>> = Mutex::new(None);

pub fn reloading(ticks: i32) -> Result<(), String> {
    *PENDING_RELOAD.guard() = Some(ticks);
    Ok(())
}

fn start_reload_clip(host: &dyn ClientHost) {
    let Some(ticks) = PENDING_RELOAD.guard().take() else {
        return;
    };
    if let Some(gun) = held_gun(host) {
        animation::play_clip(&gun, "reload", Some(ticks as f32));
    }
}

// Gun held on the previous tick: switching to one of our guns plays the draw clip.
static LAST_HELD: Mutex<Option<String>> = Mutex::new(None);

fn track_held(host: &dyn ClientHost) {
    let now = held_gun(host);
    let mut last = LAST_HELD.guard();
    if *last != now {
        if let Some(gun) = &now {
            animation::play_clip(gun, "draw", None);
        }
        *last = now;
    }
}

// The server reported the shot happened (and whether the player aimed). The client applies recoil next tick with the
// gun held: so recoil and gun numbers come from the client's own animation files.
static PENDING_SHOT: Mutex<Option<bool>> = Mutex::new(None);

pub fn recoiled(value: i32) -> Result<(), String> {
    if let Some(click) = *CLICK_AT.guard() {
        let answer = click.elapsed().as_millis() as u64;
        *TIMING.guard() = Some((SERVER_GOT.load(AtomicOrdering::Relaxed), answer));
    }
    // This shot already had its kick and sound on the click.
    let left = PREDICTED.load(AtomicOrdering::Relaxed);
    if left > 0 {
        PREDICTED.store(left - 1, AtomicOrdering::Relaxed);
    } else {
        *PENDING_SHOT.guard() = Some(value & 1 != 0);
    }
    Ok(())
}

// Delay meter (mod setting, off by default): when the click happened, how long the request took to reach the server
// (singleplayer only, where both are in one process) and what to show on screen.
pub const DELAY_METER: &str = "delay_meter";
static CLICK_AT: Mutex<Option<Instant>> = Mutex::new(None);
static SERVER_GOT: AtomicU64 = AtomicU64::new(0);
static SERVER_SPENT: AtomicU64 = AtomicU64::new(0);
static TIMING: Mutex<Option<(u64, u64)>> = Mutex::new(None);
// Shots the client already showed that the server has not confirmed, ticks until giving up on them and until the next.
static PREDICTED: AtomicU32 = AtomicU32::new(0);
static PREDICT_FOR: AtomicU32 = AtomicU32::new(0);
static NEXT_SHOT: AtomicU32 = AtomicU32::new(0);
const DEFAULT_FIRE: &str = "scguns:item.blackpowder.fire";

// Shows kick, flash and sound at the click, without waiting for the server, when the shot should happen.
fn predict(host: &mut dyn ClientHost, aiming: bool) {
    if NEXT_SHOT.load(AtomicOrdering::Relaxed) > 0 {
        return;
    }
    let Some(player) = host.local_player() else {
        return;
    };
    // The game's own cooldown of the held item: nothing is shown while it runs.
    if host.local_held_cooldown_percent(Hand::Main).is_some_and(|left| left > 0.0) {
        return;
    }
    // Wet gun or still being drawn: no prediction.
    if player.entity().is_under_water(host) == Some(true) || !hud::drawn() {
        return;
    }
    let Some(held) = host
        .living(player.entity())
        .and_then(|living| living.hand_item(host, Hand::Main))
    else {
        return;
    };
    if loaded(&held) < 1 && player.has_infinite_materials(host) != Some(true) {
        return;
    }
    let Some(name) = held_gun(host) else {
        return;
    };
    // In singleplayer the gun data is at hand; on a server, the default applies.
    let gun = GUNS.read_guard().get(&name).cloned();
    let (sound_name, wait) = gun.map_or((DEFAULT_FIRE.to_string(), 6), |gun| {
        (gun.sounds.fire().to_string(), gun.rate.max(1) as u32)
    });
    let own = effects::Cue {
        name: sound_name,
        emitter: player.entity().id(),
        volume: 1.0,
        pitch: 1.0,
        range: effects::SHOT_RANGE,
        heard_by_emitter: false,
    };
    effects::play(host, &own);
    *PENDING_SHOT.guard() = Some(aiming);
    start_recoil(host);
    PREDICTED.fetch_add(1, AtomicOrdering::Relaxed);
    PREDICT_FOR.store(20, AtomicOrdering::Relaxed);
    NEXT_SHOT.store(wait, AtomicOrdering::Relaxed);
}

fn predict_tick(host: &mut dyn ClientHost) {
    let wait = NEXT_SHOT.load(AtomicOrdering::Relaxed);
    NEXT_SHOT.store(wait.saturating_sub(1), AtomicOrdering::Relaxed);
    let left = PREDICT_FOR.load(AtomicOrdering::Relaxed);
    PREDICT_FOR.store(left.saturating_sub(1), AtomicOrdering::Relaxed);
    // A predicted shot the server refused must not silence the next one.
    if left == 0 {
        PREDICTED.store(0, AtomicOrdering::Relaxed);
    }
    let shown = TIMING.guard().take();
    if let Some((got, answer)) = shown.filter(|_| host.setting_bool(DELAY_METER) == Some(true)) {
        let spent = SERVER_SPENT.load(AtomicOrdering::Relaxed);
        let line = format!("Shot: received in {got} ms, computed in {spent} ms, reply in {answer} ms");
        let _ = host.show_action_bar(Text::literal(line));
    }
}

// Adds the gun's recoil to what is still to be applied and starts its kick in hand.
fn start_recoil(host: &dyn ClientHost) {
    let Some(aiming) = PENDING_SHOT.guard().take() else {
        return;
    };
    let Some(gun) = held_gun(host) else {
        return;
    };
    let (up, side) = animation::camera_kick(&gun);
    let mut scale = if aiming { AIM_RECOIL } else { 1.0 };
    // Crouching and standing still steadies a rifle.
    let still = host.local_player().is_some_and(|player| {
        let entity = player.entity();
        entity.is_shift_key_down(host) == Some(true)
            && entity
                .velocity(host)
                .is_some_and(|velocity| velocity[0].hypot(velocity[2]) < 0.02)
    });
    if still {
        scale *= hud::steady();
    }
    let drift = (random() as f32 * 2.0 - 1.0) * side * scale;
    let mut recoil = RECOIL.guard();
    recoil.rise += up * scale;
    recoil.recover += up * scale * RECOIL_RECOVER;
    recoil.side += drift;
    recoil.hold = RECOIL_HOLD;
    animation::play_shot(&gun, scale, aiming);
    animation::flash(&gun, random() as f32, random() < 0.5);
}

// To hide the shooter's own flash particle in first person (they see the flash drawn on the gun):
// ticks since the last click it may still arrive, and the shooter's eyes when the camera is theirs.
static SHOT_WINDOW: AtomicU32 = AtomicU32::new(0);
static OWN_EYE: Mutex<Option<[f64; 3]>> = Mutex::new(None);
const SHOT_WINDOW_TICKS: u32 = 20;
// The flash particle spawns closer than this to the shooter's eyes.
const OWN_FLASH_RANGE: f64 = 3.0;

fn track_eye(host: &dyn ClientHost) {
    let left = SHOT_WINDOW.load(AtomicOrdering::Relaxed);
    SHOT_WINDOW.store(left.saturating_sub(1), AtomicOrdering::Relaxed);
    let eye = if host.camera_type().is_first_person() {
        host.camera().map(|camera| camera.position)
    } else {
        None
    };
    *OWN_EYE.guard() = eye;
}

pub fn particle_added(event: &mut ClientParticleAddedEvent<'_>) -> Flow {
    if SHOT_WINDOW.load(AtomicOrdering::Relaxed) == 0 {
        return Flow::Continue;
    }
    let is_flash = PARTICLE_KEYS
        .guard()
        .iter()
        .any(|(name, key)| *name == "scguns:muzzle_flash" && *key == event.options.ty);
    if !is_flash {
        return Flow::Continue;
    }
    let near = OWN_EYE
        .guard()
        .is_some_and(|eye| distance(eye, event.position) < OWN_FLASH_RANGE);
    let drawn = LAST_HELD.guard().as_deref().is_some_and(animation::draws_flash);
    if near && drawn {
        Flow::Cancel
    } else {
        Flow::Continue
    }
}

// One recoil step per tick: the camera rises (RECOIL_CLIMB of the rest each tick, the end at once), stays up
// for RECOIL_HOLD ticks and only then part returns (a quarter of the rest per tick). It turns sideways the same way
// it rises. In Minecraft a negative vertical angle is looking up.
fn apply_recoil(host: &mut dyn ClientHost) {
    let (pitch_by, yaw_by) = {
        let mut recoil = RECOIL.guard();
        let mut pitch = 0.0_f32;
        if recoil.rise > RECOIL_SNAP {
            let step = recoil.rise * RECOIL_CLIMB;
            recoil.rise -= step;
            pitch -= step;
        } else if recoil.rise > 0.0 {
            pitch -= recoil.rise;
            recoil.rise = 0.0;
        } else if recoil.hold > 0 {
            recoil.hold -= 1;
        } else if recoil.recover > RECOIL_SNAP {
            let step = recoil.recover * 0.25;
            recoil.recover -= step;
            pitch += step;
        } else {
            pitch += recoil.recover;
            recoil.recover = 0.0;
        }
        let yaw = if recoil.side.abs() > 0.01 {
            let step = recoil.side * RECOIL_CLIMB;
            recoil.side -= step;
            step
        } else {
            recoil.side = 0.0;
            0.0
        };
        (pitch, yaw)
    };
    if pitch_by == 0.0 && yaw_by == 0.0 {
        return;
    }
    // The current angle comes from the game camera (the client cannot read the player's rotation otherwise).
    let Some(camera) = host.camera() else {
        return;
    };
    // In the front camera the camera looks opposite to the player: undo that before applying.
    let (yaw, pitch) = if host.camera_type().is_mirrored() {
        (camera.yaw - 180.0, -camera.pitch)
    } else {
        (camera.yaw, camera.pitch)
    };
    let _ = host.set_local_rotation(yaw + yaw_by, pitch + pitch_by);
}

// The walking view bob, in blocks (right, up). The game multiplies it into the projection, and its translation
// is in the last column of the matrix (divided by each axis scale). Without bob the column is zero.
fn view_bob(host: &dyn ClientHost) -> [f32; 2] {
    let Some(camera) = host.camera() else {
        return [0.0, 0.0];
    };
    let (px, py) = (camera.projection[0], camera.projection[5]);
    if px.abs() < 1e-4 || py.abs() < 1e-4 {
        return [0.0, 0.0];
    }
    [
        (camera.projection[12] / px).clamp(-BOB_LIMIT, BOB_LIMIT),
        (camera.projection[13] / py).clamp(-BOB_LIMIT, BOB_LIMIT),
    ]
}

// The largest bob accepted (blocks): a bigger value is not walking bob.
const BOB_LIMIT: f32 = 0.25;

// Swing progress of each hand in the last frame (f32 bits).
static MAIN_SWING: AtomicU32 = AtomicU32::new(0);
static OFF_SWING: AtomicU32 = AtomicU32::new(0);

// Whether this off hand item is shown in the support hand of the gun: two handed guns (the short ones point with one
// arm), with a model and arms to draw. Shields stay as the game draws them.
fn goes_in_support_hand(host: &dyn ClientHost, gun: &str, stack: &ItemStack) -> bool {
    let shield = Identifier::parse("minecraft:shield")
        .ok()
        .and_then(|id| host.item_key(&id));
    animation::has_model(gun)
        && !animation::points_arm(gun)
        && host.local_player_arm_skin().is_some()
        && shield != Some(stack.item())
}

// The gun in the main hand, first person, every frame: if it is one of ours, the animation engine
// adds aim and kick to the hand pose.
pub fn render_hand(host: &dyn ClientHost, event: &mut RenderHandEvent<'_, '_>) -> Flow {
    if matches!(event.render.hand, Hand::Off) {
        // Off hand: if the main one holds one of our guns, its item sinks while aiming.
        OFF_SWING.store(event.render.swing.to_bits(), AtomicOrdering::Relaxed);
        if let Some(gun) = held_gun(host) {
            // With a two handed gun the item is drawn in the gun's support hand (below), not on the screen.
            let carried = event.render.stack;
            if carried.is_some_and(|stack| goes_in_support_hand(host, &gun, stack)) {
                return Flow::Cancel;
            }
            animation::offhand(&gun, &mut event.render.translation);
            // One handed gun: the free hand's item is what reaches out on an interaction.
            let swing = f32::from_bits(MAIN_SWING.load(AtomicOrdering::Relaxed));
            let reach = (swing.clamp(0.0, 1.0) * std::f32::consts::PI).sin();
            event.render.translation[1] += 0.1 * reach;
            event.render.translation[2] -= 0.15 * reach;
        }
        return Flow::Continue;
    }
    if !matches!(event.render.hand, Hand::Main) {
        return Flow::Continue;
    }
    let Some(stack) = event.render.stack else {
        return Flow::Continue;
    };
    let Some(gun) = gun_id(host, stack) else {
        return Flow::Continue;
    };
    // The gun hand never swings (attacks are cancelled): any swing here is an interaction, done by the other hand.
    MAIN_SWING.store(event.render.swing.to_bits(), AtomicOrdering::Relaxed);
    let off_swing = f32::from_bits(OFF_SWING.load(AtomicOrdering::Relaxed));
    let carried = host
        .local_player()
        .and_then(|player| host.living(player.entity()))
        .and_then(|living| living.hand_item(host, Hand::Off))
        .filter(|stack| goes_in_support_hand(host, &gun, stack));
    let other_hand = animation::OtherHand {
        item: carried.as_ref(),
        swing: event.render.swing.max(off_swing),
    };
    let is_aiming = aiming(host).is_some();
    let left_handed = host.gui_options().main_hand_left;
    let partial = event.render.partial;
    if animation::has_model(&gun) {
        // The gun has its own model: draw the hand with boxes instead of the game's drawing. If nothing is drawn
        // (texture not found, for example), the game draws as usual.
        let mut translation = [0.0_f32; 3];
        let mut rotation = [0.0_f32; 3];
        animation::apply(
            &gun,
            is_aiming,
            left_handed,
            view_bob(host),
            partial,
            &mut translation,
            &mut rotation,
        );
        let hold = animation::hold(&gun, left_handed);
        for axis in 0..3 {
            translation[axis] += hold[axis];
        }
        let side = if left_handed { -1.0 } else { 1.0 };
        let equip = event.render.equip;
        if animation::draw_model(
            &mut *event.draw,
            &gun,
            translation,
            rotation,
            side,
            equip,
            partial,
            host.local_player_arm_skin(),
            other_hand,
        ) {
            return Flow::Cancel;
        }
    }
    animation::apply(
        &gun,
        is_aiming,
        left_handed,
        view_bob(host),
        partial,
        &mut event.render.translation,
        &mut event.render.rotation,
    );
    Flow::Continue
}

// Left click on the client. With a gun in the main hand it never attacks or breaks blocks: it is cancelled, and
// a new click (not a held key) asks the server for the shot.
pub fn attack_key(
    host: &mut dyn ClientHost,
    event: &mut InteractionKeyMappingTriggeredEvent,
) -> Flow {
    if event.key == InteractionKey::Use {
        // With a gun in the main hand right click aims (held) and uses nothing: without this, aiming repeated the use
        // every 4 ticks (placing torches, opening doors...). A quick click is replayed in client_tick and passes here.
        if held_gun(host).is_none() || USE_REPLAY.load(AtomicOrdering::Relaxed) > 0 {
            return Flow::Continue;
        }
        if event.attempt == InteractionAttempt::Press {
            USE_PRESSED.store(true, AtomicOrdering::Relaxed);
        }
        event.swing_hand = false;
        return Flow::Cancel;
    }
    if event.key != InteractionKey::Attack || event.hand != Hand::Main {
        return Flow::Continue;
    }
    if held_gun(host).is_none() {
        return Flow::Continue;
    }
    if event.attempt == InteractionAttempt::Press {
        SHOT_WINDOW.store(SHOT_WINDOW_TICKS, AtomicOrdering::Relaxed);
        let aim = i32::from(aiming(host).is_some());
        *CLICK_AT.guard() = Some(Instant::now());
        if let Some(token) = FIRE.guard().as_ref() {
            let _ = token.send(host, &VarInt(aim));
        }
        predict(host, aim != 0);
    }
    // Cancelling the click does not stop the arm swing: without this the game's swing lifts the gun on each shot
    // and mixes with the kick (and other players see the arm hitting).
    event.swing_hand = false;
    Flow::Cancel
}

// Reload key, checked every client tick. The key press is always consumed (with no screen
// open), and only becomes a server request with one of our guns in hand.
pub fn client_tick(host: &mut dyn ClientHost) {
    animation::tick();
    track_eye(host);
    bullets::client_tick(host);
    effects::client_tick(host, |name| {
        PARTICLE_KEYS
            .guard()
            .iter()
            .find(|(known, _)| *known == name)
            .map(|(_, key)| *key)
    });
    predict_tick(host);
    track_use(host);
    track_held(host);
    start_reload_clip(host);
    hud::client_tick(host);
    start_recoil(host);
    apply_recoil(host);
    if host.consume_click(MOD_ID, RELOAD_KEY) && held_gun(host).is_some() {
        if let Some(token) = RELOAD.guard().as_ref() {
            let _ = token.send(host, &VarInt(0));
        }
    }
}

// The shot request reached the server.
pub fn fire(aim: i32, cx: &mut dyn IPayloadContext) -> Result<(), String> {
    let player = cx.player().map_err(|_| "sem jogador".to_string())?;
    let host = cx.server_host().map_err(|_| "sem servidor".to_string())?;
    let aiming = aim != 0;
    if let Some(click) = *CLICK_AT.guard() {
        SERVER_GOT.store(click.elapsed().as_millis() as u64, AtomicOrdering::Relaxed);
    }
    let started = Instant::now();
    let shot = shoot(host, player, aiming);
    SERVER_SPENT.store(started.elapsed().as_millis() as u64, AtomicOrdering::Relaxed);
    // The shot happened: tell the shooter so their client applies camera recoil (and whether aiming).
    if shot {
        if let Some(token) = RECOIL_MSG.guard().as_ref() {
            let _ = token.reply(cx, &VarInt(i32::from(aiming)));
        }
    }
    Ok(())
}

// How many rounds the gun has loaded (custom_data.loaded).
fn loaded(stack: &ItemStack) -> i32 {
    let Some(components) = stack.components() else {
        return 0;
    };
    let nbt = components.as_nbt();
    let Some(Tag::Compound(data)) = nbt.get(&"minecraft:custom_data".into()) else {
        return 0;
    };
    match data.get(&"loaded".into()) {
        Some(Tag::Int(count)) => *count,
        _ => 0,
    }
}

// The same gun with `count` rounds loaded, keeping the rest of custom_data.
fn with_loaded(stack: &ItemStack, count: i32, round: Option<&str>) -> Option<ItemStack> {
    let mut data = crate::blueprint::stored_data(stack);
    data.insert("loaded".into(), Tag::Int(count));
    if let Some(round) = round {
        ammo::mark(&mut data, round);
    }
    let mut patch = Compound::new();
    patch.insert("minecraft:custom_data".into(), Tag::Compound(data));
    let mut new = stack.clone();
    new.apply_components(&patch).ok()?;
    Some(new)
}

// A player's gun sound for whoever is near: each client plays it in the world, following its maker.
fn sound(host: &mut dyn ServerHost, player: PlayerRef, name: &str, volume: f32, pitch: f32) {
    cue(host, player.entity(), name, volume, pitch, effects::HANDLING_RANGE, false);
}

pub(crate) fn cue(
    host: &mut dyn ServerHost,
    entity: EntityRef,
    name: &str,
    volume: f32,
    pitch: f32,
    range: f64,
    heard_by_emitter: bool,
) {
    if let (Some(level), Some(at)) = (entity.level(host), entity.eye_position(host)) {
        let cue = effects::Cue {
            name: name.to_string(),
            emitter: entity.id(),
            volume,
            pitch,
            range,
            heard_by_emitter,
        };
        effects::send_cue(host, level, at, cue);
    }
}

// Shot particle keys. The game only resolves particles at registration, so all a gun
// may use (the KNOWN list) are requested there and kept here.
static PARTICLE_KEYS: Mutex<Vec<(&'static str, ParticleKey)>> = Mutex::new(Vec::new());

pub fn register_particles(registrar: &mut dyn Registrar) {
    let mut keys = PARTICLE_KEYS.guard();
    keys.clear();
    for &name in KNOWN {
        keys.push((name, registrar.particle_key(name)));
    }
}

// A particle burst waiting some ticks after the shot (its `delay`), with the point it will come from.
struct PendingParticles {
    player: u128,
    left: i32,
    name: String,
    at: [f64; 3],
    spread: f64,
    speed: f64,
    count: i32,
    ring: f64,
}

static PENDING_PARTICLES: Mutex<Vec<PendingParticles>> = Mutex::new(Vec::new());

// Sends a burst to the level with its type's key. A type without a key just drops the burst.
fn send_burst(
    host: &mut dyn ServerHost,
    level: LevelRef,
    name: &str,
    at: [f64; 3],
    spread: f64,
    speed: f64,
    count: i32,
    ring: f64,
) {
    let key = PARTICLE_KEYS
        .guard()
        .iter()
        .find(|(known, _)| *known == name)
        .map(|(_, key)| key.clone());
    let Some(key) = key else {
        return;
    };
    if ring > 0.0 {
        // The client builds the ring: one message instead of one per puff.
        let ring = effects::Ring {
            particle: name.to_string(),
            center: at,
            radius: ring,
            spread,
            count,
        };
        effects::send_ring(host, level, ring);
        return;
    }
    let _ = level.send_particles(
        host,
        &ParticleOptions::simple(key),
        None,
        at,
        [spread; 3],
        speed,
        count,
    );
}

// Releases the shot particles (flash and smoke) in front of the shooter, plus the gun's `muzzle` and each burst's
// `offset`. Those with `delay` wait in the queue. The server sends them to whoever is near.
fn spawn_particles(
    host: &mut dyn ServerHost,
    level: LevelRef,
    // The player of the delayed bursts; without one (a mob) all go out at once.
    player: Option<u128>,
    gun: &Gun,
    origin: [f64; 3],
    look: [f64; 3],
) {
    if gun.particles.bursts.is_empty() {
        return;
    }
    let muzzle = muzzle_point(origin, look, gun.particles.muzzle);
    for burst in &gun.particles.bursts {
        let at = muzzle_point(muzzle, look, burst.offset);
        if let Some(player) = player.filter(|_| burst.delay > 0) {
            PENDING_PARTICLES.guard().push(PendingParticles {
                player,
                left: burst.delay,
                name: burst.name.clone(),
                at,
                spread: burst.spread,
                speed: burst.speed,
                count: burst.count,
                ring: burst.ring,
            });
        } else {
            send_burst(
                host, level, &burst.name, at, burst.spread, burst.speed, burst.count, burst.ring,
            );
        }
    }
}

// Tick of the particle queue: sends the bursts whose time came and drops those of players who left.
fn tick_pending_particles(host: &mut dyn ServerHost) {
    let mut pending = std::mem::take(&mut *PENDING_PARTICLES.guard());
    if pending.is_empty() {
        return;
    }
    pending.retain_mut(|burst| {
        burst.left -= 1;
        if burst.left > 0 {
            return true;
        }
        if let Some(player) = host.player(burst.player) {
            if let Some(level) = player.level(host) {
                send_burst(
                    host,
                    level,
                    &burst.name,
                    burst.at,
                    burst.spread,
                    burst.speed,
                    burst.count,
                    burst.ring,
                );
            }
        }
        false
    });
    PENDING_PARTICLES.guard().extend(pending);
}

// The server does not trust the client: gun, direction, interval and ammo come from what it sees itself.
fn shoot(host: &mut dyn ServerHost, player: PlayerRef, aiming: bool) -> bool {
    let entity = player.entity();
    let Some(living) = host.living(entity) else {
        return false;
    };
    let Some(held) = living.hand_item(host, Hand::Main) else {
        return false;
    };
    let Some(gun) = gun_for(host, &held) else {
        return false;
    };
    if player.has_item_cooldown(host, &gun.id) != Some(false) {
        return false;
    }
    let (Some(eye), Some(look), Some(dimension)) = (
        entity.eye_position(host),
        entity.view_vector(host),
        player.dimension(host),
    ) else {
        return false;
    };

    // Outside Creative the gun needs loaded ammo (the reload key fills it).
    let creative = player.has_infinite_materials(host) == Some(true);
    let rounds = loaded(&held);
    if !creative && rounds < 1 {
        sound(host, player, "minecraft:block.dispenser.fail", 0.6, 1.4);
        return false;
    }

    // Draw time (pistols have none).
    if !quirks::draw_ready(host, player, gun.draw) {
        return false;
    }
    if quirks::wet_powder(host, entity, eye) {
        sound(host, player, "minecraft:block.fire.extinguish", 0.5, 1.8);
        let _ = player.set_item_cooldown(host, &gun.id, gun.rate.max(10));
        return false;
    }
    if gun.heavy {
        quirks::jump_boost(host, entity, look);
    }

    // Bullets leave from the eyes (so a wall against the player stops them), in the view direction, scattered if the
    // gun has spread. Shot damage is split evenly. `pos`, further ahead, is where the particles
    // come from.
    let start = [eye[0], eye[1] - 0.1, eye[2]];
    let pos = [
        start[0] + look[0] * MUZZLE,
        start[1] + look[1] * MUZZLE,
        start[2] + look[2] * MUZZLE,
    ];
    let muzzle = muzzle_point(pos, look, gun.particles.muzzle);
    let dimension = dimension.to_string();
    let pellets = gun.pellets.clamp(1, MAX_PELLETS);
    let damage = gun.damage / f64::from(pellets);
    let spread = if aiming {
        gun.spread * AIM_SPREAD
    } else {
        gun.spread
    };
    let round = ammo::for_shot(host, player, &gun, &held, creative);
    let shot = SHOTS.fetch_add(1, AtomicOrdering::Relaxed);
    for _ in 0..pellets {
        let direction = if spread > 0.0 {
            scatter(look, spread)
        } else {
            look
        };
        BULLETS.guard().push(Bullet {
            owner: player.uuid(),
            mob: None,
            dimension: dimension.clone(),
            gun: gun.clone(),
            origin: start,
            muzzle,
            at: start,
            velocity: direction.map(|value| value * gun.speed),
            age: 0,
            clock: None,
            stalled: 0,
            pierce: gun.pierce,
            passed: None,
            wet: false,
            ammo: round.clone(),
            shot,
            damage: damage as f32,
        });
    }

    // Only after the shot goes out is the loaded round spent and the gun worn. In Creative the wait
    // follows the gun's magazine; otherwise the wait between shots of a magazine is `rate`.
    let wait = if creative {
        next_wait(player.uuid(), &gun)
    } else {
        if let (Some(new), Some(slot)) = (with_loaded(&held, rounds - 1, None), player.selected_slot(host)) {
            let _ = player.set_inventory_slot(host, slot as u32, Some(new));
        }
        gun.rate
    };
    let _ = living.hurt_and_break(host, EquipmentSlot::MainHand, gun.wear);
    let _ = player.set_item_cooldown(host, &gun.id, wait);
    // The shooter already heard it on the click.
    let (name, volume) = (gun.sounds.fire(), gun.sounds.fire_volume());
    cue(host, player.entity(), name, volume, 1.0, effects::SHOT_RANGE, true);
    queue_shot_sounds(player.uuid(), &gun);
    // The first stretch happens now, without waiting for the end of the tick.
    let (mut mine, others): (Vec<Bullet>, Vec<Bullet>) = std::mem::take(&mut *BULLETS.guard())
        .into_iter()
        .partition(|bullet| bullet.shot == shot);
    let mut batch = Batch::default();
    mine.retain_mut(|bullet| fly(host, bullet, &mut batch));
    batch.send(host);
    BULLETS.guard().extend(others.into_iter().chain(mine));
    if let Some(level) = player.level(host) {
        spawn_particles(host, level, Some(player.uuid()), &gun, pos, look);
        world::noise(host, level, player);
    }
    true
}

fn scatter(look: [f64; 3], degrees: f64) -> [f64; 3] {
    let helper = if look[1].abs() < 0.99 {
        [0.0, 1.0, 0.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    let right = normalize(cross(look, helper));
    let up = cross(right, look);
    // The square root spreads points evenly over the cone's disk, not only near the center.
    let tilt = random().sqrt() * degrees.to_radians();
    let turn = random() * std::f64::consts::TAU;
    let (along_right, along_up) = (tilt.tan() * turn.cos(), tilt.tan() * turn.sin());
    normalize([
        look[0] + right[0] * along_right + up[0] * along_up,
        look[1] + right[1] * along_right + up[1] * along_up,
        look[2] + right[2] * along_right + up[2] * along_up,
    ])
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn normalize(v: [f64; 3]) -> [f64; 3] {
    let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if length < 1e-9 {
        return v;
    }
    [v[0] / length, v[1] / length, v[2] / length]
}

// A number between 0 and 1 (xorshift), seeded by the clock on first use. Only spread uses it, and needs no
// more than that.
static RANDOM: Mutex<u64> = Mutex::new(0);

pub fn random() -> f64 {
    let mut state = RANDOM.guard();
    if *state == 0 {
        *state = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|time| time.as_nanos() as u64)
            .unwrap_or(0x9E37_79B9_7F4A_7C15)
            | 1;
    }
    let mut x = *state;
    x ^= x >> 12;
    x ^= x << 25;
    x ^= x >> 27;
    *state = x;
    (x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64
}

// The reload request reached the server.
pub fn reload(cx: &mut dyn IPayloadContext) -> Result<(), String> {
    let player = cx.player().map_err(|_| "sem jogador".to_string())?;
    let host = cx.server_host().map_err(|_| "sem servidor".to_string())?;
    let started = start_reload(host, player);
    // The reload started: tell the player (and how long) so the client plays the animation.
    if let Some(ticks) = started {
        if let Some(token) = RELOAD_MSG.guard().as_ref() {
            let _ = token.reply(cx, &VarInt(ticks));
        }
    }
    Ok(())
}

// Starts the reload if the gun in hand has room, there is ammo in the inventory and the gun is not waiting. The
// item cooldown (and its bar) lasts the whole reload, which also blocks firing meanwhile.
fn start_reload(host: &mut dyn ServerHost, player: PlayerRef) -> Option<i32> {
    let Some(living) = host.living(player.entity()) else {
        return None;
    };
    let Some(held) = living.hand_item(host, Hand::Main) else {
        return None;
    };
    let Some(gun) = gun_for(host, &held) else {
        return None;
    };
    // No reload in Creative, and a full gun does not reload.
    if player.has_infinite_materials(host) == Some(true)
        || player.has_item_cooldown(host, &gun.id) != Some(false)
        || loaded(&held) >= i32::from(gun.magazine)
    {
        return None;
    }
    let Some(slot) = player.selected_slot(host) else {
        return None;
    };
    let next = ammo::next(host, player, &gun, &held, loaded(&held));
    if next.is_none_or(|id| ammo::stacks(host, player, &id).is_empty()) {
        sound(host, player, "minecraft:block.dispenser.fail", 0.6, 1.4);
        return None;
    }
    RELOADS.guard().push(Reload {
        player: player.uuid(),
        gun: gun.clone(),
        slot,
        left: gun.reload,
    });
    let _ = player.set_item_cooldown(host, &gun.id, gun.reload);
    // A gun with reload sounds plays them, timed; without them, the two game sounds remain, start
    // and finish.
    if gun.sounds.reload.is_empty() {
        sound(host, player, "minecraft:item.crossbow.loading_start", 0.8, 1.0);
    } else {
        play_reload_cues(host, player, &gun, -1, 0);
    }
    Some(gun.reload)
}

// Tick of the reloads in progress.
fn tick_reloads(host: &mut dyn ServerHost) {
    let mut reloads = std::mem::take(&mut *RELOADS.guard());
    if reloads.is_empty() {
        return;
    }
    reloads.retain_mut(|reload| reload_step(host, reload));
    RELOADS.guard().extend(reloads);
}

// Plays the reload sounds falling between two moments of it (ticks from the start): `previous` exclusive,
// `now` inclusive. Those past the reload time never play, and a cancelled reload plays no more.
fn play_reload_cues(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    gun: &Gun,
    previous: i32,
    now: i32,
) {
    for cue in due(&gun.sounds.reload, previous, now) {
        sound(host, player, &cue.name, cue.volume, cue.pitch);
    }
}

// A sound played shortly after the shot (the gun's `shot` sounds), waiting in the queue.
struct PendingSound {
    player: u128,
    left: i32,
    name: String,
    volume: f32,
    pitch: f32,
}

static PENDING_SOUNDS: Mutex<Vec<PendingSound>> = Mutex::new(Vec::new());

// Queues the after-shot sounds, each with its remaining ticks.
fn queue_shot_sounds(player: u128, gun: &Gun) {
    if gun.sounds.shot.is_empty() {
        return;
    }
    PENDING_SOUNDS
        .guard()
        .extend(gun.sounds.shot.iter().map(|cue| PendingSound {
            player,
            left: cue.at,
            name: cue.name.clone(),
            volume: cue.volume,
            pitch: cue.pitch,
        }));
}

// Tick of the queue: plays what is due and drops those of players who left.
fn tick_shot_sounds(host: &mut dyn ServerHost) {
    let mut pending = std::mem::take(&mut *PENDING_SOUNDS.guard());
    if pending.is_empty() {
        return;
    }
    pending.retain_mut(|sound_left| {
        sound_left.left -= 1;
        if sound_left.left > 0 {
            return true;
        }
        if let Some(player) = host.player(sound_left.player) {
            sound(
                host,
                player,
                &sound_left.name,
                sound_left.volume,
                sound_left.pitch,
            );
        }
        false
    });
    PENDING_SOUNDS.guard().extend(pending);
}

// One reload tick. Returns whether it goes on: not if the player left, switched gun or slot, or it
// finished.
fn reload_step(host: &mut dyn ServerHost, reload: &mut Reload) -> bool {
    let Some(player) = host.player(reload.player) else {
        return false;
    };
    let same_gun = host
        .living(player.entity())
        .and_then(|living| living.hand_item(host, Hand::Main))
        .and_then(|held| gun_for(host, &held))
        .is_some_and(|gun| gun.id == reload.gun.id);
    if !same_gun || player.selected_slot(host) != Some(reload.slot) {
        let _ = player.remove_item_cooldown(host, &reload.gun.id);
        return false;
    }
    reload.left -= 1;
    let elapsed = reload.gun.reload - reload.left;
    play_reload_cues(host, player, &reload.gun, elapsed - 1, elapsed);
    if reload.left > 0 {
        return true;
    }
    finish_reload(host, player, &reload.gun, reload.slot);
    false
}

// Reload finished: moves ammo from the inventory to the gun until the magazine is full.
fn finish_reload(host: &mut dyn ServerHost, player: PlayerRef, gun: &Gun, slot: usize) {
    let Some(held) = host
        .living(player.entity())
        .and_then(|living| living.hand_item(host, Hand::Main))
    else {
        return;
    };
    let have = loaded(&held).max(0);
    let mut needed = u32::from(gun.magazine).saturating_sub(have as u32);
    let mut taken = 0;
    let Some(round) = ammo::next(host, player, gun, &held, have) else {
        return;
    };
    for (index, stack) in ammo::stacks(host, player, &round) {
        if needed == 0 {
            break;
        }
        let take = needed.min(stack.count());
        let _ = player.set_inventory_slot(host, index, stack.shrink(take));
        needed -= take;
        taken += take;
    }
    if taken == 0 {
        return;
    }
    if let Some(new) = with_loaded(&held, have + taken as i32, Some(&round)) {
        let _ = player.set_inventory_slot(host, slot as u32, Some(new));
    }
    if gun.sounds.reload.is_empty() {
        sound(host, player, "minecraft:item.crossbow.loading_end", 0.8, 1.0);
    }
}

// Server tick: each bullet flies its stretch.
pub fn server_tick(host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
    if !matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
        return;
    }
    tick_reloads(host);
    tick_shot_sounds(host);
    tick_pending_particles(host);
    mobs::tick(host);
    mannequin::tick(host);
    world::tick(host);
    let mut bullets = std::mem::take(&mut *BULLETS.guard());
    if bullets.is_empty() {
        return;
    }
    let mut batch = Batch::default();
    bullets.retain_mut(|bullet| fly(host, bullet, &mut batch));
    batch.send(host);
    BULLETS.guard().extend(bullets);
}

static SHOTS: AtomicU64 = AtomicU64::new(0);
// (shot, target) pairs that already cost the shield.
static SHIELDED: Mutex<Vec<(u64, u128)>> = Mutex::new(Vec::new());
// The axe penalty: 5 seconds.
const SHIELD_COOLDOWN: i32 = 100;

// Whether the target catches the bullet on a shield: blocking and facing where it comes from. The mod decides by the
// bullet's direction (even works for your own shot), wears the shield and, depending on the gun, disables it.
fn shield_stops(host: &mut dyn ServerHost, victim: EntityRef, bullet: &Bullet) -> bool {
    let Some(living) = host.living(victim) else {
        return false;
    };
    if living.is_blocking(host) != Some(true) {
        return false;
    }
    let Some(view) = victim.view_vector(host) else {
        return false;
    };
    // Only the horizontal direction counts, as in the game.
    if view[0] * bullet.velocity[0] + view[2] * bullet.velocity[2] >= 0.0 {
        return false;
    }
    let slot = match living.used_item_hand(host) {
        Some(Hand::Main) => EquipmentSlot::MainHand,
        _ => EquipmentSlot::OffHand,
    };
    let Some(uuid) = victim.uuid(host) else {
        return true;
    };
    {
        let mut paid = SHIELDED.guard();
        if paid.contains(&(bullet.shot, uuid)) {
            return true;
        }
        if paid.len() >= 64 {
            paid.remove(0);
        }
        paid.push((bullet.shot, uuid));
    }
    let shield = living.equipment(host, slot);
    let at = bullet.at;
    if let Some(level) = victim.level(host) {
        let spot = victim.eye_position(host).unwrap_or(at);
        let _ = level.play_sound(host, "minecraft:item.shield.block", spot, SoundSource::Players, 1.0, 1.0);
    }
    let _ = living.hurt_and_break(host, slot, bullet.gun.shield_wear);
    if random() < bullet.gun.shield_disable {
        if let (Some(shield), Some(player)) = (shield, host.player(uuid)) {
            let group = host.item_cooldown_group(&shield);
            let _ = player.set_item_cooldown(host, &group, SHIELD_COOLDOWN);
            let _ = living.release_using_item(host);
        }
    }
    true
}

// A bullet standing in the air: a short streak where it is, resent every tick.
fn show_still(batch: &mut Batch, bullet: &Bullet) {
    let direction = normalize(bullet.velocity);
    batch.tracers.push((
        bullet.dimension.clone(),
        Tracer {
            from: std::array::from_fn(|axis| bullet.at[axis] - direction[axis] * 0.6),
            to: bullet.at,
            first: true,
            hit_block: false,
        },
    ));
}

// One flight tick: stops at the first wall (breaking fragile blocks) or first creature on the way. Returns
// whether the bullet goes on.
// A living entity nearby: reference, box and uuid.
type Near = (EntityRef, [[f64; 3]; 2], Option<u128>);

// What the bullets of one batch (a shot, or a tick) share, so each pellet does not ask for everything again.
#[derive(Default)]
struct Batch {
    // Blocks already checked with nothing fragile to break, and no water.
    swept: BTreeSet<[i32; 3]>,
    dry: BTreeSet<[i32; 3]>,
    // Blocks that already made sound, smoke and chips, and doors already forced.
    struck: BTreeSet<[i32; 3]>,
    doors: BTreeSet<[i32; 3]>,
    // The last entity search: the box and what was in it.
    near: Option<([f64; 3], [f64; 3], Vec<Near>)>,
    // Head boxes already measured, by entity uuid.
    heads: BTreeMap<u128, Option<[[f64; 3]; 2]>>,
    // Flight segments, by dimension, sent together at the end.
    tracers: Vec<(String, Tracer)>,
}

impl Batch {
    // Living entities in the box; a bigger search serves the following pellets.
    fn living(
        &mut self,
        host: &mut dyn ServerHost,
        level: LevelRef,
        low: [f64; 3],
        high: [f64; 3],
    ) -> &[Near] {
        let covered = self.near.as_ref().is_some_and(|(min, max, _)| {
            (0..3).all(|axis| min[axis] <= low[axis] && max[axis] >= high[axis])
        });
        if !covered {
            let low = low.map(|value| value - 3.0);
            let high = high.map(|value| value + 3.0);
            let mut found = Vec::new();
            for entity in level.entities_in(host, low, high).unwrap_or_default() {
                if host.living(entity).is_none() {
                    continue;
                }
                let Some(corners) = entity.bounding_box(host) else {
                    continue;
                };
                found.push((entity, corners, entity.uuid(host)));
            }
            self.near = Some((low, high, found));
        }
        self.near
            .as_ref()
            .map_or(&[][..], |(_, _, found)| found.as_slice())
    }

    fn send(mut self, host: &mut dyn ServerHost) {
        while let Some((dimension, _)) = self.tracers.first().cloned() {
            let (here, rest): (Vec<_>, Vec<_>) = self
                .tracers
                .into_iter()
                .partition(|(other, _)| *other == dimension);
            self.tracers = rest;
            if let Some(level) = host.level(&dimension) {
                bullets::send(host, level, here.into_iter().map(|(_, tracer)| tracer).collect());
            }
        }
    }
}

fn fly(host: &mut dyn ServerHost, bullet: &mut Bullet, batch: &mut Batch) -> bool {
    // The bullet goes on even if the shooter died or left.
    let Some(level) = host.level(&bullet.dimension) else {
        return false;
    };
    let from = bullet.at;
    // The first stretch always happens; afterwards, only when the world clock advances.
    let clock = level.game_time(host);
    if bullet.clock.is_some() && bullet.clock == clock {
        // One equal tick is just the shot's own; two or more, the world is frozen.
        bullet.stalled = bullet.stalled.saturating_add(1);
        if bullet.stalled > 1 {
            show_still(batch, bullet);
        }
        return true;
    }
    bullet.clock = clock;
    bullet.stalled = 0;
    bullet.age += 1;
    let mut to: [f64; 3] = std::array::from_fn(|axis| from[axis] + bullet.velocity[axis]);
    let mut wall = false;
    // The block it stopped on.
    let mut struck = None;
    // Each fragile block hit breaks and the path is checked again.
    for attempt in 0..8 {
        let Some(hit) = level.clip(host, from, to, ClipBlock::Collider, ClipFluid::None) else {
            // A stretch outside the loaded world.
            return false;
        };
        if hit.miss {
            break;
        }
        if attempt < 7 && break_if_fragile(
            host,
            level,
            hit.block,
            bullet.gun.heavy,
            &bullet.dimension,
            bullet.owner,
        ) {
            continue;
        }
        to = hit.location;
        struck = Some(hit.block);
        // A forced door gets no bullet hole.
        wall = !(bullet.gun.heavy && {
            // The door gets one push per batch, not one per pellet.
            let column = [hit.block[0], 0, hit.block[2]];
            batch.doors.contains(&column)
                || (impact::force_door(host, level, hit.block, bullet.velocity)
                    && batch.doors.insert(column))
        });
        break;
    }
    // Fragile blocks without collision (torches, for example).
    if distance(from, to) > 0.0001 {
        sweep(
            host,
            level,
            from,
            to,
            bullet.gun.heavy,
            &bullet.dimension,
            bullet.owner,
            &mut batch.swept,
        );
    }
    let low = std::array::from_fn(|axis| from[axis].min(to[axis]) - 1.0);
    let high = std::array::from_fn(|axis| from[axis].max(to[axis]) + 1.0);
    let mut target: Option<(f64, EntityRef, bool)> = None;
    // A little past this tick's end, for a head just beyond it.
    let reach: [f64; 3] = std::array::from_fn(|axis| to[axis] + bullet.velocity[axis] * 0.15);
    let nearby = batch.living(host, level, low, high).to_vec();
    for (entity, corners, uuid) in nearby {
        // The shooter is only ignored as it leaves the muzzle.
        if (bullet.age == 1 && uuid == Some(bullet.owner))
            || (uuid.is_some() && uuid == bullet.passed)
        {
            continue;
        }
        let body = bullets::hit_box(from, to, corners);
        // Heads of long bodies stick out of the body box.
        let wide = [
            corners[0].map(|value| value - 1.2),
            corners[1].map(|value| value + 1.2),
        ];
        if bullets::hit_box(from, to, wide).is_none() {
            continue;
        }
        let head = match uuid {
            Some(uuid) => *batch
                .heads
                .entry(uuid)
                .or_insert_with(|| headshot::head_box(host, entity)),
            None => headshot::head_box(host, entity),
        };
        let on_head = head.and_then(|head| headshot::crosses(from, reach, head));
        // A head outside the body box is a hit on its own, but only within this tick's stretch.
        let head_only = head.and_then(|head| headshot::crosses(from, to, head));
        if let Some(t) = body.or(head_only) {
            if target.is_none_or(|(best, _, _)| t < best) {
                target = Some((t, entity, on_head.is_some()));
            }
        }
    }
    if let Some((t, _, _)) = target {
        to = std::array::from_fn(|axis| from[axis] + (to[axis] - from[axis]) * t);
        wall = false;
    }
    // Target, TNT, bell, block sound and chips; TNT gets no hole.
    let mut stopped = false;
    if let Some(pos) = struck.filter(|_| wall && target.is_none()) {
        // Sound, chips and smoke once per block; the hole is per pellet.
        if batch.struck.insert(pos) {
            stopped = true;
            wall = world::strike(host, level, pos, to, &bullet.dimension);
        }
    }
    let first = bullet.age == 1;
    batch.tracers.push((
        bullet.dimension.clone(),
        Tracer {
            from: if first { bullet.muzzle } else { from },
            to,
            first,
            hit_block: wall,
        },
    ));
    if let Some((_, victim, critical)) = target {
        if shield_stops(host, victim, bullet) {
            send_burst(host, level, "minecraft:crit", to, 0.05, 0.1, 4, 0.0);
            return false;
        }
        let owner = match bullet.mob {
            Some(mob) => host.entity(mob),
            None => host.player(bullet.owner).map(|player| player.entity()),
        };
        let extra = bullet
            .ammo
            .as_deref()
            .map_or(1.0, |ammo| ammo::multiplier(host, ammo, victim));
        let head = if critical { headshot::MULTIPLIER } else { 1.0 };
        let damage =
            bullet.damage * head * (falloff(&bullet.gun, distance(bullet.origin, to)) * extra) as f32;
        if critical {
            headshot::effects(host, level, to);
        }
        // Reset the damage cooldown so every pellet counts. The shooter as direct cause makes knockback (and the
        // shield) work from their position.
        let _ = victim.set_damage_cooldown_time(host, 0);
        // Each death picks one of the messages. If the damage type fails, the arrow one applies.
        let pick = (random() * DAMAGE_TYPES.len() as f64) as usize % DAMAGE_TYPES.len();
        if victim.hurt(host, DAMAGE_TYPES[pick], damage, owner, owner) != Some(true) {
            let _ = victim.hurt(host, "minecraft:arrow", damage, owner, owner);
        }
        if bullet.gun.heavy {
            let away = distance(bullet.origin, to);
            quirks::point_blank(host, victim, bullet.shot, away, bullet.velocity);
        }
        if let (Some(ammo), Some(living)) = (bullet.ammo.as_deref(), host.living(victim)) {
            ammo::affect(host, ammo, victim, living, bullet.shot);
        }
        send_burst(host, level, "minecraft:crit", to, 0.05, 0.1, 4, 0.0);
        // A rifle bullet goes through the first target and keeps half of its damage.
        if bullet.pierce > 0 {
            bullet.pierce -= 1;
            bullet.damage *= 0.5;
            bullet.passed = victim.uuid(host);
            bullet.at = to;
            return true;
        }
        return false;
    }
    if stopped {
        send_burst(host, level, "minecraft:smoke", to, 0.03, 0.01, 3, 0.0);
    }
    if struck.is_some() && target.is_none() && (stopped || wall) {
        return false;
    }
    if !world::water(host, level, bullet, from, to, &mut batch.dry) {
        return false;
    }
    bullet.at = to;
    bullet.velocity[1] -= bullet.gun.gravity;
    bullet.age < bullet.gun.life
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    let (x, y, z) = (b[0] - a[0], b[1] - a[1], b[2] - a[2]);
    (x * x + y * y + z * z).sqrt()
}

// Checks the blocks along the path, every SWEEP_STEP, and a little past the end: the block where the
// bullet stopped (glass, Glowstone...) is just beyond the point where it was held.
fn sweep(
    host: &mut dyn ServerHost,
    level: LevelRef,
    from: [f64; 3],
    to: [f64; 3],
    heavy: bool,
    dimension: &str,
    shooter: u128,
    swept: &mut BTreeSet<[i32; 3]>,
) {
    let length = distance(from, to);
    let dir = [
        (to[0] - from[0]) / length,
        (to[1] - from[1]) / length,
        (to[2] - from[2]) / length,
    ];
    let mut tested: Option<[i32; 3]> = None;
    let mut along = 0.0;
    loop {
        let reach = f64::min(along, length + 0.3);
        let pos = [
            (from[0] + dir[0] * reach).floor() as i32,
            (from[1] + dir[1] * reach).floor() as i32,
            (from[2] + dir[2] * reach).floor() as i32,
        ];
        if tested != Some(pos) {
            tested = Some(pos);
            if !swept.contains(&pos)
                && !break_if_fragile(host, level, pos, heavy, dimension, shooter)
            {
                swept.insert(pos);
            }
        }
        if along >= length + 0.3 {
            break;
        }
        along += SWEEP_STEP;
    }
}

// Breaks the block if fragile: not air nor a loose plant, low hardness and not in the exception tag.
fn break_if_fragile(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    heavy: bool,
    dimension: &str,
    shooter: u128,
) -> bool {
    let Some(state) = level.block_state(host, pos) else {
        return false;
    };
    // Blocks in this tag break whatever their hardness (pointed dripstone: what hangs below falls, as in vanilla).
    let always = level
        .block(host, pos)
        .is_some_and(|key| host.block_in_tag(key, ALWAYS_BREAKS) == Some(true));
    if !always {
        let facts = host.block_states();
        if facts.replaceable(state) != Some(false) {
            return false;
        }
        match facts.destroy_speed(state) {
            Some(hardness) if (0.0..=MAX_HARDNESS).contains(&hardness) => {}
            _ => return false,
        }
    }
    let Some(key) = level.block(host, pos) else {
        return false;
    };
    // Only breaks when sure the block is not in the exception list (if the tag is unavailable, nothing breaks).
    if host.block_in_tag(key, BREAKABLE_EXCEPTIONS) != Some(false) {
        return false;
    }
    if quirks::is_lit_flame(host, level, pos) {
        return false;
    }
    if !heavy && host.block_in_tag(key, HEAVY_ONLY) != Some(false) {
        return false;
    }
    let contents = impact::contents(host, level, pos);
    let _ = level.destroy_block(host, pos, true, None, false);
    impact::release(host, level, pos, contents, dimension, shooter);
    true
}

// Fraction of damage left at this distance (blocks): all up to `falloff_start`, `falloff_min` from
// `falloff_end` on. Between them the loss grows with the square of the distance: it drops slowly at first and faster
// near the end, like the bullet's path.
fn falloff(gun: &Gun, blocks: f64) -> f64 {
    if blocks <= gun.falloff_start {
        1.0
    } else if blocks >= gun.falloff_end {
        gun.falloff_min
    } else {
        let t = (blocks - gun.falloff_start) / (gun.falloff_end - gun.falloff_start);
        1.0 - (1.0 - gun.falloff_min) * t * t
    }
}
