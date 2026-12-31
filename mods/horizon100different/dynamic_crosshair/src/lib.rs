// SPDX-License-Identifier: LGPL-3.0-only
// A port to Horizon of Dynamic Crosshair by Crendgrim (https://github.com/Crendgrim/DynamicCrosshair).

//! Dynamic Crosshair: the crosshair disappears when there is nothing to do and changes its
//! shape with what a click would do.
//!
//! Client-side only. Vanilla's crosshair layer is left to draw, attack indicator and all. After
//! it, the mod draws vanilla's cross a second time through the same inverting blend, which puts
//! back what was under it, and then draws its own shape. `rules` decides, `shapes` draws.
mod rules;
mod shapes;

use mod_api::client::hud_layout::{Blend, GuiDraw};
use mod_api::{
    ClientHost, CrosshairTarget, Flow, GuiLayerPostEvent, GuiLayerPreEvent, Hand, Hooks, Host,
    HostBlockStates, LivingRef, PlayerRef, Registrar, RegistrationContext, SettingSpec,
};
use std::borrow::Cow;
use std::sync::atomic::{AtomicBool, Ordering};

const LAYER: &str = "minecraft:crosshair";

const ENABLED: &str = "enabled";
const SHAPES: &str = "shapes";
const SIZE: &str = "size";
const HIDE_IDLE: &str = "hide_idle";
const HIDE_SCREENS: &str = "hide_in_menus";
const HIDE_MAP: &str = "hide_with_map";
const MARK_TOOL: &str = "mark_tool";
const ON_BLOCK: &str = "on_blocks";
const ON_ENTITY: &str = "on_mobs";
const TOOL_ALWAYS: &str = "tool_always";
const MELEE: &str = "with_weapons";
const RANGED: &str = "with_bows";
const THROWABLE: &str = "with_throwables";
const BLOCKS: &str = "with_blocks";
const USABLE: &str = "with_usable_items";
const SHIELD: &str = "with_shields";

#[derive(Default)]
struct DynamicCrosshair {
    /// Set before the crosshair layer draws, so only a layer that drew is replaced.
    drawing: AtomicBool,
}

/// What to do with this frame's crosshair.
enum Plan {
    Vanilla,
    Hide,
    Draw(shapes::Picture),
}

/// How many GUI pixels one pixel of the crosshair takes.
fn size(host: &dyn ClientHost) -> i32 {
    let value = host.setting_f64(SIZE).unwrap_or(1.0);
    if value.is_finite() { value.round().clamp(1.0, 4.0) as i32 } else { 1 }
}

/// The game's own cross: left alone at its own size, drawn by the mod when bigger.
fn usual(host: &dyn ClientHost) -> Plan {
    if size(host) > 1 { Plan::Draw(shapes::plain()) } else { Plan::Vanilla }
}

fn on(host: &dyn ClientHost, key: &str) -> bool {
    host.setting_bool(key).unwrap_or(true)
}

fn options(host: &dyn ClientHost) -> rules::Options {
    rules::Options {
        on_block: on(host, ON_BLOCK),
        on_entity: on(host, ON_ENTITY),
        tool_always: on(host, TOOL_ALWAYS),
        melee: on(host, MELEE),
        ranged: on(host, RANGED),
        throwable: on(host, THROWABLE),
        blocks: on(host, BLOCKS),
        usable: on(host, USABLE),
        shield: on(host, SHIELD),
    }
}

fn held(
    host: &dyn ClientHost,
    player: PlayerRef,
    living: LivingRef,
    hand: Hand,
    aimed: Option<&CrosshairTarget>,
) -> Option<rules::Held> {
    let plain: &dyn Host = host;
    let stack = living.hand_item(plain, hand)?;
    let id = stack.item().id(plain);
    if id == "minecraft:air" {
        return None;
    }
    let mut held = rules::Held {
        is_block: host.block_key(&id).is_some(),
        id,
        correct: false,
        speed: 1.0,
    };
    if let Some(CrosshairTarget::Block { pos, state, .. }) = aimed {
        held.correct =
            host.block_states().is_correct_tool_for_drops(*state, &stack).unwrap_or(false);
        if let Some(level) = player.level(plain) {
            held.speed =
                level.block_break_speed(plain, [pos.x, pos.y, pos.z], Some(&stack)).unwrap_or(1.0);
        }
    }
    Some(held)
}

fn plan(host: &dyn ClientHost) -> Plan {
    if !on(host, ENABLED) {
        return Plan::Vanilla;
    }
    let Some(player) = host.local_player() else {
        return Plan::Vanilla;
    };
    let plain: &dyn Host = host;
    // A spectator only gets a crosshair over something to open: that is vanilla's to decide.
    if player.is_spectator(plain).unwrap_or(false) {
        return Plan::Vanilla;
    }
    if on(host, HIDE_SCREENS) && host.current_screen().is_some() {
        return Plan::Hide;
    }
    let Some(living) = host.living(player.entity()) else {
        return Plan::Vanilla;
    };
    let aimed = host.crosshair_target();
    let target = match &aimed {
        Some(CrosshairTarget::Block { state, .. }) => rules::Target::AimedBlock {
            id: state.block().id(plain),
            hardness: host.block_states().destroy_speed(*state).unwrap_or(1.0),
        },
        Some(CrosshairTarget::Entity { entity, .. }) => match entity.kind(plain) {
            Some(kind) => rules::Target::AimedMob { id: kind.id(plain) },
            None => rules::Target::Nothing,
        },
        _ => rules::Target::Nothing,
    };
    let situation = rules::Situation {
        main: held(host, player, living, Hand::Main, aimed.as_ref()),
        off: held(host, player, living, Hand::Off, aimed.as_ref()),
        target,
        sneaking: player.entity().is_shift_key_down(plain).unwrap_or(false),
        hungry: player.food(plain).is_some_and(|food| food.level < 20),
    };
    if on(host, HIDE_MAP)
        && situation.off.is_none()
        && situation.main.as_ref().is_some_and(|h| h.id == "minecraft:filled_map")
    {
        return Plan::Hide;
    }
    let cross = rules::decide(&situation, &options(host));
    if !cross.any() {
        return if on(host, HIDE_IDLE) { Plan::Hide } else { usual(host) };
    }
    if !on(host, SHAPES) {
        return usual(host);
    }
    Plan::Draw(shapes::picture(cross, on(host, MARK_TOOL)))
}

fn sprite(x: i32, y: i32, size: i32, region: Option<[i32; 4]>) -> GuiDraw {
    GuiDraw::Sprite {
        sprite: Cow::Borrowed("hud/crosshair"),
        x,
        y,
        w: size,
        h: size,
        region,
        color: 0xFFFF_FFFF,
        blend: Blend::Crosshair,
    }
}

/// The draws that turn vanilla's crosshair into `plan`'s, on a GUI `width` by `height`.
fn draws(plan: &Plan, width: i32, height: i32, size: i32) -> Vec<GuiDraw> {
    let (left, top) = ((width - 15) / 2, (height - 15) / 2);
    let picture = match plan {
        Plan::Vanilla => return Vec::new(),
        Plan::Hide => None,
        Plan::Draw(picture) => Some(picture),
    };
    // Inverting vanilla's white cross again takes it away.
    let mut out = vec![sprite(left, top, 15, None)];
    if let Some(picture) = picture {
        let (from_x, from_y) = (shapes::origin(left, size), shapes::origin(top, size));
        let white = [15 * size, 15 * size, 7 * size, 7 * size];
        for &(x, y) in &picture.inverted {
            // One pixel of the middle of vanilla's cross, which is white, `size` times as big.
            out.push(sprite(from_x + x * size, from_y + y * size, size, Some(white)));
        }
        for &(x, y, color) in &picture.coloured {
            let (x0, y0) = (from_x + x * size, from_y + y * size);
            out.push(GuiDraw::Fill { x0, y0, x1: x0 + size, y1: y0 + size, color });
        }
    }
    out
}

#[mod_api::horizon_mod]
impl Hooks for DynamicCrosshair {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        // Labels are translation keys. They are the English words themselves, so they read
        // right with no language file; assets/dynamic_crosshair/lang/ translates them.
        let settings = [
            SettingSpec::toggle(ENABLED, "Dynamic crosshair", true),
            SettingSpec::toggle(SHAPES, "Change the crosshair shape", true)
                .tooltip("Off: the usual cross, which still hides when there is nothing to do."),
            SettingSpec::range(SIZE, "Crosshair size", 1.0, 4.0, 1.0, 1.0),
            SettingSpec::toggle(HIDE_IDLE, "Hide when there is nothing to do", true),
            SettingSpec::toggle(HIDE_SCREENS, "Hide while a menu is open", true),
            SettingSpec::toggle(HIDE_MAP, "Hide while reading a map", true),
            SettingSpec::toggle(MARK_TOOL, "Mark the right and the wrong tool", true)
                .tooltip("A green dot for the right tool, a red cross for the wrong one."),
            SettingSpec::toggle(ON_BLOCK, "Show on blocks", true),
            SettingSpec::toggle(ON_ENTITY, "Show on mobs and players", true),
            SettingSpec::toggle(TOOL_ALWAYS, "Always show with a tool", true)
                .tooltip("Off: a tool shows the crosshair only while aimed at something."),
            SettingSpec::toggle(MELEE, "Show with a weapon", true),
            SettingSpec::toggle(RANGED, "Show with a bow", true),
            SettingSpec::toggle(THROWABLE, "Show with things to throw", true),
            SettingSpec::toggle(BLOCKS, "Show with a block to place", true),
            SettingSpec::toggle(USABLE, "Show with things to use", true),
            SettingSpec::toggle(SHIELD, "Show with a shield", true),
        ];
        for setting in settings {
            let _ = r.register_setting(setting);
        }
    }

    fn gui_layer_pre(&self, _host: &dyn ClientHost, event: &mut GuiLayerPreEvent<'_>) -> Flow {
        if event.layer == LAYER {
            self.drawing.store(true, Ordering::Relaxed);
        }
        Flow::Continue
    }

    fn gui_layer_post(&self, host: &dyn ClientHost, event: &mut GuiLayerPostEvent<'_>) {
        if event.layer != LAYER || !self.drawing.swap(false, Ordering::Relaxed) {
            return;
        }
        let plan = plan(host);
        let [width, height] = event.draw.size();
        if !width.is_finite() || !height.is_finite() {
            return;
        }
        let draws = draws(&plan, width as i32, height as i32, size(host));
        if !draws.is_empty() {
            let _ = event.draw.gui_paint(&draws);
        }
    }
}
