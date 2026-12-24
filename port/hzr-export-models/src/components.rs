//! Read simple DataComponentType stream codec declarations without running
//! any Java. Treat a layout as known only if the exact builder and registry
//! call refer to the same static field. No guesses from names or wire IDs.
use crate::classfile::{self, ClassFile};
use std::collections::BTreeMap;

const BUILDER: &str = "net/minecraft/core/component/DataComponentType$Builder";
const CODECS: &str = "net/minecraft/network/codec/ByteBufCodecs";
type Field = (String, String, String);

// Skip methods with switches, wide instructions or incomplete operands.
// Decoding ends at a method boundary, never at an arbitrary byte pattern.
pub(crate) fn instructions(mut code: &[u8]) -> Option<Vec<(u8, usize)>> {
    let mut out = Vec::new();
    while let Some(&op) = code.first() {
        let len = match op {
            0x10 | 0x12 | 0x15..=0x19 | 0x36..=0x3a | 0xa9 | 0xbc => 2,
            0x11
            | 0x13
            | 0x14
            | 0x84
            | 0x99..=0xa8
            | 0xb2..=0xb8
            | 0xbb
            | 0xbd
            | 0xc0
            | 0xc1
            | 0xc6
            | 0xc7 => 3,
            0xc5 => 4,
            0xb9 | 0xba | 0xc8 | 0xc9 => 5,
            0xaa | 0xab | 0xc4 | 0xca.. => return None,
            _ => 1,
        };
        let index = match code.get(..len)? {
            [_, high, low, ..] => u16::from_be_bytes([*high, *low]) as usize,
            [_, byte] => usize::from(*byte),
            _ => 0,
        };
        out.push((op, index));
        code = &code[len..];
    }
    Some(out)
}

fn field(class: &ClassFile, index: usize) -> Option<Field> {
    let f = classfile::field_ref(&class.constants, index)?;
    (f.0 == class.name
        && f.1.len() <= 128
        && f.2 == "Lnet/minecraft/core/component/DataComponentType;")
        .then_some(f)
}

fn call(class: &ClassFile, index: usize, owner: &str, method: &str) -> bool {
    classfile::method_ref(&class.constants, index)
        .is_some_and(|(c, m, _)| c == owner && m == method)
}

/// Map identifiers to a small vocabulary of primitive stream codecs. An
/// absent or ambiguous declaration remains unsupported. The runtime validates
/// the vocabulary independently and only uses the active JAR's namespace.
pub fn component_codecs(bytes: &[u8]) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    if bytes.len() > 256 * 1024 || !bytes.windows(19).any(|w| w == b"networkSynchronized") {
        return out;
    }
    let Ok(c) = classfile::parse_limited(bytes) else {
        return out;
    };
    let mut layouts = BTreeMap::new();
    let mut keys = Vec::new();
    for method in &c.methods {
        let Some(code) = method
            .code
            .as_ref()
            .and_then(|body| instructions(&body.bytes))
        else {
            continue;
        };
        for ops in code.windows(4) {
            let &[(0xb2, source), (0xb6, sync), (0xb6, build), (0xb3, target)] = ops else {
                continue;
            };
            if !call(&c, sync, BUILDER, "networkSynchronized") || !call(&c, build, BUILDER, "build")
            {
                continue;
            }
            let Some(f) = field(&c, target) else {
                continue;
            };
            let Some((owner, name, _)) = classfile::field_ref(&c.constants, source) else {
                continue;
            };
            if owner == CODECS {
                layouts
                    .entry(f)
                    .and_modify(|v: &mut String| v.clear())
                    .or_insert(name);
            }
        }
        for ops in code.windows(5) {
            let &[(0xb2, source), (0xb8, collect), (0xb6, sync), (0xb6, build), (0xb3, target)] =
                ops
            else {
                continue;
            };
            if !call(&c, collect, CODECS, "collection")
                || !call(&c, sync, BUILDER, "networkSynchronized")
                || !call(&c, build, BUILDER, "build")
            {
                continue;
            }
            let Some(f) = field(&c, target) else {
                continue;
            };
            if classfile::field_ref(&c.constants, source).is_some_and(|(owner, name, _)| {
                owner == "net/minecraft/core/BlockPos" && name == "STREAM_CODEC"
            }) {
                layouts
                    .entry(f)
                    .and_modify(|v| v.clear())
                    .or_insert("BLOCK_POS_LIST".into());
            }
        }
        for ops in code.windows(6) {
            let &[(0xb2, registry), (0x12 | 0x13, ns), (0x12 | 0x13, path), (0xb8, ident), (0xb2, source), (0xb8, register)] =
                ops
            else {
                continue;
            };
            if !call(
                &c,
                ident,
                "net/minecraft/resources/Identifier",
                "fromNamespaceAndPath",
            ) || !call(&c, register, "net/minecraft/core/Registry", "register")
            {
                continue;
            }
            if !classfile::field_ref(&c.constants, registry).is_some_and(|(owner, name, _)| {
                owner == "net/minecraft/core/registries/BuiltInRegistries"
                    && name == "DATA_COMPONENT_TYPE"
            }) {
                continue;
            }
            let Some(f) = field(&c, source) else {
                continue;
            };
            let Some(ns) = classfile::string_constant(&c.constants, ns) else {
                continue;
            };
            let Some(path) = classfile::string_constant(&c.constants, path) else {
                continue;
            };
            if ns.len() <= 64 && path.len() <= 256 {
                keys.push((f, format!("{ns}:{path}")));
            }
            if keys.len() > 512 {
                return BTreeMap::new();
            }
        }
    }
    for (field, key) in keys {
        if let Some(layout) = layouts
            .get(&field)
            .filter(|s| !s.is_empty() && s.len() <= 32)
        {
            out.entry(key)
                .and_modify(|s| s.clear())
                .or_insert_with(|| layout.clone());
        }
    }
    out
}
