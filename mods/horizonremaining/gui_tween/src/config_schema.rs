// SPDX-License-Identifier: MIT
//! Declarative schema, draft state, formatting, and preset logic for the GUI Tween settings UI.
//!
//! This module is shared between the native settings registration (`native_lib.rs`) and the
//! custom Horizon settings screen (`config_screen_native.rs`), keeping every key, range, default,
//! tooltip, and preset in one place.

use crate::{
    ease::Ease,
    settings::{Settings, StylePreset},
};

/// Logical category headers rendered in the custom settings screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    General,
    Window,
    Items,
    Motion,
    Hotbar,
    Hud,
    Chat,
    BossBar,
}

impl Category {
    pub const fn title(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Window => "Window",
            Self::Items => "Items",
            Self::Motion => "Container Motion",
            Self::Hotbar => "Hotbar",
            Self::Hud => "HUD",
            Self::Chat => "Chat",
            Self::BossBar => "Boss Bar",
        }
    }
}

/// Display unit suffix for numeric sliders.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Plain,
    Px,
    Ticks,
    Scale,
    Degrees,
}

/// Control type and metadata for a single setting entry.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EntryKind {
    Toggle {
        default: bool,
    },
    Range {
        min: f32,
        max: f32,
        step: f32,
        default: f32,
        unit: Unit,
    },
    Ease {
        default: Ease,
    },
    Style,
    ResetAll,
}

/// Metadata for a single setting row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Entry {
    pub category: Category,
    pub key: &'static str,
    pub label: &'static str,
    pub tooltip: &'static str,
    pub kind: EntryKind,
}

const fn toggle(
    category: Category,
    key: &'static str,
    label: &'static str,
    default: bool,
    tooltip: &'static str,
) -> Entry {
    Entry {
        category,
        key,
        label,
        tooltip,
        kind: EntryKind::Toggle { default },
    }
}

#[allow(clippy::too_many_arguments)]
const fn range(
    category: Category,
    key: &'static str,
    label: &'static str,
    min: f32,
    max: f32,
    step: f32,
    default: f32,
    unit: Unit,
    tooltip: &'static str,
) -> Entry {
    Entry {
        category,
        key,
        label,
        tooltip,
        kind: EntryKind::Range {
            min,
            max,
            step,
            default,
            unit,
        },
    }
}

const fn ease(
    category: Category,
    key: &'static str,
    label: &'static str,
    default: Ease,
    tooltip: &'static str,
) -> Entry {
    Entry {
        category,
        key,
        label,
        tooltip,
        kind: EntryKind::Ease { default },
    }
}

/// Returns the ordered list of all GUI Tween settings, grouped by category.
#[allow(clippy::too_many_lines)]
pub fn entries() -> Vec<Entry> {
    let d = Settings::default();
    vec![
        // ---- General --------------------------------------------------------
        toggle(
            Category::General,
            "enable",
            "Enable GUI Tween",
            d.enable,
            "Master switch for all GUI Tween animations (default: ON).",
        ),
        Entry {
            category: Category::General,
            key: "style",
            label: "Style preset",
            tooltip: "Applies a GUI Tween 3.4.2 preset immediately: Default, Simple (minimal motion), or Complete (enables close animation).",
            kind: EntryKind::Style,
        },
        Entry {
            category: Category::General,
            key: "reset_defaults",
            label: "Reset all settings",
            tooltip: "Restore every GUI Tween setting in the current draft to the 3.4.2 defaults.",
            kind: EntryKind::ResetAll,
        },
        toggle(
            Category::General,
            "debug_window",
            "Debug overlay",
            d.debug_window,
            "Show container screen ID and red slot indices over open inventories (default: OFF).",
        ),
        // ---- Window ---------------------------------------------------------
        toggle(
            Category::Window,
            "window_open",
            "Open animation",
            d.window_open,
            "Slide and fade container screens when opening (default: ON).",
        ),
        range(
            Category::Window,
            "window_move_x",
            "Open offset X",
            -300.0,
            300.0,
            5.0,
            d.window_move_x,
            Unit::Px,
            "Horizontal starting offset on open in GUI px (default: 0).",
        ),
        range(
            Category::Window,
            "window_move_y",
            "Open offset Y",
            -300.0,
            300.0,
            5.0,
            d.window_move_y,
            Unit::Px,
            "Vertical starting offset on open in GUI px (default: 50).",
        ),
        range(
            Category::Window,
            "window_duration",
            "Open duration",
            0.0,
            40.0,
            1.0,
            d.window_move_duration,
            Unit::Ticks,
            "Open slide duration in ticks (default: 6).",
        ),
        ease(
            Category::Window,
            "window_move_ease",
            "Open move ease",
            d.window_move_ease,
            "Easing curve for window open slide (default: OutBack).",
        ),
        range(
            Category::Window,
            "window_gradient_duration",
            "Open fade ticks",
            0.0,
            40.0,
            1.0,
            d.window_gradient_duration,
            Unit::Ticks,
            "Open fade-in duration in ticks (default: 8).",
        ),
        ease(
            Category::Window,
            "window_gradient_ease",
            "Open fade ease",
            d.window_gradient_ease,
            "Easing curve for window open fade (default: InOutSine).",
        ),
        toggle(
            Category::Window,
            "window_close",
            "Close animation",
            d.window_close,
            "Play ghost slide-out on close without blocking WASD or camera input (default: OFF).",
        ),
        range(
            Category::Window,
            "close_move_x",
            "Close offset X",
            -600.0,
            600.0,
            10.0,
            d.close_move_x,
            Unit::Px,
            "Horizontal end offset on close in GUI px (default: 0).",
        ),
        range(
            Category::Window,
            "close_move_y",
            "Close offset Y",
            -600.0,
            600.0,
            10.0,
            d.close_move_y,
            Unit::Px,
            "Vertical end offset on close in GUI px (default: 300).",
        ),
        range(
            Category::Window,
            "close_move_duration",
            "Close duration",
            0.0,
            40.0,
            1.0,
            d.close_move_duration,
            Unit::Ticks,
            "Close slide duration in ticks (default: 6).",
        ),
        ease(
            Category::Window,
            "close_move_ease",
            "Close move ease",
            d.close_move_ease,
            "Easing curve for window close slide (default: InOutSine).",
        ),
        range(
            Category::Window,
            "close_gradient_duration",
            "Close fade ticks",
            0.0,
            40.0,
            1.0,
            d.close_gradient_duration,
            Unit::Ticks,
            "Close fade-out duration in ticks (default: 8).",
        ),
        ease(
            Category::Window,
            "close_gradient_ease",
            "Close fade ease",
            d.close_gradient_ease,
            "Easing curve for window close fade (default: InOutSine).",
        ),
        toggle(
            Category::Window,
            "screen_inventory",
            "Animate containers",
            d.screen_inventory,
            "Animate player inventory, chests, furnaces, crafting tables, anvils and trading (default: ON).",
        ),
        toggle(
            Category::Window,
            "screen_creative",
            "Animate creative",
            d.screen_creative,
            "Animate the Creative mode inventory screen (default: ON).",
        ),
        // ---- Items ----------------------------------------------------------
        toggle(
            Category::Items,
            "tooltip",
            "Tooltip fade",
            d.tooltip,
            "Fade item tooltip text in when hovering a slot (default: ON).",
        ),
        range(
            Category::Items,
            "tooltip_duration",
            "Tooltip ticks",
            0.0,
            40.0,
            1.0,
            d.tooltip_duration,
            Unit::Ticks,
            "Tooltip text fade duration in ticks (default: 6).",
        ),
        ease(
            Category::Items,
            "tooltip_ease",
            "Tooltip ease",
            d.tooltip_ease,
            "Easing curve for tooltip fade (default: OutCirc).",
        ),
        toggle(
            Category::Items,
            "hover",
            "Hover scale",
            d.hover,
            "Smoothly enlarge hovered slot items (default: ON).",
        ),
        range(
            Category::Items,
            "hover_duration",
            "Hover ticks",
            0.0,
            40.0,
            0.5,
            d.hover_duration,
            Unit::Ticks,
            "Hover zoom duration in ticks (default: 4).",
        ),
        ease(
            Category::Items,
            "hover_ease",
            "Hover ease",
            d.hover_ease,
            "Easing curve for hover scale (default: InOutSine).",
        ),
        range(
            Category::Items,
            "hover_scale",
            "Hover scale max",
            1.0,
            2.0,
            0.05,
            d.hover_scale,
            Unit::Scale,
            "Maximum scale factor while hovering a slot (default: 1.2).",
        ),
        toggle(
            Category::Items,
            "click",
            "Click pulse",
            d.click,
            "Play a scale pulse on the carried stack when clicking slots (default: ON).",
        ),
        range(
            Category::Items,
            "click_scale",
            "Carried scale",
            1.0,
            2.0,
            0.05,
            d.click_scale,
            Unit::Scale,
            "Scale of carried and flying items when hover is enabled (default: 1.2).",
        ),
        range(
            Category::Items,
            "click_strength",
            "Click strength",
            0.0,
            1.0,
            0.05,
            d.click_strength,
            Unit::Plain,
            "Click pulse amplitude (default: 0.2).",
        ),
        range(
            Category::Items,
            "click_duration",
            "Click ticks",
            0.0,
            40.0,
            1.0,
            d.click_duration,
            Unit::Ticks,
            "Click pulse duration in ticks (default: 5).",
        ),
        toggle(
            Category::Items,
            "drag",
            "Drag sway",
            d.drag,
            "Tilt the carried item with spring physics as the cursor moves (default: ON).",
        ),
        range(
            Category::Items,
            "drag_max_angle",
            "Drag max angle",
            0.0,
            90.0,
            1.0,
            d.drag_params.max_angle,
            Unit::Degrees,
            "Maximum sway angle in degrees (default: 15).",
        ),
        range(
            Category::Items,
            "drag_sensitivity",
            "Drag sensitivity",
            0.0,
            50.0,
            0.5,
            d.drag_params.sensitivity,
            Unit::Plain,
            "Pointer speed sensitivity for drag sway (default: 8).",
        ),
        range(
            Category::Items,
            "drag_stiffness",
            "Drag stiffness",
            1.0,
            100.0,
            1.0,
            d.drag_params.stiffness,
            Unit::Plain,
            "Spring stiffness for drag return (default: 26).",
        ),
        range(
            Category::Items,
            "drag_damping",
            "Drag damping",
            0.05,
            1.0,
            0.05,
            d.drag_params.damping,
            Unit::Plain,
            "Spring damping ratio for drag sway (default: 0.25).",
        ),
        toggle(
            Category::Items,
            "output",
            "Output bounce",
            d.output,
            "Pop-in and add pulse on crafting, furnace, anvil and trade results (default: ON).",
        ),
        range(
            Category::Items,
            "output_duration",
            "Output ticks",
            0.0,
            40.0,
            1.0,
            d.output_duration,
            Unit::Ticks,
            "Output slot bounce duration in ticks (default: 5).",
        ),
        ease(
            Category::Items,
            "output_ease",
            "Output ease",
            d.output_ease,
            "Easing curve for output creation pop-in (default: OutBack).",
        ),
        // ---- Container Motion -----------------------------------------------
        toggle(
            Category::Motion,
            "item_move",
            "Item flight",
            d.items.move_item,
            "Fly items between slots on shift-click, number swap and double-click collect (default: ON).",
        ),
        range(
            Category::Motion,
            "item_move_duration",
            "Flight ticks",
            0.0,
            40.0,
            0.5,
            d.items.move_duration,
            Unit::Ticks,
            "Duration of flying item travel in ticks (default: 6).",
        ),
        ease(
            Category::Motion,
            "item_move_ease",
            "Flight ease",
            d.items.move_ease,
            "Easing curve for item flight trajectory (default: InOutSine).",
        ),
        toggle(
            Category::Motion,
            "item_finish",
            "Arrival punch",
            d.items.finish,
            "Punch destination stack when a flying item merges onto it (default: ON).",
        ),
        range(
            Category::Motion,
            "item_finish_strength",
            "Arrival strength",
            0.0,
            1.0,
            0.05,
            d.items.finish_strength,
            Unit::Plain,
            "Arrival punch amplitude (default: 0.2).",
        ),
        range(
            Category::Motion,
            "item_finish_duration",
            "Arrival ticks",
            0.0,
            40.0,
            0.5,
            d.items.finish_duration,
            Unit::Ticks,
            "Arrival punch duration in ticks (default: 6).",
        ),
        toggle(
            Category::Motion,
            "item_pickup",
            "Place pulse",
            d.items.pickup,
            "Smoothly shrink items from carried scale when placed into a slot (default: ON).",
        ),
        range(
            Category::Motion,
            "item_pickup_duration",
            "Place ticks",
            0.0,
            40.0,
            0.5,
            d.items.pickup_duration,
            Unit::Ticks,
            "Place pulse duration in ticks (default: 4).",
        ),
        ease(
            Category::Motion,
            "item_pickup_ease",
            "Place ease",
            d.items.pickup_ease,
            "Easing curve for place pulse (default: InOutSine).",
        ),
        toggle(
            Category::Motion,
            "item_quick",
            "Quick-craft pulse",
            d.items.quick,
            "Pulse slots filled by drag-splitting a stack (default: ON).",
        ),
        range(
            Category::Motion,
            "item_quick_duration",
            "Quick-craft ticks",
            0.0,
            40.0,
            0.5,
            d.items.quick_duration,
            Unit::Ticks,
            "Quick-craft pulse duration in ticks (default: 4).",
        ),
        toggle(
            Category::Motion,
            "item_same",
            "Same-item shake",
            d.items.same_item,
            "Periodically shake matching items in slots while carrying a stack (default: ON).",
        ),
        range(
            Category::Motion,
            "item_same_delay",
            "Shake delay",
            0.0,
            60.0,
            1.0,
            d.items.same_item_delay,
            Unit::Ticks,
            "Delay before matching items start shaking in ticks (default: 8).",
        ),
        range(
            Category::Motion,
            "item_same_duration",
            "Shake ticks",
            0.0,
            60.0,
            1.0,
            d.items.same_item_shake_duration,
            Unit::Ticks,
            "Duration of each shake burst in ticks (default: 8).",
        ),
        range(
            Category::Motion,
            "item_same_wait",
            "Shake pause",
            0.0,
            100.0,
            1.0,
            d.items.same_item_shake_wait,
            Unit::Ticks,
            "Pause between shake bursts in ticks (default: 20).",
        ),
        range(
            Category::Motion,
            "item_same_strength",
            "Shake strength",
            0.0,
            10.0,
            0.1,
            d.items.same_item_shake_strength,
            Unit::Px,
            "Shake amplitude in GUI px (default: 1.5).",
        ),
        range(
            Category::Motion,
            "item_same_frequency",
            "Shake frequency",
            0.1,
            20.0,
            0.1,
            d.items.same_item_shake_frequency,
            Unit::Plain,
            "Shake oscillation frequency (default: 1.0).",
        ),
        // ---- Hotbar ---------------------------------------------------------
        toggle(
            Category::Hotbar,
            "hud_zoom",
            "Held item zoom",
            d.hud_zoom,
            "Enlarge the newly selected hotbar slot item (default: ON).",
        ),
        toggle(
            Category::Hotbar,
            "hud_zoom_rewind",
            "Zoom rewind",
            d.hud_zoom_rewind,
            "Rewind an interrupted zoom smoothly instead of snapping (default: OFF).",
        ),
        range(
            Category::Hotbar,
            "hud_zoom_in_duration",
            "Zoom-in ticks",
            0.0,
            40.0,
            0.5,
            d.hud.zoom_in_duration,
            Unit::Ticks,
            "Zoom-in duration in ticks (default: 8).",
        ),
        ease(
            Category::Hotbar,
            "hud_zoom_in_ease",
            "Zoom-in ease",
            d.hud.zoom_in_ease,
            "Easing curve for hotbar zoom-in (default: OutQuint).",
        ),
        range(
            Category::Hotbar,
            "hud_zoom_scale",
            "Zoom scale",
            1.0,
            3.0,
            0.05,
            d.hud.zoom_scale,
            Unit::Scale,
            "Peak scale of selected hotbar item (default: 1.4).",
        ),
        range(
            Category::Hotbar,
            "hud_zoom_out_duration",
            "Zoom-out ticks",
            0.0,
            40.0,
            0.5,
            d.hud.zoom_out_duration,
            Unit::Ticks,
            "Zoom-out duration in ticks (default: 2).",
        ),
        ease(
            Category::Hotbar,
            "hud_zoom_out_ease",
            "Zoom-out ease",
            d.hud.zoom_out_ease,
            "Easing curve for hotbar zoom-out (default: OutQuart).",
        ),
        toggle(
            Category::Hotbar,
            "hud_name",
            "Item name anim",
            d.hud_name,
            "Slide and fade the selected item name above the hotbar (default: ON).",
        ),
        range(
            Category::Hotbar,
            "hud_name_move_duration",
            "Name move ticks",
            0.0,
            40.0,
            0.5,
            d.hud.name_move_duration,
            Unit::Ticks,
            "Item name slide duration in ticks (default: 4).",
        ),
        range(
            Category::Hotbar,
            "hud_name_move_y",
            "Name offset Y",
            -50.0,
            50.0,
            1.0,
            d.hud.name_move_y,
            Unit::Px,
            "Item name vertical slide offset in GUI px (default: 5).",
        ),
        ease(
            Category::Hotbar,
            "hud_name_move_ease",
            "Name move ease",
            d.hud.name_move_ease,
            "Easing curve for item name slide (default: InOutSine).",
        ),
        range(
            Category::Hotbar,
            "hud_name_alpha_duration",
            "Name fade ticks",
            0.0,
            40.0,
            0.5,
            d.hud.name_alpha_duration,
            Unit::Ticks,
            "Item name fade duration in ticks (default: 6).",
        ),
        ease(
            Category::Hotbar,
            "hud_name_alpha_ease",
            "Name fade ease",
            d.hud.name_alpha_ease,
            "Easing curve for item name fade (default: InOutSine).",
        ),
        toggle(
            Category::Hotbar,
            "hud_selector",
            "Selector glide",
            d.hud_selector,
            "Smoothly glide the hotbar selection frame (yields automatically to Smooth Scrolling; default: ON).",
        ),
        range(
            Category::Hotbar,
            "hud_selector_speed",
            "Selector speed",
            0.1,
            10.0,
            0.1,
            d.hud.selector_speed,
            Unit::Plain,
            "Hotbar selector glide speed factor (default: 1.5).",
        ),
        toggle(
            Category::Hotbar,
            "hud_attack",
            "Attack swing",
            d.hud_attack,
            "Rotate the held hotbar icon clockwise on attack (default: ON).",
        ),
        range(
            Category::Hotbar,
            "hud_attack_angle",
            "Attack angle",
            0.0,
            90.0,
            1.0,
            d.hud.attack_max_angle,
            Unit::Degrees,
            "Peak attack rotation angle in degrees (default: 15).",
        ),
        toggle(
            Category::Hotbar,
            "hud_use",
            "Item use pulse",
            d.hud_use,
            "Scale pulse when using blocks, food, bows or shields (default: ON).",
        ),
        range(
            Category::Hotbar,
            "hud_use_strength",
            "Use strength",
            0.0,
            1.0,
            0.05,
            d.hud.use_strength,
            Unit::Plain,
            "Item use scale pulse amplitude (default: 0.2).",
        ),
        toggle(
            Category::Hotbar,
            "hud_lack",
            "Empty slot shake",
            d.hud_lack,
            "Shake the hotbar selector when switching to an empty slot (default: ON).",
        ),
        range(
            Category::Hotbar,
            "hud_lack_duration",
            "Empty shake ticks",
            0.0,
            40.0,
            0.5,
            d.hud.lack_duration,
            Unit::Ticks,
            "Empty-slot shake duration in ticks (default: 8).",
        ),
        range(
            Category::Hotbar,
            "hud_lack_strength",
            "Empty shake px",
            0.0,
            20.0,
            0.1,
            d.hud.lack_shake_strength,
            Unit::Px,
            "Empty-slot shake amplitude in GUI px (default: 3.0).",
        ),
        // ---- HUD ------------------------------------------------------------
        toggle(
            Category::Hud,
            "hud_experience",
            "Experience pop",
            d.hud_experience,
            "Pop and ease the experience level number when leveling up (default: ON).",
        ),
        range(
            Category::Hud,
            "hud_exp_duration",
            "Exp pop ticks",
            0.0,
            40.0,
            0.5,
            d.hud.exp_duration,
            Unit::Ticks,
            "Experience level animation duration in ticks (default: 4).",
        ),
        ease(
            Category::Hud,
            "hud_exp_ease",
            "Exp pop ease",
            d.hud.exp_ease,
            "Easing curve for experience level pop (default: OutBack).",
        ),
        range(
            Category::Hud,
            "hud_exp_scale",
            "Exp start scale",
            1.0,
            10.0,
            0.25,
            d.hud.exp_scale,
            Unit::Scale,
            "Starting scale factor for experience level pop (default: 4.0).",
        ),
        toggle(
            Category::Hud,
            "hud_armor",
            "Armor feedback",
            d.hud_armor,
            "Pop armor icons when equipping and shake them when removing (default: ON).",
        ),
        range(
            Category::Hud,
            "hud_armor_duration",
            "Armor ticks",
            0.0,
            40.0,
            0.5,
            d.hud.armor_duration,
            Unit::Ticks,
            "Armor bar feedback duration in ticks (default: 4).",
        ),
        range(
            Category::Hud,
            "hud_armor_up_scale",
            "Armor equip scale",
            1.0,
            4.0,
            0.1,
            d.hud.armor_up_scale,
            Unit::Scale,
            "Scale factor when armor points increase (default: 1.5).",
        ),
        ease(
            Category::Hud,
            "hud_armor_up_ease",
            "Armor equip ease",
            d.hud.armor_up_ease,
            "Easing curve when armor points increase (default: InOutSine).",
        ),
        range(
            Category::Hud,
            "hud_armor_down_strength",
            "Armor remove px",
            0.0,
            20.0,
            0.1,
            d.hud.armor_down_strength,
            Unit::Px,
            "Shake amplitude in GUI px when armor points decrease (default: 3.0).",
        ),
        // ---- Chat -----------------------------------------------------------
        toggle(
            Category::Chat,
            "chat_open",
            "Open animation",
            d.overlay.chat_open,
            "Slide and fade the chat input bar when opening chat (default: ON).",
        ),
        toggle(
            Category::Chat,
            "chat_close",
            "Close animation",
            d.overlay.chat_close,
            "Slide and fade out the chat input bar when closing chat (default: ON).",
        ),
        range(
            Category::Chat,
            "chat_close_speed",
            "Close speed",
            0.0,
            5.0,
            0.1,
            d.overlay.chat_close_speed,
            Unit::Plain,
            "Speed multiplier for closing chat bar (default: 1.2).",
        ),
        range(
            Category::Chat,
            "chat_move",
            "Panel move ticks",
            0.0,
            40.0,
            0.5,
            d.overlay.chat_move,
            Unit::Ticks,
            "Chat input slide duration in ticks (default: 4).",
        ),
        ease(
            Category::Chat,
            "chat_move_ease",
            "Panel move ease",
            d.overlay.chat_move_ease,
            "Easing curve for chat input slide (default: InOutSine).",
        ),
        range(
            Category::Chat,
            "chat_fade",
            "Panel fade ticks",
            0.0,
            40.0,
            0.5,
            d.overlay.chat_fade,
            Unit::Ticks,
            "Chat input fade duration in ticks (default: 6).",
        ),
        ease(
            Category::Chat,
            "chat_fade_ease",
            "Panel fade ease",
            d.overlay.chat_fade_ease,
            "Easing curve for chat input fade (default: InOutSine).",
        ),
        toggle(
            Category::Chat,
            "chat_message",
            "Message slide-in",
            d.overlay.chat_message,
            "Slide and fade incoming chat messages (yields to Smooth Scrolling; default: ON).",
        ),
        range(
            Category::Chat,
            "message_move",
            "Message move ticks",
            0.0,
            40.0,
            0.5,
            d.overlay.message_move,
            Unit::Ticks,
            "Incoming message slide duration in ticks (default: 4).",
        ),
        ease(
            Category::Chat,
            "message_move_ease",
            "Message move ease",
            d.overlay.message_move_ease,
            "Easing curve for incoming message slide (default: InOutSine).",
        ),
        range(
            Category::Chat,
            "message_fade",
            "Message fade ticks",
            0.0,
            40.0,
            0.5,
            d.overlay.message_fade,
            Unit::Ticks,
            "Incoming message fade duration in ticks (default: 6).",
        ),
        ease(
            Category::Chat,
            "message_fade_ease",
            "Message fade ease",
            d.overlay.message_fade_ease,
            "Easing curve for incoming message fade (default: InOutSine).",
        ),
        // ---- Boss Bar -------------------------------------------------------
        toggle(
            Category::BossBar,
            "boss_show",
            "Show animation",
            d.overlay.boss_show,
            "Expand boss bar and fade in its title when appearing (default: ON).",
        ),
        range(
            Category::BossBar,
            "boss_show_move",
            "Show scale ticks",
            0.0,
            40.0,
            0.5,
            d.overlay.boss_show_move,
            Unit::Ticks,
            "Boss bar expand duration in ticks (default: 10).",
        ),
        ease(
            Category::BossBar,
            "boss_show_ease",
            "Show scale ease",
            d.overlay.boss_show_ease,
            "Easing curve for boss bar expand (default: InOutSine).",
        ),
        range(
            Category::BossBar,
            "boss_show_fade",
            "Show fade ticks",
            0.0,
            40.0,
            0.5,
            d.overlay.boss_show_fade,
            Unit::Ticks,
            "Boss title fade-in duration in ticks (default: 10).",
        ),
        ease(
            Category::BossBar,
            "boss_show_fade_ease",
            "Show fade ease",
            d.overlay.boss_show_fade_ease,
            "Easing curve for boss title fade-in (default: InOutSine).",
        ),
        toggle(
            Category::BossBar,
            "boss_hide",
            "Hide animation",
            d.overlay.boss_hide,
            "Shrink boss bar and fade out its title when disappearing (default: ON).",
        ),
        range(
            Category::BossBar,
            "boss_hide_move",
            "Hide scale ticks",
            0.0,
            40.0,
            0.5,
            d.overlay.boss_hide_move,
            Unit::Ticks,
            "Boss bar shrink duration in ticks (default: 6).",
        ),
        ease(
            Category::BossBar,
            "boss_hide_ease",
            "Hide scale ease",
            d.overlay.boss_hide_ease,
            "Easing curve for boss bar shrink (default: InOutSine).",
        ),
        range(
            Category::BossBar,
            "boss_hide_fade",
            "Hide fade ticks",
            0.0,
            40.0,
            0.5,
            d.overlay.boss_hide_fade,
            Unit::Ticks,
            "Boss title fade-out duration in ticks (default: 6).",
        ),
        ease(
            Category::BossBar,
            "boss_hide_fade_ease",
            "Hide fade ease",
            d.overlay.boss_hide_fade_ease,
            "Easing curve for boss title fade-out (default: InOutSine).",
        ),
        toggle(
            Category::BossBar,
            "boss_shake",
            "Hurt shake",
            d.overlay.boss_shake,
            "Shake the boss bar when the boss loses health (default: ON).",
        ),
        range(
            Category::BossBar,
            "boss_shake_duration",
            "Shake ticks",
            0.0,
            40.0,
            0.5,
            d.overlay.boss_shake_duration,
            Unit::Ticks,
            "Boss hurt shake duration in ticks (default: 4).",
        ),
        range(
            Category::BossBar,
            "boss_shake_strength",
            "Shake strength px",
            0.0,
            20.0,
            0.1,
            d.overlay.boss_shake_strength,
            Unit::Px,
            "Boss hurt shake amplitude in GUI px (default: 1.5).",
        ),
    ]
}

/// Live value held inside an in-progress settings screen draft.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Value {
    Bool(bool),
    Float(f32),
    Ease(Ease),
    Style(StylePreset),
    Action,
}

/// Editable buffer backing the custom settings screen.
#[derive(Clone, Debug)]
pub struct Draft {
    entries: Vec<Entry>,
    values: Vec<Value>,
}

impl Draft {
    /// Creates a draft populated from a key-value reader (e.g. `game.stored_setting`).
    pub fn from_reader(read: impl Fn(&str) -> Option<String>) -> Self {
        let entries = entries();
        let values = entries
            .iter()
            .map(|entry| parse_entry_value(*entry, read(entry.key).as_deref()))
            .collect();
        Self { entries, values }
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn value(&self, index: usize) -> Value {
        self.values[index]
    }

    /// Returns `true` when the entry at `index` already equals its 3.4.2 default.
    pub fn is_default(&self, index: usize) -> bool {
        match (self.entries[index].kind, self.values[index]) {
            (EntryKind::Toggle { default }, Value::Bool(v)) => v == default,
            (EntryKind::Range { default, step, .. }, Value::Float(v)) => {
                (v - default).abs() < (step * 0.25).max(1e-4)
            }
            (EntryKind::Ease { default }, Value::Ease(v)) => v == default,
            (EntryKind::Style, Value::Style(v)) => v == StylePreset::Default,
            (EntryKind::ResetAll, _) => self
                .entries
                .iter()
                .enumerate()
                .all(|(i, e)| matches!(e.kind, EntryKind::ResetAll) || self.is_default(i)),
            _ => true,
        }
    }

    /// Resets a single row to its default value (or resets all rows for `ResetAll`).
    pub fn reset_entry(&mut self, index: usize) {
        match self.entries[index].kind {
            EntryKind::Toggle { default } => self.values[index] = Value::Bool(default),
            EntryKind::Range { default, .. } => self.values[index] = Value::Float(default),
            EntryKind::Ease { default } => self.values[index] = Value::Ease(default),
            EntryKind::Style => self.apply_style(StylePreset::Default),
            EntryKind::ResetAll => self.reset_all(),
        }
    }

    /// Restores every setting in the draft to GUI Tween 3.4.2 defaults.
    pub fn reset_all(&mut self) {
        self.apply_settings(&Settings::default(), StylePreset::Default);
    }

    /// Applies a `StylePreset` while preserving the master `enable` toggle.
    pub fn apply_style(&mut self, style: StylePreset) {
        let enable = self.bool_by_key("enable").unwrap_or(true);
        let preset = Settings::for_style(style, enable);
        self.apply_settings(&preset, style);
    }

    fn bool_by_key(&self, key: &str) -> Option<bool> {
        let idx = self.entries.iter().position(|e| e.key == key)?;
        match self.values[idx] {
            Value::Bool(v) => Some(v),
            _ => None,
        }
    }

    fn apply_settings(&mut self, s: &Settings, style: StylePreset) {
        for (i, entry) in self.entries.iter().enumerate() {
            self.values[i] = match entry.key {
                "enable" => Value::Bool(s.enable),
                "style" => Value::Style(style),
                "reset_defaults" => Value::Action,
                "debug_window" => Value::Bool(s.debug_window),
                "window_open" => Value::Bool(s.window_open),
                "window_move_x" => Value::Float(s.window_move_x),
                "window_move_y" => Value::Float(s.window_move_y),
                "window_duration" => Value::Float(s.window_move_duration),
                "window_move_ease" => Value::Ease(s.window_move_ease),
                "window_gradient_duration" => Value::Float(s.window_gradient_duration),
                "window_gradient_ease" => Value::Ease(s.window_gradient_ease),
                "window_close" => Value::Bool(s.window_close),
                "close_move_x" => Value::Float(s.close_move_x),
                "close_move_y" => Value::Float(s.close_move_y),
                "close_move_duration" => Value::Float(s.close_move_duration),
                "close_move_ease" => Value::Ease(s.close_move_ease),
                "close_gradient_duration" => Value::Float(s.close_gradient_duration),
                "close_gradient_ease" => Value::Ease(s.close_gradient_ease),
                "screen_inventory" => Value::Bool(s.screen_inventory),
                "screen_creative" => Value::Bool(s.screen_creative),
                "tooltip" => Value::Bool(s.tooltip),
                "tooltip_duration" => Value::Float(s.tooltip_duration),
                "tooltip_ease" => Value::Ease(s.tooltip_ease),
                "hover" => Value::Bool(s.hover),
                "hover_duration" => Value::Float(s.hover_duration),
                "hover_ease" => Value::Ease(s.hover_ease),
                "hover_scale" => Value::Float(s.hover_scale),
                "click" => Value::Bool(s.click),
                "click_scale" => Value::Float(s.click_scale),
                "click_strength" => Value::Float(s.click_strength),
                "click_duration" => Value::Float(s.click_duration),
                "drag" => Value::Bool(s.drag),
                "drag_max_angle" => Value::Float(s.drag_params.max_angle),
                "drag_sensitivity" => Value::Float(s.drag_params.sensitivity),
                "drag_stiffness" => Value::Float(s.drag_params.stiffness),
                "drag_damping" => Value::Float(s.drag_params.damping),
                "output" => Value::Bool(s.output),
                "output_duration" => Value::Float(s.output_duration),
                "output_ease" => Value::Ease(s.output_ease),
                "item_move" => Value::Bool(s.items.move_item),
                "item_move_duration" => Value::Float(s.items.move_duration),
                "item_move_ease" => Value::Ease(s.items.move_ease),
                "item_finish" => Value::Bool(s.items.finish),
                "item_finish_strength" => Value::Float(s.items.finish_strength),
                "item_finish_duration" => Value::Float(s.items.finish_duration),
                "item_pickup" => Value::Bool(s.items.pickup),
                "item_pickup_duration" => Value::Float(s.items.pickup_duration),
                "item_pickup_ease" => Value::Ease(s.items.pickup_ease),
                "item_quick" => Value::Bool(s.items.quick),
                "item_quick_duration" => Value::Float(s.items.quick_duration),
                "item_same" => Value::Bool(s.items.same_item),
                "item_same_delay" => Value::Float(s.items.same_item_delay),
                "item_same_duration" => Value::Float(s.items.same_item_shake_duration),
                "item_same_wait" => Value::Float(s.items.same_item_shake_wait),
                "item_same_strength" => Value::Float(s.items.same_item_shake_strength),
                "item_same_frequency" => Value::Float(s.items.same_item_shake_frequency),
                "hud_zoom" => Value::Bool(s.hud_zoom),
                "hud_zoom_rewind" => Value::Bool(s.hud_zoom_rewind),
                "hud_zoom_in_duration" => Value::Float(s.hud.zoom_in_duration),
                "hud_zoom_in_ease" => Value::Ease(s.hud.zoom_in_ease),
                "hud_zoom_scale" => Value::Float(s.hud.zoom_scale),
                "hud_zoom_out_duration" => Value::Float(s.hud.zoom_out_duration),
                "hud_zoom_out_ease" => Value::Ease(s.hud.zoom_out_ease),
                "hud_name" => Value::Bool(s.hud_name),
                "hud_name_move_duration" => Value::Float(s.hud.name_move_duration),
                "hud_name_move_y" => Value::Float(s.hud.name_move_y),
                "hud_name_move_ease" => Value::Ease(s.hud.name_move_ease),
                "hud_name_alpha_duration" => Value::Float(s.hud.name_alpha_duration),
                "hud_name_alpha_ease" => Value::Ease(s.hud.name_alpha_ease),
                "hud_selector" => Value::Bool(s.hud_selector),
                "hud_selector_speed" => Value::Float(s.hud.selector_speed),
                "hud_attack" => Value::Bool(s.hud_attack),
                "hud_attack_angle" => Value::Float(s.hud.attack_max_angle),
                "hud_use" => Value::Bool(s.hud_use),
                "hud_use_strength" => Value::Float(s.hud.use_strength),
                "hud_lack" => Value::Bool(s.hud_lack),
                "hud_lack_duration" => Value::Float(s.hud.lack_duration),
                "hud_lack_strength" => Value::Float(s.hud.lack_shake_strength),
                "hud_experience" => Value::Bool(s.hud_experience),
                "hud_exp_duration" => Value::Float(s.hud.exp_duration),
                "hud_exp_ease" => Value::Ease(s.hud.exp_ease),
                "hud_exp_scale" => Value::Float(s.hud.exp_scale),
                "hud_armor" => Value::Bool(s.hud_armor),
                "hud_armor_duration" => Value::Float(s.hud.armor_duration),
                "hud_armor_up_scale" => Value::Float(s.hud.armor_up_scale),
                "hud_armor_up_ease" => Value::Ease(s.hud.armor_up_ease),
                "hud_armor_down_strength" => Value::Float(s.hud.armor_down_strength),
                "chat_open" => Value::Bool(s.overlay.chat_open),
                "chat_close" => Value::Bool(s.overlay.chat_close),
                "chat_close_speed" => Value::Float(s.overlay.chat_close_speed),
                "chat_move" => Value::Float(s.overlay.chat_move),
                "chat_move_ease" => Value::Ease(s.overlay.chat_move_ease),
                "chat_fade" => Value::Float(s.overlay.chat_fade),
                "chat_fade_ease" => Value::Ease(s.overlay.chat_fade_ease),
                "chat_message" => Value::Bool(s.overlay.chat_message),
                "message_move" => Value::Float(s.overlay.message_move),
                "message_move_ease" => Value::Ease(s.overlay.message_move_ease),
                "message_fade" => Value::Float(s.overlay.message_fade),
                "message_fade_ease" => Value::Ease(s.overlay.message_fade_ease),
                "boss_show" => Value::Bool(s.overlay.boss_show),
                "boss_show_move" => Value::Float(s.overlay.boss_show_move),
                "boss_show_ease" => Value::Ease(s.overlay.boss_show_ease),
                "boss_show_fade" => Value::Float(s.overlay.boss_show_fade),
                "boss_show_fade_ease" => Value::Ease(s.overlay.boss_show_fade_ease),
                "boss_hide" => Value::Bool(s.overlay.boss_hide),
                "boss_hide_move" => Value::Float(s.overlay.boss_hide_move),
                "boss_hide_ease" => Value::Ease(s.overlay.boss_hide_ease),
                "boss_hide_fade" => Value::Float(s.overlay.boss_hide_fade),
                "boss_hide_fade_ease" => Value::Ease(s.overlay.boss_hide_fade_ease),
                "boss_shake" => Value::Bool(s.overlay.boss_shake),
                "boss_shake_duration" => Value::Float(s.overlay.boss_shake_duration),
                "boss_shake_strength" => Value::Float(s.overlay.boss_shake_strength),
                _ => self.values[i],
            };
        }
    }

    /// Activates a button-based entry (`Toggle`, `Ease`, `Style`, `ResetAll`).
    /// For cyclic controls, `forward = true` advances and `forward = false` steps backwards.
    pub fn activate(&mut self, index: usize, forward: bool) {
        match (self.entries[index].kind, self.values[index]) {
            (EntryKind::Toggle { .. }, Value::Bool(v)) => {
                self.values[index] = Value::Bool(!v);
            }
            (EntryKind::Ease { .. }, Value::Ease(current)) => {
                let len = Ease::ALL.len();
                let pos = current as usize;
                let next = if forward {
                    (pos + 1) % len
                } else {
                    (pos + len - 1) % len
                };
                self.values[index] = Value::Ease(Ease::ALL[next]);
            }
            (EntryKind::Style, Value::Style(current)) => {
                let len = StylePreset::ALL.len();
                let pos = current as usize;
                let next = if forward {
                    (pos + 1) % len
                } else {
                    (pos + len - 1) % len
                };
                self.apply_style(StylePreset::ALL[next]);
            }
            (EntryKind::ResetAll, _) => {
                self.reset_all();
            }
            _ => {}
        }
    }

    /// Returns normalized `[0.0, 1.0]` slider position for range entries.
    pub fn slider_ratio(&self, index: usize) -> Option<f32> {
        match (self.entries[index].kind, self.values[index]) {
            (EntryKind::Range { min, max, .. }, Value::Float(v)) if max > min => {
                Some(((v - min) / (max - min)).clamp(0.0, 1.0))
            }
            _ => None,
        }
    }

    /// Sets a range entry from a normalized `[0.0, 1.0]` slider position, snapped to `step`.
    pub fn set_slider_ratio(&mut self, index: usize, ratio: f32) {
        let EntryKind::Range { min, max, step, .. } = self.entries[index].kind else {
            return;
        };
        let raw = min + ratio.clamp(0.0, 1.0) * (max - min);
        let snapped = snap_step(raw, min, max, step);
        self.values[index] = Value::Float(snapped);
    }

    /// Formats the label shown inside a setting button or slider.
    pub fn display_label(&self, index: usize) -> String {
        let entry = self.entries[index];
        match (entry.kind, self.values[index]) {
            (EntryKind::Toggle { .. }, Value::Bool(v)) => {
                format!("{}: {}", entry.label, if v { "ON" } else { "OFF" })
            }
            (EntryKind::Range { step, unit, .. }, Value::Float(v)) => {
                format!("{}: {}", entry.label, format_range(v, step, unit))
            }
            (EntryKind::Ease { .. }, Value::Ease(e)) => {
                format!("{}: {}", entry.label, e.name())
            }
            (EntryKind::Style, Value::Style(style)) => {
                format!("{}: {}", entry.label, style.name())
            }
            (EntryKind::ResetAll, _) => entry.label.to_owned(),
            _ => entry.label.to_owned(),
        }
    }

    /// Converts all draft values into `(key, value)` strings matching Horizon's mod setting store.
    pub fn to_storage_pairs(&self) -> Vec<(&'static str, String)> {
        self.entries
            .iter()
            .zip(self.values.iter())
            .map(|(entry, value)| {
                let raw = match *value {
                    Value::Bool(v) => if v { "true" } else { "false" }.to_owned(),
                    Value::Float(v) => format_storage_float(v),
                    Value::Ease(e) => (e as usize).to_string(),
                    Value::Style(s) => (s as usize).to_string(),
                    Value::Action => "false".to_owned(),
                };
                (entry.key, raw)
            })
            .collect()
    }
}

fn parse_entry_value(entry: Entry, raw: Option<&str>) -> Value {
    match entry.kind {
        EntryKind::Toggle { default } => {
            Value::Bool(raw.map_or(default, |s| s.trim() == "true"))
        }
        EntryKind::Range {
            min,
            max,
            step,
            default,
            ..
        } => {
            let parsed = raw
                .and_then(|s| s.trim().parse::<f32>().ok())
                .map_or(default, |v| snap_step(v, min, max, step));
            Value::Float(parsed)
        }
        EntryKind::Ease { default } => {
            let parsed = raw
                .and_then(|s| {
                    let trimmed = s.trim();
                    trimmed
                        .parse::<usize>()
                        .ok()
                        .and_then(Ease::from_index)
                        .or_else(|| Ease::from_name(trimmed))
                })
                .unwrap_or(default);
            Value::Ease(parsed)
        }
        EntryKind::Style => {
            let parsed = raw
                .and_then(|s| {
                    let trimmed = s.trim();
                    trimmed
                        .parse::<usize>()
                        .ok()
                        .and_then(StylePreset::from_index)
                        .or_else(|| StylePreset::from_name(trimmed))
                })
                .unwrap_or(StylePreset::Default);
            Value::Style(parsed)
        }
        EntryKind::ResetAll => Value::Action,
    }
}

fn snap_step(value: f32, min: f32, max: f32, step: f32) -> f32 {
    if step <= 0.0 {
        return value.clamp(min, max);
    }
    let steps = ((value - min) / step).round();
    let snapped = (min + steps * step).clamp(min, max);
    // Avoid negative zero (`-0.0`) after rounding around zero.
    if snapped.abs() < 1e-6 { 0.0 } else { snapped }
}

fn format_range(value: f32, step: f32, unit: Unit) -> String {
    let clean = if value.abs() < 1e-6 { 0.0 } else { value };
    let decimals = if step >= 1.0 {
        0
    } else if step >= 0.1 {
        1
    } else {
        2
    };
    let num = match decimals {
        0 => format!("{clean:.0}"),
        1 => format!("{clean:.1}"),
        _ => format!("{clean:.2}"),
    };
    match unit {
        Unit::Plain => num,
        Unit::Px => format!("{num} px"),
        Unit::Ticks => format!("{num} ticks"),
        Unit::Scale => format!("{num}x"),
        Unit::Degrees => format!("{num} deg"),
    }
}

fn format_storage_float(value: f32) -> String {
    let clean = if value.abs() < 1e-6 { 0.0 } else { value };
    // Round to 4 decimal places to strip IEEE-754 noise like `0.30000001`.
    let rounded = (f64::from(clean) * 10_000.0).round() / 10_000.0;
    format!("{rounded}")
}

/// Wraps `text` onto lines no wider than `max_width` using caller-provided width measurement.
pub fn wrap_lines(text: &str, max_width: f32, measure: impl Fn(&str) -> f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in text.split_whitespace() {
        if current.is_empty() {
            current.push_str(word);
            continue;
        }
        let candidate = format!("{current} {word}");
        if measure(&candidate) <= max_width {
            current = candidate;
        } else {
            lines.push(current);
            current = word.to_owned();
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_has_all_112_settings_and_no_settings_view() {
        let list = entries();
        assert_eq!(list.len(), 112);
        assert!(list.iter().all(|e| e.key != "settings_view"));
        assert!(list.iter().all(|e| e.key != "donation_link"));
        // Every key must be unique.
        let mut keys: Vec<&str> = list.iter().map(|e| e.key).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), list.len());
    }

    #[test]
    fn default_draft_reports_all_rows_default() {
        let draft = Draft::from_reader(|_| None);
        for i in 0..draft.entries().len() {
            assert!(
                draft.is_default(i),
                "entry {} should start at default",
                draft.entries()[i].key
            );
        }
    }

    #[test]
    fn style_preset_updates_window_close_and_resets_cleanly() {
        let mut draft = Draft::from_reader(|_| None);
        let style_idx = draft.entries().iter().position(|e| e.key == "style").unwrap();
        let close_idx = draft
            .entries()
            .iter()
            .position(|e| e.key == "window_close")
            .unwrap();
        assert_eq!(draft.value(close_idx), Value::Bool(false));

        // Default -> Simple -> Complete
        draft.activate(style_idx, true);
        assert_eq!(draft.value(style_idx), Value::Style(StylePreset::Simple));
        draft.activate(style_idx, true);
        assert_eq!(draft.value(style_idx), Value::Style(StylePreset::Complete));
        assert_eq!(draft.value(close_idx), Value::Bool(true));
        assert!(!draft.is_default(close_idx));

        // Single-row reset restores window_close without touching style.
        draft.reset_entry(close_idx);
        assert_eq!(draft.value(close_idx), Value::Bool(false));
        assert!(draft.is_default(close_idx));

        // Full reset restores everything.
        draft.reset_all();
        assert!(draft.is_default(style_idx));
    }

    #[test]
    fn slider_snaps_to_step_and_round_trips_storage() {
        let mut draft = Draft::from_reader(|_| None);
        let idx = draft
            .entries()
            .iter()
            .position(|e| e.key == "hover_scale")
            .unwrap();
        draft.set_slider_ratio(idx, 0.5);
        assert_eq!(draft.value(idx), Value::Float(1.5));
        assert_eq!(draft.display_label(idx), "Hover scale max: 1.50x");

        let pairs = draft.to_storage_pairs();
        let map: std::collections::HashMap<_, _> = pairs.into_iter().collect();
        let reloaded = Draft::from_reader(|k| map.get(k).cloned());
        assert_eq!(reloaded.value(idx), Value::Float(1.5));
    }

    #[test]
    fn wrap_lines_splits_long_tooltip() {
        let lines = wrap_lines("one two three four five", 10.0, |s| s.len() as f32);
        assert_eq!(lines, vec!["one two", "three four", "five"]);
    }
}
