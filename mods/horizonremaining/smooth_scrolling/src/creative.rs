// SPDX-License-Identifier: GPL-3.0-only
//! Row selection and fractional scrolling for the creative item grid.

use crate::frame_retention;

pub const ROW_PX: f32 = 18.0;
const GRID_HEIGHT_PX: f32 = 5.0 * ROW_PX;
/// Exact item and slot-highlight scissor bounds inside the 195x136 Creative
/// panel, matching Java 3.0.2 `CreativeModeInventoryScreenMixin.enMask`
/// (`enableScissor(8, 18, 170, 106)`): keeps the static 1 px top dark bevel
/// (`y = 17`) and 1 px bottom white bevel (`y = 106`) completely unbroken.
pub const ITEM_SCISSOR: [f32; 4] = [8.0, 18.0, 170.0, 106.0];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CreativeSettings {
    pub smoothness_percent: f32,
    pub pixels_per_notch: f32,
}

impl Default for CreativeSettings {
    fn default() -> Self {
        Self {
            smoothness_percent: 50.0,
            pixels_per_notch: 30.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CreativeFrame {
    pub first_row: u32,
    pub items_offset_y: f32,
    pub background_offset_y: f32,
    pub cursor_correction_y: i32,
}

/// One stable row window for drawing a five-row viewport, including the
/// partial row at its edge. The Java adapter switches between two five-row
/// windows for its cursor; drawing both partial edges lets Horizon use one
/// window for drawing and picking.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CreativeGrid {
    pub first_row: u32,
    pub offset_y: f32,
    pub background_offset_y: f32,
}

impl CreativeGrid {
    /// The original full-panel scissor includes one additional texel from
    /// the bottom border before switching to the second copy of the panel.
    pub fn background_split(self, compatible: bool) -> (f32, f32, f32) {
        let first_source_y = 18.0 - self.background_offset_y;
        let end = 107.0 + self.background_offset_y + if compatible { 1.0 } else { 0.0 };
        let seam = end.clamp(18.0, 106.0);
        (seam, first_source_y, seam - self.background_offset_y - GRID_HEIGHT_PX)
    }

    pub fn visible_rows(self) -> u32 {
        if self.offset_y < 0.0 { 6 } else { 5 }
    }

    /// Coordinates relative to the top left of the native 18 px slot grid.
    pub fn slot_at(self, x: f32, y: f32) -> Option<usize> {
        if !(0.0..9.0 * ROW_PX).contains(&x) || !(0.0..GRID_HEIGHT_PX).contains(&y) {
            return None;
        }
        let row = ((y - self.offset_y) / ROW_PX).floor() as usize;
        let column = (x / ROW_PX).floor() as usize;
        Some(row * 9 + column)
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct CreativeMotion {
    position_px: f64,
}

impl CreativeMotion {
    pub fn sync(&mut self, target_px: f64) {
        self.position_px = target_px;
    }

    pub fn position_px(&self) -> f64 {
        self.position_px
    }

    pub fn normalized_position(&self, scroll_rows: u32) -> f32 {
        (self.position_px / (f64::from(scroll_rows) * f64::from(ROW_PX))) as f32
    }

    pub fn grid(&mut self, target: f64, delta_ticks: f32, scroll_rows: u32, settings: CreativeSettings) -> CreativeGrid {
        let frame = self.frame(target, delta_ticks, scroll_rows, 0, false, settings);
        CreativeGrid { first_row: frame.first_row, offset_y: frame.items_offset_y, background_offset_y: frame.background_offset_y }
    }

    pub fn reset(&mut self) {
        self.position_px = 0.0;
    }

    /// Call only after the grid itself accepts a real wheel event. A wheel
    /// event consumed by another control or by a bundle never enters here.
    pub fn scroll(
        &mut self,
        previous_target: f64,
        vertical_delta: f64,
        scroll_rows: u32,
        is_touchpad: bool,
        settings: CreativeSettings,
    ) -> f64 {
        if scroll_rows == 0 {
            return previous_target;
        }
        let max_px = f64::from(scroll_rows) * f64::from(ROW_PX);
        let target = (previous_target - f64::from(settings.pixels_per_notch) * vertical_delta)
            .clamp(0.0, max_px);
        if is_touchpad {
            self.position_px = target;
        }
        target
    }

    /// Keep targets in pixels so exact multiples of the row height survive
    /// accumulation. The original exponential interpolation is scale invariant.
    pub fn frame(
        &mut self,
        target: f64,
        delta_ticks: f32,
        scroll_rows: u32,
        pointer_y_from_panel: i32,
        pointer_in_grid: bool,
        settings: CreativeSettings,
    ) -> CreativeFrame {
        let retention = frame_retention(settings.smoothness_percent, delta_ticks);
        self.position_px = (self.position_px - target) * retention + target;
        if scroll_rows == 0 {
            return CreativeFrame {
                first_row: 0,
                items_offset_y: 0.0,
                background_offset_y: 0.0,
                cursor_correction_y: 0,
            };
        }
        // At f32 render precision an exact row target must use its own
        // window, even when interpolation approached it from below.
        let position_px = self.position_px as f32;
        let row_offset = if pointer_y_from_panel > 60 && position_px != 0.0 {
            1.0
        } else {
            0.0
        };
        let items_offset_y = -position_px % ROW_PX + row_offset * ROW_PX;
        CreativeFrame {
            first_row: (position_px / ROW_PX).floor() as u32 + row_offset as u32,
            items_offset_y,
            background_offset_y: -(position_px % GRID_HEIGHT_PX),
            cursor_correction_y: if pointer_in_grid {
                -((items_offset_y + 0.5).floor() as i32)
            } else {
                0
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compatible_background_includes_the_original_border_texel_at_the_seam() {
        let mut grid = CreativeGrid { first_row: 1, offset_y: -12.0, background_offset_y: -30.0 };
        assert_eq!(grid.background_split(false), (77.0, 48.0, 17.0));
        assert_eq!(grid.background_split(true), (78.0, 48.0, 18.0));
        grid.background_offset_y = -89.75;
        assert_eq!(grid.background_split(false), (18.0, 107.75, 17.75));
        assert_eq!(grid.background_split(true), (18.25, 107.75, 18.0));
    }

    #[test]
    fn wheel_eases_slot_rows_while_pointer_tracks_rendered_positions() {
        let mut creative = CreativeMotion::default();
        let settings = CreativeSettings::default();
        let target = creative.scroll(0.0, -1.0, 10, false, settings);
        let frame = creative.frame(target, 1.0, 10, 40, true, settings);
        assert_eq!(frame.first_row, 0);
        assert!((frame.items_offset_y - -15.0).abs() < 0.00001);
        assert_eq!(frame.cursor_correction_y, 15);
    }

    #[test]
    fn lower_grid_uses_the_following_window_and_inverse_pointer_offset() {
        let mut creative = CreativeMotion::default();
        let settings = CreativeSettings::default();
        let target = creative.scroll(0.0, -1.0, 10, true, settings);
        let frame = creative.frame(target, 1.0, 10, 65, true, settings);
        assert_eq!(frame.first_row, 2);
        assert!((frame.items_offset_y - 6.0).abs() < 0.00001);
        assert!((frame.background_offset_y - -30.0).abs() < 0.00001);
        assert_eq!(frame.cursor_correction_y, -6);
    }

    #[test]
    fn resetting_for_a_new_tab_clears_fractional_offsets() {
        let mut creative = CreativeMotion::default();
        let settings = CreativeSettings::default();
        creative.scroll(0.0, -100.0, 10, true, settings);
        creative.reset();
        assert_eq!(
            creative
                .frame(0.0, 1.0, 0, 80, true, settings)
                .items_offset_y,
            0.0
        );
        assert_eq!(
            creative.frame(0.0, 1.0, 10, 80, true, settings).first_row,
            0
        );
    }

    #[test]
    fn partial_edges_draw_and_pick_from_the_same_six_rows() {
        let mut creative = CreativeMotion::default();
        let grid = creative.grid(15.0, 1.0, 10, CreativeSettings::default());
        assert_eq!(grid.visible_rows(), 6);
        assert_eq!(grid.slot_at(0.0, 0.0), Some(0));
        assert_eq!(grid.slot_at(18.0, 12.0), Some(10));
        assert_eq!(grid.slot_at(161.0, 89.0), Some(53));
        assert_eq!(grid.slot_at(1.0, 90.0), None);
        assert_eq!(grid.slot_at(-0.01, 0.0), None);
        creative.sync(180.0);
        let grid = creative.grid(180.0, 1.0, 10, CreativeSettings::default());
        assert_eq!((grid.first_row, grid.visible_rows()), (10, 5));
        assert_eq!(grid.slot_at(1.0, 89.0), Some(36));
    }

    #[test]
    fn row_size_steps_settle_exactly_after_reversing_at_the_edge() {
        let settings = CreativeSettings { pixels_per_notch: 18.0, ..Default::default() };
        let mut motion = CreativeMotion::default();
        let mut target = 0.0;
        for delta in [-6.0, 1.0, 1.0] {
            target = motion.scroll(target, delta, 5, false, settings);
        }
        assert_eq!(target, 54.0);
        assert!(motion.grid(target, 1.0, 5, settings).offset_y < 0.0);
        let settled = motion.grid(target, 30.0, 5, settings);
        assert_eq!((settled.first_row, settled.offset_y, settled.visible_rows()), (3, 0.0, 5));
        let partial = motion.scroll(target, -0.25, 5, true, settings);
        assert_eq!(motion.grid(partial, 0.0, 5, settings).offset_y, -4.5);
    }

    #[test]
    fn zero_speed_keeps_the_java_wheel_target() {
        let settings = CreativeSettings { pixels_per_notch: 0.0, ..Default::default() };
        assert_eq!(CreativeMotion::default().scroll(18.0, -1.0, 7, false, settings), 18.0);
    }

    #[test]
    fn item_and_background_scissor_preserve_top_and_bottom_frame_bevels() {
        // Java 3.0.2 CreativeModeInventoryScreenMixin.java:251 -> enableScissor(8, 18, 170, 106)
        assert_eq!(ITEM_SCISSOR, [8.0, 18.0, 170.0, 106.0]);
        for step in 0..=360 {
            let grid = CreativeGrid {
                first_row: 0,
                offset_y: -(step as f32 * 0.25) % ROW_PX,
                background_offset_y: -(step as f32 * 0.25),
            };
            for compat in [false, true] {
                let (seam, _, _) = grid.background_split(compat);
                assert!(
                    (ITEM_SCISSOR[1]..=ITEM_SCISSOR[3]).contains(&seam),
                    "seam {seam} escaped item scissor at step {step} (compat={compat})"
                );
            }
        }
    }
}
