// `itemscaling` scales the pose, then `lowshield` moves a shield in it.
fn held_pose(value: glam::Mat4) -> glam::Mat4 {
    let (scale, lift) = mod_bactromod::held_pose();
    let mut pose = value;
    if scale != 1.0 {
        pose *= glam::Mat4::from_scale(glam::Vec3::splat(scale));
    }
    if lift != 0.0 {
        pose *= glam::Mat4::from_translation(glam::Vec3::new(0.0, lift, 0.0));
    }
    pose
}
