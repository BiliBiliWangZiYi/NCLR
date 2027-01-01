//! Powah! for Horizon: a 1:1 port of https://github.com/Technici4n/Powah.
//!
//! Content (models, textures, lang, recipes, loot, tags, block and item
//! declarations) lives in `assets/` and `data/`; behaviour in the hooks below
//! and one module per machine. `kit/` is a copy of port_kit (sync_kit.py).
use mod_api::{self, Flow, Hooks, Registrar, RegistrationContext};

#[allow(dead_code)]
mod energy_block;
mod binding_card;
mod cable;
mod compat;
mod discharger;
mod ender_cell;
mod ender_net;
mod energizing;
mod energy_cell;
mod furnator;
mod hopper;
mod items;
mod kit;
mod magmator;
mod kit_config;
#[allow(dead_code)] // shared by the machines still to port
mod machine;
mod reactor;
mod recipe_types;
#[allow(dead_code)] // shared by the machines still to port
mod screen;
mod solar;
mod tank;
mod thermo;
#[allow(dead_code)] // shared by the machines still to port
mod tier;
mod transmitter;
mod wrench;

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn register(&self, registrar: &mut dyn Registrar, context: &RegistrationContext) {
        // Every recipe type in data/ must be registered, or the game refuses to load.
        kit::recipes::register_raw(registrar, recipe_types::RECIPE_TYPES);
        items::declare(registrar);
        energy_cell::declare(registrar, context);
        furnator::declare(registrar, context);
        magmator::declare(registrar, context);
        thermo::declare(registrar, context);
        solar::declare(registrar, context);
        discharger::declare(registrar, context);
        hopper::declare(registrar, context);
        binding_card::declare(registrar);
        transmitter::declare(registrar, context);
        cable::declare(registrar, context);
        ender_cell::declare(registrar, context);
        energizing::declare(registrar, context);
        reactor::declare_particles(registrar);
        reactor::declare(registrar, context);
        wrench::declare(registrar);
        wrench::declare_orb_item(registrar);
    }

    /// Energy blocks' items keep their energy (`storeToStack`).
    fn block_drops(&self, host: &dyn mod_api::LevelHost, event: &mut mod_api::BlockDropsEvent<'_>) -> Flow {
        energizing::rod_drops(host, event);
        reactor::core_drops(host, event);
        energy_block::block_drops(host, event);
        Flow::Continue
    }

    /// Vanilla's fluid textures for the tanks' gauges.
    fn register_texture_atlases(&self, _: &RegistrationContext, event: &mut mod_api::RegisterTextureAtlasesEvent<'_>) {
        screen::register_fluid_atlas(event);
    }

    /// The energizing orb's and rod's HUD (`HudHandler`).
    fn register_gui_layers(&self, _: &RegistrationContext, event: &mut mod_api::RegisterGuiLayersEvent<'_>) {
        energizing::register_gui_layers(event);
    }

    fn gui_layer_draw(&self, host: &dyn mod_api::ClientHost, event: &mut mod_api::GuiLayerDrawEvent<'_>) {
        energizing::draw_hud(host, event);
    }

    /// `Wrench.removeWithWrench`: sneak-use with a wrench takes a Powah block down.
    fn right_click_block(&self, host: mod_api::HostSide<'_>, event: &mut mod_api::RightClickBlockEvent<'_>) -> Flow {
        wrench::right_click_block(host, event)
    }

    /// `ReactorOverlayHandler`: where a held reactor would go.
    fn render_level_stage(&self, host: &dyn mod_api::ClientHost, event: &mut mod_api::RenderLevelStageEvent<'_>) {
        reactor::draw_overlay(host, event);
    }

    /// `EnderNetwork` is saved data: written with the levels.
    fn level_save(&self, host: &mut dyn mod_api::ServerHost, _: &mut mod_api::LevelSaveEvent<'_>) {
        ender_net::save(&*host);
    }

    fn server_stopping(&self, host: &mut dyn mod_api::ServerHost, _: &mut mod_api::ServerStoppingEvent) {
        ender_net::save(&*host);
    }

    fn server_stopped(&self, _: &mut dyn mod_api::ServerHost, _: &mut mod_api::ServerStoppedEvent) {
        ender_net::unload();
    }
}
