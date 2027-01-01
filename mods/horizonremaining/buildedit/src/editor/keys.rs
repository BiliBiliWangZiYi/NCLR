//! Key and mouse bindings: every action by name, its default, and what the user made of it.
use super::config::{self, Hand};
use super::input;
use egui::Modifiers;
use std::collections::{BTreeMap, HashSet};
use std::sync::Mutex;

/// A key with its modifiers. `key` is the game's name without `key.keyboard.` (`z`, `left.shift`,
/// `page.up`), or `mouse.left`, `mouse.right`, `mouse.middle`, `mouse.4`, `mouse.5`.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Chord {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub key: String,
}
impl Chord {
    pub fn parse(text: &str) -> Option<Self> {
        let mut c = Self::default();
        let mut rest = text.trim();
        loop {
            match rest.split_once('+') {
                Some(("ctrl", r)) => (c.ctrl, rest) = (true, r),
                Some(("shift", r)) => (c.shift, rest) = (true, r),
                Some(("alt", r)) => (c.alt, rest) = (true, r),
                _ => break,
            }
        }
        c.key = rest.to_owned();
        (!rest.is_empty()).then_some(c)
    }
    pub fn text(&self) -> String {
        let m = [(self.ctrl, "ctrl+"), (self.shift, "shift+"), (self.alt, "alt+")];
        m.iter().filter(|m| m.0).map(|m| m.1).chain([self.key.as_str()]).collect()
    }
    /// For people: `Ctrl+Z`, `Right Mouse`.
    pub fn show(&self) -> String {
        let key = match self.key.as_str() {
            "mouse.left" => "Left Mouse".to_owned(),
            "mouse.right" => "Right Mouse".into(),
            "mouse.middle" => "Middle Mouse".into(),
            "scroll" => "Scroll".into(),
            k => k.split('.').map(|w| w[..1].to_uppercase() + &w[1..]).collect::<Vec<_>>().join(" "),
        };
        let m = [(self.ctrl, "Ctrl+"), (self.shift, "Shift+"), (self.alt, "Alt+")];
        m.iter().filter(|m| m.0).map(|m| m.1).chain([key.as_str()]).collect()
    }
    fn is_modifier(&self) -> bool {
        MODIFIERS.contains(&self.key.as_str())
    }
    fn fits(&self, m: Modifiers) -> bool {
        self.is_modifier() || (self.ctrl == m.command && self.shift == m.shift && self.alt == m.alt)
    }
    /// How many of its modifiers are held, if all are.
    fn weight(&self, m: Modifiers) -> Option<u32> {
        let need = [(self.ctrl, m.command), (self.shift, m.shift), (self.alt, m.alt)];
        need.iter().all(|n| !n.0 || n.1).then(|| need.iter().filter(|n| n.0).count() as u32)
    }
}
pub const MODIFIERS: [&str; 8] = ["left.shift", "right.shift", "left.control", "right.control", "left.alt", "right.alt", "left.win", "right.win"];

pub struct Action {
    pub id: &'static str,
    pub group: &'static str,
    pub name: &'static str,
    /// Several are split by a space.
    pub default: &'static str,
}
const fn a(group: &'static str, id: &'static str, name: &'static str, default: &'static str) -> Action {
    Action { id, group, name, default }
}
/// The order of the keybind window. Tools and operations come after these ([`set_dynamic`]).
pub const ACTIONS: &[Action] = &[
    a("Mouse", "use", "Use tool", "mouse.left"),
    a("Mouse", "pick", "Pick block", "alt+mouse.left mouse.middle"),
    a("Mouse", "rotate", "Look around", "mouse.right"),
    a("Mouse", "look", "Look around (no tool)", ""),
    a("Mouse", "glance", "Look around without a button (hold)", "f"),
    a("Mouse", "arcball", "Orbit round a point", "ctrl+mouse.right"),
    a("Mouse", "pan", "Pan camera", "alt+mouse.right"),
    a("Mouse", "radius", "Change tool size (drag)", "ctrl+mouse.middle"),
    a("Mouse", "speed", "Adjust speed (hold and scroll)", ""),
    a("Mouse", "snap", "Orbit snaps to axes (hold)", ""),
    a("Edit", "confirm", "Confirm", "enter"),
    a("Edit", "undo", "Undo", "ctrl+z"),
    a("Edit", "redo", "Redo", "ctrl+y"),
    a("Edit", "copy", "Copy", "ctrl+c"),
    a("Edit", "copy_air", "Copy with air", ""),
    a("Edit", "cut", "Cut", "ctrl+x"),
    a("Edit", "paste", "Paste", "ctrl+v"),
    a("Edit", "duplicate", "Duplicate", "ctrl+j"),
    a("Edit", "delete", "Delete", "delete backspace"),
    a("View", "show_selection", "Show selection", ""),
    a("View", "show_measures", "Measurements", ""),
    a("View", "show_grid", "Selection grid", ""),
    a("View", "show_biomes", "Show biomes", "ctrl+b"),
    a("View", "show_annotations", "Show annotations", ""),
    a("View", "show_ruler", "Show ruler", ""),
    a("View", "collision", "Block collision", ""),
    a("View", "show_displays", "Show dots of displays", ""),
    a("View", "show_markers", "Show dots of markers", ""),
    a("View", "go_to", "Go to selection", "v"),
    a("Edit", "last_tool", "Previous tool", "q"),
    a("Edit", "repeat", "Repeat operation", "t"),
    a("Edit", "grow", "Grow selection", "ctrl+up"),
    a("Edit", "shrink", "Shrink selection", "ctrl+down"),
    a("Edit", "search", "Search", "ctrl+k"),
    a("View", "view1", "View 1", "ctrl+1"),
    a("View", "view2", "View 2", "ctrl+2"),
    a("View", "view3", "View 3", "ctrl+3"),
    a("View", "view4", "View 4", "ctrl+4"),
    a("View", "view5", "View 5", "ctrl+5"),
    a("View", "view6", "View 6", "ctrl+6"),
    a("View", "view7", "View 7", "ctrl+7"),
    a("View", "view8", "View 8", "ctrl+8"),
    a("View", "view9", "View 9", "ctrl+9"),
    a("Placement", "place_turn", "Turn what is held", "ctrl+r"),
    a("Placement", "place_flip", "Mirror what is held", "ctrl+f"),
    a("Placement", "place_select", "Place and select", ""),
    a("Placement", "nudge_ahead", "Nudge away", "up"),
    a("Placement", "nudge_back", "Nudge nearer", "down"),
    a("Placement", "nudge_left", "Nudge left", "left"),
    a("Placement", "nudge_right", "Nudge right", "right"),
    a("Placement", "nudge_up", "Nudge up", "page.up"),
    a("Placement", "nudge_down", "Nudge down", "page.down"),
    a("Placement", "extrude_point", "Next point of a path", "e"),
    a("Movement", "forward", "Forward", "w"),
    a("Movement", "back", "Back", "s"),
    a("Movement", "left", "Left", "a"),
    a("Movement", "right", "Right", "d"),
    a("Movement", "up", "Up", "space"),
    a("Movement", "down", "Down", "left.shift"),
    a("Movement", "quick", "Faster", "left.control"),
];
/// The mouse the other way round: the right button uses the tool, the left one turns the camera.
const RIGHT: &[(&str, &str)] = &[
    ("use", "mouse.right"),
    ("pick", "mouse.middle alt+mouse.right"),
    ("rotate", "mouse.left"),
    ("look", "mouse.right"),
    ("arcball", "ctrl+mouse.left"),
    ("pan", "ctrl+mouse.right"),
];
/// What an action of [`ACTIONS`] has at first, with the mouse as it is set.
pub fn first(a: &Action, tools: Hand) -> &'static str {
    RIGHT.iter().find(|r| tools == Hand::Right && r.0 == a.id).map_or(a.default, |r| r.1)
}
/// The button that uses tools: its picture, and its name in a sentence.
pub fn using() -> (&'static str, &'static str) {
    match chords("use").first().map(|c| c.key.as_str()) {
        Some("mouse.right") => ("mouse_right", "right mouse button"),
        Some("mouse.middle") => ("mouse_middle", "middle mouse button"),
        _ => ("mouse_left", "left mouse button"),
    }
}
pub const VIEWS: [&str; 9] = ["view1", "view2", "view3", "view4", "view5", "view6", "view7", "view8", "view9"];
/// The movement actions and the game's own names for them.
pub const MOVEMENT: [(&str, &str); 7] =
    [("forward", "key.forward"), ("back", "key.back"), ("left", "key.left"), ("right", "key.right"), ("up", "key.jump"), ("down", "key.sneak"), ("quick", "key.sprint")];

/// An action of a tool or an operation: id, group, name, default.
#[derive(Clone)]
pub struct Dynamic {
    pub id: String,
    pub group: String,
    pub name: String,
    pub default: String,
}
struct Table {
    dynamic: Vec<Dynamic>,
    /// The bindings in force, by action.
    chords: BTreeMap<String, Vec<Chord>>,
    /// The user's changes it was made from.
    made: Option<(BTreeMap<String, String>, Hand)>,
}
static TABLE: Mutex<Table> = Mutex::new(Table { dynamic: Vec::new(), chords: BTreeMap::new(), made: None });

pub fn set_dynamic(d: Vec<Dynamic>) {
    let mut t = TABLE.lock().unwrap_or_else(|e| e.into_inner());
    t.dynamic = d;
    t.made = None;
}
pub fn dynamic() -> Vec<Dynamic> {
    TABLE.lock().unwrap_or_else(|e| e.into_inner()).dynamic.clone()
}
fn split(text: &str) -> Vec<Chord> {
    text.split_whitespace().filter_map(Chord::parse).collect()
}
/// All bindings: the first ones for that hand, and over them what the user changed.
fn made(user: &BTreeMap<String, String>, hand: Hand, dynamic: &[Dynamic]) -> BTreeMap<String, Vec<Chord>> {
    let all = ACTIONS.iter().map(|a| (a.id, first(a, hand))).chain(dynamic.iter().map(|d| (d.id.as_str(), d.default.as_str())));
    all.map(|(id, default)| (id.to_owned(), split(user.get(id).map_or(default, String::as_str)))).collect()
}
/// Takes the user's bindings into force.
pub fn refresh() {
    let user = config::with(|c| (c.keys.clone(), c.tools_with));
    let mut t = TABLE.lock().unwrap_or_else(|e| e.into_inner());
    if t.made.as_ref() == Some(&user) {
        return;
    }
    let d = std::mem::take(&mut t.dynamic);
    t.chords = made(&user.0, user.1, &d);
    t.dynamic = d;
    t.made = Some(user);
}
pub fn chords(id: &str) -> Vec<Chord> {
    TABLE.lock().unwrap_or_else(|e| e.into_inner()).chords.get(id).cloned().unwrap_or_default()
}
/// The first binding, for menus and hints; "" without one.
pub fn show(id: &str) -> String {
    chords(id).first().map(Chord::show).unwrap_or_default()
}
/// Whether a key moves the player.
pub fn moves(key: &str) -> bool {
    MOVEMENT.iter().any(|m| chords(m.0).iter().any(|c| c.key == key))
}
/// What an action is called on screen.
pub fn title(id: &str) -> String {
    ACTIONS.iter().find(|a| a.id == id).map(|a| a.name.to_owned()).or_else(|| dynamic().into_iter().find(|d| d.id == id).map(|d| d.name)).unwrap_or_else(|| id.to_owned())
}
/// The other actions a chord already belongs to.
pub fn users(chord: &Chord, but: &str) -> Vec<String> {
    let t = TABLE.lock().unwrap_or_else(|e| e.into_inner());
    t.chords.iter().filter(|(id, l)| *id != but && l.contains(chord)).map(|(id, _)| id.clone()).collect()
}

/// The keys of one frame.
#[derive(Default)]
pub struct Frame {
    /// Pressed anew, with the modifiers of that moment.
    pub pressed: Vec<(String, Modifiers)>,
    pub held: HashSet<String>,
    pub modifiers: Modifiers,
}
impl Frame {
    pub fn hit(&self, id: &str) -> bool {
        chords(id).iter().any(|c| self.pressed.iter().any(|(k, m)| *k == c.key && c.fits(*m)))
    }
    pub fn down(&self, id: &str) -> bool {
        chords(id).iter().any(|c| self.held.contains(&c.key) && c.weight(self.modifiers).is_some())
    }
    /// Presses as egui names them, for tools. Those know the actions of "Placement" by their first
    /// keys: another key for one arrives as its first one, which then does nothing itself.
    pub fn keys(&self) -> impl Iterator<Item = (egui::Key, Modifiers)> {
        let own: Vec<(Chord, Vec<Chord>)> = ACTIONS.iter().filter(|a| a.group == "Placement").filter_map(|a| Some((Chord::parse(a.default)?, chords(a.id)))).collect();
        self.pressed.iter().filter_map(move |(k, m)| {
            let fits = |c: &Chord| c.key == *k && c.fits(*m);
            if let Some((first, _)) = own.iter().find(|(_, now)| now.iter().any(fits)) {
                let m = Modifiers { command: first.ctrl, shift: m.shift && !first.ctrl, ..Default::default() };
                return Some((input::key(&first.key)?, m));
            }
            // Arrows with Shift or Ctrl are finer or larger steps of the same action.
            let taken = own.iter().any(|(first, now)| first.key == *k && (first.fits(*m) || !first.ctrl && first.key != "e") && !now.contains(first));
            (!taken).then(|| Some((input::key(k)?, *m))).flatten()
        })
    }
}
/// The action of `ids` a mouse button starts: the one asking for most of the held modifiers.
pub fn mouse(ids: &[&'static str], key: &str, m: Modifiers) -> Option<&'static str> {
    starts(&TABLE.lock().unwrap_or_else(|e| e.into_inner()).chords, ids, key, m)
}
fn starts(chords: &BTreeMap<String, Vec<Chord>>, ids: &[&'static str], key: &str, m: Modifiers) -> Option<&'static str> {
    ids.iter().flat_map(|id| chords.get(*id).into_iter().flatten().filter(|c| c.key == key).filter_map(|c| c.weight(m)).map(move |w| (w, *id))).max_by_key(|c| c.0).map(|c| c.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chords_are_text_and_back() {
        let c = Chord::parse("ctrl+shift+page.up").unwrap();
        assert!(c.ctrl && c.shift && !c.alt);
        assert_eq!((c.text().as_str(), c.show().as_str()), ("ctrl+shift+page.up", "Ctrl+Shift+Page Up"));
        assert_eq!(Chord::parse(""), None);
        assert_eq!(split("delete backspace").len(), 2);
    }
    /// No key does two things, except the mouse and those that only count while something is held.
    #[test]
    fn every_key_means_one_thing() {
        let (mut tools, ops) = (crate::tools::all(), crate::ops::all());
        tools.retain(|t| !t.id().starts_with("custom_"));
        super::super::name_keys(&tools, &ops);
        let all = made(&BTreeMap::new(), Hand::Right, &dynamic());
        let held = |id: &str| ACTIONS.iter().any(|a| a.id == id && a.group == "Placement");
        let mut seen: BTreeMap<String, String> = BTreeMap::new();
        for (id, chords) in all.into_iter().filter(|a| !held(&a.0)) {
            for c in chords.into_iter().filter(|c| !c.key.starts_with("mouse")) {
                if let Some(other) = seen.insert(c.text(), id.clone()) {
                    panic!("{} is both {other} and {id}", c.text());
                }
            }
        }
    }
    #[test]
    fn more_modifiers_win() {
        let ids = ["rotate", "arcball", "pan", "pick", "use"];
        let does = |hand| {
            let all = made(&BTreeMap::new(), hand, &[]);
            ["left", "ctrl left", "alt left", "right", "ctrl right", "alt right"].map(|c| {
                let m = Modifiers { command: c.contains("ctrl"), alt: c.contains("alt"), ..Default::default() };
                starts(&all, &ids, &format!("mouse.{}", c.split(' ').next_back().unwrap()), m).unwrap()
            })
        };
        assert_eq!(does(Hand::Right), ["rotate", "arcball", "rotate", "use", "pan", "pick"]);
        assert_eq!(does(Hand::Left), ["use", "use", "pick", "rotate", "arcball", "pan"]);
    }
    #[test]
    fn an_action_is_called_by_its_name() {
        assert_eq!((title("quick").as_str(), title("no such thing").as_str()), ("Faster", "no such thing"));
    }
    #[test]
    fn another_key_arrives_as_the_first_one() {
        let press = |k: &str, m: Modifiers| Frame { pressed: vec![(k.to_owned(), m)], held: Default::default(), modifiers: m }.keys().map(|(k, m)| (k, m.command)).collect::<Vec<_>>();
        let ctrl = Modifiers { command: true, ..Default::default() };
        refresh();
        assert_eq!(press("r", ctrl), [(egui::Key::R, true)]);
        assert_eq!((press("up", ctrl), press("e", ctrl)), (vec![(egui::Key::ArrowUp, true)], vec![(egui::Key::E, true)]));
        let put = |v: &[(&str, &str)]| {
            config::with(|c| c.keys = v.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect());
            refresh();
        };
        put(&[("place_turn", "t"), ("nudge_ahead", "i")]);
        assert_eq!(press("t", Modifiers::NONE), [(egui::Key::R, true)]);
        assert_eq!(press("i", Modifiers::NONE), [(egui::Key::ArrowUp, false)]);
        assert!(press("r", ctrl).is_empty() && press("up", Modifiers::NONE).is_empty());
        put(&[]);
    }
}
