//! 碰撞：统一球采样形状、静态世界接口、接触生成与流体力。

mod aabb;
mod block_collider;
mod box_shape;
mod capsule_shape;
mod collision_shape;
mod collision_world;
mod contact_generator;
mod contact_point;
mod fluid_material;
mod fluid_solver;
mod fluid_volume;
mod sphere_sample;
mod static_world;
mod surface_material;

pub use aabb::Aabb;
pub use block_collider::BlockCollider;
pub use box_shape::BoxShape;
pub use capsule_shape::CapsuleShape;
pub use collision_shape::CollisionShape;
pub use collision_world::CollisionWorld;
pub use contact_generator::ContactGenerator;
pub use contact_point::ContactPoint;
pub use fluid_material::FluidMaterial;
pub use fluid_solver::FluidSolver;
pub use fluid_volume::FluidVolume;
pub use sphere_sample::SphereSample;
pub use static_world::StaticWorld;
pub use surface_material::SurfaceMaterial;
