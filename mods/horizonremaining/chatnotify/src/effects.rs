//! What a notification does, queued by the chat (which has no game) for the next step that has
//! one: `TimingUtil`, `ResponseUtil` and the sounds.

use std::any::Any;
use std::sync::Mutex;
use std::sync::atomic::Ordering;

use crate::config::{Response, ResponseType};

/// The client's own text, which only the hooks can name.
pub type ClientText = Box<dyn Any + Send>;

pub enum Effect {
    Sound { id: String, source: crate::config::SoundSource, volume: f32, pitch: f32 },
    StatusBar { text: ClientText, stay: i32 },
    Title { title: ClientText, subtitle: Option<ClientText>, fade_in: i32, stay: i32, fade_out: i32 },
    Toast { text: ClientText, millis: i64 },
    /// Opens the chat with the text typed, when no screen is open.
    Type { text: String },
    Clipboard { text: String },
}

struct Scheduled {
    response: Response,
    sending: String,
    ticks: i32,
    done: bool,
}

struct Queues {
    /// Effects and the ticks left before each happens.
    effects: Vec<(i32, Effect)>,
    responses: Vec<Scheduled>,
}

static QUEUES: Mutex<Queues> = Mutex::new(Queues { effects: Vec::new(), responses: Vec::new() });

fn queues() -> std::sync::MutexGuard<'static, Queues> {
    QUEUES.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn push(delay: i32, effect: Effect) {
    queues().effects.push((delay, effect));
}

/// The effects due at once.
pub fn now() -> Vec<Effect> {
    let mut queues = queues();
    let all = std::mem::take(&mut queues.effects);
    let (due, later): (Vec<_>, Vec<_>) = all.into_iter().partition(|(delay, _)| *delay <= 0);
    queues.effects = later;
    due.into_iter().map(|(_, e)| e).collect()
}

/// `ResponseUtil.send`.
pub fn respond(response: &Response, sending: String, delay: i32) {
    queues().responses.push(Scheduled { response: response.clone(), sending, ticks: delay, done: false });
}

pub fn clear() {
    let mut queues = queues();
    queues.effects.clear();
    queues.responses.clear();
}

/// One client tick: delayed effects count down, and the messages to send now are returned.
/// `connected` is false with no server to send to.
pub fn tick(connected: bool) -> (Vec<Effect>, Vec<String>) {
    let mut due = Vec::new();
    let mut sending = Vec::new();
    {
        let mut queues = queues();
        for (delay, _) in &mut queues.effects {
            if *delay > 0 {
                *delay -= 1;
            }
        }
        if !connected {
            queues.responses.clear();
        }
        queues.responses.retain_mut(|s| {
            let left = s.response.cooldown.fetch_sub(1, Ordering::Relaxed) - 1;
            s.ticks -= 1;
            if s.ticks <= 0 && !s.done {
                s.done = true;
                if left <= 0 {
                    s.response.cooldown.store(s.response.cooldown_ticks, Ordering::Relaxed);
                    // CommandKeys macros need that mod, which has no Horizon port.
                    if !s.sending.trim().is_empty() && s.response.kind != ResponseType::CommandKeys {
                        sending.push(s.sending.clone());
                    }
                }
                true
            } else {
                !(s.done && left <= 0)
            }
        });
    }
    due.extend(now());
    (due, sending)
}

// --- Toasts --------------------------------------------------------------------------------------

/// A toast on screen, drawn by the mod.
pub struct Toast {
    pub text: mod_api::Text,
    pub millis: i64,
    pub shown: Option<std::time::Instant>,
}

static TOASTS: Mutex<Vec<Toast>> = Mutex::new(Vec::new());

pub fn toasts() -> std::sync::MutexGuard<'static, Vec<Toast>> {
    TOASTS.lock().unwrap_or_else(|e| e.into_inner())
}

// --- The chat's way to the game ------------------------------------------------------------------

/// Processes one chat line in place; false removes it. The argument is the client's own text.
pub type Processor = fn(&mut dyn Any) -> bool;

static PROCESSOR: std::sync::OnceLock<(std::thread::ThreadId, Processor)> = std::sync::OnceLock::new();

/// The game's module hands in the matching code (the chat cannot hold it itself), from the
/// client's tick: a world's own server runs in this process and has a chat of its own.
pub fn set_processor(processor: Processor) {
    let _ = PROCESSOR.set((std::thread::current().id(), processor));
}

pub fn process_line(text: &mut dyn Any) -> bool {
    PROCESSOR
        .get()
        .is_none_or(|(client, process)| std::thread::current().id() != *client || process(text))
}

// --- Sounds --------------------------------------------------------------------------------------

/// A sound as ChatNotify plays it: on a chosen mixer group, or the master one (`None`).
pub fn preview_sound(id: &str, source: Option<crate::config::SoundSource>, volume: f32, pitch: f32) -> mod_api::SoundPlay {
    use crate::config::SoundSource as Source;
    let mut sound = mod_api::SoundPlay::ui(id);
    sound.source = match source.unwrap_or(Source::Master) {
        Source::Master => mod_api::SoundSource::Master,
        Source::Music => mod_api::SoundSource::Music,
        Source::Records => mod_api::SoundSource::Records,
        Source::Weather => mod_api::SoundSource::Weather,
        Source::Blocks => mod_api::SoundSource::Blocks,
        Source::Hostile => mod_api::SoundSource::Hostile,
        Source::Neutral => mod_api::SoundSource::Neutral,
        Source::Players => mod_api::SoundSource::Players,
        Source::Ambient => mod_api::SoundSource::Ambient,
        Source::Voice => mod_api::SoundSource::Voice,
        Source::Ui => mod_api::SoundSource::Ui,
    };
    sound.volume = volume;
    sound.pitch = pitch;
    sound
}

static PREVIEW: Mutex<Option<mod_api::SoundRef>> = Mutex::new(None);

/// `SoundList.playNotifSound`: the last test stops first.
pub fn preview(host: &dyn mod_api::ClientHost, id: &str, volume: f32, pitch: f32) {
    if crate::config::identifier(id).is_none() {
        return;
    }
    let source = crate::config::with(|c| c.sound_source);
    let mut last = PREVIEW.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(sound) = last.take() {
        sound.stop(host);
    }
    *last = host.play_local_sound(&preview_sound(id, Some(source), volume, pitch), 0);
}
