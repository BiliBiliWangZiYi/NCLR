// The decorations of the map a tooltip shows, and every map the client holds.
use super::*;
pub fn decorations(game: &Game<'_>, id: i32) -> Vec<mod_tweakeroo_port::maps::Decoration> {
    let Some(map) = game.maps.data.get(id) else { return Vec::new() };
    map.decorations
        .iter()
        .filter(|d| shown_on_frame(d.sprite))
        .map(|d| mod_tweakeroo_port::maps::Decoration {
            sprite: d.sprite.to_string(),
            at: [f32::from(d.x) / 2.0 + 64.0, f32::from(d.y) / 2.0 + 64.0],
            turn: f32::from(d.rot) * 360.0 / 16.0,
            name: d.name.as_ref().map(|n| horizon_client::component::name_text(n).plain()),
        })
        .collect()
}
pub fn all(game: &Game<'_>) -> Vec<(i32, Vec<u8>)> {
    let mut out = Vec::new();
    game.maps.data.for_each(|id, map| out.push((id, map.colors.to_vec())));
    out
}
pub fn png(file: &std::path::Path, rgba: &[u8]) -> bool {
    let write = || -> Option<()> {
        let mut out = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(file).ok()?), 128, 128);
        out.set_color(png::ColorType::Rgba);
        out.set_depth(png::BitDepth::Eight);
        let mut out = out.write_header().ok()?;
        out.write_image_data(rgba).ok()?;
        out.finish().ok()
    };
    write().is_some()
}
