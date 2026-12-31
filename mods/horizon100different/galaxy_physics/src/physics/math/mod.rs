//! 数学基础类型：不可变向量、单位四元数、3x3 矩阵。

mod mat3;
mod quat;
mod vec3;

pub use mat3::Mat3;
pub use quat::Quat;
pub use vec3::Vec3;
