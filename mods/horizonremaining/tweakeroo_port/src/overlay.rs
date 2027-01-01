//! `RenderHandler.onRenderGameOverlayPost`: the hotbar swap and scroll overlays and the angle indicators.

use mod_api::client::hud_layout::GuiDraw;
use mod_api::{ClientHost, DrawContext, Identifier, ItemStack};

use crate::events;
use crate::flags;
use crate::options::tw;

/// What is held down this frame.
pub struct Keys {
    pub swap_base: bool,
    pub scroll: bool,
    pub elytra_camera: bool,
    pub peek: bool,
}

struct Ui<'a> {
    draw: &'a mut dyn DrawContext,
    width: i32,
    height: i32,
}

impl Ui<'_> {
    fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: u32) {
        self.draw.fill([x as f32, y as f32, w as f32, h as f32], color);
    }
    /// `drawOutline`.
    fn outline(&mut self, x: i32, y: i32, w: i32, h: i32, border: i32, color: u32) {
        self.rect(x, y, border, h, color);
        self.rect(x + w - border, y, border, h, color);
        self.rect(x + border, y, w - 2 * border, border, color);
        self.rect(x + border, y + h - border, w - 2 * border, border, color);
    }
    /// `drawOutlinedBox`.
    fn boxed(&mut self, x: i32, y: i32, w: i32, h: i32, fill: u32) {
        self.rect(x, y, w, h, fill);
        self.outline(x - 1, y - 1, w + 2, h + 2, 1, 0xFFFF_FFFF);
    }
    fn text(&mut self, text: &str, x: i32, y: i32) {
        self.draw.text(text, [x as f32, y as f32], 0xFFFF_FFFF, false);
    }
    fn width_of(&self, text: &str) -> i32 {
        self.draw.text_width(text).round() as i32
    }
    /// A 256x256 container texture's part.
    fn blit(&mut self, texture: &str, x: i32, y: i32, u: i32, v: i32, w: i32, h: i32) {
        let Ok(id) = Identifier::from_parts("minecraft", &format!("textures/gui/container/{texture}.png")) else { return };
        let _ = self.draw.gui_paint(&[GuiDraw::Texture {
            id,
            x,
            y,
            w,
            h,
            uv: [u as f32, v as f32],
            src: [w, h],
            tex: [256, 256],
            color: 0xFFFF_FFFF,
        }]);
    }
    /// `renderStackAt`: the icon with its bar and count.
    fn stack(&mut self, stack: &ItemStack, x: i32, y: i32) {
        self.draw.item_stack(stack, [x as f32, y as f32], 16.0);
        if stack.count() > 1 {
            let count = stack.count().to_string();
            let at = [(x + 17 - self.width_of(&count)) as f32, (y + 9) as f32];
            self.draw.text(&count, at, 0xFFFF_FFFF, true);
        }
    }
    /// `renderInventoryBackground` (generic) for `rows` rows of nine.
    fn inventory_background(&mut self, x: i32, y: i32, rows: i32) {
        let (w, h) = (9 * 18 + 7, rows * 18 + 7);
        self.blit("generic_54", x, y, 0, 0, 7, h);
        self.blit("generic_54", x + 7, y, 176 - w, 0, w, 7);
        self.blit("generic_54", x, y + h, 0, 215, w, 7);
        self.blit("generic_54", x + w, y + 7, 169, 222 - h, 7, h);
        for row in 0..rows {
            self.blit("generic_54", x + 7, y + row * 18 + 7, 7, 17, 9 * 18, 18);
        }
    }

    /// `renderHotbarSwapOverlay`. (Its row numbers are drawn with no alpha, so they do not show.)
    fn hotbar_swap(&mut self, inv: &[Option<ItemStack>]) {
        let off_x = flags::int("hotbarSwapOverlayOffsetX") as i32;
        let off_y = flags::int("hotbarSwapOverlayOffsetY") as i32;
        let (x, y) = match flags::string("hotbarSwapOverlayAlignment").to_lowercase().as_str() {
            "top_right" => (self.width - off_x - 9 * 18, off_y),
            "bottom_left" => (off_x, self.height - off_y - 3 * 18),
            "bottom_right" => (self.width - off_x - 9 * 18, self.height - off_y - 3 * 18),
            "center" => (self.width / 2 - off_x - 9 * 18 / 2, self.height / 2 - off_y - 3 * 18 / 2),
            _ => (off_x, off_y),
        };
        self.blit("inventory", x - 1, y - 1, 7, 83, 9 * 18, 3 * 18);
        for slot in 9..36 {
            if let Some(stack) = &inv[slot] {
                let at = slot as i32 - 9;
                self.stack(stack, x + at % 9 * 18, y + at / 9 * 18);
            }
        }
    }

    /// `renderHotbarScrollOverlay`.
    fn hotbar_scroll(&mut self, inv: &[Option<ItemStack>]) {
        let (x, y) = (self.width / 2 - 176 / 2, self.height / 2 + 6);
        self.inventory_background(x, y, 3);
        self.inventory_background(x, y + 70, 1);
        for slot in 0..36 {
            let Some(stack) = &inv[slot] else { continue };
            let column = (slot % 9) as i32 * 18;
            let row = if slot < 9 { 78 } else { 8 + (slot as i32 / 9 - 1) * 18 };
            self.stack(stack, x + 8 + column, y + row);
        }
        let current = flags::int("hotbarScrollCurrentRow") as i32;
        self.outline(x + 5, y + current * 18 + 5, 9 * 18 + 4, 22, 2, 0xFFFF_2020);
    }

    /// `renderPlayerInventoryOverlay`.
    fn peek(&mut self, inv: &[Option<ItemStack>]) {
        let (x, y) = (self.width / 2 - 176 / 2, self.height / 2 + 10);
        self.inventory_background(x, y, 3);
        for slot in 9..36 {
            if let Some(stack) = &inv[slot] {
                let at = slot as i32 - 9;
                self.stack(stack, x + 8 + at % 9 * 18, y + 8 + at / 9 * 18);
            }
        }
    }

    /// `renderSnapAimAngleIndicatorYaw`.
    fn snap_yaw(&mut self, real: f64) {
        let (width, height) = (80, 12);
        let step = flags::double("snapAimYawStep");
        let real = real.rem_euclid(360.0);
        let snapped = events::snapped_angle(real, step);
        let start = snapped - step / 2.0;
        let center = self.width / 2;
        let (x, y) = (center - width / 2, self.height / 2 + 10);
        let line = x + (events::wrap(real - start) / step * f64::from(width)) as i32;
        self.boxed(x, y, width, height, flags::color("snapAimIndicatorColor"));
        let text = format!("{:?}\u{b0}", events::wrap(snapped));
        let at = center - self.width_of(&text) / 2;
        self.text(&text, at, y + height + 2);
        let text = format!("<  {:?}\u{b0}", events::wrap(snapped - step));
        let at = x - self.width_of(&text);
        self.text(&text, at, y + height + 2);
        self.text(&format!("{:?}\u{b0}  >", events::wrap(snapped + step)), x + width, y + height + 2);
        if flags::bool("snapAimOnlyCloseToAngle") {
            let threshold = flags::double("snapAimThresholdYaw");
            let offset = (f64::from(width) * threshold / step) as i32;
            self.rect(center - offset, y, offset * 2, height, 0x6050_FF50);
            if threshold < step / 2.0 {
                self.rect(center - offset, y, 2, height, 0xFF20_FF20);
                self.rect(center + offset, y, 2, height, 0xFF20_FF20);
            }
        }
        self.rect(line, y, 2, height, 0xFFFF_FFFF);
    }

    /// `renderPitchIndicator`: of the snap range, or (`None`) the elytra camera's plain one.
    fn pitch(&mut self, current: f64, center: f64, range: f64, snapping: bool) {
        let (width, height) = (12, 50);
        let (x, y) = (self.width / 2 - width / 2, self.height / 2 - height - 10);
        let start = center - range / 2.0;
        let line = y + ((events::wrap(current) - start) / range * f64::from(height)) as i32;
        if snapping {
            self.text(&format!("{:6.1}\u{b0} ^", events::wrap(center - range)), x + width + 4, y - 4);
            self.text(&format!("{:6.1}\u{b0} v", events::wrap(center + range)), x + width + 4, y + height - 4);
            self.text(&format!("{:6.1}\u{b0}", events::wrap(center)), x + width + 4, y + height / 2 - 4);
        } else {
            self.text(&format!("{:4.1}\u{b0}", events::wrap(current)), x + width + 4, line - 4);
        }
        self.boxed(x, y, width, height, flags::color("snapAimIndicatorColor"));
        let middle = y + height / 2 - 1;
        if snapping && flags::bool("snapAimOnlyCloseToAngle") {
            let step = flags::double("snapAimYawStep");
            let threshold = flags::double("snapAimThresholdPitch");
            let offset = (f64::from(height) * threshold / range) as i32;
            self.rect(x, middle - offset, width, offset * 2, 0x6050_FF50);
            if threshold < step / 2.0 {
                self.rect(x, middle - offset, width, 2, 0xFF20_FF20);
                self.rect(x, middle + offset, width, 2, 0xFF20_FF20);
            }
        } else if !snapping {
            self.rect(x + 1, middle - 1, width - 2, 2, 0xFFC0_C0C0);
        }
        self.rect(x, line - 1, width, 2, 0xFFFF_FFFF);
    }
}

pub fn draw(host: &dyn ClientHost, draw: &mut dyn DrawContext, keys: &Keys) {
    let [width, height] = draw.size();
    let mut ui = Ui { draw, width: width as i32, height: height as i32 };
    let inventory = || host.local_inventory().filter(|i| i.len() >= 36);
    if flags::tweak(tw::HOTBAR_SWAP) && keys.swap_base {
        if host.current_screen().is_none() && let Some(inv) = inventory() {
            ui.hotbar_swap(&inv);
        }
    } else if flags::tweak(tw::HOTBAR_SCROLL) && keys.scroll && let Some(inv) = inventory() {
        ui.hotbar_scroll(&inv);
    }
    if flags::tweak(tw::PLAYER_INVENTORY_PEEK) && keys.peek && let Some(inv) = inventory() {
        ui.peek(&inv);
    }
    if flags::tweak(tw::SNAP_AIM)
        && flags::bool("snapAimIndicator")
        && let Some([yaw, pitch]) = events::recent_turn()
    {
        let mode = flags::string("snapAimMode").to_lowercase();
        if mode != "pitch" {
            ui.snap_yaw(yaw);
        }
        if mode != "yaw" {
            let step = flags::double("snapAimPitchStep");
            let limit = if flags::bool("snapAimPitchOvershoot") { 180.0 } else { 90.0 };
            let real = events::wrap(pitch);
            let snapped = if real < 0.0 { -events::snapped_angle(-real, step) } else { events::snapped_angle(real, step) };
            ui.pitch(real, events::wrap(snapped).clamp(-limit, limit), step, true);
        }
    }
    if flags::tweak(tw::ELYTRA_CAMERA) {
        let mode = flags::string("elytraCameraIndicator").to_lowercase();
        if (mode == "always" || mode == "with_key" && keys.elytra_camera)
            && let Some([_, pitch]) = host.local_rotation()
        {
            ui.pitch(f64::from(pitch), 0.0, 180.0, false);
        }
    }
}
