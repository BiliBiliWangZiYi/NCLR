//! Screen state and drawing helpers shared by the map and waypoint screens.
use crate::compat::ClientCompat as _;

pub mod export;
pub mod map_ui;
pub mod waypoint_ui;

use std::time::{Duration, Instant};

use mod_api::{ClientHost, DrawContext, GuiVertex};

use crate::model::waypoint::Waypoint;

/// The id of the mod's own screen (the game names a mod's screen by its mod id).
pub const MOD_SCREEN_ID: &str = crate::MOD_ID;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ScreenMode {
    #[default]
    Map,
    Waypoints,
}

/// Actions that need a mutable `ClientHost`, carried out on the next client tick.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Pending {
    #[default]
    None,
    CloseScreen,
    /// Close the mod screen and open Options > Mods > this mod over the world.
    CloseThenModSettings,
    OpenModSettings,
    SendChat(String),
    ExportMap,
}

#[derive(Clone, Debug)]
pub struct MapViewState {
    pub center: [f64; 2],
    pub bpp: f64,
    pub target_bpp: f64,
    pub zoom_anchor: Option<[f32; 2]>,
    pub last_frame: Option<Instant>,
    pub rotation: f32,
    pub dragging: Option<i32>,
    pub drag_accum: [f32; 2],
    pub drag_moved: bool,
    pub controls_open: bool,
    pub centered_once: bool,
    pub context_menu: Option<ContextMenu>,
    pub map_menu_open: bool,
    pub map_menu_scroll: usize,
    /// Slide-out drawer on the world map: 0 closed, 1 waypoints list, 2 tracked players list.
    pub side_panel: u8,
    pub side_panel_scroll: usize,
    pub cave_menu_open: bool,
    pub opening: f32,
    pub slime_seed_editing: bool,
    pub slime_seed_text: String,
    pub tp_cmd_editing: bool,
    pub tp_cmd_text: String,
    pub map_rename_editing: bool,
    pub map_rename_text: String,
    /// Ctrl+A selected the focused field; the next edit replaces its contents.
    pub select_all: bool,
    /// Two-click confirmation for deleting the selected map.
    pub map_delete_armed: bool,
    /// Search text and focus state for the world-map side drawer waypoint list.
    pub side_filter: String,
    pub side_filter_focus: bool,
    /// Caret position (in chars) and blink anchor for active text editing on the map screen.
    pub cursor: usize,
    pub cursor_blink_at: Option<Instant>,
    /// Last empty-map left click timestamp and screen position (for double-click create).
    pub last_empty_click: Option<(Instant, [f32; 2])>,
    /// Last drawn top coordinates pill rectangle (for click-to-copy).
    pub coords_pill_rect: Option<[f32; 4]>,
}

impl MapViewState {
    pub fn reset_transient(&mut self) {
        self.dragging = None;
        self.drag_accum = [0.0, 0.0];
        self.drag_moved = false;
        self.context_menu = None;
        self.map_menu_open = false;
        self.cave_menu_open = false;
        self.slime_seed_editing = false;
        self.tp_cmd_editing = false;
        self.map_rename_editing = false;
        self.map_delete_armed = false;
        self.side_filter_focus = false;
        self.select_all = false;
        self.controls_open = false;
        self.cursor = 0;
        self.cursor_blink_at = None;
        self.last_empty_click = None;
        self.coords_pill_rect = None;
    }
}

impl Default for MapViewState {
    fn default() -> Self {
        Self {
            center: [0.0, 0.0],
            bpp: 1.0,
            target_bpp: 1.0,
            zoom_anchor: None,
            last_frame: None,
            rotation: 0.0,
            dragging: None,
            drag_accum: [0.0, 0.0],
            drag_moved: false,
            controls_open: false,
            centered_once: false,
            context_menu: None,
            map_menu_open: false,
            map_menu_scroll: 0,
            side_panel: 0,
            side_panel_scroll: 0,
            cave_menu_open: false,
            opening: 0.0,
            slime_seed_editing: false,
            slime_seed_text: String::new(),
            tp_cmd_editing: false,
            tp_cmd_text: String::new(),
            map_rename_editing: false,
            map_rename_text: String::new(),
            select_all: false,
            map_delete_armed: false,
            side_filter: String::new(),
            side_filter_focus: false,
            cursor: 0,
            cursor_blink_at: None,
            last_empty_click: None,
            coords_pill_rect: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ContextMenu {
    pub screen_pos: [f32; 2],
    pub world_block: [i32; 2],
    pub waypoint_target: Option<(String, usize)>,
    pub items: Vec<ContextItem>,
    pub delete_armed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContextAction {
    CreateWaypoint,
    CreateTemporaryWaypoint,
    EditWaypoint,
    ToggleWaypoint,
    ShareWaypoint,
    DeleteWaypoint,
    TeleportHere,
    CopyCoords,
    CenterHere,
}

#[derive(Clone, Debug)]
pub struct ContextItem {
    pub label: &'static str,
    pub action: ContextAction,
}

#[derive(Clone, Debug)]
pub struct WaypointEdit {
    pub set: String,
    pub index: Option<usize>,
    pub wp: Waypoint,
    pub field: usize,
    pub x_text: String,
    pub y_text: String,
    pub z_text: String,
    pub yaw_text: String,
    /// While true, editing the name updates the initials to the name's first letter.
    pub auto_initial: bool,
    pub error: Option<String>,
}

impl WaypointEdit {
    pub fn from_wp(set: String, index: Option<usize>, wp: Waypoint) -> Self {
        Self {
            set,
            index,
            x_text: wp.x.to_string(),
            y_text: if wp.y_included {
                wp.y.to_string()
            } else {
                "~".to_owned()
            },
            z_text: wp.z.to_string(),
            yaw_text: wp.yaw.to_string(),
            wp,
            field: 0,
            auto_initial: false,
            error: None,
        }
    }

    /// A fresh waypoint form: empty name and initials derived from it while typing.
    pub fn new_for_creation(set: String, x: i32, y: i32, z: i32, color: u32) -> Self {
        let mut wp = Waypoint::new("", x, y, z, color);
        wp.initials.clear();
        Self {
            set,
            index: None,
            x_text: x.to_string(),
            y_text: y.to_string(),
            z_text: z.to_string(),
            yaw_text: "0".to_owned(),
            wp,
            field: 0,
            auto_initial: true,
            error: None,
        }
    }

    pub fn field_text(&self, field: usize) -> &str {
        match field {
            0 => &self.wp.name,
            1 => &self.wp.initials,
            2 => &self.x_text,
            3 => &self.y_text,
            4 => &self.z_text,
            _ => &self.yaw_text,
        }
    }

    pub fn field_text_mut(&mut self, field: usize) -> &mut String {
        match field {
            0 => &mut self.wp.name,
            1 => &mut self.wp.initials,
            2 => &mut self.x_text,
            3 => &mut self.y_text,
            4 => &mut self.z_text,
            _ => &mut self.yaw_text,
        }
    }

    pub fn apply_texts(&mut self) -> Result<(), &'static str> {
        let x = self
            .x_text
            .trim()
            .parse::<i32>()
            .map_err(|_| "wayfinder.error.invalid_x")?;
        let z = self
            .z_text
            .trim()
            .parse::<i32>()
            .map_err(|_| "wayfinder.error.invalid_z")?;
        let yt = self.y_text.trim();
        if yt == "~" {
            self.wp.y_included = false;
            self.wp.y = 0;
        } else {
            let y = yt.parse::<i32>().map_err(|_| "wayfinder.error.invalid_y")?;
            self.wp.y_included = true;
            self.wp.y = crate::model::waypoint::clamp_coord(y);
        }
        let yaw = if self.yaw_text.trim().is_empty() {
            0
        } else {
            self.yaw_text
                .trim()
                .parse::<i32>()
                .map_err(|_| "wayfinder.error.invalid_yaw")?
        };
        let norm_yaw = if (-360..=360).contains(&yaw) {
            yaw
        } else {
            yaw.rem_euclid(360)
        };
        self.wp.x = crate::model::waypoint::clamp_coord(x);
        self.wp.z = crate::model::waypoint::clamp_coord(z);
        self.wp.yaw = norm_yaw;
        Ok(())
    }
}

#[derive(Clone, Debug, Default)]
pub struct WaypointUi {
    pub selected: Option<usize>,
    pub filter: String,
    pub filter_focus: bool,
    pub editing: Option<WaypointEdit>,
    pub scroll: f32,
    pub message: Option<String>,
    pub message_at: Option<Instant>,
    pub delete_armed: Option<(String, usize)>,
    pub set_rename_editing: bool,
    pub set_rename_text: String,
    pub set_delete_armed: bool,
    /// Ctrl+A selected the focused field; the next edit replaces its contents.
    pub select_all: bool,
    /// 0 = default order, 1 = distance, 2 = name, 3 = color.
    pub sort_mode: u8,
    /// Whether closing / Back returns to the world map screen instead of closing directly.
    pub return_to_map: bool,
    /// Caret position (in chars) and blink anchor for active text editing in the waypoint UI.
    pub cursor: usize,
    pub cursor_blink_at: Option<Instant>,
}

impl WaypointUi {
    pub fn reset_transient(&mut self) {
        self.editing = None;
        self.filter_focus = false;
        self.select_all = false;
        self.delete_armed = None;
        self.set_rename_editing = false;
        self.set_delete_armed = false;
        self.cursor = 0;
        self.cursor_blink_at = None;
    }

    pub fn set_message(&mut self, text: impl Into<String>) {
        self.message = Some(text.into());
        self.message_at = Some(Instant::now());
    }

    pub fn visible_message(&self) -> Option<&str> {
        match self.message_at {
            Some(at) if at.elapsed() < Duration::from_secs(4) => self.message.as_deref(),
            _ => None,
        }
    }

    /// Last set message that stuck when its timer lapsed (for status panels).
    pub fn forget_expired(&mut self) {
        if let Some(at) = self.message_at
            && at.elapsed() >= Duration::from_secs(4)
        {
            self.message = None;
            self.message_at = None;
        }
    }
}

/// A rectangular clickable UI element.
pub fn hit(rect: [f32; 4], at: [f32; 2]) -> bool {
    at[0] >= rect[0] && at[0] <= rect[0] + rect[2] && at[1] >= rect[1] && at[1] <= rect[1] + rect[3]
}

pub fn text_centered(
    draw: &mut dyn DrawContext,
    text: &str,
    cx: f32,
    y: f32,
    argb: u32,
    shadow: bool,
) {
    let w = draw.text_width(text);
    draw.text(text, [cx - w / 2.0, y], argb, shadow);
}

/// Draws a Minecraft-like button; returns true when `at` is over it.
pub fn draw_button(
    draw: &mut dyn DrawContext,
    rect: [f32; 4],
    label: &str,
    at: Option<[f32; 2]>,
    active: bool,
    selected: bool,
) -> bool {
    let hovered = at.is_some_and(|p| hit(rect, p)) && active;
    let _ = draw.widget_button(
        rect,
        &mod_api::Text::literal(label),
        active,
        hovered || selected,
    );
    hovered
}

/// A vanilla 20×20 icon button with an icon from the procedural UI icon atlas.
/// `icon` is `[u, v, w, h]` in that atlas; returns true when hovered.
pub fn icon_button(
    draw: &mut dyn DrawContext,
    rect: [f32; 4],
    icon: [f32; 4],
    at: Option<[f32; 2]>,
    active: bool,
    selected: bool,
) -> bool {
    let hovered = at.is_some_and(|p| hit(rect, p)) && active;
    let _ = draw.widget_button(
        rect,
        &mod_api::Text::literal(""),
        active,
        hovered || selected,
    );
    let x = rect[0] + (rect[2] - icon[2]) / 2.0;
    let y = rect[1] + (rect[3] - icon[3]) / 2.0 - if hovered { 1.0 } else { 0.0 };
    let tint = if !active {
        0xFF40_4040
    } else if hovered {
        0xFFE6_E6E6
    } else {
        0xFFFC_FCFC
    };
    draw.sprite(
        crate::render::texture::UI_ICONS_TEXTURE_ID,
        icon,
        [x, y, icon[2], icon[3]],
        Some(tint),
    );
    hovered
}

/// Subtle pixel-art dark slate panel with outer border, 1px bevel, and drop shadow.
pub fn draw_mc_panel(draw: &mut dyn DrawContext, rect: [f32; 4], accent_border: Option<u32>) {
    let [x, y, w, h] = rect;
    if w < 4.0 || h < 4.0 {
        return;
    }
    let outer = accent_border.unwrap_or(0xFF0A_0B0E);
    // Drop shadow
    draw.fill([x + 2.0, y + 2.0, w, h], 0x5500_0000);
    // Outer 1px border
    draw.fill([x, y, w, h], outer);
    // Inner dark slate translucent fill
    draw.fill([x + 1.0, y + 1.0, w - 2.0, h - 2.0], 0xE816_181F);
    // Inner 1px bevel (top/left highlight, bottom/right shadow)
    draw.fill([x + 1.0, y + 1.0, w - 2.0, 1.0], 0xFF3E_4452);
    draw.fill([x + 1.0, y + 1.0, 1.0, h - 2.0], 0xFF3E_4452);
    draw.fill([x + 1.0, y + h - 2.0, w - 2.0, 1.0], 0xFF0E_1015);
    draw.fill([x + w - 2.0, y + 1.0, 1.0, h - 2.0], 0xFF0E_1015);
}

/// Slightly raised header strip inside the top border of a `draw_mc_panel`.
pub fn draw_mc_header(draw: &mut dyn DrawContext, rect: [f32; 4], height: f32) {
    let [x, y, w, _] = rect;
    if w < 6.0 || height < 4.0 {
        return;
    }
    draw.fill([x + 2.0, y + 2.0, w - 4.0, height - 2.0], 0xF020_242F);
    draw.fill([x + 1.0, y + height, w - 2.0, 1.0], 0xFF0A_0B0E);
    draw.fill([x + 1.0, y + height + 1.0, w - 2.0, 1.0], 0xFF34_3A47);
}

/// Recessed list/content container with sunken 1px pixel bevel.
pub fn draw_mc_well(draw: &mut dyn DrawContext, rect: [f32; 4]) {
    let [x, y, w, h] = rect;
    if w < 4.0 || h < 4.0 {
        return;
    }
    draw.fill(rect, 0xCC0D_0F14);
    draw.fill([x, y, w, 1.0], 0xFF08_090C);
    draw.fill([x, y, 1.0, h], 0xFF08_090C);
    draw.fill([x, y + h - 1.0, w, 1.0], 0xFF36_3C4A);
    draw.fill([x + w - 1.0, y, 1.0, h], 0xFF36_3C4A);
}

/// Vertical 2px pixel divider matching the panel bevel style.
pub fn draw_mc_divider_v(draw: &mut dyn DrawContext, x: f32, y: f32, h: f32) {
    if h <= 0.0 {
        return;
    }
    draw.fill([x, y, 1.0, h], 0xFF0A_0B0E);
    draw.fill([x + 1.0, y, 1.0, h], 0xFF34_3A47);
}

/// Crisp 5px pixel-art scrollbar shown only when `total > visible`.
pub fn draw_scrollbar(
    draw: &mut dyn DrawContext,
    track: [f32; 4],
    scroll: f32,
    visible: f32,
    total: f32,
) {
    if total <= visible || visible <= 0.0 || track[3] < 8.0 || track[2] < 3.0 {
        return;
    }
    let [tx, ty, tw, th] = track;
    draw.fill(track, 0x8808_090C);
    let max_scroll = (total - visible).max(1.0);
    let thumb_h = ((visible / total) * th).clamp(16.0_f32.min(th), th);
    let frac = (scroll / max_scroll).clamp(0.0, 1.0);
    let thumb_y = ty + (th - thumb_h) * frac;
    draw.fill([tx, thumb_y, tw, thumb_h], 0xFF6B_7282);
    draw.fill([tx, thumb_y, tw, 1.0], 0xFF9A_A3B5);
    draw.fill([tx, thumb_y, 1.0, thumb_h], 0xFF9A_A3B5);
    draw.fill([tx, thumb_y + thumb_h - 1.0, tw, 1.0], 0xFF3A_3F4B);
    draw.fill([tx + tw - 1.0, thumb_y, 1.0, thumb_h], 0xFF3A_3F4B);
}

/// Crisp dark HUD pill with a subtle 1px border.
pub fn draw_hud_pill(draw: &mut dyn DrawContext, rect: [f32; 4]) {
    let [x, y, w, h] = rect;
    if w < 2.0 || h < 2.0 {
        return;
    }
    draw.fill(rect, 0xB810_1218);
    draw.fill([x, y, w, 1.0], 0x883A_404E);
    draw.fill([x, y + h - 1.0, w, 1.0], 0x883A_404E);
    draw.fill([x, y, 1.0, h], 0x883A_404E);
    draw.fill([x + w - 1.0, y, 1.0, h], 0x883A_404E);
}

/// Format a bound mod key (or fallback) as a compact HUD label, or `None` when unbound.
pub fn key_short_name(host: &dyn ClientHost, mod_key_id: &str, fallback: &str) -> Option<String> {
    let raw = match host.mod_key(crate::MOD_ID, mod_key_id) {
        Some((bound, _)) if !bound.is_empty() && bound != "key.keyboard.unknown" => bound,
        Some(_) => return None,
        None => fallback.to_owned(),
    };
    if raw.is_empty() || raw == "key.keyboard.unknown" {
        return None;
    }
    let trimmed = raw
        .strip_prefix("key.keyboard.")
        .or_else(|| raw.strip_prefix("key.mouse."))
        .unwrap_or(&raw);
    let label = match trimmed {
        "left.shift" | "right.shift" => "Shift".to_owned(),
        "left.control" | "right.control" => "Ctrl".to_owned(),
        "left.alt" | "right.alt" => "Alt".to_owned(),
        "keypad.add" => "Num+".to_owned(),
        "keypad.subtract" => "Num-".to_owned(),
        "equal" => "=".to_owned(),
        "minus" => "-".to_owned(),
        other => other.to_uppercase(),
    };
    Some(label)
}

/// Vanilla text field background used by the editor widgets.
pub fn text_field_bg(draw: &mut dyn DrawContext, rect: [f32; 4], focused: bool) {
    draw.gui_nine_slice("gui/sprites/widget/text_field", rect, 0xFFFF_FFFF);
    if focused {
        let [x, y, w, h] = rect;
        let accent = 0xFF7B_A4FF;
        draw.fill([x, y, w, 1.0], accent);
        draw.fill([x, y + h - 1.0, w, 1.0], accent);
        draw.fill([x, y, 1.0, h], accent);
        draw.fill([x + w - 1.0, y, 1.0, h], accent);
    }
}

/// Byte offset of character index `char_idx` (clamped to string length).
pub fn char_to_byte(s: &str, char_idx: usize) -> usize {
    s.char_indices()
        .nth(char_idx)
        .map(|(idx, _)| idx)
        .unwrap_or(s.len())
}

/// Draw a single-line text input with cursor navigation, horizontal scrolling, optional prefix,
/// `Ctrl+A` highlight, placeholder, and blinking 1px caret bar.
#[allow(clippy::too_many_arguments)]
pub fn draw_text_input(
    draw: &mut dyn DrawContext,
    rect: [f32; 4],
    prefix: &str,
    value: &str,
    placeholder: &str,
    focused: bool,
    select_all: bool,
    cursor: usize,
    blink_at: Option<Instant>,
    right_reserve: f32,
) {
    text_field_bg(draw, rect, focused);
    let inner_x = rect[0] + 4.0;
    let inner_w = (rect[2] - 8.0 - right_reserve).max(8.0);
    let ty = rect[1] + ((rect[3] - 8.0) * 0.5).max(1.0);
    let clipped = draw
        .push_clip([
            rect[0] + 2.0,
            rect[1] + 1.0,
            inner_w + 4.0,
            (rect[3] - 2.0).max(0.0),
        ])
        .is_ok();
    let prefix_w = if prefix.is_empty() {
        0.0
    } else {
        draw.text(prefix, [inner_x, ty], 0xFFC0_C6D4, false);
        draw.text_width(prefix)
    };
    let text_area_x = inner_x + prefix_w;
    let text_area_w = (inner_w - prefix_w).max(6.0);
    let char_len = value.chars().count();
    let clamped_cursor = cursor.min(char_len);
    let cursor_byte = char_to_byte(value, clamped_cursor);
    let cursor_px = draw.text_width(&value[..cursor_byte]);
    let full_w = draw.text_width(value);

    // Keep the caret inside the visible text area with minimal horizontal scroll.
    let mut scroll_x = 0.0f32;
    if full_w > text_area_w && cursor_px > text_area_w - 2.0 {
        scroll_x = (cursor_px - (text_area_w - 2.0)).min((full_w - text_area_w + 2.0).max(0.0));
    }
    let val_clip = draw
        .push_clip([
            text_area_x - 1.0,
            rect[1] + 1.0,
            text_area_w + 2.0,
            (rect[3] - 2.0).max(0.0),
        ])
        .is_ok();
    let draw_x = text_area_x - scroll_x;
    if value.is_empty() && !focused && !placeholder.is_empty() {
        draw.text(placeholder, [text_area_x, ty], 0xFF7E_8594, false);
    } else {
        if focused && select_all && !value.is_empty() {
            let sel_y = rect[1] + ((rect[3] - 10.0) * 0.5).max(1.0);
            draw.fill(
                [draw_x, sel_y, full_w, (rect[3] - 2.0).clamp(8.0, 10.0)],
                0xFF2B_5299,
            );
        }
        draw.text(value, [draw_x, ty], 0xFFFF_FFFF, false);
    }
    if focused {
        let caret_visible = blink_at
            .map(|t| (t.elapsed().as_millis() / 500).is_multiple_of(2))
            .unwrap_or(true);
        if caret_visible {
            let cx = (draw_x + cursor_px).round();
            let cy = rect[1] + ((rect[3] - 9.0) * 0.5).max(2.0);
            draw.fill([cx, cy, 1.0, (rect[3] - 4.0).clamp(6.0, 9.0)], 0xFFFF_FFFF);
        }
    }
    if val_clip {
        let _ = draw.pop_clip();
    }
    if clipped {
        let _ = draw.pop_clip();
    }
}

/// Host-free text cursor navigation and deletion (`Left`, `Right`, `Home`, `End`, `Backspace`,
/// `Delete`, `Ctrl+A`). Returns `true` if `key` was handled.
pub(crate) fn apply_text_key_local(
    buf: &mut String,
    select_all: &mut bool,
    cursor: &mut usize,
    blink_at: &mut Option<Instant>,
    key: &str,
    ctrl: bool,
) -> bool {
    let char_len = buf.chars().count();
    *cursor = (*cursor).min(char_len);
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    match key {
        "key.keyboard.left" => {
            if *select_all {
                *cursor = 0;
                *select_all = false;
            } else if ctrl && *cursor > 0 {
                let chars: Vec<char> = buf.chars().collect();
                let mut i = *cursor;
                while i > 0 && !is_word(chars[i - 1]) {
                    i -= 1;
                }
                while i > 0 && is_word(chars[i - 1]) {
                    i -= 1;
                }
                *cursor = i;
            } else {
                *cursor = cursor.saturating_sub(1);
            }
            *blink_at = Some(Instant::now());
            true
        }
        "key.keyboard.right" => {
            if *select_all {
                *cursor = char_len;
                *select_all = false;
            } else if ctrl && *cursor < char_len {
                let chars: Vec<char> = buf.chars().collect();
                let mut i = *cursor;
                while i < chars.len() && is_word(chars[i]) {
                    i += 1;
                }
                while i < chars.len() && !is_word(chars[i]) {
                    i += 1;
                }
                *cursor = i;
            } else {
                *cursor = (*cursor + 1).min(char_len);
            }
            *blink_at = Some(Instant::now());
            true
        }
        "key.keyboard.home" => {
            *cursor = 0;
            *select_all = false;
            *blink_at = Some(Instant::now());
            true
        }
        "key.keyboard.end" => {
            *cursor = char_len;
            *select_all = false;
            *blink_at = Some(Instant::now());
            true
        }
        "key.keyboard.backspace" => {
            if *select_all {
                buf.clear();
                *cursor = 0;
            } else if ctrl && *cursor > 0 {
                let chars: Vec<char> = buf.chars().collect();
                let mut start = *cursor;
                while start > 0 && !is_word(chars[start - 1]) {
                    start -= 1;
                }
                while start > 0 && is_word(chars[start - 1]) {
                    start -= 1;
                }
                let b0 = char_to_byte(buf, start);
                let b1 = char_to_byte(buf, *cursor);
                buf.replace_range(b0..b1, "");
                *cursor = start;
            } else if *cursor > 0 {
                let b0 = char_to_byte(buf, *cursor - 1);
                let b1 = char_to_byte(buf, *cursor);
                buf.replace_range(b0..b1, "");
                *cursor -= 1;
            }
            *select_all = false;
            *blink_at = Some(Instant::now());
            true
        }
        "key.keyboard.delete" => {
            if *select_all {
                buf.clear();
                *cursor = 0;
            } else if *cursor < char_len {
                let b0 = char_to_byte(buf, *cursor);
                let b1 = char_to_byte(buf, *cursor + 1);
                buf.replace_range(b0..b1, "");
            }
            *select_all = false;
            *blink_at = Some(Instant::now());
            true
        }
        "key.keyboard.a" if ctrl => {
            *select_all = !buf.is_empty();
            *cursor = char_len;
            *blink_at = Some(Instant::now());
            true
        }
        _ => false,
    }
}

/// Text cursor navigation, deletion, clipboard, and `Ctrl+A/C/X/V` for a single-line buffer.
#[allow(clippy::too_many_arguments)]
pub fn handle_text_field_key(
    host: &dyn ClientHost,
    buf: &mut String,
    select_all: &mut bool,
    cursor: &mut usize,
    blink_at: &mut Option<Instant>,
    key: &str,
    ctrl: bool,
    max_chars: usize,
    allow_char: impl Fn(char) -> bool,
) {
    if apply_text_key_local(buf, select_all, cursor, blink_at, key, ctrl) {
        return;
    }
    let char_len = buf.chars().count();
    *cursor = (*cursor).min(char_len);
    match key {
        "key.keyboard.c" if ctrl => {
            #[cfg(not(target_arch = "wasm32"))]
            if !buf.is_empty() {
                host.set_clipboard_text(buf);
            }
            #[cfg(target_arch = "wasm32")]
            let _ = host;
        }
        "key.keyboard.x" if ctrl => {
            #[cfg(not(target_arch = "wasm32"))]
            if !buf.is_empty() {
                host.set_clipboard_text(buf);
                buf.clear();
                *cursor = 0;
                *select_all = false;
            }
            #[cfg(target_arch = "wasm32")]
            {
                buf.clear();
                *cursor = 0;
                *select_all = false;
                let _ = host;
            }
            *blink_at = Some(Instant::now());
        }
        "key.keyboard.v" if ctrl => {
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(clip) = host.clipboard_text() {
                if *select_all {
                    buf.clear();
                    *cursor = 0;
                    *select_all = false;
                }
                for c in clip.chars() {
                    if allow_char(c) && buf.chars().count() < max_chars {
                        let b = char_to_byte(buf, *cursor);
                        buf.insert(b, c);
                        *cursor += 1;
                    }
                }
            }
            #[cfg(target_arch = "wasm32")]
            let _ = (host, max_chars, allow_char);
            *blink_at = Some(Instant::now());
        }
        _ => {}
    }
}

/// Insert a typed character at `cursor` if accepted by `allow_char` and under `max_chars`.
/// Any active `Ctrl+A` selection is cleared BEFORE checking `max_chars`, so replacing a full
/// field works properly. Returns `true` when the character was inserted.
pub fn push_text_field_char(
    buf: &mut String,
    select_all: &mut bool,
    cursor: &mut usize,
    blink_at: &mut Option<Instant>,
    c: char,
    max_chars: usize,
    allow_char: impl Fn(char) -> bool,
) -> bool {
    if !allow_char(c) {
        return false;
    }
    if *select_all {
        buf.clear();
        *cursor = 0;
        *select_all = false;
    }
    let char_len = buf.chars().count();
    *cursor = (*cursor).min(char_len);
    if char_len < max_chars {
        let b = char_to_byte(buf, *cursor);
        buf.insert(b, c);
        *cursor += 1;
        *blink_at = Some(Instant::now());
        true
    } else {
        false
    }
}

/// Small helper for drawing a filled triangle.
#[allow(clippy::needless_update)]
pub fn triangle(draw: &mut dyn DrawContext, a: [f32; 2], b: [f32; 2], c: [f32; 2], argb: u32) {
    draw.triangles(&[[
        GuiVertex {
            pos: a,
            argb,
            ..Default::default()
        },
        GuiVertex {
            pos: b,
            argb,
            ..Default::default()
        },
        GuiVertex {
            pos: c,
            argb,
            ..Default::default()
        },
    ]]);
}

/// A small arrow pointing along `dir` (unit vector, screen coordinates) at `at`.
pub fn arrow(draw: &mut dyn DrawContext, at: [f32; 2], dir: [f32; 2], size: f32, argb: u32) {
    let (dx, dy) = (dir[0], dir[1]);
    let (px, py) = (-dy, dx);
    let tip = [at[0] + dx * size, at[1] + dy * size];
    let tail = [at[0] - dx * size * 0.7, at[1] - dy * size * 0.7];
    let left = [
        at[0] - dx * size * 0.25 + px * size * 0.7,
        at[1] - dy * size * 0.25 + py * size * 0.7,
    ];
    let right = [
        at[0] - dx * size * 0.25 - px * size * 0.7,
        at[1] - dy * size * 0.25 - py * size * 0.7,
    ];
    triangle(draw, tip, left, tail, argb);
    triangle(draw, tip, right, tail, argb);
    triangle(draw, tip, left, right, argb);
}

/// Navigation arrow silhouette: a V-notched arrowhead pointing along `dir`.
/// `arrow_scale` 1.5 is the default size.
pub fn nav_arrow(
    draw: &mut dyn DrawContext,
    at: [f32; 2],
    dir: [f32; 2],
    arrow_scale: f32,
    argb: u32,
) {
    let s = 0.5 * arrow_scale;
    let (dx, dy) = (dir[0], dir[1]);
    let (px, py) = (-dy, dx);
    let tip = [at[0] + dx * 20.0 * s, at[1] + dy * 20.0 * s];
    let wing_l = [
        at[0] - dx * 6.0 * s + px * 13.0 * s,
        at[1] - dy * 6.0 * s + py * 13.0 * s,
    ];
    let wing_r = [
        at[0] - dx * 6.0 * s - px * 13.0 * s,
        at[1] - dy * 6.0 * s - py * 13.0 * s,
    ];
    triangle(draw, wing_l, tip, at, argb);
    triangle(draw, at, tip, wing_r, argb);
}

/// Draw a crisp 2D player skin face (with hat layer and dark 1px outline) using `GuiDraw::PlayerFace`.
/// Preserves the ARGB alpha channel for cave-mode fading.
pub fn draw_player_head(
    draw: &mut dyn DrawContext,
    uuid: u128,
    at: [f32; 2],
    px: f32,
    argb: u32,
) -> bool {
    let size = px.round().clamp(4.0, 32.0) as i32;
    let half = size as f32 * 0.5;
    let x = (at[0] - half).round() as i32;
    let y = (at[1] - half).round() as i32;
    let alpha = argb & 0xFF00_0000;
    let outline = alpha | 0x0010_1010;
    let ops = [
        mod_api::GuiDraw::Fill {
            x0: x - 1,
            y0: y - 1,
            x1: x + size + 1,
            y1: y + size + 1,
            color: outline,
        },
        mod_api::GuiDraw::PlayerFace {
            uuid,
            x,
            y,
            size,
            hat: true,
            flip: false,
            color: argb,
        },
    ];
    draw.gui_paint(&ops).is_ok()
}

/// Draw a crisp outlined diamond/crate marker for dropped item entities on the radar.
pub fn draw_item_marker(draw: &mut dyn DrawContext, at: [f32; 2], px: f32, argb: u32) {
    let r = (px * 0.5).max(2.0);
    let outline = (argb & 0xFF00_0000) | 0x0014_1414;
    let outer = r + 1.0;
    draw.quad(
        [
            [at[0], at[1] - outer],
            [at[0] + outer, at[1]],
            [at[0], at[1] + outer],
            [at[0] - outer, at[1]],
        ],
        outline,
    );
    draw.quad(
        [
            [at[0], at[1] - r],
            [at[0] + r, at[1]],
            [at[0], at[1] + r],
            [at[0] - r, at[1]],
        ],
        argb,
    );
}

#[derive(Clone, Copy)]
pub struct MarkerStyle<'a> {
    pub(crate) color: u32,
    pub(crate) initials: &'a str,
    pub(crate) scale: f32,
    pub(crate) death: bool,
    pub(crate) label: Option<&'a str>,
    pub(crate) label_background: bool,
}

/// Draws a waypoint marker: a 9×9 coloured square (or the skull icon for deathpoints) with
/// white initial letter and shadow, plus optional name label.
pub fn marker(draw: &mut dyn DrawContext, at: [f32; 2], style: MarkerStyle<'_>) {
    let MarkerStyle {
        color,
        initials,
        scale,
        death,
        label,
        label_background,
    } = style;
    let s = scale.max(0.25);
    let half = 4.5 * s;
    let alpha = if color >> 24 != 0 {
        (color >> 24) << 24
    } else {
        0xFF00_0000
    };
    if death {
        draw.sprite(
            crate::render::texture::MARKERS_TEXTURE_ID,
            crate::embedded_sheets::MARKER_SKULL,
            [at[0] - half, at[1] - half, 9.0 * s, 9.0 * s],
            Some(alpha | 0x00FC_FCFC),
        );
    } else {
        let argb = alpha | (color & 0x00FF_FFFF);
        draw.fill([at[0] - half, at[1] - half, 9.0 * s, 9.0 * s], argb);
    }
    let small = initials.chars().take(3).collect::<String>();
    if !small.is_empty() {
        let tw = draw.text_width(&small) * s;
        draw.text_scaled(
            &small,
            [at[0] - tw / 2.0 + s, at[1] - 3.5 * s],
            alpha | 0x00FF_FFFF,
            true,
            s,
        );
    }
    if let Some(label) = label
        && !label.is_empty()
    {
        let tw = draw.text_width(label) * 0.75;
        if label_background {
            draw.fill(
                [at[0] - tw / 2.0 - 2.0, at[1] - half - 13.0, tw + 4.0, 10.0],
                0x8000_0000,
            );
        }
        draw.text_scaled(
            label,
            [at[0] - tw / 2.0, at[1] - half - 12.0],
            0xFFFF_FFFF,
            true,
            0.75,
        );
    }
}

/// Rects for the pending chat-waypoint prompt: `(panel, accept, dismiss)`.
pub fn chat_prompt_layout(sw: f32, sh: f32, mode: ScreenMode) -> ([f32; 4], [f32; 4], [f32; 4]) {
    chat_prompt_layout_with_widths(sw, sh, mode, 46.0, 48.0)
}

pub fn chat_prompt_layout_with_widths(
    sw: f32,
    sh: f32,
    mode: ScreenMode,
    accept_w: f32,
    dismiss_w: f32,
) -> ([f32; 4], [f32; 4], [f32; 4]) {
    let w = 390.0_f32.min(sw - 16.0).max(210.0);
    let x = (sw - w) / 2.0;
    let y = match mode {
        ScreenMode::Waypoints => (sh - 34.0).max(4.0),
        ScreenMode::Map => (sh - 76.0).max(4.0),
    };
    let panel = [x, y, w, 26.0];
    let dismiss = [x + w - dismiss_w - 4.0, y + 4.0, dismiss_w, 18.0];
    let accept = [dismiss[0] - accept_w - 4.0, y + 4.0, accept_w, 18.0];
    (panel, accept, dismiss)
}

pub fn draw_chat_prompt(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    st: &crate::state::AtlasState,
    mouse: [f32; 2],
) {
    let Some(pending) = st.pending_chat_waypoints.first() else {
        return;
    };
    let [sw, sh] = draw.size();
    let add_lbl = translate(host, "wayfinder.ui.add", "Add");
    let ignore_lbl = translate(host, "wayfinder.ui.ignore", "Ignore");
    let accept_w = (draw.text_width(&add_lbl) + 14.0).max(44.0);
    let dismiss_w = (draw.text_width(&ignore_lbl) + 14.0).max(48.0);
    let (panel, accept, dismiss) =
        chat_prompt_layout_with_widths(sw, sh, st.screen_mode, accept_w, dismiss_w);
    draw_mc_panel(draw, panel, Some(0xFFD9_A441));
    let more = if st.pending_chat_waypoints.len() > 1 {
        format!(" (+{})", st.pending_chat_waypoints.len() - 1)
    } else {
        String::new()
    };
    let ys = if pending.wp.y_included {
        pending.wp.y.to_string()
    } else {
        "~".to_owned()
    };
    let dim_tag = if pending.dim_folder != st.dim_folder {
        let dim_id = crate::identity::folder_to_dimension(&pending.dim_folder);
        format!(" [{}]", crate::identity::dimension_label_tr(host, &dim_id))
    } else {
        String::new()
    };
    let label = format!(
        "{}{dim_tag}: {} ({} {ys} {}){more}",
        translate(host, "wayfinder.ui.shared_waypoint", "Shared waypoint"),
        pending.wp.label(),
        pending.wp.x,
        pending.wp.z,
    );
    let max_w = (accept[0] - panel[0] - 12.0).max(36.0);
    let clipped = draw
        .push_clip([panel[0] + 6.0, panel[1] + 2.0, max_w, panel[3] - 4.0])
        .is_ok();
    draw.text(&label, [panel[0] + 7.0, panel[1] + 9.0], 0xFFFF_F3D6, true);
    if clipped {
        let _ = draw.pop_clip();
    }
    draw_button(draw, accept, &add_lbl, Some(mouse), true, false);
    draw_button(draw, dismiss, &ignore_lbl, Some(mouse), true, false);
}

/// Handle a click on the pending chat-waypoint prompt. Returns true when consumed.
pub fn chat_prompt_click(
    host: &dyn ClientHost,
    st: &mut crate::state::AtlasState,
    mouse: [f32; 2],
    sw: f32,
    sh: f32,
    button: i32,
) -> bool {
    if st.pending_chat_waypoints.is_empty() {
        return false;
    }
    let add_lbl = translate(host, "wayfinder.ui.add", "Add");
    let ignore_lbl = translate(host, "wayfinder.ui.ignore", "Ignore");
    // Approximate width without DrawContext matches draw_text_width (~6px per glyph + padding).
    let approx = |s: &str| (s.chars().count() as f32 * 5.8 + 14.0).max(46.0);
    let (panel, accept, dismiss) = chat_prompt_layout_with_widths(
        sw,
        sh,
        st.screen_mode,
        approx(&add_lbl),
        approx(&ignore_lbl),
    );
    if button == 0 {
        if hit(accept, mouse) {
            st.accept_pending_chat_waypoint(host, 0);
            return true;
        }
        if hit(dismiss, mouse) {
            st.dismiss_pending_chat_waypoint(0);
            return true;
        }
    }
    hit(panel, mouse)
}

/// Text with a small translation helper for tooltips.
pub fn translate(host: &dyn ClientHost, key: &str, fallback: &str) -> String {
    crate::i18n::tr(host, key, fallback)
}

/// Whether a screen key press matches a registered mod keybinding (or its fallback when unbound).
pub fn matches_mod_key(host: &dyn ClientHost, id: &str, key: &str, fallback: &str) -> bool {
    match host.mod_key(crate::MOD_ID, id) {
        Some((bound, _)) if !bound.is_empty() && bound != "key.keyboard.unknown" => bound == key,
        _ => key == fallback,
    }
}

/// Draw whichever screen mode is active.
pub fn draw_screen(
    host: &dyn ClientHost,
    draw: &mut dyn DrawContext,
    st: &mut crate::state::AtlasState,
    mouse: [f32; 2],
) {
    match st.screen_mode {
        ScreenMode::Map => map_ui::draw(host, draw, st, mouse),
        ScreenMode::Waypoints => waypoint_ui::draw(host, draw, st, mouse),
    }
}

pub fn mouse_pressed(
    host: &dyn ClientHost,
    st: &mut crate::state::AtlasState,
    mouse: [f32; 2],
    button: i32,
    modifiers: u32,
) -> mod_api::Flow {
    match st.screen_mode {
        ScreenMode::Map => map_ui::mouse_pressed(host, st, mouse, button, modifiers),
        ScreenMode::Waypoints => waypoint_ui::mouse_pressed(host, st, mouse, button, modifiers),
    }
}

pub fn mouse_released(
    host: &dyn ClientHost,
    st: &mut crate::state::AtlasState,
    mouse: [f32; 2],
    button: i32,
    modifiers: u32,
) -> mod_api::Flow {
    match st.screen_mode {
        ScreenMode::Map => map_ui::mouse_released(host, st, mouse, button, modifiers),
        ScreenMode::Waypoints => waypoint_ui::mouse_released(host, st, mouse, button, modifiers),
    }
}

pub fn mouse_dragged(
    host: &dyn ClientHost,
    st: &mut crate::state::AtlasState,
    delta: [f32; 2],
    button: i32,
    modifiers: u32,
) -> mod_api::Flow {
    match st.screen_mode {
        ScreenMode::Map => map_ui::mouse_dragged(host, st, delta, button, modifiers),
        ScreenMode::Waypoints => waypoint_ui::mouse_dragged(host, st, delta, button, modifiers),
    }
}

pub fn mouse_scrolled(
    host: &dyn ClientHost,
    st: &mut crate::state::AtlasState,
    scroll: [f64; 2],
    mouse: [f32; 2],
    modifiers: u32,
) -> mod_api::Flow {
    match st.screen_mode {
        ScreenMode::Map => map_ui::mouse_scrolled(host, st, scroll, mouse, modifiers),
        ScreenMode::Waypoints => waypoint_ui::mouse_scrolled(host, st, scroll, mouse, modifiers),
    }
}

pub fn key_pressed(
    host: &dyn ClientHost,
    st: &mut crate::state::AtlasState,
    key: &str,
    repeat: bool,
    modifiers: u32,
) -> mod_api::Flow {
    match st.screen_mode {
        ScreenMode::Map => map_ui::key_pressed(host, st, key, repeat, modifiers),
        ScreenMode::Waypoints => waypoint_ui::key_pressed(host, st, key, repeat, modifiers),
    }
}

pub fn char_typed(
    host: &dyn ClientHost,
    st: &mut crate::state::AtlasState,
    c: char,
    modifiers: u32,
) -> mod_api::Flow {
    match st.screen_mode {
        ScreenMode::Map => map_ui::char_typed(host, st, c, modifiers),
        ScreenMode::Waypoints => waypoint_ui::char_typed(host, st, c, modifiers),
    }
}

/// The screen was closed (Escape or host close): drop transient editing state.
pub fn on_closing(st: &mut crate::state::AtlasState) {
    st.map_view.reset_transient();
    st.waypoint_ui.reset_transient();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_text_field_char_replaces_full_buffer_when_select_all() {
        let mut buf = "ABC".to_owned();
        let mut sel = true;
        let mut cur = 3usize;
        let mut blink = None;
        assert!(push_text_field_char(
            &mut buf,
            &mut sel,
            &mut cur,
            &mut blink,
            'X',
            3,
            |c| !c.is_control()
        ));
        assert_eq!(buf, "X");
        assert_eq!(cur, 1);
        assert!(!sel);
        // Without select_all, inserting beyond max_chars is rejected.
        let mut full = "XYZ".to_owned();
        let mut no_sel = false;
        let mut cur_full = 3usize;
        assert!(!push_text_field_char(
            &mut full,
            &mut no_sel,
            &mut cur_full,
            &mut blink,
            'Q',
            3,
            |_| true
        ));
        assert_eq!(full, "XYZ");
        assert_eq!(cur_full, 3);
    }

    #[test]
    fn mid_string_insert_and_cursor_boundaries() {
        let mut buf = "helo".to_owned();
        let mut sel = false;
        let mut cur = 2usize;
        let mut blink = None;
        assert!(push_text_field_char(
            &mut buf,
            &mut sel,
            &mut cur,
            &mut blink,
            'l',
            16,
            |_| true
        ));
        assert_eq!(buf, "hello");
        assert_eq!(cur, 3);
        assert!(push_text_field_char(
            &mut buf,
            &mut sel,
            &mut cur,
            &mut blink,
            'ą',
            16,
            |_| true
        ));
        assert_eq!(buf, "heląlo");
        assert_eq!(cur, 4);
        assert_eq!(char_to_byte(&buf, 4), 5);
    }

    #[test]
    fn waypoint_edit_apply_texts_clamps_coords_and_normalizes_yaw() {
        let wp = Waypoint::new("Test", 0, 0, 0, 0xFF_0000);
        let mut edit = WaypointEdit::from_wp("Default".to_owned(), None, wp);
        edit.x_text = "999999999".to_owned();
        edit.y_text = "-999999999".to_owned();
        edit.z_text = "45000000".to_owned();
        edit.yaw_text = "725".to_owned();
        edit.apply_texts().expect("valid integers");
        assert_eq!(edit.wp.x, crate::model::waypoint::MAX_COORD);
        assert_eq!(edit.wp.y, crate::model::waypoint::MIN_COORD);
        assert_eq!(edit.wp.z, crate::model::waypoint::MAX_COORD);
        assert_eq!(edit.wp.yaw, 5);
    }

    #[test]
    fn text_key_navigation_and_deletion() {
        let mut buf = "hello world".to_owned();
        let mut sel = false;
        let mut cur = 5usize;
        let mut blink = None;
        apply_text_key_local(
            &mut buf,
            &mut sel,
            &mut cur,
            &mut blink,
            "key.keyboard.home",
            false,
        );
        assert_eq!(cur, 0);
        apply_text_key_local(
            &mut buf,
            &mut sel,
            &mut cur,
            &mut blink,
            "key.keyboard.right",
            false,
        );
        assert_eq!(cur, 1);
        apply_text_key_local(
            &mut buf,
            &mut sel,
            &mut cur,
            &mut blink,
            "key.keyboard.delete",
            false,
        );
        assert_eq!(buf, "hllo world");
        assert_eq!(cur, 1);
        apply_text_key_local(
            &mut buf,
            &mut sel,
            &mut cur,
            &mut blink,
            "key.keyboard.end",
            false,
        );
        assert_eq!(cur, 10);
        apply_text_key_local(
            &mut buf,
            &mut sel,
            &mut cur,
            &mut blink,
            "key.keyboard.left",
            true,
        );
        assert_eq!(cur, 5);
        apply_text_key_local(
            &mut buf,
            &mut sel,
            &mut cur,
            &mut blink,
            "key.keyboard.backspace",
            true,
        );
        assert_eq!(buf, "world");
        assert_eq!(cur, 0);
        apply_text_key_local(
            &mut buf,
            &mut sel,
            &mut cur,
            &mut blink,
            "key.keyboard.a",
            true,
        );
        assert!(sel);
        assert_eq!(cur, 5);
        apply_text_key_local(
            &mut buf,
            &mut sel,
            &mut cur,
            &mut blink,
            "key.keyboard.backspace",
            false,
        );
        assert!(buf.is_empty());
        assert_eq!(cur, 0);
        assert!(!sel);
    }
}
