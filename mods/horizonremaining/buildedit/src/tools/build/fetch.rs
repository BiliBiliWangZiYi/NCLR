//! Pictures from the internet (through the game's own requests: 1 MiB, no redirects) or the disk.
//! Nothing is loaded but the addresses the player typed, and each host is asked about first.
use crate::api::Pixels;
use crate::editor::config;
use crate::tuning::note as t;
use mod_api::{ClientHost, HttpFailure, HttpOutcome};
use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub enum State {
    Loading,
    /// The host has to be allowed first.
    Asks(String),
    Ready(Arc<Pixels>),
    Failed(String),
}
static ALL: Mutex<Option<HashMap<String, State>>> = Mutex::new(None);
/// Allowed for this run of the game only.
static ONCE: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn list() -> std::path::PathBuf {
    config::dir().join("image_hosts.json")
}
fn allowed(host: &str) -> bool {
    let kept = || std::fs::read(list()).ok().and_then(|b| serde_json::from_slice::<Vec<String>>(&b).ok()).unwrap_or_default();
    ONCE.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|h| h == host) || kept().iter().any(|h| h == host)
}
/// Pictures from `host` may be loaded, from now on or `once`.
pub fn allow(host: &str, once: bool) {
    if once {
        ONCE.lock().unwrap_or_else(|e| e.into_inner()).push(host.to_owned());
    } else {
        let mut all: Vec<String> = std::fs::read(list()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        all.push(host.to_owned());
        if let Err(e) = serde_json::to_vec_pretty(&all).map_err(|e| e.to_string()).and_then(|b| config::write(&list(), &b)) {
            crate::editor::say(format!("The host is allowed until the game ends: {e}"));
            ONCE.lock().unwrap_or_else(|e| e.into_inner()).push(host.to_owned());
        }
    }
    forget(|s| matches!(s, State::Asks(h) if h == host));
}
/// These are looked at anew when they are next asked for.
pub fn forget(which: impl Fn(&State) -> bool) {
    ALL.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default().retain(|_, s| !which(s));
}
/// The host of a web address; None for a file.
fn host(source: &str) -> Option<Result<String, String>> {
    let low = source.to_ascii_lowercase();
    if !low.starts_with("http://") && !low.starts_with("https://") {
        return None;
    }
    let rest = &source[source.find("//").map_or(0, |i| i + 2)..];
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    // No names, passwords or odd ports hidden in front of the host shown to the player.
    let good = !host.is_empty() && host.bytes().all(|b| b.is_ascii_alphanumeric() || b".-:".contains(&b));
    Some(if good { Ok(host.to_ascii_lowercase()) } else { Err("this is no web address".into()) })
}
/// The picture of a web address or file; asks for it the first time.
pub fn picture(source: &str) -> State {
    let mut all = ALL.lock().unwrap_or_else(|e| e.into_inner());
    let all = all.get_or_insert_default();
    if let Some(s) = all.get(source) {
        return s.clone();
    }
    let state = match host(source) {
        Some(Err(e)) => State::Failed(e),
        Some(Ok(h)) if !allowed(&h) => State::Asks(h),
        _ => State::Loading,
    };
    all.insert(source.to_owned(), state.clone());
    if matches!(state, State::Loading) {
        if host(source).is_some() {
            WANTED.lock().unwrap_or_else(|e| e.into_inner()).push(source.to_owned());
        } else {
            let path = source.to_owned();
            read(source.to_owned(), move || {
                let mut bytes = Vec::new();
                std::fs::File::open(path.trim()).and_then(|f| f.take(t::BYTES + 1).read_to_end(&mut bytes)).map_err(|e| e.to_string())?;
                Ok(bytes)
            });
        }
    }
    state
}
/// Reads a picture on a thread of its own.
fn read(source: String, bytes: impl FnOnce() -> Result<Vec<u8>, String> + Send + 'static) {
    std::thread::spawn(move || {
        let made = bytes().and_then(|b| if b.len() as u64 > t::BYTES { Err("the picture is too large".into()) } else { decode(&b) });
        set(source, made.map_or_else(State::Failed, |p| State::Ready(Arc::new(p))));
    });
}
fn set(source: String, state: State) {
    ALL.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default().insert(source, state);
}
/// Addresses to ask for, and those asked, by the number they were asked with.
static WANTED: Mutex<Vec<String>> = Mutex::new(Vec::new());
static ASKED: Mutex<(u64, Vec<(u64, String)>)> = Mutex::new((0, Vec::new()));

pub fn tick(_host: &mut dyn ClientHost) {
    // ABI 1's client host has no HTTP GET. Keep local image files working and
    // fail remote addresses explicitly instead of leaving them loading forever.
    while let Some(source) = WANTED.lock().unwrap_or_else(|e| e.into_inner()).pop() {
        set(
            source,
            State::Failed("remote image downloads are unavailable in Horizon WASM; save the picture locally and give its path".into()),
        );
    }
}
pub fn answered(number: u64, outcome: &HttpOutcome) {
    let source = {
        let mut asked = ASKED.lock().unwrap_or_else(|e| e.into_inner());
        let Some(i) = asked.1.iter().position(|a| a.0 == number) else { return };
        asked.1.remove(i).1
    };
    match outcome {
        HttpOutcome::Response { status: 200, body } => {
            let body = body.to_vec();
            read(source, move || Ok(body));
        }
        HttpOutcome::Response { status: 300..=399, .. } => set(source, State::Failed("it leads to another address; use the picture's own".into())),
        HttpOutcome::Response { status, .. } => set(source, State::Failed(format!("the server says {status}"))),
        HttpOutcome::Failed(HttpFailure::TooLarge) => set(source, State::Failed("the picture is larger than 1 MB; save it and give its file".into())),
        // The game refuses local addresses, and some VPNs answer every name with one.
        HttpOutcome::Failed(HttpFailure::Connection) => set(source, State::Failed("the game cannot reach the server; a VPN can be the reason".into())),
        o => set(source, State::Failed(format!("{o:?}"))),
    }
}
/// The world is left: open requests are not answered any more.
pub fn left_world() {
    WANTED.lock().unwrap_or_else(|e| e.into_inner()).clear();
    ASKED.lock().unwrap_or_else(|e| e.into_inner()).1.clear();
    forget(|s| matches!(s, State::Loading));
}
/// PNG, JPEG or WebP.
pub fn decode(bytes: &[u8]) -> Result<Pixels, String> {
    let fits = |w: usize, h: usize| if w * h <= t::PIXELS && w.min(h) > 0 { Ok([w as u32, h as u32]) } else { Err("the picture is too large".to_owned()) };
    let opaque = |rgb: &[u8]| rgb.as_chunks::<3>().0.iter().flat_map(|[r, g, b]| [*r, *g, *b, 255]).collect::<Vec<u8>>();
    if bytes.starts_with(&[0xff, 0xd8]) {
        use zune_jpeg::zune_core::{colorspace::ColorSpace, options::DecoderOptions};
        let mut d = zune_jpeg::JpegDecoder::new_with_options(bytes, DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGB));
        d.decode_headers().map_err(|e| format!("{e:?}"))?;
        let i = d.info().ok_or("no picture in it")?;
        let size = fits(i.width.into(), i.height.into())?;
        return Ok(Pixels::new(size, opaque(&d.decode().map_err(|e| format!("{e:?}"))?)));
    }
    if bytes.starts_with(b"RIFF") {
        let mut d = image_webp::WebPDecoder::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
        let (w, h) = d.dimensions();
        let size = fits(w as usize, h as usize)?;
        let mut out = vec![0; d.output_buffer_size().ok_or("the picture is too large")?];
        d.read_image(&mut out).map_err(|e| e.to_string())?;
        return Ok(Pixels::new(size, if d.has_alpha() { out } else { opaque(&out) }));
    }
    let p = crate::panels::image::decode(Cursor::new(bytes))?;
    let size = fits(p.resolution()[0], p.resolution()[1])?;
    Ok(Pixels::new(size, p.pixels().iter().flat_map(|c| c.to_srgba_unmultiplied()).collect()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hosts_are_read_as_the_player_sees_them() {
        assert!(host("/home/me/a.png").is_none());
        assert_eq!(host("https://Example.org/a.png?x=/b").unwrap().unwrap(), "example.org");
        assert!(host("https://example.org@evil/a.png").unwrap().is_err());
        assert_eq!(host("https://evil.org#example.org/").unwrap().unwrap(), "evil.org");
        assert!(matches!(picture("https://nobody-knows.example/a.png"), State::Asks(h) if h == "nobody-knows.example"));
    }
}
