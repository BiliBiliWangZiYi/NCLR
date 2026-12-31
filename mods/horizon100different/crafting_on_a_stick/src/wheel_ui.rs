//! Clean-room client quick-open wheel UI for Crafting On A Stick.
//!
//! Renders either a radial wheel (`WheelType::Round`) or a vertical list (`WheelType::List`)
//! driven purely by the geometry helpers in `rules.rs`.

use crate::rules::{self, StickDef, WheelType};
use mod_api::*;
use std::sync::Mutex;

/// Identifier passed to `ClientHost::mod_screen_open` / `mod_screen_close`.
pub const SCREEN_ID: &str = "crafting_on_a_stick";

const ROUND_RADIUS: f32 = 54.0;
const ROUND_INNER_R: f32 = 16.0;
const ROUND_OUTER_R: f32 = 86.0;
const LIST_ROW_W: f32 = 168.0;
const LIST_ROW_H: f32 = 22.0;
const LIST_GAP: f32 = 4.0;

const BG_DIM: u32 = 0x88000000;
const PANEL_BG: u32 = 0xD81E242B;
const PANEL_HOVER: u32 = 0xE8344458;
const PANEL_BORDER: u32 = 0xFF5B6B7D;
const ACCENT_BORDER: u32 = 0xFFE5B567;
const TEXT_PRIMARY: u32 = 0xFFF2F4F8;
const TEXT_MUTED: u32 = 0xFFB0BAC5;

#[derive(Default)]
struct Inner {
    open: bool,
    entries: Vec<&'static StickDef>,
    wheel_type: WheelType,
    pending_open: Option<&'static str>,
    pending_close: bool,
    last_selected: Option<&'static str>,
}

/// Thread-safe client wheel state.
#[derive(Default)]
pub struct WheelUi {
    inner: Mutex<Inner>,
}

impl WheelUi {
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn is_open(&self) -> bool {
        self.lock().open
    }

    pub fn open(&self, entries: Vec<&'static StickDef>, wheel_type: WheelType) {
        let mut s = self.lock();
        s.entries = entries;
        s.wheel_type = wheel_type;
        s.open = true;
        s.pending_close = false;
    }

    pub fn close(&self) {
        let mut s = self.lock();
        s.open = false;
        s.entries.clear();
    }

    /// Close wheel UI state and schedule `ClientHost::mod_screen_close` on the next client tick.
    pub fn request_close(&self) {
        let mut s = self.lock();
        if s.open {
            s.open = false;
            s.entries.clear();
            s.pending_close = true;
        }
    }

    pub fn take_pending_close(&self) -> bool {
        let mut s = self.lock();
        std::mem::take(&mut s.pending_close)
    }

    pub fn queue_open(&self, item_id: &'static str) {
        let mut s = self.lock();
        s.pending_open = Some(item_id);
        s.last_selected = Some(item_id);
    }

    pub fn take_pending_open(&self) -> Option<&'static str> {
        self.lock().pending_open.take()
    }

    #[cfg(test)]
    pub fn last_selected(&self) -> Option<&'static str> {
        self.lock().last_selected
    }

    pub fn screen_closed(&self, screen: &ScreenView<'_>) {
        if screen.id == "mod" {
            self.close();
        }
    }

    pub fn draw(
        &self,
        host: &dyn ClientHost,
        batch: &mut dyn DrawContext,
        screen: &ScreenView<'_>,
    ) {
        if screen.id != "mod" || host.mod_screen() != Some(SCREEN_ID) {
            return;
        }
        let (entries, wheel_type, last_selected) = {
            let s = self.lock();
            if !s.open || s.entries.is_empty() {
                return;
            }
            (s.entries.clone(), s.wheel_type, s.last_selected)
        };

        let r = screen.rect;
        let center = [r[0] + r[2] / 2.0, r[1] + r[3] / 2.0];
        let mouse = screen.mouse;

        // Subtle backdrop dim.
        batch.fill(r, BG_DIM);

        let hovered = match wheel_type {
            WheelType::Round => {
                rules::round_wheel_hit(entries.len(), center, ROUND_INNER_R, ROUND_OUTER_R, mouse)
            }
            WheelType::List => {
                rules::list_wheel_hit(entries.len(), center, LIST_ROW_W, LIST_ROW_H, LIST_GAP, mouse)
            }
        }
        .or_else(|| {
            last_selected.and_then(|id| entries.iter().position(|d| d.item_id == id))
        });

        // Title header above wheel.
        let title = "Crafting On A Stick";
        let tw = batch.text_width(title);
        batch.text(title, [center[0] - tw / 2.0, r[1] + 18.0], TEXT_PRIMARY, true);

        match wheel_type {
            WheelType::Round => {
                let positions = rules::round_wheel_positions(entries.len(), center, ROUND_RADIUS);
                // Center hub disc.
                batch.fill([center[0] - 14.0, center[1] - 14.0, 28.0, 28.0], PANEL_BG);
                draw_border(batch, [center[0] - 14.0, center[1] - 14.0, 28.0, 28.0], PANEL_BORDER);

                for (i, (def, pos)) in entries.iter().zip(positions.iter()).enumerate() {
                    let is_hover = hovered == Some(i);
                    let box_rect = [pos[0] - 16.0, pos[1] - 16.0, 32.0, 32.0];
                    batch.fill(box_rect, if is_hover { PANEL_HOVER } else { PANEL_BG });
                    draw_border(batch, box_rect, if is_hover { ACCENT_BORDER } else { PANEL_BORDER });
                    if let Some(key) = crate::game::find_item_key(host, def.item_id)
                        && let Some(stack) = ItemStack::new(key, 1)
                    {
                        batch.item_stack(&stack, [pos[0] - 8.0, pos[1] - 8.0], 16.0);
                    }
                }
                if let Some(idx) = hovered
                    && let Some(def) = entries.get(idx)
                {
                    let lw = batch.text_width(def.label);
                    batch.text(
                        def.label,
                        [center[0] - lw / 2.0, center[1] + ROUND_RADIUS + 28.0],
                        ACCENT_BORDER,
                        true,
                    );
                } else {
                    let hint = "Click a station (Esc to close)";
                    let hw = batch.text_width(hint);
                    batch.text(
                        hint,
                        [center[0] - hw / 2.0, center[1] + ROUND_RADIUS + 28.0],
                        TEXT_MUTED,
                        true,
                    );
                }
            }
            WheelType::List => {
                let rects =
                    rules::list_wheel_rects(entries.len(), center, LIST_ROW_W, LIST_ROW_H, LIST_GAP);
                for (i, (def, rect)) in entries.iter().zip(rects.iter()).enumerate() {
                    let is_hover = hovered == Some(i);
                    batch.fill(*rect, if is_hover { PANEL_HOVER } else { PANEL_BG });
                    draw_border(batch, *rect, if is_hover { ACCENT_BORDER } else { PANEL_BORDER });
                    if let Some(key) = crate::game::find_item_key(host, def.item_id)
                        && let Some(stack) = ItemStack::new(key, 1)
                    {
                        batch.item_stack(&stack, [rect[0] + 4.0, rect[1] + 3.0], 16.0);
                    }
                    batch.text(
                        def.label,
                        [rect[0] + 24.0, rect[1] + 7.0],
                        if is_hover { ACCENT_BORDER } else { TEXT_PRIMARY },
                        true,
                    );
                }
            }
        }
    }

    pub fn press(&self, screen: &ScreenView<'_>, button: i32) -> Flow {
        self.press_in(screen.id, screen.rect, screen.mouse, button)
    }

    pub fn press_in(&self, screen_id: &str, r: [f32; 4], mouse: [f32; 2], button: i32) -> Flow {
        if screen_id != "mod" || !self.is_open() {
            return Flow::Continue;
        }
        if button != 0 {
            self.request_close();
            return Flow::Cancel;
        }
        let center = [r[0] + r[2] / 2.0, r[1] + r[3] / 2.0];
        let picked = {
            let s = self.lock();
            let hit = match s.wheel_type {
                WheelType::Round => rules::round_wheel_hit(
                    s.entries.len(),
                    center,
                    ROUND_INNER_R,
                    ROUND_OUTER_R,
                    mouse,
                ),
                WheelType::List => rules::list_wheel_hit(
                    s.entries.len(),
                    center,
                    LIST_ROW_W,
                    LIST_ROW_H,
                    LIST_GAP,
                    mouse,
                ),
            };
            hit.and_then(|i| s.entries.get(i).copied())
        };
        if let Some(def) = picked {
            self.queue_open(def.item_id);
        }
        self.request_close();
        Flow::Cancel
    }

    pub fn key(&self, screen: &ScreenView<'_>, key: &str) -> Flow {
        self.key_in(screen.id, key)
    }

    pub fn key_in(&self, screen_id: &str, key: &str) -> Flow {
        if screen_id != "mod" || !self.is_open() {
            return Flow::Continue;
        }
        // Close on Escape or V.
        if matches!(key, "key.keyboard.escape" | "escape" | "Escape" | "key.keyboard.v" | "v" | "V") {
            self.request_close();
            return Flow::Cancel;
        }
        Flow::Continue
    }
}

fn draw_border(batch: &mut dyn DrawContext, [x, y, w, h]: [f32; 4], color: u32) {
    batch.fill([x, y, w, 1.0], color);
    batch.fill([x, y + h - 1.0, w, 1.0], color);
    batch.fill([x, y, 1.0, h], color);
    batch.fill([x + w - 1.0, y, 1.0, h], color);
}
