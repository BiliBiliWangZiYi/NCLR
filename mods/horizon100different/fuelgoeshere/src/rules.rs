//! Pure domain rules for Fuel Goes Here (zero Horizon types; unit-tested in `tests/logic`).
//!
//! Mirrors the exact semantics of `MixinAbstractFurnaceMenu`,
//! `MixinBlockIronFurnaceContainerBase`, and `ModTags.FORCED_FUELS`:
//! when shift-clicking an item from the player's inventory into a furnace menu,
//! if the item is a valid cooking fuel **and** belongs to `#fuelgoeshere:forced_fuels`,
//! route it to the fuel slot (slot 1) first whenever slot 1 is empty or holds a
//! stackable matching stack below its maximum stack size — even if the item also
//! has a smelting recipe.

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "fuelgoeshere";

/// Item tag controlling which fuels are prioritized into the furnace fuel slot.
pub const FORCED_FUELS_TAG: &str = "fuelgoeshere:forced_fuels";

/// Default members of `#fuelgoeshere:forced_fuels` when tag metadata is unavailable.
pub const DEFAULT_FORCED_FUELS: &[&str] = &["minecraft:coal", "minecraft:charcoal"];

/// Vanilla furnace menu types whose `quickMoveStack` routes input before fuel.
pub const FURNACE_MENU_KINDS: &[&str] = &[
    "minecraft:furnace",
    "minecraft:blast_furnace",
    "minecraft:smoker",
];

/// Furnace fuel slot index in `AbstractFurnaceMenu` (0 = input, 1 = fuel, 2 = result).
pub const FUEL_SLOT_INDEX: usize = 1;

/// First player inventory slot index in `AbstractFurnaceMenu` (3..=29 main, 30..=38 hotbar).
pub const FIRST_PLAYER_SLOT_INDEX: usize = 3;

/// `ClickType.QUICK_MOVE` protocol id used by `ContainerClick`.
pub const QUICK_MOVE_MODE: i32 = 1;

/// GLFW shift modifier bit (`GLFW_MOD_SHIFT`).
pub const GLFW_MOD_SHIFT: u32 = 1;

/// GLFW left mouse button index.
pub const GLFW_MOUSE_LEFT: i32 = 0;

/// GLFW right mouse button index.
pub const GLFW_MOUSE_RIGHT: i32 = 1;

/// Diagnostic command name registered by this port.
pub const COMMAND_NAME: &str = "fuelgoeshere";

/// Pure-Rust description of an item stack participating in a furnace quick-move check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StackView {
    /// Stack size (`count > 0` for non-empty stacks).
    pub count: u32,
    /// Maximum allowed stack size in the destination fuel slot.
    pub max_stack_size: u32,
}

impl StackView {
    /// Create a new stack view.
    pub const fn new(count: u32, max_stack_size: u32) -> Self {
        Self {
            count,
            max_stack_size,
        }
    }
}

/// Optional furnace variant flags matching `MixinBlockIronFurnaceContainerBase`.
///
/// Vanilla furnaces always use `FurnaceContext::vanilla()`. When/if Iron Furnaces
/// is ported, factory and generator variants must NOT force fuels into slot 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FurnaceContext {
    /// Whether the target furnace is an Iron Furnaces factory variant.
    pub is_factory: bool,
    /// Whether the target furnace is an Iron Furnaces generator variant.
    pub is_generator: bool,
}

impl FurnaceContext {
    /// Standard vanilla furnace (`furnace`, `blast_furnace`, or `smoker`).
    pub const fn vanilla() -> Self {
        Self {
            is_factory: false,
            is_generator: false,
        }
    }

    /// Returns `true` when this furnace type allows forced-fuel routing.
    pub const fn allows_forced_fuel(self) -> bool {
        !self.is_factory && !self.is_generator
    }
}

impl Default for FurnaceContext {
    fn default() -> Self {
        Self::vanilla()
    }
}

/// Decision produced by `plan_fuel_route`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FuelRoutePlan {
    /// Leave routing to vanilla `quickMoveStack`.
    Default,
    /// Route `move_count` items into the fuel slot, leaving `remaining` in the source slot.
    MoveToFuel { move_count: u32, remaining: u32 },
}

/// Pure-Rust representation of a predicted left-click step for the client menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClientClickStep {
    /// Left-click pickup/place on `slot`.
    PickupLeft { slot: usize },
}

/// Check whether a Horizon identifier string is syntactically valid.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':')
        })
}

/// Returns `true` if `menu_kind` is a supported vanilla furnace menu type.
pub fn is_furnace_menu_kind(menu_kind: &str) -> bool {
    FURNACE_MENU_KINDS.contains(&menu_kind)
}

/// Returns `true` if `item_id` is in the default `#fuelgoeshere:forced_fuels` list.
pub fn is_default_forced_fuel(item_id: &str) -> bool {
    DEFAULT_FORCED_FUELS.contains(&item_id)
}

/// Exact port of `MixinAbstractFurnaceMenu.forceFuel` / `MixinBlockIronFurnaceContainerBase.forceFuel`.
///
/// Returns `true` when `canSmelt` / `hasRecipe` should be suppressed so the
/// item routes to the fuel slot (slot 1) first.
pub fn should_force_fuel(
    is_fuel: bool,
    is_forced_fuel: bool,
    ctx: FurnaceContext,
    src: StackView,
    fuel: Option<StackView>,
    same_stackable: bool,
) -> bool {
    if !ctx.allows_forced_fuel() || !is_fuel || !is_forced_fuel {
        return false;
    }
    if src.count == 0 || src.max_stack_size == 0 {
        return false;
    }
    match fuel {
        None => true,
        Some(existing) if existing.count == 0 => true,
        Some(existing) => same_stackable && existing.count < existing.max_stack_size,
    }
}

/// Plan the exact item counts moved into the fuel slot on a forced-fuel quick-move.
pub fn plan_fuel_route(
    is_fuel: bool,
    is_forced_fuel: bool,
    ctx: FurnaceContext,
    src: StackView,
    fuel: Option<StackView>,
    same_stackable: bool,
) -> FuelRoutePlan {
    if !should_force_fuel(is_fuel, is_forced_fuel, ctx, src, fuel, same_stackable) {
        return FuelRoutePlan::Default;
    }
    let space = match fuel {
        None => src.max_stack_size,
        Some(existing) if existing.count == 0 => src.max_stack_size,
        Some(existing) => existing.max_stack_size.saturating_sub(existing.count),
    };
    let move_count = src.count.min(space);
    if move_count == 0 {
        return FuelRoutePlan::Default;
    }
    FuelRoutePlan::MoveToFuel {
        move_count,
        remaining: src.count - move_count,
    }
}

/// Returns `true` when a client mouse event is a candidate shift-click inside a
/// furnace player-inventory slot with an empty cursor.
pub fn should_intercept_client_mouse(
    menu_kind: Option<&str>,
    button: i32,
    pressed: bool,
    modifiers: u32,
    hovered_slot: Option<usize>,
    has_carried: bool,
) -> bool {
    let Some(kind) = menu_kind else {
        return false;
    };
    let Some(slot) = hovered_slot else {
        return false;
    };
    pressed
        && is_furnace_menu_kind(kind)
        && (button == GLFW_MOUSE_LEFT || button == GLFW_MOUSE_RIGHT)
        && (modifiers & GLFW_MOD_SHIFT) != 0
        && slot >= FIRST_PLAYER_SLOT_INDEX
        && !has_carried
}

/// Returns `true` when a server `ContainerClick` is a candidate quick-move from
/// a player inventory slot inside a container window.
///
/// Unlike client predicted `Pickup` clicks, server quick-move handling works
/// even while the player holds a stack on their cursor (`has_carried` is ignored).
pub fn should_intercept_server_click(window: i32, mode: i32, button: i32, slot: i32) -> bool {
    window != 0
        && mode == QUICK_MOVE_MODE
        && (button == GLFW_MOUSE_LEFT || button == GLFW_MOUSE_RIGHT)
        && usize::try_from(slot).is_ok_and(|idx| idx >= FIRST_PLAYER_SLOT_INDEX)
}

/// Build the minimal sequence of left-click pickup steps to transfer items from
/// `src_slot` into `fuel_slot` when the client cursor is initially empty.
///
/// - When the whole source stack fits (`remaining == 0`), 2 clicks suffice:
///   pick up `src_slot`, drop into `fuel_slot`.
/// - When part of the stack remains (`remaining > 0`), a 3rd click puts the
///   leftover back into `src_slot` so the cursor ends empty.
pub fn plan_client_clicks(
    src_slot: usize,
    fuel_slot: usize,
    plan: FuelRoutePlan,
) -> Vec<ClientClickStep> {
    match plan {
        FuelRoutePlan::Default => Vec::new(),
        FuelRoutePlan::MoveToFuel { remaining: 0, .. } => vec![
            ClientClickStep::PickupLeft { slot: src_slot },
            ClientClickStep::PickupLeft { slot: fuel_slot },
        ],
        FuelRoutePlan::MoveToFuel { .. } => vec![
            ClientClickStep::PickupLeft { slot: src_slot },
            ClientClickStep::PickupLeft { slot: fuel_slot },
            ClientClickStep::PickupLeft { slot: src_slot },
        ],
    }
}

/// Format a concise status message for the `/fuelgoeshere` diagnostic command.
pub fn format_status_message(tag_bound: bool, forced_fuels: &[String]) -> String {
    let source = if tag_bound { "tag" } else { "fallback" };
    let list = if forced_fuels.is_empty() {
        "(empty)".to_owned()
    } else {
        forced_fuels.join(", ")
    };
    format!(
        "Fuel Goes Here active | menus={} | #{} ({source})=[{list}]",
        FURNACE_MENU_KINDS.join(","),
        FORCED_FUELS_TAG,
    )
}
