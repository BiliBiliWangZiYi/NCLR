//! The Vengeance Spirit (`EntityVengeanceSpirit`).
//!
//! Upstream's spirit is a mob: it carries the type of the mob it came from (its
//! "inner entity"), lives 250 to 1,000 ticks, attacks players, and can be frozen
//! by an anti-vengeance beam. This port declares `evilcraft:vengeance_spirit` as
//! a living content type copying a vanilla template
//! (`data/evilcraft/horizon/entity_type/vengeance_spirit.json`), so it is a
//! real mob - tracked, killable, with its template's AI - and attaches an
//! [`EntityPart`] whose `general_entity_tick` runs after the template's own
//! tick. The inner entity id, the remaining life and the frost live in the
//! entity's own attachment map ([`SPIRIT_DATA`]), saved with it through its
//! codec.
//!
//! The inner mob's appearance and AI, the spirit's own renderer and the
//! anti-vengeance beam that freezes it are recorded gaps in `notes.md`.

use mod_api::{
    self, AttachmentCodec, AttachmentError, AttachmentType, CommandInvocation, CommandSource,
    Compound, EntityPart, EntityRef, GeneralEntityTickEvent, Holder, LevelRef,
    RegisterCommandsEvent, ServerHost, SpawnReason, Tag,
};

use crate::runtime::{SPIRIT_REMAINING, VENGEANCE_SPIRIT, spirit_tick};

/// What one spirit carries: the inner entity it came from, its remaining life and its
/// frost (upstream's `EntityVengeanceSpiritData` synced fields this port needs).
#[derive(Clone, Debug, PartialEq, Eq, mod_api::Wire)]
pub struct SpiritData {
    /// `innerEntity`: the entity type the spirit was made from (`minecraft:zombie`).
    pub inner: String,
    /// `remainingLife`: ticks left; a frozen spirit keeps them.
    pub remaining: i32,
    /// `frozenDuration`: ticks of frost left; above zero it holds the spirit still.
    pub frozen: i32,
}

impl Default for SpiritData {
    fn default() -> Self {
        Self {
            inner: String::new(),
            remaining: SPIRIT_REMAINING,
            frozen: 0,
        }
    }
}

fn encode_spirit(data: &SpiritData) -> Result<Compound, AttachmentError> {
    let mut saved = Compound::new();
    saved.insert("inner".into(), Tag::String(data.inner.as_str().into()));
    saved.insert("remaining".into(), Tag::Int(data.remaining));
    saved.insert("frozen".into(), Tag::Int(data.frozen));
    Ok(saved)
}

fn decode_spirit(saved: &Compound) -> Result<SpiritData, AttachmentError> {
    let inner = match crate::blood::field(saved, "inner") {
        Some(Tag::String(inner)) => inner.to_string_lossy(),
        _ => return Err(AttachmentError::Decode),
    };
    let remaining = match crate::blood::field(saved, "remaining") {
        Some(Tag::Int(remaining)) => *remaining,
        _ => return Err(AttachmentError::Decode),
    };
    let frozen = match crate::blood::field(saved, "frozen") {
        Some(Tag::Int(frozen)) => *frozen,
        _ => return Err(AttachmentError::Decode),
    };
    Ok(SpiritData {
        inner,
        remaining,
        frozen,
    })
}

/// The spirit's state, one value per spirit, saved with it.
pub static SPIRIT_DATA: AttachmentType<SpiritData> = AttachmentType {
    namespace: "evilcraft",
    name: "vengeance_spirit",
    default: SpiritData::default,
    codec: Some(AttachmentCodec {
        encode: encode_spirit,
        decode: decode_spirit,
    }),
    copy_on_death: false,
    sync: false,
};

/// The spirit's behaviour: its life falls unless it is frozen, and at zero it removes
/// itself. The movement, the attack and the player targeting of upstream's mob are not
/// carried (a general entity has no goals or health at this pin).
pub struct Spirit;

#[mod_api::horizon_part]
impl EntityPart for Spirit {
    fn general_entity_tick(
        &self,
        host: &mut dyn ServerHost,
        event: &mut GeneralEntityTickEvent<'_>,
    ) {
        let holder = Holder::Entity(event.entity.id());
        let Ok(Some(data)) = SPIRIT_DATA.get_existing(&mut *host, holder) else {
            return;
        };
        let (frozen, remaining, removed) = spirit_tick(data.frozen, data.remaining);
        let next = SpiritData {
            frozen,
            remaining,
            ..data
        };
        let _ = SPIRIT_DATA.set(host, holder, next);
        if removed {
            let _ = event.entity.discard(host);
        }
    }
}

/// Spawn one spirit carrying `inner`, `frozen` ticks of frost, at `pos`.
pub fn spawn(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [f64; 3],
    inner: &str,
    frozen: i32,
) -> Option<EntityRef> {
    let entity = level.spawn_mob(host, VENGEANCE_SPIRIT, pos, SpawnReason::Command)?;
    let data = SpiritData {
        inner: inner.to_owned(),
        frozen,
        ..SpiritData::default()
    };
    if SPIRIT_DATA
        .set(host, Holder::Entity(entity.id()), data)
        .is_err()
    {
        let _ = entity.discard(host);
        return None;
    }
    Some(entity)
}

/// `/evilcraft spirit <pos> <radius>`: every spirit near a position with its inner entity,
/// frost and life - the harness's read of the entity (upstream has no command).
pub fn readout(host: &mut dyn ServerHost, source: &CommandSource, invocation: &CommandInvocation) {
    if !crate::blood::may_read(source.permission()) {
        crate::blood::say(
            host,
            format!(
                "evilcraft spirit needs an operator (permission level {})",
                crate::blood::OPERATOR_LEVEL
            ),
        );
        return;
    }
    let (Some(pos), Some(radius)) = (
        crate::blood::block_pos(invocation),
        crate::blood::integer(invocation, "radius"),
    ) else {
        crate::blood::say(
            host,
            "usage: /evilcraft spirit <x> <y> <z> <radius>".to_owned(),
        );
        return;
    };
    let Some(level) = crate::blood::level_of(host, source) else {
        crate::blood::say(host, "evilcraft: no level is open here.".to_owned());
        return;
    };
    let reach = f64::from(radius.max(0));
    let center = [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 0.5,
        f64::from(pos[2]) + 0.5,
    ];
    // The whole entity list, filtered here: `entities_in` (Level.getEntities) is
    // measured not to return a content-template mob at this pin (runs 50662636847
    // and 50671231121), while `all_entities` walks the same level lists its own
    // position read resolves from.
    let Some(all) = level.all_entities(&*host) else {
        crate::blood::say(host, format!("{pos:?} cannot be queried."));
        return;
    };
    let time = level.game_time(&*host).unwrap_or(0);
    let mut count = 0;
    let mut seen = 0;
    for entity in all {
        let Some(at) = entity.position(&*host) else {
            continue;
        };
        if !crate::runtime::within_reach(at, center, reach) {
            continue;
        }
        seen += 1;
        let kind = entity
            .kind(&*host)
            .map(|kind| kind.id(&*host))
            .unwrap_or_else(|| "unknown".to_owned());
        let spirit = SPIRIT_DATA
            .get_existing(&mut *host, Holder::Entity(entity.id()))
            .ok()
            .flatten();
        if seen <= 12 {
            crate::blood::say(
                host,
                format!(
                    "  near id {} kind {kind} spirit {} at [{}, {}, {}]",
                    entity.id(),
                    spirit.as_ref().map_or("none", |data| data.inner.as_str()),
                    at[0],
                    at[1],
                    at[2]
                ),
            );
        }
        if kind != VENGEANCE_SPIRIT {
            continue;
        }
        let Some(data) = spirit else {
            continue;
        };
        crate::blood::say(
            host,
            format!(
                "Vengeance Spirit id {} inner {}, frozen {}, remaining {}, t={time}",
                entity.id(),
                if data.inner.is_empty() {
                    "none"
                } else {
                    data.inner.as_str()
                },
                data.frozen,
                data.remaining
            ),
        );
        count += 1;
    }
    crate::blood::say(
        host,
        format!("Vengeance Spirits near {pos:?} (r={radius}): {count} of {seen}"),
    );
}

/// `/evilcraft spirit spawn <inner> <pos> <frozen>`: place one spirit for a scenario.
pub fn spawn_command(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    invocation: &CommandInvocation,
) {
    if !crate::blood::may_read(source.permission()) {
        crate::blood::say(
            host,
            format!(
                "evilcraft spirit spawn needs an operator (permission level {})",
                crate::blood::OPERATOR_LEVEL
            ),
        );
        return;
    }
    let (Some(inner), Some(pos), Some(frozen)) = (
        string(invocation, "inner"),
        crate::blood::block_pos(invocation),
        crate::blood::integer(invocation, "frozen"),
    ) else {
        crate::blood::say(
            host,
            "usage: /evilcraft spirit spawn <inner> <x> <y> <z> <frozen>".to_owned(),
        );
        return;
    };
    let Some(level) = crate::blood::level_of(host, source) else {
        crate::blood::say(host, "evilcraft: no level is open here.".to_owned());
        return;
    };
    let at = [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]),
        f64::from(pos[2]) + 0.5,
    ];
    match spawn(host, level, at, inner, frozen) {
        Some(entity) => {
            let id = entity.id();
            let kind = entity
                .kind(&*host)
                .map(|kind| kind.id(&*host))
                .unwrap_or_else(|| "unknown".to_owned());
            let at = entity.position(&*host);
            crate::blood::say(
                host,
                format!("Spirit {inner} at {pos:?} frozen {frozen}: id {id} kind {kind} at {at:?}"),
            )
        }
        None => crate::blood::say(
            host,
            format!("no Vengeance Spirit spawned at {pos:?} (refused or position unavailable)"),
        ),
    }
}

/// The commands this file adds (`register_commands`).
pub fn register_commands(_host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
    event.commands.push(mod_api::Command::op(
        "evilcraft spirit <pos:block_pos> <radius:integer>",
        crate::blood::OPERATOR_LEVEL,
    ));
    event.commands.push(mod_api::Command::op(
        "evilcraft spirit spawn <inner:id> <pos:block_pos> <frozen:integer>",
        2,
    ));
}

/// The `inner` argument: a free `namespace:path` identifier.
fn string<'a>(invocation: &'a CommandInvocation, name: &str) -> Option<&'a str> {
    match invocation.argument(name)? {
        mod_api::CommandArgumentValue::String(value) => Some(value),
        _ => None,
    }
}
