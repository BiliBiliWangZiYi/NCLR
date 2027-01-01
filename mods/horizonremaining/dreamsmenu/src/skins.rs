// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The skin the player wears in the menu: picked from a file or a player's name, kept with a
//! history in `config/dreamsmenu/skins.json`, as the original keeps it.
use crate::{config::{self, entries, pieces, quoted, string}, files::{self, Ask}, lang::{tr, trf}};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, OnceLock, atomic::{AtomicU64, Ordering}},
    time::{SystemTime, UNIX_EPOCH},
};

const HISTORY_SIZE: usize = 12;
const MAX_FILE_BYTES: u64 = 1 << 20;
const NAME_SIZE: usize = 16;
const LABEL_SIZE: usize = 32;

/// A picture's width, height and RGBA.
pub type Picture = (u32, u32, Vec<u8>);
/// A skin's face, its hat over it, as 0xAARRGGBB.
pub type Face = [u32; 64];

/// What the game does for this module (`engine/skins.rs`).
#[derive(Clone, Copy)]
pub struct Net {
    pub decode: fn(&[u8]) -> Option<Picture>,
    /// A skin as the game wears it, 64 pixels square.
    pub lay_out: fn(&Picture) -> Option<Vec<u8>>,
    pub lay_out_cape: fn(&Picture) -> Option<Vec<u8>>,
    /// A file's name in the mod's folder, made from its bytes: 40 hex digits, as the original's SHA-1 has.
    pub name: fn(&[u8]) -> String,
    pub today: fn() -> String,
    /// Whether someone is signed in.
    pub online: fn() -> bool,
    pub find: fn(&str) -> Result<Found, Lost>,
    pub get: fn(&str) -> Option<Vec<u8>>,
    /// The account's own skin, by its address, and whether its arms are slim.
    pub own: fn() -> Result<Option<(String, bool)>, ()>,
    /// Mojang's answer to a new skin; `None` without one.
    pub upload: fn(&Upload, bool) -> Option<u16>,
}

pub struct Found {
    pub name: String,
    pub slim: bool,
    pub skin: Option<String>,
    pub cape: Option<String>,
    /// The texture of a player without a skin.
    pub fallback: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lost {
    Nobody,
    NoAnswer,
}

pub enum Upload {
    Png(Vec<u8>),
    Address(String),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Own,
    File,
    Player,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choice {
    pub kind: Kind,
    /// The name a file is kept under, or a player's name.
    pub value: String,
    pub label: String,
    pub slim: bool,
    pub url: String,
    pub cape: Option<String>,
    when: u64,
    /// A copy of the account's skin, made before another took its place.
    pub account: bool,
}

impl Choice {
    pub fn is_same(&self, other: &Self) -> bool {
        self.kind == other.kind && self.value.eq_ignore_ascii_case(&other.value)
    }

    pub fn name(&self) -> String {
        if self.account { trf("skin.backup_short", &[&self.label]) } else { self.label.clone() }
    }

    fn parse(text: &str) -> Option<Self> {
        let mut c = Self::default();
        for (key, value) in entries(text)? {
            match key.as_str() {
                "kind" => {
                    c.kind = match string(&value).as_str() {
                        "OWN" => Kind::Own,
                        "FILE" => Kind::File,
                        "PLAYER" => Kind::Player,
                        _ => return None,
                    }
                }
                "value" => c.value = string(&value),
                "label" => c.label = string(&value),
                "slim" => c.slim = value == "true",
                "url" => c.url = string(&value),
                "cape" => c.cape = Some(string(&value)).filter(|url| !url.is_empty()),
                "when" => c.when = value.parse().unwrap_or(0),
                "account" => c.account = value == "true",
                _ => {}
            }
        }
        // The value names a file, which is also deleted by it.
        let known = match c.kind {
            Kind::Own => true,
            Kind::File => is_hash(&c.value),
            Kind::Player => is_name(&c.value),
        };
        known.then_some(c)
    }

    fn write(&self) -> String {
        let kind = match self.kind {
            Kind::Own => "OWN",
            Kind::File => "FILE",
            Kind::Player => "PLAYER",
        };
        let cape = self.cape.as_ref().map(|url| format!(", \"cape\": {}", quoted(url))).unwrap_or_default();
        format!(
            "{{\"kind\": \"{kind}\", \"value\": {}, \"label\": {}, \"slim\": {}, \"url\": {}{cape}, \"when\": {}, \"account\": {}}}",
            quoted(&self.value), quoted(&self.label), self.slim, quoted(&self.url), self.when, self.account,
        )
    }
}

#[derive(Clone)]
pub enum Skin {
    /// 64 pixels square.
    Picture(Vec<u8>),
    /// One of the game's own, by its texture.
    Game(String),
}

/// What the player in the scene wears instead of their own.
#[derive(Clone)]
pub struct Looks {
    pub skin: Skin,
    pub cape: Option<Vec<u8>>,
    slim: bool,
}

/// The player's own looks, as the scene has them.
#[derive(Clone, Copy)]
pub struct Own {
    pub face: Face,
    pub slim: bool,
    /// One of the game's own skins, whose arms are painted for one width.
    pub is_default: bool,
}

#[derive(Default)]
struct Store {
    folder: Option<PathBuf>,
    current: Choice,
    history: Vec<Choice>,
    looks: Option<Looks>,
    own: Option<Own>,
    /// Counts what was asked for: an answer to an earlier question is dropped.
    request: u64,
    /// Changes with what is worn.
    revision: u64,
    is_searching: bool,
    is_uploading: bool,
    status: Status,
    faces: HashMap<String, Option<Face>>,
}

#[derive(Clone, Default)]
pub struct Status {
    pub text: String,
    pub is_error: bool,
}

static STORE: Mutex<Option<Store>> = Mutex::new(None);
static NET: OnceLock<Net> = OnceLock::new();
/// How often the account got a new skin.
static APPLIED: AtomicU64 = AtomicU64::new(0);

struct Guard(MutexGuard<'static, Option<Store>>);

impl std::ops::Deref for Guard {
    type Target = Store;
    fn deref(&self) -> &Store {
        self.0.as_ref().expect("made by `store`")
    }
}
impl std::ops::DerefMut for Guard {
    fn deref_mut(&mut self) -> &mut Store {
        self.0.as_mut().expect("made by `store`")
    }
}

fn store() -> Guard {
    let mut store = STORE.lock().unwrap_or_else(|e| e.into_inner());
    store.get_or_insert_default();
    Guard(store)
}

/// Reads what was picked before from `folder`, once.
pub fn start(net: Net, folder: PathBuf) {
    if NET.set(net).is_err() {
        return;
    }
    let file = folder.join("skins.json");
    let (current, history) = match std::fs::read_to_string(&file) {
        Ok(text) => parse(&text).unwrap_or_else(|| {
            eprintln!("dreamsmenu: skins.json can't be read, so the skins start afresh");
            drop(std::fs::rename(&file, folder.join("skins.json.broken")));
            Default::default()
        }),
        Err(_) => Default::default(),
    };
    {
        let mut store = store();
        store.folder = Some(folder);
        store.history = history;
    }
    match current.kind {
        Kind::Own => {}
        Kind::Player if !current.url.is_empty() => {
            let request = ask();
            store().current = current.clone();
            std::thread::spawn(move || wear_player(current, request, None));
        }
        _ => {
            select(&current);
            let mut store = store();
            if !store.status.is_error {
                store.status = Status::default();
            }
        }
    }
}

fn parse(text: &str) -> Option<(Choice, Vec<Choice>)> {
    let (mut current, mut history) = (Choice::default(), Vec::new());
    for (key, value) in entries(text)? {
        match key.as_str() {
            "current" => current = Choice::parse(&value).unwrap_or_default(),
            "history" => {
                history = pieces(&value, ['[', ']'])?.into_iter().filter_map(Choice::parse).take(HISTORY_SIZE).collect();
            }
            _ => {}
        }
    }
    Some((current, history))
}

fn write(current: &Choice, history: &[Choice]) -> String {
    let history: Vec<_> = history.iter().map(|c| format!("\n    {}", c.write())).collect();
    format!("{{\n  \"current\": {},\n  \"history\": [{}\n  ]\n}}\n", current.write(), history.join(","))
}

impl Store {
    fn save(&self) -> bool {
        let Some(folder) = &self.folder else { return false };
        let fresh = folder.join("skins.json.new");
        let written = std::fs::create_dir_all(folder)
            .and_then(|()| std::fs::write(&fresh, write(&self.current, &self.history)))
            .and_then(|()| std::fs::rename(&fresh, folder.join("skins.json")));
        written.inspect_err(|e| eprintln!("dreamsmenu: the skins can't be saved: {e}")).is_ok()
    }

    fn say(&mut self, text: String, is_error: bool) {
        self.status = Status { text, is_error };
    }

    fn png(&self, hash: &str) -> Option<PathBuf> {
        is_hash(hash).then(|| self.folder.as_ref().map(|f| f.join("skins").join(format!("{hash}.png"))))?
    }

    fn wear(&mut self, looks: Option<Looks>) {
        self.looks = looks;
        self.revision += 1;
    }
}

fn is_hash(text: &str) -> bool {
    text.len() == 40 && text.bytes().all(|c| c.is_ascii_hexdigit())
}

pub fn is_name(text: &str) -> bool {
    (1..=NAME_SIZE).contains(&text.len()) && text.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

/// The name of one of Mojang's textures, from its address; nothing for any other address.
fn texture_id(url: &str) -> Option<&str> {
    let id = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"))?.strip_prefix("textures.minecraft.net/texture/")?;
    (!id.is_empty() && id.len() <= 128 && id.bytes().all(|c| c.is_ascii_hexdigit())).then_some(id)
}

/// A PNG's width and height, from its first bytes.
fn png_size(bytes: &[u8]) -> Option<[u32; 2]> {
    let head = bytes.strip_prefix(b"\x89PNG\r\n\x1a\n")?;
    let side = |at: usize| Some(u32::from_be_bytes(head.get(at..at + 4)?.try_into().ok()?));
    (head.get(4..8)? == b"IHDR").then_some([side(8)?, side(12)?])
}

/// Whether a skin leaves out the pixels only wide arms have. Asked of the file's own pixels: the
/// game fills these in when it lays a skin out.
fn is_slim((w, h, rgba): &Picture) -> bool {
    [*w, *h] == [64, 64] && (20..32).all(|y| (54..56).all(|x| rgba[(y * 64 + x) * 4 + 3] == 0))
}

/// The face of a skin 64 pixels square.
pub fn face(rgba: &[u8]) -> Option<Face> {
    let pixel = |x: usize, y: usize| rgba.get((y * 64 + x) * 4..(y * 64 + x) * 4 + 4);
    let mut out = [0; 64];
    for (i, cell) in out.iter_mut().enumerate() {
        let (x, y) = (8 + i % 8, 8 + i / 8);
        let (skin, hat) = (pixel(x, y)?, pixel(x + 32, y)?);
        let over = u32::from(hat[3]);
        let mix = |c: usize| (u32::from(hat[c]) * over + u32::from(skin[c]) * (255 - over)) / 255;
        *cell = 0xFF00_0000 | mix(0) << 16 | mix(1) << 8 | mix(2);
    }
    Some(out)
}

/// The words for a picture that can't be a skin.
fn read_skin(net: &Net, bytes: &[u8]) -> Result<(Picture, Vec<u8>), String> {
    let not_png = || tr("skin.error.not_png");
    let [w, h] = png_size(bytes).ok_or_else(not_png)?;
    if w != 64 || !matches!(h, 32 | 64) {
        return Err(trf("skin.error.size", &[&w, &h]));
    }
    let picture = (net.decode)(bytes).ok_or_else(not_png)?;
    let laid = (net.lay_out)(&picture).ok_or_else(not_png)?;
    Ok((picture, laid))
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |t| t.as_millis() as u64)
}

/// Starts a new question, so that the answers to earlier ones are dropped.
fn ask() -> u64 {
    let mut store = store();
    store.request += 1;
    store.is_searching = false;
    store.request
}

/// Puts a choice in front of the others. Copies of the account's skin go last.
fn add_to_history(history: &[Choice], choice: Choice) -> Vec<Choice> {
    let others = history.iter().filter(|c| !c.is_same(&choice)).cloned();
    let mut out: Vec<_> = std::iter::once(choice.clone()).chain(others).collect();
    while out.len() > HISTORY_SIZE {
        let last = out.iter().rposition(|c| !c.account).unwrap_or(out.len() - 1);
        out.remove(last);
    }
    out
}

fn remember(history: &[Choice], choice: &Choice) -> Vec<Choice> {
    let copy = history.iter().find(|old| old.account && old.is_same(choice));
    let kept = copy.map_or_else(|| choice.clone(), |old| Choice { slim: choice.slim, ..old.clone() });
    add_to_history(history, kept)
}

pub fn current() -> Choice {
    store().current.clone()
}

/// The mod's own folder, once it is known.
pub fn folder() -> Option<PathBuf> {
    store().folder.clone()
}

pub fn history() -> Vec<Choice> {
    store().history.clone()
}

pub fn status() -> Status {
    store().status.clone()
}

pub fn is_searching() -> bool {
    store().is_searching
}

pub fn is_offline() -> bool {
    NET.get().is_none_or(|net| !(net.online)())
}

/// What is worn, and a number that changes with it.
pub fn revision() -> u64 {
    store().revision
}

pub fn looks() -> Option<Looks> {
    store().looks.clone()
}

/// The scene tells what the player's own looks are.
pub fn tell_own(own: Own) {
    store().own = Some(own);
}

pub fn own_face() -> Option<Face> {
    store().own.map(|own| own.face)
}

pub fn arms() -> &'static str {
    config::read(|c| match c.arms.as_str() {
        "wide" => "wide",
        "slim" => "slim",
        _ => "auto",
    })
}

/// Whether the arms are slim: as chosen, or as the skin has them.
pub fn has_slim_arms() -> bool {
    let store = store();
    let (slim, is_default) = match &store.looks {
        Some(looks) => (looks.slim, matches!(looks.skin, Skin::Game(_))),
        None => store.own.map_or((false, false), |own| (own.slim, own.is_default)),
    };
    drop(store);
    arms_of(arms(), slim, is_default)
}

fn arms_of(chosen: &str, slim: bool, is_default: bool) -> bool {
    match chosen {
        "wide" if !is_default => false,
        "slim" if !is_default => true,
        _ => slim,
    }
}

pub fn use_own() {
    ask();
    let mut store = store();
    store.current = Choice::default();
    store.wear(None);
    store.save();
    store.say(tr("skin.own"), false);
}

pub fn load_file(path: PathBuf) {
    let Some(net) = NET.get() else { return };
    let request = ask();
    std::thread::spawn(move || {
        let picked = pick(net, &path);
        let mut store = store();
        if store.request != request {
            return;
        }
        match picked {
            Ok((choice, skin)) => wear_file(&mut store, choice, skin),
            Err(text) => store.say(text, true),
        }
    });
}

/// Reads a skin file and keeps a copy of it.
fn pick(net: &Net, path: &Path) -> Result<(Choice, Vec<u8>), String> {
    let unread = |e: std::io::Error| {
        eprintln!("dreamsmenu: a skin file can't be read: {e}");
        tr("skin.error.read")
    };
    if std::fs::metadata(path).map_err(unread)?.len() > MAX_FILE_BYTES {
        return Err(tr("skin.error.too_big"));
    }
    let bytes = std::fs::read(path).map_err(unread)?;
    let (picture, skin) = read_skin(net, &bytes)?;
    let hash = keep(net, &bytes).map_err(unread)?;
    let label = path.file_stem().map(|n| n.to_string_lossy().chars().take(LABEL_SIZE).collect()).unwrap_or_default();
    Ok((Choice { kind: Kind::File, value: hash, label, slim: is_slim(&picture), when: now(), ..Choice::default() }, skin))
}

/// Copies a skin into the mod's folder; its name there.
fn keep(net: &Net, bytes: &[u8]) -> std::io::Result<String> {
    let hash = (net.name)(bytes);
    let path = store().png(&hash).ok_or(std::io::ErrorKind::NotFound)?;
    if !path.exists() {
        std::fs::create_dir_all(path.parent().ok_or(std::io::ErrorKind::NotFound)?)?;
        std::fs::write(&path, bytes)?;
    }
    Ok(hash)
}

fn wear_file(store: &mut Store, choice: Choice, skin: Vec<u8>) {
    store.faces.insert(face_key(&choice), face(&skin));
    store.wear(Some(Looks { skin: Skin::Picture(skin), cape: None, slim: choice.slim }));
    store.history = remember(&store.history, &choice);
    store.say(trf("skin.loaded_file", &[&choice.label]), false);
    store.current = choice;
    store.save();
}

pub fn load_player(name: &str) {
    let name = name.trim().to_owned();
    let Some(net) = NET.get() else { return };
    if !is_name(&name) {
        return store().say(tr("skin.error.bad_name"), true);
    }
    let request = ask();
    {
        let mut store = store();
        store.is_searching = true;
        store.say(trf("skin.searching", &[&name]), false);
    }
    std::thread::spawn(move || {
        let found = (net.find)(&name);
        let mut store = store();
        if store.request != request {
            return;
        }
        store.is_searching = false;
        let found = match found {
            Ok(found) => found,
            Err(Lost::Nobody) => return store.say(trf("skin.error.not_found", &[&name]), true),
            Err(Lost::NoAnswer) => return store.say(tr("skin.error.lookup"), true),
        };
        let choice = Choice {
            kind: Kind::Player,
            value: found.name.clone(),
            label: found.name,
            slim: found.slim,
            url: found.skin.unwrap_or_default(),
            cape: found.cape,
            when: now(),
            account: false,
        };
        store.current = choice.clone();
        store.history = remember(&store.history, &choice);
        store.save();
        store.say(trf("skin.loaded_player", &[&choice.label]), false);
        drop(store);
        wear_player(choice, request, Some(found.fallback));
    });
}

/// Gets a player's skin and cape and puts them on.
fn wear_player(choice: Choice, request: u64, fallback: Option<String>) {
    let Some(net) = NET.get() else { return };
    let looks = if choice.url.is_empty() {
        let slim = choice.slim;
        fallback.map(|name| Looks { skin: Skin::Game(name), cape: None, slim })
    } else {
        texture(net, &choice.url).and_then(|bytes| read_skin(net, &bytes).ok()).map(|(_, skin)| {
            let cape = choice.cape.as_ref().and_then(|url| texture(net, url)).and_then(|bytes| (net.decode)(&bytes));
            Looks { skin: Skin::Picture(skin), cape: cape.and_then(|c| (net.lay_out_cape)(&c)), slim: choice.slim }
        })
    };
    let mut store = store();
    if store.request != request {
        return;
    }
    match looks {
        Some(looks) => {
            if let Skin::Picture(skin) = &looks.skin {
                store.faces.insert(face_key(&choice), face(skin));
            }
            store.wear(Some(looks));
        }
        None => store.say(tr("skin.error.lookup"), true),
    }
}

/// One of Mojang's textures, kept once it was got.
fn texture(net: &Net, url: &str) -> Option<Vec<u8>> {
    let id = texture_id(url)?;
    let cached = store().folder.as_ref()?.join("skins/cache").join(format!("{id}.png"));
    if let Ok(bytes) = std::fs::read(&cached) {
        return Some(bytes);
    }
    let bytes = (net.get)(&format!("https://textures.minecraft.net/texture/{id}"))?;
    let kept = std::fs::create_dir_all(cached.parent()?).and_then(|()| std::fs::write(&cached, &bytes));
    if let Err(e) = kept {
        eprintln!("dreamsmenu: a skin can't be kept: {e}");
    }
    Some(bytes)
}

pub fn select(choice: &Choice) {
    match choice.kind {
        Kind::Own => use_own(),
        Kind::Player => load_player(&choice.value),
        Kind::File => {
            let Some(net) = NET.get() else { return };
            ask();
            let mut store = store();
            let Some(bytes) = store.png(&choice.value).and_then(|path| std::fs::read(path).ok()) else {
                store.history.retain(|c| !c.is_same(choice));
                store.save();
                return store.say(tr("skin.error.missing"), true);
            };
            drop(store);
            let read = read_skin(net, &bytes);
            let mut store = self::store();
            match read {
                Ok((_, skin)) => wear_file(&mut store, choice.clone(), skin),
                Err(text) => store.say(text, true),
            }
        }
    }
}

/// Takes a choice out of the history, and its file with it unless it is worn.
pub fn remove(choice: &Choice) {
    let mut store = store();
    store.history.retain(|c| !c.is_same(choice));
    if choice.kind == Kind::File && !store.current.is_same(choice)
        && let Some(path) = store.png(&choice.value)
        && let Err(e) = std::fs::remove_file(path)
    {
        eprintln!("dreamsmenu: a skin file can't be deleted: {e}");
    }
    store.save();
}

fn face_key(choice: &Choice) -> String {
    match choice.kind {
        Kind::Player => choice.url.clone(),
        _ => choice.value.to_ascii_lowercase(),
    }
}

/// A choice's face, once it is read.
pub fn face_of(choice: &Choice) -> Option<Face> {
    let net = NET.get()?;
    let key = face_key(choice);
    if choice.kind == Kind::Own || key.is_empty() {
        return None;
    }
    let mut store = store();
    if let Some(known) = store.faces.get(&key) {
        return *known;
    }
    store.faces.insert(key.clone(), None);
    let path = store.png(&choice.value);
    let choice = choice.clone();
    std::thread::spawn(move || {
        let bytes = if choice.kind == Kind::Player { texture(net, &choice.url) } else { path.and_then(|p| std::fs::read(p).ok()) };
        let read = bytes.and_then(|bytes| read_skin(net, &bytes).ok()).and_then(|(_, skin)| face(&skin));
        self::store().faces.insert(key, read);
    });
    None
}

fn can_send(choice: &Choice) -> bool {
    choice.kind == Kind::File || choice.kind == Kind::Player && texture_id(&choice.url).is_some()
}

/// Changes when the account has got a new skin.
pub fn applied() -> u64 {
    APPLIED.load(Ordering::Relaxed)
}

pub fn can_apply() -> bool {
    let store = store();
    !store.is_searching && !store.is_uploading && can_send(&store.current) && !is_offline()
}

/// Puts a skin on the player's account, after keeping a copy of the one it has.
pub fn apply(choice: Choice) {
    let Some(net) = NET.get() else { return };
    if is_offline() || !can_send(&choice) {
        return;
    }
    {
        let mut store = store();
        if std::mem::replace(&mut store.is_uploading, true) {
            return;
        }
        store.say(tr("skin.uploading"), false);
    }
    std::thread::spawn(move || {
        let (text, is_error) = match send(net, &choice) {
            Ok(()) => {
                APPLIED.fetch_add(1, Ordering::Relaxed);
                (tr("skin.applied"), false)
            }
            Err(text) => (text, true),
        };
        let mut store = store();
        store.is_uploading = false;
        store.say(text, is_error);
    });
}

fn send(net: &Net, choice: &Choice) -> Result<(), String> {
    // Read first: keeping a copy may push this one out of the history.
    let upload = match choice.kind {
        Kind::Player => Upload::Address(choice.url.clone()),
        _ => {
            let path = store().png(&choice.value).ok_or_else(|| tr("skin.error.missing"))?;
            Upload::Png(std::fs::read(path).map_err(|_| tr("skin.error.missing"))?)
        }
    };
    keep_own(net).ok_or_else(|| tr("skin.error.backup"))?;
    match (net.upload)(&upload, arms_of(arms(), choice.slim, false)) {
        Some(200..300) => Ok(()),
        Some(code @ (401 | 403)) => Err(trf("skin.error.auth", &[&code])),
        Some(429) => Err(tr("skin.error.rate")),
        Some(code) => Err(trf("skin.error.http", &[&code])),
        None => Err(tr("skin.error.upload")),
    }
}

/// Keeps a copy of the account's skin; nothing when that fails.
fn keep_own(net: &Net) -> Option<()> {
    let Some((url, slim)) = (net.own)().ok()? else { return Some(()) };
    let bytes = texture(net, &url)?;
    read_skin(net, &bytes).ok()?;
    let value = keep(net, &bytes).inspect_err(|e| eprintln!("dreamsmenu: the account's skin can't be kept: {e}")).ok()?;
    let copy = Choice { kind: Kind::File, value, label: (net.today)(), slim, when: now(), account: true, ..Choice::default() };
    let mut store = store();
    store.history = add_to_history(&store.history, copy);
    store.save().then_some(())
}

/// Lets the player choose a file in a window of their system's.
pub fn choose_file() {
    let ask = Ask { title: tr("skin.pick_file_title"), name: "PNG".to_owned(), endings: &["png"] };
    files::choose(ask, |picked| match picked {
        Some(path) => load_file(path),
        None => store().say(tr("skin.error.read"), true),
    });
}

#[cfg(test)]
mod tests;
