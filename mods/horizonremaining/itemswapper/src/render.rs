//! `util/RenderHelper` and `WidgetUtil.renderBackground`.

use mod_api::{ClientHost, DrawContext, GuiDraw, Identifier, ItemRarity, ItemResource, ItemStack, Text};

use crate::geometry::Area;

pub const RED: u32 = 822_018_048;
pub const GRAY: u32 = (-1_879_048_192_i32) as u32;
pub const YELLOW: u32 = 687_865_610;
const WHITE: u32 = 0xFFFF_FFFF;

/// `SlotEffect`.
pub type Effect = Option<u32>;

pub fn paint(draw: &mut dyn DrawContext, ops: &[GuiDraw]) {
    if let Err(e) = draw.gui_paint(ops) {
        log::warn!("could not draw: {e:?}");
    }
}

/// `blit(texture, x, y, 0, 0, w, h, texW, texH)` of `itemswapper:textures/gui/<name>.png`.
pub fn blit(draw: &mut dyn DrawContext, name: &str, x: i32, y: i32, size: [i32; 2], texture: [i32; 2]) {
    let Some(id) = Identifier::parse_namespaced(&format!("itemswapper:textures/gui/{name}.png")) else { return };
    paint(
        draw,
        &[GuiDraw::Texture { id, x, y, w: size[0], h: size[1], uv: [0.0, 0.0], src: size, tex: texture, color: WHITE }],
    );
}

pub fn background(draw: &mut dyn DrawContext, area: &Area, x: i32, y: i32) {
    if let Some(texture) = area.texture {
        blit(draw, texture, x - area.size[0] / 2, y - area.size[1] / 2, area.size, area.texture_size);
    }
}

pub fn text(draw: &mut dyn DrawContext, text: Text, x: i32, y: i32, color: u32) {
    paint(draw, &[GuiDraw::Text { text, x, y, color, shadow: true }]);
}

fn icon(draw: &mut dyn DrawContext, stack: &ItemStack, x: i32, y: i32) {
    draw.item_stack(stack, [x as f32, y as f32], 16.0);
}

/// `renderSlot`: one of the item with its bar, `count` drawn by the mod itself; with an effect,
/// a tinted square under the bare item.
pub fn slot(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    x: i32,
    y: i32,
    stack: &Option<ItemStack>,
    effect: Effect,
    count: u32,
) {
    let Some(stack) = stack else { return };
    let mut one = stack.clone();
    let _ = one.set_count(1);
    if let Some(color) = effect {
        paint(draw, &[GuiDraw::Fill { x0: x - 1, y0: y - 1, x1: x + 17, y1: y + 17, color }]);
        // `renderFakeItem` and no decorations: the plain icon where the stack is a default one.
        if one.components().is_none() && one.damage_component().is_none() {
            draw.item(one.item(), [x as f32, y as f32], 16.0);
        } else {
            icon(draw, &one, x, y);
        }
        return;
    }
    icon(draw, &one, x, y);
    if count > 1 {
        let label = Text::literal(count.min(64).to_string());
        let width = host.text_width(&label).unwrap_or(0);
        let color = if count > 64 { 0xFFFF_FF00 } else { WHITE };
        text(draw, label, x + 19 - 2 - width, y + 6 + 3, color);
    }
}

/// `renderGuiItemName`: wrapped, each line centred on `x`, the last ending just above `y`.
fn centred(host: &dyn ClientHost, draw: &mut dyn DrawContext, name: &Text, x: i32, y: i32, width: i32, color: u32) {
    let lines = host.text_split(name, width.max(1)).unwrap_or_else(|_| vec![name.clone()]);
    let count = lines.len() as i32;
    for (i, line) in lines.into_iter().enumerate() {
        let w = host.text_width(&line).unwrap_or(0);
        text(draw, line, x - w / 2, y - 9 * (count - i as i32), color);
    }
}

fn parse_color(name: &str) -> Option<u32> {
    if let Some(hex) = name.strip_prefix('#') {
        return u32::from_str_radix(hex, 16).ok();
    }
    Some(match name {
        "black" => 0,
        "dark_blue" => 0x0000AA,
        "dark_green" => 0x00AA00,
        "dark_aqua" => 0x00AAAA,
        "dark_red" => 0xAA0000,
        "dark_purple" => 0xAA00AA,
        "gold" => 0xFFAA00,
        "gray" => 0xAAAAAA,
        "dark_gray" => 0x555555,
        "blue" => 0x5555FF,
        "green" => 0x55FF55,
        "aqua" => 0x55FFFF,
        "red" => 0xFF5555,
        "light_purple" => 0xFF55FF,
        "yellow" => 0xFFFF55,
        "white" => 0xFFFFFF,
        _ => return None,
    })
}

fn title_at(host: &dyn ClientHost) -> Option<[i32; 2]> {
    crate::ui::gui_size(host).map(|[w, h]| [w / 2, h / 2])
}

/// `renderSelectedItemName`.
pub fn item_name(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    name: &Text,
    stack: &Option<ItemStack>,
    grayed: bool,
    offset: i32,
    width: i32,
) {
    let Some([x, y]) = title_at(host) else { return };
    let own = stack
        .as_ref()
        .and_then(|s| host.hover_name_text(s).ok())
        .and_then(|t| t.style.color.as_deref().and_then(parse_color));
    let color = if grayed {
        0xAAAAAA
    } else if let Some(color) = own {
        color
    } else {
        match stack.as_ref().map(|s| ItemResource::of(s).rarity(host)) {
            Some(ItemRarity::Uncommon) => 0xFFFF55,
            Some(ItemRarity::Rare) => 0x55FFFF,
            Some(ItemRarity::Epic) => 0xFF55FF,
            _ => 0xFFFFFF,
        }
    };
    centred(host, draw, name, x, y - offset / 2 - 12, width, color | 0xFF00_0000);
}

/// `renderSelectedEntryName`.
pub fn entry_name(host: &dyn ClientHost, draw: &mut dyn DrawContext, name: &Text, offset: i32, width: i32) {
    let Some([x, y]) = title_at(host) else { return };
    centred(host, draw, name, x, y - offset / 2 - 12, width, WHITE);
}
