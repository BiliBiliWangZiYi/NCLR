//! `extractRenderState` of the elements, over the parts of `DisplayHelper` they use.
use crate::config::Id;
use crate::cx::{LINE_HEIGHT, string, text_width};
use crate::state::cfg;
use crate::theme::{BoxStyle, SneakyDetails, Theme, Themes, apply_alpha, white};
use crate::track::{FadeTrack, HealthTrack, Track, tracker};
use crate::ui::*;
use mod_api::client::hud_layout::{Blend, GuiDraw, GuiVertex, PoseOp};
use mod_api::text::TextContent;
use mod_api::{DrawContext, ItemStack, Text};
use std::cell::RefCell;
use std::rc::Rc;

thread_local! {
    pub static THEMES: RefCell<Themes> = RefCell::default();
}

pub fn theme() -> Option<Rc<Theme>> {
    THEMES.with_borrow(Themes::theme)
}

/// `PreparedTextBuilderMixin`: with a light theme the shadow is the text's colour at 15%.
fn light_shadow(t: &mut Text, base: Option<u32>) {
    if let Some(rgb) = t.style.color.as_deref().and_then(rgb).or(base) {
        t.style.shadow_color.get_or_insert(apply_alpha(rgb | 0xFF00_0000, 0.15));
    }
    if let TextContent::Translatable { arguments, .. } = &mut t.content {
        arguments.iter_mut().for_each(|a| light_shadow(a, None));
    }
    t.children.iter_mut().for_each(|c| light_shadow(c, None));
}

/// `TextColor.parseColor`.
fn rgb(name: &str) -> Option<u32> {
    if let Some(hex) = name.strip_prefix('#') {
        return u32::from_str_radix(hex, 16).ok();
    }
    Some(match name {
        "black" => 0,
        "dark_blue" => 0x0000AA,
        "dark_green" => 0x00AA00,
        "dark_aqua" => 0x00AAAA,
        "dark_red" => 0xAA0000,
        "dark_purple" => 0xAA00AA,
        "gold" => 0xFFAA00,
        "gray" => 0xAAAAAA,
        "dark_gray" => 0x555555,
        "blue" => 0x5555FF,
        "green" => 0x55FF55,
        "aqua" => 0x55FFFF,
        "red" => 0xFF5555,
        "light_purple" => 0xFF55FF,
        "yellow" => 0xFFFF55,
        "white" => 0xFFFFFF,
        _ => return None,
    })
}

pub fn normal_color() -> u32 {
    theme().map_or(0xFFA0A0A0, |t| t.colors.get(MessageType::Normal))
}

/// What a hovered element asks for (`graphics.hoveredTextStyle`).
#[derive(Clone)]
pub enum Hover {
    Text(Text),
    Item(ItemStack),
}

/// `GuiGraphicsExtractor` with its pose (a translation and a scale) and the
/// opacities of `OverlayRenderer.animation`.
pub struct Gfx<'a> {
    pub draw: &'a mut dyn DrawContext,
    pub at: [f32; 2],
    pub scale: f32,
    /// `animation.alpha`.
    pub opacity: f32,
    /// `animation.showHideAlpha`.
    pub background_opacity: f32,
    /// `OverlayRenderer.ticks`.
    pub ticks: f32,
    /// `getRealtimeDeltaTicks`.
    pub delta: f32,
    pub hover: Option<Hover>,
}

/// Fractional rectangles are painted as integers in a pose this much smaller.
const FINE: f32 = 256.0;

impl Gfx<'_> {
    fn paint(&mut self, extra: Option<PoseOp>, draw: GuiDraw) {
        self.paint_all(extra, vec![draw]);
    }
    fn paint_all(&mut self, extra: Option<PoseOp>, draws: Vec<GuiDraw>) {
        let mut pose = vec![PoseOp::Translate(self.at[0], self.at[1]), PoseOp::Scale(self.scale, self.scale)];
        pose.extend(extra);
        let mut all = vec![GuiDraw::Push(pose)];
        all.extend(draws);
        all.push(GuiDraw::Pop);
        let _ = self.draw.gui_paint(&all);
    }
    /// Runs `f` with the pose moved to (x, y) and scaled.
    pub fn posed<R>(&mut self, x: f32, y: f32, scale: f32, f: impl FnOnce(&mut Self) -> R) -> R {
        let old = (self.at, self.scale);
        self.at = [self.at[0] + x * self.scale, self.at[1] + y * self.scale];
        self.scale *= scale;
        let out = f(self);
        (self.at, self.scale) = old;
        out
    }
    pub fn fill(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, argb: u32) {
        let v = |x: f32, y: f32| GuiVertex { pos: [x, y], argb };
        let (a, b, c, d) = (v(x0, y0), v(x0, y1), v(x1, y1), v(x1, y0));
        self.paint(None, GuiDraw::Triangles(vec![[a, b, c], [c, d, a]]));
    }
    pub fn border(&mut self, r: Rect, w: f32, color: u32) {
        let (x1, y1) = (r.x + r.w, r.y + r.h);
        self.fill(r.x + w, r.y, x1 - w, r.y + w, color);
        self.fill(r.x + w, y1 - w, x1 - w, y1, color);
        self.fill(r.x, r.y, r.x + w, y1, color);
        self.fill(x1 - w, r.y, x1, y1, color);
    }
    /// `GuiGraphicsExtractor.blitSprite`, no theme mapping and no opacity.
    pub fn sprite_raw(&mut self, sprite: &Id, x: i32, y: i32, w: i32, h: i32, color: u32) {
        self.paint_all(None, crate::sprite::draws(&sprite.to_string(), [x, y, w, h], color));
    }
    /// `DisplayHelper.blitSprite(sprite, x, y, w, h, color)`.
    pub fn sprite(&mut self, sprite: &Id, x: i32, y: i32, w: i32, h: i32, color: u32) {
        let sprite = theme().map_or_else(|| sprite.clone(), |t| t.map_sprite(sprite).clone());
        self.sprite_raw(&sprite, x, y, w, h, apply_alpha(color, self.opacity));
    }
    /// The part of a sprite from its top left, `r` in size, unscaled.
    fn sprite_part(&mut self, sprite: &Id, ow: i32, oh: i32, r: Rect, color: u32) {
        if r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let mapped = theme().map_or_else(|| sprite.clone(), |t| t.map_sprite(sprite).clone());
        let color = apply_alpha(color, self.opacity);
        let sprite = mapped.to_string().into();
        let whole = [r.x, r.y, r.w, r.h].iter().all(|v| v.fract() == 0.0);
        let k = if whole { 1.0 } else { FINE };
        let i = |v: f32| (v * k).round() as i32;
        let draw = GuiDraw::Sprite {
            sprite,
            x: i(r.x),
            y: i(r.y),
            w: i(r.w),
            h: i(r.h),
            region: Some([i(ow as f32), i(oh as f32), 0, 0]),
            color,
            blend: Blend::Textured,
        };
        self.paint((!whole).then_some(PoseOp::Scale(1.0 / k, 1.0 / k)), draw);
    }
    /// `DisplayHelper.drawText`.
    pub fn text(&mut self, text: &Text, x: f32, y: f32, color: u32) {
        let shadow = theme().is_none_or(|t| t.shadow);
        let color = apply_alpha(color, self.opacity);
        if shadow && theme().is_some_and(|t| t.light) {
            let mut text = text.clone();
            light_shadow(&mut text, Some(color));
            return self.text_raw(&text, x as i32, y as i32, color, true);
        }
        self.text_raw(text, x as i32, y as i32, color, shadow);
    }
    pub fn text_raw(&mut self, text: &Text, x: i32, y: i32, color: u32, shadow: bool) {
        // `Font` draws nothing below this opacity.
        if color >> 24 != 0 {
            self.paint(None, GuiDraw::Text { text: text.clone(), x, y, color, shadow });
        }
    }
    fn clip(&mut self, x: i32, y: i32, w: i32, h: i32) -> bool {
        let s = self.scale;
        let rect = [self.at[0] + x as f32 * s, self.at[1] + y as f32 * s, w as f32 * s, h as f32 * s];
        self.draw.push_clip(rect).is_ok()
    }
    /// `DisplayHelper.drawItem`.
    fn item(&mut self, x: f32, y: f32, stack: &ItemStack, scale: f32, text: Option<&str>) {
        if self.opacity < 0.5 {
            return;
        }
        self.posed(x, y, scale, |g| {
            g.draw.item_stack(stack, g.at, 16.0 * g.scale);
            if stack.count() == 1 && text.is_none() {
                return;
            }
            let s = text.map_or_else(|| human_number(stack.count() as f64, "", false, false), String::from);
            let smaller = s.encode_utf16().count() > 3;
            let (scale, dx, dy) = if smaller { (0.5, 32, 23) } else { (0.75, 22, 13) };
            let color = theme().map_or(u32::MAX, |t| t.item_amount_color);
            let s = Text::literal(s);
            let w = text_width(&s);
            g.posed(0.0, 0.0, scale, |g| g.text_raw(&s, dx - w, dy, color, true));
        });
    }
    /// `DisplayHelper.drawFluid` of a full bucket.
    fn fluid(&mut self, fluid: &Fluid, r: Rect) {
        if fluid.id == "minecraft:empty" || r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let s = self.scale;
        if self.draw.push_clip([self.at[0] + r.x * s, self.at[1] + r.y * s, r.w * s, r.h * s]).is_err() {
            return;
        }
        let steps = |len: f32| (0..(len / 16.0).ceil() as i32).map(|i| i * 16);
        let tiles: Vec<[i32; 2]> = steps(r.h).flat_map(|y| steps(r.w).map(move |x| [x, y])).collect();
        if let Some((sprite, color)) = fluid_sprite(&fluid.id) {
            let color = apply_alpha(color, self.opacity);
            let tile = |[x, y]: [i32; 2]| GuiDraw::AtlasSprite { sprite: sprite.into(), x, y, w: 16, h: 16, color };
            let tiles = tiles.into_iter().map(tile).collect();
            self.posed(r.x, r.y, 1.0, |g| g.paint_all(None, tiles));
        } else {
            for [x, y] in tiles {
                let at = [self.at[0] + (r.x + x as f32) * s, self.at[1] + (r.y + y as f32) * s];
                self.draw.fluid(&fluid.id, at, 16.0 * s);
            }
        }
        let _ = self.draw.pop_clip();
    }
}

/// `ClientProxy.getFluidSpriteAndColor`: water has the biome's colour at the world's origin, as in Java.
fn fluid_sprite(fluid: &str) -> Option<(&'static str, u32)> {
    match fluid {
        "minecraft:water" => {
            let tint = crate::cx::host(|h| {
                let state = h.block_state_default(h.block_key("minecraft:water")?)?;
                h.block_tint_color(state, 0, [0; 3])
            });
            Some(("block/water_still", 0xFF00_0000 | tint.flatten().unwrap_or(0x3F76E4)))
        }
        "minecraft:lava" => Some(("block/lava_still", u32::MAX)),
        _ => None,
    }
}

/// `DecimalFormat("#.##")` as it comes: half to even, on the exact value.
pub fn rounded(v: f64, digits: usize) -> String {
    let s = format!("{v:.digits$}");
    let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.') } else { &s };
    s.to_owned()
}

/// `DecimalFormat("0.##")` and its shorter forms, rounding down.
pub fn decimal(v: f64, digits: usize) -> String {
    // Enough digits that cutting them is the rounding, as `RoundingMode.DOWN` on the exact value.
    let s = format!("{v:.17}");
    let cut = s.find('.').map_or(s.len(), |dot| if digits == 0 { dot } else { dot + 1 + digits });
    let s = &s[..cut];
    let s = if digits > 0 { s.trim_end_matches('0').trim_end_matches('.') } else { s };
    if s == "-0" { "-0".into() } else { s.into() }
}

/// `DisplayHelper.humanReadableNumber`; `commas` is the `dfCommas` format, else
/// fewer digits the larger the number.
pub fn human_number(number: f64, unit: &str, milli: bool, commas: bool) -> String {
    if number.abs() < 1.0e-5 {
        return format!("0{unit}");
    }
    let mut n = number.abs();
    let mut milli = milli;
    if milli && n >= 1000.0 {
        n /= 1000.0;
        milli = false;
    }
    let exp = if !commas && n < 10000.0 { 0 } else { (n.log10() as i32 / 3).min(7) };
    if exp > 0 {
        n /= 1000f64.powi(exp);
    }
    let digits = if commas || n < 10.0 { 2 } else if n < 100.0 { 1 } else { 0 };
    let sign = if number < 0.0 { "-" } else { "" };
    let suffix = match exp {
        e if e > 0 => &"kMGTPEZ"[e as usize - 1..e as usize],
        _ if milli => "m",
        _ => "",
    };
    format!("{sign}{}{suffix}{unit}", decimal(n, digits))
}

/// `Element.cachedNarration`.
pub fn cached_narration(n: &Node) -> Option<Text> {
    let known = n.borrow().narration.clone();
    match known {
        Narration::None => None,
        Narration::Text(t) => Some(t),
        Narration::Ask => {
            let t = narration(n);
            n.borrow_mut().narration = t.clone().map_or(Narration::None, Narration::Text);
            t
        }
    }
}

/// `getNarration` of each class.
fn narration(n: &Node) -> Option<Text> {
    let count = |v: f32| vec![Text::literal((v.ceil() as i32).to_string())];
    match &n.borrow().kind {
        Kind::Text { text, .. } => Some(text.clone()),
        Kind::Item { stack: Some(s), .. } => {
            let name = crate::cx::host(|h| h.hover_name(s)).unwrap_or_default();
            Some(Text::literal(format!("{} {name}", s.count())))
        }
        Kind::Progress { view, .. } => view.text.clone(),
        Kind::Compound { large, .. } => narration(large),
        Kind::Health(h) => Some(Text::translate("narration.jade.health", count(h.health))),
        Kind::Armor(a) => Some(Text::translate("narration.jade.armor", count(a.armor))),
        Kind::Box(b) => Some(b.tooltip.narration()).filter(|s| !s.is_empty()).map(Text::literal),
        _ => None,
    }
}

impl Tooltip {
    /// `Tooltip.getNarration`.
    pub fn narration(&self) -> String {
        let mut out = String::new();
        for line in &self.lines {
            for e in &line.elements {
                if let Some(t) = cached_narration(e) {
                    out.push_str(&string(&t));
                    out.push_str(". ");
                }
            }
            if !line.elements.is_empty() && !out.is_empty() {
                out.push('\n');
            }
        }
        if out.ends_with('\n') {
            out.pop();
        }
        out
    }
}

/// `JadeUI.text`.
pub fn text(text: Text) -> Node {
    let text = crate::text::clean(text);
    let w = text_width(&text).max(0);
    node(w, LINE_HEIGHT - 1, Some(0), Kind::Text { text, scale: 1.0, alpha: 1.0, text_width: w })
}

/// `TextElement.scale`.
pub fn scaled(n: Node, by: f32) -> Node {
    {
        let mut e = n.borrow_mut();
        if let Kind::Text { text, scale, .. } = &mut e.kind {
            *scale = by;
            let w = ((text_width(text) as f32 * by + 0.5).floor() as i32).max(0);
            (e.width, e.height) = (w, (LINE_HEIGHT as f32 * by + 0.5).floor() as i32 - 1);
        }
    }
    n
}

pub fn horizontal_line() -> Node {
    node(10, 4, Some(0), Kind::Line { color: normal_color() })
}

impl BoxStyle {
    fn render(&self, g: &mut Gfx<'_>, has_icon: bool, r: [i32; 4], alpha: f32) {
        let icon = self.with_icon_sprite.as_ref().filter(|_| has_icon);
        let Some(sprite) = icon.or(self.sprite.as_ref()) else { return };
        let [x, y, w, h] = r;
        let color = white(alpha);
        if self.tooltip {
            // `TooltipRenderUtil.getBackgroundSprite` / `getFrameSprite`.
            for part in ["background", "frame"] {
                let id = Id { ns: sprite.ns.clone(), path: format!("tooltip/{}_{part}", sprite.path) };
                g.sprite_raw(&id, x - 9, y - 9, w + 18, h + 18, color);
            }
        } else {
            g.sprite_raw(sprite, x, y, w, h, color);
        }
    }
}

impl SneakyDetails {
    fn render(&self, g: &mut Gfx<'_>, r: [i32; 4]) {
        let [ex, ey, ew, eh] = r.map(|v| v as f32);
        let x = ex + ew / 2.0 - self.width as f32 / 2.0 + self.offset[0];
        let mut y = ey + eh - self.height as f32 / 2.0 + self.offset[1];
        let mut alpha = 1.0;
        if self.animation == "breath" {
            let breath = (g.ticks / 5.0) % self.period - 2.0;
            if breath > 4.0 {
                return;
            }
            alpha = 1.0 - breath.abs() / 2.0;
            y += self.distance * breath;
            if alpha < 0.016 {
                return;
            }
        }
        g.posed(x, y, 1.0, |g| g.sprite(&self.sprite, 0, 0, self.width, self.height, white(alpha)));
    }
}

fn is_root(tag: &Option<Id>) -> bool {
    tag.as_ref().is_some_and(|t| t.ns == "minecraft" && t.path == "root")
}

fn hud(path: &str) -> Id {
    Id { ns: "minecraft".into(), path: format!("hud/{path}") }
}

impl HeartType {
    /// `Hud.HeartType.getSprite(false, half, blink)`.
    fn sprite(self, half: bool, blink: bool) -> Id {
        let name = match self {
            HeartType::Normal => "",
            HeartType::Poisoned => "poisoned_",
            HeartType::Withered => "withered_",
            HeartType::Absorbing => "absorbing_",
            HeartType::Frozen => "frozen_",
        };
        let (half, blink) = (if half { "half" } else { "full" }, if blink { "_blinking" } else { "" });
        hud(&format!("heart/{name}{half}{blink}"))
    }
}

/// `extractRenderState`; the mouse is `None` where Java passes -1.
pub fn render(n: &Node, g: &mut Gfx<'_>, mouse: Option<(i32, i32)>) {
    let mut e = n.borrow_mut();
    let e = &mut *e;
    let r = [e.x, e.y, e.width, e.height];
    let [x, y, w, h] = r;
    let over = mouse.is_some_and(|(mx, my)| mx >= x && mx < x + w && my >= y && my < y + h);
    match &mut e.kind {
        Kind::Text { text, scale, alpha, text_width } => {
            let rtl = crate::cx::host(|h| h.language_right_to_left()).unwrap_or(false);
            let left = if rtl { x + w - *text_width } else { x };
            let color = apply_alpha(normal_color(), *alpha);
            if *scale == 1.0 {
                g.text(text, left as f32, y as f32, color);
            } else {
                g.posed(left as f32, y as f32 + *scale, *scale, |g| g.text(text, 0.0, 0.0, color));
            }
            if over && text.style.hover.is_some() {
                g.hover = Some(Hover::Text(text.clone()));
            }
        }
        Kind::Item { stack: Some(stack), scale, text } => {
            if over {
                g.hover = Some(Hover::Item(stack.clone()));
            }
            g.item(x as f32 + 1.0, y as f32 + 1.0, stack, *scale, text.as_deref());
        }
        Kind::Item { .. } | Kind::Linear(_) | Kind::Padded { .. } => {}
        Kind::Fluid { fluid, floating } => {
            let whole = Rect { x: x as f32, y: y as f32, w: w as f32, h: h as f32 };
            g.fluid(fluid, floating.unwrap_or(whole));
        }
        Kind::Spacer { wrapped, .. } => {
            if let Some(inner) = wrapped {
                render(inner, g, mouse);
            }
        }
        Kind::Sprite { sprite, tiled, ow, oh, color, floating } => {
            let whole = Rect { x: x as f32, y: y as f32, w: w as f32, h: h as f32 };
            let r = floating.unwrap_or(whole);
            let Some(o) = *tiled else {
                g.sprite_part(sprite, *ow, *oh, r, *color);
                if floating.is_some() && cfg().general.debug {
                    g.border(Rect { x: r.x.trunc(), y: r.y.trunc(), w: r.w.trunc(), h: r.h.trunc() }, 1.0, 0xFF00AAAA);
                }
                return;
            };
            let across = o == Orientation::Horizontal;
            let (len, step) = if across { (r.w, *ow as f32) } else { (r.h, *oh as f32) };
            let mut start = 0.0;
            while start < len {
                let size = step.min(len - start);
                let tile = if across {
                    Rect { x: r.x + start, w: size, ..r }
                } else {
                    Rect { y: r.y + start, h: size, ..r }
                };
                g.sprite_tile(sprite, *ow, *oh, across, tile, *color);
                start += step;
            }
        }
        Kind::Progress { view, track } => render_progress(view, *track, r, g),
        Kind::Compound { large, small } => {
            render(large, g, mouse);
            render(small, g, mouse);
        }
        Kind::Line { color } => {
            let (x, w, y) = (x as f32, w as f32, (y + h / 2) as f32);
            if theme().is_some_and(|t| t.shadow && !t.light) {
                let dark = (*color >> 2) & 0x003F_3F3F;
                let a = if *color >> 24 == 0 { 0xFF00_0000 } else { *color & 0xFF00_0000 };
                g.fill(x + 2.5, y + 0.5, x + w - 1.5, y + 1.0, a | dark);
            }
            g.fill(x + 2.0, y, x + w - 2.0, y + 0.5, *color);
        }
        Kind::Health(health) => render_health(health, &e.tag, x, y, g),
        Kind::Armor(a) => {
            let half = a.armor;
            icons(a.icons, a.per_line, a.lines, |i, dx, dy| {
                let mut put = |s: &str| g.sprite(&hud(s), x + dx, y + dy, 9, 9, u32::MAX);
                put("armor_empty");
                if i <= half.floor() as i32 {
                    put("armor_full");
                }
                if i as f32 > half && (i as f32) < half + 1.0 {
                    put("armor_half");
                }
            });
            if let Some(t) = &a.text {
                g.text(&Text::literal(t.clone()), x as f32 + 10.0, y as f32 + 1.0, normal_color());
            }
        }
        Kind::Box(b) => {
            if b.tooltip.is_empty() {
                return;
            }
            let root = is_root(&e.tag);
            let alpha = g.background_opacity * if root { cfg().overlay.alpha() } else { 1.0 };
            if alpha > 0.0 {
                b.style.render(g, b.icon.is_some(), r, alpha);
            }
            let clipped = g.clip(x, y, w, h);
            for inner in b.layout.iter().flat_map(renderables) {
                render(&inner, g, mouse);
            }
            if clipped {
                let _ = g.draw.pop_clip();
            }
            if let Some(p) = b.pending {
                box_progress_bar(&b.style, p, alpha, r, g);
            }
            if root && b.tooltip.sneaky_details {
                if let Some(t) = theme() {
                    t.sneaky_details.render(g, r);
                }
            }
        }
    }
}

impl Gfx<'_> {
    /// One tile: the sprite's length runs along the bar, its breadth is stretched.
    fn sprite_tile(&mut self, sprite: &Id, ow: i32, oh: i32, across: bool, r: Rect, color: u32) {
        let (sx, sy) = if across { (1.0, r.h / oh as f32) } else { (r.w / ow as f32, 1.0) };
        if sx <= 0.0 || sy <= 0.0 {
            return;
        }
        let mapped = theme().map_or_else(|| sprite.clone(), |t| t.map_sprite(sprite).clone());
        let i = |v: f32| (v * FINE).round() as i32;
        let draw = GuiDraw::Sprite {
            sprite: mapped.to_string().into(),
            x: 0,
            y: 0,
            w: i(if across { r.w } else { ow as f32 }),
            h: i(if across { oh as f32 } else { r.h }),
            region: Some([i(ow as f32), i(oh as f32), 0, 0]),
            color: apply_alpha(color, self.opacity),
            blend: Blend::Textured,
        };
        self.posed(r.x, r.y, 1.0, |g| g.paint(Some(PoseOp::Scale(sx / FINE, sy / FINE)), draw));
    }
}

/// The rows of hearts or armour, last icon first.
fn icons(count: i32, per_line: i32, lines: i32, mut f: impl FnMut(i32, i32, i32)) {
    let per_line = per_line.max(1);
    let (mut dx, mut dy) = ((count - 1).max(0) % per_line * 8, lines * 4 - 4);
    for i in (1..=count).rev() {
        f(i, dx, dy);
        dx -= 8;
        if dx < 0 {
            dx = per_line * 8 - 8;
            dy -= 4;
        }
    }
}

fn render_health(h: &mut Health, tag: &Option<Id>, x: i32, y: i32, g: &mut Gfx<'_>) {
    let health = (h.health + 0.5).floor();
    let hearts = health * 0.5;
    let (mut last, mut last_absorption, mut blink) = (hearts, h.absorption, false);
    if let (None, Some(tag)) = (h.track, tag) {
        let new = Track::Health(HealthTrack::new(health, h.absorption));
        h.track = Some(tracker(|t| t.get_or_create(tag, new)));
    }
    if let Some(key) = h.track {
        tracker(|t| {
            if let Some(Track::Health(t)) = t.get(key) {
                t.set_health(health, h.absorption);
                (last, last_absorption, blink) = (t.last_health * 0.5, t.last_absorption, t.is_blinking());
            }
        });
    }
    let container = hud(if blink { "heart/container_blinking" } else { "heart/container" });
    icons(h.icons, h.per_line, h.lines, |i, dx, dy| {
        let mut put = |s: &Id| g.sprite(s, x + dx, y + dy, 9, 9, u32::MAX);
        put(&container);
        let (mut heart, mut now, mut before) = (h.heart, hearts, last);
        if i > (h.max * 0.5).ceil() as i32 {
            heart = HeartType::Absorbing;
            now = (h.max.ceil() + h.absorption) * 0.5;
            before = (h.max.ceil() + last_absorption) * 0.5;
        }
        let f = i as f32;
        if i <= now.floor() as i32 {
            put(&heart.sprite(false, false));
        }
        if f > now {
            if i <= before.floor() as i32 {
                put(&heart.sprite(false, true));
            } else if f > before && f < before + 1.0 {
                put(&heart.sprite(true, true));
            }
            if f < now + 1.0 {
                put(&heart.sprite(true, false));
            }
        }
    });
    if let Some(t) = &h.text {
        g.text(&Text::literal(t.clone()), x as f32 + 10.0, y as f32 + 1.0, normal_color());
    }
}

/// `Part.themeColor`.
fn part_color(p: &Part) -> u32 {
    let themed = || Some(theme()?.progress_colors.get(p.message?));
    p.color.or_else(themed).unwrap_or(u32::MAX)
}

fn render_progress(view: &ProgressView, track: Option<u64>, r: [i32; 4], g: &mut Gfx<'_>) {
    let alpha = g.opacity;
    view.box_style.render(g, false, r, alpha);
    let values: Vec<_> = view.parts.iter().map(|p| p.value).collect();
    let mut smooth: Vec<f32> = values.iter().map(|v| v.progress).collect();
    if let Some(key) = track {
        let delta = g.delta;
        tracker(|t| {
            if let Some(Track::Progress(t)) = t.get(key) {
                t.set_progress(&values);
                t.update(delta);
                smooth = values.iter().map(|v| t.smooth(v)).collect();
            }
        });
    }
    let b = view.box_style.border_width;
    let [x, y, w, h] = [r[0] + b, r[1] + b, r[2] - b * 2, r[3] - b * 2];
    let (mut progress, mut start) = (0f32, 0f32);
    for (i, part) in view.parts.iter().enumerate() {
        if part.value.progress <= 0.0 {
            continue;
        }
        progress = (progress + smooth[i]).min(1.0);
        let part_width = (smooth[i] * w as f32).min(w as f32 - start);
        let overlay = part.overlay.clone().unwrap_or_else(|| {
            let o = sprite(Id { ns: "jade".into(), path: "progressbar".into() }, 16, 16);
            if let Kind::Sprite { tiled, color, .. } = &mut o.borrow_mut().kind {
                *tiled = Some(if view.style.vertical { Orientation::Vertical } else { Orientation::Horizontal });
                *color = part_color(part);
            }
            o
        });
        let last = i == view.parts.len() - 1 && view.style.foreground.is_none();
        let rect = Rect { x: x as f32 + start, y: y as f32, w: part_width, h: h as f32 };
        if last && set_floating(&overlay, Some(rect)) {
            render(&overlay, g, None);
            set_floating(&overlay, None);
            start += part_width;
        } else {
            let rounded = part_width.ceil() as i32;
            set_x(&overlay, x + start as i32);
            set_y(&overlay, y);
            if overlay.borrow().flex_grow.is_some() {
                set_free_space(&overlay, rounded, h);
            }
            render(&overlay, g, None);
            start += rounded as f32;
        }
        if progress == 1.0 {
            break;
        }
    }
    if let Some(fg) = view.style.foreground.as_ref().filter(|_| progress > 0.0) {
        g.sprite(fg, x, y, (w as f32 - start) as i32, h, u32::MAX);
    }
    if let Some(t) = &view.text {
        g.text(t, r[0] as f32 + 4.0, r[1] as f32 + 3.0, normal_color());
    }
}

/// `setFloatingRect`; false for an element that has none.
fn set_floating(n: &Node, rect: Option<Rect>) -> bool {
    match &mut n.borrow_mut().kind {
        Kind::Sprite { floating, .. } | Kind::Fluid { floating, .. } => {
            *floating = rect;
            true
        }
        _ => false,
    }
}

fn box_progress_bar(style: &BoxStyle, p: BoxProgress, box_alpha: f32, r: [i32; 4], g: &mut Gfx<'_>) {
    let color = apply_alpha(p.color.unwrap_or(style.progress_colors.get(p.ty)), p.alpha * box_alpha);
    let [top, right, bottom, left] = style.progress_offset.unwrap_or_default();
    let x = r[0] as f32 + left;
    let y = (r[1] + r[3]) as f32;
    let w = r[2] as f32 + right - left;
    g.fill(x, y - 1.0 + top, x + w * p.progress.clamp(0.0, 1.0), y + bottom, color);
}

/// `BoxElementImpl.beforeRender`; `delta` is `getGameTimeDeltaTicks`.
pub fn before_render(n: &Node, partial: f32, delta: f32) {
    let layout = {
        let mut e = n.borrow_mut();
        let tag = e.tag.clone();
        let Kind::Box(b) = &mut e.kind else { return };
        box_progress(b, tag.as_ref(), partial, delta);
        b.layout.clone()
    };
    for inner in layout.iter().flat_map(renderables) {
        before_render(&inner, partial, delta);
    }
}

fn box_progress(b: &mut BoxElement, tag: Option<&Id>, partial: f32, delta: f32) {
    let current = b.providers.iter().find_map(|p| (p.1)(partial));
    if b.fade_track.is_none() {
        b.fade_track = tag.and_then(|tag| {
            tracker(|t| {
                t.find_fade(tag).or_else(|| {
                    current.map(|_| t.get_or_create(tag, Track::Fade(FadeTrack::default())))
                })
            })
        });
    }
    let store = |b: &BoxElement, touch: bool| {
        if let Some(key) = b.fade_track {
            tracker(|t| {
                if let Some(Track::Fade(f)) = t.get(key) {
                    *f = FadeTrack { progress: b.fade, alpha: b.fade_alpha };
                }
                if touch {
                    t.touch(key);
                }
            });
        }
    };
    if let Some(p) = current {
        (b.fade, b.fade_alpha, b.pending) = (Some(p), p.alpha, Some(p));
        store(b, true);
        return;
    }
    if b.fade.is_none() {
        if let Some(Track::Fade(f)) = b.fade_track.and_then(|key| tracker(|t| t.get(key).cloned())) {
            (b.fade, b.fade_alpha) = (f.progress, f.alpha);
        }
    }
    let Some(p) = b.fade else {
        b.pending = None;
        return;
    };
    b.fade_alpha -= delta * 0.1;
    if b.fade_alpha <= 0.0 {
        (b.fade, b.fade_alpha, b.pending) = (None, 0.0, None);
    } else {
        b.pending = Some(BoxProgress { alpha: b.fade_alpha, ..p });
    }
    store(b, b.fade.is_some());
}
