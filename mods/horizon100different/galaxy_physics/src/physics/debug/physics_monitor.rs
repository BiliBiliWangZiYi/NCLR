use std::io::Write;

use crate::physics::core::{PhysicsError, PhysicsWorld};
use crate::physics::ragdoll::Ragdoll;

/// 监视器：每隔 N tick 打印每个刚体的 pos / vel / angVel / quat 与接触数。
///
/// 这是本次重写最有效的方法论——"消失/飞天/不翻转"一律先看数据，不靠猜。
///
/// 对应 Java `dev.galaxyproline.physics.debug.PhysicsMonitor`。
/// Java 版写 `PrintStream`，Rust 版写任意 `Write`（演示里用 stdout）。
pub struct PhysicsMonitor<W: Write> {
    out: W,
    interval_ticks: i32,
    last_tick: i32,
}

impl<W: Write> PhysicsMonitor<W> {
    pub fn new(mut out: W, interval_ticks: i32) -> Result<PhysicsMonitor<W>, PhysicsError> {
        if interval_ticks < 1 {
            return Err(PhysicsError::invalid_argument("interval must be positive"));
        }
        let _ = &mut out;
        Ok(PhysicsMonitor {
            out,
            interval_ticks,
            last_tick: i32::MIN / 2,
        })
    }

    pub fn sample(&mut self, tick: i32, world: &PhysicsWorld) -> std::io::Result<()> {
        if tick - self.last_tick < self.interval_ticks {
            return Ok(());
        }
        self.last_tick = tick;
        writeln!(
            self.out,
            "[tick {}] contacts={}",
            tick,
            world.last_stats().contact_count
        )?;
        for body in world.bodies() {
            writeln!(
                self.out,
                "  {} pos={} vel={} angVel={} quat={}",
                pad_right(body.id(), 10),
                body.position(),
                body.linear_velocity(),
                body.angular_velocity(),
                body.orientation()
            )?;
            if !body.position().is_finite() || !body.linear_velocity().is_finite() {
                writeln!(self.out, "  !! {} 状态包含非有限值（NaN/Inf）", body.id())?;
            }
        }
        Ok(())
    }

    pub fn report(&mut self, label: &str, ragdoll: &Ragdoll, world: &PhysicsWorld) -> std::io::Result<()> {
        writeln!(
            self.out,
            "[{}] anchorError={:.5} com={} mass={:.1}",
            label,
            ragdoll.max_anchor_error(world),
            ragdoll.center_of_mass(world),
            ragdoll.total_mass(world)
        )
    }
}

/// Java `String.format("%-10s", value)`：右侧补空格到至少 10 个字符。
fn pad_right(value: &str, width: usize) -> String {
    let length = value.chars().count();
    if length >= width {
        value.to_string()
    } else {
        let mut padded = String::with_capacity(width);
        padded.push_str(value);
        for _ in length..width {
            padded.push(' ');
        }
        padded
    }
}
