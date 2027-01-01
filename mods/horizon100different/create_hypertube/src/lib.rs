//! Create: Hypertube — the one `impl Hooks` at the crate root.
//!
//! Upstream's `HyperEntranceBlock.getStateForPlacement` and `HypertubeBlock.getState` are
//! [`BlockPart`] methods on the two carried blocks (`state_for_placement` and `update_shape`), and
//! the travel is the [`Hooks::server_tick`] hook: a run spans many blocks and a traveller, so no
//! single block owns it and it is not a Part.
//!
//! The rules themselves live in [`runtime`], pure and tested by `cargo test` without the game.

pub mod runtime;

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicI64, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use mod_api::{
    self, BlockKey, BlockPart, BlockPos, BlockShapeKind, BlockState, BlockUpdateFlags,
    CameraPoseEvent, CollisionExclusionsError, EntityRef, Hooks, Host, HostBlockStates, LevelHost,
    LevelRef, LevelTicksHost, Registrar, RegistrationContext, ServerHost,
    ServerTickEvent, ServerTickPhase, StateForPlacementEvent, UpdateShapeEvent,
};
// The curved tube renderer's geometry types.
use mod_api::{SubmitCustomGeometryEvent, WorldDepth, WorldQuad};
// The client tick's types.
use mod_api::{ClientHost, ClientTickPostEvent};
// The suction particle's and the readout command's types, on their own line so the block above stays as it was.
use mod_api::{
    ClientParticleAddedEvent, Command, Flow, LoopContext, ParticleKey, ParticleOptions,
    RegisterCommandsEvent, RunModCommandEvent, SoundPlay, SoundRef, SoundSource, SoundState, Text,
};
// The config hooks' types, kept on their own short line so the block above stays as it was.
use mod_api::{ConfigKind, ConfigLoadingEvent, HostSide, RegisterConfigsEvent};
// The escape key's registration.
use mod_api::{KeyConflictContext, KeyRegistration};
// The particle provider's types.
use mod_api::{ModParticle, ParticleProvider};
// The damage and break hooks' types.
use mod_api::{BreakBlockEvent, LevelRandomHost, LivingIncomingDamageEvent};

use crate::runtime::{
    Axis, CAMERA_BEHIND, Cell, Dir, LoopAction, REENTRY_TICKS, Ride, ServerConfig, SoundPhase,
    TRAVELLER_TAG, World, can_open, centre, detached_camera, entrance_collision, entrance_mouth,
    escape_step, exclusion_boxes, feet_cell, format_server_config, has_block_in_front, lock_step,
    loop_action, may_pull, may_travel_with, near_entrance, open_action, parse_server_config, plan,
    ride_speed, sounds_state, starts_ride, suction_particle, suction_step, sweep_due,
    tube_collision, waterlogs,
};
// The travel damage immunity and the break refusal's rules.
use crate::runtime::{IMMUNITY_TICKS, break_refused, damage_verdict};
// The curved tube renderer's rules and the exit momentum's helpers.
use crate::runtime::{TUBE_RADIUS, corner_at, exit_velocity, look_vector, tube_quads};

/// The mod's id, as the manifest and the config service name it.
const MOD_ID: &str = "create_hypertube";
/// The tube block's id.
const TUBE: &str = "create_hypertube:hypertube";
/// The entrance block's id.
const ENTRANCE: &str = "create_hypertube:hypertube_entrance";
/// The suction particle's id: the jar's own `ModParticles.SUCTION_PARTICLE`.
const SUCTION: &str = "create_hypertube:suction_particle";
/// The readout command and the permission level it needs: a harness aid
/// (the jar has no such command), because the client's particle census is
/// keyed by engine type and cannot name a mod's own particle.
const SUCTION_USAGE: &str = "create_hypertube particles";
/// The sound readout, a harness aid too: the sound census counts only sounds
/// the engine started, and a run with no audio output can start none.
const SOUNDS_USAGE: &str = "create_hypertube sounds";
/// The detached camera's readout, a harness aid: the ctl's own `camera` command
/// reports only the control camera it was given, never a mod's pose.
const CAMERA_USAGE: &str = "create_hypertube camera";
/// The speed readout, a harness aid: the config the travel rule holds and the
/// speed of the last ride started are not visible in any ctl reply.
const SPEED_USAGE: &str = "create_hypertube speed";
/// The collision readout, a harness aid: the tube's declared collision shape
/// and the collision exclusions a ride set are not visible in any ctl reply.
const COLLISION_USAGE: &str = "create_hypertube collision";
/// The immunity readout, a harness aid: a zeroed hit and the armed one-shot
/// immunity are not visible in any ctl reply.
const IMMUNITY_USAGE: &str = "create_hypertube immunity";
/// The open-state readout, a harness aid: the entrance's `open` is one block
/// property, but which writes the port made to it is not visible in any ctl reply.
const OPEN_USAGE: &str = "create_hypertube open";
const COMMAND_LEVEL: u8 = 2;
/// The suction sound's event, the jar's `ModSounds.SUCTION` entry in the carried
/// `assets/create_hypertube/sounds.json` (`sounds/suction.ogg`).
const SUCTION_SOUND: &str = "create_hypertube:suction";
/// The travelling sound's event: the jar's `traveling` entry in the same carried
/// `sounds.json`, whose only sound is `create_hypertube:wind_tunnel`
/// (`sounds/wind_tunnel.ogg`).
const TRAVEL_SOUND: &str = "create_hypertube:traveling";
/// The looping suction sound the client started, if one is alive.
static SUCTION_SOUND_REF: Mutex<Option<SoundRef>> = Mutex::new(None);
/// The looping travelling sound the client started, if one is alive.
static TRAVEL_SOUND_REF: Mutex<Option<SoundRef>> = Mutex::new(None);
/// Plays of the port's sounds the client asked for since launch (accepted
/// `play_local_sound` calls).
static SOUND_PLAYS: AtomicU64 = AtomicU64::new(0);
/// Whether the loaded resources carry `create_hypertube:suction` (0 not asked,
/// 1 no, 2 yes): asked once per session, since the list is every sound event.
static SOUND_AVAILABLE: AtomicU8 = AtomicU8::new(0);
/// The last `SoundState` the suction loop was in (0 none, 1 waiting, 2 playing,
/// 3 stopped): a command runs on the server side and cannot read it itself.
static SOUND_STATE: AtomicU8 = AtomicU8::new(0);
/// The last `SoundState` the travelling loop was in, coded as [`SOUND_STATE`].
static TRAVEL_SOUND_STATE: AtomicU8 = AtomicU8::new(0);
/// Suction particles the client has emitted since launch (accepted calls).
static SUCTION_EMITTED: AtomicU64 = AtomicU64::new(0);
/// A counter the emission cycles its random-looking offsets with: the client
/// has no writable level random (`level_random` answers None on a client of a
/// server), so the draws come from this sequence, not the level's.
static SUCTION_SEQUENCE: AtomicU64 = AtomicU64::new(0);
/// The suction particle's key, shared by every side of the session (a client
/// and its integrated server must agree on the slot).
static SUCTION_KEY: OnceLock<ParticleKey> = OnceLock::new();
/// Suction particles the client was about to create since launch: the
/// `client_particle_added` count for this mod's own type, the client half's
/// observable (the census cannot see a server-sent particle).
static SUCTION_SEEN: AtomicU64 = AtomicU64::new(0);
/// Every client particle creation counted, and the readout's context when the
/// suction count is zero.
static PARTICLES_SEEN: AtomicU64 = AtomicU64::new(0);
/// Readouts the command has answered since launch: each answer names its own,
/// so a reader never takes an earlier answer for this one.
static READOUTS: AtomicU64 = AtomicU64::new(0);
/// The last client tick's `[player x, y, z, camera x, y, z, live particles]`,
/// printed by the readout: a mouth that is not where the client is, a camera
/// far from it, or a particle engine that never holds a particle is what each
/// number tells apart when the suction count does not grow.
static CLIENT_AT: Mutex<[f64; 7]> = Mutex::new([f64::NAN; 7]);
/// What the last camera frame wrote, for [`CAMERA_USAGE`]: the pose and the
/// ride point it anchored on, `None` when it wrote nothing.
static CAMERA_READ: Mutex<Option<CameraRead>> = Mutex::new(None);
/// The local ride the next camera frame poses from: the anchor point and the
/// traveller, snapshotted by the client tick (a tick may read the game; the
/// per-frame hook reads only this).
static CAMERA_RIDE: Mutex<Option<([f64; 3], [f64; 3])>> = Mutex::new(None);
/// One ride as the client needs it: the traveller's UUID, the anchor point on
/// the run, the traveller's position, and the collision exclusions its
/// remaining cells take (the client moves its player itself, so it sets the
/// same boxes as the server).
struct RideView {
    traveller: u128,
    anchor: [f64; 3],
    position: [f64; 3],
    exclusions: Vec<[f64; 6]>,
}
/// Every ride in progress, as the client needs it. Published by the
/// server tick (the ride table lives there) and read by the client tick. A
/// static, not a `Mod` field, for the same reason the readouts are: the two
/// sides of a session reach one static, and a field is not guaranteed to be
/// shared.
static RIDE_VIEWS: Mutex<Vec<RideView>> = Mutex::new(Vec::new());
/// Server-side collision-exclusion sets the pin accepted (non-empty boxes).
static EXCLUSION_SERVER_SETS: AtomicU64 = AtomicU64::new(0);
/// Client-side collision-exclusion sets the pin accepted (non-empty boxes).
static EXCLUSION_CLIENT_SETS: AtomicU64 = AtomicU64::new(0);
/// The most boxes one collision-exclusion set carried.
static EXCLUSION_MOST: AtomicU64 = AtomicU64::new(0);
/// The last refusal of a collision-exclusion call (0 none; [`exclusion_code`]).
static EXCLUSION_ERROR: AtomicU8 = AtomicU8::new(0);
/// The boxes the client last set, so an unchanged set is not sent every tick.
static CLIENT_EXCLUSIONS: Mutex<Option<Vec<[f64; 6]>>> = Mutex::new(None);
/// The curved tube renderer's readout, a harness aid: the corner geometry the
/// last frame submitted. The jar draws it with `BezierTextureRenderer`, and no
/// ctl reply can name a mod's own geometry.
const RENDERER_USAGE: &str = "create_hypertube renderer";
/// The curve's colour: opaque magenta, which no carried texture uses, so a
/// frame's pixels of it are exactly the submitted geometry.
const CURVE_COLOR: u32 = 0xFFFF_00FF;
/// How far the corner scan reaches around the player, blocks.
const CORNER_SCAN: i32 = 8;
/// How far above and below the player's feet the scan reaches, blocks.
const CORNER_SCAN_Y: i32 = 2;
/// Client ticks between two scans of the corners around the player.
const CORNER_CACHE_TICKS: i64 = 10;
/// One corner's sampled curve, as the client tick publishes it.
type CornerCurve = Vec<[f64; 3]>;
/// The scan's cache key: the player's cell and the tick bucket it was taken in.
type CornerKey = ([i32; 3], i64);
/// The corners near the player, as the last scan found them: the client tick
/// publishes them and the frame hook draws them (a frame reads no world, the
/// same split the camera keeps).
static CORNER_VIEWS: Mutex<Vec<CornerCurve>> = Mutex::new(Vec::new());
/// The key of the scan behind [`CORNER_VIEWS`], so a scan runs once a bucket.
static CORNER_CACHE: Mutex<Option<CornerKey>> = Mutex::new(None);
/// Client ticks since launch: the scan's clock.
static CLIENT_TICKS: AtomicI64 = AtomicI64::new(0);
/// What the last frame's renderer drew, for [`RENDERER_USAGE`].
#[derive(Clone)]
struct RendererRead {
    corners: usize,
    vertices: usize,
    points: Vec<[f64; 3]>,
}
/// The last [`RENDERER_USAGE`] read: the frame hook is its only writer.
static RENDERER_READ: Mutex<Option<RendererRead>> = Mutex::new(None);
/// The escape key's registration id and default key: the jar's `ModKeybinds.ESCAPE`
/// (`key.hypertube.tube_escape`, LEFT SHIFT).
const ESCAPE_ID: &str = "escape";
const ESCAPE_KEY: &str = "key.keyboard.left.shift";
/// The escape hold's charge, as an `f32`'s bits: charged by the client tick.
static ESCAPE_CHARGE: AtomicU32 = AtomicU32::new(0);
/// The riders whose client completed the escape hold (the jar's
/// `EscapeTubePacket`): the client tick cannot reach the server's ride table (a
/// `Mod` field is not shared between the two sides - see [`RIDE_VIEWS`]), so it
/// posts the request here and the server tick applies it, as the packet does.
static ESCAPE_REQUESTS: Mutex<Vec<u128>> = Mutex::new(Vec::new());
/// The property the entrance's mouth points along.
const FACING: &str = "facing";
/// The entrance's other state properties: the jar's `LOCKED`, `IN_FRONT`
/// (`has_block_in_front`), `POWERED` and `WATERLOGGED` (the last one the template's).
const LOCKED: &str = "locked";
const IN_FRONT: &str = "has_block_in_front";
const POWERED: &str = "powered";
const WATERLOGGED: &str = "waterlogged";
/// The entrance's `open` state: the jar's `OPEN`, true while a traveller is near
/// enough for its mouth to open.
const OPEN: &str = "open";
/// The water block, and vanilla water's fluid tick delay: the waterlogged
/// entrance's scheduled tick.
const WATER: &str = "minecraft:water";
const WATER_TICK_DELAY: i32 = 5;
/// The server config file, relative to the game's `config/` folder: the jar's
/// NeoForge name for `ServerConfig`.
const CONFIG_FILE: &str = "create_hypertube-server.toml";

/// The six faces, in the order the tube's side reads and the jar's `getState` walks them.
const FACES: [Dir; 6] = [
    Dir::North,
    Dir::East,
    Dir::South,
    Dir::West,
    Dir::Up,
    Dir::Down,
];

/// The tube's four block-state properties.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TubeState {
    north_south: bool,
    east_west: bool,
    up_down: bool,
    connected: bool,
}

/// The jar's `HypertubeBlock.getState`: one axis at a time, in the order north/south, east/west,
/// up/down, and `connected` only on a real arm. `sides` says whether a tube or an entrance stands
/// on each face, `[north, east, south, west, up, down]`.
fn tube_state(sides: [bool; 6]) -> TubeState {
    let [north, east, south, west, up, down] = sides;
    let north_south = north || south;
    let east_west = (east || west) && !north_south;
    let up_down = (up || down) && !north_south && !east_west;
    TubeState {
        north_south,
        east_west,
        up_down,
        connected: north_south || east_west || up_down,
    }
}

/// What one cell holds, from the block's identity, a tube's axis and an entrance's `facing`
/// property. A state without the property keeps the block's own default, north, as the jar's
/// `DEFAULT_FACING` does.
fn cell_of(tube: Option<Axis>, is_entrance: bool, facing: Option<&str>) -> Cell {
    if let Some(axis) = tube {
        Cell::Tube(axis)
    } else if is_entrance {
        Cell::Entrance(facing.and_then(Dir::from_name).unwrap_or(Dir::North))
    } else {
        Cell::Other
    }
}

/// One traveller's ride: the entity to move, and where along the run it is.
struct Rider {
    /// The traveller, whatever kind it is. A handle that stops resolving (the entity left,
    /// died or changed level) makes the next teleport refuse, which ends the ride.
    entity: EntityRef,
    ride: Ride,
    /// Whether the traveller is a player: only players keep collision exclusions at this pin.
    player: bool,
}

/// One entrance the port opened, kept until no eligible traveller is near it: the
/// jar's block entity ticks itself, a content block has none, so the server tick
/// re-checks each remembered entrance.
struct OpenedEntrance {
    level: LevelRef,
    pos: [i32; 3],
    /// The traveller that opened it, re-read every tick: it may leave, die, change
    /// level or finish its ride.
    opener: EntityRef,
    uuid: u128,
}

/// What the last camera frame wrote: the pose it set and the ride point it anchored on.
#[derive(Clone, Copy)]
struct CameraRead {
    at: [f64; 3],
    ride: [f64; 3],
}

/// One ride as the client tick uses it: where the camera anchors, where the
/// traveller is, and the collision exclusions of the cells still ahead.
struct RideAt {
    anchor: [f64; 3],
    traveller: [f64; 3],
    exclusions: Vec<[f64; 6]>,
}

/// The speed of the last ride started, as f64 bits (0: no ride yet): the speed
/// readout's ride field. Written by the server tick when an entrance starts a ride.
static LAST_RIDE_SPEED: AtomicU64 = AtomicU64::new(0);

/// What the last finished ride left behind: where the ride ended and
/// the exit velocity set on the traveller, with whether the pin accepted it.
/// The speed readout names it (a harness aid: the exit momentum is not visible
/// in any ctl reply).
#[derive(Clone, Copy)]
struct ExitRead {
    at: [f64; 3],
    velocity: [f64; 3],
    applied: bool,
}

/// The last [`ExitRead`], or `None` when no ride has finished since launch.
static LAST_EXIT: Mutex<Option<ExitRead>> = Mutex::new(None);

/// Hits the damage hook saw since launch, and how many it zeroed (of which how
/// many on a rider): the immunity readout names them.
static DAMAGE_SEEN: AtomicU64 = AtomicU64::new(0);
static DAMAGE_ZEROED: AtomicU64 = AtomicU64::new(0);
static DAMAGE_RIDING: AtomicU64 = AtomicU64::new(0);
/// Block breaks the break hook refused (the player was travelling) and let
/// through: the immunity readout names them.
static BREAKS_REFUSED: AtomicU64 = AtomicU64::new(0);
static BREAKS_ALLOWED: AtomicU64 = AtomicU64::new(0);
/// The entrance `open` writes the port made, opening and closing: the open
/// readout names them (a block property alone cannot say who changed it).
static OPENS: AtomicU64 = AtomicU64::new(0);
static CLOSES: AtomicU64 = AtomicU64::new(0);

/// What the port keeps between server ticks: the rides in progress, when each traveller's
/// last ride ended (the re-entry guard), its own tick count, and the entity-list config.
#[derive(Default)]
struct State {
    /// Keyed by entity UUID, as the jar's `travelDataMap` is: a player and a villager ride
    /// the same path through the same table.
    rides: BTreeMap<u128, Rider>,
    finished: BTreeMap<u128, i64>,
    /// The one-shot damage immunity a finished ride leaves, keyed by entity id (the
    /// damage hook names only an id) until the tick its window ends: the jar's
    /// `hypertube_immunity` tag and `LAST_TRAVEL_TIME`.
    immunity: BTreeMap<u32, i64>,
    /// The entrances whose `open` the port set, with the traveller that opened
    /// each: the jar's block entity keeps this in its own state.
    opened: Vec<OpenedEntrance>,
    now: i64,
    /// The server config in force (`ServerConfig`: who may travel and the speed
    /// multiplier), read when the world's server config loads.
    config: ServerConfig,
}

#[derive(Default)]
struct Mod {
    /// One `Mod` lives for the session (`#[mod_api::horizon_mod]` boxes a `Default`), so the ride
    /// table lives here rather than in a `static`.
    state: Mutex<State>,
}

impl Mod {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }
}

#[mod_api::horizon_mod]
impl Hooks for Mod {
    /// Attach the two shapes to the two carried blocks. Both are content blocks declared in this
    /// package's `data/create_hypertube/horizon/block/`, so their keys exist when mods register.
    fn register(&self, r: &mut dyn Registrar, _context: &RegistrationContext) {
        let tube = r.block_key(TUBE);
        let entrance = r.block_key(ENTRANCE);
        r.block_part(tube, TubeShape { tube, entrance });
        r.block_part(entrance, EntranceShape);
        // The suction particle's key: a custom sprite provider, resolved from
        // this package's `assets/create_hypertube/particles/suction_particle.json`.
        SUCTION_KEY.get_or_init(|| r.particle_key(SUCTION));
        // The escape key (the jar's `ModKeybinds.ESCAPE`): registered so Controls
        // lists it under the mod and the player's binding is kept, then read by
        // its id in the client tick.
        r.register_key_mapping(
            KeyRegistration::new(ESCAPE_ID, ESCAPE_KEY)
                .label("key.hypertube.tube_escape")
                .category("key.categories.hypertube")
                .context(KeyConflictContext::InGame),
        );
    }

    /// The suction particle's own tick: upstream's `SuctionParticle` accelerates
    /// toward the entrance and fades in and out over its life, which the pure
    /// [`runtime::suction_step`] decides. A provider is how a mod's particle type
    /// gets code; without one it only carries the sprite set's declared values.
    fn register_particle_providers(
        &self,
        _context: &RegistrationContext,
        event: &mut mod_api::RegisterParticleProvidersEvent<'_>,
    ) {
        event
            .providers
            .register(SUCTION.to_owned(), Arc::new(Suction));
    }

    /// Register the port's server config: the game writes the default text to
    /// `config/create_hypertube-server.toml` when the file is missing (the jar's
    /// `create_hypertube-server.toml`), once per world.
    fn register_configs(&self, _host: HostSide, event: &mut RegisterConfigsEvent<'_>) {
        let default = format_server_config(&ServerConfig::default());
        let config = mod_api::Config::new(MOD_ID, ConfigKind::Server, &default);
        event.configs.push(config.file(CONFIG_FILE));
    }

    /// The game read a config: ours it is `create_hypertube`, parse it. Every mod hears every
    /// config, so the id is checked; a `Server` config loads before each world.
    fn config_loading(&self, _host: HostSide, event: &mut ConfigLoadingEvent<'_>) {
        if event.config.mod_id == MOD_ID {
            self.state().config = parse_server_config(&event.config.text);
        }
    }

    /// `/create_hypertube particles`: how many suction particles the client has emitted and
    /// how many creations of the type it has seen. A harness readout (the jar has no such
    /// command): the client's particle census is keyed by engine type and cannot name a
    /// mod's own particle, so these two counters name it.
    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        event
            .commands
            .push(Command::op(SUCTION_USAGE, COMMAND_LEVEL));
        event
            .commands
            .push(Command::op(SOUNDS_USAGE, COMMAND_LEVEL));
        event
            .commands
            .push(Command::op(CAMERA_USAGE, COMMAND_LEVEL));
        event.commands.push(Command::op(SPEED_USAGE, COMMAND_LEVEL));
        event
            .commands
            .push(Command::op(RENDERER_USAGE, COMMAND_LEVEL));
        event
            .commands
            .push(Command::op(COLLISION_USAGE, COMMAND_LEVEL));
        event
            .commands
            .push(Command::op(IMMUNITY_USAGE, COMMAND_LEVEL));
        event.commands.push(Command::op(OPEN_USAGE, COMMAND_LEVEL));
    }

    /// The suction readouts' answers; anything else is another mod's command.
    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        let literals: Vec<&str> = event.command.literals.iter().map(String::as_str).collect();
        if literals.as_slice() == ["create_hypertube", "sounds"] {
            let n = READOUTS.fetch_add(1, Ordering::Relaxed) + 1;
            let plays = SOUND_PLAYS.load(Ordering::Relaxed);
            let available = match SOUND_AVAILABLE.load(Ordering::Relaxed) {
                2 => "yes",
                1 => "no",
                _ => "unknown",
            };
            let state = sounds_state(
                phase_from_code(TRAVEL_SOUND_STATE.load(Ordering::Relaxed)),
                phase_from_code(SOUND_STATE.load(Ordering::Relaxed)),
            );
            let _ = host.commands().feedback(Text::literal(format!(
                "create_hypertube n={n} plays={plays} available={available} state={state}"
            )));
            return Flow::Cancel;
        }
        if literals.as_slice() == ["create_hypertube", "camera"] {
            let n = READOUTS.fetch_add(1, Ordering::Relaxed) + 1;
            let pose = *CAMERA_READ
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            let [px, py, pz, cx, cy, cz, _] = *CLIENT_AT
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            let line = camera_line(
                n,
                pose.map(|read| (read.at, read.ride)),
                [px, py, pz],
                [cx, cy, cz],
            );
            let _ = host.commands().feedback(Text::literal(line));
            return Flow::Cancel;
        }
        if literals.as_slice() == ["create_hypertube", "speed"] {
            let n = READOUTS.fetch_add(1, Ordering::Relaxed) + 1;
            let multiplier = self.state().config.speed_multiplier;
            let speed = ride_speed(multiplier);
            let bits = LAST_RIDE_SPEED.load(Ordering::Relaxed);
            let ride = if bits == 0 {
                "none".to_owned()
            } else {
                format!("{:.4}", f64::from_bits(bits))
            };
            let exit = *LAST_EXIT
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            let _ = host
                .commands()
                .feedback(Text::literal(speed_line(n, multiplier, speed, &ride, exit)));
            return Flow::Cancel;
        }
        if literals.as_slice() == ["create_hypertube", "renderer"] {
            let n = READOUTS.fetch_add(1, Ordering::Relaxed) + 1;
            let read = RENDERER_READ
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .clone();
            let _ = host
                .commands()
                .feedback(Text::literal(renderer_line(n, read.as_ref())));
            return Flow::Cancel;
        }
        if literals.as_slice() == ["create_hypertube", "collision"] {
            let n = READOUTS.fetch_add(1, Ordering::Relaxed) + 1;
            let read = collision_read(host);
            let _ = host
                .commands()
                .feedback(Text::literal(collision_line(n, &read)));
            return Flow::Cancel;
        }
        if literals.as_slice() == ["create_hypertube", "immunity"] {
            let n = READOUTS.fetch_add(1, Ordering::Relaxed) + 1;
            let armed = self.state().immunity.len();
            let line = immunity_line(
                n,
                DAMAGE_SEEN.load(Ordering::Relaxed),
                DAMAGE_ZEROED.load(Ordering::Relaxed),
                DAMAGE_RIDING.load(Ordering::Relaxed),
                armed,
                BREAKS_REFUSED.load(Ordering::Relaxed),
                BREAKS_ALLOWED.load(Ordering::Relaxed),
            );
            let _ = host.commands().feedback(Text::literal(line));
            return Flow::Cancel;
        }
        if literals.as_slice() == ["create_hypertube", "open"] {
            let n = READOUTS.fetch_add(1, Ordering::Relaxed) + 1;
            let open = self.state().opened.len();
            let line = open_line(
                n,
                open,
                OPENS.load(Ordering::Relaxed),
                CLOSES.load(Ordering::Relaxed),
            );
            let _ = host.commands().feedback(Text::literal(line));
            return Flow::Cancel;
        }
        if literals.as_slice() != ["create_hypertube", "particles"] {
            return Flow::Continue;
        }
        let n = READOUTS.fetch_add(1, Ordering::Relaxed) + 1;
        let emitted = SUCTION_EMITTED.load(Ordering::Relaxed);
        let seen = SUCTION_SEEN.load(Ordering::Relaxed);
        let all = PARTICLES_SEEN.load(Ordering::Relaxed);
        let [px, py, pz, cx, cy, cz, live] = *CLIENT_AT
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let _ = host.commands().feedback(Text::literal(format!(
            "create_hypertube n={n} emitted={emitted} seen={seen} all={all} at=[{px:.1},{py:.1},{pz:.1}] cam=[{cx:.1},{cy:.1},{cz:.1}] live={live:.0}"
        )));
        Flow::Cancel
    }

    /// Count this mod's own particle where the client is about to create it
    /// (after the distance and Particles-setting thinning): the client half's
    /// observable, since the particle census cannot see a server-sent one.
    /// Never cancels.
    fn client_particle_added(
        &self,
        _context: &dyn LoopContext,
        event: &mut ClientParticleAddedEvent<'_>,
    ) -> Flow {
        PARTICLES_SEEN.fetch_add(1, Ordering::Relaxed);
        if SUCTION_KEY.get() == Some(&event.options.ty) {
            SUCTION_SEEN.fetch_add(1, Ordering::Relaxed);
        }
        Flow::Continue
    }

    /// Once a client tick: the suction at an entrance whose mouth holds the local player.
    /// Upstream spawns it in the entrance's client tick; a content block has no block
    /// entity here, so the client tick owns it, and the particle is the client's own
    /// (`add_particle`), as upstream's is.
    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        // The detached camera's input for the next frame: the local player's ride,
        // when one is under way, from the view the server tick published. A remote
        // client has no ride data, which is recorded as a deviation in notes.md.
        let ride = host.local_player().and_then(|player| {
            let uuid = player.uuid();
            let views = RIDE_VIEWS
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            views
                .iter()
                .find(|view| view.traveller == uuid)
                .map(|view| RideAt {
                    anchor: view.anchor,
                    traveller: view.position,
                    exclusions: view.exclusions.clone(),
                })
        });
        *CAMERA_RIDE
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) =
            ride.as_ref().map(|ride| (ride.anchor, ride.traveller));
        // The travelling sound: the ride's own loop while the local player
        // rides, moved with the traveller (the jar's `wind_tunnel`).
        apply_travel_sound(&*host, ride.as_ref().map(|ride| ride.traveller));
        // The ride's collision exclusions on the client half: the client moves
        // its player itself, so it sets the same boxes the server does.
        apply_client_exclusions(host, ride.as_ref().map(|ride| ride.exclusions.as_slice()));
        // The escape key: the jar charges its hold while the player rides and
        // sends the escape packet at full charge; the request is queued here and
        // applied by the server tick, which owns the ride table.
        let step = escape_step(
            f32::from_bits(ESCAPE_CHARGE.load(Ordering::Relaxed)),
            host.is_down(MOD_ID, ESCAPE_ID),
            ride.is_some(),
        );
        ESCAPE_CHARGE.store(step.progress.to_bits(), Ordering::Relaxed);
        if step.fired
            && let Some(player) = host.local_player()
        {
            ESCAPE_REQUESTS
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .push(player.uuid());
        }
        // The curved tube renderer's world walk: the corners near the player,
        // for the frame hook to draw.
        publish_corners(host);
        let Some(key) = SUCTION_KEY.get().copied() else {
            return;
        };
        let Some(player) = host.local_player() else {
            return;
        };
        let Some(level) = player.level(host) else {
            return;
        };
        let Some(position) = player.entity().position(host) else {
            return;
        };
        let camera = host
            .camera()
            .map_or([f64::NAN; 3], |camera| camera.position);
        let live = host.particle_count();
        *CLIENT_AT
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) = [
            position[0],
            position[1],
            position[2],
            camera[0],
            camera[1],
            camera[2],
            f64::from(live),
        ];
        let (Some(tube), Some(entrance)) = (host.block_key(TUBE), host.block_key(ENTRANCE)) else {
            return;
        };
        let mouth = {
            let mut cells = Cells {
                host: &*host,
                level,
                tube,
                entrance,
            };
            entrance_at(feet_cell(position), &mut cells)
        };
        // The suction sound, before the particle's early return: an emptied
        // mouth must stop the loop as well as emit nothing.
        apply_suction_sound(&*host, mouth);
        let Some((mouth, facing)) = mouth else {
            return;
        };
        // A golden-ratio walk over the emission count: stable, spread over the mouth's
        // face, and not the level's random (a client cannot write it back).
        let turn = SUCTION_SEQUENCE.fetch_add(1, Ordering::Relaxed) as f64;
        let draws = [
            (turn * 0.618_033_988_749_895).fract(),
            (turn * 0.381_966_011_250_105).fract(),
            0.5,
        ];
        let (start, motion) = suction_particle(centre(mouth), facing, draws[0], draws[1], draws[2]);
        if host.add_particle(&ParticleOptions::simple(key), start, motion) {
            SUCTION_EMITTED.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// While the local player rides, draw the camera from the ride's own path:
    /// the anchor point [`CAMERA_BEHIND`] points back, looking at the traveller
    /// (the jar's detached camera, `CameraMixin` + `DetachedCameraController`,
    /// anchored on the run instead of orbiting the player's eye). The ride
    /// snapshot comes from the client tick, so this per-frame hook reads no game
    /// state itself.
    fn camera_pose(&self, _host: &dyn ClientHost, event: &mut CameraPoseEvent<'_>) {
        let ride = *CAMERA_RIDE
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let read = ride.and_then(|(point, traveller)| {
            let pose = detached_camera(point, traveller)?;
            event.position[0] = pose.position[0];
            event.position[1] = pose.position[1];
            event.position[2] = pose.position[2];
            event.yaw = pose.yaw;
            event.pitch = pose.pitch;
            Some(CameraRead {
                at: pose.position,
                ride: traveller,
            })
        });
        *CAMERA_READ
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) = read;
    }

    /// Draw the jar's curved tube along every corner the client tick found:
    /// `BezierTextureRenderer` draws four segments around each `BezierConnection`
    /// its block entity holds, and a content block has none, so the corners are
    /// the walk's and this hook draws them as unlit ARGB quads (the pin's
    /// geometry route). The last draw is what [`RENDERER_USAGE`] reports.
    fn submit_custom_geometry(
        &self,
        _host: &dyn ClientHost,
        event: &mut SubmitCustomGeometryEvent<'_>,
    ) {
        let curves = CORNER_VIEWS
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone();
        let mut quads = Vec::new();
        for curve in &curves {
            for corners in tube_quads(curve, TUBE_RADIUS) {
                quads.push(WorldQuad::new(
                    corners,
                    CURVE_COLOR,
                    WorldDepth::ThroughWalls,
                ));
            }
        }
        let mut read = RendererRead {
            corners: curves.len(),
            vertices: 0,
            points: curves.first().cloned().unwrap_or_default(),
        };
        if !quads.is_empty() && event.draw.quads(&quads).is_ok() {
            read.vertices = quads.len() * 4;
        }
        *RENDERER_READ
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) = Some(read);
    }

    /// At the end of a running server tick: move every ride one tick along, then let the
    /// entrances pull in whoever stands in their mouth. The retired bundle did the same from
    /// this hook and only knew players; the jar's rule is every living kind the default
    /// blacklist allows, so the travellers are the server's players plus, on a sweep, the
    /// level's other living entities (a run belongs to no single block here, so no Part can
    /// be ticked instead).
    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        match event.phase {
            ServerTickPhase::ServerTickEnd {
                world_running: true,
            } => {}
            _ => return,
        }
        let Some(tube) = host.block_key(TUBE) else {
            return;
        };
        let Some(entrance) = host.block_key(ENTRANCE) else {
            return;
        };
        let mut state = self.state();
        state.now += 1;
        let now = state.now;
        release_escaped(host, &mut state, now);
        advance_rides(host, &mut state, now);
        // The guard only has to outlive its own ticks; a busy tube would otherwise keep one
        // entry per traveller that ever rode. The immunity is one-shot and expires with the
        // same window (the jar's DEFAULT_TRAVEL_TIME writes both).
        state.finished.retain(|_, at| now - *at < REENTRY_TICKS);
        state.immunity.retain(|_, at| now <= *at);
        pull_travellers(host, &mut state, tube, entrance);
        publish_ride_views(&state);
    }

    /// The jar's `ModServerEvents.onEntityHurt`: a riding traveller is never hurt, and
    /// the first hit after a ride is refused while the travel window lasts (the
    /// `hypertube_immunity` tag and `LAST_TRAVEL_TIME`, armed by `finishTravel`).
    /// `runtime::damage_verdict` is the rule; this only feeds it and writes the hit.
    fn living_incoming_damage(
        &self,
        _level: &mut dyn LevelRandomHost,
        event: &mut LivingIncomingDamageEvent<'_>,
    ) -> Flow {
        let mut state = self.state();
        let id = u32::try_from(event.entity).unwrap_or(u32::MAX);
        let riding = state.rides.values().any(|rider| rider.entity.id() == id);
        let immunity = state.immunity.get(&id).copied();
        let verdict = damage_verdict(riding, immunity, state.now);
        if verdict.consume {
            state.immunity.remove(&id);
        }
        DAMAGE_SEEN.fetch_add(1, Ordering::Relaxed);
        if verdict.zero {
            event.container.set_new_damage(0.0);
            DAMAGE_ZEROED.fetch_add(1, Ordering::Relaxed);
            if riding {
                DAMAGE_RIDING.fetch_add(1, Ordering::Relaxed);
            }
        }
        Flow::Continue
    }

    /// The jar's `ModServerEvents.playerBreakBlock`: a travelling player breaks no
    /// block. The ride table is the travel tag's lifetime here, and the acting player
    /// is the one the break names.
    fn break_block(&self, host: &mut dyn ServerHost, _event: &mut BreakBlockEvent<'_>) -> Flow {
        let Some(player) = host.players().acting_player() else {
            return Flow::Continue;
        };
        if break_refused(self.state().rides.contains_key(&player.uuid())) {
            BREAKS_REFUSED.fetch_add(1, Ordering::Relaxed);
            return Flow::Cancel;
        }
        BREAKS_ALLOWED.fetch_add(1, Ordering::Relaxed);
        Flow::Continue
    }
}

/// Hand the rides in progress to the client: the traveller's UUID, its anchor
/// point on the run, its position and the collision exclusions of its
/// remaining cells. The client tick reads it (see [`RIDE_VIEWS`]); the server
/// tick is the only writer.
fn publish_ride_views(state: &State) {
    let mut views = Vec::with_capacity(state.rides.len());
    for (uuid, rider) in &state.rides {
        views.push(RideView {
            traveller: *uuid,
            anchor: rider.ride.point_behind(CAMERA_BEHIND),
            position: rider.ride.position(),
            exclusions: exclusion_boxes(rider.ride.remaining()),
        });
    }
    *RIDE_VIEWS
        .lock()
        .unwrap_or_else(|poison| poison.into_inner()) = views;
}

/// Find the corner tubes around the local player and publish their curves for
/// the frame hook. The jar has a block entity per tube that renders its own
/// connections; a content block has none here, so the client tick walks a
/// bounded box instead, once per [`CORNER_CACHE_TICKS`] ticks or when the
/// player's cell changes.
fn publish_corners(host: &mut dyn ClientHost) {
    let tick = CLIENT_TICKS.fetch_add(1, Ordering::Relaxed) + 1;
    let Some(player) = host.local_player() else {
        return;
    };
    let Some(position) = player.entity().position(host) else {
        return;
    };
    let key = (feet_cell(position), tick / CORNER_CACHE_TICKS);
    {
        let cache = CORNER_CACHE
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if *cache == Some(key) {
            return;
        }
    }
    let curves = scan_corners(host, key.0);
    *CORNER_CACHE
        .lock()
        .unwrap_or_else(|poison| poison.into_inner()) = Some(key);
    *CORNER_VIEWS
        .lock()
        .unwrap_or_else(|poison| poison.into_inner()) = curves;
}

/// Every corner tube's curve in the box around `at`: the per-tube walk the
/// jar's block entities do, bounded to what a player sees up close.
fn scan_corners(host: &dyn ClientHost, at: [i32; 3]) -> Vec<CornerCurve> {
    let Some(player) = host.local_player() else {
        return Vec::new();
    };
    let Some(level) = player.level(host) else {
        return Vec::new();
    };
    let (Some(tube), Some(entrance)) = (host.block_key(TUBE), host.block_key(ENTRANCE)) else {
        return Vec::new();
    };
    let mut cells = Cells {
        host,
        level,
        tube,
        entrance,
    };
    let mut curves = Vec::new();
    for dx in -CORNER_SCAN..=CORNER_SCAN {
        for dy in -CORNER_SCAN_Y..=CORNER_SCAN_Y {
            for dz in -CORNER_SCAN..=CORNER_SCAN {
                let cell = add(at, [dx, dy, dz]);
                let is_tube = matches!(cells.cell(cell), Cell::Tube(_));
                if is_tube && let Some(corner) = corner_at(&mut cells, cell) {
                    curves.push(corner.path());
                }
            }
        }
    }
    curves
}

/// Which carried block a collision readout named.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReadBlock {
    Tube,
    Entrance,
}

impl ReadBlock {
    /// The name the readout prints.
    fn name(self) -> &'static str {
        match self {
            ReadBlock::Tube => "tube",
            ReadBlock::Entrance => "entrance",
        }
    }
}

/// What the collision readout found: the tube beside the acting player (if
/// any, else the entrance), its axis or facing, the engine's collision boxes,
/// the jar's expected boxes for it, whether its mouth overlap collides, and
/// the exclusion counters.
struct CollisionRead {
    cell: Option<[i32; 3]>,
    block: Option<ReadBlock>,
    axis: Option<Axis>,
    facing: Option<Dir>,
    boxes: Vec<[f64; 6]>,
    expected: Vec<[f64; 6]>,
    has: bool,
    server_sets: u64,
    client_sets: u64,
    most: u64,
    error: u8,
}

/// Read the collision facts around the acting player: the first tube in the
/// player's own cell or its six neighbours, else the first entrance there, its
/// axis or facing and shapes, and the exclusion counters since launch. The
/// boxes come from the engine's own resolved shapes, so the readout compares
/// the carried declaration with the jar's numbers instead of trusting either.
fn collision_read(host: &mut dyn ServerHost) -> CollisionRead {
    let mut read = CollisionRead {
        cell: None,
        block: None,
        axis: None,
        facing: None,
        boxes: Vec::new(),
        expected: Vec::new(),
        has: false,
        server_sets: EXCLUSION_SERVER_SETS.load(Ordering::Relaxed),
        client_sets: EXCLUSION_CLIENT_SETS.load(Ordering::Relaxed),
        most: EXCLUSION_MOST.load(Ordering::Relaxed),
        error: EXCLUSION_ERROR.load(Ordering::Relaxed),
    };
    let (Some(tube), Some(entrance)) = (host.block_key(TUBE), host.block_key(ENTRANCE)) else {
        return read;
    };
    let Some(player) = host.players().acting_player() else {
        return read;
    };
    let Some(level) = player.level(host) else {
        return read;
    };
    let Some(position) = player.entity().position(host) else {
        return read;
    };
    let feet = feet_cell(position);
    let mut around = vec![feet];
    around.extend(FACES.map(|dir| add(feet, dir.step())));
    let mut found = None;
    for pos in &around {
        if level.block(&*host, *pos) == Some(tube) {
            found = Some((*pos, ReadBlock::Tube));
            break;
        }
    }
    if found.is_none() {
        for pos in &around {
            if level.block(&*host, *pos) == Some(entrance) {
                found = Some((*pos, ReadBlock::Entrance));
                break;
            }
        }
    }
    let Some((pos, block)) = found else {
        return read;
    };
    let Some(state) = level.block_state(&*host, pos) else {
        return read;
    };
    read.cell = Some(pos);
    read.block = Some(block);
    read.boxes = level
        .block_shape(&*host, state, pos, BlockShapeKind::Collision)
        .unwrap_or_default();
    let [x, y, z] = pos.map(f64::from);
    match block {
        ReadBlock::Tube => {
            read.axis = axis_at(&*host, level, pos);
            read.expected = tube_collision(read.axis);
            read.has = level
                .has_collisions(&*host, [x, y, z, x + 1.0, y + 1.0, z + 1.0])
                .unwrap_or(false);
        }
        ReadBlock::Entrance => {
            read.facing = level
                .block_property(&*host, pos, FACING)
                .and_then(|name| Dir::from_name(&name));
            let facing = read.facing.unwrap_or(Dir::North);
            read.expected = entrance_collision(facing);
            // The box outside the cell: the mouth-side 7 px the jar adds where
            // the traveller stands. Asking this box proves the extension.
            let mouth = entrance_mouth(facing);
            read.has = level
                .has_collisions(
                    &*host,
                    [
                        x + mouth[0],
                        y + mouth[1],
                        z + mouth[2],
                        x + mouth[3],
                        y + mouth[4],
                        z + mouth[5],
                    ],
                )
                .unwrap_or(false);
        }
    }
    read
}

/// The collision readout's line: the block found, the engine's boxes against
/// the jar's, whether its mouth overlap collides, and the exclusion counters.
fn collision_line(n: u64, read: &CollisionRead) -> String {
    let mut line = format!("create_hypertube n={n}");
    match (read.cell, read.block) {
        (Some([x, y, z]), Some(block)) => {
            line.push_str(&format!(" cell=[{x},{y},{z}] block={}", block.name()));
            match block {
                ReadBlock::Tube => {
                    let axis = read.axis.map_or("none", axis_name);
                    line.push_str(&format!(" axis={axis}"));
                }
                ReadBlock::Entrance => {
                    let facing = read.facing.map_or("none", Dir::name);
                    line.push_str(&format!(" facing={facing}"));
                }
            }
            line.push_str(&format!(
                " boxes={} expected={} has={}",
                boxes_text(&read.boxes),
                boxes_text(&read.expected),
                read.has
            ));
        }
        _ => line.push_str(" cell=none"),
    }
    line.push_str(&format!(
        " sets={}/{} most={} err={}",
        read.server_sets,
        read.client_sets,
        read.most,
        exclusion_name(read.error)
    ));
    line
}

/// The tube state's axis name, as its block-state property spells it.
fn axis_name(axis: Axis) -> &'static str {
    match axis {
        Axis::NorthSouth => "north_south",
        Axis::EastWest => "east_west",
        Axis::UpDown => "up_down",
    }
}

/// A list of boxes as the readout prints it:
/// `[[min_x,min_y,min_z,max_x,max_y,max_z],…]`.
fn boxes_text(boxes: &[[f64; 6]]) -> String {
    let parts: Vec<String> = boxes
        .iter()
        .map(|b| {
            format!(
                "[{:.4},{:.4},{:.4},{:.4},{:.4},{:.4}]",
                b[0], b[1], b[2], b[3], b[4], b[5]
            )
        })
        .collect();
    format!("[{}]", parts.join(","))
}

/// The readout's line for what the last frame drew: the answer's counter, the
/// corners the last frame drew, the vertices it submitted and the first
/// corner's samples.
fn renderer_line(n: u64, read: Option<&RendererRead>) -> String {
    let corners = read.map_or(0, |read| read.corners);
    let vertices = read.map_or(0, |read| read.vertices);
    let points: &[[f64; 3]] = read.map_or(&[], |read| &read.points);
    let mut line = format!("create_hypertube n={n} corners={corners} vertices={vertices}");
    if !points.is_empty() {
        line.push_str(" at=");
        for point in points {
            line.push_str(&format!(
                "[{:.3},{:.3},{:.3}] ",
                point[0], point[1], point[2]
            ));
        }
        let trimmed = line.trim_end().len();
        line.truncate(trimmed);
    }
    line
}

/// The speed readout's line: the config in force, the speed it gives, the last started
/// ride's speed, and the last finished ride's exit - where it ended and the momentum set
/// on the traveller (a harness aid: neither is visible in any ctl reply).
fn speed_line(n: u64, multiplier: f64, speed: f64, ride: &str, exit: Option<ExitRead>) -> String {
    let exit = match exit {
        Some(exit) => {
            let velocity = triple(exit.velocity);
            let at = triple(exit.at);
            format!("exit=[{velocity}] ok={} at=[{at}]", exit.applied)
        }
        None => "exit=none at=none".to_owned(),
    };
    format!("create_hypertube n={n} multiplier={multiplier:.4} speed={speed:.4} ride={ride} {exit}")
}

/// A position or velocity as the readouts print it: `x,y,z`, four decimals.
fn triple([x, y, z]: [f64; 3]) -> String {
    format!("{x:.4},{y:.4},{z:.4}")
}

/// The immunity readout's line: every hit the damage hook saw, how many it zeroed
/// (and how many of those on a rider), the one-shot immunities armed, and the
/// breaks the break hook refused/let through.
fn immunity_line(
    n: u64,
    seen: u64,
    zeroed: u64,
    riding: u64,
    armed: usize,
    refused: u64,
    allowed: u64,
) -> String {
    format!(
        "create_hypertube n={n} seen={seen} zeroed={zeroed} riding={riding} armed={armed} breaks={refused}/{allowed}"
    )
}

/// End the rides their client asked to leave: the jar's `EscapeTubePacket` handler
/// (`TravelManager.finishTravel`), which removes the travel and starts the re-entry
/// guard. Applied on the server tick, the ride table's only writer.
fn release_escaped(host: &mut dyn ServerHost, state: &mut State, now: i64) {
    for uuid in take_escape_requests() {
        let Some(rider) = end_ride(state, uuid, now) else {
            continue;
        };
        if rider.player {
            // The escaped ride's exclusions go with it, as the jar's travel tag does.
            set_exclusions(host, rider.entity, &[]);
        }
        // The escape is the jar's forced `finishTravel`: it leaves the
        // traveller with the same exit momentum the run's own end does.
        let momentum = escaped_momentum(host, &rider);
        leave_with_momentum(host, uuid, &rider, momentum);
    }
}

/// Take the escape requests the client queued since the last tick.
fn take_escape_requests() -> Vec<u128> {
    let mut queue = ESCAPE_REQUESTS
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    std::mem::take(&mut *queue)
}

/// End one ride: remove it and start its re-entry guard. None when nobody rides
/// under `uuid`.
fn end_ride(state: &mut State, uuid: u128, now: i64) -> Option<Rider> {
    let rider = state.rides.remove(&uuid)?;
    state.finished.insert(uuid, now);
    arm_immunity(state, &rider, now);
    Some(rider)
}

/// Arm the one-shot damage immunity a finished ride leaves: the jar's
/// `finishTravel` sets `hypertube_immunity` and `LAST_TRAVEL_TIME = now + 2000 ms`.
fn arm_immunity(state: &mut State, rider: &Rider, now: i64) {
    let id = rider.entity.id();
    state.immunity.insert(id, now + IMMUNITY_TICKS);
}

/// Move every ride one tick along its path. A ride ends when the path is spent or the game
/// refuses the teleport (a stale handle: the traveller left, died, or changed level).
fn advance_rides(host: &mut dyn ServerHost, state: &mut State, now: i64) {
    // Whether each ended ride reached the path's end (the jar's finishTravel, which
    // arms the immunity): a refused teleport is no finish.
    let mut ended: Vec<(u128, bool)> = Vec::new();
    for (uuid, rider) in state.rides.iter_mut() {
        rider.ride.advance();
        let going = !rider.ride.finished();
        let at = rider.ride.position();
        let moved = rider.entity.teleport_to(host, at, None);
        if rider.player {
            // The jar empties a tube's collision for a traveller; the pin's route is the
            // player's own collision exclusions, covering the cells still ahead (and
            // cleared when the ride ends).
            let boxes = if moved && going {
                exclusion_boxes(rider.ride.remaining())
            } else {
                Vec::new()
            };
            set_exclusions(host, rider.entity, &boxes);
        }
        if !moved || !going {
            let finished = moved && !going;
            if finished {
                leave_with_momentum(host, *uuid, rider, rider.ride.exit_momentum());
            }
            ended.push((*uuid, finished));
        }
    }
    for (uuid, finished) in ended {
        if finished && let Some(rider) = state.rides.remove(&uuid) {
            arm_immunity(state, &rider, now);
        }
        state.finished.insert(uuid, now);
    }
}

/// Leave a traveller with the jar's exit momentum when its ride ends: `TravelManager.finishTravel`
/// sets the delta movement to `lastDir * max(speed, 1)`, so a rider is shot out of the far mouth
/// instead of stopping dead at the teleport's zero motion. `velocity` is the exit's own: the last
/// travel direction at the run's end ([`Ride::exit_momentum`]) or the look on an escape
/// ([`escaped_momentum`], the jar's forced branch). A player's motion belongs to its client, so the
/// pin's player route is the motion packet; every other living entity is set directly. What it did
/// is kept for the speed readout.
fn leave_with_momentum(host: &mut dyn ServerHost, uuid: u128, rider: &Rider, velocity: [f64; 3]) {
    if velocity == [0.0; 3] {
        return;
    }
    let applied = if rider.player {
        match host.player(uuid) {
            Some(player) => player.set_velocity(host, velocity),
            None => false,
        }
    } else {
        rider.entity.set_velocity(host, velocity)
    };
    let read = ExitRead {
        at: rider.ride.position(),
        velocity,
        applied,
    };
    *LAST_EXIT
        .lock()
        .unwrap_or_else(|poison| poison.into_inner()) = Some(read);
}

/// The momentum an escape leaves, blocks a tick: the jar's forced `finishTravel` takes `lastDir`
/// from the player's look (yaw and pitch) and scales it by `max(speed, 1)` like any exit. A
/// rotation the pin cannot read leaves none.
fn escaped_momentum(host: &dyn ServerHost, rider: &Rider) -> [f64; 3] {
    let Some([yaw, pitch]) = rider.entity.rotation(host) else {
        return [0.0; 3];
    };
    exit_velocity(look_vector(yaw, pitch), rider.ride.speed())
}

/// Set one player's collision exclusions on the server half and count the result.
fn set_exclusions(host: &mut dyn ServerHost, entity: EntityRef, boxes: &[[f64; 6]]) {
    let result = entity.set_collision_exclusions(host, boxes);
    record_exclusions(result, boxes, Side::Server);
}

/// Which half of a session set an exclusion (the engine sends neither set to the other).
#[derive(Clone, Copy)]
enum Side {
    Server,
    Client,
}

/// Count an accepted exclusion set (and its box count), or keep the refusal for the readout.
fn record_exclusions(result: Result<(), CollisionExclusionsError>, boxes: &[[f64; 6]], side: Side) {
    match result {
        Ok(()) => {
            if boxes.is_empty() {
                return;
            }
            match side {
                Side::Server => {
                    EXCLUSION_SERVER_SETS.fetch_add(1, Ordering::Relaxed);
                }
                Side::Client => {
                    EXCLUSION_CLIENT_SETS.fetch_add(1, Ordering::Relaxed);
                }
            }
            EXCLUSION_MOST.fetch_max(boxes.len() as u64, Ordering::Relaxed);
        }
        Err(error) => EXCLUSION_ERROR.store(exclusion_code(error), Ordering::Relaxed),
    }
}

/// The readout's code for an exclusion refusal.
fn exclusion_code(error: CollisionExclusionsError) -> u8 {
    match error {
        CollisionExclusionsError::Stale => 1,
        CollisionExclusionsError::NotAPlayer => 2,
        CollisionExclusionsError::TooMany => 3,
        CollisionExclusionsError::NotFinite => 4,
        CollisionExclusionsError::Inverted => 5,
        _ => 6,
    }
}

/// The readout's name for an exclusion code (0 is no refusal).
fn exclusion_name(code: u8) -> &'static str {
    match code {
        1 => "stale",
        2 => "not-a-player",
        3 => "too-many",
        4 => "not-finite",
        5 => "inverted",
        6 => "other",
        _ => "none",
    }
}

/// Start a ride for every traveller standing in an entrance's mouth: the server's players
/// every tick, and — on a [`sweep_due`] tick — every other living entity in a player's
/// level. A content block cannot carry a block entity at this pin, so the entrance cannot
/// tick itself as the jar's does; the sweep is that tick, at a fixed cadence.
fn pull_travellers(
    host: &mut dyn ServerHost,
    state: &mut State,
    tube: BlockKey,
    entrance: BlockKey,
) {
    let players = host.players().server_players();
    let player_entities: Vec<EntityRef> = players.iter().map(|player| player.entity()).collect();
    let mut candidates: Vec<(EntityRef, LevelRef, bool)> = Vec::with_capacity(players.len());
    for player in &players {
        if let Some(level) = player.level(host) {
            candidates.push((player.entity(), level, true));
        }
    }
    if sweep_due(state.now) {
        let mut levels: Vec<LevelRef> = Vec::new();
        for (_, level, _) in &candidates {
            if !levels.contains(level) {
                levels.push(*level);
            }
        }
        for level in levels {
            let Some(entities) = level.all_entities(host) else {
                continue;
            };
            for entity in entities {
                // The players are already candidates, and only a living entity rides.
                if player_entities.contains(&entity) || host.living(entity).is_none() {
                    continue;
                }
                candidates.push((entity, level, false));
            }
        }
    }
    // The entrances a traveller in the mouth asks to open this tick: (mouth, level,
    // opener, opener's uuid). Applied after the loop, when the read scope is gone.
    let mut opens: Vec<([i32; 3], LevelRef, EntityRef, u128)> = Vec::new();
    for (entity, level, player) in candidates {
        let Some(uuid) = entity.uuid(host) else {
            continue;
        };
        if state.rides.contains_key(&uuid) {
            continue;
        }
        let kind = entity.kind(host).map_or(String::new(), |key| key.id(host));
        let spectator = entity.spectator(host).unwrap_or(false);
        let in_tag = entity_in_tag(host, &kind, TRAVELLER_TAG);
        if !may_travel_with(&state.config.entity_list, &kind, in_tag, spectator) {
            continue;
        }
        let sneaking = entity.is_shift_key_down(host).unwrap_or(false);
        let Some(position) = entity.position(host) else {
            continue;
        };
        let feet = feet_cell(position);
        let run = {
            let mut cells = Cells {
                host: &*host,
                level,
                tube,
                entrance,
            };
            let Some((mouth, facing)) = entrance_at(feet, &mut cells) else {
                continue;
            };
            // The entrance's lock, as the jar's `canOpen` reads it.
            let locked = level.block_property(cells.host, mouth, LOCKED).as_deref() == Some("true");
            // The jar's OPEN state (its block entity's tick): a traveller in the
            // mouth opens it for an unlocked entrance, a sneak or while travelling,
            // whatever the pull below decides.
            if can_open(true, locked, sneaking, state.rides.contains_key(&uuid)) {
                opens.push((mouth, level, entity, uuid));
            }
            if !may_pull(
                state.now,
                state.finished.get(&uuid).copied(),
                sneaking,
                locked,
            ) {
                continue;
            }
            plan(mouth, facing, &mut cells)
        };
        let Some(run) = run else {
            continue;
        };
        let speed = ride_speed(state.config.speed_multiplier);
        LAST_RIDE_SPEED.store(speed.to_bits(), Ordering::Relaxed);
        state.rides.insert(
            uuid,
            Rider {
                entity,
                ride: Ride::start(position, &run, speed),
                player,
            },
        );
    }
    sync_open(host, state, opens);
}

/// Keep each entrance's `open` state true while an eligible traveller is near it,
/// the jar's `HyperEntranceBlockEntity.tick`: the requests from the mouth are
/// applied first, then every remembered entrance is read again and closed when its
/// traveller left, died, changed level or finished its ride.
fn sync_open(
    host: &mut dyn ServerHost,
    state: &mut State,
    opens: Vec<([i32; 3], LevelRef, EntityRef, u128)>,
) {
    for (pos, level, opener, uuid) in opens {
        if state
            .opened
            .iter()
            .any(|open| open.level == level && open.pos == pos)
        {
            continue;
        }
        if apply_open(host, level, pos, true) {
            state.opened.push(OpenedEntrance {
                level,
                pos,
                opener,
                uuid,
            });
        }
    }
    let rides = &state.rides;
    let mut kept = Vec::with_capacity(state.opened.len());
    for open in std::mem::take(&mut state.opened) {
        if still_open(&*host, rides, &open) {
            kept.push(open);
        } else if !apply_open(host, open.level, open.pos, false) {
            // The level refused the close (its chunk may be streaming): try again
            // next tick rather than leaving the mouth open for good.
            kept.push(open);
        }
    }
    state.opened = kept;
}

/// Whether one remembered entrance still has an eligible traveller near it, read
/// again as the jar's tick reads it: a blocked entrance keeps its state
/// (`if (isBlocked) return;`), and otherwise the opener's own position, level,
/// sneak and ride decide with the entrance's lock.
fn still_open(host: &dyn ServerHost, rides: &BTreeMap<u128, Rider>, open: &OpenedEntrance) -> bool {
    let level = open.level;
    let Some(in_front) = level.block_property(host, open.pos, IN_FRONT) else {
        return false; // the entrance is gone
    };
    if in_front == "true" {
        return true;
    }
    let Some(position) = open.opener.position(host) else {
        return false; // the traveller left or died
    };
    if open.opener.level(host) != Some(level) {
        return false; // another level: the entrance is not near it any more
    }
    let locked = level.block_property(host, open.pos, LOCKED).as_deref() == Some("true");
    let sneaking = open.opener.is_shift_key_down(host).unwrap_or(false);
    let travelling = rides.contains_key(&open.uuid);
    can_open(
        near_entrance(position, open.pos),
        locked,
        sneaking,
        travelling,
    )
}

/// Bring one entrance's `open` state to what [`open_action`] wants. True when it is
/// settled: no write was needed, the write landed, or the entrance is gone.
fn apply_open(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], can: bool) -> bool {
    let Some(is_open) = level.block_property(&*host, pos, OPEN) else {
        return true;
    };
    match open_action(can, is_open == "true") {
        None => true,
        Some(open) => write_open(host, level, pos, open),
    }
}

/// Write an entrance's `open` property through the level's own set route, the jar's
/// `level.setBlock(pos, state.setValue(OPEN, …), 3)`, keeping every other property.
/// True when the block now reads the wanted value.
fn write_open(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], open: bool) -> bool {
    let wanted = {
        let Some(state) = level.block_state(&*host, pos) else {
            return false;
        };
        let metadata = host.block_states();
        state.with(&metadata, OPEN, bool_name(open))
    };
    let Ok(wanted) = wanted else {
        return false;
    };
    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
    if matches!(level.set_block(host, pos, wanted, flags), Ok(true)) {
        if open {
            OPENS.fetch_add(1, Ordering::Relaxed);
        } else {
            CLOSES.fetch_add(1, Ordering::Relaxed);
        }
        true
    } else {
        false
    }
}

/// The open-state readout's line: the entrances open right now and how many writes
/// opened or closed one.
fn open_line(n: u64, open: usize, opened: u64, closed: u64) -> String {
    format!("create_hypertube n={n} open={open} opened={opened} closed={closed}")
}

/// Whether an entity type is in `tag`, over the world's merged tags.
///
/// `ItemsHost::entity_type_in_tag` reads only the startup table (`MobData`), which a
/// mod package's own data pack never reaches (measured: the carried
/// `traveller_entities` tag was invisible to it); `KeysHost::registry_entry_in_tag` is
/// the `Holder.is(TagKey)` read over the current world's tags, pack data included.
fn entity_in_tag(host: &dyn ServerHost, kind: &str, tag: &str) -> bool {
    host.registry_entry("minecraft:entity_type", kind)
        .and_then(|entry| host.registry_entry_in_tag(&entry, tag))
        .unwrap_or(false)
}

/// The truth about one level's blocks, as a run walk reads them.
struct Cells<'a> {
    host: &'a dyn Host,
    level: LevelRef,
    tube: BlockKey,
    entrance: BlockKey,
}

impl World for Cells<'_> {
    fn cell(&mut self, pos: [i32; 3]) -> Cell {
        let Some(block) = self.level.block(self.host, pos) else {
            // An unloaded cell ends the run, as air does.
            return Cell::Other;
        };
        let is_entrance = block == self.entrance;
        let facing = if is_entrance {
            self.level.block_property(self.host, pos, FACING)
        } else {
            None
        };
        let tube = if block == self.tube {
            self.tube_axis(pos)
        } else {
            None
        };
        cell_of(tube, is_entrance, facing.as_deref())
    }
}

impl Cells<'_> {
    /// The tube's axis, read from its state's three booleans in the jar's precedence. A tube with
    /// no connection has none: a run cannot continue through it (a tube beside a run always has
    /// one, so this only refuses a lone tube).
    fn tube_axis(&self, pos: [i32; 3]) -> Option<Axis> {
        axis_at(self.host, self.level, pos)
    }
}

/// The tube's axis at `pos`, read from its state's three booleans in the jar's precedence
/// (`HypertubeBlock.getState`: north/south first, then east/west, then up/down).
fn axis_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<Axis> {
    let flag = |key: &str| level.block_property(host, pos, key).as_deref() == Some("true");
    let north_south = flag("north_south");
    let east_west = !north_south && flag("east_west");
    let up_down = !north_south && !east_west && flag("up_down");
    Axis::from_state(north_south, east_west, up_down)
}

/// The entrance whose mouth holds `feet`, with the face its tube runs along.
fn entrance_at(feet: [i32; 3], cells: &mut impl World) -> Option<([i32; 3], Dir)> {
    for dir in FACES {
        let neighbour = add(feet, dir.step());
        if let Cell::Entrance(facing) = cells.cell(neighbour)
            && starts_ride(feet, neighbour, facing)
        {
            return Some((neighbour, facing));
        }
    }
    None
}

/// The tube's own shape: a placed tube takes its axis from the blocks beside it, and a neighbour
/// that changes leaves it on one axis fewer or more (the jar's `getState` over vanilla's
/// `getStateForPlacement` and `updateShape`).
struct TubeShape {
    tube: BlockKey,
    entrance: BlockKey,
}

impl TubeShape {
    /// Whether a state is one the run continues through: a tube or an entrance.
    fn is_run(&self, state: BlockState) -> bool {
        state.block() == self.tube || state.block() == self.entrance
    }

    /// The tube's own state for the six faces around `pos`, with `changed` (whose new state is
    /// `neighbour`) substituted for one of them.
    fn shape(
        &self,
        level: &dyn LevelHost,
        pos: [i32; 3],
        state: BlockState,
        changed: Option<(Dir, BlockState)>,
    ) -> Option<BlockState> {
        let mut sides = [false; 6];
        for (index, dir) in FACES.into_iter().enumerate() {
            sides[index] = match changed {
                Some((at, neighbour)) if at == dir => self.is_run(neighbour),
                _ => level
                    .block_state(add(pos, dir.step()))
                    .is_some_and(|there| self.is_run(there)),
            };
        }
        let shape = tube_state(sides);
        let mut shaped = state;
        for (key, value) in [
            ("north_south", shape.north_south),
            ("east_west", shape.east_west),
            ("up_down", shape.up_down),
            ("connected", shape.connected),
        ] {
            shaped =
                level.state_with_property(shaped, key, if value { "true" } else { "false" })?;
        }
        Some(shaped)
    }
}

#[mod_api::horizon_part]
impl BlockPart for TubeShape {
    /// `HypertubeBlock.getStateForPlacement`: the tube joins whatever tube or entrance stands
    /// beside the cell it goes into.
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let pos = xyz(event.context.pos);
        Some(Some(self.shape(level, pos, event.state, None)?))
    }

    /// `HypertubeBlock.neighborChanged` as vanilla expresses it: the state the tube takes now that
    /// its neighbour on `event.direction` is `event.neighbour`. Answering only when it differs
    /// keeps a neighbour update from writing the same state back.
    fn update_shape(
        &self,
        level: &mut dyn LevelTicksHost,
        event: &mut UpdateShapeEvent,
    ) -> Option<BlockState> {
        let pos = xyz(event.pos);
        let changed = (direction(event.direction), event.neighbour);
        let shaped = self.shape(level, pos, event.state, Some(changed))?;
        (shaped != event.state).then_some(shaped)
    }
}

/// The entrance's own shape: a placed entrance takes the face its placer looks along
/// and the extra states `HyperEntranceBlock` declares - `WATERLOGGED` from the fluid
/// it is placed into, `IN_FRONT` from the cell opposite that face, `LOCKED` and
/// `POWERED` from a redstone edge.
struct EntranceShape;

#[mod_api::horizon_part]
impl BlockPart for EntranceShape {
    /// `HyperEntranceBlock.getStateForPlacement`: the facing from the look, the
    /// waterlogged state from the fluid in the position, and `has_block_in_front`
    /// from the collision of the cell opposite the facing.
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let looked = Dir::from_look(event.context.yaw, event.context.pitch);
        let mut state = level.state_with_property(event.state, FACING, looked.name())?;
        // `fluidstate.is(Fluids.WATER)`: the fluid state carries no id, so the water
        // block's own fluid is the key to compare it with.
        let is_water = level
            .block_state_id(WATER)
            .and_then(|block| level.state_fluid_state(block))
            .is_some_and(|water| water.fluid == event.fluid.fluid);
        state = level.state_with_property(
            state,
            WATERLOGGED,
            bool_name(waterlogs(is_water, event.fluid.amount)),
        )?;
        let front = add(xyz(event.context.pos), looked.opposite().step());
        let block = level
            .block_state(front)
            .and_then(|block| level.state_block(block));
        state = level.state_with_property(state, IN_FRONT, bool_name(has_block_in_front(block)))?;
        Some(Some(state))
    }

    /// `HyperEntranceBlock.updateInFrontProperty` and `ActionTubeBlock.neighborChanged`
    /// as vanilla's `updateShape` runs them: the front block from the changed cell,
    /// and the lock toggled on a redstone edge.
    fn update_shape(
        &self,
        level: &mut dyn LevelTicksHost,
        event: &mut UpdateShapeEvent,
    ) -> Option<BlockState> {
        let facing = Dir::from_name(level.state_property(event.state, FACING)?)?;
        let pos = xyz(event.pos);
        let mut state = event.state;
        // The cell opposite the facing, from the changed neighbour when it is that
        // cell (its new state may not be in the world yet) and from the level otherwise.
        let front = add(pos, facing.opposite().step());
        let block = if direction(event.direction) == facing.opposite() {
            Some(event.neighbour)
        } else {
            level.block_state(front)
        };
        let block = block.and_then(|block| level.state_block(block));
        state = level.state_with_property(state, IN_FRONT, bool_name(has_block_in_front(block)))?;
        // `ActionTubeBlock.neighborChanged` flips the entrance's `LOCKED` on each edge of
        // `POWERED`. The jar reads the signal at its non-emitting tube attachments; none
        // are carried here, so the block's own neighbour signal is read instead.
        let locked = level.state_property(state, LOCKED) == Some("true");
        let powered = level.state_property(state, POWERED) == Some("true");
        let (locked, powered) = lock_step(locked, powered, level.has_neighbor_signal(pos));
        state = level.state_with_property(state, LOCKED, bool_name(locked))?;
        state = level.state_with_property(state, POWERED, bool_name(powered))?;
        // `SimpleWaterloggedBlock.updateShape` schedules a waterlogged block's water
        // tick; this answer skips the template's own updateShape, so it is scheduled here.
        if level.state_property(state, WATERLOGGED) == Some("true") {
            let _ = level.schedule_fluid_tick(pos, WATER, WATER_TICK_DELAY);
        }
        (state != event.state).then_some(state)
    }
}

/// The suction particle's motion: the jar's `SuctionParticle.tick`, as the pure
/// [`runtime::suction_step`] decides it (accelerating along the spawn velocity,
/// fading in to a half and out again).
struct Suction;

impl ParticleProvider for Suction {
    fn tick(&self, particle: &mut ModParticle) {
        let (delta, alpha) = suction_step(particle.age, particle.lifetime, particle.velocity);
        for (at, by) in particle.position.iter_mut().zip(delta) {
            *at += by;
        }
        particle.rgba[3] = alpha;
    }
}

/// The entrance's suction loop: the jar's entrance plays its ambient suction
/// sound while a traveller stands in its mouth, so the client tick starts it
/// once, keeps it while it plays, and stops it when the mouth empties. The
/// decision is the pure [`loop_action`]; this is the handle bookkeeping.
fn apply_suction_sound(host: &dyn ClientHost, mouth: Option<([i32; 3], Dir)>) {
    let at = mouth.map_or([0.0; 3], |(cell, _)| centre(cell));
    apply_loop(host, &SUCTION_LOOP, mouth.is_some(), at);
    // Whether the carried `sounds.json` reached the loaded resources, asked
    // once per session: the list is every sound event the client has.
    if mouth.is_some() && SOUND_AVAILABLE.load(Ordering::Relaxed) == 0 {
        let present = host
            .sound_events()
            .iter()
            .any(|event| event.to_string().starts_with(SUCTION_SOUND));
        SOUND_AVAILABLE.store(if present { 2 } else { 1 }, Ordering::Relaxed);
    }
}

/// The travelling sound: the jar loops `wind_tunnel` while the player travels,
/// so the client tick starts it once, moves it with the traveller and stops it
/// when the ride ends. The decision is the same pure [`loop_action`].
fn apply_travel_sound(host: &dyn ClientHost, at: Option<[f64; 3]>) {
    apply_loop(host, &TRAVEL_LOOP, at.is_some(), at.unwrap_or([0.0; 3]));
}

/// The client half of a ride's collision exclusions: set the boxes of the
/// cells still ahead while the local player rides, and clear them once when
/// the ride ends. An unchanged set is not re-sent.
fn apply_client_exclusions(host: &mut dyn ClientHost, boxes: Option<&[[f64; 6]]>) {
    let wanted = boxes.unwrap_or(&[]);
    let mut last = CLIENT_EXCLUSIONS
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    if wanted.is_empty() {
        if last.is_none() {
            return;
        }
    } else if last.as_deref() == Some(wanted) {
        return;
    }
    let result = host.set_collision_exclusions(wanted);
    record_exclusions(result, wanted, Side::Client);
    *last = if wanted.is_empty() {
        None
    } else {
        Some(wanted.to_vec())
    };
}

/// One owned looping sound: its live handle, the last state a readout names,
/// the event it plays and its mixer source.
struct Loop {
    handle: &'static Mutex<Option<SoundRef>>,
    state: &'static AtomicU8,
    event: &'static str,
    source: SoundSource,
}

/// The entrance's suction loop.
static SUCTION_LOOP: Loop = Loop {
    handle: &SUCTION_SOUND_REF,
    state: &SOUND_STATE,
    event: SUCTION_SOUND,
    source: SoundSource::Blocks,
};

/// A ride's travelling loop, on the players' source: it belongs to the rider.
static TRAVEL_LOOP: Loop = Loop {
    handle: &TRAVEL_SOUND_REF,
    state: &TRAVEL_SOUND_STATE,
    event: TRAVEL_SOUND,
    source: SoundSource::Players,
};

/// The handle bookkeeping both loops share: start the event once when the loop
/// is wanted, keep (and move) it while it plays, stop and drop it when it is
/// not. The decision is the pure [`loop_action`].
fn apply_loop(host: &dyn ClientHost, lp: &Loop, wanted: bool, at: [f64; 3]) {
    let held = *handle_lock(lp.handle);
    let phase = held.and_then(|handle| handle.state(host)).map(phase_of);
    match loop_action(wanted, phase) {
        LoopAction::Start => {
            let sound = SoundPlay::at(lp.event, lp.source, at).looping(0);
            let started = host.play_local_sound(&sound, 0);
            if started.is_some() {
                SOUND_PLAYS.fetch_add(1, Ordering::Relaxed);
            }
            *handle_lock(lp.handle) = started;
        }
        LoopAction::Keep => {
            if let Some(handle) = held {
                handle.set_position(host, at);
            }
        }
        LoopAction::Stop => {
            let taken = handle_lock(lp.handle).take();
            if let Some(handle) = taken {
                handle.stop(host);
            }
        }
        LoopAction::Idle => {}
    }
    // The state after this tick's update, for the readout.
    let state = handle_lock(lp.handle).and_then(|handle| handle.state(host));
    lp.state
        .store(state.map_or(0, state_code), Ordering::Relaxed);
}

/// The lock a loop's handle is read through. A poisoned lock is recovered: a
/// panic in one hook must not silence the loop for the rest of the session.
fn handle_lock(m: &'static Mutex<Option<SoundRef>>) -> MutexGuard<'static, Option<SoundRef>> {
    m.lock().unwrap_or_else(|poison| poison.into_inner())
}

/// The runtime's phase for the game's state (the enum is non-exhaustive).
fn phase_of(state: SoundState) -> SoundPhase {
    match state {
        SoundState::Waiting => SoundPhase::Waiting,
        SoundState::Playing => SoundPhase::Playing,
        _ => SoundPhase::Stopped,
    }
}

/// The readout's code for a state.
fn state_code(state: SoundState) -> u8 {
    match state {
        SoundState::Waiting => 1,
        SoundState::Playing => 2,
        _ => 3,
    }
}

/// The phase a stored state code names (0 is no loop at all).
fn phase_from_code(code: u8) -> Option<SoundPhase> {
    match code {
        1 => Some(SoundPhase::Waiting),
        2 => Some(SoundPhase::Playing),
        3 => Some(SoundPhase::Stopped),
        _ => None,
    }
}

/// The camera readout's line: the last frame's detached pose and ride anchor
/// (or `off`), then the client tick's own player and actual camera positions.
fn camera_line(
    n: u64,
    pose: Option<([f64; 3], [f64; 3])>,
    player: [f64; 3],
    camera: [f64; 3],
) -> String {
    let (word, at, ride) = match pose {
        Some((at, ride)) => ("pose", at, ride),
        None => ("off", [f64::NAN; 3], [f64::NAN; 3]),
    };
    format!(
        "create_hypertube n={n} camera={word} at=[{:.1},{:.1},{:.1}] ride=[{:.1},{:.1},{:.1}] player=[{:.1},{:.1},{:.1}] cam=[{:.1},{:.1},{:.1}]",
        at[0],
        at[1],
        at[2],
        ride[0],
        ride[1],
        ride[2],
        player[0],
        player[1],
        player[2],
        camera[0],
        camera[1],
        camera[2],
    )
}

/// The `mod_api` face for one of the runtime's own.
fn direction(face: mod_api::Direction) -> Dir {
    match face {
        mod_api::Direction::North => Dir::North,
        mod_api::Direction::East => Dir::East,
        mod_api::Direction::South => Dir::South,
        mod_api::Direction::West => Dir::West,
        mod_api::Direction::Up => Dir::Up,
        mod_api::Direction::Down => Dir::Down,
    }
}

fn xyz(pos: BlockPos) -> [i32; 3] {
    [pos.x, pos.y, pos.z]
}

fn add([x, y, z]: [i32; 3], [dx, dy, dz]: [i32; 3]) -> [i32; 3] {
    [x + dx, y + dy, z + dz]
}

/// A boolean state value, as vanilla spells it.
fn bool_name(value: bool) -> &'static str {
    if value { "true" } else { "false" }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Which faces hold a tube or an entrance, `[north, east, south, west, up, down]`.
    fn sides(north: bool, east: bool, south: bool, west: bool, up: bool, down: bool) -> [bool; 6] {
        [north, east, south, west, up, down]
    }

    #[test]
    fn the_first_axis_with_a_neighbour_wins() {
        let lone = tube_state(sides(false, false, false, false, false, false));
        assert!(!lone.north_south && !lone.east_west && !lone.up_down && !lone.connected);

        let ns = tube_state(sides(true, false, false, false, false, false));
        assert!(ns.north_south && !ns.east_west && !ns.up_down && ns.connected);

        // north/south outranks east/west (west here) and up/down.
        let ns_wins = tube_state(sides(true, false, false, true, true, false));
        assert!(ns_wins.north_south && !ns_wins.east_west && !ns_wins.up_down && ns_wins.connected);
        // east/west outranks up/down.
        let ew_wins = tube_state(sides(false, true, false, false, true, false));
        assert!(!ew_wins.north_south && ew_wins.east_west && !ew_wins.up_down && ew_wins.connected);
        let ud = tube_state(sides(false, false, false, false, false, true));
        assert!(!ud.north_south && !ud.east_west && ud.up_down && ud.connected);
        // Both arms of one axis are one axis.
        let ns_both = tube_state(sides(true, false, true, false, false, false));
        assert!(ns_both.north_south && ns_both.connected);
    }

    #[test]
    fn a_cell_is_read_by_its_id_and_its_facing() {
        let corner = cell_of(Some(Axis::NorthSouth), false, None);
        assert_eq!(corner, Cell::Tube(Axis::NorthSouth));
        let east = cell_of(None, true, Some("east"));
        assert_eq!(east, Cell::Entrance(Dir::East));
        // A state without the property keeps the block's own default, north.
        let default = cell_of(None, true, None);
        assert_eq!(default, Cell::Entrance(Dir::North));
        assert_eq!(cell_of(None, false, None), Cell::Other);
        assert_eq!(cell_of(None, false, Some("up")), Cell::Other);
    }

    #[test]
    fn a_sounds_state_maps_to_a_phase_and_a_readout_code() {
        assert_eq!(phase_of(SoundState::Waiting), SoundPhase::Waiting);
        assert_eq!(phase_of(SoundState::Playing), SoundPhase::Playing);
        assert_eq!(phase_of(SoundState::Stopped), SoundPhase::Stopped);
        // The readout's codes are distinct, so a reader never takes one state for another.
        let codes: Vec<u8> = [
            SoundState::Waiting,
            SoundState::Playing,
            SoundState::Stopped,
        ]
        .into_iter()
        .map(state_code)
        .collect();
        assert_eq!(codes, [1, 2, 3]);
        // A stored code names the same phase back, and 0 is no loop at all.
        for state in [
            SoundState::Waiting,
            SoundState::Playing,
            SoundState::Stopped,
        ] {
            assert_eq!(phase_from_code(state_code(state)), Some(phase_of(state)));
        }
        assert_eq!(phase_from_code(0), None);
    }

    #[test]
    fn a_camera_reads_as_a_pose_or_off() {
        let posed = camera_line(
            1,
            Some(([1.5, 5.5, 0.5], [4.0, 5.5, 0.5])),
            [4.0, 5.5, 0.5],
            [1.5, 5.5, 0.5],
        );
        assert!(posed.contains("camera=pose"), "{posed}");
        assert!(posed.contains("at=[1.5,5.5,0.5]"), "{posed}");
        assert!(posed.contains("ride=[4.0,5.5,0.5]"), "{posed}");
        assert!(posed.contains("player=[4.0,5.5,0.5]"), "{posed}");
        assert!(posed.contains("cam=[1.5,5.5,0.5]"), "{posed}");
        let off = camera_line(2, None, [4.0, 5.5, 0.5], [4.0, 6.1, 0.5]);
        assert!(off.contains("camera=off"), "{off}");
        assert!(off.contains("at=[NaN,NaN,NaN]"), "{off}");
    }

    #[test]
    fn an_escape_request_is_taken_once_and_a_stale_one_is_dropped() {
        ESCAPE_REQUESTS
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(7);
        let requested = take_escape_requests();
        assert_eq!(requested, [7]);
        assert!(
            ESCAPE_REQUESTS
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .is_empty(),
            "the request must be taken"
        );
        assert!(take_escape_requests().is_empty(), "a request is taken once");
        // Nobody with that UUID is riding: no ride ends and no guard starts.
        let mut state = State::default();
        for uuid in requested {
            assert!(end_ride(&mut state, uuid, 3).is_none());
        }
        assert!(state.rides.is_empty() && state.finished.is_empty());
    }

    #[test]
    fn a_renderer_readout_names_its_counters_and_samples() {
        assert_eq!(
            renderer_line(3, None),
            "create_hypertube n=3 corners=0 vertices=0"
        );
        let read = RendererRead {
            corners: 2,
            vertices: 96,
            points: vec![[1.5, 101.5, 0.25], [1.75, 101.5, 0.5]],
        };
        assert_eq!(
            renderer_line(4, Some(&read)),
            "create_hypertube n=4 corners=2 vertices=96 at=[1.500,101.500,0.250] [1.750,101.500,0.500]"
        );
    }

    #[test]
    fn a_speed_readout_names_its_exit() {
        assert_eq!(
            speed_line(1, 1.0, 0.5, "none", None),
            "create_hypertube n=1 multiplier=1.0000 speed=0.5000 ride=none exit=none at=none"
        );
        let read = ExitRead {
            at: [211.5, 101.5, 0.5],
            velocity: [1.0, 0.0, 0.0],
            applied: true,
        };
        assert_eq!(
            speed_line(2, 2.0, 0.5667, "0.5667", Some(read)),
            "create_hypertube n=2 multiplier=2.0000 speed=0.5667 ride=0.5667 \
             exit=[1.0000,0.0000,0.0000] ok=true at=[211.5000,101.5000,0.5000]"
        );
    }

    #[test]
    fn an_immunity_readout_names_its_counters() {
        assert_eq!(
            immunity_line(3, 5, 2, 1, 1, 4, 7),
            "create_hypertube n=3 seen=5 zeroed=2 riding=1 armed=1 breaks=4/7"
        );
    }

    #[test]
    fn an_open_readout_names_its_counters() {
        assert_eq!(
            open_line(4, 2, 9, 7),
            "create_hypertube n=4 open=2 opened=9 closed=7"
        );
    }

    #[test]
    fn every_face_round_trips() {
        for dir in FACES {
            assert_eq!(direction(face_of(dir)), dir, "{dir:?}");
            assert_eq!(direction(face_of(dir.opposite())), dir.opposite());
        }
    }

    /// The `mod_api` face of one of the runtime's, for the round-trip above.
    fn face_of(dir: Dir) -> mod_api::Direction {
        match dir {
            Dir::North => mod_api::Direction::North,
            Dir::East => mod_api::Direction::East,
            Dir::South => mod_api::Direction::South,
            Dir::West => mod_api::Direction::West,
            Dir::Up => mod_api::Direction::Up,
            Dir::Down => mod_api::Direction::Down,
        }
    }

    #[test]
    fn a_collision_readout_names_the_tube_and_the_exclusions() {
        let read = CollisionRead {
            cell: Some([201, 101, 5]),
            block: Some(ReadBlock::Tube),
            axis: Some(Axis::EastWest),
            facing: None,
            boxes: vec![[0.3125, 0.0, 0.0, 0.75, 1.0, 1.0]],
            expected: tube_collision(Some(Axis::EastWest)),
            has: true,
            server_sets: 3,
            client_sets: 2,
            most: 20,
            error: 0,
        };
        assert_eq!(
            collision_line(7, &read),
            "create_hypertube n=7 cell=[201,101,5] block=tube axis=east_west \
             boxes=[[0.3125,0.0000,0.0000,0.7500,1.0000,1.0000]] \
             expected=[[0.3125,0.0000,0.0000,0.7500,1.0000,1.0000]] \
             has=true sets=3/2 most=20 err=none"
        );
        // No tube beside the player: the counters are still named.
        let none = CollisionRead {
            cell: None,
            block: None,
            axis: None,
            facing: None,
            boxes: Vec::new(),
            expected: Vec::new(),
            has: false,
            server_sets: 0,
            client_sets: 0,
            most: 0,
            error: 2,
        };
        assert_eq!(
            collision_line(8, &none),
            "create_hypertube n=8 cell=none sets=0/0 most=0 err=not-a-player"
        );
    }

    #[test]
    fn a_collision_readout_names_the_entrance_and_its_mouth() {
        let read = CollisionRead {
            cell: Some([200, 101, 3]),
            block: Some(ReadBlock::Entrance),
            axis: None,
            facing: Some(Dir::East),
            boxes: entrance_collision(Dir::East),
            expected: entrance_collision(Dir::East),
            has: true,
            server_sets: 0,
            client_sets: 0,
            most: 0,
            error: 0,
        };
        assert_eq!(
            collision_line(9, &read),
            "create_hypertube n=9 cell=[200,101,3] block=entrance facing=east \
             boxes=[[-0.4375,0.0000,0.0000,1.0000,1.0000,1.0000]] \
             expected=[[-0.4375,0.0000,0.0000,1.0000,1.0000,1.0000]] \
             has=true sets=0/0 most=0 err=none"
        );
    }
}
