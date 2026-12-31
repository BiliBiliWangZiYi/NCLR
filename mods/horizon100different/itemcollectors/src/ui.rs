//! Clean-room collector configuration screens (`BasicCollectorScreen` & `AdvancedCollectorScreen`).

use crate::rules::{
    Axis, CollectorAction, CollectorKind, DATA_FLAGS, DATA_RANGE_X, DATA_RANGE_Y, DATA_RANGE_Z,
    FILTER_SLOTS, FLAG_DURABILITY, FLAG_WHITELIST, FLAG_SHOW_AREA,
};
use mod_api::*;

pub const BASIC_MENU_ID: &str = "itemcollectors:basic_collector";
pub const ADVANCED_MENU_ID: &str = "itemcollectors:advanced_collector";

const SCREEN_W: f32 = 176.0;
const BASIC_H: f32 = 98.0;
const ADVANCED_H: f32 = 214.0;

// Clean-room palette: dark obsidian slate with emerald/cyan accents.
const BG_PANEL: u32 = 0xFF1F2430;
const BG_BORDER: u32 = 0xFF3E4A61;
const BG_HEADER: u32 = 0xFF283142;
const BTN_BG: u32 = 0xFF344055;
const BTN_ACTIVE: u32 = 0xFF2A7B6F;
const BTN_OFF: u32 = 0xFF553A42;
const BTN_BORDER: u32 = 0xFF5A6B89;
const SLOT_BG: u32 = 0xFF141820;
const TEXT_MAIN: u32 = 0xFFEAF0F7;
const TEXT_DIM: u32 = 0xFFAAB8CC;
const TEXT_ACCENT: u32 = 0xFF5CD6C0;

// Layout rects [x, y, w, h] relative to screen origin.
const ROW_Y: [f32; 3] = [24.0, 42.0, 60.0];
const DEC_X: f32 = 58.0;
const VAL_X: f32 = 82.0;
const INC_X: f32 = 112.0;
const ARROW_W: f32 = 16.0;
const ARROW_H: f32 = 14.0;
const BTN_SHOW_AREA: [f32; 4] = [10.0, 78.0, 156.0, 14.0];
const BTN_WHITELIST: [f32; 4] = [132.0, 24.0, 34.0, 14.0];
const BTN_DURABILITY: [f32; 4] = [132.0, 42.0, 34.0, 14.0];
const FILTER_START: [f32; 2] = [8.0, 102.0];
const ADV_SHOW_AREA: [f32; 4] = [10.0, 77.0, 156.0, 13.0];

fn hit(at: [f32; 2], rect: [f32; 4]) -> bool {
    at[0] >= rect[0]
        && at[0] < rect[0] + rect[2]
        && at[1] >= rect[1]
        && at[1] < rect[1] + rect[3]
}

fn draw_button(draw: &mut dyn DrawContext, rect: [f32; 4], bg: u32, label: &str) {
    draw.fill(rect, BTN_BORDER);
    draw.fill([rect[0] + 1.0, rect[1] + 1.0, rect[2] - 2.0, rect[3] - 2.0], bg);
    let tx = rect[0] + (rect[2] - label.len() as f32 * 5.0).max(4.0) * 0.5;
    draw.text(label, [tx, rect[1] + 3.0], TEXT_MAIN, true);
}

/// Build the Horizon `Screen` layout for a basic collector (no inventory/filter slots).
pub fn basic_screen() -> Screen {
    Screen { armor_x: 0.0, armor_y: 0.0, offhand_x: 0.0, offhand_y: 0.0,
        width: SCREEN_W,
        height: BASIC_H,
        slots: Vec::new(),
        inventory_x: -1000.0,
        inventory_y: -1000.0,
        own_labels: true,
        own_background: true,
        recipe_book: None,
        recipe_book_toggle: None,
    }
}

/// Build the Horizon `Screen` layout for an advanced collector (9 filter slots + player inventory).
pub fn advanced_screen() -> Screen {
    let slots = (0..FILTER_SLOTS)
        .map(|i| Some([FILTER_START[0] + (i as f32) * 18.0, FILTER_START[1]]).map(|position| mod_api::ScreenSlot { position, no_item_icon: None }))
        .collect();
    Screen { armor_x: 0.0, armor_y: 0.0, offhand_x: 0.0, offhand_y: 0.0,
        width: SCREEN_W,
        height: ADVANCED_H,
        slots,
        inventory_x: 8.0,
        inventory_y: 132.0,
        own_labels: true,
        own_background: true,
        recipe_book: None,
        recipe_book_toggle: None,
    }
}

/// Draw either collector screen using synced `ContainerData` slots.
pub fn draw_screen(kind: CollectorKind, data: &[i32], draw: &mut dyn DrawContext, origin: [f32; 2]) {
    let h = if kind == CollectorKind::Advanced { ADVANCED_H } else { BASIC_H };
    let (ox, oy) = (origin[0], origin[1]);
    let r = |x: f32, y: f32, w: f32, hh: f32| [ox + x, oy + y, w, hh];

    draw.fill(r(0.0, 0.0, SCREEN_W, h), BG_BORDER);
    draw.fill(r(2.0, 2.0, SCREEN_W - 4.0, h - 4.0), BG_PANEL);
    draw.fill(r(2.0, 2.0, SCREEN_W - 4.0, 18.0), BG_HEADER);

    let title = if kind == CollectorKind::Advanced {
        "Advanced Item Collector"
    } else {
        "Basic Item Collector"
    };
    draw.text(title, [ox + 8.0, oy + 7.0], TEXT_ACCENT, true);

    let rx = data.get(DATA_RANGE_X).copied().unwrap_or(3);
    let ry = data.get(DATA_RANGE_Y).copied().unwrap_or(3);
    let rz = data.get(DATA_RANGE_Z).copied().unwrap_or(3);
    let flags = data.get(DATA_FLAGS).copied().unwrap_or(0);
    let whitelist = (flags & FLAG_WHITELIST) != 0;
    let durability = (flags & FLAG_DURABILITY) != 0;
    let show_area = (flags & FLAG_SHOW_AREA) != 0;

    let rows = [("X Range", rx), ("Y Range", ry), ("Z Range", rz)];
    for (idx, (label, val)) in rows.iter().enumerate() {
        let y = ROW_Y[idx];
        draw.text(label, [ox + 10.0, oy + y + 3.0], TEXT_DIM, true);
        draw_button(draw, r(DEC_X, y, ARROW_W, ARROW_H), BTN_BG, "-");
        let val_s = val.to_string();
        draw.text(&val_s, [ox + VAL_X + 4.0, oy + y + 3.0], TEXT_MAIN, true);
        draw_button(draw, r(INC_X, y, ARROW_W, ARROW_H), BTN_BG, "+");
    }

    let area_rect = if kind == CollectorKind::Advanced {
        ADV_SHOW_AREA
    } else {
        BTN_SHOW_AREA
    };
    draw_button(
        draw,
        r(area_rect[0], area_rect[1], area_rect[2], area_rect[3]),
        if show_area { BTN_ACTIVE } else { BTN_BG },
        if show_area { "Show Area: ON" } else { "Show Area: OFF" },
    );

    if kind == CollectorKind::Advanced {
        draw_button(
            draw,
            r(BTN_WHITELIST[0], BTN_WHITELIST[1], BTN_WHITELIST[2], BTN_WHITELIST[3]),
            if whitelist { BTN_ACTIVE } else { BTN_OFF },
            if whitelist { "WL" } else { "BL" },
        );
        draw_button(
            draw,
            r(BTN_DURABILITY[0], BTN_DURABILITY[1], BTN_DURABILITY[2], BTN_DURABILITY[3]),
            if durability { BTN_ACTIVE } else { BTN_OFF },
            if durability { "NBT" } else { "ANY" },
        );
        draw.text("Filter", [ox + 8.0, oy + 93.0], TEXT_DIM, false);
        for i in 0..FILTER_SLOTS {
            let sx = ox + FILTER_START[0] + (i as f32) * 18.0;
            let sy = oy + FILTER_START[1];
            draw.fill([sx - 1.0, sy - 1.0, 18.0, 18.0], BTN_BORDER);
            draw.fill([sx, sy, 16.0, 16.0], SLOT_BG);
        }
        draw.text("Inventory", [ox + 8.0, oy + 123.0], TEXT_DIM, false);
    }
}

/// Map a screen-local click coordinate to a menu button ID for server execution.
pub fn click_button(kind: CollectorKind, at: [f32; 2]) -> Option<i32> {
    let axes = [Axis::X, Axis::Y, Axis::Z];
    for (idx, axis) in axes.iter().enumerate() {
        let y = ROW_Y[idx];
        if hit(at, [DEC_X, y, ARROW_W, ARROW_H]) {
            return Some(CollectorAction::AdjustRange(*axis, -1).to_button_id());
        }
        if hit(at, [INC_X, y, ARROW_W, ARROW_H]) {
            return Some(CollectorAction::AdjustRange(*axis, 1).to_button_id());
        }
    }
    let area_rect = if kind == CollectorKind::Advanced {
        ADV_SHOW_AREA
    } else {
        BTN_SHOW_AREA
    };
    if hit(at, area_rect) {
        return Some(CollectorAction::ToggleShowArea.to_button_id());
    }
    if kind == CollectorKind::Advanced {
        if hit(at, BTN_WHITELIST) {
            return Some(CollectorAction::ToggleWhitelist.to_button_id());
        }
        if hit(at, BTN_DURABILITY) {
            return Some(CollectorAction::ToggleDurability.to_button_id());
        }
    }
    None
}
