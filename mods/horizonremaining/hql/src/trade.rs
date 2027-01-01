//! A trade between players: whose side a slot is on, and the coins put in.

use crate::paint::{self, Painter, Rect};
use crate::price;

/// What each side is worth, over the menu at `panel`.
pub fn draw<A>(p: &mut Painter<'_, A>, panel: Rect, names: [&str; 2], values: [f64; 2]) {
    let wide = ((panel[2] - 4.0) / 2.0).floor();
    let top = (panel[1] - 30.0).max(1.0);
    for n in 0..2 {
        let rect = [panel[0] + n as f32 * (panel[2] - wide), top, wide, 27.0];
        p.framed(rect, paint::ORANGE, paint::WINDOW);
        p.centred(names[n], [rect[0], top + 3.0, wide, 11.0], paint::PEACH);
        let value = if values[n] >= 1e6 { crate::data::short(values[n]).to_uppercase() } else { price::coins(values[n]) };
        p.centred(&format!("{value} Coins"), [rect[0], top + 13.0, wide, 11.0], paint::WHITE);
    }
}

/// The other player, from the menu's title: "You                  Someone".
pub fn with(title: &str) -> Option<&str> {
    let name = title.strip_prefix("You     ")?.trim();
    (!name.is_empty() && !name.contains(' ')).then_some(name)
}
/// The player's side, 0, or the other's, 1; none for what is between and under them.
pub fn side(slot: usize) -> Option<usize> {
    match (slot / 9, slot % 9) {
        (0..4, 0..=3) => Some(0),
        (0..4, 5..9) => Some(1),
        _ => None,
    }
}
/// "1.5M coins": how many.
pub fn coins(name: &str) -> Option<f64> {
    let number = name.trim().strip_suffix("coins").or_else(|| name.trim().strip_suffix("coin"))?.trim().replace(',', "");
    let (digits, times) = match number.to_lowercase().chars().last()? {
        'k' => (&number[..number.len() - 1], 1e3),
        'm' => (&number[..number.len() - 1], 1e6),
        'b' => (&number[..number.len() - 1], 1e9),
        _ => (&number[..], 1.0),
    };
    digits.parse::<f64>().ok().map(|n| n * times)
}
