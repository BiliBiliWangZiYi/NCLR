//! `SettingsBackup.java` and `FileDialogs.java`: the settings as a file or as text.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use crate::config::{self, Config};

pub fn folder() -> PathBuf {
    let folder = Path::new("simpleblood").join("settings");
    let _ = std::fs::create_dir_all(&folder);
    std::path::absolute(&folder).unwrap_or(folder)
}

/// `settings-` and the local time.
pub fn new_name() -> String {
    let now = crate::local_civil::current_ms();
    let t = crate::local_civil::cached(now);
    format!("settings-{:04}-{:02}-{:02}-{:02}{:02}{:02}.json", t.year + 1900, t.month + 1, t.day, t.hour, t.min, t.sec)
}

pub fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

pub fn write(file: &Path) -> bool {
    let text = config::write(&config::get()).map_err(|e| e.to_string());
    let done = text.and_then(|text| {
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::write(file, text).map_err(|e| e.to_string())
    });
    if let Err(e) = &done {
        log::warn!("Simple Blood: could not save the settings to {}: {e}", file.display());
    }
    done.is_ok()
}

pub fn read(file: &Path) -> Option<Config> {
    let text = std::fs::read_to_string(file)
        .inspect_err(|e| log::warn!("Simple Blood: could not read {}: {e}", file.display()))
        .ok()?;
    parse(&text)
}

/// `apply`: only an object holds settings.
pub fn parse(text: &str) -> Option<Config> {
    if !text.trim().starts_with('{') {
        return None;
    }
    config::read(text).ok()
}

/// A file window that is open; what was picked comes later.
pub struct Dialog {
    pub save: bool,
    answer: Receiver<Option<PathBuf>>,
}

impl Dialog {
    pub fn save(title: &str, at: &Path) -> Self {
        Self::show(true, windows(true, title, at.parent().unwrap_or(at), &file_name(at)))
    }
    pub fn open(title: &str, folder: &Path) -> Self {
        Self::show(false, windows(false, title, folder, ""))
    }
    /// The first of `programs` that is there shows the window.
    fn show(save: bool, programs: Vec<Command>) -> Self {
        let (tx, answer) = channel();
        std::thread::spawn(move || {
            let out = programs.into_iter().find_map(|mut program| program.output().ok());
            if out.is_none() {
                log::warn!("Simple Blood: no program here can show a file window");
            }
            // Nothing picked: the program fails or says nothing.
            let path = out.filter(|o| o.status.success());
            let path = path.map(|o| String::from_utf8_lossy(&o.stdout).trim_end_matches(['\r', '\n']).to_owned());
            let _ = tx.send(path.filter(|p| !p.is_empty()).map(PathBuf::from));
        });
        Dialog { save, answer }
    }
    /// None while the window is open.
    pub fn picked(&self) -> Option<Option<PathBuf>> {
        match self.answer.try_recv() {
            Ok(path) => Some(path),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(None),
        }
    }
}

/// What can show a file window on this system, best first. Each writes the path that was picked.
#[cfg(target_os = "macos")]
fn windows(save: bool, title: &str, folder: &Path, name: &str) -> Vec<Command> {
    let quoted = |text: &str| format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""));
    let (title, folder) = (quoted(title), quoted(&folder.to_string_lossy()));
    let script = if save {
        format!("POSIX path of (choose file name with prompt {title} default location POSIX file {folder} default name {})", quoted(name))
    } else {
        format!("POSIX path of (choose file with prompt {title} of type {{\"json\"}} default location POSIX file {folder})")
    };
    let mut program = Command::new("/usr/bin/osascript");
    program.args(["-e", &script]);
    vec![program]
}

#[cfg(windows)]
fn windows(save: bool, title: &str, folder: &Path, name: &str) -> Vec<Command> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let kind = if save { "SaveFileDialog" } else { "OpenFileDialog" };
    // The texts come in as variables, so nothing in them is read as code.
    let script = format!(
        "[Console]::OutputEncoding = [Text.Encoding]::UTF8; Add-Type -AssemblyName System.Windows.Forms; \
         $d = New-Object System.Windows.Forms.{kind}; $d.Title = $env:SIMPLEBLOOD_TITLE; $d.Filter = 'JSON|*.json'; \
         $d.InitialDirectory = $env:SIMPLEBLOOD_FOLDER; $d.FileName = $env:SIMPLEBLOOD_NAME; \
         if ($d.ShowDialog() -eq 'OK') {{ [Console]::Write($d.FileName) }}"
    );
    let mut program = Command::new("powershell.exe");
    program.args(["-NoProfile", "-STA", "-Command", &script]).creation_flags(CREATE_NO_WINDOW);
    program.env("SIMPLEBLOOD_TITLE", title).env("SIMPLEBLOOD_FOLDER", folder).env("SIMPLEBLOOD_NAME", name);
    vec![program]
}

#[cfg(not(any(windows, target_os = "macos")))]
fn windows(save: bool, title: &str, folder: &Path, name: &str) -> Vec<Command> {
    // With an empty name the path ends in `/`: the window opens in the folder.
    let at = folder.join(name);
    let mut zenity = Command::new("zenity");
    zenity.args(["--file-selection", "--file-filter=*.json", "--title", title, "--filename"]).arg(&at);
    if save {
        zenity.args(["--save", "--confirm-overwrite"]);
    }
    let mut kdialog = Command::new("kdialog");
    kdialog.args(["--title", title, if save { "--getsavefilename" } else { "--getopenfilename" }]).arg(&at).arg("*.json");
    vec![zenity, kdialog]
}

/// `Util.getPlatform().openPath`
pub fn open_folder(folder: &Path) {
    let program = if cfg!(target_os = "macos") {
        "/usr/bin/open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    let _ = Command::new(program).arg(folder).spawn();
}
