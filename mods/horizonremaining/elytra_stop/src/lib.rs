//! Elytra Stop: press Space (Jump) while gliding to cancel elytra flight immediately,
//! matching Minecraft Bedrock Edition.
//!
//! The wrapper detects a fresh Jump before the original tick and stops gliding after it.
//! Double-tap-W sprint is completely unaffected because `movement_input` is not used.

use std::sync::atomic::{AtomicBool, Ordering};

use mod_api::{
    ClientHost, ClientTickPostEvent, Hooks, Registrar, RegistrationContext, SettingChangedEvent,
    SettingSpec,
};

const MOD_ID: &str = "elytra_stop";
const SETTING_ENABLED: &str = "enabled";

static ENABLED: AtomicBool = AtomicBool::new(false);
static PREV_JUMP: AtomicBool = AtomicBool::new(false);
static STOP_PENDING: AtomicBool = AtomicBool::new(false);

pub fn is_enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// Records the current jump state and returns the previous tick's jump state.
pub fn swap_jump(down: bool) -> bool {
    PREV_JUMP.swap(down, Ordering::Relaxed)
}

pub fn set_stop_pending(pending: bool) {
    STOP_PENDING.store(pending, Ordering::Relaxed);
}

pub fn take_stop_pending() -> bool {
    STOP_PENDING.swap(false, Ordering::Relaxed)
}

#[derive(Default)]
struct ElytraStopMod;

#[mod_api::horizon_mod]
impl Hooks for ElytraStopMod {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        let _ = r.register_setting(
            SettingSpec::toggle(SETTING_ENABLED, "Stop Elytra with Space", false)
                .tooltip("Press Jump (Space) again while gliding to fold your elytra, like Bedrock Edition."),
        );
    }

    fn setting_changed(&self, host: &mut dyn ClientHost, event: &mut SettingChangedEvent<'_>) {
        if event.key == SETTING_ENABLED {
            ENABLED.store(
                host.setting_bool(SETTING_ENABLED).unwrap_or(false),
                Ordering::Relaxed,
            );
        }
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        ENABLED.store(
            host.on(MOD_ID) && host.setting_bool(SETTING_ENABLED).unwrap_or(false),
            Ordering::Relaxed,
        );
        if host.local_player().is_none() {
            PREV_JUMP.store(false, Ordering::Relaxed);
            STOP_PENDING.store(false, Ordering::Relaxed);
        }
    }
}
