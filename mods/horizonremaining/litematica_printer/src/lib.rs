//! Litematica Printer: places what the schematic wants around the player.
pub mod bedrock;
pub mod breaker;
pub mod cache;
pub mod fake;
pub mod inputs;
pub mod inv;
pub mod msg;
pub mod opt;
pub mod printer;
pub mod redstone;
pub mod states;
pub mod sync;

use std::sync::Mutex;

use litematica::native_api::{Native, Used};
use litematica::tool::ToolMode;
use mod_api::Hooks;

use opt::{Get, o};

// ---- `AutoPrint`
struct Auto {
    tick: u64,
    ran: Option<(u64, Used)>,
}
static AUTO: Mutex<Auto> = Mutex::new(Auto { tick: 0, ran: None });
/// `AutoPrint.isEnabled`.
pub fn auto_enabled(n: &dyn Native) -> bool {
    o::PRINTER_AUTO_PRINT.on()
        && o::EASY_PLACE_MODE.on()
        && !o::PRINTER_OFF.on()
        && !o::PRINTER_ONLY_FAKE_ROTATION_MODE.on()
        && litematica::app::lock().mode != ToolMode::Rebuild
        && n.host().current_screen().is_none()
        && n.can_act()
}
/// `isPrintingHeld`.
pub fn printing(n: &dyn Native) -> bool {
    o::EASY_PLACE_MODE.on() && (auto_enabled(n) || o::EASY_PLACE_HOLD_ENABLED.on() && litematica::options::hotkeys::EASY_PLACE_ACTIVATION.held())
}
/// `onDoEasyPlaceAction`: instead of Litematica's own easy place; `None` leaves it to that.
/// `action` prints.
fn prints() -> bool {
    o::EASY_PLACE_MODE.on() && !o::PRINTER_OFF.on() && !o::PRINTER_ONLY_FAKE_ROTATION_MODE.on()
}
fn action(n: &mut dyn Native) -> Option<Used> {
    if o::PRINTER_ONLY_FAKE_ROTATION_MODE.on() {
        if o::USE_INVENTORY_CACHE.on() {
            o::USE_INVENTORY_CACHE.put_on(false);
        }
        return Some(printer::fake_only(n));
    }
    if o::PRINTER_OFF.on() {
        return None;
    }
    {
        let a = AUTO.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((t, r)) = a.ran.filter(|r| r.0 == a.tick) {
            let _ = t;
            return Some(r);
        }
    }
    let r = printer::action(n);
    let mut a = AUTO.lock().unwrap_or_else(|e| e.into_inner());
    a.ran = Some((a.tick, r));
    Some(r)
}
/// `printer$autoPrintTick`: true when the normal use tick is not to run.
fn use_tick(n: &mut dyn Native) -> bool {
    if !auto_enabled(n) || !litematica::st::ready() {
        return false;
    }
    if n.idle_hands() && !n.attack_down() {
        action(n);
    }
    true
}
/// The start of each client tick.
fn tick(n: &mut dyn Native) {
    // Litematica reads the game's blocks on its first tick.
    if !litematica::st::ready() {
        return;
    }
    AUTO.lock().unwrap_or_else(|e| e.into_inner()).tick += 1;
    {
        let now = n.host().client_session().client_level();
        let mut was = LEVEL.lock().unwrap_or_else(|e| e.into_inner());
        if *was != now {
            // `PacketSyncState` is reset on leaving a server, not between dimensions.
            if now.is_none() || was.is_none() {
                sync::reset();
            }
            *was = now;
            cache::world_changed();
            inv::world_changed();
            breaker::world_changed();
        }
    }
    bedrock::tick();
    if n.host().local_player().is_some() {
        inv::tick(n);
        breaker::tick(n);
    }
    fake::tick(n);
    msg::flush(n);
}
static LEVEL: Mutex<Option<mod_api::LevelRef>> = Mutex::new(None);

#[derive(Default)]
pub struct Printer;

#[mod_api::horizon_mod]
impl Hooks for Printer {
    fn client_setup(&self, _host: &mut dyn mod_api::ClientHost, _event: &mut mod_api::ClientSetupEvent) {
        litematica::printer::install(litematica::printer::Printer {
            action,
            use_tick,
            prints,
            tick,
            contents_differ: printer::contents_differ,
            hidden: inv::hidden,
            look: fake::sent_look,
            shown: fake::shown,
            clicked: inputs::clicked,
            acked: inv::acked,
            resolved: cache::resolved,
            slot_told: inv::slot_told,
            keep_slot: sync::keep,
            counts_states: sync::counts,
        });
    }
}
