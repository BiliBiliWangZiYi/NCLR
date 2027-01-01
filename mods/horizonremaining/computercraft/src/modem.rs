//! The modem family: the upstream blocks that *answer* `computercraft:peripheral`.
//!
//! Pure: no host, no world. [`Modem`] is the answering peripheral; `lib.rs` implements the pinned
//! [`Peripheral`](crate::peripheral::Peripheral) trait over it and registers the four blocks.
//! Everything here is read from the artefact's own class and shipped data — see `FINDINGS.md` §11.
//!
//! `javap -c -p ModemPeripheral.class` shows `getType()` returning the literal `modem`; neither
//! `WiredModemPeripheral` nor `WirelessModemPeripheral` overrides it, so **all four blocks answer
//! one type**. `rom/help/modems.txt` and `javap -p` agree on six methods — `open`, `isOpen`,
//! `close`, `closeAll`, `transmit`, `isWireless` (`getType` is the wrapper's built-in).
//!
//! From 0.2.11 (slice 11) five of them are answerable: `isWireless` is the artefact's own
//! wireless/wired distinction, and `open`/`isOpen`/`close`/`closeAll` act on the computer's own
//! open-channel set, which the block entity keeps in its saved compound (the routing rule is in
//! [`crate::modem_net`]); the *effect* of `transmit` is observable — it travels as a typed
//! clientbound payload on the pin's registered-payload surface and a localising command on the
//! server (`/computercraft modemsend`) runs the same rule — so the method answers "use the
//! command", naming it. What is still missing is the `modem_message` **event**: the subset has no
//! event queue, so a program cannot *wait* for a received message; that stays
//! `blocked(no-modem-network-events)` and is said so, never faked with a placeholder answer. This
//! is the same artefact-wins rule the 0.2.7 speaker correction and the 0.2.8 printer gate
//! established.

use crate::runtime::{LuaValue, TERM_LINES, TERM_WIDTH, Terminal};

/// The type every modem answers (`ModemPeripheral.getType()`'s own string constant).
pub const MODEM_TYPE: &str = "computercraft:modem";

/// The upstream cable block, by id (its `modem` property must be attached to answer).
pub const CABLE: &str = "computercraft:cable";

/// The four upstream blocks that carry a modem peripheral, by id.
pub const BLOCKS: [&str; 4] = [
    "computercraft:wireless_modem_normal",
    "computercraft:wireless_modem_advanced",
    "computercraft:wired_modem_full",
    CABLE,
];

/// The same four blocks, by registrar path (same order as [`BLOCKS`]).
pub const PATHS: [&str; 4] = [
    "wireless_modem_normal",
    "wireless_modem_advanced",
    "wired_modem_full",
    "cable",
];

/// The upstream item the relay's recipe needs (the centre of `SRS/RCR/SRS`).
pub const WIRED_MODEM_ITEM: &str = "computercraft:wired_modem";

/// The artefact's exact Lua method names, in `rom/help/modems.txt` order; `javap -p
/// ModemPeripheral.class` agrees (each `@LuaFunction` is bare, with no alias). `getType` is the
/// wrapper's built-in and never reaches the handler.
pub const METHODS: [&str; 6] = [
    "open",
    "isOpen",
    "close",
    "closeAll",
    "transmit",
    "isWireless",
];

/// Whether `block` is one of this port's four modem blocks.
#[must_use]
pub fn is_modem(block: &str) -> bool {
    BLOCKS.contains(&block)
}

/// The registrar path of `block`, when it is one of this port's modems.
#[must_use]
pub fn path(block: &str) -> Option<&'static str> {
    BLOCKS
        .iter()
        .position(|id| *id == block)
        .map(|index| PATHS[index])
}

/// Whether `block` is a *wireless* modem (the artefact's `isWireless()` answer).
#[must_use]
pub fn is_wireless_block(block: &str) -> bool {
    matches!(
        block,
        "computercraft:wireless_modem_normal" | "computercraft:wireless_modem_advanced"
    )
}

/// A modem block as a peripheral handler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Modem {
    /// The artefact's `isWireless()` answer: true for the two wireless blocks, false for the
    /// wired modem and the cable, supplied by the capability provider in `lib.rs`.
    pub wireless: bool,
    /// The channels the owning computer has open, as its block entity keeps them.
    pub channels: Vec<i32>,
}

impl Modem {
    /// A modem handler with the artefact's wireless flag and no channel open.
    #[must_use]
    pub fn new(wireless: bool) -> Self {
        Self {
            wireless,
            channels: Vec::new(),
        }
    }

    /// A modem handler over the computer's open channels.
    #[must_use]
    pub fn with_channels(wireless: bool, channels: Vec<i32>) -> Self {
        Self { wireless, channels }
    }

    /// The one type the artefact answers for every modem.
    #[must_use]
    pub fn peripheral_type(&self) -> String {
        MODEM_TYPE.to_owned()
    }

    /// The artefact's six method names, as Lua strings.
    #[must_use]
    pub fn methods(&self) -> Vec<String> {
        METHODS.iter().map(|name| (*name).to_owned()).collect()
    }

    /// `isWireless` answers the artefact's flag; the channel methods read and change this
    /// modem's own open-channel list; `transmit` names the command that performs it, because the
    /// subset cannot raise `modem_message` to the running program. No method is invented.
    ///
    /// # Errors
    /// `open` refuses a reserved/out-of-range channel with the artefact's own message; `transmit`
    /// refuses a malformed call; the five network methods are impossible here, never faked.
    #[must_use]
    pub fn answer(&self, method: &str, arguments: &[LuaValue]) -> Option<Result<LuaValue, String>> {
        match method {
            "isWireless" => Some(Ok(LuaValue::Bool(self.wireless))),
            "isOpen" => Some(answer_is_open(self, arguments)),
            "open" => Some(Err(WRITE_HINT.to_owned())),
            "close" | "closeAll" => Some(Err(WRITE_HINT.to_owned())),
            "transmit" => Some(Err(
                "modem.transmit needs the modem network: use /computercraft modemsend on the server"
                    .to_owned(),
            )),
            _ => None,
        }
    }

    /// The method's effect on this modem's own open-channel list, for the server command that
    /// may write: `open` adds, `close` removes and `closeAll` empties. `None` for any other
    /// method, which the command refuses.
    ///
    /// # Errors
    /// The artefact's message for a channel the modem may not hold, or a non-numeric argument.
    pub fn apply(
        &mut self,
        method: &str,
        arguments: &[LuaValue],
    ) -> Option<Result<LuaValue, String>> {
        match method {
            "open" => Some(answer_open(self, arguments)),
            "close" => Some(answer_close(self, arguments)),
            "closeAll" => {
                self.channels.clear();
                Some(Ok(LuaValue::Nil))
            }
            _ => None,
        }
    }
}

/// What an answering modem says for a method that changes the computer's channel list: the
/// capability hands out a read-only handler, so only the server command (`apply`) may write.
pub const WRITE_HINT: &str =
    "modem.open/close need the computer: use /computercraft modemopen|modemclose";

/// `channel_number(arguments)` as the artefact's channels are: a whole number, else an error the
/// program sees.
fn channel_argument(method: &str, arguments: &[LuaValue]) -> Result<f64, String> {
    match arguments.first() {
        Some(LuaValue::Number(number)) => Ok(*number),
        Some(other) => Err(format!(
            "bad argument #1 to '{method}' (number expected, got {})",
            other.type_name()
        )),
        None => Err(format!(
            "bad argument #1 to '{method}' (number expected, got no value)"
        )),
    }
}

/// `channel` when the modem may hold it: the artefact's `Invalid channel number` otherwise.
fn channel_of(channel: f64) -> Result<i32, String> {
    crate::modem_net::Channel::of(channel)
        .map(|channel| channel.0)
        .ok_or_else(|| "Invalid channel number".to_owned())
}

fn answer_open(modem: &mut Modem, arguments: &[LuaValue]) -> Result<LuaValue, String> {
    let channel = channel_of(channel_argument("open", arguments)?)?;
    if !modem.channels.contains(&channel) {
        modem.channels.push(channel);
        modem.channels.sort_unstable();
    }
    Ok(LuaValue::Nil)
}

fn answer_is_open(modem: &Modem, arguments: &[LuaValue]) -> Result<LuaValue, String> {
    let channel = channel_argument("isOpen", arguments)?;
    Ok(LuaValue::Bool(
        crate::modem_net::Channel::of(channel)
            .is_some_and(|channel| modem.channels.contains(&channel.0)),
    ))
}

fn answer_close(modem: &mut Modem, arguments: &[LuaValue]) -> Result<LuaValue, String> {
    let channel = channel_argument("close", arguments)?;
    if let Some(channel) = crate::modem_net::Channel::of(channel) {
        modem.channels.retain(|open| *open != channel.0);
    }
    Ok(LuaValue::Nil)
}

/// The exact lines the one-block terminal shows when a program prints the modem type.
#[must_use]
pub fn wrapped_type() -> Vec<String> {
    let mut terminal = Terminal::new(TERM_WIDTH, TERM_LINES);
    terminal.write_line(MODEM_TYPE);
    terminal.lines().to_vec()
}

/// The field a computer's block entity keeps its open channels under: one `int` per open
/// channel, written into the saved compound's `Tag::IntArray` (vanilla's own list-of-ints form).
pub const CHANNELS_KEY: &str = "ModemChannels";

/// The open channels `nbt` holds: the `IntArray` [`write_channels`] writes, or (a compound saved
/// by an earlier build) the same numbers as a list; anything else is no channel.
#[must_use]
pub fn channels_in(nbt: &mod_api::Compound) -> Vec<i32> {
    match nbt.get(&CHANNELS_KEY.into()) {
        Some(mod_api::Tag::IntArray(channels)) => channels.clone(),
        Some(mod_api::Tag::List(entries)) => entries
            .iter()
            .filter_map(|entry| match entry {
                mod_api::Tag::Int(value) => Some(*value),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// Writes `channels` into `nbt` under [`CHANNELS_KEY`].
pub fn write_channels(nbt: &mut mod_api::Compound, channels: &[i32]) {
    nbt.insert(
        CHANNELS_KEY.into(),
        mod_api::Tag::IntArray(channels.to_vec()),
    );
}

/// The client line a receiving computer's terminal shows for `packet`: the artefact's
/// `modem_message` arguments, tab-separated, at the one-block terminal's width (two lines).
#[must_use]
pub fn message_lines(packet: &crate::modem_net::ModemPacket, distance: f64) -> Vec<String> {
    let mut terminal = Terminal::new(TERM_WIDTH, TERM_LINES);
    terminal.write_line(&crate::modem_net::message_line(packet, distance));
    terminal.lines().to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_four_upstream_blocks_are_members_and_a_vanilla_block_is_not() {
        for block in BLOCKS {
            assert!(is_modem(block), "{block}");
        }
        for block in [
            "computercraft:computer_normal",
            "computercraft:monitor_normal",
            "computercraft:disk_drive",
            "computercraft:speaker",
            "computercraft:printer",
            "computercraft:redstone_relay",
            "computercraft:peripheral_harness",
            "minecraft:stone",
            "",
        ] {
            assert!(!is_modem(block), "{block}");
        }
    }

    #[test]
    fn the_jar_type_and_paths_line_up() {
        assert_eq!(MODEM_TYPE, "computercraft:modem");
        for (block, path_name) in BLOCKS.iter().zip(PATHS) {
            assert_eq!(*block, format!("computercraft:{path_name}"));
            assert_eq!(path(block), Some(path_name));
        }
        assert_eq!(path("minecraft:stone"), None);
        assert_eq!(WIRED_MODEM_ITEM, "computercraft:wired_modem");
    }

    #[test]
    fn the_modem_answers_the_jar_type() {
        assert_eq!(Modem::new(true).peripheral_type(), MODEM_TYPE);
        assert_eq!(Modem::new(false).peripheral_type(), MODEM_TYPE);
    }

    #[test]
    fn is_wireless_follows_the_artefacts_wireless_blocks() {
        assert!(is_wireless_block("computercraft:wireless_modem_normal"));
        assert!(is_wireless_block("computercraft:wireless_modem_advanced"));
        assert!(!is_wireless_block("computercraft:wired_modem_full"));
        assert!(!is_wireless_block("computercraft:cable"));
        assert!(!is_wireless_block("minecraft:stone"));
    }

    #[test]
    fn the_method_list_is_the_artefacts() {
        assert_eq!(
            METHODS,
            [
                "open",
                "isOpen",
                "close",
                "closeAll",
                "transmit",
                "isWireless"
            ]
        );
        let modem = Modem::new(true);
        assert_eq!(
            modem.methods(),
            METHODS
                .iter()
                .map(|name| (*name).to_owned())
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn is_wireless_answers_and_the_writing_methods_name_their_route() {
        let wireless = Modem::new(true);
        assert_eq!(
            wireless.answer("isWireless", &[]),
            Some(Ok(LuaValue::Bool(true)))
        );
        let wired = Modem::new(false);
        assert_eq!(
            wired.answer("isWireless", &[]),
            Some(Ok(LuaValue::Bool(false)))
        );
        // The methods the read-only capability cannot perform say where they are performed; none
        // is answered with a placeholder success.
        for method in ["open", "close", "closeAll"] {
            let answer = wireless.answer(method, &[]);
            assert!(
                matches!(&answer, Some(Err(text)) if text.contains("modemopen")),
                "{method}: {answer:?}"
            );
        }
        let answer = wireless.answer("transmit", &[]);
        assert!(
            matches!(&answer, Some(Err(text)) if text.contains("modemsend")),
            "{answer:?}"
        );
        assert_eq!(wireless.answer("getType", &[]), None);
        assert_eq!(wireless.answer("explode", &[]), None);
    }

    #[test]
    fn is_open_reads_the_computers_channel_list() {
        let modem = Modem::with_channels(true, vec![65_536, 70_000]);
        assert_eq!(
            modem.answer("isOpen", &[LuaValue::Number(65_536.0)]),
            Some(Ok(LuaValue::Bool(true)))
        );
        assert_eq!(
            modem.answer("isOpen", &[LuaValue::Number(65_537.0)]),
            Some(Ok(LuaValue::Bool(false)))
        );
        // A reserved number is never open, whatever the list says.
        let reserved = Modem::with_channels(true, vec![65_536, 0]);
        assert_eq!(
            reserved.answer("isOpen", &[LuaValue::Number(0.0)]),
            Some(Ok(LuaValue::Bool(false)))
        );
    }

    #[test]
    fn the_command_side_opens_reads_closes_and_closes_all() {
        let mut modem = Modem::new(true);
        assert_eq!(
            modem.apply("open", &[LuaValue::Number(65_536.0)]),
            Some(Ok(LuaValue::Nil))
        );
        // Opening twice is not an error and does not duplicate the channel.
        assert_eq!(
            modem.apply("open", &[LuaValue::Number(65_536.0)]),
            Some(Ok(LuaValue::Nil))
        );
        assert_eq!(modem.channels, [65_536]);
        // A reserved channel is the artefact's own refusal.
        assert_eq!(
            modem.apply("open", &[LuaValue::Number(0.0)]),
            Some(Err("Invalid channel number".to_owned()))
        );
        assert_eq!(
            Modem::with_channels(true, vec![65_536])
                .answer("isOpen", &[LuaValue::Number(65_536.0)]),
            Some(Ok(LuaValue::Bool(true)))
        );
        assert_eq!(
            modem.apply("close", &[LuaValue::Number(65_536.0)]),
            Some(Ok(LuaValue::Nil))
        );
        assert!(modem.channels.is_empty());
        modem.apply("open", &[LuaValue::Number(65_536.0)]);
        modem.apply("open", &[LuaValue::Number(65_537.0)]);
        assert_eq!(modem.apply("closeAll", &[]), Some(Ok(LuaValue::Nil)));
        assert!(modem.channels.is_empty());
        // A method that is not a channel operation has no command path.
        assert_eq!(modem.apply("isWireless", &[]), None);
    }

    #[test]
    fn a_channel_argument_of_another_type_is_the_programs_error() {
        let mut modem = Modem::new(false);
        assert_eq!(
            modem.apply("open", &[LuaValue::Str("65536".to_owned())]),
            Some(Err(
                "bad argument #1 to 'open' (number expected, got string)".to_owned()
            ))
        );
        assert_eq!(
            modem.answer("isOpen", &[]),
            Some(Err(
                "bad argument #1 to 'isOpen' (number expected, got no value)".to_owned()
            ))
        );
    }

    #[test]
    fn a_received_packet_shows_the_artefacts_message_line_wrapped_once() {
        let packet = crate::modem_net::ModemPacket {
            channel: 65_536,
            reply_channel: 65_537,
            message: "hello".to_owned(),
            origin: [200, 102, 0],
            wireless: true,
        };
        // 16 columns: "modem_message\th" then the rest, exactly as `print` would show the event.
        assert_eq!(
            message_lines(&packet, 6.0),
            ["modem_message\t65", "536\t65537\thello\t", "6.0"]
        );
    }

    #[test]
    fn the_channel_key_round_trips_through_the_compound() {
        let mut nbt = mod_api::Compound::new();
        assert!(channels_in(&nbt).is_empty());
        write_channels(&mut nbt, &[65_536, 70_000]);
        assert_eq!(channels_in(&nbt), [65_536, 70_000]);
        let modem = Modem::with_channels(true, channels_in(&nbt));
        assert_eq!(
            modem.answer("isOpen", &[LuaValue::Number(70_000.0)]),
            Some(Ok(LuaValue::Bool(true)))
        );
    }

    #[test]
    fn the_type_wraps_at_the_one_block_terminals_width() {
        assert_eq!(wrapped_type(), ["computercraft:mo", "dem"]);
    }
}
