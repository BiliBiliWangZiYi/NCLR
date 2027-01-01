//! Lua for the script brush, Lua masks and custom tools (`tools/custom/`): `$..$` directives, functions to read and set blocks,
//! and a cage: no files, no network, no processes, limits of time and memory.
pub mod declare;
pub mod engine;
pub mod icon;
pub mod kit;
pub mod lua;
pub mod mask;
pub mod text;

/// What went wrong, and in which line (from 1) if that is known.
#[derive(Clone, PartialEq, Debug)]
pub struct Trouble {
    pub line: Option<usize>,
    pub text: String,
}
/// Characters of a mistake that are shown.
const TEXT_MOST: usize = 300;
impl Trouble {
    pub fn new(line: Option<usize>, text: impl Into<String>) -> Self {
        let text = text.into();
        // It stands in the status bar and in a window: an error can be a text of a megabyte.
        let text = if text.chars().nth(TEXT_MOST).is_some() { text.chars().take(TEXT_MOST).chain("...".chars()).collect() } else { text };
        Self { line, text }
    }
}
impl std::fmt::Display for Trouble {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.line {
            Some(l) => write!(f, "Line {l}: {}", self.text),
            None => f.write_str(&self.text),
        }
    }
}
