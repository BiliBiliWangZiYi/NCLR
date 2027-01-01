// The power count above, plus a third of the books in the chiseled bookshelves
// selected by `chiseled_bookshelf_enchanting_power` (NONE/FACING/ALL).
fn magic_chiseled(value: i32, game: &Game<'_>, pos: [i32; 3]) -> i32 {
    value + crate::game::stations::magic_client::chiseled_power(game, pos)
}
