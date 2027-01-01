// `tweakRenderInvisibleEntities` (`MixinEntity.isInvisibleTo` returns false): while entities are
// drawn, an invisible one is seen as a spectator sees it.
fn tw_seen_invisible(value: bool) -> bool {
    value || mod_tweakeroo_port::flags::sees_invisible()
}
