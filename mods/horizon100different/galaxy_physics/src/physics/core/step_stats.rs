use std::collections::HashMap;

/// 单 tick 的统计量，供判据与监视器使用。
///
/// 对应 Java `dev.galaxyproline.physics.core.StepStats`（record）。
#[derive(Clone, Debug, Default)]
pub struct StepStats {
    /// 本 tick 最后一个子步产生的接触数量（Java 版同样只保留最后一次子步的值）。
    pub contact_count: usize,
    /// 各刚体在整个 tick 内累积的法向冲量。
    pub normal_impulse_by_body: HashMap<String, f64>,
}

impl StepStats {
    /// Java `StepStats.EMPTY`。
    pub fn empty() -> Self {
        StepStats {
            contact_count: 0,
            normal_impulse_by_body: HashMap::new(),
        }
    }

    pub fn new(contact_count: usize, normal_impulse_by_body: HashMap<String, f64>) -> Self {
        StepStats {
            contact_count,
            normal_impulse_by_body,
        }
    }

    /// 某个刚体在本 tick 承受的平均法向支撑力；静止时应等于 m·g。
    pub fn support_force(&self, body_id: &str, dt: f64) -> f64 {
        let impulse = self
            .normal_impulse_by_body
            .get(body_id)
            .copied()
            .unwrap_or(0.0);
        impulse / dt.max(1.0e-9)
    }
}
