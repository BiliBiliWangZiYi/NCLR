//! `client/gui/ArmorPosesScreen` with its two pose lists.

use std::time::{SystemTime, UNIX_EPOCH};

use cloth::gfx::{Cx, Dim, Gfx, KeyEvent, MouseEvent};
use cloth::widgets::EditBox;
use mod_api::{Compound, Tag};
use mod_api::Text;

use crate::client::list::{self, List};
use crate::client::presets;
use crate::client::send;
use crate::client::stand::StandScreen;
use crate::client::widgets::{Btn, WHITE, tr};
use crate::{nbt, reference};

#[derive(Clone)]
pub struct Entry {
    pub name: Text,
    /// The name as shown, which sorts and filters.
    shown: String,
    pub raw: String,
    data: String,
    pub user: bool,
}

impl Entry {
    pub fn tag(&self) -> Option<Compound> {
        nbt::parse(&self.data)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Sort {
    AToZ,
    ZToA,
}

pub enum Nav {
    Stay,
    Back,
    Delete(Entry),
}

struct Widgets {
    cancel: Btn,
    apply: Btn,
    search: EditBox,
    lists: [List; 2],
    a_to_z: Btn,
    z_to_a: Btn,
}

pub struct PosesScreen {
    all: [Vec<Entry>; 2],
    shown: [Vec<Entry>; 2],
    selected: Option<Entry>,
    sort: Sort,
    stale: bool,
    widgets: Option<Widgets>,
    size: (i32, i32),
}

/// `String.compareTo`.
fn order(a: &Entry, b: &Entry) -> std::cmp::Ordering {
    a.shown.encode_utf16().cmp(b.shown.encode_utf16())
}

impl PosesScreen {
    pub fn new(cx: &Cx) -> Self {
        let entry = |name: Text, raw: &str, data: &str, user: bool| Entry {
            shown: cx.string(&name),
            name,
            raw: raw.to_owned(),
            data: data.to_owned(),
            user,
        };
        let mut default: Vec<Entry> = reference::DEFAULT_POSES
            .iter()
            .map(|(name, data)| entry(tr(&format!("armorposer.gui.pose.{name}")), name, data, false))
            .collect();
        let mut user: Vec<Entry> = presets::load(cx.host)
            .iter()
            .map(|p| entry(Text::literal(p.name.clone()), &p.name, &p.data, true))
            .collect();
        default.sort_by(order);
        user.sort_by(order);
        PosesScreen {
            all: [default, user],
            shown: Default::default(),
            selected: None,
            sort: Sort::AToZ,
            stale: true,
            widgets: None,
            size: (0, 0),
        }
    }

    fn init(&mut self, _cx: &Cx, width: i32, height: i32) {
        self.size = (width, height);
        let center = width / 2;
        let list_width = width / 4 + 20;
        let close_width = (width - list_width - 18).min(160);
        let x = center - close_width / 2 + 6;
        let mut y = height - 26;
        let cancel = Btn::new(x, y, close_width, 20, tr("gui.cancel"));
        y -= 24;
        let mut apply = Btn::new(x, y, close_width, 20, tr("armorposer.gui.poses.selection.apply"));
        apply.button.active = self.selected.is_some();
        y -= 20;
        let mut search = EditBox::new("", list_width - 2, 14);
        search.dim = Dim::new(center - list_width / 2 + 7, y, list_width - 2, 14);
        search.max_length = 32;
        if let Some(old) = &self.widgets {
            search.set_value(&old.search.value());
        }
        let lists = [
            List::new(0, list_width, height, list_width - 6),
            List::new(width - list_width, list_width, height, width - 6),
        ];
        // `SortType.values()` counts the unsorted order too: three.
        let part = list_width / 3;
        let a_to_z = Btn::new(center + 6 - part, 6, part - 1, 20, tr("armorposer.gui.poses.search.a_to_z"));
        let z_to_a = Btn::new(center + 6 - part + part + 1, 6, part - 1, 20, tr("armorposer.gui.poses.search.z_to_a"));
        self.widgets = Some(Widgets { cancel, apply, search, lists, a_to_z, z_to_a });
        self.stale = true;
    }

    /// `tick`: the lists follow the search field and the order.
    fn tick(&mut self, width: i32, height: i32, cx: &Cx) {
        if self.widgets.is_none() || self.size != (width, height) {
            self.init(cx, width, height);
        }
        let Some(w) = &mut self.widgets else { return };
        w.a_to_z.button.active = self.sort != Sort::AToZ;
        w.z_to_a.button.active = self.sort != Sort::ZToA;
        if !self.stale {
            return;
        }
        let filter = w.search.value().to_lowercase();
        for i in 0..2 {
            let mut shown: Vec<Entry> =
                self.all[i].iter().filter(|e| e.shown.to_lowercase().contains(&filter)).cloned().collect();
            match self.sort {
                Sort::AToZ => shown.sort_by(order),
                Sort::ZToA => shown.sort_by(|a, b| order(b, a)),
            }
            w.lists[i].refreshed(shown.len());
            self.shown[i] = shown;
        }
        self.selected = None;
        self.stale = false;
    }

    /// The Apply button's action, on the stand screen's fields.
    fn apply(&self, cx: &Cx, stand: &mut StandScreen) {
        let Some(selected) = &self.selected else { return };
        if !selected.user && selected.raw == "random" {
            let mut seed = SystemTime::now().duration_since(UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64) | 1;
            for i in 0..18 {
                // xorshift64, for `Math.random()`.
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                let unit = (seed >> 11) as f64 / (1u64 << 53) as f64;
                stand.set_pose_field(i, ((unit * 70.0 - 35.0) as f32) as i32 as f32);
            }
            stand.fields_updated(cx);
            return;
        }
        let Some(tag) = selected.tag() else { return };
        if let Some(Tag::List(actions)) = nbt::get(&tag, "Actions") {
            for action in actions {
                let Tag::Compound(action) = action else { continue };
                let text = |key: &str| match nbt::get(action, key) {
                    Some(Tag::String(s)) => s.to_string_lossy(),
                    _ => Default::default(),
                };
                if text("Type") != "swap" {
                    continue;
                }
                let which = match &*text("Action") {
                    "SWAP_WITH_HEAD" => send::SWAP_WITH_HEAD,
                    "SWAP_HANDS" => send::SWAP_HANDS,
                    _ => continue,
                };
                let target = stand.stand();
                send::swap(cx.host, &target, which);
            }
        }
        stand.read_fields(&tag);
        stand.update_entity(cx, &tag);
        let offset = stand.offset();
        stand.set_last_send_offset(offset);
    }

    pub fn mouse_clicked(&mut self, cx: &Cx, e: &MouseEvent, stand: &mut StandScreen) -> Nav {
        let Some(w) = &mut self.widgets else { return Nav::Stay };
        if w.cancel.clicked(cx, e) {
            return Nav::Back;
        }
        if w.apply.clicked(cx, e) {
            self.apply(cx, stand);
            return Nav::Back;
        }
        let in_search = w.search.mouse_clicked(cx, e);
        if !in_search {
            w.search.set_focused(cx, false);
        }
        // The Java compares with 1, which 26.3 numbers the left button: right, as it means to.
        if e.button == 1 && w.search.dim.contains(e.x, e.y) {
            w.search.set_value("");
            self.stale = true;
        }
        for i in 0..2 {
            if let Some(index) = w.lists[i].mouse_clicked(self.shown[i].len(), e) {
                w.lists[i].selected = Some(index);
                self.selected = self.shown[i].get(index).cloned();
                w.apply.button.active = self.selected.is_some();
                cx.play_down_sound();
                return Nav::Stay;
            }
        }
        if w.a_to_z.clicked(cx, e) {
            (self.sort, self.stale) = (Sort::AToZ, true);
        } else if w.z_to_a.clicked(cx, e) {
            (self.sort, self.stale) = (Sort::ZToA, true);
        }
        Nav::Stay
    }

    pub fn mouse_released(&mut self) {
        if let Some(w) = &mut self.widgets {
            w.lists.iter_mut().for_each(List::mouse_released);
        }
    }

    pub fn mouse_dragged(&mut self, cx: &Cx, e: &MouseEvent, drag_y: f64) {
        let Some(w) = &mut self.widgets else { return };
        for (i, list) in w.lists.iter_mut().enumerate() {
            list.mouse_dragged(self.shown[i].len(), e, drag_y);
        }
        w.search.mouse_dragged(cx, e);
    }

    pub fn mouse_scrolled(&mut self, x: f64, y: f64, amount: f64) {
        let Some(w) = &mut self.widgets else { return };
        for (i, list) in w.lists.iter_mut().enumerate() {
            if list.mouse_scrolled(self.shown[i].len(), x, y, amount) {
                return;
            }
        }
    }

    pub fn key_pressed(&mut self, cx: &Cx, e: &KeyEvent) -> Nav {
        // The Java compares with 261, no key in 26.3: Delete, as it means to.
        if e.name() == "delete"
            && let Some(selected) = self.selected.as_ref().filter(|s| s.user)
        {
            return Nav::Delete(selected.clone());
        }
        let Some(w) = &mut self.widgets else { return Nav::Stay };
        let before = w.search.value();
        if w.search.key_pressed(cx, e) {
            self.stale |= before != w.search.value();
            return Nav::Stay;
        }
        if e.name() == "escape" {
            return Nav::Back;
        }
        Nav::Stay
    }

    pub fn char_typed(&mut self, cx: &Cx, c: char) {
        let Some(w) = &mut self.widgets else { return };
        let before = w.search.value();
        if w.search.char_typed(cx, c) {
            self.stale |= before != w.search.value();
        }
    }

    pub fn render(&mut self, g: &mut Gfx, hovered: &mut Option<Text>) {
        self.tick(g.cx.width, g.cx.height, g.cx);
        let width = self.size.0;
        let Some(w) = &mut self.widgets else { return };
        w.cancel.render(g, hovered);
        w.apply.render(g, hovered);
        w.search.render(g, None);
        let titles = [tr("armorposer.gui.poses.default"), tr("armorposer.gui.poses.user")];
        for (i, list) in w.lists.iter_mut().enumerate() {
            let entries = &self.shown[i];
            let selected = list.selected;
            let shadow = list::List::new(list.x, list.width, list.height, list.bar_x);
            list.render(g, &titles[i], entries.len(), |g, row| {
                let entry = &entries[row.index];
                shadow.entry_name(g, &entry.name, row);
                if selected == Some(row.index)
                    && let Some(tag) = entry.tag()
                {
                    let mut tag = tag;
                    nbt::put(&mut tag, "NoBasePlate", nbt::boolean_tag(true));
                    nbt::put(&mut tag, "ShowArms", nbt::boolean_tag(true));
                    list::preview(g, &tag, row.x + 16, row.y + 28);
                }
            });
        }
        w.a_to_z.render(g, hovered);
        w.z_to_a.render(g, hovered);
        g.centered_text(&tr("armorposer.gui.poses.search"), width / 2 + 6, w.search.dim.y - 11, WHITE);
    }
}
