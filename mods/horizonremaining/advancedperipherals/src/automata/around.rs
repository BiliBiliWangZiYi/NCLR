//! What's around a core: blocks, entities and items on the ground.

use mod_api::{EntityRef, ItemEntityRef, ItemStack, LivingRef, MobCategory, RemovalReason, ServerHost};
use mainframe::computers::addon::{Site, Value, to_stack};

use super::{Core, hand};
use crate::shared::{block, entity, stack, table};

fn centre(site: &Site<'_>) -> [f64; 3] {
    site.pos.map(|n| f64::from(n) + 0.5)
}

/// The block before the turtle.
pub fn look_at_block(host: &dyn ServerHost, site: &Site<'_>) -> Result<Value, String> {
    let state = site.level.block_state(host, hand::ahead(site)).ok_or("No block find")?;
    let name = state.block().id(host);
    if name == "minecraft:air" {
        return Err("No block find".into());
    }
    Ok(table([("name", name.into()), ("tags", block::tags(host, state)), ("state", block::properties(host, state))]))
}

/// Whoever is before the turtle: the living first.
pub fn entity_ahead(host: &dyn ServerHost, site: &Site<'_>) -> Option<EntityRef> {
    let at = hand::ahead(site).map(f64::from);
    let mut there = site.level.entities_in(host, at, at.map(|n| n + 1.0))?;
    there.sort_by_key(|e| LivingRef::new(*e).health(host).is_none());
    there.first().copied()
}

pub fn look_at_entity(host: &mut dyn ServerHost, site: &Site<'_>) -> Result<Value, String> {
    let found = entity_ahead(host, site).ok_or("No entity find")?;
    entity::describe(host, found, centre(site)).ok_or_else(|| "No entity find".into())
}

pub fn is_animal(host: &dyn ServerHost, entity: EntityRef) -> bool {
    let category = entity.kind(host).and_then(|k| k.category(host));
    matches!(category, Some(MobCategory::Creature | MobCategory::Axolotls))
}

/// The entity before the turtle, when it's an animal.
pub fn animal_ahead(host: &dyn ServerHost, site: &Site<'_>) -> Result<EntityRef, String> {
    entity_ahead(host, site).filter(|e| is_animal(host, *e)).ok_or_else(|| "No animal find".into())
}

fn reach(site: &Site<'_>, core: &Core) -> [[f64; 3]; 2] {
    let radius = f64::from(core.radius);
    [site.pos.map(|n| f64::from(n) - radius), site.pos.map(|n| f64::from(n) + 1.0 + radius)]
}

pub fn describe_animal(host: &mut dyn ServerHost, site: &Site<'_>, animal: EntityRef) -> Option<Value> {
    let Value::Table(mut fields) = entity::describe(host, animal, centre(site))? else { return None };
    fields.push(("baby".into(), LivingRef::new(animal).baby(host).unwrap_or(false).into()));
    Some(Value::Table(fields))
}

pub fn animals(host: &mut dyn ServerHost, site: &Site<'_>, core: &Core) -> Value {
    let [min, max] = reach(site, core);
    let all = site.level.entities_in(host, min, max).unwrap_or_default();
    let all: Vec<_> = all.into_iter().filter(|e| is_animal(host, *e)).collect();
    Value::list(all.into_iter().filter_map(|e| describe_animal(host, site, e)).collect::<Vec<_>>())
}

/// The items on the ground, with where they are.
fn items(host: &dyn ServerHost, site: &Site<'_>, core: &Core) -> Vec<(EntityRef, ItemStack, [f64; 3])> {
    let [min, max] = reach(site, core);
    let all = site.level.item_entities(host).unwrap_or_default().into_iter();
    all.filter_map(|(e, item)| Some((e, item, e.position(host)?))).filter(|(.., at)| (0..3).all(|i| (min[i]..=max[i]).contains(&at[i]))).collect()
}

pub fn scan_items(host: &dyn ServerHost, site: &Site<'_>, core: &Core) -> Value {
    let from = centre(site);
    Value::list(items(host, site, core).into_iter().map(|(entity, item, at)| {
        let mut fields = vec![("entity_id".into(), entity.id().into())];
        if let Value::Table(item) = stack::describe(host, &item, None) {
            fields.extend(item);
        }
        fields.extend(["x", "y", "z"].into_iter().zip(0..3).map(|(name, i)| (name.into(), (at[i] - from[i]).into())));
        Value::Table(fields)
    }))
}

/// Take up to `most` items off the ground, of one kind if it's given.
pub fn collect(host: &mut dyn ServerHost, site: &mut Site<'_>, core: &Core, kind: Option<&str>, most: u32) -> Result<(), String> {
    let mut left = most;
    for (entity, item, _) in items(host, site, core) {
        if left == 0 || kind.is_some_and(|kind| kind != item.item().id(host)) {
            continue;
        }
        let want = item.count().min(left);
        let Some(mut taken) = to_stack(host, &item) else { continue };
        taken.count = want;
        let turtle = site.turtle.as_deref_mut().ok_or("Not a turtle")?;
        let went = want - turtle.store(taken).map_or(0, |over| over.count);
        left -= went;
        match item.clone().shrink(went) {
            Some(rest) if went > 0 => drop(ItemEntityRef::new(entity).set_stack(host, rest)),
            Some(_) => {}
            None => drop(entity.remove(host, RemovalReason::Discarded)),
        }
    }
    if left < most { Ok(()) } else { Err("Nothing to take".into()) }
}
