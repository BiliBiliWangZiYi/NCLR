//! `sp.SPConfigScreen` (opened from `SPModMenuIntegration`) and the `ConfirmLinkScreen` its link
//! buttons open, as a Horizon mod screen: the same layout, controls and behaviour, drawn with
//! Horizon's own button and text-field widgets. Mod Menu has no counterpart on Horizon, so the
//! screen opens from a key binding ("Open Smart Particles Settings", unbound until set in Controls).
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use mod_api::client::widgets::{Button, Outcome, TextField, WidgetId, Widgets};
use mod_api::{ClientHost, DrawContext, ScreenView, Text};

use crate::sp_config::{DEFAULT_PARTICLE_LIMIT, SPConfig, clamp_particle_limit};
use crate::sp_mod::MOD_ID;

const CONTROL_WIDTH: f32 = 220.0;
const CONTROL_HEIGHT: f32 = 20.0;
const WHITE: u32 = 0xFFFF_FFFF;

/// `Component.translatable("chat.link.confirm")`, the title `ConfirmLinkScreen` shows.
const CONFIRM_TITLE: &str = "Are you sure you want to open the following website?";

struct Ids {
    culling: WidgetId,
    limit: WidgetId,
    reset: WidgetId,
    save: WidgetId,
    kofi: WidgetId,
    modrinth: WidgetId,
    curseforge: WidgetId,
}

struct ConfirmIds {
    yes: WidgetId,
    copy: WidgetId,
    no: WidgetId,
}

/// The screen: its fields (`smartCulling`), its widgets, the size `init()` last ran at.
pub struct SPConfigScreen {
    smart_culling: bool,
    size: [f32; 2],
    widgets: Widgets,
    ids: Option<Ids>,
    /// The `ConfirmLinkScreen` over it, when a link button was pressed.
    confirm: Option<(String, Widgets, ConfirmIds)>,
}

static CLOSE_REQUESTED: AtomicBool = AtomicBool::new(false);

static SCREEN: Mutex<Option<SPConfigScreen>> = Mutex::new(None);

/// The key binding's id (`KeyMappingRegistration`).
pub const OPEN_KEY: &str = "open_config";

/// `SPModMenuIntegration.getModConfigScreenFactory()`: `new SPConfigScreen(parent)`.
pub fn open(host: &mut dyn ClientHost) {
    *SCREEN.lock().unwrap() = Some(SPConfigScreen {
        smart_culling: SPConfig::get().smart_camera_culling,
        size: [0.0, 0.0],
        widgets: Widgets::new(),
        ids: None,
        confirm: None,
    });
    host.mod_screen_open(MOD_ID);
}

fn is_open(host: &dyn ClientHost) -> bool {
    host.mod_screen() == Some(MOD_ID)
}

fn label(text: &str) -> Text {
    Text::literal(text)
}

fn on_off(name: &str, value: bool) -> Text {
    Text::literal(format!("{name}: {}", if value { "ON" } else { "OFF" }))
}

impl SPConfigScreen {
    /// `init()`.
    fn init(&mut self, width: f32, height: f32) {
        self.size = [width, height];
        self.widgets = Widgets::new();
        let x = (width / 2.0 - CONTROL_WIDTH / 2.0).floor();
        let y = (height / 4.0).floor() + 20.0;

        let culling = self.widgets.add_button(Button::new(
            [x, y, CONTROL_WIDTH, CONTROL_HEIGHT],
            on_off("Smart Camera Culling", self.smart_culling),
        ));

        let mut field = TextField::new([x, y + 38.0, CONTROL_WIDTH, CONTROL_HEIGHT], 7);
        field.set_value(&SPConfig::get().particle_limit.to_string());
        let limit = self.widgets.add_text_field(field);

        let reset =
            self.widgets.add_button(Button::new([x, y + 66.0, CONTROL_WIDTH, CONTROL_HEIGHT], label("Reset Defaults")));
        let save =
            self.widgets.add_button(Button::new([x, y + 90.0, CONTROL_WIDTH, CONTROL_HEIGHT], label("Save & Close")));

        let link_width = 68.0;
        let spacing = 8.0;
        let links_width = link_width * 3.0 + spacing * 2.0;
        let start_x = (width / 2.0 - links_width / 2.0).floor();
        let link_y = y + 122.0;
        let kofi =
            self.widgets.add_button(Button::new([start_x, link_y, link_width, CONTROL_HEIGHT], label("Ko-fi")));
        let modrinth = self.widgets.add_button(Button::new(
            [start_x + link_width + spacing, link_y, link_width, CONTROL_HEIGHT],
            label("Modrinth"),
        ));
        let curseforge = self.widgets.add_button(Button::new(
            [start_x + (link_width + spacing) * 2.0, link_y, link_width, CONTROL_HEIGHT],
            label("CurseForge"),
        ));
        self.ids = Some(Ids { culling, limit, reset, save, kofi, modrinth, curseforge });
    }

    /// `saveSettings()`.
    fn save_settings(&self) {
        let mut config = SPConfig::get();
        config.smart_camera_culling = self.smart_culling;

        let mut parsed = DEFAULT_PARTICLE_LIMIT;
        if let (Some(ids), true) = (&self.ids, true) {
            let text = self.widgets.text_field(ids.limit).map(|f| f.value().to_string()).unwrap_or_default();
            if !text.is_empty() {
                // Integer.parseInt: an optional sign and digits only; anything else keeps the default.
                if let Ok(value) = text.parse::<i32>() {
                    parsed = value;
                }
            }
        }
        config.particle_limit = clamp_particle_limit(parsed);
        SPConfig::set(config);
        SPConfig::save();
    }

    /// A press on one of the screen's buttons.
    fn pressed(&mut self, host: &dyn ClientHost, id: WidgetId) {
        let Some(ids) = &self.ids else {
            return;
        };
        if id == ids.culling {
            // CycleButton.onOffBuilder: a click flips the value.
            self.smart_culling = !self.smart_culling;
            if let Some(button) = self.widgets.button_mut(ids.culling) {
                button.label = on_off("Smart Camera Culling", self.smart_culling);
            }
        } else if id == ids.reset {
            self.smart_culling = true;
            if let Some(button) = self.widgets.button_mut(ids.culling) {
                button.label = on_off("Smart Camera Culling", true);
            }
            if let Some(field) = self.widgets.text_field_mut(ids.limit) {
                field.set_value(&DEFAULT_PARTICLE_LIMIT.to_string());
            }
        } else if id == ids.save {
            self.save_settings();
            // `setScreen(parent)`: the hook has no `&mut` host, so the tick closes it.
            CLOSE_REQUESTED.store(true, Ordering::SeqCst);
        } else if id == ids.kofi {
            self.open_link(host, "https://ko-fi.com/andrewchedid");
        } else if id == ids.modrinth {
            self.open_link(host, "https://modrinth.com/mod/smart-particles");
        } else if id == ids.curseforge {
            self.open_link(host, "https://www.curseforge.com/minecraft/mc-mods/smart-particles");
        }
    }

    /// `openLink(url)`: a `ConfirmLinkScreen` over this screen.
    fn open_link(&mut self, _host: &dyn ClientHost, url: &str) {
        let [width, height] = self.size;
        let mut widgets = Widgets::new();
        let y = (height / 6.0).floor() + 96.0;
        let button_width = 100.0;
        let spacing = 4.0;
        let total = button_width * 3.0 + spacing * 2.0;
        let x = (width / 2.0 - total / 2.0).floor();
        let yes = widgets.add_button(Button::new([x, y, button_width, CONTROL_HEIGHT], label("Yes")));
        let copy = widgets.add_button(Button::new(
            [x + button_width + spacing, y, button_width, CONTROL_HEIGHT],
            label("Copy to Clipboard"),
        ));
        let no = widgets.add_button(Button::new([x + (button_width + spacing) * 2.0, y, button_width, CONTROL_HEIGHT], label("No")));
        self.confirm = Some((url.to_string(), widgets, ConfirmIds { yes, copy, no }));
    }

    fn confirm_pressed(&mut self, host: &dyn ClientHost, id: WidgetId) {
        let Some((url, _, ids)) = &self.confirm else {
            return;
        };
        if id == ids.yes {
            let _ = &url;
            self.confirm = None;
        } else if id == ids.copy {
            let _ = &url;
        } else if id == ids.no {
            self.confirm = None;
        }
    }
}

/// `Screen.extractRenderState`, in `screen_render_post`.
pub fn draw(host: &dyn ClientHost, draw: &mut dyn DrawContext, screen: &ScreenView<'_>) {
    if !is_open(host) {
        return;
    }
    let mut guard = SCREEN.lock().unwrap();
    let Some(this) = guard.as_mut() else {
        return;
    };
    let [_, _, width, height] = screen.rect;
    if this.ids.is_none() || this.size != [width, height] {
        this.init(width, height);
    }
    draw.blur_behind();
    draw.draw_menu_background([0.0, 0.0, width, height], true);

    if let Some((url, widgets, _)) = &mut this.confirm {
        let title_width = draw.text_width(CONFIRM_TITLE);
        draw.text(CONFIRM_TITLE, [(width / 2.0 - title_width / 2.0).floor(), 70.0], WHITE, true);
        let url_width = draw.text_width(url);
        draw.text(url, [(width / 2.0 - url_width / 2.0).floor(), 90.0], WHITE, true);
        let _ = widgets.draw(draw, host, screen.mouse);
        return;
    }

    let _ = this.widgets.draw(draw, host, screen.mouse);
    let title = "Smart Particles";
    let title_width = draw.text_width(title);
    draw.text(title, [(width / 2.0 - title_width / 2.0).floor(), 20.0], WHITE, true);
    let x = (width / 2.0 - CONTROL_WIDTH / 2.0).floor();
    let label_y = (height / 4.0).floor() + 46.0;
    draw.text("Particle Limit", [x, label_y], WHITE, true);
}

fn with_widgets<R>(f: impl FnOnce(&mut SPConfigScreen) -> R) -> Option<R> {
    SCREEN.lock().unwrap().as_mut().map(f)
}

/// `mouseClicked`.
pub fn mouse_pressed(host: &dyn ClientHost, at: [f32; 2], button: i32, modifiers: u32) -> bool {
    if !is_open(host) {
        return false;
    }
    let mut guard = SCREEN.lock().unwrap();
    let Some(this) = guard.as_mut() else {
        return false;
    };
    if let Some((_, widgets, _)) = &mut this.confirm {
        let outcome = widgets.mouse_pressed(host, at, button, modifiers);
        if let Outcome::Pressed(id) = outcome {
            this.confirm_pressed(host, id);
        }
        return true;
    }
    let outcome = this.widgets.mouse_pressed(host, at, button, modifiers);
    if let Outcome::Pressed(id) = outcome {
        this.pressed(host, id);
    }
    true
}

pub fn mouse_released(host: &dyn ClientHost, button: i32) -> bool {
    if !is_open(host) {
        return false;
    }
    with_widgets(|this| match &mut this.confirm {
        Some((_, widgets, _)) => widgets.mouse_released(button).handled(),
        None => this.widgets.mouse_released(button).handled(),
    })
    .unwrap_or(false)
}

pub fn mouse_dragged(host: &dyn ClientHost, at: [f32; 2], button: i32) -> bool {
    if !is_open(host) {
        return false;
    }
    with_widgets(|this| match &mut this.confirm {
        Some((_, widgets, _)) => widgets.mouse_dragged(host, at, button).handled(),
        None => this.widgets.mouse_dragged(host, at, button).handled(),
    })
    .unwrap_or(false)
}

pub fn key_pressed(host: &dyn ClientHost, key: &str, modifiers: u32) -> bool {
    if !is_open(host) {
        return false;
    }
    let mut guard = SCREEN.lock().unwrap();
    let Some(this) = guard.as_mut() else {
        return false;
    };
    if let Some((_, widgets, _)) = &mut this.confirm {
        let outcome = widgets.key_pressed(host, key, modifiers);
        if let Outcome::Pressed(id) = outcome {
            this.confirm_pressed(host, id);
        }
        return outcome.handled();
    }
    let outcome = this.widgets.key_pressed(host, key, modifiers);
    if let Outcome::Pressed(id) = outcome {
        this.pressed(host, id);
    }
    outcome.handled()
}

pub fn char_typed(host: &dyn ClientHost, c: char) -> bool {
    if !is_open(host) {
        return false;
    }
    with_widgets(|this| {
        if this.confirm.is_some() {
            return false;
        }
        this.widgets.char_typed(host, c).handled()
    })
    .unwrap_or(false)
}

/// Closes the screen `Save & Close` asked to close (`setScreen(parent)`), once the tick has the host.
pub fn close_if_requested(host: &mut dyn ClientHost) {
    if CLOSE_REQUESTED.swap(false, Ordering::SeqCst) {
        host.mod_screen_close(MOD_ID);
        *SCREEN.lock().unwrap() = None;
    }
}
