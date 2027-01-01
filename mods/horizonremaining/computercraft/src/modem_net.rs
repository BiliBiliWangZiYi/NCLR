//! The modem **network**: channels a computer opens, the packets it transmits, and the
//! `modem_message` a peer sees.
//!
//! Pure: no host, no world. `lib.rs` implements the pinned typed-payload surface over it (one
//! clientbound declaration carrying [`ModemPacket`]) and the command that localises a transmission.
//!
//! The artefact rule is `docs/fixtures/modem_channels.md` in CC: Tweaked: a packet is heard by a
//! modem **only when the receiving computer has that channel open**, the sending computer's own
//! modems never hear it, `open` refuses the reserved channels 0..=65535 used for replies, and a
//! wireless packet reaches `WIRELESS_RANGE` blocks. That is the whole routing rule; a receiver that
//! answers is outside this module (the Lua event queue is a recorded gap).
//!
//! Version 0.2.11 (slice 11). Recorded gaps stay recorded: the `modem_message` *event* is not
//! raised into a program (`open`/`isOpen`/`close`/`closeAll` are answerable, `transmit` is a
//! command so that its effect is observable), and wireless range is a config constant, not a
//! per-modem property.

use std::collections::BTreeMap;

use mod_api::{
    PayloadCodec, PayloadDecodeError, PayloadReader, PayloadWriter, payload_schema_leaf,
};

/// The lowest channel a computer may open: 0..=65535 are the artefact's reply channels.
pub const FIRST_CHANNEL: i64 = 65536;
/// The highest channel a computer may open.
pub const LAST_CHANNEL: i64 = i32::MAX as i64;
/// How far a wireless packet reaches, in blocks (the artefact's default computer range).
pub const WIRELESS_RANGE: f64 = 64.0;
/// The artefact's `modem_message` payload limit for a string reply/message, in UTF-8 bytes.
pub const MAX_MESSAGE_BYTES: usize = 4096;

/// One open channel on one computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Channel(pub i32);

impl Channel {
    /// The channel `value` names, when a computer may open it: a whole number in
    /// [`FIRST_CHANNEL`]..=[`LAST_CHANNEL`]. The artefact refuses a negative, a reserved or a
    /// non-integral channel with `Invalid channel number`.
    #[must_use]
    pub fn of(value: f64) -> Option<Self> {
        if !value.is_finite() || value.fract() != 0.0 || value < FIRST_CHANNEL as f64 {
            return None;
        }
        if value > LAST_CHANNEL as f64 {
            return None;
        }
        i32::try_from(value as i64).ok().map(Self)
    }

    /// The channel's number, as a Lua number.
    #[must_use]
    pub fn number(self) -> f64 {
        f64::from(self.0)
    }
}

/// What one computer keeps: the channels it opened, and where it is.
#[derive(Debug, Clone, PartialEq)]
pub struct ModemState {
    channels: Vec<Channel>,
    wireless: bool,
    position: [f64; 3],
}

impl ModemState {
    /// A computer with no channel open at `position`, whose modem is wireless or not.
    #[must_use]
    pub fn new(wireless: bool, position: [f64; 3]) -> Self {
        Self {
            channels: Vec::new(),
            wireless,
            position,
        }
    }

    /// The channels the computer holds, in the order they were opened.
    #[must_use]
    pub fn channels(&self) -> &[Channel] {
        &self.channels
    }

    /// Whether the computer holds `channel`.
    #[must_use]
    pub fn is_open(&self, channel: Channel) -> bool {
        self.channels.contains(&channel)
    }

    /// Whether this computer's modem is wireless.
    #[must_use]
    pub fn is_wireless(&self) -> bool {
        self.wireless
    }

    /// The computer's position, as the distance rule reads it.
    #[must_use]
    pub fn position(&self) -> [f64; 3] {
        self.position
    }

    /// The computer at one block position, with `wireless` deciding what its modem hears.
    #[must_use]
    pub fn at(wireless: bool, position: [i32; 3]) -> Self {
        Self::new(
            wireless,
            [
                f64::from(position[0]) + 0.5,
                f64::from(position[1]) + 0.5,
                f64::from(position[2]) + 0.5,
            ],
        )
    }

    /// `modem.open(channel)`: opens it, or reports that it is already open. Refuses a reserved or
    /// out-of-range number, as the artefact's `open` does.
    ///
    /// # Errors
    /// `Invalid channel number` for a number outside [`FIRST_CHANNEL`]..=[`LAST_CHANNEL`].
    pub fn open(&mut self, value: f64) -> Result<bool, String> {
        let channel = Channel::of(value).ok_or_else(|| "Invalid channel number".to_owned())?;
        if self.channels.contains(&channel) {
            return Ok(false);
        }
        self.channels.push(channel);
        self.channels.sort_unstable();
        Ok(true)
    }

    /// `modem.isOpen(channel)`: `false` for a channel number the modem could never hold.
    #[must_use]
    pub fn is_open_number(&self, value: f64) -> bool {
        Channel::of(value).is_some_and(|channel| self.is_open(channel))
    }

    /// The computer holding `channels`, whose modems are `wireless`.
    #[must_use]
    pub fn with_channels(mut self, channels: Vec<i32>) -> Self {
        self.channels = channels
            .into_iter()
            .filter_map(|channel| Channel::of(f64::from(channel)))
            .collect();
        self.channels.sort_unstable();
        self.channels.dedup();
        self
    }

    /// `modem.close(channel)`: whether it was open.
    pub fn close(&mut self, value: f64) -> bool {
        let Some(channel) = Channel::of(value) else {
            return false;
        };
        let before = self.channels.len();
        self.channels.retain(|open| *open != channel);
        self.channels.len() != before
    }

    /// `modem.closeAll()`: how many channels it closed.
    pub fn close_all(&mut self) -> usize {
        let closed = self.channels.len();
        self.channels.clear();
        closed
    }
}

/// One packet a modem transmits: what the wire carries and what a receiver reports.
#[derive(Debug, Clone, PartialEq)]
pub struct ModemPacket {
    /// The channel it travels on.
    pub channel: i32,
    /// The channel a reply should arrive on (the sender's own open channel).
    pub reply_channel: i32,
    /// The message text.
    pub message: String,
    /// Where the sender's modem stood, so a wireless receiver can measure the distance.
    pub origin: [i32; 3],
    /// Whether the sending modem was wireless (a wired packet is confined to its computer).
    pub wireless: bool,
}

impl PayloadCodec for ModemPacket {
    fn encode(&self, out: &mut PayloadWriter) {
        out.var_int(self.channel);
        out.var_int(self.reply_channel);
        out.string(&self.message);
        out.var_int(self.origin[0]);
        out.var_int(self.origin[1]);
        out.var_int(self.origin[2]);
        out.bool(self.wireless);
    }

    fn decode(input: &mut PayloadReader<'_>) -> Result<Self, PayloadDecodeError> {
        Ok(Self {
            channel: input.var_int()?,
            reply_channel: input.var_int()?,
            message: input.string()?,
            origin: [input.var_int()?, input.var_int()?, input.var_int()?],
            wireless: input.bool()?,
        })
    }

    fn schema(_: &mut Vec<std::any::TypeId>) -> u64 {
        payload_schema_leaf("computercraft:modem_packet/1")
    }
}

/// One transmission: the sender (so its own modems never hear it) and the packet.
#[derive(Debug, Clone, PartialEq)]
pub struct Transmission {
    /// The computer that transmitted.
    pub sender: [i32; 3],
    /// The packet.
    pub packet: ModemPacket,
}

/// The line a receiving computer's terminal shows for the packet: the artefact's
/// `modem_message` event arguments, tab-separated, as `print` shows them.
#[must_use]
pub fn message_line(packet: &ModemPacket, distance: f64) -> String {
    format!(
        "modem_message\t{}\t{}\t{}\t{}",
        packet.channel,
        packet.reply_channel,
        packet.message,
        format_distance(distance)
    )
}

/// A packet's text is a string the artefact bounds at [`MAX_MESSAGE_BYTES`].
#[must_use]
pub fn is_sendable(packet: &ModemPacket) -> bool {
    packet.message.len() <= MAX_MESSAGE_BYTES
}

/// Why a transmission reached no receiver, in the words the command prints: the artefact's own
/// silence, followed by what the sending computer's six sides held, so a missing modem and a
/// modem either side of the wrong kind read differently.
#[must_use]
pub fn silence(packet: &ModemPacket, modems: &[String]) -> String {
    let beside = if modems.is_empty() {
        "no modem beside the computer".to_owned()
    } else {
        format!("modems beside it: {}", modems.join(", "))
    };
    format!(
        "Packet sent on channel {}: no receivers ({beside}).",
        packet.channel
    )
}

/// One transmission and what it reached: the computers that heard it, in position order, each with
/// the distance a wireless packet travelled (0 for a wired one).
#[derive(Debug, Clone, PartialEq)]
pub struct Delivered {
    /// The channel the packet travelled on.
    pub channel: i32,
    /// The receivers, by block position.
    pub receivers: Vec<([i32; 3], f64)>,
}

/// Routes one transmission and reports what heard it: the pure half of `deliver`, so the command
/// and the typed client handler agree on one rule.
#[must_use]
pub fn delivered(
    transmission: &Transmission,
    receivers: &BTreeMap<[i32; 3], ModemState>,
) -> Delivered {
    Delivered {
        channel: transmission.packet.channel,
        receivers: route(transmission, receivers),
    }
}

impl Delivered {
    /// The one line the sending computer's terminal shows: the artefact's silence when nobody
    /// held the channel, otherwise a line naming the channel and the receiver count.
    #[must_use]
    pub fn line(&self) -> String {
        if self.receivers.is_empty() {
            return silence(
                &ModemPacket {
                    channel: self.channel,
                    reply_channel: 0,
                    message: String::new(),
                    origin: [0; 3],
                    wireless: true,
                },
                &[],
            );
        }
        format!(
            "Packet sent on channel {}: {} receiver(s).",
            self.channel,
            self.receivers.len()
        )
    }
}

/// Routes one transmission over `receivers` (every computer's state, by block position): the ones
/// that hear it, each with the distance a wireless packet travelled, in position order.
///
/// A receiver hears a packet when it is not the sender, holds the channel open, and — for a
/// wireless packet — stands within [`WIRELESS_RANGE`] blocks of the sender. A wired packet is
/// heard only by a receiver whose own modem is wired as well.
#[must_use]
pub fn route(
    transmission: &Transmission,
    receivers: &BTreeMap<[i32; 3], ModemState>,
) -> Vec<([i32; 3], f64)> {
    let packet = &transmission.packet;
    let Some(channel) = Channel::of(f64::from(packet.channel)) else {
        return Vec::new();
    };
    receivers
        .iter()
        .filter(|(at, state)| **at != transmission.sender && state.is_open(channel))
        // A wireless packet is heard by a wireless modem only; a wired one by a wired modem
        // only (the two modem kinds are not interchangeable on the wire).
        .filter(|(_, state)| state.is_wireless() == packet.wireless)
        .filter_map(|(at, state)| {
            if !packet.wireless {
                return Some((*at, 0.0));
            }
            let travelled = distance(centre(packet.origin), state.position());
            (travelled <= WIRELESS_RANGE).then_some((*at, travelled))
        })
        .collect()
}

/// The block centre of `at`: the artefact's `Vec3` for a block position.
fn centre(at: [i32; 3]) -> [f64; 3] {
    [
        f64::from(at[0]) + 0.5,
        f64::from(at[1]) + 0.5,
        f64::from(at[2]) + 0.5,
    ]
}

/// The block-centre-to-block-centre distance, as the artefact's `Vec3.distance` reads it.
fn distance(from: [f64; 3], to: [f64; 3]) -> f64 {
    let dx = to[0] - from[0];
    let dy = to[1] - from[1];
    let dz = to[2] - from[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}

/// `%.1f` for a whole block distance, `%.2f` otherwise: the artefact reports `distance` as a
/// number, and the subset's `print` formats it with `%.14g`.
fn format_distance(distance: f64) -> String {
    if distance == distance.trunc() {
        format!("{distance:.1}")
    } else {
        format!("{distance:.2}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A computer with the modem kind `wireless` standing at block `at`, holding `channels`.
    fn receiver(wireless: bool, at: [i32; 3], channels: &[f64]) -> ModemState {
        let mut state = ModemState::at(wireless, at);
        for channel in channels {
            state.open(*channel).expect("a tested channel is openable");
        }
        state
    }

    fn transmission(channel: i32, origin: [i32; 3], wireless: bool) -> Transmission {
        Transmission {
            sender: origin,
            packet: ModemPacket {
                channel,
                reply_channel: 70_000,
                message: "hi".to_owned(),
                origin,
                wireless,
            },
        }
    }

    #[test]
    fn a_channel_below_the_reply_block_is_refused() {
        for value in [0.0, 1.0, 65_535.0, -1.0, 65_535.5] {
            assert_eq!(Channel::of(value), None, "{value}");
        }
        assert_eq!(Channel::of(65_536.0), Some(Channel(65_536)));
        assert_eq!(Channel::of(f64::NAN), None);
    }

    #[test]
    fn open_is_idempotent_and_close_reports_whether_it_closed() {
        let mut modem = ModemState::at(true, [0, 102, 0]);
        assert_eq!(modem.open(65_536.0), Ok(true));
        assert_eq!(modem.open(65_536.0), Ok(false));
        assert!(modem.is_open_number(65_536.0));
        assert_eq!(modem.open(0.0), Err("Invalid channel number".to_owned()));
        assert!(modem.close(65_536.0));
        assert!(!modem.close(65_536.0));
        assert_eq!(modem.close_all(), 0);
    }

    #[test]
    fn two_computers_on_one_channel_exchange_and_a_third_does_not_hear() {
        // A: the sender at 200,102,0; B: on the same channel six blocks along; C: a channel away.
        let mut world = BTreeMap::new();
        world.insert([200, 102, 0], receiver(true, [200, 102, 0], &[65_536.0]));
        world.insert([206, 102, 0], receiver(true, [206, 102, 0], &[65_536.0]));
        world.insert([200, 102, 6], receiver(true, [200, 102, 6], &[65_537.0]));
        let heard = route(&transmission(65_536, [200, 102, 0], true), &world);
        assert_eq!(heard, vec![([206, 102, 0], 6.0)]);
        assert_eq!(
            message_line(&transmission(65_536, [200, 102, 0], true).packet, 6.0),
            "modem_message\t65536\t70000\thi\t6.0"
        );
        assert_eq!(
            delivered(&transmission(65_536, [200, 102, 0], true), &world).line(),
            "Packet sent on channel 65536: 1 receiver(s)."
        );
    }

    #[test]
    fn a_receiver_out_of_wireless_range_hears_nothing() {
        let mut world = BTreeMap::new();
        world.insert([200, 102, 0], receiver(true, [200, 102, 0], &[65_536.0]));
        world.insert([280, 102, 0], receiver(true, [280, 102, 0], &[65_536.0]));
        assert!(route(&transmission(65_536, [200, 102, 0], true), &world).is_empty());
        assert_eq!(
            delivered(&transmission(65_536, [200, 102, 0], true), &world).line(),
            "Packet sent on channel 65536: no receivers (no modem beside the computer)."
        );
    }

    #[test]
    fn a_wired_packet_reaches_only_a_wired_receiver() {
        let mut world = BTreeMap::new();
        world.insert([200, 102, 0], receiver(false, [200, 102, 0], &[65_536.0]));
        world.insert([202, 102, 0], receiver(false, [202, 102, 0], &[65_536.0]));
        world.insert([204, 102, 0], receiver(true, [204, 102, 0], &[65_536.0]));
        assert_eq!(
            route(&transmission(65_536, [200, 102, 0], false), &world),
            vec![([202, 102, 0], 0.0)]
        );
    }

    #[test]
    fn a_message_past_the_artefacts_bound_is_not_sendable() {
        let mut packet = transmission(65_536, [200, 102, 0], true).packet;
        packet.message = "x".repeat(MAX_MESSAGE_BYTES);
        assert!(is_sendable(&packet));
        packet.message.push('x');
        assert!(!is_sendable(&packet));
    }

    #[test]
    fn a_packet_round_trips_through_the_wire_codec() {
        let packet = ModemPacket {
            channel: 65_536,
            reply_channel: 70_000,
            message: "hi".to_owned(),
            origin: [200, 102, 0],
            wireless: true,
        };
        let body = mod_api::encode_payload(&packet, 4096).expect("a small packet encodes");
        // Vanilla's encoding: two VarInts, a length-prefixed string, three VarInts, a bool.
        assert_eq!(
            body,
            [
                0x80, 0x80, 0x04, 0xf0, 0xa2, 0x04, 0x02, b'h', b'i', 0xc8, 0x01, 0x66, 0x00, 0x01,
            ]
        );
        assert_eq!(mod_api::decode_payload::<ModemPacket>(&body), Ok(packet));
    }
}
