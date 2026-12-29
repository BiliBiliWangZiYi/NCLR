//! One-way frame publication and a single, checked user press in the other
//! direction. A modal screen invalidates the previous frame and its press.
use std::cell::Cell;
use std::sync::{
    Mutex, OnceLock,
    atomic::{AtomicU64, Ordering},
};

const IDS: [&str; 16] = [
    "singleplayer",
    "multiplayer",
    "minecraft-realms",
    "options",
    "quit-game",
    "friends",
    "language",
    "accessibility-settings",
    "mods",
    "back-to-game",
    "disconnect",
    "statistics",
    "advancements",
    "world-options",
    "server-links",
    "splitscreen-settings",
];
fn bit(id: &str) -> u64 {
    IDS.iter().position(|s| *s == id).map_or(0, |n| 4 << n)
}
static VISIBLE: AtomicU64 = AtomicU64::new(0);
// Keep the cover decision with the submitted frame. Two consecutive frames
// may have identical controls even though the user selected the native menu.
const COVERED: u64 = 1 << 63;
static PRESS: Mutex<Option<(u64, String, String)>> = Mutex::new(None);
static PRESENTER: OnceLock<extern "C" fn(u64) -> bool> = OnceLock::new();
thread_local! { static FRAME: Cell<u64> = const { Cell::new(0) }; }

/// The launcher installs one process-lifetime, main-thread callback. It can
/// decline a page (no layout, native escape, launcher parked, etc.).
pub fn set_presenter(presenter: extern "C" fn(u64) -> bool) {
    let _ = PRESENTER.set(presenter);
}

/// Called after all screens/overlays have registered their controls, but
/// before the GPU submission. Only end() publishes input for a drawn frame.
pub fn prepare_overlay() -> bool {
    let frame = FRAME.get() & !COVERED;
    let covered =
        matches!(frame & 3, 1 | 2) && PRESENTER.get().is_some_and(|present| present(frame));
    FRAME.set(if covered { frame | COVERED } else { frame });
    covered
}

pub fn begin(page: u64) {
    FRAME.set(page);
}
pub fn allow(id: &str) {
    if FRAME.get() != 0 {
        FRAME.set(FRAME.get() | bit(id));
    }
}
fn publish(frame: u64) {
    if VISIBLE.swap(frame, Ordering::AcqRel) != frame {
        if let Ok(mut p) = PRESS.lock() {
            *p = None;
        }
    }
}
pub fn end() {
    publish(FRAME.replace(0));
}
pub fn reset() {
    begin(0);
    publish(0);
}
pub fn visible() -> u64 {
    VISIBLE.load(Ordering::Acquire) & !COVERED
}
pub fn covered() -> bool {
    VISIBLE.load(Ordering::Acquire) & COVERED != 0
}
pub fn submit(id: &str, target: &str) -> bool {
    let Ok(mut slot) = PRESS.lock() else {
        return false;
    };
    let frame = visible();
    if slot.is_some() || frame & 3 == 0 {
        return false;
    }
    let key = if id == "server" {
        if frame & 3 != 1
            || target.is_empty()
            || target.len() > 255
            || !target
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b".-:[]_".contains(&c))
        {
            return false;
        }
        "multiplayer"
    } else {
        id
    };
    if frame & bit(key) == 0 {
        return false;
    }
    *slot = Some((
        frame,
        key.to_owned(),
        if id == "server" {
            target.to_owned()
        } else {
            String::new()
        },
    ));
    true
}
pub fn take() -> Option<(u64, String, String)> {
    let (frame, key, address) = PRESS.lock().ok()?.take()?;
    (visible() == frame).then_some((frame & 3, key, address))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn foreground_only() {
        static PREPARED: AtomicU64 = AtomicU64::new(0);
        extern "C" fn present(mask: u64) -> bool {
            PREPARED.store(mask, Ordering::Relaxed);
            mask & 3 == 1
        }
        reset();
        set_presenter(present);
        begin(1);
        allow("multiplayer");
        assert!(prepare_overlay());
        assert_eq!(PREPARED.load(Ordering::Relaxed), 1 | bit("multiplayer"));
        assert_eq!(visible(), 0);
        assert!(!covered());
        assert!(!submit("multiplayer", ""));
        end();
        assert!(covered());
        assert_eq!(visible(), 1 | bit("multiplayer"));
        assert!(!submit("singleplayer", ""));
        assert!(!submit("server", "file:///private"));
        assert!(submit("server", "example.org:25565"));
        assert!(!submit("server", "another"));
        assert_eq!(
            take(),
            Some((1, "multiplayer".to_owned(), "example.org:25565".to_owned()))
        );
        assert!(submit("multiplayer", ""));
        begin(2);
        allow("back-to-game");
        assert!(!prepare_overlay()); // A title-only layout leaves pause intact.
        assert!(covered()); // Pending HUD changes must not unmask a skipped frame.
        assert_eq!(visible(), 1 | bit("multiplayer"));
        end();
        assert!(!covered());
        assert!(take().is_none());
        assert!(!submit("multiplayer", ""));
        assert!(submit("back-to-game", ""));
        begin(1);
        allow("multiplayer");
        assert!(prepare_overlay());
        // The renderer skipped this frame. The next frame has a modal over the title.
        assert_eq!(visible(), 2 | bit("back-to-game"));
        begin(0);
        begin(1);
        allow("multiplayer");
        begin(0);
        assert!(!prepare_overlay());
        end();
        assert!(take().is_none());
        assert_eq!(visible(), 0);
        assert!(!covered());

        // Explicit escape: same screen and same actions, but the first
        // uncovered frame hasn't been submitted yet.
        let title = 1 | bit("multiplayer");
        begin(title);
        assert!(prepare_overlay());
        end();
        begin(title);
        assert!(covered());
        end();
        assert_eq!(visible(), title);
        assert!(!covered());
        reset();
    }
}
