//! The 16384b fluid storage disk: the same storage, carried in the item's
//! component, and its fluid capability.
//!
//! Upstream the disk is inert without a Refined Storage Disk Drive, and the
//! drive reads its storage component. This port has no drive, so the disk's
//! interface is `/extradisks fluid disk …` on the held disk, and its item fluid
//! capability ([`ITEM_FLUIDS`]) lets another holder (a bucket swap in the
//! commands) fill or drain it.

use mod_api::{
    Component, FluidResource, Host, ItemPlace, ItemStack, ResourceHandler, ServerHost, Tag,
    Transaction,
};

use crate::codec;
use crate::format;
use crate::runtime::{self, FluidVariant, Resource, Storage};

/// The item component that carries a fluid disk's contents (`component_types`).
pub const COMPONENT: &str = "extradisks:fluid_storage";

/// The component's descriptor: the storage's saved lines, as a plain list tag.
pub struct SavedFluidStorage;

impl Component for SavedFluidStorage {
    type Value = Tag;

    fn id(&self) -> &str {
        COMPONENT
    }

    fn decode(&self, value: &Tag) -> Option<Tag> {
        Some(value.clone())
    }

    fn encode(&self, value: Tag) -> Tag {
        value
    }
}

/// The storage a disk carries; empty when it has no component.
pub fn read(stack: &ItemStack, rung: FluidVariant) -> Storage {
    let saved = stack
        .get(&SavedFluidStorage)
        .map(|tag| codec::saved_lines(Some(&tag)))
        .unwrap_or_default();
    Storage::parse(runtime::fluid_capacity_for(rung), &saved)
}

/// Write a storage into a disk's component; an empty disk loses the component.
pub fn write(stack: &mut ItemStack, storage: &Storage) {
    if storage.is_empty() {
        stack.remove(&SavedFluidStorage);
    } else {
        let _ = stack.set(&SavedFluidStorage, codec::lines_tag(&storage.encode()));
    }
}

/// The rung of `stack` when it is one of the fluid disks this slice implements.
pub fn rung_of(host: &dyn Host, stack: &ItemStack) -> Option<FluidVariant> {
    let rung = FluidVariant::from_disk_id(&stack.item().id(host))?;
    crate::fluid_block::RUNGS.contains(&rung).then_some(rung)
}

/// One line about the held disk, at `storage`.
pub fn describe(rung: FluidVariant, storage: &Storage) -> String {
    format::fluid_summary(
        &format!("The held {} fluid storage disk", rung.name()),
        storage,
    )
}

/// A fluid disk's one tank, as the item fluid capability reaches it.
pub struct FluidDiskHandler {
    /// The rung the disk is.
    pub rung: FluidVariant,
    /// Where the disk stack lives.
    pub place: ItemPlace,
}

impl FluidDiskHandler {
    fn storage(&self, host: &mut dyn ServerHost) -> Option<Storage> {
        let stack = self.place.stack(host)?;
        Some(read(&stack, self.rung))
    }

    fn fluid_id(&self, host: &mut dyn ServerHost, resource: &FluidResource) -> Option<String> {
        let key = resource.fluid().key()?;
        Some(key.id(&*host))
    }
}

impl ResourceHandler<FluidResource> for FluidDiskHandler {
    fn size(&self, _: &mut dyn ServerHost) -> usize {
        1
    }

    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<FluidResource> {
        if index != 0 {
            return None;
        }
        let stack = self.place.stack(host)?;
        let storage = read(&stack, self.rung);
        let entry = storage.entries().first()?;
        let key = host.fluid_key(entry.resource.id())?;
        Some(FluidResource::of(&mod_api::FluidStack::new(key, 1)))
    }

    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        if index != 0 {
            return 0;
        }
        self.storage(host).map_or(0, |storage| {
            u32::try_from(storage.total()).unwrap_or(u32::MAX)
        })
    }

    fn capacity(&self, host: &mut dyn ServerHost, index: usize, resource: &FluidResource) -> u32 {
        if index != 0 {
            return 0;
        }
        let Some(storage) = self.storage(host) else {
            return 0;
        };
        let Some(id) = self.fluid_id(host, resource) else {
            return 0;
        };
        if !storage.accepts(&Resource::new(id)) {
            return 0;
        }
        u32::try_from(runtime::fluid_capacity_for(self.rung)).unwrap_or(u32::MAX)
    }

    fn insert(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        index: usize,
        resource: &FluidResource,
        amount: u32,
    ) -> u32 {
        if index != 0 || resource.to_stack(amount).has_components() {
            return 0;
        }
        let Some(id) = self.fluid_id(host, resource) else {
            return 0;
        };
        let Some(mut storage) = self.storage(host) else {
            return 0;
        };
        let took = storage.insert(Resource::new(id), u64::from(amount));
        if took == 0 {
            return 0;
        }
        if self.place.edit(host, tx, |stack| write(stack, &storage)) {
            u32::try_from(took).unwrap_or(amount)
        } else {
            0
        }
    }

    fn extract(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        index: usize,
        resource: &FluidResource,
        amount: u32,
    ) -> u32 {
        if index != 0 {
            return 0;
        }
        let Some(id) = self.fluid_id(host, resource) else {
            return 0;
        };
        let Some(mut storage) = self.storage(host) else {
            return 0;
        };
        let took = storage.extract(&Resource::new(id), u64::from(amount));
        if took == 0 {
            return 0;
        }
        if self.place.edit(host, tx, |stack| write(stack, &storage)) {
            u32::try_from(took).unwrap_or(amount)
        } else {
            0
        }
    }
}
