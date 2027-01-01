//! Small helpers for the game's texts.
use mod_api::Text;
use mod_api::text::TextStyle;

pub const GRAY: u32 = 0xAA_AAAA;
pub const DARK_GRAY: u32 = 0x55_5555;

pub fn coloured(text: Text, color: u32) -> Text {
    let mut style = TextStyle::default();
    style.color = Some(format!("#{color:06X}"));
    text.with_style(style)
}

pub fn say(key: &str) -> Text {
    Text::translate(key, Vec::new())
}

/// At most two decimals, and none that are zero.
pub fn number(value: f64) -> String {
    let text = format!("{value:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

#[cfg(test)]
mod tests {
    #[test]
    fn numbers_lose_their_empty_decimals() {
        assert_eq!([1.5, 15.0, 0.375, 0.0, 100.0].map(super::number), ["1.5", "15", "0.38", "0", "100"]);
    }
}
