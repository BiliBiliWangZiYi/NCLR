//! `ChatCopyUtil.saveImage` and `clipboard/MacOSCompat`: the picture as a PNG in
//! `screenshots/chat`, and on the pasteboard.

use std::path::{Path, PathBuf};
use std::process::Command;

/// `copyString`'s `§[0-9a-z]`, any case.
pub fn without_formatting(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '§' && chars.peek().is_some_and(char::is_ascii_alphanumeric) {
            chars.next();
        } else {
            out.push(c);
        }
    }
    out
}

/// `Util.getFilenameFormattedDateTime`.
fn now() -> String {
    let out = Command::new("/bin/date").arg("+%Y-%m-%d_%H.%M.%S").output();
    out.ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "chat".into())
}

fn file_name(directory: &Path) -> PathBuf {
    let stamp = now();
    let mut i = 1;
    loop {
        let suffix = if i == 1 { String::new() } else { format!("_{i}") };
        let file = directory.join(format!("{stamp}{suffix}.png"));
        if !file.exists() {
            return file;
        }
        i += 1;
    }
}

pub fn write_png(file: &Path, rgba: &[u8], width: u32, height: u32) -> Result<(), String> {
    let out = std::fs::File::create(file).map_err(|e| e.to_string())?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(out), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(rgba).map_err(|e| e.to_string())?;
    writer.finish().map_err(|e| e.to_string())
}

fn to_pasteboard(file: &Path) -> bool {
    if !cfg!(target_os = "macos") {
        return false;
    }
    let done = Command::new("/usr/bin/osascript")
        .args(["-e", "on run argv"])
        .args(["-e", "set the clipboard to (read (POSIX file (item 1 of argv)) as «class PNGf»)"])
        .args(["-e", "end run"])
        .arg(file)
        .status();
    done.is_ok_and(|s| s.success())
}

/// Writes the picture and copies it; `keep` is "Save Image". Whether it reached the clipboard,
/// and nothing when the file could not be written (`saveImage` only logs that).
pub fn save_and_copy(rgba: &[u8], width: u32, height: u32, keep: bool) -> Option<bool> {
    let directory = Path::new("screenshots/chat");
    let done = std::fs::create_dir_all(directory).map_err(|e| e.to_string()).and_then(|()| {
        let file = file_name(directory);
        write_png(&file, rgba, width, height)?;
        std::fs::canonicalize(&file).map_err(|e| e.to_string())
    });
    match done {
        Ok(file) => {
            let copied = to_pasteboard(&file);
            if !keep {
                let _ = std::fs::remove_file(&file);
            }
            Some(copied)
        }
        Err(e) => {
            eprintln!("[ChatShot] WARN Failed to write the image: {e}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn formatting_codes_are_left_out() {
        assert_eq!(super::without_formatting("§e§lCopy §Rdone §"), "Copy done §");
    }
}
