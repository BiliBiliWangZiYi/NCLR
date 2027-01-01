//! `ui/DroneConfigScreens.java`, `ui/DroneConfigScreen.java`, `ui/RateGraphSupport.java` and
//! `ui/hud/`: the YACL screen, its live rate graph, and the stick display.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

use mod_api::{ClientHost, DrawContext, Flow, Registrar, ScreenRenderPostEvent, SettingSpec, Text};
use yacl::api::{
    AnyOption, ButtonOption, ConfigCategory, Controller, Group, Opt, OptionDescription, OptionGroup, YaclOption,
    YetAnotherConfigLib,
};
use yacl::controllers::{BooleanController, CyclingListController, FloatFieldController, Widget, java_format};
use yacl::gfx::{Cx, Dim, Gfx};
use yacl::gui::{NoOverrides, YaclScreen};

use crate::binding::{Session, Target};
use crate::config::{CrashResetMode, DroneConfig, RateProfile};
use crate::flight::{self, Snapshot};
use crate::{MOD_ID, sim};

/// What the screen edits, and the binding under way.
struct Edit {
    config: DroneConfig,
    session: Session,
}

type Shared = Rc<RefCell<Edit>>;
type Number = Rc<YaclOption<f32>>;

fn lit(text: impl Into<String>) -> Text {
    Text::literal(text.into())
}

fn about(text: &str) -> OptionDescription {
    OptionDescription::of([lit(text)])
}

fn group(name: &str, options: Vec<Rc<dyn AnyOption>>) -> Group {
    OptionGroup::create_builder().name(lit(name)).options(options).build()
}

/// `formatFloat`.
fn format_float(value: f32, suffix: &str) -> String {
    let text = java_format(f64::from(value), if value < 1.0 { 3 } else { 2 }, false);
    if suffix.is_empty() { text } else { format!("{text} {suffix}") }
}

fn number(
    s: &Shared,
    (name, description): (&str, &str),
    get: fn(&mut DroneConfig) -> &mut f32,
    (min, max): (f32, f32),
    suffix: &'static str,
) -> Number {
    let (read, write) = (s.clone(), s.clone());
    YaclOption::create_builder()
        .name(lit(name))
        .description(about(description))
        .binding(
            *get(&mut DroneConfig::default()),
            move || *get(&mut read.borrow_mut().config),
            move |v| *get(&mut write.borrow_mut().config) = v,
        )
        .controller(FloatFieldController::create().range(min, max).format_value(move |v| lit(format_float(v, suffix))))
        .build()
}

fn toggle(s: &Shared, (name, description): (&str, &str), get: fn(&mut DroneConfig) -> &mut bool) -> Rc<dyn AnyOption> {
    let (read, write) = (s.clone(), s.clone());
    YaclOption::create_builder()
        .name(lit(name))
        .description(about(description))
        .binding(
            *get(&mut DroneConfig::default()),
            move || *get(&mut read.borrow_mut().config),
            move |v| *get(&mut write.borrow_mut().config) = v,
        )
        .controller(BooleanController::create().format_value(BooleanController::yes_no_formatter).coloured(true))
        .build()
        .any()
}

macro_rules! rate {
    ($s:expr, $name:literal, $about:literal, $section:ident.$field:ident, $min:expr, $max:expr, $suffix:literal) => {
        number($s, ($name, $about), |c| &mut c.$section.$field, ($min, $max), $suffix)
    };
}
macro_rules! number {
    ($($arg:tt)*) => { rate!($($arg)*).any() };
}
macro_rules! toggle {
    ($s:expr, $name:literal, $about:literal, $section:ident.$field:ident) => {
        toggle($s, ($name, $about), |c| &mut c.$section.$field)
    };
}

/// The game takes the new config, and it is written.
fn save(edit: &Edit) {
    let mut c = flight::get();
    c.config = edit.config.clone();
    c.config.save();
}

/// `DynamicButtonOption`: a button whose label follows the session.
fn session_button(
    s: &Shared,
    name: &str,
    description: &str,
    label: impl Fn(&Edit) -> String + 'static,
    press: impl Fn(&mut Session, &mut DroneConfig) + 'static,
) -> Rc<dyn AnyOption> {
    let (read, write) = (s.clone(), s.clone());
    ButtonOption::create_builder()
        .name(lit(name))
        .description(about(description))
        .text_supplier(move || lit(label(&read.borrow())))
        .action(move |_, _| {
            let edit = &mut *write.borrow_mut();
            press(&mut edit.session, &mut edit.config);
            if edit.session.take_config_changed() {
                save(edit);
            }
        })
        .build()
        .any()
}

fn controller_button(s: &Shared) -> Rc<dyn AnyOption> {
    session_button(
        s,
        "Controller",
        "Select the gamepad or radio controller to use for FPV flight. Choose None to fly without controller input.",
        |e| e.session.controller_label(&e.config),
        Session::cycle,
    )
}

fn binding(s: &Shared, name: &str, description: &str, target: Target) -> Rc<dyn AnyOption> {
    session_button(
        s,
        name,
        description,
        move |e| e.session.binding_label(target, &e.config),
        move |session, config| session.start(target, config),
    )
}

fn crash_reset_mode(s: &Shared) -> Rc<dyn AnyOption> {
    let (read, write) = (s.clone(), s.clone());
    YaclOption::create_builder()
        .name(lit("Crash Reset Mode"))
        .description(about("Choose what happens after a crash: leave FPV, respawn at the last checkpoint, or ignore collisions."))
        .binding(
            CrashResetMode::ExitToPlayer,
            move || read.borrow().config.crash.crash_reset_mode,
            move |v| write.borrow_mut().config.crash.crash_reset_mode = v,
        )
        .controller(CyclingListController::create(CrashResetMode::ALL, |v: &CrashResetMode| lit(v.label())))
        .build()
        .any()
}

fn controller_category(s: &Shared) -> ConfigCategory {
    ConfigCategory::create_builder()
        .name(lit("Controller"))
        .tooltip([lit("Choose a controller, bind sticks and buttons, and fix inverted inputs.")])
        .group(group("Controller Selection", vec![
            controller_button(s),
        ]))
        .group(group("Flight Buttons", vec![
            binding(s, "Arm Drone", "Starts the motors and lets throttle control the drone.", Target::Arm),
            binding(s, "Disarm Drone", "Stops the motors but keeps camera detached.", Target::Disarm),
            binding(s, "Reset", "Exit to the player camera. Also used for post-crash reset when configured.", Target::Reset),
        ]))
        .group(group("Flight Sticks", vec![
            binding(s, "Throttle", "Controls climb and motor power. Move the throttle stick through its full range to bind and calibrate it.", Target::Throttle),
            binding(s, "Yaw", "Turns the drone left or right. Move the yaw stick through its full range to bind and calibrate it.", Target::Yaw),
            binding(s, "Pitch", "Tilts the camera nose down or up for forward and backward movement. Move the pitch stick through its full range to bind and calibrate it.", Target::Pitch),
            binding(s, "Roll", "Tilts the drone left or right. Move the roll stick through its full range to bind and calibrate it.", Target::Roll),
        ]))
        .group(group("Stick Direction", vec![
            toggle!(s, "Invert Throttle", "Flip throttle if pushing the stick up lowers power instead of raising it.", controller.invert_throttle),
            toggle!(s, "Invert Yaw", "Flip yaw if left and right turns feel backward.", controller.invert_yaw),
            toggle!(s, "Invert Pitch", "Flip pitch if pushing forward tilts the drone the wrong way.", controller.invert_pitch),
            toggle!(s, "Invert Roll", "Flip roll if left and right tilt feel backward.", controller.invert_roll),
            number!(s, "Stick Deadzone", "Ignores small stick movement near center to stop drift. Raise it if the drone moves when sticks are centered.", controller.deadzone, 0.0, 0.95, ""),
            toggle!(s, "In-flight Camera Angle Adjust", "Lets controller input change camera angle while flying.", controller.allow_in_flight_camera_angle_adjust),
        ]))
        .build()
}

fn craft_category(s: &Shared) -> ConfigCategory {
    ConfigCategory::create_builder()
        .name(lit("Drone Feel"))
        .tooltip([lit("Main flight feel: camera angle, throttle, power, weight, drag, and response.")])
        .group(group("Camera and Throttle", vec![
            number!(s, "Camera Angle", "Tilts the FPV camera upward. Higher angles are better for fast forward flight; lower angles are easier for slow flying.", craft.camera_angle_deg, -90.0, 90.0, "deg"),
            number!(s, "Hover Throttle Point", "Sets where the throttle stick feels centered around hover. Lower values put hover lower on the stick.", throttle.throttle_mid, 0.15, 0.85, ""),
            number!(s, "Throttle Expo", "Softens throttle around the hover point for smoother height control.", throttle.throttle_expo, 0.0, 1.0, ""),
            toggle!(s, "3D Mode", "Centers throttle at zero thrust. Above center climbs; below center produces reverse thrust downward.", throttle.three_d_mode),
        ]))
        .group(group("Power and Weight", vec![
            number!(s, "Power", "Controls how much thrust the drone has compared with its weight. Higher values climb faster and recover from dives sooner.", craft.thrust_to_weight, 0.0, f32::MAX, ""),
            number!(s, "Gravity", "How fast the drone falls, independent of thrust. Raise it to cut the floaty feel and drop faster; lower it for moon-like flight. Higher gravity also pushes the hover point higher on the stick. (Earth = 9.81)", craft.gravity, 0.0, f32::MAX, "m/s2"),
            number!(s, "Weight", "Changes how heavy the drone feels. Heavier drones carry momentum longer and need more room to stop.", craft.mass_kg, 0.0, f32::MAX, "kg"),
            number!(s, "Motor Spool Up Time", "How long motors take to reach higher power. Lower values make throttle punchier.", craft.motor_spool_up_seconds, 0.0, f32::MAX, "s"),
            number!(s, "Motor Spool Down Time", "How long motors take to reduce power. Higher values make drops and throttle cuts feel softer.", craft.motor_spool_down_seconds, 0.0, f32::MAX, "s"),
        ]))
        .group(group("Rotation Response", vec![
            number!(s, "Roll Response Time", "How quickly the drone reaches the requested roll rate. Lower values feel sharper.", craft.roll_response_seconds, 0.0, f32::MAX, "s"),
            number!(s, "Pitch Response Time", "How quickly the drone reaches the requested pitch rate. Lower values feel sharper.", craft.pitch_response_seconds, 0.0, f32::MAX, "s"),
            number!(s, "Yaw Response Time", "How quickly the drone reaches the requested yaw rate. Lower values feel sharper.", craft.yaw_response_seconds, 0.0, f32::MAX, "s"),
        ]))
        .group(group("Drag", vec![
            number!(s, "Forward Drag", "Air resistance while moving forward or backward. Higher values slow forward flight more quickly.", craft.forward_drag, 0.0, f32::MAX, ""),
            number!(s, "Side Drag", "Air resistance while sliding sideways. Higher values make side movement bleed off faster.", craft.side_drag, 0.0, f32::MAX, ""),
            number!(s, "Vertical Drag", "Air resistance while climbing or falling. Higher values make vertical speed settle faster.", craft.vertical_drag, 0.0, f32::MAX, ""),
        ]))
        .build()
}

fn realism_category(s: &Shared) -> ConfigCategory {
    ConfigCategory::create_builder()
        .name(lit("Realism and Crashes"))
        .tooltip([lit("Optional realism effects and what happens when the drone hits something.")])
        .group(group("Realism", vec![
            number!(s, "Battery Sag Strength", "Reduces available power during hard throttle, like a real battery under load.", realism.battery_sag_strength, 0.0, 1.0, ""),
            number!(s, "Maximum Sag Power Loss", "Caps how much power battery sag can remove. Lower values keep the drone more consistent.", realism.battery_sag_max_loss, 0.0, 0.35, ""),
            number!(s, "Sag Recovery Time", "How long power takes to recover after heavy throttle use.", realism.sag_recovery_seconds, 0.0, f32::MAX, "s"),
            number!(s, "Prop Wash on Descent", "Adds wobble when dropping through disturbed air. Raise it for more real FPV turbulence.", realism.descent_wash_strength, 0.0, 1.0, ""),
            number!(s, "Motor Load Imperfection", "Adds small unevenness under throttle so the drone feels less perfectly digital.", realism.load_imperfection_strength, 0.0, 1.0, ""),
            toggle!(s, "Thinner Air at Altitude", "The higher you climb, the more throttle you need to keep climbing.", realism.thin_air_enabled),
            number!(s, "Max Thrust Loss at Altitude", "How much thrust thin air can remove at extreme height (around 3x the build limit). Lower is more forgiving.", realism.thin_air_max_loss, 0.0, 0.8, ""),
        ]))
        .group(group("Crashes", vec![
            number!(s, "Glancing Hit Speed", "Impacts below this speed are treated as light bumps instead of full crashes.", crash.low_speed_glance_threshold, 0.0, f32::MAX, "m/s"),
            number!(s, "Hard Crash Speed", "Impacts above this speed can trigger a hard crash even if the hit is brief.", crash.hard_impact_speed_threshold, 0.0, f32::MAX, "m/s"),
            number!(s, "Hard Crash Energy", "Impact force needed for a hard crash. Raise it if crashes feel too sensitive.", crash.hard_impact_energy_threshold, 0.0, f32::MAX, ""),
            crash_reset_mode(s),
            toggle!(s, "Exit FPV When Player Takes Damage", "Returns to the player immediately if your Minecraft character takes damage while flying.", crash.exit_to_player_on_damage),
        ]))
        .build()
}

fn collisions_category(s: &Shared) -> ConfigCategory {
    ConfigCategory::create_builder()
        .name(lit("Collisions"))
        .tooltip([lit("Choose which materials the drone collides with.")])
        .group(group("Collision Materials", vec![
            toggle!(s, "Water", "Crash when the drone enters water.", collision.water),
            toggle!(s, "Lava", "Crash when the drone enters lava.", collision.lava),
            toggle!(s, "Leaves", "Collide with leaf blocks.", collision.leaves),
            toggle!(s, "Glass", "Collide with glass blocks and panes.", collision.glass),
            toggle!(s, "Doors", "Collide with closed doors.", collision.doors),
            toggle!(s, "Entities", "Collide with players, mobs, and other entities.", collision.entities),
            toggle!(s, "Vines", "Collide with vines instead of flying through them.", collision.vines),
            toggle!(s, "Grass", "Collide with grass, tall grass, ferns, bushes, flowers, and similar plants.", collision.grass),
        ]))
        .build()
}

fn rates_category(s: &Shared) -> ConfigCategory {
    let rates: [Number; 9] = [
        rate!(s, "Roll Base Rate", "Sets how quickly the drone rolls near the center of the stick. Higher values feel more sensitive.", rates.roll_rc_rate, 0.0, f32::MAX, ""),
        rate!(s, "Roll Max Rate Boost", "Adds extra roll speed near full stick. Raise it for faster flips and rolls.", rates.roll_super_rate, 0.0, 0.99, ""),
        rate!(s, "Roll Expo", "Softens roll around stick center while keeping full-stick speed.", rates.roll_expo, 0.0, 1.0, ""),
        rate!(s, "Pitch Base Rate", "Sets how quickly the drone pitches near the center of the stick. Higher values feel more sensitive.", rates.pitch_rc_rate, 0.0, f32::MAX, ""),
        rate!(s, "Pitch Max Rate Boost", "Adds extra pitch speed near full stick. Raise it for faster flips.", rates.pitch_super_rate, 0.0, 0.99, ""),
        rate!(s, "Pitch Expo", "Softens pitch around stick center while keeping full-stick speed.", rates.pitch_expo, 0.0, 1.0, ""),
        rate!(s, "Yaw Base Rate", "Sets how quickly the drone turns left or right near the center of the stick.", rates.yaw_rc_rate, 0.0, f32::MAX, ""),
        rate!(s, "Yaw Max Rate Boost", "Adds extra turn speed near full stick. Raise it for quicker spins.", rates.yaw_super_rate, 0.0, 0.99, ""),
        rate!(s, "Yaw Expo", "Softens yaw around stick center while keeping full-stick turn speed.", rates.yaw_expo, 0.0, 1.0, ""),
    ];
    let graph = YaclOption::create_builder()
        .name(lit("Live Rate Curve"))
        .description(about("Roll, pitch, and yaw rotation rate (deg/s) across the full stick range. Updates live as you tune the rates below. Base Rate sets the overall slope, Max Rate Boost lifts the top end at full stick, and Expo flattens the centre for fine control."))
        .binding((), || (), |()| ())
        .controller(GraphController(rates.clone()))
        .build()
        .any();
    let axis = |name, from: usize| group(name, rates[from..from + 3].iter().map(|r| r.clone().any()).collect());
    ConfigCategory::create_builder()
        .name(lit("Rates"))
        .tooltip([lit("Advanced stick response tuning for roll, pitch, and yaw.")])
        .group(group("Rate Curve", vec![graph]))
        .group(axis("Roll", 0))
        .group(axis("Pitch", 3))
        .group(axis("Yaw", 6))
        .build()
}

/// `RateGraphSupport.GraphController`: the graph of the pending values.
struct GraphController([Number; 9]);

impl Controller<()> for GraphController {
    fn format(&self, _: &dyn Opt<()>) -> Text {
        lit("")
    }
    fn provide_widget(self: Rc<Self>, _: Rc<dyn Opt<()>>, _: &Cx, dim: Dim) -> Box<dyn Widget> {
        Box::new(RateGraph { control: self, dim: dim.with_height(GRAPH_HEIGHT) })
    }
}

const GRAPH_HEIGHT: i32 = 104;

struct RateGraph {
    control: Rc<GraphController>,
    dim: Dim,
}

impl Widget for RateGraph {
    fn dim(&self) -> Dim {
        self.dim
    }
    fn set_dimension(&mut self, _: &Cx, dim: Dim) {
        self.dim = dim.with_height(GRAPH_HEIGHT);
    }
    fn focusable(&self) -> bool {
        false
    }
    fn render(&mut self, g: &mut Gfx) {
        let [roll_rc_rate, roll_super_rate, roll_expo, pitch_rc_rate, pitch_super_rate, pitch_expo, yaw_rc_rate, yaw_super_rate, yaw_expo] =
            self.control.0.each_ref().map(|o| o.pending_value());
        paint_rates(g, self.dim, &RateProfile {
            roll_rc_rate, roll_super_rate, roll_expo, pitch_rc_rate, pitch_super_rate, pitch_expo, yaw_rc_rate, yaw_super_rate, yaw_expo,
        });
    }
}

/// `RateGraphPainter.paint`.
fn paint_rates(g: &mut Gfx, dim: Dim, p: &RateProfile) {
    const FRAME: u32 = 0xFF3A_3A42;
    const AXIS: u32 = 0x55FF_FFFF;
    const TEXT: u32 = 0xFFBF_BFBF;
    const TOP_PAD: i32 = 14;
    const BOTTOM_PAD: i32 = 11;
    const SIDE_PAD: i32 = 6;
    let Dim { x, y, width, height, .. } = dim;
    g.fill(x, y, x + width, y + height, 0xC010_1014);
    g.fill(x, y, x + width, y + 1, FRAME);
    g.fill(x, y + height - 1, x + width, y + height, FRAME);
    g.fill(x, y, x + 1, y + height, FRAME);
    g.fill(x + width - 1, y, x + width, y + height, FRAME);

    let (plot_x, plot_y) = (x + SIDE_PAD, y + TOP_PAD);
    let (plot_w, plot_h) = (width - SIDE_PAD * 2, height - TOP_PAD - BOTTOM_PAD);
    if plot_w < 8 || plot_h < 8 {
        return;
    }
    let curves = [
        ("Roll", 0xFFFF_6464, [p.roll_rc_rate, p.roll_super_rate, p.roll_expo]),
        ("Pitch", 0xFF5F_D65F, [p.pitch_rc_rate, p.pitch_super_rate, p.pitch_expo]),
        ("Yaw", 0xFF5F_A8FF, [p.yaw_rc_rate, p.yaw_super_rate, p.yaw_expo]),
    ];
    let rate = |input: f32, [rc, boost, expo]: [f32; 3]| sim::axis_rate(input, rc, boost, expo, f32::MAX);
    let max_rate = curves.iter().map(|c| rate(1.0, c.2).abs()).fold(1.0, f32::max);
    let scale = max_rate * 1.08;

    let (centre_x, centre_y) = (plot_x + plot_w / 2, plot_y + plot_h / 2);
    g.fill(plot_x, centre_y, plot_x + plot_w, centre_y + 1, AXIS);
    g.fill(centre_x, plot_y, centre_x + 1, plot_y + plot_h, AXIS);
    let half = plot_h as f32 / 2.0;
    for (_, colour, curve) in curves {
        let mut previous = None;
        for i in 0..=plot_w {
            let input = i as f32 / plot_w as f32 * 2.0 - 1.0;
            let at = (plot_y as f32 + half - rate(input, curve) / scale * half + 0.5).floor() as i32;
            let at = at.min(plot_y + plot_h - 1).max(plot_y);
            let from = previous.unwrap_or(at);
            g.fill(plot_x + i, from.min(at), plot_x + i + 1, from.max(at) + 1, colour);
            previous = Some(at);
        }
    }

    let write = |g: &mut Gfx, text: &str, x: i32, y: i32, colour: u32| g.text_shadow(&lit(text), x, y, colour, false);
    let label_y = y + 4;
    let mut label_x = x + SIDE_PAD;
    for (name, colour, _) in curves {
        g.fill(label_x, label_y + 1, label_x + 6, label_y + 7, colour);
        write(g, name, label_x + 8, label_y, colour);
        label_x += 16 + g.cx.str_width(name);
    }
    let most = format!("max {} deg/s", (max_rate + 0.5).floor() as i32);
    let most_width = g.cx.str_width(&most);
    write(g, &most, x + width - SIDE_PAD - most_width, label_y, TEXT);
    let bottom = y + height - 9;
    write(g, "-100%", plot_x, bottom, AXIS);
    let stick = g.cx.str_width("stick");
    write(g, "stick", centre_x - stick / 2, bottom, TEXT);
    let plus = g.cx.str_width("+100%");
    write(g, "+100%", plot_x + plot_w - plus, bottom, AXIS);
}

/// `DroneStickHud.render`.
pub fn sticks(draw: &mut dyn DrawContext, s: &Snapshot) {
    const SIZE: i32 = 56;
    const GAP: i32 = 8;
    const MARGIN_BOTTOM: i32 = 64;
    const BORDER: u32 = 0x80D0_D0D0;
    const CROSSHAIR: u32 = 0x70FF_FFFF;
    let [width, height] = draw.size().map(|v| v as i32);
    let left = (width - SIZE * 2 - GAP) / 2;
    let y = height - SIZE - MARGIN_BOTTOM;
    let mut draws = Vec::new();
    let mut fill = |x0, y0, x1, y1, color| draws.push(mod_api::GuiDraw::Fill { x0, y0, x1, y1, color });
    let [yaw, throttle, roll, pitch] = s.sticks;
    for (x, across, up, outer, inner) in [
        (left, yaw, throttle, 0xE6F6_F6F6, 0xFFFF_FFFF),
        (left + SIZE + GAP, roll, pitch, 0xE060_D9F4, 0xFFBD_EFFF),
    ] {
        let (right, bottom) = (x + SIZE, y + SIZE);
        let (cx, cy) = (x + SIZE / 2, y + SIZE / 2);
        fill(x, y, right, bottom, 0x700A_0A0A);
        fill(x, y, right, y + 1, BORDER);
        fill(x, bottom - 1, right, bottom, BORDER);
        fill(x, y, x + 1, bottom, BORDER);
        fill(right - 1, y, right, bottom, BORDER);
        fill(cx, y + 2, cx + 1, bottom - 2, CROSSHAIR);
        fill(x + 2, cy, right - 2, cy + 1, CROSSHAIR);
        let range = (SIZE / 2 - 4) as f32;
        let moved = |v: f32| (v.clamp(-1.0, 1.0) * range + 0.5).floor() as i32;
        let (dx, dy) = (cx + moved(across), cy - moved(up));
        fill(dx - 2, dy - 2, dx + 3, dy + 3, outer);
        fill(dx - 1, dy - 1, dx + 2, dy + 2, inner);
    }
    let _ = draw.gui_paint(&draws);
}

struct Shown {
    screen: YaclScreen,
    edit: Shared,
}

fn create() -> Shown {
    let config = flight::get().config.clone();
    let edit: Shared = Rc::new(RefCell::new(Edit { config, session: Session::default() }));
    let s = &edit;
    let saved = edit.clone();
    let library = YetAnotherConfigLib::create_builder()
        .title(lit("FPV Freecam Configuration"))
        .category(controller_category(s))
        .category(craft_category(s))
        .category(rates_category(s))
        .category(realism_category(s))
        .category(collisions_category(s))
        .save(move || save(&saved.borrow()))
        .build();
    Shown { screen: YaclScreen::new(library, Rc::new(NoOverrides)), edit }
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
    if let Err(e) = r.register_setting(SettingSpec::toggle("config_screen", "FPV Freecam Configuration".to_owned(), true)) {
        eprintln!("[{MOD_ID}] WARN Failed to register the config button: {e:?}");
    }
}

fn with_screen<R>(host: &dyn ClientHost, f: impl FnOnce(&mut Shown) -> R) -> Option<R> {
    if host.mod_screen() != Some(MOD_ID) {
        return None;
    }
    SCREEN.with_borrow_mut(|shown| Some(f(shown.get_or_insert_with(create))))
}

pub fn render(host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
    let mouse = event.screen.mouse;
    let in_world = host.local_player().is_some();
    with_screen(host, |s| {
        let ticks = event.draw.game_time_delta_ticks();
        s.screen.render(host, event.draw, mouse, ticks, in_world);
    });
}

pub fn input(host: &dyn ClientHost, f: impl FnOnce(&mut YaclScreen)) -> Flow {
    match with_screen(host, |s| f(&mut s.screen)) {
        Some(()) => Flow::Cancel,
        None => Flow::Continue,
    }
}

/// `shouldCloseOnEsc`: Escape first stops a binding under way.
pub fn key(host: &dyn ClientHost, key: &str, modifiers: u32) -> Flow {
    let pressed = with_screen(host, |s| {
        let session = &mut s.edit.borrow_mut().session;
        let cancels = key.ends_with("escape") && session.capturing();
        if cancels {
            session.cancel();
        }
        cancels
    });
    match pressed {
        Some(true) => Flow::Cancel,
        _ => input(host, |s| s.key_pressed(host, key, modifiers)),
    }
}

pub fn tick(host: &dyn ClientHost) {
    with_screen(host, |s| {
        s.screen.tick(host);
        let edit = &mut *s.edit.borrow_mut();
        edit.session.tick(&mut edit.config);
        if edit.session.take_config_changed() {
            save(edit);
        }
    });
}

/// Each frame: the screen closes once done.
pub fn frame(host: &mut dyn ClientHost) {
    flight::set_binding(SCREEN.with_borrow(|s| s.as_ref().is_some_and(|s| s.edit.borrow().session.capturing())));
    if SCREEN.with_borrow(|s| s.as_ref().is_some_and(|s| s.screen.is_closed())) {
        SCREEN.set(None);
        host.mod_screen_close(MOD_ID);
    } else if host.mod_screen() != Some(MOD_ID) {
        SCREEN.set(None);
    }
}
