//! ItemSwapper (tr7zw) 1.0.0-beta.4 for Horizon.
//! The native mod: the launcher compiles this crate against the pinned game and calls `hooks()`.

mod colors;
mod config;
mod config_screen;
mod geometry;
mod groups;
mod items;
mod list;
mod net;
mod overlay;
mod render;
mod server;
mod ui;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use mod_api::{
    self, ClientHost, CrosshairTarget, Flow, Hooks, IPayloadContext, IPayloadHandler, InteractionKey,
    ItemStack, KeyRegistration, PayloadBytes, PayloadHandleError, PayloadId, ServerHost, SettingSpec,
};

use config::PickBlockMode;
use ui::{Input, Open};

pub const MOD: &str = "itemswapper";
const CATEGORY: &str = "itemswapper";

/// For the mixins: the Mods page's Config button and the way back.
pub fn itemswapper_open_config() {
    config_screen::opened_from_mods_page();
}

pub fn itemswapper_leave_config() -> bool {
    config_screen::take_opened_from_mods_page()
}

/// For the creative mixin: the next creative give replaces what is in hand.
static OVERWRITE: AtomicBool = AtomicBool::new(false);

pub fn itemswapper_take_overwrite() -> bool {
    OVERWRITE.swap(false, Ordering::AcqRel)
}

pub fn itemswapper_wants_block_facts(states: usize) -> bool {
    colors::wants_facts(states)
}

pub fn itemswapper_set_block_facts(states: usize, facts: Vec<(String, bool, String)>) {
    colors::set_facts(states, facts);
}

mod creative {
    use super::*;

    /// `gameMode.handleCreativeModeItemAdd(stack, 36 + selected)`.
    pub fn overwrite(host: &mut dyn ClientHost, stack: ItemStack) {
        OVERWRITE.store(true, Ordering::Release);
        let _ = (host, &stack);
        OVERWRITE.store(false, Ordering::Release);
    }
}

struct Serverbound(&'static str);

impl IPayloadHandler for Serverbound {
    fn handle(&self, payload: PayloadBytes, context: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        let Ok(player) = context.player() else { return Ok(()) };
        let Ok(host) = context.server_host() else { return Ok(()) };
        if server::receive(host, player, self.0, &payload.0).is_none() {
            log::warn!("unreadable {} packet from a player", self.0);
        }
        Ok(())
    }
}

/// Whether the screen up is the mod's overlay or question (not its config screen).
fn overlay_showing(host: &dyn ClientHost, ui: &ui::Ui) -> bool {
    host.mod_screen() == Some(MOD) && ui.open.is_some()
}

/// `MovementInput`: the keys held keep walking while the overlay is up.
fn walk(host: &dyn ClientHost, event: &mut mod_api::MovementInputEvent) {
    if !config::general().allow_walking_with_ui || host.is_key_down("key.keyboard.f3") {
        return;
    }
    let held = |name: &str| matches!(host.mapping_physical_down(name), Ok(Some(true)));
    event.forward_key |= held("key.forward");
    event.backward_key |= held("key.back");
    event.left_key |= held("key.left");
    event.right_key |= held("key.right");
    event.jump |= held("key.jump");
    event.sneak |= held("key.sneak");
    event.sprint |= held("key.sprint");
}

/// `MinecraftMixin.pickBlockShulkerSupport`: true when the pick is taken over.
fn pick_block(host: &mut dyn ClientHost, ui: &mut ui::Ui) -> bool {
    if items::is_creative(host) {
        return false;
    }
    let mode = config::general().pickblock_on_tools_weapons;
    if mode != PickBlockMode::Allow {
        let held = items::id_of(host, items::main_hand(host).map(|s| s.item()));
        let tool = ui.shared.groups.list_of(&held).is_some_and(|l| {
            let id = ui.shared.groups.lists[l].id.as_str();
            id == "itemswapper:v2/weapons" || id == "itemswapper:v2/tools"
        });
        if tool {
            return mode == PickBlockMode::PreventOnTool;
        }
    }
    let picked = match host.crosshair_target() {
        Some(CrosshairTarget::Block { state, .. }) => colors::pick_item(host, state.block())
            .and_then(|item| items::default_stack(host, &item)),
        Some(CrosshairTarget::Entity { entity, .. }) => entity.pick_result(host),
        _ => None,
    };
    let Some(picked) = picked else { return false };
    let carried = items::inventory(host)
        .iter()
        .flatten()
        .any(|s| s.same_item(&picked) && s.same_components(&picked));
    if carried {
        return false;
    }
    let id = items::id_of(host, Some(picked.item()));
    items::grab(host, &ui.shared.groups, &ui.shared.session.received, &id, false);
    true
}

/// The storeaway key over a slot of the inventory screen.
fn store_hovered(host: &dyn ClientHost, ui: &ui::Ui, key: &str) {
    let bound = host.mod_key(MOD, ui::KEY_STORE_AWAY).is_some_and(|(k, _)| k == key);
    if !bound {
        return;
    }
    let Some(screen) = host.current_screen() else { return };
    if screen.id != "inventory" {
        return;
    }
    let menu = host.local_player().and_then(|p| p.container_menu(host));
    let Some(slot) = menu.and_then(|m| m.hovered_slot(host)) else { return };
    // Menu slot to inventory index; only occupied slots of the player's own.
    let slot = match slot {
        9..=35 => slot,
        36..=44 => slot - 36,
        _ => return,
    };
    if items::inventory(host).get(slot).is_some_and(Option::is_some) {
        items::send_empty_slot(host, &ui.shared.groups, slot);
    }
}

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn register(&self, r: &mut dyn mod_api::Registrar, _cx: &mod_api::RegistrationContext) {
        for (name, key) in [
            (ui::KEY_SWITCHER, "key.keyboard.r"),
            (ui::KEY_INVENTORY, "key.keyboard.unknown"),
            (ui::KEY_RESTOCK, "key.keyboard.unknown"),
            (ui::KEY_STORE_AWAY, "key.keyboard.unknown"),
        ] {
            r.register_key_mapping(KeyRegistration::new(name, key).label(name).category(CATEGORY));
        }
        if let Err(e) = r.register_setting(SettingSpec::toggle("config_screen", "text.itemswapper.title", true)) {
            log::warn!("no config button: {e:?}");
        }
        let mut handlers = r.payload_handlers();
        let mut registrar = handlers.registrar("1");
        // A Horizon client cannot send on a raw channel, so what it sends is declared as
        // optional payloads: servers without the mod never negotiate them.
        let mut to_server = registrar.optional();
        for channel in net::SERVERBOUND {
            to_server.play_to_server(PayloadId(channel.to_owned()), Arc::new(Serverbound(channel)));
        }
        for channel in net::CLIENTBOUND {
            registrar.play_raw(PayloadId(channel.to_owned()), None);
        }
    }

    fn client_tick_pre(&self, host: &mut dyn ClientHost, _event: &mut mod_api::ClientTickPreEvent) {
        ui::with(|ui| ui::tick(host, ui));
    }

    fn render_frame_post(&self, host: &mut dyn ClientHost, _event: &mut mod_api::RenderFramePostEvent) {
        config_screen::frame(host);
        ui::with(|ui| ui::frame(host, ui));
    }

    fn client_resources_reloaded(&self, host: &mut dyn ClientHost, _event: &mut mod_api::ClientResourcesReloadedEvent) {
        ui::with(|ui| ui::load(host, ui));
    }

    fn client_packet(&self, host: &mut dyn ClientHost, event: &mut mod_api::ClientPacketEvent<'_>) {
        let Some(payload) = &event.packet.custom_payload else { return };
        if payload.channel.starts_with("itemswapper:") {
            ui::with(|ui| ui::packet(host, ui, &payload.channel, &payload.data));
        }
    }

    fn client_disconnecting(&self, _host: &dyn ClientHost, _event: &mut mod_api::ClientDisconnectingEvent) {
        ui::with(|ui| {
            ui.open = None;
            ui.shared.session.reset();
        });
    }

    fn player_logged_in(&self, host: &mut dyn ServerHost, event: &mut mod_api::PlayerLoggedInEvent<'_>) {
        if let Some(player) = host.player(event.player) {
            server::joined(host, player);
        }
    }

    fn movement_input(&self, host: &dyn ClientHost, event: &mut mod_api::MovementInputEvent) {
        if ui::with(|ui| overlay_showing(host, ui)) == Some(true) {
            walk(host, event);
        }
    }

    fn interaction_key_mapping_triggered(
        &self,
        host: &mut dyn ClientHost,
        event: &mut mod_api::InteractionKeyMappingTriggeredEvent,
    ) -> Flow {
        if event.key != InteractionKey::PickBlock {
            return Flow::Continue;
        }
        match ui::with(|ui| pick_block(host, ui)) {
            Some(true) => Flow::Cancel,
            _ => Flow::Continue,
        }
    }

    fn screen_render_background(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenRenderBackgroundEvent<'_>) {
        if host.mod_screen() != Some(MOD) {
            return;
        }
        let Some([w, h]) = ui::gui_size(host) else { return };
        // `ItemSwapperUIAbstractInput.renderBlurredBackground`: the overlays don't blur.
        if config_screen::is_open(host) {
            event.draw.blur_behind();
        }
        event.draw.draw_menu_background([0.0, 0.0, w as f32, h as f32], host.local_player().is_some());
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
        if host.mod_screen() != Some(MOD) {
            return;
        }
        let mouse = event.screen.mouse;
        if config_screen::is_open(host) {
            config_screen::render(host, event.draw, mouse);
        } else {
            ui::with(|ui| ui::render(host, ui, event.draw, mouse));
        }
    }

    fn screen_mouse_button_pressed_pre(
        &self,
        host: &dyn ClientHost,
        e: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        if config_screen::is_open(host) {
            return config_screen::pressed(host, e.screen.mouse);
        }
        ui::with(|ui| ui::clicked(host, ui, e.button, e.screen.mouse)).unwrap_or(Flow::Continue)
    }

    fn screen_mouse_button_released_pre(
        &self,
        host: &dyn ClientHost,
        e: &mut mod_api::ScreenMouseButtonReleasedPreEvent<'_>,
    ) -> Flow {
        if config_screen::is_open(host) {
            return config_screen::released(host, e.screen.mouse);
        }
        Flow::Continue
    }

    fn screen_mouse_dragged_pre(
        &self,
        host: &dyn ClientHost,
        e: &mut mod_api::ScreenMouseDraggedPreEvent<'_>,
    ) -> Flow {
        if config_screen::is_open(host) {
            return config_screen::dragged(host, e.screen.mouse);
        }
        Flow::Continue
    }

    fn screen_mouse_scrolled_pre(
        &self,
        host: &dyn ClientHost,
        e: &mut mod_api::ScreenMouseScrolledPreEvent<'_>,
    ) -> Flow {
        if config_screen::is_open(host) {
            return config_screen::scrolled(host, e.screen.mouse, [e.scroll[0] as f32, e.scroll[1] as f32]);
        }
        let amount = f64::from(e.scroll[1]);
        ui::with(|ui| {
            if !overlay_showing(host, ui) {
                return Flow::Continue;
            }
            if amount != 0.0 && matches!(ui.open, Some(Open::List(_))) {
                ui::queue(ui, Input::Scroll(amount.signum()));
            }
            Flow::Cancel
        })
        .unwrap_or(Flow::Continue)
    }

    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> Flow {
        if config_screen::is_open(host) {
            return config_screen::key_pressed(&e.key);
        }
        ui::with(|ui| {
            // `ConfirmScreen`: Escape answers no.
            if overlay_showing(host, ui) && matches!(ui.open, Some(Open::Confirm { .. })) && e.key == "key.keyboard.escape"
            {
                ui::queue(ui, Input::Answer(false));
                return Flow::Cancel;
            }
            store_hovered(host, ui, &e.key);
            Flow::Continue
        })
        .unwrap_or(Flow::Continue)
    }
}
