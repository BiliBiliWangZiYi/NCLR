// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! The pictures of the worlds in the list. The engine reads their files, and the game keeps those
//! last seen as textures.
use mod_api::{ClientHost, Identifier};
use std::sync::{Mutex, MutexGuard};

pub const SIDE: usize = 64;
const SLOTS: usize = 48;
/// Before an address in place of a world's folder; no folder has it in its name.
pub const SERVER: &str = "server:";

#[derive(Default)]
struct Slot {
    folder: String,
    /// The picture is in the slot's texture.
    ready: bool,
    seen: u64,
}

#[derive(Default)]
struct Icons {
    slots: Vec<Slot>,
    /// How many of the slots have a texture.
    made: usize,
    clock: u64,
    asked: Vec<String>,
    read: Vec<(String, Vec<u8>)>,
}

static ICONS: Mutex<Option<Icons>> = Mutex::new(None);

struct Held(MutexGuard<'static, Option<Icons>>);

impl Held {
    fn get(&mut self) -> &mut Icons {
        self.0.get_or_insert_default()
    }
}

fn icons() -> Held {
    Held(ICONS.lock().unwrap_or_else(|e| e.into_inner()))
}

fn texture(slot: usize) -> String {
    format!("dreamsmenu:world_icon/{slot}")
}

impl Icons {
    /// The slot with this world's picture; one without is asked for.
    fn find(&mut self, folder: &str) -> Option<usize> {
        self.clock += 1;
        let clock = self.clock;
        if let Some(i) = self.slots.iter().position(|s| s.folder == folder) {
            self.slots[i].seen = clock;
            return self.slots[i].ready.then_some(i);
        }
        let slot = Slot { folder: folder.to_owned(), ready: false, seen: clock };
        if self.slots.len() < SLOTS {
            self.slots.push(slot);
        } else if let Some(oldest) = self.slots.iter_mut().min_by_key(|s| s.seen) {
            *oldest = slot;
        }
        self.asked.push(folder.to_owned());
        None
    }
}

/// The texture with the world's picture, once it is there.
pub fn name(folder: &str) -> Option<String> {
    icons().get().find(folder).map(texture)
}

/// Whose pictures are to be read.
pub fn take_asked() -> Vec<String> {
    std::mem::take(&mut icons().get().asked)
}

/// Brings a picture, 64 pixels square.
pub fn bring(folder: String, rgba: Vec<u8>) {
    if rgba.len() == SIDE * SIDE * 4 {
        icons().get().read.push((folder, rgba));
    }
}

/// Worlds may have other pictures now.
pub fn forget() {
    let mut held = icons();
    let icons = held.get();
    icons.asked.clear();
    icons.read.clear();
    icons.slots.iter_mut().for_each(|slot| *slot = Slot::default());
}

/// Gives the pictures that were read to the game.
pub fn tick(host: &mut dyn ClientHost) {
    let mut held = icons();
    let icons = held.get();
    for (folder, rgba) in std::mem::take(&mut icons.read) {
        let Some(i) = icons.slots.iter().position(|s| s.folder == folder) else { continue };
        let side = SIDE as u32;
        while icons.made <= i {
            let Ok(id) = Identifier::parse(&texture(icons.made)) else { return };
            if let Err(e) = host.create_dynamic_texture(&id, side, side, &rgba) {
                eprintln!("dreamsmenu: no texture for the worlds' pictures: {e:?}");
                return;
            }
            icons.made += 1;
        }
        let Ok(id) = Identifier::parse(&texture(i)) else { return };
        icons.slots[i].ready = host.update_dynamic_texture(&id, side, side, &rgba).is_ok();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_not_seen_for_longest_makes_room() {
        let mut icons = Icons::default();
        for i in 0..SLOTS {
            assert_eq!(icons.find(&i.to_string()), None);
        }
        icons.slots[0].ready = true;
        assert_eq!(icons.find("0"), Some(0));
        assert_eq!(icons.find("new"), None);
        assert_eq!(icons.slots[1].folder, "new");
        assert_eq!((icons.asked.len(), icons.slots.len()), (SLOTS + 1, SLOTS));
    }
}
