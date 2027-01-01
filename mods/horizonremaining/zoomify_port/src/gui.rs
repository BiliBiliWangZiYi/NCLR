//! `config/SettingsGuiFactory.kt` and `config/demo/*.kt` (Zoomify 2.17.2 by isXander,
//! LGPL-3.0-or-later): the YetAnotherConfigLib screen and its moving demo pictures.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use mod_api::client::hud_layout::{GuiDraw, PoseOp};
use mod_api::{Identifier, Text};
use yacl::api::{
    ButtonOption, ConfigCategory, ImageRenderer, LabelOption, OptionDescription, OptionFlag, OptionGroup, YaclOption,
    YetAnotherConfigLib,
};
use yacl::controllers::{CyclingListController, SliderController, TickBoxController};
use yacl::gfx::Gfx;

use crate::settings::{self, KeyBehaviour, OverlayVisibility, PRESETS, Settings, SoundBehaviour, SpyglassBehaviour};
use crate::zoom::{Kind, Transition, ZoomHelper};

/// What the screen's actions leave for the mod to do: they only hold the client host.
#[derive(Default)]
pub struct Requests {
    /// The preset just applied, for its toast.
    pub preset_applied: Cell<Option<&'static str>>,
    /// `OptionFlag.GAME_RESTART` was saved.
    pub restart: Cell<bool>,
}

fn tr(key: &str) -> Text {
    Text::translate(key, vec![])
}

// ---- config/demo ----

#[derive(Clone, Copy, PartialEq)]
enum Control {
    InitialOnly,
    ScrollOnly,
}

thread_local! {
    // `ControlEmulation.InitialOnly` and `.ScrollOnly` are objects: every demo shares their counters.
    static SWITCH_PAUSE_TICKS: Cell<i32> = const { Cell::new(0) };
    static SCROLL_PAUSE_TICKS: Cell<i32> = const { Cell::new(0) };
    static SCROLL_REVERSE: Cell<bool> = const { Cell::new(false) };
}

/// The picture sizes: `FirstPersonDemo.TEX_WIDTH` and `ThirdPersonDemo.TEX_WIDTH`.
const FIRST_WIDTH: i32 = 1916;
const THIRD_WIDTH: i32 = 1915;
const TEX_HEIGHT: i32 = 910;

/// `ZoomDemoImageRenderer`.
struct DemoState {
    helper: ZoomHelper,
    control: Control,
    third_person: bool,
    key_down: bool,
    scroll_tiers: i32,
    keep_hand_fov: bool,
    render_hud: bool,
}

struct Demo(RefCell<DemoState>);

fn copy(settings: &Arc<Mutex<Settings>>) -> impl Fn() -> Settings + Send + 'static {
    let settings = settings.clone();
    move || *settings.lock().unwrap_or_else(|e| e.into_inner())
}

impl Demo {
    fn new(kind: Kind, settings: &Arc<Mutex<Settings>>, control: Control, third_person: bool) -> Rc<Demo> {
        let mut state = DemoState {
            helper: ZoomHelper::new(kind, copy(settings)),
            control,
            third_person,
            key_down: false,
            scroll_tiers: 0,
            keep_hand_fov: false,
            render_hud: true,
        };
        // `ControlEmulation.setup`
        state.key_down = true;
        if control == Control::ScrollOnly {
            state.helper.skip_initial();
        }
        Rc::new(Demo(RefCell::new(state)))
    }

    /// `pause`
    fn pause(&self) {
        let d = &mut *self.0.borrow_mut();
        d.helper.set_to_zero(true, true);
        match d.control {
            Control::InitialOnly => {
                d.key_down = false;
                SWITCH_PAUSE_TICKS.set(20);
            }
            Control::ScrollOnly => {
                SCROLL_PAUSE_TICKS.set(20);
                SCROLL_REVERSE.set(false);
                d.scroll_tiers = 0;
                d.helper.skip_initial();
            }
        }
    }
}

fn texture(path: &str, width: i32) -> GuiDraw {
    let id = Identifier::from_parts("zoomify", path).expect("a valid texture path");
    GuiDraw::Texture {
        id,
        x: 0,
        y: 0,
        w: width,
        h: TEX_HEIGHT,
        uv: [0.0, 0.0],
        src: [width, TEX_HEIGHT],
        tex: [width, TEX_HEIGHT],
        color: 0xFFFF_FFFF,
    }
}

impl ImageRenderer for Demo {
    fn render(&self, g: &mut Gfx, x: i32, y: i32, width: i32) -> i32 {
        let d = &mut *self.0.borrow_mut();
        let tex_width = if d.third_person { THIRD_WIDTH } else { FIRST_WIDTH };
        let ratio = f64::from(width) / f64::from(tex_width);
        let height = (f64::from(TEX_HEIGHT) * ratio) as i32;
        let delta = g.draw.game_time_delta_ticks();
        let clipped = g.enable_scissor(x, y, x + width, y + height);
        let ratio = ratio as f32;
        let zoom = d.helper.zoom_divisor(delta) as f32;
        // Both demos centre on `FirstPersonDemo`'s size.
        let (cx, cy) = (FIRST_WIDTH as f32 / 2.0, TEX_HEIGHT as f32 / 2.0);
        let outer = GuiDraw::Push(vec![PoseOp::Translate(x as f32, y as f32), PoseOp::Scale(ratio, ratio)]);
        let zoomed = GuiDraw::Push(vec![PoseOp::Translate(cx, cy), PoseOp::Scale(zoom, zoom), PoseOp::Translate(-cx, -cy)]);
        let mut draws = vec![outer, zoomed];
        if d.third_person {
            draws.push(texture("textures/demo/third-person-view.png", THIRD_WIDTH));
            draws.push(GuiDraw::Pop);
            if d.render_hud {
                draws.push(texture("textures/demo/third-person-hud.png", THIRD_WIDTH));
            }
        } else {
            draws.push(texture("textures/demo/zoom-world.png", FIRST_WIDTH));
            if d.keep_hand_fov {
                draws.push(GuiDraw::Pop);
            }
            draws.push(texture("textures/demo/zoom-hand.png", FIRST_WIDTH));
            if !d.keep_hand_fov {
                draws.push(GuiDraw::Pop);
            }
        }
        draws.push(GuiDraw::Pop);
        let _ = g.draw.gui_paint(&draws);
        if clipped {
            g.disable_scissor();
        }
        height
    }

    fn tick(&self) {
        let d = &mut *self.0.borrow_mut();
        d.helper.tick(d.key_down, d.scroll_tiers);
        match d.control {
            // If the last two states are identical, pause for a bit, then invert what was just done.
            Control::InitialOnly => {
                let ticks = SWITCH_PAUSE_TICKS.get();
                if ticks > 0 {
                    SWITCH_PAUSE_TICKS.set(ticks - 1);
                    if ticks - 1 == 0 {
                        d.key_down = !d.key_down;
                    }
                } else if d.helper.zoom_divisor(1.0) == d.helper.zoom_divisor(0.0) {
                    SWITCH_PAUSE_TICKS.set(20);
                }
            }
            Control::ScrollOnly => {
                if d.helper.max_scroll_tiers() == 0 {
                    d.helper.set_to_zero(false, true);
                    d.scroll_tiers = 0;
                    return;
                }
                let ticks = SCROLL_PAUSE_TICKS.get();
                if ticks > 0 {
                    SCROLL_PAUSE_TICKS.set(ticks - 1);
                    return;
                }
                SCROLL_PAUSE_TICKS.set(3);
                if !SCROLL_REVERSE.get() {
                    d.scroll_tiers += 1;
                    if d.scroll_tiers >= d.helper.max_scroll_tiers() {
                        SCROLL_REVERSE.set(true);
                        SCROLL_PAUSE_TICKS.set(20);
                    }
                } else {
                    d.scroll_tiers -= 1;
                    if d.scroll_tiers <= d.helper.min_scroll_tiers() {
                        SCROLL_REVERSE.set(false);
                        SCROLL_PAUSE_TICKS.set(20);
                    }
                }
            }
        }
    }
}

// ---- config/SettingsGuiFactory ----

#[derive(Clone)]
struct Factory {
    /// The demos' own copy of the settings.
    copy: Arc<Mutex<Settings>>,
    initial: Rc<Demo>,
    scroll: Rc<Demo>,
    secondary: Rc<Demo>,
}

const BASIC: &str = "yacl3.config.zoomify.category.behaviour.group.basic";
const SCROLLING: &str = "yacl3.config.zoomify.category.behaviour.group.scrolling";
const SPYGLASS: &str = "yacl3.config.zoomify.category.behaviour.group.spyglass";
const CONTROLS: &str = "yacl3.config.zoomify.category.controls.root";
const SECONDARY: &str = "yacl3.config.zoomify.category.secondary.root";
const PRESET_GROUP: &str = "yacl3.config.zoomify.category.misc.group.presets";

/// `addDefaultText` and the demo picture.
fn description(key: &str, demo: Option<&Rc<Demo>>) -> OptionDescription {
    let mut b = OptionDescription::create_builder().text([tr(&format!("{key}.description.1"))]);
    if let Some(demo) = demo {
        b = b.custom_image(demo.clone() as Rc<dyn ImageRenderer>);
    }
    b.build()
}

impl Factory {
    /// `register(globalSettingsEntry)`: the option bound to one entry of the live settings.
    fn option<T: Clone + PartialEq + 'static>(
        &self,
        group: &str,
        id: &str,
        demo: Option<&Rc<Demo>>,
        field: fn(&mut Settings) -> &mut T,
    ) -> yacl::api::OptionBuilder<T> {
        let key = format!("{group}.option.{id}");
        let default = field(&mut Settings::default()).clone();
        YaclOption::create_builder().name(tr(&key)).description(description(&key, demo)).binding(
            default,
            move || field(&mut settings::get()).clone(),
            move |v| settings::update(|s| *field(s) = v),
        )
    }

    /// `updateDemo`: every event sets the demos up from the pending value and restarts them.
    fn update_demo<T: Clone + PartialEq + 'static>(
        &self,
        builder: yacl::api::OptionBuilder<T>,
        apply: impl Fn(T, &Factory) + 'static,
    ) -> yacl::api::OptionBuilder<T> {
        let factory = self.clone();
        builder.add_listener(move |o, _| {
            apply(o.pending_value(), &factory);
            factory.initial.pause();
            factory.scroll.pause();
            factory.secondary.pause();
        })
    }

    /// `registerDemo`.
    fn demo_option<T: Clone + PartialEq + 'static>(
        &self,
        group: &str,
        id: &str,
        demo: &Rc<Demo>,
        field: fn(&mut Settings) -> &mut T,
    ) -> yacl::api::OptionBuilder<T> {
        let builder = self.option(group, id, Some(demo), field);
        self.update_demo(builder, move |v, f| *field(&mut f.copy.lock().unwrap_or_else(|e| e.into_inner())) = v)
    }
}

fn seconds<N: std::fmt::Display>(value: N, decimals: usize) -> Text {
    Text::translate("zoomify.gui.formatter.seconds", vec![Text::literal(format!("{value:.decimals$}"))])
}

fn cycling<T: Copy + PartialEq + 'static>(values: &[T], prefix: &'static str, name: fn(T) -> &'static str) -> CyclingListController<T> {
    CyclingListController::create(values.to_vec(), move |v| tr(&format!("{prefix}.{}", name(*v))))
}

fn percent_or_off(v: i32) -> Text {
    if v == 0 { tr("options.off") } else { Text::literal(format!("{v}%")) }
}

fn behaviour(f: &Factory) -> ConfigCategory {
    let basic = OptionGroup::create_builder()
        .name(tr(BASIC))
        .option(
            f.demo_option(BASIC, "initialZoom", &f.initial, |s| &mut s.initial_zoom)
                .controller(SliderController::<i32>::create(1, 10, 1).format_value(|v| Text::literal(format!("{v}x"))))
                .build(),
        )
        .option(
            f.demo_option(BASIC, "zoomInTime", &f.initial, |s| &mut s.zoom_in_time)
                .controller(SliderController::<f64>::create(0.1, 5.0, 0.1).format_value(|v| seconds(v, 1)))
                .build(),
        )
        .option(
            f.demo_option(BASIC, "zoomOutTime", &f.initial, |s| &mut s.zoom_out_time)
                .controller(SliderController::<f64>::create(0.1, 5.0, 0.1).format_value(|v| seconds(v, 1)))
                .build(),
        )
        .option(
            f.demo_option(BASIC, "zoomInTransition", &f.initial, |s| &mut s.zoom_in_transition)
                .controller(cycling(&Transition::ALL, "zoomify.transition", Transition::name))
                .build(),
        )
        .option(
            f.demo_option(BASIC, "zoomOutTransition", &f.initial, |s| &mut s.zoom_out_transition)
                .controller(cycling(&Transition::ALL, "zoomify.transition", Transition::name))
                .build(),
        )
        .option(
            f.update_demo(
                f.option(BASIC, "affectHandFov", Some(&f.initial), |s| &mut s.affect_hand_fov).controller(TickBoxController::create()),
                |v, f| {
                    f.initial.0.borrow_mut().keep_hand_fov = !v;
                    f.scroll.0.borrow_mut().keep_hand_fov = !v;
                },
            )
            .build(),
        )
        .build();

    // `scrollZoom` sets the others' availability on every event.
    let inner: Rc<RefCell<Vec<Rc<dyn yacl::api::AnyOption>>>> = Rc::default();
    let inner_of_scroll = inner.clone();
    let scroll_zoom = f
        .demo_option(SCROLLING, "scrollZoom", &f.scroll, |s| &mut s.scroll_zoom)
        .controller(TickBoxController::create())
        .listener(move |_, v| inner_of_scroll.borrow().iter().for_each(|o| o.set_available(v)))
        .build();
    let step_count = f
        .demo_option(SCROLLING, "scrollStepCount", &f.scroll, |s| &mut s.scroll_step_count)
        .controller(SliderController::<i32>::create(3, 20, 1))
        .build();
    let per_step = f
        .demo_option(SCROLLING, "zoomPerStep", &f.scroll, |s| &mut s.zoom_per_step)
        .controller(SliderController::<i32>::create(110, 200, 10).format_value(|v| Text::literal(format!("{:.1}x", f64::from(v) / 100.0))))
        .build();
    let smoothness = f
        .demo_option(SCROLLING, "scrollZoomSmoothness", &f.scroll, |s| &mut s.scroll_zoom_smoothness)
        .controller(SliderController::<i32>::create(0, 100, 1).format_value(|v| {
            if v == 0 { tr("zoomify.gui.formatter.instant") } else { Text::literal(format!("{v}%")) }
        }))
        .build();
    let retain = f
        .demo_option(SCROLLING, "retainZoomSteps", &f.scroll, |s| &mut s.retain_zoom_steps)
        .controller(TickBoxController::create())
        .build();
    inner.borrow_mut().extend([step_count.any(), per_step.any(), smoothness.any(), retain.any()]);
    inner.borrow().iter().for_each(|o| o.set_available(scroll_zoom.pending_value()));
    let scrolling = OptionGroup::create_builder()
        .name(tr(SCROLLING))
        .option(scroll_zoom)
        .option(step_count)
        .option(per_step)
        .option(smoothness)
        .option(retain)
        .build();

    let spyglass = OptionGroup::create_builder()
        .name(tr(SPYGLASS))
        .option(
            f.option(SPYGLASS, "spyglassBehaviour", None, |s| &mut s.spyglass_behaviour)
                .controller(cycling(SpyglassBehaviour::ALL, "zoomify.spyglass_behaviour", SpyglassBehaviour::name))
                .build(),
        )
        .option(
            f.option(SPYGLASS, "spyglassOverlayVisibility", None, |s| &mut s.spyglass_overlay_visibility)
                .controller(cycling(OverlayVisibility::ALL, "zoomify.overlay_visibility", OverlayVisibility::name))
                .build(),
        )
        .option(
            f.option(SPYGLASS, "spyglassSoundBehaviour", None, |s| &mut s.spyglass_sound_behaviour)
                .controller(cycling(SoundBehaviour::ALL, "zoomify.sound_behaviour", SoundBehaviour::name))
                .build(),
        )
        .build();

    ConfigCategory::create_builder()
        .name(tr("yacl3.config.zoomify.category.behaviour"))
        .group(basic)
        .group(scrolling)
        .group(spyglass)
        .build()
}

fn controls(f: &Factory, requests: &Rc<Requests>) -> ConfigCategory {
    let requests = requests.clone();
    ConfigCategory::create_builder()
        .name(tr("yacl3.config.zoomify.category.controls"))
        .option(
            f.option(CONTROLS, "zoomKeyBehaviour", None, |s| &mut s.zoom_key_behaviour)
                .controller(cycling(KeyBehaviour::ALL, "zoomify.zoom_key_behaviour", KeyBehaviour::name))
                .build(),
        )
        .option(
            f.option(CONTROLS, "_keybindScrolling", None, |s| &mut s.keybind_scrolling)
                .controller(TickBoxController::create())
                .flag(OptionFlag { id: "game_restart", accept: Rc::new(move || requests.restart.set(true)) })
                .build(),
        )
        .option(
            f.option(CONTROLS, "relativeSensitivity", None, |s| &mut s.relative_sensitivity)
                .controller(SliderController::<i32>::create(0, 150, 10).format_value(percent_or_off))
                .build(),
        )
        .option(
            f.option(CONTROLS, "relativeViewBobbing", None, |s| &mut s.relative_view_bobbing)
                .controller(TickBoxController::create())
                .build(),
        )
        .option(
            f.option(CONTROLS, "cinematicCamera", None, |s| &mut s.cinematic_camera)
                .controller(SliderController::<i32>::create(0, 250, 10).format_value(percent_or_off))
                .build(),
        )
        .build()
}

fn secondary(f: &Factory) -> ConfigCategory {
    ConfigCategory::create_builder()
        .name(tr("yacl3.config.zoomify.category.secondary"))
        .option(LabelOption::create(tr(&format!("{SECONDARY}.label.infoLabel"))))
        .option(
            f.demo_option(SECONDARY, "secondaryZoomAmount", &f.secondary, |s| &mut s.secondary_zoom_amount)
                .controller(SliderController::<i32>::create(2, 10, 1).format_value(|v| Text::literal(format!("{v}x"))))
                .build(),
        )
        .option(
            f.demo_option(SECONDARY, "secondaryZoomInTime", &f.secondary, |s| &mut s.secondary_zoom_in_time)
                .controller(SliderController::<f64>::create(6.0, 30.0, 2.0).format_value(|v| seconds(v, 1)))
                .build(),
        )
        .option(
            f.demo_option(SECONDARY, "secondaryZoomOutTime", &f.secondary, |s| &mut s.secondary_zoom_out_time)
                .controller(SliderController::<f64>::create(0.0, 5.0, 0.25).format_value(|v| {
                    if v == 0.0 { tr("zoomify.gui.formatter.instant") } else { seconds(v, 2) }
                }))
                .build(),
        )
        .option(
            f.update_demo(
                f.option(SECONDARY, "secondaryHideHUDOnZoom", Some(&f.secondary), |s| &mut s.secondary_hide_hud_on_zoom)
                    .controller(TickBoxController::create()),
                |v, f| f.secondary.0.borrow_mut().render_hud = !v,
            )
            .build(),
        )
        .build()
}

fn misc(requests: &Rc<Requests>) -> ConfigCategory {
    let mut group = OptionGroup::create_builder()
        .name(tr(PRESET_GROUP))
        .option(LabelOption::create(tr(&format!("{PRESET_GROUP}.label.applyWarning"))));
    for (preset, _) in PRESETS {
        let mut own = Settings::default();
        own.apply_preset(preset);
        let demo = Demo::new(Kind::Regular, &Arc::new(Mutex::new(own)), Control::InitialOnly, false);
        let display = || tr(&format!("zoomify.gui.preset.{preset}"));
        let requests = requests.clone();
        group = group.option(
            ButtonOption::create_builder()
                .name(display())
                .description(
                    OptionDescription::create_builder()
                        .text([Text::translate(format!("{PRESET_GROUP}.presetBtn.description"), vec![display()])])
                        .custom_image(demo as Rc<dyn ImageRenderer>)
                        .build(),
                )
                .text(tr(&format!("{PRESET_GROUP}.presetBtn.button")))
                .action(move |_, _| requests.preset_applied.set(Some(preset)))
                .build(),
        );
    }
    ConfigCategory::create_builder().name(tr("yacl3.config.zoomify.category.misc")).group(group.build()).build()
}

/// `createSettingsGui`.
pub fn create(requests: &Rc<Requests>) -> YetAnotherConfigLib {
    let copy_of_settings = Arc::new(Mutex::new(settings::get()));
    let factory = Factory {
        initial: Demo::new(Kind::Regular, &copy_of_settings, Control::InitialOnly, false),
        scroll: Demo::new(Kind::Regular, &copy_of_settings, Control::ScrollOnly, false),
        secondary: Demo::new(Kind::Secondary, &copy_of_settings, Control::InitialOnly, true),
        copy: copy_of_settings,
    };
    factory.initial.0.borrow_mut().keep_hand_fov = !settings::get().affect_hand_fov;
    factory.scroll.0.borrow_mut().keep_hand_fov = !settings::get().affect_hand_fov;
    factory.secondary.0.borrow_mut().render_hud = !settings::get().secondary_hide_hud_on_zoom;
    YetAnotherConfigLib::create_builder()
        .title(tr("yacl3.config.zoomify.title"))
        .save(settings::save)
        .category(behaviour(&factory))
        .category(controls(&factory, requests))
        .category(secondary(&factory))
        .category(misc(requests))
        .build()
}
