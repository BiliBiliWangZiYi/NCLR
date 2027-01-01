//! The disk-drive family: the upstream block that *answers* `computercraft:peripheral`.
//!
//! Pure: no host, no world. [`Drive`] is the answering peripheral; `lib.rs` implements the pinned
//! [`Peripheral`](crate::peripheral::Peripheral) trait over it and registers `disk_drive`.
//! Everything here is read from the artefact's own shipped data (`rom/help/drives.txt`,
//! `rom/help/disk.txt`, the blockstate and the recipes) — see `FINDINGS.md`.
//!
//! Upstream's Lua checks `peripheral.getType(side) == "drive"`. This port namespaces every type it
//! answers (the probe answers `computercraft:harness`), so the drive answers `computercraft:drive`;
//! the one-block terminal's 16-column wrap is unchanged. The jar's `state` property
//! (`empty`/`full`/`invalid`) is the disk-present signal: the glue builds a [`Drive`] whose
//! `present` flag is `state=full`, so `isDiskPresent` reads the block the computer actually sees.

use crate::runtime::{LuaValue, TERM_LINES, TERM_WIDTH, Terminal};

/// The type name the drive answers (`rom/help/drives.txt`: `peripheral.getType()` returns `drive`).
pub const DRIVE_TYPE: &str = "computercraft:drive";

/// The upstream block, by id.
pub const DRIVE_BLOCK: &str = "computercraft:disk_drive";

/// The same block, by registrar path.
pub const PATH: &str = "disk_drive";

/// The methods the artefact lists, in the order `rom/help/drives.txt` gives them.
pub const METHODS: [&str; 11] = [
    "isDiskPresent",
    "getDiskLabel",
    "setDiskLabel",
    "hasData",
    "getMountPath",
    "hasAudio",
    "getAudioTitle",
    "playAudio",
    "stopAudio",
    "ejectDisk",
    "getDiskID",
];

/// Whether `block` (a block id) is this port's disk drive.
#[must_use]
pub fn is_drive(block: &str) -> bool {
    block == DRIVE_BLOCK
}

/// The registrar path of `block`, when it is this port's disk drive.
#[must_use]
pub fn path(block: &str) -> Option<&'static str> {
    (block == DRIVE_BLOCK).then_some(PATH)
}

/// The answer a disk-drive block gives through `computercraft:peripheral`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Drive {
    /// Whether a floppy is in the drive: the jar's `state=full`, read from the block state by the
    /// capability provider in `lib.rs`.
    pub present: bool,
}

impl Drive {
    /// A disk drive with (`true`) or without (`false`) a floppy inserted.
    #[must_use]
    pub fn new(present: bool) -> Self {
        Self { present }
    }

    /// The one type the artefact documents for a drive.
    #[must_use]
    pub fn peripheral_type(&self) -> String {
        DRIVE_TYPE.to_owned()
    }

    /// The artefact's method list, as Lua strings.
    #[must_use]
    pub fn methods(&self) -> Vec<String> {
        METHODS.iter().map(|name| (*name).to_owned()).collect()
    }

    /// The methods answerable without the disk-media surface. The three the brief names
    /// (`isDiskPresent`, `getDiskLabel`, `ejectDisk`) answer concretely; the media methods name the
    /// Lua/filesystem surface they need, as the monitor's terminal-writing methods do.
    #[must_use]
    pub fn answer(
        &self,
        method: &str,
        _arguments: &[LuaValue],
    ) -> Option<Result<LuaValue, String>> {
        match method {
            "isDiskPresent" => Some(Ok(LuaValue::Bool(self.present))),
            // A blank disk has no label, and the drive keeps no label component in this slice.
            "getDiskLabel" => Some(Ok(LuaValue::Nil)),
            // The glue resets the jar's `state` property to `empty` (the physical eject); no value
            // is returned upstream either.
            "ejectDisk" => Some(Ok(LuaValue::Nil)),
            // The disk's media/label/audio state and the fs/audio APIs are not part of this slice.
            "setDiskLabel" | "hasData" | "getMountPath" | "hasAudio" | "getAudioTitle"
            | "playAudio" | "stopAudio" | "getDiskID" => Some(Err(format!(
                "drive method {method} needs the disk media surface"
            ))),
            _ => None,
        }
    }
}

/// The exact lines the one-block terminal shows when a program prints the drive type.
#[must_use]
pub fn wrapped_type() -> Vec<String> {
    let mut terminal = Terminal::new(TERM_WIDTH, TERM_LINES);
    terminal.write_line(DRIVE_TYPE);
    terminal.lines().to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_disk_drive_is_a_member_and_a_vanilla_block_is_not() {
        assert!(is_drive(DRIVE_BLOCK));
        assert_eq!(DRIVE_BLOCK, "computercraft:disk_drive");
        for block in [
            "computercraft:computer_normal",
            "computercraft:monitor_normal",
            "computercraft:peripheral_harness",
            "minecraft:stone",
            "",
        ] {
            assert!(!is_drive(block), "{block}");
        }
    }

    #[test]
    fn the_jar_type_and_path_line_up() {
        assert_eq!(DRIVE_TYPE, "computercraft:drive");
        assert_eq!(DRIVE_BLOCK, format!("computercraft:{PATH}"));
        assert_eq!(path(DRIVE_BLOCK), Some(PATH));
        assert_eq!(path("minecraft:stone"), None);
    }

    #[test]
    fn the_drive_answers_the_jar_type() {
        assert_eq!(Drive::new(false).peripheral_type(), DRIVE_TYPE);
        assert_eq!(Drive::new(true).peripheral_type(), DRIVE_TYPE);
    }

    #[test]
    fn the_type_wraps_at_the_one_block_terminals_width() {
        // 19 characters split at column 16: this is the exact parsed assertion the in-game leg
        // reads through `/computercraft screen`, not a substring.
        assert_eq!(wrapped_type(), ["computercraft:dr", "ive"]);
    }

    #[test]
    fn the_method_list_is_the_artefacts() {
        assert_eq!(
            Drive::new(false).methods(),
            [
                "isDiskPresent",
                "getDiskLabel",
                "setDiskLabel",
                "hasData",
                "getMountPath",
                "hasAudio",
                "getAudioTitle",
                "playAudio",
                "stopAudio",
                "ejectDisk",
                "getDiskID",
            ]
        );
    }

    #[test]
    fn the_presence_methods_answer_and_the_media_methods_name_their_gap() {
        let empty = Drive::new(false);
        let full = Drive::new(true);
        assert_eq!(
            empty.answer("isDiskPresent", &[]),
            Some(Ok(LuaValue::Bool(false)))
        );
        assert_eq!(
            full.answer("isDiskPresent", &[]),
            Some(Ok(LuaValue::Bool(true)))
        );
        assert_eq!(full.answer("getDiskLabel", &[]), Some(Ok(LuaValue::Nil)));
        assert_eq!(full.answer("ejectDisk", &[]), Some(Ok(LuaValue::Nil)));
        // The disk's media/label/audio state and the fs/audio APIs are not part of this slice.
        for method in [
            "setDiskLabel",
            "hasData",
            "getMountPath",
            "hasAudio",
            "getAudioTitle",
            "playAudio",
            "stopAudio",
            "getDiskID",
        ] {
            assert!(matches!(full.answer(method, &[]), Some(Err(_))), "{method}");
        }
        assert_eq!(full.answer("explode", &[]), None);
    }
}
