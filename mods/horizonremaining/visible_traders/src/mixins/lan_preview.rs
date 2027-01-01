fn lan_preview(game: &mut Game<'_>, conn: u32, gm: &mut GuestMerchant) {
    let mob = gm.merchant.mob;
    crate::game::trading::vt_state::lan_send_previews(
        game,
        conn,
        mob,
        &mut gm.merchant.session,
        gm.window,
    );
}
