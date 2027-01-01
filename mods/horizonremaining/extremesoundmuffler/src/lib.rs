//! Extreme Sound Muffler for Horizon: a port of LeoBeliik's Extreme Sound Muffler (LGPL-3.0)
//! for Fabric 26.3.
//!
//! | Java                                                  | Horizon                                   |
//! |-------------------------------------------------------|-------------------------------------------|
//! | `SoundMixin` on `SoundEngine.calculateVolume`/`play`  | `play_sound`, `muffle_instance`             |
//! | `MufflerScreen` (Screen + widgets)                    | the mod's own screen (`mod_screen_open`)  |
//! | inventory / creative inventory button mixins          | `screen_widgets` + `screen_widget_click`  |
//! | `DataManager` files in `ESM/`                         | the same files in `ESM/`                  |
//! | Fiber config `extremesoundmuffler.json5`              | `config.rs`, the same file               |
//!
//! Native mod with one mixin (`SoundEngine::calculate_instance_volume`, see `horizon-mod.toml`).

mod config;
mod model;
mod screen;

use std::sync::Mutex;

use mod_api::{
    ClientHost, ClientPlayerLoggingOutEvent, ClientTickPreEvent, Flow, Hooks, KeyRegistration,
    RegistrationContext, Registrar, ScreenCharTypedPreEvent, ScreenClosingEvent,
    ScreenKeyPressedPreEvent, ScreenKeyReleasedPreEvent, ScreenMouseButtonPressedPreEvent, ScreenMouseButtonReleasedPreEvent,
    ScreenMouseDraggedPreEvent, ScreenMouseScrolledPreEvent, ScreenRenderForegroundEvent, ScreenRenderPostEvent,
    ScreenView, SoundPlay,
};
use model::{Listener, Muffler};

pub const ID: &str = "extremesoundmuffler";


/// Everything the sound hook and the client hooks share.
pub(crate) struct Shared {
    pub m: Muffler,
    pub listener: Option<Listener>,
    /// A sound the screen's play button asked for, until the engine first sizes it.
    pub preview: Option<String>,
    /// That sound's instance, which plays unmuffled (`ESMPlay.isFromPSB`).
    pub preview_instance: Option<u64>,
    /// The world whose data is loaded (`ESM/<world>/anchors.dat`).
    pub world: Option<String>,
    /// The inventory button was clicked: close the inventory and open the muffler next tick.
    pub open_requested: bool,
    /// The inventory button is being dragged with the right button.
    pub hold: bool,
}

pub(crate) static SHARED: Mutex<Option<Shared>> = Mutex::new(None);

pub(crate) fn with_shared<R>(f: impl FnOnce(&mut Shared) -> R) -> R {
    let mut guard = SHARED.lock().unwrap_or_else(|e| e.into_inner());
    let s = guard.get_or_insert_with(|| Shared {
        m: Muffler::default(),
        listener: None,
        preview: None,
        preview_instance: None,
        world: None,
        open_requested: false,
        hold: false,
    });
    f(s)
}

// ------------------------------------------------------------------ files

fn read_text(path: &str) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

fn write_text(path: &str, text: &str) {
    if let Some(parent) = std::path::Path::new(path).parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Err(e) = std::fs::write(path, text) {
        eprintln!("[extremesoundmuffler] could not save {path}: {e}");
    }
}

/// `DataManager.getFolder`: `ESM/` in the game folder, or the shared one when `useGlobalMuffledSounds` is on.
fn folder() -> String {
    if config::get().use_global_muffled_sounds {
        if let Ok(home) = std::env::var("HOME") {
            return format!("{home}/Library/Application Support/minecraft/ESM/");
        }
    }
    "ESM/".to_owned()
}

fn anchors_path(world: &str) -> String {
    format!("ESM/{world}/anchors.dat")
}

/// `DataManager.reload`: the two lists from `ESM/soundsMuffled.dat` and `ESM/blocksMuffled.dat`.
pub(crate) fn reload_lists(s: &mut Shared) {
    let dir = folder();
    s.m.muffled = read_text(&format!("{dir}soundsMuffled.dat")).and_then(|t| model::parse_sounds(&t)).unwrap_or_default();
    s.m.blocks = read_text(&format!("{dir}blocksMuffled.dat")).and_then(|t| model::parse_blocks(&t)).unwrap_or_default();
}

/// `Options.getFinalSoundSourceVolume` by category, as of the last frame (`mixins/source_volumes.rs`).
static SOURCE_VOLUMES: Mutex<[f32; 11]> = Mutex::new([1.0; 11]);

pub fn set_source_volumes(volumes: [f32; 11]) {
    *SOURCE_VOLUMES.lock().unwrap_or_else(|e| e.into_inner()) = volumes;
}

/// `DataManager.saveData`.
pub(crate) fn save(s: &mut Shared) {
    if s.world.is_none() {
        return;
    }
    let dir = folder();
    write_text(&format!("{dir}soundsMuffled.dat"), &model::sounds_json(&s.m.muffled));
    write_text(&format!("{dir}blocksMuffled.dat"), &model::blocks_json(&s.m.blocks));
    if let Some(w) = &s.world
        && !s.m.anchors.is_empty()
    {
        write_text(&anchors_path(w), &model::anchors_json(&s.m.anchors));
    }
}

/// `DataManager.getWorldName`: the single-player world's name, else "ServerWorld".
fn world_key(host: &dyn ClientHost) -> Option<String> {
    let server = host.client_session().client_server()?;
    let name = if server.integrated_local {
        server.name.or(server.save_folder).unwrap_or_else(|| "ServerWorld".into())
    } else {
        "ServerWorld".into()
    };
    Some(model::world_file_name(&name, |n| std::path::Path::new(n).exists()))
}

/// `DataManager.loadData`, at each join.
fn load_world(s: &mut Shared, world: String) {
    s.m.muffling = true;
    reload_lists(s);
    let c = config::get();
    s.m.forbidden = c.forbidden_sounds;
    if !c.disable_anchors {
        s.m.anchors = read_text(&anchors_path(&world)).map(|t| model::parse_anchors(&t, c.max_anchor_range)).unwrap_or_default();
    }
    s.world = Some(world);
    screen::TIP_LATER.store(false, std::sync::atomic::Ordering::Relaxed);
    save(s);
}

fn listener(host: &dyn ClientHost) -> Option<Listener> {
    let player = host.local_player()?;
    let pos = player.entity().position(host)?;
    Some(Listener {
        dimension: host.dimension().to_owned(),
        on_pos: [pos[0].floor() as i32, (pos[1] - 1e-5).floor() as i32, pos[2].floor() as i32],
    })
}

/// What `play_sound` asks for each sound the engine sizes (`SoundMixin.esm_setVolume`): the two values
/// `calculateVolume` clamps and multiplies (the sound's volume and its category's), as the Java mod would leave them.
/// `None` leaves the sound alone.
pub fn muffle_instance(instance: impl std::hash::Hash, identifier: &str, volume: f32, source_volume: f32, position: [f64; 3], relative: bool, resolved: bool) -> Option<[f32; 2]> {
    if !resolved {
        return None;
    }
    let mut guard = SHARED.try_lock().ok()?;
    let s = guard.as_mut()?;
    let mut h = std::hash::DefaultHasher::new();
    instance.hash(&mut h);
    let instance = std::hash::Hasher::finish(&h);
    if relative && s.preview.as_deref() == Some(identifier) {
        s.preview = None;
        s.preview_instance = Some(instance);
    }
    if s.preview_instance == Some(instance) {
        return None;
    }
    let listener = s.listener.clone();
    s.m.muffle(identifier, volume, source_volume, position, listener.as_ref())
}

/// The inventory button's rectangle on `screen`, unless it isn't shown there (`ESMInv`).
fn button_rect(screen: &ScreenView<'_>) -> Option<([f32; 4], bool)> {
    let c = config::get();
    let creative = match screen.id {
        "inventory" => false,
        // The creative screen's inventory tab only: the other tabs are its item grid.
        "creative" | "creative_inventory" if screen.slots != 54 => true,
        _ => return None,
    };
    let (off, x, y) = if creative {
        (c.disable_creative_inventory_button, c.creative_inv_button_horizontal, c.creative_inv_button_vertical)
    } else {
        (c.disable_inventory_button, c.inv_button_horizontal, c.inv_button_vertical)
    };
    if off {
        return None;
    }
    let [rx, ry, ..] = screen.rect;
    let at = if with_shared(|s| s.hold) {
        [screen.mouse[0].floor() - 6.0, screen.mouse[1].floor() - 6.0]
    } else {
        [rx + x as f32, ry + y as f32]
    };
    Some(([at[0], at[1], 11.0, 11.0], creative))
}

fn inside(r: [f32; 4], m: [f32; 2]) -> bool {
    m[0] >= r[0] && m[0] < r[0] + r[2] && m[1] >= r[1] && m[1] < r[1] + r[3]
}

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        // `FabricConfig.init` at start. Unbound key, as in the Java mod.
        config::init();
        r.register_key_mapping(KeyRegistration::new("open", "key.keyboard.unknown").label("key.open_muffler_gui"));
    }

    /// `SoundMixin.esm_setVolume`, for each sound the engine sizes. The sound keeps its own volume, which is
    /// also how far it is heard; what the Java mod would play it at goes into its gain.
    fn play_sound(&self, _context: &dyn mod_api::LoopContext, event: &mut mod_api::PlaySoundEvent<'_>) {
        let instance = event.instance;
        let Some(sound) = event.sound.as_mut() else { return };
        let source = SOURCE_VOLUMES.lock().unwrap_or_else(|e| e.into_inner())[sound.source.index()];
        let Some([first, second]) = muffle_instance(instance, &sound.identifier, sound.volume, source, sound.position, sound.relative, true) else {
            return;
        };
        let wanted = first.clamp(0.0, 1.0) * second.clamp(0.0, 1.0);
        let plain = sound.volume.clamp(0.0, 1.0) * source.clamp(0.0, 1.0);
        if wanted <= 0.0 {
            // The engine doesn't start a sound at no volume.
            sound.volume = 0.0;
        } else if plain > 0.0 {
            sound.effects.gain *= (wanted / plain).min(1.0);
        }
    }

    fn client_tick_pre(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPreEvent) {
        let in_world = host.local_player().is_some();
        let open = with_shared(|s| {
            s.m.anchors_enabled = !config::get().disable_anchors;
            if in_world {
                s.listener = listener(&*host);
                if let Some(w) = world_key(&*host)
                    && s.world.as_deref() != Some(w.as_str())
                {
                    load_world(s, w);
                }
            } else {
                s.listener = None;
            }
            std::mem::take(&mut s.open_requested)
        });
        if let Some(back) = screen::take_close() {
            screen::closed();
            host.mod_screen_close(ID);
            if back {
                host.open_inventory();
            }
        }
        let key = host.playing() && host.consume_click(ID, "open");
        if open && host.mod_screen() != Some(ID) {
            host.close_screen();
            screen::open(host, true);
        } else if key {
            screen::open(host, false);
        }
    }

    fn client_player_logging_out(&self, _host: &mut dyn ClientHost, _event: &mut ClientPlayerLoggingOutEvent) {
        screen::closed();
        with_shared(|s| {
            s.world = None;
            s.listener = None;
        });
    }

    // ------------------------------------------------------------ the inventory button

    fn screen_render_foreground(&self, host: &dyn ClientHost, event: &mut ScreenRenderForegroundEvent<'_>) {
        let Some((r, _)) = button_rect(&event.screen) else { return };
        let d = &mut *event.draw;
        screen::blit(d, "icons", r[0], r[1], 132, 47, 11, 11);
        if inside(r, event.screen.mouse) && !with_shared(|s| s.hold) {
            let t = host.translate("inventory.btn").unwrap_or_else(|| "inventory.btn".into());
            d.text(&t, [r[0] - 8.0, r[1] + 12.0], 0xFFFF_FFFF, true);
        }
    }

    // ------------------------------------------------------------ the muffler screen

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        if host.mod_screen() == Some(ID) {
            screen::render(host, &mut *event.draw, event.screen.mouse);
        }
    }

    fn screen_mouse_button_pressed_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        if host.mod_screen() == Some(ID) {
            if screen::mouse_pressed(host, event.screen.mouse, event.button, event.modifiers) {
                return Flow::Cancel;
            }
        } else if let Some((r, _)) = button_rect(&event.screen)
            && inside(r, event.screen.mouse)
        {
            if event.button == 0 {
                let _ = host.play_local_sound(&SoundPlay::ui("minecraft:ui.button.click").with_volume(0.25), 0);
                with_shared(|s| s.open_requested = true);
                return Flow::Cancel;
            }
            if event.button == 1 {
                with_shared(|s| s.hold = true);
                return Flow::Cancel;
            }
        }
        Flow::Continue
    }

    fn screen_mouse_button_released_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
        if host.mod_screen() == Some(ID) {
            if screen::mouse_released(event.button) {
                return Flow::Cancel;
            }
        } else if event.button == 1
            && with_shared(|s| s.hold)
            && let Some((r, creative)) = button_rect(&event.screen)
        {
            // Where it was dropped, from the panel's corner, is saved in the config.
            let [rx, ry, ..] = event.screen.rect;
            let (x, y) = ((r[0] - rx) as i32, (r[1] - ry) as i32);
            config::update(|c| {
                if creative {
                    (c.creative_inv_button_horizontal, c.creative_inv_button_vertical) = (x, y);
                } else {
                    (c.inv_button_horizontal, c.inv_button_vertical) = (x, y);
                }
            });
            config::save(&config::get());
            with_shared(|s| s.hold = false);
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn screen_mouse_dragged_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseDraggedPreEvent<'_>) -> Flow {
        if host.mod_screen() == Some(ID) && screen::mouse_dragged(host, event.screen.mouse, event.button) {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn screen_mouse_scrolled_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseScrolledPreEvent<'_>) -> Flow {
        if host.mod_screen() == Some(ID) && screen::scrolled(event.scroll[0], event.scroll[1]) {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, event: &mut ScreenKeyPressedPreEvent<'_>) -> Flow {
        if host.mod_screen() == Some(ID) && screen::key_pressed(host, event.key, event.modifiers) {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn screen_key_released_pre(&self, host: &dyn ClientHost, _event: &mut ScreenKeyReleasedPreEvent<'_>) -> Flow {
        if host.mod_screen() == Some(ID) {
            screen::key_released();
        }
        Flow::Continue
    }

    fn screen_char_typed_pre(&self, host: &dyn ClientHost, event: &mut ScreenCharTypedPreEvent<'_>) -> Flow {
        if host.mod_screen() == Some(ID) && screen::char_typed(host, event.c) {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn screen_closing(&self, _host: &dyn ClientHost, event: &mut ScreenClosingEvent<'_>) {
        if event.screen.id == "mod" {
            screen::closed();
        }
        with_shared(|s| s.hold = false);
    }
}
