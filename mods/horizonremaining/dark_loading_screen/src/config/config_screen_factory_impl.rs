// Dark Loading Screen for Horizon: a port of A5b84's Dark Loading Screen (LGPL-3.0-or-later).
// Translated from `config/ConfigScreenFactoryImpl.java`, `config/ButtonEntry.java` and
// `config/ModMenuApiImpl.java` (v1.6.20): the same Cloth Config screen, on `src/cloth`.

use std::cell::{Cell, RefCell};

use cloth::entries::Base;
use cloth::gfx::{Cx, Dim, Gfx, KeyEvent, MouseEvent};
use cloth::host::ModScreen;
use cloth::widgets::Button;
use cloth::{ClothScreen, ConfigBuilder, ConfigEntry, TextField};
use mod_api::{ClientHost, Text};

use super::config::{Config, MAX_FADE_DURATION};
use super::{config_serialization, preview_splash_overlay};
use crate::{DarkLoadingScreen, MOD_ID};

thread_local! {
    pub static SCREEN: RefCell<ModScreen> = const { RefCell::new(ModScreen::new(MOD_ID)) };
    /// The entries' values, as their save consumers last reported them (`ConfigEntries`).
    static FIELDS: Cell<Fields> = const { Cell::new(Fields { colors: [0; 5], fades: [0.0; 2] }) };
    static PREVIEW_PRESSED: Cell<bool> = const { Cell::new(false) };
}

#[derive(Clone, Copy)]
struct Fields {
    colors: [i32; 5],
    fades: [f32; 2],
}

fn tr(key: &str) -> Text {
    Text::translate(key, vec![])
}

fn update(f: impl FnOnce(&mut Fields)) {
    let mut fields = FIELDS.get();
    f(&mut fields);
    FIELDS.set(fields);
}

/// `ConfigEntries.createConfig()`.
fn create_config() -> Config {
    let Fields { colors: c, fades: f } = FIELDS.get();
    Config::new(c[0], c[1], c[2], c[3], c[4], f[0], f[1])
}

fn color_field(i: usize, key: &str, value: i32, default: i32) -> TextField {
    TextField::color(tr(key), value)
        .set_default_color(default)
        .save_color(move |v| update(|f| f.colors[i] = v))
}

fn fade_field(i: usize, key: &str, value: f32, default: f32) -> TextField {
    TextField::float(tr(key), value)
        .set_default_float(default)
        .set_float_range(0.0, MAX_FADE_DURATION)
        .save_float(move |v| update(|f| f.fades[i] = v))
}

/// `ButtonEntry`: a clickable entry that holds no data.
struct ButtonEntry {
    base: Base,
    button: Button,
    on_press: fn(),
}

impl ButtonEntry {
    const HORIZONTAL_PADDING: i32 = 24;

    fn new(name: Text, on_press: fn()) -> Self {
        ButtonEntry { base: Base::new(name), button: Button::new(0), on_press }
    }
}

impl ConfigEntry for ButtonEntry {
    fn base(&self) -> &Base {
        &self.base
    }
    fn base_mut(&mut self) -> &mut Base {
        &mut self.base
    }
    fn is_edited(&self) -> bool {
        false
    }
    fn render(&mut self, g: &mut Gfx, row: Dim) {
        let width = g.cx.width(&self.base.name) + Self::HORIZONTAL_PADDING;
        self.button.dim = Dim::new(row.x + (row.width - width) / 2, row.y + (row.height - 20) / 2, width, 20);
        self.button.render(g, &self.base.name);
    }
    fn mouse_clicked(&mut self, cx: &Cx, e: &MouseEvent) -> bool {
        let clicked = self.button.clicked(cx, e);
        if clicked {
            self.button.focused = true;
            (self.on_press)();
        }
        clicked
    }
    fn key_pressed(&mut self, cx: &Cx, e: &KeyEvent) -> bool {
        let pressed = self.button.key_pressed(cx, e);
        if pressed {
            (self.on_press)();
        }
        pressed
    }
    fn unfocus(&mut self, _cx: &Cx) {
        self.button.focused = false;
    }
    fn save(&mut self, _host: &mut dyn ClientHost) {}
}

/// `ConfigScreenFactoryImpl.create(parent)`.
pub fn create(_host: &dyn ClientHost) -> ClothScreen {
    let old = DarkLoadingScreen::config();
    let d = Config::default_config();
    FIELDS.set(Fields {
        colors: [old.background_color, old.bar_color, old.bar_background_color, old.bar_border_color, old.logo_color],
        fades: [old.fade_in_duration, old.fade_out_duration],
    });
    PREVIEW_PRESSED.set(false);

    let mut builder = ConfigBuilder::create(tr("darkLoadingScreen.config.title"));
    builder.set_saving_runnable(|_host| {
        let config = create_config();
        DarkLoadingScreen::set_config(config);
        config_serialization::write(&config);
    });
    let category = builder.get_or_create_category(Text::literal(""));
    let c = builder.category(category);
    c.add_entry(color_field(0, "darkLoadingScreen.config.entry.background", old.background_color, d.background_color));
    c.add_entry(color_field(1, "darkLoadingScreen.config.entry.bar", old.bar_color, d.bar_color));
    c.add_entry(color_field(2, "darkLoadingScreen.config.entry.barBackground", old.bar_background_color, d.bar_background_color));
    c.add_entry(color_field(3, "darkLoadingScreen.config.entry.border", old.bar_border_color, d.bar_border_color));
    c.add_entry(color_field(4, "darkLoadingScreen.config.entry.logo", old.logo_color, d.logo_color));
    c.add_entry(fade_field(0, "darkLoadingScreen.config.entry.fadeIn", old.fade_in_duration, d.fade_in_duration));
    c.add_entry(fade_field(1, "darkLoadingScreen.config.entry.fadeOut", old.fade_out_duration, d.fade_out_duration));
    c.add_entry(ButtonEntry::new(tr("darkLoadingScreen.config.entry.preview"), || PREVIEW_PRESSED.set(true)));
    builder.build()
}

/// The Preview button's action, run from `render_frame_post` (the input hooks may not write, and
/// reading the entries runs their consumers).
pub fn run_preview(host: &mut dyn ClientHost) {
    if !PREVIEW_PRESSED.take() {
        return;
    }
    cloth::host::with_open(&SCREEN, |s| s.save_entries(host));
    DarkLoadingScreen::set_preview_config(Some(create_config()));
    preview_splash_overlay::show(500);
}
