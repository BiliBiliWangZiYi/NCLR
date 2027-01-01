use super::*;
use std::sync::{LazyLock, MutexGuard};

pub use crate::settings::*;

#[derive(Default)]
pub struct Session {
    pub prefs: Prefs,
    pub loaded: bool,
    pub read_only: bool,
    pub retry_save: Option<Instant>,
    pub dirty: bool,
    pub clicker: clicker::Clicker,
    pub lens: crate::zoom::Lens,
    pub points: Vec<Point>,
    pub history: Vec<String>,
    pub ui: crate::menu::Ui,
    pub pending: Vec<Feature>,
    pub rebind: Option<(&'static str, String, u32)>,
    pub close: bool,
    pub inventory_query: Option<String>,
    pub previous_slot: Option<(usize, String)>,
    pub tick: u64,
    pub dark_spots: Vec<[f64; 3]>,
    pub held: [bool; ALL.len()],
    pub world: String,
}

static DATA: LazyLock<Mutex<Session>> = LazyLock::new(Default::default);

pub fn data() -> MutexGuard<'static, Session> {
    DATA.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn on(feature: Feature) -> bool {
    data().prefs.on(feature)
}

fn path() -> ConfigPath {
    ConfigPath::new("baconutil/settings.txt").expect("fixed config path")
}

pub fn save(host: &dyn ClientHost) {
    let text = {
        let session = data();
        if !session.loaded || session.read_only || !session.dirty {
            return;
        }
        settings::encode(&session.prefs, &session.points)
    };
    let result = host.config_files().write(&path(), text.as_bytes());
    let mut session = data();
    match result {
        Ok(()) => {
            session.dirty = false;
            session.retry_save = None;
        }
        Err(error) => {
            if session.retry_save.is_none() {
                eprintln!("baconutil couldn't save settings ({error})");
            }
            session.retry_save = Some(Instant::now() + std::time::Duration::from_secs(5));
        }
    }
}

fn load(host: &dyn ClientHost) {
    let mut prefs = Prefs::default();
    let mut points = Vec::new();
    let ok = match host.config_files().read(&path()) {
        Ok(bytes) => std::str::from_utf8(&bytes)
            .ok()
            .and_then(|text| settings::decode(text, &mut prefs, &mut points))
            .is_some(),
        Err(ConfigFileError::NotFound) => true,
        Err(error) => {
            eprintln!("baconutil couldn't read settings ({error})");
            false
        }
    };
    let mut session = data();
    session.loaded = true;
    session.read_only = !ok;
    if ok {
        session.prefs = prefs;
        session.points = points;
    }
}

pub fn register(registrar: &mut dyn Registrar) {
    registrar.register_key_mapping(
        KeyRegistration::new(MENU, "key.keyboard.right.shift").label("baconutil menu"),
    );
    for feature in ALL
        .iter()
        .copied()
        .filter(|f| !matches!(f, Freecam | Fullbright | Shulkers))
        .chain([Freecam, Fullbright, Shulkers])
    {
        if matches!(feature, Marker | Smooth) {
            continue;
        }
        let key = feature.key_mapping();
        let mapping = KeyRegistration::new(feature.id(), &key);
        let mapping = if feature == Shulkers {
            mapping
                .label("Inspect shulker box")
                .context(KeyConflictContext::Gui)
        } else {
            mapping.label(feature.info().name)
        };
        registrar.register_key_mapping(mapping);
    }
}

pub fn switch(feature: Feature, host: &mut dyn ClientHost) {
    match feature {
        AutoClick => {
            let mut session = data();
            session.clicker = Default::default();
            session.prefs.flags[AutoClick as usize] ^= true;
            let enabled = session.prefs.on(AutoClick);
            drop(session);
            let _ = host.show_action_bar(Text::literal(if enabled {
                "Auto Clicker on"
            } else {
                "Auto Clicker off"
            }));
        }
        Freecam => {
            let mut state = Mod.state();
            state.freecam_enabled = !state.freecam_enabled;
            state.camera = None;
        }
        Fullbright => {
            let next = !host.fullbright();
            let enabled = if host.set_fullbright(next) {
                next
            } else {
                !SESSION_LIGHT.fetch_xor(true, Ordering::Relaxed)
            };
            let _ = host.show_action_bar(Text::literal(if enabled {
                "Fullbright on"
            } else {
                "Fullbright off"
            }));
        }
        _ => {
            let mut session = data();
            session.prefs.flags[feature as usize] ^= true;
            session.dirty = true;
        }
    }
}

fn consume_presses(host: &mut dyn ClientHost, id: &str) -> bool {
    let mut pressed = false;
    while host.consume_click(ID, id) {
        pressed = true;
    }
    pressed
}

pub fn tick(host: &mut dyn ClientHost) {
    if !data().loaded {
        load(host);
    }
    let in_world = host.local_player().is_some();
    if in_world {
        crate::hud::tick(host);
    }
    process_input(host);
    if data().save_due() {
        save(host);
    }
    if in_world {
        crate::inventory::tick(host);
    }
}

fn process_input(host: &mut dyn ClientHost) {
    let playing = host.playing();
    let (mut actions, bind, close, mut held) = {
        let mut session = data();
        (
            std::mem::take(&mut session.pending),
            session.rebind.take(),
            std::mem::take(&mut session.close),
            session.held,
        )
    };
    if let Some((id, key, mods)) = bind {
        host.set_keybind(ID, id, &key, mods);
    }
    if close {
        host.mod_screen_close(ID);
    }
    let open_menu = consume_presses(host, MENU);
    if open_menu && playing {
        host.mod_screen_open(ID);
    }
    let playing = playing && !open_menu;
    let zoom_down = playing && host.is_down(ID, Zoom.id());
    {
        let mut session = data();
        let preset = session.prefs.zoom;
        let down = zoom_down && session.prefs.on(Zoom);
        session.lens.hold(Instant::now(), down, preset);
    }
    for &feature in ALL {
        if matches!(feature, Shulkers | Marker | Smooth) {
            continue;
        }
        let pressed = consume_presses(host, feature.id());
        let down = host.is_down(ID, feature.id());
        let first = !std::mem::replace(&mut held[feature as usize], down);
        if !pressed || !first || !playing || feature == Zoom {
            continue;
        }
        match feature {
            Points if on(Points) => crate::hud::mark(host),
            WorldMap if on(WorldMap) => crate::maps::show(host),
            Points | WorldMap => {}
            _ => actions.push(feature),
        }
    }
    data().held = held;
    for feature in actions {
        switch(feature, host);
    }
}

impl Session {
    fn save_due(&self) -> bool {
        self.dirty
            && !self.read_only
            && self.ui.drag.is_none()
            && self.retry_save.is_none_or(|at| Instant::now() >= at)
    }
}

pub fn reset() {
    let mut session = data();
    let prefs = session.prefs.clone();
    let points = std::mem::take(&mut session.points);
    let loaded = session.loaded && !session.read_only;
    let dirty = session.dirty && !session.read_only;
    *session = Session {
        prefs,
        points,
        loaded,
        dirty,
        ..Session::default()
    };
    session.prefs.flags[Photo as usize] = false;
    session.prefs.flags[AutoClick as usize] = false;
}

pub fn hidden(i: usize) -> bool {
    let session = data();
    session.prefs.on(Photo) && session.prefs.layers[i]
}
