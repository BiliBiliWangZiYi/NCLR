// Hands Hypixel's scoreboard over to HQL and keeps it from showing while HQL's own does. Handed over either way: other parts of HQL read it.
fn hql_sidebar(game: &Game<'_>) -> ::core::ops::ControlFlow<()> {
    use ::core::ops::ControlFlow::{Break, Continue};
    let goes = if ::hql::board_replaces() { Break(()) } else { Continue(()) };
    if !::hql::board_due() {
        return goes;
    }
    let Some(objective) = game.sidebar_objective() else {
        return goes;
    };
    let board = &game.score.board;
    let line = |text: &Text| ::hql::board_line(text.chars().map(|(c, style)| (c, style.color, style.bold == Some(true))));
    let mut entries = board.list_scores(&objective.name);
    entries.retain(|entry| !entry.is_hidden());
    entries.sort_by(|a, b| b.value.cmp(&a.value).then_with(|| a.owner.to_lowercase().cmp(&b.owner.to_lowercase())));
    entries.truncate(15);
    let rows = entries.iter().map(|entry| match board.players_team(&entry.owner) {
        // Hypixel writes before and after the owner, a sign the font has no picture of.
        Some(team) if entry.display.is_none() => {
            let around = team.formatted_name(Text::default());
            let whole = if around.is_empty() { team.formatted_name(entry.owner_name()) } else { around };
            line(&whole.resolve_legacy())
        }
        Some(team) => line(&team.formatted_name(entry.owner_name()).resolve_legacy()),
        None => line(&entry.owner_name().resolve_legacy()),
    });
    ::hql::board_feed(line(&objective.display_text().resolve_legacy()), rows.collect());
    goes
}