//! Wandering Traveler for Horizon: a title image fades in at the top of the screen when the player
//! enters a biome or a dimension.
mod settings;
mod title_state;
mod titles;
mod tracker;
mod world;

use std::sync::Mutex;

use mod_api::{
    ClientHost, ClientPlayerLoggingOutEvent, ClientTickPostEvent, Config, ConfigFile, ConfigKind,
    ConfigLoadingEvent, ConfigReloadingEvent, DrawContext, GuiDraw, GuiLayer, GuiLayerDrawEvent,
    GuiLayerPlacement, Hooks, HostSide, Identifier, RegisterConfigsEvent, RegisterGuiLayersEvent,
    Registrar, RegistrationContext, RenderFramePreEvent, SettingChangedEvent,
};
use settings::Settings;
use title_state::TitleState;
use tracker::Tracker;
use world::ClientWorld;

const ID: &str = "wanderingtraveler";
const LAYER: &str = "wanderingtraveler:title";

/// How tall art is drawn at a size of 100 percent, in GUI pixels, and a line of text.
const ART_HEIGHT: f32 = 12.0;
const TEXT_HEIGHT: f32 = 9.0;
const TOP_MARGIN: f32 = 30.0;
const EDGE_MARGIN: f32 = 8.0;
const HOTBAR_CLEARANCE: f32 = 45.0;

/// One title image; `width` and `height` are its pixels.
#[derive(Debug, PartialEq, Eq)]
pub struct Title {
    pub id: &'static str,
    pub texture: &'static str,
    pub width: i32,
    pub height: i32,
}

impl Title {
    /// The title of a biome or a dimension.
    fn of(id: &str) -> Option<&'static Title> {
        titles::TITLES.iter().find(|title| title.id == id)
    }

    /// Its width at a size of 100 percent, in GUI pixels.
    fn units(&self) -> f32 {
        self.width as f32 * ART_HEIGHT / self.height as f32
    }
}

/// The size of art `units` wide: longer names are drawn a little smaller.
fn art_scale(units: f32, set: &Settings) -> f32 {
    let [short, medium, long] = set.artwork_sizes;
    let percent = match units {
        units if units <= 85.0 => short,
        units if units <= 120.0 => medium,
        _ => long,
    };
    percent as f32 / 100.0
}

/// Where a box of `units` goes on the screen, `[x, y, w, h]` in GUI pixels, and its scale:
/// the one asked for, unless it would not fit.
fn place(units: [f32; 2], scale: f32, screen: [f32; 2], set: &Settings) -> ([i32; 4], f32) {
    let fits = (screen[0] - 2.0 * EDGE_MARGIN).max(1.0) / units[0];
    let scale = scale.min(fits);
    let [w, h] = units.map(|side| (side * scale).round());
    let along = |anchor: i32, space: f32, before: f32, after: f32| match anchor {
        -1 => before,
        1 => space - after,
        _ => (space * 0.5).round(),
    };
    let [across, down] = set.anchor;
    let x = along(across, screen[0] - w, EDGE_MARGIN, EDGE_MARGIN);
    let y = along(down, screen[1] - h, TOP_MARGIN, HOTBAR_CLEARANCE);
    let corner = [x as i32 + set.nudge[0], y as i32 + set.nudge[1]];
    ([corner[0], corner[1], w as i32, h as i32], scale)
}

#[derive(Default)]
struct State {
    settings: Settings,
    /// The settings are to be read again at the next tick.
    settings_read: bool,
    tracker: Tracker,
    titles: TitleState,
    partial: f32,
    art_failed: bool,
}

#[derive(Default)]
struct WanderingTraveler(Mutex<State>);

impl WanderingTraveler {
    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Every mod hears of every config file.
    fn read_config(&self, config: &ConfigFile) {
        if config.mod_id == ID && config.file == settings::NEVER_SHOW_FILE {
            self.state().settings.never_show = settings::never_show(&config.text);
        }
    }
}

#[mod_api::horizon_mod]
impl Hooks for WanderingTraveler {
    fn register(&self, registrar: &mut dyn Registrar, _: &RegistrationContext) {
        settings::register(registrar);
    }

    fn setting_changed(&self, _: &mut dyn ClientHost, _: &mut SettingChangedEvent<'_>) {
        self.state().settings_read = false;
    }

    fn register_configs(&self, _: HostSide, event: &mut RegisterConfigsEvent<'_>) {
        let config = Config::new(ID, ConfigKind::Client, settings::NEVER_SHOW_DEFAULT);
        event.configs.push(config.file(settings::NEVER_SHOW_FILE));
    }

    fn config_loading(&self, _: HostSide, event: &mut ConfigLoadingEvent<'_>) {
        self.read_config(event.config);
    }

    fn config_reloading(&self, _: HostSide, event: &mut ConfigReloadingEvent<'_>) {
        self.read_config(event.config);
    }

    fn register_gui_layers(&self, _: &RegistrationContext, event: &mut RegisterGuiLayersEvent<'_>) {
        event.layers.push(GuiLayer {
            id: LAYER.into(),
            placement: GuiLayerPlacement::Below("minecraft:title".into()),
        });
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        let state = &mut *self.state();
        state.titles.tick(&state.settings);
        // No level is a portal as often as it is the title screen, so nothing is forgotten here.
        let Some(world) = ClientWorld::new(host) else {
            return;
        };
        if !state.settings_read {
            state.settings.read(host);
            state.settings_read = true;
        }
        state
            .tracker
            .tick(&world, &state.settings, &mut state.titles);
    }

    fn client_player_logging_out(
        &self,
        _: &mut dyn ClientHost,
        _: &mut ClientPlayerLoggingOutEvent,
    ) {
        let state = &mut *self.state();
        state.tracker.clear();
        state.titles.clear();
    }

    fn render_frame_pre(&self, _: &mut dyn ClientHost, event: &mut RenderFramePreEvent) {
        self.state().partial = event.world_partial_tick;
    }

    fn gui_layer_draw(&self, _: &dyn ClientHost, event: &mut GuiLayerDrawEvent<'_>) {
        if event.layer != LAYER {
            return;
        }
        let state = &mut *self.state();
        let set = &state.settings;
        let Some((entry, alpha)) = state.titles.visible(state.partial) else {
            return;
        };
        let opacity = (alpha * 255.0).round() as u32;
        if opacity == 0 || !set.enabled {
            return;
        }
        if let Some(title) = entry.art.filter(|_| !state.art_failed) {
            if let Err(why) = draw_art(event.draw, title, opacity, set) {
                // Once: art that cannot be drawn must not fill the log every frame.
                state.art_failed = true;
                eprintln!("[wanderingtraveler] art is off, {}: {why}", title.texture);
            }
        } else {
            draw_text(event.draw, &entry.name, opacity, set);
        }
    }
}

fn draw_art(
    draw: &mut dyn DrawContext,
    title: &Title,
    opacity: u32,
    set: &Settings,
) -> Result<(), String> {
    let units = title.units();
    let ([x, y, w, h], _) = place([units, ART_HEIGHT], art_scale(units, set), draw.size(), set);
    let size = [title.width, title.height];
    draw.gui_paint_checked(&[GuiDraw::Texture {
        id: Identifier::parse(title.texture).map_err(|why| format!("{why:?}"))?,
        x,
        y,
        w,
        h,
        uv: [0.0, 0.0],
        src: size,
        tex: size,
        color: opacity << 24 | 0x00FF_FFFF,
    }])
    .map_err(|why| format!("{why:?}"))
}

fn draw_text(draw: &mut dyn DrawContext, name: &str, opacity: u32, set: &Settings) {
    let units = [draw.text_width(name), TEXT_HEIGHT];
    if units[0] <= 0.0 {
        return;
    }
    let ([x, y, ..], scale) = place(units, set.text_size as f32 / 100.0, draw.size(), set);
    let [x, y] = [x as f32, y as f32];
    if set.text_shadow {
        // By hand: the call's own shadow is always worked out from the text's colour.
        let at = [x + scale, y + scale];
        draw.text_scaled(name, at, opacity << 24 | set.shadow(), false, scale);
    }
    draw.text_scaled(name, [x, y], opacity << 24 | set.text_color, false, scale);
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: [f32; 2] = [480.0, 270.0];

    #[test]
    fn a_title_is_centred_and_shrinks_only_when_it_does_not_fit() {
        let set = Settings::default();
        let at = |screen| place([40.0, 12.0], 3.0, screen, &set);
        assert_eq!(at(SCREEN), ([180, 30, 120, 36], 3.0));
        assert_eq!(at([76.0, 270.0]), ([8, 30, 60, 18], 1.5));
    }

    #[test]
    fn each_position_keeps_clear_of_the_edges_and_the_hotbar() {
        let at = |anchor, nudge| {
            let set = Settings {
                anchor,
                nudge,
                ..Settings::default()
            };
            let ([x, y, ..], _) = place([40.0, 12.0], 3.0, SCREEN, &set);
            [x, y]
        };
        assert_eq!(at([-1, -1], [0, 0]), [8, 30]);
        assert_eq!(at([0, 0], [0, 0]), [180, 117]);
        assert_eq!(at([1, 1], [0, 0]), [352, 189]);
        assert_eq!(at([1, 1], [-10, 5]), [342, 194]);
    }

    #[test]
    fn longer_names_are_smaller() {
        let set = Settings::default();
        assert_eq!(
            [85.0, 86.0, 121.0].map(|units| art_scale(units, &set)),
            [3.0, 2.75, 2.5]
        );
    }

    #[test]
    fn every_shipped_title_is_an_id_the_game_can_look_up() {
        assert!(!titles::TITLES.is_empty());
        for title in titles::TITLES {
            assert!(Identifier::parse(title.id).is_ok(), "{}", title.id);
            assert!(
                Identifier::parse(title.texture).is_ok(),
                "{}",
                title.texture
            );
        }
    }
}
