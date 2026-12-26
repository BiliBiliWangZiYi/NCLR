use super::{Classes, Error, Method, Result, VirtualFs};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Value {
    I(i32),
    J(i64),
    F(f32),
    D(f64),
    Ref(u32),
    #[default]
    Null,
    Void,
}
use Value::*;
impl Value {
    pub fn int(self) -> Result<i32> {
        if let I(i) = self {
            Ok(i)
        } else {
            Err("expected int".into())
        }
    }
    pub fn long(self) -> Result<i64> {
        if let J(i) = self {
            Ok(i)
        } else {
            Err("expected long".into())
        }
    }
    pub fn float(self) -> Result<f32> {
        if let F(i) = self {
            Ok(i)
        } else {
            Err("expected float".into())
        }
    }
    pub fn double(self) -> Result<f64> {
        if let D(i) = self {
            Ok(i)
        } else {
            Err("expected double".into())
        }
    }
    pub fn id(self) -> Result<u32> {
        if let Ref(i) = self {
            Ok(i)
        } else {
            Err("expected reference".into())
        }
    }
    pub fn boolean(self) -> Result<bool> {
        Ok(self.int()? != 0)
    }
    pub fn width(self) -> usize {
        if matches!(self, J(_) | D(_)) { 2 } else { 1 }
    }
    pub fn default_for(desc: &str) -> Result<Self> {
        Ok(match desc.as_bytes().first() {
            Some(b'I' | b'B' | b'C' | b'S' | b'Z') => I(0),
            Some(b'J') => J(0),
            Some(b'F') => F(0.),
            Some(b'D') => D(0.),
            Some(b'[' | b'L') => Null,
            Some(b'V') => Void,
            _ => return Err("unknown descriptor".into()),
        })
    }
    pub fn matches(self, desc: &str) -> bool {
        match Self::default_for(desc) {
            Ok(Null) => matches!(self, Null | Ref(_)),
            Ok(v) => std::mem::discriminant(&self) == std::mem::discriminant(&v),
            _ => false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Lambda {
    pub name: String,
    pub kind: u8,
    pub target: Method,
    /// Erased interface descriptor and its instantiated parameter/return types.
    pub sam: String,
    pub instantiated: String,
}
impl Lambda {
    pub(crate) fn heap_bytes(&self) -> usize {
        self.name.len()
            + self.target.owner.len()
            + self.target.name.len()
            + self.target.desc.len()
            + self.sam.len()
            + self.instantiated.len()
            + 96
    }
}
#[derive(Debug, Clone, Default)]
pub struct Object {
    pub class: String,
    pub fields: BTreeMap<String, Value>,
    pub elements: Vec<Value>,
    pub text: String,
    pub bytes: Vec<u8>,
    pub lambda: Option<Lambda>,
}
impl Object {
    pub fn get(&self, key: &str) -> Option<Value> {
        self.fields.get(key).copied()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub instructions: u64,
    pub objects: usize,
    pub bytes: usize,
    pub depth: usize,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            instructions: 400_000,
            objects: 24_000,
            bytes: 8 * 1024 * 1024,
            depth: 48,
        }
    }
}

/// Only the host can grant a native operation. No symbol lookup, raw
/// pointers or process-global registry is exposed to interpreted code.
pub trait Bindings {
    fn call(
        &mut self,
        _vm: &mut Vm,
        _m: &Method,
        _receiver: Option<Value>,
        _args: &[Value],
    ) -> Result<Option<Value>> {
        Ok(None)
    }
    fn get_static(&mut self, _vm: &mut Vm, _field: &Method) -> Result<Option<Value>> {
        Ok(None)
    }
    fn is_a(&self, _class: &str, _parent: &str) -> bool {
        false
    }
    fn call_guest(
        &mut self,
        _vm: &mut Vm,
        _m: &Method,
        _receiver: Option<Value>,
        _args: &[Value],
    ) -> Result<Option<Value>> {
        Ok(None)
    }
}
impl Bindings for () {}

#[derive(Clone)]
pub struct Vm {
    pub classes: Classes,
    pub fs: VirtualFs,
    pub(crate) statics: HashMap<Method, Value>,
    pub(crate) started: HashSet<String>,
    pub(crate) failed: HashSet<String>,
    heap: BTreeMap<u32, Object>,
    interned: HashMap<(String, String), Value>,
    next_id: u32,
    pub(crate) depth: usize,
    pub(crate) fuel: u64,
    bytes: usize,
    pub(crate) limits: Limits,
}
impl Vm {
    pub fn new(classes: Classes, limits: Limits) -> Self {
        Self {
            classes,
            fs: VirtualFs::default(),
            statics: HashMap::new(),
            started: HashSet::new(),
            failed: HashSet::new(),
            heap: BTreeMap::new(),
            interned: HashMap::new(),
            next_id: 0,
            depth: 0,
            fuel: limits.instructions,
            bytes: 0,
            limits,
        }
    }
    pub fn remaining(&self) -> u64 {
        self.fuel
    }
    pub fn charge(&mut self, n: u64) -> Result<()> {
        self.fuel = self
            .fuel
            .checked_sub(n)
            .ok_or("instruction budget exhausted")?;
        Ok(())
    }
    pub fn reserve(&mut self, n: usize) -> Result<()> {
        self.bytes = self
            .bytes
            .checked_add(n)
            .filter(|x| *x <= self.limits.bytes)
            .ok_or("heap budget exhausted")?;
        Ok(())
    }
    pub fn begin_callback(&mut self) -> Result<()> {
        if self.depth != 0 {
            return Err("nested budget reset".into());
        }
        self.fuel = self.limits.instructions;
        Ok(())
    }
    pub fn alloc(&mut self, class: &str) -> Result<Value> {
        if self.heap.len() >= self.limits.objects || class.len() > 1024 {
            return Err("object budget".into());
        }
        self.reserve(160 + class.len())?;
        self.next_id = self.next_id.checked_add(1).ok_or("handle limit")?;
        self.heap.insert(
            self.next_id,
            Object {
                class: class.to_owned(),
                ..Default::default()
            },
        );
        Ok(Ref(self.next_id))
    }
    pub fn obj(&self, v: Value) -> Result<&Object> {
        self.heap
            .get(&v.id()?)
            .ok_or_else(|| "stale reference".into())
    }
    pub fn obj_mut(&mut self, v: Value) -> Result<&mut Object> {
        self.heap
            .get_mut(&v.id()?)
            .ok_or_else(|| "stale reference".into())
    }
    pub fn text(&self, v: Value) -> Result<&str> {
        Ok(&self.obj(v)?.text)
    }
    pub fn kind(&self, v: Value) -> Result<&str> {
        Ok(&self.obj(v)?.class)
    }
    pub fn set(&mut self, v: Value, key: &str, val: Value) -> Result<()> {
        if !self.obj(v)?.fields.contains_key(key) {
            self.reserve(80 + key.len())?;
        }
        self.obj_mut(v)?.fields.insert(key.to_owned(), val);
        Ok(())
    }
    pub fn named(&mut self, class: &str, text: &str) -> Result<Value> {
        self.reserve(text.len())?;
        let v = self.alloc(class)?;
        self.obj_mut(v)?.text = text.into();
        Ok(v)
    }
    pub fn intern(&mut self, class: &str, text: &str) -> Result<Value> {
        let key = (class.to_owned(), text.to_owned());
        if let Some(v) = self.interned.get(&key) {
            return Ok(*v);
        }
        self.reserve(class.len() + text.len() + 64)?;
        let v = self.named(class, text)?;
        self.interned.insert(key, v);
        Ok(v)
    }
    pub fn string(&mut self, text: &str) -> Result<Value> {
        self.named("java/lang/String", text)
    }
    pub fn display(&self, x: Value) -> Result<String> {
        Ok(match x {
            Null => "null".into(),
            I(v) => v.to_string(),
            J(v) => v.to_string(),
            F(v) => v.to_string(),
            D(v) => v.to_string(),
            Ref(_) => {
                let obj = self.obj(x)?;
                if let Some(v) = obj.get("#value") {
                    if obj.class == "java/lang/Boolean" {
                        return Ok(v.boolean()?.to_string());
                    }
                    if !matches!(v, Ref(_)) {
                        return self.display(v);
                    }
                }
                if !obj.text.is_empty()
                    || obj.class == "java/lang/String"
                    || obj.class == "java/lang/StringBuilder"
                {
                    obj.text.clone()
                } else {
                    return Err(Error::new(format!("unsupported toString on {}", obj.class)));
                }
            }
            Void => return Err("void value".into()),
        })
    }
    pub fn sequence(&mut self, class: &str, values: &[Value]) -> Result<Value> {
        self.reserve(values.len() * size_of::<Value>())?;
        let v = self.alloc(class)?;
        self.obj_mut(v)?.elements = values.to_vec();
        Ok(v)
    }
    pub fn exception(&mut self, class: &str) -> Error {
        match self.alloc(class) {
            Ok(v) => Error::thrown(v, class),
            Err(e) => e,
        }
    }
    pub fn is_instance(&self, host: &dyn Bindings, v: Value, parent: &str) -> bool {
        let Ok(name) = self.kind(v) else {
            return false;
        };
        self.classes.is_a_with(name, parent, |n, p| {
            host.is_a(n, p) || super::standard::is_a(n, p)
        })
    }
    /// Collect only between callbacks. Host references must be supplied as
    /// roots. IDs are monotonic, so freed handles cannot alias new objects.
    pub fn collect(&mut self, roots: &[Value]) -> Result<usize> {
        if self.depth != 0 {
            return Err("collection during execution".into());
        }
        let mut stack = roots.to_vec();
        stack.extend(self.statics.values().copied());
        stack.extend(self.interned.values().copied());
        let mut live = HashSet::new();
        while let Some(v) = stack.pop() {
            if let Ref(id) = v
                && live.insert(id)
            {
                let obj = self.obj(v)?;
                stack.extend(obj.fields.values().copied());
                stack.extend(obj.elements.iter().copied());
            }
        }
        let old = self.heap.len();
        self.heap.retain(|id, _| live.contains(id));
        self.bytes = self
            .heap
            .values()
            .map(|o| {
                160 + o.class.len()
                    + o.text.capacity()
                    + o.bytes.capacity()
                    + o.elements.capacity() * size_of::<Value>()
                    + o.fields.keys().map(|k| k.len() + 80).sum::<usize>()
                    + o.lambda.as_ref().map_or(0, Lambda::heap_bytes)
            })
            .sum::<usize>()
            + self
                .interned
                .keys()
                .map(|(k, v)| k.len() + v.len() + 64)
                .sum::<usize>()
            + self
                .statics
                .keys()
                .map(|m| m.owner.len() + m.name.len() + m.desc.len() + 96)
                .sum::<usize>();
        Ok(old - self.heap.len())
    }
}
