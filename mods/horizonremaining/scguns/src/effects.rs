// Gun sounds that follow whoever made them, and the smoke ring, both built on the client from a short message.
// Linked to: guns, guns/mobs (they send), particles (`ring_particle`).

use crate::locks::MutexExt;
use crate::particles::ring_particle;
use mod_api::*;
use std::sync::Mutex;

// Range (blocks) of handling sounds and of the shot.
pub const HANDLING_RANGE: f64 = 10.0;
pub const SHOT_RANGE: f64 = 32.0;
// For how many ticks a sound is followed.
const FOLLOW_TICKS: u32 = 100;

// A gun sound: who made it (entity number), volume up close, range, and whether the shooter already heard it.
#[derive(Clone)]
pub struct Cue {
    pub name: String,
    pub emitter: u32,
    pub volume: f32,
    pub pitch: f32,
    pub range: f64,
    pub heard_by_emitter: bool,
}

// A ring of particles around a point.
#[derive(Clone)]
pub struct Ring {
    pub particle: String,
    pub center: [f64; 3],
    pub radius: f64,
    pub spread: f64,
    pub count: i32,
}

impl PayloadCodec for Cue {
    fn encode(&self, writer: &mut PayloadWriter) {
        writer.string(&self.name);
        writer.var_int(self.emitter as i32);
        writer.finite_f64(f64::from(self.volume));
        writer.finite_f64(f64::from(self.pitch));
        writer.finite_f64(self.range);
        writer.bool(self.heard_by_emitter);
    }

    fn decode(reader: &mut PayloadReader<'_>) -> Result<Self, PayloadDecodeError> {
        Ok(Cue {
            name: reader.string()?,
            emitter: reader.var_int()? as u32,
            volume: reader.finite_f64()? as f32,
            pitch: reader.finite_f64()? as f32,
            range: reader.finite_f64()?,
            heard_by_emitter: reader.bool()?,
        })
    }

    fn schema(_: &mut Vec<std::any::TypeId>) -> u64 {
        payload_schema_leaf("scguns:cue/1")
    }
}

impl PayloadCodec for Ring {
    fn encode(&self, writer: &mut PayloadWriter) {
        writer.string(&self.particle);
        for value in self.center {
            writer.finite_f64(value);
        }
        writer.finite_f64(self.radius);
        writer.finite_f64(self.spread);
        writer.var_int(self.count);
    }

    fn decode(reader: &mut PayloadReader<'_>) -> Result<Self, PayloadDecodeError> {
        Ok(Ring {
            particle: reader.string()?,
            center: [
                reader.finite_f64()?,
                reader.finite_f64()?,
                reader.finite_f64()?,
            ],
            radius: reader.finite_f64()?,
            spread: reader.finite_f64()?,
            count: reader.var_int()?.clamp(0, 128),
        })
    }

    fn schema(_: &mut Vec<std::any::TypeId>) -> u64 {
        payload_schema_leaf("scguns:ring/1")
    }
}

struct Playing {
    sound: SoundRef,
    emitter: u32,
    volume: f32,
    range: f64,
    age: u32,
}

static CUE_MESSAGE: Mutex<Option<ToClient<Cue>>> = Mutex::new(None);
static RING_MESSAGE: Mutex<Option<ToClient<Ring>>> = Mutex::new(None);
static CUES: Mutex<Vec<Cue>> = Mutex::new(Vec::new());
static RINGS: Mutex<Vec<Ring>> = Mutex::new(Vec::new());
static PLAYING: Mutex<Vec<Playing>> = Mutex::new(Vec::new());

pub fn keep(cue: ToClient<Cue>, ring: ToClient<Ring>) {
    *CUE_MESSAGE.guard() = Some(cue);
    *RING_MESSAGE.guard() = Some(ring);
}

pub fn received_cue(cue: Cue) -> Result<(), String> {
    CUES.guard().push(cue);
    Ok(())
}

pub fn received_ring(ring: Ring) -> Result<(), String> {
    RINGS.guard().push(ring);
    Ok(())
}

pub fn send_cue(host: &mut dyn ServerHost, level: LevelRef, at: [f64; 3], cue: Cue) {
    if let Some(token) = CUE_MESSAGE.guard().as_ref() {
        let _ = token.send_near(host, level, at, cue.range + 6.0, None, &cue);
    }
}

pub fn send_ring(host: &mut dyn ServerHost, level: LevelRef, ring: Ring) {
    if let Some(token) = RING_MESSAGE.guard().as_ref() {
        let _ = token.send_near(host, level, ring.center, 32.0, None, &ring);
    }
}

// Volume by distance: full up close, 75% at half the range and zero at its end.
pub fn loudness(distance: f64, range: f64) -> f64 {
    let part = (distance / range.max(0.1)).clamp(0.0, 1.0);
    if part <= 0.5 {
        1.0 - 0.5 * part
    } else {
        0.75 * (1.0 - part) * 2.0
    }
}

// Where the sound should be and how far from the ear: the player's own goes with the camera.
fn place(host: &dyn ClientHost, emitter: u32) -> Option<([f64; 3], f64)> {
    let ear = host.camera()?.position;
    let own = host
        .local_player()
        .is_some_and(|player| player.entity().id() == emitter);
    if own {
        return Some((ear, 0.0));
    }
    let at = host.entity(emitter)?.eye_position(host)?;
    let away = (0..3)
        .map(|axis| (at[axis] - ear[axis]).powi(2))
        .sum::<f64>()
        .sqrt();
    Some((at, away))
}

// Plays a sound on this client and starts following it.
pub fn play(host: &mut dyn ClientHost, cue: &Cue) {
    let Some((at, away)) = place(host, cue.emitter) else {
        return;
    };
    let mut sound = SoundPlay::at(&cue.name, SoundSource::Players, at).with_pitch(cue.pitch);
    sound.attenuation = SoundAttenuation::None;
    let volume = cue.volume.min(1.0);
    sound.volume = (f64::from(volume) * loudness(away, cue.range)).max(0.001) as f32;
    if let Some(sound) = host.play_local_sound(&sound, 0) {
        PLAYING.guard().push(Playing {
            sound,
            emitter: cue.emitter,
            volume,
            range: cue.range,
            age: 0,
        });
    }
}

pub fn client_tick(host: &mut dyn ClientHost, particle_key: impl Fn(&str) -> Option<ParticleKey>) {
    let mut playing = std::mem::take(&mut *PLAYING.guard());
    playing.retain_mut(|entry| {
        entry.age += 1;
        let Some((at, away)) = place(host, entry.emitter) else {
            return false;
        };
        let _ = entry.sound.set_position(host, at);
        // A zero volume would stop the sound for good: keep a tiny bit, so it comes back when near.
        let volume = (f64::from(entry.volume) * loudness(away, entry.range)).max(0.001);
        let _ = entry.sound.fade(host, volume as f32, 1);
        entry.age < FOLLOW_TICKS
    });
    PLAYING.guard().extend(playing);

    let cues = std::mem::take(&mut *CUES.guard());
    for cue in cues {
        let own = host
            .local_player()
            .is_some_and(|player| player.entity().id() == cue.emitter);
        if !(own && cue.heard_by_emitter) {
            play(host, &cue);
        }
    }

    let rings = std::mem::take(&mut *RINGS.guard());
    for ring in rings {
        let Some(key) = particle_key(&ring.particle) else {
            continue;
        };
        let options = ParticleOptions::simple(key);
        for _ in 0..ring.count {
            let rolls = std::array::from_fn(|_| crate::guns::random());
            let (offset, velocity) = ring_particle(ring.radius, ring.spread, rolls);
            let at = std::array::from_fn(|axis| ring.center[axis] + offset[axis]);
            let _ = host.add_particle(&options, at, velocity);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn o_volume_segue_a_curva() {
        for (distance, expected) in [(0.0, 1.0), (5.0, 0.75), (7.5, 0.375), (10.0, 0.0), (30.0, 0.0)] {
            assert!((loudness(distance, 10.0) - expected).abs() < 1e-9);
        }
    }
}
