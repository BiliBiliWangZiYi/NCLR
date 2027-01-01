// From wasmCraft 0.3.1 (Copyright 2026 botbehavior, Apache-2.0), changed for Mainframe: see NOTICE.
//! A computer's text terminal: a grid of cells, each a character with a text and a background colour.

use crate::computers::abi::Value;
use crate::computers::protocol::{Bytes, Graphics, MAX_PALETTE_BYTES, MAX_PIXEL_BYTES, MAX_PIXEL_SIDE};
use mod_api::VarInt;

/// A computer's screen size, in characters.
pub const COMPUTER_SIZE: (usize, usize) = (51, 19);
/// A turtle's screen size.
pub const TURTLE_SIZE: (usize, usize) = (39, 13);

/// The 16 colours, as their palette index (0 white .. 15 black). The Lua `colors` API uses `1 << index`.
pub const WHITE: u8 = 0;
pub const BLACK: u8 = 15;

/// The default palette, as 0xRRGGBB, in index order.
pub const PALETTE: [u32; 16] = [
    0xF0F0F0, // white
    0xF2B233, // orange
    0xE57FD8, // magenta
    0x99B2F2, // light blue
    0xDEDE6C, // yellow
    0x7FCC19, // lime
    0xF2B2CC, // pink
    0x4C4C4C, // gray
    0x999999, // light gray
    0x4C99B2, // cyan
    0xB266E5, // purple
    0x3366CC, // blue
    0x7F664C, // brown
    0x57A64E, // green
    0xCC4C4C, // red
    0x111111, // black
];

/// A blit colour character (`0-9a-f`) to a palette index.
pub fn blit_index(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

/// A Lua colour (`1 << index`) to a palette index.
pub fn colour_index(colour: f64) -> Option<u8> {
    let c = colour as u32;
    (c != 0 && c.is_power_of_two() && c.trailing_zeros() < 16).then(|| c.trailing_zeros() as u8)
}

#[derive(Clone, Debug)]
pub struct Terminal {
    width: usize,
    height: usize,
    /// One byte per cell (the computer's character set is 8-bit).
    text: Vec<u8>,
    fg: Vec<u8>,
    bg: Vec<u8>,
    cursor_x: i32,
    cursor_y: i32,
    blink: bool,
    text_colour: u8,
    back_colour: u8,
    colour: bool,
    palette: [u32; 16],
    /// Goes up on every change, so a renderer or the network knows when to send a new frame.
    version: u64,
    graphics: Option<Graphics>,
}

impl Terminal {
    pub fn new(width: usize, height: usize, colour: bool) -> Self {
        let n = width * height;
        Terminal {
            width,
            height,
            text: vec![b' '; n],
            fg: vec![WHITE; n],
            bg: vec![BLACK; n],
            cursor_x: 0,
            cursor_y: 0,
            blink: false,
            text_colour: WHITE,
            back_colour: BLACK,
            colour,
            palette: PALETTE,
            version: 0,
            graphics: None,
        }
    }

    pub fn size(&self) -> (usize, usize) {
        (self.width, self.height)
    }
    pub fn version(&self) -> u64 {
        self.version
    }
    pub fn cursor(&self) -> (i32, i32) {
        (self.cursor_x, self.cursor_y)
    }
    pub fn text_colour(&self) -> u8 {
        self.text_colour
    }
    pub fn blink(&self) -> bool {
        self.blink
    }
    pub fn is_colour(&self) -> bool {
        self.colour
    }
    pub fn palette(&self) -> &[u32; 16] {
        &self.palette
    }

    fn touch(&mut self) {
        self.version += 1;
    }

    /// Back to a blank screen in the default colours, as at boot. The version keeps counting up.
    pub fn reset(&mut self) {
        let version = self.version;
        *self = Terminal::new(self.width, self.height, self.colour);
        self.version = version + 1;
    }

    /// Another size, keeping what still fits.
    pub fn resize(&mut self, width: usize, height: usize) {
        let mut new = Terminal { version: self.version + 1, ..Terminal::new(width, height, self.colour) };
        for y in 0..height.min(self.height) {
            let n = width.min(self.width);
            let (to, from) = (y * width, y * self.width);
            new.text[to..to + n].copy_from_slice(&self.text[from..from + n]);
            new.fg[to..to + n].copy_from_slice(&self.fg[from..from + n]);
            new.bg[to..to + n].copy_from_slice(&self.bg[from..from + n]);
        }
        (new.cursor_x, new.cursor_y, new.blink) = (self.cursor_x, self.cursor_y, self.blink);
        (new.text_colour, new.back_colour, new.palette) = (self.text_colour, self.back_colour, self.palette);
        *self = new;
    }

    /// The text screen as bytes, for a hibernating computer ([`super::hibernate`]). Images aren't kept.
    pub fn save(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.text.len() * 3 + 96);
        for v in [self.width as u32, self.height as u32, self.cursor_x as u32, self.cursor_y as u32] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(&[u8::from(self.blink), self.text_colour, self.back_colour]);
        for c in self.palette {
            out.extend_from_slice(&c.to_le_bytes());
        }
        out.extend_from_slice(&self.text);
        out.extend_from_slice(&self.fg);
        out.extend_from_slice(&self.bg);
        out
    }

    /// Put back a screen [`Terminal::save`] made, if it's this terminal's size. Returns whether it did.
    pub fn load(&mut self, saved: &[u8]) -> bool {
        let n = self.text.len();
        if saved.len() != 16 + 3 + 64 + n * 3 {
            return false;
        }
        let word = |i: usize| u32::from_le_bytes(saved[i * 4..i * 4 + 4].try_into().unwrap());
        if word(0) as usize != self.width || word(1) as usize != self.height {
            return false;
        }
        self.cursor_x = word(2) as i32;
        self.cursor_y = word(3) as i32;
        self.blink = saved[16] != 0;
        self.text_colour = saved[17] & 15;
        self.back_colour = saved[18] & 15;
        for (i, c) in self.palette.iter_mut().enumerate() {
            *c = u32::from_le_bytes(saved[19 + i * 4..23 + i * 4].try_into().unwrap());
        }
        let cells = &saved[83..];
        self.text.copy_from_slice(&cells[..n]);
        self.fg.copy_from_slice(&cells[n..2 * n]);
        self.bg.copy_from_slice(&cells[2 * n..]);
        self.graphics = None;
        self.touch();
        true
    }

    pub fn graphics(&self) -> Option<&Graphics> {
        self.graphics.as_ref()
    }

    pub fn clear_graphics(&mut self) {
        if self.graphics.take().is_some() {
            self.touch();
        }
    }

    /// `display.present(width, height, pixels [, options])` shows an image in place of the text, until
    /// `display.clear()` or the program ends. Pixels are RGBA (four bytes each), or one byte each
    /// indexing `options.palette` (RGB triples, up to 256 colours). `options.aspect` is how wide the
    /// image shows per unit of height (a 320 x 200 frame meant for 4:3 gives 4/3); square pixels
    /// without it.
    pub fn display(&mut self, method: &str, args: Vec<Value>) -> Result<Vec<Value>, String> {
        match method {
            "present" => {
                let mut args = args.into_iter();
                let (Some(width), Some(height), Some(Value::String(pixels))) = (args.next(), args.next(), args.next()) else {
                    return Err("bad arguments (expected width, height and a string of pixels)".into());
                };
                let options = args.next().unwrap_or(Value::Nil);
                let side = |value: &Value, name: &str| {
                    value
                        .as_number()
                        .filter(|&n| n >= 1.0 && n <= MAX_PIXEL_SIDE as f64 && n.fract() == 0.0)
                        .map(|n| n as usize)
                        .ok_or(format!("{name} must be a whole number from 1 to {MAX_PIXEL_SIDE}"))
                };
                let (width, height) = (side(&width, "Width")?, side(&height, "Height")?);
                let palette = match options.field("palette") {
                    None | Some(Value::Nil) => Vec::new(),
                    Some(Value::String(p)) if !p.is_empty() && p.len() % 3 == 0 && p.len() <= MAX_PALETTE_BYTES => p.clone(),
                    Some(_) => return Err("palette must be a string of 1 to 256 RGB triples".into()),
                };
                let aspect = match options.field("aspect") {
                    None | Some(Value::Nil) => 0,
                    Some(Value::Number(a)) if a.is_finite() && *a >= 0.01 && *a <= 100.0 => (a * 1000.0).round() as i32,
                    Some(_) => return Err("aspect must be a number from 0.01 to 100".into()),
                };
                let per_pixel = if palette.is_empty() { 4 } else { 1 };
                let expected = width * height * per_pixel;
                if expected > MAX_PIXEL_BYTES {
                    return Err(format!("Image too large: {expected} bytes of pixels, at most {MAX_PIXEL_BYTES}"));
                }
                if pixels.len() != expected {
                    return Err(format!("Expected {expected} bytes of pixels ({} per pixel), got {}", per_pixel, pixels.len()));
                }
                let same = self.graphics.as_ref().is_some_and(|g| {
                    g.width.0 as usize == width && g.height.0 as usize == height && g.aspect.0 == aspect
                        && *g.pixels.0 == *pixels && *g.palette.0 == *palette
                });
                if !same {
                    self.graphics = Some(Graphics {
                        width: VarInt(width as i32),
                        height: VarInt(height as i32),
                        pixels: Bytes(pixels.into()),
                        palette: Bytes(palette.into()),
                        aspect: VarInt(aspect),
                    });
                    self.touch();
                }
            }
            "clear" => self.clear_graphics(),
            _ => return Err(format!("No such method {method}")),
        }
        Ok(Vec::new())
    }

    /// A row's text, as bytes.
    pub fn line(&self, y: usize) -> &[u8] {
        &self.text[y * self.width..(y + 1) * self.width]
    }
    pub fn line_fg(&self, y: usize) -> &[u8] {
        &self.fg[y * self.width..(y + 1) * self.width]
    }
    pub fn line_bg(&self, y: usize) -> &[u8] {
        &self.bg[y * self.width..(y + 1) * self.width]
    }
    /// The screen as plain text, rows joined by newlines, trailing spaces trimmed (for tests and logs).
    pub fn text_dump(&self) -> String {
        (0..self.height)
            .map(|y| String::from_utf8_lossy(self.line(y)).trim_end().to_string())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Write at the cursor in the current colours and move the cursor past it. No wrapping, as in CC.
    pub fn write(&mut self, s: &[u8]) {
        let fg = vec![self.text_colour; s.len()];
        let bg = vec![self.back_colour; s.len()];
        self.put(s, &fg, &bg);
    }

    /// Write with a colour per character (blit). The three must be the same length.
    pub fn blit(&mut self, text: &[u8], fg: &[u8], bg: &[u8]) -> Result<(), String> {
        if text.len() != fg.len() || text.len() != bg.len() {
            return Err("Arguments must be the same length".into());
        }
        let fg: Option<Vec<u8>> = fg.iter().map(|&c| blit_index(c)).collect();
        let bg: Option<Vec<u8>> = bg.iter().map(|&c| blit_index(c)).collect();
        let (Some(fg), Some(bg)) = (fg, bg) else {
            return Err("Invalid colour in blit".into());
        };
        self.put(text, &fg, &bg);
        Ok(())
    }

    fn put(&mut self, s: &[u8], fg: &[u8], bg: &[u8]) {
        let y = self.cursor_y;
        if y >= 0 && (y as usize) < self.height {
            let row = y as usize * self.width;
            for (i, &c) in s.iter().enumerate() {
                let x = self.cursor_x + i as i32;
                if x >= 0 && (x as usize) < self.width {
                    let at = row + x as usize;
                    // Tabs and control characters show as spaces, as in CC.
                    self.text[at] = if c < 32 { b' ' } else { c };
                    self.fg[at] = fg[i];
                    self.bg[at] = bg[i];
                }
            }
        }
        self.cursor_x += s.len() as i32;
        self.touch();
    }

    pub fn clear(&mut self) {
        self.text.fill(b' ');
        self.fg.fill(self.text_colour);
        self.bg.fill(self.back_colour);
        self.touch();
    }

    pub fn clear_line(&mut self) {
        let y = self.cursor_y;
        if y >= 0 && (y as usize) < self.height {
            let r = y as usize * self.width..(y as usize + 1) * self.width;
            self.text[r.clone()].fill(b' ');
            self.fg[r.clone()].fill(self.text_colour);
            self.bg[r].fill(self.back_colour);
        }
        self.touch();
    }

    /// Move the contents up by `n` rows (down if negative), filling with blanks.
    pub fn scroll(&mut self, n: i32) {
        if n == 0 {
            return;
        }
        let h = self.height as i32;
        let w = self.width;
        let mut text = vec![b' '; w * self.height];
        let mut fg = vec![self.text_colour; w * self.height];
        let mut bg = vec![self.back_colour; w * self.height];
        for y in 0..h {
            let from = y + n;
            if (0..h).contains(&from) {
                let (dst, src) = (y as usize * w, from as usize * w);
                text[dst..dst + w].copy_from_slice(&self.text[src..src + w]);
                fg[dst..dst + w].copy_from_slice(&self.fg[src..src + w]);
                bg[dst..dst + w].copy_from_slice(&self.bg[src..src + w]);
            }
        }
        self.text = text;
        self.fg = fg;
        self.bg = bg;
        self.touch();
    }

    pub fn set_cursor(&mut self, x: i32, y: i32) {
        self.cursor_x = x;
        self.cursor_y = y;
        self.touch();
    }
    pub fn set_blink(&mut self, blink: bool) {
        self.blink = blink;
        self.touch();
    }

    /// Run a `term` method from a guest. Positions are 1-based on the Lua side.
    pub fn call(&mut self, method: &str, args: &[Value]) -> Result<Vec<Value>, String> {
        let num = |i: usize| -> Result<f64, String> {
            args.get(i)
                .and_then(Value::as_number)
                .ok_or_else(|| format!("bad argument #{} (number expected)", i + 1))
        };
        let bytes = |i: usize| -> Result<Vec<u8>, String> {
            match args.get(i) {
                Some(Value::String(b)) => Ok(b.clone()),
                Some(Value::Number(n)) => Ok(Value::Number(*n)
                    .as_number()
                    .map(|n| {
                        if n == n.trunc() {
                            format!("{}", n as i64)
                        } else {
                            format!("{n}")
                        }
                    })
                    .unwrap_or_default()
                    .into_bytes()),
                _ => Err(format!("bad argument #{} (string expected)", i + 1)),
            }
        };
        let colour = |i: usize| -> Result<u8, String> {
            colour_index(num(i)?).ok_or_else(|| format!("bad argument #{} (invalid colour)", i + 1))
        };
        Ok(match method {
            "write" => {
                self.write(&bytes(0)?);
                vec![]
            }
            "blit" => {
                self.blit(&bytes(0)?, &bytes(1)?, &bytes(2)?)?;
                vec![]
            }
            "clear" => {
                self.clear();
                vec![]
            }
            "clearLine" => {
                self.clear_line();
                vec![]
            }
            "scroll" => {
                self.scroll(num(0)? as i32);
                vec![]
            }
            "getCursorPos" => vec![
                Value::from(self.cursor_x + 1),
                Value::from(self.cursor_y + 1),
            ],
            "setCursorPos" => {
                self.set_cursor(num(0)?.floor() as i32 - 1, num(1)?.floor() as i32 - 1);
                vec![]
            }
            "getCursorBlink" => vec![Value::Bool(self.blink)],
            "setCursorBlink" => {
                self.set_blink(args.first().is_some_and(Value::truthy));
                vec![]
            }
            "getSize" => vec![Value::from(self.width), Value::from(self.height)],
            "isColour" | "isColor" => vec![Value::Bool(self.colour)],
            "getTextColour" | "getTextColor" => vec![Value::from(1u32 << self.text_colour)],
            "setTextColour" | "setTextColor" => {
                self.text_colour = colour(0)?;
                vec![]
            }
            "getBackgroundColour" | "getBackgroundColor" => {
                vec![Value::from(1u32 << self.back_colour)]
            }
            "setBackgroundColour" | "setBackgroundColor" => {
                self.back_colour = colour(0)?;
                vec![]
            }
            "getPaletteColour" | "getPaletteColor" => {
                let rgb = self.palette[colour(0)? as usize];
                vec![
                    Value::from(f64::from((rgb >> 16) & 0xFF) / 255.0),
                    Value::from(f64::from((rgb >> 8) & 0xFF) / 255.0),
                    Value::from(f64::from(rgb & 0xFF) / 255.0),
                ]
            }
            "setPaletteColour" | "setPaletteColor" => {
                let i = colour(0)? as usize;
                self.palette[i] = if args.len() == 2 {
                    num(1)? as u32 & 0xFFFFFF
                } else {
                    let c = |v: f64| ((v.clamp(0.0, 1.0) * 255.0).round() as u32) & 0xFF;
                    (c(num(1)?) << 16) | (c(num(2)?) << 8) | c(num(3)?)
                };
                self.touch();
                vec![]
            }
            "getLine" => {
                let y = num(0)? as i64 - 1;
                if y < 0 || y as usize >= self.height {
                    return Err("Line is out of range".into());
                }
                let y = y as usize;
                let hex = |row: &[u8]| -> Vec<u8> {
                    row.iter().map(|&c| b"0123456789abcdef"[c as usize]).collect()
                };
                vec![
                    Value::String(self.line(y).to_vec()),
                    Value::String(hex(self.line_fg(y))),
                    Value::String(hex(self.line_bg(y))),
                ]
            }
            _ => return Err(format!("No such method {method}")),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graphics_validate_and_round_trip_without_changing_text() {
        let mut terminal = Terminal::new(5, 2, true);
        terminal.write(b"shell");
        let rgba = vec![0xa1; 320 * 240 * 4];
        let args = vec![Value::from(320), Value::from(240), Value::String(rgba.clone())];
        terminal.display("present", args.clone()).unwrap();
        let version = terminal.version();
        terminal.display("present", args).unwrap();
        assert_eq!(terminal.version(), version, "the same image again changes nothing");
        assert!(terminal.display("present", vec![Value::from(320), Value::from(241), Value::String(rgba.clone())]).is_err());
        assert!(terminal.display("present", vec![Value::from(1025), Value::from(1), Value::String(vec![0; 4100])]).is_err());
        assert!(terminal.display("present", vec![Value::from(600), Value::from(600), Value::String(vec![0; 600 * 600 * 4])]).is_err(), "over the byte budget");
        let graphics = terminal.graphics().unwrap();
        let encoded = mod_api::encode_payload(graphics, 2 << 20).unwrap();
        assert_eq!(mod_api::decode_payload::<Graphics>(&encoded).unwrap(), *graphics);
        terminal.display("clear", vec![]).unwrap();
        assert!(terminal.graphics().is_none());
        assert_eq!(terminal.line(0), b"shell");
        assert_eq!(terminal.version(), version + 1);
    }

    #[test]
    fn indexed_graphics_take_a_palette_and_an_aspect() {
        let mut terminal = Terminal::new(5, 2, true);
        let options = |palette: &[u8], aspect: f64| {
            Value::Table(vec![(Value::str("palette"), Value::String(palette.to_vec())), (Value::str("aspect"), Value::from(aspect))])
        };
        // 4 x 2 pixels, two colours, shown at 4:3.
        let pixels = vec![0, 1, 0, 1, 1, 0, 1, 7];
        let palette = [255, 0, 0, 0, 0, 255];
        let args = vec![Value::from(4), Value::from(2), Value::String(pixels.clone()), options(&palette, 4.0 / 3.0)];
        terminal.display("present", args).unwrap();
        let g = terminal.graphics().unwrap().clone();
        assert_eq!(g.size(), Some([4, 2]));
        assert_eq!(g.aspect.0, 1333);
        assert!((g.display_ratio() - 1.333).abs() < 1e-6);
        let rgba = g.rgba().unwrap();
        assert_eq!(&rgba[0..8], &[255, 0, 0, 255, 0, 0, 255, 255]);
        assert_eq!(&rgba[28..32], &[0, 0, 0, 255], "an index past the palette is black");
        let encoded = mod_api::encode_payload(&g, 1 << 20).unwrap();
        assert_eq!(mod_api::decode_payload::<Graphics>(&encoded).unwrap(), g);
        // One byte per pixel with a palette; the wrong count is refused.
        let bad = vec![Value::from(4), Value::from(2), Value::String(vec![0; 32]), options(&palette, 1.0)];
        assert!(terminal.display("present", bad).is_err());
        let bad_palette = vec![Value::from(4), Value::from(2), Value::String(pixels), options(&[1, 2], 1.0)];
        assert!(terminal.display("present", bad_palette).is_err());
    }

    #[test]
    fn writes_clip_and_move_the_cursor() {
        let mut t = Terminal::new(5, 2, true);
        t.write(b"hello world");
        assert_eq!(t.line(0), b"hello");
        assert_eq!(t.cursor(), (11, 0));
        t.set_cursor(-2, 1);
        t.write(b"abcd");
        assert_eq!(t.line(1), b"cd   ");
    }

    #[test]
    fn scrolls_up_and_down() {
        let mut t = Terminal::new(3, 3, true);
        for (y, s) in [b"aaa", b"bbb", b"ccc"].iter().enumerate() {
            t.set_cursor(0, y as i32);
            t.write(*s);
        }
        t.scroll(1);
        assert_eq!(t.text_dump(), "bbb\nccc\n");
        t.scroll(-2);
        assert_eq!(t.text_dump(), "\n\nbbb");
    }

    #[test]
    fn blit_checks_lengths_and_colours() {
        let mut t = Terminal::new(4, 1, true);
        assert!(t.blit(b"ab", b"0", b"ff").is_err());
        assert!(t.blit(b"ab", b"0z", b"ff").is_err());
        t.blit(b"ab", b"0e", b"ff").unwrap();
        assert_eq!(t.line_fg(0)[..2], [0, 14]);
        assert_eq!(t.line_bg(0)[..2], [15, 15]);
    }

    #[test]
    fn lua_facing_methods_are_one_based() {
        let mut t = Terminal::new(10, 4, true);
        t.call("setCursorPos", &[Value::from(3), Value::from(2)]).unwrap();
        t.call("write", &[Value::str("x")]).unwrap();
        assert_eq!(t.line(1)[2], b'x');
        let pos = t.call("getCursorPos", &[]).unwrap();
        assert_eq!(pos, vec![Value::from(4), Value::from(2)]);
        t.call("setTextColour", &[Value::from(1 << 14)]).unwrap();
        assert_eq!(t.call("getTextColour", &[]).unwrap(), vec![Value::from(1 << 14)]);
        assert!(t.call("setTextColour", &[Value::from(3)]).is_err());
        let line = t.call("getLine", &[Value::from(2)]).unwrap();
        assert_eq!(line[0].as_bytes().unwrap()[2], b'x');
    }
}
