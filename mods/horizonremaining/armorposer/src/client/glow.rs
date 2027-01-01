//! `client/gui/ArmorGlowScreen`: the stands around the player, to light up, pose or group.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use cloth::gfx::{Cx, Dim, Gfx, KeyEvent, MouseEvent, colored, styled};
use cloth::widgets::{EditBox, Slider};
use mod_api::Text;

use crate::client::list::{self, List, Row};
use crate::client::send;
use crate::client::stand::{StandScreen, nearby};
use crate::client::state::{self, ClientStand, groups};
use crate::client::widgets::{Btn, WHITE, tr};
use crate::nbt;

struct Entry {
    stand: ClientStand,
    locked: bool,
}

pub enum Nav {
    Stay,
    Back,
    /// Another stand screen: this stand, editing this group.
    Pose { stand: ClientStand, group: String },
}

struct GroupWidgets {
    field: EditBox,
    pose: Btn,
    pose_custom: Btn,
    remove: Btn,
    clear: Btn,
    add: Btn,
    /// "Group: N", 0 to 7.
    cycle: Btn,
    chosen: usize,
    remove_chosen: Btn,
    clear_chosen: Btn,
    add_chosen: Btn,
}

struct ListWidgets {
    modify: Btn,
    range: Slider,
}

struct Widgets {
    cancel: Btn,
    locate: Btn,
    lists: [List; 2],
    groups: Option<GroupWidgets>,
    plain: Option<ListWidgets>,
}

pub struct GlowScreen {
    group_mode: bool,
    /// The visible and the invisible stands, nearest first.
    stands: [Vec<ClientStand>; 2],
    entries: [Vec<Entry>; 2],
    selected: Option<ClientStand>,
    range: f64,
    widgets: Option<Widgets>,
    size: (i32, i32),
    pruned: Instant,
}

fn distance(cx: &Cx, stand: &ClientStand) -> f64 {
    let Some(at) = cx.host.local_player().and_then(|p| p.entity().position(cx.host)) else { return 0.0 };
    (0..3).map(|i| (stand.position[i] - at[i]) * (stand.position[i] - at[i])).sum()
}

fn group_name(chosen: usize) -> String {
    format!("group {}", chosen + 1)
}

impl GroupWidgets {
    fn choose(&mut self, chosen: usize) {
        self.chosen = chosen;
        let number = (chosen + 1).to_string();
        self.cycle.label = Text::literal(format!("Group: {number}"));
        self.cycle.tooltip =
            Some(Text::translate("armorposer.gui.tooltip.selected_group", vec![Text::literal(number)]));
        let tip = |key: &str| {
            Text::translate(format!("armorposer.gui.tooltip.{key}"), vec![Text::literal(group_name(chosen))])
        };
        self.remove_chosen.tooltip = Some(tip("remove_group_2"));
        self.clear_chosen.tooltip = Some(tip("clear_group_2"));
        self.add_chosen.tooltip = Some(tip("add_group_2"));
    }

    /// `getGroup`.
    fn custom(&self) -> String {
        self.field.value().trim().to_lowercase()
    }
}

fn add(cx: &Cx, group: &str, stand: &ClientStand) {
    groups::add(group, stand.uuid);
    send::groups(cx.host, stand.uuid);
}

fn remove(cx: &Cx, group: &str, stand: &ClientStand) {
    groups::remove(group, stand.uuid);
    send::groups(cx.host, stand.uuid);
}

fn clear(cx: &Cx, group: &str) {
    for stand in groups::take(group) {
        if state::stand_by_uuid(stand).is_some() {
            send::groups(cx.host, stand);
        }
    }
}

impl GlowScreen {
    pub fn new(cx: &Cx, group_mode: bool) -> Self {
        let player = cx.host.local_player().and_then(|p| p.entity().position(cx.host));
        let mut around = nearby(player, 30.0);
        around.sort_by(|a, b| distance(cx, a).total_cmp(&distance(cx, b)));
        let (invisible, visible) = around.into_iter().partition(|s| s.invisible);
        GlowScreen {
            group_mode,
            stands: [visible, invisible],
            entries: Default::default(),
            selected: None,
            range: 30.0,
            widgets: None,
            size: (0, 0),
            pruned: Instant::now(),
        }
    }

    fn refresh(&mut self, cx: &Cx) {
        let range = self.range;
        for i in 0..2 {
            self.entries[i] = self.stands[i]
                .iter()
                .map(|s| state::stand(s.id).unwrap_or_else(|| s.clone()))
                .filter(|s| distance(cx, s) <= range * range)
                .map(|stand| Entry { locked: state::locked(stand.id), stand })
                .collect();
        }
        if let Some(w) = &mut self.widgets {
            for i in 0..2 {
                w.lists[i].refreshed(self.entries[i].len());
            }
        }
    }

    fn init(&mut self, cx: &Cx, width: i32, height: i32, parent_group: &str) {
        self.size = (width, height);
        let center = width / 2;
        let list_width = width / 4 + 20;
        let close_width = (width - list_width - 18).min(160);
        let left = center - close_width / 2 + 6;
        let half = close_width / 2 - 1;
        let mut y = height - 26;
        let cancel = Btn::new(left, y, close_width, 20, tr("gui.cancel"));
        y -= 24;
        let lists = [
            List::new(0, list_width, height, list_width),
            List::new(width - list_width, list_width, height, list_width),
        ];
        let symbol = |x: i32, y: i32, text: &str| Btn::new(x, y, 16, 16, Text::literal(text));
        let (locate, groups, plain);
        if self.group_mode {
            locate = Btn::new(left, y - 24, close_width, 20, tr("armorposer.gui.armor_list.locate"));
            let old = self.widgets.as_ref().and_then(|w| w.groups.as_ref());
            let mut field = EditBox::new("", 94, 20);
            field.dim = Dim::new(center - 46, 18, 94, 20);
            field.max_length = 16;
            field.lowercase = true;
            field.text_color = WHITE;
            field.set_value(&old.map_or_else(
                || if parent_group.trim().is_empty() { String::new() } else { parent_group.to_owned() },
                |g| g.field.value(),
            ));
            let mut widgets = GroupWidgets {
                field,
                pose: Btn::new(center - half + 5, y, half, 20, tr("armorposer.gui.armor_list.pose_group")),
                pose_custom: Btn::new(left + half + 2, y, half, 20, tr("armorposer.gui.armor_list.pose_group_2")),
                remove: symbol(center - 64, 20, "\u{2796}").tip(tr("armorposer.gui.tooltip.remove_group")),
                clear: symbol(center - 82, 20, "\u{1F9F9}").tip(tr("armorposer.gui.tooltip.clear_group")),
                add: symbol(center + 50, 20, "\u{2795}").tip(tr("armorposer.gui.tooltip.add_group")),
                cycle: Btn::new(center - 46, 40, 94, 20, Text::literal("")),
                chosen: 0,
                remove_chosen: symbol(center - 64, 42, "\u{2796}"),
                clear_chosen: symbol(center - 82, 42, "\u{1F9F9}"),
                add_chosen: symbol(center + 50, 42, "\u{2795}"),
            };
            widgets.choose(old.map_or(0, |g| g.chosen));
            (groups, plain) = (Some(widgets), None);
        } else {
            locate = Btn::new(left, y, half, 20, tr("armorposer.gui.armor_list.locate"));
            let modify = Btn::new(left + half + 2, y, half, 20, tr("armorposer.gui.armor_list.modify"));
            // 1 to 30 blocks, 30 to start with.
            let mut range = Slider::new((self.range - 1.0) / 29.0);
            range.dim = cloth::gfx::Dim::new(center - 50, 18, 100, 20);
            (groups, plain) = (None, Some(ListWidgets { modify, range }));
        }
        self.widgets = Some(Widgets { cancel, locate, lists, groups, plain });
        self.refresh(cx);
        self.update_buttons();
    }

    /// `updateCache`, and in group mode `tick`.
    fn update_buttons(&mut self) {
        let selected = self.selected.is_some();
        let Some(w) = &mut self.widgets else { return };
        w.locate.button.active = selected;
        if let Some(plain) = &mut w.plain {
            plain.modify.button.active = selected;
        }
        if let Some(g) = &mut w.groups {
            let custom = g.custom();
            let typed = !g.field.value().trim().is_empty();
            g.add.button.active = selected && typed;
            g.remove.button.active = selected && typed;
            g.clear.button.active = typed;
            g.add_chosen.button.active = selected;
            g.remove_chosen.button.active = selected;
            g.pose.button.active = !groups::is_empty(&group_name(g.chosen));
            g.pose_custom.button.active = !custom.is_empty() && !groups::is_empty(&custom);
        }
    }

    fn locate(&self, cx: &Cx) {
        let Some(selected) = &self.selected else { return };
        let stand = state::stand(selected.id).unwrap_or_else(|| selected.clone());
        state::start_glowing(stand.uuid);
        let Some(player) = cx.host.local_player().and_then(|p| p.entity().position(cx.host)) else { return };
        // `lookAt(EYES, position + scale)`.
        let [x, y, z] = stand.position;
        let (dx, dy, dz) = (x - player[0], y + f64::from(stand.scale) - (player[1] + 1.62), z - player[2]);
        let yaw = dz.atan2(dx).to_degrees() as f32 - 90.0;
        let pitch = -dy.atan2(dx.hypot(dz)).to_degrees() as f32;
        state::look(yaw, pitch);
    }

    pub fn mouse_clicked(&mut self, cx: &Cx, e: &MouseEvent, parent: &mut StandScreen) -> Nav {
        let Some(w) = &mut self.widgets else { return Nav::Stay };
        if w.cancel.clicked(cx, e) {
            return Nav::Back;
        }
        for i in 0..2 {
            let list = &mut w.lists[i];
            if !list.is_over(e.x, e.y) {
                continue;
            }
            if let Some(index) = list.mouse_clicked(self.entries[i].len(), e) {
                list.selected = Some(index);
                if let Some(entry) = self.entries[i].get(index) {
                    state::start_glowing(entry.stand.uuid);
                    self.selected = Some(entry.stand.clone());
                }
                cx.play_down_sound();
                self.update_buttons();
                return Nav::Stay;
            }
        }
        if w.locate.clicked(cx, e) {
            self.locate(cx);
        } else if let Some(plain) = &mut w.plain {
            if plain.modify.clicked(cx, e) {
                if let Some(stand) = self.selected.clone() {
                    return Nav::Pose { stand, group: String::new() };
                }
            } else {
                let before = plain.range.value;
                if plain.range.mouse_clicked(cx, e) {
                    self.snap_range(cx, before);
                }
            }
        } else if let Some(g) = &mut w.groups {
            let in_field = g.field.mouse_clicked(cx, e);
            if !in_field {
                g.field.set_focused(cx, false);
            }
            let custom = g.custom();
            let chosen = group_name(g.chosen);
            if g.pose.clicked(cx, e) {
                let stand = parent.stand();
                return Nav::Pose { stand, group: chosen };
            }
            if g.pose_custom.clicked(cx, e) {
                if !custom.is_empty() {
                    let stand = parent.stand();
                    return Nav::Pose { stand, group: custom };
                }
            } else if g.remove.clicked(cx, e) {
                if let Some(stand) = &self.selected {
                    remove(cx, &custom, stand);
                }
            } else if g.clear.clicked(cx, e) {
                clear(cx, &custom);
            } else if g.add.clicked(cx, e) {
                if let Some(stand) = &self.selected {
                    add(cx, &custom, stand);
                }
            } else if g.cycle.clicked(cx, e) {
                let step = if cx.has_shift_down() { 7 } else { 1 };
                g.choose((g.chosen + step) % 8);
            } else if g.remove_chosen.clicked(cx, e) {
                if let Some(stand) = &self.selected {
                    remove(cx, &chosen, stand);
                }
            } else if g.clear_chosen.clicked(cx, e) {
                clear(cx, &chosen);
            } else if g.add_chosen.clicked(cx, e)
                && let Some(stand) = &self.selected
            {
                add(cx, &chosen, stand);
            }
        }
        self.update_buttons();
        Nav::Stay
    }

    /// `snapToNearest`: whole blocks; a changed value refilters the lists.
    fn snap_range(&mut self, cx: &Cx, before: f64) {
        let Some(plain) = self.widgets.as_mut().and_then(|w| w.plain.as_mut()) else { return };
        let range = (plain.range.value * 29.0 + 1.0).round();
        plain.range.value = (range - 1.0) / 29.0;
        if (before - plain.range.value).abs() > 1.0e-5 {
            self.range = range;
            self.refresh(cx);
        }
    }

    pub fn mouse_released(&mut self) {
        let Some(w) = &mut self.widgets else { return };
        w.lists.iter_mut().for_each(List::mouse_released);
        if let Some(plain) = &mut w.plain {
            plain.range.mouse_released();
        }
    }

    pub fn mouse_dragged(&mut self, cx: &Cx, e: &MouseEvent, drag_y: f64) {
        let Some(w) = &mut self.widgets else { return };
        for (i, list) in w.lists.iter_mut().enumerate() {
            list.mouse_dragged(self.entries[i].len(), e, drag_y);
        }
        if let Some(g) = &mut w.groups {
            g.field.mouse_dragged(cx, e);
        }
        if let Some(plain) = &mut w.plain {
            let before = plain.range.value;
            if plain.range.mouse_dragged(e) {
                self.snap_range(cx, before);
            }
        }
    }

    pub fn mouse_scrolled(&mut self, x: f64, y: f64, amount: f64) {
        let Some(w) = &mut self.widgets else { return };
        // `CycleButton.mouseScrolled`: up goes back.
        if let Some(g) = &mut w.groups
            && g.cycle.button.dim.contains(x, y)
        {
            if amount != 0.0 {
                let step = if amount > 0.0 { 7 } else { 1 };
                g.choose((g.chosen + step) % 8);
                self.update_buttons();
            }
            return;
        }
        for (i, list) in w.lists.iter_mut().enumerate() {
            if list.mouse_scrolled(self.entries[i].len(), x, y, amount) {
                return;
            }
        }
    }

    pub fn key_pressed(&mut self, cx: &Cx, e: &KeyEvent) -> Nav {
        if let Some(w) = &mut self.widgets {
            if let Some(g) = &mut w.groups
                && g.field.key_pressed(cx, e)
            {
                self.update_buttons();
                return Nav::Stay;
            }
            if let Some(plain) = &mut w.plain
                && matches!(e.name(), "left" | "right")
                && plain.range.focused
            {
                let before = plain.range.value;
                let step = if e.name() == "left" { -1.0 } else { 1.0 };
                plain.range.value = (plain.range.value + step / 29.0).clamp(0.0, 1.0);
                self.snap_range(cx, before);
                return Nav::Stay;
            }
        }
        if e.name() == "escape" { Nav::Back } else { Nav::Stay }
    }

    pub fn char_typed(&mut self, cx: &Cx, c: char) {
        if let Some(g) = self.widgets.as_mut().and_then(|w| w.groups.as_mut()) {
            // The field's formatter shows lower case, which is also how the group is named.
            g.field.char_typed(cx, c);
        }
        self.update_buttons();
    }

    /// The entry's text: the stand's block, its plate and lock, and its groups.
    fn label(&self, entry: &Entry, custom: &str) -> Text {
        let [x, y, z] = entry.stand.block_pos();
        let mut text = Text::literal(format!("{x}, {y}, {z}"));
        if !entry.stand.no_base_plate {
            text = styled(text, |s| s.underlined = Some(true));
        }
        if entry.locked {
            text = styled(text.append(Text::literal(" \u{1F512}")), |s| s.bold = Some(true));
        }
        if self.group_mode {
            let dot = |color: &str| Text::literal(" ").append(colored(Text::literal("\u{25CF}"), color));
            for (name, color) in groups::DEFAULT {
                if groups::contains(name, entry.stand.uuid) {
                    text = text.append(dot(color));
                }
            }
            if !custom.is_empty() && groups::contains(custom, entry.stand.uuid) {
                text = text.append(dot("white"));
            }
        }
        text
    }

    pub fn render(&mut self, g: &mut Gfx, hovered: &mut Option<Text>, parent_group: &str) {
        let (width, height) = (g.cx.width, g.cx.height);
        if self.widgets.is_none() || self.size != (width, height) {
            self.init(g.cx, width, height, parent_group);
        }
        // `tick`, every 20 ticks in group mode.
        if self.group_mode && self.pruned.elapsed() >= Duration::from_secs(1) {
            self.pruned = Instant::now();
            let player = g.cx.host.local_player().and_then(|p| p.entity().position(g.cx.host));
            let valid: HashSet<u128> = nearby(player, self.range).iter().map(|s| s.uuid).collect();
            groups::prune(&valid);
        }
        self.update_buttons();
        let custom = self.widgets.as_ref().and_then(|w| w.groups.as_ref()).map(GroupWidgets::custom).unwrap_or_default();
        let labels: [Vec<Text>; 2] =
            std::array::from_fn(|i| self.entries[i].iter().map(|e| self.label(e, &custom)).collect());
        let mut tips: Option<Vec<Text>> = None;
        let title = if self.group_mode { "armorposer.gui.armor_list.group_mode" } else { "armorposer.gui.armor_list.list" };
        let range = self.range;
        let Some(w) = &mut self.widgets else { return };
        w.cancel.render(g, hovered);
        let titles = [tr("armorposer.gui.armor_list.list"), tr("armorposer.gui.armor_list.list2")];
        for (i, list) in w.lists.iter_mut().enumerate() {
            let entries = &self.entries[i];
            let selected = list.selected;
            let shape = List::new(list.x, list.width, list.height, list.bar_x);
            let over = list.entry_at(entries.len(), g.mouse_x as f64, g.mouse_y as f64);
            list.render(g, &titles[i], entries.len(), |g, row: Row| {
                let entry = &entries[row.index];
                shape.entry_name(g, &labels[i][row.index], row);
                if over == Some(row.index) {
                    let mut lines = vec![Text::translate(
                        "armorposer.gui.armor_list.stats",
                        vec![Text::literal(nbt::java_float(entry.stand.scale))],
                    )];
                    for name in groups::of(entry.stand.uuid) {
                        let color = groups::color(&name);
                        lines.push(colored(Text::literal(name), color));
                    }
                    tips = Some(lines);
                }
                if !entry.stand.invisible && selected == Some(row.index) {
                    let tag = state::stand(entry.stand.id).unwrap_or_else(|| entry.stand.clone()).save();
                    list::preview(g, &tag, row.x + 16, row.y + 28);
                }
            });
        }
        w.locate.render(g, hovered);
        if let Some(plain) = &w.plain {
            plain.modify.render(g, hovered);
            let message = tr("armorposer.gui.label.range").append(Text::literal(format!(" : {range:.1}")));
            plain.range.render(g, &message);
            if g.mouse_over(plain.range.dim) {
                *hovered = Some(tr("armorposer.gui.tooltip.range"));
            }
        }
        if let Some(gw) = &mut w.groups {
            gw.pose.render(g, hovered);
            gw.pose_custom.render(g, hovered);
            let empty = gw.field.value().is_empty() && !gw.field.is_focused();
            gw.field.render(g, None);
            if empty {
                let d = gw.field.dim;
                g.text(&colored(Text::literal("  Custom Group "), "gray"), d.x + 4, d.y + (d.height - 8) / 2, WHITE);
            }
            for button in [&gw.remove, &gw.clear, &gw.add, &gw.cycle, &gw.remove_chosen, &gw.clear_chosen, &gw.add_chosen] {
                button.render(g, hovered);
            }
        }
        g.centered_text(&tr(title), width / 2, 4, WHITE);
        if let Some(lines) = tips
            && hovered.is_none()
        {
            let at = [g.mouse_x as f32, g.mouse_y as f32];
            let _ = g.draw.gui_tooltip(&lines, at);
        }
    }
}
