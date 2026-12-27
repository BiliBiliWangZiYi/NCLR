//! Fabric fluid transfer values. Variants are interned by fluid id and never
//! carry a live storage or world handle.
use super::*;
use game::at;

const VARIANT: &str = "net/fabricmc/fabric/api/transfer/v1/fluid/FluidVariant";
const TRANSFER: &str = "net/fabricmc/fabric/api/transfer/v1/storage/TransferVariant";
const STORAGE: &str = "net/fabricmc/fabric/api/transfer/v1/fluid/FluidStorage";
const STORAGE_UTIL: &str = "net/fabricmc/fabric/api/transfer/v1/fluid/FluidStorageUtil";
const SINGLE: &str = "net/fabricmc/fabric/api/transfer/v1/fluid/base/SingleFluidStorage";
const SINGLE_VARIANT: &str = "net/fabricmc/fabric/api/transfer/v1/storage/base/SingleVariantStorage";
const EMPTY_STORAGE: &str = "net/fabricmc/fabric/api/transfer/v1/fluid/base/EmptyItemFluidStorage";
const FULL_STORAGE: &str = "net/fabricmc/fabric/api/transfer/v1/fluid/base/FullItemFluidStorage";
const BLOCK_LOOKUP: &str = "net/fabricmc/fabric/api/lookup/v1/block/BlockApiLookup";
const ITEM_LOOKUP: &str = "net/fabricmc/fabric/api/lookup/v1/item/ItemApiLookup";
const EVENT: &str = "net/fabricmc/fabric/api/event/Event";
const FLUID: &str = "net/minecraft/world/level/material/Fluid";
const ID: &str = "net/minecraft/resources/Identifier";
const CODEC: &str = "com/mojang/serialization/Codec";
const STREAM: &str = "net/minecraft/network/codec/StreamCodec";
const PATCH: &str = "net/minecraft/core/component/DataComponentPatch";
const MAP: &str = "net/minecraft/core/component/DataComponentMap";

fn fluid_id(vm: &Vm, fluid: Value) -> Result<String> {
    if let Some(id) = vm.obj(fluid)?.get("#id") {
        return Ok(vm.text(id)?.to_owned());
    }
    Ok(vm.text(fluid)?.to_owned())
}
fn variant(vm: &mut Vm, id: &str) -> Result<Value> {
    vm.intern(VARIANT, id)
}
fn fluid_for(h: &Host, vm: &mut Vm, id: &str) -> Result<Value> {
    if let Some(&fluid) = h.game.registered.get(&format!("FLUID/{id}")) {
        return Ok(fluid);
    }
    vm.intern(FLUID, id)
}
fn empty_patch(vm: &mut Vm) -> Result<Value> {
    let patch = vm.intern(PATCH, "EMPTY")?;
    if vm.obj(patch)?.get("#map").is_none() {
        let map = vm.alloc(MAP)?;
        vm.set(patch, "#map", map)?;
    }
    Ok(patch)
}
pub(super) fn field(vm: &mut Vm, m: &Method) -> Result<Option<Value>> {
    let v = match (m.owner.as_str(), m.name.as_str()) {
        (STORAGE, "SIDED") => {
            let v = vm.intern(BLOCK_LOOKUP, "fabric:fluid_storage/sided")?;
            if vm.obj(v)?.get("#id").is_none() {
                let id = vm.intern(ID, "fabric:fluid_storage/sided")?;
                vm.set(v, "#id", id)?;
            }
            v
        }
        (STORAGE, "ITEM") => {
            let v = vm.intern(ITEM_LOOKUP, "fabric:fluid_storage/item")?;
            if vm.obj(v)?.get("#id").is_none() {
                let id = vm.intern(ID, "fabric:fluid_storage/item")?;
                vm.set(v, "#id", id)?;
            }
            v
        }
        (STORAGE, "GENERAL_COMBINED_PROVIDER") => {
            vm.intern(EVENT, "net/fabricmc/fabric/api/transfer/v1/fluid/FluidStorage.GENERAL_COMBINED_PROVIDER")?
        }
        (VARIANT, "CODEC") => vm.intern(CODEC, "net/fabricmc/fabric/api/transfer/v1/fluid/FluidVariant.CODEC")?,
        (VARIANT, "PACKET_CODEC") => vm.intern(STREAM, "FLUID_VARIANT")?,
        _ => return Ok(None),
    };
    Ok(Some(v))
}
pub(super) fn binding(
    h: &mut Host,
    vm: &mut Vm,
    m: &Method,
    o: Value,
    a: &[Value],
) -> Result<Option<Value>> {
    let c = m.owner.as_str();
    let n = m.name.as_str();
    let v = match (c, n, a) {
        (VARIANT, "blank", []) => variant(vm, "minecraft:empty")?,
        (VARIANT, "of", [fluid]) => {
            let id = fluid_id(vm, *fluid)?;
            variant(vm, &id)?
        }
        (VARIANT, "of", [fluid, _]) => {
            let id = fluid_id(vm, *fluid)?;
            variant(vm, &id)?
        }
        (VARIANT, "getFluid", []) => {
            let id = vm.text(o)?.to_owned();
            fluid_for(h, vm, &id)?
        }
        (VARIANT, "typeHolder", []) => {
            let id = vm.text(o)?.to_owned();
            let fluid = fluid_for(h, vm, &id)?;
            let holder = vm.alloc("net/minecraft/core/Holder$Reference")?;
            vm.set(holder, "#value", fluid)?;
            holder
        }
        (VARIANT, "withComponents", [_]) => o,
        (VARIANT | TRANSFER, "isBlank", []) => I((vm.text(o)? == "minecraft:empty") as i32),
        (VARIANT | TRANSFER, "getObject", []) => {
            let id = vm.text(o)?.to_owned();
            fluid_for(h, vm, &id)?
        }
        (VARIANT | TRANSFER, "getComponentsPatch", []) => empty_patch(vm)?,
        (VARIANT | TRANSFER, "getComponents", []) => vm.alloc(MAP)?,
        (VARIANT | TRANSFER, "hasComponents", []) => I(0),
        (VARIANT | TRANSFER, "componentsMatch", [_]) => I(1),
        (VARIANT | TRANSFER, "isOf", [fluid]) => {
            let id = fluid_id(vm, *fluid)?;
            I((vm.text(o)? == id) as i32)
        }
        (STORAGE, "combinedItemApiProvider", [item]) => {
            let id = vm
                .obj(*item)?
                .get("#id")
                .and_then(|v| vm.text(v).ok())
                .map(str::to_owned)
                .unwrap_or_else(|| vm.text(*item).unwrap_or("unknown").to_owned());
            vm.intern(EVENT, &format!("FluidStorage.combinedItemApiProvider/{id}"))?
        }
        (STORAGE_UTIL, "interactWithFluidStorage", _) => I(0),
        (BLOCK_LOOKUP | ITEM_LOOKUP, "registerSelf" | "registerForBlocks" | "registerForBlockEntities"
            | "registerForBlockEntity" | "registerForItems" | "registerFallback", _) => Void,
        (BLOCK_LOOKUP | ITEM_LOOKUP, "find" | "getProvider", _) => Null,
        (BLOCK_LOOKUP | ITEM_LOOKUP, "getId", []) => {
            if let Some(id) = vm.obj(o)?.get("#id") {
                id
            } else {
                vm.intern(ID, "fabric:fluid_storage")?
            }
        }
        (BLOCK_LOOKUP | ITEM_LOOKUP, "apiClass" | "contextClass", []) => {
            vm.intern("java/lang/Class", "java/lang/Object")?
        }
        (SINGLE, "<init>", []) => {
            let __t1 = variant(vm, "minecraft:empty")?;
            vm.set(o, "#variant", __t1)?;
            vm.set(o, "#amount", J(0))?;
            vm.set(o, "#capacity", J(0))?;
            Void
        }
        (SINGLE, "withFixedCapacity", [J(capacity), callback]) => {
            let storage = vm.alloc(SINGLE)?;
            let __t2 = variant(vm, "minecraft:empty")?;
            vm.set(storage, "#variant", __t2)?;
            vm.set(storage, "#amount", J(0))?;
            vm.set(storage, "#capacity", J(*capacity))?;
            vm.set(storage, "#onFinalCommit", *callback)?;
            storage
        }
        (SINGLE | SINGLE_VARIANT, "getBlankVariant", []) => variant(vm, "minecraft:empty")?,
        (SINGLE, "readValue" | "writeValue", _) => Void,
        (SINGLE | SINGLE_VARIANT, "getResource", []) => {
            vm.obj(o)?.get("#variant").unwrap_or(variant(vm, "minecraft:empty")?)
        }
        (SINGLE | SINGLE_VARIANT, "getAmount", []) => vm.obj(o)?.get("#amount").unwrap_or(J(0)),
        (SINGLE | SINGLE_VARIANT, "getCapacity", []) => vm.obj(o)?.get("#capacity").unwrap_or(J(0)),
        (SINGLE | SINGLE_VARIANT, "isResourceBlank", []) => {
            let v = vm.obj(o)?.get("#variant").unwrap_or(Null);
            I((v == Null || vm.text(v).ok() == Some("minecraft:empty")) as i32)
        }
        (SINGLE | SINGLE_VARIANT, "insert", [v, J(amount), ..]) => {
            let cur = vm.obj(o)?.get("#amount").unwrap_or(J(0)).long()?;
            let cap = vm.obj(o)?.get("#capacity").unwrap_or(J(0)).long()?;
            let cur_var = vm.obj(o)?.get("#variant").unwrap_or(Null);
            let blank = cur_var == Null || vm.text(cur_var).ok() == Some("minecraft:empty");
            let same = blank || vm.text(cur_var).ok() == vm.text(*v).ok();
            if !same || *amount <= 0 {
                J(0)
            } else {
                let space = (cap - cur).max(0);
                let inserted = (*amount).min(space);
                if inserted > 0 {
                    vm.set(o, "#variant", *v)?;
                    vm.set(o, "#amount", J(cur + inserted))?;
                }
                J(inserted)
            }
        }
        (SINGLE | SINGLE_VARIANT, "extract", [v, J(amount), ..]) => {
            let cur = vm.obj(o)?.get("#amount").unwrap_or(J(0)).long()?;
            let cur_var = vm.obj(o)?.get("#variant").unwrap_or(Null);
            let blank = cur_var == Null || vm.text(cur_var).ok() == Some("minecraft:empty");
            if blank || vm.text(cur_var).ok() != vm.text(*v).ok() || *amount <= 0 {
                J(0)
            } else {
                let extracted = (*amount).min(cur).max(0);
                let left = cur - extracted;
                vm.set(o, "#amount", J(left))?;
                if left == 0 {
                    let empty = variant(vm, "minecraft:empty")?;
                    vm.set(o, "#variant", empty)?;
                }
                J(extracted)
            }
        }
        (EMPTY_STORAGE, "<init>", [context, item, fluid, J(amount)])
            if m.desc.contains("Lnet/minecraft/world/item/Item;") =>
        {
            vm.set(o, "#context", *context)?;
            vm.set(o, "#emptyItem", *item)?;
            vm.set(o, "#insertableFluid", *fluid)?;
            vm.set(o, "#insertableAmount", J(*amount))?;
            let empty = variant(vm, "minecraft:empty")?;
            vm.set(o, "#variant", empty)?;
            vm.set(o, "#amount", J(0))?;
            vm.set(o, "#capacity", J(*amount))?;
            Void
        }
        (EMPTY_STORAGE, "<init>", [context, mapping, fluid, J(amount)])
            if m.desc.contains("Ljava/util/function/Function;") =>
        {
            vm.set(o, "#context", *context)?;
            vm.set(o, "#emptyToFullMapping", *mapping)?;
            vm.set(o, "#insertableFluid", *fluid)?;
            vm.set(o, "#insertableAmount", J(*amount))?;
            let empty = variant(vm, "minecraft:empty")?;
            vm.set(o, "#variant", empty)?;
            vm.set(o, "#amount", J(0))?;
            vm.set(o, "#capacity", J(*amount))?;
            Void
        }
        (EMPTY_STORAGE, "getBlankVariant", []) => variant(vm, "minecraft:empty")?,
        (EMPTY_STORAGE, "getResource", []) => at(vm, o, "#variant")?,
        (EMPTY_STORAGE, "getAmount", []) => at(vm, o, "#amount")?,
        (EMPTY_STORAGE, "getCapacity", []) => at(vm, o, "#capacity")?,
        (EMPTY_STORAGE, "isResourceBlank", []) => {
            let amount = vm.obj(o)?.get("#amount").unwrap_or(J(0)).long()?;
            I((amount <= 0) as i32)
        }
        (EMPTY_STORAGE, "insert", [v, J(amount), ..]) => {
            let cur = vm.obj(o)?.get("#amount").unwrap_or(J(0)).long()?;
            let cap = vm.obj(o)?.get("#capacity").unwrap_or(J(0)).long()?;
            let insertable = vm.obj(o)?.get("#insertableFluid").unwrap_or(Null);
            let wanted = fluid_id(vm, *v)?;
            let allowed = if insertable == Null {
                String::new()
            } else {
                fluid_id(vm, insertable)?
            };
            if *amount <= 0 || wanted != allowed {
                J(0)
            } else {
                let space = (cap - cur).max(0);
                let inserted = (*amount).min(space);
                if inserted > 0 {
                    vm.set(o, "#variant", *v)?;
                    vm.set(o, "#amount", J(cur + inserted))?;
                }
                J(inserted)
            }
        }
        (EMPTY_STORAGE, "extract", _) => J(0),
        (FULL_STORAGE, "<init>", [context, item, fluid, J(amount)])
            if m.desc.contains("Lnet/minecraft/world/item/Item;") =>
        {
            vm.set(o, "#context", *context)?;
            vm.set(o, "#fullItem", *item)?;
            vm.set(o, "#containedFluid", *fluid)?;
            vm.set(o, "#containedAmount", J(*amount))?;
            let id = fluid_id(vm, *fluid)?;
            let contained = variant(vm, &id)?;
            vm.set(o, "#variant", contained)?;
            vm.set(o, "#amount", J(*amount))?;
            vm.set(o, "#capacity", J(*amount))?;
            Void
        }
        (FULL_STORAGE, "<init>", [context, mapping, fluid, J(amount)])
            if m.desc.contains("Ljava/util/function/Function;") =>
        {
            vm.set(o, "#context", *context)?;
            vm.set(o, "#fullToEmptyMapping", *mapping)?;
            vm.set(o, "#containedFluid", *fluid)?;
            vm.set(o, "#containedAmount", J(*amount))?;
            let id = fluid_id(vm, *fluid)?;
            let contained = variant(vm, &id)?;
            vm.set(o, "#variant", contained)?;
            vm.set(o, "#amount", J(*amount))?;
            vm.set(o, "#capacity", J(*amount))?;
            Void
        }
        (FULL_STORAGE, "getBlankVariant", []) => variant(vm, "minecraft:empty")?,
        (FULL_STORAGE, "isResourceBlank", []) => {
            let amount = vm.obj(o)?.get("#amount").unwrap_or(J(0)).long()?;
            I((amount <= 0) as i32)
        }
        (FULL_STORAGE, "getResource", []) => at(vm, o, "#variant")?,
        (FULL_STORAGE, "getAmount", []) => at(vm, o, "#amount")?,
        (FULL_STORAGE, "getCapacity", []) => at(vm, o, "#capacity")?,
        (FULL_STORAGE, "insert", _) => J(0),
        (FULL_STORAGE, "extract", [v, J(amount), ..]) => {
            let cur = vm.obj(o)?.get("#amount").unwrap_or(J(0)).long()?;
            let cur_var = vm.obj(o)?.get("#variant").unwrap_or(Null);
            let blank = cur_var == Null || vm.text(cur_var).ok() == Some("minecraft:empty");
            if blank || *amount <= 0 || vm.text(cur_var).ok() != vm.text(*v).ok() {
                J(0)
            } else {
                let extracted = (*amount).min(cur).max(0);
                let left = cur - extracted;
                vm.set(o, "#amount", J(left))?;
                if left == 0 {
                    let empty = variant(vm, "minecraft:empty")?;
                    vm.set(o, "#variant", empty)?;
                }
                J(extracted)
            }
        }
        _ => return Ok(None),
    };
    Ok(Some(v))
}
