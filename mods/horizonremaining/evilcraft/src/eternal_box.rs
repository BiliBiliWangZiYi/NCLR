//! The Box of Eternal Closure (`BlockBoxOfEternalClosure`,
//! `BlockEntityBoxOfEternalClosure`).
//!
//! Upstream's box is a chest-shaped block that holds one captured Vengeance
//! Spirit. While it is empty and open it looks every ten ticks for the nearest
//! frozen, non-swarm spirit within ten blocks, draws it toward the block, and
//! captures it when the spirit's bounding box (grown by half a block) reaches the
//! box. The captured spirit's data rides the block entity, and the item carries
//! it when the box is broken (`copy_box_of_eternal_closure_data`); placing the
//! item puts it back.
//!
//! This port carries the box as a `smithing_table`-templated full cube (the
//! chest shape and the BER are recorded gaps), the spirit as the living content
//! type of [`crate::spirit`], and the capture as the box's own tick. The spirit
//! is frozen by the harness (`/evilcraft spirit spawn ... <frozen>`), because
//! the Vengeance Focus's beam is a thrown projectile the pin does not back.

use mod_api::{
    self, BlockDropsEvent, BlockEntityEvent, BlockEntityPart, BlockEntitySubmitEvent,
    BlockEntityTickEvent, BlockEntityTicksEvent, BlockEntityUpdateTagEvent, BlockPart, BlockState,
    ClientHost, CommandInvocation, CommandSource, Compound, Flow, Holder, Host, HostBlockStates,
    ItemKey, ItemPart, LevelHost, LevelSide, OnBlockPlacedByEvent, Registrar, ServerHost,
    StateForPlacementEvent, Tag,
};

use crate::runtime::{SPIRIT_SEARCH_RADIUS, box_absorbs, box_takes, pull_step};
use crate::spirit::SPIRIT_DATA;

/// The block entity type: a bare name, so the mod's namespace qualifies it.
pub const BOX_ENTITY: &str = "box_of_eternal_closure";
/// The block the type belongs to, as the declaration builder takes it.
pub const BOX_BLOCK: &str = "box_of_eternal_closure";
/// The block's and the item's full id.
pub const BOX_ID: &str = "evilcraft:box_of_eternal_closure";
/// `minecraft:custom_data`, where the box item carries its spirit.
const CUSTOM_DATA: &str = "minecraft:custom_data";
/// The key the captured spirit's inner entity id sits under (the same key
/// [`crate::spirit_furnace`] and [`crate::reanimator`] read).
const SPIRIT_KEY: &str = "spirit";
/// The saved lid angle in degrees, 0 closed to 65 open (upstream's `lidAngle`).
const LID_ANGLE: &str = "lidAngle";
/// The saved end the lid moves to: 1 open, 0 closed (upstream's in-memory `State`).
const LID_OPEN: &str = "lidOpen";
/// The box's texture, the sprite the lid's faces read.
const BOX_TEXTURE: &str = "evilcraft:block/box_of_eternal_closure";
/// The end-portal sprite behind the lid (`textures/entity/end_portal/end_portal.png`).
const END_PORTAL: &str = "entity/end_portal/end_portal";

/// The box item, resolved once at registration: `block_drops` runs with a read-only
/// level host, which cannot name an item.
static BOX_ITEM: std::sync::OnceLock<ItemKey> = std::sync::OnceLock::new();

// ---------------------------------------------------------------------------
// The declarations
// ---------------------------------------------------------------------------

/// Register the box's block entity type and Part, and the item half that puts a
/// carried spirit back on placement.
pub fn register(r: &mut dyn Registrar) {
    let kind = r.block_entity_type(BOX_ENTITY).blocks(&[BOX_BLOCK]).build();
    r.block_entity_part(&kind, Box)
        .expect("evilcraft declares the box of eternal closure's own block entity type");
    let item = r.item_key(BOX_ID);
    let _ = BOX_ITEM.set(item);
    r.item_part(item, BoxItem);
}

// ---------------------------------------------------------------------------
// The box's saved spirit
// ---------------------------------------------------------------------------

/// A saved string field.
fn read_string(nbt: &Compound, key: &str) -> Option<String> {
    match crate::blood::field(nbt, key) {
        Some(Tag::String(value)) => Some(value.to_string_lossy()),
        _ => None,
    }
}

/// A saved float field, or `None` when it is absent or another tag.
fn read_float(nbt: &Compound, key: &str) -> Option<f32> {
    match crate::blood::field(nbt, key) {
        Some(Tag::Float(bits)) => Some(f32::from_bits(*bits)),
        _ => None,
    }
}

/// Write a float (the tag keeps its IEEE bits, as the game's NBT does).
fn write_float(nbt: &mut Compound, key: &str, value: f32) {
    nbt.insert(key.into(), Tag::Float(value.to_bits()));
}

/// The lid's end and angle as the box has them: the saved pair, or the state a box of this
/// content starts with (upstream's `read` re-derives both from the spirit).
fn lid_of(nbt: &Compound) -> (bool, f32) {
    match (
        crate::blood::read_int(nbt, LID_OPEN),
        read_float(nbt, LID_ANGLE),
    ) {
        (Some(open), Some(angle)) => (open != 0, angle),
        _ => crate::runtime::box_lid_initial(read_string(nbt, SPIRIT_KEY).is_some()),
    }
}

/// The spirit a box stack carries, or `None` for an empty box.
pub(crate) fn stack_spirit(host: &dyn Host, stack: &mod_api::ItemStack) -> Option<String> {
    if stack.item().id(host) != BOX_ID {
        return None;
    }
    let data = stack.get(&crate::spirit_furnace::CustomData)?;
    read_string(&data, SPIRIT_KEY)
}

/// The yaw a direction corresponds to, as `Direction.toYRot` gives it (south 0, west 90,
/// north 180, east 270); up and down read as north, matching the engine's
/// `DirectionalPlaceContext.getHorizontalDirection`.
fn direction_yaw(direction: mod_api::Direction) -> f32 {
    match direction {
        mod_api::Direction::South => 0.0,
        mod_api::Direction::West => 90.0,
        mod_api::Direction::East => 270.0,
        mod_api::Direction::North | mod_api::Direction::Up | mod_api::Direction::Down => 180.0,
    }
}

// ---------------------------------------------------------------------------
// The Part
// ---------------------------------------------------------------------------

/// The box's block entity: its capture tick.
pub struct Box;

#[mod_api::horizon_part]
impl BlockPart for Box {
    /// `BlockBoxOfEternalClosure.getStateForPlacement`: the facing follows the placer's
    /// look, so the chest's front turns with the player.
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        if level.state_block(event.state) != Some(BOX_ID) {
            return None;
        }
        let facing = crate::runtime::horizontal_facing(event.context.yaw);
        let placed = level.state_with_property(event.state, "facing", facing)?;
        Some(Some(placed))
    }

    /// `BlockBoxOfEternalClosure.useWithoutItem`: an empty-hand click opens a closed box -
    /// the lid then eases open and lets a captured spirit out.
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::UseWithoutItemEvent<'_>,
    ) -> Option<mod_api::InteractionResult> {
        let click = *event.click;
        if click.hand != mod_api::Hand::Main {
            return None;
        }
        let player = host.player(click.player)?;
        let level = player.level(&*host)?;
        let ours = level
            .block(&*host, click.pos)
            .is_some_and(|key| key.id(&*host) == BOX_ID);
        if !ours {
            return None;
        }
        let entity = host.block_entity(level, click.pos)?;
        let data = entity.data(&*host)?;
        let (open, angle) = lid_of(&data);
        let state = crate::runtime::box_lid_state(open, angle);
        if !crate::runtime::box_lid_opens_on_click(state) {
            return None;
        }
        let mut patch = Compound::new();
        crate::blood::write_int(&mut patch, LID_OPEN, 1);
        entity.merge_data(host, patch).ok()?;
        host.block_entity_sync(click.pos);
        Some(mod_api::InteractionResult::Success)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for Box {
    fn block_entity(
        &self,
        _level: LevelSide,
        _event: &mut BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        None
    }

    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    /// One server tick of the box: the lid eases between closed (a box holding a spirit) and
    /// open (an empty one), and a lid that finishes opening lets the spirit out (upstream's
    /// `TickerServer`: `updateLidAngle`, `onBoxOpened` -> `releaseSpirit`). With no spirit
    /// inside it takes the nearest frozen spirit in reach, draws it one step closer, and
    /// captures it once it reaches the block (`findsOrHasTargetEntity` then `pullEntity`).
    /// The search runs every tick where upstream runs it one tick in ten
    /// (`efficientTick`): a cost, not a rule (recorded in `notes.md`).
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let pos = event.pos;
        let entity = &mut *event.entity;
        let has_spirit = read_string(&entity.nbt, SPIRIT_KEY).is_some();
        let (open, angle) = lid_of(&entity.nbt);
        let state = crate::runtime::box_lid_state(open, angle);
        let (state, angle) = crate::runtime::box_lid_tick(state, angle);
        let target = if open { 1 } else { 0 };
        let mut changed = false;
        if crate::blood::read_int(&entity.nbt, LID_OPEN) != Some(target) {
            crate::blood::write_int(&mut entity.nbt, LID_OPEN, target);
            changed = true;
        }
        if read_float(&entity.nbt, LID_ANGLE) != Some(angle) {
            write_float(&mut entity.nbt, LID_ANGLE, angle);
            changed = true;
        }
        // The tick's entity is out of the world; the level that holds the box is found by
        // its block, as the Spirit Furnace's cube does.
        let mut holding = None;
        for level in host.levels().list_levels() {
            if level
                .block(&*host, pos)
                .is_some_and(|key| key.id(&*host) == BOX_ID)
            {
                holding = Some(level);
                break;
            }
        }
        if let Some(level) = holding {
            if has_spirit {
                // A lid that finished opening lets the spirit out (upstream's `onBoxOpened`
                // -> `releaseSpirit`); the box stays open.
                let finished = state == crate::runtime::BoxLid::Open;
                if finished {
                    let inner = read_string(&entity.nbt, SPIRIT_KEY).unwrap_or_default();
                    let center = [
                        f64::from(pos[0]) + 0.5,
                        f64::from(pos[1]) + 0.5,
                        f64::from(pos[2]) + 0.5,
                    ];
                    let spawned = crate::spirit::spawn(&mut *host, level, center, &inner, 0);
                    if spawned.is_some() {
                        let nbt = &mut entity.nbt;
                        nbt.retain(|key, _| key.to_string_lossy() != SPIRIT_KEY);
                        changed = true;
                    }
                }
            } else if let Some((target, _)) = nearest_target(&mut *host, level, pos) {
                let captured = pull_target(&mut *host, target, pos);
                if let Some(inner) = captured {
                    entity
                        .nbt
                        .insert(SPIRIT_KEY.into(), Tag::String(inner.as_str().into()));
                    // A filled box closes (upstream's `captureSpirit` -> `close()`).
                    crate::blood::write_int(&mut entity.nbt, LID_OPEN, 0);
                    changed = true;
                }
            }
        }
        if changed {
            // The client's copy of the box draws the lid and the captured spirit; a tick's
            // own write is no block change, so its tag is sent now.
            host.block_entity_sync(pos);
        }
        *event.reply = if changed {
            mod_api::BlockEntityTickReply::Changed
        } else {
            mod_api::BlockEntityTickReply::Unchanged
        };
    }

    /// What the client gets of this box (`BlockEntity.getUpdateTag`): the captured
    /// spirit and the lid, the data its renderer draws.
    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let (open, angle) = lid_of(&event.entity.nbt);
        let mut tag = Compound::new();
        if let Some(spirit) = read_string(&event.entity.nbt, SPIRIT_KEY) {
            tag.insert(SPIRIT_KEY.into(), Tag::String(spirit.as_str().into()));
        }
        crate::blood::write_int(&mut tag, LID_OPEN, if open { 1 } else { 0 });
        write_float(&mut tag, LID_ANGLE, angle);
        Some(tag)
    }

    /// What the box's renderer draws: the lid turned by its angle about its hinge, the
    /// inner end-portal face while the lid is off its closed angle (upstream's
    /// `RenderBlockEntityBoxOfEternalClosure`), and the contained spirit's own model above
    /// it (this port's display - upstream draws a beam to the *target* spirit instead,
    /// recorded in `notes.md`).
    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let states = host.block_states();
        let facing = event
            .state
            .property(&states, "facing")
            .ok()
            .flatten()
            .unwrap_or("north");
        let (_, angle) = lid_of(&event.entity.nbt);
        // The lid and the portal turn with the blockstate's own y, so they line up with
        // the box the block renderer draws.
        event.draw.push();
        event.draw.rotate_about(
            [0.0, 1.0, 0.0],
            crate::runtime::box_lid_rotation(facing),
            [0.5, 0.5, 0.5],
        );
        // The end-portal face at the jar's 0.75 height, drawn only while the lid is open.
        if crate::runtime::box_lid_fraction(angle) > 0.0 {
            let _ = event.draw.quad(
                END_PORTAL,
                [
                    [0.0, 0.75, 0.0],
                    [0.0, 0.75, 1.0],
                    [1.0, 0.75, 1.0],
                    [1.0, 0.75, 0.0],
                ],
                [0.0, 0.0, 16.0, 16.0],
                0xFFFFFF,
            );
        }
        event
            .draw
            .rotate_about([0.0, 0.0, 1.0], -angle, [0.75, 0.375, 0.0]);
        draw_lid(event.draw);
        event.draw.pop();

        let Some(inner) = read_string(&event.entity.nbt, SPIRIT_KEY) else {
            return;
        };
        let Some(display) = crate::runtime::box_display(&inner) else {
            return;
        };
        let Some(model) = host.bake_layer(display.layer) else {
            return;
        };
        event.draw.push();
        // The top of the chest shape, then the mob's model frame (its feet at the
        // origin, +y down, its front towards -z) as `render_living_pre` takes it.
        event.draw.translate([0.5, 0.4375, 0.5]);
        event.draw.rotate_about(
            [0.0, 1.0, 0.0],
            crate::runtime::display_rotation(facing),
            [0.0, 0.0, 0.0],
        );
        event.draw.scale([0.5, -0.5, -0.5]);
        event.draw.translate([0.0, -1.501, 0.0]);
        let _ = event.draw.model_part(&model, display.sprite, 0xFFFFFF);
        event.draw.pop();
    }
}

/// One face of the box's texture with its own UV rectangle, for [`draw_lid`]'s cubes.
fn face(sprite: &str, uv: [f32; 4]) -> Option<mod_api::CubeFace<'_>> {
    Some(mod_api::CubeFace::new(sprite).with_uv(uv))
}

/// The lid's two elements under the lid's pose, from the jar's `box_lid.json`: the top plate
/// and its button, each face's UV rectangle in the game's Direction order (down, up, north,
/// south, west, east).
fn draw_lid(draw: &mut dyn mod_api::BlockEntityDrawContext) {
    let _ = draw.cube(
        [0.0, 6.0, 4.0],
        [16.0, 7.0, 12.0],
        [
            face(BOX_TEXTURE, [0.0, 2.0, 16.0, 10.0]),
            face(BOX_TEXTURE, [0.0, 2.0, 16.0, 10.0]),
            face(BOX_TEXTURE, [0.0, 2.0, 16.0, 3.0]),
            face(BOX_TEXTURE, [0.0, 2.0, 16.0, 3.0]),
            face(BOX_TEXTURE, [0.0, 2.0, 8.0, 3.0]),
            face(BOX_TEXTURE, [0.0, 2.0, 8.0, 3.0]),
        ],
        0xFFFFFF,
    );
    let _ = draw.cube(
        [7.0, 5.0, 12.0],
        [9.0, 7.0, 13.0],
        [
            face(BOX_TEXTURE, [4.0, 0.0, 6.0, 1.0]),
            face(BOX_TEXTURE, [1.0, 0.0, 3.0, 1.0]),
            face(BOX_TEXTURE, [1.0, 0.0, 3.0, 2.0]),
            face(BOX_TEXTURE, [1.0, 0.0, 3.0, 2.0]),
            face(BOX_TEXTURE, [3.0, 0.0, 4.0, 2.0]),
            face(BOX_TEXTURE, [0.0, 0.0, 1.0, 2.0]),
        ],
        0xFFFFFF,
    );
}

/// The inner entity a spirit carries, when it has one: what the box stores.
fn captured_inner(host: &mut dyn ServerHost, spirit: mod_api::EntityRef) -> Option<String> {
    match SPIRIT_DATA.get_existing(host, Holder::Entity(spirit.id())) {
        Ok(Some(data)) if !data.inner.is_empty() => Some(data.inner),
        _ => None,
    }
}

/// One tick of the pull on a target: capture it when the box's shape meets it (answering the
/// captured inner id, the target discarded), else draw it one step toward the block.
fn pull_target(
    host: &mut dyn ServerHost,
    target: mod_api::EntityRef,
    pos: [i32; 3],
) -> Option<String> {
    let bounding_box = target.bounding_box(&*host)?;
    if box_absorbs(bounding_box, pos) {
        let inner = captured_inner(&mut *host, target)?;
        let _ = target.discard(host);
        return Some(inner);
    }
    let at = target.position(&*host)?;
    let center = [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 0.5,
        f64::from(pos[2]) + 0.5,
    ];
    let _ = target.teleport_to(host, pull_step(at, center), None);
    None
}

/// `BlockEntityBoxOfEternalClosure.findNextEntity`: the nearest frozen,
/// non-swarm Vengeance Spirit within [`SPIRIT_SEARCH_RADIUS`] of `pos`, with its
/// squared distance.
fn nearest_target(
    host: &mut dyn ServerHost,
    level: mod_api::LevelRef,
    pos: [i32; 3],
) -> Option<(mod_api::EntityRef, f64)> {
    let reach = f64::from(SPIRIT_SEARCH_RADIUS);
    let center = [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 0.5,
        f64::from(pos[2]) + 0.5,
    ];
    // The whole entity list, filtered here: `entities_in` (Level.getEntities) is
    // measured not to return a content-template mob at this pin (run 50662636847:
    // a spirit at [231.5, 101, -15.5] inside the query box came back as 0 entities),
    // while `all_entities` walks the same level lists the mob's own position read
    // resolves from.
    let entities = level.all_entities(&*host)?;
    let mut best: Option<(mod_api::EntityRef, f64)> = None;
    for entity in entities {
        let Some(at) = entity.position(&*host) else {
            continue;
        };
        if !crate::runtime::within_reach(at, center, reach) {
            continue;
        }
        let Ok(Some(data)) = SPIRIT_DATA.get_existing(&mut *host, Holder::Entity(entity.id()))
        else {
            continue;
        };
        if !box_takes(data.frozen, false) {
            continue;
        }
        let distance =
            (at[0] - center[0]).powi(2) + (at[1] - center[1]).powi(2) + (at[2] - center[2]).powi(2);
        if best.is_none_or(|(_, closest)| distance < closest) {
            best = Some((entity, distance));
        }
    }
    best
}

// ---------------------------------------------------------------------------
// The item half
// ---------------------------------------------------------------------------

/// The box item: a placed box takes the spirit its item carried.
pub struct BoxItem;

#[mod_api::horizon_part]
impl ItemPart for BoxItem {
    /// `BlockItemExtension.onBlockPlacedBy`: the item's `minecraft:custom_data`
    /// spirit is merged into the new block entity, so the box placed back still
    /// holds it (upstream's `itemStackDataToTile`).
    fn on_block_placed_by(&self, host: &mut dyn ServerHost, event: &mut OnBlockPlacedByEvent<'_>) {
        let Some(spirit) = stack_spirit(&*host, event.stack) else {
            return;
        };
        let Some(player) = event.placer else {
            return;
        };
        let Some(level) = player.level(&*host) else {
            return;
        };
        let ours = level
            .block(&*host, event.pos)
            .is_some_and(|key| key.id(&*host) == BOX_ID);
        if !ours {
            return;
        }
        let Some(entity) = host.block_entity(level, event.pos) else {
            return;
        };
        let mut patch = Compound::new();
        patch.insert(SPIRIT_KEY.into(), Tag::String(spirit.as_str().into()));
        let _ = entity.merge_data(host, patch);
    }
}

/// `block_drops`: a broken box's own item carries the spirit it held
/// (upstream's `evilcraft:copy_box_of_eternal_closure_data` loot function).
pub fn on_drops(level: &dyn LevelHost, event: &mut BlockDropsEvent<'_>) -> Flow {
    if level.state_block(event.state) != Some(BOX_ID) {
        return Flow::Continue;
    }
    let Some(entity) = event.block_entity else {
        return Flow::Continue;
    };
    let Some(saved) = level.block_entity_data(entity) else {
        return Flow::Continue;
    };
    let Some(spirit) = read_string(&saved, SPIRIT_KEY) else {
        return Flow::Continue;
    };
    let Some(item) = BOX_ITEM.get().copied() else {
        return Flow::Continue;
    };
    let mut data = Compound::new();
    data.insert(SPIRIT_KEY.into(), Tag::String(spirit.as_str().into()));
    let mut patch = Compound::new();
    patch.insert(CUSTOM_DATA.into(), Tag::Compound(data));
    for drop in event.drops.iter_mut() {
        if drop.stack.item() == item {
            let _ = drop.stack.apply_components(&patch);
        }
    }
    Flow::Continue
}

// ---------------------------------------------------------------------------
// The harness command
// ---------------------------------------------------------------------------

/// `/evilcraft box <pos>`: the box's spirit and the nearest spirit it would take
/// (upstream has no command).
pub fn readout(host: &mut dyn ServerHost, source: &CommandSource, invocation: &CommandInvocation) {
    if !crate::blood::may_read(source.permission()) {
        crate::blood::say(
            host,
            format!(
                "evilcraft box needs an operator (permission level {})",
                crate::blood::OPERATOR_LEVEL
            ),
        );
        return;
    }
    let Some(pos) = crate::blood::block_pos(invocation) else {
        crate::blood::say(host, "usage: /evilcraft box <x> <y> <z>".to_owned());
        return;
    };
    let Some(entity) =
        crate::blood::our_entity(host, source, pos, BOX_ID, "Box of Eternal Closure")
    else {
        return;
    };
    let Some(data) = entity.data(&*host) else {
        crate::blood::say(host, format!("{pos:?} is not a Box of Eternal Closure."));
        return;
    };
    let spirit = read_string(&data, SPIRIT_KEY).unwrap_or_else(|| "none".to_owned());
    let level = entity.level(&*host);
    // A filled box is closed: it searches nothing (upstream's `!hasSpirit()`).
    let target = if spirit == "none" {
        level
            .and_then(|level| nearest_target(&mut *host, level, pos))
            .map_or_else(
                || "none".to_owned(),
                |(target, distance)| format!("{} at {:.2}", target.id(), distance.sqrt()),
            )
    } else {
        "none".to_owned()
    };
    let time = level.and_then(|level| level.game_time(&*host)).unwrap_or(0);
    // The spirit model the BER submits for a client that holds this box: the inner
    // entity's when the game has a model for it, none otherwise (the same rule the
    // renderer runs, `runtime::box_display`).
    let drawn = if spirit == "none" {
        "none"
    } else {
        crate::runtime::short_id(&spirit)
    };
    let count = crate::runtime::box_draw_count(&spirit);
    let (_, angle) = lid_of(&data);
    crate::blood::say(
        host,
        format!(
            "Box of Eternal Closure {pos:?}: spirit {spirit}, target {target}, t={time}, \
             draw {drawn} {count}, lid {}",
            crate::runtime::box_lid_text(angle)
        ),
    );
}
