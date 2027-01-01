// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The menu's music and sounds.
pub mod effects;
pub mod mixer;
pub mod synth;
pub mod tracks;
mod ears;
mod pcm;
mod vorbis;

use crate::{config, tips::{self, Tip}};
use mixer::{Mode, Wanted};
use mod_api::{ClientHost, SoundSource, StreamSpec};
use std::{path::PathBuf, sync::{Arc, Mutex}};

type Read = Arc<dyn Fn(&str) -> Option<Vec<u8>> + Send + Sync>;

/// How files are read from the resource packs.
static FILES: Mutex<Option<Read>> = Mutex::new(None);

/// Takes the way to read the mod's files, and lists the music again.
pub fn set_files(read: Read, folder: PathBuf) {
    *FILES.lock().unwrap_or_else(|e| e.into_inner()) = Some(read);
    std::thread::spawn(move || tracks::load(Some(&folder)));
}

fn file(name: &str) -> Option<Vec<u8>> {
    let read = FILES.lock().unwrap_or_else(|e| e.into_inner()).clone()?;
    read(name)
}

fn seeded() -> crate::mth::Random {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    crate::mth::Random::new(now.map_or(0, |t| t.as_nanos() as i64))
}

/// What the menu shows, as far as it is heard.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Shown {
    /// No menu: a world, or nothing yet.
    #[default]
    Nothing,
    Scene,
    /// On the way between the scene and space, so far out.
    Between(f32),
    Space,
    /// Thrown out of a world.
    ThrownOut,
}

static SHOWN: Mutex<Shown> = Mutex::new(Shown::Nothing);

pub fn set_shown(shown: Shown) {
    *SHOWN.lock().unwrap_or_else(|e| e.into_inner()) = shown;
}

fn shown() -> Shown {
    *SHOWN.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether the game's own music stays silent: the mod's plays, or the player wants none in the menu.
pub fn silences_game(host: &dyn ClientHost) -> bool {
    let (enabled, music) = config::read(|c| (c.enabled, c.music));
    enabled && host.local_player().is_none() && (!music || mixer::available() && !tracks::all().is_empty())
}

fn open(host: &dyn ClientHost) -> Option<[mod_api::AudioStreamRef; 2]> {
    let stream = |source| host.open_audio_stream(&StreamSpec::new(mixer::RATE, 2, source)).ok();
    Some([stream(SoundSource::Music)?, stream(SoundSource::Ambient)?])
}

pub fn tick(host: &dyn ClientHost) {
    if std::mem::take(&mut mixer::shared().played) {
        tips::show(Tip::Music);
    }
    let in_world = host.local_player().is_some();
    let shown = if in_world { Shown::Nothing } else { shown() };
    let scene = crate::settings::SCENES[crate::scene()];
    let c = config::get();
    let mode = match shown {
        _ if !c.music || !c.enabled => Mode::Off(1.5),
        Shown::Nothing if in_world => Mode::Off(2.4),
        Shown::Nothing => Mode::Off(1.5),
        Shown::ThrownOut => Mode::Off(0.6),
        Shown::Scene => Mode::Scene { scene, away: 0.0 },
        Shown::Between(away) => Mode::Scene { scene, away },
        Shown::Space => Mode::Space,
    };
    if shown != Shown::Nothing && !mixer::available() {
        let out = open(host);
        mixer::shared().out = out;
        mixer::start();
    }
    let pinned = c.tracks.into_iter().find(|(s, _)| s == scene).map(|(_, track)| track);
    mixer::shared().wanted = Wanted { mode, pinned, volume: c.music_volume, ambience: c.ambience };
    let heard = matches!(shown, Shown::Scene | Shown::Between(_));
    effects::tick(host, if heard { scene } else { "" }, shown != Shown::Nothing);
}
