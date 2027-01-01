//! `/replaycinema`: the built-in Studio's `/studio` commands (record, replay, freecam, keyframe,
//! path) under the mod's own name, which the built-in Studio's doesn't take.

/// The command's name, its first word.
pub const NAME: &str = "replaycinema";

/// Every usage, for the chat box to colour, complete and list.
pub const USAGES: [&str; 19] = [
    "replaycinema",
    "replaycinema record start [name:word]",
    "replaycinema record stop",
    "replaycinema record status",
    "replaycinema replay open <recording:text>",
    "replaycinema replay pause",
    "replaycinema replay resume",
    "replaycinema replay speed <multiplier:number>",
    "replaycinema replay seek <ms:integer>",
    "replaycinema replay status",
    "replaycinema replay close",
    "replaycinema freecam on",
    "replaycinema freecam off",
    "replaycinema keyframe add",
    "replaycinema keyframe remove <index:integer>",
    "replaycinema keyframe clear",
    "replaycinema path lock",
    "replaycinema path unlock",
    "replaycinema export <height:integer>",
];

/// A `/replaycinema` command, read.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// Bare, or not one of the usages: the usage line.
    Usage,
    RecordStart(Option<String>),
    RecordStop,
    RecordStatus,
    Open(String),
    Pause,
    Resume,
    Speed(f64),
    Seek(u32),
    ReplayStatus,
    CloseReplay,
    Freecam(bool),
    AddKeyframe,
    /// Removes the keyframe at this index, counted from 0 as the built-in Studio's.
    RemoveKeyframe(usize),
    ClearKeyframes,
    /// Locks the camera to its path (true) or frees it.
    Path(bool),
    /// Exports a 16:9 video this many pixels high, at 60 frames a second.
    Export(u32),
}

/// Reads a command typed in chat, without its slash. None when it isn't `/replaycinema`.
pub fn parse(line: &str) -> Option<Command> {
    let line = line.trim();
    let mut words = line.split_whitespace();
    if words.next() != Some(NAME) {
        return None;
    }
    let words: Vec<&str> = words.collect();
    let command = match words.as_slice() {
        ["record", "start"] => Command::RecordStart(None),
        ["record", "start", name] => Command::RecordStart(Some((*name).to_owned())),
        ["record", "stop"] => Command::RecordStop,
        ["record", "status"] => Command::RecordStatus,
        ["replay", "open", _, ..] => {
            // The rest of the line, as typed: a recording's id is a file name.
            let rest = line.split_once("open").map_or("", |(_, rest)| rest.trim());
            Command::Open(rest.to_owned())
        }
        ["replay", "pause"] => Command::Pause,
        ["replay", "resume"] => Command::Resume,
        ["replay", "speed", value] => match value.parse::<f64>() {
            Ok(speed) => Command::Speed(speed),
            Err(_) => Command::Usage,
        },
        ["replay", "seek", value] => match value.parse::<u32>() {
            Ok(ms) => Command::Seek(ms),
            Err(_) => Command::Usage,
        },
        ["replay", "status"] => Command::ReplayStatus,
        ["replay", "close"] => Command::CloseReplay,
        ["freecam", "on"] => Command::Freecam(true),
        ["freecam", "off"] => Command::Freecam(false),
        ["keyframe", "add"] => Command::AddKeyframe,
        ["keyframe", "remove", value] => match value.parse::<usize>() {
            Ok(index) => Command::RemoveKeyframe(index),
            Err(_) => Command::Usage,
        },
        ["keyframe", "clear"] => Command::ClearKeyframes,
        ["path", "lock"] => Command::Path(true),
        ["path", "unlock"] => Command::Path(false),
        ["export", value] => match value.parse::<u32>() {
            Ok(height @ 120..=4320) => Command::Export(height & !1),
            _ => Command::Usage,
        },
        _ => Command::Usage,
    };
    Some(command)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_usages() {
        assert_eq!(parse("time set day"), None);
        assert_eq!(parse("replaycinema"), Some(Command::Usage));
        assert_eq!(parse("replaycinema fly"), Some(Command::Usage));
        assert_eq!(
            parse("replaycinema record start intro"),
            Some(Command::RecordStart(Some("intro".into())))
        );
        assert_eq!(
            parse("replaycinema replay open my clip 2"),
            Some(Command::Open("my clip 2".into()))
        );
        assert_eq!(
            parse("replaycinema replay speed 0.5"),
            Some(Command::Speed(0.5))
        );
        assert_eq!(parse("replaycinema replay seek -4"), Some(Command::Usage));
        assert_eq!(
            parse("replaycinema keyframe remove 2"),
            Some(Command::RemoveKeyframe(2))
        );
        assert_eq!(
            parse("replaycinema path unlock"),
            Some(Command::Path(false))
        );
    }
}
