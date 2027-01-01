// From wasmCraft 0.3.1 (Copyright 2026 botbehavior, Apache-2.0), changed for Mainframe: see NOTICE.
//! What crosses the network between a computer on the server and the player using it.

use std::sync::Arc;

use mod_api::{PayloadCodec, PayloadDecodeError, PayloadReader, PayloadWriter, VarInt};

/// The largest image side a computer may show: the client's image slot is 1024 x 1024.
pub const MAX_PIXEL_SIDE: usize = 1024;
/// The most pixel data one frame carries (1024 x 1024 indexed, or 512 x 512 RGBA).
pub const MAX_PIXEL_BYTES: usize = 1 << 20;
/// A palette: up to 256 colours as RGB triples.
pub const MAX_PALETTE_BYTES: usize = 256 * 3;

/// Bytes that cross the network as they are, at most `MAX` of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bytes<const MAX: usize>(pub Arc<[u8]>);

impl<const MAX: usize> PayloadCodec for Bytes<MAX> {
    fn encode(&self, out: &mut PayloadWriter) {
        out.bytes(&self.0, MAX);
    }

    fn decode(input: &mut PayloadReader<'_>) -> Result<Self, PayloadDecodeError> {
        Ok(Self(Arc::from(input.bytes(MAX)?)))
    }

    fn schema(_: &mut Vec<std::any::TypeId>) -> u64 {
        mod_api::payload_schema_mix(mod_api::payload_schema_leaf("mainframe.bytes"), MAX as u64)
    }
}

/// An image a computer shows in place of its text.
#[derive(PayloadCodec, Clone, Debug, PartialEq, Eq)]
pub struct Graphics {
    pub width: VarInt,
    pub height: VarInt,
    /// Row by row: one byte per pixel indexing `palette`, or four (RGBA) when there's no palette.
    pub pixels: Bytes<MAX_PIXEL_BYTES>,
    /// RGB triples; empty for RGBA pixels.
    pub palette: Bytes<MAX_PALETTE_BYTES>,
    /// How wide the image shows per unit of height, in thousandths (4:3 is 1333); 0 for square pixels.
    pub aspect: VarInt,
}

impl Graphics {
    /// Width and height, if the image is well formed.
    pub fn size(&self) -> Option<[u32; 2]> {
        let w = usize::try_from(self.width.0).ok()?;
        let h = usize::try_from(self.height.0).ok()?;
        let palette = self.palette.0.len();
        let per_pixel = if palette == 0 { 4 } else { 1 };
        let ok = (1..=MAX_PIXEL_SIDE).contains(&w)
            && (1..=MAX_PIXEL_SIDE).contains(&h)
            && self.pixels.0.len() == w * h * per_pixel
            && palette % 3 == 0
            && self.aspect.0 >= 0;
        ok.then_some([w as u32, h as u32])
    }

    /// The pixels as RGBA, expanding a palette (an index past its end is black).
    pub fn rgba(&self) -> Option<std::borrow::Cow<'_, [u8]>> {
        self.size()?;
        let palette = &self.palette.0;
        if palette.is_empty() {
            return Some(std::borrow::Cow::Borrowed(&self.pixels.0));
        }
        let mut out = Vec::with_capacity(self.pixels.0.len() * 4);
        for &i in self.pixels.0.iter() {
            let at = usize::from(i) * 3;
            let rgb = palette.get(at..at + 3).unwrap_or(&[0, 0, 0]);
            out.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
        }
        Some(std::borrow::Cow::Owned(out))
    }

    /// The width it shows at for each unit of height.
    pub fn display_ratio(&self) -> f32 {
        if self.aspect.0 > 0 {
            self.aspect.0 as f32 / 1000.0
        } else {
            self.width.0.max(1) as f32 / self.height.0.max(1) as f32
        }
    }
}

/// The server opens a computer's terminal on a player's screen.
#[derive(PayloadCodec, Clone, Debug)]
pub struct Open {
    pub computer: VarInt,
    pub title: String,
    /// 1: the terminal shows inside the block's container menu (a turtle), not on its own screen.
    pub menu: VarInt,
}

/// One frame of a terminal: its size, every row's text and colours, and the cursor.
#[derive(PayloadCodec, Clone, Debug, Default)]
pub struct Frame {
    pub computer: VarInt,
    pub width: VarInt,
    pub height: VarInt,
    /// One string per row: the characters as Latin-1 code points.
    pub text: Vec<String>,
    /// One string per row: a blit colour character (`0-9a-f`) per cell.
    pub fg: Vec<String>,
    pub bg: Vec<String>,
    pub cursor_x: VarInt,
    pub cursor_y: VarInt,
    /// 1 when the cursor blinks.
    pub blink: VarInt,
    /// The 16 palette colours as 0xRRGGBB.
    pub palette: Vec<VarInt>,
    /// 1 while the computer is on.
    pub on: VarInt,
    pub graphics: Option<Graphics>,
}

/// What a player does at a terminal.
#[derive(PayloadCodec, Clone, Debug)]
pub struct Input {
    pub computer: VarInt,
    pub kind: VarInt,
    /// A key's code (GLFW), for key events.
    pub code: VarInt,
    /// The text, for char and paste events.
    pub text: String,
    /// The cell, from 1, for mouse events; `code` is the button (or the way the wheel turned).
    pub x: VarInt,
    pub y: VarInt,
}

/// Everything a player did at a terminal since the last send, in order: one payload a tick, however
/// fast they type (each key is a press, a character and a release).
#[derive(PayloadCodec, Clone, Debug)]
pub struct Inputs {
    pub inputs: Vec<Input>,
}

/// The most inputs one [`Inputs`] carries; more wait for the next send.
pub const MAX_INPUTS: usize = 64;

pub mod kind {
    pub const KEY: i32 = 0;
    pub const KEY_REPEAT: i32 = 1;
    pub const KEY_UP: i32 = 2;
    pub const CHAR: i32 = 3;
    pub const PASTE: i32 = 4;
    pub const TERMINATE: i32 = 5;
    pub const REBOOT: i32 = 6;
    pub const SHUTDOWN: i32 = 7;
    /// The player closed the terminal.
    pub const CLOSE: i32 = 8;
    pub const MOUSE_CLICK: i32 = 9;
    pub const MOUSE_UP: i32 = 10;
    pub const MOUSE_DRAG: i32 = 11;
    pub const MOUSE_SCROLL: i32 = 12;
}

/// A monitor group's screen, for the players near it.
#[derive(PayloadCodec, Clone, Debug)]
pub struct MonitorFrame {
    pub dimension: String,
    /// The group's top left block (x, y, z).
    pub origin: Vec<VarInt>,
    /// Its size, in blocks.
    pub width: VarInt,
    pub height: VarInt,
    /// The way it faces, as an index into `server::DIRS`.
    pub front: VarInt,
    /// Its text scale, in halves.
    pub scale_halves: VarInt,
    pub frame: Frame,
}

/// A turtle as the players near it see it: where, which way, its tools, and how long it takes to get there.
#[derive(PayloadCodec, Clone, Debug)]
pub struct TurtleView {
    pub computer: VarInt,
    pub dimension: String,
    pub pos: Vec<VarInt>,
    /// The way it faces, as an index into `server::DIRS`.
    pub facing: VarInt,
    pub left: String,
    pub right: String,
    /// How long what it does now takes, in ticks.
    pub ticks: VarInt,
}
