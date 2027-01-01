//! Choosing a file inside the editor: folders to walk through, and the files of the right kind.
use crate::editor::form;
use crate::editor::config;
use std::sync::Mutex;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// The order the user gave the blueprints of a folder, a name a line.
pub const ORDER: &str = ".buildedit_blueprint_ordering";

/// Folders and files of `folder`, sorted, without hidden ones.
pub fn list(folder: &Path, ends: &[&str]) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let mut all: Vec<PathBuf> = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|f| f.path()).filter(|p| !label(p).starts_with('.')).collect();
    all.sort_by_key(|p| label(p).to_lowercase());
    let (folders, mut files): (Vec<_>, Vec<_>) = all.into_iter().partition(|p| p.is_dir());
    files.retain(|p| p.extension().is_some_and(|e| ends.contains(&e.to_string_lossy().to_lowercase().as_str())));
    (folders, files)
}
pub fn label(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}
/// Shows a folder in the system's file manager.
pub fn reveal(folder: &Path) {
    // The whole-editor tests press every button; nobody wants the windows of that.
    if cfg!(test) {
        return;
    }
    let program = if cfg!(target_os = "macos") { "open" } else if cfg!(windows) { "explorer" } else { "xdg-open" };
    if let Err(e) = std::fs::create_dir_all(folder).and_then(|()| std::process::Command::new(program).arg(folder).spawn().map(|_| ())) {
        crate::editor::say(format!("The folder cannot be opened: {e}"));
    }
}

#[derive(Default)]
pub struct Pick {
    folder: PathBuf,
    path: String,
    listed: Option<(Instant, Vec<PathBuf>, Vec<PathBuf>)>,
}
impl Pick {
    /// The folder shown, or first the folder `start`. A file once it is clicked, or its path is
    /// typed.
    pub fn show(&mut self, ui: &mut egui::Ui, start: &Path, ends: &[&str]) -> Option<PathBuf> {
        if self.folder.as_os_str().is_empty() {
            let _ = std::fs::create_dir_all(start);
            self.go(start.into());
        }
        if self.listed.as_ref().is_none_or(|l| l.0.elapsed().as_secs() > 2) {
            let (folders, files) = list(&self.folder, ends);
            self.listed = Some((Instant::now(), folders, files));
        }
        let mut chosen = None;
        ui.horizontal(|ui| {
            if ui.button("Up").clicked()
                && let Some(p) = self.folder.parent().map(Path::to_owned)
            {
                self.go(p);
            }
            if ui.button("Open folder").clicked() {
                reveal(&self.folder);
            }
        });
        let r = crate::editor::form::text(ui, "path here", &mut self.path, "Folder or file");
        if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            let p = PathBuf::from(self.path.trim());
            if p.is_dir() {
                self.go(p);
            } else if p.is_file() {
                chosen = Some(p);
            }
        }
        let Some((_, folders, files)) = &self.listed else { return chosen };
        let mut enter = None;
        egui::ScrollArea::vertical().max_height(240.0).auto_shrink([false, true]).show(ui, |ui| {
            // What can be chosen stands above the way to elsewhere.
            for f in files {
                if crate::editor::form::chosen(ui, false, label(f)).clicked() {
                    chosen = Some(f.clone());
                }
            }
            for f in folders {
                if crate::editor::form::chosen(ui, false, format!("{}/", label(f))).clicked() {
                    enter = Some(f.clone());
                }
            }
            if folders.is_empty() && files.is_empty() {
                form::note(ui, format!("No {} files here", ends.iter().map(|e| format!(".{e}")).collect::<Vec<_>>().join(", ")));
            }
        });
        if let Some(f) = enter {
            self.go(f);
        }
        chosen
    }
    fn go(&mut self, to: PathBuf) {
        self.path = to.display().to_string();
        self.folder = to;
        self.listed = None;
    }
}
/// The kinds of pictures that can be read.
pub const PICTURES: [&str; 4] = ["png", "jpg", "jpeg", "webp"];
/// A field for a path, and a button that shows the folders of this computer to choose a file from.
pub fn field(ui: &mut egui::Ui, path: &mut String, hint: &str, ends: &[&str]) -> bool {
    static OPEN: Mutex<Option<(egui::Id, Pick)>> = Mutex::new(None);
    let before = path.clone();
    let r = form::quiet(ui, "Choose a file");
    egui::Popup::menu(&r).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).width(330.0).show(|ui| {
        egui::Frame::new().inner_margin(egui::Margin::symmetric(8, 8)).show(ui, |ui| {
            let mut open = OPEN.lock().unwrap_or_else(|e| e.into_inner());
            if open.as_ref().is_none_or(|o| o.0 != r.id) {
                *open = Some((r.id, Pick::default()));
            }
            let Some((_, pick)) = open.as_mut() else { return };
            let start = Path::new(path.trim()).parent().filter(|p| p.is_dir()).map(Path::to_owned);
            let start = start.or_else(|| std::env::home_dir().map(|h| h.join("Pictures")).filter(|p| p.is_dir())).unwrap_or_else(|| own("pictures"));
            if let Some(p) = pick.show(ui, &start, ends) {
                *path = p.display().to_string();
                ui.close();
            }
        });
    });
    crate::editor::form::text(ui, hint, path, hint);
    *path != before
}
/// Where our own files of a kind lie.
pub fn own(kind: &str) -> PathBuf {
    config::dir().join(kind)
}
/// `NAME.end`, or `NAME (2).end` and so on where that is taken.
pub fn free(folder: &Path, name: &str, end: &str) -> PathBuf {
    let name = config::file_name(if name.trim().is_empty() { "unnamed" } else { name });
    (1..).map(|n| folder.join(if n == 1 { format!("{name}.{end}") } else { format!("{name} ({n}).{end}") })).find(|p| !p.exists()).unwrap_or_default()
}
