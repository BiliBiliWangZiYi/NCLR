//! Pure domain rules for Ars Polymorphia (zero Horizon types; unit-tested in `tests/logic`).
//!
//! Mirrors the exact upstream `ars_polymorphia` 1.0.3 behavior:
//! - Adds Polymorph recipe conflict selection support to Ars Nouveau's Storage Lectern /
//!   Crafting Terminal (`ars_nouveau:crafting_terminal`, `storage_lectern`, `crafting_lectern`).
//! - Uses the extracted upstream GUI sprites (16x16 selector, 25x25 output buttons) and the
//!   exact `getYPos() = super.getYPos() - 2` offset from `CraftingTerminalWidget`.
//! - Replicates `PacketResetCraftingResult` (`ars_polymorphia:reset_crafting_result`, empty unit
//!   payload) and the `SPacketRecipesList` / `SPacketPlayerRecipeSync` sync semantics.

use std::collections::BTreeMap;

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "ars_polymorphia";

/// Upstream serverbound unit packet that re-applies/syncs the player's selected recipe.
pub const RESET_CHANNEL: &str = "ars_polymorphia:reset_crafting_result";

/// Clientbound sync packet carrying matching recipes and current selected recipe id.
pub const SYNC_CHANNEL: &str = "ars_polymorphia:recipes_sync";

/// Serverbound packet sent when the player clicks an output button in the selector popup.
pub const SELECT_CHANNEL: &str = "ars_polymorphia:select_recipe";

/// Payload schema version (matches upstream `APNetworking` registrar `"1"`).
pub const PAYLOAD_VERSION: &str = "1";

/// Extracted GUI sprite ids matching `CraftingTerminalWidget`.
pub const SPRITE_SELECTOR: &str = "ars_polymorphia:selector_button";
pub const SPRITE_SELECTOR_HOVER: &str = "ars_polymorphia:selector_button_highlighted";
pub const SPRITE_OUTPUT: &str = "ars_polymorphia:output_button";
pub const SPRITE_OUTPUT_HOVER: &str = "ars_polymorphia:output_button_highlighted";
pub const SPRITE_CURRENT_OUTPUT: &str = "ars_polymorphia:current_output";
pub const SPRITE_CURRENT_OUTPUT_HOVER: &str = "ars_polymorphia:current_output_highlighted";

/// Upstream sprite pixel dimensions (verified directly from jar PNG headers).
pub const SELECTOR_SIZE: [f32; 2] = [16.0, 16.0];
pub const OUTPUT_SIZE: [f32; 2] = [25.0, 25.0];

/// Standard item icon size rendered centered inside each 25x25 output button.
pub const OUTPUT_ICON_SIZE: f32 = 16.0;

/// Exact Y offset from `CraftingTerminalWidget.getYPos() { return super.getYPos() - 2; }`.
pub const TERMINAL_Y_OFFSET: f32 = -2.0;

/// Horizontal spacing between output buttons in the popup row.
pub const OUTPUT_STEP: f32 = 25.0;

/// Maximum recipes encoded in a single sync payload (guards decoding against abuse).
pub const MAX_SYNC_RECIPES: usize = 256;

/// Maximum cached client-side result stacks kept for output icon rendering.
pub const MAX_CLIENT_RESULT_CACHE: usize = 512;

/// Maximum UTF-8 byte length of a single recipe id on the wire.
pub const MAX_RECIPE_ID_BYTES: usize = 256;

/// Maximum output buttons rendered per row before wrapping upward.
pub const MAX_OUTPUTS_PER_ROW: usize = 4;

/// Validate a Horizon identifier or namespace component.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_RECIPE_ID_BYTES
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':' | b'/'))
}

/// Validate a canonical namespaced recipe id (`namespace:path`).
pub fn is_valid_recipe_id(id: &str) -> bool {
    if !is_valid_id(id) {
        return false;
    }
    let Some((ns, path)) = id.split_once(':') else {
        return false;
    };
    !ns.is_empty()
        && !path.is_empty()
        && !path.contains(':')
        && ns
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.'))
}

/// Convert a short sprite id (`ars_polymorphia:selector_button`) into Horizon's GUI atlas
/// texture-path key (`ars_polymorphia:gui/sprites/selector_button`).
pub fn sprite_atlas_key(sprite_id: &str) -> String {
    match sprite_id.split_once(':') {
        Some((ns, path)) if !path.starts_with("gui/sprites/") => {
            format!("{ns}:gui/sprites/{path}")
        }
        Some(_) => sprite_id.to_owned(),
        None if sprite_id.starts_with("gui/sprites/") => sprite_id.to_owned(),
        None => format!("gui/sprites/{sprite_id}"),
    }
}

/// Filter active recipe completions for `ars_polymorphia select <recipe:id>`.
///
/// Accepts an optional leading `/` (and leading whitespace) and returns matching recipe ids sorted deterministically.
pub fn select_tab_completions(command: &str, active_recipes: &[String]) -> Vec<String> {
    let trimmed = command.trim_start();
    let trimmed = trimmed.strip_prefix('/').unwrap_or(trimmed);
    let prefix = if let Some(rest) = trimmed.strip_prefix("ars_polymorphia select ") {
        if rest.contains(' ') {
            return Vec::new();
        }
        rest
    } else {
        return Vec::new();
    };
    let mut out: Vec<String> = active_recipes
        .iter()
        .filter(|id| id.starts_with(prefix))
        .cloned()
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// Format tooltip text for the collapsed recipe selector button.
pub fn format_selector_tooltip(recipe_count: usize) -> String {
    if recipe_count == 1 {
        "1 matching recipe".to_owned()
    } else {
        format!("{recipe_count} matching recipes")
    }
}

/// Compute the centered 16x16 item icon top-left position inside a 25x25 output button rect.
pub fn item_icon_rect(button_rect: [f32; 4]) -> [f32; 4] {
    let [x, y, w, h] = button_rect;
    let ox = x + (w - OUTPUT_ICON_SIZE) * 0.5;
    let oy = y + (h - OUTPUT_ICON_SIZE) * 0.5;
    [ox, oy, OUTPUT_ICON_SIZE, OUTPUT_ICON_SIZE]
}

/// Return whether `menu_id` represents an Ars Nouveau Storage Lectern / Crafting Terminal menu.
pub fn is_target_terminal_menu(menu_id: Option<&str>) -> bool {
    let Some(raw) = menu_id else {
        return false;
    };
    let lower = raw.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "ars_nouveau:crafting_terminal"
            | "ars_nouveau:storage_lectern"
            | "ars_nouveau:crafting_lectern"
            | "ars_nouveau:storage_terminal"
    ) || lower.contains("crafting_terminal")
        || lower.contains("crafting_lectern")
        || lower.contains("storage_lectern")
}

/// Produce a deterministic, order-independent key for a set of matching recipe ids.
pub fn conflict_key(recipes: &[String]) -> String {
    let mut sorted: Vec<&str> = recipes.iter().map(String::as_str).collect();
    sorted.sort_unstable();
    sorted.dedup();
    sorted.join("|")
}

/// Errors returned when attempting to select a recipe id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SelectError {
    /// Recipe id is empty, too long, or not `namespace:path`.
    InvalidId,
    /// When a conflict is active, the requested id is not one of the matching recipes.
    NotInActiveMatches,
}

/// Read-only snapshot of a player's Polymorph selection state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerStatus {
    pub selected_recipe: Option<String>,
    pub active_recipes: Vec<String>,
    pub conflict_overrides: usize,
    pub open_menu: Option<String>,
    pub open_pos: Option<[i32; 3]>,
    pub reset_count: u64,
}

/// Per-player recipe selection data (clean-room equivalent of `IPlayerRecipeData`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlayerRecipeData {
    /// Globally preferred recipe id (matches `IPlayerRecipeData.getSelectedRecipe()`).
    pub selected_recipe: Option<String>,
    /// Per-conflict-set remembered choices (`conflict_key -> recipe_id`).
    pub per_conflict: BTreeMap<String, String>,
    /// Most recent list of matching recipes observed for this player's crafting grid.
    pub active_recipes: Vec<String>,
    /// Currently open target terminal menu id, if any.
    pub open_menu: Option<String>,
    /// Currently open target terminal block position, if any.
    pub open_pos: Option<[i32; 3]>,
    /// Count of `reset_crafting_result` syncs handled for this player.
    pub reset_count: u64,
}

impl PlayerRecipeData {
    /// Resolve the index in `recipes` to craft, matching upstream Polymorph precedence:
    /// 1. Exact choice stored for this conflict set (if still present in `recipes`).
    /// 2. Global `selected_recipe` (if present in `recipes`).
    /// 3. Index `0` (vanilla first match).
    pub fn resolve_choice(&self, recipes: &[String]) -> u32 {
        if recipes.len() <= 1 {
            return 0;
        }
        let key = conflict_key(recipes);
        if let Some(preferred) = self.per_conflict.get(&key)
            && let Some(idx) = recipes.iter().position(|r| r == preferred)
        {
            return idx as u32;
        }
        if let Some(selected) = &self.selected_recipe
            && let Some(idx) = recipes.iter().position(|r| r == selected)
        {
            return idx as u32;
        }
        0
    }

    /// Observe a crafting grid's matching recipes and return the chosen recipe index.
    ///
    /// Keeps `active_recipes` updated when a real conflict (`len > 1`) is seen, and clears
    /// stale `active_recipes` when the grid drops to 0 or 1 matches (no conflict).
    pub fn observe_and_choose(&mut self, recipes: &[String]) -> u32 {
        if recipes.len() > 1 {
            let changed = self.active_recipes != recipes;
            if changed {
                self.active_recipes = recipes.to_vec();
            }
            self.resolve_choice(recipes)
        } else {
            self.active_recipes.clear();
            0
        }
    }

    /// Select a recipe id explicitly.
    ///
    /// If a conflict (`active_recipes.len() > 1`) is currently active, enforces that the
    /// recipe is one of the matching recipes unless `allow_global` is true (used by `/ars_polymorphia select`).
    pub fn select_recipe(&mut self, recipe_id: &str, allow_global: bool) -> Result<Option<usize>, SelectError> {
        let trimmed = recipe_id.trim();
        if !is_valid_recipe_id(trimmed) {
            return Err(SelectError::InvalidId);
        }
        if self.active_recipes.len() > 1 {
            if let Some(idx) = self.active_recipes.iter().position(|r| r == trimmed) {
                let key = conflict_key(&self.active_recipes);
                self.per_conflict.insert(key, trimmed.to_owned());
                self.selected_recipe = Some(trimmed.to_owned());
                return Ok(Some(idx));
            }
            if !allow_global {
                return Err(SelectError::NotInActiveMatches);
            }
        }
        self.selected_recipe = Some(trimmed.to_owned());
        Ok(None)
    }

    /// Cycle to the next recipe in `active_recipes`, wrapping around modulo length.
    pub fn cycle(&mut self) -> Option<(usize, String)> {
        if self.active_recipes.len() <= 1 {
            return None;
        }
        let current = self.resolve_choice(&self.active_recipes) as usize;
        let next = (current + 1) % self.active_recipes.len();
        let recipe = self.active_recipes[next].clone();
        let key = conflict_key(&self.active_recipes);
        self.per_conflict.insert(key, recipe.clone());
        self.selected_recipe = Some(recipe.clone());
        Some((next, recipe))
    }

    /// Mirror upstream `PacketResetCraftingResult.onServerReceived`:
    /// re-resolve the player's selected recipe against `active_recipes` and increment counter.
    pub fn reapply_for_sync(&mut self) -> SyncPayload {
        self.reset_count = self.reset_count.saturating_add(1);
        let selected = if self.active_recipes.len() > 1 {
            let idx = self.resolve_choice(&self.active_recipes) as usize;
            self.active_recipes.get(idx).cloned()
        } else {
            self.selected_recipe.clone()
        };
        SyncPayload {
            selected,
            recipes: self.active_recipes.clone(),
        }
    }

    /// Clear all stored selections back to vanilla default (index 0).
    pub fn clear_selection(&mut self) {
        self.selected_recipe = None;
        self.per_conflict.clear();
        self.reset_count = self.reset_count.saturating_add(1);
    }

    /// Produce a read-only status snapshot.
    pub fn status(&self) -> PlayerStatus {
        PlayerStatus {
            selected_recipe: self.selected_recipe.clone(),
            active_recipes: self.active_recipes.clone(),
            conflict_overrides: self.per_conflict.len(),
            open_menu: self.open_menu.clone(),
            open_pos: self.open_pos,
            reset_count: self.reset_count,
        }
    }
}

/// Deterministic server-side registry of per-player Polymorph state.
#[derive(Clone, Debug, Default)]
pub struct PolymorphRegistry {
    players: BTreeMap<u128, PlayerRecipeData>,
    total_choices_resolved: u64,
    total_overrides_applied: u64,
}

impl PolymorphRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn player_count(&self) -> usize {
        self.players.len()
    }

    pub fn total_choices_resolved(&self) -> u64 {
        self.total_choices_resolved
    }

    pub fn total_overrides_applied(&self) -> u64 {
        self.total_overrides_applied
    }

    /// Resolve a crafting grid conflict. Non-player lookups (`player == None`) always return 0.
    pub fn resolve_choice(
        &mut self,
        player: Option<u128>,
        _crafter: Option<[i32; 3]>,
        recipes: &[String],
    ) -> u32 {
        let Some(uuid) = player else {
            return 0;
        };
        let choice = self.players.entry(uuid).or_default().observe_and_choose(recipes);
        if recipes.len() > 1 {
            self.total_choices_resolved = self.total_choices_resolved.saturating_add(1);
            if choice != 0 {
                self.total_overrides_applied = self.total_overrides_applied.saturating_add(1);
            }
        }
        choice
    }

    /// Record a menu open event. Only target lectern/terminal menus set `open_menu`.
    pub fn on_menu_open(&mut self, player: u128, menu: &str, pos: Option<[i32; 3]>) -> bool {
        let is_target = is_target_terminal_menu(Some(menu));
        let data = self.players.entry(player).or_default();
        if is_target {
            data.open_menu = Some(menu.to_owned());
            data.open_pos = pos;
        } else {
            data.open_menu = None;
            data.open_pos = None;
        }
        is_target
    }

    /// Return whether `player` currently has a target Storage Lectern / Crafting Terminal open.
    pub fn has_open_target_menu(&self, player: u128) -> bool {
        self.players
            .get(&player)
            .and_then(|d| d.open_menu.as_deref())
            .is_some_and(|m| is_target_terminal_menu(Some(m)))
    }

    /// Record a menu close event.
    pub fn on_menu_close(&mut self, player: u128) {
        if let Some(data) = self.players.get_mut(&player) {
            data.open_menu = None;
            data.open_pos = None;
        }
    }

    /// Remove a player's transient state on logout.
    pub fn on_player_logout(&mut self, player: u128) {
        self.players.remove(&player);
    }

    pub fn select_for(
        &mut self,
        player: u128,
        recipe_id: &str,
        allow_global: bool,
    ) -> Result<(Option<usize>, SyncPayload), SelectError> {
        let data = self.players.entry(player).or_default();
        let idx = data.select_recipe(recipe_id, allow_global)?;
        let sync = SyncPayload {
            selected: data.selected_recipe.clone(),
            recipes: data.active_recipes.clone(),
        };
        Ok((idx, sync))
    }

    pub fn cycle_for(&mut self, player: u128) -> Option<(usize, String, SyncPayload)> {
        let data = self.players.entry(player).or_default();
        let (idx, recipe) = data.cycle()?;
        let sync = SyncPayload {
            selected: Some(recipe.clone()),
            recipes: data.active_recipes.clone(),
        };
        Some((idx, recipe, sync))
    }

    pub fn reapply_for(&mut self, player: u128) -> SyncPayload {
        self.players.entry(player).or_default().reapply_for_sync()
    }

    pub fn clear_for(&mut self, player: u128) -> SyncPayload {
        let data = self.players.entry(player).or_default();
        data.clear_selection();
        SyncPayload {
            selected: None,
            recipes: data.active_recipes.clone(),
        }
    }

    pub fn status_for(&self, player: u128) -> PlayerStatus {
        self.players.get(&player).map(PlayerRecipeData::status).unwrap_or(PlayerStatus {
            selected_recipe: None,
            active_recipes: Vec::new(),
            conflict_overrides: 0,
            open_menu: None,
            open_pos: None,
            reset_count: 0,
        })
    }
}

/// Wire error for payload codec decoding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WireError {
    Truncated,
    TrailingBytes,
    InvalidUtf8,
    TooManyRecipes,
    StringTooLong,
    InvalidFlag,
    InvalidRecipeId,
}

/// Encode the upstream unit payload `ars_polymorphia:reset_crafting_result` (zero bytes).
pub fn encode_reset_payload() -> Vec<u8> {
    Vec::new()
}

/// Decode `ars_polymorphia:reset_crafting_result`; strictly rejects non-empty frames.
pub fn decode_reset_payload(bytes: &[u8]) -> Result<(), WireError> {
    if bytes.is_empty() {
        Ok(())
    } else {
        Err(WireError::TrailingBytes)
    }
}

/// Clientbound recipe sync payload (unifies `SPacketRecipesList` + `SPacketPlayerRecipeSync`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SyncPayload {
    pub selected: Option<String>,
    pub recipes: Vec<String>,
}

impl SyncPayload {
    pub fn encode(&self) -> Result<Vec<u8>, WireError> {
        if self.recipes.len() > MAX_SYNC_RECIPES {
            return Err(WireError::TooManyRecipes);
        }
        let mut out = Vec::new();
        match &self.selected {
            None => out.push(0),
            Some(sel) => {
                out.push(1);
                write_str(&mut out, sel)?;
            }
        }
        let count = u16::try_from(self.recipes.len()).map_err(|_| WireError::TooManyRecipes)?;
        out.extend_from_slice(&count.to_le_bytes());
        for r in &self.recipes {
            write_str(&mut out, r)?;
        }
        Ok(out)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, WireError> {
        let mut pos = 0usize;
        let has_sel = read_u8(bytes, &mut pos)?;
        let selected = match has_sel {
            0 => None,
            1 => {
                let s = read_str(bytes, &mut pos)?;
                if !is_valid_recipe_id(&s) {
                    return Err(WireError::InvalidRecipeId);
                }
                Some(s)
            }
            _ => return Err(WireError::InvalidFlag),
        };
        let count = usize::from(read_u16(bytes, &mut pos)?);
        if count > MAX_SYNC_RECIPES {
            return Err(WireError::TooManyRecipes);
        }
        let mut recipes = Vec::with_capacity(count);
        for _ in 0..count {
            let s = read_str(bytes, &mut pos)?;
            if !is_valid_recipe_id(&s) {
                return Err(WireError::InvalidRecipeId);
            }
            recipes.push(s);
        }
        if pos != bytes.len() {
            return Err(WireError::TrailingBytes);
        }
        Ok(Self { selected, recipes })
    }
}

/// Serverbound selection packet sent when clicking an output button in the selector widget.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectPayload {
    pub recipe_id: String,
}

impl SelectPayload {
    pub fn encode(&self) -> Result<Vec<u8>, WireError> {
        if !is_valid_recipe_id(&self.recipe_id) {
            return Err(WireError::InvalidRecipeId);
        }
        let mut out = Vec::new();
        write_str(&mut out, &self.recipe_id)?;
        Ok(out)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, WireError> {
        let mut pos = 0usize;
        let recipe_id = read_str(bytes, &mut pos)?;
        if pos != bytes.len() {
            return Err(WireError::TrailingBytes);
        }
        if !is_valid_recipe_id(&recipe_id) {
            return Err(WireError::InvalidRecipeId);
        }
        Ok(Self { recipe_id })
    }
}

fn write_str(out: &mut Vec<u8>, s: &str) -> Result<(), WireError> {
    if s.len() > MAX_RECIPE_ID_BYTES {
        return Err(WireError::StringTooLong);
    }
    let len = u16::try_from(s.len()).map_err(|_| WireError::StringTooLong)?;
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(s.as_bytes());
    Ok(())
}

fn read_u8(bytes: &[u8], pos: &mut usize) -> Result<u8, WireError> {
    let b = *bytes.get(*pos).ok_or(WireError::Truncated)?;
    *pos += 1;
    Ok(b)
}

fn read_u16(bytes: &[u8], pos: &mut usize) -> Result<u16, WireError> {
    let end = pos.checked_add(2).ok_or(WireError::Truncated)?;
    let slice = bytes.get(*pos..end).ok_or(WireError::Truncated)?;
    *pos = end;
    Ok(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_str(bytes: &[u8], pos: &mut usize) -> Result<String, WireError> {
    let len = usize::from(read_u16(bytes, pos)?);
    if len > MAX_RECIPE_ID_BYTES {
        return Err(WireError::StringTooLong);
    }
    let end = pos.checked_add(len).ok_or(WireError::Truncated)?;
    let slice = bytes.get(*pos..end).ok_or(WireError::Truncated)?;
    *pos = end;
    std::str::from_utf8(slice)
        .map(str::to_owned)
        .map_err(|_| WireError::InvalidUtf8)
}

/// Client-side UI state for the Crafting Terminal recipe selector widget.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClientUiState {
    pub active_menu: Option<String>,
    pub selected_recipe: Option<String>,
    pub per_conflict: BTreeMap<String, String>,
    pub active_recipes: Vec<String>,
    pub popup_open: bool,
    pub last_layout: Option<WidgetLayout>,
}

impl ClientUiState {
    pub fn on_screen_init(&mut self, menu_id: Option<&str>) -> bool {
        let is_target = is_target_terminal_menu(menu_id);
        self.popup_open = false;
        self.last_layout = None;
        if is_target {
            self.active_menu = menu_id.map(str::to_owned);
        } else {
            self.active_menu = None;
        }
        is_target
    }

    pub fn apply_sync(&mut self, payload: SyncPayload) {
        self.active_recipes = payload.recipes;
        self.selected_recipe = payload.selected.clone();
        if self.active_recipes.len() > 1
            && let Some(sel) = payload.selected
            && self.active_recipes.iter().any(|r| r == &sel)
        {
            self.per_conflict.insert(conflict_key(&self.active_recipes), sel);
        }
        if self.active_recipes.len() <= 1 {
            self.popup_open = false;
        }
    }

    pub fn observe_and_choose(&mut self, recipes: &[String]) -> u32 {
        if recipes.len() <= 1 {
            self.active_recipes.clear();
            self.popup_open = false;
            return 0;
        }
        self.active_recipes = recipes.to_vec();
        let key = conflict_key(recipes);
        if let Some(preferred) = self.per_conflict.get(&key)
            && let Some(idx) = recipes.iter().position(|r| r == preferred)
        {
            return idx as u32;
        }
        if let Some(selected) = &self.selected_recipe
            && let Some(idx) = recipes.iter().position(|r| r == selected)
        {
            return idx as u32;
        }
        0
    }

    pub fn selected_index(&self) -> usize {
        if self.active_recipes.len() <= 1 {
            return 0;
        }
        let key = conflict_key(&self.active_recipes);
        if let Some(preferred) = self.per_conflict.get(&key)
            && let Some(idx) = self.active_recipes.iter().position(|r| r == preferred)
        {
            return idx;
        }
        if let Some(selected) = &self.selected_recipe
            && let Some(idx) = self.active_recipes.iter().position(|r| r == selected)
        {
            return idx;
        }
        0
    }

    pub fn select_index(&mut self, idx: usize) -> Option<String> {
        let recipe = self.active_recipes.get(idx)?.clone();
        let key = conflict_key(&self.active_recipes);
        self.per_conflict.insert(key, recipe.clone());
        self.selected_recipe = Some(recipe.clone());
        self.popup_open = false;
        Some(recipe)
    }

    pub fn has_conflict(&self) -> bool {
        self.active_menu.is_some() && self.active_recipes.len() > 1
    }

    /// Return the recipe id at popup index `idx`, if in bounds.
    pub fn recipe_at(&self, idx: usize) -> Option<&str> {
        self.active_recipes.get(idx).map(String::as_str)
    }
}

/// Hit-test result for the Polymorph selector widget.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WidgetHit {
    None,
    Selector,
    Output(usize),
}

/// Pure geometry layout for `CraftingTerminalWidget` (exact upstream sprite dimensions & Y offset).
#[derive(Clone, Debug, PartialEq)]
pub struct WidgetLayout {
    pub selector: [f32; 4],
    pub outputs: Vec<[f32; 4]>,
}

impl WidgetLayout {
    /// Compute selector button and output button rectangles relative to the terminal panel.
    ///
    /// Applies the exact upstream `TERMINAL_Y_OFFSET = -2.0` (`CraftingTerminalWidget.getYPos()`).
    pub fn compute(panel_rect: [f32; 4], recipe_count: usize, screen_size: Option<[f32; 2]>) -> Self {
        let [px, py, pw, _ph] = panel_rect;
        // Anchor near the upper-right of the crafting terminal panel, shifted by -2px vertically.
        let mut sx = px + pw - 28.0;
        let mut sy = py + 12.0 + TERMINAL_Y_OFFSET;
        if let Some([sw, sh]) = screen_size {
            sx = sx.clamp(2.0, (sw - SELECTOR_SIZE[0] - 2.0).max(2.0));
            sy = sy.clamp(2.0, (sh - SELECTOR_SIZE[1] - 2.0).max(2.0));
        }
        let selector = [sx, sy, SELECTOR_SIZE[0], SELECTOR_SIZE[1]];

        let mut outputs = Vec::with_capacity(recipe_count);
        for i in 0..recipe_count {
            let col = i % MAX_OUTPUTS_PER_ROW;
            let row = i / MAX_OUTPUTS_PER_ROW;
            let row_start = row * MAX_OUTPUTS_PER_ROW;
            let items_in_row = (recipe_count - row_start).min(MAX_OUTPUTS_PER_ROW) as f32;
            let row_width = items_in_row * OUTPUT_STEP;
            let mut ox = sx + (SELECTOR_SIZE[0] - row_width) * 0.5 + (col as f32) * OUTPUT_STEP;
            let mut oy = sy - 4.0 - OUTPUT_SIZE[1] - (row as f32) * OUTPUT_STEP;
            if let Some([sw, sh]) = screen_size {
                ox = ox.clamp(2.0, (sw - OUTPUT_SIZE[0] - 2.0).max(2.0));
                oy = oy.clamp(2.0, (sh - OUTPUT_SIZE[1] - 2.0).max(2.0));
            }
            outputs.push([ox, oy, OUTPUT_SIZE[0], OUTPUT_SIZE[1]]);
        }
        Self { selector, outputs }
    }

    /// Hit-test a pointer position `[x, y]` in GUI pixels.
    pub fn hit_test(&self, mouse: [f32; 2], popup_open: bool) -> WidgetHit {
        if popup_open {
            for (idx, rect) in self.outputs.iter().enumerate() {
                if point_in_rect(mouse, *rect) {
                    return WidgetHit::Output(idx);
                }
            }
        }
        if point_in_rect(mouse, self.selector) {
            WidgetHit::Selector
        } else {
            WidgetHit::None
        }
    }
}

/// Inclusive-origin, exclusive-far-edge rectangle hit test.
pub fn point_in_rect(point: [f32; 2], rect: [f32; 4]) -> bool {
    let [x, y] = point;
    let [rx, ry, rw, rh] = rect;
    x >= rx && x < rx + rw && y >= ry && y < ry + rh
}
