// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! Puts stars in place of the game's list of servers, and does with the game's own screens and
//! buttons what is asked over them. The game keeps the list, asks the servers and joins them.
use super::{
    Game,
    fnr_dreams_camera::Pose,
    fnr_dreams_create as create,
    fnr_dreams_debris::Tile,
    fnr_dreams_layout::Layout,
    fnr_dreams_orbit::{Far, Orbit, Phase, Sky},
    fnr_dreams_worlds::{FROM_TITLE, PATIENCE},
};
use horizon_client::{
    lan::discovery::LanGame,
    multiplayer::{self, Ping, Screen},
    text::Text,
    title::{Action, Mode, Title},
};
use horizon_protocol::servers::{self as saved, ServerEntry};
use mod_dreamsmenu::{
    lang::game as words,
    worlds::{
        self, icons,
        servers::{self as panel, Ask, Panel, Scene, Server, Status, names},
    },
};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

/// Whether the player had the list open last.
static LISTED: AtomicBool = AtomicBool::new(false);
/// A new list doesn't know the worlds on the local network at first; they tell of themselves this often at least.
const LAN_KEPT: Duration = Duration::from_secs(4);
const RECENT: usize = 3;
/// The game's buttons on its screens for servers.
const JOIN: &str = "button-40";
const DIRECT: &str = "button-41";
const ADD: &str = "button-42";
const EDIT: &str = "button-43";
const DELETE: &str = "button-44";
const REFRESH: &str = "button-45";
const DONE: &str = "button-50";
const CANCELS: [&str; 3] = ["button-51", "button-53", "button-59"];
const CONNECT: &str = "button-52";
const ERASE: &str = "button-58";
const PACKS: &str = "button-60";

type Pictures = HashMap<String, Arc<Vec<u8>>>;

pub struct Servers {
    pub orbit: Orbit,
    shown: Arc<Vec<Server>>,
    stars: Vec<Far>,
    /// The list is shown.
    listed: bool,
    /// The key of the server the card is about.
    selected: Option<String>,
    panel: Option<Panel>,
    /// The place of the server to select once the list is there again.
    selects: Option<usize>,
    /// Where to go at the dive's end, and what that is called.
    joins: Option<Action>,
    flies_to: String,
    /// The game was told to join, and hasn't shown its list since.
    is_joining: bool,
    /// The game was away from its title, on the way to a server.
    away: bool,
    lan: Vec<(LanGame, Instant)>,
    /// The last answers, for while a new list asks again.
    answers: HashMap<String, Ping>,
    /// Whose pictures are drawn, and those that were given.
    wanted: HashSet<String>,
    given: Pictures,
    /// The game's list couldn't be saved, and that was said.
    failed: bool,
}

/// Begins the scene if the list of servers was opened.
pub fn begin(title: Option<&Title>, room: &Layout, pose: Pose, tiles: &[Tile]) -> Option<Servers> {
    let title = title.filter(|_| worlds::wanted())?;
    let Mode::Multiplayer(screen @ Screen::List { .. }) = &title.mode else { return None };
    icons::forget();
    let falls = FROM_TITLE.load(Ordering::Relaxed);
    let mut scene = Servers {
        orbit: Orbit::new(room, pose, Sky::Servers(&[]), tiles.to_vec(), falls),
        shown: Arc::default(),
        stars: Vec::new(),
        listed: LISTED.load(Ordering::Relaxed),
        selected: None,
        panel: None,
        selects: None,
        joins: None,
        flies_to: String::new(),
        is_joining: false,
        away: false,
        lan: Vec::new(),
        answers: HashMap::new(),
        wanted: HashSet::new(),
        given: HashMap::new(),
        failed: false,
    };
    scene.read(screen);
    if scene.listed {
        scene.select_first();
    }
    Some(scene)
}

/// Follows the game's screen and does what was asked. False once the scene is over.
pub fn serve(game: &mut Game<'_>, scene: &mut Servers, loads: bool) -> bool {
    let asks = panel::take_asks();
    game.settle_title_mode();
    if loads || game.title.is_none() {
        scene.away |= game.title.is_none();
        scene.orbit.load();
        return loads && scene.orbit.focused.is_some();
    }
    if !worlds::wanted() {
        return false;
    }
    if let Some(title) = game.title.as_mut().filter(|_| scene.is_joining)
        && let Mode::Error { message, alert: None, .. } = &title.mode
    {
        // Said among the stars, as the game's own screen for it leads out of them.
        worlds::say(message.clone());
        title.open_multiplayer();
        scene.stop();
    }
    if std::mem::take(&mut scene.away) {
        // It was given up before the server's world came.
        scene.stop();
    }
    if !scene.follow(game) {
        return scene.leaves(game);
    }
    if scene.orbit.phase() == Phase::Done {
        if let Some(title) = &mut game.title {
            title.set_mode(Mode::Main);
        }
        return true;
    }
    for ask in asks {
        scene.answer(game, ask);
    }
    // The panel comes up in the same frame as the game's screen under it.
    game.settle_title_mode();
    if !scene.follow(game) {
        return scene.leaves(game);
    }
    scene.go();
    if scene.orbit.phase() == Phase::Loading && scene.orbit.phase_time() > PATIENCE {
        worlds::say(words("multiplayer.status.cannot_connect"));
        scene.stop();
    }
    if scene.orbit.is_launched() && let Some(action) = scene.joins.take() {
        scene.orbit.load();
        scene.is_joining = true;
        if let Err(e) = join(game, action) {
            eprintln!("dreamsmenu: the server can't be joined: {e}");
            worlds::say(words("multiplayer.status.cannot_connect"));
            scene.stop();
        }
    }
    true
}

fn join(game: &mut Game<'_>, action: Action) -> Result<(), Box<dyn std::error::Error>> {
    let Action::Connect { address, lan, realm, server_name } = action else { return Ok(()) };
    // Back from there the player is among the stars already.
    FROM_TITLE.store(false, Ordering::Relaxed);
    let name = game.options.player_name();
    game.connect_server_with_options(&address, &name, None, lan, realm, server_name.as_deref())
}

impl Servers {
    /// The game's title isn't there, as it is on the way to a server.
    pub fn is_away(&mut self) {
        self.away = true;
    }

    /// Takes over what the game's screen has. False on a screen that isn't about the servers.
    fn follow(&mut self, game: &mut Game<'_>) -> bool {
        let Some(title) = &mut game.title else { return false };
        let last = title.last_server.clone();
        let saves = title.saves.clone();
        let Mode::Multiplayer(screen) = &mut title.mode else { return false };
        let typed = panel::typed().filter(|_| self.panel.is_some());
        let mut failed = false;
        let now = match screen {
            Screen::List { save_error, .. } => {
                self.is_joining = false;
                failed = *save_error;
                self.read(screen);
                None
            }
            Screen::Edit { index, name, address, packs, save_error, .. } => {
                if let (Some([typed_name, typed_address]), Some(Panel::Form { .. })) = (typed, &self.panel) {
                    (*name, *address) = (typed_name, typed_address);
                }
                failed = *save_error;
                Some(Panel::Form { edits: index.is_some(), name: name.clone(), address: address.clone(), packs: *packs })
            }
            Screen::Direct { address } => {
                let recent = match &self.panel {
                    Some(Panel::Direct { recent, .. }) => {
                        if let Some([_, typed]) = typed {
                            *address = typed;
                        }
                        recent.clone()
                    }
                    _ => {
                        if address.is_empty() {
                            address.clone_from(&last);
                        }
                        recent(&saves)
                    }
                };
                Some(Panel::Direct { address: address.clone(), recent })
            }
            Screen::ConfirmDelete { name, .. } => {
                let shown = self.picked().map(|i| self.shown[i].name.clone());
                Some(Panel::Delete { name: shown.unwrap_or_else(|| name.clone()) })
            }
            _ => return false,
        };
        self.panel = now;
        if failed && !std::mem::replace(&mut self.failed, failed) {
            worlds::say(words("horizon.multiplayer.save_failed"));
        }
        self.failed = failed;
        true
    }

    /// Goes back up to the title, or ends for another screen.
    fn leaves(&mut self, game: &Game<'_>) -> bool {
        (self.panel, self.selected, self.joins) = (None, None, None);
        if !game.title.as_ref().is_some_and(|t| matches!(t.mode, Mode::Main)) {
            return false;
        }
        FROM_TITLE.store(true, Ordering::Relaxed);
        self.orbit.rise();
        self.orbit.phase() != Phase::Done
    }

    /// Takes the servers as the game has them now.
    fn read(&mut self, screen: &Screen) {
        let Screen::List { servers, pings, icons: pictures, lan, .. } = screen else { return };
        let now = Instant::now();
        for game in lan.games() {
            match self.lan.iter_mut().find(|(known, _)| known.address == game.address) {
                Some(known) => *known = (game, now),
                None => self.lan.push((game, now)),
            }
        }
        self.lan.retain(|(_, seen)| now - *seen < LAN_KEPT);
        let keys = names::keys(servers.iter().map(|s| s.ip.as_str()));
        let unnamed = words("selectServer.defaultName");
        {
            let pings = pings.lock().unwrap_or_else(|e| e.into_inner());
            for (address, ping) in pings.iter().filter(|(_, ping)| !matches!(ping, Ping::Pinging)) {
                self.answers.insert(address.clone(), ping.clone());
            }
        }
        let mut shown: Vec<_> = servers.iter().zip(keys).map(|(entry, key)| server(entry, key, self.answers.get(&entry.ip), &unnamed)).collect();
        shown.extend(self.lan.iter().map(|(game, _)| Server {
            key: format!("lan:{}", game.address),
            name: game.motd.clone(),
            address: game.address.clone(),
            shown: game.shown_address(),
            lan: true,
            status: Status::Online,
            ..Server::default()
        }));
        self.shown = Arc::new(shown);
        self.give(&pictures.lock().unwrap_or_else(|e| e.into_inner()));
        if let Some(i) = self.selects.take() {
            let saved = servers.len();
            self.selected = saved.checked_sub(1).map(|last| self.shown[i.min(last)].key.clone());
        }
        // They stay where they are during a flight into one.
        if matches!(self.orbit.phase(), Phase::Launch | Phase::Loading) {
            return;
        }
        let stars: Vec<_> = self.shown.iter().map(|s| Far { key: s.key.clone(), address: s.address.clone(), lan: s.lan }).collect();
        if stars != self.stars {
            self.orbit.set(Sky::Servers(&stars), None);
            self.stars = stars;
        }
        if self.picked().is_none() {
            self.selected = None;
        }
    }

    /// Gives the servers' pictures to be drawn, those that changed as well.
    fn give(&mut self, pictures: &Pictures) {
        for key in icons::take_asked() {
            if let Some(address) = key.strip_prefix(icons::SERVER) {
                self.given.remove(address);
                self.wanted.insert(address.to_owned());
            }
        }
        for address in &self.wanted {
            let Some(picture) = pictures.get(address) else { continue };
            if !self.given.get(address).is_some_and(|given| Arc::ptr_eq(given, picture)) {
                icons::bring(format!("{}{address}", icons::SERVER), picture.to_vec());
                self.given.insert(address.clone(), picture.clone());
            }
        }
    }

    /// The place of the selected one among the stars.
    fn picked(&self) -> Option<usize> {
        let key = self.selected.as_ref()?;
        self.shown.iter().position(|s| s.key == *key)
    }

    fn select_first(&mut self) {
        self.selected = self.shown.first().map(|s| s.key.clone());
    }

    /// Gives up the way to a server.
    fn stop(&mut self) {
        self.joins = None;
        if !self.listed {
            self.selected = None;
        }
        self.orbit.see_all();
    }

    /// Brings the camera to what the screen is about.
    fn go(&mut self) {
        let goal = match &self.panel {
            Some(Panel::Form { edits: false, .. }) => Some(self.stars.len()),
            Some(Panel::Direct { .. }) => Some(self.stars.len() + 1),
            _ => self.picked(),
        };
        match (goal, self.orbit.phase()) {
            (Some(i), Phase::Overview | Phase::Focus) if self.orbit.focused != Some(i) => self.orbit.focus(i),
            (None, Phase::Focus) => self.orbit.see_all(),
            _ => {}
        }
    }

    fn answer(&mut self, game: &mut Game<'_>, ask: Ask) {
        let settled = matches!(self.orbit.phase(), Phase::Overview | Phase::Focus);
        match ask {
            Ask::Back => match self.orbit.phase() {
                Phase::Focus => self.selected = None,
                Phase::Launch => {
                    self.stop();
                    press(game, &CANCELS);
                }
                Phase::Overview | Phase::Falling => self.orbit.rise(),
                _ => {}
            },
            _ if !settled => {}
            Ask::List => {
                self.listed = !self.listed;
                LISTED.store(self.listed, Ordering::Relaxed);
                self.selected = None;
                if self.listed {
                    self.select_first();
                }
            }
            Ask::Zoom(steps) => self.orbit.zoom(steps as f32),
            Ask::Select(key) => self.selected = Some(key),
            Ask::Join(key) => {
                let Some(i) = self.shown.iter().position(|s| s.key == key) else { return };
                let name = self.shown[i].name.clone();
                if choose(game, &self.shown[i]) {
                    let pressed = press(game, &[JOIN]);
                    self.launch(pressed, i, name);
                }
            }
            Ask::Add => {
                press(game, &[ADD]);
            }
            Ask::Direct => {
                press(game, &[DIRECT]);
            }
            Ask::Edit => self.press_picked(game, EDIT),
            Ask::Delete => self.press_picked(game, DELETE),
            Ask::Move(down) => {
                if let Some(i) = self.picked() {
                    self.move_to(game, i, if down { i + 1 } else { i.saturating_sub(1) });
                }
            }
            Ask::MoveTo(key, to) => {
                if let Some(i) = self.shown.iter().position(|s| s.key == key) {
                    self.move_to(game, i, to);
                }
            }
            Ask::Refresh => {
                self.answers.clear();
                press(game, &[REFRESH]);
            }
            Ask::Save => {
                self.selects = match &self.panel {
                    Some(Panel::Form { edits: true, .. }) => self.picked(),
                    // A new one is the last.
                    _ => self.listed.then_some(usize::MAX),
                };
                press(game, &[DONE]);
                if game.title.as_ref().is_some_and(|t| matches!(t.mode, Mode::Multiplayer(Screen::Edit { save_error: true, .. }))) {
                    self.selects = None;
                }
            }
            Ask::Packs => {
                press(game, &[PACKS]);
            }
            Ask::Connect => {
                let hides = game.settings.file.bool("hideServerAddress");
                let pressed = press(game, &[CONNECT]);
                if let Some(Action::Connect { address, .. }) = &pressed {
                    let name = if hides { words("selectServer.hiddenAddress") } else { address.clone() };
                    self.launch(pressed, self.stars.len() + 1, name);
                }
            }
            Ask::Cancel => {
                press(game, &CANCELS);
            }
            Ask::Erase => {
                self.selects = self.picked().filter(|_| self.listed);
                press(game, &[ERASE]);
            }
        }
    }

    fn launch(&mut self, pressed: Option<Action>, i: usize, name: String) {
        if let Some(action @ Action::Connect { .. }) = pressed {
            (self.joins, self.flies_to) = (Some(action), name);
            self.orbit.launch_into(i);
        }
    }

    fn press_picked(&mut self, game: &mut Game<'_>, button: &str) {
        if let Some(i) = self.picked() && choose(game, &self.shown[i]) {
            press(game, &[button]);
        }
    }

    /// Moves a saved server among the others, a place at a time as the game does.
    fn move_to(&mut self, game: &mut Game<'_>, from: usize, to: usize) {
        let count = self.shown.iter().filter(|s| !s.lan).count();
        if from >= count || to >= count || !choose(game, &self.shown[from]) {
            return;
        }
        let Some(title) = &mut game.title else { return };
        for _ in 0..from.abs_diff(to) {
            title.multiplayer_move_selected(to > from);
        }
        self.selects = Some(to);
    }

    /// Tells the mod what is to be written over the stars.
    pub fn tell(&mut self, hides: bool, aspect: f32, gui: [f32; 2]) {
        self.orbit.aside = if self.listed && matches!(self.panel, None | Some(Panel::Delete { .. })) { 0.0 } else { 1.1 };
        let hovered = self.orbit.hovered.and_then(|i| Some((i, self.orbit.label(i, aspect, gui)?)));
        let address = panel::typed().map(|[_, address]| address);
        panel::show(Some(Scene {
            phase: match self.orbit.phase() {
                Phase::Overview => worlds::Phase::Overview,
                Phase::Focus => worlds::Phase::Focus,
                Phase::Launch | Phase::Loading => worlds::Phase::Launch,
                _ => worlds::Phase::Flying,
            },
            servers: self.shown.clone(),
            hovered,
            over_focused: self.orbit.over_focused,
            launch: self.orbit.dive(),
            flies_to: self.flies_to.clone(),
            listed: self.listed,
            selected: self.selected.clone(),
            hides,
            panel: self.panel.clone(),
            valid: address.is_some_and(|address| saved::is_valid_address(address.trim())),
        }));
    }
}

fn press(game: &mut Game<'_>, ids: &[&str]) -> Option<Action> {
    create::press(game, ids, None)
}

/// Selects a server in the game's list.
fn choose(game: &mut Game<'_>, server: &Server) -> bool {
    let Some(Mode::Multiplayer(Screen::List { servers, selected, lan, .. })) = game.title.as_mut().map(|t| &mut t.mode) else {
        return false;
    };
    let place = if server.lan {
        lan.games().iter().position(|game| game.address == server.address).map(|i| servers.len() + i)
    } else {
        names::keys(servers.iter().map(|s| s.ip.as_str())).iter().position(|key| *key == server.key)
    };
    *selected = place;
    place.is_some()
}

/// The addresses last gone to without saving them.
fn recent(saves: &Path) -> Vec<String> {
    let (_, hidden) = saved::load_all(&multiplayer::servers_file(saves));
    let mut recent: Vec<String> = Vec::new();
    for entry in hidden {
        if !entry.ip.is_empty() && !recent.contains(&entry.ip) {
            recent.push(entry.ip);
        }
    }
    recent.truncate(RECENT);
    recent
}

fn server(entry: &ServerEntry, key: String, answer: Option<&Ping>, unnamed: &str) -> Server {
    let mut server = Server {
        key,
        name: names::display(&entry.name, &entry.ip, unnamed),
        address: entry.ip.clone(),
        shown: entry.ip.clone(),
        ..Server::default()
    };
    let mut says = |motd: &Text, players: Option<(i64, i64)>, list: &[Text]| {
        server.motd = pieces(motd);
        server.players = players.map(|(on, most)| [on, most]);
        server.names = list.iter().map(Text::plain).collect();
    };
    match answer {
        None | Some(Ping::Pinging) => {}
        Some(Ping::Ok { motd, players, player_list, ms, version }) => {
            says(motd, *players, player_list);
            (server.status, server.ms, server.version) = (Status::Online, Some(*ms as u64), version.clone());
        }
        Some(Ping::Incompatible { motd, players, player_list, version }) => {
            says(motd, *players, player_list);
            (server.status, server.version) = (Status::OtherVersion, version.plain());
        }
        Some(Ping::Failed(_) | Ping::Unresolved) => server.status = Status::Unreachable,
    }
    server
}

fn pieces(text: &Text) -> Vec<panel::look::Piece> {
    text.resolved().spans.iter().map(|span| (span.text.clone(), span.style.color.map(|c| c | 0xFF00_0000))).collect()
}
