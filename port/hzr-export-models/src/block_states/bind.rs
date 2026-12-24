//! Trace registry names and constructed block types as separate values.
//! String substitutions are closed over literal call sites or known enums.
//! Never derive a class from a resource name or a Java field's spelling.
use super::{insert, vanilla, Field, Scan};
use crate::{
    classfile::{self as cf, ClassFile, Constant},
    flow,
};
use std::collections::{BTreeMap, BTreeSet};

const BLOCK: &str = "Lnet/minecraft/class_2248;";
const NAME: &str = "Lnet/minecraft/class_2960;";
const STRING: &str = "Ljava/lang/String;";
const SUPPLIER: &str = "Ljava/util/function/Supplier;";
const FUNCTION: &str = "Ljava/util/function/Function;";
const LIMIT: usize = 16384;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum Value {
    #[default]
    Unknown,
    New(String),
    Field(Field),
    Factory(Field),
    Text(String),
    Param(usize),
    Int(i32),
    Equals(usize, Field),
    Enum(String),
    // Single-argument StringConcatFactory recipe, prefix and suffix.
    Format(String, Box<Value>, String),
    Registry,
    Items,
}

impl Value {
    fn format(self, prefix: &str, suffix: &str) -> Self {
        if prefix.len() + suffix.len() > 192 {
            return Self::Unknown;
        }
        match self {
            Self::Text(s) if prefix.len() + suffix.len() + s.len() <= 256 => {
                Self::Text(format!("{prefix}{s}{suffix}"))
            }
            Self::Format(pre, v, post)
                if pre.len() + post.len() + prefix.len() + suffix.len() <= 192 =>
            {
                Self::Format(format!("{prefix}{pre}"), v, format!("{post}{suffix}"))
            }
            Self::Param(_) | Self::Enum(_) | Self::Field(_) => {
                Self::Format(prefix.into(), Box::new(self), suffix.into())
            }
            _ => Self::Unknown,
        }
    }
    fn plausible_name(&self) -> bool {
        matches!(
            self,
            Self::Text(_) | Self::Param(_) | Self::Enum(_) | Self::Format(..) | Self::Field(_)
        )
    }
}

// Keep the registration name and branch arguments from the *same* call.
// A wrapper that forwards a parameter also forwards its unresolved guard.
#[derive(Clone, Debug)]
struct Guard {
    param: usize,
    expected: Value,
    equal: bool,
}

impl Guard {
    fn substitute(&self, args: &[Value], enums: &BTreeSet<String>) -> Result<Option<Self>, ()> {
        let value = args.get(self.param).ok_or(())?;
        if let Value::Param(param) = value {
            return Ok(Some(Self {
                param: *param,
                ..self.clone()
            }));
        }
        let known = match (value, &self.expected) {
            (Value::Int(a), Value::Int(b)) => a == b,
            (Value::Field(a), Value::Field(b))
                if a.0 == b.0
                    && enums.contains(&a.0)
                    && a.2 == b.2
                    && a.2 == format!("L{};", a.0) =>
            {
                a == b
            }
            // Unknown inputs cannot be used to discard one branch. Both
            // declarations remain candidates and any conflict stays opaque.
            _ => return Ok(None),
        };
        if known == self.equal {
            Ok(None)
        } else {
            Err(())
        }
    }
}

struct Site {
    owner: String,
    method: Field,
    id: Value,
    blocks: Vec<Value>,
    positions: Vec<usize>,
    pc: usize,
    stored: Option<Field>,
    guards: Vec<Guard>,
}

#[derive(Default)]
pub(super) struct Index {
    fields: BTreeMap<Field, Option<Value>>,
    factories: BTreeMap<Field, Option<Value>>,
    sites: Vec<Site>,
    calls: BTreeMap<Field, Vec<(Field, Vec<Value>)>>,
    enums: BTreeSet<String>,
    count: usize,
    exhausted: bool,
}

fn indy(c: &ClassFile, index: usize, stack: &mut Vec<Value>) -> Option<Value> {
    let Constant::InvokeDynamic {
        bootstrap, name, ..
    } = c.constants.get(index)?
    else {
        return None;
    };
    let reference = |s: &str| s.strip_prefix('#')?.parse::<usize>().ok();
    let Constant::NameAndType { kind: desc, .. } = c.constants.get(reference(name)?)? else {
        return None;
    };
    let descriptor = cf::utf8(&c.constants, reference(desc)?);
    let mut signature = cf::descriptor_types(&descriptor);
    let ret = signature.pop()?;
    let args = stack.split_off(stack.len().checked_sub(signature.len())?);
    let b = c.bootstraps.get(*bootstrap)?;
    let handle = |i: usize| {
        let Constant::MethodHandle { reference } = c.constants.get(i)? else {
            return None;
        };
        cf::method_ref(&c.constants, *reference)
    };
    let (owner, name, _) = handle(b.method)?;
    if owner == "java/lang/invoke/LambdaMetafactory" && (ret == SUPPLIER || ret == FUNCTION) {
        let (class, name, desc) = handle(*b.arguments.get(1)?)?;
        return Some(if name == "<init>" {
            Value::New(class)
        } else {
            Value::Factory((class, name, desc))
        });
    }
    if owner == "java/lang/invoke/StringConcatFactory"
        && name == "makeConcatWithConstants"
        && args.len() == 1
        && ret == STRING
    {
        let recipe = cf::string_constant(&c.constants, *b.arguments.first()?)?;
        if let Some((pre, post)) = recipe
            .split_once('\u{1}')
            .filter(|(_, post)| !post.contains('\u{1}') && !recipe.contains('\u{2}'))
        {
            return Some(args.into_iter().next()?.format(pre, post));
        }
    }
    Some(Value::Unknown)
}

impl Index {
    pub(super) fn merge(&mut self, other: Self) {
        self.exhausted |= other.exhausted;
        self.count += other.count;
        if self.count > LIMIT {
            self.exhausted = true;
            return;
        }
        for (key, v) in other.fields {
            insert(&mut self.fields, key, v)
        }
        for (key, v) in other.factories {
            insert(&mut self.factories, key, v)
        }
        for (key, v) in other.calls {
            self.calls.entry(key).or_default().extend(v)
        }
        self.sites.extend(other.sites);
        self.enums.extend(other.enums);
    }

    pub(super) fn scan(&mut self, owner: &str, c: &ClassFile) {
        if self.exhausted || owner.len() > 128 {
            return;
        }
        if c.super_name == "java/lang/Enum" {
            self.enums.insert(c.name.clone());
        }
        // Index ordinary registration helpers and lambdas. No guest class
        // initialization or reflection is required.
        for method in &c.methods {
            let Some(code) = &method.code else { continue };
            if !code.bytes.iter().any(|b| matches!(b, 0xb3 | 0xb6..=0xbb)) {
                continue;
            }
            let Ok(body) = flow::decode(code, &[]) else {
                continue;
            };
            let key = (
                c.name.clone(),
                method.name.clone(),
                method.descriptor.clone(),
            );
            let mut locals = vec![Value::Unknown; body.locals];
            let mut slot = usize::from(method.access & 8 == 0);
            for (i, t) in cf::descriptor_types(&method.descriptor).iter().enumerate() {
                if let Some(v) = locals.get_mut(slot) {
                    *v = Value::Param(i);
                }
                slot += if matches!(t.as_str(), "D" | "J") {
                    2
                } else {
                    1
                };
            }
            let mut stack: Vec<Value> = Vec::new();
            let mut branches = false;
            let mut constructed = BTreeSet::new();
            let mut ranges = Vec::<(usize, usize, Guard)>::new();
            for (pc, op) in body.ops.iter().enumerate() {
                ranges.retain(|(_, end, _)| *end > pc);
                if self.count > LIMIT {
                    self.exhausted = true;
                    return;
                }
                if stack.len() > body.stack + 2 {
                    break;
                }
                let i = op.arg as usize;
                let pop = |s: &mut Vec<Value>| s.pop().unwrap_or_default();
                match op.code {
                    0x00 | 0x84 | 0xc0 => (),
                    0x01 | 0x09..=0x0f | 0x14 | 0x16..=0x18 => stack.push(Value::Unknown),
                    0x02..=0x08 => stack.push(Value::Int(i32::from(op.code) - 3)),
                    0x10 | 0x11 => stack.push(Value::Int(op.arg)),
                    0x12 | 0x13 => {
                        let val = if matches!(c.constants.get(i), Some(Constant::String(_))) {
                            cf::string_constant(&c.constants, i)
                                .filter(|s| s.len() <= 256)
                                .map(Value::Text)
                        } else {
                            None
                        };
                        stack.push(val.unwrap_or_default())
                    }
                    0x15 | 0x19 => stack.push(locals.get(i).cloned().unwrap_or_default()),
                    0x36..=0x3a => {
                        let v = pop(&mut stack);
                        if let Some(l) = locals.get_mut(i) {
                            *l = v
                        }
                    }
                    0x2e..=0x35 | 0x60..=0x73 | 0x78..=0x83 | 0x94..=0x98 => {
                        pop(&mut stack);
                        pop(&mut stack);
                        stack.push(Value::Unknown)
                    }
                    0x4f..=0x56 => stack.truncate(stack.len().saturating_sub(3)),
                    0x57 => {
                        pop(&mut stack);
                    }
                    0x59..=0x5b => {
                        let v = stack.last().cloned().unwrap_or_default();
                        let at = stack.len().saturating_sub(1 + usize::from(op.code - 0x59));
                        stack.insert(at, v);
                    }
                    0x74..=0x77 | 0x85..=0x93 | 0xbc | 0xbd | 0xbe | 0xc1 => {
                        pop(&mut stack);
                        stack.push(Value::Unknown)
                    }
                    0x99..=0xab | 0xc6..=0xc9 => {
                        branches = true;
                        // Structured, forward javac if/else only. A jump to
                        // the other arm must be the terminal goto of this arm.
                        let condition = match (op.code, stack.as_slice()) {
                            (0x99 | 0x9a, [.., Value::Param(p)]) => Some(Guard {
                                param: *p,
                                expected: Value::Int(0),
                                equal: op.code == 0x9a,
                            }),
                            (0x99 | 0x9a, [.., Value::Equals(p, f)]) => Some(Guard {
                                param: *p,
                                expected: Value::Field(f.clone()),
                                equal: op.code == 0x99,
                            }),
                            (0xa5 | 0xa6, [.., Value::Param(p), Value::Field(f)]) => Some(Guard {
                                param: *p,
                                expected: Value::Field(f.clone()),
                                equal: op.code == 0xa6,
                            }),
                            _ => None,
                        };
                        if let Some(mut cond) = condition
                            .filter(|_| pc + 1 < i && i < body.ops.len() && ranges.len() < 24)
                        {
                            ranges.push((pc + 1, i, cond.clone()));
                            let end = body.ops[i - 1];
                            if end.code == 0xa7 && (end.arg as usize) > i {
                                cond.equal = !cond.equal;
                                ranges.push((i, end.arg as usize, cond));
                            }
                        }
                        stack.clear();
                    }
                    0xac..=0xb1 | 0xbf => {
                        if op.code == 0xb0 && !branches && method.access & 8 != 0 {
                            let v = pop(&mut stack);
                            if matches!(&v,Value::New(name) if constructed.contains(name))
                                || matches!(v, Value::Factory(_))
                            {
                                insert(&mut self.factories, key.clone(), Some(v));
                                self.count += 1;
                            }
                        }
                        stack.clear();
                    }
                    0xb2 | 0xb4 => {
                        if op.code == 0xb4 {
                            pop(&mut stack);
                        }
                        let Some(f) = cf::field_ref(&c.constants, i) else {
                            break;
                        };
                        let v = if f.0 == "net/minecraft/class_7923" && f.1 == "field_41175" {
                            Value::Registry
                        } else if f.0 == "net/minecraft/class_7923" && f.1 == "field_41178" {
                            Value::Items
                        } else if op.code == 0xb2 {
                            Value::Field(f)
                        } else {
                            Value::Unknown
                        };
                        stack.push(v)
                    }
                    0xb3 | 0xb5 => {
                        let v = pop(&mut stack);
                        if op.code == 0xb5 {
                            pop(&mut stack);
                            continue;
                        }
                        let Some(f) = cf::field_ref(&c.constants, i) else {
                            break;
                        };
                        if f.0 == c.name
                            && method.name == "<clinit>"
                            && matches!(
                                v,
                                Value::Text(_)
                                    | Value::New(_)
                                    | Value::Factory(_)
                                    | Value::Field(_)
                            )
                        {
                            insert(&mut self.fields, f, Some(v));
                            self.count += 1;
                        }
                    }
                    0xbb => stack.push(Value::New(cf::class_name(&c.constants, i))),
                    0xba => {
                        let Some(v) = indy(c, i, &mut stack) else {
                            stack.clear();
                            continue;
                        };
                        stack.push(v)
                    }
                    0xb6..=0xb9 => {
                        let Some(target) = cf::method_ref(&c.constants, i) else {
                            break;
                        };
                        let (class, name, descriptor) = &target;
                        let mut types = cf::descriptor_types(descriptor);
                        let Some(ret) = types.pop() else { break };
                        if stack.len() < types.len() {
                            stack.clear();
                            if ret != "V" {
                                stack.push(Value::Unknown)
                            }
                            continue;
                        }
                        let args = stack.split_off(stack.len() - types.len());
                        let receiver = if op.code != 0xb8 {
                            pop(&mut stack)
                        } else {
                            Value::Unknown
                        };
                        if name == "<init>" && receiver == Value::New(class.clone()) {
                            constructed.insert(class.clone());
                        }
                        let mut returned = if op.code == 0xb8
                            && ret.starts_with('L')
                            && !class.starts_with("java/")
                        {
                            Value::Factory(target.clone())
                        } else {
                            Value::Unknown
                        };
                        if name == "equals" && descriptor == "(Ljava/lang/Object;)Z" {
                            if let (Value::Param(p), [Value::Field(f)]) =
                                (&receiver, args.as_slice())
                            {
                                if *class == f.0 {
                                    returned = Value::Equals(*p, f.clone());
                                }
                            }
                        } else if ret == STRING
                            && matches!(name.as_str(), "method_15434" | "method_7792")
                            && types.is_empty()
                            && vanilla().enums.contains_key(class)
                        {
                            returned = Value::Enum(class.clone());
                        } else if ret == NAME {
                            returned = match args.as_slice() {
                                [v] if types[0] == STRING => v.clone(),
                                [Value::Text(ns), v]
                                    if class == "net/minecraft/class_2960" && ns == owner =>
                                {
                                    v.clone()
                                }
                                _ => Value::Unknown,
                            }
                        }
                        let direct = class == "net/minecraft/class_2378"
                            && matches!(args.as_slice(), [Value::Registry | Value::Items, _, _])
                            && name.starts_with("method_102");
                        let mut positions = types
                            .iter()
                            .enumerate()
                            .filter(|(_, t)| *t == STRING || *t == NAME)
                            .map(|(n, _)| n);
                        let key_pos = positions.next();
                        // More than one string usually identifies a wrapper
                        // with distinct paths for different block variants.
                        if let Some(pos) = key_pos
                            .filter(|&n| args[n].plausible_name() && positions.next().is_none())
                        {
                            let typed = types.iter().any(|v| {
                                v == BLOCK
                                    || v == "Lnet/minecraft/class_1792;"
                                    || v == FUNCTION
                                    || v == SUPPLIER
                            });
                            let registration = typed
                                && (name.to_ascii_lowercase().contains("register")
                                    || name == "block"
                                    || name == "add"
                                    || (types.len() == 2
                                        && types[0] == STRING
                                        && types[1] == SUPPLIER));
                            if direct || registration {
                                let positions: Vec<_> = args
                                    .iter()
                                    .zip(&types)
                                    .enumerate()
                                    .filter(|(n, (_, ty))| {
                                        if direct {
                                            *n == 2
                                        } else {
                                            *ty == BLOCK
                                                || *ty == "Lnet/minecraft/class_1792;"
                                                || *ty == FUNCTION
                                                || *ty == SUPPLIER
                                        }
                                    })
                                    .map(|(n, _)| n)
                                    .collect();
                                let values: Vec<_> =
                                    positions.iter().map(|&n| args[n].clone()).collect();
                                if !values.is_empty() && values.len() <= 8 {
                                    if values.len() == 1 {
                                        returned = values[0].clone()
                                    }
                                    self.sites.push(Site {
                                        owner: owner.into(),
                                        method: key.clone(),
                                        id: args[pos].clone(),
                                        pc,
                                        positions,
                                        stored: body.ops[pc + 1..]
                                            .iter()
                                            .find(|op| op.code != 0xc0)
                                            .filter(|op| op.code == 0xb3)
                                            .and_then(|op| {
                                                cf::field_ref(&c.constants, op.arg as usize)
                                            }),
                                        blocks: values,
                                        guards: ranges
                                            .iter()
                                            .filter(|(start, _, _)| pc >= *start)
                                            .map(|(_, _, g)| g.clone())
                                            .collect(),
                                    });
                                    self.count += 1;
                                }
                            }
                        }
                        if key_pos.is_some()
                            && args.len() <= 32
                            && !class.starts_with("java/")
                            && !class.starts_with("net/minecraft/")
                            && (ret.starts_with('L')
                                || name == "<init>"
                                || name.to_ascii_lowercase().contains("register"))
                        {
                            self.calls
                                .entry(target)
                                .or_default()
                                .push((key.clone(), args));
                            self.count += 1;
                        }
                        if ret != "V" {
                            stack.push(returned)
                        }
                    }
                    _ => stack.clear(),
                }
            }
        }
    }

    fn names(
        &self,
        key: &Field,
        v: &Value,
        guards: &[Guard],
        fuel: &mut usize,
        depth: usize,
        out: &mut BTreeSet<String>,
    ) {
        if depth > 10 || *fuel == 0 || out.len() > 512 {
            return;
        }
        *fuel -= 1;
        match v {
            Value::Text(s) => {
                out.insert(s.clone());
            }
            Value::Field(k) => {
                if let Some(Some(v)) = self.fields.get(k) {
                    self.names(key, v, guards, fuel, depth + 1, out)
                }
            }
            Value::Param(i) => {
                if let Some(calls) = self.calls.get(key) {
                    for (k, args) in calls {
                        if *fuel == 0 {
                            break;
                        }
                        *fuel -= 1;
                        let Some(value) = args.get(*i) else { continue };
                        let Ok(next) = guards
                            .iter()
                            .map(|g| g.substitute(args, &self.enums))
                            .filter_map(Result::transpose)
                            .collect::<Result<Vec<_>, _>>()
                        else {
                            continue;
                        };
                        self.names(k, value, &next, fuel, depth + 1, out);
                    }
                }
            }
            Value::Enum(ty) => {
                if let Some(names) = vanilla().enums.get(ty) {
                    out.extend(names.iter().cloned());
                }
            }
            Value::Format(pre, inner, post) => {
                let mut base = BTreeSet::new();
                self.names(key, inner, guards, fuel, depth + 1, &mut base);
                out.extend(
                    base.into_iter()
                        .filter(|s| s.len() + pre.len() + post.len() <= 256)
                        .map(|s| format!("{pre}{s}{post}")),
                );
            }
            _ => (),
        }
    }

    fn class<'a>(&'a self, mut v: &'a Value) -> Option<&'a str> {
        for _ in 0..12 {
            v = match v {
                Value::New(c) => return Some(c),
                Value::Field(f) => self.fields.get(f)?.as_ref()?,
                Value::Factory(f) => {
                    if let Some(class) = vanilla().factories.get(f) {
                        return Some(class);
                    }
                    self.factories.get(f)?.as_ref()?
                }
                _ => return None,
            }
        }
        None
    }

    // A factory may instantiate a library type directly, without the
    // registering JAR declaring any subclass or property of that type.
    pub(super) fn candidates(&self) -> impl Iterator<Item = &str> {
        self.sites
            .iter()
            .filter(|_| !self.exhausted)
            .flat_map(|site| &site.blocks)
            .filter_map(|value| self.class(value))
    }

    pub(super) fn resolve(&self, s: &mut Scan) {
        if self.exhausted {
            return;
        }
        let mut found = BTreeMap::new();
        let mut block_fuel = 200_000;
        let mut item_fuel = 100_000;
        for Site {
            owner,
            method: key,
            id: name,
            blocks: values,
            positions,
            pc,
            stored,
            guards,
        } in &self.sites
        {
            let classes: BTreeSet<_> = values
                .iter()
                .filter_map(|v| self.class(v))
                .filter(|c| s.block_class(c))
                .collect();
            let seeds: Vec<_> = values
                .iter()
                .zip(positions)
                .filter_map(|(v, &pos)| {
                    let class = self.class(v)?;
                    let item = s.item_class(class);
                    if !item && !s.block_class(class) {
                        return None;
                    }
                    Some((
                        item,
                        super::behavior::Seed {
                            class: class.to_owned(),
                            method: key.clone(),
                            pc: *pc,
                            pos,
                            factory: match v {
                                Value::Factory(f) => Some(f.clone()),
                                _ => None,
                            },
                        },
                    ))
                })
                .collect();
            if seeds.is_empty() {
                continue;
            }
            let mut names = BTreeSet::new();
            let item_only = classes.is_empty();
            let fuel = if item_only {
                &mut item_fuel
            } else {
                &mut block_fuel
            };
            self.names(key, name, guards, fuel, 0, &mut names);
            if *fuel == 0 || names.len() > 512 {
                if item_only {
                    continue;
                }
                return;
            }
            if !item_only && found.len() + names.len() > LIMIT {
                return;
            }
            for name in names {
                let name = name.strip_prefix(&format!("{owner}:")).unwrap_or(&name);
                if name.is_empty()
                    || !name.bytes().all(|b| {
                        b.is_ascii_lowercase() || b.is_ascii_digit() || b"_./-".contains(&b)
                    })
                {
                    continue;
                }
                for (item, seed) in &seeds {
                    let id = format!("{owner}:{name}");
                    if *item {
                        if s.behavior.items.len() < LIMIT || s.behavior.items.contains_key(&id) {
                            insert(&mut s.behavior.items, id, Some(seed.clone()));
                        }
                    } else {
                        insert(&mut s.behavior.blocks, id.clone(), Some(seed.clone()));
                        if let Some(f) = stored {
                            insert(&mut s.behavior.bindings, f.clone(), Some(id));
                        }
                    }
                }
                if classes.is_empty() {
                    continue;
                }
                let class = (classes.len() == 1).then(|| classes.first().unwrap().to_string());
                insert(&mut found, (owner.clone(), name.to_owned()), class);
            }
        }
        for (key, v) in found {
            insert(&mut s.registrations, key, v)
        }
    }
}
