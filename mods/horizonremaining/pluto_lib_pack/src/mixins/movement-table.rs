// Skeleton helper for [[native.mixin]] movement-table
// (api_values::block_state::bind, RETURN). The real body runs the bound
// movement table through PlutoLib's movement registry
// (pluto_movement::apply_bound). The signature spells the OLD target's
// types (horizon_world MovementProperties::bind); the retargeted
// function's signature in build 4dc6455d is unverified.
fn pluto_movement_table(value: io::Result<BoundMovementProperties>, properties: &MovementProperties<'_>) -> io::Result<BoundMovementProperties> {
    value
}
