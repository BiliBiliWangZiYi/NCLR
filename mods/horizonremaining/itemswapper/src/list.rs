//! `ItemListOverlay`: the vertical list the item in hand belongs to.

use mod_api::{ClientHost, DrawContext};

use crate::groups::Page;
use crate::items::{self, Avail};
use crate::net;
use crate::ui::Shared;
use crate::{config, overlay, render};

const ENTRY: f64 = 33.0;
const BELOW: i32 = 75;
const SLOT: i32 = 18;

pub struct ListOverlay {
    pub list: usize,
    entries: Vec<Avail>,
    selected: usize,
    select_y: f64,
}

impl ListOverlay {
    pub fn new(host: &dyn ClientHost, shared: &Shared, list: usize) -> Self {
        let mut overlay = Self { list, entries: Vec::new(), selected: 0, select_y: 0.0 };
        overlay.refresh(host, shared);
        overlay.request(host, shared);
        overlay
    }

    fn request(&self, host: &dyn ClientHost, shared: &Shared) {
        let ids = &shared.groups.lists[self.list].items;
        net::send(host, net::REQUEST_AVAILABILITY, net::listing(net::Writer::default(), ids));
    }

    fn clamp(&mut self) {
        self.select_y = self.select_y.clamp(0.0, (self.entries.len() as f64 * ENTRY - 1.0).max(0.0));
    }

    /// `refreshList`: the current item first, then what the player has of the list.
    pub fn refresh(&mut self, host: &dyn ClientHost, shared: &Shared) {
        self.entries.clear();
        self.entries.push(Avail::local(items::selected(host), items::main_hand(host)));
        let ignore = config::general().ignore_hotbar;
        for id in &shared.groups.lists[self.list].items {
            for found in items::find(host, &shared.session.received, items::key(host, id), ignore) {
                // The held slot is already first.
                if !self.entries.iter().any(|have| have.same_slot(&found)) {
                    self.entries.push(found);
                }
            }
        }
        self.clamp();
        self.selected = (self.select_y / ENTRY) as usize;
    }

    pub fn moved(&mut self, host: &dyn ClientHost, shared: &Shared, dy: f64) {
        self.select_y -= dy;
        self.clamp();
        self.refresh(host, shared);
    }

    pub fn scrolled(&mut self, host: &dyn ClientHost, shared: &Shared, signum: f64) {
        self.select_y += signum * ENTRY;
        self.clamp();
        self.refresh(host, shared);
    }

    pub fn lock_mouse() -> bool {
        !config::general().unlock_list_mouse
    }

    pub fn secondary_click(&mut self, host: &dyn ClientHost, shared: &Shared) {
        let Some(link) = &shared.groups.lists[self.list].link else { return };
        if let Page::List(next) = shared.groups.page(link) {
            self.list = next;
            self.select_y = 0.0;
            self.refresh(host, shared);
        }
    }

    /// `onPrimaryClick`: always closes.
    pub fn primary_click(&mut self, host: &mut dyn ClientHost, shared: &Shared) {
        if self.selected == 0 {
            return;
        }
        let Some(found) = self.entries.get(self.selected).cloned() else { return };
        match &found.remote {
            Some(remote) => overlay::switch_to(host, shared, remote),
            None => {
                items::grab_slot(host, &found);
            }
        }
    }

    pub fn render(&self, host: &dyn ClientHost, draw: &mut dyn DrawContext) {
        let Some([width, height]) = crate::ui::gui_size(host) else { return };
        let limit = 5.max((height - BELOW) / SLOT / 2) as usize;
        let start = self.selected.saturating_sub(limit / 2);
        let x = width / 2 - SLOT * 5;
        let base = height - BELOW + start as i32 * SLOT;
        let end = self.entries.len().min(start + limit);
        let row = |i: usize| base - SLOT * i as i32;
        for i in start..end {
            let top = i + 1 == self.entries.len();
            let bottom = i == 0;
            let background = if top && bottom {
                "list_single_slot"
            } else if bottom {
                "list_bottom_slot"
            } else if top {
                "list_top_slot"
            } else if i + 1 == start + limit {
                "list_middle_continue_top_slot"
            } else if i == start {
                "list_middle_continue_bottom_slot"
            } else {
                "list_middle_slot"
            };
            render::blit(draw, background, x, row(i), [24, 24], [24, 24]);
        }
        for i in start..end {
            let entry = &self.entries[i];
            let y = row(i);
            if self.selected == i {
                render::blit(draw, "selection", x, y, [24, 24], [24, 24]);
            }
            if let Some(stack) = &entry.stack {
                draw.gui_draw_item_with(stack, [(x + 4) as f32, (y + 4) as f32], None);
            }
            let mut name = items::display_name(host, &entry.stack);
            if self.selected != i {
                name.style.color = Some("gray".to_owned());
            }
            render::text(draw, name, x + 27, y + 9, 0xFFFF_FFFF);
        }
    }
}
