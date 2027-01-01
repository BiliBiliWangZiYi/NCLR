//! The enchanting altar, the redstone lab, the perk respec and the draftsman, drawn like the perk screen (see `sky`): the same
//! smoky turning sky, each group a constellation (the altar's tools, armour and weapons; the lab's
//! one; a transmitter's actions and its targets), the hovered star's card along the bottom. A book is a star on a ring round its group's
//! root, its level written under it; a click on it sends `progression:panel:<kind>:<id>` and the
//! server answers with the screen as it is now. ← → (A D, the wheel, a click on a neighbour) turn
//! to the next group.
//!
//! The server sends it on `serverkeys:panel` (progression 3.4 and later, to a client whose hello
//! says 5 or more): see [`Panel::parse`]. It takes the place of the perk map on this mod's
//! screen until the server opens the map again.

use crate::sky::{alpha, backdrop, chevron, diamond, dim, disc, hash, line, mix, ring, rule, star_look, text_c};
use crate::{inside, text_w, wrap};
use mod_api::*;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use crate::clock::Instant;

/// From the server: the altar's or the lab's screen.
pub const CHANNEL: &str = "serverkeys:panel";

/// The bar along the top, the smallest card along the bottom and the line under it (as `sky`).
const TOP: f32 = 20.0;
const PANEL: f32 = 78.0;
const BOTTOM: f32 = 16.0;
/// Neighbour groups further than this from the middle are not drawn.
const SHOWN: f32 = 1.6;

/// (Ukrainian, English, Russian).
type W = (&'static str, &'static str, &'static str);
const PERKS: W = ("« Перки", "« Perks", "« Перки");
const TIP: W = ("← → групи · Esc: закрити", "← → groups · Esc: close", "← → группы · Esc: закрыть");
const HOVER: W = ("Наведи на зірку, щоб побачити більше", "Hover a star to see more", "Наведи на звезду, чтобы увидеть больше");

/// The player's language, as the shared labels say it.
fn word(words: &W) -> &'static str {
    match crate::words::t("Ціна") {
        "Price" => words.1,
        "Цена" => words.2,
        _ => words.0,
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Star {
    pub id: String,
    /// `max`, `owned`, `buy`, `poor` or `locked`, as on the perk map.
    pub state: String,
    /// Under the star: a book's level, a switch's state.
    pub mark: String,
    /// Dots under the star: so many of `max` lit (a book's levels above vanilla).
    pub level: u32,
    pub max: u32,
    pub name: String,
    pub about: String,
    pub status: String,
    pub good: bool,
    pub hint: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Group {
    pub id: String,
    pub name: String,
    pub about: String,
    pub stars: Vec<Star>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Panel {
    /// `altar` or `lab`: the clicks go back with it.
    pub kind: String,
    pub title: String,
    pub label: String,
    pub value: String,
    pub tip: String,
    pub groups: Vec<Group>,
}

impl Panel {
    /// Lines of tab-separated fields: `P` kind, open (1/0), title, label, value, tip; `G` id,
    /// name, about; `N` (a star of the last group) id, state, mark, level, max, name, about,
    /// status, good (1/0), hint. Returns the panel and whether to open the screen.
    pub fn parse(text: &str) -> Option<(Panel, bool)> {
        let mut p = Panel::default();
        let mut open = false;
        let mut header = false;
        let cut = |s: &str, n: usize| s.chars().take(n).collect::<String>();
        for l in text.lines() {
            let f: Vec<&str> = l.split('\t').collect();
            match f.first().copied() {
                Some("P") if f.len() >= 7 => {
                    if !f[1].chars().all(|c| c.is_ascii_lowercase()) || f[1].is_empty() || f[1].len() > 16 {
                        return None;
                    }
                    p.kind = f[1].to_owned();
                    open = f[2] == "1";
                    p.title = cut(f[3], 48);
                    p.label = cut(f[4], 32);
                    p.value = cut(f[5], 24);
                    p.tip = cut(f[6], 80);
                    header = true;
                }
                Some("G") if f.len() >= 4 && p.groups.len() < 12 => {
                    p.groups.push(Group { id: cut(f[1], 32), name: cut(f[2], 32), about: cut(f[3], 600), stars: Vec::new() });
                }
                Some("N") if f.len() >= 11 => {
                    let Some(g) = p.groups.last_mut() else { continue };
                    if g.stars.len() >= 16 {
                        continue;
                    }
                    g.stars.push(Star {
                        id: cut(f[1], 32),
                        state: cut(f[2], 8),
                        mark: cut(f[3], 16),
                        level: f[4].parse::<u32>().unwrap_or(0).min(10),
                        max: f[5].parse::<u32>().unwrap_or(0).min(10),
                        name: cut(f[6], 48),
                        about: cut(f[7], 600),
                        status: cut(f[8], 80),
                        good: f[9] == "1",
                        hint: cut(f[10], 80),
                    });
                }
                _ => {}
            }
        }
        header.then_some((p, open))
    }
}

/// What the screen holds between frames.
struct Screen {
    panel: Panel,
    /// The chosen group, and where the turning sky stands (with fractions while it turns).
    sel: usize,
    view: f32,
    drawn: Option<Instant>,
}

static SHOWN_NOW: AtomicBool = AtomicBool::new(false);
static SCREEN: Mutex<Option<Screen>> = Mutex::new(None);

fn screen() -> std::sync::MutexGuard<'static, Option<Screen>> {
    SCREEN.lock().unwrap_or_else(|p| p.into_inner())
}

/// Whether this mod's screen shows the altar or the lab (not the perk map).
pub fn shown() -> bool {
    SHOWN_NOW.load(Ordering::Relaxed)
}

/// The perk map takes the screen again.
pub fn hide() {
    SHOWN_NOW.store(false, Ordering::Relaxed);
}

/// The server's screen: kept (the chosen group stays when it is the same kind), and shown when
/// the server says to open it. Returns whether to open the mod's screen.
pub fn receive(text: &str) -> bool {
    let Some((panel, open)) = Panel::parse(text) else {
        eprintln!("[serverkeys] the server sent an altar or lab screen this version can't read");
        return false;
    };
    let mut s = screen();
    match s.as_mut() {
        Some(old) if old.panel.kind == panel.kind => {
            old.sel = old.sel.min(panel.groups.len().saturating_sub(1));
            old.panel = panel;
        }
        _ => *s = Some(Screen { panel, sel: 0, view: 0.0, drawn: None }),
    }
    if open {
        SHOWN_NOW.store(true, Ordering::Relaxed);
    }
    open
}

/// Forget it (the server is gone).
pub fn clear() {
    hide();
    *screen() = None;
}

/// `v` into `-n/2..n/2`: the groups are a wheel.
fn around(v: f32, n: usize) -> f32 {
    let n = n.max(1) as f32;
    let mut v = v % n;
    if v > n / 2.0 {
        v -= n;
    } else if v < -n / 2.0 {
        v += n;
    }
    v
}

/// Where things are on a screen of `rect` for a view at `view`.
struct Layout<'p> {
    panel: &'p Panel,
    rect: [f32; 4],
    /// The sky between the top bar and the card.
    area: [f32; 4],
    view: f32,
    spacing: f32,
    /// The ring's half width and half height in the middle.
    rx: f32,
    ry: f32,
    mid_y: f32,
}

impl<'p> Layout<'p> {
    fn new(panel: &'p Panel, rect: [f32; 4], view: f32) -> Layout<'p> {
        let [x0, y0, w, h] = rect;
        let area = [x0, y0 + TOP + 16.0, w, (h - TOP - 16.0 - PANEL - BOTTOM).max(80.0)];
        // Room under each star for its mark and two lines of name.
        let ry = ((area[3] - 70.0) / 2.0).clamp(24.0, 120.0);
        let rx = (w * 0.30).min(ry * 1.9).max(40.0);
        let mid_y = area[1] + 8.0 + ry + 4.0;
        Layout { panel, rect, area, view, spacing: w * 0.5, rx, ry, mid_y }
    }

    fn offset(&self, g: usize) -> f32 {
        around(g as f32 - self.view, self.panel.groups.len())
    }

    /// Group `g`'s centre, its scale and brightness.
    fn place(&self, g: usize) -> ([f32; 2], f32, f32) {
        let o = self.offset(g);
        let a = o.abs();
        let cx = self.area[0] + self.area[2] / 2.0 + o * self.spacing;
        ([cx, self.mid_y], 1.0 / (1.0 + 0.6 * a), (1.0 - 0.5 * a).clamp(0.18, 1.0))
    }

    /// Where star `i` of group `g` is: round the ring from the top, clockwise.
    fn at(&self, g: usize, i: usize) -> [f32; 2] {
        let (c, scale, _) = self.place(g);
        let n = self.panel.groups[g].stars.len().max(1);
        let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * i as f32 / n as f32;
        // A few stars sit on a smaller ring, so they don't stand too far apart.
        let k = if n <= 4 { 0.7 } else { 1.0 };
        [c[0] + a.cos() * self.rx * k * scale, c[1] + a.sin() * self.ry * k * scale]
    }

    fn centred(&self) -> Option<usize> {
        (0..self.panel.groups.len()).min_by(|a, b| self.offset(*a).abs().total_cmp(&self.offset(*b).abs()))
    }

    /// The star under `mouse` (group, star; None for the root), once the sky has nearly stopped.
    fn hit(&self, mouse: [f32; 2]) -> Option<(usize, Option<usize>)> {
        let g = self.centred()?;
        if self.offset(g).abs() > 0.3 || !inside(self.area, mouse) {
            return None;
        }
        let near = |p: [f32; 2], r: f32| (p[0] - mouse[0]).hypot(p[1] - mouse[1]) <= r;
        let star = (0..self.panel.groups[g].stars.len()).find(|i| near(self.at(g, *i), 10.0));
        if star.is_some() {
            return Some((g, star));
        }
        near(self.place(g).0, 12.0).then_some((g, None))
    }

    fn group_at(&self, mouse: [f32; 2]) -> Option<usize> {
        if !inside(self.area, mouse) {
            return None;
        }
        (0..self.panel.groups.len())
            .filter(|g| {
                let o = self.offset(*g).abs();
                o > 0.5 && o < SHOWN
            })
            .find(|g| (mouse[0] - self.place(*g).0[0]).abs() < self.spacing * 0.35)
    }

    fn arrows(&self) -> ([f32; 4], [f32; 4]) {
        let [x0, y0, w, h] = self.area;
        let y = y0 + h / 2.0 - 12.0;
        ([x0 + 4.0, y, 16.0, 24.0], [x0 + w - 20.0, y, 16.0, 24.0])
    }

    /// The top bar's button back to the perk map.
    fn back(&self) -> [f32; 4] {
        let [x0, y0, w, _] = self.rect;
        let bw = text_w(&w_upper(&PERKS)) + 8.0;
        [x0 + w - 6.0 - bw, y0 + 3.0, bw, TOP - 6.0]
    }
}

fn w_upper(words: &W) -> String {
    word(words).to_uppercase()
}

/// One group's constellation: spokes from its root, a faint ring through its stars.
fn draw_group(host: &dyn ClientHost, batch: &mut dyn DrawContext, lay: &Layout<'_>, g: usize, t: f32, hovered: Option<(usize, Option<usize>)>) {
    let group = &lay.panel.groups[g];
    let (c, scale, bright) = lay.place(g);
    let n = group.stars.len();
    let lit = |s: &Star| matches!(s.state.as_str(), "max" | "owned" | "buy");
    for i in 0..n {
        let (p, q) = (lay.at(g, i), lay.at(g, (i + 1) % n));
        if n > 2 {
            line(host, batch, p, q, 1.0, alpha(0x5070_7E9C, bright));
        }
        let s = &group.stars[i];
        if lit(s) {
            line(host, batch, c, p, 3.0 * scale, alpha(0x30A8_C8FF, bright));
            line(host, batch, c, p, 1.2, alpha(0xC8E8_F0F6, bright));
        } else {
            line(host, batch, c, p, 1.0, alpha(0x5A86_94B0, bright));
        }
    }
    // The root: a bigger star with two rings, the group's name under it.
    let pulse = (t * 1.4).sin();
    let (rc, rcore, _) = star_look("branch");
    disc(host, batch, c, 14.0 * scale, alpha(0xFF9C_C0F0, 0.08 * bright));
    ring(host, batch, c, (rcore + 4.0) * scale + 1.0, 1.0, alpha(0xFFD8_E4FF, 0.7 * bright));
    ring(host, batch, c, (rcore + 7.0) * scale + 1.0 + pulse, 1.0, alpha(0xFFD8_E4FF, 0.25 * bright));
    if hovered == Some((g, None)) {
        ring(host, batch, c, rcore + 9.0, 1.5, 0xFFFF_FFFF);
    }
    disc(host, batch, c, rcore * (0.65 + 0.35 * scale), mix(0xFF00_0000, rc, bright.max(0.3)));
    text_c(host, batch, &group.name.to_uppercase(), c[0], c[1] + 14.0 * scale + 2.0, dim(0xF2F4_F8, bright));
    // The stars.
    for (i, s) in group.stars.iter().enumerate() {
        let p = lay.at(g, i);
        let (color, core, glow) = star_look(&s.state);
        let core = core * (0.65 + 0.35 * scale);
        let tw = 0.75 + 0.25 * (t * (1.1 + hash(i as u32 + 40 * g as u32, 9)) + 6.3 * hash(i as u32, 10)).sin();
        let shine = glow * bright * tw;
        disc(host, batch, p, core * 5.0, alpha(0xFF9C_C0F0, 0.06 * shine));
        disc(host, batch, p, core * 2.8, alpha(0xFFB8_D4FF, 0.14 * shine));
        let ray = match s.state.as_str() {
            "max" => core * 4.5,
            "owned" => core * 3.4,
            "buy" => core * (2.4 + 1.2 * (t * 3.0).sin().abs()),
            _ => 0.0,
        } * tw;
        if ray > 0.0 {
            let c2 = alpha(0xFFF0_F6FF, 0.6 * bright);
            line(host, batch, [p[0] - ray, p[1]], [p[0] + ray, p[1]], 1.0, c2);
            line(host, batch, [p[0], p[1] - ray], [p[0], p[1] + ray], 1.0, c2);
            let d = ray * 0.45;
            line(host, batch, [p[0] - d, p[1] - d], [p[0] + d, p[1] + d], 1.0, alpha(c2, 0.5));
            line(host, batch, [p[0] - d, p[1] + d], [p[0] + d, p[1] - d], 1.0, alpha(c2, 0.5));
        }
        if s.state == "buy" {
            let k = 0.5 + 0.5 * (t * 2.6).sin();
            ring(host, batch, p, core + 3.0 + k * 2.5, 1.0, alpha(0xFFB8_DCFF, (0.35 + 0.4 * k) * bright));
        }
        if hovered == Some((g, Some(i))) {
            ring(host, batch, p, core + 6.0, 1.5, 0xFFFF_FFFF);
            disc(host, batch, p, core * 2.0, 0x50FF_FFFF);
        }
        disc(host, batch, p, core, mix(0xFF00_0000, color, bright.max(0.3)));
        if scale < 0.8 {
            continue;
        }
        // Under it: the dots, the mark (a book's level, a switch's state) and the name.
        let mut y = p[1] + core + 4.0;
        if s.max > 0 {
            let (dot, gap) = (2.0, 2.0);
            let total = s.max as f32 * dot + (s.max - 1) as f32 * gap;
            let mut x = p[0] - total / 2.0;
            for k in 0..s.max {
                let fill = if k < s.level {
                    if s.state == "max" { 0xFFFF_D98A } else { 0xFFE8_F0FF }
                } else {
                    0x806A_7690
                };
                batch.fill([x.round(), y.round(), dot, dot], alpha(fill, bright));
                x += dot + gap;
            }
            y += 4.0;
        }
        let strong = lit(s);
        if !s.mark.is_empty() {
            let mc = match s.state.as_str() {
                "max" => 0xFFD9_8A,
                _ if strong => 0xE8F0_FF,
                _ => 0x6A76_90,
            };
            text_c(host, batch, &s.mark, p[0], y, dim(mc, bright));
            y += 10.0;
        }
        let nc = if strong { 0xC4CA_D4 } else { 0x6E78_8C };
        for l in wrap(&s.name, 14).iter().take(2) {
            text_c(host, batch, l, p[0], y, dim(nc, bright));
            y += 9.0;
        }
    }
}

/// The card along the bottom: the hovered star's, or the middle group's.
fn draw_card(host: &dyn ClientHost, batch: &mut dyn DrawContext, lay: &Layout<'_>, g: usize, star: Option<usize>) {
    let [x0, y0, w, h] = lay.rect;
    let group = &lay.panel.groups[g];
    let pw = (w * 0.62).clamp(220.0, 420.0);
    let chars = (((pw - 16.0) / 6.0) as usize).max(20);
    let cx = x0 + w / 2.0;
    let (title, about) = match star.map(|i| &group.stars[i]) {
        Some(s) if s.mark.is_empty() => (s.name.to_uppercase(), s.about.as_str()),
        Some(s) => (format!("{}   {}", s.name.to_uppercase(), s.mark), s.about.as_str()),
        None => (group.name.to_uppercase(), group.about.as_str()),
    };
    let mut lines: Vec<(String, u32)> = Vec::new();
    for part in about.split('¶') {
        let color = if crate::words::is_now(part) { 0xA8DC_A8 } else { 0xC4CA_D4 };
        for l in wrap(part, chars) {
            lines.push((l, color));
        }
    }
    let mut status: Vec<(String, u32)> = Vec::new();
    match star.map(|i| &group.stars[i]) {
        Some(s) => {
            if !s.status.is_empty() {
                status.push((s.status.clone(), if s.good { 0xA8E8_A0 } else { 0xE08C_80 }));
            }
            if !s.hint.is_empty() {
                let usable = matches!(s.state.as_str(), "max" | "owned" | "buy");
                status.push((s.hint.clone(), if usable { 0xE8E0_C8 } else { 0xE08C_80 }));
            }
        }
        None => status.push((word(&HOVER).to_owned(), 0x8C96_A8)),
    }
    let ph = (26.0 + 10.0 * (lines.len() + 1) as f32 + 4.0).max(PANEL);
    let top = y0 + h - BOTTOM - ph;
    for k in 0..8 {
        let f = k as f32 / 8.0;
        batch.fill([x0, top - 16.0 + 2.0 * k as f32, w, 2.0], alpha(0xFF04_060A, 0.08 + 0.5 * f));
    }
    batch.fill([x0, top, w, ph + BOTTOM], 0xC804_060A);
    rule(host, batch, cx, top + 3.0, pw / 2.0, 0xFFC8_D0DC);
    text_c(host, batch, &title, cx, top + 9.0, 0xFFFF_FF);
    let mut y = top + 22.0;
    for (l, color) in &lines {
        text_c(host, batch, l, cx, y, *color);
        y += 10.0;
    }
    let sep = "   ·   ";
    let joined: Vec<&str> = status.iter().map(|(s, _)| s.as_str()).collect();
    let mut x = cx - text_w(&joined.join(sep)) / 2.0;
    for (k, (s, color)) in status.iter().enumerate() {
        if k > 0 {
            batch.text(sep, [x.round(), y.round()], crate::opaque(0x5A64_78), true);
            x += text_w(sep);
        }
        batch.text(s, [x.round(), y.round()], crate::opaque(*color), true);
        x += text_w(s);
    }
}

/// The top bar: the label and value on the left, the title in the middle, the way back on the right.
fn draw_top(host: &dyn ClientHost, batch: &mut dyn DrawContext, lay: &Layout<'_>, mouse: [f32; 2]) {
    let [x0, y0, w, _] = lay.rect;
    for k in 0..6 {
        let f = k as f32 / 6.0;
        batch.fill([x0, y0 + TOP + 2.0 * k as f32, w, 2.0], alpha(0xFF04_060A, 0.45 * (1.0 - f)));
    }
    batch.fill([x0, y0, w, TOP], 0xB804_060A);
    let p = lay.panel;
    if !p.label.is_empty() {
        let label = format!("{}:", p.label.to_uppercase());
        batch.text(&label, [x0 + 8.0, y0 + 6.0], crate::opaque(0xC4CA_D4), true);
        batch.text(&p.value, [x0 + 12.0 + text_w(&label), y0 + 6.0], crate::opaque(0xFFE6_A0), true);
    }
    text_c(host, batch, &p.title.to_uppercase(), x0 + w / 2.0, y0 + 6.0, 0xF2F4_F8);
    let r = lay.back();
    let over = inside(r, mouse);
    text_c(host, batch, &w_upper(&PERKS), r[0] + r[2] / 2.0, r[1] + 3.0, if over { 0xFFFF_FF } else { 0x9AA4_B6 });
    if over {
        batch.fill([r[0] + 2.0, r[1] + r[3] - 1.0, r[2] - 4.0, 1.0], 0xFFE6_EEFA);
    }
}

/// The whole screen. `t`: seconds since the mod started.
pub fn draw(host: &dyn ClientHost, batch: &mut dyn DrawContext, rect: [f32; 4], mouse: [f32; 2], t: f32) {
    let (panel, view) = {
        let mut s = screen();
        let Some(sc) = s.as_mut() else { return };
        let n = sc.panel.groups.len();
        let dt = sc.drawn.map_or(1.0, |d| d.elapsed().as_secs_f32());
        sc.drawn = Some(Instant::now());
        sc.view = if dt >= 1.0 || n == 0 { sc.sel as f32 } else { crate::sky::turn(sc.view, sc.sel, n, dt) };
        (sc.panel.clone(), sc.view)
    };
    backdrop(host, batch, rect, view, t);
    let lay = Layout::new(&panel, rect, view);
    let hovered = lay.hit(mouse);
    let centred = lay.centred();
    if let Some(g) = centred {
        let (c, scale, bright) = lay.place(g);
        for k in 0..4 {
            disc(host, batch, c, lay.ry * 1.3 * scale * (0.55 + 0.17 * k as f32), alpha(0xFF6C_84B0, 0.035 * bright));
        }
    }
    let mut order: Vec<usize> = (0..panel.groups.len()).filter(|g| lay.offset(*g).abs() < SHOWN).collect();
    order.sort_by(|a, b| lay.offset(*b).abs().total_cmp(&lay.offset(*a).abs()));
    for g in order {
        draw_group(host, batch, &lay, g, t, hovered);
    }
    if panel.groups.len() > 1 {
        let (l, r) = lay.arrows();
        chevron(host, batch, l, -1.0, if inside(l, mouse) { 0xFFFF_FFFF } else { 0x908C_96A8 });
        chevron(host, batch, r, 1.0, if inside(r, mouse) { 0xFFFF_FFFF } else { 0x908C_96A8 });
        if let Some(cg) = centred {
            let n = panel.groups.len();
            let gap = 9.0;
            let [x0, y0, w, _] = rect;
            let left = x0 + w / 2.0 - gap * (n as f32 - 1.0) / 2.0;
            for g in 0..n {
                let on = g == cg;
                diamond(host, batch, [left + gap * g as f32, y0 + TOP + 8.0], if on { 3.0 } else { 2.0 }, if on { 0xFFF2_F4F8 } else { 0x806A_7690 });
            }
        }
    }
    draw_top(host, batch, &lay, mouse);
    match (hovered, centred) {
        (Some((g, star)), _) => draw_card(host, batch, &lay, g, star),
        (None, Some(g)) => draw_card(host, batch, &lay, g, None),
        _ => {}
    }
    // The tips along the very bottom.
    let [x0, y0, w, h] = rect;
    let y = y0 + h - BOTTOM + 4.0;
    text_c(host, batch, &panel.tip, x0 + w / 2.0, y, 0x8C96_A8);
    let tip = word(&TIP);
    batch.text(tip, [x0 + w - text_w(tip) - 6.0, y], crate::opaque(0x5A64_78), true);
}

/// Turns `step` groups on, round the wheel.
pub fn step(step: i32) {
    let mut s = screen();
    if let Some(sc) = s.as_mut() {
        let n = sc.panel.groups.len();
        if n > 0 {
            sc.sel = (sc.sel as i32 + step).rem_euclid(n as i32) as usize;
        }
    }
}

/// ← → (A D) turn the sky.
pub fn key(key: &str) -> bool {
    let n = match key {
        "key.keyboard.left" | "key.keyboard.a" => -1,
        "key.keyboard.right" | "key.keyboard.d" => 1,
        _ => return false,
    };
    step(n);
    true
}

/// A left click: the message for the server, if any.
pub fn click(rect: [f32; 4], mouse: [f32; 2]) -> Option<String> {
    let mut s = screen();
    let sc = s.as_mut()?;
    let lay = Layout::new(&sc.panel, rect, sc.view);
    if inside(lay.back(), mouse) {
        return Some("progression:perks".to_owned());
    }
    if let Some((g, Some(i))) = lay.hit(mouse) {
        return Some(format!("progression:panel:{}:{}", sc.panel.kind, sc.panel.groups[g].stars[i].id));
    }
    let (l, r) = lay.arrows();
    let n = sc.panel.groups.len();
    if n > 1 && inside(l, mouse) {
        sc.sel = (sc.sel + n - 1) % n;
    } else if n > 1 && inside(r, mouse) {
        sc.sel = (sc.sel + 1) % n;
    } else if let Some(g) = lay.group_at(mouse) {
        sc.sel = g;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALTAR: &str = "P\taltar\t1\tВівтар надчар\tРівні досвіду\t23\tКлік по зірці: купити книгу\n\
        G\ttools\tІнструменти\tПерк «Вівтар інструментів»: 1 з 3\n\
        N\tefficiency\tbuy\tVI\t1\t3\tЕфективність\tВанільний максимум V, вівтар дає до VIII\tЦіна: 30 ванільних рівнів\t1\tКлік: купити Ефективність VI\n\
        N\tfortune\tlocked\tIII\t0\t2\tУдача\tВідкривається\tЦіна: 30 ванільних рівнів\t0\t\n\
        G\tarmor\tБроня\t-\n";

    #[test]
    fn parses() {
        let (p, open) = Panel::parse(ALTAR).unwrap();
        assert!(open);
        assert_eq!(p.kind, "altar");
        assert_eq!(p.value, "23");
        assert_eq!(p.groups.len(), 2);
        assert_eq!(p.groups[0].stars.len(), 2);
        assert_eq!(p.groups[0].stars[0].mark, "VI");
        assert!(p.groups[0].stars[0].good);
        assert_eq!(p.groups[0].stars[1].max, 2);
        assert!(Panel::parse("N\tx\n").is_none());
        assert!(Panel::parse("P\tBad Kind\t1\tt\tl\tv\ttip\n").is_none());
    }

    #[test]
    fn stars_are_hittable_in_the_middle() {
        let (p, _) = Panel::parse(ALTAR).unwrap();
        let lay = Layout::new(&p, [0.0, 0.0, 640.0, 360.0], 0.0);
        let at = lay.at(0, 0);
        assert_eq!(lay.hit(at), Some((0, Some(0))));
        assert_eq!(lay.hit(lay.place(0).0), Some((0, None)));
        // The neighbour group is not clickable, only turned to.
        assert_eq!(lay.hit(lay.place(1).0), None);
    }
}
