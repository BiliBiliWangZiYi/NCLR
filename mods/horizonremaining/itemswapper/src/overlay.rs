//! `SwitchItemOverlay`, `overlay/logic/*` and `manager/shortcuts/*`.

use mod_api::{ClientHost, DrawContext, GuiDraw, Text};

use std::sync::Arc;

use crate::colors::{self, Color, Palette};
use crate::geometry::{self, Area, Selection, Slot};
use crate::groups::{Entry, Manager, Page};
use crate::items::{self, Avail};
use crate::net::{self, RemoteItem, Writer};
use crate::{config, render, ui::Shared};

#[derive(Clone, Debug)]
pub enum Shortcut {
    ClearSlot,
    LastItem { item: String, page: Page },
    Restock,
    OpenInventory,
    Back,
    Link { next: String, name: Option<String>, icon: Option<String> },
    /// `BlockColorShortcut`: the held block's colour, or one of its four side colours.
    Paint,
    Shade { color: Color, base: Color, offset: usize, item: String },
}

fn held_color(host: &dyn ClientHost) -> Option<Color> {
    let held = items::id_of(host, items::main_hand(host).map(|s| s.item()));
    colors::get(host).of_item(&held)
}

/// `manager.Icon`.
enum Icon {
    Item { id: String, name: Option<Text> },
    Link { id: String, name: Option<Text>, next: String },
    Texture { texture: &'static str, name: Text },
}

fn key(text: &str) -> Text {
    Text::translate(text, Vec::new())
}

impl Shortcut {
    fn icon(&self, groups: &Manager) -> Icon {
        let item = |id: &str, name: &str| Icon::Item { id: id.to_owned(), name: Some(key(name)) };
        match self {
            Self::ClearSlot => Icon::Texture { texture: "clear_slot", name: key("text.itemswapper.clearSlot") },
            Self::LastItem { item: last, .. } => item(last, "text.itemswapper.lastItem"),
            Self::Restock => item("minecraft:shulker_box", "text.itemswapper.restockAll"),
            Self::OpenInventory => item("minecraft:chest", "text.itemswapper.openInventory"),
            Self::Back => Icon::Texture { texture: "back", name: key("text.itemswapper.back") },
            Self::Paint => Icon::Texture { texture: "paint_brush", name: key("text.itemswapper.openPalette") },
            Self::Shade { offset, item: nearest, .. } => {
                item(nearest, &format!("text.itemswapper.openPalette.{offset}"))
            }
            Self::Link { next, name, icon } => {
                let (display, own, first) = match groups.page(next) {
                    Page::Group(g) => {
                        let group = &groups.groups[g];
                        (&group.name, &group.icon, group.items.first().map(|e| e.item.clone()))
                    }
                    Page::List(l) => {
                        let list = &groups.lists[l];
                        (&list.name, &list.icon, list.items.first().cloned())
                    }
                    _ => return Icon::Item { id: crate::groups::AIR.to_owned(), name: Some(Text::literal("")) },
                };
                let id = [icon.as_ref(), own.as_ref()]
                    .into_iter()
                    .flatten()
                    .find(|i| *i != crate::groups::AIR)
                    .cloned()
                    .or(first)
                    .unwrap_or_default();
                let name = name.as_ref().or(display.as_ref()).map(|n| key(n));
                Icon::Link { id, name, next: next.clone() }
            }
        }
    }

    fn hover_text(&self) -> Option<Text> {
        Some(key(match self {
            Self::ClearSlot => "text.itemswapper.clearSlot.tooltip",
            Self::LastItem { .. } => "text.itemswapper.lastItem.tooltip",
            Self::Restock => "text.itemswapper.restockAll.tooltip",
            Self::OpenInventory => "text.itemswapper.openInventory.tooltip",
            Self::Back => "text.itemswapper.back.tooltip",
            Self::Link { .. } => return None,
            Self::Paint | Self::Shade { .. } => "text.itemswapper.openPalette.tooltip",
        }))
    }

    fn selector(&self) -> String {
        match self {
            Self::ClearSlot => "clearSlot".to_owned(),
            Self::LastItem { .. } => "lastItem".to_owned(),
            Self::Restock => "restock".to_owned(),
            Self::OpenInventory => "openInventory".to_owned(),
            Self::Back => "back".to_owned(),
            Self::Link { next, .. } => format!("link|{next}"),
            Self::Paint | Self::Shade { .. } => "lastItem".to_owned(),
        }
    }

    fn visible(&self, host: &dyn ClientHost, groups: &Manager, pages: &[Page]) -> bool {
        match self {
            Self::ClearSlot => items::main_hand(host).is_some() && !items::is_creative(host),
            Self::LastItem { .. } | Self::Restock => !items::is_creative(host),
            Self::OpenInventory => pages.last() != Some(&Page::Inventory),
            // One entry is the current page.
            Self::Back => pages.len() > 1,
            Self::Link { next, .. } => groups.visible(&groups.page(next)),
            Self::Paint | Self::Shade { .. } => held_color(host).is_some(),
        }
    }
}

pub enum Kind {
    Palette { group: usize, available: Vec<Vec<Avail>> },
    Shortcuts { parent: Option<String>, list: Vec<Shortcut> },
    Inventory,
    Hotbar,
    List { list: usize, entries: Vec<Option<Avail>> },
    Container { items: Vec<RemoteItem> },
    Blocks { items: Vec<String> },
}

pub struct Widget {
    pub area: Area,
    pub slots: Vec<Slot>,
    pub kind: Kind,
}

impl Widget {
    fn selector(&self, groups: &Manager, slot: usize) -> Option<String> {
        let id = self.slots[slot].id;
        match &self.kind {
            Kind::Palette { group, .. } => groups.groups[*group].items.get(id).map(|e| format!("item|{}", e.item)),
            Kind::Shortcuts { list, .. } => list.get(id).map(Shortcut::selector),
            _ => None,
        }
    }
}

/// What the player holds in `Kind::Inventory` / `Kind::Hotbar` slot `id`.
fn own_slot(host: &dyn ClientHost, hotbar: bool, id: usize) -> Option<Avail> {
    let index = if hotbar { id } else { id + 9 };
    items::inventory(host).get(index).cloned().flatten().map(|s| Avail::local(index, Some(s)))
}

/// `ListContentWidget.refreshList`.
fn list_entries(host: &dyn ClientHost, shared: &Shared, list: usize) -> Vec<Option<Avail>> {
    let list = &shared.groups.lists[list];
    let found = |id: &str| items::find(host, &shared.session.received, items::key(host, id), false);
    let mut entries: Vec<Option<Avail>> = Vec::new();
    if list.palette_list {
        // Every item has its own place, empty when the player has no plain one.
        for id in &list.items {
            let plain = items::default_stack(host, id);
            entries.push(found(id).into_iter().next().filter(|a| items::same(&a.stack, &plain)));
        }
    }
    for id in &list.items {
        for slot in found(id) {
            if !entries.iter().flatten().any(|have| have.same_slot(&slot)) {
                entries.push(Some(slot));
            }
        }
    }
    entries
}

fn palette_available(host: &dyn ClientHost, shared: &Shared, group: usize) -> Vec<Vec<Avail>> {
    shared.groups.groups[group]
        .items
        .iter()
        .map(|e| items::find(host, &shared.session.received, items::key(host, &e.item), false))
        .collect()
}

fn request_availability(host: &dyn ClientHost, ids: &[String]) {
    net::send(host, net::REQUEST_AVAILABILITY, net::listing(Writer::default(), ids));
}

/// What a click asks of the rest of the mod.
pub enum Then {
    /// Stay open (unless the key was released).
    Stay,
    /// Close: the choice is made.
    Close,
}

#[derive(Default)]
pub struct Switch {
    pub widgets: Vec<Widget>,
    pub selection: Selection,
    pub pages: Vec<Page>,
    pub force_available: bool,
    container_request: i32,
    pending_container: Option<String>,
    hide_clear: bool,
}

impl Switch {
    pub fn new(host: &dyn ClientHost) -> Self {
        Self { force_available: items::is_creative(host) && config::general().creative_cheat_mode, ..Self::default() }
    }

    fn begin(&mut self, page: Page) {
        self.widgets.clear();
        self.selection.reset();
        self.pages.push(page);
    }

    fn add(&mut self, widget: Widget) {
        self.selection.add(&widget.area);
        self.widgets.push(widget);
    }

    fn shortcuts(&self, shared: &Shared) -> Vec<Shortcut> {
        let c = config::general();
        let session = &shared.session;
        let mut list = Vec::new();
        if !self.hide_clear {
            list.push(Shortcut::ClearSlot);
        }
        if let (Some(item), Some(page)) = (&session.last_item, &session.last_page) {
            list.push(Shortcut::LastItem { item: item.clone(), page: page.clone() });
        }
        if c.experimental_auto_palette {
            list.push(Shortcut::Paint);
        }
        if session.enable_refill && !c.disable_shulkers {
            list.push(Shortcut::Restock);
        }
        if c.show_open_inventory_button {
            list.push(Shortcut::OpenInventory);
        }
        list.push(Shortcut::Back);
        list.push(Shortcut::Link {
            next: "itemswapper:v2/main".to_owned(),
            name: Some("text.itemswapper.overview".to_owned()),
            icon: None,
        });
        list
    }

    fn add_shortcuts(
        &mut self,
        host: &dyn ClientHost,
        shared: &Shared,
        parent: Option<String>,
        list: Vec<Shortcut>,
        x: i32,
        y: i32,
    ) {
        let list: Vec<Shortcut> = list.into_iter().filter(|s| s.visible(host, &shared.groups, &self.pages)).collect();
        let mut area = Area::at(x, y);
        let mut slots = Vec::new();
        geometry::grid(&mut area, &mut slots, 1, list.len() as i32, false, None);
        self.add(Widget { area, slots, kind: Kind::Shortcuts { parent, list } });
    }

    /// The main widget and the two shortcut columns of a palette or a list.
    fn with_links(
        &mut self,
        host: &dyn ClientHost,
        shared: &Shared,
        main: Widget,
        id: &str,
        links: &[crate::groups::Link],
    ) {
        let reach = main.area.mouse[0] + geometry::SLOT_SIZE;
        self.add(main);
        let fixed = self.shortcuts(shared);
        self.add_shortcuts(host, shared, Some(id.to_owned()), fixed, reach, 1);
        let own = links
            .iter()
            .map(|l| Shortcut::Link { next: l.target.clone(), name: l.name.clone(), icon: l.icon.clone() })
            .collect();
        self.add_shortcuts(host, shared, Some(id.to_owned()), own, -reach, 1);
    }

    pub fn open_group(&mut self, host: &dyn ClientHost, shared: &Shared, group: usize) {
        self.pending_container = None;
        self.begin(Page::Group(group));
        let data = &shared.groups.groups[group];
        let mut area = Area::at(0, 0);
        let mut slots = Vec::new();
        geometry::dynamic(&mut area, &mut slots, data.items.len());
        let ids: Vec<String> = data.items.iter().map(|e| e.item.clone()).collect();
        request_availability(host, &ids);
        let available = palette_available(host, shared, group);
        let main = Widget { area, slots, kind: Kind::Palette { group, available } };
        self.with_links(host, shared, main, &data.id, &data.shortcuts);
    }

    pub fn open_list(&mut self, host: &dyn ClientHost, shared: &Shared, list: usize) {
        self.pending_container = None;
        self.begin(Page::List(list));
        let data = &shared.groups.lists[list];
        let entries = list_entries(host, shared, list);
        request_availability(host, &data.items);
        let mut area = Area::at(0, 0);
        let mut slots = Vec::new();
        geometry::dynamic(&mut area, &mut slots, entries.len());
        let main = Widget { area, slots, kind: Kind::List { list, entries } };
        self.with_links(host, shared, main, &data.id, &data.shortcuts);
    }

    pub fn open_inventory(&mut self, host: &dyn ClientHost, shared: &Shared) {
        self.pending_container = None;
        self.begin(Page::Inventory);
        let mut area = Area::at(0, 0);
        let mut slots = Vec::new();
        geometry::grid(&mut area, &mut slots, 9, 3, false, Some("inventory"));
        area.texture_size = [168, 60];
        let reach = area.mouse[0] + geometry::SLOT_SIZE;
        let below = area.mouse[1] + geometry::SLOT_SIZE;
        self.add(Widget { area, slots, kind: Kind::Inventory });
        if config::general().show_hotbar {
            let mut area = Area::at(0, below);
            let mut slots = Vec::new();
            geometry::grid(&mut area, &mut slots, 9, 1, false, Some("hotbar"));
            area.texture_size = [168, 24];
            self.add(Widget { area, slots, kind: Kind::Hotbar });
        }
        let fixed = self.shortcuts(shared);
        self.add_shortcuts(host, shared, None, fixed, reach, 0);
    }

    /// `openTexturePallete`.
    fn open_palette_by_color(&mut self, host: &dyn ClientHost, shared: &Shared, palette: Arc<Palette>) {
        self.pending_container = None;
        let (color, base) = (palette.color, palette.base);
        self.begin(Page::Texture(palette));
        let fixed = self.shortcuts(shared);
        let known = colors::get(host);
        let shades = (0..4)
            .map(|offset| {
                let color = colors::tetrad(base, offset);
                let item = known.nearest(color).into_iter().next().unwrap_or_default();
                Shortcut::Shade { color, base, offset, item }
            })
            .collect();
        let mut area = Area::at(0, 0);
        let mut slots = Vec::new();
        geometry::grid(&mut area, &mut slots, 9, 3, false, Some("inventory"));
        area.texture_size = [168, 60];
        let reach = area.mouse[0] + geometry::SLOT_SIZE;
        let items = known.nearest(color).into_iter().take(slots.len()).collect();
        self.add(Widget { area, slots, kind: Kind::Blocks { items } });
        self.add_shortcuts(host, shared, None, fixed, reach, 0);
        self.add_shortcuts(host, shared, None, shades, -reach, 1);
    }

    fn open_container(&mut self, host: &dyn ClientHost, shared: &Shared, mut content: Vec<RemoteItem>) {
        let Some(slot) = content.first().map(|r| r.slot) else { return };
        self.begin(Page::Container(slot));
        content.sort_by_key(|r| r.id);
        let rows = ((content.len() as i32 + 8) / 9).max(1);
        let mut area = Area::at(0, 0);
        let mut slots = Vec::new();
        geometry::grid(&mut area, &mut slots, 9, rows, false, Some("inventory"));
        if rows == 3 {
            area.texture_size = [168, 60];
        }
        let reach = area.mouse[0] + geometry::SLOT_SIZE;
        self.add(Widget { area, slots, kind: Kind::Container { items: content } });
        let fixed = self.shortcuts(shared);
        self.add_shortcuts(host, shared, None, fixed, reach, 0);
    }

    /// `openPage`: false for no page, or the one already open.
    pub fn open_page(&mut self, host: &dyn ClientHost, shared: &Shared, page: Page) -> bool {
        if page == Page::None || self.pages.last() == Some(&page) {
            return false;
        }
        self.pending_container = None;
        match page {
            Page::Group(g) => self.open_group(host, shared, g),
            Page::List(l) => self.open_list(host, shared, l),
            Page::Inventory => self.open_inventory(host, shared),
            Page::Texture(palette) => self.open_palette_by_color(host, shared, palette),
            Page::Container(slot) => self.reopen_container(host, shared, slot),
            Page::None => return false,
        }
        true
    }

    /// `selectIcon`: the cursor keeps its place on the same icon of the new page.
    pub fn select_icon(&mut self, groups: &Manager, selector: &str, offset: [i32; 2]) -> bool {
        for widget in &self.widgets {
            for (i, slot) in widget.slots.iter().enumerate() {
                if widget.selector(groups, i).as_deref() == Some(selector) {
                    self.selection.teleport(&widget.area, slot, offset);
                    return true;
                }
            }
        }
        false
    }

    fn request_container(&mut self, host: &dyn ClientHost, shared: &Shared, item: &str, slot: i32) -> bool {
        // Without server support no reply comes: open the palette instead of waiting.
        if config::general().disable_shulkers || !shared.session.enable_shulkers {
            let next = shared.groups.next_page(None, &Entry::new(item));
            return self.open_page(host, shared, next);
        }
        self.pending_container = Some(item.to_owned());
        self.container_request += 1;
        net::send(host, net::REQUEST_CONTAINER, Writer::default().int(self.container_request).int(slot));
        true
    }

    fn reopen_container(&mut self, host: &dyn ClientHost, shared: &Shared, slot: i32) {
        let stack = usize::try_from(slot).ok().and_then(|s| items::inventory(host).get(s).cloned().flatten());
        let opened = stack.is_some_and(|s| {
            let id = items::id_of(host, Some(s.item()));
            self.request_container(host, shared, &id, slot)
        });
        if !opened {
            self.open_inventory(host, shared);
        }
    }

    /// `handleContainerContent`.
    pub fn container_content(
        &mut self,
        host: &dyn ClientHost,
        shared: &Shared,
        request: i32,
        container: bool,
        content: Vec<RemoteItem>,
    ) {
        if request != self.container_request {
            return;
        }
        let Some(item) = self.pending_container.take() else { return };
        if container && !content.is_empty() {
            self.open_container(host, shared, content);
            return;
        }
        let next = shared.groups.next_page(None, &Entry::new(&item));
        self.open_page(host, shared, next);
    }

    /// `processRemoteUpdate`.
    pub fn remote_update(&mut self, host: &dyn ClientHost, shared: &Shared) {
        for widget in &mut self.widgets {
            match &mut widget.kind {
                Kind::Palette { group, available } => *available = palette_available(host, shared, *group),
                Kind::List { list, entries } => {
                    *entries = list_entries(host, shared, *list);
                    widget.slots.clear();
                    geometry::dynamic(&mut widget.area, &mut widget.slots, entries.len());
                }
                _ => {}
            }
        }
    }

    pub fn moved(&mut self, dx: f64, dy: f64) {
        self.selection.moved(dx, dy, self.widgets.iter().map(|w| (&w.area, w.slots.as_slice())));
    }

    fn selected(&self) -> Option<(usize, usize)> {
        self.selection.selected.filter(|(w, s)| self.widgets.get(*w).is_some_and(|w| *s < w.slots.len()))
    }

    fn offset(&self) -> [i32; 2] {
        [self.selection.offset[0] as i32, self.selection.offset[1] as i32]
    }

    pub fn secondary_click(&mut self, host: &mut dyn ClientHost, shared: &mut Shared) {
        let Some((w, s)) = self.selected() else { return };
        let id = self.widgets[w].slots[s].id;
        let offset = self.offset();
        match &self.widgets[w].kind {
            Kind::Palette { group, .. } => {
                let group = *group;
                let Some(entry) = shared.groups.groups[group].items.get(id).cloned() else { return };
                let next = shared.groups.next_page(Some(group), &entry);
                if self.open_page(host, shared, next) {
                    self.select_icon(&shared.groups, &format!("item|{}", entry.item), offset);
                }
            }
            Kind::Inventory | Kind::Hotbar => {
                let hotbar = matches!(self.widgets[w].kind, Kind::Hotbar);
                if let Some(found) = own_slot(host, hotbar, id) {
                    let item = items::id_of(host, items::item_of(&found.stack));
                    self.request_container(host, shared, &item, found.slot as i32);
                }
            }
            Kind::Shortcuts { list, .. } => {
                let Some(shortcut) = list.get(id).cloned() else { return };
                self.invoke(host, shared, &shortcut, true, offset);
            }
            Kind::Container { items: content } => {
                if let Some(stack) = content.get(id).and_then(|r| r.stack.as_ref()) {
                    let item = items::id_of(host, Some(stack.item()));
                    let next = shared.groups.next_page(None, &Entry::new(&item));
                    self.open_page(host, shared, next);
                }
            }
            Kind::List { .. } => {}
            Kind::Blocks { items: blocks } => {
                let color = blocks.get(id).and_then(|item| colors::get(host).of_item(item));
                if let Some(color) = color {
                    let page = Page::Texture(Arc::new(Palette { color, base: color }));
                    self.open_page(host, shared, page);
                }
            }
        }
    }

    pub fn primary_click(&mut self, host: &mut dyn ClientHost, shared: &mut Shared) -> Then {
        let Some((w, s)) = self.selected() else { return Then::Stay };
        let id = self.widgets[w].slots[s].id;
        let offset = self.offset();
        let page = self.pages.last().cloned().unwrap_or(Page::None);
        let selected = items::selected(host);
        match &self.widgets[w].kind {
            Kind::Palette { group, available } => {
                let group = *group;
                let available = available.get(id).cloned().unwrap_or_default();
                let Some(entry) = shared.groups.groups[group].items.get(id).cloned() else { return Then::Stay };
                if entry.act_as_link {
                    self.secondary_click(host, shared);
                    return Then::Stay;
                }
                if items::is_creative(host) && config::general().creative_cheat_mode {
                    if let Some(stack) = items::default_stack(host, &entry.item) {
                        items::creative_set(host, stack);
                    }
                    shared.remember(&entry.item, page);
                    shared.groups.set_last_picked(&entry.item, group);
                    return Then::Close;
                }
                if items::grab(host, &shared.groups, &shared.session.received, &entry.item, false) {
                    shared.remember(&entry.item, page);
                    shared.groups.set_last_picked(&entry.item, group);
                    return Then::Close;
                }
                if let Some(remote) = available.iter().find_map(|a| a.remote.clone()) {
                    switch_to(host, shared, &remote);
                    return Then::Close;
                }
                Then::Stay
            }
            Kind::Inventory | Kind::Hotbar => {
                let hotbar = matches!(self.widgets[w].kind, Kind::Hotbar);
                let Some(found) = own_slot(host, hotbar, id) else { return Then::Stay };
                let item = items::id_of(host, items::item_of(&found.stack));
                items::swap_with(host, found.slot);
                shared.remember(&item, page);
                Then::Close
            }
            Kind::Shortcuts { list, .. } => {
                let Some(shortcut) = list.get(id).cloned() else { return Then::Stay };
                if self.invoke(host, shared, &shortcut, false, offset) { Then::Stay } else { Then::Close }
            }
            Kind::List { list, entries } => {
                if id >= entries.len() {
                    return Then::Stay;
                }
                let list = &shared.groups.lists[*list];
                let plain = list.items.get(id).cloned();
                match &entries[id] {
                    Some(Avail { remote: Some(remote), .. }) => {
                        let remote = remote.clone();
                        switch_to(host, shared, &remote);
                        Then::Close
                    }
                    Some(found) if found.stack.is_some() => {
                        // `return itemManager.grabLocalItem(entry)`: a successful swap keeps the menu.
                        if items::grab_slot(host, &found.clone()) { Then::Stay } else { Then::Close }
                    }
                    _ => match plain {
                        Some(item) if items::is_creative(host) && config::general().creative_cheat_mode => {
                            // Put away a changed item in hand first, so that it isn't lost.
                            if let Some(held) = items::main_hand(host)
                                && !items::same(&Some(held.clone()), &Some(mod_api::ItemStack::of(held.item())))
                            {
                                items::grab(host, &shared.groups, &shared.session.received, crate::groups::AIR, true);
                            }
                            if let Some(stack) = items::default_stack(host, &item) {
                                items::creative_set(host, stack);
                            }
                            shared.remember(&item, page);
                            Then::Close
                        }
                        _ => Then::Stay,
                    },
                }
            }
            Kind::Blocks { items: blocks } => {
                let Some(item) = blocks.get(id).cloned() else { return Then::Stay };
                if item == crate::groups::AIR {
                    return Then::Stay;
                }
                if items::is_creative(host) && config::general().creative_cheat_mode {
                    if let Some(stack) = items::default_stack(host, &item) {
                        items::creative_set(host, stack);
                    }
                    shared.remember(&item, page);
                    return Then::Close;
                }
                if items::grab(host, &shared.groups, &shared.session.received, &item, false) {
                    shared.remember(&item, page);
                    return Then::Close;
                }
                Then::Stay
            }
            Kind::Container { items: content } => {
                if let Some(remote) = content.get(id) {
                    let remote = remote.clone();
                    let w = remote.write(host, Writer::default().int(selected as i32));
                    net::send(host, net::EXCHANGE_CONTAINER_SLOT, w);
                    if let Some(stack) = &remote.stack {
                        shared.session.last_item = Some(items::id_of(host, Some(stack.item())));
                    }
                    shared.session.last_page = Some(page);
                    Then::Close
                } else {
                    Then::Stay
                }
            }
        }
    }

    /// `Shortcut.invoke`: true keeps the menu open.
    fn invoke(
        &mut self,
        host: &mut dyn ClientHost,
        shared: &mut Shared,
        shortcut: &Shortcut,
        secondary: bool,
        offset: [i32; 2],
    ) -> bool {
        match shortcut {
            Shortcut::ClearSlot => {
                items::send_empty_slot(host, &shared.groups, items::selected(host));
                if secondary {
                    self.hide_clear = true;
                    if let Some(page) = self.pages.pop() {
                        self.open_page(host, shared, page);
                    }
                }
                true
            }
            Shortcut::LastItem { item, page } => {
                if secondary {
                    self.open_page(host, shared, page.clone());
                    true
                } else {
                    items::grab(host, &shared.groups, &shared.session.received, item, true);
                    false
                }
            }
            Shortcut::Restock => {
                items::restock(host);
                true
            }
            Shortcut::OpenInventory => {
                self.open_inventory(host, shared);
                true
            }
            Shortcut::Back => {
                self.pages.pop();
                if let Some(page) = self.pages.pop() {
                    self.open_page(host, shared, page);
                }
                self.select_icon(&shared.groups, "back", offset);
                true
            }
            Shortcut::Paint => match held_color(host) {
                Some(base) => {
                    let color = colors::tetrad(base, 0);
                    self.open_page(host, shared, Page::Texture(Arc::new(Palette { color, base })));
                    true
                }
                None => false,
            },
            Shortcut::Shade { color, base, .. } => {
                let palette = Palette { color: *color, base: *base };
                self.open_page(host, shared, Page::Texture(Arc::new(palette)));
                true
            }
            Shortcut::Link { next, .. } => {
                let page = shared.groups.page(next);
                if self.open_page(host, shared, page) {
                    self.select_icon(&shared.groups, &format!("link|{next}"), offset);
                }
                true
            }
        }
    }

    /// `onRender`: the widgets, the selected slot's name and tooltip, then the cursor.
    pub fn render(&self, host: &dyn ClientHost, draw: &mut dyn DrawContext, shared: &Shared) {
        let Some([width, height]) = crate::ui::gui_size(host) else { return };
        let origin = [width / 2, height / 2];
        let selected = self.selected();
        for (w, widget) in self.widgets.iter().enumerate() {
            let at = [origin[0] + widget.area.x, origin[1] + widget.area.y];
            let chosen = selected.filter(|(sw, _)| *sw == w).map(|(_, s)| s);
            render::background(draw, &widget.area, at[0], at[1]);
            for (s, slot) in widget.slots.iter().enumerate() {
                let [x, y] = [at[0] + slot.x, at[1] + slot.y];
                if widget.area.texture.is_none() {
                    render::paint(
                        draw,
                        &[GuiDraw::Sprite {
                            sprite: "hud/hotbar_offhand_left".into(),
                            x,
                            y,
                            w: 29,
                            h: 24,
                            region: None,
                            color: 0xFFFF_FFFF,
                            blend: mod_api::client::hud_layout::Blend::Textured,
                        }],
                    );
                }
                if chosen == Some(s) {
                    render::blit(draw, "selection", x - 1, y, [24, 24], [24, 24]);
                }
            }
            // The selected slot's item goes last, over its neighbours.
            let others = (0..widget.slots.len()).filter(|s| chosen != Some(*s));
            for s in others.chain(chosen) {
                let slot = widget.slots[s];
                self.render_slot(host, draw, shared, widget, slot.id, at[0] + slot.x, at[1] + slot.y);
            }
        }
        if let (Some((w, s)), Some(first)) = (selected, self.widgets.first()) {
            let id = self.widgets[w].slots[s].id;
            let offset = first.area.size[1];
            let max = first.area.texture_size[0] - 40;
            self.render_name(host, draw, shared, &self.widgets[w], id, offset, max);
            if config::general().show_tooltips
                && let Kind::Shortcuts { list, .. } = &self.widgets[w].kind
                && let Some(text) = list.get(id).and_then(Shortcut::hover_text)
            {
                let lines = host.text_split(&text, 170).unwrap_or_else(|_| vec![text.clone()]);
                let at = [
                    (self.selection.cursor[0] + f64::from(origin[0])) as i32,
                    (self.selection.cursor[1] + f64::from(origin[1])) as i32,
                ];
                let _ = draw.gui_tooltip(&lines, [at[0] as f32, at[1] as f32]);
            }
        }
        if config::general().show_cursor {
            let x = origin[0] + self.selection.cursor[0] as i32 - 12;
            let y = origin[1] + self.selection.cursor[1] as i32 - 12;
            render::blit(draw, "cursor", x, y, [24, 24], [24, 24]);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render_slot(
        &self,
        host: &dyn ClientHost,
        draw: &mut dyn DrawContext,
        shared: &Shared,
        widget: &Widget,
        id: usize,
        x: i32,
        y: i32,
    ) {
        let (x3, y4) = (x + 3, y + 4);
        let force = self.force_available;
        match &widget.kind {
            Kind::Palette { group, available } => {
                let Some(entry) = shared.groups.groups[*group].items.get(id) else { return };
                let plain = items::default_stack(host, &entry.item);
                if entry.act_as_link {
                    render::slot(host, draw, x3, y4, &plain, None, 1);
                } else if let Some(found) = available.get(id).and_then(|a| a.first())
                    && !force
                {
                    render::slot(host, draw, x3, y4, &found.stack, None, found.amount);
                } else {
                    render::slot(host, draw, x3, y4, &plain, (!force).then_some(render::RED), 1);
                }
            }
            Kind::Shortcuts { parent, list } => {
                let Some(shortcut) = list.get(id) else { return };
                match shortcut.icon(&shared.groups) {
                    Icon::Item { id, .. } => {
                        render::slot(host, draw, x3, y4, &items::default_stack(host, &id), None, 1)
                    }
                    Icon::Link { id, next, .. } => {
                        let here = parent.as_deref() == Some(next.as_str());
                        let stack = items::default_stack(host, &id);
                        render::slot(host, draw, x3, y4, &stack, here.then_some(render::GRAY), 1);
                    }
                    Icon::Texture { texture, .. } => render::blit(draw, texture, x - 1, y, [24, 24], [24, 24]),
                }
            }
            Kind::Inventory | Kind::Hotbar => {
                let hotbar = matches!(widget.kind, Kind::Hotbar);
                if let Some(found) = own_slot(host, hotbar, id) {
                    render::slot(host, draw, x3, y4, &found.stack, None, found.amount);
                }
            }
            Kind::List { list, entries } => {
                let data = &shared.groups.lists[*list];
                let extra = data.palette_list && id >= data.items.len();
                match entries.get(id) {
                    Some(Some(found)) if !force => {
                        let effect = extra.then_some(render::YELLOW);
                        render::slot(host, draw, x3, y4, &found.stack, effect, found.amount);
                    }
                    Some(Some(found)) => {
                        let effect = (id >= data.items.len()).then_some(render::YELLOW);
                        render::slot(host, draw, x3, y4, &found.stack, effect, found.amount);
                    }
                    Some(None) => {
                        let plain = data.items.get(id).and_then(|i| items::default_stack(host, i));
                        render::slot(host, draw, x3, y4, &plain, (!force).then_some(render::RED), 0);
                    }
                    None => {}
                }
            }
            Kind::Blocks { items: blocks } => {
                let Some(item) = blocks.get(id) else { return };
                match items::first(host, &shared.session.received, item) {
                    Some(found) if !force => render::slot(host, draw, x3, y4, &found.stack, None, found.amount),
                    _ => {
                        let plain = items::default_stack(host, item);
                        render::slot(host, draw, x3, y4, &plain, (!force).then_some(render::RED), 1);
                    }
                }
            }
            Kind::Container { items: content } => {
                if let Some(remote) = content.get(id) {
                    render::slot(host, draw, x3, y4, &remote.stack, None, remote.count.max(0) as u32);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render_name(
        &self,
        host: &dyn ClientHost,
        draw: &mut dyn DrawContext,
        shared: &Shared,
        widget: &Widget,
        id: usize,
        offset: i32,
        max: i32,
    ) {
        let force = self.force_available;
        let mut named = |name: &Text, stack: &Option<mod_api::ItemStack>, grayed: bool| {
            render::item_name(host, draw, name, stack, grayed, offset, max)
        };
        match &widget.kind {
            Kind::Palette { group, available } => {
                let Some(entry) = shared.groups.groups[*group].items.get(id) else { return };
                let name = items::entry_name(host, entry);
                let plain = items::default_stack(host, &entry.item);
                if entry.act_as_link {
                    named(&name, &plain, false);
                } else if let Some(found) = available.get(id).and_then(|a| a.first())
                    && !force
                {
                    named(&name, &found.stack, false);
                } else {
                    named(&name, &plain, !force);
                }
            }
            Kind::Shortcuts { list, .. } => {
                let Some(shortcut) = list.get(id) else { return };
                match shortcut.icon(&shared.groups) {
                    Icon::Item { id, name } | Icon::Link { id, name, .. } => {
                        let stack = items::default_stack(host, &id);
                        let name = name.unwrap_or_else(|| items::display_name(host, &stack));
                        named(&name, &stack, false);
                    }
                    Icon::Texture { name, .. } => render::entry_name(host, draw, &name, offset, max),
                }
            }
            Kind::Inventory | Kind::Hotbar => {
                let hotbar = matches!(widget.kind, Kind::Hotbar);
                if let Some(found) = own_slot(host, hotbar, id)
                    && !force
                {
                    named(&items::display_name(host, &found.stack), &found.stack, false);
                }
            }
            Kind::List { list, entries } => match entries.get(id) {
                Some(Some(found)) => named(&items::display_name(host, &found.stack), &found.stack, false),
                Some(None) => {
                    let data = &shared.groups.lists[*list];
                    if data.palette_list
                        && let Some(item) = data.items.get(id)
                    {
                        let plain = items::default_stack(host, item);
                        named(&items::display_name(host, &plain), &plain, false);
                    }
                }
                None => {}
            },
            Kind::Blocks { items: blocks } => {
                let Some(item) = blocks.get(id) else { return };
                match items::first(host, &shared.session.received, item) {
                    Some(found) if !force => {
                        // `ItemStack.getDisplayName`: the name in square brackets.
                        let name = items::display_name(host, &found.stack);
                        let name = Text::translate("chat.square_brackets", vec![name]);
                        named(&name, &found.stack, false);
                    }
                    _ => {
                        let plain = items::default_stack(host, item);
                        named(&items::display_name(host, &plain), &plain, !force);
                    }
                }
            }
            Kind::Container { items: content } => {
                if let Some(remote) = content.get(id)
                    && remote.stack.is_some()
                    && !force
                {
                    named(&items::display_name(host, &remote.stack), &remote.stack, false);
                }
            }
        }
    }
}

/// A stack in a carried container: empty the hand into one first, then take it out.
pub fn switch_to(host: &dyn ClientHost, shared: &Shared, remote: &RemoteItem) {
    let selected = items::selected(host);
    if items::main_hand(host).is_some() {
        items::send_empty_slot(host, &shared.groups, selected);
    }
    let w = remote.write(host, Writer::default().int(selected as i32));
    net::send(host, net::SWITCH_ITEM, w);
}
