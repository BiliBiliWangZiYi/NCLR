//! Do a Barrel Roll 3.8.5 by enjarai, ported to Horizon from its Java source
//! (https://codeberg.org/enjarai/do-a-barrel-roll, branch `stonecutter/26.3`, GPL-3.0).

pub mod config;
pub mod expr;
pub mod flight;
pub mod gui;
pub mod net;

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::Instant;

use mod_api::{
    CameraRollEvent, CameraType, ClientHost, ClientPacketEvent, ClientTickPostEvent, Flow, Identifier,
    KeyRegistration, ModToast, ParticleKey, ParticleOptions, Registrar, RegistrationContext, RenderFramePostEvent,
    ScreenRenderPostEvent, ServerboundPlayPacket, SoundPlay, SoundSource, Text,
};

pub use config::{Config, ServerConfig};
use flight::{Context, Formulas, Keys, Rotation, SmoothDouble};

pub const MOD_ID: &str = "do_a_barrel_roll";

/// What a server has told this client (`HandshakeClient`).
#[derive(Clone, Copy, Debug)]
pub struct Handshake {
    pub allow_thrusting: bool,
    pub force_enabled: bool,
    /// Only for a player who may change it.
    pub full: Option<ServerConfig>,
}

/// What the world's own server hands its host: `ModConfigServer.getLimited` (an operator may
/// thrust and is not forced) and, for one who may change it, the whole config.
fn host_handshake(server: ServerConfig, operator: bool) -> Handshake {
    Handshake {
        allow_thrusting: operator || server.allow_thrusting,
        force_enabled: !operator && server.force_enabled,
        full: operator.then_some(server),
    }
}

/// The entity state `PlayerEntityMixin` adds: rolling, roll, last tick's roll.
#[derive(Clone, Copy, Debug, Default)]
pub struct Roll {
    pub rolling: bool,
    pub roll: f32,
    pub previous: f32,
}

impl Roll {
    /// `doABarrelRoll$setRoll`.
    pub fn set(&mut self, roll: f32) {
        if !roll.is_finite() {
            return;
        }
        let last = self.roll;
        self.roll = roll;
        if roll < -90.0 && last > 90.0 {
            self.previous -= 360.0;
        } else if roll > 90.0 && last < -90.0 {
            self.previous += 360.0;
        }
    }
    /// `doABarrelRoll$getRoll(tickDelta)`.
    pub fn at(&self, partial: f32) -> f32 {
        if partial == 1.0 { self.roll } else { self.previous + partial * (self.roll - self.previous) }
    }
}

pub struct State {
    pub config: Config,
    pub formulas: Formulas,
    /// `ServerNetworking.CONFIG_HOLDER.instance`: this game's own server file.
    pub local_server: ServerConfig,
    pub handshake: Option<Handshake>,
    pub waiting_for_ack: bool,
    /// Whether the last handshake of a world of its own was an operator's.
    pub operator: bool,
    /// Connected to another machine's server, which speaks over the channels.
    pub remote: bool,

    pub player: Roll,
    /// Other players' rolls, by entity id.
    pub others: HashMap<i32, Roll>,
    /// `CameraMixin`: the camera's roll as last set, and what it levels out from.
    pub camera: f32,
    pub roll_back: f32,
    pub last_roll_back: f32,

    pub smoothers: [SmoothDouble; 3],
    pub stick: [f64; 2],
    pub last_frame: Option<Instant>,
    /// Seconds since the last frame.
    pub frame: f64,
    pub keys: Keys,
    pub thrust: f64,

    // `MixinHooks`.
    pub second_jump: bool,
    pub third_jump: bool,
    pub was_jumping: bool,
    /// The jump input of the player's last tick.
    pub input_jump: bool,
    /// A refused start took the glider off for one tick.
    pub glider_off: bool,

    // `StarFoxUtil`.
    pub fox: bool,
    pub roll_tracker: f64,
    pub barrel_timer: i32,

    pub sent: (bool, f32),
    pub packets: Vec<Vec<u8>>,
    pub toasts: Vec<&'static str>,
    pub messages: Vec<&'static str>,
    pub particles: Vec<[f64; 3]>,
    pub roll_sound: bool,
    pub open_config: bool,
    /// The world's game time, for the thrust smoke.
    pub game_time: i64,
    /// Set around the mouse's own `look_turn`, which controllers also call.
    pub mouse_turn: bool,
}

impl State {
    fn new() -> Self {
        let config = config::load();
        State {
            formulas: Formulas::new(&config.formulas),
            config,
            local_server: config::load_server(),
            handshake: None,
            waiting_for_ack: false,
            operator: false,
            remote: false,
            player: Roll::default(),
            others: HashMap::new(),
            camera: 0.0,
            roll_back: 0.0,
            last_roll_back: 0.0,
            smoothers: [SmoothDouble::ZERO; 3],
            stick: [0.0; 2],
            last_frame: None,
            frame: 0.0,
            keys: Keys::default(),
            thrust: 0.0,
            second_jump: false,
            third_jump: false,
            was_jumping: false,
            input_jump: false,
            glider_off: false,
            fox: false,
            roll_tracker: 0.0,
            barrel_timer: 0,
            sent: (false, 0.0),
            packets: Vec::new(),
            toasts: Vec::new(),
            messages: Vec::new(),
            particles: Vec::new(),
            roll_sound: false,
            open_config: false,
            game_time: 0,
            mouse_turn: false,
        }
    }

    pub fn force_enabled(&self) -> bool {
        self.handshake.is_some_and(|h| h.force_enabled)
    }

    pub fn thrusting_allowed(&self) -> bool {
        self.handshake.is_some_and(|h| h.allow_thrusting)
    }

    /// `ModConfig.getEnableThrust`.
    pub fn thrust_enabled(&self) -> bool {
        self.config.enable_thrust && self.thrusting_allowed()
    }

    /// `DoABarrelRollClient.isFallFlying`.
    pub fn is_fall_flying(&self, fall_flying: bool, under_water: bool) -> bool {
        if !self.force_enabled() {
            let hybrid = matches!(self.config.activation_behaviour.as_str(), "HYBRID" | "HYBRID_TOGGLE");
            if hybrid && !self.third_jump {
                return false;
            }
            if !self.config.mod_enabled {
                return false;
            }
        }
        if self.config.disable_when_submerged && under_water {
            return false;
        }
        fall_flying
    }

    /// `clearValues`.
    pub fn clear_smoothers(&mut self) {
        self.smoothers = [SmoothDouble::ZERO; 3];
    }

    /// `PlayerEntityMixin.doABarrelRoll$interceptFallFlyingStart`: whether the start is refused.
    pub fn jump_pressed(&mut self, grounded_or_wet: bool) -> bool {
        if grounded_or_wet {
            return false;
        }
        let behaviour = self.config.activation_behaviour.as_str();
        if !matches!(behaviour, "TRIPLE_JUMP" | "HYBRID" | "HYBRID_TOGGLE") {
            return false;
        }
        let cancel = behaviour == "TRIPLE_JUMP";
        if self.was_jumping {
            return cancel;
        }
        self.was_jumping = true;
        if !self.second_jump {
            self.second_jump = true;
            cancel
        } else {
            self.third_jump = behaviour != "HYBRID_TOGGLE" || !self.third_jump;
            false
        }
    }

    /// `changeElytraLook`'s modifiers for one mouse movement.
    pub fn modify(&mut self, ctx: &Context, input: Rotation) -> Rotation {
        if self.formulas.source() != &self.config.formulas {
            self.formulas = Formulas::new(&self.config.formulas);
        }
        let State { config, formulas, smoothers, fox, roll_tracker, barrel_timer, roll_sound, .. } = self;
        let mut barrel = false;
        let out = flight::modify(config, formulas, smoothers, &config.desktop, ctx, input, |roll, change| {
            barrel = track_roll(*fox, roll_tracker, roll, change);
        });
        if barrel {
            *barrel_timer = 30;
            // The player's position is filled in by the caller.
            *roll_sound = true;
        }
        out
    }

    /// Left the world (`DISCONNECT`).
    pub fn disconnect(&mut self) {
        if self.handshake.is_some() || self.remote {
            self.handshake = None;
            self.remote = false;
            self.waiting_for_ack = false;
            self.others.clear();
        }
        self.player = Roll::default();
        self.sent = (false, 0.0);
    }

    /// In a world. This game's own server answers with its file, to a player who may change it.
    pub fn connected(&mut self, singleplayer: bool, operator: bool) {
        // `CommandManagerMixin`: sent on joining and whenever the player's permissions change.
        if singleplayer && !self.remote && (self.handshake.is_none() || self.operator != operator) {
            self.operator = operator;
            self.server_config_received(host_handshake(self.local_server, operator));
        }
    }

    /// A new frame's mouse delta, in seconds.
    pub fn new_frame(&mut self) {
        let now = Instant::now();
        self.frame = self.last_frame.map_or(0.0, |last| now.duration_since(last).as_secs_f64());
        self.last_frame = Some(now);
    }

    /// `MouseMixin.doABarrelRoll$updateMouse`: the view's turn, in `Entity.turn` units, when
    /// rolling takes the mouse. `look` is both the view vector and `getForward`.
    pub fn update_mouse(
        &mut self,
        movement: [f64; 2],
        pitch: f32,
        yaw: f32,
        velocity: [f64; 3],
        look: [f64; 3],
    ) -> Option<(f64, f64)> {
        if !self.player.rolling {
            self.stick = [0.0; 2];
            return None;
        }
        let delta = self.frame;
        let (pitch_in, yaw_in) = if self.config.momentum_based_mouse {
            let turn = flight::momentum(&mut self.stick, movement, self.config.momentum_mouse_deadzone, delta);
            (turn[1], turn[0])
        } else {
            self.stick = [0.0; 2];
            (movement[1], movement[0])
        };
        let current = Rotation { pitch: f64::from(pitch), yaw: f64::from(yaw), roll: f64::from(self.player.roll) };
        let ctx = Context { current, delta, keys: self.keys, velocity, look };
        let out = self.modify(&ctx, Rotation { pitch: pitch_in, yaw: yaw_in, roll: 0.0 });
        let (turn_x, turn_y, roll) = flight::elytra_look(current, look.map(|v| v as f32), out);
        self.player.roll += roll;
        self.player.previous += roll;
        Some((turn_x, turn_y))
    }

    /// One client tick before the player's: `Camera.tick`, then `baseTick`'s tail.
    pub fn player_tick(&mut self, fall_flying: bool, under_water: bool) {
        if !self.player.rolling {
            self.last_roll_back = self.roll_back;
            self.roll_back -= self.roll_back * 0.5;
        }
        self.player.rolling = self.is_fall_flying(fall_flying, under_water);
        self.player.previous = self.player.roll;
        if !self.player.rolling {
            self.player.set(0.0);
        }
        for other in self.others.values_mut() {
            other.previous = other.roll;
            if !other.rolling {
                other.set(0.0);
            }
        }
    }

    /// `sendPosition`'s tail: the roll, for a server that relays it.
    pub fn send_roll(&mut self) {
        if !self.remote || self.handshake.is_none() {
            return;
        }
        let (rolling, roll) = (self.player.rolling, self.player.roll);
        if rolling != self.sent.0 || roll - self.sent.1 != 0.0 {
            self.packets.push(net::roll(rolling, roll));
            self.sent = (rolling, roll);
        }
    }

    /// `LivingEntityMixin.travelFallFlying`: what thrust adds to the glide's new velocity.
    /// `old` is the velocity before this tick.
    pub fn thrust_push(&mut self, old: [f64; 3], look: [f64; 3], position: [f64; 3]) -> Option<[f64; 3]> {
        if !self.thrust_enabled() {
            return None;
        }
        let throttle = self.thrust;
        if self.config.thrust_particles {
            let density = (throttle * 10.0).clamp(0.0, 10.0) as i64;
            if throttle > 0.1 && self.game_time % (11 - density) == 0 {
                self.particles.push(std::array::from_fn(|i| position[i] - old[i] * 0.5));
            }
        }
        let length = (old[0] * old[0] + old[1] * old[1] + old[2] * old[2]).sqrt();
        let along = (look[0] * old[0] + look[1] * old[1] + look[2] * old[2]) * throttle;
        let signum = if along == 0.0 { 0.0 } else { along.signum() };
        let max = self.config.max_thrust;
        let increase = (max - length * signum).max(0.0) / max * throttle;
        let acceleration = self.config.thrust_acceleration * increase;
        (acceleration != 0.0).then(|| look.map(|l| l * acceleration))
    }

    /// `LivingEntityMixin.handleFallFlyingCollisions`: the server's kinetic damage setting.
    pub fn kinetic_damage(&self, original: f32) -> f32 {
        match self.local_server.kinetic_damage {
            1 => original - 2.0,
            2 => 0.0,
            3 => f32::MAX,
            _ => original,
        }
    }

    /// `ModConfig.notifyPlayerOfServerConfig`.
    pub fn server_config_received(&mut self, handshake: Handshake) {
        self.handshake = Some(handshake);
        if !handshake.allow_thrusting && self.config.enable_thrust {
            self.toasts.push("thrusting_disabled_by_server");
        }
        if handshake.force_enabled && !self.config.mod_enabled {
            self.toasts.push("mod_forced_enabled_by_server");
        }
    }

    /// The screen's `save`, in a world: the integrated server takes the new config, another
    /// server is sent it.
    pub fn send_server_config(&mut self, new: ServerConfig) {
        if self.remote {
            self.waiting_for_ack = true;
            self.packets.push(net::update(&new));
            if let Some(h) = self.handshake.as_mut() {
                h.allow_thrusting = new.allow_thrusting;
                h.force_enabled = new.force_enabled;
            }
        } else {
            self.local_server = new;
            config::save_server(&new);
            self.server_config_received(host_handshake(new, true));
            self.toasts.push("server_config_updated");
        }
    }

    /// `KeyMapping` clicks of `ModKeybindings.clientTick`.
    pub fn toggle_enabled(&mut self) {
        if self.force_enabled() {
            self.messages.push("key.do_a_barrel_roll.toggle_enabled.disallowed");
            return;
        }
        self.config.mod_enabled = !self.config.mod_enabled;
        config::save(&self.config);
        self.messages.push(if self.config.mod_enabled {
            "key.do_a_barrel_roll.toggle_enabled.enable"
        } else {
            "key.do_a_barrel_roll.toggle_enabled.disable"
        });
    }

    pub fn toggle_thrust(&mut self) {
        if !self.thrusting_allowed() {
            self.messages.push("key.do_a_barrel_roll.toggle_thrust.disallowed");
            return;
        }
        self.config.enable_thrust = !self.thrust_enabled();
        config::save(&self.config);
        self.messages.push(if self.thrust_enabled() {
            "key.do_a_barrel_roll.toggle_thrust.enable"
        } else {
            "key.do_a_barrel_roll.toggle_thrust.disable"
        });
    }

    /// `CameraMixin`'s `alignWithEntity`: the roll to draw with, as Horizon counts it.
    pub fn camera_roll(&mut self, partial: f32, mirrored: bool, sleeping: bool) -> f32 {
        let mut set = if self.player.rolling {
            -self.player.at(partial)
        } else {
            -(self.last_roll_back + partial * (self.roll_back - self.last_roll_back))
        };
        if mirrored {
            set = -set;
        }
        if sleeping {
            set = 0.0;
        }
        self.camera = set;
        if self.player.rolling {
            self.roll_back = set;
            self.last_roll_back = set;
        }
        -set
    }
}

/// `StarFoxUtil.trackRoll`; true for a barrel roll.
fn track_roll(fox: bool, tracker: &mut f64, roll: f64, change: f64) -> bool {
    const TOLERANCE: f64 = 90.0;
    if !fox {
        *tracker = 0.0;
        return false;
    }
    if roll < TOLERANCE && roll + change >= TOLERANCE {
        *tracker = 1.0;
    } else if roll > -TOLERANCE && roll + change <= -TOLERANCE {
        *tracker = -1.0;
    } else if *tracker != 0.0 {
        if *tracker * change < 0.0 {
            *tracker = 0.0;
        }
        if (*tracker > 0.0 && roll <= -TOLERANCE) || (*tracker < 0.0 && roll >= TOLERANCE) {
            *tracker = 0.0;
            return true;
        }
    }
    false
}

/// `changeElytraLook`'s last lines: the hand does not swing round when the yaw wraps.
pub fn hand_wrap(yaw: f32, y_bob: &mut f32, y_bob_o: &mut f32) {
    if yaw < -90.0 && *y_bob > 90.0 {
        *y_bob -= 360.0;
        *y_bob_o -= 360.0;
    } else if yaw > 90.0 && *y_bob < -90.0 {
        *y_bob += 360.0;
        *y_bob_o += 360.0;
    }
}

static SMOKE: std::sync::OnceLock<ParticleKey> = std::sync::OnceLock::new();

static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| Mutex::new(State::new()));

pub fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

const KEYS: [(&str, &str); 11] = [
    ("toggle_enabled", "key.keyboard.i"),
    ("toggle_thrust", "key.keyboard.unknown"),
    ("open_config", "key.keyboard.unknown"),
    ("pitch_up", "key.keyboard.unknown"),
    ("pitch_down", "key.keyboard.unknown"),
    ("yaw_left", "key.keyboard.a"),
    ("yaw_right", "key.keyboard.d"),
    ("roll_left", "key.keyboard.unknown"),
    ("roll_right", "key.keyboard.unknown"),
    ("thrust_forward", "key.keyboard.w"),
    ("thrust_backward", "key.keyboard.unknown"),
];

fn toast(key: &str) -> ModToast {
    ModToast::new(Text::translate("toast.do_a_barrel_roll".to_owned(), vec![]))
        .description(Text::translate(format!("toast.do_a_barrel_roll.{key}"), vec![]))
        .token(MOD_ID)
}

fn warn<T, E: std::fmt::Debug>(what: &str, result: Result<T, E>) {
    if let Err(e) = result {
        eprintln!("[{MOD_ID}] WARN {what}: {e:?}");
    }
}

fn mouse(at: [f32; 2], button: i32, modifiers: u32) -> yacl::gfx::MouseEvent {
    yacl::gfx::MouseEvent { x: at[0] as f64, y: at[1] as f64, button: button.max(0) as u32, modifiers }
}

#[derive(Default)]
struct DoABarrelRoll;

#[mod_api::horizon_mod]
impl mod_api::Hooks for DoABarrelRoll {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        drop(state());
        gui::register(r);
        let _ = SMOKE.set(r.particle_key("minecraft:campfire_signal_smoke"));
        for (id, key) in KEYS {
            r.register_key_mapping(
                KeyRegistration::new(id, key)
                    .label(&format!("key.do_a_barrel_roll.{id}"))
                    .category("key.category.do_a_barrel_roll.do_a_barrel_roll"),
            );
        }
    }

    fn camera_roll(&self, host: &dyn ClientHost, event: &mut CameraRollEvent) {
        let mirrored = host.camera_type() == CameraType::ThirdPersonFront;
        let sleeping = host
            .local_player()
            .is_some_and(|p| p.entity().pose(host) == Some("sleeping"));
        let roll = state().camera_roll(event.partial, mirrored, sleeping);
        if roll != 0.0 {
            event.roll += roll;
        }
    }

    fn client_packet(&self, _: &mut dyn ClientHost, event: &mut ClientPacketEvent<'_>) {
        let Some(payload) = &event.packet.custom_payload else { return };
        let data = &payload.data;
        match payload.channel.as_str() {
            net::CONFIG_SYNC => {
                let Some(sync) = net::read_sync(data) else {
                    eprintln!("[{MOD_ID}] WARN unreadable server config");
                    return;
                };
                let mut s = state();
                s.remote = true;
                let version = sync.protocol_version;
                if version < 4 {
                    eprintln!("[{MOD_ID}] ERROR Received config with old protocol version: {version}, this version is no longer supported!");
                    s.packets.push(net::response(version, false));
                    return;
                }
                if version > net::PROTOCOL_VERSION {
                    eprintln!("[{MOD_ID}] WARN Received config with unknown protocol version: {version}, will attempt to load anyway");
                }
                s.server_config_received(Handshake {
                    allow_thrusting: sync.allow_thrusting,
                    force_enabled: sync.force_enabled,
                    full: (!sync.limited).then_some(sync.full),
                });
                s.packets.push(net::response(version, true));
            }
            net::ROLL_SYNC => {
                if let Some((id, rolling, roll)) = net::read_roll(data) {
                    let mut s = state();
                    let other = s.others.entry(id).or_default();
                    other.rolling = rolling;
                    other.set((roll + 180.0).rem_euclid(360.0) - 180.0);
                }
            }
            net::CONFIG_UPDATE_ACK => {
                if let Some((_, success)) = net::read_ack(data) {
                    let mut s = state();
                    if std::mem::take(&mut s.waiting_for_ack) {
                        s.toasts.push(if success { "server_config_updated" } else { "server_config_update_failed" });
                    }
                }
            }
            _ => {}
        }
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        let (packets, toasts, messages, particles, sound, open) = {
            let mut s = state();
            (
                std::mem::take(&mut s.packets),
                std::mem::take(&mut s.toasts),
                std::mem::take(&mut s.messages),
                std::mem::take(&mut s.particles),
                std::mem::take(&mut s.roll_sound),
                std::mem::take(&mut s.open_config),
            )
        };
        for body in packets {
            let id = Identifier::parse("minecraft:custom_payload");
            match id {
                Ok(id) => warn("send", host.send_packet(ServerboundPlayPacket::new(id, body))),
                Err(e) => eprintln!("[{MOD_ID}] WARN packet id: {e:?}"),
            }
        }
        for key in toasts {
            warn("toast", host.add_toast(toast(key)));
        }
        for key in messages {
            warn("action bar", host.show_action_bar(Text::translate(key.to_owned(), vec![])));
        }
        for at in particles {
            if let Some(smoke) = SMOKE.get().copied() {
                host.add_particle(&ParticleOptions::simple(smoke), at, [0.0; 3]);
            }
        }
        if sound {
            let random = |n: u32| {
                use std::hash::{BuildHasher, Hasher};
                let mut h = std::collections::hash_map::RandomState::new().build_hasher();
                h.write_u32(n);
                (h.finish() % 10_000) as f32 / 10_000.0
            };
            // The Java sound rides the player (`playSound(player, player, ...)`): at the listener.
            let mut sound = SoundPlay::at("do_a_barrel_roll:do_a_barrel_roll", SoundSource::Players, [0.0; 3]);
            sound.relative = true;
            sound.pitch = (random(1) - random(2)) * 0.2 + 1.0;
            host.play_local_sound(&sound, 0);
        }
        if open {
            gui::open(host);
        }
        gui::tick(host);
    }

    fn render_frame_post(&self, host: &mut dyn ClientHost, _: &mut RenderFramePostEvent) {
        gui::frame(host);
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        gui::render(host, event);
    }

    fn screen_mouse_button_pressed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        gui::input(host, |s| {
            s.mouse_clicked(host, &mouse(e.screen.mouse, e.button, e.modifiers));
        })
    }

    fn screen_mouse_button_released_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
        gui::input(host, |s| {
            s.mouse_released(host, &mouse(e.screen.mouse, e.button, e.modifiers));
        })
    }

    fn screen_mouse_dragged_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseDraggedPreEvent<'_>) -> Flow {
        gui::input(host, |s| {
            s.mouse_dragged(host, &mouse(e.screen.mouse, e.button, e.modifiers));
        })
    }

    fn screen_mouse_scrolled_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> Flow {
        let ([x, y], [horizontal, vertical]) = (e.screen.mouse, e.scroll);
        gui::input(host, |s| {
            s.mouse_scrolled(host, x as f64, y as f64, horizontal as f64, vertical as f64);
        })
    }

    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> Flow {
        gui::input(host, |s| {
            s.key_pressed(host, e.key, e.modifiers);
        })
    }

    fn screen_char_typed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> Flow {
        gui::input(host, |s| {
            s.char_typed(host, e.c);
        })
    }
}

