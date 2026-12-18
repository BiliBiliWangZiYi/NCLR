//! Legacy PvP (1.8): use a sword to block, and take the modern attack
//! cooldown out of the sword's presentation.
//!
//! On Hypixel's 1.8-based Bed Wars, the server already resolves modern
//! clients with 1.8 combat rules. This client-side mod supplies the two
//! pieces the client still has to do:
//!
//! 1. Grant every `minecraft:swords` item the `shield_block` item ability, so
//!    holding use with a sword enters the engine's blocking state and sends
//!    the use it would send for a 1.8 sword. The engine already gives such an
//!    item the BLOCK use animation and the sword blocking pose.
//! 2. Hide the attack indicator: the hotbar hook answers fully charged for
//!    frames it draws, and the vanilla Attack Indicator option is set to Off
//!    for the time a world is open (including the crosshair mode, which has
//!    no mod hook). The old option is restored when the mod is switched off
//!    or the world closes.
//!
//! It sends no packet of its own, changes no reach, damage, knockback or
//! timing rule and does not act for the player. For the complete 1.8 first-
//! person look, also turn on Horizon Settings > PvP & HUD > Combat feel:
//! Legacy (1.8.9).
use mod_api::{
    CanPerformActionEvent, ClientHost, ClientOption, ClientOptionValue, ClientTickPreEvent, Hooks,
    Host, HotbarAttackIndicatorProgressEvent, ItemPart, Registrar, RegistrationContext,
};
use std::sync::atomic::{AtomicI32, Ordering};

const ID: &str = "legacy_pvp";
const SHIELD_BLOCK: &str = "shield_block";
/// The attack indicator value read before the mod changed it, or -1 when the
/// mod has not changed it in this process.
static SAVED_ATTACK_INDICATOR: AtomicI32 = AtomicI32::new(-1);

/// A sword can perform the engine's `shield_block` ability. The engine's own
/// `blocks_attacks` component still wins when a server (Hypixel does this)
/// sends one: this part only makes the sword eligible when it did not.
struct SwordBlock;

#[mod_api::horizon_part]
impl ItemPart for SwordBlock {
    fn can_perform_action(&self, _: &dyn Host, event: &mut CanPerformActionEvent<'_>) {
        if event.ability == SHIELD_BLOCK {
            event.can_perform = true;
        }
    }
}

#[derive(Default)]
pub struct Mod;

impl Mod {
    /// Keep the vanilla Attack Indicator off while a world is open, saving its
    /// previous value so leaving the world or switching the mod off restores
    /// it. Doing this only around play also leaves the title screen untouched.
    fn hide_attack_indicator(host: &mut dyn ClientHost) {
        let on = host.on(ID);
        let playing = host.playing();
        if !on || !playing {
            let saved = SAVED_ATTACK_INDICATOR.swap(-1, Ordering::Relaxed);
            if saved >= 0 {
                let _ = host.set_client_option(
                    ClientOption::AttackIndicator,
                    ClientOptionValue::Int(saved),
                );
            }
            return;
        }
        let current = host.gui_options().attack_indicator;
        if current != 0 {
            // Only remember the first value: a later non-zero value is ours
            // from the previous tick until the option has been applied.
            let _ = SAVED_ATTACK_INDICATOR.compare_exchange(
                -1,
                i32::from(current),
                Ordering::Relaxed,
                Ordering::Relaxed,
            );
            let _ = host.set_client_option(ClientOption::AttackIndicator, ClientOptionValue::Int(0));
        }
    }
}

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn register(&self, registrar: &mut dyn Registrar, _: &RegistrationContext) {
        // The vanilla item tag covers every wood/stone/iron/golden/diamond/
        // netherite/copper sword, including modded swords using minecraft's
        // item type.
        registrar.item_part_tag("minecraft:swords", SwordBlock);
    }

    fn client_tick_pre(&self, host: &mut dyn ClientHost, _: &mut ClientTickPreEvent) {
        Self::hide_attack_indicator(host);
    }

    fn hotbar_attack_indicator_progress(
        &self,
        host: &dyn ClientHost,
        event: &mut HotbarAttackIndicatorProgressEvent,
    ) {
        // Backup for the frames before the option write above is applied and
        // for a user who switches Attack Indicator back on mid-game.
        if host.on(ID) {
            event.progress = 1.0;
        }
    }
}
