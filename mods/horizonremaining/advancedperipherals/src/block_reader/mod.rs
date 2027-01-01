//! The block reader: what the block before its front is and has.

use std::sync::Arc;

use mod_api::ServerHost;
use mainframe::computers::addon::{PeripheralType, Site, Value, register_peripheral};

use crate::shared::{Answer, answer, block, nbt};

pub const BLOCK: &str = "advancedperipherals:block_reader";

pub fn register() {
    register_peripheral(Arc::new(BlockReader));
}

struct BlockReader;

impl PeripheralType for BlockReader {
    fn kind(&self) -> &'static str {
        "block_reader"
    }
    fn methods(&self) -> &'static [&'static str] {
        &["getBlockName", "getBlockData", "getBlockStates", "isTileEntity"]
    }
    fn block(&self) -> Option<&'static str> {
        Some(BLOCK)
    }

    fn call(&self, host: &mut dyn ServerHost, site: &mut Site<'_>, method: &str, _: &[Value]) -> Answer {
        let host = &*host;
        let Some(at) = block::stands(host, site.level, site.pos).map(|s| s.beside(site.pos, s.front)) else { return answer(Value::Nil) };
        let Some(state) = site.level.block_state(host, at) else { return answer(Value::Nil) };
        let entity = || host.block_entity(site.level, at);
        match method {
            "getBlockName" => answer(state.block().id(host)),
            "getBlockData" => answer(entity().and_then(|e| e.data(host)).map_or(Value::Nil, |data| nbt::compound(&data))),
            "getBlockStates" => answer(block::properties(host, state)),
            _ => answer(entity().is_some()),
        }
    }
}
