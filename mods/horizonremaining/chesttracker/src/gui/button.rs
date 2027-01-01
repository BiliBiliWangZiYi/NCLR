//! `InventoryButton` with its `SecondaryButton`s, on every container screen, below its items.
use super::gfx::{Cx, Dim, Gfx, MouseEvent, colored};
use super::position::{self, Dir, Parent, Position, Rect, SIZE};
use crate::config::{ct, edit_wii, save_wii, wii};
use crate::memory::ManualMode;
use crate::providers::Location;
use crate::storage;
use crate::util::tr;
use mod_api::*;
use std::cell::RefCell;

const IMAGE: i32 = 11;
const MS_BEFORE_DRAG: u64 = 200;
const HOVER_INFLATE: i32 = 5;
const SPACING: i32 = 3;
const TWEEN: f32 = 60.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    /// Whether it is remembered.
    Remember(bool),
    Rename,
    BlockLabel,
    Export,
}
struct Secondary {
    kind: Kind,
    at: [i32; 2],
    visible: bool,
    tween: Option<(u64, [i32; 2])>,
}
struct Button {
    parent: Parent,
    /// The one it was made with, which is the one exported.
    first: Position,
    position: Position,
    last: (Position, bool),
    at: [i32; 2],
    location: Option<Location>,
    can_drag: bool,
    down: Option<u64>,
    dragging: bool,
    secondary_clicked: bool,
    secondary: Vec<Secondary>,
    hover: Rect,
}
thread_local! {
    static BUTTON: RefCell<Option<Button>> = const { RefCell::new(None) };
    static RESTORE: RefCell<Option<Location>> = const { RefCell::new(None) };
}

/// `screen.getClass().getCanonicalName()`; `None` for what is no `AbstractContainerScreen`.
pub fn class_of(view: &ScreenView) -> Option<String> {
    let name = match (view.id, view.menu) {
        ("creative", _) => "CreativeModeInventoryScreen",
        ("inventory", None) => "InventoryScreen",
        ("inventory", Some(menu)) => match menu.strip_prefix("minecraft:").unwrap_or(menu) {
            m if m.starts_with("generic_9x") => "ContainerScreen",
            "generic_3x3" => "DispenserScreen",
            "crafter_3x3" => "CrafterScreen",
            "anvil" => "AnvilScreen",
            "beacon" => "BeaconScreen",
            "blast_furnace" => "BlastFurnaceScreen",
            "brewing_stand" => "BrewingStandScreen",
            "crafting" => "CraftingScreen",
            "enchantment" => "EnchantmentScreen",
            "furnace" => "FurnaceScreen",
            "grindstone" => "GrindstoneScreen",
            "hopper" => "HopperScreen",
            "lectern" => return None,
            "loom" => "LoomScreen",
            "merchant" => "MerchantScreen",
            "shulker_box" => "ShulkerBoxScreen",
            "smithing" => "SmithingScreen",
            "smoker" => "SmokerScreen",
            "cartography_table" => "CartographyTableScreen",
            "stonecutter" => "StonecutterScreen",
            m if m.starts_with("horizon:mount") => "HorseInventoryScreen",
            m => return Some(m.replace([':', '/'], ".")),
        },
        _ => return None,
    };
    Some(format!("net.minecraft.client.gui.screens.inventory.{name}"))
}
/// `ScreenBlacklist`.
pub fn blacklisted(class: &str) -> bool {
    let name = class.rsplit('.').next().unwrap_or("");
    [
        "CartographyTableScreen",
        "EnchantmentScreen",
        "GrindstoneScreen",
        "AnvilScreen",
        "SmithingScreen",
        "LoomScreen",
        "StonecutterScreen",
        "BeaconScreen",
        "CraftingScreen",
        "InventoryScreen",
        "CreativeModeInventoryScreen",
    ]
    .contains(&name)
}

fn parent(h: &dyn ClientHost, view: &ScreenView, size: [i32; 2]) -> Option<Parent> {
    let class = class_of(view)?;
    let at = view.rect.map(|v| v as i32);
    let slots = h.screen_menu().and_then(|m| m.slot_boxes(h)).unwrap_or_default();
    // Relative to the panel, as a `Slot`'s own `x` and `y`.
    let slots = slots.iter().flatten().map(|b| [b[0] as i32 - at[0], b[1] as i32 - at[1]]).collect();
    // The book's panel is the only thing beside a container that is this high.
    let recipe_book = view.id == "inventory" && h.screen_exclusion().iter().any(|a| a[3] >= 160.0);
    Some(Parent { class, screen: size, at, recipe_book, slots })
}

/// `InventoryButtonFeature.onScreenOpen`, on each `init`.
pub fn screen_init(h: &dyn ClientHost, view: &ScreenView, size: [i32; 2], target: Option<Location>) {
    BUTTON.set(None);
    if !ct().gui.inventory_button.enabled {
        return;
    }
    let Some(parent) = parent(h, view, size) else { return };
    let position = position::position_for(h, &parent.class);
    let target = RESTORE.take().or(target);
    let mut kinds = Vec::new();
    let config = ct();
    if !blacklisted(&parent.class) && config.gui.inventory_button.show_extra {
        if let Some(l) = &target {
            if let Some(remember) = storage::with_bank(|b| {
                let key = b.keys.get(&l.key);
                match key.and_then(|k| k.overrides.get(&l.pos)).map(|o| o.manual_mode) {
                    Some(ManualMode::Remember) => true,
                    Some(ManualMode::Block) => false,
                    _ if key.is_some_and(|k| k.get(l.pos).is_some()) => true,
                    _ => !b.metadata.filtering.manual_mode,
                }
            }) {
                kinds.extend([Kind::Remember(remember), Kind::Rename, Kind::BlockLabel]);
            }
        }
    }
    if config.gui.inventory_button.show_export {
        kinds.push(Kind::Export);
    }
    let one = |kind| Secondary { kind, at: [0, 0], visible: false, tween: None };
    let mut b = Button {
        first: position,
        position,
        last: (position, parent.recipe_book),
        at: position.place(&parent),
        parent,
        location: target,
        can_drag: false,
        down: None,
        dragging: false,
        secondary_clicked: false,
        secondary: kinds.into_iter().map(one).collect(),
        hover: [0; 4],
    };
    b.apply(true);
    BUTTON.set(Some(b));
}
pub fn closed() {
    BUTTON.set(None);
}
/// The rename screen goes back to the container it was opened from.
pub fn restore(location: Location) {
    RESTORE.set(Some(location));
}

/// `AbstractWidget.isMouseOver`.
fn over(at: [i32; 2], x: f64, y: f64) -> bool {
    Dim::new(at[0], at[1], SIZE, SIZE).contains(x, y)
}
fn rect(at: [i32; 2]) -> Rect {
    [at[0], at[1], SIZE, SIZE]
}

impl Button {
    fn apply(&mut self, force: bool) {
        let now = (self.position, self.parent.recipe_book);
        if !force && now == self.last {
            return;
        }
        self.last = now;
        self.at = self.position.place(&self.parent);
        let colliders = position::colliders(&self.parent);
        let me = rect(self.at);
        let n = self.secondary.len() as i32;
        let free = |dir: Dir| {
            let boxes: Vec<Rect> = (0..=n).map(|i| position::step(me, dir, (SIZE + SPACING) * i)).collect();
            position::is_free(position::encompassing(&boxes), &colliders, self.parent.screen)
        };
        let dir = [Dir::Right, Dir::Left, Dir::Down, Dir::Up].into_iter().find(|d| free(*d)).unwrap_or(Dir::Right);
        for (i, s) in self.secondary.iter_mut().enumerate() {
            let r = position::step(me, dir, (SIZE + SPACING) * (i as i32 + 1));
            s.at = [r[0], r[1]];
        }
    }
    fn show(&mut self, h: &dyn ClientHost, on: bool) {
        for s in &mut self.secondary {
            s.visible = on;
            if !on {
                s.tween = None;
            } else if s.tween.is_none() {
                s.tween = Some((h.millis(), self.at));
            }
        }
        self.hover = if on {
            let all: Vec<Rect> = std::iter::once(self.at).chain(self.secondary.iter().map(|s| s.at)).map(rect).collect();
            position::inflate(position::encompassing(&all), HOVER_INFLATE)
        } else {
            [0; 4]
        };
    }
    /// The label that `BlockLabelButton` blocks.
    fn label(&self, h: &dyn ClientHost) -> Option<String> {
        let l = self.location.as_ref()?;
        let name = storage::with_bank(|b| {
            let key = b.keys.get(&l.key)?;
            key.render_name(h, &b.metadata, l.pos, key.get(l.pos)?)
        })??;
        Some(crate::cx::string(&name).trim().to_owned()).filter(|s| !s.is_empty())
    }
    fn label_blocked(&self, h: &dyn ClientHost) -> bool {
        self.label(h).is_some_and(|l| wii().client.blocked_container_label_names.iter().any(|b| normal(b) == normal(&l)))
    }
    fn look(&self, h: &dyn ClientHost, kind: Kind) -> (&'static str, Text) {
        match kind {
            Kind::Remember(true) => (
                "inventory_button/remember_container/always",
                colored(tr("chesttracker.inventoryButton.rememberContainer.remember"), "green"),
            ),
            Kind::Remember(false) => (
                "inventory_button/remember_container/never",
                colored(tr("chesttracker.inventoryButton.rememberContainer.block"), "red"),
            ),
            Kind::Rename => ("inventory_button/rename", tr("chesttracker.inventoryButton.rename")),
            Kind::BlockLabel if self.label_blocked(h) => {
                ("inventory_button/unblock_label", tr("chesttracker.inventoryButton.unblockLabel"))
            }
            Kind::BlockLabel => ("inventory_button/block_label", tr("chesttracker.inventoryButton.blockLabel")),
            Kind::Export => ("inventory_button/export", tr("chesttracker.inventoryButton.export")),
        }
    }
    fn press(&mut self, h: &dyn ClientHost, i: usize) {
        match self.secondary[i].kind {
            Kind::Remember(was) => {
                let now = !was;
                self.secondary[i].kind = Kind::Remember(now);
                let Some(l) = &self.location else { return };
                storage::with_bank(|b| {
                    if !now {
                        b.remove(&l.key, l.pos);
                    }
                    let mode = match (now, b.metadata.filtering.manual_mode) {
                        (true, true) => ManualMode::Remember,
                        (false, false) => ManualMode::Block,
                        _ => ManualMode::Default,
                    };
                    b.set_manual_mode(&l.key, l.pos, mode);
                });
            }
            Kind::Rename => {
                if let Some(l) = &self.location {
                    crate::later(crate::Later::Rename(l.clone()));
                }
            }
            Kind::BlockLabel => {
                let Some(label) = self.label(h) else { return };
                let blocked = self.label_blocked(h);
                edit_wii(|c| {
                    let all = &mut c.client.blocked_container_label_names;
                    if blocked {
                        all.retain(|b| normal(b) != normal(&label));
                    } else {
                        all.push(label.clone());
                    }
                });
                save_wii();
            }
            Kind::Export => position::export(&self.parent.class, self.first),
        }
    }
}
fn normal(s: &str) -> String {
    s.trim().to_lowercase()
}
fn lerp(f: f32, a: i32, b: i32) -> i32 {
    let i = b - a;
    a + (f * (i - 1) as f32).floor() as i32 + i32::from(f > 0.0)
}

/// The sprites, and the hovered one's tooltip, which waits for the foreground.
pub fn render(h: &dyn ClientHost, view: &ScreenView, draw: &mut dyn DrawContext) -> Option<Text> {
    let size = draw.size().map(|v| v as i32);
    // Not kept: the label's name and the bank may be asked for.
    let mut b = BUTTON.take()?;
    if let Some(p) = parent(h, view, size) {
        b.parent = p;
    }
    let (mx, my) = (view.mouse[0] as i32, view.mouse[1] as i32);
    let hit = |at: [i32; 2]| over(at, f64::from(mx), f64::from(my));
    let hovered = hit(b.at);
    if b.dragging {
        b.show(h, false);
    } else {
        b.apply(false);
        let on = ct().gui.inventory_button.always_show_extra || hovered || position::overlaps(b.hover, [mx, my, 1, 1]);
        b.show(h, on);
    }
    let cx = Cx { host: h, width: size[0], height: size[1] };
    let mut g = Gfx { cx: &cx, draw, mouse_x: mx, mouse_y: my, delta: 0.0, tooltip: None, posed: None };
    let mut tooltip = (hovered && !b.dragging).then(|| tr("chesttracker.title"));
    let sprite = |s: &str, on: bool| format!("chesttracker:widgets/{s}{}", if on { "_highlighted" } else { "" });
    g.blit_sprite(&sprite("inventory_button/button", hovered), b.at[0] - 1, b.at[1] - 1, IMAGE, IMAGE);
    for (i, s) in b.secondary.iter().enumerate().filter(|(_, s)| s.visible) {
        let (texture, text) = b.look(h, s.kind);
        let (start, from) = s.tween.unwrap_or((0, s.at));
        let f = (h.millis().saturating_sub(start) as f32 / ((i + 1) as f32 * TWEEN)).clamp(0.0, 1.0);
        let on = hit(s.at);
        let (x, y) = (lerp(f, from[0] - 1, s.at[0] - 1), lerp(f, from[1] - 1, s.at[1] - 1));
        g.blit_sprite(&sprite(texture, on), x, y, IMAGE, IMAGE);
        if on {
            tooltip = Some(text);
        }
    }
    BUTTON.set(Some(b));
    tooltip
}

/// `tryClickResize`: whether the screen gets nothing of it.
pub fn mouse_clicked(h: &dyn ClientHost, e: &MouseEvent) -> bool {
    let Some(mut b) = BUTTON.take() else { return false };
    let on = b.secondary.iter().position(|s| s.visible && over(s.at, e.x, e.y));
    let primary = over(b.at, e.x, e.y);
    let cx = Cx { host: h, width: b.parent.screen[0], height: b.parent.screen[1] };
    let handled = if let Some(i) = on.filter(|_| e.button == 0) {
        cx.play_down_sound();
        b.press(h, i);
        b.secondary_clicked = true;
        true
    } else if primary {
        (b.can_drag, b.down, b.secondary_clicked) = (true, Some(h.millis()), false);
        if e.button == 0 {
            cx.play_down_sound();
        }
        e.button == 0
    } else {
        false
    };
    BUTTON.set(Some(b));
    handled
}
pub fn mouse_released(h: &dyn ClientHost, e: &MouseEvent) -> bool {
    let Some(mut b) = BUTTON.take() else { return false };
    (b.can_drag, b.down) = (false, None);
    let handled = if e.button == 0 && b.secondary.iter().any(|s| s.visible && over(s.at, e.x, e.y)) {
        true
    } else if std::mem::take(&mut b.dragging) {
        let centre = b.at.map(|v| v + SIZE / 2);
        b.position = position::calculate(&b.parent, centre, h.modifiers().shift());
        position::save(h, &b.parent.class, b.position);
        // `applyPosition` compares with the last one, so a drag that ends where it began stays
        // where the pointer left it until the next change, as in Java.
        true
    } else if over(b.at, e.x, e.y) && !b.secondary_clicked {
        crate::later(crate::Later::OpenMain);
        true
    } else {
        false
    };
    b.secondary_clicked = false;
    BUTTON.set(Some(b));
    handled
}
pub fn mouse_dragged(h: &dyn ClientHost, e: &MouseEvent) -> bool {
    BUTTON.with_borrow_mut(|b| {
        let Some(b) = b.as_mut().filter(|b| b.can_drag && !b.secondary_clicked) else { return false };
        if b.secondary.iter().any(|s| s.visible && over(s.at, e.x, e.y)) {
            return false;
        }
        if h.millis().saturating_sub(b.down.unwrap_or(0)) >= MS_BEFORE_DRAG {
            b.dragging = true;
            let one = |v: f64, size: i32| (v as i32 - SIZE / 2).min(size - SIZE).max(0);
            let at = [one(e.x, b.parent.screen[0]), one(e.y, b.parent.screen[1])];
            if !position::colliders(&b.parent).iter().any(|c| position::overlaps(rect(at), *c)) {
                b.at = at;
            }
        }
        true
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn tween_ends_where_it_should() {
        assert_eq!(super::lerp(0.0, 10, 20), 10);
        assert_eq!(super::lerp(1.0, 10, 20), 20);
        assert_eq!(super::lerp(1.0, 20, 10), 10);
    }
}
