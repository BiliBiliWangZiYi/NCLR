//! `NCRCore.java`.

/// `LogManager.getLogger("NoChatRestrictions")`: lines on the game's standard error, which the
/// game's log keeps.
pub struct Logger(&'static str);

impl Logger {
    pub fn info(&self, message: &str) {
        eprintln!("[{}/INFO]: {message}", self.0);
    }

    /// `LOGGER.debug`: Fabric's default log level hides these; kept off here too.
    pub fn debug(&self, _message: &str) {}

    pub fn fatal(&self, message: &str) {
        eprintln!("[{}/FATAL]: {message}", self.0);
    }
}

pub static LOGGER: Logger = Logger("NoChatRestrictions");
