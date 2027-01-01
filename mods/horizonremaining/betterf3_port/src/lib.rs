//! BetterF3 for Horizon: the F3 debug screen as BetterF3 draws it, with its config screens.
//!
//! Port of BetterF3 (MIT, cominixo and TreyRuffy, github.com/TreyRuffy/BetterF3).
//!
//! | Java | here |
//! |---|---|
//! | `modules/**`, `DebugLine` | `modules.rs` |
//! | `config/ModConfigFile`, `GeneralOptions` | `config.rs` |
//! | `config/gui/**`, `ModMenuIntegration` | `screens.rs` (Cloth Config in `src/cloth`) |
//! | `DebugRenderer`, `DebugMixin`, the other mixins | this file and `mixins/` |

pub mod config;
pub mod data;
mod local_civil;
pub mod modules;
pub mod requests;
pub mod screens;
mod system;

use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::Mutex;

use mod_api::client::hud_layout::PoseOp;
use mod_api::{
    self, ClientHost, ClientTickPostEvent, DebugEntry, DrawContext, DebugGroup, Flow, GuiDraw, GuiLayerPreEvent,
    GuiRenderPostEvent, Hooks, RegisterDebugEntriesEvent, Registrar, RegistrationContext, SettingSpec,
};

use crate::modules::{Line, Snapshot};

pub const MOD_ID: &str = "betterf3_port";
const VERSION: &str = "20.0.0-horizon.2";

/// `DebugRenderer`: the text colour and the line height.
const TEXT_COLOR: u32 = 0xFFE0_E0E0;
const LINE_HEIGHT: i32 = 9;
/// `Utils.START_X_POS`.
const START_X_POS: i32 = 200;

/// `Utils.xPos` and `closingAnimation`.
static X_POS: AtomicI32 = AtomicI32::new(START_X_POS);
static CLOSING: AtomicBool = AtomicBool::new(false);

/// `!GeneralOptions.disableMod`, read by the mixins.
pub fn takes_over() -> bool {
    !config::general().disable_mod
}

/// `DebugScreenEntryListMixin`: whether the game's own `setOverlayVisible` goes ahead.
pub fn set_overlay_visible(current: bool, visible: bool) -> bool {
    let general = config::general();
    if general.disable_mod || !general.animations || requests::closing_now() {
        return true;
    }
    if current && !visible && !CLOSING.load(Ordering::Relaxed) {
        CLOSING.store(true, Ordering::Relaxed);
    } else if !current && visible {
        CLOSING.store(false, Ordering::Relaxed);
        X_POS.store(START_X_POS, Ordering::Relaxed);
        return true;
    }
    false
}

/// `DebugMixin.renderAnimation`: one step a frame, at most every 10 ms.
fn animate(speed: f64) {
    let mut x = X_POS.load(Ordering::Relaxed);
    let closing = CLOSING.load(Ordering::Relaxed);
    if x == 0 && !closing {
        return;
    }
    let mut i = ((START_X_POS / 2 + x) / 10) - 9;
    if x != 0 && !closing {
        x = (f64::from(x) / speed) as i32;
        x -= i;
    }
    if i == 0 {
        i = 1;
    }
    if closing {
        x += i;
        x = (f64::from(x) * speed) as i32;
        if x >= 300 {
            CLOSING.store(false, Ordering::Relaxed);
            requests::close_overlay();
        }
    }
    X_POS.store(x, Ordering::Relaxed);
}

#[derive(Default)]
struct State {
    /// `CoordsModule`'s `prevPos`, `velocity` and `positionUpdateTime`.
    prev_pos: Option<[f64; 3]>,
    velocity: [f64; 3],
    position_update_time: i64,
    last_animation: u64,
    in_world: bool,
    allocation: system::AllocationMeter,
    /// The server's brand, read each tick.
    brand: String,
}

#[derive(Default)]
struct BetterF3 {
    state: Mutex<State>,
}

/// `Window.calculateScale(0, false)`: the largest scale that keeps 320x240 GUI pixels.
fn auto_scale(fb: [u32; 2]) -> u32 {
    let mut i = 1;
    while i < fb[0] && i < fb[1] && fb[0] / (i + 1) >= 320 && fb[1] / (i + 1) >= 240 {
        i += 1;
    }
    i
}

impl BetterF3 {
    /// `DebugRenderer.newText` for both columns.
    fn columns(&self, host: &dyn ClientHost, st: &mut State, game: &data::GameData, general: &config::General) -> [Vec<Line>; 2] {
        let cam = host.camera_entity();
        let lang = |key: &str| host.translate(key).unwrap_or_else(|| key.to_owned());
        let time = |format: &str| system::local_time(host, format);
        let memory = game.memory.or_else(system::memory);
        let mut with_memory = game.clone();
        with_memory.memory = memory;
        let rate = st.allocation.rate(memory.map_or(0, |m| m[0]), host.millis());
        let snapshot = Snapshot {
            game: &with_memory,
            server: data::server(),
            reduced: host.gui_options().reduced_debug_info,
            fps: host.client_session().client_frame_stats().map_or(0, |f| f.fps.round() as i32),
            game_version: host.game_version().to_string(),
            brand: st.brand.clone(),
            in_world: host.client_session().client_level().is_some(),
            pos: cam.and_then(|e| e.position(host)),
            rotation: cam.and_then(|e| e.rotation(host)).unwrap_or([0.0, 0.0]),
            velocity: st.velocity,
            mod_version: VERSION,
            lang: &lang,
            time: &time,
            allocation_rate: rate,
        };
        let (left, right) = config::with(|c| (c.left.clone(), c.right.clone()));
        [left, right].map(|modules| {
            let mut out = Vec::new();
            for module in modules.iter().filter(|m| m.enabled) {
                out.extend(modules::lines(module, &snapshot));
                if general.space_modules {
                    out.push(Line::default());
                }
            }
            out
        })
    }

    /// Both columns, when `newText` has any: with no screen, the chat, or a module list.
    fn draw(&self, host: &dyn ClientHost, draw: &mut dyn DrawContext, over_modules: bool) {
        let general = config::general();
        if general.disable_mod || host.local_player().is_none() || requests::close_pending() {
            return;
        }
        let Some(game) = data::latest().filter(|g| g.overlay) else { return };
        if !(game.screen_ok || over_modules) {
            return;
        }
        let mut st = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let columns = self.columns(host, &mut st, &game, &general);
        let x_pos = if general.animations { X_POS.load(Ordering::Relaxed) } else { 0 };
        let size = draw.size();
        // The debug screen's scale (`debugGuiScale` 0: half the automatic scale) under the GUI's.
        let gui_scale = host.gui_scale().unwrap_or(1).max(1);
        let (mut scale, mut width) = (1.0f32, size[0]);
        let _ = (&mut scale, &mut width);
        let font_scale = general.font_scale as f32;
        let width = (width / font_scale) as i32;

        let mut ops = vec![GuiDraw::Push(vec![PoseOp::Scale(scale * font_scale, scale * font_scale)])];
        for (lines, left_side) in columns.iter().zip([true, false]) {
            let placed: Vec<_> = lines
                .iter()
                .enumerate()
                .filter_map(|(i, line)| {
                    let text = line.string();
                    if text.is_empty() {
                        return None;
                    }
                    let w = draw.text_width(&text).round() as i32;
                    let x = if left_side { 2 - x_pos } else { width - 2 - w + x_pos };
                    Some((line.to_text(), x, 2 + LINE_HEIGHT * i as i32, w))
                })
                .collect();
            for (_, x, y, w) in &placed {
                ops.push(GuiDraw::Fill {
                    x0: x - 1,
                    y0: y - 1,
                    x1: x + w + 1,
                    y1: y + LINE_HEIGHT - 1,
                    color: general.background_color as u32,
                });
            }
            for (text, x, y, _) in placed {
                ops.push(GuiDraw::Text { text, x, y, color: TEXT_COLOR, shadow: general.shadow_text });
            }
        }
        ops.push(GuiDraw::Pop);
        let _ = draw.gui_paint(&ops);
    }
}

#[mod_api::horizon_mod]
impl Hooks for BetterF3 {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        // The one setting that gives the Mods page entry its Config button, which opens the screen.
        if let Err(e) = r.register_setting(SettingSpec::toggle("config_screen", "config.betterf3.title", true)) {
            eprintln!("[betterf3] {e}");
        }
    }

    /// `DebugMixin.BETTERF3_RESOURCE`: an entry with no lines of its own.
    fn register_debug_entries(&self, _context: &RegistrationContext, event: &mut RegisterDebugEntriesEvent<'_>) {
        event.entries.push(DebugEntry { id: "betterf3:betterf3".into(), group: DebugGroup::Renderer });
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        let mut st = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let in_world = host.local_player().is_some();
        // `DebugOptionMixin`: the automatic F3, each time the debug screen is made anew.
        if in_world && !st.in_world {
            let g = config::general();
            if g.auto_f3 && !g.disable_mod {
                requests::auto_f3(g.always_tps, g.always_ping);
            }
        }
        st.in_world = in_world;
        st.brand = host.client_session().client_server_brand().unwrap_or_default();
        // `CoordsModule`: the root vehicle's move since the last change, zero once it has stood
        // still for more than a tick.
        let Some(cam) = host.camera_entity() else {
            st.prev_pos = None;
            st.velocity = [0.0; 3];
            return;
        };
        let target = cam.root_vehicle(&*host).unwrap_or(cam);
        let Some(pos) = target.position(&*host) else { return };
        let time = host.client_session().client_level().and_then(|l| l.game_time(&*host)).unwrap_or(0);
        match st.prev_pos {
            Some(prev) if prev != pos => {
                st.velocity = [prev[0] - pos[0], prev[1] - pos[1], prev[2] - pos[2]];
                st.position_update_time = time;
            }
            Some(_) if time - st.position_update_time > 1 => st.velocity = [0.0; 3],
            None => st.velocity = [0.0; 3],
            _ => {}
        }
        st.prev_pos = Some(pos);
    }

    /// `BossbarMixin` and `ScoreboardMixin`.
    fn gui_layer_pre(&self, _host: &dyn ClientHost, event: &mut GuiLayerPreEvent<'_>) -> Flow {
        let hide = match event.layer {
            "minecraft:boss_overlay" => config::general().hide_bossbar,
            "minecraft:scoreboard_sidebar" => config::general().hide_sidebar,
            _ => false,
        };
        if hide && takes_over() && data::overlay_open() { Flow::Cancel } else { Flow::Continue }
    }

    /// `FabricDebugMixin.drawText` and `DebugRenderer`.
    fn gui_render_post(&self, host: &dyn ClientHost, event: &mut GuiRenderPostEvent<'_>) {
        // `renderAnimation`, once a frame while the overlay shows.
        let general = config::general();
        if !general.disable_mod && data::overlay_open() && !requests::close_pending() {
            let mut st = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let now = host.millis();
            if general.animations && now.saturating_sub(st.last_animation) >= 10 {
                animate(general.animation_speed);
                st.last_animation = now;
            }
        }
        if !event.gui_hidden && !screens::shows_lines() {
            self.draw(host, event.batch, false);
        }
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
        screens::render(host, event.draw, event.screen.mouse);
        // The debug screen is over the module lists (`newText`).
        if screens::shows_lines() {
            self.draw(host, event.draw, true);
        }
    }

    fn screen_mouse_button_pressed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        flow(screens::mouse_clicked(host, &cloth::host::mouse(e.screen.mouse, e.button, e.modifiers)))
    }

    fn screen_mouse_button_released_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
        flow(screens::mouse_released(host, &cloth::host::mouse(e.screen.mouse, e.button, e.modifiers)))
    }

    fn screen_mouse_dragged_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseDraggedPreEvent<'_>) -> Flow {
        flow(screens::mouse_dragged(host, &cloth::host::mouse(e.screen.mouse, e.button, e.modifiers)))
    }

    fn screen_mouse_scrolled_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> Flow {
        let ([x, y], [_, dy]) = (e.screen.mouse, e.scroll);
        flow(screens::mouse_scrolled(host, x.into(), y.into(), dy.into()))
    }

    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> Flow {
        flow(screens::key_pressed(host, e.key, e.modifiers))
    }

    fn screen_key_released_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenKeyReleasedPreEvent<'_>) -> Flow {
        flow(screens::key_released(host, e.key))
    }

    fn screen_char_typed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> Flow {
        flow(screens::char_typed(host, e.c))
    }

    fn screen_closing(&self, _host: &dyn ClientHost, _event: &mut mod_api::ScreenClosingEvent<'_>) {
        screens::closed();
    }

    fn render_frame_post(&self, host: &mut dyn ClientHost, _event: &mut mod_api::RenderFramePostEvent) {
        screens::apply(host);
    }
}

fn flow(taken: bool) -> Flow {
    if taken { Flow::Cancel } else { Flow::Continue }
}
