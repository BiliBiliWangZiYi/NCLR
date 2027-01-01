//! `config/ModConfigScreen.java` and `compat/yacl/`: the YACL screen, its formula fields and
//! `math/SyntaxHighlighter.java`.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

use mod_api::text::{TextContent, TextStyle};
use mod_api::{ClientHost, Flow, Identifier, Registrar, ScreenRenderPostEvent, SettingSpec, Text};
use yacl::api::{
    AnyOption, ButtonOption, ConfigCategory, Controller, LabelOption, Opt, OptionDescription, OptionGroup,
    YaclOption, YetAnotherConfigLib,
};
use yacl::controllers::{
    CyclingListController, DoubleSliderController, IntegerSliderController, StringControllerElement,
    StringSource, TickBoxController, Widget,
};
use yacl::gfx::{Cx, Dim};
use yacl::gui::{ScreenOverrides, YaclScreen};

use crate::config::{self, ACTIVATION, Config, KINETIC, ServerConfig};
use crate::{MOD_ID, state};

const PREFIX: &str = "config.do_a_barrel_roll";

/// What the screen edits: the client config and, where the server allows, its config.
struct Edit {
    config: Config,
    server: Option<ServerConfig>,
}

type Shared = Rc<RefCell<Edit>>;

/// Options whose availability follows the server (`Dependable`).
#[derive(Default)]
struct Dependent {
    thrusting: Vec<Rc<dyn AnyOption>>,
    disabling: Vec<Rc<dyn AnyOption>>,
}

fn tr(key: String) -> Text {
    Text::translate(key, vec![])
}

fn text(category: &str, key: &str) -> Text {
    tr(format!("{PREFIX}.{category}.{key}"))
}

fn top(key: &str) -> Text {
    tr(format!("{PREFIX}.{key}"))
}

fn colour(t: Text, colour: &str) -> Text {
    yacl::gfx::colored(t, colour)
}

fn keybind(id: &str) -> Text {
    Text::new(TextContent::Keybind(format!("key.do_a_barrel_roll.{id}")))
}

fn image(category: &str, key: &str) -> Option<Identifier> {
    Identifier::parse(&format!("{MOD_ID}:textures/gui/config/images/{category}/{key}.png")).ok()
}

fn description(lines: Vec<Text>, picture: Option<Identifier>) -> OptionDescription {
    let builder = OptionDescription::create_builder().text(lines);
    match picture {
        Some(id) => builder.image(id, 480, 275),
        None => builder,
    }
    .build()
}

/// `getOption(..)` with a binding into `Edit`.
fn option<T: Clone + PartialEq + 'static>(
    edit: &Shared,
    name: Text,
    about: OptionDescription,
    default: T,
    get: impl Fn(&Edit) -> T + 'static,
    set: impl Fn(&mut Edit, T) + 'static,
    controller: impl Controller<T> + 'static,
) -> Rc<dyn AnyOption> {
    let (read, write) = (edit.clone(), edit.clone());
    YaclOption::create_builder()
        .name(name)
        .description(about)
        .binding(default, move || get(&read.borrow()), move |v| set(&mut write.borrow_mut(), v))
        .controller(controller)
        .build()
        .any()
}

/// An option of the client config: `category.key`, with its description and picture if asked.
macro_rules! client {
    ($edit:expr, $category:literal, $key:literal, $described:expr, $pictured:expr, $($field:ident).+, $controller:expr) => {{
        let lines = if $described { vec![text($category, concat!($key, ".description"))] } else { Vec::new() };
        let picture = if $pictured { image($category, $key) } else { None };
        option(
            $edit,
            text($category, $key),
            description(lines, picture),
            Config::default().$($field).+,
            |e| e.config.$($field).+,
            |e, v| e.config.$($field).+ = v,
            $controller,
        )
    }};
}

fn slider(min: f64, max: f64, step: f64) -> DoubleSliderController {
    DoubleSliderController::create(min, max, step)
}

fn group(name: Text, options: Vec<Rc<dyn AnyOption>>, collapsed: bool, about: Option<Text>) -> yacl::api::Group {
    let mut builder = OptionGroup::create_builder().name(name).collapsed(collapsed).options(options);
    if let Some(about) = about {
        builder = builder.description(description(vec![about], None));
    }
    builder.build()
}

fn label(category: &str, key: &str) -> Rc<dyn AnyOption> {
    LabelOption::create(text(category, key)).any()
}

/// `ExpressionParserController`.
struct FormulaSource(Rc<dyn Opt<String>>);

impl StringSource for FormulaSource {
    fn get_string(&self) -> String {
        self.0.pending_value()
    }
    fn set_from_string(&self, value: &str) {
        self.0.request_set(value.into());
    }
    fn format_value(&self) -> Text {
        highlight(&self.0.pending_value())
    }
    fn value_color(&self) -> Option<u32> {
        crate::expr::parse(&self.0.pending_value()).is_err().then_some(0xFFFF_5555)
    }
}

struct FormulaController;

impl Controller<String> for FormulaController {
    fn format(&self, option: &dyn Opt<String>) -> Text {
        highlight(&option.pending_value())
    }
    fn provide_widget(self: Rc<Self>, option: Rc<dyn Opt<String>>, cx: &Cx, dim: Dim) -> Box<dyn Widget> {
        Box::new(StringControllerElement::new(cx, option.clone(), Box::new(FormulaSource(option)), dim, true))
    }
}

fn formula(edit: &Shared, category: &'static str, key: &'static str, index: usize) -> Rc<dyn AnyOption> {
    let (read, write) = (edit.clone(), edit.clone());
    YaclOption::create_builder()
        .name(text(category, key))
        .description_function(move |source: String| {
            let error = crate::expr::parse(&source).err().unwrap_or_default();
            let lines = vec![
                text(category, &format!("{key}.description"))
                    .append(Text::literal("\n\n"))
                    .append(colour(Text::literal(error), "red")),
            ];
            description(lines, None)
        })
        .binding(
            config::FORMULAS[index].to_owned(),
            move || read.borrow().config.formulas[index].clone(),
            move |v| write.borrow_mut().config.formulas[index] = v,
        )
        .controller(FormulaController)
        .build()
        .any()
}

/// `SyntaxHighlighter.highlightText`.
pub fn highlight(source: &str) -> Text {
    let c: Vec<char> = source.chars().collect();
    let at = |i: usize| c.get(i).copied().unwrap_or('\0');
    let operator = |x: char| matches!(x, '+' | '-' | '*' | '/' | '^');
    let scope = |x: char| matches!(x, ',' | '(' | ')');
    let after_operator = |mut i: usize| {
        while i > 0 {
            i -= 1;
            if operator(at(i)) || scope(at(i)) {
                return true;
            }
            if !at(i).is_whitespace() {
                break;
            }
        }
        false
    };
    let mut out = Text::literal("");
    let mut push = |s: String, colour_name: Option<&str>| {
        let t = Text::literal(s);
        let t = match colour_name {
            Some(name) => colour(t, name),
            None => t,
        };
        out = std::mem::replace(&mut out, Text::literal("")).append(t);
    };
    let mut i = 0;
    while i < c.len() {
        let x = c[i];
        if x == '$' {
            push("$".into(), None);
            i += 1;
            while at(i).is_ascii_alphabetic() || at(i) == '_' {
                push(at(i).into(), Some("green"));
                i += 1;
            }
        } else if x == '-' || x == '+' {
            let kind = if at(i + 1).is_ascii_digit() && after_operator(i) {
                "aqua"
            } else if at(i + 1).is_ascii_alphabetic() && after_operator(i) {
                "yellow"
            } else {
                "light_purple"
            };
            push(x.into(), Some(kind));
            i += 1;
        } else if x.is_ascii_digit() || x == '.' {
            push(x.into(), Some("aqua"));
            i += 1;
        } else if x.is_ascii_alphabetic() {
            let mut word = String::new();
            while at(i).is_ascii_alphabetic() || at(i) == '_' {
                word.push(at(i));
                i += 1;
            }
            let function = matches!(
                word.as_str(),
                "sqrt" | "sin" | "cos" | "tan" | "asin" | "acos" | "atan" | "abs" | "exp" | "ceil" | "floor"
                    | "log" | "round" | "randint" | "min" | "max"
            );
            let kind = if function && at(i) == '(' {
                "yellow"
            } else if matches!(word.as_str(), "PI" | "E" | "TO_RAD" | "TO_DEG") {
                "#FFA500"
            } else {
                "red"
            };
            push(word, Some(kind));
        } else if operator(x) {
            push(x.into(), Some("light_purple"));
            i += 1;
        } else {
            // Brackets, commas and white space keep the field's colour. Java would loop for
            // ever on anything else; it is shown as it is.
            push(x.into(), None);
            i += 1;
        }
    }
    let _ = TextStyle::default();
    out
}

fn mode_line(prefix: &str, value: &str) -> Text {
    tr(format!("{PREFIX}.{prefix}.{}", value.to_lowercase()))
}

/// An enum option whose description follows the value.
fn enumeration(
    edit: &Shared,
    category: &'static str,
    key: &'static str,
    values: &'static [&'static str],
    default: &'static str,
    get: fn(&Edit) -> String,
    set: fn(&mut Edit, String),
) -> Rc<dyn AnyOption> {
    let (read, write) = (edit.clone(), edit.clone());
    YaclOption::create_builder()
        .name(text(category, key))
        .description_function(move |value: String| {
            let all = text(category, &format!("{key}.description"))
                .append(tr(format!("{PREFIX}.{category}.{key}.description.{}", value.to_lowercase())));
            description(vec![all], None)
        })
        .binding(default.to_owned(), move || get(&read.borrow()), move |v| set(&mut write.borrow_mut(), v))
        .controller(CyclingListController::create(values.iter().map(|v| (*v).to_owned()), move |v: &String| {
            mode_line(&format!("{category}.{key}"), v)
        }))
        .build()
        .any()
}

fn create(in_world: bool) -> (YetAnotherConfigLib, Dependent) {
    let (edit, thrusting_allowed, disabling_allowed) = {
        let s = state();
        // In a world, the synced config; otherwise this game's own.
        let server = if in_world { s.handshake.and_then(|h| h.full) } else { Some(s.local_server) };
        let thrusting = s.handshake.map_or(!in_world, |h| h.allow_thrusting);
        let edit = Edit { config: s.config.clone(), server };
        (Rc::new(RefCell::new(edit)), thrusting, !s.force_enabled())
    };
    let e = &edit;
    let mut dependent = Dependent::default();

    let mod_enabled = option(
        e,
        text("general", "mod_enabled"),
        description(
            vec![Text::translate(format!("{PREFIX}.general.mod_enabled.description"), vec![keybind("toggle_enabled")])],
            None,
        ),
        true,
        |e| e.config.mod_enabled,
        |e, v| e.config.mod_enabled = v,
        TickBoxController::create(),
    );
    mod_enabled.set_available(disabling_allowed);
    dependent.disabling.push(mod_enabled.clone());

    let controls = vec![
        client!(e, "controls", "switch_roll_and_yaw", true, false, switch_roll_and_yaw, TickBoxController::create()),
        client!(e, "controls", "invert_pitch", true, false, invert_pitch, TickBoxController::create()),
        client!(e, "controls", "momentum_based_mouse", true, false, momentum_based_mouse, TickBoxController::create()),
        client!(e, "controls", "momentum_mouse_deadzone", true, false, momentum_mouse_deadzone, slider(0.0, 1.0, 0.01)),
        enumeration(e, "controls", "activation_behaviour", &ACTIVATION, "VANILLA", |e| e.config.activation_behaviour.clone(), |e, v| {
            e.config.activation_behaviour = v
        }),
        client!(e, "controls", "disable_when_submerged", true, false, disable_when_submerged, TickBoxController::create()),
    ];
    let hud = vec![
        client!(e, "hud", "show_horizon", true, true, show_horizon, TickBoxController::create()),
        client!(e, "controls", "show_momentum_widget", true, true, show_momentum_widget, TickBoxController::create()),
    ];
    let banking = vec![
        client!(e, "banking", "enable_banking", true, false, enable_banking, TickBoxController::create()),
        client!(e, "banking", "banking_strength", false, false, banking_strength, slider(0.0, 100.0, 1.0)),
        client!(e, "banking", "simulate_control_surface_efficacy", true, false, simulate_control_surface_efficacy, TickBoxController::create()),
        client!(e, "banking", "automatic_righting", true, false, automatic_righting, TickBoxController::create()),
        client!(e, "banking", "righting_strength", false, false, righting_strength, slider(0.0, 100.0, 1.0)),
    ];
    let enable_thrust = option(
        e,
        text("thrust", "enable_thrust"),
        description(
            vec![Text::translate(format!("{PREFIX}.thrust.enable_thrust.description"), vec![keybind("thrust_forward")])],
            None,
        ),
        false,
        |e| e.config.enable_thrust,
        |e, v| e.config.enable_thrust = v,
        TickBoxController::create(),
    );
    let thrust = vec![
        enable_thrust,
        client!(e, "thrust", "max_thrust", true, false, max_thrust, slider(0.1, 10.0, 0.1)),
        client!(e, "thrust", "thrust_acceleration", true, false, thrust_acceleration, slider(0.1, 1.0, 0.1)),
        client!(e, "thrust", "thrust_particles", false, false, thrust_particles, TickBoxController::create()),
    ];
    for o in &thrust {
        o.set_available(thrusting_allowed);
        dependent.thrusting.push(o.clone());
    }
    let misc = vec![client!(e, "misc", "enable_easter_eggs", false, false, enable_easter_eggs, TickBoxController::create())];

    let general = ConfigCategory::create_builder()
        .name(top("general"))
        .option(mod_enabled)
        .group(group(top("controls"), controls, false, None))
        .group(group(top("hud"), hud, false, None))
        .group(group(top("banking"), banking, false, None))
        .group(group(top("thrust"), thrust, true, None))
        .group(group(top("misc"), misc, false, None))
        .build();

    let smoothing = vec![
        client!(e, "smoothing", "smoothing_pitch", false, false, camera_smoothing.pitch, slider(0.0, 5.0, 0.1)),
        client!(e, "smoothing", "smoothing_yaw", false, false, camera_smoothing.yaw, slider(0.0, 5.0, 0.1)),
        client!(e, "smoothing", "smoothing_roll", false, false, camera_smoothing.roll, slider(0.0, 5.0, 0.1)),
    ];
    let desktop = vec![
        client!(e, "desktop", "pitch", false, false, desktop.pitch, slider(0.1, 10.0, 0.1)),
        client!(e, "desktop", "yaw", false, false, desktop.yaw, slider(0.1, 10.0, 0.1)),
        client!(e, "desktop", "roll", false, false, desktop.roll, slider(0.1, 10.0, 0.1)),
    ];
    let controller = vec![
        client!(e, "controller", "pitch", false, false, controller.pitch, slider(0.1, 10.0, 0.1)),
        client!(e, "controller", "yaw", false, false, controller.yaw, slider(0.1, 10.0, 0.1)),
        client!(e, "controller", "roll", false, false, controller.roll, slider(0.1, 10.0, 0.1)),
    ];
    let sensitivity = ConfigCategory::create_builder()
        .name(top("sensitivity"))
        .group(group(top("smoothing"), smoothing, false, None))
        .group(group(top("desktop"), desktop, false, None))
        // Collapsed without controlify or midnightcontrols.
        .group(group(top("controller"), controller, true, Some(top("controller.description"))))
        .build();

    let help = ButtonOption::create_builder()
        .name(text("documentation", "get_help"))
        .text(text("documentation", "get_help.text"))
        .action(|cx, _| {
            let _ = (&cx.host, "https://discord.gg/WcYsDDQtyR");
        })
        .build()
        .any();
    let advanced = ConfigCategory::create_builder()
        .name(top("advanced"))
        .option(label("advanced", "description"))
        .group(group(
            top("banking_math"),
            vec![formula(e, "banking_math", "banking_x_formula", 0), formula(e, "banking_math", "banking_y_formula", 1)],
            false,
            None,
        ))
        .group(group(
            top("control_surface_efficacy"),
            vec![
                formula(e, "control_surface_efficacy", "elevator", 2),
                formula(e, "control_surface_efficacy", "aileron", 3),
                formula(e, "control_surface_efficacy", "rudder", 4),
            ],
            false,
            None,
        ))
        .group(group(top("documentation"), vec![label("documentation", "description"), help], false, None))
        .group(group(top("variables_documentation"), vec![label("variables_documentation", "description")], true, None))
        .group(group(top("functions_documentation"), vec![label("functions_documentation", "description")], true, None))
        .group(group(top("constants_documentation"), vec![label("constants_documentation", "description")], true, None))
        .build();

    let mut library = YetAnotherConfigLib::create_builder()
        .title(top("title"))
        .category(general)
        .category(sensitivity)
        .category(advanced);

    let server = edit.borrow().server;
    if server.is_some() {
        let d = ServerConfig::DEFAULT;
        macro_rules! server {
            ($category:literal, $key:literal, $field:ident, $controller:expr) => {
                option(
                    e,
                    text($category, $key),
                    description(vec![text($category, concat!($key, ".description"))], None),
                    d.$field,
                    |e| e.server.map_or(ServerConfig::DEFAULT.$field, |s| s.$field),
                    |e, v| {
                        if let Some(s) = e.server.as_mut() {
                            s.$field = v;
                        }
                    },
                    $controller,
                )
            };
        }
        let kinetic = enumeration(
            e,
            "gameplay",
            "kinetic_damage",
            &KINETIC,
            KINETIC[d.kinetic_damage],
            |e| KINETIC[e.server.map_or(0, |s| s.kinetic_damage)].to_owned(),
            |e, v| {
                if let (Some(s), Some(i)) = (e.server.as_mut(), KINETIC.iter().position(|k| *k == v)) {
                    s.kinetic_damage = i;
                }
            },
        );
        let category = ConfigCategory::create_builder()
            .name(top("server"))
            .option(label("server", "description"))
            .option(server!("server", "force_enabled", force_enabled, TickBoxController::create()))
            .option(server!("server", "force_installed", force_installed, TickBoxController::create()))
            .option(server!("server", "installed_timeout", installed_timeout, IntegerSliderController::create(0, 100, 1)))
            .group(group(
                top("gameplay"),
                vec![server!("gameplay", "allow_thrusting", allow_thrusting, TickBoxController::create()), kinetic],
                false,
                None,
            ))
            .build();
        library = library.category(category);
    }

    let saved = edit.clone();
    let library = library
        .save(move || {
            let edit = saved.borrow();
            let mut s = state();
            s.config = edit.config.clone();
            config::save(&s.config);
            if let Some(server) = edit.server {
                if !in_world {
                    // Java keeps this in memory; the file is written when a world next saves it.
                    s.local_server = server;
                } else if s.handshake.is_some() {
                    s.send_server_config(server);
                }
            }
        })
        .build();
    (library, dependent)
}

struct Overrides;
impl ScreenOverrides for Overrides {}

struct Shown {
    screen: YaclScreen,
    dependent: Dependent,
}

thread_local!(static SCREEN: RefCell<Option<Shown>> = const { RefCell::new(None) });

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
    if let Err(e) = r.register_setting(SettingSpec::toggle("config_screen", format!("{PREFIX}.title"), true)) {
        eprintln!("[{MOD_ID}] WARN Failed to register the config button: {e:?}");
    }
}

/// The `open_config` key.
pub fn open(host: &mut dyn ClientHost) {
    if !host.mod_screen_open(MOD_ID) {
        eprintln!("[{MOD_ID}] WARN the config screen could not open");
    }
}

fn with_screen<R>(host: &dyn ClientHost, f: impl FnOnce(&mut YaclScreen) -> R) -> Option<R> {
    if host.mod_screen() != Some(MOD_ID) {
        return None;
    }
    SCREEN.with_borrow_mut(|shown| {
        let shown = shown.get_or_insert_with(|| {
            let (library, dependent) = create(host.local_player().is_some());
            Shown { screen: YaclScreen::new(library, Rc::new(Overrides)), dependent }
        });
        Some(f(&mut shown.screen))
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

pub fn input(host: &dyn ClientHost, f: impl FnOnce(&mut YaclScreen)) -> Flow {
    match with_screen(host, f) {
        Some(()) => Flow::Cancel,
        None => Flow::Continue,
    }
}

pub fn tick(host: &dyn ClientHost) {
    with_screen(host, |s| s.tick(host));
    // The server config can change under the screen.
    let (thrusting, disabling) = {
        let s = state();
        (s.handshake.map(|h| h.allow_thrusting), !s.force_enabled())
    };
    SCREEN.with_borrow(|shown| {
        let Some(shown) = shown else { return };
        if let Some(thrusting) = thrusting {
            shown.dependent.thrusting.iter().for_each(|o| o.set_available(thrusting));
        }
        shown.dependent.disabling.iter().for_each(|o| o.set_available(disabling));
    });
}

/// Each frame: the screen closes once done.
pub fn frame(host: &mut dyn ClientHost) {
    if SCREEN.with_borrow(|s| s.as_ref().is_some_and(|s| s.screen.is_closed())) {
        SCREEN.set(None);
        host.mod_screen_close(MOD_ID);
    } else if host.mod_screen() != Some(MOD_ID) {
        SCREEN.set(None);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn highlighting_keeps_the_text() {
        for source in crate::config::FORMULAS {
            assert_eq!(super::highlight(source).plain(), source);
        }
    }
}
