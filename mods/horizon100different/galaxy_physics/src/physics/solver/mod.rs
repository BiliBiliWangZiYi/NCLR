//! 求解器：参数与速度域顺序冲量。

mod contact_solver;
mod solver_config;
mod warm_start;

pub use contact_solver::ContactSolver;
pub use solver_config::SolverConfig;
pub use warm_start::WarmStart;
