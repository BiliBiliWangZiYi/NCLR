//! Recover static, no-argument LayerDefinition factories from an audited
//! mod. The caller authenticates the archive, as for the vanilla exporter.
use super::*;
use std::io::{Cursor, Read};

const FACTORY: &str = "()Lnet/minecraft/client/model/geom/builders/LayerDefinition;";
const MESH: &str = "net/minecraft/client/model/geom/builders/MeshDefinition";

// Only constant forward branches (e.g. an adult vs baby layer) can be
// evaluated. No side effects or control flow outside the model subset.
pub(super) fn validate_code(mut code: &[u8]) -> Result<(), String> {
    if code.len() > 48 * 1024 {
        return Err("model method size".into());
    }
    while let Some(&op) = code.first() {
        if matches!(op, 0xaa | 0xab | 0xc4 | 0xca..) {
            return Err("unsupported model control flow".into());
        }
        code = code
            .get(super::op_length(op)..)
            .ok_or("truncated model instruction")?;
    }
    Ok(())
}

pub(super) fn allowed_op(ins: &Ins, at: usize, locals: usize) -> bool {
    match ins.op {
        0x00..=0x08
        | 0x62
        | 0x66
        | 0x6a
        | 0x76
        | 0x86
        | 0x0b..=0x0d
        | 0x10..=0x13
        | 0x57
        | 0x59
        | 0xb0..=0xb1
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
        (
            0xb7,
            "builders/MeshDefinition" | "builders/CubeListBuilder",
            "<init>",
            0
        ) | (0xb7, "builders/CubeDeformation", "<init>", 1 | 3)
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
            if layer.get("partial").is_some() {
                return Err(format!("incomplete model: {key}"));
            }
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
    let mut scan = LayerScan::default();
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
        scan.push(internal, &data)?;
    }
    scan.bake()
}

/// Translate the 1.21.1 intermediary geometry ABI into the same restricted
/// builder subset as named jars. No class initializer or arbitrary call runs.
fn normalize(c: &mut ClassFile) {
    let names = [
        ("net/minecraft/class_5603", "PartPose"),
        ("net/minecraft/class_5605", "builders/CubeDeformation"),
        ("net/minecraft/class_5606", "builders/CubeListBuilder"),
        ("net/minecraft/class_5607", "builders/LayerDefinition"),
        ("net/minecraft/class_5609", "builders/MeshDefinition"),
        ("net/minecraft/class_5610", "builders/PartDefinition"),
    ];
    let descriptor = |s: &mut String| {
        if !s.contains("net/minecraft/class_56") {
            return;
        }
        for (from, to) in names {
            if s.contains(from) {
                *s = s.replace(
                    &format!("L{from};"),
                    &format!("Lnet/minecraft/client/model/geom/{to};"),
                );
            }
        }
    };
    for m in &mut c.methods {
        descriptor(&mut m.descriptor);
    }
    for k in &mut c.constants {
        let Constant::Utf8(name) = k else { continue };
        if name.starts_with('(') {
            descriptor(name);
            continue;
        }
        if let Some((_, ty)) = names.iter().find(|(n, _)| *n == name) {
            *name = format!("net/minecraft/client/model/geom/{ty}");
            continue;
        }
        *name = match name.as_str() {
            "field_27701" => "ZERO",
            "field_27715" => "NONE",
            "method_32090" => "offset",
            "method_32091" => "offsetAndRotation",
            "method_32092" => "rotation",
            "method_32094" | "method_32095" => "extend",
            "method_32101" => "texOffs",
            "method_32096" | "method_32106" => "mirror",
            "method_32097" | "method_32098" | "method_32099" | "method_32100" | "method_32102"
            | "method_32103" | "method_32104" | "method_32105" => "addBox",
            "method_32108" | "method_32110" => "create",
            "method_32111" => "getRoot",
            "method_32117" => "addOrReplaceChild",
            "method_32116" => "getChild",
            _ => continue,
        }
        .to_owned();
    }
}

#[derive(Default)]
pub struct LayerScan {
    classes: BTreeMap<String, Option<Rc<ClassFile>>>,
}
impl LayerScan {
    pub fn push(&mut self, internal: &str, data: &[u8]) -> Result<(), String> {
        if ![
            FACTORY,
            MESH,
            "net/minecraft/class_5607",
            "net/minecraft/class_5609",
            "net/minecraft/class_5610",
        ]
        .iter()
        .any(|s| data.windows(s.len()).any(|b| b == s.as_bytes()))
        {
            return Ok(());
        }
        if self.classes.len() >= 256 || data.len() > 1024 * 1024 {
            return Err("model class limit".into());
        }
        let mut class = classfile::parse_limited(data).map_err(|e| format!("{internal}: {e}"))?;
        if class.name != internal || self.classes.contains_key(internal) {
            return Err(format!("ambiguous class: {internal}"));
        }
        if class
            .constants
            .iter()
            .any(|v| matches!(v,Constant::Utf8(s) if s.len()>2048))
        {
            return Err("model constant limit".into());
        }
        normalize(&mut class);
        self.classes.insert(internal.into(), Some(Rc::new(class)));
        Ok(())
    }
    pub fn bake(self) -> Result<BTreeMap<String, Result<Value, String>>, String> {
        let classes = self.classes;
        let mut factories = vec![];
        for class in classes.values().flatten() {
            for method in &class.methods {
                if method.access & 8 != 0 && method.descriptor == FACTORY {
                    factories.push((class.clone(), method.clone()));
                }
            }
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
            vm.layer_cost = 0;
            vm.notes.clear();
            let row = vm
                .call(class, &method, vec![], None)
                .and_then(|value| match value {
                    Val::Layer(layer) => bake(&layer, &mut geometry_budget),
                    _ => Err("expected a model layer".into()),
                });
            let row = row.map(|mut part| {
                if !vm.notes.is_empty() {
                    part["partial"] = Value::Bool(true);
                }
                part
            });
            if result.insert(key.clone(), row).is_some() {
                return Err(format!("duplicate model: {key}"));
            }
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn malformed_model_code_fails_before_decoding() {
        for code in [
            &[0xb8, 0][..],
            &[0xaa],
            &[0xab],
            &[0xc4],
            &[0x11, 0],
            &[0x13],
        ] {
            assert!(super::validate_code(code).is_err());
        }
        assert!(super::validate_code(&[0x11, 0, 10, 0xb1]).is_ok());
    }
}
