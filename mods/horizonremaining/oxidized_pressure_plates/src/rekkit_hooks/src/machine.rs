use mod_api::{Compound, Tag};
use rekkit_core::fluid::{FluidStack, FluidTank};
use serde::{Serialize, de::DeserializeOwned};

const STATE: &str = "state";

const FLUIDS: &str = "fluids";

pub fn load<T: DeserializeOwned>(nbt: &Compound) -> Option<T> {
    let Some(Tag::String(text)) = nbt.get(&STATE.into()) else {
        return None;
    };
    serde_json::from_str(&text.to_string_lossy())
        .inspect_err(|error| log::error!("a machine's state was not read: {error}"))
        .ok()
}

pub fn store<T: Serialize>(nbt: &mut Compound, state: &T) {
    match serde_json::to_string(state) {
        Ok(text) => {
            nbt.insert(STATE.into(), Tag::String(text.as_str().into()));
        }
        Err(error) => log::error!("a machine's state was not saved: {error}"),
    }
}

pub fn get<T: DeserializeOwned>(nbt: &Compound, key: &str) -> Option<T> {
    match nbt.get(&key.into()) {
        Some(Tag::String(text)) => serde_json::from_str(&text.to_string_lossy()).ok(),
        _ => None,
    }
}

pub fn put<T: Serialize>(nbt: &mut Compound, key: &str, what: &T) -> bool {
    let Ok(text) = serde_json::to_string(what) else {
        return false;
    };
    let text = Tag::String(text.as_str().into());
    let changed = nbt.get(&key.into()) != Some(&text);
    if changed {
        nbt.insert(key.into(), text);
    }
    changed
}

pub fn tank(nbt: &Compound, index: usize, capacity: u32) -> FluidTank {
    let mut tank = FluidTank::new(capacity);
    let Some(Tag::List(list)) = nbt.get(&FLUIDS.into()) else {
        return tank;
    };
    let Some(Tag::Compound(saved)) = list.get(index) else {
        return tank;
    };
    if let (Some(Tag::String(fluid)), Some(Tag::Int(amount))) =
        (saved.get(&"Fluid".into()), saved.get(&"Amount".into()))
        && let Ok(amount) = u32::try_from(*amount)
        && amount > 0
    {
        tank.contents = Some(FluidStack::new(fluid.to_string_lossy(), amount));
    }
    tank
}

pub fn set_tanks(nbt: &mut Compound, tanks: &[&FluidTank]) {
    let list = tanks.iter().map(|tank| {
        let mut saved = Compound::default();
        let fluid = tank.fluid_id().unwrap_or("minecraft:empty");
        saved.insert("Fluid".into(), Tag::String(fluid.into()));
        saved.insert("Amount".into(), Tag::Int(tank.amount_mb() as i32));
        Tag::Compound(saved)
    });
    nbt.insert(FLUIDS.into(), Tag::List(list.collect()));
}
