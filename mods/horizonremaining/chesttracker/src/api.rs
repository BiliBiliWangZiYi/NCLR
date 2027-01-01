//! What other mods here call: Chest Tracker's side of its links with Shulker Box Tooltip
//! (`ChestTrackerShulkerBoxTooltip`), Litematica (the mixins of `compat.litematica`) and JEI
//! (`WhereIsItJEIPlugin`).
//!
//! In the other mod's `horizon-mod.toml`: `[dependencies]` + `chesttracker = { version = "^2.8", optional = true }`,
//! and around each call `mod_api::if_installed!(host, chesttracker, { chesttracker::api::... });`.
use crate::config::ct;
use crate::cx;
use crate::memory::common_keys::ENDER_CHEST_KEY;
use crate::metadata::StackMergeMode;
use crate::util::{styled, tr, tr_with};
use crate::wii::client::do_search;
use crate::wii::criteria::{Context, Criterion, SearchRequest, from_stack};
use crate::{providers, storage};
use mod_api::*;
use std::sync::RwLock;

// ---- Shulker Box Tooltip: the provider `chesttracker:client_ender_chest`, priority 1500 -----

/// `registerProviders`: whether the provider is there. Java asks once, when the game starts; the option
/// needs a restart. When it is, it takes the place of Shulker Box Tooltip's own for good (its priority
/// is higher), also while nothing is remembered.
pub fn ender_chest_provider() -> bool {
    ct().compatibility.shulker_box_tooltip_integration
}

/// `ClientEnderChestPreviewProvider.getInventory`: the remembered ender chest, by slot for the full
/// preview, else its items, not merged. None while `shouldDisplay` is false.
pub fn ender_chest(h: &dyn ClientHost, full: bool) -> Option<Vec<Option<ItemStack>>> {
    cx::scope(h, || {
        storage::with_bank(|b| {
            let key = b.keys.get(ENDER_CHEST_KEY).filter(|k| !k.is_empty())?;
            if full {
                return Some(key.get([0; 3]).map(|m| m.full_items.clone()).unwrap_or_default());
            }
            let all = b.counts(h, ENDER_CHEST_KEY, &|_, _| true, StackMergeMode::Never, false);
            Some(all.into_iter().map(Some).collect())
        })?
    })
}

/// `addTooltip`: the line under the full preview.
pub fn ender_chest_line() -> Text {
    let title = styled(tr("chesttracker.title"), |s| s.color = Some("gold".into()));
    styled(tr_with("chesttracker.compatibility.brand", [title]), |s| s.color = Some("gray".into()))
}

// ---- Litematica -----------------------------------------------------------------------------

/// `materialListSearchButtons`: the "search missing" button of the material list and the search
/// button of each entry.
pub fn material_search_buttons() -> bool {
    ct().compatibility.litematica.material_list_search_buttons
}

/// `addSearchAllButton`: looks for any of the missing materials.
pub fn search_missing(h: &dyn ClientHost, missing: &[ItemStack]) {
    cx::scope(h, || {
        let any: Vec<_> = missing.iter().map(|s| from_stack(h, s, Context::InventoryPrecise)).collect();
        let any = Criterion::AnyOf(any);
        if any.valid(h) {
            search(h, any.compact());
        }
    });
}

/// `WidgetMaterialListEntryMixin`: looks for one material.
pub fn search_material(h: &dyn ClientHost, stack: &ItemStack) {
    cx::scope(h, || search(h, from_stack(h, stack, Context::InventoryPrecise)));
}
fn search(h: &dyn ClientHost, criterion: Criterion) {
    let mut request = SearchRequest::default();
    request.accept(h, criterion);
    do_search(h, request);
}

/// `addCTInfo`: the arguments of `chesttracker.compatibility.litematica.info` beside the icon
/// `chesttracker:textures/gui/litematica_icon.png` (11x11), or None for no icon.
pub fn material_info() -> Option<[bool; 3]> {
    let config = ct();
    let c = &config.compatibility.litematica;
    let on = [c.material_list_search_buttons, c.count_ender_chest_materials, c.count_nearby_materials];
    on.contains(&true).then_some(on)
}

/// `addMemoriesToList`: what counts as available besides the player's inventory.
pub fn available_materials(h: &dyn ClientHost) -> Vec<ItemStack> {
    let config = ct();
    let c = &config.compatibility.litematica;
    cx::scope(h, || {
        let mut out = Vec::new();
        if c.count_ender_chest_materials {
            let all = storage::with_bank(|b| b.counts(h, ENDER_CHEST_KEY, &|_, _| true, StackMergeMode::All, true));
            out.extend(all.unwrap_or_default());
        }
        let at = h.local_player().and_then(|p| p.entity().position(h));
        if let (true, Some(at), Some(key)) = (c.count_nearby_materials, at, providers::current_key(h)) {
            let near = |pos: [i32; 3], _: &_| {
                (0..3).map(|i| (f64::from(pos[i]) + 0.5 - at[i]).powi(2)).sum::<f64>() < 48.0 * 48.0
            };
            let all = storage::with_bank(|b| b.counts(h, &key, &near, StackMergeMode::All, true));
            out.extend(all.unwrap_or_default());
        }
        out
    })
}

// ---- JEI ------------------------------------------------------------------------------------

/// What a recipe viewer has under the mouse.
pub enum UnderMouse {
    /// An item of the ingredient list.
    Listed(ItemStack),
    /// A bookmark.
    Bookmark(ItemStack),
    /// An item in a recipe: only its kind counts.
    InRecipe(ItemKey),
    /// A fluid's id, wherever it is.
    Fluid(String),
}

/// `WhereIsItJEIPlugin`'s two listeners.
#[derive(Clone, Copy)]
pub struct Viewer {
    /// At this place: the ingredient list first, then the bookmarks, then the recipe screen.
    pub under_mouse: fn(&dyn ClientHost, [f64; 2]) -> Option<UnderMouse>,
    /// `getIngredientListOverlay().hasKeyboardFocus()`.
    pub typing: fn() -> bool,
}
static VIEWER: RwLock<Option<Viewer>> = RwLock::new(None);

/// JEI calls this once.
pub fn set_viewer(viewer: Viewer) {
    let mut now = VIEWER.write().unwrap_or_else(|e| e.into_inner());
    if now.replace(viewer).is_none() {
        log::info!("Hooking into JEI");
    }
}
fn viewer() -> Option<Viewer> {
    *VIEWER.read().unwrap_or_else(|e| e.into_inner())
}
pub(crate) fn has_viewer() -> bool {
    viewer().is_some()
}
pub(crate) fn viewer_typing() -> bool {
    viewer().is_some_and(|v| (v.typing)())
}
pub(crate) fn under_mouse(h: &dyn ClientHost, mouse: [f64; 2], request: &mut SearchRequest) {
    let criterion = match viewer().and_then(|v| (v.under_mouse)(h, mouse)) {
        Some(UnderMouse::Listed(stack)) => from_stack(h, &stack, Context::Inventory),
        Some(UnderMouse::Bookmark(stack)) => from_stack(h, &stack, Context::Favourite),
        Some(UnderMouse::InRecipe(item)) => Criterion::Item(item),
        Some(UnderMouse::Fluid(id)) => Criterion::Fluid(id),
        None => return,
    };
    request.accept(h, criterion);
}
