//! The menu family — the port of production's menu receivers
//! (hooks.rs 4579–4950, 4766–4850, pin 441f49d5), with the
//! reshapes the new API forces recorded here and in
//! BEHAVIOR2-REPORT.md:
//!
//! - The block-entity view the Parts are handed
//!   (`ModBlockEntityView`, vocab `src/block/types.rs:64`) derefs
//!   to exactly the fields production's `with_block_entity`
//!   conversion produced — `{ nbt: Compound, items, data }` — so
//!   the conversion is a read/write of the view itself: data
//!   through `convert::compound_to_nbt` / `nbt_to_compound`, items
//!   through `slot_of` / `native_stack`, and the `pluto:menu_data`
//!   IntArray mirrored into the view's data slots, production's
//!   rule. No transaction or sync call exists on this path; the
//!   view's own checkpointing is the write-back.
//! - A button press's menu *switch* target has no core route:
//!   production queued it through the `pluto_menu_switch` pack
//!   transport. The press runs and its data/items/carried land;
//!   the switch is dropped and counted (gap candidate).
//! - The block entity tick names no dimension. Production read
//!   the ticking level off its host; here the level is found by
//!   probing the three vanilla dimensions for the level whose
//!   block entity at `pos` has this view's kind — a custom
//!   dimension's ticking block entities get no world scope and
//!   are skipped, recorded. The signal half keeps production's
//!   change filter (first sight counts as a change).
//! - `screen_draw`'s event carries no mouse position; production
//!   passed `host.cursor()`. The pure draw runs with the mouse at
//!   [0, 0] — hover-dependent drawing differs, recorded. The
//!   equipment-slot overlay production drew after the pure draw
//!   (live equipment at PlayerEquipment-sourced slots) is not
//!   ported: the client host here names no acting player.
//! - There is no `menu_input_closed` receiver in the Hooks trait
//!   at this pin, so production's input-close dispatch has no
//!   landing spot (gap candidate). The pure `slot_click` staging
//!   (`MenuAccess`) likewise has no receiver that hands a menu's
//!   slots to a bridge: no pure caller reaches `slot_click`
//!   outside its own module, recorded in the report.

use std::collections::HashMap;
use std::sync::Mutex;

use super::{convert, player_ops, world};
use crate::pure::base::{Nbt, NbtCompound};
use crate::pure::block_entity_api_v1::{self, ItemSlot};
use crate::pure::screen_handler_api_v1::{self, ScreenCanvas};

/// The `menu_clicked` hook's production half: the pure dispatch,
/// under the player-ops scope (production's click callbacks reach
/// the clicking player through it).
pub fn menu_clicked(host: &mut dyn mod_api::ServerHost, event: &mod_api::MenuClickedEvent) {
    player_ops::scoped_server(host, || {
        screen_handler_api_v1::menu_clicked(event.uuid, event.window, event.slot, event.button, event.mode);
    });
}

/// The `menu_closed` hook's production half.
pub fn menu_closed(host: &mut dyn mod_api::ServerHost, event: &mod_api::MenuClosedEvent) {
    player_ops::scoped_server(host, || {
        screen_handler_api_v1::menu_closed(event.uuid, event.window);
    });
}

/// The `recipe_sources` hook: production's `menu_links`. A block
/// with dynamic links answers them under the world scope of the
/// viewing player's level; every other block contributes its
/// static neighbour offsets.
pub fn recipe_sources(host: &mut dyn mod_api::ServerHost, event: &mut mod_api::RecipeSourcesEvent<'_>) {
    let Some(block) = block_entity_api_v1::block_of_menu(event.menu) else { return };
    if screen_handler_api_v1::has_menu_links(&block) {
        let dimension = {
            let host_ref: &dyn mod_api::Host = host;
            host.player(event.player)
                .and_then(|player| player.level(host_ref))
                .and_then(|level| level.dimension().id(host_ref))
        };
        let Some(dimension) = dimension else { return };
        let links = world::scoped_world(host, &dimension, || {
            screen_handler_api_v1::menu_links(&block, event.pos)
        })
        .flatten();
        if let Some(links) = links {
            event.sources.extend(links);
        }
    } else {
        for offset in screen_handler_api_v1::neighbour_sources(&block) {
            event.sources.push([
                event.pos[0] + offset[0],
                event.pos[1] + offset[1],
                event.pos[2] + offset[2],
            ]);
        }
    }
}

/// Reads a view into the pure shapes: its data compound and its
/// item slots.
fn view_state(
    host: &dyn mod_api::Host,
    view: &mod_api::ModBlockEntityView<'_>,
) -> (NbtCompound, Vec<Option<ItemSlot>>) {
    let data = convert::compound_to_nbt(&view.nbt);
    let items = view
        .items
        .iter()
        .map(|stack| stack.as_ref().and_then(|stack| convert::slot_of(host, stack)))
        .collect();
    (data, items)
}

/// Writes the pure shapes back into a view, only what changed
/// (production's rule), with the menu-data mirror.
fn write_view(
    host: &dyn mod_api::Host,
    view: &mut mod_api::ModBlockEntityView<'_>,
    data_before: &NbtCompound,
    items_before: &[Option<ItemSlot>],
    data: &NbtCompound,
    items: &[Option<ItemSlot>],
) {
    if data != data_before {
        view.nbt = convert::nbt_to_compound(data);
        if let Some(Nbt::IntArray(values)) = data.get("pluto:menu_data") {
            view.data = values.clone();
        }
    }
    if items != items_before {
        view.items = items
            .iter()
            .map(|slot| convert::native_stack(host, slot.clone()))
            .collect();
    }
}

/// The tank Part's `menu_button`: production's `menu_button_v2`
/// over the view (see the module doc for the switch reshape).
pub fn menu_button(host: &mut dyn mod_api::ServerHost, event: &mut mod_api::MenuButtonEvent<'_>) {
    let Some(block) = block_entity_api_v1::block_of(event.entity.id()) else { return };
    let host_ref: &dyn mod_api::Host = host;
    let (mut data, mut items) = view_state(host_ref, &event.entity);
    let data_before = data.clone();
    let items_before = items.clone();
    let mut carried: Option<ItemSlot> = event
        .carried
        .as_ref()
        .and_then(|stack| convert::slot_of(host_ref, stack));
    let carried_before = carried.clone();
    let mut switch: Option<[i32; 3]> = None;
    screen_handler_api_v1::press(
        &block,
        event.context.pos,
        event.context.id,
        &mut data,
        &mut items,
        &mut carried,
        &mut switch,
    );
    if switch.is_some() {
        // No core route for a menu switch at this pin (module doc).
        eprintln!("pluto_lib: a menu switch was requested and dropped: no core route");
    }
    write_view(host_ref, &mut event.entity, &data_before, &items_before, &data, &items);
    if carried != carried_before {
        *event.carried = convert::native_stack(host_ref, carried.filter(|slot| slot.count > 0));
    }
}

/// The tank Part's `menu_quick_move`: production's quick-move
/// dispatch over the view.
pub fn menu_quick_move(
    host: &mut dyn mod_api::ServerHost,
    event: &mut mod_api::MenuQuickMoveEvent<'_>,
) -> mod_api::Flow {
    let Some(block) = block_entity_api_v1::block_of(event.entity.id()) else {
        return mod_api::Flow::Continue;
    };
    let host_ref: &dyn mod_api::Host = host;
    let Some(mut stack) = convert::slot_of(host_ref, event.stack) else {
        return mod_api::Flow::Continue;
    };
    let (mut data, mut items) = view_state(host_ref, &event.entity);
    let data_before = data.clone();
    let items_before = items.clone();
    let handled = screen_handler_api_v1::quick_move(
        &block,
        event.pos,
        event.slot,
        event.container_slots,
        &mut stack,
        &mut data,
        &mut items,
    );
    if !handled {
        return mod_api::Flow::Continue;
    }
    match convert::native_stack(host_ref, Some(stack)) {
        Some(native) => *event.stack = native,
        None => {
            let _ = event.stack.set_count(0);
        }
    }
    write_view(host_ref, &mut event.entity, &data_before, &items_before, &data, &items);
    mod_api::Flow::Cancel
}

static LAST_SIGNAL: Mutex<Option<HashMap<(String, [i32; 3]), u8>>> = Mutex::new(None);

/// Finds the ticking block entity's level by probing the vanilla
/// dimensions (see the module doc).
fn tick_level(
    host: &dyn mod_api::Host,
    pos: [i32; 3],
    kind: &str,
) -> Option<(mod_api::LevelRef, String)> {
    for dimension in ["minecraft:overworld", "minecraft:the_nether", "minecraft:the_end"] {
        let Some(level) = host.level(dimension) else { continue };
        let matches = host
            .block_entity(level, pos)
            .and_then(|entity| entity.kind(host))
            .is_some_and(|key| key.id(host) == kind);
        if matches {
            return Some((level, dimension.to_owned()));
        }
    }
    None
}

/// The tank Part's `block_entity_tick`: production's signal +
/// tick dispatch over the view, under the combined scope of the
/// ticking dimension.
pub fn block_entity_tick(
    host: &mut dyn mod_api::ServerHost,
    event: &mut mod_api::BlockEntityTickEvent<'_>,
) {
    let Some(block) = block_entity_api_v1::block_of(event.entity.id()) else { return };
    let found = {
        let host_ref: &dyn mod_api::Host = host;
        tick_level(host_ref, event.pos, event.entity.id())
    };
    let Some((level, dimension)) = found else { return };
    // The signal reaching the block, for a type that hears it
    // change (production's change filter; first sight counts).
    let signal = if block_entity_api_v1::has_signal_hook(&block) {
        let host_ref: &dyn mod_api::Host = host;
        let strength = level
            .best_neighbor_signal(host_ref, event.pos)
            .unwrap_or(0)
            .clamp(0, 15) as u8;
        let key = (dimension.clone(), event.pos);
        match LAST_SIGNAL.lock() {
            Ok(mut last) => {
                let map = last.get_or_insert_with(HashMap::new);
                if map.get(&key) != Some(&strength) {
                    map.insert(key, strength);
                    Some(strength)
                } else {
                    None
                }
            }
            Err(_) => Some(strength),
        }
    } else {
        None
    };
    let host_ref: &dyn mod_api::Host = host;
    let (mut data, mut items) = view_state(host_ref, &event.entity);
    let data_before = data.clone();
    let items_before = items.clone();
    let id = event.entity.id().to_owned();
    let pos = event.pos;
    world::scoped_all(host, &dimension, || {
        if let Some(strength) = signal {
            block_entity_api_v1::signal(&id, pos, &mut data, &mut items, strength);
        }
        block_entity_api_v1::tick(&id, pos, &mut data, &mut items);
    });
    if data == data_before && items == items_before {
        *event.reply = mod_api::BlockEntityTickReply::Unchanged;
        return;
    }
    let host_ref: &dyn mod_api::Host = host;
    write_view(host_ref, &mut event.entity, &data_before, &items_before, &data, &items);
}

/// The tank Part's `screen`: production's layout conversion,
/// including the dynamic-slot placeholder and the hidden-slot
/// rule (see the production comment ported in the module doc's
/// family: a dynamic slot keeps an off-panel position, a hidden
/// slot keeps none).
pub fn screen(block: &str) -> Option<mod_api::Screen> {
    let layout = screen_handler_api_v1::layout(block)?;
    Some(mod_api::Screen { armor_x: 0.0, armor_y: 0.0, offhand_x: 0.0, offhand_y: 0.0,
        width: layout.width,
        height: layout.height,
        slots: layout
            .slots
            .iter()
            .zip(&layout.dynamic)
            .map(|(slot, dynamic)| match slot {
                Some(position) => Some(mod_api::ScreenSlot { position: *position, no_item_icon: None }),
                None if *dynamic => Some(mod_api::ScreenSlot { position: [-10000.0, -10000.0], no_item_icon: None }),
                None => None,
            })
            .collect(),
        inventory_y: layout.inventory_y,
        inventory_x: layout.inventory_x,
        own_labels: layout.own_labels,
        own_background: layout.own_background,
        recipe_book: None,
        recipe_book_toggle: None,
    })
}

/// The tank Part's `screen_click`: the pure click, direct
/// (production's shape).
pub fn screen_click(block: &str, at: [f32; 2], right: bool, data: &[i32]) -> Option<i32> {
    screen_handler_api_v1::click(block, at, right, data)
}

/// The tank Part's `screen_tooltip`: the pure tooltip, direct.
pub fn screen_tooltip(block: &str, at: [f32; 2], data: &[i32], lines: &mut Vec<String>) {
    screen_handler_api_v1::tooltip(block, at, data, lines);
}

/// The pure `ScreenCanvas` over the event's `DrawContext`.
struct HostCanvas<'a> {
    host: &'a dyn mod_api::Host,
    draw: &'a mut dyn mod_api::DrawContext,
}

impl ScreenCanvas for HostCanvas<'_> {
    fn fill(&mut self, rect: [f32; 4], argb: u32) {
        self.draw.fill(rect, argb);
    }

    fn sprite(&mut self, name: &str, src: [f32; 4], dst: [f32; 4]) -> bool {
        self.draw.sprite(name, src, dst, None)
    }

    fn sprite_tinted(
        &mut self,
        name: &str,
        src: [f32; 4],
        _sheet: [f32; 2],
        dst: [f32; 4],
        argb: u32,
    ) -> bool {
        self.draw.sprite(name, src, dst, Some(argb))
    }

    fn item(&mut self, stack: &ItemSlot, at: [f32; 2], size: f32) -> bool {
        let Some(native) = convert::native_stack(self.host, Some(stack.clone())) else {
            return false;
        };
        self.draw.item_stack(&native, at, size)
    }

    fn text(&mut self, text: &str, at: [f32; 2], rgb: u32, shadow: bool) {
        let argb = if rgb >> 24 == 0 { rgb | 0xFF00_0000 } else { rgb };
        self.draw.text(text, at, argb, shadow);
    }

    fn text_width(&self, text: &str) -> f32 {
        self.draw.text_width(text)
    }
}

/// The tank Part's `screen_draw`: the pure draw over the canvas
/// adapter (mouse at [0, 0] — see the module doc).
pub fn screen_draw(host: &dyn mod_api::ClientHost, event: &mut mod_api::ScreenDrawEvent<'_>) {
    let mut canvas = HostCanvas { host, draw: &mut *event.draw };
    screen_handler_api_v1::draw(event.block, event.origin, event.data, [0.0, 0.0], &mut canvas);
}

/// The menu Part's `menu_slot_rules`: production's dispatch —
/// the menu type names its block, the block's rule answers.
pub fn menu_slot_rules(host: &dyn mod_api::Host, event: &mut mod_api::MenuSlotRulesEvent<'_>) {
    let Some(block) = block_entity_api_v1::block_of_menu(event.menu) else { return };
    let item = crate::behavior::keys::item_id(host, event.stack.item());
    screen_handler_api_v1::slot_rules(
        &block,
        event.slot,
        &item,
        event.stack.count(),
        &mut event.may_place,
        &mut event.max_stack,
    );
}
