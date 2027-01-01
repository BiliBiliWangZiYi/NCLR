//! 核心：可积分刚体、子步进世界、单 tick 统计量。

mod error;
mod physics_world;
mod rigid_body;
mod step_stats;

pub use error::PhysicsError;
pub use physics_world::PhysicsWorld;
pub use rigid_body::RigidBody;
pub use step_stats::StepStats;
