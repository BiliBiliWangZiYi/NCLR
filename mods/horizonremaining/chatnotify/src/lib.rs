//! ChatNotify 3.104.2 (TerminalMC, Apache-2.0) for Horizon.

pub mod config;
mod debug;
pub mod effects;
pub mod matching;
pub mod gui;
mod toast;

use mod_api::{ClientHost, ModToast, Text};

const RESET_MILLIS: u32 = 15_000;

fn gold(text: &str) -> Text {
    let mut style = mod_api::text::TextStyle::default();
    style.color = Some("gold".into());
    Text::literal(text).with_style(style)
}

/// The speaker button was pressed: the game opens Minecraft's volume screen.
static VOLUME: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn request_volume() {
    VOLUME.store(true, std::sync::atomic::Ordering::Relaxed);
}

pub fn take_volume_request() -> bool {
    VOLUME.swap(false, std::sync::atomic::Ordering::Relaxed)
}

/// `command.failed`
fn failed(host: &mut dyn ClientHost) {
    let mut text = Text::translate("command.failed", vec![]);
    text.style.color = Some("red".into());
    let _ = host.chat_line(text);
}

fn show_parsed(host: &mut dyn ClientHost, lines: impl Iterator<Item = String>) {
    for line in lines {
        match debug::parse_component(&line) {
            Ok(text) => {
                let _ = host.chat_line(text);
            }
            Err(()) => return failed(host),
        }
    }
}

#[derive(Default)]
struct ChatNotify;

#[mod_api::horizon_mod]
impl mod_api::Hooks for ChatNotify {
    fn register(&self, r: &mut dyn mod_api::Registrar, _cx: &mod_api::RegistrationContext) {
        // The one setting that gives the Mods page entry its Config button, which opens the screen.
        let spec = mod_api::SettingSpec::toggle("config_screen", "key.chatnotify.open_options", true);
        if let Err(e) = r.register_setting(spec) {
            eprintln!("[chatnotify] config button refused: {e}");
        }
    }

    fn register_client_commands(&self, _host: &mut dyn ClientHost, event: &mut mod_api::RegisterClientCommandsEvent<'_>) {
        for usage in [
            "chatnotify",
            "chatnotify debug format <pattern:text>",
            "chatnotify debug parse string <string:text>",
            "chatnotify debug parse file <path:text>",
        ] {
            event.commands.push(mod_api::Command::new(usage));
        }
    }

    fn command(&self, host: &mut dyn ClientHost, event: &mut mod_api::CommandEvent<'_>) -> mod_api::Flow {
        let command = event.command.trim();
        if command == "chatnotify" {
            gui::open_wanted();
        } else if let Some(pattern) = command.strip_prefix("chatnotify debug format ") {
            let _ = host.chat_line(Text::literal(pattern.replace('$', "\u{a7}")));
        } else if let Some(string) = command.strip_prefix("chatnotify debug parse string ") {
            show_parsed(host, std::iter::once(string.to_owned()));
        } else if let Some(path) = command.strip_prefix("chatnotify debug parse file ") {
            match std::fs::read_to_string(path) {
                Ok(text) => show_parsed(host, text.lines().map(str::to_owned).collect::<Vec<_>>().into_iter()),
                Err(_) => failed(host),
            }
        } else {
            return mod_api::Flow::Continue;
        }
        mod_api::Flow::Cancel
    }

    fn render_frame_post(&self, host: &mut dyn ClientHost, _event: &mut mod_api::RenderFramePostEvent) {
        gui::frame(host);
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
        let mouse = event.screen.mouse;
        gui::render(host, event.draw, mouse);
    }

    fn screen_mouse_button_pressed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> mod_api::Flow {
        let mouse = cloth::host::mouse(e.screen.mouse, e.button, e.modifiers);
        gui::input(host, |ui, cx| ui.mouse_clicked(cx, &mouse))
    }

    fn screen_mouse_button_released_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseButtonReleasedPreEvent<'_>) -> mod_api::Flow {
        let mouse = cloth::host::mouse(e.screen.mouse, e.button, 0);
        gui::input(host, |ui, _| ui.mouse_released(&mouse))
    }

    fn screen_mouse_dragged_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseDraggedPreEvent<'_>) -> mod_api::Flow {
        let mouse = cloth::host::mouse(e.screen.mouse, e.button, e.modifiers);
        let dy = f64::from(e.delta[1]);
        gui::input(host, |ui, cx| ui.mouse_dragged(cx, &mouse, dy))
    }

    fn screen_mouse_scrolled_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> mod_api::Flow {
        let ([x, y], [_, amount]) = (e.screen.mouse, e.scroll);
        gui::input(host, |ui, _| ui.mouse_scrolled(f64::from(x), f64::from(y), f64::from(amount)))
    }

    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> mod_api::Flow {
        let (key, modifiers) = (e.key, e.modifiers);
        gui::input(host, |ui, cx| ui.key_pressed(cx, &cloth::gfx::KeyEvent { key, modifiers }))
    }

    fn screen_char_typed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> mod_api::Flow {
        let c = e.c;
        gui::input(host, |ui, cx| ui.char_typed(cx, c))
    }

    fn screen_closing(&self, host: &dyn ClientHost, _event: &mut mod_api::ScreenClosingEvent<'_>) {
        gui::closing(host);
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut mod_api::ClientTickPostEvent) {
        config::load(host);
        config::flush(host);
        // The unreadable-file notice, once the title screen is up.
        if host.current_screen().is_some_and(|s| s.id == "title") && config::take_reset() {
            let mut toast = ModToast::new(Text::translate("toast.chatnotify.reset.title", vec![]));
            toast.description = Some(Text::translate(
                "toast.chatnotify.reset.message",
                vec![gold(config::UNREADABLE_FILE_NAME)],
            ));
            toast.display_time = Some(RESET_MILLIS);
            let _ = host.add_toast(toast);
        }
    }

    fn gui_render_post(&self, host: &dyn ClientHost, event: &mut mod_api::GuiRenderPostEvent<'_>) {
        toast::draw(host, &mut *event.batch, event.gui_hidden);
    }
}
