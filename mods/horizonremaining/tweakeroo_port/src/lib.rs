// Tweakeroo 0.30.2 (sakura-ryoko/tweakeroo, LTS/26.3) for Horizon. flags.rs holds the config,
// options.rs is generated from the Java config classes, keys.rs is `InputHandler` and
// `Callbacks`, the other modules are the tweaks. CHECKLIST.md says what is not ported.
#[allow(dead_code)]
mod malilib;
mod area;
pub mod selective;
pub mod servux;
pub mod events;
pub use keys::takes_key;
pub mod flags;
mod inv;
mod freecam;
mod keys;
pub mod link;
mod local_civil;
pub mod maps;
mod overlay;
mod presets;
pub mod preview;
mod preset_screen;
pub mod placement;
#[allow(dead_code, clippy::all)]
pub mod options;
mod screen;
pub mod stash;
mod tools;
mod tooltip;
mod tweaks;

use std::sync::Mutex;

use options::tw;

use mod_api::{self, ClientHost, ClientTickPostEvent, ClientTickPreEvent, Flow, Hooks, InputKeyEvent, KeyAction, Text};

use malilib::gui::ConfigScreen;
use malilib::hotkeys;

const ID: &str = "tweakeroo_port";

/// `minecraft:explosion_emitter` and `minecraft:explosion`.
static EXPLOSIONS: std::sync::OnceLock<[mod_api::ParticleKey; 2]> = std::sync::OnceLock::new();
/// Emitters cut down this tick (`tweakExplosionReducedParticles`).
/// The local player's entity id and whether it stands on the ground.
static LOCAL: std::sync::Mutex<(u32, bool)> = std::sync::Mutex::new((u32::MAX, true));
static SEEDS: Mutex<Vec<[f64; 3]>> = Mutex::new(Vec::new());

#[derive(Default)]
pub struct State {
    keys: keys::Input,
    screen: Option<ConfigScreen>,
    /// `GuiConfigs.tab`.
    tab: Option<usize>,
    /// Set by the hotkey, done with the state unlocked (the host calls our screen hooks back).
    want_open: bool,
    /// `openCameraPresetEditorGui`, and its screen while open.
    want_presets: bool,
    presets: Option<preset_screen::PresetScreen>,
    peek: Option<preview::Peek>,
    /// The server and dimension the client is in.
    server: Option<(String, String)>,
    /// The opening key's own character is not typed into the screen.
    swallow_chars: bool,
    ticker: tweaks::Ticker,
    /// Hotkeys that act on the inventory, run once the state is unlocked.
    pub(crate) actions: Vec<String>,
    restock: inv::Restock,
    elytra: inv::Elytra,
    repair: tools::Repair,
    scaffolding: bool,
}

#[derive(Default)]
pub struct Tweakeroo {
    state: Mutex<State>,
}

/// `Callbacks.skipWorldRendering`.
pub static SKIP_WORLD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

impl State {
    /// Runs `f` on the open config screen; the input is then not the game's.
    fn on_screen(&mut self, host: &dyn ClientHost, f: impl FnOnce(&mut ConfigScreen, &mut malilib::config::ConfigFile)) -> Flow {
        if host.mod_screen() != Some(ID) {
            return Flow::Continue;
        }
        let Some(screen) = &mut self.screen else { return Flow::Continue };
        flags::with(|c| f(screen, c));
        self.tab = Some(screen.tab);
        flags::refresh();
        Flow::Cancel
    }

    /// The preset editor's turn at a screen event, when it is the screen.
    fn on_presets(&mut self, host: &dyn ClientHost, f: impl FnOnce(&mut preset_screen::PresetScreen)) -> Option<Flow> {
        if host.mod_screen() != Some(ID) {
            return None;
        }
        self.presets.as_mut().map(|screen| {
            f(screen);
            Flow::Cancel
        })
    }

    fn close_screen(&mut self) {
        self.presets = None;
        self.peek = None;
        if let Some(mut screen) = self.screen.take() {
            flags::with(|c| screen.on_close(c));
            flags::refresh();
        }
    }
}

impl Tweakeroo {
    fn open_screen_if_wanted(&self, host: &mut dyn ClientHost) {
        if std::mem::take(&mut self.state.lock().unwrap().want_presets) && host.mod_screen_open(ID) {
            let mut st = self.state.lock().unwrap();
            st.presets = Some(preset_screen::PresetScreen::new());
            st.swallow_chars = true;
        }
        let want = std::mem::take(&mut self.state.lock().unwrap().want_open);
        if want && host.mod_screen_open(ID) {
            let mut st = self.state.lock().unwrap();
            let tab = st.tab.unwrap_or(screen::TWEAKS_TAB);
            st.screen = Some(screen::open(tab));
            st.swallow_chars = true;
        }
    }

    fn toggle_peek(&self, host: &mut dyn ClientHost) {
        let open = self.state.lock().unwrap().peek.is_some();
        if open {
            host.mod_screen_close(ID);
            self.state.lock().unwrap().peek = None;
        } else if flags::tweak(options::tw::INVENTORY_PREVIEW)
            && self.state.lock().unwrap().keys.held("inventoryPreview")
            && let Some(peek) = preview::Peek::take()
            && host.mod_screen_open(ID)
        {
            self.state.lock().unwrap().peek = Some(peek);
        }
    }

    /// The queued `InfoUtils.printActionbarMessage` calls.
    /// `EntityDataManager.onClientTick` with its joins and leaves.
    fn sync_tick(&self, host: &mut dyn ClientHost) {
        let server = host.client_session().client_server();
        let here = server.filter(|s| !s.integrated_local && host.local_player().is_some()).map(|s| (format!("{:?}", s.address), host.dimension().to_string()));
        let before = std::mem::replace(&mut self.state.lock().unwrap().server, here.clone());
        let mut sync = servux::sync();
        if here.is_none() {
            if before.is_some() {
                sync.logout();
            }
            return;
        }
        let now = servux::now();
        if before != here {
            sync.join(now);
        }
        sync.tick(now, servux::Settings {
            on: flags::bool("entityDataSync"),
            backup: flags::bool("entityDataSyncBackup"),
            refresh: flags::double("entityDataSyncCacheRefresh") as f32,
            timeout: flags::double("entityDataSyncCacheTimeout") as f32,
            rate: flags::int("serverNbtRequestRate") as i32,
        });
        let (notes, out, shulkers) = (std::mem::take(&mut sync.notes), sync.take(), std::mem::take(&mut sync.shulkers));
        drop(sync);
        if let Some(on) = shulkers.0 {
            flags::set_tweak(options::tw::EMPTY_SHULKER_BOXES_STACK, on);
        }
        if let Some(max) = shulkers.1 {
            flags::set("shulkerMaxStackSize", &max.to_string());
        }
        // Off unless MaLiLib's `enableNetworkStatusMessages` is on.
        if !notes.is_empty() && malilib::config::ConfigFile::load("config/malilib.json").bool("Generic", "enableNetworkStatusMessages", false) {
            for note in notes {
                flags::message(match note {
                    servux::Note::Connected => "Connected".to_owned(),
                    servux::Note::Disconnected => "Disconnected".to_owned(),
                    servux::Note::Error(n) => format!("General Error: {n} (No Servux perhaps)"),
                    servux::Note::Mismatch(n) => format!("Version Mismatch: {n} (Update Mods)"),
                });
            }
        }
        for o in out {
            let (id, body) = servux::packet(&o);
            let packet = mod_api::ServerboundPlayPacket::new(mod_api::Identifier::parse(id).expect("an id"), body);
            if let Err(e) = host.send_packet(packet) {
                log::error!("Failed to send {id}: {e:?}");
            }
        }
    }

    fn show_messages(&self, host: &mut dyn ClientHost) {
        let actions = std::mem::take(&mut self.state.lock().unwrap().actions);
        for action in actions {
            match action.as_str() {
                "swapElytraChestplate" => inv::swap_elytra_and_chestplate(host),
                "spyglassSwap" => inv::swap_spyglass(host),
                "inventoryPreviewToggleScreen" => self.toggle_peek(host),
                "spyglassReturn" => inv::return_spyglass(host),
                name if name.starts_with("freeCameraPreset") => presets::hotkey(host, name),
                "areaSelectionAddToList" => area::change_list(host, true),
                "areaSelectionRemoveFromList" => area::change_list(host, false),
                "toolPick" => {
                    if let Some(mod_api::CrosshairTarget::Block { state, .. }) = host.crosshair_target() {
                        tools::pick_tool(host, state);
                    }
                }
                "hotbarSwap1" => inv::swap_hotbar_with_row(host, 0),
                "hotbarSwap2" => inv::swap_hotbar_with_row(host, 1),
                "hotbarSwap3" => inv::swap_hotbar_with_row(host, 2),
                "hotbarScroll" => {
                    inv::swap_hotbar_with_row(host, flags::int("hotbarScrollCurrentRow").clamp(0, 2) as usize);
                }
                _ => {}
            }
        }
        for message in flags::take_messages() {
            let _ = host.show_action_bar(Text::literal(message));
        }
    }
}

/// `Player.isScoping`.
/// A number in [0, 1), for the particle scatter.
fn rand01() -> f64 {
    static SEED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0x9E37_79B9_7F4A_7C15);
    let mut x = SEED.load(std::sync::atomic::Ordering::Relaxed);
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    SEED.store(x, std::sync::atomic::Ordering::Relaxed);
    (x >> 11) as f64 / (1u64 << 53) as f64
}

/// `Player.isScoping`: the item in use, as the client sees it, is a spyglass.
fn scoping(host: &dyn ClientHost) -> bool {
    host.local_item_use()
        .and_then(|item| host.local_held_stack(item.hand))
        .is_some_and(|s| s.item().id(host) == "minecraft:spyglass")
}

#[mod_api::horizon_mod]
impl Hooks for Tweakeroo {
    fn register(&self, r: &mut dyn mod_api::Registrar, _: &mod_api::RegistrationContext) {
        let _ = EXPLOSIONS.set([r.particle_key("minecraft:explosion_emitter"), r.particle_key("minecraft:explosion")]);
    }

    fn input_key(&self, host: &mut dyn ClientHost, event: &mut InputKeyEvent<'_>) {
        let down = match event.action {
            KeyAction::Press => true,
            KeyAction::Release => false,
            _ => return,
        };
        self.state.lock().unwrap().input(host, hotkeys::key_name(event.key), down);
        self.show_messages(host);
        self.open_screen_if_wanted(host);
    }

    /// Mouse buttons are keys to MaLiLib (`MOUSE_MIDDLE`).
    fn mouse_button_pre(&self, host: &mut dyn ClientHost, event: &mut mod_api::MouseButtonPreEvent) -> Flow {
        let (name, label) = match event.button {
            0 => ("MOUSE_LEFT".to_string(), "Left Button"),
            1 => ("MOUSE_RIGHT".to_string(), "Right Button"),
            2 => ("MOUSE_MIDDLE".to_string(), "Middle Button"),
            b => (hotkeys::java_name(&format!("MOUSE_{}", b + 1)), ""),
        };
        let cancel = {
            let mut st = self.state.lock().unwrap();
            let cancel = event.pressed && !label.is_empty() && host.current_screen().is_none() && st.keys.cancels(label);
            st.input(host, name, event.pressed);
            cancel
        };
        self.show_messages(host);
        self.open_screen_if_wanted(host);
        if cancel { Flow::Cancel } else { Flow::Continue }
    }

    /// The keybinds' `cancel` setting: a key that sets off a toggle does not reach the game.
    fn key_mapping_pre(&self, host: &mut dyn ClientHost, event: &mut mod_api::KeyMappingPreEvent<'_>) -> Flow {
        if !event.pressed {
            return Flow::Continue;
        }
        let Ok(Some(mapping)) = host.mapping(event.mapping) else { return Flow::Continue };
        let label = host.text_string(&mapping.label).unwrap_or_else(|_| mapping.label.plain());
        if self.state.lock().unwrap().keys.cancels(&label) { Flow::Cancel } else { Flow::Continue }
    }

    /// `FcCommand`.
    fn client_chat(&self, host: &mut dyn ClientHost, event: &mut mod_api::ClientChatEvent<'_>) -> Flow {
        let ours = presets::command(host, event.message);
        self.show_messages(host);
        if ours { Flow::Cancel } else { Flow::Continue }
    }

    /// What the server says on Servux' channel, and whether it has it.
    fn client_packet(&self, _host: &mut dyn ClientHost, event: &mut mod_api::ClientPacketEvent<'_>) {
        if let Some(p) = &event.packet.custom_payload {
            servux::sync().receive(&p.channel, &p.data, servux::now());
        }
    }

    fn client_tick_pre(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPreEvent) {
        freecam::tick(host);
        inv::finish_exchange(host);
        let look = flags::tweak(options::tw::INVENTORY_PREVIEW)
            && host.current_screen().is_none()
            && self.state.lock().unwrap().keys.held("inventoryPreview");
        self.sync_tick(host);
        preview::tick(host, look);
        let offset = self.state.lock().unwrap().keys.held("areaSelectionOffset");
        area::tick(host, offset);
        maps::tick(host);
        maps::write(host);
        let mapping = |host: &dyn ClientHost, key| matches!(host.mapping(key), Ok(Some(m)) if m.down);
        let playing = host.current_screen().is_none() && host.local_player().is_some();
        let jump = playing && mapping(host, "key.jump");
        let clicking = playing && (mapping(host, "key.attack") || mapping(host, "key.use"));
        let (mut restock, mut elytra) = {
            let mut st = self.state.lock().unwrap();
            (std::mem::take(&mut st.restock), std::mem::take(&mut st.elytra))
        };
        elytra.tick(host, jump);
        // `onAttackTick`: with fast left click the clicks themselves do this.
        if clicking && !flags::tweak(options::tw::FAST_LEFT_CLICK) {
            inv::swap_if_nearly_broken(host);
        }
        restock.tick(host, clicking);
        let mut st = self.state.lock().unwrap();
        (st.restock, st.elytra) = (restock, elytra);
        drop(st);
        self.show_messages(host);
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        let seeds = std::mem::take(&mut *SEEDS.lock().unwrap());
        if let Some(keys) = EXPLOSIONS.get() {
            for at in seeds {
                let near = |v: f64| v + (rand01() - rand01()) * 4.0;
                let at = [near(at[0]), near(at[1]), near(at[2])];
                host.add_particle(&mod_api::ParticleOptions::simple(keys[1]), at, [0.5, 0.0, 0.0]);
            }
        }
        let mut st = self.state.lock().unwrap();
        st.keys.screen_before = host.current_screen().is_some();
        if st.screen.as_ref().is_some_and(|s| s.closed) {
            st.close_screen();
            drop(st);
            host.mod_screen_close(ID);
            st = self.state.lock().unwrap();
        }
        flags::refresh();
        // `FeatureCallbackScaffolding`: the chunks are built again when it changes.
        let scaffolding = flags::disabled(options::dis::RENDERING_SCAFFOLDING);
        if std::mem::replace(&mut st.scaffolding, scaffolding) != scaffolding {
            host.refresh_render_visibility();
        }
        let mut ticker = std::mem::take(&mut st.ticker);
        let mut repair = std::mem::take(&mut st.repair);
        drop(st);
        // The host calls our hooks back from some of these, so the state is unlocked.
        tweaks::new_tick();
        if let Some(player) = host.local_player() {
            let entity = player.entity();
            *LOCAL.lock().unwrap_or_else(|e| e.into_inner()) = (entity.id(), flags::grounded());
        }
        if !matches!(host.mapping("key.attack"), Ok(Some(m)) if m.down) {
            placement::breaking_released();
        }
        ticker.tick(host);
        repair.tick(host);
        // `onUsingTick`: fast placement, up to the count a tick.
        let using = host.current_screen().is_none() && matches!(host.mapping("key.use"), Ok(Some(m)) if m.down);
        if using {
            for _ in 0..placement::fast_begin(host) {
                let _ = host.click_mapping("key.use");
            }
        }
        let mut st = self.state.lock().unwrap();
        st.ticker = ticker;
        st.repair = repair;
        drop(st);
        self.show_messages(host);
    }

    fn screen_opening(&self, _host: &dyn ClientHost, event: &mut mod_api::ScreenOpeningEvent<'_>) -> Option<mod_api::ScreenOpening> {
        if event.new.id == "dead" && event.current.id != "dead" {
            tweaks::DIED.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        None
    }

    /// `MixinMultiPlayerGameMode`: the block type break restriction.
    fn interaction_key_mapping_triggered(
        &self,
        host: &mut dyn ClientHost,
        event: &mut mod_api::InteractionKeyMappingTriggeredEvent,
    ) -> Flow {
        if event.key == mod_api::InteractionKey::Attack {
            let restricted = matches!(host.crosshair_target(), Some(mod_api::CrosshairTarget::Block { pos, hit, .. })
                if !placement::break_allowed([pos.x, pos.y, pos.z], hit.face));
            if restricted || !tweaks::block_break_allowed(host) {
                return Flow::Cancel;
            }
            // `MixinMultiPlayerGameMode.startDestroyBlock` and `.attack`.
            tools::on_attack(host);
        }
        if event.key == mod_api::InteractionKey::Use && tools::unstacking_blocked(host) {
            return Flow::Cancel;
        }
        if event.key != mod_api::InteractionKey::PickBlock {
            // `onProcessRightClickPre` and `onLeftClickMousePre`.
            inv::swap_if_nearly_broken(host);
            let mut restock = std::mem::take(&mut self.state.lock().unwrap().restock);
            restock.cache(host);
            self.state.lock().unwrap().restock = restock;
        }
        Flow::Continue
    }

    /// `MixinClientPacketListener.handleEntityEvent`: restock a used totem.
    fn entity_event_received(&self, host: &mut dyn ClientHost, event: &mut mod_api::EntityEventReceivedEvent) {
        if event.event == 35 && host.local_player().is_some_and(|p| p.entity() == event.entity) {
            let mut restock = std::mem::take(&mut self.state.lock().unwrap().restock);
            restock.totem_used(host);
            self.state.lock().unwrap().restock = restock;
        }
    }

    /// `MixinMultiPlayerGameMode`: the entity type attack restriction.
    fn client_attack_target(&self, host: &mut dyn ClientHost, event: &mut mod_api::ClientAttackTargetEvent<'_>) -> Flow {
        if event.targets.iter().all(|t| tweaks::entity_allowed(host, *t)) { Flow::Continue } else { Flow::Cancel }
    }

    /// `MixinChatComponent`: the time before each message.
    fn client_chat_received(&self, host: &mut dyn ClientHost, event: &mut mod_api::ClientChatReceivedEvent<'_>) -> Flow {
        if flags::tweak(options::tw::CHAT_TIMESTAMP) && !event.overlay {
            let time = events::date(host, &flags::string("chatTimeFormat"));
            let message = std::mem::replace(event.message, Text::literal(format!("{time} ")));
            event.message.children.push(message);
        }
        Flow::Continue
    }

    /// `shouldPreventPlayerInputs`: no attacks or uses from the detached view.
    fn client_click_input(
        &self,
        _host: &mut dyn ClientHost,
        event: &mut mod_api::ClientClickInputEvent,
    ) -> Option<mod_api::ClickInput> {
        (freecam::blocks_clicks() || flags::tweak(options::tw::AREA_SELECTOR)).then(|| {
            let mut input = event.vanilla;
            (input.attack_clicks, input.use_clicks) = (0, 0);
            (input.attack_down, input.use_down) = (false, false);
            input
        })
    }

    /// `MixinCamera_freeCam`: no fluid fog for the detached view.
    fn camera_submersion(&self, _host: &dyn ClientHost, event: &mut mod_api::CameraSubmersionEvent) {
        if freecam::active() {
            *event.fog_type = mod_api::FogType::Atmospheric;
        }
    }

    /// `RenderHandler.renderOverlays`: the flexible placement overlay while a flexible key is held.
    fn render_level_stage(&self, host: &dyn ClientHost, event: &mut mod_api::RenderLevelStageEvent<'_>) {
        if event.stage == mod_api::RenderLevelStage::AfterLevel {
            area::draw(&mut *event.draw);
        }
        if event.stage != mod_api::RenderLevelStage::AfterLevel || !flags::tweak(options::tw::FLEXIBLE_BLOCK_PLACEMENT) {
            return;
        }
        let held = {
            let st = self.state.lock().unwrap();
            ["flexibleBlockPlacementRotation", "flexibleBlockPlacementOffset", "flexibleBlockPlacementAdjacent"]
                .iter()
                .any(|key| st.keys.held(key))
        };
        if !held {
            return;
        }
        if let Some(mod_api::CrosshairTarget::Block { pos, hit, .. }) = host.crosshair_target()
            && let Some([yaw, _]) = host.local_rotation()
        {
            let color = flags::color("flexibleBlockPlacementOverlayColor");
            placement::targeting_overlay([pos.x, pos.y, pos.z], hit.face, hit.point, yaw, color, &mut *event.draw);
        }
    }

    /// The inventory preview's side of the server's tick.
    fn server_tick(&self, host: &mut dyn mod_api::ServerHost, _event: &mut mod_api::ServerTickEvent<'_>) {
        preview::server_tick(host);
    }

    /// `RenderHandler.onRenderTooltipLast`.
    fn render_tooltip_pre(&self, host: &dyn ClientHost, event: &mut mod_api::RenderTooltipPreEvent<'_>) -> Flow {
        if let Some(stack) = event.stack.as_deref() {
            let screen = (event.screen_width, event.screen_height);
            tooltip::draw(host, &mut *event.draw, stack, (event.place.x, event.place.y), screen);
        }
        Flow::Continue
    }

    /// `RenderHandler.onRenderGameOverlayPost`.
    fn gui_render_post(&self, host: &dyn ClientHost, event: &mut mod_api::GuiRenderPostEvent<'_>) {
        if event.gui_hidden || host.local_player().is_none() {
            return;
        }
        let keys = {
            let st = self.state.lock().unwrap();
            overlay::Keys {
                swap_base: st.keys.held("hotbarSwapBase"),
                scroll: st.keys.held("hotbarScroll"),
                elytra_camera: st.keys.held("elytraCamera"),
                peek: st.keys.held("playerInventoryPeek"),
            }
        };
        overlay::draw(host, &mut *event.batch, &keys);
        let preview = flags::tweak(options::tw::INVENTORY_PREVIEW)
            && host.current_screen().is_none()
            && self.state.lock().unwrap().keys.held("inventoryPreview");
        preview::draw(&mut *event.batch, preview);
        maps::messages(host, &mut *event.batch);
    }

    /// `MixinGameRenderer`: the elytra camera's view, the player's own rotation left alone.
    fn camera_pose(&self, host: &dyn ClientHost, event: &mut mod_api::CameraPoseEvent<'_>) {
        if let Some((position, yaw, pitch)) = freecam::pose(f64::from(event.partial)) {
            *event.position = position;
            (event.yaw, event.pitch) = (yaw as f32, pitch as f32);
            return;
        }
        let held = self.state.lock().unwrap().keys.held("elytraCamera");
        events::set_elytra_camera(held);
        let Some([yaw, pitch]) = events::elytra_camera() else { return };
        // Third person: the camera swings round the player's eyes at the same distance.
        if let Some(player) = host.local_player().map(|p| p.entity())
            && let (Some(eye), Some([real_yaw, real_pitch])) = (player.eye_position(host), host.local_rotation())
        {
            let look = |yaw: f64, pitch: f64| {
                let (yaw, pitch) = (yaw.to_radians(), pitch.to_radians());
                [-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos()]
            };
            let from = [0, 1, 2].map(|k| event.position[k] - eye[k]);
            let distance = from.iter().map(|v| v * v).sum::<f64>().sqrt();
            if distance > 0.5 {
                let old = look(f64::from(real_yaw), f64::from(real_pitch));
                let side = (0..3).map(|k| from[k] * old[k]).sum::<f64>().signum();
                let new = look(yaw, pitch);
                *event.position = [0, 1, 2].map(|k| eye[k] + new[k] * distance * side);
            }
        }
        event.yaw = yaw as f32;
        event.pitch = pitch as f32;
    }

    /// `zoomAdjustMouseSensitivity`: a zoomed view turns slower.
    fn calculate_player_turn(&self, _host: &dyn ClientHost, event: &mut mod_api::CalculatePlayerTurnEvent) {
        event.mouse_sensitivity = flags::zoom_sensitivity(event.mouse_sensitivity);
    }

    fn player_turn(&self, host: &dyn ClientHost, event: &mut mod_api::PlayerTurnEvent) -> Flow {
        events::turn(host, event)
    }

    /// `MiscTweaks.onGameLoop`.
    /// `MixinGameRenderer.onRenderWorld`: only the GUI is drawn.
    fn render_frame(&self, host: &dyn ClientHost, _event: &mut mod_api::RenderFrameEvent) -> Flow {
        let skip = SKIP_WORLD.load(std::sync::atomic::Ordering::Relaxed) && host.client_session().client_level().is_some();
        if skip { Flow::Cancel } else { Flow::Continue }
    }

    fn render_frame_post(&self, host: &mut dyn ClientHost, _event: &mut mod_api::RenderFramePostEvent) {
        tweaks::frame(host);
        let held = {
            let st = self.state.lock().unwrap();
            placement::Held {
                offset: st.keys.held("flexibleBlockPlacementOffset"),
                adjacent: st.keys.held("flexibleBlockPlacementAdjacent"),
                rotation: st.keys.held("flexibleBlockPlacementRotation"),
                mirror: st.keys.held("placementYMirror"),
                accurate_in: st.keys.held("accurateBlockPlacementInto"),
                accurate_reverse: st.keys.held("accurateBlockPlacementReverse"),
            }
        };
        let using = host.current_screen().is_none() && matches!(host.mapping("key.use"), Ok(Some(m)) if m.down);
        placement::update(host, held, using);
    }

    fn gui_layer_pre(&self, _host: &dyn ClientHost, event: &mut mod_api::GuiLayerPreEvent<'_>) -> Flow {
        if events::hides_layer(event.layer) || freecam::hides(event.layer) { Flow::Cancel } else { Flow::Continue }
    }

    fn movement_input(&self, host: &dyn ClientHost, event: &mut mod_api::MovementInputEvent) {
        let player = host.local_player().map(|p| p.entity());
        let in_water = player.and_then(|p| p.is_in_water(host)).unwrap_or(false);
        let under_water = player.and_then(|p| p.is_under_water(host)).unwrap_or(false);
        events::movement(event, host.current_screen().is_some(), in_water, under_water);
        // Free camera: the player's own keys go nowhere.
        if freecam::holds_player() {
            (event.forward, event.strafe, event.jump, event.sneak) = (0.0, 0.0, false, false);
            (event.forward_key, event.backward_key, event.left_key, event.right_key) = (false, false, false, false);
            event.sprint = false;
        }
    }

    /// `MixinCamera`: the zoom's FOV.
    fn compute_fov(&self, host: &dyn ClientHost, event: &mut mod_api::ComputeFovEvent) {
        let zooming = flags::tweak(options::tw::ZOOM) && self.state.lock().unwrap().keys.held("zoomActivate")
            || flags::tweak(options::tw::SPYGLASS_USES_TWEAK_ZOOM) && scoping(host);
        flags::zoom_active(zooming);
        if zooming {
            event.degrees = flags::double("zoomFov") as f32;
        }
    }

    /// `MixinEntityRenderDispatcher.shouldRender`, for mobs and players.
    fn render_living_pre(&self, host: &dyn ClientHost, event: &mut mod_api::RenderLivingPreEvent<'_>) -> Flow {
        let hidden = event.entity.kind != "minecraft:player" && flags::bool("selectiveBlocksHideEntities") && selective::view().is_some() && host.local_player().and_then(|p| mod_api::EntityRef::new(p.entity().epoch(), event.entity.id).position(host)).is_some_and(selective::hides_at);
        if hidden || events::hides_mob(event.entity.kind, event.entity.death_time) { Flow::Cancel } else { Flow::Continue }
    }

    /// `MixinWeatherEffectRenderer`: no rain or snow.
    fn render_weather(&self, _host: &mut dyn ClientHost, _event: &mut mod_api::RenderWeatherEvent<'_>) -> Flow {
        if flags::disabled(options::dis::RAIN_EFFECTS) { Flow::Cancel } else { Flow::Continue }
    }

    /// `MixinClientLevel_disableWeatherEffects`: no splashes or rain sounds.
    fn tick_weather_effects(&self, _host: &mut dyn ClientHost, _event: &mut mod_api::TickWeatherEffectsEvent<'_>) -> Flow {
        if flags::disabled(options::dis::RAIN_EFFECTS) { Flow::Cancel } else { Flow::Continue }
    }

    /// `MixinScreenEffectRenderer`.
    fn extract_block_screen_effect(&self, _host: &dyn ClientHost, event: &mut mod_api::ExtractBlockScreenEffectEvent) -> Flow {
        let fire = matches!(event.effect, mod_api::BlockScreenEffect::Fire);
        if fire && flags::disabled(options::dis::FIRE_OVERLAY) { Flow::Cancel } else { Flow::Continue }
    }

    /// `MixinEffectsInInventory`.
    fn screen_render_inventory_mob_effects(
        &self,
        _host: &dyn ClientHost,
        _event: &mut mod_api::ScreenRenderInventoryMobEffectsEvent<'_>,
    ) -> Flow {
        if flags::disabled(options::dis::INVENTORY_EFFECT_RENDERING) { Flow::Cancel } else { Flow::Continue }
    }

    /// `MixinFirstPersonHandsAndItems`: the off hand isn't drawn.
    fn render_hand(&self, _host: &dyn ClientHost, event: &mut mod_api::RenderHandEvent<'_, '_>) -> Flow {
        let off = matches!(event.render.hand, mod_api::Hand::Off);
        if off && flags::disabled(options::dis::OFFHAND_RENDERING) { Flow::Cancel } else { Flow::Continue }
    }

    /// `MixinNetherPortalBlock`: no portal hum.
    fn play_sound(&self, _context: &dyn mod_api::LoopContext, event: &mut mod_api::PlaySoundEvent<'_>) {
        if flags::disabled(options::dis::NETHER_PORTAL_SOUND) && event.original.identifier == "minecraft:block.portal.ambient" {
            *event.sound = None;
        }
    }

    /// `MixinSculkSensor`: the sensor (not the calibrated one) stays active as long as configured.
    // `MixinPlayer_fakeSneak`: fake sneaking stays on the ledge; the 1.15.2 sneak only from the ground.
    fn player_stays_on_ground_surface(
        &self,
        _context: &dyn mod_api::LoopContext,
        event: &mut mod_api::PlayerStaysOnGroundSurfaceEvent,
    ) {
        let (id, grounded) = *LOCAL.lock().unwrap_or_else(|e| e.into_inner());
        if event.entity != id {
            return;
        }
        if flags::tweak(tw::FAKE_SNEAKING) {
            event.staying = true;
        }
        if flags::tweak(tw::SNEAK_1_15_2) && !grounded {
            event.staying = false;
        }
    }

    fn sculk_pulse_length(&self, _host: &mut dyn mod_api::ServerHost, event: &mut mod_api::SculkPulseLengthEvent<'_>) -> Option<i32> {
        (flags::tweak(options::tw::SCULK_PULSE_LENGTH) && event.kind == "sensor_active" && event.default_ticks == 30)
            .then(|| flags::int("sculkSensorPulseLength") as i32)
    }

    /// `MixinStructureBlockEntity_carpetBreaks` / the structure block packet.
    fn structure_block_size_limit(&self, _host: &mut dyn mod_api::ServerHost, _event: &mut mod_api::StructureBlockSizeLimitEvent) -> Option<i32> {
        flags::tweak(options::tw::STRUCTURE_BLOCK_LIMIT).then(|| flags::int("structureBlockMaxSize") as i32)
    }

    /// `MixinFillCommand` / `MixinCloneCommands`.
    fn command_block_modification_limit(
        &self,
        _host: &mut dyn mod_api::ServerHost,
        _event: &mut mod_api::CommandBlockModificationLimitEvent,
    ) -> Option<i32> {
        flags::tweak(options::tw::FILL_CLONE_LIMIT).then(|| flags::int("fillCloneLimit") as i32)
    }

    /// `MixinBat`.
    fn mob_spawn_placement_check(&self, _host: &dyn mod_api::Host, event: &mut mod_api::MobSpawnPlacementCheckEvent<'_>) {
        if event.kind == "minecraft:bat" && flags::disabled(options::dis::BAT_SPAWNING) {
            *event.result = mod_api::SpawnCheck::Fail;
        }
    }

    /// `MixinLevel.guardEntityTick`.
    fn entity_tick_pre(&self, _host: &mut dyn mod_api::ServerHost, event: &mut mod_api::EntityTickPreEvent<'_>) -> Flow {
        let stopped = flags::disabled(options::dis::ENTITY_TICKING) && event.kind != "minecraft:player";
        if stopped { Flow::Cancel } else { Flow::Continue }
    }

    /// `MixinCreativeModeInventoryScreen`: no infested blocks in the search tab.
    fn build_creative_mode_tab_contents(
        &self,
        host: &mut dyn ClientHost,
        event: &mut mod_api::BuildCreativeModeTabContentsEvent<'_>,
    ) {
        if event.tab == "minecraft:search" && flags::disabled(options::dis::CREATIVE_MENU_INFESTED_BLOCKS) {
            let infested: Vec<_> = [
                "stone",
                "cobblestone",
                "stone_bricks",
                "mossy_stone_bricks",
                "cracked_stone_bricks",
                "chiseled_stone_bricks",
                "deepslate",
            ]
            .iter()
            .filter_map(|name| mod_api::Identifier::parse(&format!("minecraft:infested_{name}")).ok())
            .filter_map(|id| host.item_key(&id))
            .collect();
            event.items.retain(|stack| !infested.contains(&stack.item()));
        }
    }

    /// `MixinParticleEngine`.
    fn client_particle_added(&self, _context: &dyn mod_api::LoopContext, event: &mut mod_api::ClientParticleAddedEvent<'_>) -> Flow {
        if flags::disabled(options::dis::PARTICLES) {
            return Flow::Cancel;
        }
        if flags::bool("selectiveBlocksHideParticles") && selective::hides_at(event.position) {
            return Flow::Cancel;
        }
        // `MixinHugeExplosionSeedParticle`: one burst from one particle instead of six a tick for eight.
        if flags::tweak(options::tw::EXPLOSION_REDUCED_PARTICLES)
            && EXPLOSIONS.get().is_some_and(|keys| event.options.ty == keys[0])
        {
            SEEDS.lock().unwrap().push(event.position);
            return Flow::Cancel;
        }
        Flow::Continue
    }

    /// `MixinClientSuggestionProvider`: with nothing targeted, coordinates complete to the player's own.
    fn chat_suggestions(&self, host: &dyn ClientHost, event: &mut mod_api::ChatSuggestionsEvent<'_>) {
        if !flags::tweak(options::tw::TAB_COMPLETE_COORDINATE)
            || !matches!(host.crosshair_target(), None)
        {
            return;
        }
        let Some(at) = host.local_player().and_then(|p| p.entity().position_at(host, 1.0)) else { return };
        // `Vec3Argument` asks for the exact position, block positions for whole numbers.
        let command = event.input.trim_start_matches('/').split(' ').next().unwrap_or_default();
        let exact = matches!(command, "tp" | "teleport" | "summon" | "particle" | "playsound" | "damage" | "ride");
        let parts: Vec<String> =
            at.iter().map(|&v| if exact { format!("{v:.2}") } else { (v.floor() as i64).to_string() }).collect();
        for suggestion in event.suggestions.iter_mut() {
            let count = match suggestion.as_str() {
                "~" => 1,
                "~ ~" => 2,
                "~ ~ ~" => 3,
                _ => continue,
            };
            // The last words of a position are still its own axes.
            let typed = event.input[..event.cursor.min(event.input.len())]
                .split(' ')
                .rev()
                .skip(1)
                .take_while(|w| w.parse::<f64>().is_ok() || w.starts_with('~'))
                .count()
                .min(3 - count);
            *suggestion = parts[typed..typed + count].join(" ");
        }
    }

    /// `InputHandler.onMouseScroll`.
    fn mouse_scrolling(&self, host: &mut dyn ClientHost, event: &mut mod_api::MouseScrollingEvent) -> Flow {
        if host.current_screen().is_some() {
            return Flow::Continue;
        }
        let through = scoping(host);
        let used = self.state.lock().unwrap().scroll(event.scroll[1], event.modifiers & 2 != 0, through);
        if !used {
            return Flow::Continue;
        }
        self.show_messages(host);
        Flow::Cancel
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
        let mut st = self.state.lock().unwrap();
        st.swallow_chars = false;
        let mouse = event.screen.mouse;
        if host.mod_screen() == Some(ID)
            && let Some(peek) = st.peek.as_ref()
        {
            peek.render(host, event.draw, mouse);
            return;
        }
        if host.mod_screen() == Some(ID)
            && let Some(presets) = st.presets.as_mut()
        {
            presets.render(host, event.draw, mouse);
            return;
        }
        st.on_screen(host, |s, c| s.render(host, event.draw, mouse, c));
    }

    fn screen_mouse_button_pressed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        let m = screen::mouse(e.screen.mouse, e.button, e.modifiers);
        let mut st = self.state.lock().unwrap();
        match st.on_presets(host, |p| p.mouse_clicked(host, &m)) {
            Some(flow) => flow,
            None => st.on_screen(host, |s, c| s.mouse_clicked(host, c, &m)),
        }
    }

    fn screen_mouse_button_released_pre(&self, host: &dyn ClientHost, _e: &mut mod_api::ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
        let mut st = self.state.lock().unwrap();
        st.on_presets(host, |_| {}).unwrap_or_else(|| st.on_screen(host, |s, _| s.mouse_released()))
    }

    fn screen_mouse_dragged_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseDraggedPreEvent<'_>) -> Flow {
        let m = screen::mouse(e.screen.mouse, e.button, e.modifiers);
        self.state.lock().unwrap().on_screen(host, |s, c| s.mouse_dragged(host, c, &m))
    }

    fn screen_mouse_scrolled_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> Flow {
        let [_, vertical] = e.scroll;
        let mut st = self.state.lock().unwrap();
        match st.on_presets(host, |p| p.mouse_scrolled(host, f64::from(vertical))) {
            Some(flow) => flow,
            None => st.on_screen(host, |s, c| s.mouse_scrolled(host, c, vertical as f64)),
        }
    }

    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenKeyPressedPreEvent<'_>) -> Flow {
        let mut st = self.state.lock().unwrap();
        if host.mod_screen() == Some(ID)
            && let Some(presets) = st.presets.as_mut()
        {
            let key = malilib::gfx::KeyEvent { key: e.key, modifiers: e.modifiers };
            return if presets.key_pressed(host, &key) { Flow::Cancel } else { Flow::Continue };
        }
        st.on_screen(host, |s, c| s.key_pressed(host, c, e.key, e.modifiers))
    }

    fn screen_char_typed_pre(&self, host: &dyn ClientHost, e: &mut mod_api::ScreenCharTypedPreEvent<'_>) -> Flow {
        let mut st = self.state.lock().unwrap();
        if st.swallow_chars && host.mod_screen() == Some(ID) {
            return Flow::Cancel;
        }
        if let Some(flow) = st.on_presets(host, |p| p.char_typed(host, e.c)) {
            return flow;
        }
        st.on_screen(host, |s, c| s.char_typed(host, c, e.c))
    }

    fn screen_closing(&self, _host: &dyn ClientHost, _event: &mut mod_api::ScreenClosingEvent<'_>) {
        self.state.lock().unwrap().close_screen();
    }
}
