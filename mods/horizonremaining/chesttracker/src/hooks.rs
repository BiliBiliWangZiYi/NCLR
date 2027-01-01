//! `ChestTracker.onInitializeClient`, `WhereIsItClient`, `WhereIsIt.onInitialize` and the mixins:
//! what each event of the game does.
use crate::config::{ct, wii};
use crate::gps::Coordinate;
use crate::gui::gfx::MouseEvent;
use crate::gui::{self, MOD, button};
use crate::providers::{self, BlockSource, Closing, EntityInteraction, Last, Location, Provider};
use crate::util::lit;
use crate::wii::{client, command, displays, net, render, server};
use crate::{Later, OPEN_OVER, Over, PARENT, cx, integrity, labels, later, settings, storage};
use mod_api::*;
use std::cell::{Cell, RefCell};
use std::sync::Arc;

const OPEN_GUI: &str = "open_gui";
const SEARCH: &str = "search";

/// What the game's code tells once a tick.
#[derive(Default)]
struct View {
    hud_hidden: bool,
    typing: bool,
    ghosts: Vec<ItemStack>,
}
/// A name about to be drawn in the world.
#[derive(Clone)]
pub struct WorldLabel {
    pub text: Text,
    pub background: WorldDepth,
}

thread_local! {
    static VIEW: RefCell<View> = RefCell::default();
    static LABEL: RefCell<Option<WorldLabel>> = const { RefCell::new(None) };
    static CLICKS: Cell<[u32; 2]> = const { Cell::new([0; 2]) };
    /// The stacks of both hands as the last block was clicked with them.
    static HELD: RefCell<[Option<ItemStack>; 2]> = const { RefCell::new([None, None]) };
    /// `CTTitleOverrideDuck`: the name a container was given, and its own title.
    static TITLE: RefCell<(Option<String>, Option<Text>)> = const { RefCell::new((None, None)) };
    /// `shouldSkipProviderForNextGuiClose`.
    static SKIP: Cell<bool> = const { Cell::new(false) };
    static TOOLTIP: RefCell<Option<Text>> = const { RefCell::new(None) };
    static QUIT: Cell<bool> = const { Cell::new(false) };
}

const LABEL_NAME: &str = "chesttracker:label";

pub fn set_game_view(hud_hidden: bool, typing: bool, ghosts: Vec<ItemStack>) {
    VIEW.set(View { hud_hidden, typing, ghosts });
}
pub fn world_label(name: &str) -> Option<WorldLabel> {
    if name == LABEL_NAME { LABEL.with_borrow(Clone::clone) } else { None }
}
/// The title a container's screen shows instead of its own.
pub fn title_override() -> Option<String> {
    TITLE.with_borrow(|t| t.0.clone())
}

fn ours(h: &dyn ClientHost) -> bool {
    h.mod_screen().as_deref() == Some(MOD)
}
fn mouse(at: [f32; 2], button: i32, modifiers: u32) -> MouseEvent {
    MouseEvent { x: f64::from(at[0]), y: f64::from(at[1]), button: button.max(0) as u32, modifiers }
}
fn flow(handled: bool) -> Flow {
    if handled { Flow::Cancel } else { Flow::Continue }
}
/// `KeyMapping.matches`.
fn is_key(h: &dyn ClientHost, name: &str, key: &str) -> bool {
    h.mod_key(MOD, name).is_some_and(|(k, _)| k == key && k != "key.keyboard.unknown")
}

fn key_event(h: &dyn ClientHost, key: &str) {
    if h.current_screen().is_some() {
        return;
    }
    let mut clicks = CLICKS.get();
    for (i, name) in [OPEN_GUI, SEARCH].into_iter().enumerate() {
        clicks[i] += u32::from(is_key(h, name, key));
    }
    CLICKS.set(clicks);
}

/// `openInGame`.
fn open_main(h: &mut dyn ClientHost) {
    let screen = h.current_screen().map(|s| s.id.to_owned());
    let menu = h.screen_menu().is_some();
    let own = match screen.as_deref() {
        Some("creative") => Some(Over::Creative),
        Some("inventory") if !remote_menu() => Some(Over::Inventory),
        _ => None,
    };
    PARENT.set(own.unwrap_or(Over::Game));
    if own.is_some() {
        gui::open_main(h);
        OPEN_OVER.set(own);
        return;
    }
    let opened = if menu && screen.is_some() { open_over_menu(h) } else { h.mod_screen_open(MOD) };
    if opened {
        gui::open_main(h);
    }
}
/// The mod's screen in place of a container's, whose menu stays open. Horizon announces no closing
/// for it, unlike `Screen.removed`.
fn open_over_menu(h: &mut dyn ClientHost) -> bool {
    remember_slots(h);
    let opened = h.mod_screen_open_over_menu(MOD);
    if opened {
        let h: &dyn ClientHost = h;
        cx::scope(h, || container_closed(h));
    }
    opened
}
/// Whether the inventory screen shows a container of the server and not the player's own.
fn remote_menu() -> bool {
    OPEN.with_borrow(|o| o.as_ref().is_some_and(|o| o.remote))
}
/// The container screen that shows.
struct Open {
    class: String,
    remote: bool,
    closing: Option<Closing>,
}
thread_local! {
    static OPEN: RefCell<Option<Open>> = const { RefCell::new(None) };
}

/// `Player.closeContainer`.
fn close_all(h: &mut dyn ClientHost) {
    if h.local_player().is_none() || h.current_screen().is_none() {
        return;
    }
    if ours(h) {
        PARENT.set(Over::Game);
        gui::removed();
        settings::removed();
        h.mod_screen_close(MOD);
    }
    if h.current_screen().is_some() {
        h.close_screen();
    }
}

/// "Close Minecraft": leaves the world, saving it, then quits from the title.
fn quit(h: &mut dyn ClientHost) {
    if h.local_player().is_some() {
        let _ = h.disconnect(None);
    } else if matches!(h.request_title(TitleRequest::Quit), NativeTitleResult::Queued) {
        QUIT.set(false);
    } else {
        let _ = h.request_title(TitleRequest::MainPage);
    }
}

/// What was asked for while the host was shared.
fn run_later(h: &mut dyn ClientHost) {
    for l in crate::take_later() {
        match l {
            Later::Chat(line) => {
                if let Err(e) = h.chat_line(line) {
                    log::debug!("not said: {e:?}");
                }
            }
            Later::CloseScreen => close_all(h),
            Later::Quit => QUIT.set(true),
            Later::OpenMain => open_main(h),
            Later::Toast(t) => {
                crate::toast::send(h, t);
            }
            Later::Rename(l) => rename(h, l),
        }
    }
    if QUIT.get() {
        quit(h);
    }
    if gui::take_config() {
        settings::open();
    }
    if ours(h) && !settings::is_open() && (gui::take_close() || !gui::is_open()) {
        h.mod_screen_close(MOD);
    }
}

/// The rename button of a container.
fn rename(h: &mut dyn ClientHost, location: Location) {
    let Some(screen) = cx::scope(h, || cx::host(|h| gui::rename::Rename::new(h, location.clone()))).flatten() else {
        return;
    };
    SKIP.set(true);
    PARENT.set(Over::Game);
    if open_over_menu(h) {
        button::restore(location);
        gui::show(gui::Screen::Rename(screen));
    } else {
        SKIP.set(false);
    }
}

/// `ScreenEvents.BEFORE_INIT` and `AFTER_INIT` of a container's screen.
fn screen_init(h: &dyn ClientHost, view: &ScreenView) {
    let Some(class) = button::class_of(view).filter(|_| h.local_player().is_some()) else { return };
    OPEN.set(Some(Open { class, remote: view.menu.is_some(), closing: None }));
    TITLE.with_borrow_mut(|t| {
        if t.0.is_none() {
            t.1 = view.title.cloned();
        }
    });
    let target = providers::screen_open(h);
    if providers::current().is_some() && ct().gui.use_custom_name_in_g_u_is {
        if let Some(l) = &target {
            let name = storage::with_bank(|b| {
                b.keys.get(&l.key).map(|k| k.overrides.get(&l.pos).and_then(|o| o.custom_name.clone()))
            });
            if let Some(Some(name)) = name {
                TITLE.with_borrow_mut(|t| t.0 = name);
            }
        }
    }
    remember_slots(h);
    button::screen_init(h, view, screen_size(h), target);
}
/// The scaled window, as the last screen drew it.
fn screen_size(_h: &dyn ClientHost) -> [i32; 2] {
    // Physical window size is unavailable to WASM mods.
    [0, 0]
}

/// `ScreenEvents.remove`.
fn screen_closing(h: &dyn ClientHost, view: &ScreenView) {
    if view.id != "mod" && h.local_player().is_some() {
        container_closed(h);
    }
}
fn container_closed(h: &dyn ClientHost) {
    // Horizon has forgotten a container's menu by now.
    let Some(open) = OPEN.take() else { return };
    if !button::blacklisted(&open.class) && !SKIP.take() {
        if let Some(closing) = open.closing {
            providers::screen_close(h, &closing);
        }
        providers::clear();
    }
    button::closed();
    TITLE.set((None, None));
    TOOLTIP.set(None);
}
/// The slots of the container that shows, for when it has closed.
fn remember_slots(h: &dyn ClientHost) {
    if OPEN.with_borrow(Option::is_none) || ours(h) {
        return;
    }
    if let Some(closing) = closing(h) {
        OPEN.with_borrow_mut(|o| {
            if let Some(open) = o {
                open.closing = Some(closing);
            }
        });
    }
}
/// `ScreenCloseContextImpl.createFor`.
fn closing(h: &dyn ClientHost) -> Option<Closing> {
    let title = TITLE.with_borrow(|t| t.1.clone()).unwrap_or_else(|| lit(""));
    let menu = h.screen_menu()?;
    let kinds = menu.slot_kinds(h)?;
    let slots = kinds.iter().enumerate().filter(|(_, k)| !matches!(k, MenuSlotKind::Player(_)));
    let slots = slots.map(|(i, _)| menu.slot(h, i).flatten().filter(|s| s.count() > 0)).collect();
    Some(Closing { title, slots })
}

/// `Rendering.renderSlotHighlight`.
fn slot_highlights(h: &dyn ClientHost, view: &ScreenView, draw: &mut dyn DrawContext, above: bool) {
    if button::class_of(view).is_none() || wii().client.render_highlight_above_items != above {
        return;
    }
    let Some(highlight) = render::slot_highlight(view.partial_tick) else { return };
    let Some(menu) = h.screen_menu() else { return };
    let Some(boxes) = menu.slot_boxes(h) else { return };
    let mut all = Vec::new();
    for (i, at) in boxes.iter().enumerate() {
        let Some([x, y, _, _]) = at.map(|b| b.map(|v| v as i32)) else { continue };
        let Some(stack) = menu.slot(h, i).flatten().filter(|s| s.count() > 0) else { continue };
        let column = (x - view.rect[0] as i32) as f32;
        if let Some(color) = highlight.colour(h, &stack, column, view.mouse, above) {
            all.push(GuiDraw::Fill { x0: x, y0: y, x1: x + 16, y1: y + 16, color });
        }
    }
    if !all.is_empty() {
        let _ = draw.gui_paint(&all);
    }
}

/// `ShouldIgnoreKeyDefaults`, and what a recipe viewer adds.
fn typing() -> bool {
    VIEW.with_borrow(|v| v.typing) || crate::api::viewer_typing()
}

/// `ScreenKeyboardEvents.afterKeyPress`.
fn key_after_press(h: &dyn ClientHost, view: &ScreenView, key: &str) {
    if h.local_player().is_none() {
        return;
    }
    let ours = ours(h);
    if if ours { !settings::is_open() && gui::typing() } else { typing() } {
        return;
    }
    if is_key(h, SEARCH, key) {
        let container = !ours && button::class_of(view).is_some();
        // Registered twice while slots are highlighted, as in Java.
        for _ in 0..if wii().client.show_slot_highlights { 2 } else { 1 } {
            let hovered = h.screen_menu().filter(|_| container).and_then(|m| m.slot(h, m.hovered_slot(h)?)?);
            let ghosts = if container { VIEW.with_borrow(|v| v.ghosts.clone()) } else { Vec::new() };
            client::key_in_screen(h, view.mouse.map(f64::from), hovered.filter(|s| s.count() > 0), ghosts);
        }
    }
    if !ours && button::class_of(view).is_some() && is_key(h, OPEN_GUI, key) {
        later(Later::OpenMain);
    }
}

fn key_dimension(h: &dyn ClientHost) -> String {
    h.dimension().to_owned()
}

/// `DeveloperOverlay`.
fn dev_hud(h: &dyn ClientHost, draw: &mut dyn DrawContext) {
    if !ct().debug.show_dev_hud {
        return;
    }
    let provider = providers::current();
    let mut lines: Vec<String> = vec!["Chest Tracker Debug".into(), String::new()];
    let coordinate = Coordinate::current(h).map_or("null".into(), |c| c.record());
    lines.extend([format!("Coordinate: {coordinate}"), String::new()]);
    let id = provider.map_or("<none>", |p| match p {
        Provider::Default => "chesttracker:default_provider",
        Provider::Hypixel => "chesttracker:hypixel",
    });
    lines.extend([format!("Provider: {id}"), String::new()]);
    if provider.is_some() {
        let key = providers::current_key(h);
        let last = providers::last();
        let found = storage::with_bank(|b| {
            lines.push(format!("Storage Backend: {}", ct().storage.storage_backend.name()));
            let name = b.metadata.name.as_ref().map_or(String::new(), |n| format!(" ({n})"));
            lines.push(format!("Loaded: {}{name}", b.id));
            lines.push(format!("Keys: {}", b.keys.len()));
            let shown = key.as_ref().map_or("Optional.empty".into(), |k| format!("Optional[{k}]"));
            lines.push(format!("Current key: {shown}"));
            let memories = key.as_ref().and_then(|k| b.keys.get(k)).map(|k| &k.memories);
            match memories {
                Some(m) => lines.push(format!("Memories in current key: {}", m.len())),
                None if key.is_some() => lines.push("No memories in current key".into()),
                None => {}
            }
            lines.push(String::new());
            lines.extend(providers::debug_lines(h));
            lines.push(String::new());
            let dimension = key_dimension(h);
            lines.push(match &last {
                Last::Block(s) => format!("Location: {}@{dimension}", crate::util::short(s.pos)),
                _ => "Location: <none>".into(),
            });
            if let Last::Entity(e) = &last {
                let uuid = displays::uuid::hyphenated(e.uuid);
                lines.push(format!("Last Entity: id={} uuid={uuid} pos={}", e.id, crate::util::short(e.pos)));
                let saved = memories.is_some_and(|m| m.values().any(|m| m.entity_uuid == Some(e.uuid)));
                lines.push(format!("Entity saved: {saved}"));
            } else {
                lines.push("Last Entity: <none>".into());
            }
        });
        if found.is_none() {
            lines.push("No memory bank loaded".into());
        }
    }
    let text = |(i, line): (usize, String)| GuiDraw::Text {
        text: lit(line),
        x: 10,
        y: 10 + 9 * i as i32,
        color: 0xFFFF_FFFF,
        shadow: true,
    };
    let _ = draw.gui_paint(&lines.into_iter().enumerate().map(text).collect::<Vec<_>>());
}

struct Serverbound(&'static str);
impl IPayloadHandler for Serverbound {
    fn handle(&self, payload: PayloadBytes, context: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        let Ok(player) = context.player() else { return Ok(()) };
        let Ok(host) = context.server_host() else { return Ok(()) };
        if self.0 == net::CAPABILITIES {
            server::set_supports_entity_ids(player.uuid(), payload.0.first().is_some_and(|b| *b != 0));
        } else if let Some((id, request)) = net::read_search(host, &payload.0) {
            let entities = server::supports_entity_ids(player.uuid());
            server::handle(host, id, &request, player, entities);
        }
        Ok(())
    }
}

/// The text of a chat command packet: a length, then its characters.
fn command_text(body: &[u8]) -> Option<&str> {
    let (mut len, mut shift, mut at) = (0usize, 0, 0);
    loop {
        let b = *body.get(at)?;
        len |= usize::from(b & 0x7f) << shift;
        (at, shift) = (at + 1, shift + 7);
        if b & 0x80 == 0 {
            break;
        }
    }
    std::str::from_utf8(body.get(at..at.checked_add(len)?)?).ok()
}

thread_local! {
    /// The world was joined and its bank is not loaded yet.
    static JOINING: Cell<bool> = const { Cell::new(false) };
}

/// Horizon tells of the login before the player is there, and until then it reads no item: a bank
/// loaded that early would look broken.
fn join_when_ready(h: &dyn ClientHost) {
    if JOINING.get() && storage::items_readable(h) {
        JOINING.set(false);
        cx::scope(h, || providers::joined(h, Coordinate::current(h)));
    }
}

#[derive(Default)]
struct ChestTracker;

#[mod_api::horizon_mod]
impl Hooks for ChestTracker {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        crate::logger::install();
        r.register_key_mapping(
            KeyRegistration::new(OPEN_GUI, "key.keyboard.grave.accent")
                .label("key.chesttracker.open_gui")
                .category("key.category.chesttracker.title"),
        );
        r.register_key_mapping(
            KeyRegistration::new(SEARCH, "key.keyboard.y")
                .label("key.whereisit.search")
                .category("key.category.minecraft.misc"),
        );
        // The one setting that gives the mod's page its Config button.
        if let Err(e) = r.register_setting(SettingSpec::toggle("config_screen", "chesttracker.title", true)) {
            log::warn!("no config button: {e:?}");
        }
        let mut handlers = r.payload_handlers();
        let mut registrar = handlers.registrar("1");
        let mut to_server = registrar.optional();
        for channel in [net::SEARCH, net::CAPABILITIES] {
            to_server.play_to_server(PayloadId(channel.to_owned()), Arc::new(Serverbound(channel)));
        }
        registrar.play_raw(PayloadId(net::RESULTS.to_owned()), None);
        r.register_command_argument("criteria", command::Criteria);
    }

    fn add_pack_finders(&self, _side: HostSide<'_>, event: &mut AddPackFindersEvent<'_>) {
        let location = Identifier::from_parts(MOD, "assets/chesttracker/resourcepacks/darkmode_texture");
        let Ok(location) = location else { return };
        let title = lit("Chest Tracker (Unofficial port) - Dark Mode");
        let pack = PackRegistration::new(location, PackType::ClientResources, title);
        if let Err(e) = event.packs.add_pack_finders(pack) {
            log::warn!("dark mode pack refused: {e}");
        }
    }

    fn client_resources_reloaded(&self, _host: &mut dyn ClientHost, _event: &mut ClientResourcesReloadedEvent) {
        gui::reloaded();
    }

    // ---- joining, leaving, saving -------------------------------------------------

    fn client_player_logging_in(&self, host: &mut dyn ClientHost, _event: &mut ClientPlayerLoggingInEvent) {
        let h: &dyn ClientHost = host;
        JOINING.set(true);
        cx::scope(h, || client::joined(h));
        join_when_ready(h);
    }
    fn client_player_logging_out(&self, host: &mut dyn ClientHost, _event: &mut ClientPlayerLoggingOutEvent) {
        let h: &dyn ClientHost = host;
        JOINING.set(false);
        cx::scope(h, || {
            providers::left(h);
            providers::clear();
            client::left();
        });
        TITLE.set((None, None));
        CLICKS.set([0; 2]);
    }
    fn client_pause_change_post(&self, host: &mut dyn ClientHost, event: &mut ClientPauseChangePostEvent) {
        if event.paused {
            let h: &dyn ClientHost = host;
            cx::scope(h, || storage::save(h));
        }
    }
    fn client_player_clone(&self, host: &mut dyn ClientHost, _event: &mut ClientPlayerCloneEvent) {
        let h: &dyn ClientHost = host;
        cx::scope(h, || providers::respawned(h));
    }
    fn client_stopping(&self, _host: &mut dyn ClientHost, _event: &mut ClientStoppingEvent) {
        storage::wait(None);
    }
    fn server_stopping(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppingEvent) {
        log::info!("Server stopping, waiting for ChestTracker saves...");
        storage::wait(None);
    }
    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
        displays::stopped();
    }

    // ---- the server's side of Where Is It -------------------------------------------

    fn server_started(&self, host: &mut dyn ServerHost, _event: &mut ServerStartedEvent) {
        command::server_started(host);
    }
    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            displays::tick(host);
        }
    }
    fn player_leaving(&self, _host: &mut dyn ServerHost, event: &mut PlayerLeavingEvent<'_>) {
        server::left(event.player);
        displays::left(event.player);
    }
    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        event.commands.extend(command::commands());
    }
    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        flow(command::run(host, event.command))
    }

    // ---- ticks and keys ---------------------------------------------------------------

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
    fn client_tick_pre(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPreEvent) {
        mod_api::if_installed!(host, jade, { crate::jade_preview::register(host) });
        join_when_ready(host);
        let [open, _] = CLICKS.get();
        if open > 0 && host.current_screen().is_none() && !host.reload_overlay_visible() {
            CLICKS.set([0, CLICKS.get()[1]]);
            for _ in 0..open {
                later(Later::OpenMain);
            }
        }
    }
    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        settings::tick(host);
        remember_slots(host);
    }
    fn level_tick_pre(&self, side: HostSide<'_>, _event: &mut LevelTickPreEvent) {
        let HostSide::Client(host) = side else { return };
        let h: &dyn ClientHost = host;
        join_when_ready(h);
        cx::scope(h, || {
            storage::with_bank(|b| b.metadata.loaded_time += 1);
            client::tick();
            let [open, search] = CLICKS.get();
            CLICKS.set([open, 0]);
            for _ in 0..search {
                client::key_in_world(h);
            }
        });
    }
    fn level_tick_post(&self, side: HostSide<'_>, _event: &mut LevelTickPostEvent) {
        let HostSide::Client(host) = side else { return };
        let h: &dyn ClientHost = host;
        cx::scope(h, || integrity::tick(h));
    }
    fn render_frame_post(&self, host: &mut dyn ClientHost, _event: &mut RenderFramePostEvent) {
        run_later(host);
    }

    // ---- what the player does -----------------------------------------------------------

    fn right_click_block(&self, side: HostSide<'_>, event: &mut RightClickBlockEvent<'_>) -> Flow {
        let click = event.click;
        let HostSide::Client(host) = side else { return Flow::Continue };
        HELD.with_borrow_mut(|held| held[usize::from(click.hand != Hand::Main)] = click.stack.cloned());
        if click.hand == Hand::Main {
            let level = host.client_session().client_level();
            if let Some(state) = level.and_then(|l| l.block_state(host, click.pos)) {
                providers::set_last(Last::Block(BlockSource { pos: click.pos, state }));
            }
        }
        Flow::Continue
    }
    fn entity_interact(&self, side: HostSide<'_>, event: &mut EntityInteractEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Client(host) = side else { return None };
        if event.hand != Hand::Main {
            return None;
        }
        let entity = host.entity(event.entity as u32)?;
        if providers::is_container_entity(host, entity) {
            let uuid = entity.known_uuid(host).unwrap_or(0);
            let pos = entity.block_position(host)?;
            providers::set_last(Last::Entity(EntityInteraction { id: event.entity, uuid, pos }));
        } else {
            providers::clear();
        }
        None
    }
    fn client_player_destroyed_block(&self, host: &mut dyn ClientHost, event: &mut ClientPlayerDestroyedBlockEvent) {
        let h: &dyn ClientHost = host;
        cx::scope(h, || integrity::block_destroyed(h, event.pos));
    }
    /// `BlockItemMixin`: the player's own placing is a predicted change to the block of an item
    /// just clicked with.
    fn client_block_changed(&self, h: &dyn ClientHost, event: &mut ClientBlockChangedEvent<'_>) {
        if !event.predicted {
            return;
        }
        let block = crate::util::block_id(h, event.new);
        if block == "minecraft:air" || block == crate::util::block_id(h, event.old) {
            return;
        }
        let stack = HELD.with_borrow(|held| {
            held.iter().flatten().find(|s| s.item().id(h) == block || s.item().id(h) == block.replace("wall_", "")).cloned()
        });
        let Some(stack) = stack else { return };
        let source = BlockSource { pos: [event.pos.x, event.pos.y, event.pos.z], state: event.new };
        cx::scope(h, || providers::block_placed(h, source, &stack));
    }
    fn client_packet_send_body(&self, h: &dyn ClientHost, event: &mut ClientPacketSendBodyEvent<'_>) {
        if event.packet.id.path() == "container_close" {
            remember_slots(h);
        }
        if matches!(event.packet.id.path(), "chat_command" | "chat_command_signed") {
            if let Some(command) = command_text(event.body) {
                providers::command_sent(command);
            }
        }
    }
    fn client_chat_received(&self, host: &mut dyn ClientHost, event: &mut ClientChatReceivedEvent<'_>) -> Flow {
        if event.system {
            let h: &dyn ClientHost = host;
            cx::scope(h, || providers::message_received(h, event.message));
        }
        Flow::Continue
    }
    fn client_packet(&self, host: &mut dyn ClientHost, event: &mut ClientPacketEvent<'_>) {
        if event.packet.id.path() == "container_close" {
            remember_slots(host);
        }
        let Some(p) = event.packet.custom_payload.as_ref().filter(|p| p.channel == net::RESULTS) else { return };
        let h: &dyn ClientHost = host;
        cx::scope(h, || client::results_packet(h, &p.data));
    }

    // ---- drawing in the world and on the HUD ---------------------------------------------

    fn render_level_stage(&self, h: &dyn ClientHost, event: &mut RenderLevelStageEvent<'_>) {
        if event.stage != RenderLevelStage::AfterLevel {
            return;
        }
        cx::scope(h, || {
            let boxes = render::boxes(h, event.view.partial_tick);
            if !boxes.is_empty() {
                _ = event.draw.quads(&boxes);
            }
            if VIEW.with_borrow(|v| v.hud_hidden) {
                return;
            }
            let looked_at = match h.crosshair_target() {
                Some(CrosshairTarget::Block { pos, .. }) => Some([pos.x, pos.y, pos.z]),
                _ => None,
            };
            let scale = labels::scale();
            for l in labels::collect(h, event.view.camera, looked_at) {
                let background =
                    if l.background_through_walls { WorldDepth::ThroughWalls } else { WorldDepth::Tested };
                LABEL.set(Some(WorldLabel { text: l.text, background }));
                let text = WorldText::new(l.at, LABEL_NAME.to_owned(), 0xFFFF_FFFF, WorldDepth::ThroughWalls);
                _ = event.draw.text(&text.scale(scale));
            }
            LABEL.set(None);
        });
    }
    fn render_gui_post(&self, h: &dyn ClientHost, event: &mut RenderGuiPostEvent<'_>) {
        cx::scope(h, || dev_hud(h, event.draw));
    }

    // ---- screens ----------------------------------------------------------------------------

    fn screen_init_post(&self, h: &dyn ClientHost, event: &mut ScreenInitPostEvent<'_>) {
        cx::scope(h, || screen_init(h, event.screen));
    }
    fn screen_closing(&self, h: &dyn ClientHost, event: &mut ScreenClosingEvent<'_>) {
        if event.screen.id == "mod" {
            gui::removed();
            settings::removed();
        }
        cx::scope(h, || screen_closing(h, event.screen));
    }
    fn screen_render_background(&self, h: &dyn ClientHost, event: &mut ScreenRenderBackgroundEvent<'_>) {
        cx::scope(h, || {
            if button::class_of(event.screen).is_some() {
                TOOLTIP.set(button::render(h, event.screen, event.draw));
                slot_highlights(h, event.screen, event.draw, false);
            }
        });
    }
    fn screen_render_foreground(&self, h: &dyn ClientHost, event: &mut ScreenRenderForegroundEvent<'_>) {
        cx::scope(h, || {
            slot_highlights(h, event.screen, event.draw, true);
            if let Some(tooltip) = TOOLTIP.take() {
                let [width, height] = screen_size(h);
                let cx = gui::gfx::Cx { host: h, width, height };
                gui::panel::tooltip(&cx, event.draw, &tooltip, event.screen.mouse);
            }
        });
    }
    fn screen_render_post(&self, h: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        if !ours(h) {
            return;
        }
        let (mouse, draw) = (event.screen.mouse, &mut *event.draw);
        if settings::is_open() {
            settings::render(h, draw, mouse, h.local_player().is_some());
            if !settings::is_open() && gui::is_open() {
                gui::returned(h);
            }
        } else {
            let delta = draw.game_time_delta_ticks();
            gui::render(h, draw, mouse, delta);
        }
    }
    fn screen_mouse_button_pressed_pre(&self, h: &dyn ClientHost, e: &mut ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        let at = e.screen.mouse;
        if ours(h) {
            if !settings::mouse_clicked(h, at, e.button, e.modifiers) {
                gui::mouse_clicked(h, at, e.button, e.modifiers);
            }
            return Flow::Cancel;
        }
        let handled = || button::mouse_clicked(h, &mouse(at, e.button, e.modifiers));
        flow(button::class_of(e.screen).is_some() && cx::scope(h, handled))
    }
    fn screen_mouse_button_released_pre(
        &self,
        h: &dyn ClientHost,
        e: &mut ScreenMouseButtonReleasedPreEvent<'_>,
    ) -> Flow {
        let at = e.screen.mouse;
        if ours(h) {
            if !settings::mouse_released(h, at, e.button, e.modifiers) {
                gui::mouse_released(h, e.button);
            }
            return Flow::Cancel;
        }
        let handled = || button::mouse_released(h, &mouse(at, e.button, e.modifiers));
        flow(button::class_of(e.screen).is_some() && cx::scope(h, handled))
    }
    fn screen_mouse_dragged_pre(&self, h: &dyn ClientHost, e: &mut ScreenMouseDraggedPreEvent<'_>) -> Flow {
        let at = e.screen.mouse;
        if ours(h) {
            if !settings::mouse_dragged(h, at, e.button, e.modifiers) {
                gui::mouse_dragged(h, at, e.button, e.modifiers);
            }
            return Flow::Cancel;
        }
        let handled = || button::mouse_dragged(h, &mouse(at, e.button, e.modifiers));
        flow(button::class_of(e.screen).is_some() && cx::scope(h, handled))
    }
    fn screen_mouse_scrolled_pre(&self, h: &dyn ClientHost, e: &mut ScreenMouseScrolledPreEvent<'_>) -> Flow {
        if !ours(h) {
            return Flow::Continue;
        }
        if !settings::mouse_scrolled(h, e.screen.mouse, e.scroll) {
            gui::mouse_scrolled(h, e.screen.mouse, e.scroll[1] as f32);
        }
        Flow::Cancel
    }
    fn screen_key_pressed_pre(&self, h: &dyn ClientHost, e: &mut ScreenKeyPressedPreEvent<'_>) -> Flow {
        if !ours(h) {
            return Flow::Continue;
        }
        if !settings::key_pressed(h, e.key, e.modifiers) {
            gui::key_pressed(h, e.key, e.modifiers);
        }
        cx::scope(h, || key_after_press(h, e.screen, e.key));
        Flow::Cancel
    }
    fn screen_key_pressed_post(&self, h: &dyn ClientHost, e: &mut ScreenKeyPressedPostEvent<'_>) -> Flow {
        if !ours(h) {
            cx::scope(h, || key_after_press(h, e.screen, e.key));
        }
        Flow::Continue
    }
    fn screen_key_released_pre(&self, h: &dyn ClientHost, e: &mut ScreenKeyReleasedPreEvent<'_>) -> Flow {
        if !ours(h) {
            return Flow::Continue;
        }
        if !settings::is_open() {
            gui::key_released(h, e.key, e.modifiers);
        }
        Flow::Cancel
    }
    fn screen_char_typed_pre(&self, h: &dyn ClientHost, e: &mut ScreenCharTypedPreEvent<'_>) -> Flow {
        if !ours(h) {
            return Flow::Continue;
        }
        if !settings::char_typed(h, e.c) {
            gui::char_typed(h, e.c);
        }
        Flow::Cancel
    }
}
