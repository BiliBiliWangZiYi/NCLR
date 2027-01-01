//! What `WLGraphics2D` gives the library's widgets, over Horizon's `gui_paint`: rounded fills and
//! outlines as triangles with a one-pixel feathered edge, soft shadows, SF Pro text and icons from
//! the atlases `gen_assets.py` builds. Coordinates are GUI pixels, as in the Java.
//!
//! The library's "liquid glass" is a set of shaders (refraction, lens, glare) that a mod cannot run
//! on Horizon: a glass surface is drawn here as its tint over the blurred world, with its outline and
//! drop shadow.

use std::borrow::Cow;

use mod_api::client::hud_layout::{Blend, GuiVertex, PoseOp};
use mod_api::{DrawContext, GuiDraw, Identifier};

use crate::font_table as ft;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    Regular = 0,
    Medium = 1,
    Bold = 2,
}

/// `Theme.alpha(rgb, alpha)`.
pub fn alpha(rgb: u32, a: f32) -> u32 {
    (((a.clamp(0.0, 1.0) * 255.0).round() as u32) << 24) | (rgb & 0x00FF_FFFF)
}

/// `ColorUtils.withAlpha(argb, factor)`: the colour's own alpha times `factor`.
pub fn fade(argb: u32, factor: f32) -> u32 {
    let a = ((argb >> 24) as f32 * factor.clamp(0.0, 1.0)).round() as u32;
    (a.min(255) << 24) | (argb & 0x00FF_FFFF)
}

/// `ColorUtils.lerpColor`.
pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let channel = |shift: u32| {
        let x = ((a >> shift) & 0xFF) as f32;
        let y = ((b >> shift) & 0xFF) as f32;
        (x + (y - x) * t).round() as u32
    };
    (channel(24) << 24) | (channel(16) << 16) | (channel(8) << 8) | channel(0)
}

/// `font.width(text, size)`.
pub fn text_width(face: Face, text: &str, size: f32) -> f32 {
    text.chars().map(|c| advance(face, c)).sum::<f32>() * size
}

fn glyph_index(c: char) -> usize {
    if (' '..='~').contains(&c) {
        c as usize - 32
    } else {
        ft::CHARS.chars().position(|x| x == c).unwrap_or('?' as usize - 32)
    }
}

fn advance(face: Face, c: char) -> f32 {
    ft::ADVANCE[face as usize][glyph_index(c)]
}

/// `font.wrap(text, size, width)`.
pub fn wrap(face: Face, text: &str, size: f32, width: f32) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let mut line = String::new();
        for word in paragraph.split(' ') {
            let candidate = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if !line.is_empty() && text_width(face, &candidate, size) > width {
                lines.push(std::mem::replace(&mut line, word.to_string()));
            } else {
                line = candidate;
            }
        }
        lines.push(line);
    }
    lines
}

/// `font.truncate(text, size, width)`.
pub fn truncate(face: Face, text: &str, size: f32, width: f32) -> String {
    if text_width(face, text, size) <= width {
        return text.to_string();
    }
    let mut out: String = text.to_string();
    while !out.is_empty() && text_width(face, &format!("{out}\u{2026}"), size) > width {
        out.pop();
    }
    out.push('\u{2026}');
    out
}

fn nearest(sizes: &[u32], px: f32) -> usize {
    let mut best = 0;
    for (i, &s) in sizes.iter().enumerate() {
        if (s as f32 - px).abs() < (sizes[best] as f32 - px).abs() {
            best = i;
        }
    }
    best
}

fn texture_id(path: String) -> Option<Identifier> {
    Identifier::parse(&path).ok()
}

pub struct Ui<'a> {
    draw: &'a mut dyn DrawContext,
    /// Physical pixels per GUI pixel.
    pub g: f32,
    batch: Vec<GuiDraw>,
    /// Physical-pixel draws (text, icons, textures) waiting for one shared scale pose.
    pixels: Vec<GuiDraw>,
    clips: Vec<[f32; 4]>,
    /// Multiplies every colour's alpha (`contentOpacity`).
    pub opacity: f32,
    /// Scale about a point, for the screen's open and close animation.
    pub zoom: f32,
    pub pivot: [f32; 2],
}

impl<'a> Ui<'a> {
    pub fn new(draw: &'a mut dyn DrawContext, gui_scale: f32) -> Self {
        Ui {
            draw,
            g: gui_scale.max(1.0),
            batch: Vec::new(),
            pixels: Vec::new(),
            clips: Vec::new(),
            opacity: 1.0,
            zoom: 1.0,
            pivot: [0.0, 0.0],
        }
    }

    pub fn size(&mut self) -> [f32; 2] {
        self.draw.size()
    }

    pub fn blur_behind(&mut self) {
        self.draw.blur_behind();
    }

    fn map(&self, x: f32, y: f32) -> [f32; 2] {
        [self.pivot[0] + (x - self.pivot[0]) * self.zoom, self.pivot[1] + (y - self.pivot[1]) * self.zoom]
    }

    fn flush_pixels(&mut self) {
        if !self.pixels.is_empty() {
            let s = 1.0 / self.g;
            self.batch.push(GuiDraw::Push(vec![PoseOp::Scale(s, s)]));
            self.batch.append(&mut self.pixels);
            self.batch.push(GuiDraw::Pop);
        }
    }

    /// Sends everything drawn so far.
    pub fn flush(&mut self) {
        self.flush_pixels();
        if !self.batch.is_empty() {
            let batch = std::mem::take(&mut self.batch);
            if let Err(e) = self.draw.gui_paint(&batch) {
                eprintln!("[walksylib] could not draw the screen: {e}");
            }
        }
    }

    /// `enableScissor`: nested clips intersect.
    pub fn push_clip(&mut self, x: f32, y: f32, w: f32, h: f32) {
        self.flush();
        let [mut x0, mut y0] = self.map(x, y);
        let [mut x1, mut y1] = self.map(x + w, y + h);
        if let Some(&[px, py, pw, ph]) = self.clips.last() {
            x0 = x0.max(px);
            y0 = y0.max(py);
            x1 = x1.min(px + pw);
            y1 = y1.min(py + ph);
        }
        let rect = [x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0)];
        self.clips.push(rect);
        let _ = self.draw.push_clip(rect);
    }

    pub fn pop_clip(&mut self) {
        self.flush();
        if self.clips.pop().is_some() {
            let _ = self.draw.pop_clip();
        }
    }

    fn triangles(&mut self, tris: Vec<[GuiVertex; 3]>) {
        if tris.is_empty() {
            return;
        }
        self.flush_pixels();
        match self.batch.last_mut() {
            Some(GuiDraw::Triangles(t)) => t.extend(tris),
            _ => self.batch.push(GuiDraw::Triangles(tris)),
        }
    }

    fn vertex(&self, p: [f32; 2], argb: u32) -> GuiVertex {
        GuiVertex { pos: self.map(p[0], p[1]), argb: fade(argb, self.opacity) }
    }

    /// The band between two outlines of the same point count, each with its own colours.
    fn band(&self, outer: &[[f32; 2]], oc: impl Fn([f32; 2]) -> u32, inner: &[[f32; 2]], ic: impl Fn([f32; 2]) -> u32, out: &mut Vec<[GuiVertex; 3]>) {
        let n = outer.len();
        for i in 0..n {
            let j = (i + 1) % n;
            let (o0, o1, i0, i1) = (outer[i], outer[j], inner[i], inner[j]);
            out.push([self.vertex(o0, oc(o0)), self.vertex(i0, ic(i0)), self.vertex(i1, ic(i1))]);
            out.push([self.vertex(o0, oc(o0)), self.vertex(i1, ic(i1)), self.vertex(o1, oc(o1))]);
        }
    }

    fn fan(&self, points: &[[f32; 2]], color: impl Fn([f32; 2]) -> u32, out: &mut Vec<[GuiVertex; 3]>) {
        let n = points.len();
        let centre = points.iter().fold([0.0, 0.0], |a, p| [a[0] + p[0] / n as f32, a[1] + p[1] / n as f32]);
        for i in 0..n {
            let (a, b) = (points[i], points[(i + 1) % n]);
            out.push([self.vertex(centre, color(centre)), self.vertex(a, color(a)), self.vertex(b, color(b))]);
        }
    }

    /// A rounded rectangle filled with a vertical gradient from `top` to `bottom`.
    pub fn round_gradient(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, top: u32, bottom: u32) {
        if w <= 0.0 || h <= 0.0 || (top >> 24 == 0 && bottom >> 24 == 0) {
            return;
        }
        let r = r.clamp(0.0, 0.5 * w.min(h));
        let half = (0.5 / self.g).min(0.5 * w.min(h));
        let inner = outline(x + half, y + half, w - 2.0 * half, h - 2.0 * half, (r - half).max(0.0), self.segments(r));
        let outer = outline(x - half, y - half, w + 2.0 * half, h + 2.0 * half, r + half, self.segments(r));
        let color = |p: [f32; 2]| if top == bottom { top } else { mix(top, bottom, (p[1] - y) / h) };
        let mut tris = Vec::new();
        self.fan(&inner, color, &mut tris);
        self.band(&outer, |p| color(p) & 0x00FF_FFFF, &inner, color, &mut tris);
        self.triangles(tris);
    }

    pub fn round(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, color: u32) {
        self.round_gradient(x, y, w, h, r, color, color);
    }

    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: u32) {
        if w <= 0.0 || h <= 0.0 || color >> 24 == 0 {
            return;
        }
        let q = [[x, y], [x, y + h], [x + w, y + h], [x + w, y]];
        let tris = vec![
            [self.vertex(q[0], color), self.vertex(q[1], color), self.vertex(q[2], color)],
            [self.vertex(q[0], color), self.vertex(q[2], color), self.vertex(q[3], color)],
        ];
        self.triangles(tris);
    }

    /// A stroke of `width` just inside the rounded rectangle's edge.
    pub fn outline(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, width: f32, color: u32) {
        if w <= 0.0 || h <= 0.0 || color >> 24 == 0 {
            return;
        }
        let r = r.clamp(0.0, 0.5 * w.min(h));
        let px = 1.0 / self.g;
        let width = width.max(px);
        let n = self.segments(r);
        let at = |inset: f32| outline(x + inset, y + inset, w - 2.0 * inset, h - 2.0 * inset, (r - inset).max(0.0), n);
        let clear = color & 0x00FF_FFFF;
        let (a, b, c, d) = (at(-0.5 * px), at(0.5 * px), at(width - 0.5 * px), at(width + 0.5 * px));
        let mut tris = Vec::new();
        self.band(&a, |_| clear, &b, |_| color, &mut tris);
        self.band(&b, |_| color, &c, |_| color, &mut tris);
        self.band(&c, |_| color, &d, |_| clear, &mut tris);
        self.triangles(tris);
    }

    /// A drop shadow around the rectangle, `spread` wide and moved down by `dy`.
    pub fn shadow(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, spread: f32, dy: f32, color: u32) {
        if w <= 0.0 || h <= 0.0 || color >> 24 == 0 {
            return;
        }
        let r = r.clamp(0.0, 0.5 * w.min(h));
        let n = self.segments(r + spread);
        let inner = outline(x, y, w, h, r, n);
        let outer = outline(x - spread, y - spread + dy, w + 2.0 * spread, h + 2.0 * spread, r + spread, n);
        let mut tris = Vec::new();
        self.band(&outer, |_| color & 0x00FF_FFFF, &inner, |_| color, &mut tris);
        self.triangles(tris);
    }

    pub fn circle(&mut self, cx: f32, cy: f32, radius: f32, color: u32) {
        self.round(cx - radius, cy - radius, radius * 2.0, radius * 2.0, radius, color);
    }

    /// A straight stroke, for the marks the Java draws with its own shapes.
    pub fn line(&mut self, a: [f32; 2], b: [f32; 2], width: f32, color: u32) {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = (dx * dx + dy * dy).sqrt();
        if len <= 0.0 {
            return;
        }
        let (nx, ny) = (-dy / len * width / 2.0, dx / len * width / 2.0);
        let q = [[a[0] + nx, a[1] + ny], [a[0] - nx, a[1] - ny], [b[0] - nx, b[1] - ny], [b[0] + nx, b[1] + ny]];
        let tris = vec![
            [self.vertex(q[0], color), self.vertex(q[1], color), self.vertex(q[2], color)],
            [self.vertex(q[0], color), self.vertex(q[2], color), self.vertex(q[3], color)],
        ];
        self.triangles(tris);
    }

    fn segments(&self, r: f32) -> usize {
        ((r * self.zoom * self.g).sqrt() * 1.6).ceil().clamp(1.0, 16.0) as usize
    }

    fn physical(&self, x: f32, y: f32) -> [f32; 2] {
        let [x, y] = self.map(x, y);
        [x * self.g, y * self.g]
    }

    fn textured(&mut self, id: Identifier, x: i32, y: i32, w: i32, h: i32, uv: [f32; 2], src: [i32; 2], tex: [i32; 2], color: u32) {
        self.pixels.push(GuiDraw::Texture { id, x, y, w, h, uv, src, tex, color });
    }

    /// Text with its baseline at `baseline`; `size` is the height from ascender to descender.
    pub fn text(&mut self, face: Face, text: &str, x: f32, baseline: f32, size: f32, color: u32) {
        let color = fade(color, self.opacity);
        if color >> 24 == 0 || text.is_empty() {
            return;
        }
        let height = size * self.g * self.zoom;
        let at = nearest(&ft::SIZES, height);
        let (cw, ch, pad, ascent, aw, ah) = ft::CELLS[face as usize][at];
        let key = ["r", "m", "b"][face as usize];
        let Some(id) = texture_id(format!("crosshairaddons_walksylib:textures/gui/font_{key}_{}.png", ft::SIZES[at])) else {
            return;
        };
        // Outside the atlas sizes (a tiny or very large window) the glyphs are stretched.
        let atlas = ft::SIZES[at] as f32;
        let scale = if (height - atlas).abs() > 2.0 { height / atlas } else { 1.0 };
        let [mut pen, base] = self.physical(x, baseline);
        let base = base.round();
        for c in text.chars() {
            let i = glyph_index(c);
            if c != ' ' {
                let (col, row) = (i as u32 % ft::COLS, i as u32 / ft::COLS);
                let gx = (pen.round() - pad as f32 * scale).round() as i32;
                let gy = (base - (pad + ascent) as f32 * scale).round() as i32;
                let (w, h) = ((cw as f32 * scale).round() as i32, (ch as f32 * scale).round() as i32);
                self.textured(
                    id.clone(),
                    gx,
                    gy,
                    w,
                    h,
                    [(col as i32 * cw) as f32, (row as i32 * ch) as f32],
                    [cw, ch],
                    [aw, ah],
                    color,
                );
            }
            pen += advance(face, c) * height;
        }
    }

    /// `Icons.X.extract(x, y, size, color)`.
    pub fn icon(&mut self, icon: i32, x: f32, y: f32, size: f32, color: u32) {
        let color = fade(color, self.opacity);
        if color >> 24 == 0 {
            return;
        }
        let px = (size * self.g * self.zoom).round();
        let at = ft::ICON_SIZES[nearest(&ft::ICON_SIZES, px)] as i32;
        let Some(id) = texture_id(format!("crosshairaddons_walksylib:textures/gui/icons_{at}.png")) else {
            return;
        };
        let [x, y] = self.physical(x, y);
        let px = if (px as i32 - at).abs() <= 1 { at } else { px as i32 };
        self.textured(id, x.round() as i32, y.round() as i32, px, px, [(icon * at) as f32, 0.0], [at, at], [at * ft::ICON_COUNT, at], color);
    }

    /// A whole texture stretched over the rectangle.
    pub fn image(&mut self, id: &str, x: f32, y: f32, w: f32, h: f32, tex: [i32; 2], color: u32) {
        let Some(id) = texture_id(id.to_string()) else {
            return;
        };
        let [x0, y0] = self.physical(x, y);
        let [x1, y1] = self.physical(x + w, y + h);
        let color = fade(color, self.opacity);
        self.textured(id, x0.round() as i32, y0.round() as i32, (x1 - x0).round() as i32, (y1 - y0).round() as i32, [0.0, 0.0], tex, tex, color);
    }

    /// A GUI-atlas sprite stretched over the rectangle, with the pipeline given.
    pub fn sprite(&mut self, sprite: &'static str, x: f32, y: f32, w: f32, h: f32, color: u32, blend: Blend) {
        let [x0, y0] = self.physical(x, y);
        let [x1, y1] = self.physical(x + w, y + h);
        let color = fade(color, self.opacity);
        self.pixels.push(GuiDraw::Sprite {
            sprite: Cow::Borrowed(sprite),
            x: x0.round() as i32,
            y: y0.round() as i32,
            w: (x1 - x0).round() as i32,
            h: (y1 - y0).round() as i32,
            region: None,
            color,
            blend,
        });
    }
}

/// The corners of a rounded rectangle, clockwise from the top left, `n` segments to a corner.
fn outline(x: f32, y: f32, w: f32, h: f32, r: f32, n: usize) -> Vec<[f32; 2]> {
    let r = r.clamp(0.0, (0.5 * w.min(h)).max(0.0));
    let mut points = Vec::with_capacity(4 * (n + 1));
    let corners = [(x + r, y + r, 180.0), (x + w - r, y + r, 270.0), (x + w - r, y + h - r, 0.0), (x + r, y + h - r, 90.0)];
    for (cx, cy, start) in corners {
        for i in 0..=n {
            let a = (start + 90.0 * i as f32 / n as f32 as f32).to_radians();
            points.push([cx + r * a.cos(), cy + r * a.sin()]);
        }
    }
    points
}
