// SPDX-License-Identifier: MIT
//! HUD motion from GUI Tween's HotbarChangeListener, AttackTween and UseTween.

use crate::ease::{punch, shake, tween_timed};
use crate::settings::HudParams;
use std::f32::consts::{FRAC_PI_2, TAU};

#[derive(Debug, Default)]
pub struct Hotbar {
    selected: Option<usize>,
    has_item: bool,
    zooms: [Option<Zoom>; 9],
    name_started: Option<f32>,
    lack_started: Option<f32>,
    attack: Option<(usize, f32)>,
    using: Option<Use>,
}

#[derive(Clone, Copy, Debug, Default)]
struct Zoom {
    tick: f32,
    shrinking: bool,
    rewind: bool,
}

impl Zoom {
    fn advance(&mut self, dt: f32, cfg: &HudParams) -> bool {
        self.tick += if self.rewind { -dt } else { dt };
        if self.shrinking {
            if self.rewind && self.tick <= 0.0 {
                self.tick = 0.0;
                self.rewind = false;
            }
            self.tick < cfg.zoom_out_duration
        } else if self.rewind {
            self.tick > 0.0
        } else {
            if self.tick >= cfg.zoom_in_duration {
                self.tick -= cfg.zoom_in_duration;
                self.shrinking = true;
                return self.tick < cfg.zoom_out_duration;
            }
            true
        }
    }

    fn scale(self, cfg: &HudParams) -> f32 {
        if self.shrinking {
            tween_timed(
                cfg.zoom_scale,
                1.0,
                self.tick,
                cfg.zoom_out_duration,
                cfg.zoom_out_ease,
            )
        } else {
            tween_timed(
                1.0,
                cfg.zoom_scale,
                self.tick,
                cfg.zoom_in_duration,
                cfg.zoom_in_ease,
            )
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Use {
    slot: usize,
    ticks: f32,
    pulse: bool,
    queued: bool,
}

impl Hotbar {
    pub fn select(&mut self, slot: usize, has_item: bool, now: f32, rewind: bool) {
        if self.selected != Some(slot) {
            if !rewind {
                self.zooms.fill(None);
            } else if let Some(old) = self.selected
                && let Some(zoom) = &mut self.zooms[old]
                && !zoom.shrinking
            {
                zoom.rewind = true;
            }
            let zoom = self.zooms[slot].get_or_insert_with(Zoom::default);
            zoom.rewind = zoom.shrinking;
            self.name_started = self.selected.map(|_| now);
            self.lack_started = None;
        } else if self.has_item && !has_item {
            self.lack_started = Some(now);
        }
        self.selected = Some(slot);
        self.has_item = has_item;
    }

    pub fn advance_zoom(&mut self, dt: f32, cfg: &HudParams) {
        for zoom in &mut self.zooms {
            if let Some(active) = zoom
                && !active.advance(dt, cfg)
            {
                *zoom = None;
            }
        }
    }

    pub fn zoom(&self, slot: usize, cfg: &HudParams) -> f32 {
        self.zooms
            .get(slot)
            .copied()
            .flatten()
            .map_or(1.0, |z| z.scale(cfg))
    }

    pub fn name(&self, now: f32, cfg: &HudParams) -> (f32, f32) {
        let done = cfg.name_move_duration.max(cfg.name_alpha_duration);
        let elapsed = self.name_started.map_or(done, |t| now - t);
        (
            tween_timed(
                cfg.name_move_y,
                0.0,
                elapsed,
                cfg.name_move_duration,
                cfg.name_move_ease,
            ),
            tween_timed(
                0.0,
                1.0,
                elapsed,
                cfg.name_alpha_duration,
                cfg.name_alpha_ease,
            ),
        )
    }

    pub fn lack(&self, now: f32, cfg: &HudParams) -> [f32; 2] {
        self.lack_started.map_or([0.0; 2], |start| {
            let time = now - start;
            if time >= cfg.lack_duration {
                [0.0; 2]
            } else {
                [
                    shake(0, time, cfg.lack_duration, cfg.lack_shake_strength),
                    shake(1, time, cfg.lack_duration, cfg.lack_shake_strength),
                ]
            }
        })
    }

    /// Resets transient animations after a long pause (e.g. menu/inventory) without forgetting
    /// the already-selected slot, so returning to gameplay does not trigger a spurious zoom.
    pub fn reset_transient(&mut self, slot: usize, has_item: bool) {
        self.zooms.fill(None);
        self.name_started = None;
        self.lack_started = None;
        self.attack = None;
        self.using = None;
        self.selected = Some(slot);
        self.has_item = has_item;
    }

    /// Triggers the empty-hand lack shake directly (e.g. pressing drop `Q` with an empty hand).
    pub fn trigger_lack(&mut self, now: f32) {
        self.lack_started = Some(now);
    }

    pub fn attack(&mut self, slot: usize) {
        let elapsed = self.attack.map_or(0.0, |(_, elapsed)| elapsed);
        self.attack = Some((slot, elapsed));
    }

    pub fn use_item(&mut self, slot: usize, pulse: bool) {
        self.using = Some(match self.using {
            Some(active) if active.slot == slot && active.pulse == pulse => Use {
                queued: pulse,
                ..active
            },
            _ => Use {
                slot,
                ticks: 0.0,
                pulse,
                queued: false,
            },
        });
    }

    pub fn advance(&mut self, dt: f32, using_slot: Option<(usize, bool)>) {
        if let Some((slot, elapsed)) = self.attack {
            self.attack = (elapsed + dt < TAU).then_some((slot, elapsed + dt));
        }
        if let Some((slot, pulse)) = using_slot
            && (pulse
                || self
                    .using
                    .is_none_or(|active| active.slot != slot || active.pulse != pulse))
        {
            self.use_item(slot, pulse);
        }
        let Some(active) = &mut self.using else {
            return;
        };
        if active.pulse {
            active.ticks += dt;
            if active.ticks >= 4.0 && active.queued {
                active.ticks -= 4.0;
                active.queued = false;
            }
        } else if using_slot.is_some_and(|(slot, _)| slot == active.slot) {
            let peak = 1.0 - 0.01 / FRAC_PI_2;
            if active.ticks <= 3.0 {
                active.ticks += (peak - active.ticks).clamp(-dt, dt);
            } else {
                active.ticks += dt;
            }
        } else {
            active.ticks += dt;
        }
        if active.ticks >= 4.0 {
            self.using = None;
        }
    }

    pub fn item_motion(&self, slot: usize, cfg: &HudParams) -> (f32, f32) {
        let angle = self
            .attack
            .filter(|(active, _)| *active == slot)
            .map_or(0.0, |(_, elapsed)| cfg.attack_max_angle * elapsed.sin());
        let scale = self
            .using
            .filter(|active| active.slot == slot)
            .map_or(1.0, |active| {
                if active.pulse {
                    punch(cfg.use_strength, 1, active.ticks / 4.0)
                } else {
                    1.0 + cfg.use_strength * (active.ticks * FRAC_PI_2).sin()
                }
            });
        (scale, angle)
    }
}

#[derive(Debug, Default)]
pub struct ValueChange {
    value: Option<i32>,
    previous: i32,
    started: Option<f32>,
}

impl ValueChange {
    pub fn observe(&mut self, value: i32, now: f32) {
        if let Some(previous) = self.value.replace(value).filter(|prev| *prev != value) {
            self.previous = previous;
            self.started = Some(now);
        }
    }

    pub fn active(&self, now: f32, duration: f32) -> Option<(i32, i32, f32)> {
        let elapsed = now - self.started?;
        (elapsed < duration).then_some((self.previous, self.value?, elapsed))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changing_slots_restarts_zoom_and_name_without_shaking() {
        let cfg = HudParams::default();
        let mut hud = Hotbar::default();
        hud.select(0, true, 0.0, false);
        assert_eq!(hud.name(0.0, &cfg), (0.0, 1.0));
        hud.advance_zoom(8.0, &cfg);
        assert_eq!(hud.zoom(0, &cfg), 1.4);
        hud.select(1, false, 9.0, false);
        assert_eq!(hud.zoom(0, &cfg), 1.0);
        assert_eq!(hud.name(9.0, &cfg), (5.0, 0.0));
        assert_eq!(hud.lack(10.0, &cfg), [0.0; 2]);
    }

    #[test]
    fn losing_the_last_item_shakes_once() {
        let cfg = HudParams::default();
        let mut hud = Hotbar::default();
        hud.select(0, true, 0.0, false);
        hud.select(0, false, 1.0, false);
        assert_ne!(hud.lack(2.0, &cfg), [0.0; 2]);
        hud.select(0, false, 9.0, false);
        assert_eq!(hud.lack(9.0, &cfg), [0.0; 2]);
    }

    #[test]
    fn rapid_reselection_reverses_the_current_stage_without_a_jump() {
        let cfg = HudParams::default();
        let mut hud = Hotbar::default();
        hud.select(0, true, 0.0, true);
        hud.advance_zoom(4.0, &cfg);
        let scale = hud.zoom(0, &cfg);
        hud.select(1, true, 4.0, true);
        assert_eq!(hud.zoom(0, &cfg), scale);
        hud.advance_zoom(1.0, &cfg);
        let rewound = hud.zoom(0, &cfg);
        assert!(rewound < scale);
        hud.select(0, true, 5.0, true);
        assert_eq!(hud.zoom(0, &cfg), rewound);
        hud.advance_zoom(6.0, &cfg);
        hud.select(1, true, 11.0, true);
        hud.select(0, true, 11.0, true);
        hud.advance_zoom(1.0, &cfg);
        assert_eq!(hud.zoom(0, &cfg), 1.4);
    }

    #[test]
    fn held_use_stays_at_the_peak_and_releases() {
        let cfg = HudParams::default();
        let mut hud = Hotbar::default();
        hud.advance(2.0, Some((9, false)));
        assert!((hud.item_motion(9, &cfg).0 - 1.2).abs() < 0.001);
        assert_eq!(hud.item_motion(0, &cfg).0, 1.0);
        hud.advance(2.0, Some((9, false)));
        assert!((hud.item_motion(9, &cfg).0 - 1.2).abs() < 0.001);
        hud.advance(4.0, None);
        assert_eq!(hud.item_motion(9, &cfg).0, 1.0);
    }

    #[test]
    fn custom_hud_params_scale_and_angle() {
        let cfg = HudParams {
            zoom_scale: 1.8,
            attack_max_angle: 30.0,
            use_strength: 0.4,
            ..HudParams::default()
        };
        let mut hud = Hotbar::default();
        hud.select(0, true, 0.0, false);
        hud.advance_zoom(8.0, &cfg);
        assert_eq!(hud.zoom(0, &cfg), 1.8);
        hud.attack(0);
        hud.advance(FRAC_PI_2, Some((0, false)));
        let (scale, angle) = hud.item_motion(0, &cfg);
        assert!((scale - 1.4).abs() < 0.01);
        assert!((angle - 30.0).abs() < 0.01);
    }

    #[test]
    fn reset_transient_keeps_selection_and_avoids_spurious_zoom() {
        let cfg = HudParams::default();
        let mut hud = Hotbar::default();
        hud.select(2, true, 0.0, false);
        hud.advance_zoom(4.0, &cfg);
        assert!(hud.zoom(2, &cfg) > 1.0);
        hud.reset_transient(2, true);
        assert_eq!(hud.zoom(2, &cfg), 1.0);
        hud.select(2, true, 50.0, false);
        hud.advance_zoom(2.0, &cfg);
        assert_eq!(hud.zoom(2, &cfg), 1.0);
    }

    #[test]
    fn trigger_lack_shakes_empty_hand_and_use_mode_switch_resets_ticks() {
        let cfg = HudParams::default();
        let mut hud = Hotbar::default();
        hud.trigger_lack(10.0);
        assert_ne!(hud.lack(11.0, &cfg), [0.0; 2]);
        assert_eq!(hud.lack(18.0, &cfg), [0.0; 2]);
        hud.use_item(0, true);
        hud.advance(3.0, None);
        hud.use_item(0, false);
        hud.advance(0.5, Some((0, false)));
        assert!(hud.item_motion(0, &cfg).0 > 1.0);
    }
}
