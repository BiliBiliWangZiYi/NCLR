//! The mod's own screen: map, quests, waypoints, party and settings.
use crate::map::{self, Scene, Seen, Spot, Target, gold_if};
use crate::paint::{GOLD, GREY, PANEL, Paint, WHITE, faded};
use crate::bank::Bank;
use crate::tools::{Stock, Tools};
use crate::web::{Ask, Web};
use crate::live::clock;
use crate::raid::{KINDS, Raids, best_room};
use crate::party::{Order, Party, names};
use crate::settings::{self, Setting, on};
use crate::waypoints::{self, Marker, Sort, Visibility, Waypoint};
use crate::world::{self, View, WAYPOINT_ICONS, ZOOM_LEVELS, inside, zoom_of};
use crate::MOD_ID;
use crate::support;
use mod_api::client::widgets::{Outcome, TextField, WidgetId, Widgets};
use mod_api::{ClientHost, CursorShape, DrawContext, Text};
use std::collections::{BTreeSet, HashMap};

const ROW: f32 = 20.0;
const SHIFT: u32 = 1;
const CONTROL: u32 = 2;
const ALT: u32 = 4;
const FIRST_ZOOM: f32 = 60.0;
const WORLD_ZOOM: f32 = 20.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Map,
    Quests,
    Waypoints,
    Party,
    Bank,
    Raids,
    Look,
    Tools,
    Settings,
    Support,
}
const TABS: [(Tab, &str); 10] = [
    (Tab::Map, "Map"),
    (Tab::Quests, "Quests"),
    (Tab::Waypoints, "Waypoints"),
    (Tab::Party, "Party"),
    (Tab::Bank, "Bank"),
    (Tab::Raids, "Raids"),
    (Tab::Look, "Look up"),
    (Tab::Tools, "Tools"),
    (Tab::Settings, "Settings"),
    (Tab::Support, "Support"),
];

/// What a click asks for. The draw and input hooks can only read the game, so these wait for
/// the next tick.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Open(Tab),
    Support,
    Close,
    Toggle(&'static str),
    Set(&'static str, String),
    Rebind(&'static str),
    Bind(&'static str, String, u32),
    /// Follow a place; the flag says whether the other markers stay.
    Mark(Marker, bool),
    Unmark(usize),
    MarkAll(Vec<usize>),
    ClearMarkers,
    ShowOnMap([i32; 3]),
    Centre,
    NextMarker,
    Share { party: bool, marker: bool },
    /// Edit a saved waypoint, or make one at a place.
    Edit(Option<usize>, [i32; 3]),
    CancelEdit,
    SaveEdit,
    PickIcon(usize),
    PickColour(u32),
    NextVisibility,
    PutAt([i32; 3]),
    Delete(Vec<usize>),
    UndoDelete,
    Export(Vec<usize>),
    Import,
    Select(usize),
    SelectAll(Vec<usize>),
    NextSort,
    Zoom(f32),
    Territories,
    GatherPanel,
    Gather(Vec<usize>, bool),
    Party(Order),
    InviteTyped,
    Look(Ask),
}

/// The rest of what the menu shows but doesn't own.
pub struct Lists<'a> {
    pub party: &'a Party,
    pub own: &'a str,
    pub deleted: bool,
    pub notice: Option<&'a str>,
    pub raids: &'a Raids,
    /// How many of each item are carried, by clean name.
    pub carried: &'a HashMap<String, u32>,
    pub now: u64,
}

pub struct Menu {
    pub bank: Bank,
    pub web: Web,
    pub tools: Tools,
    pub tab: Tab,
    pub nearby: Vec<String>,
    pub queue: Vec<Action>,
    pub sort: Sort,
    pub selected: BTreeSet<usize>,
    pub editor: Option<Editor>,
    pub territories: bool,
    pub gather_panel: bool,
    view: View,
    level: f32,
    centred: bool,
    /// When the map last moved towards the waypoint being made.
    glided: f64,
    dragging: bool,
    zooming: bool,
    slider: [f32; 4],
    focus: usize,
    scroll: f32,
    max_scroll: f32,
    hits: Vec<([f32; 4], Action)>,
    hovered: Option<Spot>,
    rebinding: Option<&'static str>,
    /// A modifier held while rebinding: on its own it binds when let go.
    modifier: Option<String>,
    confirm: Option<Order>,
    search: Form,
    find: Form,
    settings: Form,
    invite: Form,
}

/// Some text boxes that share one focus.
pub struct Form {
    pub widgets: Widgets,
    boxes: Vec<(WidgetId, &'static str)>,
}

impl Form {
    pub fn new(boxes: &[(usize, &'static str)]) -> Self {
        let mut widgets = Widgets::new();
        let boxes = boxes
            .iter()
            .map(|(length, hint)| (widgets.add_text_field(TextField::new([0.0, 0.0, 10.0, 16.0], *length)), *hint))
            .collect();
        Self { widgets, boxes }
    }
    pub fn rect(&self, index: usize) -> [f32; 4] {
        self.widgets.text_field(self.boxes[index].0).map_or([0.0; 4], |field| field.rect)
    }
    pub fn is(&self, index: usize, id: Option<WidgetId>) -> bool {
        id == Some(self.boxes[index].0)
    }
    pub fn value(&self, index: usize) -> &str {
        self.widgets.text_field(self.boxes[index].0).map_or("", TextField::value)
    }
    pub fn set(&mut self, index: usize, value: &str) {
        if let Some(field) = self.widgets.text_field_mut(self.boxes[index].0) {
            field.set_value(value);
        }
    }
    pub fn place(&mut self, index: usize, rect: [f32; 4]) {
        let (id, hint) = self.boxes[index];
        if let Some(field) = self.widgets.text_field_mut(id) {
            field.rect = rect;
            field.suggestion = field.value().is_empty().then(|| hint.to_owned());
        }
    }
    pub fn draw(&mut self, draw: &mut dyn DrawContext, host: &dyn ClientHost, mouse: [f32; 2]) {
        let _ = self.widgets.draw(draw, host, mouse);
    }
}

const NAME: usize = 0;
const PLACE: usize = 1;
const COLOUR: usize = 4;
const COLOURS: [u32; 8] =
    [0xFF_FFFF, 0xFF_5555, 0xFF_AA00, 0xFF_FF55, 0x55_FF55, 0x55_FFFF, 0x55_55FF, 0xFF_55FF];

/// A waypoint being made or changed.
pub struct Editor {
    pub index: Option<usize>,
    pub icon: usize,
    pub visibility: Visibility,
    form: Form,
}

impl Editor {
    pub fn new(index: Option<usize>, waypoint: &Waypoint) -> Self {
        let form = Form::new(&[(40, "Name"), (6, "X"), (6, "Y"), (6, "Z"), (7, "#RRGGBB")]);
        let mut editor = Self { index, icon: waypoint.icon, visibility: waypoint.visibility, form };
        editor.form.set(NAME, &waypoint.name);
        editor.put_at(waypoint.at);
        editor.colour(waypoint.colour);
        editor
    }
    pub fn put_at(&mut self, at: [i32; 3]) {
        for (i, n) in at.into_iter().enumerate() {
            self.form.set(PLACE + i, &n.to_string());
        }
    }
    pub fn colour(&mut self, rgb: u32) {
        self.form.set(COLOUR, &format!("#{rgb:06X}"));
    }
    fn move_to(&mut self, [x, z]: [f64; 2]) {
        self.form.set(PLACE, &format!("{:.0}", x.floor()));
        self.form.set(PLACE + 2, &format!("{:.0}", z.floor()));
    }
    fn place(&self) -> Option<[i32; 3]> {
        let number = |i: usize| self.form.value(PLACE + i).trim().parse().ok();
        Some([number(0)?, number(1).unwrap_or(0), number(2)?])
    }
    /// None while a box holds something unusable.
    pub fn waypoint(&self) -> Option<Waypoint> {
        Some(Waypoint {
            at: self.place()?,
            name: waypoints::tidy(self.form.value(NAME)),
            icon: self.icon,
            colour: waypoints::colour(self.form.value(COLOUR))?,
            visibility: self.visibility,
        })
    }
}

impl Default for Menu {
    fn default() -> Self {
        Self {
            bank: Bank::default(),
            web: Web::default(),
            tools: Tools::default(),
            tab: Tab::Map,
            nearby: Vec::new(),
            queue: Vec::new(),
            sort: Sort::Added,
            selected: BTreeSet::new(),
            editor: None,
            territories: false,
            gather_panel: false,
            view: View { rect: [0.0; 4], centre: [0.0; 2], zoom: 1.0, turn: 0.0 },
            level: FIRST_ZOOM,
            centred: false,
            glided: 0.0,
            dragging: false,
            zooming: false,
            slider: [0.0; 4],
            focus: usize::MAX,
            scroll: 0.0,
            max_scroll: 0.0,
            hits: Vec::new(),
            hovered: None,
            rebinding: None,
            modifier: None,
            confirm: None,
            search: Form::new(&[(40, "Search quests")]),
            find: Form::new(&[(40, "Search waypoints")]),
            settings: Form::new(&[(40, "Search settings")]),
            invite: Form::new(&[(100, "Names, by spaces or commas")]),
        }
    }
}

/// What the player has, for the shopping list.
struct Owned<'a> {
    carried: &'a HashMap<String, u32>,
    bank: &'a Bank,
}

impl Stock for Owned<'_> {
    fn carried(&self, name: &str) -> u32 {
        self.carried.get(name).copied().unwrap_or(0)
    }
    fn banked(&self, name: &str) -> u32 {
        self.bank.count(name)
    }
}

impl Menu {
    /// Called when the screen opens or the tab changes.
    pub fn show(&mut self, tab: Tab) {
        self.tab = tab;
        self.scroll = 0.0;
        self.rebinding = None;
        self.modifier = None;
        self.confirm = None;
        self.dragging = false;
        self.zooming = false;
        self.editor = None;
        self.gather_panel = false;
        self.hits.clear();
    }
    /// The next frame puts the player in the middle of the map.
    pub fn centre(&mut self) {
        self.centred = false;
    }
    pub fn centre_on(&mut self, at: [i32; 3]) {
        self.centred = true;
        self.view.centre = [f64::from(at[0]) + 0.5, f64::from(at[2]) + 0.5];
        self.level = self.level.max(FIRST_ZOOM);
    }
    /// Goes to the next marker.
    pub fn next_marker(&mut self, markers: &[Marker]) {
        if !markers.is_empty() {
            self.focus = self.focus.wrapping_add(1) % markers.len();
            self.centre_on(markers[self.focus].at);
        }
    }
    pub fn rebind(&mut self, id: &'static str) {
        self.rebinding = Some(id);
        self.modifier = None;
    }
    pub fn take_invites(&mut self) -> Vec<String> {
        let typed = names(self.invite.value(0));
        self.invite.set(0, "");
        typed
    }
    pub fn edit(&mut self, index: Option<usize>, waypoint: &Waypoint, host: &dyn ClientHost) {
        self.tab = Tab::Map;
        self.gather_panel = false;
        if !self.centred {
            self.centre_on(waypoint.at);
        }
        let mut editor = Editor::new(index, waypoint);
        let name = editor.form.boxes[NAME].0;
        editor.form.widgets.set_focus(host, Some(name));
        self.editor = Some(editor);
    }
    pub fn zoom_by(&mut self, by: f32) {
        self.set_zoom(self.level + by);
    }
    fn set_zoom(&mut self, level: f32) {
        self.level = level.clamp(ZOOM_LEVELS[0], ZOOM_LEVELS[1]);
    }

    pub fn draw(&mut self, scene: &Scene<'_>, lists: &Lists<'_>, seen: &mut Seen, host: &dyn ClientHost, draw: &mut dyn DrawContext, mouse: [f32; 2]) {
        self.hits.clear();
        self.hovered = None;
        let [width, height] = draw.size();
        draw.fill([0.0, 0.0, width, height], 0x9000_0000);
        // Long names get more room than short ones.
        let words = TABS.map(|(_, label)| draw.text_width(label));
        let pad = ((width - 16.0 - words.iter().sum::<f32>()) / TABS.len() as f32).clamp(4.0, 40.0);
        let mut left = 8.0;
        for ((tab, label), word) in TABS.into_iter().zip(words) {
            self.button(draw, [left, 6.0, word + pad - 2.0, ROW], label, Action::Open(tab), mouse, tab != self.tab);
            left += word + pad;
        }
        let body = [8.0, 30.0, width - 16.0, height - 38.0];
        match self.tab {
            Tab::Map => self.draw_map(scene, seen, host, draw, mouse),
            Tab::Quests => self.draw_quests(scene, host, draw, body, mouse),
            Tab::Waypoints => self.draw_waypoints(scene, lists, host, draw, body, mouse),
            Tab::Party => self.draw_party(lists, host, draw, body, mouse),
            Tab::Bank => {
                self.max_scroll = self.bank.draw(host, draw, body, mouse, self.scroll);
                self.scroll = self.scroll.min(self.max_scroll);
            }
            Tab::Raids => self.draw_raids(lists, draw, body),
            Tab::Look => self.draw_look(host, draw, body, mouse),
            Tab::Tools => self.tools.draw(host, draw, body, mouse, &Owned { carried: lists.carried, bank: &self.bank }),
            Tab::Settings => self.draw_settings(host, draw, body, mouse),
            Tab::Support => {
                let rect = support::draw_page(draw, body);
                self.button(draw, rect, support::LABEL, Action::Support, mouse, true);
            }
        }
        if self.hits.iter().any(|(rect, _)| inside(*rect, mouse)) {
            draw.request_cursor(CursorShape::PointingHand);
        }
    }

    fn button(&mut self, draw: &mut dyn DrawContext, rect: [f32; 4], label: &str, action: Action, mouse: [f32; 2], active: bool) {
        let _ = draw.widget_button(rect, &Text::literal(label), active, active && inside(rect, mouse));
        if active {
            self.hits.push((rect, action));
        }
    }

    fn icon_button(&mut self, draw: &mut dyn DrawContext, rect: [f32; 4], icon: usize, rgb: u32, action: Action, mouse: [f32; 2], lit: bool) {
        let over = inside(rect, mouse);
        draw.fill(rect, if lit { 0xE050_6070 } else if over { 0xE030_3840 } else { 0xC010_1218 });
        let mut paint = Paint::new();
        paint.icon(icon, [rect[0] + rect[2] / 2.0, rect[1] + rect[3] / 2.0], 1.0, 0.0, faded(rgb, 1.0));
        paint.draw(draw);
        self.hits.push((rect, action));
    }

    fn draw_map(&mut self, scene: &Scene<'_>, seen: &mut Seen, host: &dyn ClientHost, draw: &mut dyn DrawContext, mouse: [f32; 2]) {
        let [width, height] = draw.size();
        let mut whole = [0.0, 28.0, width, height - 28.0];
        if self.editor.is_some() {
            let form = (width * 0.48).min(250.0);
            whole = [form, 28.0, width - form, height - 28.0];
        }
        self.view.rect = map::inner(whole);
        self.view.zoom = zoom_of(self.level, scene.gui_scale);
        if !self.centred {
            self.centred = true;
            self.view.centre = [scene.at[0], scene.at[2]];
            if !world::mapped(scene.at[0], scene.at[2]) {
                self.view.centre = world::WORLD_CENTRE;
                self.level = WORLD_ZOOM;
                self.view.zoom = zoom_of(self.level, scene.gui_scale);
            }
        }
        let now = host.millis() as f64;
        let since = (now - std::mem::replace(&mut self.glided, now)).clamp(0.0, 50.0);
        if !self.dragging
            && let Some([x, _, z]) = self.editor.as_ref().and_then(Editor::place)
        {
            self.view.glide([f64::from(x) + 0.5, f64::from(z) + 0.5], since);
        }
        let view = self.view;
        let territories = self.territories || host.modifiers().bits & CONTROL != 0;
        let over_panel = self.gather_panel && inside(self.gather_rect(draw), mouse);
        let on_map = if over_panel { [-1.0, -1.0] } else { mouse };
        let shown = map::draw_map(host, draw, &view, scene, seen, on_map, territories);
        map::frame(draw, whole);
        if self.dragging {
            draw.request_cursor(CursorShape::ResizeAll);
        }
        let [left, top, wide, tall] = view.rect;
        let middle = left + wide / 2.0;
        let bottom = top + tall;
        if let Some(editor) = &self.editor {
            if let Some(waypoint) = editor.waypoint()
                && draw.push_clip(view.rect).is_ok()
            {
                let at = view.to_screen(f64::from(waypoint.at[0]) + 0.5, f64::from(waypoint.at[2]) + 0.5);
                let mut paint = Paint::new();
                paint.icon(waypoint.icon, at, 1.2, 0.0, faded(waypoint.colour, 1.0));
                paint.draw(draw);
                let _ = draw.pop_clip();
            }
            self.draw_editor(scene, host, draw, whole[0], mouse);
            return;
        }

        let point = view.to_world(mouse);
        if view.contains(mouse) {
            let line = format!("{:.0}, {:.0}", point[0].floor(), point[1].floor());
            draw.text(&line, [middle - draw.text_width(&line) / 2.0, bottom - 38.0], WHITE, true);
        }
        self.draw_zoom(draw, [left + wide - 26.0, bottom - 128.0], mouse);
        let tip = self.draw_toolbar(scene, host, draw, [middle, bottom - 25.0], mouse);
        if self.gather_panel {
            self.draw_gather(scene, draw, mouse);
        }
        if let Some(lines) = tip {
            let lines: Vec<Text> = lines.iter().map(|l| Text::literal(*l)).collect();
            let _ = draw.gui_tooltip(&lines, mouse);
        } else if self.hits.iter().all(|(rect, _)| !inside(*rect, mouse)) {
            if let (Some(t), None) = (shown.territory, &shown.hovered) {
                let made = format!("Makes: {}", t.makes.replace(',', ", "));
                let links = format!("Routes: {}", t.links.join(", "));
                let owner = crate::owners::of(t.name).filter(|_| on(host, "map_owners")).map(|owner| {
                    let held = crate::owners::span(crate::chat::unix().saturating_sub(owner.since));
                    format!("Held by {} [{}] for {held}", owner.guild, owner.prefix)
                });
                let lines: Vec<Text> = [t.name.to_owned()].into_iter().chain(owner).chain([made, links]).map(Text::literal).collect();
                let _ = draw.gui_tooltip(&lines, mouse);
            }
            self.hovered = shown.hovered;
        }
    }

    fn draw_toolbar(&mut self, scene: &Scene<'_>, host: &dyn ClientHost, draw: &mut dyn DrawContext, [middle, y]: [f32; 2], mouse: [f32; 2]) -> Option<&'static [&'static str]> {
        let here = scene.at.map(|v| v.floor() as i32);
        let which = crate::settings::chosen(host, map::QUESTS);
        let quests: &[&str] = match which {
            0 => &["Quests: none", "Click: selected ones"],
            1 => &["Quests: selected", "The tracked one and those you follow", "Click: also those you can start"],
            _ if scene.book.is_empty() => &["Quests: you can start", "Scroll through your content book once,", "so the map knows which those are", "Click: none"],
            _ => &["Quests: you can start", "As seen in your content book", "Click: none"],
        };
        let tools: [(&str, Action, bool, &[&str]); 8] = [
            ("quest_icon", Action::Set(map::QUESTS, ((which + 1) % 3).to_string()), which > 0, quests),
            ("add_icon", Action::Edit(None, here), false, &["New waypoint", "Where you stand"]),
            ("waypoint_focus_icon", Action::NextMarker, false, &["Centre", "Click: next marker", "Shift + click: you"]),
            (
                "share_icon",
                Action::Share { party: false, marker: false },
                false,
                &["Share where you are", "Click: with your guild", "Right-click: with your party", "Shift: the first marker instead"],
            ),
            ("waypoint_manager_icon", Action::Open(Tab::Waypoints), false, &["Manage waypoints"]),
            ("tool", Action::GatherPanel, self.gather_panel, &["Gathering nodes", "Choose which to show"]),
            ("defense_filter_icon", Action::Territories, self.territories, &["Guild territories", "Or hold Ctrl", "Owners need the network, so they aren't shown"]),
            (
                "help_icon",
                Action::GatherPanel,
                false,
                &[
                    "Left click an icon: follow it",
                    "Shift + left click: follow it too",
                    "Left click a marker: stop following",
                    "Middle click: follow any spot",
                    "Shift + middle click: make or edit a waypoint",
                    "Alt + middle click: delete a waypoint",
                    "Right click: centre on you",
                    "Shift + right click: next marker",
                    "Ctrl: show territories",
                ],
            ),
        ];
        let left = middle - tools.len() as f32 * 11.0;
        let mut tip = None;
        for (i, (icon, action, lit, lines)) in tools.into_iter().enumerate() {
            let rect = [left + i as f32 * 22.0, y, 21.0, 21.0];
            self.icon_button(draw, rect, world::icon(icon), 0xFF_FFFF, action, mouse, lit);
            if icon == "help_icon" {
                self.hits.pop();
            }
            if inside(rect, mouse) {
                tip = Some(lines);
            }
        }
        tip
    }

    fn draw_zoom(&mut self, draw: &mut dyn DrawContext, [x, y]: [f32; 2], mouse: [f32; 2]) {
        self.button(draw, [x, y, 18.0, 16.0], "+", Action::Zoom(5.0), mouse, self.level < ZOOM_LEVELS[1]);
        self.slider = [x + 3.0, y + 18.0, 12.0, 76.0];
        let [sx, sy, sw, sh] = self.slider;
        draw.fill([x + 7.0, sy, 4.0, sh], 0xC010_1218);
        let at = sy + (1.0 - (self.level - 1.0) / 99.0) * (sh - 5.0);
        let lit = self.zooming || inside(self.slider, mouse);
        draw.fill([sx, at, sw, 5.0], if lit { WHITE } else { 0xFFC0_C0C0 });
        self.button(draw, [x, y + 96.0, 18.0, 16.0], "-", Action::Zoom(-5.0), mouse, self.level > ZOOM_LEVELS[0]);
        let label = format!("Zoom {:.0}", self.level);
        draw.text(&label, [x + 18.0 - draw.text_width(&label), y - 11.0], WHITE, true);
    }

    fn slide(&mut self, y: f32) {
        let [_, top, _, height] = self.slider;
        self.set_zoom(1.0 + 99.0 * (1.0 - (y - top - 2.5) / (height - 5.0)));
    }

    fn gather_rect(&self, draw: &dyn DrawContext) -> [f32; 4] {
        let [width, height] = draw.size();
        let wide = 236.0_f32.min(width - 40.0);
        [14.0, 38.0, wide, (height - 110.0).min(320.0)]
    }

    fn draw_gather(&mut self, scene: &Scene<'_>, draw: &mut dyn DrawContext, mouse: [f32; 2]) {
        let rect = self.gather_rect(draw);
        // What lies under the panel can't be clicked through it.
        self.hits.retain(|(hit, _)| !inside(rect, [hit[0] + 1.0, hit[1] + 1.0]));
        let [x, y, w, h] = rect;
        draw.fill(rect, 0xF010_1218);
        let all = world::resources();
        let professions = ["mining", "woodcutting", "farming", "fishing"];
        for (i, profession) in professions.into_iter().enumerate() {
            let list: Vec<usize> = (0..all.len()).filter(|i| all[*i].profession == profession).collect();
            let shown = list.iter().all(|i| scene.gather.contains(i));
            let at = [x + 4.0 + i as f32 * 24.0, y + 4.0, 21.0, 21.0];
            self.icon_button(draw, at, world::icon(profession), 0xFF_FFFF, Action::Gather(list, !shown), mouse, shown);
        }
        let none = !scene.gather.is_empty();
        self.button(draw, [x + w - 72.0, y + 4.0, 68.0, ROW], "Hide all", Action::Gather((0..all.len()).collect(), false), mouse, none);
        self.list(draw, [x + 4.0, y + 28.0, w - 8.0, h - 32.0], all.len(), |menu, draw, i, [x, y, w, _]| {
            let shown = scene.gather.contains(&i);
            let mut paint = Paint::new();
            paint.icon(world::icon(all[i].profession), [x + 9.0, y + 9.0], 0.8, 0.0, WHITE);
            paint.draw(draw);
            draw.text(all[i].name, [x + 22.0, y + 5.0], gold_if(shown), true);
            draw.text(&format!("Lv. {}", all[i].level), [x + 96.0, y + 5.0], GREY, true);
            let label = if shown { "Hide" } else { "Show" };
            menu.button(draw, [x + w - 52.0, y, 50.0, ROW - 2.0], label, Action::Gather(vec![i], !shown), mouse, true);
        });
    }

    fn draw_editor(&mut self, scene: &Scene<'_>, host: &dyn ClientHost, draw: &mut dyn DrawContext, width: f32, mouse: [f32; 2]) {
        let Some(mut editor) = self.editor.take() else { return };
        let (x, w) = (8.0, width - 16.0);
        let mut y = 36.0;
        draw.text(if editor.index.is_some() { "Edit waypoint" } else { "New waypoint" }, [x, y], GOLD, true);
        y += 14.0;
        editor.form.place(NAME, [x, y, w, 18.0]);
        y += 26.0;
        let third = w / 3.0;
        for i in 0..3 {
            draw.text(["X", "Y", "Z"][i], [x + i as f32 * third, y], GREY, true);
            editor.form.place(PLACE + i, [x + i as f32 * third, y + 10.0, third - 4.0, 18.0]);
        }
        y += 32.0;
        let here = scene.at.map(|v| v.floor() as i32);
        self.button(draw, [x, y, w / 2.0 - 2.0, ROW], "Where I am", Action::PutAt(here), mouse, true);
        draw.text("or right-click", [x + w / 2.0 + 4.0, y + 1.0], GREY, true);
        draw.text("the map", [x + w / 2.0 + 4.0, y + 11.0], GREY, true);
        y += 28.0;
        let rgb = editor.waypoint().map_or(0xFF_FFFF, |w| w.colour);
        draw.text("Icon", [x, y], GREY, true);
        y += 10.0;
        let columns = ((w / 23.0) as usize).max(1);
        for icon in 0..WAYPOINT_ICONS {
            let at = [x + (icon % columns) as f32 * 23.0, y + (icon / columns) as f32 * 23.0, 22.0, 22.0];
            self.icon_button(draw, at, icon, rgb, Action::PickIcon(icon), mouse, icon == editor.icon);
        }
        y += WAYPOINT_ICONS.div_ceil(columns) as f32 * 23.0 + 6.0;
        draw.text("Colour", [x, y], GREY, true);
        y += 10.0;
        editor.form.place(COLOUR, [x, y, 60.0, 18.0]);
        for (i, rgb) in COLOURS.into_iter().enumerate() {
            let at = [x + 66.0 + (i % 4) as f32 * 14.0, y - 2.0 + (i / 4) as f32 * 12.0, 12.0, 10.0];
            draw.fill(at, 0xFF00_0000);
            draw.fill([at[0] + 1.0, at[1] + 1.0, 10.0, 8.0], faded(rgb, 1.0));
            self.hits.push((at, Action::PickColour(rgb)));
        }
        y += 28.0;
        draw.text("Visibility", [x, y], GREY, true);
        self.button(draw, [x, y + 10.0, w, ROW], editor.visibility.label(), Action::NextVisibility, mouse, true);
        y += 38.0;
        self.button(draw, [x, y, w / 2.0 - 2.0, ROW], "Cancel", Action::CancelEdit, mouse, true);
        let usable = editor.waypoint().is_some();
        self.button(draw, [x + w / 2.0 + 2.0, y, w / 2.0 - 2.0, ROW], "Save", Action::SaveEdit, mouse, usable);
        if let Some(index) = editor.index {
            self.button(draw, [x, y + 24.0, w, ROW], "Delete", Action::Delete(vec![index]), mouse, true);
        }
        editor.form.draw(draw, host, mouse);
        self.editor = Some(editor);
    }

    fn draw_quests(&mut self, scene: &Scene<'_>, host: &dyn ClientHost, draw: &mut dyn DrawContext, body: [f32; 4], mouse: [f32; 2]) {
        let [x, y, width, height] = body;
        self.search.place(0, [x, y, 180.0_f32.min(width), 18.0]);
        self.search.draw(draw, host, mouse);
        let quests = world::quests(self.search.value(0), scene.at);
        draw.text(&format!("{} found, nearest first", quests.len()), [x + 188.0, y + 5.0], GREY, true);
        let list = [x, y + 22.0, width, height - 22.0];
        self.list(draw, list, quests.len(), |menu, draw, i, rect| {
            let quest = quests[i];
            let marked = scene.markers.iter().position(|m| m.at == quest.at);
            let mut paint = Paint::new();
            paint.icon(quest.icon, [rect[0] + 10.0, rect[1] + 9.0], 0.75, 0.0, WHITE);
            paint.draw(draw);
            draw.text(quest.name, [rect[0] + 22.0, rect[1] + 5.0], gold_if(marked.is_some()), true);
            let level = if quest.level > 0 { format!("Lv. {}  ", quest.level) } else { String::new() };
            let away = format!("{level}{:.0} m", world::distance(quest.at, scene.at));
            let right = rect[0] + rect[2] - 124.0;
            draw.text(&away, [right - 6.0 - draw.text_width(&away), rect[1] + 5.0], GREY, true);
            let marker = Marker { at: quest.at, name: quest.name.to_owned(), icon: world::icon("waypoint"), colour: 0xFF_FFFF };
            let (label, action) = marked.map_or(("Follow", Action::Mark(marker, false)), |i| ("Stop", Action::Unmark(i)));
            menu.button(draw, [right, rect[1], 60.0, ROW - 2.0], label, action, mouse, true);
            menu.button(draw, [right + 62.0, rect[1], 60.0, ROW - 2.0], "Show", Action::ShowOnMap(quest.at), mouse, true);
        });
    }

    fn draw_waypoints(&mut self, scene: &Scene<'_>, lists: &Lists<'_>, host: &dyn ClientHost, draw: &mut dyn DrawContext, body: [f32; 4], mouse: [f32; 2]) {
        let [x, y, width, height] = body;
        let listed = waypoints::listed(scene.waypoints, self.find.value(0), self.sort, scene.at);
        self.selected.retain(|i| *i < scene.waypoints.len());
        let picked: Vec<usize> = self.selected.iter().copied().collect();
        let some = !picked.is_empty();
        let chosen = if some { picked.clone() } else { listed.clone() };
        let each = width / 4.0;
        self.find.place(0, [x, y, each * 2.0 - 4.0, 18.0]);
        self.find.draw(draw, host, mouse);
        let cell = |column: f32, row: f32| [x + column * each, y + row * 22.0, each - 2.0, ROW];
        let here = scene.at.map(|v| v.floor() as i32);
        let any = !chosen.is_empty();
        self.button(draw, cell(2.0, 0.0), self.sort.label(), Action::NextSort, mouse, true);
        self.button(draw, cell(3.0, 0.0), "Add", Action::Edit(None, here), mouse, true);
        self.button(draw, cell(0.0, 1.0), if some { "Deselect" } else { "Select all" }, Action::SelectAll(if some { Vec::new() } else { listed.clone() }), mouse, any);
        self.button(draw, cell(1.0, 1.0), if some { "Follow selected" } else { "Follow all" }, Action::MarkAll(chosen.clone()), mouse, any);
        self.button(draw, cell(2.0, 1.0), "Stop following", Action::ClearMarkers, mouse, !scene.markers.is_empty());
        self.button(draw, cell(3.0, 1.0), "Delete selected", Action::Delete(picked), mouse, some);
        self.button(draw, cell(0.0, 2.0), "Undo delete", Action::UndoDelete, mouse, lists.deleted);
        self.button(draw, cell(1.0, 2.0), "Export", Action::Export(chosen), mouse, any);
        self.button(draw, cell(2.0, 2.0), "Import", Action::Import, mouse, true);
        draw.text(&format!("{} of {}", listed.len(), scene.waypoints.len()), [x + 3.0 * each + 4.0, y + 50.0], GREY, true);
        let mut top = y + 68.0;
        if let Some(notice) = lists.notice {
            draw.text(notice, [x + 4.0, top], GOLD, true);
            top += 12.0;
        }
        if listed.is_empty() {
            let line = if scene.waypoints.is_empty() { "You have no waypoints yet" } else { "None match" };
            draw.text(line, [x + 4.0, top + 5.0], GREY, true);
        }
        self.list(draw, [x, top, width, y + height - top], listed.len(), |menu, draw, i, [x, y, w, _]| {
            let index = listed[i];
            let waypoint = &scene.waypoints[index];
            let lit = menu.selected.contains(&index);
            draw.fill([x, y, w, ROW - 2.0], if lit { 0xC040_5060 } else { PANEL });
            let right = x + w - 162.0;
            menu.hits.push(([x, y, right - x, ROW - 2.0], Action::Select(index)));
            let mut paint = Paint::new();
            paint.icon(waypoint.icon, [x + 10.0, y + 9.0], 0.8, 0.0, faded(waypoint.colour, 1.0));
            paint.draw(draw);
            let marked = scene.markers.iter().position(|m| m.at == waypoint.at);
            let place = format!("{:.0} m", world::distance(waypoint.at, scene.at));
            draw.text(&place, [right - 6.0 - draw.text_width(&place), y + 5.0], GREY, true);
            let name = if waypoint.name.is_empty() { "(no name)" } else { &waypoint.name };
            if draw.push_clip([x, y, right - x - 10.0 - draw.text_width(&place), ROW]).is_ok() {
                draw.text(name, [x + 22.0, y + 5.0], gold_if(marked.is_some()), true);
                let _ = draw.pop_clip();
            }
            let (label, action) = marked.map_or(("Follow", Action::Mark(waypoint.marker(), true)), |i| ("Stop", Action::Unmark(i)));
            for (at, wide, label, action) in [
                (0.0, 46.0, label, action),
                (48.0, 40.0, "Show", Action::ShowOnMap(waypoint.at)),
                (90.0, 34.0, "Edit", Action::Edit(Some(index), waypoint.at)),
                (126.0, 36.0, "Del", Action::Delete(vec![index])),
            ] {
                menu.button(draw, [right + at, y, wide, ROW - 2.0], label, action, mouse, true);
            }
        });
    }

    /// Bests and averages of each raid at the top, then the runs, newest first.
    fn draw_raids(&mut self, lists: &Lists<'_>, draw: &mut dyn DrawContext, body: [f32; 4]) {
        const LINE: f32 = 11.0;
        let [x, y, width, height] = body;
        let raids = lists.raids;
        let mut top = y + 4.0;
        if let Some(session) = raids.session(lists.now) {
            draw.text(&format!("This session: {session}"), [x + 4.0, top], GOLD, true);
            top += LINE + 4.0;
        }
        for (kind, wins) in KINDS.map(|kind| (kind, raids.past.iter().filter(|d| d.kind == kind && d.won).map(|d| d.time).collect::<Vec<_>>())) {
            let text = if wins.is_empty() {
                "no runs yet".to_owned()
            } else {
                let mean = wins.iter().sum::<u64>() / wins.len() as u64;
                format!("{} runs, best {}, average {}", wins.len(), clock(raids.best(kind).unwrap_or(0) / 1000), clock(mean / 1000))
            };
            draw.text(kind.name(), [x + 4.0, top], WHITE, true);
            draw.text(&text, [x + 150.0, top], GREY, true);
            top += LINE;
        }
        top += 6.0;
        let view = [x, top, width, y + height - top];
        self.max_scroll = (raids.past.len() as f32 * LINE * 2.0 - view[3]).max(0.0);
        self.scroll = self.scroll.min(self.max_scroll);
        let _ = draw.push_clip(view);
        let mut line = top - self.scroll;
        for run in raids.past.iter().rev() {
            if line > top - LINE * 2.0 && line < y + height {
                let how = if run.won { "completed" } else { "failed" };
                draw.text(&format!("{} {how} in {}", run.kind.short(), clock(run.time / 1000)), [x + 4.0, line], if run.won { WHITE } else { 0xFFFF_7070 }, true);
                let mut left = x + 12.0;
                for room in &run.rooms {
                    let text = format!("{} {}", room.name, clock(room.time / 1000));
                    let first = run.won && best_room(&raids.past, run.kind, &room.name) == Some(room.time);
                    draw.text(&text, [left, line + LINE], if first { GOLD } else { GREY }, true);
                    left += draw.text_width(&text) + 10.0;
                }
            }
            line += LINE * 2.0;
        }
        let _ = draw.pop_clip();
    }

    fn draw_look(&mut self, host: &dyn ClientHost, draw: &mut dyn DrawContext, body: [f32; 4], mouse: [f32; 2]) {
        let [x, y, width, height] = body;
        let form = self.web.form.get_or_insert_with(|| Form::new(&[(30, "Player, guild or ranking")]));
        form.place(0, [x, y, 150.0_f32.min(width), 18.0]);
        form.draw(draw, host, mouse);
        let typed = self.web.typed();
        let some = !typed.is_empty();
        let asks = [
            ("Player", Ask::Player(typed.clone()), some),
            ("Guild", Ask::Guild(typed.clone()), some),
            ("Ranking", Ask::Board(typed), true),
            ("Loot pools", Ask::Loot, true),
        ];
        for (i, (label, ask, active)) in asks.into_iter().enumerate() {
            self.button(draw, [x + 156.0 + i as f32 * 64.0, y, 62.0, 18.0], label, Action::Look(ask), mouse, active);
        }
        self.max_scroll = self.web.draw(draw, [x, y + 24.0, width, height - 24.0], self.scroll);
        self.scroll = self.scroll.min(self.max_scroll);
    }

    fn draw_party(&mut self, lists: &Lists<'_>, host: &dyn ClientHost, draw: &mut dyn DrawContext, body: [f32; 4], mouse: [f32; 2]) {
        const MOST: usize = 10;
        let [x, y, width, height] = body;
        let party = lists.party;
        let members = party.members.as_deref();
        let joined = members.unwrap_or_default();
        let leads = party.leader.as_deref() == Some(lists.own);
        let each = (width / 4.0).min(110.0);
        let mut left = x;
        for (label, order, active) in [
            ("Refresh", Order::List, true),
            ("Create party", Order::Create, joined.is_empty()),
            ("Leave party", Order::Leave, !joined.is_empty()),
            ("Disband", Order::Disband, leads),
        ] {
            self.order_button(draw, [left, y, each - 2.0, ROW], label, order, mouse, active);
            left += each;
        }
        let mut top = y + 26.0;
        if let Some(name) = &party.invited_by {
            draw.text(&format!("{name} invited you"), [x + 4.0, top + 5.0], GOLD, true);
            self.order_button(draw, [x + 180.0, top, 60.0, ROW - 2.0], "Join", Order::Join(name.clone()), mouse, true);
            top += ROW + 2.0;
        }
        self.invite.place(0, [x, top, (width - 70.0).min(260.0), 18.0]);
        self.invite.draw(draw, host, mouse);
        let typed = !names(self.invite.value(0)).is_empty();
        self.button(draw, [x + (width - 70.0).min(260.0) + 4.0, top - 1.0, 60.0, ROW], "Invite", Action::InviteTyped, mouse, typed);
        top += 26.0;

        let half = (width - 8.0) / 2.0;
        draw.text(&format!("Members: {}/{MOST}", joined.len()), [x + 4.0, top], GOLD, true);
        draw.text("Players nearby", [x + half + 12.0, top], GOLD, true);
        top += 12.0;
        let rows = ((y + height - top) / ROW).max(0.0) as usize;
        match members {
            None => draw.text("Waiting for the server...", [x + 4.0, top + 5.0], GREY, true),
            Some([]) => draw.text("You're not in a party.", [x + 4.0, top + 5.0], GREY, true),
            Some(_) => {}
        }
        for (i, name) in joined.iter().take(rows).enumerate() {
            let line = top + i as f32 * ROW;
            draw.fill([x, line, half, ROW - 2.0], PANEL);
            let first = party.leader.as_ref() == Some(name);
            let own = name == lists.own;
            let label = if own { format!("{name} (you)") } else { name.clone() };
            draw.text(&label, [x + 4.0, line + 5.0], if first { 0xFFFF_FF55 } else { WHITE }, true);
            if leads && !own {
                let right = x + half;
                self.order_button(draw, [right - 114.0, line, 62.0, ROW - 2.0], "Promote", Order::Promote(name.clone()), mouse, true);
                self.order_button(draw, [right - 50.0, line, 48.0, ROW - 2.0], "Kick", Order::Kick(name.clone()), mouse, true);
            } else if first {
                draw.text("Leader", [x + half - 40.0, line + 5.0], GREY, true);
            }
        }
        let nearby: Vec<String> = self.nearby.iter().filter(|n| !joined.contains(n)).take(rows).cloned().collect();
        for (i, name) in nearby.into_iter().enumerate() {
            let line = top + i as f32 * ROW;
            let left = x + half + 8.0;
            draw.fill([left, line, half, ROW - 2.0], PANEL);
            draw.text(&name, [left + 4.0, line + 5.0], WHITE, true);
            self.order_button(draw, [left + half - 58.0, line, 56.0, ROW - 2.0], "Invite", Order::Invite(name), mouse, true);
        }
    }

    fn order_button(&mut self, draw: &mut dyn DrawContext, rect: [f32; 4], label: &str, order: Order, mouse: [f32; 2], active: bool) {
        let label = if self.confirm.as_ref() == Some(&order) { "Sure?" } else { label };
        self.button(draw, rect, label, Action::Party(order), mouse, active);
    }

    fn draw_settings(&mut self, host: &dyn ClientHost, draw: &mut dyn DrawContext, body: [f32; 4], mouse: [f32; 2]) {
        enum Line {
            Title(&'static str),
            Setting(&'static Setting),
        }
        let [x, y, width, height] = body;
        self.settings.place(0, [x, y, width * 0.5, 18.0]);
        self.settings.draw(draw, host, mouse);
        self.button(draw, [x + width - 126.0, y, 120.0, 18.0], support::LABEL, Action::Support, mouse, true);
        let body = [x, y + 22.0, width, height - 22.0];
        let wanted = self.settings.value(0).trim().to_lowercase();
        let fits = |key: &str| name_of(host, key).to_lowercase().contains(&wanted);
        let mut lines = Vec::new();
        for (title, list) in &settings::GROUPS {
            let all = fits(&format!("{MOD_ID}.group.{title}"));
            let found: Vec<Line> = list.iter().filter(|setting| all || fits(&setting.label())).map(Line::Setting).collect();
            if !found.is_empty() {
                lines.push(Line::Title(title));
                lines.extend(found);
            }
        }
        self.list(draw, body, lines.len(), |menu, draw, i, rect| {
            let [x, y, width, _] = rect;
            let setting = match &lines[i] {
                Line::Title(title) => {
                    let title = name_of(host, &format!("{MOD_ID}.group.{title}"));
                    draw.text(&title, [x + 4.0, y + 7.0], GOLD, true);
                    return;
                }
                Line::Setting(setting) => *setting,
            };
            draw.fill([x, y, width, ROW - 2.0], PANEL);
            let right = x + width - 122.0;
            let control = [right, y, 120.0, ROW - 2.0];
            draw.text(&name_of(host, &setting.label()), [x + 6.0, y + 5.0], WHITE, true);
            match *setting {
                Setting::Choice { key, options, .. } => {
                    let now = settings::chosen(host, key);
                    let label = name_of(host, &settings::option_label(key, options[now]));
                    let next = ((now + 1) % options.len()).to_string();
                    menu.button(draw, control, &label, Action::Set(key, next), mouse, true);
                }
                Setting::Toggle { key, .. } => {
                    let label = if on(host, key) { "On" } else { "Off" };
                    menu.button(draw, control, label, Action::Toggle(key), mouse, true);
                }
                Setting::Range { key, min, max, step, .. } => {
                    let value = settings::number(host, key);
                    let less = Action::Set(key, tenths((value - step).max(min)));
                    let more = Action::Set(key, tenths((value + step).min(max)));
                    menu.button(draw, [right, y, 24.0, ROW - 2.0], "-", less, mouse, value > min);
                    menu.button(draw, [right + 96.0, y, 24.0, ROW - 2.0], "+", more, mouse, value < max);
                    let shown = tenths(value);
                    let middle = right + 60.0 - draw.text_width(&shown) / 2.0;
                    draw.text(&shown, [middle, y + 5.0], WHITE, true);
                }
                Setting::Key { id, .. } => {
                    let label = if menu.rebinding == Some(id) { "Press a key...".to_owned() } else { bound(host, id) };
                    menu.button(draw, control, &label, Action::Rebind(id), mouse, true);
                }
            }
        });
    }

    /// A scrolling list of rows; clicks on a row's hidden part do nothing.
    fn list(&mut self, draw: &mut dyn DrawContext, rect: [f32; 4], rows: usize, mut row: impl FnMut(&mut Self, &mut dyn DrawContext, usize, [f32; 4])) {
        let [x, y, width, height] = rect;
        self.max_scroll = (rows as f32 * ROW - height).max(0.0);
        self.scroll = self.scroll.clamp(0.0, self.max_scroll);
        let before = self.hits.len();
        if draw.push_clip(rect).is_err() {
            return;
        }
        let first = (self.scroll / ROW) as usize;
        let last = rows.min(first + (height / ROW) as usize + 2);
        for i in first..last {
            row(self, draw, i, [x, y + i as f32 * ROW - self.scroll, width - 6.0, ROW]);
        }
        if self.max_scroll > 0.0 {
            let bar = (height * height / (rows as f32 * ROW)).max(12.0);
            let at = y + (height - bar) * self.scroll / self.max_scroll;
            draw.fill([x + width - 4.0, at, 3.0, bar], 0xFF80_8080);
        }
        let _ = draw.pop_clip();
        for (hit, _) in &mut self.hits[before..] {
            let top = hit[1].max(y);
            let bottom = (hit[1] + hit[3]).min(y + height);
            hit[1] = top;
            hit[3] = (bottom - top).max(0.0);
        }
    }

    fn form(&mut self) -> Option<&mut Form> {
        match self.tab {
            Tab::Quests => Some(&mut self.search),
            Tab::Waypoints => Some(&mut self.find),
            Tab::Settings => Some(&mut self.settings),
            Tab::Party => Some(&mut self.invite),
            Tab::Map => self.editor.as_mut().map(|e| &mut e.form),
            Tab::Bank => self.bank.search.as_mut(),
            Tab::Look => self.web.form.as_mut(),
            Tab::Tools => self.tools.form(),
            Tab::Raids | Tab::Support => None,
        }
    }

    pub fn pressed(&mut self, host: &dyn ClientHost, at: [f32; 2], button: i32, modifiers: u32) {
        if let Some(id) = self.rebinding {
            self.finish_binding(id, mouse_name(button), modifiers);
            return;
        }
        if self.tab == Tab::Tools && at[1] > 28.0 {
            self.tools.pressed(host, at, button, modifiers);
            return;
        }
        if self.form().is_some_and(|f| f.widgets.mouse_pressed(host, at, button, modifiers).handled()) {
            return;
        }
        let shift = modifiers & SHIFT != 0;
        if let Some((_, action)) = self.hits.iter().rev().find(|(rect, _)| inside(*rect, at)) {
            let action = match (action.clone(), button) {
                (Action::Share { .. }, 0 | 1) => Action::Share { party: button == 1, marker: shift },
                (Action::NextMarker, 0) if shift => Action::Centre,
                (Action::Zoom(by), 0) if shift => Action::Zoom(by.signum()),
                (action, 0) => action,
                _ => return,
            };
            self.act(action);
            return;
        }
        self.confirm = None;
        if self.tab != Tab::Map {
            return;
        }
        if button == 0 && self.editor.is_none() && inside(self.slider, at) {
            self.zooming = true;
            self.slide(at[1]);
        } else if self.view.contains(at) {
            self.pressed_map(at, button, modifiers);
        }
    }

    /// Wynntils' map clicks, as the toolbar's help lists them.
    fn pressed_map(&mut self, at: [f32; 2], button: i32, modifiers: u32) {
        let [x, z] = self.view.to_world(at).map(|v| v.floor() as i32);
        let shift = modifiers & SHIFT != 0;
        if self.editor.is_some() {
            match button {
                0 => self.dragging = true,
                1 => self.queue.push(Action::PutAt([x, 0, z])),
                _ => {}
            }
            return;
        }
        let action = match (button, self.hovered.clone()) {
            (0, Some(Spot { target: Target::Marker(i), .. })) => Action::Unmark(i),
            (0, Some(spot)) => Action::Mark(spot.marker(), shift),
            (0, None) => {
                self.dragging = true;
                return;
            }
            (1, _) if shift => Action::NextMarker,
            (1, _) => Action::Centre,
            (2, Some(Spot { target: Target::Waypoint(i), at, .. })) if shift => Action::Edit(Some(i), at),
            (2, _) if shift => Action::Edit(None, [x, 0, z]),
            (2, Some(Spot { target: Target::Waypoint(i), .. })) if modifiers & ALT != 0 => Action::Delete(vec![i]),
            (2, _) if modifiers & ALT == 0 => {
                let marker = Marker { at: [x, 0, z], name: String::new(), icon: world::icon("waypoint"), colour: 0xFF_FFFF };
                Action::Mark(marker, false)
            }
            _ => return,
        };
        self.queue.push(action);
    }

    fn act(&mut self, action: Action) {
        if let Action::Party(order) = &action
            && order.needs_a_second_click()
            && self.confirm.as_ref() != Some(order)
        {
            self.confirm = Some(order.clone());
            return;
        }
        self.confirm = None;
        self.queue.push(action);
    }

    pub fn released(&mut self) {
        self.dragging = false;
        self.zooming = false;
    }

    pub fn dragged(&mut self, host: &dyn ClientHost, at: [f32; 2], button: i32, by: [f32; 2]) {
        if self.zooming {
            self.slide(at[1]);
        } else if self.dragging {
            self.view.drag(by);
            if let Some(editor) = &mut self.editor {
                editor.move_to(self.view.centre);
            }
        } else if let Some(form) = self.form() {
            let _ = form.widgets.mouse_dragged(host, at, button);
        }
    }

    pub fn scrolled(&mut self, at: [f32; 2], steps: f64, gui_scale: f32) {
        let panel = self.gather_panel && at[0] < 256.0 && at[1] < 360.0;
        if self.tab == Tab::Map && !panel {
            if self.view.contains(at) {
                self.set_zoom(self.level + 2.0 * steps as f32);
                let at = if self.editor.is_some() { self.view.middle() } else { at };
                self.view.zoom_at(at, zoom_of(self.level, gui_scale));
            }
        } else if self.tab == Tab::Tools {
            self.tools.scrolled(at, steps);
        } else {
            self.scroll = (self.scroll - steps as f32 * ROW).clamp(0.0, self.max_scroll);
        }
    }

    /// Whether the menu used the key.
    pub fn key(&mut self, host: &dyn ClientHost, key: &str, modifiers: u32) -> bool {
        if let Some(id) = self.rebinding {
            if key == "key.keyboard.escape" {
                self.rebinding = None;
            } else if is_modifier(key) {
                self.modifier = Some(key.to_owned());
            } else {
                self.finish_binding(id, key.to_owned(), modifiers);
            }
            return true;
        }
        if key == "key.keyboard.escape" && (self.editor.is_some() || self.gather_panel) {
            self.queue.push(if self.editor.is_some() { Action::CancelEdit } else { Action::GatherPanel });
            return true;
        }
        if self.tab == Tab::Tools {
            return self.tools.key(host, key, modifiers) || self.close_key(host, key);
        }
        let tab = self.tab;
        let Some(form) = self.form().filter(|f| f.widgets.focused().is_some()) else {
            return self.close_key(host, key);
        };
        if let Outcome::Submitted(_) = form.widgets.key_pressed(host, key, modifiers) {
            match tab {
                Tab::Party => self.queue.push(Action::InviteTyped),
                Tab::Map => self.queue.push(Action::SaveEdit),
                Tab::Look => self.queue.push(Action::Look(Ask::Player(self.web.typed()))),
                _ => {}
            }
        }
        // Letters come again as typed characters; Escape still closes the screen.
        key != "key.keyboard.escape"
    }

    fn close_key(&mut self, host: &dyn ClientHost, key: &str) -> bool {
        let wanted = [(settings::MENU_KEY, Tab::Map), (settings::PARTY_KEY, Tab::Party)]
            .into_iter()
            .find(|(id, _)| host.mod_key(MOD_ID, id).is_some_and(|(bound, _)| bound == key));
        if let Some((_, tab)) = wanted {
            self.queue.push(if self.tab == tab { Action::Close } else { Action::Open(tab) });
        }
        wanted.is_some()
    }

    /// Whether keys are free to walk with: on the map, with no box to type in.
    pub fn walks(&self) -> bool {
        self.tab == Tab::Map && self.editor.is_none() && self.rebinding.is_none()
    }

    /// A modifier let go with nothing pressed after it is itself the key.
    pub fn key_released(&mut self, key: &str) {
        if let Some(id) = self.rebinding
            && self.modifier.as_deref() == Some(key)
        {
            self.finish_binding(id, key.to_owned(), 0);
        }
    }

    pub fn typed(&mut self, host: &dyn ClientHost, c: char) -> bool {
        if matches!(self.tab, Tab::Quests | Tab::Waypoints | Tab::Settings) {
            self.scroll = 0.0;
        }
        if self.tab == Tab::Tools {
            return self.tools.typed(host, c);
        }
        self.form().is_some_and(|f| f.widgets.char_typed(host, c).handled())
    }

    fn finish_binding(&mut self, id: &'static str, key: String, modifiers: u32) {
        const SHIFT_CONTROL_ALT: u32 = 7;
        self.rebinding = None;
        self.modifier = None;
        self.queue.push(Action::Bind(id, key, modifiers & SHIFT_CONTROL_ALT));
    }
}

/// Steps of a tenth add up to numbers like 0.7000000000000001.
fn tenths(value: f64) -> String {
    ((value * 100.0).round() / 100.0).to_string()
}

fn is_modifier(key: &str) -> bool {
    [".shift", ".control", ".alt"].iter().any(|end| key.ends_with(end))
}

fn mouse_name(button: i32) -> String {
    match button {
        0 => "key.mouse.left".to_owned(),
        1 => "key.mouse.right".to_owned(),
        2 => "key.mouse.middle".to_owned(),
        n => format!("key.mouse.{}", n + 1),
    }
}

/// `Shift + Mouse 4` for a mod key's current binding.
fn bound(host: &dyn ClientHost, id: &str) -> String {
    let Some((key, modifiers)) = host.mod_key(MOD_ID, id) else { return String::new() };
    let mut label = String::new();
    for (bit, name) in [(1, "Shift + "), (2, "Ctrl + "), (4, "Alt + ")] {
        if modifiers.bits & bit != 0 {
            label.push_str(name);
        }
    }
    let name = host.translate(&key).unwrap_or_else(|| {
        key.trim_start_matches("key.keyboard.").trim_start_matches("key.").replace('.', " ").to_uppercase()
    });
    label + &name
}

fn name_of(host: &dyn ClientHost, key: &str) -> String {
    host.translate(key).unwrap_or_else(|| key.to_owned())
}
