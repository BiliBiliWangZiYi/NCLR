//! The monitor family: the two upstream blocks that *answer* `computercraft:peripheral`.
//!
//! Pure: no host, no world. [`Monitor`] is the answering peripheral; `lib.rs` implements the
//! pinned [`Peripheral`](crate::peripheral::Peripheral) trait over it and registers the two blocks.
//! Everything here is read from the artefact's own shipped data (`rom/help/monitors.txt`,
//! `rom/programs/monitor.lua`, the blockstates and the recipes) — see `FINDINGS.md`.
//!
//! Upstream's Lua checks `peripheral.getType(side) == "monitor"` for both variants. This port
//! namespaces every type it answers (the probe answers `computercraft:harness`), so the monitor
//! answers `computercraft:monitor`; the one-block terminal's 16-column wrap is unchanged.

use crate::runtime::{LuaValue, TERM_LINES, TERM_WIDTH, Terminal};

/// The type name both monitors answer (`rom/help/monitors.txt`).
pub const MONITOR_TYPE: &str = "computercraft:monitor";

/// The two monitor blocks, by id.
pub const MONITORS: [&str; 2] = [
    "computercraft:monitor_normal",
    "computercraft:monitor_advanced",
];

/// The same two, by registrar path.
pub const PATHS: [&str; 2] = ["monitor_normal", "monitor_advanced"];

/// The methods the artefact lists, in the order `rom/help/monitors.txt` gives them, with
/// `setTextScale` (accepted by `rom/programs/monitor.lua`) appended.
pub const METHODS: [&str; 17] = [
    "write",
    "blit",
    "clear",
    "clearLine",
    "getCursorPos",
    "setCursorPos",
    "setCursorBlink",
    "isColor",
    "setTextColor",
    "setBackgroundColor",
    "getTextColor",
    "getBackgroundColor",
    "getSize",
    "scroll",
    "setPaletteColor",
    "getPaletteColor",
    "setTextScale",
];

/// Whether `block` (a block id) is one of this port's monitors.
#[must_use]
pub fn is_monitor(block: &str) -> bool {
    MONITORS.contains(&block)
}

/// The registrar path of `block`, when it is one of this port's monitors.
#[must_use]
pub fn path(block: &str) -> Option<&'static str> {
    MONITORS
        .iter()
        .position(|member| *member == block)
        .map(|index| PATHS[index])
}

/// The answer a monitor block gives through `computercraft:peripheral`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Monitor {
    /// Whether this is the advanced (colour) monitor: only it answers `isColor` true upstream.
    pub advanced: bool,
}

impl Monitor {
    /// A normal (`false`) or advanced (`true`) monitor's answer.
    #[must_use]
    pub fn new(advanced: bool) -> Self {
        Self { advanced }
    }

    /// Both variants answer the same type; `rom/help/monitors.txt` does not distinguish them.
    #[must_use]
    pub fn peripheral_type(&self) -> String {
        MONITOR_TYPE.to_owned()
    }

    /// The artefact's method list, as Lua strings.
    #[must_use]
    pub fn methods(&self) -> Vec<String> {
        METHODS.iter().map(|name| (*name).to_owned()).collect()
    }

    /// The stateless handler's answers (slice 35): the read-only handler
    /// built per lookup keeps no terminal, so it answers only the
    /// advanced flag (`isColor`/`isColour`) and refuses the colour/blink
    /// kin by slice 34's symbols. The stateful term methods — `write`,
    /// `clear`, the cursor pair, `getSize`, `scroll` and the text-scale
    /// pair — answer `None` here: the glue's `Lookup` routes
    /// monitor-typed neighbours to [`MonitorState::apply`], which owns
    /// the per-monitor terminal. Slice 4's stateless `getSize` string
    /// and constant scale are superseded by that state machine.
    #[must_use]
    pub fn answer(
        &self,
        method: &str,
        _arguments: &[LuaValue],
    ) -> Option<Result<LuaValue, String>> {
        match method {
            "isColor" | "isColour" => Some(Ok(LuaValue::Bool(self.advanced))),
            _ if COLOUR_BLOCKED.contains(&method) => {
                Some(Err(blocked_error(method, COLOUR_SYMBOL)))
            }
            _ if BLINK_BLOCKED.contains(&method) => Some(Err(blocked_error(method, BLINK_SYMBOL))),
            _ => None,
        }
    }
}

/// The saved-compound keys a monitor's terminal rides under (slice 35):
/// the rows, the cursor pair, and the text scale in halves.
pub const BUFFER_KEY: &str = "MonitorBuffer";
pub const CURSOR_X_KEY: &str = "MonitorCursorX";
pub const CURSOR_Y_KEY: &str = "MonitorCursorY";
pub const SCALE_KEY: &str = "MonitorScale";

/// The text scale a fresh monitor holds, in halves: upstream's
/// `ServerMonitor` default `2`, i.e. scale 1.0 (`getTextScale` answers
/// `halves / 2.0`).
pub const DEFAULT_SCALE_HALVES: i32 = 2;

/// A monitor's terminal state (slice 35): the owned 16x10 terminal the
/// `peripheral.call` term methods run over, the block's advanced flag,
/// and the text scale in halves. Upstream's state lives in the
/// `ServerMonitor` the block entity builds; here the glue keeps one per
/// monitor block position and commits it to that block's saved compound.
#[derive(Debug, Clone, PartialEq)]
pub struct MonitorState {
    terminal: Terminal,
    advanced: bool,
    scale_half: i32,
}

impl MonitorState {
    /// A fresh monitor's state: blank rows, cursor (1, 1), scale 1.0.
    #[must_use]
    pub fn new(advanced: bool) -> Self {
        Self {
            terminal: Terminal::new(TERM_WIDTH, TERM_LINES),
            advanced,
            scale_half: DEFAULT_SCALE_HALVES,
        }
    }

    /// Whether this state belongs to the advanced (colour) monitor.
    #[must_use]
    pub fn advanced(&self) -> bool {
        self.advanced
    }

    /// The rows the screen readout shows.
    #[must_use]
    pub fn lines(&self) -> &[String] {
        self.terminal.lines()
    }

    /// The cursor the term methods read back, 1-based and unclamped.
    #[must_use]
    pub fn cursor_pos(&self) -> (i64, i64) {
        self.terminal.cursor_pos()
    }

    /// The stored text scale as `getTextScale` answers it (`halves / 2`).
    #[must_use]
    pub fn scale(&self) -> f64 {
        f64::from(self.scale_half) / 2.0
    }

    /// One `peripheral.call` method over this monitor's terminal:
    /// `Some(Ok(values))` for the minted term surface (multi-value
    /// reads answer every value), `Some(Err(…))` for a refusal the
    /// program sees (blocked kin, bad arguments, an out-of-range
    /// scale), `None` for a method this state machine does not own.
    pub fn apply(
        &mut self,
        method: &str,
        arguments: &[LuaValue],
    ) -> Option<Result<Vec<LuaValue>, String>> {
        Some(match method {
            "write" => self.write(arguments),
            "clear" => {
                self.terminal.clear();
                Ok(vec![LuaValue::Nil])
            }
            "clearLine" => {
                self.terminal.clear_line();
                Ok(vec![LuaValue::Nil])
            }
            "setCursorPos" => match (
                integer_argument(method, arguments, 0),
                integer_argument(method, arguments, 1),
            ) {
                (Ok(x), Ok(y)) => {
                    self.terminal.set_cursor_pos(x, y);
                    Ok(vec![LuaValue::Nil])
                }
                (Err(error), _) | (_, Err(error)) => Err(error),
            },
            "getCursorPos" => {
                let (x, y) = self.terminal.cursor_pos();
                Ok(vec![
                    LuaValue::Number(number(x)),
                    LuaValue::Number(number(y)),
                ])
            }
            "getSize" => {
                let (width, height) = self.terminal.size();
                Ok(vec![
                    LuaValue::Number(number(width as i64)),
                    LuaValue::Number(number(height as i64)),
                ])
            }
            "scroll" => match integer_argument(method, arguments, 0) {
                Ok(count) => {
                    self.terminal.scroll(count);
                    Ok(vec![LuaValue::Nil])
                }
                Err(error) => Err(error),
            },
            "isColor" | "isColour" => Ok(vec![LuaValue::Bool(self.advanced)]),
            "getTextScale" => Ok(vec![LuaValue::Number(self.scale())]),
            "setTextScale" => self.set_text_scale(arguments),
            _ if COLOUR_BLOCKED.contains(&method) => Err(blocked_error(method, COLOUR_SYMBOL)),
            _ if BLINK_BLOCKED.contains(&method) => Err(blocked_error(method, BLINK_SYMBOL)),
            _ => return None,
        })
    }

    fn write(&mut self, arguments: &[LuaValue]) -> Result<Vec<LuaValue>, String> {
        // The artefact's `Coerced<String>` takes a number's formatted
        // text as well as a string (slice 34's `term.write` rule).
        let text = match arguments.first() {
            Some(LuaValue::Str(text)) => text.clone(),
            Some(LuaValue::Number(value)) => crate::runtime::format_number(*value),
            Some(other) => {
                return Err(format!(
                    "bad argument #1 to 'write' (string expected, got {})",
                    other.type_name()
                ));
            }
            None => {
                return Err("bad argument #1 to 'write' (string expected, got no value)".to_owned());
            }
        };
        self.terminal.term_write(&text);
        Ok(vec![LuaValue::Nil])
    }

    fn set_text_scale(&mut self, arguments: &[LuaValue]) -> Result<Vec<LuaValue>, String> {
        let value = match arguments.first() {
            Some(LuaValue::Number(value)) => *value,
            Some(other) => {
                return Err(format!(
                    "bad argument #1 to 'setTextScale' (number expected, got {})",
                    other.type_name()
                ));
            }
            None => {
                return Err(
                    "bad argument #1 to 'setTextScale' (number expected, got no value)".to_owned(),
                );
            }
        };
        // Upstream's measured rule: `checkFinite`, double, truncate to
        // halves, refuse outside 1..=10 halves. A stored scale only
        // changes the glyph size upstream, which also resizes and clears
        // the terminal; this port's fixed one-block size does not
        // resize (recorded deviation in the slice-35 probe).
        if !value.is_finite() {
            return Err(SCALE_RANGE_ERROR.to_owned());
        }
        #[allow(clippy::cast_possible_truncation)]
        let halves = (value * 2.0) as i32;
        if !(1..=10).contains(&halves) {
            return Err(SCALE_RANGE_ERROR.to_owned());
        }
        self.scale_half = halves;
        Ok(vec![LuaValue::Nil])
    }
}

/// The colour kin slice 34 blocked, in both artefact spellings plus
/// `blit` (upstream writes its three buffers inseparably).
pub const COLOUR_BLOCKED: [&str; 13] = [
    "setTextColor",
    "setTextColour",
    "getTextColor",
    "getTextColour",
    "setBackgroundColor",
    "setBackgroundColour",
    "getBackgroundColor",
    "getBackgroundColour",
    "setPaletteColor",
    "setPaletteColour",
    "getPaletteColor",
    "getPaletteColour",
    "blit",
];

/// The cursor-blink kin slice 34 blocked.
pub const BLINK_BLOCKED: [&str; 2] = ["setCursorBlink", "getCursorBlink"];

const COLOUR_SYMBOL: &str = "term-colour-screen";
const BLINK_SYMBOL: &str = "term-cursor-blink";
const SCALE_RANGE_ERROR: &str = "Expected number in range 0.5-5";

fn blocked_error(method: &str, symbol: &str) -> String {
    format!("monitor.{method} is blocked({symbol})")
}

fn number(value: i64) -> f64 {
    #[allow(clippy::cast_precision_loss)]
    let out = value as f64;
    out
}

/// A whole-number argument truncated toward zero, in the shared
/// bad-argument wording the modem's channel argument uses.
fn integer_argument(method: &str, arguments: &[LuaValue], index: usize) -> Result<i64, String> {
    match arguments.get(index) {
        Some(LuaValue::Number(value)) if value.is_finite() =>
        {
            #[allow(clippy::cast_possible_truncation)]
            Ok(*value as i64)
        }
        Some(other) => Err(format!(
            "bad argument #{} to '{method}' (number expected, got {})",
            index + 1,
            other.type_name()
        )),
        None => Err(format!(
            "bad argument #{} to '{method}' (number expected, got no value)",
            index + 1
        )),
    }
}

/// The monitor state `nbt` holds for an `advanced` block, or a fresh
/// state when it holds none (a placed monitor, an older save).
#[must_use]
pub fn state_in(nbt: &mod_api::Compound, advanced: bool) -> MonitorState {
    let lines = match nbt.get(&BUFFER_KEY.into()) {
        Some(mod_api::Tag::List(entries)) => entries
            .iter()
            .filter_map(|entry| match entry {
                mod_api::Tag::String(text) => Some(text.to_string_lossy()),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    let int = |key: &str| match nbt.get(&key.into()) {
        Some(mod_api::Tag::Int(value)) => i64::from(*value),
        _ => 0,
    };
    let scale_half = match nbt.get(&SCALE_KEY.into()) {
        Some(mod_api::Tag::Int(value)) if (1..=10).contains(value) => *value,
        _ => DEFAULT_SCALE_HALVES,
    };
    MonitorState {
        terminal: Terminal::restored(
            TERM_WIDTH,
            TERM_LINES,
            lines,
            match nbt.get(&CURSOR_X_KEY.into()) {
                Some(mod_api::Tag::Int(_)) => int(CURSOR_X_KEY),
                _ => 1,
            },
            match nbt.get(&CURSOR_Y_KEY.into()) {
                Some(mod_api::Tag::Int(_)) => int(CURSOR_Y_KEY),
                _ => 1,
            },
        ),
        advanced,
        scale_half,
    }
}

/// Writes `state` into `nbt` under the `Monitor*` keys.
pub fn write_state(nbt: &mut mod_api::Compound, state: &MonitorState) {
    nbt.insert(
        BUFFER_KEY.into(),
        mod_api::Tag::List(
            state
                .lines()
                .iter()
                .map(|line| mod_api::Tag::String(line.as_str().into()))
                .collect(),
        ),
    );
    let (x, y) = state.cursor_pos();
    nbt.insert(
        CURSOR_X_KEY.into(),
        mod_api::Tag::Int(i32::try_from(x).unwrap_or(i32::MAX)),
    );
    nbt.insert(
        CURSOR_Y_KEY.into(),
        mod_api::Tag::Int(i32::try_from(y).unwrap_or(i32::MAX)),
    );
    nbt.insert(SCALE_KEY.into(), mod_api::Tag::Int(state.scale_half));
}

/// The exact lines the one-block terminal shows when a program prints the monitor type.
#[must_use]
pub fn wrapped_type() -> Vec<String> {
    let mut terminal = Terminal::new(TERM_WIDTH, TERM_LINES);
    terminal.write_line(MONITOR_TYPE);
    terminal.lines().to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_upstream_monitors_are_members_and_a_vanilla_block_is_not() {
        for block in MONITORS {
            assert!(is_monitor(block), "{block}");
        }
        assert_eq!(MONITORS.len(), 2, "the jar ships two monitor blocks");
        for block in [
            "computercraft:computer_normal",
            "computercraft:peripheral_harness",
            "minecraft:stone",
            "",
        ] {
            assert!(!is_monitor(block), "{block}");
        }
    }

    #[test]
    fn the_two_spellings_line_up() {
        for (index, path_name) in PATHS.iter().enumerate() {
            assert_eq!(MONITORS[index], format!("computercraft:{path_name}"));
            assert_eq!(path(MONITORS[index]), Some(*path_name));
        }
        assert_eq!(path("minecraft:stone"), None);
    }

    #[test]
    fn both_monitors_answer_the_same_type() {
        // The artefact's `monitor` program and help both use one type for both variants.
        for advanced in [false, true] {
            assert_eq!(Monitor::new(advanced).peripheral_type(), MONITOR_TYPE);
        }
        assert_eq!(MONITOR_TYPE, "computercraft:monitor");
    }

    #[test]
    fn the_type_wraps_at_the_one_block_terminals_width() {
        // The assertion the in-game leg reads through `/computercraft screen`: 21 characters split
        // at column 16, exactly as the port's Terminal wraps every printed line.
        assert_eq!(wrapped_type(), ["computercraft:mo", "nitor"]);
    }

    #[test]
    fn the_method_list_is_the_artefacts() {
        assert_eq!(
            Monitor::new(false).methods(),
            [
                "write",
                "blit",
                "clear",
                "clearLine",
                "getCursorPos",
                "setCursorPos",
                "setCursorBlink",
                "isColor",
                "setTextColor",
                "setBackgroundColor",
                "getTextColor",
                "getBackgroundColor",
                "getSize",
                "scroll",
                "setPaletteColor",
                "getPaletteColor",
                "setTextScale",
            ]
        );
    }

    #[test]
    fn the_stateless_handler_answers_is_color_and_blocks_colour_and_blink() {
        // Slice 35: the handler built per lookup stays stateless. It still
        // answers the advanced flag, and the colour/blink kin refuse by
        // slice 34's symbols; the stateful term methods are the state
        // machine's (`Lookup` routes monitor-typed neighbours there), so
        // the handler no longer owns them.
        let normal = Monitor::new(false);
        let advanced = Monitor::new(true);
        assert_eq!(
            normal.answer("isColor", &[]),
            Some(Ok(LuaValue::Bool(false)))
        );
        assert_eq!(
            advanced.answer("isColor", &[]),
            Some(Ok(LuaValue::Bool(true)))
        );
        assert_eq!(
            advanced.answer("isColour", &[]),
            Some(Ok(LuaValue::Bool(true)))
        );
        assert_eq!(
            normal.answer("setTextColor", &[LuaValue::Number(1.0)]),
            Some(Err(
                "monitor.setTextColor is blocked(term-colour-screen)".to_owned()
            ))
        );
        assert_eq!(
            normal.answer("getCursorBlink", &[]),
            Some(Err(
                "monitor.getCursorBlink is blocked(term-cursor-blink)".to_owned()
            ))
        );
        for method in [
            "write",
            "clear",
            "clearLine",
            "getCursorPos",
            "setCursorPos",
            "getSize",
            "scroll",
            "getTextScale",
            "setTextScale",
        ] {
            assert_eq!(normal.answer(method, &[]), None, "{method}");
        }
        assert_eq!(normal.answer("explode", &[]), None);
    }

    #[test]
    fn clear_cursor_write_is_the_first_element() {
        let mut state = MonitorState::new(false);
        assert_eq!(state.apply("clear", &[]), Some(Ok(vec![LuaValue::Nil])));
        assert_eq!(
            state.apply(
                "setCursorPos",
                &[LuaValue::Number(1.0), LuaValue::Number(1.0)]
            ),
            Some(Ok(vec![LuaValue::Nil]))
        );
        assert_eq!(
            state.apply("write", &[LuaValue::Str("hi".to_owned())]),
            Some(Ok(vec![LuaValue::Nil]))
        );
        assert_eq!(
            state.apply("getCursorPos", &[]),
            Some(Ok(vec![LuaValue::Number(3.0), LuaValue::Number(1.0)]))
        );
        assert_eq!(state.lines(), ["hi"]);
        assert_eq!(state.cursor_pos(), (3, 1));
    }

    #[test]
    fn write_overwrites_at_the_cursor_clips_and_coerces_numbers() {
        let mut state = MonitorState::new(false);
        assert_eq!(
            state.apply("write", &[LuaValue::Str("hello".to_owned())]),
            Some(Ok(vec![LuaValue::Nil]))
        );
        state.apply(
            "setCursorPos",
            &[LuaValue::Number(2.0), LuaValue::Number(1.0)],
        );
        state.apply("write", &[LuaValue::Str("a".to_owned())]);
        assert_eq!(state.lines(), ["hallo"]);
        assert_eq!(state.cursor_pos(), (3, 1));
        // A number writes its formatted text, like upstream's Coerced<String>.
        state.apply("clear", &[]);
        state.apply(
            "setCursorPos",
            &[LuaValue::Number(1.0), LuaValue::Number(1.0)],
        );
        state.apply("write", &[LuaValue::Number(42.0)]);
        assert_eq!(state.lines(), ["42"]);
        // Off the right edge nothing lands but the cursor still advances.
        let mut narrow = MonitorState::new(false);
        narrow.apply(
            "setCursorPos",
            &[LuaValue::Number(15.0), LuaValue::Number(1.0)],
        );
        narrow.apply("write", &[LuaValue::Str("abcd".to_owned())]);
        assert_eq!(narrow.lines(), ["              ab"]);
        assert_eq!(narrow.cursor_pos(), (19, 1));
    }

    #[test]
    fn clear_line_and_scroll_match_the_term_algorithms() {
        let mut state = MonitorState::new(false);
        for (row, text) in [(1.0, "one"), (2.0, "two"), (3.0, "six")] {
            state.apply(
                "setCursorPos",
                &[LuaValue::Number(1.0), LuaValue::Number(row)],
            );
            state.apply("write", &[LuaValue::Str(text.to_owned())]);
        }
        state.apply("scroll", &[LuaValue::Number(1.0)]);
        state.apply(
            "setCursorPos",
            &[LuaValue::Number(1.0), LuaValue::Number(2.0)],
        );
        state.apply("clearLine", &[]);
        state.apply("write", &[LuaValue::Str("x".to_owned())]);
        assert_eq!(state.lines(), ["two", "x"]);
        assert_eq!(
            state.apply("getSize", &[]),
            Some(Ok(vec![LuaValue::Number(16.0), LuaValue::Number(10.0)]))
        );
    }

    #[test]
    fn is_color_follows_the_block_and_each_monitor_is_isolated() {
        let mut normal = MonitorState::new(false);
        let mut advanced = MonitorState::new(true);
        assert_eq!(
            normal.apply("isColor", &[]),
            Some(Ok(vec![LuaValue::Bool(false)]))
        );
        assert_eq!(
            advanced.apply("isColour", &[]),
            Some(Ok(vec![LuaValue::Bool(true)]))
        );
        normal.apply("write", &[LuaValue::Str("hi".to_owned())]);
        assert_eq!(advanced.cursor_pos(), (1, 1));
        assert!(advanced.lines().is_empty());
    }

    #[test]
    fn text_scale_quantises_to_halves_and_refuses_out_of_range() {
        let mut state = MonitorState::new(true);
        assert_eq!(
            state.apply("getTextScale", &[]),
            Some(Ok(vec![LuaValue::Number(1.0)]))
        );
        assert_eq!(
            state.apply("setTextScale", &[LuaValue::Number(2.3)]),
            Some(Ok(vec![LuaValue::Nil]))
        );
        assert_eq!(state.scale(), 2.0);
        assert_eq!(
            state.apply("getTextScale", &[]),
            Some(Ok(vec![LuaValue::Number(2.0)]))
        );
        assert_eq!(
            state.apply("setTextScale", &[LuaValue::Number(0.5)]),
            Some(Ok(vec![LuaValue::Nil]))
        );
        assert_eq!(state.scale(), 0.5);
        // The measured quantisation truncates after doubling, so 5.1
        // lands on 10 halves and reads back 5.0, as upstream does.
        assert_eq!(
            state.apply("setTextScale", &[LuaValue::Number(5.1)]),
            Some(Ok(vec![LuaValue::Nil]))
        );
        assert_eq!(state.scale(), 5.0);
        assert_eq!(
            state.apply("setTextScale", &[LuaValue::Number(0.5)]),
            Some(Ok(vec![LuaValue::Nil]))
        );
        for bad in [0.0, 0.4, 6.0, f64::INFINITY, f64::NAN] {
            assert_eq!(
                state.apply("setTextScale", &[LuaValue::Number(bad)]),
                Some(Err("Expected number in range 0.5-5".to_owned())),
                "{bad}"
            );
        }
        assert_eq!(state.scale(), 0.5, "a refused scale changes nothing");
    }

    #[test]
    fn colour_and_blink_kin_are_blocked_by_slice_34_symbols() {
        let mut state = MonitorState::new(true);
        for method in [
            "setTextColor",
            "setTextColour",
            "getTextColor",
            "getTextColour",
            "setBackgroundColor",
            "setBackgroundColour",
            "getBackgroundColor",
            "getBackgroundColour",
            "setPaletteColor",
            "setPaletteColour",
            "getPaletteColor",
            "getPaletteColour",
            "blit",
        ] {
            assert_eq!(
                state.apply(method, &[]),
                Some(Err(format!(
                    "monitor.{method} is blocked(term-colour-screen)"
                ))),
                "{method}"
            );
        }
        for method in ["setCursorBlink", "getCursorBlink"] {
            assert_eq!(
                state.apply(method, &[]),
                Some(Err(format!(
                    "monitor.{method} is blocked(term-cursor-blink)"
                ))),
                "{method}"
            );
        }
        assert_eq!(state.apply("explode", &[]), None);
    }

    #[test]
    fn bad_arguments_use_the_shared_wordings() {
        let mut state = MonitorState::new(false);
        assert_eq!(
            state.apply("write", &[]),
            Some(Err(
                "bad argument #1 to 'write' (string expected, got no value)".to_owned()
            ))
        );
        assert_eq!(
            state.apply("write", &[LuaValue::array(vec![])]),
            Some(Err(
                "bad argument #1 to 'write' (string expected, got table)".to_owned()
            ))
        );
        assert_eq!(
            state.apply("setCursorPos", &[LuaValue::Number(1.0)]),
            Some(Err(
                "bad argument #2 to 'setCursorPos' (number expected, got no value)".to_owned()
            ))
        );
        assert_eq!(
            state.apply("scroll", &[LuaValue::Str("1".to_owned())]),
            Some(Err(
                "bad argument #1 to 'scroll' (number expected, got string)".to_owned()
            ))
        );
        assert_eq!(
            state.apply("setTextScale", &[LuaValue::Str("2".to_owned())]),
            Some(Err(
                "bad argument #1 to 'setTextScale' (number expected, got string)".to_owned()
            ))
        );
    }

    #[test]
    fn the_state_round_trips_through_the_saved_compound() {
        let mut state = MonitorState::new(true);
        state.apply("write", &[LuaValue::Str("hi".to_owned())]);
        state.apply("setTextScale", &[LuaValue::Number(2.0)]);
        let mut nbt = mod_api::Compound::new();
        write_state(&mut nbt, &state);
        let back = state_in(&nbt, true);
        assert_eq!(back, state);
        assert_eq!(back.lines(), ["hi"]);
        assert_eq!(back.cursor_pos(), (3, 1));
        assert_eq!(back.scale(), 2.0);
        // Nothing saved reads back as a fresh state.
        assert_eq!(
            state_in(&mod_api::Compound::new(), false),
            MonitorState::new(false)
        );
    }
}
