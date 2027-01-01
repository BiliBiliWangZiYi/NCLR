//! Effortless Building for Horizon: build modes (line, wall, floor, cube, diagonal, slope,
//! circle, cylinder, sphere), a radial menu and undo/redo, survival-friendly: every block placed
//! comes from the player's inventory. A port of Requios' Effortless Building (LGPL-3.0).
//!
//! One mod on both sides, whose halves share nothing but the messages (`core::protocol`):
//! - [`client::Client`]: keys, the clicks of a shape, the preview, the HUD and the menu;
//! - [`server::Server`]: permissions, builds paid from the inventory, undo/redo.
//!
//! Other server mods (progression's perk "Builder") open modes to survival players with the
//! server command `effortless modes <player> <list|none|all>` (operators of level 2, the console
//! and mods). The grants are kept in `config/effortless/grants.txt`; the server half tells each
//! client and enforces them. See `core::grants`.

mod client;
mod core;
mod draw;
mod server;
mod srv;
mod words;

use mod_api::*;
use std::sync::{Arc, Mutex, MutexGuard};

pub(crate) const MOD_ID: &str = "hub_effortless";
/// The payloads' schema version: both sides must declare the same one.
const PAYLOAD_VERSION: &str = "1";

fn relock<T>(m: &Mutex<Option<T>>) -> MutexGuard<'_, Option<T>> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

static CLIENT: Mutex<Option<client::Client>> = Mutex::new(None);
static SERVER: Mutex<Option<server::Server>> = Mutex::new(None);
/// Apart from `SERVER`: the command can come from another mod's hook at any time.
static GRANTS: Mutex<Option<server::GrantStore>> = Mutex::new(None);

fn on_client<T>(f: impl FnOnce(&mut client::Client) -> T) -> T {
    f(relock(&CLIENT).get_or_insert_with(Default::default))
}
fn on_server<T>(f: impl FnOnce(&mut server::Server) -> T) -> T {
    f(relock(&SERVER).get_or_insert_with(Default::default))
}

struct FromClient;
impl IPayloadHandler for FromClient {
    fn handle(&self, payload: PayloadBytes, cx: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        if let Ok(player) = cx.player() {
            let uuid = player.uuid();
            on_server(|s| s.message(uuid, &payload.0));
        }
        Ok(())
    }
}

struct FromServer;
impl IPayloadHandler for FromServer {
    fn handle(&self, payload: PayloadBytes, _: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        on_client(|c| c.net_from_server(&payload.0));
        Ok(())
    }
}

/// Runs `effortless modes ...` if it is ours: the lines to answer with.
fn command(host: &dyn ServerHost, line: &str) -> Option<Vec<String>> {
    let parsed = core::grants::parse_command(line)?;
    let mut guard = relock(&GRANTS);
    let store = guard.get_or_insert_with(Default::default);
    Some(match parsed {
        Err(e) => vec![format!("[Effortless] {e}")],
        Ok(core::grants::Command::Show(name)) => {
            let text = match store.grants(host).get(&name) {
                Some(g) => g.encode(),
                None => "nothing granted (survival: single only)".to_owned(),
            };
            vec![format!("[Effortless] {name}: {text}")]
        }
        Ok(core::grants::Command::Set(name, grant)) => {
            let list = grant.encode();
            match store.set(host, &name, grant) {
                Ok(()) => vec![format!("[Effortless] {name}: {list}")],
                Err(e) => vec![format!("[Effortless] {name}: {list} (not saved: {e})")],
            }
        }
    })
}

/// The words of a parsed command, back as one line.
fn command_line(cmd: &CommandInvocation) -> String {
    let mut words = cmd.literals.clone();
    for a in &cmd.arguments {
        if let CommandArgumentValue::String(s) = &a.value {
            words.push(s.clone());
        }
    }
    words.join(" ")
}

#[derive(Default)]
struct Effortless;

/// Set by a resource reload until the next tick.
static RELOADED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Ticks, to look at the game's language now and then.
static LANG_POLL: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

#[mod_api::horizon_mod]
impl Hooks for Effortless {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        let mut payloads = r.payload_handlers();
        let mut view = payloads.registrar(PAYLOAD_VERSION).optional();
        view.play_to_server(PayloadId(core::protocol::C2S.to_owned()), Arc::new(FromClient));
        view.play_to_client(PayloadId(core::protocol::S2C.to_owned()), Some(Arc::new(FromServer)));
        drop(view);
        drop(payloads);
        for (id, key) in client::KEYS {
            r.register_key_mapping(
                KeyRegistration::new(id, key).label(&format!("key.{MOD_ID}.{id}")).context(KeyConflictContext::InGame),
            );
        }
    }

    // -- client ---------------------------------------------------------------------------------

    fn client_player_logging_in(&self, host: &mut dyn ClientHost, _: &mut ClientPlayerLoggingInEvent) {
        if let Some(code) = host.client_session().client_language() {
            words::set(&code);
        }
        on_client(|c| c.reset());
    }

    /// The language screen reloads the resources. The session can't be read during the reload, so
    /// the next tick takes the language.
    fn client_resources_reloaded(&self, _: &mut dyn ClientHost, _: &mut mod_api::ClientResourcesReloadedEvent) {
        RELOADED.store(true, std::sync::atomic::Ordering::Relaxed);
    }

    fn client_disconnecting(&self, _: &dyn ClientHost, _: &mut ClientDisconnectingEvent) {
        on_client(|c| c.reset());
    }

    fn client_tick_pre(&self, host: &mut dyn ClientHost, _: &mut ClientTickPreEvent) {
        // After the language screen's reload, and every two seconds besides: a language set
        // another way (options.txt, a control command) reloads nothing.
        let poll = LANG_POLL.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 40 == 0;
        if RELOADED.swap(false, std::sync::atomic::Ordering::Relaxed) || poll {
            if let Some(code) = host.client_session().client_language() {
                words::set(&code);
            }
        }
        on_client(|c| c.tick(host));
    }

    fn interaction_key_mapping_triggered(&self, host: &mut dyn ClientHost, event: &mut InteractionKeyMappingTriggeredEvent) -> Flow {
        let button = match event.key {
            InteractionKey::Attack => 0,
            InteractionKey::Use if event.hand == Hand::Main => 1,
            _ => return Flow::Continue,
        };
        let held = event.attempt == InteractionAttempt::Held;
        on_client(|c| c.interaction_key(host, button, held))
    }

    fn render_level_stage(&self, host: &dyn ClientHost, event: &mut RenderLevelStageEvent<'_>) {
        if event.stage != RenderLevelStage::AfterLevel {
            return;
        }
        let mut lines = draw::Primitives::default();
        on_client(|c| c.preview_lines(host, &mut lines));
        lines.submit(&mut *event.draw);
    }

    fn gui_render_post(&self, _: &dyn ClientHost, event: &mut GuiRenderPostEvent<'_>) {
        if !event.gui_hidden {
            on_client(|c| c.hud(&mut *event.batch));
        }
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        if host.mod_screen() == Some(MOD_ID) {
            on_client(|c| c.screen_render_post(&mut *event.draw, event.screen.mouse));
        }
    }

    fn screen_mouse_button_pressed_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        if host.mod_screen() != Some(MOD_ID) {
            return Flow::Continue;
        }
        if event.button == 0 {
            on_client(|c| c.menu_click(host, event.screen.mouse));
        }
        Flow::Cancel
    }

    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, event: &mut ScreenKeyPressedPreEvent<'_>) -> Flow {
        if host.mod_screen() == Some(MOD_ID) && on_client(|c| c.screen_key(host, event.key, event.repeat)) {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    // -- server ---------------------------------------------------------------------------------

    fn register_commands(&self, _: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        event.commands.push(Command::op("effortless", 2));
        event.commands.push(Command::op("effortless <args:text>", 2));
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        let line = command_line(event.command);
        if core::grants::parse_command(&line).is_none() {
            return Flow::Continue;
        }
        if event.source.permission().level() < 2 {
            return Flow::Cancel;
        }
        for line in command(&*host, &line).unwrap_or_default() {
            let _ = host.commands().feedback(Text::literal(line));
        }
        Flow::Cancel
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if !matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            return;
        }
        // The grants first, and the lock let go before the tick runs commands.
        let grants = relock(&GRANTS).get_or_insert_with(Default::default).grants(&*host).clone();
        on_server(|s| s.tick(host, &grants));
    }

    fn player_logged_out(&self, _: &mut dyn ServerHost, event: &mut PlayerLoggedOutEvent<'_>) {
        on_server(|s| s.logged_out(event.player));
    }
}
