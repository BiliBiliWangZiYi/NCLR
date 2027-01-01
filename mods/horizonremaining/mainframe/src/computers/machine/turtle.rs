// From wasmCraft 0.3.1 (Copyright 2026 botbehavior, Apache-2.0), changed for Mainframe: see NOTICE.
//! A turtle's body: where it is, which way it faces, its fuel and its 16 slots, and every `turtle` method.
//!
//! The rules live here; the game supplies the world through [`TurtleWorld`]. Results follow CC: most
//! actions return `true`, or `false` and a reason, rather than raising an error.

use crate::computers::abi::Value;

pub type Pos = [i32; 3];

/// The turtle methods [`Turtle::query`] answers.
pub const QUERIES: &[&str] = &[
    "select", "getSelectedSlot", "getItemCount", "getItemSpace", "getItemDetail", "getFuelLevel", "getFuelLimit",
    "getEquippedLeft", "getEquippedRight", "getPosition", "getFacing", "getSpeed", "getProcessor", "getAnchor",
];

pub fn is_query(method: &str) -> bool {
    QUERIES.contains(&method)
}

/// How many ticks a turtle action takes at the usual speed before the program carries on: the moves, turns
/// and block work that animate take 8, as in CC; the rest (inventory, queries) finish at once.
pub fn action_ticks(method: &str) -> u64 {
    match method {
        "forward" | "back" | "up" | "down" | "turnLeft" | "turnRight" | "dig" | "digUp" | "digDown" | "place"
        | "placeUp" | "placeDown" | "attack" | "attackUp" | "attackDown" | "suck" | "suckUp" | "suckDown"
        | "drop" | "dropUp" | "dropDown" => 8,
        _ => 0,
    }
}

pub const DIAMOND_PROCESSOR: &str = "mainframe:diamond_processor";
pub const NETHERITE_PROCESSOR: &str = "mainframe:netherite_processor";

/// How many times faster than usual a turtle is with this item as its processor, if it is one.
pub fn processor(item: &str) -> Option<u64> {
    match item {
        DIAMOND_PROCESSOR => Some(2),
        NETHERITE_PROCESSOR => Some(4),
        _ => None,
    }
}

/// Inside a turtle that is on, it keeps the chunk the turtle is in loaded.
pub const CHUNK_ANCHOR: &str = "mainframe:chunk_anchor";

/// The default fuel limit, as in CC.
pub const FUEL_LIMIT: u32 = 20_000;
pub const SLOTS: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Facing {
    North,
    East,
    South,
    West,
}

impl Facing {
    pub fn offset(self) -> Pos {
        match self {
            Facing::North => [0, 0, -1],
            Facing::East => [1, 0, 0],
            Facing::South => [0, 0, 1],
            Facing::West => [-1, 0, 0],
        }
    }
    pub fn left(self) -> Self {
        match self {
            Facing::North => Facing::West,
            Facing::West => Facing::South,
            Facing::South => Facing::East,
            Facing::East => Facing::North,
        }
    }
    pub fn right(self) -> Self {
        self.left().left().left()
    }
    pub fn name(self) -> &'static str {
        match self {
            Facing::North => "north",
            Facing::East => "east",
            Facing::South => "south",
            Facing::West => "west",
        }
    }
    pub fn from_name(s: &str) -> Option<Self> {
        Some(match s {
            "north" => Facing::North,
            "east" => Facing::East,
            "south" => Facing::South,
            "west" => Facing::West,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    Front,
    Up,
    Down,
}

fn add(a: Pos, b: Pos) -> Pos {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stack {
    pub item: String,
    pub count: u32,
    /// The item's maximum stack size.
    pub max: u32,
    pub components: mod_api::Compound,
}

impl Stack {
    pub fn new(item: String, count: u32, max: u32) -> Self {
        Self { item, count, max, components: mod_api::Compound::new() }
    }

    pub(crate) fn same_item(&self, other: &Self) -> bool {
        self.item == other.item && self.components == other.components
    }
}

/// A block, as `turtle.inspect` reports it.
#[derive(Clone, Debug, PartialEq)]
pub struct BlockInfo {
    pub name: String,
    /// Block state properties.
    pub state: Vec<(String, Value)>,
    pub tags: Vec<String>,
    /// Water, lava: not solid for `detect`, passable for movement.
    pub fluid: bool,
}

/// What the game provides for a turtle at `pos`. Positions are block coordinates.
pub trait TurtleWorld {
    /// The block at `pos`, or `None` for air.
    fn block(&self, pos: Pos) -> Option<BlockInfo>;
    /// Break the block at `pos` as `tool` (an item id) would; its drops.
    fn dig(&mut self, pos: Pos, tool: &str) -> Result<Vec<Stack>, String>;
    /// Place `item` at `pos`, from a turtle at `from`.
    fn place(&mut self, pos: Pos, from: Pos, item: &str) -> Result<(), String>;
    /// Move the turtle's own block from `from` to `to`; `to` is free (air or fluid).
    fn move_turtle(&mut self, from: Pos, to: Pos) -> Result<(), String>;
    /// Fuel points one of `item` gives, if it burns.
    fn fuel_value(&self, item: &str) -> Option<u32>;
    /// Put `stack` into the inventory at `pos`, or drop it in the world from `from`. What didn't fit.
    fn insert(&mut self, pos: Pos, from: Pos, stack: Stack) -> Option<Stack>;
    /// Take up to `limit` items from the inventory at `pos`, for a turtle at `from`: the first there are, or the first `item`s.
    fn extract(&mut self, pos: Pos, from: Pos, limit: u32, item: Option<&str>) -> Option<Stack>;
    /// What the inventory at `pos` holds, place by place: item IDs and counts. `None` without one.
    fn contents(&mut self, pos: Pos, from: Pos) -> Option<Vec<(String, u32)>>;
    /// Attack whatever is at `pos` with `tool`; whether anything was hit.
    fn attack(&mut self, pos: Pos, tool: &str) -> bool;
    /// A crafting table's answer for a 3x3 grid (row-major): the output and what stays in each slot
    /// after one craft, or `None` for no recipe.
    fn craft(&mut self, grid: &[Option<Stack>; 9]) -> Option<(Stack, [Option<Stack>; 9])>;
}

#[derive(Clone, Debug)]
pub struct Turtle {
    pub pos: Pos,
    pub facing: Facing,
    pub fuel: u32,
    pub fuel_limit: u32,
    pub slots: [Option<Stack>; SLOTS],
    pub selected: usize,
    /// The tools (upgrades) on its left and right: a pickaxe, axe, shovel, hoe or sword, a wireless
    /// modem, a crafting table.
    pub left: Option<Stack>,
    pub right: Option<Stack>,
    /// What makes it faster: see [`processor`].
    pub processor: Option<Stack>,
    /// What keeps it working with no player near: a [`CHUNK_ANCHOR`].
    pub anchor: Option<Stack>,
    /// How many ticks its last action takes.
    pub busy: u64,
}

/// What an equipped item makes a turtle able to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Upgrade {
    /// Digs (pickaxe, axe, shovel, hoe), and attacks.
    Dig,
    /// Attacks, and digs what a sword breaks.
    Sword,
    Modem,
    Crafting,
    /// A peripheral of another mod: see [`crate::computers::addon::PeripheralType`].
    Peripheral,
}

pub fn upgrade(item: &str) -> Option<Upgrade> {
    let path = item.rsplit(':').next().unwrap_or(item);
    if ["_pickaxe", "_axe", "_shovel", "_hoe"].iter().any(|t| path.ends_with(t)) {
        Some(Upgrade::Dig)
    } else if path.ends_with("_sword") {
        Some(Upgrade::Sword)
    } else if item == "mainframe:wireless_modem" {
        Some(Upgrade::Modem)
    } else if item == "minecraft:crafting_table" {
        Some(Upgrade::Crafting)
    } else if crate::computers::peripheral::upgrade(item).is_some() {
        Some(Upgrade::Peripheral)
    } else {
        None
    }
}

/// What a turtle wears.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Left,
    Right,
    Processor,
    Anchor,
}

/// What holds an item, for [`transfer`]: a slot takes anything, a turtle's side one tool or modem, and the
/// places of its processor and its anchor one of those.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holder {
    Slot,
    Side,
    Processor,
    Anchor,
}

/// Move what `from` holds, or one of it, to `to`, as a player dragging it would: onto the same item it adds up,
/// and onto another they change places. `kinds` says what each of the two is. Nothing changes on an error.
pub fn transfer(from: &mut Option<Stack>, to: &mut Option<Stack>, kinds: [Holder; 2], one: bool) -> Result<(), &'static str> {
    let moved = from.clone().ok_or("There's nothing there now")?;
    let wanted = if one { 1 } else { moved.count };
    let fits = |s: &Stack, holder: Holder| match holder {
        Holder::Slot => true,
        Holder::Side => upgrade(&s.item).is_some(),
        Holder::Processor => processor(&s.item).is_some(),
        Holder::Anchor => s.item == CHUNK_ANCHOR,
    };
    if !fits(&moved, kinds[1]) {
        return Err(match kinds[1] {
            Holder::Processor => "That isn't a processor",
            Holder::Anchor => "That isn't a chunk anchor",
            _ => "A turtle can't put that on",
        });
    }
    let most = |s: &Stack, holder: Holder| if holder == Holder::Slot { s.max } else { 1 };
    let there = match to {
        Some(there) if !there.same_item(&moved) => {
            if wanted < moved.count || moved.count > most(&moved, kinds[1]) {
                return Err("Something else is there");
            }
            if !fits(there, kinds[0]) || there.count > most(there, kinds[0]) {
                return Err("They can't change places");
            }
            std::mem::swap(from, to);
            return Ok(());
        }
        Some(there) => there.count,
        None => 0,
    };
    let count = wanted.min(most(&moved, kinds[1]).saturating_sub(there));
    if count == 0 {
        return Err("There's no more room there");
    }
    *from = (moved.count > count).then(|| Stack { count: moved.count - count, ..moved.clone() });
    *to = Some(Stack { count: there + count, ..moved });
    Ok(())
}

fn detail_of(s: &Stack) -> Value {
    Value::Table(vec![
        (Value::str("name"), Value::from(s.item.clone())),
        (Value::str("count"), Value::from(s.count)),
    ])
}

fn ok() -> Result<Vec<Value>, String> {
    Ok(vec![Value::Bool(true)])
}
fn fail(reason: &str) -> Result<Vec<Value>, String> {
    Ok(vec![Value::Bool(false), Value::str(reason)])
}

impl Turtle {
    pub fn new(pos: Pos, facing: Facing) -> Self {
        Turtle {
            pos,
            facing,
            fuel: 0,
            fuel_limit: FUEL_LIMIT,
            slots: Default::default(),
            selected: 0,
            left: None,
            right: None,
            processor: None,
            anchor: None,
            busy: 0,
        }
    }

    /// Whether something it wears keeps its chunk loaded while it's on.
    pub fn keeps_loaded(&self) -> bool {
        let worn = [&self.left, &self.right].into_iter().flatten();
        self.anchor.is_some() || worn.filter_map(|s| crate::computers::peripheral::upgrade(&s.item)).any(|p| p.keeps_loaded())
    }

    /// How many times faster than usual it is.
    pub fn times(&self) -> u64 {
        self.processor.as_ref().and_then(|s| processor(&s.item)).unwrap_or(1)
    }

    /// Settle how long the action it just did takes. One that failed takes no time, so a program that tries
    /// things isn't held up.
    fn settle(&mut self, method: &str, result: &Result<Vec<Value>, String>) {
        let done = matches!(result, Ok(values) if values.first() == Some(&Value::Bool(true)));
        self.busy = if done { action_ticks(method) / self.times() } else { 0 };
    }

    fn target(&self, dir: Dir) -> Pos {
        match dir {
            Dir::Front => add(self.pos, self.facing.offset()),
            Dir::Up => add(self.pos, [0, 1, 0]),
            Dir::Down => add(self.pos, [0, -1, 0]),
        }
    }

    /// Put a stack into the slots, starting at the selected one. What didn't fit.
    pub fn store(&mut self, mut stack: Stack) -> Option<Stack> {
        let order: Vec<usize> = (self.selected..SLOTS).chain(0..self.selected).collect();
        for &i in &order {
            if let Some(s) = &mut self.slots[i]
                && s.same_item(&stack)
                && s.count < s.max
            {
                let moved = stack.count.min(s.max - s.count);
                s.count += moved;
                stack.count -= moved;
                if stack.count == 0 {
                    return None;
                }
            }
        }
        for &i in &order {
            if self.slots[i].is_none() {
                let moved = stack.count.min(stack.max);
                self.slots[i] = Some(Stack {
                    count: moved,
                    ..stack.clone()
                });
                stack.count -= moved;
                if stack.count == 0 {
                    return None;
                }
            }
        }
        Some(stack)
    }

    fn slot_arg(&self, args: &[Value], i: usize) -> Result<usize, String> {
        match args.get(i) {
            None | Some(Value::Nil) => Ok(self.selected),
            Some(Value::Number(n)) => {
                let s = *n as i64;
                if (1..=SLOTS as i64).contains(&s) {
                    Ok(s as usize - 1)
                } else {
                    Err(format!("Slot number {s} out of range"))
                }
            }
            _ => Err(format!("bad argument #{} (number expected)", i + 1)),
        }
    }

    fn count_arg(args: &[Value], i: usize, default: u32) -> Result<u32, String> {
        match args.get(i) {
            None | Some(Value::Nil) => Ok(default),
            Some(Value::Number(n)) if (0.0..=64.0).contains(n) => Ok(*n as u32),
            Some(Value::Number(_)) => Err("Item count out of range".into()),
            _ => Err(format!("bad argument #{} (number expected)", i + 1)),
        }
    }

    fn go(&mut self, world: &mut dyn TurtleWorld, dir: Option<Dir>, back: bool) -> Result<Vec<Value>, String> {
        let to = match (dir, back) {
            (_, true) => add(self.pos, {
                let o = self.facing.offset();
                [-o[0], -o[1], -o[2]]
            }),
            (Some(d), false) => self.target(d),
            (None, false) => unreachable!(),
        };
        if self.fuel == 0 {
            return fail("Out of fuel");
        }
        if let Some(b) = world.block(to)
            && !b.fluid
        {
            return fail("Movement obstructed");
        }
        if let Err(e) = world.move_turtle(self.pos, to) {
            return fail(&e);
        }
        self.pos = to;
        self.fuel -= 1;
        ok()
    }

    /// The tool for a job: the side asked for (`"left"`/`"right"`), else the first that does it.
    fn tool(&self, side: Option<&Value>, ok: impl Fn(Upgrade) -> bool) -> Result<Option<String>, String> {
        let pick = |s: &Option<Stack>| s.as_ref().filter(|t| upgrade(&t.item).is_some_and(&ok)).map(|t| t.item.clone());
        match side.and_then(Value::as_str) {
            Some("left") => Ok(pick(&self.left)),
            Some("right") => Ok(pick(&self.right)),
            Some(other) => Err(format!("Invalid side '{other}'")),
            None => Ok(pick(&self.left).or_else(|| pick(&self.right))),
        }
    }

    /// The equipped items, as their names (for the game to show modems as peripherals).
    pub fn equipped(&self, side: &str) -> Option<&Stack> {
        match side {
            "left" => self.left.as_ref(),
            "right" => self.right.as_ref(),
            _ => None,
        }
    }

    fn equip(&mut self, part: Part) -> Result<Vec<Value>, String> {
        let selected = self.slots[self.selected].clone();
        if let Some(s) = &selected
            && !match part {
                Part::Processor => processor(&s.item).is_some(),
                Part::Anchor => s.item == CHUNK_ANCHOR,
                Part::Left | Part::Right => upgrade(&s.item).is_some(),
            }
        {
            return fail("Not a valid upgrade");
        }
        let new = selected.map(|s| Stack { count: 1, ..s });
        if new.is_some() {
            self.take(self.selected, 1);
        }
        let old = std::mem::replace(self.part(part), new);
        if let Some(old) = old
            && let Some(rest) = self.store(old)
        {
            // No room to put the old one: put everything back as it was.
            let new = std::mem::replace(self.part(part), Some(rest));
            if let Some(n) = new {
                let _ = self.store(n);
            }
            return fail("No space for the old upgrade");
        }
        ok()
    }

    fn part(&mut self, part: Part) -> &mut Option<Stack> {
        match part {
            Part::Left => &mut self.left,
            Part::Right => &mut self.right,
            Part::Processor => &mut self.processor,
            Part::Anchor => &mut self.anchor,
        }
    }

    /// The 3x3 crafting grid: slots 1-3, 5-7 and 9-11. The other slots must be empty.
    const GRID: [usize; 9] = [0, 1, 2, 4, 5, 6, 8, 9, 10];

    fn craft(&mut self, world: &mut dyn TurtleWorld, args: &[Value]) -> Result<Vec<Value>, String> {
        if self.tool(None, |u| u == Upgrade::Crafting)?.is_none() {
            return Err("No crafting table to craft with".into());
        }
        let limit = Self::count_arg(args, 0, 64)?;
        if (0..SLOTS).any(|i| !Self::GRID.contains(&i) && self.slots[i].is_some()) {
            return fail("Items outside the crafting grid");
        }
        let mut made = 0;
        let mut crafted_any = false;
        while made < limit.max(1) {
            let grid: [Option<Stack>; 9] = std::array::from_fn(|i| self.slots[Self::GRID[i]].clone());
            if grid.iter().all(Option::is_none) {
                break;
            }
            let Some((output, rest)) = world.craft(&grid) else {
                break;
            };
            if limit == 0 {
                return ok();
            }
            for (i, r) in rest.into_iter().enumerate() {
                self.slots[Self::GRID[i]] = r;
            }
            made += output.count;
            crafted_any = true;
            if let Some(left) = self.store(output) {
                // No room: it goes back for the next craft.
                let _ = left;
                break;
            }
        }
        if crafted_any { ok() } else { fail("No matching recipes") }
    }

    fn dig(&mut self, world: &mut dyn TurtleWorld, dir: Dir, args: &[Value]) -> Result<Vec<Value>, String> {
        let Some(tool) = self.tool(args.first(), |u| matches!(u, Upgrade::Dig | Upgrade::Sword))? else {
            return fail("No tool to dig with");
        };
        let at = self.target(dir);
        match world.block(at) {
            None => return fail("Nothing to dig here"),
            Some(b) if b.fluid => return fail("Nothing to dig here"),
            Some(_) => {}
        }
        match world.dig(at, &tool) {
            Ok(drops) => {
                for stack in drops {
                    if let Some(rest) = self.store(stack) {
                        let _ = world.insert(self.pos, self.pos, rest);
                    }
                }
                ok()
            }
            Err(e) => fail(&e),
        }
    }

    fn place(&mut self, world: &mut dyn TurtleWorld, dir: Dir) -> Result<Vec<Value>, String> {
        let Some(stack) = self.slots[self.selected].clone() else {
            return fail("No items to place");
        };
        let at = self.target(dir);
        if world.block(at).is_some_and(|b| !b.fluid) {
            return fail("Cannot place block here");
        }
        if let Err(e) = world.place(at, self.pos, &stack.item) {
            return fail(&e);
        }
        self.take(self.selected, 1);
        ok()
    }

    fn take(&mut self, slot: usize, n: u32) -> Option<Stack> {
        let s = self.slots[slot].as_mut()?;
        let n = n.min(s.count);
        s.count -= n;
        let taken = Stack {
            count: n,
            ..s.clone()
        };
        if s.count == 0 {
            self.slots[slot] = None;
        }
        (n > 0).then_some(taken)
    }

    fn inspect(&self, world: &dyn TurtleWorld, dir: Dir) -> Result<Vec<Value>, String> {
        match world.block(self.target(dir)) {
            Some(b) => Ok(vec![
                Value::Bool(true),
                Value::Table(vec![
                    (Value::str("name"), Value::from(b.name)),
                    (
                        Value::str("state"),
                        Value::Table(b.state.into_iter().map(|(k, v)| (Value::from(k), v)).collect()),
                    ),
                    (
                        Value::str("tags"),
                        Value::Table(b.tags.into_iter().map(|t| (Value::from(t), Value::Bool(true))).collect()),
                    ),
                ]),
            ]),
            None => fail("No block to inspect"),
        }
    }

    fn compare(&self, world: &dyn TurtleWorld, dir: Dir) -> Vec<Value> {
        let block = world.block(self.target(dir)).filter(|b| !b.fluid);
        let item = self.slots[self.selected].as_ref();
        vec![Value::Bool(match (block, item) {
            (None, None) => true,
            (Some(b), Some(s)) => b.name == s.item,
            _ => false,
        })]
    }

    fn drop_items(&mut self, world: &mut dyn TurtleWorld, dir: Dir, args: &[Value]) -> Result<Vec<Value>, String> {
        let n = Self::count_arg(args, 0, 64)?;
        let Some(stack) = self.take(self.selected, n) else {
            return fail("No items to drop");
        };
        if let Some(rest) = world.insert(self.target(dir), self.pos, stack) {
            let _ = self.store(rest);
            return fail("No space for items");
        }
        ok()
    }

    fn suck(&mut self, world: &mut dyn TurtleWorld, dir: Dir, args: &[Value]) -> Result<Vec<Value>, String> {
        let n = Self::count_arg(args, 0, 64)?;
        let item = match args.get(1) {
            None | Some(Value::Nil) => None,
            Some(Value::String(name)) => {
                let name = String::from_utf8_lossy(name);
                Some(if name.contains(':') { name.into_owned() } else { format!("minecraft:{name}") })
            }
            _ => return Err("bad argument #2 (string expected)".into()),
        };
        let Some(stack) = world.extract(self.target(dir), self.pos, n, item.as_deref()) else {
            return fail("No items to take");
        };
        if let Some(rest) = self.store(stack) {
            let _ = world.insert(self.target(dir), self.pos, rest);
        }
        ok()
    }

    /// What the container there holds: a list of `name` and `count`, one for each kind of item, in the order they lie.
    fn peek(&self, world: &mut dyn TurtleWorld, dir: Dir) -> Result<Vec<Value>, String> {
        let Some(places) = world.contents(self.target(dir), self.pos) else {
            return Ok(vec![Value::Nil, Value::str("No container there")]);
        };
        let mut all: Vec<(String, u32)> = Vec::new();
        for (item, count) in places {
            match all.iter_mut().find(|(name, _)| *name == item) {
                Some((_, n)) => *n += count,
                None => all.push((item, count)),
            }
        }
        let one = |(i, (item, count)): (usize, (String, u32))| {
            let detail = vec![(Value::str("name"), Value::from(item)), (Value::str("count"), Value::from(count))];
            (Value::from(i as u32 + 1), Value::Table(detail))
        };
        Ok(vec![Value::Table(all.into_iter().enumerate().map(one).collect())])
    }

    fn refuel(&mut self, world: &mut dyn TurtleWorld, args: &[Value]) -> Result<Vec<Value>, String> {
        let Some(stack) = self.slots[self.selected].clone() else {
            return fail("No items to combust");
        };
        let Some(per) = world.fuel_value(&stack.item) else {
            return fail("Items not combustible");
        };
        let limit = Self::count_arg(args, 0, stack.count)?;
        if limit == 0 {
            return ok();
        }
        let room = self.fuel_limit.saturating_sub(self.fuel);
        let n = limit.min(stack.count).min(room.div_ceil(per.max(1)).max(1));
        self.take(self.selected, n);
        // A bucket of lava leaves the bucket, as in the furnace.
        if stack.item == "minecraft:lava_bucket" {
            let _ = self.store(Stack::new("minecraft:bucket".into(), n, 16));
        }
        self.fuel = (self.fuel + per * n).min(self.fuel_limit);
        ok()
    }

    fn detail(&self, slot: usize) -> Value {
        self.slots[slot].as_ref().map_or(Value::Nil, detail_of)
    }

    /// Run a `turtle` method.
    /// Answer a question about the turtle that needs no world: its selected slot, items, fuel and
    /// tools. The computer asks these from its own thread, so they answer at once, as in CC; they
    /// leave the items alone, which the turtle's block container also changes between ticks.
    pub fn query(&mut self, method: &str, args: &[Value]) -> Option<Result<Vec<Value>, String>> {
        is_query(method).then(|| self.answer(method, args))
    }

    fn answer(&mut self, method: &str, args: &[Value]) -> Result<Vec<Value>, String> {
        match method {
            "getEquippedLeft" => Ok(vec![self.left.as_ref().map_or(Value::Nil, detail_of)]),
            "getEquippedRight" => Ok(vec![self.right.as_ref().map_or(Value::Nil, detail_of)]),
            "select" => {
                if args.first().is_none() {
                    return Err("bad argument #1 (number expected)".into());
                }
                self.selected = self.slot_arg(args, 0)?;
                ok()
            }
            "getSelectedSlot" => Ok(vec![Value::from(self.selected + 1)]),
            "getItemCount" => {
                let s = self.slot_arg(args, 0)?;
                Ok(vec![Value::from(self.slots[s].as_ref().map_or(0, |s| s.count))])
            }
            "getItemSpace" => {
                let s = self.slot_arg(args, 0)?;
                Ok(vec![Value::from(self.slots[s].as_ref().map_or(64, |s| s.max - s.count))])
            }
            "getItemDetail" => {
                let s = self.slot_arg(args, 0)?;
                Ok(vec![self.detail(s)])
            }
            "getFuelLevel" => Ok(vec![Value::from(self.fuel)]),
            "getFuelLimit" => Ok(vec![Value::from(self.fuel_limit)]),
            // wasmCraft: the server knows where a turtle is, so programs needn't track it or use GPS.
            "getPosition" => Ok(self.pos.iter().map(|&c| Value::from(c)).collect()),
            "getFacing" => Ok(vec![Value::str(self.facing.name())]),
            // wasmCraft: how many times faster than usual it is, and what makes it so.
            "getSpeed" => Ok(vec![Value::from(self.times() as u32)]),
            "getProcessor" => Ok(vec![self.processor.as_ref().map_or(Value::Nil, detail_of)]),
            "getAnchor" => Ok(vec![self.anchor.as_ref().map_or(Value::Nil, detail_of)]),
            _ => Err(format!("No such method {method}")),
        }
    }

    pub fn call(&mut self, world: &mut dyn TurtleWorld, method: &str, args: &[Value]) -> Result<Vec<Value>, String> {
        if let Some(reply) = self.query(method, args) {
            return reply;
        }
        let result = self.act(world, method, args);
        self.settle(method, &result);
        result
    }

    fn act(&mut self, world: &mut dyn TurtleWorld, method: &str, args: &[Value]) -> Result<Vec<Value>, String> {
        use Dir::*;
        match method {
            "forward" => self.go(world, Some(Front), false),
            "back" => self.go(world, None, true),
            "up" => self.go(world, Some(Up), false),
            "down" => self.go(world, Some(Down), false),
            "turnLeft" => {
                self.facing = self.facing.left();
                ok()
            }
            "turnRight" => {
                self.facing = self.facing.right();
                ok()
            }
            "dig" => self.dig(world, Front, args),
            "digUp" => self.dig(world, Up, args),
            "digDown" => self.dig(world, Down, args),
            "craft" => self.craft(world, args),
            "equipLeft" => self.equip(Part::Left),
            "equipRight" => self.equip(Part::Right),
            "equipProcessor" => self.equip(Part::Processor),
            "equipAnchor" => self.equip(Part::Anchor),
            "place" => self.place(world, Front),
            "placeUp" => self.place(world, Up),
            "placeDown" => self.place(world, Down),
            "detect" | "detectUp" | "detectDown" => {
                let d = match method {
                    "detectUp" => Up,
                    "detectDown" => Down,
                    _ => Front,
                };
                Ok(vec![Value::Bool(world.block(self.target(d)).is_some_and(|b| !b.fluid))])
            }
            "inspect" => self.inspect(world, Front),
            "inspectUp" => self.inspect(world, Up),
            "inspectDown" => self.inspect(world, Down),
            "compare" => Ok(self.compare(world, Front)),
            "compareUp" => Ok(self.compare(world, Up)),
            "compareDown" => Ok(self.compare(world, Down)),
            "compareTo" => {
                let other = self.slot_arg(args, 0)?;
                let a = self.slots[self.selected].as_ref();
                let b = self.slots[other].as_ref();
                Ok(vec![Value::Bool(match (a, b) { (Some(a), Some(b)) => a.same_item(b), _ => a.is_none() && b.is_none() })])
            }
            "drop" => self.drop_items(world, Front, args),
            "dropUp" => self.drop_items(world, Up, args),
            "dropDown" => self.drop_items(world, Down, args),
            "suck" => self.suck(world, Front, args),
            "suckUp" => self.suck(world, Up, args),
            "suckDown" => self.suck(world, Down, args),
            "peek" => self.peek(world, Front),
            "peekUp" => self.peek(world, Up),
            "peekDown" => self.peek(world, Down),
            "refuel" => self.refuel(world, args),
            "transferTo" => {
                let to = self.slot_arg(args, 0)?;
                let n = Self::count_arg(args, 1, 64)?;
                let Some(src) = self.slots[self.selected].clone() else {
                    return fail("No items to transfer");
                };
                let room = match &self.slots[to] {
                    None => src.max,
                    Some(d) if d.same_item(&src) => d.max.saturating_sub(d.count),
                    Some(_) => 0,
                };
                let moved = n.min(src.count).min(room);
                if moved == 0 {
                    return fail("No space for items");
                }
                self.take(self.selected, moved);
                match &mut self.slots[to] {
                    Some(d) => d.count += moved,
                    None => self.slots[to] = Some(Stack { count: moved, ..src }),
                }
                ok()
            }
            "attack" | "attackUp" | "attackDown" => {
                let d = match method {
                    "attackUp" => Up,
                    "attackDown" => Down,
                    _ => Front,
                };
                // A sword if it has one, else any digging tool.
                let tool = match self.tool(args.first(), |u| u == Upgrade::Sword)? {
                    Some(t) => Some(t),
                    None => self.tool(args.first(), |u| u == Upgrade::Dig)?,
                };
                let Some(tool) = tool else {
                    return fail("No tool to attack with");
                };
                if world.attack(self.target(d), &tool) {
                    ok()
                } else {
                    fail("Nothing to attack here")
                }
            }
            _ => Err(format!("No such method {method}")),
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::collections::HashMap;

    /// A world of named blocks, for testing turtle rules.
    #[derive(Default)]
    pub struct Grid {
        pub blocks: HashMap<Pos, String>,
        pub chest: Vec<Stack>,
        pub chest_at: Option<Pos>,
        pub dropped: Vec<Stack>,
    }

    impl TurtleWorld for Grid {
        fn block(&self, pos: Pos) -> Option<BlockInfo> {
            self.blocks.get(&pos).map(|n| BlockInfo {
                name: n.clone(),
                state: vec![],
                tags: vec![],
                fluid: n == "minecraft:water",
            })
        }
        fn dig(&mut self, pos: Pos, _: &str) -> Result<Vec<Stack>, String> {
            if self.blocks.get(&pos).map(String::as_str) == Some("minecraft:bedrock") {
                return Err("Cannot break unbreakable block".into());
            }
            let name = self.blocks.remove(&pos).unwrap();
            let item = if name == "minecraft:stone" { "minecraft:cobblestone".into() } else { name };
            Ok(vec![Stack::new(item, 1, 64)])
        }
        fn place(&mut self, pos: Pos, _: Pos, item: &str) -> Result<(), String> {
            self.blocks.insert(pos, item.to_string());
            Ok(())
        }
        fn move_turtle(&mut self, _: Pos, _: Pos) -> Result<(), String> {
            Ok(())
        }
        fn fuel_value(&self, item: &str) -> Option<u32> {
            match item {
                "minecraft:coal" => Some(80),
                "minecraft:lava_bucket" => Some(1000),
                _ => None,
            }
        }
        fn insert(&mut self, pos: Pos, _: Pos, stack: Stack) -> Option<Stack> {
            if Some(pos) == self.chest_at {
                self.chest.push(stack);
            } else {
                self.dropped.push(stack);
            }
            None
        }
        fn contents(&mut self, pos: Pos, _: Pos) -> Option<Vec<(String, u32)>> {
            (Some(pos) == self.chest_at).then(|| self.chest.iter().map(|s| (s.item.clone(), s.count)).collect())
        }
        fn extract(&mut self, pos: Pos, _: Pos, limit: u32, item: Option<&str>) -> Option<Stack> {
            if Some(pos) != self.chest_at {
                return None;
            }
            let at = self.chest.iter().position(|s| item.is_none_or(|item| s.item == item))?;
            let mut s = self.chest.remove(at);
            if s.count > limit {
                let rest = Stack { count: s.count - limit, ..s.clone() };
                self.chest.insert(at, rest);
                s.count = limit;
            }
            Some(s)
        }
        fn attack(&mut self, _: Pos, _: &str) -> bool {
            false
        }
        fn craft(&mut self, grid: &[Option<Stack>; 9]) -> Option<(Stack, [Option<Stack>; 9])> {
            // One recipe: a log anywhere alone makes 4 planks.
            let filled: Vec<_> = grid.iter().flatten().collect();
            if filled.len() != 1 || filled[0].item != "minecraft:oak_log" {
                return None;
            }
            let rest = std::array::from_fn(|i| {
                grid[i].clone().and_then(|s| (s.count > 1).then(|| Stack { count: s.count - 1, ..s }))
            });
            Some((Stack::new("minecraft:oak_planks".into(), 4, 64), rest))
        }
    }

    fn coal(n: u32) -> Stack {
        Stack::new("minecraft:coal".into(), n, 64)
    }
    fn t(b: bool) -> Value {
        Value::Bool(b)
    }

    #[test]
    fn moves_need_fuel_and_room() {
        let mut g = Grid::default();
        let mut tu = Turtle::new([0, 0, 0], Facing::North);
        assert_eq!(tu.call(&mut g, "forward", &[]).unwrap(), vec![t(false), Value::str("Out of fuel")]);
        tu.slots[0] = Some(coal(2));
        tu.call(&mut g, "refuel", &[Value::from(1)]).unwrap();
        assert_eq!(tu.fuel, 80);
        assert_eq!(tu.slots[0].as_ref().unwrap().count, 1);
        assert_eq!(tu.call(&mut g, "forward", &[]).unwrap(), vec![t(true)]);
        assert_eq!(tu.pos, [0, 0, -1]);
        g.blocks.insert([0, 0, -2], "minecraft:stone".into());
        assert_eq!(
            tu.call(&mut g, "forward", &[]).unwrap(),
            vec![t(false), Value::str("Movement obstructed")]
        );
        g.blocks.insert([0, 1, -1], "minecraft:water".into());
        assert_eq!(tu.call(&mut g, "up", &[]).unwrap(), vec![t(true)]);
        assert_eq!(tu.fuel, 78);
    }

    #[test]
    fn digs_into_slots_and_places_back() {
        let mut g = Grid::default();
        let mut tu = Turtle::new([0, 0, 0], Facing::East);
        g.blocks.insert([1, 0, 0], "minecraft:stone".into());
        assert_eq!(tu.call(&mut g, "dig", &[]).unwrap()[1], Value::str("No tool to dig with"));
        tu.left = Some(Stack::new("minecraft:diamond_pickaxe".into(), 1, 1));
        g.blocks.insert([1, 0, 0], "minecraft:stone".into());
        g.blocks.insert([0, -1, 0], "minecraft:bedrock".into());
        assert_eq!(tu.call(&mut g, "detect", &[]).unwrap(), vec![t(true)]);
        assert_eq!(tu.call(&mut g, "dig", &[]).unwrap(), vec![t(true)]);
        assert_eq!(tu.slots[0].as_ref().unwrap().item, "minecraft:cobblestone");
        assert_eq!(tu.call(&mut g, "dig", &[]).unwrap()[0], t(false));
        assert_eq!(tu.call(&mut g, "digDown", &[]).unwrap()[1], Value::str("Cannot break unbreakable block"));
        assert_eq!(tu.call(&mut g, "place", &[]).unwrap(), vec![t(true)]);
        assert_eq!(g.blocks[&[1, 0, 0]], "minecraft:cobblestone");
        assert!(tu.slots[0].is_none());
        assert_eq!(tu.call(&mut g, "place", &[]).unwrap()[1], Value::str("No items to place"));
    }

    #[test]
    fn inspects_and_compares() {
        let mut g = Grid::default();
        let mut tu = Turtle::new([0, 0, 0], Facing::South);
        g.blocks.insert([0, 0, 1], "minecraft:oak_log".into());
        let r = tu.call(&mut g, "inspect", &[]).unwrap();
        assert_eq!(r[1].field("name").and_then(Value::as_str), Some("minecraft:oak_log"));
        tu.slots[0] = Some(Stack::new("minecraft:oak_log".into(), 1, 64));
        assert_eq!(tu.call(&mut g, "compare", &[]).unwrap(), vec![t(true)]);
        assert_eq!(tu.call(&mut g, "compareUp", &[]).unwrap(), vec![t(false)]);
    }

    #[test]
    fn slots_stack_transfer_and_report() {
        let mut g = Grid::default();
        let mut tu = Turtle::new([0, 0, 0], Facing::North);
        assert!(tu.store(coal(100)).is_none());
        assert_eq!(tu.slots[0].as_ref().unwrap().count, 64);
        assert_eq!(tu.slots[1].as_ref().unwrap().count, 36);
        tu.call(&mut g, "select", &[Value::from(2)]).unwrap();
        tu.call(&mut g, "transferTo", &[Value::from(3), Value::from(10)]).unwrap();
        assert_eq!(tu.call(&mut g, "getItemCount", &[Value::from(3)]).unwrap(), vec![Value::from(10)]);
        assert_eq!(tu.call(&mut g, "getItemSpace", &[Value::from(1)]).unwrap(), vec![Value::from(0)]);
        let d = tu.call(&mut g, "getItemDetail", &[]).unwrap();
        assert_eq!(d[0].field("count").and_then(Value::as_number), Some(26.0));
        assert!(tu.call(&mut g, "select", &[Value::from(17)]).is_err());
    }

    #[test]
    fn drops_into_chests_and_sucks_back() {
        let mut g = Grid { chest_at: Some([0, 0, -1]), ..Default::default() };
        let mut tu = Turtle::new([0, 0, 0], Facing::North);
        tu.slots[0] = Some(coal(10));
        tu.call(&mut g, "drop", &[Value::from(4)]).unwrap();
        assert_eq!(g.chest, vec![coal(4)]);
        assert_eq!(tu.slots[0].as_ref().unwrap().count, 6);
        tu.call(&mut g, "suck", &[]).unwrap();
        assert_eq!(tu.slots[0].as_ref().unwrap().count, 10);
        assert_eq!(tu.call(&mut g, "suck", &[]).unwrap()[1], Value::str("No items to take"));
    }

    #[test]
    fn sees_what_a_chest_holds_and_takes_what_it_wants() {
        let stone = |n| Stack::new("minecraft:stone".into(), n, 64);
        let mut g = Grid { chest_at: Some([0, 0, -1]), chest: vec![stone(64), coal(5), stone(3)], ..Default::default() };
        let mut tu = Turtle::new([0, 0, 0], Facing::North);
        let kind = |i: u32, name: &str, n: u32| {
            (Value::from(i), Value::Table(vec![(Value::str("name"), Value::str(name)), (Value::str("count"), Value::from(n))]))
        };
        let seen = tu.call(&mut g, "peek", &[]).unwrap();
        assert_eq!(seen, vec![Value::Table(vec![kind(1, "minecraft:stone", 67), kind(2, "minecraft:coal", 5)])]);
        assert_eq!(tu.call(&mut g, "peekUp", &[]).unwrap()[0], Value::Nil);
        assert_eq!(tu.busy, 0, "looking takes no time");
        tu.call(&mut g, "suck", &[Value::from(3), Value::str("coal")]).unwrap();
        assert_eq!(tu.slots[0], Some(coal(3)));
        assert_eq!(g.chest, vec![stone(64), coal(2), stone(3)]);
        assert_eq!(tu.call(&mut g, "suck", &[Value::Nil, Value::str("minecraft:dirt")]).unwrap()[1], Value::str("No items to take"));
        assert!(tu.call(&mut g, "suck", &[Value::Nil, Value::from(1)]).is_err());
    }

    #[test]
    fn an_anchor_has_a_place_of_its_own() {
        let mut g = Grid::default();
        let mut tu = Turtle::new([0, 0, 0], Facing::North);
        tu.slots[0] = Some(Stack::new(CHUNK_ANCHOR.into(), 2, 16));
        assert_eq!(tu.call(&mut g, "equipProcessor", &[]).unwrap()[0], Value::Bool(false));
        assert_eq!(tu.call(&mut g, "equipAnchor", &[]).unwrap(), vec![Value::Bool(true)]);
        assert_eq!((tu.anchor.as_ref().unwrap().count, tu.slots[0].as_ref().unwrap().count), (1, 1));
        assert!(matches!(tu.call(&mut g, "getAnchor", &[]).unwrap()[0], Value::Table(_)));
        let mut from = Some(coal(1));
        assert_eq!(transfer(&mut from, &mut tu.anchor, [Holder::Slot, Holder::Anchor], false), Err("That isn't a chunk anchor"));
    }

    #[test]
    fn dragged_items_move_add_up_and_change_places() {
        let stack = |item: &str, count, max| Some(Stack::new(format!("minecraft:{item}"), count, max));
        let go = |mut a: Option<Stack>, mut b: Option<Stack>, worn, one| {
            let before = (a.clone(), b.clone());
            let done = transfer(&mut a, &mut b, worn, one);
            assert!(done.is_ok() || before == (a.clone(), b.clone()), "an error changes nothing");
            let count = |s: &Option<Stack>| s.as_ref().map_or(0, |s| s.count);
            assert_eq!(count(&a) + count(&b), count(&before.0) + count(&before.1), "none lost, none made");
            done.map(|()| (a, b))
        };
        use Holder::{Processor, Side, Slot};
        const BAGS: [Holder; 2] = [Slot, Slot];
        assert_eq!(go(stack("coal", 5, 64), None, BAGS, false), Ok((None, stack("coal", 5, 64))));
        assert_eq!(go(stack("coal", 5, 64), None, BAGS, true), Ok((stack("coal", 4, 64), stack("coal", 1, 64))));
        assert_eq!(go(stack("coal", 1, 64), None, BAGS, true), Ok((None, stack("coal", 1, 64))));
        assert_eq!(go(stack("coal", 40, 64), stack("coal", 60, 64), BAGS, false), Ok((stack("coal", 36, 64), stack("coal", 64, 64))));
        assert!(go(stack("coal", 1, 64), stack("coal", 64, 64), BAGS, false).is_err());
        assert_eq!(go(stack("coal", 5, 64), stack("dirt", 2, 64), BAGS, false), Ok((stack("dirt", 2, 64), stack("coal", 5, 64))));
        assert!(go(stack("coal", 5, 64), stack("dirt", 2, 64), BAGS, true).is_err());
        assert!(go(None, stack("dirt", 2, 64), BAGS, false).is_err());
        // A side of a turtle takes one tool.
        let pick = || stack("iron_pickaxe", 1, 1);
        assert!(go(stack("coal", 5, 64), None, [Slot, Side], false).is_err());
        assert_eq!(go(stack("crafting_table", 5, 64), None, [Slot, Side], false), Ok((stack("crafting_table", 4, 64), stack("crafting_table", 1, 64))));
        assert!(go(stack("crafting_table", 5, 64), pick(), [Slot, Side], false).is_err());
        assert_eq!(go(stack("iron_axe", 1, 1), pick(), [Slot, Side], false), Ok((pick(), stack("iron_axe", 1, 1))));
        assert!(go(pick(), stack("coal", 1, 64), [Side, Slot], false).is_err(), "coal can't be worn");
        assert!(go(pick(), stack("crafting_table", 2, 64), [Side, Slot], false).is_err());
        assert_eq!(go(pick(), None, [Side, Side], false), Ok((None, pick())));
        // And its processor's place, one processor.
        let chips = |n| Some(Stack::new(DIAMOND_PROCESSOR.into(), n, 16));
        assert_eq!(go(chips(3), None, [Slot, Processor], false), Ok((chips(2), chips(1))));
        assert!(go(pick(), None, [Slot, Processor], false).is_err());
        assert!(go(chips(1), None, [Slot, Side], false).is_err());
        // The same tool with other wear is another item.
        let mut used = pick().unwrap();
        used.components.insert("minecraft:damage".into(), mod_api::Tag::Int(15));
        assert_eq!(go(Some(used.clone()), pick(), BAGS, false), Ok((pick(), Some(used))));
    }

    #[test]
    fn equips_tools_and_swaps_them_back() {
        let mut g = Grid::default();
        let mut tu = Turtle::new([0, 0, 0], Facing::North);
        tu.slots[0] = Some(Stack::new("minecraft:diamond_pickaxe".into(), 1, 1));
        tu.slots[1] = Some(Stack::new("minecraft:dirt".into(), 5, 64));
        assert_eq!(tu.call(&mut g, "equipLeft", &[]).unwrap(), vec![t(true)]);
        assert!(tu.slots[0].is_none());
        let eq = tu.call(&mut g, "getEquippedLeft", &[]).unwrap();
        assert_eq!(eq[0].field("name").and_then(Value::as_str), Some("minecraft:diamond_pickaxe"));
        tu.selected = 1;
        assert_eq!(tu.call(&mut g, "equipLeft", &[]).unwrap()[1], Value::str("Not a valid upgrade"));
        // Unequip into an empty selected slot.
        tu.selected = 2;
        tu.call(&mut g, "equipLeft", &[]).unwrap();
        assert!(tu.left.is_none());
        assert_eq!(tu.slots[2].as_ref().unwrap().item, "minecraft:diamond_pickaxe");
        assert_eq!(upgrade("mainframe:wireless_modem"), Some(Upgrade::Modem));
        assert_eq!(upgrade("minecraft:iron_sword"), Some(Upgrade::Sword));
    }

    #[test]
    fn crafts_from_the_grid_with_a_table() {
        let mut g = Grid::default();
        let mut tu = Turtle::new([0, 0, 0], Facing::North);
        tu.slots[5] = Some(Stack::new("minecraft:oak_log".into(), 3, 64));
        assert!(tu.call(&mut g, "craft", &[]).is_err(), "no crafting table");
        tu.right = Some(Stack::new("minecraft:crafting_table".into(), 1, 64));
        tu.selected = 3;
        assert_eq!(tu.call(&mut g, "craft", &[Value::from(8)]).unwrap(), vec![t(true)]);
        assert_eq!(tu.slots[3].as_ref().unwrap().count, 8, "two crafts of 4 planks");
        assert_eq!(tu.slots[5].as_ref().unwrap().count, 1);
        tu.slots[15] = Some(Stack::new("minecraft:dirt".into(), 1, 64));
        assert_eq!(tu.call(&mut g, "craft", &[]).unwrap()[1], Value::str("Items outside the crafting grid"));
    }

    #[test]
    fn lava_refuels_and_keeps_the_bucket() {
        let mut g = Grid::default();
        let mut tu = Turtle::new([0, 0, 0], Facing::North);
        tu.slots[0] = Some(Stack::new("minecraft:lava_bucket".into(), 1, 1));
        tu.call(&mut g, "refuel", &[]).unwrap();
        assert_eq!(tu.fuel, 1000);
        assert_eq!(tu.slots[0].as_ref().unwrap().item, "minecraft:bucket");
    }
}
