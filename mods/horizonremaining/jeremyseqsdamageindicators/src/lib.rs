//! JeremySeq's Damage Indicators for Horizon: 2.3.1 (MIT), translated.
//!
//! | Java | Rust |
//! | --- | --- |
//! | `config/DamageIndicatorsConfig`, `events/ConfigReloader` | `src/config.rs` |
//! | `overlays/IndicatorOverlay`, `DirectionalIndicatorImages`, the HUD element | `src/overlay.rs` |
//! | `events/DamageHandler`, `damage_text/*`, `mixin/PlayerAttackMixin` | `src/mixin/game.rs` |

pub mod config;
pub mod overlay;

use std::sync::atomic::{AtomicU32, Ordering};

use mod_api::{
    self, ClientHost, ClientTickPostEvent, GuiLayer, GuiLayerDrawEvent, GuiLayerPlacement, Hooks,
    RegisterGuiLayersEvent, RegistrationContext,
};

pub const MODID: &str = "jeremyseqsdamageindicators";

#[derive(Default)]
struct DamageIndicators;

static TICKS: AtomicU32 = AtomicU32::new(0);

#[mod_api::horizon_mod]
impl Hooks for DamageIndicators {
    fn register_gui_layers(&self, _context: &RegistrationContext, event: &mut RegisterGuiLayersEvent<'_>) {
        event.layers.push(GuiLayer { id: format!("{MODID}:indicator_overlay"), placement: GuiLayerPlacement::AboveAll });
    }

    fn gui_layer_draw(&self, host: &dyn ClientHost, event: &mut GuiLayerDrawEvent<'_>) {
        if event.layer == format!("{MODID}:indicator_overlay") {
            overlay::render(host, event.draw);
        }
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        // `ConfigReloader`: once a second.
        if TICKS.fetch_add(1, Ordering::Relaxed) % 20 == 0 {
            config::tick(host);
        }
    }
}
