// Skeleton helper for [[native.mixin]] pluto-block-exp
// (break_block_as_player, MODIFY_VARIABLE on the `sampled_xp` store). The
// real body asks the block experience provider (support module
// pluto_block_exp_access, declared in this manifest) for the replacement.
fn pluto_block_exp(value: u32, game: &mut Game<'_>, pos: [i32; 3]) -> u32 {
    value
}
