// IntegratedServerMixin: the "Singleplayer Server View Distance" option.
fn bobby_server_distance(flags: &Flags) {
    crate::game::stations::fnr_hit_bobby::server_distance(&flags.render_distance);
}
