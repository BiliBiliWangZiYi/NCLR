//! `config/ConfigHelper.java`: the settings screen, opened from the mod's entry in Options > Mods.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

use mod_api::{ClientHost, Flow, Registrar, ScreenRenderPostEvent, SettingSpec, Text};
use yacl::api::{
    Controller,
    AnyOption, ConfigCategory, OptionDescription, YaclOption, YetAnotherConfigLib,
};
use yacl::controllers::{CyclingListController, IntegerSliderController, TickBoxController};
use yacl::gui::{ScreenOverrides, YaclScreen};

use crate::MOD_ID;
use crate::config::{Config, IMAGE, TEXT};

type State = Rc<RefCell<Config>>;

fn tr(key: &str) -> Text {
    Text::translate(key.to_owned(), vec![])
}

fn option<T: Clone + PartialEq + 'static>(
    state: &State,
    key: &str,
    default: T,
    get: fn(&Config) -> T,
    set: fn(&mut Config, T),
    controller: impl Controller<T> + 'static,
) -> Rc<dyn AnyOption> {
    let (read, write) = (state.clone(), state.clone());
    YaclOption::create_builder()
        .name(tr(&format!("chatshot.{key}")))
        .description(
            OptionDescription::create_builder().text(vec![tr(&format!("chatshot.{key}.description"))]).build(),
        )
        .binding(default, move || get(&read.borrow()), move |v| set(&mut write.borrow_mut(), v))
        .controller(controller)
        .build()
        .any()
}

fn action(
    state: &State,
    key: &str,
    default: &'static str,
    get: fn(&Config) -> &'static str,
    set: fn(&mut Config, &'static str),
) -> Rc<dyn AnyOption> {
    let controller = CyclingListController::create([TEXT, IMAGE].into_iter(), |v: &&'static str| {
        tr(&format!("chatshot.copyOption.{}", v.to_lowercase()))
    });
    option(state, key, default, get, set, controller)
}

fn create() -> YetAnotherConfigLib {
    let state: State = Rc::new(RefCell::new(crate::config()));
    let s = &state;
    let d = Config::default();
    let category = ConfigCategory::create_builder()
        .name(tr("chatshot.config"))
        .option(option(s, "tooltip", d.tooltip, |c| c.tooltip, |c, v| c.tooltip = v, TickBoxController::create()))
        .option(option(s, "saveImage", d.save_image, |c| c.save_image, |c, v| c.save_image = v, TickBoxController::create()))
        .option(option(
            s,
            "copyMessage",
            d.show_copy_message,
            |c| c.show_copy_message,
            |c, v| c.show_copy_message = v,
            TickBoxController::create(),
        ))
        .option(action(s, "clickAction", d.click_action, |c| c.click_action, |c, v| c.click_action = v))
        .option(action(s, "shiftClickAction", d.shift_click_action, |c| c.shift_click_action, |c, v| c.shift_click_action = v))
        .option(option(s, "shadow", d.shadow, |c| c.shadow, |c, v| c.shadow = v, TickBoxController::create()))
        .option(option(s, "scale", d.scale, |c| c.scale, |c, v| c.scale = v, IntegerSliderController::create(1, 10, 1)))
        .build();
    let saved = state.clone();
    YetAnotherConfigLib::create_builder()
        .title(tr("chatshot.config"))
        .category(category)
        .save(move || crate::set_config(saved.borrow().clone()))
        .build()
}

struct Overrides;
impl ScreenOverrides for Overrides {}

thread_local!(static SCREEN: RefCell<Option<YaclScreen>> = const { RefCell::new(None) });

/// The screen was opened from the mod's entry in Options > Mods, and closes back to it.
static OPENED_FROM_MODS: AtomicBool = AtomicBool::new(false);

pub fn opened_from_mods_page() {
    OPENED_FROM_MODS.store(true, Ordering::Release);
}

pub fn take_opened_from_mods_page() -> bool {
    OPENED_FROM_MODS.swap(false, Ordering::AcqRel)
}

pub fn register(r: &mut dyn Registrar) {
    if let Err(e) = r.register_setting(SettingSpec::toggle("config_screen", "chatshot.config".to_owned(), true)) {
        eprintln!("[ChatShot] WARN Failed to register the config button: {e:?}");
    }
}

fn with_screen<R>(host: &dyn ClientHost, f: impl FnOnce(&mut YaclScreen) -> R) -> Option<R> {
    if host.mod_screen().as_deref() != Some(MOD_ID) {
        return None;
    }
    SCREEN.with_borrow_mut(|screen| Some(f(screen.get_or_insert_with(|| YaclScreen::new(create(), Rc::new(Overrides))))))
}

pub fn render(host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
    let mouse = event.screen.mouse;
    let in_world = host.local_player().is_some();
    with_screen(host, |s| {
        let ticks = event.draw.game_time_delta_ticks();
        s.render(host, event.draw, mouse, ticks, in_world);
    });
}

pub fn input(host: &dyn ClientHost, f: impl FnOnce(&mut YaclScreen)) -> Flow {
    match with_screen(host, f) {
        Some(()) => Flow::Cancel,
        None => Flow::Continue,
    }
}

pub fn tick(host: &dyn ClientHost) {
    with_screen(host, |s| s.tick(host));
}

/// The screen closes once done.
pub fn frame(host: &mut dyn ClientHost) {
    if SCREEN.with_borrow(|s| s.as_ref().is_some_and(YaclScreen::is_closed)) {
        SCREEN.set(None);
        host.mod_screen_close(MOD_ID);
    } else if host.mod_screen().as_deref() != Some(MOD_ID) {
        SCREEN.set(None);
    }
}
