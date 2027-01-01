//! `HomeConfigScreen` with its particles, and `CreditButton`.
use super::gfx::{Dim, Gfx, KeyEvent, MouseEvent, colored};
use super::list::button;
use super::options::Which;
use super::scroll::Chasing;
use super::{Goto, Todo};
use crate::text::{has, i18n, join, lit, style_of, tr};
use crate::theme::apply_alpha;
use mod_api::text::TextStyle;
use mod_api::{ItemStack, Text};

/// `RandomSource.create(seed)`: Java's generator.
struct Random(i64);

impl Random {
    fn new(seed: i64) -> Self {
        Random((seed ^ 0x5_DEEC_E66D) & ((1 << 48) - 1))
    }
    fn next(&mut self, bits: u32) -> i32 {
        self.0 = (self.0.wrapping_mul(0x5_DEEC_E66D).wrapping_add(11)) & ((1 << 48) - 1);
        (self.0 >> (48 - bits)) as i32
    }
    fn int(&mut self, bound: i32) -> i32 {
        if bound & (bound - 1) == 0 {
            return ((i64::from(bound) * i64::from(self.next(31))) >> 31) as i32;
        }
        loop {
            let bits = self.next(31);
            let value = bits % bound;
            if bits.wrapping_sub(value).wrapping_add(bound - 1) >= 0 {
                return value;
            }
        }
    }
    fn between(&mut self, min: i32, max: i32) -> i32 {
        self.int(max - min + 1) + min
    }
    fn float(&mut self) -> f32 {
        self.next(24) as f32 * 5.960_464_5E-8
    }
    fn bool(&mut self) -> bool {
        self.next(1) != 0
    }
}

struct Particle {
    age: f32,
    text: &'static str,
    at: [f32; 2],
    motion: [f32; 2],
    color: u32,
    scale: f32,
    gravity: f32,
    persistent: bool,
    fade: f32,
    /// Its place in the trail of the mouse, oldest first.
    trail: Option<u32>,
}

impl Particle {
    fn new(text: &'static str, at: [f32; 2], motion: [f32; 2], color: u32, scale: f32) -> Self {
        let (gravity, persistent, fade) = (0.98, true, 1.0);
        Particle { age: 0.0, text, at, motion, color, scale, gravity, persistent, fade, trail: None }
    }
}

/// `CreditButton`.
struct Credit {
    progress: Chasing,
    old_hovered: bool,
    translators: Vec<String>,
    shown: bool,
    next: usize,
    time: f32,
    message: Option<Text>,
}

impl Credit {
    fn new() -> Self {
        let progress = Chasing::new(0.6);
        Credit { progress, old_hovered: false, translators: Vec::new(), shown: false, next: 0, time: 0.0, message: None }
    }
    fn show_translators(&mut self) {
        if std::mem::replace(&mut self.shown, true) || !has("gui.jade.translators") {
            return;
        }
        if crate::text::format_string("gui.jade.translated_by", &[String::new().into()]) == "placeholder " {
            return;
        }
        let s = i18n("gui.jade.translators");
        if s == "Bob, Alice, Charlie" {
            return;
        }
        self.translators = s.split(',').map(str::trim).filter(|t| !t.is_empty()).map(String::from).collect();
        if self.translators.len() > 1 {
            self.next = Random::new(crate::now_ms()).int(self.translators.len() as i32) as usize;
        }
        self.next_translator();
    }
    fn next_translator(&mut self) {
        let Some(name) = self.translators.get(self.next) else { return };
        self.message = Some(tr("gui.jade.translated_by", [lit(name.clone())]));
        if self.translators.len() > 1 {
            self.next = (self.next + 1) % self.translators.len();
            self.time = 0.0;
        }
    }
}

const BUTTONS: usize = 5;

pub struct Home {
    random: Random,
    title_y: Chasing,
    particles: Vec<Particle>,
    pending: Vec<Particle>,
    trail: u32,
    ticks: f32,
    festival: u8,
    next_particle: f32,
    show_translators: bool,
    last_mouse: [i32; 2],
    credit: Credit,
    size: [i32; 2],
    focus: Option<usize>,
    pub keyboard: bool,
    icon: Option<ItemStack>,
}

/// `LocalDate.now()`: year, month and day from the client host's wall clock.
fn today(host: &dyn mod_api::ClientHost) -> [i32; 3] {
    let tm = crate::local_civil::now(host);
    [tm.year + 1900, tm.month + 1, tm.day]
}

fn day_of_year(year: i32, month: i32, day: i32) -> i32 {
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let before = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334][(month - 1).clamp(0, 11) as usize];
    before + day + i32::from(leap && month > 2)
}

fn is_lunar_new_year([year, month, day]: [i32; 3]) -> bool {
    const DAYS: [i32; 18] =
        [217, 206, 126, 213, 203, 123, 211, 131, 219, 208, 128, 215, 204, 124, 212, 201, 122, 210];
    let Some(at) = usize::try_from(year - 2026).ok().and_then(|i| DAYS.get(i)) else { return false };
    let (new, now) = (day_of_year(year, at / 100, at % 100), day_of_year(year, month, day));
    (new - 1..=new + 2).contains(&now)
}

fn festival(date: [i32; 3]) -> u8 {
    match date {
        [_, 12, 24..=26] => 1,
        [_, 6, 1 | 28] => 2,
        [_, m, _] if m <= 2 && is_lunar_new_year(date) => 99,
        _ => 0,
    }
}

/// `ARGB.colorFromFloat(1, r, 1, 1)`.
fn reddish(r: f32) -> u32 {
    0xFF00_FFFF | ((r * 255.0).floor() as u32) << 16
}

impl Home {
    pub fn new(host: &dyn mod_api::ClientHost, low_vision: bool, icon: Option<ItemStack>) -> Self {
        let mut title_y = Chasing::new(0.1);
        title_y.start(8.0);
        title_y.target = 32.0;
        Home {
            random: Random::new(42),
            title_y,
            particles: Vec::new(),
            pending: Vec::new(),
            trail: 0,
            ticks: 0.0,
            festival: if low_vision { 0 } else { festival(today(host)) },
            next_particle: 0.0,
            show_translators: false,
            last_mouse: [0, 0],
            credit: Credit::new(),
            size: [0, 0],
            focus: None,
            keyboard: false,
            icon,
        }
    }
    /// `init`: again each time the screen is shown.
    pub fn init(&mut self) {
        self.particles.clear();
        self.credit = Credit::new();
        self.focus = None;
        if self.show_translators {
            self.credit.show_translators();
        }
    }
    fn colour(&self, t: Text) -> Text {
        if self.festival > 1 { crate::text::colored(t, 0xF1E3A4) } else { t }
    }
    fn buttons(&self, cx: &super::gfx::Cx) -> [Dim; BUTTONS] {
        let (w, h) = (cx.width, cx.height);
        let (mods, plugins) = (tr("gui.jade.jade_settings", []), tr("gui.jade.plugin_settings", []));
        let widest = (cx.width(&mods) + 8).max(cx.width(&plugins) + 8).max(100);
        let widest = widest.min((w / 2 - 40).min(240));
        let y = h / 2 - 10;
        let credit = cx.width(&self.title());
        [
            Dim::new(w / 2 - 5 - widest, y, widest, 20),
            Dim::new(w / 2 + 5, y, widest, 20),
            Dim::new(w / 2 + 10 + widest, y, 20, 20),
            Dim::new(w / 2 - 50, h / 2 + 20, 100, 20),
            Dim::new((w as f32 * 0.5 - credit as f32 * 0.5) as i32, (h as f32 * 0.9 - 5.0) as i32, credit, 10),
        ]
    }
    fn title(&self) -> Text {
        self.colour(tr("gui.jade.by", [colored(lit("❤"), "red")]))
    }

    fn author(&mut self, d: Dim) {
        if self.festival == 2 || self.festival == 3 {
            self.festival = 3;
            return;
        }
        let r = &mut self.random;
        let lunar = self.festival == 99;
        let text = if lunar { "✐" } else { "❄" };
        let one = |_| match lunar {
            true if r.bool() => 0xA80000,
            true => 0xC01800,
            _ => reddish(1.0 - r.float() * 0.6),
        };
        let colors: Vec<u32> = (0..11).map(one).collect();
        for color in colors {
            let ox = r.between(-d.width / 2, d.width / 2);
            let x = self.size[0] as f32 * 0.5 + ox as f32;
            let y = r.between(d.y, d.y + d.height) as f32;
            let (dx, dy) = (ox as f32 * 0.08, -5.0 - r.float() * 3.0);
            let mut p = Particle::new(text, [x, y], [dx, dy], color, 0.75 + r.float() * 0.5);
            if lunar {
                p.age = 8.0 + r.float() * 5.0;
            }
            self.particles.push(p);
        }
    }
    fn populate(&mut self) {
        let r = &mut self.random;
        let text = if r.bool() { "UwU" } else { "OwO" };
        let colors: &[u32] = match r.int(7) {
            0 => &[0xE40303, 0xFF8C00, 0xFFED00, 0x008026, 0x732982, 0x732982],
            1 => &[0x5BCEFA, 0xF5A9B8, 0xFFFFFF, 0xF5A9B8, 0x5BCEFA],
            2 => &[0xD60270, 0xD60270, 0x9B4F96, 0x0038A8, 0x0038A8],
            3 => &[0xFF218C, 0xFF218C, 0xFFD800, 0xFFD800, 0x21B1FF, 0x21B1FF],
            4 => &[0x000000, 0xA3A3A3, 0xFFFFFF, 0x800080],
            5 => &[0xFF76A4, 0xFFFFFF, 0xC011D7, 0x000000, 0x2F3CBE],
            _ => &[0xFCF434, 0xFFFFFF, 0x9C59D1, 0x2C2C2C],
        };
        for color in colors {
            for _ in 0..5 {
                let turn = r.float() * std::f32::consts::TAU;
                let motion = [turn.cos() * 2.0, turn.sin() * 2.0];
                self.pending.push(Particle::new(text, [0.0, 0.0], motion, color | 0xFF00_0000, 1.0));
            }
        }
    }
    fn spawn(&mut self, mouse: [i32; 2]) {
        if self.ticks <= self.next_particle {
            return;
        }
        if self.festival == 3 {
            self.next_particle = self.ticks;
            if self.pending.is_empty() {
                self.populate();
            }
            if (0..2).all(|i| (mouse[i] - self.last_mouse[i]).abs() < 3) {
                return;
            }
            self.last_mouse = mouse;
            let mut p = self.pending.remove(0);
            (p.at, p.gravity, p.age) = (mouse.map(|v| v as f32), 0.0, 40.0);
            p.trail = Some(self.trail);
            self.trail += 1;
            self.particles.push(p);
            let oldest = self.trail.saturating_sub(50);
            for p in self.particles.iter_mut().filter(|p| p.trail.is_some_and(|t| t < oldest)) {
                p.persistent = false;
            }
        } else if self.festival == 1 {
            let r = &mut self.random;
            self.next_particle = self.ticks + 10.0 + r.float() * 10.0;
            // The alpha is already full, so Java's extra bits change nothing.
            let color = reddish(1.0 - r.float() * 0.6) | ((r.int(80) + 40) as u32) << 24;
            let x = r.between(40, self.size[0] + 100) as f32;
            let mut p = Particle::new("❄", [x, -20.0], [-0.3, 0.5], color, 2.0 + r.float());
            p.gravity = 0.0;
            self.particles.push(p);
        }
    }
    fn tick_particle(&mut self, cx: &super::gfx::Cx, i: usize, t: f32) {
        let (festival, r, p) = (self.festival, &mut self.random, &mut self.particles[i]);
        p.at[0] += p.motion[0] * t;
        p.at[1] += p.motion[1] * t;
        p.motion[1] += p.gravity * t;
        if festival == 3 {
            p.motion = p.motion.map(|m| m * 0.88);
            if p.age < 0.0 {
                p.persistent = false;
            }
        }
        let before = p.age > 0.0;
        p.age -= t;
        if festival == 99 && before && p.age <= 0.0 {
            p.text = if r.bool() { "✴" } else { "✳" };
            p.color = if r.bool() { 0xFFD427 } else { 0xF0C415 };
            let name = if r.bool() { "blast" } else { "large_blast" };
            cx.play(&format!("minecraft:entity.firework_rocket.{name}"), 0.7);
        }
        if !p.persistent {
            p.fade = (p.fade - t * 0.25).max(0.0);
        }
    }

    pub fn render(&mut self, g: &mut Gfx) {
        let (w, h) = (g.cx.width, g.cx.height);
        if self.size != [w, h] {
            self.size = [w, h];
            self.init();
        }
        self.ticks += g.delta;
        self.spawn([g.mouse_x, g.mouse_y]);
        let ds = self.buttons(g.cx);
        let focused = |s: &Self, i| s.keyboard && s.focus == Some(i);
        button(g, ds[0], &tr("gui.jade.jade_settings", []), true, focused(self, 0));
        button(g, ds[1], &tr("gui.jade.plugin_settings", []), true, focused(self, 1));
        button(g, ds[2], &lit(""), true, focused(self, 2));
        if let Some(icon) = &self.icon {
            g.item(icon, ds[2].x + 2, ds[2].y + 2, 16);
        }
        if g.mouse_over(ds[2]) {
            g.tooltip = Some(tr("gui.jade.profile_settings", []));
        }
        button(g, ds[3], &tr("gui.done", []), true, focused(self, 3));
        self.render_credit(g, ds[4]);

        let (left, top) = (w / 2 - 105, h / 4 - 20);
        let name = lit(crate::names::full_name(crate::MOD).unwrap_or_else(|| "Jade".into()));
        g.posed(left as f32, top as f32, 2.0, |g| g.text(&name, 0, 0, 0xFFFF_FFFF));
        self.title_y.tick(g.delta);
        let (x, y) = ((g.mouse_x - left) as f32, (g.mouse_y - top) as f32);
        let value = self.title_y.value;
        g.posed(left as f32, top as f32, 1.0, |g| {
            self.fancy(g, &i18n("gui.jade.configuration.desc1"), value.min(20.0), 20.0, x, y);
            let second = i18n("gui.jade.configuration.desc2");
            if !second.is_empty() {
                self.fancy(g, &second, (value + 3.0).min(32.0), 32.0, x, y);
            }
        });
        for i in 0..self.particles.len() {
            self.tick_particle(g.cx, i, g.delta);
        }
        self.particles.retain(|p| p.at[1] <= (h + 20) as f32);
        for p in &self.particles {
            if self.festival == 99 && p.age < -4.0 {
                continue;
            }
            let mut color = p.color;
            let mut turn = 0.0;
            if self.festival == 1 {
                turn = p.age / 50.0;
                let far = (g.mouse_x as f32 - p.at[0]).abs() + (g.mouse_y as f32 - p.at[1]).abs();
                color = apply_alpha(color, (far / 50.0).clamp(0.25, 1.0));
            } else if p.fade != 1.0 {
                color = apply_alpha(color, p.fade);
            }
            g.turned(p.at[0], p.at[1], p.scale, turn, |g| g.text(&lit(p.text), 0, 0, color));
        }
    }
    /// `drawFancyTitle`: the text with two glints, one passing and one at the pointer.
    fn fancy(&self, g: &mut Gfx, text: &str, y: f32, expect: f32, mx: f32, my: f32) {
        let dist = (y - expect).abs();
        if dist >= 9.0 {
            return;
        }
        let color = apply_alpha(0xFFAA_AAAA, 1.0 - dist / 10.0);
        let glint = (self.ticks - y / 5.0) % 90.0 / 45.0 * self.size[0] as f32;
        let strength = 1.0 - ((my - y).abs() / 20.0).clamp(0.0, 1.0);
        let (mut parts, mut x) = (Vec::new(), 0);
        for (c, style, base) in formatted(text) {
            let s = c.to_string();
            let w = g.cx.str_width(&s);
            let at = (x + w / 2) as f32;
            x += w;
            let near = |to: f32| (1.0 - (at - to).abs() / 20.0).clamp(0.0, 1.0) * 0.35;
            let by = (0.65 + near(glint)).max(0.65 + near(mx) * strength);
            parts.push(crate::text::colored(lit(s).with_style(style), scale_rgb(base, by)));
        }
        g.posed(0.0, y, 1.0, |g| g.text(&join(parts), 0, 0, color));
    }
    fn render_credit(&mut self, g: &mut Gfx, d: Dim) {
        let over = g.mouse_over(d);
        let hovered = over || self.keyboard && self.focus == Some(4);
        let c = &mut self.credit;
        let mut hit = false;
        if !c.old_hovered && hovered {
            c.progress.target = 1.0;
        } else if !hovered {
            c.progress.target = 0.0;
        } else if c.progress.value > 0.5 {
            c.progress.target = 0.0;
            hit = true;
        }
        if hit {
            self.author(d);
        }
        let c = &mut self.credit;
        c.progress.tick(g.delta);
        c.progress.value = c.progress.value.min(0.6);
        let mut alpha: f32 = if hovered { 170.0 } else { 85.0 };
        if c.shown && !c.translators.is_empty() {
            c.time += g.delta;
            if c.time > 60.0 {
                c.next_translator();
            }
            if !hovered && c.translators.len() > 1 {
                if c.time < 5.0 {
                    alpha *= c.time / 5.0;
                } else if 60.0 - c.time < 5.0 {
                    alpha *= (60.0 - c.time) / 5.0;
                }
                alpha = alpha.max(17.0);
            }
        }
        c.old_hovered = hovered;
        let scale = 1.0 + c.progress.value * 0.2;
        let message = c.message.clone();
        let text = match message {
            _ if hovered => self.colour(tr("gui.jade.by.hovered", [])),
            Some(m) => m,
            None => self.title(),
        };
        let half = g.cx.width(&text) as f32 * -0.5;
        g.posed(d.x as f32 + d.width as f32 * 0.5, d.y as f32, scale, |g| {
            g.posed(half, 0.0, 1.0, |g| g.text(&text, 0, 0, 0xFF_FFFF | (alpha as u32) << 24));
        });
        if over {
            g.request_cursor(mod_api::CursorShape::PointingHand);
        }
    }

    fn press(&mut self, cx: &super::gfx::Cx, i: usize, todo: &mut Vec<Todo>) -> Goto {
        cx.play_down_sound();
        let child = |s: &mut Self, w| {
            s.title_y.start(s.title_y.target);
            s.show_translators = true;
            Goto::Child(w)
        };
        match i {
            0 => child(self, Which::Jade),
            1 => child(self, Which::Plugins),
            2 => child(self, Which::Profiles),
            3 => Goto::Close,
            _ => {
                todo.push(Todo::Open("https://www.curseforge.com/members/snownee_/projects".into()));
                Goto::Stay
            }
        }
    }
    pub fn mouse_clicked(&mut self, cx: &super::gfx::Cx, e: &MouseEvent, todo: &mut Vec<Todo>) -> Goto {
        self.keyboard = false;
        let hit = self.buttons(cx).iter().position(|d| d.contains(e.x, e.y)).filter(|_| e.button == 0);
        self.focus = hit.or(self.focus);
        hit.map_or(Goto::Stay, |i| self.press(cx, i, todo))
    }
    pub fn key_pressed(&mut self, cx: &super::gfx::Cx, e: &KeyEvent, todo: &mut Vec<Todo>) -> Goto {
        let step = match e.name() {
            "escape" => return Goto::Close,
            "tab" if e.has_shift_down() => -1,
            "left" | "up" => -1,
            "tab" | "right" | "down" => 1,
            _ if e.is_selection() => return self.focus.map_or(Goto::Stay, |i| self.press(cx, i, todo)),
            _ => return Goto::Stay,
        };
        self.keyboard = true;
        let n = BUTTONS as i32;
        let at = self.focus.map_or(if step > 0 { -1 } else { n }, |i| i as i32);
        self.focus = Some((at + step).rem_euclid(n) as usize);
        Goto::Stay
    }
}

/// `ARGB.scaleRGB`.
fn scale_rgb(color: u32, by: f32) -> u32 {
    let one = |shift: u32| (((color >> shift & 0xFF) as f32 * by) as u32).min(255) << shift;
    one(16) | one(8) | one(0)
}

/// `StringDecomposer.iterateFormatted`: characters with the style of the codes before them.
fn formatted(text: &str) -> Vec<(char, TextStyle, u32)> {
    const COLORS: [u32; 16] = [
        0x000000, 0x0000AA, 0x00AA00, 0x00AAAA, 0xAA0000, 0xAA00AA, 0xFFAA00, 0xAAAAAA, 0x555555, 0x5555FF, 0x55FF55,
        0x55FFFF, 0xFF5555, 0xFF55FF, 0xFFFF55, 0xFFFFFF,
    ];
    let empty = || style_of(&crate::json::J::Obj(Vec::new()));
    let (mut style, mut color) = (empty(), 0xAAAAAA);
    let mut out = Vec::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '§' {
            out.push((c, style.clone(), color));
            continue;
        }
        match chars.next().map(|c| c.to_ascii_lowercase()) {
            Some(c) if c.is_ascii_hexdigit() => {
                (style, color) = (empty(), COLORS[c.to_digit(16).unwrap_or(7) as usize]);
            }
            Some('k') => style.obfuscated = Some(true),
            Some('l') => style.bold = Some(true),
            Some('m') => style.strikethrough = Some(true),
            Some('n') => style.underlined = Some(true),
            Some('o') => style.italic = Some(true),
            Some('r') => (style, color) = (empty(), 0xAAAAAA),
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `new java.util.Random(42)`: nextInt(10) gives 0, 3, 8.
    #[test]
    fn random_is_javas() {
        let mut r = Random::new(42);
        assert_eq!([r.int(10), r.int(10), r.int(10)], [0, 3, 8]);
    }
    #[test]
    fn festivals() {
        assert_eq!(festival([2026, 12, 25]), 1);
        assert_eq!(festival([2026, 2, 16]), 99);
        assert_eq!(festival([2026, 2, 20]), 0);
        assert_eq!(festival([2027, 2, 8]), 99);
        assert_eq!(festival([2026, 6, 28]), 2);
    }
}
