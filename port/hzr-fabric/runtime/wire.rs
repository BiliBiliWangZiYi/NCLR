//! Registry-dependent values use precisely the same stack and NBT readers
//! as vanilla play packets. No second guessing of component boundaries.
use super::FabricCodec;
use horizon_core::nbt::{self, JavaString, Tag};
use horizon_protocol::{
    buf::{Codec, Reader},
    item::{self, Component, Slot, Template},
    registry::Builtin,
};
use hzr_fabric_runtime::{Host, NativeWire, Stack, stack, tag};
use hzr_java_runtime::{
    Error, Result,
    Value::{self, *},
    Vm,
};

pub(super) struct Wire<'a> {
    pub ids: &'a Builtin,
    pub codecs: &'a [Option<FabricCodec>],
    pub depth: u8,
    pub blocks: Option<&'a super::blocks::Blocks>,
}
fn err(e: impl std::fmt::Display) -> Error {
    Error::new(e.to_string())
}
fn enter(depth: u8, left: &mut usize) -> Result<()> {
    if depth >= 24 || *left == 0 {
        return Err("guest tag limit".into());
    }
    *left -= 1;
    Ok(())
}
pub(super) fn unpack(vm: &mut Vm, n: &Tag, depth: u8, left: &mut usize) -> Result<Value> {
    enter(depth, left)?;
    let raw = match n {
        Tag::End => return Ok(Null),
        Tag::Byte(i) => I(*i as i32),
        Tag::Short(i) => I(*i as i32),
        Tag::Int(i) => I(*i),
        Tag::Long(i) => J(*i),
        Tag::Float(i) => F(f32::from_bits(*i)),
        Tag::Double(i) => D(f64::from_bits(*i)),
        Tag::String(s) => vm.string(&s.to_string().map_err(err)?)?,
        Tag::Compound(fields) => {
            let compound = tag::make(vm, 10, Null)?;
            for (key, child) in fields {
                let v = unpack(vm, child, depth + 1, left)?;
                tag::put(vm, compound, &key.to_string().map_err(err)?, v)?;
            }
            return Ok(compound);
        }
        Tag::List(list) => {
            let mut values = Vec::new();
            for child in list {
                values.push(unpack(vm, child, depth + 1, left)?);
            }
            vm.sequence("java/util/ArrayList", &values)?
        }
        Tag::ByteArray(bytes) if bytes.len() <= 65536 => vm.sequence(
            "[B",
            &bytes.iter().map(|b| I(*b as i8 as i32)).collect::<Vec<_>>(),
        )?,
        Tag::IntArray(a) if a.len() <= 16384 => {
            vm.sequence("[I", &a.iter().copied().map(I).collect::<Vec<_>>())?
        }
        Tag::LongArray(a) if a.len() <= 8192 => {
            vm.sequence("[J", &a.iter().copied().map(J).collect::<Vec<_>>())?
        }
        _ => return Err("guest array size".into()),
    };
    tag::make(vm, n.id(), raw)
}
fn pack(vm: &Vm, v: Value, depth: u8, left: &mut usize, bytes: &mut usize) -> Result<Tag> {
    enter(depth, left)?;
    let kind = tag::kind(vm, v)?;
    if kind == 10 {
        let mut fields = nbt::Compound::new();
        for (key, child) in tag::entries(vm, v)? {
            *bytes = bytes.checked_sub(key.len() + 3).ok_or("tag key size")?;
            fields.insert(
                JavaString::from(key),
                pack(vm, child, depth + 1, left, bytes)?,
            );
        }
        return Ok(Tag::Compound(fields));
    }
    let x = tag::raw(vm, v)?;
    Ok(match kind {
        1 => Tag::Byte(x.int()? as i8),
        2 => Tag::Short(x.int()? as i16),
        3 => Tag::Int(x.int()?),
        4 => Tag::Long(x.long()?),
        5 => Tag::Float(x.float()?.to_bits()),
        6 => Tag::Double(x.double()?.to_bits()),
        8 => {
            let s = vm.text(x)?;
            *bytes = bytes.checked_sub(s.len()).ok_or("tag string size")?;
            Tag::String(JavaString::from(s))
        }
        7 | 9 | 11 | 12 => {
            let a = &vm.obj(x)?.elements;
            let stride = match kind {
                11 => 4,
                12 => 8,
                _ => 1,
            };
            *bytes = bytes
                .checked_sub(a.len().saturating_mul(stride))
                .ok_or("tag array size")?;
            match kind {
                7 => Tag::ByteArray(
                    a.iter()
                        .map(|i| Ok(i.int()? as u8))
                        .collect::<Result<_>>()?,
                ),
                11 => Tag::IntArray(a.iter().map(|i| i.int()).collect::<Result<_>>()?),
                12 => Tag::LongArray(a.iter().map(|i| i.long()).collect::<Result<_>>()?),
                _ => Tag::List(
                    a.iter()
                        .map(|i| pack(vm, *i, depth + 1, left, bytes))
                        .collect::<Result<_>>()?,
                ),
            }
        }
        _ => return Err("invalid guest tag".into()),
    })
}
pub(super) fn snapshot(ids: &Builtin, s: &item::Stack) -> Result<Stack> {
    let id = ids
        .get("minecraft:item")
        .and_then(|ids| ids.name(s.item))
        .ok_or("bad item registry index")?
        .to_owned();
    let mut out = Stack {
        id,
        count: s.count,
        ..Default::default()
    };
    let types = ids.get("minecraft:data_component_type");
    let cached = if let Some(patch) = s.wire.0.as_deref() {
        Some(item::WirePatch::decode(patch).map_err(err)?)
    } else {
        None
    };
    let (added, removed) = cached
        .as_ref()
        .map_or((&s.added, &s.removed), |(a, b)| (a, b));
    for (i, v) in added {
        if let (Some(key), Component::Raw(bytes)) = (types.and_then(|t| t.name(*i)), v)
            && !key.starts_with("minecraft:")
        {
            out.components.insert(key.to_owned(), bytes.clone());
        }
    }
    out.removed.extend(
        removed
            .iter()
            .filter_map(|i| types?.name(*i).map(str::to_owned)),
    );
    Ok(out)
}
impl NativeWire for Wire<'_> {
    fn block_snapshot(
        &self,
        vm: &mut Vm,
        pos: [i32; 3],
    ) -> Result<Option<(String, String, Value)>> {
        if self.depth != 0 {
            return Ok(None);
        }
        match self.blocks {
            Some(blocks) => blocks.read(vm, pos),
            None => Ok(None),
        }
    }
    fn read(&self, vm: &mut Vm, h: &mut Host, kind: &str, src: &mut &[u8]) -> Result<Value> {
        if self.depth >= 12 {
            return Err("guest stack depth".into());
        }
        let next = Wire {
            depth: self.depth + 1,
            ..*self
        };
        let mut r = Reader::new(src).with_fabric(self.codecs);
        let name = |registry: &str, i| {
            self.ids
                .get(registry)
                .and_then(|t| t.name(i))
                .ok_or("unknown registry value")
        };
        let value = match kind {
            "ITEM_STACK" | "OPTIONAL_ITEM_STACK" => {
                let s = Slot::read(&mut r).map_err(err)?;
                if s.is_none() && kind == "ITEM_STACK" {
                    return Err("expected nonempty stack".into());
                }
                let s = s
                    .as_ref()
                    .map(|s| snapshot(self.ids, s))
                    .transpose()?
                    .unwrap_or_default();
                stack(vm, h, &s, &next)?
            }
            "ITEM_CONTAINER_CONTENTS" => {
                let n = r.count(256).map_err(err)?;
                let mut items = Vec::with_capacity(n);
                for _ in 0..n {
                    let s = if r.bool().map_err(err)? {
                        snapshot(self.ids, &Template::read(&mut r).map_err(err)?)?
                    } else {
                        Stack::default()
                    };
                    items.push(stack(vm, h, &s, &next)?);
                }
                vm.sequence(
                    "net/minecraft/world/item/component/ItemContainerContents",
                    &items,
                )?
            }
            "TYPED_COMPONENT" => {
                let (i, c) = item::read_fabric_typed(&mut r).map_err(err)?;
                let id = name("minecraft:data_component_type", i)?;
                let Component::Raw(bytes) = c else {
                    return Err("unsupported typed value".into());
                };
                hzr_fabric_runtime::typed(vm, h, id, &bytes, &next)?
            }
            "ITEM" => {
                let id = name("minecraft:item", r.varint().map_err(err)?)?;
                let item = if let Some(v) = h.game.items.get(id) {
                    *v
                } else {
                    vm.intern("net/minecraft/world/item/Item", id)?
                };
                let holder = vm.alloc("net/minecraft/core/Holder$Reference")?;
                vm.set(holder, "#value", item)?;
                holder
            }
            "FLUID_VARIANT" => {
                let i = item::read_fabric_variant(&mut r).map_err(err)?;
                vm.intern(
                    "net/fabricmc/fabric/api/transfer/v1/fluid/FluidVariant",
                    name("minecraft:fluid", i)?,
                )?
            }
            "NBT" | "COMPOUND_TAG" => {
                let tag = r.nbt().map_err(err)?;
                if kind == "COMPOUND_TAG" && !matches!(tag, Tag::Compound(_)) {
                    return Err("expected compound".into());
                }
                unpack(vm, &tag, 0, &mut 4096)?
            }
            _ => return Err(Error::new(format!("unbound codec {kind}"))),
        };
        vm.charge(r.position() as u64)?;
        *src = &src[r.position()..];
        Ok(value)
    }
    fn write(&self, vm: &Vm, kind: &str, v: Value, out: &mut Vec<u8>) -> Result<()> {
        match kind {
            "NBT" | "COMPOUND_TAG" => {
                let t = pack(vm, v, 0, &mut 4096, &mut 32767)?;
                if kind == "COMPOUND_TAG" && !matches!(t, Tag::Compound(_)) {
                    return Err("expected compound".into());
                }
                let limits = nbt::Limits {
                    max_bytes: 32767,
                    ..nbt::Limits::network()
                };
                out.extend(nbt::write_network(&t, limits).map_err(err)?);
            }
            _ => return Err(Error::new(format!("unbound output codec {kind}"))),
        }
        Ok(())
    }
}
