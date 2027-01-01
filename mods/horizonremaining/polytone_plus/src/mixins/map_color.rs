fn block_map_color_override(
    game: &mut Game<'_>,
    state: BlockStateId,
) -> ::core::ops::ControlFlow<u8> {
    let block_name: &str = &game.res.facts().get(state).name;
    if let ::core::option::Option::Some(color) =
        polytone_plus::override_map_color(block_name, &MAP_COLORS)
    {
        return ::core::ops::ControlFlow::Break(color);
    }
    ::core::ops::ControlFlow::Continue(())
}
