//! BetterHurtCam for Horizon: uku3lig's BetterHurtCam 1.15.0 (MIT) for Fabric 26.3,
//! translated file by file. This file is `fabric/BHCFabric.java` (the client entrypoint) and
//! the Horizon hooks that stand where the Java mixins inject.
//!
//! | Java                                                   | Rust                               | Horizon hook        |
//! |--------------------------------------------------------|------------------------------------|---------------------|
//! | `BetterHurtCam.java`                                   | `better_hurt_cam.rs`               | `register`          |
//! | `config/BHCConfig.java`, `HurtCamType.java`            | `config/bhc_config.rs`, `…type.rs` |                     |
//! | `config/ConfigScreen.java` (ukulib screen, ModMenu)    | `config/config_screen.rs`, `ukulib/screen.rs` | mod screen |
//! | `mixin/MixinGameRenderer.java` (`bobHurt`)             | `mixin/mixin_game_renderer.rs`     | `hurt_camera`       |
//! | `fabric/mixin/MixinHud.java` (`extractHearts`)         | `mixin/mixin_hud.rs`               | `heart_blink`       |
//! | ukulib `MixinMinecraft` (`Minecraft.tick` TAIL)        | `ukulib/ukutils.rs`                | `client_tick_post`  |
//! | ukulib `ConfigManager`, `TomlConfigSerializer`         | `ukulib/config_manager.rs`, …      | `config_files`      |

pub mod better_hurt_cam;
pub mod config;
pub mod mixin;
pub mod ukulib;

use crate::ukulib::screen::{Action, ConfigScreen};
use cloth::gfx::MouseEvent;
use mod_api::{
    ClientHost, ClientTickPostEvent, Flow, HeartBlinkEvent, Hooks, HurtCameraEvent, RegistrationContext,
    Registrar, SettingSpec, ModToast, Text,
};
use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicU64, Ordering};

pub const ID: &str = "betterhurtcam";

thread_local!(static SCREEN: RefCell<Option<ConfigScreen>> = const { RefCell::new(None) });
thread_local!(static FROM_MODS_PAGE: Cell<bool> = const { Cell::new(false) });
/// What the screen asked for, done in `render_frame_post`, which may write.
thread_local!(static PENDING: Cell<Option<Pending>> = const { Cell::new(None) });

#[derive(Clone, Copy)]
enum Pending {
    /// `onClose()`, saving when every value is valid (`removed()`).
    Close(bool),
    Reset(bool),
    /// The game closed the screen itself.
    Removed(bool),
}

/// The multiplier the death twist is scaled by, as bits; NaN bits `u64::MAX` when the hurt cam is off.
static DEATH_MULTIPLIER: AtomicU64 = AtomicU64::new(u64::MAX);

pub fn death_multiplier() -> Option<f64> {
    let bits = DEATH_MULTIPLIER.load(Ordering::Relaxed);
    (bits != u64::MAX).then(|| f64::from_bits(bits))
}

thread_local!(static INSIDE_BOB_MATRIX: Cell<bool> = const { Cell::new(false) });

pub fn inside_bob_matrix() -> bool {
    INSIDE_BOB_MATRIX.get()
}

pub fn set_inside_bob_matrix(inside: bool) {
    INSIDE_BOB_MATRIX.set(inside);
}

/// The Config button of Options > Mods opened the screen.
pub fn opened_from_mods_page() {
    FROM_MODS_PAGE.set(true);
}

pub fn take_opened_from_mods_page() -> bool {
    FROM_MODS_PAGE.replace(false)
}

fn with_screen<R>(host: &dyn ClientHost, f: impl FnOnce(&mut ConfigScreen) -> R) -> Option<R> {
    if host.mod_screen() != Some(ID) || PENDING.get().is_some() {
        return None;
    }
    SCREEN.with_borrow_mut(|s| Some(f(s.get_or_insert_with(|| config::config_screen::create(host)))))
}

fn act(action: Option<Action>, valid: bool) {
    match action {
        Some(Action::Done) => PENDING.set(Some(Pending::Close(valid))),
        Some(Action::Reset) => PENDING.set(Some(Pending::Reset(valid))),
        None => {}
    }
}

fn input(host: &dyn ClientHost, f: impl FnOnce(&mut ConfigScreen) -> Option<Action>) -> Flow {
    match with_screen(host, |s| {
        let action = f(s);
        act(action, s.valid());
    }) {
        Some(()) => Flow::Cancel,
        None => Flow::Continue,
    }
}

fn mouse(at: [f32; 2], button: i32, modifiers: u32) -> MouseEvent {
    MouseEvent { x: f64::from(at[0]), y: f64::from(at[1]), button: button.max(0) as u32, modifiers }
}

#[derive(Default)]
struct BHCFabric;

#[mod_api::horizon_mod]
impl Hooks for BHCFabric {
    /// `onInitializeClient()`: `BetterHurtCam.onInitialize()`, plus ModMenu's config entry (one row, so
    /// the mod's entry in Options > Mods has a Config button).
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        better_hurt_cam::on_initialize(r);
        if let Err(e) = r.register_setting(SettingSpec::toggle("config_screen", "BetterHurtCam Config", true)) {
            eprintln!("[betterhurtcam] setting refused: {e}");
        }
    }

    fn hurt_camera(&self, host: &dyn ClientHost, event: &mut HurtCameraEvent) -> Flow {
        if !host.on(ID) {
            return Flow::Continue;
        }
        mixin::mixin_game_renderer::bob_hurt(host, event)
    }

    fn heart_blink(&self, host: &mut dyn ClientHost, event: &mut HeartBlinkEvent) {
        if !host.on(ID) {
            return;
        }
        event.blink = mixin::mixin_hud::render_hearts(&*host, event.blink);
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        if !host.on(ID) || !host.playing() {
            return;
        }
        ukulib::ukutils::process_keybindings(host, ID);
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
        let at = event.screen.mouse;
        let in_world = host.local_player().is_some();
        with_screen(host, |s| {
            let ticks = event.draw.game_time_delta_ticks();
            s.render(host, event.draw, at, ticks, in_world);
        });
    }

    fn screen_mouse_button_pressed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        input(host, |s| s.mouse_clicked(host, &mouse(e.screen.mouse, e.button, e.modifiers)))
    }

    fn screen_mouse_button_released_pre(&self, host: &dyn ClientHost, _e: &mut mod_api::ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
        input(host, |s| {
            s.mouse_released();
            None
        })
    }

    fn screen_mouse_dragged_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseDraggedPreEvent<'_>) -> Flow {
        input(host, |s| {
            s.mouse_dragged(host, &mouse(e.screen.mouse, e.button, e.modifiers));
            None
        })
    }

    fn screen_mouse_scrolled_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> Flow {
        let ([x, y], [_, dy]) = (e.screen.mouse, e.scroll);
        input(host, |s| {
            s.mouse_scrolled(host, f64::from(x), f64::from(y), f64::from(dy));
            None
        })
    }

    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> Flow {
        input(host, |s| s.key_pressed(host, e.key, e.modifiers))
    }

    fn screen_char_typed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> Flow {
        input(host, |s| {
            s.char_typed(host, e.c);
            None
        })
    }

    fn screen_closing(&self, _host: &dyn ClientHost, _event: &mut mod_api::ScreenClosingEvent<'_>) {
        FROM_MODS_PAGE.set(false);
        if let Ok(Some(valid)) = SCREEN.try_with(|s| s.try_borrow().ok().and_then(|s| s.as_ref().map(ConfigScreen::valid))) {
            if PENDING.get().is_none() {
                PENDING.set(Some(Pending::Removed(valid)));
            }
        }
    }

    fn render_frame_post(&self, host: &mut dyn ClientHost, _event: &mut mod_api::RenderFramePostEvent) {
        if let Some(pending) = PENDING.take() {
            SCREEN.with_borrow_mut(|s| *s = None);
            let (Pending::Close(valid) | Pending::Reset(valid) | Pending::Removed(valid)) = pending;
            better_hurt_cam::get_manager(|m| {
                m.get_config(host);
                if valid {
                    m.save_config(host);
                }
                if let Pending::Reset(_) = pending {
                    m.reset_config(host);
                }
            });
            if let Pending::Reset(_) = pending {
                // `Ukutils.sendToast(title, null)`: `SystemToast.addOrUpdate` with `NARRATOR_TOGGLE`.
                let mut toast = ModToast::new(Text::translate("ukulib.option.reset.success", Vec::new()));
                toast.token = Some("narrator_toggle".into());
                if let Err(e) = host.add_toast(toast) {
                    eprintln!("[betterhurtcam] toast refused: {e:?}");
                }
            }
            if !matches!(pending, Pending::Removed(_)) {
                host.mod_screen_close(ID);
            }
        }
        let c = better_hurt_cam::config(host);
        let on = host.on(ID) && c.is_enabled();
        DEATH_MULTIPLIER.store(if on { c.get_multiplier().to_bits() } else { u64::MAX }, Ordering::Relaxed);
    }
}
