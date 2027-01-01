fn merge(game: &Game<'_>, offers: Vec<MerchantOffer>) -> Vec<MerchantOffer> {
    crate::game::trading::vt_state::merge(game, offers)
}
