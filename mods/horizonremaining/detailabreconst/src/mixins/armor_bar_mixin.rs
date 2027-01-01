//! `com.redlimerl.detailab.mixins.ArmorBarMixin` on `Hud`:
//! - `@WrapOperation(extractArmor → Player.getArmorValue())` returns 0, so vanilla draws no armor;
//! - `@Inject(extractArmor, RETURN)` draws the detailed bar at vanilla's armor row.
//!
//! Horizon's `Hud.extractArmor` is the armor block of the status rows' layout. The `extract_armor`
//! native mixin runs right after that layout: it takes the armor icons out
//! (`supress_game_armor_renderer`) and puts this frame's bar in their place (`render_armor_overlay`). The bar needs the host (the player's equipment, the config,
//! OverflowingBars' config), which a mixin helper doesn't have, so it is made in `health_hud`, which
//! Horizon runs right before that layout in the same frame; `Bar::place` moves it if the layout's
//! row position differs.

use std::sync::Mutex;

use mod_api::client::hud_layout::{HealthInputs, PoseOp};
use mod_api::{ClientHost, GuiDraw};

use crate::compat::mod_compatibility;
use crate::detail_armor_bar::get_config;
use crate::mc::Player;
use crate::render::armor_bar_renderer;
use crate::render::in_game_drawer::GuiGraphicsExtractor;

pub struct Bar {
    /// Whether `supressGameArmorRenderer` answers 0 (OverflowingBars' armor layer is off).
    suppress: bool,
    screen_height: i32,
    /// The `y` the bar was drawn at.
    y: i32,
    draws: GuiGraphicsExtractor,
}

static FRAME: Mutex<Option<Bar>> = Mutex::new(None);

/// `renderArmorOverlay(context, player, y_base, num_rows, line_width, x, ci)`.
#[allow(clippy::too_many_arguments)]
pub fn render_armor_overlay(host: &dyn ClientHost, context: &mut GuiGraphicsExtractor, player: &Player, y_base: i32, mut num_rows: i32, line_width: i32, _x: i32, gui_ticks: i32, gui_scaled_width: i32) -> Option<i32> {
    if mod_compatibility::is_overflowing_bars_armor_layer_active(host) {
        return None;
    }
    if get_config().get_options().toggle_compatible_heart_mod {
        num_rows = 1;
    }
    let y = y_base - (num_rows - 1) * line_width - 10;
    armor_bar_renderer::INSTANCE.lock().unwrap().render(host, context, player, y, gui_ticks, gui_scaled_width);
    Some(y)
}

/// `supressGameArmorRenderer`: the armor value `extractArmor` sees.
pub fn supress_game_armor_renderer(host: &dyn ClientHost, armor_value: i32) -> i32 {
    if mod_compatibility::is_overflowing_bars_armor_layer_active(host) {
        return armor_value;
    }
    0
}

/// The frame's bar, at the position `Hud.extractPlayerHealth` gives `extractArmor`:
/// `yBase = screenHeight - 39`, `numHealthRows = ceil((maxHealth + absorption) / 2 / 10)`,
/// `healthRowHeight = max(10 - (numHealthRows - 2), 3)`, `xLeft = screenWidth / 2 - 91`.
pub fn prepare_frame(host: &dyn ClientHost, i: &HealthInputs, wi: i32, hi: i32) {
    let suppress = supress_game_armor_renderer(host, 1) == 0;
    let mut frame = Bar { suppress, screen_height: hi, y: 0, draws: Vec::new() };
    if let Some(mut player) = Player::local(host) {
        player.armor_value = i.armor;
        let max_health = i.max_health.max(i.health.ceil());
        let rows = ((max_health + i.absorption.ceil()) / 2.0 / 10.0).ceil() as i32;
        let row_height = (10 - (rows - 2)).max(3);
        let (x_left, y_base) = (wi / 2 - 91, hi - 39);
        if let Some(y) = render_armor_overlay(host, &mut frame.draws, &player, y_base, rows, row_height, x_left, i.tick, wi) {
            frame.y = y;
        }
    }
    *FRAME.lock().unwrap() = Some(frame);
}

/// This frame's bar for the `extract_armor` mixin, or `None` when the game keeps its own armor row.
pub fn take_bar() -> Option<Bar> {
    FRAME.lock().unwrap().take().filter(|bar| bar.suppress)
}

impl Bar {
    /// The bar's draws at the armor row the layout ended up with.
    pub fn place(self, rows: i32, row_height: i32) -> Vec<GuiDraw> {
        if self.draws.is_empty() {
            return Vec::new();
        }
        let num_rows = if get_config().get_options().toggle_compatible_heart_mod { 1 } else { rows };
        let dy = (self.screen_height - 39 - (num_rows - 1) * row_height - 10) - self.y;
        if dy == 0 {
            return self.draws;
        }
        let mut out = vec![GuiDraw::Push(vec![PoseOp::Translate(0.0, dy as f32)])];
        out.extend(self.draws);
        out.push(GuiDraw::Pop);
        out
    }
}
