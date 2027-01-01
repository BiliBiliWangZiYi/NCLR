//! HQL, Hypixel Quality Life: every SkyBlock item beside the inventory, a search box, and the
//! recipes of an item (R) and what it is used in (U). The public hooks do it all but what is in
//! `mixins`: clicks in the chat, its filter, and the scoreboard's lines.
use crate::compat::ClientCompat as _;
use crate::compat::MenuCompat as _;

mod compat;
mod aids;
mod bait;
mod binds;
mod blasts;
mod effects;
mod board;
mod buttons;
mod calendar;
mod catches;
mod chat;
mod clock;
mod chest;
pub mod data;
mod boss;
mod coords;
mod cracks;
mod diana;
mod digs;
mod dwarven;
mod enchants;
mod essence;
mod etherwarp;
mod experiment;
mod farm;
mod carnival;
mod factory;
mod feasts;
mod years;
mod rift;
mod zones;
mod crimson;
mod combat;
mod field;
mod finder;
mod fishing;
mod fossil;
mod garden;
mod gear;
mod green;
mod guests;
mod haul;
mod hollows;
mod hotf;
mod hotm;
mod hud;
mod hunt;
mod isles;
mod json;
mod levels;
mod locks;
mod market;
mod minion;
mod missing;
mod mytho;
mod paint;
mod online;
mod forge;
mod party;
mod pet;
mod places;
mod plots;
mod price;
mod profile;
mod rooms;
mod woods;
mod worn;
mod remind;
mod routes;
mod sacks;
mod search;
mod shortcuts;
mod sounds;
mod settings;
mod shards;
mod souls;
mod slay;
mod slayers;
mod stack;
mod storage;
mod sum;
mod theme;
mod trade;
mod trees;
mod ui;
mod waters;

use data::Data;
use mod_api::{ExtractBlockScreenEffectEvent, RenderWeatherEvent, ChatHistoryCapacityEvent};
use crate::compat::{CameraOverlay, CameraOverlayPreEvent, ClientChatClearEvent, ClientHttpResponseEvent, RenderNonLivingPreEvent};
use mod_api::{
    self, ClientTickPostEvent, Command, CommandEvent, ConfigPath, CrosshairTarget, DrawContext, GuiLayerPostEvent, Hand, HostSide, InputKeyEvent, ClientLevelUnloadEvent, ClientPacketBodyEvent, PlayLevelSoundAtPositionEvent, KeyAction, KeyMappingPreEvent, RegisterClientCommandsEvent, ScreenMouseButtonReleasedPreEvent, KeyConflictContext, KeyRegistration, GuiLayerPreEvent, RenderGuiPostEvent, ClientPacketEvent, ClientPacketSendEvent, MenuClick, MouseButton, ServerboundPlayPacket, SoundPlay, SwapWith, RenderTooltipGatherComponentsEvent, ScreenRenderInventoryMobEffectsEvent, Text, TooltipElement, ClientHost, Flow, Hooks, Identifier, ItemStack, PackType, RegistrationContext, Registrar,
    ScreenCharTypedPreEvent, ScreenKeyPressedPreEvent, ScreenMouseButtonPressedPreEvent,
    ScreenMouseDraggedPreEvent, ScreenMouseScrolledPreEvent, ScreenRenderForegroundEvent,
    ClientChatReceivedEvent, ContainerMouseInput, ContainerMouseInputPreEvent, HttpOutcome, MenuRef, MouseGrabPreEvent, ScreenRenderBackgroundEvent, ScreenRenderPostEvent, ScreenRenderPreEvent, ScreenView, SettingSpec,
    GatherSkippedAttributeTooltipsEvent,
    ClipBlock, ClipFluid, SubmitCustomGeometryEvent, ClientBlockChangedEvent,
    InteractionAttempt, InteractionKey, InteractionKeyMappingTriggeredEvent, LoopContext, PlaySoundEvent, RenderFogEvent, ClientParticleAddedEvent, EntityOutlineEvent, RenderLivingPreEvent, RenderHandEvent, RenderNameTagEvent, RenderPlayerPreEvent,
};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use ui::{Key, Options, Place, Ui, World};

static DATA: LazyLock<Data> = LazyLock::new(Data::load);
static UI: LazyLock<Mutex<Ui>> = LazyLock::new(Mutex::default);

/// Until when the pointer stays free, in the game's milliseconds: Hypixel closes a menu before
/// it opens the next, and in between the game would take the pointer for the world and put it in
/// the middle of the window. 0 when nothing is awaited.
static FREE: AtomicU64 = AtomicU64::new(0);
/// Whether the game wanted the pointer meanwhile: it is owed when no menu came.
static OWED: AtomicBool = AtomicBool::new(false);
static SEARCH: LazyLock<Mutex<search::Search>> = LazyLock::new(Mutex::default);
fn searches() -> MutexGuard<'static, search::Search> {
    SEARCH.lock().unwrap_or_else(PoisonError::into_inner)
}
/// What the sign that closes is to have on its lines.
type Written = Vec<(usize, String)>;
static SIGN: Mutex<Written> = Mutex::new(Vec::new());
/// What `mixins/sign_search` writes on the sign, once.
pub fn sign_lines() -> Written {
    std::mem::take(&mut *SIGN.lock().unwrap_or_else(PoisonError::into_inner))
}
/// Whether HQL's search box shows in the place of the sign on the screen.
fn searching(host: &dyn ClientHost, screen: &str) -> bool {
    screen.ends_with("sign_edit")
        && on(host, "enabled")
        && on(host, "market_search")
        && here(host)
        && matches!(host.editor_overlay(), Some(mod_api::EditorOverlayView::Sign { lines, .. }) if searches().asks(&lines))
        && searches().begins(&Game(host))
}
/// How long a menu asked for may take, and how long after the one before closed.
const COMING: u64 = 1500;
const BETWEEN: u64 = 700;
/// The menu came, or the player wants none.
fn arrived() {
    FREE.store(0, Relaxed);
    OWED.store(false, Relaxed);
}

/// The keys' ids in Options > Controls, and where they start.
const KEYS: [(&str, &str); 14] = [("recipe", "key.keyboard.r"), ("utility", "key.keyboard.u"), ("lock", "key.keyboard.l"), ("search", "key.keyboard.o"), ("bind", "key.keyboard.b"), ("warp", "key.keyboard.v"), ("shaft", "key.keyboard.v"), ("fuse", "key.keyboard.g"), ("confirm", "key.keyboard.h"), ("zoom", "key.keyboard.c"), ("copy", "key.mouse.middle"), ("maddox", "key.keyboard.j"), ("farmlock", "key.keyboard.k"), ("pest", "key.keyboard.y")];
const BIND: usize = 4;
const WARP: usize = settings::WARP;
const SHAFT: usize = settings::SHAFT;
const LOCK: usize = 2;
const FIND: usize = 3;
/// The chest the player last clicked, by its place and that of its other half, and when.
type Chest = (String, Option<String>);
static CLICKED: Mutex<Option<(u64, Chest)>> = Mutex::new(None);
/// The menu of a chest, and which it is.
static OPENED: Mutex<Option<(MenuRef, Option<Chest>)>> = Mutex::new(None);
/// How long after the click its menu may come, in milliseconds.
const CLICK: u64 = 3000;

/// What keeps who wears a head off the locator bar.
const HEAD: &str = "minecraft:waypoint_transmit_range_hide";

/// What a command or a key opens.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Show {
    Settings,
    Buttons,
    Search,
    Profile,
    Hud,
    Shortcuts,
}

static LOCKS: Mutex<locks::Locks> = Mutex::new(locks::Locks::new());
/// The hotbar slot a number key chose last, and when: the game goes there within a tick only.
static CHOSEN: Mutex<(u64, usize)> = Mutex::new((0, 0));
/// Whether a press on a locked item was kept from the game, whose release must be too.
static KEPT: AtomicBool = AtomicBool::new(false);

/// What `mixins/` asks. The scoreboard: whether HQL's shows in the place of the game's, whether it
/// wants the lines again, a line with its colours as `§` codes, and the lines.
pub fn board_replaces() -> bool {
    board::replaces()
}
pub fn board_due() -> bool {
    board::due()
}
pub fn board_line(chars: impl Iterator<Item = (char, Option<u32>, bool)>) -> String {
    board::coded(chars)
}
pub fn board_feed(title: String, rows: Vec<String>) {
    board::feed(title, rows);
}
/// The chat: what a message must hold to show, and a click in it.
pub fn chat_filter() -> Option<&'static str> {
    chat::filter()
}
pub fn chat_press(x: f64, y: f64, high: f32) -> bool {
    let command = chat::press([x as f32, y as f32], high);
    let taken = command.is_some();
    later().send.extend(command);
    taken
}
/// Whether a message goes in the place of the same one before.
pub fn chat_stacks(message: &str) -> bool {
    chat::stacks(message)
}
/// Whether a message was just clicked with the middle button, asked once.
pub fn chat_middle() -> bool {
    COPIES.swap(false, Relaxed)
}
/// Its text as it is to be copied.
pub fn chat_text(message: &str) -> String {
    message.replace(chat::MARK, "")
}

const ID: &str = "hql";
/// How many ticks a screen asked for waits for the one before to go.
const PATIENCE: u8 = 20;

/// The keys as last read, and when.
static BOUND: Mutex<Option<(u64, [Key; 14])>> = Mutex::new(None);
/// Where another mod, a list of mods, writes the time in milliseconds to have the settings opened,
/// and the last time written there that was answered.
const OPEN: &str = "open";
static HEARD: AtomicU64 = AtomicU64::new(0);
/// When that was last looked at.
static LISTENED: AtomicU64 = AtomicU64::new(0);

/// What only a tick may do.
#[derive(Default)]
struct Later {
    /// Pages of the web to ask, each with its number.
    ask: Vec<(String, u64)>,
    keys: Vec<(usize, String)>,
    send: Vec<String>,
    /// The commands of the player's shortcuts, ours or the server's.
    run: Vec<String>,
    /// Lines for the player's own chat, with `§` codes.
    tell: Vec<String>,
    /// A window of ours, and the ticks left to try.
    open: Option<(Show, u8)>,
    /// Whose profiles it is to show, "" for the player's own; what the settings are to look for.
    who: String,
    /// Closes our own screen.
    leave: bool,
    /// Starts the session of the mines' trackers again.
    dig: bool,
    /// Those of the forests.
    chop: bool,
    slay: bool,
    farm: bool,
    sea: bool,
    fest: bool,
    zone: bool,
    /// What to write on the sign that is open before closing it.
    sign: Option<String>,
    /// The same, by the number of each line.
    lines: Written,
    /// The slot of the fusion's menu to click, and what was in it.
    fuse: Option<(usize, String)>,
}
static LATER: LazyLock<Mutex<Later>> = LazyLock::new(Mutex::default);
fn later() -> MutexGuard<'static, Later> {
    LATER.lock().unwrap_or_else(PoisonError::into_inner)
}
/// Whether `command` is one of ours: `/hql` opens the settings, `/hql button` the
/// editor and `/hql search` the search; `/pv` the profiles of a player.
fn opens(command: &str) -> Option<Show> {
    let command = command.to_lowercase();
    let mut words = command.split_whitespace();
    let first = words.next()?;
    if first == "pv" {
        return Some(Show::Profile);
    }
    if first == "hud" {
        return Some(Show::Hud);
    }
    (first == "hql").then(|| match words.next() {
        Some(word) if word.starts_with("button") => Show::Buttons,
        Some("search" | "find") => Show::Search,
        Some("shortcut" | "shortcuts") => Show::Shortcuts,
        _ => Show::Settings,
    })
}
/// The player `/pv` is asked for; what to look for in the settings when `/hql` has no such command.
fn whom(command: &str) -> String {
    let command = command.trim();
    if let Some((_, rest)) = command.split_once(char::is_whitespace).filter(|(first, _)| first.eq_ignore_ascii_case("hql")) {
        // These are commands, elsewhere than on SkyBlock too.
        let own = match rest.to_lowercase().split_whitespace().collect::<Vec<_>>()[..] {
            ["route" | "way", ..] | ["mining", "reset"] | ["souls", "reset" | "all"] | ["cats", "reset" | "all"] | ["notif", ..] | ["greenhouse", ..] | ["speed", _] | ["farm", "start"] => true,
            _ => opens(command) != Some(Show::Settings),
        };
        return if own { String::new() } else { rest.trim().to_owned() };
    }
    command.split_whitespace().nth(1).unwrap_or_default().to_owned()
}
/// The short commands, and what each stands for.
const SHORT: [(&str, &str); 3] = [("dh", "warp dungeon_hub"), ("i", "is"), ("h", "hub")];
/// The places `/warp` knows, by all their names: each is a command of its own. From the page "Fast
/// Travel" of the wiki, without those nobody can unlock.
const WARPS: &[&str] = &[
    "home", "island", "village", "museum", "da", "castle", "crypts", "crypt", "carnival", "wizard", "tower", "wiz", "wizard_tower", "elizabeth", "stonks", "taylor",
    "dungeon_hub", "dungeons", "dhub", "barn", "farming", "desert", "trapper", "trap", "glowing", "park", "trees", "howl", "howling_cave", "wolf_cave", "jungle",
    "golem", "golemforge", "gold", "deep", "dwarves", "dmines", "mines", "deeper", "forge", "basecamp", "base", "camp", "glacite", "tunnel", "tunnels", "gt",
    "crystals", "hollows", "ch", "nucleus", "cn", "nuc", "spider", "spiders", "mound", "top", "nest", "arachne", "end", "drag", "dragons", "void", "sepulture",
    "isle", "crimson", "nether", "ci", "skull", "kuudra", "smoldering", "smold", "smoldering_tomb", "wasteland", "garden", "jerry", "winter", "workshop",
    "rift", "the_rift", "bayou", "backwater", "moonglade", "galatea", "marsh", "murkwater", "murk", "murkwater_loch", "loch",
    "torrhus", "canyon", "torrhus_canyon", "springs", "torrhus_springs", "safari", "safari_zone", "lotus", "atoll",
];
/// Where a command that is the name of a warp, alone, leads.
fn warp(command: &str) -> Option<String> {
    let command = command.trim().trim_start_matches('/');
    WARPS.iter().find(|w| w.eq_ignore_ascii_case(command)).map(|w| format!("warp {w}"))
}
fn tps(command: &str) -> bool {
    command.trim().trim_start_matches('/').eq_ignore_ascii_case("tps")
}
/// Tells how fast the server runs, in the player's own chat.
fn tell_tps(host: &mut dyn ClientHost) {
    let tps = ui().hud.tps();
    let line = match tps {
        Some(tps) => {
            let colour = if tps >= 18.0 { 'a' } else if tps >= 14.0 { 'e' } else { 'c' };
            format!("§6HQL §8> §7{} : §{colour}{}", Game(host).say("hql.tps"), format!("{tps:.1}").replace('.', ","))
        }
        None => format!("§6HQL §8> §7{}", Game(host).say("hql.tps.wait")),
    };
    let _ = host.chat_line(paint::styled(&line));
}
/// Does what a command of ours says: false when it is none.
fn keeps_chat(host: &dyn ClientHost) -> bool {
    on(host, "enabled") && on(host, "chat_keep")
}

fn obey(host: &mut dyn ClientHost, typed: &str) -> bool {
    if typed.trim() == "chat clear" && keeps_chat(host) {
        host.clear_chat(false);
        return true;
    }
    // Elsewhere they may mean something else.
    if let Some(command) = long(typed).filter(|_| here(host)) {
        later().send.push(command.to_owned());
        return true;
    }
    // The other games of Hypixel may have some of these names.
    if let Some(command) = warp(typed).filter(|_| here(host) && skyblock(host)) {
        later().send.push(command);
        return true;
    }
    if let Some(order) = remind::order(typed) {
        let mut ui = ui();
        let said = ui.reminders.obey(&Game(host), order, hud::unix());
        later().tell.extend(said.into_iter().map(|line| format!("\u{a7}6HQL \u{a7}8> {line}")));
        return true;
    }
    if tps(typed) && here(host) {
        tell_tps(host);
        return true;
    }
    if let Some(title) = coords::order(typed).filter(|_| here(host) && skyblock(host)) {
        send_coords(host, title.as_deref());
        return true;
    }
    if here(host) && skyblock(host) && (digs::order(host, typed) || woods::order(host, typed) || garden::order(host, typed)) {
        return true;
    }
    if let Some(all) = souls::order(typed).filter(|_| here(host) && skyblock(host)) {
        order_souls(host, all);
        return true;
    }
    // Another server may have a /pv of its own.
    let Some(window) = opens(typed).filter(|w| !matches!(w, Show::Profile | Show::Hud) || here(host)) else { return false };
    let mut later = later();
    (later.open, later.who) = (Some((window, PATIENCE)), whom(typed));
    true
}
/// What `command` stands for, if it is one of the short ones, alone.
fn long(command: &str) -> Option<&'static str> {
    let command = command.trim().trim_start_matches('/');
    SHORT.iter().find(|s| s.0.eq_ignore_ascii_case(command)).map(|s| s.1)
}
/// The player's keys: the game lists every key there is, so twice a second is enough.
fn keys(host: &dyn ClientHost) -> [Key; 14] {
    let (mut bound, now) = (BOUND.lock().unwrap_or_else(PoisonError::into_inner), host.millis());
    if let Some((at, keys)) = &*bound
        && now.saturating_sub(*at) < 500
    {
        return keys.clone();
    }
    let all = host.all_keybinds();
    let keys = KEYS.map(|(id, default)| {
        let found = all.iter().find(|k| k.owner == "hql" && k.id == id);
        let (name, held) = found.map_or((default, 0), |k| (k.key.as_str(), k.modifiers));
        let glyph = host.key_input_glyph(name).map(|g| g.label().to_owned());
        let with: String = [(1, "Shift+"), (2, "Ctrl+"), (4, "Alt+")].into_iter().filter(|m| held & m.0 != 0).map(|m| m.1).collect();
        Key { name: name.to_owned(), held, label: with + glyph.as_deref().unwrap_or("-") }
    });
    *bound = Some((now, keys.clone()));
    keys
}

fn ui() -> MutexGuard<'static, Ui> {
    UI.lock().unwrap_or_else(PoisonError::into_inner)
}

/// When to ask each source for its prices again, in the game's milliseconds.
static ASK: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
/// The one after the prices: who the mayor is, and how long that is good for, in milliseconds.
const MAYOR: usize = 3;
const REIGNS: u64 = 20 * 60 * 1000;

/// Whether a file goes with the mod's data, not with its settings.
fn in_data(name: &str) -> bool {
    name.starts_with("storage/") || name.starts_with("profile/")
}

struct Game<'a>(&'a dyn ClientHost);

impl World for Game<'_> {
    fn stack(&self, snbt: &str) -> Option<ItemStack> {
        self.0.item_from_snbt(snbt)
    }
    fn has_model(&self, model: &str) -> bool {
        let (space, path) = model.split_once(':').unwrap_or(("minecraft", model));
        space == "minecraft"
            || Identifier::parse(&format!("{space}:items/{path}.json"))
                .is_ok_and(|id| self.0.resource(PackType::ClientResources, &id).is_some())
    }
    fn say(&self, key: &str) -> String {
        self.0.translate(key).unwrap_or_else(|| key.to_owned())
    }
    fn millis(&self) -> u64 {
        self.0.millis()
    }
    fn width(&self, text: &Text) -> f32 {
        self.0.text_width(text).unwrap_or(0) as f32
    }
    fn set(&self, key: &str, value: &str) {
        self.0.set_setting("hql", key, value);
    }
    fn bind(&self, which: usize, key: &str) {
        later().keys.push((which, key.to_owned()));
    }
    fn browse(&self, url: &str) -> bool {
        self.0.open_url(url)
    }
    fn shift(&self) -> bool {
        self.0.modifiers().shift()
    }
    fn paste(&self) -> Option<String> {
        self.0.clipboard_text()
    }
    fn copy(&self, text: &str) -> bool {
        self.0.set_clipboard_text(text)
    }
    fn run(&self, command: &str) {
        if storage::opens(command) || command.starts_with("bz ") {
            FREE.store(self.0.millis() + COMING, Relaxed);
        }
        later().send.push(command.to_owned());
    }
    fn load(&self, name: &str) -> Option<String> {
        if in_data(name) {
            let path = ConfigPath::new(name).ok()?;
            return String::from_utf8(self.0.data_files().read(&path).ok()?).ok();
        }
        let path = ConfigPath::new(&format!("{ID}/{name}")).ok()?;
        String::from_utf8(self.0.config_files().read(&path).ok()?).ok()
    }
    fn snbt(&self, stack: &ItemStack) -> Option<String> {
        self.0.item_to_snbt(stack)
    }
    fn lines(&self, stack: &ItemStack) -> Vec<String> {
        let name = stack.display_name_plain(self.0).unwrap_or_else(|| stack.item().id(self.0).to_string());
        stack::described(stack.components().map(|c| c.as_nbt()), name)
    }
    fn wanted(&self, _: &str, stack: Option<&ItemStack>, asked: &[String], lore: bool) -> bool {
        stack.is_some_and(|stack| stack::wanted(self.0, &DATA, stack, asked, lore))
    }
    fn thing(&self, snbt: &str, prices: &price::Prices) -> Option<finder::Thing> {
        let stack = self.0.item_from_snbt(snbt)?;
        let (lines, item) = (self.lines(&stack), stack::identify(self.0, &DATA, &stack));
        let (each, count) = (prices.each(&DATA, stack::tag(&stack), &lines, item), f64::from(stack.count()));
        Some(finder::Thing::new(&DATA, Some(stack), item, lines, count, each))
    }
    fn is(&self, key: &str) -> bool {
        on(self.0, key)
    }
    fn fetch(&self, url: &str, number: u64) {
        later().ask.push((url.to_owned(), number));
    }
    fn area(&self) -> String {
        let tab = self.0.client_session().client_tab_list();
        tab.and_then(|tab| stack::island(tab.entries.iter().map(|e| e.display.plain()))).unwrap_or_default()
    }
    fn keep(&self, name: &str, text: &str) {
        if in_data(name) {
            if let Ok(path) = ConfigPath::new(name) {
                let _ = self.0.data_files().write(&path, text.as_bytes());
            }
            return;
        }
        if let Ok(path) = ConfigPath::new(&format!("{ID}/{name}")) {
            // A full disk loses the change, not the game.
            let _ = self.0.config_files().write(&path, text.as_bytes());
        }
    }
}

fn on(host: &dyn ClientHost, key: &str) -> bool {
    host.setting_bool(key).unwrap_or(true)
}
/// The theme chosen: its place, and the player's own colour.
fn theme_of(host: &dyn ClientHost) -> (usize, u32) {
    let accent = 0xFF00_0000 | host.setting_color("theme_color").unwrap_or(paint::UNMIXED & 0xFF_FFFF);
    (host.setting_choice("theme").unwrap_or(paint::VANILLA as _) as usize, accent)
}
/// Whether the mod's own colours show, and not the game's greys; from here on what is drawn is in
/// those of the theme.
fn dress(host: &dyn ClientHost) -> bool {
    let (n, accent) = theme_of(host);
    let theme = paint::theme(n, accent);
    paint::set_theme(theme);
    theme != paint::Theme::Vanilla
}
fn options(host: &dyn ClientHost) -> Options {
    let (theme, accent) = theme_of(host);
    Options {
        theme,
        accent,
        place: match host.setting_choice("search_position") {
            Some(1) => Place::Left,
            Some(2) => Place::Right,
            _ => Place::Mid,
        },
        keys: keys(host),
        everywhere: host.setting_bool("buttons_everywhere").unwrap_or(false),
        colours: dress(host),
        prices: on(host, "item_prices"),
        span: span(host),
        stays: stays(host),
        blasts: blasts::chosen(host),
        picks: std::array::from_fn(|n| settings::picked(host, n)),
    }
}
/// How long the marks of the chat stay, by its place among the choices.
fn stays(host: &dyn ClientHost) -> usize {
    host.setting_choice("waypoint_time").map_or(coords::USUAL, |n| (n as usize).min(coords::STAYS.len() - 1))
}
fn span(host: &dyn ClientHost) -> mytho::Span {
    host.setting_choice("diana_span").map_or_else(Default::default, |n| mytho::Span::of(n as usize))
}

/// Diana's burrows. Never held while a packet is sent: the game asks for it then.
static DIANA: LazyLock<Mutex<diana::Diana>> = LazyLock::new(Mutex::default);
fn burrows() -> MutexGuard<'static, diana::Diana> {
    DIANA.lock().unwrap_or_else(PoisonError::into_inner)
}
/// Diana's rare creatures; held as briefly.
static BOSSES: LazyLock<Mutex<boss::Bosses>> = LazyLock::new(Mutex::default);
fn bosses() -> MutexGuard<'static, boss::Bosses> {
    BOSSES.lock().unwrap_or_else(PoisonError::into_inner)
}
/// Whether the player wants to hear of `mob`.
fn boss_wanted(host: &dyn ClientHost, mob: &str) -> bool {
    on(host, "diana_boss") && boss::SWITCHES.iter().any(|s| s.0 == mob && on(host, s.1))
}
/// The one to go to.
fn boss_ahead(host: &dyn ClientHost) -> Option<boss::Boss> {
    if !HUB.load(Relaxed) {
        return None;
    }
    bosses().last(|mob| boss_wanted(host, mob)).cloned()
}
/// Whether a new one is to be heard at the next tick.
static RINGS: AtomicBool = AtomicBool::new(false);
/// Whether the player is on Diana's island.
static HUB: AtomicBool = AtomicBool::new(false);
/// Whether the player is where burrows are, as last looked at, and when.
static HUNTS: AtomicBool = AtomicBool::new(false);
static LOOKED: AtomicU64 = AtomicU64::new(0);
/// The numbers this connection gives the particles; asked again in each world.
static NUMBERS: Mutex<Option<[i32; 5]>> = Mutex::new(None);
fn numbers(host: &dyn ClientHost) -> Option<[i32; 5]> {
    let mut known = NUMBERS.lock().unwrap_or_else(PoisonError::into_inner);
    if known.is_none() {
        let kind = Identifier::parse("minecraft:particle_type").ok()?;
        let mut all = [-1; 5];
        for (n, name) in diana::PARTICLES.into_iter().enumerate() {
            all[n] = host.registry_protocol_id(&kind, &Identifier::parse(&format!("minecraft:{name}")).ok()?)?;
        }
        *known = Some(all);
    }
    *known
}
fn own_name(host: &dyn ClientHost) -> String {
    host.local_player().and_then(|p| p.entity().name(host)).unwrap_or_default()
}
fn own_place(host: &dyn ClientHost) -> Option<[f64; 3]> {
    host.local_player()?.entity().eye_position(host)
}
/// Whether the player holds a spade of Diana's.
fn holds_spade(host: &dyn ClientHost) -> bool {
    host.local_held_stack(Hand::Main).as_ref().and_then(stack::tag).and_then(|t| stack::text(t, "id")).is_some_and(|id| diana::spade(&id))
}
/// Follows Diana's event: where the burrows are, and what was found.
fn follow_diana(host: &dyn ClientHost) {
    let now = host.millis();
    ui().mytho.tick(now);
    if now.saturating_sub(LOOKED.load(Relaxed)) < 250 {
        return;
    }
    LOOKED.store(now, Relaxed);
    let hub = lockable(host) && Game(host).area() == diana::HUB;
    HUB.store(hub, Relaxed);
    HUNTS.store(hub && on(host, "diana_burrows"), Relaxed);
    let stacks = if hub { host.local_inventory().unwrap_or_default() } else { Vec::new() };
    let ids: Vec<_> = stacks.iter().flatten().filter_map(|s| Some((stack::tag(s).and_then(|t| stack::text(t, "id"))?, i64::from(s.count())))).collect();
    let spade = ids.iter().any(|i| diana::spade(&i.0));
    if hub && let Some(at) = own_place(host) {
        let level = host.client_session().client_level();
        let block = |at: [i32; 3]| host.block_state_string(level?.block_state(host, at)?);
        let ground = |[x, y, z]: [i32; 3]| Some(block([x, y, z])?.contains("grass_block") && !block([x, y + 1, z])?.contains("grass_block"));
        burrows().tick(at, now, &ground);
        // A rare one near may be the kill another player shares.
        if (spade || bosses().any()) && let Some(level) = level {
            let (low, high) = (at.map(|n| n - 30.0), at.map(|n| n + 30.0));
            let near = level.entities_in(host, low, high).unwrap_or_default();
            let seen: Vec<_> = near.into_iter().filter_map(|e| e.custom_name(host).ok().flatten()).filter_map(|name| mytho::rare(&data::plain(&name.plain()))).collect();
            if let Some(mob) = seen.first() {
                ui().mytho.see(mob, now);
            }
            bosses().tick(at, &seen, now);
        }
    }
    let mut ui = ui();
    let ui = &mut *ui;
    if !hub {
        ui.hud.diana = Default::default();
        return;
    }
    open_mytho(host, ui);
    let held = mytho::QUIET.map(|id| ids.iter().filter(|i| i.0 == id).map(|i| i.1).sum());
    let purse = board::latest().rows.iter().find_map(|row| mytho::purse(row));
    ui.mytho.carry(held, purse, host.screen_menu().is_some(), now);
    let shows = spade || ui.mytho.active(now) || haul::paused(None);
    let game = Game(host);
    ui.hud.diana = if shows { ui.mytho.lines(span(host), &ui.prices, &|key| game.say(key)) } else { Default::default() };
    haul::told(None, &mut ui.hud.diana[0]);
}
fn open_mytho(host: &dyn ClientHost, ui: &mut Ui) {
    ui.storage.load(&Game(host));
    let file = ui.storage.file("diana");
    ui.mytho.at(&Game(host), file, calendar::reign(hud::unix()));
}
/// Hears what the party asks, and what Diana's burrows gave.
fn hear_party(host: &dyn ClientHost, line: &str) {
    hear_warp(host, line);
    let (now, own) = (host.millis(), own_name(host));
    let mut ui = ui();
    let ui = &mut *ui;
    ui.party.hear(line, &own, now);
    let told = if HUB.load(Relaxed) { bosses().hear(line, &own, now) } else { None };
    if told.is_some_and(|mob| boss_wanted(host, mob)) {
        RINGS.store(true, Relaxed);
    }
    let Some((from, said)) = party::message(line.trim()) else {
        if lockable(host) && Game(host).area() == diana::HUB {
            open_mytho(host, ui);
            ui.mytho.hear(line, &own, now);
            if let Some(at) = own_place(host) {
                burrows().hear(line, at, now);
                // Not when another player only writes it.
                if let Some(mob) = mytho::mob(line).and_then(mytho::rare).filter(|_| !line.contains(": ")) {
                    RINGS.store(bosses().add(mob, &own, at, now) && boss_wanted(host, mob), Relaxed);
                    if on(host, "diana_share") {
                        ui.party.answer(&boss::tell(mob, at), now);
                    }
                }
            }
        }
        return;
    };
    let what = match party::command(from, said) {
        Some(party::Said::Order(order)) => {
            if on(host, order.switch()) {
                ui.party.order(order, &own, now);
            }
            return;
        }
        Some(party::Said::Ask(what)) if on(host, "diana_answers") && skyblock(host) => what,
        _ => return,
    };
    open_mytho(host, ui);
    let (all, span) = (&ui.mytho, span(host));
    let answer = match what {
        party::Ask::Since(what) => all.tell_since(&what),
        party::Ask::Profit => Some(all.tell_profit(span, &ui.prices)),
        party::Ask::Inquisitors => Some(all.tell_inquisitors(span)),
        party::Ask::Chimeras => Some(all.tell_chimeras(span)),
        party::Ask::Burrows => Some(all.tell_burrows(span)),
        party::Ask::Tps => ui.hud.tps().map(|n| format!("TPS: {n:.1}").replace('.', ",")),
    };
    if let Some(answer) = answer {
        ui.party.answer(&answer, now);
    }
}
static COORDS: LazyLock<Mutex<coords::Marks>> = LazyLock::new(Mutex::default);
fn marks() -> MutexGuard<'static, coords::Marks> {
    COORDS.lock().unwrap_or_else(PoisonError::into_inner)
}
/// Tells the party where the player is, with a title or not, and marks it.
fn send_coords(host: &dyn ClientHost, title: Option<&str>) {
    let Some(feet) = own_feet(host) else { return };
    let at = coords::block(feet);
    let (area, now) = (Some(Game(host).area()), host.millis());
    match title {
        Some(title) => marks().title(title, at, area, now),
        None => marks().add(&own_name(host), at, area, now),
    }
    later().send.push(format!("pc {}", coords::tell(title, at)));
}
/// Hears the places told in the chat. Those of a rare creature are marked as such already.
fn hear_coords(host: &dyn ClientHost, line: &str) {
    if on(host, "chat_coords") && skyblock(host) && !digs::tells(line) && !(HUB.load(Relaxed) && on(host, "diana_boss") && boss::tells(line)) {
        marks().hear(line, &own_name(host), &Game(host).area(), host.millis());
    }
}
fn follow_coords(host: &dyn ClientHost) {
    let mut marks = marks();
    if marks.any() && let Some(feet) = own_feet(host) {
        marks.settle(digs::has_corpse);
        marks.tick(feet, &Game(host).area(), host.millis(), coords::STAYS[stays(host)].1);
    }
}
/// Writes over the places told in the chat who told them and how far they are.
fn name_coords(host: &dyn ClientHost, draw: &mut dyn DrawContext) {
    let (Ok(marks), Some(camera)) = (COORDS.try_lock(), host.camera()) else { return };
    if !marks.any() || !lockable(host) {
        return;
    }
    let eye = std::array::from_fn(|n| camera.position[n]);
    for mark in marks.on(&Game(host).area()) {
        let (label, colour, over) = mark.label(eye);
        if let Some([x, y]) = host.project(over).map(|at| paint::on_screen(at, draw.size())) {
            draw.text(&label, [(x - draw.text_width(&label) / 2.0).floor(), y.floor() - 4.0], colour, true);
        }
    }
}
/// Writes over each burrow what it is and how far.
fn name_burrows(host: &dyn ClientHost, draw: &mut dyn DrawContext) {
    if let (Some(boss), Some(camera)) = (boss_ahead(host), host.camera()) {
        let mark = diana::Burrow::boss(boss.at);
        let (label, over) = diana::label(&mark, boss.mob, std::array::from_fn(|n| camera.position[n]));
        if let Some([x, y]) = host.project(over).map(|at| paint::on_screen(at, draw.size())) {
            draw.text(&label, [(x - draw.text_width(&label) / 2.0).floor(), y.floor() - 4.0], 0xFF00_0000 | mark.kind.rgb(), true);
        }
    }
    if !HUNTS.load(Relaxed) || !on(host, "diana_names") {
        return;
    }
    let (Ok(diana), Some(camera)) = (DIANA.try_lock(), host.camera()) else { return };
    let at = std::array::from_fn(|n| camera.position[n]);
    let guesses = on(host, "diana_guess");
    for burrow in diana.burrows().iter().filter(|b| guesses || b.kind != diana::Kind::Guess) {
        let (label, over) = diana::label(burrow, &Game(host).say(burrow.kind.key()), at);
        if let Some([x, y]) = host.project(over).map(|at| paint::on_screen(at, draw.size())) {
            draw.text(&label, [(x - draw.text_width(&label) / 2.0).floor(), y.floor() - 4.0], 0xFF00_0000 | burrow.kind.rgb(), true);
        }
    }
}

static SOULS: LazyLock<Mutex<souls::Souls>> = LazyLock::new(Mutex::default);
fn fairies() -> MutexGuard<'static, souls::Souls> {
    SOULS.lock().unwrap_or_else(PoisonError::into_inner)
}
/// Where the player's feet are.
fn own_feet(host: &dyn ClientHost) -> Option<[f64; 3]> {
    own_place(host).map(|[x, y, z]| [x, y - 1.62, z])
}
/// The souls, of the profile and the island the player is on.
fn open_souls(host: &dyn ClientHost) -> MutexGuard<'static, souls::Souls> {
    let file = {
        let mut ui = ui();
        ui.storage.load(&Game(host));
        ui.storage.file("souls")
    };
    let mut souls = fairies();
    souls.at(&Game(host), file);
    souls.go(&Game(host).area());
    souls
}
/// Whether those left are marked, and whether the way to the next is.
fn shows_souls(host: &dyn ClientHost) -> Option<(bool, bool)> {
    let (marks, tracks) = (on(host, "fairy_souls"), on(host, "fairy_track"));
    ((marks || tracks) && lockable(host)).then_some((marks, tracks))
}
fn follow_souls(host: &dyn ClientHost) {
    let Some((_, tracks)) = shows_souls(host) else {
        fairies().rest();
        return;
    };
    let mut souls = open_souls(host);
    match own_feet(host).filter(|_| tracks) {
        Some(feet) => souls.track(feet),
        None => souls.rest(),
    }
}
/// Reads the menu that counts them.
fn read_souls(host: &dyn ClientHost, screen: &ScreenView<'_>) {
    static READ: AtomicU64 = AtomicU64::new(0);
    let guide = screen.title.is_some_and(|t| data::plain(&t.plain()).trim() == souls::GUIDE);
    if !guide || host.millis().saturating_sub(READ.load(Relaxed)) < 500 || !skyblock(host) {
        return;
    }
    READ.store(host.millis(), Relaxed);
    let Some(menu) = host.screen_menu() else { return };
    let mut told = Vec::new();
    for stack in (0..).map_while(|n| menu.slot(host, n)).flatten() {
        let lines: Vec<_> = Game(host).lines(&stack).iter().map(|l| data::plain(l)).collect();
        if let Some(counts) = lines.iter().skip(1).find_map(|l| souls::counted(l)) {
            told.extend(lines.into_iter().next().map(|name| (name, counts)));
        }
    }
    if !told.is_empty() {
        let mut souls = open_souls(host);
        for (name, counts) in told {
            souls.told(&Game(host), &name, counts);
        }
    }
}
/// Writes over the souls near, and over the next, what they are and how far.
fn name_souls(host: &dyn ClientHost, draw: &mut dyn DrawContext) {
    let Some((marks, _)) = shows_souls(host) else { return };
    let (Ok(souls), Some(camera)) = (SOULS.try_lock(), host.camera()) else { return };
    let (at, next) = (std::array::from_fn(|n| camera.position[n]), souls.next());
    for soul in souls.missing() {
        let first = next == Some(soul);
        let (label, colour, over) = souls::label(soul, first.then(|| souls.count()), at);
        if !(first || marks && souls::far(over, at) < 60.0) {
            continue;
        }
        if let Some([x, y]) = host.project(over).map(|at| paint::on_screen(at, draw.size())) {
            draw.text(&label, [(x - draw.text_width(&label) / 2.0).floor(), y.floor() - 4.0], colour, true);
        }
    }
}
/// Marks them in the world, the line along the way first: it is what must show if room lacks.
fn mark_souls(host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
    let Some((marks, _)) = shows_souls(host) else { return };
    let (Ok(souls), Some(turn)) = (SOULS.try_lock(), host.camera()) else { return };
    if !souls.path().is_empty() {
        let _ = event.draw.lines(&souls::line(souls.path(), event.view.camera, etherwarp::look([turn.yaw, turn.pitch])));
    }
    let next = souls.next();
    for soul in souls.missing().into_iter().filter(|s| marks || Some(*s) == next) {
        let (quads, lines) = souls::shape(soul, Some(soul) == next);
        let _ = event.draw.quads(&quads);
        let _ = event.draw.lines(&lines);
    }
}
/// Has all the souls of the island found, or none.
fn order_souls(host: &mut dyn ClientHost, all: bool) {
    let name = {
        let mut souls = open_souls(host);
        let name = souls.here().map(str::to_owned);
        name.filter(|name| souls.all(&Game(host), name, all))
    };
    let line = match name {
        Some(name) => format!("§6HQL §8> §d{name} §8: §7{}", Game(host).say(if all { "hql.souls.all" } else { "hql.souls.none" })),
        None => format!("§6HQL §8> §7{}", Game(host).say("hql.souls.here")),
    };
    let _ = host.chat_line(paint::styled(&line));
}

/// The warp to the next burrow, when it is faster than going there.
fn warp_ahead(host: &dyn ClientHost) -> Option<usize> {
    if !HUB.load(Relaxed) {
        return None;
    }
    let usable = std::array::from_fn(|n| n == 0 || on(host, diana::WARPS[n].key));
    let at = own_place(host)?;
    // A rare creature doesn't wait: while there is one, the burrows do.
    if let Some(boss) = boss_ahead(host) {
        return diana::shorter(at, boss.at, &usable);
    }
    if !HUNTS.load(Relaxed) {
        return None;
    }
    DIANA.try_lock().ok()?.warp(at, &usable)
}
/// The number of the end crystals among the kinds of entities.
fn end_crystal(host: &dyn ClientHost) -> Option<i32> {
    static KIND: Mutex<Option<i32>> = Mutex::new(None);
    let mut kind = KIND.lock().unwrap_or_else(PoisonError::into_inner);
    if kind.is_none() {
        *kind = host.registry_protocol_id(&Identifier::parse("minecraft:entity_type").ok()?, &Identifier::parse("minecraft:end_crystal").ok()?);
    }
    *kind
}
/// Whether the party can be warped to the Mineshaft just entered, as told on the screen.
static CALLS: AtomicBool = AtomicBool::new(false);
/// How long that is told, and between two warps of the party, in milliseconds.
const CALLING: u64 = 3000;
const RECALLS: u64 = 4000;
/// When the party was last warped.
static CALLED: AtomicU64 = AtomicU64::new(0);
/// Tells in the middle of the screen which warp to take, and with what key.
fn tell_warp(host: &dyn ClientHost, draw: &mut dyn DrawContext) {
    if CALLS.load(Relaxed) {
        diana::draw_warp(draw, &Game(host).say("hql.shaft.party"), &keys(host)[SHAFT].label);
        return;
    }
    let warp = if on(host, "diana_warp") { warp_ahead(host) } else { None };
    if let (Some(boss), Some(at)) = (boss_ahead(host), own_place(host)) {
        boss::draw(draw, &boss, at, warp.is_some(), host.millis());
    }
    let Some(warp) = warp else { return };
    diana::draw_warp(draw, diana::WARPS[warp].name, &keys(host)[WARP].label);
}
/// The warp last asked with the key, and when.
static WARPED: Mutex<Option<(u64, usize)>> = Mutex::new(None);
/// The one the server just refused, to tell at the next tick; 0 for none.
static LOCKED: AtomicU64 = AtomicU64::new(0);
/// Takes the warp when its key was pressed.
fn follow_warp(host: &mut dyn ClientHost) {
    if RINGS.swap(false, Relaxed) {
        let _ = host.play_local_sound(&SoundPlay::ui("minecraft:block.note_block.pling"), 0);
    }
    let locked = LOCKED.swap(0, Relaxed) as usize;
    if locked != 0 {
        let line = Game(host).say("hql.diana.locked").replace("{}", diana::WARPS[locked].name);
        let _ = host.show_action_bar(paint::styled(&line));
    }
    // Held, it counts again and again.
    let mut click = |which: usize| {
        let mut pressed = false;
        while host.consume_click(ID, KEYS[which].0) {
            pressed = true;
        }
        pressed
    };
    let maddox = click(settings::MADDOX);
    let (mut pressed, mut calls) = (click(WARP), click(SHAFT));
    let (still, hunts) = (click(settings::FARMLOCK), click(settings::PEST));
    if still && lockable(host) {
        garden::still(host);
    }
    if hunts && lockable(host) {
        garden::hunt(host);
    }
    if maddox && lockable(host) {
        slayers::call();
    }
    // On one same key, the game may tell only one of the two.
    let bound = keys(host);
    if bound[WARP].name == bound[SHAFT].name {
        (pressed, calls) = (pressed || calls, pressed || calls);
    }
    call_party(host, calls);
    if !pressed || !HUB.load(Relaxed) {
        return;
    }
    let mut last = WARPED.lock().unwrap_or_else(PoisonError::into_inner);
    let now = host.millis();
    if last.is_some_and(|l| now.saturating_sub(l.0) < 1000) {
        return;
    }
    let Some(warp) = warp_ahead(host) else {
        let _ = host.show_action_bar(paint::styled(&Game(host).say("hql.diana.no_warp")));
        return;
    };
    *last = Some((now, warp));
    later().send.push(diana::WARPS[warp].command());
}
/// Whether the zoom's key is held, in the world.
fn zooms(host: &dyn ClientHost) -> bool {
    host.is_down(ID, KEYS[settings::ZOOM].0) && on(host, "enabled")
}
/// In a Mineshaft, warps the party when the key was pressed, and tells of it while one just came in.
fn call_party(host: &dyn ClientHost, pressed: bool) {
    let now = host.millis();
    let Some((past, party)) = digs::shaft(now) else {
        CALLS.store(false, Relaxed);
        return;
    };
    let called = CALLED.load(Relaxed);
    if pressed && now.saturating_sub(called) >= RECALLS {
        CALLED.store(now, Relaxed);
        ui().party.call(now);
        CALLS.store(false, Relaxed);
        return;
    }
    let fresh = past < CALLING && called < now.saturating_sub(past);
    CALLS.store(fresh && on(host, "shaft_warp") && (party || ui().party.leader().is_some()), Relaxed);
}
/// A warp the player doesn't have is no longer proposed.
fn hear_warp(host: &dyn ClientHost, line: &str) {
    if !line.to_lowercase().contains("unlocked this fast travel") {
        return;
    }
    let last = WARPED.lock().unwrap_or_else(PoisonError::into_inner).take();
    if let Some((_, warp)) = last.filter(|l| l.1 != 0 && host.millis().saturating_sub(l.0) < 5000) {
        Game(host).set(diana::WARPS[warp].key, "false");
        LOCKED.store(warp as u64, Relaxed);
    }
}

/// Whether the player is where the mod is wanted.
fn here(host: &dyn ClientHost) -> bool {
    // A server that hasn't said its name yet counts too.
    host.client_session().client_server_brand().is_none_or(|brand| brand.to_lowercase().contains("hypixel"))
}
/// Whether the player is on SkyBlock, as last looked at, and when.
static SKYBLOCK: Mutex<Option<(u64, bool)>> = Mutex::new(None);
/// When a game of the experimentation table was last open.
static PLAYED: AtomicU64 = AtomicU64::new(0);
/// When one where a wrong click loses was last seen open: the server then hears of no click but
/// those HQL sends. The game sends more than one sees: as the button is let go, along a drag, for a key.
static GUARDED: AtomicU64 = AtomicU64::new(0);
/// Whether the key or the button that copies was pressed over the open chat, and the message not copied yet.
static COPIES: AtomicBool = AtomicBool::new(false);
/// Whether the click being sent is HQL's own.
static SENDS: AtomicBool = AtomicBool::new(false);
/// The list and the buttons are for SkyBlock alone, not for Hypixel's lobbies and other games.
fn skyblock(host: &dyn ClientHost) -> bool {
    let (mut known, now) = (SKYBLOCK.lock().unwrap_or_else(PoisonError::into_inner), host.millis());
    if let Some((at, yes)) = *known
        && now.saturating_sub(at) < 500
    {
        return yes;
    }
    let tab = host.client_session().client_tab_list();
    let yes = tab.is_some_and(|tab| stack::names_island(tab.entries.iter().map(|e| e.display.plain())))
        // The player list comes a moment after the world, and can be changed on Hypixel.
        || host.screen_menu().is_some_and(|menu| {
            (0..).map_while(|n| menu.slot(host, n)).flatten().any(|stack| stack::marked(&DATA, &stack))
        })
        || PLAYED.load(Relaxed) + 1000 > now;
    *known = Some((now, yes));
    yes
}
/// Whether this is an inventory or a container on Hypixel, whose tooltips scroll.
fn near(host: &dyn ClientHost, screen: &str) -> bool {
    screen == "inventory" && on(host, "enabled") && here(host)
}
/// Whether the list and the buttons go beside this screen.
fn ours(host: &dyn ClientHost, screen: &str) -> bool {
    near(host, screen) && skyblock(host)
}

/// Whether items can be locked: where the list shows.
fn lockable(host: &dyn ClientHost) -> bool {
    on(host, "enabled") && here(host) && skyblock(host)
}
fn locks() -> MutexGuard<'static, locks::Locks> {
    LOCKS.lock().unwrap_or_else(PoisonError::into_inner)
}
fn locked(host: &dyn ClientHost, stack: Option<&ItemStack>) -> bool {
    stack.is_some_and(|stack| {
        // The coins of the Safari are there to be thrown.
        if woods::wild() && on(host, "safari_coins") && woods::throwable(stack) {
            return false;
        }
        let mut locks = locks();
        locks.any(&Game(host)) && locks.has(&Game(host), &locks::of(host, stack))
    })
}
/// The player's own stack in slot `n` of the open menu.
fn own_stack(host: &dyn ClientHost, menu: MenuRef, n: usize) -> Option<ItemStack> {
    let count = (0..).map_while(|n| menu.slot(host, n)).count();
    locks::own(count).contains(&n).then(|| menu.slot(host, n).flatten()).flatten()
}
/// The player's own inventory, open.
fn own_menu(host: &dyn ClientHost) -> Option<MenuRef> {
    host.screen_menu().filter(|menu| (0..).map_while(|n| menu.slot(host, n)).count() == binds::MENU)
}
fn open_binds(host: &dyn ClientHost, ui: &mut Ui) {
    ui.storage.load(&Game(host));
    let file = ui.storage.file("binds");
    ui.binds.at(&Game(host), file);
}
/// What a click with shift swaps: `Some(None)` when one of the two is locked, `None` when it is no
/// such click.
fn bound(host: &dyn ClientHost, menu: MenuRef) -> Option<Option<(usize, u8)>> {
    if !host.modifiers().shift() || !lockable(host) || own_menu(host) != Some(menu) || menu.carried(host).flatten().is_some() {
        return None;
    }
    let slot = menu.hovered_slot(host)?;
    let (place, bar) = {
        let mut ui = ui();
        open_binds(host, &mut ui);
        ui.binds.swap(slot)?
    };
    let stays = |n: usize| locked(host, menu.slot(host, n).flatten().as_ref());
    Some((!stays(place) && !stays(36 + usize::from(bar))).then_some((place, bar)))
}
/// Whether the pointer is on a locked item of the player's.
fn on_locked(host: &dyn ClientHost, menu: MenuRef) -> bool {
    menu.hovered_slot(host).is_some_and(|n| locked(host, own_stack(host, menu, n).as_ref()))
}
/// Whether the item in slot `n` of the hotbar is locked.
fn hotbar_locked(host: &dyn ClientHost, n: usize) -> bool {
    host.local_inventory().is_some_and(|all| locked(host, all.get(n).and_then(Option::as_ref)))
}
/// `key.hotbar.3` is slot 2.
fn hotbar_key(mapping: &str) -> Option<usize> {
    mapping.strip_prefix("key.hotbar.")?.parse::<usize>().ok()?.checked_sub(1)
}
/// Whether `key`, pressed over the open menu, would throw or move a locked item.
fn would_move(host: &dyn ClientHost, key: &str) -> bool {
    let Some(menu) = host.screen_menu() else { return false };
    if menu.hovered_slot(host).is_none() || !locks().any(&Game(host)) {
        return false;
    }
    host.all_keybinds().iter().filter(|k| k.owner.is_empty() && k.key == key).any(|k| match k.id.as_str() {
        "key.drop" => on_locked(host, menu),
        "key.swapOffhand" => on_locked(host, menu) || locked(host, host.local_held_stack(Hand::Off).as_ref()),
        id => hotbar_key(id).is_some_and(|n| on_locked(host, menu) || hotbar_locked(host, n)),
    })
}

/// Whether `key`, pressed over the open menu, would throw something dear.
fn throws(host: &dyn ClientHost, key: &str) -> bool {
    let Some(menu) = host.screen_menu().filter(|_| lockable(host)) else { return false };
    let drops = host.all_keybinds().iter().any(|k| k.owner.is_empty() && k.key == key && k.id == "key.drop");
    drops && menu.hovered_slot(host).is_some_and(|n| market::guards(host, own_stack(host, menu, n).as_ref()))
}

/// Whether this is the screen `/hql` opens.
fn own(host: &dyn ClientHost, screen: &str) -> bool {
    screen == "mod" && host.mod_screen() == Some(ID)
}
fn either(host: &dyn ClientHost, screen: &str) -> bool {
    ours(host, screen) || own(host, screen)
}

/// How this screen is painted, if it is to be.
fn painted(host: &dyn ClientHost, screen: &ScreenView<'_>) -> Option<theme::Panel> {
    let title = screen.title.map(Text::plain);
    theme::panel(screen.menu, title.as_deref()).filter(|_| dress(host))
}
/// Where the game's own recipe button shows, which HQL takes the place of.
fn book_button(host: &dyn ClientHost, screen: &ScreenView<'_>) -> Option<[f32; 4]> {
    let own = near(host, screen.id) && screen.menu.is_none() && screen.title.is_none();
    theme::book_button(screen.rect, &host.screen_exclusion()).filter(|_| own)
}
/// Whether the equipment goes beside the player: in their own inventory, its recipe book closed.
fn gear_shows(host: &dyn ClientHost, screen: &ScreenView<'_>) -> bool {
    book_button(host, screen).is_some() && skyblock(host) && on(host, "equipment")
}
/// What the experimentation table's slots show.
fn cells(host: &dyn ClientHost, menu: MenuRef) -> Vec<Option<experiment::Cell>> {
    let cell = |stack: ItemStack| {
        let id = stack.item().id(host).to_string();
        experiment::Cell {
            item: id.rsplit(':').next().unwrap_or_default().to_owned(),
            name: stack.display_name_plain(host).map(|name| data::plain(&name).trim().to_owned()).unwrap_or_default(),
            shines: mod_api::ItemResource::of(&stack).foil(host),
        }
    };
    (0..54).map_while(|n| menu.slot(host, n)).map(|stack| stack.map(cell)).collect()
}
/// Reads the open menu if it is a game of the experimentation table, a minion or a trade.
fn follow_helpers(host: &dyn ClientHost, ui: &mut Ui, screen: &ScreenView<'_>) {
    let whole = screen.title.map(|t| data::plain(&t.plain())).unwrap_or_default();
    // Its games are nowhere else, and one is not to be forgotten if the player list blinks.
    let game = experiment::titled(&whole);
    if game.is_some() {
        PLAYED.store(host.millis(), Relaxed);
    }
    let title = if skyblock(host) { whole } else { String::new() };
    ui.minion = title.contains(" Minion ") && on(host, "minion_xp");
    ui.partner = trade::with(&title).filter(|_| on(host, "trade_value")).map(str::to_owned);
    let Some(menu) = host.screen_menu() else { return };
    if let Some(name) = title.trim().strip_suffix("Stakes").and_then(|t| t.split_whitespace().next()) {
        for stack in (0..54).map_while(|n| menu.slot(host, n)).flatten() {
            let lines: Vec<_> = Game(host).lines(&stack).iter().map(|l| data::plain(l)).collect();
            if let (Some(stake), Some(goal)) = (lines.first().and_then(|l| l.trim().strip_suffix(" Experiment")), experiment::goal(&lines)) {
                ui.goals.insert(format!("{name} ({stake})"), goal);
            }
        }
    }
    let Some(game) = game else {
        GUARDED.store(0, Relaxed);
        if ui.table.log.len() > 1 {
            // The last games only, for when something went wrong.
            let old = Game(host).load(experiment::LOG).unwrap_or_default();
            let mut all: Vec<_> = old.lines().map(str::to_owned).collect();
            all.push(format!("== {}", hud::unix()));
            all.append(&mut ui.table.log);
            Game(host).keep(experiment::LOG, &all[all.len().saturating_sub(3000)..].join("\n"));
        }
        ui.table.leave();
        ui.uncovered.clear();
        ui.values.clear();
        return;
    };
    if ui.table.game != Some(game) {
        ui.uncovered.clear();
        ui.values.clear();
    }
    let cells = cells(host, menu);
    ui.table.round = menu.slot(host, experiment::ROUND).flatten().map_or(0, |stack| stack.count() as usize);
    ui.table.now = host.millis();
    ui.table.goal = ui.goals.get(title.trim()).copied().unwrap_or(0);
    ui.table.look(game, &cells);
    let strict = game != experiment::Game::Superpairs && on(host, "exp_guard");
    GUARDED.store(if strict { host.millis() } else { 0 }, Relaxed);
    if ui.table.news() && on(host, "exp_prize") {
        ui.prize = host.millis() + experiment::TELLS;
        let _ = host.play_local_sound(&SoundPlay::ui("minecraft:entity.player.levelup"), 0);
    }
    if game == experiment::Game::Superpairs {
        for (n, _) in cells.iter().enumerate().filter(|(n, c)| c.as_ref().is_some_and(|c| experiment::uncovered(*n, c))) {
            if let Some(stack) = menu.slot(host, n).flatten() {
                if ui.prices.known() && !ui.values.contains_key(&n) {
                    let lines = Game(host).lines(&stack);
                    let each = ui.prices.each(&DATA, stack::tag(&stack), &lines, DATA.shown(&lines));
                    ui.values.insert(n, each * f64::from(stack.count()));
                }
                if !ui.uncovered.contains_key(&n) {
                    feasts::uncovers(host, &Game(host).lines(&stack));
                }
                ui.uncovered.insert(n, stack);
            }
        }
    }
}
/// Reads the open menu if it is an essence shop, or one of the attribute shards'.
fn follow_markets(host: &dyn ClientHost, ui: &mut Ui, screen: &ScreenView<'_>) {
    let title = screen.title.map(|t| data::plain(&t.plain())).filter(|_| skyblock(host)).unwrap_or_default();
    let now = host.millis();
    let items = || {
        let all: Vec<_> = host.screen_menu().into_iter().flat_map(|menu| (0..).map_while(move |n| menu.slot(host, n))).collect();
        all.iter().take(all.len().saturating_sub(36)).flatten().map(|s| Game(host).lines(s)).collect::<Vec<_>>()
    };
    searches().sees(&title, now);
    let rift = Game(host).area() == places::RIFT;
    let key = |p: &missing::Place| if *p == missing::Place::Bag { "bag_missing" } else { "museum_missing" };
    match missing::titled(&title, rift, ui.places.mine).filter(|p| on(host, key(p))) {
        Some(place) => ui.missing.enter(&title, place),
        None => ui.missing.open = None,
    }
    let which = essence::titled(&title).filter(|_| on(host, "essence_shop"));
    ui.shop_shows = match (which, &mut ui.shop) {
        (Some(which), shop) => {
            let old = shop.as_ref().filter(|s| s.which == which);
            if old.is_none_or(|s| now.saturating_sub(s.looked) >= essence::LOOK)
                && let Some(mut new) = essence::Shop::read(which, &items(), now)
            {
                new.away = old.is_some_and(|s| s.away);
                if new.owned > 0.0 {
                    board::holds(new.essence(), new.owned as u32);
                }
                *shop = Some(new);
            }
            let same = shop.as_mut().filter(|s| s.which == which);
            same.map(|s| s.seen = now).is_some()
        }
        (None, Some(shop)) if shop.follows(&title, now) => {
            shop.seen = now;
            true
        }
        _ => false,
    };
    let Some(found) = shards::titled(&title).filter(|_| on(host, "shard_prices")) else {
        ui.shards.open = None;
        return;
    };
    ui.storage.load(&Game(host));
    let file = ui.storage.file("shards");
    ui.shards.at(&Game(host), file);
    if ui.shards.looks(now) {
        let items = items();
        if !items.is_empty() {
            ui.shards.learn(found, &items);
        }
    }
}
/// Marks the slots of the experimentation table, and tells what a trade is worth.
fn draw_helpers(host: &dyn ClientHost, ui: &Ui, draw: &mut dyn DrawContext, rect: [f32; 4]) {
    let Some(menu) = host.screen_menu() else { return };
    if ui.table.game.is_some() && on(host, "exp_help") {
        for (n, mark) in ui.table.marks(&cells(host, menu)) {
            if let Some([x, y]) = host.screen_slot(n) {
                experiment::draw(draw, mark, n, [rect[0] + x, rect[1] + y], &ui.uncovered);
            }
        }
    }
    if ui.table.game == Some(experiment::Game::Superpairs) && on(host, "item_prices") {
        for (&n, &value) in ui.values.iter().filter(|v| *v.1 > 0.0) {
            if let Some([x, y]) = host.screen_slot(n) {
                experiment::label(draw, value, [rect[0] + x, rect[1] + y]);
            }
        }
    }
    if ui.table.game.is_some() && host.millis() < ui.prize {
        let mut p = paint::Painter { draw: &mut *draw, mouse: [-1.0; 2], zones: &mut Vec::<([f32; 4], ())>::new(), plain: false };
        experiment::tell(&mut p, rect, &Game(host).say("hql.exp.prize"), &Game(host).say("hql.exp.enough"));
    }
    if let Some(partner) = &ui.partner {
        let mut values = [0.0; 2];
        for (n, stack) in (0..36).map_while(|n| Some((n, menu.slot(host, n)?))) {
            let (Some(side), Some(stack)) = (trade::side(n), stack) else { continue };
            let lines = Game(host).lines(&stack);
            let coins = lines.first().and_then(|name| trade::coins(&data::plain(name)));
            values[side] += coins.unwrap_or_else(|| {
                f64::from(stack.count()) * ui.prices.each(&DATA, stack::tag(&stack), &lines, stack::identify(host, &DATA, &stack))
            });
        }
        let mut p = paint::Painter { draw, mouse: [-1.0; 2], zones: &mut Vec::<([f32; 4], ())>::new(), plain: false };
        trade::draw(&mut p, rect, [&Game(host).say("hql.trade.you"), partner], values);
    }
}
/// The open menu's slots that show, on a screen whose panel is at `rect`.
fn theme_slots(host: &dyn ClientHost, [x, y, ..]: [f32; 4]) -> Vec<theme::Slot> {
    let Some(menu) = host.screen_menu() else { return Vec::new() };
    (0..)
        .map_while(|n| Some((n, menu.slot(host, n)?)))
        .filter_map(|(n, stack)| {
            let [left, top] = host.screen_slot(n)?;
            let filler = stack.is_some_and(|s| {
                let id = s.item().id(host).to_string();
                id.ends_with("glass_pane") && theme::filler(&id, s.display_name_plain(host).as_deref())
            });
            Some(theme::Slot { at: [x + left, y + top], filler })
        })
        .collect()
}

/// The storage menu whose slots are moved: which, where the game had them, and whether they were
/// moved for this very frame, which still draws them where they were.
struct Moved {
    menu: MenuRef,
    home: Vec<Option<[f32; 2]>>,
    away: bool,
    fresh: bool,
}
static MOVED: Mutex<Option<Moved>> = Mutex::new(None);
fn moved() -> MutexGuard<'static, Option<Moved>> {
    MOVED.lock().unwrap_or_else(PoisonError::into_inner)
}
/// Puts the open menu's slots where the storage has them, or back; from the next frame on.
fn place_slots(host: &dyn ClientHost, ui: &Ui, panel: [f32; 4]) {
    let mut moved = moved();
    let Some(moved) = moved.as_mut() else { return };
    if ui.storage.on() {
        for (n, at) in ui.storage.slots().into_iter().enumerate() {
            // Refused only once the menu is gone.
            let _ = host.set_screen_slot(n, at.map(|[x, y]| [x - panel[0], y - panel[1]]));
        }
        moved.fresh = !std::mem::replace(&mut moved.away, true);
    } else if std::mem::take(&mut moved.away) {
        for (n, at) in moved.home.iter().enumerate() {
            let _ = host.set_screen_slot(n, *at);
        }
    }
}
/// After the storage scrolled: its slots go along at once, not a frame late.
fn follow(host: &dyn ClientHost, ui: &mut Ui, panel: [f32; 4]) {
    if ui.storage.on() {
        place_slots(host, ui, panel);
    }
}
/// Reads the open menu if it is one of the storage's, and finds everything its place.
fn follow_storage(host: &dyn ClientHost, ui: &mut Ui, screen: &ScreenView<'_>, size: [f32; 2]) {
    let open = screen.title.and_then(|title| storage::shown(&data::plain(&title.plain())));
    let found = open.filter(|_| on(host, "storage") && skyblock(host)).and_then(|open| {
        let menu = host.screen_menu()?;
        let slots = (0..).map_while(|n| menu.slot(host, n)).count();
        (slots > 45 && slots <= 90).then_some((open, menu, slots - 36))
    });
    let Some((open, menu, count)) = found else {
        ui.storage.leave();
        *moved() = None;
        return;
    };
    if moved().as_ref().is_none_or(|m| m.menu != menu) {
        let home = (0..count + 36).map(|n| host.screen_slot(n)).collect();
        *moved() = Some(Moved { menu, home, away: false, fresh: false });
        arrived();
    }
    let world = Game(host);
    ui.storage.enter_menu(&world, open, count);
    if ui.storage.looks(host.millis()) {
        let mut stacks: Vec<Option<ItemStack>> = (0..count).map(|n| menu.slot(host, n).flatten()).collect();
        match open {
            storage::Shown::Overview => {
                let ids: Vec<_> = stacks.iter().map(|s| s.as_ref().map(|s| s.item().id(host).to_string())).collect();
                ui.storage.learn_pages(&world, &ids);
            }
            // The first row is the way to the other pages: empty, nothing has come yet.
            storage::Shown::Page(_) if stacks[..9].iter().any(Option::is_some) => {
                ui.storage.learn(&world, stacks.split_off(9));
            }
            storage::Shown::Page(_) => {}
        }
    }
    ui.arrange(&world, size, screen.rect);
    place_slots(host, ui, screen.rect);
}

/// The sacks of the profile being played.
fn open_sacks(host: &dyn ClientHost, ui: &mut Ui) {
    ui.storage.load(&Game(host));
    let file = ui.storage.file("sacks");
    ui.sacks.at(&Game(host), file);
}
/// Where everything is kept, of the profile being played.
fn open_places(host: &dyn ClientHost, ui: &mut Ui) {
    open_sacks(host, ui);
    let folder = ui.storage.file("");
    ui.places.at(&Game(host), folder.trim_end_matches(".json").to_owned());
}
/// Remembers what the player carries. The menu of SkyBlock is no item of theirs.
fn keep_inventory(host: &dyn ClientHost, ui: &mut Ui, rift: bool) {
    let Some(stacks) = host.local_inventory() else { return };
    let own = |s: &ItemStack| stack::tag(s).and_then(|t| stack::text(t, "id")).is_some_and(|id| id != "SKYBLOCK_MENU");
    let stacks = stacks.into_iter().map(|s| s.filter(own)).collect();
    ui.places.learn(&Game(host), if rift { "rift_inventory" } else { "inventory" }, stacks);
}
/// The chest the player looks at.
fn chest_ahead(host: &dyn ClientHost) -> Option<Chest> {
    let Some(CrosshairTarget::Block { pos, state, .. }) = host.crosshair_target() else { return None };
    places::chest(&host.block_state_string(state)?, [pos.x, pos.y, pos.z])
}
/// Opens the search of all the player has.
fn find(host: &dyn ClientHost, ui: &mut Ui, query: String) {
    open_places(host, ui);
    let area = Game(host).area();
    if skyblock(host) && !area.is_empty() {
        keep_inventory(host, ui, area == places::RIFT);
    }
    if area == places::ISLAND && let Some(level) = host.client_session().client_level() {
        ui.places.prune(&Game(host), |pos| {
            let state = host.block_state_string(level.block_state(host, pos)?)?;
            Some(places::chest(&state, pos).is_some())
        });
    }
    ui.find(&Game(host), data::plain(&query).trim().to_owned());
}
/// Reads what the open menu is worth, if it is a chest, the vault, or a page of the storage as the
/// server made it. Only a chest tells each item.
fn follow_chest(host: &dyn ClientHost, ui: &mut Ui, screen: &ScreenView<'_>) {
    let title = screen.title.map(|t| data::plain(&t.plain())).unwrap_or_default();
    let is_chest = OPENED.lock().unwrap_or_else(PoisonError::into_inner).is_some();
    let page = matches!(storage::shown(&title), Some(storage::Shown::Page(_)));
    let tells = is_chest || page || places::titled(&title, false).as_deref() == Some("vault");
    let Some(menu) = host.screen_menu().filter(|_| tells && !ui.storage.on() && ui.prices.known() && on(host, "chest_value") && skyblock(host)) else {
        ui.chest.leave();
        return;
    };
    if !ui.chest.looks(format!("{title} {menu:?}"), host.millis()) {
        return;
    }
    let mut stacks: Vec<_> = (0..).map_while(|n| menu.slot(host, n)).collect();
    stacks.truncate(stacks.len().saturating_sub(36));
    // Over a page are the buttons to the others.
    let things = stacks.into_iter().skip(if page { 9 } else { 0 }).flatten().filter_map(|stack| {
        stack::tag(&stack).and_then(|t| stack::text(t, "id"))?;
        let (lines, item) = (Game(host).lines(&stack), stack::identify(host, &DATA, &stack));
        let (each, count) = (ui.prices.each(&DATA, stack::tag(&stack), &lines, item), f64::from(stack.count()));
        Some(finder::Thing::new(&DATA, Some(stack), item, lines, count, each))
    }).collect();
    ui.chest.learn(things, is_chest);
}
/// Reads the open menu if it is one of a place that keeps items.
fn follow_places(host: &dyn ClientHost, ui: &mut Ui, screen: &ScreenView<'_>) {
    if !skyblock(host) {
        return;
    }
    let world = Game(host);
    let title = screen.title.map(|t| data::plain(&t.plain())).unwrap_or_default();
    let menu = host.screen_menu();
    // At once, while the player still looks at it.
    let is_chest = ["Chest", "Large Chest", "container.chest", "container.chestDouble"].contains(&title.as_str())
        || (!title.is_empty() && [world.say("container.chest"), world.say("container.chestDouble")].contains(&title));
    let mut opened = OPENED.lock().unwrap_or_else(PoisonError::into_inner);
    if is_chest && let Some(menu) = menu {
        if opened.as_ref().is_none_or(|o| o.0 != menu) {
            let clicked = CLICKED.lock().unwrap_or_else(PoisonError::into_inner).take();
            let clicked = clicked.filter(|c| host.millis().saturating_sub(c.0) < CLICK).map(|c| c.1);
            *opened = Some((menu, clicked.or_else(|| chest_ahead(host))));
        }
    } else {
        *opened = None;
    }
    if !ui.places.looks(host.millis(), 250) {
        return;
    }
    let area = world.area();
    if area.is_empty() {
        return;
    }
    let rift = area == places::RIFT;
    open_places(host, ui);
    keep_inventory(host, ui, rift);
    let Some(menu) = menu else { return };
    let mut stacks: Vec<_> = (0..).map_while(|n| menu.slot(host, n)).collect();
    let known = |s: &ItemStack| stack::tag(s).is_some_and(|t| stack::text(t, "id").is_some());
    if title.is_empty() {
        // The player's own: what they wear.
        if stacks.len() == 46 {
            let worn = stacks[5..9].iter().chain(&stacks[45..]).cloned().map(|s| s.filter(known)).collect();
            ui.places.learn(&world, if rift { "rift_armor" } else { "armor" }, worn);
        }
        return;
    }
    stacks.truncate(stacks.len().saturating_sub(36));
    if let Some((_, Some((place, other)))) = &*opened {
        if area.starts_with(places::ISLAND) {
            if let Some(other) = other {
                ui.places.forget(&world, other);
            }
            if let Some(target) = ui.target.as_mut().filter(|t| t.place == *place) {
                target.place = "chest".into();
            }
            ui.places.learn(&world, place, stacks);
        }
        return;
    }
    if title.ends_with(" Museum") {
        ui.places.mine = title == "Your Museum";
    }
    let place = places::titled(&title, rift).filter(|p| !p.contains("museum_") || ui.places.mine);
    // The equipment worn is one of the sets.
    if place.as_ref().is_some_and(|p| p.trim_start_matches("rift_").starts_with("sets_")) {
        let described = |s: &Option<ItemStack>| {
            s.as_ref().map(|s| [world.lines(s), vec![s.item().id(host).to_string()]].concat()).unwrap_or_default()
        };
        let buttons: Vec<_> = stacks.iter().enumerate().map(|(n, s)| if n < 36 { Vec::new() } else { described(s) }).collect();
        if let Some(column) = places::worn_set(&buttons) {
            let worn = (0..4).map(|row| stacks[row * 9 + column].clone().filter(known)).collect();
            ui.places.learn(&world, if rift { "rift_equipment" } else { "equipment" }, worn);
        }
    }
    // So is the one of the loadout worn.
    if let Some(page) = places::loadouts(&title) {
        let described: Vec<_> = stacks.iter().map(|s| s.as_ref().map(|s| [world.lines(s), vec![s.item().id(host).to_string()]].concat()).unwrap_or_default()).collect();
        if let Some(n) = places::worn_loadout(&described, page) {
            let worn = places::PIECES.iter().map(|n| stacks.get(*n).cloned().flatten().filter(known)).collect();
            ui.places.learn_loadout(&world, n, worn, rift);
        }
    }
    // Nothing has come yet when all is empty.
    if let Some(place) = place && stacks.iter().any(Option::is_some) {
        ui.places.learn(&world, &place, stacks.into_iter().map(|s| s.filter(known)).collect());
    }
}
/// Marks what the player went to look for in the open menu, whose panel is at `x`, `y`.
fn mark_target(host: &dyn ClientHost, ui: &mut Ui, draw: &mut dyn DrawContext, [x, y, ..]: [f32; 4]) {
    if ui.target.as_ref().is_some_and(|t| host.millis() > t.until) {
        ui.target = None;
    }
    let slots = ui.storage.on().then(|| ui.storage.slots());
    let (Some(target), Some(menu)) = (ui.target.as_mut(), host.screen_menu()) else { return };
    for (n, stack) in (0..).map_while(|n| Some((n, menu.slot(host, n)?))) {
        let at = match &slots {
            Some(slots) => slots.get(n).copied().flatten(),
            None => host.screen_slot(n).map(|[left, top]| [x + left, y + top]),
        };
        let name = stack.and_then(|s| s.display_name_plain(host));
        if let (Some(name), Some(at)) = (name, at) && target.is(&name) {
            finder::mark(draw, at);
            target.seen = true;
        }
    }
}
/// Shows the way to the chest looked for, over the world.
fn point_target(host: &dyn ClientHost, draw: &mut dyn DrawContext) {
    let Ok(ui) = UI.try_lock() else { return };
    let Some(target) = ui.target.as_ref().filter(|t| host.millis() <= t.until) else { return };
    let (Some(pos), Some(camera)) = (places::position(&target.place), host.camera()) else { return };
    if !Game(host).area().starts_with(places::ISLAND) {
        return;
    }
    let at = pos.map(|n| f64::from(n) + 0.5);
    let [dx, dy, dz] = std::array::from_fn(|n| at[n] - camera.position[n]);
    let turn = (-dx).atan2(dz).to_degrees() as f32 - camera.yaw;
    let ([x, y], arrow) = finder::sign(host.project(at), turn, draw.size());
    let away = (dx * dx + dy * dy + dz * dz).sqrt();
    let label = format!("{arrow} {} {away:.0}m {arrow}", target.name);
    let label = label.trim();
    if arrow.is_empty() {
        draw.fill([x - 4.0, y - 4.0, 8.0, 8.0], paint::GOLD);
        draw.fill([x - 2.0, y - 2.0, 4.0, 4.0], paint::ink(paint::LIT));
    }
    let left = (x - draw.text_width(label) / 2.0).floor();
    draw.text(label, [left, y - 15.0], paint::GOLD, true);
}

/// Reads the open menu if it is a sack's.
fn follow_sacks(host: &dyn ClientHost, ui: &mut Ui, screen: &ScreenView<'_>) {
    let open = screen.title.and_then(|title| sacks::shown(&title.plain()));
    ui.sacks.open = open.filter(|_| skyblock(host));
    if ui.sacks.open.is_none() {
        return;
    }
    open_sacks(host, ui);
    if ui.sacks.looks(host.millis()) && let Some(menu) = host.screen_menu() {
        let stacks: Vec<_> = (0..).map_while(|n| menu.slot(host, n)).collect();
        let shown = stacks.iter().take(stacks.len().saturating_sub(36)).flatten();
        let found: Vec<_> = shown.flat_map(|s| sacks::stored(&DATA, stack::tag(s), &Game(host).lines(s))).collect();
        ui.sacks.learn(host.millis(), &found);
        if ui.sacks.open == Some(sacks::Open::One(bait::SACK.to_owned())) {
            let shown = stacks.iter().take(stacks.len().saturating_sub(36)).flatten();
            let baits: Vec<_> = shown.filter_map(|s| Some((stack::tag(s).and_then(|t| stack::text(t, "id"))?, Game(host).lines(s)))).filter(|b| bait::is(&DATA, &b.0)).collect();
            open_pets(host, ui);
            if let Some(id) = bait::favoured(&baits) {
                ui.bait.favours(&Game(host), id);
            }
        }
    }
}

/// When the slower of what the HUD shows was last read.
static READ: AtomicU64 = AtomicU64::new(0);
/// When the ping under way was sent, 0 for none; how long the last one took and one more, 0 once
/// read; and when to send the next.
static SENT: AtomicU64 = AtomicU64::new(0);
static TRIP: AtomicU64 = AtomicU64::new(0);
static NEXT: AtomicU64 = AtomicU64::new(0);
/// How often the server is asked, and how long it may take, in milliseconds.
const PING: u64 = 2000;
const LOST: u64 = 6000;
/// Times the server's answer to a ping, the packet the game's own network chart sends: Hypixel
/// says 1 for everyone in the player list.
fn follow_ping(host: &mut dyn ClientHost) {
    if !on(host, "enabled") || !ui().hud.replaces(hud::Kind::Ping) {
        return;
    }
    let (now, trip, sent) = (host.millis(), TRIP.swap(0, Relaxed), SENT.load(Relaxed));
    if trip > 0 {
        ui().hud.answered((trip - 1) as u32);
    }
    if sent > 0 && now.saturating_sub(sent) > LOST {
        SENT.store(0, Relaxed);
        ui().hud.unanswered();
    }
    if SENT.load(Relaxed) > 0 || now < NEXT.load(Relaxed) {
        return;
    }
    NEXT.store(now + PING, Relaxed);
    let Ok(id) = Identifier::parse("minecraft:ping_request") else { return };
    SENT.store(now.max(1), Relaxed);
    if host.send_packet(ServerboundPlayPacket::new(id, (now as i64).to_be_bytes().to_vec())).is_err() {
        SENT.store(0, Relaxed);
        ui().hud.unanswered();
    }
}
/// Until when the splash of the player's bobber counts as a bite, in the game's milliseconds.
static SPLASHED: AtomicU64 = AtomicU64::new(0);
/// Whether a fish bites: the game says it, or the mark Hypixel puts beside the bobber, or its splash.
fn follow_fishing(host: &dyn ClientHost) {
    let session = host.client_session();
    let hook = session.client_fishing_hook().filter(|_| on(host, "fishing") && lockable(host));
    if hook.is_none() {
        SPLASHED.store(0, Relaxed);
    }
    let bites = hook.as_ref().is_some_and(|hook| {
        let at = [hook.position.x, hook.position.y, hook.position.z];
        // What a stand says is over its head: its feet may be far under the bobber.
        let (low, high) = ([at[0] - 3.0, at[1] - 5.0, at[2] - 3.0], [at[0] + 3.0, at[1] + 5.0, at[2] + 3.0]);
        hook.biting || host.millis() < SPLASHED.load(Relaxed) || {
            let near = session.client_level().and_then(|level| level.entities_in(host, low, high));
            let mut names = near.unwrap_or_default().into_iter().filter_map(|e| e.custom_name(host).ok().flatten());
            names.any(|name| fishing::bites(&data::plain(&name.plain())))
        }
    });
    let at = hook.filter(|_| bites).map(|hook| [hook.position.x, hook.position.y, hook.position.z]);
    let before = std::mem::replace(&mut ui().bite, at).is_some();
    if bites && !before && on(host, "fishing_sound") {
        let _ = host.play_local_sound(&SoundPlay::ui("minecraft:block.note_block.pling"), 0);
    }
}
/// How many of each item the player has, what the pointer holds included.
fn carried(host: &dyn ClientHost) -> std::collections::BTreeMap<String, i64> {
    let held = host.screen_menu().and_then(|menu| menu.carried(host)).flatten();
    let mut all = std::collections::BTreeMap::new();
    for stack in host.local_inventory().unwrap_or_default().into_iter().flatten().chain(held) {
        if stack::tag(&stack).and_then(|t| stack::text(t, "id")).is_none_or(|id| id == "SKYBLOCK_MENU") {
            continue;
        }
        if let Some(name) = Game(host).lines(&stack).into_iter().next() {
            *all.entry(name).or_default() += i64::from(stack.count());
        }
    }
    all
}
/// Where the theme is written for Mod Menu, which wears it too, and what was last written there.
const THEME: &str = "theme";
static TOLD: Mutex<String> = Mutex::new(String::new());
fn tell_theme(host: &dyn ClientHost) {
    let (n, accent) = theme_of(host);
    let theme = paint::told(n, accent);
    let mut told = TOLD.lock().unwrap_or_else(PoisonError::into_inner);
    if *told != theme {
        Game(host).keep(THEME, &theme);
        *told = theme;
    }
}
/// Opens the settings when a list of mods asks for them.
fn listen(host: &dyn ClientHost) {
    let now = host.millis();
    if now.saturating_sub(LISTENED.load(Relaxed)) < 200 {
        return;
    }
    LISTENED.store(now, Relaxed);
    tell_theme(host);
    let Some(at) = Game(host).load(OPEN).and_then(|text| text.trim().parse::<u64>().ok()) else { return };
    if HEARD.swap(at, Relaxed) != at && (hud::unix() * 1000).abs_diff(at) < 5000 {
        later().open = Some((Show::Settings, 2 * PATIENCE));
    }
}
/// Whether the player's own scoreboard shows in the place of Hypixel's.
fn boards(host: &dyn ClientHost, hud: &hud::Hud) -> bool {
    on(host, "enabled") && here(host) && skyblock(host) && hud.replaces(hud::Kind::Scoreboard) && !board::in_run(&Game(host).area(), &board::latest().rows)
}
/// Makes the player's own scoreboard anew.
fn follow_board(host: &dyn ClientHost, ui: &mut Ui, tab: &[String], foot: &str) {
    let (raw, area, game) = (board::latest(), Game(host).area(), Game(host));
    let hud = &mut ui.hud.board;
    hud.back = on(host, "board_back");
    let mayor = hud.mayor.clone();
    let facts = board::Facts {
        raw: &raw, tab, foot, area: &area, mayor: mayor.as_ref(), unix: hud::unix(),
        day24: host.setting_bool("board_24h").unwrap_or(false), small: host.setting_bool("board_short").unwrap_or(false), perks: on(host, "board_perks"),
    };
    hud.compose(&game, &facts);
}
/// The block the player would etherwarp onto, and whether they would.
fn etherwarp(host: &dyn ClientHost, camera: [f64; 3]) -> Option<([i32; 3], bool)> {
    let player = host.local_player()?.entity();
    if !player.is_shift_key_down(host)? {
        return None;
    }
    let far = etherwarp::reach(stack::tag(&host.local_held_stack(Hand::Main)?)?)?;
    let own = player.eye_position(host)?;
    let eyes = etherwarp::eyes(camera, own);
    // Seen from the player, the camera turns at once; the player does at the next tick.
    let turned = host.camera().filter(|_| eyes == camera).map(|c| [c.yaw, c.pitch]);
    let look = etherwarp::look(turned.or_else(|| player.rotation(host))?);
    let to = std::array::from_fn(|n| eyes[n] + look[n] * far);
    let hit = host.client_session().client_level()?.clip(host, eyes, to, ClipBlock::Collider, ClipFluid::None)?;
    if hit.miss || hit.world_border {
        return None;
    }
    let [x, y, z] = hit.block;
    let free = |up: i32| host.block_collision([x, y + up, z]).is_empty();
    Some((hit.block, !free(0) && free(1) && free(2)))
}
/// Reads what the HUD shows of the player and the server.
fn follow_hud(host: &dyn ClientHost) {
    chat::turn(on(host, "enabled") && here(host) && on(host, "chat_tabs"));
    chat::stack(on(host, "enabled") && here(host) && on(host, "chat_stack"));
    if !on(host, "enabled") {
        board::replace(false);
        return;
    }
    let (now, game, mut ui) = (host.millis(), Game(host), ui());
    let ui = &mut *ui;
    ui.hud.load(&game);
    board::replace(boards(host, &ui.hud));
    let hud = &mut ui.hud;
    hud.load(&game);
    hud.clear = host.setting_choice("notif_style") == Some(1);
    hud.quiet = ["hql.notif.events", "hql.notif.mining", "hql.notif.foraging", "hql.notif.hunt", "hql.notif.slayer", "hql.notif.farming", "hql.notif.fishing", "hql.notif.rift", "hql.notif.combat", "hql.notif.factory", "hql.notif.market"].into_iter().filter(|name| !on(host, settings::group(name))).collect();
    hud.age(now, host.clock().map(|c| c.game_time));
    if hud.has(hud::INVENTORY) && here(host) && skyblock(host) {
        hud.rows = host.local_inventory().unwrap_or_default().into_iter().skip(9).take(27).collect();
    }
    if now.saturating_sub(READ.load(Relaxed)) < 250 {
        return;
    }
    READ.store(now, Relaxed);
    hud.time = hud::local_time();
    for due in ui.reminders.due(&game, hud::unix()) {
        hud.remind(due.title, due.line, now);
        hud.picture(&game);
        if std::mem::take(&mut hud.rings) {
            let _ = host.play_local_sound(&SoundPlay::ui("minecraft:block.note_block.pling"), 0);
        }
    }
    if !here(host) || !skyblock(host) {
        return hud.forget();
    }
    hud.carry(carried(host), now);
    let tab = host.client_session().client_tab_list();
    let lines: Vec<_> = tab.iter().flat_map(|t| &t.entries).map(|e| board::flat(&e.display)).collect();
    let foot = tab.and_then(|t| t.footer).map(|f| f.plain()).unwrap_or_default();
    ui.cookieless = !essence::cookie(&foot);
    hud.soulflow = lines.iter().find_map(|line| data::plain(line).trim().strip_prefix("Soulflow:").map(|n| n.trim().to_owned()));
    let player = host.local_player();
    hud.xp = player.and_then(|p| p.experience(host)).map(|xp| (xp.level, xp.progress));
    let running = player.and_then(|p| p.entity().is_sprinting(host)).unwrap_or(false);
    let speed = player.and_then(|p| mod_api::LivingRef::new(p.entity()).attribute_value(host, "minecraft:movement_speed"));
    // The game adds three tenths to who runs; 0.1 is SkyBlock's 100.
    hud.speed = speed.map(|s| (s * 1000.0 / if running { 1.3 } else { 1.0 }).round() as f32);
    hud.watch(hud::unix(), now, &|key| game.is(key), &|key| game.say(key));
    hud.picture(&game);
    if std::mem::take(&mut hud.rings) {
        let _ = host.play_local_sound(&SoundPlay::ui("minecraft:block.note_block.pling"), 0);
    }
    if board::replaces() {
        follow_board(host, ui, &lines, &foot);
    }
    follow_pet(host, ui, &lines);
    follow_bait(host, ui);
}
/// The item written `snbt`, made once.
fn look(host: &dyn ClientHost, looks: &mut std::collections::HashMap<String, Option<ItemStack>>, snbt: String) -> Option<ItemStack> {
    if looks.len() > 64 {
        looks.clear();
    }
    let make = |snbt: &String| Game(host).stack(&ui::drawable(snbt, |model| Game(host).has_model(model)));
    looks.entry(snbt).or_insert_with_key(make).clone()
}
/// Which pet is out, for its block.
fn follow_pet(host: &dyn ClientHost, ui: &mut Ui, tab: &[String]) {
    open_pets(host, ui);
    ui.pets.list(host.millis(), &board::under(tab, "Pet:"));
    ui.pets.save(&Game(host));
    let wants = pet::Wants { name: on(host, "pet_name"), level: on(host, "pet_level"), xp: on(host, "pet_xp"), item: on(host, "pet_item") };
    ui.hud.pet_shows = [wants.name, wants.level, wants.xp, wants.item];
    // None goes along into the Rift.
    let card = ui.pets.card(&DATA, wants).filter(|_| ui.hud.has(hud::PET) && Game(host).area() != places::RIFT);
    ui.hud.pet = card.map(|(lines, snbt)| hud::Card { stack: look(host, &mut ui.looks, snbt), lines });
}
/// The bait in use, for its block while the player fishes.
fn follow_bait(host: &dyn ClientHost, ui: &mut Ui) {
    let (now, game) = (host.millis(), Game(host));
    let mut baits = Vec::<(String, i64)>::new();
    for stack in host.local_inventory().unwrap_or_default().iter().flatten() {
        let Some(id) = stack::tag(stack).and_then(|t| stack::text(t, "id")).filter(|id| bait::is(&DATA, id)) else { continue };
        match baits.iter_mut().find(|b| b.0 == id) {
            Some(bait) => bait.1 += i64::from(stack.count()),
            None => baits.push((id, i64::from(stack.count()))),
        }
    }
    let out = host.client_session().client_fishing_hook().is_some();
    ui.bait.carry(&game, now, out, &baits);
    if !ui.bait.fishes(now) {
        waters::uses(None);
        ui.hud.bait = None;
        return;
    }
    let sack: Vec<_> = ui.sacks.items().filter(|i| bait::is(&DATA, i.1)).map(|i| (i.1.to_owned(), i.2)).collect();
    let used = ui.bait.now(&baits, &sack);
    // None at all is only sure once the sack was seen.
    waters::uses(match &used {
        Some((id, _)) => Some(Some(DATA.find(id).map_or_else(|| id.clone(), |i| DATA.item(i).plain_name().to_owned()))),
        None => ui.sacks.knows(bait::SACK).then_some(None),
    });
    if !ui.hud.has(hud::BAIT) {
        ui.hud.bait = None;
        return;
    }
    ui.hud.bait = Some(match used {
        Some((id, left)) => {
            let item = DATA.find(&id).map(|i| DATA.item(i));
            let name = item.map_or(id, |i| i.name.to_owned());
            hud::Card { stack: item.and_then(|i| look(host, &mut ui.looks, i.snbt.to_owned())), lines: vec![name, format!("§f{}", data::long(left))] }
        }
        None => {
            let key = if ui.sacks.knows(bait::SACK) { "hql.bait.none" } else { "hql.bait.unknown" };
            hud::Card { stack: DATA.find("FISH_BAIT").and_then(|i| look(host, &mut ui.looks, DATA.item(i).snbt.to_owned())), lines: vec![game.say(key)] }
        }
    });
}
/// Reads the open menu if it is that of the pets.
fn follow_pets(host: &dyn ClientHost, ui: &mut Ui, screen: &ScreenView<'_>) {
    let title = screen.title.map(|t| places::paged(&data::plain(&t.plain())).0).unwrap_or_default();
    if !(title == "Pets" || title.starts_with("Pets:")) || !skyblock(host) || !ui.pets.looks(host.millis()) {
        return;
    }
    open_pets(host, ui);
    let Some(menu) = host.screen_menu() else { return };
    let stacks: Vec<_> = (0..).map_while(|n| menu.slot(host, n)).collect();
    let stacks = &stacks[..stacks.len().saturating_sub(36)];
    let items = stacks.iter().map(|s| s.as_ref().map(|s| Game(host).lines(s)).unwrap_or_default()).collect();
    ui.pets.learn(host.millis(), items, &|n| {
        let Some(stack) = &stacks[n] else { return (None, String::new()) };
        let own = stack::tag(stack).and_then(|t| {
            let info = stack::text(t, "petInfo")?;
            ["uniqueId", "uuid"].iter().find_map(|key| stack::field(&info, key)).map(str::to_owned)
        });
        (own, Game(host).snbt(stack).unwrap_or_default())
    });
}
fn open_pets(host: &dyn ClientHost, ui: &mut Ui) {
    open_sacks(host, ui);
    let files = ["pets", "bait"].map(|name| ui.storage.file(name));
    let [pets, bait] = files;
    ui.pets.at(&Game(host), pets);
    ui.bait.at(&Game(host), bait);
}

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn register(&self, registrar: &mut dyn Registrar, _: &RegistrationContext) {
        let events = calendar::EVENTS.iter().map(|e| (e.key, true));
        for (key, starts) in settings::SWITCHES.into_iter().chain(sounds::SOUNDS.map(|s| (s.0, true))).chain(events) {
            let spec = SettingSpec::toggle(key, format!("option.hql.{key}"), starts);
            registrar.register_setting(spec).expect("option keys are valid and unique");
        }
        let themes = paint::PRESETS.iter().map(|p| p.0).chain(["own"]).map(|name| format!("hql.theme.{name}"));
        for spec in [
            SettingSpec::choice("theme", "hql.set.theme", themes, paint::VANILLA),
            SettingSpec::color("theme_color", "hql.set.own", paint::UNMIXED & 0xFF_FFFF),
        ] {
            registrar.register_setting(spec).expect("option keys are valid and unique");
        }
        registrar
            .register_setting(SettingSpec::choice("diana_span", "hql.diana.span", mytho::Span::KEYS, 1))
            .expect("option keys are valid and unique");
        registrar
            .register_setting(SettingSpec::choice("waypoint_time", "hql.coords.time", coords::STAYS.map(|s| s.0), coords::USUAL as _))
            .expect("option keys are valid and unique");
        registrar
            .register_setting(SettingSpec::choice("notif_style", "hql.notif.style", settings::STYLES, 0))
            .expect("option keys are valid and unique");
        registrar.register_setting(SettingSpec::choice(blasts::KEY, blasts::NAME, blasts::MODES, 0)).expect("option keys are valid and unique");
        let _ = blasts::KINDS.set(["minecraft:explosion", "minecraft:explosion_emitter"].map(|id| registrar.particle_key(id)));
        let mut families = Vec::new();
        for (n, (_, kinds)) in effects::FAMILIES.iter().enumerate() {
            families.extend(kinds.iter().map(|id| (registrar.particle_key(&format!("minecraft:{id}")), n as u32)));
        }
        let _ = effects::KINDS.set(families);
        for (key, name, _, names, starts) in settings::PICKS {
            registrar.register_setting(SettingSpec::choice(key, name, names, starts as _)).expect("option keys are valid and unique");
        }
        let places = ["mid", "left", "right"].map(|place| format!("option.hql.search_position.{place}"));
        registrar
            .register_setting(SettingSpec::choice("search_position", "option.hql.search_position", places, 0))
            .expect("option keys are valid and unique");
        for (id, key) in KEYS {
            let mapping = KeyRegistration::new(id, key).label(&format!("key.hql.{id}"));
            // The first two only over an inventory: free for anything else in the world.
            let place = match id {
                "lock" => KeyConflictContext::Universal,
                "warp" | "shaft" | "zoom" | "maddox" | "farmlock" | "pest" => KeyConflictContext::InGame,
                _ => KeyConflictContext::Gui,
            };
            registrar.register_key_mapping(mapping.context(place));
        }
        // Read ahead, so the first inventory opens without a hitch.
        #[cfg(not(target_arch = "wasm32"))]
        std::thread::spawn(|| LazyLock::force(&DATA));
        #[cfg(target_arch = "wasm32")]
        LazyLock::force(&DATA);
    }

    fn register_client_commands(&self, _: &mut dyn ClientHost, event: &mut RegisterClientCommandsEvent<'_>) {
        event.commands.extend(["hql", "hql <search:text>", "hql button", "hql search", "hql shortcut", "hql souls reset", "hql souls all", "hql cats reset", "hql cats all", "hql notif", "hql notif <text:text>", "hql greenhouse", "hql greenhouse <plan:text>", "hql speed <speed:word>", "hql farm start", "pv", "pv <player:word>", "hud", "tps", "sendcoord", "sendcoord <title:text>", "hql route", "hql route <what:text>", "hql way", "hql way <place:text>", "hql mining reset", "hql shard", "hql shard <what:text>", "chat clear"].into_iter().chain(SHORT.map(|s| s.0)).chain(WARPS.iter().copied()).map(Command::new));
    }
    // The chat stays, whatever changes; `/chat clear` is what empties it.
    #[cfg(any())]
    fn client_chat_clear(&self, host: &mut dyn ClientHost, _: &mut ClientChatClearEvent) -> Flow {
        if keeps_chat(host) { Flow::Cancel } else { Flow::Continue }
    }
    fn chat_history_capacity(&self, host: &dyn ClientHost, _: &mut ChatHistoryCapacityEvent) -> Option<u32> {
        // Asked once, as the game starts: the most the game takes, so that old lines stay too.
        keeps_chat(host).then_some(16_384)
    }

    fn command(&self, host: &mut dyn ClientHost, event: &mut CommandEvent<'_>) -> Flow {
        if on(host, "enabled") && here(host) && let Some(command) = shortcuts::stands(event.command) {
            later().run.push(command);
            return Flow::Cancel;
        }
        if obey(host, event.command) { Flow::Cancel } else { Flow::Continue }
    }

    fn client_chat_received(&self, host: &mut dyn ClientHost, event: &mut ClientChatReceivedEvent<'_>) -> Flow {
        clock::sync(host);
        if event.system && event.overlay && on(host, "enabled") && here(host) && skyblock(host) {
            digs::hear_bar(host, &event.message.plain());
            garden::hear_bar(host, &event.message.plain());
            zones::hear_bar(host, &event.message.plain());
            let (line, mut ui) = (event.message.plain(), ui());
            ui.hud.load(&Game(host));
            let left = ui.hud.read_bar(&line);
            // Told by the bars now. A line without any of them stays as it came.
            if left != line.split("  ").map(str::trim).filter(|p| !p.is_empty()).collect::<Vec<_>>().join("     ") {
                *event.message = paint::styled(&left);
            }
        }
        if event.system && !event.overlay && here(host) {
            if on(host, "enabled") && on(host, "pop_mines") && let Some(name) = hud::started(&data::plain(&event.message.plain())) {
                ui().hud.announce("pop_mines", name.to_owned(), Game(host).say("hql.hud.event"), host.millis());
            }
            if let Some(id) = storage::profile(&data::plain(&event.message.plain())) {
                ui().storage.enter(&Game(host), id);
            }
            if let Some(n) = places::swapped(&data::plain(&event.message.plain())) {
                let (mut ui, area) = (ui(), Game(host).area());
                open_places(host, &mut ui);
                ui.places.swap(&Game(host), n, area == places::RIFT);
            }
            let moved = sacks::moved(&DATA, &event.message);
            if !moved.is_empty() {
                let mut ui = ui();
                open_sacks(host, &mut ui);
                ui.sacks.shift(host.millis(), &moved);
                ui.bait.sacks(&Game(host), &DATA, host.millis(), &moved);
                ui.mytho.sacks(&moved, host.millis());
                drop(ui);
                zones::sacks(host, &moved);
            }
            ui().pets.hear(host.millis(), &board::flat(&event.message));
            if on(host, "enabled") {
                hear_party(host, &data::plain(&event.message.plain()));
                hear_coords(host, &data::plain(&event.message.plain()));
            }
            // Remembered whether they are shown or not.
            if on(host, "enabled") && let Some(new) = souls::said(&data::plain(&event.message.plain())) && let (Some(eye), Some(turn)) = (own_place(host), host.camera()) {
                open_souls(host).found(&Game(host), eye, etherwarp::look([turn.yaw, turn.pitch]), new);
            }
            if on(host, "enabled") {
                let flat = board::flat(&event.message);
                let fate = match digs::hear(host, &flat, &moved) {
                    hollows::Fate::Stays => woods::hear(host, &flat, &sacks::hovers(&event.message), &moved),
                    fate => fate,
                };
                let fate = match fate {
                    hollows::Fate::Stays => slayers::hear(host, &flat, &moved),
                    fate => fate,
                };
                let fate = match fate {
                    hollows::Fate::Stays => garden::hear(host, &flat),
                    fate => fate,
                };
                let fate = match fate {
                    hollows::Fate::Stays => waters::hear(host, &flat, &moved),
                    fate => fate,
                };
                let fate = match fate {
                    hollows::Fate::Stays => feasts::hear(host, &flat, &moved),
                    fate => fate,
                };
                let fate = match fate {
                    hollows::Fate::Stays => years::hear(host, &flat),
                    fate => fate,
                };
                let fate = match fate {
                    hollows::Fate::Stays => zones::hear(host, &flat),
                    fate => fate,
                };
                match fate {
                    hollows::Fate::Stays => {}
                    hollows::Fate::Goes => return Flow::Cancel,
                    hollows::Fate::Becomes(line) => *event.message = paint::styled(&line),
                }
            }
            // Last: what comes before reads the message as it was sent.
            if on(host, "enabled") {
                chat::refused(&data::plain(&event.message.plain()));
                let short = on(host, "chat_prefix");
                if short || on(host, "chat_tabs") {
                    chat::change(&mut *event.message, short);
                }
            }
        }
        Flow::Continue
    }

    fn play_sound(&self, _: &dyn LoopContext, event: &mut PlaySoundEvent<'_>) {
        let sound = event.original;
        if sound.identifier.ends_with("note_block.bass") {
            isles::note(sound.pitch);
        }
        garden::note(&sound.identifier, sound.pitch, sound.volume);
        zones::note(&sound.identifier, sound.pitch, sound.volume);
        if event.sound.is_some() && (sounds::mutes(&sound.identifier, sound.volume, sound.relative) || slayers::mutes(&sound.identifier, sound.pitch)) {
            *event.sound = None;
        }
    }
    fn render_fog(&self, _: &dyn ClientHost, event: &mut RenderFogEvent<'_>) {
        if event.fog_type == mod_api::FogType::Water && woods::clears() {
            let fog = &mut *event.fog;
            (fog.environmental_start, fog.environmental_end) = (500.0, 1000.0);
        }
    }
    #[cfg(any())]
    fn render_non_living_pre(&self, host: &dyn ClientHost, event: &mut RenderNonLivingPreEvent<'_>) -> Flow {
        if slayers::burns(event.kind) || slayers::fades(event.entity.id, event.kind) && !event.kind.ends_with("display") && !event.kind.ends_with(":item") {
            return Flow::Cancel;
        }
        if event.kind.ends_with("block_display") && woods::flies(event.entity.id) && on(host, "tree_blocks") { Flow::Cancel } else { Flow::Continue }
    }
    fn entity_outline(&self, _: &dyn ClientHost, event: &mut EntityOutlineEvent<'_>) {
        if let Some(rgb) = slayers::glows(event.entity_id) {
            *event.outline = Some(rgb);
        }
    }
    fn render_living_pre(&self, _: &dyn ClientHost, event: &mut RenderLivingPreEvent<'_>) -> Flow {
        zones::turned(event.entity.id, event.entity.kind, event.entity.body_yaw);
        if slayers::fades(event.entity.id, event.entity.kind) { Flow::Cancel } else { Flow::Continue }
    }
    fn render_player_pre(&self, _: &dyn ClientHost, event: &mut RenderPlayerPreEvent<'_>) -> Flow {
        if !event.who.local && aids::hides(event.who.name) { Flow::Cancel } else { Flow::Continue }
    }
    fn render_hand(&self, host: &dyn ClientHost, event: &mut RenderHandEvent<'_, '_>) -> Flow {
        if let Some((at, turn)) = aids::holds(host, event.render.hand, event.render.stack, event.render.equip) {
            (event.render.translation, event.render.rotation) = (at, turn);
        }
        Flow::Continue
    }
    fn render_name_tag(&self, host: &dyn ClientHost, event: &mut RenderNameTagEvent<'_>) {
        if event.visible && let Some(short) = event.text.as_deref().and_then(|t| combat::damage(&t.to_string())) && lockable(host) && on(host, "short_damage") {
            *event.text = Some(short);
        }
        if event.visible && event.text.as_deref().is_some_and(slayers::mutters) {
            event.visible = false;
        }
    }
    fn client_particle_added(&self, _: &dyn LoopContext, event: &mut ClientParticleAddedEvent<'_>) -> Flow {
        if slayers::clears(event.position) || blasts::clears(event.options.ty, event.position) || effects::clears(event.options.ty) { Flow::Cancel } else { Flow::Continue }
    }
    #[cfg(any())]
    fn camera_overlay_pre(&self, host: &dyn ClientHost, event: &mut CameraOverlayPreEvent<'_>) -> Flow {
        if event.overlay == CameraOverlay::PowderSnow && woods::wild() && on(host, "safari_cold") || effects::overlay(host, event.overlay) { Flow::Cancel } else { Flow::Continue }
    }
    fn render_weather(&self, host: &mut dyn ClientHost, _: &mut RenderWeatherEvent<'_>) -> Flow {
        if effects::weather(host) { Flow::Cancel } else { Flow::Continue }
    }
    fn extract_block_screen_effect(&self, host: &dyn ClientHost, event: &mut ExtractBlockScreenEffectEvent) -> Flow {
        if effects::block_overlay(host, event.effect) { Flow::Cancel } else { Flow::Continue }
    }
    fn interaction_key_mapping_triggered(&self, host: &mut dyn ClientHost, event: &mut InteractionKeyMappingTriggeredEvent) -> Flow {
        if event.key == InteractionKey::Attack && lockable(host) && garden::holds_back(host, event.attempt == InteractionAttempt::Press) {
            event.swing_hand = false;
            return Flow::Cancel;
        }
        // Clicked twice, the one who holds a game of the Carnival starts it.
        if event.key == InteractionKey::Use && event.hand == Hand::Main && event.attempt == InteractionAttempt::Press && lockable(host)
            && let Some(CrosshairTarget::Entity { entity, .. }) = host.crosshair_target()
            && let Some(command) = years::clicks(host, entity)
        {
            later().run.push(command);
            event.swing_hand = false;
            return Flow::Cancel;
        }
        // Someone to talk to is no open field.
        if event.key != InteractionKey::Use || !lockable(host) || matches!(host.crosshair_target(), Some(CrosshairTarget::Entity { .. })) {
            return Flow::Continue;
        }
        let held = woods::holds_back(host, event.attempt == InteractionAttempt::Press, event.hand == Hand::Main);
        if held {
            event.swing_hand = false;
        }
        if held { Flow::Cancel } else { Flow::Continue }
    }

    fn play_level_sound_at_position(&self, host: HostSide<'_>, event: &mut PlayLevelSoundAtPositionEvent) -> Flow {
        if matches!(host, HostSide::Client(_)) && digs::mutes(&event.sound.to_string(), event.original_pitch) {
            return Flow::Cancel;
        }
        if let HostSide::Client(host) = host
            && event.sound.to_string() == fishing::SPLASH
            && let Some(hook) = host.client_session().client_fishing_hook()
            && fishing::ours(event.position, [hook.position.x, hook.position.y, hook.position.z])
        {
            SPLASHED.store(host.millis() + fishing::STAYS, Relaxed);
        }
        Flow::Continue
    }
    fn client_packet_send(&self, host: &dyn ClientHost, event: &mut ClientPacketSendEvent<'_>) -> Flow {
        if HUNTS.load(Relaxed) && matches!(event.packet.id.path(), "player_action" | "use_item_on" | "use_item") {
            let now = host.millis();
            if let Some(CrosshairTarget::Block { pos, .. }) = host.crosshair_target() {
                burrows().click([pos.x, pos.y, pos.z], now);
            }
            if event.packet.id.path() == "use_item" && holds_spade(host) && on(host, "diana_guess")
                && let Some((eye, turn)) = host.local_player().and_then(|p| Some((p.entity().eye_position(host)?, p.entity().rotation(host)?)))
            {
                burrows().throws(eye, etherwarp::look(turn), now);
            }
        }
        if event.packet.id.path() == "use_item" {
            digs::uses(host);
            blasts::uses(host);
        }
        if event.packet.id.path() == "use_item_on" {
            digs::opens(host);
        }
        if matches!(event.packet.id.path(), "player_action" | "use_item_on" | "use_item" | "interact" | "attack") {
            digs::pets(host);
            zones::acts(host, event.packet.id.path());
        }
        let guarded = GUARDED.load(Relaxed);
        let stray = guarded > 0 && !SENDS.load(Relaxed) && event.packet.id.path() == "container_click" && host.millis() < guarded + 1000;
        if stray { Flow::Cancel } else { Flow::Continue }
    }

    fn client_packet(&self, host: &mut dyn ClientHost, event: &mut ClientPacketEvent<'_>) {
        if SENT.load(Relaxed) > 0 && event.packet.id.path() == "pong_response" {
            TRIP.store(host.millis().saturating_sub(SENT.swap(0, Relaxed)) + 1, Relaxed);
        }
    }

    fn client_packet_body(&self, host: &mut dyn ClientHost, event: &mut ClientPacketBodyEvent<'_>) {
        match event.packet.id.path() {
            "level_particles" => {}
            "set_entity_data" => {
                carnival::changes(event.body);
                return slayers::changes(event.body);
            }
            "set_player_team" => return years::teamed(event.body),
            "set_equipment" => {
                slayers::dresses(host, event.body);
                if let Some((id, worn)) = worn::wears(event.body) {
                    worn::seen().wear(id, worn);
                }
                return;
            }
            "add_entity" => {
                woods::comes(host, event.body);
                if let Some(at) = end_crystal(host).and_then(|kind| worn::comes(event.body, kind)) {
                    worn::seen().come(at);
                }
                return;
            }
            _ => return,
        }
        digs::puffs(host, event.body);
        garden::puffs(host, event.body);
        waters::puffs(host, event.body);
        years::puffs(host, event.body);
        zones::puffs(host, event.body);
        if (HUNTS.load(Relaxed) || woods::watches()) && let Some(puff) = numbers(host).and_then(|ids| diana::Puff::read(event.body, &ids)) {
            woods::puff(host, &puff);
            if HUNTS.load(Relaxed) {
                burrows().puff(&puff, host.millis());
            }
        }
    }
    fn client_level_unload(&self, _: &mut dyn ClientHost, _: &mut ClientLevelUnloadEvent<'_>) {
        burrows().clear();
        bosses().clear();
        digs::leave();
        woods::leave();
        slayers::leave();
        garden::leave();
        waters::leave();
        feasts::leave();
        years::leave();
        zones::leave();
        worn::seen().clear();
        *NUMBERS.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    fn client_block_changed(&self, host: &dyn ClientHost, event: &mut ClientBlockChangedEvent<'_>) {
        let at = [event.pos.x, event.pos.y, event.pos.z];
        digs::changed(host, at, event.old, event.new);
        woods::changed(host, at, event.old, event.new);
        slayers::changed(host, at, event.old, event.new);
        garden::changed(host, at, event.old, event.new);
        feasts::changed(host, at, event.old, event.new);
        carnival::changed(host, at, event.old, event.new);
        zones::changed(host, at, event.old, event.new);
    }

    fn mouse_grab_pre(&self, host: &dyn ClientHost, _: &mut MouseGrabPreEvent) -> Flow {
        let (now, until) = (host.millis(), FREE.load(Relaxed));
        if now >= until {
            return Flow::Continue;
        }
        FREE.store(until.min(now + BETWEEN), Relaxed);
        OWED.store(true, Relaxed);
        Flow::Cancel
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        clock::sync(host);
        // No menu came: the game gets the pointer after all. With a screen open it takes none.
        if OWED.load(Relaxed) && host.millis() >= FREE.load(Relaxed) {
            arrived();
            host.set_mouse_grabbed(true);
        }
        {
            let mut ui = ui();
            let closed = !ui.shown(host.millis());
            ui.storage.save(&Game(host), closed);
            ui.sacks.save(&Game(host), closed);
            ui.places.save(&Game(host), closed);
            ui.shards.save(&Game(host));
            ui.mytho.save(&Game(host), host.millis());
            let own = own_name(host);
            ui.party.follow(&own, host.millis());
            let due = ui.party.due(host.millis());
            later().send.extend(due);
        }
        follow_hud(host);
        follow_diana(host);
        follow_warp(host);
        follow_fishing(host);
        follow_souls(host);
        follow_coords(host);
        digs::follow(host);
        woods::follow(host);
        slayers::follow(host);
        blasts::follow(host);
        effects::follow(host);
        garden::follow(host);
        waters::follow(host);
        feasts::follow(host);
        years::follow(host);
        zones::follow(host);
        shortcuts::follow(&Game(host), &|key| host.key_input_glyph(key).map(|g| g.label().to_owned()));
        sounds::follow(&Game(host), lockable(host), &|key| on(host, key));
        follow_ping(host);
        listen(host);
        if (on(host, "item_prices") || on(host, "chest_value")) && here(host) && skyblock(host) {
            let now = host.millis();
            for (n, url) in price::SOURCES.into_iter().enumerate() {
                if now >= ASK[n].load(Relaxed) {
                    let next = if host.http_get(url, n as u64).is_ok() { price::FRESH } else { price::AGAIN };
                    ASK[n].store(now + next, Relaxed);
                }
            }
        }
        if (board::replaces() || on(host, "pop_ticket")) && host.millis() >= ASK[MAYOR].load(Relaxed) {
            let next = if host.http_get(board::ELECTION, MAYOR as u64).is_ok() { REIGNS } else { price::AGAIN };
            ASK[MAYOR].store(host.millis() + next, Relaxed);
        }
        let mut now = std::mem::take(&mut *later());
        for (url, number) in &now.ask {
            if host.http_get(url, *number).is_err() {
                ui().viewer.hear(*number, None);
            }
        }
        for (which, key) in &now.keys {
            host.set_keybind(ID, KEYS[*which].0, key, 0);
        }
        if !now.keys.is_empty() {
            *BOUND.lock().unwrap_or_else(PoisonError::into_inner) = None;
        }
        for command in &now.run {
            if !obey(host, command) && let Err(why) = host.send_chat(&format!("/{command}")) {
                ui().notify(why, host.millis());
            }
        }
        for command in &now.send {
            if let Some(window) = opens(command) {
                (now.open, now.who) = (Some((window, PATIENCE)), whom(command));
            } else if tps(command) {
                tell_tps(host);
            } else if let Some(title) = coords::order(command).filter(|_| skyblock(host)) {
                send_coords(host, title.as_deref());
            } else if let Err(why) = host.send_chat(&format!("/{}", long(command).map(str::to_owned).or_else(|| warp(command)).unwrap_or_else(|| command.clone()))) {
                ui().notify(why, host.millis());
            }
        }
        if now.dig {
            digs::restart();
        }
        if now.chop {
            woods::restart();
        }
        if now.slay {
            slayers::restart();
        }
        if now.farm {
            garden::restart();
        }
        if now.sea {
            waters::restart();
        }
        if now.fest {
            feasts::restart();
            years::restart();
        }
        if now.zone {
            zones::restart();
        }
        if let Some((slot, name)) = now.fuse {
            woods::click(host, slot, &name);
        }
        for line in &now.tell {
            let _ = host.chat_line(paint::styled(line));
        }
        if let Some(text) = now.sign {
            // Nothing written: the sign goes back as it was, and Hypixel to its menu.
            *SIGN.lock().unwrap_or_else(PoisonError::into_inner) = if text.is_empty() {
                Vec::new()
            } else {
                let (first, second) = search::split(&text);
                [Some(first), second].into_iter().flatten().enumerate().collect()
            };
            FREE.store(host.millis() + COMING, Relaxed);
            host.close_screen();
        }
        if !now.lines.is_empty() {
            *SIGN.lock().unwrap_or_else(PoisonError::into_inner) = now.lines;
            host.close_screen();
        }
        if now.leave {
            host.mod_screen_close(ID);
        }
        if let Some((window, tries)) = now.open {
            // Over the inventory that is open, else on a screen of its own once the chat is gone.
            let over = ui().shown(host.millis());
            if over || host.mod_screen_open(ID) {
                match window {
                    Show::Search => find(host, &mut ui(), String::new()),
                    Show::Hud => ui().show_hud(),
                    Show::Profile => {
                        let own = || host.local_player().map(|p| format!("{:032x}", p.uuid())).unwrap_or_default();
                        let who = if now.who.is_empty() { own() } else { now.who };
                        ui().show_profile(&Game(host), &who);
                    }
                    Show::Buttons => ui().show(true),
                    Show::Shortcuts => {
                        let mut ui = ui();
                        ui.show(false);
                        ui.menu.pick(settings::SHORT);
                    }
                    Show::Settings => {
                        let mut ui = ui();
                        ui.show(false);
                        ui.menu.seek(&now.who);
                    }
                }
            } else if tries > 0 {
                let mut later = later();
                (later.open, later.who) = (Some((window, tries - 1)), now.who);
            }
        }
    }

    #[cfg(any())]
    fn client_http_response(&self, host: &mut dyn ClientHost, event: &mut ClientHttpResponseEvent<'_>) {
        if event.token == online::TOKEN {
            let (status, body) = match &event.outcome {
                HttpOutcome::Response { status, body } => (*status, String::from_utf8_lossy(body).into_owned()),
                _ => (0, String::new()),
            };
            return digs::answered(status, &body, host.millis());
        }
        if garden::answered(event.token, if let HttpOutcome::Response { status: 200, body } = &event.outcome { Some(String::from_utf8_lossy(body)) } else { None }.as_deref()) {
            return;
        }
        if market::answered(event.token, if let HttpOutcome::Response { status: 200, body } = &event.outcome { Some(String::from_utf8_lossy(body)) } else { None }.as_deref()) {
            return;
        }
        let (which, soon) = (event.token as usize, host.millis() + price::AGAIN);
        let Some(ask) = ASK.get(which) else {
            // A question of the profiles, numbered by the time it was put.
            let body = if let HttpOutcome::Response { status: 200, body } = event.outcome { Some(body.clone()) } else { None };
            let number = event.token;
            #[cfg(target_arch = "wasm32")]
            ui().viewer.hear(number, body.and_then(|body| json::Json::parse(&String::from_utf8_lossy(&body))));
            #[cfg(not(target_arch = "wasm32"))]
            std::thread::spawn(move || {
                let said = body.and_then(|body| json::Json::parse(&String::from_utf8_lossy(&body)));
                ui().viewer.hear(number, said);
            });
            return;
        };
        let HttpOutcome::Response { status: 200, body } = event.outcome else {
            return ask.store(soon, Relaxed);
        };
        let body = body.clone();
        // Half a megabyte takes a moment to read: not on the game's time.
        #[cfg(target_arch = "wasm32")]
        {
            let text = String::from_utf8_lossy(&body);
            if which == MAYOR {
                if let Some(mayor) = board::mayor(&text) {
                    ui().hud.board.mayor = Some(mayor);
                } else {
                    ask.store(soon, Relaxed);
                }
            } else if let Some(news) = price::read(which, &text) {
                ui().prices.learn(news);
            } else {
                ask.store(soon, Relaxed);
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        std::thread::spawn(move || {
            let text = String::from_utf8_lossy(&body);
            if which == MAYOR {
                match board::mayor(&text) {
                    Some(mayor) => ui().hud.board.mayor = Some(mayor),
                    None => ask.store(soon, Relaxed),
                }
                return;
            }
            match price::read(which, &text) {
                Some(news) => ui().prices.learn(news),
                None => ask.store(soon, Relaxed),
            }
        });
    }

    fn screen_render_pre(&self, host: &dyn ClientHost, event: &mut ScreenRenderPreEvent<'_>) -> Flow {
        // On the title screen too, where no tick runs.
        tell_theme(host);
        if searching(host, event.screen.id) {
            return Flow::Cancel;
        }
        if !near(host, event.screen.id) {
            return Flow::Continue;
        }
        read_souls(host, &event.screen);
        let mut ui = ui();
        ui.begin(host.millis());
        ui.storage.values = on(host, "chest_value");
        follow_storage(host, &mut ui, &event.screen, event.draw.size());
        follow_sacks(host, &mut ui, &event.screen);
        follow_places(host, &mut ui, &event.screen);
        follow_chest(host, &mut ui, &event.screen);
        follow_pets(host, &mut ui, &event.screen);
        follow_helpers(host, &mut ui, &event.screen);
        follow_markets(host, &mut ui, &event.screen);
        if ui.covers() && skyblock(host) { Flow::Cancel } else { Flow::Continue }
    }

    // Over the game's panel, under its slots.
    fn screen_render_background(&self, host: &dyn ClientHost, event: &mut ScreenRenderBackgroundEvent<'_>) {
        if event.screen.id.starts_with("chat") {
            dress(host);
            chat::draw(&mut paint::Painter { draw: &mut *event.draw, mouse: event.screen.mouse, zones: &mut Vec::new(), plain: false });
            return;
        }
        if !near(host, event.screen.id) {
            return;
        }
        let mut ui = ui();
        let tints = on(host, "rarity_colors");
        ui.storage.tints = tints;
        if ui.storage.on() {
            let plain = !dress(host);
            ui.draw_storage(event.draw, &Game(host), event.screen.mouse, plain);
        } else if let Some(panel) = painted(host, &event.screen) {
            theme::draw(event.draw, panel, event.screen.rect, &theme_slots(host, event.screen.rect));
        }
        if event.screen.menu.is_none() && event.screen.title.is_none() {
            // SkyBlock has no use for the off hand. Refused only once the inventory is gone.
            let (gone, plain) = (skyblock(host), !dress(host));
            let _ = host.set_screen_slot(gear::OFF_HAND, (!gone).then_some(gear::HAND_HOME));
            if gone && plain {
                gear::hide_hand(event.draw, event.screen.rect);
            }
            if gear_shows(host, &event.screen) {
                ui.draw_gear(event.draw, &Game(host), event.screen.rect, event.screen.mouse, plain, tints);
            }
        }
        if tints && let Some(menu) = host.screen_menu() {
            let ([x, y, ..], stored) = (event.screen.rect, ui.storage.on().then(|| ui.storage.slots()));
            for (n, stack) in (0..).map_while(|n| Some((n, menu.slot(host, n)?))) {
                let at = match &stored {
                    Some(slots) => slots.get(n).copied().flatten(),
                    None => host.screen_slot(n).map(|[left, top]| [x + left, y + top]),
                };
                if let (Some(stack), Some(at)) = (stack, at) {
                    theme::tint(event.draw, &stack, at);
                }
            }
        }
    }

    // Before the game's tooltips, which must cover the list.
    fn screen_render_foreground(&self, host: &dyn ClientHost, event: &mut ScreenRenderForegroundEvent<'_>) {
        let mut ui = ui();
        if near(host, event.screen.id)
            && !ui.storage.on()
            && let Some(panel) = painted(host, &event.screen)
        {
            let rect = event.screen.rect;
            theme::finish(event.draw, &Game(host), panel, rect, event.screen.title, &theme_slots(host, rect));
        }
        if let Some(button) = book_button(host, &event.screen) {
            let picture = Identifier::parse("minecraft:gui/container/inventory").ok().and_then(|id| host.gui_sprite(&id));
            theme::hide_button(event.draw, button, dress(host), picture.map(|p| p.size[0]));
        }
        if !ours(host, event.screen.id) {
            return;
        }
        let (screen, options, mut taken) = (&event.screen, options(host), host.screen_exclusion());
        let mut window = screen.rect;
        if let Some(rect) = ui.storage.rect() {
            window = rect;
            let whole = moved().as_ref().is_some_and(|m| m.fresh);
            let (parts, menu) = (ui.storage.patches(whole), host.screen_menu());
            let live: Vec<_> = ui.storage.slots().into_iter().enumerate().filter_map(|(n, at)| {
                let at = at.filter(|&[x, y]| parts.iter().any(|&part| paint::overlaps([x, y, 16.0, 16.0], part)))?;
                Some((at, menu?.slot(host, n)??))
            }).collect();
            ui.cover_storage(event.draw, &Game(host), screen.mouse, !options.colours, whole, &live);
        } else if ui.storage.off() {
            ui.draw_way_back(event.draw, &Game(host), screen.rect, screen.mouse, !options.colours);
        }
        let own = screen.menu.is_none() && screen.title.is_none();
        let show = own || (options.everywhere && !ui.storage.on());
        let veiled = if ui.storage.on() { ui.storage.own() } else { window };
        // The recipe book hides those under it.
        let covered: Vec<_> = taken.iter().copied().filter(|a| a[0] + a[2] <= screen.rect[0] + 8.0).collect();
        ui.draw_buttons(event.draw, &Game(host), &DATA, screen.rect, &covered, screen.mouse, show, !options.colours);
        taken.extend(&ui.buttons.shown);
        // Let go of before the body, which takes it again.
        let some = locks().any(&Game(host));
        if own && on(host, "next_event") {
            ui.draw_next(event.draw, &Game(host), screen.rect, screen.mouse, hud::unix());
        }
        draw_helpers(host, &ui, event.draw, screen.rect);
        let title = data::plain(&screen.title.map(Text::plain).unwrap_or_default());
        digs::slots(host, event.draw, title.trim(), screen.rect);
        woods::slots(host, event.draw, title.trim(), screen.rect, &ui);
        slayers::slots(host, event.draw, title.trim(), screen.rect);
        garden::slots(host, event.draw, title.trim(), screen.rect, &ui);
        waters::reads(host, title.trim());
        feasts::slots(host, event.draw, title.trim(), screen.rect, &ui);
        years::slots(host, event.draw, title.trim(), screen.rect, &ui);
        zones::slots(host, event.draw, title.trim(), screen.rect, &ui);
        ui.draw_markets(event.draw, &Game(host), screen.rect, screen.mouse, &taken, !options.colours);
        if some && let Some(menu) = host.screen_menu() {
            let stacks: Vec<_> = (0..).map_while(|n| menu.slot(host, n)).collect();
            let stored = ui.storage.on().then(|| ui.storage.slots());
            for n in locks::own(stacks.len()) {
                let at = match &stored {
                    Some(slots) => slots.get(n).copied().flatten(),
                    None => host.screen_slot(n).map(|[x, y]| [screen.rect[0] + x, screen.rect[1] + y]),
                };
                if let Some(at) = at && locked(host, stacks[n].as_ref()) {
                    locks::draw(event.draw, at);
                }
            }
        }
        if own && let Some(menu) = own_menu(host) {
            open_binds(host, &mut ui);
            let place = |n| host.screen_slot(n).map(|[x, y]| [screen.rect[0] + x, screen.rect[1] + y]);
            ui.binds.draw(event.draw, &place, menu.hovered_slot(host), screen.mouse, on(host, "bind_lines"));
        }
        if options.prices {
            let kept = ui.storage.under(screen.mouse).map(|(_, stack)| stack.clone());
            let slot = || {
                let menu = host.screen_menu()?;
                menu.slot(host, menu.hovered_slot(host)?)?
            };
            if let Some(stack) = kept.or_else(slot)
                && let Some(tag) = stack::tag(&stack)
            {
                let lines = Game(host).lines(&stack);
                ui.weigh(event.draw, &Game(host), &DATA, (tag, &lines), window, screen.mouse);
            }
        }
        if !ui.storage.on() {
            let long = screen.title.map_or(0.0, |t| Game(host).width(t));
            ui.draw_chest(event.draw, &Game(host), screen.rect, long, &taken, !options.colours);
        }
        let panel = on(host, "sack_panel") && ui.sacks.open.is_some();
        if let Some(rect) = ui.place_sacks(event.draw, &Game(host), &DATA, screen.rect, &taken, panel) {
            taken.push(rect);
        }
        ui.place_missing(event.draw, &Game(host), &DATA, screen.rect, &taken);
        ui.draw_missing(event.draw, &Game(host), &DATA, screen.mouse, !options.colours);
        if !ui.hidden {
            // Only where the search box shows, which turns this off.
            if ui::layout(event.draw.size(), window, &taken, options.place).is_some() {
                let [x, y, ..] = screen.rect;
                let first = moved().as_ref().filter(|m| m.away).map_or(0, |m| m.home.len() - 36);
                ui.draw_veil(event.draw, host.millis(), veiled, |asked| {
                    let Some(menu) = host.screen_menu() else { return Vec::new() };
                    (first..)
                        .map_while(|n| Some((n, menu.slot(host, n)?)))
                        .filter(|(_, stack)| {
                            stack.as_ref().is_some_and(|s| stack::wanted(host, &DATA, s, asked, true))
                        })
                        .filter_map(|(n, _)| host.screen_slot(n))
                        .map(|[left, top]| [x + left, y + top])
                        .collect()
                });
            }
            ui.draw_list(event.draw, &Game(host), &DATA, &options, window, &taken, screen.mouse);
        }
        ui.draw_sacks(event.draw, &Game(host), &DATA, screen.mouse, !options.colours);
        if own && skyblock(host) {
            let shown = ui.buttons.shown.clone();
            ui.draw_trackers(event.draw, &Game(host), &options, screen.rect, &shown, screen.mouse);
        }
        mark_target(host, &mut ui, event.draw, screen.rect);
        ui.draw_sheet(event.draw, &Game(host), &DATA, screen.mouse, !options.colours);
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        if searching(host, event.screen.id) {
            let plain = !dress(host);
            // The window's lock first, as where the menus are read.
            let mut search = {
                let ui = ui();
                let mut search = searches();
                search.suggest(&DATA, &ui.prices);
                search
            };
            search.draw(event.draw, &Game(host), event.screen.mouse, plain);
            return;
        }
        if event.screen.id.ends_with("sign_edit") {
            garden::presets(host, event.draw);
            return;
        }
        let mut ui = ui();
        if own(host, event.screen.id) {
            ui.begin(host.millis());
            if !ui.covers() {
                later().leave = true;
                return;
            }
            let (world, options, [w, h]) = (Game(host), &options(host), event.draw.size());
            event.draw.fill([0.0, 0.0, w, h], paint::ink(paint::SHADE));
            ui.draw_window(event.draw, &world, &DATA, options, event.screen.mouse);
            ui.draw_tip(event.draw, &world, &DATA, options, event.screen.mouse);
            return;
        }
        if !near(host, event.screen.id) {
            return;
        }
        // The game's tooltip is drawn by now.
        if let Some(bar) = ui.bar.take() {
            let at = ui::slot_tip(event.screen.mouse, event.draw.size(), bar.size);
            bar.draw(event.draw, at);
        }
        if !skyblock(host) {
            return;
        }
        let (world, options, screen) = (Game(host), &options(host), &event.screen);
        let mut taken = ui.buttons.shown.clone();
        let window = ui.storage.rect().unwrap_or(screen.rect);
        if ui.covers() {
            let [w, h] = event.draw.size();
            event.draw.fill([0.0, 0.0, w, h], paint::ink(paint::SHADE));
            // Nothing of the inventory shows, so nothing is in the list's way.
            if !ui.fills() && !ui.hidden {
                ui.draw_list(event.draw, &world, &DATA, options, window, &taken, screen.mouse);
            }
            ui.draw_window(event.draw, &world, &DATA, options, screen.mouse);
        } else if !ui.hidden {
            taken.extend(host.screen_exclusion());
            ui.draw_list(event.draw, &world, &DATA, options, window, &taken, screen.mouse);
        }
        ui.draw_tip(event.draw, &world, &DATA, options, screen.mouse);
    }

    fn screen_render_inventory_mob_effects(
        &self,
        host: &dyn ClientHost,
        _: &mut ScreenRenderInventoryMobEffectsEvent<'_>,
    ) -> Flow {
        if here(host) { Flow::Cancel } else { Flow::Continue }
    }

    // After the other mods, whose lines count too.
    #[listener(priority = -1000)]
    /// Heads, which most buttons of the menus are, came with "When on Head: -100% Waypoint Transmit
    /// Range": the game means to hide it and Horizon doesn't. SkyBlock tells its stats itself.
    fn gather_skipped_attribute_tooltips(&self, host: &dyn ClientHost, event: &mut GatherSkippedAttributeTooltipsEvent<'_>) {
        if on(host, "enabled") {
            event.skipped_ids.push(HEAD.to_owned());
            event.skip_all |= here(host) && skyblock(host);
        }
    }
    fn render_tooltip_gather_components(
        &self,
        host: &dyn ClientHost,
        event: &mut RenderTooltipGatherComponentsEvent<'_>,
    ) -> Flow {
        // Never waited for: the game may ask while something of ours is being drawn.
        let Ok(mut ui) = UI.try_lock() else { return Flow::Continue };
        let now = host.millis();
        // A covered button of the Superpairs tells what it was seen to hide.
        let hides = event.stack.item().id(host).to_string().contains("stained_glass") && ui.table.game == Some(experiment::Game::Superpairs) && on(host, "exp_help");
        let kept = hides.then(|| ui.uncovered.get(&host.screen_menu()?.hovered_slot(host)?).cloned()).flatten();
        if let Some(kept) = &kept {
            *event.elements = Game(host).lines(kept).iter().map(|line| line_of(paint::styled(line))).collect();
        }
        let stack = kept.as_ref().unwrap_or(event.stack);
        if ui.shown(now) && here(host) && skyblock(host)
            && let Some(tag) = stack::tag(stack).filter(|tag| stack::entry(tag, "id").is_some())
        {
            let lines: Vec<_> = event.elements.iter().map_while(|e| words(e).map(|text| text.plain())).collect();
            let change = enchants::change(tag, &lines, on(host, "enchant_colors"), on(host, "enchant_missing"), host.modifiers().shift());
            let element = |line: String| line_of(paint::styled(&line));
            for (n, line) in change.lines {
                event.elements[n] = element(line);
            }
            if let Some((at, more)) = change.more {
                event.elements.splice(at..at, more.into_iter().map(element));
            }
        }
        if ui.shown(now) && on(host, "item_prices") && here(host) && skyblock(host)
            && !event.elements.is_empty()
            && event.elements.iter().all(|e| words(e).is_some())
        {
            let lines = Game(host).lines(stack);
            let (tag, say) = (stack::tag(stack), |key: &str| Game(host).say(key));
            let more = ui.sacks.tip(&DATA, &ui.prices, tag, &lines, &say);
            let more = more.unwrap_or_else(|| ui.prices.stack(&DATA, tag, &lines, f64::from(stack.count()), &say));
            event.elements.extend(more.iter().map(|line| line_of(paint::styled(line))));
        }
        if ui.shown(now) && (on(host, "museum_tip") || on(host, "bag_tip")) && here(host) && skyblock(host)
            && let Some(id) = stack::tag(stack).and_then(|tag| stack::text(tag, "id"))
            && let Some(last) = event.elements.last().and_then(words)
        {
            let ui = &mut *ui;
            ui.missing.owned.learn(now, ui.places.items());
            if stack::tag(stack).is_some_and(|tag| stack::entry(tag, missing::GIVEN).and_then(stack::whole) == Some(1)) {
                ui.missing.owned.gave(&id);
            }
            let mut lines = vec![last.plain()];
            ui.missing.owned.tell(&id, &mut lines, &|key| on(host, key), &|key| Game(host).say(key));
            event.elements.extend(lines[1..].iter().map(|line| line_of(paint::styled(line))));
        }
        if ui.shown(now) && here(host) && skyblock(host) && event.elements.iter().all(|e| words(e).is_some()) {            let lines = Game(host).lines(stack);
            let mut more = digs::tip(host, &lines);
            more.extend(woods::tip(host, &lines));
            more.extend(garden::tip(host, &ui.prices, stack, &lines));
            more.extend(years::tip(host, &lines));
            more.extend(zones::tip(host, &ui, stack, &lines));
            event.elements.extend(more.iter().map(|line| line_of(paint::styled(line))));
            if let Some(hex) = market::hex(host, stack) {
                let at = event.elements.len().min(1);
                event.elements.insert(at, line_of(paint::styled(&hex)));
            }
        }
        if ui.shown(now) && ui.minion && stack.display_name_plain(host).is_some_and(|name| data::plain(&name).trim() == "Collect All") {
            let menu = host.screen_menu();
            let held: Vec<_> = (0..54).filter(|&n| minion::holds(n)).filter_map(|n| menu?.slot(host, n)??.into()).collect();
            let ids: Vec<_> = held.iter().filter_map(|s: &ItemStack| Some((stack::text(stack::tag(s)?, "id")?, f64::from(s.count())))).collect();
            let given = minion::gives(ids.iter().map(|(id, count)| (id.as_ref(), *count)));
            let lines = minion::tip(&given, &|key| Game(host).say(key));
            // Right under the name.
            let at = event.elements.len().min(1);
            event.elements.splice(at..at, lines.iter().map(|line| line_of(paint::styled(line))));
        }
        let texts: Vec<&Text> = event.elements.iter().map_while(words).collect();
        // One with a picture, a bundle's, reads the wheel itself.
        if !ui.shown(now) || texts.is_empty() || texts.len() < event.elements.len() {
            return Flow::Continue;
        }
        let slot = host.screen_menu().and_then(|menu| menu.hovered_slot(host));
        let key = format!("{slot:?} {}", texts[0].plain());
        let Some(cut) = ui.tip_part(key, texts.len(), event.screen_height as f32, now) else { return Flow::Continue };
        let world = Game(host);
        let ends = cut.ends(&world, texts.iter().map(|t| world.width(t)).fold(0.0, f32::max));
        ui.bar = Some(cut.bar(&ends));
        let [above, below] = ends.lines.map(|end| end.map(|text| line_of(text)));
        event.elements.truncate(cut.lines.end);
        event.elements.drain(..cut.lines.start);
        event.elements.splice(0..0, above);
        event.elements.extend(below);
        Flow::Continue
    }

    fn screen_mouse_button_pressed_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        clock::sync(host);
        if event.screen.id.starts_with("chat") && on(host, "enabled") && on(host, "chat_copy") && ui::button_name(event.button) == keys(host)[settings::COPY].name {
            COPIES.store(true, Relaxed);
            return Flow::Continue;
        }
        if searching(host, event.screen.id) {
            let sent = searches().press(&Game(host), event.screen.mouse, event.button);
            if sent.is_some() {
                later().sign = sent;
            }
            return Flow::Cancel;
        }
        if !ui().covers() && garden::press(host, event.screen.mouse) {
            return Flow::Cancel;
        }
        let mut ui = ui();
        // Found: the player takes it.
        if !ui.covers() && ui.target.as_ref().is_some_and(|t| t.seen) {
            ui.target = None;
        }
        let taken = either(host, event.screen.id)
            && ui.press(&Game(host), &DATA, &options(host), event.screen.mouse, event.button)
            // It is hidden, not gone.
            || book_button(host, &event.screen).is_some_and(|rect| paint::inside(rect, event.screen.mouse));
        ui.held = taken;
        follow(host, &mut ui, event.screen.rect);
        if taken { Flow::Cancel } else { Flow::Continue }
    }

    fn screen_mouse_button_released_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
        if !either(host, event.screen.id) {
            return Flow::Continue;
        }
        let mut ui = ui();
        ui.buttons.release(&Game(host));
        ui.storage.release();
        ui.finder.release();
        ui.viewer.release();
        ui.menu.release();
        ui.hud.release(&Game(host));
        // Let go over the storage's window, a held item would be thrown: it is no slot, and the
        // game's own panel is elsewhere.
        ui.astray = ui.storage.rect().is_some_and(|rect| paint::inside(rect, event.screen.mouse))
            && host.screen_menu().is_some_and(|menu| {
                menu.hovered_slot(host).is_none() && menu.quick_craft_slot_count(host).unwrap_or(0) == 0
            });
        // Only what ends a press the game never heard of is kept from it.
        if std::mem::take(&mut ui.held) { Flow::Cancel } else { Flow::Continue }
    }

    // Comes after the release above, and may change the menu.
    fn container_mouse_input_pre(&self, host: &mut dyn ClientHost, event: &mut ContainerMouseInputPreEvent) -> Flow {
        if matches!(event.input, ContainerMouseInput::Button { pressed: false, .. }) && std::mem::take(&mut ui().astray) {
            event.menu.cancel_quick_craft(host);
        }
        let ContainerMouseInput::Button { pressed, .. } = event.input else { return Flow::Continue };
        let kept = KEPT.swap(false, Relaxed);
        if !pressed && kept {
            return Flow::Cancel;
        }
        if pressed && let Some(n) = event.menu.hovered_slot(host) {
            if slayers::blocks(n) || garden::blocks(host, n) {
                KEPT.store(true, Relaxed);
                return Flow::Cancel;
            }
            zones::clicks(host, n, matches!(event.input, ContainerMouseInput::Button { button: 1, .. }));
            if zones::sells() && lockable(host) && market::guards(host, own_stack(host, event.menu, n).as_ref()) {
                KEPT.store(true, Relaxed);
                return Flow::Cancel;
            }
            let (guards, mut ui) = (on(host, "exp_guard"), ui());
            if guards && ui.table.strict(n) {
                KEPT.store(true, Relaxed);
                let goes = ui.table.may(n) || host.modifiers().shift();
                ui.table.clicks(n, goes);
                // Sending asks the hooks again.
                drop(ui);
                if goes {
                    SENDS.store(true, Relaxed);
                    let sent = event.menu.click(host, &[MenuClick::Pickup { slot: Some(n), button: MouseButton::Left }]);
                    SENDS.store(false, Relaxed);
                    let mut ui = crate::ui();
                    if sent {
                        ui.table.click(n);
                    } else {
                        ui.table.note("the game refused it".into());
                    }
                }
                return Flow::Cancel;
            }
            if ui.table.game.is_some() {
                ui.table.click(n);
            }
        }
        // Beside every slot: what the cursor holds would be thrown.
        if pressed && event.menu.hovered_slot(host).is_none() && lockable(host) && event.menu.carried(host).flatten().is_some_and(|s| market::guards(host, Some(&s))) {
            KEPT.store(true, Relaxed);
            return Flow::Cancel;
        }
        if pressed && matches!(event.input, ContainerMouseInput::Button { button: 0, .. }) && let Some(goes) = bound(host, event.menu) {
            KEPT.store(true, Relaxed);
            if goes.is_none() {
                ui().notify(Game(host).say("hql.bind.locked"), host.millis());
            }
            // No lock of ours is held: sending asks the hooks again.
            if let Some((slot, bar)) = goes {
                event.menu.click(host, &[MenuClick::Swap { slot, with: SwapWith::Hotbar(bar) }]);
            }
            return Flow::Cancel;
        }
        if !lockable(host) || !on_locked(host, event.menu) {
            return Flow::Continue;
        }
        if pressed {
            KEPT.store(true, Relaxed);
            return Flow::Cancel;
        }
        // What the pointer holds would take its place; let go after a drag, it is spread as shown.
        if event.menu.quick_craft_slot_count(host).unwrap_or(0) > 0 {
            return Flow::Continue;
        }
        event.menu.cancel_quick_craft(host);
        Flow::Cancel
    }

    fn screen_mouse_dragged_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseDraggedPreEvent<'_>) -> Flow {
        if !either(host, event.screen.id) {
            return Flow::Continue;
        }
        let mut ui = ui();
        let bar = ui.menu.drag(&Game(host), &options(host), event.screen.mouse) || ui.finder.drag(event.screen.mouse) || ui.viewer.drag(event.screen.mouse) || ui.storage.drag(event.screen.mouse);
        follow(host, &mut ui, event.screen.rect);
        if bar || ui.covers() { Flow::Cancel } else { Flow::Continue }
    }

    fn screen_mouse_scrolled_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseScrolledPreEvent<'_>) -> Flow {
        if searching(host, event.screen.id) {
            searches().wheel(event.scroll[1] as f32);
            return Flow::Cancel;
        }
        let mut ui = ui();
        let up = event.scroll[1] as f32;
        // With shift, the wheel turns the pages even over a tooltip that has more to show.
        let taken = ((near(host, event.screen.id) || own(host, event.screen.id)) && event.modifiers & 1 == 0 && ui.wheel_tip(up, host.millis()))
            || (either(host, event.screen.id) && (!ui.hidden || ui.storage.on() || ui.sacks.open.is_some() || ui.shards.open.is_some() || ui.covers()) && ui.wheel(&DATA, event.screen.mouse, up));
        follow(host, &mut ui, event.screen.rect);
        if taken { Flow::Cancel } else { Flow::Continue }
    }

    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, event: &mut ScreenKeyPressedPreEvent<'_>) -> Flow {
        if !event.repeat && event.screen.id.starts_with("chat") && on(host, "enabled") && on(host, "chat_copy") {
            let copy = &keys(host)[settings::COPY];
            if event.key == copy.name && event.modifiers as u32 & 7 == copy.held {
                COPIES.store(true, Relaxed);
            }
        }
        if searching(host, event.screen.id) {
            let key = event.key.trim_start_matches("key.keyboard.");
            let sent = searches().key(&Game(host), key, event.modifiers as u32 & 2 != 0);
            if sent.is_some() {
                later().sign = sent;
            }
            return Flow::Cancel;
        }
        if !either(host, event.screen.id) {
            return Flow::Continue;
        }
        // No lock of ours is held while a click is sent. Not while something is written, or a key chosen.
        if !event.repeat && ours(host, event.screen.id) && let Some(which) = [settings::FUSE, settings::CONFIRM].into_iter().find(|n| { let key = &keys(host)[*n]; event.key == key.name && event.modifiers as u32 & 7 == key.held }) {
            let busy = { let ui = ui(); ui.covers() || ui.writes() };
            let title = data::plain(&event.screen.title.map(Text::plain).unwrap_or_default());
            if !busy && woods::fuse(host, title.trim(), which == settings::FUSE) {
                return Flow::Cancel;
            }
        }
        let mut ui = ui();
        let kept = ui.storage.under(event.screen.mouse).map(|(_, stack)| stack.clone());
        let slot = || {
            if let Some(stack) = &kept {
                return stack::identify(host, &DATA, stack);
            }
            let menu = host.screen_menu()?;
            let stack = menu.slot(host, menu.hovered_slot(host)?)??;
            stack::identify(host, &DATA, &stack)
        };
        let taken = ui.key(
            &Game(host),
            &DATA,
            &options(host),
            event.screen.mouse,
            event.key,
            event.modifiers as u32,
            event.repeat,
            slot,
            || host.clipboard_text(),
        );
        let mut taken = taken;
        if !taken && ours(host, event.screen.id) {
            let lock = &keys(host)[LOCK];
            // The anvil has a box to write in.
            let writes = event.screen.menu.is_some_and(|menu| menu.ends_with("anvil"));
            if event.key == lock.name && event.modifiers as u32 & 7 == lock.held && !writes {
                let stack = host.screen_menu().and_then(|menu| own_stack(host, menu, menu.hovered_slot(host)?));
                if let Some(stack) = stack {
                    if !event.repeat {
                        locks().turn(&Game(host), locks::of(host, &stack));
                    }
                    taken = true;
                }
            }
            let bind = &keys(host)[BIND];
            if !taken && event.key == bind.name && event.modifiers as u32 & 7 == bind.held && let Some(menu) = own_menu(host) {
                if !event.repeat {
                    open_binds(host, &mut ui);
                    let said = ui.binds.press(&Game(host), menu.hovered_slot(host));
                    let key = match said {
                        binds::Said::Starts | binds::Said::Stops => None,
                        binds::Said::Bound => Some("hql.bind.on"),
                        binds::Said::Free => Some("hql.bind.off"),
                        binds::Said::Apart => Some("hql.bind.apart"),
                        binds::Said::Not => Some("hql.bind.not"),
                    };
                    if let Some(key) = key {
                        ui.notify(Game(host).say(key), host.millis());
                    }
                }
                taken = true;
            }
            let search = &keys(host)[FIND];
            if !taken && event.key == search.name && event.modifiers as u32 & 7 == search.held && !writes {
                if !event.repeat {
                    let slot = || {
                        let menu = host.screen_menu()?;
                        menu.slot(host, menu.hovered_slot(host)?)?
                    };
                    let name = kept.or_else(slot).and_then(|s| s.display_name_plain(host));
                    let name = name.or_else(|| ui.listed(&DATA, event.screen.mouse)).unwrap_or_default();
                    find(host, &mut ui, name);
                }
                taken = true;
            }
            taken = taken || would_move(host, event.key) || throws(host, event.key);
        }
        if !taken {
            // It may close the menu: then the pointer is the game's at once.
            arrived();
        }
        if taken { Flow::Cancel } else { Flow::Continue }
    }

    // In the world: the lock itself, once the game is done with the key.
    fn input_key(&self, host: &mut dyn ClientHost, event: &mut InputKeyEvent<'_>) {
        if event.action != KeyAction::Press || !host.playing() {
            return;
        }
        if on(host, "enabled") && here(host) && let Some(command) = shortcuts::pressed(event.key, event.modifiers) {
            later().run.push(command);
            return;
        }
        if !lockable(host) {
            return;
        }
        let search = &keys(host)[FIND];
        if event.key == search.name && event.modifiers & 7 == search.held {
            later().open = Some((Show::Search, PATIENCE));
            return;
        }
        let lock = &keys(host)[LOCK];
        if event.key != lock.name || event.modifiers & 7 != lock.held {
            return;
        }
        if let Some(stack) = host.local_held_stack(Hand::Main) {
            let on = locks().turn(&Game(host), locks::of(host, &stack));
            let line = Game(host).say(if on { "hql.lock.on" } else { "hql.lock.off" });
            let _ = host.show_action_bar(paint::styled(&line));
        }
    }

    // As long as its key is held, on any server: four times nearer at once, and a smooth mouse.
    fn zoom(&self, host: &dyn ClientHost, _: &mut mod_api::ZoomEvent) -> Option<mod_api::Zoom> {
        zooms(host).then_some(mod_api::Zoom { factor: 4.0, smooth: false, turn: 1.0 })
    }
    fn calculate_player_turn(&self, host: &dyn ClientHost, event: &mut mod_api::CalculatePlayerTurnEvent) {
        if zooms(host) {
            event.cinematic_camera_enabled = true;
        }
    }

    fn player_turn(&self, _: &dyn ClientHost, event: &mut mod_api::PlayerTurnEvent) -> Flow {
        garden::turns(event);
        Flow::Continue
    }

    fn key_mapping_pre(&self, host: &mut dyn ClientHost, event: &mut KeyMappingPreEvent<'_>) -> Flow {
        if !event.pressed {
            return Flow::Continue;
        }
        // A key of the player's shortcuts does that alone.
        let with = host.modifiers();
        let held = u32::from(with.shift()) | u32::from(with.control()) << 1 | u32::from(with.alt()) << 2;
        if shortcuts::keyed(held) && on(host, "enabled") && here(host) && host.all_keybinds().iter().any(|k| k.id == event.mapping && shortcuts::pressed(&k.key, held).is_some()) {
            return Flow::Cancel;
        }
        let now = host.millis();
        if event.mapping == "key.use" {
            // Its menu comes later, when the player may look elsewhere.
            let chest = if here(host) { chest_ahead(host) } else { None };
            *CLICKED.lock().unwrap_or_else(PoisonError::into_inner) = chest.map(|chest| (now, chest));
            return Flow::Continue;
        }
        if let Some(n) = hotbar_key(event.mapping) {
            *CHOSEN.lock().unwrap_or_else(PoisonError::into_inner) = (now, n);
            return Flow::Continue;
        }
        if !matches!(event.mapping, "key.drop" | "key.swapOffhand" | "key.advancements") || !lockable(host) {
            return Flow::Continue;
        }
        let held = host.local_held_stack(Hand::Main);
        if event.mapping == "key.advancements" {
            // The game's own L, which means nothing on SkyBlock, gives way to the lock.
            let lock = &keys(host)[LOCK];
            let same = host.all_keybinds().iter().any(|k| k.owner.is_empty() && k.id == event.mapping && k.key == lock.name);
            return if same && held.is_some() { Flow::Cancel } else { Flow::Continue };
        }
        let (at, n) = *CHOSEN.lock().unwrap_or_else(PoisonError::into_inner);
        let stays = locked(host, held.as_ref())
            || (now.saturating_sub(at) < 150 && hotbar_locked(host, n))
            || (event.mapping == "key.swapOffhand" && locked(host, host.local_held_stack(Hand::Off).as_ref()));
        if !stays && event.mapping == "key.drop" && market::guards(host, held.as_ref()) {
            return Flow::Cancel;
        }
        if !stays {
            return Flow::Continue;
        }
        let line = Game(host).say("hql.lock.stays").replace("{}", &keys(host)[LOCK].label);
        let _ = host.show_action_bar(paint::styled(&line));
        Flow::Cancel
    }

    // The game's own hearts and experience give way to the bars.
    fn gui_layer_pre(&self, host: &dyn ClientHost, event: &mut GuiLayerPreEvent<'_>) -> Flow {
        let kind = match event.layer {
            "minecraft:player_health" => hud::Kind::Health,
            "minecraft:contextual_info_bar" => hud::Kind::Xp,
            _ => return Flow::Continue,
        };
        let hides = on(host, "enabled") && here(host) && skyblock(host) && UI.try_lock().is_ok_and(|ui| ui.hud.replaces(kind));
        if hides { Flow::Cancel } else { Flow::Continue }
    }

    fn render_gui_post(&self, host: &dyn ClientHost, event: &mut RenderGuiPostEvent<'_>) {
        clock::sync(host);
        if !on(host, "enabled") {
            return;
        }
        dress(host);
        let skyblock = here(host) && skyblock(host);
        let Ok(mut ui) = UI.try_lock() else { return };
        if let Some([x, y, z]) = ui.bite {
            let at = host.project([x, y + 0.6, z]).map(|at| paint::on_screen(at, event.draw.size()));
            let away = host.camera().map_or(10.0, |c| (c.position[0] - x).hypot(c.position[1] - y).hypot(c.position[2] - z));
            fishing::draw(event.draw, at, away, host.millis());
        }
        ui.hud.frame(host.millis());
        // The editor shows them itself; F3 writes where the texts are.
        if !(ui.hud.editing() && ui.shown(host.millis())) {
            ui.hud.draw(event.draw, host.millis(), !host.debug_overlay_visible(), skyblock);
        }
    }

    fn submit_custom_geometry(&self, host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
        if !lockable(host) {
            return;
        }
        mark_souls(host, event);
        digs::mark(host, event);
        woods::mark(host, event);
        slayers::mark(host, event);
        garden::mark(host, event);
        waters::mark(host, event);
        feasts::mark(host, event);
        years::mark(host, event);
        zones::mark(host, event);
        if let Ok(marks) = COORDS.try_lock() && marks.any() {
            for mark in marks.on(&Game(host).area()) {
                let (quads, lines) = mark.shape();
                let _ = event.draw.quads(&quads);
                let _ = event.draw.lines(&lines);
            }
        }
        let boss = boss_ahead(host);
        if let Some(boss) = &boss && let Some(turn) = host.camera() {
            let mark = diana::Burrow::boss(boss.at);
            let (quads, lines) = diana::shape(&mark);
            let _ = event.draw.quads(&quads);
            let _ = event.draw.lines(&lines);
            if on(host, "diana_line") {
                let _ = event.draw.lines(&[diana::line(&mark, event.view.camera, etherwarp::look([turn.yaw, turn.pitch]))]);
            }
        }
        if HUNTS.load(Relaxed) && let Ok(diana) = DIANA.try_lock() {
            let (camera, guesses) = (event.view.camera, on(host, "diana_guess"));
            for burrow in diana.burrows().iter().filter(|b| guesses || b.kind != diana::Kind::Guess) {
                let (quads, lines) = diana::shape(burrow);
                let _ = event.draw.quads(&quads);
                let _ = event.draw.lines(&lines);
            }
            if boss.is_none() && on(host, "diana_line") && let Some(next) = diana.next(camera) && let Some(turn) = host.camera() {
                let _ = event.draw.lines(&[diana::line(next, camera, etherwarp::look([turn.yaw, turn.pitch]))]);
            }
        }
        if !on(host, "etherwarp") {
            return;
        }
        if let Some((block, goes)) = etherwarp(host, event.view.camera) {
            let (quads, lines) = etherwarp::shape(block, etherwarp::bounds(&host.block_collision(block)), goes);
            // Refused when other mods filled the frame: the next one may have room.
            let _ = event.draw.quads(&quads);
            let _ = event.draw.lines(&lines);
        }
    }

    fn gui_layer_post(&self, host: &dyn ClientHost, event: &mut GuiLayerPostEvent<'_>) {
        if event.layer == "minecraft:scoreboard_sidebar" && board::replaces() {
            let Ok(ui) = UI.try_lock() else { return };
            if !(ui.hud.editing() && ui.shown(host.millis())) {
                ui.hud.draw_board(event.draw);
            }
            return;
        }
        if event.layer == "minecraft:hotbar" {
            point_target(host, event.draw);
            name_burrows(host, event.draw);
            name_souls(host, event.draw);
            name_coords(host, event.draw);
            digs::names(host, event.draw);
            woods::names(host, event.draw);
            slayers::names(host, event.draw);
            garden::names(host, event.draw);
            waters::names(host, event.draw);
            feasts::names(host, event.draw);
            years::names(host, event.draw);
            zones::names(host, event.draw);
            tell_warp(host, event.draw);
        }
        let (some, tints) = (locks().any(&Game(host)), on(host, "rarity_colors"));
        if event.layer != "minecraft:hotbar" || !(some || tints) || !lockable(host) {
            return;
        }
        let size = event.draw.size();
        for (n, stack) in host.local_inventory().unwrap_or_default().iter().take(9).enumerate() {
            if tints && let Some(stack) = stack && theme::rare(stack) {
                // Under it the hotbar would dim it: it goes over, and the item over it again.
                theme::tint(event.draw, stack, locks::hotbar(size, n));
                event.draw.gui_draw_item_with(stack, locks::hotbar(size, n), None);
            }
            if locked(host, stack.as_ref()) {
                locks::draw(event.draw, locks::hotbar(size, n));
            }
        }
    }

    fn screen_char_typed_pre(&self, host: &dyn ClientHost, event: &mut ScreenCharTypedPreEvent<'_>) -> Flow {
        if searching(host, event.screen.id) {
            searches().typed(event.c);
            return Flow::Cancel;
        }
        if either(host, event.screen.id) && ui().typed(&Game(host), event.c) { Flow::Cancel } else { Flow::Continue }
    }
}

#[cfg(test)]
mod tests;

/// A line of a tooltip, in the colours its text has.
fn line_of(text: Text) -> TooltipElement {
    let line: fn(Text, u32) -> TooltipElement = TooltipElement::Text;
    line(text, u32::MAX)
}

/// The text of a tooltip's line; `None` for a picture.
fn words(element: &TooltipElement) -> Option<&Text> {
    if let TooltipElement::Text(text, ..) = element { Some(text) } else { None }
}
