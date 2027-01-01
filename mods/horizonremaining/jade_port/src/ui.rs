//! Jade's elements, `JadeLinearLayout`, `LayoutWithPadding`, `Tooltip` and
//! `BoxElementImpl` (sizes and positions; drawing is in `render.rs`).
use crate::config::{IconMode, Id};
use crate::theme::BoxStyle;
use crate::track::{PartValue, ProgressTrack, Track, tracker};
use mod_api::{ItemStack, Text};
use std::cell::RefCell;
use std::rc::Rc;

pub type Node = Rc<RefCell<Element>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Orientation {
    Horizontal,
    Vertical,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Start,
    Center,
    End,
    Stretch,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageType {
    Normal,
    Info,
    Title,
    Success,
    Warning,
    Danger,
    Failure,
}

impl MessageType {
    pub const ALL: [MessageType; 7] =
        [Self::Normal, Self::Info, Self::Title, Self::Success, Self::Warning, Self::Danger, Self::Failure];
    /// `BY_ID`: out of bounds is the first.
    pub fn by_id(id: i32) -> Self {
        usize::try_from(id).ok().and_then(|i| Self::ALL.get(i).copied()).unwrap_or(Self::Normal)
    }
}

/// `LayoutSettings`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Settings {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub align_x: f32,
    pub align_y: f32,
}

pub type SettingsFn = Rc<dyn Fn(Settings) -> Settings>;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn intersects(&self, o: &Rect) -> bool {
        self.x < o.x + o.w && self.x + self.w > o.x && self.y < o.y + o.h && self.y + self.h > o.y
    }
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x <= self.x + self.w && y >= self.y && y <= self.y + self.h
    }
}

/// `BoxProgress`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoxProgress {
    pub progress: f32,
    pub ty: MessageType,
    pub color: Option<u32>,
    pub alpha: f32,
}

/// `ProgressStyle`; `vertical` is `ScreenDirection.UP`, otherwise `RIGHT`.
#[derive(Clone, Debug)]
pub struct ProgressStyle {
    pub fit_x: bool,
    pub fit_y: bool,
    pub vertical: bool,
    pub foreground: Option<Id>,
    pub can_decrease: bool,
}

impl Default for ProgressStyle {
    fn default() -> Self {
        ProgressStyle { fit_x: true, fit_y: true, vertical: false, foreground: None, can_decrease: false }
    }
}

/// `ProgressView.Part`.
#[derive(Clone)]
pub struct Part {
    pub value: PartValue,
    pub overlay: Option<Node>,
    pub message: Option<MessageType>,
    pub color: Option<u32>,
}

impl Part {
    pub fn of(progress: f32) -> Part {
        Part {
            value: PartValue { id: 0, progress: progress.clamp(0.0, 1.0), toward: None },
            overlay: None,
            message: Some(MessageType::Info),
            color: None,
        }
    }
    pub fn overlay(progress: f32, overlay: Node) -> Part {
        Part { overlay: Some(overlay), message: None, ..Part::of(progress) }
    }
}

/// `ProgressView`.
#[derive(Clone)]
pub struct ProgressView {
    pub parts: Vec<Part>,
    pub style: ProgressStyle,
    pub box_style: Rc<BoxStyle>,
    pub text: Option<Text>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeartType {
    Normal,
    Poisoned,
    Withered,
    Absorbing,
    Frozen,
}

/// `JadeFluidObject`.
#[derive(Clone, Debug, PartialEq)]
pub struct Fluid {
    pub id: String,
    pub amount: i64,
    pub components: Option<mod_api::Tag>,
}

pub type Click = Rc<dyn Fn(&Node) -> bool>;

pub enum Kind {
    Text { text: Text, scale: f32, alpha: f32, text_width: i32 },
    Item { stack: Option<ItemStack>, scale: f32, text: Option<String> },
    Fluid { fluid: Fluid, floating: Option<Rect> },
    Spacer { wrapped: Option<Node>, dx: i32, dy: i32, click: Option<Click> },
    Sprite { sprite: Id, tiled: Option<Orientation>, ow: i32, oh: i32, color: u32, floating: Option<Rect> },
    Progress { view: ProgressView, track: Option<u64> },
    Compound { large: Node, small: Node },
    Line { color: u32 },
    Health(Health),
    Armor(Armor),
    Box(Box<BoxElement>),
    Linear(Linear),
    Padded { wrapped: Node, pad: [i32; 4] },
}

pub struct Health {
    pub heart: HeartType,
    pub max: f32,
    pub health: f32,
    pub absorption: f32,
    pub text: Option<String>,
    pub per_line: i32,
    pub lines: i32,
    pub icons: i32,
    pub track: Option<u64>,
}

pub struct Armor {
    pub armor: f32,
    pub text: Option<String>,
    pub per_line: i32,
    pub lines: i32,
    pub icons: i32,
}

#[derive(Clone)]
pub enum Narration {
    /// `CommonComponents.EMPTY`: ask the element.
    Ask,
    None,
    Text(Text),
}

pub struct Element {
    pub tag: Option<Id>,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub narration: Narration,
    pub settings: Option<SettingsFn>,
    pub align_self: Option<Align>,
    /// `Some` for a `ResizeableLayout`.
    pub flex_grow: Option<i32>,
    pub kind: Kind,
}

pub struct Child {
    node: Node,
    set: Settings,
    head: i32,
    tail: i32,
    flex: i32,
    align: Option<Align>,
}

pub struct Linear {
    orientation: Orientation,
    align: Align,
    children: Vec<Child>,
    spacing: i32,
    min: (i32, i32),
    arranged: bool,
}

pub fn node(width: i32, height: i32, flex_grow: Option<i32>, kind: Kind) -> Node {
    Rc::new(RefCell::new(Element {
        tag: None,
        x: 0,
        y: 0,
        width,
        height,
        narration: Narration::Ask,
        settings: None,
        align_self: None,
        flex_grow,
        kind,
    }))
}

/// The builder calls on `Element`.
pub trait NodeExt: Sized {
    fn tag(self, tag: Id) -> Self;
    fn silent(self) -> Self;
    fn narrate(self, text: Text) -> Self;
    fn align_self(self, align: Align) -> Self;
    fn settings(self, f: impl Fn(Settings) -> Settings + 'static) -> Self;
    fn offset(self, x: i32, y: i32) -> Node;
    fn size(self, width: i32, height: i32) -> Node;
    fn on_click(self, f: impl Fn(&Node) -> bool + 'static) -> Node;
    fn flex_grow(self, grow: i32) -> Self;
}

impl NodeExt for Node {
    fn tag(self, tag: Id) -> Self {
        self.borrow_mut().tag = Some(tag);
        self
    }
    /// `narration("")`.
    fn silent(self) -> Self {
        self.borrow_mut().narration = Narration::None;
        self
    }
    fn narrate(self, text: Text) -> Self {
        self.borrow_mut().narration = Narration::Text(text);
        self
    }
    fn align_self(self, align: Align) -> Self {
        self.borrow_mut().align_self = Some(align);
        self
    }
    fn settings(self, f: impl Fn(Settings) -> Settings + 'static) -> Self {
        self.borrow_mut().settings = Some(Rc::new(f));
        self
    }
    /// On a spacer this moves what it holds, as `SpacerElement.offset` does.
    fn offset(self, x: i32, y: i32) -> Node {
        if let Kind::Spacer { dx, dy, wrapped, .. } = &mut self.borrow_mut().kind {
            (*dx, *dy) = (x, y);
            if let Some(w) = wrapped.as_ref().filter(|_| x != 0 || y != 0) {
                set_x(w, x + x);
                set_y(w, y + y);
            }
            return self.clone();
        }
        let (w, h) = (width(&self), height(&self));
        wrap(self, w, h).offset(x, y)
    }
    fn size(self, width: i32, height: i32) -> Node {
        wrap(self, width, height)
    }
    fn on_click(self, f: impl Fn(&Node) -> bool + 'static) -> Node {
        let out = match self.borrow().kind {
            Kind::Spacer { .. } => self.clone(),
            _ => wrap(self.clone(), self.borrow().width, self.borrow().height),
        };
        if let Kind::Spacer { click, .. } = &mut out.borrow_mut().kind {
            *click = Some(Rc::new(f));
        }
        out
    }
    fn flex_grow(self, grow: i32) -> Self {
        self.borrow_mut().flex_grow = Some(grow.max(0));
        self
    }
}

/// `SpacerElement.wrapped`.
fn wrap(inner: Node, width: i32, height: i32) -> Node {
    let (narration, tag) = (crate::render::cached_narration(&inner), inner.borrow().tag.clone());
    let out = node(width, height, Some(0), Kind::Spacer { wrapped: Some(inner), dx: 0, dy: 0, click: None });
    out.borrow_mut().narration = narration.map_or(Narration::None, Narration::Text);
    out.borrow_mut().tag = tag;
    out
}

pub fn spacer(width: i32, height: i32) -> Node {
    node(width, height, Some(0), Kind::Spacer { wrapped: None, dx: 0, dy: 0, click: None })
}

pub fn sprite(sprite: Id, width: i32, height: i32) -> Node {
    let kind = Kind::Sprite { sprite, tiled: None, ow: width, oh: height, color: u32::MAX, floating: None };
    node(width, height, Some(0), kind)
}

pub fn fluid(fluid: Fluid) -> Node {
    node(16, 16, Some(0), Kind::Fluid { fluid, floating: None })
}

pub fn item(stack: Option<ItemStack>, scale: f32, text: Option<String>) -> Node {
    let size = (18.0 * scale).floor() as i32;
    node(size, size, None, Kind::Item { stack, scale: if scale == 0.0 { 1.0 } else { scale }, text })
}

/// `smallItem`: half size, in a line of text.
pub fn small_item(stack: Option<ItemStack>) -> Node {
    item(stack, 0.5, Some(String::new())).size(10, 8).offset(0, -1).silent()
}

pub fn compound(large: Node, small: Node) -> Node {
    let (w, h) = (width(&large), height(&large));
    node(w, h, None, Kind::Compound { large, small })
}

pub fn progress_sized(view: ProgressView, width: i32, height: i32) -> Node {
    node(width, height, Some(0), Kind::Progress { view, track: None })
}

/// `new ProgressElement(view)`; `text_width` is the width of `view.text`.
pub fn progress(view: ProgressView, text_width: Option<i32>) -> Node {
    let (w, h) = text_width.map_or((100, 8), |w| (100.max(w + 10), 14));
    let s = &view.style;
    let (grow, stretch) = if s.vertical { (s.fit_y, s.fit_x) } else { (s.fit_x, s.fit_y) };
    let out = progress_sized(view, w, h).flex_grow(grow as i32);
    if stretch { out.align_self(Align::Stretch) } else { out }
}

/// The furnace arrow.
pub fn progress_arrow(progress: f32) -> Node {
    let jade = |p: &str| Id { ns: "jade".into(), path: p.into() };
    let view = ProgressView {
        parts: vec![Part::overlay(progress, sprite(jade("progress"), 22, 16))],
        style: ProgressStyle { fit_x: false, fit_y: false, ..Default::default() },
        box_style: Rc::new(BoxStyle::sprite(Some(jade("progress_base")), None, 0)),
        text: None,
    };
    progress_sized(view, 22, 16)
}

// ---- positions and sizes -------------------------------------------------

pub fn x(n: &Node) -> i32 {
    if let Kind::Padded { wrapped, pad } = &n.borrow().kind {
        return x(wrapped) - pad[3];
    }
    n.borrow().x
}

pub fn y(n: &Node) -> i32 {
    if let Kind::Padded { wrapped, pad } = &n.borrow().kind {
        return y(wrapped) - pad[0];
    }
    n.borrow().y
}

pub fn width(n: &Node) -> i32 {
    if let Kind::Padded { wrapped, pad } = &n.borrow().kind {
        return width(wrapped) + pad[3] + pad[1];
    }
    arrange_if_needed(n);
    n.borrow().width
}

pub fn height(n: &Node) -> i32 {
    if let Kind::Padded { wrapped, pad } = &n.borrow().kind {
        return height(wrapped) + pad[0] + pad[2];
    }
    arrange_if_needed(n);
    n.borrow().height
}

fn arrange_if_needed(n: &Node) {
    if matches!(&n.borrow().kind, Kind::Linear(l) if !l.arranged) {
        arrange(n);
    }
}

/// The nodes that follow `n` when it moves along one axis, with their new place.
fn followers(n: &Node, to: i32, horizontal: bool) -> Vec<(Node, i32)> {
    let e = n.borrow();
    let at = |c: &Node| if horizontal { x(c) } else { y(c) };
    match &e.kind {
        Kind::Spacer { wrapped: Some(w), dx, dy, .. } => {
            vec![(w.clone(), to + if horizontal { *dx } else { *dy })]
        }
        Kind::Compound { large, small } => {
            let shift = if horizontal { width(large) - width(small) } else { height(large) - height(small) };
            vec![(large.clone(), to), (small.clone(), to + shift)]
        }
        Kind::Box(b) => b.layout.iter().map(|l| (l.clone(), to)).collect(),
        Kind::Padded { wrapped, pad } => vec![(wrapped.clone(), to + pad[if horizontal { 3 } else { 0 }])],
        Kind::Linear(l) => {
            let from = if horizontal { e.x } else { e.y };
            l.children.iter().map(|c| (c.node.clone(), at(&c.node) + to - from)).collect()
        }
        _ => Vec::new(),
    }
}

pub fn set_x(n: &Node, to: i32) {
    for (c, at) in followers(n, to, true) {
        set_x(&c, at);
    }
    n.borrow_mut().x = to;
}

pub fn set_y(n: &Node, to: i32) {
    for (c, at) in followers(n, to, false) {
        set_y(&c, at);
    }
    n.borrow_mut().y = to;
}

/// `ResizeableLayout.setFreeSpace`.
pub fn set_free_space(n: &Node, w: i32, h: i32) {
    let padded = match &n.borrow().kind {
        Kind::Padded { wrapped, pad } => Some((wrapped.clone(), *pad)),
        Kind::Box(b) => b.layout.clone().map(|l| (l, [0; 4])),
        _ => None,
    };
    if let Some((inner, pad)) = padded {
        set_free_space(&inner, w - pad[3] - pad[1], h - pad[0] - pad[2]);
        if matches!(n.borrow().kind, Kind::Box(_)) {
            let size = (width(&inner), height(&inner));
            let mut e = n.borrow_mut();
            (e.width, e.height) = size;
        } else {
            // `setPosition(wrapped.getX(), wrapped.getY())` adds the padding once more.
            let at = (x(&inner), y(&inner));
            set_x(n, at.0);
            set_y(n, at.1);
        }
        return;
    }
    let old = {
        let mut e = n.borrow_mut();
        let size = (e.width, e.height);
        match &mut e.kind {
            Kind::Linear(l) => {
                if size.0 >= w && size.1 >= h {
                    return;
                }
                let old = l.min;
                l.min = (old.0.max(w), old.1.max(h));
                l.arranged = false;
                Some(old)
            }
            Kind::Line { .. } => {
                e.width = w;
                None
            }
            _ => {
                (e.width, e.height) = (w, h);
                None
            }
        }
    };
    if let Some(old) = old {
        arrange(n);
        if let Kind::Linear(l) = &mut n.borrow_mut().kind {
            l.min = old;
        }
    }
}

// ---- JadeLinearLayout ------------------------------------------------------

pub fn linear(orientation: Orientation, align: Align, spacing: i32) -> Node {
    let l = Linear { orientation, align, children: Vec::new(), spacing, min: (0, 0), arranged: false };
    node(0, 0, Some(0), Kind::Linear(l))
}

pub fn set_min(n: &Node, w: i32, h: i32) {
    if let Kind::Linear(l) = &mut n.borrow_mut().kind {
        l.min = (w, h);
        l.arranged = false;
    }
}

/// `addChild` with the element's own settings; `margins` replaces the spacing.
pub fn add_child(n: &Node, child: Node, set: Option<Settings>, margins: Option<(i32, i32)>) {
    let (own, align, flex) = {
        let c = child.borrow();
        let own = set.unwrap_or_else(|| c.settings.as_ref().map_or_else(Settings::default, |f| f(Settings::default())));
        (own, c.align_self, c.flex_grow.unwrap_or(0))
    };
    if let Kind::Linear(l) = &mut n.borrow_mut().kind {
        let (head, tail) = margins.unwrap_or((l.spacing, l.spacing));
        l.children.push(Child { node: child, set: own, head, tail, flex, align });
        l.arranged = false;
    }
}

struct Plan {
    node: Node,
    set: Settings,
    flex: i32,
    align: Align,
}

impl Plan {
    fn width(&self) -> i32 {
        width(&self.node) + self.set.left + self.set.right
    }
    fn height(&self) -> i32 {
        height(&self.node) + self.set.top + self.set.bottom
    }
    fn axis(&self, o: Orientation) -> i32 {
        if o == Orientation::Horizontal { self.width() } else { self.height() }
    }
    fn cross(&self, o: Orientation) -> i32 {
        if o == Orientation::Horizontal { self.height() } else { self.width() }
    }
    /// `AbstractChildWrapper.setX/setY` with the child's own size as the room.
    fn place(&self, o: Orientation, axis: i32, cross: i32) {
        let (px, py) = if o == Orientation::Horizontal { (axis, cross) } else { (cross, axis) };
        let lerp = |t: f32, a: i32, b: i32| (a as f32 + t * (b - a) as f32) as i32;
        let s = &self.set;
        let room = self.width() - width(&self.node) - s.right;
        set_x(&self.node, lerp(s.align_x, s.left, room) + px);
        let room = self.height() - height(&self.node) - s.bottom;
        set_y(&self.node, lerp(s.align_y, s.top, room) + py);
    }
    fn free(&self, o: Orientation, axis: i32, cross: i32) {
        // Java throws for an element that cannot be resized; it keeps its size here.
        if self.node.borrow().flex_grow.is_some() {
            let (w, h) = if o == Orientation::Horizontal { (axis, cross) } else { (cross, axis) };
            set_free_space(&self.node, w, h);
        }
    }
}

fn margin(a: i32, b: i32) -> i32 {
    if a >= 0 && b >= 0 {
        a.max(b)
    } else if a < 0 && b < 0 {
        a.min(b)
    } else {
        a + b
    }
}

/// `Layout.arrangeElements`.
pub fn arrange(n: &Node) {
    let inner = match &n.borrow().kind {
        Kind::Padded { wrapped, .. } => Some(wrapped.clone()),
        _ => None,
    };
    if let Some(inner) = inner {
        if matches!(inner.borrow().kind, Kind::Linear(_)) {
            arrange(&inner);
            let at = (x(&inner), y(&inner));
            set_x(n, at.0);
            set_y(n, at.1);
        }
        return;
    }
    let (o, min, at, plans, margins) = {
        let mut e = n.borrow_mut();
        let at = (e.x, e.y);
        let Kind::Linear(l) = &mut e.kind else { return };
        if l.arranged {
            return;
        }
        // One child leaves the layout "not arranged" in Java: every size query arranges again.
        l.arranged = l.children.len() != 1;
        let margins: Vec<i32> = l.children.windows(2).map(|w| margin(w[0].tail, w[1].head)).collect();
        let plans: Vec<Plan> = l
            .children
            .iter()
            .map(|c| Plan { node: c.node.clone(), set: c.set, flex: c.flex, align: c.align.unwrap_or(l.align) })
            .collect();
        (l.orientation, l.min, at, plans, margins)
    };
    if plans.is_empty() {
        let mut e = n.borrow_mut();
        (e.width, e.height) = (0, 0);
        return;
    }
    for p in &plans {
        if matches!(p.node.borrow().kind, Kind::Linear(_) | Kind::Padded { .. }) {
            arrange(&p.node);
        }
    }
    let horizontal = o == Orientation::Horizontal;
    let natural = plans.iter().map(|p| p.axis(o)).sum::<i32>() + margins.iter().sum::<i32>();
    let (min_axis, min_cross) = if horizontal { min } else { (min.1, min.0) };
    let cross = plans.iter().map(|p| p.cross(o)).max().unwrap_or(0).max(min_cross);
    let axis = natural.max(min_axis);
    resolve_flex(&plans, o, axis - natural, cross);
    let (mut pos, cross_pos) = if horizontal { at } else { (at.1, at.0) };
    for (i, p) in plans.iter().enumerate() {
        let len = p.axis(o);
        if i > 0 {
            pos += margins[i - 1];
        }
        let own = p.cross(o);
        let mut c = cross_pos;
        match p.align {
            Align::Start => {}
            Align::Center => c += (cross - own) / 2,
            Align::End => c += cross - own,
            Align::Stretch => p.free(o, len, cross),
        }
        p.place(o, pos, c);
        pos += len;
    }
    let mut e = n.borrow_mut();
    (e.width, e.height) = if horizontal { (axis, cross) } else { (cross, axis) };
}

/// `resolveFlexGrow`.
fn resolve_flex(plans: &[Plan], o: Orientation, mut extra: i32, cross: i32) {
    let mut sum: i32 = plans.iter().map(|p| p.flex).sum();
    if sum == 0 || extra <= 0 {
        return;
    }
    let grow: Vec<&Plan> = plans.iter().filter(|p| p.flex > 0).collect();
    if let [only] = grow[..] {
        only.free(o, only.axis(o) + extra, cross);
        return;
    }
    let mut full = vec![false; grow.len()];
    let mut changed = true;
    while changed && full.contains(&false) && extra > 0 {
        changed = false;
        let mut virtual_sum = sum;
        for (i, p) in grow.iter().enumerate() {
            if full[i] {
                continue;
            }
            let share = extra * p.flex / virtual_sum;
            if share <= 0 {
                continue;
            }
            let before = p.axis(o);
            p.free(o, before + share, cross);
            let now = p.axis(o);
            changed |= before != now;
            if before + share > now {
                full[i] = true;
                sum -= p.flex;
                if sum <= 0 {
                    return;
                }
            }
            extra -= share;
            virtual_sum -= p.flex;
            if virtual_sum <= 0 {
                break;
            }
        }
    }
}

// ---- Tooltip ---------------------------------------------------------------

pub struct Line {
    pub elements: Vec<Node>,
    pub top: i32,
    pub bottom: i32,
    pub settings: Option<SettingsFn>,
}

impl Default for Line {
    fn default() -> Self {
        Line { elements: Vec::new(), top: 0, bottom: 2, settings: None }
    }
}

thread_local! {
    /// `JadeUIInternal.contextUid`: the provider whose elements are being added.
    static CONTEXT: RefCell<Option<Id>> = const { RefCell::new(None) };
}

pub fn context_uid() -> Option<Id> {
    CONTEXT.with_borrow(Clone::clone)
}
pub fn set_context_uid(uid: Option<Id>) {
    CONTEXT.set(uid);
}

#[derive(Default)]
pub struct Tooltip {
    pub lines: Vec<Line>,
    pub sneaky_details: bool,
    pub icon: Option<Node>,
    pub dirty: bool,
}

impl Tooltip {
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }
    pub fn clear(&mut self) {
        self.lines.clear();
        self.dirty = true;
    }
    /// `append(index, element)`.
    pub fn append_at(&mut self, index: usize, element: Node) {
        if element.borrow().tag.is_none() {
            element.borrow_mut().tag = CONTEXT.with_borrow(Clone::clone);
        }
        if index >= self.lines.len() {
            self.lines.push(Line::default());
        }
        let at = index.min(self.lines.len() - 1);
        self.lines[at].elements.push(element);
        self.dirty = true;
    }
    pub fn append(&mut self, element: Node) {
        self.append_at(self.lines.len().saturating_sub(1), element);
    }
    pub fn add_at(&mut self, index: usize, element: Node) {
        self.lines.insert(index, Line::default());
        self.append_at(index, element);
    }
    pub fn add(&mut self, element: Node) {
        self.add_at(self.lines.len(), element);
    }
    /// `add(List<Element>)`: one line.
    pub fn add_line_at(&mut self, index: usize, elements: Vec<Node>) {
        for (i, e) in elements.into_iter().enumerate() {
            if i == 0 { self.add_at(index, e) } else { self.append_at(index, e) }
        }
    }
    pub fn add_line(&mut self, elements: Vec<Node>) {
        self.add_line_at(self.lines.len(), elements);
    }
    pub fn get(&self, tag: &Id) -> Vec<Node> {
        let all = self.lines.iter().flat_map(|l| &l.elements);
        all.filter(|e| e.borrow().tag.as_ref() == Some(tag)).cloned().collect()
    }
    pub fn remove(&mut self, tag: &Id) -> bool {
        !self.remove_internal(tag, true).is_empty()
    }
    fn remove_internal(&mut self, tag: &Id, first_line_too: bool) -> Vec<Vec<Node>> {
        let mut out: Vec<Vec<Node>> = Vec::new();
        self.lines.retain_mut(|line| {
            let (gone, kept): (Vec<Node>, Vec<Node>) =
                std::mem::take(&mut line.elements).into_iter().partition(|e| e.borrow().tag.as_ref() == Some(tag));
            line.elements = kept;
            if gone.is_empty() {
                return true;
            }
            let drop_line = line.elements.is_empty() && (!out.is_empty() || first_line_too);
            out.push(gone);
            !drop_line
        });
        self.dirty = !out.is_empty();
        out
    }
    /// `replace(tag, operator)`.
    pub fn replace(&mut self, tag: &Id, f: impl FnOnce(Vec<Vec<Node>>) -> Vec<Vec<Node>>) -> bool {
        let first = self.lines.iter().enumerate().find_map(|(y, l)| {
            l.elements.iter().position(|e| e.borrow().tag.as_ref() == Some(tag)).map(|x| (x, y))
        });
        let Some((x, y)) = first else { return false };
        let elements = f(self.remove_internal(tag, false));
        for e in elements.iter().flatten() {
            e.borrow_mut().tag.get_or_insert_with(|| tag.clone());
        }
        for (i, list) in elements.into_iter().enumerate() {
            if i == 0 {
                self.lines[y].elements.splice(x..x, list);
            } else {
                self.add_line_at(y + i, list);
            }
        }
        self.dirty = true;
        true
    }
    /// `setLineMargin`; a negative index counts from the end.
    pub fn set_line_margin(&mut self, index: i32, top: bool, margin: i32) {
        let at = if index < 0 { index + self.lines.len() as i32 } else { index };
        if let Some(line) = usize::try_from(at).ok().and_then(|i| self.lines.get_mut(i)) {
            if top { line.top = margin } else { line.bottom = margin }
            self.dirty = true;
        }
    }
}

// ---- BoxElementImpl --------------------------------------------------------

pub type ProgressProvider = Rc<dyn Fn(f32) -> Option<BoxProgress>>;

pub struct BoxElement {
    pub layout: Option<Node>,
    pub tooltip: Tooltip,
    pub style: Rc<BoxStyle>,
    pub icon: Option<Node>,
    /// Lowest priority first; `i32::MAX` is the static one.
    pub providers: Vec<(i32, ProgressProvider)>,
    pub pending: Option<BoxProgress>,
    pub fade: Option<BoxProgress>,
    pub fade_alpha: f32,
    pub fade_track: Option<u64>,
}

impl BoxElement {
    pub fn add_progress_provider(&mut self, priority: i32, provider: ProgressProvider) {
        self.providers.push((priority, provider));
        self.providers.sort_by_key(|p| p.0);
    }
    pub fn clear_box_progress(&mut self) {
        self.providers.retain(|p| p.0 != i32::MAX);
    }
    pub fn set_box_progress(&mut self, ty: MessageType, progress: f32) {
        self.clear_box_progress();
        let value = BoxProgress { progress, ty, color: None, alpha: 1.0 };
        self.add_progress_provider(i32::MAX, Rc::new(move |_| Some(value)));
    }
}

pub fn boxed(tooltip: Tooltip, style: Rc<BoxStyle>) -> Node {
    let icon = tooltip.icon.clone();
    let b = BoxElement {
        layout: None,
        tooltip,
        style,
        icon,
        providers: Vec::new(),
        pending: None,
        fade: None,
        fade_alpha: 0.0,
        fade_track: None,
    };
    let n = node(0, 0, Some(0), Kind::Box(Box::new(b)));
    update_size(&n);
    n
}

/// `ResizeableElement.updateSize`.
pub fn update_size(n: &Node) {
    let mut e = n.borrow_mut();
    let (tag, natural) = (e.tag.clone(), e.width);
    if let Kind::Progress { view, track } = &mut e.kind {
        *track = None;
        if let Some(tag) = tag {
            let values: Vec<PartValue> = view.parts.iter().map(|p| p.value).collect();
            let new = Track::Progress(ProgressTrack::new(&values, view.style.can_decrease, natural));
            let (key, w) = tracker(|t| {
                let key = t.get_or_create(&tag, new);
                let Some(Track::Progress(p)) = t.get(key) else { return (key, natural) };
                p.set_expected_width(natural);
                (key, p.width())
            });
            *track = Some(key);
            e.width = w;
        }
        return;
    }
    let Kind::Box(b) = &mut e.kind else { return };
    let column = linear(Orientation::Vertical, Align::Stretch, 0);
    for line in &b.tooltip.lines {
        let row = linear(Orientation::Horizontal, Align::Start, 0);
        for el in &line.elements {
            update_size(el);
            add_child(&row, el.clone(), None, None);
        }
        let set = line.settings.as_ref().map_or_else(Settings::default, |f| f(Settings::default()));
        add_child(&column, row, Some(set), Some((line.top, line.bottom)));
    }
    b.tooltip.dirty = false;
    let mut root = column;
    if let Some(icon) = &b.icon {
        let mode = crate::state::cfg().overlay.icon_mode;
        let center = mode == IconMode::Centered || (mode == IconMode::Top && height(icon) > height(&root));
        let row = linear(Orientation::Horizontal, if center { Align::Center } else { Align::Start }, 3);
        // `addChild(element)` takes the settings but neither `alignSelf` nor `flexGrow`.
        let set = icon.borrow().settings.as_ref().map_or_else(Settings::default, |f| f(Settings::default()));
        add_plain(&row, icon.clone(), set);
        add_plain(&row, root, Settings::default());
        root = row;
    }
    let layout = node(0, 0, Some(0), Kind::Padded { wrapped: root, pad: b.style.padding });
    arrange(&layout);
    let size = (width(&layout), height(&layout));
    b.layout = Some(layout);
    (e.width, e.height) = size;
}

fn add_plain(n: &Node, child: Node, set: Settings) {
    if let Kind::Linear(l) = &mut n.borrow_mut().kind {
        l.children.push(Child { node: child, set, head: l.spacing, tail: l.spacing, flex: 0, align: None });
        l.arranged = false;
    }
}

/// `visitChildrenRecursive`: every node below `n`, a box without its content.
pub fn visit(n: &Node, f: &mut dyn FnMut(&Node)) {
    f(n);
    let children: Vec<Node> = match &n.borrow().kind {
        Kind::Linear(l) => l.children.iter().map(|c| c.node.clone()).collect(),
        // `LayoutWithPadding.visitChildren` passes the wrapped layout's children on.
        Kind::Padded { wrapped, .. } => match &wrapped.borrow().kind {
            Kind::Linear(l) => l.children.iter().map(|c| c.node.clone()).collect(),
            _ => vec![wrapped.clone()],
        },
        _ => Vec::new(),
    };
    for c in &children {
        visit(c, f);
    }
}

/// `BoxElementImpl.renderables`.
pub fn renderables(layout: &Node) -> Vec<Node> {
    let mut out = Vec::new();
    visit(layout, &mut |n| {
        if !matches!(n.borrow().kind, Kind::Linear(_) | Kind::Padded { .. }) {
            out.push(n.clone());
        }
    });
    out
}

// ---- the text shortcuts of ITooltip ----------------------------------------

impl Tooltip {
    /// `add(Component)`.
    pub fn add_text(&mut self, text: Text) {
        self.add(crate::render::text(text));
    }
    /// `append(Component)`.
    pub fn append_text(&mut self, text: Text) {
        self.append(crate::render::text(text));
    }
    /// `add(Component, Identifier)`.
    pub fn add_tagged(&mut self, text: Text, tag: Id) {
        self.add(crate::render::text(text).tag(tag));
    }
    /// `replace(Identifier, Component)`.
    pub fn replace_text(&mut self, tag: &Id, text: Text) {
        self.replace(tag, |_| vec![vec![crate::render::text(text)]]);
    }
    /// `getString(Identifier)`: the first text element with this tag.
    pub fn string(&self, tag: &Id) -> String {
        let text = self.get(tag).iter().find_map(|n| match &n.borrow().kind {
            Kind::Text { text, .. } => Some(text.clone()),
            _ => None,
        });
        text.map(|t| crate::cx::string(&t)).unwrap_or_default()
    }
}
