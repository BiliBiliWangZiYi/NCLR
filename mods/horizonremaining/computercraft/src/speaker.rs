//! The speaker family: the upstream block that *answers* `computercraft:peripheral`.
//!
//! Pure: no host, no world. [`Speaker`] is the answering peripheral; `lib.rs` implements the pinned
//! [`Peripheral`](crate::peripheral::Peripheral) trait over it and registers `speaker`. Everything
//! here is read from the artefact's own shipped data (`rom/help/speakers.txt`, the blockstate and
//! the recipe) and its `SpeakerPeripheral` class — see `FINDINGS.md` §7.
//!
//! The artefact's `SpeakerPeripheral.class` exposes exactly five public Lua methods: `getType`,
//! `playNote`, `playSound`, `playAudio` and `stop`. `getType` is the wrapper's built-in, answered by
//! [`Speaker::peripheral_type`]; the other four produce sound and need the audio/media/event
//! surface recorded as `blocked(lua-disk-media)`. There is **no** `getVolume`/`setVolume` in the
//! artefact: volume is an internal default to `playNote`/`playSound` (`dconst_1`, clamped by
//! `clampVolume`), not a Lua method. This slice therefore answers only the type and refuses every
//! method call — carrying a volume surface, even with artefact-derived defaults, would break the
//! campaign's artefact-wins ruling (`notes.md` §"Slice 7").

use crate::runtime::{LuaValue, TERM_LINES, TERM_WIDTH, Terminal};

/// The type name the speaker answers (`rom/help/speakers.txt`: getType returns `speaker`).
pub const SPEAKER_TYPE: &str = "computercraft:speaker";

/// The upstream block, by id.
pub const SPEAKER_BLOCK: &str = "computercraft:speaker";

/// The same block, by registrar path.
pub const PATH: &str = "speaker";

/// Whether `block` (a block id) is this port's speaker.
#[must_use]
pub fn is_speaker(block: &str) -> bool {
    block == SPEAKER_BLOCK
}

/// The registrar path of `block`, when it is this port's speaker.
#[must_use]
pub fn path(block: &str) -> Option<&'static str> {
    (block == SPEAKER_BLOCK).then_some(PATH)
}

/// The speaker block, as a peripheral handler.
///
/// The pin hands a capability's handler out read-only and builds one per lookup. This handler keeps
/// no state: the only answer it gives is its type, and no method is answerable until the artefact's
/// sound methods have an audio/media surface.
#[derive(Debug, Default)]
pub struct Speaker;

impl Speaker {
    /// A speaker handler.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// The one type the artefact documents for a speaker.
    #[must_use]
    pub fn peripheral_type(&self) -> String {
        SPEAKER_TYPE.to_owned()
    }

    /// No methods are answerable: the artefact's sound methods need the audio/media surface.
    #[must_use]
    pub fn methods(&self) -> Vec<String> {
        Vec::new()
    }

    /// The speaker refuses every method. `getType`/`getNames` are the wrapper's built-ins and never
    /// reach here; `playNote`/`playSound`/`playAudio`/`stop` are `blocked(lua-disk-media)`, and
    /// `getVolume`/`setVolume` are not artefact methods at all.
    #[must_use]
    pub fn answer(
        &self,
        _method: &str,
        _arguments: &[LuaValue],
    ) -> Option<Result<LuaValue, String>> {
        None
    }
}

/// The exact lines the one-block terminal shows when a program prints the speaker type.
#[must_use]
pub fn wrapped_type() -> Vec<String> {
    let mut terminal = Terminal::new(TERM_WIDTH, TERM_LINES);
    terminal.write_line(SPEAKER_TYPE);
    terminal.lines().to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_speaker_is_a_member_and_a_vanilla_block_is_not() {
        assert!(is_speaker(SPEAKER_BLOCK));
        assert_eq!(SPEAKER_BLOCK, "computercraft:speaker");
        for block in [
            "computercraft:computer_normal",
            "computercraft:monitor_normal",
            "computercraft:disk_drive",
            "computercraft:peripheral_harness",
            "minecraft:stone",
            "",
        ] {
            assert!(!is_speaker(block), "{block}");
        }
    }

    #[test]
    fn the_jar_type_and_path_line_up() {
        assert_eq!(SPEAKER_TYPE, "computercraft:speaker");
        assert_eq!(SPEAKER_BLOCK, format!("computercraft:{PATH}"));
        assert_eq!(path(SPEAKER_BLOCK), Some(PATH));
        assert_eq!(path("minecraft:stone"), None);
    }

    #[test]
    fn the_speaker_answers_the_jar_type() {
        assert_eq!(Speaker::new().peripheral_type(), SPEAKER_TYPE);
    }

    #[test]
    fn the_type_wraps_at_the_one_block_terminals_width() {
        // 21 characters split at column 16: the exact parsed assertion the in-game leg reads
        // through `/computercraft screen`, not a substring.
        assert_eq!(wrapped_type(), ["computercraft:sp", "eaker"]);
    }

    #[test]
    fn the_speaker_answers_only_its_type_and_refuses_every_method() {
        // The artefact's `SpeakerPeripheral.class` exposes getType, playNote, playSound, playAudio
        // and stop — there is no getVolume/setVolume at all. Only getType (a wrapper built-in) is
        // answerable at this pin; the four sound methods and the DFPWM events need the audio/media
        // surface recorded as blocked(lua-disk-media).
        let speaker = Speaker::new();
        assert_eq!(speaker.peripheral_type(), SPEAKER_TYPE);
        assert!(
            speaker.methods().is_empty(),
            "the artefact's speaker answers no methods at this pin"
        );
        for method in [
            "getVolume",
            "setVolume",
            "playSound",
            "playNote",
            "playAudio",
            "stop",
        ] {
            assert_eq!(
                speaker.answer(method, &[]),
                None,
                "{method} must be an unknown method, not an invented answer"
            );
        }
    }
}
