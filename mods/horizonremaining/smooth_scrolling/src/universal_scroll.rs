// SPDX-License-Identifier: GPL-3.0-only
//! Reusable frame-rate-independent smooth scrolling engine and fixed-capacity
//! container pool for Universal Smooth Scrolling across Horizon UIs.

use crate::frame_retention;
use std::time::{Duration, Instant};

/// Category toggle domain for universal scrolling containers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollDomain {
    /// Horizon Graphics, Advanced Graphics, HDR, search results, presets.
    Graphics,
    /// Controller Settings, Bindings, Radial Menu, Radial Action Picker.
    Controller,
    /// Shader Packs and individual shader pack settings/sub-screens.
    Shaders,
    /// Horizon Extras, Horizon Settings hub, PvP & HUD, Music, AI Agent,
    /// Replay Studio, Resource Pack Options / Polytone, Online Pack Browser.
    Extras,
    /// Installed Mods (list & description panel), Mod Browser, Mod Project,
    /// Smooth Scrolling's own settings screen, and third-party mod screens.
    Mods,
    /// Vanilla screens (Game Rules, Superflat, Buffet, Missing Mods, Realms,
    /// Debug Options, Social, World Options/LAN, Statistics, Advancements,
    /// Server Links, Dialogs, Code of Conduct, Loom, Stonecutter, Options).
    Vanilla,
}

/// Configuration for the Universal Smooth Scrolling subsystem.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UniversalSettings {
    pub enabled: bool,
    pub graphics: bool,
    pub controller: bool,
    pub shaders: bool,
    pub extras: bool,
    pub mods: bool,
    /// Smooth right-stick and controller focus-driven scrolling.
    pub controller_input: bool,
    /// 0.0 inherits `Entry List / Smoothness`; 1.0..=100.0 overrides it.
    pub smoothness_percent: f32,
    /// Percentage multiplier for wheel scroll distance (0.0 or 100.0 = 1.0x).
    pub speed_percent: f32,
}

impl Default for UniversalSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            graphics: true,
            controller: true,
            shaders: true,
            extras: true,
            mods: true,
            controller_input: true,
            smoothness_percent: 0.0,
            speed_percent: 100.0,
        }
    }
}

impl UniversalSettings {
    /// Convert physical wheel notches to the shared entry-list distance, in the
    /// host handler's input units. Zero entry-list speed retains the host step.
    pub fn wheel_amount(&self, amount: f32, pixels_per_notch: f64, host_step: f64) -> f32 {
        let step = if pixels_per_notch > 0.0 { pixels_per_notch } else { host_step };
        (f64::from(amount) * step / host_step * self.speed_multiplier()) as f32
    }

    pub fn domain_enabled(&self, domain: ScrollDomain) -> bool {
        if !self.enabled {
            return false;
        }
        match domain {
            ScrollDomain::Graphics => self.graphics,
            ScrollDomain::Controller => self.controller,
            ScrollDomain::Shaders => self.shaders,
            ScrollDomain::Extras => self.extras,
            ScrollDomain::Mods => self.mods,
            ScrollDomain::Vanilla => true,
        }
    }

    pub fn allows(&self, domain: ScrollDomain, is_controller: bool) -> bool {
        self.domain_enabled(domain) && (!is_controller || self.controller_input)
    }

    /// Resolve effective damping percentage (0.0 disables animation).
    pub fn effective_smoothness(&self, entry_list_smoothness: f32) -> f32 {
        if !self.enabled {
            return 0.0;
        }
        if self.smoothness_percent > 0.0 {
            self.smoothness_percent.clamp(0.0, 100.0)
        } else {
            entry_list_smoothness.clamp(0.0, 100.0)
        }
    }

    /// Wheel distance multiplier relative to the host widget's native step.
    pub fn speed_multiplier(&self) -> f64 {
        if self.speed_percent <= 0.0 || !self.speed_percent.is_finite() {
            1.0
        } else {
            f64::from(self.speed_percent.clamp(1.0, 300.0)) / 100.0
        }
    }
}

/// Unique identity for one independent scrollable container or axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContainerKey {
    pub kind: u16,
    pub owner: usize,
    pub sub: u32,
}

impl ContainerKey {
    pub const fn new(kind: u16, owner: usize, sub: u32) -> Self {
        Self { kind, owner, sub }
    }
}

/// Captured pre-dispatch state for one wheel or controller scroll event.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InputCapture {
    pub key: ContainerKey,
    pub previous: f64,
    pub working: f64,
    pub min: f64,
    pub max: f64,
    pub round_pixels: bool,
}

/// Per-container animation state with external-mutation and drag detection.
#[derive(Clone, Copy, Debug)]
pub struct UniversalMotion {
    position: f64,
    target: f64,
    emitted: f64,
    last_frame: Option<Instant>,
    initialized: bool,
}

impl Default for UniversalMotion {
    fn default() -> Self {
        Self {
            position: 0.0,
            target: 0.0,
            emitted: 0.0,
            last_frame: None,
            initialized: false,
        }
    }
}

impl UniversalMotion {
    pub fn target(&self) -> f64 {
        self.target
    }

    pub fn position(&self) -> f64 {
        self.position
    }

    pub fn is_animating(&self, round_pixels: bool) -> bool {
        let eps = if round_pixels { 0.05 } else { 1e-4 };
        self.initialized && (self.position - self.target).abs() >= eps
    }

    /// Immediately lock both position and target to `offset` (e.g. drag, reset, touchpad).
    pub fn sync(&mut self, offset: f64) {
        self.position = offset;
        self.target = offset;
        self.emitted = offset;
        self.last_frame = None;
        self.initialized = true;
    }

    fn observe(&mut self, current: f64, round_pixels: bool) {
        let tol = if round_pixels { 1e-2 } else { 1e-4 };
        if !self.initialized || (current - self.emitted).abs() > tol {
            self.sync(current);
        }
    }

    fn quantize(value: f64, min: f64, max: f64, round_pixels: bool) -> f64 {
        let clamped = value.clamp(min, max);
        if round_pixels {
            (clamped + 0.5).floor().clamp(min, max)
        } else {
            clamped
        }
    }

    /// Advance animation by the elapsed frame time and return the offset to apply
    /// for both rendering and hit-testing.
    pub fn frame(
        &mut self,
        current: f64,
        min: f64,
        max: f64,
        held: bool,
        round_pixels: bool,
        smoothness_percent: f32,
        now: Instant,
    ) -> f64 {
        if !current.is_finite() || !min.is_finite() || !max.is_finite() || max < min {
            self.sync(current);
            return current;
        }
        if held || smoothness_percent <= 0.0 {
            self.sync(current.clamp(min, max));
            return self.emitted;
        }
        self.observe(current, round_pixels);
        let elapsed = self
            .last_frame
            .replace(now)
            .map(|prev| now.saturating_duration_since(prev));
        if elapsed.is_some_and(|d| d > Duration::from_millis(500)) {
            let clamped = current.clamp(min, max);
            self.sync(clamped);
            self.last_frame = Some(now);
            return clamped;
        }

        // Handle dynamically shrinking or expanding bounds without overshoot.
        self.target = self.target.clamp(min, max);
        self.position = self.position.clamp(min, max);

        let snap_eps = if round_pixels { 0.05 } else { 1e-4 };
        if (self.position - self.target).abs() < snap_eps {
            self.position = self.target;
            self.emitted = Self::quantize(self.target, min, max, round_pixels);
            return self.emitted;
        }

        let dt = elapsed.unwrap_or_default().as_secs_f32() * 20.0;
        if dt > 0.0 {
            let retain = frame_retention(smoothness_percent, dt);
            self.position = (self.position - self.target) * retain + self.target;
            if (self.position - self.target).abs() < snap_eps {
                self.position = self.target;
            }
        }
        self.emitted = Self::quantize(self.position, min, max, round_pixels);
        self.emitted
    }

    /// Prepare for a host wheel/controller scroll event: returns the target-space
    /// working offset to hand to the host so rapid scrolling accumulates accurately.
    pub fn working_offset(&mut self, current: f64, min: f64, max: f64, round_pixels: bool) -> f64 {
        self.observe(current, round_pixels);
        self.target.clamp(min, max)
    }

    /// Finalize a host scroll dispatch given the offset the host actually accepted.
    /// Returns the visual offset to write back into the host container immediately.
    pub fn accept_target(
        &mut self,
        previous: f64,
        working: f64,
        accepted: f64,
        min: f64,
        max: f64,
        round_pixels: bool,
        is_touchpad: bool,
        smoothness_percent: f32,
        speed_multiplier: f64,
    ) -> (f64, bool) {
        let delta = accepted - working;
        let eps = if round_pixels { 1e-4 } else { 1e-6 };
        if !accepted.is_finite() || delta.abs() <= eps {
            // Host did not scroll (e.g., child widget consumed wheel, or at boundary).
            let keep = previous.clamp(min, max);
            self.emitted = keep;
            return (keep, false);
        }

        let scaled = if is_touchpad || (speed_multiplier - 1.0).abs() < 1e-4 {
            accepted.clamp(min, max)
        } else {
            (working + delta * speed_multiplier).clamp(min, max)
        };

        if is_touchpad || smoothness_percent <= 0.0 {
            self.sync(scaled);
            return (scaled, true);
        }

        let keep = previous.clamp(min, max);
        self.target = scaled;
        self.position = keep;
        self.emitted = keep;
        (keep, true)
    }

    /// Smooth a host-initiated jump (e.g. keyboard or controller focus auto-scroll)
    /// from `before` to `after`.
    pub fn accept_jump(
        &mut self,
        before: f64,
        after: f64,
        min: f64,
        max: f64,
        round_pixels: bool,
        smoothness_percent: f32,
    ) -> f64 {
        let eps = if round_pixels { 1e-3 } else { 1e-5 };
        if !after.is_finite() || (after - before).abs() <= eps {
            return after;
        }
        let target = after.clamp(min, max);
        if smoothness_percent <= 0.0 {
            self.sync(target);
            return target;
        }
        let start = before.clamp(min, max);
        self.position = start;
        self.target = target;
        self.emitted = start;
        self.initialized = true;
        start
    }
}

/// Fixed-capacity zero-allocation pool of active universal scroll animations.
pub struct UniversalScrollPool<const N: usize = 24> {
    slots: [Option<(ContainerKey, UniversalMotion)>; N],
    cursor: usize,
}

impl<const N: usize> Default for UniversalScrollPool<N> {
    fn default() -> Self {
        Self {
            slots: [None; N],
            cursor: 0,
        }
    }
}

impl<const N: usize> UniversalScrollPool<N> {
    pub fn new() -> Self {
        Self::default()
    }

    fn slot_mut(&mut self, key: ContainerKey) -> &mut UniversalMotion {
        if let Some(index) = self
            .slots
            .iter()
            .position(|slot| slot.is_some_and(|(k, _)| k == key))
        {
            return &mut self.slots[index].as_mut().unwrap().1;
        }
        if let Some(empty) = self.slots.iter().position(Option::is_none) {
            self.slots[empty] = Some((key, UniversalMotion::default()));
            return &mut self.slots[empty].as_mut().unwrap().1;
        }
        let evict = self.cursor % N;
        self.cursor = self.cursor.wrapping_add(1);
        self.slots[evict] = Some((key, UniversalMotion::default()));
        &mut self.slots[evict].as_mut().unwrap().1
    }

    pub fn active_count(&self) -> usize {
        self.slots.iter().filter(|slot| slot.is_some()).count()
    }

    pub fn clear_all(&mut self) {
        self.slots.fill(None);
    }

    pub fn clear_kind(&mut self, kind: u16) {
        for slot in &mut self.slots {
            if slot.is_some_and(|(k, _)| k.kind == kind) {
                *slot = None;
            }
        }
    }

    pub fn clear_key(&mut self, key: ContainerKey) {
        for slot in &mut self.slots {
            if slot.is_some_and(|(k, _)| k == key) {
                *slot = None;
            }
        }
    }

    pub fn clear_kind_except_sub(&mut self, kind: u16, sub: u32) {
        for slot in &mut self.slots {
            if slot.is_some_and(|(k, _)| k.kind == kind && k.sub != sub) {
                *slot = None;
            }
        }
    }

    pub fn frame(
        &mut self,
        key: ContainerKey,
        current: f64,
        min: f64,
        max: f64,
        held: bool,
        round_pixels: bool,
        domain: ScrollDomain,
        now: Instant,
        universal: UniversalSettings,
        entry_list_smoothness: f32,
    ) -> f64 {
        let smoothness = if universal.domain_enabled(domain) {
            universal.effective_smoothness(entry_list_smoothness)
        } else {
            0.0
        };
        if smoothness <= 0.0 || held {
            self.clear_key(key);
            return current;
        }
        // Only animate slots that already exist or track cleanly with zero overhead.
        let Some(index) = self
            .slots
            .iter()
            .position(|slot| slot.is_some_and(|(k, _)| k == key))
        else {
            return current;
        };
        let motion = &mut self.slots[index].as_mut().unwrap().1;
        let next = motion.frame(current, min, max, held, round_pixels, smoothness, now);
        if !motion.is_animating(round_pixels) {
            // Keep slot initialized while idle? Reclaim once settled so inactive
            // screens never accumulate stale entries.
            self.slots[index] = None;
        }
        next
    }

    pub fn begin_input(
        &mut self,
        key: ContainerKey,
        current: f64,
        min: f64,
        max: f64,
        held: bool,
        round_pixels: bool,
        domain: ScrollDomain,
        is_controller: bool,
        universal: UniversalSettings,
        entry_list_smoothness: f32,
    ) -> Option<InputCapture> {
        if held || !universal.allows(domain, is_controller) {
            self.clear_key(key);
            return None;
        }
        let smoothness = universal.effective_smoothness(entry_list_smoothness);
        if smoothness <= 0.0 {
            self.clear_key(key);
            return None;
        }
        let motion = self.slot_mut(key);
        let working = motion.working_offset(current, min, max, round_pixels);
        Some(InputCapture {
            key,
            previous: current,
            working,
            min,
            max,
            round_pixels,
        })
    }

    pub fn end_input(
        &mut self,
        capture: InputCapture,
        accepted: f64,
        is_touchpad: bool,
        is_controller: bool,
        universal: UniversalSettings,
        entry_list_smoothness: f32,
    ) -> (f64, bool) {
        let smoothness = universal.effective_smoothness(entry_list_smoothness);
        let speed_mult = if is_controller {
            1.0
        } else {
            universal.speed_multiplier()
        };
        let motion = self.slot_mut(capture.key);
        let (offset, scrolled) = motion.accept_target(
            capture.previous,
            capture.working,
            accepted,
            capture.min,
            capture.max,
            capture.round_pixels,
            is_touchpad,
            smoothness,
            speed_mult,
        );
        if !motion.is_animating(capture.round_pixels) {
            self.clear_key(capture.key);
        }
        (offset, scrolled)
    }

    pub fn accept_jump(
        &mut self,
        key: ContainerKey,
        before: f64,
        after: f64,
        min: f64,
        max: f64,
        held: bool,
        round_pixels: bool,
        domain: ScrollDomain,
        is_controller: bool,
        universal: UniversalSettings,
        entry_list_smoothness: f32,
    ) -> f64 {
        if held || !universal.allows(domain, is_controller) {
            self.clear_key(key);
            return after;
        }
        let smoothness = universal.effective_smoothness(entry_list_smoothness);
        if smoothness <= 0.0 {
            self.clear_key(key);
            return after;
        }
        let motion = self.slot_mut(key);
        let result = motion.accept_jump(before, after, min, max, round_pixels, smoothness);
        if !motion.is_animating(round_pixels) {
            self.clear_key(key);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> UniversalSettings {
        UniversalSettings::default()
    }

    #[test]
    fn rapid_scroll_and_direction_reversal_accumulate_cleanly() {
        let mut pool: UniversalScrollPool = UniversalScrollPool::new();
        let key = ContainerKey::new(1, 0x100, 0);
        let now = Instant::now();
        let s = settings();

        // Two rapid wheel ticks down before next frame.
        let c1 = pool
            .begin_input(key, 0.0, 0.0, 400.0, false, true, ScrollDomain::Graphics, false, s, 50.0)
            .unwrap();
        assert_eq!(c1.working, 0.0);
        let (off1, scrolled1) = pool.end_input(c1, 24.0, false, false, s, 50.0);
        assert!(scrolled1);
        assert_eq!(off1, 0.0);

        let c2 = pool
            .begin_input(key, 0.0, 0.0, 400.0, false, true, ScrollDomain::Graphics, false, s, 50.0)
            .unwrap();
        assert_eq!(c2.working, 24.0);
        let (off2, _) = pool.end_input(c2, 48.0, false, false, s, 50.0);
        assert_eq!(off2, 0.0);

        // Advance 1 tick (50ms) at 50% smoothness -> halfway to 48 = 24.
        let f1 = pool.frame(key, 0.0, 0.0, 400.0, false, true, ScrollDomain::Graphics, now, s, 50.0);
        assert_eq!(f1, 0.0);
        let f2 = pool.frame(
            key,
            f1,
            0.0,
            400.0,
            false,
            true,
            ScrollDomain::Graphics,
            now + Duration::from_millis(50),
            s,
            50.0,
        );
        assert_eq!(f2, 24.0);

        // Reverse direction immediately while in flight: target moves 48 -> 12.
        let c3 = pool
            .begin_input(key, f2, 0.0, 400.0, false, true, ScrollDomain::Graphics, false, s, 50.0)
            .unwrap();
        assert_eq!(c3.working, 48.0);
        let (off3, _) = pool.end_input(c3, 12.0, false, false, s, 50.0);
        assert_eq!(off3, 24.0);

        // Next tick eases back from 24 toward 12 -> 18.
        let f3 = pool.frame(
            key,
            off3,
            0.0,
            400.0,
            false,
            true,
            ScrollDomain::Graphics,
            now + Duration::from_millis(100),
            s,
            50.0,
        );
        assert_eq!(f3, 18.0);
    }

    #[test]
    fn scrollbar_drag_and_touchpad_cancel_easing_immediately() {
        let mut pool: UniversalScrollPool = UniversalScrollPool::new();
        let key = ContainerKey::new(2, 0x200, 0);
        let now = Instant::now();
        let s = settings();

        let c = pool
            .begin_input(key, 0.0, 0.0, 300.0, false, true, ScrollDomain::Mods, false, s, 50.0)
            .unwrap();
        pool.end_input(c, 90.0, false, false, s, 50.0);
        assert_eq!(pool.active_count(), 1);

        // Holding scrollbar clears active animation immediately.
        let dragged = pool.frame(key, 120.0, 0.0, 300.0, true, true, ScrollDomain::Mods, now, s, 50.0);
        assert_eq!(dragged, 120.0);
        assert_eq!(pool.active_count(), 0);

        // Touchpad input snaps directly to accepted offset without double-smoothing.
        let tc = pool
            .begin_input(key, 120.0, 0.0, 300.0, false, true, ScrollDomain::Mods, false, s, 50.0)
            .unwrap();
        let (tp_off, scrolled) = pool.end_input(tc, 134.5, true, false, s, 50.0);
        assert!(scrolled);
        assert_eq!(tp_off, 134.5);
        assert_eq!(pool.active_count(), 0);
    }

    #[test]
    fn dynamic_list_shrinking_never_overshoots_bounds() {
        let mut pool: UniversalScrollPool = UniversalScrollPool::new();
        let key = ContainerKey::new(3, 0x300, 0);
        let now = Instant::now();
        let s = settings();

        let c = pool
            .begin_input(key, 0.0, 0.0, 500.0, false, true, ScrollDomain::Shaders, false, s, 50.0)
            .unwrap();
        pool.end_input(c, 250.0, false, false, s, 50.0);
        let _ = pool.frame(key, 0.0, 0.0, 500.0, false, true, ScrollDomain::Shaders, now, s, 50.0);

        // Search filter shrinks max scroll from 500 down to 40.
        let next = pool.frame(
            key,
            0.0,
            0.0,
            40.0,
            false,
            true,
            ScrollDomain::Shaders,
            now + Duration::from_millis(50),
            s,
            50.0,
        );
        assert!(next <= 40.0 && next >= 0.0);
        let settled = pool.frame(
            key,
            next,
            0.0,
            40.0,
            false,
            true,
            ScrollDomain::Shaders,
            now + Duration::from_millis(450),
            s,
            50.0,
        );
        assert_eq!(settled, 40.0);
    }

    #[test]
    fn dual_and_nested_containers_and_2d_axes_stay_independent() {
        let mut pool: UniversalScrollPool = UniversalScrollPool::new();
        let left = ContainerKey::new(10, 0x500, 0);
        let right = ContainerKey::new(10, 0x500, 1);
        let adv_x = ContainerKey::new(11, 0x600, 0);
        let adv_y = ContainerKey::new(11, 0x600, 1);
        let now = Instant::now();
        let s = settings();

        let cl = pool
            .begin_input(left, 0.0, 0.0, 300.0, false, true, ScrollDomain::Mods, false, s, 50.0)
            .unwrap();
        pool.end_input(cl, 60.0, false, false, s, 50.0);

        let cr = pool
            .begin_input(right, 0.0, 0.0, 300.0, false, true, ScrollDomain::Mods, false, s, 50.0)
            .unwrap();
        pool.end_input(cr, 20.0, false, false, s, 50.0);

        // Negative bounds work for 2D Advancements pan.
        let cx = pool
            .begin_input(adv_x, 0.0, -200.0, 200.0, false, false, ScrollDomain::Vanilla, false, s, 50.0)
            .unwrap();
        pool.end_input(cx, -80.0, false, false, s, 50.0);

        let cy = pool
            .begin_input(adv_y, 0.0, -200.0, 200.0, false, false, ScrollDomain::Vanilla, false, s, 50.0)
            .unwrap();
        pool.end_input(cy, 40.0, false, false, s, 50.0);

        for (k, min, max, rp, dom) in [
            (left, 0.0, 300.0, true, ScrollDomain::Mods),
            (right, 0.0, 300.0, true, ScrollDomain::Mods),
            (adv_x, -200.0, 200.0, false, ScrollDomain::Vanilla),
            (adv_y, -200.0, 200.0, false, ScrollDomain::Vanilla),
        ] {
            pool.frame(k, 0.0, min, max, false, rp, dom, now, s, 50.0);
        }

        let t1 = now + Duration::from_millis(50);
        assert_eq!(pool.frame(left, 0.0, 0.0, 300.0, false, true, ScrollDomain::Mods, t1, s, 50.0), 30.0);
        assert_eq!(pool.frame(right, 0.0, 0.0, 300.0, false, true, ScrollDomain::Mods, t1, s, 50.0), 10.0);
        assert!((pool.frame(adv_x, 0.0, -200.0, 200.0, false, false, ScrollDomain::Vanilla, t1, s, 50.0) + 40.0).abs() < 1e-3);
        assert!((pool.frame(adv_y, 0.0, -200.0, 200.0, false, false, ScrollDomain::Vanilla, t1, s, 50.0) - 20.0).abs() < 1e-3);
    }

    #[test]
    fn domain_and_controller_toggles_gate_animation_correctly() {
        let mut pool: UniversalScrollPool = UniversalScrollPool::new();
        let key = ContainerKey::new(4, 0x400, 0);
        let mut s = settings();
        s.graphics = false;
        assert!(pool
            .begin_input(key, 0.0, 0.0, 200.0, false, true, ScrollDomain::Graphics, false, s, 50.0)
            .is_none());

        s.graphics = true;
        s.controller_input = false;
        assert!(pool
            .begin_input(key, 0.0, 0.0, 200.0, false, true, ScrollDomain::Controller, true, s, 50.0)
            .is_none());
        assert!(pool
            .begin_input(key, 0.0, 0.0, 200.0, false, true, ScrollDomain::Controller, false, s, 50.0)
            .is_some());
    }

    #[test]
    fn frame_rate_independence_matches_across_15_60_144_240_fps() {
        let s = settings();
        let mut results = Vec::new();
        for fps in [15u64, 60, 144, 240] {
            let mut pool: UniversalScrollPool = UniversalScrollPool::new();
            let key = ContainerKey::new(7, 0x700, 0);
            let start = Instant::now();
            let c = pool
                .begin_input(key, 0.0, 0.0, 1000.0, false, false, ScrollDomain::Extras, false, s, 50.0)
                .unwrap();
            pool.end_input(c, 200.0, false, false, s, 50.0);
            let mut cur = pool.frame(key, 0.0, 0.0, 1000.0, false, false, ScrollDomain::Extras, start, s, 50.0);
            let total_ns = 100_000_000u64; // 100ms = 2 ticks -> expected 200 * (1 - 0.5^2) = 150.0
            let step_ns = total_ns / fps.max(1);
            let mut elapsed = 0u64;
            while elapsed < total_ns {
                elapsed = (elapsed + step_ns).min(total_ns);
                cur = pool.frame(
                    key,
                    cur,
                    0.0,
                    1000.0,
                    false,
                    false,
                    ScrollDomain::Extras,
                    start + Duration::from_nanos(elapsed),
                    s,
                    50.0,
                );
            }
            results.push(cur);
        }
        for val in &results {
            assert!((*val - 150.0).abs() < 0.5, "got {val}, all={results:?}");
        }
    }

    #[test]
    fn keyboard_jump_and_normalized_scroller_work() {
        let mut pool: UniversalScrollPool = UniversalScrollPool::new();
        let kb = ContainerKey::new(8, 0x800, 0);
        let loom = ContainerKey::new(9, 0x900, 0);
        let now = Instant::now();
        let s = settings();

        // Keyboard focus auto-scroll jump eases smoothly from 0 -> 100.
        let held_at = pool.accept_jump(kb, 0.0, 100.0, 0.0, 400.0, false, true, ScrollDomain::Controller, false, s, 50.0);
        assert_eq!(held_at, 0.0);
        pool.frame(kb, 0.0, 0.0, 400.0, false, true, ScrollDomain::Controller, now, s, 50.0);
        assert_eq!(
            pool.frame(kb, 0.0, 0.0, 400.0, false, true, ScrollDomain::Controller, now + Duration::from_millis(50), s, 50.0),
            50.0
        );

        // Normalized 0..=1 scroller (Loom/Stonecutter) does NOT round to integers!
        let c = pool
            .begin_input(loom, 0.0, 0.0, 1.0, false, false, ScrollDomain::Vanilla, false, s, 50.0)
            .unwrap();
        let (off, scrolled) = pool.end_input(c, 0.25, false, false, s, 50.0);
        assert!(scrolled);
        assert_eq!(off, 0.0);
        pool.frame(loom, 0.0, 0.0, 1.0, false, false, ScrollDomain::Vanilla, now, s, 50.0);
        let mid = pool.frame(loom, 0.0, 0.0, 1.0, false, false, ScrollDomain::Vanilla, now + Duration::from_millis(50), s, 50.0);
        assert!((mid - 0.125).abs() < 1e-3, "got {mid}");
    }

    #[test]
    fn speed_multiplier_and_unhandled_child_widget_behave_correctly() {
        let mut pool: UniversalScrollPool = UniversalScrollPool::new();
        let key = ContainerKey::new(12, 0x1200, 0);
        let mut s = settings();
        s.speed_percent = 150.0;

        // If host didn't move scroll (child widget consumed it), we do nothing.
        let c0 = pool
            .begin_input(key, 20.0, 0.0, 300.0, false, true, ScrollDomain::Extras, false, s, 50.0)
            .unwrap();
        let (off0, scrolled0) = pool.end_input(c0, 20.0, false, false, s, 50.0);
        assert!(!scrolled0);
        assert_eq!(off0, 20.0);
        assert_eq!(pool.active_count(), 0);

        // If host moved +20, 150% speed targets +30 (from 20 -> 50).
        let c1 = pool
            .begin_input(key, 20.0, 0.0, 300.0, false, true, ScrollDomain::Extras, false, s, 50.0)
            .unwrap();
        let (off1, scrolled1) = pool.end_input(c1, 40.0, false, false, s, 50.0);
        assert!(scrolled1);
        assert_eq!(off1, 20.0);
        let now = Instant::now();
        pool.frame(key, 20.0, 0.0, 300.0, false, true, ScrollDomain::Extras, now, s, 50.0);
        let mid = pool.frame(key, 20.0, 0.0, 300.0, false, true, ScrollDomain::Extras, now + Duration::from_millis(50), s, 50.0);
        assert_eq!(mid, 35.0);
    }
}
