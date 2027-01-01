fn lan_trade_sequences(game: &mut Game<'_>, conn: u32) -> ::core::ops::ControlFlow<()> {
    if crate::game::trading::vt_state::lan_refresh_sequences(game, conn) {
        ::core::ops::ControlFlow::Break(())
    } else {
        ::core::ops::ControlFlow::Continue(())
    }
}
