//! Recover static, no-argument LayerDefinition factories from an audited
//! mod. The caller authenticates the archive, as for the vanilla exporter.
use super::*;
use std::io::{Cursor, Read};

const FACTORY: &str = "()Lnet/minecraft/client/model/geom/builders/LayerDefinition;";
const MESH: &str = "net/minecraft/client/model/geom/builders/MeshDefinition";

// Only constant forward branches (e.g. an adult vs baby layer) can be
// evaluated. No side effects or control flow outside the model subset.
pub(super) fn allowed_op(ins: &Ins, at: usize, locals: usize) -> bool {
    match ins.op {
        0x00..=0x08
        | 0x0b..=0x0d
        | 0x10..=0x13
        | 0x57
        | 0x59
        | 0xb0
        | 0xb2
        | 0xb6..=0xb8
        | 0xbb => true,
        0x15 | 0x17 | 0x19 | 0x36 | 0x38 | 0x3a => (ins.operand as usize) < locals,
        0x1a..=0x1d | 0x22..=0x25 | 0x2a..=0x2d => (((ins.op - 0x1a) % 4) as usize) < locals,
        0x3b..=0x3e | 0x43..=0x46 | 0x4b..=0x4e => (((ins.op - 0x3b) % 4) as usize) < locals,
        0x99 | 0x9a | 0xa7 => ins.target > at,
        _ => false,
    }
}

pub(super) fn builder_call(op: u8, owner: &str, name: &str, argc: usize) -> bool {
    let Some(owner) = owner.strip_prefix("net/minecraft/client/model/geom/") else {
        return false;
    };
    matches!(
        (op, owner, name, argc),
        (0xb7, "builders/MeshDefinition", "<init>", 0)
            | (0xb7, "builders/CubeDeformation", "<init>", 1 | 3)
            | (0xb6, "builders/MeshDefinition", "getRoot", 0)
            | (0xb6, "builders/PartDefinition", "addOrReplaceChild", 3)
            | (0xb6, "builders/PartDefinition", "getChild", 1)
            | (0xb6, "builders/CubeListBuilder", "texOffs", 2)
            | (0xb6, "builders/CubeListBuilder", "mirror", 0 | 1)
            | (0xb6, "builders/CubeListBuilder", "addBox", 6..=10)
            | (0xb6, "builders/CubeDeformation", "extend", 1 | 3)
            | (0xb8, "builders/CubeListBuilder", "create", 0)
            | (0xb8, "PartPose", "offset" | "rotation", 3)
            | (0xb8, "PartPose", "offsetAndRotation", 6)
            | (0xb8, "builders/LayerDefinition", "create", 3)
    )
}

fn bake(layer: &LayerState, remaining: &mut usize) -> Result<Value, String> {
    if !(1..=8192).contains(&layer.tex.0) || !(1..=8192).contains(&layer.tex.1) {
        return Err("invalid texture size".into());
    }
    let root = layer.mesh.borrow().root.clone();
    let mut pending = vec![(root.clone(), 0)];
    let mut cost = 0;
    let mut cubes = 0;
    while let Some((part, depth)) = pending.pop() {
        let part = part.borrow();
        cubes += part.cubes.len();
        cost += 1 + part.cubes.len();
        if depth > 40 || cost > 2048 || cost > *remaining {
            return Err("model geometry limit".into());
        }
        pending.extend(
            part.children
                .iter()
                .map(|(_, child)| (child.clone(), depth + 1)),
        );
    }
    if cubes == 0 || root.borrow().children.is_empty() {
        return Err("empty model".into());
    }
    *remaining -= cost;
    Ok(part_json(&root, layer.tex))
}

/// Strict import for a pinned profile. Any unsupported layer rejects the import.
pub fn static_layers(bytes: &[u8]) -> Result<BTreeMap<String, Value>, String> {
    scan_static_layers(bytes)?
        .into_iter()
        .map(|(key, value)| {
            let layer = value.map_err(|e| format!("{key}: {e}"))?;
            Ok((key, layer))
        })
        .collect()
}

/// Report each factory separately for compatibility tests on audited JARs.
/// Discovery does not rely on conventional class or method names.
pub fn scan_static_layers(bytes: &[u8]) -> Result<BTreeMap<String, Result<Value, String>>, String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
    if archive.len() > 8192 {
        return Err("model archive entry limit".into());
    }
    let mut classes = BTreeMap::new();
    let mut factories = Vec::new();
    let mut remaining = 16 * 1024 * 1024u64;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let path = entry.name().map_err(|e| e.to_string())?.into_owned();
        let Some(internal) = path.strip_suffix(".class") else {
            continue;
        };
        if entry.size() > remaining.min(1024 * 1024) {
            return Err(format!("model archive class limit: {path}"));
        }
        let mut data = Vec::new();
        let size = entry.size();
        entry
            .by_ref()
            .take(size + 1)
            .read_to_end(&mut data)
            .map_err(|e| e.to_string())?;
        if data.len() as u64 != size {
            return Err(format!("invalid class size: {path}"));
        }
        remaining -= size;
        if ![FACTORY, MESH]
            .iter()
            .any(|s| data.windows(s.len()).any(|b| b == s.as_bytes()))
        {
            continue;
        }
        let class = Rc::new(classfile::parse(&data).map_err(|e| format!("{path}: {e}"))?);
        if class.name != internal || classes.contains_key(internal) {
            return Err(format!("ambiguous class: {path}"));
        }
        for method in &class.methods {
            if method.access & 8 != 0 && method.descriptor == FACTORY {
                factories.push((class.clone(), method.clone()));
            }
        }
        classes.insert(internal.to_owned(), Some(class));
    }
    if factories.is_empty() {
        return Err("no supported static LayerDefinition factory".into());
    }
    if factories.len() > 128 {
        return Err(format!(
            "unsupported number of static model factories: {}",
            factories.len()
        ));
    }
    let mut vm = Vm::new(JarFiles {
        files: None,
        classes: RefCell::new(classes),
    });
    let mut result = BTreeMap::new();
    let mut geometry_budget = 8192;
    for (class, method) in factories {
        let key = format!("{}.{}", class.name, method.name);
        // No previous factory's step count or failed evaluation may affect this one.
        vm.steps = 0;
        let row = vm
            .call(class, &method, vec![], None)
            .and_then(|value| match value {
                Val::Layer(layer) => bake(&layer, &mut geometry_budget),
                _ => Err("expected a model layer".into()),
            });
        if result.insert(key.clone(), row).is_some() {
            return Err(format!("duplicate model: {key}"));
        }
    }
    Ok(result)
}
