//! FPS profiler for the Horizon client. `/fps start [seconds]` measures the frame rate (average,
//! 1% and 0.1% lows, the longest frames and whether chunks came in them), says it in the chat and
//! writes a report to `fpsprof/` in the game folder. `/fps hud` shows the live FPS.
//!
//! In the background it sums up each minute (`pulse`) and sends the server 18 numbers (`wire`) when
//! the server has `fpsprof_server`; `/fps report off` stops that.
//!
//! Only the mod API is used, no mixins: such a package carries over to later engine builds by itself.

pub mod core;
mod minute;
mod pulse;
mod wire;

use crate::core::{Frame, analyze, chat_lines, markdown, stats};
use mod_api::{
    ClientBlockChangedEvent, ClientChunkLoadEvent, ClientHost, ClientPlayerLoggingInEvent,
    ClientPlayerLoggingOutEvent, Command, CommandEvent, Corner, Flow, Host,
    RegisterClientCommandsEvent, RegistrationContext, Registrar, RenderFramePostEvent,
    RenderGuiPostEvent, Text,
};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const DEFAULT_SECONDS: u32 = 20;
const MAX_SECONDS: u32 = 120;
/// Frames the live line looks back over (about ten seconds at 60 FPS).
const LIVE_FRAMES: usize = 600;

type Outcome = Result<(Vec<String>, PathBuf), String>;

struct Recording {
    started: Instant,
    seconds: u32,
    last: Instant,
    frames: Vec<Frame>,
    /// Where the report goes.
    path: PathBuf,
}

#[derive(Default)]
struct State {
    recording: Option<Recording>,
    /// The report being worked out on its own thread.
    analysing: Option<Arc<Mutex<Option<Outcome>>>>,
    hud: bool,
    last: Option<Instant>,
    live: VecDeque<f32>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
/// Chunks that arrived since the last frame.
static CHUNKS: AtomicU32 = AtomicU32::new(0);

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    let mut g = STATE.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(State::default))
}

fn say(host: &mut dyn ClientHost, text: &str) {
    let _ = host.chat_line(Text::literal(format!("[FPS] {text}")));
}

const HELP: &[&str] = &[
    "/fps start [секунди]: заміряти (за замовчуванням 20 с, до 120) FPS і найдовші кадри",
    "/fps stop: закінчити раніше",
    "/fps hud: показувати FPS у куті екрана (ще раз: сховати)",
    "/fps folder: де лежать звіти",
    "/fps report on|off: чи надсилати серверу підсумок раз на хвилину (FPS, пінг, відкочені блоки)",
];

/// `<game folder>/fpsprof` (`Host::instance_dir`, as the old `Game::game_dir()`).
fn folder(host: &dyn Host) -> PathBuf {
    host.instance_dir().join("fpsprof")
}

/// Runs `/fps …` (the line without its slash); true when the command was ours.
fn command(host: &mut dyn ClientHost, line: &str) -> bool {
    let mut words = line.trim_start_matches('/').split_whitespace();
    match words.next() {
        Some("fps" | "fpsprof") => {}
        _ => return false,
    }
    let args: Vec<&str> = words.collect();
    match args.as_slice() {
        ["start"] | ["start", _] => {
            let seconds = match args.get(1).map(|s| s.parse::<u32>()) {
                None => DEFAULT_SECONDS,
                Some(Ok(s)) if (1..=MAX_SECONDS).contains(&s) => s,
                Some(_) => {
                    say(host, &format!("Секунди: від 1 до {MAX_SECONDS}"));
                    return true;
                }
            };
            start(host, seconds);
        }
        ["stop"] => {
            match with(|s| s.recording.take()) {
                Some(r) => finish_recording(host, r),
                None => say(host, "Зараз нічого не записується"),
            }
        }
        ["hud"] => {
            let on = with(|s| {
                s.hud = !s.hud;
                s.hud
            });
            say(
                host,
                if on {
                    "FPS у куті екрана: увімкнено"
                } else {
                    "FPS у куті екрана: вимкнено"
                },
            );
        }
        ["report"] | ["report", "on" | "off"] => {
            let on = minute::reporting(&*host, args.get(1).map(|a| *a == "on"));
            let what = if on { "надсилається" } else { "не надсилається" };
            say(host, &format!("Підсумок серверу раз на хвилину: {what}"));
        }
        ["folder"] => {
            let dir = folder(&*host);
            say(host, &format!("Звіти: {}", dir.display()));
        }
        _ => {
            for l in HELP {
                say(host, l);
            }
        }
    }
    true
}

fn start(host: &mut dyn ClientHost, seconds: u32) {
    if with(|s| s.recording.is_some() || s.analysing.is_some()) {
        say(host, "Замір уже йде");
        return;
    }
    let dir = folder(&*host);
    if let Err(e) = std::fs::create_dir_all(&dir) {
        say(host, &format!("Не вдалося створити {}: {e}", dir.display()));
        return;
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let now = Instant::now();
    with(|s| {
        s.recording = Some(Recording {
            started: now,
            seconds,
            last: now,
            frames: Vec::new(),
            path: dir.join(format!("fps-{stamp}.md")),
        });
    });
    say(
        host,
        &format!("Заміряю {seconds} с. Грай як зазвичай і роби те, що гальмує."),
    );
}

/// The frames are counted: the report is put together on its own thread.
fn finish_recording(host: &mut dyn ClientHost, r: Recording) {
    let slot = Arc::new(Mutex::new(None));
    let out = Arc::clone(&slot);
    let spawned = std::thread::Builder::new()
        .name("fpsprof-report".into())
        .spawn(move || {
            let result = report(r);
            *out.lock().unwrap_or_else(|p| p.into_inner()) = Some(result);
        });
    match spawned {
        Ok(_) => with(|s| s.analysing = Some(slot)),
        Err(e) => say(host, &format!("Не вдалося порахувати звіт: {e}")),
    }
}

/// Each frame: its length (and the chunks in it) while recording, the report when it is ready.
/// Cheap when idle: one lock and a ring-buffer push.
fn frame(host: &mut dyn ClientHost) {
    let now = Instant::now();
    let chunks = CHUNKS.swap(0, Relaxed);
    let mut length = None;
    let done = with(|s| {
        if let Some(last) = s.last.replace(now) {
            let ms = (now - last).as_secs_f32() * 1000.0;
            length = Some(ms);
            s.live.push_back(ms);
            if s.live.len() > LIVE_FRAMES {
                s.live.pop_front();
            }
        }
        let r = s.recording.as_mut()?;
        let ms = (now - r.last).as_secs_f32() * 1000.0;
        r.last = now;
        r.frames.push(Frame {
            end_s: (now - r.started).as_secs_f32(),
            ms,
            chunks,
        });
        (r.started.elapsed() >= Duration::from_secs(u64::from(r.seconds)))
            .then(|| s.recording.take())
            .flatten()
    });
    if let Some(ms) = length {
        minute::frame(host, now, ms, chunks);
    }
    if let Some(r) = done {
        finish_recording(host, r);
    }
    let outcome = with(|s| {
        let slot = s.analysing.as_ref()?;
        let taken = slot.lock().unwrap_or_else(|p| p.into_inner()).take()?;
        s.analysing = None;
        Some(taken)
    });
    match outcome {
        Some(Ok((lines, path))) => {
            for l in lines {
                say(host, &l);
            }
            say(host, &format!("Повний звіт: {}", path.display()));
        }
        Some(Err(e)) => say(host, &format!("Звіт не вийшов: {e}")),
        None => {}
    }
}

/// On the report's own thread: sums the frames up and writes the report.
fn report(r: Recording) -> Outcome {
    if r.frames.is_empty() {
        return Err("жодного кадру".into());
    }
    let a = analyze(&r.frames);
    let path = r.path;
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    let md = markdown(&a, &name);
    std::fs::write(&path, md).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok((chat_lines(&a), path))
}

/// The HUD lines: the recording's countdown and the live FPS (`/fps hud`).
fn hud_lines() -> Vec<(String, u32)> {
    with(|s| {
        let mut out = Vec::new();
        if let Some(r) = &s.recording {
            let left = u64::from(r.seconds).saturating_sub(r.started.elapsed().as_secs());
            out.push((format!("FPS-замір: ще {left} с"), 0xFF5555));
        } else if s.analysing.is_some() {
            out.push(("FPS-замір: рахую звіт".to_owned(), 0xFFFF55));
        }
        if s.hud && !s.live.is_empty() {
            let ms: Vec<f32> = s.live.iter().copied().collect();
            let st = stats(&ms);
            let last_s: Vec<f32> = s
                .live
                .iter()
                .rev()
                .scan(0.0f32, |t, m| {
                    *t += m;
                    (*t <= 1000.0).then_some(*m)
                })
                .collect();
            let now_fps = if last_s.is_empty() {
                0.0
            } else {
                last_s.len() as f64 * 1000.0 / f64::from(last_s.iter().sum::<f32>())
            };
            let color = if now_fps >= 50.0 {
                0x55FF55
            } else if now_fps >= 25.0 {
                0xFFFF55
            } else {
                0xFF5555
            };
            out.push((
                format!(
                    "FPS {now_fps:.0}  1% low {:.0}  макс кадр {:.0} мс",
                    st.low1_fps, st.max_ms
                ),
                color,
            ));
        }
        out
    })
}

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl mod_api::Hooks for Mod {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        minute::register(r);
    }

    fn client_player_logging_in(
        &self,
        host: &mut dyn ClientHost,
        _: &mut ClientPlayerLoggingInEvent,
    ) {
        minute::joined(host);
    }

    fn client_player_logging_out(
        &self,
        _: &mut dyn ClientHost,
        _: &mut ClientPlayerLoggingOutEvent,
    ) {
        minute::left();
    }

    fn client_chunk_load(&self, _: &mut dyn ClientHost, _: &mut ClientChunkLoadEvent) {
        CHUNKS.fetch_add(1, Relaxed);
    }

    fn client_block_changed(&self, _: &dyn ClientHost, event: &mut ClientBlockChangedEvent) {
        minute::block_changed(event);
    }

    /// `/fps` and `/fpsprof`, so the chat completes them.
    fn register_client_commands(
        &self,
        _: &mut dyn ClientHost,
        event: &mut RegisterClientCommandsEvent<'_>,
    ) {
        for name in ["fps", "fpsprof"] {
            event.commands.push(Command::new(name));
            event
                .commands
                .push(Command::new(&format!("{name} <args:text>")));
        }
    }

    /// `/fps …`, run on the client before the server sees it.
    fn command(&self, host: &mut dyn ClientHost, event: &mut CommandEvent<'_>) -> Flow {
        if command(host, event.command) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn render_frame_post(&self, host: &mut dyn ClientHost, _: &mut RenderFramePostEvent) {
        frame(host);
    }

    fn render_gui_post(&self, _: &dyn ClientHost, event: &mut RenderGuiPostEvent<'_>) {
        let lines = hud_lines();
        if lines.is_empty() {
            return;
        }
        let w = lines
            .iter()
            .map(|(t, _)| event.draw.text_width(t))
            .fold(0.0f32, f32::max)
            + 8.0;
        let h = lines.len() as f32 * 10.0 + 6.0;
        let (x, y) = event.corners.place(Corner::TopLeft, w, h);
        event
            .draw
            .fill_gradient([x, y, w, h], 0x9000_0000, 0x9000_0000);
        for (i, (text, rgb)) in lines.iter().enumerate() {
            // `DrawContext::text` takes ARGB: fully transparent text draws nothing, so the opaque alpha
            // is added to the RGB colour.
            event.draw.text(
                text,
                [x + 4.0, y + 4.0 + i as f32 * 10.0],
                0xFF00_0000 | *rgb,
                true,
            );
        }
    }
}
