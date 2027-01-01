fn skill_mob_killed(player: u128, kind: &str) {
    crate::game::kotost_skilltree::mob_killed(player, kind);
}
