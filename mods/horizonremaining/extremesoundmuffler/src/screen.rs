//! `MufflerScreen`, `ESMButton`, `ESMTab`, `ESMAnchor`, `ESMSlider` and `ESMPlay`, translated
//! call for call: the same textures, positions, widget order, states and texts.

use std::collections::BTreeMap;
use std::sync::Mutex;

use mod_api::client::widgets::{TextField, WidgetId, Widgets};
use mod_api::CursorShape;
use mod_api::client::hud_layout::GuiDraw;
use mod_api::text::TextStyle;
use mod_api::{ClientHost, DrawContext, SoundPlay, Text};

use crate::config;
use crate::model::{Anchor, EVERYTHING, MAX_VOLUME, is_forbidden};
use crate::{ID, save, with_shared};

const WHITE: u32 = 0xFFFF_FFFF;
const AQUA: u32 = 0xFF00_DFDF;
const GREEN: u32 = 0xFF00_FF00;
const GRAY: u32 = 0xFFBB_BBBB;
const RED: u32 = 0xFFBB_0000;
const BLACK: u32 = 0xFF00_0000;
const DARK_BG: u32 = 0xFF00_0000;
const BRIGHT_BG: u32 = 0xC832_3232;
const GOLD_BG: u32 = 0x64FF_D700;
const X_SIZE: i32 = 256;
const Y_SIZE: i32 = 212;
const NAME_COLOR: u32 = 0xFFE0_E0E0;

// The static buttons, in the order they are added.
const GLOBAL: usize = 0;
const TMS: usize = 1;
const PREV: usize = 2;
const NEXT: usize = 3;
const DELETE: usize = 4;
const RECENT: usize = 5;
const ALL: usize = 6;
const MUFFLED: usize = 7;
const MODS: usize = 8;
const BLOCKS: usize = 9;
const KOFI: usize = 10;
const LATER: usize = 11;
const NEVER: usize = 12;
const ALIST: usize = 13;
const ANEW: usize = 14;
const AEDIT: usize = 15;
const ADEL: usize = 16;
const GENERAL: usize = 0;
const ANCHORS: usize = 1;
const NAME: usize = 0;
const BX: usize = 1;
const BY: usize = 2;
const BZ: usize = 3;
const DIM: usize = 4;
const RANGE: usize = 5;
const SEARCH: usize = 6;

/// `ESMButton`: its place from the screen's corner and its texture.
struct Btn {
    at: [i32; 4],
    tex: [i32; 2],
    label: String,
    tooltip: String,
    toggle: bool,
    can_hover: bool,
    selected: bool,
    active: bool,
    visible: bool,
}

/// One `ESMSlider` with its toggle and play buttons.
struct Row {
    key: String,
    y: i32,
    bg: u32,
    /// The message is green.
    muffling: bool,
    value: f64,
    visible: bool,
    active: bool,
    toggle_tex: bool,
    toggle_active: bool,
    play_exists: bool,
    play_active: bool,
}

struct AnchorBtn {
    index: usize,
    name: String,
    y: i32,
    scroll: bool,
    visible: bool,
}

struct Bar {
    w: Widgets,
    id: WidgetId,
    active: bool,
}

impl Bar {
    fn new(max: usize, bordered: bool) -> Self {
        let mut w = Widgets::new();
        let mut f = TextField::new([0.0; 4], max);
        f.bordered = bordered;
        let id = w.add_text_field(f);
        Self { w, id, active: true }
    }
    fn value(&self) -> String {
        self.w.text_field(self.id).map(|f| f.value().to_owned()).unwrap_or_default()
    }
    fn set(&mut self, v: &str) {
        if let Some(f) = self.w.text_field_mut(self.id) {
            f.set_value(v);
        }
    }
    fn rect(&self) -> [f32; 4] {
        self.w.text_field(self.id).map_or([0.0; 4], |f| f.rect)
    }
    fn focused(&self) -> bool {
        self.w.focused().is_some()
    }
    fn focus(&mut self, host: &dyn ClientHost, on: bool) {
        let id = on.then_some(self.id);
        self.w.set_focus(host, id);
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Hit {
    Tab(usize),
    Btn(usize),
    Bar(usize),
    Slider(usize),
    Toggle(usize),
    Play(usize),
    Pick,
    Accept,
    Cancel,
    Anchor(usize),
}

struct Screen {
    lang: BTreeMap<&'static str, String>,
    /// Opened from an inventory: closing goes back to it.
    parent_inventory: bool,
    close_requested: bool,
    tabs: [bool; 2], // showing
    tab_active: [bool; 2],
    tabs_visible: bool,
    btns: Vec<Btn>,
    bars: Vec<Bar>,
    rows: Vec<Row>,
    anchor_btns: Vec<AnchorBtn>,
    /// `this.anchor != null`; it is always the first of the list.
    anchor: bool,
    anchor_screen: bool,
    anchor_list_open: bool,
    name_in_use: bool,
    accept_active: bool,
    pick_active: bool,
    cancel_active: bool,
    accept_errors: String,
    dragging_scroller: bool,
    /// The slider the left button went down on.
    dragging_row: Option<usize>,
    show_volume: bool,
    scroller_y: f64,
    step: f64,
    built: bool,
    size: [f32; 2],
    mods: Vec<String>,
    sounds: Vec<String>,
    blocks: BTreeMap<String, Vec<String>>,
}

static SCREEN: Mutex<Option<Screen>> = Mutex::new(None);
/// `Constants.tempDisabledPlug`, reset at each join.
pub static TIP_LATER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn lock() -> std::sync::MutexGuard<'static, Option<Screen>> {
    SCREEN.lock().unwrap_or_else(|e| e.into_inner())
}

/// The close the last key or screen asked for: `Some(back to the inventory)`.
pub fn take_close() -> Option<bool> {
    let mut g = lock();
    let s = g.as_mut()?;
    std::mem::take(&mut s.close_requested).then_some(s.parent_inventory)
}

/// The screen went away: `onClose` saves.
pub fn closed() -> bool {
    let was = lock().take().is_some();
    if was {
        with_shared(save);
    }
    was
}

const LANG: &[&str] = &[
    "main_screen.main_title", "main_screen.main_title.no_anchors", "main_screen.tab.general", "main_screen.tab.anchors",
    "main_screen.searchbar.hint", "main_screen.tip", "main_screen.btn.local.tooltip", "main_screen.btn.global.tooltip",
    "main_screen.btn.previous_sounds.tooltip", "main_screen.btn.next_sounds.tooltip", "main_screen.btn.recent",
    "main_screen.btn.recent.tooltip", "main_screen.btn.all", "main_screen.btn.all.tooltip", "main_screen.btn.muffled",
    "main_screen.btn.muffled.tooltip", "main_screen.btn.mods", "main_screen.btn.mods.tooltip", "main_screen.btn.blocks",
    "main_screen.btn.blocks.tooltip", "main_screen.btn.tip.kofi.tooltip", "main_screen.btn.tip.later",
    "main_screen.btn.tip.later.tooltip", "main_screen.btn.tip.never", "main_screen.btn.tip.never.tooltip",
    "main_screen.btn.tms.tooltip.stop", "main_screen.btn.tms.tooltip.start", "main_screen.btn.delete.recent.tooltip",
    "main_screen.btn.delete.muffled.tooltip", "main_screen.btn.anchor_list.tooltip", "main_screen.btn.anchor_new.tooltip",
    "main_screen.btn.anchor_edit.tooltip", "main_screen.btn.anchor_delete.tooltip", "new_anchor.namebar.hint",
    "new_anchor.xbar.hint", "new_anchor.ybar.hint", "new_anchor.zbar.hint", "new_anchor.dimensionbar.hint",
    "new_anchor.rangebar.hint", "new_anchor.btn.anchors.set", "new_anchor.btn.accept", "new_anchor.btn.accept.tooltip",
    "new_anchor.btn.accept.tooltip.error", "new_anchor.btn.accept.tooltip.error.name", "new_anchor.btn.accept.tooltip.error.x",
    "new_anchor.btn.accept.tooltip.error.y", "new_anchor.btn.accept.tooltip.error.z", "new_anchor.btn.accept.tooltip.error.dim",
    "new_anchor.btn.accept.tooltip.error.range", "new_anchor.btn.cancel.tooltip", "new_anchor.namebar", "new_anchor.xbar",
    "new_anchor.ybar", "new_anchor.zbar", "new_anchor.dimensionbar", "new_anchor.rangebar", "new_anchor.namebar.nameuse",
    "slider.btn.muffler.muffle", "slider.btn.play.play_sound", "slider.btn.volume",
];

impl Screen {
    fn t(&self, key: &str) -> String {
        self.lang.get(key).cloned().unwrap_or_else(|| key.to_owned())
    }

    fn new(host: &dyn ClientHost, parent_inventory: bool) -> Self {
        let lang = LANG.iter().map(|k| (*k, host.translate(k).unwrap_or_else(|| (*k).to_owned()))).collect();
        let mut s = Screen {
            lang,
            parent_inventory,
            close_requested: false,
            tabs: [false; 2],
            tab_active: [true; 2],
            tabs_visible: !config::get().disable_anchors,
            btns: Vec::new(),
            bars: Vec::new(),
            rows: Vec::new(),
            anchor_btns: Vec::new(),
            anchor: false,
            anchor_screen: false,
            anchor_list_open: false,
            name_in_use: false,
            accept_active: false,
            pick_active: true,
            cancel_active: true,
            accept_errors: String::new(),
            dragging_scroller: false,
            dragging_row: None,
            show_volume: false,
            scroller_y: 33.0,
            step: 0.0,
            built: false,
            size: [0.0; 2],
            mods: mods_list(host),
            sounds: {
                let mut a: Vec<String> = host.sound_events().iter().map(|i| i.to_string()).collect();
                a.sort();
                a.dedup();
                a
            },
            blocks: block_sounds(host),
        };
        let (global, muffling) = (config::get().use_global_muffled_sounds, with_shared(|sh| sh.m.muffling));
        let t = |k: &str| s.t(k);
        let b = |x, y, w, h, u, v, tooltip: String| Btn {
            at: [x, y, w, h],
            tex: [u, v],
            label: String::new(),
            tooltip,
            toggle: false,
            can_hover: true,
            selected: false,
            active: true,
            visible: true,
        };
        let small = |x, y, label: String, tooltip: String| Btn { label, ..b(x, y, 44, 13, 51, 13, tooltip) };
        let mut btns = vec![
            b(233, 187, 11, 11, 0, 47, t(if global { "main_screen.btn.local.tooltip" } else { "main_screen.btn.global.tooltip" })),
            b(210, 189, 17, 17, 0, 13, t(if muffling { "main_screen.btn.tms.tooltip.stop" } else { "main_screen.btn.tms.tooltip.start" })),
            b(12, 187, 11, 11, 22, 47, t("main_screen.btn.previous_sounds.tooltip")),
            b(24, 187, 11, 11, 44, 47, t("main_screen.btn.next_sounds.tooltip")),
            b(189, 189, 17, 17, 34, 13, String::new()),
        ];
        for (x, k) in [(12, "recent"), (59, "all"), (106, "muffled"), (153, "mods"), (200, "blocks")] {
            btns.push(small(x, 38, t(&format!("main_screen.btn.{k}")), t(&format!("main_screen.btn.{k}.tooltip"))));
        }
        btns.push(small(59, 230, "   Ko-Fi".into(), t("main_screen.btn.tip.kofi.tooltip")));
        btns.push(small(106, 230, t("main_screen.btn.tip.later"), t("main_screen.btn.tip.later.tooltip")));
        btns.push(small(153, 230, t("main_screen.btn.tip.never"), t("main_screen.btn.tip.never.tooltip")));
        btns.push(b(20, 20, 11, 11, 66, 47, t("main_screen.btn.anchor_list.tooltip")));
        btns.push(b(33, 20, 11, 11, 99, 47, t("main_screen.btn.anchor_new.tooltip")));
        btns.push(b(214, 20, 11, 11, 88, 47, t("main_screen.btn.anchor_edit.tooltip")));
        btns.push(b(226, 20, 11, 11, 162, 47, t("main_screen.btn.anchor_delete.tooltip")));
        btns[GLOBAL].toggle = global;
        btns[TMS].toggle = !muffling;
        for i in [KOFI, LATER, NEVER, ALIST, ANEW, AEDIT, ADEL] {
            btns[i].visible = false;
        }
        s.btns = btns;
        for max in [20, 8, 4, 8, 32, 6] {
            s.bars.push(Bar::new(max, true));
        }
        s.bars.push(Bar::new(20, false));
        // postInit: the General tab and the Recent list.
        s.swap_tabs(GENERAL);
        s.set_selected(RECENT);
        s.update_buttons();
        s
    }

    fn selected(&self, b: usize) -> bool {
        self.btns[b].selected
    }

    fn set_selected(&mut self, b: usize) {
        for i in RECENT..=BLOCKS {
            self.btns[i].selected = i == b;
        }
        self.btns[DELETE].tooltip = self.t(if b == RECENT {
            "main_screen.btn.delete.recent.tooltip"
        } else {
            "main_screen.btn.delete.muffled.tooltip"
        });
    }

    fn swap_tabs(&mut self, tab: usize) {
        self.tabs = [tab == GENERAL, tab == ANCHORS];
        if tab == GENERAL {
            self.btns[GLOBAL].visible = true;
            for i in [ANEW, ALIST, AEDIT, ADEL] {
                self.btns[i].visible = false;
            }
            self.anchor = false;
            self.toggle_buttons(true);
        } else {
            self.btns[GLOBAL].visible = false;
            self.btns[ANEW].visible = true;
            self.update_anchor_buttons();
        }
        self.update_buttons();
    }

    /// `toggleButtons`: everything but the new anchor screen's widgets.
    fn toggle_buttons(&mut self, active: bool) {
        self.tab_active = [active; 2];
        let list_open = self.btns[ALIST].toggle;
        for (i, b) in self.btns.iter_mut().enumerate() {
            b.active = i == ALIST && list_open || active;
        }
        self.bars[SEARCH].active = active;
        for r in &mut self.rows {
            (r.active, r.toggle_active, r.play_active) = (active, active, active);
        }
    }

    fn update_anchor_buttons(&mut self) {
        let len = with_shared(|s| s.m.anchors.len());
        self.anchor = len > 0;
        self.btns[ALIST].visible = len > 1;
        self.btns[AEDIT].visible = len > 0;
        self.btns[ADEL].visible = len > 0;
        // With no anchor, only "new" and the General tab work.
        if self.tabs[ANCHORS] && !self.anchor {
            self.toggle_buttons(false);
            self.tab_active[GENERAL] = true;
            self.btns[ANEW].active = true;
        }
    }

    fn set_anchor_list_buttons(&mut self) {
        self.anchor_btns.clear();
        if self.btns[ALIST].toggle {
            self.anchor_list_open = true;
            self.toggle_buttons(false);
            let names: Vec<String> = with_shared(|s| s.m.anchors.iter().map(|a| a.name.clone()).collect());
            let scroll = names.len() > 11;
            for (i, name) in names.into_iter().enumerate().skip(1) {
                let y = 33 + 15 * (i as i32 - 1);
                self.anchor_btns.push(AnchorBtn { index: i, name, y, scroll, visible: (33..=180).contains(&y) });
            }
        } else {
            self.anchor_list_open = false;
            self.toggle_buttons(true);
        }
    }

    fn update_buttons(&mut self) {
        let c = config::get();
        let tab_anchors = self.tabs[ANCHORS];
        let selected = [RECENT, ALL, MUFFLED, MODS, BLOCKS].map(|b| self.selected(b));
        let [recent, all, muffled, mods, blocks] = selected;
        let has_anchor = self.anchor;
        let query = self.bars[SEARCH].value().to_lowercase();
        let cache = &self.blocks;
        let list: Vec<(String, f64, bool)> = with_shared(|s| {
            let covered = |map: &crate::model::Sounds, b: &String| cache.get(b).is_none_or(|v| v.iter().all(|x| map.contains_key(x)));
            let m = &mut s.m;
            if !m.blocks.is_empty() {
                let muffled = &m.muffled;
                m.blocks.retain(|b| covered(muffled, b));
            }
            if has_anchor && let Some(a) = m.anchors.first_mut() {
                // The Java mod's test is the other way round for anchors; kept as it is.
                let map = a.muffled.clone();
                a.blocks.retain(|b| !covered(&map, b));
            }
            let anchor = has_anchor.then(|| m.anchors.first()).flatten();
            let mut l: Vec<String> = if recent {
                let mut l = m.recent.clone();
                if tab_anchors {
                    l.push(EVERYTHING.into());
                }
                l
            } else if all {
                self.sounds.clone()
            } else if muffled {
                anchor.map_or(&m.muffled, |a| &a.muffled).keys().cloned().collect()
            } else if mods {
                self.mods.clone()
            } else if blocks {
                cache.keys().cloned().collect()
            } else {
                Vec::new()
            };
            if c.lawful_all_list && all {
                l.retain(|x| !is_forbidden(&m.forbidden, x));
            }
            if recent {
                l.reverse();
            } else {
                l.sort();
            }
            if m.muffled.is_empty() && !(tab_anchors && anchor.is_some()) && !l.is_empty() {
                m.blocks.clear();
            }
            let anchor = has_anchor.then(|| m.anchors.first()).flatten();
            l.into_iter()
                .filter(|x| x.to_lowercase().contains(&query))
                .map(|key| {
                    let first = cache.get(&key).and_then(|v| v.first());
                    let (map, blist) = match anchor.filter(|_| tab_anchors) {
                        Some(a) => (&a.muffled, &a.blocks),
                        None => (&m.muffled, &m.blocks),
                    };
                    let is_block = blocks && blist.contains(&key);
                    let value = if is_block { first.and_then(|f| map.get(f)) } else { map.get(&key) }.copied().unwrap_or(1.0);
                    let green = is_block || map.contains_key(&key) || mods && map.contains_key(&key.to_lowercase());
                    (key, value, green)
                })
                .collect()
        });
        // The rows alternate by the number of widgets added before them, which makes the first
        // row dark when the screen opens and bright after any rebuild.
        let first = usize::from(self.built);
        self.built = self.built || self.btns[RECENT].selected && self.size != [0.0; 2];
        self.dragging_row = None;
        self.rows = list
            .into_iter()
            .enumerate()
            .map(|(i, (key, value, muffling))| {
                let y = 55 + 13 * i as i32;
                let play_exists = !mods && key != EVERYTHING;
                Row {
                    y,
                    bg: if (i + first) % 2 == 0 { DARK_BG } else { BRIGHT_BG },
                    muffling,
                    value,
                    visible: y < 174 && !(tab_anchors && !has_anchor),
                    active: true,
                    toggle_tex: false,
                    toggle_active: true,
                    play_exists,
                    play_active: play_exists,
                    key,
                }
            })
            .collect();
        // The new anchor screen's widgets are made again.
        for i in 0..SEARCH {
            self.bars[i].set("");
            self.bars[i].active = true;
        }
        (self.accept_active, self.pick_active, self.cancel_active) = (false, true, true);
    }

    fn toggle_anchor_screen(&mut self, host: &dyn ClientHost, on: bool) {
        self.anchor_screen = on;
        self.name_in_use = false;
        for i in 0..SEARCH {
            self.bars[i].set("");
            self.bars[i].focus(host, false);
        }
        self.toggle_buttons(!on);
    }

    // -------------------------------------------------------------- ESMSlider

    fn replace_volume(&self, key: &str, volume: f64) {
        let sounds = if self.selected(BLOCKS) { self.blocks.get(key).cloned().unwrap_or_default() } else { vec![key.to_owned()] };
        let anchor = self.anchor;
        with_shared(|s| {
            let map = match s.m.anchors.first_mut() {
                Some(a) if anchor => &mut a.muffled,
                _ => &mut s.m.muffled,
            };
            for x in sounds {
                if let Some(v) = map.get_mut(&x) {
                    *v = volume;
                }
            }
        });
    }

    fn set_slider(&mut self, row: usize, value: f64) {
        self.rows[row].value = value.clamp(0.0, MAX_VOLUME);
        let key = self.rows[row].key.clone();
        self.replace_volume(&key, self.rows[row].value);
    }

    fn change_slider(&mut self, row: usize, mouse_x: f32) {
        let x = self.origin()[0] + if config::get().left_buttons { 35 } else { 11 };
        self.set_slider(row, f64::from(mouse_x - (x + 4) as f32) / (211.0 - 8.0));
    }

    fn muffle_key(&self, key: &str, volume: Option<f64>) {
        let anchor = self.anchor;
        with_shared(|s| {
            let map = match s.m.anchors.first_mut() {
                Some(a) if anchor => &mut a.muffled,
                _ => &mut s.m.muffled,
            };
            match volume {
                Some(v) => {
                    map.insert(key.to_owned(), v);
                }
                None => {
                    map.remove(key);
                }
            }
        });
    }

    /// The row's mute button (`setBtnToggleSound`).
    fn press_toggle(&mut self, row: usize) {
        let (key, was) = (self.rows[row].key.clone(), self.rows[row].muffling);
        let default = config::get().default_mute_volume.clamp(0.0, MAX_VOLUME);
        if self.selected(BLOCKS) {
            for sound in self.blocks.get(&key).cloned().unwrap_or_default() {
                if was {
                    self.muffle_key(&sound, None);
                } else {
                    self.rows[row].value = default;
                    self.replace_volume(&key, default);
                    self.muffle_key(&sound, Some(default));
                }
            }
            let anchor = self.anchor;
            with_shared(|s| {
                let list = match s.m.anchors.first_mut() {
                    Some(a) if anchor => &mut a.blocks,
                    _ => &mut s.m.blocks,
                };
                if was {
                    if let Some(i) = list.iter().position(|b| *b == key) {
                        list.remove(i);
                    }
                } else {
                    list.push(key.clone());
                }
            });
            self.rows[row].muffling = !was;
        } else {
            let stored = if self.selected(MODS) { key.to_lowercase() } else { key };
            self.rows[row].muffling = !was;
            if was {
                self.muffle_key(&stored, None);
                if self.selected(MUFFLED) && !self.selected(MODS) {
                    self.update_buttons();
                }
            } else {
                self.set_slider(row, default);
                self.muffle_key(&stored, Some(default));
            }
        }
        if let Some(r) = self.rows.get_mut(row) {
            r.toggle_tex = !r.toggle_tex;
        }
        with_shared(save);
    }

    fn press_play(&self, host: &dyn ClientHost, row: usize) {
        let mut key = self.rows[row].key.clone();
        if self.selected(BLOCKS) {
            let Some(sounds) = self.blocks.get(&key) else { return };
            key = sounds[(host.millis() % sounds.len().max(1) as u64) as usize].clone();
        }
        // `ESMPlay.isFromPSB`: this one plays unmuffled and isn't listed as recent.
        with_shared(|s| s.preview = Some(key.clone()));
        let _ = host.play_local_sound(&SoundPlay::ui(&key).with_volume(0.25), 0);
    }

    // -------------------------------------------------------------- layout

    fn origin(&self) -> [i32; 2] {
        [(self.size[0] as i32 - X_SIZE) / 2, (self.size[1] as i32 - Y_SIZE) / 2]
    }

    fn place(&self, at: [i32; 4]) -> [f32; 4] {
        let [x, y] = self.origin();
        [(x + at[0]) as f32, (y + at[1]) as f32, at[2] as f32, at[3] as f32]
    }

    /// The new anchor screen's widgets, placed from the exact centre.
    fn anchor_rect(&self, x: f64, y: f64, w: i32, h: i32) -> [f32; 4] {
        let ox = (f64::from(self.size[0]) - f64::from(X_SIZE)) / 2.0;
        let oy = (f64::from(self.size[1]) - f64::from(Y_SIZE)) / 2.0;
        [(ox + x) as i32 as f32, (oy + y) as i32 as f32, w as f32, h as f32]
    }

    fn pick_rect(&self) -> [f32; 4] {
        self.anchor_rect(160.5, 83.5, 22, 22)
    }
    fn accept_rect(&self) -> [f32; 4] {
        self.anchor_rect(153.5, 137.5, 17, 17)
    }
    fn cancel_rect(&self) -> [f32; 4] {
        self.anchor_rect(173.5, 137.5, 17, 17)
    }

    fn row_rect(&self, r: &Row) -> [f32; 4] {
        self.place([if config::get().left_buttons { 35 } else { 11 }, r.y, 211, 13])
    }
    fn toggle_rect(&self, r: &Row) -> [f32; 4] {
        let x = if config::get().left_buttons { 35 - 23 } else { 11 + 211 };
        self.place([x, r.y + 1, 11, 11])
    }
    fn play_rect(&self, r: &Row) -> [f32; 4] {
        let t = self.toggle_rect(r);
        [t[0] + 12.0, t[1], 11.0, 11.0]
    }

    /// The first widget under the mouse, in the order they were added.
    fn child_at(&self, m: [f32; 2]) -> Option<Hit> {
        if self.tabs_visible {
            for (i, x) in [(GENERAL, 34), (ANCHORS, 136)] {
                if self.tab_active[i] && over(self.place([x, 0, 86, 16]), m) {
                    return Some(Hit::Tab(i));
                }
            }
        }
        for (i, b) in self.btns.iter().enumerate() {
            if i == TMS && self.bars[SEARCH].active && over(self.place([44, 193, 128, 13]), m) {
                return Some(Hit::Bar(SEARCH));
            }
            if b.visible && b.active && over(self.place(b.at), m) {
                return Some(Hit::Btn(i));
            }
        }
        for (i, r) in self.rows.iter().enumerate().filter(|(_, r)| r.visible) {
            if r.active && over(self.row_rect(r), m) {
                return Some(Hit::Slider(i));
            }
            if r.toggle_active && over(self.toggle_rect(r), m) {
                return Some(Hit::Toggle(i));
            }
            if r.play_active && over(self.play_rect(r), m) {
                return Some(Hit::Play(i));
            }
        }
        if self.anchor_screen {
            for i in 0..SEARCH {
                if self.bars[i].active && over(self.bars[i].rect(), m) {
                    return Some(Hit::Bar(i));
                }
            }
            if self.pick_active && over(self.pick_rect(), m) {
                return Some(Hit::Pick);
            }
            if self.accept_active && over(self.accept_rect(), m) {
                return Some(Hit::Accept);
            }
            if self.cancel_active && over(self.cancel_rect(), m) {
                return Some(Hit::Cancel);
            }
        }
        for (i, a) in self.anchor_btns.iter().enumerate() {
            if a.visible && over(self.place([17, a.y, 222, 15]), m) {
                return Some(Hit::Anchor(i));
            }
        }
        None
    }

    // -------------------------------------------------------------- input

    fn scroll(&mut self, h: f64, v: f64) {
        let dir = if h == 0.0 { v } else { h };
        if dir == 0.0 {
            return;
        }
        if self.anchor && self.btns[ALIST].toggle {
            let (Some(first), Some(last)) = (self.anchor_btns.first(), self.anchor_btns.last()) else { return };
            if (dir > 0.0 && first.y == 33) || (dir < 0.0 && last.y <= 180) {
                return;
            }
            for a in &mut self.anchor_btns {
                a.y += 15 * dir.signum() as i32;
                a.visible = (33..=180).contains(&a.y);
            }
            if !self.dragging_scroller {
                self.scroller_y = (self.scroller_y - v.clamp(-1.0, 1.0) * self.step).clamp(33.0, 172.0);
            }
        } else {
            let (Some(first), Some(last)) = (self.rows.first(), self.rows.last()) else { return };
            if (dir > 0.0 && first.y == 55) || (dir < 0.0 && last.y <= 174) {
                return;
            }
            for r in &mut self.rows {
                r.y += 130 * dir.signum() as i32;
                r.visible = (55..=174).contains(&r.y);
            }
        }
    }

    fn press(&mut self, host: &dyn ClientHost, m: [f32; 2], button: i32, modifiers: u32) {
        let search = self.place([44, 193, 128, 13]);
        if button == 1 {
            // Right click: clear the search bar.
            if self.bars[SEARCH].active && over(search, m) {
                self.bars[SEARCH].set("");
                self.focus(host, Some(SEARCH));
                self.update_buttons();
                return;
            }
        } else {
            let on = self.bars[SEARCH].active && over(search, m);
            self.bars[SEARCH].focus(host, on);
            let x = m[0] as i32 - self.origin()[0];
            if self.btns[ALIST].toggle && (19..=32).contains(&x) {
                self.dragging_scroller = true;
            }
        }
        let hit = self.child_at(m);
        // The global/local switch and "Never" save the config on the click itself.
        if button == 0 && hit == Some(Hit::Btn(GLOBAL)) {
            let on = !self.btns[GLOBAL].toggle;
            config::update(|c| c.use_global_muffled_sounds = on);
            config::save(&config::get());
            with_shared(crate::reload_lists);
        }
        if button == 0 && hit == Some(Hit::Btn(NEVER)) {
            config::update(|c| c.show_tip = false);
            config::save(&config::get());
        }
        if button != 0 {
            return;
        }
        let Some(hit) = hit else { return };
        if !matches!(hit, Hit::Bar(_) | Hit::Play(_)) {
            let _ = host.play_local_sound(&SoundPlay::ui("minecraft:ui.button.click").with_volume(0.25), 0);
        }
        match hit {
            Hit::Bar(i) => {
                self.focus(host, Some(i));
                let _ = self.bars[i].w.mouse_pressed(host, m, 0, modifiers);
                return;
            }
            _ => self.focus(host, None),
        }
        match hit {
            Hit::Tab(t) => {
                with_shared(save);
                self.swap_tabs(t);
            }
            Hit::Btn(b) => self.press_button(host, b),
            Hit::Slider(i) => {
                if self.rows[i].muffling {
                    self.change_slider(i, m[0]);
                    self.show_volume = true;
                }
                self.dragging_row = Some(i);
            }
            Hit::Toggle(i) => self.press_toggle(i),
            Hit::Play(i) => self.press_play(host, i),
            Hit::Pick => {
                let pos = host.local_player().and_then(|p| p.entity().position(host));
                if let Some(p) = pos {
                    for (i, c) in [BX, BY, BZ].into_iter().zip(p) {
                        self.bars[i].set(&(c.floor() as i32).to_string());
                    }
                    let dim = host.dimension().to_string();
                    self.bars[DIM].set(&dim);
                    let max = config::get().max_anchor_range;
                    self.bars[RANGE].set(&max.to_string());
                } else {
                    eprintln!("[extremesoundmuffler] ERROR: PLAYER IS NULL SOMEHOW.");
                }
            }
            Hit::Accept => self.accept(host),
            Hit::Cancel => self.toggle_anchor_screen(host, false),
            Hit::Anchor(i) => {
                let a = &self.anchor_btns[i];
                // With a scroll bar, its strip of the row doesn't select.
                if a.scroll && m[0] < self.place([17, 0, 0, 0])[0] + 15.0 {
                    return;
                }
                let index = a.index;
                with_shared(|s| {
                    if index < s.m.anchors.len() {
                        let a = s.m.anchors.remove(index);
                        s.m.anchors.insert(0, a);
                    }
                });
                self.anchor = true;
                self.btns[ALIST].toggle = false;
                self.anchor_list_open = false;
                for b in [ANEW, AEDIT, ADEL] {
                    self.btns[b].visible = true;
                }
                self.toggle_buttons(true);
                self.set_anchor_list_buttons();
                self.update_buttons();
            }
            Hit::Bar(_) => {}
        }
    }

    fn press_button(&mut self, host: &dyn ClientHost, b: usize) {
        match b {
            GLOBAL => {
                self.btns[b].toggle = !self.btns[b].toggle;
                self.btns[b].tooltip = self.t(if self.btns[b].toggle { "main_screen.btn.local.tooltip" } else { "main_screen.btn.global.tooltip" });
                self.update_buttons();
            }
            TMS => {
                self.btns[b].toggle = !self.btns[b].toggle;
                let on = with_shared(|s| {
                    s.m.muffling = !s.m.muffling;
                    s.m.muffling
                });
                self.btns[b].tooltip = self.t(if on { "main_screen.btn.tms.tooltip.stop" } else { "main_screen.btn.tms.tooltip.start" });
            }
            PREV => self.scroll(0.0, 1.0),
            NEXT => self.scroll(0.0, -1.0),
            DELETE => {
                if self.selected(RECENT) {
                    with_shared(|s| s.m.recent.clear());
                } else {
                    with_shared(|s| {
                        s.m.muffled.clear();
                        s.m.blocks.clear();
                        save(s);
                    });
                }
                self.update_buttons();
            }
            RECENT..=BLOCKS => {
                self.set_selected(b);
                self.update_buttons();
            }
            KOFI => {
                let _ = host;
            }
            LATER => {
                TIP_LATER.store(true, std::sync::atomic::Ordering::Relaxed);
                self.show_tip_buttons(false);
            }
            NEVER => self.show_tip_buttons(false),
            ALIST => {
                self.btns[b].toggle = !self.btns[b].toggle;
                let n = with_shared(|s| s.m.anchors.len());
                self.step = f64::from(147 - 8) / (n as f64 - 11.0);
                self.set_anchor_list_buttons();
                let open = self.btns[b].toggle;
                for i in [ANEW, AEDIT, ADEL] {
                    self.btns[i].visible = !open;
                }
                if open {
                    self.scroller_y = 33.0;
                }
            }
            ANEW => self.toggle_anchor_screen(host, true),
            AEDIT => {
                // As in the Java mod this stays set after a cancel, until an edit is accepted.
                self.btns[b].selected = true;
                self.toggle_anchor_screen(host, true);
                if let Some(a) = with_shared(|s| s.m.anchors.first().cloned()) {
                    let p = a.pos.map(|p| p.map(|c| c.to_string())).unwrap_or_default();
                    self.bars[NAME].set(&a.name);
                    for (i, c) in [BX, BY, BZ].into_iter().zip(&p) {
                        self.bars[i].set(c);
                    }
                    self.bars[DIM].set(a.dimension.as_deref().unwrap_or(""));
                    self.bars[RANGE].set(&a.radius.to_string());
                }
            }
            ADEL => {
                with_shared(|s| {
                    if self.anchor && !s.m.anchors.is_empty() {
                        s.m.anchors.remove(0);
                    }
                });
                self.anchor = false;
                self.set_anchor_list_buttons();
                self.update_anchor_buttons();
                self.update_buttons();
            }
            _ => {}
        }
    }

    fn accept(&mut self, host: &dyn ClientHost) {
        let v: Vec<String> = (0..SEARCH).map(|i| self.bars[i].value()).collect();
        if v.iter().any(String::is_empty) {
            return;
        }
        let (Ok(x), Ok(y), Ok(z), Ok(range)) = (v[BX].parse::<i32>(), v[BY].parse::<i32>(), v[BZ].parse::<i32>(), v[RANGE].parse::<i32>()) else {
            return;
        };
        let range = range.clamp(1, config::get().max_anchor_range.max(1));
        let dimension = Some(if v[DIM].contains(':') { v[DIM].clone() } else { format!("minecraft:{}", v[DIM]) });
        let editing = self.btns[AEDIT].selected && with_shared(|s| !s.m.anchors.is_empty());
        let ok = with_shared(|s| {
            if editing {
                let a = &mut s.m.anchors[0];
                (a.name, a.pos, a.dimension, a.radius) = (v[NAME].clone(), Some([x, y, z]), dimension, range);
            } else if s.m.anchors.iter().any(|a| a.name == v[NAME]) {
                return false;
            } else {
                s.m.anchors.insert(0, Anchor { name: v[NAME].clone(), pos: Some([x, y, z]), dimension, radius: range, ..Anchor::default() });
            }
            true
        });
        if !ok {
            self.name_in_use = true;
            return;
        }
        self.btns[AEDIT].selected = false;
        self.anchor = true;
        self.toggle_anchor_screen(host, false);
        self.update_anchor_buttons();
        self.update_buttons();
    }

    fn focus(&mut self, host: &dyn ClientHost, bar: Option<usize>) {
        for (i, b) in self.bars.iter_mut().enumerate() {
            b.focus(host, bar == Some(i));
        }
    }

    fn show_tip_buttons(&mut self, show: bool) {
        for i in [KOFI, LATER, NEVER] {
            self.btns[i].visible = show;
        }
    }

    /// The number fields keep only digits and a minus before a digit.
    fn filter(&mut self, i: usize) {
        if !matches!(i, BX | BY | BZ | RANGE) {
            return;
        }
        let v: Vec<char> = self.bars[i].value().chars().collect();
        let f: String = v
            .iter()
            .enumerate()
            .filter(|(n, c)| c.is_ascii_digit() || **c == '-' && v.get(n + 1).is_some_and(|x| x.is_ascii_digit()))
            .map(|(_, c)| *c)
            .collect();
        if f.len() != v.len() {
            self.bars[i].set(&f);
        }
    }

    fn typed(&mut self, i: usize, before: String) {
        self.filter(i);
        if i == SEARCH && self.bars[i].value() != before {
            self.update_buttons();
        }
    }
}

fn over(r: [f32; 4], m: [f32; 2]) -> bool {
    m[0] >= r[0] && m[0] < r[0] + r[2] && m[1] >= r[1] && m[1] < r[1] + r[3]
}

/// The Mods list: every loaded mod's name but the forbidden ones, plus the game.
fn mods_list(host: &dyn ClientHost) -> Vec<String> {
    let forbidden = config::get().forbidden_mods;
    let loaded = host.mods();
    let mut names: Vec<String> = loaded.ids().filter(|id| !forbidden.iter().any(|f| f == id)).map(|id| loaded.display_name(id).to_owned()).collect();
    names.push("Minecraft".into());
    names.sort();
    names.dedup();
    names
}

/// `Constants.loadBlockSounds`: each block's name and its five sounds.
fn block_sounds(host: &dyn ClientHost) -> BTreeMap<String, Vec<String>> {
    let mut out = BTreeMap::new();
    let Some(blocks) = host.registry_entries("minecraft:block") else { return out };
    let ids: std::collections::BTreeSet<String> = blocks.iter().map(|b| b.to_string()).collect();
    for id in &ids {
        let (ns, path) = id.split_once(':').unwrap_or(("minecraft", id));
        // Stairs contain "air" too: the Java mod leaves them out. Wall forms share the standing
        // block's name and sounds.
        if format!("block.{ns}.{path}").contains("air") || path.contains("wall_") && ids.contains(&format!("{ns}:{}", path.replacen("wall_", "", 1))) {
            continue;
        }
        let Some(state) = host.block_state_id(id) else { continue };
        let Some(t) = mod_api::HostBlockStates::block_states(host).sound(state) else { continue };
        let key = format!("block.{ns}.{path}");
        let name = host.translate(&key).unwrap_or(key);
        out.insert(name, [t.break_sound, t.fall, t.hit, t.place, t.step].iter().map(|s| s.to_string()).collect());
    }
    out
}

pub fn open(host: &mut dyn ClientHost, parent_inventory: bool) {
    if !host.mod_screen_open(ID) {
        return;
    }
    let s = Screen::new(&*host, parent_inventory);
    *lock() = Some(s);
}

// ------------------------------------------------------------------ drawing

fn texture_id(name: &str) -> Option<mod_api::Identifier> {
    let theme = if config::get().use_dark_theme { "dark" } else { "light" };
    mod_api::Identifier::parse(&format!("{ID}:textures/gui/{theme}/{name}.png")).ok()
}

/// Part `uv` of a 256 by 256 texture of the mod, `src` big, into `at`.
pub fn blit_scaled(d: &mut dyn DrawContext, name: &str, at: [f32; 4], uv: [i32; 2], src: [i32; 2]) {
    let Some(id) = texture_id(name) else { return };
    let _ = d.gui_paint(&[GuiDraw::Texture {
        id,
        x: at[0] as i32,
        y: at[1] as i32,
        w: at[2] as i32,
        h: at[3] as i32,
        uv: [uv[0] as f32, uv[1] as f32],
        src,
        tex: [256, 256],
        color: WHITE,
    }]);
}

pub fn blit(d: &mut dyn DrawContext, name: &str, x: f32, y: f32, u: i32, v: i32, w: i32, h: i32) {
    blit_scaled(d, name, [x, y, w as f32, h as f32], [u, v], [w, h]);
}

fn width(d: &dyn DrawContext, s: &str) -> i32 {
    d.text_width(s) as i32
}

fn centered(d: &mut dyn DrawContext, s: &str, x: i32, y: i32, color: u32) {
    let w = width(d, s);
    d.text(s, [(x - w / 2) as f32, y as f32], color, true);
}

fn styled(s: &str, color: &str, bold: bool) -> Text {
    let mut st = TextStyle::default();
    st.color = Some(color.into());
    st.bold = bold.then_some(true);
    Text::literal(s.to_owned()).with_style(st)
}

/// Bold with no colour of its own, so the draw colour applies.
fn bold(s: &str) -> Text {
    let mut st = TextStyle::default();
    st.bold = Some(true);
    Text::literal(s.to_owned()).with_style(st)
}

fn tooltip_lines(s: &str) -> Vec<Text> {
    s.split('\n').map(|l| Text::literal(l.to_owned())).collect()
}

impl Screen {
    fn button(&self, d: &mut dyn DrawContext, b: &Btn, m: [f32; 2], tip: &mut Option<(Vec<Text>, [f32; 2])>) {
        let r = self.place(b.at);
        let hovered = over(r, m);
        let u = b.tex[0] + if b.toggle { b.at[2] } else { 0 };
        let v = b.tex[1] + if hovered && b.can_hover && b.active { b.at[3] } else { 0 };
        blit(d, "icons", r[0], r[1], u, v, b.at[2], b.at[3]);
        let dark = config::get().use_dark_theme;
        if !b.label.is_empty() {
            let x = (r[0] + r[2] / 2.0 - width(d, &b.label) as f32 / 2.0) as i32;
            let color = if b.selected { GREEN } else if hovered { AQUA } else if dark { GRAY } else { BLACK };
            d.text(&b.label, [x as f32, r[1] + 3.0], color, b.selected);
        }
        if hovered && b.active && !b.tooltip.is_empty() {
            let x = r[0] as i32 - width(d, &b.tooltip) / 2;
            let y = if r[1] > 200.0 { r[1] as i32 + b.at[3] + 18 } else { r[1] as i32 - 1 };
            *tip = Some((tooltip_lines(&b.tooltip), [x as f32, y as f32]));
        }
        if b.label.contains("Ko-Fi") {
            blit_scaled(d, "icons", [r[0] + 2.0, r[1] + 2.0, 11.0, 9.0], [0, 117], [31, 25]);
        }
    }

    fn render_row(&mut self, d: &mut dyn DrawContext, host: &dyn ClientHost, i: usize, m: [f32; 2], tip: &mut Option<(Vec<Text>, [f32; 2])>) {
        let row = &self.rows[i];
        if !row.visible {
            return;
        }
        let r = self.row_rect(row);
        let hovered = over(r, m) && row.active;
        d.fill([r[0], r[1], r[2] - 1.0, r[3]], row.bg);
        if row.muffling {
            let w = (row.value * f64::from(211 - 6)) as i32 + 5;
            blit(d, "icons", r[0], r[1], 0, 0, w, 13);
        }
        if self.show_volume && self.dragging_row == Some(i) && hovered {
            let text = self.t("slider.btn.volume").replace("%s", &((row.value * 100.0) as i32).to_string());
            centered(d, &text, r[0] as i32 + 105, r[1] as i32 + 2, AQUA);
        } else {
            let mut msg = row.key.clone();
            let parts: Vec<&str> = row.key.trim_end_matches(':').split(':').collect();
            if parts.len() == 2 {
                msg = format!("{}:{}", parts[1], parts[0]);
            }
            let full = width(d, &msg);
            if hovered && full > 205 {
                // `extractScrollingStringOverContents`: the text swings from end to end.
                let (left, right) = (r[0] + 2.0, r[0] + r[2] - 2.0);
                let over_by = f64::from(full - (right - left) as i32);
                let time = host.millis() as f64 / 1000.0;
                let period = (over_by * 0.5).max(3.0);
                let a = (std::f64::consts::FRAC_PI_2 * (std::f64::consts::TAU * time / period).cos()).sin() / 2.0 + 0.5;
                if d.push_clip([left, r[1] - 2.0, right - left, 15.0]).is_ok() {
                    d.text(&msg, [left - (a * over_by) as i32 as f32, r[1] + 2.0], AQUA, true);
                    let _ = d.pop_clip();
                }
            } else {
                while width(d, &msg) > 205 && msg.pop().is_some() {}
                let color = if hovered { AQUA } else if row.muffling { GREEN } else { WHITE };
                d.text(&msg, [r[0] + 2.0, r[1] + 2.0], color, true);
            }
        }
        if hovered && row.muffling {
            blit(d, "icons", r[0] + (row.value * f64::from(211 - 3)) as i32 as f32 + 1.0, r[1] + 2.0, 154, 59, 4, 9);
        }
        self.rows[i].toggle_tex = self.rows[i].muffling;
        let row = &self.rows[i];
        let small = |at: [i32; 4], u: i32, toggle: bool, can_hover: bool, active: bool, tooltip: String| Btn {
            at,
            tex: [u, 47],
            label: String::new(),
            tooltip,
            toggle,
            can_hover,
            selected: false,
            active,
            visible: true,
        };
        let [ox, oy] = self.origin();
        let tr = self.toggle_rect(row);
        let at = [tr[0] as i32 - ox, tr[1] as i32 - oy, 11, 11];
        let t = small(at, 132, row.toggle_tex, true, row.toggle_active, self.t("slider.btn.muffler.muffle"));
        self.button(d, &t, m, tip);
        let at = [at[0] + 12, at[1], 11, 11];
        let p = small(at, 110, !row.play_exists, row.play_exists, row.play_active, self.t("slider.btn.play.play_sound"));
        self.button(d, &p, m, tip);
    }

    fn bar(&mut self, d: &mut dyn DrawContext, host: &dyn ClientHost, i: usize, rect: [f32; 4], hint: String, m: [f32; 2]) {
        let color = if i == NAME && self.name_in_use { RED } else { NAME_COLOR };
        let b = &mut self.bars[i];
        let focused = b.focused();
        let active = b.active;
        let empty = b.value().is_empty();
        let mut bordered = true;
        if let Some(f) = b.w.text_field_mut(b.id) {
            f.rect = rect;
            f.active = active;
            f.text_color = color;
            bordered = f.bordered;
        }
        let _ = b.w.draw(d, host, m);
        if empty && !focused {
            let at = if bordered { [rect[0] + 4.0, rect[1] + (rect[3] - 8.0) / 2.0] } else { [rect[0], rect[1]] };
            d.text(&hint, at, 0xFF55_5555, true);
        }
    }

    fn render(&mut self, d: &mut dyn DrawContext, host: &dyn ClientHost, m: [f32; 2]) {
        self.size = d.size();
        let c = config::get();
        let [gx, gy] = self.origin();
        let (fx, fy) = (gx as f32, gy as f32);
        let dark = c.use_dark_theme;
        let anchors_off = c.disable_anchors;
        let general = anchors_off || self.tabs[GENERAL];
        let mut tip: Option<(Vec<Text>, [f32; 2])> = None;

        // The blurred, darkened world, as behind any screen.
        d.blur_behind();
        d.draw_menu_background([0.0, 0.0, self.size[0], self.size[1]], true);
        blit(d, "esm_gui", fx, fy, 0, 0, X_SIZE, Y_SIZE);
        if general {
            let g = self.place(self.btns[GLOBAL].at);
            blit(d, "icons", g[0] - 2.0, g[1] - 2.0, 95, 13, 15, 15);
        }
        let muffled = with_shared(|s| s.m.muffled.len());
        if muffled >= 10 && !TIP_LATER.load(std::sync::atomic::Ordering::Relaxed) && c.show_tip {
            self.show_tip_buttons(true);
            d.fill([fx + 3.0, fy + 213.0, 250.0, 34.0], DARK_BG);
            d.fill([fx + 4.0, fy + 214.0, 248.0, 32.0], GOLD_BG);
            d.fill([fx + 5.0, fy + 215.0, 246.0, 30.0], DARK_BG);
            let t = self.t("main_screen.tip");
            centered(d, &t, gx + 128, gy + 218, WHITE);
        } else if self.btns[KOFI].visible {
            self.show_tip_buttons(false);
        }

        // ------------------------------------------------ widgets, in the order added
        if self.tabs_visible {
            for (i, x, key) in [(GENERAL, 34, "main_screen.tab.general"), (ANCHORS, 136, "main_screen.tab.anchors")] {
                let r = self.place([x, 0, 86, 16]);
                let mut color = if over(r, m) { AQUA } else { WHITE };
                if self.tabs[i] {
                    blit(d, "icons", r[0], r[1], 0, 69, 86, 16);
                    color = GREEN;
                } else {
                    blit(d, "icons", r[0], r[1], 88, 69, 86, 16);
                }
                let t = self.t(key);
                centered(d, &t, r[0] as i32 + 43, r[1] as i32 + 4, color);
            }
        }
        for i in 0..self.btns.len() {
            if i == TMS {
                let hint = self.t("main_screen.searchbar.hint");
                let r = self.place([44, 193, 128, 13]);
                self.bar(d, host, SEARCH, r, hint, m);
            }
            if self.btns[i].visible {
                self.button(d, &self.btns[i], m, &mut tip);
            }
        }
        for i in 0..self.rows.len() {
            self.render_row(d, host, i, m, &mut tip);
        }
        if self.anchor_screen {
            let max = c.max_anchor_range.to_string();
            let places = [
                (NAME, 94.5, 57.5, 100, "new_anchor.namebar.hint"),
                (BX, 76.5, 73.5, 66, "new_anchor.xbar.hint"),
                (BY, 76.5, 89.5, 66, "new_anchor.ybar.hint"),
                (BZ, 76.5, 105.5, 66, "new_anchor.zbar.hint"),
                (DIM, 81.5, 121.5, 117, "new_anchor.dimensionbar.hint"),
                (RANGE, 96.5, 139.5, 49, "new_anchor.rangebar.hint"),
            ];
            for (i, x, y, w, key) in places {
                let r = self.anchor_rect(x, y, w, 13);
                let hint = self.t(key).replace("%s", &max);
                self.bar(d, host, i, r, hint, m);
            }
            let pick = self.pick_rect();
            let hovered = over(pick, m);
            let v = if hovered && self.pick_active { 22 } else { 0 };
            blit(d, "icons", pick[0], pick[1], 204, v, 22, 22);
            if hovered && self.pick_active {
                let t = self.t("new_anchor.btn.anchors.set");
                let x = pick[0] as i32 - width(d, &t) / 2;
                let y = if pick[1] > 200.0 { pick[1] + 22.0 + 18.0 } else { pick[1] - 1.0 };
                tip = Some((tooltip_lines(&t), [x as f32, y]));
            }
            for (r, label, color, active, text) in [
                (self.accept_rect(), "\u{2714}", "green", self.accept_active, self.accept_errors.clone()),
                (self.cancel_rect(), "\u{2718}", "red", self.cancel_active, self.t("new_anchor.btn.cancel.tooltip")),
            ] {
                let _ = d.widget_button(r, &styled(label, color, false), active, active && over(r, m));
                if over(r, m) && !text.is_empty() {
                    tip = Some((tooltip_lines(&text), m));
                }
            }
        }
        for i in 0..self.anchor_btns.len() {
            let a = &self.anchor_btns[i];
            if !a.visible {
                continue;
            }
            let r = self.place([17, a.y, 222, 15]);
            blit(d, "icons", r[0], r[1], 0, if a.scroll { 102 } else { 85 }, 222, 15);
            let x = (r[0] + 111.0 - width(d, &a.name) as f32 / 2.0) as i32;
            let color = if over(r, m) { AQUA } else { WHITE };
            d.text(&a.name, [x as f32, r[1] + 3.0], color, false);
        }

        // ------------------------------------------------ what the screen draws after its widgets
        let first_anchor = with_shared(|s| s.m.anchors.first().map(|a| a.name.clone()));
        if general {
            let t = self.t("main_screen.main_title");
            centered(d, &t, gx + 128, gy + 22, WHITE);
        } else if self.tabs[ANCHORS] {
            let title = match first_anchor {
                None => {
                    let pos = if (host.millis() / 1000) % 3 == 0 { 15 } else { 13 };
                    let n = self.place(self.btns[ANEW].at);
                    let _ = d.gui_paint(&[GuiDraw::Text {
                        text: bold("\u{25C0}"),
                        x: n[0] as i32 + pos,
                        y: n[1] as i32 + 2,
                        color: RED,
                        shadow: true,
                    }]);
                    self.t("main_screen.main_title.no_anchors")
                }
                Some(name) => name,
            };
            centered(d, &title, gx + 128, gy + 22, WHITE);
        }
        // The page buttons grey out at either end; this takes effect from the next frame.
        let open = self.btns[ALIST].toggle;
        for (b, at_end) in [
            (PREV, self.rows.first().is_none_or(|r| r.y == 55)),
            (NEXT, self.rows.last().is_none_or(|r| r.y <= 174)),
        ] {
            let end = at_end || open;
            (self.btns[b].toggle, self.btns[b].can_hover, self.btns[b].active) = (end, !end, !end);
        }
        if !anchors_off {
            if self.anchor_screen {
                let xras = (self.size[0] as i32 - 153) / 2;
                blit(d, "new_anchor_gui", xras as f32, ((self.size[1] as i32 - 119) / 2) as f32, 0, 0, 153, 118);
                let color = if dark { GRAY } else { BLACK };
                for (i, key) in [(NAME, "namebar"), (BX, "xbar"), (BY, "ybar"), (BZ, "zbar"), (DIM, "dimensionbar"), (RANGE, "rangebar")] {
                    let t = self.t(&format!("new_anchor.{key}"));
                    d.text(&t, [(xras + 10) as f32, self.bars[i].rect()[1] + 2.0], color, false);
                }
                let mut errors = self.t("new_anchor.btn.accept.tooltip.error");
                let mut missing = false;
                for (i, key) in [(NAME, "name"), (BX, "x"), (BY, "y"), (BZ, "z"), (DIM, "dim"), (RANGE, "range")] {
                    if self.bars[i].value().is_empty() {
                        errors.push_str(&self.t(&format!("new_anchor.btn.accept.tooltip.error.{key}")));
                        missing = true;
                    }
                }
                self.accept_errors = if missing { errors } else { self.t("new_anchor.btn.accept.tooltip") };
                self.accept_active = !missing;
                if self.name_in_use {
                    let r = self.bars[NAME].rect();
                    let t = self.t("new_anchor.namebar.nameuse");
                    tip = Some((tooltip_lines(&t), [r[0] - 12.0, r[1] - 1.0]));
                }
            }
            if open && !self.anchor_btns.is_empty() {
                blit(d, "icons", fx + 17.0, fy + 32.0, 0, 101, 222, 1);
                let last = self.anchor_btns.last().map_or(0, |a| a.y);
                blit(d, "icons", fx + 17.0, fy + 183.min(last + 15) as f32, 0, 100, 222, 1);
                if self.anchor_btns.len() + 1 > 11 {
                    let x = fx + 17.0;
                    if m[0] >= x && m[0] <= x + 20.0 {
                        d.request_cursor(if self.dragging_scroller { CursorShape::ResizeNs } else { CursorShape::Arrow });
                    }
                    blit(d, "icons", fx + 20.0, fy + (self.scroller_y as i32) as f32, 154, 47, 8, 11);
                }
            }
        }
        if let Some((lines, at)) = tip {
            let _ = d.gui_tooltip(&lines, at);
        }
    }
}

pub fn render(host: &dyn ClientHost, d: &mut dyn DrawContext, mouse: [f32; 2]) {
    if let Some(s) = lock().as_mut() {
        // The first frame learns the window's size.
        if s.size != d.size() {
            s.size = d.size();
        }
        s.render(d, host, mouse);
    }
}

// ------------------------------------------------------------------ input hooks

pub fn mouse_pressed(host: &dyn ClientHost, at: [f32; 2], button: i32, modifiers: u32) -> bool {
    lock().as_mut().map(|s| s.press(host, at, button, modifiers)).is_some()
}

pub fn mouse_released(button: i32) -> bool {
    let mut g = lock();
    let Some(s) = g.as_mut() else { return false };
    s.dragging_scroller = false;
    if button == 0 {
        s.dragging_row = None;
        for b in &mut s.bars {
            let _ = b.w.mouse_released(button);
        }
    }
    true
}

pub fn mouse_dragged(host: &dyn ClientHost, at: [f32; 2], button: i32) -> bool {
    let mut g = lock();
    let Some(s) = g.as_mut() else { return false };
    if s.dragging_scroller {
        let y = (at[1] - s.origin()[1] as f32) as f64;
        s.scroller_y = y.clamp(33.0, 172.0).floor();
        let shift = ((s.scroller_y - 33.0) / s.step + 0.5).floor() as i64;
        for (i, a) in s.anchor_btns.iter_mut().enumerate() {
            a.y = (33 + 15 * (i as i64 - shift)).clamp(-100_000, 100_000) as i32;
            a.visible = (33..=180).contains(&a.y);
        }
    } else if button == 0 {
        if let Some(i) = s.dragging_row {
            if i < s.rows.len() {
                s.change_slider(i, at[0]);
            }
        } else {
            for b in &mut s.bars {
                if b.focused() {
                    let _ = b.w.mouse_dragged(host, at, button);
                }
            }
        }
    }
    true
}

pub fn scrolled(dx: f64, dy: f64) -> bool {
    lock().as_mut().map(|s| s.scroll(dx, dy)).is_some()
}

pub fn key_pressed(host: &dyn ClientHost, key: &str, modifiers: u32) -> bool {
    let mut g = lock();
    let Some(s) = g.as_mut() else { return false };
    if key == "key.keyboard.enter" || key == "key.keyboard.keypad.enter" {
        s.bars[SEARCH].focus(host, false);
        return true;
    }
    let inventory = key == inventory_key();
    let own = host.mod_key(ID, "open").is_some_and(|(k, _)| k == key && key != "key.keyboard.unknown");
    if inventory || own {
        if s.anchor_list_open {
            s.btns[ALIST].toggle = false;
            s.anchor_list_open = false;
            // New, Edit and Delete stay hidden here, as in the Java `keyPressed`.
            s.set_anchor_list_buttons();
        } else if !s.bars.iter().any(Bar::focused) {
            s.close_requested = true;
        }
        return true;
    }
    if s.name_in_use && s.bars[NAME].focused() {
        s.name_in_use = false;
    }
    if key == "key.keyboard.escape" {
        s.close_requested = true;
        return true;
    }
    if key == "key.keyboard.tab" && s.anchor_screen {
        let now = (0..SEARCH).find(|i| s.bars[*i].focused());
        let shift = modifiers & 1 != 0;
        let next = now.map_or(NAME, |i| if shift { (i + SEARCH - 1) % SEARCH } else { (i + 1) % SEARCH });
        s.focus(host, Some(next));
        return true;
    }
    for i in 0..s.bars.len() {
        if s.bars[i].focused() && s.bars[i].active {
            let before = s.bars[i].value();
            let _ = s.bars[i].w.key_pressed(host, key, modifiers);
            s.typed(i, before);
        }
    }
    true
}

/// `MufflerScreen.keyReleased`: any key let go while the search box has the focus rebuilds the list.
pub fn key_released() {
    if let Some(s) = lock().as_mut()
        && s.bars[SEARCH].focused()
    {
        s.update_buttons();
    }
}

/// `minecraft.options.keyInventory`, as the player bound it.
fn inventory_key() -> String {
    std::fs::read_to_string("options.txt")
        .ok()
        .and_then(|t| t.lines().find_map(|l| l.strip_prefix("key_key.inventory:").map(str::to_owned)))
        .unwrap_or_else(|| "key.keyboard.e".into())
}

pub fn char_typed(host: &dyn ClientHost, c: char) -> bool {
    let mut g = lock();
    let Some(s) = g.as_mut() else { return false };
    for i in 0..s.bars.len() {
        if s.bars[i].focused() && s.bars[i].active {
            let before = s.bars[i].value();
            let _ = s.bars[i].w.char_typed(host, c);
            s.typed(i, before);
        }
    }
    true
}
