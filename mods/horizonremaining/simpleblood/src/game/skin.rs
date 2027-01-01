// `SkinColours`: whose skin says what, and putting the own colour in the own skin.

use std::cell::RefCell;
use std::collections::HashMap;
use std::io::Read;
use std::path::Path;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use horizon_client::auth::{self, AuthSession};
use horizon_client::skins::{self, Download, Kind};
use mod_simpleblood::gui::{backup, figure};
use mod_simpleblood::skin::{self, Carried, NONE, Outcome};
use mod_simpleblood::config;

use crate::game::Game;

#[derive(Default)]
struct Reads {
    /// By the name the game keeps a downloaded skin under.
    by_name: HashMap<String, Carried>,
    /// The account's own skin: being asked for, then its address.
    asked: Option<Receiver<Option<(String, bool)>>>,
    address: Option<String>,
    /// Its arms are the narrow ones.
    slim: bool,
}

thread_local! {
    static READS: RefCell<Reads> = RefCell::default();
}

fn read(game: &Game<'_>, reads: &mut Reads, name: &str) -> Option<Carried> {
    if let Some(known) = reads.by_name.get(name) {
        return Some(*known);
    }
    let found = skin::carried(game.skin_downloads.borrow().image(name)?);
    reads.by_name.insert(name.to_owned(), found);
    Some(found)
}

/// `colourOf`, `kindOf`, `glowsOf`: None for a player whose skin says nothing, or is not here yet.
pub(super) fn carried_by(game: &Game<'_>, id: i32) -> Option<Carried> {
    let name = game.mobs.iter().find(|m| m.id == id as u32)?.skin.as_deref()?;
    // the others are the game's own pictures
    name.starts_with("skins/").then(|| READS.with_borrow_mut(|r| read(game, r, name)))?
}

/// `tickOwn`
pub(super) fn tick(game: &Game<'_>) {
    if skin::own_is_read() {
        return;
    }
    READS.with_borrow_mut(|r| {
        let nothing = || skin::own_read(Carried::NOTHING);
        if r.address.is_none() {
            let Some(answer) = &r.asked else {
                let Some(session) = auth::current() else { return nothing() };
                let (send, receive) = channel();
                std::thread::spawn(move || send.send(auth::own_textures(&session).and_then(|t| Some((t.skin?, t.slim)))));
                r.asked = Some(receive);
                return;
            };
            match answer.try_recv() {
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                Ok(Some((address, slim))) => (r.address, r.slim) = (Some(address), slim),
                _ => return nothing(),
            }
        }
        let Some(address) = r.address.clone() else { return };
        let state = game.skin_downloads.borrow_mut().state(Kind::Skin, &address);
        match (state, skins::texture_hash(&address)) {
            (Download::Pending, _) => {}
            (Download::Ready, Some(hash)) => match read(game, r, &skins::skin_location(&hash)) {
                Some(found) => skin::own_read(found),
                None => nothing(),
            },
            _ => nothing(),
        }
    });
}

/// `previewSkin`: the own skin for the settings' scene, once it is here.
pub(super) fn show_own(game: &Game<'_>) {
    let skin = READS.with_borrow(|r| {
        let name = skins::skin_location(&skins::texture_hash(r.address.as_deref()?)?);
        let mut downloads = game.skin_downloads.borrow_mut();
        downloads.image(&name)?;
        if !game.gui.atlas.sprites.contains_key(&name) {
            downloads.again(&name);
            return None;
        }
        downloads.drawn(&name);
        Some((name, r.slim))
    });
    figure::set_own_skin(skin);
}

/// `download`
fn download(address: &str) -> Result<Vec<u8>, String> {
    const MAX_BYTES: u64 = 1 << 20;
    let rest = address.strip_prefix("https://").or_else(|| address.strip_prefix("http://")).ok_or("not a web address")?;
    let host = rest.split(['/', ':', '?', '#']).next().unwrap_or("").to_lowercase();
    if !host.ends_with(".minecraft.net") && !host.ends_with(".mojang.com") {
        return Err(format!("not a skin server: {host}"));
    }
    let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(15)).build();
    let answer = agent.get(address).call().map_err(|e| e.to_string())?;
    let mut body = Vec::new();
    answer.into_reader().take(MAX_BYTES + 1).read_to_end(&mut body).map_err(|e| e.to_string())?;
    if body.len() as u64 > MAX_BYTES { Err("skin too large".into()) } else { Ok(body) }
}

static LAST_UPLOAD: Mutex<Option<Instant>> = Mutex::new(None);

/// `putInOwnSkin`: into a file, and with `upload` to the account; only the button of the settings asks for it.
pub(super) fn put(game: &Game<'_>, colour: i32, upload: bool) {
    let you = config::get().player.clone();
    let name = (colour != NONE).then(|| {
        skin::type_of(you.client_player_blood_kind.as_deref().unwrap_or("liquid"), you.client_player_blood_glows)
    });
    let before = skin::uploaded();
    if upload && before.as_ref() == Some(&(colour, name.clone())) {
        return skin::done(Outcome::AlreadyThere);
    }
    {
        let mut last = LAST_UPLOAD.lock().unwrap_or_else(|e| e.into_inner());
        if upload && last.is_some_and(|at| at.elapsed() < Duration::from_secs(60)) {
            return skin::done(Outcome::TooSoon);
        }
        if upload {
            *last = Some(Instant::now());
        }
    }
    let session = auth::current();
    let id = session.as_ref().map_or_else(
        || horizon_protocol::crypto::offline_uuid(&game.options.player_name()),
        |session| session.uuid,
    );
    let default = horizon_client::tab_list::default_skin(id);
    let plain = game.pack.source.read(&format!("assets/minecraft/textures/{default}.png")).ok();
    let job = Job { session, plain, slim: default.contains("/slim/"), colour, name, stale: before.is_some(), upload };
    std::thread::spawn(move || {
        skin::done(job.run().unwrap_or_else(|e| {
            log::warn!("Simple Blood could not put your colour in your skin: {e}");
            Outcome::Failed
        }));
    });
}

struct Job {
    session: Option<Arc<AuthSession>>,
    plain: Option<Vec<u8>>,
    slim: bool,
    colour: i32,
    name: Option<String>,
    stale: bool,
    upload: bool,
}

impl Job {
    fn run(self) -> Result<Outcome, String> {
        let own = self.session.as_ref().and_then(|s| auth::own_textures(s)).and_then(|t| Some((t.skin?, t.slim)));
        let (png, slim) = match own {
            Some((address, slim)) => (download(&address)?, slim),
            None => (self.plain.clone().ok_or("no skin")?, self.slim),
        };
        let (w, h, rgba) = horizon_client::hud::decode_image_bytes(&png).map_err(|e| format!("{e:?}"))?;
        let kind = self.name.as_deref().unwrap_or("");
        let new = match skin::put_in(&rgba, [w, h], self.colour, kind, self.stale) {
            Ok(new) => new,
            Err(Outcome::Failed) => return Err(format!("unexpected skin size {w}x{h}")),
            Err(outcome) => return Ok(outcome),
        };
        let file = Path::new("simpleblood").join(if self.colour == NONE { "skin-without-blood.png" } else { "skin-with-blood.png" });
        let _ = std::fs::create_dir_all("simpleblood");
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, 64, 64);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header().and_then(|mut w| w.write_image_data(&new)).map_err(|e| e.to_string())?;
        std::fs::write(&file, &bytes).map_err(|e| e.to_string())?;
        if !self.upload {
            if let Ok(folder) = std::path::absolute("simpleblood") {
                backup::open_folder(&folder);
            }
            return Ok(Outcome::Saved);
        }
        let outcome = self.send(&bytes, slim)?;
        if outcome == Outcome::Uploaded {
            skin::adopted(self.colour, self.name);
        }
        Ok(outcome)
    }

    /// `upload`, to the account's own page at Mojang.
    fn send(&self, png: &[u8], slim: bool) -> Result<Outcome, String> {
        const UPLOAD_URL: &str = "https://api.minecraftservices.com/minecraft/profile/skins";
        let Some(session) = self.session.as_ref().filter(|s| s.access_token().trim().len() >= 32) else {
            return Ok(Outcome::NotLoggedIn);
        };
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let boundary = format!("SimpleBlood{nanos:x}");
        let variant = if slim { "slim" } else { "classic" };
        let mut body = format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"variant\"\r\n\r\n{variant}\r\n--{boundary}\r\n\
             Content-Disposition: form-data; name=\"file\"; filename=\"skin.png\"\r\nContent-Type: image/png\r\n\r\n"
        )
        .into_bytes();
        body.extend_from_slice(png);
        body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
        let answer = ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(30))
            .build()
            .post(UPLOAD_URL)
            .set("Authorization", &format!("Bearer {}", session.access_token()))
            .set("Content-Type", &format!("multipart/form-data; boundary={boundary}"))
            .send_bytes(&body);
        match answer {
            Ok(_) => Ok(Outcome::Uploaded),
            Err(ureq::Error::Status(status, _)) => {
                log::warn!("Simple Blood could not upload your skin: HTTP {status}");
                Ok(match status {
                    401 | 403 => Outcome::NotLoggedIn,
                    429 => Outcome::TooSoon,
                    _ => Outcome::Failed,
                })
            }
            Err(e) => Err(e.to_string()),
        }
    }
}
