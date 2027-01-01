//! 物理库模块树。目录结构与 Java 包 `dev.galaxyproline.physics` 一一对应。
//!
//! ```text
//! math/       Vec3, Quat（含四元数指数映射积分）, Mat3（含 skew / 旋转项 / 求逆求解）
//! core/       RigidBody（胶囊或方块形状 + 惯性张量）, PhysicsWorld（子步进主循环）, StepStats
//! collision/  CollisionShape, CapsuleShape, BoxShape, SphereSample, CollisionWorld（适配接口）,
//!             ContactGenerator（世界/刚体对）, ContactPoint, StaticWorld（地面 + 方块）, Aabb
//! solver/     SolverConfig, ContactSolver（prepare / warmStart / solveNormal / solveFriction）
//! joint/      BallSocketJoint（球窝 + swing 锥 + twist 区间 + 相对角阻尼）
//! ragdoll/    RagdollDefinition, RagdollJson（严格校验）, Ragdoll（组装 / 吸附 / 释放 / 快照）
//! state/      BodyTransform, RagdollSnapshot（+ interp）
//! net/        RagdollSnapshotCodec（二进制编解码，解码侧边界校验）
//! render/     PoseInterpolator（两帧插值）
//! debug/      PhysicsMonitor
//! demo/       RagdollDemo
//! json.rs     手写最小 JSON 解析器（因为不许用 serde）
//! ```

pub mod collision;
pub mod core;
pub mod debug;
pub mod demo;
pub mod joint;
pub mod json;
pub mod math;
pub mod net;
pub mod ragdoll;
pub mod render;
pub mod solver;
pub mod state;
