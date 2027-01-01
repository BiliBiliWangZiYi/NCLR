// SPDX-License-Identifier: MIT
//! Carried-item sway (`anim/DragTween.java`): a damped spring chasing a target angle that follows the
//! horizontal pointer velocity.

use crate::ease::punch;

const ANGLE_EPSILON: f32 = 0.01;
const VELOCITY_EPSILON: f32 = 0.01;
const MAX_SUBSTEP: f32 = 0.25;
const VELOCITY_SMOOTHING: f32 = 0.5;
const STIFFNESS_TO_OMEGA: f32 = 0.05;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DragParams {
    pub max_angle: f32,
    pub sensitivity: f32,
    pub stiffness: f32,
    pub damping: f32,
}

impl Default for DragParams {
    fn default() -> Self {
        Self {
            max_angle: 15.0,
            sensitivity: 8.0,
            stiffness: 26.0,
            damping: 0.25,
        }
    }
}

#[derive(Default, Debug)]
pub struct DragTween {
    init: bool,
    running: bool,
    last_x: f32,
    smooth_vel: f32,
    angle: f32,
    angular_vel: f32,
}

impl DragTween {
    pub fn is_running(&self) -> bool {
        self.running
    }

    pub fn angle(&self) -> f32 {
        self.angle
    }

    pub fn stop(&mut self) {
        *self = Self::default();
    }

    pub fn set_pos(&mut self, x: f32) {
        if !self.init {
            self.init = true;
            self.running = true;
            self.last_x = x;
            self.smooth_vel = 0.0;
            return;
        }
        let cur = x - self.last_x;
        self.last_x = x;
        self.smooth_vel += (cur - self.smooth_vel) * VELOCITY_SMOOTHING;
        self.running = true;
    }

    /// Advance by `delta_ticks` (clamped like upstream to `0.0001..=2`).
    pub fn update(&mut self, delta_ticks: f32, p: DragParams) {
        let dt = delta_ticks.clamp(0.0001, 2.0);
        let max = p.max_angle.abs();
        let target = (self.smooth_vel * p.sensitivity).clamp(-max, max);
        let omega = p.stiffness.max(0.05) * STIFFNESS_TO_OMEGA;
        let zeta = p.damping.clamp(0.05, 1.0);
        let damping = 2.0 * zeta * omega;
        let steps = ((dt / MAX_SUBSTEP).ceil() as i32).max(1);
        let h = dt / steps as f32;
        for _ in 0..steps {
            let accel = omega * omega * (target - self.angle) - damping * self.angular_vel;
            self.angular_vel += accel * h;
            self.angle += self.angular_vel * h;
        }
        if self.angle.abs() < ANGLE_EPSILON && self.angular_vel.abs() < VELOCITY_EPSILON {
            self.angle = 0.0;
            self.angular_vel = 0.0;
            self.running = false;
        }
    }
}

/// Scale multiplier of the click pulse (`TweenUtil.punch(strength, 1, progress)`).
pub fn click_pulse(strength: f32, progress: f32) -> f32 {
    punch(strength, 1, progress)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sways_with_motion_then_settles() {
        let mut d = DragTween::default();
        let p = DragParams::default();
        for i in 0..20 {
            d.set_pos(i as f32 * 3.0);
            d.update(1.0, p);
        }
        assert!(
            d.angle().abs() > 1.0 && d.angle().abs() <= 30.0,
            "angle {}",
            d.angle()
        );
        for _ in 0..400 {
            d.set_pos(57.0);
            d.update(1.0, p);
        }
        assert_eq!(d.angle(), 0.0);
        assert!(!d.is_running() || d.angle() == 0.0);
    }

    #[test]
    fn stop_resets() {
        let mut d = DragTween::default();
        d.set_pos(0.0);
        d.set_pos(10.0);
        d.update(1.0, DragParams::default());
        d.stop();
        assert_eq!(d.angle(), 0.0);
        assert!(!d.is_running());
    }

    #[test]
    fn spring_is_frame_rate_stable() {
        let run = |steps: u32| {
            let mut d = DragTween::default();
            let p = DragParams::default();
            d.set_pos(0.0);
            d.set_pos(6.0);
            for _ in 0..steps {
                d.update(4.0 / steps as f32, p);
            }
            d.angle()
        };
        assert!((run(4) - run(40)).abs() < 1.5, "{} vs {}", run(4), run(40));
    }

    #[test]
    fn pulse_returns_to_one() {
        assert!((click_pulse(0.2, 0.0) - 1.0).abs() < 1e-6);
        assert_eq!(click_pulse(0.2, 1.0), 1.0);
    }
}
