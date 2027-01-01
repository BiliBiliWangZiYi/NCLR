// JackFredLib's `CustomToastImpl.extractRenderState`, for the toasts of this mod among all mods'.

use super::*;
use horizon_client::hud::rgba;
use horizon_gameplay::api_values::TryIntoEngine;
use mod_chesttracker::toast::{ICON, Look, PADDING, look};

fn abgr(c: u32) -> u32 {
    rgba((c >> 16) as u8, (c >> 8) as u8, c as u8, (c >> 24) as u8)
}

fn draw(look: &Look, toast: &SystemToast, multiplier: f64, atlas: &HudAtlas, batch: &mut HudBatch, y: f32) {
    let beside = 2 * PADDING + PADDING + ICON;
    let split = |m| atlas.font.split_formatted(m, (200 - beside) as f32);
    let lines = toast.message.as_ref().map_or_else(Vec::new, split);
    let widest = lines.iter().chain([&toast.title]).map(|t| atlas.font.width_text(t).ceil() as i32).max();
    let width = widest.unwrap_or(0) + beside;
    let text_height = 7 + (1 + lines.len() as i32) * 11;
    let height = (text_height.max(ICON) + 31) / 32 * 32;
    let shown = toast.slide.fully_for as f64 / (toast.display_time() * multiplier);
    let x = batch.width - width as f32 * toast.slide.portion;
    let calls: Vec<_> =
        look.draws([width, height], shown as f32).iter().filter_map(|d| d.try_into_engine(&()).ok()).collect();
    horizon_client::hud_layout::paint_translated(batch, atlas, &calls, [x, y]);
    let left = x + (2 * PADDING + ICON) as f32;
    let title_y = if lines.is_empty() { 12.0 } else { 7.0 };
    batch.text_styled(atlas, &toast.title, left, y + title_y, abgr(look.title), false);
    for (i, line) in lines.iter().enumerate() {
        batch.text_styled(atlas, line, left, y + 7.0 + 11.0 * (i + 1) as f32, abgr(look.message), false);
    }
}

/// `ModToasts::show` with this mod's toasts drawn their own way; None while there are none.
pub(in crate::game) fn show(
    toasts: &mut ModToasts,
    multiplier: f64,
    atlas: &HudAtlas,
    batch: &mut HudBatch,
    hidden: bool,
) -> Option<Option<bool>> {
    let ours = |own: &OwnToast| own.token.as_deref().and_then(look);
    if !toasts.queue.iter().any(|own| ours(own).is_some()) {
        return None;
    }
    let mut sound = None;
    toasts.queue.retain_mut(|own| {
        let Some(slot) = own.toast.slot else { return true };
        let (changed, finished) = own.toast.update(multiplier);
        sound = sound.or(changed);
        if !finished && !hidden {
            let y = 32.0 * slot as f32;
            match ours(own) {
                Some(look) => draw(&look, &own.toast, multiplier, atlas, batch, y),
                None => own.toast.draw(atlas, batch, y),
            }
        }
        !finished
    });
    Some(sound)
}
