// OptionsMixin: with Bobby on, the server's view distance doesn't cap the render distance.
fn bobby_distance_effective(game: &Game<'_>, value: i32) -> i32 {
    crate::game::stations::fnr_hit_bobby::render_distance(game, value)
}
