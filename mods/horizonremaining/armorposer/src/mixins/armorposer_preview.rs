// For Horizon: `DrawContext::entity` draws mobs only, and the Java mod's pose and stand lists draw
// armor stands. This module is a child of the game's armor stand module, so it can build a stand's
// vertices with the world renderer's own `ArmorStandRenderer` code.

/// The vertices of a stand loaded from `data`, turned to `body_yaw`, around its feet; the stand's
/// height, or `None` when `data` doesn't load.
pub(crate) fn vertices(
    game: &super::Game<'_>,
    data: &horizon_core::nbt::Compound,
    body_yaw: f32,
    out: &mut Vec<super::Vertex>,
) -> Option<f32> {
    use horizon_core::nbt::Tag;
    let mut tag = data.clone();
    tag.insert("id".into(), Tag::String("minecraft:armor_stand".into()));
    tag.insert("Pos".into(), Tag::List(vec![Tag::Double(0f64.to_bits()); 3]));
    let stand = horizon_client::entity_nbt::armor_stand_from_nbt(&Tag::Compound(tag), u32::MAX)?;
    // setupRotations: 180 - body yaw; the model hangs from its neck, upside down.
    let base = glam::Mat4::from_rotation_y((180.0 - body_yaw).to_radians())
        * glam::Mat4::from_scale(glam::Vec3::new(-1.0, -1.0, 1.0))
        * glam::Mat4::from_translation(glam::Vec3::new(0.0, -1.501, 0.0));
    game.armor_stand_vertices(&stand, base, horizon_client::mobs::render::FULL_BRIGHT, false, None, out);
    Some(stand.box_size().1)
}
