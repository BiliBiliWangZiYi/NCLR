//! Villager Trade Reroller for Horizon: a translation of Joplayz's villager-reroll 4.1 (MIT).
//!
//! Java classes and their Rust counterparts:
//! - `VillagerRerollClient`: this file.
//! - `RerollerConfig`, `SearchTarget`, `WishlistStore`, `ConfigFiles`: `config.rs`.
//! - `RerollController`, `RerollState`, `SessionStats`: `controller.rs`.
//! - `QuickSetup`, `MerchantSearch`: `setup.rs`.
//! - `TradeMatcher`, `TradeUtil`: `trade.rs`; `SearchNames`, `TradeCatalog`, `Text`, `Workstation`: `names.rs`.
//! - `RerollerHud`: `hud.rs`; the screens: `screens/`.
//! - `MerchantOffersPacketMixin` and the game calls the classes make: `src/mixin/`, `src/native/access.rs`.
//!
//! The mod id is `villager` so that the config file keeps its name (`villager-reroll.json`): a Horizon
//! mod may only write config files that start with its id, and ids cannot hold a hyphen.

pub mod access;
pub mod config;
mod controller;
mod hud;
pub mod names;
mod screens;
mod setup;
mod trade;
#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};

pub use access::Access;
use access::{ScreenKind, Villager};
use mod_api::{
    ClientHost, ClientTickPostEvent, Flow, GuiLayer, GuiLayerDrawEvent, GuiLayerPlacement, Hooks, KeyRegistration,
    ModToast, SettingSpec, RegisterGuiLayersEvent, Registrar, RegistrationContext, ScreenCharTypedPreEvent,
    ScreenKeyPressedPreEvent, ScreenMouseButtonPressedPreEvent, ScreenMouseButtonReleasedPreEvent,
    ScreenMouseDraggedPreEvent, ScreenMouseScrolledPreEvent, ScreenRenderPostEvent, SoundPlay, SoundSource, Text,
};

pub const MOD_ID: &str = "villager";
const HUD_LAYER: &str = "villager:reroller_hud";

/// `key.villager-reroll.<id>` and its default.
const KEYS: [(&str, &str); 5] = [
    ("start_stop", "key.keyboard.j"),
    ("emergency_stop", "key.keyboard.k"),
    ("set_position", "key.keyboard.l"),
    ("open_config", "key.keyboard.n"),
    ("next_hud_page", "key.keyboard.h"),
];

/// Host calls a hook makes for the logic (chat, toasts, sounds and files belong to the calling mod).
pub(crate) enum Effect {
    Chat(Text),
    Toast(String),
    Sound([f64; 3]),
    Save,
}

/// A screen the logic asked for.
pub(crate) enum Open {
    List,
    Results,
    Setup(Villager, Vec<setup::Candidate>),
}

#[derive(Default)]
pub(crate) struct Data {
    pub config: config::Config,
    pub controller: controller::Controller,
    pub setup: setup::QuickSetup,
    pub search: setup::MerchantSearch,
    pub effects: Vec<Effect>,
    pub open: Option<Open>,
    /// `OffersStore.containerId` of the last offers packet.
    pub offers_container: Option<i32>,
    pub last_offer_seen: String,
    /// The bound inputs of `KEYS`.
    pub keys: Vec<String>,
    pub hud: hud::Hud,
    pub in_world: bool,
}

impl Data {
    /// `KeyMapping.getTranslatedKeyMessage`.
    pub fn key_name(&self, host: &dyn ClientHost, id: &str) -> String {
        let at = KEYS.iter().position(|(k, _)| *k == id).unwrap_or(0);
        let input = self.keys.get(at).map_or(KEYS[at].1, String::as_str);
        host.translate(input).unwrap_or_else(|| {
            let last = input.strip_prefix("key.keyboard.").unwrap_or(input);
            last.to_uppercase().replace('.', " ")
        })
    }
}

#[derive(Default)]
struct App {
    loaded: bool,
    data: Data,
    screens: screens::Stack,
    /// The mod screen was asked for and has not opened yet.
    opening: bool,
    was_merchant: bool,
}

thread_local! {
    static APP: RefCell<App> = RefCell::new(App::default());
}

/// Whether the screen was opened by the Config button, so that closing it goes back there.
static FROM_MODS_PAGE: AtomicBool = AtomicBool::new(false);

/// `ModMenuIntegration`: the Config button opened the mod screen.
pub fn opened_from_mods_page() {
    FROM_MODS_PAGE.store(true, Ordering::Relaxed);
    with(|app| app.data.open = Some(Open::List));
}

/// Whether closing goes back to the Mods page; `setScreen(null)` takes this first.
pub fn take_opened_from_mods_page() -> bool {
    FROM_MODS_PAGE.swap(false, Ordering::Relaxed)
}

/// Whether the open screen of this mod pauses a single-player game (`Screen.isPauseScreen`).
static PAUSES: AtomicBool = AtomicBool::new(false);

pub fn screen_pauses() -> bool {
    PAUSES.load(Ordering::Relaxed)
}

/// Runs `f` on the mod's state, unless a game call made from inside it came back here.
fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|app| app.try_borrow_mut().ok().map(|mut app| f(&mut app)))
}

/// The `END_CLIENT_TICK` listener, run by `src/mixin/client_tick.rs`.
pub fn end_client_tick(game: &mut dyn Access) {
    with(|app| {
        if !app.loaded {
            return;
        }
        app.data.keys = KEYS.iter().map(|(id, _)| game.vr_key(id)).collect();
        app.data.hud.hidden = game.vr_hud_hidden();
        app.data.in_world = game.vr_player().is_some();
        // `Screen.tick` of the open screens comes before the mod's end of tick.
        app.screens.tick(&mut app.data, game);
        mod_tick(app, game);
        merchant_panel(app, game);
        apply_screens(app, game);
    });
}

fn mod_tick(app: &mut App, game: &mut dyn Access) {
    let data = &mut app.data;
    while game.host_mut().consume_click(MOD_ID, "next_hud_page") {
        data.hud.next_page();
    }
    setup::tick(data, game);
    setup::search_tick(data, game);
    if game.vr_player().is_none() {
        controller::on_disconnect(data, game);
        return;
    }
    while game.host_mut().consume_click(MOD_ID, "start_stop") {
        controller::toggle_start_stop(data, game);
    }
    while game.host_mut().consume_click(MOD_ID, "emergency_stop") {
        controller::emergency_stop(data, game);
    }
    while game.host_mut().consume_click(MOD_ID, "set_position") {
        setup::from_crosshair(data, game);
    }
    while game.host_mut().consume_click(MOD_ID, "open_config") {
        controller::pause_for_config(data, game);
        data.open = Some(if data.config.targets.iter().any(|t| t.status == config::Status::Found) {
            Open::Results
        } else {
            Open::List
        });
    }
    controller::tick(data, game);
}

/// `ScreenEvents.AFTER_INIT` and `remove` for the merchant screen.
fn merchant_panel(app: &mut App, game: &mut dyn Access) {
    let merchant = game.vr_screen() == ScreenKind::Merchant;
    if merchant && !app.was_merchant {
        app.screens.merchant_opened(&app.data, game);
    } else if !merchant {
        app.screens.merchant_closed();
    }
    app.was_merchant = merchant;
    app.screens.panel_tick(&mut app.data, game);
}

fn apply_screens(app: &mut App, game: &mut dyn Access) {
    if let Some(open) = app.data.open.take() {
        app.screens.open(open);
    }
    app.screens.prepare(&mut app.data, game);
    let open = game.host_mut().mod_screen() == Some(MOD_ID);
    if app.screens.is_empty() {
        app.opening = false;
        if open {
            game.host_mut().mod_screen_close(MOD_ID);
        }
    } else if !open {
        if app.screens.take_new() || app.opening {
            app.opening = true;
            // Another screen (the Mods page's) has to go first.
            if game.vr_screen() == ScreenKind::Other {
                game.host_mut().close_screen();
            }
            if game.vr_screen() == ScreenKind::None && game.host_mut().mod_screen_open(MOD_ID) {
                app.opening = false;
            }
        } else {
            // Escape was handled by the screens, so another screen replaced this one.
            take_opened_from_mods_page();
            app.screens.clear();
        }
    } else {
        app.screens.take_new();
        app.opening = false;
    }
    PAUSES.store(app.screens.pauses(), Ordering::Relaxed);
}

/// `MerchantOffersPacketMixin`: offers arrived for menu `container`.
pub fn offers_received(container: i32) {
    with(|app| app.data.offers_container = Some(container));
}

/// `UseEntityCallback`: the player used entity `id`.
pub fn used_entity(game: &mut dyn Access, id: u32) {
    let villager = game.vr_villagers().iter().any(|v| v.id == id).then_some(id);
    let world = game.vr_world();
    with(|app| app.data.search.interacted(villager, world));
}

/// `UseBlockCallback`: the player used the block at `pos` on `face` with `item` in hand.
pub fn used_block(game: &mut dyn Access, pos: [i32; 3], face: [i32; 3], item: &str) {
    with(|app| setup::used_block(&mut app.data, game, pos, face, item));
}

fn flush(app: &mut App, host: &mut dyn ClientHost) {
    for effect in std::mem::take(&mut app.data.effects) {
        match effect {
            Effect::Chat(line) => {
                if let Err(e) = host.chat_line(line) {
                    eprintln!("[Reroller] chat line refused: {e:?}");
                }
            }
            Effect::Toast(text) => {
                let mut toast = ModToast::new(Text::translate("villager-reroll.hud.found", Vec::new()));
                toast.description = Some(Text::literal(text));
                toast.token = Some("7000".into());
                if let Err(e) = host.add_toast(toast) {
                    eprintln!("[Reroller] toast refused: {e:?}");
                }
            }
            Effect::Sound(at) => {
                let sound = SoundPlay::at("minecraft:entity.experience_orb.pickup", SoundSource::Players, at);
                host.play_local_sound(&sound, 0);
            }
            Effect::Save => app.data.config.save(host),
        }
    }
}

#[derive(Default)]
struct VillagerReroll;

#[mod_api::horizon_mod]
impl Hooks for VillagerReroll {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        // `ModMenuIntegration`: the Config button of the mod's entry in Options > Mods. Horizon only
        // offers that button to a mod with a setting; the page it would open is the screen instead.
        if let Err(e) = r.register_setting(SettingSpec::toggle("config_screen", "villager-reroll.screen.title", true)) {
            eprintln!("[Reroller] config setting refused: {e:?}");
        }
        for (id, key) in KEYS {
            r.register_key_mapping(
                KeyRegistration::new(id, key)
                    .label(&format!("key.villager-reroll.{id}"))
                    .category("key.category.villager-reroll.villager_reroller"),
            );
        }
    }

    fn register_gui_layers(&self, _context: &RegistrationContext, event: &mut RegisterGuiLayersEvent<'_>) {
        event.layers.push(GuiLayer {
            id: HUD_LAYER.into(),
            placement: GuiLayerPlacement::Below("minecraft:chat".into()),
        });
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        with(|app| {
            if !app.loaded {
                app.data.config = config::Config::load(host);
                app.loaded = true;
            }
            flush(app, host);
        });
    }

    fn gui_layer_draw(&self, host: &dyn ClientHost, event: &mut GuiLayerDrawEvent<'_>) {
        if event.layer != HUD_LAYER {
            return;
        }
        with(|app| {
            if !app.screens.positioning_hud() {
                hud::extract(&mut app.data, host, event.draw);
            }
        });
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        let mine = event.screen.id == "mod" && host.mod_screen() == Some(MOD_ID);
        let mouse = event.screen.mouse;
        with(|app| {
            if mine {
                app.screens.render(&mut app.data, host, event.draw, mouse);
            } else {
                app.screens.render_panel(&app.data, host, event.draw, mouse);
            }
        });
    }

    fn screen_mouse_button_pressed_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        let (mine, at) = (event.screen.id == "mod" && host.mod_screen() == Some(MOD_ID), event.screen.mouse);
        flow(with(|app| app.screens.mouse_pressed(mine, host, &mut app.data, at, event.button, event.modifiers)))
    }

    fn screen_mouse_button_released_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
        let (mine, at) = (event.screen.id == "mod" && host.mod_screen() == Some(MOD_ID), event.screen.mouse);
        flow(with(|app| app.screens.mouse_released(mine, &mut app.data, host, at, event.button)))
    }

    fn screen_mouse_dragged_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseDraggedPreEvent<'_>) -> Flow {
        let (mine, at) = (event.screen.id == "mod" && host.mod_screen() == Some(MOD_ID), event.screen.mouse);
        flow(with(|app| app.screens.mouse_dragged(mine, host, &mut app.data, at, event.button)))
    }

    fn screen_mouse_scrolled_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseScrolledPreEvent<'_>) -> Flow {
        let mine = event.screen.id == "mod" && host.mod_screen() == Some(MOD_ID);
        let (at, by) = (event.screen.mouse, event.scroll[1] as f32);
        flow(with(|app| app.screens.scrolled(mine, host, at, by)))
    }

    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, event: &mut ScreenKeyPressedPreEvent<'_>) -> Flow {
        let mine = event.screen.id == "mod" && host.mod_screen() == Some(MOD_ID);
        flow(with(|app| app.screens.key_pressed(mine, host, &mut app.data, event.key, event.modifiers)))
    }

    fn screen_char_typed_pre(&self, host: &dyn ClientHost, event: &mut ScreenCharTypedPreEvent<'_>) -> Flow {
        let mine = event.screen.id == "mod" && host.mod_screen() == Some(MOD_ID);
        flow(with(|app| app.screens.char_typed(mine, host, &mut app.data, event.c)))
    }

}

fn flow(taken: Option<bool>) -> Flow {
    if taken == Some(true) { Flow::Cancel } else { Flow::Continue }
}
