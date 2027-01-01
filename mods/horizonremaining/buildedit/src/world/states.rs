//! Every block state of the game, copied once: names, properties, and what tools ask of a block.
use std::collections::HashMap;
use std::sync::Arc;

/// What a block is, as bits.
pub mod is {
    pub const AIR: u16 = 1;
    /// Counts as ground for surfaces (vanilla's old "solid").
    pub const SOLID: u16 = 2;
    /// Its collision fills the block.
    pub const FULL: u16 = 4;
    /// Hides everything behind it on all sides.
    pub const OPAQUE: u16 = 8;
    /// Water or lava itself.
    pub const FLUID: u16 = 16;
    pub const WATERLOGGED: u16 = 32;
    /// Keeps data (chests, signs).
    pub const DATA: u16 = 64;
    /// Placing over it needs no breaking (grass, snow).
    pub const REPLACEABLE: u16 = 128;
}

pub struct State {
    pub block: u32,
    pub properties: Vec<(Arc<str>, Arc<str>)>,
    pub is: u16,
}
pub struct Block {
    /// `minecraft:stone`
    pub id: String,
    /// The name in the player's language.
    pub name: String,
    pub default: u32,
    pub states: Vec<u32>,
    /// There is an item to show it with.
    pub item: bool,
}
#[derive(Default)]
pub struct States {
    pub states: Vec<State>,
    pub blocks: Vec<Block>,
    /// Block tags (`minecraft:logs`) and the blocks in them.
    pub tags: HashMap<String, Vec<u32>>,
    by_id: HashMap<String, u32>,
    /// How many of a block's item one slot holds, where that is not 64.
    stacks: HashMap<String, u32>,
}
impl States {
    /// `blocks` with their `states` filled in by this.
    pub fn new(states: Vec<State>, mut blocks: Vec<Block>) -> Self {
        for (i, s) in states.iter().enumerate() {
            if let Some(b) = blocks.get_mut(s.block as usize) {
                b.states.push(i as u32);
            }
        }
        let by_id = blocks.iter().enumerate().map(|(i, b)| (b.id.clone(), i as u32)).collect();
        Self { states, blocks, tags: HashMap::new(), by_id, stacks: HashMap::new() }
    }
    /// Tags by the ids of their blocks.
    pub fn with_tags<'a, I: Iterator<Item = &'a String>>(mut self, tags: impl Iterator<Item = (&'a String, I)>) -> Self {
        self.tags = tags.map(|(name, ids)| (name.clone(), ids.filter_map(|id| self.by_id.get(id).copied()).collect())).collect();
        self
    }
    /// Stack sizes by the ids of the blocks.
    pub fn with_stacks(mut self, all: impl Iterator<Item = (String, u32)>) -> Self {
        self.stacks = all.filter(|s| s.1 != 64 && s.1 > 0).collect();
        self
    }
    /// How many of a block's item one slot holds.
    pub fn stack(&self, id: &str) -> u32 {
        self.stacks.get(id).copied().unwrap_or(64)
    }
    pub fn is(&self, state: u32, bits: u16) -> bool {
        self.states.get(state as usize).is_some_and(|s| s.is & bits != 0)
    }
    /// The block of a state.
    pub fn of(&self, state: u32) -> Option<&Block> {
        self.blocks.get(self.states.get(state as usize)?.block as usize)
    }
    /// `stone` or `minecraft:stone`.
    pub fn block(&self, id: &str) -> Option<&Block> {
        let i = self.by_id.get(id).or_else(|| self.by_id.get(&format!("minecraft:{id}")))?;
        self.blocks.get(*i as usize)
    }
    pub fn get(&self, state: u32, property: &str) -> Option<&str> {
        self.states.get(state as usize)?.properties.iter().find(|p| &*p.0 == property).map(|p| &*p.1)
    }
    /// The state with one property changed; None where the block has no such value.
    pub fn with(&self, state: u32, property: &str, value: &str) -> Option<u32> {
        let old = self.states.get(state as usize)?;
        self.of(state)?.states.iter().copied().find(|&s| {
            let new = &self.states[s as usize].properties;
            new.len() == old.properties.len() && new.iter().zip(&old.properties).all(|(n, o)| if &*n.0 == property { &*n.1 == value } else { n == o })
        })
    }
    /// `to`'s block with the properties it shares with `from` ("Copy Properties").
    pub fn alike(&self, from: u32, to: u32) -> u32 {
        let Some(old) = self.states.get(from as usize) else { return to };
        old.properties.iter().fold(to, |s, (k, v)| self.with(s, k, v).unwrap_or(s))
    }
    /// `minecraft:oak_stairs[facing=east,half=top]`; an only state goes without brackets.
    pub fn text(&self, state: u32) -> String {
        let (Some(b), Some(s)) = (self.of(state), self.states.get(state as usize)) else { return String::new() };
        let p: Vec<String> = s.properties.iter().map(|(k, v)| format!("{k}={v}")).collect();
        if p.is_empty() { b.id.clone() } else { format!("{}[{}]", b.id, p.join(",")) }
    }
    /// The state of such a text; properties left out keep the block's defaults.
    pub fn parse(&self, text: &str) -> Option<u32> {
        let (id, rest) = text.trim().split_once('[').unwrap_or((text.trim(), ""));
        rest.trim_end_matches(']').split(',').filter(|p| !p.trim().is_empty()).try_fold(self.block(id)?.default, |s, p| {
            let (k, v) = p.split_once('=')?;
            self.with(s, k.trim(), v.trim())
        })
    }
}

#[cfg(test)]
pub fn sample() -> States {
    let p = |f: &str, h: &str| vec![("facing".into(), f.into()), ("half".into(), h.into())];
    let mut states = vec![State { block: 0, properties: vec![], is: is::AIR }, State { block: 1, properties: vec![], is: is::SOLID }];
    for block in [2, 3] {
        for f in ["north", "south"] {
            states.extend(["top", "bottom"].map(|h| State { block, properties: p(f, h), is: is::SOLID }));
        }
    }
    let block = |id: &str, default| Block { id: format!("minecraft:{id}"), name: id.into(), default, states: vec![], item: true };
    States::new(states, vec![block("air", 0), block("stone", 1), block("oak_stairs", 3), block("birch_stairs", 7)])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn texts_and_properties() {
        let s = sample();
        let oak = s.parse("oak_stairs[facing=south,half=top]").unwrap();
        assert_eq!(s.text(oak), "minecraft:oak_stairs[facing=south,half=top]");
        assert_eq!(s.text(s.alike(oak, s.block("birch_stairs").unwrap().default)), "minecraft:birch_stairs[facing=south,half=top]");
        assert_eq!(s.alike(oak, 1), 1);
        assert_eq!(s.parse("oak_stairs[facing=up]"), None);
    }
}
