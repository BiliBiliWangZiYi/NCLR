//! NBT values retained by client callbacks. The protocol adapter does the
//! network encoding, including string and packet size checks.
use super::*;
use game::TAG;

const KINDS: [&str; 13] = [
    "End",
    "Byte",
    "Short",
    "Int",
    "Long",
    "Float",
    "Double",
    "ByteArray",
    "String",
    "List",
    "Compound",
    "IntArray",
    "LongArray",
];
pub fn kind(vm: &Vm, value: Value) -> Result<u8> {
    let name = vm
        .kind(value)?
        .strip_prefix("net/minecraft/nbt/")
        .and_then(|x| x.strip_suffix("Tag"))
        .ok_or("expected NBT tag")?;
    KINDS
        .iter()
        .position(|&k| k == name)
        .map(|i| i as u8)
        .ok_or_else(|| "unknown NBT type".into())
}
pub fn make(vm: &mut Vm, kind: u8, raw: Value) -> Result<Value> {
    let ty = KINDS.get(usize::from(kind)).ok_or("unknown tag type")?;
    let tag = vm.alloc(&format!("net/minecraft/nbt/{ty}Tag"))?;
    if raw != Null {
        vm.set(tag, "#nbt", raw)?;
    }
    Ok(tag)
}
pub fn put(vm: &mut Vm, tag: Value, key: &str, v: Value) -> Result<Value> {
    if key.len() > 1024 || vm.obj(tag)?.fields.len() >= 1024 {
        return Err("tag limit".into());
    }
    let k = format!("#k/{key}");
    let old = vm.obj(tag)?.get(&k).unwrap_or(Null);
    if v == Null {
        vm.obj_mut(tag)?.fields.remove(&k);
    } else {
        vm.set(tag, &k, v)?;
    }
    Ok(old)
}
pub fn entries(vm: &Vm, tag: Value) -> Result<impl Iterator<Item = (&str, Value)>> {
    Ok(vm
        .obj(tag)?
        .fields
        .iter()
        .filter_map(|(s, v)| s.strip_prefix("#k/").map(|s| (s, *v))))
}
pub fn raw(vm: &Vm, tag: Value) -> Result<Value> {
    vm.obj(tag)?
        .get("#nbt")
        .ok_or_else(|| "invalid nbt value".into())
}
pub(super) fn binding(vm: &mut Vm, m: &Method, o: Value, a: &[Value]) -> Result<Option<Value>> {
    let (c, n) = (m.owner.as_str(), m.name.as_str());
    if c != TAG {
        return Ok(None);
    }
    let suffix = |s: &str| {
        KINDS
            .iter()
            .position(|&k| k == if s == "Boolean" { "Byte" } else { s })
            .map(|i| i as u8)
    };
    let ret = match (n, a) {
        ("<init>", []) => Void,
        ("isEmpty", []) => I(entries(vm, o)?.next().is_none() as i32),
        ("size", []) => I(entries(vm, o)?.count() as i32),
        ("put", [k, v]) => {
            kind(vm, *v)?;
            put(vm, o, &vm.text(*k)?.to_owned(), *v)?
        }
        ("remove", [k]) => {
            put(vm, o, &vm.text(*k)?.to_owned(), Null)?;
            Void
        }
        (n, [k, v]) if n.starts_with("put") && suffix(&n[3..]).is_some() => {
            let tag = make(vm, suffix(&n[3..]).ok_or("tag type")?, *v)?;
            put(vm, o, &vm.text(*k)?.to_owned(), tag)?;
            Void
        }
        (_, [k, ..]) => {
            let value = vm
                .obj(o)?
                .get(&format!("#k/{}", vm.text(*k)?))
                .unwrap_or(Null);
            match n {
                "get" => value,
                "contains" => I((value != Null) as i32),
                "getCompoundOrEmpty" => {
                    if kind(vm, value).ok() == Some(10) {
                        value
                    } else {
                        vm.alloc(TAG)?
                    }
                }
                _ if n.starts_with("get") && n.ends_with("Or") && n.len() > 5 => {
                    let Some(ty) = suffix(&n[3..n.len() - 2]) else {
                        return Ok(None);
                    };
                    if kind(vm, value).ok() == Some(ty) {
                        raw(vm, value)?
                    } else {
                        *a.get(1).ok_or("tag default")?
                    }
                }
                _ => return Ok(None),
            }
        }
        _ => return Ok(None),
    };
    Ok(Some(ret))
}
