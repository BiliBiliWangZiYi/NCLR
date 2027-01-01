// Auto Bedrock Breaker (LXYan2333's Fabric-Bedrock-Miner, ItsTheLemon's fork) for Horizon, with
// MaLiLib's config screen. The game is reached through mc.rs; CHECKLIST.md says what was tested.
#[allow(dead_code, clippy::all)]
mod malilib;
mod approach;
mod area;
mod auto_miner;
mod auto_pilot;
pub mod flow;
mod inventory;
pub mod mc;
mod options;
mod path_finder;
mod placer;
mod player_mover;
mod render;
mod screen;
mod server;

use std::cell::{Cell, RefCell};

use mod_api::{self, ClientHost, Flow, Hooks, KeyAction, LogicalSide};

use malilib::gui::ConfigScreen;
use malilib::hotkeys;
use malilib::options::{Keys, Opt};
use options::{ENABLED, HOTKEYS, OPEN_CONFIG};

pub const ID: &str = "bedrock_miner";

#[derive(Default)]
struct Ui {
    keys: Keys,
    screen: Option<ConfigScreen>,
    tab: usize,
    /// Set by the hotkey, done once nothing here is borrowed (the host calls our hooks back).
    want_open: bool,
    /// The opening key's own character is not typed into the screen.
    swallow_chars: bool,
    /// Whether a screen was open at the last tick: the game acts on a key before we see it.
    screen_before: bool,
    messages: screen::Messages,
    /// Commands waiting for the tick, when the level can be read.
    commands: Vec<fn()>,
    /// The block just used with an empty hand.
    clicked: Option<mc::Pos>,
    /// The screen was closed: the config is to be saved.
    save: bool,
    /// `onConfigsChanged`: what is being mined stops.
    changed: bool,
}

thread_local! {
    static UI: RefCell<Ui> = RefCell::default();
    static SCREEN_OPEN: Cell<bool> = const { Cell::new(false) };
    static FROM_MODS_PAGE: Cell<bool> = const { Cell::new(false) };
}

fn ui<R>(f: impl FnOnce(&mut Ui) -> R) -> R {
    UI.with_borrow_mut(f)
}

/// `showGuiOrActionBarMessage` with our screen open: into its message box.
pub fn show_on_screen(message: &str) -> bool {
    let open = SCREEN_OPEN.get();
    if open {
        ui(|u| u.messages.add(message.to_string()));
    }
    open
}

/// `END_LEVEL_TICK`, called by the tick mixin with the game reachable.
pub fn tick() {
    options::load();
    // The options' callbacks run once nothing is being typed.
    if ui(|u| u.screen.as_ref().is_none_or(ConfigScreen::settled)) {
        options::changed();
    }
    if ui(|u| std::mem::take(&mut u.changed)) {
        flow::cancel_all();
    }
    if ui(|u| std::mem::take(&mut u.save)) {
        options::save();
    }
    if !mc::in_level() {
        return render::clear();
    }
    for command in ui(|u| std::mem::take(&mut u.commands)) {
        command();
    }
    if ui(|u| u.clicked.take()).is_some_and(|p| mc::state(p).block == "minecraft:bedrock") {
        let keys = |o: &'static Opt| options::with(|c| hotkeys::parse_keys(o.keys(c)).join(" + "));
        mc::action_bar(mc::tr("bedrockminer.message.bedrock_right_click_hint", &[&keys(&ENABLED), &keys(&OPEN_CONFIG)]));
    }
    if !mc::paused() {
        auto_pilot::on_tick();
        flow::on_tick();
        auto_miner::on_tick();
    }
    render::capture();
}

/// Leaving a level: everything under way stops where it is.
fn left_level() {
    auto_pilot::abandon();
    flow::cancel_all();
    auto_miner::reset();
    mc::forget_states();
    render::clear();
}

fn fire(o: &'static Opt) {
    if o.name == OPEN_CONFIG.name {
        ui(|u| u.want_open = u.screen.is_none());
        return;
    }
    // `KeyCallbackToggleBooleanConfigWithMessage`: the option's own callback speaks first.
    let on = !o.get();
    o.put(on);
    let state = if on { "\u{a7}aON\u{a7}r" } else { "\u{a7}cOFF\u{a7}r" };
    mc::action_bar(format!("Toggled {} {state}", o.pretty));
    options::save();
}

/// A key or mouse button going down or up; true when the config screen is to open.
fn input(name: String, down: bool) -> bool {
    options::load();
    let fired = ui(|u| {
        let open = u.screen_before || u.screen.is_some();
        options::with(|c| u.keys.input(c, HOTKEYS.into_iter(), name, down, open))
    });
    fired.into_iter().for_each(fire);
    ui(|u| std::mem::take(&mut u.want_open))
}

/// Whether a key pressed for `label` was taken by one of the hotkeys (their `cancel` setting).
fn cancels(label: &str) -> bool {
    ui(|u| options::with(|c| malilib::options::cancels(HOTKEYS.into_iter(), c, &u.keys.pressed, label, false)))
}

/// The same for a key by its name: Horizon's emote wheel asks no `key_mapping_pre`. A key in the
/// middle of a hotkey whose first keys are held counts too: the wheel's screen would stop the rest.
pub fn takes_key(name: &str) -> bool {
    options::load();
    let key = hotkeys::key_name(name);
    let continues = ui(|u| {
        let held = &u.keys.pressed;
        let n = held.iter().filter(|k| **k != key).count();
        n > 0 && options::with(|c| {
            HOTKEYS.into_iter().any(|o| {
                let keys = hotkeys::parse_keys(o.keys(c));
                keys.len() > n + 1 && keys[n] == key && keys[..n].iter().all(|k| held.contains(k))
            })
        })
    });
    continues || cancels(&key)
}

fn show_screen() {
    ui(|u| {
        u.screen = Some(screen::open(u.tab));
        u.swallow_chars = true;
    });
    SCREEN_OPEN.set(true);
}

fn open_screen(host: &mut dyn ClientHost) {
    if host.mod_screen_open(ID) {
        FROM_MODS_PAGE.set(false);
        show_screen();
    }
}

pub fn opened_from_mods_page() {
    options::load();
    FROM_MODS_PAGE.set(true);
    show_screen();
}

pub fn take_opened_from_mods_page() -> bool {
    FROM_MODS_PAGE.take()
}

fn close_screen() {
    SCREEN_OPEN.set(false);
    ui(|u| {
        u.messages.clear();
        if let Some(mut screen) = u.screen.take() {
            u.changed |= options::with(|c| {
                screen.on_close(c);
                c.dirty()
            });
            u.save = true;
        }
    });
}

/// Runs `f` on the open config screen; the input is then not the game's.
fn on_screen(host: &dyn ClientHost, f: impl FnOnce(&mut ConfigScreen, &mut malilib::config::ConfigFile)) -> Flow {
    if host.mod_screen() != Some(ID) {
        return Flow::Continue;
    }
    let clicked = ui(|u| {
        let screen = u.screen.as_mut()?;
        options::with(|c| f(screen, c));
        u.tab = screen.tab;
        u.changed |= std::mem::take(&mut screen.lists_changed);
        Some(screen.row_button_clicked.take())
    });
    let Some(button) = clicked else { return Flow::Continue };
    if let Some(option) = button
        && let Some(at) = host.camera_entity().and_then(|e| e.position(host))
    {
        auto_miner::set_pos_here(option, if option.name == "autoMinePos1" { 1 } else { 2 }, mc::containing(at));
    }
    Flow::Cancel
}

#[derive(Default)]
pub struct BedrockMiner;

#[mod_api::horizon_mod]
impl Hooks for BedrockMiner {
    fn register(&self, r: &mut dyn mod_api::Registrar, _cx: &mod_api::RegistrationContext) {
        // The one setting that gives the Mods page entry its Config button, which opens the screen.
        let spec = mod_api::SettingSpec::toggle("config_screen", "bedrockminer.gui.title.configs", true);
        if let Err(e) = r.register_setting(spec) {
            eprintln!("[{ID}] config button refused: {e}");
        }
    }

    fn input_key(&self, host: &mut dyn ClientHost, event: &mut mod_api::InputKeyEvent<'_>) {
        let down = match event.action {
            KeyAction::Press => true,
            KeyAction::Release => false,
            _ => return,
        };
        if input(hotkeys::key_name(event.key), down) {
            open_screen(host);
        }
    }

    fn mouse_button_pre(&self, host: &mut dyn ClientHost, event: &mut mod_api::MouseButtonPreEvent) -> Flow {
        let (name, label) = match event.button {
            0 => ("MOUSE_LEFT".to_string(), "Left Button"),
            1 => ("MOUSE_RIGHT".to_string(), "Right Button"),
            2 => ("MOUSE_MIDDLE".to_string(), "Middle Button"),
            b => (hotkeys::key_name(&format!("key.mouse.{}", b + 1)), ""),
        };
        options::load();
        let cancel = event.pressed && !label.is_empty() && host.current_screen().is_none() && cancels(label);
        if input(name, event.pressed) {
            open_screen(host);
        }
        if cancel { Flow::Cancel } else { Flow::Continue }
    }

    /// The keybinds' `cancel` setting: their last key does not reach the game as well.
    fn key_mapping_pre(&self, host: &mut dyn ClientHost, event: &mut mod_api::KeyMappingPreEvent<'_>) -> Flow {
        if !event.pressed {
            return Flow::Continue;
        }
        let Ok(Some(mapping)) = host.mapping(event.mapping) else { return Flow::Continue };
        let label = host.text_string(&mapping.label).unwrap_or_else(|_| mapping.label.plain());
        if cancels(&label) { Flow::Cancel } else { Flow::Continue }
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut mod_api::ClientTickPostEvent) {
        let close = ui(|u| {
            u.screen_before = host.current_screen().is_some();
            u.screen.as_ref().is_some_and(|s| s.closed)
        });
        if close {
            close_screen();
            host.mod_screen_close(ID);
        }
    }

    fn client_level_load(&self, _host: &mut dyn ClientHost, _event: &mut mod_api::ClientLevelLoadEvent<'_>) {
        left_level();
    }

    fn client_player_logging_out(&self, _host: &mut dyn ClientHost, _event: &mut mod_api::ClientPlayerLoggingOutEvent) {
        left_level();
        server::reset();
    }

    fn client_packet(&self, _host: &mut dyn ClientHost, event: &mut mod_api::ClientPacketEvent<'_>) {
        if let Some(payload) = event.packet.custom_payload.as_ref().filter(|p| p.channel == server::CHANNEL) {
            server::receive(&payload.data);
        }
    }

    /// Bedrock used with an empty hand says which keys there are.
    fn right_click_block(&self, _side: mod_api::HostSide<'_>, event: &mut mod_api::RightClickBlockEvent<'_>) -> Flow {
        let click = &event.click;
        if click.side == LogicalSide::Client && click.stack.is_none() {
            ui(|u| u.clicked = Some(click.pos));
        }
        Flow::Continue
    }

    fn register_client_commands(&self, _host: &mut dyn ClientHost, event: &mut mod_api::RegisterClientCommandsEvent<'_>) {
        for command in ["bedrockbreaker automate on", "bedrockbreaker automate off", "bedrockbreaker automate status"] {
            event.commands.push(mod_api::Command::new(command));
        }
    }

    fn command(&self, _host: &mut dyn ClientHost, event: &mut mod_api::CommandEvent<'_>) -> Flow {
        let run: fn() = match event.command.trim().trim_start_matches('/') {
            "bedrockbreaker automate on" => auto_pilot::start,
            "bedrockbreaker automate off" => auto_pilot::stop_by_command,
            "bedrockbreaker automate status" => auto_pilot::send_status,
            _ => return Flow::Continue,
        };
        ui(|u| u.commands.push(run));
        Flow::Cancel
    }

    fn render_level_stage(&self, _host: &dyn ClientHost, event: &mut mod_api::RenderLevelStageEvent<'_>) {
        if event.stage == mod_api::RenderLevelStage::AfterLevel {
            render::world(&mut *event.draw);
        }
    }

    fn gui_render_post(&self, host: &dyn ClientHost, event: &mut mod_api::GuiRenderPostEvent<'_>) {
        if !event.gui_hidden && host.local_player().is_some() {
            render::hud(&mut *event.batch);
        }
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
        ui(|u| u.swallow_chars = false);
        let mouse = event.screen.mouse;
        if on_screen(host, |s, c| s.render(host, event.draw, mouse, c)) == Flow::Cancel {
            ui(|u| u.messages.render(host, event.draw));
        }
    }

    fn screen_mouse_button_pressed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        let m = screen::mouse(e.screen.mouse, e.button, e.modifiers);
        on_screen(host, |s, c| s.mouse_clicked(host, c, &m))
    }

    fn screen_mouse_button_released_pre(&self, host: &dyn ClientHost, _e: &mut mod_api::ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
        on_screen(host, |s, _| s.mouse_released())
    }

    fn screen_mouse_dragged_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseDraggedPreEvent<'_>) -> Flow {
        let m = screen::mouse(e.screen.mouse, e.button, e.modifiers);
        on_screen(host, |s, c| s.mouse_dragged(host, c, &m))
    }

    fn screen_mouse_scrolled_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> Flow {
        let [_, vertical] = e.scroll;
        on_screen(host, |s, c| s.mouse_scrolled(host, c, f64::from(vertical)))
    }

    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> Flow {
        on_screen(host, |s, c| s.key_pressed(host, c, e.key, e.modifiers))
    }

    fn screen_char_typed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> Flow {
        if ui(|u| u.swallow_chars) && host.mod_screen() == Some(ID) {
            return Flow::Cancel;
        }
        on_screen(host, |s, c| s.char_typed(host, c, e.c))
    }

    fn screen_closing(&self, _host: &dyn ClientHost, _event: &mut mod_api::ScreenClosingEvent<'_>) {
        close_screen();
    }
}
