//! The `/computercraft` command surface: what a player asked of a computer, and the one
//! line the screen readout answers.
//!
//! Pure: no host, no world. `lib.rs` reads the typed invocation the server's dispatcher
//! parsed and hands the pieces here; this module decides what they mean and formats the
//! readout the e2e parses.

/// What a player asked a computer to do, once the subcommand and its arguments are known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// `load <pos> <program>`: replace the stored program; it runs on the next tick.
    Load {
        /// The program source, as typed (a chat line cannot hold a newline: separate
        /// statements with `;`).
        program: String,
    },
    /// `run <pos>`: run the stored program again.
    Run,
    /// `run <pos> <program>`: run this program now, leaving it as the stored one (the firmware an
    /// operator types by hand, where `load` is the same thing a player asked for explicitly).
    RunProgram {
        /// The program source, as typed (a chat line cannot hold a newline: separate
        /// statements with `;`).
        program: String,
    },
    /// `screen <pos>`: report the terminal as one line of JSON.
    Screen,
    /// `power <pos> on|off`: switch the computer on or off.
    Power {
        /// Whether the computer is switched on.
        on: bool,
    },
    /// `modemopen <pos> <channel>`: open a modem channel on the computer's side modem.
    ModemOpen {
        /// The channel to open (65,536..=2,147,483,647).
        channel: i64,
    },
    /// `modemclose <pos> <channel>`: close one of the computer's modem channels.
    ModemClose {
        /// The channel to close.
        channel: i64,
    },
    /// `modemsend <pos> <side> <channel> <message>`: transmit a modem message from the computer.
    ModemSend {
        /// The side the sending modem stands on.
        side: String,
        /// The channel the message travels on.
        channel: i64,
        /// The message text.
        message: String,
    },
}

/// What one invocation of our command name asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asked {
    /// A recognised usage.
    Do(Action),
    /// Our command name, but the arguments do not form a usage: answer this hint.
    Refused(&'static str),
    /// A subcommand of ours that this slice does not implement.
    Unknown,
}

/// The usage line `/computercraft load` answers when its program is empty.
pub const LOAD_USAGE: &str = "Usage: /computercraft load <x> <y> <z> <program>";
/// The usage line `/computercraft power` answers for a switch that is neither on nor off.
pub const POWER_USAGE: &str = "Usage: /computercraft power <x> <y> <z> on|off";
/// The message a channel number outside 65,536..=2,147,483,647 gets: the artefact's own
/// `modem.open` refusal (`Invalid channel number`), not a usage line.
pub const INVALID_CHANNEL: &str = "Invalid channel number";
/// The usage line the two channel usages answer for a missing or non-numeric channel.
pub const MODEM_CHANNEL_USAGE: &str =
    "Usage: /computercraft modemopen|modemclose <x> <y> <z> <channel 65536…>";
/// The usage line `/computercraft modemsend` answers when a part is missing.
pub const MODEM_SEND_USAGE: &str =
    "Usage: /computercraft modemsend <x> <y> <z> <side> <channel 65536…> <message>";

/// The operator level every usage is registered at. The four commands act on a
/// computer by coordinates with no ownership or reach rule of their own (a
/// computer has no owner record and a console source has no position), so they
/// are gamemaster tools, as `/data` is: a player cannot power-cycle or read
/// another player's computer through them.
pub const OPERATOR_LEVEL: u8 = 2;

/// The usage lines and the level each is registered at: the four computer usages and, from
/// 0.2.11, the three modem-network usages. The modem usages act on one computer by coordinates
/// like the others (they are how the slice proves the transport in game); a program's own
/// `modem.*` calls reach only the computer it runs on.
#[must_use]
pub fn usages() -> [(&'static str, u8); 8] {
    [
        (
            "computercraft load <pos:block_pos> <program:text>",
            OPERATOR_LEVEL,
        ),
        ("computercraft run <pos:block_pos>", OPERATOR_LEVEL),
        (
            "computercraft run <pos:block_pos> <program:text>",
            OPERATOR_LEVEL,
        ),
        ("computercraft screen <pos:block_pos>", OPERATOR_LEVEL),
        (
            "computercraft power <pos:block_pos> <switch:word>",
            OPERATOR_LEVEL,
        ),
        (
            "computercraft modemopen <pos:block_pos> <channel:integer>",
            OPERATOR_LEVEL,
        ),
        (
            "computercraft modemclose <pos:block_pos> <channel:integer>",
            OPERATOR_LEVEL,
        ),
        (
            "computercraft modemsend <pos:block_pos> <side:word> <channel:integer> <message:text>",
            OPERATOR_LEVEL,
        ),
    ]
}

/// The subcommand and the arguments the dispatcher parsed, read as an [`Asked`].
///
/// `program` is the `load` usage's greedy `text` argument, `switch` the `power` usage's `word`,
/// and `channel`/`side`/`message` the modem usages'; each is `None` for the usages that do not
/// take it.
#[must_use]
pub fn asked(
    sub: &str,
    program: Option<&str>,
    switch: Option<&str>,
    channel: Option<&str>,
    side: Option<&str>,
    message: Option<&str>,
) -> Asked {
    match sub {
        "load" => match program.map(str::trim) {
            Some(source) if !source.is_empty() => Asked::Do(Action::Load {
                program: source.to_owned(),
            }),
            _ => Asked::Refused(LOAD_USAGE),
        },
        "run" => match program.map(str::trim) {
            Some(source) if !source.is_empty() => Asked::Do(Action::RunProgram {
                program: source.to_owned(),
            }),
            Some(_) | None => Asked::Do(Action::Run),
        },
        "screen" => Asked::Do(Action::Screen),
        "power" => match switch {
            Some("on") => Asked::Do(Action::Power { on: true }),
            Some("off") => Asked::Do(Action::Power { on: false }),
            _ => Asked::Refused(POWER_USAGE),
        },
        // A number outside the channels a modem may hold is the artefact's own refusal, which the
        // command answers in the modem's words; a missing or non-numeric one is its usage line.
        "modemopen" | "modemclose" => match channel {
            Some(text) if text.trim().parse::<i64>().is_ok() && parse_channel(text).is_none() => {
                Asked::Refused(INVALID_CHANNEL)
            }
            Some(text) => match parse_channel(text) {
                Some(channel) if sub == "modemopen" => Asked::Do(Action::ModemOpen { channel }),
                Some(channel) => Asked::Do(Action::ModemClose { channel }),
                None => Asked::Refused(MODEM_CHANNEL_USAGE),
            },
            None => Asked::Refused(MODEM_CHANNEL_USAGE),
        },
        "modemsend" => {
            let side = side.map(str::trim).filter(|side| !side.is_empty());
            let channel = channel.and_then(parse_channel);
            let message = message.map(str::trim).filter(|text| !text.is_empty());
            match (side, channel, message) {
                (Some(side), Some(channel), Some(message)) => Asked::Do(Action::ModemSend {
                    side: side.to_owned(),
                    channel,
                    message: message.to_owned(),
                }),
                _ => Asked::Refused(MODEM_SEND_USAGE),
            }
        }
        _ => Asked::Unknown,
    }
}

/// A modem channel as the artefact numbers them: a decimal integer inside
/// [`modem_net::FIRST_CHANNEL`](crate::modem_net::FIRST_CHANNEL)..=
/// [`modem_net::LAST_CHANNEL`](crate::modem_net::LAST_CHANNEL). A reserved, negative or
/// out-of-range number is `None`, as `modem.open` refuses it.
#[must_use]
pub fn parse_channel(text: &str) -> Option<i64> {
    let channel: i64 = text.trim().parse().ok()?;
    (crate::modem_net::FIRST_CHANNEL..=crate::modem_net::LAST_CHANNEL)
        .contains(&channel)
        .then_some(channel)
}

/// The modem method a [`Action::ModemOpen`]/[`Action::ModemClose`] asks, and the channel it
/// names, so the server command and the answering peripheral share one rule
/// ([`modem::Modem::apply`](crate::modem::Modem::apply)).
#[must_use]
pub fn channel_request(action: &Action) -> Option<(&'static str, f64, i32)> {
    match action {
        Action::ModemOpen { channel } => {
            Some(("open", *channel as f64, i32::try_from(*channel).ok()?))
        }
        Action::ModemClose { channel } => {
            Some(("close", *channel as f64, i32::try_from(*channel).ok()?))
        }
        _ => None,
    }
}

/// The one line `/computercraft screen <pos>` answers, and what the e2e parses with `jq`:
///
/// ```json
/// {"block":"computercraft:computer_normal","pos":[1,2,3],"powered":true,"running":true,"lines":["2"]}
/// ```
///
/// `block` is the block that was actually read: the family has three members, so a readout that
/// names one of them for all three would answer for a computer that is not there.
///
/// Written by hand rather than through a JSON crate: the port's only dependency is the
/// pinned API, so the escaping is ours and is tested.
#[must_use]
pub fn screen_json(
    block: &str,
    at: [i32; 3],
    powered: bool,
    running: bool,
    lines: &[String],
    id: Option<i64>,
) -> String {
    let mut out = String::from("{\"block\":\"");
    escape_into(&mut out, block);
    out.push_str("\",\"pos\":[");
    out.push_str(&at[0].to_string());
    out.push(',');
    out.push_str(&at[1].to_string());
    out.push(',');
    out.push_str(&at[2].to_string());
    out.push_str("],\"id\":");
    match id {
        Some(id) => out.push_str(&id.to_string()),
        None => out.push_str("null"),
    }
    out.push_str(",\"powered\":");
    out.push_str(if powered { "true" } else { "false" });
    out.push_str(",\"running\":");
    out.push_str(if running { "true" } else { "false" });
    out.push_str(",\"lines\":[");
    for (index, line) in lines.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push('"');
        escape_into(&mut out, line);
        out.push('"');
    }
    out.push_str("]}");
    out
}

/// Writes `text` as the inside of a JSON string: `"` and `\` escaped, control characters as
/// `\u00XX`, and everything else as itself (the terminal holds Lua's output, which is UTF-8).
fn escape_into(out: &mut String, text: &str) {
    use core::fmt::Write as _;
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            // Every other C0 control and DEL are not printable in JSON.
            character if (character as u32) < 0x20 || character == '\u{7f}' => {
                let _ = write!(out, "\\u{:04x}", character as u32);
            }
            character => out.push(character),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_takes_the_typed_program() {
        assert_eq!(
            asked("load", Some("print(\"hi\")"), None, None, None, None),
            Asked::Do(Action::Load {
                program: "print(\"hi\")".to_owned()
            })
        );
    }

    #[test]
    fn load_surrounding_spaces_are_trimmed_but_inner_text_is_kept() {
        assert_eq!(
            asked(
                "load",
                Some("  print(1); print(2)  "),
                None,
                None,
                None,
                None
            ),
            Asked::Do(Action::Load {
                program: "print(1); print(2)".to_owned()
            })
        );
    }

    #[test]
    fn load_with_no_program_is_refused_with_its_usage() {
        assert_eq!(
            asked("load", None, None, None, None, None),
            Asked::Refused(LOAD_USAGE)
        );
        assert_eq!(
            asked("load", Some("   "), None, None, None, None),
            Asked::Refused(LOAD_USAGE)
        );
    }

    #[test]
    fn run_and_screen_take_no_argument() {
        assert_eq!(
            asked("run", None, None, None, None, None),
            Asked::Do(Action::Run)
        );
        assert_eq!(
            asked("screen", None, None, None, None, None),
            Asked::Do(Action::Screen)
        );
    }

    #[test]
    fn run_takes_a_program_and_keeps_it() {
        // The operator spelling of "load and run": the program becomes the computer's stored one,
        // so `/computercraft run` without it runs the same source again.
        assert_eq!(
            asked(
                "run",
                Some("print(peripheral.getType('right'))"),
                None,
                None,
                None,
                None
            ),
            Asked::Do(Action::RunProgram {
                program: "print(peripheral.getType('right'))".to_owned()
            })
        );
        // Spaces around it are the chat line's, not the program's.
        assert_eq!(
            asked("run", Some("  print(1)  "), None, None, None, None),
            Asked::Do(Action::RunProgram {
                program: "print(1)".to_owned()
            })
        );
        // An empty one is the program-less usage, not a program that prints nothing.
        assert_eq!(
            asked("run", Some("   "), None, None, None, None),
            Asked::Do(Action::Run)
        );
    }

    #[test]
    fn power_reads_on_and_off() {
        assert_eq!(
            asked("power", None, Some("on"), None, None, None),
            Asked::Do(Action::Power { on: true })
        );
        assert_eq!(
            asked("power", None, Some("off"), None, None, None),
            Asked::Do(Action::Power { on: false })
        );
    }

    #[test]
    fn power_refuses_a_switch_that_is_neither_on_nor_off() {
        assert_eq!(
            asked("power", None, Some("sideways"), None, None, None),
            Asked::Refused(POWER_USAGE)
        );
        assert_eq!(
            asked("power", None, None, None, None, None),
            Asked::Refused(POWER_USAGE)
        );
    }

    #[test]
    fn a_subcommand_this_slice_does_not_have_is_unknown() {
        assert_eq!(
            asked("turtle", None, None, None, None, None),
            Asked::Unknown
        );
        assert_eq!(asked("", None, None, None, None, None), Asked::Unknown);
    }

    #[test]
    fn every_usage_acts_on_a_computer_by_coordinates_and_is_operator_only() {
        // A level-0 usage would let any player read, reprogram or power a computer
        // at any loaded position: there is no owner or reach check inside the
        // handlers, so the gate is the registration level.
        assert_eq!(OPERATOR_LEVEL, 2);
        let usages = usages();
        // Four computer usages and the three modem-network usages (0.2.11).
        assert_eq!(usages.len(), 8);
        for (usage, level) in usages {
            assert_eq!(level, OPERATOR_LEVEL, "{usage}");
            assert!(usage.starts_with("computercraft "), "{usage}");
        }
        // The two `run` spellings share their literal: one re-runs the stored program, one takes
        // a program. Both have to be registered or the program-taking spelling never parses.
        assert_eq!(
            usages
                .iter()
                .filter(|(usage, _)| usage.starts_with("computercraft run "))
                .count(),
            2
        );
    }

    #[test]
    fn the_readout_is_the_json_the_e2e_parses() {
        let lines = vec!["1+1".to_owned(), "2".to_owned()];
        assert_eq!(
            screen_json(
                "computercraft:computer_normal",
                [10, 64, -3],
                true,
                true,
                &lines,
                Some(4)
            ),
            "{\"block\":\"computercraft:computer_normal\",\"pos\":[10,64,-3],\"id\":4,\
             \"powered\":true,\"running\":true,\"lines\":[\"1+1\",\"2\"]}"
        );
    }

    #[test]
    fn a_powered_off_computer_reports_an_empty_terminal() {
        assert_eq!(
            screen_json(
                "computercraft:computer_normal",
                [0, 0, 0],
                false,
                false,
                &[],
                None
            ),
            "{\"block\":\"computercraft:computer_normal\",\"pos\":[0,0,0],\"id\":null,\
             \"powered\":false,\"running\":false,\"lines\":[]}"
        );
    }

    #[test]
    fn the_readout_names_the_block_it_read() {
        // The family has three members: a readout that always said `computer_normal` would be
        // answering for a computer that is not at that position.
        for block in [
            "computercraft:computer_advanced",
            "computercraft:computer_command",
        ] {
            let json = screen_json(block, [4, 64, 4], true, true, &[], Some(1));
            assert!(
                json.contains(&format!("\"block\":\"{block}\",")),
                "got {json}"
            );
            assert!(!json.contains("computer_normal"), "got {json}");
        }
    }

    #[test]
    fn a_line_with_quotes_and_backslashes_stays_one_json_string() {
        let lines = vec!["say \"hi\" \\ bye".to_owned()];
        let json = screen_json(
            "computercraft:computer_normal",
            [1, 2, 3],
            true,
            true,
            &lines,
            Some(2),
        );
        assert!(
            json.ends_with("\"lines\":[\"say \\\"hi\\\" \\\\ bye\"]}"),
            "got {json}"
        );
        // And the escapes are the only ones: a re-read of the text between the brackets
        // gives back the line.
        assert_eq!(json.matches('\\').count(), 4, "got {json}");
    }

    #[test]
    fn a_control_character_is_escaped_as_an_escape_not_written_raw() {
        let json = screen_json(
            "computercraft:computer_normal",
            [0, 0, 0],
            true,
            true,
            &["a\tb\u{7f}".to_owned()],
            Some(3),
        );
        assert!(json.contains("\"a\\tb\\u007f\""), "got {json}");
    }

    #[test]
    fn the_modem_usages_parse_a_channel_and_refuse_a_reserved_one() {
        // A channel the modem may hold.
        assert_eq!(
            asked("modemopen", None, None, Some("65536"), None, None),
            Asked::Do(Action::ModemOpen { channel: 65_536 })
        );
        assert_eq!(
            asked("modemclose", None, None, Some("70000"), None, None),
            Asked::Do(Action::ModemClose { channel: 70_000 })
        );
        // 0..=65535 are the reply channels: the artefact's own message, not a usage line.
        for channel in ["0", "65535", "-1"] {
            assert_eq!(
                asked("modemopen", None, None, Some(channel), None, None),
                Asked::Refused(INVALID_CHANNEL),
                "{channel}"
            );
        }
        // A channel that is not a whole number at all is the usage line.
        for channel in ["abc", "65536.5"] {
            assert_eq!(
                asked("modemopen", None, None, Some(channel), None, None),
                Asked::Refused(MODEM_CHANNEL_USAGE),
                "{channel}"
            );
        }
        // A missing channel is the same refusal.
        assert_eq!(
            asked("modemclose", None, None, None, None, None),
            Asked::Refused(MODEM_CHANNEL_USAGE)
        );
    }

    #[test]
    fn modemsend_needs_a_side_a_channel_and_a_message() {
        assert_eq!(
            asked(
                "modemsend",
                None,
                None,
                Some("65536"),
                Some("right"),
                Some("hi there")
            ),
            Asked::Do(Action::ModemSend {
                side: "right".to_owned(),
                channel: 65_536,
                message: "hi there".to_owned()
            })
        );
        for (side, channel, message) in [
            (Some("right"), Some("65536"), Some("   ")),
            (Some("right"), Some("0"), Some("hi")),
            (Some("  "), Some("65536"), Some("hi")),
            (None, Some("65536"), Some("hi")),
        ] {
            assert_eq!(
                asked("modemsend", None, None, channel, side, message),
                Asked::Refused(MODEM_SEND_USAGE),
                "{side:?} {channel:?} {message:?}"
            );
        }
    }

    #[test]
    fn a_channel_numbers_the_artefacts_way() {
        assert_eq!(parse_channel("65536"), Some(65_536));
        assert_eq!(parse_channel(" 2147483647 "), Some(2_147_483_647));
        for text in ["2147483648", "65535", "", "0x10000"] {
            assert_eq!(parse_channel(text), None, "{text}");
        }
    }
}
