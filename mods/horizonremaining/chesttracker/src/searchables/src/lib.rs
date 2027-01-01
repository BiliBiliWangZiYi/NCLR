//! Searchables 1.0.3 (branch 26.3, MIT), translated: `lang/*`, `api/*`, the two visitors and the
//! state of `AutoComplete`. Positions count characters (Java counts UTF-16 units; they differ only
//! past the basic plane).
//!
//! The screen draws: the edit box's text by [`Highlighter::format`], its suggestions by
//! [`AutoComplete::rows`]. On every change of the box's value call, in this order,
//! [`Highlighter::accept`], [`Completion::accept`] and [`AutoComplete::accept`].

pub mod complete;
pub mod lang;
pub mod range;
pub mod types;

pub use complete::{AutoComplete, Completion, Highlighter, Row, Style};
pub use range::TokenRange;
pub use types::{CompletionSuggestion, SearchableComponent, SearchableType};
