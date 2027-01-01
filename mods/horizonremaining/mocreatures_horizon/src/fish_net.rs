use mod_api::{
    Component, Compound, EntityInteractEvent, Hand, HostSide, HostTransaction, Identifier,
    InteractionResult, ItemPart, ItemStack, PlayerRef, Registrar, ServerHost, Tag, UseItemEvent,
    UseOnEvent,
};

const EMPTY: &str = "mocreatures_horizon:fish_net";
const FILLED: &str = "mocreatures_horizon:filled_fish_net";
const CREATURE: &str = "mocreatures_horizon:net_creature";
const PRESERVED: &[&str] = &["Age", "Health", "CustomName", "CustomNameVisible"];

struct NetData;

impl Component for NetData {
    type Value = Compound;
    fn id(&self) -> &str { "minecraft:custom_data" }
    fn decode(&self, value: &Tag) -> Option<Compound> {
        match value { Tag::Compound(data) => Some(data.clone()), _ => None }
    }
    fn encode(&self, value: Compound) -> Tag { Tag::Compound(value) }
}

pub fn register(registrar: &mut dyn Registrar) {
    let key = registrar.item_key(FILLED);
    registrar.item_part(key, FilledNet);
}

fn set_held(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand, stack: ItemStack) -> Result<(), ()> {
    let slot = match hand {
        Hand::Main => player.selected_slot(host).ok_or(())? as u32,
        Hand::Off => 40,
    };
    player.set_inventory_slot(host, slot, Some(stack)).map_err(|_| ())
}

fn stack_for(host: &dyn ServerHost, id: &str) -> Option<ItemStack> {
    let key = host.item_key(&Identifier::parse(id).ok()?)?;
    ItemStack::new(key, 1)
}

fn allowed(kind: &str) -> bool {
    (super::fish::is_fish(kind) && super::dolphin::variant(kind).is_none()) || super::crab::is_crab(kind)
}

pub fn capture(side: &mut HostSide<'_>, event: &EntityInteractEvent<'_>) -> Option<InteractionResult> {
    let held = event.stack?;
    if !allowed(event.kind) || held.count() != 1 { return None; }
    let host = match side {
        HostSide::Client(host) => return (held.item().id(&**host) == EMPTY).then_some(InteractionResult::Success),
        HostSide::Server(host) => &mut **host,
    };
    if held.item().id(host) != EMPTY { return None; }
    let player = host.players().acting_player()?;
    let entity = host.entity(event.entity as u32)?;
    let living = host.living(entity)?;
    let owner = living.owner(host);
    if owner.is_some_and(|owner| owner != player.uuid()) || living.alive(host) != Some(true)
        || (event.kind == super::fish::SHARK && owner.is_none())
        || (event.kind.starts_with("mocreatures_horizon:fishy_") && owner.is_some())
        || entity.is_passenger(host) == Some(true) || entity.is_vehicle(host) == Some(true) {
        return Some(InteractionResult::Consume);
    }

    let source = entity.nbt(host)?;
    let mut creature = copy_state(&source);
    creature.insert("kind".into(), Tag::String(event.kind.into()));
    let mut filled = stack_for(host, FILLED)?;
    filled.copy_component_from(&held, "minecraft:custom_name");
    filled.set(&NetData, [(CREATURE.into(), Tag::Compound(creature))].into()).ok()?;
    host.transaction(|host, _| {
        set_held(host, player, event.hand, filled)?;
        entity.discard(host).then_some(()).ok_or(())
    }).ok()?;
    Some(InteractionResult::SuccessServer)
}

fn copy_state(source: &Compound) -> Compound {
    PRESERVED.iter().filter_map(|&key| {
        let name = key.into();
        source.get(&name).cloned().map(|value| (name, value))
    }).collect()
}

struct FilledNet;

#[mod_api::horizon_part]
impl ItemPart for FilledNet {
    fn use_on(&self, side: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = side else { return None; };
        let player = host.player(event.player).or_else(|| host.players().acting_player())?;
        let [x, y, z] = event.pos;
        let [dx, dy, dz] = event.face;
        let at = [f64::from(x + dx) + 0.5, f64::from(y + dy) + 0.05, f64::from(z + dz) + 0.5];
        release(host, player, event.hand, event.stack, Some(at))
    }

    fn use_item(&self, side: HostSide<'_>, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = side else { return None; };
        let player = host.player(event.player).or_else(|| host.players().acting_player())?;
        release(host, player, event.hand, event.stack, None)
    }
}

fn release(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand, stack: &ItemStack, selected: Option<[f64; 3]>) -> Option<InteractionResult> {
    if stack.count() != 1 { return None; }
    let data = stack.get(&NetData)?;
    let Tag::Compound(saved) = data.get(&CREATURE.into())? else { return None; };
    let Tag::String(kind) = saved.get(&"kind".into())? else { return None; };
    let kind = kind.to_string().ok()?;
    if !allowed(&kind) { return None; }
    let entity = player.entity();
    let level = entity.level(host)?;
    let fish = super::fish::is_fish(&kind);
    let from = entity.position(host)?;
    let view = entity.view_vector(host)?;
    let selected = selected.or_else(|| {
        if fish {
            super::fish_eggs::target_water(host, player)
        } else {
            Some([from[0] + view[0] * 1.3, from[1], from[2] + view[2] * 1.3])
        }
    })?;
    if fish && !super::fish::submerged(host, level, selected) { return None; }
    let [x, y, z] = selected;
    if level.has_collisions(host, [x - 0.32, y, z - 0.32, x + 0.32, y + 0.85, z + 0.32]) != Some(false) {
        return None;
    }
    if !fish && !super::fish::submerged(host, level, selected)
        && level.has_collisions(host, [x - 0.20, y - 0.18, z - 0.20, x + 0.20, y, z + 0.20]) != Some(true) {
        return None;
    }
    let mut state = copy_state(saved);
    let uuid = [96, 64, 32, 0].map(|shift| (player.uuid() >> shift) as i32);
    state.insert("Owner".into(), Tag::IntArray(uuid.to_vec()));
    state.insert("PersistenceRequired".into(), Tag::Byte(1));
    let dimension = level.dimension().id(host)?;
    let mut empty = stack_for(host, EMPTY)?;
    empty.copy_component_from(stack, "minecraft:custom_name");
    host.transaction(|host, _| {
        host.summon(&dimension, &kind, selected, state).ok_or(())?;
        set_held(host, player, hand, empty)
    }).ok()?;
    Some(InteractionResult::SuccessServer)
}
