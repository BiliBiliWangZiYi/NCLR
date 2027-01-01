//! Blueprints for the stamp tool: the blueprint browser in a window of its own, where a click
//! chooses instead of filling the clipboard.
use crate::api::{Cx, Panel};
use crate::files::{self, With};
use crate::panels::blueprints::{Browser, folder};
use crate::world::clip::Clip;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

static CHOOSING: AtomicBool = AtomicBool::new(false);
static CHOSEN: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
/// The browser asks this at a click: true if the stamp tool has taken the blueprint.
pub fn take(path: &Path) -> bool {
    let on = CHOOSING.load(Relaxed);
    if on {
        CHOSEN.lock().unwrap_or_else(|e| e.into_inner()).push(path.into());
    }
    on
}
pub struct Window {
    browser: Browser,
    stays: bool,
}
impl Window {
    /// `stays`: open for more than one.
    pub fn new(stays: bool) -> Self {
        Self { browser: Browser::default(), stays }
    }
    /// The files chosen, below the blueprint folder, and whether the window stays.
    pub fn show(&mut self, ctx: &egui::Context, cx: &mut Cx<'_>) -> (Vec<String>, bool) {
        let id = egui::Id::unique("buildedit stamp blueprints");
        let mut open = crate::editor::form::float::stays(ctx, id);
        egui::Window::new("Add blueprint").id(id).open(&mut open).collapsible(false).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).default_size([420.0, 360.0]).show(ctx, |ui| {
            CHOOSING.store(true, Relaxed);
            self.browser.show(ui, cx);
            CHOOSING.store(false, Relaxed);
        });
        let found = std::mem::take(&mut *CHOSEN.lock().unwrap_or_else(|e| e.into_inner()));
        let found: Vec<String> = found.iter().map(|p| p.strip_prefix(folder()).unwrap_or(p).to_string_lossy().into_owned()).collect();
        (found.clone(), open && (self.stays || found.is_empty()))
    }
}
pub fn label(file: &str) -> String {
    Path::new(file).file_stem().map_or_else(|| file.into(), |s| s.to_string_lossy().into_owned())
}
pub fn read(file: &str, cx: &mut Cx<'_>) -> Result<Clip, String> {
    let states = cx.states.clone();
    let host: &dyn mod_api::ClientHost = cx.game.host();
    let l = files::open(&folder().join(file), &With { states: &states, upgrade: &host })?;
    if let Some(c) = l.complaint() {
        crate::editor::say(format!("{}: {c}", label(file)));
    }
    Ok(l.clip)
}
