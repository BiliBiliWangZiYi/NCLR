//! `MemoryBankManagerScreen`, `CreateMemoryBankScreen`, `EditMemoryBankScreen`, `EditMemoryKeysScreen` and
//! `SelectorScreen`, over a `MemoryBankView`.
use super::edit::EditBox;
use super::gfx::{Cx, Dim, Gfx, colored, styled};
use super::panel::{Ev, Kind, Panel, Widget, on_off};
use super::{A, Go, MARGIN, SMALL_MARGIN, Screen, UTIL, colours, util_corner};
use crate::config::ct;
use crate::gps::Coordinate;
use crate::memory::{Bank, Key};
use crate::metadata::*;
use crate::storage;
use crate::util::{Pos, lit, sanitize, tr, tr_with};
use mod_api::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const LANG: &str = "chesttracker.gui.editMemoryBank";
const HEIGHT: i32 = 20;

/// `BaseUtilScreen`: the panel behind, the widgets, then the title.
fn util_screen(g: &mut Gfx, panel: &mut Panel<A>, title: &str) -> Vec<(A, Ev)> {
    let [left, top] = util_corner(g.cx);
    g.blit_sprite("chesttracker:nine_patch/background", left, top, UTIL[0], UTIL[1]);
    let events = panel.render(g);
    g.text_shadow(&tr(title), left + MARGIN, top + MARGIN, colours().label | 0xFF00_0000, false);
    events
}
fn label(p: &mut Panel<A>, cx: &Cx, x: i32, y: i32, text: Text) {
    let w = cx.width(&text);
    p.add(A::None, [x, y, w, 9], Kind::Text(text, colours().label, 0.0));
}
fn custom_box(value: &str, at: [i32; 4], max: usize) -> Kind {
    let mut b = EditBox::custom(value, Dim::new(at[0], at[1], at[2], at[3]));
    b.max = max;
    b.text_color = 0xE0E0E0;
    b.set_value(value);
    Kind::Edit(Box::new(b))
}
fn button(key: &str) -> Kind {
    Kind::Button(tr(key))
}
/// `CreateMemoryBankScreen.getNameFromId`.
fn name_from_id(cx: &Cx, id: &str) -> String {
    cx.string(&tr_with("options.generic_value", [tr("generator.custom"), lit(id)]))
}
fn obfuscated(text: Text) -> Text {
    styled(text, |s| s.obfuscated = Some(true))
}

// ---- MemoryBankManagerScreen -------------------------------------------------

#[derive(Default)]
pub struct Manager {
    pub panel: Panel<A>,
    banks: Vec<(String, Option<String>)>,
    search: String,
}
impl Manager {
    pub fn close(&self) -> Go {
        Go::Close
    }
    pub fn init(&mut self, cx: &Cx) -> Option<Go> {
        let mut ids = storage::all_ids();
        ids.sort_by_cached_key(|id| id.encode_utf16().collect::<Vec<_>>());
        self.banks = ids.into_iter().filter_map(|id| Some((storage::load_metadata(cx.host, &id)?.name, id))).map(|(n, id)| (id, n)).collect();
        let [left, top] = util_corner(cx);
        let [width, height] = UTIL;
        let mut p = Panel::default();
        let backend = tr_with("chesttracker.gui.memoryManager.selectedBackend", [lit(ct().storage.storage_backend.name())]);
        let w = width - MARGIN - 2 * SMALL_MARGIN - 12;
        p.add(A::None, [left + MARGIN, top + MARGIN, w, 9], Kind::Text(backend, colours().label, 1.0));
        p.close(A::Close, left + width - 12 - SMALL_MARGIN, top + SMALL_MARGIN);
        let in_game = cx.host.local_player().is_some();
        if in_game {
            let at = [left + width - 12 - SMALL_MARGIN, top + 19, 12, 12];
            p.tip(A::New, at, Kind::Image("new_memory_bank/button".into()), tr("chesttracker.gui.memoryManager.newMemoryBank"));
        }
        let at = [left + MARGIN, top + 19, width - 2 * MARGIN - if in_game { 12 } else { 0 }, 12];
        // `setValue("")` empties it each time.
        self.search.clear();
        let mut search = EditBox::custom("", Dim::new(at[0], at[1], at[2], at[3]));
        search.text_color = colours().text;
        search.hint = tr("chesttracker.gui.memoryManager.search");
        p.add(A::Search, at, Kind::Edit(Box::new(search)));
        let at = [left + MARGIN, top + 36, width - 2 * MARGIN, height - 36 - MARGIN];
        p.add(A::Banklist, at, Kind::Selector { options: Vec::new(), highlight: storage::loaded_id() });
        self.panel = p;
        self.list();
        None
    }
    fn list(&mut self) {
        let term = self.search.to_lowercase();
        let hide = ct().gui.hide_memory_ids;
        let found = self.banks.iter().filter(|(id, name)| name.as_ref().unwrap_or(id).to_lowercase().contains(&term));
        let text = |(id, name): &(String, Option<String>)| {
            let text = match name {
                Some(n) => lit(n.as_str()),
                None if hide => obfuscated(lit(id.as_str())),
                None => lit(id.as_str()),
            };
            (id.clone(), text)
        };
        let all = found.map(text).collect();
        if let Some(Widget { kind: Kind::Selector { options, .. }, .. }) = self.panel.get(&A::Banklist) {
            *options = all;
        }
    }
    pub fn event(&mut self, cx: &Cx, id: A, ev: Ev) -> Option<Go> {
        match (id, ev) {
            (A::Close, _) => Some(Go::Close),
            (A::New, _) => Some(Go::Open(Screen::Create(Create::new()))),
            (A::Search, Ev::Text(t)) => {
                self.search = t;
                self.list();
                None
            }
            (A::Banklist, Ev::Chosen(id)) => Some(Go::Open(Screen::Edit(Edit::new(cx.host, &id)))),
            _ => None,
        }
    }
    pub fn render(&mut self, g: &mut Gfx) -> Vec<(A, Ev)> {
        util_screen(g, &mut self.panel, "chesttracker.gui.memoryManager")
    }
}

// ---- CreateMemoryBankScreen --------------------------------------------------

pub struct Create {
    pub panel: Panel<A>,
    id: String,
    name: String,
}
/// `CreateMemoryBankScreen.sanitize`: each part of the path by itself.
fn sanitize_id(id: &str) -> String {
    let id = id.trim();
    let parts: Vec<String> = id.split('/').filter(|s| !s.is_empty()).map(sanitize).collect();
    parts.join("/")
}
impl Create {
    fn new() -> Self {
        let ids = storage::all_ids();
        let id = (1..).map(|i| format!("user/{}", sanitize(&format!("custom{i}")))).find(|id| !ids.contains(id));
        Self { panel: Panel::default(), id: id.unwrap_or_default(), name: String::new() }
    }
    pub fn close(&self) -> Go {
        Go::Close
    }
    pub fn init(&mut self, cx: &Cx) -> Option<Go> {
        let [left, top] = util_corner(cx);
        let width = UTIL[0] - 2 * MARGIN;
        let mut p = Panel::default();
        p.close(A::Close, left + UTIL[0] - (SMALL_MARGIN + 12), top + SMALL_MARGIN);
        let mut y = top + 30;
        for (key, id, value) in [("chesttracker.gui.id", A::Id, &self.id), ("mco.backup.entry.name", A::Name, &self.name)] {
            let w = cx.width(&tr(key));
            label(&mut p, cx, left + MARGIN, y, tr(key));
            let at = [left + MARGIN + w + SMALL_MARGIN, y - 2, width - SMALL_MARGIN - w, 12];
            p.add(id, at, custom_box(value, at, 32));
            y += 15;
        }
        p.add(A::FillDefault, [left + MARGIN, y, width, HEIGHT], button("chesttracker.gui.createMemoryBank.fillDefault"));
        p.add(A::Load, [left + MARGIN, top + UTIL[1] - 20 - MARGIN, width, HEIGHT], Kind::Button(lit("")));
        self.panel = p;
        self.refresh(cx);
        None
    }
    /// `refreshValidity` and `refreshName`.
    fn refresh(&mut self, cx: &Cx) {
        let c = colours();
        let (key, valid) = if storage::exists(&self.id) {
            ("alreadyExists", false)
        } else if self.id.trim().is_empty() {
            ("emptyId", false)
        } else {
            ("createAndLoad", true)
        };
        if let Some(b) = self.panel.edit(&A::Id) {
            b.text_color = if valid { c.text } else { c.error };
        }
        if let Some(w) = self.panel.get(&A::Load) {
            (w.kind, w.active) = (button(&format!("chesttracker.gui.createMemoryBank.{key}")), valid);
        }
        let (hint, colour) = if self.name.is_empty() { (lit(name_from_id(cx, &self.id)), c.hint) } else { (lit(""), c.text) };
        if let Some(b) = self.panel.edit(&A::Name) {
            (b.hint, b.text_color) = (hint, colour);
        }
    }
    fn set(&mut self, cx: &Cx, id: String, name: Option<String>) {
        // `setValue` cuts at the box's length, and the responder takes what is left.
        let mut put = |a: A, v: &str| {
            let b = self.panel.edit(&a)?;
            b.set_value(v);
            Some(b.value())
        };
        let id = put(A::Id, &id);
        let name = name.and_then(|n| put(A::Name, &n));
        self.id = id.unwrap_or_default();
        self.name = name.unwrap_or_else(|| std::mem::take(&mut self.name));
        self.refresh(cx);
    }
    pub fn event(&mut self, cx: &Cx, id: A, ev: Ev) -> Option<Go> {
        match (id, ev) {
            (A::Close, _) => return Some(Go::Close),
            (A::Id, Ev::Text(t)) => self.id = t,
            (A::Name, Ev::Text(t)) => self.name = t,
            (A::Id, Ev::Left) => {
                let clean = sanitize_id(&self.id);
                if clean != self.id {
                    self.set(cx, clean, None);
                }
            }
            (A::FillDefault, _) => {
                if let Some(c) = Coordinate::current(cx.host) {
                    self.set(cx, c.id().to_owned(), Some(c.friendly_name().to_owned()));
                }
            }
            (A::Load, _) => {
                self.id = sanitize_id(&self.id);
                let name = if self.name.is_empty() { name_from_id(cx, &self.id) } else { self.name.clone() };
                storage::load_or_create(cx.host, &self.id, &name, None);
                return Some(Go::Loaded);
            }
            _ => return None,
        }
        self.refresh(cx);
        None
    }
    pub fn render(&mut self, g: &mut Gfx) -> Vec<(A, Ev)> {
        util_screen(g, &mut self.panel, "chesttracker.gui.createMemoryBank")
    }
}

// ---- MemoryBankView ------------------------------------------------------------

pub struct View {
    id: String,
    /// `copy`: the bank keeps its own until it is saved.
    metadata: Metadata,
    remove: Vec<String>,
    /// The bank, unless it is the loaded one; `None` for both when it could not be read.
    other: Option<Bank>,
    current: bool,
    /// Saved once: the loaded bank holds this very metadata from then on.
    shared: bool,
}
impl View {
    fn new(h: &dyn ClientHost, id: &str) -> Self {
        let mut v = View {
            id: id.to_owned(),
            metadata: Metadata::blank(),
            remove: Vec::new(),
            other: None,
            current: storage::loaded_id().as_deref() == Some(id),
            shared: false,
        };
        if v.current {
            v.metadata = storage::with_bank(|b| b.metadata.clone()).unwrap_or_else(Metadata::blank);
        } else if let Some(b) = storage::load(h, id) {
            v.metadata = b.metadata.clone();
            v.other = Some(b);
        } else {
            v.id = "error".into();
        }
        v
    }
    fn is_empty(&self) -> bool {
        !self.current && self.other.is_none()
    }
    fn is_live(&self) -> bool {
        self.current && storage::loaded_id().as_deref() == Some(self.id.as_str())
    }
    fn memories<R>(&self, key: &str, f: impl FnOnce(&Key) -> R) -> Option<R> {
        if self.is_live() { storage::with_key(key, f) } else { self.other.as_ref()?.keys.get(key).map(f) }
    }
    fn save(&mut self, h: &dyn ClientHost) {
        let remove = std::mem::take(&mut self.remove);
        let put = |b: &mut Bank| {
            remove.iter().for_each(|k| _ = b.keys.remove(k));
            b.metadata = self.metadata.clone();
        };
        if self.is_live() {
            storage::with_bank(put);
            storage::save(h);
            self.shared = true;
        } else if let Some(b) = &mut self.other {
            put(b);
            storage::save_bank(h, b);
        }
        self.remove = remove;
    }
    /// The settings were changed by hand.
    fn custom(&mut self) {
        self.metadata.uses_global_defaults = false;
        self.share();
    }
    fn share(&mut self) {
        if self.shared && self.is_live() {
            storage::with_bank(|b| {
                self.metadata.loaded_time = b.metadata.loaded_time;
                b.metadata = self.metadata.clone();
            });
        }
    }
}

// ---- EditMemoryBankScreen -----------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Set {
    NameFilter,
    NameRender,
    Manual,
    OnlyNamed,
    Containers,
    AutoAdd,
    EnderChests,
    PreserveNamed,
    CountMode,
    Lifetime,
    BlockBreak,
    Periodic,
    WorkingRange,
    PruneWithin,
    PruneOutside,
    Highlight,
    ListRange,
    SearchRange,
    Merge,
    Unpack,
    Face,
}
const TABS: [(&str, &[Set]); 6] = [
    ("compatibility", &[Set::NameFilter, Set::NameRender]),
    ("filtering", &[Set::Manual, Set::OnlyNamed, Set::Containers, Set::AutoAdd, Set::EnderChests]),
    ("integrity", &[Set::PreserveNamed, Set::CountMode, Set::Lifetime, Set::BlockBreak, Set::Periodic]),
    ("manage", &[Set::PruneWithin, Set::PruneOutside, Set::WorkingRange, Set::Highlight]),
    ("search", &[Set::ListRange, Set::SearchRange, Set::Merge, Set::Unpack]),
    ("", &[Set::Face]),
];

thread_local!(static WORKING_RANGE: Cell<i32> = const { Cell::new(256) });

pub struct Edit {
    pub panel: Panel<A>,
    view: Rc<RefCell<View>>,
    current: bool,
}

/// `I18n.blocks`.
fn blocks(range: i32) -> Text {
    let n = if range == i32::MAX { tr("effect.duration.infinite") } else { lit(range.to_string()) };
    tr_with("chesttracker.generic.blocks", [n])
}
/// `SteppedSlider` over the search ranges.
fn range_slider(ranges: Vec<i32>, at: i32, key: &str) -> Kind {
    let index = ranges.iter().position(|r| *r == at).unwrap_or(0);
    let value = index as f64 / (ranges.len() - 1) as f64;
    let labels = ranges.iter().map(|r| tr_with(&format!("{LANG}.{key}"), [blocks(*r)])).collect();
    Kind::Slider { value, labels }
}
fn cycle<T: Copy + PartialEq>(name: Option<Text>, all: &[T], now: T, show: impl Fn(T) -> (Text, Option<Text>)) -> Kind {
    let at = all.iter().position(|v| *v == now).unwrap_or(0);
    Kind::Cycle { name, at, values: all.iter().map(|v| show(*v)).collect() }
}

impl Edit {
    pub fn new(h: &dyn ClientHost, id: &str) -> Self {
        let view = View::new(h, id);
        Self { panel: Panel::default(), current: view.current, view: Rc::new(RefCell::new(view)) }
    }
    pub fn close(&self) -> Go {
        Go::Close
    }

    pub fn init(&mut self, cx: &Cx) -> Option<Go> {
        let [left, top] = util_corner(cx);
        let view = self.view.clone();
        let view = view.borrow();
        let in_game = cx.host.local_player().is_some();
        let mut p = Panel::default();
        p.close(A::Close, left + UTIL[0] - (SMALL_MARGIN + 12), top + SMALL_MARGIN);
        let w = UTIL[0] - MARGIN - 2 * SMALL_MARGIN - 12;
        let size = Kind::Text(storage::backend_label(&view.id), colours().label, 1.0);
        p.add(A::None, [left + MARGIN, top + MARGIN, w, 9], size);
        let id_label = tr("chesttracker.gui.id");
        let id_width = cx.width(&id_label);
        label(&mut p, cx, left + MARGIN, top + 30, id_label);
        let id = lit(view.id.as_str());
        label(&mut p, cx, left + MARGIN + id_width + 4, top + 30, if ct().gui.hide_memory_ids { obfuscated(id) } else { id });
        let name_label = tr("mco.backup.entry.name");
        let w = cx.width(&name_label);
        label(&mut p, cx, left + MARGIN, top + 45, name_label);
        let at = [left + MARGIN + w + SMALL_MARGIN, top + 43, UTIL[0] - 2 * MARGIN - w - SMALL_MARGIN, 12];
        p.add(A::Name, at, custom_box(view.metadata.name.as_deref().unwrap_or(""), at, 80));

        let mut save = Vec::new();
        if in_game && !self.current {
            save.push((A::Load, button("structure_block.mode.load"), None, true));
        }
        save.push((A::Save, button("selectWorld.edit.save"), None, true));
        if let Some(c) = Coordinate::current(cx.host).filter(|_| in_game) {
            let set = storage::connection(c.id()).map(|over| over.unwrap_or_else(|| c.id().to_owned()));
            save.push(if set.as_deref() == Some(view.id.as_str()) {
                (A::MarkDefault, button(&format!("{LANG}.alreadyDefault")), None, false)
            } else {
                let tip = tr(&format!("{LANG}.markDefault.tooltip"));
                (A::MarkDefault, button(&format!("{LANG}.markDefault")), Some(tip), true)
            });
        }
        let tip = tr(&format!("{LANG}.saveGlobalDefaults.tooltip"));
        let custom = !view.metadata.uses_global_defaults;
        save.push((A::GlobalDefaults, button(&format!("{LANG}.saveGlobalDefaults")), Some(tip), custom));
        let hold = Kind::Hold { text: tr("selectServer.deleteButton"), time: 30.0, progress: 0.0, ticks: 0, held: Vec::new() };
        let manage = vec![(A::Delete, hold, None, true), (A::Keys, button("chesttracker.gui.editMemoryKeys"), None, true)];
        for (i, row) in [manage, save].into_iter().enumerate() {
            let n = row.len() as i32;
            let w = (UTIL[0] - 2 * MARGIN - SMALL_MARGIN * (n - 1)) / n;
            let y = top + UTIL[1] - MARGIN - HEIGHT - i as i32 * (HEIGHT + SMALL_MARGIN);
            for (x, (id, kind, tooltip, active)) in row.into_iter().enumerate() {
                let b = p.add(id, [left + MARGIN + x as i32 * (w + SMALL_MARGIN), y, w, HEIGHT], kind);
                (b.tooltip, b.active) = (tooltip, active);
            }
        }

        let tabs = TABS.iter().filter(|t| t.0 != "manage" || self.current);
        let options = tabs.clone().map(|t| {
            (t.0.to_owned(), if t.0.is_empty() { lit("") } else { tr(&format!("{LANG}.{}", t.0)) })
        });
        let height = UTIL[1] - 60 - 2 - (MARGIN + HEIGHT) * 2;
        let kind = Kind::Selector { options: options.collect(), highlight: None };
        p.add(A::Tabs, [left + MARGIN, top + 60, 65, height], kind);
        for set in tabs.flat_map(|t| t.1) {
            let ([column, row, columns], kind, tooltip) = Self::setting(&view.metadata, *set);
            let one = (UTIL[0] - SMALL_MARGIN - 65 - 2 * MARGIN - SMALL_MARGIN) / 2;
            let x = left + MARGIN + 65 + SMALL_MARGIN + column * (one + SMALL_MARGIN);
            let y = top + 60 + row * (HEIGHT + SMALL_MARGIN);
            let w = p.add(A::Set(*set), [x, y, one * columns + SMALL_MARGIN * (columns - 1), HEIGHT], kind);
            w.tooltip = tooltip;
        }
        drop(view);
        self.panel = p;
        self.name_look(cx);
        self.management(cx);
        self.tab("filtering");
        None
    }

    /// Column, row and columns taken, the widget and its tooltip.
    fn setting(m: &Metadata, set: Set) -> ([i32; 3], Kind, Option<Text>) {
        let name = |key: &str| tr(&format!("{LANG}.{key}"));
        let toggle = |key: &str, on: bool| on_off(name(key), on, Some(name(&format!("{key}.tooltip"))));
        let (f, i, s) = (&m.filtering, &m.integrity, &m.search);
        let (place, kind) = match set {
            Set::NameFilter => {
                let show = |v: NameFilterMode| {
                    let mut tip = name("compatibility.nameFilterMode.tooltip");
                    tip.children.extend([lit("\n"), lit("\n"), v.tooltip()]);
                    (v.label(), Some(tip))
                };
                let kind = cycle(Some(name("compatibility.nameFilterMode")), NameFilterMode::ALL, m.compatibility.name_filter_mode, show);
                ([0, 0, 2], kind)
            }
            Set::NameRender => {
                let now = m.compatibility.name_render_mode;
                let show = |v: NameRenderMode| (v.label(), Some(v.tooltip()));
                ([0, 1, 2], cycle(Some(name("compatibility.nameRenderMode")), NameRenderMode::ALL, now, show))
            }
            Set::Manual => ([0, 0, 2], toggle("filtering.manualMode", f.manual_mode)),
            Set::OnlyNamed => ([0, 1, 1], toggle("filtering.onlyRemembedNamed", f.only_remember_named)),
            Set::Containers => {
                let show = |v: RememberedContainers| (v.label(), Some(v.tooltip()));
                ([1, 1, 1], cycle(None, RememberedContainers::ALL, f.remembered_containers, show))
            }
            Set::AutoAdd => {
                let show = |v: AutoAddPlacedBlocks| (v.label(), None);
                let label = Some(name("filtering.autoAddPlacedBlocks"));
                ([0, 2, 2], cycle(label, AutoAddPlacedBlocks::ALL, f.auto_add_placed_blocks, show))
            }
            Set::EnderChests => ([0, 3, 1], toggle("filtering.rememberEnderChests", f.remember_ender_chests)),
            Set::PreserveNamed => ([0, 0, 1], toggle("integrity.preserveNamed", i.preserve_named)),
            Set::CountMode => {
                let show = |v: LifetimeCountMode| (v.label(), None);
                ([1, 0, 1], cycle(None, LifetimeCountMode::ALL, i.lifetime_count_mode, show))
            }
            Set::Lifetime => {
                let all = MemoryLifetime::ALL;
                let at = all.iter().position(|v| *v == i.memory_lifetime).unwrap_or(0);
                let labels = all.iter().map(|v| v.label()).collect();
                ([0, 1, 2], Kind::Slider { value: at as f64 / (all.len() - 1) as f64, labels })
            }
            Set::BlockBreak => ([0, 2, 1], toggle("integrity.blockBreak", i.remove_on_player_block_break)),
            Set::Periodic => ([1, 2, 1], toggle("integrity.periodicCheck", i.check_periodically_for_missing_blocks)),
            Set::WorkingRange => {
                ([0, 0, 2], range_slider(search_ranges(false), WORKING_RANGE.get(), "manage.workingRange"))
            }
            Set::PruneWithin => ([0, 1, 2], Kind::Button(lit(""))),
            Set::PruneOutside => ([0, 2, 2], Kind::Button(lit(""))),
            Set::Highlight => ([0, 3, 1], Kind::Button(name("manage.highlightAll"))),
            Set::ListRange => {
                let kind = range_slider(search_ranges(true), s.item_list_range.0, "search.itemListRange");
                return ([0, 0, 2], kind, Some(name("search.itemListRange.tooltip")));
            }
            Set::SearchRange => ([0, 1, 2], range_slider(search_ranges(true), s.search_range.0, "search.searchRange")),
            Set::Merge => {
                let show = |v: StackMergeMode| (v.label(), Some(name("search.stackMergeMode.tooltip")));
                ([0, 2, 2], cycle(Some(name("search.stackMergeMode")), StackMergeMode::ALL, s.stack_merge_mode, show))
            }
            Set::Unpack => ([0, 3, 2], toggle("search.unpackNested", s.unpack_nested)),
            Set::Face => {
                let face = colored(styled(lit("^_^"), |s| s.bold = Some(true)), "#4040FF");
                ([0, 0, 1], Kind::Label(face))
            }
        };
        (place, kind, None)
    }
    fn put(m: &mut Metadata, set: Set, at: usize) {
        let on = at == 0;
        let (f, i, s) = (&mut m.filtering, &mut m.integrity, &mut m.search);
        match set {
            Set::NameFilter => m.compatibility.name_filter_mode = NameFilterMode::ALL[at],
            Set::NameRender => m.compatibility.name_render_mode = NameRenderMode::ALL[at],
            Set::Manual => f.manual_mode = on,
            Set::OnlyNamed => f.only_remember_named = on,
            Set::Containers => f.remembered_containers = RememberedContainers::ALL[at],
            Set::AutoAdd => f.auto_add_placed_blocks = AutoAddPlacedBlocks::ALL[at],
            Set::EnderChests => f.remember_ender_chests = on,
            Set::PreserveNamed => i.preserve_named = on,
            Set::CountMode => i.lifetime_count_mode = LifetimeCountMode::ALL[at],
            Set::Lifetime => i.memory_lifetime = MemoryLifetime::ALL[at],
            Set::BlockBreak => i.remove_on_player_block_break = on,
            Set::Periodic => i.check_periodically_for_missing_blocks = on,
            Set::ListRange => s.item_list_range = Range(search_ranges(true)[at]),
            Set::SearchRange => s.search_range = Range(search_ranges(true)[at]),
            Set::Merge => s.stack_merge_mode = StackMergeMode::ALL[at],
            Set::Unpack => s.unpack_nested = on,
            _ => {}
        }
    }

    fn tab(&mut self, to: &str) {
        for w in &mut self.panel.widgets {
            match (&w.id, &mut w.kind) {
                (A::Tabs, Kind::Selector { highlight, .. }) => *highlight = Some(to.to_owned()),
                (A::Set(s), _) => w.visible = TABS.iter().any(|t| t.0 == to && t.1.contains(s)),
                _ => {}
            }
        }
    }
    /// The responder of the name box.
    fn name_look(&mut self, cx: &Cx) {
        let c = colours();
        let id = self.view.borrow().id.clone();
        let Some(b) = self.panel.edit(&A::Name) else { return };
        let value = b.value();
        let hint = value.is_empty() && !ct().gui.hide_memory_ids;
        (b.hint, b.text_color) = if hint { (lit(name_from_id(cx, &id)), c.hint) } else { (lit(""), c.text) };
        let mut view = self.view.borrow_mut();
        view.metadata.name = (!value.is_empty()).then_some(value);
        view.share();
    }

    /// `partitionMemoriesInCurrentKey`: within the working range, and outside it.
    fn parts(&self, cx: &Cx) -> Option<(String, [Vec<Pos>; 2])> {
        let key = crate::providers::current_key(cx.host)?;
        let eyes = cx.host.local_player()?.entity().eye_position(cx.host)?;
        let range = f64::from(WORKING_RANGE.get());
        let parts = self.view.borrow().memories(&key, |k| {
            let near = |p: &Pos| {
                let at = [f64::from(p[0]) + 0.5, f64::from(p[1]), f64::from(p[2]) + 0.5];
                (0..3).map(|i| (eyes[i] - at[i]).powi(2)).sum::<f64>() < range * range
            };
            let (within, outside) = k.renderable(cx.host).into_iter().map(|m| m.0).partition(near);
            [within, outside]
        })?;
        Some((key, parts))
    }
    /// `refreshManagementButtons`.
    fn management(&mut self, cx: &Cx) {
        let counts = self.parts(cx).map_or([0, 0], |p| p.1.map(|v| v.len()));
        for (set, key, n) in [(Set::PruneWithin, "deleteWithinRange", counts[0]), (Set::PruneOutside, "deleteOutsideRange", counts[1])] {
            if let Some(w) = self.panel.get(&A::Set(set)) {
                let args = [lit(WORKING_RANGE.get().to_string()), lit(n.to_string())];
                w.kind = Kind::Button(tr_with(&format!("{LANG}.manage.{key}"), args));
            }
        }
    }
    fn prune(&mut self, cx: &Cx, outside: bool) {
        if let Some((key, parts)) = self.parts(cx) {
            storage::with_bank(|b| parts[usize::from(outside)].iter().for_each(|p| b.remove(&key, *p)));
            self.management(cx);
        }
    }
    fn highlight_all(&self, cx: &Cx) {
        let h = cx.host;
        let Some(key) = crate::providers::current_key(h) else { return };
        let view = self.view.borrow();
        let metadata = storage::with_bank(|b| b.metadata.clone()).unwrap_or_else(|| view.metadata.clone());
        let results = view.memories(&key, |k| {
            let one = |(at, pos, m): (Pos, Pos, &crate::memory::Memory)| {
                let mut r = crate::wii::net::SearchResult::new(at).with_others(&m.other_positions);
                r.name = k.render_name(h, &metadata, pos, m);
                r
            };
            k.renderable(h).into_iter().map(one).collect::<Vec<_>>()
        });
        drop(view);
        if let Some(results) = results {
            crate::wii::client::receive(h, results);
        }
    }

    pub fn event(&mut self, cx: &Cx, id: A, ev: Ev) -> Option<Go> {
        let h = cx.host;
        match (id, ev) {
            (A::Close, _) => return Some(Go::Close),
            (A::Name, Ev::Text(_)) => self.name_look(cx),
            (A::Tabs, Ev::Chosen(tab)) => self.tab(&tab),
            (A::Set(Set::WorkingRange), Ev::Value(at)) => {
                WORKING_RANGE.set(search_ranges(false)[at]);
                self.management(cx);
            }
            (A::Set(Set::PruneWithin), _) => self.prune(cx, false),
            (A::Set(Set::PruneOutside), _) => self.prune(cx, true),
            (A::Set(Set::Highlight), _) => self.highlight_all(cx),
            (A::Set(set), Ev::Value(at)) => {
                let mut view = self.view.borrow_mut();
                Self::put(&mut view.metadata, set, at);
                view.custom();
                drop(view);
                self.defaults_button();
            }
            (A::Keys, _) => return Some(Go::Open(Screen::Keys(Keys::new(self.view.clone())))),
            (A::Delete, _) => {
                if self.current {
                    storage::unload(h);
                }
                storage::delete(&self.view.borrow().id);
                return Some(Go::Close);
            }
            (A::Load, _) => {
                let (id, name) = {
                    let v = self.view.borrow();
                    (v.id.clone(), v.metadata.name.clone())
                };
                storage::load_or_create(h, &id, name.as_deref().unwrap_or_default(), None);
                return Some(Go::Loaded);
            }
            (A::Save, _) => {
                self.view.borrow_mut().save(h);
                return Some(Go::Close);
            }
            (A::MarkDefault, _) => {
                let c = Coordinate::current(h)?;
                let id = self.view.borrow().id.clone();
                storage::set_connection_override(c.id(), (id != c.id()).then_some(id));
                if let Some(w) = self.panel.get(&A::MarkDefault) {
                    w.active = false;
                }
            }
            (A::GlobalDefaults, _) => {
                let defaults = self.view.borrow().metadata.copy_as_defaults();
                storage::set_global_defaults(h, &defaults);
                let mut view = self.view.borrow_mut();
                view.metadata.uses_global_defaults = true;
                if !view.is_empty() {
                    view.save(h);
                }
                drop(view);
                for id in storage::all_ids() {
                    if let Some(m) = storage::load_metadata(h, &id).filter(|m| m.uses_global_defaults) {
                        storage::save_metadata(h, &id, m.copy_with_settings_from(&defaults));
                    }
                }
                self.defaults_button();
            }
            _ => {}
        }
        None
    }
    fn defaults_button(&mut self) {
        let custom = !self.view.borrow().metadata.uses_global_defaults;
        if let Some(w) = self.panel.get(&A::GlobalDefaults) {
            w.active = custom;
        }
    }
    pub fn render(&mut self, g: &mut Gfx) -> Vec<(A, Ev)> {
        // The Keys screen may have made the settings custom.
        self.defaults_button();
        util_screen(g, &mut self.panel, "chesttracker.gui.editMemoryBank")
    }
}

// ---- EditMemoryKeysScreen -----------------------------------------------------

pub struct Keys {
    pub panel: Panel<A>,
    view: Rc<RefCell<View>>,
}
impl Keys {
    fn new(view: Rc<RefCell<View>>) -> Self {
        Self { panel: Panel::default(), view }
    }
    pub fn close(&self) -> Go {
        Go::Close
    }
    pub fn init(&mut self, cx: &Cx) -> Option<Go> {
        let [left, top] = util_corner(cx);
        let width = UTIL[0] - 2 * MARGIN;
        let (gap, start) = (SMALL_MARGIN, top + 30);
        let mut p = Panel::default();
        let mut view = self.view.borrow_mut();
        let keys = view.metadata.visual.key_order();
        for (i, key) in keys.iter().enumerate() {
            let mut x = left + MARGIN;
            let y = start + i as i32 * (20 + gap);
            let line = [x, start - (gap + 1) / 2];
            let drag = Kind::Drag { start: line, width, row: 20 + gap, max: keys.len() as i32, target: None };
            p.tip(A::Drag(i), [x, y, 10, 20], drag, tr("chesttracker.gui.editMemoryKeys.reorder"));
            x += 10 + gap;
            if let Some(stack) = view.metadata.visual.get_or_create_icon(cx.host, key) {
                let kind = Kind::Item { stack, background: true, highlighted: false };
                p.tip(A::Icon(key.clone()), [x, y, 20, 20], kind, tr("chesttracker.gui.editMemoryKeys.setIcon"));
            }
            x += 20 + gap;
            let w = width - 20 - 3 * gap - 60 - 2 - 10;
            let mut name = EditBox::new("", w, 18);
            name.set_value(key);
            name.hint = tr("chesttracker.gui.editMemoryKeys.hint");
            name.editable = false;
            p.add(A::KeyName(key.clone()), [x, y + 1, w, 18], Kind::Edit(Box::new(name)));
            x += w + gap;
            let hold = Kind::Hold { text: tr("selectServer.deleteButton"), time: 20.0, progress: 0.0, ticks: 0, held: Vec::new() };
            p.add(A::DeleteKey(key.clone()), [x, y, 60, 20], hold);
        }
        let bottom = top + UTIL[1] - MARGIN - HEIGHT;
        let on = view.metadata.visual.use_default_icon_order;
        let order = on_off(tr("chesttracker.gui.editMemoryKeys.useDefaultIconOrdering"), on, None);
        p.add(A::DefaultOrder, [left + MARGIN, bottom - (HEIGHT + gap), width, HEIGHT], order);
        p.add(A::Close, [left + MARGIN, bottom, width, HEIGHT], button("chesttracker.gui.editMemoryKeys.return"));
        self.panel = p;
        None
    }
    pub fn set_icon(&mut self, key: &str, icon: ItemStack) {
        let mut view = self.view.borrow_mut();
        view.metadata.visual.set_icon(key, icon);
        view.custom();
    }
    pub fn event(&mut self, cx: &Cx, id: A, ev: Ev) -> Option<Go> {
        let mut view = self.view.borrow_mut();
        let visual = &mut view.metadata.visual;
        match (id, ev) {
            (A::Close, _) => return Some(Go::Close),
            (A::Drag(from), Ev::Dropped(to)) => {
                let to = to as usize;
                if to < from {
                    visual.move_icon(from, to);
                } else if to > from + 1 {
                    visual.move_icon(from, to - 1);
                } else {
                    return None;
                }
            }
            (A::Icon(key), _) => return Some(Go::Open(Screen::Selector(Selector::new(cx, key)))),
            (A::DeleteKey(key), _) => {
                visual.remove_icon(&key);
                view.remove.push(key);
            }
            (A::DefaultOrder, Ev::Value(at)) => {
                visual.use_default_icon_order = at == 0;
                visual.reorder_if_necessary();
            }
            _ => return None,
        }
        view.custom();
        Some(Go::Rebuild)
    }
    pub fn render(&mut self, g: &mut Gfx) -> Vec<(A, Ev)> {
        util_screen(g, &mut self.panel, "chesttracker.gui.editMemoryKeys")
    }
}

// ---- SelectorScreen, for icons -------------------------------------------------

pub struct Selector {
    pub panel: Panel<A>,
    key: String,
    /// `GuiConstants.DEFAULT_ICON_ORDER` with the names.
    options: Vec<(ItemStack, Text, String)>,
    search: String,
}
const FIRST: [&str; 13] = [
    "crafting_table", "grass_block", "netherrack", "end_stone", "chest", "ender_chest", "oak_sapling", "red_bed",
    "diamond_ore", "glowstone", "nether_star", "stone", "gold_block",
];
impl Selector {
    fn new(cx: &Cx, key: String) -> Self {
        let h = cx.host;
        let mut ids: Vec<String> = FIRST.iter().map(|i| format!("minecraft:{i}")).collect();
        let rest = h.item_keys().into_iter().map(|k| k.id(h).to_string());
        let rest: Vec<String> = rest.filter(|i| i != "minecraft:air" && !ids.contains(i)).collect();
        ids.extend(rest);
        let one = |id: String| {
            let stack = crate::item::of(h, &id)?;
            let name = h.hover_name_text(&stack).ok()?;
            let plain = cx.string(&name).to_lowercase();
            Some((stack, name, plain))
        };
        Self { panel: Panel::default(), key, options: ids.into_iter().filter_map(one).collect(), search: String::new() }
    }
    pub fn close(&self) -> Go {
        Go::Icon(self.key.clone(), None)
    }
    pub fn init(&mut self, cx: &Cx) -> Option<Go> {
        let [left, top] = util_corner(cx);
        let mut p = Panel::default();
        let w = UTIL[0] - 3 * MARGIN - 20;
        let mut search = EditBox::new("", w, 16);
        search.set_value(&self.search);
        p.add(A::Search, [left + MARGIN, top + 20, w, 16], Kind::Edit(Box::new(search)));
        p.tip(A::Close, [left + UTIL[0] - 20 - MARGIN, top + 18, 20, 20], Kind::Button(lit("❌")), tr("gui.cancel"));
        let found = self.options.iter().enumerate().filter(|(_, o)| o.2.contains(&self.search));
        for (n, (i, (stack, name, _))) in found.take(13 * 8).enumerate() {
            let n = n as i32;
            let at = [left + 5 + n % 13 * 24, top + 40 + n / 13 * 24, 20, 20];
            let kind = Kind::Item { stack: stack.clone(), background: false, highlighted: false };
            p.tip(A::Option(i), at, kind, name.clone());
        }
        self.panel = p;
        self.panel.set_focus(cx, Some(0));
        if let Some(b) = self.panel.edit(&A::Search) {
            b.can_lose_focus = false;
        }
        None
    }
    pub fn event(&mut self, _: &Cx, id: A, ev: Ev) -> Option<Go> {
        match (id, ev) {
            (A::Search, Ev::Text(t)) => {
                self.search = t;
                Some(Go::Rebuild)
            }
            (A::Close, _) => Some(self.close()),
            (A::Option(i), _) => Some(Go::Icon(self.key.clone(), self.options.get(i).map(|o| o.0.clone()))),
            _ => None,
        }
    }
    pub fn render(&mut self, g: &mut Gfx) -> Vec<(A, Ev)> {
        let [left, top] = util_corner(g.cx);
        g.fill(0, 0, g.cx.width, g.cx.height, 0xB000_0000);
        let events = self.panel.render(g);
        g.text(&tr("chesttracker.gui.editMemoryKeys.setIcon"), left + MARGIN, top + MARGIN, 0xFFFF_FFFF);
        events
    }
}

#[cfg(test)]
mod tests {
    use super::super::panel::slider_index;
    use super::*;
    #[test]
    fn ids_keep_their_folders() {
        assert_eq!(sanitize_id(" user/custom1 "), "user/custom1");
        assert_eq!(sanitize_id("a//b/"), "a/b");
    }
    #[test]
    fn slider_steps() {
        let ranges = search_ranges(true);
        for i in 0..ranges.len() {
            assert_eq!(slider_index(i as f64 / (ranges.len() - 1) as f64, ranges.len()), i);
        }
    }
}
