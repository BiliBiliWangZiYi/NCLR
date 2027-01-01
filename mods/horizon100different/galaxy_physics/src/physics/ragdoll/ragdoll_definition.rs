use crate::physics::core::PhysicsError;
use crate::physics::math::Vec3;

/// 布娃娃拓扑：数据与代码分离。节点给出胶囊尺寸与静止位置，
/// 惯性张量由胶囊尺寸按解析公式推导（不手填，避免"手填惯性"与几何不一致）。
///
/// 对应 Java `dev.galaxyproline.physics.ragdoll.RagdollDefinition`（record）。
#[derive(Clone, Debug, PartialEq)]
pub struct RagdollDefinition {
    nodes: Vec<NodeDefinition>,
    joints: Vec<JointDefinition>,
}

/// 一个身体节点。
///
/// * `rest_position`：ragdoll root 局部坐标
/// * `capsule_radius`：胶囊半径
/// * `capsule_half_length`：胶囊圆柱段半长（不含两端半球）
#[derive(Clone, Debug, PartialEq)]
pub struct NodeDefinition {
    pub name: String,
    pub mass: f64,
    pub rest_position: Vec3,
    pub capsule_radius: f64,
    pub capsule_half_length: f64,
}

/// 一个关节。
///
/// * `anchor`：关节锚点（ragdoll root 局部坐标）
/// * `swing_angle`：swing 锥半角（弧度）
/// * `twist_min` / `twist_max`：绕 twist 轴的最小/最大角（弧度）
#[derive(Clone, Debug, PartialEq)]
pub struct JointDefinition {
    pub name: String,
    pub parent: String,
    pub child: String,
    pub anchor: Vec3,
    pub swing_angle: f64,
    pub twist_min: f64,
    pub twist_max: f64,
}

impl RagdollDefinition {
    /// Java record 紧凑构造器里"至少要有一个节点"的检查。
    pub fn try_new(
        nodes: Vec<NodeDefinition>,
        joints: Vec<JointDefinition>,
    ) -> Result<RagdollDefinition, PhysicsError> {
        if nodes.is_empty() {
            return Err(PhysicsError::invalid_argument(
                "ragdoll needs at least one node",
            ));
        }
        Ok(RagdollDefinition { nodes, joints })
    }

    pub fn nodes(&self) -> &[NodeDefinition] {
        &self.nodes
    }

    pub fn joints(&self) -> &[JointDefinition] {
        &self.joints
    }

    /// 按名字取节点；找不到时返回错误（Java 版抛 `IllegalArgumentException`）。
    pub fn node(&self, name: &str) -> Result<&NodeDefinition, PhysicsError> {
        self.nodes
            .iter()
            .find(|node| node.name == name)
            .ok_or_else(|| PhysicsError::invalid_argument(format!("unknown node: {name}")))
    }

    /// 按名字取关节；找不到时返回错误。
    pub fn joint(&self, name: &str) -> Result<&JointDefinition, PhysicsError> {
        self.joints
            .iter()
            .find(|joint| joint.name == name)
            .ok_or_else(|| PhysicsError::invalid_argument(format!("unknown joint: {name}")))
    }
}
