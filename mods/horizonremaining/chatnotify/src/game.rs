//! For Horizon (a module of the game's chat): the client tick of `ChatNotify.java`,
//! `util/ResponseUtil.java`, `util/TimingUtil.java` and the parts of `MessageUtil.java` that act
//! on the game.

pub use super::chatnotify_core::{Line, hud_line};

use super::*;
use horizon_client::clipboard::Clipboard;
use mod_chatnotify::config::{self, SendMode};
use mod_chatnotify::effects::{self, Effect};
use mod_chatnotify::matching;

type Text = horizon_client::text::Text;

/// The HUD texts as last looked at.
#[derive(Default)]
struct Seen {
    overlay: Option<Text>,
    overlay_time: i32,
    title: Option<Text>,
    subtitle: Option<Text>,
}

static SEEN: std::sync::Mutex<Option<Seen>> = std::sync::Mutex::new(None);

/// Takes what is on the HUD now as handled.
pub fn seen(game: &Game<'_>) {
    let titles = &game.titles;
    *SEEN.lock().unwrap_or_else(|e| e.into_inner()) = Some(Seen {
        overlay: titles.overlay.clone(),
        overlay_time: titles.overlay_time,
        title: titles.title.clone(),
        subtitle: titles.subtitle.clone(),
    });
}

/// `HudMixin` for the messages the client sets itself (the server's are taken at their packets):
/// a new one is processed before the next frame, and put back as it was if a replacement
/// removes it.
fn own_messages(game: &mut Game<'_>) {
    let before = SEEN.lock().unwrap_or_else(|e| e.into_inner()).take().unwrap_or_default();
    if let Some(text) = game.titles.overlay.clone()
        && (before.overlay.as_ref() != Some(&text) || game.titles.overlay_time > before.overlay_time)
    {
        match hud_line(Line::ActionBar, false, text) {
            Some(shown) => game.titles.overlay = Some(shown),
            None => {
                game.titles.overlay = before.overlay;
                game.titles.overlay_time = before.overlay_time;
            }
        }
    }
    if let Some(text) = game.titles.title.clone()
        && before.title.as_ref() != Some(&text)
    {
        game.titles.title = hud_line(Line::Title, false, text).or(before.title);
    }
    if let Some(text) = game.titles.subtitle.clone()
        && before.subtitle.as_ref() != Some(&text)
    {
        game.titles.subtitle = hud_line(Line::Subtitle, false, text).or(before.subtitle);
    }
}

/// `ChatComponentMixin.wrapGetHeight`: while typing, no higher than the screen allows.
fn chat_height(game: &mut Game<'_>) {
    let wanted = f64::from(game.settings.chat_height_focused);
    let mut height = wanted;
    if game.screen == Screen::Chat {
        let most = f64::from(game.gui_size().1).ceil() - 50.0;
        if (wanted * 160.0 + 20.0).floor() > most {
            height = (most - 20.0 + 0.5) / 160.0;
        }
    }
    game.ui.chat.options.height_focused = height;
}

/// The speaker button: the sound options, and back to the mod's screen from them.
fn volume_screen(game: &mut Game<'_>) {
    use horizon_client::options_ui::{OptionsUi, Page};
    thread_local! {
        /// The game's options pages as they were: closing the mod's screen goes back through them.
        static BEFORE: std::cell::RefCell<Option<OptionsUi>> = const { std::cell::RefCell::new(None) };
    }
    if mod_chatnotify::take_volume_request() {
        let from_title = game.title.is_some();
        BEFORE.set(Some(std::mem::take(&mut game.ui.options)));
        game.open_options_at_direct(from_title, Page::Sound);
        game.panel.recipes_settings_return = Some(Screen::Mod);
    } else if game.screen != Screen::Options
        && let Some(before) = BEFORE.take()
    {
        game.ui.options = before;
        if game.screen == Screen::Mod {
            game.native_mod_screen = Some("chatnotify".to_owned());
        }
    }
}

pub fn tick(game: &mut Game<'_>) {
    effects::set_processor(super::chatnotify_core::process_any);
    matching::set_previewer(super::chatnotify_core::preview);
    own_messages(game);
    names(game);
    chat_height(game);
    volume_screen(game);
    config::with(|c| {
        for notif in &mut c.notifications {
            if notif.countdown > -1 {
                notif.countdown -= 1;
            }
        }
    });
    let (due, sending) = effects::tick(game.remote.is_some());
    for message in sending {
        send(game, &message);
    }
    for effect in due {
        run(game, effect);
    }
    // What the mod itself put up is not a new message.
    seen(game);
}

/// `Config.updateUsernameNotif`: the profile name and the tab list's name are triggers.
fn names(game: &mut Game<'_>) {
    let Some(remote) = game.remote.as_ref() else { return };
    let profile = matching::strip_codes(&remote.profile_name);
    let display = remote
        .tab_players
        .get(&remote.profile)
        .and_then(|p| p.display_name.as_ref())
        .map(|name| matching::strip_codes(&horizon_client_core::component::to_text(name, &mut |s| Text::literal(s)).plain()))
        .unwrap_or_else(|| profile.clone());
    if profile.is_empty() {
        return;
    }
    config::with(|c| {
        c.set_profile_name(&profile);
        c.set_display_name(&display);
    });
}

fn send(game: &mut Game<'_>, message: &str) {
    match config::with(|c| c.send_mode) {
        SendMode::Packet => match message.strip_prefix('/') {
            Some(command) => game.send_command(command),
            None => game.send_signed_chat_input(message),
        },
        // As typed into the chat screen, but not kept in the history.
        SendMode::Screen => {
            let recent = game.ui.chat.recent.clone();
            let commands = game.ui.chat.commands.clone();
            game.handle_chat_input(message);
            game.ui.chat.recent = recent;
            game.ui.chat.commands = commands;
        }
    }
}

fn take<T: 'static>(text: effects::ClientText) -> Option<T> {
    text.downcast::<T>().ok().map(|t| *t)
}

fn run(game: &mut Game<'_>, effect: Effect) {
    match effect {
        Effect::Sound { id, source, volume, pitch } => {
            let sound = effects::preview_sound(&id, Some(source), volume, pitch);
            let _ = game.play_local_sound(&sound, 0);
        }
        Effect::StatusBar { text, stay } => {
            if let Some(text) = take::<Text>(text) {
                game.titles.set_overlay(text, false);
                game.titles.overlay_time = stay;
            }
        }
        Effect::Title { title, subtitle, fade_in, stay, fade_out } => {
            game.titles.set_times(fade_in, stay, fade_out);
            if let Some(title) = take::<Text>(title) {
                game.titles.set_title(title);
            }
            if let Some(subtitle) = subtitle.and_then(take::<Text>) {
                game.titles.set_subtitle(subtitle);
            }
        }
        Effect::Toast { text, millis } => {
            if let Some(text) = take::<Text>(text)
                && let Ok(text) = crate::api_text::to_api(&text)
            {
                effects::toasts().push(effects::Toast { text, millis, shown: None });
            }
        }
        Effect::Type { text } => {
            if game.screen == Screen::Playing {
                game.begin_chat_screen(&text, false);
            }
        }
        Effect::Clipboard { text } => game.clipboard.set(&text),
    }
}
