// As a sign closes, writes on it what was searched for in HQL's own box, or chosen beside it: the game
// then sends its lines as it always does.
fn hql_sign_search(game: &mut Game<'_>) {
    let Some(edit) = game.sign_edit.as_mut() else { return };
    for (n, text) in ::hql::sign_lines() {
        if let Some(line) = edit.lines.get_mut(n) {
            *line = text;
        }
    }
}
