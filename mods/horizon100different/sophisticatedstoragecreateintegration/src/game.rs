//! Thin helpers bridging rules and Horizon host traits.
use mod_api::*;

/// Send a plain chat message to a player.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Format a `CommandSource` feedback reply safely (both console and player sources).
pub fn feedback(host: &mut dyn ServerHost, message: impl Into<String>) {
    let _ = host.commands().feedback(Text::literal(message.into()));
}
