//! The play buttons of the sound page (`BloodSounds.togglePreview` and on).

use std::cell::RefCell;
use std::time::Instant;

use mod_api::{SoundPlay, SoundRef, SoundSource, SoundState};

use super::gfx::Cx;
use crate::config;
use crate::sound::Play;

#[derive(Default)]
struct Preview {
    looping: Option<&'static str>,
    next: Option<Instant>,
    last: Option<Instant>,
    sounds: Vec<SoundRef>,
    files: String,
    rng: Dice,
}

/// The random numbers of the pitches.
#[derive(Default)]
struct Dice(u64);

impl Dice {
    fn float(&mut self) -> f32 {
        if self.0 == 0 {
            self.0 = std::time::UNIX_EPOCH.elapsed().map_or(1, |d| d.as_nanos() as u64) | 1;
        }
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
}

thread_local! {
    static PREVIEW: RefCell<Preview> = RefCell::default();
}

pub fn playing() -> Option<&'static str> {
    PREVIEW.with_borrow(|p| p.looping)
}
pub fn files() -> String {
    PREVIEW.with_borrow(|p| p.files.clone())
}
pub fn sounding(cx: &Cx) -> bool {
    PREVIEW.with_borrow_mut(|p| {
        p.sounds.retain(|s| s.state(cx.host).is_some_and(|s| s != SoundState::Stopped));
        !p.sounds.is_empty()
    })
}

/// `stopPreview`
pub fn stop(cx: &Cx) {
    let old = PREVIEW.take();
    for sound in old.sounds {
        sound.stop(cx.host);
    }
}

/// `togglePreview`
pub fn toggle(cx: &Cx, which: &'static str) {
    let again = playing() == Some(which);
    stop(cx);
    if !again {
        PREVIEW.with_borrow_mut(|p| p.looping = Some(which));
    }
}

/// `previewTick`
pub fn tick(cx: &Cx) {
    let now = Instant::now();
    let Some(which) = playing() else { return };
    if PREVIEW.with_borrow(|p| p.last.is_some_and(|last| now.duration_since(last).as_millis() > 500)) {
        return stop(cx);
    }
    let due = PREVIEW.with_borrow_mut(|p| {
        p.last = Some(now);
        let due = p.next.is_none_or(|next| now >= next);
        if due {
            let gap = if matches!(which, "ARMOR" | "HITS") { 1400 } else { 1000 };
            p.next = Some(now + std::time::Duration::from_millis(gap));
        }
        due
    });
    if due {
        PREVIEW.with_borrow_mut(|p| preview(cx, p, which));
    }
}

fn plays(which: &str, r: &mut dyn FnMut() -> f32) -> Vec<Play> {
    const DRIP_LAVA: &str = "minecraft:block.pointed_dripstone.drip_lava";
    const DRIP_WATER: &str = "minecraft:block.pointed_dripstone.drip_water";
    const INTO_CAULDRON: &str = "minecraft:block.pointed_dripstone.drip_water_into_cauldron";
    const CHAIN_HIT: &str = "minecraft:block.chain.hit";
    match which {
        "HITS" => vec![(DRIP_LAVA, 0.7, 0.9 + r() * 0.2), ("simpleblood:hit.squelch", 0.35, 0.9 + r() * 0.2)],
        "LANDING" => vec![(DRIP_WATER, 0.45, 0.55 + r() * 0.25)],
        "LEDGE_DRIPS" => vec![(INTO_CAULDRON, 0.4, 0.45 + r() * 0.2)],
        "WOUND_DRIPS" => vec![(DRIP_LAVA, 0.4, 0.8 + r() * 0.3)],
        "SLAPS" => vec![("simpleblood:slap", 0.6, 0.85 + r() * 0.1)],
        "WATER" => vec![(INTO_CAULDRON, 0.3, 1.0 + r() * 0.25)],
        "HEAT" => vec![("simpleblood:sizzle", 0.125, 0.9 + r() * 0.2)],
        "PIECES" => vec![("simpleblood:giblet.land", 0.16, 0.9 + r() * 0.25)],
        "FOOTSTEPS" => vec![("minecraft:block.mud.step", 0.15, 1.25 + r() * 0.25)],
        "TEARS" => crate::sound::tear_plays(r),
        "COUGHS" => crate::sound::cough_plays(r),
        _ => {
            let base = 0.85 + r() * 0.3;
            vec![
                (CHAIN_HIT, 0.8, base),
                (CHAIN_HIT, 0.8, base + 0.08 + r() * 0.1),
                ("minecraft:block.anvil.land", 0.4, 1.5 + r() * 0.35),
            ]
        }
    }
}

/// `preview`: one sound of a kind, at the listener.
fn preview(cx: &Cx, p: &mut Preview, which: &'static str) {
    let config = config::get();
    let a = &config.audio;
    let percent = match which {
        "HITS" => a.hit_volume,
        "LANDING" => a.landing_volume,
        "LEDGE_DRIPS" => a.ledge_drip_volume,
        "WOUND_DRIPS" => a.wound_drip_volume,
        "SLAPS" => a.slap_volume,
        "WATER" => a.water_volume,
        "HEAT" => a.heat_volume,
        "PIECES" => a.piece_volume,
        "FOOTSTEPS" => a.footstep_volume,
        "ARMOR" => a.armor_volume,
        "TEARS" => a.tear_volume,
        _ => a.cough_volume,
    };
    if a.is_muted(which) || percent <= 0 {
        p.files = "muted".into();
        return;
    }
    let (volume, pitch) = (percent as f32 / 100.0 * config.sound_volume_multiplier(), config.sound_pitch_multiplier());
    let mut names: Vec<&str> = Vec::new();
    for (event, v, f) in plays(which, &mut || p.rng.float()) {
        let mut sound = SoundPlay::ui(event);
        sound.source = SoundSource::Master;
        (sound.volume, sound.pitch) = (v * volume, f * pitch);
        p.sounds.extend(cx.host.play_local_sound(&sound, 0));
        if p.sounds.len() > 8 {
            p.sounds.remove(0);
        }
        names.push(event.split_once(':').map_or(event, |e| e.1));
    }
    p.files = names.join(" + ");
}
