//! The mod's `log` messages. A mod has its own copy of the `log` crate, which the game does not
//! listen to: `native/client.rs` hands over the way into the game's log, and until then lines wait.
use log::{Level, LevelFilter, Log, Metadata, Record};
use std::sync::{Mutex, PoisonError};

/// Takes a level (1 error, 2 warning, 3 anything else) and a line.
pub type Write = fn(u8, &str);

enum Out {
    /// Not connected yet, with the lines so far.
    Waiting(Vec<(u8, String)>),
    Open(Write),
}
static OUT: Mutex<Out> = Mutex::new(Out::Waiting(Vec::new()));
/// More lines than this do not wait.
const WAITING: usize = 200;

struct ToGame;
impl Log for ToGame {
    fn enabled(&self, about: &Metadata<'_>) -> bool {
        // The crates the mod brings stay quiet unless something is wrong.
        about.level() <= Level::Warn || about.target().starts_with(env!("CARGO_CRATE_NAME"))
    }
    fn log(&self, record: &Record<'_>) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let level = (record.level() as u8).min(3);
        let line = format!("[{}] {}", record.target(), record.args());
        let write = match &mut *OUT.lock().unwrap_or_else(PoisonError::into_inner) {
            Out::Open(write) => *write,
            Out::Waiting(lines) => {
                if lines.len() < WAITING {
                    lines.push((level, line));
                }
                return;
            }
        };
        write(level, &line);
    }
    fn flush(&self) {}
}

pub fn install() {
    // Refused only when it is there already.
    if log::set_logger(&ToGame).is_ok() {
        log::set_max_level(LevelFilter::Info);
    }
}

pub fn connect(write: Write) {
    let before = std::mem::replace(&mut *OUT.lock().unwrap_or_else(PoisonError::into_inner), Out::Open(write));
    if let Out::Waiting(lines) = before {
        lines.iter().for_each(|(level, line)| write(*level, line));
    }
}
