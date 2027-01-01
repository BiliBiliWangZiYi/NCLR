// `MixinClientPacketListener`: the server's answers to the vanilla tag queries, and the operator level.
fn tw_sync_packets(packet: &C) {
    match packet {
        C::TagQuery(p) => mod_tweakeroo_port::servux::sync().query(p.transaction, &p.tag, mod_tweakeroo_port::servux::now()),
        C::Commands(_) => mod_tweakeroo_port::servux::sync().commands(mod_tweakeroo_port::servux::now()),
        _ => {}
    }
}
