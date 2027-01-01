// Right after the game drew the first person arm: with cubes to show, it is drawn again with them
// in its place. The pose is the game's own (`first_person_arm`).
fn skin_cubes_arm(
    game: &Game<'_>,
    left: bool,
    m: glam::Mat4,
    light: u32,
    start: usize,
    out: &mut Vec<Vertex>,
) {
    let Some((skin, r, _, slim)) = game.first_person_arm_skin() else {
        return;
    };
    let Some(arm) = game.res.player_arm(slim, left).as_ref() else {
        return;
    };
    let Some(cubes) = crate::game::remote::skins::skin_cubes_model::arm(game, arm, skin, slim, left)
    else {
        return;
    };
    let z_rot = if left { -0.1 } else { 0.1 };
    let pose = |p: &horizon_client::mobs::Part| {
        let mut pose = p.pose;
        pose[3] = 0.0;
        pose[4] = 0.0;
        pose[5] = if p.name == cubes.name { z_rot } else { 0.0 };
        pose
    };
    out.truncate(start);
    horizon_client::mobs::render_model(&cubes, m, &pose, [r.u0, r.v0, r.u1, r.v1], light, 0, out);
}
