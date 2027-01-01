// From wasmCraft 0.3.1 (Copyright 2026 botbehavior, Apache-2.0), changed for Mainframe: see NOTICE.
//! The real world, as a turtle sees it: Horizon's level behind the machine's `TurtleWorld` rules.

use mod_api::{BlockUpdateFlags, HostBlockStates, ItemStack, LevelRef, ServerHost};

use crate::computers::machine::turtle::{BlockInfo, Pos, Stack, TurtleWorld};
use crate::computers::machine::Value;

pub struct GameTurtle<'a> {
    pub host: &'a mut dyn ServerHost,
    pub level: LevelRef,
}

/// Fuel points per item, as CC derives them from furnace burn time (a coal is 80 moves).
fn fuel_points(item: &str) -> Option<u32> {
    Some(match item {
        "minecraft:coal" | "minecraft:charcoal" => 80,
        "minecraft:coal_block" => 800,
        "minecraft:lava_bucket" => 1000,
        "minecraft:blaze_rod" => 120,
        "minecraft:dried_kelp_block" => 200,
        "minecraft:stick" | "minecraft:bamboo" => 5,
        i if i.ends_with("_planks") || i.ends_with("_log") || i.ends_with("_wood") || i.ends_with("_stem") => 15,
        i if i.ends_with("_slab") && i.contains("wood") => 7,
        _ => return None,
    })
}

fn item_key(host: &dyn ServerHost, id: &str) -> Option<mod_api::ItemKey> {
    host.item_key(&mod_api::Identifier::parse(id).ok()?)
}

pub fn to_stack(host: &dyn ServerHost, stack: &ItemStack) -> Option<Stack> {
    let mut nbt = stack.to_nbt(host)?;
    let components = match nbt.remove(&"components".into()) {
        Some(mod_api::Tag::Compound(patch)) => patch,
        _ => mod_api::Compound::new(),
    };
    let max = match components.get(&"minecraft:max_stack_size".into()) {
        Some(mod_api::Tag::Int(max)) if *max > 0 => *max as u32,
        _ => host.max_stack_size(stack.item()).unwrap_or(64),
    };
    Some(Stack { item: stack.item().id(host), count: stack.count(), max, components })
}

pub fn from_stack(host: &dyn ServerHost, stack: &Stack) -> Option<ItemStack> {
    let mut item = ItemStack::new(item_key(host, &stack.item)?, stack.count)?;
    if !stack.components.is_empty() {
        item.set_components(stack.components.clone()).ok()?;
    }
    Some(item)
}

/// The face of the block at `pos` that looks toward `from` (a neighbour).
fn facing_from(pos: Pos, from: Pos) -> mod_api::Direction {
    use mod_api::Direction::*;
    match [from[0] - pos[0], from[1] - pos[1], from[2] - pos[2]] {
        [1, _, _] => East,
        [-1, _, _] => West,
        [_, 1, _] => Up,
        [_, -1, _] => Down,
        [_, _, 1] => South,
        _ => North,
    }
}

fn is_air(name: &str) -> bool {
    matches!(name, "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air")
}

impl GameTurtle<'_> {
    /// Up to `limit` items from a dropped item entity in the block at `pos`.
    fn pick_up(&mut self, pos: Pos, limit: u32, kind: Option<&str>) -> Option<Stack> {
        if limit == 0 {
            return None;
        }
        let [x, y, z] = pos.map(f64::from);
        let found = self.level.entities_in(&*self.host, [x, y, z], [x + 1.0, y + 1.0, z + 1.0])?;
        for e in found {
            let Some(item) = self.host.item_entity(e) else { continue };
            let Some(stack) = item.stack(&*self.host) else { continue };
            let count = stack.count();
            if count == 0 || kind.is_some_and(|kind| stack.item().id(&*self.host) != kind) {
                continue;
            }
            let take = count.min(limit);
            let mut taken = stack.clone();
            taken.set_count(take).ok()?;
            let picked = to_stack(&*self.host, &taken)?;
            if take == count {
                if !e.discard(self.host) {
                    continue;
                }
            } else {
                let mut rest = stack;
                rest.set_count(count - take).ok()?;
                if !matches!(item.set_stack(self.host, rest), Ok(true)) {
                    continue;
                }
            }
            return Some(picked);
        }
        None
    }

    fn state_string(&self, pos: Pos) -> Option<String> {
        let state = self.level.block_state(&*self.host, pos)?;
        self.host.block_state_string(state)
    }
}

impl TurtleWorld for GameTurtle<'_> {
    fn block(&self, pos: Pos) -> Option<BlockInfo> {
        let s = self.state_string(pos)?;
        let (name, props) = match s.split_once('[') {
            Some((n, rest)) => (n.to_string(), rest.trim_end_matches(']').to_string()),
            None => (s.clone(), String::new()),
        };
        if is_air(&name) {
            return None;
        }
        let state = props
            .split(',')
            .filter_map(|kv| kv.split_once('='))
            .map(|(k, v)| {
                let value = match v {
                    "true" => Value::Bool(true),
                    "false" => Value::Bool(false),
                    _ => v.parse::<f64>().map(Value::Number).unwrap_or_else(|_| Value::str(v)),
                };
                (k.to_string(), value)
            })
            .collect();
        let fluid = matches!(name.as_str(), "minecraft:water" | "minecraft:lava" | "minecraft:bubble_column");
        Some(BlockInfo { name, state, tags: vec![], fluid })
    }

    fn dig(&mut self, pos: Pos, tool: &str) -> Result<Vec<Stack>, String> {
        let Some(state) = self.level.block_state(&*self.host, pos) else {
            return Err("Nothing to dig here".into());
        };
        if self.host.block_states().destroy_speed(state).is_some_and(|s| s < 0.0) {
            return Err("Cannot break unbreakable block".into());
        }
        // A turtle digs as its tool would (and never wears it out, as in CC).
        let tool = item_key(&*self.host, tool).map(ItemStack::of);
        let drops = self
            .level
            .destroy_block(self.host, pos, true, tool.as_ref(), true)
            .map_err(|e| format!("{e:?}"))?
            .ok_or("Nothing to dig here")?;
        let host: &dyn ServerHost = &*self.host;
        Ok(drops.iter().filter_map(|s| to_stack(host, s)).collect())
    }

    fn place(&mut self, pos: Pos, _: Pos, item: &str) -> Result<(), String> {
        let state = self
            .host
            .block_key(item)
            .and_then(|b| self.host.block_state_default(b))
            .ok_or("Cannot place block here")?;
        match self.level.set_block(self.host, pos, state, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS) {
            Ok(true) => Ok(()),
            _ => Err("Cannot place block here".into()),
        }
    }

    fn move_turtle(&mut self, from: Pos, to: Pos) -> Result<(), String> {
        let blocked = || "Movement obstructed".to_string();
        let state = self.level.block_state(&*self.host, from).ok_or_else(blocked)?;
        let destination = self.level.block_state(&*self.host, to).ok_or_else(blocked)?;
        let air = self.host.block_state_id("minecraft:air").ok_or_else(blocked)?;
        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
        if !matches!(self.level.set_block(self.host, to, state, flags), Ok(true)) {
            return Err(blocked());
        }
        // Clearing the source must leave its inventory in the moving body.
        let removal = flags | BlockUpdateFlags::SKIP_BLOCK_ENTITY_SIDE_EFFECTS;
        if !matches!(self.level.set_block(self.host, from, air, removal), Ok(true)) {
            if !matches!(self.level.set_block(self.host, to, destination, removal), Ok(true)) {
                eprintln!("mainframe: could not roll back turtle destination {to:?} after failing to clear {from:?}");
                return Err("Could not roll back turtle move".into());
            }
            return Err(blocked());
        }
        Ok(())
    }

    fn craft(&mut self, grid: &[Option<Stack>; 9]) -> Option<(Stack, [Option<Stack>; 9])> {
        let host: &dyn ServerHost = &*self.host;
        let slots = grid.iter().map(|s| s.as_ref().and_then(|s| from_stack(host, &Stack { count: 1, ..s.clone() }))).collect();
        let input = mod_api::RecipeInput::Crafting { width: 3, height: 3, slots };
        let kind = mod_api::Identifier::parse("minecraft:crafting").ok()?;
        let found = self.level.recipe_for(host, &kind, &input).ok()??;
        let output = to_stack(host, &found.output)?;
        // One item from each filled slot is used; a container item (a bucket) is left in its place.
        let rest = std::array::from_fn(|i| match (&grid[i], found.remainders.get(i).cloned().flatten()) {
            (_, Some(r)) => to_stack(host, &r),
            (Some(s), None) if s.count > 1 => Some(Stack { count: s.count - 1, ..s.clone() }),
            _ => None,
        });
        Some((output, rest))
    }

    fn fuel_value(&self, item: &str) -> Option<u32> {
        fuel_points(item)
    }

    fn insert(&mut self, pos: Pos, from: Pos, stack: Stack) -> Option<Stack> {
        // Into a container there, through the side facing the turtle, as a hopper would.
        if let Some(cap) = self.level.capability(self.host, &mod_api::ITEMS, pos, Some(facing_from(pos, from))) {
            let item = from_stack(&*self.host, &stack)?;
            let resource = mod_api::ItemResource::of(&item);
            let went: u32 = mod_api::run_transaction(self.host, |host, tx| {
                Ok::<u32, ()>(cap.insert_any(host, tx, &resource, stack.count))
            })
            .unwrap_or(0);
            return (went < stack.count).then(|| Stack { count: stack.count - went, ..stack });
        }
        // Otherwise into the world in front of the turtle (or at it, when something solid is in the way).
        let at = if self.block(pos).is_some_and(|b| !b.fluid) { from } else { pos };
        let item = from_stack(&*self.host, &stack)?;
        let [x, y, z] = at.map(|c| f64::from(c) + 0.5);
        match self.level.spawn_item(self.host, x, y, z, item, 10) {
            Ok(Some(_)) => None,
            _ => Some(stack),
        }
    }

    fn contents(&mut self, pos: Pos, from: Pos) -> Option<Vec<(String, u32)>> {
        let cap = self.level.capability(self.host, &mod_api::ITEMS, pos, Some(facing_from(pos, from)))?;
        let mut all = Vec::new();
        for i in 0..cap.size(self.host) {
            let count = cap.amount(self.host, i);
            if let Some(one) = cap.resource(self.host, i).filter(|_| count > 0).and_then(|r| r.to_stack(1)) {
                all.push((one.item().id(&*self.host), count));
            }
        }
        Some(all)
    }

    fn extract(&mut self, pos: Pos, from: Pos, limit: u32, item: Option<&str>) -> Option<Stack> {
        let side = Some(facing_from(pos, from));
        let Some(cap) = self.level.capability(self.host, &mod_api::ITEMS, pos, side) else {
            // No container there: pick up an item lying in that block, as CC's suck does.
            return self.pick_up(pos, limit, item);
        };
        mod_api::run_transaction(self.host, |host, tx| {
            for i in 0..cap.size(host) {
                let Some(resource) = cap.resource(host, i) else { continue };
                if item.is_some_and(|item| resource.to_stack(1).is_none_or(|s| s.item().id(&*host) != item)) {
                    continue;
                }
                let got = cap.extract(host, tx, i, &resource, limit);
                if got > 0 {
                    let stack = resource.to_stack(got).ok_or(())?;
                    return to_stack(host, &stack).ok_or(());
                }
            }
            Err(())
        })
        .ok()
    }

    fn attack(&mut self, pos: Pos, tool: &str) -> bool {
        // A blow as the tool would strike: a sword hits hardest, as in CC.
        let damage = match tool.rsplit(':').next().unwrap_or(tool) {
            t if t.starts_with("netherite") && t.ends_with("_sword") => 8.0,
            t if t.starts_with("diamond") && t.ends_with("_sword") => 7.0,
            t if t.ends_with("_sword") => 6.0,
            t if t.ends_with("_axe") => 7.0,
            _ => 3.0,
        };
        let [x, y, z] = pos.map(f64::from);
        let Some(found) = self.level.entities_in(&*self.host, [x, y, z], [x + 1.0, y + 1.0, z + 1.0]) else {
            return false;
        };
        for e in found {
            let kind = e.kind(&*self.host).map(|k| k.id(&*self.host)).unwrap_or_default();
            if matches!(kind.as_str(), "minecraft:item" | "minecraft:experience_orb" | "minecraft:arrow") {
                continue;
            }
            if e.hurt(self.host, "minecraft:generic", damage, None, None) == Some(true) {
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn fuel_follows_burn_time() {
        assert_eq!(super::fuel_points("minecraft:coal"), Some(80));
        assert_eq!(super::fuel_points("minecraft:oak_planks"), Some(15));
        assert_eq!(super::fuel_points("minecraft:stone"), None);
    }
}
