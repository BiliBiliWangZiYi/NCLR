//! Everything the mod does, without the game: the waypoints, the two screens, the labels and the
//! death waypoints. The hooks in `lib.rs` hand it plain data and draw what it answers.

pub const OVERWORLD: &str = "minecraft:overworld";
pub const NETHER: &str = "minecraft:the_nether";
pub const END: &str = "minecraft:the_end";

/// The colours a waypoint can have: Minecraft's text colours and a brown.
pub const PALETTE: [u32; 16] = [
    0xFF5555, 0xFFAA00, 0xFFFF55, 0x55FF55, 0x00AA00, 0x55FFFF, 0x00AAAA, 0x5555FF, 0x0000AA,
    0xAA00AA, 0xFF55FF, 0xFFFFFF, 0xAAAAAA, 0x555555, 0xAA5500, 0x000000,
];

/// A death waypoint's colour, and how many the mod keeps: the oldest goes.
const DEATH_COLOR: u32 = 0xFF5555;
const DEATH_MAX: usize = 5;

const NAME_MAX: usize = 32;
const COORD_MAX: usize = 9;
const LINE: f32 = 10.0;
const ROW: f32 = 24.0;

const INK: u32 = 0xFFFFFF;
const MUTED: u32 = 0xAAAAAA;
const ERROR: u32 = 0xFF5555;
const SHADE: u32 = 0xA000_0000;
const PANEL: u32 = 0xE010_1018;
const PANEL_EDGE: u32 = 0xFF50_5064;
const BUTTON: u32 = 0xFF34_3442;
const BUTTON_HOVER: u32 = 0xFF4E_4E66;
const BUTTON_ON: u32 = 0xFF3C_6E46;
const FIELD: u32 = 0xFF00_0000;
const FIELD_EDGE: u32 = 0xFF70_7070;
const FIELD_FOCUS: u32 = 0xFFFF_FFFF;
const ROW_BG: u32 = 0x3000_0000;
const LABEL_BG: u32 = 0x9000_0000;

/// One waypoint. `pos` is a block position; `color` is `0xRRGGBB`.
#[derive(Clone, Debug, PartialEq)]
pub struct Waypoint {
    pub name: String,
    pub pos: [i32; 3],
    pub dimension: String,
    pub color: u32,
    pub hidden: bool,
    /// Made by a death: the oldest of these go, unless renamed.
    pub death: bool,
}

/// A dimension and a block, as the game keeps the last death.
pub type Spot = (String, [i32; 3]);

/// Where the player is, as the hooks read it.
#[derive(Clone, Debug, PartialEq)]
pub struct Here {
    pub pos: [f64; 3],
    pub dimension: String,
}

/// What a hook draws, in GUI pixels: a filled `[x, y, w, h]` in ARGB, or a
/// line of text at its top left in RGB, with or without a shadow.
#[derive(Clone, Debug, PartialEq)]
pub enum Draw {
    Fill([f32; 4], u32),
    Text(String, [f32; 2], u32, bool),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    All,
    Overworld,
    Nether,
    End,
}

impl Filter {
    pub const ALL: [Filter; 4] = [Filter::All, Filter::Overworld, Filter::Nether, Filter::End];

    pub fn label(self) -> &'static str {
        match self {
            Filter::All => "All",
            Filter::Overworld => "Overworld",
            Filter::Nether => "Nether",
            Filter::End => "End",
        }
    }

    pub fn matches(self, dimension: &str) -> bool {
        match self {
            Filter::All => true,
            Filter::Overworld => dimension == OVERWORLD,
            Filter::Nether => dimension == NETHER,
            Filter::End => dimension == END,
        }
    }
}

/// The editor's text fields.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Name,
    X,
    Y,
    Z,
}

impl Field {
    const ORDER: [Field; 4] = [Field::Name, Field::X, Field::Y, Field::Z];

    fn step(self, back: bool) -> Field {
        let at = Field::ORDER.iter().position(|&f| f == self).unwrap_or(0);
        let n = Field::ORDER.len();
        Field::ORDER[if back { (at + n - 1) % n } else { (at + 1) % n }]
    }
}

/// The create / edit form. `index` is the waypoint being edited, None for a
/// new one; `from_list` says Cancel and Save go back to the list.
#[derive(Clone, Debug, PartialEq)]
pub struct Editor {
    pub index: Option<usize>,
    pub name: String,
    pub coords: [String; 3],
    pub dimension: String,
    pub color: u32,
    pub hidden: bool,
    pub focus: Field,
    pub from_list: bool,
    pub error: Option<String>,
    /// The name is the suggested one, untouched: typing replaces it.
    pub suggested: bool,
}

impl Editor {
    fn field(&mut self, field: Field) -> &mut String {
        match field {
            Field::Name => &mut self.name,
            Field::X => &mut self.coords[0],
            Field::Y => &mut self.coords[1],
            Field::Z => &mut self.coords[2],
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Mode {
    Closed,
    List,
    Edit(Editor),
}

/// What a click on the screen does.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    NewWaypoint,
    Filter(Filter),
    Toggle(usize),
    Edit(usize),
    Delete(usize),
    Focus(Field),
    Color(u32),
    CycleDimension,
    ToggleHidden,
    Here,
    Save,
    Cancel,
    Close,
}

/// A clickable rectangle `[x, y, w, h]` of the screen drawn this frame.
#[derive(Clone, Debug, PartialEq)]
pub struct Widget {
    pub rect: [f32; 4],
    pub action: Action,
}

/// What `State::track_death` remembers of the world being played.
#[derive(Debug, Default)]
pub struct DeathTracker {
    /// The game's last death, from the world's first frame on.
    known: Option<Option<Spot>>,
    /// The death screen was up last frame.
    dead: bool,
    /// The newest death waypoint came from the death screen, and the server
    /// says where the death was with the respawn.
    awaiting: bool,
}

/// Everything the mod keeps.
#[derive(Debug)]
pub struct State {
    /// The world or server whose waypoints are loaded.
    pub world: Option<World>,
    pub waypoints: Vec<Waypoint>,
    /// The waypoints changed and are not written yet.
    pub unsaved: bool,
    pub mode: Mode,
    pub filter: Filter,
    pub scroll: usize,
    /// The row whose Delete was clicked once and asks to be clicked again.
    pub confirm_delete: Option<usize>,
    /// The create key was pressed on the list: its character arrives right
    /// after and must not be typed into the form it opened.
    pub skip_char: bool,
    pub close_requested: bool,
    pub tracker: DeathTracker,
    /// What the screen drew last can be clicked.
    widgets: Vec<Widget>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            world: None,
            waypoints: Vec::new(),
            unsaved: false,
            mode: Mode::Closed,
            filter: Filter::All,
            scroll: 0,
            confirm_delete: None,
            skip_char: false,
            close_requested: false,
            tracker: DeathTracker::default(),
            widgets: Vec::new(),
        }
    }
}

/// A single player world or a server, as its waypoint file is named.
#[derive(Clone, Debug, PartialEq)]
pub struct World {
    /// `world-<save folder>` or `server-<address>`.
    pub key: String,
    /// The other name version 1 may have kept its file under.
    pub old: OldName,
}

#[derive(Clone, Debug, PartialEq)]
pub enum OldName {
    /// None: `World::key` is the only name.
    Same,
    /// Version 1 named a world by its display name once the save had an
    /// icon, and by its folder until then.
    Key(String),
    /// Version 1 named a friend's world by the whole invite code. The game
    /// shows mods only its first half, which this is, in lowercase.
    Invite(String),
}

impl World {
    /// The single player world in save folder `folder`, shown as `name`.
    pub fn single_player(folder: &str, name: Option<&str>) -> Self {
        Self {
            key: format!("world-{folder}"),
            old: match name {
                Some(name) if name != folder => OldName::Key(format!("world-{name}")),
                _ => OldName::Same,
            },
        }
    }

    /// The server at `address`, as typed.
    pub fn server(address: &str) -> Self {
        let address = address.trim().to_lowercase();
        let invite = address
            .strip_prefix("friend's world (")
            .and_then(|rest| rest.strip_suffix("-****)"));
        Self {
            old: invite.map_or(OldName::Same, |code| OldName::Invite(code.to_owned())),
            key: format!("server-{address}"),
        }
    }
}

/// Whether version 1's `file` is that of a friend's world whose invite code
/// starts with `half` (`server-friend_k7qm-3xpd.txt` for `k7qm`).
pub fn is_invite_file(file: &str, half: &str) -> bool {
    file.strip_prefix("server-friend_")
        .and_then(|rest| rest.strip_suffix(".txt")?.strip_prefix(half))
        .is_some_and(|rest| {
            let rest = rest.strip_prefix(['-', '_']).unwrap_or(rest);
            rest.len() == half.len() && rest.bytes().all(|b| b.is_ascii_alphanumeric())
        })
}

// ---- Storage ---------------------------------------------------------------

fn escape(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\n', "\\n")
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

/// One line per waypoint: name, x, y, z, dimension, colour, hidden, death.
pub fn encode(list: &[Waypoint]) -> String {
    let mut out = String::from("# waypoints 1\n");
    for w in list {
        out.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{:06X}\t{}\t{}\n",
            escape(&w.name),
            w.pos[0],
            w.pos[1],
            w.pos[2],
            w.dimension,
            w.color & 0xFF_FFFF,
            u8::from(w.hidden),
            u8::from(w.death)
        ));
    }
    out
}

/// What `encode` wrote; broken lines are skipped. Files of 1.0 have no death
/// column.
pub fn decode(text: &str) -> Vec<Waypoint> {
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .filter_map(|line| {
            let f: Vec<&str> = line.split('\t').collect();
            if f.len() < 7 {
                return None;
            }
            Some(Waypoint {
                name: unescape(f[0]),
                pos: [f[1].parse().ok()?, f[2].parse().ok()?, f[3].parse().ok()?],
                dimension: f[4].to_owned(),
                color: u32::from_str_radix(f[5], 16).ok()? & 0xFF_FFFF,
                hidden: f[6].trim() == "1",
                death: f.get(7).is_some_and(|v| v.trim() == "1"),
            })
        })
        .collect()
}

/// The file a world's waypoints are kept in, named after its key.
pub fn world_file(key: &str) -> String {
    let safe: String = key
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("{safe}.txt")
}

// ---- Words -----------------------------------------------------------------

pub fn dimension_label(id: &str) -> String {
    match id {
        OVERWORLD => "Overworld".into(),
        NETHER => "Nether".into(),
        END => "The End".into(),
        other => other.rsplit(':').next().unwrap_or(other).replace('_', " "),
    }
}

pub fn dimension_color(id: &str) -> u32 {
    match id {
        OVERWORLD => 0x55FF55,
        NETHER => 0xFF5555,
        END => 0xD27BFF,
        _ => MUTED,
    }
}

fn next_dimension(id: &str) -> &'static str {
    match id {
        OVERWORLD => NETHER,
        NETHER => END,
        _ => OVERWORLD,
    }
}

/// `12 m`, then `1.2 km` from a kilometre on.
pub fn distance_text(d: f64) -> String {
    if d < 999.5 {
        format!("{} m", d.round() as i64)
    } else {
        format!("{:.1} km", d / 1000.0)
    }
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    let d = sub(a, b);
    dot(d, d).sqrt()
}

/// The waypoint's block centre.
fn centre(w: &Waypoint) -> [f64; 3] {
    [
        f64::from(w.pos[0]) + 0.5,
        f64::from(w.pos[1]) + 0.5,
        f64::from(w.pos[2]) + 0.5,
    ]
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

// ---- Drawing helpers -------------------------------------------------------

struct Out<'a> {
    draws: Vec<Draw>,
    widgets: Vec<Widget>,
    mouse: [f32; 2],
    measure: &'a dyn Fn(&str) -> f32,
}

fn inside(rect: [f32; 4], at: [f32; 2]) -> bool {
    at[0] >= rect[0] && at[0] < rect[0] + rect[2] && at[1] >= rect[1] && at[1] < rect[1] + rect[3]
}

impl Out<'_> {
    fn fill(&mut self, rect: [f32; 4], argb: u32) {
        self.draws.push(Draw::Fill(rect, argb));
    }

    fn text(&mut self, text: &str, at: [f32; 2], rgb: u32) {
        self.draws.push(Draw::Text(text.to_owned(), at, rgb, true));
    }

    fn width(&self, text: &str) -> f32 {
        (self.measure)(text)
    }

    /// A 1 pixel frame round `rect`, filled with `inner`.
    fn boxed(&mut self, rect: [f32; 4], edge: u32, inner: u32) {
        let [x, y, w, h] = rect;
        self.fill(rect, edge);
        self.fill([x + 1.0, y + 1.0, w - 2.0, h - 2.0], inner);
    }

    /// `text` cut to `max` pixels with an ellipsis.
    fn fit(&self, text: &str, max: f32) -> String {
        if self.width(text) <= max {
            return text.to_owned();
        }
        let mut cut: String = text.to_owned();
        while !cut.is_empty() && self.width(&format!("{cut}...")) > max {
            cut.pop();
        }
        format!("{cut}...")
    }

    fn button(&mut self, rect: [f32; 4], label: &str, action: Action, on: bool) {
        let hover = inside(rect, self.mouse);
        let fill = if on {
            BUTTON_ON
        } else if hover {
            BUTTON_HOVER
        } else {
            BUTTON
        };
        self.boxed(rect, if hover { FIELD_FOCUS } else { PANEL_EDGE }, fill);
        let w = self.width(label);
        let at = [rect[0] + (rect[2] - w) / 2.0, rect[1] + (rect[3] - 8.0) / 2.0];
        self.text(label, at, INK);
        self.widgets.push(Widget { rect, action });
    }

    /// A button as wide as its label.
    fn button_auto(&mut self, x: f32, y: f32, label: &str, action: Action, on: bool) -> f32 {
        let w = self.width(label) + 8.0;
        self.button([x, y, w, 12.0], label, action, on);
        w
    }
}

// ---- The mod's behaviour ---------------------------------------------------

impl State {
    /// Back to nothing open (a screen closed by the game, or refused).
    pub fn reset(&mut self) {
        self.mode = Mode::Closed;
        self.confirm_delete = None;
        self.skip_char = false;
        self.widgets.clear();
    }

    /// Switches to `world` with its `waypoints`, or to none.
    pub fn enter(&mut self, world: Option<World>, waypoints: Vec<Waypoint>) {
        self.world = world;
        self.waypoints = waypoints;
        self.unsaved = false;
        self.scroll = 0;
        self.tracker = DeathTracker::default();
        self.reset();
    }

    fn default_name(&self) -> String {
        let mut n = self.waypoints.len() + 1;
        while self.waypoints.iter().any(|w| w.name == format!("Waypoint {n}")) {
            n += 1;
        }
        format!("Waypoint {n}")
    }

    /// The next `Death n`, counting on from the newest kept.
    fn death_name(&self) -> String {
        let last = self
            .waypoints
            .iter()
            .filter(|w| w.death)
            .filter_map(|w| w.name.strip_prefix("Death ")?.parse::<u32>().ok())
            .max();
        format!("Death {}", last.unwrap_or(0) + 1)
    }

    /// A waypoint at `spot`, unless one of the deaths is already there; the
    /// oldest go past `DEATH_MAX`. Says whether it made one.
    fn add_death(&mut self, on: bool, (dimension, pos): Spot) -> bool {
        let same = |w: &Waypoint| w.death && w.pos == pos && w.dimension == dimension;
        if !on || self.waypoints.iter().any(same) {
            return false;
        }
        self.waypoints.push(Waypoint {
            name: self.death_name(),
            pos,
            dimension,
            color: DEATH_COLOR,
            hidden: false,
            death: true,
        });
        let deaths = self.waypoints.iter().filter(|w| w.death).count();
        let mut extra = deaths.saturating_sub(DEATH_MAX);
        self.waypoints.retain(|w| {
            let gone = w.death && extra > 0;
            extra -= usize::from(gone);
            !gone
        });
        // The rows moved: a form or a Delete open on one would hit another.
        self.confirm_delete = None;
        if matches!(self.mode, Mode::Edit(_)) {
            self.close();
        }
        self.unsaved = true;
        true
    }

    /// Once a frame: a waypoint where the player died, when `on`. The game's
    /// last death (`known`) changes with the death in single player and with
    /// the respawn on a server, which may come with no death screen. On a
    /// server the death screen (`dead`) comes first, so the waypoint starts
    /// where the player lies (`here`) and moves to the server's block.
    pub fn track_death(&mut self, on: bool, dead: bool, known: Option<&Spot>, here: Option<&Here>) {
        if self.world.is_none() {
            return;
        }
        let changed = self.tracker.known.as_ref().is_some_and(|k| k.as_ref() != known);
        self.tracker.known = Some(known.cloned());
        let fell = dead && !self.tracker.dead;
        self.tracker.dead = dead;
        if let Some(spot) = known.filter(|_| changed) {
            if std::mem::take(&mut self.tracker.awaiting) {
                if let Some(w) = self.waypoints.iter_mut().rev().find(|w| w.death) {
                    (w.dimension, w.pos) = spot.clone();
                    self.unsaved = true;
                }
            } else {
                self.add_death(on, spot.clone());
            }
        } else if let (true, Some(here)) = (fell, here) {
            let spot = (here.dimension.clone(), here.pos.map(|v| v.floor() as i32));
            let told = known == Some(&spot);
            self.tracker.awaiting = self.add_death(on, spot) && !told;
        }
    }

    /// The create form, filled in with where the player stands.
    pub fn open_create(&mut self, here: &Here, from_list: bool) {
        let block = here.pos.map(|v| v.floor() as i32);
        self.mode = Mode::Edit(Editor {
            index: None,
            name: self.default_name(),
            coords: block.map(|v| v.to_string()),
            dimension: here.dimension.clone(),
            color: PALETTE[self.waypoints.len() % PALETTE.len()],
            hidden: false,
            focus: Field::Name,
            from_list,
            error: None,
            suggested: true,
        });
    }

    pub fn open_list(&mut self) {
        self.mode = Mode::List;
        self.confirm_delete = None;
    }

    fn open_edit(&mut self, index: usize) {
        let Some(w) = self.waypoints.get(index) else {
            return;
        };
        self.mode = Mode::Edit(Editor {
            index: Some(index),
            name: w.name.clone(),
            coords: w.pos.map(|v| v.to_string()),
            dimension: w.dimension.clone(),
            color: w.color,
            hidden: w.hidden,
            focus: Field::Name,
            from_list: true,
            error: None,
            suggested: false,
        });
    }

    fn close(&mut self) {
        self.reset();
        self.close_requested = true;
    }

    /// Whether the game should close the screen now (once).
    pub fn take_close(&mut self) -> bool {
        std::mem::take(&mut self.close_requested)
    }

    /// The game's screen is (`ours`) or isn't the mod's: forget an open
    /// screen the game closed (Escape, another screen).
    pub fn sync_open(&mut self, ours: bool) {
        self.skip_char = false;
        if !ours && self.mode != Mode::Closed {
            self.reset();
        }
    }

    /// Leaves the editor: back to the list it came from, or closed.
    fn leave_editor(&mut self, from_list: bool) {
        if from_list {
            self.mode = Mode::List;
        } else {
            self.close();
        }
    }

    /// Saves the form, or says what is wrong with it.
    fn save(&mut self) {
        let Mode::Edit(editor) = &mut self.mode else {
            return;
        };
        let parsed: Vec<Option<i32>> = editor
            .coords
            .iter()
            .map(|c| c.trim().parse::<i32>().ok())
            .collect();
        let [Some(x), Some(y), Some(z)] = parsed[..] else {
            editor.error = Some("Coordinates must be whole numbers".into());
            return;
        };
        let name = editor.name.trim().to_owned();
        // Renaming a death waypoint keeps it for good.
        let death = editor
            .index
            .and_then(|i| self.waypoints.get(i))
            .is_some_and(|w| w.death && w.name == name);
        let waypoint = Waypoint {
            name,
            pos: [x, y, z],
            dimension: editor.dimension.clone(),
            color: editor.color,
            hidden: editor.hidden,
            death,
        };
        let (index, from_list) = (editor.index, editor.from_list);
        let waypoint = if waypoint.name.is_empty() {
            Waypoint {
                name: self.default_name(),
                ..waypoint
            }
        } else {
            waypoint
        };
        match index.filter(|&i| i < self.waypoints.len()) {
            Some(i) => self.waypoints[i] = waypoint,
            None => self.waypoints.push(waypoint),
        }
        self.unsaved = true;
        self.leave_editor(from_list);
    }

    fn delete(&mut self, index: usize) {
        if self.confirm_delete != Some(index) {
            self.confirm_delete = Some(index);
            return;
        }
        self.confirm_delete = None;
        if index < self.waypoints.len() {
            self.waypoints.remove(index);
            self.unsaved = true;
        }
    }

    /// Does what a click on `action` does.
    pub fn act(&mut self, action: Action, here: Option<&Here>) {
        if !matches!(action, Action::Delete(_)) {
            self.confirm_delete = None;
        }
        match action {
            Action::NewWaypoint => {
                if let Some(here) = here {
                    self.open_create(here, true);
                }
            }
            Action::Filter(filter) => {
                self.filter = filter;
                self.scroll = 0;
            }
            Action::Toggle(i) => {
                if let Some(w) = self.waypoints.get_mut(i) {
                    w.hidden = !w.hidden;
                    self.unsaved = true;
                }
            }
            Action::Edit(i) => self.open_edit(i),
            Action::Delete(i) => self.delete(i),
            Action::Close => self.close(),
            Action::Save => self.save(),
            Action::Cancel => {
                if let Mode::Edit(e) = &self.mode {
                    let from_list = e.from_list;
                    self.leave_editor(from_list);
                }
            }
            Action::Focus(field) => {
                if let Mode::Edit(e) = &mut self.mode {
                    e.focus = field;
                }
            }
            Action::Color(color) => {
                if let Mode::Edit(e) = &mut self.mode {
                    e.color = color;
                }
            }
            Action::CycleDimension => {
                if let Mode::Edit(e) = &mut self.mode {
                    e.dimension = next_dimension(&e.dimension).to_owned();
                }
            }
            Action::ToggleHidden => {
                if let Mode::Edit(e) = &mut self.mode {
                    e.hidden = !e.hidden;
                }
            }
            Action::Here => {
                if let (Mode::Edit(e), Some(here)) = (&mut self.mode, here) {
                    e.coords = here.pos.map(|v| (v.floor() as i32).to_string());
                    e.dimension = here.dimension.clone();
                    e.error = None;
                }
            }
        }
    }

    /// A key pressed over the mod's screen (all of them are the mod's).
    pub fn key(&mut self, key: &str, shift: bool, here: Option<&Here>, list_key: &str, create_key: &str) {
        match &mut self.mode {
            Mode::Closed => {}
            Mode::List => match key {
                "key.keyboard.escape" => self.close(),
                "key.keyboard.up" => self.scroll = self.scroll.saturating_sub(1),
                "key.keyboard.down" => self.scroll += 1,
                k if k == list_key => self.close(),
                k if k == create_key => {
                    if let Some(here) = here {
                        self.open_create(here, true);
                        self.skip_char = true;
                    }
                }
                _ => {}
            },
            Mode::Edit(editor) => match key {
                "key.keyboard.escape" => {
                    let from_list = editor.from_list;
                    self.leave_editor(from_list);
                }
                "key.keyboard.enter" | "key.keyboard.keypad.enter" => self.save(),
                "key.keyboard.tab" => editor.focus = editor.focus.step(shift),
                "key.keyboard.up" => editor.focus = editor.focus.step(true),
                "key.keyboard.down" => editor.focus = editor.focus.step(false),
                "key.keyboard.backspace" => {
                    let focus = editor.focus;
                    if focus == Field::Name && editor.suggested {
                        editor.name.clear();
                    } else {
                        editor.field(focus).pop();
                    }
                    editor.suggested = false;
                    editor.error = None;
                }
                "key.keyboard.delete" => {
                    let focus = editor.focus;
                    editor.field(focus).clear();
                    editor.error = None;
                }
                _ => {}
            },
        }
    }

    /// A character typed over the mod's screen.
    pub fn char_typed(&mut self, c: char) {
        if std::mem::take(&mut self.skip_char) {
            return;
        }
        let Mode::Edit(editor) = &mut self.mode else {
            return;
        };
        let focus = editor.focus;
        if focus == Field::Name && std::mem::take(&mut editor.suggested) {
            editor.name.clear();
        }
        let field = editor.field(focus);
        let ok = match focus {
            Field::Name => field.chars().count() < NAME_MAX && !c.is_control(),
            _ => {
                field.len() < COORD_MAX && (c.is_ascii_digit() || (c == '-' && field.is_empty()))
            }
        };
        if ok {
            field.push(c);
            editor.error = None;
        }
    }

    /// The wheel over the list: one row per step.
    pub fn scroll_by(&mut self, steps: f64) {
        if steps > 0.0 {
            self.scroll = self.scroll.saturating_sub(1);
        } else if steps < 0.0 {
            self.scroll += 1;
        }
    }

    /// The labels of this dimension's visible waypoints, far ones first so
    /// near ones draw over them.
    /// Distances are from the player's feet (`player`), as the list shows them.
    /// `project` answers where a point of the world is on the `size` screen,
    /// None behind the camera. Labels land on whole screen pixels, `step` GUI
    /// pixels apart.
    pub fn labels(
        &self,
        player: [f64; 3],
        dimension: &str,
        size: [f32; 2],
        step: f32,
        project: &dyn Fn([f64; 3]) -> Option<[f32; 2]>,
        measure: &dyn Fn(&str) -> f32,
    ) -> Vec<Draw> {
        let mut shown: Vec<(f64, [f32; 2], &Waypoint)> = self
            .waypoints
            .iter()
            .filter(|w| !w.hidden && w.dimension == dimension)
            .filter_map(|w| {
                let at = project(centre(w))?;
                let on_screen = at[0] >= 0.0 && at[0] <= size[0] && at[1] >= 0.0 && at[1] <= size[1];
                on_screen.then(|| (distance(player, centre(w)), at, w))
            })
            .collect();
        shown.sort_by(|a, b| b.0.total_cmp(&a.0));
        let snap = |v: f32| (v / step).round() * step;
        let mut draws = Vec::new();
        for (d, [x, y], w) in shown {
            let (x, y) = (snap(x), snap(y));
            let dist = distance_text(d);
            let (name_w, dist_w) = (measure(&w.name), measure(&dist));
            let width = name_w + 6.0 + dist_w;
            let left = snap(x - width / 2.0);
            let top = y - 16.0;
            draws.push(Draw::Fill([left - 3.0, top - 2.0, width + 6.0, 12.0], LABEL_BG));
            draws.push(Draw::Text(w.name.clone(), [left, top], w.color, true));
            draws.push(Draw::Text(dist, [left + name_w + 6.0, top], INK, true));
            // The marker: a dot in the waypoint's colour, ringed in black.
            draws.push(Draw::Fill([x - 3.0, y - 3.0, 6.0, 6.0], 0xFF00_0000));
            draws.push(Draw::Fill([x - 2.0, y - 2.0, 4.0, 4.0], 0xFF00_0000 | w.color));
        }
        draws
    }

    /// The open screen's drawing for a `size` GUI; `click` finds its buttons.
    pub fn screen(
        &mut self,
        size: [f32; 2],
        mouse: [f32; 2],
        here: Option<&Here>,
        measure: &dyn Fn(&str) -> f32,
    ) -> Vec<Draw> {
        let mut out = Out {
            draws: Vec::new(),
            widgets: Vec::new(),
            mouse,
            measure,
        };
        if self.mode != Mode::Closed {
            out.fill([0.0, 0.0, size[0], size[1]], SHADE);
        }
        match self.mode.clone() {
            Mode::Closed => {}
            Mode::List => self.draw_list(&mut out, size, here),
            Mode::Edit(editor) => draw_editor(&mut out, size, &editor),
        }
        self.widgets = out.widgets;
        out.draws
    }

    /// The button under `at` does its thing, the last drawn winning.
    pub fn click(&mut self, at: [f32; 2], here: Option<&Here>) {
        let hit = self.widgets.iter().rposition(|w| inside(w.rect, at));
        if let Some(i) = hit {
            let action = self.widgets.swap_remove(i).action;
            // The next frame draws what there is to click after this.
            self.widgets.clear();
            self.act(action, here);
        }
    }

    fn draw_list(&mut self, out: &mut Out<'_>, size: [f32; 2], here: Option<&Here>) {
        let pw = (size[0] - 16.0).min(340.0);
        let ph = (size[1] - 16.0).max(120.0);
        let (px, py) = (((size[0] - pw) / 2.0).round(), 8.0);
        out.boxed([px, py, pw, ph], PANEL_EDGE, PANEL);
        let right = px + pw - 6.0;

        let title = format!("Waypoints ({})", self.waypoints.len());
        out.text(&title, [px + 6.0, py + 6.0], INK);
        let close_w = out.width("Close") + 8.0;
        out.button([right - close_w, py + 4.0, close_w, 12.0], "Close", Action::Close, false);
        let new_w = out.width("+ New") + 8.0;
        out.button(
            [right - close_w - 4.0 - new_w, py + 4.0, new_w, 12.0],
            "+ New",
            Action::NewWaypoint,
            false,
        );

        let mut x = px + 6.0;
        for filter in Filter::ALL {
            let on = self.filter == filter;
            x += out.button_auto(x, py + 20.0, filter.label(), Action::Filter(filter), on) + 3.0;
        }

        let rows: Vec<usize> = self
            .waypoints
            .iter()
            .enumerate()
            .filter(|(_, w)| self.filter.matches(&w.dimension))
            .map(|(i, _)| i)
            .collect();
        let top = py + 38.0;
        let bottom = py + ph - 16.0;
        let fits = (((bottom - top) / ROW).floor() as usize).max(1);
        self.scroll = self.scroll.min(rows.len().saturating_sub(fits));

        if rows.is_empty() {
            let msg = if self.waypoints.is_empty() {
                "No waypoints yet. Press N in game or click + New."
            } else {
                "No waypoints in this dimension."
            };
            out.text(msg, [px + 8.0, top + 6.0], MUTED);
        }
        for (slot, &i) in rows.iter().skip(self.scroll).take(fits).enumerate() {
            let w = &self.waypoints[i];
            let ry = top + slot as f32 * ROW;
            out.fill([px + 4.0, ry, pw - 8.0, ROW - 2.0], ROW_BG);

            // Buttons, from the right.
            let del = if self.confirm_delete == Some(i) { "Sure?" } else { "Delete" };
            let del_w = out.width(del) + 8.0;
            let edit_w = out.width("Edit") + 8.0;
            let vis = if w.hidden { "Show" } else { "Hide" };
            let vis_w = out.width("Show").max(out.width("Hide")) + 8.0;
            let by = ry + (ROW - 2.0 - 12.0) / 2.0;
            let mut bx = right - del_w;
            out.button([bx, by, del_w, 12.0], del, Action::Delete(i), false);
            bx -= edit_w + 3.0;
            out.button([bx, by, edit_w, 12.0], "Edit", Action::Edit(i), false);
            bx -= vis_w + 3.0;
            out.button([bx, by, vis_w, 12.0], vis, Action::Toggle(i), w.hidden);

            // Dimension and distance, right-aligned before the buttons.
            let dim = dimension_label(&w.dimension);
            let dist = match here {
                Some(h) if h.dimension == w.dimension => distance_text(distance(h.pos, centre(w))),
                _ => "other dimension".into(),
            };
            let info_right = bx - 6.0;
            let dim_w = out.width(&dim);
            let dist_w = out.width(&dist);
            out.text(&dim, [info_right - dim_w, ry + 3.0], dimension_color(&w.dimension));
            out.text(&dist, [info_right - dist_w, ry + 3.0 + LINE], MUTED);

            // Colour, name and coordinates.
            out.fill([px + 8.0, ry + 6.0, 10.0, 10.0], 0xFF00_0000);
            out.fill([px + 9.0, ry + 7.0, 8.0, 8.0], 0xFF00_0000 | w.color);
            let text_x = px + 22.0;
            let room = info_right - dim_w.max(dist_w) - 6.0 - text_x;
            let name = out.fit(&w.name, room);
            out.text(&name, [text_x, ry + 3.0], if w.hidden { MUTED } else { INK });
            let coords = format!("{} {} {}", w.pos[0], w.pos[1], w.pos[2]);
            let coords = out.fit(&coords, room);
            out.text(&coords, [text_x, ry + 3.0 + LINE], MUTED);
        }

        let more = rows.len().saturating_sub(self.scroll + fits);
        let hint = if self.scroll > 0 || more > 0 {
            format!("Scroll for more ({} above, {} below)", self.scroll, more)
        } else {
            "N new waypoint  -  M or Esc close".to_owned()
        };
        out.text(&hint, [px + 6.0, py + ph - 12.0], MUTED);
    }
}

fn draw_editor(out: &mut Out<'_>, size: [f32; 2], e: &Editor) {
    let pw = (size[0] - 16.0).min(250.0);
    let ph = 178.0_f32.min(size[1] - 8.0);
    let px = ((size[0] - pw) / 2.0).round();
    let py = ((size[1] - ph) / 2.0).round().max(4.0);
    out.boxed([px, py, pw, ph], PANEL_EDGE, PANEL);
    let (left, inner) = (px + 6.0, pw - 12.0);

    let title = if e.index.is_some() { "Edit waypoint" } else { "New waypoint" };
    out.text(title, [left, py + 6.0], INK);

    out.text("Name", [left, py + 20.0], MUTED);
    text_field(out, [left, py + 30.0, inner, 14.0], &e.name, e.focus == Field::Name, Field::Name);

    let third = (inner - 8.0) / 3.0;
    for (i, (field, label)) in [(Field::X, "X"), (Field::Y, "Y"), (Field::Z, "Z")]
        .into_iter()
        .enumerate()
    {
        let x = left + i as f32 * (third + 4.0);
        out.text(label, [x, py + 48.0], MUTED);
        text_field(out, [x, py + 58.0, third, 14.0], &e.coords[i], e.focus == field, field);
    }

    let here_w = out.width("Use my position") + 8.0;
    out.button([left, py + 76.0, here_w, 12.0], "Use my position", Action::Here, false);
    let dim = format!("Dimension: {}", dimension_label(&e.dimension));
    let dim_w = out.width(&dim) + 8.0;
    out.button(
        [left + inner - dim_w, py + 76.0, dim_w, 12.0],
        &dim,
        Action::CycleDimension,
        false,
    );

    out.text("Colour", [left, py + 94.0], MUTED);
    let swatch = ((inner + 2.0) / PALETTE.len() as f32 - 2.0).min(12.0).floor();
    for (i, &color) in PALETTE.iter().enumerate() {
        let x = left + i as f32 * (swatch + 2.0);
        let rect = [x, py + 104.0, swatch, swatch];
        let edge = if color == e.color { FIELD_FOCUS } else { 0xFF00_0000 };
        out.boxed(rect, edge, 0xFF00_0000 | color);
        if color == e.color {
            out.fill([x + 2.0, py + 106.0, swatch - 4.0, swatch - 4.0], 0xFF00_0000 | color);
        }
        out.widgets.push(Widget {
            rect,
            action: Action::Color(color),
        });
    }

    let vis = if e.hidden { "Visible in world: No" } else { "Visible in world: Yes" };
    out.button_auto(left, py + 122.0, vis, Action::ToggleHidden, !e.hidden);

    if let Some(error) = &e.error {
        out.text(error, [left, py + 138.0], ERROR);
    } else {
        out.text("Enter save  -  Tab next field  -  Esc cancel", [left, py + 138.0], MUTED);
    }

    let bw = (inner - 4.0) / 2.0;
    out.button([left, py + ph - 20.0, bw, 14.0], "Save", Action::Save, false);
    out.button([left + bw + 4.0, py + ph - 20.0, bw, 14.0], "Cancel", Action::Cancel, false);
}

fn text_field(out: &mut Out<'_>, rect: [f32; 4], text: &str, focused: bool, field: Field) {
    out.boxed(rect, if focused { FIELD_FOCUS } else { FIELD_EDGE }, FIELD);
    let shown = if focused { format!("{text}_") } else { text.to_owned() };
    // Long text shows its end, where the typing is.
    let max = rect[2] - 6.0;
    let mut tail = shown.as_str();
    while out.width(tail) > max && !tail.is_empty() {
        let mut chars = tail.chars();
        chars.next();
        tail = chars.as_str();
    }
    out.text(tail, [rect[0] + 3.0, rect[1] + 3.0], INK);
    out.widgets.push(Widget {
        rect,
        action: Action::Focus(field),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEFAULT_CREATE: &str = "key.keyboard.n";
    const DEFAULT_LIST: &str = "key.keyboard.m";

    fn here(dim: &str) -> Here {
        Here {
            pos: [10.7, 64.0, -3.2],
            dimension: dim.into(),
        }
    }

    fn measure(s: &str) -> f32 {
        s.chars().count() as f32 * 6.0
    }

    #[test]
    fn storage_round_trips_odd_names() {
        let list = vec![
            Waypoint {
                name: "Base\twith\\tab".into(),
                pos: [-12, 70, 300],
                dimension: NETHER.into(),
                color: 0xFF5555,
                hidden: true,
                death: false,
            },
            Waypoint {
                name: "Ünïcode ⛏".into(),
                pos: [0, -64, 0],
                dimension: OVERWORLD.into(),
                color: 0x00AA00,
                hidden: false,
                death: false,
            },
        ];
        assert_eq!(decode(&encode(&list)), list);
        assert!(decode("garbage\n1\t2").is_empty());
    }

    #[test]
    fn worlds_and_servers_keep_the_names_of_version_1() {
        let file = |world: World| world_file(&world.key);
        assert_eq!(World::server(" Play.Example.net:25565 ").key, "server-play.example.net:25565");
        assert_eq!(file(World::server("play.example.net")), "server-play.example.net.txt");
        let world = World::single_player("New World (8)", Some("New World"));
        assert_eq!(world.old, OldName::Key("world-New World".into()));
        assert_eq!(file(world), "world-New_World__8_.txt");
        assert_eq!(World::single_player("Home", Some("Home")).old, OldName::Same);
        assert_eq!(World::single_player("Home", None).old, OldName::Same);
    }

    #[test]
    fn a_friends_world_finds_the_file_of_its_invite_code() {
        assert_eq!(World::server("Friend's world (K7QM-****)").old, OldName::Invite("k7qm".into()));
        assert_eq!(World::server("Friend's world").old, OldName::Same);
        assert_eq!(World::server("play.example.net").old, OldName::Same);
        assert!(is_invite_file(&world_file("server-friend:k7qm-3xpd"), "k7qm"));
        assert!(is_invite_file(&world_file("server-friend:k7qm3xpd"), "k7qm"));
        assert!(!is_invite_file(&world_file("server-friend:k7qn-3xpd"), "k7qm"));
        assert!(!is_invite_file(&world_file("server-friend:k7qm3xpdlongcode"), "k7qm"));
        assert!(!is_invite_file("server-play.example.net.txt", "k7qm"));
    }

    #[test]
    fn world_files_are_plain_names() {
        assert_eq!(world_file("server-mc.hypixel.net:25565"), "server-mc.hypixel.net_25565.txt");
        assert_eq!(world_file("world-New World"), "world-New_World.txt");
    }

    #[test]
    fn words() {
        assert_eq!(dimension_label(NETHER), "Nether");
        assert_eq!(dimension_label("mymod:deep_dark"), "deep dark");
        assert_eq!(distance_text(4.4), "4 m");
        assert_eq!(distance_text(1530.0), "1.5 km");
    }

    #[test]
    fn create_list_edit_hide_delete() {
        let mut s = State::default();
        s.open_create(&here(OVERWORLD), false);
        s.char_typed('!');
        // Typing replaces the suggested name.
        let Mode::Edit(e) = &s.mode else { panic!() };
        assert_eq!(e.name, "!");
        assert_eq!(e.coords, ["10".to_string(), "64".into(), "-4".into()]);
        s.key("key.keyboard.backspace", false, None, DEFAULT_LIST, DEFAULT_CREATE);
        for c in "Home".chars() {
            s.char_typed(c);
        }
        s.key("key.keyboard.tab", false, None, DEFAULT_LIST, DEFAULT_CREATE);
        s.char_typed('x'); // not a number: ignored
        s.act(Action::Color(0x5555FF), None);
        s.key("key.keyboard.enter", false, None, DEFAULT_LIST, DEFAULT_CREATE);
        assert_eq!(s.waypoints.len(), 1);
        assert_eq!(s.waypoints[0].name, "Home");
        assert_eq!(s.waypoints[0].color, 0x5555FF);
        assert!(s.take_close());
        assert!(std::mem::take(&mut s.unsaved));

        s.open_list();
        s.act(Action::Toggle(0), None);
        assert!(s.waypoints[0].hidden && s.unsaved);
        s.act(Action::Edit(0), None);
        s.act(Action::CycleDimension, None);
        s.act(Action::Save, None);
        assert_eq!(s.waypoints[0].dimension, NETHER);
        assert_eq!(s.mode, Mode::List);

        s.act(Action::Delete(0), None);
        assert_eq!(s.waypoints.len(), 1, "asks first");
        s.act(Action::Delete(0), None);
        assert!(s.waypoints.is_empty());
    }

    #[test]
    fn the_create_key_on_the_list_is_not_typed_into_the_form() {
        let mut s = State::default();
        s.open_list();
        s.key(DEFAULT_CREATE, false, Some(&here(OVERWORLD)), DEFAULT_LIST, DEFAULT_CREATE);
        s.char_typed('n');
        s.char_typed('n');
        let Mode::Edit(e) = &s.mode else { panic!() };
        assert_eq!(e.name, "n");
    }

    #[test]
    fn bad_coordinates_are_refused() {
        let mut s = State::default();
        s.open_create(&here(OVERWORLD), true);
        s.act(Action::Focus(Field::Y), None);
        s.key("key.keyboard.delete", false, None, DEFAULT_LIST, DEFAULT_CREATE);
        s.act(Action::Save, None);
        let Mode::Edit(e) = &s.mode else { panic!() };
        assert!(e.error.is_some());
        assert!(s.waypoints.is_empty());
    }

    #[test]
    fn screens_draw_and_clicks_find_their_buttons() {
        let mut s = State::default();
        s.waypoints.push(Waypoint {
            name: "Far away base with a very long name indeed".into(),
            pos: [100, 64, 100],
            dimension: OVERWORLD.into(),
            color: 0xFFAA00,
            hidden: false,
            death: false,
        });
        s.open_list();
        let size = [480.0, 270.0];
        let draws = s.screen(size, [0.0, 0.0], Some(&here(OVERWORLD)), &measure);
        assert!(draws.iter().any(|d| matches!(d, Draw::Text(t, ..) if t == "Overworld")));
        let at = |s: &State, action: Action| {
            let w = s.widgets.iter().find(|w| w.action == action).unwrap();
            [w.rect[0] + 1.0, w.rect[1] + 1.0]
        };
        let edit = at(&s, Action::Edit(0));
        s.click(edit, None);
        assert!(matches!(s.mode, Mode::Edit(_)));
        // A second click before the form is drawn hits nothing.
        s.click(edit, None);

        s.screen(size, [0.0, 0.0], None, &measure);
        let pink = at(&s, Action::Color(0xFF55FF));
        s.click(pink, None);
        s.screen(size, [0.0, 0.0], None, &measure);
        let save = at(&s, Action::Save);
        s.click(save, None);
        assert_eq!(s.waypoints[0].color, 0xFF55FF);
        assert_eq!(s.mode, Mode::List);
    }

    #[test]
    fn labels_show_only_visible_waypoints_of_this_dimension() {
        let mut s = State::default();
        let mk = |name: &str, dim: &str, hidden| Waypoint {
            name: name.into(),
            pos: [0, 65, 20],
            dimension: dim.into(),
            color: 0x55FFFF,
            hidden,
            death: false,
        };
        s.waypoints = vec![mk("A", OVERWORLD, false), mk("B", OVERWORLD, true), mk("C", NETHER, false)];
        let labels = |project: &dyn Fn([f64; 3]) -> Option<[f32; 2]>| {
            s.labels([0.5, 64.0, 0.5], OVERWORLD, [480.0, 270.0], 1.0, project, &measure)
        };
        let draws = labels(&|_| Some([240.0, 100.0]));
        let texts: Vec<&str> = draws
            .iter()
            .filter_map(|d| match d {
                Draw::Text(t, ..) => Some(t.as_str()),
                Draw::Fill(..) => None,
            })
            .collect();
        assert_eq!(texts, ["A", "20 m"]);
        assert!(labels(&|_| None).is_empty(), "behind the camera");
        assert!(labels(&|_| Some([481.0, 100.0])).is_empty(), "past the edge");
    }

    fn spot(x: i32) -> Spot {
        (OVERWORLD.to_owned(), [x, 64, 0])
    }

    fn played() -> State {
        let mut s = State::default();
        s.world = Some(World::single_player("test", None));
        s.track_death(true, false, None, None);
        s
    }

    fn names(s: &State) -> Vec<&str> {
        s.waypoints.iter().map(|w| w.name.as_str()).collect()
    }

    #[test]
    fn storage_reads_files_without_the_death_column() {
        let old = "# waypoints 1\nHome\t1\t2\t3\tminecraft:overworld\tFF5555\t0\n";
        assert!(!decode(old)[0].death);
        let mut s = played();
        s.track_death(true, false, Some(&spot(1)), None);
        assert!(decode(&encode(&s.waypoints))[0].death);
    }

    #[test]
    fn a_death_in_single_player_marks_its_block() {
        let mut s = played();
        // The game has the block and shows the death screen in the same frame.
        s.track_death(true, true, Some(&spot(7)), Some(&here(OVERWORLD)));
        s.track_death(true, true, Some(&spot(7)), Some(&here(OVERWORLD)));
        assert_eq!(names(&s), ["Death 1"]);
        assert_eq!(s.waypoints[0].pos, [7, 64, 0]);
        assert_eq!(s.waypoints[0].color, DEATH_COLOR);
        // Respawning changes nothing; the next death is a new waypoint.
        s.track_death(true, false, Some(&spot(7)), Some(&here(OVERWORLD)));
        s.track_death(true, true, Some(&spot(9)), Some(&here(OVERWORLD)));
        assert_eq!(names(&s), ["Death 1", "Death 2"]);
    }

    #[test]
    fn a_death_on_a_server_moves_to_the_servers_block() {
        let mut s = played();
        s.track_death(true, true, None, Some(&here(OVERWORLD)));
        assert_eq!(s.waypoints[0].pos, [10, 64, -4]);
        // The respawn brings the server's location: the same death.
        s.track_death(true, false, Some(&spot(11)), Some(&here(OVERWORLD)));
        assert_eq!(names(&s), ["Death 1"]);
        assert_eq!(s.waypoints[0].pos, [11, 64, 0]);
    }

    #[test]
    fn a_death_with_no_death_screen_still_counts() {
        let mut s = played();
        s.track_death(true, false, Some(&spot(3)), Some(&here(OVERWORLD)));
        assert_eq!(names(&s), ["Death 1"]);
    }

    #[test]
    fn joining_a_world_is_not_a_death() {
        let mut s = State::default();
        s.world = Some(World::single_player("test", None));
        s.track_death(true, false, Some(&spot(3)), Some(&here(OVERWORLD)));
        s.track_death(true, false, Some(&spot(3)), Some(&here(OVERWORLD)));
        assert!(s.waypoints.is_empty());
    }

    #[test]
    fn joining_a_world_while_dead_marks_it_once_and_waits_for_nothing() {
        let mut s = State::default();
        s.world = Some(World::single_player("test", None));
        let lying = (OVERWORLD.to_owned(), [10, 64, -4]);
        s.track_death(true, true, Some(&lying), Some(&here(OVERWORLD)));
        assert_eq!(names(&s), ["Death 1"]);
        s.track_death(true, false, Some(&lying), Some(&here(OVERWORLD)));
        s.track_death(true, false, Some(&spot(2)), Some(&here(OVERWORLD)));
        assert_eq!(names(&s), ["Death 1", "Death 2"]);
    }

    #[test]
    fn turned_off_deaths_leave_nothing() {
        let mut s = played();
        s.track_death(false, true, None, Some(&here(OVERWORLD)));
        s.track_death(false, false, Some(&spot(4)), Some(&here(OVERWORLD)));
        assert!(s.waypoints.is_empty());
    }

    #[test]
    fn only_the_newest_deaths_stay_unless_renamed() {
        let mut s = played();
        s.waypoints.push(Waypoint {
            name: "Home".into(),
            pos: [0, 64, 0],
            dimension: OVERWORLD.into(),
            color: 0x55FF55,
            hidden: false,
            death: false,
        });
        s.track_death(true, false, Some(&spot(1)), None);
        // Renamed, it is the player's own waypoint.
        s.act(Action::Edit(1), None);
        let Mode::Edit(e) = &mut s.mode else { panic!() };
        e.name = "My stuff".into();
        s.act(Action::Save, None);
        assert!(!s.waypoints[1].death);

        for x in 2..=8 {
            s.track_death(true, false, Some(&spot(x)), None);
        }
        assert_eq!(
            names(&s),
            ["Home", "My stuff", "Death 3", "Death 4", "Death 5", "Death 6", "Death 7"]
        );
        // Saved unchanged, a death waypoint is still one.
        s.act(Action::Edit(2), None);
        s.act(Action::Save, None);
        assert!(s.waypoints[2].death);
    }

    #[test]
    fn labels_land_on_whole_screen_pixels() {
        let mut s = State::default();
        s.waypoints = vec![Waypoint {
            name: "A".into(),
            pos: [3, 65, 20],
            dimension: OVERWORLD.into(),
            color: 0x55FFFF,
            hidden: false,
            death: false,
        }];
        let draws = s.labels(
            [0.5, 64.0, 0.5],
            OVERWORLD,
            [480.0, 270.0],
            0.5,
            &|_| Some([133.37, 90.21]),
            &measure,
        );
        for draw in &draws {
            let [x, y] = match draw {
                Draw::Fill(rect, _) => [rect[0], rect[1]],
                Draw::Text(_, at, ..) => *at,
            };
            assert_eq!([(x * 2.0).fract(), (y * 2.0).fract()], [0.0, 0.0], "{draw:?}");
        }
    }
}
