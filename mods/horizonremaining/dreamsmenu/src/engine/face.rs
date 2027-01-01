// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The moving face on the player's head, and the order the player's layers are drawn in.
use super::{
    fnr_dreams_clips::Animator,
    fnr_dreams_fx::Vertex,
    fnr_dreams_model::{self as model, Paint},
    fnr_dreams_style::Style,
    fnr_dreams_throw::{Phase, Plan},
};
use glam::{Mat4, Vec3};
use mod_dreamsmenu::face::{Shape, Shown, emotions};

/// How far before the head's middle things are, in its pixels.
const FACE: f32 = -4.04;
const BROWS: f32 = -4.055;
const ON_HAT: f32 = -4.0;
const BROWS_ON_HAT: f32 = -4.02;

/// Each layer's paint and quads, in the order to draw them.
pub type Layers = Vec<(Paint, Vec<Vertex>)>;

/// What the face shows during a snowball, or else a gesture or pose.
pub fn emotion<'a>(style: &'a Style, animator: &Animator, pose: &str, plan: Option<&'a Plan>, pets: bool, t: f32) -> &'a str {
    if let Some(plan) = plan.filter(|plan| plan.weight() > 0.05) {
        let is_thrown = matches!(plan.phase(), Phase::Throw | Phase::Follow);
        return if is_thrown { &plan.style.throw_emotion } else { &plan.style.roll_emotion };
    }
    if pets {
        return &style.petting.emotion;
    }
    let gesture = animator.gesture_name(t);
    style.emotion(gesture.unwrap_or(pose)).unwrap_or_else(|| emotions::of(gesture, pose))
}

/// The face over the head at `head`.
pub fn on_head(head: &Mat4, shown: &Shown) -> Layers {
    vec![(Paint::Face, plate(head, FACE)), (Paint::White, brows(head, &shown.brows, false, BROWS))]
}

/// What of the face is on the hat, which is a little bigger than the head.
pub fn on_hat(head: &Mat4, shown: &Shown) -> Layers {
    let hat = *head
        * Mat4::from_translation(Vec3::Y * -0.25)
        * Mat4::from_scale(Vec3::new(1.125, 1.125, 1.126_25))
        * Mat4::from_translation(Vec3::Y * 0.25);
    let plate = shown.raised.as_ref().map(|_| (Paint::FaceOnHat, plate(&hat, ON_HAT)));
    plate.into_iter().chain([(Paint::White, brows(&hat, &shown.brows, true, BROWS_ON_HAT))]).collect()
}

fn plate(head: &Mat4, z: f32) -> Vec<Vertex> {
    let corners = [(4.0, -8.0, 1.0, 0.0), (-4.0, -8.0, 0.0, 0.0), (-4.0, 0.0, 0.0, 1.0), (4.0, 0.0, 1.0, 1.0)];
    model::front(head, &corners.map(|(x, y, u, v)| (Vec3::new(x, y, z), [u, v])))
}

fn brows(head: &Mat4, shapes: &[Shape], raised: bool, z: f32) -> Vec<Vertex> {
    let mut out = Vec::new();
    for shape in shapes.iter().filter(|s| s.raised == raised) {
        let corner = |i: usize| (Vec3::new(shape.corners[i][0] - 4.0, shape.corners[i][1] - 8.0, z), [0.5; 2]);
        for i in 1..shape.corners.len() - 1 {
            // A triangle, as a quad with two corners in one place.
            let quad = model::front(head, &[corner(0), corner(i), corner(i + 1), corner(i + 1)]);
            out.extend(quad.into_iter().map(|v| Vertex { color: shape.color, ..v }));
        }
    }
    out
}
