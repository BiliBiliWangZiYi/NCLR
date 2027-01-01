//! `CrosshairAddonsConfig.define()` for WalksyLib's screen, and the screen itself as Horizon's
//! mod screen.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};

use mod_api::{ClientHost, DrawContext, Flow};
use walksylib::hud;
use walksylib::option::{Entry, Group, HudSpec, Kind, Opt, Page};
use walksylib::pixel_grid::PixelGridAnimation;
use walksylib::screen::Screen;

use crate::config::crosshair_addons_config as cfg;
use crate::config::crosshair_addons_config::CrosshairAddonsConfig as Config;
use crate::config::state::State;
use crate::manager::addon_state_manager::REFRESH_ENTITIES;

pub const MOD_SCREEN: &str = "crosshairaddons";
const ICON: (&str, i32) = ("crosshairaddons:textures/gui/icon.png", 64);

/// The id of an icon's HUD element, as WalksyLib builds it.
pub const HUD_INDICATOR: &str = "crosshairaddons:Entity Indicator Addon Icon:Entity Indicator";
pub const HUD_ELYTRA: &str = "crosshairaddons:Elytra Addon Icon:Elytra";
pub const HUD_ROCKET: &str = "crosshairaddons:Rocket Addon Icon:Rocket Duration";
pub const HUD_HITMARKER: &str = "crosshairaddons:Hitmarker Addon Icon:Hitmarker";
pub const HUD_SHIELD_INDICATOR: &str = "crosshairaddons:Shield Indicator Addon Icon:Shield Indicator";
pub const HUD_SHIELD_BREAK: &str = "crosshairaddons:Shield Break Addon Icon:Shield Break";

fn toggle(name: &'static str, get: fn(&Config) -> bool, set: fn(&mut Config, bool), default: bool) -> Opt {
    Opt::new(
        name,
        Kind::Bool {
            get: Box::new(move || get(&cfg::get())),
            set: Box::new(move |v| set(&mut cfg::get(), v)),
            default,
        },
    )
}

/// `Options.ofNumber(..).range(min, max, 1)`.
fn number(name: &'static str, get: fn(&Config) -> i32, set: fn(&mut Config, i32), default: i32, min: i32, max: i32) -> Opt {
    Opt::new(
        name,
        Kind::Int {
            get: Box::new(move || get(&cfg::get())),
            set: Box::new(move |v| set(&mut cfg::get(), v)),
            default,
            min,
            max,
            step: 1,
        },
    )
}

fn entities(host: &dyn ClientHost) -> Vec<Entry> {
    let mut out: Vec<Entry> = host
        .entity_type_keys()
        .into_iter()
        .map(|key| {
            let id = key.id(host);
            let translation = format!("entity.{}", id.replace(':', ".").replace('/', "."));
            let name = host.translate(&translation).unwrap_or(translation);
            Entry { id, name, icon_item: None }
        })
        .collect();
    out.sort_by_key(|e| e.name.to_lowercase());
    out
}

/// The pixel grid animation option with its HUD space.
fn icon(
    get: fn(&Config) -> PixelGridAnimation,
    set: fn(&mut Config, PixelGridAnimation),
    default: PixelGridAnimation,
    id: &str,
    hud_name: &str,
    state: State,
) -> Opt {
    let progress: Option<Box<dyn Fn() -> f32>> =
        (state == State::Rocket).then(|| Box::new(crate::rocket_progress) as Box<dyn Fn() -> f32>);
    Opt::new(
        "Icon",
        Kind::Grid {
            get: Box::new(move || get(&cfg::get())),
            set: Box::new(move |v| set(&mut cfg::get(), v)),
            default,
            hud: Some(HudSpec {
                id: id.to_string(),
                name: hud_name.to_string(),
                visible: Box::new(move |host| crate::icon_visible(host, state)),
                progress,
            }),
        },
    )
}

fn page() -> Page {
    let d = Config::default();
    let general = vec![
        toggle("Mod Enabled", |c| c.mod_enabled, |c, v| c.mod_enabled = v, true),
        // The Java's default here is true while the field starts false.
        toggle("Center Crosshair", |c| c.center_crosshair, |c, v| c.center_crosshair = v, true)
            .shown_when(|| !crate::crosshair_center::defer_to_other_mod())
            .description("Fix vanilla drawing the crosshair a pixel or two off the true center of the screen"),
        number("Attack Indicator Gap", |c| c.attack_indicator_gap, |c, v| c.attack_indicator_gap = v, -2, -5, 10)
            .description("Space kept between an icon and the attack indicator below it"),
        toggle("Environment Blend", |c| c.environment_blend, |c, v| c.environment_blend = v, true)
            .description("Invert the icons against the background like the crosshair"),
        toggle("Show In Third Person", |c| c.show_in_third_person, |c, v| c.show_in_third_person = v, false),
    ];
    let indicator = vec![
        toggle("Entity Indicator", |c| c.entity_indicator_addon_enabled, |c, v| c.entity_indicator_addon_enabled = v, true)
            .description("Shows when your crosshair is on one of the chosen entities"),
        toggle("Show All Entities", |c| c.entity_indicator_show_all, |c, v| c.entity_indicator_show_all = v, false)
            .shown_when(|| cfg::get().entity_indicator_addon_enabled)
            .description("Show for every entity, not just the chosen ones"),
        Opt::new(
            "Entities",
            Kind::List {
                get: Box::new(|| cfg::get().entity_indicator_entity_list.clone()),
                set: Box::new(|v| cfg::get().entity_indicator_entity_list = v),
                default: vec!["player".to_string()],
                entries: Box::new(entities),
            },
        )
        .shown_when(|| {
            let c = cfg::get();
            c.entity_indicator_addon_enabled && !c.entity_indicator_show_all
        }),
        icon(
            |c| c.entity_indicator_addon.clone(),
            |c, v| c.entity_indicator_addon = v,
            d.entity_indicator_addon,
            HUD_INDICATOR,
            "Entity Indicator",
            State::Indicator,
        )
        .shown_when(|| cfg::get().entity_indicator_addon_enabled),
    ];
    let elytra = vec![
        toggle("Elytra", |c| c.elytra_addon_enabled, |c, v| c.elytra_addon_enabled = v, true)
            .description("Shows while you're wearing an elytra"),
        icon(|c| c.elytra_addon.clone(), |c, v| c.elytra_addon = v, d.elytra_addon, HUD_ELYTRA, "Elytra", State::Elytra)
            .shown_when(|| cfg::get().elytra_addon_enabled),
    ];
    let rocket = vec![
        toggle("Rocket Duration", |c| c.rocket_addon_enabled, |c, v| c.rocket_addon_enabled = v, true)
            .description("Shows how much boost is left on the firework rocket you're flying with"),
        toggle("Hide Without Elytra", |c| c.rocket_hide_without_elytra, |c, v| c.rocket_hide_without_elytra = v, true)
            .shown_when(|| cfg::get().rocket_addon_enabled)
            .description("Hide it as soon as you take off your elytra instead of waiting for the rocket to burn out"),
        icon(|c| c.rocket_addon.clone(), |c, v| c.rocket_addon = v, d.rocket_addon, HUD_ROCKET, "Rocket Duration", State::Rocket)
            .shown_when(|| cfg::get().rocket_addon_enabled),
    ];
    let hitmarker = vec![
        toggle("Hitmarker", |c| c.hitmarker_addon_enabled, |c, v| c.hitmarker_addon_enabled = v, true)
            .description("Shows when your arrows hit"),
        toggle("Play On Attack", |c| c.hitmarker_toggle_on_attack, |c, v| c.hitmarker_toggle_on_attack = v, false)
            .shown_when(|| cfg::get().hitmarker_addon_enabled)
            .description("Also show it when you hit a player with a weapon other than an arrow"),
        toggle(
            "Stop When Animation Ends",
            |c| c.hitmarker_stop_on_animation_end,
            |c, v| c.hitmarker_stop_on_animation_end = v,
            true,
        )
        .shown_when(|| cfg::get().hitmarker_addon_enabled)
        .description("Hide it after one play instead of after a set time"),
        number("Duration", |c| c.hitmarker_duration, |c, v| c.hitmarker_duration = v, 15, 0, 50)
            .shown_when(|| {
                let c = cfg::get();
                c.hitmarker_addon_enabled && !c.hitmarker_stop_on_animation_end
            })
            .description("How many ticks it stays on screen"),
        icon(|c| c.hitmarker_addon.clone(), |c, v| c.hitmarker_addon = v, d.hitmarker_addon, HUD_HITMARKER, "Hitmarker", State::Hitmarker)
            .shown_when(|| cfg::get().hitmarker_addon_enabled),
    ];
    let shield_indicator = vec![
        toggle("Shield Indicator", |c| c.shield_indicator_enabled, |c, v| c.shield_indicator_enabled = v, false)
            .description("Shows when the player you're aiming at is blocking"),
        icon(
            |c| c.shield_indicator_addon.clone(),
            |c, v| c.shield_indicator_addon = v,
            d.shield_indicator_addon,
            HUD_SHIELD_INDICATOR,
            "Shield Indicator",
            State::ShieldIndicator,
        )
        .shown_when(|| cfg::get().shield_indicator_enabled),
    ];
    let shield_break = vec![
        toggle("Shield Break", |c| c.shield_break_addon_enabled, |c, v| c.shield_break_addon_enabled = v, false)
            .description("Shows when you disable someone's shield"),
        toggle(
            "Stop When Animation Ends",
            |c| c.shield_break_stop_on_animation_end,
            |c, v| c.shield_break_stop_on_animation_end = v,
            true,
        )
        .shown_when(|| cfg::get().shield_break_addon_enabled)
        .description("Hide it after one play instead of after a set time"),
        number("Duration", |c| c.shield_break_duration, |c, v| c.shield_break_duration = v, 15, 0, 50)
            .shown_when(|| {
                let c = cfg::get();
                c.shield_break_addon_enabled && !c.shield_break_stop_on_animation_end
            })
            .description("How many ticks it stays on screen"),
        icon(
            |c| c.shield_break_addon.clone(),
            |c, v| c.shield_break_addon = v,
            d.shield_break_addon,
            HUD_SHIELD_BREAK,
            "Shield Break",
            State::ShieldBreak,
        )
        .shown_when(|| cfg::get().shield_break_addon_enabled),
    ];
    let groups = [
        ("General", general),
        ("Entity Indicator", indicator),
        ("Elytra", elytra),
        ("Rocket Duration", rocket),
        ("Hitmarker", hitmarker),
        ("Shield Indicator", shield_indicator),
        ("Shield Break", shield_break),
    ];
    Page {
        name: "Crosshair Addons",
        authors: "Walksy",
        description: "Provides customizable icons around the crosshair when certain conditions are met",
        icon: ICON,
        category: "General",
        groups: groups.into_iter().map(|(name, options)| Group { name, options }).collect(),
        save: Box::new(|| {
            cfg::save();
            REFRESH_ENTITIES.store(true, Ordering::Release);
        }),
    }
}

thread_local!(static SCREEN: RefCell<Option<Screen>> = const { RefCell::new(None) });
/// The screen was opened from the mod's entry in Options > Mods, and closes back to it.
static OPENED_FROM_MODS: AtomicBool = AtomicBool::new(false);
/// `HudEditScreen.isOpen`: the editor draws the icons itself then.
static EDITING_HUD: AtomicBool = AtomicBool::new(false);

pub fn opened_from_mods_page() {
    OPENED_FROM_MODS.store(true, Ordering::Release);
}

pub fn take_opened_from_mods_page() -> bool {
    OPENED_FROM_MODS.swap(false, Ordering::AcqRel)
}

pub fn editing_hud() -> bool {
    EDITING_HUD.load(Ordering::Acquire)
}

/// Runs `f` on the open screen, which is made when first asked for.
fn with_screen(host: &dyn ClientHost, f: impl FnOnce(&mut Screen)) -> bool {
    if host.mod_screen().as_deref() != Some(MOD_SCREEN) {
        return false;
    }
    SCREEN.with_borrow_mut(|screen| {
        let screen = screen.get_or_insert_with(|| Screen::new(page()));
        f(screen);
        EDITING_HUD.store(screen.editing_hud(), Ordering::Release);
    });
    true
}

/// Hands the screen an input. The game never acts on it itself while the screen is open.
pub fn input(host: &dyn ClientHost, f: impl FnOnce(&mut Screen)) -> Flow {
    if with_screen(host, f) { Flow::Cancel } else { Flow::Continue }
}

pub fn render(host: &dyn ClientHost, draw: &mut dyn DrawContext, mouse: [f32; 2]) {
    with_screen(host, |s| s.render(host, draw, mouse));
}

pub fn close_if_done(host: &mut dyn ClientHost) {
    if SCREEN.with_borrow(|s| s.as_ref().is_some_and(Screen::is_closed)) {
        SCREEN.set(None);
        host.mod_screen_close(MOD_SCREEN);
    }
}

/// The game closed the mod's screen: what was changed is saved, and the next one starts anew.
pub fn closed() {
    OPENED_FROM_MODS.store(false, Ordering::Release);
    EDITING_HUD.store(false, Ordering::Release);
    let _ = SCREEN.try_with(|s| {
        if let Ok(mut s) = s.try_borrow_mut()
            && let Some(screen) = s.take()
            && !screen.is_closed()
        {
            screen.save();
        }
    });
}

/// The layout the HUD editor saved for an icon.
pub fn hud_space(id: &str, element: &hud::Element) -> hud::Space {
    hud::get(id, element)
}
