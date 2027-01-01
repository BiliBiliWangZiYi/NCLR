mod camera;
pub mod caves;
mod clicker;
mod clipboard;
mod food;
mod hud;
mod inventory;
mod map_writer;
mod maps;
mod menu;
mod modules;
mod preview;
mod settings;
mod zoom;

use camera::Camera;
use clicker::Button;
pub use maps::{map_rotation, scan_caves};
use mod_api::{item::item_stack::ItemStack, *};
use modules::*;
use std::{
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};

static SESSION_LIGHT: AtomicBool = AtomicBool::new(false);

pub fn session_light() -> bool {
    SESSION_LIGHT.load(Ordering::Relaxed)
}

pub fn anti_pause() -> bool {
    on(AntiPause)
}

fn next_click() -> Option<Button> {
    let mut session = data();
    if !session.prefs.on(AutoClick) {
        return None;
    }
    let settings = session.prefs.clicks;
    session.clicker.tick(Instant::now(), settings)
}

pub fn menu_clicks() -> [bool; 2] {
    let button = next_click();
    [button == Some(Button::Left), button == Some(Button::Right)]
}

pub fn zoom_fov(degrees: f32) -> f32 {
    data().lens.fov(Instant::now(), degrees)
}

#[derive(Default)]
struct ClientState {
    hovered_stack: Option<ItemStack>,
    locked_stack: Option<ItemStack>,
    freecam_enabled: bool,
    speed_step: i32,
    camera: Option<(Camera, Instant)>,
}

#[derive(Default)]
struct Mod;

static STATE: std::sync::LazyLock<Mutex<ClientState>> = std::sync::LazyLock::new(Default::default);

// Even an empty MovementInput hook breaks double tap sprint
// Only grab movement in freecam
pub fn capture_motion([left, forward]: [f32; 2], jump: bool, sneak: bool, sprint: bool) -> bool {
    let mut state = Mod.state();
    if !state.freecam_enabled {
        return false;
    }
    if let Some((camera, _)) = &mut state.camera {
        camera.input = [
            left as f64,
            (jump as i8 - sneak as i8) as f64,
            forward as f64,
        ];
        camera.fast = sprint;
    }
    true
}

fn cancel_if(blocked: bool) -> Flow {
    if blocked {
        Flow::Cancel
    } else {
        Flow::Continue
    }
}

impl Mod {
    fn release_preview(&self, host: &dyn ClientHost, key: &str) -> bool {
        if self.state().locked_stack.is_some()
            && host
                .mod_key(ID, Shulkers.id())
                .is_some_and(|(binding, _)| binding == key)
        {
            self.state().locked_stack = None;
            return true;
        }
        false
    }

    fn state(&self) -> std::sync::MutexGuard<'_, ClientState> {
        STATE.lock().unwrap_or_else(|error| error.into_inner())
    }
}
#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn client_click_input(
        &self,
        _: &mut dyn ClientHost,
        event: &mut ClientClickInputEvent,
    ) -> Option<ClickInput> {
        // Horizon only takes clicks on the first call each tick
        if event.held_repeat {
            return None;
        }
        let mut input = event.vanilla;
        match next_click()? {
            Button::Left => input.attack_clicks = input.attack_clicks.max(1),
            Button::Right => input.use_clicks = input.use_clicks.max(1),
        }
        Some(input)
    }

    fn register(&self, registrar: &mut dyn Registrar, _: &RegistrationContext) {
        modules::register(registrar);
        registrar.item_part_tag("minecraft:shulker_boxes", Preview);
    }

    fn client_tick_pre(&self, host: &mut dyn ClientHost, _: &mut ClientTickPreEvent) {
        data().clicker.scheduled = None;
        modules::tick(host);
        maps::tick(host);
    }

    fn container_mouse_input_pre(
        &self,
        _: &mut dyn ClientHost,
        _: &mut ContainerMouseInputPreEvent,
    ) -> Flow {
        cancel_if(self.state().locked_stack.is_some())
    }

    fn compute_fov(&self, _: &dyn ClientHost, event: &mut ComputeFovEvent) {
        let freecam = self.state().freecam_enabled;
        let session = data();
        if freecam && session.prefs.fov > 0. {
            event.degrees = session.prefs.fov;
        }
    }

    fn hurt_camera(&self, _: &dyn ClientHost, _: &mut HurtCameraEvent) -> Flow {
        cancel_if(on(Tilt))
    }

    fn gui_layer_pre(&self, _: &dyn ClientHost, _: &mut GuiLayerPreEvent<'_>) -> Flow {
        cancel_if(hidden(0))
    }

    fn client_particle_added(
        &self,
        _: &dyn LoopContext,
        _: &mut ClientParticleAddedEvent<'_>,
    ) -> Flow {
        cancel_if(hidden(2))
    }

    fn render_name_tag(&self, _: &dyn ClientHost, event: &mut RenderNameTagEvent<'_>) {
        if hidden(3) {
            event.visible = false;
        }
    }

    fn gui_render_post(&self, host: &dyn ClientHost, event: &mut GuiRenderPostEvent<'_>) {
        hud::draw(host, event);
        if !event.gui_hidden
            && host.playing()
            && on(MiniMap)
            && !hidden(0)
            && host.native_corner_shown(Corner::TopLeft)
        {
            maps::draw(host, event.batch, None);
        }
    }

    fn render_level_stage(&self, host: &dyn ClientHost, event: &mut RenderLevelStageEvent<'_>) {
        hud::world(host, event);
    }

    fn client_chat_received(
        &self,
        host: &mut dyn ClientHost,
        event: &mut ClientChatReceivedEvent<'_>,
    ) -> Flow {
        if !event.overlay && on(Chat) {
            let seconds = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            let mut prefix = Text::literal(format!(
                "[{:02}:{:02} UTC] ",
                seconds / 3600 % 24,
                seconds / 60 % 60
            ));
            prefix.style.color = Some("#AAAAAA".into());
            if let Ok(text) = host.text_string(event.message) {
                let mut session = data();
                session.history.push(text);
                if session.history.len() > 200 {
                    session.history.remove(0);
                }
            }
            *event.message = Text::literal("")
                .append(prefix)
                .append(event.message.clone());
        }
        Flow::Continue
    }

    fn screenshot(&self, _: &mut dyn ClientHost, event: &mut ScreenshotEvent<'_>) -> Flow {
        if on(Copy) {
            clipboard::copy(
                event.image.width,
                event.image.height,
                event.image.rgba.clone(),
            );
        }
        Flow::Continue
    }

    fn mouse_scrolling(&self, host: &mut dyn ClientHost, event: &mut MouseScrollingEvent) -> Flow {
        if data().lens.scroll(Instant::now(), event.accumulated[1]) {
            return Flow::Cancel;
        }
        let mut state = self.state();
        if !state.freecam_enabled {
            return Flow::Continue;
        }
        let steps = event.accumulated[1];
        if steps != 0
            && let Some((camera, _)) = &mut state.camera
        {
            camera.scroll(steps);
            let speed = camera.speed();
            state.speed_step = camera.speed_step;
            drop(state);
            let _ = host.show_action_bar(Text::literal(format!("Freecam  {speed:.2} blocks/s")));
        }
        Flow::Cancel
    }

    fn client_disconnecting(&self, host: &dyn ClientHost, _: &mut ClientDisconnectingEvent) {
        modules::save(host);
        maps::disconnect(host);
        modules::reset();
        SESSION_LIGHT.store(false, Ordering::Relaxed);
        *self.state() = ClientState::default();
    }

    fn camera_pose(&self, host: &dyn ClientHost, event: &mut CameraPoseEvent<'_>) {
        let playing = host.playing();
        let mut state = self.state();
        if !state.freecam_enabled {
            return;
        }
        let now = Instant::now();
        let speed_step = state.speed_step;
        let (camera, last) = state.camera.get_or_insert_with(|| {
            (
                Camera {
                    speed_step,
                    position: *event.position,
                    yaw: event.yaw,
                    pitch: event.pitch,
                    ..Camera::default()
                },
                now,
            )
        });
        if playing {
            let dt = now.duration_since(*last).as_secs_f64();
            if on(Smooth) {
                camera.glide(dt);
            } else {
                camera.advance(dt);
            }
        } else {
            camera.input = [0.; 3];
            camera.velocity = [0.; 3];
        }
        *last = now;
        *event.position = camera.position;
        event.yaw = camera.yaw;
        event.pitch = camera.pitch;
    }

    fn player_turn(&self, _: &dyn ClientHost, event: &mut PlayerTurnEvent) -> Flow {
        let ratio = data().lens.sensitivity(Instant::now());
        event.xo *= ratio;
        event.yo *= ratio;
        let mut state = self.state();
        if !state.freecam_enabled {
            return Flow::Continue;
        }
        if let Some((camera, _)) = &mut state.camera {
            camera.turn(event.xo, event.yo);
        }
        Flow::Cancel
    }

    fn camera_detached(&self, _: &dyn ClientHost, _: &mut CameraDetachedEvent) -> Option<bool> {
        self.state().freecam_enabled.then_some(true)
    }

    fn render_hand(&self, _: &dyn ClientHost, _: &mut RenderHandEvent<'_, '_>) -> Flow {
        cancel_if(self.state().freecam_enabled || hidden(1))
    }

    fn interaction_key_mapping_triggered(
        &self,
        _: &mut dyn ClientHost,
        event: &mut InteractionKeyMappingTriggeredEvent,
    ) -> Flow {
        if !self.state().freecam_enabled {
            return Flow::Continue;
        }
        // Freecam still ignores manual clicks between scheduled presses
        let scheduled = matches!(
            (event.key, data().clicker.scheduled),
            (InteractionKey::Attack, Some(Button::Left))
                | (InteractionKey::Use, Some(Button::Right))
        );
        if scheduled && event.attempt == InteractionAttempt::Press {
            Flow::Continue
        } else {
            Flow::Cancel
        }
    }

    fn gui_layer_post(&self, host: &dyn ClientHost, event: &mut GuiLayerPostEvent<'_>) {
        if on(Food) && !hidden(0) {
            food::hud(host, event);
        }
    }

    fn item_tooltip(&self, host: &dyn ClientHost, event: &mut ItemTooltipEvent<'_>) {
        if on(Food) {
            food::tooltip(host, event);
        }
    }

    fn render_tooltip_gather_components(
        &self,
        host: &dyn ClientHost,
        event: &mut RenderTooltipGatherComponentsEvent<'_>,
    ) -> Flow {
        if self.state().locked_stack.is_some() || data().inventory_query.is_some() {
            return Flow::Cancel;
        }
        if on(Shulkers) && preview::shulker(host, event.stack) {
            let mut first = true;
            event.elements.retain(|v| match v {
                TooltipElement::Text(..) => std::mem::take(&mut first),
                _ => true,
            });
            self.state().hovered_stack = Some(event.stack.clone());
        }
        Flow::Continue
    }

    fn screen_render_pre(&self, host: &dyn ClientHost, _: &mut ScreenRenderPreEvent<'_>) -> Flow {
        if host.mod_screen() == Some(ID) && on(Blur) {
            host.apply_screen_blur();
        }
        self.state().hovered_stack = None;
        Flow::Continue
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        if host.mod_screen() == Some(ID) {
            if maps::open() {
                maps::draw(host, event.draw, Some(event.screen.mouse));
            } else {
                menu::draw(host, event);
            }
            return;
        }
        inventory::search(host, event);
        let locked_stack = self.state().locked_stack.clone();
        if let Some(stack) = locked_stack {
            preview::panel(host, event, &stack);
        }
    }

    fn screen_closing(&self, _: &dyn ClientHost, _: &mut ScreenClosingEvent<'_>) {
        maps::close();
        let mut state = self.state();
        state.locked_stack = None;
        state.hovered_stack = None;
        drop(state);
        let mut session = data();
        session.ui = menu::Ui::default();
        session.inventory_query = None;
    }

    fn screen_key_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenKeyPressedPreEvent<'_>,
    ) -> Flow {
        if host.mod_screen() == Some(ID) {
            if maps::open() {
                if !event.repeat {
                    maps::key(host, event.key);
                }
                return Flow::Cancel;
            }
            if !event.repeat || event.key == "key.keyboard.backspace" {
                menu::key(host, event.key, event.modifiers);
            }
            return Flow::Cancel;
        }
        if self.state().locked_stack.is_none() && on(Find) && host.screen_menu().is_some() {
            let mut session = data();
            if event.key == "key.keyboard.f" && event.modifiers & 10 != 0 {
                session.inventory_query = Some(String::new());
                return Flow::Cancel;
            }
            if let Some(query) = &mut session.inventory_query {
                match event.key {
                    "key.keyboard.escape" | "key.keyboard.enter" => session.inventory_query = None,
                    "key.keyboard.backspace" => {
                        query.pop();
                    }
                    _ => {}
                }
                return Flow::Cancel;
            }
        }
        if self.state().locked_stack.is_some() {
            if event.key == "key.keyboard.escape" {
                self.state().locked_stack = None;
            }
            return Flow::Cancel;
        }
        if !event.repeat
            && on(Shulkers)
            && let Some((key, mods)) = host.mod_key(ID, Shulkers.id())
            && key == event.key
            && event.modifiers & mods.bits == mods.bits
        {
            let item = host.screen_hovered_item();
            let mut state = self.state();
            if state
                .hovered_stack
                .as_ref()
                .is_some_and(|stack| Some(stack.item()) == item)
            {
                state.locked_stack = state.hovered_stack.take();
                return Flow::Cancel;
            }
        }
        Flow::Continue
    }

    // Socket taps still send input_key when the screen misses the release
    fn input_key(&self, host: &mut dyn ClientHost, event: &mut InputKeyEvent<'_>) {
        if matches!(event.action, KeyAction::Release) {
            self.release_preview(host, event.key);
        }
    }

    fn screen_key_released_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenKeyReleasedPreEvent<'_>,
    ) -> Flow {
        cancel_if(self.release_preview(host, event.key))
    }

    fn screen_mouse_button_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        if host.mod_screen() == Some(ID) {
            if maps::open() {
                maps::press(event.screen.mouse, event.button);
                return Flow::Cancel;
            }
            menu::click(host, event.screen.mouse, event.button);
            return Flow::Cancel;
        }
        cancel_if(self.state().locked_stack.is_some())
    }

    fn screen_mouse_button_released_pre(
        &self,
        host: &dyn ClientHost,
        _: &mut ScreenMouseButtonReleasedPreEvent<'_>,
    ) -> Flow {
        if host.mod_screen() == Some(ID) {
            if maps::open() {
                maps::release();
                return Flow::Cancel;
            }
            data().ui.drag = None;
            return Flow::Cancel;
        }
        cancel_if(self.state().locked_stack.is_some())
    }

    fn screen_mouse_dragged_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseDraggedPreEvent<'_>,
    ) -> Flow {
        if host.mod_screen() == Some(ID) {
            if maps::open() {
                maps::drag(event.screen.mouse);
                return Flow::Cancel;
            }
            menu::drag(event.screen.mouse);
            return Flow::Cancel;
        }
        cancel_if(self.state().locked_stack.is_some())
    }

    fn screen_mouse_scrolled_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseScrolledPreEvent<'_>,
    ) -> Flow {
        if host.mod_screen() == Some(ID) {
            if maps::open() {
                maps::scroll(event.screen.mouse, event.scroll[1] as f64);
                return Flow::Cancel;
            }
            let mut session = data();
            session.ui.scroll = (session.ui.scroll - event.scroll[1].signum() as i32).max(0);
            return Flow::Cancel;
        }
        cancel_if(self.state().locked_stack.is_some())
    }

    fn screen_char_typed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenCharTypedPreEvent<'_>,
    ) -> Flow {
        if host.mod_screen() == Some(ID) {
            if maps::open() {
                return Flow::Cancel;
            }
            let mut session = data();
            if let Some(delay) = &mut session.ui.delay {
                if event.c.is_ascii_digit() && delay.len() < 11 {
                    delay.push(event.c);
                    session.ui.notice.clear();
                }
            } else if session.ui.typing && !event.c.is_control() && session.ui.search.len() < 32 {
                session.ui.search.push(event.c);
                session.ui.scroll = 0;
            }
            return Flow::Cancel;
        }
        if let Some(query) = &mut data().inventory_query {
            if !event.c.is_control() && event.modifiers & 10 == 0 && query.len() < 20 {
                query.push(event.c);
            }
            return Flow::Cancel;
        }
        cancel_if(self.state().locked_stack.is_some())
    }
}

struct Preview;
#[mod_api::horizon_part]
impl ItemPart for Preview {
    fn tooltip_component(
        &self,
        _: &dyn ClientHost,
        _: &mut TooltipComponentEvent<'_>,
    ) -> Option<[f32; 2]> {
        on(Shulkers).then_some([162., 54.])
    }

    fn tooltip_component_draw(
        &self,
        host: &dyn ClientHost,
        event: &mut TooltipComponentDrawEvent<'_>,
    ) {
        preview::grid(host, event.draw, event.stack, event.origin, None);
    }
}

type MapWrite = fn(&ConfigPath, &[u8]) -> bool;

static MAP_WRITE: std::sync::OnceLock<MapWrite> = std::sync::OnceLock::new();

pub fn install_map_writer(write: MapWrite) {
    let _ = MAP_WRITE.set(write);
}
