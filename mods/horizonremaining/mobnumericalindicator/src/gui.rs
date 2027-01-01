//! `config/ModConfigScreen` and `ModMenuIntegration`: the YACL screen.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

use mod_api::{ClientHost, Flow, Registrar, ScreenRenderPostEvent, SettingSpec, Text};
use yacl::api::{AnyOption, ConfigCategory, OptionDescription, YaclOption, YetAnotherConfigLib};
use yacl::controllers::{BooleanController, IntegerSliderController};
use yacl::gui::{ScreenOverrides, YaclScreen};

use crate::config::{self, Config};
use crate::MODID;

struct Plain;
impl ScreenOverrides for Plain {}

fn tr(key: &str) -> Text {
    Text::translate(format!("{MODID}.config.{key}"), vec![])
}

fn about(key: &str) -> OptionDescription {
    OptionDescription::of([tr(&format!("{key}.tooltip"))])
}

type ShowAlways = Rc<RefCell<Option<Rc<YaclOption<bool>>>>>;

/// One of the three conditions: turning the last one off turns "Show Always" on.
fn condition(
    key: &str,
    field: fn(&mut Config) -> &mut bool,
    others: fn(&Config) -> bool,
    always: ShowAlways,
) -> Rc<YaclOption<bool>> {
    YaclOption::create_builder()
        .name(tr(key))
        .description(about(key))
        .binding(
            true,
            move || *field(&mut config::get()),
            move |value| {
                config::update(|c| *field(c) = value);
                let c = config::get();
                if !value && !others(&c) && !c.show_always {
                    config::update(|c| c.show_always = true);
                    if let Some(option) = always.borrow().as_ref() {
                        option.request_set(true);
                    }
                }
            },
        )
        .controller(BooleanController::create())
        .build()
}

fn flag(key: &str, default: bool, field: fn(&mut Config) -> &mut bool) -> Rc<YaclOption<bool>> {
    YaclOption::create_builder()
        .name(tr(key))
        .description(about(key))
        .binding(default, move || *field(&mut config::get()), move |value| config::update(|c| *field(c) = value))
        .controller(BooleanController::create())
        .build()
}

fn slider(
    key: &str,
    default: i32,
    range: (i32, i32),
    get: fn(&Config) -> i32,
    set: fn(&mut Config, i32),
    format: fn(i32) -> String,
) -> Rc<YaclOption<i32>> {
    YaclOption::create_builder()
        .name(tr(key))
        .description(about(key))
        .binding(default, move || get(&config::get()), move |value| config::update(|c| set(c, value)))
        .controller(
            IntegerSliderController::create(range.0, range.1, 1).format_value(move |v| Text::literal(format(v))),
        )
        .build()
}

fn create(save: impl Fn() + 'static) -> YetAnotherConfigLib {
    let always: ShowAlways = Rc::default();
    let aggressive = condition(
        "show_when_aggressive",
        |c| &mut c.show_when_aggressive,
        |c| c.show_when_damaged || c.show_when_looked_at,
        always.clone(),
    );
    let damaged = condition(
        "show_when_damaged",
        |c| &mut c.show_when_damaged,
        |c| c.show_when_aggressive || c.show_when_looked_at,
        always.clone(),
    );
    let looked_at = condition(
        "show_when_looked_at",
        |c| &mut c.show_when_looked_at,
        |c| c.show_when_aggressive || c.show_when_damaged,
        always.clone(),
    );
    let conditions = [aggressive.clone(), damaged.clone(), looked_at.clone()];
    let show_always = YaclOption::create_builder()
        .name(tr("show_always"))
        .description(about("show_always"))
        .binding(false, || config::get().show_always, {
            let conditions = conditions.clone();
            move |value| {
                config::update(|c| c.show_always = value);
                for option in &conditions {
                    option.set_available(!value);
                }
            }
        })
        .controller(BooleanController::create())
        .listener(move |_, value| {
            for option in &conditions {
                option.set_available(!value);
            }
        })
        .build();
    *always.borrow_mut() = Some(show_always.clone());
    let display = ConfigCategory::create_builder()
        .name(tr("category.display"))
        .option(show_always.any())
        .option(aggressive.any())
        .option(damaged.any())
        .option(looked_at.any())
        .option(flag("show_when_invisible", false, |c| &mut c.show_when_invisible).any())
        .option(flag("show_armor_at_zero", false, |c| &mut c.show_armor_at_zero).any())
        .build();
    let appearance = ConfigCategory::create_builder()
        .name(tr("category.appearance"))
        .option(flag("show_text_shadow", true, |c| &mut c.show_text_shadow).any())
        .option(
            slider("y_offset", 0, (-10, 10), |c| c.y_offset, |c, v| c.y_offset = v, |v| {
                if v > 0 { format!("+{v}") } else { v.to_string() }
            })
            .any(),
        )
        .option(
            slider(
                "scale",
                100,
                (25, 200),
                |c| (c.scale * 100.0 + 0.5).floor() as i32,
                |c, v| c.scale = v as f32 / 100.0,
                |v| format!("{v}%"),
            )
            .any(),
        )
        .option(
            slider("max_distance", 16, (4, 64), |c| c.max_distance.min(64), |c, v| c.max_distance = v, |v| {
                format!("{v} blocks")
            })
            .any(),
        )
        .build();
    YetAnotherConfigLib::create_builder()
        .title(tr("title"))
        .category(display)
        .category(appearance)
        .save(save)
        .build()
}

thread_local!(static SCREEN: RefCell<Option<YaclScreen>> = const { RefCell::new(None) });
thread_local!(static SAVE_REQUESTED: Cell<bool> = const { Cell::new(false) });
/// The screen was opened from the mod's entry in Options > Mods, and closes back to it.
static OPENED_FROM_MODS: AtomicBool = AtomicBool::new(false);

pub fn opened_from_mods_page() {
    OPENED_FROM_MODS.store(true, Ordering::Release);
}

pub fn take_opened_from_mods_page() -> bool {
    OPENED_FROM_MODS.swap(false, Ordering::AcqRel)
}

/// The one setting that gives the mod's entry in Options > Mods its Config button.
pub fn register(r: &mut dyn Registrar) {
    if let Err(e) = r.register_setting(SettingSpec::toggle("config_screen", format!("{MODID}.config.title"), true)) {
        eprintln!("[mobnumericalindicator] failed to register the config button: {e:?}");
    }
}

fn is_open(host: &dyn ClientHost) -> bool {
    host.mod_screen().as_deref() == Some(MODID)
}

/// Runs `f` on the open screen, which is made when first asked for.
fn with_screen<R>(host: &dyn ClientHost, f: impl FnOnce(&mut YaclScreen) -> R) -> Option<R> {
    if !is_open(host) {
        return None;
    }
    SCREEN.with_borrow_mut(|screen| {
        let screen =
            screen.get_or_insert_with(|| YaclScreen::new(create(|| SAVE_REQUESTED.set(true)), Rc::new(Plain)));
        Some(f(screen))
    })
}

pub fn render(host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
    let mouse = event.screen.mouse;
    let in_world = host.local_player().is_some();
    with_screen(host, |s| {
        let ticks = event.draw.game_time_delta_ticks();
        s.render(host, event.draw, mouse, ticks, in_world);
    });
}

/// Hands the screen an input. The game never acts on it itself while the screen is open.
pub fn input(host: &dyn ClientHost, f: impl FnOnce(&mut YaclScreen)) -> Flow {
    match with_screen(host, f) {
        Some(()) => Flow::Cancel,
        None => Flow::Continue,
    }
}

pub fn tick(host: &dyn ClientHost) {
    if is_open(host) {
        with_screen(host, |s| s.tick(host));
    }
}

/// Writes the file after a save, and closes the screen that asked to be closed.
pub fn close_if_done(host: &mut dyn ClientHost) {
    if SAVE_REQUESTED.take() {
        config::save(host);
    }
    if SCREEN.with_borrow(|s| s.as_ref().is_some_and(YaclScreen::is_closed)) {
        SCREEN.set(None);
        host.mod_screen_close(MODID);
    }
}

/// The game closed the mod's screen: the next one starts anew.
pub fn closed() {
    OPENED_FROM_MODS.store(false, Ordering::Release);
    let _ = SCREEN.try_with(|s| s.try_borrow_mut().map(|mut s| s.take()));
}
