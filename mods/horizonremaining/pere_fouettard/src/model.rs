//! The Père Fouettard's model on Horizon's `MeshDefinition` (docs/native-mods.md,
//! "Mobs drawn by a mod"): a thin, stooped figure 2.6 blocks tall, with a
//! beard, a coat skirt, a jute sack on its back and switches in its right
//! hand. Its own design; the 64x64 texture is drawn by `tools/make_textures.py`.
//! Pixels as in vanilla models: +y down, the feet at y = 24.
use mod_api::{CubeListBuilder, LayerDefinition, MeshDefinition, PartPose};

pub const TEXTURE: &str = "pere_fouettard:entity/pere_fouettard";

/// The forward stoop of the body, in radians.
pub const STOOP: f32 = 0.35;

pub fn layer() -> LayerDefinition {
    let mut mesh = MeshDefinition::new();
    let root = mesh.root();
    // Hips at y = 5: 19-pixel legs reach the ground.
    let body = mesh.add_or_replace_child(
        root,
        "body",
        CubeListBuilder::create()
            .tex_offs(0, 16)
            .add_box([-4.0, -14.0, -2.0], [8.0, 14.0, 4.0]),
        PartPose::offset_and_rotation(0.0, 5.0, 0.0, STOOP, 0.0, 0.0),
    );
    let head = mesh.add_or_replace_child(
        body,
        "head",
        CubeListBuilder::create()
            .tex_offs(0, 0)
            .add_box([-4.0, -8.0, -4.0], [8.0, 8.0, 8.0]),
        PartPose::offset_and_rotation(0.0, -14.0, -1.0, -STOOP, 0.0, 0.0),
    );
    mesh.add_or_replace_child(
        head,
        "beard",
        CubeListBuilder::create()
            .tex_offs(32, 0)
            .add_box([-3.0, 0.0, -1.0], [6.0, 6.0, 2.0]),
        PartPose::offset_and_rotation(0.0, -2.0, -4.0, 0.0, 0.0, 0.0),
    );
    mesh.add_or_replace_child(
        body,
        "sack",
        CubeListBuilder::create()
            .tex_offs(0, 38)
            .add_box([-4.0, -5.0, 0.0], [8.0, 10.0, 6.0]),
        PartPose::offset_and_rotation(0.0, -9.0, 2.0, 0.15, 0.0, 0.0),
    );
    let right_arm = mesh.add_or_replace_child(
        body,
        "right_arm",
        CubeListBuilder::create()
            .tex_offs(24, 16)
            .add_box([-2.0, -1.0, -1.5], [3.0, 16.0, 3.0]),
        PartPose::offset_and_rotation(-5.0, -13.0, 0.0, -STOOP, 0.0, 0.0),
    );
    mesh.add_or_replace_child(
        body,
        "left_arm",
        CubeListBuilder::create()
            .tex_offs(24, 16)
            .mirror()
            .add_box([-1.0, -1.0, -1.5], [3.0, 16.0, 3.0]),
        PartPose::offset_and_rotation(5.0, -13.0, 0.0, -STOOP, 0.0, 0.0),
    );
    mesh.add_or_replace_child(
        right_arm,
        "switches",
        CubeListBuilder::create()
            .tex_offs(48, 16)
            .add_box([-0.5, -10.0, -0.5], [1.0, 10.0, 1.0]),
        PartPose::offset_and_rotation(-0.5, 14.0, -1.0, -1.2, 0.0, 0.0),
    );
    mesh.add_or_replace_child(
        root,
        "skirt",
        CubeListBuilder::create()
            .tex_offs(28, 38)
            .add_box([-4.5, 0.0, -2.5], [9.0, 8.0, 5.0]),
        PartPose::offset_and_rotation(0.0, 5.0, 0.0, 0.0, 0.0, 0.0),
    );
    mesh.add_or_replace_child(
        root,
        "right_leg",
        CubeListBuilder::create()
            .tex_offs(36, 16)
            .add_box([-1.5, 0.0, -1.5], [3.0, 19.0, 3.0]),
        PartPose::offset_and_rotation(-2.0, 5.0, 0.0, 0.0, 0.0, 0.0),
    );
    mesh.add_or_replace_child(
        root,
        "left_leg",
        CubeListBuilder::create()
            .tex_offs(36, 16)
            .mirror()
            .add_box([-1.5, 0.0, -1.5], [3.0, 19.0, 3.0]),
        PartPose::offset_and_rotation(2.0, 5.0, 0.0, 0.0, 0.0, 0.0),
    );
    LayerDefinition::create(mesh, 64, 64)
}
