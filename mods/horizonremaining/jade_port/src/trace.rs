//! `RayTracing`: what the player looks at, with Jade's own reach, start point
//! and fluid rules. The block rays run in the game (`src/game/tick.rs`).
use crate::config::{FluidMode, PerspectiveMode};
use crate::state::cfg;
use mod_api::{BlockHit, ClientHost, CrosshairTarget, EntityRef};
use std::cell::RefCell;

/// A block or fluid the ray stopped at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlockTarget {
    pub pos: [i32; 3],
    pub hit: BlockHit,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    Block(BlockTarget),
    Entity { entity: EntityRef, point: [f64; 3] },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shapes {
    Outline,
    Collider,
}

/// `Level.clip(from, to, shapes, any fluid)`.
pub type Clip<'a> = &'a dyn Fn([f64; 3], [f64; 3], Shapes, bool) -> Option<BlockTarget>;

thread_local! {
    static TARGET: RefCell<Option<Target>> = const { RefCell::new(None) };
}

pub fn target() -> Option<Target> {
    TARGET.with_borrow(|t| *t)
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// `start + dir * by`.
fn along(start: [f64; 3], dir: [f64; 3], by: f64) -> [f64; 3] {
    [start[0] + dir[0] * by, start[1] + dir[1] * by, start[2] + dir[2] * by]
}

fn length_sq(v: [f64; 3]) -> f64 {
    v.iter().map(|c| c * c).sum()
}

fn view_vector(yaw: f32, pitch: f32) -> [f64; 3] {
    let (yaw, pitch) = (f64::from(yaw).to_radians(), f64::from(pitch).to_radians());
    [-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos()]
}

/// `AABB.clip`: where the segment enters the box.
fn clip_box(b: [[f64; 3]; 2], from: [f64; 3], to: [f64; 3]) -> Option<[f64; 3]> {
    let dir = sub(to, from);
    let (mut near, mut far) = (0f64, 1f64);
    for i in 0..3 {
        if dir[i].abs() < 1.0e-7 {
            if from[i] < b[0][i] || from[i] > b[1][i] {
                return None;
            }
            continue;
        }
        let (a, c) = ((b[0][i] - from[i]) / dir[i], (b[1][i] - from[i]) / dir[i]);
        near = near.max(a.min(c));
        far = far.min(a.max(c));
    }
    (near <= far).then(|| along(from, dir, near))
}

/// `getEntityHitResult`: small entities count as 0.3 larger on every side.
fn entity_hit(
    host: &dyn ClientHost,
    except: EntityRef,
    from: [f64; 3],
    to: [f64; 3],
) -> Option<(EntityRef, [f64; 3])> {
    let level = except.level(host)?;
    let min = std::array::from_fn(|i| from[i].min(to[i]));
    let max = std::array::from_fn(|i| from[i].max(to[i]));
    let mut best: Option<(f64, EntityRef, [f64; 3])> = None;
    for e in level.entities_in(host, min, max)? {
        if e == except || !crate::access::can_be_target(host, e, except) {
            continue;
        }
        let Some(mut b) = e.bounding_box(host) else { continue };
        let size = (0..3).map(|i| b[1][i] - b[0][i]).sum::<f64>() / 3.0;
        if size < 0.3 {
            b = [b[0].map(|v| v - 0.3), b[1].map(|v| v + 0.3)];
        }
        if (0..3).all(|i| from[i] >= b[0][i] && from[i] < b[1][i]) {
            return Some((e, from));
        }
        if let Some(at) = clip_box(b, from, to) {
            let d = length_sq(sub(at, from));
            if best.is_none_or(|b| d < b.0) {
                best = Some((d, e, at));
            }
        }
    }
    best.map(|b| (b.1, b.2))
}

/// `RayTracing.fire`.
pub fn fire(host: &dyn ClientHost, clip: Clip<'_>) {
    let Some(viewer) = host.camera_entity() else { return };
    let vanilla = host.crosshair_target();
    if let Some(CrosshairTarget::Entity { entity, point }) = &vanilla {
        if crate::access::can_be_target(host, *entity, viewer) {
            TARGET.set(Some(Target::Entity { entity: *entity, point: *point }));
            return;
        }
    }
    let reach = f64::from(cfg().general.extended_reach);
    let [block, entity] = crate::access::interaction_ranges(host);
    TARGET.set(ray_trace(host, clip, viewer, vanilla, block + reach, entity + reach));
}

fn ray_trace(
    host: &dyn ClientHost,
    clip: Clip<'_>,
    viewer: EntityRef,
    vanilla: Option<CrosshairTarget>,
    mut block_reach: f64,
    mut entity_reach: f64,
) -> Option<Target> {
    let general = cfg().general.clone();
    let camera = host.camera()?;
    let eye = viewer.eye_position(host)?;
    let from_eye = general.perspective_mode == PerspectiveMode::Eye;
    let start = if from_eye { eye } else { camera.position };
    let distance = if from_eye { 0.0 } else { length_sq(sub(eye, start)) };
    let point = match &vanilla {
        Some(CrosshairTarget::Block { hit, .. }) => Some(hit.point),
        Some(CrosshairTarget::Entity { point, .. }) => Some(*point),
        _ => None,
    };
    let far = distance > 1.0e8;
    if !far && distance > 1.0e-5 {
        block_reach += distance.sqrt();
        entity_reach += distance.sqrt();
    }
    let look = || viewer.view_vector(host).unwrap_or_else(|| view_vector(camera.yaw, camera.pitch));
    let dir = match point.filter(|_| !far && !from_eye) {
        Some(p) => {
            let v = sub(p, start);
            let len = length_sq(v).sqrt();
            // `Vec3.normalize` of a tiny vector is zero.
            if len < 1.0e-5 { [0.0; 3] } else { v.map(|c| c / len) }
        }
        None if from_eye => look(),
        // A vanilla miss has a point at the end of the player's reach; the camera looks at it.
        None => view_vector(camera.yaw, camera.pitch),
    };
    let entity_end = along(start, dir, entity_reach);
    let entity = entity_hit(host, viewer, start, entity_end);
    let end = if block_reach == entity_reach { entity_end } else { along(start, dir, block_reach * 1.001) };
    let eye_dry = crate::access::fluid_at(host, eye.map(|c| c.floor() as i32)).is_none();
    let fluids = eye_dry && general.fluid_mode == FluidMode::Any;
    let block = clip(start, end, Shapes::Outline, fluids);
    if let Some((entity, point)) = entity {
        let blocked = clip(start, point, Shapes::Collider, fluids)
            .is_some_and(|b| length_sq(sub(b.hit.point, start)) < length_sq(sub(point, start)));
        if !blocked {
            return Some(Target::Entity { entity, point });
        }
    }
    let block = block.or_else(|| match vanilla {
        Some(CrosshairTarget::Block { pos, hit, .. }) => Some(BlockTarget { pos: [pos.x, pos.y, pos.z], hit }),
        _ => None,
    });
    let fallback = || (general.fluid_mode == FluidMode::Fallback).then(|| clip(start, end, Shapes::Outline, true));
    block.or_else(|| fallback().flatten()).map(Target::Block)
}
