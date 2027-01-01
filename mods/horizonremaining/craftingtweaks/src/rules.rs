//! Pure domain rules for Crafting Tweaks (`craftingtweaks`).
//!
//! Zero Horizon SDK types live in this module so every grid transform, click
//! plan, compression classifier, refill algorithm, and command parser is
//! unit-tested standalone in `tests/logic/`.

use std::collections::{BTreeMap, BTreeSet};

/// Mod identifier used in Horizon namespaces, widget IDs, and commands.
pub const MOD_ID: &str = "craftingtweaks";

/// Default compression denylist matching Crafting Tweaks 21.1.11.
pub const DEFAULT_COMPRESS_DENYLIST: &[&str] = &["minecraft:sandstone", "minecraft:iron_trapdoor"];

/// Default horizontal offset for repositioning the vanilla recipe book button.
pub const DEFAULT_GUIDE_OFFSET_X: i32 = -25;
/// Default vertical offset for repositioning the vanilla recipe book button.
pub const DEFAULT_GUIDE_OFFSET_Y: i32 = 5;

/// Default maximum refill iterations matching `DefaultGridRefillHandler`.
pub const MAX_REFILL_ITERATIONS: usize = 64;

/// UI button size in GUI pixels (matches Horizon button readability + compact side bar).
pub const BUTTON_SIZE: f32 = 16.0;
/// Gap between stacked tweak buttons in GUI pixels.
pub const BUTTON_GAP: f32 = 2.0;

/// Check whether an identifier string contains only valid resource-location chars.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':')
        })
}

/// Active interaction mode matching upstream `CraftingTweaksMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum CraftingTweaksMode {
    /// Both tweak buttons and hotkeys enabled.
    #[default]
    Default,
    /// Only GUI buttons enabled.
    Buttons,
    /// Only keyboard hotkeys enabled.
    Hotkeys,
    /// Disabled completely.
    Disabled,
}

impl CraftingTweaksMode {
    pub const ALL: [CraftingTweaksMode; 4] = [
        Self::Default,
        Self::Buttons,
        Self::Hotkeys,
        Self::Disabled,
    ];

    pub fn buttons_enabled(self) -> bool {
        matches!(self, Self::Default | Self::Buttons)
    }

    pub fn hotkeys_enabled(self) -> bool {
        matches!(self, Self::Default | Self::Hotkeys)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Buttons => "buttons",
            Self::Hotkeys => "hotkeys",
            Self::Disabled => "disabled",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "default" => Some(Self::Default),
            "buttons" => Some(Self::Buttons),
            "hotkeys" => Some(Self::Hotkeys),
            "disabled" => Some(Self::Disabled),
            _ => None,
        }
    }

    pub fn from_choice_index(idx: u32) -> Self {
        match idx {
            1 => Self::Buttons,
            2 => Self::Hotkeys,
            3 => Self::Disabled,
            _ => Self::Default,
        }
    }

    pub fn to_choice_index(self) -> usize {
        match self {
            Self::Default => 0,
            Self::Buttons => 1,
            Self::Hotkeys => 2,
            Self::Disabled => 3,
        }
    }
}

/// Common + client configuration matching `CraftingTweaksConfigData`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CraftingTweaksConfig {
    pub compress_requires_crafting_grid: bool,
    pub compress_denylist: BTreeSet<String>,
    pub right_click_crafts_stack: bool,
    pub hide_vanilla_crafting_guide: bool,
    pub vanilla_crafting_guide_offset_x: i32,
    pub vanilla_crafting_guide_offset_y: i32,
    pub mode: CraftingTweaksMode,
    pub disabled_addons: BTreeSet<String>,
    pub debug_mode: bool,
}

impl Default for CraftingTweaksConfig {
    fn default() -> Self {
        Self {
            compress_requires_crafting_grid: true,
            compress_denylist: DEFAULT_COMPRESS_DENYLIST
                .iter()
                .map(|s| (*s).to_owned())
                .collect(),
            right_click_crafts_stack: true,
            hide_vanilla_crafting_guide: false,
            vanilla_crafting_guide_offset_x: DEFAULT_GUIDE_OFFSET_X,
            vanilla_crafting_guide_offset_y: DEFAULT_GUIDE_OFFSET_Y,
            mode: CraftingTweaksMode::Default,
            disabled_addons: BTreeSet::new(),
            debug_mode: false,
        }
    }
}

impl CraftingTweaksConfig {
    /// Returns the effective mode for a provider namespace, matching
    /// `CraftingTweaksConfigData.getCraftingTweaksMode`.
    pub fn mode_for_namespace(&self, namespace: &str) -> CraftingTweaksMode {
        if self.disabled_addons.contains(namespace) {
            CraftingTweaksMode::Disabled
        } else {
            self.mode
        }
    }

    /// Returns whether `item_id` is blocked from compression/decompression.
    pub fn is_compress_denied(&self, item_id: &str) -> bool {
        self.compress_denylist.contains(item_id)
    }
}

/// Supported tweak actions matching upstream `TweakType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TweakType {
    Rotate,
    Balance,
    Clear,
}

impl TweakType {
    pub const ALL: [TweakType; 3] = [Self::Rotate, Self::Balance, Self::Clear];

    pub fn widget_id(self) -> &'static str {
        match self {
            Self::Rotate => "craftingtweaks:rotate",
            Self::Balance => "craftingtweaks:balance",
            Self::Clear => "craftingtweaks:clear",
        }
    }

    pub fn from_widget_id(id: &str) -> Option<Self> {
        match id {
            "craftingtweaks:rotate" => Some(Self::Rotate),
            "craftingtweaks:balance" => Some(Self::Balance),
            "craftingtweaks:clear" => Some(Self::Clear),
            _ => None,
        }
    }

    /// Clean-room single-glyph button label rendered on Horizon's native button art.
    pub fn glyph(self) -> &'static str {
        match self {
            Self::Rotate => "R",
            Self::Balance => "=",
            Self::Clear => "X",
        }
    }
}

/// Button alignment relative to the crafting grid matching `ButtonAlignment`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonAlignment {
    Top,
    Right,
    Bottom,
    Left,
}

/// Compression/decompression operation modes matching `CompressType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CompressType {
    CompressOne,
    CompressStack,
    CompressAll,
    DecompressOne,
    DecompressStack,
    DecompressAll,
}

impl CompressType {
    pub const ALL: [CompressType; 6] = [
        Self::CompressOne,
        Self::CompressStack,
        Self::CompressAll,
        Self::DecompressOne,
        Self::DecompressStack,
        Self::DecompressAll,
    ];

    pub fn is_decompress(self) -> bool {
        matches!(
            self,
            Self::DecompressOne | Self::DecompressStack | Self::DecompressAll
        )
    }
}

/// Definition of a supported crafting grid (vanilla or modded compatibility entry).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GridSpec {
    pub id: &'static str,
    pub mod_id: &'static str,
    /// Horizon menu type id (e.g. `"minecraft:crafting"` or `"inventory"` for player 2x2).
    pub menu_kind: &'static str,
    /// First grid slot index in menu slot order.
    pub start_slot: usize,
    pub width: usize,
    pub height: usize,
    pub align: ButtonAlignment,
    pub button_offset_x: i32,
    pub button_offset_y: i32,
    pub hide_buttons: bool,
    pub phantom_items: bool,
    pub rotate_enabled: bool,
    pub balance_enabled: bool,
    pub clear_enabled: bool,
    pub enabled: bool,
}

impl GridSpec {
    pub const fn size(&self) -> usize {
        self.width * self.height
    }

    pub fn visible_buttons(&self) -> Vec<TweakType> {
        if self.hide_buttons || !self.enabled {
            return Vec::new();
        }
        let mut out = Vec::with_capacity(3);
        if self.rotate_enabled {
            out.push(TweakType::Rotate);
        }
        if self.balance_enabled {
            out.push(TweakType::Balance);
        }
        if self.clear_enabled {
            out.push(TweakType::Clear);
        }
        out
    }
}

/// Clean-room registry of vanilla crafting grids and known ATM10A compat grid layouts.
///
/// Matches `VanillaCraftingGridProvider` plus the 12 public grid declarations shipped
/// as data definitions in Crafting Tweaks 21.1.11 (no ARR assets copied).
pub fn builtin_grids() -> &'static [GridSpec] {
    &[
        GridSpec {
            id: "minecraft:crafting",
            mod_id: "minecraft",
            menu_kind: "minecraft:crafting",
            start_slot: 1,
            width: 3,
            height: 3,
            align: ButtonAlignment::Left,
            button_offset_x: 0,
            button_offset_y: 0,
            hide_buttons: false,
            phantom_items: false,
            rotate_enabled: true,
            balance_enabled: true,
            clear_enabled: true,
            enabled: true,
        },
        GridSpec {
            id: "minecraft:inventory",
            mod_id: "minecraft",
            menu_kind: "inventory",
            start_slot: 1,
            width: 2,
            height: 2,
            align: ButtonAlignment::Left,
            button_offset_x: 0,
            button_offset_y: 0,
            hide_buttons: true,
            phantom_items: false,
            rotate_enabled: true,
            balance_enabled: true,
            clear_enabled: true,
            enabled: true,
        },
        GridSpec {
            id: "ae2:crafting_term",
            mod_id: "ae2",
            menu_kind: "ae2:crafting_term",
            start_slot: 41,
            width: 3,
            height: 3,
            align: ButtonAlignment::Left,
            button_offset_x: 0,
            button_offset_y: 0,
            hide_buttons: false,
            phantom_items: false,
            rotate_enabled: true,
            balance_enabled: true,
            clear_enabled: true,
            enabled: false,
        },
        GridSpec {
            id: "ae2:wireless_crafting_term",
            mod_id: "ae2",
            menu_kind: "ae2:wireless_crafting_term",
            start_slot: 2,
            width: 3,
            height: 3,
            align: ButtonAlignment::Left,
            button_offset_x: 0,
            button_offset_y: 0,
            hide_buttons: false,
            phantom_items: false,
            rotate_enabled: true,
            balance_enabled: true,
            clear_enabled: true,
            enabled: false,
        },
        GridSpec {
            id: "extendedcrafting:basic_table",
            mod_id: "extendedcrafting",
            menu_kind: "extendedcrafting:basic_table",
            start_slot: 1,
            width: 3,
            height: 3,
            align: ButtonAlignment::Left,
            button_offset_x: 0,
            button_offset_y: 0,
            hide_buttons: false,
            phantom_items: false,
            rotate_enabled: true,
            balance_enabled: true,
            clear_enabled: true,
            enabled: true,
        },
        GridSpec {
            id: "extendedcrafting:basic_auto_table",
            mod_id: "extendedcrafting",
            menu_kind: "extendedcrafting:basic_auto_table",
            start_slot: 1,
            width: 3,
            height: 3,
            align: ButtonAlignment::Left,
            button_offset_x: 0,
            button_offset_y: 0,
            hide_buttons: false,
            phantom_items: false,
            rotate_enabled: true,
            balance_enabled: true,
            clear_enabled: true,
            enabled: true,
        },
        GridSpec {
            id: "extendedcrafting:advanced_table",
            mod_id: "extendedcrafting",
            menu_kind: "extendedcrafting:advanced_table",
            start_slot: 1,
            width: 5,
            height: 5,
            align: ButtonAlignment::Left,
            button_offset_x: 0,
            button_offset_y: 0,
            hide_buttons: false,
            phantom_items: false,
            rotate_enabled: true,
            balance_enabled: true,
            clear_enabled: true,
            enabled: true,
        },
        GridSpec {
            id: "extendedcrafting:advanced_auto_table",
            mod_id: "extendedcrafting",
            menu_kind: "extendedcrafting:advanced_auto_table",
            start_slot: 1,
            width: 5,
            height: 5,
            align: ButtonAlignment::Right,
            button_offset_x: 0,
            button_offset_y: 36,
            hide_buttons: false,
            phantom_items: false,
            rotate_enabled: true,
            balance_enabled: true,
            clear_enabled: true,
            enabled: true,
        },
        GridSpec {
            id: "extendedcrafting:elite_table",
            mod_id: "extendedcrafting",
            menu_kind: "extendedcrafting:elite_table",
            start_slot: 1,
            width: 7,
            height: 7,
            align: ButtonAlignment::Right,
            button_offset_x: 0,
            button_offset_y: 0,
            hide_buttons: false,
            phantom_items: false,
            rotate_enabled: true,
            balance_enabled: true,
            clear_enabled: true,
            enabled: true,
        },
        GridSpec {
            id: "extendedcrafting:elite_auto_table",
            mod_id: "extendedcrafting",
            menu_kind: "extendedcrafting:elite_auto_table",
            start_slot: 1,
            width: 7,
            height: 7,
            align: ButtonAlignment::Right,
            button_offset_x: 0,
            button_offset_y: 0,
            hide_buttons: false,
            phantom_items: false,
            rotate_enabled: true,
            balance_enabled: true,
            clear_enabled: true,
            enabled: true,
        },
        GridSpec {
            id: "extendedcrafting:ultimate_table",
            mod_id: "extendedcrafting",
            menu_kind: "extendedcrafting:ultimate_table",
            start_slot: 1,
            width: 9,
            height: 9,
            align: ButtonAlignment::Right,
            button_offset_x: 0,
            button_offset_y: 0,
            hide_buttons: false,
            phantom_items: false,
            rotate_enabled: true,
            balance_enabled: true,
            clear_enabled: true,
            enabled: true,
        },
        GridSpec {
            id: "extendedcrafting:ultimate_auto_table",
            mod_id: "extendedcrafting",
            menu_kind: "extendedcrafting:ultimate_auto_table",
            start_slot: 1,
            width: 9,
            height: 9,
            align: ButtonAlignment::Right,
            button_offset_x: 0,
            button_offset_y: 0,
            hide_buttons: false,
            phantom_items: false,
            rotate_enabled: true,
            balance_enabled: true,
            clear_enabled: true,
            enabled: true,
        },
        GridSpec {
            id: "storagenetwork:request_table",
            mod_id: "storagenetwork",
            menu_kind: "storagenetwork:request_table",
            start_slot: 1,
            width: 3,
            height: 3,
            align: ButtonAlignment::Left,
            button_offset_x: 0,
            button_offset_y: 0,
            hide_buttons: false,
            phantom_items: false,
            rotate_enabled: true,
            balance_enabled: true,
            clear_enabled: true,
            enabled: true,
        },
        GridSpec {
            id: "toms_storage:crafting_terminal",
            mod_id: "toms_storage",
            menu_kind: "toms_storage:crafting_terminal",
            start_slot: 1,
            width: 3,
            height: 3,
            align: ButtonAlignment::Left,
            button_offset_x: 0,
            button_offset_y: 0,
            hide_buttons: false,
            phantom_items: false,
            rotate_enabled: true,
            balance_enabled: true,
            clear_enabled: true,
            enabled: true,
        },
    ]
}

/// Find the active grid spec matching a Horizon screen id and optional menu kind.
pub fn find_grid(screen_id: &str, menu_kind: Option<&str>) -> Option<&'static GridSpec> {
    if let Some(kind) = menu_kind {
        return builtin_grids()
            .iter()
            .find(|g| g.enabled && g.menu_kind == kind);
    }
    if screen_id == "inventory" {
        return builtin_grids()
            .iter()
            .find(|g| g.enabled && g.menu_kind == "inventory");
    }
    None
}

/// Compute GUI-pixel button rectangles for a grid's tweak buttons.
///
/// For vanilla `minecraft:crafting`, slot 1 sits at `panel_x + 30, panel_y + 17` (3x3 of 18px pitch).
pub fn compute_button_rects(
    panel: [f32; 4],
    grid_origin: [f32; 2],
    grid_width: usize,
    grid_height: usize,
    align: ButtonAlignment,
    buttons: &[TweakType],
) -> Vec<(TweakType, [f32; 4])> {
    compute_button_rects_with_offset(
        panel,
        grid_origin,
        grid_width,
        grid_height,
        align,
        [0.0, 0.0],
        buttons,
    )
}

/// Compute GUI-pixel button rectangles with an explicit `(offset_x, offset_y)`
/// shift matching upstream `buttonOffsetX` / `buttonOffsetY` grid definitions.
pub fn compute_button_rects_with_offset(
    panel: [f32; 4],
    grid_origin: [f32; 2],
    grid_width: usize,
    grid_height: usize,
    align: ButtonAlignment,
    offset: [f32; 2],
    buttons: &[TweakType],
) -> Vec<(TweakType, [f32; 4])> {
    if buttons.is_empty() {
        return Vec::new();
    }
    let pitch = 18.0_f32;
    let gx = panel[0] + grid_origin[0] + offset[0];
    let gy = panel[1] + grid_origin[1] + offset[1];
    let gw = grid_width as f32 * pitch;
    let gh = grid_height as f32 * pitch;

    let mut out = Vec::with_capacity(buttons.len());
    for (i, &tweak) in buttons.iter().enumerate() {
        let step = i as f32 * (BUTTON_SIZE + BUTTON_GAP);
        let (x, y) = match align {
            ButtonAlignment::Left => (gx - BUTTON_SIZE - 2.0, gy + step),
            ButtonAlignment::Right => (gx + gw + 2.0, gy + step),
            ButtonAlignment::Top => (gx + step, gy - BUTTON_SIZE - 2.0),
            ButtonAlignment::Bottom => (gx + step, gy + gh + 2.0),
        };
        out.push((tweak, [x, y, BUTTON_SIZE, BUTTON_SIZE]));
    }
    out
}

/// Pure representation of an item stack inside a crafting grid or inventory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlotItem {
    pub item_id: String,
    pub count: u32,
    pub max_stack: u32,
    /// Opaque equality key covering damage/components so distinct stacks never merge.
    pub fingerprint: u64,
}

impl SlotItem {
    pub fn new(item_id: impl Into<String>, count: u32, max_stack: u32) -> Self {
        Self {
            item_id: item_id.into(),
            count,
            max_stack: max_stack.max(1),
            fingerprint: 0,
        }
    }

    pub fn with_fingerprint(mut self, fingerprint: u64) -> Self {
        self.fingerprint = fingerprint;
        self
    }

    /// True if both stacks represent the exact same item and component state.
    pub fn same_kind(&self, other: &Self) -> bool {
        self.item_id == other.item_id && self.fingerprint == other.fingerprint
    }

    /// Key used for deterministic grouping in balance/spread/refill.
    pub fn group_key(&self) -> (&str, u64) {
        (self.item_id.as_str(), self.fingerprint)
    }

    pub fn is_stackable(&self) -> bool {
        self.max_stack > 1
    }

    pub fn copy_with_count(&self, count: u32) -> Option<Self> {
        if count == 0 {
            None
        } else {
            let mut copy = self.clone();
            copy.count = count;
            Some(copy)
        }
    }
}

/// Destination slot for a 3x3 grid slot, matching `DefaultGridRotateHandler`.
///
/// Center slot (4) returns `None` (left untouched).
pub fn rotate_slot_id_3x3(idx: usize, counter_clockwise: bool) -> Option<usize> {
    if idx == 4 || idx >= 9 {
        return None;
    }
    let dst = if !counter_clockwise {
        match idx {
            0 => 1,
            1 => 2,
            2 => 5,
            5 => 8,
            8 => 7,
            7 => 6,
            6 => 3,
            3 => 0,
            _ => unreachable!(),
        }
    } else {
        match idx {
            0 => 3,
            3 => 6,
            6 => 7,
            7 => 8,
            8 => 5,
            5 => 2,
            2 => 1,
            1 => 0,
            _ => unreachable!(),
        }
    };
    Some(dst)
}

/// Destination slot for a 2x2 grid slot, matching `DefaultFourByFourGridRotateHandler`.
pub fn rotate_slot_id_2x2(idx: usize, counter_clockwise: bool) -> Option<usize> {
    if idx >= 4 {
        return None;
    }
    let dst = if !counter_clockwise {
        match idx {
            0 => 1,
            1 => 3,
            3 => 2,
            2 => 0,
            _ => unreachable!(),
        }
    } else {
        match idx {
            0 => 2,
            2 => 3,
            3 => 1,
            1 => 0,
            _ => unreachable!(),
        }
    };
    Some(dst)
}

/// Destination slot for a concentric ring rotation on any `width x height` grid.
///
/// Shifts every cell one step clockwise (or counter-clockwise) along its own ring,
/// matching `DefaultRectangleGridRotateHandler` for arbitrary odd/even square or
/// rectangular crafting grids (3x3, 5x5, 7x7, 9x9, etc.).
pub fn rotate_slot_id_rect(
    idx: usize,
    width: usize,
    height: usize,
    counter_clockwise: bool,
) -> usize {
    let total = width * height;
    if idx >= total || width <= 1 || height <= 1 {
        return idx;
    }
    let col = idx % width;
    let row = idx / width;
    let layer = row.min(height - 1 - row).min(col.min(width - 1 - col));
    let left = layer;
    let right = width - 1 - layer;
    let top = layer;
    let bottom = height - 1 - layer;

    if left >= right || top >= bottom {
        return idx;
    }

    let (next_row, next_col) = if !counter_clockwise {
        if row == top && col < right {
            (row, col + 1)
        } else if col == right && row < bottom {
            (row + 1, col)
        } else if row == bottom && col > left {
            (row, col - 1)
        } else if col == left && row > top {
            (row - 1, col)
        } else {
            (row, col)
        }
    } else if row == top && col > left {
        (row, col - 1)
    } else if col == left && row < bottom {
        (row + 1, col)
    } else if row == bottom && col < right {
        (row, col + 1)
    } else if col == right && row > top {
        (row - 1, col)
    } else {
        (row, col)
    };

    next_row * width + next_col
}

/// Compute the slot permutation mapping `src_idx -> dst_idx` for a grid rotation.
pub fn rotation_permutation(width: usize, height: usize, counter_clockwise: bool) -> Vec<usize> {
    let total = width * height;
    let mut perm = vec![0usize; total];
    for (src, slot) in perm.iter_mut().enumerate() {
        *slot = match (width, height) {
            (3, 3) => rotate_slot_id_3x3(src, counter_clockwise).unwrap_or(src),
            (2, 2) => rotate_slot_id_2x2(src, counter_clockwise).unwrap_or(src),
            _ => rotate_slot_id_rect(src, width, height, counter_clockwise),
        };
    }
    perm
}

/// Rotate a crafting grid clockwise or counter-clockwise.
pub fn rotate_grid(
    grid: &[Option<SlotItem>],
    width: usize,
    height: usize,
    counter_clockwise: bool,
) -> Vec<Option<SlotItem>> {
    let total = width * height;
    if grid.len() != total {
        return grid.to_vec();
    }
    let perm = rotation_permutation(width, height, counter_clockwise);
    let mut out = vec![None; total];
    for (src, item) in grid.iter().enumerate() {
        out[perm[src]] = item.clone();
    }
    out
}

/// Evenly balance matching stackable items across the slots they already occupy.
///
/// Exact match to `DefaultGridBalanceHandler::balanceGrid`.
pub fn balance_grid(grid: &[Option<SlotItem>]) -> Vec<Option<SlotItem>> {
    let mut out = grid.to_vec();
    let mut groups: BTreeMap<(String, u64), Vec<usize>> = BTreeMap::new();
    let mut totals: BTreeMap<(String, u64), u32> = BTreeMap::new();

    for (idx, cell) in grid.iter().enumerate() {
        if let Some(stack) = cell
            && stack.is_stackable()
        {
            let key = (stack.item_id.clone(), stack.fingerprint);
            groups.entry(key.clone()).or_default().push(idx);
            *totals.entry(key).or_insert(0) += stack.count;
        }
    }

    for (key, slots) in groups {
        let total = totals[&key];
        let max_room: u64 = slots
            .iter()
            .filter_map(|&idx| out[idx].as_ref().map(|s| u64::from(s.max_stack)))
            .sum();
        if u64::from(total) > max_room {
            // Defensive: never lose items or spin infinitely on over-stacked synthetic inputs.
            continue;
        }
        let count = slots.len() as u32;
        let avg = total / count;
        let mut rem = total % count;

        for &idx in &slots {
            if let Some(stack) = out[idx].as_mut() {
                stack.count = avg;
            }
        }
        let mut cursor = 0usize;
        let max_steps = slots.len().saturating_mul(rem as usize + 1);
        let mut steps = 0usize;
        while rem > 0 && steps < max_steps {
            let idx = slots[cursor];
            if let Some(stack) = out[idx].as_mut()
                && stack.count < stack.max_stack
            {
                stack.count += 1;
                rem -= 1;
            }
            cursor += 1;
            if cursor >= slots.len() {
                cursor = 0;
            }
            steps += 1;
        }
        // Clean up any zero-count entries (defensive; shouldn't occur for non-empty inputs).
        for &idx in &slots {
            if out[idx].as_ref().is_some_and(|s| s.count == 0) {
                out[idx] = None;
            }
        }
    }

    out
}

/// Spread stacks into empty slots and balance when all empty slots are filled.
///
/// Exact match to `DefaultGridBalanceHandler::spreadGrid`: repeatedly picks the
/// largest stack with count > 1 and splits 1 into each empty slot until either
/// no empty slots remain (in which case `balance_grid` runs) or no stack has
/// count > 1.
pub fn spread_grid(grid: &[Option<SlotItem>]) -> Vec<Option<SlotItem>> {
    let mut out = grid.to_vec();
    loop {
        let mut biggest_idx: Option<usize> = None;
        let mut biggest_count = 1u32;
        for (idx, cell) in out.iter().enumerate() {
            if let Some(stack) = cell
                && stack.count > biggest_count
            {
                biggest_idx = Some(idx);
                biggest_count = stack.count;
            }
        }
        let Some(src_idx) = biggest_idx else {
            return out;
        };

        let mut hit_singleton = false;
        for idx in 0..out.len() {
            if out[idx].is_none() {
                if out[src_idx].as_ref().is_some_and(|s| s.count > 1) {
                    let single = out[src_idx].as_ref().and_then(|s| s.copy_with_count(1));
                    if let Some(s) = out[src_idx].as_mut() {
                        s.count -= 1;
                    }
                    out[idx] = single;
                } else {
                    hit_singleton = true;
                }
            }
        }

        if !hit_singleton {
            return balance_grid(&out);
        }
    }
}

/// Outcome of planning a clear operation on a grid against a player inventory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClearPlan {
    pub grid_after: Vec<Option<SlotItem>>,
    pub inv_after: Vec<Option<SlotItem>>,
    pub dropped: Vec<SlotItem>,
    pub slots_to_quick_move: Vec<usize>,
    pub slots_to_throw: Vec<usize>,
}

/// Plan clearing `grid` into `inv`, matching `DefaultGridClearHandler`.
pub fn plan_clear_grid(
    grid: &[Option<SlotItem>],
    inv: &[Option<SlotItem>],
    force: bool,
    phantom: bool,
) -> ClearPlan {
    let mut grid_after = grid.to_vec();
    let mut inv_after = inv.to_vec();
    let mut dropped = Vec::new();
    let mut slots_to_quick_move = Vec::new();
    let mut slots_to_throw = Vec::new();

    if phantom {
        grid_after.fill(None);
        return ClearPlan {
            grid_after,
            inv_after,
            dropped,
            slots_to_quick_move,
            slots_to_throw,
        };
    }

    for (idx, cell) in grid.iter().enumerate() {
        let Some(mut stack) = cell.clone() else {
            continue;
        };
        let original_count = stack.count;

        // First merge into existing partial stacks matching item & components.
        for inv_cell in inv_after.iter_mut() {
            if stack.count == 0 {
                break;
            }
            if let Some(existing) = inv_cell
                && existing.same_kind(&stack)
                && existing.count < existing.max_stack
            {
                let room = existing.max_stack - existing.count;
                let moved = room.min(stack.count);
                existing.count += moved;
                stack.count -= moved;
            }
        }
        // Then fill empty slots.
        for inv_cell in inv_after.iter_mut() {
            if stack.count == 0 {
                break;
            }
            if inv_cell.is_none() {
                let moved = stack.max_stack.min(stack.count);
                *inv_cell = stack.copy_with_count(moved);
                stack.count -= moved;
            }
        }

        if stack.count < original_count {
            slots_to_quick_move.push(idx);
        }

        if stack.count == 0 {
            grid_after[idx] = None;
        } else if force {
            dropped.push(stack);
            grid_after[idx] = None;
            slots_to_throw.push(idx);
        } else {
            grid_after[idx] = Some(stack);
        }
    }

    ClearPlan {
        grid_after,
        inv_after,
        dropped,
        slots_to_quick_move,
        slots_to_throw,
    }
}

/// Abstract menu click operation mapped 1:1 to `mod_api::MenuClick`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClickOp {
    PickupLeft(usize),
    PickupRight(usize),
    PickupOutsideLeft,
    QuickMove(usize),
    ThrowWhole(usize),
}

/// Plan clicks to rotate a crafting grid in-place with an empty cursor.
///
/// Decomposes the rotation permutation into disjoint cycles so a 3x3 ring uses
/// only 9 clicks and a 2x2 ring uses only 5 clicks, with zero item loss or dupes.
pub fn plan_rotate_clicks(
    grid_start: usize,
    current: &[Option<SlotItem>],
    cursor_empty: bool,
    width: usize,
    height: usize,
    counter_clockwise: bool,
) -> Vec<ClickOp> {
    if !cursor_empty || current.len() != width * height {
        return Vec::new();
    }
    let perm = rotation_permutation(width, height, counter_clockwise);
    let n = perm.len();
    let mut visited = vec![false; n];
    let mut ops = Vec::new();

    for start in 0..n {
        if visited[start] || perm[start] == start {
            visited[start] = true;
            continue;
        }
        // Build ordered cycle: start -> perm[start] -> perm[perm[start]] -> ...
        let mut cycle = Vec::new();
        let mut cur = start;
        while !visited[cur] {
            visited[cur] = true;
            cycle.push(cur);
            cur = perm[cur];
        }
        // Skip empty cycles cleanly.
        if cycle.iter().all(|&i| current[i].is_none()) {
            continue;
        }
        // Pick up `start`, swap into each destination along the orbit, and finish at `start`.
        // Because clicking `dst` with cursor holding `orig[src]` places `orig[src]` into `dst`
        // and picks up `orig[dst]`, walking `cycle[1], cycle[2], ..., cycle[last], cycle[0]`
        // shifts every element forward by one slot!
        //
        // WAIT: if two adjacent items in the cycle are identical and stackable, a left-click
        // would MERGE them instead of swapping! Detect that case and skip/fallback cleanly.
        let mut has_merge_hazard = false;
        for i in 0..cycle.len() {
            let src = cycle[i];
            let dst = cycle[(i + 1) % cycle.len()];
            if let (Some(a), Some(b)) = (&current[src], &current[dst])
                && a.same_kind(b)
                && a.is_stackable()
            {
                has_merge_hazard = true;
                break;
            }
        }
        if !has_merge_hazard {
            ops.push(ClickOp::PickupLeft(grid_start + cycle[0]));
            for &dst in &cycle[1..] {
                ops.push(ClickOp::PickupLeft(grid_start + dst));
            }
            ops.push(ClickOp::PickupLeft(grid_start + cycle[0]));
        } else {
            // Merge-safe fallback: use a temporary empty grid slot if one exists,
            // or transfer items cleanly via exact count moves.
            let target = rotate_grid(current, width, height, counter_clockwise);
            return plan_grid_rearrange_clicks(grid_start, current, &target);
        }
    }

    ops
}

/// Emit exact clicks to move `amount` items from `src` to `dst` assuming cursor is empty.
///
/// Requires `amount > 0`, `amount <= src.count`, and `dst` is either empty or holds
/// the exact same item with room for `amount`. Leaves cursor empty afterwards.
fn push_exact_transfer(ops: &mut Vec<ClickOp>, src: usize, dst: usize, src_count: u32, amount: u32) {
    if amount == 0 || src == dst {
        return;
    }
    if amount == src_count {
        ops.push(ClickOp::PickupLeft(src));
        ops.push(ClickOp::PickupLeft(dst));
    } else {
        ops.push(ClickOp::PickupLeft(src));
        for _ in 0..amount {
            ops.push(ClickOp::PickupRight(dst));
        }
        ops.push(ClickOp::PickupLeft(src));
    }
}

/// Plan exact clicks to transform `current` into `target` within the same grid slots.
///
/// Handles both identical-item redistributions (balance/spread) and merge-hazard
/// rotations safely without losing or duplicating items. Leaves cursor empty.
pub fn plan_grid_rearrange_clicks(
    grid_start: usize,
    current: &[Option<SlotItem>],
    target: &[Option<SlotItem>],
) -> Vec<ClickOp> {
    if current.len() != target.len() {
        return Vec::new();
    }
    let mut sim = current.to_vec();
    let mut ops = Vec::new();

    // Defensive check: total count per (item_id, fingerprint) must match.
    let mut cur_totals: BTreeMap<(String, u64), u32> = BTreeMap::new();
    let mut tgt_totals: BTreeMap<(String, u64), u32> = BTreeMap::new();
    for s in current.iter().flatten() {
        *cur_totals
            .entry((s.item_id.clone(), s.fingerprint))
            .or_insert(0) += s.count;
    }
    for s in target.iter().flatten() {
        *tgt_totals
            .entry((s.item_id.clone(), s.fingerprint))
            .or_insert(0) += s.count;
    }
    if cur_totals != tgt_totals {
        return Vec::new();
    }

    // Iterate conservatively until sim == target (bounded to avoid infinite loops).
    for _ in 0..256 {
        if sim == target {
            break;
        }
        let mut progressed = false;

        // Pass 1: find any slot needing items of kind K that is empty or already holds K,
        // and pull from a slot holding surplus K.
        for dst in 0..sim.len() {
            let Some(want) = &target[dst] else {
                continue;
            };
            let need = match &sim[dst] {
                None => want.count,
                Some(have) if have.same_kind(want) && have.count < want.count => {
                    want.count - have.count
                }
                _ => continue,
            };
            // Prefer a surplus slot holding the exact same kind.
            let src_opt = (0..sim.len()).find(|&src| {
                if src == dst {
                    return false;
                }
                let Some(have) = &sim[src] else {
                    return false;
                };
                if !have.same_kind(want) {
                    return false;
                }
                let keep = target[src]
                    .as_ref()
                    .filter(|t| t.same_kind(have))
                    .map_or(0, |t| t.count);
                have.count > keep
            });
            if let Some(src) = src_opt {
                let have_src = sim[src].as_ref().unwrap().count;
                let keep = target[src]
                    .as_ref()
                    .filter(|t| t.same_kind(want))
                    .map_or(0, |t| t.count);
                let avail = have_src - keep;
                let moved = need.min(avail);
                push_exact_transfer(
                    &mut ops,
                    grid_start + src,
                    grid_start + dst,
                    have_src,
                    moved,
                );
                // Update simulation state.
                if let Some(s) = sim[src].as_mut() {
                    s.count -= moved;
                    if s.count == 0 {
                        sim[src] = None;
                    }
                }
                match &mut sim[dst] {
                    Some(d) => d.count += moved,
                    None => sim[dst] = want.copy_with_count(moved),
                }
                progressed = true;
                break;
            }
        }
        if progressed {
            continue;
        }

        // Pass 2: break a deadlock where a slot holds the wrong kind of item by swapping
        // into an empty slot first, or direct-swapping two mismatched non-matching items.
        if let Some(empty) = (0..sim.len()).find(|&i| sim[i].is_none())
            && let Some(misplaced) = (0..sim.len()).find(|&i| {
                sim[i].as_ref().is_some_and(|have| {
                    target[i]
                        .as_ref()
                        .is_none_or(|want| !want.same_kind(have))
                })
            })
        {
            let count = sim[misplaced].as_ref().unwrap().count;
            push_exact_transfer(
                &mut ops,
                grid_start + misplaced,
                grid_start + empty,
                count,
                count,
            );
            sim.swap(misplaced, empty);
            continue;
        }

        // Pass 3: direct swap of two mismatched slots with different item kinds.
        let mut swapped = false;
        'outer: for a in 0..sim.len() {
            let Some(item_a) = &sim[a] else { continue };
            let a_wrong = target[a].as_ref().is_none_or(|t| !t.same_kind(item_a));
            if !a_wrong {
                continue;
            }
            for b in (a + 1)..sim.len() {
                let Some(item_b) = &sim[b] else { continue };
                if item_a.same_kind(item_b) {
                    continue;
                }
                let b_wants_a = target[b].as_ref().is_some_and(|t| t.same_kind(item_a));
                let a_wants_b = target[a].as_ref().is_some_and(|t| t.same_kind(item_b));
                if b_wants_a || a_wants_b {
                    ops.push(ClickOp::PickupLeft(grid_start + a));
                    ops.push(ClickOp::PickupLeft(grid_start + b));
                    ops.push(ClickOp::PickupLeft(grid_start + a));
                    sim.swap(a, b);
                    swapped = true;
                    break 'outer;
                }
            }
        }
        if !swapped {
            break;
        }
    }

    if sim == target {
        ops
    } else {
        Vec::new()
    }
}

/// Plan clicks to balance a crafting grid cleanly (cursor must be empty).
pub fn plan_balance_clicks(
    grid_start: usize,
    current: &[Option<SlotItem>],
    cursor_empty: bool,
) -> Vec<ClickOp> {
    if !cursor_empty {
        return Vec::new();
    }
    let target = balance_grid(current);
    if target == current {
        return Vec::new();
    }
    plan_grid_rearrange_clicks(grid_start, current, &target)
}

/// Plan clicks to spread a crafting grid cleanly (cursor must be empty).
pub fn plan_spread_clicks(
    grid_start: usize,
    current: &[Option<SlotItem>],
    cursor_empty: bool,
) -> Vec<ClickOp> {
    if !cursor_empty {
        return Vec::new();
    }
    let target = spread_grid(current);
    if target == current {
        return Vec::new();
    }
    plan_grid_rearrange_clicks(grid_start, current, &target)
}

/// Plan clicks to clear a crafting grid into player inventory (or drop if `force`).
///
/// When `phantom` is true, no menu clicks are emitted for real inventory transfers.
pub fn plan_clear_clicks(
    grid_start: usize,
    grid: &[Option<SlotItem>],
    inv: &[Option<SlotItem>],
    force: bool,
) -> Vec<ClickOp> {
    plan_clear_clicks_with_phantom(grid_start, grid, inv, force, false)
}

/// Plan clicks to clear a crafting grid, respecting `phantom` grid declarations.
pub fn plan_clear_clicks_with_phantom(
    grid_start: usize,
    grid: &[Option<SlotItem>],
    inv: &[Option<SlotItem>],
    force: bool,
    phantom: bool,
) -> Vec<ClickOp> {
    let plan = plan_clear_grid(grid, inv, force, phantom);
    let mut ops = Vec::with_capacity(plan.slots_to_quick_move.len() + plan.slots_to_throw.len());
    for idx in plan.slots_to_quick_move {
        ops.push(ClickOp::QuickMove(grid_start + idx));
    }
    for idx in plan.slots_to_throw {
        ops.push(ClickOp::ThrowWhole(grid_start + idx));
    }
    ops
}

/// Plan a right-click-crafts-stack gesture on crafting result slot 0.
///
/// Matches Crafting Tweaks' `rightClickCraftsStack`: if result slot holds a craftable
/// item, quick-move crafts as many copies as available inputs allow.
pub fn plan_right_click_craft_stack(result_slot_has_item: bool, is_result_slot: bool) -> Vec<ClickOp> {
    if is_result_slot && result_slot_has_item {
        vec![ClickOp::QuickMove(0)]
    } else {
        Vec::new()
    }
}

/// Pure simulator for verifying emitted `ClickOp` sequences in tests.
pub fn simulate_clicks(
    slots: &mut [Option<SlotItem>],
    cursor: &mut Option<SlotItem>,
    ops: &[ClickOp],
) {
    for &op in ops {
        match op {
            ClickOp::PickupLeft(idx) => {
                let slot = &mut slots[idx];
                match (cursor.take(), slot.take()) {
                    (None, None) => {}
                    (None, Some(s)) => *cursor = Some(s),
                    (Some(c), None) => *slot = Some(c),
                    (Some(mut c), Some(mut s)) => {
                        if c.same_kind(&s) && s.is_stackable() {
                            let room = s.max_stack.saturating_sub(s.count);
                            let moved = room.min(c.count);
                            s.count += moved;
                            c.count -= moved;
                            *slot = Some(s);
                            *cursor = if c.count > 0 { Some(c) } else { None };
                        } else {
                            *slot = Some(c);
                            *cursor = Some(s);
                        }
                    }
                }
            }
            ClickOp::PickupRight(idx) => {
                let slot = &mut slots[idx];
                match (cursor.take(), slot.take()) {
                    (None, None) => {}
                    (None, Some(mut s)) => {
                        let take = s.count.div_ceil(2);
                        let left = s.count - take;
                        *cursor = s.copy_with_count(take);
                        s.count = left;
                        *slot = if left > 0 { Some(s) } else { None };
                    }
                    (Some(mut c), None) => {
                        *slot = c.copy_with_count(1);
                        c.count -= 1;
                        *cursor = if c.count > 0 { Some(c) } else { None };
                    }
                    (Some(mut c), Some(mut s)) => {
                        if c.same_kind(&s) && s.is_stackable() && s.count < s.max_stack {
                            s.count += 1;
                            c.count -= 1;
                            *slot = Some(s);
                            *cursor = if c.count > 0 { Some(c) } else { None };
                        } else {
                            *slot = Some(c);
                            *cursor = Some(s);
                        }
                    }
                }
            }
            ClickOp::PickupOutsideLeft => {
                *cursor = None;
            }
            ClickOp::ThrowWhole(idx) => {
                slots[idx] = None;
            }
            ClickOp::QuickMove(idx) => {
                // In unit tests calling simulate_clicks on a standalone grid,
                // quick-move simply clears the slot (inventory tests use ClearPlan directly).
                slots[idx] = None;
            }
        }
    }
}

/// A single-item compression (2x2 or 3x3 -> 1) or decompression (1 -> 4/9) recipe rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompressionRule {
    pub recipe_id: String,
    pub input_item: String,
    pub input_count: u32,
    pub output_item: String,
    pub output_count: u32,
    pub grid_width: usize,
    pub grid_height: usize,
    pub is_decompress: bool,
}

impl CompressionRule {
    /// True if the rule can be executed inside a grid of dimensions `(w, h)`.
    pub fn fits_grid(&self, w: usize, h: usize) -> bool {
        self.grid_width <= w && self.grid_height <= h
    }
}

/// Classify a crafting recipe as a compression (2x2 or 3x3 uniform -> 1) or
/// decompression (1 item -> 4 or 9) rule, respecting `denylist`.
pub fn classify_compression_recipe(
    recipe_id: &str,
    input_items: &[Option<&str>],
    output_item: &str,
    output_count: u32,
    grid_width: usize,
    grid_height: usize,
    denylist: &BTreeSet<String>,
) -> Option<CompressionRule> {
    if denylist.contains(output_item) || denylist.contains(recipe_id) {
        return None;
    }
    let occupied: Vec<&str> = input_items.iter().copied().flatten().collect();
    if occupied.is_empty() {
        return None;
    }
    let first = occupied[0];
    if denylist.contains(first) {
        return None;
    }
    if !occupied.iter().all(|&id| id == first) {
        return None;
    }
    // Avoid trivial self-loops.
    if first == output_item {
        return None;
    }

    // Compression: 2x2 (4) or 3x3 (9) identical items -> 1 item.
    if (occupied.len() == 4 && grid_width == 2 && grid_height == 2 && output_count == 1)
        || (occupied.len() == 9 && grid_width == 3 && grid_height == 3 && output_count == 1)
    {
        return Some(CompressionRule {
            recipe_id: recipe_id.to_owned(),
            input_item: first.to_owned(),
            input_count: occupied.len() as u32,
            output_item: output_item.to_owned(),
            output_count,
            grid_width,
            grid_height,
            is_decompress: false,
        });
    }

    // Decompression: 1 item -> 4 or 9 items.
    if occupied.len() == 1 && (output_count == 4 || output_count == 9) {
        return Some(CompressionRule {
            recipe_id: recipe_id.to_owned(),
            input_item: first.to_owned(),
            input_count: 1,
            output_item: output_item.to_owned(),
            output_count,
            grid_width: 1,
            grid_height: 1,
            is_decompress: true,
        });
    }

    None
}

/// Planned compression/decompression execution result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompressPlan {
    pub rule: CompressionRule,
    /// Number of recipe crafts to perform.
    pub crafts: u32,
    pub total_input_consumed: u32,
    pub total_output_produced: u32,
}

/// Select the best matching compression/decompression rule for `item_id`
/// given available count and grid dimensions. Prefers 3x3 over 2x2 when both fit.
pub fn select_compress_rule<'a>(
    item_id: &str,
    available_count: u32,
    rules: &'a [CompressionRule],
    compress_type: CompressType,
    grid_width: usize,
    grid_height: usize,
) -> Option<&'a CompressionRule> {
    let want_decompress = compress_type.is_decompress();
    rules
        .iter()
        .filter(|r| {
            r.is_decompress == want_decompress
                && r.input_item == item_id
                && r.fits_grid(grid_width, grid_height)
                && available_count >= r.input_count
        })
        .max_by_key(|r| r.input_count)
}

/// Find the best matching compression/decompression rule for `item_id` and compute
/// how many times to craft it for `compress_type`.
pub fn plan_compress(
    item_id: &str,
    available_count: u32,
    rules: &[CompressionRule],
    compress_type: CompressType,
    max_output_stack: u32,
    grid_width: usize,
    grid_height: usize,
) -> Option<CompressPlan> {
    let rule = select_compress_rule(
        item_id,
        available_count,
        rules,
        compress_type,
        grid_width,
        grid_height,
    )?;

    let max_by_input = available_count / rule.input_count;
    let crafts = match compress_type {
        CompressType::CompressOne | CompressType::DecompressOne => 1,
        CompressType::CompressStack | CompressType::DecompressStack => {
            let max_by_stack = (max_output_stack / rule.output_count).max(1);
            max_by_input.min(max_by_stack)
        }
        CompressType::CompressAll | CompressType::DecompressAll => max_by_input,
    };

    if crafts == 0 {
        return None;
    }
    Some(CompressPlan {
        rule: rule.clone(),
        crafts,
        total_input_consumed: crafts * rule.input_count,
        total_output_produced: crafts * rule.output_count,
    })
}

/// Infer square crafting matrix dimensions from input slot count (2x2, 3x3, 5x5, 7x7, 9x9).
pub fn infer_matrix_dims(len: usize) -> (usize, usize) {
    match len {
        4 => (2, 2),
        9 => (3, 3),
        25 => (5, 5),
        49 => (7, 7),
        81 => (9, 9),
        n => (n, 1),
    }
}

/// Remap a recorded `LastCrafted` recipe layout into a target `grid_width x grid_height` grid.
///
/// Shifts occupied cells to the top-left origin so 2x2 recipes refill cleanly on
/// 3x3 tables (with proper row stride) and 2x2-sized recipes crafted on 3x3 tables
/// can also refill into 2x2 player inventory grids. Returns `None` if the occupied
/// bounding box does not fit the target grid.
pub fn remap_last_crafted_for_grid(
    last: &LastCrafted,
    grid_width: usize,
    grid_height: usize,
) -> Option<LastCrafted> {
    if grid_width == 0 || grid_height == 0 || last.width == 0 || last.height == 0 {
        return None;
    }
    let mut min_r = usize::MAX;
    let mut max_r = 0usize;
    let mut min_c = usize::MAX;
    let mut max_c = 0usize;
    let mut any = false;

    for (idx, cell) in last.cells.iter().enumerate() {
        if cell.is_none() {
            continue;
        }
        let r = idx / last.width;
        let c = idx % last.width;
        min_r = min_r.min(r);
        max_r = max_r.max(r);
        min_c = min_c.min(c);
        max_c = max_c.max(c);
        any = true;
    }
    if !any {
        return None;
    }
    let box_h = max_r - min_r + 1;
    let box_w = max_c - min_c + 1;
    if box_w > grid_width || box_h > grid_height {
        return None;
    }

    let mut cells = vec![None; grid_width * grid_height];
    for (idx, cell) in last.cells.iter().enumerate() {
        let Some(item) = cell else { continue };
        let r = idx / last.width - min_r;
        let c = idx % last.width - min_c;
        cells[r * grid_width + c] = Some(item.clone());
    }
    Some(LastCrafted {
        recipe_id: last.recipe_id.clone(),
        width: grid_width,
        height: grid_height,
        cells,
    })
}

/// Recorded recipe layout from the last crafting operation (`item_crafted`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LastCrafted {
    pub recipe_id: String,
    pub width: usize,
    pub height: usize,
    pub cells: Vec<Option<SlotItem>>,
}

/// One item pull for refilling a crafting grid from player inventory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RefillMove {
    pub inv_slot: usize,
    pub grid_slot: usize,
    pub count: u32,
}

/// Outcome of `plan_refill`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RefillPlan {
    pub moves: Vec<RefillMove>,
    pub iterations: usize,
}

/// Plan refilling `grid` from `inv` using the `last` crafted recipe matrix.
///
/// Mirrors `DefaultGridRefillHandler`: caps at `MAX_REFILL_ITERATIONS` (64) when
/// `full_stack` is true, skips unstackable or full grid slots, and matches by
/// item id and component fingerprint.
pub fn plan_refill(
    grid: &[Option<SlotItem>],
    inv: &[Option<SlotItem>],
    last: &LastCrafted,
    full_stack: bool,
) -> RefillPlan {
    let mut sim_grid = grid.to_vec();
    let mut sim_inv = inv.to_vec();
    let mut moves = Vec::new();
    let mut iterations = 0usize;

    let max_iters = if full_stack { MAX_REFILL_ITERATIONS } else { 1 };
    for _ in 0..max_iters {
        let mut iter_moves = Vec::new();
        let mut reserved: Vec<u32> = vec![0; sim_inv.len()];
        let mut ok = true;

        for (g_idx, want_opt) in last.cells.iter().enumerate() {
            let Some(want) = want_opt else { continue };
            if g_idx >= sim_grid.len() {
                ok = false;
                break;
            }
            if let Some(existing) = &sim_grid[g_idx]
                && (!existing.is_stackable()
                    || existing.count >= existing.max_stack
                    || !existing.same_kind(want))
            {
                ok = false;
                break;
            }
            // Find an inventory slot with an unreserved matching item.
            let found = sim_inv.iter().enumerate().find_map(|(i_idx, slot)| {
                let s = slot.as_ref()?;
                if s.same_kind(want) && s.count > reserved[i_idx] {
                    Some(i_idx)
                } else {
                    None
                }
            });
            let Some(i_idx) = found else {
                ok = false;
                break;
            };
            reserved[i_idx] += 1;
            iter_moves.push((i_idx, g_idx, want.clone()));
        }

        if !ok || iter_moves.is_empty() {
            break;
        }

        for (i_idx, g_idx, want) in iter_moves {
            if let Some(s) = sim_inv[i_idx].as_mut() {
                s.count -= 1;
                if s.count == 0 {
                    sim_inv[i_idx] = None;
                }
            }
            match &mut sim_grid[g_idx] {
                Some(g) => g.count += 1,
                None => sim_grid[g_idx] = want.copy_with_count(1),
            }
            moves.push(RefillMove {
                inv_slot: i_idx,
                grid_slot: g_idx,
                count: 1,
            });
        }
        iterations += 1;
    }

    RefillPlan { moves, iterations }
}

/// Plan transferring an inventory stack into matching or empty crafting grid slots.
///
/// Matches `DefaultGridTransferHandler`: first tops off matching non-full slots,
/// then fills the first empty slot. Returns `(grid_slot, count)` moves.
pub fn plan_transfer_stack(
    grid: &[Option<SlotItem>],
    source: &SlotItem,
) -> Vec<(usize, u32)> {
    let mut remaining = source.count;
    let mut moves = Vec::new();

    // First try existing matching non-full stackable slots.
    if source.is_stackable() {
        for (idx, cell) in grid.iter().enumerate() {
            if remaining == 0 {
                break;
            }
            if let Some(existing) = cell
                && existing.same_kind(source)
                && existing.count < existing.max_stack
            {
                let room = existing.max_stack - existing.count;
                let moved = room.min(remaining);
                moves.push((idx, moved));
                remaining -= moved;
            }
        }
    }

    // Then fall back to the first empty slot.
    if remaining > 0
        && let Some(empty_idx) = grid.iter().position(Option::is_none)
    {
        let moved = source.max_stack.min(remaining);
        moves.push((empty_idx, moved));
    }

    moves
}

/// Parsed `/craftingtweaks` subcommand.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CtCommand {
    DebugToggle,
    Status,
    SetMode(CraftingTweaksMode),
    DenylistShow,
    DenylistAdd(String),
    DenylistRemove(String),
    GridsList,
    RefillInfo,
}

/// Parse literals + optional string argument for `/craftingtweaks` commands.
pub fn parse_command(literals: &[String], arg: Option<&str>) -> Option<CtCommand> {
    let sub = literals.get(1).map(String::as_str)?;
    match sub {
        "debug" => Some(CtCommand::DebugToggle),
        "status" => Some(CtCommand::Status),
        "grids" => Some(CtCommand::GridsList),
        "refill" => Some(CtCommand::RefillInfo),
        "mode" => {
            let m = CraftingTweaksMode::from_name(arg?)?;
            Some(CtCommand::SetMode(m))
        }
        "denylist" => match literals.get(2).map(String::as_str) {
            None => Some(CtCommand::DenylistShow),
            Some("add") => {
                let id = arg?;
                if is_valid_id(id) {
                    Some(CtCommand::DenylistAdd(id.to_owned()))
                } else {
                    None
                }
            }
            Some("remove") => {
                let id = arg?;
                if is_valid_id(id) {
                    Some(CtCommand::DenylistRemove(id.to_owned()))
                } else {
                    None
                }
            }
            _ => None,
        },
        _ => None,
    }
}

/// Format the debug toggle message matching `CraftingTweaksCommand`.
pub fn format_debug_message(enabled: bool) -> String {
    format!("Crafting Tweaks debug mode: {enabled}")
}

/// Format the status summary message for `/craftingtweaks status`.
pub fn format_status_message(cfg: &CraftingTweaksConfig, last_recipe: Option<&str>) -> String {
    let enabled_grids = builtin_grids().iter().filter(|g| g.enabled).count();
    let total_grids = builtin_grids().len();
    let last = last_recipe.unwrap_or("none");
    format!(
        "Crafting Tweaks: mode={}, debug={}, grids={}/{}, denylist={}, right_click_stack={}, last_crafted={}",
        cfg.mode.as_str(),
        cfg.debug_mode,
        enabled_grids,
        total_grids,
        cfg.compress_denylist.len(),
        cfg.right_click_crafts_stack,
        last,
    )
}
