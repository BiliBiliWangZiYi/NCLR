//! An unofficial port of Mod Menu to Horizon. It takes the game's own Mods screen over: the public
//! screen hooks draw it and hear its input, and two small mixins read the game's list of mods and
//! carry out what the menu asks.

mod menu;
pub mod model;
mod paint;

pub use menu::Request;

use menu::{Extra, LINKS, Menu};
use mod_api::{
    self, ClientHost, ClientTickPostEvent, DependencyKind, Flow, Hooks, KeyRegistration,
    PropertyValue, RegistrationContext, Registrar, ScreenCharTypedPreEvent,
    ScreenKeyPressedPreEvent, ScreenMouseButtonPressedPreEvent, ScreenMouseButtonReleasedPreEvent,
    ScreenMouseDraggedPreEvent, ScreenMouseScrolledPreEvent, ScreenRenderPostEvent,
    ScreenRenderPreEvent, SettingSpec, Side,
};
use model::{Badge, Entry, SPECS, Spec};
use paint::{Rect, inside};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

/// The mod's id in `horizon-mod.toml`.
pub const ID: &str = "modmenu_unofficial";
const OPEN_KEY: &str = "open_menu";

#[derive(Default)]
struct Shared {
    menu: Menu,
    /// The Mods screen is open, as of the last frame.
    open: bool,
    frames: u32,
    /// The mods whose package was already opened for an icon.
    searched: HashSet<String>,
    /// The button drawn on the title or pause screen this frame.
    shortcut: Option<Rect>,
}

/// One for the process: the mixins have no instance of the mod to reach it through.
static SHARED: LazyLock<Mutex<Shared>> = LazyLock::new(Mutex::default);

fn shared() -> MutexGuard<'static, Shared> {
    SHARED.lock().unwrap_or_else(PoisonError::into_inner)
}

// What the mixins call.

/// A frame has ended, with the Mods screen open or not: what the menu wants done. `row_end` is the
/// free place after the icons of the title's main page or of the pause menu, when one shows.
pub fn frame(open: bool, in_world: bool, row_end: Option<[f32; 2]>) -> Vec<Request> {
    let mut shared = shared();
    shared.menu.in_world = in_world;
    shared.menu.row_end = row_end;
    shared.frames = shared.frames.wrapping_add(1);
    if open && !shared.open {
        shared.menu.opened();
    }
    shared.open = open;
    shared.menu.take_requests()
}

/// Whether to send the list of mods now: when it changed, and twice a second or so while it shows.
pub fn wants_list() -> bool {
    let shared = shared();
    !shared.menu.ready || shared.menu.stale || (shared.open && shared.frames % 30 == 0)
}

/// Whether the menu has no icon yet for this mod.
pub fn wants_icon(id: &str) -> bool {
    !shared().menu.entries.iter().any(|e| e.id == id && e.icon.is_some())
}

/// Whether to open mod `id`'s package for an icon: once, as most that have none never will.
pub fn search_package(id: &str) -> bool {
    shared().searched.insert(id.to_owned())
}

/// The id of the GUI sprite mod `id`'s icon is kept as.
pub fn icon_sprite(id: &str) -> String {
    format!("{ID}:icon/{id}")
}

pub fn list(entries: Vec<Entry>, game_dir: PathBuf) {
    shared().menu.sync(entries, game_dir);
}

/// A file was dropped on the window with the Mods screen open.
pub fn dropped(path: &Path) {
    shared().menu.dropped(path);
}

#[derive(Default)]
struct Mod;

/// Whether the open screen is the one this mod draws.
fn ours(host: &dyn ClientHost) -> bool {
    host.options_page().as_deref() == Some("mods") && shared().menu.ready
}

/// What each manifest says beyond the game's list: a required mod is a library, and the
/// `[properties]` table may hold Mod Menu's own `modmenu_*` values.
fn extras(context: &RegistrationContext) -> impl Iterator<Item = (String, Extra)> {
    let mods = context.mods();
    let required: Vec<String> = mods
        .iter()
        .flat_map(|m| m.dependencies())
        .filter(|d| d.kind() == DependencyKind::Required)
        .map(|d| d.id().to_owned())
        .collect();
    let found: Vec<_> = mods
        .iter()
        .map(|package| {
            let text = |key: &str| match package.property(key) {
                Some(PropertyValue::String(value)) => Some(value.clone()),
                _ => None,
            };
            let named = text("modmenu_badges").unwrap_or_default();
            let mut badges: Vec<Badge> = named.split(',').filter_map(Badge::parse).collect();
            if required.iter().any(|id| id == package.id()) && !badges.contains(&Badge::Library) {
                badges.push(Badge::Library);
            }
            if package.side() == Side::Client && !badges.contains(&Badge::Client) {
                badges.push(Badge::Client);
            }
            let link = |name: &&str| {
                let url = text(&format!("modmenu_{name}"))?;
                let web = url.starts_with("https://") || url.starts_with("http://");
                web.then(|| (format!("modmenu.{name}"), url))
            };
            let extra = Extra {
                badges,
                parent: text("modmenu_parent"),
                hidden: package.property("modmenu_hidden") == Some(&PropertyValue::Boolean(true)),
                links: LINKS.iter().filter_map(link).collect(),
            };
            (package.id().to_owned(), extra)
        })
        .collect();
    found.into_iter()
}

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn register(&self, registrar: &mut dyn Registrar, context: &RegistrationContext) {
        shared().menu.extras = extras(context).collect();
        for (category, specs) in SPECS {
            for spec in *specs {
                let (key, spec) = match spec {
                    Spec::Switch(key, default) => {
                        (*key, SettingSpec::toggle(*key, format!("option.modmenu.{key}"), *default))
                    }
                    Spec::Choice(key, options) => {
                        let options = options.iter().map(|o| format!("option.modmenu.{key}.{o}"));
                        (*key, SettingSpec::choice(*key, format!("option.modmenu.{key}"), options, 0))
                    }
                };
                registrar.register_setting(spec).expect("option keys are valid and unique");
                registrar.categorize_setting(key, category).expect("the option was just registered");
            }
        }
        registrar.register_key_mapping(
            KeyRegistration::new(OPEN_KEY, "key.keyboard.unknown").label("key.modmenu.open_menu"),
        );
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        if host.consume_click(ID, OPEN_KEY) {
            shared().menu.ask(Request::Open);
        }
    }

    fn screen_render_pre(&self, host: &dyn ClientHost, _: &mut ScreenRenderPreEvent<'_>) -> Flow {
        if ours(host) { Flow::Cancel } else { Flow::Continue }
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        let tr = |key: &str| host.translate(key);
        let mouse = event.screen.mouse;
        if ours(host) {
            shared().menu.draw(event.draw, &tr, mouse);
            return;
        }
        let title = event.screen.id == "title";
        let mut shared = shared();
        shared.shortcut = if shared.menu.ready && (title || event.screen.id == "paused") {
            shared.menu.draw_shortcut(event.draw, &tr, mouse, title)
        } else {
            None
        };
    }

    fn screen_mouse_button_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        let mouse = event.screen.mouse;
        if ours(host) {
            shared().menu.press(mouse, event.button);
            return Flow::Cancel;
        }
        let mut shared = shared();
        let on_button = matches!(event.screen.id, "title" | "paused")
            && event.button == 0
            && shared.shortcut.is_some_and(|rect| inside(rect, mouse));
        if !on_button {
            return Flow::Continue;
        }
        shared.menu.ask(Request::Sound);
        shared.menu.ask(Request::Open);
        Flow::Cancel
    }

    fn screen_mouse_button_released_pre(
        &self,
        host: &dyn ClientHost,
        _: &mut ScreenMouseButtonReleasedPreEvent<'_>,
    ) -> Flow {
        if ours(host) {
            shared().menu.release();
        }
        // The game still hears the release of a press it took before the screen opened.
        Flow::Continue
    }

    fn screen_mouse_dragged_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseDraggedPreEvent<'_>,
    ) -> Flow {
        if !ours(host) {
            return Flow::Continue;
        }
        shared().menu.drag(event.screen.mouse);
        Flow::Cancel
    }

    fn screen_mouse_scrolled_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseScrolledPreEvent<'_>,
    ) -> Flow {
        if !ours(host) {
            return Flow::Continue;
        }
        shared().menu.wheel(event.screen.mouse, event.scroll[1] as f32);
        Flow::Cancel
    }

    fn screen_key_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenKeyPressedPreEvent<'_>,
    ) -> Flow {
        if !ours(host) {
            return Flow::Continue;
        }
        let copy = |text: &str| {
            let _ = text;
        };
        let control = event.modifiers & 2 != 0;
        shared().menu.key(event.key, control, &|| None, &copy);
        Flow::Cancel
    }

    fn screen_char_typed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenCharTypedPreEvent<'_>,
    ) -> Flow {
        if !ours(host) {
            return Flow::Continue;
        }
        shared().menu.typed(event.c);
        Flow::Cancel
    }
}

#[cfg(test)]
mod tests;
