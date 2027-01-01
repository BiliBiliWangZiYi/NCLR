//! What travels in an item pipe (`PipeTransportItems`), and what the wooden and emerald pipes pull.

use super::pipes::{At, pipe_at};
use super::{burst, mj, pipe_filters, pipe_suck};
use bc::power;
use bc::transport::connect::{Family, Material};
use bc::transport::extract;
use bc::transport::item_kinds::open;
use bc::transport::items::{Around, ItemPipe, NORMAL_SPEED, Out, Travelling};
use bc::{Direction, Stack};
use mod_api::*;
use rekkit_hooks::{Entity, Game, bridge, conduit, game, machine};
use std::cell::RefCell;

/// When the clients' picture of the items was taken.
const AT: &str = "at";
/// The game time of the pipe's last `doWork` (`SafeTimeTracker`), as a long.
const PULLED: &str = "pulled";

/// Whether the pipe has anything to do.
pub fn busy(nbt: &Compound) -> bool {
    nbt.contains_key(&"state".into()) || mj::load(nbt).stored > 0.0
}

/// Puts `stack` into the item pipe at `pos` through its face `from`; false if there is none.
pub fn enter(
    game: &mut Game,
    pos: [i32; 3],
    from: Direction,
    stack: Stack,
    speed: f32,
    color: Option<u8>,
) -> bool {
    if pipe_at(game, pos).is_none_or(|pipe| pipe.family != Family::Items) {
        return false;
    }
    let entered = game.native_with_mod_block_entity(pos, |entity| {
        let mut items: ItemPipe = machine::load(&entity.nbt).unwrap_or_default();
        items.enter(stack, from, speed);
        if let Some(item) = items.items.last_mut() {
            item.color = item.color.or(color);
        }
        machine::store(&mut entity.nbt, &items);
    });
    entered.is_some()
}

/// The pipe's neighbours, as an item in it sees them.
struct Beside<'a, 'g> {
    game: RefCell<&'a mut Game<'g>>,
    at: &'a At,
    filters: Vec<Option<Stack>>,
    roll: u64,
}

impl Around for Beside<'_, '_> {
    fn exits(&self) -> u8 {
        let out = Direction::ALL
            .into_iter()
            .filter(|&side| self.at.joins(side) && open(self.at.pipe, self.at.facing, side));
        out.fold(0, |all, side| all | side.bit())
    }

    fn accepts(&self, side: Direction, stack: &Stack) -> bool {
        if !self.at.joins(side) {
            return false;
        }
        let to = self.at.beside(side);
        let mut game = self.game.borrow_mut();
        match pipe_at(&game, to) {
            Some(pipe) => pipe.family == Family::Items,
            None => {
                let face = game::face(side.opposite());
                conduit::item_joins(&mut game, self.at.pos, side)
                    || game.native_fits(to, face, &bridge::engine_stack(stack))
            }
        }
    }

    fn filters(&self) -> &[Option<Stack>] {
        &self.filters
    }

    fn random(&mut self, below: u32) -> u32 {
        // SplitMix64, seeded with the time and the place.
        self.roll = self.roll.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mixed = (self.roll ^ self.roll >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let mixed = (mixed ^ mixed >> 27).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((mixed ^ mixed >> 31) % u64::from(below.max(1))) as u32
    }
}

pub fn tick(game: &mut Game, at: &At, entity: &mut Entity) {
    let mut items: ItemPipe = machine::load(&entity.nbt).unwrap_or_default();
    pull(game, at, entity, &mut items);
    if items.items.is_empty() {
        entity.nbt.remove(&"state".into());
        return;
    }
    let now = game.game_time();
    let new = items.items.iter().any(|item| item.progress <= 0.0);
    let place = at.pos.map(|c| c as u32 as u64);
    let mut around = Beside {
        filters: pipe_filters::read(&entity.nbt),
        roll: now as u64 ^ place[0] << 42 ^ place[1] << 21 ^ place[2],
        game: RefCell::new(&mut *game),
        at,
    };
    let done = items.tick(at.pipe, &mut around);
    let mut back = false;
    for out in done {
        match out {
            Out::Leave { item, side } => back |= leave(game, at, &mut items, item, side),
            Out::Drop(item) if at.pipe.material == Material::Obsidian => {
                pipe_suck::drop_item(game, at.pos, &item.stack);
            }
            Out::Drop(item) => game.pop_resource(at.pos, bridge::engine_stack(&item.stack)),
            Out::Explode => burst(game, at.pos, 1.0),
        }
    }
    machine::store(&mut entity.nbt, &items);
    entity.nbt.insert(AT.into(), Tag::Long(now));
    // Clients move the items on by themselves; they need to hear only of a new one.
    if new || back {
        game.sync(at.pos);
    }
}

/// `handleTileReached`: into the next pipe or inventory. True if something came back.
fn leave(
    game: &mut Game,
    at: &At,
    items: &mut ItemPipe,
    mut item: Travelling,
    side: Direction,
) -> bool {
    let (to, from) = (at.beside(side), side.opposite());
    if enter(game, to, from, item.stack.clone(), item.speed, item.color) {
        return false;
    }
    let stack = bridge::engine_stack(&item.stack);
    if conduit::item_pass(game, at.pos, side, &stack) {
        return false;
    }
    if game.native_container_slots(to, game::face(from)).is_none() {
        game.pop_resource(to, stack);
        return false;
    }
    match game.native_insert_item(to, game::face(from), stack) {
        Some(left) => {
            item.stack.count = left.count;
            items.reverse(item);
            true
        }
        None => false,
    }
}

/// `PipeItemsWood.doWork`: a pull for the MJ that came in, 1 MJ an item.
fn pull(game: &mut Game, at: &At, entity: &mut Entity, items: &mut ItemPipe) {
    use Material::{Emerald, Obsidian, Wood};
    if !matches!(at.pipe.material, Wood | Emerald | Obsidian) {
        return;
    }
    let Some(config) = power::config(at.pipe.id()) else {
        return;
    };
    let mut power = mj::load(&entity.nbt);
    // `doWork` runs once per latency, and only when the MJ is there (`PowerProvider.update`).
    let mut last = match entity.nbt.get(&PULLED.into()) {
        Some(Tag::Long(last)) => *last,
        _ => 0,
    };
    let latency = power::latency(at.pipe.id());
    let ready = power.works(&config) && power::due(&mut last, game.game_time(), latency);
    entity.nbt.insert(PULLED.into(), Tag::Long(last));
    if at.pipe.material == Obsidian {
        if ready {
            pipe_suck::tick(game, at, &config, &mut power, items);
        }
    } else if let Some(side) = at.facing.filter(|_| ready) {
        let (from, face) = (at.beside(side), game::face(side.opposite()));
        let views = game.native_container_slots(from, face).unwrap_or_default();
        let slots: Vec<(usize, Stack)> = views
            .iter()
            .filter_map(|view| Some((view.slot, bridge::stack(view.stack.as_ref()?))))
            .collect();
        let seen = slots.iter().map(|(slot, stack)| (*slot, stack));
        let take = if at.pipe.material == Wood {
            extract::wood(seen, &mut power)
        } else {
            let filters = pipe_filters::read(&entity.nbt);
            let mut turn = match entity.nbt.get(&"turn".into()) {
                Some(Tag::Int(turn)) => *turn as usize,
                _ => 0,
            };
            let take = extract::emerald(seen, &filters, &mut turn, &mut power);
            entity.nbt.insert("turn".into(), Tag::Int(turn as i32));
            take
        };
        if let Some(take) = take
            && let Some((_, stack)) = slots.iter().find(|(slot, _)| *slot == take.slot)
        {
            let taken = game.native_extract_item(from, face, take.slot, take.count);
            if taken > 0 {
                let stack = Stack {
                    count: taken,
                    ..stack.clone()
                };
                items.enter(stack, side, NORMAL_SPEED);
            }
        }
    }
    power.fade(&config, game.game_time());
    mj::store(&mut entity.nbt, &power);
}

/// What the clients draw the items from.
pub fn sent(nbt: &Compound, sent: &mut Compound) {
    for key in ["state", AT] {
        if let Some(tag) = nbt.get(&key.into()) {
            sent.insert(key.into(), tag.clone());
        }
    }
}

/// The items on their way through it.
pub fn held(nbt: &Compound) -> Vec<String> {
    let items = machine::load::<ItemPipe>(nbt).unwrap_or_default().items;
    let ids = items.iter().map(|item| item.stack.item_id.to_string());
    ids.collect()
}

/// `dropContents`: what was on its way when the pipe was broken.
pub fn drops(nbt: &Compound) -> Vec<ItemStack> {
    let items = machine::load::<ItemPipe>(nbt).unwrap_or_default().items;
    let stacks = items.iter().map(|item| bridge::engine_stack(&item.stack));
    stacks
        .filter_map(|stack| game::build(game::known_key(&stack.item)?, &stack))
        .collect()
}

/// `RenderPipe.renderSolids`: the items, moved on by the time since the picture was taken.
pub fn draw(host: &dyn ClientHost, nbt: &Compound, draw: &mut dyn BlockEntityDrawContext) {
    let (Some(items), Some(Tag::Long(at))) = (machine::load::<ItemPipe>(nbt), nbt.get(&AT.into()))
    else {
        return;
    };
    let after = (draw.game_time() - at) as f32 + draw.partial();
    for item in &items.items {
        let mut along = item.progress + item.speed * after;
        if along > 0.5 && item.to.is_none() {
            along = 0.5;
        }
        if along > 1.0 {
            continue;
        }
        let toward = if along < 0.5 {
            Some(item.from)
        } else {
            item.to
        };
        let out = (along - 0.5).abs();
        let place = toward.map_or([0; 3], Direction::offset);
        let stack = bridge::engine_stack(&item.stack);
        let key = Identifier::parse(&stack.item).ok();
        let key = key.and_then(|id| host.item_key(&id));
        let Some(shown) = key.and_then(|key| game::build(key, &stack)) else {
            continue;
        };
        draw.push();
        // On the floor of the pipe; the ground pose lifts an item by two texels.
        draw.translate([0, 1, 2].map(|i| {
            let middle = if i == 1 { 0.4 - 2.5 / 16.0 } else { 0.5 };
            middle + place[i] as f32 * out
        }));
        draw.item(&shown, ItemDisplayContext::Ground, None, 0);
        draw.pop();
    }
}
