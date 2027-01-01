// `MixinServerGamePacketListenerImpl_easyPlace`: a placement protocol hit passes the server's
// position check (`itemUsePacketCheckBypass`).
fn tw_hit_check(
    game: &mut Game<'_>,
    conn: u32,
    gi: usize,
    hit: &Hit,
    hand: Hand,
) -> ::core::ops::ControlFlow<Result<bool, ActionRefused>> {
    let Some(x) = mod_tweakeroo_port::placement::packet_x(hit.pos[0], hit.point[0]) else {
        return ::core::ops::ControlFlow::Continue(());
    };
    let mut near = hit.clone();
    near.point[0] = x;
    let done = game.guest_use_item_on(conn, gi, near, hand);
    mod_tweakeroo_port::placement::packet_done();
    ::core::ops::ControlFlow::Break(done)
}
