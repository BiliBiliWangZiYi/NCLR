// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! What the mod's own screens are made of. A screen is drawn anew each frame, and each of its
//! buttons says there and then whether it was pressed.
use crate::kit::{self, Look, Rect};
use mod_api::{ClientHost, CursorShape, DrawContext, SoundPlay, Text};
use std::collections::HashMap;

pub const WHITE: u32 = 0xFFFF_FFFF;
/// Longer words, less important ones, and ones about a failure or a success.
pub const BODY: u32 = 0xFFBC_C6D6;
pub const MUTED: u32 = 0xFF8E_9AB0;
pub const ERROR: u32 = 0xFFFF_8080;
pub const OK: u32 = 0xFF9B_E3A8;

/// What the player did since the last frame.
#[derive(Default)]
pub struct Input {
    /// Mouse buttons that went down, with where the mouse was.
    pub pressed: Vec<(i32, [f32; 2])>,
    pub scrolled: f32,
    /// How far the mouse went to the right with its right button down.
    pub turned: f32,
    /// Keys by the game's names, and which of shift (1), control (2), alt (4) and super (8) were held.
    pub keys: Vec<(String, u32)>,
    pub typed: String,
    pub dropped: Vec<std::path::PathBuf>,
    /// The left button is down.
    pub held: bool,
}

/// What a screen keeps from one frame to the next.
#[derive(Default)]
pub struct Memory {
    pub input: Input,
    /// The place of the slider or the area being dragged.
    grabbed: Option<[i32; 4]>,
    /// The control the keyboard is on, and how many there were.
    focus: Option<usize>,
    controls: usize,
    slides: HashMap<[i32; 4], f32>,
    /// The field being typed into.
    typing: Option<[i32; 4]>,
}

pub struct Ui<'a> {
    pub host: &'a dyn ClientHost,
    pub draw: &'a mut dyn DrawContext,
    pub w: f32,
    pub h: f32,
    pub mouse: [f32; 2],
    /// How many of the window's pixels make one of the game's.
    pub scale: f32,
    pub dt: f32,
    memory: &'a mut Memory,
    /// Where the mouse reaches: a list's rows end where the list does.
    reach: Vec<Rect>,
    tip: Option<Vec<String>>,
    index: usize,
    /// Where the keyboard is.
    pub focused: Option<Rect>,
}

pub struct Button {
    pub rect: Rect,
    label: String,
    /// A part of the label's end that is written in gray.
    aside: String,
    icon: Option<String>,
    primary: bool,
    active: bool,
    quiet: bool,
    vanilla: bool,
    tip: Option<String>,
    alpha: f32,
}

impl Button {
    pub fn new(rect: Rect, label: impl Into<String>) -> Self {
        Self {
            rect,
            label: label.into(),
            aside: String::new(),
            icon: None,
            primary: false,
            active: true,
            quiet: false,
            vanilla: false,
            tip: None,
            alpha: 1.0,
        }
    }
    pub fn aside(self, aside: impl Into<String>) -> Self {
        Self { aside: aside.into(), ..self }
    }
    pub fn icon(self, name: impl Into<String>) -> Self {
        Self { icon: Some(name.into()), ..self }
    }
    /// Green: the one to press.
    pub fn primary(self, primary: bool) -> Self {
        Self { primary, ..self }
    }
    pub fn active(self, active: bool) -> Self {
        Self { active, ..self }
    }
    /// Only its words, with nothing behind them.
    pub fn quiet(self) -> Self {
        Self { quiet: true, ..self }
    }
    /// As the game's own buttons look.
    pub fn vanilla(self) -> Self {
        Self { vanilla: true, ..self }
    }
    pub fn tip(self, tip: impl Into<String>) -> Self {
        Self { tip: Some(tip.into()), ..self }
    }
    pub fn alpha(self, alpha: f32) -> Self {
        Self { alpha, ..self }
    }
}

pub fn inside([x, y, w, h]: Rect, [mx, my]: [f32; 2]) -> bool {
    (x..x + w).contains(&mx) && (y..y + h).contains(&my)
}

/// Half of it, in whole pixels.
pub fn half(v: f32) -> f32 {
    (v / 2.0).floor()
}

/// A colour with `alpha` of its own strength.
pub fn faded(color: u32, alpha: f32) -> u32 {
    let a = ((color >> 24) as f32 * alpha.clamp(0.0, 1.0)).round() as u32;
    a << 24 | color & 0xFF_FFFF
}

/// 0 below 0, 1 above 1 and a soft curve between.
pub fn soft(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn approach(now: f32, goal: f32, step: f32) -> f32 {
    if now < goal { (now + step).min(goal) } else { (now - step).max(goal) }
}

fn key(rect: Rect) -> [i32; 4] {
    rect.map(|v| (v * 4.0) as i32)
}

pub fn click_sound(host: &dyn ClientHost) {
    let mut sound = SoundPlay::ui("minecraft:ui.button.click");
    sound.volume = 0.25;
    host.play_local_sound(&sound, 0);
}

impl<'a> Ui<'a> {
    pub fn new(
        host: &'a dyn ClientHost,
        draw: &'a mut dyn DrawContext,
        [w, h]: [f32; 2],
        mouse: [f32; 2],
        scale: f32,
        dt: f32,
        memory: &'a mut Memory,
    ) -> Self {
        for (name, modifiers) in &memory.input.keys {
            if name == "key.keyboard.tab" && memory.controls > 0 {
                let n = memory.controls;
                memory.focus = Some(match memory.focus {
                    _ if n == 0 => 0,
                    None if modifiers & 1 != 0 => n - 1,
                    None => 0,
                    Some(i) if modifiers & 1 != 0 => (i + n - 1) % n,
                    Some(i) => (i + 1) % n,
                });
            }
        }
        if !memory.input.pressed.is_empty() {
            (memory.focus, memory.typing) = (None, None);
        }
        if !memory.input.held {
            memory.grabbed = None;
        }
        Self { host, draw, w, h, mouse, scale, dt, memory, reach: Vec::new(), tip: None, index: 0, focused: None }
    }

    /// Draws what goes over everything, and forgets what the player did.
    pub fn finish(mut self) {
        if let Some(tip) = self.tip.take() {
            let lines: Vec<_> = tip.iter().map(|line| Text::literal(line.as_str())).collect();
            drop(self.draw.gui_tooltip(&lines, self.mouse));
        }
        let held = self.memory.input.held;
        self.memory.controls = self.index;
        self.memory.input = Input { held, ..Input::default() };
    }

    pub fn input(&mut self) -> &mut Input {
        &mut self.memory.input
    }
    pub fn held(&self) -> bool {
        self.memory.input.held
    }
    /// Whether this key went down.
    pub fn key(&self, name: &str) -> Option<u32> {
        self.memory.input.keys.iter().find(|k| k.0.strip_prefix("key.keyboard.") == Some(name)).map(|k| k.1)
    }

    pub fn is_typing(&self) -> bool {
        self.memory.typing.is_some()
    }
    pub fn type_into(&mut self, field: Rect) {
        self.memory.typing = Some(key(field));
    }
    /// Leaves the field being typed into; whether there was one.
    pub fn stop_typing(&mut self) -> bool {
        self.memory.typing.take().is_some()
    }

    pub fn over(&self, rect: Rect) -> bool {
        inside(rect, self.mouse) && self.reach.iter().all(|r| inside(*r, self.mouse))
    }
    /// Takes a press of the left button there.
    pub fn clicked(&mut self, rect: Rect) -> bool {
        self.pressed(rect, 0)
    }
    pub fn pressed(&mut self, rect: Rect, button: i32) -> bool {
        let reach = &self.reach;
        let there = |p: &(i32, [f32; 2])| p.0 == button && inside(rect, p.1) && reach.iter().all(|r| inside(*r, p.1));
        let at = self.memory.input.pressed.iter().position(there);
        at.map(|i| self.memory.input.pressed.remove(i)).is_some()
    }
    /// Where the mouse is while it is held down since a press in `rect`.
    pub fn dragged(&mut self, rect: Rect) -> Option<[f32; 2]> {
        if self.clicked(rect) {
            self.memory.grabbed = Some(key(rect));
        }
        (self.memory.grabbed == Some(key(rect))).then_some(self.mouse)
    }
    /// How far the wheel turned over `rect`.
    pub fn scrolled(&mut self, rect: Rect) -> f32 {
        if self.over(rect) { std::mem::take(&mut self.memory.input.scrolled) } else { 0.0 }
    }
    /// Whether the keyboard is on the control about to be drawn.
    fn next_control(&mut self) -> bool {
        self.index += 1;
        self.memory.focus == Some(self.index - 1)
    }

    pub fn tip(&mut self, tip: impl Into<String>) {
        self.tip = Some(vec![tip.into()]);
    }
    pub fn tips(&mut self, lines: Vec<String>) {
        self.tip = Some(lines);
    }

    /// Everything until `end_clip` shows, and is reached, only in `rect`.
    pub fn clip(&mut self, rect: Rect) {
        drop(self.draw.push_clip(rect));
        self.reach.push(rect);
    }
    /// As `clip`, with room at the sides for the outlines and shadows of what fills `rect`.
    pub fn clip_list(&mut self, [x, y, w, h]: Rect) {
        drop(self.draw.push_clip([x - 6.0, y, w + 12.0, h]));
        self.reach.push([x, y, w, h]);
    }
    pub fn end_clip(&mut self) {
        drop(self.draw.pop_clip());
        self.reach.pop();
    }

    pub fn fill(&mut self, rect: Rect, color: u32) {
        self.draw.fill(rect, color);
    }
    pub fn outline(&mut self, [x, y, w, h]: Rect, color: u32) {
        self.draw.fill([x, y, w, 1.0], color);
        self.draw.fill([x, y + h - 1.0, w, 1.0], color);
        self.draw.fill([x, y + 1.0, 1.0, h - 2.0], color);
        self.draw.fill([x + w - 1.0, y + 1.0, 1.0, h - 2.0], color);
    }
    pub fn card(&mut self, rect: Rect) {
        for (rect, color) in kit::card(rect) {
            self.draw.fill(rect, color);
        }
    }

    pub fn width(&self, text: &str) -> f32 {
        self.draw.text_width(text)
    }
    pub fn text(&mut self, text: &str, at: [f32; 2], color: u32) {
        self.draw.text(text, at, color, false);
    }
    /// With the game's shadow, its middle at `x`.
    pub fn title(&mut self, text: &str, [x, y]: [f32; 2]) {
        self.title_in(text, [x, y], WHITE);
    }
    pub fn title_in(&mut self, text: &str, [x, y]: [f32; 2], color: u32) {
        let left = x - half(self.width(text));
        self.draw.text(text, [left, y], color, true);
    }
    pub fn centered(&mut self, text: &str, [x, y]: [f32; 2], color: u32) {
        let left = x - half(self.width(text));
        self.draw.text(text, [left, y], color, false);
    }
    /// As much of it as fits, with `...` for the rest.
    pub fn cut(&self, text: &str, width: f32, dots: &str) -> String {
        if self.width(text) <= width {
            return text.to_owned();
        }
        let mut cut = text.to_owned();
        while !cut.is_empty() && self.width(&cut) > width - self.width(dots) {
            cut.pop();
        }
        cut + dots
    }
    /// As much of its end as fits.
    fn end<'t>(&self, text: &'t str, width: f32) -> &'t str {
        let from = text.char_indices().map(|(i, _)| i).find(|&i| self.width(&text[i..]) <= width);
        from.map_or("", |i| &text[i..])
    }
    /// Breaks it into lines.
    pub fn split(&self, text: &str, width: f32) -> Vec<String> {
        let mut out = Vec::new();
        for paragraph in text.split('\n') {
            let mut line = String::new();
            for word in paragraph.split(' ') {
                let longer = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
                if self.width(&longer) <= width {
                    line = longer;
                    continue;
                }
                if !line.is_empty() {
                    out.push(std::mem::take(&mut line));
                }
                // A word longer than a line, or words with no spaces between them.
                for c in word.chars() {
                    line.push(c);
                    if self.width(&line) > width && line.chars().count() > 1 {
                        line.pop();
                        out.push(std::mem::replace(&mut line, c.to_string()));
                    }
                }
            }
            out.push(line);
        }
        out
    }

    /// One of the mod's icons: its eight pixels become whole ones of the window's.
    pub fn icon(&mut self, name: &str, [x, y]: [f32; 2], size: f32, alpha: f32) {
        let target = size * self.scale;
        let side = (target / 8.0 + 1.0e-6).floor().max(1.0) * 8.0;
        let at = |v: f32| (v * self.scale + (target - side) / 2.0).round() / self.scale;
        let place = [at(x), at(y), side / self.scale, side / self.scale];
        self.draw.sprite(&format!("dreamsmenu:icons/{name}"), [0.0, 0.0, 8.0, 8.0], place, Some(faded(WHITE, alpha)));
    }

    /// Draws a button; whether it was pressed.
    pub fn button(&mut self, b: &Button) -> bool {
        let focused = b.active && self.next_control();
        if focused {
            self.focused = Some(b.rect);
        }
        let over = self.over(b.rect);
        if over && b.active {
            self.draw.request_cursor(CursorShape::PointingHand);
        }
        let lit = b.active && (over || focused);
        self.button_look(b, lit);
        if over || focused {
            let short = b.label.is_empty() && b.tip.is_none();
            if let Some(tip) = b.tip.clone().filter(|_| !short) {
                self.tip(tip);
            }
        }
        let entered = focused && (self.key("enter").is_some() || self.key("space").is_some() || self.key("keypad.enter").is_some());
        let pressed = b.active && (self.clicked(b.rect) || entered);
        if entered {
            self.memory.input.keys.clear();
        }
        if pressed {
            click_sound(self.host);
        }
        pressed
    }

    /// Draws one of the game's tabs; whether it was picked.
    pub fn tab(&mut self, rect: Rect, label: &str, open: bool) -> bool {
        let focused = self.next_control();
        let lit = self.over(rect) || focused;
        let sprite = match (open, lit) {
            (true, true) => "gui/sprites/widget/tab_selected_highlighted",
            (true, false) => "gui/sprites/widget/tab_selected",
            (false, true) => "gui/sprites/widget/tab_highlighted",
            (false, false) => "gui/sprites/widget/tab",
        };
        self.draw.gui_nine_slice(sprite, rect, WHITE);
        let [x, y, w, h] = rect;
        let wide = self.width(label);
        let left = x + half(w - wide);
        if open {
            self.draw.draw_menu_background([x + 2.0, y + 2.0, w - 4.0, h - 2.0], false);
            self.fill([left, y + h - 2.0, wide, 1.0], WHITE);
        }
        // A tab that isn't open is lower.
        self.draw.text(label, [left, y + half(h - 8.0) + if open { 0.0 } else { 2.0 }], WHITE, true);
        let picked = self.clicked(rect) || focused && (self.key("enter").is_some() || self.key("space").is_some());
        if picked && !open {
            click_sound(self.host);
        }
        picked && !open
    }

    fn button_look(&mut self, b: &Button, lit: bool) {
        if b.vanilla {
            drop(self.draw.widget_button(b.rect, &Text::literal(b.label.as_str()), b.active, lit));
            return;
        }
        let [x, y, w, h] = b.rect;
        if !b.quiet {
            let look = Look { primary: b.primary, active: b.active, hover: kit::hover(b.rect, lit) };
            for (rect, color) in kit::slab(b.rect, self.scale, look) {
                self.draw.fill(rect, faded(color, b.alpha));
            }
        }
        let color = match (b.quiet, b.active, lit) {
            (false, true, _) => kit::TEXT,
            (false, false, _) => kit::TEXT_OFF,
            (true, false, _) => 0xFF5A_6272,
            (true, true, true) => WHITE,
            (true, true, false) => MUTED,
        };
        let color = faded(color, b.alpha);
        let [main, aside] = [self.width(&b.label), self.width(&b.aside)];
        let wide = main + aside;
        let size = if h >= 18.0 { 16.0 } else { 8.0 };
        let (mut left, mut right) = (x + 4.0, x + w - 4.0);
        let shade = if b.active { 1.0 } else { 0.45 } * if b.quiet && !lit { 0.7 } else { 1.0 } * b.alpha;
        let words = match &b.icon {
            Some(_) if wide > 0.0 && size + 4.0 + wide <= w - 8.0 => {
                left = x + half(w - size - 4.0 - wide) + size + 4.0;
                right = left + wide;
                true
            }
            Some(_) => {
                left += size + 4.0;
                wide > 0.0 && right - left >= 24.0
            }
            None => {
                if wide <= w - 8.0 {
                    left = x + half(w - wide);
                    right = left + wide;
                }
                wide > 0.0
            }
        };
        if let Some(name) = &b.icon {
            let at = if words { left - size - 4.0 } else { x + half(w - size) };
            self.icon(name, [at, y + half(h - size)], size, shade);
        }
        if words && b.alpha > 0.04 {
            let ty = y + half(h - 8.0);
            let over = wide - (right - left);
            let slides = over > 0.0;
            let mut at = left;
            if slides {
                at -= slide(over);
                if self.draw.push_clip([left, y, right - left, h]).is_err() {
                    return;
                }
            }
            for (text, offset, color) in [(&b.label, 0.0, color), (&b.aside, main, faded(0xFFAA_AAAA, b.alpha))] {
                if text.is_empty() {
                    continue;
                }
                if b.primary && b.active && !slides {
                    self.draw.text(text, [at + offset + 1.0, ty + 1.0], faded(kit::GREEN_SHADOW, b.alpha), false);
                }
                self.draw.text(text, [at + offset, ty], color, false);
            }
            if slides {
                drop(self.draw.pop_clip());
            }
        }
        if b.quiet && lit {
            self.fill([x + 2.0, y + h - 1.0, w - 4.0, 1.0], faded(MUTED, b.alpha));
        }
    }

    /// Draws a switch with its words on the left; whether it was pressed.
    pub fn switch(&mut self, rect: Rect, label: &str, on: bool, active: bool, alpha: f32) -> bool {
        let focused = active && self.next_control();
        let over = active && self.over(rect);
        let lit = over || focused;
        if over {
            self.draw.request_cursor(CursorShape::PointingHand);
        }
        let [x, y, w, h] = rect;
        let label = self.cut(label, w - 32.0, "...");
        let color = match (active, lit) {
            (false, _) => kit::TEXT_OFF,
            (true, true) => WHITE,
            (true, false) => 0xFFE0_E6F0,
        };
        self.text(&label, [x, y + half(h - 8.0)], faded(color, alpha));
        let track = match (active, on, lit) {
            (false, _, _) => 0xFF2A_2A2A,
            (true, true, true) => 0xFF4C_9A5C,
            (true, true, false) => 0xFF40_8850,
            (true, false, true) => 0xFF48_4848,
            (true, false, false) => 0xFF3A_3A3A,
        };
        let [bx, by] = [x + w - 24.0, y + half(h - 12.0)];
        self.fill([bx, by, 24.0, 12.0], faded(0xFF19_1919, alpha));
        self.fill([bx + 1.0, by + 1.0, 22.0, 10.0], faded(track, alpha));
        let knob = bx + 2.0 + (12.0 * soft(self.eased(rect, on, 7.0))).floor();
        self.fill([knob, by + 2.0, 8.0, 8.0], faded(if active { 0xFFE0_E0E0 } else { 0xFF80_8080 }, alpha));
        self.fill([knob, by + 9.0, 8.0, 1.0], faded(0xFF9A_9A9A, alpha));
        let entered = focused && ["enter", "space", "keypad.enter"].iter().any(|name| self.key(name).is_some());
        if entered {
            self.memory.input.keys.clear();
        }
        let pressed = active && self.clicked(rect) || entered;
        if pressed {
            click_sound(self.host);
        }
        pressed
    }

    /// Draws a slider; the value it was moved to, and whether it was just let go.
    pub fn slider(&mut self, rect: Rect, label: &str, value: f32) -> Option<f32> {
        let focused = self.next_control();
        let was = self.memory.grabbed;
        let at = self.dragged(rect);
        if was.is_none() && at.is_some() {
            click_sound(self.host);
        }
        let [x, y, w, h] = rect;
        let mut now = at.map(|[mx, _]| ((mx - x - 4.0) / (w - 8.0)).clamp(0.0, 1.0));
        if focused {
            let step = 1.0 / (w - 8.0);
            if self.key("left").is_some() {
                now = Some((value - step).max(0.0));
            } else if self.key("right").is_some() {
                now = Some((value + step).min(1.0));
            }
        }
        let lit = self.over(rect) || at.is_some() || focused;
        if lit {
            self.draw.request_cursor(CursorShape::ResizeEw);
        }
        let look = Look { primary: false, active: true, hover: kit::hover(rect, lit) };
        for (rect, color) in kit::slider(rect, self.scale, look, now.unwrap_or(value)) {
            self.draw.fill(rect, color);
        }
        let wide = self.width(label);
        self.text(label, [x + half(w - wide), y + half(h - 8.0) - 2.0], kit::TEXT);
        now.filter(|now| *now != value)
    }

    /// Draws a field to type into, `hint` while it is empty; whether enter was pressed in it.
    pub fn field(&mut self, rect: Rect, hint: &str, text: &mut String, longest: usize, alpha: f32) -> bool {
        let focused = self.next_control();
        if focused {
            self.focused = Some(rect);
        }
        let key = key(rect);
        if self.clicked(rect) {
            self.memory.typing = Some(key);
        }
        let typing = focused || self.memory.typing == Some(key);
        if self.over(rect) {
            self.draw.request_cursor(CursorShape::Ibeam);
        }
        let mut entered = false;
        if typing {
            if self.key("backspace").is_some() {
                text.pop();
            }
            let typed = std::mem::take(&mut self.memory.input.typed);
            let room = longest.saturating_sub(text.chars().count());
            text.extend(typed.chars().filter(|c| !c.is_control()).take(room));
            entered = self.key("enter").is_some() || self.key("keypad.enter").is_some();
        }
        let [x, y, w, h] = rect;
        self.fill(rect, faded(0xFF00_0000, alpha));
        self.outline(rect, faded(if typing { WHITE } else { 0xFFA0_A0A0 }, alpha));
        let (shown, color) = if text.is_empty() && !typing { (hint, 0xFF70_7070) } else { (text.as_str(), 0xFFE0_E0E0) };
        let at = [x + 4.0, y + half(h - 8.0)];
        if alpha > 0.04 {
            // What is typed goes to the end.
            let shown = if typing { self.end(shown, w - 12.0).to_owned() } else { self.cut(shown, w - 12.0, "") };
            self.text(&shown, at, faded(color, alpha));
            if typing && blinks() {
                self.fill([at[0] + self.width(&shown), at[1] - 1.0, 1.0, 10.0], faded(0xFFE0_E0E0, alpha));
            }
        }
        entered
    }

    /// The bar beside a list: `shown` of `whole` from `at` on.
    pub fn scrollbar(&mut self, [x, y, h]: [f32; 3], at: f32, shown: f32, whole: f32) {
        if whole <= shown {
            return;
        }
        let knob = (h * shown / whole).floor().max(8.0);
        let top = y + ((h - knob) * at / (whole - shown)).floor();
        self.fill([x, y, 2.0, h], 0x50FF_FFFF);
        self.fill([x, top, 2.0, knob], 0xFFC4_C4C4);
    }

    /// A value that comes up or goes down over a moment, kept by its place.
    pub fn eased(&mut self, rect: Rect, on: bool, rate: f32) -> f32 {
        let step = self.dt * rate;
        let value = self.memory.slides.entry(key(rect)).or_insert(if on { 1.0 } else { 0.0 });
        *value = approach(*value, if on { 1.0 } else { 0.0 }, step);
        *value
    }
}

/// Whether the caret shows now.
fn blinks() -> bool {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).is_ok_and(|t| t.as_millis() / 500 % 2 == 0)
}

/// How far words `over` too long have slid to the left now: from end to end and back.
pub fn slide(over: f32) -> f32 {
    let seconds = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |t| t.as_secs_f64());
    let turn = (std::f64::consts::TAU * seconds / f64::from(over * 0.5).max(3.0)).cos();
    let phase = (std::f64::consts::FRAC_PI_2 * turn).sin() / 2.0 + 0.5;
    (phase * f64::from(over)).floor() as f32
}

/// Where a screen leads.
pub enum Go {
    Stay,
    Open(Box<dyn Page>),
    /// Another takes this one's place.
    Replace(Box<dyn Page>),
    Back,
    /// Closes them all.
    Close,
}

/// Where the camera is while a page is open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    /// Where the game's screen under the page has it: the monitor for Options.
    #[default]
    Same,
    /// At the player, in the middle.
    Center,
    /// At the player, who stands to the right of a panel.
    Side,
    /// At the player, smaller and in a corner beside the face editor.
    Face,
    /// Out in space.
    Space,
}

impl View {
    /// Whether the camera looks at the player's looks.
    pub fn is_looks(self) -> bool {
        matches!(self, Self::Center | Self::Side | Self::Face)
    }
}

/// One of the mod's own screens.
pub trait Page: Send {
    fn draw(&mut self, ui: &mut Ui<'_>) -> Go;
    fn view(&self) -> View {
        View::Same
    }
    /// Escape was pressed.
    fn escape(&mut self) -> Go {
        Go::Back
    }
    /// The page is about to go away.
    fn closed(&mut self, _: &dyn ClientHost) {}
    /// Whether something is drawn behind the page; the original's list of styles has nothing.
    fn has_backdrop(&self) -> bool {
        true
    }
    /// Whether the page shows the wallpapers' small moving pictures.
    fn shows_wallpapers(&self) -> bool {
        false
    }
}

/// The pages open over each other, the last on top.
#[derive(Default)]
pub struct Pages {
    stack: Vec<Box<dyn Page>>,
    pub memory: Memory,
}

impl Pages {
    pub fn is_open(&self) -> bool {
        !self.stack.is_empty()
    }
    pub fn top(&self) -> Option<&dyn Page> {
        self.stack.last().map(|p| &**p)
    }
    pub fn has_backdrop(&self) -> bool {
        self.top().is_none_or(Page::has_backdrop)
    }
    pub fn view(&self) -> View {
        self.top().map_or(View::Same, Page::view)
    }
    pub fn open(&mut self, page: Box<dyn Page>) {
        self.stack.push(page);
        self.memory = Memory::default();
    }
    pub fn close(&mut self, host: &dyn ClientHost) {
        for mut page in self.stack.drain(..).rev() {
            page.closed(host);
        }
    }
    pub fn go(&mut self, host: &dyn ClientHost, go: Go) {
        match go {
            Go::Stay => {}
            Go::Open(page) => self.open(page),
            Go::Replace(page) => {
                self.go(host, Go::Back);
                self.open(page);
            }
            Go::Back => {
                if let Some(mut page) = self.stack.pop() {
                    page.closed(host);
                }
                self.memory = Memory::default();
            }
            Go::Close => self.close(host),
        }
    }
    pub fn draw(&mut self, host: &dyn ClientHost, draw: &mut dyn DrawContext, size: [f32; 2], mouse: [f32; 2], scale: f32, dt: f32) {
        let Some(page) = self.stack.last_mut() else { return };
        let escaped = self.memory.input.keys.iter().any(|k| k.0 == "key.keyboard.escape");
        let mut ui = Ui::new(host, draw, size, mouse, scale, dt, &mut self.memory);
        let mut go = page.draw(&mut ui);
        if escaped && matches!(go, Go::Stay) {
            go = page.escape();
        }
        ui.finish();
        self.go(host, go);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_fade_and_values_approach() {
        assert_eq!(faded(0xFF12_3456, 0.5), 0x8012_3456);
        assert_eq!((approach(0.0, 1.0, 0.3), approach(1.0, 0.0, 2.0)), (0.3, 0.0));
        assert!(inside([1.0, 1.0, 2.0, 2.0], [1.0, 2.9]) && !inside([1.0, 1.0, 2.0, 2.0], [3.0, 1.0]));
    }
}
