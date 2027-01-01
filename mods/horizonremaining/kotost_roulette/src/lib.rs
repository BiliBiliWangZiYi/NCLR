//! Kotost Roulette («Рулетка»): stake a stack of game items, spin a wheel, win a dearer item or lose the stake.
//! The roll is the server's (it takes the stake as it rolls); the client draws the screen and the wheel.
//! Prices: `config/kotost_roulette.txt` in the server's instance folder (written with 2,878 prices when missing).
//!
//! `roulette`: server prices and per-world rewards. `compat`: the 0.1 native calls rebuilt on the mod API.
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use mod_api::{
    ClientHost, ClientInformationUpdatedEvent, ClientTickPostEvent, CommandArgumentValue, CommandSource, Flow, Hooks,
    Host, HostSide, IPayloadContext, IPayloadHandler, PayloadBytes, PayloadHandleError, PayloadId,
    PlayerLoggedInEvent, PlayerRespawnedEvent, RegisterCommandsEvent, Registrar, RegistrationContext,
    RightClickItemEvent, RunModCommandEvent, ScreenCharTypedPreEvent, ScreenKeyPressedPreEvent,
    ScreenMouseButtonPressedPreEvent, ScreenMouseButtonReleasedPreEvent, ScreenMouseScrolledPreEvent,
    ScreenRenderPostEvent, ServerHost, ServerTickEvent,
};

mod compat;
mod roulette;

use compat::{Game, NativeServerPlayer};

static INSTANCE: OnceLock<PathBuf> = OnceLock::new();

fn note_instance(host: &dyn Host) {
    let _ = INSTANCE.set(host.instance_dir());
}

/// The instance folder (the server's on a server); `config/` lives there.
pub fn instance_dir() -> PathBuf {
    INSTANCE.get().cloned().unwrap_or_else(|| PathBuf::from("."))
}

/// A message on one of the roulette's channels: the server's spins (`spin`), the client's table, screen and
/// outcomes (`table`, `open`, `result`). Queued where it arrives; the game is touched at the next tick.
struct Handler(&'static str);

impl IPayloadHandler for Handler {
    fn handle(&self, payload: PayloadBytes, context: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        if self.0 == roulette::CH_SPIN {
            if let Ok(p) = context.player() {
                roulette::net_from_client(p.uuid(), self.0, &payload.0);
            }
        } else {
            roulette::net_from_server(self.0, &payload.0);
        }
        Ok(())
    }
}

fn cancel(canceled: bool) -> Flow {
    if canceled { Flow::Cancel } else { Flow::Continue }
}

#[derive(Default)]
pub struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        let ch = |c: &'static str| PayloadId(c.into());
        r.payload_handlers()
            .registrar("1")
            .optional()
            .play_to_client(ch(roulette::CH_TABLE), Some(Arc::new(Handler(roulette::CH_TABLE))))
            .play_to_client(ch(roulette::CH_OPEN), Some(Arc::new(Handler(roulette::CH_OPEN))))
            .play_to_client(ch(roulette::CH_RESULT), Some(Arc::new(Handler(roulette::CH_RESULT))))
            .play_to_server(ch(roulette::CH_SPIN), Arc::new(Handler(roulette::CH_SPIN)));
    }

    // --- server ------------------------------------------------------------------------------------
    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        roulette::register_commands(event.commands);
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        let inv = event.command;
        if inv.literals.first().map(String::as_str) != Some("roulette") {
            return Flow::Continue;
        }
        note_instance(&*host);
        let CommandSource::Player { player, .. } = event.source.clone() else {
            let _ = host.commands().feedback(mod_api::Text::literal("Roulette: players only"));
            return Flow::Cancel;
        };
        let mut command = inv.literals.join(" ");
        if let Some(CommandArgumentValue::String(rest)) = inv.argument("args") {
            command.push(' ');
            command.push_str(rest);
        }
        let me = NativeServerPlayer::of(&*host, player);
        let mut game = Game::server(host);
        let mut ran = false;
        roulette::perform_command(&mut game, &me, &command, &mut ran);
        Flow::Cancel
    }

    fn right_click_item(&self, host: HostSide, event: &mut RightClickItemEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else { return Flow::Continue };
        note_instance(&*host);
        let stack = compat::stack_of(&*host, event.click.stack);
        let player = event.click.player;
        let mut game = Game::server(host);
        let mut claimed = false;
        roulette::use_item(&mut game, player, &stack, &mut claimed);
        if claimed {
            *event.cancellation_result = mod_api::InteractionResult::Success;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn client_information_updated(&self, _host: &mut dyn ServerHost, event: &mut ClientInformationUpdatedEvent<'_>) {
        let mut langs = compat::LANGS.lock().unwrap_or_else(|e| e.into_inner());
        langs.get_or_insert_with(Default::default).insert(event.player, event.new.language.clone());
    }

    fn player_logged_in(&self, _host: &mut dyn ServerHost, event: &mut PlayerLoggedInEvent<'_>) {
        roulette::arrived(event.player);
    }

    fn player_respawned(&self, _host: &mut dyn ServerHost, event: &mut PlayerRespawnedEvent<'_>) {
        roulette::arrived(event.player);
    }

    fn server_started(&self, host: &mut dyn ServerHost, _: &mut mod_api::ServerStartedEvent) {
        roulette::restore(host);
    }
    fn server_stopping(&self, host: &mut dyn ServerHost, _: &mut mod_api::ServerStoppingEvent) {
        roulette::save(host);
    }
    fn server_stopped(&self, _: &mut dyn ServerHost, _: &mut mod_api::ServerStoppedEvent) {
        roulette::reset_server();
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if matches!(event.phase, mod_api::ServerTickPhase::ServerTickEnd { .. }) {
            note_instance(&*host);
            roulette::server_tick(&mut Game::server(host));
        }
    }

    // --- client ------------------------------------------------------------------------------------
    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        roulette::client_tick(&mut Game::client_mut(host));
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        if host.mod_screen() == Some(roulette::MOD) {
            roulette::render(&Game::client(host), event.draw, event.screen);
        }
    }

    fn screen_mouse_button_pressed_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        if host.mod_screen() != Some(roulette::MOD) {
            return Flow::Continue;
        }
        let mut c = false;
        roulette::press(&Game::client(host), event.screen, event.button, &mut c);
        cancel(c)
    }

    fn screen_mouse_button_released_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
        if host.mod_screen() != Some(roulette::MOD) {
            return Flow::Continue;
        }
        let mut c = false;
        roulette::release(&Game::client(host), event.screen, &mut c);
        cancel(c)
    }

    fn screen_mouse_scrolled_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseScrolledPreEvent<'_>) -> Flow {
        if host.mod_screen() != Some(roulette::MOD) {
            return Flow::Continue;
        }
        let mut c = false;
        roulette::scroll(&Game::client(host), event.screen, event.scroll, event.modifiers, &mut c);
        cancel(c)
    }

    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, event: &mut ScreenKeyPressedPreEvent<'_>) -> Flow {
        if host.mod_screen() != Some(roulette::MOD) {
            return Flow::Continue;
        }
        let mut c = false;
        roulette::key(&Game::client(host), event.screen, event.key, &mut c);
        cancel(c)
    }

    fn screen_char_typed_pre(&self, host: &dyn ClientHost, event: &mut ScreenCharTypedPreEvent<'_>) -> Flow {
        if host.mod_screen() != Some(roulette::MOD) {
            return Flow::Continue;
        }
        let mut c = false;
        roulette::typed(&Game::client(host), event.screen, event.c, &mut c);
        cancel(c)
    }
}
