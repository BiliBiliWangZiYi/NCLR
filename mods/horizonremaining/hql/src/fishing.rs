//! When to reel in: a big yellow exclamation mark over the bobber.

use mod_api::DrawContext;

/// The sound of a bobber that is pulled under; a cast that lands makes another.
pub const SPLASH: &str = "minecraft:entity.fishing_bobber.splash";
/// How long the mark stays after that sound, in milliseconds.
pub const STAYS: u64 = 1000;

/// Whether the name of something near the bobber is Hypixel's own mark for a fish that bites.
pub fn bites(name: &str) -> bool {
    name.trim() == "!!!"
}
/// Whether a splash there is this bobber's and not the one of a player beside.
pub fn ours(splash: [f64; 3], bobber: [f64; 3]) -> bool {
    (splash[0] - bobber[0]).hypot(splash[2] - bobber[2]) < 0.75 && (splash[1] - bobber[1]).abs() < 2.0
}

/// The mark, a letter a pixel: its outline, and its yellow from where the light comes to the shade.
const MARK: [&str; 17] = [
    ".KKKKKKK.",
    "KHHYYYYSK",
    "KHYYYYYSK",
    "KHYYYYYSK",
    "KHYYYYYSK",
    ".KHYYYSK.",
    ".KHYYYSK.",
    ".KHYYYSK.",
    "..KHYSK..",
    "..KHYSK..",
    "..KKKKK..",
    ".........",
    "..KKKKK..",
    ".KHHYYSK.",
    ".KHYYYSK.",
    ".KYSSSSK.",
    "..KKKKK..",
];
/// Its foot over `at`, on the screen, or over the crosshair when the bobber is out of sight; bigger
/// when the bobber, `away` blocks from the eye, is near. It hops.
pub fn draw(draw: &mut dyn DrawContext, at: Option<[f32; 2]>, away: f64, now: u64) {
    let [w, h] = draw.size();
    let unit = (28.0 / away.max(1.0)).round().clamp(2.0, 4.0) as f32;
    let (wide, tall) = (MARK[0].len() as f32 * unit, MARK.len() as f32 * unit);
    let seen = at.filter(|at| at[0] >= 0.0 && at[0] <= w && at[1] >= 0.0 && at[1] <= h);
    let [x, foot] = seen.unwrap_or([w / 2.0, h / 2.0 - 12.0]);
    let hop = if now / 150 % 2 == 0 { unit } else { 0.0 };
    // Whole on the screen, even when the bobber is at its edge.
    let left = (x - wide / 2.0).clamp(0.0, (w - wide).max(0.0)).round();
    let top = (foot - tall - hop).clamp(0.0, (h - tall).max(0.0)).round();
    for (row, line) in MARK.iter().enumerate() {
        for (n, pixel) in line.chars().enumerate() {
            let colour = match pixel {
                'K' => 0xFF2A_1800,
                'H' => 0xFFFF_F7B0,
                'Y' => 0xFFFF_D92E,
                'S' => 0xFFE0_9410,
                _ => continue,
            };
            draw.fill([left + n as f32 * unit, top + row as f32 * unit, unit, unit], colour);
        }
    }
}