//! `client/gui/Hud.java`: the 2D indicator, a HUD layer right after the crosshair.
//!
//! `graphics.pose()` is a `Matrix3x2fStack`; Horizon takes the same pose as `GuiDraw::Push` with
//! its `PoseOp`s, so [`Graphics`] gathers the pose calls and paints each text under them.

use crate::client::feature::placement_feature::{self, HostClient};
use crate::config::reacharound_config::ReacharoundConfig;
use mod_api::client::hud_layout::PoseOp;
use mod_api::{ClientHost, DrawContext, GuiDraw, Text};
use std::sync::atomic::Ordering;

/// `Identifier.fromNamespaceAndPath("reacharound", "placement_indicator")`.
pub const LAYER: &str = "reacharound:placement_indicator";

/// The `GuiGraphicsExtractor` calls Hud makes.
struct Graphics<'a> {
    draw: &'a mut dyn DrawContext,
    pose: Vec<PoseOp>,
}

impl Graphics<'_> {
    fn gui_width(&self) -> f32 {
        self.draw.size()[0]
    }
    fn gui_height(&self) -> f32 {
        self.draw.size()[1]
    }
    /// `pose().translate(x, y)`.
    fn translate(&mut self, x: f32, y: f32) {
        self.pose.push(PoseOp::Translate(x, y));
    }
    /// `pose().scale(x, y)`.
    fn scale(&mut self, x: f32, y: f32) {
        self.pose.push(PoseOp::Scale(x, y));
    }
    /// `text(font, text, x, y, color, shadow)` under the current pose.
    fn text(&mut self, text: &str, x: i32, y: i32, color: i32, shadow: bool) {
        let draws = [
            GuiDraw::Push(self.pose.clone()),
            GuiDraw::Text { text: Text::literal(text), x, y, color: color as u32, shadow },
            GuiDraw::Pop,
        ];
        if let Err(e) = self.draw.gui_paint(&draws) {
            eprintln!("[reacharound] indicator text refused: {e:?}");
        }
    }
    /// `client.font.width(text)`.
    fn font_width(&self, text: &str) -> f32 {
        self.draw.text_width(text)
    }
}

pub struct Hud;

impl Hud {
    pub fn extract_render_state(host: &dyn ClientHost, draw: &mut dyn DrawContext) {
        let config = crate::config();
        let client = HostClient::of(host);
        if !config.render2d || host.current_screen().is_some() || !placement_feature::can_reach_around(client.as_ref()) {
            return;
        }
        let Some(client) = client else { return };

        // deltaTracker.getGameTimeDeltaPartialTick(false)
        let tick_delta = host.camera().map_or(0.0, |camera| camera.partial_tick);

        // graphics.pose().pushMatrix()
        let mut graphics = Graphics { draw, pose: Vec::new() };
        let (w, h) = (graphics.gui_width(), graphics.gui_height());
        graphics.translate(w / 2.0 + config.indicator_offset_x, h / 2.0 - 4.0 + config.indicator_offset_y);

        let duration = config.indicator_animation_duration;
        let mut scale = if config.indicator_animation_duration > 0 {
            (duration as f32).min(placement_feature::TICKS_DISPLAYED.load(Ordering::Relaxed) as f32 + tick_delta)
                / (duration as f32)
        } else {
            1.0
        };

        let fade = match config.indicator_animation_fade_interpolation {
            1 => scale,                 // linear
            2 => scale * scale,         // quadratic
            3 => scale * scale * scale, // cubic
            _ => 1.0,                   // none
        };

        match config.indicator_animation_interpolation {
            1 => scale *= 1.0,           // linear
            2 => scale *= scale,         // quadratic
            3 => scale *= scale * scale, // cubic
            _ => scale = 1.0,            // none
        }
        graphics.scale(scale, 1.0);

        let mut color =
            if placement_feature::can_place(&client) { config.indicator_color_2d } else { config.indicator_color_2d_obstructed };

        let alpha = (((color as u32) >> 24) as f32 * fade) as i32;

        color = (alpha << 24) | (color & 0x00ffffff);

        match config.indicator_2d_style {
            1 => Self::render_style_quark(&mut graphics, color),
            2 => Self::render_style_custom(&mut graphics, &config, color),
            _ => Self::render_style_default(&mut graphics, &client, color),
        }

        // graphics.pose().popMatrix(): the pose ends with `graphics`.
    }

    fn render_style_default(graphics: &mut Graphics<'_>, client: &HostClient<'_>, color: i32) {
        use crate::client::feature::placement_feature::Client;
        if placement_feature::is_vertical() {
            if client.player_x_rot() < 0.0 {
                graphics.translate(0.0, -4.0);
            } else {
                graphics.translate(0.0, 4.0);
            }
        }

        let display_vertical = "- -";
        let display_horizontal = "-   -";
        let text = if placement_feature::is_vertical() { display_vertical } else { display_horizontal };
        Self::render_text(graphics, color, text);
    }

    fn render_style_quark(graphics: &mut Graphics<'_>, color: i32) {
        let display_vertical_quark = "[  ]";
        let display_horizontal_quark = "<  >";
        let text = if placement_feature::is_vertical() { display_vertical_quark } else { display_horizontal_quark };
        Self::render_text(graphics, color, text);
    }

    fn render_style_custom(graphics: &mut Graphics<'_>, config: &ReacharoundConfig, color: i32) {
        let text =
            if placement_feature::is_vertical() { &config.indicator_vertical } else { &config.indicator_horizontal };
        Self::render_text(graphics, color, text);
    }

    fn render_text(graphics: &mut Graphics<'_>, color: i32, text: &str) {
        let width = graphics.font_width(text);
        graphics.translate(-width / 2.0, 0.0);
        graphics.text(text, 0, 0, color, false);
    }
}
