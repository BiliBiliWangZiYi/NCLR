// `dt` 校验刻意用"取反比较"：NaN 让 `dt > 0.0` 为 false，取反后即判非法，
// 不会把 NaN 步长带进积分。clippy 建议的改写会放过 NaN，故在此显式豁免。
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use std::collections::{HashMap, HashSet};

use crate::physics::collision::{CollisionWorld, ContactGenerator, FluidSolver};
use crate::physics::core::{PhysicsError, RigidBody, StepStats};
use crate::physics::joint::BallSocketJoint;
use crate::physics::math::Vec3;
use crate::physics::solver::{ContactSolver, SolverConfig, WarmStart};

/// 多刚体世界：子步进 + 顺序冲量 + 球窝关节。
/// 每个子步的顺序固定为「积分速度 → 生成接触 → 预热 → 迭代求解 → 积分姿态」。
///
/// 对应 Java `dev.galaxyproline.physics.core.PhysicsWorld`。
///
/// Java 里 `List<RigidBody>` / `List<BallSocketJoint>` 靠对象引用互联；
/// Rust 里刚体归 `PhysicsWorld` 所有，关节用 `usize` 身体索引指向它们。
pub struct PhysicsWorld {
    gravity: Vec3,
    static_world: Box<dyn CollisionWorld>,
    config: SolverConfig,
    solver: ContactSolver,
    generator: ContactGenerator,

    bodies: Vec<RigidBody>,
    joints: Vec<BallSocketJoint>,
    /// 碰撞过滤：同一布娃娃内部默认不互相碰撞，避免关节两侧互撞抖动。
    exclusions: HashMap<usize, HashSet<usize>>,
    /// 预热冲量缓存（Java 用 `Map<Long, WarmStart>`）。
    warm_start: HashMap<u64, WarmStart>,
    last_stats: StepStats,
}

impl PhysicsWorld {
    /// Java 构造器只检查 `null`（Rust 里不存在 `null`），因此这里不会失败。
    pub fn new(
        gravity: Vec3,
        static_world: Box<dyn CollisionWorld>,
        config: SolverConfig,
    ) -> PhysicsWorld {
        let solver = ContactSolver::new(config);
        PhysicsWorld {
            gravity,
            static_world,
            config,
            solver,
            generator: ContactGenerator::new(),
            bodies: Vec::new(),
            joints: Vec::new(),
            exclusions: HashMap::new(),
            warm_start: HashMap::new(),
            last_stats: StepStats::empty(),
        }
    }

    /// 加入刚体，返回它在 `bodies` 中的索引。
    pub fn add_body(&mut self, body: RigidBody) -> usize {
        self.bodies.push(body);
        self.bodies.len() - 1
    }

    /// 加入关节，返回它在 `joints` 中的索引。
    pub fn add_joint(&mut self, joint: BallSocketJoint) -> usize {
        self.joints.push(joint);
        self.joints.len() - 1
    }

    /// 移除刚体及其挂在它身上的关节与碰撞过滤项。
    ///
    /// 与 Java 不同，Rust 的 `Vec` 删除会让后面的下标前移，
    /// 因此这里同步修正剩余关节与过滤表里的身体索引。
    pub fn remove_body(&mut self, index: usize) -> Result<(), PhysicsError> {
        if index >= self.bodies.len() {
            return Err(PhysicsError::index_out_of_bounds("bodies", index));
        }
        self.bodies.remove(index);

        let mut kept = Vec::with_capacity(self.joints.len());
        for joint in self.joints.drain(..) {
            let parent = joint.parent();
            let child = joint.child();
            if parent == index || child == index {
                continue;
            }
            let new_parent = if parent > index { parent - 1 } else { parent };
            let new_child = if child > index { child - 1 } else { child };
            kept.push(joint.with_body_indices(new_parent, new_child));
        }
        self.joints = kept;

        let mut exclusions = HashMap::with_capacity(self.exclusions.len());
        for (key, others) in self.exclusions.drain() {
            if key == index {
                continue;
            }
            let new_key = if key > index { key - 1 } else { key };
            let mut new_others = HashSet::with_capacity(others.len());
            for other in others {
                if other == index {
                    continue;
                }
                new_others.insert(if other > index { other - 1 } else { other });
            }
            exclusions.insert(new_key, new_others);
        }
        self.exclusions = exclusions;

        self.warm_start.clear();
        Ok(())
    }

    /// 移除关节（按索引）。
    pub fn remove_joint(&mut self, index: usize) -> Result<(), PhysicsError> {
        if index >= self.joints.len() {
            return Err(PhysicsError::index_out_of_bounds("joints", index));
        }
        self.joints.remove(index);
        Ok(())
    }

    /// 同一布娃娃内部的刚体默认不互相碰撞，避免关节两侧互撞抖动。
    pub fn disable_collision(&mut self, a: usize, b: usize) {
        self.exclusions.entry(a).or_default().insert(b);
        self.exclusions.entry(b).or_default().insert(a);
    }

    pub fn is_excluded(&self, a: usize, b: usize) -> bool {
        self.exclusions
            .get(&a)
            .map(|others| others.contains(&b))
            .unwrap_or(false)
    }

    pub fn bodies(&self) -> &[RigidBody] {
        &self.bodies
    }

    pub fn body(&self, index: usize) -> Option<&RigidBody> {
        self.bodies.get(index)
    }

    pub fn body_mut(&mut self, index: usize) -> Option<&mut RigidBody> {
        self.bodies.get_mut(index)
    }

    /// 按刚体 id 查找下标（布娃娃用它把节点名映射回世界下标）。
    pub fn body_index_by_id(&self, id: &str) -> Option<usize> {
        self.bodies.iter().position(|body| body.id() == id)
    }

    pub fn body_count(&self) -> usize {
        self.bodies.len()
    }

    pub fn joints(&self) -> &[BallSocketJoint] {
        &self.joints
    }

    pub fn joint(&self, index: usize) -> Option<&BallSocketJoint> {
        self.joints.get(index)
    }

    pub fn joint_count(&self) -> usize {
        self.joints.len()
    }

    /// 按关节 id 查找下标。
    pub fn joint_index_by_id(&self, id: &str) -> Option<usize> {
        self.joints.iter().position(|joint| joint.id() == id)
    }

    pub fn static_world(&self) -> &dyn CollisionWorld {
        self.static_world.as_ref()
    }

    pub fn config(&self) -> &SolverConfig {
        &self.config
    }

    pub fn last_stats(&self) -> &StepStats {
        &self.last_stats
    }

    pub fn gravity(&self) -> Vec3 {
        self.gravity
    }

    /// 运行时调重力（例如让布娃娃"轻一点"）。负值朝下。
    pub fn set_gravity(&mut self, gravity: Vec3) {
        self.gravity = gravity;
    }

    /// 推进一个 tick。内部按 `config.substeps` 拆成多个子步。
    pub fn step(&mut self, dt: f64) -> Result<(), PhysicsError> {
        if !(dt > 0.0) {
            return Err(PhysicsError::invalid_argument("dt must be positive"));
        }
        // 拆开借用：`bodies` 与 `joints` 需要同时可变借用，Rust 不允许同一结构体上
        // 两个 `&mut self` 方法借用，因此这里一次性解构出互不相干的字段引用。
        let PhysicsWorld {
            gravity,
            static_world,
            config,
            solver,
            generator,
            bodies,
            joints,
            exclusions,
            warm_start,
            last_stats,
        } = self;
        let gravity = *gravity;
        let static_world: &dyn CollisionWorld = static_world.as_ref();
        let exclusions: &HashMap<usize, HashSet<usize>> = exclusions;
        let h = dt / config.substeps as f64;
        let mut impulses: HashMap<String, f64> = HashMap::new();
        let mut contact_count = 0usize;

        // 休眠刚体完全不参与本 tick：不加重力、不积分、不生成接触。
        // 布娃娃静止后由上层判定后 sleep，避免"永远在抖"和无人时的 CPU 浪费。
        let awake: Vec<usize> = (0..bodies.len())
            .filter(|&index| !bodies[index].is_asleep())
            .collect();

        for _ in 0..config.substeps {
            for &index in &awake {
                bodies[index].integrate_velocity(gravity, h);
            }
            FluidSolver::apply(bodies.as_mut_slice(), &awake, static_world, gravity, h);

            let mut contacts = generator.against_world(static_world, bodies, &awake);
            contacts.extend(generator.between_bodies(bodies, &awake, |a, b| {
                exclusions
                    .get(&a)
                    .map(|others| others.contains(&b))
                    .unwrap_or(false)
            }));
            contact_count = contacts.len();

            let active_joints: Vec<usize> = (0..joints.len())
                .filter(|&index| {
                    let joint = &joints[index];
                    !(bodies[joint.parent()].is_asleep() || bodies[joint.child()].is_asleep())
                })
                .collect();

            solver.prepare(&mut contacts, bodies, h);
            solver.warm_start(&mut contacts, bodies.as_mut_slice(), warm_start);
            for &index in &active_joints {
                joints[index].pre_step(bodies.as_mut_slice(), h);
            }

            for _ in 0..config.iterations {
                for &index in &active_joints {
                    joints[index].solve_velocity(bodies.as_mut_slice(), h);
                }
                for contact in contacts.iter_mut() {
                    solver.solve_normal(contact, bodies.as_mut_slice());
                }
                for contact in contacts.iter_mut() {
                    solver.solve_friction(contact, bodies.as_mut_slice());
                }
            }

            solver.store(&contacts, warm_start);
            for &index in &awake {
                bodies[index].integrate_transform(h);
            }

            for contact in &contacts {
                let a_id = bodies[contact.a].id().to_string();
                *impulses.entry(a_id).or_insert(0.0) += contact.normal_impulse;
                if let Some(b) = contact.b {
                    let b_id = bodies[b].id().to_string();
                    *impulses.entry(b_id).or_insert(0.0) += contact.normal_impulse;
                }
            }
        }

        for &index in &awake {
            let (linear_damping, angular_damping) = (config.linear_damping, config.angular_damping);
            bodies[index].damp(linear_damping, angular_damping);
        }
        for &index in &awake {
            clamp_velocities(&mut bodies[index], config);
        }
        *last_stats = StepStats::new(contact_count, impulses);
        Ok(())
    }

    /// 清空预热冲量缓存（例如布娃娃被吸附到新位置后）。
    pub fn reset_impulse_cache(&mut self) {
        self.warm_start.clear();
    }
}

/// 保护栏：极端冲击下的速度上限，防止数值发散成"飞天"。
fn clamp_velocities(body: &mut RigidBody, config: &SolverConfig) {
    let linear = body.linear_velocity();
    if linear.length_squared() > config.max_linear_velocity * config.max_linear_velocity {
        body.set_linear_velocity(linear.normalized().scale(config.max_linear_velocity));
    }
    let angular = body.angular_velocity();
    if angular.length_squared() > config.max_angular_velocity * config.max_angular_velocity {
        body.set_angular_velocity(angular.normalized().scale(config.max_angular_velocity));
    }
}
