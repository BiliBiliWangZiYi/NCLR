//! Immediate-mode drawing canvas over Horizon's `DrawContext` (`triangles`, `text_scaled`,
//! `sprite`, `push_clip`). Shapes are built as convex fans so rounded rectangles, circles,
//! pills and arbitrary affine transforms render without any rotate/scale stack in the engine.

use mod_api::{DrawContext, GuiVertex};

use super::action::{Action, DragState, FieldId};
use super::geom::{Mat2, Rect};
use super::theme::{self, ColorF};

const ROUND_SEGMENTS: usize = 7;
const CIRCLE_SEGMENTS: usize = 32;

/// Base font divisor: logical font size 11 maps to vanilla font scale 1.0.
const FONT_UNIT: f32 = 11.0;

pub struct HitRegion {
    pub rect: Rect,
    pub action: Action,
    pub in_clip: bool,
}

pub struct Ui<'d> {
    pub draw: &'d mut dyn DrawContext,
    pub scale: f32,
    pub lw: f32,
    pub lh: f32,
    pub font_scale: f32,
    /// Mouse position in logical coordinates.
    pub mx: f32,
    pub my: f32,
    pub now_ms: u64,
    pub frame_dt_ms: f32,
    pub page_at_ms: u64,
    pub alpha: f32,
    mats: Vec<Mat2>,
    opacities: Vec<f32>,
    clip_stack: Vec<bool>,
    clip_rects: Vec<Rect>,
    pub occluder: Option<Rect>,
    pub popup: Option<Rect>,
    pub blockers: Vec<Rect>,
    pub hits: Vec<HitRegion>,
    pub slider_hits: Vec<(Rect, DragState)>,
    pub tooltip: String,
    pub accent: ColorF,
    pub accent_second: ColorF,
    pub drag: DragState,
    pub pressed_rect: Option<Rect>,
}

impl<'d> Ui<'d> {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        draw: &'d mut dyn DrawContext,
        scale: f32,
        font_scale: f32,
        mouse_gui: [f32; 2],
        now_ms: u64,
        frame_dt_ms: f32,
        page_at_ms: u64,
        alpha: f32,
        accent: ColorF,
        accent_second: ColorF,
    ) -> Self {
        let scale = scale.max(0.1);
        Self {
            draw,
            scale,
            lw: 0.0,
            lh: 0.0,
            font_scale,
            mx: mouse_gui[0] / scale,
            my: mouse_gui[1] / scale,
            now_ms,
            frame_dt_ms: frame_dt_ms.clamp(0.5, 100.0),
            page_at_ms,
            alpha,
            mats: vec![Mat2::IDENTITY],
            opacities: vec![1.0],
            clip_stack: Vec::new(),
            clip_rects: Vec::new(),
            occluder: None,
            popup: None,
            blockers: Vec::new(),
            hits: Vec::new(),
            slider_hits: Vec::new(),
            tooltip: String::new(),
            accent,
            accent_second,
            drag: DragState::None,
            pressed_rect: None,
        }
    }

    pub fn mat(&self) -> Mat2 {
        *self.mats.last().unwrap_or(&Mat2::IDENTITY)
    }

    pub fn alpha_mul(&self) -> f32 {
        self.alpha * self.opacities.last().copied().unwrap_or(1.0)
    }

    pub fn push_translate(&mut self, dx: f32, dy: f32) {
        let m = self.mat().then(Mat2::translated(dx, dy));
        self.mats.push(m);
    }

    pub fn push_rotate(&mut self, deg: f32, cx: f32, cy: f32) {
        let m = self.mat().then(Mat2::rotated_about_deg(deg, cx, cy));
        self.mats.push(m);
    }

    pub fn push_scale(&mut self, sx: f32, sy: f32, cx: f32, cy: f32) {
        let m = self.mat().then(Mat2::scaled_about(sx, sy, cx, cy));
        self.mats.push(m);
    }

    pub fn pop_transform(&mut self) {
        if self.mats.len() > 1 {
            self.mats.pop();
        }
    }

    pub fn push_opacity(&mut self, a: f32) {
        self.opacities.push(self.opacities.last().copied().unwrap_or(1.0) * a.clamp(0.0, 1.0));
    }

    pub fn pop_opacity(&mut self) {
        if self.opacities.len() > 1 {
            self.opacities.pop();
        }
    }

    fn to_gui(&self, x: f32, y: f32) -> [f32; 2] {
        let (gx, gy) = self.mat().apply(x, y);
        [gx * self.scale, gy * self.scale]
    }

    pub fn hover(&self, r: Rect) -> bool {
        if !(self.occluder.map(|o| o.contains(self.mx, self.my)).unwrap_or(false))
            && !(self.popup.map(|o| o.contains(self.mx, self.my)).unwrap_or(false))
            && !self.blockers.iter().any(|b| b.contains(self.mx, self.my))
        {
            r.contains(self.mx, self.my)
        } else {
            false
        }
    }

    pub fn tooltip_for(&mut self, r: Rect, label: &str) {
        if self.hover(r) {
            self.tooltip = label.to_owned();
        }
    }

    fn clip_allows(&self, r: Rect) -> bool {
        if let Some(cr) = self.clip_rects.last() {
            let cx = r.center_x();
            let cy = r.center_y();
            return cx >= cr.x && cx <= cr.right() && cy >= cr.y && cy <= cr.bottom();
        }
        true
    }

    pub fn hit(&mut self, r: Rect, action: Action) {
        let in_clip = self.clip_allows(r);
        self.hits.push(HitRegion { rect: r, action, in_clip });
    }

    pub fn hit_front(&mut self, r: Rect, action: Action) {
        let in_clip = self.clip_allows(r);
        self.hits.push(HitRegion { rect: r, action, in_clip });
    }

    // ---------------------------------------------------------------- clips

    pub fn begin_clip(&mut self, r: Rect) -> bool {
        let gui_r = self.mat().map_rect(r);
        let gr = [
            gui_r.x * self.scale,
            gui_r.y * self.scale,
            (gui_r.w * self.scale).max(0.0),
            (gui_r.h * self.scale).max(0.0),
        ];
        self.clip_rects.push(r);
        if gr[2] <= 0.0 || gr[3] <= 0.0 {
            self.clip_stack.push(false);
            return false;
        }
        match self.draw.push_clip(gr) {
            Ok(()) => {
                self.clip_stack.push(true);
                true
            }
            Err(_) => {
                self.clip_stack.push(false);
                false
            }
        }
    }

    pub fn end_clip(&mut self) {
        self.clip_rects.pop();
        if let Some(opened) = self.clip_stack.pop() {
            if opened {
                let _ = self.draw.pop_clip();
            }
        }
    }

    pub fn unclip_all(&mut self) {
        while self.end_clip_pop() {}
        self.clip_rects.clear();
    }

    fn end_clip_pop(&mut self) -> bool {
        let Some(opened) = self.clip_stack.pop() else { return false };
        if opened {
            let _ = self.draw.pop_clip();
        }
        true
    }

    // ---------------------------------------------------------------- shapes

    fn round_perimeter(&self, r: Rect, radius: f32) -> Vec<[f32; 2]> {
        let rad = radius.clamp(0.0, (r.w.min(r.h)) * 0.5);
        let corners = [
            (r.right() - rad, r.y + rad, -90.0, 0.0),
            (r.right() - rad, r.bottom() - rad, 0.0, 90.0),
            (r.x + rad, r.bottom() - rad, 90.0, 180.0),
            (r.x + rad, r.y + rad, 180.0, 270.0),
        ];
        let mut pts = Vec::with_capacity(4 * (ROUND_SEGMENTS + 1));
        for (cx, cy, a0, a1) in corners {
            if rad <= 0.05 {
                pts.push([cx + if a0 >= 90.0 { -0.0 } else { 0.0 }, cy]);
                continue;
            }
            for s in 0..=ROUND_SEGMENTS {
                let a = (a0 + (a1 - a0) * (s as f32 / ROUND_SEGMENTS as f32)).to_radians();
                pts.push([cx + a.cos() * rad, cy + a.sin() * rad]);
            }
        }
        pts
    }

    pub fn card(&mut self, r: Rect, color: ColorF, radius: f32) {
        if r.w <= 0.0 || r.h <= 0.0 || color.a <= 0.0 {
            return;
        }
        if radius <= 0.05 && self.mats.len() == 1 {
            let p0 = self.to_gui(r.x, r.y);
            let p1 = self.to_gui(r.right(), r.bottom());
            self.draw.fill([p0[0], p0[1], (p1[0] - p0[0]).max(0.0), (p1[1] - p0[1]).max(0.0)], color.to_argb(self.alpha_mul()));
            return;
        }
        self.poly_rounded(r, color, radius, 1.0);
    }

    fn poly_rounded(&mut self, r: Rect, color: ColorF, radius: f32, alpha: f32) {
        let pts = self.round_perimeter(r, radius);
        self.fill_convex_pts(&pts, color.scale_alpha(alpha));
    }

    pub fn fill_convex(&mut self, pts: &[f32], color: ColorF) {
        // `pts` is flat [x0, y0, x1, y1, ...] for convex polygons (or via fill_convex_pts).
        let arr: Vec<[f32; 2]> = pts.chunks_exact(2).map(|c| [c[0], c[1]]).collect();
        self.fill_convex_pts(&arr, color);
    }

    pub fn fill_convex_pts(&mut self, pts: &[[f32; 2]], color: ColorF) {
        if pts.len() < 3 {
            return;
        }
        let argb = color.to_argb(self.alpha_mul());
        let mut gpts: Vec<[f32; 2]> = Vec::with_capacity(pts.len());
        let mut cx = 0.0f32;
        let mut cy = 0.0f32;
        for p in pts {
            cx += p[0];
            cy += p[1];
            gpts.push(self.to_gui(p[0], p[1]));
        }
        let n = pts.len() as f32;
        let gc = self.to_gui(cx / n, cy / n);
        let mut tris = Vec::with_capacity(gpts.len());
        for i in 0..gpts.len() {
            let a = gpts[i];
            let b = gpts[(i + 1) % gpts.len()];
            tris.push([
                GuiVertex { pos: gc, argb },
                GuiVertex { pos: a, argb },
                GuiVertex { pos: b, argb },
            ]);
        }
        self.draw.triangles(&tris);
    }

    pub fn card_fill_alpha(&mut self, r: Rect, color: ColorF, radius: f32) {
        self.poly_rounded(r, color, radius, 1.0);
    }

    pub fn stroke_card(&mut self, r: Rect, radius: f32, thickness: f32, color: ColorF) {
        if r.w <= 0.0 || r.h <= 0.0 || thickness <= 0.0 {
            return;
        }
        let outer = self.round_perimeter(r, radius);
        let inner_r = r.expand(-thickness, -thickness);
        if inner_r.w <= 0.0 || inner_r.h <= 0.0 {
            self.poly_rounded(r, color, radius, 1.0);
            return;
        }
        let inner = self.round_perimeter(inner_r, (radius - thickness).max(0.0));
        let argb = color.to_argb(self.alpha_mul());
        let mut tris = Vec::with_capacity(outer.len() * 2);
        for i in 0..outer.len() {
            let j = (i + 1) % outer.len();
            let a = self.to_gui(outer[i][0], outer[i][1]);
            let b = self.to_gui(outer[j][0], outer[j][1]);
            let c = self.to_gui(inner[j][0], inner[j][1]);
            let d = self.to_gui(inner[i][0], inner[i][1]);
            tris.push([GuiVertex { pos: a, argb }, GuiVertex { pos: b, argb }, GuiVertex { pos: c, argb }]);
            tris.push([GuiVertex { pos: a, argb }, GuiVertex { pos: c, argb }, GuiVertex { pos: d, argb }]);
        }
        self.draw.triangles(&tris);
    }

    pub fn shadow(&mut self, r: Rect, radius: f32, strength: f32) {
        for (expand, dy, alpha) in [(10.0, 7.0, 0.10f32), (5.0, 4.0, 0.12), (2.0, 2.0, 0.14)] {
            let sr = Rect::new(r.x - expand, r.y + dy - expand, r.w + expand * 2.0, r.h + expand * 2.0);
            self.card(sr, ColorF::new(0.0, 0.0, 0.0, alpha * strength), radius + expand);
        }
    }

    pub fn sprite_px(&mut self, name: &str, sw: f32, sh: f32, r: Rect) {
        let p0 = self.to_gui(r.x, r.y);
        let p1 = self.to_gui(r.right(), r.bottom());
        let a = (self.alpha_mul() * 255.0).round().clamp(0.0, 255.0) as u32;
        self.draw.sprite(name, [0.0, 0.0, sw, sh], [p0[0], p0[1], (p1[0] - p0[0]).max(0.0), (p1[1] - p0[1]).max(0.0)], Some((a << 24) | 0x00FF_FFFF));
    }

    pub fn draw_disc(&mut self, r: Rect) {
        self.sprite_px("minekumusic:disc_spin", 64.0, 64.0, r);
    }

    pub fn register_slider(&mut self, r: Rect, drag: DragState) {
        self.slider_hits.push((r, drag));
    }

    pub fn circle(&mut self, cx: f32, cy: f32, r: f32, color: ColorF) {
        if r <= 0.0 {
            return;
        }
        let mut pts = Vec::with_capacity(CIRCLE_SEGMENTS);
        for i in 0..CIRCLE_SEGMENTS {
            let a = (i as f32 / CIRCLE_SEGMENTS as f32) * std::f32::consts::TAU;
            pts.push([cx + a.cos() * r, cy + a.sin() * r]);
        }
        self.fill_convex_pts(&pts, color);
    }

    pub fn stroke_circle(&mut self, cx: f32, cy: f32, r: f32, thickness: f32, color: ColorF) {
        if r <= 0.0 || thickness <= 0.0 {
            return;
        }
        let argb = color.to_argb(self.alpha_mul());
        let inner = (r - thickness).max(0.0);
        let mut tris = Vec::with_capacity(CIRCLE_SEGMENTS * 2);
        for i in 0..CIRCLE_SEGMENTS {
            let a0 = (i as f32 / CIRCLE_SEGMENTS as f32) * std::f32::consts::TAU;
            let a1 = (((i + 1) % CIRCLE_SEGMENTS) as f32 / CIRCLE_SEGMENTS as f32) * std::f32::consts::TAU;
            let p0 = self.to_gui(cx + a0.cos() * r, cy + a0.sin() * r);
            let p1 = self.to_gui(cx + a1.cos() * r, cy + a1.sin() * r);
            let p2 = self.to_gui(cx + a1.cos() * inner, cy + a1.sin() * inner);
            let p3 = self.to_gui(cx + a0.cos() * inner, cy + a0.sin() * inner);
            tris.push([GuiVertex { pos: p0, argb }, GuiVertex { pos: p1, argb }, GuiVertex { pos: p2, argb }]);
            tris.push([GuiVertex { pos: p0, argb }, GuiVertex { pos: p2, argb }, GuiVertex { pos: p3, argb }]);
        }
        self.draw.triangles(&tris);
    }

    pub fn line(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, thick: f32, color: ColorF) {
        let dx = x2 - x1;
        let dy = y2 - y1;
        let len = (dx * dx + dy * dy).sqrt();
        if len < 0.01 {
            self.circle(x1, y1, thick * 0.5, color);
            return;
        }
        let nx = -dy / len * (thick * 0.5);
        let ny = dx / len * (thick * 0.5);
        let pts = [[x1 + nx, y1 + ny], [x2 + nx, y2 + ny], [x2 - nx, y2 - ny], [x1 - nx, y1 - ny]];
        self.fill_convex_pts(&pts, color);
        let r = thick * 0.5;
        if thick > 1.8 {
            self.circle(x1, y1, r, color);
            self.circle(x2, y2, r, color);
        }
    }

    pub fn triangle(&mut self, p0: [f32; 2], p1: [f32; 2], p2: [f32; 2], color: ColorF) {
        self.fill_convex_pts(&[p0, p1, p2], color);
    }

    pub fn panel(&mut self, r: Rect, radius: f32) {
        self.shadow(r, radius, 1.0);
        self.card(r, theme::PANEL_WINDOW, radius);
        self.stroke_card(r, radius, 1.0, theme::PANEL_BORDER);
    }

    pub fn selection(&mut self, r: Rect, radius: f32, accent_alpha: f32) {
        self.card(r, ColorF::new(theme::PANEL_SELECTION.r, theme::PANEL_SELECTION.g, theme::PANEL_SELECTION.b, (theme::PANEL_SELECTION.a + accent_alpha).min(1.0)), radius);
        self.stroke_card(r, radius, 1.0, theme::PANEL_SELECTION_BORDER);
    }

    // ---------------------------------------------------------------- images

    pub fn draw_cover(&mut self, tex_name: Option<&str>, r: Rect, radius: f32) {
        if let Some(name) = tex_name {
            let p0 = self.to_gui(r.x, r.y);
            let p1 = self.to_gui(r.right(), r.bottom());
            let dst = [p0[0], p0[1], (p1[0] - p0[0]).max(0.0), (p1[1] - p0[1]).max(0.0)];
            let a = (self.alpha_mul() * 255.0).round().clamp(0.0, 255.0) as u32;
            let ok = self.draw.sprite(name, [0.0, 0.0, 128.0, 128.0], dst, Some((a << 24) | 0x00FF_FFFF));
            if ok {
                if radius > 0.5 {
                    self.stroke_card(r, radius, 1.0, ColorF::new(1.0, 1.0, 1.0, 0.08));
                }
                return;
            }
        }
        self.card(r, theme::TRACK, radius);
        self.stroke_card(r, radius, 1.0, ColorF::new(1.0, 1.0, 1.0, 0.08));
    }

    pub fn draw_qr(&mut self, tex_name: &str, width: f32, height: f32, r: Rect) {
        let p0 = self.to_gui(r.x, r.y);
        let p1 = self.to_gui(r.right(), r.bottom());
        self.draw.sprite(tex_name, [0.0, 0.0, width, height], [p0[0], p0[1], p1[0] - p0[0], p1[1] - p0[1]], None);
    }

    // ---------------------------------------------------------------- text

    pub fn text_scale(&self, size: f32) -> f32 {
        (size * self.font_scale) / FONT_UNIT
    }

    /// `y` is the top of the logical line box (matches upstream `Ui.text`).
    pub fn text(&mut self, s: &str, x: f32, y: f32, size: f32, color: ColorF) {
        if s.is_empty() || color.a * self.alpha_mul() <= 0.003 {
            return;
        }
        let sc = self.text_scale(size);
        if sc <= 0.0 {
            return;
        }
        let y_adj = y + (size - size * self.font_scale) * 0.39;
        let p = self.to_gui(x, y_adj);
        self.draw.text_scaled(s, p, color.to_argb(self.alpha_mul()), false, sc);
    }

    pub fn text_center(&mut self, s: &str, cx: f32, y: f32, size: f32, color: ColorF) {
        let w = self.width(s, size);
        self.text(s, cx - w * 0.5, y, size, color);
    }

    pub fn text_right(&mut self, s: &str, rx: f32, y: f32, size: f32, color: ColorF) {
        let w = self.width(s, size);
        self.text(s, rx - w, y, size, color);
    }

    pub fn width(&self, s: &str, size: f32) -> f32 {
        self.draw.text_width(s) as f32 * self.text_scale(size)
    }

    pub fn trim(&self, s: &str, max_w: f32, size: f32) -> String {
        if max_w <= 0.0 {
            return String::new();
        }
        if self.width(s, size) <= max_w {
            return s.to_owned();
        }
        let ell = "...";
        let ew = self.width(ell, size);
        let mut out = String::new();
        for ch in s.chars() {
            if self.width(&format!("{out}{ch}"), size) + ew > max_w {
                break;
            }
            out.push(ch);
        }
        out.push_str(ell);
        out
    }

    pub fn wrap2(&self, s: &str, max_w: f32, size: f32) -> Vec<String> {
        let mut lines: Vec<String> = Vec::new();
        let mut cur = String::new();
        for ch in s.chars() {
            if ch == '\n' {
                lines.push(std::mem::take(&mut cur));
                if lines.len() >= 2 {
                    break;
                }
                continue;
            }
            if self.width(&format!("{cur}{ch}"), size) > max_w && !cur.is_empty() {
                lines.push(std::mem::take(&mut cur));
                if lines.len() >= 2 {
                    break;
                }
            }
            cur.push(ch);
        }
        if lines.len() < 2 && !cur.is_empty() {
            lines.push(cur);
        }
        for l in &mut lines {
            let t = self.trim(l, max_w, size);
            *l = t;
        }
        lines
    }

    pub fn pill(&mut self, b: Rect, fill: ColorF, label: &str, icon_kind: Option<crate::ui::icons::IconKind>, action: Action) {
        let hov = self.hover(b);
        let bg = if hov { fill.scale_alpha(1.0).with_alpha((fill.a * 0.88).min(1.0)) } else { fill };
        self.card(b, bg, b.h * 0.5);
        let tw = self.width(label, 12.0) + if icon_kind.is_some() { 18.0 } else { 0.0 };
        let mut tx = b.x + (b.w - tw) * 0.5;
        if let Some(ic) = icon_kind {
            crate::ui::icons::draw_icon(self, ic, tx + 6.0, b.center_y(), 12.0, theme::TEXT_PRIMARY);
            tx += 18.0;
        }
        self.text(label, tx, b.center_y() - 12.0 * 0.39 - 0.5, 12.0, theme::TEXT_PRIMARY);
        self.hit(b, action);
    }

    pub fn progress_bar(&mut self, b: Rect, fraction: Option<f32>) {
        self.card(b, theme::TRACK, b.h * 0.5);
        let r = self.accent;
        if let Some(f) = fraction {
            let w = b.w * f.clamp(0.0, 1.0);
            if w > 0.5 {
                self.card(Rect::new(b.x, b.y, w.max(b.h), b.h), r, b.h * 0.5);
            }
            return;
        }
        let t = ((self.now_ms % 1400) as f32) / 1400.0;
        let e = if t < 0.5 { 2.0 * t * t } else { 1.0 - (-2.0 * t + 2.0).powi(2) / 2.0 };
        let seg = b.w * 0.35;
        let start = -seg + (b.w + seg) * e;
        let l = start.max(0.0);
        let rr = (start + seg).min(b.w);
        if rr - l > 0.5 {
            self.card(Rect::new(b.x + l, b.y, rr - l, b.h), r, b.h * 0.5);
        }
    }

    pub fn toggle_switch(&mut self, b: Rect, on: bool, switch_anim_x: f32, switch_anim_v: f32, action: Action) {
        let pc = switch_anim_x.clamp(0.0, 1.0);
        let off = ColorF::new(1.0, 1.0, 1.0, if self.hover(b) { 0.24 } else { 0.16 });
        let fill = off.mix(self.accent, pc).with_alpha(1.0);
        self.card(b, fill, b.h * 0.5);
        let k = b.h - 4.0;
        let stretch = (switch_anim_v.abs() * 0.9).min(6.0);
        let travel = b.w - 4.0 - k;
        let kx = b.x + 2.0 + travel * pc - if switch_anim_v > 0.0 { stretch } else { 0.0 };
        self.card(Rect::new(kx, b.y + 2.0, k + stretch, k), ColorF::new(1.0, 1.0, 1.0, 1.0), k * 0.5);
        self.hit(b.expand(4.0, 4.0), action);
    }

    // ---------------------------------------------------------------- page anims

    pub fn page_progress(&self, delay_ms: f32, dur_ms: f32) -> f32 {
        super::anim::ease_out((self.now_ms.saturating_sub(self.page_at_ms) as f32 - delay_ms) / dur_ms)
    }

    pub fn header_shift(&self) -> (f32, f32) {
        let p = self.page_progress(0.0, 320.0);
        ((1.0 - p) * 12.0, p)
    }

    pub fn item_shift(&self, i: usize) -> (f32, f32) {
        let p = self.page_progress((i.min(14) as f32) * 35.0, 380.0);
        ((1.0 - p) * 18.0, p)
    }

    pub fn draw_tooltip(&mut self) {
        if self.tooltip.is_empty() {
            return;
        }
        let text = self.trim(&self.tooltip.clone(), self.lw - 40.0, 10.5);
        let w = self.width(&text, 10.5) + 20.0;
        let b = Rect::new(
            (self.mx + 12.0).clamp(8.0, (self.lw - w - 8.0).max(8.0)),
            (self.my - 32.0).max(8.0),
            w,
            24.0,
        );
        self.card(b, ColorF::new(0.08, 0.08, 0.09, 0.96), 6.0);
        self.stroke_card(b, 6.0, 1.0, theme::PANEL_BORDER);
        self.text(&text, b.x + 10.0, b.y + 8.0, 10.5, theme::TEXT_PRIMARY);
    }
}

pub fn fmt_time(ms: i64) -> String {
    let s = (ms.max(0) / 1000) as i64;
    format!("{}:{:02}", s / 60, s % 60)
}

pub fn caret_visible(now_ms: u64) -> bool {
    (now_ms / 500) % 2 == 0
}

pub fn _unused_field_marker(_f: FieldId) {}
