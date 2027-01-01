// 布娃娃创建参数与 Java `Ragdoll.create/createWith` 一一对应，不做参数打包。
#![allow(clippy::too_many_arguments)]

use std::collections::{HashMap, HashSet, VecDeque};

use crate::physics::collision::CapsuleShape;
use crate::physics::core::{PhysicsError, PhysicsWorld, RigidBody};
use crate::physics::joint::BallSocketJoint;
use crate::physics::math::{Quat, Vec3};
use crate::physics::state::{BodyTransform, RagdollSnapshot};

use super::ragdoll_definition::RagdollDefinition;

/// 由数据化拓扑组装出的布娃娃：一组胶囊刚体 + 球窝关节。
/// 定义中的 position / anchor 都是 ragdoll root 局部坐标；创建时统一施加 root 变换。
///
/// 对应 Java `dev.galaxyproline.physics.ragdoll.Ragdoll`。
///
/// **与 Java 的所有权差异**：Java 的布娃娃持有刚体对象，`addTo(world)` 之后
/// 世界与布娃娃共享同一批对象。Rust 不能共享可变所有权，因此：
/// `Ragdoll::create` 先在本地组装刚体与关节，`Ragdoll::add_to` 把刚体**移入**
/// `PhysicsWorld` 并把关节重定向到世界下标；之后所有读取/修改刚体状态的操作
/// 都要显式传入 `&PhysicsWorld` / `&mut PhysicsWorld`。
pub struct Ragdoll {
    name: String,
    /// 节点名（与 `body_indices` 一一对应）。
    node_names: Vec<String>,
    /// 刚体在 `PhysicsWorld.bodies` 中的下标（`add_to` 之后才有值）。
    body_indices: Vec<usize>,
    /// 关节 id（与 `joint_indices` 一一对应）。
    joint_ids: Vec<String>,
    /// 关节在 `PhysicsWorld.joints` 中的下标。
    joint_indices: Vec<usize>,
    /// 关节图（父节点名, 子节点名），不依赖世界即可算出碰撞黑名单。
    topology: Vec<(String, String)>,
    self_collision_depth: usize,
    /// 尚未挂进世界的刚体与关节。
    pending: Option<PendingAssembly>,
}

struct PendingAssembly {
    bodies: Vec<RigidBody>,
    joints: Vec<BallSocketJoint>,
}

impl Ragdoll {
    /// 同一具布娃娃内部，**关节图距离 ≤ 该值**的刚体之间关掉碰撞。
    ///
    /// * 0 = 全部自碰撞（人形胶囊在肩/胯本来就互相重叠 ⇒ 会一直对推）；
    /// * 1 = 只关掉直接相连的一对（上臂↔下臂）；**默认就是 1**——
    ///   严格遵循"相连的两个不碰撞、其它都照常碰撞"；
    /// * 2 = 额外连"兄弟肢体"一起关掉（上臂↔头、上臂↔另一条上臂）。
    pub const DEFAULT_SELF_COLLISION_DEPTH: usize = 1;

    /// 创建布娃娃（尚未挂进世界）。默认 `joint_beta = 0.35`、`max_joint_bias = 3.0`。
    pub fn create(
        name: &str,
        definition: &RagdollDefinition,
        root_position: Vec3,
        root_orientation: Quat,
        twist_axis: Vec3,
        friction: f64,
    ) -> Result<Ragdoll, PhysicsError> {
        Ragdoll::create_with(
            name,
            definition,
            root_position,
            root_orientation,
            twist_axis,
            friction,
            0.35,
            3.0,
        )
    }

    /// 创建布娃娃，可指定关节刚度与偏差速度上限。
    pub fn create_with(
        name: &str,
        definition: &RagdollDefinition,
        root_position: Vec3,
        root_orientation: Quat,
        twist_axis: Vec3,
        friction: f64,
        joint_beta: f64,
        max_joint_bias: f64,
    ) -> Result<Ragdoll, PhysicsError> {
        Ragdoll::create_with_mass_scale(
            name,
            definition,
            root_position,
            root_orientation,
            twist_axis,
            friction,
            joint_beta,
            max_joint_bias,
            1.0,
        )
    }

    /// 创建布娃娃，可额外指定质量倍率。
    ///
    /// `mass_scale` < 1 更"轻飘"，> 1 更"沉"；惯性矩按同一比例同步。
    pub fn create_with_mass_scale(
        name: &str,
        definition: &RagdollDefinition,
        root_position: Vec3,
        root_orientation: Quat,
        twist_axis: Vec3,
        friction: f64,
        joint_beta: f64,
        max_joint_bias: f64,
        mass_scale: f64,
    ) -> Result<Ragdoll, PhysicsError> {
        let mut bodies: Vec<RigidBody> = Vec::with_capacity(definition.nodes().len());
        let mut node_names: Vec<String> = Vec::with_capacity(definition.nodes().len());
        for node in definition.nodes() {
            let mass = (node.mass * mass_scale).max(1.0e-4);
            let shape = CapsuleShape::try_new(node.capsule_radius, node.capsule_half_length)?;
            let inertia = shape.inertia_diagonal(mass)?;
            let body = RigidBody::try_new(
                &node.name,
                mass,
                inertia,
                friction,
                0.0,
                root_position.add(root_orientation.rotate(node.rest_position)),
                root_orientation,
                Box::new(shape),
            )?;
            node_names.push(node.name.clone());
            bodies.push(body);
        }

        let mut joints: Vec<BallSocketJoint> = Vec::with_capacity(definition.joints().len());
        let mut joint_ids: Vec<String> = Vec::with_capacity(definition.joints().len());
        let mut topology: Vec<(String, String)> = Vec::with_capacity(definition.joints().len());
        for joint in definition.joints() {
            let parent = bodies
                .iter()
                .position(|body| body.id() == joint.parent)
                .ok_or_else(|| {
                    PhysicsError::invalid_argument(format!(
                        "joint references unknown node: {}",
                        joint.name
                    ))
                })?;
            let child = bodies
                .iter()
                .position(|body| body.id() == joint.child)
                .ok_or_else(|| {
                    PhysicsError::invalid_argument(format!(
                        "joint references unknown node: {}",
                        joint.name
                    ))
                })?;
            let anchor = root_position.add(root_orientation.rotate(joint.anchor));
            let built = BallSocketJoint::try_new(
                &joint.name,
                parent,
                child,
                anchor,
                twist_axis,
                joint.swing_angle,
                joint.twist_min,
                joint.twist_max,
                joint_beta,
                max_joint_bias,
                &bodies,
            )?;
            joint_ids.push(joint.name.clone());
            topology.push((joint.parent.clone(), joint.child.clone()));
            joints.push(built);
        }

        Ok(Ragdoll {
            name: name.to_string(),
            node_names,
            body_indices: Vec::new(),
            joint_ids,
            joint_indices: Vec::new(),
            topology,
            self_collision_depth: Ragdoll::DEFAULT_SELF_COLLISION_DEPTH,
            pending: Some(PendingAssembly { bodies, joints }),
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// 节点名列表（顺序与 `add_to` 挂进世界的顺序一致）。
    pub fn node_names(&self) -> &[String] {
        &self.node_names
    }

    /// 自碰撞屏蔽深度。
    pub fn self_collision_depth(&self) -> usize {
        self.self_collision_depth
    }

    /// 设置自碰撞屏蔽深度（0 = 全部自碰撞，1 = 只屏蔽直接相连的一对）。
    pub fn set_self_collision_depth(&mut self, depth: usize) {
        self.self_collision_depth = depth;
    }

    /// 注册到世界：刚体、关节，并关闭内部自碰撞。
    pub fn add_to(&mut self, world: &mut PhysicsWorld) -> Result<(), PhysicsError> {
        let pending = self.pending.take().ok_or_else(|| {
            PhysicsError::invalid_state("ragdoll has already been added to a world")
        })?;

        let base = world.body_count();
        let mut body_indices = Vec::with_capacity(pending.bodies.len());
        for body in pending.bodies {
            body_indices.push(world.add_body(body));
        }
        let mut joint_indices = Vec::with_capacity(pending.joints.len());
        for joint in pending.joints {
            let retargeted = joint.with_body_indices(joint.parent() + base, joint.child() + base);
            joint_indices.push(world.add_joint(retargeted));
        }
        self.body_indices = body_indices;
        self.joint_indices = joint_indices;

        // 关闭内部自碰撞：关节图距离 ≤ self_collision_depth 的刚体对。
        let index_of: HashMap<&str, usize> = self
            .node_names
            .iter()
            .zip(self.body_indices.iter())
            .map(|(name, index)| (name.as_str(), *index))
            .collect();
        for (origin, others) in self.collision_exclusions() {
            let a = match index_of.get(origin.as_str()) {
                Some(a) => *a,
                None => continue,
            };
            for other in others {
                if let Some(b) = index_of.get(other.as_str()) {
                    world.disable_collision(a, *b);
                }
            }
        }
        Ok(())
    }

    /// 从世界摘除：刚体与关节一并移除，避免布娃娃回收后仍参与求解。
    pub fn remove_from(&mut self, world: &mut PhysicsWorld) -> Result<(), PhysicsError> {
        let mut joints = self.joint_indices.clone();
        joints.sort_unstable_by(|a, b| b.cmp(a));
        for index in joints {
            if index < world.joint_count() {
                world.remove_joint(index)?;
            }
        }
        let mut bodies = self.body_indices.clone();
        bodies.sort_unstable_by(|a, b| b.cmp(a));
        for index in bodies {
            if index < world.body_count() {
                world.remove_body(index)?;
            }
        }
        self.body_indices.clear();
        self.joint_indices.clear();
        Ok(())
    }

    /// 取某个节点的刚体。
    pub fn body<'w>(&self, world: &'w PhysicsWorld, node_name: &str) -> Option<&'w RigidBody> {
        let slot = self.node_names.iter().position(|name| name == node_name)?;
        let index = self.resolve_body_index(world, slot)?;
        world.body(index)
    }

    /// 取某个节点的刚体（**可写**）。
    ///
    /// 对应 Java 侧 `Ragdoll.bodies()` 给的是**可变**刚体表：拖动时要把被抓住的
    /// 那一段的速度直接改掉（`setLinearVelocity` / `setAngularVelocity`），
    /// 所以这里需要一条可写的路。
    ///
    /// ⚠️ 这是**补齐 Java 的可变语义**，不是改物理数值：刚体的位置、姿态、质量、
    /// 惯量一概不动，只改速度。
    pub fn body_mut<'w>(
        &self,
        world: &'w mut PhysicsWorld,
        node_name: &str,
    ) -> Option<&'w mut RigidBody> {
        let slot = self.node_names.iter().position(|name| name == node_name)?;
        let index = self.resolve_body_index(world, slot)?;
        world.body_mut(index)
    }

    /// 全部刚体（按节点顺序）。
    pub fn bodies<'w>(&self, world: &'w PhysicsWorld) -> Vec<&'w RigidBody> {
        let mut result = Vec::with_capacity(self.node_names.len());
        for slot in 0..self.node_names.len() {
            if let Some(index) = self.resolve_body_index(world, slot)
                && let Some(body) = world.body(index) {
                    result.push(body);
                }
        }
        result
    }

    /// 根刚体（节点列表里的第一个）。
    pub fn root<'w>(&self, world: &'w PhysicsWorld) -> Option<&'w RigidBody> {
        self.bodies(world).into_iter().next()
    }

    /// 关节列表。
    pub fn joints<'w>(&self, world: &'w PhysicsWorld) -> Vec<&'w BallSocketJoint> {
        let mut result = Vec::with_capacity(self.joint_ids.len());
        for slot in 0..self.joint_ids.len() {
            if let Some(index) = self.resolve_joint_index(world, slot)
                && let Some(joint) = world.joint(index) {
                    result.push(joint);
                }
        }
        result
    }

    /// 计算内部碰撞黑名单：关节图距离 ≤ `self_collision_depth` 的刚体对。
    ///
    /// 相邻肢体（上臂↔下臂）与共享父节点的兄弟肢体（上臂↔头、上臂↔另一条上臂）
    /// 在关节处本来就重叠，允许互撞只会变成永久的穿透对推。
    pub fn collision_exclusions(&self) -> HashMap<String, HashSet<String>> {
        let mut graph: HashMap<String, Vec<String>> = HashMap::new();
        for name in &self.node_names {
            graph.entry(name.clone()).or_default();
        }
        for (parent, child) in &self.topology {
            graph
                .entry(parent.clone())
                .or_default()
                .push(child.clone());
            graph.entry(child.clone()).or_default().push(parent.clone());
        }

        let mut exclusions = HashMap::with_capacity(graph.len());
        for origin in graph.keys() {
            let distance = breadth_first(&graph, origin);
            let mut excluded = HashSet::new();
            for (name, steps) in distance {
                if name == *origin {
                    continue;
                }
                if steps <= self.self_collision_depth {
                    excluded.insert(name);
                }
            }
            exclusions.insert(origin.clone(), excluded);
        }
        exclusions
    }

    /// 死亡瞬间的姿态吸附：把每个刚体摆到给定姿态后再释放（速度清零）。
    pub fn snap_to(
        &self,
        world: &mut PhysicsWorld,
        positions: &HashMap<String, Vec3>,
        orientations: &HashMap<String, Quat>,
    ) {
        for slot in 0..self.node_names.len() {
            let index = match self.resolve_body_index(world, slot) {
                Some(index) => index,
                None => continue,
            };
            let name = &self.node_names[slot];
            let body = match world.body_mut(index) {
                Some(body) => body,
                None => continue,
            };
            if let Some(position) = positions.get(name) {
                body.set_position(*position);
            }
            if let Some(orientation) = orientations.get(name) {
                body.set_orientation(*orientation);
            }
            body.set_linear_velocity(Vec3::ZERO);
            body.set_angular_velocity(Vec3::ZERO);
        }
    }

    /// 释放：给所有刚体同一个线速度/角速度。
    pub fn release(&self, world: &mut PhysicsWorld, linear_velocity: Vec3, angular_velocity: Vec3) {
        for slot in 0..self.node_names.len() {
            let index = match self.resolve_body_index(world, slot) {
                Some(index) => index,
                None => continue,
            };
            if let Some(body) = world.body_mut(index) {
                body.set_linear_velocity(linear_velocity);
                body.set_angular_velocity(angular_velocity);
            }
        }
    }

    pub fn max_anchor_error(&self, world: &PhysicsWorld) -> f64 {
        let mut worst: f64 = 0.0;
        for slot in 0..self.joint_ids.len() {
            if let Some(index) = self.resolve_joint_index(world, slot)
                && let Some(joint) = world.joint(index) {
                    worst = worst.max(joint.anchor_error(world.bodies()));
                }
        }
        worst
    }

    pub fn total_mass(&self, world: &PhysicsWorld) -> f64 {
        let mut total = 0.0;
        for body in self.bodies(world) {
            total += body.mass();
        }
        total
    }

    /// 生成当前姿态快照，供网络同步与渲染插值。
    pub fn snapshot(&self, world: &PhysicsWorld, tick: i64) -> RagdollSnapshot {
        let mut transforms = Vec::with_capacity(self.node_names.len());
        for slot in 0..self.node_names.len() {
            if let Some(index) = self.resolve_body_index(world, slot)
                && let Some(body) = world.body(index) {
                    transforms.push(BodyTransform {
                        node: body.id().to_string(),
                        position: body.position(),
                        orientation: body.orientation(),
                    });
                }
        }
        RagdollSnapshot::try_new(&self.name, tick, transforms)
            .unwrap_or_else(|_| RagdollSnapshot::empty(self.name.clone(), tick))
    }

    /// 把快照姿态写回刚体（调试用：客户端回放/断线重连时对齐）。
    pub fn apply_snapshot(&self, world: &mut PhysicsWorld, snapshot: &RagdollSnapshot) {
        for transform in &snapshot.bodies {
            let slot = match self.node_names.iter().position(|name| *name == transform.node) {
                Some(slot) => slot,
                None => continue,
            };
            let index = match self.resolve_body_index(world, slot) {
                Some(index) => index,
                None => continue,
            };
            if let Some(body) = world.body_mut(index) {
                body.set_position(transform.position);
                body.set_orientation(transform.orientation);
            }
        }
    }

    pub fn center_of_mass(&self, world: &PhysicsWorld) -> Vec3 {
        let mut sum = Vec3::ZERO;
        let mut mass = 0.0;
        for body in self.bodies(world) {
            sum = sum.add_scaled(body.position(), body.mass());
            mass += body.mass();
        }
        sum.scale(1.0 / mass)
    }

    /// 所有刚体都已休眠。
    pub fn is_asleep(&self, world: &PhysicsWorld) -> bool {
        for body in self.bodies(world) {
            if !body.is_asleep() {
                return false;
            }
        }
        true
    }

    /// 整体判定：每一段都慢到"看起来静止"才认为这一帧是静止的。
    pub fn is_at_rest(&self, world: &PhysicsWorld, linear_epsilon: f64, angular_epsilon: f64) -> bool {
        let linear_squared = linear_epsilon * linear_epsilon;
        let angular_squared = angular_epsilon * angular_epsilon;
        for body in self.bodies(world) {
            if body.linear_velocity().length_squared() > linear_squared {
                return false;
            }
            if body.angular_velocity().length_squared() > angular_squared {
                return false;
            }
        }
        true
    }

    /// 整体休眠：速度清零且不再参与积分（回收前的"尸体"状态）。
    pub fn sleep(&self, world: &mut PhysicsWorld) {
        for slot in 0..self.node_names.len() {
            if let Some(index) = self.resolve_body_index(world, slot)
                && let Some(body) = world.body_mut(index) {
                    body.sleep();
                }
        }
    }

    pub fn wake(&self, world: &mut PhysicsWorld) {
        for slot in 0..self.node_names.len() {
            if let Some(index) = self.resolve_body_index(world, slot)
                && let Some(body) = world.body_mut(index) {
                    body.wake();
                }
        }
    }

    /// 刚体下标可能被 `PhysicsWorld::remove_body` 的"删除后前移"影响，
    /// 这里用节点名兜底重新定位。
    fn resolve_body_index(&self, world: &PhysicsWorld, slot: usize) -> Option<usize> {
        let expected = self.node_names.get(slot)?;
        let cached = self.body_indices.get(slot).copied()?;
        if let Some(body) = world.body(cached)
            && body.id() == expected {
                return Some(cached);
            }
        world.body_index_by_id(expected)
    }

    fn resolve_joint_index(&self, world: &PhysicsWorld, slot: usize) -> Option<usize> {
        let expected = self.joint_ids.get(slot)?;
        let cached = self.joint_indices.get(slot).copied()?;
        if let Some(joint) = world.joint(cached)
            && joint.id() == expected {
                return Some(cached);
            }
        world.joint_index_by_id(expected)
    }
}

fn breadth_first(graph: &HashMap<String, Vec<String>>, origin: &str) -> HashMap<String, usize> {
    let mut distance = HashMap::new();
    let mut queue: VecDeque<String> = VecDeque::new();
    distance.insert(origin.to_string(), 0);
    queue.push_back(origin.to_string());
    while let Some(current) = queue.pop_front() {
        let next = distance.get(&current).copied().unwrap_or(0) + 1;
        if let Some(neighbours) = graph.get(&current) {
            for neighbour in neighbours {
                if distance.contains_key(neighbour) {
                    continue;
                }
                distance.insert(neighbour.clone(), next);
                queue.push_back(neighbour.clone());
            }
        }
    }
    distance
}
