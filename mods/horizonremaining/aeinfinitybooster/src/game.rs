//! Thin helpers bridging pure `rules` and Horizon host traits.

use crate::rules;
use mod_api::*;

/// Build the Dimension Card warning tooltip styled dark gray + italic
/// (matching `DimensionCard.appendHoverText` in the original mod).
pub fn dimension_card_tooltip() -> (Text, u32) {
    let mut text = Text::translate_with_fallback(
        rules::DIMENSION_CARD_TOOLTIP_KEY,
        rules::DIMENSION_CARD_TOOLTIP_FALLBACK,
        vec![],
    );
    text.style.color = Some(rules::DARK_GRAY_COLOR.to_string());
    text.style.italic = Some(true);
    (text, rules::DARK_GRAY_ARGB)
}

/// Send feedback text for a mod command, honoring `Commands::feedback`.
pub fn reply(host: &mut dyn ServerHost, message: impl Into<String>) {
    let _ = host.commands().feedback(Text::literal(message.into()));
}

/// Send error feedback text for a mod command, honoring `Commands::failure`.
pub fn fail(host: &mut dyn ServerHost, message: impl Into<String>) {
    let _ = host.commands().failure(Text::literal(message.into()));
}
