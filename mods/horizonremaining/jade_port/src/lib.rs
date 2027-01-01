//! Unofficial Horizon adaptation of Jade 26.3.5 by Snownee (CC-BY-NC-SA-4.0).
use mod_api::*;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Once};

mod a11y;
mod access;
mod accessor;
mod api;
mod client;
mod commands;
mod config;
mod cx;
mod debug;
mod dump_table;
mod entries;
mod gui;
mod harvest;
mod json;
mod local_civil;
mod logger;
mod names;
mod net;
mod overlay;
mod render;
pub mod seen;
mod server;
mod sprite;
mod state;
mod state_item;
mod text;
mod theme;
mod trace;
mod track;
mod ui;
mod universal;
mod vanilla;

pub use accessor::Native;
pub use api::{Block, BlockPlugin, Tip, register_block};
pub use logger::connect as connect_log;
pub use trace::{BlockTarget, Clip, Shapes};

use config::{DisplayMode, Id, TtsMode};
use json::J;
pub use gui::{leave_to_mods, opened_from_mods, pauses};
use overlay::{Later, Over};
use text::{lit, tr};

pub const MOD: &str = "jade_port";
pub const KEY_CONFIG: &str = "config";
pub const KEY_OVERLAY: &str = "show_overlay";
pub const KEY_LIQUID: &str = "toggle_liquid";
pub const KEY_RECIPES: &str = "show_recipes";
pub const KEY_USES: &str = "show_uses";
pub const KEY_NARRATE: &str = "narrate";
pub const KEY_DETAILS: &str = "show_details";
/// The keys of `JadeClient.init` with their defaults.
pub const KEYS: [(&str, &str); 11] = [
    (KEY_CONFIG, "key.keyboard.keypad.0"),
    (KEY_OVERLAY, "key.keyboard.keypad.1"),
    (KEY_LIQUID, "key.keyboard.keypad.2"),
    (KEY_RECIPES, "key.keyboard.keypad.3"),
    (KEY_USES, "key.keyboard.keypad.4"),
    (KEY_NARRATE, "key.keyboard.keypad.5"),
    (KEY_DETAILS, "key.keyboard.left.shift"),
    ("profile.0", "key.keyboard.unknown"),
    ("profile.1", "key.keyboard.unknown"),
    ("profile.2", "key.keyboard.unknown"),
    ("profile.3", "key.keyboard.unknown"),
];

thread_local! {
    /// `PriorityStore.byKey`.
    pub static PRIORITIES: RefCell<HashMap<Id, i32>> = RefCell::default();
    /// Clicks of the mod's keys not handled yet, by index in `KEYS`.
    static CLICKS: Cell<[u32; 11]> = const { Cell::new([0; 11]) };
    /// The last frame's length in ticks and the partial tick.
    static FRAME: Cell<[f32; 2]> = const { Cell::new([0.0, 1.0]) };
    /// The hide lists wait for the registries: Horizon may not have them yet when the player logs in.
    static HIDE_LISTS_WAIT: Cell<bool> = const { Cell::new(false) };
}

/// `System.currentTimeMillis`.
pub(crate) fn now_ms() -> i64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    now.map_or(0, |d| d.as_millis() as i64)
}

/// `KeyMapping.isDown`.
pub(crate) fn key_down(h: &dyn ClientHost, name: &str) -> bool {
    h.mod_key(MOD, name).is_some_and(|(key, _)| h.is_key_down(&key))
}

pub(crate) fn dir() -> PathBuf {
    PathBuf::from("config/jade")
}

fn warn(lines: Vec<String>) {
    lines.into_iter().for_each(|l| log::warn!("{l}"));
}

/// The parts of `Jade.loadComplete` both sides have, once.
fn load_common() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        entries::load_disabled(&dir());
        warn(state::load(dir(), entries::entries()));
        warn(state::load_server_overrides(&dir()).into_iter().collect());
    });
}

/// `reloadOperations`: the hide lists need the registries.
pub(crate) fn load_hide_lists(h: &dyn ClientHost) {
    let wait = h.registry_entries("minecraft:block").is_none_or(|e| e.is_empty());
    HIDE_LISTS_WAIT.set(wait);
    if wait {
        return;
    }
    let ids = |registry: &str| -> Vec<String> {
        h.registry_entries(registry).unwrap_or_default().iter().map(ToString::to_string).collect()
    };
    let comment = h.translate("jade.ignore_list.comment").unwrap_or_else(|| "jade.ignore_list.comment".into());
    let mut log = Vec::new();
    let mut get = |file: &str, defaults: &[&str], registry: &str| {
        access::load_hide_list(&dir().join(file), defaults, &comment, &ids(registry), &mut log)
    };
    let entities = ["area_effect_cloud", "firework_rocket", "interaction", "text_display", "lightning_bolt"];
    let hidden = access::Hidden {
        blocks: get("hide-blocks.json", &["barrier"], "minecraft:block"),
        entities: get("hide-entities.json", &entities, "minecraft:entity_type"),
        effects: get("hide-mob-effects.json", &[], "minecraft:mob_effect"),
    };
    *access::HIDDEN.write().unwrap_or_else(|e| e.into_inner()) = Some(hidden);
    warn(log);
}

fn load_client(h: &dyn ClientHost) {
    load_common();
    let mut log = Vec::new();
    let extra: Vec<Id> = entries::rows().map(|r| accessor::id(r.key)).collect();
    let keys = entries::priorities();
    let order = access::sort_order(&dir().join("sort-order.json"), &keys, &extra, &mut log);
    *client::ORDER.write().unwrap_or_else(|e| e.into_inner()) = order;
    PRIORITIES.set(access::saved_priorities(&dir().join("sort-order.json"), keys));
    // `ThemeHelper`: the built-in themes, then those of resource packs.
    let mut themes = Vec::new();
    for file in h.list_resources(PackType::ClientResources, "jade_themes", ".json") {
        let path = file.path().strip_prefix("jade_themes/").and_then(|p| p.strip_suffix(".json"));
        let id = path.and_then(|p| Id::new(file.namespace(), p));
        let text = h.resource(PackType::ClientResources, &file).and_then(|b| String::from_utf8(b).ok());
        if let (Some(id), Some(text)) = (id, text) {
            themes.push((id, text));
        }
    }
    let changed = state::edit(|s| {
        let mut hash = s.root.history.themes_hash;
        let (changed, lines) = render::THEMES.with_borrow_mut(|t| t.load(themes, s.current_mut(), &mut hash));
        s.root.history.themes_hash = hash;
        log.extend(lines);
        changed
    });
    if changed == Some(true) {
        save();
    }
    warn(log);
}

pub(crate) fn save() {
    if let Some(Err(e)) = state::with(|s| s.save()) {
        log::error!("Failed to write config files: {e}");
    }
}

/// `Jade.invalidateConfig`, with the theme the file names.
pub(crate) fn invalidate_config() {
    warn(state::edit(state::State::invalidate).flatten().into_iter().collect());
    overlay::apply_theme();
}

/// `Jade.loadPlugins`: Jade's own are built in, so what they read is read again.
pub(crate) fn reload_plugins(h: &dyn ClientHost) {
    entries::load_disabled(&dir());
    warn(state::load(dir(), entries::entries()));
    load_client(h);
    load_hide_lists(h);
}

/// `ObjectRayTracing.fire` ahead of the tick; answers the block looked at and the one being mined.
pub fn trace_client(host: &dyn ClientHost, clip: Clip<'_>) -> [Option<[i32; 3]>; 2] {
    cx::scope(host, || {
        trace::fire(host, clip);
        let looked = match trace::target() {
            Some(trace::Target::Block(at)) => Some(at.pos),
            _ => None,
        };
        [looked, vanilla::breaking(host).map(|b| b.0)]
    })
}

/// `WailaTickHandler.tickClient`, called from the game (`src/mixin/client_tick.rs`).
pub fn tick_client(host: &dyn ClientHost, native: &dyn Native) {
    if HIDE_LISTS_WAIT.get() {
        load_hide_lists(host);
    }
    cx::scope(host, || overlay::with(|o| o.tick(host, native)));
}

/// `JadeClient.narrateKey`.
fn narrate_key(key: &str, on: bool) {
    if state::cfg().accessibility.narrate_keys {
        let line = text::i18n(&format!("narration.jade.key.{key}.{}", if on { "on" } else { "off" }));
        overlay::with(|o| o.narrate(line, false));
    }
}

fn key_name(h: &dyn ClientHost, name: &str) -> Text {
    let key = h.mod_key(MOD, name).map_or_else(|| "key.keyboard.unknown".into(), |k| k.0);
    match key.rsplit('.').next() {
        Some(last) if !text::has(&key) => lit(last.to_uppercase()),
        _ => tr(&key, []),
    }
}

/// `JadeClient.onKeyPressed`.
fn keys_pressed(h: &mut dyn ClientHost) {
    let clicks = CLICKS.replace([0; 11]);
    let count = |name: &str| KEYS.iter().position(|k| k.0 == name).map_or(0, |i| clicks[i]);
    let say = |lines: [Text; 2]| overlay::with(|o| o.later.extend(lines.map(Later::Say)));
    if count(KEY_CONFIG) > 0 {
        gui::open_config(h);
    }
    for _ in 0..count(KEY_OVERLAY) {
        let general = state::cfg().general.clone();
        if general.display_mode != DisplayMode::Toggle {
            continue;
        }
        let on = !general.display_tooltip;
        let hint = state::edit(|s| {
            s.current_mut().general.display_tooltip = on;
            !on && std::mem::take(&mut s.root.history.hint_overlay_toggle)
        });
        if hint == Some(true) {
            say([tr("toast.jade.toggle_hint.1", []), tr("toast.jade.toggle_hint.2", [key_name(h, KEY_OVERLAY)])]);
        }
        narrate_key("show_overlay", on);
        save();
    }
    for _ in 0..count(KEY_LIQUID) {
        let on = !state::cfg().general.should_display_fluids();
        state::edit(|s| s.current_mut().general.set_display_fluids(on));
        narrate_key("toggle_liquid", on);
        save();
    }
    for _ in 0..count(KEY_NARRATE) {
        if state::cfg().accessibility.tts_mode == TtsMode::Toggle {
            let hint = state::edit(|s| {
                let a = &mut s.current_mut().accessibility;
                a.enable_text_to_speech = !a.enable_text_to_speech;
                a.should_enable_tts() && std::mem::take(&mut s.root.history.hint_narrator_toggle)
            });
            if hint == Some(true) {
                say([tr("toast.jade.tts_hint.1", []), tr("toast.jade.tts_hint.2", [key_name(h, KEY_NARRATE)])]);
            }
            save();
        } else {
            overlay::with(|o| {
                if let Some(root) = o.root.clone() {
                    o.narrate_element(&root, false);
                }
            });
        }
    }
    if state::with(|s| s.root.enable_profiles) == Some(true) {
        for i in 0..4 {
            let name = format!("profile.{i}");
            for _ in 0..count(&name) {
                use_profile(i);
                if state::cfg().accessibility.narrate_keys {
                    let line = text::format_string("narration.jade.key.profile", &[format!("key.jade.{name}").into()]);
                    overlay::with(|o| o.narrate(line, false));
                }
            }
        }
    }
    // `lookupRecipes`: no recipe viewer of Java's list exists for Horizon.
}

/// `Jade.useProfile`.
pub(crate) fn use_profile(i: usize) {
    if let Some(Err(e)) = state::edit(|s| s.use_profile(i)) {
        log::error!("Failed to write config files: {e}");
    }
    overlay::apply_theme();
}

fn key_event(h: &dyn ClientHost, key: &str) {
    if h.current_screen().is_some() {
        return;
    }
    for (i, (name, _)) in KEYS.iter().enumerate() {
        if h.mod_key(MOD, name).is_some_and(|(k, _)| k == key && k != "key.keyboard.unknown") {
            let mut clicks = CLICKS.get();
            clicks[i] += 1;
            CLICKS.set(clicks);
        }
    }
}

/// What a resource reload does; the first load does the same.
fn reload(host: &dyn ClientHost) {
    cx::scope(host, || {
        sprite::forget();
        names::invalidate();
        harvest::invalidate();
        let language = host.client_session().client_language().unwrap_or_default();
        if let Err(e) = text::reload_languages(&language) {
            log::error!("Failed to load Jade language metadata: {e}");
        }
        text::reload_clean(|| {
            let mut stack = vec!["en_us"];
            stack.extend(Some(language.as_str()).filter(|l| *l != "en_us"));
            let kind = PackType::ClientResources;
            let files = stack.iter().flat_map(|l| host.list_resources(kind, "lang", &format!("/{l}.json")));
            files.flat_map(|id| host.resource_stack(kind, &id)).collect()
        });
        load_client(host);
        names::set_translated(state::cfg().plugin.get(&accessor::id("jade:mod_name.translated")));
    });
}

struct Serverbound(&'static str);

impl IPayloadHandler for Serverbound {
    fn handle(&self, payload: PayloadBytes, context: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        let Ok(player) = context.player() else { return Ok(()) };
        let Ok(host) = context.server_host() else { return Ok(()) };
        if server::receive(host, player, self.0, &payload.0).is_none() {
            log::debug!("nothing to answer to a {} packet", self.0);
        }
        Ok(())
    }
}

/// `appendModName`: the mod's name under an item's tooltip.
fn append_mod_name(h: &dyn ClientHost, stack: &ItemStack, elements: &mut Vec<TooltipElement>) {
    let cfg = state::cfg();
    if !cfg.general.item_mod_name_tooltip {
        return;
    }
    let style = || text::style_of(&cfg.item_mod_name_style);
    let creative = h.current_screen().is_some_and(|s| s.id == "creative");
    if !creative {
        elements.push(TooltipElement::Text(lit(names::mod_name_of_stack(stack)).with_style(style()), u32::MAX));
        return;
    }
    // Creative-tab listings are unavailable to this WASM build; conservatively add the mod name.
    let id = names::mod_id_of_item(stack);
    let name = names::full_name(&id).unwrap_or(id);
    elements.push(TooltipElement::Text(lit(name).with_style(style()), u32::MAX));
}

#[derive(Default)]
struct Jade;

#[mod_api::horizon_mod]
impl Hooks for Jade {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        logger::install();
        for (name, key) in KEYS {
            let label = format!("key.jade.{name}");
            r.register_key_mapping(KeyRegistration::new(name, key).label(&label).category("key.category.jade.main"));
        }
        match r.game_rule_int("jade:max_position_deviation", "minecraft:misc", 21, 0, 1000) {
            Ok(key) => drop(server::MAX_POSITION_DEVIATION.set(key)),
            Err(e) => log::error!("no game rule: {e:?}"),
        }
        if let Err(e) = r.register_setting(SettingSpec::toggle("config_screen", "jade.configuration", true)) {
            log::warn!("no config button: {e:?}");
        }
        let mut handlers = r.payload_handlers();
        let mut registrar = handlers.registrar("1");
        // A Horizon client cannot send on a raw channel: see `_unlock-wanted.md`.
        let mut to_server = registrar.optional();
        for channel in net::SERVERBOUND {
            to_server.play_to_server(PayloadId(channel.to_owned()), Arc::new(Serverbound(channel)));
        }
        for channel in net::CLIENTBOUND {
            registrar.play_raw(PayloadId(channel.to_owned()), None);
        }
    }

    fn register_gui_layers(&self, _cx: &RegistrationContext, event: &mut RegisterGuiLayersEvent<'_>) {
        event.layers.push(GuiLayer { id: "jade:main".into(), placement: GuiLayerPlacement::AboveAll });
    }

    fn client_resources_reloaded(&self, host: &mut dyn ClientHost, _event: &mut ClientResourcesReloadedEvent) {
        reload(host);
    }

    fn server_about_to_start(&self, _host: &mut dyn ServerHost, _event: &mut ServerAboutToStartEvent) {
        load_common();
    }

    fn client_player_logging_in(&self, host: &mut dyn ClientHost, _event: &mut ClientPlayerLoggingInEvent) {
        load_hide_lists(host);
        harvest::invalidate();
        let hello = Compound::from([("version".into(), Tag::String(net::PROTOCOL.into()))]);
        net::to_server(host, net::HELLO, hello);
    }

    fn register_client_commands(&self, _host: &mut dyn ClientHost, event: &mut RegisterClientCommandsEvent<'_>) {
        event.commands.extend(commands::CLIENT.map(Command::new));
    }

    fn command(&self, host: &mut dyn ClientHost, event: &mut CommandEvent<'_>) -> Flow {
        if commands::client(host, event.command) { Flow::Cancel } else { Flow::Continue }
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        event.commands.extend(commands::SERVER.map(|c| Command::op(c, 2)));
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        if commands::server(host, event.command) { Flow::Cancel } else { Flow::Continue }
    }

    fn client_disconnecting(&self, host: &dyn ClientHost, _event: &mut ClientDisconnectingEvent) {
        cx::scope(host, || overlay::with(overlay::Overlay::disconnect));
        state::set_server_config(&J::Obj(Vec::new()));
    }

    fn client_packet(&self, host: &mut dyn ClientHost, event: &mut ClientPacketEvent<'_>) {
        let Some(payload) = &event.packet.custom_payload else { return };
        let data = payload.channel.starts_with("jade:").then_some(&payload.data);
        let Some(data) = data else { return };
        cx::scope(host, || match payload.channel.as_str() {
            net::DATA => {
                if let Some(c) = net::read(data) {
                    overlay::with(|o| o.set_data(c));
                }
            }
            net::WELCOME => {
                let Some(c) = net::read(data) else { return };
                overlay::with(|o| o.server_connected = true);
                if let Some(Tag::List(l)) = accessor::field(&c, "shearable") {
                    harvest::set_shearable(l.iter().filter_map(names::tag_str));
                }
                let config = accessor::field(&c, "config").and_then(names::tag_str).unwrap_or_default();
                let config = J::parse(&config).unwrap_or(J::Obj(Vec::new()));
                state::set_server_config(&config);
                log::info!("Received config from the server: {config:?}");
            }
            net::SHOW => {
                let show = data.first() == Some(&1);
                log::info!("Received request from the server to {} overlay", if show { "show" } else { "hide" });
                state::edit(|s| s.current_mut().general.display_tooltip = show);
                save();
            }
            _ => {}
        });
    }

    fn player_leaving(&self, _host: &mut dyn ServerHost, event: &mut PlayerLeavingEvent<'_>) {
        server::left(event.player);
    }

    fn input_key(&self, host: &mut dyn ClientHost, event: &mut InputKeyEvent<'_>) {
        if event.action == KeyAction::Press {
            key_event(host, event.key);
        }
    }

    fn mouse_button_post(&self, host: &mut dyn ClientHost, event: &mut MouseButtonPostEvent) {
        if event.pressed {
            let name = match event.button {
                0 => "key.mouse.left".into(),
                1 => "key.mouse.right".into(),
                2 => "key.mouse.middle".into(),
                n => format!("key.mouse.{}", n + 1),
            };
            key_event(host, &name);
        }
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        keys_pressed(host);
    }

    fn render_fog(&self, _host: &dyn ClientHost, event: &mut RenderFogEvent<'_>) {
        overlay::with(|o| o.fog = [event.fog.render_distance_start, event.fog.render_distance_end]);
    }

    fn render_frame_post(&self, host: &mut dyn ClientHost, event: &mut RenderFramePostEvent) {
        // The client session is not readable in `client_setup`.
        static FIRST: Once = Once::new();
        FIRST.call_once(|| reload(host));
        FRAME.set([event.elapsed.as_secs_f32() * 20.0, event.world_partial_tick]);
        gui::run(host);
        for l in overlay::with(|o| std::mem::take(&mut o.later)) {
            let done = match l {
                Later::Narrate(s) => host.narrate(&lit(s), Narration::Now).err().map(|e| format!("{e:?}")),
                Later::Say(t) => host.chat_line(t).err().map(|e| format!("{e:?}")),
            };
            if let Some(e) = done {
                log::debug!("not said: {e}");
            }
        }
    }

    fn screen_render_post(&self, host: &dyn ClientHost, e: &mut ScreenRenderPostEvent<'_>) {
        gui::render(host, e.draw, e.screen.mouse, FRAME.get());
    }

    fn screen_mouse_button_pressed_pre(
        &self,
        host: &dyn ClientHost,
        e: &mut ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        gui::mouse_clicked(host, e.screen.mouse, e.button, e.modifiers)
    }

    fn screen_mouse_button_released_pre(
        &self,
        host: &dyn ClientHost,
        _e: &mut ScreenMouseButtonReleasedPreEvent<'_>,
    ) -> Flow {
        gui::mouse_released(host)
    }

    fn screen_mouse_dragged_pre(&self, host: &dyn ClientHost, e: &mut ScreenMouseDraggedPreEvent<'_>) -> Flow {
        gui::mouse_dragged(host, e.screen.mouse, e.button, e.modifiers)
    }

    fn screen_mouse_scrolled_pre(&self, host: &dyn ClientHost, e: &mut ScreenMouseScrolledPreEvent<'_>) -> Flow {
        gui::mouse_scrolled(host, e.screen.mouse, e.scroll[1] as f32)
    }

    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, e: &mut ScreenKeyPressedPreEvent<'_>) -> Flow {
        gui::key_pressed(host, e.key, e.modifiers)
    }

    fn screen_key_released_pre(&self, host: &dyn ClientHost, e: &mut ScreenKeyReleasedPreEvent<'_>) -> Flow {
        gui::key_released(host, e.key, e.modifiers)
    }

    fn screen_char_typed_pre(&self, host: &dyn ClientHost, e: &mut ScreenCharTypedPreEvent<'_>) -> Flow {
        gui::char_typed(host, e.c)
    }

    fn screen_closing(&self, _host: &dyn ClientHost, _event: &mut ScreenClosingEvent<'_>) {
        gui::closed();
    }

    fn gui_layer_pre(&self, _host: &dyn ClientHost, event: &mut GuiLayerPreEvent<'_>) -> Flow {
        if event.layer == "minecraft:boss_overlay" && overlay::with(|o| o.hides_boss_bar()) {
            event.cancelled = true;
        }
        Flow::Continue
    }

    fn gui_layer_draw(&self, host: &dyn ClientHost, event: &mut GuiLayerDrawEvent<'_>) {
        if event.layer != "jade:main" {
            return;
        }
        let [delta, partial] = FRAME.get();
        cx::scope(host, || {
            overlay::with(|o| {
                let screen = host.current_screen().is_some();
                if screen && (o.over != Over::Nothing || !overlay::before_gui(host)) {
                    return;
                }
                o.frame(host, event.draw, delta, partial, tab_list(host));
            });
        });
    }

    fn render_tooltip_gather_components(
        &self,
        host: &dyn ClientHost,
        event: &mut RenderTooltipGatherComponentsEvent<'_>,
    ) -> Flow {
        cx::scope(host, || append_mod_name(host, event.stack, event.elements));
        Flow::Continue
    }
}

/// `PlayerTabOverlay.visible`.
fn tab_list(h: &dyn ClientHost) -> bool {
    h.mapping_physical_down("key.playerlist") == Ok(Some(true))
        && h.client_session().client_tab_list().is_some_and(|l| l.entries.len() > 1)
}
