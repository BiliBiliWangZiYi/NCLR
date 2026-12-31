use crate::physics::math::Vec3;

/// 预热冲量缓存：同一接触在相邻 tick 之间沿用上一 tick 的法向冲量。
///
/// Java 里是 `ContactSolver.WarmStart`（嵌套 record）；Rust 没有"类型里的类型"，
/// 因此放在模块层，路径为 `solver::WarmStart`。
#[derive(Clone, Copy, Debug)]
pub struct WarmStart {
    pub normal_impulse: f64,
    pub normal: Vec3,
}
