// `MixinBlockItem_easyPlace`: the placed block takes the state the accurate placement
// protocol asked for. The engine ignores a state of any other block.
fn tw_protocol_state(context: &horizon_world::level::PlacementContext, answer: &mut Option<Option<BlockStateId>>) {
    let past = context.hit.x - f64::from(context.pos.x);
    let x = match mod_tweakeroo_port::placement::packet() {
        Some(x) if past < 2.0 => x,
        _ => context.hit.x,
    };
    if x - f64::from(context.pos.x) < 2.0 {
        return;
    }
    let place = [context.pos.x, context.pos.y, context.pos.z];
    if let Some(wanted) = mod_tweakeroo_port::placement::expected(place, x) {
        *answer = Some(Some(BlockStateId(wanted)));
    }
}
