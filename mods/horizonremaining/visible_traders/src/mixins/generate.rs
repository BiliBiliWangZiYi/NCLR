fn generate(game: &mut Game<'_>) {
    let mob = {
        let Some(m) = game.station.as_ref().and_then(|s| s.merchant.as_ref()) else {
            return;
        };
        let Some(mob) = m.mob else {
            return;
        };
        mob
    };
    crate::game::trading::vt_state::on_open(game, mob);
}
