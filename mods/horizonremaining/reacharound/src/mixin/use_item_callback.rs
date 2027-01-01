fn reacharound_use_item(game: &mut Game<'_>, hand: Hand) -> ::core::ops::ControlFlow<bool> {
    crate::game::remote::use_item::reacharound_game_client::use_item_callback(game, hand)
}
