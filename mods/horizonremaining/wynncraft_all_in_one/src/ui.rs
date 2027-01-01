//! Clickable places of a screen drawn anew each frame.
use crate::world::inside;
use mod_api::{DrawContext, Text};

pub struct Hits<A>(Vec<([f32; 4], A)>);

impl<A> Default for Hits<A> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<A: Clone> Hits<A> {
    pub fn clear(&mut self) {
        self.0.clear();
    }
    pub fn button(&mut self, draw: &mut dyn DrawContext, rect: [f32; 4], label: &str, action: A, mouse: [f32; 2], active: bool) {
        let _ = draw.widget_button(rect, &Text::literal(label), active, active && inside(rect, mouse));
        if active {
            self.0.push((rect, action));
        }
    }
    pub fn area(&mut self, rect: [f32; 4], action: A) {
        self.0.push((rect, action));
    }
    /// An area that counts only where it lies inside `view`.
    pub fn within(&mut self, view: [f32; 4], [x, y, w, h]: [f32; 4], action: A) {
        let (top, bottom) = (y.max(view[1]), (y + h).min(view[1] + view[3]));
        if bottom > top {
            self.0.push(([x, top, w, bottom - top], action));
        }
    }
    pub fn at(&self, mouse: [f32; 2]) -> Option<A> {
        self.0.iter().rev().find(|(rect, _)| inside(*rect, mouse)).map(|(_, action)| action.clone())
    }
}
