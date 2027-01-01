//! The fonts of this computer under the names people know them by.
use std::collections::BTreeMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

/// Own letters made of squares: they stay sharp at any size.
pub const BLOCKY: &str = "Block letters";
/// The same, three blocks wide and five high.
pub const TINY: &str = "Tiny block letters";
const SANS: &str = "Builtin sans";
const MONO: &str = "Builtin mono";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Blocks,
    Sans,
    Serif,
    Mono,
    Hand,
    Fancy,
    /// Signs, and letters of other scripts than ours.
    Other,
}
impl Kind {
    pub const ALL: [(Option<Kind>, &'static str); 8] = [(None, "All"), (Some(Kind::Blocks), "Blocks"), (Some(Kind::Sans), "Plain"), (Some(Kind::Serif), "Serif"), (Some(Kind::Mono), "Even width"), (Some(Kind::Hand), "Handwriting"), (Some(Kind::Fancy), "Fancy"), (Some(Kind::Other), "Other")];
    /// By what the font says of itself, else by its name.
    fn of(name: &str, os2: &[u8]) -> Self {
        let name = name.to_lowercase();
        let has = |all: &[&str]| all.iter().any(|w| name.contains(w));
        let (class, panose) = (os2.get(30).copied().unwrap_or(0), os2.get(32..42).unwrap_or(&[0; 10]));
        // Bit 0 of the scripts it is made for: ours.
        let ours = os2.len() < 46 || long(os2, 42) & 1 == 1 || long(os2, 42) == 0;
        if class == 12 || panose[0] == 5 || !ours || has(&["dingbat", "symbol", "emoji", "braille", "ornament", "webdings", "wingdings", "last resort"]) {
            Kind::Other
        } else if panose[0] == 2 && panose[3] == 9 || has(&["mono", "courier", "consol", "menlo", "monaco", "typewriter"]) {
            Kind::Mono
        } else if class == 10 || panose[0] == 3 || has(&["script", "hand", "chalk", "brush", "marker", "zapfino", "noteworthy", "snell", "savoye", "comic"]) {
            Kind::Hand
        } else if class == 9 || panose[0] == 4 || has(&["impact", "phosphate", "papyrus", "herculanum", "copperplate", "rockwell", "stencil", "party", "luminari", "trattatello"]) {
            Kind::Fancy
        } else if (1..=7).contains(&class) || panose[0] == 2 && (2..=10).contains(&panose[1]) || has(&["serif", "times", "georgia", "garamond", "baskerville", "didot", "palatino", "bodoni", "hoefler", "cochin"]) && !has(&["sans"]) {
            Kind::Serif
        } else {
            Kind::Sans
        }
    }
}
/// A font with its bold, italic and other faces.
pub struct Family {
    pub name: String,
    pub kind: Kind,
    /// What each is called in the family, and its full name; the plain one first.
    pub faces: Vec<(String, String)>,
}
/// What a file says about one of its fonts.
#[derive(Default, Debug, PartialEq)]
struct Said {
    full: String,
    family: String,
    face: String,
    weight: usize,
    os2: Vec<u8>,
}
/// One file may hold many fonts.
type Place = (PathBuf, u32);
pub struct All {
    pub families: Vec<Family>,
    places: BTreeMap<String, Place>,
    /// When something was last put into the own folder.
    own: Option<SystemTime>,
}
/// One of the letters made of squares, which have no file.
pub fn own(font: &str) -> bool {
    [BLOCKY, TINY].contains(&font)
}
/// Fonts put here are found too.
pub fn folder() -> PathBuf {
    crate::editor::config::dir().join("fonts")
}
fn changed() -> Option<SystemTime> {
    std::fs::metadata(folder()).and_then(|m| m.modified()).ok()
}
static ALL: Mutex<Option<Arc<All>>> = Mutex::new(None);
/// The fonts, read once and again when the own folder has changed.
pub fn all() -> Arc<All> {
    let mut all = ALL.lock().unwrap_or_else(|e| e.into_inner());
    let own = changed();
    if let Some(a) = all.as_ref().filter(|a| a.own == own) {
        return a.clone();
    }
    let new = Arc::new(read(own));
    *all = Some(new.clone());
    new
}
/// Kinds of files that hold fonts.
pub const ENDS: [&str; 3] = ["ttf", "otf", "ttc"];
fn read(own: Option<SystemTime>) -> All {
    let mut folders = vec![folder(), "/System/Library/Fonts".into(), "/System/Library/Fonts/Supplemental".into(), "/Library/Fonts".into(), "/usr/share/fonts/truetype".into(), "C:\\Windows\\Fonts".into()];
    folders.extend(std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Fonts")));
    let mut places = BTreeMap::new();
    // By family: its kind, and its faces with what they are sorted by.
    let mut families: BTreeMap<String, (Kind, Vec<(bool, usize, String, String)>)> = BTreeMap::new();
    for file in folders.iter().filter_map(|f| std::fs::read_dir(f).ok()).flatten().flatten().map(|f| f.path()) {
        if !file.extension().is_some_and(|e| ENDS.contains(&e.to_string_lossy().to_lowercase().as_str())) {
            continue;
        }
        // Names with a dot are the system's own, not meant to be chosen.
        for (i, s) in said_in(&file).unwrap_or_default().into_iter().enumerate().filter(|n| !n.1.full.is_empty() && !n.1.full.starts_with('.') && !n.1.family.starts_with('.')) {
            if places.contains_key(&s.full) {
                continue;
            }
            places.insert(s.full.clone(), (file.clone(), i as u32));
            let face = if s.face.is_empty() { "Regular".to_owned() } else { s.face };
            let slanted = ["italic", "oblique"].iter().any(|w| face.to_lowercase().contains(w));
            // The usual weight first, then the others by how far they are from it.
            let kind = Kind::of(&s.family, &s.os2);
            families.entry(s.family).or_insert_with(|| (kind, Vec::new())).1.push((slanted, s.weight.abs_diff(400), face, s.full));
        }
    }
    let one = |name: &str, kind| Family { name: name.into(), kind, faces: vec![("Regular".into(), name.into())] };
    let built = [one(BLOCKY, Kind::Blocks), one(TINY, Kind::Blocks), one(SANS, Kind::Sans), one(MONO, Kind::Mono)];
    let found = families.into_iter().map(|(name, (kind, mut faces))| {
        faces.sort();
        Family { name, kind, faces: faces.into_iter().map(|f| (f.2, f.3)).collect() }
    });
    All { families: built.into_iter().chain(found).collect(), places, own }
}
impl All {
    /// The family a font belongs to, and which of its faces it is.
    pub fn find(&self, full: &str) -> Option<(usize, usize)> {
        self.families.iter().enumerate().find_map(|(i, f)| Some((i, f.faces.iter().position(|a| a.1 == full)?)))
    }
}
/// Copies a font file to the own folder; the full name of the first font in it.
pub fn add(file: &Path) -> Result<String, String> {
    let named = |f: &Path| said_in(f).ok().and_then(|all| all.into_iter().map(|s| s.full).find(|n| !n.is_empty() && !n.starts_with('.')));
    let name = named(file).ok_or("This file holds no font that can be read. Take a .ttf or .otf file.")?;
    if all().find(&name).is_none() {
        let to = folder().join(file.file_name().unwrap_or_default());
        std::fs::create_dir_all(folder()).and_then(|()| std::fs::copy(file, &to)).map_err(|e| format!("The font cannot be copied: {e}"))?;
        // Read anew, even if the clock has not moved on since the last time.
        *ALL.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
    Ok(name)
}
/// The file of a font and which one in it; [`BLOCKY`] and [`TINY`] have none.
pub fn data(name: &str) -> Result<(Arc<Vec<u8>>, u32), String> {
    match name {
        SANS => Ok((Arc::new(epaint_default_fonts::UBUNTU_LIGHT.to_vec()), 0)),
        MONO => Ok((Arc::new(epaint_default_fonts::HACK_REGULAR.to_vec()), 0)),
        _ => {
            // Older presets have the name of the file.
            let all = all();
            let file = || all.places.values().find(|p| p.0.file_stem().is_some_and(|s| s.to_string_lossy() == name));
            let (path, i) = all.places.get(name).or_else(file).ok_or_else(|| format!("This computer has no font {name}. Choose another one."))?;
            Ok((Arc::new(std::fs::read(path).map_err(|e| format!("{name}: {e}"))?), *i))
        }
    }
}
/// What the fonts in a file say of themselves. Reads only the tables with that: some files are huge.
fn said_in(path: &Path) -> std::io::Result<Vec<Said>> {
    let mut f = std::fs::File::open(path)?;
    let mut read = |at: u64, len: usize| {
        let mut b = vec![0; len.min(1 << 20)];
        f.seek(SeekFrom::Start(at))?;
        f.read_exact(&mut b)?;
        Ok::<_, std::io::Error>(b)
    };
    let head = read(0, 12)?;
    let starts = if head.starts_with(b"ttcf") {
        let n = long(&head, 8).min(256) as usize;
        let all = read(12, n * 4)?;
        (0..n).map(|i| long(&all, i * 4)).collect()
    } else {
        vec![0]
    };
    let mut one = |start: u32| {
        let start = u64::from(start);
        let count = short(&read(start, 12)?, 4);
        let tables = read(start + 12, count * 16)?;
        let mut table = |tag: &[u8]| tables.chunks_exact(16).find(|t| t.starts_with(tag)).and_then(|t| read(u64::from(long(t, 8)), long(t, 12) as usize).ok()).unwrap_or_default();
        let (names, os2) = (table(b"name"), table(b"OS/2"));
        let full = plain(name_of(&names, 4).unwrap_or_default());
        // The names of large families have numbers of their own.
        let family = name_of(&names, 16).or_else(|| name_of(&names, 1)).unwrap_or_else(|| full.clone());
        let face = name_of(&names, 17).or_else(|| name_of(&names, 2)).unwrap_or_default();
        Ok::<_, std::io::Error>(Said { full, family, face, weight: short(&os2, 4), os2 })
    };
    // A broken one keeps its place, so that the others keep their numbers.
    Ok(starts.into_iter().map(|s| one(s).unwrap_or_default()).collect())
}
fn short(b: &[u8], at: usize) -> usize {
    b.get(at..at + 2).map_or(0, |b| usize::from(u16::from_be_bytes([b[0], b[1]])))
}
fn long(b: &[u8], at: usize) -> u32 {
    b.get(at..at + 4).map_or(0, |b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}
/// Name number `which` from a table with names, such as "Helvetica Neue Bold": the English one if
/// there are several.
fn name_of(table: &[u8], which: usize) -> Option<String> {
    let text = short(table, 4);
    let records = table.get(6..)?.chunks_exact(12).take(short(table, 2)).filter(|r| short(r, 6) == which);
    let (_, name) = records
        .filter_map(|r| {
            let b = table.get(text + short(r, 10)..)?.get(..short(r, 8))?;
            let (platform, language) = (short(r, 0), short(r, 4));
            let (rank, name) = match (platform, language) {
                (3, l) => (if l == 0x409 { 0 } else { 3 }, wide(b)),
                (0, _) => (1, wide(b)),
                (1, 0) => (2, b.iter().map(|c| if c.is_ascii() { char::from(*c) } else { ' ' }).collect()),
                _ => return None,
            };
            Some((rank, name))
        })
        .min_by_key(|n| n.0)?;
    Some(name.trim().to_owned()).filter(|n| !n.is_empty())
}
fn plain(name: String) -> String {
    name.strip_suffix(" Regular").map(str::to_owned).unwrap_or(name)
}
fn wide(b: &[u8]) -> String {
    char::decode_utf16(b.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]]))).map(|c| c.unwrap_or(' ')).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_file_without_a_font_is_refused() {
        let file = std::env::temp_dir().join(format!("buildedit-broken-{}.ttf", std::process::id()));
        std::fs::write(&file, b"nothing").unwrap();
        assert!(add(&file).is_err_and(|e| e.contains(".ttf")));
        std::fs::remove_file(&file).unwrap();
        assert!(add(&file).is_err());
    }
    #[test]
    fn fonts_have_their_full_names() {
        let folder = std::env::temp_dir().join(format!("buildedit-fonts-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("x.ttf");
        std::fs::write(&file, epaint_default_fonts::HACK_REGULAR).unwrap();
        let said = said_in(&file).unwrap();
        assert_eq!((&*said[0].full, &*said[0].family, &*said[0].face, Kind::of(&said[0].family, &said[0].os2)), ("Hack", "Hack", "Regular", Kind::Mono));
        std::fs::write(&file, b"no font at all").unwrap();
        assert!(said_in(&file).unwrap_or_default().iter().all(|s| s.full.is_empty()));
        std::fs::write(&file, epaint_default_fonts::HACK_REGULAR.split_at(300).0).unwrap();
        assert!(said_in(&file).unwrap_or_default().iter().all(|s| s.full.is_empty()));
        std::fs::remove_dir_all(&folder).unwrap();
        let all = all();
        assert_eq!((&*all.families[0].name, all.find(TINY), all.find("no such font")), (BLOCKY, Some((1, 0)), None));
        // Whatever this computer has: the plain face is first, and each is found again.
        for (i, f) in all.families.iter().enumerate() {
            assert!(!f.faces.is_empty() && f.faces.iter().enumerate().all(|(k, a)| all.find(&a.1) == Some((i, k))), "{}", f.name);
        }
        assert!(data("no such font").is_err());
    }
}
