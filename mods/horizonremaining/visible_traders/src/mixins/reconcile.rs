fn reconcile(
    result: (Box<merchant::Session>, Vec<usize>),
    game: &mut Game<'_>,
    mob: Option<u32>,
) -> (Box<merchant::Session>, Vec<usize>) {
    let (session, traded) = result;
    if let Some(id) = mob {
        crate::game::trading::vt_state::reconcile(game, id, &session);
    }
    (session, traded)
}
