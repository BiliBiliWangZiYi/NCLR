// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! Reads Ogg Vorbis files (Vorbis I specification, floor type 1), a packet at a time.
use std::{f32::consts::PI, sync::Arc};

/// Bits, the lowest of each byte first.
struct Bits<'a> {
    data: &'a [u8],
    at: usize,
}

impl Bits<'_> {
    /// Up to 32 bits; none past the end.
    fn get(&mut self, n: u32) -> Option<u32> {
        if self.at + n as usize > self.data.len() * 8 {
            self.at = self.data.len() * 8;
            return None;
        }
        let value = self.peek(n);
        self.at += n as usize;
        Some(value)
    }
    fn flag(&mut self) -> Option<bool> {
        self.get(1).map(|b| b != 0)
    }
    /// The next bits, with zeros past the end.
    fn peek(&self, n: u32) -> u32 {
        let byte = self.at / 8;
        let window: u64 = (0..5).map(|i| u64::from(self.data.get(byte + i).copied().unwrap_or(0)) << (8 * i)).sum();
        (window >> (self.at % 8) & ((1_u64 << n) - 1)) as u32
    }
}

fn ilog(v: u32) -> u32 {
    32 - v.leading_zeros()
}

/// The most bits looked up at once in a codebook.
const QUICK: u32 = 9;

struct Codebook {
    dimensions: usize,
    /// For the next bits: an entry and its length, or length 0 for a longer one.
    quick: Vec<(u32, u8)>,
    /// Longer ones: the bits, their count and the entry.
    long: Vec<(u32, u8, u32)>,
    /// The values of each entry; empty for a book without them.
    values: Vec<f32>,
}

impl Codebook {
    fn read(b: &mut Bits<'_>) -> Option<Self> {
        if b.get(24)? != 0x56_4342 {
            return None;
        }
        let dimensions = b.get(16)? as usize;
        let entries = b.get(24)? as usize;
        let mut lengths = vec![0_u8; entries];
        if b.flag()? {
            let mut length = b.get(5)? + 1;
            let mut at = 0;
            while at < entries {
                let n = b.get(ilog((entries - at) as u32))? as usize;
                lengths.get_mut(at..at + n)?.fill(length as u8);
                (at, length) = (at + n, length + 1);
            }
        } else {
            let sparse = b.flag()?;
            for length in &mut lengths {
                if !sparse || b.flag()? {
                    *length = b.get(5)? as u8 + 1;
                }
            }
        }
        let mut book = Self { dimensions, quick: vec![(0, 0); 1 << QUICK], long: Vec::new(), values: Vec::new() };
        book.build(&lengths)?;
        let lookup = b.get(4)?;
        if lookup > 2 {
            return None;
        }
        if lookup > 0 {
            let least = float(b.get(32)?);
            let step = float(b.get(32)?);
            let bits = b.get(4)? + 1;
            let adds = b.flag()?;
            let count = if lookup == 1 {
                (0_usize..).take_while(|n| n.checked_pow(dimensions as u32).is_some_and(|p| p <= entries)).last()?
            } else {
                entries * dimensions
            };
            let numbers: Option<Vec<f32>> = (0..count).map(|_| b.get(bits).map(|v| v as f32)).collect();
            let numbers = numbers?;
            book.values.reserve(entries * dimensions);
            for entry in 0..entries {
                let (mut last, mut divisor) = (0.0, 1);
                for d in 0..dimensions {
                    let i = if lookup == 1 { entry / divisor % count } else { entry * dimensions + d };
                    let value = numbers[i] * step + least + last;
                    if adds {
                        last = value;
                    }
                    if lookup == 1 {
                        divisor *= count;
                    }
                    book.values.push(value);
                }
            }
        }
        Some(book)
    }

    /// Gives each entry the lowest free code of its length.
    fn build(&mut self, lengths: &[u8]) -> Option<()> {
        let mut free = [0_u32; 33];
        let mut first = true;
        for (entry, &length) in lengths.iter().enumerate().filter(|(_, l)| **l > 0) {
            let code = if first {
                first = false;
                for i in 1..=length {
                    free[usize::from(i)] = 1 << (32 - i);
                }
                0
            } else {
                let z = (1..=length).rev().find(|&i| free[usize::from(i)] != 0)?;
                let code = free[usize::from(z)];
                free[usize::from(z)] = 0;
                for i in z + 1..=length {
                    free[usize::from(i)] = code + (1 << (32 - i));
                }
                code
            };
            let code = code.reverse_bits();
            if u32::from(length) <= QUICK {
                for i in (code as usize..1 << QUICK).step_by(1 << length) {
                    self.quick[i] = (entry as u32, length);
                }
            } else {
                self.long.push((code, length, entry as u32));
            }
        }
        self.long.sort_by_key(|l| l.1);
        Some(())
    }

    fn entry(&self, b: &mut Bits<'_>) -> Option<usize> {
        let (entry, length) = self.quick[b.peek(QUICK) as usize];
        if length > 0 {
            b.get(u32::from(length))?;
            return Some(entry as usize);
        }
        let next = b.peek(32);
        let hit = self.long.iter().find(|(code, length, _)| (next ^ code) & (u32::MAX >> (32 - length)) == 0)?;
        b.get(u32::from(hit.1))?;
        Some(hit.2 as usize)
    }

    fn vector(&self, b: &mut Bits<'_>) -> Option<&[f32]> {
        let at = self.entry(b)? * self.dimensions;
        self.values.get(at..at + self.dimensions)
    }
}

/// The format's own way to write numbers.
fn float(v: u32) -> f32 {
    let mantissa = f64::from(v & 0x1F_FFFF);
    let value = mantissa * 2.0_f64.powi((v >> 21 & 0x3FF) as i32 - 788);
    (if v >> 31 != 0 { -value } else { value }) as f32
}

struct Class {
    dimensions: usize,
    subclasses: u32,
    master: usize,
    books: Vec<Option<usize>>,
}

struct Floor {
    partitions: Vec<usize>,
    classes: Vec<Class>,
    multiplier: usize,
    xs: Vec<u32>,
    /// The places in `xs`, from the lowest.
    order: Vec<usize>,
}

impl Floor {
    fn read(b: &mut Bits<'_>) -> Option<Self> {
        if b.get(16)? != 1 {
            return None;
        }
        let partitions: Vec<usize> = (0..b.get(5)?).map(|_| b.get(4).map(|v| v as usize)).collect::<Option<_>>()?;
        let count = partitions.iter().max().map_or(0, |m| m + 1);
        let mut classes = Vec::new();
        for _ in 0..count {
            let dimensions = b.get(3)? as usize + 1;
            let subclasses = b.get(2)?;
            let master = if subclasses > 0 { b.get(8)? as usize } else { 0 };
            let books = (0..1 << subclasses).map(|_| b.get(8).map(|v| (v as usize).checked_sub(1))).collect::<Option<_>>()?;
            classes.push(Class { dimensions, subclasses, master, books });
        }
        let multiplier = b.get(2)? as usize + 1;
        let bits = b.get(4)?;
        let mut xs = vec![0, 1 << bits];
        for &p in &partitions {
            for _ in 0..classes[p].dimensions {
                xs.push(b.get(bits)?);
            }
        }
        let mut order: Vec<usize> = (0..xs.len()).collect();
        order.sort_by_key(|&i| xs[i]);
        Some(Self { partitions, classes, multiplier, xs, order })
    }

    /// The curve's heights as they are written, or nothing for silence.
    fn heights(&self, b: &mut Bits<'_>, books: &[Codebook]) -> Option<Vec<i32>> {
        if !b.flag()? {
            return None;
        }
        let bits = ilog(self.range() as u32 - 1);
        let mut ys = vec![b.get(bits)? as i32, b.get(bits)? as i32];
        for &p in &self.partitions {
            let class = &self.classes[p];
            let mut which = if class.subclasses > 0 { books.get(class.master)?.entry(b)? } else { 0 };
            for _ in 0..class.dimensions {
                let book = class.books[which & ((1 << class.subclasses) - 1)];
                which >>= class.subclasses;
                ys.push(match book {
                    Some(book) => books.get(book)?.entry(b)? as i32,
                    None => 0,
                });
            }
        }
        Some(ys)
    }

    fn range(&self) -> i32 {
        [256, 128, 86, 64][self.multiplier - 1]
    }

    /// Multiplies `out` by the curve.
    fn apply(&self, written: &[i32], out: &mut [f32]) {
        let line = |x0: i32, y0: i32, x1: i32, y1: i32, x: i32| {
            let off = (y1 - y0).abs() * (x - x0) / (x1 - x0);
            if y1 < y0 { y0 - off } else { y0 + off }
        };
        let xs = &self.xs;
        let mut ys = written[..2].to_vec();
        let mut used = vec![true; 2];
        for i in 2..xs.len() {
            let low = (0..i).filter(|&j| xs[j] < xs[i]).max_by_key(|&j| xs[j]).unwrap_or(0);
            let high = (0..i).filter(|&j| xs[j] > xs[i]).min_by_key(|&j| xs[j]).unwrap_or(1);
            let guess = line(xs[low] as i32, ys[low], xs[high] as i32, ys[high], xs[i] as i32);
            let value = written[i];
            let above = self.range() - guess;
            let room = above.min(guess) * 2;
            used.push(value != 0);
            if value == 0 {
                ys.push(guess);
                continue;
            }
            used[low] = true;
            used[high] = true;
            ys.push(if value >= room {
                if above > guess { value } else { guess - value + above - 1 }
            } else if value % 2 == 1 {
                guess - (value + 1) / 2
            } else {
                guess + value / 2
            });
        }
        let mut from = (0, ys[self.order[0]] * self.multiplier as i32);
        for &i in &self.order[1..] {
            if !used[i] {
                continue;
            }
            let to = (xs[i] as i32, ys[i] * self.multiplier as i32);
            draw(from, to, out);
            from = to;
        }
        for v in out.iter_mut().skip(from.0 as usize) {
            *v *= loudness(from.1);
        }
    }
}

/// The step `y` of 256 even steps in loudness.
fn loudness(y: i32) -> f32 {
    // From 1.0649863e-07 up to 1.
    (1.064_986_3e-7_f64.powf(f64::from(255 - y.clamp(0, 255)) / 255.0)) as f32
}

/// A line of whole steps, as the format wants it drawn.
fn draw((x0, y0): (i32, i32), (x1, y1): (i32, i32), out: &mut [f32]) {
    let (dy, adx) = (y1 - y0, x1 - x0);
    let base = dy / adx;
    let ady = dy.abs() - base.abs() * adx;
    let step = if dy < 0 { base - 1 } else { base + 1 };
    let (mut y, mut error) = (y0, 0);
    for x in x0..x1.min(out.len() as i32) {
        if x > x0 {
            error += ady;
            if error >= adx {
                error -= adx;
                y += step;
            } else {
                y += base;
            }
        }
        out[x as usize] *= loudness(y);
    }
}

struct Residue {
    kind: u32,
    begin: usize,
    end: usize,
    size: usize,
    classbook: usize,
    /// The book of each class in each of the eight passes.
    books: Vec<[Option<usize>; 8]>,
}

impl Residue {
    fn read(b: &mut Bits<'_>) -> Option<Self> {
        let kind = b.get(16)?;
        let (begin, end) = (b.get(24)? as usize, b.get(24)? as usize);
        let size = b.get(24)? as usize + 1;
        let classes = b.get(6)? + 1;
        let classbook = b.get(8)? as usize;
        let mut passes = Vec::new();
        for _ in 0..classes {
            let low = b.get(3)?;
            passes.push(if b.flag()? { b.get(5)? << 3 | low } else { low });
        }
        let mut books = Vec::new();
        for used in passes {
            let mut row = [None; 8];
            for (pass, book) in row.iter_mut().enumerate() {
                if used >> pass & 1 != 0 {
                    *book = Some(b.get(8)? as usize);
                }
            }
            books.push(row);
        }
        (kind <= 2).then_some(Self { kind, begin, end, size, classbook, books })
    }

    /// Adds what is written to those of `out` that are wanted. The end of the packet may come at any time.
    fn decode(&self, b: &mut Bits<'_>, books: &[Codebook], out: &mut [&mut Vec<f32>], wanted: &[bool]) -> Option<()> {
        if self.kind == 2 {
            if !wanted.contains(&true) {
                return Some(());
            }
            let channels = out.len();
            let mut all = vec![0.0; out[0].len() * channels];
            let _ = self.vectors(b, books, &mut [&mut all], &[true]);
            for (i, v) in all.into_iter().enumerate() {
                out[i % channels][i / channels] += v;
            }
            return Some(());
        }
        self.vectors(b, books, out, wanted)
    }

    fn vectors(&self, b: &mut Bits<'_>, books: &[Codebook], out: &mut [&mut Vec<f32>], wanted: &[bool]) -> Option<()> {
        let length = out.first()?.len();
        let (begin, end) = (self.begin.min(length), self.end.min(length));
        let classbook = books.get(self.classbook)?;
        let per_word = classbook.dimensions;
        let parts = (end - begin) / self.size;
        let mut classes = vec![vec![0; parts + per_word]; out.len()];
        for pass in 0..8 {
            let mut part = 0;
            while part < parts {
                if pass == 0 {
                    for (classes, _) in classes.iter_mut().zip(wanted).filter(|(_, w)| **w) {
                        let mut word = classbook.entry(b)?;
                        for i in (0..per_word).rev() {
                            classes[part + i] = word % self.books.len();
                            word /= self.books.len();
                        }
                    }
                }
                for _ in 0..per_word {
                    if part >= parts {
                        break;
                    }
                    for (c, out) in out.iter_mut().enumerate().filter(|(c, _)| wanted[*c]) {
                        let Some(book) = self.books[classes[c][part]][pass] else { continue };
                        let at = begin + part * self.size;
                        self.partition(b, books.get(book)?, &mut out[at..at + self.size])?;
                    }
                    part += 1;
                }
            }
        }
        Some(())
    }

    fn partition(&self, b: &mut Bits<'_>, book: &Codebook, out: &mut [f32]) -> Option<()> {
        if self.kind == 0 {
            let step = out.len() / book.dimensions;
            for i in 0..step {
                for (d, v) in book.vector(b)?.iter().enumerate() {
                    out[i + d * step] += v;
                }
            }
        } else {
            for out in out.chunks_mut(book.dimensions) {
                out.iter_mut().zip(book.vector(b)?).for_each(|(o, v)| *o += v);
            }
        }
        Some(())
    }
}

struct Mapping {
    coupling: Vec<[usize; 2]>,
    /// Each channel's part.
    mux: Vec<usize>,
    /// The parts' floors and residues.
    parts: Vec<[usize; 2]>,
}

impl Mapping {
    fn read(b: &mut Bits<'_>, channels: usize) -> Option<Self> {
        if b.get(16)? != 0 {
            return None;
        }
        let count = if b.flag()? { b.get(4)? + 1 } else { 1 };
        let mut coupling = Vec::new();
        if b.flag()? {
            let bits = ilog(channels as u32 - 1);
            for _ in 0..=b.get(8)? {
                let pair = [b.get(bits)? as usize, b.get(bits)? as usize];
                if pair[0] == pair[1] || pair.iter().any(|&c| c >= channels) {
                    return None;
                }
                coupling.push(pair);
            }
        }
        b.get(2)?;
        let mut mux = vec![0; channels];
        if count > 1 {
            for part in &mut mux {
                *part = b.get(4)? as usize;
            }
        }
        let mut parts = Vec::new();
        for _ in 0..count {
            b.get(8)?;
            parts.push([b.get(8)? as usize, b.get(8)? as usize]);
        }
        mux.iter().all(|&m| m < parts.len()).then_some(Self { coupling, mux, parts })
    }
}

/// Turns pitches back into samples, for one block size.
struct Mdct {
    n: usize,
    twiddle: Vec<[f32; 2]>,
    turns: Vec<[f32; 2]>,
}

fn times([a, b]: [f32; 2], [c, d]: [f32; 2]) -> [f32; 2] {
    [a * c - b * d, a * d + b * c]
}

impl Mdct {
    fn new(n: usize) -> Self {
        let turn = |a: f64| [a.cos() as f32, a.sin() as f32];
        let whole = std::f64::consts::TAU;
        Self {
            n,
            twiddle: (0..n / 4).map(|k| turn(whole * (k as f64 + 0.125) / n as f64)).collect(),
            turns: (0..n / 8).map(|k| turn(whole * k as f64 / (n / 4) as f64)).collect(),
        }
    }

    /// `n / 2` pitches to `n` samples.
    fn run(&self, x: &[f32]) -> Vec<f32> {
        let (n, m) = (self.n, self.n / 4);
        let bits = m.ilog2();
        let mut z = vec![[0.0; 2]; m];
        for k in 0..m {
            let to = if bits == 0 { 0 } else { k.reverse_bits() >> (usize::BITS - bits) };
            z[to] = times([x[n / 2 - 1 - 2 * k], x[2 * k]], self.twiddle[k]);
        }
        let mut half = 1;
        while half < m {
            for block in z.chunks_mut(half * 2) {
                let (a, b) = block.split_at_mut(half);
                for (i, (a, b)) in a.iter_mut().zip(b).enumerate() {
                    let t = times(*b, self.turns[i * (m / 2 / half)]);
                    *b = [a[0] - t[0], a[1] - t[1]];
                    *a = [a[0] + t[0], a[1] + t[1]];
                }
            }
            half *= 2;
        }
        // The middle half of the samples; the rest mirrors it.
        let mut middle = vec![0.0; n / 2];
        for (k, z) in z.iter().enumerate() {
            let [re, im] = times(*z, self.twiddle[k]);
            middle[2 * k] = re;
            middle[n / 2 - 1 - 2 * k] = -im;
        }
        (0..n)
            .map(|i| match i {
                _ if i < n / 4 => -middle[n / 4 - 1 - i],
                _ if i < 3 * n / 4 => middle[i - n / 4],
                _ => middle[5 * n / 4 - 1 - i],
            })
            .collect()
    }
}

struct Setup {
    books: Vec<Codebook>,
    floors: Vec<Floor>,
    residues: Vec<Residue>,
    mappings: Vec<Mapping>,
    /// Whether a mode has the long blocks, and its mapping.
    modes: Vec<(bool, usize)>,
}

impl Setup {
    fn read(packet: &[u8], channels: usize) -> Option<Self> {
        let mut b = Bits { data: packet.strip_prefix(b"\x05vorbis")?, at: 0 };
        let books = (0..=b.get(8)?).map(|_| Codebook::read(&mut b)).collect::<Option<Vec<_>>>()?;
        for _ in 0..=b.get(6)? {
            b.get(16)?;
        }
        let floors = (0..=b.get(6)?).map(|_| Floor::read(&mut b)).collect::<Option<Vec<_>>>()?;
        let residues = (0..=b.get(6)?).map(|_| Residue::read(&mut b)).collect::<Option<Vec<_>>>()?;
        let mappings = (0..=b.get(6)?).map(|_| Mapping::read(&mut b, channels)).collect::<Option<Vec<_>>>()?;
        let mut modes = Vec::new();
        for _ in 0..=b.get(6)? {
            let long = b.flag()?;
            b.get(32)?;
            modes.push((long, b.get(8)? as usize));
        }
        let whole = modes.iter().all(|m| m.1 < mappings.len())
            && mappings.iter().flat_map(|m| &m.parts).all(|p| p[0] < floors.len() && p[1] < residues.len());
        whole.then_some(Self { books, floors, residues, mappings, modes })
    }
}

pub struct Decoder {
    file: Arc<[u8]>,
    pub channels: usize,
    pub rate: u32,
    /// How many moments the file says it has.
    pub length: u64,
    setup: Setup,
    blocks: [Mdct; 2],
    /// The first page with sound, the one being read, and the pieces of it that are left.
    start: usize,
    page: usize,
    pieces: std::vec::IntoIter<(std::ops::Range<usize>, bool)>,
    /// The end of the last block, which goes over into the next.
    before: Option<Vec<Vec<f32>>>,
    made: u64,
}

/// A page's pieces of packets, whether each ends its packet, its position and where the next page is.
type Page = (Vec<(std::ops::Range<usize>, bool)>, u64, usize);

fn page(file: &[u8], at: usize) -> Option<Page> {
    let head = file.get(at..at + 27).filter(|h| h.starts_with(b"OggS"))?;
    let position = u64::from_le_bytes(head[6..14].try_into().ok()?);
    let lengths = file.get(at + 27..at + 27 + usize::from(head[26]))?;
    let mut from = at + 27 + lengths.len();
    let (mut pieces, mut to) = (Vec::new(), from);
    for (i, &n) in lengths.iter().enumerate() {
        to += usize::from(n);
        if n < 255 || i + 1 == lengths.len() {
            pieces.push((from..to, n < 255));
            from = to;
        }
    }
    (to <= file.len()).then_some((pieces, position, to))
}

impl Decoder {
    pub fn new(file: Arc<[u8]>) -> Option<Self> {
        let mut length = 0;
        let mut at = 0;
        while let Some((_, position, next)) = page(&file, at) {
            if position != u64::MAX {
                length = position;
            }
            at = next;
        }
        let mut packets = Packets { file: &file, page: 0, pieces: Vec::new().into_iter() };
        let head = packets.next()?;
        let mut b = Bits { data: head.strip_prefix(b"\x01vorbis")?, at: 0 };
        let (version, channels, rate) = (b.get(32)?, b.get(8)? as usize, b.get(32)?);
        b.at += 96;
        let sizes = [b.get(4)?, b.get(4)?];
        if version != 0 || !matches!(channels, 1 | 2) || rate == 0 || sizes.iter().any(|s| !(6..=13).contains(s)) {
            return None;
        }
        packets.next()?;
        let setup = Setup::read(&packets.next()?, channels)?;
        // Sound begins on a page of its own.
        let start = packets.page;
        let blocks = sizes.map(|s| Mdct::new(1 << s));
        Some(Self {
            file,
            channels,
            rate,
            length,
            setup,
            blocks,
            start,
            page: start,
            pieces: Vec::new().into_iter(),
            before: None,
            made: 0,
        })
    }

    pub fn rewind(&mut self) {
        (self.page, self.pieces) = (self.start, Vec::new().into_iter());
        (self.before, self.made) = (None, 0);
    }

    /// The next samples, those of one moment beside each other; none at the end.
    pub fn next(&mut self) -> Option<Vec<f32>> {
        loop {
            let pieces = std::mem::replace(&mut self.pieces, Vec::new().into_iter());
            let mut packets = Packets { file: &self.file, page: self.page, pieces };
            let packet = packets.next();
            (self.page, self.pieces) = (packets.page, packets.pieces);
            let Some(mut out) = self.block(&packet?) else { continue };
            let left = self.length.saturating_sub(self.made) as usize * self.channels;
            out.truncate(left);
            self.made += (out.len() / self.channels) as u64;
            if left == 0 {
                return None;
            }
            if !out.is_empty() {
                return Some(out);
            }
        }
    }

    fn block(&mut self, packet: &[u8]) -> Option<Vec<f32>> {
        let mut b = Bits { data: packet, at: 0 };
        if b.flag()? {
            return None;
        }
        let setup = &self.setup;
        let &(long, mapping) = setup.modes.get(b.get(ilog(setup.modes.len() as u32 - 1))? as usize)?;
        // Whether the blocks beside a long one are long too.
        let beside = if long { [b.flag()?, b.flag()?] } else { [false; 2] };
        let mdct = &self.blocks[usize::from(long)];
        let n = mdct.n;
        let mapping = &setup.mappings[mapping];
        let floors: Vec<_> = mapping
            .mux
            .iter()
            .map(|&part| {
                let floor = &setup.floors[mapping.parts[part][0]];
                floor.heights(&mut b, &setup.books).map(|h| (floor, h))
            })
            .collect();
        let mut wanted: Vec<bool> = floors.iter().map(Option::is_some).collect();
        for pair in &mapping.coupling {
            if pair.iter().any(|&c| wanted[c]) {
                pair.iter().for_each(|&c| wanted[c] = true);
            }
        }
        let mut spectra = vec![vec![0.0; n / 2]; self.channels];
        for (i, part) in mapping.parts.iter().enumerate() {
            let own = |c: usize| mapping.mux[c] == i;
            let wanted: Vec<bool> = (0..self.channels).filter(|&c| own(c)).map(|c| wanted[c]).collect();
            let mut out: Vec<_> = spectra.iter_mut().enumerate().filter(|(c, _)| own(*c)).map(|(_, s)| s).collect();
            if !out.is_empty() {
                let _ = setup.residues[part[1]].decode(&mut b, &setup.books, &mut out, &wanted);
            }
        }
        for &[magnitude, angle] in mapping.coupling.iter().rev() {
            for i in 0..n / 2 {
                let (m, a) = (spectra[magnitude][i], spectra[angle][i]);
                let (m2, a2) = match (m > 0.0, a > 0.0) {
                    (true, true) => (m, m - a),
                    (true, false) => (m + a, m),
                    (false, true) => (m, m + a),
                    (false, false) => (m - a, m),
                };
                (spectra[magnitude][i], spectra[angle][i]) = (m2, a2);
            }
        }
        let short = self.blocks[0].n;
        let slopes = beside.map(|long| if long { n } else { short.min(n) });
        let mut made = Vec::new();
        for (floor, mut spectrum) in floors.into_iter().zip(spectra) {
            made.push(match floor {
                Some((floor, heights)) => {
                    floor.apply(&heights, &mut spectrum);
                    let mut samples = mdct.run(&spectrum);
                    window(&mut samples, slopes);
                    samples
                }
                None => vec![0.0; n],
            });
        }
        // The middle of the last block to the middle of this one.
        let ends: Vec<_> = made.iter().map(|s| s[n / 2..].to_vec()).collect();
        let before = self.before.replace(ends)?;
        let old = before[0].len();
        let count = (old + n / 2) / 2;
        let mut out = vec![0.0; count * self.channels];
        for (c, (before, made)) in before.iter().zip(&made).enumerate() {
            for i in 0..count {
                let from_old = before.get(i).copied().unwrap_or(0.0);
                let from_new = (i + n / 2).checked_sub(count).map_or(0.0, |at| made[at]);
                out[i * self.channels + c] = from_old + from_new;
            }
        }
        Some(out)
    }
}

/// Fades a block in and out over slopes of these blocks' halves.
fn window(samples: &mut [f32], [left, right]: [usize; 2]) {
    let n = samples.len();
    let slope = |i: usize, size: usize| {
        let s = ((i as f32 + 0.5) / size as f32 * PI).sin();
        (PI / 2.0 * s * s).sin()
    };
    let start = n / 4 - left / 4;
    samples[..start].fill(0.0);
    for i in 0..left / 2 {
        samples[start + i] *= slope(i, left);
    }
    let start = 3 * n / 4 - right / 4;
    for i in 0..right / 2 {
        samples[start + i] *= slope(right / 2 - 1 - i, right);
    }
    samples[start + right / 2..].fill(0.0);
}

struct Packets<'a> {
    file: &'a [u8],
    page: usize,
    pieces: std::vec::IntoIter<(std::ops::Range<usize>, bool)>,
}

impl Packets<'_> {
    fn next(&mut self) -> Option<Vec<u8>> {
        let mut packet = Vec::new();
        loop {
            let Some((range, whole)) = self.pieces.next() else {
                let (pieces, _, next) = page(self.file, self.page)?;
                (self.pieces, self.page) = (pieces.into_iter(), next);
                continue;
            };
            packet.extend_from_slice(&self.file[range]);
            if whole {
                return Some(packet);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turns_pitches_into_samples() {
        let n = 64;
        let x: Vec<f32> = (0..n / 2).map(|i| ((i * i) as f32 * 0.37).sin()).collect();
        let quick = Mdct::new(n).run(&x);
        for (i, quick) in quick.iter().enumerate() {
            let slow: f32 = x
                .iter()
                .enumerate()
                .map(|(k, x)| x * (PI / 2.0 / n as f32 * (2 * i + 1 + n / 2) as f32 * (2 * k + 1) as f32).cos())
                .sum();
            assert!((slow - quick).abs() < 1.0e-3, "{i}: {slow} {quick}");
        }
    }
}
