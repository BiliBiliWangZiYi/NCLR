//! MineKUmusic-rs — native Horizon (Minecraft 26.3, Rust engine) port of MineKUmusic (GPL-3.0-only).
//! Upstream: `kuxiaole / 小乐` (`https://github.com/kuxiaole/MineKUmusic`, tag `v1.9.6`);
//! lineage Sorihiko DangoMusic + Coloryr AllMusic.
//!
//! - Multi-source search / streaming / lyrics / QR login & cloud-disk support (Netease, QQ, Kugou).
//! - Full immediate-mode animated music UI (pages, jelly tabs, spring switches, player bar, Tune/EQ/Add/Quality popovers,
//!   Now Playing vinyl & karaoke page, Party page with QR/share/queue/vote, Settings with HSV color dialog, Track menu).
//! - Overlays: Dynamic Island, SongCard, song-info pill, cockpit lyrics, 3D world lyrics, acoustic reflection rays.
//! - Beat-driven entity Dance (`Dance.kt` formulas via `FrameModelPoseEdit`).
//! - Client commands `/minekumusic` (alias `/music`), hotkeys, 708-entry i18n and update checker (notify-only).

pub mod audio;
pub mod app_event;
pub mod i18n;
pub mod keys;
pub mod commands;
pub mod dance;
pub mod overlay;
pub mod update;
mod bus;
mod config;
pub mod sources;
pub mod error;
pub mod lyric;
pub mod music;
pub(crate) mod module_state;
pub(crate) mod network;
pub(crate) mod ui;
pub(crate) mod workers;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use mod_api::{
    HostBlockStates, ClientDisconnectingEvent, ClientHost, ClientPacketEvent, ClientStoppingEvent, ClientTickPreEvent, CommandEvent,
    Flow, Hooks, InputKeyEvent, KeyAction, KeyRegistration, LivingModelPosedEvent, LoopContext,
    MusicEvent, Registrar, RegistrationContext, RenderLevelStage,
    RenderLevelStageEvent, RegisterClientCommandsEvent, ScreenCharTypedPreEvent, ScreenKeyPressedPreEvent,
    ScreenMouseButtonPressedPreEvent, ScreenMouseButtonReleasedPreEvent, ScreenMouseDraggedPreEvent,
    ScreenMouseScrolledPreEvent, ScreenRenderPostEvent,
};


use crate::audio::tuning::SoundTuning;
use crate::commands::ClientCommand;
use crate::music::model::{AudioQuality, MusicSource};

pub const MOD_ID: &str = "minekumusic";
pub const KEY_OPEN_ID: &str = "open_music";
pub const KEY_OPEN_DEFAULT: &str = "key.keyboard.m";

const MAX_INBOX_DRAIN_PER_TICK: usize = 256;

struct MainState {
    config: config::runtime::ConfigController,
    music_settings: music::settings::MusicSettingsState,
    modules: module_state::ModuleRegistry,
    inbox_rx: bus::InboxReceiver<app_event::WorkerEvent>,
    inbound: network::InboundBuffer,
    sources_service: sources::service::SourceService,
    room_sampler: audio::env::RoomSampler,
    env_ctx: audio::env::ListenerEnvironment,
    tick: u64,
    translated: bool,
    server_music: network::server_music::ServerMusic,
    server_connection_present: bool,
    ui: ui::MusicUi,
    hud: overlay::HudState,
    screen_was_open: bool,
    ui_initialized_from_config: bool,
    auto_update_checked: bool,
}

struct SharedCore {
    main: Mutex<MainState>,
    pool: workers::WorkerPool<app_event::WorkerEvent>,
    inbox_tx: bus::InboxSender<app_event::WorkerEvent>,
    instance_dir: OnceLock<PathBuf>,
    playback_active: AtomicBool,
    applied_player_settings_rev: std::sync::atomic::AtomicU64,
    in_world: AtomicBool,
    player: audio::MusicPlayerHandle,
    pending_close: AtomicBool,
    pending_open: AtomicBool,
    shutdown_started: AtomicBool,
    dance: Mutex<dance::DanceState>,
    mouse_left_down: AtomicBool,
    update_result: Arc<Mutex<Option<Result<Option<update::ReleaseInfo>, String>>>>,
    update_in_flight: Arc<AtomicBool>,
}

impl SharedCore {
    fn new() -> Self {
        let (inbox_tx, inbox_rx) = bus::bounded_channel::<app_event::WorkerEvent>(1024);
        let pool = workers::WorkerPool::new("minekumusic-bg", 4, 256, inbox_tx.clone())
            .unwrap_or_else(|_| workers::WorkerPool::disabled());

        Self {
            main: Mutex::new(MainState {
                config: config::runtime::ConfigController::new(),
                music_settings: music::settings::MusicSettingsState::default(),
                modules: module_state::ModuleRegistry::new(),
                inbox_rx,
                inbound: network::InboundBuffer::new(),
                sources_service: sources::service::SourceService::new(),
                room_sampler: audio::env::RoomSampler::default(),
                env_ctx: audio::env::ListenerEnvironment::default(),
                tick: 0,
                translated: false,
                server_music: network::server_music::ServerMusic::new(),
                server_connection_present: false,
                ui: ui::MusicUi::new(MusicSource::Netease, i18n::CHINESE, 100),
                hud: overlay::HudState::default(),
                screen_was_open: false,
                ui_initialized_from_config: false,
                auto_update_checked: false,
            }),
            pool,
            inbox_tx,
            instance_dir: OnceLock::new(),
            playback_active: AtomicBool::new(false),
            applied_player_settings_rev: std::sync::atomic::AtomicU64::new(0),
            in_world: AtomicBool::new(false),
            player: audio::MusicPlayerHandle::new_default(),
            pending_close: AtomicBool::new(false),
            pending_open: AtomicBool::new(false),
            shutdown_started: AtomicBool::new(false),
            dance: Mutex::new(dance::DanceState::new()),
            mouse_left_down: AtomicBool::new(false),
            update_result: Arc::new(Mutex::new(None)),
            update_in_flight: Arc::new(AtomicBool::new(false)),
        }
    }

    fn lock_main(&self) -> MutexGuard<'_, MainState> {
        self.main.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn ensure_store_from_instance(&self, instance_dir: PathBuf) {
        let dir = self.instance_dir.get_or_init(|| instance_dir);
        let music_data = dir.join("music_data");
        sources::credential::CredentialStore::set_user_dir_override(music_data.clone());
        let accounts = sources::accounts::global_accounts();
        accounts.set_dir(music_data);
        {
            let mut guard = self.lock_main();
            guard.server_music.set_settings_file(dir.join("server-music.properties"));
            guard.sources_service.warm_account_cache(&self.pool, &self.inbox_tx);
            let store = config::store::ConfigStore::new(dir);
            guard.config.attach_store(store);
        }
        // SoundTuning JSON load off the main thread (reads sound_tuning.json).
        let tune_dir = dir.clone();
        let _ = self.pool.submit(move |_ctx| {
            SoundTuning::global().set_path(&tune_dir);
            Ok(())
        });
    }
}

impl Default for MineKumusicMod {
    fn default() -> Self {
        Self::new()
    }
}

pub struct MineKumusicMod {
    core: Arc<SharedCore>,
}

impl MineKumusicMod {
    pub fn new() -> Self {
        Self {
            core: Arc::new(SharedCore::new()),
        }
    }

    fn apply_translations(&self, host: &dyn ClientHost) {
        let en = vec![
            ("key.minekumusic.open".to_owned(), "Open MineKUmusic".to_owned()),
            ("key.minekumusic.category".to_owned(), "MineKUmusic".to_owned()),
        ];
        let zh = vec![
            ("key.minekumusic.open".to_owned(), "打开 MineKUmusic 音乐界面".to_owned()),
            ("key.minekumusic.category".to_owned(), "MineKUmusic".to_owned()),
        ];
        let entries: Vec<(String, String)> = en.into_iter().chain(i18n::vanilla_key_entries(i18n::ENGLISH)).collect();
        let zh_all: Vec<(String, String)> = zh.into_iter().chain(i18n::vanilla_key_entries(i18n::CHINESE)).collect();
        let ok_en = host.set_translations("en_us", &entries).is_some();
        let ok_zh = host.set_translations("zh_cn", &zh_all).is_some();
        if ok_en && ok_zh {
            self.core.lock_main().translated = true;
        }
    }

    fn current_open_binding(&self, host: &dyn ClientHost) -> (String, u32) {
        if let Some(bind) = host
            .all_keybinds()
            .into_iter()
            .find(|k| k.owner == MOD_ID && k.id == KEY_OPEN_ID)
        {
            return (bind.key, bind.modifiers);
        }
        (KEY_OPEN_DEFAULT.to_owned(), 0)
    }

    fn is_our_screen(&self, host: &dyn ClientHost) -> bool {
        host.mod_screen() == Some(MOD_ID)
    }

    fn trigger_update_check(&self) {
        if self.core.update_in_flight.swap(true, Ordering::AcqRel) {
            return;
        }
        let out_slot = Arc::clone(&self.core.update_result);
        let done_flag = Arc::clone(&self.core.update_in_flight);
        let current = env!("CARGO_PKG_VERSION").to_owned();
        let submit = self.core.pool.submit(move |_ctx| {
            let r = update::fetch_newer_release(&current, 10);
            *out_slot.lock().unwrap_or_else(PoisonError::into_inner) = Some(r);
            done_flag.store(false, Ordering::Release);
            Ok(())
        });
        if submit.is_err() {
            self.core.update_in_flight.store(false, Ordering::Release);
        }
    }

    fn handle_tick(&self, host: &mut dyn ClientHost) {
        let need_tr = self.core.lock_main().translated == false;
        if need_tr {
            self.apply_translations(host);
        }
        let tick = { let mut g = self.core.lock_main(); g.tick = g.tick.saturating_add(1); g.tick };
        let now_ms = network::protocol::monotonic_ms();
        let screen_open_now = host.mod_screen().is_some();
        if !screen_open_now {
            self.core.pending_close.store(false, Ordering::Relaxed);
        }

        let mut trigger_auto_update = false;
        {
            let mut guard = self.core.lock_main();
            let MainState {
                config, music_settings, modules, inbox_rx, sources_service, ui,
                server_music, ui_initialized_from_config, screen_was_open, auto_update_checked, ..
            } = &mut *guard;
            let pool = &self.core.pool;
            let inbox_tx = &self.core.inbox_tx;
            let mut events = Vec::new();
            inbox_rx.drain(MAX_INBOX_DRAIN_PER_TICK, |ev| events.push(ev));
            for ev in events {
                match ev {
                    app_event::WorkerEvent::Source(sev) => sources_service.handle_event(*sev),
                    other => config.handle_event(other, tick, pool, inbox_tx, modules),
                }
            }
            config.on_tick(tick, pool, inbox_tx, modules);
            music_settings.sync_from_tree(config.tree());
            let _ = modules.drain_transitions();

            if !*ui_initialized_from_config {
                *ui_initialized_from_config = true;
                let src = MusicSource::from_ordinal(config.tree().get_int("NeteaseMusic", "musicSource").unwrap_or(0));
                let lang = i18n::default_language(host.client_session().client_language().as_deref());
                let font_size = config.tree().get_int("NeteaseMusic", "fontSize").unwrap_or(100);
                ui.library.sync_source(src);
                ui.library.source = src;
                ui.lang = lang;
                ui.font_scale = (font_size as f32 / 100.0).clamp(0.8, 1.2);
            }
            if screen_open_now && !*screen_was_open {
                    let deps = ui::context::UiDeps {
                    config, server: server_music, sources: sources_service, modules, tick,
                    player: &self.core.player, pool, inbox_tx, now_ms,
                };
                ui.on_open(now_ms, &deps);
            }
            *screen_was_open = screen_open_now;
            let speed_locked = server_music.joined || config.tree().get_bool("NeteaseMusic", "speedLocked").unwrap_or(false);
            self.core.player.set_speed_locked(speed_locked);

            {
                let mut deps = ui::context::UiDeps {
                    config, server: server_music, sources: sources_service, modules, tick,
                    player: &self.core.player, pool, inbox_tx, now_ms,
                };
                ui.tick_main(host, &mut deps);
            }

            if !*auto_update_checked && tick >= 200 {
                *auto_update_checked = true;
                if config.tree().get_bool("NeteaseMusic", "checkUpdates").unwrap_or(true) {
                    trigger_auto_update = true;
                }
            }
        }

        // Poll completed background update check (stored in a mutex slot by trigger_update_check).
        let finished = self.core.update_result.lock().ok().and_then(|mut g| g.take());
        if let Some(res) = finished {
            let text = match &res {
                Ok(Some(rel)) => format!("New version available: {}", rel.version),
                Ok(None) => format!("MineKUmusic-rs {} (up to date)", env!("CARGO_PKG_VERSION")),
                Err(e) => format!("Update check failed: {e}"),
            };
            let mut guard = self.core.lock_main();
            let mut notify = true;
            if let Ok(Some(rel)) = &res {
                if guard.hud.notified_update_version == rel.version {
                    notify = false;
                }
                guard.hud.notified_update_version = rel.version.clone();
            }
            guard.ui.update_status = text.clone();
            drop(guard);
            if notify {
                let _ = host.add_toast({
                    let mut t = mod_api::ModToast::new(mod_api::Text::literal("MineKUmusic"));
                    t.description = Some(mod_api::Text::literal(text));
                    t.display_time = Some(4000);
                    t.token = Some("minekumusic:update".to_owned());
                    t
                });
            }
        }

        let manual_pending = {
            let guard = self.core.lock_main();
            guard.ui.update_status == "Checking GitHub releases..."
        };
        if trigger_auto_update || manual_pending {
            self.trigger_update_check();
        }

        self.service_player_main_thread(host);
        self.service_server_music_main_thread(host);
    }

    fn service_server_music_main_thread(&self, host: &dyn ClientHost) {
        let in_world = self.core.in_world.load(Ordering::Acquire);
        let (server_present, can_send) = if in_world {
            let session_ok = host.client_session().client_server().is_some();
            // Horizon's WASM ABI has no channel-negotiation query. Do not claim the
            // server-music channel is ready or send frames that were never negotiated.
            (session_ok, false)
        } else {
            (false, false)
        };
        let chan = mod_api::PayloadId(network::MUSIC_CHANNEL.to_owned());
        let outbound: Vec<Vec<u8>>;
        {
            let mut guard = self.core.lock_main();
            if server_present {
                if !guard.server_connection_present {
                    guard.server_music.connection_opened();
                    guard.server_connection_present = true;
                }
                let ready = guard.server_music.transport_ready();
                if can_send && !ready {
                    guard.server_music.play_ready(network::protocol::monotonic_ms());
                } else if !can_send && ready {
                    guard.server_music.configuration_phase();
                }
                for _ in 0..64 {
                    let Some(frame) = guard.inbound.pop(network::MUSIC_CHANNEL) else { break };
                    guard.server_music.receive(&frame, &self.core.player);
                }
                guard.server_music.tick(&self.core.player);
            } else if guard.server_connection_present || guard.server_music.connected || guard.server_music.joined {
                guard.server_music.disconnected(&self.core.player);
                guard.server_connection_present = false;
            }
            if guard.server_music.consume_menu_request(network::protocol::monotonic_ms()) {
                self.core.pending_open.store(true, Ordering::Release);
            }
            if let Some((path, content)) = guard.server_music.take_settings_write() {
                let (pool_path, pool_content) = (path.clone(), content.clone());
                let submit_res = self.core.pool.submit(move |_ctx| {
                    if let Some(parent) = pool_path.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    let tmp = pool_path.with_extension("properties.tmp");
                    std::fs::write(&tmp, &pool_content)?;
                    std::fs::rename(&tmp, &pool_path)?;
                    Ok(())
                });
                if submit_res.is_err() {
                    let _ = std::thread::Builder::new()
                        .name("minekumusic-settings".to_owned())
                        .spawn(move || {
                            if let Some(parent) = path.parent() {
                                let _ = std::fs::create_dir_all(parent);
                            }
                            let tmp = path.with_extension("properties.tmp");
                            if std::fs::write(&tmp, &content).is_ok() {
                                let _ = std::fs::rename(&tmp, &path);
                            }
                        });
                }
            }
            outbound = guard.server_music.drain_outbox(64);
        }
        for frame in outbound {
            if host.queue_payload_to_server(&chan, mod_api::PayloadBytes(frame)).is_err() {
                break;
            }
        }
    }

    fn service_player_main_thread(&self, host: &mut dyn ClientHost) {
        self.core.player.service_main_thread(host);
        let (snap_opt, rev) = {
            let guard = self.core.lock_main();
            (guard.music_settings.snapshot.clone(), guard.music_settings.revision)
        };
        if rev != 0 && rev != self.core.applied_player_settings_rev.load(Ordering::Acquire) {
            if let Some(snap) = snap_opt.as_ref() {
                self.core.player.set_volume(snap.volume);
                self.core.player.set_shuffle(snap.shuffle);
                self.core.player.set_repeat_one(snap.repeat_one);
                self.core.player.set_normalize(snap.normalize);
                self.core.player.set_default_quality(snap.audio_quality);
            }
            self.core.applied_player_settings_rev.store(rev, Ordering::Release);
        }

        let psnap = self.core.player.snapshot();
        self.core.playback_active.store(psnap.state == audio::PlayState::Playing, Ordering::Release);

        let env_enabled = snap_opt.as_ref().map(|s| s.env_audio).unwrap_or(true) && psnap.state == audio::PlayState::Playing;
        let mut room_for_targets = None;
        if env_enabled && self.core.in_world.load(Ordering::Acquire) {
            if let Some(level) = host.client_session().client_level() {
                if let Some(cam) = host.camera() {
                    let pos_i = [cam.position[0].floor() as i32, cam.position[1].floor() as i32, cam.position[2].floor() as i32];
                    let sky = level.can_see_sky(host, pos_i).unwrap_or(true);
                    let rain = if level.is_raining_at(host, pos_i).unwrap_or(false) { 1.0 } else { 0.0 };
                    self.core.lock_main().env_ctx = audio::env::ListenerEnvironment {
                        underwater: false,
                        sky_visible: sky,
                        enclosure: 0.0,
                        rain,
                    };
                    let mut guard = self.core.lock_main();
                    let tick_now = guard.tick;
                    guard.room_sampler.update(true, cam.position, cam.yaw as f32, tick_now, &|bx, by, bz| {
                        let Some(st) = level.block_state(host, [bx, by, bz]) else { return 0.1 };
                        let bs = host.block_states();
                        let air = bs.is_air(st).unwrap_or(false);
                        let repl = bs.replaceable(st).unwrap_or(false);
                        let non_solid = match bs.collision(st) {
                            Some(mod_api::StateCollision::Fixed(v)) | Some(mod_api::StateCollision::Contextual(v)) => v.is_empty(),
                            _ => true,
                        };
                        if air || repl {
                            return -1.0;
                        }
                        let (step_id, break_id) = bs
                            .sound(st)
                            .map(|bs| (bs.step.to_string(), bs.break_sound.to_string()))
                            .unwrap_or_default();
                        audio::env::absorption_for_block(&step_id, &break_id, non_solid, air)
                    });
                    room_for_targets = guard.room_sampler.room;
                }
            }
        } else {
            self.core.lock_main().room_sampler.clear();
        }
        let env_ctx = self.core.lock_main().env_ctx;
        let targets = audio::env::compute_targets(env_enabled, true, 1.0, Some(&env_ctx), room_for_targets.as_ref());
        self.core.player.set_env_targets(targets);
    }

    fn handle_input_key(&self, host: &mut dyn ClientHost, event: &InputKeyEvent<'_>) {
        // Dance tap button tracking (left mouse button)
        if event.key == "key.mouse.left" {
            let down = matches!(event.action, KeyAction::Press | KeyAction::Repeat);
            let prev = self.core.mouse_left_down.swap(down, Ordering::AcqRel);
            let in_game = host.current_screen().is_none() && host.mod_screen().is_none();
            let pos = self.core.player.position_ms();
            let playing = self.core.player.snapshot().state == audio::PlayState::Playing;
            let mut d = self.core.dance.lock().unwrap_or_else(PoisonError::into_inner);
            d.tap_tick(down, in_game, playing, pos, network::protocol::monotonic_ms());
            if !d.enabled && prev {
                self.core.mouse_left_down.store(false, Ordering::Release);
            }
            return;
        }

        if !matches!(event.action, KeyAction::Press) {
            return;
        }

        let tree = {
            let guard = self.core.lock_main();
            guard.config.tree().clone()
        };
        let lwjgl_code = {
            let c = keys::from_glfw(event.raw_code as i32);
            if c != 0 { c } else { keys::from_minecraft_key(event.key, event.raw_code) }
        };
        let custom_open = tree.get_int("NeteaseMusic", "openKey").unwrap_or(50);
        let (bound_key, bound_mods) = self.current_open_binding(host);
        let vanilla_match = event.key == bound_key.as_str() && (bound_mods == 0 || (event.modifiers & 0x07) == (bound_mods & 0x07));

        if self.is_our_screen(host) {
            // Close screen via custom open key (when not typing in text field)
            if custom_open > 0 && lwjgl_code == custom_open {
                let close = {
                    let mut guard = self.core.lock_main();
                    let now_ms = network::protocol::monotonic_ms();
                    guard.ui.request_close(now_ms);
                    true
                };
                if close { return; }
            }
            return;
        }

        if !(host.current_screen().is_none() && host.mod_screen().is_none()) {
            return;
        }

        // In-game hotkeys
        if vanilla_match || (custom_open > 0 && lwjgl_code == custom_open) {
            let _ = host.mod_screen_open(MOD_ID);
            return;
        }

        let k = |name: &str| tree.get_int("NeteaseMusic", name).unwrap_or(0);
        if lwjgl_code != 0 && lwjgl_code == k("keyPause") {
            let mut guard = self.core.lock_main();
            let _now_ms = network::protocol::monotonic_ms();
            guard.server_music.toggle_pause(&self.core.player);
        } else if lwjgl_code != 0 && lwjgl_code == k("keyPrev") {
            if !self.core.lock_main().server_music.joined {
                self.core.player.prev();
            }
        } else if lwjgl_code != 0 && lwjgl_code == k("keyNext") {
            let mut guard = self.core.lock_main();
            if !guard.server_music.next(network::protocol::monotonic_ms()) {
                drop(guard);
                self.core.player.next();
            }
        } else if lwjgl_code != 0 && (lwjgl_code == k("keyVolUp") || lwjgl_code == k("keyVolDown")) {
            let cur = tree.get_float("NeteaseMusic", "volume").unwrap_or(0.2);
            let v = (cur + if lwjgl_code == k("keyVolUp") { 0.05 } else { -0.05 }).clamp(0.0, 1.0);
            self.core.player.set_volume(v);
            {
                let mut guard = self.core.lock_main();
                let tick = guard.tick;
                guard.config.set_setting_value("NeteaseMusic", "volume", &serde_json::json!(v), tick);
            }
            let mut toast = mod_api::ModToast::new(mod_api::Text::literal(format!("Volume: {}%", (v * 100.0).round() as i32)));
            toast.display_time = Some(1200);
            toast.token = Some("minekumusic:volume".to_owned());
            host.add_toast(toast);
        } else if lwjgl_code != 0 && lwjgl_code == k("keyLyrics") {
            let mut guard = self.core.lock_main();
            let tick = guard.tick;
            let next = !guard.config.tree().get_bool("Lyrics", "worldMode").unwrap_or(true);
            guard.config.set_setting_value("Lyrics", "worldMode", &serde_json::Value::Bool(next), tick);
        }
    }

    fn execute_client_command(&self, cmd: ClientCommand, _host: &mut dyn ClientHost) -> Vec<String> {
        let now_ms = network::protocol::monotonic_ms();
        match cmd {
            ClientCommand::Help(topic) => commands::help_lines(topic.as_deref()),
            ClientCommand::Open => {
                self.core.pending_open.store(true, Ordering::Release);
                vec!["Opening MineKUmusic...".to_owned()]
            }
            ClientCommand::Join => {
                let mut g = self.core.lock_main();
                if g.server_music.available {
                    if !g.server_music.joined { g.server_music.join(now_ms); }
                    vec!["Joining server music channel...".to_owned()]
                } else {
                    vec!["Server does not have a music plugin channel attached".to_owned()]
                }
            }
            ClientCommand::Leave => {
                let mut g = self.core.lock_main();
                g.server_music.leave(now_ms, &self.core.player);
                vec!["Left server music party".to_owned()]
            }
            ClientCommand::Queue(p) => {
                let mut g = self.core.lock_main();
                if !g.server_music.joined {
                    return vec!["Not in party — use /minekumusic join first".to_owned()];
                }
                g.server_music.request_queue(p, now_ms);
                vec![format!("Requested queue page {} (open /minekumusic Party tab to view)", p + 1)]
            }
            ClientCommand::History(p) => {
                let mut g = self.core.lock_main();
                g.server_music.request_history(p, now_ms);
                vec![format!("Requested history page {} (Party -> History tab)", p + 1)]
            }
            ClientCommand::SearchPage(p) => {
                let mut g = self.core.lock_main();
                g.server_music.search_page(p, now_ms);
                vec![format!("Requested search page {}", p + 1)]
            }
            ClientCommand::Search(q) => {
                let mut g = self.core.lock_main();
                if g.server_music.available {
                    g.server_music.search(&q, 0, now_ms);
                    vec![format!("Searching party tracks for '{q}' — open /minekumusic Party tab to view results")]
                } else {
                    g.ui.library.do_search(&q, &self.core.pool);
                    self.core.pending_open.store(true, Ordering::Release);
                    vec![format!("Searching library for '{q}'")]
                }
            }
            ClientCommand::Request(q) => {
                let mut g = self.core.lock_main();
                if !g.server_music.available {
                    return vec!["No server music channel available".to_owned()];
                }
                if let Some(mt) = g.server_music.search_results.iter().find(|t| t.name.contains(&q)).cloned() {
                    g.server_music.request_message_track(&mt, now_ms);
                    return vec![format!("Requested '{}'", mt.name)];
                }
                g.server_music.search(&q, 0, now_ms);
                vec![format!("Searching '{q}' on server; results open in Party tab — run /minekumusic request {q} again after results load to request top match")]
            }
            ClientCommand::Withdraw(id) => {
                let mut g = self.core.lock_main();
                g.server_music.withdraw(&id, now_ms);
                vec![format!("Withdraw requested for entry {id}")]
            }
            ClientCommand::Vote => {
                let mut g = self.core.lock_main();
                if !g.server_music.joined { return vec!["Not in party — /minekumusic join first".to_owned()]; }
                g.server_music.vote(now_ms);
                vec!["Vote cast".to_owned()]
            }
            ClientCommand::PauseToggle => {
                let mut g = self.core.lock_main();
                g.server_music.toggle_pause(&self.core.player);
                vec!["Toggled pause".to_owned()]
            }
            ClientCommand::Resume => {
                let mut g = self.core.lock_main();
                if g.server_music.channel_paused() || self.core.player.snapshot().state == audio::PlayState::Paused {
                    g.server_music.toggle_pause(&self.core.player);
                }
                vec!["Resumed".to_owned()]
            }
            ClientCommand::Skip | ClientCommand::Next => {
                let mut g = self.core.lock_main();
                let now = now_ms;
                if !g.server_music.next(now) {
                    drop(g);
                    self.core.player.next();
                    vec!["Next track".to_owned()]
                } else {
                    vec!["Skip vote / next sent to server".to_owned()]
                }
            }
            ClientCommand::Prev => {
                if !self.core.lock_main().server_music.joined {
                    self.core.player.prev();
                    vec!["Previous track".to_owned()]
                } else {
                    vec!["Previous is not available while in server party".to_owned()]
                }
            }
            ClientCommand::Volume(v) => {
                let vf = v as f32 / 100.0;
                self.core.player.set_volume(vf);
                let mut g = self.core.lock_main();
                let tick = g.tick;
                g.config.set_setting_value("NeteaseMusic", "volume", &serde_json::json!(vf), tick);
                vec![format!("Volume set to {v}%")]
            }
            ClientCommand::LyricsToggle => {
                let mut g = self.core.lock_main();
                let tick = g.tick;
                let next = !g.config.tree().get_bool("Lyrics", "worldMode").unwrap_or(true);
                g.config.set_setting_value("Lyrics", "worldMode", &serde_json::Value::Bool(next), tick);
                vec![format!("3D world lyrics: {}", if next { "ON" } else { "OFF" })]
            }
            ClientCommand::Quality(q) => {
                let aq = AudioQuality::from_ordinal(q);
                self.core.player.set_default_quality(aq);
                let mut g = self.core.lock_main();
                let tick = g.tick;
                g.config.set_setting_value("NeteaseMusic", "audioQuality", &serde_json::json!(q), tick);
                vec![format!("Preferred quality: {}", aq.label())]
            }
            ClientCommand::Login(src) => {
                let s = MusicSource::from_key(&src).unwrap_or_else(|| match src.to_ascii_lowercase().as_str() {
                    "qq" => MusicSource::Qq,
                    "kugou" => MusicSource::Kugou,
                    _ => MusicSource::Netease,
                });
                {
                    let mut g = self.core.lock_main();
                    let now = network::protocol::monotonic_ms();
                    let MainState { ui, config, server_music, sources_service, modules, tick, .. } = &mut *g;
                    ui.login_visible = true;
                    ui.login_source_tab = s;
                    let lang = ui.lang;
                    let mut deps = ui::context::UiDeps {
                        config, server: server_music, sources: sources_service, modules, tick: *tick,
                        player: &self.core.player, pool: &self.core.pool, inbox_tx: &self.core.inbox_tx, now_ms: now,
                    };
                    let mut clip: Option<String> = None;
                    let mut env = deps.env(&mut clip, lang);
                    ui.start_qr_for_source(s, &mut env);
                }
                self.core.pending_open.store(true, Ordering::Release);
                vec![format!("Opening {} QR login", s.label())]
            }
        }
    }

}

fn instance_directory_to_path(dir: &mod_api::InstanceDirectory) -> Option<PathBuf> {
    match dir {
        #[cfg(unix)]
        mod_api::InstanceDirectory::Unix(bytes) => {
            use std::os::unix::ffi::OsStringExt;
            Some(PathBuf::from(std::ffi::OsString::from_vec(bytes.clone())))
        }
        #[cfg(windows)]
        mod_api::InstanceDirectory::Windows(units) => {
            use std::os::windows::ffi::OsStringExt;
            Some(PathBuf::from(std::ffi::OsString::from_wide(units)))
        }
        _ => None,
    }
}

#[mod_api::horizon_mod]
impl Hooks for MineKumusicMod {
    fn register(&self, r: &mut dyn Registrar, cx: &RegistrationContext) {
        r.register_key_mapping(
            KeyRegistration::new(KEY_OPEN_ID, KEY_OPEN_DEFAULT)
                .label("key.minekumusic.open")
                .category("key.minekumusic.category"),
        );
        network::register_payload_channels(r);

        if let Ok(dir) = cx.instance_dir() {
            if let Some(path) = instance_directory_to_path(dir) {
                self.core.ensure_store_from_instance(path);
            }
        }
    }

    fn register_client_commands(&self, _host: &mut dyn ClientHost, event: &mut RegisterClientCommandsEvent<'_>) {
        event.commands.extend(commands::client_command_specs());
    }

    fn command(&self, host: &mut dyn ClientHost, event: &mut CommandEvent<'_>) -> Flow {
        match commands::parse_line(event.command) {
            Some(Ok(cmd)) => {
                let lines = self.execute_client_command(cmd, host);
                for l in lines {
                    let _ = host.chat_line(commands::line_text(&l));
                }
                Flow::Cancel
            }
            Some(Err(err)) => {
                let _ = host.chat_line(commands::line_text(&err));
                Flow::Cancel
            }
            None => Flow::Continue,
        }
    }

    fn client_tick_pre(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPreEvent) {
        #[cfg(target_arch = "wasm32")]
        network::protocol::sync_wasm_monotonic(host.millis());
        self.handle_tick(host);
    }

    fn client_packet(&self, _host: &mut dyn ClientHost, event: &mut ClientPacketEvent<'_>) {
        if let Some(payload) = event.packet.custom_payload.as_ref() {
            if network::InboundBuffer::is_tracked_channel(payload.channel.as_str()) {
                let bytes = payload.data.clone();
                let channel = payload.channel.as_str();
                self.core.lock_main().inbound.push(channel, bytes);
            }
        }
    }

    fn client_level_load(&self, _host: &mut dyn ClientHost, _event: &mut mod_api::ClientLevelLoadEvent<'_>) {
        self.core.in_world.store(true, Ordering::Release);
    }

    fn client_level_unload(&self, _host: &mut dyn ClientHost, _event: &mut mod_api::ClientLevelUnloadEvent<'_>) {
        self.core.in_world.store(false, Ordering::Release);
        let mut guard = self.core.lock_main();
        guard.room_sampler.clear();
        guard.server_music.disconnected(&self.core.player);
        guard.server_connection_present = false;
    }

    fn client_disconnecting(&self, _host: &dyn ClientHost, _event: &mut ClientDisconnectingEvent) {
        let mut guard = self.core.lock_main();
        guard.server_music.disconnected(&self.core.player);
        guard.server_connection_present = false;
    }

    fn client_stopping(&self, _host: &mut dyn ClientHost, _event: &mut ClientStoppingEvent) {
        if !self.core.shutdown_started.swap(true, Ordering::AcqRel) {
            {
                let mut guard = self.core.lock_main();
                guard.server_music.disconnected(&self.core.player);
                self.core.player.stop();
                guard.sources_service.shutdown();
                guard.config.flush_on_exit();
                let _ = SoundTuning::global().save_now();
            }
            self.core.player.shutdown();
            self.core.pool.shutdown();
        }
    }

    fn input_key(&self, host: &mut dyn ClientHost, event: &mut InputKeyEvent<'_>) {
        self.handle_input_key(host, event);
    }

    fn music(&self, _host: &dyn ClientHost, event: &mut MusicEvent<'_>) {
        if self.core.playback_active.load(Ordering::Acquire) {
            event.volume = 0.0;
        }
    }

    fn gui_render_post(&self, host: &dyn ClientHost, event: &mut mod_api::GuiRenderPostEvent<'_>) {
        if event.gui_hidden || !self.core.in_world.load(Ordering::Acquire) {
            return;
        }
        if host.current_screen().is_some() || host.mod_screen().is_some() {
            return;
        }
        let now_ms = network::protocol::monotonic_ms();
        let snap = self.core.player.snapshot();
        let pos_ms = self.core.player.position_ms();
        let dur_ms = self.core.player.duration_ms();
        let playing = snap.state == audio::PlayState::Playing;
        let spectrum = if playing { self.core.player.spectrum_at(pos_ms) } else { None };

        let mut guard = self.core.lock_main();
        let MainState { ui, hud, config, modules, sources_service, .. } = &mut *guard;
        let lyrics = snap.current.as_ref().and_then(|t| sources_service.cached_lyrics(t)).and_then(|r| r.as_ref().ok().and_then(|o| o.as_ref()));
        let lang = ui.lang_override.unwrap_or(ui.lang);
        overlay::render_hud(
            hud,
            &mut *event.batch,
            config.tree(),
            modules,
            &mut ui.covers,
            &self.core.pool,
            snap.current.as_ref(),
            playing,
            pos_ms,
            dur_ms,
            spectrum,
            lyrics,
            lang,
            now_ms,
        );
    }

    fn render_level_stage(&self, host: &dyn ClientHost, event: &mut RenderLevelStageEvent<'_>) {
        if event.stage != RenderLevelStage::AfterLevel || !self.core.in_world.load(Ordering::Acquire) {
            return;
        }
        let guard = self.core.lock_main();
        let snap = self.core.player.snapshot();
        let pos_ms = self.core.player.position_ms();
        let playing = snap.state == audio::PlayState::Playing;
        let lyrics = snap.current.as_ref().and_then(|t| guard.sources_service.cached_lyrics(t)).and_then(|r| r.as_ref().ok().and_then(|o| o.as_ref()));
        overlay::render_world_lyrics(
            host,
            &mut *event.draw,
            guard.config.tree(),
            &guard.modules,
            snap.current.as_ref(),
            playing,
            pos_ms,
            lyrics,
            (guard.ui.accent.color, guard.ui.accent.second),
            event.view.game_time,
        );
        overlay::render_acoustic_rays(guard.config.tree(), &guard.room_sampler.debug_rays, &mut *event.draw);
    }

    fn living_model_posed(&self, _context: &dyn LoopContext, event: &mut LivingModelPosedEvent<'_>) {
        if !event.layer.ends_with("#main") {
            return;
        }
        if let Some(living) = event.entity.living.as_ref() {
            if living.death_time > 0.0 {
                return;
            }
        } else {
            return;
        }
        let playing = self.core.player.snapshot().state == audio::PlayState::Playing;
        let pos_ms = self.core.player.position_ms();
        let beats: Vec<(f64, f32)> = self.core.player.beat_snapshot().into_iter().map(|b| (b.time_ms as f64, b.strength)).collect();
        let mut d = self.core.dance.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(pose) = d.compute(network::protocol::monotonic_ms(), playing, pos_ms, Some("world"), &beats) {
            dance::apply_to_model(event.model, pose);
        }
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        if !self.is_our_screen(host) {
            return;
        }
        let now_ms = network::protocol::monotonic_ms();
        let mut guard = self.core.lock_main();
        let pool = &self.core.pool;
        let mouse = event.screen.mouse;
        let MainState { ui, config, modules, sources_service, server_music, .. } = &mut *guard;
        ui.render_screen(
            &mut *event.draw,
            mouse,
            now_ms,
            config.tree(),
            modules,
            sources_service,
            server_music,
            &self.core.player,
            pool,
            String::new(),
        );
    }

    fn screen_mouse_button_pressed_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        if !self.is_our_screen(host) {
            return Flow::Continue;
        }
        let mut guard = self.core.lock_main();
        let now_ms = network::protocol::monotonic_ms();
        let MainState { ui, config, server_music, sources_service, modules, tick, .. } = &mut *guard;
        let mut deps = ui::context::UiDeps { config, server: server_music, sources: sources_service, modules, tick: *tick, player: &self.core.player, pool: &self.core.pool, inbox_tx: &self.core.inbox_tx, now_ms };
        ui.mouse_pressed(host, event.button, event.screen.mouse, &mut deps);
        Flow::Cancel
    }

    fn screen_mouse_button_released_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
        if !self.is_our_screen(host) {
            return Flow::Continue;
        }
        let mut guard = self.core.lock_main();
        let now_ms = network::protocol::monotonic_ms();
        let MainState { ui, config, server_music, sources_service, modules, tick, .. } = &mut *guard;
        let mut deps = ui::context::UiDeps { config, server: server_music, sources: sources_service, modules, tick: *tick, player: &self.core.player, pool: &self.core.pool, inbox_tx: &self.core.inbox_tx, now_ms };
        ui.mouse_released(event.button, &mut deps);
        Flow::Cancel
    }

    fn screen_mouse_dragged_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseDraggedPreEvent<'_>) -> Flow {
        if !self.is_our_screen(host) {
            return Flow::Continue;
        }
        let mut guard = self.core.lock_main();
        let now_ms = network::protocol::monotonic_ms();
        let MainState { ui, config, server_music, sources_service, modules, tick, .. } = &mut *guard;
        let mut deps = ui::context::UiDeps { config, server: server_music, sources: sources_service, modules, tick: *tick, player: &self.core.player, pool: &self.core.pool, inbox_tx: &self.core.inbox_tx, now_ms };
        ui.mouse_dragged(event.screen.mouse, &mut deps);
        Flow::Cancel
    }

    fn screen_mouse_scrolled_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseScrolledPreEvent<'_>) -> Flow {
        if !self.is_our_screen(host) {
            return Flow::Continue;
        }
        let mut guard = self.core.lock_main();
        let now_ms = network::protocol::monotonic_ms();
        let MainState { ui, config, server_music, sources_service, modules, tick, .. } = &mut *guard;
        let mut deps = ui::context::UiDeps { config, server: server_music, sources: sources_service, modules, tick: *tick, player: &self.core.player, pool: &self.core.pool, inbox_tx: &self.core.inbox_tx, now_ms };
        ui.mouse_scrolled(event.scroll[1] as f32, event.screen.mouse, &mut deps);
        Flow::Cancel
    }

    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, event: &mut ScreenKeyPressedPreEvent<'_>) -> Flow {
        if !self.is_our_screen(host) {
            return Flow::Continue;
        }
        let mut guard = self.core.lock_main();
        let now_ms = network::protocol::monotonic_ms();
        let MainState { ui, config, server_music, sources_service, modules, tick, .. } = &mut *guard;
        let mut deps = ui::context::UiDeps { config, server: server_music, sources: sources_service, modules, tick: *tick, player: &self.core.player, pool: &self.core.pool, inbox_tx: &self.core.inbox_tx, now_ms };
        let handled = ui.key_pressed(host, event.key, raw_key_code_from_name(event.key), event.modifiers, event.repeat, &mut deps);
        if handled { Flow::Cancel } else { Flow::Continue }
    }

    fn screen_char_typed_pre(&self, host: &dyn ClientHost, event: &mut ScreenCharTypedPreEvent<'_>) -> Flow {
        if !self.is_our_screen(host) {
            return Flow::Continue;
        }
        let mut guard = self.core.lock_main();
        if guard.ui.char_typed(event.c) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }
}

fn raw_key_code_from_name(name: &str) -> u32 {
    // Map common LWJGL3 key names back to GLFW key codes for keys::from_glfw
    if let Some(rest) = name.strip_prefix("key.keyboard.") {
        if rest.len() == 1 {
            let c = rest.chars().next().unwrap_or('a').to_ascii_uppercase();
            if c.is_ascii_alphabetic() {
                return c as u32;
            }
            if c.is_ascii_digit() {
                return c as u32;
            }
        }
        return match rest {
            "space" => 32, "enter" => 257, "escape" => 256, "backspace" => 259,
            "left" => 263, "right" => 262, "up" => 265, "down" => 264,
            "left_control" | "right_control" => 341,
            _ => 0,
        };
    }
    0
}
