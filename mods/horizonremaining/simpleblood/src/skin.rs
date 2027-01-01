//! `SkinColours.java`: a player's blood colour and type, kept in four unused pixels of their skin.

use std::sync::{Mutex, PoisonError};

use crate::config;
use crate::kinds::BloodKind;

const MARKER_X: usize = 16;
const MARKER_Y: usize = 48;
const MARKER: u32 = 0xFFFF_00FF;
const GLOW_MARK: u32 = 0xFF61_F0A7;
const KIND_CHECK: u32 = 0xB10D;
pub const NONE: i32 = -1;
pub const READING: i32 = -2;
const KINDS: [&str; 9] = ["liquid", "debris", "ember", "powder", "bone", "metal", "wood", "spirit", "wind"];
const GLOW_SUFFIX: &str = "+glow";

/// `Read`: what a skin says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Carried {
    pub colour: i32,
    kind: Option<usize>,
    pub glows: bool,
}

impl Carried {
    pub const NOTHING: Self = Self { colour: NONE, kind: None, glows: false };

    pub fn kind(&self) -> Option<BloodKind> {
        self.kind.map(|k| BloodKind::parse(Some(KINDS[k])))
    }
    fn type_name(&self) -> Option<String> {
        self.kind.map(|k| type_of(KINDS[k], self.glows))
    }
}

/// `typeOf`
pub fn type_of(kind: &str, glows: bool) -> String {
    if glows { format!("{kind}{GLOW_SUFFIX}") } else { kind.to_owned() }
}

fn get(rgba: &[u8], i: usize) -> u32 {
    let p = &rgba[i * 4..i * 4 + 4];
    u32::from_be_bytes([p[3], p[0], p[1], p[2]])
}
fn put(rgba: &mut [u8], i: usize, argb: u32) {
    let [a, r, g, b] = argb.to_be_bytes();
    rgba[i * 4..i * 4 + 4].copy_from_slice(&[r, g, b, a]);
}

/// `carried`, of a skin of 64 by 64 pixels.
pub fn carried(rgba: &[u8]) -> Carried {
    if rgba.len() != 64 * 64 * 4 {
        return Carried::NOTHING;
    }
    let [marker, colour, kind, glow] = std::array::from_fn(|k| get(rgba, MARKER_Y * 64 + MARKER_X + k));
    if marker != MARKER || colour >> 24 != 0xFF {
        return Carried::NOTHING;
    }
    let index = (kind >> 16 & 0xFF) as usize;
    let typed = kind >> 24 == 0xFF && kind & 0xFFFF == KIND_CHECK && index < KINDS.len();
    Carried {
        colour: (colour & 0xFF_FFFF) as i32,
        kind: typed.then_some(index),
        glows: typed && glow == GLOW_MARK,
    }
}

/// `Result`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Saved,
    Uploaded,
    AlreadyThere,
    NoColour,
    NotLoggedIn,
    TooSoon,
    Failed,
}

/// `putInSkin`: the skin with a colour and type in it, or without for `NONE`.
pub fn put_in(rgba: &[u8], [w, h]: [u32; 2], colour: i32, kind: &str, stale: bool) -> Result<Vec<u8>, Outcome> {
    if w != 64 || h != 64 && h != 32 || rgba.len() != (w * h * 4) as usize {
        return Err(Outcome::Failed);
    }
    let mut out = rgba.to_vec();
    out.resize(64 * 64 * 4, 0);
    let glows = kind.ends_with(GLOW_SUFFIX);
    let index = KINDS.iter().position(|k| *k == kind.trim_end_matches(GLOW_SUFFIX)).filter(|_| colour != NONE);
    if h == 32 {
        if colour == NONE && !stale {
            return Err(Outcome::NoColour);
        }
        widen(&mut out);
    } else if !stale {
        let had = carried(&out);
        if colour == NONE && had.colour == NONE {
            return Err(Outcome::NoColour);
        }
        if had == (Carried { colour, kind: index, glows }) {
            return Err(Outcome::AlreadyThere);
        }
    }
    let marks = match colour {
        NONE => [0; 4],
        _ => [
            MARKER,
            0xFF00_0000 | colour as u32 & 0xFF_FFFF,
            index.map_or(0, |k| 0xFF00_0000 | (k as u32) << 16 | KIND_CHECK),
            if glows { GLOW_MARK } else { 0 },
        ],
    };
    for (k, argb) in marks.into_iter().enumerate() {
        put(&mut out, MARKER_Y * 64 + MARKER_X + k, argb);
    }
    Ok(out)
}

/// `widen`: an old skin has one arm and leg for both sides.
fn widen(rgba: &mut [u8]) {
    let hat = |i: usize| i / 64 < 32 && i % 64 >= 32;
    if (0..64 * 32).filter(|i| hat(*i)).all(|i| rgba[i * 4 + 3] >= 128) {
        (0..64 * 32).filter(|i| hat(*i)).for_each(|i| rgba[i * 4 + 3] = 0);
    }
    const PARTS: [[i32; 6]; 12] = [
        [4, 16, 16, 32, 4, 4],
        [8, 16, 16, 32, 4, 4],
        [0, 20, 24, 32, 4, 12],
        [4, 20, 16, 32, 4, 12],
        [8, 20, 8, 32, 4, 12],
        [12, 20, 16, 32, 4, 12],
        [44, 16, -8, 32, 4, 4],
        [48, 16, -8, 32, 4, 4],
        [40, 20, 0, 32, 4, 12],
        [44, 20, -8, 32, 4, 12],
        [48, 20, -16, 32, 4, 12],
        [52, 20, -8, 32, 4, 12],
    ];
    for [x0, y0, dx, dy, w, h] in PARTS {
        for y in 0..h {
            for x in 0..w {
                let from = get(rgba, ((y0 + y) * 64 + x0 + x) as usize);
                put(rgba, ((y0 + dy + y) * 64 + x0 + dx + (w - 1 - x)) as usize, from);
            }
        }
    }
}

/// What is known of the own skin.
#[derive(Debug)]
struct Own {
    read: Option<Carried>,
    /// `uploadedColour`, `uploadedType`
    uploaded: Option<(i32, Option<String>)>,
    checked: bool,
}

static OWN: Mutex<Own> = Mutex::new(Own { read: None, uploaded: None, checked: false });
static DONE: Mutex<Vec<Outcome>> = Mutex::new(Vec::new());

fn own<R>(f: impl FnOnce(&mut Own) -> R) -> R {
    f(&mut OWN.lock().unwrap_or_else(PoisonError::into_inner))
}

/// `ownColour`
pub fn own_colour() -> i32 {
    own(|o| match (&o.uploaded, &o.read) {
        (Some((colour, _)), _) => *colour,
        (None, Some(read)) => read.colour,
        (None, None) => READING,
    })
}
/// `ownType`
pub fn own_type() -> Option<String> {
    own(|o| match &o.uploaded {
        Some((_, name)) => name.clone(),
        None => o.read.and_then(|r| r.type_name()),
    })
}
/// `justUploaded`
pub fn just_uploaded() -> bool {
    own(|o| o.uploaded.is_some())
}
/// The colour and type the last upload put in.
pub fn uploaded() -> Option<(i32, Option<String>)> {
    own(|o| o.uploaded.clone())
}
pub fn own_is_read() -> bool {
    own(|o| o.read.is_some())
}

/// `tickOwn`: the first look at the own skin takes its colour and type into the settings.
pub fn own_read(read: Carried) {
    if own(|o| {
        o.read = Some(read);
        std::mem::replace(&mut o.checked, true)
    }) {
        return;
    }
    let mut config = (*config::get()).clone();
    let you = &mut config.player;
    let mut changed = false;
    if let Some(name) = read.type_name().filter(|name| you.skin_kind_adopted.as_deref() != Some(name)) {
        you.client_player_blood_kind = Some(name.trim_end_matches(GLOW_SUFFIX).to_owned());
        you.client_player_blood_glows = name.ends_with(GLOW_SUFFIX);
        log::info!("Simple Blood: took the blood type from your skin, {name}");
        you.skin_kind_adopted = Some(name);
        changed = true;
    }
    if read.colour >= 0 && read.colour != you.skin_colour_adopted {
        (you.skin_colour_adopted, you.client_player_blood_color) = (read.colour, read.colour);
        log::info!("Simple Blood: took the blood colour from your skin, #{:06X}", read.colour);
        changed = true;
    }
    if changed {
        config::save(&config);
        config::set(config);
    }
}

/// `adopted`: an upload went through.
pub fn adopted(colour: i32, name: Option<String>) {
    own(|o| o.uploaded = Some((colour, name.clone())));
    let note = |config: &mut config::Config| {
        config.player.skin_colour_adopted = colour;
        config.player.skin_kind_adopted = Some(name.clone().unwrap_or_default());
    };
    let mut now = (*config::get()).clone();
    note(&mut now);
    config::set(now);
    config::save_on_disk(note);
}

pub fn done(outcome: Outcome) {
    DONE.lock().unwrap_or_else(PoisonError::into_inner).push(outcome);
}
pub fn take_done() -> Vec<Outcome> {
    std::mem::take(&mut *DONE.lock().unwrap_or_else(PoisonError::into_inner))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_skin_gives_back_what_was_put_in() {
        let plain = vec![200u8; 64 * 64 * 4];
        assert_eq!(carried(&plain), Carried::NOTHING);
        assert_eq!(put_in(&plain, [64, 64], NONE, "", false), Err(Outcome::NoColour));
        let with = put_in(&plain, [64, 64], 0x12_3456, "bone+glow", false).unwrap();
        let read = carried(&with);
        assert_eq!((read.colour, read.type_name().as_deref()), (0x12_3456, Some("bone+glow")));
        assert_eq!(put_in(&with, [64, 64], 0x12_3456, "bone+glow", false), Err(Outcome::AlreadyThere));
        let without = put_in(&with, [64, 64], NONE, "", false).unwrap();
        assert_eq!(carried(&without), Carried::NOTHING);
    }

    #[test]
    fn an_old_skin_gets_its_other_leg() {
        let mut old = vec![0u8; 64 * 32 * 4];
        put(&mut old, 20 * 64 + 4, 0xFF01_0203);
        let new = put_in(&old, [64, 32], 5, "liquid", false).unwrap();
        assert_eq!(get(&new, 52 * 64 + 23), 0xFF01_0203);
        assert_eq!(carried(&new).colour, 5);
    }
}
