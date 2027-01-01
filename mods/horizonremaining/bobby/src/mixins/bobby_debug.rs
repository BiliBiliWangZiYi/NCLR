// ClientChunkCacheMixin.bobbyDebugString: Bobby's counts, by the client's chunk source lines.
fn bobby_debug(value: (), game: &Game<'_>, d: &mut Displayer) {
    if game.player.is_some()
        && let Some(counts) = mod_bobby::debug_string()
    {
        d.lines(Group::PerformanceImpactors, [format!("Bobby {counts}")]);
    }
    value
}
