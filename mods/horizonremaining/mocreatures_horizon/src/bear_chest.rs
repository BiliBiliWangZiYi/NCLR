use mod_api::{
    AttachmentCodec, AttachmentType, ComponentId, Compound, EntityInteractEvent, EntityRef,
    Holder, Host, HostSide, HostTransaction, Identifier, InteractionResult, ItemResource, ItemStack,
    GameMode, MenuClickedEvent, MenuClosedEvent, MenuRef, MenuReplace, Registrar, ResourceHandler, ServerHost, Tag, Text, Transaction, PlayerRef,
};

const DEFAULT_SIZE: usize = 18;
const WYVERN_SIZE: usize = 9;
const ELEPHANT_PACK: &str = "mocreatures_horizon:elephant_chest";
const ELEPHANT_PACKS: &str = "elephant_packs";

fn elephant_packs(contents: &Compound) -> Option<usize> {
    match contents.get(&ELEPHANT_PACKS.into()) {
        Some(Tag::Int(count)) if (1..=4).contains(count) => Some(*count as usize),
        _ => None,
    }
}

pub fn pack_count(host: &mut dyn ServerHost, entity: EntityRef) -> usize {
    CHEST.get_existing(host, Holder::Entity(entity.id())).ok().flatten()
        .as_ref().and_then(elephant_packs).unwrap_or_default()
}

fn base_size(kind: &str) -> usize {
    if super::wyvern::kind(kind).is_some() { WYVERN_SIZE } else { DEFAULT_SIZE }
}

fn storage_size(base: usize, contents: &Compound) -> usize {
    if let Some(packs) = elephant_packs(contents) {
        return packs.min(2) * 18 + packs.saturating_sub(2) * 9;
    }
    // Older Wyverns could store items in a second row. Keep it accessible while occupied.
    if (base..DEFAULT_SIZE).any(|slot| contents.contains_key(&slot.to_string().as_str().into())) {
        DEFAULT_SIZE
    } else {
        base
    }
}

thread_local! {
    static OPEN: std::cell::RefCell<std::collections::BTreeMap<u128, OpenChest>> =
        const { std::cell::RefCell::new(std::collections::BTreeMap::new()) };
}

static CHEST: AttachmentType<Compound> = AttachmentType {
    namespace: "mocreatures_horizon",
    name: "bear_chest",
    default: Compound::default,
    codec: Some(AttachmentCodec {
        encode: |items| Ok(items.clone()),
        decode: |items| Ok(items.clone()),
    }),
    copy_on_death: false,
    sync: false,
};

pub fn register(registrar: &mut dyn Registrar) {
    for kind in [super::bear::PANDA, super::bear::POLAR] {
        register_carrier(registrar, kind);
    }
    for (kind, _, _) in super::elephant::VARIANTS {
        register_carrier(registrar, &format!("mocreatures_horizon:{kind}"));
    }
    for breed in super::wild_horse::BREEDS.iter().filter(|breed| breed.bags()) {
        register_carrier(registrar, &format!("mocreatures_horizon:{}", breed.path));
    }
    for form in super::wyvern::FORMS {
        register_carrier(registrar, &format!("mocreatures_horizon:{}", form.name));
        register_carrier(registrar, &super::wyvern::ghost_id(form));
    }
    for row in super::manticore::TYPES {
        register_carrier(registrar, &format!("mocreatures_horizon:{}", row.pet));
    }
    for cat in super::big_cat::CATS {
        register_carrier(registrar, &format!("mocreatures_horizon:{}", cat.name));
        register_carrier(registrar, &super::big_cat::ghost_id(cat));
    }
}

fn register_carrier(registrar: &mut dyn Registrar, kind: &str) {
    let base = base_size(kind);
    registrar.entity_capability(&mod_api::ENTITY_ITEMS, kind, move |_, entity, ()| {
        Some(Box::new(BearInventory(entity, base)))
    });
}

struct BearInventory(EntityRef, usize);

impl BearInventory {
    fn contents_at(&self, host: &mut dyn ServerHost, slot: usize) -> Option<Compound> {
        self.contents(host).filter(|contents| slot < storage_size(self.1, contents))
    }

    fn contents(&self, host: &mut dyn ServerHost) -> Option<Compound> {
        CHEST.get_existing(host, Holder::Entity(self.0.id())).ok().flatten()
    }

    fn slot(host: &dyn Host, chest: &Compound, slot: usize) -> Option<ItemStack> {
        let Tag::Compound(data) = chest.get(&slot.to_string().as_str().into())? else { return None; };
        ItemStack::from_nbt(host, data)
    }

    fn write(&self, host: &mut dyn ServerHost, mut chest: Compound, slot: usize, stack: Option<ItemStack>) -> bool {
        write_slot(host, &mut chest, slot, stack.as_ref())
            && CHEST.set(host, Holder::Entity(self.0.id()), chest).is_ok()
    }
}

fn write_slot(host: &dyn Host, chest: &mut Compound, slot: usize, stack: Option<&ItemStack>) -> bool {
    let index = slot.to_string();
    if let Some(stack) = stack {
        let Some(nbt) = stack.to_nbt(host) else { return false; };
        chest.insert(index.as_str().into(), Tag::Compound(nbt));
    } else {
        chest.remove(&index.as_str().into());
    }
    true
}

fn max_stack(host: &dyn Host, item: &ItemResource) -> u32 {
    let adjusted = ComponentId::new("minecraft:max_stack_size").and_then(|key| item.value(host, &key));
    match adjusted {
        Some(Tag::Int(limit)) if (1..=99).contains(&limit) => limit as u32,
        _ => host.max_stack_size(item.item()).unwrap_or(1),
    }
}

impl ResourceHandler<ItemResource> for BearInventory {
    fn size(&self, host: &mut dyn ServerHost) -> usize {
        self.contents(host).map_or(self.1, |contents| storage_size(self.1, &contents))
    }

    fn resource(&self, host: &mut dyn ServerHost, slot: usize) -> Option<ItemResource> {
        let chest = self.contents_at(host, slot)?;
        Self::slot(host, &chest, slot).as_ref().map(ItemResource::of)
    }

    fn amount(&self, host: &mut dyn ServerHost, slot: usize) -> u32 {
        self.contents_at(host, slot).and_then(|chest| Self::slot(host, &chest, slot)).map_or(0, |stack| stack.count())
    }

    fn capacity(&self, host: &mut dyn ServerHost, slot: usize, item: &ItemResource) -> u32 {
        if self.contents_at(host, slot).is_none() { return 0; }
        max_stack(host, item)
    }

    fn insert(&self, host: &mut dyn ServerHost, _: &Transaction, slot: usize, item: &ItemResource, amount: u32) -> u32 {
        if amount == 0 { return 0; }
        let Some(chest) = self.contents_at(host, slot) else { return 0; };
        let current = match Self::slot(host, &chest, slot) {
            Some(stack) if item.matches(&stack) => stack.count(),
            Some(_) => return 0,
            None => 0,
        };
        let added = amount.min(max_stack(host, item).saturating_sub(current));
        if added == 0 { return 0; }
        let Some(stack) = item.to_stack(current + added) else { return 0; };
        if self.write(host, chest, slot, Some(stack)) { added } else { 0 }
    }

    fn extract(&self, host: &mut dyn ServerHost, _: &Transaction, slot: usize, item: &ItemResource, amount: u32) -> u32 {
        if amount == 0 { return 0; }
        let Some(chest) = self.contents_at(host, slot) else { return 0; };
        let Some(stack) = Self::slot(host, &chest, slot).filter(|stack| item.matches(stack)) else { return 0; };
        let taken = amount.min(stack.count());
        if self.write(host, chest, slot, stack.shrink(taken)) { taken } else { 0 }
    }
}

pub fn interact(side: &mut HostSide<'_>, event: &EntityInteractEvent<'_>) -> Option<InteractionResult> {
    let item = event.stack.map(|stack| match side {
        HostSide::Client(host) => stack.item().id(&**host),
        HostSide::Server(host) => stack.item().id(&**host),
    });
    let elephant = super::elephant::is_elephant(event.kind);
    let gear = if elephant {
        matches!(item.as_deref(), Some(ELEPHANT_PACK | "minecraft:chest"))
    } else {
        matches!(item.as_deref(), Some("minecraft:chest" | "minecraft:shears"))
    };
    if item.is_some() && !gear { return None; }
    let HostSide::Server(host) = side else {
        return gear.then_some(InteractionResult::Success);
    };
    let entity = host.entity(event.entity as u32)?;
    let bearer = host.living(entity)?;
    let player = host.players().acting_player()?;
    if bearer.owner(&**host) != Some(player.uuid()) || bearer.baby(&**host) != Some(false)
        || bearer.alive(&**host) != Some(true) { return None; }
    let key = Holder::Entity(entity.id());
    let contents = CHEST.get_existing(*host, key).ok().flatten();
    if elephant && gear {
        let mut contents = contents.unwrap_or_default();
        let count = elephant_packs(&contents).unwrap_or(0);
        let next = match item.as_deref() {
            Some(ELEPHANT_PACK) if count < 2 => count + 1,
            Some("minecraft:chest") if event.kind == "mocreatures_horizon:mammoth_woolly"
                && (2..4).contains(&count) => count + 1,
            _ => return Some(InteractionResult::Consume),
        };
        if !super::elephant::has_harness(*host, entity) { return Some(InteractionResult::Consume); }
        contents.insert(ELEPHANT_PACKS.into(), Tag::Int(next as i32));
        host.transaction(|host, _| {
            super::eggs::spend_one(host, player, event.hand, event.stack.ok_or(())?)?;
            super::elephant::set_pack_visuals(host, entity, next)?;
            CHEST.set(host, key, contents).map_err(|_| ())
        }).ok()?;
        super::elephant::play_gear_sound(*host, entity, super::elephant::HARNESS_SOUND);
        return Some(InteractionResult::SuccessServer);
    }
    let attached = contents.is_some();
    match item.as_deref() {
        Some("minecraft:chest") if !attached => {
            let stack = event.stack?;
            host.transaction(|host, _| {
                super::eggs::spend_one(host, player, event.hand, stack)?;
                CHEST.set(host, key, Compound::default()).map_err(|_| ())
            }).ok()?;
        }
        Some("minecraft:shears") if attached => {
            if !remove(*host, entity) { return Some(InteractionResult::Consume); }
        }
        None if attached && player.entity().is_shift_key_down(&**host) == Some(true) => {
            let contents = contents.as_ref()?;
            let size = storage_size(base_size(event.kind), contents);
            let slots = projection(&**host, contents, size);
            let title = if elephant { "Elephant Chest" }
                else if super::wyvern::kind(event.kind).is_some() { "Wyvern Chest" }
                else if super::wild_horse::kind(event.kind).is_some() { "Horse Chest" }
                else if super::manticore::is_pet(event.kind) { "Manticore Chest" }
                else if super::big_cat::kind(event.kind).is_some() { "Big Cat Chest" }
                else { "Bear Chest" };
            let window = match host.open_menu(player.uuid(), (size / 9) as u8, Text::literal(title), slots, MenuReplace::CloseFirst) {
                Ok(Some(window)) => window,
                Ok(None) => return Some(InteractionResult::Consume),
                Err(error) => {
                    eprintln!("{title} menu could not open: {error:?}");
                    return Some(InteractionResult::Consume);
                }
            };
            // The interaction can run with the guest swapped into the level's acting
            // player. The normal menu lookup can see the window after the guest is restored.
            OPEN.with_borrow_mut(|menus| menus.insert(player.uuid(), OpenChest { entity, window, size, drag: None }));
        }
        _ => return None,
    }
    Some(InteractionResult::SuccessServer)
}


#[derive(Clone)]
struct OpenChest {
    entity: EntityRef,
    window: i32,
    size: usize,
    drag: Option<Drag>,
}

#[derive(Clone)]
struct Drag {
    kind: i32,
    source: ItemStack,
    slots: Vec<usize>,
}

fn accessible(host: &dyn Host, player: PlayerRef, entity: EntityRef) -> bool {
    host.living(entity).is_some_and(|bear| {
        bear.owner(host) == Some(player.uuid()) && bear.alive(host) == Some(true)
    }) && player.level(host).is_some_and(|level| entity.level(host) == Some(level))
        && entity.position(host).zip(player.entity().position(host)).is_some_and(|(a, b)| {
            (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>() <= 64.0
        })
}

fn projection(host: &dyn Host, contents: &Compound, size: usize) -> Vec<Option<ItemStack>> {
    (0..size).map(|slot| BearInventory::slot(host, contents, slot)).collect()
}

pub fn refresh_menus(host: &mut dyn ServerHost) {
    let opened = OPEN.with_borrow(Clone::clone);
    for (uuid, open) in opened {
        let Some(menu) = host.menu(uuid, open.window) else {
            OPEN.with_borrow_mut(|menus| menus.remove(&uuid));
            continue;
        };
        if let Some(contents) = host.player(uuid)
            .filter(|player| accessible(host, *player, open.entity))
            .and_then(|_| BearInventory(open.entity, open.size).contents(host))
        {
            let slots = projection(host, &contents, open.size);
            if slots.iter().enumerate().any(|(i, stack)| menu.slot(host, i).as_ref() != Some(stack)) {
                let _ = host.menu_set_items(uuid, open.window, slots);
            }
        } else {
            host.close_menu(uuid);
            OPEN.with_borrow_mut(|menus| menus.remove(&uuid));
        }
    }
}

pub fn closed(event: &MenuClosedEvent) {
    OPEN.with_borrow_mut(|menus| {
        if menus.get(&event.uuid).is_some_and(|open| open.window == event.window) {
            menus.remove(&event.uuid);
        }
    });
}

// Store player slots in wire order, following the chest's rows.
const PLAYER_MAIN: usize = 27;
const HOTBAR: usize = 9;
fn inventory_index(slot: usize, size: usize, main_end: usize, end: usize) -> u32 {
    if slot == end { 40 }
    else if slot >= main_end { (slot - main_end) as u32 }
    else { (slot - size + HOTBAR) as u32 }
}

fn move_items(
    host: &dyn Host,
    slot: &mut Option<ItemStack>,
    source: &ItemStack,
    wanted: u32,
) -> u32 {
    let current = match slot {
        Some(stack) if stack.is_stackable_with(source) => stack.count(),
        Some(_) => return 0,
        None => 0,
    };
    let resource = ItemResource::of(source);
    let amount = wanted.min(max_stack(host, &resource).saturating_sub(current));
    if amount > 0 {
        *slot = resource.to_stack(current + amount);
    }
    amount
}

fn pick_up(host: &dyn Host, slot: &mut Option<ItemStack>, cursor: &mut Option<ItemStack>, right: bool) {
    match (slot.as_ref(), cursor.as_ref()) {
        (Some(stack), None) => {
            let amount = if right { stack.count().div_ceil(2) } else { stack.count() };
            *cursor = ItemResource::of(stack).to_stack(amount);
            *slot = stack.clone().shrink(amount);
        }
        (_, Some(stack)) => {
            let limit = max_stack(host, &ItemResource::of(stack));
            if slot.as_ref().is_some_and(|current| !current.is_stackable_with(stack)) {
                if stack.count() <= limit {
                    std::mem::swap(slot, cursor);
                }
            } else {
                let amount = move_items(host, slot, stack, if right { 1 } else { stack.count() });
                *cursor = stack.clone().shrink(amount);
            }
        }
        _ => {}
    }
}

fn quick_move(host: &dyn Host, slots: &mut [Option<ItemStack>], source: usize, size: usize, end: usize) {
    let Some(stack) = slots[source].take() else { return; };
    let order: Vec<_> = if source < size { (size..end).rev().collect() } else { (0..size).collect() };
    let mut remaining = stack.count();
    for empty in [false, true] {
        for &target in &order {
            if remaining == 0 { break; }
            if slots[target].is_none() == empty {
                remaining -= move_items(host, &mut slots[target], &stack, remaining);
            }
        }
    }
    let moved = stack.count() - remaining;
    slots[source] = stack.shrink(moved);
}

fn set_cursor(
    host: &mut dyn ServerHost, tx: &Transaction, menu: MenuRef,
    before: &Option<ItemStack>, after: &Option<ItemStack>,
) -> Result<(), ()> {
    let place = menu.cursor();
    if let Some(stack) = before {
        let n = stack.count();
        if place.extract(host, tx, &ItemResource::of(stack), n) != n { return Err(()); }
    }
    if let Some(stack) = after {
        let n = stack.count();
        if place.insert(host, tx, &ItemResource::of(stack), n) != n { return Err(()); }
    }
    (menu.carried(host).as_ref() == Some(after)).then_some(()).ok_or(())
}

pub fn clicked(host: &mut dyn ServerHost, event: &MenuClickedEvent) {
    let Some(open) = OPEN.with_borrow_mut(|menus| {
        let open = menus.get_mut(&event.uuid).filter(|open| open.window == event.window)?;
        let clicked = open.clone();
        open.drag = None;
        Some(clicked)
    }) else { return; };
    let Some(menu) = host.menu(event.uuid, event.window) else { return; };
    let Some(player) = host.player(event.uuid).filter(|p| accessible(host, *p, open.entity)) else {
        host.close_menu(event.uuid);
        return;
    };
    let size = open.size;
    let main_end = size + PLAYER_MAIN;
    let end = main_end + HOTBAR;
    let storage = BearInventory(open.entity, size);
    let Some(mut contents) = storage.contents(host) else {
        host.close_menu(event.uuid);
        return;
    };
    let Some(inventory) = player.inventory_slots(host) else { return; };
    let Some(mut cursor) = menu.carried(host) else { return; };
    let before_cursor = cursor.clone();
    let mut slots = projection(host, &contents, size);
    slots.resize(end + 1, None);
    for (index, stack) in inventory {
        match index {
            0..=8 => slots[main_end + index as usize] = Some(stack),
            9..=35 => slots[size + index as usize - 9] = Some(stack),
            40 => slots[end] = Some(stack),
            _ => {}
        }
    }
    let before = slots.clone();
    let index = usize::try_from(event.slot).ok().filter(|&i| i < end);
    let creative = player.game_mode(host) == Some(GameMode::Creative);
    let mut dropped = None;
    match (event.mode, event.button, index) {
        (5, button @ 0..=10, _) => {
            let kind = button >> 2;
            let drag = match (button & 3, cursor.as_ref()) {
                (0, Some(source)) if open.drag.is_none() && (kind < 2 || creative) => {
                    Some(Drag { kind, source: source.clone(), slots: Vec::new() })
                }
                (1 | 2, Some(source)) => open.drag.filter(|drag| drag.kind == kind && &drag.source == source),
                _ => None,
            };
            let Some(mut drag) = drag else { return; };
            match button & 3 {
                0 | 1 => {
                    if button & 3 == 1
                        && let Some(i) = index
                        && !drag.slots.contains(&i)
                        && (kind == 2 || drag.slots.len() < drag.source.count() as usize)
                        && move_items(host, &mut slots[i].clone(), &drag.source, 1) > 0
                    {
                        drag.slots.push(i);
                    }
                    OPEN.with_borrow_mut(|menus| {
                        if let Some(open) = menus.get_mut(&event.uuid) {
                            open.drag = Some(drag);
                        }
                    });
                    return;
                }
                2 if !drag.slots.is_empty() => {
                    if drag.slots.len() == 1 && kind < 2 {
                        pick_up(host, &mut slots[drag.slots[0]], &mut cursor, kind == 1);
                    } else {
                        let each = match kind {
                            0 => drag.source.count() / drag.slots.len() as u32,
                            1 => 1,
                            _ => max_stack(host, &ItemResource::of(&drag.source)),
                        };
                        let mut remaining = drag.source.count();
                        for i in drag.slots {
                            let wanted = if kind == 2 { each } else { each.min(remaining) };
                            let moved = move_items(host, &mut slots[i], &drag.source, wanted);
                            if kind != 2 { remaining -= moved; }
                        }
                        let moved = drag.source.count() - remaining;
                        cursor = drag.source.shrink(moved);
                    }
                }
                _ => return,
            }
        }
        (0, button @ 0..=1, Some(i)) => pick_up(host, &mut slots[i], &mut cursor, button == 1),
        (0, button @ 0..=1, None) if event.slot == -999 => {
            if let Some(stack) = &cursor {
                let n = if button == 0 { stack.count() } else { 1 };
                dropped = ItemResource::of(stack).to_stack(n);
                cursor = stack.clone().shrink(n);
            }
        }
        (1, 0..=1, Some(i)) => quick_move(host, &mut slots, i, size, end),
        (2, button @ 0..=8, Some(i)) => slots.swap(i, main_end + button as usize),
        (2, 40, Some(i)) => slots.swap(i, end),
        (3, 2, Some(i)) if creative && cursor.is_none() => {
            if let Some(stack) = &slots[i] {
                let item = ItemResource::of(stack);
                cursor = item.to_stack(max_stack(host, &item));
            }
        }
        (4, button @ 0..=1, Some(i)) if cursor.is_none() => {
            if let Some(stack) = &slots[i] {
                let n = if button == 0 { 1 } else { stack.count() };
                dropped = ItemResource::of(stack).to_stack(n);
                slots[i] = stack.clone().shrink(n);
            }
        }
        (6, button @ 0..=1, Some(i)) if slots[i].is_none() => {
            if let Some(stack) = &cursor {
                let item = ItemResource::of(stack);
                let cap = max_stack(host, &item);
                let order: Vec<_> = if button == 0 { (0..end).collect() } else { (0..end).rev().collect() };
                let mut count = stack.count();
                for full in [false, true] {
                    for &i in &order {
                        if let Some(stack) = slots[i].as_ref().filter(|stack| item.matches(stack) && (stack.count() == cap) == full) {
                            let n = cap.saturating_sub(count).min(stack.count());
                            slots[i] = stack.clone().shrink(n);
                            count += n;
                        }
                    }
                }
                cursor = item.to_stack(count);
            }
        }
        _ => {}
    }
    let chest_changed = before[..size] != slots[..size];
    if chest_changed {
        for (i, stack) in slots[..size].iter().enumerate() {
            if *stack != before[i] && !write_slot(host, &mut contents, i, stack.as_ref()) {
                return;
            }
        }
    }
    if before == slots && cursor == before_cursor && dropped.is_none() {
        let _ = host.menu_set_items(event.uuid, event.window, slots[..size].to_vec());
        return;
    }
    let result: Result<(), ()> = host.transaction(|host, tx| {
        if cursor != before_cursor { set_cursor(host, tx, menu, &before_cursor, &cursor)?; }
        if chest_changed {
            CHEST.set(host, Holder::Entity(open.entity.id()), contents).map_err(|_| ())?;
        }
        for slot in size..=end {
            if before[slot] != slots[slot] {
                player.set_inventory_slot(host, inventory_index(slot, size, main_end, end), slots[slot].clone()).map_err(|_| ())?;
            }
        }
        if let Some(stack) = dropped {
            let level = player.level(host).ok_or(())?;
            let [x, y, z] = player.entity().position(host).ok_or(())?;
            level.spawn_item(host, x, y + 0.7, z, stack, 20).map_err(|_| ())?.ok_or(())?;
        }
        Ok(())
    });
    let shown = if result.is_ok() { &slots } else { &before };
    let _ = host.menu_set_items(event.uuid, event.window, shown[..size].to_vec());
}

pub fn death(host: &mut dyn ServerHost, id: u32) {
    if let Some(entity) = host.entity(id) { let _ = remove(host, entity); }
}

pub fn copy_chest(host: &mut dyn ServerHost, old: u32, new: u32) -> Result<(), ()> {
    if let Some(contents) = CHEST.get_existing(host, Holder::Entity(old)).map_err(|_|())? {
        CHEST.set(host, Holder::Entity(new), contents).map_err(|_|())?;
    }
    Ok(())
}

fn remove(host: &mut dyn ServerHost, entity: EntityRef) -> bool {
    host.transaction(|host, _| release_chest(host, entity)).unwrap_or(false)
}

pub fn release_chest(host: &mut dyn ServerHost, entity: EntityRef) -> Result<bool, ()> {
    let holder = Holder::Entity(entity.id());
    let Some(contents) = CHEST.get_existing(host, holder).map_err(|_| ())? else { return Ok(false); };
    let [x, y, z] = entity.position(host).ok_or(())?;
    let level = entity.level(host).ok_or(())?;
    let kind = entity.kind(host).ok_or(())?.id(host);
    let size = storage_size(base_size(&kind), &contents);
    let packs = elephant_packs(&contents);
    let mut drops: Vec<_> = (0..size).filter_map(|slot| BearInventory::slot(host, &contents, slot)).collect();
    for index in 0..packs.unwrap_or(1) {
        let id = if packs.is_some() && index < 2 { ELEPHANT_PACK } else { "minecraft:chest" };
        let item_id = Identifier::parse(id).map_err(|_| ())?;
        let stack = host.item_key(&item_id).and_then(|item| ItemStack::new(item, 1)).ok_or(())?;
        drops.push(stack);
    }
    for stack in drops {
        level.spawn_item(host, x, y + 0.2, z, stack, 10).map_err(|_| ())?.ok_or(())?;
    }
    if packs.is_some() { super::elephant::set_pack_visuals(host, entity, 0)?; }
    CHEST.remove(host, holder).map_err(|_| ())?;
    Ok(true)
}
