use mod_api::{
    ClientHost, Component, Compound, EntityInteractEvent, EntityRef, Hand, Host, HostSide,
    HostTransaction, Identifier, InteractionResult, ItemPart, ItemStack, PlayerRef,
    Registrar, ServerHost, Tag, Text, TooltipEvent, UseItemEvent, UseOnEvent,
};

const CREATURE: &str = "mocreatures_horizon:ghost_creature";
const SAVED: &[&str] = &["Age", "Health", "Sitting", "CustomName", "CustomNameVisible"];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Amulet { Ghost, Bone, Fairy, Sky, Pet }

impl Amulet {
    fn items(self) -> (&'static str, &'static str) {
        match self {
            Self::Ghost => ("mocreatures_horizon:ghost_amulet", "mocreatures_horizon:filled_ghost_amulet"),
            Self::Bone => ("mocreatures_horizon:bone_amulet", "mocreatures_horizon:filled_bone_amulet"),
            Self::Fairy => ("mocreatures_horizon:fairy_amulet", "mocreatures_horizon:filled_fairy_amulet"),
            Self::Pet => ("mocreatures_horizon:pet_amulet", "mocreatures_horizon:filled_pet_amulet"),
            Self::Sky => ("mocreatures_horizon:sky_amulet", "mocreatures_horizon:filled_sky_amulet"),
        }
    }
}

fn carrier(kind: &str) -> Option<(Amulet, [f64; 2], bool)> {
    if let Some(form) = super::wyvern::kind(kind) {
        let scale = f64::from(form.full_scale());
        let amulet = if super::wyvern::is_ghost(kind) { Amulet::Ghost } else { Amulet::Pet };
        return Some((amulet, [0.73 * scale, 1.55 * scale], false));
    }
    if let Some(breed) = super::wild_horse::kind(kind) {
        let amulet = match breed.number {
            21 | 22 => Amulet::Ghost,
            26..=28 => Amulet::Bone,
            48..=59 => Amulet::Fairy,
            39 | 40 => Amulet::Sky,
            _ => Amulet::Pet,
        };
        let scale = f64::from(breed.size());
        return Some((amulet, [
            f64::from(super::horse_mob::WIDTH) * scale / 2.0,
            f64::from(super::horse_mob::HEIGHT) * scale,
        ], false));
    }

    if super::big_cat::kind(kind).is_some() {
        let amulet = if super::big_cat::is_ghost(kind) { Amulet::Ghost } else { Amulet::Pet };
        return Some((amulet, [0.30, 0.85], true));
    }
    let name = kind.strip_prefix("mocreatures_horizon:")?;
    if super::kitty::kitty(kind) {
        return Some((Amulet::Pet, [0.4, 0.8], false));
    }
    let template = if super::BIRDS.iter().any(|row| row.0 == name) || kind == super::turkey::ID {
        [0.25, 0.9]
    } else if matches!(name, "deer_stag" | "deer_doe") {
        [0.30, 1.95]
    } else if super::ostrich::is_ostrich(kind)
        || super::elephant::is_elephant(kind)
        || super::bear::supported(kind)
        || super::fox::is_fox(kind)
        || super::snake::find(kind).is_some()
        || super::crab::is_crab(kind)
        || super::bunny::variant(kind).is_some()
        || super::goat::sex(kind).is_some()
        || super::pet_scorpion::index(kind).is_some()
        || matches!(kind, super::crocodile::ID | super::komodo::ID | super::mole::ID
            | super::raccoon::ID | super::turtle::ID)
    {
        [0.30, 0.85]
    } else {
        return None;
    };
    Some((Amulet::Pet, template, true))
}

struct AmuletData;

impl Component for AmuletData {
    type Value = Compound;
    fn id(&self) -> &str { "minecraft:custom_data" }
    fn decode(&self, value: &Tag) -> Option<Compound> {
        if let Tag::Compound(data) = value { Some(data.clone()) } else { None }
    }
    fn encode(&self, value: Compound) -> Tag { Tag::Compound(value) }
}

pub fn register(registrar: &mut dyn Registrar) {
    for amulet in [Amulet::Ghost, Amulet::Bone, Amulet::Fairy, Amulet::Sky, Amulet::Pet] {
        let (_, filled) = amulet.items();
        let key = registrar.item_key(filled);
        registrar.item_part(key, FilledAmulet(amulet));
    }
}

pub fn capture(side: &mut HostSide<'_>, event: &EntityInteractEvent<'_>) -> Option<InteractionResult> {
    let held = event.stack?;
    let item = match side {
        HostSide::Server(host) => held.item().id(&**host),
        HostSide::Client(host) => held.item().id(&**host),
    };
    if !matches!(item.as_str(), "mocreatures_horizon:pet_amulet" | "mocreatures_horizon:ghost_amulet"
        | "mocreatures_horizon:bone_amulet" | "mocreatures_horizon:fairy_amulet" | "mocreatures_horizon:sky_amulet")
        || held.count() != 1
    {
        return None;
    }
    let (amulet, _, uses_attribute_scale) = carrier(event.kind)?;
    let (empty_id, filled_id) = amulet.items();
    if item != empty_id { return None; }
    let HostSide::Server(host) = side else { return Some(InteractionResult::Success); };
    let player = host.players().acting_player()?;
    let animal = host.entity(event.entity as u32)?;
    let living = host.living(animal)?;
    let owner = living.owner(&**host);
    let wild_crab = owner.is_none() && super::crab::is_crab(event.kind);
    if (!wild_crab && owner != Some(player.uuid())) || living.alive(&**host) != Some(true)
        || animal.is_vehicle(&**host) == Some(true) || animal.is_passenger(&**host) == Some(true)
    {
        return Some(InteractionResult::Consume);
    }
    let mut saved = copy(&animal.nbt(*host)?, SAVED);
    saved.insert("kind".into(), Tag::String(event.kind.into()));
    if uses_attribute_scale {
        let scale = living.attribute_value(&**host, "minecraft:scale").unwrap_or(1.0);
        saved.insert("scale".into(), Tag::Double(scale.to_bits()));
    }
    if saved.contains_key(&"CustomName".into()) && let Some(name) = animal.name(&**host) {
        saved.insert("display_name".into(), Tag::String(name.as_str().into()));
    }
    if let Some(name) = player.name(&**host) {
        saved.insert("owner_name".into(), Tag::String(name.as_str().into()));
    }
    let mut filled = stack(&**host, filled_id)?;
    filled.copy_component_from(held, "minecraft:custom_name");
    filled.set(&AmuletData, [(CREATURE.into(), Tag::Compound(saved))].into()).ok()?;
    (*host).transaction(|host, _| {
        super::ride::release_saddle(host, animal)?;
        super::equipment::release_armor(host, animal)?;
        super::bear_chest::release_chest(host, animal)?;
        if super::elephant::is_elephant(event.kind) { super::elephant::release_gear(host, animal)?; }
        replace_held(host, player, event.hand, filled)?;
        animal.discard(host).then_some(()).ok_or(())
    }).ok()?;
    Some(InteractionResult::SuccessServer)
}

struct FilledAmulet(Amulet);

#[mod_api::horizon_part]
impl ItemPart for FilledAmulet {
    fn tooltip(&self, _: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        let Some(data) = event.stack.get(&AmuletData) else { return; };
        let Some(Tag::Compound(saved)) = data.get(&CREATURE.into()) else { return; };
        if let Some(Tag::String(kind)) = saved.get(&"kind".into())
            && let Ok(kind) = kind.to_string()
            && let Some((namespace, id)) = kind.split_once(':')
        {
            event.lines.push((Text::translate(format!("entity.{namespace}.{id}"), vec![]), 0x55ffffff));
        }
        if let Some(Tag::String(name)) = saved.get(&"display_name".into()) && let Ok(name) = name.to_string() {
            event.lines.push((Text::literal(name), 0x5555ffff));
        }
        if let Some(Tag::String(name)) = saved.get(&"owner_name".into()) && let Ok(name) = name.to_string() {
            event.lines.push((Text::translate("tooltip.mocreatures_horizon.owned_by", vec![Text::literal(name)]), 0x5555aaff));
        }
    }
    fn use_on(&self, side: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = side else { return None; };
        let player = host.player(event.player).or_else(|| host.players().acting_player())?;
        let [x, y, z] = event.pos;
        let [dx, dy, dz] = event.face;
        let at = [f64::from(x + dx) + 0.5, f64::from(y + dy) + 0.02, f64::from(z + dz) + 0.5];
        self.release(host, player, event.hand, event.stack, Some(at))
    }

    fn use_item(&self, side: HostSide<'_>, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        if self.0 != Amulet::Pet { return None; }
        let HostSide::Server(host) = side else { return None; };
        let player = host.player(event.player).or_else(|| host.players().acting_player())?;
        self.release(host, player, event.hand, event.stack, None)
    }
}

impl FilledAmulet {
    fn release(
        &self, host: &mut dyn ServerHost, player: PlayerRef, hand: Hand,
        stack_in_hand: &ItemStack, at: Option<[f64; 3]>,
    ) -> Option<InteractionResult> {
        if stack_in_hand.count() != 1 { return None; }
        let payload = stack_in_hand.get(&AmuletData)?;
        let Tag::Compound(saved) = payload.get(&CREATURE.into())? else { return None; };
        let Tag::String(name) = saved.get(&"kind".into())? else { return None; };
        let name = name.to_string().ok()?;
        let (amulet, [half_width, height], uses_attribute_scale) = carrier(&name)?;
        if amulet != self.0 { return None; }
        let level = player.level(host)?;
        let dimension = level.dimension().id(host)?;
        let age_scale = if matches!(saved.get(&"Age".into()), Some(Tag::Int(age)) if *age < 0) { 0.5 } else { 1.0 };
        let attribute_scale = match saved.get(&"scale".into()) {
            Some(Tag::Double(bits)) if uses_attribute_scale && f64::from_bits(*bits).is_finite() =>
                f64::from_bits(*bits).clamp(0.0625, 16.0),
            _ => 1.0,
        };
        let scale = age_scale * attribute_scale;
        let width = half_width * scale;
        let at = at.or_else(|| {
            let entity = player.entity();
            let [x, y, z] = entity.position(host)?;
            let [dx, _, dz] = entity.view_vector(host)?;
            let length = dx.hypot(dz);
            if length < 0.001 { return None; }
            let distance = (width + 0.55).max(1.0) / length;
            Some([x + dx * distance, y + 0.02, z + dz * distance])
        })?;
        let [x, y, z] = at;
        if level.has_collisions(host, [x - width, y, z - width, x + width, y + height * scale, z + width]) != Some(false) {
            return Some(InteractionResult::Fail);
        }
        let mut state = copy(saved, SAVED);
        set_owner(&mut state, player.uuid());
        let mut empty = stack(host, amulet.items().0)?;
        empty.copy_component_from(stack_in_hand, "minecraft:custom_name");
        host.transaction(|host, _| {
            host.summon(&dimension, &name, at, state).ok_or(())?;
            replace_held(host, player, hand, empty)
        }).ok()?;
        Some(InteractionResult::SuccessServer)
    }
}

pub(super) fn copy(data: &Compound, keys: &[&str]) -> Compound {
    keys.iter().filter_map(|&name| {
        let key = name.into();
        data.get(&key).cloned().map(|value| (key, value))
    }).collect()
}

pub(super) fn set_owner(state: &mut Compound, owner: u128) {
    let uuid = [96, 64, 32, 0].map(|shift| (owner >> shift) as i32).to_vec();
    state.insert("Owner".into(), Tag::IntArray(uuid));
    state.insert("PersistenceRequired".into(), Tag::Byte(1));
}

fn stack(host: &dyn Host, id: &str) -> Option<ItemStack> {
    ItemStack::new(host.item_key(&Identifier::parse(id).ok()?)?, 1)
}

fn replace_held(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand, stack: ItemStack) -> Result<(), ()> {
    let slot = match hand {
        Hand::Main => player.selected_slot(host).ok_or(())? as u32,
        Hand::Off => 40,
    };
    player.set_inventory_slot(host, slot, Some(stack)).map_err(|_| ())
}
