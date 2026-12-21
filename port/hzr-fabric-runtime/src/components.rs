//! Types for player attachments, typed components and nested inventories.
use super::*;
use game::{at, component, empty};
const AR: &str = "net/fabricmc/fabric/api/attachment/v1/AttachmentRegistry";
const AB: &str = "net/fabricmc/fabric/api/attachment/v1/AttachmentRegistry$Builder";
const AT: &str = "net/fabricmc/fabric/api/attachment/v1/AttachmentType";
const PLAYER: &str = "net/minecraft/world/entity/player/Player";
const STACK: &str = "net/minecraft/world/item/ItemStack";
const CONTENTS: &str = "net/minecraft/world/item/component/ItemContainerContents";
const TYPED: &str = "net/minecraft/core/component/TypedDataComponent";
const MAP: &str = "net/minecraft/core/component/DataComponentMap";
const BUILDER: &str = "net/minecraft/core/component/DataComponentMap$Builder";
pub fn typed(
    vm: &mut Vm,
    h: &mut Host,
    id: &str,
    bytes: &[u8],
    wire: &dyn NativeWire,
) -> Result<Value> {
    let ty = *h.game.components.get(id).ok_or("undeclared component")?;
    let codec = at(vm, ty, "#codec")?;
    let value = wire::decode(vm, h, codec, bytes, wire)?;
    vm.sequence(TYPED, &[ty, value])
}
fn copy(vm: &mut Vm, obj: Value, ty: &str, only_components: bool) -> Result<Value> {
    let out = vm.alloc(ty)?;
    for (k, v) in vm.obj(obj)?.fields.clone() {
        if !only_components || k.starts_with("#component/") {
            vm.set(out, &k, v)?;
        }
    }
    Ok(out)
}
pub(super) fn field(vm: &mut Vm, m: &Method) -> Result<Option<Value>> {
    Ok(Some(match (m.owner.as_str(), m.name.as_str()) {
        (CONTENTS | MAP, "EMPTY") => vm.intern(&m.owner, "empty")?,
        _ => return Ok(None),
    }))
}
pub(super) fn binding(
    h: &mut Host,
    vm: &mut Vm,
    m: &Method,
    o: Value,
    a: &[Value],
) -> Result<Option<Value>> {
    let (c, n) = (m.owner.as_str(), m.name.as_str());
    let value = match (c, n, a) {
        (AR, "create", [id, setup]) => {
            if !h.owns_id(vm.text(*id)?) {
                return Err("foreign attachment".into());
            }
            let builder = vm.alloc(AB)?;
            vm.apply(h, *setup, &[builder])?;
            let ty = vm.named(AT, &vm.text(*id)?.to_owned())?;
            if let Some(init) = vm.obj(builder)?.get("#factory") {
                vm.set(ty, "#factory", init)?;
            }
            ty
        }
        (AB, "initializer", [factory]) => {
            vm.set(o, "#factory", *factory)?;
            o
        }
        (AB, "persistent" | "copyOnDeath" | "syncWith", _) => o,
        (
            PLAYER
            | "net/minecraft/world/entity/Entity"
            | "net/fabricmc/fabric/api/attachment/v1/AttachmentTarget",
            "getAttachedOrCreate"
            | "getAttached"
            | "setAttached"
            | "removeAttached"
            | "hasAttached",
            [ty, ..],
        ) => {
            if vm.kind(*ty)? != AT {
                return Err("invalid attachment type".into());
            }
            let key = format!("#attachment/{}", ty.id()?);
            let old = vm.obj(o)?.get(&key).unwrap_or(Null);
            match n {
                "getAttachedOrCreate" if old == Null => {
                    let factory = if let Some(v) = a.get(1) {
                        *v
                    } else {
                        at(vm, *ty, "#factory")?
                    };
                    let v = vm.apply(h, factory, &[])?;
                    vm.set(o, &key, v)?;
                    v
                }
                "hasAttached" => I((old != Null) as i32),
                "setAttached" | "removeAttached" => {
                    vm.set(o, &key, a.get(1).copied().unwrap_or(Null))?;
                    old
                }
                _ => old,
            }
        }
        (TYPED, "type" | "value", []) => *vm
            .obj(o)?
            .elements
            .get(usize::from(n == "value"))
            .ok_or("typed component")?,
        (MAP, "builder", []) => vm.alloc(BUILDER)?,
        (BUILDER, "set", [ty, val]) => {
            vm.set(o, &component(*ty)?, *val)?;
            o
        }
        (BUILDER, "build", []) => copy(vm, o, MAP, true)?,
        (MAP, "get", [ty]) => vm.obj(o)?.get(&component(*ty)?).unwrap_or(Null),
        (MAP, "keySet" | "stream", []) => {
            let mut entries = Vec::new();
            for (key, v) in vm.obj(o)?.fields.clone() {
                if let Some(id) = key
                    .strip_prefix("#component/")
                    .and_then(|s| s.parse::<u32>().ok())
                    && v != Null
                {
                    let ty = Ref(id);
                    vm.obj(ty)?;
                    entries.push(if n == "keySet" {
                        ty
                    } else {
                        vm.sequence(TYPED, &[ty, v])?
                    });
                }
            }
            vm.sequence(
                if n == "keySet" {
                    "java/util/Set"
                } else {
                    "java/util/stream/Stream"
                },
                &entries,
            )?
        }
        (STACK, "getComponents", []) => copy(vm, o, MAP, true)?,
        (STACK, "copy", []) => {
            if o == empty(vm)? {
                o
            } else {
                copy(vm, o, STACK, false)?
            }
        }
        (STACK, "applyComponents", [map]) => {
            if o == empty(vm)? {
                return Err("empty stack".into());
            }
            for (k, v) in vm.obj(*map)?.fields.clone() {
                if k.starts_with("#component/") {
                    vm.set(o, &k, v)?;
                }
            }
            Void
        }
        (CONTENTS, "fromItems", [items]) => {
            vm.sequence(CONTENTS, &vm.obj(*items)?.elements.clone())?
        }
        (CONTENTS, "copyInto", [out]) => {
            let empty = empty(vm)?;
            let values = vm.obj(o)?.elements.clone();
            for (i, v) in vm.obj_mut(*out)?.elements.iter_mut().enumerate() {
                *v = values.get(i).copied().unwrap_or(empty);
            }
            Void
        }
        (CONTENTS, "itemCopies" | "nonEmptyItemCopyStream" | "nonEmptyItems", []) => {
            let mut values = vec![];
            for v in vm.obj(o)?.elements.clone() {
                if n == "itemCopies" || vm.obj(v)?.get("#count").unwrap_or(I(0)).int()? > 0 {
                    values.push(v);
                }
            }
            vm.sequence(
                if n == "nonEmptyItems" {
                    "java/util/List"
                } else {
                    "java/util/stream/Stream"
                },
                &values,
            )?
        }
        _ => return Ok(None),
    };
    Ok(Some(value))
}
