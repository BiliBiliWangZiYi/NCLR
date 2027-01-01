// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! Watches the game's screen for a lost connection, and tells whether the player was thrown out.
use super::Game;
use horizon_client::{
    last_server::DisconnectKind,
    multiplayer::{self, DisconnectBack, Screen},
    title::Mode,
};
use mod_dreamsmenu::{
    config, cutscene,
    cutscene::thrown::{self, Cause, Lost, Way},
    lang,
};
use std::sync::atomic::{AtomicBool, Ordering};

/// Whether a world was played until now.
static PLAYED: AtomicBool = AtomicBool::new(false);

pub fn plays() {
    PLAYED.store(true, Ordering::Relaxed);
}

/// Tells the mod what the screen says. The server's address if a scene begins for it.
pub fn watch(game: &Game<'_>) -> Option<String> {
    let Some(title) = &game.title else {
        thrown::show(None);
        return None;
    };
    let shown = config::read(|c| c.enabled) && game.link_prompt.is_none();
    let Mode::Multiplayer(Screen::Disconnected { title: heading, reason, retry, back, .. }) = &title.mode else {
        PLAYED.store(false, Ordering::Relaxed);
        thrown::show(None);
        return None;
    };
    if !shown {
        thrown::show(None);
        return None;
    }
    let is_new = !thrown::is_up();
    let reason = thrown::plain(&multiplayer::reason_plain(reason));
    let [w, h] = game.pointer_metrics()?.gui.size.map(|v| v as f32);
    let buttons = title.init_children(w, h, &game.gui.atlas).into_iter();
    let mut words = reason.clone();
    if let Some(retry) = retry {
        let left = retry.seconds_left(std::time::Instant::now());
        words += "\n\n";
        words += &horizon_client::lang::tr(horizon_hooks::Reconnect::TEXT_KEY, &[&left, &retry.attempt, &retry.attempts]);
    }
    thrown::show(Some(Lost {
        title: heading.text(),
        words,
        buttons: buttons.map(|b| Way { label: lang::game(&b.label), at: b.bounds, active: b.active }).collect(),
    }));
    let played = PLAYED.swap(false, Ordering::Relaxed);
    if !is_new || !played || *back == DisconnectBack::SinglePlayer || cutscene::leaves() {
        return None;
    }
    let last = game.last_server.last_disconnect()?;
    if !matches!(last.kind, DisconnectKind::Kicked | DisconnectKind::Other) {
        return None;
    }
    let own = ["banned", "banned.reason", "banned_ip.reason", "ip_banned"].map(|key| lang::game(&format!("multiplayer.disconnect.{key}")));
    let ban = thrown::thrown(&reason, &own) == Cause::Ban;
    thrown::begin(ban);
    Some(last.address.clone().unwrap_or_default())
}
