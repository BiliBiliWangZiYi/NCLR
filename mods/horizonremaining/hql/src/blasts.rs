//! The particles of explosions, left out: those of the player's own Wither Impact, or all.

use crate::digs::held_id;
use crate::lockable;
use mod_api::{ClientHost, Hand, ParticleKey};
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock, PoisonError};

pub const KEY: &str = "blast_hide";
pub const NAME: &str = "hql.blast";
/// None is left out, the player's own are, or all.
pub const MODES: [&str; 3] = ["hql.blast.off", "hql.blast.mine", "hql.blast.all"];
const MINE: u8 = 1;
const ALL: u8 = 2;
/// The swords that take the Wither Scrolls.
const BLADES: [&str; 5] = ["HYPERION", "ASTRAEA", "SCYLLA", "VALKYRIE", "NECRON_BLADE"];
/// How long after a click its explosion may come, in milliseconds, and how far from there: the
/// click carries the player ten blocks away first.
const LASTS: u64 = 1000;
const REACH: f64 = 18.0;

type Point = [f64; 3];
/// The two kinds an explosion is made of.
pub static KINDS: OnceLock<[ParticleKey; 2]> = OnceLock::new();
static MODE: AtomicU8 = AtomicU8::new(0);
/// Where the player last clicked with such a sword, and until when that counts.
static CAST: Mutex<Option<(Point, u64)>> = Mutex::new(None);

/// The place of the one chosen.
pub fn chosen(host: &dyn ClientHost) -> usize {
    host.setting_choice(KEY).map_or(0, |n| (n as usize).min(MODES.len() - 1))
}
/// Each tick: what is asked for, and a click too old is forgotten.
pub fn follow(host: &dyn ClientHost) {
    MODE.store(if lockable(host) { chosen(host) as u8 } else { 0 }, Relaxed);
    let mut cast = CAST.lock().unwrap_or_else(PoisonError::into_inner);
    if cast.is_some_and(|(_, until)| host.millis() >= until) {
        *cast = None;
    }
}
/// The player uses what they hold.
pub fn uses(host: &dyn ClientHost) {
    if MODE.load(Relaxed) == MINE && BLADES.contains(&held_id(host.local_held_stack(Hand::Main).as_ref()).as_str())
        && let Some(at) = host.local_player().and_then(|p| p.entity().eye_position(host))
    {
        *CAST.lock().unwrap_or_else(PoisonError::into_inner) = Some((at, host.millis() + LASTS));
    }
}
/// Whether a particle about to be made is left out.
pub fn clears(kind: ParticleKey, at: Point) -> bool {
    let mode = MODE.load(Relaxed);
    mode != 0 && KINDS.get().is_some_and(|kinds| kinds.contains(&kind)) && hidden(mode, CAST.try_lock().ok().and_then(|c| *c).map(|c| c.0), at)
}
/// Whether an explosion at `at` is left out, the player having clicked at `cast`.
fn hidden(mode: u8, cast: Option<Point>, at: Point) -> bool {
    mode == ALL || mode == MINE && cast.is_some_and(|cast| (0..3).map(|n| (cast[n] - at[n]).powi(2)).sum::<f64>() < REACH * REACH)
}

#[cfg(test)]
mod tests {
    use super::{ALL, MINE, hidden};

    #[test]
    fn explosions_are_left_out_as_asked() {
        let cast = Some([100.0, 70.0, -20.0]);
        // Ten blocks further, where the click leads, and a little around.
        let (near, far) = ([112.0, 72.0, -22.0], [130.0, 70.0, -20.0]);
        assert!(!hidden(0, cast, near), "off");
        assert!(hidden(MINE, cast, near) && !hidden(MINE, cast, far) && !hidden(MINE, None, near));
        assert!(hidden(ALL, None, far) && hidden(ALL, cast, near));
    }
}