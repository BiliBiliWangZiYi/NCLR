//! Exporting to a video file. Horizon captures frames on a fixed clock only in an offscreen
//! client, so the editor starts a second, hidden one on the same recording; it plays the saved
//! project from the first frame to the last, encodes it, puts the file in `exports/` and quits.
//! It runs in a folder of its own, so it never writes the player's settings or worlds.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::{env, fs, io};

/// Names the job file to the hidden client.
pub const JOB_ENV: &str = "HORIZON_STUDIO_RENDER";
/// Horizon gives a mod's exports 64 GiB of raw frames a session.
const RAW_BUDGET: u64 = 64 << 30;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Job {
    pub recording: String,
    pub name: String,
    pub size: [u32; 2],
    pub fps: u32,
    pub start_ms: u32,
    pub end_ms: u32,
    pub frames: u32,
    /// Where the finished video goes.
    pub output: PathBuf,
}

impl Job {
    pub fn max_frames(size: [u32; 2]) -> u32 {
        let frame = u64::from(size[0]) * u64::from(size[1]) * 3;
        ((RAW_BUDGET - (4 << 20)) / frame) as u32
    }

    /// The job this client was started for, if it is the hidden one.
    pub fn from_env() -> Option<(Self, PathBuf)> {
        let path = PathBuf::from(env::var_os(JOB_ENV)?);
        let job = serde_json::from_slice(&fs::read(&path).ok()?).ok()?;
        Some((job, path.parent()?.to_owned()))
    }
}

/// Tells the editor how a render goes: `frames done`, `done`, or `error why`.
pub fn report(dir: &Path, line: &str) {
    let tmp = dir.join("progress.tmp");
    if fs::write(&tmp, line).is_ok() {
        let _ = fs::rename(&tmp, dir.join("progress"));
    }
}

/// The hidden client's finished file, put where the player looks for it.
pub fn publish(dir: &Path, job: &Job) -> io::Result<()> {
    let folder = dir.join("exports").join(&job.name);
    let video = fs::read_dir(&folder)?
        .flatten()
        .map(|e| e.path())
        .find(|p| p.file_stem().is_some_and(|s| s == "video"))
        .ok_or_else(|| io::Error::other("no video was written"))?;
    let output = match video.extension() {
        Some(ext) => job.output.with_extension(ext),
        None => job.output.clone(),
    };
    fs::rename(&video, output)
}

pub enum Progress {
    Running(u32),
    Done,
    Failed(String),
}

/// A hidden client at work.
pub struct Render {
    child: Child,
    dir: PathBuf,
    pub job: Job,
}

/// The game folder this client plays in.
pub fn game_dir() -> PathBuf {
    argument("--game-dir")
        .map(PathBuf::from)
        .or_else(|| env::current_dir().ok())
        .unwrap_or_default()
}

fn argument(name: &str) -> Option<std::ffi::OsString> {
    let mut args = env::args_os();
    while let Some(arg) = args.next() {
        if arg == name {
            return args.next();
        }
        if let Some(value) = arg
            .to_str()
            .and_then(|a| a.strip_prefix(name)?.strip_prefix('='))
        {
            return Some(value.into());
        }
    }
    None
}

/// x264 rather than the graphics card: better for its size, and it works with any driver.
const ENCODER: &str = "-vf scale=out_color_matrix=bt709:out_range=tv,format=yuv420p -c:v libx264 -preset medium -crf 15 -g 120 -colorspace bt709 -color_primaries bt709 -color_trc bt709 -color_range tv";

fn encoder_config() -> io::Result<String> {
    let ffmpeg = env::var_os("PATH")
        .iter()
        .flat_map(env::split_paths)
        .map(|p| p.join("ffmpeg"))
        .find(|p| p.is_file())
        .ok_or_else(|| io::Error::other("ffmpeg is not installed"))?;
    Ok(format!(
        "encoder={}\nencoder_args={ENCODER}\ncontainer=mp4\n",
        ffmpeg.display()
    ))
}

/// Fills `dir` with a game folder that plays like `game` and shares none of its writes.
fn prepare(game: &Path, dir: &Path, job: &Job) -> io::Result<()> {
    fs::create_dir_all(dir.join("recordings"))?;
    let recording = format!("{}.mcpr", job.recording);
    let (from, to) = (
        game.join("recordings").join(&recording),
        dir.join("recordings").join(&recording),
    );
    if fs::hard_link(&from, &to).is_err() {
        fs::copy(&from, &to)?;
    }
    for entry in fs::read_dir(game)?.flatten() {
        let (name, path) = (entry.file_name(), entry.path());
        let text = name.to_string_lossy();
        if path.is_file() {
            if text.ends_with(".txt") && text != "options.txt" {
                fs::copy(&path, dir.join(&name))?;
            }
        } else if matches!(
            &*text,
            "assets"
                | "resourcepacks"
                | "shaderpacks"
                | "horizon-mods"
                | "horizon-native-mods"
                | "config"
        ) {
            link(&path, &dir.join(&name))?;
        }
    }
    // The hidden client is silent, and no window of it takes the screen.
    let options = fs::read_to_string(game.join("options.txt")).unwrap_or_default();
    let mut lines: Vec<&str> = options
        .lines()
        .filter(|l| {
            !["fullscreen:", "soundCategory_master:", "pauseOnLostFocus:"]
                .iter()
                .any(|k| l.starts_with(k))
        })
        .collect();
    lines.extend([
        "fullscreen:false",
        "soundCategory_master:0.0",
        "pauseOnLostFocus:false",
    ]);
    fs::write(dir.join("options.txt"), lines.join("\n") + "\n")?;
    if !dir.join("horizon-export.txt").exists() {
        fs::write(dir.join("horizon-export.txt"), encoder_config()?)?;
    }
    fs::write(dir.join("job.json"), serde_json::to_vec_pretty(job)?)
}

#[cfg(unix)]
fn link(from: &Path, to: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(from, to)
}
#[cfg(target_arch = "wasm32")]
fn link(from: &Path, to: &Path) -> io::Result<()> {
    fs::hard_link(from, to)
}
#[cfg(windows)]
fn link(from: &Path, to: &Path) -> io::Result<()> {
    std::os::windows::fs::symlink_dir(from, to)
}

impl Render {
    pub fn start(game: &Path, job: Job) -> io::Result<Self> {
        fs::create_dir_all(game.join("exports"))?;
        // Folders of renders that ended after their editor's game was closed.
        for entry in fs::read_dir(game.join("exports"))?.flatten() {
            let ours = entry.file_name().to_string_lossy().starts_with(".render-take-");
            let line = fs::read_to_string(entry.path().join("progress")).unwrap_or_default();
            if ours && (line == "done" || line.starts_with("error ")) {
                let _ = fs::remove_dir_all(entry.path());
            }
        }
        let dir = game.join("exports").join(format!(".render-{}", job.name));
        fs::create_dir(&dir)?;
        let started = prepare(game, &dir, &job).and_then(|()| {
            let log = fs::File::create(dir.join("render.log"))?;
            let mut command = Command::new(env::current_exe()?);
            if let Some(resources) = argument("--resources") {
                command.arg("--resources").arg(resources);
            }
            command
                .arg("--game-dir")
                .arg(&dir)
                .arg("--home")
                .arg(&dir)
                .args(["--offscreen", "--width", "640", "--height", "360"])
                .env(JOB_ENV, dir.join("job.json"))
                .env("HORIZON_HOME", &dir)
                .stdin(Stdio::null())
                .stdout(log.try_clone()?)
                .stderr(log)
                .spawn()
        });
        match started {
            Ok(child) => Ok(Self { child, dir, job }),
            Err(e) => {
                let _ = fs::remove_dir_all(&dir);
                Err(e)
            }
        }
    }

    pub fn progress(&mut self) -> Progress {
        let exited = !matches!(self.child.try_wait(), Ok(None));
        let line = fs::read_to_string(self.dir.join("progress")).unwrap_or_default();
        if let Some(why) = line.strip_prefix("error ") {
            return Progress::Failed(why.to_owned());
        }
        match (exited, line.trim()) {
            (true, "done") => Progress::Done,
            (true, _) => Progress::Failed("the hidden client closed early".to_owned()),
            (false, line) => Progress::Running(line.parse().unwrap_or(0)),
        }
    }

    pub fn cancel(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }

    /// Clears the hidden client's folder; a failed one keeps its log beside the exports.
    pub fn clean(mut self, failed: bool) {
        let _ = self.child.wait();
        if failed {
            let kept = self.job.output.with_extension("log");
            let read = |path: PathBuf| fs::read_to_string(path).unwrap_or_default();
            let encoder = self.dir.join("exports").join(&self.job.name);
            let text = read(self.dir.join("render.log")) + &read(encoder.join("encoder.log"));
            let _ = fs::write(kept, text);
        }
        let _ = fs::remove_dir_all(&self.dir);
    }
}
