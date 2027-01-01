// SPDX-License-Identifier: GPL-3.0-only
use super::{Game, Screen, event_loop::EventLoopCtl, input_trace::InputOrigin};
use horizon_client::{options_ui::Page, title::Mode};
use smooth_scrolling_core::{settings, touchpad::{self, TouchpadMotion}};
use std::{cell::RefCell, mem::{Discriminant, discriminant}, time::{Duration, Instant}};
use winit::event::{DeviceId, MouseScrollDelta, TouchPhase, WindowEvent};

struct Inertia {
    epoch: Instant,
    timer: Option<(u64, Instant)>,
    route: Option<Route>,
    motion: TouchpadMotion,
    dispatching: bool,
}

thread_local! {
    static WHEEL: RefCell<Inertia> = RefCell::new(Inertia {
        epoch: Instant::now(), timer: None, route: None, motion: TouchpadMotion::default(), dispatching: false,
    });
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Route {
    game: usize,
    screen: Screen,
    options: Option<Page>,
    title: Option<Discriminant<Mode>>,
    creative_tab: Option<usize>,
    pack_list: bool,
    rules_open: bool,
}

fn owner(game: &Game<'_>) -> Route {
    let rules_open = game
        .title
        .as_ref()
        .is_some_and(|t| t.rules.try_borrow().is_ok_and(|r| r.is_some()))
        || game.world_options.as_ref().is_some_and(|o| o.rules.is_some());
    Route {
        game: std::ptr::from_ref(game).addr(),
        screen: game.screen,
        options: (game.screen == Screen::Options).then(|| game.ui.options.page()),
        title: game.title.as_ref().map(|title| discriminant(&title.mode)),
        creative_tab: (game.screen == Screen::Creative).then_some(game.creative_screen.selected),
        pack_list: game.ui.options.pack_screen.as_ref().is_some_and(|pack|
            pack.confirm.is_none() && pack.browser.is_none()),
        rules_open,
    }
}

pub fn capture(game: &Game<'_>, event: &WindowEvent) {
    touchpad::set_event_touchpad(false);
    WHEEL.with_borrow_mut(|state| {
        if state.dispatching {
            touchpad::set_event_touchpad(matches!(event, WindowEvent::MouseWheel { .. }));
            touchpad::set_wheel_accepted(false);
            return;
        }
        if matches!(event, WindowEvent::Focused(false) | WindowEvent::MouseInput { .. } | WindowEvent::KeyboardInput { .. }) {
            state.route = None;
            state.motion = Default::default();
        }
        let WindowEvent::MouseWheel { delta, .. } = event else { return };
        touchpad::set_wheel_accepted(false);
        if game.pad_synthetic_input() { return }
        let step = match delta {
            MouseScrollDelta::LineDelta(_, y) => *y,
            MouseScrollDelta::PixelDelta(position) => (position.y / 30.0) as f32,
        };
        if !step.is_finite() { return }
        let now = Instant::now();
        let route = owner(game);
        if state.route != Some(route) { state.motion = Default::default(); }
        state.route = Some(route);
        state.timer = Some((game.frames, now));
        let elapsed = u64::try_from(now.saturating_duration_since(state.epoch).as_nanos()).unwrap_or(u64::MAX);
        let is_touchpad = state.motion.wheel(step, elapsed, settings::current().touchpad);
        touchpad::set_event_touchpad(is_touchpad);
    });
}

pub fn idle(game: &mut Game<'_>, event_loop: &dyn EventLoopCtl) {
    let Some(window_id) = game.window.as_ref().map(|window| window.id()) else { return };
    let options = settings::current().touchpad;
    if options.deceleration_percent == 0.0 || !touchpad::wheel_accepted() { return }
    let step = WHEEL.with_borrow_mut(|state| {
        if state.dispatching { return None }
        if state.route != Some(owner(game)) || game.pending_save.is_some() || game.prompt_open()
            || (game.screen == Screen::Playing && game.title.is_none()) || game.settings.discrete_scroll {
            state.route = None;
            state.motion = Default::default();
            return None;
        }
        let (last_frame, previous) = state.timer?;
        if last_frame == game.frames { return None }
        let now = Instant::now();
        let elapsed = now.saturating_duration_since(previous);
        state.timer = Some((game.frames, now));
        if elapsed > Duration::from_millis(500) {
            state.motion = Default::default();
            return None;
        }
        let dt = elapsed.as_secs_f32() * 20.0;
        let nanos = u64::try_from(now.saturating_duration_since(state.epoch).as_nanos()).unwrap_or(u64::MAX);
        if !state.motion.after_poll(nanos, dt, options) { return None }
        let step = state.motion.queued_wheel_delta(dt) as f32;
        if !step.is_finite() || step == 0.0 { return None }
        state.dispatching = true;
        Some(step)
    });
    if let Some(step) = step {
        game.handle_window_event(event_loop, window_id, WindowEvent::MouseWheel {
            device_id: DeviceId::dummy(),
            delta: MouseScrollDelta::LineDelta(0.0, step),
            phase: TouchPhase::Moved,
        }, InputOrigin::Game);
        WHEEL.with_borrow_mut(|state| state.dispatching = false);
        touchpad::set_event_touchpad(false);
    }
}
