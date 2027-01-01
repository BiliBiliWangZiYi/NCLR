//! 演示：11 段人形从空中释放，撞上台阶后坍塌。

use std::io::Write;

use crate::physics::collision::{StaticWorld, SurfaceMaterial};
use crate::physics::core::{PhysicsError, PhysicsWorld};
use crate::physics::debug::PhysicsMonitor;
use crate::physics::math::{Quat, Vec3};
use crate::physics::ragdoll::{Ragdoll, RagdollDefinition, RagdollJson};
use crate::physics::solver::SolverConfig;

/// 人形拓扑资源（编译期内嵌，运行目录无关）。
pub const HUMANOID_JSON: &str = crate::physics::ragdoll::data::HUMANOID_JSON;

/// 跑一遍布娃娃演示：每 10 tick 打印 pos/vel/angVel/quat 与接触数，最后打印锚点误差。
///
/// 对应 Java `dev.galaxyproline.physics.demo.RagdollDemo.main`。
pub fn run_demo<W: Write>(out: W) -> Result<(), PhysicsError> {
    let definition = parse_humanoid()?;
    run_demo_with_definition(out, &definition)
}

/// 用给定拓扑跑演示（便于测试或换用别的布娃娃）。
pub fn run_demo_with_definition<W: Write>(
    out: W,
    definition: &RagdollDefinition,
) -> Result<(), PhysicsError> {
    let mut static_world = StaticWorld::new().with_floor(0.0);
    // 一道台阶（方块占 y∈[0,1]），逼出"重心跑出支撑面"的翻倒条件
    for x in 2..=4 {
        for z in -2..=2 {
            static_world.add_block(x, 0, z, SurfaceMaterial::DEFAULT);
        }
    }

    let config = SolverConfig::defaults();
    let mut world = PhysicsWorld::new(
        Vec3::new(0.0, -9.81, 0.0),
        Box::new(static_world),
        config,
    );

    let mut ragdoll = Ragdoll::create(
        "humanoid",
        definition,
        Vec3::new(0.0, 3.2, 0.0),
        Quat::from_axis_angle(Vec3::UNIT_Z, 0.35),
        Vec3::UNIT_Y,
        0.8,
    )?;
    ragdoll.add_to(&mut world)?;
    ragdoll.release(
        &mut world,
        Vec3::new(2.5, 0.0, 0.4),
        Vec3::new(0.8, 0.3, 0.5),
    );

    let mut monitor = PhysicsMonitor::new(out, 10)?;
    let dt = 1.0 / 20.0;
    for tick in 0..200 {
        world.step(dt)?;
        monitor.sample(tick, &world)?;
    }
    monitor.report("final", &ragdoll, &world)?;
    Ok(())
}

/// 解析内嵌的人形拓扑。
pub fn parse_humanoid() -> Result<RagdollDefinition, PhysicsError> {
    RagdollJson::read(HUMANOID_JSON).map_err(|error| PhysicsError::invalid_argument(error.to_string()))
}
