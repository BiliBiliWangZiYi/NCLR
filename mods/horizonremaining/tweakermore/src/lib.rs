// TweakerMore 3.34.0 (Fallen_Breath, LGPL-3.0) for Horizon: all its options and keybinds in
// MaLiLib's config screen over config/tweakermore.json. HANDOVER.md says what acts.
mod auto_container;
mod barrier;
/// Used by the mixins.
pub mod flags;
mod hints;
mod mirror;
mod info_view;
pub mod link;
mod local_civil;
#[allow(dead_code)]
mod malilib;
#[rustfmt::skip]
mod options;
/// Used by the mixins.
pub mod pistorder;
/// Used by the mixins, with Litematica.
pub mod schematic;
mod screen;
pub mod stash;
pub mod syncer;
mod tweaks;

use std::sync::Mutex;
use std::time::Instant;

use mod_api::{self, ClientHost, ClientTickPostEvent, Flow, GuiDraw, GuiRenderPostEvent, Hooks, InputKeyEvent, KeyAction, Text};

use malilib::config::ConfigFile;
use malilib::gui::{ConfigScreen, used as gui_used};
use malilib::hotkeys;
use malilib::options::{Keys, Kind, Opt};
use options::OPTIONS;

const CONFIG: &str = "config/tweakermore.json";
const ID: &str = "tweakermore";

/// The keys down, for the emote wheel's mixin.
static PRESSED: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn hotkey_options() -> impl Iterator<Item = &'static Opt> {
    OPTIONS.iter().filter(|o| o.has_hotkey())
}

/// Whether `name` ends one of the mod's hotkeys (MaLiLib's `cancel`).
pub fn takes_key(name: &str) -> bool {
    let pressed = PRESSED.lock().unwrap_or_else(|e| e.into_inner()).clone();
    malilib::options::takes(hotkey_options(), &ConfigFile::load(CONFIG), &pressed, &hotkeys::key_name(name))
}

#[derive(Default)]
struct State {
    config: Option<ConfigFile>,
    /// `malilib.json`, read only.
    malilib: Option<ConfigFile>,
    keys: Keys,
    message: Option<(String, Instant)>,
    screen: Option<ConfigScreen>,
    want_open: bool,
    /// The opening key's own character is not typed into the screen.
    swallow_chars: bool,
    screen_before: bool,
    random: u64,
    containers: auto_container::Watch,
    /// The config's revision `flags` holds.
    taken: Option<u64>,
}

impl State {
    fn load(&mut self) {
        if self.config.is_none() {
            self.config = Some(ConfigFile::load(CONFIG));
            self.malilib = Some(ConfigFile::load("config/malilib.json"));
        }
    }

    fn input(&mut self, name: String, down: bool) {
        self.load();
        let screen_open = self.screen_before || self.screen.is_some();
        let Some(config) = &self.config else { return };
        let fired = self.keys.input(config, hotkey_options(), name, down, screen_open);
        *PRESSED.lock().unwrap_or_else(|e| e.into_inner()) = self.keys.pressed.clone();
        let held = hotkey_options().filter(|o| matches!(o.kind, Kind::Hotkey { .. })).filter(|o| {
            let keys = o.keys(config);
            !keys.is_empty() && self.keys.held(keys) && (!o.has_switch() || o.bool(config))
        });
        flags::set_held(held.map(|o| o.name).collect());
        for o in fired {
            self.fire(o);
        }
    }

    fn fire(&mut self, o: &'static Opt) {
        let Some(config) = &mut self.config else { return };
        gui_used(o, config);
        if matches!(o.kind, Kind::Hotkey { .. }) && o.has_switch() && !o.bool(config) {
            return;
        }
        if ["refreshInventory", "copyItemDataToClipBoard", "copySignTextToClipBoard", "windowSizeApply"].contains(&o.name) {
            flags::act(o.name);
        } else if o.name == "pistorderClearDisplay" {
            pistorder::clear();
        } else if o.name == "openTweakerMoreConfigGui" {
            self.want_open = self.screen.is_none();
        } else if let Kind::Nested { .. } = o.kind {
            let on = !o.bool(config);
            o.set_bool(config, on);
            let state = if on { "\u{a7}aON\u{a7}r" } else { "\u{a7}cOFF\u{a7}r" };
            self.message = Some((format!("Toggled {} {state}", o.pretty), Instant::now()));
            config.save_if_dirty();
        }
    }

    fn on_screen(&mut self, host: &dyn ClientHost, f: impl FnOnce(&mut ConfigScreen, &mut ConfigFile)) -> Flow {
        if host.mod_screen() != Some(ID) {
            return Flow::Continue;
        }
        let (Some(screen), Some(config)) = (&mut self.screen, &mut self.config) else { return Flow::Continue };
        f(screen, config);
        screen::save_setting(screen, config);
        if let Some(o) = screen.triggered.take() {
            self.fire(o);
        }
        Flow::Cancel
    }

    fn close_screen(&mut self) {
        if let (Some(mut screen), Some(config)) = (self.screen.take(), &mut self.config) {
            screen.on_close(config);
        }
    }

    /// Opens the screen with the state unlocked: the host calls our screen hooks back.
    fn open(state: &Mutex<State>, host: &mut dyn ClientHost, swallow: bool) {
        let want = std::mem::take(&mut state.lock().unwrap().want_open);
        if want && host.mod_screen_open(ID) {
            let mut st = state.lock().unwrap();
            st.load();
            let open = st.config.as_ref().map(|c| screen::open(host, c));
            st.screen = open;
            st.swallow_chars = swallow;
        }
    }
}

#[derive(Default)]
struct TweakerMore {
    state: Mutex<State>,
}

/// Whether this frame's world labels are drawn.
static LABELS_DRAWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn draw_labels(host: &dyn ClientHost, draw: &mut dyn mod_api::DrawContext) {
    let mut ops: Vec<GuiDraw> = Vec::new();
    info_view::draw(host, draw.size(), &|t| draw.text_width(t), &mut ops);
    if !ops.is_empty() {
        let _ = draw.gui_paint(&ops);
    }
}

#[mod_api::horizon_mod]
impl Hooks for TweakerMore {
    fn register(&self, r: &mut dyn mod_api::Registrar, _cx: &mod_api::RegistrationContext) {
        barrier::register(r);
        tweaks::register(r);
        hints::register(r);
        mirror::register(r);
    }

    fn input_key(&self, host: &mut dyn ClientHost, event: &mut InputKeyEvent<'_>) {
        let down = match event.action {
            KeyAction::Press => true,
            KeyAction::Release => false,
            _ => return,
        };
        self.state.lock().unwrap().input(hotkeys::key_name(event.key), down);
        State::open(&self.state, host, true);
    }

    fn mouse_button_pre(&self, host: &mut dyn ClientHost, event: &mut mod_api::MouseButtonPreEvent) -> Flow {
        let name = match event.button {
            0 => "MOUSE_LEFT".to_string(),
            1 => "MOUSE_RIGHT".to_string(),
            2 => "MOUSE_MIDDLE".to_string(),
            b => hotkeys::java_name(&format!("MOUSE_{}", b + 1)),
        };
        self.state.lock().unwrap().input(name, event.pressed);
        State::open(&self.state, host, false);
        Flow::Continue
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        tweaks::tick();
        let mut st = self.state.lock().unwrap();
        st.load();
        st.screen_before = host.current_screen().is_some();
        if st.screen.as_ref().is_some_and(|s| s.closed) {
            st.close_screen();
            drop(st);
            host.mod_screen_close(ID);
            st = self.state.lock().unwrap();
        }
        let mut close = false;
        let state = &mut *st;
        if let Some(c) = state.config.as_ref()
            && state.taken != Some(c.revision)
        {
            if state.taken.is_none() {
                flags::act("windowSizePinned");
            }
            state.taken = Some(c.revision);
            flags::refresh(c);
        }
        if let Some(text) = flags::take_messages().pop() {
            state.message = Some((text, Instant::now()));
        }
        if state.config.as_ref().is_some_and(|c| info_view::flag(c, "barrierParticleAlwaysVisible")) && !host.is_paused() {
            barrier::tick(host, &mut state.random);
        }
        if let Some(c) = state.config.as_ref() {
            let keys = OPTIONS.iter().find(|o| o.name == "infoViewRenderingKey").map_or("", |o| o.keys(c));
            info_view::tick(host, c, !keys.is_empty() && state.keys.held(keys));
            close = auto_container::tick(host, c, &mut state.containers);
        }
        drop(st);
        schematic::tick(host);
        link::tick(host);
        if close {
            host.close_screen();
        }
    }

    fn server_tick(&self, host: &mut dyn mod_api::ServerHost, _event: &mut mod_api::ServerTickEvent<'_>) {
        info_view::server_tick(host);
    }

    /// The world labels go under the HUD and any screen, so before the frame's first layer.
    fn gui_layer_pre(&self, host: &dyn ClientHost, event: &mut mod_api::GuiLayerPreEvent<'_>) -> Flow {
        if !LABELS_DRAWN.swap(true, std::sync::atomic::Ordering::Relaxed) && host.local_player().is_some() {
            draw_labels(host, event.draw);
        }
        Flow::Continue
    }

    fn gui_render_post(&self, host: &dyn ClientHost, event: &mut GuiRenderPostEvent<'_>) {
        let labels = LABELS_DRAWN.swap(false, std::sync::atomic::Ordering::Relaxed);
        let st = self.state.lock().unwrap();
        if host.local_player().is_none() {
            return;
        }
        let draw = &mut *event.batch;
        // Under F1 no layer is drawn.
        if !labels && host.current_screen().is_none() {
            draw_labels(host, draw);
        }
        let size = draw.size();
        let mut ops: Vec<GuiDraw> = Vec::new();
        if let Some(c) = st.config.as_ref()
            && !event.gui_hidden
        {
            auto_container::hint(c, size, &|t| draw.text_width(t), &mut ops);
        }
        let ticks = st.malilib.as_ref().map_or(60, |m| m.int("Generic", "actionbarHudTicks", 60));
        if let Some((message, at)) = &st.message
            && !event.gui_hidden
            && at.elapsed().as_millis() < ticks as u128 * 50
        {
            let w = draw.text_width(message).round() as i32;
            let text = Text::literal(message.clone());
            ops.push(GuiDraw::Text { text, x: (size[0] as i32 - w) / 2, y: size[1] as i32 - 72, color: 0xffff_ffff, shadow: true });
        }
        if !ops.is_empty() {
            let _ = draw.gui_paint(&ops);
        }
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
        tweaks::tooltip_hidden(host);
        let mut st = self.state.lock().unwrap();
        st.swallow_chars = false;
        let mouse = event.screen.mouse;
        st.on_screen(host, |s, c| s.render(host, event.draw, mouse, c));
    }

    fn screen_mouse_button_pressed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        let m = screen::mouse(e.screen.mouse, e.button, e.modifiers);
        self.state.lock().unwrap().on_screen(host, |s, c| s.mouse_clicked(host, c, &m))
    }

    fn screen_mouse_button_released_pre(&self, host: &dyn ClientHost, _e: &mut mod_api::ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
        self.state.lock().unwrap().on_screen(host, |s, _| s.mouse_released())
    }

    fn screen_mouse_dragged_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseDraggedPreEvent<'_>) -> Flow {
        let m = screen::mouse(e.screen.mouse, e.button, e.modifiers);
        self.state.lock().unwrap().on_screen(host, |s, c| s.mouse_dragged(host, c, &m))
    }

    fn screen_mouse_scrolled_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> Flow {
        let [_, vertical] = e.scroll;
        self.state.lock().unwrap().on_screen(host, |s, c| s.mouse_scrolled(host, c, vertical as f64))
    }

    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> Flow {
        self.state.lock().unwrap().on_screen(host, |s, c| s.key_pressed(host, c, e.key, e.modifiers))
    }

    fn screen_char_typed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> Flow {
        let mut st = self.state.lock().unwrap();
        if st.swallow_chars && host.mod_screen() == Some(ID) {
            return Flow::Cancel;
        }
        st.on_screen(host, |s, c| s.char_typed(host, c, e.c))
    }

    // NCLR ABI 1 does not expose a client damage notification hook.
    #[cfg(any())]
    fn client_living_hurt(&self, host: &mut dyn ClientHost, event: &mut mod_api::ClientLivingHurtEvent) {
        if flags::on("safeAfk") && host.local_player().is_some_and(|p| p.entity() == event.entity) {
            flags::HURT.record();
        }
    }

    fn compute_fov(&self, _host: &dyn ClientHost, event: &mut mod_api::ComputeFovEvent) {
        tweaks::fov(event);
    }

    fn sky_environment(&self, _host: &dyn ClientHost, event: &mut mod_api::SkyEnvironmentEvent) {
        tweaks::sky(event);
    }

    fn hurt_camera(&self, _host: &dyn ClientHost, event: &mut mod_api::HurtCameraEvent) -> Flow {
        tweaks::hurt(event)
    }

    fn play_sound(&self, _cx: &dyn mod_api::LoopContext, event: &mut mod_api::PlaySoundEvent<'_>) {
        tweaks::sound(event);
    }

    fn register_client_commands(&self, _: &mut dyn ClientHost, event: &mut mod_api::RegisterClientCommandsEvent<'_>) {
        if flags::on("spectatorTeleportCommand") {
            let prefix = flags::string("spectatorTeleportCommandPrefix");
            event.commands.push(mod_api::Command::new(&format!("{prefix} <target:entity>")));
        }
        if flags::on("freecamTeleportCommand") {
            let prefix = flags::string("freecamTeleportCommandPrefix");
            event.commands.push(mod_api::Command::new(&format!("{prefix} <location:vec3>")));
            event.commands.push(mod_api::Command::new(&format!("{prefix} <target:entity>")));
        }
    }

    fn render_name_tag(&self, host: &dyn ClientHost, event: &mut mod_api::RenderNameTagEvent<'_>) {
        tweaks::name_tag(host, event);
    }

    fn render_tooltip_pre(&self, host: &dyn ClientHost, event: &mut mod_api::RenderTooltipPreEvent<'_>) -> Flow {
        tweaks::tooltip(host, event)
    }

    fn window_resize(&self, _host: &mut dyn ClientHost, _event: &mut mod_api::WindowResizeEvent) {
        flags::act("windowSizePinned");
    }

    fn client_particle_added(&self, _cx: &dyn mod_api::LoopContext, event: &mut mod_api::ClientParticleAddedEvent<'_>) -> Flow {
        tweaks::particle(event)
    }

    fn screen_closing(&self, _host: &dyn ClientHost, _event: &mut mod_api::ScreenClosingEvent<'_>) {
        self.state.lock().unwrap().close_screen();
        tweaks::tooltip_reset();
    }
}
