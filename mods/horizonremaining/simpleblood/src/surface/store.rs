//! `surface/store/*`: blood on blocks in files, a region of 32 by 32 chunks each. The format is
//! the Java mod's own, so its files can be carried over.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

use super::tile::SavedPixels;

const VERSION: i32 = 2;
const MAGIC: &[u8; 4] = b"SBST";
const END: i32 = 0x454E_4421;
const MAX_CHUNKS: usize = 32 * 32;
const MAX_TILES: i32 = 1 << 16;
const MAX_SIDE: i16 = 64;
const MAX_BLOCK_ID: usize = 256;
const FOREVER_BIT: i32 = 1 << 30;

/// A face: its block, side and part, how many pixels it has and what shapes it was made with.
pub type FaceKey = (i64, u8, i32, i16, i16, u8);
/// What a region holds, by chunk.
pub type Chunks = BTreeMap<i64, Vec<SavedTile>>;

/// `SavedTile`
#[derive(Clone, Debug, PartialEq)]
pub struct SavedTile {
    pub pos: i64,
    pub face: u8,
    pub part: i32,
    pub hit_face: u8,
    pub block: String,
    pub centre: [f64; 3],
    pub origin: [f32; 3],
    pub w: f32,
    pub h: f32,
    pub pw: i16,
    pub ph: i16,
    /// [`UNKNOWN_SHAPES`], or [`shapes_of`].
    pub shapes: u8,
    pub pixels: SavedPixels,
}

impl SavedTile {
    pub fn key(&self) -> FaceKey {
        (self.pos, self.face, self.part, self.pw, self.ph, self.shapes)
    }
}

pub const UNKNOWN_SHAPES: u8 = 0;
/// `SavedTile.Where.shapesOf`
pub fn shapes_of(detailed: bool) -> u8 {
    if detailed { 2 } else { 1 }
}

/// Why a file could not be read or written.
#[derive(Debug)]
pub enum Failure {
    /// `UnsupportedStainVersionException`
    Newer(i32),
    /// `CorruptStainFileException`
    Corrupt(String),
    Io(std::io::Error),
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Newer(v) => {
                write!(f, "written by a newer Simple Blood (format {v}, this one reads up to {VERSION})")
            }
            Self::Corrupt(what) => f.write_str(what),
            Self::Io(e) => write!(f, "{e}"),
        }
    }
}

impl From<std::io::Error> for Failure {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

// ---- StainCodec ----

pub fn encode(chunks: &Chunks) -> std::io::Result<Vec<u8>> {
    let mut out: Vec<u8> = Vec::with_capacity(4096);
    out.extend((chunks.len() as i32).to_be_bytes());
    for (key, tiles) in chunks {
        out.extend(key.to_be_bytes());
        out.extend((tiles.len() as i32).to_be_bytes());
        for t in tiles {
            tile_out(&mut out, t);
        }
    }
    out.extend(END.to_be_bytes());
    let mut file = MAGIC.to_vec();
    file.extend(VERSION.to_be_bytes());
    let mut zip = flate2::write::ZlibEncoder::new(file, flate2::Compression::default());
    zip.write_all(&out)?;
    zip.finish()
}

fn tile_out(out: &mut Vec<u8>, t: &SavedTile) {
    out.extend(t.pos.to_be_bytes());
    out.push(t.face);
    out.extend(t.part.to_be_bytes());
    out.push(t.hit_face);
    out.extend((t.block.len() as u16).to_be_bytes());
    out.extend(t.block.as_bytes());
    for c in t.centre {
        out.extend(c.to_be_bytes());
    }
    for c in t.origin.into_iter().chain([t.w, t.h]) {
        out.extend(c.to_be_bytes());
    }
    out.extend(t.pw.to_be_bytes());
    out.extend(t.ph.to_be_bytes());
    out.push(t.shapes);
    let p = &t.pixels;
    out.extend((p.index.len() as i32).to_be_bytes());
    for i in 0..p.index.len() {
        out.extend(p.index[i].to_be_bytes());
        out.extend([p.tone[i], p.depth[i], p.thin[i], p.flags[i]]);
        out.extend(p.rgb[i].to_be_bytes());
        out.extend(p.elapsed[i].to_be_bytes());
        out.extend(p.life[i].to_be_bytes());
    }
}

struct In<'a>(&'a [u8]);

impl In<'_> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N], Failure> {
        let (head, rest) = self.0.split_first_chunk::<N>().ok_or_else(|| Failure::Corrupt("cut short".into()))?;
        self.0 = rest;
        Ok(*head)
    }
    fn byte(&mut self) -> Result<u8, Failure> {
        self.take::<1>().map(|b| b[0])
    }
    fn short(&mut self) -> Result<i16, Failure> {
        self.take().map(i16::from_be_bytes)
    }
    fn int(&mut self) -> Result<i32, Failure> {
        self.take().map(i32::from_be_bytes)
    }
    fn long(&mut self) -> Result<i64, Failure> {
        self.take().map(i64::from_be_bytes)
    }
    fn float(&mut self) -> Result<f32, Failure> {
        self.take().map(f32::from_be_bytes)
    }
    fn double(&mut self) -> Result<f64, Failure> {
        self.take().map(f64::from_be_bytes)
    }
    fn text(&mut self) -> Result<String, Failure> {
        let n = usize::from(u16::from_be_bytes(self.take()?));
        let (head, rest) = self.0.split_at_checked(n).ok_or_else(|| Failure::Corrupt("cut short".into()))?;
        self.0 = rest;
        String::from_utf8(head.to_vec()).map_err(|_| Failure::Corrupt("damaged block id".into()))
    }
}

fn check(ok: bool, what: impl FnOnce() -> String) -> Result<(), Failure> {
    if ok { Ok(()) } else { Err(Failure::Corrupt(format!("bad {}", what()))) }
}

pub fn decode(bytes: &[u8]) -> Result<Chunks, Failure> {
    let mut head = In(bytes);
    let short = |_| Failure::Corrupt("too short for a header".into());
    let magic: [u8; 4] = head.take().map_err(short)?;
    let version = head.int().map_err(short)?;
    if &magic != MAGIC {
        return Err(Failure::Corrupt("not a Simple Blood stain file".into()));
    }
    if version > VERSION {
        return Err(Failure::Newer(version));
    } else if version < 1 {
        return Err(Failure::Corrupt(format!("unknown old version {version}")));
    }
    let mut payload = Vec::new();
    flate2::read::ZlibDecoder::new(head.0).read_to_end(&mut payload).map_err(|e| {
        let cut = e.kind() == ErrorKind::UnexpectedEof;
        Failure::Corrupt(if cut { "cut short" } else { "damaged compression" }.into())
    })?;
    let mut data = In(&payload);
    let n = data.int()?;
    check(n >= 0 && n as usize <= MAX_CHUNKS, || format!("chunk count {n}"))?;
    let mut out = Chunks::new();
    for _ in 0..n {
        let key = data.long()?;
        let tiles = data.int()?;
        check((0..=MAX_TILES).contains(&tiles), || format!("tile count {tiles}"))?;
        let list = (0..tiles).map(|_| tile_in(&mut data, version >= 2)).collect::<Result<_, _>>()?;
        check(out.insert(key, list).is_none(), || "chunk listed twice".into())?;
    }
    check(data.int()? == END, || "no end mark".into())?;
    if !data.0.is_empty() {
        return Err(Failure::Corrupt("data after the end mark".into()));
    }
    Ok(out)
}

fn tile_in(d: &mut In<'_>, has_shapes: bool) -> Result<SavedTile, Failure> {
    let (pos, face, part, hit_face, block) = (d.long()?, d.byte()?, d.int()?, d.byte()?, d.text()?);
    check(face < 6 && hit_face < 6, || format!("face {face}/{hit_face}"))?;
    check(!block.is_empty() && block.len() <= MAX_BLOCK_ID, || "block id".into())?;
    let centre = [d.double()?, d.double()?, d.double()?];
    let origin = [d.float()?, d.float()?, d.float()?];
    let (w, h) = (d.float()?, d.float()?);
    let whole = centre.iter().all(|c| c.is_finite()) && origin.iter().chain([&w, &h]).all(|c| c.is_finite());
    check(whole, || "geometry".into())?;
    let (pw, ph) = (d.short()?, d.short()?);
    check((1..=MAX_SIDE).contains(&pw) && (1..=MAX_SIDE).contains(&ph), || format!("size {pw}x{ph}"))?;
    let shapes = if has_shapes { d.byte()? } else { UNKNOWN_SHAPES };
    check(shapes <= 2, || format!("shapes {shapes}"))?;
    let area = i32::from(pw) * i32::from(ph);
    let n = d.int()?;
    check((0..=area).contains(&n), || format!("pixel count {n}"))?;
    let mut p = SavedPixels::default();
    for _ in 0..n {
        let (index, [tone, depth, thin, flags]) = (d.short()?, d.take::<4>()?);
        let (rgb, elapsed, life) = (d.int()?, d.int()?, d.int()?);
        check((0..area).contains(&i32::from(index)), || format!("pixel index {index}"))?;
        check((1..=3).contains(&tone) && (1..=127).contains(&depth) && thin <= 3, || "pixel values".into())?;
        check(elapsed >= 0 && life & !FOREVER_BIT > 0, || "pixel age".into())?;
        p.index.push(index);
        p.tone.push(tone);
        p.depth.push(depth);
        p.thin.push(thin);
        p.flags.push(flags);
        p.rgb.push(rgb);
        p.elapsed.push(elapsed);
        p.life.push(life);
    }
    Ok(SavedTile { pos, face, part, hit_face, block, centre, origin, w, h, pw, ph, shapes, pixels: p })
}

// ---- StainStore ----

pub fn region_file(root: &Path, world: &str, dimension: &str, [x, z]: [i32; 2]) -> PathBuf {
    root.join(world).join(dimension).join(format!("r.{x}.{z}.bin"))
}

pub fn regions(root: &Path, world: &str, dimension: &str) -> std::io::Result<Vec<[i32; 2]>> {
    let files = match std::fs::read_dir(root.join(world).join(dimension)) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        files => files?,
    };
    let mut out = Vec::new();
    for file in files {
        let name = file?.file_name().to_string_lossy().into_owned();
        let numbers = name.strip_prefix("r.").and_then(|n| n.strip_suffix(".bin")).and_then(|n| n.split_once('.'));
        if let Some((x, z)) = numbers
            && let (Ok(x), Ok(z)) = (x.parse(), z.parse())
        {
            out.push([x, z]);
        }
    }
    Ok(out)
}

pub fn read(file: &Path) -> Result<Chunks, Failure> {
    match std::fs::read(file) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(Chunks::new()),
        bytes => decode(&bytes?),
    }
}

/// `path` with something after its name.
fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(suffix);
    path.with_file_name(name)
}

/// Puts chunks in a file; the name of a damaged one it moved aside.
pub fn update(
    file: &Path,
    replace: Chunks,
    merge: Chunks,
    keep: &HashMap<i64, HashSet<FaceKey>>,
) -> Result<Option<String>, Failure> {
    let mut aside = None;
    let mut chunks = match read(file) {
        Err(Failure::Corrupt(_)) => {
            let bad = beside(file, ".bad");
            std::fs::rename(file, &bad)?;
            aside = bad.file_name().map(|n| n.to_string_lossy().into_owned());
            Chunks::new()
        }
        chunks => chunks?,
    };
    for (chunk, tiles) in replace {
        let old = chunks.remove(&chunk).unwrap_or_default();
        let kept = keep.get(&chunk).map(|keep| old.into_iter().filter(|t| keep.contains(&t.key())).collect());
        let tiles = by_face(kept.unwrap_or_default(), tiles);
        if !tiles.is_empty() {
            chunks.insert(chunk, tiles);
        }
    }
    for (chunk, tiles) in merge {
        if !tiles.is_empty() {
            let mut old = chunks.remove(&chunk).unwrap_or_default();
            for live in tiles {
                match old.iter_mut().find(|t| t.key() == live.key()) {
                    Some(t) => *t = joined(live, &t.pixels),
                    None => old.push(live),
                }
            }
            chunks.insert(chunk, old);
        }
    }
    if chunks.is_empty() {
        match std::fs::remove_file(file) {
            Err(e) if e.kind() != ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
    } else {
        write_atomically(file, &encode(&chunks)?)?;
    }
    Ok(aside)
}

/// The new tiles, and those of the old whose face has none.
fn by_face(mut old: Vec<SavedTile>, new: Vec<SavedTile>) -> Vec<SavedTile> {
    let faces: HashSet<FaceKey> = new.iter().map(SavedTile::key).collect();
    old.retain(|t| !faces.contains(&t.key()));
    old.extend(new);
    old
}

/// The new tile, and what the old one has where the new has nothing.
fn joined(mut live: SavedTile, old: &SavedPixels) -> SavedTile {
    let cells = live.pw as usize * live.ph as usize;
    let mut taken = vec![false; cells];
    let p = &mut live.pixels;
    for &i in &p.index {
        if let Some(cell) = taken.get_mut(i as usize) {
            *cell = true;
        }
    }
    for (k, &i) in old.index.iter().enumerate() {
        if taken.get(i as usize) != Some(&false) {
            continue;
        }
        taken[i as usize] = true;
        p.index.push(i);
        p.tone.push(old.tone[k]);
        p.depth.push(old.depth[k]);
        p.thin.push(old.thin[k]);
        p.flags.push(old.flags[k]);
        p.rgb.push(old.rgb[k]);
        p.elapsed.push(old.elapsed[k]);
        p.life.push(old.life[k]);
    }
    live
}

// ---- StainStore.OtherSizes ----

const OTHER_SIZES_FILE: &str = "other-pixel-sizes.txt";

/// Is saved blood of another pixel size resized? Else it is kept in its file.
pub fn resizes(root: &Path) -> bool {
    std::fs::read_to_string(root.join(OTHER_SIZES_FILE)).is_ok_and(|s| s.trim().eq_ignore_ascii_case("resize"))
}
pub fn set_resizes(root: &Path, resize: bool) -> std::io::Result<()> {
    write_atomically(&root.join(OTHER_SIZES_FILE), if resize { b"resize" } else { b"keep" })
}

// ---- PixelResampler ----

/// The same blood on a grid of another size.
pub fn resample(p: &SavedPixels, (from_w, from_h): (i32, i32), (to_w, to_h): (i32, i32), mix: impl Fn(i32, i32, f32) -> i32) -> SavedPixels {
    const PAINTED_SHARE: f64 = 0.5;
    const SAME_SHARE: f64 = 1.0e-9;
    const MAX_DEPTH: i64 = 6;
    if (from_w, from_h) == (to_w, to_h) {
        return p.clone();
    }
    let mut at: Vec<Option<usize>> = vec![None; (from_w * from_h) as usize];
    for (k, &i) in p.index.iter().enumerate() {
        if let Some(cell) = at.get_mut(i as usize) {
            *cell = Some(k);
        }
    }
    // `Math.round`
    let round = |v: f64| (v + 0.5).floor() as i64;
    let (sx, sy) = (f64::from(from_w) / f64::from(to_w), f64::from(from_h) / f64::from(to_h));
    let half = PAINTED_SHARE * sx * sy;
    let mut out = SavedPixels::default();
    for (tx, ty) in (0..to_h).flat_map(|ty| (0..to_w).map(move |tx| (tx, ty))) {
        let (x0, x1) = (f64::from(tx) * sx, f64::from(tx + 1) * sx);
        let (y0, y1) = (f64::from(ty) * sy, f64::from(ty + 1) * sy);
        let (mut covered, mut units, mut depths, mut ages) = (0.0f64, 0.0f64, 0.0, 0.0);
        let (mut best, mut colour): (Option<(usize, f64)>, i32) = (None, 0);
        for y in y0.floor() as i32..from_h.min(y1.ceil() as i32) {
            let oy = y1.min(f64::from(y + 1)) - y0.max(f64::from(y));
            if oy <= 0.0 {
                continue;
            }
            for x in x0.floor() as i32..from_w.min(x1.ceil() as i32) {
                let ox = x1.min(f64::from(x + 1)) - x0.max(f64::from(x));
                let Some(k) = at[(y * from_w + x) as usize].filter(|_| ox > 0.0) else { continue };
                let share = ox * oy;
                let brought = share * f64::from(p.depth[k]);
                covered += share;
                depths += brought;
                ages += share * f64::from(p.elapsed[k]);
                if units == 0.0 {
                    colour = p.rgb[k];
                } else if colour != p.rgb[k] {
                    colour = mix(colour, p.rgb[k], (brought / (units + brought)) as f32);
                }
                units += brought;
                if best.is_none_or(|(b, most)| share > most || share == most && p.depth[k] > p.depth[b]) {
                    best = Some((k, share));
                }
            }
        }
        let Some((k, _)) = best.filter(|_| covered >= half - SAME_SHARE) else { continue };
        if covered <= half + SAME_SHARE && (tx + ty) & 1 != 0 {
            continue;
        }
        out.index.push((ty * to_w + tx) as i16);
        out.tone.push(p.tone[k]);
        out.depth.push(round(depths / covered).clamp(1, MAX_DEPTH) as u8);
        out.thin.push(p.thin[k]);
        out.flags.push(p.flags[k]);
        out.rgb.push(colour);
        out.elapsed.push(round(ages / covered).min(i64::from(i32::MAX)) as i32);
        out.life.push(p.life[k]);
    }
    out
}

fn write_atomically(file: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let temporary = beside(file, ".tmp");
    std::fs::write(&temporary, bytes)?;
    std::fs::rename(&temporary, file)
}

/// Deletes the saved blood of a world.
pub fn wipe(root: &Path, world: &str) -> std::io::Result<()> {
    match std::fs::remove_dir_all(root.join(world)) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        done => done,
    }
}

// ---- StainWorldKey ----

pub fn singleplayer(folder: &str) -> String {
    format!("world-{}", safe(folder.trim()))
}

pub fn server(address: &str) -> String {
    format!("server-{}", safe(&normalise(address)))
}

pub fn dimension(id: &str) -> String {
    safe(&id.trim().to_lowercase())
}

fn normalise(address: &str) -> String {
    let a = address.trim().to_lowercase();
    let (mut host, mut port) = (a.as_str(), None);
    if let Some(rest) = a.strip_prefix('[') {
        if let Some((inside, after)) = rest.split_once(']').filter(|(inside, _)| !inside.is_empty()) {
            host = inside;
            port = after.strip_prefix(':');
        }
    } else if let Some((h, p)) = a.split_once(':').filter(|(_, p)| !p.contains(':')) {
        (host, port) = (h, Some(p));
    }
    let host = host.trim_end_matches('.');
    match port.filter(|p| !p.is_empty() && *p != "25565") {
        Some(port) => format!("{host}:{port}"),
        None => host.to_owned(),
    }
}

fn safe(raw: &str) -> String {
    let mut out = String::new();
    for c in raw.encode_utf16().take(40) {
        let c = char::from_u32(c.into()).unwrap_or('_').to_ascii_lowercase();
        let ok = c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_' || c == '.' && !out.is_empty();
        out.push(if ok { c } else { '_' });
    }
    if out.is_empty() {
        out.push('_');
    }
    let hash = raw.bytes().fold(0x811C_9DC5u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193));
    format!("{out}-{hash:08x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tile(part: i32) -> SavedTile {
        let pixels = SavedPixels {
            index: vec![3, 9],
            tone: vec![1, 3],
            depth: vec![1, 4],
            thin: vec![0, 2],
            flags: vec![0, 1],
            rgb: vec![0x8A_0A0A, -1],
            elapsed: vec![0, 700],
            life: vec![1200, FOREVER_BIT | 1200],
        };
        SavedTile {
            pos: -42,
            face: 1,
            part,
            hit_face: 1,
            block: "minecraft:stone".into(),
            centre: [0.5, 64.0, -3.5],
            origin: [0.0, 64.0, -4.0],
            w: 1.0,
            h: 1.0,
            pw: 16,
            ph: 16,
            shapes: 2,
            pixels,
        }
    }

    #[test]
    fn files_hold_what_was_put_in() {
        let file = std::env::temp_dir().join(format!("simpleblood-test-{}", std::process::id())).join("r.0.-1.bin");
        let one = Chunks::from([(7, vec![tile(0)])]);
        assert!(update(&file, one.clone(), Chunks::new(), &HashMap::new()).unwrap().is_none());
        assert_eq!(read(&file).unwrap(), one);
        update(&file, Chunks::new(), Chunks::from([(7, vec![tile(1)])]), &HashMap::new()).unwrap();
        assert_eq!(read(&file).unwrap()[&7].len(), 2);
        // what lies there already stays under what is new
        let mut more = tile(1);
        more.pixels = SavedPixels { index: vec![9, 11], rgb: vec![7, 8], ..more.pixels };
        update(&file, Chunks::new(), Chunks::from([(7, vec![more])]), &HashMap::new()).unwrap();
        let read_back = &read(&file).unwrap()[&7][1].pixels;
        assert_eq!((&read_back.index, &read_back.rgb), (&vec![9, 11, 3], &vec![7, 8, 0x8A_0A0A]));
        std::fs::write(&file, b"SBST\0\0\0\x01rubbish").unwrap();
        assert_eq!(update(&file, one, Chunks::new(), &HashMap::new()).unwrap().as_deref(), Some("r.0.-1.bin.bad"));
        update(&file, Chunks::from([(7, vec![])]), Chunks::new(), &HashMap::new()).unwrap();
        assert!(!file.exists());
        std::fs::remove_dir_all(file.parent().unwrap()).unwrap();
    }

    #[test]
    fn blood_is_resized() {
        let whole = SavedPixels {
            index: (0..64).collect(),
            tone: vec![1; 64],
            depth: vec![3; 64],
            thin: vec![0; 64],
            flags: vec![0; 64],
            rgb: vec![5; 64],
            elapsed: vec![40; 64],
            life: vec![100; 64],
        };
        let finer = resample(&whole, (8, 8), (16, 16), |a, _, _| a);
        assert_eq!((finer.index.len(), finer.depth[9], finer.elapsed[9]), (256, 3, 40));
        assert_eq!(resample(&finer, (16, 16), (8, 8), |a, _, _| a), whole);
        // half covered cells are painted by turns
        let half = SavedPixels { index: (0..64).map(|i| i * 4).collect(), ..whole };
        assert_eq!(resample(&half, (16, 16), (8, 8), |a, _, _| a).index.len(), 16);
    }

    #[test]
    fn worlds_have_names_of_their_own() {
        assert_eq!(server("Play.Example.org.:25565"), server("play.example.org"));
        assert_ne!(server("play.example.org:25566"), server("play.example.org"));
        assert!(singleplayer("New World").starts_with("world-new_world-"));
        assert_eq!(normalise("[::1]:25566"), "::1:25566");
        assert_eq!(normalise("::1"), "::1");
    }
}
