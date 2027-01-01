//! `Rendering`: the boxes around what was found, the names above them, and the slots' highlight.
use super::criteria::SearchRequest;
use super::net::SearchResult;
use crate::colour;
use crate::config::wii;
use crate::util::Pos;
use mod_api::*;
use std::cell::RefCell;
use std::collections::BTreeMap;

#[derive(Default)]
struct State {
    results: BTreeMap<Pos, SearchResult>,
    named: BTreeMap<Pos, SearchResult>,
    entities: BTreeMap<i32, SearchResult>,
    ticks: i64,
    last_request: Option<SearchRequest>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}
fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with_borrow_mut(f)
}

/// A name in the world, `ScheduledLabel`.
#[derive(Clone, Debug)]
pub struct Label {
    pub at: [f64; 3],
    pub text: Text,
    pub background_through_walls: bool,
}

pub fn should_be_rendering() -> bool {
    with(|s| s.ticks) <= i64::from(wii().common.fadeout_time_ticks)
}
/// `disableOwnContainerNameLabelsWhenChestTrackerLoaded`: Chest Tracker is always here.
fn own_names_off() -> bool {
    wii().client.compatibility.disable_own_container_name_labels_when_chest_tracker_loaded
}
/// `isBlockedLabel`.
pub fn is_blocked(h: &dyn Host, name: &Text) -> bool {
    let name = crate::text::string(h, name).trim().to_lowercase();
    !name.is_empty() && wii().client.blocked_container_label_names.iter().any(|b| b.trim().to_lowercase() == name)
}

pub fn add_results(h: &dyn Host, new: Vec<SearchResult>) {
    let own_off = own_names_off();
    for r in new {
        let named = !own_off && r.name.as_ref().is_some_and(|n| !is_blocked(h, n));
        with(|s| {
            if let Some(id) = r.entity_id {
                s.entities.insert(id, r.clone());
            }
            if named {
                s.named.insert(r.pos, r.clone());
            }
            s.results.insert(r.pos, r);
        });
    }
}
pub fn clear_results() {
    with(|s| {
        s.last_request = None;
        s.results.clear();
        s.entities.clear();
        s.named.clear();
    });
}
pub fn set_last_request(request: SearchRequest) {
    with(|s| s.last_request = Some(request));
}
pub fn ticks_since_search() -> i64 {
    with(|s| s.ticks)
}
pub fn increment_ticks() {
    with(|s| s.ticks += 1);
}
pub fn reset_search_time() {
    with(|s| s.ticks = 0);
}
/// `RenderUtils.getCurrentlyRenderedWithNames`: also after they have faded, until they are cleared.
pub fn rendered_with_names() -> Vec<Pos> {
    if own_names_off() { Vec::new() } else { with(|s| s.named.keys().copied().collect()) }
}

/// `getRenderingProgress`.
fn progress(delta: f32) -> f32 {
    ((ticks_since_search() as f32 + delta) / wii().common.fadeout_time_ticks as f32).min(1.0)
}
/// `getBaseProgress`.
fn base_progress(delta: f32) -> f32 {
    (ticks_since_search() as f32 + delta) * wii().client.highlight_time_factor % 80.0 / 80.0
}
fn easing(p: f32) -> f32 {
    let p = f64::from(p);
    ((1.0 - p.powf(32.0)) * (1.0 - (1.0 - p).powf(32.0)) * (1.0 - p / 4.0)) as f32
}

/// The six sides of a box.
fn sides(center: [f64; 3], half: [f64; 3], colour: u32, out: &mut Vec<WorldQuad>) {
    const SIDES: [[[f64; 3]; 4]; 6] = [
        [[-1., -1., -1.], [-1., 1., -1.], [1., 1., -1.], [1., -1., -1.]],
        [[-1., -1., 1.], [1., -1., 1.], [1., 1., 1.], [-1., 1., 1.]],
        [[-1., -1., -1.], [1., -1., -1.], [1., -1., 1.], [-1., -1., 1.]],
        [[-1., 1., -1.], [-1., 1., 1.], [1., 1., 1.], [1., 1., -1.]],
        [[-1., -1., -1.], [-1., -1., 1.], [-1., 1., 1.], [-1., 1., -1.]],
        [[1., -1., -1.], [1., 1., -1.], [1., 1., 1.], [1., -1., 1.]],
    ];
    for side in SIDES {
        let corners = side.map(|c| std::array::from_fn(|i| center[i] + c[i] * half[i]));
        out.push(WorldQuad::new(corners, colour, WorldDepth::ThroughWalls));
    }
}

/// `renderBoxes` and `renderEntityHighlights`.
pub fn boxes(h: &dyn ClientHost, delta: f32) -> Vec<WorldQuad> {
    let mut out = Vec::new();
    if with(|s| s.results.is_empty() && s.entities.is_empty()) {
        return out;
    }
    let p = progress(delta);
    let alpha = ((0.4 - p * 0.4 / 2.0) * 255.0) as u32;
    let colour = colour::current(base_progress(delta)) & 0xFF_FFFF | alpha << 24;
    let scale = f64::from(easing(p));
    if scale <= 0.0 {
        return out;
    }
    let block = |p: Pos| p.map(|v| f64::from(v) + 0.5);
    with(|s| {
        for r in s.results.values().filter(|r| r.entity_id.is_none()) {
            for p in std::iter::once(&r.pos).chain(&r.other_positions) {
                sides(block(*p), [scale * 0.5; 3], colour, &mut out);
            }
        }
        let Some(epoch) = h.local_player().map(|p| p.entity().epoch()) else { return };
        s.entities.retain(|id, _| {
            let entity = EntityRef::new(epoch, *id as u32);
            let (Some(at), Some([min, max])) = (entity.position_at(h, delta), entity.bounding_box(h)) else {
                return false;
            };
            // The box where it is drawn this frame would shake; Java takes the tick's own.
            _ = at;
            let half = std::array::from_fn(|i| ((max[i] - min[i]) / 2.0 + 0.05) * scale);
            sides(std::array::from_fn(|i| (min[i] + max[i]) / 2.0), half, colour, &mut out);
            true
        });
    });
    out
}

/// The search's own labels of `renderLabels`.
pub fn labels() -> Vec<Label> {
    let config = wii();
    if own_names_off() {
        with(|s| s.named.clear());
        return Vec::new();
    }
    if !should_be_rendering() || !config.client.show_container_names_in_results {
        return Vec::new();
    }
    let label = |r: &SearchResult| {
        let off = r.offset();
        let at = [f64::from(r.pos[0]) + 0.5 + off[0], f64::from(r.pos[1]) + off[1], f64::from(r.pos[2]) + 0.5 + off[2]];
        Some(Label { at, text: r.name.clone()?, background_through_walls: config.common.debug.labels_are_see_through })
    };
    with(|s| s.named.values().filter_map(label).collect())
}

/// `renderSlotHighlight`: the colour of a slot at `x`, `y` holding `stack`.
pub struct SlotHighlight {
    request: SearchRequest,
    time: f32,
}
pub fn slot_highlight(delta: f32) -> Option<SlotHighlight> {
    if !should_be_rendering() {
        return None;
    }
    Some(SlotHighlight { request: with(|s| s.last_request.clone())?, time: base_progress(delta) })
}
impl SlotHighlight {
    pub fn colour(&self, h: &dyn Host, stack: &ItemStack, x: f32, mouse: [f32; 2], transparent: bool) -> Option<u32> {
        if !self.request.check(h, stack) {
            return None;
        }
        let client = &wii().client;
        let mut p = self.time + x / 256.0 * client.slot_highlight_x_factor;
        p -= (mouse[0].floor() + mouse[1].floor()) / 1280.0 * client.slot_highlight_mouse_factor;
        let colour = colour::current(p);
        Some(if transparent { colour & 0xFF_FFFF | (client.highlight_opacity as u32 & 0xFF) << 24 } else { colour })
    }
}
