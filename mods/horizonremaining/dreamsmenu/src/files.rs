// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! Lets the player choose a file in a window of their system's.
use std::{
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
};

/// What the window is called, and the files it shows: their name and their endings.
pub struct Ask {
    pub title: String,
    pub name: String,
    pub endings: &'static [&'static str],
}

static CHOOSING: AtomicBool = AtomicBool::new(false);

pub fn is_choosing() -> bool {
    CHOOSING.load(Ordering::Relaxed)
}

/// Opens the window, if none is, and gives `then` the file; nothing when there can't be a window.
pub fn choose(ask: Ask, then: impl FnOnce(Option<PathBuf>) + Send + 'static) {
    if CHOOSING.swap(true, Ordering::Relaxed) {
        return;
    }
    std::thread::spawn(move || {
        let picked = window(&ask);
        CHOOSING.store(false, Ordering::Relaxed);
        match picked {
            Ok(Some(path)) => then(Some(path)),
            Ok(None) => {}
            Err(e) => {
                eprintln!("dreamsmenu: no window to choose a file in: {e}");
                then(None);
            }
        }
    });
}

#[cfg(any(test, not(target_os = "macos")))]
fn patterns(endings: &[&str], between: &str) -> String {
    endings.iter().map(|e| format!("*.{e}")).collect::<Vec<_>>().join(between)
}

/// The words go in through the environment, so no shell reads them.
#[cfg(windows)]
fn window(ask: &Ask) -> std::io::Result<Option<PathBuf>> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const SCRIPT: &str = "[Console]::OutputEncoding = [Text.Encoding]::UTF8; \
        Add-Type -AssemblyName System.Windows.Forms; \
        $d = New-Object System.Windows.Forms.OpenFileDialog; \
        $d.Title = $env:DREAMS_TITLE; $d.Filter = $env:DREAMS_FILTER; \
        $o = New-Object System.Windows.Forms.Form -Property @{TopMost = $true}; \
        if ($d.ShowDialog($o) -eq 'OK') { [Console]::Write($d.FileName) }";
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    let shell = std::path::Path::new(&root).join("System32\\WindowsPowerShell\\v1.0\\powershell.exe");
    let mut command = Command::new(shell);
    command.args(["-NoProfile", "-NonInteractive", "-STA", "-Command", SCRIPT]).creation_flags(CREATE_NO_WINDOW);
    command.env("DREAMS_TITLE", &ask.title);
    command.env("DREAMS_FILTER", format!("{}|{}", ask.name.replace('|', " "), patterns(ask.endings, ";")));
    answer(command)
}

#[cfg(target_os = "macos")]
fn window(ask: &Ask) -> std::io::Result<Option<PathBuf>> {
    let kinds: Vec<_> = ask.endings.iter().map(|e| format!("\"{e}\"")).collect();
    let script = format!(
        "POSIX path of (choose file with prompt (system attribute \"DREAMS_TITLE\") of type {{{}}})",
        kinds.join(", ")
    );
    let mut command = Command::new("osascript");
    command.args(["-e", &script]).env("DREAMS_TITLE", &ask.title);
    answer(command)
}

#[cfg(not(any(windows, target_os = "macos")))]
fn window(ask: &Ask) -> std::io::Result<Option<PathBuf>> {
    let patterns = patterns(ask.endings, " ");
    let mut zenity = Command::new("zenity");
    let filter = format!("--file-filter={} | {patterns}", ask.name.replace('|', " "));
    zenity.args(["--file-selection", &filter, &format!("--title={}", ask.title)]);
    answer(zenity).or_else(|_| {
        let mut kdialog = Command::new("kdialog");
        kdialog.args(["--title", &ask.title, "--getopenfilename", ".", &patterns]);
        answer(kdialog)
    })
}

/// The path a window wrote out; nothing when it was closed.
fn answer(mut command: Command) -> std::io::Result<Option<PathBuf>> {
    let out = command.output()?;
    let path = String::from_utf8_lossy(&out.stdout).trim_end_matches(['\r', '\n']).to_owned();
    Ok((!path.is_empty()).then(|| path.into()))
}

#[cfg(test)]
mod tests {
    #[test]
    fn files_are_shown_by_their_endings() {
        assert_eq!(super::patterns(&["png", "gif"], ";"), "*.png;*.gif");
    }
}
