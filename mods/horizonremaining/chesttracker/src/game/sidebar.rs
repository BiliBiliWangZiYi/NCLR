// `ScoreboardUtils`: the sidebar's title and rows as text, in the order they show.

use super::*;

pub(in crate::game) fn read(game: &Game<'_>) {
    let Some(objective) = game.sidebar_objective() else { return mod_chesttracker::set_sidebar(None) };
    let board = &game.score.board;
    let mut entries: Vec<_> = board.list_scores(&objective.name).into_iter().filter(|e| !e.is_hidden()).collect();
    entries.sort_by(|a, b| b.value.cmp(&a.value).then_with(|| a.owner.to_lowercase().cmp(&b.owner.to_lowercase())));
    entries.truncate(15);
    let row = |owner: &str, name| match board.players_team(owner) {
        Some(team) => team.formatted_name(name),
        None => name,
    };
    let rows = entries.iter().map(|e| row(&e.owner, e.owner_name()).plain()).collect();
    mod_chesttracker::set_sidebar(Some((objective.display_text().plain(), rows)));
}
