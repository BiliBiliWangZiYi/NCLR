//! Simple Blood for Horizon: Lythroo's Simple Blood 1.4.0, translated with Lythroo's permission (see LICENSE-PERMISSION.md).
//!
//! | Java | Rust |
//! | --- | --- |
//! | `SimpleBloodConfig`, `MobTable` | `src/config.rs`, `src/mob_table.rs` |
//! | `BloodKind`, `BloodMix`, `SimpleBlood` (what bleeds, and how) | `src/kinds.rs`, `src/body.rs` |
//! | `HitContext`, `WeaponKinds`, `Blasts` | `src/hit.rs` |
//! | `ClientBloodParticleSpawner`, `ClientBloodBurstTask` | `src/emit.rs` |
//! | `particle/*` | `src/particle.rs`, drawn by `src/game/blood.rs` |
//! | `BloodSounds` | `src/sound.rs` |
//! | `gui/*`, `fabric/FabricConfigAccessHook` | `src/gui/` |
//! | `surface/*` | `src/surface/`, `src/game/surface.rs` |
//! | `SimpleBloodAPI` | `src/api.rs` |
//! | `mixin/LivingEntityMixin`, `PendingHits`, `SimpleBloodClient.clientTick` | `src/game/blood.rs` |

pub mod api;
pub mod body;
pub mod config;
pub mod emit;
pub mod gore;
pub mod gui;
pub mod hit;
pub mod kinds;
mod logger;
mod local_civil;
pub mod mob;
pub mod mob_table;
pub mod particle;
pub mod skin;
pub mod sound;
pub mod surface;
pub mod vec;

pub use logger::connect as connect_log;

pub const ID: &str = "simpleblood";

use std::collections::HashMap;
use std::sync::{Arc, OnceLock, RwLock};

use gui::screen;
use mod_api::{
    BlockAndTintGetter, BlockMetadata, BlockState, BlockTintSource, ClientBlockChangedEvent, ClientHost, ClientStoppingEvent, ClientTickPostEvent,
    ColorResolver, CommandEvent, Flow, Hooks, RegisterBlockTintSourcesEvent, RegisterClientCommandsEvent, RegistrationContext,
    Registrar, ScreenCharTypedPreEvent, ScreenKeyPressedPreEvent, ScreenMouseButtonPressedPreEvent,
    ScreenMouseButtonReleasedPreEvent, ScreenMouseDraggedPreEvent, ScreenMouseScrolledPreEvent, ScreenRenderPostEvent,
    SettingSpec, TintLayer,
};

pub const MODID: &str = "simpleblood";

#[derive(Default)]
struct SimpleBlood;

#[mod_api::horizon_mod]
impl Hooks for SimpleBlood {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        logger::install();
        // Gives the mod its Config button in Options > Mods; the button opens the screen instead.
        if let Err(e) = r.register_setting(SettingSpec::toggle("config_screen", "simpleblood.screen.simple_blood", true)) {
            log::error!("Simple Blood: no Config button: {e:?}");
        }
    }
    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        gui::access::tick(host);
    }
    fn register_client_commands(&self, _: &mut dyn ClientHost, event: &mut RegisterClientCommandsEvent<'_>) {
        event.commands.extend(gui::access::commands());
    }
    fn command(&self, _: &mut dyn ClientHost, event: &mut CommandEvent<'_>) -> Flow {
        if gui::access::run(&event.command) { Flow::Cancel } else { Flow::Continue }
    }
    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        if screen::ours(host) {
            screen::render(host, event.draw, event.screen.mouse);
        } else {
            gui::access::draw_button(host, event.draw, event.screen.id, event.screen.mouse);
        }
    }
    fn screen_mouse_button_pressed_pre(&self, host: &dyn ClientHost, e: &mut ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        if screen::ours(host) {
            screen::clicked(host, e.screen.mouse, e.button);
            return Flow::Cancel;
        }
        if gui::access::click_button(host, e.screen.id, e.screen.mouse, e.button) { Flow::Cancel } else { Flow::Continue }
    }
    fn screen_mouse_button_released_pre(&self, host: &dyn ClientHost, _: &mut ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
        ours(host, || screen::released(host))
    }
    fn screen_mouse_dragged_pre(&self, host: &dyn ClientHost, e: &mut ScreenMouseDraggedPreEvent<'_>) -> Flow {
        ours(host, || screen::dragged(host, e.screen.mouse))
    }
    fn screen_mouse_scrolled_pre(&self, host: &dyn ClientHost, e: &mut ScreenMouseScrolledPreEvent<'_>) -> Flow {
        ours(host, || screen::scrolled(host, e.screen.mouse, e.scroll[1] as f64))
    }
    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, e: &mut ScreenKeyPressedPreEvent<'_>) -> Flow {
        ours(host, || screen::key(host, e.key, e.modifiers))
    }
    fn screen_char_typed_pre(&self, host: &dyn ClientHost, e: &mut ScreenCharTypedPreEvent<'_>) -> Flow {
        ours(host, || screen::typed(host, e.c))
    }
    /// Horizon tells of the blocks a piston takes away only while a mod listens; `block_changed.rs` hears them all.
    fn client_block_changed(&self, _: &dyn ClientHost, _: &mut ClientBlockChangedEvent<'_>) {}
    fn client_stopping(&self, _: &mut dyn ClientHost, _: &mut ClientStoppingEvent) {
        if let Some(stopping) = STOPPING.get() {
            stopping();
        }
    }
    fn register_block_tint_sources(&self, _: &RegistrationContext, event: &mut RegisterBlockTintSourcesEvent<'_>) {
        event.sources.register(vec![TintLayer::Source(Arc::new(CauldronWater))], vec!["minecraft:water_cauldron".into()]);
    }
}

/// Input on the settings screen goes to it alone.
fn ours(host: &dyn ClientHost, take: impl FnOnce()) -> Flow {
    if !screen::ours(host) {
        return Flow::Continue;
    }
    take();
    Flow::Cancel
}

/// Writes the blood on blocks down when the game closes; the game module sets it.
pub static STOPPING: OnceLock<fn()> = OnceLock::new();

/// `Surfaces::water`, for the threads that build the blocks.
pub static WATER: RwLock<Option<HashMap<[i32; 3], u32>>> = RwLock::new(None);

/// The water of a cauldron: the biome's, and the blood in it (`BiomeColorsMixin`).
struct CauldronWater;

impl BlockTintSource for CauldronWater {
    fn color(&self, _: &BlockState, _: &dyn BlockMetadata) -> u32 {
        u32::MAX
    }
    fn color_in_world(
        &self,
        _: &BlockState,
        _: &dyn BlockMetadata,
        level: &dyn BlockAndTintGetter,
        pos: [i32; 3],
    ) -> u32 {
        let base = level.block_tint(pos, ColorResolver::Water);
        let water = WATER.read().unwrap_or_else(|e| e.into_inner());
        match water.as_ref().and_then(|w| w.get(&pos)) {
            Some(&tint) => surface::surfaces::water_colour(tint, base as i32) as u32,
            None => base,
        }
    }
}
