// The enchanting power around a table, with lenient bookshelves: a shelf two
// blocks out counts unless the block half way is a full block. With
// `lenient_bookshelves = false` the original vanilla count runs instead.
fn magic_power(game: &Game<'_>, pos: [i32; 3]) -> core::ops::ControlFlow<i32> {
    if !mod_workstation_showcase::easy_magic().lenient_bookshelves {
        return core::ops::ControlFlow::Continue(());
    }
    core::ops::ControlFlow::Break(crate::game::stations::magic_client::power(game, pos))
}
