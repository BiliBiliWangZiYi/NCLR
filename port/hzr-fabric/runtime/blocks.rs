//! Store only bounded NBT snapshots of registered block entities. Decode
//! into the guest heap when a menu actually references a position.
use super::Session;
use horizon_core::nbt::{self, Tag};
use hzr_java_runtime::{Result, Value, Vm};
use std::collections::VecDeque;

const LIMITS: nbt::Limits = nbt::Limits {
    max_depth: 20,
    max_nodes: 4096,
    max_bytes: 64 * 1024,
};
const CAPACITY: usize = 64;
type Pos = [i32; 3];
struct Snapshot {
    pos: Pos,
    kind: String,
    block: String,
    data: Vec<u8>,
}

#[derive(Default)]
pub(super) struct Blocks(VecDeque<Snapshot>);

impl Blocks {
    fn update(&mut self, pos: Pos, kind: &str, block: &str, tag: &Tag, registered: bool) {
        // An empty, oversized or unrecognized replacement invalidates the
        // previous value too. Refreshing an existing position moves it last.
        self.forget(pos);
        if !registered || !matches!(tag, Tag::Compound(fields) if !fields.is_empty()) {
            return;
        }
        let Ok(data) = nbt::write_network(tag, LIMITS) else {
            return;
        };
        if self.0.len() == CAPACITY {
            self.0.pop_front();
        }
        self.0.push_back(Snapshot {
            pos,
            kind: kind.to_owned(),
            block: block.to_owned(),
            data,
        });
    }
    fn forget(&mut self, pos: Pos) {
        if let Some(i) = self.0.iter().position(|s| s.pos == pos) {
            self.0.remove(i);
        }
    }
    pub(super) fn read(&self, vm: &mut Vm, pos: Pos) -> Result<Option<(String, String, Value)>> {
        let Some(s) = self.0.iter().find(|s| s.pos == pos) else {
            return Ok(None);
        };
        vm.charge(s.data.len() as u64)?;
        let (tag, _) =
            nbt::read_network(&s.data, LIMITS).map_err(|_| "invalid block entity snapshot")?;
        let mut left = LIMITS.max_nodes;
        let data = super::wire::unpack(vm, &tag, 0, &mut left)?;
        Ok(Some((s.kind.clone(), s.block.clone(), data)))
    }
}

impl Session {
    pub fn update_block_entity(&mut self, pos: Pos, kind: &str, block: &str, tag: &Tag) {
        if self.mods.is_empty() {
            return;
        }
        let registered = !kind.starts_with("minecraft:")
            && self
                .mods
                .iter()
                .any(|rt| rt.accepts_block_entity(kind, block));
        self.blocks.update(pos, kind, block, tag, registered);
    }
    pub fn forget_block(&mut self, pos: Pos) {
        self.blocks.forget(pos);
    }
    pub fn forget_columns(&mut self, in_set: impl Fn((i32, i32)) -> bool) {
        self.blocks
            .0
            .retain(|s| !in_set((s.pos[0] >> 4, s.pos[2] >> 4)));
    }
    pub fn clear_level(&mut self) {
        self.blocks.0.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_snapshots_replace_and_evict_in_update_order() {
        let mut blocks = Blocks::default();
        let tag = Tag::compound([("State", Tag::Int(2))]);
        for x in 0..CAPACITY as i32 {
            blocks.update([x, 0, 0], "test:kind", "test:first", &tag, true);
        }
        blocks.update([0, 0, 0], "test:kind", "test:second", &tag, true);
        blocks.update([100, 0, 0], "test:kind", "test:last", &tag, true);
        assert_eq!(blocks.0.len(), CAPACITY);
        let mut vm = Vm::new(Default::default(), Default::default());
        assert_eq!(
            blocks.read(&mut vm, [0, 0, 0]).unwrap().unwrap().1,
            "test:second"
        );
        assert!(blocks.read(&mut vm, [1, 0, 0]).unwrap().is_none());
        assert_eq!(
            blocks.read(&mut vm, [100, 0, 0]).unwrap().unwrap().1,
            "test:last"
        );
    }

    #[test]
    fn invalidations_and_chunk_unloads_drop_stale_data() {
        let mut s = Session::default();
        let tag = Tag::compound([("State", Tag::Int(1))]);
        for (bad, registered) in [
            (Tag::Compound(Default::default()), true),
            (Tag::Int(1), true),
            (tag.clone(), false),
            (
                Tag::compound([("big", Tag::IntArray(vec![0; 65536]))]),
                true,
            ),
        ] {
            s.blocks.update([0; 3], "t:k", "t:b", &tag, true);
            s.blocks.update([0; 3], "t:k", "t:b", &bad, registered);
            assert!(s.blocks.0.is_empty());
        }
        for x in [-17, -16, -1, 0] {
            s.blocks.update([x, 2, -17], "t:k", "t:b", &tag, true);
        }
        s.forget_columns(|column| column == (-1, -2));
        assert_eq!(
            s.blocks.0.iter().map(|s| s.pos[0]).collect::<Vec<_>>(),
            [-17, 0]
        );
        s.forget_block([-17, 2, -17]);
        assert_eq!(s.blocks.0.len(), 1);
        s.clear_level();
        assert!(s.blocks.0.is_empty());
    }
}
