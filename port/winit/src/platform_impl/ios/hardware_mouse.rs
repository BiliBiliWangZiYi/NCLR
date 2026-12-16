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
    rc::{Rc, Weak},
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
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

/// Horizon PE: the launcher's external-mouse sensitivity multiplier. It is
/// applied only to the GameController motion used for camera look, not to the
/// menu pointer coordinates below.
static MOUSE_LOOK_SENSITIVITY_BITS: AtomicU64 = AtomicU64::new(0);

pub(crate) fn set_mouse_look_sensitivity(sensitivity: f64) {
    if sensitivity.is_finite() {
        MOUSE_LOOK_SENSITIVITY_BITS.store(
            sensitivity.clamp(0.5, 10.0).to_bits(),
            Ordering::Relaxed,
        );
    }
}

fn mouse_look_sensitivity() -> f64 {
    let bits = MOUSE_LOOK_SENSITIVITY_BITS.load(Ordering::Relaxed);
    if bits == 0 { 1.0 } else { f64::from_bits(bits) }
}

/// Horizon PE: whether a GameController mouse is attached.
pub(super) fn attached() -> bool {
    // SAFETY: a read-only GCMouse class property, on the main thread.
    let mice: Retained<NSArray<AnyObject>> = unsafe { objc2::msg_send_id![class!(GCMouse), mice] };
    mice.iter().next().is_some()
}

#[link(name = "GameController", kind = "framework")]
extern "C" {}

thread_local! {
    /// The live view's mouse, if any. The shell's high-frequency timer uses
    /// this to sample buttons and repair handlers while the app is in front.
    static ACTIVE_MOUSE: RefCell<Option<Weak<Core>>> = RefCell::new(None);
}

struct Binding {
    mouse: Retained<AnyObject>,
    input: Retained<AnyObject>,
    buttons: [ButtonState; 3],
    /// Periodic handler refresh catches callbacks UIKit dropped silently.
    refresh_ticks: Cell<u8>,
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

struct Core {
    captured: Cell<bool>,
    mice: RefCell<Vec<Rc<Binding>>>,
    /// Horizon PE: the game draws the pointer on iPhone and iPad. The
    /// mouse's motion then moves a pointer kept here, `at` in the view's pixels, and its buttons
    /// are window events whether captured or not.
    own_pointer: Cell<bool>,
    at: Cell<(f64, f64)>,
    /// The view's size in pixels, and pixels per point.
    bounds: Cell<(f64, f64)>,
    scale: Cell<f64>,
    placed: Cell<bool>,
    window: Cell<Option<WindowId>>,
}

impl Default for Core {
    fn default() -> Self {
        Self {
            captured: Cell::new(false),
            mice: RefCell::new(Vec::new()),
            own_pointer: Cell::new(false),
            at: Cell::new((0.0, 0.0)),
            bounds: Cell::new((0.0, 0.0)),
            scale: Cell::new(1.0),
            placed: Cell::new(false),
            window: Cell::new(None),
        }
    }
}

#[derive(Clone)]
pub(super) struct Mouse {
    core: Rc<Core>,
}

impl Default for Mouse {
    fn default() -> Self {
        Self { core: Rc::new(Core::default()) }
    }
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

unsafe fn install_button_handler(
    core: &Rc<Core>,
    binding: &Rc<Binding>,
    index: usize,
    element: &AnyObject,
    window: WindowId,
) {
    let live = Rc::downgrade(core);
    let bound = Rc::downgrade(binding);
    let changed = RcBlock::new(
        move |_: &AnyObject, _: f32, down: objc2::runtime::Bool| {
            let Some(core) = live.upgrade() else { return };
            let Some(binding) = bound.upgrade() else { return };
            let down = down.as_bool();
            if binding.buttons[index].edge(down) {
                button_event(window, index, down, core.captured.get() || core.own_pointer.get());
            }
        },
    );
    let _: () = msg_send![element, setPressedChangedHandler: &*changed];
}

unsafe fn install_motion_handler(
    core: &Rc<Core>,
    binding: &Rc<Binding>,
    input: &AnyObject,
    window: WindowId,
) {
    let live = Rc::downgrade(core);
    let bound = Rc::downgrade(binding);
    let moved = RcBlock::new(move |_: &AnyObject, dx: f32, dy: f32| {
        let Some(core) = live.upgrade() else { return };
        if bound.upgrade().is_none() {
            return;
        }
        // The launcher's sensitivity multiplies camera look only; the menu
        // pointer below keeps the mouse's physical 1:1 movement.
        let sensitivity = mouse_look_sensitivity();
        device(DeviceEvent::MouseMotion {
            delta: (dx as f64 * sensitivity, -dy as f64 * sensitivity),
        });
        // Menu coordinates belong to the game only while the engine actually
        // owns the pointer. On iPad the shell falls back to UIKit's pointer
        // when the system pointer lock is not held; do not synthesize a second
        // cursor for the same mouse then.
        if core.own_pointer.get()
            && !core.captured.get()
            && INDIRECT_POINTER_IGNORED.load(Ordering::Relaxed)
        {
            let (w, h) = core.bounds.get();
            let s = core.scale.get().max(1.0);
            let (x, y) = core.at.get();
            let p = (
                (x + dx as f64 * s).clamp(0.0, (w - 1.0).max(0.0)),
                (y - dy as f64 * s).clamp(0.0, (h - 1.0).max(0.0)),
            );
            core.at.set(p);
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
}

unsafe fn install_scroll_handler(
    core: &Rc<Core>,
    binding: &Rc<Binding>,
    scroll: &AnyObject,
    window: WindowId,
) {
    let live = Rc::downgrade(core);
    let bound = Rc::downgrade(binding);
    let scrolled = RcBlock::new(move |_: &AnyObject, x: f32, y: f32| {
        if live.upgrade().is_none() || bound.upgrade().is_none() {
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
    let _: () = msg_send![scroll, setValueChangedHandler: &*scrolled];
}

fn reconcile(core: &Rc<Core>, window: WindowId) {
    // SAFETY: documented GCMouse/GCDevice/GCController element properties. The framework copies blocks.
    // This function and the default GCDevice handler queue are main-thread only.
    unsafe {
        let mice: Retained<NSArray<AnyObject>> = objc2::msg_send_id![class!(GCMouse), mice];
        let mut known = core.mice.borrow_mut();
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
                    refresh_ticks: Cell::new(0),
                }));
                known.last().unwrap()
            };
            let ticks = binding.refresh_ticks.get().wrapping_add(1);
            binding.refresh_ticks.set(ticks);
            // Every 60 polls (about half a second at 120 Hz), rebuild handlers:
            // UIKit occasionally drops a callback without exposing any error.
            let periodic = ticks % 60 == 0;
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
                if new_input || periodic || handler.is_null() || repair {
                    install_button_handler(core, binding, index, &element, window);
                }
            }
            let moved_handler: *const Block<dyn Fn(*mut AnyObject, f32, f32)> =
                msg_send![input, mouseMovedHandler];
            if new_input || periodic || moved_handler.is_null() {
                install_motion_handler(core, binding, input, window);
            }
            let scroll: Option<Retained<AnyObject>> = objc2::msg_send_id![input, scroll];
            if let Some(scroll) = scroll {
                let scroll_handler: *const Block<dyn Fn(*mut AnyObject, f32, f32)> =
                    msg_send![&*scroll, valueChangedHandler];
                if new_input || periodic || scroll_handler.is_null() {
                    install_scroll_handler(core, binding, &scroll, window);
                }
            }
        }
        // Input dispatch may synchronously change capture and re-enter update.
        drop(known);
        for (index, down) in recovered {
            button_event(window, index, down, core.captured.get() || core.own_pointer.get());
        }
    }
}

fn update_core(
    core: &Rc<Core>,
    window: WindowId,
    own_pointer: bool,
    bounds: (f64, f64),
    scale: f64,
) {
    core.window.set(Some(window));
    core.own_pointer.set(own_pointer);
    core.bounds.set(bounds);
    core.scale.set(scale);
    if !core.placed.get() && bounds.0 > 0.0 {
        core.placed.set(true);
        core.at.set((bounds.0 / 2.0, bounds.1 / 2.0));
    }
    DRAWN_POINTER.store(
        own_pointer && !core.captured.get() && attached(),
        Ordering::Relaxed,
    );
    ACTIVE_MOUSE.with(|slot| {
        *slot.borrow_mut() = Some(Rc::downgrade(core));
    });
    reconcile(core, window);
}

/// Called by the shell's high-frequency timer through the C ABI. This gives
/// button recovery a steady sample rate and lets missing handlers be repaired
/// even when no resize, capture change or redraw wakes the view.
pub(crate) fn poll_active() {
    let active = ACTIVE_MOUSE.with(|slot| slot.borrow().clone());
    let Some(core) = active.and_then(|weak| weak.upgrade()) else { return };
    if let Some(window) = core.window.get() {
        reconcile(&core, window);
    }
}

impl Mouse {
    /// Hover and indirect touches both publish absolute UIKit coordinates.
    /// A hardware mouse can start drawing before the client updates its flag.
    pub(super) fn accepts_uikit_pointer(&self) -> bool {
        !self.core.captured.get()
            && !drawn_pointer()
            && !INDIRECT_POINTER_IGNORED.load(Ordering::Relaxed)
    }

    pub(super) fn capture(&self, captured: bool) {
        // Horizon PE: the app takes its pointer to be in the middle whenever the grab changes.
        if self.core.captured.replace(captured) != captured {
            let (w, h) = self.core.bounds.get();
            self.core.at.set((w / 2.0, h / 2.0));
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
        update_core(&self.core, window, own_pointer, bounds, scale);
    }
}
