// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The player's own picture on the monitor: a PNG, GIF or JPG made into pixel art of a few colours,
//! and the copy of it in the mod's folder.
use super::{BAYER, Canvas, H, W, mix};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, OnceLock},
};

/// Its name in the settings file.
pub const ID: &str = "own";
/// The files that can be one.
pub const KINDS: [&str; 4] = ["png", "gif", "jpg", "jpeg"];

const MAX_BYTES: u64 = 8 << 20;
const MAX_FRAMES: usize = 300;
const MAX_SIDE: usize = 8192;
const MAX_PIXELS: usize = 16_000_000;
const COLOURS: usize = 32;
const PIXELS: usize = (W * H) as usize;
/// Behind what can be seen through.
const BACKDROP: u32 = 0x14_141C;
const DITHER: f32 = 34.0;

/// Why a picture can't be used; its text is `wallpaper.error.` and this.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Lost {
    TooBig,
    TooLarge,
    Unreadable,
    Missing,
}

impl Lost {
    pub fn text(self) -> String {
        crate::lang::tr(match self {
            Self::TooBig => "wallpaper.error.too_big",
            Self::TooLarge => "wallpaper.error.too_large",
            Self::Unreadable => "wallpaper.error.unreadable",
            Self::Missing => "wallpaper.error.missing",
        })
    }
}

/// Reads a PNG into its size and its pixels, four bytes each.
type ReadPng = fn(&[u8]) -> Option<(u32, u32, Vec<u8>)>;

static PNG: OnceLock<ReadPng> = OnceLock::new();

/// Takes the game's way to read a PNG.
pub fn use_png(read: ReadPng) {
    let _ = PNG.set(read);
}

/// The picture's frames in its few colours, and how many milliseconds each stays.
#[derive(Debug)]
pub struct Picture {
    palette: Vec<u32>,
    frames: Vec<Vec<u8>>,
    delays: Vec<u64>,
}

impl Picture {
    fn frame_at(&self, millis: u64) -> usize {
        let mut left = millis % self.delays.iter().sum::<u64>().max(1);
        for (i, delay) in self.delays.iter().enumerate() {
            if left < *delay {
                return i;
            }
            left -= delay;
        }
        self.frames.len() - 1
    }
    pub fn draw(&self, time: f32) -> Canvas {
        let frame = &self.frames[self.frame_at((time * 1000.0) as u64)];
        Canvas(frame.iter().map(|i| self.palette[*i as usize]).collect())
    }
}

/// A frame at its own size, 0xRRGGBB.
struct Frame {
    w: usize,
    h: usize,
    rgb: Vec<u32>,
}

fn check_size(w: usize, h: usize) -> Result<(), Lost> {
    if w == 0 || h == 0 {
        return Err(Lost::Unreadable);
    }
    if w > MAX_SIDE || h > MAX_SIDE || w * h > MAX_PIXELS { Err(Lost::TooLarge) } else { Ok(()) }
}

fn load(file: &Path) -> Result<Picture, Lost> {
    if std::fs::metadata(file).map_err(|_| Lost::Missing)?.len() > MAX_BYTES {
        return Err(Lost::TooBig);
    }
    read(&std::fs::read(file).map_err(|_| Lost::Unreadable)?)
}

/// Its kind is told by how the file begins, whatever its name says.
fn read(bytes: &[u8]) -> Result<Picture, Lost> {
    let (frames, delays) = if bytes.starts_with(b"GIF8") {
        read_gif(bytes)?
    } else {
        let frame = if bytes.starts_with(b"\x89PNG") { read_png(bytes)? } else { read_jpeg(bytes)? };
        (vec![reduce(&frame)], vec![100])
    };
    Ok(quantize(&frames, delays))
}

fn read_png(bytes: &[u8]) -> Result<Frame, Lost> {
    // The size comes first, so a picture too large isn't unpacked.
    let side = |at: usize| bytes.get(at..at + 4).and_then(|b| b.try_into().ok()).map(u32::from_be_bytes);
    let (w, h) = side(16).zip(side(20)).ok_or(Lost::Unreadable)?;
    check_size(w as usize, h as usize)?;
    let (w, h, rgba) = PNG.get().and_then(|read| read(bytes)).ok_or(Lost::Unreadable)?;
    let rgb = rgba.as_chunks::<4>().0.iter().map(|&[r, g, b, a]| {
        let color = u32::from_be_bytes([0, r, g, b]);
        if a == 255 { color } else { mix(BACKDROP, color, f32::from(a) / 255.0) }
    });
    Ok(Frame { w: w as usize, h: h as usize, rgb: rgb.collect() })
}

fn read_jpeg(bytes: &[u8]) -> Result<Frame, Lost> {
    use zune_jpeg::{JpegDecoder, zune_core::{colorspace::ColorSpace, options::DecoderOptions}};
    let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGB);
    let mut decoder = JpegDecoder::new_with_options(bytes, options);
    decoder.decode_headers().map_err(|_| Lost::Unreadable)?;
    let (w, h) = decoder.dimensions().ok_or(Lost::Unreadable)?;
    check_size(w, h)?;
    let pixels = decoder.decode().map_err(|_| Lost::Unreadable)?;
    let rgb: Vec<_> = pixels.as_chunks::<3>().0.iter().map(|&[r, g, b]| u32::from_be_bytes([0, r, g, b])).collect();
    if rgb.len() == w * h { Ok(Frame { w, h, rgb }) } else { Err(Lost::Unreadable) }
}

/// Every frame as it is seen, so with what the ones before it left there.
fn read_gif(bytes: &[u8]) -> Result<(Vec<Vec<u32>>, Vec<u64>), Lost> {
    use gif::DisposalMethod::{Background, Previous};
    const SEEN: u32 = 0xFF00_0000;
    let mut options = gif::DecodeOptions::new();
    options.set_color_output(gif::ColorOutput::RGBA);
    let mut decoder = options.read_info(bytes).map_err(|_| Lost::Unreadable)?;
    let (w, h) = (usize::from(decoder.width()), usize::from(decoder.height()));
    check_size(w, h)?;
    let mut canvas = vec![0_u32; w * h];
    let (mut frames, mut delays) = (Vec::new(), Vec::new());
    while frames.len() < MAX_FRAMES {
        let frame = match decoder.read_next_frame() {
            Ok(Some(frame)) => frame,
            Ok(None) => break,
            // What a cut off file has until there is still a picture.
            Err(_) if !frames.is_empty() => break,
            Err(_) => return Err(Lost::Unreadable),
        };
        let kept = (frame.dispose == Previous).then(|| canvas.clone());
        let [left, top, fw, fh] = [frame.left, frame.top, frame.width, frame.height].map(usize::from);
        // Each of its pixels on the canvas, and the pixel's place there.
        let places = (0..fw * fh).map(|i| (left + i % fw, top + i / fw)).map(|(x, y)| (x < w && y < h).then_some(y * w + x));
        for (at, &[r, g, b, a]) in places.clone().zip(frame.buffer.as_chunks::<4>().0) {
            if let Some(at) = at.filter(|_| a >= 128) {
                canvas[at] = SEEN | u32::from_be_bytes([0, r, g, b]);
            }
        }
        let rgb = canvas.iter().map(|c| if *c == 0 { BACKDROP } else { c & 0xFF_FFFF }).collect();
        frames.push(reduce(&Frame { w, h, rgb }));
        let delay = u64::from(frame.delay) * 10;
        delays.push(if delay < 20 { 100 } else { delay });
        if frame.dispose == Background {
            places.flatten().for_each(|at| canvas[at] = 0);
        }
        if let Some(kept) = kept {
            canvas = kept;
        }
    }
    if frames.is_empty() { Err(Lost::Unreadable) } else { Ok((frames, delays)) }
}

/// The middle of a frame at the wallpaper's size, which it fills.
fn reduce(frame: &Frame) -> Vec<u32> {
    let (w, h) = (frame.w as f32, frame.h as f32);
    let scale = (W as f32 / w).max(H as f32 / h);
    let [crop_x, crop_y] = [(w - W as f32 / scale) / 2.0, (h - H as f32 / scale) / 2.0];
    let places = (0..H).flat_map(|y| (0..W).map(move |x| (x as f32, y as f32)));
    if scale < 1.0 {
        // The pixels that one of the wallpaper's is made of.
        let part = |at: f32, crop: f32, most: usize| {
            let from = (at / scale + crop).floor().max(0.0) as usize;
            let to = ((at + 1.0) / scale + crop).ceil() as usize;
            from..to.max(from + 1).min(most)
        };
        places.map(|(x, y)| frame.average(part(x, crop_x, frame.w), part(y, crop_y, frame.h))).collect()
    } else {
        places.map(|(x, y)| frame.between((x + 0.5) / scale + crop_x - 0.5, (y + 0.5) / scale + crop_y - 0.5)).collect()
    }
}

impl Frame {
    fn average(&self, xs: std::ops::Range<usize>, ys: std::ops::Range<usize>) -> u32 {
        let count = (xs.len() * ys.len()).max(1) as u64;
        average(ys.flat_map(|y| &self.rgb[y * self.w + xs.start..y * self.w + xs.end]), count)
    }
    fn between(&self, x: f32, y: f32) -> u32 {
        let (x0, y0) = (x.floor(), y.floor());
        let at = |x: f32, y: f32| {
            let [x, y] = [(x, self.w), (y, self.h)].map(|(v, most)| v.clamp(0.0, (most - 1) as f32) as usize);
            self.rgb[y * self.w + x]
        };
        let row = |y: f32| mix(at(x0, y), at(x0 + 1.0, y), x - x0);
        mix(row(y0), row(y0 + 1.0), y - y0)
    }
}

fn part(color: u32, shift: u32) -> u32 {
    color >> shift & 0xFF
}

fn average<'a>(colors: impl Iterator<Item = &'a u32>, count: u64) -> u32 {
    let sum = colors.fold([0_u64; 3], |sum, c| [0, 1, 2].map(|i| sum[i] + u64::from(part(*c, 16 - 8 * i as u32))));
    let [r, g, b] = sum.map(|v| (v / count) as u32);
    r << 16 | g << 8 | b
}

/// Gives the frames their few colours, the ones between them as patterns of dots.
fn quantize(frames: &[Vec<u32>], delays: Vec<u64>) -> Picture {
    let stride = (frames.len() * PIXELS / 150_000).max(1);
    let samples = frames.iter().enumerate().flat_map(|(f, frame)| frame.iter().skip(f * 7 % stride).step_by(stride));
    let palette = palette(samples.copied().collect(), COLOURS);
    // The nearest colour for each of 32 steps of red, green and blue.
    let nearest: Vec<u8> = (0..1 << 15).map(|key| closest(&palette, [10, 5, 0].map(|s| (key >> s & 31) * 8 + 4))).collect();
    let pixel = |(i, c): (usize, &u32)| {
        let bayer = BAYER[i / W as usize % 4 * 4 + i % W as usize % 4] as f32;
        let push = ((bayer + 0.5) / 16.0 - 0.5) * DITHER;
        let [r, g, b] = [16, 8, 0].map(|shift| (part(*c, shift) as f32 + push).clamp(0.0, 255.0) as usize >> 3);
        nearest[r << 10 | g << 5 | b]
    };
    let frames = frames.iter().map(|frame| frame.iter().enumerate().map(pixel).collect()).collect();
    Picture { palette, frames, delays }
}

fn closest(palette: &[u32], [r, g, b]: [i32; 3]) -> u8 {
    let far = |c: u32| {
        let [r, g, b] = [part(c, 16) as i32 - r, part(c, 8) as i32 - g, part(c, 0) as i32 - b];
        2 * r * r + 4 * g * g + 3 * b * b
    };
    (0..palette.len()).min_by_key(|&i| far(palette[i])).unwrap_or(0) as u8
}

/// At most `count` colours that stand for all of these: the box round them is cut in two at its
/// middle colour, then whichever box is the widest.
fn palette(mut colors: Vec<u32>, count: usize) -> Vec<u32> {
    /// The widest of red, green and blue: how far it is to be cut, and where it is in a colour.
    fn widest(colors: &[u32]) -> (u32, u32) {
        let range = |shift: u32| {
            let parts = colors.iter().map(|c| part(*c, shift));
            parts.clone().max().unwrap_or(0) - parts.min().unwrap_or(0)
        };
        let [r, g, b] = [16, 8, 0].map(range);
        let (range, shift, weight) = if r >= g && r >= b { (r, 16, 2) } else if g >= b { (g, 8, 3) } else { (b, 0, 2) };
        (if range == 0 { 0 } else { range * weight * 4 + colors.len().min(1 << 20) as u32 / 4096 }, shift)
    }
    if colors.is_empty() {
        return vec![0];
    }
    // Each box's place among the colours, with how much it needs a cut.
    let mut boxes = vec![(0..colors.len(), widest(&colors))];
    while boxes.len() < count {
        let Some(best) = (0..boxes.len()).rev().max_by_key(|&i| boxes[i].1.0).filter(|&i| boxes[i].1.0 > 0) else { break };
        let (place, (_, shift)) = boxes[best].clone();
        colors[place.clone()].sort_unstable_by_key(|c| (part(*c, shift), *c));
        let middle = place.start.midpoint(place.end);
        let halves = [place.start..middle, middle..place.end].map(|half| (half.clone(), widest(&colors[half])));
        let [first, second] = halves;
        boxes[best] = first;
        boxes.push(second);
    }
    let mut out = Vec::new();
    for (place, _) in boxes {
        let color = average(colors[place.clone()].iter(), place.len() as u64);
        if !out.contains(&color) {
            out.push(color);
        }
    }
    out
}

/// The picture there is, and what is done about one.
#[derive(Default)]
struct Store {
    /// Whether the mod's folder has been looked into.
    looked: bool,
    picture: Option<Arc<Picture>>,
    busy: bool,
    error: Option<Lost>,
    /// Goes up when the picture is removed, so one that is still being read isn't kept.
    round: u32,
}

static STORE: Mutex<Store> =
    Mutex::new(Store { looked: false, picture: None, busy: false, error: None, round: 0 });

fn store() -> MutexGuard<'static, Store> {
    STORE.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn picture() -> Option<Arc<Picture>> {
    store().picture.clone()
}
pub fn is_busy() -> bool {
    store().busy
}
pub fn error() -> Option<Lost> {
    store().error
}

fn folder() -> Option<PathBuf> {
    Some(crate::skins::folder()?.join("wallpaper"))
}

fn kind(path: &Path) -> Option<&'static str> {
    let ending = path.extension()?.to_str()?.to_lowercase();
    KINDS.into_iter().find(|kind| *kind == ending)
}

pub fn is_picture(path: &Path) -> bool {
    kind(path).is_some()
}

/// Reads the copy in the mod's folder, once.
pub fn look() {
    let Some(folder) = folder() else { return };
    if std::mem::replace(&mut store().looked, true) {
        return;
    }
    let files = KINDS.map(|kind| folder.join(format!("{ID}.{kind}")));
    if let Some(file) = files.into_iter().find(|file| file.is_file()) {
        start(file, None);
    }
}

/// Takes a file as the player's picture and puts it on the monitor.
pub fn take(file: PathBuf) {
    store().looked = true;
    let folder = folder();
    start(file, folder);
}

/// Reads a picture beside the game; one from elsewhere is copied into `folder`.
fn start(file: PathBuf, folder: Option<PathBuf>) {
    let mut now = store();
    if std::mem::replace(&mut now.busy, true) {
        return;
    }
    now.error = None;
    let round = now.round;
    drop(now);
    std::thread::spawn(move || {
        let read = if is_picture(&file) { load(&file) } else { Err(Lost::Unreadable) };
        let mut store = store();
        store.busy = false;
        if store.round != round {
            return;
        }
        let kept = read.and_then(|picture| match &folder {
            Some(folder) => keep(&file, folder).map(|()| picture).map_err(|e| {
                eprintln!("dreamsmenu: the wallpaper can't be kept: {e}");
                Lost::Unreadable
            }),
            None => Ok(picture),
        });
        match kept {
            Ok(picture) => {
                store.picture = Some(Arc::new(picture));
                if folder.is_some() {
                    crate::config::set(|c| ID.clone_into(&mut c.wallpaper));
                }
            }
            Err(lost) => {
                eprintln!("dreamsmenu: a file can't be the wallpaper: {lost:?}");
                store.error = Some(lost);
            }
        }
    });
}

/// Puts a copy in place of the one before it.
fn keep(file: &Path, folder: &Path) -> std::io::Result<()> {
    let name = format!("{ID}.{}", kind(file).unwrap_or(KINDS[0]));
    std::fs::create_dir_all(folder)?;
    let fresh = folder.join(format!("{name}.tmp"));
    std::fs::copy(file, &fresh)?;
    forget(folder, &[&name, &format!("{name}.tmp")]);
    std::fs::rename(fresh, folder.join(name))
}

/// Removes the copies in the mod's folder, but not `but`.
fn forget(folder: &Path, but: &[&str]) {
    let names = KINDS.iter().flat_map(|kind| [format!("{ID}.{kind}"), format!("{ID}.{kind}.tmp")]);
    for name in names.filter(|name| !but.contains(&name.as_str())) {
        match std::fs::remove_file(folder.join(&name)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => eprintln!("dreamsmenu: {name} can't be removed: {e}"),
            _ => {}
        }
    }
}

/// Forgets the picture and its copy.
pub fn remove() {
    let mut store = store();
    (store.looked, store.picture, store.error) = (true, None, None);
    store.round += 1;
    if let Some(folder) = folder() {
        forget(&folder, &[]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(w: usize, h: usize, color: impl Fn(usize, usize) -> u32) -> Frame {
        Frame { w, h, rgb: (0..w * h).map(|i| color(i % w, i / w)).collect() }
    }

    #[test]
    fn a_picture_fills_the_monitor_from_its_middle() {
        let tall = reduce(&frame(480, 1000, |_, y| if (365..635).contains(&y) { 0x10_2030 } else { 0xFF_FFFF }));
        assert!(tall.iter().all(|c| *c == 0x10_2030));
        let small = reduce(&frame(16, 9, |x, _| if x < 8 { 0 } else { 0xFF_FFFF }));
        assert_eq!((small[0], small[239], small.len()), (0, 0xFF_FFFF, PIXELS));
        assert_eq!(reduce(&frame(1, 1, |_, _| 0x12_3456)), vec![0x12_3456; PIXELS]);
    }

    #[test]
    fn few_colours_stay_as_they_are() {
        let colors = [0xFF_0000, 0x00_FF00, 0x00_00FF];
        let mut found = palette((0..999).map(|i| colors[i % 3]).collect(), COLOURS);
        found.sort_unstable();
        assert_eq!(found, [0x00_00FF, 0x00_FF00, 0xFF_0000]);
        assert_eq!(palette((0..=0xFF).map(|v| v << 16 | v << 8 | v).collect(), COLOURS).len(), COLOURS);
    }

    #[test]
    fn a_gif_moves() {
        let mut bytes = Vec::new();
        {
            let mut encoder = gif::Encoder::new(&mut bytes, 2, 1, &[255, 0, 0, 0, 0, 255]).unwrap();
            for (left, color, dispose) in [(0, 0, gif::DisposalMethod::Keep), (1, 1, gif::DisposalMethod::Previous), (0, 1, gif::DisposalMethod::Any)] {
                let frame = gif::Frame { left, width: 1, height: 1, buffer: vec![color].into(), delay: 5, dispose, ..Default::default() };
                encoder.write_frame(&frame).unwrap();
            }
        }
        let picture = read(&bytes).unwrap();
        assert_eq!((picture.frames.len(), &picture.delays[..]), (3, &[50, 50, 50][..]));
        assert_eq!([0, 49, 50, 100, 149, 150].map(|t| picture.frame_at(t)), [0, 0, 1, 2, 2, 0]);
        let ends = |time: f32| [0, 239].map(|i| picture.draw(time).0[i]);
        let same = |a: u32, b: u32| [16, 8, 0].iter().all(|s| part(a, *s).abs_diff(part(b, *s)) < 24);
        let shown = [ends(0.0), ends(0.06), ends(0.11)];
        for (now, wanted) in shown.iter().zip([[0xFF_0000, BACKDROP], [0xFF_0000, 0x00_00FF], [0x00_00FF, BACKDROP]]) {
            assert!(same(now[0], wanted[0]) && same(now[1], wanted[1]), "{shown:06x?}");
        }
    }

    #[test]
    fn what_is_no_picture_is_refused() {
        assert_eq!(read(b"hello").unwrap_err(), Lost::Unreadable);
        assert_eq!(read(b"GIF89a").unwrap_err(), Lost::Unreadable);
        let mut huge = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        huge.extend([0, 0, 0x40, 0, 0, 0, 0, 1]);
        assert_eq!(read(&huge).unwrap_err(), Lost::TooLarge);
        assert_eq!(load(Path::new("/no/such/file.png")).unwrap_err(), Lost::Missing);
        assert!(is_picture(Path::new("a.JPEG")) && !is_picture(Path::new("a.bmp")));
    }
}
