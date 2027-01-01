// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! Figures made of boxes: Minecraft's model parts, and limbs that bend in the middle.
use super::{fnr_dreams_fx::Vertex, fnr_dreams_mth::DEG};
use glam::{EulerRot, Mat3, Mat4, Quat, Vec3};

/// What a figure is painted with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Paint {
    Player,
    /// The player's moving face, and what of it is on the hat.
    Face,
    FaceOnHat,
    /// The same on the portrait.
    PortraitFace,
    PortraitFaceOnHat,
    Cape,
    /// The snow's own texture.
    Snowball,
    Wolf,
    Collar,
    Fox,
    FoxSleep,
    Font,
    White,
    /// Plain too, and drawn after everything but the glow.
    Snow,
    /// What the monitor shows while nobody uses it.
    Monitor,
}

/// Quads with one texture and one light.
pub struct Figure {
    pub paint: Paint,
    pub vertices: Vec<Vertex>,
    pub color: [f32; 4],
    /// Shaded by Minecraft's two lights; a name tag isn't.
    pub shaded: bool,
    /// Throws a shadow in the moonlight.
    pub shadow: bool,
}

/// `at` is in pixels, as in the models.
fn vertex(place: &Mat4, turn: &Mat3, at: Vec3, uv: [f32; 2], normal: Vec3) -> Vertex {
    let [x, y, z] = (*turn * normal).normalize_or_zero().to_array().map(|n| (n * 127.0).round() as i8);
    Vertex {
        pos: place.transform_point3(at / 16.0).to_array(),
        color: [255; 4],
        uv,
        light: [240; 2],
        normal: [x, y, z, 0],
    }
}

#[derive(Clone, Copy)]
pub struct Pose {
    pub pos: Vec3,
    /// Radians about x, y and z.
    pub rot: Vec3,
}

impl Pose {
    pub fn at(x: f32, y: f32, z: f32) -> Self {
        Self { pos: Vec3::new(x, y, z), rot: Vec3::ZERO }
    }
    pub fn turn(&self) -> Quat {
        Quat::from_euler(EulerRot::ZYX, self.rot.z, self.rot.y, self.rot.x)
    }
    pub fn set_turn(&mut self, turn: Quat) {
        let (z, y, x) = turn.to_euler(EulerRot::ZYX);
        self.rot = Vec3::new(x, y, z);
    }
    pub fn matrix(&self) -> Mat4 {
        Mat4::from_rotation_translation(self.turn(), self.pos / 16.0)
    }
}

/// A box of a 64-pixel texture, `grow` pixels bigger all round.
pub struct Limb {
    pub min: [f32; 3],
    pub size: [f32; 3],
    pub uv: [f32; 2],
    pub grow: f32,
}

/// How far a limb is bent, and which way, in degrees.
#[derive(Clone, Copy, Default)]
pub struct Bend {
    pub angle: f32,
    pub way: f32,
}

impl Limb {
    /// Draws the box with its lower half bent.
    pub fn draw(&self, place: Mat4, bend: Bend, out: &mut Vec<Vertex>) {
        let turn = Mat3::from_mat4(place);
        let ([x, y, z], [w, h, d], g) = (self.min, self.size, self.grow);
        let (x0, x1, y0, y1, z0, z1) = (x - g, x + w + g, y - g, y + h + g, z - g, z + d + g);
        let middle = Vec3::new(x + w / 2.0, y + h / 2.0, z + d / 2.0);
        let (way, angle) = (bend.way * DEG, bend.angle * DEG);
        let axis = Vec3::new(way.cos(), 0.0, -way.sin());
        let half = Quat::from_axis_angle(axis, angle / 2.0);
        let full = Quat::from_axis_angle(axis, angle);
        // Keeps the limb as thick at the joint as elsewhere.
        let stretch = (1.0 / (angle / 2.0).cos().max(0.33)).min(3.0) - 1.0;
        let across = Vec3::new(axis.z, 0.0, -axis.x);
        let corners = [[x0, z0], [x1, z0], [x1, z1], [x0, z1]];
        let top = corners.map(|[x, z]| Vec3::new(x, y0, z));
        let joint = corners.map(|[x, z]| {
            let from = Vec3::new(x - middle.x, 0.0, z - middle.z);
            middle + half * from + half * across * (from.dot(across) * stretch)
        });
        let bottom = corners.map(|[x, z]| middle + full * (Vec3::new(x, y1, z) - middle));

        let [u, v] = self.uv;
        let (u1, u2, u3, u4, u5) = (u + d, u + d + w, u + d + 2.0 * w, u + 2.0 * d + w, u + 2.0 * d + 2.0 * w);
        let (v1, v2) = (v + d, v + d + h);
        let vm = (v1 + v2) / 2.0;
        let mut quad = |corners: [(Vec3, f32, f32); 4], normals: [Vec3; 2]| {
            for (i, (at, u, v)) in corners.into_iter().enumerate() {
                out.push(vertex(&place, &turn, at, [u / 64.0, v / 64.0], normals[i / 2]));
            }
        };
        let sides = [
            (0, 3, u, u1, Vec3::NEG_X),
            (1, 0, u1, u2, Vec3::NEG_Z),
            (2, 1, u2, u4, Vec3::X),
            (3, 2, u4, u5, Vec3::Z),
        ];
        for (a, b, ub, ua, normal) in sides {
            let (mid, low) = (half * normal, full * normal);
            quad([(top[a], ua, v1), (top[b], ub, v1), (joint[b], ub, vm), (joint[a], ua, vm)], [normal, mid]);
            quad([(joint[a], ua, vm), (joint[b], ub, vm), (bottom[b], ub, v2), (bottom[a], ua, v2)], [mid, low]);
        }
        quad([(top[2], u2, v), (top[3], u1, v), (top[0], u1, v1), (top[1], u2, v1)], [Vec3::NEG_Y; 2]);
        quad([(bottom[1], u3, v1), (bottom[0], u2, v1), (bottom[3], u2, v), (bottom[2], u3, v)], [full * Vec3::Y; 2]);
    }
}

/// A flat quad facing the viewer, for text.
pub fn flat(place: &Mat4, [x0, y0, x1, y1]: [f32; 4], [u0, v0, u1, v1]: [f32; 4], out: &mut Vec<Vertex>) {
    let corners = [(x0, y0, u0, v0), (x0, y1, u0, v1), (x1, y1, u1, v1), (x1, y0, u1, v0)];
    out.extend(corners.map(|(x, y, u, v)| vertex(place, &Mat3::IDENTITY, Vec3::new(x, y, 0.0) * 16.0, [u, v], Vec3::Y)));
}

/// Corners of quads that face forward, as a head's front does, in pixels.
pub fn front(place: &Mat4, corners: &[(Vec3, [f32; 2])]) -> Vec<Vertex> {
    let turn = Mat3::from_mat4(*place);
    corners.iter().map(|&(at, uv)| vertex(place, &turn, at, uv, Vec3::NEG_Z)).collect()
}

/// Corners as x, y, z, u and v, and the way the quad faces.
type Face = ([[f32; 5]; 4], [f32; 3]);

#[derive(Clone)]
struct Part {
    name: String,
    parent: Option<usize>,
    rest: Pose,
    pose: Pose,
    shown: bool,
    faces: Vec<Face>,
}

/// One of the game's models, its parts in drawing order after their parents.
#[derive(Clone, Default)]
pub struct Model {
    parts: Vec<Part>,
}

impl Model {
    /// `pose` holds the position, then the rotation; returns the new part's number.
    pub fn add(&mut self, name: &str, parent: Option<usize>, pose: [f32; 6], faces: Vec<Face>) -> usize {
        let pose = Pose { pos: Vec3::from_slice(&pose[..3]), rot: Vec3::from_slice(&pose[3..]) };
        self.parts.push(Part { name: name.to_owned(), parent, rest: pose, pose, shown: true, faces });
        self.parts.len() - 1
    }

    /// Puts every part back as the model has it.
    pub fn reset(&mut self) {
        for part in &mut self.parts {
            (part.pose, part.shown) = (part.rest, true);
        }
    }

    fn index(&self, name: &str) -> usize {
        self.parts.iter().position(|p| p.name == name).unwrap_or(0)
    }

    pub fn part(&mut self, name: &str) -> &mut Pose {
        let at = self.index(name);
        &mut self.parts[at].pose
    }

    pub fn hide(&mut self, name: &str) {
        let at = self.index(name);
        self.parts[at].shown = false;
    }

    /// Changes `self`, posed one way, to be `w` of the way there from `from`.
    pub fn blend(&mut self, from: &Self, w: f32) {
        for (to, from) in self.parts.iter_mut().zip(&from.parts) {
            to.pose.pos = from.pose.pos.lerp(to.pose.pos, w);
            let short = (to.pose.rot - from.pose.rot).to_array().map(|d| super::fnr_dreams_mth::wrap_degrees(d / DEG) * DEG);
            to.pose.rot = from.pose.rot + Vec3::from(short) * w;
            to.shown = match (from.shown, to.shown) {
                (true, true) => true,
                (true, false) => w < 0.9,
                (false, _) => w > 0.1,
            };
        }
    }

    /// Where a part is, seen from the model's root.
    pub fn place(&self, name: &str) -> Mat4 {
        self.matrix(self.index(name))
    }

    fn matrix(&self, at: usize) -> Mat4 {
        let part = &self.parts[at];
        part.parent.map_or(Mat4::IDENTITY, |p| self.matrix(p)) * part.pose.matrix()
    }

    fn seen(&self, at: usize) -> bool {
        let part = &self.parts[at];
        part.shown && part.parent.is_none_or(|p| self.seen(p))
    }

    pub fn draw(&self, place: Mat4, out: &mut Vec<Vertex>) {
        for at in (0..self.parts.len()).filter(|&at| self.seen(at)) {
            let place = place * self.matrix(at);
            let turn = Mat3::from_mat4(place);
            for (corners, normal) in &self.parts[at].faces {
                out.extend(corners.map(|[x, y, z, u, v]| {
                    vertex(&place, &turn, Vec3::new(x, y, z), [u, v], (*normal).into())
                }));
            }
        }
    }
}

/// Where a model stands: at `feet`, turned `degrees`, upside down as models are made.
pub fn stand(feet: Vec3, degrees: f32) -> Mat4 {
    Mat4::from_translation(feet) * Mat4::from_rotation_y(degrees * DEG)
}

/// A model's own space: y down, its feet 1.501 blocks below the origin.
pub fn flip(scale: f32) -> Mat4 {
    Mat4::from_scale(Vec3::new(-scale, -scale, scale)) * Mat4::from_translation(Vec3::new(0.0, -1.501, 0.0))
}
