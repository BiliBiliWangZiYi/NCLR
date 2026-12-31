//! Game-side glue for the dependent-side cross-mod gate (0.3.1).
//!
//! This port has no block entity of its own: each gate is a *read*. Two player
//! commands take the position of a neighbouring Create block, read that block
//! entity's saved compound through the SDK's `block_entity` /
//! `BlockEntityRef::data` pair — the SDK-0.2 equivalent of the retired
//! `native_with_mod_block_entity` — and map its published tags with the pure
//! functions in [`crate::runtime`]: `Speed` (0.3.1) and, since 0.3.2,
//! `NetworkStatus`, `Stress` and `Capacity`. No symbol from `ports/create` is
//! named, linked or copied. Both assertions are fail-capable: an unpowered
//! neighbour publishes `Speed = 0` / `Idle` / `Stress = 0`, a driven one
//! publishes `Speed = 16` / `Running` / `Stress = 8`.
//!
//! 0.3.3 adds `/bellsandwhistles headlight-status <pos>`, the consumer-side
//! half: the queried object is one of **this port's** placed `headlight`
//! blocks, and the command walks its six face neighbours for the Create
//! publication. 0.3.4 passes that list to the face-ranked pure selection, so
//! the down-first precedence is intrinsic rather than an artefact of the loop
//! order. It is still a read of world state, not a Rust link or a new
//! block entity; `runtime` owns the pure selection and mapping.
//!
//! 0.3.14 adds `/bellsandwhistles map-colour <pos>`: the game's resolved
//! `MapColor` of the block at a position (the value a filled map paints) read
//! through the pin's block-state host API and compared with upstream's.

use mod_api::{
    Command, CommandArgumentValue, CommandInvocation, Compound, DimensionKey, Flow, Host,
    HostBlockStates, LevelRef, RegisterCommandsEvent, RunModCommandEvent, ServerHost, Tag, Text,
};

use crate::runtime::{
    HEADLIGHT_NEIGHBOURS, HeadlightReading, NeighbourPublication, headlight_reading_at,
    map_colour_matches, published_measure, published_speed, published_status, upstream_map_colour,
};

/// The NBT keys Create publishes into every solved kinetics node's saved data.
const SPEED: &str = "Speed";
const STATUS: &str = "NetworkStatus";
const STRESS: &str = "Stress";
const CAPACITY: &str = "Capacity";
/// The block this port places that owns the 0.3.3 readout.
const HEADLIGHT: &str = "bellsandwhistles:headlight";

/// Register the readout commands this port adds.
pub(crate) fn on_register_commands(event: &mut RegisterCommandsEvent<'_>) {
    event
        .commands
        .push(Command::new("bellsandwhistles speed <pos:block_pos>"));
    event
        .commands
        .push(Command::new("bellsandwhistles status <pos:block_pos>"));
    event.commands.push(Command::new(
        "bellsandwhistles headlight-status <pos:block_pos>",
    ));
    event
        .commands
        .push(Command::new("bellsandwhistles map-colour <pos:block_pos>"));
}

pub(crate) fn on_run_mod_command(
    host: &mut dyn ServerHost,
    event: &mut RunModCommandEvent<'_>,
) -> Flow {
    let invocation = event.command;
    let mut literals = invocation.literals.iter().map(String::as_str);
    match (literals.next(), literals.next()) {
        (Some("bellsandwhistles"), Some("speed")) => read_neighbour_speed(host, invocation),
        (Some("bellsandwhistles"), Some("status")) => read_neighbour_status(host, invocation),
        (Some("bellsandwhistles"), Some("headlight-status")) => {
            read_headlight_status(host, invocation)
        }
        (Some("bellsandwhistles"), Some("map-colour")) => read_map_colour(host, invocation),
        _ => Flow::Continue,
    }
}

fn reply(host: &mut dyn ServerHost, line: &str) {
    let _ = host.commands().feedback(Text::literal(line));
}

/// Read the neighbour's published `Speed` from its saved compound.
fn read_neighbour_speed(host: &mut dyn ServerHost, invocation: &CommandInvocation) -> Flow {
    let Some(pos) = block_pos(invocation, "pos") else {
        reply(
            host,
            "BELLS_CROSSMOD refused: usage /bellsandwhistles speed <x> <y> <z>",
        );
        return Flow::Cancel;
    };
    let Some(level) = level(host, &invocation.dimension) else {
        reply(host, "BELLS_CROSSMOD refused: dimension not loaded");
        return Flow::Cancel;
    };
    // The gate itself: a neighbour block entity's data read, never a Rust link.
    let Some(entity) = host.block_entity(level, pos) else {
        reply(
            host,
            "BELLS_CROSSMOD refused: no block entity at that position",
        );
        return Flow::Cancel;
    };
    let data = entity.data(&*host).unwrap_or_default();
    let bits = field(&data, SPEED).and_then(|tag| match tag {
        Tag::Float(bits) => Some(*bits),
        _ => None,
    });
    let speed = published_speed(bits);
    reply(
        host,
        &format!(
            "BELLS_CROSSMOD x={} y={} z={} speed={speed}",
            pos[0], pos[1], pos[2]
        ),
    );
    Flow::Cancel
}

/// Read the neighbour's published `NetworkStatus`, `Stress` and `Capacity` from
/// the same saved compound the speed gate reads (0.3.2). Only the extraction of
/// the three tags lives here; the mapping is proved in `runtime`.
fn read_neighbour_status(host: &mut dyn ServerHost, invocation: &CommandInvocation) -> Flow {
    let Some(pos) = block_pos(invocation, "pos") else {
        reply(
            host,
            "BELLS_CROSSMOD_STATUS refused: usage /bellsandwhistles status <x> <y> <z>",
        );
        return Flow::Cancel;
    };
    let Some(level) = level(host, &invocation.dimension) else {
        reply(host, "BELLS_CROSSMOD_STATUS refused: dimension not loaded");
        return Flow::Cancel;
    };
    // The gate itself: a neighbour block entity's data read, never a Rust link.
    let Some(entity) = host.block_entity(level, pos) else {
        reply(
            host,
            "BELLS_CROSSMOD_STATUS refused: no block entity at that position",
        );
        return Flow::Cancel;
    };
    let data = entity.data(&*host).unwrap_or_default();
    let raw_status = field(&data, STATUS).and_then(|tag| match tag {
        Tag::String(text) => Some(text.to_string_lossy()),
        _ => None,
    });
    let status = published_status(raw_status.as_deref());
    let measure = |key: &str| {
        published_measure(field(&data, key).and_then(|tag| match tag {
            Tag::Float(bits) => Some(*bits),
            _ => None,
        }))
    };
    let stress = measure(STRESS);
    let capacity = measure(CAPACITY);
    reply(
        host,
        &format!(
            "BELLS_CROSSMOD_STATUS x={} y={} z={} status={status} stress={stress} capacity={capacity}",
            pos[0], pos[1], pos[2]
        ),
    );
    Flow::Cancel
}

/// The consumer-side readout (0.3.3): the queried position must hold one of
/// this port's placed headlights, and the Create publication is found by
/// walking its six face neighbours — never by naming another port's Rust.
fn read_headlight_status(host: &mut dyn ServerHost, invocation: &CommandInvocation) -> Flow {
    let Some(pos) = block_pos(invocation, "pos") else {
        reply(
            host,
            "BELLS_HEADLIGHT_STATUS refused: usage /bellsandwhistles headlight-status <x> <y> <z>",
        );
        return Flow::Cancel;
    };
    let Some(level) = level(host, &invocation.dimension) else {
        reply(host, "BELLS_HEADLIGHT_STATUS refused: dimension not loaded");
        return Flow::Cancel;
    };
    // The queried object is OUR block: a block lookup from the placed headlight's
    // own position (SDK gate: `LevelRef::block`, `KeysHost::block_key`).
    let is_headlight = level
        .block(&*host, pos)
        .is_some_and(|key| key.id(&*host) == HEADLIGHT);
    if !is_headlight {
        reply(
            host,
            &format!(
                "BELLS_HEADLIGHT_STATUS refused: no {HEADLIGHT} at {} {} {}",
                pos[0], pos[1], pos[2]
            ),
        );
        return Flow::Cancel;
    }

    let mut neighbours = Vec::new();
    for offset in HEADLIGHT_NEIGHBOURS {
        let np = [pos[0] + offset[0], pos[1] + offset[1], pos[2] + offset[2]];
        let Some(entity) = host.block_entity(level, np) else {
            continue;
        };
        let data = entity.data(&*host).unwrap_or_default();
        let status = field(&data, STATUS).and_then(|tag| match tag {
            Tag::String(text) => Some(text.to_string_lossy()),
            _ => None,
        });
        let stress_bits = field(&data, STRESS).and_then(|tag| match tag {
            Tag::Float(bits) => Some(*bits),
            _ => None,
        });
        neighbours.push(NeighbourPublication {
            pos: np,
            status,
            stress_bits,
        });
    }

    let HeadlightReading {
        source,
        status,
        stress,
    } = headlight_reading_at(pos, &neighbours);
    let source = source.map_or_else(
        || "none".to_owned(),
        |p| format!("{},{},{}", p[0], p[1], p[2]),
    );
    reply(
        host,
        &format!(
            "BELLS_HEADLIGHT_STATUS x={} y={} z={} source={source} status={status} stress={stress}",
            pos[0], pos[1], pos[2]
        ),
    );
    Flow::Cancel
}

/// The map-colour readout (0.3.14): the game's own `MapColor` for the block at a
/// position, compared with upstream's. `BlockState.getMapColor` is exactly what
/// `MapItem.update` colours a filled map's column with; the pin exposes it as
/// `BlockStatesHost::block_state_map_color`, and the state at a position as
/// `LevelsHost::level_block_state` (both supertraits of `ServerHost`). It reads
/// world state, adds no block entity and names no other port's Rust.
fn read_map_colour(host: &mut dyn ServerHost, invocation: &CommandInvocation) -> Flow {
    let Some(pos) = block_pos(invocation, "pos") else {
        reply(
            host,
            "BELLS_MAP_COLOUR refused: usage /bellsandwhistles map-colour <x> <y> <z>",
        );
        return Flow::Cancel;
    };
    let Some(level) = level(host, &invocation.dimension) else {
        reply(host, "BELLS_MAP_COLOUR refused: dimension not loaded");
        return Flow::Cancel;
    };
    let Some(state) = level.block_state(&*host, pos) else {
        reply(host, "BELLS_MAP_COLOUR refused: no block at that position");
        return Flow::Cancel;
    };
    let Some(block) = level.block(&*host, pos) else {
        reply(host, "BELLS_MAP_COLOUR refused: no block at that position");
        return Flow::Cancel;
    };
    let id = block.id(&*host).to_owned();
    // The stamped facade (`handle:BlockStates::map_color` in the pin's
    // surface.json): the raw host method is a draft this pin does not stamp.
    let observed = {
        let states = host.block_states();
        states.map_color(state)
    };
    let expected = upstream_map_colour(&id);
    reply(
        host,
        &format!(
            "BELLS_MAP_COLOUR x={} y={} z={} colour={} expected={} match={}",
            pos[0],
            pos[1],
            pos[2],
            observed.map_or_else(|| "none".to_owned(), |colour| colour.to_string()),
            expected.map_or_else(|| "none".to_owned(), |colour| colour.to_string()),
            if map_colour_matches(&id, observed) {
                "yes"
            } else {
                "no"
            }
        ),
    );
    Flow::Cancel
}

/// Read a compound field by its UTF-8 key (`Compound` is keyed by UTF-16 `JavaString`).
fn field<'a>(data: &'a Compound, key: &str) -> Option<&'a Tag> {
    data.iter()
        .find(|(name, _)| name.to_string_lossy() == key)
        .map(|(_, value)| value)
}

fn block_pos(invocation: &CommandInvocation, name: &str) -> Option<[i32; 3]> {
    match invocation.argument(name) {
        Some(CommandArgumentValue::BlockPos(pos)) => Some(*pos),
        _ => None,
    }
}

fn level(host: &dyn Host, dimension: &DimensionKey) -> Option<LevelRef> {
    dimension.id(host).and_then(|id| host.level(&id))
}
