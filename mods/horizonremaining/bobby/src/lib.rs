//! Unofficial Horizon port of Bobby 5.2.17 (LGPL-3.0-or-later),
//! https://github.com/Johni0702/bobby
//!
//! | Java | here |
//! |---|---|
//! | `Bobby`, `BobbyConfig` | this file, `config.rs` |
//! | `BobbyConfigScreenFactory`, `ModMenuPlugin` | `config_screen.rs`, `mixins/*_config_screen.rs` |
//! | `FakeChunkManager`, `FakeChunkStorage`, `ChunkSerializer`, `FakeChunk` | `manager.rs`, `tracker.rs`, `game.rs` |
//! | `LastAccessFile`, `util/FileSystemUtils`, `cleanupOldWorlds` | `storage.rs` |
//! | `mixin/ClientChunkCacheMixin` | `mixins/bobby_forgetting.rs`, `bobby_arriving.rs` |
//! | `mixin/OptionsMixin` | `mixins/bobby_distance_*.rs` |
//! | `mixin/IntegratedServerMixin` | `mixins/bobby_server_distance.rs` |
//! | `commands/UpgradeCommand` and the `worlds` commands | this file, `game.rs` |

pub mod config;
mod config_screen;
pub mod manager;
pub mod storage;
pub mod tracker;
pub mod worlds;

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Instant;

use mod_api::*;

pub const MODID: &str = "bobby";
const CONFIG_FILE: &str = "bobby.conf";

static LOADED: AtomicBool = AtomicBool::new(false);
static IN_LEVEL: AtomicBool = AtomicBool::new(false);
static RELOAD: AtomicBool = AtomicBool::new(false);
static UPGRADE: AtomicBool = AtomicBool::new(false);
/// The level's manager runs Dynamic World Management.
static WORLDS: AtomicBool = AtomicBool::new(false);
static COMMANDS: Mutex<Vec<WorldsCommand>> = Mutex::new(Vec::new());

/// `/bobby worlds ...`, for the level's `Worlds` on the next frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WorldsCommand {
    Info(bool),
    Merge(i32, i32),
    Create,
}

pub fn set_worlds(on: bool) {
    WORLDS.store(on, Ordering::Relaxed);
}

pub fn take_commands() -> Vec<WorldsCommand> {
    std::mem::take(&mut *COMMANDS.lock().unwrap_or_else(|e| e.into_inner()))
}

/// A command's answer.
pub fn print(lines: worlds::Lines) {
    for (line, is_error) in lines {
        let mut text = Text::literal(line);
        if is_error {
            text.style.color = Some("red".into());
        }
        say(text);
    }
}
/// 0: nothing to say, 1: the cache is outdated, 2: the fallback world is; 3: said.
static OUTDATED: AtomicUsize = AtomicUsize::new(0);
static COUNTS: [AtomicUsize; 4] = [const { AtomicUsize::new(0) }; 4];
static MESSAGES: Mutex<Vec<Text>> = Mutex::new(Vec::new());
/// The text of the config file as last read, to see outside edits.
static FILE: Mutex<String> = Mutex::new(String::new());

/// `Util.getMillis`
pub fn millis() -> u64 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64 + 3_600_000
}

pub fn set_in_level(on: bool) {
    IN_LEVEL.store(on, Ordering::Relaxed);
    if !on {
        OUTDATED.store(0, Ordering::Relaxed);
    }
}

pub fn set_counts(fake: usize, loading: usize, unloading: usize, fingerprints: usize) {
    for (slot, v) in COUNTS.iter().zip([fake, loading, unloading, fingerprints]) {
        slot.store(v, Ordering::Relaxed);
    }
}

/// `getDebugString`, when the level has a manager. `C` counts fingerprint jobs.
pub fn debug_string() -> Option<String> {
    let [f, l, u, c] = [0, 1, 2, 3].map(|i| COUNTS[i].load(Ordering::Relaxed));
    IN_LEVEL.load(Ordering::Relaxed).then(|| format!("F: {f} L: {l} U: {u} C: {c}"))
}

/// A chunk of another game version was met.
pub fn outdated(own: bool) {
    let _ = OUTDATED.compare_exchange(0, if own { 1 } else { 2 }, Ordering::Relaxed, Ordering::Relaxed);
}

fn say(message: Text) {
    MESSAGES.lock().unwrap_or_else(|e| e.into_inner()).push(message);
}

fn tr(key: &str, args: Vec<Text>) -> Text {
    Text::translate(key.to_owned(), args)
}

fn error(key: &str) {
    let mut text = tr(key, vec![]);
    text.style.color = Some("red".into());
    say(text);
}

pub fn progress(done: usize, total: usize, world: usize, worlds: usize) {
    let n = |v: usize| Text::literal(v.to_string());
    say(tr("bobby.upgrade.progress", vec![n(done), n(total), n(world + 1), n(worlds)]));
}

pub fn upgraded() {
    say(tr("bobby.upgrade.done", vec![]));
    RELOAD.store(true, Ordering::Relaxed);
}

pub fn take_reload() -> bool {
    RELOAD.swap(false, Ordering::Relaxed)
}

pub fn take_upgrade() -> bool {
    UPGRADE.swap(false, Ordering::Relaxed)
}

pub fn opened_from_mods_page() {
    cloth::host::opened_from_mods_page(&config_screen::SCREEN);
}

pub fn take_opened_from_mods_page() -> bool {
    cloth::host::take_opened_from_mods_page(&config_screen::SCREEN)
}

fn path() -> Option<ConfigPath> {
    ConfigPath::new(CONFIG_FILE).ok()
}

pub(crate) fn save(host: &mut dyn ClientHost) {
    let text = config::render(&config::get());
    let Some(path) = path() else { return };
    if let Err(e) = host.config_files().write(&path, text.as_bytes()) {
        eprintln!("[{MODID}] Failed to save the config: {e}");
        return;
    }
    *FILE.lock().unwrap_or_else(|e| e.into_inner()) = text;
}

/// The file, when it differs from what was last seen.
fn read(host: &mut dyn ClientHost) -> Option<String> {
    let path = path()?;
    let bytes = host.config_files().read(&path).ok()?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let mut seen = FILE.lock().unwrap_or_else(|e| e.into_inner());
    (*seen != text).then(|| {
        seen.clone_from(&text);
        text
    })
}

/// onInitializeClient, at the first hook that can read files: load, rewrite, clean up.
fn init(host: &mut dyn ClientHost) {
    if LOADED.swap(true, Ordering::Relaxed) {
        return;
    }
    if let Some(text) = read(host) {
        config::set(config::parse(&text));
    }
    let shown = config::render(&config::get());
    if *FILE.lock().unwrap_or_else(|e| e.into_inner()) != shown {
        save(host);
    }
    let days = config::get().delete_unused_regions_after_days;
    let game_dir = std::env::current_dir().unwrap_or_else(|_| ".".into());
    std::thread::spawn(move || storage::cleanup_old_worlds(&game_dir, days));
}

#[derive(Default)]
struct Bobby;

#[mod_api::horizon_mod]
impl Hooks for Bobby {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        // The one setting that gives the Mods page entry its Config button, which opens the screen.
        let spec = SettingSpec::toggle("config_screen", "title.bobby.config", true);
        if let Err(e) = r.register_setting(spec) {
            eprintln!("[{MODID}] config button refused: {e}");
        }
    }

    fn register_client_commands(&self, _host: &mut dyn ClientHost, event: &mut RegisterClientCommandsEvent<'_>) {
        for usage in [
            "bobby worlds",
            "bobby worlds full",
            "bobby worlds merge <source:integer> <target:integer>",
            "bobby worlds create",
            "bobby upgrade",
        ] {
            event.commands.push(Command::new(usage));
        }
    }

    fn command(&self, _host: &mut dyn ClientHost, event: &mut CommandEvent<'_>) -> Flow {
        let words: Vec<&str> = event.command.split_whitespace().collect();
        let enabled = IN_LEVEL.load(Ordering::Relaxed);
        match words[..] {
            ["bobby", "upgrade"] if enabled => {
                say(tr("bobby.upgrade.begin", vec![]));
                UPGRADE.store(true, Ordering::Relaxed);
            }
            ["bobby", "worlds", ref rest @ ..] if enabled => {
                let command = match *rest {
                    [] => WorldsCommand::Info(false),
                    ["full"] => WorldsCommand::Info(true),
                    ["create"] => WorldsCommand::Create,
                    ["merge", source, target] => match (source.parse(), target.parse()) {
                        (Ok(source), Ok(target)) => WorldsCommand::Merge(source, target),
                        _ => return Flow::Continue,
                    },
                    _ => return Flow::Continue,
                };
                if WORLDS.load(Ordering::Relaxed) {
                    COMMANDS.lock().unwrap_or_else(|e| e.into_inner()).push(command);
                } else {
                    error("bobby.dynamic_multi_world.not_enabled");
                }
            }
            ["bobby", "upgrade"] | ["bobby", "worlds", ..] => error("bobby.upgrade.not_enabled"),
            _ => return Flow::Continue,
        }
        Flow::Cancel
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        init(host);
        match OUTDATED.load(Ordering::Relaxed) {
            1 => say(tr("bobby.upgrade.required", vec![])),
            2 => say(tr("bobby.upgrade.fallback_world", vec![])),
            _ => {}
        }
        if matches!(OUTDATED.load(Ordering::Relaxed), 1 | 2) {
            OUTDATED.store(3, Ordering::Relaxed);
        }
        if host.local_player().is_some() {
            let messages = std::mem::take(&mut *MESSAGES.lock().unwrap_or_else(|e| e.into_inner()));
            for message in messages {
                let _ = host.chat_line(message);
            }
        }
    }

    fn render_frame_post(&self, host: &mut dyn ClientHost, _event: &mut RenderFramePostEvent) {
        init(host);
        // Configurate watches the file: an outside edit takes effect.
        static LAST: Mutex<Option<Instant>> = Mutex::new(None);
        let due = {
            let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
            let due = last.is_none_or(|t| t.elapsed().as_secs() >= 1);
            if due {
                *last = Some(Instant::now());
            }
            due
        };
        if due && let Some(text) = read(host) {
            config::set(config::parse(&text));
        }
        // A Save pressed on the config screen.
        cloth::host::apply(&config_screen::SCREEN, host);
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        config_screen::render(host, event);
    }

    fn screen_mouse_button_pressed_pre(&self, host: &dyn ClientHost, e: &mut ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        config_screen::input(host, |s| s.mouse_clicked(host, &cloth::host::mouse(e.screen.mouse, e.button, e.modifiers)))
    }

    fn screen_mouse_button_released_pre(&self, host: &dyn ClientHost, e: &mut ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
        config_screen::input(host, |s| s.mouse_released(host, &cloth::host::mouse(e.screen.mouse, e.button, e.modifiers)))
    }

    fn screen_mouse_dragged_pre(&self, host: &dyn ClientHost, e: &mut ScreenMouseDraggedPreEvent<'_>) -> Flow {
        config_screen::input(host, |s| s.mouse_dragged(host, &cloth::host::mouse(e.screen.mouse, e.button, e.modifiers)))
    }

    fn screen_mouse_scrolled_pre(&self, host: &dyn ClientHost, e: &mut ScreenMouseScrolledPreEvent<'_>) -> Flow {
        let ([x, y], [_, vertical]) = (e.screen.mouse, e.scroll);
        config_screen::input(host, |s| s.mouse_scrolled(host, x as f64, y as f64, vertical as f64))
    }

    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, e: &mut ScreenKeyPressedPreEvent<'_>) -> Flow {
        config_screen::input(host, |s| s.key_pressed(host, e.key, e.modifiers))
    }

    fn screen_key_released_pre(&self, host: &dyn ClientHost, e: &mut ScreenKeyReleasedPreEvent<'_>) -> Flow {
        config_screen::input(host, |s| s.key_released(host, e.key))
    }

    fn screen_char_typed_pre(&self, host: &dyn ClientHost, e: &mut ScreenCharTypedPreEvent<'_>) -> Flow {
        config_screen::input(host, |s| s.char_typed(host, e.c))
    }

    fn screen_closing(&self, _host: &dyn ClientHost, _event: &mut ScreenClosingEvent<'_>) {
        cloth::host::closed(&config_screen::SCREEN);
    }
}
