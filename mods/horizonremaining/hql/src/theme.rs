//! The game's own containers in HQL's colours: the panel and its slots are painted over the
//! game's, under the items, and the titles, which the game writes in dark grey, written again.

use crate::paint::{self, Painter, Rect};
use crate::ui::World;
use crate::stack::rarity;
use mod_api::{DrawContext, ItemStack, Text};

const CELL: f32 = 18.0;

/// What a panel holds besides its slots.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Extra {
    None,
    /// The player's inventory: where the player stands, and the small crafting.
    Player,
    Arrow([f32; 2]),
    Brewing,
    Anvil,
}
/// A container HQL knows how to paint.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Panel {
    /// The title's top left; `None` puts it in the middle.
    title: Option<[f32; 2]>,
    /// What is written there when the server gave no title.
    says: Option<&'static str>,
    /// Whether "Inventory" is over the player's slots.
    label: bool,
    extra: Extra,
}

/// The container of type `menu`, `None` for the player's own; `None` too for one to leave alone.
pub fn panel(menu: Option<&str>, title: Option<&str>) -> Option<Panel> {
    // A title may be a picture: signs only a pack draws, which make a panel of their own.
    if title.is_some_and(|t| t.chars().any(|c| matches!(c, '\u{E000}'..='\u{F8FF}' | '\u{F0000}'..))) {
        return None;
    }
    let left = Some([8.0, 6.0]);
    let known = |title, extra| Some(Panel { title, says: None, label: true, extra });
    let Some(menu) = menu else {
        let own = Panel { title: Some([97.0, 6.0]), says: Some("container.crafting"), label: false, extra: Extra::Player };
        return title.is_none().then_some(own);
    };
    let menu = menu.strip_prefix("minecraft:").unwrap_or(menu);
    match menu {
        "generic_3x3" => known(None, Extra::None),
        "shulker_box" | "hopper" | "enchantment" => known(left, Extra::None),
        "crafting" => known(Some([29.0, 6.0]), Extra::Arrow([92.0, 38.0])),
        "furnace" | "blast_furnace" | "smoker" => known(None, Extra::Arrow([82.0, 38.0])),
        "brewing_stand" => known(None, Extra::Brewing),
        "anvil" => known(Some([60.0, 6.0]), Extra::Anvil),
        _ if menu.starts_with("generic_9x") => known(left, Extra::None),
        _ => None,
    }
}

/// A slot's item on the screen, and whether it holds one of the black panes that only fill a menu.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot {
    pub at: [f32; 2],
    pub filler: bool,
}
/// Whether an item is only there to fill a menu: a black pane without a name.
pub fn filler(id: &str, name: Option<&str>) -> bool {
    id.trim_start_matches("minecraft:") == "black_stained_glass_pane" && name.is_some_and(|n| n.trim().is_empty())
}

/// Where the game's recipe button is in the player's own inventory at `rect`; `None` while its
/// book is open, one of the areas `beside`: only the button closes it.
pub fn book_button([x, y, ..]: Rect, beside: &[Rect]) -> Option<Rect> {
    let open = beside.iter().any(|area| area[2] == 147.0 && area[3] == 166.0);
    (!open).then_some([x + 104.0, y + 61.0, 20.0, 18.0])
}
/// Puts the inventory's own background back over it: the mod's, or else the loaded pack's, whose
/// picture is `wide` pixels wide.
pub fn hide_button(draw: &mut dyn DrawContext, rect: Rect, painted: bool, wide: Option<u32>) {
    if painted {
        return draw.fill(rect, paint::ink(paint::FLOOR));
    }
    let copied = wide.is_some_and(|wide| {
        let part = [104.0, 61.0, 20.0, 18.0].map(|n: f32| n * wide as f32 / 256.0);
        draw.sprite("gui/container/inventory", part, rect, None)
    });
    if !copied {
        draw.fill(rect, paint::PANEL);
    }
}

/// Whether an item has a rarity.
pub fn rare(stack: &ItemStack) -> bool {
    stack.components().and_then(|c| rarity(c.as_nbt())).is_some()
}
/// Puts the colour of its rarity behind a slot's item, before the item itself.
pub fn tint(draw: &mut dyn DrawContext, stack: &ItemStack, [x, y]: [f32; 2]) {
    if let Some(colour) = stack.components().and_then(|c| rarity(c.as_nbt())) {
        draw.fill([x, y, 16.0, 16.0], 0x8000_0000 | colour);
    }
}

/// The panel, before the game draws what is in it.
pub fn draw(draw: &mut dyn DrawContext, panel: Panel, rect: Rect, slots: &[Slot]) {
    let mut p = Painter { draw, mouse: [-1.0; 2], zones: &mut Vec::<(Rect, ())>::new(), plain: false };
    let [x, y, ..] = rect;
    p.framed(rect, paint::EDGE, paint::FLOOR);
    for slot in slots.iter().filter(|s| !s.filler) {
        p.framed([slot.at[0] - 1.0, slot.at[1] - 1.0, CELL, CELL], paint::EDGE, paint::WELL);
    }
    match panel.extra {
        Extra::None => {}
        Extra::Player => {
            p.framed([x + 25.0, y + 7.0, 51.0, 72.0], paint::EDGE, paint::WELL);
            p.arrow(x + 135.0, y + 31.0);
        }
        Extra::Arrow([ax, ay]) => p.arrow(x + ax, y + ay),
        // The fuel's gauge; the game draws what is in it.
        Extra::Brewing => p.framed([x + 59.0, y + 43.0, 20.0, 6.0], paint::EDGE, paint::WELL),
        Extra::Anvil => {
            p.fill([x + 53.0, y + 54.0, 13.0, 3.0], paint::SOFT);
            p.fill([x + 58.0, y + 49.0, 3.0, 13.0], paint::SOFT);
            p.arrow(x + 104.0, y + 51.0);
        }
    }
}

/// What the game drew since that must look otherwise: the titles and the panes that fill.
pub fn finish(draw: &mut dyn DrawContext, world: &dyn World, panel: Panel, rect: Rect, title: Option<&Text>, slots: &[Slot]) {
    let mut p = Painter { draw, mouse: [-1.0; 2], zones: &mut Vec::<(Rect, ())>::new(), plain: false };
    let [x, y, w, h] = rect;
    for slot in slots.iter().filter(|s| s.filler) {
        // Not over the frames of the slots beside it.
        p.fill([slot.at[0], slot.at[1], 16.0, 16.0], paint::FLOOR);
    }
    let mut write = |text: &str, wide: f32, at: [f32; 2], colour: u32| {
        // The letters go from 1 over the line to 2 under it, and may lean out of their place.
        p.fill([at[0].floor() - 1.0, at[1] - 1.0, wide.ceil() + 3.0, 10.0], paint::FLOOR);
        let short = p.fit(text, x + w - at[0] - 4.0);
        p.text(&short, at[0], at[1], colour);
    };
    let said = title.cloned().or_else(|| panel.says.map(|key| Text::literal(world.say(key))));
    if let Some(title) = said {
        let wide = world.width(&title);
        let [tx, ty] = panel.title.unwrap_or([(w - wide) / 2.0, 6.0]);
        write(&crate::data::plain(&title.plain()), wide, [x + tx, y + ty], paint::PEACH);
    }
    if panel.label {
        let label = world.say("container.inventory");
        write(&label, world.width(&Text::literal(label.clone())), [x + 8.0, y + h - 94.0], paint::SOFT);
    }
}
