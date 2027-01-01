//! The widgets of a screen and what `ContainerEventHandler` does with input for them.
use super::edit::EditBox;
use super::gfx::{Cx, Dim, Gfx, KeyEvent, LINE_HEIGHT, MouseEvent};
use crate::text::string;
use crate::util::{lit, tr, tr_with};
use mod_api::*;

pub const WHITE: u32 = 0xFFFF_FFFF;
const INACTIVE: u32 = 0xFFA0_A0A0;
/// `HoldToConfirmActionController.Widget`.
const PROGRESS_COLOUR: u32 = 0x40FF_0000;
const REGRESSION: f32 = 2.0;
const PROGRESS_TICKS: f32 = 5.0;

/// `GuiUtil.twoSprite`.
fn two(path: &str, highlighted: bool) -> String {
    format!("chesttracker:widgets/{path}{}", if highlighted { "_highlighted" } else { "" })
}

#[derive(Clone, Copy, PartialEq)]
pub enum Held {
    Mouse,
    Key(char),
}

pub enum Kind {
    /// `TextWidget`: the last one is where the text goes in its width, 0 to 1.
    Text(Text, u32, f32),
    /// `MultiLineTextWidget`.
    Lines(Vec<Text>),
    /// `StringWidget`, centred.
    Label(Text),
    /// `SimpleItemWidget`.
    Preview(ItemStack),
    Button(Text),
    /// `ImageButton` and `ChangeableImageButton` with a `twoSprite`.
    Image(String),
    /// `CycleButton`; without a name it shows the value alone.
    Cycle { name: Option<Text>, at: usize, values: Vec<(Text, Option<Text>)> },
    /// `SteppedSlider`.
    Slider { value: f64, labels: Vec<Text> },
    Edit(Box<EditBox>),
    /// `ItemButton`.
    Item { stack: ItemStack, background: bool, highlighted: bool },
    /// `HoldToConfirmButton`.
    Hold { text: Text, time: f32, progress: f32, ticks: i32, held: Vec<Held> },
    /// `DragHandleWidget`: where its line starts, how wide it is, and a row's height.
    Drag { start: [i32; 2], width: i32, row: i32, max: i32, target: Option<i32> },
    /// `StringSelectorWidget`.
    Selector { options: Vec<(String, Text)>, highlight: Option<String> },
    /// `ResizeWidget`.
    Resize { corner: [i32; 2], step: i32, now: [i32; 2], min: [i32; 2], max: [i32; 2], target: Option<[i32; 2]>, moved: [f64; 2] },
    /// `VerticalScrollWidget`.
    Scroll { progress: f32, scrolling: bool, disabled: bool },
    /// Drawn and clicked by its screen.
    Own,
}

/// What a widget tells its screen.
#[derive(Debug)]
pub enum Ev {
    Press,
    /// The new index of a `CycleButton` or a slider.
    Value(usize),
    Text(String),
    /// The edit box lost its focus.
    Left,
    Chosen(String),
    Dropped(i32),
    Resized([i32; 2]),
    Scrolled(f32),
    /// A click on an [`Kind::Own`] widget.
    Click([f64; 2]),
}

pub struct Widget<A> {
    pub id: A,
    pub dim: Dim,
    pub kind: Kind,
    pub tooltip: Option<Text>,
    pub visible: bool,
    pub active: bool,
}

/// `CommonComponents.optionNameValue`.
fn name_value(name: &Text, value: &Text) -> Text {
    tr_with("options.generic_value", [name.clone(), value.clone()])
}

pub fn slider_index(value: f64, options: usize) -> usize {
    ((value * (options - 1) as f64 + 0.5).floor() as usize).min(options - 1)
}

impl<A> Widget<A> {
    fn message(&self) -> Option<Text> {
        Some(match &self.kind {
            Kind::Button(t) | Kind::Hold { text: t, .. } => t.clone(),
            Kind::Cycle { name, at, values } => match name {
                Some(n) => name_value(n, &values[*at].0),
                None => values[*at].0.clone(),
            },
            Kind::Slider { value, labels } => labels[slider_index(*value, labels.len())].clone(),
            _ => return None,
        })
    }

    /// `Renderable` only: no input and no focus.
    fn passive(&self) -> bool {
        matches!(self.kind, Kind::Text(..) | Kind::Lines(_) | Kind::Label(_) | Kind::Preview(_))
    }

    fn hit(&self, x: f64, y: f64) -> bool {
        self.visible && !self.passive() && self.dim.contains(x, y)
    }

    fn tip(&self) -> Option<Text> {
        match &self.kind {
            Kind::Cycle { at, values, .. } => values[*at].1.clone(),
            _ => self.tooltip.clone(),
        }
    }

    fn render(&mut self, g: &mut Gfx, focused: bool) {
        if !self.visible {
            return;
        }
        let d = self.dim;
        let hovered = g.mouse_over(d);
        let lit_up = hovered || focused;
        let message = self.message();
        let button = |g: &mut Gfx, active: bool| {
            let sprite = match (active, lit_up) {
                (false, _) => "widget/button_disabled",
                (true, true) => "widget/button_highlighted",
                (true, false) => "widget/button",
            };
            g.blit_sprite(sprite, d.x, d.y, d.width, d.height);
        };
        let label = |g: &mut Gfx, active: bool| {
            if let Some(m) = &message {
                let color = if active { WHITE } else { INACTIVE };
                g.scrolling_text(m, d.x + 2, d.x_limit() - 2, d.y, d.y_limit(), color);
            }
        };
        if hovered && !self.passive() && !matches!(self.kind, Kind::Own | Kind::Selector { .. } | Kind::Edit(_)) {
            g.control_cursor(self.active, CursorShape::PointingHand);
        }
        match &mut self.kind {
            Kind::Own => {}
            Kind::Text(text, colour, align) => {
                let x = d.x + (*align * (d.width - g.cx.width(text)) as f32) as i32;
                g.text_shadow(text, x, d.y, *colour | 0xFF00_0000, false);
            }
            Kind::Lines(lines) => {
                for (i, l) in lines.iter().enumerate() {
                    g.text(l, d.x, d.y + i as i32 * LINE_HEIGHT, WHITE);
                }
            }
            Kind::Label(text) => g.scrolling_text(text, d.x, d.x_limit(), d.y, d.y_limit(), WHITE),
            Kind::Preview(stack) => g.item(stack, d.x, d.y, d.width * 16 / 18),
            Kind::Button(_) | Kind::Cycle { .. } => {
                button(g, self.active);
                label(g, self.active);
            }
            Kind::Image(sprite) => g.blit_sprite(&two(sprite, lit_up), d.x, d.y, d.width, d.height),
            Kind::Slider { value, .. } => {
                g.blit_sprite("widget/slider", d.x, d.y, d.width, d.height);
                let handle = if lit_up { "widget/slider_handle_highlighted" } else { "widget/slider_handle" };
                g.blit_sprite(handle, d.x + (*value * f64::from(d.width - 8)) as i32, d.y, 8, d.height);
                label(g, self.active);
            }
            Kind::Edit(e) => {
                e.dim = d;
                e.render(g);
            }
            Kind::Item { stack, background, highlighted } => {
                if *background {
                    let sprite = two("memory_key_background/background", *highlighted || hovered);
                    g.blit_sprite(&sprite, d.x, d.y, d.width, d.height);
                }
                g.item(stack, d.x + 2, d.y + 2, 16);
            }
            Kind::Hold { time, progress, ticks, held, .. } => {
                button(g, self.active);
                label(g, self.active);
                if *progress > 0.0 {
                    let to = (d.x as f32 + *progress / *time * (d.width - 2) as f32) as i32;
                    g.fill(d.x + 1, d.y + 1, to, d.y + d.height - 1, PROGRESS_COLOUR);
                }
                if held.is_empty() {
                    *progress = (*progress - REGRESSION * g.delta).max(0.0);
                    return;
                }
                *progress = time.min(*progress + g.delta);
                let now = (*progress * PROGRESS_TICKS / *time) as i32;
                if now > *ticks && *progress < *time {
                    g.cx.play("minecraft:ui.button.click", 1.0 + 0.2 * (*progress / *time));
                }
                *ticks = now;
            }
            Kind::Drag { start, width, row, target, .. } => {
                g.blit_sprite(&two("drag_handle/handle", lit_up), d.x, d.y, d.width, d.height);
                if let Some(t) = target {
                    let y = start[1] + *row * *t;
                    g.fill(start[0], y, start[0] + *width, y + 1, 0xFFFF_0000);
                }
            }
            Kind::Selector { options, highlight } => {
                g.blit_sprite("chesttracker:nine_patch/search_bar", d.x, d.y, d.width, d.height);
                let over = hovered.then(|| (g.mouse_y - 1 - d.y).div_euclid(12));
                for (i, (key, text)) in options.iter().take((d.height / 12) as usize).enumerate() {
                    let i = i as i32;
                    let over = over == Some(i);
                    let colours = super::colours();
                    let colour = match (over, highlight.as_ref() == Some(key)) {
                        (true, _) => colours.term,
                        (_, true) => colours.key,
                        _ => colours.text,
                    };
                    let x = d.x + 2 + if over { 6 } else { 0 };
                    g.text(text, x, d.y + 2 + 12 * i, colour | 0xFF00_0000);
                }
            }
            Kind::Resize { corner: [left, top], step, now, target, .. } => {
                g.image("textures/gui/sprites/widgets/resize.png", d.x, d.y, d.width, d.height);
                if let Some(t) = target {
                    let (right, bottom) = (d.x + (t[0] - now[0]) * *step + 10, d.y + (t[1] - now[1]) * *step + 10);
                    let red = 0xFFFF_0000;
                    g.fill(*left - 1, *top - 1, right + 1, *top, red);
                    g.fill(*left - 1, bottom, right + 1, bottom + 1, red);
                    g.fill(*left - 1, *top, *left, bottom, red);
                    g.fill(right, *top, right + 1, bottom, red);
                }
            }
            Kind::Scroll { progress, disabled, .. } => {
                g.blit_sprite("chesttracker:nine_patch/scroll_bar", d.x, d.y, d.width, d.height);
                let y = ((d.height - 11 - 2) as f32 * *progress) as i32;
                let handle = if *disabled { "handle_disabled" } else { "handle" };
                g.blit_sprite(&format!("chesttracker:widgets/scroll_bar/{handle}"), d.x + 1, d.y + 1 + y, 10, 11);
            }
        }
    }

    fn slide(&mut self, x: f64) -> Option<Ev> {
        let at = (x - f64::from(self.dim.x + 4)) / f64::from(self.dim.width - 8);
        self.set_slider(at)
    }
    fn set_slider(&mut self, to: f64) -> Option<Ev> {
        let Kind::Slider { value, labels } = &mut self.kind else { return None };
        let to = to.clamp(0.0, 1.0);
        let changed = std::mem::replace(value, to) != to;
        changed.then(|| Ev::Value(slider_index(to, labels.len())))
    }
    fn cycle(&mut self, by: i32) -> Option<Ev> {
        let Kind::Cycle { at, values, .. } = &mut self.kind else { return None };
        *at = (*at as i32 + by).rem_euclid(values.len() as i32) as usize;
        Some(Ev::Value(*at))
    }
    fn set_progress(&mut self, to: f64) -> Option<Ev> {
        let Kind::Scroll { progress, .. } = &mut self.kind else { return None };
        *progress = (to as f32).clamp(0.0, 1.0);
        Some(Ev::Scrolled(*progress))
    }
    fn progress_at(&self, y: f64) -> f64 {
        (y - f64::from(self.dim.y) - 1.0 - 11.0 / 2.0) / f64::from(self.dim.height - 2 - 11)
    }

    pub fn scrolled(&mut self, by: f64) -> Option<Ev> {
        match &self.kind {
            Kind::Cycle { .. } if by != 0.0 => self.cycle(if by > 0.0 { -1 } else { 1 }),
            Kind::Scroll { progress, disabled: false, .. } => {
                let to = f64::from(*progress) - by;
                self.set_progress(to)
            }
            _ => None,
        }
    }

    /// `mouseClicked` where the pointer is on it: `None` when it did not take the click.
    pub fn clicked(&mut self, cx: &Cx, e: &MouseEvent) -> Option<Option<Ev>> {
        if let Kind::Edit(b) = &mut self.kind {
            if b.custom && e.button == 1 {
                b.set_value("");
                return Some(Some(Ev::Text(String::new())));
            }
            return b.mouse_clicked(cx, e).then_some(None);
        }
        if !self.active || (e.button != 0 && !matches!(self.kind, Kind::Hold { .. })) {
            return None;
        }
        // `AbstractWidget.mouseClicked`, silent only for sliders.
        if !matches!(self.kind, Kind::Slider { .. }) {
            cx.play_down_sound();
        }
        let d = self.dim;
        let progress = self.progress_at(e.y);
        Some(match &mut self.kind {
            Kind::Button(_) | Kind::Image(_) | Kind::Item { .. } => Some(Ev::Press),
            Kind::Cycle { .. } => self.cycle(if e.has_shift_down() { -1 } else { 1 }),
            Kind::Slider { .. } => self.slide(e.x),
            Kind::Hold { held, .. } => {
                held.push(Held::Mouse);
                None
            }
            Kind::Drag { .. } => {
                self.aim(e.y);
                None
            }
            Kind::Selector { options, .. } => {
                let row = (e.y as i32 - 1 - d.y).div_euclid(12);
                let shown = usize::try_from(row).ok().filter(|r| *r < (d.height / 12) as usize);
                shown.and_then(|r| options.get(r)).map(|o| Ev::Chosen(o.0.clone()))
            }
            Kind::Resize { now, target, moved, .. } => {
                (*target, *moved) = (Some(*now), [0.0; 2]);
                None
            }
            Kind::Scroll { scrolling, disabled: false, .. } => {
                *scrolling = true;
                self.set_progress(progress)
            }
            Kind::Own => Some(Ev::Click([e.x, e.y])),
            _ => None,
        })
    }

    /// `DragHandleWidget.updateTarget`.
    fn aim(&mut self, y: f64) {
        if let Kind::Drag { start, row, max, target, .. } = &mut self.kind {
            let at = (y - f64::from(start[1]) + f64::from(*row / 2)) / f64::from(*row);
            *target = Some((at as i32).clamp(0, *max));
        }
    }

    pub fn dragged(&mut self, cx: &Cx, e: &MouseEvent, [dx, dy]: [f64; 2]) -> Option<Ev> {
        let progress = self.progress_at(e.y);
        match &mut self.kind {
            Kind::Slider { .. } => return self.slide(e.x),
            Kind::Edit(b) => b.mouse_dragged(cx, e),
            Kind::Drag { target: Some(_), .. } => self.aim(dy),
            Kind::Resize { step, now, min, max, target: Some(t), moved, .. } => {
                *moved = [moved[0] + dx, moved[1] + dy];
                for i in 0..2 {
                    let to = (f64::from(now[i]) + moved[i] / f64::from(*step)) as i32;
                    t[i] = to.clamp(min[i], max[i]);
                }
            }
            Kind::Scroll { scrolling: true, disabled: false, .. } => return self.set_progress(progress),
            _ => {}
        }
        None
    }

    pub fn released(&mut self, cx: &Cx) -> Option<Ev> {
        match &mut self.kind {
            Kind::Slider { .. } => cx.play_down_sound(),
            Kind::Hold { held, .. } => held.retain(|h| *h != Held::Mouse),
            Kind::Drag { target, .. } => return target.take().map(Ev::Dropped),
            Kind::Resize { now, target, .. } => {
                return target.take().filter(|t| t != now).map(Ev::Resized);
            }
            Kind::Scroll { scrolling, .. } => *scrolling = false,
            _ => {}
        }
        None
    }

    fn key(&mut self, cx: &Cx, e: &KeyEvent) -> Option<Option<Ev>> {
        let step = 1.0 / f64::from(self.dim.width - 8).max(1.0);
        match &mut self.kind {
            Kind::Edit(b) => {
                let before = b.value();
                let used = b.key_pressed(cx, e);
                let now = b.value();
                return used.then(|| (now != before).then_some(Ev::Text(now)));
            }
            Kind::Slider { value, .. } => {
                let to = match e.name() {
                    "left" => *value - step,
                    "right" => *value + step,
                    _ => return None,
                };
                return Some(self.set_slider(to));
            }
            _ => {}
        }
        if !e.is_selection() || !self.active {
            return None;
        }
        match &mut self.kind {
            Kind::Hold { held, .. } => {
                if held.is_empty() {
                    cx.play_down_sound();
                }
                let key = Held::Key(e.name().chars().next().unwrap_or(' '));
                if !held.contains(&key) {
                    held.push(key);
                }
                Some(None)
            }
            Kind::Button(_) | Kind::Image(_) | Kind::Item { .. } => {
                cx.play_down_sound();
                Some(Some(Ev::Press))
            }
            Kind::Cycle { .. } => {
                cx.play_down_sound();
                Some(self.cycle(if e.has_shift_down() { -1 } else { 1 }))
            }
            _ => None,
        }
    }
}

pub struct Panel<A> {
    pub widgets: Vec<Widget<A>>,
    pub focus: Option<usize>,
    dragging: bool,
    /// The focus came by the keyboard, so its tooltip shows.
    keyboard: bool,
    /// The widget with `setTabOrderGroup(-1)`.
    pub first: Option<A>,
}

impl<A> Default for Panel<A> {
    fn default() -> Self {
        Self { widgets: Vec::new(), focus: None, dragging: false, keyboard: false, first: None }
    }
}

impl<A: Clone + PartialEq> Panel<A> {
    pub fn add(&mut self, id: A, dim: [i32; 4], kind: Kind) -> &mut Widget<A> {
        let dim = Dim::new(dim[0], dim[1], dim[2], dim[3]);
        self.widgets.push(Widget { id, dim, kind, tooltip: None, visible: true, active: true });
        self.widgets.last_mut().expect("just added")
    }
    pub fn tip(&mut self, id: A, dim: [i32; 4], kind: Kind, tooltip: Text) -> &mut Widget<A> {
        let w = self.add(id, dim, kind);
        w.tooltip = Some(tooltip);
        w
    }
    /// `GuiUtil.close`.
    pub fn close(&mut self, id: A, x: i32, y: i32) {
        self.tip(id, [x, y, 12, 12], Kind::Image("close/button".into()), tr("mco.selectServer.close"));
    }
    pub fn get(&mut self, id: &A) -> Option<&mut Widget<A>> {
        self.widgets.iter_mut().find(|w| w.id == *id)
    }
    pub fn edit(&mut self, id: &A) -> Option<&mut EditBox> {
        self.widgets.iter_mut().find_map(|w| match &mut w.kind {
            Kind::Edit(b) if w.id == *id => Some(&mut **b),
            _ => None,
        })
    }
    pub fn index(&self, id: &A) -> Option<usize> {
        self.widgets.iter().position(|w| w.id == *id)
    }

    /// `getFocused() instanceof EditBox`, able to take text.
    pub fn typing(&self) -> bool {
        self.focus.and_then(|i| self.widgets.get(i)).is_some_and(|w| matches!(w.kind, Kind::Edit(_)) && w.active)
    }

    /// `setFocused`, and the edit box that lost it.
    pub fn set_focus(&mut self, cx: &Cx, to: Option<usize>) -> Option<(A, Ev)> {
        if to == self.focus {
            return None;
        }
        let old = std::mem::replace(&mut self.focus, to);
        if let Some(Widget { kind: Kind::Edit(b), .. }) = to.and_then(|i| self.widgets.get_mut(i)) {
            b.set_focused(cx, true);
        }
        let w = self.widgets.get_mut(old?)?;
        let Kind::Edit(b) = &mut w.kind else { return None };
        b.set_focused(cx, false);
        Some((w.id.clone(), Ev::Left))
    }

    pub fn render(&mut self, g: &mut Gfx) -> Vec<(A, Ev)> {
        self.render_with(g, &mut |_, _, _| {})
    }
    /// `own` draws the [`Kind::Own`] widgets, in their turn.
    pub fn render_with(&mut self, g: &mut Gfx, own: &mut dyn FnMut(&mut Gfx, &A, Dim)) -> Vec<(A, Ev)> {
        let mut out = Vec::new();
        for (i, w) in self.widgets.iter_mut().enumerate() {
            let focused = self.focus == Some(i);
            if matches!(w.kind, Kind::Own) && w.visible {
                own(g, &w.id, w.dim);
            }
            w.render(g, focused);
            if let Kind::Hold { time, progress, ticks, .. } = &mut w.kind {
                if *progress >= *time {
                    g.cx.play("minecraft:ui.button.click", 1.2);
                    (*progress, *ticks) = (0.0, 0);
                    out.push((w.id.clone(), Ev::Press));
                }
            }
            if w.visible && !w.passive() && (g.mouse_over(w.dim) || focused && self.keyboard) {
                if let Some(t) = w.tip() {
                    g.tooltip = Some(t);
                }
            }
        }
        out
    }

    /// Whether the click was taken, and what it did.
    pub fn clicked(&mut self, cx: &Cx, e: &MouseEvent) -> (bool, Vec<(A, Ev)>) {
        self.keyboard = false;
        let mut out = Vec::new();
        let Some(i) = self.widgets.iter().position(|w| w.hit(e.x, e.y)) else { return (false, out) };
        let Some(ev) = self.widgets[i].clicked(cx, e) else { return (false, out) };
        out.extend(self.set_focus(cx, Some(i)));
        self.dragging = e.button == 0;
        out.extend(ev.map(|ev| (self.widgets[i].id.clone(), ev)));
        (true, out)
    }
    fn focused(&mut self) -> Option<&mut Widget<A>> {
        self.focus.and_then(|i| self.widgets.get_mut(i))
    }
    pub fn dragged(&mut self, cx: &Cx, e: &MouseEvent, by: [f64; 2]) -> Option<(A, Ev)> {
        let dragging = self.dragging;
        let w = self.focused().filter(|_| dragging)?;
        w.dragged(cx, e, by).map(|ev| (w.id.clone(), ev))
    }
    pub fn released(&mut self, cx: &Cx) -> Option<(A, Ev)> {
        if !std::mem::take(&mut self.dragging) {
            return None;
        }
        let w = self.focused()?;
        w.released(cx).map(|ev| (w.id.clone(), ev))
    }
    /// The pointer left a button that was held (`HoldToConfirmButton.mouseMoved`).
    pub fn moved(&mut self, x: f64, y: f64) {
        for w in &mut self.widgets {
            let over = w.dim.contains(x, y);
            if let Kind::Hold { held, .. } = &mut w.kind {
                if !over {
                    held.retain(|h| *h != Held::Mouse);
                }
            }
        }
    }
    pub fn scrolled(&mut self, x: f64, y: f64, by: f64) -> Option<(A, Ev)> {
        let w = self.widgets.iter_mut().find(|w| w.hit(x, y))?;
        w.scrolled(by).map(|ev| (w.id.clone(), ev))
    }
    pub fn key(&mut self, cx: &Cx, e: &KeyEvent) -> (bool, Vec<(A, Ev)>) {
        if let Some(w) = self.focused() {
            if let Some(ev) = w.key(cx, e) {
                return (true, ev.map(|ev| (w.id.clone(), ev)).into_iter().collect());
            }
        }
        let next = match e.name() {
            "tab" => self.tab(!e.has_shift_down()),
            "left" => self.arrow([-1, 0]),
            "right" => self.arrow([1, 0]),
            "up" => self.arrow([0, -1]),
            "down" => self.arrow([0, 1]),
            _ => return (false, Vec::new()),
        };
        let Some(next) = next else { return (true, Vec::new()) };
        self.keyboard = true;
        (true, self.set_focus(cx, Some(next)).into_iter().collect())
    }
    fn takes_focus(w: &Widget<A>) -> bool {
        w.visible && w.active && !w.passive()
    }
    fn tab(&self, forward: bool) -> Option<usize> {
        let n = self.widgets.len();
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by_key(|i| self.first.as_ref() != Some(&self.widgets[*i].id));
        let at = self.focus.and_then(|f| order.iter().position(|i| *i == f));
        let from = at.unwrap_or(if forward { n.wrapping_sub(1) } else { 0 });
        (1..=n)
            .map(|k| order[if forward { from.wrapping_add(k) % n } else { (from + n - k) % n }])
            .find(|i| Self::takes_focus(&self.widgets[*i]))
    }
    /// `nextFocusPathInDirection`: the nearest one that way, those in line with it first.
    fn arrow(&self, [dx, dy]: [i32; 2]) -> Option<usize> {
        let Some(from) = self.focus.and_then(|i| self.widgets.get(i)).map(|w| w.dim) else { return self.tab(true) };
        let ahead = |d: Dim| match (dx, dy) {
            (1, _) => d.x - from.x_limit(),
            (-1, _) => from.x - d.x_limit(),
            (_, 1) => d.y - from.y_limit(),
            _ => from.y - d.y_limit(),
        };
        let in_line = |d: Dim| {
            if dx == 0 { d.x < from.x_limit() && from.x < d.x_limit() } else { d.y < from.y_limit() && from.y < d.y_limit() }
        };
        let far = |d: Dim| (d.center_x() - from.center_x()).pow(2) + (d.center_y() - from.center_y()).pow(2);
        let all = self.widgets.iter().enumerate().filter(|(_, w)| Self::takes_focus(w) && ahead(w.dim) >= 0);
        all.min_by_key(|(_, w)| (!in_line(w.dim), if in_line(w.dim) { ahead(w.dim) } else { far(w.dim) })).map(|(i, _)| i)
    }
    pub fn key_released(&mut self, e: &KeyEvent) {
        let key = Held::Key(e.name().chars().next().unwrap_or(' '));
        if let Some(Widget { kind: Kind::Hold { held, .. }, .. }) = self.focused() {
            held.retain(|h| *h != key);
        }
    }
    pub fn typed(&mut self, cx: &Cx, c: char) -> Option<(A, Ev)> {
        let w = self.focused()?;
        let Kind::Edit(b) = &mut w.kind else { return None };
        b.char_typed(cx, c).then(|| (w.id.clone(), Ev::Text(b.value())))
    }
}

/// `Tooltip.create` at the pointer.
pub fn tooltip(cx: &Cx, draw: &mut dyn DrawContext, text: &Text, mouse: [f32; 2]) {
    if string(cx.host, text).is_empty() {
        return;
    }
    let lines = cx.split(text, 170);
    if let Err(e) = draw.gui_tooltip(&lines, mouse) {
        log::debug!("no tooltip: {e:?}");
    }
}

pub fn on_off(name: Text, on: bool, tooltip: Option<Text>) -> Kind {
    let values = [tr("options.on"), tr("options.off")].map(|t| (t, tooltip.clone())).to_vec();
    Kind::Cycle { name: Some(name), at: usize::from(!on), values }
}

pub fn empty() -> Text {
    lit("")
}
