// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The music there is: the mod's own, and files put into `config/dreamsmenu/music`.
use super::pcm::{Loop, Looped, Ogg, Pcm};
use crate::config::{entries, pieces, string};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

const LARGEST: u64 = 120 << 20;

#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub id: String,
    file: String,
    pub title: String,
    pub author: String,
    pub licence: String,
    pub credit: String,
    /// None for all of them.
    scenes: Vec<String>,
    /// In seconds; below 0 when not given.
    points: [f64; 2],
    pub gain: f32,
    /// For one that isn't the mod's own.
    path: Option<PathBuf>,
}

static TRACKS: Mutex<Option<Arc<Vec<Track>>>> = Mutex::new(None);

/// All tracks, once they are read.
pub fn all() -> Arc<Vec<Track>> {
    TRACKS.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default()
}

pub fn by_id(id: &str) -> Option<Track> {
    all().iter().find(|t| t.id == id).cloned()
}

pub fn by_title() -> Vec<Track> {
    let mut tracks = all().to_vec();
    tracks.sort_by_key(|t| t.title.to_lowercase());
    tracks
}

/// The tracks for a scene, without the `bad` ones that can't be played.
pub fn for_scene(scene: &str, bad: &[String]) -> Vec<Track> {
    let fits = |t: &&Track| (t.scenes.is_empty() || t.scenes.iter().any(|s| s == scene)) && !bad.contains(&t.id);
    all().iter().filter(fits).cloned().collect()
}

/// Reads the lists again. `folder` is the player's own.
pub fn load(folder: Option<&Path>) {
    let mut tracks = Vec::new();
    if let Some(list) = super::file("assets/dreamsmenu/music/tracks.json") {
        add(&mut tracks, parse(&String::from_utf8_lossy(&list), None));
    }
    if let Some(folder) = folder {
        own(folder, &mut tracks);
    }
    *TRACKS.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(tracks));
}

fn add(tracks: &mut Vec<Track>, more: Vec<Track>) {
    for track in more {
        if tracks.iter().all(|t| t.id != track.id) {
            tracks.push(track);
        }
    }
}

fn own(folder: &Path, tracks: &mut Vec<Track>) {
    let usable = |path: &Path| path.metadata().is_ok_and(|m| m.is_file() && m.len() <= LARGEST);
    let mut listed = Vec::new();
    if let Ok(list) = std::fs::read_to_string(folder.join("tracks.json")) {
        let mut found = parse(&list, Some(folder));
        listed = found.iter().map(|t| t.file.to_lowercase()).collect();
        found.retain(|t| t.path.as_deref().is_some_and(usable));
        add(tracks, found);
    }
    let Ok(files) = std::fs::read_dir(folder) else { return };
    let mut files: Vec<PathBuf> = files.flatten().map(|f| f.path()).collect();
    files.sort();
    for path in files {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else { continue };
        if !valid_name(name) || !name.ends_with(".ogg") || listed.contains(&name.to_lowercase()) || !usable(&path) {
            continue;
        }
        let title = &name[..name.len() - 4];
        let plain = |c: char| if c.is_ascii_alphanumeric() || "_.-".contains(c) { c } else { '_' };
        let id: String = "custom_".chars().chain(title.to_lowercase().chars().map(plain)).take(48).collect();
        add(tracks, vec![Track {
            id,
            file: name.to_owned(),
            title: title.to_owned(),
            author: "Unknown".to_owned(),
            licence: String::new(),
            credit: String::new(),
            scenes: Vec::new(),
            points: [-1.0; 2],
            gain: 1.0,
            path: Some(path),
        }]);
    }
}

fn valid_name(file: &str) -> bool {
    let odd = file.contains(['/', '\\', ':']) || file.contains("..") || file.starts_with('.');
    file.len() <= 120 && !odd && file.to_lowercase().ends_with(".ogg")
}

/// Reads a list, leaving out what in it can't be used.
fn parse(text: &str, folder: Option<&Path>) -> Vec<Track> {
    let whole = entries(text).unwrap_or_default();
    let list = whole.iter().find(|(k, _)| k == "tracks").map_or(text, |(_, v)| v);
    let Some(items) = pieces(list, ['[', ']']) else { return Vec::new() };
    items.into_iter().filter_map(|item| track(item, folder)).collect()
}

fn track(item: &str, folder: Option<&Path>) -> Option<Track> {
    let fields = entries(item)?;
    let value = |key: &str| fields.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str());
    let text = |key: &str, other: &str| {
        let text: String = value(key).map(string).unwrap_or_default().trim().chars().take(300).collect();
        if text.is_empty() { other.to_owned() } else { text }
    };
    let number = |key: &str, other: f64| value(key).and_then(|v| v.parse().ok()).filter(|v: &f64| v.is_finite()).unwrap_or(other);
    let id = text("id", "").to_lowercase();
    let fine = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || "_.-".contains(c);
    let file = text("file", "");
    if !(1..=48).contains(&id.len()) || !id.chars().all(fine) || !valid_name(&file) {
        return None;
    }
    let named: Vec<String> = value("scenes").and_then(|v| pieces(v, ['[', ']'])).unwrap_or_default().into_iter().map(string).collect();
    let mut scenes: Vec<String> = named.iter().filter(|s| crate::settings::SCENES.contains(&s.as_str())).cloned().collect();
    if named.iter().any(|s| s == "*") {
        scenes.clear();
    } else if scenes.is_empty() && !named.is_empty() {
        return None;
    }
    let mut points = [number("loopStart", -1.0).max(-1.0), number("loopEnd", -1.0)];
    if points[0] < 0.0 {
        points[0] = -1.0;
    }
    if points[1] <= 0.0 {
        points[1] = -1.0;
    } else if points[1] <= points[0].max(0.0) {
        points = [-1.0; 2];
    }
    Some(Track {
        title: text("title", &id),
        author: text("author", "Unknown"),
        licence: text("licence", "Unknown"),
        credit: text("credit", ""),
        scenes,
        points,
        gain: number("gain", 1.0).clamp(0.0, 1.0) as f32,
        path: folder.map(|f| f.join(&file)),
        id,
        file,
    })
}

impl Track {
    pub fn open(&self, looped: bool, fade: f64) -> Option<Box<dyn Pcm>> {
        let bytes = match &self.path {
            Some(path) => std::fs::read(path).ok()?,
            None => super::file(&format!("assets/dreamsmenu/music/{}", self.file))?,
        };
        let ogg = Ogg::new(bytes)?;
        if !looped {
            return Some(Box::new(ogg));
        }
        let plan = Loop::of(ogg.length()?, ogg.rate(), self.points, fade);
        Some(Box::new(Looped::new(ogg, plan)))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_the_original_list() {
        let list = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/dreamsmenu/music/tracks.json")).unwrap();
        let tracks = super::parse(&list, None);
        assert_eq!(tracks.len(), 16);
        let hush = tracks.iter().find(|t| t.id == "hush_hamlet").unwrap();
        assert_eq!((hush.points, hush.scenes.len()), ([0.0, 96.0], 2));
        assert!(super::parse("[{\"id\": \"x\", \"file\": \"../x.ogg\"}, {\"id\": \"y\", \"file\": \"y.ogg\", \"scenes\": [\"nowhere\"]}]", None).is_empty());
    }
}
