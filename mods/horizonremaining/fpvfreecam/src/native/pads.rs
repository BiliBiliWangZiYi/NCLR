// The controllers as `GlfwInputBackend` gives them (horizon-mod.toml, [[native.module]]
// "fpvfreecam_pads"): compiled inside the game's own controller reader for its SDL mappings. The mod
// has a reader of its own, as the game's one rounds small stick movements off.
use super::{EXTRA_SDL_MAPPINGS, state_of, uuid_hex};
use crate::game::{Game, Screen};
use gilrs::ev::filter::{Filter, axis_dpad_to_button};
use horizon_client::gamepad::{Button, PadState};
use mod_fpvfreecam::flight;
use mod_fpvfreecam::input::Device;
use std::cell::RefCell;

/// GLFW's gamepad buttons, in order.
const BUTTONS: [Button; 14] = [
    Button::South,
    Button::East,
    Button::West,
    Button::North,
    Button::LeftBumper,
    Button::RightBumper,
    Button::Select,
    Button::Start,
    Button::LeftStick,
    Button::RightStick,
    Button::DPadUp,
    Button::DPadRight,
    Button::DPadDown,
    Button::DPadLeft,
];

#[derive(Default)]
struct Reader {
    started: bool,
    gilrs: Option<gilrs::Gilrs>,
    /// The game's virtual pad was used, so it is one of the controllers.
    virtual_pad: bool,
}

thread_local!(static READER: RefCell<Reader> = RefCell::default());

/// A gamepad in GLFW's layout: stick up is -1, a trigger rests at -1.
fn gamepad(guid: String, name: String, raw_name: String, state: &PadState) -> Device {
    let mut buttons: Vec<bool> = BUTTONS.iter().map(|b| state.held(*b)).collect();
    // The guide button, which the game leaves to the system.
    buttons.insert(8, false);
    Device {
        guid,
        name,
        alternate_name: raw_name,
        axes: vec![
            state.left[0],
            -state.left[1],
            state.right[0],
            -state.right[1],
            state.triggers[0] * 2.0 - 1.0,
            state.triggers[1] * 2.0 - 1.0,
        ],
        buttons,
        hats: Vec::new(),
    }
}

/// Where a raw axis or button stands among its kind: the system's own numbers, so that a radio's
/// channels keep their places whichever moved first.
fn raw_index(code: u32, button: bool) -> usize {
    let (kind, number) = (code >> 16, (code & 0xFFFF) as usize);
    if cfg!(target_os = "macos") {
        // HID usages: buttons from 1 on page 9, axes from X (0x30) on page 1.
        match (button, kind) {
            (true, 9) => number.saturating_sub(1),
            (false, 1) => number.saturating_sub(0x30),
            _ => usize::MAX,
        }
    } else if cfg!(target_os = "linux") && button {
        // BTN_JOYSTICK, BTN_GAMEPAD and BTN_TRIGGER_HAPPY.
        match number {
            0x120..=0x13F => number - 0x120,
            0x2C0..=0x2E7 => number - 0x2C0 + 0x20,
            _ => usize::MAX,
        }
    } else {
        number
    }
}

/// A radio or a joystick without a mapping: its raw axes, buttons and hat.
fn joystick(guid: String, pad: &gilrs::Gamepad<'_>) -> Device {
    use gilrs::{Axis, ev::AxisOrBtn};
    let mut axes = vec![0.0; 8];
    for (code, data) in pad.state().axes() {
        let named = pad.axis_or_btn_name(code);
        if matches!(named, Some(AxisOrBtn::Axis(Axis::DPadX | Axis::DPadY))) {
            continue;
        }
        // gilrs turns the Y axes it knows upside down.
        let turned = matches!(named, Some(AxisOrBtn::Axis(Axis::LeftStickY | Axis::RightStickY)));
        if let Some(axis) = axes.get_mut(raw_index(code.into_u32(), false)) {
            *axis = if turned { -data.value() } else { data.value() };
        }
    }
    let mut buttons = Vec::new();
    for (code, data) in pad.state().buttons() {
        let index = raw_index(code.into_u32(), true);
        if index < 64 {
            if buttons.len() <= index {
                buttons.resize(index + 1, false);
            }
            buttons[index] = data.is_pressed();
        }
    }
    use gilrs::Button as B;
    let hat = [B::DPadUp, B::DPadRight, B::DPadDown, B::DPadLeft].map(|b| pad.is_pressed(b));
    let mask = hat.iter().enumerate().map(|(i, down)| u8::from(*down) << i).sum();
    Device { guid, name: pad.os_name().to_owned(), alternate_name: String::new(), axes, buttons, hats: vec![mask] }
}

/// Every turn of the game's loop, before it reads its own.
pub(crate) fn read() {
    READER.with_borrow_mut(|reader| {
        if !reader.started {
            reader.started = true;
            reader.gilrs = gilrs::GilrsBuilder::new()
                .with_default_filters(false)
                .with_force_feedback(false)
                .set_update_state(false)
                .add_mappings(EXTRA_SDL_MAPPINGS)
                .build()
                .inspect_err(|e| log::warn!("FPV Freecam: controllers are unavailable: {e}"))
                .ok();
        }
        let mut devices = Vec::new();
        if let Some(gilrs) = reader.gilrs.as_mut() {
            while let Some(event) = gilrs.next_event() {
                // A directional pad that is two axes, as four buttons.
                if let Some(event) = Some(event).filter_ev(&axis_dpad_to_button, gilrs) {
                    gilrs.update(&event);
                }
            }
            for (_, pad) in gilrs.gamepads() {
                let guid = uuid_hex(pad.uuid());
                // On Windows, gilrs knows an Xbox pad without a mapping.
                let mapped = pad.mapping_source() == gilrs::MappingSource::SdlMappings
                    || cfg!(windows) && pad.vendor_id() == Some(0x045E);
                devices.push(if mapped {
                    gamepad(guid, pad.name().to_owned(), pad.os_name().to_owned(), &state_of(&pad))
                } else {
                    joystick(guid, &pad)
                });
            }
        }
        flight::set_devices(devices);
    });
}

/// `merged` is what the game would act on: from its fallback reader or `horizon-ctl pad` too, whose
/// pad joins the others. Nothing of it is left for the game while the drone has the controller.
pub(crate) fn keep(game: &Game<'_>, merged: PadState) -> PadState {
    let fallback = game.pad.devices.gamecontroller;
    let seen = READER.with_borrow_mut(|reader| {
        reader.virtual_pad |= game.pad.injected != PadState::default();
        reader.virtual_pad
    });
    if fallback || seen {
        let state = if fallback { merged } else { game.pad.injected };
        let name = match (fallback, &game.pad.device) {
            (true, Some(device)) => device.name.clone(),
            _ => "Virtual Controller".to_owned(),
        };
        let guid = if fallback { "horizon-gamecontroller" } else { "horizon-virtual" };
        flight::add_device(gamepad(guid.to_owned(), name, String::new(), &state));
    }
    if flight::holds_controller(game.screen != Screen::Playing) { PadState::default() } else { merged }
}
