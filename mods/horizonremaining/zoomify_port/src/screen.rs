//! The mod screen: the YetAnotherConfigLib screen `Zoomify.tick` or Mod Menu opens, and YACL's
//! `RequireRestartScreen` over it (vanilla's `ConfirmScreen`).

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

use mod_api::{ClientHost, DrawContext, Flow, ModToast, Text, TitleRequest};
use yacl::gui::{ScreenOverrides, YaclScreen};

use crate::gui::{self, Requests};
use crate::{MODID, settings};

struct Plain;
impl ScreenOverrides for Plain {}

struct Open {
    screen: YaclScreen,
    requests: Rc<Requests>,
    /// The restart question is up.
    confirm: bool,
    /// The GUI size of the last frame.
    size: [f32; 2],
}

thread_local!(static OPEN: RefCell<Option<Open>> = const { RefCell::new(None) });
thread_local!(static QUIT: Cell<bool> = const { Cell::new(false) });

/// The screen was opened from the mod's entry in Options > Mods, and closes back to it.
static OPENED_FROM_MODS: AtomicBool = AtomicBool::new(false);

pub fn opened_from_mods_page() {
    OPENED_FROM_MODS.store(true, Ordering::Release);
}

pub fn take_opened_from_mods_page() -> bool {
    OPENED_FROM_MODS.swap(false, Ordering::AcqRel)
}

fn is_open(host: &dyn ClientHost) -> bool {
    host.mod_screen().as_deref() == Some(MODID)
}

/// Runs `f` on the open screen, which is made when first asked for.
fn with_open<R>(host: &dyn ClientHost, f: impl FnOnce(&mut Open) -> R) -> Option<R> {
    if !is_open(host) {
        return None;
    }
    OPEN.with_borrow_mut(|open| {
        let open = open.get_or_insert_with(|| {
            let requests = Rc::new(Requests::default());
            Open { screen: YaclScreen::new(gui::create(&requests), Rc::new(Plain)), requests, confirm: false, size: [0.0; 2] }
        });
        Some(f(open))
    })
}

fn tr(key: &str) -> Text {
    Text::translate(key, vec![])
}

/// `ConfirmScreen`'s centred column: title, message, then the two buttons 16 below.
fn confirm_buttons(size: [f32; 2]) -> (f32, [[f32; 4]; 2]) {
    let total = 9.0 + 8.0 + 9.0 + 8.0 + 36.0;
    let top = ((size[1] - total) / 2.0).floor();
    let left = ((size[0] - 304.0) / 2.0).floor();
    let y = top + 50.0;
    (top, [[left, y, 150.0, 20.0], [left + 154.0, y, 150.0, 20.0]])
}

fn inside(rect: [f32; 4], at: [f32; 2]) -> bool {
    at[0] >= rect[0] && at[0] < rect[0] + rect[2] && at[1] >= rect[1] && at[1] < rect[1] + rect[3]
}

fn draw_confirm(host: &dyn ClientHost, draw: &mut dyn DrawContext, mouse: [f32; 2], in_world: bool) {
    let size = draw.size();
    draw.blur_behind();
    draw.draw_menu_background([0.0, 0.0, size[0], size[1]], in_world);
    let (top, buttons) = confirm_buttons(size);
    let centred = |draw: &mut dyn DrawContext, text: Text, y: f32| {
        let w = host.text_width(&text).unwrap_or(0);
        let _ = draw.gui_paint(&[mod_api::client::hud_layout::GuiDraw::Text {
            x: (size[0] as i32 - w) / 2,
            y: y as i32,
            text,
            color: 0xFFFF_FFFF,
            shadow: true,
        }]);
    };
    centred(draw, tr("yacl.restart.title"), top);
    centred(draw, tr("yacl.restart.message"), top + 17.0);
    for (rect, key) in buttons.into_iter().zip(["yacl.restart.yes", "yacl.restart.no"]) {
        let _ = draw.widget_button(rect, &tr(key), true, inside(rect, mouse));
    }
}

pub fn render(host: &dyn ClientHost, draw: &mut dyn DrawContext, mouse: [f32; 2]) {
    let in_world = host.local_player().is_some();
    with_open(host, |o| {
        o.size = draw.size();
        if o.confirm {
            draw_confirm(host, draw, mouse, in_world);
        } else {
            let ticks = draw.game_time_delta_ticks();
            o.screen.render(host, draw, mouse, ticks, in_world);
        }
    });
}

/// Hands the screen an input. The game never acts on it itself while the screen is open.
pub fn input(host: &dyn ClientHost, f: impl FnOnce(&mut YaclScreen)) -> Flow {
    match with_open(host, |o| if !o.confirm { f(&mut o.screen) }) {
        Some(()) => Flow::Cancel,
        None => Flow::Continue,
    }
}

fn answer_restart(yes: bool) {
    OPEN.with_borrow_mut(|open| {
        if let Some(o) = open {
            o.confirm = false;
        }
    });
    if yes {
        QUIT.set(true);
    }
}

/// A click while the screen is open; the confirm screen takes it over the settings.
pub fn click(host: &dyn ClientHost, at: [f32; 2], left: bool, f: impl FnOnce(&mut YaclScreen)) -> Flow {
    if let Some((true, size)) = with_open(host, |o| (o.confirm, o.size)) {
        let (_, [yes, no]) = confirm_buttons(size);
        if left && (inside(yes, at) || inside(no, at)) {
            answer_restart(inside(yes, at));
        }
        return Flow::Cancel;
    }
    input(host, f)
}

pub fn key(host: &dyn ClientHost, key: &str, f: impl FnOnce(&mut YaclScreen)) -> Flow {
    if with_open(host, |o| o.confirm) == Some(true) {
        if key == "key.keyboard.escape" {
            answer_restart(false);
        }
        return Flow::Cancel;
    }
    input(host, f)
}

pub fn tick(host: &dyn ClientHost) {
    with_open(host, |o| {
        if !o.confirm {
            o.screen.tick(host);
        }
    });
}

/// What the screen asked for that needs more than the shared host.
pub fn after_input(host: &mut dyn ClientHost) {
    let shared: &dyn ClientHost = host;
    let applied = with_open(shared, |o| {
        if o.requests.restart.take() {
            o.confirm = true;
        }
        let preset = o.requests.preset_applied.take();
        if let Some(preset) = preset {
            // `preset.apply(ZoomifySettings)`, then the screen drops its pending values and saves.
            settings::update(|s| s.apply_preset(preset));
            o.screen.config.for_each_option(|option| option.forget_pending_value());
            settings::save();
        }
        preset
    })
    .flatten();
    if let Some(preset) = applied {
        let name = tr(&format!("zoomify.gui.preset.{preset}"));
        let mut toast = ModToast::new(tr("zoomify.gui.preset.toast.title"));
        toast.description = Some(Text::translate("zoomify.gui.preset.toast.description", vec![name]));
        if let Err(e) = host.add_toast(toast) {
            eprintln!("[zoomify] toast refused: {e:?}");
        }
    }
    if OPEN.with_borrow(|o| o.as_ref().is_some_and(|o| o.screen.is_closed())) {
        OPEN.set(None);
        host.mod_screen_close(MODID);
    }
}

/// "Close Minecraft": leaves the world, saving it, then quits from the title.
pub fn quit_tick(host: &mut dyn ClientHost) {
    if !QUIT.get() {
        return;
    }
    if host.local_player().is_some() {
        let _ = host.disconnect(None);
        return;
    }
    if matches!(host.request_title(TitleRequest::Quit), mod_api::NativeTitleResult::Queued) {
        QUIT.set(false);
    } else {
        let _ = host.request_title(TitleRequest::MainPage);
    }
}

/// The game closed the mod's screen: the next one starts anew.
pub fn closed() {
    OPENED_FROM_MODS.store(false, Ordering::Release);
    let _ = OPEN.try_with(|o| o.try_borrow_mut().map(|mut o| o.take()));
}
