//! Thin helpers bridging pure `rules` and Horizon host traits.

use crate::rules::{
    self, BlockSpec, Dir, StateSchema, StorageSound, FURNITURE_HARDNESS,
    FURNITURE_RESISTANCE, STORAGE_SLOTS,
};
use mod_api::*;
use std::collections::BTreeMap;

/// Tag placed on invisible marker seat entities so `entity_mount` can clean them up on dismount.
pub const SEAT_TAG: &str = "mcwfurnitures_seat";

/// Menu ID for the 27-slot furniture storage GUI (`data/mcwfurnitures/horizon/menu/storage.json`).
pub const STORAGE_MENU_ID: &str = "mcwfurnitures:storage";

/// Send a plain chat message to a player.
pub fn tell(host: &mut dyn ServerHost, player: u128, text: impl Into<String>) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, Text::literal(text.into()));
    }
}

/// Build a `mod_api::Block` declaration for one furniture block spec.
pub fn build_block_decl(spec: &BlockSpec) -> Block {
    let mut props = BlockProperties::default();
    props.hardness = Some(FURNITURE_HARDNESS);
    props.explosion_resistance = Some(FURNITURE_RESISTANCE);
    props.sounds = Some(spec.sounds.to_string());
    props.occludes = Some(false);

    let mut state_properties = BTreeMap::new();
    let mut default_state = BTreeMap::new();

    let facing_4 = || BlockStateProperty::Enum {
        values: vec!["north".into(), "east".into(), "south".into(), "west".into()],
    };
    let facing_2 = || BlockStateProperty::Enum {
        values: vec!["east".into(), "north".into()],
    };
    let hinge = || BlockStateProperty::Enum {
        values: vec!["left".into(), "right".into()],
    };
    let tall_conn = || BlockStateProperty::Enum {
        values: vec!["base".into(), "bottom".into(), "middle".into(), "top".into()],
    };
    let wide_conn = || BlockStateProperty::Enum {
        values: vec!["left".into(), "middle".into(), "right".into(), "single".into()],
    };
    let coffee_conn = || BlockStateProperty::Enum {
        values: vec!["center".into(), "with_leg".into()],
    };
    let couch_shape = || BlockStateProperty::Enum {
        values: vec![
            "left".into(),
            "left_corner".into(),
            "middle".into(),
            "right".into(),
            "right_corner".into(),
            "single".into(),
        ],
    };

    match spec.kind.schema {
        StateSchema::None => {}
        StateSchema::Facing => {
            state_properties.insert("facing".into(), facing_4());
            default_state.insert("facing".into(), "north".into());
        }
        StateSchema::FacingHinge => {
            state_properties.insert("facing".into(), facing_4());
            state_properties.insert("hinge".into(), hinge());
            default_state.insert("facing".into(), "north".into());
            default_state.insert("hinge".into(), "left".into());
        }
        StateSchema::FacingWater => {
            state_properties.insert("facing".into(), facing_4());
            state_properties.insert("water".into(), BlockStateProperty::Boolean);
            default_state.insert("facing".into(), "north".into());
            default_state.insert("water".into(), "false".into());
        }
        StateSchema::Tall => {
            state_properties.insert("facing".into(), facing_4());
            state_properties.insert("connection".into(), tall_conn());
            default_state.insert("facing".into(), "north".into());
            default_state.insert("connection".into(), "base".into());
        }
        StateSchema::TallHinge => {
            state_properties.insert("facing".into(), facing_4());
            state_properties.insert("connection".into(), tall_conn());
            state_properties.insert("hinge".into(), hinge());
            default_state.insert("facing".into(), "north".into());
            default_state.insert("connection".into(), "base".into());
            default_state.insert("hinge".into(), "left".into());
        }
        StateSchema::Wide => {
            state_properties.insert("facing".into(), facing_4());
            state_properties.insert("connection".into(), wide_conn());
            default_state.insert("facing".into(), "north".into());
            default_state.insert("connection".into(), "single".into());
        }
        StateSchema::Desk => {
            state_properties.insert("facing".into(), facing_2());
            state_properties.insert("connection".into(), wide_conn());
            default_state.insert("facing".into(), "north".into());
            default_state.insert("connection".into(), "single".into());
        }
        StateSchema::CoffeeTable => {
            state_properties.insert("connection".into(), coffee_conn());
            default_state.insert("connection".into(), "with_leg".into());
        }
        StateSchema::Table4 => {
            for side in ["north", "east", "south", "west"] {
                state_properties.insert(side.into(), BlockStateProperty::Boolean);
                default_state.insert(side.into(), "false".into());
            }
        }
        StateSchema::Couch => {
            state_properties.insert("facing".into(), facing_4());
            state_properties.insert("shape".into(), couch_shape());
            default_state.insert("facing".into(), "north".into());
            default_state.insert("shape".into(), "single".into());
        }
    }

    let mut block = Block::new(spec.id.clone(), spec.template.clone());
    block.properties = props;
    block.state_properties = state_properties;
    block.default_state = default_state;
    block.item = true;
    block
}

/// Shared 27-slot container descriptor for all storage furniture blocks.
pub fn storage_container() -> ModContainer {
    let all: Vec<usize> = (0..STORAGE_SLOTS).collect();
    ModContainer { facing: None,
        slots: STORAGE_SLOTS,
        faces: [
            all.clone(),
            all.clone(),
            all.clone(),
            all.clone(),
            all.clone(),
            all.clone(),
        ],
        inputs: all.clone(),
        outputs: all,
        menu: Some(STORAGE_MENU_ID.to_string()),
    }
}

/// Build the 3x9 vanilla-styled storage screen layout.
pub fn storage_screen() -> Screen {
    let slots = (0..STORAGE_SLOTS).map(|i| Some(mod_api::ScreenSlot { position: rules::storage_slot_pos(i), no_item_icon: None })).collect();
    Screen {
        width: 176.0,
        height: 168.0,
        slots,
        inventory_x: 8.0,
        inventory_y: 86.0,
        own_labels: false,
        own_background: false,
        recipe_book: None,
        recipe_book_toggle: None,
        ..Default::default()
    }
}

/// Read the block id (`ns:name`) for a `BlockState`.
fn state_block_id<'a>(level: &'a dyn LevelHost, state: BlockState) -> Option<&'a str> {
    level.state_block(state)
}

/// Check if the neighbor at `pos` is the exact same block (and optionally matching `facing`).
fn neighbor_matches(
    level: &dyn LevelHost,
    my_block_id: &str,
    pos: [i32; 3],
    require_facing: Option<Dir>,
) -> bool {
    let Some(n_state) = level.block_state(pos) else {
        return false;
    };
    if state_block_id(level, n_state) != Some(my_block_id) {
        return false;
    }
    if let Some(dir) = require_facing {
        return level.state_property(n_state, "facing") == Some(dir.as_str());
    }
    true
}

/// Apply a property change, returning the updated state or keeping the old one on failure.
fn with_prop(level: &dyn LevelHost, state: BlockState, key: &str, val: &str) -> BlockState {
    level.state_with_property(state, key, val).unwrap_or(state)
}

/// Compute the initial placement state for any Macaw's Furniture block.
pub fn compute_placement_state(
    level: &dyn LevelHost,
    state: BlockState,
    ctx: &PlacementContext,
) -> Option<BlockState> {
    let block_id = state_block_id(level, state)?.to_string();
    let kind = rules::kind_for_block_id(&block_id)?;
    let player_dir = Dir::from_yaw(ctx.yaw);
    let pos = [ctx.pos.x, ctx.pos.y, ctx.pos.z];

    let mut out = state;
    let placed_facing = rules::placement_facing(kind.facing_rule, player_dir);
    if let Some(dir) = placed_facing {
        out = with_prop(level, out, "facing", dir.as_str());
    }

    match kind.schema {
        StateSchema::TallHinge | StateSchema::FacingHinge => {
            let local_x = ctx.hit[0] - f64::from(pos[0]);
            let local_z = ctx.hit[2] - f64::from(pos[2]);
            out = with_prop(level, out, "hinge", rules::hinge_side(player_dir, local_x, local_z));
        }
        _ => {}
    }

    out = recompute_connections(level, &block_id, kind.schema, pos, out, placed_facing);
    Some(out)
}

/// Recompute neighbor-dependent connection/shape properties for `state` at `pos`.
pub fn recompute_connections(
    level: &dyn LevelHost,
    block_id: &str,
    schema: StateSchema,
    pos: [i32; 3],
    mut state: BlockState,
    known_facing: Option<Dir>,
) -> BlockState {
    let [x, y, z] = pos;
    let facing = known_facing.or_else(|| {
        level
            .state_property(state, "facing")
            .and_then(Dir::from_name)
    });

    match schema {
        StateSchema::Tall | StateSchema::TallHinge => {
            let dir = facing.unwrap_or(Dir::North);
            let above = neighbor_matches(level, block_id, [x, y + 1, z], Some(dir));
            let below = neighbor_matches(level, block_id, [x, y - 1, z], Some(dir));
            state = with_prop(level, state, "connection", rules::tall_connection(above, below));
        }
        StateSchema::Wide => {
            let dir = facing.unwrap_or(Dir::North);
            let n = neighbor_matches(level, block_id, [x, y, z - 1], Some(dir));
            let e = neighbor_matches(level, block_id, [x + 1, y, z], Some(dir));
            let s = neighbor_matches(level, block_id, [x, y, z + 1], Some(dir));
            let w = neighbor_matches(level, block_id, [x - 1, y, z], Some(dir));
            state = with_prop(level, state, "connection", rules::wide_connection(dir, n, e, s, w));
        }
        StateSchema::Desk => {
            let dir = facing.unwrap_or(Dir::North);
            let n = neighbor_matches(level, block_id, [x, y, z - 1], Some(dir));
            let e = neighbor_matches(level, block_id, [x + 1, y, z], Some(dir));
            let s = neighbor_matches(level, block_id, [x, y, z + 1], Some(dir));
            let w = neighbor_matches(level, block_id, [x - 1, y, z], Some(dir));
            state = with_prop(level, state, "connection", rules::desk_connection(dir, n, e, s, w));
        }
        StateSchema::CoffeeTable => {
            let n = neighbor_matches(level, block_id, [x, y, z - 1], None);
            let e = neighbor_matches(level, block_id, [x + 1, y, z], None);
            let s = neighbor_matches(level, block_id, [x, y, z + 1], None);
            let w = neighbor_matches(level, block_id, [x - 1, y, z], None);
            state = with_prop(level, state, "connection", rules::coffee_table_connection(n, e, s, w));
        }
        StateSchema::Table4 => {
            let n = neighbor_matches(level, block_id, [x, y, z - 1], None);
            let e = neighbor_matches(level, block_id, [x + 1, y, z], None);
            let s = neighbor_matches(level, block_id, [x, y, z + 1], None);
            let w = neighbor_matches(level, block_id, [x - 1, y, z], None);
            state = with_prop(level, state, "north", if n { "true" } else { "false" });
            state = with_prop(level, state, "east", if e { "true" } else { "false" });
            state = with_prop(level, state, "south", if s { "true" } else { "false" });
            state = with_prop(level, state, "west", if w { "true" } else { "false" });
        }
        StateSchema::Couch => {
            let dir = facing.unwrap_or(Dir::North);
            let n = neighbor_matches(level, block_id, [x, y, z - 1], None);
            let e = neighbor_matches(level, block_id, [x + 1, y, z], None);
            let s = neighbor_matches(level, block_id, [x, y, z + 1], None);
            let w = neighbor_matches(level, block_id, [x - 1, y, z], None);
            state = with_prop(level, state, "shape", rules::couch_shape(dir, n, e, s, w));
        }
        StateSchema::None | StateSchema::Facing | StateSchema::FacingHinge | StateSchema::FacingWater => {}
    }
    state
}

/// Update-shape helper calling `recompute_connections` on the live level view.
pub fn handle_update_shape(level: &dyn LevelHost, event: &UpdateShapeEvent) -> Option<BlockState> {
    let block_id = state_block_id(level, event.state)?.to_string();
    let kind = rules::kind_for_block_id(&block_id)?;
    let pos = [event.pos.x, event.pos.y, event.pos.z];
    let updated = recompute_connections(level, &block_id, kind.schema, pos, event.state, None);
    (updated != event.state).then_some(updated)
}

/// Open a storage furniture block's 27-slot menu and play the matching cabinet/drawer open sound.
pub fn open_storage_block(
    host: &mut dyn ServerHost,
    player_uuid: u128,
    pos: [i32; 3],
    sound: StorageSound,
) -> InteractionResult {
    let dim = host.dimension().to_string();
    let Some(level) = host.level(&dim) else {
        return InteractionResult::Pass;
    };
    let Some(be) = host.block_entity(level, pos) else {
        return InteractionResult::Pass;
    };
    let Some(player) = host.player(player_uuid) else {
        return InteractionResult::Pass;
    };
    match player.open_menu(host, be) {
        Ok(true) => {
            let at = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + 0.5];
            let _ = level.play_sound(host, sound.open_sound(), at, SoundSource::Blocks, 0.5, 1.0);
            InteractionResult::Success
        }
        _ => InteractionResult::Pass,
    }
}

/// Seat a player on a chair, stool, couch, or chaise by spawning a hidden marker armor stand.
pub fn seat_player(
    host: &mut dyn ServerHost,
    player_uuid: u128,
    pos: [i32; 3],
    seat_height: f64,
) -> InteractionResult {
    let dimension = host.dimension().to_string();
    let Some(level) = host.level(&dimension) else {
        return InteractionResult::Pass;
    };
    let [x, y, z] = pos;
    let cx = f64::from(x) + 0.5;
    let cy = rules::seat_entity_y(y, seat_height);
    let cz = f64::from(z) + 0.5;

    // Prevent stacking two players on the same seat position.
    if let Some(existing) = level.entities_in(host, [cx - 0.35, cy - 0.5, cz - 0.35], [cx + 0.35, cy + 0.5, cz + 0.35]) {
        for e in existing {
            if let Some(tags) = e.tags(host)
                && tags.iter().any(|t| t == SEAT_TAG)
                && e.passengers(host).is_some_and(|p| !p.is_empty())
            {
                return InteractionResult::Fail;
            }
        }
    }

    let Some(player) = host.player(player_uuid) else {
        return InteractionResult::Pass;
    };
    let mut nbt = Compound::new();
    nbt.insert("Invisible".into(), Tag::Byte(1));
    nbt.insert("NoGravity".into(), Tag::Byte(1));
    nbt.insert("Small".into(), Tag::Byte(1));
    nbt.insert("Marker".into(), Tag::Byte(1));
    nbt.insert("Invulnerable".into(), Tag::Byte(1));
    nbt.insert("Silent".into(), Tag::Byte(1));
    let Some(seat_id) = host.summon(&dimension, "minecraft:armor_stand", [cx, cy, cz], nbt) else {
        return InteractionResult::Pass;
    };
    let Some(seat_entity) = host.entity(seat_id) else {
        return InteractionResult::Pass;
    };
    let _ = seat_entity.add_tag(host, SEAT_TAG);
    let player_entity = player.entity();
    if player_entity.start_riding(host, seat_entity, true) {
        InteractionResult::Success
    } else {
        let _ = seat_entity.discard(host);
        InteractionResult::Pass
    }
}

fn make_stack(host: &dyn ServerHost, id: &str, count: u32) -> Option<ItemStack> {
    let ident = Identifier::parse(id).ok()?;
    let key = host.item_key(&ident)?;
    ItemStack::new(key, count)
}

/// Handle `SinkCounter` (`kitchen_sink`) water bucket, empty bucket, glass bottle, and tap toggle.
pub fn use_sink(
    host: &mut dyn ServerHost,
    state: BlockState,
    click: &BlockClick<'_>,
    drip_particle: ParticleKey,
) -> InteractionResult {
    let dim = host.dimension().to_string();
    let Some(level) = host.level(&dim) else {
        return InteractionResult::Pass;
    };
    let pos = click.pos;
    let has_water = level.block_property(host, pos, "water").as_deref() == Some("true");
    let facing = level
        .block_property(host, pos, "facing")
        .as_deref()
        .and_then(Dir::from_name)
        .unwrap_or(Dir::North);
    let held_id = click.stack.map(|s| s.item().id(host));
    let Some(player) = host.player(click.player) else {
        return InteractionResult::Pass;
    };
    let is_creative = player.is_creative(host).unwrap_or(false);
    let action = rules::sink_interaction(has_water, held_id.as_deref(), is_creative);

    let next_val = if action.new_water { "true" } else { "false" };
    let _ = state;
    let _ = host.set_block_property(pos, "water", next_val);

    let at = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + 0.5];
    let _ = level.play_sound(host, action.sound, at, SoundSource::Blocks, 1.0, 1.0);

    if action.emit_particles {
        let spout = rules::sink_spout_pos(pos, facing);
        let opts = ParticleOptions::simple(drip_particle);
        let _ = level.send_particles(
            host,
            &opts,
            None,
            spout,
            [0.0, 0.01, 0.0],
            0.0001,
            rules::SINK_PARTICLE_COUNT,
        );
    }

    if action.consume_held
        && let Some(stack) = click.stack
        && let Some(living) = host.living(player.entity())
    {
        let remaining = stack.count().saturating_sub(1);
        if remaining == 0 {
            let replacement = action.give_item.and_then(|id| make_stack(host, id, 1));
            let _ = living.set_hand_item(host, click.hand, replacement);
        } else {
            let mut shrunk = stack.clone();
            let _ = shrunk.set_count(remaining);
            let _ = living.set_hand_item(host, click.hand, Some(shrunk));
            if let Some(give_id) = action.give_item
                && let Some(give_stack) = make_stack(host, give_id, 1)
            {
                let _ = player.give_stack(host, give_stack);
            }
        }
    }

    if action.give_water_potion
        && let Some(mut potion) = make_stack(host, "minecraft:potion", 1)
    {
        let mut contents = Compound::new();
        contents.insert("potion".into(), Tag::String("minecraft:water".into()));
        let mut patch = Compound::new();
        patch.insert("minecraft:potion_contents".into(), Tag::Compound(contents));
        let _ = potion.set_components(patch);
        let _ = player.give_stack(host, potion);
    }

    InteractionResult::Success
}
