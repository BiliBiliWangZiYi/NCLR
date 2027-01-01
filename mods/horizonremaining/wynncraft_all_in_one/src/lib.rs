//! Wynncraft HUD bars, effect timers, spell keys, map and party menu. See PORT.md for what is
//! known and what comes from Wynntils.
use crate::compat::ClientCompat as _;
mod compat;
mod around;
mod bag;
mod bank;
mod chat;
mod chatter;
mod craft;
mod extras;
mod feeds;
mod gear;
mod handy;
mod items;
mod json;
mod live;
mod lootrun;
mod mana;
mod map;
mod mates;
mod market;
mod menu;
mod mount;
mod nbt;
mod paint;
mod order;
mod owners;
mod panel;
mod party;
mod pose;
mod quest;
mod raid;
mod rings;
mod rules;
mod scenery;
mod settings;
mod share;
mod signs;
mod spells;
mod sprites;
mod styled;
mod support;
mod talk;
mod tetris;
mod table_crafts;
mod table_destinations;
mod table_gear;
mod table_icons;
mod table_ingredients;
mod table_items;
mod table_markers;
mod table_mist;
mod table_nodes;
mod table_places;
mod table_ships;
mod table_sprites;
mod table_territories;
mod table_tiles;
mod table_voices;
mod tools;
mod tooltip;
mod trackers;
mod tree;
mod ui;
mod voice;
mod waypoints;
mod web;
mod words;
mod work;
mod world;

use map::{Scene, Seen};
use menu::{Action, Lists, Menu, Tab};
use mod_api::text::TextStyle;
use crate::compat::{ClientHttpResponseEvent, HudElement, RegisterHudElementsEvent, RenderNonLivingPreEvent};
use mod_api::{
    ClickInput, ClientChatEvent, ClientChatReceivedEvent, ClientClickInputEvent, ClientHost,
    ClientPacketBodyEvent, ClientPlayerLoggingOutEvent, ClientTickPostEvent, ConfigPath, CrosshairTarget, DrawContext, Flow, CommandEvent, CustomizeBossEventProgressEvent, GuiLayerPreEvent, SoundPlay, SkyEnvironmentEvent, LivingModelPosedEvent, RenderHandEvent, SoundRef, SoundSource, SoundAttenuation, EntityRef, RenderLevelStage, RenderLevelStageEvent,
    GuiLayerDrawEvent, GuiLayerPlacement, Hand, Hooks, ItemTooltipEvent,
    KeyMappingPreEvent, MovementInputEvent, Registrar, RenderTooltipPreEvent, RegistrationContext,
    ScreenCharTypedPreEvent, ScreenKeyPressedPreEvent, ScreenKeyReleasedPreEvent,
    ScreenMouseButtonPressedPreEvent, ScreenMouseButtonReleasedPreEvent, ScreenMouseDraggedPreEvent,
    ScreenMouseScrolledPreEvent, ScreenRenderBackgroundEvent, ScreenRenderForegroundEvent, ScreenRenderPostEvent, Text,
    RenderWornEquipmentEvent, EquipmentRenderPart, EquipmentRenderSlot, EquipmentSlot, LoopContext, PlaySoundEvent, RenderPlayerPreEvent, WorldDepth, WorldText, CameraType, CameraDistanceEvent, PlayerTurnEvent, ComputeFovEvent, MouseScrollingEvent, RenderNameTagEvent, MenuClick, MouseButton,
};
use party::{Order, Party};
use rules::{ActionBar, Caster, Click, Effect, Stat, Weapon};
use settings::{number, on};
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::sync::{Mutex, MutexGuard, PoisonError};
use tooltip::Sheet;
use waypoints::{Marker, Visibility, Waypoint};

const MOD_ID: &str = "wynncraft_all_in_one";
const HUD: &str = "wynncraft_all_in_one:hud";
const HOTBAR: &str = "minecraft:hotbar";
const SPELLS: [&str; 4] = ["spell_1", "spell_2", "spell_3", "spell_4"];
/// How long a message counts as said again.
const REPEAT: u64 = 60_000;
/// A tower gone for longer than this belongs to another war.
const SAME_WAR: u64 = 25_000;
const WEEK: u64 = 604_800;
/// How long after the last damage nearby a fight goes on.
const FIGHT: u64 = 10_000;
const WAYPOINTS: &str = "waypoints.tsv";
const EXPORTED: &str = "waypoints_export.tsv";
const IMPORTED: &str = "waypoints_import.tsv";
const GATHER: &str = "gathering.txt";
const LOCKS: &str = "locked_slots.txt";
const RAIDS: &str = "raids.tsv";
const WORDS: &str = "words.tsv";
const MARKET: &str = "market.tsv";
const LOOTRUNS: &str = "lootruns.tsv";
const WARS: &str = "wars.txt";
const CHESTS: &str = "chests.txt";
/// How long the blue edge of a spell takes to fade.
const EDGE: u64 = 600;
const FAVOURITES: &str = "favourites.txt";
const PATHS: &str = "paths.tsv";
const TODO: &str = "todo.tsv";
const KEPT: &str = "kept_items.tsv";
/// Ticks between two party commands, so a list of invitations doesn't look like spam.
const ORDER_TICKS: u32 = 12;
const STALE_TICKS: u32 = 100;
const INGREDIENT_POUCH: usize = 13;

#[derive(Default)]
struct State {
    on_wynncraft: bool,
    bar: ActionBar,
    bar_age: u32,
    effects: Vec<Effect>,
    ticks: u32,
    held: [bool; 4],
    caster: Caster,
    repeat: rules::Repeat,
    casting: bool,
    moves: pose::Moves,
    /// The player's entity as models name it.
    own_id: Option<u32>,
    now: u64,
    menu: Menu,
    bag: bag::Bag,
    panel: panel::Panel,
    seen: Seen,
    live: live::Live,
    silent: bool,
    sorrow_heard: bool,
    /// The tick the open menu was last looked at for the bank.
    looked: u32,
    raids: raid::Raids,
    market: market::Market,
    prices_asked: Option<u64>,
    next_prices: u32,
    next_telling: u32,
    lootrun: lootrun::Lootruns,
    /// When each war of the last week began, in seconds since 1970.
    wars: Vec<u64>,
    /// When a guild tower was last seen.
    tower_seen: Option<u64>,
    voice: voice::Voice,
    /// The recording that is playing.
    saying: Option<SoundRef>,
    /// Who says it, and where they stand if that is known.
    speaker: (String, Option<[f64; 3]>),
    /// The texts floating in the world, by entity.
    labels: HashMap<i32, String>,
    signs: signs::Signs,
    tracked: Option<quest::Tracked>,
    channel: chat::Channel,
    answer_until: u32,
    /// Until when the guild menu is only passed through on the way to its bank.
    to_guild_bank: Option<u32>,
    tabs: talk::Tabs,
    chatter: chatter::Chatter,
    /// Items to share: how the player sees them while typing, and what is sent.
    shared: Vec<(String, String)>,
    /// Speakers nearby, to put their words over them.
    speakers: Vec<(usize, EntityRef)>,
    paths: around::Paths,
    wheel: handy::Wheel,
    /// Commands to give once the state is let go.
    sends: Vec<String>,
    reminders: handy::Reminders,
    todo: handy::Todo,
    session: handy::Session,
    /// Steps the wheel added to the zoom.
    zoomed: f64,
    /// Whether low mana was told of.
    told_mana_low: bool,
    /// Whether the full inventory was told of.
    told_full: bool,
    /// Blocks a second, smoothed.
    speed: f64,
    /// Gathering nodes for the held tool.
    nodes: Vec<[i32; 3]>,
    /// Reaches to draw around the player.
    rings: Vec<rings::Ring>,
    /// How strong the edge of the last spell is, and when it was cast.
    edge: Option<(f32, u64)>,
    /// Token collectors nearby: what they take, how many they have and want.
    tokens: Vec<(String, u32, u32)>,
    /// Loot chests opened, and how many of them since the last mythic.
    opened: [u32; 6],
    /// The chest last counted, and whether its mythic was told.
    counted: Option<([i32; 3], bool)>,
    /// Lines to show in chat, from where chat can't be written.
    told: Vec<String>,
    /// What to type for the trade market once the chat can open, and until when.
    typing: Option<(String, u32)>,
    words: words::Words,
    /// Asked for by a command: the chat closes first, then the menu can open.
    look_up: Option<web::Ask>,
    /// The next words are an answer to the server.
    asked: bool,
    /// The trade market has asked for a price in chat.
    price_asked: bool,
    files_read: bool,
    waypoints: Vec<Waypoint>,
    /// What the last delete took, to put back.
    deleted: Vec<Waypoint>,
    markers: Vec<Marker>,
    board: quest::Board,
    /// The step of the tracked quest, kept apart from the markers the player sets.
    quest: Option<Marker>,
    /// Where the next war starts.
    war: Option<Marker>,
    /// The last message, when it came and how often in a row.
    said: Option<(String, u64)>,
    /// How many of each item are carried, by clean name.
    carried: HashMap<String, u32>,
    /// A quest step the player stopped following.
    dropped: Option<[i32; 3]>,
    gather: BTreeSet<usize>,
    notice: Option<(String, u32)>,
    /// Where the support button on the title screen is.
    title_button: Option<[f32; 4]>,
    /// The chest last given a waypoint, so an open one is looked at once.
    chest: Option<[i32; 3]>,
    unsaved: bool,
    party: Party,
    friends: Vec<mates::Mate>,
    /// Where the API last said they are, the question that waits, and the tick of the next.
    told_places: Vec<mates::Mate>,
    places_asked: Option<u64>,
    owners_asked: Option<u64>,
    next_owners: u64,
    /// A question asked in chat, answered there.
    told_asked: Option<(u64, web::Ask)>,
    /// The reward chest under way: raid's or lootrun's, when last seen and whether its mythic was told.
    reward: Option<(usize, u64, bool)>,
    next_places: u32,
    /// The mana party members told, who was asked about, and the tick of the next question.
    told_mana: HashMap<String, Stat>,
    mana_asked: Option<(u64, Vec<String>)>,
    next_mana: u32,
    own: String,
    party_asked: bool,
    orders: VecDeque<Order>,
    next_order: u32,
    /// The tick to ask who is in the party again, after an order that changes it.
    party_again: Option<u32>,
}

#[derive(Default)]
struct Wynntils {
    state: Mutex<State>,
}

impl State {
    /// The player's markers, then the tracked quest's.
    fn followed(&self) -> Vec<Marker> {
        let quest = self.quest.iter().chain(&self.war).filter(|q| self.dropped != Some(q.at));
        self.markers.iter().filter(|m| quest.clone().all(|q| q.at != m.at)).chain(quest.clone()).cloned().collect()
    }
    /// A message with the items picked for it written in. None when it names none.
    fn fill(&mut self, message: &str) -> Option<Result<String, &'static str>> {
        let mut filled = message.to_owned();
        for (shown, signs) in &self.shared {
            filled = filled.replace(shown, signs);
        }
        if filled == message {
            return None;
        }
        if filled.encode_utf16().count() > share::MOST {
            return Some(Err("That message is too long with the item in it"));
        }
        self.shared.clear();
        Some(Ok(filled))
    }
    fn unfollow(&mut self, at: [i32; 3]) {
        self.markers.retain(|m| m.at != at);
        if self.quest.iter().chain(&self.war).any(|q| q.at == at) {
            self.dropped = Some(at);
        }
    }
}

impl Wynntils {
    fn menu_tick(&self, host: &mut dyn ClientHost, state: &mut State) {
        if !state.files_read {
            state.files_read = true;
            state.waypoints = read(host, WAYPOINTS).map(|t| waypoints::load(&t)).unwrap_or_default();
            state.bag.load(&read(host, LOCKS).unwrap_or_default(), &read(host, FAVOURITES).unwrap_or_default());
            state.market = market::Market::load(&read(host, MARKET).unwrap_or_default());
            state.words = words::Words::load(&read(host, WORDS).unwrap_or_default());
            state.lootrun.load(&read(host, LOOTRUNS).unwrap_or_default());
            state.paths.load(&read(host, PATHS).unwrap_or_default());
            state.todo.load(&read(host, TODO).unwrap_or_default());
            state.wars = read(host, WARS).unwrap_or_default().lines().filter_map(|l| l.parse().ok()).collect();
            for (slot, n) in state.opened.iter_mut().zip(read(host, CHESTS).unwrap_or_default().split_whitespace()) {
                *slot = n.parse().unwrap_or(0);
            }
            state.raids.load(&read(host, RAIDS).unwrap_or_default());
            let shown = read(host, GATHER).unwrap_or_default();
            let resources = world::resources();
            state.gather = (0..resources.len()).filter(|i| shown.lines().any(|l| l == resources[*i].name)).collect();
        }
        for (key, tab) in [(settings::MENU_KEY, None), (settings::PARTY_KEY, Some(Tab::Party)), (settings::WAYPOINT_KEY, Some(Tab::Map))] {
            if host.consume_click(MOD_ID, key) && host.mod_screen_open(MOD_ID) {
                state.menu.show(tab.unwrap_or(Tab::Map));
                state.menu.centre();
                state.party_asked = false;
                if key == settings::WAYPOINT_KEY
                    && let Some((at, _)) = player(host)
                {
                    act(host, state, Action::Edit(None, at.map(|v| v.floor() as i32)));
                }
            }
        }
        if host.consume_click(MOD_ID, settings::PLACE_KEY)
            && let Some((at, _)) = player(host)
        {
            let [x, y, z] = at.map(|v| v.floor() as i32);
            state.typing = Some((format!("[{x}, {y}, {z}] "), state.ticks + STALE_TICKS));
        }
        if let Some(key) = state.wheel.held(tooltip::held(host, settings::WHEEL_KEY)) {
            match state.words.command(key).map(str::to_owned) {
                Some(command) => state.sends.push(command),
                None => tell(host, &format!("Set this one first: /wynntils key {key} /<command>")),
            }
        }
        for (key, id) in words::COMMAND_KEYS.iter().enumerate() {
            if host.consume_click(MOD_ID, id) {
                match state.words.command(key + 1).map(str::to_owned) {
                    Some(command) => state.sends.push(command),
                    None => tell(host, &format!("Set this key first: /wynntils key {} /<command>", key + 1)),
                }
            }
        }
        if host.consume_click(MOD_ID, settings::TAB_KEY) && on(host, "chat_tabs") {
            let next = state.tabs.next();
            open_tab(host, state, next);
        }
        if let Some((words, until)) = state.typing.take()
            && host.open_chat(&words).is_err()
            && until > state.ticks
        {
            state.typing = Some((words, until));
        }
        for (key, channel) in settings::BOMB_KEYS {
            if host.consume_click(MOD_ID, key) {
                match state.live.bombs.relay(host.millis()) {
                    Some(line) => drop(host.send_chat(&format!("/{channel} {line}"))),
                    None => tell(host, "No bomb is known"),
                }
            }
        }
        if host.consume_click(MOD_ID, settings::GUILD_BANK_KEY) && host.send_chat("/gu manage").is_ok() {
            state.to_guild_bank = Some(state.ticks + STALE_TICKS);
        }
        for (key, button) in [(settings::POUCH_KEY, MouseButton::Right), (settings::INGREDIENTS_KEY, MouseButton::Left)] {
            if host.consume_click(MOD_ID, key) {
                let slot = if key == settings::POUCH_KEY { state.bag.pouch() } else { Ok(INGREDIENT_POUCH) };
                if let Err(why) = slot.and_then(|slot| press_own(host, slot, button)) {
                    let now = host.millis();
                    state.live.say(why.to_owned(), now);
                }
            }
        }
        if host.consume_click(MOD_ID, settings::GUILD_KEY) {
            let _ = host.send_chat("/gu manage");
        }
        if host.mod_screen() == Some(MOD_ID) && state.menu.tab == Tab::Tools && state.ticks % 10 == 0 {
            state.carried = state.bag.carried();
        }
        if state.ticks % 10 == 0 {
            state.menu.tools.load(host);
            state.bag.wanted = state.menu.tools.shop.0.iter().map(|(name, _)| name.clone()).collect();
        }
        if let Some(want) = state.menu.tools.trees.want.take() {
            match state.menu.web.send(host, &want.path()) {
                Some(token) => state.menu.tools.trees.waiting = Some((token, want)),
                None => state.menu.tools.trees.line = "The question could not be sent".to_owned(),
            }
        }
        if on(host, "item_weights") {
            state.menu.web.want_weights(host);
        }
        if let Some(ask) = state.look_up.take()
            && (host.mod_screen() == Some(MOD_ID) || host.mod_screen_open(MOD_ID))
        {
            act(host, state, Action::Look(ask));
        }
        for action in std::mem::take(&mut state.menu.queue) {
            act(host, state, action);
        }
        let party_shown = host.mod_screen() == Some(MOD_ID) && state.menu.tab == Tab::Party;
        if party_shown && !state.party_asked && state.party.members.is_none() {
            state.party_asked = true;
            state.orders.push_back(Order::List);
        }
        // A beacon moves with them.
        if state.ticks % 10 == 0 || !state.friends.is_empty() {
            let near = nearby_players(host);
            let mut members = state.party.members.clone().unwrap_or_default();
            members.extend(state.board.party().into_iter().flatten().map(|fellow| fellow.name));
            state.friends = mates::joined(&near, &state.told_places, &members);
            members.sort();
            members.dedup();
            members.retain(|name| *name != state.own);
            if members.is_empty() || !on(host, "party_mana") {
                state.told_mana.clear();
            } else if state.on_wynncraft && state.ticks >= state.next_mana {
                // Until the answer says how soon to ask again.
                state.next_mana = state.ticks + mates::TROUBLE_TICKS;
                let fresh = state.bar.mana.filter(|_| state.bar_age < STALE_TICKS);
                let url = mana::question(&state.own, fresh, &members);
                state.mana_asked = state.menu.web.fetch(host, &url).map(|token| (token, members.clone()));
            }
            let alone = members.is_empty() || !on(host, "party_beacon") && !on(host, "party_bars");
            if state.on_wynncraft && state.ticks >= state.next_places && (!alone || on(host, "guild_beacon")) {
                state.next_places = state.ticks + mates::ASK_TICKS;
                state.places_asked = state.menu.web.send(host, mates::PLACES);
            }
            if state.on_wynncraft && on(host, "map_owners") && host.millis() >= state.next_owners {
                state.next_owners = host.millis() + 120_000;
                state.owners_asked = state.menu.web.send(host, owners::LIST);
            }
            state.menu.nearby = near.into_iter().map(|(_, name)| name).collect();
            state.own = host.local_player().and_then(|p| p.entity().name(host)).unwrap_or_default();
        }
        if state.party_again.is_some_and(|tick| tick == state.ticks) {
            state.party_again = None;
            state.orders.push_back(Order::List);
        }
        if state.ticks >= state.next_order
            && let Some(command) = state.orders.pop_front().and_then(|order| {
                let command = order.command()?;
                state.party_again = (order != Order::List).then(|| state.ticks + 30);
                Some(command)
            })
        {
            let _ = host.send_chat(&command);
            state.next_order = state.ticks + ORDER_TICKS;
        }
        if on(host, "reached")
            && let Some((at, _)) = player(host)
        {
            let near = number(host, "reached_at");
            state.markers.retain(|m| world::distance(m.at, at) > near);
        }
        if std::mem::take(&mut state.bag.changed) {
            let (locks, favourites) = state.bag.save();
            write(host, LOCKS, &locks);
            write(host, FAVOURITES, &favourites);
        }
        if std::mem::take(&mut state.unsaved) {
            write(host, WAYPOINTS, &waypoints::save(&state.waypoints));
        }
    }

    fn live_tick(&self, host: &mut dyn ClientHost, state: &mut State) {
        const HOLD_TICKS: u32 = 40;
        let now = host.millis();
        if std::mem::take(&mut state.sorrow_heard) {
            state.live.hear_sorrow(now);
        }
        if let Some(warning) = state.bag.warning.take() {
            state.live.say(warning.to_owned(), now);
            tell(host, warning);
        }
        for line in std::mem::take(&mut state.told) {
            tell(host, &line);
        }
        if state.ticks % 10 == 0 {
            state.rings = if on(host, "rings") { rings::of(&state.bag.worn(host)) } else { Vec::new() };
            if on(host, "rings") && state.raids.running() {
                state.rings.extend(rings::of_gambits(&state.panel.gambits));
            }
            state.tokens = if on(host, "tokens") { tokens(host) } else { Vec::new() };
        }
        if std::mem::take(&mut state.words.changed) {
            write(host, WORDS, &state.words.save());
        }
        if state.live.look(host, now)
            && on(host, "death_place")
            && let Some((at, _)) = player(host)
        {
            let [x, y, z] = at.map(|v| v.floor() as i32);
            let mut line = Text::literal(format!("You died at [{x}, {y}, {z}]"));
            chat::link_places(&mut line);
            let _ = host.chat_line(line);
        }
        state.chatter.bubbles.retain(|bubble| bubble.until > now);
        if let Some((at, _)) = player(host) {
            state.paths.walked(at);
            if state.lootrun.chooses() && state.signs.any_beacon() && state.ticks % 5 == 0 {
                if let Some(name) = nearest_beacon(host, state, at) {
                    state.lootrun.near(name);
                }
            }
        }
        while let Some(words) = state.reminders.due(now) {
            state.live.shout(&words, now);
            tell(host, &format!("Reminder: {words}"));
            ping(host, "alert_sound");
        }
        if std::mem::take(&mut state.todo.changed) {
            write(host, TODO, &state.todo.save());
        }
        if state.ticks % 20 == 0 {
            let money = state.bag.money();
            state.session.see(money, now);
        }
        let low = number(host, "low_mana_at") as f32 / 100.0;
        if let Some(mana) = state.bar.mana.filter(|_| low > 0.0 && state.bar_age < STALE_TICKS) {
            let is_low = mana.fraction() < low;
            if is_low && !state.told_mana_low {
                state.live.say("Mana is low".to_owned(), now);
                ping(host, "alert_sound");
            }
            // Not again for each spell while it hovers around the limit.
            state.told_mana_low = is_low || state.told_mana_low && mana.fraction() < low + 0.1;
        }
        let least = number(host, "bag_full") as usize;
        if least > 0 && state.ticks % 20 == 0 {
            // What is worn lies in 9 to 12.
            let free = host.local_inventory().map(|slots| slots.iter().take(36).enumerate().filter(|(i, slot)| !(9..13).contains(i) && slot.is_none()).count());
            let full = free.is_some_and(|free| free < least);
            if full && !std::mem::replace(&mut state.told_full, full) {
                state.live.say(format!("Inventory almost full: {} free", free.unwrap_or(0)), now);
                ping(host, "alert_sound");
            }
            state.told_full = full;
        }
        if std::mem::take(&mut state.paths.changed) {
            write(host, PATHS, &state.paths.save());
        }
        if state.ticks % 10 == 0 {
            state.nodes = if on(host, "node_boxes") { nodes(host, state) } else { Vec::new() };
        }
        state.speakers = speakers(host, &state.chatter.bubbles);
        let lines = state.board.lines();
        if state.live.wars(&lines) && on(host, "war_horn") {
            host.play_local_sound(&SoundPlay::ui("minecraft:item.goat_horn.sound.0").with_volume(0.6), 0);
        }
        if on(host, "totem_warning") && state.live.totem_ends(now) {
            state.live.say("Totem runs out".to_owned(), now);
            ping(host, "alert_sound");
        }
        if state.ticks % 20 == 0 {
            state.live.gear = if on(host, "gear_wear") { state.bag.wear(host) } else { Vec::new() };
        }
        if let Some(title) = host.client_session().client_titles().and_then(|t| t.title) {
            let title = feeds::clean(&title.plain());
            state.raids.title(&title, now);
            state.lootrun.title(&title);
        }
        if let Some(subtitle) = host.client_session().client_titles().and_then(|t| t.subtitle) {
            state.live.subtitle(&subtitle.plain(), now);
            state.live.track.subtitle(&subtitle);
        }
        state.war = state.live.next_war().filter(|_| on(host, "war_marker")).and_then(|place| {
            let [west, north, east, south] = world::territories().iter().find(|t| t.name == place)?.rect;
            Some(Marker { at: [(west + east) / 2, 0, (north + south) / 2], name: format!("War: {place}"), icon: world::icon("waypoint"), colour: 0xFF_5555 })
        });
        if let Some(told) = state.raids.sidebar(&lines, now).filter(|_| on(host, "raid_times")) {
            tell(host, &told);
        }
        for bar in host.client_session().client_boss_bars().unwrap_or_default() {
            if let Some(told) = state.raids.chains(&bar.name.plain(), now).filter(|_| on(host, "raid_times")) {
                tell(host, &told);
            }
        }
        state.lootrun.sidebar(&lines);
        if std::mem::take(&mut state.lootrun.changed) {
            write(host, LOOTRUNS, &state.lootrun.save());
        }
        if state.live.in_war() && state.tower_seen.replace(now).is_none_or(|at| at + SAME_WAR < now) {
            let today = chat::unix();
            state.wars.retain(|at| at + WEEK > today);
            state.wars.push(today);
            write(host, WARS, &state.wars.iter().map(|at| format!("{at}\n")).collect::<String>());
        }
        if std::mem::take(&mut state.raids.changed) {
            write(host, RAIDS, &state.raids.save());
        }
        let limit = number(host, "effect_warning") as u32;
        let effects = std::mem::take(&mut state.effects);
        if let Some(warning) = state.live.ending(&effects, limit).filter(|_| limit > 0) {
            state.live.say(warning, now);
        }
        state.effects = effects;
        let limit = number(host, "wear_warning") as f32 / 100.0;
        if limit > 0.0
            && let Some(broken) = state.live.wearing(held_durability(host), limit)
        {
            if broken {
                state.live.shout("ITEM BROKE", now);
            } else {
                state.live.say("Item nearly worn out".to_owned(), now);
            }
            ping(host, "alert_sound");
        }
        if host.consume_click(MOD_ID, settings::WATCH_KEY) {
            state.live.watch.toggle(now);
        }
        if host.consume_click(MOD_ID, settings::WATCH_RESET_KEY) {
            state.live.watch.reset();
        }
        if host.consume_click(MOD_ID, settings::SILENCE_KEY) {
            state.silent = !state.silent;
            state.live.say(if state.silent { "Game silenced" } else { "Sound back on" }.to_owned(), now);
            if !state.silent {
                host.muffle_sounds(0.0, 0.0, 0, &[]);
            }
        }
        if state.silent {
            // A muffle fades back by itself, so it is set anew before it has begun to show.
            host.muffle_sounds(1.0, 0.0, HOLD_TICKS * 50, &[]);
        }
    }

    /// Saves a waypoint for a good loot chest when it is opened.
    fn mark_chest(&self, host: &dyn ClientHost, event: &ScreenRenderPostEvent<'_>) {
        let Some(title) = event.screen.title.filter(|t| t.plain().contains("Loot Chest")) else { return };
        let Some(CrosshairTarget::Block { pos, .. }) = host.crosshair_target() else { return };
        let at = [pos.x, pos.y, pos.z];
        let mut state = self.state();
        if !(state.on_wynncraft || testing(host)) || !on(host, "chests") || state.chest == Some(at) {
            return;
        }
        state.chest = Some(at);
        let Some(tier) = styled::chest_tier(&styled::coded(title)) else { return };
        let known = state.waypoints.iter().any(|w| w.at == at);
        if tier as f64 >= number(host, "chest_tier") && !known {
            state.waypoints.push(Waypoint {
                at,
                name: format!("Loot Chest {tier}"),
                icon: world::icon(&format!("chest_t{tier}")),
                colour: 0xFF_FFFF,
                visibility: Visibility::Default,
            });
            state.unsaved = true;
        }
    }

    /// Counts loot chests, and tells after how many a mythic lay in one.
    fn count_reward(&self, host: &dyn ClientHost, event: &ScreenRenderPostEvent<'_>) {
        // The chests after a raid and of a lootrun, by the shift and picture in their titles.
        const TITLES: [(&str, &str); 2] = [("\u{CFFEA}\u{E00E}", "raid"), ("\u{CFFF2}\u{E00A}", "lootrun")];
        // Rerolls open the same chest anew.
        const SAME: u64 = 60_000;
        let title = event.screen.title.map(|title| title.plain()).unwrap_or_default();
        let Some(kind) = TITLES.iter().position(|(mark, _)| title.contains(mark)).filter(|_| on(host, "reward_streak")) else { return };
        let mut state = self.state();
        if !(state.on_wynncraft || testing(host)) {
            return;
        }
        let (now, at) = (host.millis(), 2 + kind * 2);
        let same = state.reward.filter(|(old, seen, _)| *old == kind && now < seen + SAME);
        if same.is_none() {
            state.opened[at] += 1;
            state.opened[at + 1] += 1;
        }
        let mut told = same.is_some_and(|(.., told)| told);
        if !told && let Some(name) = state.bag.mythic().map(str::to_owned) {
            let (all, dry) = (state.opened[at], state.opened[at + 1]);
            state.told.push(format!("{name}! Mythic in {} reward {all}, after {} without one", TITLES[kind].1, dry.saturating_sub(1)));
            state.opened[at + 1] = 0;
            told = true;
            ping(host, "alert_sound");
        }
        if same.is_none_or(|(.., before)| before != told) {
            write(host, CHESTS, &counts(&state.opened));
        }
        state.reward = Some((kind, now, told));
    }

    fn count_chest(&self, host: &dyn ClientHost, event: &ScreenRenderPostEvent<'_>) {
        if !event.screen.title.is_some_and(|title| title.plain().contains("Loot Chest")) || !on(host, "mythic_streak") {
            return;
        }
        let Some(CrosshairTarget::Block { pos, .. }) = host.crosshair_target() else { return };
        let at = [pos.x, pos.y, pos.z];
        let mut state = self.state();
        if !(state.on_wynncraft || testing(host)) {
            return;
        }
        if state.counted.is_none_or(|(old, _)| old != at) {
            state.counted = Some((at, false));
            state.opened[0] += 1;
            state.opened[1] += 1;
            write(host, CHESTS, &counts(&state.opened));
        }
        if state.counted == Some((at, false))
            && let Some(name) = state.bag.mythic().map(str::to_owned)
        {
            let [all, dry, ..] = state.opened;
            state.counted = Some((at, true));
            state.opened[1] = 0;
            write(host, CHESTS, &counts(&state.opened));
            state.told.push(format!("{name}! Mythic in chest {all}, after {} without one", dry.saturating_sub(1)));
            ping(host, "alert_sound");
        }
    }

    /// Runs `f` on the menu while it is the open screen.
    fn with_menu<T>(&self, host: &dyn ClientHost, f: impl FnOnce(&mut State) -> T) -> Option<T> {
        (host.mod_screen() == Some(MOD_ID)).then(|| f(&mut self.state()))
    }

    /// The state while an item menu is open on Wynncraft.
    fn on_items(&self, host: &dyn ClientHost) -> Option<MutexGuard<'_, State>> {
        let state = self.state();
        (host.screen_menu().is_some() && (state.on_wynncraft || testing(host))).then_some(state)
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn act(host: &mut dyn ClientHost, state: &mut State, action: Action) {
    match action {
        Action::Open(tab) => {
            state.menu.show(tab);
            state.party_asked = false;
        }
        Action::Look(ask) => {
            state.menu.web.ask(host, ask);
            state.menu.show(Tab::Look);
        }
        Action::Support => {
            if !support::open(host) {
                state.notice = Some((format!("Visit {}", support::PAGE), state.ticks + 100));
            }
        }
        Action::Close => host.mod_screen_close(MOD_ID),
        Action::Toggle(key) => {
            let next = !on(host, key);
            host.set_setting(MOD_ID, key, if next { "true" } else { "false" });
        }
        Action::Set(key, value) => host.set_setting(MOD_ID, key, &value),
        Action::Rebind(id) => state.menu.rebind(id),
        Action::Bind(id, key, modifiers) => {
            host.set_keybind(MOD_ID, id, &key, modifiers);
        }
        Action::Mark(marker, keep) => {
            if !keep {
                state.markers.clear();
            }
            if state.dropped == Some(marker.at) {
                state.dropped = None;
            }
            state.markers.retain(|m| m.at != marker.at);
            state.markers.push(marker);
            placed(host);
        }
        Action::Unmark(index) => {
            if let Some(marker) = state.followed().get(index) {
                state.unfollow(marker.at);
            }
        }
        Action::MarkAll(list) => {
            for waypoint in list.iter().filter_map(|i| state.waypoints.get(*i)) {
                state.markers.retain(|m| m.at != waypoint.at);
                state.markers.push(waypoint.marker());
            }
            if !list.is_empty() {
                placed(host);
            }
        }
        Action::ClearMarkers => {
            for marker in state.followed() {
                state.unfollow(marker.at);
            }
        }
        Action::ShowOnMap(at) => {
            state.menu.show(Tab::Map);
            state.menu.centre_on(at);
        }
        Action::Centre => state.menu.centre(),
        Action::NextMarker => state.menu.next_marker(&state.followed()),
        Action::Share { party, marker } => share(host, state, party, marker),
        Action::Edit(index, at) => {
            let fresh = Waypoint { at, name: String::new(), icon: 0, colour: 0xFF_FFFF, visibility: Visibility::Default };
            let waypoint = index.and_then(|i| state.waypoints.get(i)).cloned().unwrap_or(fresh);
            state.menu.edit(index, &waypoint, host);
        }
        Action::CancelEdit => state.menu.editor = None,
        Action::SaveEdit => {
            let made = state.menu.editor.as_ref().and_then(|e| Some((e.index, e.waypoint()?)));
            if let Some((index, waypoint)) = made {
                match index.and_then(|i| state.waypoints.get_mut(i)) {
                    Some(old) => *old = waypoint,
                    None => {
                        state.waypoints.push(waypoint);
                        placed(host);
                    }
                }
                state.menu.editor = None;
                state.unsaved = true;
            }
        }
        Action::PickIcon(icon) => {
            if let Some(editor) = &mut state.menu.editor {
                editor.icon = icon;
            }
        }
        Action::PickColour(rgb) => {
            if let Some(editor) = &mut state.menu.editor {
                editor.colour(rgb);
            }
        }
        Action::NextVisibility => {
            if let Some(editor) = &mut state.menu.editor {
                editor.visibility = editor.visibility.next();
            }
        }
        Action::PutAt(at) => {
            if let Some(editor) = &mut state.menu.editor {
                editor.put_at(at);
            }
        }
        Action::Delete(list) => {
            let mut index = 0;
            let (gone, kept) = std::mem::take(&mut state.waypoints).into_iter().partition(|_| {
                index += 1;
                list.contains(&(index - 1))
            });
            state.deleted = gone;
            state.waypoints = kept;
            state.menu.editor = None;
            state.menu.selected.clear();
            state.unsaved = true;
        }
        Action::UndoDelete => {
            state.waypoints.append(&mut state.deleted);
            state.unsaved = true;
        }
        Action::Export(list) => {
            let list: Vec<Waypoint> = list.iter().filter_map(|i| state.waypoints.get(*i)).cloned().collect();
            let kept = write(host, EXPORTED, &waypoints::save(&list));
            let line = if kept { format!("Exported {} to {EXPORTED}", list.len()) } else { "Export failed".to_owned() };
            state.notice = Some((line, state.ticks + 200));
        }
        Action::Import => {
            let line = match read(host, IMPORTED) {
                Some(text) => format!("Imported {} new", waypoints::merge(&mut state.waypoints, waypoints::load(&text))),
                None => format!("Put a file named {IMPORTED} in the mod's config folder"),
            };
            state.notice = Some((line, state.ticks + 200));
            state.unsaved = true;
        }
        Action::Select(index) => {
            if !state.menu.selected.remove(&index) {
                state.menu.selected.insert(index);
            }
        }
        Action::SelectAll(list) => state.menu.selected = list.into_iter().collect(),
        Action::NextSort => state.menu.sort = state.menu.sort.next(),
        Action::Zoom(by) => state.menu.zoom_by(by),
        Action::Territories => state.menu.territories = !state.menu.territories,
        Action::GatherPanel => state.menu.gather_panel = !state.menu.gather_panel,
        Action::Gather(list, show) => {
            for index in list {
                if show {
                    state.gather.insert(index);
                } else {
                    state.gather.remove(&index);
                }
            }
            let names: Vec<&str> = state.gather.iter().map(|i| world::resources()[*i].name).collect();
            write(host, GATHER, &names.join("\n"));
        }
        Action::InviteTyped => {
            if state.party.members.as_ref().is_none_or(Vec::is_empty) {
                state.orders.push_back(Order::Create);
            }
            state.orders.extend(state.menu.take_invites().into_iter().map(Order::Invite));
        }
        Action::Party(order) => {
            match &order {
                Order::Join(_) => state.party.invited_by = None,
                Order::Invite(_) if state.party.members.as_ref().is_none_or(Vec::is_empty) => {
                    state.orders.push_back(Order::Create);
                }
                _ => {}
            }
            state.orders.push_back(order);
        }
    }
}

/// The words Wynntils uses, so its users can click them.
fn share(host: &mut dyn ClientHost, state: &State, party: bool, marker: bool) {
    let marker = state.followed().into_iter().next().filter(|_| marker);
    let (what, at) = match marker {
        Some(marker) => ("compass", marker.at),
        None => match player(host) {
            Some((at, _)) => ("location", at.map(|v| v.floor() as i32)),
            None => return,
        },
    };
    let [x, y, z] = at;
    let channel = if party { "p" } else { "g" };
    let _ = host.send_chat(&format!("/{channel} My {what} is at [{x}, {y}, {z}]"));
}

fn read(host: &dyn ClientHost, file: &str) -> Option<String> {
    let bytes = host.data_files().read(&ConfigPath::new(file).ok()?).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn write(host: &dyn ClientHost, file: &str, text: &str) -> bool {
    ConfigPath::new(file).is_ok_and(|path| host.data_files().write(&path, text.as_bytes()).is_ok())
}

/// Where the player is, and their yaw.
fn player(host: &dyn ClientHost) -> Option<([f64; 3], f32)> {
    let entity = host.local_player()?.entity();
    let [yaw, _] = entity.rotation(host)?;
    Some((entity.position(host)?, yaw))
}

fn nearby_players(host: &dyn ClientHost) -> Vec<([f64; 3], String)> {
    const REACH: f64 = 128.0;
    let Some((at, _)) = player(host) else { return Vec::new() };
    let Some(level) = host.client_session().client_level() else { return Vec::new() };
    let own = host.local_player().map(|p| p.entity());
    let near = level.entities_in(host, at.map(|v| v - REACH), at.map(|v| v + REACH));
    let mut players: Vec<([f64; 3], String)> = near
        .unwrap_or_default()
        .into_iter()
        .filter(|entity| Some(*entity) != own)
        .filter(|entity| entity.kind(host).is_some_and(|kind| kind.id(host) == "minecraft:player"))
        .filter_map(|entity| Some((entity.position(host)?, entity.name(host)?)))
        .filter(|(_, name)| party::is_player_name(name))
        .collect();
    players.sort_by(|a, b| a.1.cmp(&b.1));
    players.dedup_by(|a, b| a.1 == b.1);
    players
}

fn sneaks_at_player(host: &dyn ClientHost) -> bool {
    let Some(CrosshairTarget::Entity { entity, .. }) = host.crosshair_target() else { return false };
    host.local_player().is_some_and(|own| own.entity().is_shift_key_down(host) == Some(true))
        && entity.kind(host).is_some_and(|kind| kind.id(host) == "minecraft:player")
        && entity.name(host).is_some_and(|name| party::is_player_name(&name))
}

fn gui_scale(host: &dyn ClientHost) -> f32 {
    host.gui_scale().unwrap_or(1).max(1) as f32
}

fn held_weapon(host: &dyn ClientHost) -> Option<Weapon> {
    let stack = host.local_held_stack(Hand::Main)?;
    let lore: Vec<String> = stack.lore(host).iter().map(|line| line.plain()).collect();
    rules::weapon(&lore)
}

fn held_durability(host: &dyn ClientHost) -> Option<(u32, u32)> {
    let stack = host.local_held_stack(Hand::Main)?;
    let lore: Vec<String> = stack.lore(host).iter().map(|line| line.plain()).collect();
    bag::look("", 1, "", &lore).durability
}

/// Shows only one kind of message, and talks there.
fn open_tab(host: &mut dyn ClientHost, state: &mut State, tab: talk::Kind) {
    let change = state.tabs.open(tab);
    for tag in &change.remove {
        host.chat_remove_tagged(tag);
    }
    for (tag, line) in change.add {
        let _ = host.chat_line_tagged(&tag, line);
    }
    state.channel = match tab {
        talk::Kind::Party => chat::Channel::Party,
        talk::Kind::Guild => chat::Channel::Guild,
        talk::Kind::Private => chat::Channel::Reply,
        _ => chat::Channel::All,
    };
    let now = host.millis();
    state.live.say(format!("Chat: {}", talk::name(tab)), now);
}

/// The token collectors nearby, read from the labels over them.
fn tokens(host: &dyn ClientHost) -> Vec<(String, u32, u32)> {
    const REACH: f64 = 12.0;
    let Some((at, _)) = player(host) else { return Vec::new() };
    let Some(level) = host.client_session().client_level() else { return Vec::new() };
    let near = level.entities_in(host, at.map(|v| v - REACH), at.map(|v| v + REACH)).unwrap_or_default();
    let labels = near.into_iter().filter_map(|entity| Some((entity.position(host)?, entity.name(host)?)));
    feeds::tokens(&labels.collect::<Vec<_>>())
}

fn counts(opened: &[u32; 6]) -> String {
    opened.map(|n| n.to_string()).join(" ")
}

fn tell(host: &mut dyn ClientHost, line: &str) {
    let mut style = TextStyle::default();
    style.color = Some("gold".to_owned());
    let _ = host.chat_line(Text::literal(line).with_style(style));
}

/// Fetches a recording; it plays when it is here, unless another line has come by then.
fn ask_voice(host: &mut dyn ClientHost, state: &mut State, file: &'static str) {
    hush(host, state);
    let token = state.menu.web.fetch(host, &format!("{}{file}.ogg", voice::FROM));
    state.voice.ask(file, token);
}

/// Presses sneak for a line that is over. Not through the `movement_input` hook: Horizon stops
/// double-tap sprinting while a mod listens to it.
fn sneak(host: &mut dyn ClientHost, voice: &mut voice::Voice) {
    const SNEAK: &str = "key.sneak";
    let Some(press) = voice.holds() else { return };
    let down = |host: &dyn ClientHost| host.mapping(SNEAK).ok().flatten().is_some_and(|mapping| mapping.down);
    let by_player = matches!(host.mapping_physical_down(SNEAK), Ok(Some(true)));
    if by_player || press && down(host) {
        voice.rest();
    } else if press {
        let _ = host.set_mapping_down(SNEAK, true);
    } else {
        let _ = host.set_mapping_down(SNEAK, false);
        // With "Sneak: Toggle" only another press lets go.
        if down(host) {
            let _ = host.set_mapping_down(SNEAK, true);
        }
    }
}

/// Labels come again whenever they are near, so forgetting them all now and then does no harm.
const MOST_LABELS: usize = 2000;

/// Where the one who speaks stands: under their name.
fn speaker_place(host: &dyn ClientHost, state: &State) -> Option<[f64; 3]> {
    const REACH: f64 = 32.0;
    let name = state.speaker.0.as_str();
    let (at, _) = player(host).filter(|_| !name.is_empty())?;
    let near = host.client_session().client_level()?.entities_in(host, at.map(|v| v - REACH), at.map(|v| v + REACH))?;
    let named = |entity: &EntityRef| {
        state.labels.get(&(entity.id() as i32)).is_some_and(|label| voice::is_name_of(label, name))
            || entity.name(host).is_some_and(|label| voice::is_name_of(&label, name))
    };
    let places = near.into_iter().filter(named).filter_map(|entity| entity.position(host));
    places.min_by(|a, b| world::apart(*a, at).total_cmp(&world::apart(*b, at)))
}

/// The players whose words are to be shown, with the place of their bubble.
fn speakers(host: &dyn ClientHost, bubbles: &[chatter::Bubble]) -> Vec<(usize, EntityRef)> {
    const REACH: f64 = 40.0;
    let Some((at, _)) = player(host).filter(|_| !bubbles.is_empty()) else { return Vec::new() };
    let near = host.client_session().client_level().and_then(|level| level.entities_in(host, at.map(|v| v - REACH), at.map(|v| v + REACH)));
    let speaker = |entity: EntityRef| {
        let name = entity.name(host)?;
        Some((bubbles.iter().position(|bubble| bubble.name == name)?, entity))
    };
    near.unwrap_or_default().into_iter().filter_map(speaker).collect()
}

fn nearest_beacon(host: &dyn ClientHost, state: &State, at: [f64; 3]) -> Option<&'static str> {
    const REACH: f64 = 25.0;
    let near = host.client_session().client_level()?.entities_in(host, at.map(|v| v - REACH), at.map(|v| v + REACH))?;
    let far = |entity: &EntityRef| entity.position(host).map(|[x, _, z]| (x - at[0]).hypot(z - at[2]));
    let beacons = near.into_iter().filter_map(|entity| Some((far(&entity)?, state.signs.beacon(entity.id())?)));
    beacons.min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, name)| name)
}

/// The nodes nearby that the held tool is for.
fn nodes(host: &dyn ClientHost, state: &State) -> Vec<[i32; 3]> {
    const REACH: f64 = 24.0;
    let held = host.local_held_stack(Hand::Main).and_then(|stack| stack.display_name_plain(host)).map(|name| items::clean(&feeds::clean(&name)));
    let (Some(held), Some((at, _))) = (held, player(host)) else { return Vec::new() };
    let near = host.client_session().client_level().and_then(|level| level.entities_in(host, at.map(|v| v - REACH), at.map(|v| v + REACH)));
    let node = |entity: EntityRef| {
        let (tool, down) = around::node(state.labels.get(&(entity.id() as i32))?)?;
        let [x, y, z] = entity.position(host).filter(|_| around::is_tool(&held, tool))?.map(|v| v.floor() as i32);
        Some([x, y - down, z])
    };
    near.unwrap_or_default().into_iter().filter_map(node).collect()
}

/// Clicks a place of the player's own inventory with no menu open.
fn press_own(host: &mut dyn ClientHost, slot: usize, button: MouseButton) -> Result<(), &'static str> {
    const FAILED: &str = "Open your inventory for that";
    let menu = host.local_player().and_then(|player| player.container_menu(host)).ok_or(FAILED)?;
    // The hotbar comes last in the inventory's window.
    let slot = if slot < 9 { slot + 36 } else { slot };
    if menu.click(host, &[MenuClick::Pickup { slot: Some(slot), button }]) { Ok(()) } else { Err(FAILED) }
}

/// Presses the bank button of the guild menu once it is there.
fn enter_guild_bank(host: &mut dyn ClientHost, state: &State) -> bool {
    const BANK: usize = 15;
    let Some(menu) = host.screen_menu().filter(|_| state.bag.title().ends_with(": Manage")) else { return false };
    let there = menu.slot(host, BANK).flatten().and_then(|stack| stack.display_name_plain(host)).is_some_and(|name| name.contains("Bank"));
    there && menu.click(host, &[MenuClick::Pickup { slot: Some(BANK), button: MouseButton::Left }])
}

/// The player's ears, a little under the top of the head.
fn ears(host: &dyn ClientHost) -> Option<[f64; 3]> {
    player(host).map(|([x, y, z], _)| [x, y + 1.6, z])
}

/// The sound of a marker or waypoint put on the map.
fn placed(host: &dyn ClientHost) {
    host.play_local_sound(&SoundPlay::ui("minecraft:entity.experience_orb.pickup").with_volume(0.4), 0);
}

fn hush(host: &dyn ClientHost, state: &mut State) {
    if let Some(sound) = state.saying.take() {
        sound.fade(host, 0.0, 3);
    }
}

fn ping(host: &dyn ClientHost, setting: &str) {
    if on(host, setting) {
        host.play_local_sound(&SoundPlay::ui("minecraft:block.note_block.pling"), 0);
    }
}

fn holds_healing(host: &dyn ClientHost) -> bool {
    host.local_held_stack(Hand::Main)
        .and_then(|stack| stack.display_name(host))
        .is_some_and(|name| {
            let name = feeds::clean(&name.plain());
            name.contains("Potion of Healing") || name.contains("Potions of Healing")
        })
}

/// Whether a spell key bound to the same input as the game's `mapping` is being pressed.
fn shares_spell_key(host: &dyn ClientHost, mapping: &str) -> bool {
    let binds = host.all_keybinds();
    let Some(game) = binds.iter().find(|b| b.owner.is_empty() && b.id == mapping) else {
        return false;
    };
    let held = host.modifiers().bits;
    SPELLS
        .iter()
        .filter_map(|id| host.mod_key(MOD_ID, id))
        .any(|(key, modifiers)| rules::pressed_by(&game.key, held, &key, modifiers.bits))
}

fn zoom(host: &dyn ClientHost, state: &State) -> f64 {
    const STEP: f64 = 1.25;
    (number(host, "zoom_by") * STEP.powf(state.zoomed)).clamp(1.0, 30.0)
}

fn zooms(host: &dyn ClientHost) -> bool {
    host.playing() && tooltip::held(host, settings::ZOOM_KEY)
}

fn testing(host: &dyn ClientHost) -> bool {
    host.setting_bool("test_anywhere").unwrap_or(false)
}

#[mod_api::horizon_mod]
impl Hooks for Wynntils {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        settings::register(r);
    }

    #[cfg(any())]
    fn register_hud_elements(&self, _: &RegistrationContext, event: &mut RegisterHudElementsEvent<'_>) {
        event.elements.push(HudElement::new(HUD, GuiLayerPlacement::Above(HOTBAR.into()), HOTBAR));
    }

    fn client_chat_received(&self, host: &mut dyn ClientHost, event: &mut ClientChatReceivedEvent<'_>) -> Flow {
        let mut state = self.state();
        if !state.on_wynncraft && !testing(host) {
            return Flow::Continue;
        }
        let message = feeds::bare(&event.message.plain());
        if event.overlay {
            let before = state.bar.mana;
            state.bar = rules::parse_action_bar(&message);
            if let (Some(before), Some(after)) = (before, state.bar.mana)
                && let Some(strength) = live::edge(before, after)
            {
                state.edge = Some((strength, host.millis()));
            }
            state.bar_age = 0;
            let now = host.millis();
            state.moves.told(spells::named(&message), now);
            if let Some(line) = spells::message(&message) {
                state.live.cast = Some((line, now + 1500));
            }
            return Flow::Continue;
        }
        match settings::chosen(host, "nicknames") {
            0 => {}
            how => drop(talk::reveal(event.message, how == 1)),
        }
        if on(host, "scripts") {
            talk::translate(event.message);
        }
        let from = talk::kind(event.message);
        if on(host, "chat_items") {
            share::reveal(event.message);
        }
        if on(host, "chat_unwrap") && from != talk::Kind::All {
            chatter::unwrap(event.message);
        }
        if on(host, "chat_bubbles") {
            state.chatter.says(event.message, from, host.millis());
        }
        let leader = styled::leader(&styled::coded(event.message));
        let own = std::mem::take(&mut state.own);
        state.party.hear(&message, leader, &own);
        let now = host.millis();
        let world = state.live.world.clone();
        state.live.bombs.hear(&message, &world, now);
        let line = feeds::clean(&message);
        state.live.banner.hear(&line, now);
        if line.contains("Type the price in emeralds") {
            state.price_asked = true;
        } else if line.contains("your chat input was canceled") {
            state.price_asked = false;
        }
        let asks = chat::asks_for_words(&line);
        state.asked |= asks;
        if line.contains("Type the item name")
            && let Some(name) = state.bag.market.take()
        {
            state.typing = Some((name, state.ticks + STALE_TICKS));
        }
        if on(host, "voices")
            && let Some(file) = voice::recording_in_chat(&line)
        {
            state.speaker.0 = voice::speaker_in_chat(line.trim()).unwrap_or_default().to_owned();
            ask_voice(host, &mut state, file);
        }
        if let Some(told) = state.raids.hear(&line, now).filter(|_| on(host, "raid_times")) {
            tell(host, &told);
        }
        if on(host, "raid_alerts")
            && let Some(word) = raid::alert(&line)
        {
            state.live.shout(word, now);
            ping(host, "alert_sound");
        }
        state.live.work.hear(&line, now);
        state.live.track.hear(&line);
        if let Some(told) = state.lootrun.hear(&line).filter(|_| on(host, "lootrun")) {
            tell(host, &told);
        }
        let alert = state.words.alert(&line).map(str::to_owned);
        if let Some(word) = alert {
            state.live.shout(&word, now);
            ping(host, "alert_sound");
        }
        if chat::is_direct(event.message, &own) {
            ping(host, "message_sound");
        }
        let repeated = state.said.as_ref().is_some_and(|(old, at)| *old == line && now < at + REPEAT);
        state.said = Some((line.clone(), now));
        if state.words.hides(&line)
            || repeated && !line.is_empty() && on(host, "hide_repeats")
            || on(host, "hide_greetings") && chat::is_greeting(&line)
            || on(host, "hide_level_ups") && chat::is_level_up(&line)
            || on(host, "hide_party_adverts") && chat::is_party_advert(&line)
        {
            event.cancelled = true;
        } else if on(host, "notices")
            && let Some(notice) = chat::notice(&line)
        {
            state.live.say(notice, now);
            event.cancelled = true;
        } else {
            if on(host, "chat_places") {
                chat::link_places(event.message);
            }
            if on(host, "mentions") && chat::mark_mentions(event.message, &own) {
                ping(host, "mention_sound");
            }
        }
        if !event.cancelled {
            state.chatter.hear(event.message);
            if on(host, "chat_copy") {
                chatter::copyable(event.message);
            }
        }
        if on(host, "chat_times") && !event.cancelled && !line.trim().is_empty() {
            let time = chat::time_of_day(chat::unix(), number(host, "clock_offset"));
            let mut style = TextStyle::default();
            style.color = Some("dark_gray".to_owned());
            let said = std::mem::replace(event.message, Text::literal(""));
            *event.message = Text::literal("").append(Text::literal(format!("{time} ")).with_style(style)).append(said);
        }
        state.own = own;
        if on(host, "chat_tabs") && !event.cancelled {
            let (tag, shown) = {
                // Says why a message to a channel didn't arrive.
                let answer = from == talk::Kind::All && state.ticks < state.answer_until;
                state.tabs.keep(event.message.clone(), from, asks || answer || line.trim().is_empty())
            };
            // The mod's own copy stands in for the line, as only its own lines can be taken away.
            event.cancelled = !shown || host.chat_line_tagged(&tag, event.message.clone()).is_ok();
        }
        Flow::Continue
    }

    /// Prices such as `2stx 5le`, written out for the trade market.
    fn client_chat(&self, host: &mut dyn ClientHost, event: &mut ClientChatEvent<'_>) -> Flow {
        let mut state = self.state();
        if std::mem::take(&mut state.price_asked)
            && on(host, "price_words")
            && let Some(price) = feeds::price(event.message)
        {
            *event.message = price.to_string();
        }
        if (state.on_wynncraft || testing(host))
            && on(host, "scripts")
            && let Some(written) = talk::write(event.message)
        {
            *event.message = written;
        }
        match state.fill(event.message) {
            Some(Ok(filled)) => *event.message = filled,
            Some(Err(long)) => {
                state.told.push(long.to_owned());
                event.cancelled = true;
                return Flow::Continue;
            }
            None => {}
        }
        if !std::mem::take(&mut state.asked)
            && (state.on_wynncraft || testing(host))
            && let Some(command) = state.channel.say(event.message)
        {
            state.answer_until = state.ticks + 20;
            // Sending comes back to the hooks, so the state is let go first.
            drop(state);
            event.cancelled = host.send_chat(&command).is_ok();
        }
        Flow::Continue
    }

    fn command(&self, host: &mut dyn ClientHost, event: &mut CommandEvent<'_>) -> Flow {
        let mut state = self.state();
        if !state.on_wynncraft && !testing(host) {
            return Flow::Continue;
        }
        if let Some(filled) = state.fill(event.command) {
            event.cancelled = true;
            match filled {
                // Sending comes back to this hook, so the state is let go first.
                Ok(filled) => {
                    drop(state);
                    let _ = host.send_chat(&format!("/{filled}"));
                }
                Err(long) => state.told.push(long.to_owned()),
            }
            return Flow::Continue;
        }
        let (verb, rest) = event.command.split_once(' ').unwrap_or((event.command, ""));
        let rest = rest.trim().to_owned();
        let ask = match verb {
            "pv" => Some(web::Ask::Player(if rest.is_empty() { state.own.clone() } else { rest })),
            "gv" if !rest.is_empty() => Some(web::Ask::Guild(rest)),
            "lootpools" => Some(web::Ask::Loot),
            "rankings" => Some(web::Ask::Board(rest)),
            _ => None,
        };
        if ask.is_some() {
            state.look_up = ask;
            event.cancelled = true;
            return Flow::Continue;
        }
        if let Some(channel) = event.command.strip_prefix("chat ").and_then(chat::Channel::named) {
            state.channel = channel;
            tell(host, &format!("You now talk to {}", channel.name()));
            event.cancelled = true;
            return Flow::Continue;
        }
        if let Some(order) = event.command.strip_prefix(chat::COMMAND).and_then(|rest| rest.strip_prefix(" go ")) {
            let at: Vec<i32> = order.split(' ').filter_map(|n| n.parse().ok()).collect();
            if let [x, y, z] = at[..] {
                let marker = Marker { at: [x, y, z], name: "Marked place".to_owned(), icon: world::icon("waypoint"), colour: 0xFF_FFFF };
                state.markers.retain(|m| m.at != marker.at);
                state.markers.push(marker);
                placed(host);
                let now = host.millis();
                state.live.say(format!("Marked {x}, {y}, {z}"), now);
                event.cancelled = true;
            }
            return Flow::Continue;
        }
        if let Some(order) = event.command.strip_prefix(chat::COMMAND).filter(|rest| rest.is_empty() || rest.starts_with(' ')) {
            if let Some(tab) = order.strip_prefix(" tab ").and_then(talk::named).filter(|_| on(host, "chat_tabs")) {
                open_tab(host, &mut state, tab);
                event.cancelled = true;
                return Flow::Continue;
            }
            if let Some(name) = order.strip_prefix(" page").filter(|rest| rest.is_empty() || rest.starts_with(' ')) {
                let answer = state.menu.bank.name(host, name);
                tell(host, &answer);
                event.cancelled = true;
                return Flow::Continue;
            }
            if let Some(typed) = order.strip_prefix(" want ") {
                state.menu.tools.load(host);
                let answer = state.menu.tools.shop.order(typed).unwrap_or_else(|| "No item by that name".to_owned());
                state.menu.tools.shop_changed(host);
                tell(host, &answer);
                event.cancelled = true;
                return Flow::Continue;
            }
            if let Some(typed) = order.strip_prefix(" emeralds ") {
                tell(host, &extras::convert(typed).unwrap_or_else(|| "Write a sum such as 5000 or 2stx 5le".to_owned()));
                event.cancelled = true;
                return Flow::Continue;
            }
            if let Some(rest) = order.strip_prefix(" path").filter(|rest| rest.is_empty() || rest.starts_with(' ')) {
                tell(host, &state.paths.order(rest));
                event.cancelled = true;
                return Flow::Continue;
            }
            if let Some((verb, name)) = order.trim().split_once(' ').filter(|(verb, _)| ["lastseen", "online"].contains(verb)) {
                let ask = if verb == "online" { web::Ask::Guild(name.trim().to_owned()) } else { web::Ask::Player(name.trim().to_owned()) };
                state.told_asked = ask.path().and_then(|path| state.menu.web.fetch(host, &path)).map(|token| (token, ask));
                if state.told_asked.is_none() {
                    tell(host, "The question could not be sent");
                }
                event.cancelled = true;
                return Flow::Continue;
            }
            let (verb, rest) = order.trim().split_once(' ').unwrap_or((order.trim(), ""));
            if ["remind", "calc", "build", "keep", "kept", "unkeep", "todo", "session", "near", "find"].contains(&verb) {
                event.cancelled = true;
                let answer = match verb {
                    "remind" => state.reminders.order(rest, host.millis()),
                    "calc" => handy::sum(rest).map_or_else(
                        || "Write a sum such as (3 + 4) * 2le".to_owned(),
                        |value| {
                            let money = Some(value).filter(|v| (64.0..1e15).contains(v)).map(|v| format!(" ({})", extras::emeralds(v as u64)));
                            format!("{rest} = {}{}", handy::plain(value), money.unwrap_or_default())
                        },
                    ),
                    "todo" => state.todo.order(rest),
                    "session" => state.session.told(state.live.killed, host.millis()),
                    "near" => match player(host).and_then(|(at, _)| Some((at, world::service(rest, at)?))) {
                        Some((from, found)) => {
                            let marker = Marker { at: found.at, name: found.name.to_owned(), icon: found.icon, colour: 0xFF_FFFF };
                            act(host, &mut state, Action::Mark(marker, true));
                            format!("{} is {:.0} blocks away, marked", found.name, world::distance(found.at, from))
                        }
                        None => "Name a service, such as blacksmith, market, identifier, potion or scribing".to_owned(),
                    },
                    "find" => {
                        let found = if rest.trim().is_empty() { Vec::new() } else { state.chatter.find(rest) };
                        for line in &found {
                            let _ = host.chat_line(Text::literal(line.as_str()));
                        }
                        format!("{} of the last messages have \"{}\"", found.len(), rest.trim())
                    }
                    "build" => state.menu.tools.build_order(host, rest),
                    _ => {
                        let mut shelf = handy::Shelf::load(&read(host, KEPT).unwrap_or_default());
                        match verb {
                            "keep" => match host.local_held_stack(Hand::Main).and_then(|stack| bag::shareable(host, &stack)) {
                                Some(item) if shelf.put(if rest.is_empty() { &item.name } else { rest }, share::encode(&item)) => {
                                    write(host, KEPT, &shelf.save());
                                    format!("{} is remembered with its rolls: /wynntils kept", item.name)
                                }
                                Some(_) => "No more items fit: /wynntils unkeep <name>".to_owned(),
                                None => "Hold identified gear, a tome or a charm".to_owned(),
                            },
                            "unkeep" if shelf.take(rest) => {
                                write(host, KEPT, &shelf.save());
                                format!("\"{rest}\" is forgotten")
                            }
                            "unkeep" => format!("Nothing is kept as \"{rest}\""),
                            _ => {
                                for (name, code) in &shelf.0 {
                                    let mut line = Text::literal(format!("{name}: {code}"));
                                    share::reveal(&mut line);
                                    let _ = host.chat_line(line);
                                }
                                format!("{} items kept; hover one for its rolls", shelf.0.len())
                            }
                        }
                    }
                };
                tell(host, &answer);
                return Flow::Continue;
            }
            if order.trim() == "count" {
                let held = host.local_held_stack(Hand::Main).and_then(|stack| stack.display_name_plain(host));
                let answer = held.map(|name| items::clean(&feeds::clean(&name))).map(|name| {
                    let count = state.bag.carried().get(&name).copied().unwrap_or(0);
                    format!("You carry {count} x {name}")
                });
                tell(host, &answer.unwrap_or_else(|| "Hold the item to count".to_owned()));
                event.cancelled = true;
                return Flow::Continue;
            }
            let answer = state.words.order(order).unwrap_or_else(|| words::USAGE.to_owned());
            tell(host, &answer);
            event.cancelled = true;
            return Flow::Continue;
        }
        // Sending comes back here, so the state is let go first.
        drop(state);
        if on(host, "aliases")
            && let Some(command) = chat::unalias(event.command)
        {
            event.cancelled = host.send_chat(&format!("/{command}")).is_ok();
        }
        Flow::Continue
    }

    fn customize_boss_event_progress(&self, host: &dyn ClientHost, event: &mut CustomizeBossEventProgressEvent<'_>) -> Flow {
        let state = self.state();
        if (state.on_wynncraft || testing(host)) && state.live.replaces(host, &styled::coded(&event.bar.name)) {
            event.cancelled = true;
            event.increment = 0;
        }
        Flow::Continue
    }

    fn gui_layer_pre(&self, host: &dyn ClientHost, event: &mut GuiLayerPreEvent<'_>) -> Flow {
        // In a cutscene the view belongs to another entity.
        if event.layer == "minecraft:crosshair" && on(host, "cutscene_cross") {
            let own = host.local_player().map(|player| player.entity());
            let watching = host.camera_entity().is_some_and(|camera| own.is_some_and(|own| own != camera));
            event.cancelled |= watching && (self.state().on_wynncraft || testing(host));
        }
        if event.layer == "minecraft:chat" && tooltip::held(host, settings::PEEK_KEY) {
            event.cancelled |= self.state().on_wynncraft || testing(host);
        }
        if event.layer == "minecraft:scoreboard_sidebar" {
            let state = self.state();
            // The mod then draws what else the sidebar says.
            let replaced = || state.board.rest(on(host, "tracker"), on(host, "goals"), on(host, "party_bars")).is_some();
            event.cancelled |= (state.on_wynncraft || testing(host)) && (on(host, "hide_sidebar") || replaced());
        }
        Flow::Continue
    }

    #[cfg(any())]
    fn client_http_response(&self, host: &mut dyn ClientHost, event: &mut ClientHttpResponseEvent<'_>) {
        let mut state = self.state();
        if state.voice.waiting == Some(event.token) {
            state.voice.waiting = None;
            if let Some(mut sound) = voice::decoded(event.outcome) {
                hush(host, &mut state);
                state.voice.plays(host.millis(), sound.length());
                let mut how = SoundPlay::ui("wynncraft_all_in_one:voice").with_volume(number(host, "voice_volume") as f32 / 100.0);
                how.source = SoundSource::Voice;
                state.speaker.1 = if on(host, "voice_from_npc") { speaker_place(host, &state) } else { None };
                if let (Some(place), Some(ear)) = (state.speaker.1, ears(host)) {
                    sound = sound.single();
                    how.relative = false;
                    how.attenuation = SoundAttenuation::Linear;
                    how.position = voice::placed(place, ear);
                }
                state.saying = host.play_local_pcm(&how, &sound.samples, sound.rate, sound.channels, 0, 0);
            }
        } else if state.menu.tools.trees.waiting.as_ref().is_some_and(|(token, _)| *token == event.token) {
            state.menu.tools.trees.answer(event.token, web::parsed(event.outcome));
        } else if let Some((_, others)) = state.mana_asked.take_if(|(token, _)| *token == event.token) {
            let answer = web::parsed(event.outcome);
            state.told_mana = answer.as_ref().map(|json| mana::read(json, &state.own, &others)).unwrap_or_default();
            let wait = match (answer.is_ok(), state.told_mana.is_empty()) {
                (false, _) => mates::TROUBLE_TICKS,
                (_, true) => mana::IDLE_TICKS,
                _ => mana::QUICK_TICKS,
            };
            state.next_mana = state.ticks + wait;
        } else if state.prices_asked == Some(event.token) {
            state.prices_asked = None;
            if let Ok(json) = web::parsed(event.outcome) {
                state.market.told = market::told(&json);
                state.next_prices = state.ticks + market::LIST_TICKS;
            }
        } else if state.owners_asked == Some(event.token) {
            state.owners_asked = None;
            if let Ok(json) = web::parsed(event.outcome) {
                owners::learn(&json);
            }
        } else if let Some((_, ask)) = state.told_asked.take_if(|(token, _)| *token == event.token) {
            let line = web::parsed(event.outcome).map_or_else(str::to_owned, |json| ask.told(&json));
            state.told.push(line);
        } else if state.places_asked == Some(event.token) {
            state.places_asked = None;
            match web::parsed(event.outcome) {
                Ok(json) => state.told_places = mates::places(&json, &state.own),
                Err(_) => {
                    state.told_places.clear();
                    state.next_places = state.ticks + mates::TROUBLE_TICKS;
                }
            }
        } else {
            state.menu.web.answer(event.token, event.outcome);
        }
    }

    fn render_player_pre(&self, host: &dyn ClientHost, event: &mut RenderPlayerPreEvent<'_>) -> Flow {
        if event.who.local {
            let mut state = self.state();
            (state.own_id, state.now) = (Some(event.player.id), host.millis());
        }
        // Wynncraft's NPCs are players too, with names no player can have.
        if event.who.local || !party::is_player_name(event.who.name) {
            return Flow::Continue;
        }
        let state = self.state();
        event.cancelled |= (state.on_wynncraft || testing(host))
            && match settings::chosen(host, "hide_players") {
                0 => state.words.hides_player(event.who.name),
                1 => state.words.hides_player(event.who.name) || state.live.in_war(),
                2 => true,
                _ => false,
            };
        Flow::Continue
    }

    fn render_worn_equipment(&self, host: &dyn ClientHost, event: &mut RenderWornEquipmentEvent<'_>) {
        /// Wynncraft's hats are potions worn on the head.
        const HAT: &str = "minecraft:potion";
        let whose = settings::chosen(host, "hide_armour");
        if whose == 0 || event.entity.kind != "minecraft:player" {
            return;
        }
        let state = self.state();
        let own = state.own_id == Some(event.entity.id);
        if !(state.on_wynncraft || testing(host)) || whose == 1 && !own || whose == 2 && own {
            return;
        }
        for slot in [EquipmentRenderSlot::Chest, EquipmentRenderSlot::Legs, EquipmentRenderSlot::Feet] {
            event.equipment.hide(slot, EquipmentRenderPart::Base);
        }
        // Another player's hat can't be told from a helmet here, so their heads stay.
        if own && host.local_equipment(EquipmentSlot::Head).is_some_and(|hat| hat.item().id(host) != HAT) {
            event.equipment.hide(EquipmentRenderSlot::Head, EquipmentRenderPart::Base);
        }
    }

    fn render_name_tag(&self, host: &dyn ClientHost, event: &mut RenderNameTagEvent<'_>) {
        let hide = event.kind == "minecraft:player" && on(host, "hide_names");
        event.visible &= !(hide && (self.state().on_wynncraft || testing(host)));
    }

    fn player_turn(&self, host: &dyn ClientHost, event: &mut PlayerTurnEvent) -> Flow {
        let mut state = self.state();
        if state.wheel.open() {
            state.wheel.moved([event.xo, event.yo]);
            event.cancelled = true;
        } else if zooms(host) {
            let by = zoom(host, &state);
            (event.xo, event.yo) = (event.xo / by, event.yo / by);
        }
        Flow::Continue
    }

    fn compute_fov(&self, host: &dyn ClientHost, event: &mut ComputeFovEvent) {
        let mut state = self.state();
        if zooms(host) {
            event.degrees /= zoom(host, &state) as f32;
        } else {
            state.zoomed = 0.0;
        }
    }

    fn mouse_scrolling(&self, host: &mut dyn ClientHost, event: &mut MouseScrollingEvent) -> Flow {
        if zooms(host) {
            let mut state = self.state();
            state.zoomed = (state.zoomed + event.scroll[1].signum()).clamp(-6.0, 6.0);
            event.cancelled = true;
        }
        Flow::Continue
    }

    fn camera_distance(&self, host: &dyn ClientHost, event: &mut CameraDistanceEvent<'_>) {
        let far = number(host, "mount_camera") as f32;
        let rides = || host.local_player().and_then(|player| player.entity().vehicle(host)).is_some();
        if far > 1.0 && (self.state().on_wynncraft || testing(host)) && rides() {
            event.distance *= far;
        }
    }

    fn render_hand(&self, host: &dyn ClientHost, event: &mut RenderHandEvent<'_, '_>) -> Flow {
        let mut state = self.state();
        if (state.on_wynncraft || testing(host)) && on(host, "still_swap") {
            event.render.equip = 0.0;
        }
        if event.render.hand == Hand::Main && (state.on_wynncraft || testing(host)) && state.moves.arm.is_some() {
            let now = host.millis();
            if !state.casting {
                state.moves.swung(event.render.swing, now);
            }
            let spells = on(host, "hand_spells");
            // The clicks of a cast swing the arm, which would shake the spell's own move.
            if spells && state.moves.casts(now) {
                event.render.swing = 0.0;
            }
            let pose = state.moves.weapon(now, spells, on(host, "hand_attacks"), on(host, "hand_idle"));
            if pose != ([0.0; 3], [0.0; 3]) || pose::moved(host) {
                pose::hand(host, event.render, pose);
            }
        }
        Flow::Continue
    }

    fn living_model_posed(&self, _: &dyn LoopContext, event: &mut LivingModelPosedEvent<'_>) {
        let state = self.state();
        if state.own_id == Some(event.entity.id) {
            state.moves.pose(event.model, state.now);
        }
    }

    fn sky_environment(&self, host: &dyn ClientHost, event: &mut SkyEnvironmentEvent) {
        let (time, weather) = (settings::chosen(host, "sky_time"), settings::chosen(host, "sky_weather"));
        if time == 0 && weather == 0 || !(self.state().on_wynncraft || testing(host)) {
            return;
        }
        event.day_time = [event.day_time, 0, 6000, 12_500, 18_000][time.min(4)];
        (event.rain, event.thunder) = match weather {
            1 => (0.0, 0.0),
            2 => (1.0, 0.0),
            3 => (1.0, 1.0),
            4 => {
                let at = player(host).map_or([0.0; 2], |([x, _, z], _)| [x, z]);
                around::weather(at, host.millis() as f64 / 1000.0).into()
            }
            _ => (event.rain, event.thunder),
        };
    }

    #[cfg(any())]
    fn render_non_living_pre(&self, host: &dyn ClientHost, event: &mut RenderNonLivingPreEvent<'_>) -> Flow {
        if event.kind == "minecraft:text_display" && on(host, "hide_signs") && self.state().signs.hides(event.entity.id) {
            event.cancelled = true;
            return Flow::Continue;
        }
        if event.kind == "minecraft:text_display"
            && let how @ 1.. = settings::chosen(host, "hide_hits")
            && let Some(text) = self.state().labels.get(&(event.entity.id as i32))
            && (how != 2 && trackers::damage(text).is_some() || how != 1 && matches!(feeds::label(text, ""), Some(feeds::Label::Kill { .. })))
        {
            event.cancelled = true;
            return Flow::Continue;
        }
        if event.kind == "minecraft:item_display" && on(host, "hide_signs") && on(host, "beams") {
            let state = self.state();
            let marked = state.quest.as_ref().is_some_and(|quest| state.dropped != Some(quest.at));
            event.cancelled = marked && state.signs.hides_beam(event.entity.id);
            return Flow::Continue;
        }
        if event.kind == "minecraft:item"
            && on(host, "flat_items")
            && (self.state().on_wynncraft || testing(host))
            && let Some(item) = &event.entity.item
            && let Some(stack) = &item.stack
        {
            event.cancelled = pose::lie(event.draw, stack, item.bob_offset);
        }
        Flow::Continue
    }

    fn render_level_stage(&self, host: &dyn ClientHost, event: &mut RenderLevelStageEvent<'_>) {
        if event.stage != RenderLevelStage::AfterWeather || !(self.state().on_wynncraft || testing(host)) {
            return;
        }
        let shown = scenery::Shown {
            smoke: on(host, "wynn_smoke"),
            roots: on(host, "roots_fog"),
            mist: on(host, "woods_mist"),
            void: on(host, "islands_void"),
        };
        let time = host.client_session().client_level().and_then(|level| level.day_time(host)).unwrap_or(6000);
        // Wrapped far apart, so the numbers stay exact and a jump is seen once in weeks.
        let seconds = (event.view.game_time.rem_euclid(24_000_000) as f64 + f64::from(event.view.partial_tick)) / 20.0;
        let mut quads = scenery::quads(event.view.camera, time, seconds, shown);
        let rings = self.state().rings.clone();
        if !rings.is_empty()
            && let Some(own) = host.local_player().map(|p| p.entity())
            && let (Some(now), Some(before)) = (own.position(host), own.previous_position(host))
        {
            let part = f64::from(event.view.partial_tick);
            quads.extend(rings::quads(std::array::from_fn(|i| before[i] + (now[i] - before[i]) * part), &rings));
        }
        let state = self.state();
        quads.extend(state.nodes.iter().flat_map(|at| around::cube(*at, 0xFFFF_FFFF)));
        quads.extend(state.paths.quads(event.view.camera));
        if !quads.is_empty() {
            let _ = event.draw.quads(&quads);
        }
        if on(host, "own_name")
            && host.camera_type() != CameraType::FirstPerson
            && let Some(own) = host.local_player().map(|player| player.entity())
            && let (Some(now), Some(before)) = (own.position(host), own.previous_position(host))
        {
            let part = f64::from(event.view.partial_tick);
            let [x, y, z]: [f64; 3] = std::array::from_fn(|i| before[i] + (now[i] - before[i]) * part);
            let _ = event.draw.text(&WorldText::new([x, y + 2.3, z], state.own.as_str(), 0xFFFF_FFFF, WorldDepth::Tested).background());
        }
        for (bubble, entity) in &state.speakers {
            let Some(bubble) = state.chatter.bubbles.get(*bubble) else { continue };
            let (Some(now), Some(before)) = (entity.position(host), entity.previous_position(host)) else { continue };
            let part = f64::from(event.view.partial_tick);
            let [x, y, z]: [f64; 3] = std::array::from_fn(|i| before[i] + (now[i] - before[i]) * part);
            for (row, line) in bubble.lines.iter().rev().enumerate() {
                // Above the name and Wynncraft's own label under it.
                let text = WorldText::new([x, y + 2.75 + row as f64 * 0.25, z], line.as_str(), bubble.colour, WorldDepth::Tested);
                let _ = event.draw.text(&text.background());
            }
        }
    }

    fn play_sound(&self, _: &dyn LoopContext, event: &mut PlaySoundEvent<'_>) {
        if event.starting && event.original.identifier.contains("wither_skeleton.hurt") {
            self.state().sorrow_heard = true;
        }
    }

    fn client_player_logging_out(&self, host: &mut dyn ClientHost, _: &mut ClientPlayerLoggingOutEvent) {
        let mut state = self.state();
        let mut old = std::mem::take(&mut *state);
        old.raids.world_changed(host.millis());
        let mut menu = Menu::default();
        menu.tools = old.menu.tools;
        // What the player chose outlives a change of world, and the pictures stay decoded.
        *state = State {
            bag: old.bag,
            seen: old.seen,
            files_read: old.files_read,
            waypoints: old.waypoints,
            deleted: old.deleted,
            markers: old.markers,
            gather: old.gather,
            unsaved: old.unsaved,
            live: old.live.kept(),
            silent: old.silent,
            raids: old.raids,
            channel: old.channel,
            words: old.words,
            market: old.market,
            lootrun: old.lootrun,
            wars: old.wars,
            paths: old.paths,
            reminders: old.reminders,
            todo: old.todo,
            session: old.session,
            tower_seen: old.tower_seen,
            menu,
            ..State::default()
        };
    }

    fn client_packet_body(&self, host: &mut dyn ClientHost, event: &mut ClientPacketBodyEvent<'_>) {
        let packet = event.packet.id.to_string();
        if quest::Board::wants(&packet) {
            self.state().board.hear(&packet, event.body);
        } else if matches!(packet.as_str(), "minecraft:remove_entities" | "minecraft:set_default_spawn_position") {
            let mut state = self.state();
            state.signs.hear(&packet, event.body);
        } else if packet == "minecraft:set_time" {
            let now = host.millis();
            self.state().live.pace.hear(event.body, now);
        } else if packet == "minecraft:set_entity_data" {
            let mut state = self.state();
            state.signs.light(event.body);
            let Some((entity, text)) = feeds::label_text(event.body) else { return };
            let now = host.millis();
            let own = std::mem::take(&mut state.own);
            state.live.label(entity, &text, &own, now);
            state.own = own;
            state.signs.label(entity, &text);
            if state.labels.len() >= MOST_LABELS {
                state.labels.clear();
            }
            state.labels.insert(entity, text);
        }
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        let sends = std::mem::take(&mut self.state().sends);
        for order in sends {
            // The game doesn't show the mod what the mod itself sends, so its own commands are tried first.
            let mut event = CommandEvent { command: &order, cancelled: false };
            let _ = self.command(host, &mut event);
            if !event.cancelled {
                let _ = host.send_chat(&format!("/{order}"));
            }
        }
        let mut state = self.state();
        state.ticks = state.ticks.wrapping_add(1);
        state.bar_age = state.bar_age.saturating_add(1);
        // A step comes in several packets, so it is read once a tick has brought none.
        if !std::mem::take(&mut state.board.changed) && state.ticks % 5 == 0 {
            let shown = on(host, "follow_quest");
            let tracked = state.board.tracked();
            let marker = tracked.as_ref().and_then(|t| t.marker.clone());
            state.quest = marker.or_else(|| state.signs.marker(tracked.as_ref().map(|t| t.name.as_str()))).filter(|_| shown);
            // Events count down in their text, which is no news.
            if let Some(new) = tracked.as_ref().filter(|t| t.kind != "World Event" && !t.task.is_empty())
                && state.tracked.as_ref() != Some(new)
                && state.on_wynncraft
                && on(host, "tracker_sound")
            {
                host.play_local_sound(&SoundPlay::ui("minecraft:entity.experience_orb.pickup").with_volume(0.4), 0);
            }
            state.tracked = tracked;
        }
        if state.ticks % 5 == 0 && (state.on_wynncraft || testing(host)) {
            self.live_tick(host, &mut state);
        }
        if state.ticks % 20 == 0 {
            let session = host.client_session();
            state.on_wynncraft = session
                .client_server()
                .and_then(|server| server.address)
                .is_some_and(|address| rules::is_wynncraft(&address));
            if !state.on_wynncraft {
                state.told_places.clear();
                state.told_mana.clear();
            }
            state.effects = if state.on_wynncraft {
                session
                    .client_tab_list()
                    .and_then(|tab| tab.footer)
                    .map(|footer| rules::parse_effects(&footer.plain()))
                    .unwrap_or_default()
            } else {
                Vec::new()
            };
        }
        if state.ticks % 100 == 0 && std::mem::take(&mut state.market.changed) {
            write(host, MARKET, &state.market.save());
        }
        let allowed = state.on_wynncraft || testing(host);
        if !on(host, "share_prices") {
            state.market.told.clear();
            state.market.forget_telling();
            state.next_prices = 0;
        } else if allowed && state.ticks % 20 == 0 {
            if state.ticks >= state.next_prices {
                state.next_prices = state.ticks + market::TROUBLE_TICKS;
                state.prices_asked = state.menu.web.fetch(host, &market::list_url());
            }
            if state.on_wynncraft
                && state.ticks >= state.next_telling
                && let Some(url) = state.market.telling()
            {
                state.next_telling = state.ticks + market::TELL_TICKS;
                let _ = state.menu.web.fetch(host, &url);
            }
        }
        if allowed && on(host, "voices") {
            let shown = host.client_session().client_titles().and_then(|titles| titles.action_bar);
            let (own, now) = (state.own.clone(), host.millis());
            let shown = shown.map(|text| text.plain()).unwrap_or_default();
            let file = state.voice.hear(&shown, &own, now).or_else(|| state.voice.tick(now));
            if let Some(file) = file {
                state.speaker.0 = state.voice.speaker().unwrap_or_default().to_owned();
                ask_voice(host, &mut state, file);
            }
            if let (Some(sound), Some(place), Some(ear)) = (state.saying, state.speaker.1, ears(host)) {
                sound.set_position(host, voice::placed(place, ear));
            }
            if on(host, "voice_continue") && host.playing() {
                state.voice.go_on(now);
            }
        }
        sneak(host, &mut state.voice);
        if !host.playing() {
            state.caster.abort();
        }
        if state.ticks % 2 == 0 {
            let lore = host.local_held_stack(Hand::Main).filter(|_| allowed).map(|stack| stack.lore(host));
            state.moves.arm = lore.and_then(|lore| pose::arm(&lore.iter().map(|line| line.plain()).collect::<Vec<_>>()));
            (state.moves.body, state.moves.idle) = (on(host, "body_attacks"), on(host, "body_idle"));
            state.moves.body_spells = on(host, "spell_poses");
        }
        if let Some(own) = host.local_player().map(|p| p.entity())
            && let (Some(now), Some(before)) = (own.position(host), own.previous_position(host))
        {
            let step = (now[0] - before[0]).hypot(now[2] - before[2]);
            state.moves.walk(step as f32);
            state.speed += (step * 20.0 - state.speed) * 0.2;
        }
        // Their clicks are for an open menu, when the player isn't "playing".
        if allowed {
            if state.ticks % 3 == 0 {
                state.bag.tick(host);
            }
            state.panel.tick(host);
            if state.to_guild_bank.is_some_and(|until| until < state.ticks) || state.to_guild_bank.is_some() && enter_guild_bank(host, &state) {
                state.to_guild_bank = None;
            }
            if let Some(item) = state.bag.shared.take() {
                let shown = format!("<{}>", item.name);
                state.shared.retain(|(old, _)| *old != shown);
                state.shared.push((shown.clone(), share::encode(&item)));
                state.typing = Some((format!("{shown} "), state.ticks + STALE_TICKS));
                host.close_screen();
            }
            if let Some(tab) = state.tabs.wanted.take() {
                open_tab(host, &mut state, tab);
            }
        }
        if allowed && host.playing() || host.mod_screen() == Some(MOD_ID) {
            self.menu_tick(host, &mut state);
        }
        let mut fresh = None;
        for (i, id) in SPELLS.iter().enumerate() {
            let clicked = host.consume_click(MOD_ID, id);
            let was_held = std::mem::replace(&mut state.held[i], host.is_down(MOD_ID, id));
            // Auto-repeat also counts as clicks: only a fresh press may cast.
            if clicked && !was_held {
                fresh = Some(i);
            }
        }
        let ready = on(host, "spell_keys") && allowed && host.playing();
        let down = state.held.map(|held| held && ready && on(host, "spell_hold"));
        let again = state.repeat.next(fresh, down);
        if let Some(spell) = fresh.or(again).filter(|_| ready)
            && let Some(weapon) = held_weapon(host)
            && state.caster.start(spell, weapon)
        {
            state.moves.cast(spell, host.millis());
        }
    }

    /// A spell key may be one the game uses too: with a weapon in hand the spell takes it. The
    /// game's action is dropped here, and the mod's own mapping still hears the press.
    fn key_mapping_pre(&self, host: &mut dyn ClientHost, event: &mut KeyMappingPreEvent<'_>) -> Flow {
        let allowed = self.state().on_wynncraft || testing(host);
        if event.pressed
            && allowed
            && on(host, "spell_keys")
            && shares_spell_key(host, event.mapping)
            && held_weapon(host).is_some()
        {
            event.cancelled = true;
        }
        if event.pressed && allowed && event.mapping == "key.drop" && self.state().bag.holds(host) {
            event.cancelled = true;
        }
        Flow::Continue
    }

    fn client_click_input(
        &self,
        host: &mut dyn ClientHost,
        event: &mut ClientClickInputEvent,
    ) -> Option<ClickInput> {
        let mut state = self.state();
        if (state.on_wynncraft || testing(host)) && on(host, "potion_guard") && (event.vanilla.use_clicks > 0 || event.vanilla.use_down) {
            let limit = number(host, "potion_guard_at") as f32 / 100.0;
            let full = state.bar_age < STALE_TICKS && state.bar.health.is_some_and(|h| h.fraction() >= limit);
            if full && !state.casting && holds_healing(host) {
                let now = host.millis();
                state.live.say("Potion saved: health is high".to_owned(), now);
                let mut input = event.vanilla;
                input.use_clicks = 0;
                input.use_down = false;
                return Some(input);
            }
        }
        if on(host, "trade_guard")
            && event.vanilla.use_clicks + event.vanilla.attack_clicks > 0
            && !state.casting
            && state.live.track.quiet_for(host.millis()).is_some_and(|quiet| quiet < FIGHT)
            && held_weapon(host).is_some()
            && sneaks_at_player(host)
        {
            let now = host.millis();
            state.live.say("No trades or duels while fighting".to_owned(), now);
            let mut input = event.vanilla;
            (input.use_clicks, input.attack_clicks) = (0, 0);
            (input.use_down, input.attack_down) = (false, false);
            return Some(input);
        }
        let swaps = match settings::chosen(host, "swap_clicks") {
            1 => state.moves.arm == Some(pose::Arm::Bow),
            2 => state.moves.arm.is_some(),
            _ => false,
        };
        if swaps && !state.casting && (state.on_wynncraft || testing(host)) && held_weapon(host).is_some() {
            let mut input = event.vanilla;
            std::mem::swap(&mut input.attack_clicks, &mut input.use_clicks);
            std::mem::swap(&mut input.attack_down, &mut input.use_down);
            let bow = state.moves.arm == Some(pose::Arm::Bow);
            if if bow { input.use_clicks } else { input.attack_clicks } > 0 {
                state.moves.strike(host.millis());
            }
            // A cast under way is `casting` from the next look on, below.
            if state.caster.weapon().is_none() {
                return Some(input);
            }
        }
        let clicks = if state.moves.arm == Some(pose::Arm::Bow) { event.vanilla.use_clicks } else { event.vanilla.attack_clicks };
        if clicks > 0 && !state.casting {
            state.moves.strike(host.millis());
        }
        if !event.held_repeat {
            // Switching items mid-combo would click with the wrong thing.
            if let Some(weapon) = state.caster.weapon()
                && held_weapon(host) != Some(weapon)
            {
                state.caster.abort();
            }
            state.casting = state.caster.weapon().is_some();
        }
        if !state.casting {
            return None;
        }
        // The player's own buttons rest during a cast, or they would break the combo.
        let mut input = event.vanilla;
        input.attack_clicks = 0;
        input.use_clicks = 0;
        input.attack_down = false;
        input.use_down = false;
        if !event.held_repeat {
            let interval = number(host, "click_ticks") as u32;
            match state.caster.tick(interval) {
                Some(Click::Left) => {
                    input.attack_clicks = 1;
                    input.miss_time = 0;
                }
                Some(Click::Right) => input.use_clicks = 1,
                None => {}
            }
        }
        Some(input)
    }

    /// The map is the mod's own screen, over which the game takes no steps by itself.
    fn movement_input(&self, host: &dyn ClientHost, event: &mut MovementInputEvent) {
        let state = self.state();
        if host.mod_screen() != Some(MOD_ID) || !state.menu.walks() || !on(host, "map_walk") || !(state.on_wynncraft || testing(host)) {
            return;
        }
        let held = |key: &str| matches!(host.mapping_physical_down(key), Ok(Some(true)));
        event.forward_key = held("key.forward");
        event.backward_key = held("key.back");
        event.left_key = held("key.left");
        event.right_key = held("key.right");
        event.jump = held("key.jump");
        event.sprint |= held("key.sprint");
    }

    /// Before the chat screen, so that its list of commands stays on top.
    fn screen_render_background(&self, host: &dyn ClientHost, event: &mut ScreenRenderBackgroundEvent<'_>) {
        let mut state = self.state();
        if event.screen.id == "chat" && (state.on_wynncraft || testing(host)) && on(host, "chat_tabs") {
            state.tabs.draw(event.draw, event.screen.mouse);
        }
    }

    fn screen_render_foreground(&self, host: &dyn ClientHost, event: &mut ScreenRenderForegroundEvent<'_>) {
        if let Some(mut state) = self.on_items(host) {
            state.bag.draw_screen(host, event.draw, event.screen);
            if let Some(name) = state.menu.bank.open_name() {
                let [x, y, ..] = event.screen.rect;
                event.draw.text(name, [x, y - 34.0], paint::GOLD, true);
            }
            let tick = state.ticks;
            if tick % 4 == 0
                && std::mem::replace(&mut state.looked, tick) != tick
                && let Some(title) = event.screen.title
            {
                let state = &mut *state;
                let title = title.plain();
                state.menu.bank.load(host);
                let stacks = state.bag.stacks();
                if title.contains("\u{CFFE8}\u{E011}") || title == "Search Results" {
                    for stack in stacks.iter().flatten() {
                        let lore: Vec<String> = stack.lore(host).iter().map(|line| line.plain()).collect();
                        if let (Some(price), Some(name)) = (market::listed(&lore), stack.display_name_plain(host)) {
                            state.market.saw(&name, &lore, price, market::today());
                        }
                    }
                }
                state.menu.bank.see(host, &title, &stacks, &mut state.live);
                state.panel.read(host, &title, stacks, &state.own, tick);
            }
        }
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        self.state().title_button = (event.screen.id == "title" && on(host, "title_support"))
            .then(|| support::draw_title(event.draw, event.screen.mouse));
        self.mark_chest(host, event);
        self.count_chest(host, event);
        self.count_reward(host, event);
        if let Some(mut state) = self.on_items(host) {
            let state = &mut *state;
            state.panel.draw(host, event.draw, event.screen, &mut state.seen, player(host), gui_scale(host));
        }
        self.with_menu(host, |state| {
            let Some((at, yaw)) = player(host) else { return };
            let markers = state.followed();
            let scene = Scene {
                waypoints: &state.waypoints,
                markers: &markers,
                gather: &state.gather,
                friends: &state.friends,
                tracked: state.tracked.as_ref().map(|t| t.name.as_str()),
                book: &state.panel.quests,
                at,
                yaw,
                gui_scale: gui_scale(host),
            };
            let notice = state.notice.as_ref().filter(|(_, until)| *until > state.ticks);
            let lists = Lists {
                party: &state.party,
                own: &state.own,
                deleted: !state.deleted.is_empty(),
                notice: notice.map(|(line, _)| line.as_str()),
                raids: &state.raids,
                carried: &state.carried,
                now: host.millis(),
            };
            state.menu.draw(&scene, &lists, &mut state.seen, host, event.draw, event.screen.mouse);
        });
    }

    fn screen_mouse_button_pressed_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        let used = self.with_menu(host, |state| {
            state.menu.pressed(host, event.screen.mouse, event.button, event.modifiers);
        });
        event.cancelled |= used.is_some();
        if event.screen.id == "chat" && event.button == 0 {
            let mut state = self.state();
            event.cancelled |= (state.on_wynncraft || testing(host)) && on(host, "chat_tabs") && state.tabs.pressed(event.screen.mouse);
        }
        if event.screen.id == "title"
            && event.button == 0
            && self.state().title_button.is_some_and(|rect| world::inside(rect, event.screen.mouse))
        {
            event.cancelled |= support::open(host);
        }
        if let Some(mut state) = self.on_items(host) {
            let now = state.ticks;
            event.cancelled |= state.panel.pressed(host, event.screen.mouse, event.button, event.modifiers, now)
                || state.bag.pressed(host, event.screen.mouse, event.button, event.modifiers);
        }
        Flow::Continue
    }

    fn screen_mouse_button_released_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
        self.with_menu(host, |state| state.menu.released());
        if let Some(mut state) = self.on_items(host) {
            event.cancelled |= state.panel.released(host);
        }
        Flow::Continue
    }

    fn screen_mouse_dragged_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseDraggedPreEvent<'_>) -> Flow {
        self.with_menu(host, |state| {
            state.menu.dragged(host, event.screen.mouse, event.button, event.delta);
        });
        if let Some(mut state) = self.on_items(host) {
            event.cancelled |= state.panel.dragged(host, event.delta);
        }
        Flow::Continue
    }

    fn screen_mouse_scrolled_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseScrolledPreEvent<'_>) -> Flow {
        self.with_menu(host, |state| state.menu.scrolled(event.screen.mouse, event.scroll[1], gui_scale(host)));
        if let Some(mut state) = self.on_items(host) {
            event.cancelled |= state.panel.scrolled(host, event.screen.mouse, event.scroll[1], gui_scale(host)) || state.bag.scrolled(host, event.scroll[1]);
        }
        Flow::Continue
    }

    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, event: &mut ScreenKeyPressedPreEvent<'_>) -> Flow {
        let used = self.with_menu(host, |state| state.menu.key(host, event.key, event.modifiers));
        event.cancelled |= used == Some(true);
        if let Some(mut state) = self.on_items(host) {
            let closes = bag::game_key(host, "key.inventory", event.key);
            event.cancelled |= state.panel.key(host, event.key, event.modifiers, closes) || state.bag.key(host, event.screen, event.key, event.modifiers);
        }
        Flow::Continue
    }

    fn screen_key_released_pre(&self, host: &dyn ClientHost, event: &mut ScreenKeyReleasedPreEvent<'_>) -> Flow {
        self.with_menu(host, |state| state.menu.key_released(event.key));
        Flow::Continue
    }

    fn screen_char_typed_pre(&self, host: &dyn ClientHost, event: &mut ScreenCharTypedPreEvent<'_>) -> Flow {
        let used = self.with_menu(host, |state| state.menu.typed(host, event.c));
        event.cancelled |= used == Some(true);
        if let Some(mut state) = self.on_items(host) {
            event.cancelled |= state.panel.typed(host, event.c) || state.bag.typed(host, event.c);
        }
        Flow::Continue
    }

    fn item_tooltip(&self, host: &dyn ClientHost, event: &mut ItemTooltipEvent<'_>) {
        if !(self.state().on_wynncraft || testing(host)) {
            return;
        }
        if event.advanced && on(host, "hide_technical") {
            event.lines.retain(|(line, _)| !tooltip::is_technical(&line.plain()));
        }
        let Some(name) = event.stack.display_name(host) else { return };
        let lines = std::mem::take(event.lines);
        let colours: Vec<u32> = lines.iter().map(|(_, colour)| *colour).collect();
        let mut lines: Vec<Text> = lines.into_iter().map(|(line, _)| line).collect();
        tooltip::adorn(host, &name, &mut lines);
        if on(host, "market_notes")
            && let Some(note) = self.state().market.note(&name.plain(), u64::try_from(event.stack.count()).unwrap_or(1), market::today())
        {
            lines.push(tooltip::text(note, "#aaaaaa"));
        }
        // Lines that weren't there keep their own colours.
        *event.lines = lines.into_iter().enumerate().map(|(i, line)| (line, colours.get(i).copied().unwrap_or(u32::MAX))).collect();
    }

    fn render_tooltip_pre(&self, host: &dyn ClientHost, event: &mut RenderTooltipPreEvent<'_>) -> Flow {
        if !(self.state().on_wynncraft || testing(host)) {
            return Flow::Continue;
        }
        if self.on_items(host).is_some_and(|state| state.panel.covers(host)) {
            event.cancelled = true;
            return Flow::Continue;
        }
        let Some(lines) = tooltip::only_text(event.elements) else { return Flow::Continue };
        let screen = [event.screen_width as f32, event.screen_height as f32];
        let mut sheet = Sheet::new(host, lines, event.stack);
        if let Some(stack) = event.stack.filter(|_| host.screen_menu().is_some() && tooltip::comparing(host)) {
            let mut sheets = self.state().bag.rivals(host, stack);
            if !sheets.is_empty() {
                if on(host, "compare_tags") {
                    sheet.tag(host, "Hovered");
                }
                sheets.push(sheet);
                tooltip::draw_row(event.draw, sheets, screen);
                event.cancelled = true;
                return Flow::Continue;
            }
        }
        if on(host, "tooltip_fit") && sheet.height() as f32 + 10.0 > screen[1] {
            tooltip::draw_fitted(event.draw, sheet, [event.place.x as f32, event.place.y as f32], screen);
            event.cancelled = true;
        }
        Flow::Continue
    }

    fn gui_layer_draw(&self, host: &dyn ClientHost, event: &mut GuiLayerDrawEvent<'_>) {
        if event.layer != HUD {
            return;
        }
        let mut state = self.state();
        let state = &mut *state;
        if !state.on_wynncraft && !testing(host) {
            return;
        }
        if tooltip::held(host, settings::PEEK_KEY) {
            state.chatter.draw(event.draw);
        }
        let height = event.draw.size()[1];
        let share = number(host, "hud_y") as f32 / 100.0;
        let mut y = (height * share).round();
        if let Some((at, yaw)) = player(host) {
            let markers = state.followed();
            let scene = Scene {
                waypoints: &state.waypoints,
                markers: &markers,
                gather: &state.gather,
                friends: &state.friends,
                tracked: state.tracked.as_ref().map(|t| t.name.as_str()),
                book: &state.panel.quests,
                at,
                yaw,
                gui_scale: gui_scale(host),
            };
            map::draw_world(host, event.draw, &scene);
            state.bag.draw_hotbar(host, event.draw);
            if on(host, "minimap")
                && let Some(below) = map::draw_minimap(host, event.draw, &scene, &mut state.seen)
            {
                y = y.max(below + 4.0);
            }
        }
        let fresh = state.bar_age < STALE_TICKS;
        let mut in_rows = false;
        if on(host, "party_bars")
            && let Some((at, _)) = player(host)
        {
            let members = state.party.members.as_deref().unwrap_or_default();
            let fellows = mates::fellows(state.board.party(), members);
            in_rows = fresh && fellows.iter().any(|fellow| fellow.name == state.own);
            let bar = if fresh { state.bar.clone() } else { ActionBar::default() };
            let guild = on(host, "guild_beacon");
            let mates: Vec<_> = state.friends.iter().filter(|mate| guild || !mate.guild).cloned().collect();
            y = mates::draw_rows(event.draw, y, &fellows, &mates, &state.own, &bar, &state.told_mana, at);
        }
        if on(host, "bars") && fresh && !in_rows {
            for (stat, colour) in [(state.bar.health, 0xFFD8_3A3A), (state.bar.mana, 0xFF2F_9FE0)] {
                if let Some(stat) = stat {
                    stat_bar(event.draw, y, stat, colour);
                    y += 14.0;
                }
            }
        }
        if on(host, "effects") {
            for effect in &state.effects {
                let line = format!("{} {}:{:02}", effect.name, effect.seconds / 60, effect.seconds % 60);
                let colour = if effect.seconds <= 10 { 0xFFFF_7070 } else { 0xFF00_0000 | effect.colour };
                event.draw.text(&line, [4.0, y], colour, true);
                y += 10.0;
            }
        }
        if on(host, "tracker") {
            if let Some(tracked) = &state.tracked {
                live::draw_tracker(event.draw, tracked);
            }
        }
        // The line one types chat in is in the same place.
        if on(host, "goals") && host.playing() {
            let end = state.live.goals_end(host, event.draw.size()[0]);
            live::draw_goals(event.draw, &state.board.goals(), end);
        }
        if !on(host, "hide_sidebar")
            && let Some(rest) = state.board.rest(on(host, "tracker"), on(host, "goals"), on(host, "party_bars"))
        {
            live::draw_sidebar(event.draw, &rest);
        }
        let now = host.millis();
        for (key, text) in [("raid_timer", state.raids.status(now)), ("raid_session", state.raids.session(now))] {
            if let Some(text) = text.filter(|_| on(host, key)) {
                event.draw.text(&text, [4.0, y], paint::GOLD, true);
                y += 10.0;
            }
        }
        if on(host, "lootrun") {
            for text in state.lootrun.status() {
                event.draw.text(&text, [4.0, y], 0xFFF0_D080, true);
                y += 10.0;
            }
        }
        let mut facts = Vec::new();
        if on(host, "clock") {
            facts.push(chat::time_of_day(chat::unix(), number(host, "clock_offset")));
        }
        if on(host, "speed") {
            facts.push(format!("{:.1} blocks a second", state.speed));
        }
        if on(host, "purse") {
            facts.push(extras::emeralds(u64::from(state.bag.money())));
        }
        for fact in facts {
            event.draw.text(&fact, [4.0, y], paint::GREY, true);
            y += 10.0;
        }
        if on(host, "todo") {
            for (done, line) in state.todo.lines() {
                event.draw.text(&line, [4.0, y], if done { 0xFF60_A060 } else { 0xFFF0_F0C0 }, true);
                y += 10.0;
            }
        }
        state.wheel.draw(event.draw, |key| state.words.command(key));
        for (what, have, want) in &state.tokens {
            let done = have >= want;
            event.draw.text(&format!("{what}: {have}/{want}"), [4.0, y], if done { 0xFF80_FF80 } else { 0xFFFF_FF80 }, true);
            y += 10.0;
        }
        if on(host, "chat_tabs") && state.tabs.tab != talk::Kind::All {
            let [width, height] = event.draw.size();
            let line = format!("Chat: {}", talk::name(state.tabs.tab));
            let wide = event.draw.text_width(&line);
            event.draw.text(&line, [width - wide - 4.0, height - 24.0], paint::GREY, true);
        }
        if let Some((strength, at)) = state.edge.filter(|(_, at)| at + EDGE > now && on(host, "cast_edge")) {
            live::draw_edge(event.draw, 0x00_47C9, strength * (1.0 - (now - at) as f32 / EDGE as f32));
        }
        if on(host, "war_count") && !state.wars.is_empty() {
            let since = chat::unix().saturating_sub(WEEK);
            let count = state.wars.iter().filter(|at| **at > since).count();
            event.draw.text(&format!("Wars in 7 days: {count}"), [4.0, y], 0xFFFF_90FF, true);
            y += 10.0;
        }
        state.live.draw_column(host, event.draw, y, now);
        state.live.draw_middle(host, event.draw, now);
        // The line one types chat in is in the same place.
        if host.playing() {
            if on(host, "ability_bars") {
                state.live.draw_gauges(event.draw);
            }
            if on(host, "xp_bar") && state.bar_age < STALE_TICKS {
                live::draw_xp(event.draw, &state.bar);
            }
        }
        if state.bar_age < STALE_TICKS
            && let Some(health) = state.bar.health
        {
            live::draw_low_health(host, event.draw, health, now);
        }
    }
}

fn stat_bar(draw: &mut dyn DrawContext, y: f32, stat: Stat, colour: u32) {
    share_bar(draw, y, &format!("{} / {} ({:.0}%)", stat.now, stat.max, stat.fraction() * 100.0), stat.fraction(), colour);
}

fn share_bar(draw: &mut dyn DrawContext, y: f32, label: &str, share: f32, colour: u32) {
    const WIDTH: f32 = 100.0;
    draw.fill([4.0, y, WIDTH + 2.0, 12.0], 0xA000_0000);
    draw.fill([5.0, y + 1.0, WIDTH * share.clamp(0.0, 1.0), 10.0], colour);
    let x = 5.0 + (WIDTH - draw.text_width(label)) / 2.0;
    draw.text(label, [x, y + 2.0], 0xFFFF_FFFF, true);
}
