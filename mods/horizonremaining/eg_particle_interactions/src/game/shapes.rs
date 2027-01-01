// `SparkShapeParticleBehaviour` and `ShatterShapeParticleBehaviour` (with `QuadFaceShape`).

use mod_eg_particle_interactions::data::Behaviour;

use super::pi_particles_eg_particle_interactions::{self as particles, Draw, Particle, random_between, random_between_int};
use super::pi_emit_eg_particle_interactions as emit;
use crate::game::Game;

#[derive(Clone)]
pub(super) enum State {
    None,
    Spark { prev_previous: [f64; 3], scale_x: f32, scale_z: f32, angles: std::cell::Cell<(f32, f32)> },
    Shatter {
        slice: [f32; 4],
        uv_scale: f32,
        uv_offset: f32,
        inverse: bool,
        /// The fixed rotation about (y, z) in degrees, on a portal.
        facing: Option<(f32, f32)>,
    },
}

/// `ShapeDefinitions.VERTICAL_CROSS`, four corners a face.
const VERTICAL_CROSS: [[f64; 3]; 16] = [
    [-0.5, 0.5, -0.5], [-0.5, -0.5, -0.5], [0.5, -0.5, 0.5], [0.5, 0.5, 0.5],
    [0.5, 0.5, 0.5], [0.5, -0.5, 0.5], [-0.5, -0.5, -0.5], [-0.5, 0.5, -0.5],
    [0.5, 0.5, -0.5], [0.5, -0.5, -0.5], [-0.5, -0.5, 0.5], [-0.5, 0.5, 0.5],
    [-0.5, 0.5, 0.5], [-0.5, -0.5, 0.5], [0.5, -0.5, -0.5], [0.5, 0.5, -0.5],
];

impl State {
    /// The behaviour's constructor, after the particle's own.
    pub fn new(behaviour: Behaviour, particle: &Particle, game: &Game<'_>) -> Self {
        match behaviour {
            Behaviour::Simple => Self::None,
            Behaviour::SparkShape => Self::Spark {
                prev_previous: particle.previous,
                scale_x: random_between(0.4, 1.1),
                scale_z: random_between(0.4, 1.1),
                angles: Default::default(),
            },
            Behaviour::ShatterShape => {
                let width = emit::sprite_size(game, particle.sprite.as_deref()).0;
                let size = random_between_int(3, 5);
                let third = size / 3;
                let uv_offset = random_between_int(0, width - size) as f32 / width as f32;
                let slice = [
                    random_between_int(1, third) as f32 / size as f32,
                    random_between_int(2, third) as f32 / size as f32,
                    random_between_int(third * 2 + 1, size - 1) as f32 / size as f32,
                    random_between_int(third * 2 - 1, size - 1) as f32 / size as f32,
                ];
                let inverse = particles::math_random() < 0.5;
                // `NetherPortalBlock.AXIS.getPositive()`: east for x, south for z.
                let facing = particle.context.block.and_then(|state| {
                    let info = game.pack.assets.registry.state(state)?;
                    if info.name != "minecraft:nether_portal" {
                        return None;
                    }
                    match info.properties.get("axis")?.as_str() {
                        "x" => Some((180.0, 0.0)),
                        "z" => Some((90.0, 0.0)),
                        _ => None,
                    }
                });
                Self::Shatter { slice, uv_scale: size as f32 / width as f32, uv_offset, inverse, facing }
            }
        }
    }

    /// Before `super.tick()`.
    pub fn before_tick(&mut self, previous: [f64; 3]) {
        if let Self::Spark { prev_previous, .. } = self {
            *prev_previous = previous;
        }
    }

    pub fn facing(&self) -> Option<glam::Quat> {
        match self {
            Self::Shatter { facing: Some((y, z)), .. } => Some(
                glam::Quat::from_rotation_z(z.to_radians()) * glam::Quat::from_rotation_y(y.to_radians()),
            ),
            _ => None,
        }
    }
}

/// After `super.tick()`.
pub(super) fn after_tick(particle: &mut Particle) {
    if matches!(particle.behaviour, State::Shatter { .. }) {
        let age = particle.age as f32 / particle.lifetime as f32;
        if age > 0.8 {
            let a = 1.0 - (age - 0.8) * 5.0;
            particle.set_alpha(a.max(0.0), true);
        }
    }
}

/// `extractShapeGeometry`: the cross stretched along the flight.
pub(super) fn spark(particle: &Particle, draw: &mut Draw<'_>, position: glam::Vec3, previous: glam::Vec3, partial: f32) {
    let State::Spark { scale_x, scale_z, ref angles, .. } = particle.behaviour else { return };
    let scale = draw.scale;
    let uv = particle.sprite_uv(draw.rect);
    // A spark that has stopped has no direction (`NaN` there) and keeps the last one it had.
    let direction = (position - previous).normalize_or_zero();
    if direction != glam::Vec3::ZERO {
        angles.set((direction.y.asin().to_degrees(), direction.x.atan2(direction.z).to_degrees()));
    }
    let (pitch, yaw) = angles.get();
    let offset = glam::Vec3::from_array(particle.model_offset) / 16.0;
    // `getPosBetween3DPoints`
    let at = position - (position - previous) / 2.0 + offset;
    let stretch = (position.distance(previous) * 40.0).max(1.0);
    let shape = glam::Vec3::new(scale_x, stretch, scale_z) * scale;
    let _ = partial;
    let rotation = glam::Quat::from_rotation_y(yaw.to_radians())
        * glam::Quat::from_rotation_x((-(pitch - 90.0)).to_radians());
    for face in VERTICAL_CROSS.chunks_exact(4) {
        let corner = |i: usize| {
            let v = glam::Vec3::new(face[i][0] as f32, face[i][1] as f32, face[i][2] as f32) * shape;
            rotation * v * scale + at
        };
        let [u0, v0, u1, v1] = uv;
        draw.face([corner(0), corner(1), corner(2), corner(3)], [[u0, v1], [u0, v0], [u1, v0], [u1, v1]]);
    }
}

/// The three slivers of `ShatterShapeParticleBehaviour.extractGeometry`.
pub(super) fn shatter(particle: &Particle, draw: &mut Draw<'_>, origin: glam::Vec3, rotation: glam::Quat) {
    let State::Shatter { slice: [x0, y0, x1, y1], uv_scale, uv_offset, inverse, .. } = particle.behaviour else {
        return;
    };
    let scale = draw.scale;
    let rect = draw.rect;
    let coord = |c: f32| c * uv_scale + uv_offset;
    let u = |c: f32| rect.u0 + (rect.u1 - rect.u0) * coord(c);
    let v = |c: f32| rect.v0 + (rect.v1 - rect.v0) * coord(c);
    let mut sliver = |xs: (f32, f32), ys: (f32, f32), us: (f32, f32), vs: (f32, f32)| {
        // (x right, y bottom), (x right, y top), (x left, y top), (x left, y bottom)
        let at = |x: f32, y: f32| rotation * glam::Vec3::new(x, y, 0.0) * scale + origin;
        let (left, right) = xs;
        let (bottom, top) = ys;
        let (u0, u1) = (u(us.0), u(us.1));
        let (v0, v1) = (v(vs.0), v(vs.1));
        draw.face(
            [at(right, bottom), at(right, top), at(left, top), at(left, bottom)],
            [[u1, v1], [u1, v0], [u0, v0], [u0, v1]],
        );
    };
    sliver(
        (0.0, x0),
        (if inverse { 0.0 } else { 1.0 - y0 }, if inverse { y0 } else { 1.0 }),
        (0.0, x0),
        (if inverse { 1.0 - y0 } else { 0.0 }, if inverse { 1.0 } else { y0 }),
    );
    sliver((x0, x1), (0.0, 1.0), (x0, x1), (0.0, 1.0));
    sliver(
        (x1, 1.0),
        (if inverse { y1 } else { 0.0 }, if inverse { 1.0 } else { 1.0 - y1 }),
        (x1, 1.0),
        (if inverse { 0.0 } else { y1 }, if inverse { 1.0 - y1 } else { 1.0 }),
    );
}
