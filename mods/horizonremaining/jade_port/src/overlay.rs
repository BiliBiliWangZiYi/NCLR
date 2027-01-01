//! `WailaTickHandler`, `ObjectDataCenter`, `OverlayRenderer` and `TooltipAnimation`.
use crate::accessor::*;
use crate::client::*;
use crate::config::{BossBarOverlapMode, DisplayMode, IconMode};
use crate::json::J;
use crate::names::{JADE_STACK, POLYMER_STACK, custom_data, mod_name_of, special_id, tag_str};
use crate::render::{Gfx, Hover, THEMES, before_render, cached_narration, render, theme};
use crate::state::{self, cfg};
use crate::text::*;
use crate::theme::BoxStyle;
use crate::trace::{self, BlockTarget, Target};
use crate::track::tracker;
use crate::ui::{self, Kind, Node, NodeExt, Rect, Tooltip};
use crate::{KEY_DETAILS, KEY_OVERLAY, access, cx, key_down, net, now_ms, vanilla};
use mod_api::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

pub const ROOT: &str = "minecraft:root";
pub const ROOT_ICON: &str = "jade:root_icon";
const RATE_LIMIT: i64 = 250;

/// What `Minecraft.gui.screen()` is to the overlay.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Over {
    #[default]
    Nothing,
    /// A `PreviewOptionsScreen`; `adjusting` while the position is being dragged.
    Preview { force: bool, adjusting: bool },
    /// `PinScreen`.
    Pinned,
}

/// What must wait for a hook that may change the game.
pub enum Later {
    Narrate(String),
    Say(Text),
}

#[derive(Clone, Copy, Default)]
pub struct Animation {
    pub expected: Rect,
    pub rect: Rect,
    start: Rect,
    start_time: i64,
    pub scale: f32,
    show_hide: f32,
    alpha: f32,
}

#[derive(Clone, PartialEq)]
enum Object {
    BlockEntity([i32; 3], String),
    Block(String),
    Entity(u32),
}

#[derive(Default)]
pub struct Overlay {
    pub root: Option<Node>,
    /// `State`: what is looked at, with its data once the server sent it.
    pub state: Option<(Accessor, Option<Compound>)>,
    pub anim: Animation,
    pub over: Over,
    ticks: f32,
    shown: bool,
    linger: Option<Node>,
    disappear: f32,
    last_object: Option<Object>,
    last_update: i64,
    pub server_connected: bool,
    last_narration: String,
    last_narration_time: i64,
    in_powder_snow: i64,
    /// `renderDistanceStart` and `renderDistanceEnd` of the last frame's fog.
    pub fog: [f32; 2],
    pub later: Vec<Later>,
}

thread_local! {
    pub static OVERLAY: RefCell<Overlay> = RefCell::default();
    /// The game time's partial tick and its delta, for the breaking progress.
    static PARTIAL: Cell<[f32; 2]> = const { Cell::new([1.0, 0.0]) };
}

pub fn with<R>(f: impl FnOnce(&mut Overlay) -> R) -> R {
    OVERLAY.with_borrow_mut(f)
}

/// `ClientProxy.shouldShowBeforeGui`.
pub fn before_gui(h: &dyn ClientHost) -> bool {
    let id = h.current_screen().map(|s| s.id).unwrap_or_default();
    h.client_session().client_level().is_some()
        && !matches!(id.as_str(), "message" | "progress")
        && !cfg().general.hide_from_guis
}

impl Overlay {
    /// `ClientProxy.shouldHideWithGui`.
    fn hidden_with_gui(&self, h: &dyn ClientHost) -> bool {
        self.over == Over::Nothing && h.current_screen().is_some() && !before_gui(h)
    }
    pub fn pinned(&self) -> bool {
        self.over == Over::Pinned
    }
    fn adjusting(&self) -> bool {
        matches!(self.over, Over::Preview { adjusting: true, .. })
    }

    pub fn narrate_element(&mut self, n: &Node, dedupe: bool) {
        if now_ms() - self.last_narration_time < 500 {
            return;
        }
        if let Some(t) = cached_narration(n) {
            self.narrate(strip_codes(&cx::string(&t)), dedupe);
            self.last_narration_time = now_ms();
        }
    }
    pub fn narrate(&mut self, message: String, dedupe: bool) {
        if message.is_empty() || dedupe && message == self.last_narration {
            return;
        }
        if cfg().general.debug {
            log::info!("Narrating: {message}");
        }
        self.later.push(Later::Narrate(message.clone()));
        self.last_narration = message;
    }

    pub fn clear_state(&mut self) {
        self.last_narration.clear();
        self.state = None;
        self.root = None;
        tracker(|t| t.clear());
    }
    pub fn request_server_data(&mut self) {
        self.last_update = 0;
    }
    /// `ObjectDataCenter.disconnect`.
    pub fn disconnect(&mut self) {
        self.server_connected = false;
        self.last_object = None;
        self.clear_state();
    }
    /// `setData`.
    pub fn set_data(&mut self, data: Compound) {
        if let Some((a, held)) = &mut self.state {
            if a.verify_data(&data) {
                *held = Some(data);
            }
        }
    }

    /// `tickClient`.
    pub fn tick(&mut self, h: &dyn ClientHost, n: &dyn Native) {
        let Some(level) = h.client_session().client_level() else {
            self.linger = None;
            self.clear_state();
            return;
        };
        vanilla::note_breaking(h, n);
        tracker(|t| t.tick());
        let cfg = cfg();
        if !cfg.general.display_tooltip {
            self.clear_state();
            return;
        }
        if self.pinned() || self.hidden_with_gui(h) {
            return;
        }
        if h.camera_entity().is_none() {
            self.clear_state();
            return;
        }
        let data = self.state.as_ref().and_then(|s| s.1.clone());
        let mut a = match trace::target() {
            None if !matches!(self.over, Over::Preview { .. }) => {
                self.clear_state();
                return;
            }
            Some(Target::Block(at)) => match level.block_state(h, at.pos) {
                Some(s) if h.block_states().is_air(s) != Some(true) => {
                    Accessor { what: What::Block(block_acc(h, level, at, s)), verify: true, ..Accessor::empty() }
                }
                _ => Accessor::empty(),
            },
            Some(Target::Entity { entity, point }) => {
                Accessor { what: What::Entity(entity_acc(h, entity, point)), verify: true, ..Accessor::empty() }
            }
            None => grass(h, level).unwrap_or_else(Accessor::empty),
        };
        a.connected = self.server_connected;
        a.details = key_down(h, KEY_DETAILS);
        if a.verify {
            a.rep = fake_rep(h, data.as_ref().filter(|d| a.verify_data(d)));
            self.ray_trace_callbacks(h, n, level, &mut a);
        }
        let kept = data.filter(|d| a.verify_data(d));

        let object = match &a.what {
            What::Block(b) if b.be.is_some() => Some(Object::BlockEntity(b.at.pos, b.id.clone())),
            What::Block(b) => Some(Object::Block(b.id.clone())),
            What::Entity(e) => Some(Object::Entity(e.entity.id())),
            What::Empty => None,
        };
        if object != self.last_object {
            tracker(|t| t.clear());
            self.last_object = object;
            self.request_server_data();
        }
        a.data = kept.clone().unwrap_or_default();
        if !should_display(&Ctx { h, n, a: &a, cfg: &cfg }) {
            self.clear_state();
            return;
        }
        self.state = Some((a.clone(), kept.clone()));
        if a.connected {
            let wanted = wanted(&Ctx { h, n, a: &a, cfg: &cfg });
            if now_ms() - self.last_update >= RATE_LIMIT {
                self.last_update = now_ms();
                if !wanted.is_empty() {
                    request(h, &a, &wanted);
                }
            }
            if !wanted.is_empty() && kept.is_none() {
                return;
            }
        }
        self.collect(&Ctx { h, n, a: &a, cfg: &cfg });
    }

    /// The second half of `tickClient`: the tooltip itself.
    fn collect(&mut self, c: &Ctx<'_>) {
        let mut tooltip = Tooltip::default();
        let icon = icon(c);
        tooltip.icon = icon;
        if c.cfg.general.display_mode == DisplayMode::Lite && !c.a.details {
            let mut dummy = Tooltip::default();
            let by: std::collections::HashMap<_, _> = crate::PRIORITIES.with_borrow(Clone::clone);
            gather(c, &mut tooltip, Some(&mut dummy), &|id| by.get(id).copied().unwrap_or(0));
            tooltip.sneaky_details |= !dummy.is_empty();
        } else {
            gather(c, &mut tooltip, None, &|_| 0);
        }
        if let Some(Tag::List(l)) = c.a.rep.as_ref().and_then(custom_data).and_then(|d| d.get("$jade:remove")) {
            for tag in l.iter().filter_map(tag_str) {
                tooltip.remove(&id(&tag));
            }
        }
        let Some(theme) = theme() else { return };
        tooltip.icon = modify_icon(c.h, tooltip.icon.take());
        let new = ui::boxed(tooltip, theme.tooltip_style.clone()).tag(id(ROOT));
        if c.a.block().is_some() {
            if let Kind::Box(b) = &mut new.borrow_mut().kind {
                b.add_progress_provider(
                    100,
                    Rc::new(|_| {
                        let [partial, delta] = PARTIAL.get();
                        vanilla::breaking_progress(partial, delta)
                    }),
                );
            }
        }
        let same = |o: &Node| {
            ui::x(o) == ui::x(&new) && ui::y(o) == ui::y(&new) && layout_size(o) == layout_size(&new)
        };
        if !self.root.as_ref().is_some_and(same) {
            self.anim.start = self.anim.rect;
            self.anim.start_time = now_ms();
        }
        self.root = Some(new);
    }

    /// The callbacks of `addRayTraceCallback` in priority order.
    fn ray_trace_callbacks(&mut self, h: &dyn ClientHost, n: &dyn Native, level: LevelRef, a: &mut Accessor) {
        // -10010 `DatapackBlockManager.override`: an item display that names a block of its own.
        if let (None, What::Entity(e)) = (&a.rep, &a.what) {
            if e.is("item_display") {
                let view = self.state.as_ref().and_then(|s| s.1.as_ref()).and_then(|d| field(d, "$nbt"));
                a.rep = shown_item(h, view).filter(|s| special_id(s).is_some());
            }
        }
        // -10000 the hide lists.
        let hide = match &a.what {
            What::Block(b) => access::hidden(|l| l.blocks.contains(&b.id)),
            What::Entity(e) => access::hidden(|l| l.entities.contains(&e.kind)),
            What::Empty => false,
        };
        let cfg = cfg();
        // `maybeLowVisionUser`.
        let narrated = cfg.accessibility.should_enable_tts();
        if hide || !narrated && self.in_fog(h, n, level, a) {
            *a = Accessor { connected: a.connected, details: a.details, ..Accessor::empty() };
        }
        if narrated || !cfg.general.builtin_camouflage {
            return;
        }
        // -10 `builtInOverrides`.
        let Some(player) = h.local_player() else { return };
        if in_powder_snow(h, level, player.entity()) {
            self.in_powder_snow = now_ms();
        }
        let What::Block(b) = &mut a.what else { return };
        if matches!(player.game_mode(h), Some(GameMode::Creative | GameMode::Spectator)) {
            return;
        }
        let plain = |to: &str| h.block_key(to).and_then(|k| h.block_state_default(k));
        if let Some(chest) = b.id.strip_prefix("minecraft:trapped_").filter(|p| *p == "chest") {
            let Some(mut s) = plain(&format!("minecraft:{chest}")) else { return };
            for key in ["facing", "type", "waterlogged"] {
                if let Some(v) = b.prop(h, key) {
                    s = s.with(&h.block_states(), key, &v).unwrap_or(s);
                }
            }
            (b.state, b.id) = (s, format!("minecraft:{chest}"));
            return;
        }
        let snow = b.id == "minecraft:powder_snow" && now_ms() - self.in_powder_snow > 8000;
        // A brushable block is only hidden when it turns into another `suspicious_` one,
        // which none of the game's does.
        let to = match b.id.strip_prefix("minecraft:infested_") {
            Some(host) => format!("minecraft:{host}"),
            None if snow => "minecraft:snow_block".into(),
            None => return,
        };
        if let Some(s) = plain(&to) {
            (b.state, b.id, b.be) = (s, to, None);
            b.be_kind.clear();
        }
    }

    /// `limitMobEffectFog`.
    fn in_fog(&self, h: &dyn ClientHost, n: &dyn Native, level: LevelRef, a: &Accessor) -> bool {
        let Some(point) = a.point().or_else(|| h.camera().map(|c| c.position)) else { return false };
        if n.darkness() > 0.15 {
            let pos = point.map(|v| v.floor() as i32);
            let sky = level.brightness(h, LightLayer::Sky, pos).map(|v| v as i32).unwrap_or(0);
            let block = level.brightness(h, LightLayer::Block, pos).map(|v| v as i32).unwrap_or(0);
            if block.max(sky - level.get_sky_darken(h).unwrap_or(0)) < 7 {
                return true;
            }
        }
        if self.fog == [0.0; 2] {
            return false;
        }
        let dist = f64::from((self.fog[0] + self.fog[1]) * 0.5);
        let Some(at) = h.local_player().and_then(|p| p.entity().position(h)) else { return false };
        // `HitResult.distanceTo` is the squared distance to the entity's feet.
        (0..3).map(|i| (point[i] - at[i]).powi(2)).sum::<f64>() > dist * dist
    }

    // ---- OverlayRenderer ----------------------------------------------------

    /// `getBossBarRect`.
    fn boss_bar_rect(&self, h: &dyn ClientHost, size: [f32; 2]) -> Option<Rect> {
        let bars = h.client_session().client_boss_bars()?.len() as i32;
        let mut y = 12;
        for _ in 0..bars {
            y += 19;
            if y >= size[1] as i32 / 3 {
                break;
            }
        }
        let x = (size[0] as i32 / 2 - 91) as f32;
        (bars > 0).then(|| Rect { x, y: 0.0, w: 182.0, h: (y - 12) as f32 })
    }

    fn should_show(&self, h: &dyn ClientHost) -> bool {
        let g = &cfg().general;
        let hold = || g.display_mode != DisplayMode::HoldKey || key_down(h, KEY_OVERLAY);
        // `HIDE_TOOLTIP` asks for a rectangle that is only kept in `PUSH_DOWN`, so it hides nothing in Java.
        self.root.is_some() && g.display_tooltip && hold()
    }

    /// `updateExpectedRect`.
    pub fn update_expected_rect(&mut self, h: &dyn ClientHost, root: &Node, size: [f32; 2]) {
        let cfg = cfg();
        let o = &cfg.overlay;
        let flip = |v: f32| try_flip(h, v);
        let x = size[0] * flip(o.pos_x());
        let y = size[1] * (1.0 - o.pos_y());
        let (w, hh) = layout_size(root);
        let a = &mut self.anim;
        a.scale = o.scale();
        let threshold = size[1] * o.auto_scale_threshold;
        let pinned = self.over == Over::Pinned;
        if !pinned && hh as f32 * a.scale > threshold {
            a.scale = (a.scale * 0.5).max(threshold / hh as f32);
        }
        let e = &mut a.expected;
        e.w = (w as f32 * a.scale) as i32 as f32;
        e.h = (hh as f32 * a.scale) as i32 as f32;
        e.x = (x - e.w * flip(o.anchor_x())) as i32 as f32;
        e.y = (y - e.h * o.anchor_y()) as i32 as f32;
        if self.adjusting() {
            return;
        }
        if cfg.general.boss_bar_overlap_mode != BossBarOverlapMode::PushDown {
            return;
        }
        if let Some(b) = self.boss_bar_rect(h, size).filter(|b| b.intersects(&self.anim.expected)) {
            self.anim.expected.y = b.y + b.h;
        }
    }

    /// `updateRect`.
    fn update_rect(&mut self, root: &Node) {
        let a = &mut self.anim;
        if a.rect.w == 0.0 {
            (a.rect, a.alpha) = (a.expected, a.show_hide);
            return;
        }
        let progress = (now_ms() - a.start_time) as f32 / 75.0;
        a.alpha = a.show_hide.min(progress.max(0.55));
        let animated = cfg().overlay.animation;
        let chase = |from: f32, to: f32| if !animated || progress >= 1.0 { to } else { from + (to - from) * progress };
        let old = a.rect;
        a.rect = Rect {
            x: chase(a.start.x, a.expected.x),
            y: chase(a.start.y, a.expected.y),
            w: chase(a.start.w, a.expected.w),
            h: chase(a.start.h, a.expected.h),
        };
        let mut e = root.borrow_mut();
        if !animated || old.w != a.expected.w {
            e.width = (a.rect.w / a.scale) as i32;
        }
        if !animated || old.h != a.expected.h {
            e.height = (a.rect.h / a.scale) as i32;
        }
    }

    fn should_show_now(&mut self, h: &dyn ClientHost, root: &Node, size: [f32; 2], tabs: bool) -> bool {
        let empty = matches!(&root.borrow().kind, Kind::Box(b) if b.tooltip.is_empty());
        if empty || self.hidden_with_gui(h) {
            return false;
        }
        self.update_expected_rect(h, root, size);
        if let Over::Preview { force, .. } = self.over {
            if force {
                return true;
            }
            if state::with(|s| s.root.history.preview_overlay) == Some(false) {
                return false;
            }
            let [x, y] = mouse(h, size);
            if self.anim.expected.contains(x as i32 as f32, y as i32 as f32) {
                return false;
            }
        }
        !h.reload_overlay_visible() && !(tabs && cfg().general.hide_from_tab_list)
    }

    /// `renderOverlay478757`; `delta` is the frame in ticks, `tabs` whether the tab list shows.
    pub fn frame(&mut self, h: &dyn ClientHost, draw: &mut dyn DrawContext, delta: f32, partial: f32, tabs: bool) {
        self.ticks += delta;
        self.shown = false;
        let game_delta = draw.game_time_delta_ticks();
        PARTIAL.set([partial, game_delta]);
        let size = draw.size();
        let size = [size[0] as f32, size[1] as f32];
        let cfg = cfg();
        let mut root = self.root.clone();
        let mut show = if root.is_none() && self.adjusting() {
            let mut t = Tooltip::default();
            t.add_text(title(block_text("minecraft:grass_block")));
            t.add(crate::render::text(mod_name_text(&mod_name_of("minecraft:grass_block"))));
            let Some(style) = theme().map(|t| t.tooltip_style.clone()) else { return };
            let n = ui::boxed(t, style).tag(id(ROOT));
            self.update_expected_rect(h, &n, size);
            root = Some(n);
            true
        } else {
            self.should_show(h)
        };
        if root.is_some() {
            self.linger = root.clone();
        }
        if root.is_none() && self.linger.is_some() {
            self.disappear += delta;
            if self.disappear < cfg.overlay.disappearing_delay {
                root = self.linger.clone();
                show = true;
            }
        } else {
            self.disappear = 0.0;
        }
        if cfg.overlay.animation && self.linger.is_some() {
            root = self.linger.clone();
            let speed = if cfg.general.debug { 0.1 } else { 0.6 };
            let step = if show { speed } else { -speed };
            self.anim.show_hide = (self.anim.show_hide + step * delta).clamp(0.0, 1.0);
        } else {
            self.anim.show_hide = if show { 1.0 } else { 0.0 };
        }
        let Some(root) = root else { return };
        let hide = self.anim.show_hide < 0.1 || !self.should_show_now(h, &root, size, tabs);
        if hide && !self.adjusting() {
            self.linger = None;
            self.anim.rect.w = 0.0;
            return;
        }
        self.render(h, draw, &root, size, delta, game_delta);
        self.shown = true;
    }

    fn render(
        &mut self,
        h: &dyn ClientHost,
        draw: &mut dyn DrawContext,
        root: &Node,
        size: [f32; 2],
        delta: f32,
        game_delta: f32,
    ) {
        self.update_rect(root);
        if self.state.is_some() {
            before_render(root, delta, game_delta);
        }
        let a = self.anim;
        let at = mouse(h, size);
        let pointer = self.pinned().then(|| {
            (((at[0] - a.rect.x) / a.scale) as i32, ((at[1] - a.rect.y) / a.scale) as i32)
        });
        let debug = cfg().general.debug && h.modifiers().control();
        let boss = if debug { self.boss_bar_rect(h, size) } else { None };
        let mut g = Gfx {
            draw,
            at: [0.0, 0.0],
            scale: 1.0,
            opacity: a.alpha,
            background_opacity: a.show_hide,
            ticks: self.ticks,
            delta,
            hover: None,
        };
        if let Some(b) = boss {
            debug_border(&mut g, b, 2.0, 0x88FF_00FF);
        }
        (g.at, g.scale) = ([a.rect.x, a.rect.y], a.scale);
        render(root, &mut g, pointer);
        let keys = h.modifiers();
        if debug {
            debug_borders(root, &mut g, true, keys.alt(), ui::x(root) + ui::width(root) / 2);
        } else if let Some((x, y)) = pointer.filter(|_| keys.control()) {
            let n = child_at(root, x, y).unwrap_or_else(|| root.clone());
            debug_borders(&n, &mut g, false, keys.alt(), ui::x(root) + ui::width(root) / 2);
        }
        let hover = g.hover.take();
        match hover {
            Some(Hover::Text(t)) => {
                let _ = draw.gui_tooltip(&[t], at);
            }
            Some(Hover::Item(s)) => {
                let _ = draw.gui_tooltip(&lines(h, &s), at);
            }
            None => {}
        }
        if cfg().accessibility.should_enable_tts() {
            self.narrate_element(root, true);
        }
    }

    /// The item under the pointer of a pinned box (`CopyBehavior` of `ItemStackElement`).
    pub fn item_at(&self, h: &dyn ClientHost, size: [f32; 2]) -> Option<ItemStack> {
        let root = self.root.as_ref()?;
        let (at, a) = (mouse(h, size), &self.anim);
        let x = ((at[0] - a.rect.x) / a.scale) as i32;
        let y = ((at[1] - a.rect.y) / a.scale) as i32;
        let mut found = None;
        ui::visit(root, &mut |n| {
            let over = (ui::x(n)..ui::x(n) + ui::width(n)).contains(&x) && (ui::y(n)..ui::y(n) + ui::height(n)).contains(&y);
            if let Kind::Item { stack: Some(s), .. } = &n.borrow().kind {
                if over {
                    found = Some(s.clone());
                }
            }
        });
        found
    }

    /// `BossHealthOverlayMixin`: whether the boss bars are left out this frame.
    pub fn hides_boss_bar(&self) -> bool {
        self.shown && cfg().general.boss_bar_overlap_mode == BossBarOverlapMode::HideBossBar
    }
}

/// `getChildAt`: the box's part under the pointer.
fn child_at(root: &Node, x: i32, y: i32) -> Option<Node> {
    let Kind::Box(b) = &root.borrow().kind else { return None };
    let over = |n: &Node| {
        (ui::x(n)..ui::x(n) + ui::width(n)).contains(&x) && (ui::y(n)..ui::y(n) + ui::height(n)).contains(&y)
    };
    b.layout.iter().flat_map(ui::renderables).find(over)
}

/// `DisplayHelper.drawBorder` with corners.
fn debug_border(g: &mut Gfx<'_>, r: Rect, w: f32, color: u32) {
    let (x1, y1) = (r.x + r.w, r.y + r.h);
    g.fill(r.x + w, r.y, x1 - w, r.y + w, color);
    g.fill(r.x + w, y1 - w, x1 - w, y1, color);
    g.fill(r.x, r.y, r.x + w, y1, color);
    g.fill(x1 - w, r.y, x1, y1, color);
}

/// `Element.renderDebug` and `BoxElementImpl.renderDebug`.
fn debug_borders(n: &Node, g: &mut Gfx<'_>, children: bool, tags: bool, center: i32) {
    let rect = |n: &Node| {
        let [x, y, w, h] = [ui::x(n), ui::y(n), ui::width(n), ui::height(n)].map(|v| v as f32);
        Rect { x, y, w, h }
    };
    let r = rect(n);
    debug_border(g, r, 1.0, 0x88FF_0000);
    let tag = n.borrow().tag.as_ref().filter(|_| tags).map(ToString::to_string);
    if let Some(tag) = tag {
        let text = Text::literal(tag);
        let w = crate::cx::text_width(&text);
        g.posed(r.x, r.y, 0.5, |g| {
            let dx = if r.x as i32 > center { r.w * 2.0 } else { -(w as f32) - 4.0 };
            g.posed(dx, 0.0, 1.0, |g| {
                g.fill(0.0, 0.0, w as f32 + 4.0, 13.0, 0x8800_0000);
                g.text_raw(&text, 2, 2, 0xFFFF_FFFF, false);
            });
        });
    }
    let layout = match &n.borrow().kind {
        Kind::Box(b) if children => b.layout.clone(),
        _ => None,
    };
    let Some(layout) = layout else { return };
    ui::visit(&layout, &mut |n| {
        if matches!(n.borrow().kind, Kind::Linear(_) | Kind::Padded { .. }) {
            debug_border(g, rect(n), 1.0, 0x8800_FF00);
        } else {
            debug_borders(n, g, children, tags, center);
        }
    });
}

/// `root.layout`'s size, which the box animates to.
pub fn layout_size(n: &Node) -> (i32, i32) {
    match &n.borrow().kind {
        Kind::Box(b) => b.layout.as_ref().map_or((0, 0), |l| (ui::width(l), ui::height(l))),
        _ => (0, 0),
    }
}

/// The pointer in GUI pixels.
pub fn mouse(h: &dyn ClientHost, size: [f32; 2]) -> [f32; 2] {
    let [x, y] = h.cursor();
    let window = size;
    [x * size[0] / window[0].max(1.0), y * size[1] / window[1].max(1.0)]
}

/// `Accessibility.tryFlip`.
pub fn try_flip(h: &dyn ClientHost, v: f32) -> f32 {
    let flip = cfg().accessibility.flip_main_hand && h.gui_options().main_hand_left;
    if flip { 1.0 - v } else { v }
}

/// The grass block a preview shows with nothing in sight.
fn grass(h: &dyn ClientHost, level: LevelRef) -> Option<Accessor> {
    let state = h.block_state_default(h.block_key("minecraft:grass_block")?)?;
    let at = h.camera_entity()?.position(h)?;
    let pos = at.map(|v| v.floor() as i32);
    let at = BlockTarget { pos, hit: BlockHit::new(at, [0, 1, 0], false) };
    let mut b = block_acc(h, level, at, state);
    (b.be, b.be_kind) = (None, String::new());
    Some(Accessor { what: What::Block(b), ..Accessor::empty() })
}

/// The item of a display standing in the block (`getFakeBlock`), as the server saw it.
fn fake_rep(h: &dyn ClientHost, data: Option<&Compound>) -> Option<ItemStack> {
    get_item(h, field(data?, "$rep")?).map(|s| s.0)
}

/// `getFakeBlock`'s choice between the displays in a block.
pub fn best_display(stacks: impl IntoIterator<Item = ItemStack>) -> Option<ItemStack> {
    let mut best = (0.0, None);
    for s in stacks {
        let mut score = 0.0;
        if let Some(d) = custom_data(&s) {
            if d.get(JADE_STACK).is_some() {
                score += 10.0;
            } else if d.get(POLYMER_STACK).is_some() {
                score += 2.0;
            }
        }
        if crate::names::component(&s, "minecraft:item_model").is_some() {
            score += 1.0;
        }
        if score > best.0 {
            best = (score, Some(s));
        }
    }
    best.1
}

fn in_powder_snow(h: &dyn ClientHost, level: LevelRef, e: EntityRef) -> bool {
    let Some([min, max]) = e.bounding_box(h) else { return false };
    let (min, max) = (min.map(|v| (v + 1.0e-5).floor() as i32), max.map(|v| (v - 1.0e-5).floor() as i32));
    let is = |p: [i32; 3]| {
        level.block_state(h, p).is_some_and(|s| s.block().id(h) == "minecraft:powder_snow")
    };
    (min[1]..=max[1]).any(|y| (min[0]..=max[0]).any(|x| (min[2]..=max[2]).any(|z| is([x, y, z]))))
}

/// `Theme.modifyIcon`.
fn modify_icon(h: &dyn ClientHost, icon: Option<Node>) -> Option<Node> {
    let mode = cfg().overlay.icon_mode;
    let icon = icon.filter(|_| !matches!(mode, IconMode::Hide | IconMode::Inline))?;
    let theme = theme()?;
    let Some(slot) = &theme.icon_slot_sprite else { return Some(icon.tag(id(ROOT_ICON))) };
    let mut pad = [theme.icon_slot_inflation; 4];
    let file = Identifier::parse(&format!("{}:textures/gui/sprites/{}.png.mcmeta", slot.ns, slot.path)).ok()?;
    let meta = h.resource(PackType::ClientResources, &file);
    let meta = meta.and_then(|b| J::parse(std::str::from_utf8(&b).ok()?).ok());
    let scaling = meta.as_ref().and_then(|m| m.get("gui")).and_then(|g| g.get("scaling"));
    if let Some(s) = scaling.filter(|s| s.get("type").and_then(J::str) == Some("nine_slice")) {
        for (p, side) in pad.iter_mut().zip(["top", "right", "bottom", "left"]) {
            let b = s.get("border");
            *p += b.and_then(J::i32).or_else(|| b?.get(side)?.i32()).unwrap_or(0);
        }
    }
    let mut t = Tooltip::default();
    t.add(icon);
    Some(ui::boxed(t, Rc::new(BoxStyle::sprite(Some(slot.clone()), Some(pad), 0))).tag(id(ROOT_ICON)))
}

/// `shouldRequestData`: the data providers to ask, by id.
fn wanted(c: &Ctx<'_>) -> Vec<&'static str> {
    let mut out = Vec::new();
    let mut want = |on: bool, uid: &'static str| {
        if on {
            out.push(uid);
        }
    };
    let amount = if c.a.details { "detailed_amount" } else { "normal_amount" };
    let items = c.int(&format!("minecraft:item_storage.{amount}")) > 0;
    let detailed = |k: &str| c.a.details || !c.on(k);
    match &c.a.what {
        What::Empty => {}
        What::Block(b) => {
            let plain = !b.is_furnace();
            let is = |k: &str| b.prop(c.h, k).as_deref() == Some("true");
            let be = b.be.is_some();
            let storage = b.is_container()
                || b.is_be("ender_chest")
                || b.is_be("campfire")
                || b.is_be("chiseled_bookshelf")
                || b.path() == "composter";
            want(storage && plain && items, "minecraft:item_storage");
            let fluid = b.path().ends_with("cauldron");
            want(fluid && detailed("minecraft:fluid_storage.detailed"), "minecraft:fluid_storage");
            let named = b.is_container() || b.path().ends_with("_banner") || b.is_be("enchanting_table") || b.is_be("beacon");
            want(be && named, "jade:object_name");
            want(b.is_be("brewing_stand"), "minecraft:brewing_stand");
            want(b.is_be("beehive"), "minecraft:beehive");
            // A client does not know its permission level; the server looks at it.
            want(b.is_be("command_block"), "minecraft:command_block");
            want(b.is_be("hopper"), "minecraft:hopper_lock");
            want(b.is_be("jukebox") && is("has_record"), "minecraft:jukebox");
            want(b.is_be("lectern") && is("has_book"), "minecraft:lectern");
            want(b.is_be("comparator") || b.is_be("calibrated_sculk_sensor"), "minecraft:redstone");
            want(b.is_furnace(), "minecraft:furnace");
            want((b.is_be("chiseled_bookshelf") || b.is_be("shelf")) && !c.a.details, "minecraft:shelf");
            let state = b.prop(c.h, "trial_spawner_state");
            want(state.as_deref() == Some("cooldown"), "minecraft:mob_spawner.cooldown");
            want(be, "jade:loot_table");
            let pos = b.at.pos.map(f64::from);
            let near = c.h.client_session().client_level().and_then(|l| l.entities_in(c.h, pos, pos.map(|v| v + 1.0)));
            let shown = |e: &EntityRef| access::type_id(c.h, *e).ends_with("_display");
            want(near.unwrap_or_default().iter().any(shown), "$rep");
            // The odds are only known to the server here.
            want(c.on("jade:block_properties"), "$fire");
        }
        What::Entity(e) => {
            want(items, "minecraft:item_storage");
            want(detailed("minecraft:fluid_storage.detailed"), "minecraft:fluid_storage");
            want(e.is_ownable(), "minecraft:animal_owner");
            if e.is_living {
                for uid in [
                    "minecraft:potion_effects",
                    "minecraft:mob_growth",
                    "minecraft:mob_breeding",
                    "minecraft:next_entity_drop",
                    "minecraft:zombie_villager",
                    "minecraft:pet_armor",
                    "minecraft:entity_health",
                    "minecraft:waxed",
                ] {
                    want(true, uid);
                }
                want(e.is("villager"), "minecraft:villager_restock");
            }
            want(true, "jade:loot_table");
            // Always asked: the synced fields and the picked item come with the answer.
            want(true, "$nbt");
        }
    }
    out
}

/// `RequestBlockPacket` and `RequestEntityPacket`.
fn request(h: &dyn ClientHost, a: &Accessor, wanted: &[&str]) {
    let mut c = Compound::new();
    put(&mut c, "details", Tag::Byte(i8::from(a.details)));
    let mut list: Vec<Tag> = wanted.iter().map(|w| Tag::String((*w).into())).collect();
    if cfg().plugin.get(&id("minecraft:item_storage.sort")) {
        put(&mut c, "SortItems", Tag::Byte(1));
    }
    match &a.what {
        What::Block(b) => {
            put(&mut c, "pos", Tag::IntArray(b.at.pos.to_vec()));
            let face = b.at.hit.face;
            put(&mut c, "face", Tag::IntArray(face.to_vec()));
            put(&mut c, "point", Tag::List(b.at.hit.point.iter().map(|v| Tag::Double(v.to_bits())).collect()));
            put(&mut c, "providers", Tag::List(std::mem::take(&mut list)));
            net::to_server(h, net::REQUEST_BLOCK, c);
        }
        What::Entity(e) => {
            put(&mut c, "id", Tag::Int(e.entity.id() as i32));
            put(&mut c, "point", Tag::List(e.point.iter().map(|v| Tag::Double(v.to_bits())).collect()));
            put(&mut c, "providers", Tag::List(std::mem::take(&mut list)));
            net::to_server(h, net::REQUEST_ENTITY, c);
        }
        What::Empty => {}
    }
}

/// The themes of the config after it changed.
pub fn apply_theme() {
    state::edit(|s| THEMES.with_borrow_mut(|t| t.apply(s.current_mut())));
}
