//! FPV Freecam 0.5.263 by Kieran Beals, ported to Horizon from its Java source
//! (https://git.kieranbeals.com/kieran/fpv-freecam, MPL-2.0).

pub mod binding;
pub mod config;
pub mod flight;
pub mod gui;
pub mod input;
pub mod sim;
#[cfg(test)]
mod tests;

use mod_api::{
    CameraDetachedEvent, CameraPoseEvent, CameraRollEvent, ClientHost, ClientPlayerLoggingOutEvent, ClientTickPostEvent,
    DebugEntry, DebugGroup, Flow, GuiLayer, GuiLayerDrawEvent, GuiLayerPlacement,
    MovementInputEvent, RegisterDebugEntriesEvent, RegisterGuiLayersEvent, Registrar, RegistrationContext,
    RenderFramePostEvent, RenderHandEvent, ScreenRenderPostEvent,
};

pub const MOD_ID: &str = "fpvfreecam";
const STICKS: &str = "fpvfreecam:sticks";
pub const DEBUG_ENTRY: &str = "fpvfreecam:fpv_freecam";

fn mouse(at: [f32; 2], button: i32, modifiers: u32) -> yacl::gfx::MouseEvent {
    yacl::gfx::MouseEvent { x: at[0] as f64, y: at[1] as f64, button: button.max(0) as u32, modifiers }
}

#[derive(Default)]
struct FpvFreecam;

#[mod_api::horizon_mod]
impl mod_api::Hooks for FpvFreecam {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        drop(flight::get());
        gui::register(r);
    }

    // `CameraMixin`.
    fn camera_pose(&self, _: &dyn ClientHost, event: &mut CameraPoseEvent<'_>) {
        if let Some((position, angles)) = flight::camera() {
            *event.position = position;
            event.yaw = angles.yaw;
            event.pitch = angles.pitch;
        }
    }

    fn camera_roll(&self, _: &dyn ClientHost, event: &mut CameraRollEvent) {
        if let Some((_, angles)) = flight::camera() {
            event.roll = angles.roll;
        }
    }

    fn camera_detached(&self, _: &dyn ClientHost, _: &mut CameraDetachedEvent) -> Option<bool> {
        flight::camera().map(|_| true)
    }

    // `FirstPersonHands263Mixin`.
    fn render_hand(&self, _: &dyn ClientHost, _: &mut RenderHandEvent<'_, '_>) -> Flow {
        if flight::get().state.active { Flow::Cancel } else { Flow::Continue }
    }

    // `KeyboardInputMixin`.
    fn movement_input(&self, host: &dyn ClientHost, e: &mut MovementInputEvent) {
        if flight::get().state.active && host.current_screen().is_none() {
            (e.forward, e.strafe) = (0.0, 0.0);
            (e.jump, e.sneak, e.sprint) = (false, false, false);
            (e.forward_key, e.backward_key, e.left_key, e.right_key) = (false, false, false, false);
        }
    }

    // `GuiMixin`.
    fn register_gui_layers(&self, _: &RegistrationContext, event: &mut RegisterGuiLayersEvent<'_>) {
        event.layers.push(GuiLayer {
            id: STICKS.to_owned(),
            placement: GuiLayerPlacement::Above("minecraft:overlay_message".to_owned()),
        });
    }

    fn gui_layer_draw(&self, _: &dyn ClientHost, event: &mut GuiLayerDrawEvent<'_>) {
        if event.layer == STICKS {
            if let Some(snapshot) = flight::snapshot() {
                gui::sticks(event.draw, &snapshot);
            }
        }
    }

    // `FpvFlightDebugEntry`: a text entry of the F3 options. Its lines join no group, which the hook
    // for them can't say, so src/mixins/debug_lines.rs adds them.
    fn register_debug_entries(&self, _: &RegistrationContext, event: &mut RegisterDebugEntriesEvent<'_>) {
        event.entries.push(DebugEntry { id: DEBUG_ENTRY.to_owned(), group: DebugGroup::Position });
    }

    fn client_player_logging_out(&self, _: &mut dyn ClientHost, _: &mut ClientPlayerLoggingOutEvent) {
        flight::get().deactivate();
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        // `DroneFlightController.tick`.
        if host.local_player().is_none() && flight::get().state.active {
            flight::get().deactivate();
        }
        gui::tick(host);
    }

    fn render_frame_post(&self, host: &mut dyn ClientHost, _: &mut RenderFramePostEvent) {
        gui::frame(host);
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        gui::render(host, event);
    }

    fn screen_mouse_button_pressed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        gui::input(host, |s| s.mouse_clicked(host, &mouse(e.screen.mouse, e.button, e.modifiers)))
    }

    fn screen_mouse_button_released_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
        gui::input(host, |s| s.mouse_released(host, &mouse(e.screen.mouse, e.button, e.modifiers)))
    }

    fn screen_mouse_dragged_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseDraggedPreEvent<'_>) -> Flow {
        gui::input(host, |s| s.mouse_dragged(host, &mouse(e.screen.mouse, e.button, e.modifiers)))
    }

    fn screen_mouse_scrolled_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> Flow {
        let ([x, y], [horizontal, vertical]) = (e.screen.mouse, e.scroll);
        gui::input(host, |s| s.mouse_scrolled(host, x as f64, y as f64, horizontal as f64, vertical as f64))
    }

    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> Flow {
        gui::key(host, e.key, e.modifiers)
    }

    fn screen_char_typed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> Flow {
        gui::input(host, |s| s.char_typed(host, e.c))
    }
}
