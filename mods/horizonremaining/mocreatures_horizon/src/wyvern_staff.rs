use mod_api::{
    Component, Compound, Hand, HostSide, InteractionResult, ItemPart, ItemStack,
    PlayerChangedDimensionEvent, Registrar, ServerHost, Tag, UseOnEvent,
};
use std::collections::BTreeMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

const STAFF: &str = "mocreatures_horizon:wyvern_portal_staff";
const RETURN: &str = "mocreatures_horizon:wyvern_staff_return";
const ENTRANCE: [f64; 3] = [0.5, 73.0, 0.5];
const MAX_USES: u32 = 4;

struct StaffData;

impl Component for StaffData {
    type Value = Compound;
    fn id(&self) -> &str { "minecraft:custom_data" }
    fn decode(&self, value: &Tag) -> Option<Compound> {
        match value { Tag::Compound(data) => Some(data.clone()), _ => None }
    }
    fn encode(&self, data: Compound) -> Tag { Tag::Compound(data) }
}

struct Transit {
    from: String,
    to: String,
    slot: u32,
    previous: ItemStack,
    result: Option<ItemStack>,
    at: Instant,
}

static TRANSIT: LazyLock<Mutex<BTreeMap<u128, Transit>>> = LazyLock::new(Default::default);

pub fn register(registrar: &mut dyn Registrar) {
    let key = registrar.item_key(STAFF);
    registrar.item_part(key, Staff);
}

struct Staff;

#[mod_api::horizon_part]
impl ItemPart for Staff {
    fn use_on(&self, side: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = side else { return Some(InteractionResult::Success); };
        let player = host.player(event.player)?;
        let actor = player.entity();
        if actor.is_passenger(host) == Some(true) || actor.is_vehicle(host) == Some(true) {
            return Some(InteractionResult::Fail);
        }
        let [x,y,z] = actor.position(host)?;
        let from = actor.level(host)?.dimension().id(host)?;
        let creative = player.is_creative(host) == Some(true);
        let old_damage = event.stack.damage();
        let mut item = event.stack.clone();
        let mut private = item.get(&StaffData).unwrap_or_default();
        let (to, destination) = if from == super::wyvern::LAIR {
            if x.abs() > 1.5 || z.abs() > 2.5 || (y-ENTRANCE[1]).abs() > 4.0 {
                return Some(InteractionResult::Fail);
            }
            let Tag::Compound(home) = private.remove(&RETURN.into())? else { return Some(InteractionResult::Fail); };
            let Some(Tag::String(world)) = home.get(&"level".into()) else { return Some(InteractionResult::Fail); };
            let read = |key: &str| {
                let Tag::Double(bits) = home.get(&key.into())? else { return None; };
                let coordinate = f64::from_bits(*bits);
                coordinate.is_finite().then_some(coordinate)
            };
            (world.to_string().ok()?, [read("x")?, read("y")?, read("z")?])
        } else {
            if !creative && old_damage + 1 >= MAX_USES { return Some(InteractionResult::Fail); }
            let home: Compound = [
                ("level".into(), Tag::String(from.as_str().into())),
                ("x".into(), Tag::Double(x.to_bits())),
                ("y".into(), Tag::Double(y.to_bits())),
                ("z".into(), Tag::Double(z.to_bits())),
            ].into();
            private.insert(RETURN.into(), Tag::Compound(home));
            (super::wyvern::LAIR.into(), ENTRANCE)
        };
        if to == from { return Some(InteractionResult::Fail); }
        item.set(&StaffData, private).ok()?;
        if !creative { item.set_damage(old_damage + 1); }
        let slot = if event.hand == Hand::Main { player.selected_slot(host)? as u32 } else { 40 };
        let identifier = player.uuid();
        let now = Instant::now();
        {
            let mut pending = TRANSIT.lock().ok()?;
            pending.retain(|_, transit| now.duration_since(transit.at) < Duration::from_secs(40));
            if pending.contains_key(&identifier) { return Some(InteractionResult::Consume); }
            pending.insert(identifier, Transit {
                from, to: to.clone(), slot, previous: event.stack.clone(),
                result: (creative || item.damage() < MAX_USES).then_some(item), at: now,
            });
        }
        if actor.teleport_to_level(host, &to, destination, None) {
            let _ = actor.set_velocity(host,[0.0,0.0,0.0]);
            Some(InteractionResult::SuccessServer)
        } else {
            if let Ok(mut pending) = TRANSIT.lock() { pending.remove(&identifier); }
            Some(InteractionResult::Fail)
        }
    }
}

pub fn changed(host: &mut dyn ServerHost, event: &mut PlayerChangedDimensionEvent<'_>) {
    let Some(transit) = TRANSIT.lock().ok().and_then(|mut pending| pending.remove(&event.player)) else { return; };
    if transit.from != event.from || transit.to != event.to { return; }
    let Some(player) = host.player(event.player) else { return; };
    let Some(items) = player.inventory_slots(host) else { return; };
    let current = items.iter().find(|(slot,item)| *slot==transit.slot && item==&transit.previous)
        .or_else(|| items.iter().find(|(_,item)| item==&transit.previous));
    if let Some((slot,_)) = current {
        let _ = player.set_inventory_slot(host, *slot, transit.result);
    }
}
