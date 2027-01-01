//! Perk gate for Horizonmatica (the registry mod `horizonmatica`, unchanged): on a server with
//! progression, Horizonmatica opens only with the "Принтер" perk (`client = "printer"` in
//! progression's table). Without it its menu closes as it opens, its keys do nothing and its
//! `/hm` (`/horizonmatica`) commands are refused, so no schematic loads and the printer can't run.
//!
//! Single player (no perk list from the server) is not gated. It observes the
//! `serverkeys:perks` custom payload packets sent by a progression server (read-only, through
//! `client_packet`) and keeps its own copy of the perk list, so it never depends on or registers
//! `serverkeys`'s payload channels. Horizonmatica's own code is not touched. The perk's tiers are the printer's
//! speed: another mod can't change Horizonmatica's settings, so a click of the printer that comes
//! sooner than the tier allows is refused.
//!
//! Its language files hold Horizonmatica's own Ukrainian and Russian texts (`horizonmatica.*`),
//! which it ships without.

use mod_api::*;
use std::sync::Mutex;

const TARGET: &str = "horizonmatica";
const PERK: &str = "printer";
/// The least ticks between two blocks of the printer at tiers I, II and III (it asks for 3 unless
/// told otherwise: `/hm printer speed`, or its menu).
const PACE: [u64; 3] = [3, 2, 1];

static SAID: Mutex<(u64, u64)> = Mutex::new((0, 0));
/// The tick of the printer's last click that went through.
static PRINTED: Mutex<u64> = Mutex::new(0);
/// The `serverkeys` channel carrying the player's owned client perks (comma separated).
const PERKS_CHANNEL: &str = "serverkeys:perks";

#[derive(Default)]
struct PerkState {
    /// A perk list came from this server: perks it leaves out are locked.
    known: bool,
    perks: Vec<String>,
}

static PERK_STATE: Mutex<PerkState> = Mutex::new(PerkState {
    known: false,
    perks: Vec::new(),
});

fn parse_perks(data: &[u8]) -> Vec<String> {
    let Ok(text) = std::str::from_utf8(data) else { return Vec::new() };
    text.split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(str::to_owned)
        .collect()
}

fn tier_in(perks: &[String], name: &str) -> u32 {
    let base = format!("progression:{name}");
    perks.iter().fold(0u32, |tier, p| {
        if *p == base {
            tier.max(1)
        } else if let Some(t) = p.strip_prefix(&base).and_then(|r| r.strip_prefix('#')) {
            tier.max(t.parse().unwrap_or(1))
        } else {
            tier
        }
    })
}

/// Same contract as `serverkeys::client_perk_tier`: `None` before any perk list
/// arrives (single player or a server without progression), `Some(0)` when the
/// server list omits the perk, otherwise its highest tier.
fn client_perk_tier(name: &str) -> Option<u32> {
    let state = PERK_STATE.lock().unwrap_or_else(|p| p.into_inner());
    if !state.known {
        return None;
    }
    Some(tier_in(&state.perks, name))
}

fn reset_perks() {
    let mut state = PERK_STATE.lock().unwrap_or_else(|p| p.into_inner());
    *state = PerkState::default();
}

/// Whether the printer may click at tick `now` having clicked at `last`.
fn may_print(tier: u32, last: u64, now: u64) -> bool {
    let Some(tier) = (tier as usize).checked_sub(1) else { return false };
    last == 0 || now <= last || now - last >= PACE[tier.min(PACE.len() - 1)]
}

fn locked() -> bool {
    client_perk_tier(PERK) == Some(0)
}

fn say(host: &mut dyn ClientHost) {
    {
        let mut s = SAID.lock().unwrap();
        if s.0 < s.1 {
            return;
        }
        s.1 = s.0 + 40;
    }
    let line = host.translate("perkgate_horizonmatica.locked").unwrap_or_else(|| "Horizonmatica: learn the Printer perk first".to_owned());
    let _ = host.chat_line(Text::literal(line));
}

/// Every key Horizonmatica registers (its `BINDS`, Options > Controls > Horizonmatica).
const KEYS: &[&str] = &[
    "open_menu", "toggle_render", "layer_up", "layer_down", "layer_mode", "toggle_printer", "toggle_easy_place", "toggle_materials", "move_mode", "toggle_tool", "reload", "rotate_cw", "rotate_ccw", "mirror_next", "here", "show_toggle", "select_next", "select_prev", "unload", "unload_all", "area_pos1", "area_pos2", "area_clear", "materials_copy", "folder",
];

/// `hm ...`, `/horizonmatica ...`: any of Horizonmatica's commands.
fn horizonmatica_command(command: &str) -> bool {
    matches!(command.trim_start_matches('/').split_whitespace().next(), Some("hm" | "horizonmatica"))
}

#[derive(Default)]
struct PerkGateHorizonmatica;

#[mod_api::horizon_mod]
impl Hooks for PerkGateHorizonmatica {
    /// Before Horizonmatica reads its keys (after the tick): they lose their clicks.
    #[listener(priority = 100)]
    fn client_tick_pre(&self, host: &mut dyn ClientHost, _: &mut ClientTickPreEvent) {
        SAID.lock().unwrap().0 += 1;
        if !locked() {
            return;
        }
        let mut took = false;
        for key in KEYS {
            while host.consume_click(TARGET, key) {
                took = true;
            }
        }
        if took {
            say(host);
        }
    }

    /// A menu Horizonmatica opened anyway (its own buttons elsewhere) closes again.
    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        if locked() && host.mod_screen() == Some(TARGET) {
            host.close_screen();
            say(host);
        }
    }

    /// The printer's clicks (its taps of the use button are over before the tick that carries
    /// them out, so the button is up): no closer together than the perk's tier lets. Stopped
    /// here nothing goes to the server; `RightClickBlock` is too late for that.
    #[listener(priority = 100)]
    fn interaction_key_mapping_triggered(&self, host: &mut dyn ClientHost, event: &mut InteractionKeyMappingTriggeredEvent) -> Flow {
        if event.key != InteractionKey::Use || !host.playing() || host.mapping("key.use").ok().flatten().is_none_or(|k| k.down) {
            return Flow::Continue;
        }
        let Some(tier) = client_perk_tier(PERK) else { return Flow::Continue };
        let now = SAID.lock().unwrap().0;
        let mut last = PRINTED.lock().unwrap();
        if may_print(tier.max(1), *last, now) {
            *last = now;
            return Flow::Continue;
        }
        event.swing_hand = false;
        Flow::Cancel
    }

    #[listener(priority = 100)]
    fn command(&self, host: &mut dyn ClientHost, event: &mut CommandEvent<'_>) -> Flow {
        if locked() && horizonmatica_command(event.command) {
            say(host);
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn client_packet(&self, _host: &mut dyn ClientHost, event: &mut ClientPacketEvent<'_>) {
        let Some(payload) = &event.packet.custom_payload else { return };
        if payload.channel == PERKS_CHANNEL {
            let perks = parse_perks(&payload.data);
            let mut state = PERK_STATE.lock().unwrap_or_else(|p| p.into_inner());
            state.known = true;
            state.perks = perks;
        }
    }

    fn client_disconnecting(&self, _host: &dyn ClientHost, _event: &mut ClientDisconnectingEvent) {
        reset_perks();
    }

    fn client_player_logging_out(&self, _host: &mut dyn ClientHost, _event: &mut ClientPlayerLoggingOutEvent) {
        reset_perks();
    }
}

#[cfg(test)]
mod tests {
    use super::PERK;
    use std::sync::{Mutex, MutexGuard};

    static TEST_LOCK: Mutex<()> = Mutex::new(());

    fn reset() -> MutexGuard<'static, ()> {
        let guard = TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        super::reset_perks();
        guard
    }

    #[test]
    fn pace() {
        let blocks = |tier: u32| {
            let mut last = 0;
            (1..=60u64).filter(|t| super::may_print(tier, last, *t).then(|| last = *t).is_some()).count()
        };
        assert_eq!([blocks(1), blocks(2), blocks(3)], [20, 30, 60]);
        assert!(!super::may_print(0, 0, 5));
    }

    #[test]
    fn commands() {
        assert!(super::horizonmatica_command("hm printer"));
        assert!(super::horizonmatica_command("/horizonmatica load x.litematic"));
        assert!(!super::horizonmatica_command("home"));
    }

    #[test]
    fn perk_list_parsing_and_unknown_state() {
        let _guard = reset();
        assert_eq!(super::client_perk_tier("printer"), None);

        let perks = super::parse_perks(b"progression:printer, progression:other#2,,lang:en_us");
        assert_eq!(perks, ["progression:printer", "progression:other#2", "lang:en_us"]);
        assert_eq!(super::tier_in(&perks, "printer"), 1);
        assert_eq!(super::tier_in(&perks, "other"), 2);
        assert_eq!(super::tier_in(&perks, "missing"), 0);

        assert!(super::parse_perks(&[0xff, 0xfe]).is_empty());
        assert_eq!(super::parse_perks(b",,"), Vec::<String>::new());
    }

    #[test]
    fn perk_tier_matching_matches_serverkeys_rules() {
        let perks: Vec<String> = [
            "progression:printer#2",
            "progression:printer#3",
            "progression:printer_extra#9",
            "progression:odd#abc",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();
        assert_eq!(super::tier_in(&perks, "printer"), 3);
        assert_eq!(super::tier_in(&perks, "printer_extra"), 9);
        assert_eq!(super::tier_in(&perks, "odd"), 1);
        assert_eq!(super::tier_in(&[], "printer"), 0);
    }

    #[test]
    fn cached_state_updates_and_resets() {
        let _guard = reset();
        {
            let mut state = super::PERK_STATE.lock().unwrap_or_else(|p| p.into_inner());
            state.known = true;
            state.perks = super::parse_perks(b"progression:lava_vision");
        }
        assert_eq!(super::client_perk_tier(PERK), Some(0));
        assert_eq!(super::client_perk_tier("lava_vision"), Some(1));

        super::reset_perks();
        assert_eq!(super::client_perk_tier("lava_vision"), None);
    }
}
