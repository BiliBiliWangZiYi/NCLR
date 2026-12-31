use std::collections::BTreeMap;

use crate::physics::core::PhysicsError;
use crate::physics::state::{BodyTransform, RagdollSnapshot};

/// 客户端两帧插值（研究文档 R10）：服务端每 tick 一步，渲染在最近两步之间插值。
/// 只接受单调递增的 tick，过期包直接丢弃。
///
/// 对应 Java `dev.galaxyproline.physics.render.PoseInterpolator`。
pub struct PoseInterpolator {
    previous: Option<RagdollSnapshot>,
    current: Option<RagdollSnapshot>,
}

impl PoseInterpolator {
    pub fn of(initial: RagdollSnapshot) -> PoseInterpolator {
        let mut interpolator = PoseInterpolator {
            previous: None,
            current: None,
        };
        interpolator.accept(initial);
        interpolator
    }

    /// 收下一帧快照。`false` 表示过期（tick 不大于当前帧）被丢弃。
    pub fn accept(&mut self, snapshot: RagdollSnapshot) -> bool {
        if let Some(current) = &self.current {
            if snapshot.tick <= current.tick {
                return false;
            }
            self.previous = Some(current.clone());
        }
        self.current = Some(snapshot);
        true
    }

    pub fn current(&self) -> Option<&RagdollSnapshot> {
        self.current.as_ref()
    }

    pub fn previous(&self) -> Option<&RagdollSnapshot> {
        self.previous.as_ref()
    }

    pub fn tick(&self) -> i64 {
        self.current
            .as_ref()
            .map(|current| current.tick)
            .unwrap_or(i64::MIN)
    }

    pub fn has_interpolation_pair(&self) -> bool {
        self.previous.is_some() && self.current.is_some()
    }

    /// `alpha`：0 = 上一 tick，1 = 当前 tick。
    pub fn sample(&self, alpha: f64) -> Result<RagdollSnapshot, PhysicsError> {
        let current = self
            .current
            .as_ref()
            .ok_or_else(|| PhysicsError::invalid_state("尚无快照"))?;
        match &self.previous {
            None => Ok(current.clone()),
            Some(previous) => Ok(RagdollSnapshot::interpolate(
                Some(previous),
                current,
                alpha,
            )),
        }
    }

    /// 渲染用：节点名 → 变换（按名排序，保证渲染顺序稳定）。
    pub fn sample_by_node(&self, alpha: f64) -> Result<BTreeMap<String, BodyTransform>, PhysicsError> {
        let snapshot = self.sample(alpha)?;
        let mut map = BTreeMap::new();
        for body in snapshot.bodies {
            map.insert(body.node.clone(), body);
        }
        Ok(map)
    }

    pub fn for_each<F>(&self, mut consumer: F, alpha: f64) -> Result<(), PhysicsError>
    where
        F: FnMut(&str, &BodyTransform),
    {
        for (node, transform) in self.sample_by_node(alpha)? {
            consumer(&node, &transform);
        }
        Ok(())
    }
}
