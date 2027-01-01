// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! What the face editor and the scene tell each other.
use super::rig::{self, Rig};
use std::sync::{Arc, Mutex, MutexGuard};

struct Desk {
    own_name: String,
    /// The worn skin's RGBA.
    skin: Option<Arc<Vec<u8>>>,
    /// The rig being edited, shown in the scene before it is saved.
    tried: Option<Rig>,
    version: u64,
}

static DESK: Mutex<Desk> = Mutex::new(Desk { own_name: String::new(), skin: None, tried: None, version: 0 });

fn desk() -> MutexGuard<'static, Desk> {
    DESK.lock().unwrap_or_else(|e| e.into_inner())
}

/// The scene tells which skin it wears, `own_name` being the player's.
pub fn tell_worn(own_name: &str, skin: Vec<u8>) {
    let mut desk = desk();
    (desk.own_name, desk.skin) = (own_name.to_owned(), Some(Arc::new(skin)));
}

/// The name the worn skin's rig is kept under, and the skin.
pub fn worn() -> Option<(String, Arc<Vec<u8>>)> {
    let desk = desk();
    Some((rig::key(&desk.own_name), desk.skin.clone()?))
}

/// Shows a rig in the scene, or with `None` again the saved one.
pub fn try_on(rig: Option<Rig>) {
    let mut desk = desk();
    desk.tried = rig;
    desk.version += 1;
}

/// Another number each time the scene's rig may have changed.
pub fn version() -> u64 {
    desk().version
}

/// The rig for the scene.
pub fn rig() -> Rig {
    let (tried, own_name) = {
        let desk = desk();
        (desk.tried.clone(), desk.own_name.clone())
    };
    tried.unwrap_or_else(|| rig::load(&rig::key(&own_name)))
}
