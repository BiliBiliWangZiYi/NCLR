//! Brings the mods' log lines to the game's log.
//!
//! The mods of a game share one copy of the `log` crate, which is not the game's own and which
//! nobody gave a logger: every line sent to it is lost. The first mod to call [`register`] gives it
//! this one, which keeps the lines of all of them until that mod's [`write_down`].

use mod_api::*;
use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// Lines kept while no server runs to write them; the oldest go first.
const MOST: usize = 500;

#[derive(Debug, PartialEq)]
struct Line {
    of: String,
    level: ConsoleLevel,
    text: String,
}

#[derive(Debug, Default)]
struct Lines {
    waiting: VecDeque<Line>,
    left_out: usize,
}

impl Lines {
    fn add(&mut self, line: Line) {
        if self.waiting.len() == MOST {
            self.waiting.pop_front();
            self.left_out += 1;
        }
        self.waiting.push_back(line);
    }
}

static LINES: Mutex<Lines> = Mutex::new(Lines {
    waiting: VecDeque::new(),
    left_out: 0,
});

fn lines() -> MutexGuard<'static, Lines> {
    LINES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The mod whose code is at `path`. A package calls its crates `<id>_hooks`, `<id>`,
/// `rekkit_hooks_<id>` and `rekkit_core_<id>` (`scripts/package_hooks.py`).
fn mod_of(path: &str) -> &str {
    let name = path.split("::").next().unwrap_or(path);
    name.strip_prefix("rekkit_hooks_")
        .or_else(|| name.strip_prefix("rekkit_core_"))
        .or_else(|| name.strip_suffix("_hooks"))
        .unwrap_or(name)
}

struct Logger;

impl log::Log for Logger {
    fn enabled(&self, about: &log::Metadata<'_>) -> bool {
        about.level() <= log::Level::Info
    }

    fn log(&self, record: &log::Record<'_>) {
        if !self.enabled(record.metadata()) {
            return;
        }
        // Written out first: the lock must not be held while something is shown as text.
        let line = Line {
            of: mod_of(record.module_path().unwrap_or(record.target())).to_string(),
            level: match record.level() {
                log::Level::Error => ConsoleLevel::Error,
                log::Level::Warn => ConsoleLevel::Warn,
                _ => ConsoleLevel::Info,
            },
            text: record.args().to_string(),
        };
        lines().add(line);
    }

    fn flush(&self) {}
}

/// Call this first in `register`. When another mod's logger is there already, that one stays.
pub fn register() {
    if log::set_logger(&Logger).is_ok() {
        log::set_max_level(log::LevelFilter::Info);
    }
}

/// Writes what waits to the game's log. Call it at the end of `server_tick` and of
/// `server_stopping`. A client on another's server has no log call: its lines wait for a world
/// of its own.
pub fn write_down(host: &dyn ServerHost) {
    // Its own statement: the lock must be free again before the game is asked anything.
    let Lines { waiting, left_out } = std::mem::take(&mut *lines());
    if left_out > 0 {
        let text = format!("{left_out} earlier lines of the mods are left out");
        let _ = host
            .messages()
            .console_log("rekkit", ConsoleLevel::Warn, &text);
    }
    for Line { of, level, text } in waiting {
        if host.messages().console_log(&of, level, &text).is_err() {
            // Refused for the name (empty, or too long).
            let _ = host.messages().console_log("rekkit", level, &text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use log::Log;

    #[test]
    fn keeps_the_newest_lines() {
        let mut lines = Lines::default();
        for number in 0..MOST + 2 {
            lines.add(Line {
                of: "a_mod".to_string(),
                level: ConsoleLevel::Info,
                text: number.to_string(),
            });
        }
        assert_eq!((lines.waiting.len(), lines.left_out), (MOST, 2));
        assert_eq!(lines.waiting[0].text, "2");
    }

    /// The mod that gave the logger is not always the one that says something.
    #[test]
    fn a_line_is_of_the_mod_whose_code_wrote_it() {
        for path in [
            "rustpower_2_hooks::wires",
            "rustpower_2_hooks",
            "rustpower_2::solver",
            "rekkit_hooks_rustpower_2::game",
            "rekkit_core_rustpower_2::energy",
        ] {
            assert_eq!(mod_of(path), "rustpower_2", "{path}");
        }
    }

    #[test]
    fn warnings_wait_and_debug_lines_do_not() {
        for level in [log::Level::Warn, log::Level::Debug] {
            Logger.log(
                &log::Record::builder()
                    .level(level)
                    .module_path(Some("a_mod_hooks::part"))
                    .args(format_args!("a line of the logging test"))
                    .build(),
            );
        }
        let kept = lines();
        let ours: Vec<_> = kept
            .waiting
            .iter()
            .filter(|line| line.text == "a line of the logging test")
            .collect();
        let warning = Line {
            of: "a_mod".to_string(),
            level: ConsoleLevel::Warn,
            text: "a line of the logging test".to_string(),
        };
        assert_eq!(ours, [&warning]);
    }
}
