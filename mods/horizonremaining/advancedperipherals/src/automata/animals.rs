//! The husbandry core's animal: taken in, kept on the core and let out.

use mod_api::{Compound, RemovalReason, ServerHost, Tag};
use mainframe::computers::addon::{Site, Value};

use super::around::{animal_ahead, describe_animal};
use super::rules::CAPTURE;
use super::work::{keep, kept, work};
use super::{Core, hand};
use crate::shared::nbt;

const ANIMAL: &str = "animal";
const KIND: &str = "id";
/// What it doesn't take along: where it was, who it was, as another may have come to be it, and who rode it, who stays.
const LEFT: [&str; 3] = ["Pos", "UUID", "Passengers"];

fn captured(site: &mut Site<'_>) -> Result<Compound, String> {
    match kept(site, ANIMAL) {
        Some(Tag::Compound(animal)) => Ok(animal),
        _ => Err("No animal is stored".into()),
    }
}

pub fn capture(host: &mut dyn ServerHost, site: &mut Site<'_>, core: &Core) -> Result<(), String> {
    if captured(site).is_ok() {
        return Err("Another animal is already captured".into());
    }
    let animal = animal_ahead(host, site)?;
    work(host, site, core, CAPTURE, 1, |host, site| {
        let kind = animal.kind(host).map(|k| k.id(host)).ok_or("No animal find")?;
        let mut data = animal.nbt(host).ok_or("The animal can't be taken")?;
        for key in LEFT {
            data.remove(&key.into());
        }
        data.insert(KIND.into(), Tag::String(kind.as_str().into()));
        if !animal.remove(host, RemovalReason::Discarded) {
            return Err("It got away".into());
        }
        keep(site, ANIMAL, Some(Tag::Compound(data)));
        Ok(())
    })
}

pub fn release(host: &mut dyn ServerHost, site: &mut Site<'_>) -> Result<(), String> {
    let animal = captured(site)?;
    let Some(Tag::String(kind)) = animal.get(&KIND.into()) else { return Err("The animal is broken".into()) };
    let at = hand::ahead(site);
    let place = [f64::from(at[0]) + 0.5, f64::from(at[1]), f64::from(at[2]) + 0.5];
    host.summon(site.dimension, &kind.to_string_lossy(), place, animal.clone()).ok_or("There's no place for it")?;
    keep(site, ANIMAL, None);
    Ok(())
}

pub fn look(site: &mut Site<'_>) -> Result<Value, String> {
    captured(site).map(|animal| nbt::compound(&animal))
}

pub fn inspect(host: &mut dyn ServerHost, site: &Site<'_>) -> Result<Value, String> {
    let animal = animal_ahead(host, site)?;
    describe_animal(host, site, animal).ok_or_else(|| "No animal find".into())
}
