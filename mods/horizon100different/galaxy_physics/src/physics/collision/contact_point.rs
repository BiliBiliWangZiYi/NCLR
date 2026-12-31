use crate::physics::core::{PhysicsError, RigidBody};
use crate::physics::math::Vec3;

/// 一个待求解的接触约束。字段可变是为了在迭代中累积冲量。
/// 约定：normal 从 B 指向 A，A 沿 +normal 被推开；separation < 0 表示穿透。
///
/// 对应 Java `dev.galaxyproline.physics.collision.ContactPoint`。
/// Java 里 `a` / `b` 是刚体引用，Rust 里改成身体索引（`PhysicsWorld` 拥有 `Vec<RigidBody>`）。
#[derive(Clone, Debug)]
pub struct ContactPoint {
    /// 身体 A 的索引（永远是动态刚体）。
    pub a: usize,
    /// 身体 B 的索引；`None` 表示与静态世界（地面/方块）接触。
    pub b: Option<usize>,
    pub point: Vec3,
    pub normal: Vec3,
    pub separation: f64,
    pub ra: Vec3,
    pub rb: Vec3,
    pub key: u64,
    pub friction: f64,
    /// 恢复系数（取接触两侧的较大值）：粘液块就是靠这个弹起来。
    pub restitution: f64,
    /// 法向粘附速度上限（蜂蜜块）：接触时额外朝表面拉的速度，0 表示不粘。
    pub adhesion: f64,

    pub tangent_u: Vec3,
    pub tangent_v: Vec3,
    pub normal_mass: f64,
    pub tangent_mass_u: f64,
    pub tangent_mass_v: f64,
    pub target_normal_velocity: f64,
    pub normal_impulse: f64,
    pub tangent_impulse_u: f64,
    pub tangent_impulse_v: f64,
}

impl ContactPoint {
    /// `bodies` 用来算 `ra` / `rb`（相对各自质心的力臂），与 Java 构造器一致。
    #[allow(clippy::too_many_arguments)]
    pub fn try_new(
        a: usize,
        b: Option<usize>,
        point: Vec3,
        normal: Vec3,
        separation: f64,
        key: u64,
        friction: f64,
        restitution: f64,
        adhesion: f64,
        bodies: &[RigidBody],
    ) -> Result<ContactPoint, PhysicsError> {
        let body_a = bodies
            .get(a)
            .ok_or_else(|| PhysicsError::index_out_of_bounds("bodies", a))?;
        let ra = point.sub(body_a.position());
        let rb = match b {
            Some(index) => {
                let body_b = bodies
                    .get(index)
                    .ok_or_else(|| PhysicsError::index_out_of_bounds("bodies", index))?;
                point.sub(body_b.position())
            }
            None => Vec3::ZERO,
        };
        Ok(ContactPoint {
            a,
            b,
            point,
            normal,
            separation,
            ra,
            rb,
            key,
            friction,
            restitution,
            adhesion,
            tangent_u: Vec3::ZERO,
            tangent_v: Vec3::ZERO,
            normal_mass: 0.0,
            tangent_mass_u: 0.0,
            tangent_mass_v: 0.0,
            target_normal_velocity: 0.0,
            normal_impulse: 0.0,
            tangent_impulse_u: 0.0,
            tangent_impulse_v: 0.0,
        })
    }

    /// 接触点处的相对速度（不含静态世界）。
    pub fn velocity_at_contact(&self, bodies: &[RigidBody]) -> Vec3 {
        let body_a = &bodies[self.a];
        let va = body_a
            .linear_velocity()
            .add(body_a.angular_velocity().cross(self.ra));
        match self.b {
            None => va,
            Some(index) => {
                let body_b = &bodies[index];
                va.sub(
                    body_b
                        .linear_velocity()
                        .add(body_b.angular_velocity().cross(self.rb)),
                )
            }
        }
    }
}
