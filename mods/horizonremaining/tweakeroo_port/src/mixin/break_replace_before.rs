// `tweakBreakReplace`: the block about to be mined.
fn tw_break_before(game: &Game<'_>) {
    use mod_tweakeroo_port::{flags, options::tw};
    let target = game.pick().filter(|_| flags::tweak(tw::BREAK_REPLACE)).filter(|hit| {
        !game.res.facts().is_air(game.world.block(hit.pos[0], hit.pos[1], hit.pos[2]))
    });
    flags::breaking(target.map(|hit| (hit.pos, hit.face)));
}
