fn ensure_offers(game: &mut Game<'_>, index: usize) {
    crate::game::trading::vt_state::invalidate_unset(game, index);
}
