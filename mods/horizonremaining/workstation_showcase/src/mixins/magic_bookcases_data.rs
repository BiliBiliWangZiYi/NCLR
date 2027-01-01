// A server's enchanting menu data arrives right after the screen opens; count
// the local shelves then too, so the open menu already reports `bookcases`.
fn magic_bookcases_data(game: &mut Game<'_>) {
    crate::game::stations::magic_client::refresh_remote_bookcases(game);
}
