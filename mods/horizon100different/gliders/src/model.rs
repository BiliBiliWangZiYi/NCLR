// SPDX-License-Identifier: GPL-3.0-or-later
// A port to Horizon of Gliders by Jeryn99 and contributors (https://github.com/Jeryn99/Gliders).
// The paraglider's and the X-Wing's boxes are the original's GliderModel and XWingModel.

//! The shapes drawn: the paraglider, the X-Wing, and the pilot hanging from them.

use crate::anim::CanopyPose;
use mod_api::{
    CubeDeformation, CubeListBuilder, LayerDefinition, MeshDefinition, ModelPart, PartPose,
};

fn boxed(u: i32, v: i32, origin: [f32; 3], size: [f32; 3], grow: f32) -> CubeListBuilder {
    CubeListBuilder::create()
        .tex_offs(u, v)
        .add_box_with(origin, size, CubeDeformation::new(grow))
}

fn mirrored(u: i32, v: i32, origin: [f32; 3], size: [f32; 3], grow: f32) -> CubeListBuilder {
    CubeListBuilder::create()
        .tex_offs(u, v)
        .mirror()
        .add_box_with(origin, size, CubeDeformation::new(grow))
}

fn empty() -> CubeListBuilder {
    CubeListBuilder::create()
}

fn at(x: f32, y: f32, z: f32) -> PartPose {
    PartPose::offset(x, y, z)
}

fn turned(x: f32, y: f32, z: f32, turn: [f32; 3]) -> PartPose {
    PartPose::offset_and_rotation(x, y, z, turn[0], turn[1], turn[2])
}

fn rolled(x: f32, y: f32, z: f32, roll: f32) -> PartPose {
    PartPose::offset_and_rotation(x, y, z, 0.0, 0.0, roll)
}

pub fn paraglider() -> ModelPart {
    let mut mesh = MeshDefinition::new();
    let root = mesh.root();
    let glider = mesh.add_or_replace_child(root, "Glider", empty(), at(0.0, 26.8, 0.0));
    mesh.add_or_replace_child(
        glider,
        "CentreBrace",
        boxed(75, 17, [-1.0, -0.1, -8.0], [2.0, 1.0, 16.0], 0.0),
        at(0.0, -10.0, 0.0),
    );

    let right = mesh.add_or_replace_child(glider, "RMain", empty(), at(0.0, -17.0, 0.0));
    mesh.add_or_replace_child(
        right,
        "RMain_r1",
        boxed(0, 0, [-13.0, 0.0, -0.25], [13.0, 0.0, 25.0], 0.0),
        rolled(0.0, 0.0, -7.75, -0.3927),
    );
    let right_strut = mesh.add_or_replace_child(right, "RStrut", empty(), at(-12.0, 5.0, 0.0));
    mesh.add_or_replace_child(
        right_strut,
        "RExtension_r1",
        mirrored(0, 28, [-6.1166, -0.0788, -0.25], [6.0, 0.0, 19.0], -0.01),
        rolled(0.0, 0.0, -7.75, 0.3927),
    );
    mesh.add_or_replace_child(
        right_strut,
        "RStruts_r1",
        boxed(0, 50, [-0.1166, -0.5788, -0.25], [12.0, 1.0, 16.0], -0.01),
        rolled(0.0, 0.0, -7.75, 0.2182),
    );
    let right_arm = mesh.add_or_replace_child(right, "RArm", empty(), at(-12.0, 5.0, 0.0));
    mesh.add_or_replace_child(
        right_arm,
        "RPole_r1",
        boxed(48, 25, [-13.5, -0.5, -0.25], [1.0, 1.0, 25.0], 0.0),
        rolled(12.0, -5.0, -7.75, -0.3927),
    );
    mesh.add_or_replace_child(
        right_arm,
        "RBack_r1",
        mirrored(49, 87, [0.0, -0.0272, 15.75], [0.0, 5.0, 9.0], 0.0),
        rolled(0.0, 0.0, -7.75, -0.3927),
    );
    mesh.add_or_replace_child(
        right_arm,
        "RMain_r2",
        mirrored(58, 64, [-1.9134, 4.5922, -0.25], [1.0, 13.0, 16.0], 0.0),
        rolled(0.0, -5.0, -7.75, -0.3927),
    );
    let right_brace = mesh.add_or_replace_child(right_arm, "RBrace", empty(), at(2.0, 2.4, 0.0));
    mesh.add_or_replace_child(
        right_brace,
        "RBrace_r1",
        mirrored(0, 67, [-0.2687, -0.5127, -16.0], [4.0, 1.0, 16.0], -0.02),
        rolled(0.0, 0.0, 8.0, -0.3927),
    );

    let left = mesh.add_or_replace_child(glider, "LMain", empty(), at(0.0, -17.0, 0.0));
    mesh.add_or_replace_child(
        left,
        "LMain_r1",
        mirrored(0, 0, [0.0, 0.0, -0.25], [13.0, 0.0, 25.0], 0.0),
        rolled(0.0, 0.0, -7.75, 0.3927),
    );
    let left_strut = mesh.add_or_replace_child(left, "LStrut", empty(), at(12.0, 5.0, -7.75));
    mesh.add_or_replace_child(
        left_strut,
        "LExtension_r1",
        mirrored(12, 28, [0.1166, -0.0788, -0.25], [6.0, 0.0, 19.0], -0.01),
        rolled(0.0, 0.0, 0.0, -0.3927),
    );
    mesh.add_or_replace_child(
        left_strut,
        "LStruts_r1",
        boxed(51, 0, [-11.8834, -0.5788, -0.25], [12.0, 1.0, 16.0], -0.01),
        rolled(0.0, 0.0, 0.0, -0.2182),
    );
    let left_arm = mesh.add_or_replace_child(left, "LArm", empty(), at(12.0, 5.0, 0.0));
    mesh.add_or_replace_child(
        left_arm,
        "LPole_r1",
        mirrored(48, 25, [12.5, -0.5, -0.25], [1.0, 1.0, 25.0], 0.0),
        rolled(-12.0, -5.0, -7.75, 0.3927),
    );
    mesh.add_or_replace_child(
        left_arm,
        "LBack_r1",
        boxed(49, 87, [0.0, -0.0272, 15.75], [0.0, 5.0, 9.0], 0.0)
            .tex_offs(58, 64)
            .add_box_with([-1.0, -0.0272, -0.25], [1.0, 13.0, 16.0], CubeDeformation::new(0.0)),
        rolled(0.0, 0.0, -7.75, 0.3927),
    );
    let left_brace = mesh.add_or_replace_child(left_arm, "LBrace", empty(), at(-2.0, 2.4, 0.0));
    mesh.add_or_replace_child(
        left_brace,
        "LBrace_r1",
        boxed(0, 67, [-3.7313, -0.5127, -16.0], [4.0, 1.0, 16.0], -0.02),
        rolled(0.0, 0.0, 8.0, 0.3927),
    );

    LayerDefinition::create(mesh, 128, 128).bake_root()
}

/// Moves a paraglider's parts from rest to `pose`.
pub fn pose_paraglider(root: &mut ModelPart, pose: &CanopyPose) {
    root.reset_all_poses();
    let Some(glider) = root.get_child_mut("Glider") else {
        return;
    };
    glider.offset_pos([0.0, pose.glider_drop, 0.0]);
    glider.offset_rotation([pose.glider_pitch, 0.0, 0.0]);
    if let Some(brace) = glider.get_child_mut("CentreBrace") {
        brace.offset_pos([0.0, pose.centre_brace_drop, 0.0]);
    }
    let sides = [
        ("RMain", "RStrut", "RArm", "RBrace", pose.right_main, pose.right_strut, pose.right_arm, pose.right_brace),
        ("LMain", "LStrut", "LArm", "LBrace", pose.left_main, pose.left_strut, pose.left_arm, pose.left_brace),
    ];
    for (main, strut, arm, brace, main_turn, strut_turn, arm_turn, brace_turn) in sides {
        let Some(main) = glider.get_child_mut(main) else {
            continue;
        };
        main.offset_rotation([0.0, 0.0, main_turn]);
        if let Some(strut) = main.get_child_mut(strut) {
            strut.offset_rotation([0.0, 0.0, strut_turn]);
        }
        if let Some(arm) = main.get_child_mut(arm) {
            arm.offset_rotation([0.0, 0.0, arm_turn]);
            if let Some(brace) = arm.get_child_mut(brace) {
                brace.offset_rotation([0.0, 0.0, brace_turn]);
            }
        }
    }
}

/// Boxes as `(u, v, origin, size)`, all on one part.
fn boxes(list: &[(i32, i32, [f32; 3], [f32; 3])]) -> CubeListBuilder {
    let mut cubes = CubeListBuilder::create();
    for &(u, v, origin, size) in list {
        cubes = cubes.tex_offs(u, v).add_box_with(origin, size, CubeDeformation::new(0.0));
    }
    cubes
}

/// One wing of the X-Wing: `side` is 1 for the left, -1 for the right.
fn xwing_wing(side: f32) -> CubeListBuilder {
    let x = |left: f32, width: f32| if side > 0.0 { left } else { -left - width };
    boxes(&[
        (23, 0, [x(0.0, 11.0), -0.5, -4.0], [11.0, 1.0, 9.0]),
        (48, 48, [x(11.0, 2.0), -1.0, -5.0], [2.0, 2.0, 11.0]),
        (0, 13, [x(11.0, 2.0), -1.0, -14.0], [2.0, 2.0, 1.0]),
        (44, 10, [x(11.5, 1.0), -0.5, -16.0], [1.0, 1.0, 11.0]),
        (0, 0, [x(13.0, 1.0), -0.5, -4.0], [1.0, 1.0, 9.0]),
    ])
}

/// The X-Wing a paraglider named `xwing` turns into.
pub fn xwing() -> ModelPart {
    const R: f32 = 0.1745;
    let mut mesh = MeshDefinition::new();
    let root = mesh.root();
    let bone = mesh.add_or_replace_child(root, "bone", empty(), at(0.0, 24.0, 0.0));
    mesh.add_or_replace_child(bone, "bone7", empty(), at(0.0, 0.0, 0.0));

    let bone4 = mesh.add_or_replace_child(
        root,
        "bone4",
        boxes(&[
            (62, 34, [-3.0, -1.5, -3.5], [6.0, 4.0, 1.0]),
            (23, 10, [-3.0, 1.5, -10.5], [6.0, 1.0, 10.0]),
            (55, 22, [1.75, 0.5, -10.5], [1.0, 1.0, 10.0]),
            (55, 22, [-2.75, 0.5, -10.5], [1.0, 1.0, 10.0]),
        ]),
        at(0.0, 16.5, 5.5),
    );
    mesh.add_or_replace_child(
        bone4,
        "bone5",
        boxes(&[
            (38, 51, [-1.0, 0.0, -7.0], [1.0, 1.0, 7.0]),
            (24, 39, [-1.25, 1.0, -7.0], [1.0, 1.0, 7.0]),
            (24, 39, [-5.75, 1.0, -7.0], [1.0, 1.0, 7.0]),
            (38, 51, [-6.0, 0.0, -7.0], [1.0, 1.0, 7.0]),
            (13, 58, [-6.0, 0.0, -8.0], [6.0, 2.0, 1.0]),
            (54, 0, [-5.0, 0.25, -7.0], [4.0, 1.0, 7.0]),
        ]),
        turned(3.0, -1.5, -3.5, [0.2618, 0.0, 0.0]),
    );
    mesh.add_or_replace_child(
        bone4,
        "bone6",
        boxes(&[
            (23, 0, [-1.0, 0.0, 0.0], [1.0, 1.0, 2.0]),
            (0, 4, [-1.25, 1.0, 0.0], [1.0, 1.0, 3.0]),
            (0, 4, [-5.75, 1.0, 0.0], [1.0, 1.0, 3.0]),
            (23, 0, [-6.0, 0.0, 0.0], [1.0, 1.0, 2.0]),
            (61, 61, [-6.0, 0.0, 2.0], [6.0, 1.0, 1.0]),
            (0, 22, [-5.0, 0.25, 0.0], [4.0, 1.0, 2.0]),
        ]),
        turned(3.0, -1.5, -2.5, [-0.5236, 0.0, 0.0]),
    );

    let bone8 = mesh.add_or_replace_child(
        root,
        "bone8",
        boxes(&[
            (13, 53, [-3.5, -7.0, -6.0], [7.0, 4.0, 1.0]),
            (46, 34, [-1.0, -7.5, -18.0], [2.0, 1.0, 12.0]),
            (46, 34, [-1.0, -3.5, -18.0], [2.0, 1.0, 12.0]),
            (11, 11, [-2.0, -7.5, -19.0], [4.0, 5.0, 1.0]),
            (57, 17, [-2.0, -5.5, -22.0], [4.0, 1.0, 3.0]),
            (0, 22, [-4.0, -8.0, 5.0], [8.0, 5.0, 12.0]),
            (11, 0, [-2.0, -8.0, 16.5], [4.0, 4.0, 1.0]),
            (0, 0, [-1.5, -7.5, 17.0], [3.0, 3.0, 1.0]),
            (57, 8, [4.0, -10.0, 6.0], [3.0, 3.0, 6.0]),
            (57, 8, [-7.0, -10.0, 6.0], [3.0, 3.0, 6.0]),
            (57, 8, [4.0, -5.0, 6.0], [3.0, 3.0, 6.0]),
            (57, 8, [-7.0, -5.0, 6.0], [3.0, 3.0, 6.0]),
            (5, 5, [5.0, -9.0, 5.0], [1.0, 1.0, 1.0]),
            (5, 5, [-6.0, -9.0, 5.0], [1.0, 1.0, 1.0]),
            (5, 5, [5.0, -4.0, 5.0], [1.0, 1.0, 1.0]),
            (5, 5, [-6.0, -4.0, 5.0], [1.0, 1.0, 1.0]),
            (0, 16, [4.5, -9.5, 5.5], [2.0, 2.0, 1.0]),
            (0, 16, [-6.5, -9.5, 5.5], [2.0, 2.0, 1.0]),
            (0, 16, [4.5, -4.5, 5.5], [2.0, 2.0, 1.0]),
            (0, 16, [-6.5, -4.5, 5.5], [2.0, 2.0, 1.0]),
            (24, 51, [4.5, -9.5, 12.0], [2.0, 2.0, 10.0]),
            (24, 51, [-6.5, -9.5, 12.0], [2.0, 2.0, 10.0]),
            (24, 51, [4.5, -4.5, 12.0], [2.0, 2.0, 10.0]),
            (24, 51, [-6.5, -4.5, 12.0], [2.0, 2.0, 10.0]),
            (28, 22, [-4.0, -9.0, 6.0], [8.0, 1.0, 11.0]),
            (0, 53, [2.5, -9.5, 6.0], [1.0, 1.0, 11.0]),
            (0, 10, [1.0, -9.5, 7.0], [1.0, 1.0, 9.0]),
            (0, 0, [1.0, -3.5, -5.0], [1.0, 1.0, 21.0]),
            (0, 10, [-2.0, -9.5, 7.0], [1.0, 1.0, 9.0]),
            (0, 0, [-2.0, -3.5, -5.0], [1.0, 1.0, 21.0]),
            (0, 10, [-1.0, -9.25, 10.0], [2.0, 1.0, 2.0]),
            (0, 10, [-1.0, -9.25, 7.0], [2.0, 1.0, 2.0]),
            (0, 10, [-1.0, -9.25, 13.0], [2.0, 1.0, 2.0]),
            (0, 53, [-3.5, -9.5, 6.0], [1.0, 1.0, 11.0]),
            (0, 41, [-3.5, -5.0, -5.0], [7.0, 2.0, 10.0]),
        ]),
        at(0.0, 24.0, 0.0),
    );
    mesh.add_or_replace_child(
        bone8,
        "bone2",
        boxes(&[(27, 34, [-3.0, -3.0, -13.0], [3.0, 4.0, 13.0]), (41, 61, [-4.0, -3.0, -7.0], [1.0, 4.0, 7.0])]),
        turned(3.5, -4.0, -6.0, [0.0, 0.1571, 0.0]),
    );
    mesh.add_or_replace_child(
        bone8,
        "bone11",
        boxes(&[(27, 34, [0.0, -3.0, -13.0], [3.0, 4.0, 13.0]), (41, 61, [3.0, -3.0, -7.0], [1.0, 4.0, 7.0])]),
        turned(-3.5, -4.0, -6.0, [0.0, -0.1571, 0.0]),
    );
    let bone3 = mesh.add_or_replace_child(
        bone8,
        "bone3",
        boxes(&[(50, 61, [-4.0, -2.0, 0.0], [4.0, 2.0, 3.0])]),
        turned(2.0, -2.5, -18.0, [0.5236, 0.0, 0.0]),
    );
    mesh.add_or_replace_child(bone3, "bone12", empty(), turned(0.0, 0.0, 3.0, [-0.5236, 0.0, 0.0]));
    let bone15 = mesh.add_or_replace_child(
        bone8,
        "bone15",
        boxes(&[(50, 61, [-4.0, 0.0, 0.0], [4.0, 2.0, 3.0])]),
        turned(2.0, -7.5, -18.0, [-0.5236, 0.0, 0.0]),
    );
    mesh.add_or_replace_child(
        bone15,
        "bone16",
        boxes(&[(50, 61, [-4.0, 0.0, -3.0], [4.0, 2.0, 3.0])]),
        turned(0.0, 0.0, 3.0, [0.5236, 0.0, 0.0]),
    );
    mesh.add_or_replace_child(
        bone8,
        "bone9",
        boxes(&[
            (11, 5, [-2.0, -3.0, 0.0], [4.0, 3.0, 1.0]),
            (11, 5, [-2.0, -3.61, 0.0], [4.0, 3.0, 1.0]),
            (11, 5, [-2.0, -3.11, 1.0], [4.0, 3.0, 1.0]),
        ]),
        turned(0.0, -5.5, -22.0, [-0.9828, 0.0, 0.0]),
    );
    mesh.add_or_replace_child(
        bone8,
        "bone10",
        boxes(&[
            (11, 5, [-2.0, 0.0, 0.0], [4.0, 3.0, 1.0]),
            (11, 5, [-2.0, 0.61, 0.0], [4.0, 3.0, 1.0]),
            (11, 5, [-2.0, 0.11, 1.0], [4.0, 3.0, 1.0]),
        ]),
        turned(0.0, -4.5, -22.0, [0.9828, 0.0, 0.0]),
    );
    mesh.add_or_replace_child(
        bone8,
        "bone13",
        boxes(&[(0, 39, [-4.0, 0.0, 0.0], [8.0, 1.0, 1.0]), (0, 39, [-4.0, 0.0, 0.4142], [8.0, 1.0, 1.0])]),
        turned(0.0, -8.0, 5.0, [0.7854, 0.0, 0.0]),
    );
    mesh.add_or_replace_child(bone8, "bone17", empty(), at(0.0, 0.0, 0.0));
    mesh.add_or_replace_child(bone8, "bone14", empty(), at(0.0, -11.0, 8.0));

    mesh.add_or_replace_child(root, "LW1", xwing_wing(1.0), rolled(4.0, 18.0, 11.0, -R));
    mesh.add_or_replace_child(root, "LW2", xwing_wing(1.0), rolled(4.0, 18.0, 11.0, R));
    mesh.add_or_replace_child(root, "RW1", xwing_wing(-1.0), rolled(-4.0, 18.0, 11.0, R));
    mesh.add_or_replace_child(root, "RW2", xwing_wing(-1.0), rolled(-4.0, 18.0, 11.0, -R));
    LayerDefinition::create(mesh, 128, 128).bake_root()
}

/// Turns the X-Wing's wings by `wings` (see [`crate::anim::xwing`]) from how they rest.
pub fn pose_xwing(root: &mut ModelPart, wings: [f32; 4]) {
    root.reset_all_poses();
    for (name, turn) in ["LW1", "LW2", "RW1", "RW2"].into_iter().zip(wings) {
        if let Some(wing) = root.get_child_mut(name) {
            wing.offset_rotation([0.0, 0.0, turn]);
        }
    }
}

/// The player model's head with its hat layer, on a 64x64 skin, as the part `head`.
pub fn pilot_head() -> ModelPart {
    let shape = ([-4.0, -8.0, -4.0], [8.0, 8.0, 8.0]);
    let mut mesh = MeshDefinition::new();
    let root = mesh.root();
    let head = mesh.add_or_replace_child(root, "head", boxed(0, 0, shape.0, shape.1, 0.0), PartPose::ZERO);
    mesh.add_or_replace_child(head, "hat", boxed(32, 0, shape.0, shape.1, 0.5), PartPose::ZERO);
    LayerDefinition::create(mesh, 64, 64).bake_root()
}

/// The player model's body with its jacket layer, on a 64x64 skin, as the part `body`.
pub fn pilot_body() -> ModelPart {
    let shape = ([-4.0, 0.0, -2.0], [8.0, 12.0, 4.0]);
    let mut mesh = MeshDefinition::new();
    let root = mesh.root();
    let body = mesh.add_or_replace_child(root, "body", boxed(16, 16, shape.0, shape.1, 0.0), PartPose::ZERO);
    mesh.add_or_replace_child(body, "jacket", boxed(16, 32, shape.0, shape.1, 0.25), PartPose::ZERO);
    LayerDefinition::create(mesh, 64, 64).bake_root()
}

/// A helmet, on a 64x32 armour texture, as the part `head`: grown off the head as the game grows
/// its outer armour layer.
pub fn armor_head() -> ModelPart {
    let shape = ([-4.0, -8.0, -4.0], [8.0, 8.0, 8.0]);
    let mut mesh = MeshDefinition::new();
    let root = mesh.root();
    let head = mesh.add_or_replace_child(root, "head", boxed(0, 0, shape.0, shape.1, 1.0), PartPose::ZERO);
    mesh.add_or_replace_child(head, "hat", boxed(32, 0, shape.0, shape.1, 1.5), PartPose::ZERO);
    LayerDefinition::create(mesh, 64, 32).bake_root()
}

const LEG_ORIGIN: [f32; 3] = [-2.0, 0.0, -2.0];
const LEG_SIZE: [f32; 3] = [4.0, 12.0, 4.0];

/// One of the player model's legs with its trouser layer, on a 64x64 skin, as the part `leg`.
pub fn pilot_leg(right: bool) -> ModelPart {
    let (skin, trousers) = if right {
        ([0, 16], [0, 32])
    } else {
        ([16, 48], [0, 48])
    };
    let mut mesh = MeshDefinition::new();
    let root = mesh.root();
    let leg = mesh.add_or_replace_child(
        root,
        "leg",
        boxed(skin[0], skin[1], LEG_ORIGIN, LEG_SIZE, 0.0),
        PartPose::ZERO,
    );
    mesh.add_or_replace_child(
        leg,
        "trousers",
        boxed(trousers[0], trousers[1], LEG_ORIGIN, LEG_SIZE, 0.25),
        PartPose::ZERO,
    );
    LayerDefinition::create(mesh, 64, 64).bake_root()
}

/// One leg of a pair of leggings or boots, on a 64x32 armour texture, as the part `leg`. Both
/// legs share one place on the texture, the left one mirrored.
pub fn armor_leg(right: bool, grow: f32) -> ModelPart {
    let shape = if right {
        boxed(0, 16, LEG_ORIGIN, LEG_SIZE, grow)
    } else {
        mirrored(0, 16, LEG_ORIGIN, LEG_SIZE, grow)
    };
    let mut mesh = MeshDefinition::new();
    let root = mesh.root();
    mesh.add_or_replace_child(root, "leg", shape, PartPose::ZERO);
    LayerDefinition::create(mesh, 64, 32).bake_root()
}

/// What leggings put round the waist, on a 64x32 armour texture, as the part `waist`.
pub fn armor_waist() -> ModelPart {
    let mut mesh = MeshDefinition::new();
    let root = mesh.root();
    mesh.add_or_replace_child(
        root,
        "waist",
        boxed(16, 16, [-4.0, 0.0, -2.0], [8.0, 12.0, 4.0], 0.5),
        PartPose::ZERO,
    );
    LayerDefinition::create(mesh, 64, 32).bake_root()
}

/// One of the player model's arms with its sleeve, on a 64x64 skin, as the part `arm`.
pub fn pilot_arm(right: bool, slim: bool) -> ModelPart {
    let width = if slim { 3.0 } else { 4.0 };
    let (skin, sleeve, x) = if right {
        ([40, 16], [40, 32], if slim { -2.0 } else { -3.0 })
    } else {
        ([32, 48], [48, 48], -1.0)
    };
    let mut mesh = MeshDefinition::new();
    let root = mesh.root();
    let origin = [x, -2.0, -2.0];
    let size = [width, 12.0, 4.0];
    let arm = mesh.add_or_replace_child(
        root,
        "arm",
        boxed(skin[0], skin[1], origin, size, 0.0),
        PartPose::ZERO,
    );
    mesh.add_or_replace_child(
        arm,
        "sleeve",
        boxed(sleeve[0], sleeve[1], origin, size, 0.25),
        PartPose::ZERO,
    );
    LayerDefinition::create(mesh, 64, 64).bake_root()
}
