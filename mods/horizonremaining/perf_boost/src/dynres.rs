//! Dynamic resolution: every half second, the frame rate and how busy the GPU was against the
//! CPU decide the world's resolution. It goes down in steps while the GPU holds the frame rate
//! under the target, and back up to the player's own once there is headroom or the CPU is what
//! limits it (then fewer pixels would gain nothing).

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DynRes {
    frames: u32,
    millis: f32,
    /// The resolution in use, in percent; `None` before the first window closed.
    scale: Option<u32>,
    /// Windows in a row with room to go back up.
    room: u32,
}

const WINDOW_MS: f32 = 500.0;
/// GPU time at least this percent of the CPU's: the GPU sets the pace.
const GPU_BOUND: f64 = 90.0;
/// GPU time under this percent of the CPU's: the CPU sets the pace.
const CPU_BOUND: f64 = 50.0;
const MIN_STEP: u32 = 5;
const MAX_STEP: u32 = 15;

/// What the resolution depends on, in percent where it is one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limits {
    pub target_fps: u32,
    /// The lowest, in percent of `base`.
    pub min_scale: u32,
    /// The player's own.
    pub base: u32,
}

impl DynRes {
    /// A frame of `frame_ms` with the GPU busy `gpu_percent` of the CPU's time: moves the
    /// resolution when it closes a window.
    pub fn frame(&mut self, frame_ms: f32, gpu_percent: f64, limits: Limits) {
        self.frames += 1;
        self.millis += frame_ms;
        if self.millis < WINDOW_MS {
            return;
        }
        let Limits {
            target_fps,
            min_scale,
            base,
        } = limits;
        let fps = self.frames as f32 * 1000.0 / self.millis;
        self.frames = 0;
        self.millis = 0.0;
        let scale = self.scale(base);
        let floor = (base * min_scale / 100).clamp(25, base);
        let target = target_fps as f32;
        let gpu_bound = fps < target * 0.95 && gpu_percent >= GPU_BOUND;
        let room = scale < base && (fps >= target * 1.1 || gpu_percent < CPU_BOUND);
        self.room = if room && !gpu_bound { self.room + 1 } else { 0 };
        self.scale = Some(if gpu_bound {
            // Pixels go with the square of the scale.
            let want = (scale as f32 * (fps / target).sqrt()) as u32;
            want.clamp(
                scale.saturating_sub(MAX_STEP),
                scale.saturating_sub(MIN_STEP),
            )
            .max(floor)
        } else if self.room == 2 {
            self.room = 0;
            (scale + MIN_STEP).min(base)
        } else {
            scale
        });
    }

    /// Out of a world or in a menu: the window starts again.
    pub fn pause(&mut self) {
        self.frames = 0;
        self.millis = 0.0;
        self.room = 0;
    }

    /// The resolution in use, never above the player's `base`.
    pub fn scale(&self, base: u32) -> u32 {
        self.scale.map_or(base, |s| s.min(base))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One window at `fps`; the resolution after it.
    fn window(d: &mut DynRes, fps: f32, gpu: f64, base: u32) -> u32 {
        let limits = Limits {
            target_fps: 120,
            min_scale: 60,
            base,
        };
        d.frame(1000.0 / fps, gpu, limits);
        while d.frames != 0 {
            d.frame(1000.0 / fps, gpu, limits);
        }
        d.scale(base)
    }

    #[test]
    fn resolution_drops_only_when_the_gpu_holds_it_back() {
        let mut d = DynRes::default();
        // CPU-bound and slow: fewer pixels would gain nothing.
        assert_eq!(window(&mut d, 40.0, 30.0, 100), 100);
        // GPU-bound at 90 of 120: down by a step.
        let s = window(&mut d, 90.0, 150.0, 100);
        assert!((85..=95).contains(&s), "{s}");
        // Never under the floor (60% of 100).
        for _ in 0..20 {
            window(&mut d, 20.0, 300.0, 100);
        }
        assert_eq!(d.scale(100), 60);
        // Room again: back up 5 every two windows, to the player's own.
        assert_eq!(window(&mut d, 200.0, 100.0, 100), 60);
        assert_eq!(window(&mut d, 200.0, 100.0, 100), 65);
        for _ in 0..30 {
            window(&mut d, 200.0, 100.0, 100);
        }
        assert_eq!(d.scale(100), 100);
        // At the target: stays.
        assert_eq!(window(&mut d, 120.0, 100.0, 100), 100);
    }

    #[test]
    fn your_own_resolution_is_the_ceiling() {
        let mut d = DynRes::default();
        let low = window(&mut d, 50.0, 200.0, 100);
        assert!(low < 100);
        // The player lowered theirs below it.
        assert_eq!(d.scale(70), 70);
        assert_eq!(window(&mut d, 200.0, 100.0, 70), 70);
    }
}
