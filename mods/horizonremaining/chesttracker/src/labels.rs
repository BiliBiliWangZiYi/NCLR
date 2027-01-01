//! `NameRenderer`: the names of remembered containers near the player.
use crate::config::{ct, wii};
use crate::metadata::NameRenderMode;
use crate::util::Pos;
use crate::wii::render::{self, Label};
use crate::{providers, storage};
use mod_api::*;

/// `scheduleLabels`; `looked_at` is the block under the crosshair.
fn schedule(h: &dyn ClientHost, looked_at: Option<Pos>) -> Vec<Label> {
    let mut out: Vec<Label> = Vec::new();
    if ct().debug.disable_container_names {
        return out;
    }
    let Some(current) = providers::current_key(h) else { return out };
    let Some(player) = h.local_player().and_then(|p| p.entity().position(h)) else { return out };
    let host = h;
    storage::with_bank(|b| {
        let mode = b.metadata.compatibility.name_render_mode;
        let Some(key) = b.keys.get(&current).filter(|_| mode != NameRenderMode::Disabled) else { return };
        let label = |pos: Pos, text: Text| {
            let [x, y, z] = key.memories[&pos].center(pos);
            Label { at: [x, y + 1.0, z], text, background_through_walls: true }
        };
        let name = |pos: Pos| {
            let name = key.render_name(host, &b.metadata, pos, &key.memories[&pos])?;
            (!render::is_blocked(host, &name)).then_some(name)
        };
        let named = |pos: &Pos| key.memories.get(pos).is_some_and(|m| key.has_custom_name(*pos, m));
        let focused = looked_at.map(|p| key.root(p)).filter(named);
        if mode == NameRenderMode::Full {
            let range = ct().rendering.name_range;
            let range = f64::from(range * range);
            let already = render::rendered_with_names();
            for pos in key.memories.keys().filter(|p| named(p)) {
                let distance: f64 = (0..3).map(|i| (f64::from(pos[i]) + 0.5 - player[i]).powi(2)).sum();
                if Some(*pos) == focused || already.contains(pos) || distance >= range {
                    continue;
                }
                out.extend(name(*pos).map(|n| label(*pos, n)));
            }
        }
        out.extend(focused.and_then(|pos| Some(label(pos, name(pos)?))));
    });
    out
}

/// Every label of this frame, the farthest first, at the height the search's config adds.
pub fn collect(h: &dyn ClientHost, camera: [f64; 3], looked_at: Option<Pos>) -> Vec<Label> {
    let mut out = schedule(h, looked_at);
    out.extend(render::labels());
    let distance = |l: &Label| (0..3).map(|i| (l.at[i] - camera[i]).powi(2)).sum::<f64>();
    out.sort_by(|a, b| distance(b).total_cmp(&distance(a)));
    let up = f64::from(wii().client.ypositiontext);
    out.iter_mut().for_each(|l| l.at[1] += up);
    out
}

/// Blocks to a pixel of a label's text.
pub fn scale() -> f32 {
    0.025 * wii().client.container_name_label_scale
}
