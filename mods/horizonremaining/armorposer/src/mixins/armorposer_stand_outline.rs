// For Horizon: armor stands are never outlined there, so a glowing one (the mod's list and locate,
// its debug entry, or the game's `Glowing`) is added to the outline pass, posed as
// `armor_stand_geometry` draws it. Run once a frame, after the entity pass.
fn armorposer_stand_outline(game: &Game<'_>, camera: ::glam::DVec3, alpha: f64) {
    for a in &game.armor_stands {
        let vanilla = game.tracked_entity_glowing(a.id).then_some(0xFF_FFFF);
        let Some(rgb) = game.entity_outline(a.id, "minecraft:armor_stand", vanilla) else {
            continue;
        };
        if game.hides_as_camera(a.id) {
            continue;
        }
        let at = a.render_position(alpha);
        let p = ::glam::DVec3::new(at.x, at.y, at.z) - camera;
        let wiggle = (game.world.game_time - a.last_hit) as f32 + alpha as f32;
        let wobble = if wiggle < 5.0 {
            (wiggle / 1.5 * ::std::f32::consts::PI).sin() * 3.0
        } else {
            0.0
        };
        let base = ::glam::Mat4::from_translation(p.as_vec3())
            * ::glam::Mat4::from_scale(::glam::Vec3::splat(a.scale))
            * ::glam::Mat4::from_rotation_y((180.0 - a.render_yaw(alpha as f32) + wobble).to_radians())
            * ::glam::Mat4::from_scale(::glam::Vec3::new(-1.0, -1.0, 1.0))
            * ::glam::Mat4::from_translation(::glam::Vec3::new(0.0, -1.501, 0.0));
        // An invisible stand still shows the outline of its body.
        let mut stand = a.clone();
        stand.invisible = false;
        let mut vertices = Vec::new();
        game.armor_stand_vertices(&stand, base, 240 | 240 << 8, false, None, &mut vertices);
        game.mark_outline(&vertices, rgb);
    }
}
