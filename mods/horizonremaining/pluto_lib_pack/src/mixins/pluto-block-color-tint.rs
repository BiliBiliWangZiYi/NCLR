// Skeleton helper for [[native.mixin]] block-color-world-tint
// (Mesher::mesh, MODIFY_VARIABLE on the `tint` store). The real body asks
// the block-colour table (the pluto_block_colors support module) for the
// world tint; the module's placement in this build is blocked (render-crate
// destination), so the skeleton passes the value through.
fn tint(value: Option<u32>, mesher: &Mesher<'_>, id: u32, world: BlockPos, face: &BakedFace) -> Option<u32> {
    value
}
