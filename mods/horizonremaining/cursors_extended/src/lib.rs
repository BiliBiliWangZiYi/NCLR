//! Cursors Extended for Horizon: the game says which cursor a frame wants, this mod draws it with
//! the images of Cursors Extended's default pack, and adds the hands over items.
mod images;
pub use images::IMAGES;

use mod_api::{ClientHost, GuiRenderPostEvent, Hooks};
use std::any::Any;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};

pub struct Image {
    pub size: u16,
    pub hotspot: [u16; 2],
    pub rgba: &'static [u8],
}

/// The cursors, in the order of [`IMAGES`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Default,
    PointingHand,
    Ibeam,
    NotAllowed,
    ResizeNs,
    ResizeEw,
    ResizeAll,
    Crosshair,
    Grabbing,
    Shift,
}

const NONE: usize = usize::MAX;
static SHOWN: AtomicUsize = AtomicUsize::new(NONE);
static OVER_ITEM: AtomicBool = AtomicBool::new(false);
static SHIFT: AtomicBool = AtomicBool::new(false);
static KEPT: OnceLock<Box<dyn Any + Send + Sync>> = OnceLock::new();

pub fn has_images() -> bool {
    KEPT.get().is_some()
}
/// Keeps the window system's cursors, whose type only the game knows.
pub fn keep_images(images: Box<dyn Any + Send + Sync>) {
    let _ = KEPT.set(images);
}
/// The window shows something else now.
pub fn forget() {
    SHOWN.store(NONE, Relaxed);
}
/// Calls `set` when `shape` isn't what the window shows already.
pub fn show(shape: Shape, set: impl FnOnce(&(dyn Any + Send + Sync))) {
    if let Some(images) = KEPT.get()
        && SHOWN.swap(shape as usize, Relaxed) != shape as usize
    {
        set(&**images);
    }
}
/// The cursor for a frame whose widgets asked for `asked`.
pub fn choose(asked: Shape, carrying: bool) -> Shape {
    decide(asked, carrying, OVER_ITEM.load(Relaxed), SHIFT.load(Relaxed))
}

fn decide(asked: Shape, carrying: bool, over_item: bool, shift: bool) -> Shape {
    match (carrying, asked, over_item, shift) {
        (true, ..) => Shape::Grabbing,
        (_, Shape::Default | Shape::PointingHand, true, true) => Shape::Shift,
        (_, Shape::Default, true, false) => Shape::PointingHand,
        _ => asked,
    }
}

#[derive(Default)]
struct Cursors;

#[mod_api::horizon_mod]
impl Hooks for Cursors {
    fn gui_render_post(&self, host: &dyn ClientHost, _: &mut GuiRenderPostEvent<'_>) {
        OVER_ITEM.store(host.screen_hovered_item().is_some(), Relaxed);
        let shift = host.is_key_down("key.keyboard.left.shift")
            || host.is_key_down("key.keyboard.right.shift");
        SHIFT.store(shift, Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hands_follow_the_items() {
        assert_eq!(decide(Shape::Default, false, false, true), Shape::Default);
        assert_eq!(decide(Shape::Default, false, true, false), Shape::PointingHand);
        assert_eq!(decide(Shape::Default, false, true, true), Shape::Shift);
        assert_eq!(decide(Shape::PointingHand, false, true, true), Shape::Shift);
        assert_eq!(decide(Shape::PointingHand, false, false, true), Shape::PointingHand);
        assert_eq!(decide(Shape::Default, true, true, true), Shape::Grabbing);
        assert_eq!(decide(Shape::Ibeam, false, false, false), Shape::Ibeam);
    }
    #[test]
    fn images_are_whole() {
        assert_eq!(IMAGES.len(), Shape::Shift as usize + 1);
        for i in &IMAGES {
            assert_eq!(i.rgba.len(), usize::from(i.size) * usize::from(i.size) * 4);
            assert!(i.hotspot.iter().all(|&h| h < i.size));
        }
    }
}
