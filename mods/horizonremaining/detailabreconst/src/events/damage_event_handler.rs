//! `com.redlimerl.detailab.events.DamageEventHandler`: handles damage to trigger the thorns animation.

use std::sync::Mutex;

use crate::detail_armor_bar;
use crate::loaders::platform;
use crate::mc::{self, Player};
use crate::render::armor_bar_renderer;
use crate::render::armor_bar_utils;

/// Last health value to detect changes.
static LAST_HEALTH: Mutex<f32> = Mutex::new(-1.0);

/// Register the event handlers.
pub fn register() {
    // Monitor player health changes each tick to detect damage.
    platform::register_client_tick(|client| {
        let mut last_health = LAST_HEALTH.lock().unwrap();
        if let Some(player) = Player::local(client) {
            let current_health = player.get_health();
            // If health decreased, player took damage - update thorns timestamp.
            if *last_health > current_health && *last_health != -1.0 && has_thorns(&player) {
                *armor_bar_renderer::LAST_THORNS.lock().unwrap() = detail_armor_bar::get_ticks();
            }
            *last_health = current_health;
        } else {
            *last_health = -1.0;
        }
    });
}

/// Check if player has any armor with thorns enchantment.
fn has_thorns(player: &Player) -> bool {
    armor_bar_utils::get_armor_items(player)
        .iter()
        .flatten()
        .any(|item| mc::enchantments_for_crafting(Some(item)).iter().any(|(e, _)| e == "minecraft:thorns"))
}

