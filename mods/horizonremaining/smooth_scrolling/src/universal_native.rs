// SPDX-License-Identifier: GPL-3.0-only
//! Universal Smooth Scrolling native adapter for Horizon settings shells,
//! Horizon-exclusive screens, vanilla screens, Title sub-screens, and third-party mods.

use super::{Game, Screen};
use horizon_client::{
    options_ui::{OptionsUi, Page},
    realms,
    title::{Mode as TitleMode, Title},
};
use smooth_scrolling_core::{
    settings,
    touchpad,
    universal_scroll::{ContainerKey, InputCapture, ScrollDomain, UniversalScrollPool},
};
use std::{cell::RefCell, time::Instant};
use winit::event::WindowEvent;

pub const KIND_SHELL_GRAPHICS: u16 = 1;
pub const KIND_SHELL_CONTROLLER: u16 = 2;
pub const KIND_SHELL_RADIAL: u16 = 3;
pub const KIND_SHELL_RADIAL_PICK: u16 = 4;
pub const KIND_SHELL_SHADER: u16 = 5;
pub const KIND_SHELL_EXTRAS: u16 = 6;
pub const KIND_SHELL_PACK_OPTIONS: u16 = 7;
pub const KIND_MODS_LIST: u16 = 8;
pub const KIND_MODS_PANEL: u16 = 9;
pub const KIND_PACK_BROWSER: u16 = 10;
pub const KIND_STUDIO: u16 = 11;
pub const KIND_OPTIONS_FLAT: u16 = 12;
pub const KIND_TITLE_RULES: u16 = 13;
pub const KIND_TITLE_FLAT_LAYERS: u16 = 14;
pub const KIND_TITLE_FLAT_PRESETS: u16 = 15;
pub const KIND_TITLE_BUFFET: u16 = 16;
pub const KIND_TITLE_MISSING_MODS: u16 = 17;
pub const KIND_TITLE_REALMS: u16 = 18;
pub const KIND_DEBUG_OPTIONS: u16 = 19;
pub const KIND_SOCIAL: u16 = 20;
pub const KIND_WORLD_OPTIONS: u16 = 21;
pub const KIND_WORLD_OPTIONS_RULES: u16 = 22;
pub const KIND_STATS: u16 = 23;
pub const KIND_ADV_X: u16 = 24;
pub const KIND_ADV_Y: u16 = 25;
pub const KIND_SERVER_LINKS: u16 = 26;
pub const KIND_DIALOG_OUTER: u16 = 27;
pub const KIND_DIALOG_MULTI: u16 = 28;
pub const KIND_CODE_OF_CONDUCT: u16 = 29;
pub const KIND_LOOM: u16 = 30;
pub const KIND_STONECUTTER: u16 = 31;
pub const KIND_MERCHANT: u16 = 32;

pub const SLOT_PRIMARY: usize = 0;
pub const SLOT_SECONDARY: usize = 1;
pub const SLOT_MULTI_0: usize = 2;
pub const SLOT_MULTI_1: usize = 3;
pub const SLOT_MULTI_2: usize = 4;
pub const SLOT_MULTI_3: usize = 5;
pub const SLOT_TITLE_0: usize = 6;
pub const SLOT_TITLE_1: usize = 7;

const MAX_UNBOUNDED: f64 = f32::MAX as f64;

#[derive(Clone, Copy)]
struct KeyJumpCapture {
    key: ContainerKey,
    domain: ScrollDomain,
    before: f64,
    page: Option<Page>,
}

thread_local! {
    static POOL: RefCell<UniversalScrollPool<24>> = RefCell::new(UniversalScrollPool::new());
    static CAPTURES: RefCell<[Option<(InputCapture, bool)>; 8]> = const { RefCell::new([None; 8]) };
    static OPTIONS_CAPTURE: RefCell<Option<OptionsWheelCapture>> = const { RefCell::new(None) };
    static OPTIONS_KEY_CAPTURE: RefCell<Option<KeyJumpCapture>> = const { RefCell::new(None) };
    static TITLE_CAPTURE: RefCell<Option<TitleWheelCapture>> = const { RefCell::new(None) };
    static STATS_KEY_CAPTURE: RefCell<Option<KeyJumpCapture>> = const { RefCell::new(None) };
}

#[derive(Clone, Copy)]
enum OptionsWheelCapture {
    Shell {
        page: Page,
        kind: u16,
        capture: InputCapture,
        amount: f32,
        touchpad: bool,
        controller: bool,
    },
    Mods {
        owner: usize,
        list: Option<InputCapture>,
        panel: Option<InputCapture>,
        touchpad: bool,
        controller: bool,
    },
    PackBrowser {
        owner: usize,
        capture: InputCapture,
        touchpad: bool,
        controller: bool,
    },
    Studio {
        capture: InputCapture,
        touchpad: bool,
        controller: bool,
    },
    Flat {
        page: Page,
        capture: InputCapture,
        amount: f32,
        touchpad: bool,
        controller: bool,
    },
}

#[derive(Clone, Copy)]
enum TitleWheelCapture {
    Rules {
        owner: usize,
        capture: InputCapture,
        touchpad: bool,
        controller: bool,
    },
    Flat {
        owner: usize,
        layers: Option<InputCapture>,
        presets: Option<InputCapture>,
        touchpad: bool,
        controller: bool,
    },
    Buffet {
        owner: usize,
        capture: InputCapture,
        touchpad: bool,
        controller: bool,
    },
    MissingMods {
        owner: usize,
        capture: InputCapture,
        touchpad: bool,
        controller: bool,
    },
    Realms {
        owner: usize,
        main: Option<InputCapture>,
        sub: Option<(u32, InputCapture)>,
        sub2: Option<(u32, InputCapture)>,
        touchpad: bool,
        controller: bool,
    },
}

// ---------------------------------------------------------------------------
// Generic shared pool hooks for per-screen mixins (zero heap allocation).
// ---------------------------------------------------------------------------

pub fn pool_frame(
    key: ContainerKey,
    current: f64,
    min: f64,
    max: f64,
    held: bool,
    round_pixels: bool,
    domain: ScrollDomain,
) -> f64 {
    let cfg = settings::current();
    POOL.with_borrow_mut(|pool| {
        pool.frame(
            key,
            current,
            min,
            max,
            held,
            round_pixels,
            domain,
            Instant::now(),
            cfg.universal,
            cfg.entry_list.smoothness_percent,
        )
    })
}

pub fn pool_begin_input(
    slot: usize,
    key: ContainerKey,
    current: f64,
    min: f64,
    max: f64,
    held: bool,
    round_pixels: bool,
    domain: ScrollDomain,
    is_controller: bool,
) -> Option<f64> {
    if slot >= 8 {
        return None;
    }
    CAPTURES.with_borrow_mut(|slots| slots[slot] = None);
    let cfg = settings::current();
    let is_touchpad = !is_controller && touchpad::event_is_touchpad();
    let capture = POOL.with_borrow_mut(|pool| {
        pool.begin_input(
            key,
            current,
            min,
            max,
            held,
            round_pixels,
            domain,
            is_controller,
            cfg.universal,
            cfg.entry_list.smoothness_percent,
        )
    })?;
    let working = capture.working;
    CAPTURES.with_borrow_mut(|slots| slots[slot] = Some((capture, is_touchpad)));
    Some(working)
}

pub fn pool_end_input(slot: usize, accepted: f64, is_controller: bool) -> Option<f64> {
    if slot >= 8 {
        return None;
    }
    let (capture, is_touchpad) = CAPTURES.with_borrow_mut(|slots| slots[slot].take())?;
    let cfg = settings::current();
    let (next, scrolled) = POOL.with_borrow_mut(|pool| {
        pool.end_input(
            capture,
            accepted,
            is_touchpad,
            is_controller,
            cfg.universal,
            cfg.entry_list.smoothness_percent,
        )
    });
    if scrolled && !is_controller {
        touchpad::set_wheel_accepted(true);
    }
    Some(next)
}

pub fn pool_accept_jump(
    key: ContainerKey,
    before: f64,
    after: f64,
    min: f64,
    max: f64,
    held: bool,
    round_pixels: bool,
    domain: ScrollDomain,
    is_controller: bool,
) -> f64 {
    let cfg = settings::current();
    POOL.with_borrow_mut(|pool| {
        pool.accept_jump(
            key,
            before,
            after,
            min,
            max,
            held,
            round_pixels,
            domain,
            is_controller,
            cfg.universal,
            cfg.entry_list.smoothness_percent,
        )
    })
}

pub fn pool_clear_kind(kind: u16) {
    POOL.with_borrow_mut(|pool| pool.clear_kind(kind));
}

pub fn stats_key_start(owner: usize, before: f64) {
    STATS_KEY_CAPTURE.replace(Some(KeyJumpCapture {
        key: ContainerKey::new(KIND_STATS, owner, 0),
        domain: ScrollDomain::Vanilla,
        before,
        page: None,
    }));
}

pub fn stats_key_end(owner: usize, after: f64, held: bool, is_controller: bool) -> Option<f64> {
    let cap = STATS_KEY_CAPTURE.take()?;
    if cap.key.owner != owner {
        return None;
    }
    Some(pool_accept_jump(
        cap.key,
        cap.before,
        after,
        0.0,
        MAX_UNBOUNDED,
        held,
        true,
        cap.domain,
        is_controller,
    ))
}

// ---------------------------------------------------------------------------
// OptionsUi (7 settings_shell::Shell<S> pages, ModsScreen dual-panel,
// PackBrowser, StudioUi, and all flat OptionsUi + third-party mod pages).
// ---------------------------------------------------------------------------

fn page_tag(page: Page) -> u32 {
    match page {
        Page::Main => 1,
        Page::Video => 2,
        Page::Sound => 3,
        Page::Controls => 4,
        Page::KeyBinds => 5,
        Page::Mouse => 6,
        Page::Chat => 7,
        Page::Accessibility => 8,
        Page::Language => 9,
        Page::Font => 10,
        Page::Packs => 11,
        Page::Mods => 12,
        Page::ModBrowser => 13,
        Page::ModProject => 14,
        Page::ShaderPacks => 15,
        Page::ShaderOptions => 16,
        Page::PackOptions => 17,
        Page::Graphics => 18,
        Page::GraphicsAdvanced => 19,
        Page::GraphicsHdr => 20,
        Page::HdrCalibration => 21,
        Page::Controller => 22,
        Page::PadBinds => 23,
        Page::ControllerRadial => 24,
        Page::ControllerRadialName => 25,
        Page::ControllerRadialPick => 26,
        Page::Extras => 27,
        Page::Pvp => 28,
        Page::Credits => 29,
        Page::Horizon => 30,
        Page::Studio => 31,
        Page::Agent => 32,
        Page::Skin => 33,
        Page::Online => 34,
        Page::SplitProfiles => 35,
        Page::SplitSetup => 36,
        Page::Music => 37,
        Page::NativeMod(i) => 1000 + (i as u32),
        Page::Added(i) => 2000 + (i as u32),
    }
}

fn shell_info(page: Page) -> Option<(u16, ScrollDomain)> {
    match page {
        Page::Graphics | Page::GraphicsAdvanced | Page::GraphicsHdr => {
            Some((KIND_SHELL_GRAPHICS, ScrollDomain::Graphics))
        }
        Page::Controller | Page::PadBinds => Some((KIND_SHELL_CONTROLLER, ScrollDomain::Controller)),
        Page::ControllerRadial => Some((KIND_SHELL_RADIAL, ScrollDomain::Controller)),
        Page::ControllerRadialPick => Some((KIND_SHELL_RADIAL_PICK, ScrollDomain::Controller)),
        Page::ShaderPacks | Page::ShaderOptions => Some((KIND_SHELL_SHADER, ScrollDomain::Shaders)),
        Page::Extras => Some((KIND_SHELL_EXTRAS, ScrollDomain::Extras)),
        Page::PackOptions => Some((KIND_SHELL_PACK_OPTIONS, ScrollDomain::Extras)),
        _ => None,
    }
}

fn shell_scroll_get(options: &OptionsUi, kind: u16) -> Option<(f64, bool)> {
    let s = match kind {
        KIND_SHELL_GRAPHICS => &options.graphics.scroll,
        KIND_SHELL_CONTROLLER => &options.controller.scroll,
        KIND_SHELL_RADIAL => &options.radial.scroll,
        KIND_SHELL_RADIAL_PICK => &options.radial_pick.scroll,
        KIND_SHELL_SHADER => &options.shader.scroll,
        KIND_SHELL_EXTRAS => &options.extras.scroll,
        KIND_SHELL_PACK_OPTIONS => &options.pack_options.scroll,
        _ => return None,
    };
    Some((f64::from(s.amount), s.held()))
}

fn shell_scroll_set(options: &mut OptionsUi, kind: u16, value: f64) {
    let s = match kind {
        KIND_SHELL_GRAPHICS => &mut options.graphics.scroll,
        KIND_SHELL_CONTROLLER => &mut options.controller.scroll,
        KIND_SHELL_RADIAL => &mut options.radial.scroll,
        KIND_SHELL_RADIAL_PICK => &mut options.radial_pick.scroll,
        KIND_SHELL_SHADER => &mut options.shader.scroll,
        KIND_SHELL_EXTRAS => &mut options.extras.scroll,
        KIND_SHELL_PACK_OPTIONS => &mut options.pack_options.scroll,
        _ => return,
    };
    s.amount = value as f32;
}

/// Flat `OptionsUi` pages NOT already handled by `lists_native::classic`.
fn universal_flat_domain(game: &Game<'_>, page: Page) -> Option<ScrollDomain> {
    if game.ui.options.resource_error.is_some() {
        return None;
    }
    match page {
        Page::Main | Page::Video | Page::Online | Page::Credits => Some(ScrollDomain::Vanilla),
        Page::Horizon | Page::Pvp | Page::Music | Page::Agent => Some(ScrollDomain::Extras),
        Page::ModBrowser | Page::ModProject | Page::Added(_) => Some(ScrollDomain::Mods),
        Page::NativeMod(i) => {
            // Mods that replace Page::NativeMod with their own smooth-scrolling screen.
            if game
                .settings
                .mods
                .installed
                .get(i)
                .is_some_and(|row| matches!(row.id.as_str(), "smooth_scrolling" | "gui_tween" | "betterclouds"))
            {
                None
            } else {
                Some(ScrollDomain::Mods)
            }
        }
        _ => None,
    }
}

pub fn options_frame(game: &mut Game<'_>) {
    let page = game.ui.options.page();
    let owner = std::ptr::from_ref(&game.ui.options).addr();

    if game.ui.options.resource_error.is_some() {
        return;
    }

    if let Some((kind, domain)) = shell_info(page) {
        if let Some((current, held)) = shell_scroll_get(&game.ui.options, kind) {
            let key = ContainerKey::new(kind, owner, page_tag(page));
            let next = pool_frame(key, current, 0.0, MAX_UNBOUNDED, held, true, domain);
            if (next - current).abs() > 1e-4 {
                shell_scroll_set(&mut game.ui.options, kind, next);
            }
        }
        return;
    }

    if page == Page::Mods {
        if let Some(mods) = game.ui.options.mods_screen.as_mut() {
            let mods_owner = std::ptr::from_ref(&*mods).addr();
            let next_list = pool_frame(
                ContainerKey::new(KIND_MODS_LIST, mods_owner, 0),
                mods.list.amount,
                0.0,
                MAX_UNBOUNDED,
                mods.list.held.is_some(),
                true,
                ScrollDomain::Mods,
            );
            let next_panel = pool_frame(
                ContainerKey::new(KIND_MODS_PANEL, mods_owner, 1),
                mods.panel.amount,
                0.0,
                MAX_UNBOUNDED,
                mods.panel.held.is_some(),
                true,
                ScrollDomain::Mods,
            );
            mods.list.amount = next_list;
            mods.panel.amount = next_panel;
        }
        return;
    }

    if page == Page::Packs {
        if let Some(pack) = game.ui.options.pack_screen.as_mut()
            && let Some(browser) = pack.browser.as_mut()
        {
            let b_owner = std::ptr::from_ref(&*browser).addr();
            let next = pool_frame(
                ContainerKey::new(KIND_PACK_BROWSER, b_owner, 0),
                browser.scroll,
                0.0,
                MAX_UNBOUNDED,
                false,
                true,
                ScrollDomain::Extras,
            );
            if (next - browser.scroll).abs() > 1e-4 {
                browser.scroll = next;
                game.ui.options.layout_changed();
            }
        }
        return;
    }

    if page == Page::Studio {
        let key = ContainerKey::new(KIND_STUDIO, owner, 0);
        let current = f64::from(game.ui.options.studio.scroll);
        let next = pool_frame(key, current, 0.0, MAX_UNBOUNDED, false, true, ScrollDomain::Extras);
        if (next - current).abs() > 1e-4 {
            game.ui.options.studio.scroll = next as f32;
            game.ui.options.layout_changed();
        }
        return;
    }

    if let Some(domain) = universal_flat_domain(game, page) {
        let key = ContainerKey::new(KIND_OPTIONS_FLAT, owner, page_tag(page));
        let current = f64::from(game.ui.options.scroll);
        let held = game.ui.options.scrollbar_drag_y.is_some();
        let next = pool_frame(key, current, 0.0, MAX_UNBOUNDED, held, true, domain);
        if game.ui.options.scroll != next as f32 {
            game.ui.options.scroll = next as f32;
        }
    }
}

pub fn options_wheel_start(game: &mut Game<'_>, amount: f32) {
    OPTIONS_CAPTURE.replace(None);
    if !amount.is_finite() || amount == 0.0 || game.ui.options.resource_error.is_some() {
        return;
    }
    // Preserve Ctrl+Wheel GUI scale shortcut on Video Settings without interfering.
    if game.ui.options.video_open() && game.has_control_down() {
        return;
    }

    let page = game.ui.options.page();
    let owner = std::ptr::from_ref(&game.ui.options).addr();
    let is_controller = game.pad_stick_scroll();
    let is_touchpad = !is_controller && touchpad::event_is_touchpad();
    let cfg = settings::current();

    if let Some((kind, domain)) = shell_info(page) {
        let Some((current, held)) = shell_scroll_get(&game.ui.options, kind) else {
            return;
        };
        let key = ContainerKey::new(kind, owner, page_tag(page));
        let capture = POOL.with_borrow_mut(|pool| {
            pool.begin_input(
                key,
                current,
                0.0,
                MAX_UNBOUNDED,
                held,
                true,
                domain,
                is_controller,
                cfg.universal,
                cfg.entry_list.smoothness_percent,
            )
        });
        if let Some(capture) = capture {
            shell_scroll_set(&mut game.ui.options, kind, capture.working);
            OPTIONS_CAPTURE.replace(Some(OptionsWheelCapture::Shell {
                page,
                kind,
                capture,
                amount,
                touchpad: is_touchpad,
                controller: is_controller,
            }));
        }
        return;
    }

    if page == Page::Mods {
        if let Some(mods) = game.ui.options.mods_screen.as_mut() {
            let mods_owner = std::ptr::from_ref(&*mods).addr();
            let list_cap = POOL.with_borrow_mut(|pool| {
                pool.begin_input(
                    ContainerKey::new(KIND_MODS_LIST, mods_owner, 0),
                    mods.list.amount,
                    0.0,
                    MAX_UNBOUNDED,
                    mods.list.held.is_some(),
                    true,
                    ScrollDomain::Mods,
                    is_controller,
                    cfg.universal,
                    cfg.entry_list.smoothness_percent,
                )
            });
            let panel_cap = POOL.with_borrow_mut(|pool| {
                pool.begin_input(
                    ContainerKey::new(KIND_MODS_PANEL, mods_owner, 1),
                    mods.panel.amount,
                    0.0,
                    MAX_UNBOUNDED,
                    mods.panel.held.is_some(),
                    true,
                    ScrollDomain::Mods,
                    is_controller,
                    cfg.universal,
                    cfg.entry_list.smoothness_percent,
                )
            });
            if let Some(c) = list_cap {
                mods.list.amount = c.working;
            }
            if let Some(c) = panel_cap {
                mods.panel.amount = c.working;
            }
            if list_cap.is_some() || panel_cap.is_some() {
                OPTIONS_CAPTURE.replace(Some(OptionsWheelCapture::Mods {
                    owner: mods_owner,
                    list: list_cap,
                    panel: panel_cap,
                    touchpad: is_touchpad,
                    controller: is_controller,
                }));
            }
        }
        return;
    }

    if page == Page::Packs {
        if let Some(pack) = game.ui.options.pack_screen.as_mut()
            && let Some(browser) = pack.browser.as_mut()
        {
            let b_owner = std::ptr::from_ref(&*browser).addr();
            let capture = POOL.with_borrow_mut(|pool| {
                pool.begin_input(
                    ContainerKey::new(KIND_PACK_BROWSER, b_owner, 0),
                    browser.scroll,
                    0.0,
                    MAX_UNBOUNDED,
                    false,
                    true,
                    ScrollDomain::Extras,
                    is_controller,
                    cfg.universal,
                    cfg.entry_list.smoothness_percent,
                )
            });
            if let Some(capture) = capture {
                browser.scroll = capture.working;
                OPTIONS_CAPTURE.replace(Some(OptionsWheelCapture::PackBrowser {
                    owner: b_owner,
                    capture,
                    touchpad: is_touchpad,
                    controller: is_controller,
                }));
            }
        }
        return;
    }

    if page == Page::Studio {
        let current = f64::from(game.ui.options.studio.scroll);
        let capture = POOL.with_borrow_mut(|pool| {
            pool.begin_input(
                ContainerKey::new(KIND_STUDIO, owner, 0),
                current,
                0.0,
                MAX_UNBOUNDED,
                false,
                true,
                ScrollDomain::Extras,
                is_controller,
                cfg.universal,
                cfg.entry_list.smoothness_percent,
            )
        });
        if let Some(capture) = capture {
            game.ui.options.studio.scroll = capture.working as f32;
            OPTIONS_CAPTURE.replace(Some(OptionsWheelCapture::Studio {
                capture,
                touchpad: is_touchpad,
                controller: is_controller,
            }));
        }
        return;
    }

    if let Some(domain) = universal_flat_domain(game, page) {
        let held = game.ui.options.scrollbar_drag_y.is_some();
        let current = f64::from(game.ui.options.scroll);
        let capture = POOL.with_borrow_mut(|pool| {
            pool.begin_input(
                ContainerKey::new(KIND_OPTIONS_FLAT, owner, page_tag(page)),
                current,
                0.0,
                MAX_UNBOUNDED,
                held,
                true,
                domain,
                is_controller,
                cfg.universal,
                cfg.entry_list.smoothness_percent,
            )
        });
        if let Some(capture) = capture {
            game.ui.options.scroll = capture.working as f32;
            OPTIONS_CAPTURE.replace(Some(OptionsWheelCapture::Flat {
                page,
                capture,
                amount,
                touchpad: is_touchpad,
                controller: is_controller,
            }));
        }
    }
}

/// Both OptionsUi::scroll and settings_shell::Shell::scroll use 18 GUI pixels
/// per notch on the supported Horizon revisions. Rerun only the scroll-only
/// operation after the host confirms it did not hand the event to a control.
fn options_pixel_wheel_target(
    game: &mut Game<'_>,
    shell_kind: Option<u16>,
    capture: InputCapture,
    accepted: f64,
    amount: f32,
    is_touchpad: bool,
    is_controller: bool,
) -> (f64, smooth_scrolling_core::universal_scroll::UniversalSettings) {
    let cfg = settings::current();
    if is_controller || is_touchpad || (accepted - capture.working).abs() <= 1e-4 {
        return (accepted, cfg.universal);
    }

    let calibrated = cfg.universal.wheel_amount(amount, cfg.entry_list.pixels_per_notch, 18.0);
    let accepted = if (calibrated - amount).abs() < 1e-4 {
        accepted
    } else if shell_kind.is_none() && accepted < capture.working {
        // Scrolling up toward 0.0 never hits the bottom bound: compute directly without a second layout rebuild.
        (capture.working - f64::from(calibrated) * 18.0).max(0.0)
    } else {
        let size = game.gui_size();
        let options = &mut game.ui.options;
        if let Some(kind) = shell_kind {
            shell_scroll_set(options, kind, capture.working);
            // Shells route directly to their scroll gesture and ignore the cursor.
            options.scroll_at(&game.settings, size, (0.0, 0.0), calibrated);
            shell_scroll_get(options, kind).map_or(accepted, |(offset, _)| offset)
        } else {
            options.scroll = capture.working as f32;
            options.scroll(&game.settings, size, calibrated);
            f64::from(options.scroll)
        }
    };
    // The calibrated host call already applied the universal speed setting.
    let universal = smooth_scrolling_core::universal_scroll::UniversalSettings {
        speed_percent: 100.0,
        ..cfg.universal
    };
    (accepted, universal)
}

pub fn options_wheel_end(game: &mut Game<'_>) {
    let Some(captured) = OPTIONS_CAPTURE.take() else {
        return;
    };
    let cfg = settings::current();

    match captured {
        OptionsWheelCapture::Shell {
            page,
            kind,
            capture,
            amount,
            touchpad: is_touchpad,
            controller: is_controller,
        } => {
            if game.ui.options.page() != page {
                return;
            }
            let Some((accepted, _)) = shell_scroll_get(&game.ui.options, kind) else {
                return;
            };
            let (accepted, universal) =
                options_pixel_wheel_target(game, Some(kind), capture, accepted, amount, is_touchpad, is_controller);
            let (next, scrolled) = POOL.with_borrow_mut(|pool| {
                pool.end_input(
                    capture,
                    accepted,
                    is_touchpad,
                    is_controller,
                    universal,
                    cfg.entry_list.smoothness_percent,
                )
            });
            shell_scroll_set(&mut game.ui.options, kind, next);
            if scrolled && !is_controller {
                touchpad::set_wheel_accepted(true);
            }
        }
        OptionsWheelCapture::Mods {
            owner,
            list,
            panel,
            touchpad: is_touchpad,
            controller: is_controller,
        } => {
            let Some(mods) = game.ui.options.mods_screen.as_mut() else {
                return;
            };
            if std::ptr::from_ref(&*mods).addr() != owner {
                return;
            }
            let mut any_scrolled = false;
            if let Some(cap) = list {
                let (next, scrolled) = POOL.with_borrow_mut(|pool| {
                    pool.end_input(
                        cap,
                        mods.list.amount,
                        is_touchpad,
                        is_controller,
                        cfg.universal,
                        cfg.entry_list.smoothness_percent,
                    )
                });
                mods.list.amount = next;
                any_scrolled |= scrolled;
            }
            if let Some(cap) = panel {
                let (next, scrolled) = POOL.with_borrow_mut(|pool| {
                    pool.end_input(
                        cap,
                        mods.panel.amount,
                        is_touchpad,
                        is_controller,
                        cfg.universal,
                        cfg.entry_list.smoothness_percent,
                    )
                });
                mods.panel.amount = next;
                any_scrolled |= scrolled;
            }
            if any_scrolled && !is_controller {
                touchpad::set_wheel_accepted(true);
            }
        }
        OptionsWheelCapture::PackBrowser {
            owner,
            capture,
            touchpad: is_touchpad,
            controller: is_controller,
        } => {
            let Some(pack) = game.ui.options.pack_screen.as_mut() else {
                return;
            };
            let Some(browser) = pack.browser.as_mut() else {
                return;
            };
            if std::ptr::from_ref(&*browser).addr() != owner {
                return;
            }
            let (next, scrolled) = POOL.with_borrow_mut(|pool| {
                pool.end_input(
                    capture,
                    browser.scroll,
                    is_touchpad,
                    is_controller,
                    cfg.universal,
                    cfg.entry_list.smoothness_percent,
                )
            });
            browser.scroll = next;
            if scrolled {
                game.ui.options.layout_changed();
                if !is_controller {
                    touchpad::set_wheel_accepted(true);
                }
            }
        }
        OptionsWheelCapture::Studio {
            capture,
            touchpad: is_touchpad,
            controller: is_controller,
        } => {
            if game.ui.options.page() != Page::Studio {
                return;
            }
            let accepted = f64::from(game.ui.options.studio.scroll);
            let (next, scrolled) = POOL.with_borrow_mut(|pool| {
                pool.end_input(
                    capture,
                    accepted,
                    is_touchpad,
                    is_controller,
                    cfg.universal,
                    cfg.entry_list.smoothness_percent,
                )
            });
            game.ui.options.studio.scroll = next as f32;
            if scrolled {
                game.ui.options.layout_changed();
                if !is_controller {
                    touchpad::set_wheel_accepted(true);
                }
            }
        }
        OptionsWheelCapture::Flat {
            page,
            capture,
            amount,
            touchpad: is_touchpad,
            controller: is_controller,
        } => {
            if game.ui.options.page() != page {
                return;
            }
            let accepted = f64::from(game.ui.options.scroll);
            let (accepted, universal) =
                options_pixel_wheel_target(game, None, capture, accepted, amount, is_touchpad, is_controller);
            let (next, scrolled) = POOL.with_borrow_mut(|pool| {
                pool.end_input(
                    capture,
                    accepted,
                    is_touchpad,
                    is_controller,
                    universal,
                    cfg.entry_list.smoothness_percent,
                )
            });
            game.ui.options.scroll = next as f32;
            if scrolled && !is_controller {
                touchpad::set_wheel_accepted(true);
            }
        }
    }
}

pub fn options_key_start(game: &Game<'_>) {
    OPTIONS_KEY_CAPTURE.replace(None);
    if game.ui.options.resource_error.is_some() {
        return;
    }
    let page = game.ui.options.page();
    let owner = std::ptr::from_ref(&game.ui.options).addr();

    if let Some((kind, domain)) = shell_info(page)
        && let Some((before, held)) = shell_scroll_get(&game.ui.options, kind)
        && !held
    {
        OPTIONS_KEY_CAPTURE.replace(Some(KeyJumpCapture {
            key: ContainerKey::new(kind, owner, page_tag(page)),
            domain,
            before,
            page: Some(page),
        }));
        return;
    }

    if page == Page::Mods
        && let Some(mods) = game.ui.options.mods_screen.as_ref()
        && mods.list.held.is_none()
    {
        let mods_owner = std::ptr::from_ref(&*mods).addr();
        OPTIONS_KEY_CAPTURE.replace(Some(KeyJumpCapture {
            key: ContainerKey::new(KIND_MODS_LIST, mods_owner, 0),
            domain: ScrollDomain::Mods,
            before: mods.list.amount,
            page: Some(page),
        }));
        return;
    }

    if let Some(domain) = universal_flat_domain(game, page)
        && game.ui.options.scrollbar_drag_y.is_none()
    {
        OPTIONS_KEY_CAPTURE.replace(Some(KeyJumpCapture {
            key: ContainerKey::new(KIND_OPTIONS_FLAT, owner, page_tag(page)),
            domain,
            before: f64::from(game.ui.options.scroll),
            page: Some(page),
        }));
    }
}

pub fn options_key_end(game: &mut Game<'_>) {
    let Some(cap) = OPTIONS_KEY_CAPTURE.take() else {
        return;
    };
    let page = game.ui.options.page();
    if cap.page != Some(page) {
        return;
    }
    let is_controller = game.pad_synthetic_input();

    if let Some((kind, _)) = shell_info(page)
        && let Some((after, held)) = shell_scroll_get(&game.ui.options, kind)
    {
        let next = pool_accept_jump(
            cap.key,
            cap.before,
            after,
            0.0,
            MAX_UNBOUNDED,
            held,
            true,
            cap.domain,
            is_controller,
        );
        shell_scroll_set(&mut game.ui.options, kind, next);
        return;
    }

    if page == Page::Mods
        && let Some(mods) = game.ui.options.mods_screen.as_mut()
    {
        let next = pool_accept_jump(
            cap.key,
            cap.before,
            mods.list.amount,
            0.0,
            MAX_UNBOUNDED,
            mods.list.held.is_some(),
            true,
            cap.domain,
            is_controller,
        );
        mods.list.amount = next;
        return;
    }

    if universal_flat_domain(game, page).is_some() {
        let after = f64::from(game.ui.options.scroll);
        let next = pool_accept_jump(
            cap.key,
            cap.before,
            after,
            0.0,
            MAX_UNBOUNDED,
            game.ui.options.scrollbar_drag_y.is_some(),
            true,
            cap.domain,
            is_controller,
        );
        if game.ui.options.scroll != next as f32 {
            game.ui.options.scroll = next as f32;
        }
    }
}

// ---------------------------------------------------------------------------
// Title Sub-Screens (Game Rules, Superflat Layers & Presets, Single-Biome /
// Buffet, Missing Mods, Realms main + subscreens).
// ---------------------------------------------------------------------------

fn realms_sub_scrolls<'a>(
    screen: &'a mut realms::Screen,
) -> (Option<(u32, &'a mut horizon_client::ui::Scroll)>, Option<(u32, &'a mut horizon_client::ui::Scroll)>) {
    match &mut screen.subscreen {
        realms::SubScreen::PendingInvites { scroll, .. } => (Some((1, scroll)), None),
        realms::SubScreen::Backups { scroll, .. } => (Some((2, scroll)), None),
        realms::SubScreen::BackupInfo { list_scroll, scroll, .. } => (Some((3, list_scroll)), Some((4, scroll))),
        realms::SubScreen::Configure { players_scroll, .. } => {
            (Some((5, players_scroll)), Some((6, &mut screen.settings_scroll)))
        }
        realms::SubScreen::RegionPreference { scroll, .. } => (Some((7, scroll)), None),
        realms::SubScreen::TemplateList { scroll, .. } => (Some((8, scroll)), None),
        realms::SubScreen::UploadSelect { scroll, .. } => (Some((9, scroll)), None),
        realms::SubScreen::AddRealm { scroll, .. } => (Some((10, scroll)), None),
        _ => (None, None),
    }
}

pub fn title_frame(title: &mut Title) {
    let owner = std::ptr::from_ref(&*title).addr();

    if let Some(rules) = title.rules.borrow_mut().as_mut() {
        let next = pool_frame(
            ContainerKey::new(KIND_TITLE_RULES, owner, 0),
            f64::from(rules.scroll.amount),
            0.0,
            MAX_UNBOUNDED,
            rules.scroll.held(),
            true,
            ScrollDomain::Vanilla,
        );
        rules.scroll.amount = next as f32;
        return;
    }

    match &mut title.mode {
        TitleMode::CreateFlat { flat, .. } => {
            let next_layers = pool_frame(
                ContainerKey::new(KIND_TITLE_FLAT_LAYERS, owner, 0),
                f64::from(flat.scroll.amount),
                0.0,
                MAX_UNBOUNDED,
                flat.scroll.held(),
                true,
                ScrollDomain::Vanilla,
            );
            flat.scroll.amount = next_layers as f32;
            let next_presets = pool_frame(
                ContainerKey::new(KIND_TITLE_FLAT_PRESETS, owner, 1),
                f64::from(flat.preset_scroll.amount),
                0.0,
                MAX_UNBOUNDED,
                flat.preset_scroll.held(),
                true,
                ScrollDomain::Vanilla,
            );
            flat.preset_scroll.amount = next_presets as f32;
        }
        TitleMode::CreateBuffet { buffet, .. } => {
            let next = pool_frame(
                ContainerKey::new(KIND_TITLE_BUFFET, owner, 0),
                f64::from(buffet.scroll.amount),
                0.0,
                MAX_UNBOUNDED,
                buffet.scroll.held(),
                true,
                ScrollDomain::Vanilla,
            );
            buffet.scroll.amount = next as f32;
        }
        TitleMode::MissingMods { .. } => {
            let mut sc = title.scroll.get();
            let next = pool_frame(
                ContainerKey::new(KIND_TITLE_MISSING_MODS, owner, 0),
                f64::from(sc.amount),
                0.0,
                MAX_UNBOUNDED,
                sc.held(),
                true,
                ScrollDomain::Vanilla,
            );
            sc.amount = next as f32;
            title.scroll.set(sc);
        }
        TitleMode::Realms(screen) => {
            let next_main = pool_frame(
                ContainerKey::new(KIND_TITLE_REALMS, owner, 0),
                f64::from(screen.main_scroll.amount),
                0.0,
                MAX_UNBOUNDED,
                screen.main_scroll.held(),
                true,
                ScrollDomain::Vanilla,
            );
            screen.main_scroll.amount = next_main as f32;
            let (s1, s2) = realms_sub_scrolls(screen);
            if let Some((sub, sc)) = s1 {
                let next = pool_frame(
                    ContainerKey::new(KIND_TITLE_REALMS, owner, sub),
                    f64::from(sc.amount),
                    0.0,
                    MAX_UNBOUNDED,
                    sc.held(),
                    true,
                    ScrollDomain::Vanilla,
                );
                sc.amount = next as f32;
            }
            if let Some((sub, sc)) = s2 {
                let next = pool_frame(
                    ContainerKey::new(KIND_TITLE_REALMS, owner, sub),
                    f64::from(sc.amount),
                    0.0,
                    MAX_UNBOUNDED,
                    sc.held(),
                    true,
                    ScrollDomain::Vanilla,
                );
                sc.amount = next as f32;
            }
        }
        _ => {}
    }
}

pub fn title_wheel_start(game: &mut Game<'_>, event: &WindowEvent) {
    TITLE_CAPTURE.replace(None);
    let WindowEvent::MouseWheel { .. } = event else {
        return;
    };
    if game.screen != Screen::Playing || game.prompt_open() {
        return;
    }
    let is_controller = game.pad_stick_scroll();
    if game.pad_synthetic_input() && !is_controller {
        return;
    }
    let is_touchpad = !is_controller && touchpad::event_is_touchpad();
    let cfg = settings::current();
    let Some(title) = game.title.as_mut() else {
        return;
    };
    let owner = std::ptr::from_ref(&*title).addr();

    if let Some(rules) = title.rules.borrow_mut().as_mut() {
        let capture = POOL.with_borrow_mut(|pool| {
            pool.begin_input(
                ContainerKey::new(KIND_TITLE_RULES, owner, 0),
                f64::from(rules.scroll.amount),
                0.0,
                MAX_UNBOUNDED,
                rules.scroll.held(),
                true,
                ScrollDomain::Vanilla,
                is_controller,
                cfg.universal,
                cfg.entry_list.smoothness_percent,
            )
        });
        if let Some(capture) = capture {
            rules.scroll.amount = capture.working as f32;
            TITLE_CAPTURE.replace(Some(TitleWheelCapture::Rules {
                owner,
                capture,
                touchpad: is_touchpad,
                controller: is_controller,
            }));
        }
        return;
    }

    match &mut title.mode {
        TitleMode::CreateFlat { flat, .. } => {
            let layers = POOL.with_borrow_mut(|pool| {
                pool.begin_input(
                    ContainerKey::new(KIND_TITLE_FLAT_LAYERS, owner, 0),
                    f64::from(flat.scroll.amount),
                    0.0,
                    MAX_UNBOUNDED,
                    flat.scroll.held(),
                    true,
                    ScrollDomain::Vanilla,
                    is_controller,
                    cfg.universal,
                    cfg.entry_list.smoothness_percent,
                )
            });
            let presets = POOL.with_borrow_mut(|pool| {
                pool.begin_input(
                    ContainerKey::new(KIND_TITLE_FLAT_PRESETS, owner, 1),
                    f64::from(flat.preset_scroll.amount),
                    0.0,
                    MAX_UNBOUNDED,
                    flat.preset_scroll.held(),
                    true,
                    ScrollDomain::Vanilla,
                    is_controller,
                    cfg.universal,
                    cfg.entry_list.smoothness_percent,
                )
            });
            if let Some(c) = layers {
                flat.scroll.amount = c.working as f32;
            }
            if let Some(c) = presets {
                flat.preset_scroll.amount = c.working as f32;
            }
            if layers.is_some() || presets.is_some() {
                TITLE_CAPTURE.replace(Some(TitleWheelCapture::Flat {
                    owner,
                    layers,
                    presets,
                    touchpad: is_touchpad,
                    controller: is_controller,
                }));
            }
        }
        TitleMode::CreateBuffet { buffet, .. } => {
            let capture = POOL.with_borrow_mut(|pool| {
                pool.begin_input(
                    ContainerKey::new(KIND_TITLE_BUFFET, owner, 0),
                    f64::from(buffet.scroll.amount),
                    0.0,
                    MAX_UNBOUNDED,
                    buffet.scroll.held(),
                    true,
                    ScrollDomain::Vanilla,
                    is_controller,
                    cfg.universal,
                    cfg.entry_list.smoothness_percent,
                )
            });
            if let Some(capture) = capture {
                buffet.scroll.amount = capture.working as f32;
                TITLE_CAPTURE.replace(Some(TitleWheelCapture::Buffet {
                    owner,
                    capture,
                    touchpad: is_touchpad,
                    controller: is_controller,
                }));
            }
        }
        TitleMode::MissingMods { .. } => {
            let mut sc = title.scroll.get();
            let capture = POOL.with_borrow_mut(|pool| {
                pool.begin_input(
                    ContainerKey::new(KIND_TITLE_MISSING_MODS, owner, 0),
                    f64::from(sc.amount),
                    0.0,
                    MAX_UNBOUNDED,
                    sc.held(),
                    true,
                    ScrollDomain::Vanilla,
                    is_controller,
                    cfg.universal,
                    cfg.entry_list.smoothness_percent,
                )
            });
            if let Some(capture) = capture {
                sc.amount = capture.working as f32;
                title.scroll.set(sc);
                TITLE_CAPTURE.replace(Some(TitleWheelCapture::MissingMods {
                    owner,
                    capture,
                    touchpad: is_touchpad,
                    controller: is_controller,
                }));
            }
        }
        TitleMode::Realms(screen) => {
            let main = POOL.with_borrow_mut(|pool| {
                pool.begin_input(
                    ContainerKey::new(KIND_TITLE_REALMS, owner, 0),
                    f64::from(screen.main_scroll.amount),
                    0.0,
                    MAX_UNBOUNDED,
                    screen.main_scroll.held(),
                    true,
                    ScrollDomain::Vanilla,
                    is_controller,
                    cfg.universal,
                    cfg.entry_list.smoothness_percent,
                )
            });
            if let Some(c) = main {
                screen.main_scroll.amount = c.working as f32;
            }
            let (s1, s2) = realms_sub_scrolls(screen);
            let sub = s1.and_then(|(id, sc)| {
                let cap = POOL.with_borrow_mut(|pool| {
                    pool.begin_input(
                        ContainerKey::new(KIND_TITLE_REALMS, owner, id),
                        f64::from(sc.amount),
                        0.0,
                        MAX_UNBOUNDED,
                        sc.held(),
                        true,
                        ScrollDomain::Vanilla,
                        is_controller,
                        cfg.universal,
                        cfg.entry_list.smoothness_percent,
                    )
                })?;
                sc.amount = cap.working as f32;
                Some((id, cap))
            });
            let sub2 = s2.and_then(|(id, sc)| {
                let cap = POOL.with_borrow_mut(|pool| {
                    pool.begin_input(
                        ContainerKey::new(KIND_TITLE_REALMS, owner, id),
                        f64::from(sc.amount),
                        0.0,
                        MAX_UNBOUNDED,
                        sc.held(),
                        true,
                        ScrollDomain::Vanilla,
                        is_controller,
                        cfg.universal,
                        cfg.entry_list.smoothness_percent,
                    )
                })?;
                sc.amount = cap.working as f32;
                Some((id, cap))
            });
            if main.is_some() || sub.is_some() || sub2.is_some() {
                TITLE_CAPTURE.replace(Some(TitleWheelCapture::Realms {
                    owner,
                    main,
                    sub,
                    sub2,
                    touchpad: is_touchpad,
                    controller: is_controller,
                }));
            }
        }
        _ => {}
    }
}

pub fn title_wheel_end(game: &mut Game<'_>) {
    let Some(captured) = TITLE_CAPTURE.take() else {
        return;
    };
    let Some(title) = game.title.as_mut() else {
        return;
    };
    let owner = std::ptr::from_ref(&*title).addr();
    let cfg = settings::current();

    match captured {
        TitleWheelCapture::Rules {
            owner: cap_owner,
            capture,
            touchpad: is_touchpad,
            controller: is_controller,
        } => {
            if owner != cap_owner {
                return;
            }
            if let Some(rules) = title.rules.borrow_mut().as_mut() {
                let (next, scrolled) = POOL.with_borrow_mut(|pool| {
                    pool.end_input(
                        capture,
                        f64::from(rules.scroll.amount),
                        is_touchpad,
                        is_controller,
                        cfg.universal,
                        cfg.entry_list.smoothness_percent,
                    )
                });
                rules.scroll.amount = next as f32;
                if scrolled && !is_controller {
                    touchpad::set_wheel_accepted(true);
                }
            }
        }
        TitleWheelCapture::Flat {
            owner: cap_owner,
            layers,
            presets,
            touchpad: is_touchpad,
            controller: is_controller,
        } => {
            if owner != cap_owner {
                return;
            }
            if let TitleMode::CreateFlat { flat, .. } = &mut title.mode {
                let mut any = false;
                if let Some(cap) = layers {
                    let (next, scrolled) = POOL.with_borrow_mut(|pool| {
                        pool.end_input(
                            cap,
                            f64::from(flat.scroll.amount),
                            is_touchpad,
                            is_controller,
                            cfg.universal,
                            cfg.entry_list.smoothness_percent,
                        )
                    });
                    flat.scroll.amount = next as f32;
                    any |= scrolled;
                }
                if let Some(cap) = presets {
                    let (next, scrolled) = POOL.with_borrow_mut(|pool| {
                        pool.end_input(
                            cap,
                            f64::from(flat.preset_scroll.amount),
                            is_touchpad,
                            is_controller,
                            cfg.universal,
                            cfg.entry_list.smoothness_percent,
                        )
                    });
                    flat.preset_scroll.amount = next as f32;
                    any |= scrolled;
                }
                if any && !is_controller {
                    touchpad::set_wheel_accepted(true);
                }
            }
        }
        TitleWheelCapture::Buffet {
            owner: cap_owner,
            capture,
            touchpad: is_touchpad,
            controller: is_controller,
        } => {
            if owner != cap_owner {
                return;
            }
            if let TitleMode::CreateBuffet { buffet, .. } = &mut title.mode {
                let (next, scrolled) = POOL.with_borrow_mut(|pool| {
                    pool.end_input(
                        capture,
                        f64::from(buffet.scroll.amount),
                        is_touchpad,
                        is_controller,
                        cfg.universal,
                        cfg.entry_list.smoothness_percent,
                    )
                });
                buffet.scroll.amount = next as f32;
                if scrolled && !is_controller {
                    touchpad::set_wheel_accepted(true);
                }
            }
        }
        TitleWheelCapture::MissingMods {
            owner: cap_owner,
            capture,
            touchpad: is_touchpad,
            controller: is_controller,
        } => {
            if owner != cap_owner {
                return;
            }
            if matches!(title.mode, TitleMode::MissingMods { .. }) {
                let mut sc = title.scroll.get();
                let (next, scrolled) = POOL.with_borrow_mut(|pool| {
                    pool.end_input(
                        capture,
                        f64::from(sc.amount),
                        is_touchpad,
                        is_controller,
                        cfg.universal,
                        cfg.entry_list.smoothness_percent,
                    )
                });
                sc.amount = next as f32;
                title.scroll.set(sc);
                if scrolled && !is_controller {
                    touchpad::set_wheel_accepted(true);
                }
            }
        }
        TitleWheelCapture::Realms {
            owner: cap_owner,
            main,
            sub,
            sub2,
            touchpad: is_touchpad,
            controller: is_controller,
        } => {
            if owner != cap_owner {
                return;
            }
            if let TitleMode::Realms(screen) = &mut title.mode {
                let mut any = false;
                if let Some(cap) = main {
                    let (next, scrolled) = POOL.with_borrow_mut(|pool| {
                        pool.end_input(
                            cap,
                            f64::from(screen.main_scroll.amount),
                            is_touchpad,
                            is_controller,
                            cfg.universal,
                            cfg.entry_list.smoothness_percent,
                        )
                    });
                    screen.main_scroll.amount = next as f32;
                    any |= scrolled;
                }
                let (s1, s2) = realms_sub_scrolls(screen);
                if let (Some((cid, cap)), Some((id, sc))) = (sub, s1)
                    && cid == id
                {
                    let (next, scrolled) = POOL.with_borrow_mut(|pool| {
                        pool.end_input(
                            cap,
                            f64::from(sc.amount),
                            is_touchpad,
                            is_controller,
                            cfg.universal,
                            cfg.entry_list.smoothness_percent,
                        )
                    });
                    sc.amount = next as f32;
                    any |= scrolled;
                }
                if let (Some((cid, cap)), Some((id, sc))) = (sub2, s2)
                    && cid == id
                {
                    let (next, scrolled) = POOL.with_borrow_mut(|pool| {
                        pool.end_input(
                            cap,
                            f64::from(sc.amount),
                            is_touchpad,
                            is_controller,
                            cfg.universal,
                            cfg.entry_list.smoothness_percent,
                        )
                    });
                    sc.amount = next as f32;
                    any |= scrolled;
                }
                if any && !is_controller {
                    touchpad::set_wheel_accepted(true);
                }
            }
        }
    }
}
