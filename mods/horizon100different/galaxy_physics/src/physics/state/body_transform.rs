use crate::physics::core::PhysicsError;
use crate::physics::math::{Quat, Vec3};

/// 单段刚体的世界变换，客户端渲染与网络同步的最小单元。
///
/// 对应 Java `dev.galaxyproline.physics.state.BodyTransform`（record）。
#[derive(Clone, Debug, PartialEq)]
pub struct BodyTransform {
    pub node: String,
    pub position: Vec3,
    pub orientation: Quat,
}

impl BodyTransform {
    /// Java record 紧凑构造器里的校验；姿态在这里被归一化。
    pub fn try_new(
        node: &str,
        position: Vec3,
        orientation: Quat,
    ) -> Result<BodyTransform, PhysicsError> {
        if node.trim().is_empty() {
            return Err(PhysicsError::invalid_argument("node name is required"));
        }
        if !position.is_finite() {
            return Err(PhysicsError::invalid_argument(format!(
                "position must be finite: {node}"
            )));
        }
        Ok(BodyTransform {
            node: node.to_string(),
            position,
            orientation: orientation.normalized(),
        })
    }
}
