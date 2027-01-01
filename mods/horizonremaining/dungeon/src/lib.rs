//! Dungeon Explorer: the Catacombs of Hypixel SkyBlock, room by room. The features are after those
//! of NoammAddons, Odin and Devonian, which the README credits.
use crate::compat::ClientCompat as _;

mod compat;
mod clock;
mod cfg;
mod chests;
mod clear;
mod devices;
mod dragons;
mod extra;
mod field;
mod foes;
mod gear;
mod gui;
mod hud;
mod hudedit;
mod item;
mod json;
mod leap;
mod looks;
mod mapdraw;
mod mark;
mod party;
mod pen;
mod puzzles;
mod rooms;
mod routes;
mod run;
mod seventh;
mod sims;
mod spots;
mod terms;
#[cfg(test)]
mod tests;
mod text;
mod stats;
mod tools;
mod wire;
mod world;

use cfg::{Act, Cat, Feature, button, color, feature, head, pick, toggle};
use mod_api::{
    self, ClientBlockChangedEvent, ClientChatReceivedEvent, ClientHost, ClientLevelUnloadEvent, ClientPacketBodyEvent, ClientPacketEvent, ClientPacketSendEvent, ClientParticleAddedEvent, ClientTickPostEvent, Command, CommandEvent, ConfigPath, CrosshairTarget, EntityOutlineEvent, HttpOutcome, InteractionAttempt, InteractionKey, InteractionKeyMappingTriggeredEvent, RenderItemInFrameEvent, Flow, Hooks, KeyConflictContext,
    KeyRegistration, LoopContext, PlaySoundEvent, RegisterClientCommandsEvent, RegistrationContext, Registrar, RenderGuiPostEvent, RenderLivingPreEvent, RenderNameTagEvent, ScreenCharTypedPreEvent, ScreenKeyPressedPreEvent, ScreenMouseButtonPressedPreEvent, ScreenMouseButtonReleasedPreEvent,
    ScreenMouseScrolledPreEvent, ScreenRenderBackgroundEvent, ScreenRenderForegroundEvent, ScreenRenderPostEvent, BlockHighlightEvent, BlockScreenEffect, CameraType, CameraTypeCycleEvent, ContainerMouseInput, ContextualBar,
    CustomizeBossEventProgressEvent, ExtractBlockScreenEffectEvent, GuiLayerPostEvent, GuiLayerPreEvent, HudStatusLayoutEvent, InputKeyEvent, ItemPart, ItemTooltipEvent, KeyAction, MouseButtonPreEvent, SkyEnvironmentEvent, ScreenRenderPreEvent, ScreenView, ItemDecorationsEvent, RenderFramePreEvent, ContainerMouseInputPreEvent, SoundPlay, SubmitCustomGeometryEvent,
};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use world::{Target, free, here, world};
use crate::compat::{CameraOverlay, CameraOverlayPreEvent, ClientHttpResponseEvent};

const ID: &str = "dungeon";

/// What the features remember of the game.
#[derive(Default)]
pub struct All {
    clear: clear::Clear,
    foes: foes::Foes,
    puzzles: puzzles::Puzzles,
    seventh: seventh::Seventh,
    devices: devices::Devices,
    dragons: dragons::Dragons,
    terms: terms::Terms,
    sims: sims::Sims,
    leap: leap::Leap,
    gear: gear::Gear,
    chests: chests::Chests,
    party: party::Party,
    extra: extra::Extra,
    looks: looks::Looks,
    tools: tools::Tools,
    pub spots: spots::Spots,
    pub routes: routes::Routes,
}
const GENERAL: &[Feature] = &[
    feature(
        Cat::General,
        "gui",
        "Click GUI",
        ["The colours of this menu, and how its features are sorted.", "Les couleurs de ce menu, et l'ordre de ses fonctions."],
        &[
            toggle("gui.theme", "Follow HQL's theme", true).tip("Takes the colour of the theme chosen in HQL.", "Prend la couleur du thème choisi dans HQL."),
            color("gui.accent", "Accent Color", 0xFF63_B0D9, false).off("gui.theme"),
            pick("gui.sort", "Sort Features", 1, &["Name", "Width", "None"]),
            button("Edit HUD", Act::Hud),
        ],
    )
    .starts(),
    feature(
        Cat::General,
        "class",
        "Class Colors",
        ["The colour of each class, on the map, in the leap menu and around the party.", "La couleur de chaque classe, sur la carte, dans le menu de téléportation et autour de l'équipe."],
        &[
            head("Classes"),
            color("class.archer", "Archer", 0xFFAA_0000, false),
            color("class.berserk", "Berserk", 0xFFFF_AA00, false),
            color("class.healer", "Healer", 0xFFFF_55FF, false),
            color("class.mage", "Mage", 0xFF55_FFFF, false),
            color("class.tank", "Tank", 0xFF00_AA00, false),
            color("class.empty", "Unknown", 0xFFFF_FFFF, false),
        ],
    )
    .starts(),
];
const FEATURES: &[&[Feature]] = &[GENERAL, mapdraw::FEATURES, clear::FEATURES, spots::FEATURES, routes::FEATURES, leap::FEATURES, foes::FEATURES, puzzles::FEATURES, seventh::FEATURES, devices::FEATURES, dragons::FEATURES, terms::FEATURES, sims::FEATURES, gear::FEATURES, chests::FEATURES, party::FEATURES, extra::FEATURES, looks::FEATURES, tools::FEATURES, stats::FEATURES];
pub fn features() -> impl Iterator<Item = &'static Feature> {
    FEATURES.iter().copied().flatten()
}
pub const HUDS: &[&[hud::Element]] = &[mapdraw::HUDS, clear::HUDS, foes::HUDS, puzzles::HUDS, seventh::HUDS, devices::HUDS, dragons::HUDS, terms::HUDS, gear::HUDS, chests::HUDS, party::HUDS, extra::HUDS, looks::HUDS, tools::HUDS];
pub const HEARS: &[world::Hears] = &[mapdraw::hear, clear::hear, foes::hear, puzzles::hear, seventh::hear, devices::hear, dragons::hear, terms::hear, leap::hear, spots::hear, routes::hear, gear::hear, chests::hear, party::hear, extra::hear, looks::hear, tools::hear];
/// What reads the bodies of packets.
pub const READS: &[fn(&mut world::World, &dyn ClientHost, &str, &[u8])] = &[clear::read, foes::read, puzzles::read, seventh::read, devices::read, dragons::read, terms::read, leap::read];
const MARKS: &[mark::Mark] = &[clear::mark, foes::mark, puzzles::mark, seventh::mark, devices::mark, dragons::mark, spots::mark, routes::mark, gear::mark, looks::mark, tools::mark];
const STOPS: &[world::Stops] = &[puzzles::stops, devices::stops];

static GUI: LazyLock<Mutex<gui::Gui>> = LazyLock::new(Mutex::default);
fn menu() -> MutexGuard<'static, gui::Gui> {
    GUI.lock().unwrap_or_else(PoisonError::into_inner)
}
/// What is to be done once the game lends itself.
#[derive(Default)]
struct Later {
    open: Option<(gui::Page, u8)>,
    leave: bool,
    read: bool,
    theme: u64,
    /// When to ask who the mayor is.
    mayor: u64,
    /// And when to ask for the prices, of the auctions and of the bazaar.
    prices: [u64; 2],
}
static LATER: Mutex<Later> = Mutex::new(Later { open: None, leave: false, read: false, theme: 0, mayor: 0, prices: [0; 2] });
fn later() -> MutexGuard<'static, Later> {
    LATER.lock().unwrap_or_else(PoisonError::into_inner)
}
fn file() -> Option<ConfigPath> {
    ConfigPath::new("dungeon/settings").ok()
}
fn waypoints() -> Option<ConfigPath> {
    ConfigPath::new("dungeon/waypoints").ok()
}
fn records() -> Option<ConfigPath> {
    ConfigPath::new("dungeon/records").ok()
}
/// Reads the options once, writes them when they changed, and follows HQL's theme.
fn keep(host: &mut dyn ClientHost) {
    let mut later = later();
    if !later.read {
        later.read = true;
        if let Some(said) = file().and_then(|f| host.config_files().read(&f).ok()) {
            *cfg::change() = cfg::Cfg::read(&String::from_utf8_lossy(&said));
        }
        if let Some(said) = records().and_then(|f| host.config_files().read(&f).ok()) {
            world().records = world::Records::read(&String::from_utf8_lossy(&said));
        }
        if let Some(said) = waypoints().and_then(|f| host.config_files().read(&f).ok()) {
            world().all.spots = spots::Spots::read(&String::from_utf8_lossy(&said));
        }
    }
    if host.millis() >= later.theme {
        later.theme = host.millis() + 1000;
        let said = ConfigPath::new("hql/theme").ok().and_then(|f| host.config_files().read(&f).ok()).map(|said| String::from_utf8_lossy(&said).into_owned());
        pen::follow_theme(said.as_deref());
        if cfg::cfg().dirty && !own(host) {
            let said = cfg::cfg().write();
            if file().is_some_and(|f| host.config_files().write(&f, said.as_bytes()).is_ok()) {
                cfg::change().dirty = false;
            }
        }
        let said = {
            let records = &mut world().records;
            std::mem::take(&mut records.dirty).then(|| records.write())
        };
        if let (Some(said), Some(file)) = (said, records()) {
            let _ = host.config_files().write(&file, said.as_bytes());
        }
        let said = {
            let spots = &mut world().all.spots;
            std::mem::take(&mut spots.dirty).then(|| spots.write())
        };
        if let (Some(said), Some(file)) = (said, waypoints()) {
            let _ = host.config_files().write(&file, said.as_bytes());
        }
        let mut w = world();
        w.paul = clear::paul();
        // Only who plays there needs to know.
        let asks = w.dungeon && cfg::on("score") && host.millis() >= later.mayor;
        let sells = chests::asks(&w) || cfg::on("price") && !w.menu.is_empty();
        drop(w);
        for (n, url) in chests::SOURCES.iter().enumerate() {
            if sells && host.millis() >= later.prices[n] {
                later.prices[n] = host.millis() + if host.http_get(url, n as u64 + 1).is_ok() { 300_000 } else { 60_000 };
            }
        }
        if asks {
            later.mayor = host.millis() + if host.http_get(clear::ELECTION, 0).is_ok() { 3_600_000 } else { 60_000 };
        }
    }
}
/// Whether a menu of ours takes the place of the open one.
fn covers(w: &world::World) -> bool {
    terms::covers(w).is_some() || leap::covers(w)
}
/// Does `with` when the solver has taken the place of the open menu, and keeps the game out of it.
fn over_menu(host: &dyn ClientHost, screen: &ScreenView<'_>, with: impl FnOnce(&mut world::World, [f32; 2])) -> Flow {
    if screen.menu.is_none() {
        return Flow::Continue;
    }
    let Some(mut w) = free().filter(|w| covers(w)) else { return Flow::Continue };
    with(&mut w, screen_size(host, screen));
    Flow::Cancel
}
fn screen_size(host: &dyn ClientHost, screen: &ScreenView<'_>) -> [f32; 2] {
    match (host.window_size(), host.gui_scale()) {
        (Some(size), Some(scale)) => size.map(|n| (n as f32 / scale as f32).ceil()),
        _ => [screen.rect[2], screen.rect[3]],
    }
}
/// Whether the frame being drawn was darkened.
static DARKENED: AtomicBool = AtomicBool::new(false);
/// Counts the frames of each second.
fn count(now: u64) {
    static SINCE: AtomicU64 = AtomicU64::new(0);
    static MANY: AtomicU32 = AtomicU32::new(0);
    MANY.fetch_add(1, Relaxed);
    if now >= SINCE.load(Relaxed) + 1000 {
        SINCE.store(now, Relaxed);
        party::FRAMES.store(MANY.swap(0, Relaxed), Relaxed);
    }
}
/// What is written over the pictures of some items.
struct Shown;
#[mod_api::horizon_part]
impl ItemPart for Shown {
    fn item_decorations(&self, host: &dyn ClientHost, event: &mut ItemDecorationsEvent<'_>) {
        gear::over_item(event.stack, [event.x, event.y], event.draw);
        looks::over_item(host, event.stack, [event.x, event.y], event.draw);
    }
}
fn own(host: &dyn ClientHost) -> bool {
    host.mod_screen() == Some(ID)
}
fn ours(host: &dyn ClientHost, screen: &str) -> bool {
    screen == "mod" && own(host)
}
fn open(page: gui::Page) {
    later().open = Some((page, 40));
}
/// Opens and closes the menu, and does what it asks.
fn follow_menu(host: &mut dyn ClientHost) {
    let wants = std::mem::take(&mut menu().wants);
    for want in wants {
        match want {
            gui::Want::Click(pitch) => drop(host.play_local_sound(&SoundPlay::ui("minecraft:ui.button.click").with_volume(0.25).with_pitch(pitch), 0)),
            gui::Want::Command(command) => {
                later().leave = true;
                world().out.command(command);
            }
            gui::Want::Simulator => {
                sims::open(&mut world());
                menu().page = gui::Page::Sim;
            }
            gui::Want::Leave => later().leave = true,
        }
    }
    let (leaves, opens) = {
        let mut later = later();
        (std::mem::take(&mut later.leave), later.open)
    };
    if leaves && own(host) {
        menu().close();
        host.mod_screen_close(ID);
    }
    if let Some((page, tries)) = opens {
        // The chat closes a moment after its command.
        if host.mod_screen_open(ID) {
            menu().open(page);
            later().open = None;
        } else {
            later().open = (tries > 0).then(|| (page, tries.saturating_sub(1)));
        }
    }
}

#[derive(Default)]
struct Mod;
#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn register(&self, registrar: &mut dyn Registrar, context: &RegistrationContext) {
        party::HQL.store(context.mods().ids().any(|id| id == "hql"), Relaxed);
        registrar.register_key_mapping(KeyRegistration::new("menu", "key.keyboard.right.shift").label("key.dungeon.menu").context(KeyConflictContext::InGame));
        let _ = foes::FIREWORK.set(registrar.particle_key("minecraft:firework"));
        let _ = gear::PUFFS.set(["minecraft:dust", "minecraft:happy_villager", "minecraft:flame"].map(|id| registrar.particle_key(id)));
        for item in ["minecraft:player_head", "minecraft:enchanted_book", "minecraft:cake"] {
            let item = registrar.item_key(item);
            registrar.item_part(item, Shown);
        }
        // Read ahead, so the first dungeon starts without a hitch.
        #[cfg(not(target_arch = "wasm32"))]
        std::thread::spawn(|| {
            rooms::prepare();
            puzzles::prepare();
        });
        #[cfg(target_arch = "wasm32")]
        {
            rooms::prepare();
            puzzles::prepare();
        }
    }
    fn register_client_commands(&self, _: &mut dyn ClientHost, event: &mut RegisterClientCommandsEvent<'_>) {
        event.commands.extend(["de", "de hud", "de water", "de gyro", "de gyro berserk", "de gyro archer", "de route next", "de route back", "de route reset", "dungeonexplorer", "termsim", "ndw", "ndw add", "ndw edit", "ndw remove", "ndw clear", "croesusblacklist", "pcbl", "reparty"].map(Command::new));
    }
    fn command(&self, host: &mut dyn ClientHost, event: &mut CommandEvent<'_>) -> Flow {
        match event.command.trim() {
            "de" | "dungeonexplorer" => open(gui::Page::Menu),
            "de hud" => open(gui::Page::Hud),
            "de water" => puzzles::again(&mut world()),
            "reparty" => party::reparty(&mut world()),
            "termsim" => {
                sims::open(&mut world());
                open(gui::Page::Sim);
            }
            other => match other.split_once(' ').unwrap_or((other, "")) {
                ("de", words) if words.trim() == "gyro" || words.trim().starts_with("gyro ") => seventh::command(&mut world(), host, words.trim()[4..].trim()),
                ("de", words) if words.trim().starts_with("route") => routes::command(&mut world(), words.trim()[5..].trim()),
                ("ndw", words) => spots::command(&mut world(), host, words.trim()),
                ("croesusblacklist", words) => chests::command(&mut world(), words.trim()),
                ("pcbl", words) => party::command(&mut world(), words.trim()),
                _ => {
                    party::sends(&mut world(), other);
                    return Flow::Continue;
                }
            },
        }
        Flow::Cancel
    }

    fn client_chat_received(&self, host: &mut dyn ClientHost, event: &mut ClientChatReceivedEvent<'_>) -> Flow {
        clock::sync(host);
        if !event.system || !here(host) {
            return Flow::Continue;
        }
        let line = text::flat(event.message);
        let mut w = world();
        if event.overlay {
            w.hear_bar(host, &line);
        } else {
            w.hear(host, &line);
            if let Some(new) = party::lists(&mut w, &text::plain(&line)) {
                drop(w);
                if let Some(new) = new {
                    let _ = host.chat_line(new);
                }
                return Flow::Cancel;
            }
            if let Some(new) = puzzles::repaint(&w, &line) {
                drop(w);
                return if host.chat_line(text::alike(text::styled(&new), event.message)).is_ok() { Flow::Cancel } else { Flow::Continue };
            }
        }
        Flow::Continue
    }
    fn client_packet(&self, host: &mut dyn ClientHost, event: &mut ClientPacketEvent<'_>) {
        if event.packet.id.path() == "ping" {
            extra::ALIVE.store(host.millis(), std::sync::atomic::Ordering::Relaxed);
            let mut w = world();
            if w.dungeon {
                w.beat(host);
            }
        }
    }
    fn client_packet_body(&self, host: &mut dyn ClientHost, event: &mut ClientPacketBodyEvent<'_>) {
        world().packet(host, event.packet.id.path(), event.body);
    }
    fn client_packet_send(&self, host: &dyn ClientHost, event: &mut ClientPacketSendEvent<'_>) -> Flow {
        match event.packet.id.path() {
            "use_item_on" => {
                if let Some(mut w) = free() {
                    w.uses(host);
                }
            }
            "interact" | "attack" => {
                if let Some(mut w) = free().filter(|w| w.dungeon) {
                    w.hits(host);
                }
            }
            "use_item" => {
                if let Some(mut w) = free() {
                    tools::uses(&mut w);
                }
            }
            "sign_update" if tools::swallows() => return Flow::Cancel,
            "container_close" => {
                if let Some(mut w) = free() {
                    w.menu.clear();
                }
            }
            _ => {}
        }
        Flow::Continue
    }
    fn interaction_key_mapping_triggered(&self, host: &mut dyn ClientHost, event: &mut InteractionKeyMappingTriggeredEvent) -> Flow {
        let strikes = event.key == InteractionKey::Attack;
        if !strikes && event.key != InteractionKey::Use || strikes && event.attempt != InteractionAttempt::Press {
            return Flow::Continue;
        }
        let Some(mut w) = free().filter(|w| w.dungeon) else { return Flow::Continue };
        let target = match host.crosshair_target() {
            Some(CrosshairTarget::Block { pos, state, .. }) => Target::Block { at: [pos.x, pos.y, pos.z], name: world::block_name(host, state), strikes },
            Some(CrosshairTarget::Entity { entity, .. }) => Target::Entity(entity.id()),
            _ => return Flow::Continue,
        };
        if STOPS.iter().any(|stops| stops(&w, host, &target)) {
            event.swing_hand = false;
            return Flow::Cancel;
        }
        if let Target::Block { at, name, strikes: true } = target {
            w.news(world::What::Punch { at, name });
            w.settle(host);
        }
        Flow::Continue
    }
    #[cfg(any())]
    fn client_http_response(&self, host: &mut dyn ClientHost, event: &mut ClientHttpResponseEvent<'_>) {
        if let HttpOutcome::Response { status: 200, body } = &event.outcome {
            match event.token {
                0 => clear::elected(&String::from_utf8_lossy(body)),
                n => chests::answered(n as usize - 1, body.to_vec()),
            }
        } else if let 1 | 2 = event.token {
            let now = host.millis();
            later().prices[event.token as usize - 1] = now + 60_000;
        }
    }
    fn render_item_in_frame(&self, host: &dyn ClientHost, event: &mut RenderItemInFrameEvent<'_>) -> Flow {
        puzzles::framed(event.entity_id, || (item::map(event.stack), item::plain_id(host, event.stack) == "arrow"));
        Flow::Continue
    }
    fn client_level_unload(&self, host: &mut dyn ClientHost, _: &mut ClientLevelUnloadEvent<'_>) {
        world().leave(host);
    }
    fn client_block_changed(&self, host: &dyn ClientHost, event: &mut ClientBlockChangedEvent<'_>) {
        if let Some(mut w) = free().filter(|w| w.dungeon) {
            w.changed(host, [event.pos.x, event.pos.y, event.pos.z], event.old, event.new);
        }
    }
    fn play_sound(&self, _: &dyn LoopContext, event: &mut PlaySoundEvent<'_>) {
        let sound = event.original;
        world::heard(&sound.identifier, sound.position, sound.volume, sound.pitch);
        if event.starting && event.sound.is_some() && (foes::breaks(&sound.identifier) || tools::hit(&sound.identifier)) {
            *event.sound = None;
        }
    }
    fn entity_outline(&self, _: &dyn ClientHost, event: &mut EntityOutlineEvent<'_>) {
        if let Some(rgb) = world::glows(event.entity_id) {
            *event.outline = Some(rgb);
        }
    }
    fn render_living_pre(&self, _: &dyn ClientHost, event: &mut RenderLivingPreEvent<'_>) -> Flow {
        if world::hides(event.entity.id) { Flow::Cancel } else { Flow::Continue }
    }
    fn render_name_tag(&self, host: &dyn ClientHost, event: &mut RenderNameTagEvent<'_>) {
        if cfg::on("names") {
            if cfg::is("names.own") && host.local_player().is_some_and(|p| p.entity().id() == event.entity_id) {
                event.visible = true;
            }
            if cfg::is("names.dinner") && event.visible && event.kind != "minecraft:player" && looks::upside(event.entity_id) {
                event.visible = false;
            }
        }
        if world::hides(event.entity_id) || world::nameless(event.entity_id) {
            event.visible = false;
        }
    }
    fn client_particle_added(&self, _: &dyn LoopContext, event: &mut ClientParticleAddedEvent<'_>) -> Flow {
        if foes::puffs(event.options.ty, event.position) || gear::puffs(event.options, event.position) { Flow::Cancel } else { Flow::Continue }
    }
    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        clock::sync(host);
        keep(host);
        follow_menu(host);
        if let Some(bright) = here(host).then(|| looks::follow(&mut world())).flatten() {
            host.set_fullbright(bright);
        }
        // Not `playing`: that is false under any menu, and what is in the menus is read here too.
        if host.local_player().is_none() || !here(host) {
            return;
        }
        if host.playing() && let Some(down) = tools::sprints(host) {
            let _ = host.set_mapping_down("key.sprint", down);
        }
        let mut out = {
            let mut w = world();
            looks::aims(host, &w);
            w.follow(host);
            std::mem::take(&mut w.out)
        };
        // Given with nothing of ours held: the game may ask the hooks again.
        out.give(host);
        let mut w = world();
        let new = std::mem::replace(&mut w.out, out);
        w.out.join(new);
    }

    fn gui_layer_pre(&self, host: &dyn ClientHost, event: &mut GuiLayerPreEvent<'_>) -> Flow {
        if !DARKENED.swap(true, Relaxed) && here(host) {
            looks::darken(event.draw, false);
        }
        let gone = looks::hides(event.layer) || event.layer.ends_with("overlay_message") && free().is_some_and(|w| looks::bar(host, &w, event.draw));
        if gone && here(host) { Flow::Cancel } else { Flow::Continue }
    }
    fn gui_layer_post(&self, host: &dyn ClientHost, event: &mut GuiLayerPostEvent<'_>) {
        if event.layer.ends_with("boss_overlay") {
            looks::bosses(&mut pen::Pen::new(event.draw, host, host.millis()));
        }
    }
    fn customize_boss_event_progress(&self, _: &dyn ClientHost, event: &mut CustomizeBossEventProgressEvent<'_>) -> Flow {
        let ours = free().is_some_and(|w| looks::boss(&w, &text::flat(&event.bar.name), event.bar.progress, [event.x, event.y]));
        if ours { Flow::Cancel } else { Flow::Continue }
    }
    fn hud_status_layout(&self, _: &mut dyn ClientHost, event: &mut HudStatusLayoutEvent<'_>) {
        if let Some(level) = looks::experience() {
            if event.layout.contextual_bar == ContextualBar::Experience {
                event.layout.contextual_bar = ContextualBar::Empty;
            }
            event.layout.show_experience_level &= level;
        }
    }
    fn sky_environment(&self, _: &dyn ClientHost, event: &mut SkyEnvironmentEvent) {
        if let Some(day) = looks::day() {
            event.day_time = day;
        }
    }
    fn camera_type_cycle(&self, _: &mut dyn ClientHost, event: &mut CameraTypeCycleEvent<'_>) {
        if cfg::on("camera") && cfg::is("camera.front") && *event.next == CameraType::ThirdPersonFront {
            *event.next = CameraType::FirstPerson;
        }
    }
    fn extract_block_screen_effect(&self, _: &dyn ClientHost, event: &mut ExtractBlockScreenEffectEvent) -> Flow {
        let gone = cfg::on("camera")
            && match event.effect {
                BlockScreenEffect::Fire => cfg::is("camera.fire"),
                BlockScreenEffect::Water => cfg::is("camera.water"),
                BlockScreenEffect::Block => cfg::is("camera.block"),
            };
        if gone { Flow::Cancel } else { Flow::Continue }
    }
    #[cfg(any())]
    fn camera_overlay_pre(&self, _: &dyn ClientHost, event: &mut CameraOverlayPreEvent<'_>) -> Flow {
        if event.overlay == CameraOverlay::Portal && cfg::on("camera") && cfg::is("camera.portal") { Flow::Cancel } else { Flow::Continue }
    }
    fn block_highlight(&self, host: &dyn ClientHost, _: &mut BlockHighlightEvent) -> Flow {
        if cfg::on("block") && here(host) && free().is_some_and(|w| looks::looked(&w, host).is_some()) { Flow::Cancel } else { Flow::Continue }
    }
    fn item_tooltip(&self, _: &dyn ClientHost, event: &mut ItemTooltipEvent<'_>) {
        if cfg::on("finder") && let Some(w) = free() {
            party::tooltip(&w, event.lines);
        }
        stats::tooltip(event.stack, event.lines);
    }
    fn input_key(&self, host: &mut dyn ClientHost, event: &mut InputKeyEvent<'_>) {
        if event.action == KeyAction::Press && host.playing() && let Some(mut w) = free() {
            extra::pressed(&mut w, event.key);
            puzzles::pressed_key(&mut w, event.key);
        }
    }
    fn mouse_button_pre(&self, host: &mut dyn ClientHost, event: &mut MouseButtonPreEvent) -> Flow {
        if event.pressed && host.playing() {
            extra::clicked(event.button as usize, host.millis());
            if let Some(mut w) = free() {
                extra::pressed(&mut w, &gui::button_name(event.button));
                puzzles::pressed_key(&mut w, &gui::button_name(event.button));
            }
        }
        Flow::Continue
    }
    fn screen_render_background(&self, host: &dyn ClientHost, event: &mut ScreenRenderBackgroundEvent<'_>) {
        if !here(host) {
            return;
        }
        let mut pen = pen::Pen::new(event.draw, host, host.millis());
        looks::under(&mut pen, event.screen);
    }
    fn screen_render_foreground(&self, host: &dyn ClientHost, event: &mut ScreenRenderForegroundEvent<'_>) {
        if !here(host) {
            return;
        }
        let Some(w) = free() else { return };
        let mut pen = pen::Pen::new(event.draw, host, host.millis());
        chests::over(&mut pen, &w, event.screen);
        party::over_menu(&mut pen, &w, event.screen);
    }

    fn render_gui_post(&self, host: &dyn ClientHost, event: &mut RenderGuiPostEvent<'_>) {
        DARKENED.store(false, Relaxed);
        if here(host) {
            looks::darken(event.draw, true);
        }        if own(host) || host.debug_overlay_visible() || !here(host) {
            return;
        }
        let Some(w) = free() else { return };
        let mut pen = pen::Pen::new(event.draw, host, host.millis());
        hud::draw_all(&mut pen, &w);
    }
    fn submit_custom_geometry(&self, host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
        let (Some(w), Some(camera)) = (free(), host.camera()) else { return };
        if !here(host) {
            return;
        }
        let mut marks = mark::Marks::new(event.view.camera, [camera.yaw, camera.pitch], camera.partial_tick);
        MARKS.iter().for_each(|mark| mark(&w, host, &mut marks));
        marks.give(event);
    }

    fn render_frame_pre(&self, host: &mut dyn ClientHost, _: &mut RenderFramePreEvent) {
        terms::frame(host);
        leap::frame(host);
        tools::frame(host);
        let ability = free().and_then(|mut w| w.all.extra.ability.take());
        if let Some(ultimate) = ability {
            extra::cast(host, ultimate);
        }
        count(host.millis());
    }
    fn container_mouse_input_pre(&self, host: &mut dyn ClientHost, event: &mut ContainerMouseInputPreEvent) -> Flow {
        let Some(mut w) = free() else { return Flow::Continue };
        if covers(&w) {
            return Flow::Cancel;
        }
        if let (ContainerMouseInput::Button { pressed: true, .. }, Some(slot)) = (event.input, event.menu.hovered_slot(host)) {
            if tools::refuses(&w, slot) {
                return Flow::Cancel;
            }
            if chests::refuses(&w, host, slot, event.modifiers & 2 != 0) {
                w.out.tell("&cBlocked Rerolling Chest");
                return Flow::Cancel;
            }
        }
        Flow::Continue
    }
    fn screen_render_pre(&self, host: &dyn ClientHost, event: &mut ScreenRenderPreEvent<'_>) -> Flow {
        let Some(mut w) = free() else { return Flow::Continue };
        if event.screen.menu.is_none() {
            if !tools::prices(&mut w, host, event.screen.id) {
                return Flow::Continue;
            }
            let mut pen = pen::Pen::new(event.draw, host, host.millis());
            pen.mouse = event.screen.mouse;
            tools::draw_price(&mut pen, &w);
            return Flow::Cancel;
        }
        let mut pen = pen::Pen::new(event.draw, host, host.millis());
        pen.mouse = event.screen.mouse;
        if terms::draw(&mut pen, &w) || leap::draw(&mut pen, &w) { Flow::Cancel } else { Flow::Continue }
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        if !ours(host, event.screen.id) {
            return;
        }
        let mouse = event.screen.mouse;
        let mut pen = pen::Pen::new(event.draw, host, host.millis());
        pen.mouse = mouse;
        if menu().page == gui::Page::Sim {
            return sims::draw(&mut pen, &mut world());
        }
        menu().draw(&mut pen);
    }
    fn screen_mouse_button_pressed_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        let [_, _, w, h] = event.screen.rect;
        if !ours(host, event.screen.id) {
            if let Some(mut w) = free() {
                if tools::prices(&mut w, host, event.screen.id) {
                    tools::price_press(&mut w, event.screen.mouse, screen_size(host, event.screen));
                    return Flow::Cancel;
                }
                if event.screen.menu.is_some() && tools::pressed(&mut w, host, &gui::button_name(event.button)) {
                    return Flow::Cancel;
                }
            }
            return over_menu(host, event.screen, |w, size| {
                terms::press(w, host, event.screen.mouse, event.button == 1, size);
                if leap::covers(w) {
                    leap::press(w, host.millis(), event.screen.mouse, event.button, size);
                }
            });
        }
        if menu().page == gui::Page::Sim {
            sims::press(&mut world(), host, event.screen.mouse, event.button == 1, [w, h]);
            return Flow::Cancel;
        }
        menu().press(event.screen.mouse, event.button, host.modifiers().shift(), [w, h]);
        Flow::Cancel
    }
    fn screen_mouse_button_released_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
        if !ours(host, event.screen.id) {
            return over_menu(host, event.screen, |_, _| {});
        }
        menu().release();
        Flow::Cancel
    }
    fn screen_mouse_scrolled_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseScrolledPreEvent<'_>) -> Flow {
        if !ours(host, event.screen.id) {
            return Flow::Continue;
        }
        menu().wheel(event.scroll[1] as f32);
        Flow::Cancel
    }
    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, event: &mut ScreenKeyPressedPreEvent<'_>) -> Flow {
        let held = event.modifiers;
        if !ours(host, event.screen.id) {
            if let Some(mut w) = free() {
                if tools::prices(&mut w, host, event.screen.id) && event.key != "key.keyboard.escape" {
                    tools::price_key(&mut w, event.key);
                    return Flow::Cancel;
                }
                if event.screen.menu.is_some() && !event.repeat && tools::pressed(&mut w, host, event.key) {
                    return Flow::Cancel;
                }
            }
            if event.screen.menu.is_some() && !event.repeat && let Some(mut w) = free().filter(|w| leap::covers(w)) && leap::pressed(&mut w, event.key) {
                return Flow::Cancel;
            }
            // The keys a slot answers to click the one under the pointer.
            let covered = event.screen.menu.is_some() && free().is_some_and(|w| terms::covers(&w).is_some());
            if covered && host.all_keybinds().iter().any(|k| k.owner.is_empty() && k.key == event.key && (k.id == "key.drop" || k.id == "key.swapOffhand" || k.id.starts_with("key.hotbar."))) {
                return over_menu(host, event.screen, |w, size| terms::press(w, host, event.screen.mouse, held & 2 != 0, size));
            }
            return Flow::Continue;
        }
        if menu().page == gui::Page::Sim && event.key == "key.keyboard.escape" && sims::back(&mut world()) {
            return Flow::Cancel;
        }
        menu().key(event.key, held & 2 != 0, held & 1 != 0, &|| host.clipboard_text());
        Flow::Cancel
    }
    fn screen_char_typed_pre(&self, host: &dyn ClientHost, event: &mut ScreenCharTypedPreEvent<'_>) -> Flow {
        if !ours(host, event.screen.id) {
            if let Some(mut w) = free() && tools::prices(&mut w, host, event.screen.id) {
                tools::price_typed(&mut w, event.c);
                return Flow::Cancel;
            }
            return Flow::Continue;
        }
        menu().typed(event.c);
        Flow::Cancel
    }
}
