//! JackFredLib's `CustomToast`: the mod's icon beside the text, and a bar along the bottom. The
//! game keeps the toast's place, time and sound; its token says how `game/toast.rs` draws it.
use crate::gui::sprite;
use mod_api::*;
use std::cell::Cell;

const INTEGRITY: &str = "chesttracker:integrity";
const WHITE: &str = "minecraft:toast/recipe";
const DARK: &str = "minecraft:toast/advancement";
/// `CustomToastImpl.IMAGE_SIZE` and `DEFAULT_PADDING`, which both backgrounds' borders match.
pub const ICON: i32 = 20;
pub const PADDING: i32 = 6;

thread_local! {
    static INTEGRITY_PROGRESS: Cell<f32> = const { Cell::new(0.0) };
    static NEXT: Cell<u32> = const { Cell::new(0) };
}

/// `ToastFormat`: title, message and bar.
pub struct Look {
    sprite: &'static str,
    icon: (&'static str, i32),
    pub title: u32,
    pub message: u32,
    bar: u32,
    progress: Option<f32>,
}

/// How a toast of this mod looks; None for anyone else's.
pub fn look(token: &str) -> Option<Look> {
    if token == INTEGRITY {
        let progress = Some(INTEGRITY_PROGRESS.get());
        let icon = ("chesttracker", 16);
        return Some(Look { sprite: WHITE, icon, title: 0xFF50_0050, message: 0xFF00_0000, bar: 0xFF40_4040, progress });
    }
    let (kind, _) = token.strip_prefix("chesttracker:dark/")?.split_once('/')?;
    let icon = if kind == "whereisit" { ("whereisit", 256) } else { ("chesttracker", 16) };
    Some(Look { sprite: DARK, icon, title: 0xFFFF_FF00, message: 0xFFFF_FFFF, bar: 0xFFFF_FF00, progress: None })
}

impl Look {
    /// The background, the icon and the bar; `shown` is how much of its time has passed.
    pub fn draws(&self, [w, h]: [i32; 2], shown: f32) -> Vec<GuiDraw> {
        let mut out = sprite::draws(self.sprite, [0, 0, w, h], 0xFFFF_FFFF);
        let (mod_id, size) = self.icon;
        if let Ok(id) = Identifier::from_parts(mod_id, "textures/gui/toast_icon.png") {
            out.push(GuiDraw::Texture {
                id,
                x: PADDING,
                y: PADDING,
                w: ICON,
                h: ICON,
                uv: [0.0; 2],
                src: [size; 2],
                tex: [size; 2],
                color: 0xFFFF_FFFF,
            });
        }
        let progress = self.progress.unwrap_or(shown).clamp(0.0, 1.0);
        if progress != 0.0 {
            let x1 = 3 + ((w - 6) as f32 * progress) as i32;
            out.push(GuiDraw::Fill { x0: 3, y0: h - 5, x1, y1: h - 3, color: self.bar });
        }
        out
    }
}

/// Reads the backgrounds' scaling while there is a host to read it with.
fn prepare() {
    for s in [WHITE, DARK] {
        let _ = sprite::draws(s, [0, 0, 32, 32], 0);
    }
}

/// `ToastFormat.DARK` with `progressShowsVisibleTime`.
pub fn dark(mod_id: &str, title: Text, message: Text) -> ModToast {
    let n = NEXT.replace(NEXT.get().wrapping_add(1));
    ModToast::new(title).description(message).token(&format!("chesttracker:dark/{mod_id}/{n}"))
}
pub fn send(h: &dyn ClientHost, toast: ModToast) {
    prepare();
    if let Err(e) = h.add_toast(toast) {
        log::debug!("toast not shown: {e:?}");
    }
}

/// `MemoryIntegrity.toast`, which `expiresWhenProgressComplete(2500)`.
pub fn integrity(h: &dyn ClientHost, title: Text, message: Text, progress: f32) {
    INTEGRITY_PROGRESS.set(progress);
    send(h, ModToast::new(title).description(message).display_time(2500).token(INTEGRITY));
}
