//! Thin helpers bridging `rules.rs` and Horizon host traits.
use mod_api::*;

/// Build a translated `Text` component with literal string arguments.
pub fn translate(key: &str, args: &[&str]) -> Text {
    Text::translate(key, args.iter().map(|a| Text::literal(*a)).collect())
}

/// Send a plain chat message to a player.
#[allow(dead_code)]
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}
