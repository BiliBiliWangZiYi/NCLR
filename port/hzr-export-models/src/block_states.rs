//! Extract closed, straight-line 1.21.1 state declarations from locally
//! indexed intermediary classes. No bytecode is executed. Model selectors
//! can omit a property entirely, and their order has no wire significance.
use crate::classfile::{self, ClassFile, Constant};
use crate::components::instructions;
use std::collections::{BTreeMap, BTreeSet};

type Op = (u8, usize);
type Field = (String, String, String);
type Domain = (String, Vec<String>);

#[derive(PartialEq)]
enum Declaration {
    Alias(Field),
    Values(Domain),
    Enum(String, String),
}

#[derive(Default)]
pub struct Scan {
    vanilla: BTreeMap<String, Domain>,
    registrations: BTreeMap<(String, String), Option<String>>,
    definitions: BTreeMap<String, Option<Vec<Field>>>,
    properties: BTreeMap<Field, Option<Declaration>>,
    enums: BTreeMap<String, Option<Vec<String>>>,
}

// A conflicting definition must stay unresolved, regardless of import order.
fn insert<K: Ord, V: PartialEq>(map: &mut BTreeMap<K, Option<V>>, key: K, value: Option<V>) {
    map.entry(key)
        .and_modify(|v| {
            if *v != value {
                *v = None;
            }
        })
        .or_insert(value);
}

fn literal(c: &ClassFile, (op, index): Op) -> Option<String> {
    let Constant::String(_) = c.constants.get(index)? else {
        return None;
    };
    let s = classfile::string_constant(&c.constants, index)?;
    (matches!(op, 0x12 | 0x13) && s.len() <= 256).then_some(s)
}

fn integer(c: &ClassFile, (op, i): Op) -> Option<i32> {
    match op {
        0x03..=0x08 => Some(i32::from(op - 3)),
        0x10 => Some(i as i8 as i32),
        0x11 => Some(i as i16 as i32),
        0x12 | 0x13 => match c.constants.get(i)? {
            Constant::Integer(n) => Some(*n),
            _ => None,
        },
        _ => None,
    }
}

fn method(c: &ClassFile, name: &str) -> Option<Vec<Op>> {
    let ops = instructions(&c.method(name)?.code.as_ref()?.bytes)?;
    (!ops
        .iter()
        .any(|(op, _)| matches!(op, 0x99..=0xab | 0xbf | 0xc6..=0xc9)))
    .then_some(ops)
}

fn declaration(c: &ClassFile, before: &[Op]) -> Option<Declaration> {
    let &(op, index) = before.last()?;
    if op == 0xb2 {
        return Some(Declaration::Alias(classfile::field_ref(
            &c.constants,
            index,
        )?));
    }
    if op != 0xb8 {
        return None;
    }
    let (class, name, desc) = classfile::method_ref(&c.constants, index)?;
    match (class.as_str(), name.as_str(), desc.as_str()) {
        (
            "net/minecraft/class_2754",
            "method_11850",
            "(Ljava/lang/String;Ljava/lang/Class;)Lnet/minecraft/class_2754;",
        ) => {
            let [.., key, (0x12 | 0x13, ty), _] = before else {
                return None;
            };
            let Constant::Class(_) = c.constants.get(*ty)? else {
                return None;
            };
            Some(Declaration::Enum(
                literal(c, *key)?,
                classfile::class_name(&c.constants, *ty),
            ))
        }
        (
            "net/minecraft/class_2746",
            "method_11825",
            "(Ljava/lang/String;)Lnet/minecraft/class_2746;",
        ) => {
            let [.., key, _] = before else { return None };
            Some(Declaration::Values((
                literal(c, *key)?,
                vec!["true".into(), "false".into()],
            )))
        }
        (
            "net/minecraft/class_2758",
            "method_11867",
            "(Ljava/lang/String;II)Lnet/minecraft/class_2758;",
        ) => {
            let [.., key, lo, hi, _] = before else {
                return None;
            };
            let (lo, hi) = (integer(c, *lo)?, integer(c, *hi)?);
            if lo < 0 || !(1..256).contains(&(hi.checked_sub(lo)?)) {
                return None;
            }
            Some(Declaration::Values((
                literal(c, *key)?,
                (lo..=hi).map(|n| n.to_string()).collect(),
            )))
        }
        _ => None,
    }
}

// Match the serialized value returned by StringIdentifiable, not the Java
// constant's source name. Only accept a direct constructor-argument store.
fn enum_values(c: &ClassFile, init: &[Op]) -> Option<Vec<String>> {
    let fields: Vec<_> = c.fields.iter().filter(|f| f.access & 0x4000 != 0).collect();
    if !(2..=256).contains(&fields.len()) {
        return None;
    }
    let getter = method(c, "method_15434")?;
    let [(0x2a, _), (0xb4, field), (0xb0, _)] = getter[..] else {
        return None;
    };
    let ctor = method(c, "<init>")?;
    let [(0x2a, _), (0x2b, _), (0x1c, _), (0xb7, base), (0x2a, _), (0x2d, _), (0xb5, store), (0xb1, _)] =
        ctor[..]
    else {
        return None;
    };
    if field != store || classfile::method_ref(&c.constants, base)?.0 != "java/lang/Enum" {
        return None;
    }
    let mut values = Vec::new();
    for (i, f) in fields.iter().enumerate() {
        let [(0xbb, ty), (0x59, _), nm, ord, value, (0xb7, call), (0xb3, dest)] =
            init[i * 7..].get(..7)?
        else {
            return None;
        };
        let (owner, name, desc) = classfile::method_ref(&c.constants, *call)?;
        let (target, constant, _) = classfile::field_ref(&c.constants, *dest)?;
        if classfile::class_name(&c.constants, *ty) != c.name
            || owner != c.name
            || name != "<init>"
            || desc != "(Ljava/lang/String;ILjava/lang/String;)V"
            || target != c.name
            || constant != f.name
            || literal(c, *nm)? != f.name
            || integer(c, *ord)? != i as i32
        {
            return None;
        }
        values.push(literal(c, *value)?);
    }
    (values.iter().collect::<BTreeSet<_>>().len() == fields.len()).then_some(values)
}

fn definition(c: &ClassFile) -> Option<Vec<Field>> {
    let ops = method(c, "method_9515")?;
    // The base Block implementation is empty. Unresolved inherited
    // properties and extra calls require an exported effective definition.
    let mut ops = ops.as_slice();
    if let [(0x2a, _), (0x2b, _), (0xb7, parent), tail @ ..] = ops {
        let (class, name, _) = classfile::method_ref(&c.constants, *parent)?;
        if class != "net/minecraft/class_2248" || name != "method_9515" {
            return None;
        }
        ops = tail;
    }
    let [(0x2b, _), length, (0xbd, ty), items @ .., (0xb6, call), (0x57, _), (0xb1, _)] = ops
    else {
        return None;
    };
    let (owner, name, desc) = classfile::method_ref(&c.constants, *call)?;
    if owner != "net/minecraft/class_2689$class_2690"
        || name != "method_11667"
        || desc != "([Lnet/minecraft/class_2769;)Lnet/minecraft/class_2689$class_2690;"
        || classfile::class_name(&c.constants, *ty) != "net/minecraft/class_2769"
        || !(1..=12).contains(&integer(c, *length)?)
        || integer(c, *length)? * 4 != items.len() as i32
    {
        return None;
    }
    let mut fields = Vec::new();
    for row in items.chunks_exact(4) {
        let [(0x59, _), ord, (0xb2, field), (0x53, _)] = row else {
            return None;
        };
        if integer(c, *ord)? != fields.len() as i32 {
            return None;
        }
        fields.push(classfile::field_ref(&c.constants, *field)?);
    }
    Some(fields)
}

fn supplier(
    c: &ClassFile,
    index: usize,
    factories: &BTreeMap<(&str, &str), String>,
) -> Option<String> {
    let Constant::InvokeDynamic {
        bootstrap,
        kind,
        name,
    } = c.constants.get(index)?
    else {
        return None;
    };
    let reference = |s: &str| s.strip_prefix('#')?.parse::<usize>().ok();
    let Constant::NameAndType { kind: desc, .. } = c.constants.get(reference(name)?)? else {
        return None;
    };
    if kind != "I"
        || classfile::utf8(&c.constants, reference(desc)?) != "()Ljava/util/function/Supplier;"
    {
        return None;
    }
    let b = c.bootstraps.get(*bootstrap)?;
    // An item factory and a block factory can use the same registry path.
    // Check the instantiated Supplier's type before deduplicating by path.
    if classfile::method_type(&c.constants, *b.arguments.get(2)?)? != "()Lnet/minecraft/class_2248;"
    {
        return None;
    }
    let Constant::MethodHandle { reference } = c.constants.get(b.method)? else {
        return None;
    };
    if classfile::method_ref(&c.constants, *reference)?.0 != "java/lang/invoke/LambdaMetafactory" {
        return None;
    }
    let Constant::MethodHandle { reference } = c.constants.get(*b.arguments.get(1)?)? else {
        return None;
    };
    let (class, name, desc) = classfile::method_ref(&c.constants, *reference)?;
    if name == "<init>" && desc == "()V" {
        return Some(class);
    }
    if class != c.name {
        return None;
    }
    factories.get(&(name.as_str(), desc.as_str())).cloned()
}

impl Scan {
    pub fn new(vanilla: BTreeMap<String, Domain>) -> Self {
        Self {
            vanilla,
            ..Self::default()
        }
    }

    pub fn merge(&mut self, other: Self) {
        for (k, v) in other.registrations {
            insert(&mut self.registrations, k, v)
        }
        for (k, v) in other.definitions {
            insert(&mut self.definitions, k, v)
        }
        for (k, v) in other.properties {
            insert(&mut self.properties, k, v)
        }
        for (k, v) in other.enums {
            insert(&mut self.enums, k, v)
        }
    }

    pub fn scan(&mut self, owner: &str, binary: &str, bytes: &[u8]) -> Result<(), String> {
        if bytes.len() > 256 * 1024 || binary.len() > 512 {
            return Err("oversized class".into());
        }
        let c = classfile::parse_limited(bytes).map_err(|e| e.to_string())?;
        if c.name != binary {
            return Err("class index name mismatch".into());
        }
        if c.method("method_9515").is_some() {
            insert(&mut self.definitions, c.name.clone(), definition(&c));
        }
        let Some(init) = method(&c, "<clinit>") else {
            return Ok(());
        };
        if c.super_name == "java/lang/Enum" {
            insert(&mut self.enums, c.name.clone(), enum_values(&c, &init));
        }
        for (i, &(op, dest)) in init.iter().enumerate() {
            if op != 0xb3 {
                continue;
            }
            if let Some(field) = classfile::field_ref(&c.constants, dest) {
                if field.0 == c.name
                    && matches!(
                        field.2.as_str(),
                        "Lnet/minecraft/class_2746;"
                            | "Lnet/minecraft/class_2753;"
                            | "Lnet/minecraft/class_2754;"
                            | "Lnet/minecraft/class_2758;"
                            | "Lnet/minecraft/class_2769;"
                    )
                {
                    insert(&mut self.properties, field, declaration(&c, &init[..i]));
                }
            }
        }
        let mut factories = BTreeMap::new();
        for m in &c.methods {
            if !m.descriptor.starts_with("()L") || m.access & 8 == 0 {
                continue;
            }
            let Some(body) = m.code.as_ref().and_then(|b| instructions(&b.bytes)) else {
                continue;
            };
            let [(0xbb, ty), (0x59, _), args @ .., (0xb7, call), (0xb0, _)] = body.as_slice()
            else {
                continue;
            };
            if args
                .iter()
                .any(|(op, _)| matches!(op,0x99..=0xb1|0xbb|0xbf|0xc6..=0xc9))
            {
                continue;
            }
            let class = classfile::class_name(&c.constants, *ty);
            if classfile::method_ref(&c.constants, *call)
                .is_some_and(|(o, n, _)| o == class && n == "<init>")
            {
                factories.insert((m.name.as_str(), m.descriptor.as_str()), class);
            }
        }
        for ops in init.windows(4) {
            let [key, (0xba, indy), (0xb8, call), (0xb3, _)] = ops else {
                continue;
            };
            let Some(path) = literal(&c, *key) else {
                continue;
            };
            if !classfile::method_ref(&c.constants, *call).is_some_and(|(_, _, d)| {
                d.starts_with("(Ljava/lang/String;Ljava/util/function/Supplier;)")
            }) {
                continue;
            }
            if let Some(class) = supplier(&c, *indy, &factories) {
                insert(
                    &mut self.registrations,
                    (owner.to_owned(), path),
                    Some(class),
                );
            }
        }
        Ok(())
    }

    pub fn layout(&self, owner: &str, id: &str) -> Option<BTreeMap<String, Vec<String>>> {
        let (ns, path) = id.split_once(':')?;
        let class = self
            .registrations
            .get(&(owner.to_owned(), id.to_owned()))
            .or_else(|| {
                (ns == owner)
                    .then(|| self.registrations.get(&(owner.to_owned(), path.to_owned())))
                    .flatten()
            })?
            .as_ref()?;
        let mut layout = BTreeMap::new();
        for root in self.definitions.get(class)?.as_ref()? {
            let mut field = root;
            let mut hops = 0;
            let (key, values) = loop {
                if field.0 == "net/minecraft/class_2741" {
                    break self.vanilla.get(&field.1)?.clone();
                }
                match self.properties.get(field)?.as_ref()? {
                    Declaration::Alias(next) if hops < 16 => {
                        field = next;
                        hops += 1;
                    }
                    Declaration::Alias(_) => return None,
                    Declaration::Values(pair) => break pair.clone(),
                    Declaration::Enum(key, name) => {
                        break (key.clone(), self.enums.get(name)?.clone()?)
                    }
                }
            };
            if layout.insert(key, values).is_some() {
                return None;
            }
        }
        Some(layout)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_path_is_scoped_and_conflicting_class_definitions_fail_closed() {
        let mut scan = Scan::default();
        let registration = ("example".to_owned(), "switch".to_owned());
        insert(
            &mut scan.registrations,
            registration.clone(),
            Some("Switch".to_owned()),
        );
        let f = (
            "Switch".into(),
            "MODE".into(),
            "Lnet/minecraft/class_2754;".into(),
        );
        insert(
            &mut scan.definitions,
            "Switch".into(),
            Some(vec![f.clone()]),
        );
        insert(
            &mut scan.properties,
            f,
            Some(Declaration::Enum("mode".into(), "Mode".into())),
        );
        let lookup = |s: &Scan| s.layout("example", "example:switch");
        assert!(lookup(&scan).is_none());
        let mut dependency = Scan::default();
        insert(
            &mut dependency.enums,
            "Mode".into(),
            Some(vec!["z".into(), "a".into()]),
        );
        scan.merge(dependency);
        assert_eq!(lookup(&scan).unwrap()["mode"], ["z", "a"]);
        assert!(scan.layout("example", "foreign:switch").is_none());
        assert!(scan.layout("other", "example:switch").is_none());
        insert(
            &mut scan.registrations,
            registration.clone(),
            Some("Other".into()),
        );
        insert(&mut scan.registrations, registration, Some("Switch".into()));
        assert!(lookup(&scan).is_none());
    }
}
