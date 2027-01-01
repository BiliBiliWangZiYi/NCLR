// SPDX-License-Identifier: GPL-3.0-only
// Compiled into the options mirror by the pinned Horizon SDK.
use horizon_client::options_ui::{OptionsUi, Page};
use horizon_client::pack_screen::List;
use horizon_client::title::{Mode, Title};
use horizon_client::multiplayer;
use smooth_scrolling_core::{entry_list::WheelResult, horizon_lists::NativeList};
use std::{cell::RefCell, time::Instant};

thread_local! {
    static PACKS: RefCell<[NativeList; 2]> = RefCell::new(Default::default());
    static TITLES: RefCell<[NativeList; 2]> = RefCell::new(Default::default());
    static TITLE_WHEEL: RefCell<Option<(usize, usize, f64, f64, f64, bool)>> = const { RefCell::new(None) };
}

// Geometry of the pinned Title::world_list / multiplayer::list_area. Those
// private library methods are not replaceable SDK functions.
fn title_list(title: &Title, size: (f32, f32)) -> Option<(usize, f64, f64, bool, f32, f32)> {
    if title.rules.borrow().is_some() { return None }
    let bottom = size.1.ceil() - 60.0;
    match &title.mode {
        Mode::Select { worlds, .. } => {
            let query = title.search.to_lowercase();
            let count = worlds.iter().filter(|w| w.name.to_lowercase().contains(&query)
                || w.folder.to_lowercase().contains(&query)).count();
            let scroll = title.scroll.get();
            Some((0, f64::from(scroll.amount), f64::from((count as f32 * 36.0 + 4.0 - (bottom - 49.0)).max(0.0)), scroll.held(), 49.0, bottom))
        }
        Mode::Multiplayer(multiplayer::Screen::List { servers, lan, scroll, .. }) => {
            let count = servers.len() + 1 + lan.games().len();
            Some((1, f64::from(scroll.amount), f64::from((count as f32 * 36.0 + 4.0 - (bottom - 33.0)).max(0.0)), scroll.held(), 33.0, bottom))
        }
        _ => None,
    }
}

fn set_title(title: &mut Title, offset: f64) {
    match &mut title.mode {
        Mode::Select { .. } => {
            let mut scroll = title.scroll.get();
            scroll.amount = offset as f32;
            title.scroll.set(scroll);
        }
        Mode::Multiplayer(multiplayer::Screen::List { scroll, .. }) => scroll.amount = offset as f32,
        _ => {}
    }
}

pub fn frame_title(title: &mut Title, size: (f32, f32)) {
    let Some((side, current, max, held, _, _)) = title_list(title, size) else {
        TITLES.with_borrow_mut(|state| *state = Default::default());
        return;
    };
    let owner = std::ptr::from_ref(&*title).addr();
    TITLES.with_borrow_mut(|state| {
        if held { state[side] = Default::default(); return }
        let next = state[side].frame(owner, current, max, Instant::now());
        set_title(title, next);
    });
}

pub fn begin_title_wheel(title: &mut Title, amount: f32, cursor: (f32, f32), size: (f32, f32)) -> bool {
    TITLE_WHEEL.replace(None);
    if amount == 0.0 || !amount.is_finite() { return false }
    let owner = std::ptr::from_ref(&*title).addr();
    let Some((side, current, max, held, top, bottom)) = title_list(title, size) else {
        return false;
    };
    if held || max == 0.0 || cursor.1 < top || cursor.1 >= bottom { return false }
    TITLE_WHEEL.replace(Some((side, owner, current, max, f64::from(amount), smooth_scrolling_core::touchpad::event_is_touchpad())));
    true
}

pub fn end_title_wheel(title: &mut Title) {
    let Some((side, owner, current, max, amount, touchpad)) = TITLE_WHEEL.take() else { return };
    if std::ptr::from_ref(&*title).addr() != owner { return }
    let offset = match &title.mode {
        Mode::Select { .. } => f64::from(title.scroll.get().amount),
        Mode::Multiplayer(multiplayer::Screen::List { scroll, .. }) => f64::from(scroll.amount),
        _ => return,
    };
    if offset == current { return }
    let next = TITLES.with_borrow_mut(|state| state[side].wheel_for_device(owner, current, max, amount, touchpad,
        |target| WheelResult { offset: (target + offset - current).clamp(0.0, max), handled: true }));
    set_title(title, next.offset);
}

// These small geometry helpers mirror List::{max_scroll,set_scroll,is_over}.
// The signed SDK exposes the fields, but those methods are not exported.
fn max_scroll(list: &List) -> f64 {
    f64::from((list.entries.iter().map(|e| e.height).sum::<i32>() + 4 - list.height).max(0))
}

fn set_scroll(list: &mut List, offset: f64) {
    list.scroll = offset.clamp(0.0, max_scroll(list));
    let mut y = list.y + 2 - list.scroll as i32;
    for entry in &mut list.entries {
        entry.y = y;
        y += entry.height;
    }
}

pub fn frame_options(options: &mut OptionsUi) {
    if options.page() != Page::Packs || options.resource_error.is_some() {
        PACKS.with_borrow_mut(|state| *state = Default::default());
        return;
    }
    let Some(pack) = options.pack_screen.as_mut() else { return };
    if pack.confirm.is_some() || pack.browser.is_some() {
        PACKS.with_borrow_mut(|state| *state = Default::default());
        return;
    }
    let owner = std::ptr::from_ref(&*pack).addr();
    let now = Instant::now();
    let mut changed = false;
    PACKS.with_borrow_mut(|state| {
        for (list, motion) in pack.lists.iter_mut().zip(state) {
            if list.held.is_some() {
                *motion = Default::default();
                continue;
            }
            let offset = motion.frame(owner, list.scroll, max_scroll(list), now);
            changed |= offset != list.scroll;
            set_scroll(list, offset);
        }
    });
    if changed { options.layout_changed(); }
}

/// Returns true only when the native pack list accepts the wheel. All child
/// controls, confirmations and the online browser keep their own routing.
pub fn wheel_options(options: &mut OptionsUi, cursor: (f32, f32), amount: f32) -> bool {
    if options.page() != Page::Packs || options.resource_error.is_some() { return false }
    let Some(pack) = options.pack_screen.as_mut() else { return false };
    let (x, y) = (f64::from(cursor.0), f64::from(cursor.1));
    if pack.confirm.is_some() || pack.browser.is_some() || pack.search.contains(x, y) { return false }
    let Some(side) = pack.lists.iter().position(|l| x >= f64::from(l.x) && x < f64::from(l.x + l.width)
        && y >= f64::from(l.y) && y < f64::from(l.y + l.height)) else { return false };
    if pack.lists[side].held.is_some() { return false }
    let owner = std::ptr::from_ref(&*pack).addr();
    let current = pack.lists[side].scroll;
    let max = max_scroll(&pack.lists[side]);
    let offset = PACKS.with_borrow_mut(|state| state[side].wheel(owner, current, max, f64::from(amount), |target| {
        set_scroll(&mut pack.lists[side], target);
        pack.scroll(x, y, f64::from(amount));
        WheelResult { offset: pack.lists[side].scroll, handled: true }
    }).offset);
    set_scroll(&mut pack.lists[side], offset);
    options.layout_changed();
    true
}

// Classic Horizon settings lists have one scroll offset for both layout and
// picking. The real wheel handler decides whether to scroll or edit a child.
#[derive(Default)]
struct OptionsList {
    key: Option<(usize, Page, (f32, f32))>,
    list: NativeList,
    center_language: bool,
    max_known: Option<f64>,
    before: Option<(f64, f64, f32, bool, bool)>,
}

thread_local! { static OPTIONS_LIST: RefCell<OptionsList> = RefCell::default(); }

fn classic(options: &OptionsUi) -> bool {
    matches!(options.page(), Page::Language | Page::KeyBinds | Page::Sound | Page::Chat
        | Page::Accessibility | Page::Mouse | Page::Skin | Page::Controls | Page::Font)
        && options.resource_error.is_none()
}

fn classic_set(options: &mut OptionsUi, value: f64) {
    // OptionsUi::built_layout already keys its layout cache on `(w, h, self.rev, self.scroll.to_bits())`,
    // so changing `scroll` alone never needs `layout_changed()` (which would bump `rev` and discard caches).
    let next = value as f32;
    if options.scroll != next {
        options.scroll = next;
    }
}

impl OptionsList {
    fn finish_initial_layout(&mut self, options: &mut OptionsUi) {
        // Language centering runs inside the first native layout. At odd viewport
        // heights it picks a half pixel. Java centers at an integer, so later
        // wheel reversals approach the same rendered row from both directions.
        if std::mem::take(&mut self.center_language) && options.scrollbar_drag_y.is_none() {
            classic_set(options, f64::from(options.scroll.round()));
        }
    }
}

pub fn classic_frame(options: &mut OptionsUi, size: (f32, f32)) {
    OPTIONS_LIST.with_borrow_mut(|state| {
        let key = (std::ptr::from_ref(&*options).addr(), options.page(), size);
        if !classic(options) { *state = Default::default(); return }
        if state.key != Some(key) {
            *state = OptionsList { key: Some(key), center_language: key.1 == Page::Language, ..Default::default() };
            return
        }
        state.finish_initial_layout(options);
        if options.scrollbar_drag_y.is_some() {
            state.list = NativeList::default();
            state.max_known = None;
            return;
        }
        let value = state.list.frame(key.0, f64::from(options.scroll), f64::from(f32::MAX), Instant::now());
        classic_set(options, value);
    });
}

pub fn classic_start(game: &mut super::Game<'_>, amount: f32) {
    let is_controller = game.pad_stick_scroll();
    if is_controller
        && !smooth_scrolling_core::settings::current()
            .universal
            .allows(smooth_scrolling_core::universal_scroll::ScrollDomain::Vanilla, true)
    {
        return;
    }
    if !amount.is_finite() {
        return;
    }
    let size = game.gui_size();
    let cycles_widgets = !is_controller && game.settings.extras.wheel_cycles_settings;
    let options = &mut game.ui.options;
    if !classic(options) || options.scrollbar_drag_y.is_some() { return }
    OPTIONS_LIST.with_borrow_mut(|state| {
        let owner = std::ptr::from_ref(&*options).addr();
        if state.key != Some((owner, options.page(), size)) { return }
        state.finish_initial_layout(options);
        let current = f64::from(options.scroll);
        let working = state.list.working_offset(owner, current, f64::from(f32::MAX));
        let is_touchpad = !is_controller && smooth_scrolling_core::touchpad::event_is_touchpad();
        state.before = Some((current, working, amount, is_touchpad, cycles_widgets));
        // When `wheel_cycles_settings` is on, keep `options.scroll` at the visual offset so
        // Horizon hit-tests the widget actually under the cursor before deciding whether to scroll.
        if !cycles_widgets {
            classic_set(options, working);
        }
    });
}

pub fn classic_end(game: &mut super::Game<'_>) {
    let is_controller = game.pad_stick_scroll();
    OPTIONS_LIST.with_borrow_mut(|state| {
        let Some((previous, working, amount, touchpad, cycles_widgets)) = state.before.take() else { return };
        let Some((owner, page, size)) = state.key else { return };
        let options = &mut game.ui.options;
        if options.page() != page { return }
        let base = if cycles_widgets { previous } else { working };
        let after = f64::from(options.scroll);
        if after == base {
            classic_set(options, previous);
            return;
        }
        let delta = after - base;
        let expected_host_delta = f64::from(-amount) * 18.0;
        // If scrolling down clamped early, record the exact bottom bound for this page/size.
        if delta > 0.0 && delta + 0.5 < expected_host_delta {
            state.max_known = Some(after);
        }
        let speed = smooth_scrolling_core::settings::current().entry_list.pixels_per_notch;
        let accepted = if !is_controller && speed != 0.0 {
            let scaled_delta = if cycles_widgets {
                f64::from(-amount) * speed
            } else if (speed - 18.0).abs() < 1e-3 {
                delta
            } else {
                f64::from(-amount) * speed
            };
            let candidate = working + scaled_delta;
            if candidate <= 0.0 {
                0.0
            } else if scaled_delta < 0.0 {
                // Scrolling up never exceeds the bottom bound: avoid a redundant layout rebuild.
                candidate
            } else if let Some(max) = state.max_known {
                candidate.min(max)
            } else if (speed - 18.0).abs() < 1e-3 && !cycles_widgets {
                after
            } else {
                // Compute the exact bottom bound once via Horizon's layout.
                options.scroll = working as f32;
                options.scroll(&game.settings, size, amount * speed as f32 / 18.0);
                let clamped = f64::from(options.scroll);
                if clamped + 0.5 < candidate {
                    state.max_known = Some(clamped);
                }
                clamped
            }
        } else if cycles_widgets {
            let candidate = (working + delta).max(0.0);
            if let Some(max) = state.max_known {
                candidate.min(max)
            } else if delta > 0.0 && candidate > after {
                options.scroll = working as f32;
                options.scroll(&game.settings, size, amount);
                let clamped = f64::from(options.scroll);
                if clamped + 0.5 < candidate {
                    state.max_known = Some(clamped);
                }
                clamped
            } else {
                candidate
            }
        } else {
            after
        };
        let result = state.list.accept_native_target(owner, previous, accepted, touchpad);
        classic_set(options, result);
    });
}
