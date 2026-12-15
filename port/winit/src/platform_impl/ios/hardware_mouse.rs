//! Relative mouse input from Apple's public GameController API (iPadOS 14+).
//! Handlers run on GCDevice's default main queue, the same thread as UIKit/winit.
use super::{
    app_state::{self, EventWrapper},
    DEVICE_ID,
};
use crate::{
    dpi::PhysicalPosition,
    event::{
        DeviceEvent, ElementState, Event, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent,
    },
    window::WindowId,
};
use block2::{Block, RcBlock};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send, sel};
use objc2_foundation::{MainThreadMarker, NSArray};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::atomic::{AtomicBool, Ordering},
};

#[path = "mouse_button_state.rs"]
mod mouse_button_state;
use mouse_button_state::ButtonState;

/// Horizon PE: a mouse is attached to a phone or iPad, and
/// is not captured: the app draws the pointer where `CursorMoved` says.
static DRAWN_POINTER: AtomicBool = AtomicBool::new(false);

pub(crate) fn drawn_pointer() -> bool {
    DRAWN_POINTER.load(Ordering::Relaxed)
}

/// The game owns the pointer itself: a GameController mouse whose
/// pointer the game draws, or the touch virtual mouse. UIKit's indirect
/// pointer is then the system's pointer or a trackpad, not our mouse, and its
/// touches must not become a second set of mouse events.
static INDIRECT_POINTER_IGNORED: AtomicBool = AtomicBool::new(false);

pub(crate) fn set_indirect_pointer_ignored(ignored: bool) {
    INDIRECT_POINTER_IGNORED.store(ignored, Ordering::Relaxed);
}

/// Horizon PE: whether a GameController mouse is attached.
pub(super) fn attached() -> bool {
    // SAFETY: a read-only GCMouse class property, on the main thread.
    let mice: Retained<NSArray<AnyObject>> = unsafe { objc2::msg_send_id![class!(GCMouse), mice] };
    mice.iter().next().is_some()
}

#[link(name = "GameController", kind = "framework")]
extern "C" {}

struct Binding {
    mouse: Retained<AnyObject>,
    input: Retained<AnyObject>,
    buttons: [ButtonState; 3],
}

const BUTTONS: [MouseButton; 3] = [MouseButton::Left, MouseButton::Right, MouseButton::Middle];

fn button_event(window: WindowId, index: usize, down: bool, deliver: bool) {
    let state = if down { ElementState::Pressed } else { ElementState::Released };
    device(DeviceEvent::Button { button: index as u32, state });
    if deliver {
        send(window, WindowEvent::MouseInput {
            device_id: DEVICE_ID,
            state,
            button: BUTTONS[index],
        });
    }
}

#[derive(Default)]
pub(super) struct Mouse {
    captured: Rc<Cell<bool>>,
    mice: RefCell<Vec<Rc<Binding>>>,
    /// Horizon PE: the game draws the pointer on iPhone and iPad. The
    /// mouse's motion then moves a pointer kept here, `at` in the view's pixels, and its buttons
    /// are window events whether captured or not.
    own_pointer: Rc<Cell<bool>>,
    at: Rc<Cell<(f64, f64)>>,
    /// The view's size in pixels, and pixels per point.
    bounds: Rc<Cell<(f64, f64)>>,
    scale: Rc<Cell<f64>>,
    placed: Cell<bool>,
}

fn device(event: DeviceEvent) {
    app_state::handle_nonuser_event(MainThreadMarker::new().unwrap(),
        EventWrapper::StaticEvent(Event::DeviceEvent { device_id: DEVICE_ID, event }));
}

fn send(window_id: WindowId, event: WindowEvent) {
    app_state::handle_nonuser_event(
        MainThreadMarker::new().unwrap(),
        EventWrapper::StaticEvent(Event::WindowEvent { window_id, event }),
    );
}

impl Mouse {
    /// Hover and indirect touches both publish absolute UIKit coordinates.
    /// A hardware mouse can start drawing before the client updates its flag.
    pub(super) fn accepts_uikit_pointer(&self) -> bool {
        !self.captured.get()
            && !drawn_pointer()
            && !INDIRECT_POINTER_IGNORED.load(Ordering::Relaxed)
    }

    pub(super) fn capture(&self, captured: bool) {
        // Horizon PE: the app takes its pointer to be in the middle whenever the grab changes.
        if self.captured.replace(captured) != captured {
            let (w, h) = self.bounds.get();
            self.at.set((w / 2.0, h / 2.0));
        }
    }

    /// `own_pointer`: use GCMouse for menu coordinates. `bounds`: the view's size in pixels.
    pub(super) fn update(
        &self,
        window: WindowId,
        own_pointer: bool,
        bounds: (f64, f64),
        scale: f64,
    ) {
        self.own_pointer.set(own_pointer);
        self.bounds.set(bounds);
        self.scale.set(scale);
        if !self.placed.get() && bounds.0 > 0.0 {
            self.placed.set(true);
            self.at.set((bounds.0 / 2.0, bounds.1 / 2.0));
        }
        DRAWN_POINTER.store(
            own_pointer && !self.captured.get() && attached(),
            Ordering::Relaxed,
        );
        // SAFETY: documented GCMouse/GCDevice/GCController element properties. The framework copies blocks.
        // This function and the default GCDevice handler queue are main-thread only; captured is Rc<Cell>.
        unsafe {
            let mice: Retained<NSArray<AnyObject>> = objc2::msg_send_id![class!(GCMouse), mice];
            let mut known = self.mice.borrow_mut();
            let mut recovered = Vec::new();
            known.retain(|old| {
                // A reconnect can replace the profile without replacing the device.
                if mice.iter().any(|m| std::ptr::eq(&*m, &*old.mouse)) {
                    let current: *mut AnyObject = msg_send![&*old.mouse, mouseInput];
                    if std::ptr::eq(current, &*old.input) {
                        return true;
                    }
                }
                for (index, button) in old.buttons.iter().enumerate() {
                    if button.edge(false) {
                        recovered.push((index, false));
                    }
                }
                false
            });
            for mouse in mice.iter() {
                let existing = known.iter().find(|old| std::ptr::eq(&*old.mouse, &*mouse));
                let new_input = existing.is_none();
                let binding = if let Some(binding) = existing {
                    binding
                } else {
                    let input: Option<Retained<AnyObject>> = objc2::msg_send_id![&*mouse, mouseInput];
                    let Some(input) = input else { continue };
                    known.push(Rc::new(Binding {
                        mouse: Retained::retain(mouse as *const AnyObject as *mut AnyObject).unwrap(),
                        input,
                        buttons: Default::default(),
                    }));
                    known.last().unwrap()
                };
                let input = &*binding.input;
                // Check individual buttons even on an already-known device.
                // A button block can disappear independently of mouse motion.
                for (index, selector) in [sel!(leftButton), sel!(rightButton), sel!(middleButton)]
                    .into_iter().enumerate()
                {
                    let element: Option<Retained<AnyObject>> =
                        objc2::msg_send_id![input, performSelector: selector];
                    let Some(element) = element else {
                        if binding.buttons[index].edge(false) {
                            recovered.push((index, false));
                        }
                        continue;
                    };
                    let handler: *const Block<dyn Fn(*mut AnyObject, f32, objc2::runtime::Bool)> =
                        msg_send![&*element, pressedChangedHandler];
                    let down: bool = msg_send![&*element, isPressed];
                    let repair = binding.buttons[index].poll(down);
                    if repair {
                        recovered.push((index, down));
                    }
                    if new_input || handler.is_null() || repair {
                        let weak = Rc::downgrade(binding);
                        let captured = self.captured.clone();
                        let own = self.own_pointer.clone();
                        let changed = RcBlock::new(
                            move |_: &AnyObject, _: f32, down: objc2::runtime::Bool| {
                                let Some(binding) = weak.upgrade() else { return };
                                let down = down.as_bool();
                                if binding.buttons[index].edge(down) {
                                    button_event(window, index, down, captured.get() || own.get());
                                }
                            },
                        );
                        let _: () = msg_send![&*element, setPressedChangedHandler: &*changed];
                    }
                }
                if !new_input {
                    continue;
                }
                let (own, captured, at, bounds, scale) = (
                    self.own_pointer.clone(),
                    self.captured.clone(),
                    self.at.clone(),
                    self.bounds.clone(),
                    self.scale.clone(),
                );
                let live = Rc::downgrade(binding);
                let moved = RcBlock::new(move |_: &AnyObject, dx: f32, dy: f32| {
                    if live.upgrade().is_none() {
                        return;
                    }
                    device(DeviceEvent::MouseMotion { delta: (dx as f64, -dy as f64) });
                    // Menu coordinates are independent of the UIKit pointer lock.
                    if own.get() && !captured.get() {
                        let (w, h) = bounds.get();
                        let s = scale.get().max(1.0);
                        let (x, y) = at.get();
                        let p = (
                            (x + dx as f64 * s).clamp(0.0, (w - 1.0).max(0.0)),
                            (y - dy as f64 * s).clamp(0.0, (h - 1.0).max(0.0)),
                        );
                        at.set(p);
                        send(
                            window,
                            WindowEvent::CursorMoved {
                                device_id: DEVICE_ID,
                                position: PhysicalPosition::new(p.0, p.1),
                            },
                        );
                    }
                });
                let _: () = msg_send![input, setMouseMovedHandler: &*moved];
                let scroll: Option<Retained<AnyObject>> = objc2::msg_send_id![input, scroll];
                let Some(scroll) = scroll else { continue };
                let live = Rc::downgrade(binding);
                let scrolled = RcBlock::new(move |_: &AnyObject, x: f32, y: f32| {
                    if live.upgrade().is_none() {
                        return;
                    }
                    // GameController puts the vertical wheel on the first axis
                    // (up is negative) and the horizontal wheel on the second;
                    // winit's line delta is (horizontal, vertical up).
                    let (dx, dy) = (y, -x);
                    device(DeviceEvent::MouseWheel { delta: MouseScrollDelta::LineDelta(dx, dy) });
                    send(window, WindowEvent::MouseWheel { device_id: DEVICE_ID,
                        delta: MouseScrollDelta::LineDelta(dx, dy), phase: TouchPhase::Moved });
                });
                let _: () = msg_send![&*scroll, setValueChangedHandler: &*scrolled];
            }
            // Input dispatch may synchronously change capture and re-enter update.
            drop(known);
            for (index, down) in recovered {
                button_event(window, index, down, self.captured.get() || self.own_pointer.get());
            }
        }
    }
}
