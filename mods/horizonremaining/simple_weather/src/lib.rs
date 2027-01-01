//! Horizon port of Simple Weather (`simple_weather`).
//!
//! Clean-room Rust rewrite of `simple_weather-1.0.13-hotfix.jar` by Soaryn.
//! Pure domain rules live in `rules.rs` (zero Horizon types); Horizon host glue
//! lives in `game.rs` and this file.

mod game;
pub mod rules;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};

use game::ParticleKeys;
use mod_api::*;
use rules::{
    CommandAction, RainParticleState, RainSoundTimer, RainStepOutcome, SnowParticleState,
    WeatherConfig, Xorshift64,
};

/// Server command usages registered for live config control and inspection.
const COMMAND_USAGES: &[&str] = &[
    "simpleweather",
    "simpleweather status",
    "simpleweather list",
    "simpleweather toggle",
    "simpleweather reset",
    "simpleweather help",
    "simpleweather get <key:word>",
    "simpleweather set <key:word> <value:word>",
    "sw",
    "sw status",
    "sw list",
    "sw toggle",
    "sw reset",
    "sw help",
    "sw get <key:word>",
    "sw set <key:word> <value:word>",
];

struct SharedState {
    config: RwLock<WeatherConfig>,
    keys: RwLock<Option<ParticleKeys>>,
    rng: Mutex<Xorshift64>,
    sound_timer: Mutex<RainSoundTimer>,
    prev_camera: Mutex<Option<[f64; 3]>>,
    config_loaded: AtomicBool,
    is_fools: AtomicBool,
}

impl Default for SharedState {
    fn default() -> Self {
        let (month, day) = game::current_utc_month_day();
        Self {
            config: RwLock::new(WeatherConfig::default()),
            keys: RwLock::new(None),
            rng: Mutex::new(Xorshift64::new(0x51A7_1E42_C0DE_0001)),
            sound_timer: Mutex::new(RainSoundTimer::default()),
            prev_camera: Mutex::new(None),
            config_loaded: AtomicBool::new(false),
            is_fools: AtomicBool::new(rules::is_april_fools(month, day)),
        }
    }
}

impl SharedState {
    fn ensure_config_loaded(&self, host: &dyn Host) {
        if self.config_loaded.swap(true, Ordering::AcqRel) {
            return;
        }
        if let Some(loaded) = game::load_config(host) {
            if let Ok(mut cfg) = self.config.write() {
                *cfg = loaded;
            }
        }
    }

    fn refresh_april_fools(&self) {
        let (month, day) = game::current_utc_month_day();
        self.is_fools
            .store(rules::is_april_fools(month, day), Ordering::Relaxed);
    }

    fn config_snapshot(&self) -> WeatherConfig {
        self.config
            .read()
            .map(|c| c.clone())
            .unwrap_or_default()
    }
}

/// Custom particle provider for `simple_weather:rain`.
struct RainParticleProvider {
    shared: Arc<SharedState>,
}

impl ParticleProvider for RainParticleProvider {
    fn tick(&self, particle: &mut ModParticle) {
        let cfg = self.shared.config_snapshot();
        // `state` layout: [packed_rgb24, surface_y, seed, initialized_flag].
        let rgb24 = rules::unpack_rgb24_f64(particle.state[0]);
        let rgba = rules::argb_to_rgba(rgb24 | 0xFF00_0000);
        let initialized = particle.state[3] >= 0.5;
        let mut seed = (particle.state[2].round().max(1.0) as u64).wrapping_add(particle.age as u64);
        let mut rng = Xorshift64::new(seed);

        if !initialized {
            particle.state[3] = 1.0;
            particle.lifetime = cfg.rain_lifetime;
            particle.size = (cfg.rain_particle_scale as f32) * rules::BASE_QUAD_SIZE;
            particle.rgba = [rgba[0], rgba[1], rgba[2], cfg.rain_particle_alpha as f32];
            if cfg.rain_color_blending_frequency > 0 {
                particle.age += rng.next_int(cfg.rain_color_blending_frequency);
            }
        } else {
            particle.rgba = [rgba[0], rgba[1], rgba[2], cfg.rain_particle_alpha as f32];
        }

        let mut sim = RainParticleState {
            pos: particle.position,
            vel: particle.velocity,
            age: particle.age.saturating_sub(1),
            lifetime: particle.lifetime,
            size: particle.size,
            surface_y: particle.state[1],
            removed: particle.removed,
        };
        let outcome = rules::step_rain_particle(&mut sim, &cfg, &mut rng);
        particle.position = sim.pos;
        particle.velocity = sim.vel;
        particle.size = sim.size;
        if !matches!(outcome, RainStepOutcome::Alive) {
            particle.removed = true;
        }
        // Advance stored seed deterministically.
        seed = rng.next_u64() & 0x00FF_FFFF;
        particle.state[2] = seed.max(1) as f64;
    }
}

/// Custom particle provider for `simple_weather:snow`.
struct SnowParticleProvider {
    shared: Arc<SharedState>,
}

impl ParticleProvider for SnowParticleProvider {
    fn tick(&self, particle: &mut ModParticle) {
        let cfg = self.shared.config_snapshot();
        let rgb24 = rules::unpack_rgb24_f64(particle.state[0]);
        let rgba = rules::argb_to_rgba(rgb24 | 0xFF00_0000);
        let initialized = particle.state[3] >= 0.5;

        if !initialized {
            particle.state[3] = 1.0;
            particle.lifetime = cfg.snow_lifetime;
            particle.size = (cfg.snow_particle_scale as f32) * rules::BASE_QUAD_SIZE;
        }
        particle.rgba = [rgba[0], rgba[1], rgba[2], cfg.snow_particle_alpha as f32];

        let mut sim = SnowParticleState {
            pos: particle.position,
            vel: particle.velocity,
            age: particle.age.saturating_sub(1),
            lifetime: particle.lifetime,
            size: particle.size,
            surface_y: particle.state[1],
            removed: particle.removed,
        };
        if !rules::step_snow_particle(&mut sim) {
            particle.removed = true;
        }
        particle.position = sim.pos;
        particle.velocity = sim.vel;
        particle.size = sim.size;
    }
}

/// Root Horizon mod entry point for Simple Weather.
#[derive(Default)]
pub struct SimpleWeather {
    shared: Arc<SharedState>,
}

impl SimpleWeather {
    /// Build the particle render groups matching the current rain/snow alpha settings.
    pub fn collect_particle_groups(&self, groups: &mut Vec<ParticleGroup>) {
        let cfg = self.shared.config_snapshot();
        let rain_blend = if rules::is_opaque_alpha(cfg.rain_particle_alpha as f32) {
            ParticleBlend::Opaque
        } else {
            ParticleBlend::Translucent
        };
        let snow_blend = if rules::is_opaque_alpha(cfg.snow_particle_alpha as f32) {
            ParticleBlend::Opaque
        } else {
            ParticleBlend::Translucent
        };
        groups.push(ParticleGroup {
            id: rules::RAIN_GROUP_ID.into(),
            blend: rain_blend,
            particles: vec![rules::RAIN_PARTICLE_ID.into()],
        });
        groups.push(ParticleGroup {
            id: rules::SNOW_GROUP_ID.into(),
            blend: snow_blend,
            particles: vec![rules::SNOW_PARTICLE_ID.into()],
        });
    }

    /// Register custom rain and snow particle providers into `providers`.
    pub fn register_providers_into(&self, providers: &mut dyn ParticleProviders) {
        providers.register(
            rules::RAIN_PARTICLE_ID.into(),
            Arc::new(RainParticleProvider {
                shared: self.shared.clone(),
            }),
        );
        providers.register(
            rules::SNOW_PARTICLE_ID.into(),
            Arc::new(SnowParticleProvider {
                shared: self.shared.clone(),
            }),
        );
    }

    /// Execute a parsed `/simpleweather` command against shared config state,
    /// persisting via `host.config_files()` when running inside the game world phase.
    pub fn execute_command(&self, host: &dyn Host, action: CommandAction) -> String {
        self.execute_command_inner(Some(host), action)
    }

    fn execute_command_inner(&self, host: Option<&dyn Host>, action: CommandAction) -> String {
        if let Some(h) = host {
            self.shared.ensure_config_loaded(h);
        }
        self.shared.refresh_april_fools();
        match action {
            CommandAction::Status => {
                let cfg = self.shared.config_snapshot();
                rules::format_status(&cfg, self.shared.is_fools.load(Ordering::Relaxed))
            }
            CommandAction::List => {
                let cfg = self.shared.config_snapshot();
                rules::format_list(&cfg)
            }
            CommandAction::Get(key) => {
                let cfg = self.shared.config_snapshot();
                match cfg.get(&key) {
                    Some(v) => format!("[simple_weather] {key}={v}"),
                    None => format!("[simple_weather] unknown key `{key}`"),
                }
            }
            CommandAction::Set(key, val) => {
                let res = self
                    .shared
                    .config
                    .write()
                    .map_err(|_| "config lock poisoned".to_owned())
                    .and_then(|mut cfg| {
                        let applied = cfg.set(&key, &val)?;
                        let saved = host.is_some_and(|h| game::save_config(h, &cfg));
                        Ok((applied, saved))
                    });
                match res {
                    Ok((applied, saved)) => {
                        let suffix = if saved { " (saved)" } else { "" };
                        format!("[simple_weather] {key}={applied}{suffix}")
                    }
                    Err(e) => format!("[simple_weather] error: {e}"),
                }
            }
            CommandAction::Toggle => {
                let (next, saved) = match self.shared.config.write() {
                    Ok(mut cfg) => {
                        cfg.override_weather = !cfg.override_weather;
                        let saved = host.is_some_and(|h| game::save_config(h, &cfg));
                        (cfg.override_weather, saved)
                    }
                    Err(_) => return "[simple_weather] error: config lock poisoned".into(),
                };
                let suffix = if saved { " (saved)" } else { "" };
                format!("[simple_weather] override_weather={next}{suffix}")
            }
            CommandAction::Reset => {
                let saved = match self.shared.config.write() {
                    Ok(mut cfg) => {
                        cfg.reset();
                        host.is_some_and(|h| game::save_config(h, &cfg))
                    }
                    Err(_) => return "[simple_weather] error: config lock poisoned".into(),
                };
                let suffix = if saved { " (saved)" } else { "" };
                format!("[simple_weather] reset to defaults{suffix}")
            }
            CommandAction::Help => {
                "[simple_weather] usage: /simpleweather [status|list|toggle|reset|get <key>|set <key> <value>|help]"
                    .into()
            }
            CommandAction::Error(msg) => format!("[simple_weather] {msg}"),
        }
    }
}

#[mod_api::horizon_mod]
impl Hooks for SimpleWeather {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        let rain = r.particle_key(rules::RAIN_PARTICLE_ID);
        let snow = r.particle_key(rules::SNOW_PARTICLE_ID);
        let splash = r.particle_key(rules::VANILLA_RAIN_SPLASH_ID);
        if let Ok(mut keys) = self.shared.keys.write() {
            *keys = Some(ParticleKeys { rain, snow, splash });
        }
    }

    fn register_particle_groups(
        &self,
        _ctx: &RegistrationContext,
        event: &mut RegisterParticleGroupsEvent<'_>,
    ) {
        self.collect_particle_groups(event.groups);
    }

    fn register_particle_providers(
        &self,
        _ctx: &RegistrationContext,
        event: &mut RegisterParticleProvidersEvent<'_>,
    ) {
        self.register_providers_into(event.providers);
    }

    fn render_weather(
        &self,
        host: &mut dyn ClientHost,
        _event: &mut RenderWeatherEvent<'_>,
    ) -> Flow {
        self.shared.ensure_config_loaded(host);
        if self.shared.config_snapshot().override_weather {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn tick_weather_effects(
        &self,
        host: &mut dyn ClientHost,
        event: &mut TickWeatherEffectsEvent<'_>,
    ) -> Flow {
        self.shared.ensure_config_loaded(host);
        self.shared.refresh_april_fools();
        let cfg = self.shared.config_snapshot();
        if !cfg.override_weather {
            return Flow::Continue;
        }

        let vel = self
            .shared
            .prev_camera
            .lock()
            .map(|mut prev| game::resolve_player_velocity(host, &mut prev, event.camera))
            .unwrap_or([0.0, 0.0, 0.0]);

        if let Some(keys) = self.shared.keys.read().ok().and_then(|k| *k) {
            if let (Ok(mut rng), Ok(mut sound_timer)) =
                (self.shared.rng.lock(), self.shared.sound_timer.lock())
            {
                let is_fools = self.shared.is_fools.load(Ordering::Relaxed);
                let _ = game::spawn_weather_particles(
                    host,
                    &cfg,
                    keys,
                    &mut rng,
                    &mut sound_timer,
                    event.dimension,
                    event.camera,
                    event.rain,
                    vel,
                    is_fools,
                );
            }
        }
        Flow::Cancel
    }

    fn register_commands(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut RegisterCommandsEvent<'_>,
    ) {
        for usage in COMMAND_USAGES {
            event.commands.push(Command::new(*usage));
        }
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        let root = event.command.literals.first().map(String::as_str);
        if !matches!(root, Some("simpleweather" | "sw")) {
            return Flow::Continue;
        }
        let sub = event.command.literals.get(1).map(String::as_str);
        let arg_str = |name: &str| match event.command.argument(name) {
            Some(CommandArgumentValue::String(s)) => Some(s.as_str()),
            _ => None,
        };
        let action = rules::parse_command_action(sub, arg_str("key"), arg_str("value"));
        let line = self.execute_command(host, action);
        let _ = host.commands().feedback(Text::literal(line));
        Flow::Cancel
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    #[test]
    fn registers_cleanly_on_fake_host() {
        let entries = vec![ModEntry::new(
            "simple_weather",
            Box::new(SimpleWeather::default()),
        )];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            assert!(rules::is_valid_id(rules::MOD_ID));
            assert_eq!(COMMAND_USAGES.len(), 16);
        });
    }

    #[test]
    fn particle_groups_and_providers_register() {
        let mod_impl = SimpleWeather::default();
        let mut groups = Vec::new();
        mod_impl.collect_particle_groups(&mut groups);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].id, rules::RAIN_GROUP_ID);
        assert_eq!(groups[0].blend, ParticleBlend::Translucent);
        assert_eq!(groups[0].particles, vec![rules::RAIN_PARTICLE_ID.to_owned()]);
        assert_eq!(groups[1].id, rules::SNOW_GROUP_ID);
        assert_eq!(groups[1].blend, ParticleBlend::Opaque);
        assert_eq!(groups[1].particles, vec![rules::SNOW_PARTICLE_ID.to_owned()]);

        let mut registry = ParticleProviderRegistry::default();
        mod_impl.register_providers_into(&mut registry);
        let providers = registry.into_providers();
        assert!(providers.contains_key(rules::RAIN_PARTICLE_ID));
        assert!(providers.contains_key(rules::SNOW_PARTICLE_ID));
    }

    #[test]
    fn rain_provider_ticks_gravity_shrink_and_collision() {
        let mod_impl = SimpleWeather::default();
        let provider = RainParticleProvider {
            shared: mod_impl.shared.clone(),
        };
        let mut p = ModParticle {
            position: [0.0, 66.0, 0.0],
            previous: [0.0, 66.0, 0.0],
            velocity: [0.0, -0.7, 0.0],
            age: 1,
            lifetime: 70,
            size: 0.1,
            rgba: [1.0; 4],
            frame: 0,
            removed: false,
            state: [rules::pack_rgb24_f32(0x336699) as f64, 65.0, 42.0, 0.0],
        };
        provider.tick(&mut p);
        assert!(!p.removed);
        assert!(p.position[1] < 66.0);
        assert!((p.rgba[3] - 0.8).abs() < 1e-4);
        assert_eq!(p.lifetime, 70);
        assert!((p.size - 0.165).abs() < 1e-4);

        // Step down into surface Y -> should collide and remove.
        p.age += 1;
        p.velocity = [0.0, -2.0, 0.0];
        provider.tick(&mut p);
        assert!(p.removed);
        assert_eq!(p.position[1], 65.0);
    }

    #[test]
    fn snow_provider_ticks_and_removes_on_ground() {
        let mod_impl = SimpleWeather::default();
        let provider = SnowParticleProvider {
            shared: mod_impl.shared.clone(),
        };
        let mut p = ModParticle {
            position: [0.0, 70.0, 0.0],
            previous: [0.0, 70.0, 0.0],
            velocity: [0.1, -0.1, 0.0],
            age: 1,
            lifetime: 30,
            size: 0.1,
            rgba: [1.0; 4],
            frame: 0,
            removed: false,
            state: [rules::SNOW_COLOR_RGB24 as f64, 69.5, 1.0, 0.0],
        };
        provider.tick(&mut p);
        assert!(!p.removed);
        assert!((p.size - 0.14).abs() < 1e-4);
        assert!((p.velocity[0] - 0.096).abs() < 1e-5);

        p.age += 1;
        p.position[1] = 69.55;
        provider.tick(&mut p);
        assert!(p.removed);
    }

    #[test]
    fn command_execution_mutates_config_safely() {
        let mod_impl = SimpleWeather::default();

        let status = mod_impl.execute_command_inner(None, CommandAction::Status);
        assert!(status.contains("enabled=true"));
        assert!(status.contains("count=4500/7875"));

        let set_ok = mod_impl.execute_command_inner(
            None,
            CommandAction::Set("rain_range".into(), "32".into()),
        );
        assert!(set_ok.contains("rain_range=32"));

        let get_ok = mod_impl.execute_command_inner(None, CommandAction::Get("rain_range".into()));
        assert_eq!(get_ok, "[simple_weather] rain_range=32");

        let set_err = mod_impl.execute_command_inner(
            None,
            CommandAction::Set("rain_range".into(), "999".into()),
        );
        assert!(set_err.contains("error:"));

        let toggled = mod_impl.execute_command_inner(None, CommandAction::Toggle);
        assert!(toggled.contains("override_weather=false"));

        let reset = mod_impl.execute_command_inner(None, CommandAction::Reset);
        assert!(reset.contains("reset to defaults"));
        assert_eq!(
            mod_impl.execute_command_inner(None, CommandAction::Get("rain_range".into())),
            "[simple_weather] rain_range=22"
        );
        assert_eq!(
            mod_impl.execute_command_inner(None, CommandAction::Get("override_weather".into())),
            "[simple_weather] override_weather=true"
        );
    }

    #[test]
    fn camera_velocity_handles_normal_and_teleport_steps() {
        let mut prev = None;
        assert_eq!(
            game::compute_camera_velocity(&mut prev, [10.0, 64.0, 20.0]),
            [0.0, 0.0, 0.0]
        );
        assert_eq!(
            game::compute_camera_velocity(&mut prev, [10.5, 64.0, 19.75]),
            [0.5, 0.0, -0.25]
        );
        // Teleport > 8 blocks resets velocity delta to zero.
        assert_eq!(
            game::compute_camera_velocity(&mut prev, [100.0, 64.0, 100.0]),
            [0.0, 0.0, 0.0]
        );
    }

    #[test]
    fn resolve_velocity_prefers_local_player_and_falls_back_cleanly() {
        let mut prev = Some([10.0, 64.0, 20.0]);
        // Direct finite local player velocity wins over camera delta while still advancing prev.
        let vel = game::resolve_velocity_from_opt(
            Some([0.75, -0.1, 0.25]),
            &mut prev,
            [10.25, 64.0, 19.5],
        );
        assert_eq!(vel, [0.75, -0.1, 0.25]);
        assert_eq!(prev, Some([10.25, 64.0, 19.5]));

        // None or non-finite local player velocity falls back to camera delta.
        let fallback = game::resolve_velocity_from_opt(None, &mut prev, [10.5, 64.0, 19.0]);
        assert_eq!(fallback, [0.25, 0.0, -0.5]);

        let nan_fallback = game::resolve_velocity_from_opt(
            Some([f64::NAN, 0.0, 0.0]),
            &mut prev,
            [11.0, 64.0, 19.0],
        );
        assert_eq!(nan_fallback, [0.5, 0.0, 0.0]);
    }

    #[test]
    fn register_commands_exposes_all_simpleweather_and_sw_usages() {
        let mod_impl = SimpleWeather::default();
        let mut host = FakeHost::new();
        let mut commands = Vec::new();
        let mut event = RegisterCommandsEvent {
            commands: &mut commands,
        };
        mod_impl.register_commands(&mut host, &mut event);
        assert_eq!(commands.len(), 16);
        assert_eq!(commands[0].usage, "simpleweather");
        assert!(commands.iter().any(|c| c.usage == "simpleweather set <key:word> <value:word>"));
        assert!(commands.iter().any(|c| c.usage == "sw set <key:word> <value:word>"));
    }

    #[test]
    fn weather_override_toggles_cancel_and_continue_flow() {
        let mod_impl = SimpleWeather::default();
        assert!(mod_impl.shared.config_snapshot().override_weather);
        let toggled = mod_impl.execute_command_inner(None, CommandAction::Toggle);
        assert!(toggled.contains("override_weather=false"));
        assert!(!mod_impl.shared.config_snapshot().override_weather);
        let _ = mod_impl.execute_command_inner(None, CommandAction::Reset);
        assert!(mod_impl.shared.config_snapshot().override_weather);
    }

    #[test]
    fn particle_groups_switch_to_opaque_above_threshold() {
        let mod_impl = SimpleWeather::default();
        let _ = mod_impl.execute_command_inner(
            None,
            CommandAction::Set("rain_particle_alpha".into(), "0.96".into()),
        );
        let _ = mod_impl.execute_command_inner(
            None,
            CommandAction::Set("snow_particle_alpha".into(), "0.95".into()),
        );
        let mut groups = Vec::new();
        mod_impl.collect_particle_groups(&mut groups);
        assert_eq!(groups[0].blend, ParticleBlend::Opaque);
        assert_eq!(groups[1].blend, ParticleBlend::Translucent);
    }

    #[test]
    fn rain_provider_respects_zero_blend_frequency_and_expiration() {
        let mod_impl = SimpleWeather::default();
        let _ = mod_impl.execute_command_inner(
            None,
            CommandAction::Set("rain_color_blending_frequency".into(), "0".into()),
        );
        let _ = mod_impl.execute_command_inner(
            None,
            CommandAction::Set("rain_lifetime".into(), "10".into()),
        );
        let provider = RainParticleProvider {
            shared: mod_impl.shared.clone(),
        };
        let mut p = ModParticle {
            position: [0.0, 120.0, 0.0],
            previous: [0.0, 120.0, 0.0],
            velocity: [0.0, -0.7, 0.0],
            age: 1,
            lifetime: 10,
            size: 0.1,
            rgba: [1.0; 4],
            frame: 0,
            removed: false,
            state: [rules::pack_rgb24_f32(0x112233) as f64, 64.0, 7.0, 0.0],
        };
        provider.tick(&mut p);
        assert_eq!(p.age, 1, "blend freq 0 must not add random age offset");
        assert!(!p.removed);

        p.age = 11; // old_age = 10 >= lifetime (10) -> expired
        provider.tick(&mut p);
        assert!(p.removed);
    }

    #[test]
    fn command_handles_list_help_unknown_key_and_aliases() {
        let mod_impl = SimpleWeather::default();
        let list = mod_impl.execute_command_inner(None, CommandAction::List);
        for key in rules::CONFIG_KEYS {
            assert!(list.contains(&format!("{key}=")), "missing key {key} in list");
        }
        assert!(mod_impl
            .execute_command_inner(None, CommandAction::Help)
            .contains("/simpleweather"));
        assert!(mod_impl
            .execute_command_inner(None, CommandAction::Get("nope".into()))
            .contains("unknown key"));
        assert!(mod_impl
            .execute_command_inner(None, CommandAction::Set("rain_random".into(), "no".into()))
            .contains("rain_random=false"));
        assert!(mod_impl
            .execute_command_inner(None, CommandAction::Set("rain_random".into(), "yes".into()))
            .contains("rain_random=true"));
    }
}
