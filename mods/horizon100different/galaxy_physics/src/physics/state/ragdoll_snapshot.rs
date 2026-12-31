use crate::physics::core::PhysicsError;
use crate::physics::math::Quat;

use super::body_transform::BodyTransform;

/// 一具布娃娃在某一 tick 的完整姿态快照。
/// 服务端权威：每个 tick 生成一份；客户端只做插值，不做模拟。
///
/// 对应 Java `dev.galaxyproline.physics.state.RagdollSnapshot`（record）。
#[derive(Clone, Debug, PartialEq)]
pub struct RagdollSnapshot {
    pub id: String,
    pub tick: i64,
    pub bodies: Vec<BodyTransform>,
}

impl RagdollSnapshot {
    /// Java record 紧凑构造器里的校验。
    pub fn try_new(
        id: &str,
        tick: i64,
        bodies: Vec<BodyTransform>,
    ) -> Result<RagdollSnapshot, PhysicsError> {
        if id.trim().is_empty() {
            return Err(PhysicsError::invalid_argument("ragdoll id is required"));
        }
        if bodies.is_empty() {
            return Err(PhysicsError::invalid_argument(
                "snapshot needs at least one body",
            ));
        }
        Ok(RagdollSnapshot {
            id: id.to_string(),
            tick,
            bodies,
        })
    }

    /// 不做校验的构造（用于"布娃娃还没挂进世界"这种退化情况）。
    pub fn empty(id: impl Into<String>, tick: i64) -> RagdollSnapshot {
        RagdollSnapshot {
            id: id.into(),
            tick,
            bodies: Vec::new(),
        }
    }

    pub fn body(&self, node: &str) -> Option<&BodyTransform> {
        self.bodies.iter().find(|body| body.node == node)
    }

    pub fn same_topology(&self, other: &RagdollSnapshot) -> bool {
        if self.bodies.len() != other.bodies.len() {
            return false;
        }
        for (a, b) in self.bodies.iter().zip(other.bodies.iter()) {
            if a.node != b.node {
                return false;
            }
        }
        true
    }

    /// 逐段 nlerp（四元数走最短路径），节点名对不上时退回 `current` 的姿态。
    pub fn interpolate(
        previous: Option<&RagdollSnapshot>,
        current: &RagdollSnapshot,
        alpha: f64,
    ) -> RagdollSnapshot {
        let previous = match previous {
            Some(previous) if previous.same_topology(current) => previous,
            _ => return current.clone(),
        };
        let t = alpha.clamp(0.0, 1.0);
        let mut blended = Vec::with_capacity(current.bodies.len());
        for now in &current.bodies {
            let before = match previous.body(&now.node) {
                Some(before) => before,
                None => {
                    blended.push(now.clone());
                    continue;
                }
            };
            let position = before
                .position
                .add(now.position.sub(before.position).scale(t));
            let orientation = Quat::nlerp(before.orientation, now.orientation, t);
            blended.push(BodyTransform {
                node: now.node.clone(),
                position,
                orientation,
            });
        }
        RagdollSnapshot {
            id: current.id.clone(),
            tick: current.tick,
            bodies: blended,
        }
    }
}
