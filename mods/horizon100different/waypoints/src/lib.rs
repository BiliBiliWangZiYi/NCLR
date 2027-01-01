//! Waypoints: N makes one where you stand, M lists them, and each visible one shows its name and
//! distance in the world. Dying leaves one where it happened, unless that is turned off.
//!
//! - `runtime`: the waypoints, the screens, the labels and the deaths, without the game.
//! - `storage`: the files they are kept in, and the ones of version 1.
//! - here: the hooks between them and the game.
mod runtime;
mod storage;

use mod_api::{
    self, ClientHost, ClientServer, ClientTickPostEvent, ConfigFiles, DrawContext, Flow, GuiLayer,
    GuiLayerDrawEvent, GuiLayerPlacement, Hooks, KeyConflictContext, KeyRegistration,
    RegisterGuiLayersEvent, Registrar, RegistrationContext, ScreenCharTypedPreEvent,
    ScreenKeyPressedPreEvent, ScreenMouseButtonPressedPreEvent, ScreenMouseScrolledPreEvent,
    ScreenRenderPostEvent, SettingSpec, Text,
};
use runtime::{Draw, Here, Mode, State, World};
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};

const ID: &str = "waypoints";
const LAYER: &str = "waypoints:hud";
const KEY_CREATE: &str = "create";
const KEY_LIST: &str = "list";
const SETTING_LABELS: &str = "labels";
const SETTING_DEATHS: &str = "deaths";
/// Ticks until a file that could not be read or written is tried again.
const RETRY: u32 = 100;

#[derive(Default)]
struct Mod(Mutex<Client>);

#[derive(Default)]
struct Client {
    state: State,
    /// Ticks left before the next try after a failed read or write.
    wait: u32,
    /// The world's waypoints could not be read.
    unreadable: bool,
    /// The key that closed the list: until it is let go, its repeats don't open it again.
    held: Option<String>,
}

impl Client {
    /// Follows the game into `world`, or out of one. Without a `player` yet, only out.
    fn follow(&mut self, files: &dyn ConfigFiles, world: Option<World>, player: bool) {
        if world.is_none() {
            self.unreadable = false;
        }
        if self.state.world == world {
            return;
        }
        if self.state.world.is_some() {
            self.wait = 0;
            self.save(files);
            self.state.enter(None, Vec::new());
            self.wait = 0;
        }
        let Some(world) = world else {
            return;
        };
        if !player {
            return;
        }
        if self.wait > 0 {
            self.wait -= 1;
            return;
        }
        let read = storage::read(files, Path::new(storage::VERSION_1), &world);
        self.unreadable = read.is_err();
        match read {
            Ok((waypoints, imported)) => {
                self.state.enter(Some(world), waypoints);
                self.state.unsaved = imported;
            }
            Err(e) => {
                eprintln!("waypoints: could not read {e}");
                self.wait = RETRY;
            }
        }
    }

    /// Writes the waypoints if they changed.
    fn save(&mut self, files: &dyn ConfigFiles) {
        let Some(world) = self.state.world.as_ref().filter(|_| self.state.unsaved) else {
            return;
        };
        if self.wait > 0 {
            self.wait -= 1;
            return;
        }
        match storage::write(files, world, &self.state.waypoints) {
            Ok(()) => self.state.unsaved = false,
            Err(e) => {
                eprintln!("waypoints: could not save the waypoints: {e}");
                self.wait = RETRY;
            }
        }
    }
}

fn world_of(server: ClientServer) -> World {
    match server.save_folder {
        Some(folder) => World::single_player(&folder, server.name.as_deref()),
        None => World::server(server.address.as_deref().unwrap_or("local")),
    }
}

fn here(host: &dyn ClientHost) -> Option<Here> {
    Some(Here {
        pos: host.local_player()?.entity().position(host)?,
        dimension: host.dimension().to_owned(),
    })
}

fn is_open(host: &dyn ClientHost) -> bool {
    host.mod_screen() == Some(ID)
}

/// Whether `key` was pressed since the last tick.
fn pressed(host: &mut dyn ClientHost, key: &str) -> bool {
    let mut any = false;
    while host.consume_click(ID, key) {
        any = true;
    }
    any
}

fn paint(draw: &mut dyn DrawContext, draws: &[Draw]) {
    for d in draws {
        match d {
            Draw::Fill(rect, argb) => draw.fill(*rect, *argb),
            Draw::Text(text, at, rgb, shadow) => draw.text(text, *at, 0xFF00_0000 | rgb, *shadow),
        }
    }
}

impl Mod {
    /// Never held over a call that opens or closes a screen: those call the mod's hooks.
    fn client(&self) -> MutexGuard<'_, Client> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The create or list key, pressed while playing.
    fn open(&self, host: &mut dyn ClientHost, create: bool) {
        let Some(here) = here(host) else {
            return;
        };
        {
            let mut client = self.client();
            if client.state.world.is_none() {
                if client.unreadable {
                    let line = "This world's waypoints could not be read; see the game's log";
                    let _ = host.show_action_bar(Text::literal(line));
                }
                return;
            }
            if create {
                client.state.open_create(&here, false);
            } else {
                client.state.open_list();
            }
        }
        if !host.mod_screen_open(ID) {
            self.client().state.reset();
        }
    }
}

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        for (key, label, tooltip) in [
            (SETTING_LABELS, "waypoints.setting.labels", "waypoints.setting.labels.tooltip"),
            (SETTING_DEATHS, "waypoints.setting.deaths", "waypoints.setting.deaths.tooltip"),
        ] {
            if let Err(e) = r.register_setting(SettingSpec::toggle(key, label, true).tooltip(tooltip)) {
                eprintln!("waypoints: {e}");
            }
        }
        for (id, label, key) in [
            (KEY_CREATE, "waypoints.key.create", "key.keyboard.n"),
            (KEY_LIST, "waypoints.key.list", "key.keyboard.m"),
        ] {
            r.register_key_mapping(KeyRegistration::new(id, key).label(label).context(KeyConflictContext::InGame));
        }
    }

    fn register_gui_layers(&self, _: &RegistrationContext, event: &mut RegisterGuiLayersEvent<'_>) {
        event.layers.push(GuiLayer {
            id: LAYER.into(),
            placement: GuiLayerPlacement::Above("minecraft:boss_overlay".into()),
        });
    }

    /// Once a tick: the waypoints of the world being played, a death, what changed to its file,
    /// the screen the mod asked to close, and the two keys.
    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        let on = host.on(ID);
        let world = host.client_session().client_server().map(world_of);
        let files = host.data_files();
        let here = here(host);
        let close = {
            let mut client = self.client();
            client.follow(files, world, here.is_some());
            if let Some(here) = &here {
                let deaths = on && host.setting_bool(SETTING_DEATHS).unwrap_or(true);
                let dead = host.current_screen().is_some_and(|s| s.id == "dead");
                let known = host.local_player().and_then(|p| p.last_death_location(host)).map(|death| {
                    let pos = death.pos();
                    (death.dimension().to_string(), [pos.x, pos.y, pos.z])
                });
                client.state.track_death(deaths, dead, known.as_ref(), Some(here));
            }
            client.save(files);
            client.state.take_close()
        };
        if close {
            host.mod_screen_close(ID);
        }
        let open = is_open(host);
        let held = {
            let mut client = self.client();
            client.state.sync_open(open);
            let held = client.held.is_some();
            if client.held.as_deref().is_some_and(|key| !host.is_key_down(key)) {
                client.held = None;
            }
            held
        };
        let (create, list) = (pressed(host, KEY_CREATE), pressed(host, KEY_LIST));
        if on && !open && !held && (create || list) {
            self.open(host, create);
        }
    }

    /// The name and distance of each visible waypoint of this dimension, where it is in the world.
    fn gui_layer_draw(&self, host: &dyn ClientHost, event: &mut GuiLayerDrawEvent<'_>) {
        if event.layer != LAYER || !host.on(ID) || !host.setting_bool(SETTING_LABELS).unwrap_or(true) {
            return;
        }
        let Some(feet) = host.local_player().and_then(|p| p.entity().position(host)) else {
            return;
        };
        let draw = &mut *event.draw;
        let [w, h] = draw.size();
        let step = 1.0 / host.gui_scale().unwrap_or(1).max(1) as f32;
        let project = |at| {
            let [x, y, _] = host.project(at)?;
            Some([(x + 1.0) / 2.0 * w, (1.0 - y) / 2.0 * h])
        };
        let measure = |text: &str| draw.text_width(text);
        let draws = self.client().state.labels(feet, host.dimension(), [w, h], step, &project, &measure);
        paint(draw, &draws);
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        if !is_open(host) {
            return;
        }
        let here = here(host);
        let draw = &mut *event.draw;
        let measure = |text: &str| draw.text_width(text);
        let draws = self.client().state.screen(draw.size(), event.screen.mouse, here.as_ref(), &measure);
        paint(draw, &draws);
    }

    fn screen_mouse_button_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        if !is_open(host) {
            return Flow::Continue;
        }
        if event.button == 0 {
            let here = here(host);
            self.client().state.click(event.screen.mouse, here.as_ref());
        }
        Flow::Cancel
    }

    fn screen_mouse_scrolled_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseScrolledPreEvent<'_>,
    ) -> Flow {
        if !is_open(host) {
            return Flow::Continue;
        }
        self.client().state.scroll_by(event.scroll[1]);
        Flow::Cancel
    }

    /// Every key over the mod's screen is the mod's: typing, Tab, Enter, Escape, and the two keys
    /// on the list.
    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, event: &mut ScreenKeyPressedPreEvent<'_>) -> Flow {
        if !is_open(host) {
            return Flow::Continue;
        }
        let key = |id| host.mod_key(ID, id).map(|(key, _)| key).unwrap_or_default();
        let (create, list) = (key(KEY_CREATE), key(KEY_LIST));
        let here = here(host);
        let mut client = self.client();
        let listed = client.state.mode == Mode::List;
        // The key that opened the list repeats while it is held.
        if listed && event.repeat && (event.key == create || event.key == list) {
            return Flow::Cancel;
        }
        client.state.key(event.key, event.modifiers & 1 != 0, here.as_ref(), &list, &create);
        if listed && event.key == list {
            client.held = Some(list);
        }
        Flow::Cancel
    }

    fn screen_char_typed_pre(&self, host: &dyn ClientHost, event: &mut ScreenCharTypedPreEvent<'_>) -> Flow {
        if !is_open(host) {
            return Flow::Continue;
        }
        self.client().state.char_typed(event.c);
        Flow::Cancel
    }
}
