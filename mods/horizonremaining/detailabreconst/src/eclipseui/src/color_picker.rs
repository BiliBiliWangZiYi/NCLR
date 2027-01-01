//! `ColorPickerEditScreen`, with `allowAlpha` false and `showHexInput` true as the options screen has
//! it (so there is no alpha bar).

use mod_api::Text;

use crate::gfx::{Gfx, inside, tr};
use crate::theme;
use crate::widgets::{LEFT, PickerRequest};

const INPUT_HEIGHT: i32 = 18;
const INPUT_ROW_STEP: i32 = 30;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Input {
    None,
    Argb,
    Hex,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Drag {
    None,
    Sv,
    Hue,
}

pub(crate) struct ColorPickerScreen {
    request: PickerRequest,
    original: i32,
    current: i32,
    hue: f32,
    saturation: f32,
    value: f32,
    focused: Input,
    argb: String,
    hex: String,
    cursor: usize,
    blink_ticks: i32,
    open_ticks: i32,
    drag: Drag,
    /// Whether a `setValue` has changed the option.
    pub(crate) changed: bool,
}

struct Layout {
    panel: [i32; 4],
    sv: [i32; 3],
    hue_x: i32,
    preview: [i32; 4],
    fields: [i32; 3],
    presets: [i32; 3],
    button_y: i32,
    done_x: i32,
    cancel_x: i32,
    reset_x: i32,
}

const BUTTON_WIDTH: i32 = 56;

fn sanitize(color: i32) -> i32 {
    (color & 0x00FF_FFFF) | 0xFF00_0000u32 as i32
}

fn rgb_to_hsv(color: i32) -> [f32; 3] {
    let c = |shift: u32| ((color as u32 >> shift) & 0xFF) as f32 * (1.0 / 255.0);
    let (r, g, b) = (c(16), c(8), c(0));
    let max = r.max(g.max(b));
    let delta = max - r.min(g.min(b));
    if max == 0.0 {
        return [0.0, 0.0, 0.0];
    }
    let mut h = 0.0;
    if delta != 0.0 {
        h = if r == max {
            (g - b) / delta
        } else if g == max {
            2.0 + (b - r) / delta
        } else {
            4.0 + (r - g) / delta
        };
        h *= 60.0;
        if h < 0.0 {
            h += 360.0;
        }
    }
    [h, delta / max, max]
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> u32 {
    let pack = |r: f32, g: f32, b: f32| {
        0xFF00_0000 | (((r * 255.0) as u32) << 16) | (((g * 255.0) as u32) << 8) | (b * 255.0) as u32
    };
    if s == 0.0 {
        return pack(v, v, v);
    }
    let hh = h / 60.0;
    let i = hh as i32;
    let f = hh - i as f32;
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f)));
    match i % 6 {
        0 => pack(v, t, p),
        1 => pack(q, v, p),
        2 => pack(p, v, t),
        3 => pack(p, q, v),
        4 => pack(t, p, v),
        _ => pack(v, p, q),
    }
}

fn parse_argb(input: &str) -> Option<i32> {
    let cleaned = input.replace(' ', "");
    let mut parts: Vec<&str> = cleaned.split(',').collect();
    // Java's split drops trailing empty strings.
    while parts.last() == Some(&"") {
        parts.pop();
    }
    if parts.len() != 4 {
        return None;
    }
    let mut channels = [0u32; 4];
    for (slot, part) in channels.iter_mut().zip(parts) {
        *slot = part.parse::<i32>().ok()?.clamp(0, 255) as u32;
    }
    let [_, r, g, b] = channels;
    Some((0xFF00_0000 | (r << 16) | (g << 8) | b) as i32)
}

/// `Colors.fromHex`.
fn parse_hex(input: &str) -> Option<i32> {
    let hex = input.strip_prefix('#').unwrap_or(input);
    match hex.len() {
        6 => Some((0xFF00_0000 | u32::from_str_radix(hex, 16).ok()?) as i32),
        8 => Some(u64::from_str_radix(hex, 16).ok()? as u32 as i32),
        _ => None,
    }
}

impl ColorPickerScreen {
    pub(crate) fn new(request: PickerRequest) -> Self {
        let original = sanitize((request.get)());
        let mut screen = ColorPickerScreen {
            request,
            original,
            current: original,
            hue: 0.0,
            saturation: 0.0,
            value: 0.0,
            focused: Input::None,
            argb: String::new(),
            hex: String::new(),
            cursor: 0,
            blink_ticks: 0,
            open_ticks: 0,
            drag: Drag::None,
            changed: false,
        };
        screen.update_hsv();
        screen.sync_inputs();
        screen
    }

    pub(crate) fn tick(&mut self) {
        self.open_ticks += 1;
        self.blink_ticks += 1;
    }

    /// The option's `setValue`.
    fn accept(&mut self, color: i32) {
        let old = (self.request.get)();
        (self.request.set)(color);
        self.changed |= old != color;
    }

    fn update_hsv(&mut self) {
        [self.hue, self.saturation, self.value] = rgb_to_hsv(self.current);
    }

    fn set_color(&mut self, color: i32) {
        self.current = sanitize(color);
        self.accept(self.current);
        self.update_hsv();
        self.sync_inputs();
    }

    fn sync_inputs(&mut self) {
        let c = self.current as u32;
        self.argb = format!("{}, {}, {}, {}", c >> 24, (c >> 16) & 0xFF, (c >> 8) & 0xFF, c & 0xFF);
        self.hex = format!("#{:06X}", c & 0x00FF_FFFF);
    }

    fn layout(&self, width: i32, height: i32, eased: f32) -> Layout {
        let (available_w, available_h) = ((width - 24).max(220), (height - 24).max(170));
        let mut panel_w = 520.min(available_w);
        if panel_w < 300 && available_w >= 300 {
            panel_w = 300;
        }
        panel_w = panel_w.min(available_w);
        let mut panel_h = 268.min(available_h);
        if panel_h < 236 && available_h >= 236 {
            panel_h = 236;
        }
        panel_h = panel_h.min(available_h);
        let panel_x = (width - panel_w) / 2;
        let panel_y = (height - panel_h) / 2 + ((1.0 - eased) * 14.0) as i32;
        let (content_x, content_y, content_w) = (panel_x + 10, panel_y + 40, panel_w - 20);
        let mut right_w = (content_w / 3).clamp(112, 184);
        right_w = right_w.min((content_w - 12 - 82).max(96));
        let left_w = content_w - 12 - right_w;
        let max_by_width = (left_w - (8 + 14)).max(40);
        let max_by_height = (panel_h - 96).max(40);
        let mut sv_size = 150.min(max_by_width.min(max_by_height));
        if sv_size < 70 {
            sv_size = max_by_width.min(max_by_height).max(40);
        }
        let fields_x = content_x + left_w + 12;
        let preview_w = 56.min(right_w);
        let preview_h = 34;
        let preview_x = fields_x + (right_w - preview_w) / 2;
        let mut preview_y = content_y + 4;
        let button_y = panel_y + panel_h - 24;
        let mut fields_y = preview_y + preview_h + 12;
        let max_fields_y = button_y - (INPUT_ROW_STEP + INPUT_HEIGHT) - 2;
        if fields_y > max_fields_y {
            fields_y = (content_y + 2).max(max_fields_y);
            preview_y = (content_y + 2).max(fields_y - preview_h - 8);
        }
        let done_x = panel_x + panel_w - 10 - BUTTON_WIDTH;
        let cancel_x = done_x - 6 - BUTTON_WIDTH;
        Layout {
            panel: [panel_x, panel_y, panel_w, panel_h],
            sv: [content_x, content_y, sv_size],
            hue_x: content_x + sv_size + 8,
            preview: [preview_x, preview_y, preview_w, preview_h],
            fields: [fields_x, fields_y, right_w],
            presets: [panel_x + 10, panel_y + panel_h - 38, panel_w - 20],
            button_y,
            done_x,
            cancel_x,
            reset_x: cancel_x - 6 - BUTTON_WIDTH,
        }
    }

    pub(crate) fn render(&self, g: &mut Gfx, width: i32, height: i32, mouse: [f64; 2], delta: f32) {
        g.menu_background(width, height);
        let progress = ((self.open_ticks as f32 + delta) / 10.0).clamp(0.0, 1.0);
        let eased = 1.0 - (1.0 - progress) * (1.0 - progress);
        g.fill(0, 0, width, height, ((0xB0 as f32 * eased) as u32) << 24);
        let l = self.layout(width, height, eased);
        let [x, y, w, h] = l.panel;
        g.rect(x, y, w, h, theme::BACKGROUND);
        g.frame(x, y, w, h, theme::BUTTON_BORDER);
        g.text(&tr("eclipseui.colorpicker.title"), x + 10, y + 8, theme::TEXT_PRIMARY, false);
        g.text(&self.request.name, x + 10, y + 20, theme::TEXT_SECONDARY, false);

        // `renderSVArea`
        let [sx, sy, size] = l.sv;
        g.fill(sx, sy, sx + size, sy + size, hsv_to_rgb(self.hue, 1.0, 1.0));
        for ix in 0..size {
            let alpha = (255 - ix * 255 / size) as u32;
            g.fill(sx + ix, sy, sx + ix + 1, sy + size, (alpha << 24) | 0x00FF_FFFF);
        }
        for iy in 0..size {
            let alpha = (iy * 255 / size) as u32;
            g.fill(sx, sy + iy, sx + size, sy + iy + 1, alpha << 24);
        }
        g.frame(sx, sy, size, size, theme::BUTTON_BORDER);
        let cursor_x = sx + (self.saturation * size as f32) as i32 - 2;
        let cursor_y = sy + ((1.0 - self.value) * size as f32) as i32 - 2;
        g.frame(cursor_x, cursor_y, 5, 5, 0xFFFF_FFFF);

        // `renderHueSlider`
        for iy in 0..size {
            let hue = (iy as f32 / size as f32) * 360.0;
            g.fill(l.hue_x, sy + iy, l.hue_x + 14, sy + iy + 1, hsv_to_rgb(hue, 1.0, 1.0));
        }
        g.frame(l.hue_x, sy, 14, size, theme::BUTTON_BORDER);
        let marker = sy + ((self.hue / 360.0) * size as f32) as i32 - 1;
        g.fill(l.hue_x - 2, marker, l.hue_x + 16, marker + 3, 0xFFFF_FFFF);

        let [px, py, pw, ph] = l.preview;
        g.rect(px, py, pw, ph, self.current as u32);
        g.frame(px, py, pw, ph, theme::BUTTON_BORDER);

        let [fx, fy, fw] = l.fields;
        self.render_field(g, fx, fy, fw, "ARGB", &self.argb, self.focused == Input::Argb);
        self.render_field(g, fx, fy + INPUT_ROW_STEP, fw, "HEX", &self.hex, self.focused == Input::Hex);

        for (i, preset) in self.visible_presets(l.presets[2]) {
            let px = l.presets[0] + i * 17;
            g.rect(px, l.presets[1], 14, 14, sanitize(preset) as u32);
            g.frame(px, l.presets[1], 14, 14, theme::BUTTON_BORDER);
        }

        for (x, key) in [(l.reset_x, "eclipseui.button.reset"), (l.cancel_x, "eclipseui.confirm.no"), (l.done_x, "eclipseui.button.done")] {
            let hovered = inside(mouse[0], mouse[1], x, l.button_y, BUTTON_WIDTH, 16);
            let bg = if hovered { theme::BUTTON_BACKGROUND_HOVER } else { theme::BUTTON_BACKGROUND };
            g.rect(x, l.button_y, BUTTON_WIDTH, 16, bg);
            g.frame(x, l.button_y, BUTTON_WIDTH, 16, theme::BUTTON_BORDER);
            let label = tr(key);
            let tx = x + (BUTTON_WIDTH - g.width(&label)) / 2;
            g.text(&label, tx, l.button_y + (16 - 9) / 2, theme::TEXT_PRIMARY, false);
        }
        g.str(&self.hex, l.panel[0] + 10, l.button_y + 4, theme::TEXT_SECONDARY);
    }

    #[allow(clippy::too_many_arguments)]
    fn render_field(&self, g: &mut Gfx, x: i32, y: i32, width: i32, label: &str, value: &str, focused: bool) {
        g.text(&Text::literal(label), x, y - 9, theme::TEXT_SECONDARY, false);
        g.rect(x, y, width, INPUT_HEIGHT, theme::INPUT_BACKGROUND);
        g.frame(x, y, width, INPUT_HEIGHT, if focused { theme::INPUT_BORDER_FOCUSED } else { theme::INPUT_BORDER });
        let max = width - 8;
        let mut shown = value.to_owned();
        while !shown.is_empty() && g.str_width(&shown) > max {
            shown.remove(0);
        }
        g.str(&shown, x + 4, y + 5, theme::TEXT_PRIMARY);
        if focused && self.blink_ticks / 6 % 2 == 0 {
            let before: String = value.chars().take(self.cursor).collect();
            let cx = x + 4 + g.str_width(&before).min(max);
            g.fill(cx, y + 3, cx + 1, y + INPUT_HEIGHT - 3, theme::TEXT_PRIMARY);
        }
    }

    fn visible_presets(&self, width: i32) -> Vec<(i32, i32)> {
        let slots = (width / 17).max(1) as usize;
        self.request.presets.iter().take(slots).enumerate().map(|(i, &c)| (i as i32, c)).collect()
    }

    fn update_sv(&mut self, mouse: [f64; 2], l: &Layout) {
        let [sx, sy, size] = l.sv;
        self.saturation = (((mouse[0] - sx as f64) / size as f64) as f32).clamp(0.0, 1.0);
        self.value = (1.0 - ((mouse[1] - sy as f64) / size as f64) as f32).clamp(0.0, 1.0);
        self.set_color(hsv_to_rgb(self.hue, self.saturation, self.value) as i32);
    }

    fn update_hue(&mut self, mouse_y: f64, l: &Layout) {
        self.hue = ((((mouse_y - l.sv[1] as f64) / l.sv[2] as f64) as f32) * 360.0).clamp(0.0, 360.0);
        self.set_color(hsv_to_rgb(self.hue, self.saturation, self.value) as i32);
    }

    /// Returns true when the screen closes.
    pub(crate) fn mouse_clicked(&mut self, width: i32, height: i32, mouse: [f64; 2], button: i32) -> bool {
        if button != LEFT {
            return false;
        }
        let l = self.layout(width, height, 1.0);
        let [x, y, w, h] = l.panel;
        let [mx, my] = mouse;
        if !inside(mx, my, x, y, w, h) {
            return self.apply();
        }
        let [sx, sy, size] = l.sv;
        let [fx, fy, fw] = l.fields;
        if inside(mx, my, sx, sy, size, size) {
            self.drag = Drag::Sv;
            self.focused = Input::None;
            self.update_sv(mouse, &l);
            return false;
        }
        if inside(mx, my, l.hue_x, sy, 14, size) {
            self.drag = Drag::Hue;
            self.focused = Input::None;
            self.update_hue(my, &l);
            return false;
        }
        if inside(mx, my, fx, fy, fw, INPUT_HEIGHT) {
            self.focused = Input::Argb;
            self.cursor = self.argb.len();
            return false;
        }
        if inside(mx, my, fx, fy + INPUT_ROW_STEP, fw, INPUT_HEIGHT) {
            self.focused = Input::Hex;
            self.cursor = self.hex.len();
            return false;
        }
        for (i, preset) in self.visible_presets(l.presets[2]) {
            if inside(mx, my, l.presets[0] + i * 17, l.presets[1], 14, 14) {
                self.set_color(sanitize(preset));
                self.focused = Input::None;
                return false;
            }
        }
        if inside(mx, my, l.done_x, l.button_y, BUTTON_WIDTH, 16) {
            return self.apply();
        }
        if inside(mx, my, l.cancel_x, l.button_y, BUTTON_WIDTH, 16) {
            return self.cancel();
        }
        if inside(mx, my, l.reset_x, l.button_y, BUTTON_WIDTH, 16) {
            self.set_color(sanitize(self.request.default));
            return false;
        }
        self.focused = Input::None;
        false
    }

    pub(crate) fn mouse_released(&mut self) {
        self.drag = Drag::None;
    }

    pub(crate) fn mouse_dragged(&mut self, width: i32, height: i32, mouse: [f64; 2]) {
        let l = self.layout(width, height, 1.0);
        match self.drag {
            Drag::Sv => self.update_sv(mouse, &l),
            Drag::Hue => self.update_hue(mouse[1], &l),
            Drag::None => {}
        }
    }

    fn apply(&mut self) -> bool {
        self.accept(self.current);
        true
    }

    fn cancel(&mut self) -> bool {
        self.accept(self.original);
        true
    }

    fn text_mut(&mut self) -> &mut String {
        if self.focused == Input::Argb { &mut self.argb } else { &mut self.hex }
    }

    /// `handleInputKey`; the fields hold ASCII only, so byte positions are character positions.
    fn input_key(&mut self, key: &str) -> bool {
        let cursor = self.cursor;
        let length = self.text_mut().len();
        match key {
            "enter" | "keypad.enter" => {
                let parsed = if self.focused == Input::Argb { parse_argb(&self.argb) } else { parse_hex(&self.hex).map(sanitize) };
                if let Some(color) = parsed {
                    self.set_color(color);
                }
            }
            "backspace" => {
                if cursor > 0 && length > 0 {
                    self.text_mut().remove(cursor - 1);
                    self.cursor -= 1;
                }
            }
            "delete" => {
                if cursor < length {
                    self.text_mut().remove(cursor);
                }
            }
            "left" => self.cursor = cursor.saturating_sub(1),
            "right" => self.cursor = (cursor + 1).min(length),
            _ => return false,
        }
        true
    }

    /// Returns true when the screen closes.
    pub(crate) fn key_pressed(&mut self, key: &str) -> bool {
        if self.focused != Input::None && self.input_key(key) {
            return false;
        }
        match key {
            "escape" => self.cancel(),
            "enter" | "keypad.enter" => self.apply(),
            "tab" => {
                self.focused = if self.focused == Input::Argb { Input::Hex } else { Input::Argb };
                self.cursor = self.text_mut().len();
                false
            }
            _ => false,
        }
    }

    pub(crate) fn char_typed(&mut self, c: char) {
        let (allowed, max) = match self.focused {
            Input::None => return,
            Input::Argb => (c.is_ascii_digit() || c == ',' || c == ' ' || c == '-', 32),
            Input::Hex => (c.is_ascii_hexdigit() || c == '#', 7),
        };
        let cursor = self.cursor;
        let text = self.text_mut();
        if allowed && text.len() < max {
            text.insert(cursor.min(text.len()), c);
            self.cursor += 1;
        }
    }
}
