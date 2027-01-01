//! `BaseOptionsScreen`, `PreviewOptionsScreen` and their three screens.
use super::edit::{Background, EditBox};
use super::gfx::{Cx, Dim, Gfx, KeyEvent, LINE_HEIGHT, MouseEvent, colored};
use super::list::{self, Act, Choice, Entry, Kind, List, Nav, Row, V, Widget};
use super::{Goto, Todo};
use crate::config::{
    BossBarOverlapMode, DisplayMode, EntryKind, FluidMode, Id, IconMode, PerspectiveMode, TtsMode, WailaConfig,
};
use crate::entries::{Group, rows};
use crate::json::{J, float_to_string};
use crate::overlay::{self, Over};
use crate::render::THEMES;
use crate::state::{self, State, cfg};
use crate::text::{has, i18n, join, lit, tr};
use mod_api::{CursorShape, ItemStack, Text};

const MAX_NAME_LENGTH: usize = 100;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Which {
    Jade,
    Plugins,
    Profiles,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Focus {
    None,
    Nav,
    Search,
    List,
    Save,
    Cancel,
    Preview,
}

/// The entries `WailaConfigScreen` changes itself.
#[derive(Default)]
struct Known {
    style: usize,
    opacity: usize,
    theme: usize,
    enable_profiles: usize,
}

pub struct Options {
    which: Which,
    pub list: List,
    nav: Nav,
    search: EditBox,
    size: [i32; 2],
    focus: Focus,
    known: Known,
    /// `recoverKeysAction`: the keys when the screen was made.
    keys: Vec<String>,
    /// `enableProfiles` and `profileIndex` then.
    profile: (bool, usize),
    adjusting: bool,
    drag: Option<[f64; 2]>,
    /// `Screen.isDragging`.
    dragging: bool,
    invalid: Option<usize>,
    /// `ProfileEntry.originalName`: a preset's translated name, saved only once changed.
    originals: [Option<String>; 4],
}

/// `Edit` of the active config.
fn set(f: impl FnOnce(&mut WailaConfig)) {
    state::edit(|s| f(s.current_mut()));
}

fn io(result: Option<std::io::Result<()>>) {
    if let Some(Err(e)) = result {
        log::error!("Failed to write config files: {e}");
    }
}

/// `Overlay.applyTheme`.
fn apply_theme(id: &Id) {
    set(|c| c.overlay.active_theme = id.clone());
    overlay::apply_theme();
}

fn theme_name(id: &Id) -> Text {
    tr(&format!("jade.theme.{}.{}", id.ns, id.path.replace('/', ".")), [])
}

fn whole(v: f32) -> f32 {
    // `Math.round`
    (v + 0.5).floor()
}

/// `InputOptionValue.INTEGER` and `FLOAT`.
fn digits(s: &str) -> &str {
    s.strip_prefix(['-', '+']).unwrap_or(s)
}
fn integer(s: &str) -> Option<i32> {
    let d = digits(s);
    (!d.is_empty() && d.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse().ok()).flatten()
}
fn float(s: &str) -> Option<f32> {
    let d = digits(s);
    let ok = match d.split_once(['.', ',']) {
        Some((a, b)) => a.bytes().chain(b.bytes()).all(|b| b.is_ascii_digit()) && !b.is_empty(),
        None => !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()),
    };
    ok.then(|| s.replace(',', ".").parse().ok()).flatten()
}

macro_rules! toggles {
    ($l:ident $cx:ident $($name:literal $a:ident . $b:ident;)+) => {$(
        $l.toggle($cx, $name, || cfg().$a.$b, |v| set(|c| c.$a.$b = v));
    )+};
}
macro_rules! choose {
    ($l:ident $cx:ident $name:literal $a:ident . $b:ident $t:ident) => {
        $l.choices(
            $cx,
            $name,
            $t::NAMES,
            || $t::ALL.iter().position(|v| *v == cfg().$a.$b).unwrap_or(0),
            |i| set(|c| c.$a.$b = $t::ALL[i]),
        )
    };
}

impl Options {
    pub fn new(cx: &Cx, which: Which) -> Self {
        let mut search = EditBox::new("", 120, 18);
        (search.text_at, search.inner) = ([12, 6], 120 - 12 - 18);
        search.background = Background::Search;
        let keys = crate::KEYS.iter().map(|k| cx.host.mod_key(crate::MOD, k.0).map_or_else(String::new, |k| k.0));
        let mut o = Options {
            which,
            list: List::new(cx),
            nav: Nav::new(cx),
            search,
            size: [0, 0],
            focus: Focus::None,
            known: Known::default(),
            keys: keys.collect(),
            profile: state::with(|s| (s.root.enable_profiles, s.root.profile_index)).unwrap_or_default(),
            adjusting: false,
            drag: None,
            dragging: false,
            invalid: None,
            originals: Default::default(),
        };
        o.init(cx);
        o
    }

    /// `init`.
    pub fn init(&mut self, cx: &Cx) {
        let scroll = self.list.scroll.amount;
        self.size = [cx.width, cx.height];
        self.focus = Focus::None;
        self.list = List::new(cx);
        self.nav = Nav::new(cx);
        self.search.dim = Dim::new(0, 0, 120, 18);
        self.search.set_focused(cx, false);
        match self.which {
            Which::Jade => self.jade(cx),
            Which::Plugins => self.plugins(cx),
            Which::Profiles => self.profiles(cx),
        }
        self.list.update_search(cx, &self.search.value());
        self.nav.refresh(&self.list);
        self.list.scroll.force(scroll);
        self.invalid = self.list.invalid();
        self.changed(cx);
        if self.which == Which::Profiles {
            self.refresh_profiles(cx);
        }
    }

    // ---- the screens' options ----------------------------------------------

    fn ignore_list(&mut self, i: usize, file: &'static str) {
        let tip = Some(tr("config.jade.edit_ignore_list", []));
        let e = &mut self.list.entries[i];
        e.widgets[0].dim.width = 79;
        let button = Kind::Button { label: lit("☰"), act: Act::IgnoreList(file), tip };
        e.widgets.push(Widget::new(button, 20, 20, 80));
    }
    /// `keybind`.
    fn key(&mut self, cx: &Cx, name: &str) -> usize {
        let i = crate::KEYS.iter().position(|k| k.0 == name).unwrap_or(0);
        self.list.button(cx, tr(&format!("key.jade.{name}"), []), lit(""), Act::Key(i))
    }

    /// `WailaConfigScreen.createOptions`.
    fn jade(&mut self, cx: &Cx) {
        let l = &mut self.list;
        l.title(cx, "general");
        toggles!(l cx "display_tooltip" general.display_tooltip;);
        let entities = l.toggle(
            cx,
            "display_entities",
            || cfg().general.display_entities,
            |v| set(|c| c.general.display_entities = v),
        );
        let bosses =
            l.toggle(cx, "display_bosses", || cfg().general.display_bosses, |v| set(|c| c.general.display_bosses = v));
        l.set_parent(bosses, entities);
        let blocks =
            l.toggle(cx, "display_blocks", || cfg().general.display_blocks, |v| set(|c| c.general.display_blocks = v));
        let fluids = choose!(l cx "display_fluids" general.fluid_mode FluidMode);
        l.set_parent(fluids, blocks);
        choose!(l cx "display_mode" general.display_mode DisplayMode);
        toggles!(l cx "item_mod_name" general.item_mod_name_tooltip; "hide_from_guis" general.hide_from_guis;);
        choose!(l cx "boss_bar_overlap" general.boss_bar_overlap_mode BossBarOverlapMode);
        l.slider(
            cx,
            "reach_distance",
            || cfg().general.extended_reach,
            |v| set(|c| c.general.set_extended_reach(v)),
            [0.0, 20.0],
            |f| (f * 2.0).floor() / 2.0,
        );
        choose!(l cx "perspective_mode" general.perspective_mode PerspectiveMode);

        l.title(cx, "overlay");
        l.button(cx, tr("config.jade.overlay_pos", []), tr("config.jade.overlay_pos.adjust", []), Act::Adjust);
        let mains = || -> Vec<Choice> {
            THEMES.with_borrow(|t| {
                let main = t.all.values().filter(|t| t.style_id().is_empty());
                main.map(|t| (V::S(t.id.to_string()), theme_name(&t.id), None)).collect()
            })
        };
        let main = || THEMES.with_borrow(|t| t.current.as_ref().map(|t| t.main_id().to_string()).unwrap_or_default());
        let use_main = move |s: &str| {
            let found = Id::parse(s).filter(|id| s != main() && THEMES.with_borrow(|t| t.all.contains_key(&id.into())));
            if let Some(id) = found {
                apply_theme(&id);
            }
        };
        self.known.theme = l.ids(cx, "overlay_theme", mains, main, use_main);
        let styles = || -> Vec<Choice> {
            THEMES.with_borrow(|t| {
                let Some(main) = t.current.as_ref().map(|t| t.main_id()) else { return Vec::new() };
                let same = t.all.values().filter(|t| t.main_id() == main);
                same.map(|t| (V::S(t.id.to_string()), tr(&t.style_name, []), None)).collect()
            })
        };
        let style = || THEMES.with_borrow(|t| t.current.as_ref().map(|t| t.id.to_string()).unwrap_or_default());
        let use_style = |s: &str| {
            if let Some(id) = Id::parse(s) {
                apply_theme(&id);
            }
        };
        self.known.style = l.ids(cx, "theme_style", styles, style, use_style);
        l.set_parent(self.known.style, self.known.theme);
        self.known.opacity =
            l.slider(cx, "overlay_alpha", || cfg().overlay.alpha(), |v| set(|c| c.overlay.set_alpha(v)), [0.0, 1.0], |f| f);
        let scale =
            l.slider(cx, "overlay_scale", || cfg().overlay.scale(), |v| set(|c| c.overlay.set_scale(v)), [0.2, 2.0], |f| f);
        l.force_preview.push(scale);
        choose!(l cx "display_item" overlay.icon_mode IconMode);
        toggles!(l cx "animation" overlay.animation;);

        l.title(cx, "key_binds");
        for name in [crate::KEY_CONFIG, crate::KEY_OVERLAY, crate::KEY_LIQUID] {
            self.key(cx, name);
        }
        // None of the recipe viewers Java looks for exists on Horizon.
        let viewers = ["REI", "JEI", "RRV", "Polydex"].map(|n| colored(lit(n), "gray"));
        let mut names = Vec::new();
        for (i, v) in viewers.into_iter().enumerate() {
            if i > 0 {
                names.push(colored(lit(", "), "gray"));
            }
            names.push(v);
        }
        let names = join(names);
        for (name, desc) in [(crate::KEY_RECIPES, "gui.jade.show_recipes.desc"), (crate::KEY_USES, "gui.jade.show_uses.desc")] {
            let i = self.key(cx, name);
            self.list.entries[i].describe(cx, tr(desc, []));
            self.list.entries[i].describe(cx, tr("gui.jade.recipe_lookup_mods", [names.clone()]));
        }
        self.key(cx, crate::KEY_NARRATE);
        self.key(cx, crate::KEY_DETAILS);

        let l = &mut self.list;
        l.title(cx, "accessibility");
        toggles!(l cx "accessibility_plugin" accessibility.enable_accessibility_plugin;);
        choose!(l cx "tts_mode" accessibility.tts_mode TtsMode);
        toggles!(l cx "narrate_keys" accessibility.narrate_keys; "always_list_mode" accessibility.always_list_mode;);
        l.slider(
            cx,
            "text_background_opacity",
            || cfg().accessibility.text_background_opacity.clamp(0.0, 1.0),
            |v| set(|c| c.accessibility.text_background_opacity = v.clamp(0.0, 1.0)),
            [0.0, 1.0],
            |f| f,
        );
        toggles!(l cx "flip_main_hand" accessibility.flip_main_hand;);

        let danger = l.title(cx, "danger_zone");
        l.entries[danger].title = colored(l.entries[danger].title.clone(), "red");
        let button = tr("config.jade.reload_plugins.button", []);
        let i = l.button(cx, tr("config.jade.reload_plugins", []), button, Act::ReloadPlugins);
        if has("config.jade.reload_plugins_desc") {
            l.entries[i].describe(cx, tr("config.jade.reload_plugins_desc", []));
        }
        let title = colored(tr("config.jade.reset_settings", []), "red");
        l.button(cx, title, colored(tr("controls.reset", []), "red"), Act::Reset);
        self.ignore_list(entities, "hide-entities");
        self.ignore_list(blocks, "hide-blocks");
    }

    /// `PluginsConfigScreen.createOptions` over `getConfigListView`.
    fn plugins(&mut self, cx: &Cx) {
        let config = cfg();
        if !config.accessibility.always_list_mode {
            self.list.use_cards();
        }
        let in_world = cx.host.local_player().is_some();
        let note = !in_world || config.general.debug || !overlay::with(|o| o.server_connected);
        let entries = state::with(|s| s.entries.clone()).unwrap_or_default();
        for (title, ids) in categories(config.accessibility.enable_accessibility_plugin) {
            self.list.add(Entry::new(cx, Row::Title, lit(title)));
            let mut primary = None;
            for id in ids {
                let Some(e) = entries.iter().find(|e| e.id == id) else { continue };
                let i = self.plugin_option(cx, &id, &e.kind);
                let row = rows().find(|r| crate::accessor::id(r.key) == id);
                let o = &mut self.list.entries[i];
                o.id = Some(id.clone());
                o.icon = row.and_then(|r| icon(cx, r.icon));
                if e.synced.is_some() {
                    o.set_disabled(true);
                    o.describe(cx, colored(tr("gui.jade.forced_plugin_config", []), "dark_red"));
                } else if note && row.is_some_and(|r| !r.client) {
                    o.set_server_feature();
                }
                if id.is_primary() {
                    primary = Some(i);
                } else if let Some(p) = primary {
                    o.secondary = true;
                    self.list.set_parent(i, p);
                }
            }
        }
    }
    fn plugin_option(&mut self, cx: &Cx, id: &Id, kind: &EntryKind) -> usize {
        let name = format!("plugin_{}.{}", id.ns, id.path);
        let (id, l) = (id.clone(), &mut self.list);
        let set_id = id.clone();
        let put = move |v: J| {
            state::edit(|s| {
                let entries = std::mem::take(&mut s.entries);
                s.current_mut().plugin.set(&entries, &set_id, v);
                s.entries = entries;
            });
            if set_id == crate::accessor::id("jade:mod_name.translated") {
                crate::names::set_translated(cfg().plugin.get(&set_id));
            }
        };
        match *kind {
            EntryKind::Bool => l.toggle(cx, &name, move || cfg().plugin.get(&id), move |v| put(J::Bool(v))),
            EntryKind::Enum(names) => {
                let get = move || names.iter().position(|n| *n == cfg().plugin.name(&id)).unwrap_or(0);
                l.choices(cx, &name, names, get, move |i| put(J::s(names[i])))
            }
            EntryKind::Float { min, max, slider: true } => {
                l.slider(cx, &name, move || cfg().plugin.float(&id), move |v| put(J::float(v)), [min, max], |f| f)
            }
            EntryKind::Int { min, max, slider: true } => {
                let get = move || cfg().plugin.float(&id);
                l.slider(cx, &name, get, move |v| put(J::int(v as i32)), [min as f32, max as f32], whole)
            }
            EntryKind::Float { min, max, .. } => {
                let set = move |s: &str| {
                    if let Some(v) = float(s) {
                        put(J::float(v.clamp(min, max)));
                    }
                };
                let get = move || float_to_string(cfg().plugin.float(&id));
                l.input(cx, &name, get, set, move |s| float(s).is_some_and(|v| (min..=max).contains(&v)))
            }
            EntryKind::Int { min, max, .. } => {
                let set = move |s: &str| {
                    if let Some(v) = integer(s) {
                        put(J::int(v.clamp(min, max)));
                    }
                };
                let get = move || cfg().plugin.int(&id).to_string();
                l.input(cx, &name, get, set, move |s| integer(s).is_some_and(|v| (min..=max).contains(&v)))
            }
            EntryKind::Str(valid) => {
                l.input(cx, &name, move || cfg().plugin.name(&id).to_owned(), move |s| put(J::s(s)), valid)
            }
        }
    }

    /// `ProfileConfigScreen.createOptions`.
    fn profiles(&mut self, cx: &Cx) {
        let l = &mut self.list;
        l.title(cx, "profiles");
        self.known.enable_profiles = l.toggle(
            cx,
            "enable_profiles",
            || state::with(|s| s.root.enable_profiles).unwrap_or(false),
            |v| {
                state::edit(|s| s.root.set_enable_profiles(v));
                overlay::apply_theme();
            },
        );
        for i in 0..4 {
            let title = tr(&format!("config.jade.profile.{i}"), []);
            let mut e = Entry::new(cx, Row::Profile(i), title);
            let name = state::with(|s| s.name(i).to_owned()).unwrap_or_default();
            let shown = name.strip_prefix('@').map_or_else(|| name.clone(), i18n);
            let mut b = EditBox::new("", 150, 20);
            b.max = MAX_NAME_LENGTH;
            b.set_value(&shown);
            (b.text_at, b.inner, b.background) = ([4, 7], 150 - 4 - 12, Background::Hovering);
            e.widgets.push(Widget::new(Kind::Edit(b), 150, 20, 6).left());
            let button = |label, act| Kind::Button { label, act, tip: None };
            e.widgets.push(Widget::new(button(tr("gui.jade.profile.use", []), Act::UseProfile(i)), 48, 20, 0));
            let save = button(tr("selectWorld.edit.save", []), Act::SaveProfile(i));
            e.widgets.push(Widget::new(save, 48, 20, 100 - 48));
            self.originals[i] = name.starts_with('@').then(|| shown.clone());
            self.list.add(e);
        }
        self.list.title(cx, "key_binds");
        for i in 0..4 {
            self.key(cx, &format!("profile.{i}"));
        }
    }
    fn profile_name(e: &Entry) -> String {
        match e.widgets.first().map(|w| &w.kind) {
            Some(Kind::Edit(b)) => b.value(),
            _ => String::new(),
        }
    }
    /// `normalTitle`.
    fn profile_title(&self, i: usize) -> Text {
        let e = self.list.entries.iter().find(|e| e.row == Row::Profile(i));
        let name = e.map(Self::profile_name).unwrap_or_default();
        if name.trim().is_empty() { tr(&format!("config.jade.profile.{i}"), []) } else { lit(name) }
    }
    /// `ProfileConfigScreen.refresh`.
    fn refresh_profiles(&mut self, _cx: &Cx) {
        let (enabled, index) = state::with(|s| (s.root.enable_profiles, s.root.profile_index)).unwrap_or_default();
        for i in self.list.shown.clone() {
            if i == self.known.enable_profiles {
                continue;
            }
            self.list.entries[i].set_disabled(!enabled);
            let Row::Profile(p) = self.list.entries[i].row else { continue };
            let (title, current) = (self.profile_title(p), enabled && p == index);
            let e = &mut self.list.entries[i];
            e.title = if current {
                crate::text::colored(join([title, tr("gui.jade.profile.active", [])]), 0xFFFF55)
            } else {
                title
            };
            for w in &mut e.widgets {
                if let Kind::Edit(b) = &mut w.kind {
                    b.text_color = if current { 0xFFFF_FF55 } else { 0xFFE0_E0E0 };
                    b.editable = enabled;
                } else if enabled {
                    w.active = p != index;
                }
            }
        }
    }

    // ---- saving -------------------------------------------------------------

    fn save(&mut self, cx: &Cx) -> Goto {
        self.invalid = self.list.invalid();
        if let Some(i) = self.invalid {
            self.focus = Focus::List;
            self.list.set_focus(cx, Some((i, 0)));
            self.list.scroll_to(i);
            return Goto::Stay;
        }
        self.list.save();
        self.saver();
        Goto::Home
    }
    /// `saver`; the game has saved changed keys already.
    fn saver(&mut self) {
        if self.which != Which::Profiles {
            crate::save();
            return;
        }
        for i in self.list.shown.clone() {
            let e = &self.list.entries[i];
            let Row::Profile(p) = e.row else { continue };
            let name = Self::profile_name(e);
            let original = self.originals[p].clone();
            io(state::edit(|s| {
                if original.as_ref() != Some(&name) {
                    s.set_name(p, name);
                }
                s.save_one(p)
            }));
        }
    }
    /// `onClose`.
    pub fn cancel(&mut self, cx: &Cx, todo: &mut Vec<Todo>) -> Goto {
        match self.which {
            Which::Profiles if self.profile.0 => crate::use_profile(self.profile.1),
            Which::Profiles => {
                state::edit(|s| s.root.set_enable_profiles(false));
            }
            _ => crate::invalidate_config(),
        }
        overlay::apply_theme();
        if self.which != Which::Plugins {
            for (i, old) in self.keys.iter().enumerate() {
                let now = cx.host.mod_key(crate::MOD, crate::KEYS[i].0).map(|k| k.0);
                if now.as_ref() != Some(old) {
                    todo.push(Todo::Key(i, old.clone()));
                }
            }
        }
        Goto::Home
    }

    /// After options were set: what the setters in Java do to other entries.
    fn changed(&mut self, cx: &Cx) {
        for i in std::mem::take(&mut self.list.changed) {
            if self.which == Which::Jade && i == self.known.theme {
                let opacity = THEMES.with_borrow(|t| t.current.as_ref().map_or(0.0, |t| t.change_opacity));
                if opacity != 0.0 {
                    self.list.set_value(self.known.opacity, opacity);
                }
                self.list.entries[self.known.style].update_value();
            }
            if self.which == Which::Plugins {
                if let Some(id) = self.list.entries[i].id.clone() {
                    self.list.update_option(&id);
                }
            }
            if self.which == Which::Profiles && (i == self.known.enable_profiles || self.list.entries[i].row != Row::Option) {
                self.refresh_profiles(cx);
            }
        }
        // The nested changes set nothing else.
        self.list.changed.clear();
        self.invalid = self.list.invalid();
    }

    /// `styleEntry.updateValue`: a theme of one style cannot be cycled.
    fn style_state(&mut self) {
        if self.which != Which::Jade {
            return;
        }
        let many = THEMES.with_borrow(|t| {
            let main = t.current.as_ref().map(|t| t.main_id());
            t.all.values().filter(|t| Some(t.main_id()) == main).count() > 1
        });
        self.list.entries[self.known.style].widgets[0].active = many;
    }

    fn act(&mut self, cx: &Cx, act: Act, todo: &mut Vec<Todo>, control: bool) -> Goto {
        match act {
            Act::Adjust => self.adjusting = true,
            Act::IgnoreList(file) => {
                let path = crate::dir().join(format!("{file}.json"));
                if !path.exists() {
                    crate::load_hide_lists(cx.host);
                }
                super::open_file(&path);
                todo.push(Todo::PleaseWait(crate::now_ms() + 500));
            }
            Act::Key(i) => self.list.selected_key = Some(i),
            Act::ReloadPlugins => {
                crate::reload_plugins(cx.host);
                cx.play("minecraft:entity.player.levelup", 1.0);
            }
            Act::Reset => {
                return Goto::Confirm(super::Confirm {
                    title: colored(tr("config.jade.reset_settings", []), "red"),
                    message: tr("config.jade.reset_settings.confirm", []),
                    yes: colored(tr("controls.reset", []), "red"),
                    no: tr("gui.cancel", []),
                    act,
                    focus: None,
                });
            }
            Act::UseProfile(i) => {
                crate::use_profile(i);
                self.refresh_profiles(cx);
            }
            Act::SaveProfile(i) if control => io(state::edit(|s| s.save_profile(i))),
            Act::SaveProfile(i) => {
                return Goto::Confirm(super::Confirm {
                    title: tr("gui.jade.save_profile.title", []),
                    message: tr("gui.jade.save_profile.message", [self.profile_title(i)]),
                    yes: tr("gui.continue", []),
                    no: tr("gui.cancel", []),
                    act,
                    focus: None,
                });
            }
        }
        Goto::Stay
    }
    /// The answer of a `ConfirmScreen`, which then opens this screen again.
    pub fn confirmed(&mut self, cx: &Cx, act: Act, yes: bool, todo: &mut Vec<Todo>) {
        match act {
            Act::SaveProfile(i) if yes => io(state::edit(|s| s.save_profile(i))),
            Act::Reset if yes => {
                todo.extend(crate::KEYS.iter().enumerate().map(|(i, k)| Todo::Key(i, k.1.to_owned())));
                io(state::edit(State::reset));
                overlay::apply_theme();
            }
            _ => {}
        }
        self.init(cx);
        if act == Act::Reset {
            self.list.scroll.set(f64::from(self.list.scroll.max()));
        }
    }

    // ---- drawing ------------------------------------------------------------

    fn has_preview(&self, cx: &Cx) -> bool {
        self.which != Which::Profiles && cx.host.client_session().client_level().is_some()
    }
    fn button_at(&self, f: Focus) -> Dim {
        let [w, h] = self.size;
        match f {
            Focus::Save => Dim::new(w - 100, h - 25, 90, 20),
            Focus::Cancel => Dim::new(w - 100 - 95, h - 25, 90, 20),
            _ => Dim::new(10, h - 25, 85, 20),
        }
    }
    /// What the overlay does while this screen is open.
    pub fn over(&self) -> Option<Over> {
        if self.which == Which::Profiles {
            return None;
        }
        let selected = self.list.selected.is_some_and(|i| self.list.force_preview.contains(&i));
        let force = self.adjusting || self.dragging && selected;
        Some(Over::Preview { force, adjusting: self.adjusting })
    }

    pub fn render(&mut self, g: &mut Gfx, in_world: bool) {
        if self.size != [g.cx.width, g.cx.height] {
            self.init(g.cx);
        }
        self.style_state();
        let mouse = (g.mouse_x, g.mouse_y);
        if self.adjusting {
            (g.mouse_x, g.mouse_y) = (i32::MAX, i32::MAX);
        }
        self.nav.render(g, &self.list, in_world);
        self.search.render(g, true, &tr("gui.jade.search.hint", []));
        self.list.render(g, self.adjusting, in_world);
        let keyboard = self.list.keyboard;
        let focused = |f| keyboard && self.focus == f;
        let save = crate::text::colored(tr("gui.jade.save_and_quit", []), 0xB9F6CA);
        let d = self.button_at(Focus::Save);
        list::button(g, d, &save, true, focused(Focus::Save));
        if g.mouse_over(d) && self.invalid.is_some() {
            g.tooltip = Some(tr("gui.jade.invalid_value_cant_save", []));
        }
        list::button(g, self.button_at(Focus::Cancel), &tr("gui.cancel", []), true, focused(Focus::Cancel));
        if self.has_preview(g.cx) {
            let on = state::with(|s| s.root.history.preview_overlay).unwrap_or(true);
            let value = if on { list::on() } else { list::off() };
            let label = tr("options.generic_value", [tr("gui.jade.preview", []), value]);
            list::button(g, self.button_at(Focus::Preview), &label, true, focused(Focus::Preview));
        }
        self.description(g);
        if self.adjusting {
            (g.mouse_x, g.mouse_y) = mouse;
            self.render_adjusting(g);
        }
    }
    /// The hovered title's description, below its row.
    fn description(&mut self, g: &mut Gfx) {
        let (mx, my) = (f64::from(g.mouse_x), f64::from(g.mouse_y));
        if g.tooltip.is_some() || !self.list.is_mouse_over(mx, my) {
            return;
        }
        let Some(i) = self.list.entry_at(mx, my) else { return };
        let e = &self.list.entries[i];
        let [from, to] = e.title_span(g.cx);
        if !(from..to).contains(&g.mouse_x) {
            return;
        }
        let mut lines: Vec<Text> = e.description.clone();
        if let Some(id) = e.id.as_ref().filter(|_| g.cx.has_shift_down()) {
            lines.push(colored(lit(id.to_string()), "gray"));
        }
        let lines: Vec<Text> = lines.into_iter().flat_map(|t| g.cx.split(&list::process(t), 255)).collect();
        if lines.is_empty() {
            return;
        }
        let w = lines.iter().map(|t| g.cx.width(t)).max().unwrap_or(0);
        let h = lines.len() as i32 * 10 - if lines.len() == 1 { 2 } else { 0 };
        let row = self.list.entries[i].dim;
        let mut x = from;
        let mut y = row.y_limit() + 1;
        if y + h > g.cx.height {
            y = row.y - h - 1;
        }
        if x + w > g.cx.width {
            x = (self.list.row_right() - w).max(4);
        }
        super::tooltip(g, &lines, x, y, [w, h]);
    }
    fn render_adjusting(&mut self, g: &mut Gfx) {
        let [width, height] = self.size;
        g.fill(0, 0, width, height, 0x8080_8080);
        let text = tr("config.jade.overlay_pos.exit", []);
        let w = g.cx.width(&text);
        let (x, y) = ((width - w) / 2, height / 2 - 7);
        g.fill(x - 4, y - 4, x + w + 4, y + LINE_HEIGHT + 4, 0x8800_0000);
        g.text(&text, x, y, 0xFFFF_FFFF);
        let r = overlay::with(|o| o.anim.expected);
        if r.contains(g.mouse_x as f32, g.mouse_y as f32) {
            g.request_cursor(CursorShape::ResizeAll);
        }
        let c = cfg();
        if c.general.debug {
            let (x, y) = ((r.x + r.w * c.overlay.anchor_x()) as i32, (r.y + r.h * c.overlay.anchor_y()) as i32);
            g.fill(x - 2, y - 2, x + 1, y + 1, 0xFFFF_0000);
        }
        if c.overlay.pos_x() == 0.5 {
            g.fill(width / 2, (r.y - 5.0) as i32, width / 2 + 1, (r.y + r.h + 4.0) as i32, 0xFF00_00FF);
        }
        if c.overlay.pos_y() == 0.5 {
            g.fill((r.x - 5.0) as i32, height / 2, (r.x + r.w + 4.0) as i32, height / 2 + 1, 0xFF00_00FF);
        }
    }

    // ---- adjusting the position ---------------------------------------------

    /// `moveOverlay`.
    fn move_overlay(&self, cx: &Cx, x: f32, y: f32, snap: bool) {
        let r = overlay::with(|o| o.anim.expected);
        let [width, height] = self.size.map(|v| v as f32);
        let ax = anchor(x, width, r.w);
        let ay = anchor(y, height, r.h);
        let snapped = |v: f32| if snap && v > 0.475 && v < 0.525 { 0.5 } else { v };
        let px = snapped((x + r.w * (ax - 0.5)) / width);
        let py = snapped(1.0 - (y + r.h * (ay - 0.5)) / height);
        place(cx, px, py, ax, ay);
    }
    fn adjust_clicked(&mut self, cx: &Cx, e: &MouseEvent) {
        let r = overlay::with(|o| o.anim.expected);
        if r.contains(e.x as i32 as f32, e.y as i32 as f32) {
            self.dragging = true;
            self.drag = Some([e.x - f64::from(r.x + r.w / 2.0), e.y - f64::from(r.y + r.h / 2.0)]);
            return;
        }
        cx.play_down_sound();
        let third = |v: f64, size: i32| ((v / (f64::from(size) / 3.0)) as i32).clamp(0, 2);
        let (x, y) = (third(e.x, self.size[0]), third(e.y, self.size[1]));
        if (x, y) == (1, 1) {
            (self.adjusting, self.drag) = (false, None);
        } else {
            let (x, y) = (x as f32 / 2.0, y as f32 / 2.0);
            place(cx, x, 1.0 - y, x, y);
        }
    }

    // ---- input --------------------------------------------------------------

    fn set_focus(&mut self, cx: &Cx, to: Focus) {
        if to != Focus::List {
            self.list.set_focus(cx, None);
        }
        if to != Focus::Nav {
            self.nav.focus = None;
        }
        self.search.set_focused(cx, to == Focus::Search);
        self.focus = to;
    }
    fn searched(&mut self, cx: &Cx, old: &str) {
        let value = self.search.value();
        if value != old {
            self.list.update_search(cx, &value);
            self.nav.refresh(&self.list);
        }
    }
    fn toggle_preview(&mut self, cx: &Cx) {
        cx.play_down_sound();
        state::edit(|s| s.root.history.preview_overlay = !s.root.history.preview_overlay);
        self.saver();
    }
    fn press(&mut self, cx: &Cx, f: Focus, todo: &mut Vec<Todo>) -> Goto {
        match f {
            Focus::Preview => {
                self.toggle_preview(cx);
                Goto::Stay
            }
            Focus::Save => {
                cx.play_down_sound();
                self.save(cx)
            }
            Focus::Cancel => {
                cx.play_down_sound();
                self.cancel(cx, todo)
            }
            _ => Goto::Stay,
        }
    }
    pub fn mouse_clicked(&mut self, cx: &Cx, e: &MouseEvent, todo: &mut Vec<Todo>) -> Goto {
        self.list.keyboard = false;
        if self.adjusting {
            self.adjust_clicked(cx, e);
            return Goto::Stay;
        }
        if self.nav.is_mouse_over(e.x, e.y) {
            self.dragging = e.button == 0;
            self.set_focus(cx, Focus::Nav);
            if let Some(i) = self.nav.mouse_clicked(e) {
                cx.play_down_sound();
                self.list.show_on_top(i);
            }
            return Goto::Stay;
        }
        if self.search.dim.contains(e.x, e.y) {
            self.dragging = e.button == 0;
            if e.button == 0 {
                self.set_focus(cx, Focus::Search);
                let old = self.search.value();
                self.search.mouse_clicked(cx, e);
                self.searched(cx, &old);
            }
            return Goto::Stay;
        }
        if self.list.is_mouse_over(e.x, e.y) {
            if let Some(k) = self.list.selected_key.take() {
                todo.push(Todo::Key(k, mouse_key(e.button)));
                return Goto::Stay;
            }
            self.dragging = e.button == 0;
            self.set_focus(cx, Focus::List);
            let act = self.list.mouse_clicked(cx, e);
            self.changed(cx);
            return act.map_or(Goto::Stay, |a| self.act(cx, a, todo, e.has_control_down()));
        }
        for f in [Focus::Save, Focus::Cancel, Focus::Preview] {
            let there = f != Focus::Preview || self.has_preview(cx);
            if e.button == 0 && there && self.button_at(f).contains(e.x, e.y) {
                self.set_focus(cx, f);
                return self.press(cx, f, todo);
            }
        }
        Goto::Stay
    }
    pub fn mouse_released(&mut self, cx: &Cx) {
        self.dragging = false;
        self.drag = None;
        if !self.adjusting {
            self.nav.scroll.scrolling = false;
            self.list.mouse_released(cx);
        }
    }
    pub fn mouse_dragged(&mut self, cx: &Cx, e: &MouseEvent, dy: f64) {
        if self.adjusting {
            if let Some([dx, dy]) = self.drag {
                self.move_overlay(cx, e.x as f32 - dx as f32, e.y as f32 - dy as f32, !cx.has_control_down());
            }
            return;
        }
        if e.button != 0 || !self.dragging {
            return;
        }
        match self.focus {
            Focus::Nav => self.nav.scroll.dragged(e, dy, true),
            Focus::Search => self.search.mouse_dragged(cx, e),
            Focus::List => {
                self.list.mouse_dragged(cx, e, dy);
                self.changed(cx);
            }
            _ => {}
        }
    }
    pub fn mouse_scrolled(&mut self, cx: &Cx, x: f64, y: f64, delta: f64) {
        if self.adjusting {
            return;
        }
        let control = cx.has_control_down();
        let nav = self.nav.is_mouse_over(x, y);
        if nav { self.nav.scroll.scrolled(delta, control) } else { self.list.scroll.scrolled(delta, control) }
    }

    pub fn key_pressed(&mut self, cx: &Cx, e: &KeyEvent, todo: &mut Vec<Todo>) -> Goto {
        let name = e.name().to_owned();
        if matches!(name.as_str(), "tab" | "up" | "down" | "left" | "right") {
            self.list.keyboard = true;
        }
        if self.adjusting {
            let step = if e.has_shift_down() { 20.0 } else { 2.0 };
            let (x, y) = match name.as_str() {
                "up" => (0.0, -step),
                "down" => (0.0, step),
                "left" => (-step, 0.0),
                "right" => (step, 0.0),
                _ => return Goto::Stay,
            };
            let r = overlay::with(|o| o.anim.expected);
            self.move_overlay(cx, r.x + r.w / 2.0 + x, r.y + r.h / 2.0 + y, false);
            return Goto::Stay;
        }
        if let Some(k) = self.list.selected_key.take() {
            let key = if name == "escape" { "key.keyboard.unknown" } else { e.key };
            todo.push(Todo::Key(k, key.to_owned()));
            return Goto::Stay;
        }
        let editing = self.focus == Focus::Search || self.focus == Focus::List && self.list.edit_focused();
        let typed = name.len() == 1 && name.bytes().all(|b| b.is_ascii_alphanumeric());
        let pad = name.strip_prefix("keypad.").is_some_and(|n| n.len() == 1 && n.bytes().all(|b| b.is_ascii_digit()));
        if e.modifiers == 0 && !editing && (typed || pad) {
            self.set_focus(cx, Focus::Search);
        } else if e.is_find() {
            self.set_focus(cx, Focus::Search);
            return Goto::Stay;
        }
        if name == "escape" {
            return self.cancel(cx, todo);
        }
        match self.focus {
            Focus::Search => {
                let old = self.search.value();
                let used = self.search.key_pressed(cx, e);
                self.searched(cx, &old);
                if used {
                    return Goto::Stay;
                }
            }
            Focus::List => {
                let (used, act) = self.list.key_pressed(cx, e);
                self.changed(cx);
                if let Some(a) = act {
                    return self.act(cx, a, todo, e.has_control_down());
                }
                if used {
                    return Goto::Stay;
                }
            }
            Focus::Nav if e.is_selection() => {
                if let Some(i) = self.nav.focus.and_then(|n| self.nav.items.get(n)).copied() {
                    cx.play_down_sound();
                    self.list.show_on_top(i);
                }
                return Goto::Stay;
            }
            f if e.is_selection() => return self.press(cx, f, todo),
            _ => {}
        }
        match name.as_str() {
            "tab" => self.tab(cx, !e.has_shift_down()),
            "up" | "down" | "left" | "right" => self.arrow(cx, &name),
            _ => {}
        }
        Goto::Stay
    }
    /// `keyReleased`.
    pub fn key_released(&mut self, cx: &Cx, e: &KeyEvent) {
        if self.adjusting && e.name() == "escape" {
            (self.adjusting, self.drag) = (false, None);
            cx.play_down_sound();
        }
    }
    pub fn char_typed(&mut self, cx: &Cx, c: char) {
        if self.adjusting {
            return;
        }
        match self.focus {
            Focus::Search => {
                let old = self.search.value();
                self.search.char_typed(cx, c);
                self.searched(cx, &old);
            }
            Focus::List => {
                self.list.char_typed(cx, c);
                self.changed(cx);
            }
            _ => {}
        }
    }

    // ---- focus by keys ------------------------------------------------------

    fn focus_nav(&mut self, cx: &Cx, n: usize) {
        self.set_focus(cx, Focus::Nav);
        self.nav.focus = Some(n);
    }
    fn focus_list(&mut self, cx: &Cx, to: Option<(usize, usize)>) -> bool {
        let Some(to) = to else { return false };
        self.set_focus(cx, Focus::List);
        self.list.set_focus(cx, Some(to));
        true
    }
    /// Tab: the list of sections, the search box, the options, then the buttons.
    fn tab(&mut self, cx: &Cx, forward: bool) {
        const ORDER: [Focus; 6] = [Focus::Nav, Focus::Search, Focus::List, Focus::Save, Focus::Cancel, Focus::Preview];
        if self.focus == Focus::List {
            let next = self.list.next_tab(forward);
            if self.focus_list(cx, next) {
                return;
            }
        }
        let n = ORDER.len() as i32;
        let start = ORDER.iter().position(|f| *f == self.focus).map(|i| i as i32);
        let step = if forward { 1 } else { -1 };
        let mut at = start.unwrap_or(if forward { -1 } else { n });
        for _ in 0..=n {
            at = (at + step).rem_euclid(n);
            match ORDER[at as usize] {
                Focus::Nav if self.nav.items.is_empty() => {}
                Focus::Nav => return self.focus_nav(cx, self.nav.current().unwrap_or(0)),
                Focus::List => {
                    self.list.set_focus(cx, None);
                    let next = self.list.next_tab(forward);
                    if self.focus_list(cx, next) {
                        return;
                    }
                }
                Focus::Preview if !self.has_preview(cx) => {}
                f => return self.set_focus(cx, f),
            }
        }
    }
    fn arrow(&mut self, cx: &Cx, dir: &str) {
        let first = |s: &Self| s.list.next_arrow("down");
        match (self.focus, dir) {
            (Focus::List, _) => {
                let next = self.list.next_arrow(dir);
                if self.focus_list(cx, next) {
                    return;
                }
                match dir {
                    "left" if !self.nav.items.is_empty() => self.focus_nav(cx, self.nav.current().unwrap_or(0)),
                    "down" => self.set_focus(cx, Focus::Save),
                    _ => {}
                }
            }
            (Focus::Nav, "right") => {
                // The section's options.
                let title = self.nav.focus.and_then(|n| self.nav.items.get(n)).copied();
                if let Some(t) = title {
                    self.list.show_on_top(t);
                }
                let from = title.and_then(|t| self.list.first_after(t)).or_else(|| first(self));
                self.focus_list(cx, from);
            }
            (Focus::Nav, "down") => match self.nav.focus {
                Some(n) if n + 1 < self.nav.items.len() => self.focus_nav(cx, n + 1),
                _ => self.set_focus(cx, if self.has_preview(cx) { Focus::Preview } else { Focus::Cancel }),
            },
            (Focus::Nav, "up") => match self.nav.focus {
                Some(n) if n > 0 => self.focus_nav(cx, n - 1),
                _ => self.set_focus(cx, Focus::Search),
            },
            (Focus::Search, "down") if !self.nav.items.is_empty() => self.focus_nav(cx, 0),
            (Focus::Preview, "right") | (Focus::Save, "left") => self.set_focus(cx, Focus::Cancel),
            (Focus::Cancel, "right") => self.set_focus(cx, Focus::Save),
            (Focus::Cancel, "left") if self.has_preview(cx) => self.set_focus(cx, Focus::Preview),
            (Focus::Save | Focus::Cancel, "up") => {
                self.list.set_focus(cx, None);
                let last = self.list.next_tab(false);
                self.focus_list(cx, last);
            }
            (Focus::Preview, "up") if !self.nav.items.is_empty() => self.focus_nav(cx, self.nav.items.len() - 1),
            (Focus::None, _) => self.tab(cx, true),
            _ => {}
        }
    }
}

/// `overlay.setOverlayPos*` and `setAnchor*`, mirrored for the left hand.
fn place(cx: &Cx, px: f32, py: f32, ax: f32, ay: f32) {
    let flip = |v| overlay::try_flip(cx.host, v);
    let (px, ax) = (flip(px), flip(ax));
    set(|c| {
        c.overlay.set_pos_x(px);
        c.overlay.set_pos_y(py);
        c.overlay.set_anchor_x(ax);
        c.overlay.set_anchor_y(ay);
    });
}

/// `calculateAnchor`.
fn anchor(center: f32, size: f32, rect: f32) -> f32 {
    let at = center / size;
    if at < 0.25 {
        return 0.0;
    }
    if at > 0.75 {
        return 1.0;
    }
    let half = rect / 2.0;
    let tolerance = (half / 2.0 - 3.0).min(15.0);
    if (center + half - size / 2.0).abs() < tolerance {
        return 1.0;
    }
    if (center - half - size / 2.0).abs() < tolerance {
        return 0.0;
    }
    0.5
}

pub fn mouse_key(button: u32) -> String {
    match button {
        0 => "key.mouse.left".into(),
        1 => "key.mouse.right".into(),
        2 => "key.mouse.middle".into(),
        n => format!("key.mouse.{}", n + 1),
    }
}

fn icon(cx: &Cx, name: &str) -> Option<ItemStack> {
    if name.is_empty() {
        return None;
    }
    let key = cx.host.item_key(&mod_api::Identifier::from_parts("minecraft", name).ok()?)?;
    let stack = ItemStack::new(key, 1)?;
    if name != "potion" {
        return Some(stack);
    }
    // `PotionContents.createItemStack(Items.POTION, Potions.HEALING)`
    let mut nbt = stack.to_nbt(cx.host)?;
    let healing = mod_api::Compound::from([("potion".into(), mod_api::Tag::String("minecraft:healing".into()))]);
    let part = mod_api::Compound::from([("minecraft:potion_contents".into(), mod_api::Tag::Compound(healing))]);
    nbt.insert("components".into(), mod_api::Tag::Compound(part));
    ItemStack::from_nbt(cx.host, &nbt)
}

/// `getConfigListView`: the categories' titles and options.
fn categories(access: bool) -> Vec<(String, Vec<Id>)> {
    let title = |k: &str| i18n(&list::key(k));
    let core = title("plugin_jade");
    let debug = title("plugin_jade.debug");
    let (block, entity) = (title("plugin_minecraft.block"), title("plugin_minecraft.entity"));
    let group = |g: Group| -> Vec<String> {
        match g {
            Group::Own => Vec::new(),
            Group::Core => vec![core.clone()],
            Group::Block => vec![block.clone()],
            Group::Entity => vec![entity.clone()],
            Group::Both => vec![block.clone(), entity.clone()],
            Group::Debug => vec![debug.clone()],
        }
    };
    let mut out: Vec<(String, Vec<Id>)> = Vec::new();
    for r in rows() {
        let id = crate::accessor::id(r.key);
        let mut titles = group(r.group);
        if titles.is_empty() {
            if !access && id.ns == "jade_access" {
                continue;
            }
            if !id.is_primary() {
                let primary = id.primary();
                let of = rows().find(|r| crate::accessor::id(r.key) == primary);
                titles = of.map(|r| group(r.group)).unwrap_or_default();
            }
        }
        if titles.is_empty() {
            let name = crate::names::full_name(&id.ns).filter(|_| id.ns != "jade");
            titles.push(name.unwrap_or_else(|| title(&format!("plugin_{}", id.ns))));
        }
        for t in titles {
            match out.iter_mut().find(|c| c.0 == t) {
                Some(c) => c.1.push(id.clone()),
                None => out.push((t, vec![id.clone()])),
            }
        }
    }
    let order = crate::client::ORDER.read().unwrap_or_else(|e| e.into_inner());
    for c in &mut out {
        c.1.sort_by_key(|id| order.iter().position(|o| o == id).map_or(-1, |i| i as i32));
    }
    let special = |t: &str| if t == core { -1 } else { i32::from(t == debug) };
    out.sort_by(|a, b| (special(&a.0), &a.0).cmp(&(special(&b.0), &b.0)));
    out
}
