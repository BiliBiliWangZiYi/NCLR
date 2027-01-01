//! `Jade`: the four configs (root and three profiles) and where they are saved.
use crate::config::{Entry, Root, WailaConfig, read, write};
use crate::json::{J, java_hash};
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

pub struct State {
    dir: PathBuf,
    pub root: Root,
    pub profiles: [WailaConfig; 3],
    pub entries: Vec<Entry>,
    /// The active config, for readers on any thread.
    active: Arc<WailaConfig>,
}

static STATE: RwLock<Option<State>> = RwLock::new(None);

/// `IWailaConfig.get()`.
pub fn cfg() -> Arc<WailaConfig> {
    let state = STATE.read().unwrap_or_else(|e| e.into_inner());
    state.as_ref().map(|s| s.active.clone()).unwrap_or_default()
}

pub fn with<R>(f: impl FnOnce(&State) -> R) -> Option<R> {
    STATE.read().unwrap_or_else(|e| e.into_inner()).as_ref().map(f)
}

/// Changes a config in memory; `save` writes it.
pub fn edit<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    let mut state = STATE.write().unwrap_or_else(|e| e.into_inner());
    state.as_mut().map(|s| {
        let out = f(s);
        s.active = Arc::new(s.current().clone());
        out
    })
}

impl State {
    /// 0 is the root config, 1 to 3 the profiles.
    fn index(&self) -> usize {
        if self.root.enable_profiles { self.root.profile_index } else { 0 }
    }
    pub fn current(&self) -> &WailaConfig {
        match self.index() {
            0 => &self.root.config,
            i => &self.profiles[i - 1],
        }
    }
    pub fn current_mut(&mut self) -> &mut WailaConfig {
        match self.index() {
            0 => &mut self.root.config,
            i => &mut self.profiles[i - 1],
        }
    }
    fn file(&self, i: usize) -> PathBuf {
        if i == 0 { self.dir.join("jade.json") } else { self.dir.join(format!("profiles/{i}/jade.json")) }
    }
    fn encode(&self, i: usize) -> J {
        if i == 0 { self.root.encode() } else { self.profiles[i - 1].encode() }
    }
    fn fix(config: &mut WailaConfig, entries: &[Entry]) {
        for e in entries {
            config.plugin.ensure_entry(e);
        }
    }
    /// `Jade.saveConfig`: the active config, and the root with it.
    pub fn save(&self) -> std::io::Result<()> {
        let i = self.index();
        write(&self.file(i), &self.encode(i))?;
        if i != 0 { write(&self.file(0), &self.encode(0)) } else { Ok(()) }
    }
    /// `JsonConfig.save` of one config.
    pub fn save_one(&self, i: usize) -> std::io::Result<()> {
        write(&self.file(i), &self.encode(i))
    }
    fn config(&self, i: usize) -> &WailaConfig {
        if i == 0 { &self.root.config } else { &self.profiles[i - 1] }
    }
    pub fn name(&self, i: usize) -> &str {
        &self.config(i).name
    }
    /// `WailaConfig.setName`.
    pub fn set_name(&mut self, i: usize, name: String) {
        let c = if i == 0 { &mut self.root.config } else { &mut self.profiles[i - 1] };
        c.name = name;
    }
    /// `Jade.invalidateConfig`: the active config as its file has it.
    pub fn invalidate(&mut self) -> Option<String> {
        let i = self.index();
        let file = self.file(i);
        let (j, error) = read(&file);
        let entries = std::mem::take(&mut self.entries);
        if i == 0 {
            self.root = Root::decode(&j.unwrap_or(J::Obj(Vec::new())));
            Self::fix(&mut self.root.config, &entries);
        } else {
            let mut c = j.map_or_else(|| preset(i, &entries), |j| WailaConfig::decode(&j));
            Self::fix(&mut c, &entries);
            self.profiles[i - 1] = c;
        }
        self.entries = entries;
        error.map(|e| format!("Failed to read config file {}: {e}", file.display()))
    }
    pub fn use_profile(&mut self, index: usize) -> std::io::Result<()> {
        self.root.set_enable_profiles(true);
        self.root.profile_index = index.min(3);
        write(&self.file(0), &self.encode(0))
    }
    /// `Jade.saveProfile`: the active config's file content goes to the profile.
    pub fn save_profile(&mut self, index: usize) -> std::io::Result<()> {
        write(&self.file(index), &self.encode(self.index()))?;
        if index > 0 {
            self.profiles[index - 1] = self.current().clone();
        }
        Ok(())
    }
    /// `Jade.resetConfig`.
    pub fn reset(&mut self) -> std::io::Result<()> {
        let i = self.index();
        if i == 0 {
            let hash = self.root.history.themes_hash;
            self.root = Root::decode(&J::Obj(Vec::new()));
            self.root.history.themes_hash = hash;
            Self::fix(&mut self.root.config, &self.entries);
        } else {
            self.profiles[i - 1] = preset(i, &self.entries);
        }
        write(&self.file(i), &self.encode(i))
    }
}

/// `Jade.getProfilePreset`.
fn preset(i: usize, entries: &[Entry]) -> WailaConfig {
    use crate::config::{BossBarOverlapMode, DisplayMode, Id, IconMode};
    let mut c = WailaConfig::default();
    let set = |c: &mut WailaConfig, path: &str, v: J| {
        let ns = if path.starts_with("core.") || path == "block_face" || path == "mod_name" { "jade" } else { "minecraft" };
        if let Some(id) = Id::new(ns, path) {
            c.plugin.set(entries, &id, v);
        }
    };
    match i {
        1 => {
            c.name = "@jade.profile_preset.accessibility".into();
            c.accessibility.enable_accessibility_plugin = true;
            c.accessibility.always_list_mode = true;
            c.overlay.animation = false;
            c.overlay.set_alpha(1.0);
            set(&mut c, "block_face", J::Bool(true));
            set(&mut c, "mod_name", J::s("OFF"));
        }
        2 => {
            c.name = "@jade.profile_preset.minimalism".into();
            c.general.display_mode = DisplayMode::Lite;
            c.general.boss_bar_overlap_mode = BossBarOverlapMode::HideTooltip;
            c.overlay.set_alpha(0.0);
            c.overlay.active_theme = Id { ns: "jade".into(), path: "dark/slim".into() };
            c.overlay.icon_mode = IconMode::Inline;
            for path in ["breaking_progress", "harvest_tool", "item_tooltip"] {
                set(&mut c, path, J::Bool(false));
            }
        }
        _ => {}
    }
    State::fix(&mut c, entries);
    c
}

/// The config part of `Jade.loadComplete`. `dir` is `config/jade`. Returns
/// messages for the log.
pub fn load(dir: PathBuf, entries: Vec<Entry>) -> Vec<String> {
    let mut log = Vec::new();
    let mut get = |file: PathBuf| {
        let (j, error) = read(&file);
        log.extend(error.map(|e| format!("Failed to read config file {}: {e}", file.display())));
        j
    };
    let root = get(dir.join("jade.json")).unwrap_or(J::Obj(Vec::new()));
    let profiles = [1, 2, 3].map(|i| match get(dir.join(format!("profiles/{i}/jade.json"))) {
        Some(j) => WailaConfig::decode(&j),
        None => preset(i, &entries),
    });
    let mut root = Root::decode(&root);
    let absolute = std::path::absolute(dir.parent().unwrap_or(&dir)).unwrap_or_else(|_| dir.clone());
    root.history.check_new_user(java_hash(&absolute.to_string_lossy()));
    let mut state = State { dir, root, profiles, entries, active: Arc::default() };
    let entries = std::mem::take(&mut state.entries);
    State::fix(&mut state.root.config, &entries);
    for p in &mut state.profiles {
        State::fix(p, &entries);
    }
    state.entries = entries;
    for i in 0..4 {
        if let Err(e) = write(&state.file(i), &state.encode(i)) {
            log.push(format!("Failed to write config file {}: {e}", state.file(i).display()));
        }
    }
    state.active = Arc::new(state.current().clone());
    *STATE.write().unwrap_or_else(|e| e.into_inner()) = Some(state);
    log
}

static OVERRIDES: RwLock<String> = RwLock::new(String::new());

/// `ServerPluginConfig`: `config/jade/server-plugin-overrides.json`, sent to clients as it is.
pub fn load_server_overrides(dir: &std::path::Path) -> Option<String> {
    let file = dir.join("server-plugin-overrides.json");
    let (j, error) = read(&file);
    let j = j.filter(|j| j.obj().is_some()).unwrap_or_else(|| {
        let empty = J::Obj(Vec::new());
        let _ = write(&file, &empty);
        empty
    });
    *OVERRIDES.write().unwrap_or_else(|e| e.into_inner()) = j.pretty();
    error.map(|e| format!("Failed to read config file {}: {e}", file.display()))
}

pub fn server_overrides() -> String {
    OVERRIDES.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// `WailaClientRegistration.setServerConfig`.
pub fn set_server_config(j: &J) {
    let given = crate::config::PluginConfig::decode(Some(j));
    edit(|s| {
        for e in &mut s.entries {
            e.synced = given.raw(&e.id).and_then(|v| e.convert(v)).filter(|v| e.is_valid(v));
        }
        let entries = std::mem::take(&mut s.entries);
        State::fix(s.current_mut(), &entries);
        s.entries = entries;
    });
}
