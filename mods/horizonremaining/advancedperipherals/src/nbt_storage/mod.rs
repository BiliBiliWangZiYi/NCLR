//! The NBT storage: a block that keeps a table.

use std::sync::Arc;

use mod_api::{AttachmentCodec, AttachmentType, Compound, Holder, Registrar, ServerHost};
use mainframe::computers::addon::{PeripheralType, Site, Value, register_peripheral};

use crate::shared::args::Args;
use crate::shared::{Answer, ID, answer, block, nbt, refused};

pub const BLOCK: &str = "advancedperipherals:nbt_storage";
const MAX_SIZE: usize = 1_048_576;

static STORED: AttachmentType<Compound> = AttachmentType {
    namespace: ID,
    name: "stored",
    default: Compound::new,
    codec: Some(AttachmentCodec { encode: |stored| Ok(stored.clone()), decode: |stored| Ok(stored.clone()) }),
    copy_on_death: false,
    sync: false,
};

pub fn register(r: &mut dyn Registrar) {
    register_peripheral(Arc::new(NbtStorage));
    let _ = r.block_entity_type("nbt_storage").blocks(&[BLOCK]).build();
}

struct NbtStorage;

impl PeripheralType for NbtStorage {
    fn kind(&self) -> &'static str {
        "nbt_storage"
    }
    fn methods(&self) -> &'static [&'static str] {
        &["read", "writeJson", "writeTable"]
    }
    fn block(&self) -> Option<&'static str> {
        Some(BLOCK)
    }

    fn call(&self, host: &mut dyn ServerHost, site: &mut Site<'_>, method: &str, args: &[Value]) -> Answer {
        let here = Holder::BlockEntity(site.pos);
        let args = Args(args);
        let new = match method {
            "read" => {
                let stored = STORED.get_existing(host, here).map_err(|e| format!("Can't be read: {e:?}"))?;
                return answer(nbt::compound(&stored.unwrap_or_default()));
            }
            "writeJson" => nbt::from_json(&args.text(0)?),
            _ => nbt::from_table(args.table(0)?),
        };
        match new {
            Ok(new) if nbt::size(&new) > MAX_SIZE => refused("JSON size is bigger than allowed"),
            Ok(new) => match STORED.set(host, here, new) {
                Ok(()) => {
                    block::changed(host, site.level, site.pos);
                    answer(true)
                }
                Err(e) => refused(format!("Can't be written: {e:?}")),
            },
            Err(why) => refused(why),
        }
    }
}
