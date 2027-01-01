// A server's enchanting table does not send back the local shelf count;
// fill it in before the station update handles the remote menu.
fn magic_bookcases(game: &mut Game<'_>) {
    crate::game::stations::magic_client::refresh_remote_bookcases(game);
}
