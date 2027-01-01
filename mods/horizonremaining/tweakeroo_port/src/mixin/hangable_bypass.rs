// `tweakHangableEntityBypass`: item frames and paintings are looked through.
fn tw_hangable_bypass(game: &Game<'_>, value: Option<(f64, Option<i32>)>) -> Option<(f64, Option<i32>)> {
    use mod_tweakeroo_port::{flags, options::tw};
    if !flags::tweak(tw::HANGABLE_ENTITY_BYPASS)
        || game.remote_shift_down() != flags::bool("hangableEntityBypassInverse")
    {
        return value;
    }
    value.filter(|hit| {
        let Some(id) = hit.1.map(|id| id as u32) else { return true };
        !game.item_frames.iter().any(|f| f.id == id) && !game.paintings.iter().any(|p| p.id == id)
    })
}
