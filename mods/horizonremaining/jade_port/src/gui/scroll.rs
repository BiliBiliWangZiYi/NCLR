//! `SmoothChasingValue` and `SmoothScrollableList` with the scroll bar of `AbstractScrollArea`.
use super::gfx::{Dim, Gfx, MouseEvent};
use mod_api::CursorShape;

#[derive(Clone, Copy)]
pub struct Chasing {
    pub speed: f32,
    pub target: f32,
    pub value: f32,
}

impl Chasing {
    pub fn new(speed: f32) -> Self {
        Chasing { speed, target: 0.0, value: 0.0 }
    }
    pub fn start(&mut self, value: f32) {
        (self.value, self.target) = (value, value);
    }
    pub fn tick(&mut self, ticks: f32) {
        let diff = self.target - self.value;
        if diff.abs() < 1.0 / 4096.0 {
            self.value = self.target;
        } else {
            self.value += diff * self.speed * ticks;
        }
    }
    fn is_moving(&self) -> bool {
        (self.target - self.value).abs() > 1.0 / 128.0
    }
}

pub struct Scroll {
    pub dim: Dim,
    /// `defaultEntryHeight`.
    pub entry: i32,
    pub content: i32,
    pub amount: f64,
    pub bar_x: i32,
    smooth: Chasing,
    pub scrolling: bool,
}

impl Scroll {
    pub fn new(entry: i32) -> Self {
        Scroll {
            dim: Dim::new(0, 0, 0, 0),
            entry,
            content: 0,
            amount: 0.0,
            bar_x: 0,
            smooth: Chasing::new(0.6),
            scrolling: false,
        }
    }
    pub fn max(&self) -> i32 {
        (self.content - self.dim.height).max(0)
    }
    fn put(&mut self, v: f64) {
        self.amount = v.clamp(0.0, f64::from(self.max()));
    }
    /// `setScrollAmount`: glides there.
    pub fn set(&mut self, v: f64) {
        self.smooth.target = (v as f32).clamp(0.0, self.max() as f32);
    }
    pub fn force(&mut self, v: f64) {
        self.smooth.start(v as f32);
        self.put(v);
    }
    /// `tickSmoothScroll`.
    pub fn tick(&mut self, delta: f32) {
        self.smooth.tick(delta);
        if self.smooth.is_moving() {
            self.put(f64::from(self.smooth.value.round()));
        }
    }
    pub fn scrolled(&mut self, delta: f64, control: bool) {
        let rate = self.entry * if control { 9 } else { 3 };
        self.set(self.amount - delta * f64::from(rate));
    }
    fn bar(&self) -> Option<Dim> {
        let max = self.max();
        if max == 0 {
            return None;
        }
        let d = self.dim;
        let h = (d.height * d.height / self.content).clamp(32, (d.height - 8).max(32));
        let y = (self.amount as i32 * (d.height - h) / max + d.y).max(d.y);
        Some(Dim::new(self.bar_x, y, 6, h))
    }
    fn over_bar(&self, x: f64, y: f64) -> bool {
        let d = self.dim;
        self.max() > 0
            && x >= f64::from(self.bar_x)
            && x <= f64::from(self.bar_x + 6)
            && y >= f64::from(d.y)
            && y < f64::from(d.y_limit())
    }
    /// `updateScrolling`.
    pub fn clicked(&mut self, e: &MouseEvent) -> bool {
        self.scrolling = e.button == 0 && self.over_bar(e.x, e.y);
        self.scrolling
    }
    /// `mouseDragged`; `free` when no widget of the row under the pointer is being dragged.
    pub fn dragged(&mut self, e: &MouseEvent, dy: f64, free: bool) {
        if !self.scrolling && free {
            self.smooth.target = ((self.amount - dy) as f32).clamp(0.0, self.max() as f32);
        }
        self.smooth.value = self.smooth.target;
        self.put(f64::from(self.smooth.value));
        if self.scrolling {
            let d = self.dim;
            if e.y < f64::from(d.y) {
                self.set(0.0);
            } else if e.y > f64::from(d.y_limit()) {
                self.set(f64::from(self.max()));
            } else {
                let h = self.bar().map_or(32, |b| b.height);
                let per = (f64::from(self.max().max(1)) / f64::from(d.height - h)).max(1.0);
                self.set(self.amount + dy * per);
            }
        }
    }
    /// `extractScrollbar`.
    pub fn render(&self, g: &mut Gfx) {
        let Some(b) = self.bar() else { return };
        let d = self.dim;
        g.blit_sprite("widget/scroller_background", b.x, d.y, 6, d.height);
        g.blit_sprite("widget/scroller", b.x, b.y, 6, b.height);
        if self.over_bar(f64::from(g.mouse_x), f64::from(g.mouse_y)) {
            g.request_cursor(if self.scrolling { CursorShape::ResizeNs } else { CursorShape::PointingHand });
        }
    }
}
