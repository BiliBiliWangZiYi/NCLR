// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! What the skin picker asks of the game: pictures, the account and Mojang's services.
use horizon_client::{auth, skins::{self, Signature}, tab_list::default_skin};
use mod_dreamsmenu::skins::{Found, Lost, Net, Picture, Upload};
use sha2::{Digest, Sha256};
use std::{io::Read, time::Duration};

const LARGEST_ANSWER: u64 = 1 << 20;
const LARGEST_SIDE: u32 = 2048;
const NAMES: [&str; 2] =
    ["https://api.mojang.com/users/profiles/minecraft/", "https://api.minecraftservices.com/minecraft/profile/lookup/name/"];
const PROFILES: &str = "https://sessionserver.mojang.com/session/minecraft/profile/";
const SKINS: &str = "https://api.minecraftservices.com/minecraft/profile/skins";

pub const NET: Net = Net {
    decode,
    lay_out: |(w, h, rgba)| skins::process_legacy_skin(*w, *h, rgba),
    lay_out_cape: |(w, h, rgba)| skins::process_cape(*w, *h, rgba),
    name: |bytes| Sha256::digest(bytes)[..20].iter().map(|b| format!("{b:02x}")).collect(),
    today: || chrono::Local::now().format("%Y-%m-%d").to_string(),
    online: || auth::current().is_some(),
    find,
    get,
    own,
    upload,
};

pub fn decode(bytes: &[u8]) -> Option<Picture> {
    decode_within(bytes, LARGEST_SIDE)
}

/// Reads any PNG that is small enough for a wallpaper, which its reader checked.
pub fn decode_wallpaper(bytes: &[u8]) -> Option<Picture> {
    decode_within(bytes, u32::MAX)
}

fn decode_within(bytes: &[u8], largest: u32) -> Option<Picture> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
    let mut reader = decoder.read_info().ok()?;
    let (w, h) = (reader.info().width, reader.info().height);
    if w > largest || h > largest {
        return None;
    }
    let mut pixels = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut pixels).ok()?;
    pixels.truncate(info.buffer_size());
    let rgba = match info.color_type {
        png::ColorType::Rgba => pixels,
        png::ColorType::GrayscaleAlpha => pixels.as_chunks::<2>().0.iter().flat_map(|&[g, a]| [g, g, g, a]).collect(),
        _ => return None,
    };
    Some((w, h, rgba))
}

fn agent(seconds: u64) -> ureq::Agent {
    ureq::AgentBuilder::new().timeout(Duration::from_secs(seconds)).build()
}

/// What an address answers with; an empty answer is `None`.
fn ask(url: &str) -> Result<Option<serde_json::Value>, Lost> {
    match agent(10).get(url).call() {
        Ok(answer) if answer.status() == 204 => Ok(None),
        Ok(answer) => {
            let mut text = String::new();
            answer.into_reader().take(LARGEST_ANSWER).read_to_string(&mut text).map_err(|_| Lost::NoAnswer)?;
            serde_json::from_str(&text).map(Some).map_err(|_| Lost::NoAnswer)
        }
        Err(ureq::Error::Status(404, _)) => Ok(None),
        Err(_) => Err(Lost::NoAnswer),
    }
}

fn find(name: &str) -> Result<Found, Lost> {
    let profile = NAMES.iter().map(|url| ask(&format!("{url}{name}"))).find(Result::is_ok).ok_or(Lost::NoAnswer)??.ok_or(Lost::Nobody)?;
    let id = profile["id"].as_str().and_then(auth::parse_uuid).ok_or(Lost::NoAnswer)?;
    let whole = ask(&format!("{PROFILES}{id:032x}"))?.ok_or(Lost::NoAnswer)?;
    let packed = whole["properties"].as_array().into_iter().flatten().find(|p| p["name"] == "textures").and_then(|p| p["value"].as_str());
    let textures = packed.map(|value| skins::unpack(value, Signature::Unsigned, skins::texture_uris())).unwrap_or_default();
    let fallback = default_skin(id).to_owned();
    Ok(Found {
        name: whole["name"].as_str().or(profile["name"].as_str()).unwrap_or(name).to_owned(),
        slim: if textures.skin.is_some() { textures.slim } else { fallback.contains("/slim/") },
        skin: textures.skin,
        cape: textures.cape,
        fallback,
    })
}

fn get(url: &str) -> Option<Vec<u8>> {
    let answer = agent(15).get(url).call().inspect_err(|e| eprintln!("dreamsmenu: a skin can't be got: {e}")).ok()?;
    let mut bytes = Vec::new();
    answer.into_reader().take(LARGEST_ANSWER).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

fn own() -> Result<Option<(String, bool)>, ()> {
    let session = auth::current().ok_or(())?;
    let textures = auth::own_textures(&session).ok_or(())?;
    Ok(textures.skin.map(|url| (url, textures.slim)))
}

fn upload(what: &Upload, slim: bool) -> Option<u16> {
    let session = auth::current()?;
    let variant = if slim { "slim" } else { "classic" };
    let request = agent(20).post(SKINS).set("Authorization", &format!("Bearer {}", session.access_token()));
    let answer = match what {
        Upload::Address(url) => {
            let body = serde_json::json!({ "variant": variant, "url": url }).to_string();
            request.set("Content-Type", "application/json").send_string(&body)
        }
        Upload::Png(png) => {
            let boundary = format!("dreamsmenu{}", &(NET.name)(png)[..16]);
            let mut body = format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"variant\"\r\n\r\n{variant}\r\n--{boundary}\r\n\
                 Content-Disposition: form-data; name=\"file\"; filename=\"skin.png\"\r\nContent-Type: image/png\r\n\r\n"
            )
            .into_bytes();
            body.extend_from_slice(png);
            body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
            request.set("Content-Type", &format!("multipart/form-data; boundary={boundary}")).send_bytes(&body)
        }
    };
    match answer {
        Ok(answer) => Some(answer.status()),
        Err(ureq::Error::Status(code, _)) => Some(code),
        Err(_) => None,
    }
}
