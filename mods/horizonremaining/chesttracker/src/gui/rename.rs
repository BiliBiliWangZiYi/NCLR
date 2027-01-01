//! `RenameInputScreen`.
use super::edit::EditBox;
use super::gfx::{Cx, Gfx};
use super::panel::{Ev, Kind, Panel};
use super::{A, Go, UTIL, util_corner};
use crate::providers::Location;
use crate::storage;
use crate::util::{lit, short, tr};
use mod_api::ItemStack;

const PADDING: i32 = 15;
const GAP: i32 = 15;

pub struct Rename {
    pub panel: Panel<A>,
    location: Location,
    current: Option<String>,
    preview: ItemStack,
    in_world: String,
    value: Option<String>,
}

impl Rename {
    /// `RenameButton.openRename`.
    pub fn new(h: &dyn mod_api::ClientHost, location: Location) -> Option<Self> {
        let (container, in_world, current) = storage::with_key(&location.key, |k| {
            let memory = k.get(location.pos);
            let name = memory.and_then(|m| m.name.as_ref()).map(crate::cx::string);
            let over = k.overrides.get(&location.pos).and_then(|o| o.custom_name.clone());
            (memory.and_then(|m| m.container.clone()), name, over)
        })
        .unwrap_or_default();
        let preview = container.and_then(|c| crate::item::of(h, &c)).or_else(|| crate::item::of(h, "minecraft:chest"))?;
        Some(Self { panel: Panel::default(), location, current, preview, in_world: in_world.unwrap_or_default(), value: None })
    }
    pub fn close(&self) -> Go {
        Go::Close
    }
    pub fn init(&mut self, cx: &Cx) -> Option<Go> {
        let [left, top] = util_corner(cx).map(|v| v + PADDING);
        let (width, _) = (UTIL[0] - 2 * PADDING, UTIL[1] - 2 * PADDING);
        let mut p = Panel::default();
        let title = tr("chesttracker.inventoryButton.rename");
        p.add(A::None, [left, top, width, 9], Kind::Text(title, 0xFFFFFF, 0.5));
        let mut name = EditBox::new("", width, 20);
        name.max = 256;
        // `setValue(currentName)` on each init.
        self.value = Some(self.current.clone().unwrap_or_default());
        name.set_value(self.value.as_deref().unwrap_or(""));
        p.add(A::Name, [left, top + 2 * GAP, width, 20], Kind::Edit(Box::new(name)));
        let size = (width as f32 * 0.4) as i32;
        let (info_top, info_left) = (top + 4 * GAP, left + size);
        p.add(A::None, [left, info_top, size, size], Kind::Preview(self.preview.clone()));
        let place = lit(format!("{}@{}", short(self.location.pos), self.location.key));
        p.add(A::None, [info_left, info_top, width - size, 9], Kind::Text(place, 0xD0D0D0, 0.0));
        let warning = cx.split(&tr("chesttracker.inventoryButton.rename.clientOnlyWarning"), width - size);
        p.add(A::None, [info_left, info_top + GAP, width - size, 9], Kind::Lines(warning));
        let mut buttons = vec![(A::Done, "gui.done")];
        if self.current.is_some() {
            buttons.push((A::Remove, "chesttracker.inventoryButton.rename.remove"));
        }
        buttons.push((A::Close, "gui.cancel"));
        let n = buttons.len() as i32;
        let w = (width - (n - 1) * 5) / n;
        for (i, (id, key)) in buttons.into_iter().enumerate() {
            p.add(id, [left + i as i32 * (w + 5), info_top + size, w, 20], Kind::Button(tr(key)));
        }
        self.panel = p;
        let name = self.panel.index(&A::Name);
        self.panel.set_focus(cx, name);
        if let Some(b) = self.panel.edit(&A::Name) {
            b.can_lose_focus = false;
        }
        self.suggest();
        None
    }
    fn suggest(&mut self) {
        let blank = self.value.as_deref().unwrap_or("").trim().is_empty();
        let suggestion = if blank { self.in_world.clone() } else { String::new() };
        if let Some(b) = self.panel.edit(&A::Name) {
            b.suggestion = suggestion;
        }
    }
    fn complete(&self, name: &str) -> Option<Go> {
        storage::with_bank(|b| b.set_name(&self.location.key, self.location.pos, name));
        Some(Go::Close)
    }
    pub fn event(&mut self, _: &Cx, id: A, ev: Ev) -> Option<Go> {
        match (id, ev) {
            (A::Name, Ev::Text(t)) => {
                self.value = Some(t);
                self.suggest();
                None
            }
            (A::Done, _) => {
                let name = self.panel.edit(&A::Name).map(|b| b.value().to_owned());
                self.complete(name.unwrap_or_default().trim())
            }
            (A::Remove, _) => self.complete(""),
            (A::Close, _) => Some(Go::Close),
            _ => None,
        }
    }
    pub fn render(&mut self, g: &mut Gfx) -> Vec<(A, Ev)> {
        self.panel.render(g)
    }
}
