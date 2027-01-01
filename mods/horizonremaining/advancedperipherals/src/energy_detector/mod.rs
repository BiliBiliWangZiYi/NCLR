//! The energy detector: energy goes in at its back and out at its front, no more a tick than its limit.

use std::sync::Arc;

use mod_api::{
    AttachedEnergy, AttachmentCodec, AttachmentError, AttachmentType, BlockEntityPart, BlockEntityTickEvent, BlockEntityTickReply, BlockEntityTicksEvent, BlockPart,
    Compound, ENERGY, EnergyHandler, Holder, Host, Registrar, ServerHost, Tag, run_transaction,
};
use mainframe::computers::addon::{PeripheralType, Site, Value, register_peripheral};

use crate::shared::args::Args;
use crate::shared::{Answer, ID, answer, block};

pub const BLOCK: &str = "advancedperipherals:energy_detector";
const MAX_FLOW: u32 = i32::MAX as u32;

const SAVED: AttachmentCodec<u32> = AttachmentCodec {
    encode: |n| Ok(Compound::from([("n".into(), Tag::Long(i64::from(*n)))])),
    decode: |saved| match saved.get(&"n".into()) {
        Some(Tag::Long(n)) => u32::try_from(*n).map_err(|_| AttachmentError::Decode),
        _ => Err(AttachmentError::Decode),
    },
};

const fn number(name: &'static str, default: fn() -> u32, codec: Option<AttachmentCodec<u32>>) -> AttachmentType<u32> {
    AttachmentType { namespace: ID, name, default, codec, copy_on_death: false, sync: false }
}

/// What came in and goes out at its next tick.
static HELD: AttachmentType<u32> = number("held", || 0, Some(SAVED));
static LIMIT: AttachmentType<u32> = number("limit", || MAX_FLOW, Some(SAVED));
/// What went out at its last tick.
static RATE: AttachmentType<u32> = number("rate", || 0, None);

fn limit(host: &mut dyn ServerHost, at: Holder) -> u32 {
    LIMIT.get_existing(host, at).ok().flatten().unwrap_or(MAX_FLOW)
}

/// It holds one tick's worth, so that nothing gathers in it when the other side is full.
fn held(host: &mut dyn ServerHost, at: Holder) -> AttachedEnergy {
    let limit = limit(host, at);
    AttachedEnergy::new(&HELD, at, limit, limit, u32::MAX)
}

pub fn register(r: &mut dyn Registrar) {
    register_peripheral(Arc::new(EnergyDetector));
    let kind = r.block_entity_type("energy_detector").blocks(&[BLOCK]).build();
    let _ = r.block_entity_part(&kind, Passes);
    let block = r.block_key(BLOCK);
    r.block_capability(&ENERGY, &block, |host, at, _, _| {
        let front = block::stands(host, at.level, at.pos)?.front;
        let holder = Holder::BlockEntity(at.pos);
        if at.side == Some(front.opposite()) {
            Some(Box::new(held(host, holder)) as Box<dyn EnergyHandler>)
        } else if at.side == Some(front) {
            // Something to join a cable to: it gives by itself.
            Some(Box::new(AttachedEnergy::new(&HELD, holder, 0, 0, 0)))
        } else {
            None
        }
    });
}

struct Passes;

#[mod_api::horizon_part]
impl BlockPart for Passes {}

#[mod_api::horizon_part]
impl BlockEntityPart for Passes {
    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        if event.block == BLOCK {
            event.ticks = true;
        }
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        *event.reply = BlockEntityTickReply::Unchanged;
        let went = pass(host, event.pos).unwrap_or(0);
        let here = Holder::BlockEntity(event.pos);
        if RATE.get_existing(host, here).ok().flatten().unwrap_or(0) != went {
            let _ = RATE.set(host, here, went);
        }
    }
}

/// Give what it holds to what's before it. How much went.
fn pass(host: &mut dyn ServerHost, pos: [i32; 3]) -> Option<u32> {
    let here = Holder::BlockEntity(pos);
    let store = held(host, here);
    let amount = store.amount(host).min(limit(host, here));
    if amount == 0 {
        return None;
    }
    let level = host.level(host.dimension())?;
    let stands = block::stands(host, level, pos)?;
    let to = level.capability(host, &ENERGY, stands.beside(pos, stands.front), Some(stands.front.opposite()))?;
    run_transaction(host, |host, tx| {
        let went = to.insert(host, tx, amount);
        if store.extract(host, tx, went) == went { Ok(went) } else { Err(()) }
    })
    .ok()
}

struct EnergyDetector;

impl PeripheralType for EnergyDetector {
    fn kind(&self) -> &'static str {
        "energy_detector"
    }
    fn methods(&self) -> &'static [&'static str] {
        &["getTransferRate", "getTransferRateLimit", "setTransferRateLimit"]
    }
    fn block(&self) -> Option<&'static str> {
        Some(BLOCK)
    }

    fn call(&self, host: &mut dyn ServerHost, site: &mut Site<'_>, method: &str, args: &[Value]) -> Answer {
        let here = Holder::BlockEntity(site.pos);
        match method {
            "getTransferRate" => answer(RATE.get_existing(host, here).ok().flatten().unwrap_or(0)),
            "getTransferRateLimit" => answer(limit(host, here)),
            _ => {
                let new = Args(args).number(0)?.clamp(0.0, f64::from(MAX_FLOW)) as u32;
                LIMIT.set(host, here, new).map_err(|e| format!("Can't be set: {e:?}"))?;
                block::changed(host, site.level, site.pos);
                Ok(vec![])
            }
        }
    }
}
