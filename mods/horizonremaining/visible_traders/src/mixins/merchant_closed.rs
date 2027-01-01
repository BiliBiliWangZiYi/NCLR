fn merchant_closed(game: &mut Game<'_>, state: &mut MerchantState) {
    crate::game::trading::vt_state::discard_sequences(game, &mut state.session);
}
