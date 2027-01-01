use crate::physics::core::RigidBody;
use crate::physics::math::Vec3;

use super::aabb::Aabb;
use super::block_collider::BlockCollider;
use super::collision_world::CollisionWorld;
use super::contact_point::ContactPoint;
use super::surface_material::SurfaceMaterial;

/// 窄相：球采样点 vs 地面 / 方块 / 另一刚体的球采样点。
///
/// 对应 Java `dev.galaxyproline.physics.collision.ContactGenerator`。
/// Java 版构造器持有 `CollisionWorld`；Rust 版把世界作为方法参数传入，
/// 避免同时持有 `Box<dyn CollisionWorld>` 的所有权。
#[derive(Clone, Copy, Debug, Default)]
pub struct ContactGenerator;

impl ContactGenerator {
    pub fn new() -> ContactGenerator {
        ContactGenerator
    }

    /// 与静态世界（地面 + 方块）的接触。
    ///
    /// `indices` 是参与本子步的身体下标（`bodies` 的下标），对应 Java 的 `awake` 列表。
    pub fn against_world(
        &self,
        world: &dyn CollisionWorld,
        bodies: &[RigidBody],
        indices: &[usize],
    ) -> Vec<ContactPoint> {
        let mut contacts = Vec::new();
        for &body_index in indices {
            let body = &bodies[body_index];
            let samples = body.shape().samples();
            // 每个刚体只做一次方块查询：窄相每子步都会进来，按样本查会把开销放大 5~15 倍
            let radius = body.shape().bounding_radius();
            let query = Aabb::around(body.position(), Vec3::new(radius, radius, radius));
            let blocks = world.colliders_near(query);
            for (i, sample) in samples.iter().enumerate() {
                let center = body.world_point(sample.local_center);
                let sample_radius = sample.radius;
                if let Some(floor_y) = world.floor_y() {
                    add_floor(
                        &mut contacts,
                        body_index,
                        bodies,
                        i,
                        center,
                        sample_radius,
                        floor_y,
                    );
                }
                for block in &blocks {
                    add_block(
                        &mut contacts,
                        body_index,
                        bodies,
                        i,
                        center,
                        sample_radius,
                        block,
                    );
                }
            }
        }
        contacts
    }

    /// 两个刚体之间的接触。`is_excluded` 用来跳过同一布娃娃内部被屏蔽的组合。
    pub fn between_bodies(
        &self,
        bodies: &[RigidBody],
        indices: &[usize],
        is_excluded: impl Fn(usize, usize) -> bool,
    ) -> Vec<ContactPoint> {
        let mut contacts = Vec::new();
        for i in 0..indices.len() {
            for j in (i + 1)..indices.len() {
                let a_index = indices[i];
                let b_index = indices[j];
                if is_excluded(a_index, b_index) {
                    continue;
                }
                let a = &bodies[a_index];
                let b = &bodies[b_index];
                if !broadphase_overlap(a, b) {
                    continue;
                }
                sphere_pairs(&mut contacts, a_index, b_index, bodies);
            }
        }
        contacts
    }
}

fn broadphase_overlap(a: &RigidBody, b: &RigidBody) -> bool {
    let bound = a.shape().bounding_radius() + b.shape().bounding_radius();
    a.position().distance_to(b.position()) <= bound
}

fn add_floor(
    out: &mut Vec<ContactPoint>,
    body_index: usize,
    bodies: &[RigidBody],
    index: usize,
    center: Vec3,
    radius: f64,
    floor_y: f64,
) {
    let separation = (center.y - radius) - floor_y;
    if separation > 0.02 {
        return;
    }
    let body = &bodies[body_index];
    let point = Vec3::new(center.x, floor_y, center.z);
    let key = floor_key(body.id(), index);
    if let Ok(contact) = ContactPoint::try_new(
        body_index,
        None,
        point,
        Vec3::UNIT_Y,
        separation,
        key,
        combine_friction(body, &SurfaceMaterial::GROUND),
        body.restitution().max(SurfaceMaterial::GROUND.restitution),
        SurfaceMaterial::GROUND.adhesion,
        bodies,
    ) {
        out.push(contact);
    }
}

fn add_block(
    out: &mut Vec<ContactPoint>,
    body_index: usize,
    bodies: &[RigidBody],
    index: usize,
    center: Vec3,
    radius: f64,
    collider: &BlockCollider,
) {
    let block = collider.bounds;
    let closest = block.closest_point(center);
    let delta = center.sub(closest);
    let distance_squared = delta.length_squared();
    if distance_squared > radius * radius {
        return;
    }
    let (normal, separation) = if distance_squared > 1.0e-12 {
        let distance = distance_squared.sqrt();
        (delta.scale(1.0 / distance), distance - radius)
    } else {
        let face = nearest_face(&block, center);
        (face.normal, -(radius + face.depth))
    };
    let body = &bodies[body_index];
    let material = collider.material();
    let block_key = block_key(&block);
    let key = hash(block_key, hash(block_key, index as i64 as u64));
    if let Ok(contact) = ContactPoint::try_new(
        body_index,
        None,
        closest,
        normal,
        separation,
        key,
        combine_friction(body, &material),
        body.restitution().max(material.restitution),
        material.adhesion,
        bodies,
    ) {
        out.push(contact);
    }
}

/// 刚体摩擦与表面摩擦的几何平均：冰面让任何东西都滑，粗糙体在任何面上都更容易停住。
fn combine_friction(body: &RigidBody, material: &SurfaceMaterial) -> f64 {
    (body.friction() * material.friction).sqrt()
}

struct Face {
    normal: Vec3,
    depth: f64,
}

fn nearest_face(block: &Aabb, p: Vec3) -> Face {
    let depths = [
        p.x - block.min.x,
        block.max.x - p.x,
        p.y - block.min.y,
        block.max.y - p.y,
        p.z - block.min.z,
        block.max.z - p.z,
    ];
    let normals = [
        Vec3::new(-1.0, 0.0, 0.0),
        Vec3::UNIT_X,
        Vec3::new(0.0, -1.0, 0.0),
        Vec3::UNIT_Y,
        Vec3::new(0.0, 0.0, -1.0),
        Vec3::UNIT_Z,
    ];
    let mut best = 0usize;
    for i in 1..depths.len() {
        if depths[i] < depths[best] - 1.0e-9 {
            best = i;
        } else if (depths[i] - depths[best]).abs() <= 1.0e-9 {
            // 几乎扎平的边/角：沿"从方块中心指向点"的方向推开，避免在角上绕来绕去。
            let center = block.center();
            let toward = p.sub(center);
            let cur = normals[best].dot(toward);
            let cand = normals[i].dot(toward);
            if cand > cur {
                best = i;
            }
        }
    }
    Face {
        normal: normals[best],
        depth: depths[best],
    }
}

fn sphere_pairs(
    out: &mut Vec<ContactPoint>,
    a_index: usize,
    b_index: usize,
    bodies: &[RigidBody],
) {
    let a = &bodies[a_index];
    let b = &bodies[b_index];
    let samples_a = a.shape().samples();
    let samples_b = b.shape().samples();
    for (i, sa) in samples_a.iter().enumerate() {
        let pa = a.world_point(sa.local_center);
        for (j, sb) in samples_b.iter().enumerate() {
            let pb = b.world_point(sb.local_center);
            let delta = pa.sub(pb);
            let distance_squared = delta.length_squared();
            let sum = sa.radius + sb.radius;
            if distance_squared > sum * sum {
                continue;
            }
            let distance = distance_squared.sqrt();
            let normal = if distance > 1.0e-9 {
                delta.scale(1.0 / distance)
            } else {
                Vec3::UNIT_Y
            };
            let separation = distance - sum;
            let point = pb.add(normal.scale(sb.radius));
            let friction = (a.friction() * b.friction()).sqrt();
            let key = pair_sample_key(a.id(), i, b.id(), j);
            if let Ok(contact) = ContactPoint::try_new(
                a_index,
                Some(b_index),
                point,
                normal,
                separation,
                key,
                friction,
                a.restitution().max(b.restitution()),
                0.0,
                bodies,
            ) {
                out.push(contact);
            }
        }
    }
}

fn floor_key(body_id: &str, index: usize) -> u64 {
    hash(java_string_hash(body_id) as i64 as u64, 0x5EED0000u64.wrapping_add(index as u64))
}

fn pair_sample_key(a_id: &str, ia: usize, b_id: &str, ib: usize) -> u64 {
    let inner = hash(
        java_string_hash(a_id) as i64 as u64,
        java_string_hash(b_id) as i64 as u64,
    );
    hash(inner, ((ia as u64) << 8) | ib as u64)
}

fn block_key(block: &Aabb) -> u64 {
    let min = block.min;
    hash(
        hash(min.x as i64 as u64, min.y as i64 as u64),
        min.z as i64 as u64,
    )
}

/// Java `String.hashCode()`：按 UTF-16 码元累加 `h = 31*h + c`。
fn java_string_hash(value: &str) -> i32 {
    let mut h: i32 = 0;
    for unit in value.encode_utf16() {
        h = h.wrapping_mul(31).wrapping_add(unit as i32);
    }
    h
}

/// Java `ContactGenerator.hash(long, long)`：混合两个 long，无符号右移。
pub(crate) fn hash(a: u64, b: u64) -> u64 {
    let mut h = a
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ b.wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    h ^= h >> 29;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^ (h >> 32)
}
