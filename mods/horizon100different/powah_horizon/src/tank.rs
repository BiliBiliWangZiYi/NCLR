//! Upstream's `Tank` with a validator, for the generators that hold one
//! fluid (Magmator: lava, Thermo Generator: water): one tank reached from
//! every side, its contents in the entity's saved `fluids` list (the game's
//! own tank layout, `{Fluid, Amount}`), and the bucket click on the block
//! (`FluidUtil.interactWithFluidHandler` in `useItemOn`).

use std::sync::Mutex;

use mod_api::{
    BlockSide, Compound, Direction, FluidKey, FluidResource, FluidStack, InteractionResult, ResourceHandler,
    ServerHost, Tag, Transaction, UseItemOnEvent, fluid_util,
};

use crate::energy_block::FLUIDS_KEY;

/// Every fluid a tank takes and its key, resolved at registration.
static KEYS: Mutex<Vec<(&'static str, FluidKey)>> = Mutex::new(Vec::new());

/// Resolves `fluid`'s key once, for [`Tank`] to match resources against.
pub(crate) fn register_fluid(registrar: &mut dyn mod_api::Registrar, fluid: &'static str) {
    let key = registrar.fluid_key(fluid);
    if let Ok(mut keys) = KEYS.lock()
        && !keys.iter().any(|(f, _)| *f == fluid)
    {
        keys.push((fluid, key));
    }
}

fn key_of(fluid: &str) -> Option<FluidKey> {
    KEYS.lock().ok()?.iter().find(|(f, _)| *f == fluid).map(|(_, k)| *k)
}

/// How much of `fluid` the saved tank holds, in mB.
pub(crate) fn amount(saved: &Tag, fluid: &str) -> u32 {
    let Some(Tag::List(list)) = saved.get(FLUIDS_KEY) else {
        return 0;
    };
    let Some(tank @ Tag::Compound(_)) = list.first() else {
        return 0;
    };
    match (tank.get("Fluid"), tank.get("Amount")) {
        (Some(Tag::String(id)), Some(Tag::Int(amount))) if id.to_string_lossy() == fluid => {
            u32::try_from(*amount).unwrap_or(0)
        }
        _ => 0,
    }
}

/// The saved `fluids` list for a tank holding `amount` mB of `fluid`.
pub(crate) fn fluids_tag(fluid: &str, amount: u32) -> Tag {
    let fluid = if amount > 0 { fluid } else { "minecraft:empty" };
    let entry = Compound::from([
        ("Fluid".into(), Tag::String(fluid.into())),
        ("Amount".into(), Tag::Int(i32::try_from(amount).unwrap_or(i32::MAX))),
    ]);
    Tag::List(vec![Tag::Compound(entry)])
}

/// One tank of `capacity` mB that takes only `fluid`, in and out on every side.
pub(crate) struct Tank {
    pub side: BlockSide,
    pub fluid: &'static str,
    pub capacity: u32,
}

impl Tank {
    fn held(&self, host: &mut dyn ServerHost) -> u32 {
        host.block_entity(self.side.level, self.side.pos)
            .and_then(|e| e.data(&*host))
            .map_or(0, |saved| amount(&Tag::Compound(saved), self.fluid).min(self.capacity))
    }

    fn store(&self, host: &mut dyn ServerHost, amount: u32) -> bool {
        let patch = Compound::from([(FLUIDS_KEY.into(), fluids_tag(self.fluid, amount))]);
        // The fluid's own slot comes right after the base energy slots in every tank block.
        crate::machine::merge_keeping_slots(host, &self.side, patch, |slots| {
            if let Some(slot) = slots.get_mut(crate::machine::BASE_DATA) {
                *slot = amount as i32;
            }
        })
    }

    fn takes(&self, resource: &FluidResource) -> bool {
        key_of(self.fluid).is_some_and(|key| resource.fluid().key() == Some(key))
    }
}

impl ResourceHandler<FluidResource> for Tank {
    fn size(&self, _: &mut dyn ServerHost) -> usize {
        1
    }

    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<FluidResource> {
        if index != 0 || self.held(host) == 0 {
            return None;
        }
        key_of(self.fluid).map(|key| FluidResource::of(&FluidStack::new(key, 1)))
    }

    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        if index == 0 { self.held(host) } else { 0 }
    }

    fn capacity(&self, _: &mut dyn ServerHost, index: usize, _: &FluidResource) -> u32 {
        if index == 0 { self.capacity } else { 0 }
    }

    fn is_valid(&self, _: &mut dyn ServerHost, index: usize, resource: &FluidResource) -> bool {
        index == 0 && self.takes(resource)
    }

    fn insert(&self, host: &mut dyn ServerHost, _: &Transaction, index: usize, resource: &FluidResource, amount: u32) -> u32 {
        if index != 0 || !self.takes(resource) {
            return 0;
        }
        let held = self.held(host);
        let went = amount.min(self.capacity.saturating_sub(held));
        if went > 0 && self.store(host, held + went) { went } else { 0 }
    }

    fn extract(&self, host: &mut dyn ServerHost, _: &Transaction, index: usize, resource: &FluidResource, amount: u32) -> u32 {
        if index != 0 || !self.takes(resource) {
            return 0;
        }
        let held = self.held(host);
        let came = amount.min(held);
        if came > 0 && self.store(host, held - came) { came } else { 0 }
    }
}

/// `useItemOn`: a bucket (any fluid container) fills or empties the tank;
/// anything else goes on to open the screen.
pub(crate) struct TankClick;

#[mod_api::horizon_part]
impl mod_api::BlockPart for TankClick {
    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        let player = host.player(click.player)?;
        let level = player.level(host)?;
        let side = Direction::ALL.into_iter().find(|d| d.normal() == click.hit.face);
        fluid_util::interact_with_fluid_handler(host, player, click.hand, level, click.pos, side)
            .then_some(InteractionResult::Success)
    }
}
