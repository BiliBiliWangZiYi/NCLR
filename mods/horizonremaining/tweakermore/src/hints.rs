//! `shulkerBoxItemContentHint`: what a shulker box holds, drawn small on its icon.
use mod_api::{ClientHost, ItemDecorationsEvent, ItemPart, ItemStack, Registrar};

use crate::flags::{number, on};

const COLORS: [&str; 16] = [
    "white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray", "light_gray", "cyan", "purple", "blue", "brown",
    "green", "red", "black",
];
const SLOT: f64 = 16.0;

struct Shulker;

#[mod_api::horizon_part]
impl ItemPart for Shulker {
    fn item_decorations(&self, host: &dyn ClientHost, event: &mut ItemDecorationsEvent<'_>) {
        if on("shulkerBoxItemContentHint") {
            draw(host, event);
        }
    }
}

pub fn register(r: &mut dyn Registrar) {
    let mut names = vec!["minecraft:shulker_box".to_string()];
    names.extend(COLORS.iter().map(|c| format!("minecraft:{c}_shulker_box")));
    for name in names {
        let key = r.item_key(&name);
        r.item_part(key, Shulker);
    }
}

fn draw(host: &dyn ClientHost, event: &mut ItemDecorationsEvent<'_>) {
    let stacks = event.stack.contained_stacks(host);
    // `computeCustomNameOverride`: a box named after an item counts that item only.
    let named = on("shulkerBoxItemContentHintCustomNamesOverrideItem")
        .then(|| own(event.stack, "minecraft:custom_name").is_some())
        .filter(|named| *named)
        .and_then(|_| event.stack.display_name_plain(host))
        .and_then(|n| {
            let (space, path) = n.split_once(':').unwrap_or(("minecraft", &n));
            host.item_key(&mod_api::Identifier::from_parts(space, path).ok()?)
        });
    let mut kept = stacks.iter().filter(|s| named.is_none_or(|n| s.item() == n));
    let Some(first) = kept.next() else { return };
    let (mut same, mut same_item) = (true, true);
    for s in kept {
        same &= s.same_item(first) && s.same_components(first);
        same_item &= s.same_item(first);
    }
    let scale = number("shulkerBoxItemContentHintScale");
    if scale <= 0.0 {
        return;
    }
    let (x, y) = (f64::from(event.x), f64::from(event.y));
    if same_item {
        let size = SLOT * scale;
        event.draw.item_stack(first, [x as f32, (y + SLOT - size) as f32], size as f32);
    }
    if !same {
        text(event, if same_item { "*" } else { "..." }, same_item && scale <= 0.75, scale);
    }
    let ratio = stacks.iter().map(|s| f64::from(s.count()) / f64::from(max(host, s))).sum::<f64>() / 27.0;
    if (same_item || on("shulkerBoxItemContentHintShowBarOnMixed")) && ratio > 0.0 && ratio < 1.0 {
        bar(event, ratio);
    }
}

/// A component of the stack's own patch.
fn own<'a>(s: &'a ItemStack, id: &str) -> Option<&'a mod_api::Tag> {
    s.components()?.as_nbt().iter().find(|(k, _)| k.to_string_lossy() == id).map(|(_, v)| v)
}

fn max(host: &dyn ClientHost, s: &ItemStack) -> u32 {
    match own(s, "minecraft:max_stack_size") {
        Some(mod_api::Tag::Int(n)) => (*n).max(1) as u32,
        _ => host.max_stack_size(s.item()).unwrap_or(64),
    }
}

/// `renderText`, the two scalings multiplied out.
fn text(event: &mut ItemDecorationsEvent<'_>, text: &str, right: bool, scale: f64) {
    let (x, y) = (f64::from(event.x), f64::from(event.y));
    let (w, h) = (f64::from(event.draw.text_width(text).round()), 9.0);
    let tx = if right { x + SLOT + 0.5 } else { x + (SLOT - w) * 0.5 };
    let ty = if right { y + (SLOT - h) * 0.5 } else { y + SLOT - h - 3.0 };
    let own = SLOT / h * 0.7 * if right { 0.9 } else { 1.0 };
    let left = tx + w * 0.5 - w * 0.5 * own;
    let top = ty + h * 0.5 - h * 0.5 * own;
    let at = [(x + (left - x) * scale) as f32, (y + SLOT + (top - y - SLOT) * scale) as f32];
    event.draw.text_scaled(text, at, 0xFFDD_DDDD, true, (own * scale) as f32);
}

fn bar(event: &mut ItemDecorationsEvent<'_>, ratio: f64) {
    let (x, y) = (event.x + 15.0, event.y + 8.0);
    let mut h = (ratio * 8.0).round();
    // `Mth.hsvToRgb(ratio / 3, 1, 1)`: red to green.
    let hue = (ratio / 3.0) as f32 * 6.0;
    let part = |v: f32| ((v * 255.0) as i32).clamp(0, 255) as u32;
    let (r, g) = if hue < 1.0 { (1.0, hue) } else { (2.0 - hue, 1.0) };
    let (mut r, mut g) = (part(r), part(g));
    if h == 0.0 {
        h = 1.0;
        (r, g) = (r / 2, g / 2);
    }
    event.draw.fill([x, y, 1.0, 8.0], 0xFF04_0404);
    event.draw.fill([x, y + 8.0 - h as f32, 1.0, h as f32], 0xFF00_0000 | r << 16 | g << 8);
}
