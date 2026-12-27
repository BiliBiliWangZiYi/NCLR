//! Bounded Mixin subset transformer for imported Fabric classes.
//!
//! This is deliberately not a full Mixin implementation. It applies a
//! verifiable subset at import time: accessors, invokers, shadows, injectors,
//! redirects, overwrites, modify-variable/argument/return/expression handlers,
//! MixinExtras wrap operations and common sugar annotations, including
//! constructors, static initializers and inherited target members. Unsupported
//! targets or annotations are reported and skipped instead of guessing.

use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};

const MIXIN: &str = "org/spongepowered/asm/mixin/Mixin";
const SHADOW: &str = "org/spongepowered/asm/mixin/Shadow";
const ACCESSOR: &str = "org/spongepowered/asm/mixin/gen/Accessor";
const INVOKER: &str = "org/spongepowered/asm/mixin/gen/Invoker";
const INJECT: &str = "org/spongepowered/asm/mixin/injection/Inject";
const REDIRECT: &str = "org/spongepowered/asm/mixin/injection/Redirect";
const OVERWRITE: &str = "org/spongepowered/asm/mixin/Overwrite";
const MODIFY_VARIABLE: &str = "org/spongepowered/asm/mixin/injection/ModifyVariable";
const MODIFY_ARG: &str = "org/spongepowered/asm/mixin/injection/ModifyArg";
const MODIFY_ARGS: &str = "org/spongepowered/asm/mixin/injection/ModifyArgs";
const MODIFY_CONSTANT: &str = "org/spongepowered/asm/mixin/injection/ModifyConstant";
const MODIFY_RECEIVER: &str = "com/llamalad7/mixinextras/injector/ModifyReceiver";
const WRAP_WITH_CONDITION: &str = "com/llamalad7/mixinextras/injector/WrapWithCondition";
const WRAP_WITH_CONDITION_V2: &str = "com/llamalad7/mixinextras/injector/v2/WrapWithCondition";
const MUTABLE: &str = "org/spongepowered/asm/mixin/Mutable";
const UNIQUE: &str = "org/spongepowered/asm/mixin/Unique";
const FINAL: &str = "org/spongepowered/asm/mixin/Final";
const PSEUDO: &str = "org/spongepowered/asm/mixin/Pseudo";
const IMPLEMENTS: &str = "org/spongepowered/asm/mixin/Implements";
const INTERFACE: &str = "org/spongepowered/asm/mixin/Interface";
const COERCE: &str = "org/spongepowered/asm/mixin/injection/Coerce";
const LOCAL: &str = "com/llamalad7/mixinextras/sugar/Local";
const SHARE: &str = "com/llamalad7/mixinextras/sugar/Share";
const LOCAL_REF_PREFIX: &str = "com/llamalad7/mixinextras/sugar/ref/";
const LOCAL_REF: &str = "com/llamalad7/mixinextras/sugar/ref/LocalRef";
const LOCAL_BOOLEAN_REF: &str = "com/llamalad7/mixinextras/sugar/ref/LocalBooleanRef";
const LOCAL_BYTE_REF: &str = "com/llamalad7/mixinextras/sugar/ref/LocalByteRef";
const LOCAL_CHAR_REF: &str = "com/llamalad7/mixinextras/sugar/ref/LocalCharRef";
const LOCAL_SHORT_REF: &str = "com/llamalad7/mixinextras/sugar/ref/LocalShortRef";
const LOCAL_INT_REF: &str = "com/llamalad7/mixinextras/sugar/ref/LocalIntRef";
const LOCAL_LONG_REF: &str = "com/llamalad7/mixinextras/sugar/ref/LocalLongRef";
const LOCAL_FLOAT_REF: &str = "com/llamalad7/mixinextras/sugar/ref/LocalFloatRef";
const LOCAL_DOUBLE_REF: &str = "com/llamalad7/mixinextras/sugar/ref/LocalDoubleRef";
const SURROGATE: &str = "org/spongepowered/asm/mixin/injection/Surrogate";
const GROUP: &str = "org/spongepowered/asm/mixin/injection/Group";
const INTRINSIC: &str = "org/spongepowered/asm/mixin/Intrinsic";
const DYNAMIC: &str = "org/spongepowered/asm/mixin/Dynamic";
const DEFINITION: &str = "com/llamalad7/mixinextras/expression/Definition";
const DEFINITIONS: &str = "com/llamalad7/mixinextras/expression/Definitions";
const EXPRESSION: &str = "com/llamalad7/mixinextras/expression/Expression";
const EXPRESSIONS: &str = "com/llamalad7/mixinextras/expression/Expressions";
const OPERATION: &str = "com/llamalad7/mixinextras/injector/wrapoperation/Operation";
const ARGS: &str = "org/spongepowered/asm/mixin/injection/invoke/arg/Args";
const WRAP_OPERATION: &str = "com/llamalad7/mixinextras/injector/wrapoperation/WrapOperation";
const WRAP_METHOD: &str = "com/llamalad7/mixinextras/injector/wrapmethod/WrapMethod";
const MODIFY_EXPRESSION_VALUE: &str = "com/llamalad7/mixinextras/injector/ModifyExpressionValue";
const MODIFY_RETURN_VALUE: &str = "com/llamalad7/mixinextras/injector/ModifyReturnValue";
const AT: &str = "org/spongepowered/asm/mixin/injection/At";
const SLICE: &str = "org/spongepowered/asm/mixin/injection/Slice";
const DESC: &str = "org/spongepowered/asm/mixin/injection/Desc";
const CONSTANT: &str = "org/spongepowered/asm/mixin/injection/Constant";
const CALLBACK_INFO: &str = "org/spongepowered/asm/mixin/injection/callback/CallbackInfo";
const CALLBACK_RETURNABLE: &str =
    "org/spongepowered/asm/mixin/injection/callback/CallbackInfoReturnable";

const MAX_CLASS: usize = 512 * 1024;
const MAX_ANNOTATIONS: usize = 4096;
const MAX_ANNOTATION_DEPTH: usize = 16;

#[derive(Clone, Debug, PartialEq)]
pub enum CpEntry {
    Unused,
    Utf8(String),
    Integer(i32),
    Float(f32),
    Long(i64),
    Double(f64),
    Class(u16),
    String(u16),
    Fieldref(u16, u16),
    Methodref(u16, u16),
    InterfaceMethodref(u16, u16),
    NameAndType(u16, u16),
    MethodHandle(u8, u16),
    MethodType(u16),
    Dynamic(u16, u16),
    InvokeDynamic(u16, u16),
    Module(u16),
    Package(u16),
}

#[derive(Clone, Debug)]
pub struct Attribute {
    pub name: String,
    pub data: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct Field {
    pub access: u16,
    pub name: String,
    pub descriptor: String,
    pub attributes: Vec<Attribute>,
}

#[derive(Clone, Debug, Default)]
pub struct Code {
    pub max_stack: u16,
    pub max_locals: u16,
    pub code: Vec<u8>,
    pub handlers: Vec<Handler>,
    pub attributes: Vec<Attribute>,
}

#[derive(Clone, Debug)]
pub struct Handler {
    pub start: u16,
    pub end: u16,
    pub target: u16,
    pub catch: u16,
}

#[derive(Clone, Debug)]
pub struct Method {
    pub access: u16,
    pub name: String,
    pub descriptor: String,
    pub attributes: Vec<Attribute>,
    pub code: Option<Code>,
}

#[derive(Clone, Debug)]
pub struct ClassFile {
    pub minor: u16,
    pub major: u16,
    pub constants: Vec<CpEntry>,
    pub access: u16,
    pub this_class: u16,
    pub super_class: u16,
    pub interfaces: Vec<u16>,
    pub fields: Vec<Field>,
    pub methods: Vec<Method>,
    pub attributes: Vec<Attribute>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum AnnotationValue {
    String(String),
    Class(String),
    Enum(String, String),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    Boolean(bool),
    Array(Vec<AnnotationValue>),
    Annotation(Annotation),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Annotation {
    pub kind: String,
    pub values: BTreeMap<String, AnnotationValue>,
}

impl Annotation {
    pub fn new(kind: &str) -> Self {
        Self {
            kind: kind.to_owned(),
            values: BTreeMap::new(),
        }
    }
    pub fn value(mut self, key: &str, value: AnnotationValue) -> Self {
        self.values.insert(key.to_owned(), value);
        self
    }
    fn get(&self, key: &str) -> Option<&AnnotationValue> {
        self.values.get(key)
    }
    fn string(&self, key: &str) -> Option<&str> {
        match self.get(key) {
            Some(AnnotationValue::String(s)) => Some(s),
            _ => None,
        }
    }
    fn strings(&self, key: &str) -> Vec<&str> {
        match self.get(key) {
            Some(AnnotationValue::String(s)) => vec![s.as_str()],
            Some(AnnotationValue::Array(values)) => values
                .iter()
                .filter_map(|v| match v {
                    AnnotationValue::String(s) => Some(s.as_str()),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        }
    }
    fn int(&self, key: &str) -> Option<i32> {
        match self.get(key) {
            Some(AnnotationValue::Int(v)) => Some(*v),
            _ => None,
        }
    }
    fn bool(&self, key: &str) -> Option<bool> {
        match self.get(key) {
            Some(AnnotationValue::Boolean(v)) => Some(*v),
            _ => None,
        }
    }
    fn has(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    fn annotations(&self, key: &str) -> Vec<&Annotation> {
        match self.get(key) {
            Some(AnnotationValue::Annotation(a)) => vec![a],
            Some(AnnotationValue::Array(values)) => values
                .iter()
                .filter_map(|v| match v {
                    AnnotationValue::Annotation(a) => Some(a),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        }
    }
    fn enum_name(&self, key: &str) -> Option<&str> {
        match self.get(key) {
            Some(AnnotationValue::Enum(_, name)) => Some(name),
            _ => None,
        }
    }
    fn class_names(&self, key: &str) -> Vec<String> {
        fn collect(value: &AnnotationValue, out: &mut Vec<String>) {
            match value {
                AnnotationValue::Class(s) => out.push(class_descriptor(s)),
                AnnotationValue::Array(values) => {
                    for value in values {
                        collect(value, out);
                    }
                }
                _ => {}
            }
        }
        let mut out = Vec::new();
        if let Some(value) = self.get(key) {
            collect(value, &mut out);
        }
        out
    }
}

fn class_descriptor(value: &str) -> String {
    value
        .strip_prefix('L')
        .and_then(|s| s.strip_suffix(';'))
        .unwrap_or(value)
        .to_owned()
}

fn local_type_descriptor(value: &str) -> String {
    match value {
        "boolean" => "Z".into(),
        "byte" => "B".into(),
        "char" => "C".into(),
        "short" => "S".into(),
        "int" => "I".into(),
        "long" => "J".into(),
        "float" => "F".into(),
        "double" => "D".into(),
        _ if value.starts_with('[')
            || value.starts_with('L') && value.ends_with(';')
            || value.len() == 1 =>
        {
            value.to_owned()
        }
        _ => format!("L{value};"),
    }
}

fn annotation_name(kind: &str) -> &str {
    kind.strip_prefix('L')
        .and_then(|s| s.strip_suffix(';'))
        .unwrap_or(kind)
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, at: 0 }
    }
    fn u1(&mut self) -> Result<u8, String> {
        let value = *self.bytes.get(self.at).ok_or("truncated class file")?;
        self.at += 1;
        Ok(value)
    }
    fn u2(&mut self) -> Result<u16, String> {
        Ok(((self.u1()? as u16) << 8) | self.u1()? as u16)
    }
    fn u4(&mut self) -> Result<u32, String> {
        Ok(((self.u2()? as u32) << 16) | self.u2()? as u32)
    }
    fn take(&mut self, count: usize) -> Result<&'a [u8], String> {
        let end = self
            .at
            .checked_add(count)
            .filter(|end| *end <= self.bytes.len())
            .ok_or("truncated class file")?;
        let slice = &self.bytes[self.at..end];
        self.at = end;
        Ok(slice)
    }

}

fn decode_modified_utf8(bytes: &[u8]) -> Result<String, String> {
    if let Ok(s) = std::str::from_utf8(bytes) {
        return Ok(s.to_owned());
    }
    let mut units = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let lead = bytes[at];
        at += 1;
        let (mut unit, extra) = match lead {
            1..=127 => (lead as u16, 0),
            0xc0..=0xdf => ((lead & 31) as u16, 1),
            0xe0..=0xef => ((lead & 15) as u16, 2),
            _ => return Err("invalid modified UTF-8".into()),
        };
        for _ in 0..extra {
            let next = *bytes.get(at).ok_or("invalid modified UTF-8")?;
            at += 1;
            if next & 0xc0 != 0x80 {
                return Err("invalid modified UTF-8".into());
            }
            unit = (unit << 6) | (next & 63) as u16;
        }
        if (extra == 1 && (1..128).contains(&unit)) || (extra == 2 && unit < 2048) {
            return Err("overlong modified UTF-8".into());
        }
        units.push(unit);
    }
    String::from_utf16(&units).map_err(|_| "unpaired UTF-16 surrogate".into())
}

fn encode_modified_utf8(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    for unit in text.encode_utf16() {
        if unit == 0 || (0x80..=0x7ff).contains(&unit) {
            out.push(0xc0 | (unit >> 6) as u8);
            out.push(0x80 | (unit & 0x3f) as u8);
        } else if unit < 0x80 {
            out.push(unit as u8);
        } else {
            out.push(0xe0 | (unit >> 12) as u8);
            out.push(0x80 | ((unit >> 6) & 0x3f) as u8);
            out.push(0x80 | (unit & 0x3f) as u8);
        }
    }
    out
}

impl ClassFile {
    pub fn new(name: &str, super_name: &str, access: u16) -> Result<Self, String> {
        let mut file = Self {
            minor: 0,
            major: 52,
            constants: vec![CpEntry::Unused],
            access,
            this_class: 0,
            super_class: 0,
            interfaces: Vec::new(),
            fields: Vec::new(),
            methods: Vec::new(),
            attributes: Vec::new(),
        };
        file.this_class = file.class(name)?;
        if !super_name.is_empty() {
            file.super_class = file.class(super_name)?;
        }
        Ok(file)
    }

    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > MAX_CLASS {
            return Err("class size limit".into());
        }
        let mut reader = Reader::new(bytes);
        if reader.u4()? != 0xCAFE_BABE {
            return Err("not a class file".into());
        }
        let minor = reader.u2()?;
        let major = reader.u2()?;
        let count = reader.u2()? as usize;
        if count == 0 || count > bytes.len() / 3 + 1 {
            return Err("invalid constant count".into());
        }
        let mut constants = vec![CpEntry::Unused; count];
        let mut index = 1;
        while index < count {
            let tag = reader.u1()?;
            let slot = index;
            constants[slot] = match tag {
                1 => {
                    let length = reader.u2()? as usize;
                    let text = decode_modified_utf8(reader.take(length)?)?;
                    CpEntry::Utf8(text)
                }
                3 => CpEntry::Integer(reader.u4()? as i32),
                4 => CpEntry::Float(f32::from_bits(reader.u4()?)),
                5 => {
                    if index + 1 >= count {
                        return Err("missing long slot".into());
                    }
                    let high = reader.u4()? as u64;
                    let low = reader.u4()? as u64;
                    index += 1;
                    CpEntry::Long(((high << 32) | low) as i64)
                }
                6 => {
                    if index + 1 >= count {
                        return Err("missing double slot".into());
                    }
                    let high = reader.u4()? as u64;
                    let low = reader.u4()? as u64;
                    index += 1;
                    CpEntry::Double(f64::from_bits((high << 32) | low))
                }
                7 => CpEntry::Class(reader.u2()?),
                8 => CpEntry::String(reader.u2()?),
                9 => CpEntry::Fieldref(reader.u2()?, reader.u2()?),
                10 => CpEntry::Methodref(reader.u2()?, reader.u2()?),
                11 => CpEntry::InterfaceMethodref(reader.u2()?, reader.u2()?),
                12 => CpEntry::NameAndType(reader.u2()?, reader.u2()?),
                15 => CpEntry::MethodHandle(reader.u1()?, reader.u2()?),
                16 => CpEntry::MethodType(reader.u2()?),
                17 => CpEntry::Dynamic(reader.u2()?, reader.u2()?),
                18 => CpEntry::InvokeDynamic(reader.u2()?, reader.u2()?),
                19 => CpEntry::Module(reader.u2()?),
                20 => CpEntry::Package(reader.u2()?),
                other => return Err(format!("constant tag {other} at {index}")),
            };
            index += 1;
        }
        let access = reader.u2()?;
        let this_class = reader.u2()?;
        let super_class = reader.u2()?;
        let interface_count = reader.u2()? as usize;
        if interface_count > 256 {
            return Err("interface limit".into());
        }
        let mut interfaces = Vec::with_capacity(interface_count);
        for _ in 0..interface_count {
            interfaces.push(reader.u2()?);
        }
        let mut file = Self {
            minor,
            major,
            constants,
            access,
            this_class,
            super_class,
            interfaces,
            fields: Vec::new(),
            methods: Vec::new(),
            attributes: Vec::new(),
        };
        let field_count = reader.u2()? as usize;
        if field_count > 1024 {
            return Err("field limit".into());
        }
        for _ in 0..field_count {
            let access = reader.u2()?;
            let name = file.utf8(reader.u2()? as usize)?;
            let descriptor = file.utf8(reader.u2()? as usize)?;
            let attributes = file.read_attributes(&mut reader)?;
            file.fields.push(Field {
                access,
                name,
                descriptor,
                attributes,
            });
        }
        let method_count = reader.u2()? as usize;
        if method_count > 1024 {
            return Err("method limit".into());
        }
        for _ in 0..method_count {
            let access = reader.u2()?;
            let name = file.utf8(reader.u2()? as usize)?;
            let descriptor = file.utf8(reader.u2()? as usize)?;
            let attribute_count = reader.u2()? as usize;
            let mut attributes = Vec::new();
            let mut code = None;
            for _ in 0..attribute_count {
                let attr_name = file.utf8(reader.u2()? as usize)?;
                let length = reader.u4()? as usize;
                let body = reader.take(length)?;
                if attr_name == "Code" {
                    if code.is_some() {
                        return Err("duplicate Code attribute".into());
                    }
                    code = Some(file.parse_code(body)?);
                } else {
                    attributes.push(Attribute {
                        name: attr_name,
                        data: body.to_vec(),
                    });
                }
            }
            file.methods.push(Method {
                access,
                name,
                descriptor,
                attributes,
                code,
            });
        }
        file.attributes = file.read_attributes(&mut reader)?;
        if reader.at != bytes.len() {
            return Err("trailing class bytes".into());
        }
        Ok(file)
    }

    fn read_attributes(&self, reader: &mut Reader<'_>) -> Result<Vec<Attribute>, String> {
        let count = reader.u2()? as usize;
        if count > 4096 {
            return Err("attribute limit".into());
        }
        let mut attributes = Vec::with_capacity(count);
        for _ in 0..count {
            let name = self.utf8(reader.u2()? as usize)?;
            let length = reader.u4()? as usize;
            let data = reader.take(length)?.to_vec();
            attributes.push(Attribute { name, data });
        }
        Ok(attributes)
    }

    fn parse_code(&self, body: &[u8]) -> Result<Code, String> {
        let mut reader = Reader::new(body);
        let max_stack = reader.u2()?;
        let max_locals = reader.u2()?;
        let length = reader.u4()? as usize;
        if length == 0 || length > 65535 {
            return Err("method code size".into());
        }
        let code = reader.take(length)?.to_vec();
        let handler_count = reader.u2()? as usize;
        if handler_count > 1024 {
            return Err("handler limit".into());
        }
        let mut handlers = Vec::with_capacity(handler_count);
        for _ in 0..handler_count {
            handlers.push(Handler {
                start: reader.u2()?,
                end: reader.u2()?,
                target: reader.u2()?,
                catch: reader.u2()?,
            });
        }
        let attributes = self.read_attributes(&mut reader)?;
        if reader.at != body.len() {
            return Err("trailing Code bytes".into());
        }
        Ok(Code {
            max_stack,
            max_locals,
            code,
            handlers,
            attributes,
        })
    }

    pub fn utf8(&self, index: usize) -> Result<String, String> {
        match self.constants.get(index) {
            Some(CpEntry::Utf8(text)) => Ok(text.clone()),
            _ => Err("invalid UTF-8 constant".into()),
        }
    }

    pub fn class_name(&self, index: usize) -> Result<String, String> {
        match self.constants.get(index) {
            Some(CpEntry::Class(name)) => self.utf8(*name as usize),
            _ => Err("invalid class constant".into()),
        }
    }

    pub fn this_name(&self) -> Result<String, String> {
        self.class_name(self.this_class as usize)
    }

    pub fn super_name(&self) -> Result<String, String> {
        if self.super_class == 0 {
            return Ok(String::new());
        }
        self.class_name(self.super_class as usize)
    }

    fn add_constant(&mut self, entry: CpEntry) -> Result<u16, String> {
        if entry == CpEntry::Unused {
            return Err("cannot add unused constant".into());
        }
        for (index, existing) in self.constants.iter().enumerate().skip(1) {
            if *existing == entry {
                return Ok(index as u16);
            }
        }
        let wide = matches!(entry, CpEntry::Long(_) | CpEntry::Double(_));
        let needed = if wide { 2 } else { 1 };
        if self.constants.len() + needed > u16::MAX as usize {
            return Err("constant pool limit".into());
        }
        let index = self.constants.len() as u16;
        self.constants.push(entry);
        if wide {
            self.constants.push(CpEntry::Unused);
        }
        Ok(index)
    }

    pub fn utf8_index(&mut self, text: &str) -> Result<u16, String> {
        self.add_constant(CpEntry::Utf8(text.to_owned()))
    }
    fn utf8_lookup(&self, text: &str) -> Result<u16, String> {
        self.constants
            .iter()
            .enumerate()
            .skip(1)
            .find_map(|(index, entry)| match entry {
                CpEntry::Utf8(value) if value == text => Some(index as u16),
                _ => None,
            })
            .ok_or_else(|| "missing UTF-8 constant".to_owned())
    }
    pub fn class(&mut self, name: &str) -> Result<u16, String> {
        let name_index = self.utf8_index(name)?;
        self.add_constant(CpEntry::Class(name_index))
    }
    pub fn string(&mut self, text: &str) -> Result<u16, String> {
        let utf8 = self.utf8_index(text)?;
        self.add_constant(CpEntry::String(utf8))
    }
    pub fn integer(&mut self, value: i32) -> Result<u16, String> {
        self.add_constant(CpEntry::Integer(value))
    }
    pub fn float(&mut self, value: f32) -> Result<u16, String> {
        self.add_constant(CpEntry::Float(value))
    }
    pub fn long(&mut self, value: i64) -> Result<u16, String> {
        self.add_constant(CpEntry::Long(value))
    }
    pub fn double(&mut self, value: f64) -> Result<u16, String> {
        self.add_constant(CpEntry::Double(value))
    }
    pub fn name_and_type(&mut self, name: &str, descriptor: &str) -> Result<u16, String> {
        let name = self.utf8_index(name)?;
        let descriptor = self.utf8_index(descriptor)?;
        self.add_constant(CpEntry::NameAndType(name, descriptor))
    }
    pub fn fieldref(&mut self, owner: &str, name: &str, descriptor: &str) -> Result<u16, String> {
        let class = self.class(owner)?;
        let nat = self.name_and_type(name, descriptor)?;
        self.add_constant(CpEntry::Fieldref(class, nat))
    }
    pub fn methodref(
        &mut self,
        owner: &str,
        name: &str,
        descriptor: &str,
        interface: bool,
    ) -> Result<u16, String> {
        let class = self.class(owner)?;
        let nat = self.name_and_type(name, descriptor)?;
        if interface {
            self.add_constant(CpEntry::InterfaceMethodref(class, nat))
        } else {
            self.add_constant(CpEntry::Methodref(class, nat))
        }
    }
    pub fn method_handle(&mut self, kind: u8, reference: u16) -> Result<u16, String> {
        self.add_constant(CpEntry::MethodHandle(kind, reference))
    }
    pub fn method_type(&mut self, descriptor: &str) -> Result<u16, String> {
        let descriptor = self.utf8_index(descriptor)?;
        self.add_constant(CpEntry::MethodType(descriptor))
    }
    pub fn invoke_dynamic(
        &mut self,
        bootstrap: u16,
        name: &str,
        descriptor: &str,
    ) -> Result<u16, String> {
        let nat = self.name_and_type(name, descriptor)?;
        self.add_constant(CpEntry::InvokeDynamic(bootstrap, nat))
    }
    pub fn add_bootstrap_method(
        &mut self,
        method_handle: u16,
        arguments: &[u16],
    ) -> Result<u16, String> {
        let mut table = BootstrapTable::read(self)?;
        let index = table.add(method_handle, arguments.to_vec())?;
        table.write(self)?;
        Ok(index)
    }

    pub fn add_field(&mut self, access: u16, name: &str, descriptor: &str) {
        self.fields.push(Field {
            access,
            name: name.to_owned(),
            descriptor: descriptor.to_owned(),
            attributes: Vec::new(),
        });
    }

    pub fn add_method(
        &mut self,
        access: u16,
        name: &str,
        descriptor: &str,
        code: Option<Code>,
    ) {
        self.methods.push(Method {
            access,
            name: name.to_owned(),
            descriptor: descriptor.to_owned(),
            attributes: Vec::new(),
            code,
        });
    }

    pub fn annotate_class(&mut self, annotation: Annotation) -> Result<(), String> {
        let data = self.encode_annotations(&[annotation])?;
        self.attributes.push(Attribute {
            name: "RuntimeInvisibleAnnotations".into(),
            data,
        });
        Ok(())
    }

    pub fn annotate_method(
        &mut self,
        name: &str,
        descriptor: &str,
        annotation: Annotation,
    ) -> Result<(), String> {
        let data = self.encode_annotations(&[annotation])?;
        let method = self
            .methods
            .iter_mut()
            .find(|m| m.name == name && m.descriptor == descriptor)
            .ok_or("missing method for annotation")?;
        method.attributes.push(Attribute {
            name: "RuntimeInvisibleAnnotations".into(),
            data,
        });
        Ok(())
    }

    pub fn annotate_field(
        &mut self,
        name: &str,
        descriptor: &str,
        annotation: Annotation,
    ) -> Result<(), String> {
        let data = self.encode_annotations(&[annotation])?;
        let field = self
            .fields
            .iter_mut()
            .find(|f| f.name == name && f.descriptor == descriptor)
            .ok_or("missing field for annotation")?;
        field.attributes.push(Attribute {
            name: "RuntimeInvisibleAnnotations".into(),
            data,
        });
        Ok(())
    }

    fn encode_annotations(&mut self, annotations: &[Annotation]) -> Result<Vec<u8>, String> {
        let mut out = Vec::new();
        out.extend_from_slice(&(annotations.len() as u16).to_be_bytes());
        for annotation in annotations {
            self.encode_annotation(&mut out, annotation)?;
        }
        Ok(out)
    }

    fn encode_annotation(&mut self, out: &mut Vec<u8>, annotation: &Annotation) -> Result<(), String> {
        let kind = format!("L{};", annotation.kind);
        let kind_index = self.utf8_index(&kind)?;
        out.extend_from_slice(&kind_index.to_be_bytes());
        out.extend_from_slice(&(annotation.values.len() as u16).to_be_bytes());
        for (key, value) in &annotation.values {
            let key_index = self.utf8_index(key)?;
            out.extend_from_slice(&key_index.to_be_bytes());
            self.encode_annotation_value(out, value)?;
        }
        Ok(())
    }

    fn encode_annotation_value(
        &mut self,
        out: &mut Vec<u8>,
        value: &AnnotationValue,
    ) -> Result<(), String> {
        match value {
            AnnotationValue::String(text) => {
                out.push(b's');
                let index = self.utf8_index(text)?;
                out.extend_from_slice(&index.to_be_bytes());
            }
            AnnotationValue::Class(descriptor) => {
                out.push(b'c');
                let index = self.utf8_index(descriptor)?;
                out.extend_from_slice(&index.to_be_bytes());
            }
            AnnotationValue::Enum(kind, name) => {
                out.push(b'e');
                let kind = format!("L{kind};");
                let kind_index = self.utf8_index(&kind)?;
                let name_index = self.utf8_index(name)?;
                out.extend_from_slice(&kind_index.to_be_bytes());
                out.extend_from_slice(&name_index.to_be_bytes());
            }
            AnnotationValue::Int(value) => {
                out.push(b'I');
                let index = self.integer(*value)?;
                out.extend_from_slice(&index.to_be_bytes());
            }
            AnnotationValue::Long(value) => {
                out.push(b'J');
                let index = self.long(*value)?;
                out.extend_from_slice(&index.to_be_bytes());
            }
            AnnotationValue::Float(value) => {
                out.push(b'F');
                let index = self.float(*value)?;
                out.extend_from_slice(&index.to_be_bytes());
            }
            AnnotationValue::Double(value) => {
                out.push(b'D');
                let index = self.double(*value)?;
                out.extend_from_slice(&index.to_be_bytes());
            }
            AnnotationValue::Boolean(value) => {
                out.push(b'Z');
                let index = self.integer(if *value { 1 } else { 0 })?;
                out.extend_from_slice(&index.to_be_bytes());
            }
            AnnotationValue::Array(values) => {
                out.push(b'[');
                out.extend_from_slice(&(values.len() as u16).to_be_bytes());
                for value in values {
                    self.encode_annotation_value(out, value)?;
                }
            }
            AnnotationValue::Annotation(annotation) => {
                out.push(b'@');
                self.encode_annotation(out, annotation)?;
            }
        }
        Ok(())
    }

    fn parse_annotations(&self, attributes: &[Attribute]) -> Result<Vec<Annotation>, String> {
        let mut out = Vec::new();
        for attribute in attributes {
            if attribute.name != "RuntimeVisibleAnnotations"
                && attribute.name != "RuntimeInvisibleAnnotations"
            {
                continue;
            }
            let mut reader = Reader::new(&attribute.data);
            let count = reader.u2()? as usize;
            if out.len() + count > MAX_ANNOTATIONS {
                return Err("annotation limit".into());
            }
            for _ in 0..count {
                out.push(self.parse_annotation(&mut reader, 0)?);
            }
            if reader.at != attribute.data.len() {
                return Err("trailing annotation bytes".into());
            }
        }
        Ok(out)
    }

    fn parse_parameter_annotations(
        &self,
        attributes: &[Attribute],
    ) -> Result<Vec<Vec<Annotation>>, String> {
        let mut out: Vec<Vec<Annotation>> = Vec::new();
        for attribute in attributes {
            if attribute.name != "RuntimeVisibleParameterAnnotations"
                && attribute.name != "RuntimeInvisibleParameterAnnotations"
            {
                continue;
            }
            let mut reader = Reader::new(&attribute.data);
            let count = reader.u1()? as usize;
            if count > 255 {
                return Err("parameter annotation limit".into());
            }
            if out.len() < count {
                out.resize_with(count, Vec::new);
            }
            for slot in 0..count {
                let annotations = reader.u2()? as usize;
                if annotations > 1024 {
                    return Err("parameter annotation limit".into());
                }
                for _ in 0..annotations {
                    let annotation = self.parse_annotation(&mut reader, 0)?;
                    if out[slot].len() >= MAX_ANNOTATIONS {
                        return Err("annotation limit".into());
                    }
                    out[slot].push(annotation);
                }
            }
            if reader.at != attribute.data.len() {
                return Err("trailing parameter annotation bytes".into());
            }
        }
        Ok(out)
    }

    fn parse_annotation(&self, reader: &mut Reader<'_>, depth: usize) -> Result<Annotation, String> {
        if depth > MAX_ANNOTATION_DEPTH {
            return Err("annotation depth".into());
        }
        let kind = annotation_name(&self.utf8(reader.u2()? as usize)?).to_owned();
        let count = reader.u2()? as usize;
        if count > 1024 {
            return Err("annotation value limit".into());
        }
        let mut values = BTreeMap::new();
        for _ in 0..count {
            let key = self.utf8(reader.u2()? as usize)?;
            let value = self.parse_annotation_value(reader, depth + 1)?;
            if values.insert(key, value).is_some() {
                return Err("duplicate annotation key".into());
            }
        }
        Ok(Annotation { kind, values })
    }

    fn parse_annotation_value(
        &self,
        reader: &mut Reader<'_>,
        depth: usize,
    ) -> Result<AnnotationValue, String> {
        if depth > MAX_ANNOTATION_DEPTH {
            return Err("annotation depth".into());
        }
        Ok(match reader.u1()? {
            b's' => AnnotationValue::String(self.utf8(reader.u2()? as usize)?),
            b'c' => AnnotationValue::Class(self.utf8(reader.u2()? as usize)?),
            b'e' => {
                let kind = class_descriptor(&self.utf8(reader.u2()? as usize)?);
                let name = self.utf8(reader.u2()? as usize)?;
                AnnotationValue::Enum(kind, name)
            }
            tag @ (b'B' | b'C' | b'I' | b'S' | b'Z') => {
                let index = reader.u2()? as usize;
                let value = match self.constants.get(index) {
                    Some(CpEntry::Integer(v)) => *v,
                    _ => return Err("invalid integer annotation".into()),
                };
                if tag == b'Z' {
                    AnnotationValue::Boolean(value != 0)
                } else {
                    AnnotationValue::Int(value)
                }
            }
            b'J' => {
                let index = reader.u2()? as usize;
                match self.constants.get(index) {
                    Some(CpEntry::Long(v)) => AnnotationValue::Long(*v),
                    _ => return Err("invalid long annotation".into()),
                }
            }
            b'F' => {
                let index = reader.u2()? as usize;
                match self.constants.get(index) {
                    Some(CpEntry::Float(v)) => AnnotationValue::Float(*v),
                    _ => return Err("invalid float annotation".into()),
                }
            }
            b'D' => {
                let index = reader.u2()? as usize;
                match self.constants.get(index) {
                    Some(CpEntry::Double(v)) => AnnotationValue::Double(*v),
                    _ => return Err("invalid double annotation".into()),
                }
            }
            b'@' => AnnotationValue::Annotation(self.parse_annotation(reader, depth + 1)?),
            b'[' => {
                let count = reader.u2()? as usize;
                if count > 4096 {
                    return Err("annotation array limit".into());
                }
                let mut values = Vec::with_capacity(count);
                for _ in 0..count {
                    values.push(self.parse_annotation_value(reader, depth + 1)?);
                }
                AnnotationValue::Array(values)
            }
            _ => return Err("unknown annotation value".into()),
        })
    }

    fn prepare(&mut self) -> Result<(), String> {
        let mut names = Vec::new();
        for field in &self.fields {
            names.push(field.name.clone());
            names.push(field.descriptor.clone());
            for attribute in &field.attributes {
                names.push(attribute.name.clone());
            }
        }
        for method in &self.methods {
            names.push(method.name.clone());
            names.push(method.descriptor.clone());
            for attribute in &method.attributes {
                names.push(attribute.name.clone());
            }
            if let Some(code) = &method.code {
                names.push("Code".to_owned());
                for attribute in &code.attributes {
                    names.push(attribute.name.clone());
                }
            }
        }
        for attribute in &self.attributes {
            names.push(attribute.name.clone());
        }
        for name in names {
            self.utf8_index(&name)?;
        }
        Ok(())
    }

    pub fn to_bytes(&mut self) -> Result<Vec<u8>, String> {
        self.prepare()?;
        let mut out = Vec::new();
        out.extend_from_slice(&0xCAFE_BABEu32.to_be_bytes());
        out.extend_from_slice(&self.minor.to_be_bytes());
        out.extend_from_slice(&self.major.to_be_bytes());
        out.extend_from_slice(&(self.constants.len() as u16).to_be_bytes());
        for entry in self.constants.iter().skip(1) {
            match entry {
                CpEntry::Unused => {}
                CpEntry::Utf8(text) => {
                    let bytes = encode_modified_utf8(text);
                    if bytes.len() > u16::MAX as usize {
                        return Err("UTF-8 constant too large".into());
                    }
                    out.push(1);
                    out.extend_from_slice(&(bytes.len() as u16).to_be_bytes());
                    out.extend_from_slice(&bytes);
                }
                CpEntry::Integer(value) => {
                    out.push(3);
                    out.extend_from_slice(&value.to_be_bytes());
                }
                CpEntry::Float(value) => {
                    out.push(4);
                    out.extend_from_slice(&value.to_bits().to_be_bytes());
                }
                CpEntry::Long(value) => {
                    out.push(5);
                    out.extend_from_slice(&value.to_be_bytes());
                }
                CpEntry::Double(value) => {
                    out.push(6);
                    out.extend_from_slice(&value.to_bits().to_be_bytes());
                }
                CpEntry::Class(index) => {
                    out.push(7);
                    out.extend_from_slice(&index.to_be_bytes());
                }
                CpEntry::String(index) => {
                    out.push(8);
                    out.extend_from_slice(&index.to_be_bytes());
                }
                CpEntry::Fieldref(class, nat) => {
                    out.push(9);
                    out.extend_from_slice(&class.to_be_bytes());
                    out.extend_from_slice(&nat.to_be_bytes());
                }
                CpEntry::Methodref(class, nat) => {
                    out.push(10);
                    out.extend_from_slice(&class.to_be_bytes());
                    out.extend_from_slice(&nat.to_be_bytes());
                }
                CpEntry::InterfaceMethodref(class, nat) => {
                    out.push(11);
                    out.extend_from_slice(&class.to_be_bytes());
                    out.extend_from_slice(&nat.to_be_bytes());
                }
                CpEntry::NameAndType(name, descriptor) => {
                    out.push(12);
                    out.extend_from_slice(&name.to_be_bytes());
                    out.extend_from_slice(&descriptor.to_be_bytes());
                }
                CpEntry::MethodHandle(kind, reference) => {
                    out.push(15);
                    out.push(*kind);
                    out.extend_from_slice(&reference.to_be_bytes());
                }
                CpEntry::MethodType(descriptor) => {
                    out.push(16);
                    out.extend_from_slice(&descriptor.to_be_bytes());
                }
                CpEntry::Dynamic(bootstrap, nat) => {
                    out.push(17);
                    out.extend_from_slice(&bootstrap.to_be_bytes());
                    out.extend_from_slice(&nat.to_be_bytes());
                }
                CpEntry::InvokeDynamic(bootstrap, nat) => {
                    out.push(18);
                    out.extend_from_slice(&bootstrap.to_be_bytes());
                    out.extend_from_slice(&nat.to_be_bytes());
                }
                CpEntry::Module(index) => {
                    out.push(19);
                    out.extend_from_slice(&index.to_be_bytes());
                }
                CpEntry::Package(index) => {
                    out.push(20);
                    out.extend_from_slice(&index.to_be_bytes());
                }
            }
        }
        out.extend_from_slice(&self.access.to_be_bytes());
        out.extend_from_slice(&self.this_class.to_be_bytes());
        out.extend_from_slice(&self.super_class.to_be_bytes());
        out.extend_from_slice(&(self.interfaces.len() as u16).to_be_bytes());
        for interface in &self.interfaces {
            out.extend_from_slice(&interface.to_be_bytes());
        }
        out.extend_from_slice(&(self.fields.len() as u16).to_be_bytes());
        for field in &self.fields {
            out.extend_from_slice(&field.access.to_be_bytes());
            out.extend_from_slice(&self.utf8_lookup(&field.name)?.to_be_bytes());
            out.extend_from_slice(&self.utf8_lookup(&field.descriptor)?.to_be_bytes());
            out.extend_from_slice(&(field.attributes.len() as u16).to_be_bytes());
            for attribute in &field.attributes {
                out.extend_from_slice(&self.utf8_lookup(&attribute.name)?.to_be_bytes());
                out.extend_from_slice(&(attribute.data.len() as u32).to_be_bytes());
                out.extend_from_slice(&attribute.data);
            }
        }
        out.extend_from_slice(&(self.methods.len() as u16).to_be_bytes());
        for method in &self.methods {
            out.extend_from_slice(&method.access.to_be_bytes());
            out.extend_from_slice(&self.utf8_lookup(&method.name)?.to_be_bytes());
            out.extend_from_slice(&self.utf8_lookup(&method.descriptor)?.to_be_bytes());
            let count = method.attributes.len() + usize::from(method.code.is_some());
            out.extend_from_slice(&(count as u16).to_be_bytes());
            for attribute in &method.attributes {
                out.extend_from_slice(&self.utf8_lookup(&attribute.name)?.to_be_bytes());
                out.extend_from_slice(&(attribute.data.len() as u32).to_be_bytes());
                out.extend_from_slice(&attribute.data);
            }
            if let Some(code) = &method.code {
                let mut body = Vec::new();
                body.extend_from_slice(&code.max_stack.to_be_bytes());
                body.extend_from_slice(&code.max_locals.to_be_bytes());
                body.extend_from_slice(&(code.code.len() as u32).to_be_bytes());
                body.extend_from_slice(&code.code);
                body.extend_from_slice(&(code.handlers.len() as u16).to_be_bytes());
                for handler in &code.handlers {
                    body.extend_from_slice(&handler.start.to_be_bytes());
                    body.extend_from_slice(&handler.end.to_be_bytes());
                    body.extend_from_slice(&handler.target.to_be_bytes());
                    body.extend_from_slice(&handler.catch.to_be_bytes());
                }
                body.extend_from_slice(&(code.attributes.len() as u16).to_be_bytes());
                for attribute in &code.attributes {
                    body.extend_from_slice(&self.utf8_lookup(&attribute.name)?.to_be_bytes());
                    body.extend_from_slice(&(attribute.data.len() as u32).to_be_bytes());
                    body.extend_from_slice(&attribute.data);
                }
                out.extend_from_slice(&self.utf8_lookup("Code")?.to_be_bytes());
                out.extend_from_slice(&(body.len() as u32).to_be_bytes());
                out.extend_from_slice(&body);
            }
        }
        out.extend_from_slice(&(self.attributes.len() as u16).to_be_bytes());
        for attribute in &self.attributes {
            out.extend_from_slice(&self.utf8_lookup(&attribute.name)?.to_be_bytes());
            out.extend_from_slice(&(attribute.data.len() as u32).to_be_bytes());
            out.extend_from_slice(&attribute.data);
        }
        Ok(out)
    }
}

#[derive(Clone, Debug)]
enum Insn {
    Op(u8),
    Byte(u8, u8),
    Short(u8, u16),
    Ldc(u16),
    Ldc2W(u16),
    Local(u8, u16),
    Iinc(u16, i16),
    Branch(u8, usize),
    TableSwitch {
        default: usize,
        low: i32,
        targets: Vec<usize>,
    },
    LookupSwitch {
        default: usize,
        pairs: Vec<(i32, usize)>,
    },
    Invoke(u8, u16, u8),
    Cp(u8, u16),
    MultiANewArray(u16, u8),
}

#[derive(Clone, Debug)]
struct DecodedCode {
    max_stack: u16,
    max_locals: u16,
    insns: Vec<Insn>,
    handlers: Vec<DecodedHandler>,
    positions: Vec<usize>,
    code_len: usize,
}

#[derive(Clone, Debug)]
struct DecodedHandler {
    start: usize,
    end: usize,
    target: usize,
    catch: u16,
}

fn read_u1(bytes: &[u8], at: &mut usize) -> Result<u8, String> {
    let value = *bytes.get(*at).ok_or("truncated bytecode")?;
    *at += 1;
    Ok(value)
}
fn read_u2(bytes: &[u8], at: &mut usize) -> Result<u16, String> {
    Ok(((read_u1(bytes, at)? as u16) << 8) | read_u1(bytes, at)? as u16)
}
fn read_i2(bytes: &[u8], at: &mut usize) -> Result<i16, String> {
    Ok(read_u2(bytes, at)? as i16)
}
fn read_i4(bytes: &[u8], at: &mut usize) -> Result<i32, String> {
    Ok(((read_u2(bytes, at)? as u32) << 16 | read_u2(bytes, at)? as u32) as i32)
}

fn decode_insns(bytes: &[u8]) -> Result<(Vec<Insn>, Vec<usize>), String> {
    if bytes.is_empty() || bytes.len() > 65535 {
        return Err("method code size".into());
    }
    let mut offsets = vec![usize::MAX; bytes.len() + 1];
    let mut insns = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let pc = at;
        offsets[pc] = insns.len();
        let code = read_u1(bytes, &mut at)?;
        let insn = match code {
            0x00..=0x0f
            | 0x1a..=0x35
            | 0x3b..=0x83
            | 0x85..=0x98
            | 0xac..=0xb1
            | 0xbe
            | 0xbf
            | 0xc2
            | 0xc3 => Insn::Op(code),
            0x10 => Insn::Byte(code, read_u1(bytes, &mut at)?),
            0x11 => Insn::Short(code, read_u2(bytes, &mut at)?),
            0x12 => Insn::Ldc(read_u1(bytes, &mut at)? as u16),
            0x13 => Insn::Ldc(read_u2(bytes, &mut at)?),
            0x14 => Insn::Ldc2W(read_u2(bytes, &mut at)?),
            0x15..=0x19 | 0x36..=0x3a | 0xa9 => {
                Insn::Local(code, read_u1(bytes, &mut at)? as u16)
            }
            0x84 => {
                let slot = read_u1(bytes, &mut at)? as u16;
                let delta = read_u1(bytes, &mut at)? as i8 as i16;
                Insn::Iinc(slot, delta)
            }
            0x99..=0xa8 | 0xc6 | 0xc7 => {
                let target = pc as i32 + read_i2(bytes, &mut at)? as i32;
                if target < 0 || target as usize >= bytes.len() {
                    return Err("branch outside method".into());
                }
                Insn::Branch(code, target as usize)
            }
            0xaa => {
                while at % 4 != 0 {
                    read_u1(bytes, &mut at)?;
                }
                let default = pc as i32 + read_i4(bytes, &mut at)?;
                let low = read_i4(bytes, &mut at)?;
                let high = read_i4(bytes, &mut at)?;
                let count = i64::from(high) - i64::from(low) + 1;
                if !(1..=16384).contains(&count) {
                    return Err("tableswitch range".into());
                }
                let mut targets = Vec::with_capacity(count as usize);
                for _ in 0..count {
                    let target = pc as i32 + read_i4(bytes, &mut at)?;
                    targets.push(target);
                }
                Insn::TableSwitch {
                    default: default as usize,
                    low,
                    targets: targets.into_iter().map(|t| t as usize).collect(),
                }
            }
            0xab => {
                while at % 4 != 0 {
                    read_u1(bytes, &mut at)?;
                }
                let default = pc as i32 + read_i4(bytes, &mut at)?;
                let count = read_i4(bytes, &mut at)?;
                if !(0..=16384).contains(&count) {
                    return Err("lookupswitch range".into());
                }
                let mut pairs = Vec::with_capacity(count as usize);
                for _ in 0..count {
                    let key = read_i4(bytes, &mut at)?;
                    let target = pc as i32 + read_i4(bytes, &mut at)?;
                    pairs.push((key, target as usize));
                }
                Insn::LookupSwitch {
                    default: default as usize,
                    pairs,
                }
            }
            0xb2..=0xb5 | 0xbb | 0xbd | 0xc0 | 0xc1 => {
                Insn::Cp(code, read_u2(bytes, &mut at)?)
            }
            0xb6..=0xb8 => Insn::Invoke(code, read_u2(bytes, &mut at)?, 0),
            0xb9 => {
                let index = read_u2(bytes, &mut at)?;
                let count = read_u1(bytes, &mut at)?;
                if read_u1(bytes, &mut at)? != 0 {
                    return Err("malformed invokeinterface".into());
                }
                Insn::Invoke(code, index, count)
            }
            0xba => {
                let index = read_u2(bytes, &mut at)?;
                if read_u2(bytes, &mut at)? != 0 {
                    return Err("malformed invokedynamic".into());
                }
                Insn::Invoke(code, index, 0)
            }
            0xbc => Insn::Byte(code, read_u1(bytes, &mut at)?),
            0xc4 => {
                let inner = read_u1(bytes, &mut at)?;
                match inner {
                    0x84 => {
                        let slot = read_u2(bytes, &mut at)?;
                        let delta = read_i2(bytes, &mut at)?;
                        Insn::Iinc(slot, delta)
                    }
                    0x15..=0x19 | 0x36..=0x3a | 0xa9 => {
                        Insn::Local(inner, read_u2(bytes, &mut at)?)
                    }
                    _ => return Err("invalid wide opcode".into()),
                }
            }
            0xc5 => {
                let index = read_u2(bytes, &mut at)?;
                let dims = read_u1(bytes, &mut at)?;
                if !(1..=8).contains(&dims) {
                    return Err("array rank".into());
                }
                Insn::MultiANewArray(index, dims)
            }
            0xc8 | 0xc9 => {
                let target = pc as i32 + read_i4(bytes, &mut at)?;
                if target < 0 || target as usize >= bytes.len() {
                    return Err("branch outside method".into());
                }
                Insn::Branch(code, target as usize)
            }
            _ => return Err(format!("unsupported opcode {code:#x}")),
        };
        insns.push(insn);
    }
    offsets[bytes.len()] = insns.len();
    let lookup = |pc: usize| -> Result<usize, String> {
        offsets
            .get(pc)
            .copied()
            .filter(|index| *index != usize::MAX)
            .ok_or_else(|| "not an instruction boundary".to_owned())
    };
    for insn in &mut insns {
        match insn {
            Insn::Branch(_, target) => *target = lookup(*target)?,
            Insn::TableSwitch {
                default, targets, ..
            } => {
                *default = lookup(*default)?;
                for target in targets {
                    *target = lookup(*target)?;
                }
            }
            Insn::LookupSwitch { default, pairs } => {
                *default = lookup(*default)?;
                for (_, target) in pairs {
                    *target = lookup(*target)?;
                }
            }
            _ => {}
        }
    }
    Ok((insns, offsets))
}

fn decode_code(code: &Code) -> Result<DecodedCode, String> {
    let (insns, offsets) = decode_insns(&code.code)?;
    let lookup = |pc: usize| -> Result<usize, String> {
        offsets
            .get(pc)
            .copied()
            .filter(|index| *index != usize::MAX)
            .ok_or_else(|| "not an instruction boundary".to_owned())
    };
    let mut handlers = Vec::with_capacity(code.handlers.len());
    for handler in &code.handlers {
        let start = lookup(handler.start as usize)?;
        let end = if handler.end as usize == code.code.len() {
            insns.len()
        } else {
            lookup(handler.end as usize)?
        };
        let target = lookup(handler.target as usize)?;
        handlers.push(DecodedHandler {
            start,
            end,
            target,
            catch: handler.catch,
        });
    }
    let mut positions = vec![0usize; insns.len()];
    for (pc, index) in offsets.iter().enumerate() {
        if *index != usize::MAX && *index < positions.len() {
            positions[*index] = pc;
        }
    }
    Ok(DecodedCode {
        max_stack: code.max_stack,
        max_locals: code.max_locals,
        insns,
        handlers,
        positions,
        code_len: code.code.len(),
    })
}

fn branch_is_conditional(op: u8) -> bool {
    matches!(op, 0x99..=0xa6 | 0xc6 | 0xc7)
}
fn invert_conditional(op: u8) -> Option<u8> {
    Some(match op {
        0x99 => 0x9a,
        0x9a => 0x99,
        0x9b => 0x9c,
        0x9c => 0x9b,
        0x9d => 0x9e,
        0x9e => 0x9d,
        0x9f => 0xa0,
        0xa0 => 0x9f,
        0xa1 => 0xa2,
        0xa2 => 0xa1,
        0xa3 => 0xa4,
        0xa4 => 0xa3,
        0xa5 => 0xa6,
        0xa6 => 0xa5,
        0xc6 => 0xc7,
        0xc7 => 0xc6,
        _ => return None,
    })
}

fn insn_size(insn: &Insn, pc: usize, expanded: bool) -> usize {
    match insn {
        Insn::Op(_) => 1,
        Insn::Byte(_, _) => 2,
        Insn::Short(_, _) => 3,
        Insn::Ldc(index) => {
            if *index <= 255 {
                2
            } else {
                3
            }
        }
        Insn::Ldc2W(_) => 3,
        Insn::Local(_, slot) => {
            if *slot <= 255 {
                2
            } else {
                4
            }
        }
        Insn::Iinc(slot, delta) => {
            if *slot <= 255 && (-128..=127).contains(delta) {
                3
            } else {
                6
            }
        }
        Insn::Branch(op, _) => {
            if expanded {
                if branch_is_conditional(*op) {
                    8
                } else {
                    5
                }
            } else {
                3
            }
        }
        Insn::TableSwitch { targets, .. } => {
            let padding = (4 - ((pc + 1) % 4)) % 4;
            1 + padding + 12 + 4 * targets.len()
        }
        Insn::LookupSwitch { pairs, .. } => {
            let padding = (4 - ((pc + 1) % 4)) % 4;
            1 + padding + 8 + 8 * pairs.len()
        }
        Insn::Invoke(op, _, _) => {
            if *op == 0xb9 || *op == 0xba {
                5
            } else {
                3
            }
        }
        Insn::Cp(_, _) => 3,
        Insn::MultiANewArray(_, _) => 4,
    }
}

fn encode_insns(insns: &[Insn]) -> Result<(Vec<u8>, Vec<usize>), String> {
    let mut expanded = vec![false; insns.len()];
    for (index, insn) in insns.iter().enumerate() {
        if let Insn::Branch(op, _) = insn {
            if *op == 0xc8 || *op == 0xc9 {
                expanded[index] = true;
            }
        }
    }
    let mut offsets = vec![0usize; insns.len() + 1];
    for _ in 0..32 {
        let mut changed = false;
        for _ in 0..16 {
            let mut pc = 0usize;
            let mut next = vec![0usize; insns.len() + 1];
            for (index, insn) in insns.iter().enumerate() {
                next[index] = pc;
                pc += insn_size(insn, pc, expanded[index]);
            }
            next[insns.len()] = pc;
            if next == offsets {
                break;
            }
            offsets = next;
        }
        for (index, insn) in insns.iter().enumerate() {
            if let Insn::Branch(op, target) = insn {
                if expanded[index] {
                    continue;
                }
                let delta = offsets[*target] as i64 - offsets[index] as i64;
                if delta < i16::MIN as i64 || delta > i16::MAX as i64 {
                    if branch_is_conditional(*op) || *op == 0xa7 || *op == 0xa8 {
                        expanded[index] = true;
                        changed = true;
                    } else {
                        return Err("branch out of range".into());
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }
    let mut out = Vec::new();
    for (index, insn) in insns.iter().enumerate() {
        let pc = offsets[index];
        let delta = |target: usize| -> Result<i32, String> {
            let value = offsets[target] as i64 - pc as i64;
            i32::try_from(value).map_err(|_| "branch out of range".to_owned())
        };
        match insn {
            Insn::Op(code) => out.push(*code),
            Insn::Byte(code, value) => {
                out.push(*code);
                out.push(*value);
            }
            Insn::Short(code, value) => {
                out.push(*code);
                out.extend_from_slice(&value.to_be_bytes());
            }
            Insn::Ldc(index) => {
                if *index <= 255 {
                    out.push(0x12);
                    out.push(*index as u8);
                } else {
                    out.push(0x13);
                    out.extend_from_slice(&index.to_be_bytes());
                }
            }
            Insn::Ldc2W(index) => {
                out.push(0x14);
                out.extend_from_slice(&index.to_be_bytes());
            }
            Insn::Local(code, slot) => {
                if *slot <= 255 {
                    out.push(*code);
                    out.push(*slot as u8);
                } else {
                    out.push(0xc4);
                    out.push(*code);
                    out.extend_from_slice(&slot.to_be_bytes());
                }
            }
            Insn::Iinc(slot, value) => {
                if *slot <= 255 && (-128..=127).contains(value) {
                    out.push(0x84);
                    out.push(*slot as u8);
                    out.push(*value as i8 as u8);
                } else {
                    out.push(0xc4);
                    out.push(0x84);
                    out.extend_from_slice(&slot.to_be_bytes());
                    out.extend_from_slice(&value.to_be_bytes());
                }
            }
            Insn::Branch(op, target) => {
                let value = delta(*target)?;
                if expanded[index] {
                    if branch_is_conditional(*op) {
                        let inverted = invert_conditional(*op).ok_or("invalid branch")?;
                        out.push(inverted);
                        out.extend_from_slice(&5i16.to_be_bytes());
                        out.push(0xc8);
                        out.extend_from_slice(&value.to_be_bytes());
                    } else if *op == 0xa7 || *op == 0xc8 {
                        out.push(0xc8);
                        out.extend_from_slice(&value.to_be_bytes());
                    } else if *op == 0xa8 || *op == 0xc9 {
                        out.push(0xc9);
                        out.extend_from_slice(&value.to_be_bytes());
                    } else {
                        return Err("invalid branch".into());
                    }
                } else {
                    let value = i16::try_from(value).map_err(|_| "branch out of range")?;
                    out.push(*op);
                    out.extend_from_slice(&value.to_be_bytes());
                }
            }
            Insn::TableSwitch {
                default,
                low,
                targets,
            } => {
                out.push(0xaa);
                let padding = (4 - ((pc + 1) % 4)) % 4;
                out.extend(std::iter::repeat_n(0, padding));
                out.extend_from_slice(&delta(*default)?.to_be_bytes());
                out.extend_from_slice(&low.to_be_bytes());
                let high = *low + targets.len() as i32 - 1;
                out.extend_from_slice(&high.to_be_bytes());
                for target in targets {
                    out.extend_from_slice(&delta(*target)?.to_be_bytes());
                }
            }
            Insn::LookupSwitch { default, pairs } => {
                out.push(0xab);
                let padding = (4 - ((pc + 1) % 4)) % 4;
                out.extend(std::iter::repeat_n(0, padding));
                out.extend_from_slice(&delta(*default)?.to_be_bytes());
                out.extend_from_slice(&(pairs.len() as i32).to_be_bytes());
                for (key, target) in pairs {
                    out.extend_from_slice(&key.to_be_bytes());
                    out.extend_from_slice(&delta(*target)?.to_be_bytes());
                }
            }
            Insn::Invoke(op, index, count) => {
                out.push(*op);
                out.extend_from_slice(&index.to_be_bytes());
                if *op == 0xb9 {
                    out.push(*count);
                    out.push(0);
                } else if *op == 0xba {
                    out.push(0);
                    out.push(0);
                }
            }
            Insn::Cp(op, index) => {
                out.push(*op);
                out.extend_from_slice(&index.to_be_bytes());
            }
            Insn::MultiANewArray(index, dims) => {
                out.push(0xc5);
                out.extend_from_slice(&index.to_be_bytes());
                out.push(*dims);
            }
        }
    }
    if out.len() > 65535 {
        return Err("method code too large".into());
    }
    Ok((out, offsets))
}

fn encode_code(code: &DecodedCode) -> Result<Code, String> {
    let (bytes, offsets) = encode_insns(&code.insns)?;
    let mut handlers = Vec::with_capacity(code.handlers.len());
    for handler in &code.handlers {
        let start = *offsets
            .get(handler.start)
            .filter(|value| **value != usize::MAX)
            .ok_or("invalid handler start")?;
        let end = if handler.end == code.insns.len() {
            bytes.len()
        } else {
            *offsets
                .get(handler.end)
                .filter(|value| **value != usize::MAX)
                .ok_or("invalid handler end")?
        };
        let target = *offsets
            .get(handler.target)
            .filter(|value| **value != usize::MAX)
            .ok_or("invalid handler target")?;
        handlers.push(Handler {
            start: start as u16,
            end: end as u16,
            target: target as u16,
            catch: handler.catch,
        });
    }
    Ok(Code {
        max_stack: code.max_stack,
        max_locals: code.max_locals,
        code: bytes,
        handlers,
        attributes: Vec::new(),
    })
}

#[derive(Clone, Debug)]
struct MethodDesc {
    args: Vec<String>,
    ret: String,
}

fn parse_field_type<'a>(input: &mut &'a str) -> Result<&'a str, String> {
    let start = *input;
    let mut rest = *input;
    let mut rank = 0usize;
    while rest.starts_with('[') {
        rank += 1;
        rest = &rest[1..];
    }
    if rank > 255 {
        return Err("array rank".into());
    }
    let end = match rest.as_bytes().first() {
        Some(b'B' | b'S' | b'I' | b'J' | b'F' | b'D' | b'Z' | b'C') => 1,
        Some(b'L') => rest.find(';').ok_or("invalid descriptor")? + 1,
        _ => return Err("invalid descriptor".into()),
    };
    let consumed = rank + end;
    *input = &start[consumed..];
    Ok(&start[..consumed])
}

fn parse_method_desc(desc: &str) -> Result<MethodDesc, String> {
    let mut rest = desc.strip_prefix('(').ok_or("method descriptor")?;
    let mut args = Vec::new();
    while !rest.starts_with(')') {
        args.push(parse_field_type(&mut rest)?.to_owned());
        if args.len() > 255 {
            return Err("too many parameters".into());
        }
    }
    rest = &rest[1..];
    let ret = if rest == "V" {
        "V".to_owned()
    } else {
        let ty = parse_field_type(&mut rest)?;
        if !rest.is_empty() {
            return Err("invalid return descriptor".into());
        }
        ty.to_owned()
    };
    Ok(MethodDesc { args, ret })
}

fn type_width(ty: &str) -> usize {
    if ty == "J" || ty == "D" { 2 } else { 1 }
}
fn load_op(ty: &str) -> u8 {
    match ty.as_bytes().first() {
        Some(b'J') => 0x16,
        Some(b'F') => 0x17,
        Some(b'D') => 0x18,
        Some(b'L' | b'[') => 0x19,
        _ => 0x15,
    }
}
fn store_op(ty: &str) -> u8 {
    match ty.as_bytes().first() {
        Some(b'J') => 0x37,
        Some(b'F') => 0x38,
        Some(b'D') => 0x39,
        Some(b'L' | b'[') => 0x3a,
        _ => 0x36,
    }
}
fn return_op(ty: &str) -> u8 {
    match ty.as_bytes().first() {
        Some(b'V') => 0xb1,
        Some(b'J') => 0xad,
        Some(b'F') => 0xae,
        Some(b'D') => 0xaf,
        Some(b'L' | b'[') => 0xb0,
        _ => 0xac,
    }
}
fn class_operand(ty: &str) -> &str {
    ty.strip_prefix('L')
        .and_then(|s| s.strip_suffix(';'))
        .unwrap_or(ty)
}
fn wrapper_for(ty: &str) -> Option<(&'static str, &'static str, &'static str)> {
    Some(match ty {
        "Z" => ("java/lang/Boolean", "valueOf", "booleanValue"),
        "B" => ("java/lang/Byte", "valueOf", "byteValue"),
        "C" => ("java/lang/Character", "valueOf", "charValue"),
        "S" => ("java/lang/Short", "valueOf", "shortValue"),
        "I" => ("java/lang/Integer", "valueOf", "intValue"),
        "J" => ("java/lang/Long", "valueOf", "longValue"),
        "F" => ("java/lang/Float", "valueOf", "floatValue"),
        "D" => ("java/lang/Double", "valueOf", "doubleValue"),
        _ => return None,
    })
}

fn map_targets(insn: &mut Insn, f: impl Fn(usize) -> usize) {
    match insn {
        Insn::Branch(_, target) => *target = f(*target),
        Insn::TableSwitch {
            default, targets, ..
        } => {
            *default = f(*default);
            for target in targets {
                *target = f(*target);
            }
        }
        Insn::LookupSwitch { default, pairs } => {
            *default = f(*default);
            for (_, target) in pairs {
                *target = f(*target);
            }
        }
        _ => {}
    }
}

fn splice(
    insns: &mut Vec<Insn>,
    handlers: &mut [DecodedHandler],
    pos: usize,
    fragment: Vec<Insn>,
) {
    let len = fragment.len();
    for insn in insns.iter_mut() {
        map_targets(insn, |target| if target > pos { target + len } else { target });
    }
    for handler in handlers.iter_mut() {
        if handler.start > pos {
            handler.start += len;
        }
        if handler.end > pos {
            handler.end += len;
        }
        if handler.target > pos {
            handler.target += len;
        }
    }
    let mut fragment = fragment;
    for insn in &mut fragment {
        map_targets(insn, |target| pos + target);
    }
    insns.splice(pos..pos, fragment);
}

fn remove_insn(insns: &mut Vec<Insn>, handlers: &mut [DecodedHandler], pos: usize) {
    if pos >= insns.len() {
        return;
    }
    let adjust = |target: usize| -> usize {
        if target > pos {
            target - 1
        } else {
            target
        }
    };
    for insn in insns.iter_mut() {
        map_targets(insn, adjust);
    }
    for handler in handlers.iter_mut() {
        handler.start = adjust(handler.start);
        handler.end = adjust(handler.end);
        handler.target = adjust(handler.target);
    }
    insns.remove(pos);
    let max = insns.len().saturating_sub(1);
    for insn in insns.iter_mut() {
        map_targets(insn, |target| target.min(max));
    }
    for handler in handlers.iter_mut() {
        handler.start = handler.start.min(max);
        handler.end = handler.end.min(insns.len());
        handler.target = handler.target.min(max);
    }
}

fn replace(
    insns: &mut Vec<Insn>,
    handlers: &mut [DecodedHandler],
    pos: usize,
    fragment: Vec<Insn>,
) {
    let len = fragment.len();
    let adjust = |target: usize| -> usize {
        if target == pos {
            pos
        } else if target > pos {
            target + len - 1
        } else {
            target
        }
    };
    for insn in insns.iter_mut() {
        map_targets(insn, adjust);
    }
    for handler in handlers.iter_mut() {
        handler.start = adjust(handler.start);
        handler.end = adjust(handler.end);
        handler.target = adjust(handler.target);
    }
    let mut fragment = fragment;
    for insn in &mut fragment {
        map_targets(insn, |target| pos + target);
    }
    let mut next = Vec::with_capacity(insns.len() + len - 1);
    next.extend_from_slice(&insns[..pos]);
    next.extend(fragment);
    next.extend_from_slice(&insns[pos + 1..]);
    *insns = next;
}

type RedirectMap = HashMap<(String, String, String), (String, String, String)>;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct ShareKey {
    target: String,
    method: String,
    desc: String,
    namespace: String,
    id: String,
}

#[derive(Clone, Debug)]
struct ShareSlot {
    slot: u16,
    ref_type: String,
}

struct PendingShareInit {
    target_index: usize,
    slot: u16,
    ref_type: String,
    inner: String,
}

type WrapHandlerMap = HashMap<(String, String, String), WrapOperation>;

struct MixinContext<'a> {
    redirects: &'a mut RedirectMap,
    shares: &'a mut HashMap<ShareKey, ShareSlot>,
    pending_share_inits: &'a mut Vec<PendingShareInit>,
    wrap_handlers: &'a mut WrapHandlerMap,
}

#[derive(Default)]
struct TransformState {
    redirects: HashMap<String, RedirectMap>,
    shares: HashMap<ShareKey, ShareSlot>,
    wrap_handlers: WrapHandlerMap,
}

#[derive(Clone, Debug, Default)]
pub struct ReferenceMap {
    mappings: BTreeMap<String, BTreeMap<String, String>>,
    data: BTreeMap<String, BTreeMap<String, BTreeMap<String, String>>>,
}

impl ReferenceMap {
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let value: Value = serde_json::from_slice(bytes).map_err(|_| "invalid refmap JSON")?;
        let object = value.as_object().ok_or("refmap is not an object")?;
        let mut map = Self::default();
        if let Some(mappings) = object.get("mappings") {
            parse_refmap_table(mappings, &mut map.mappings)?;
        }
        if let Some(data) = object.get("data") {
            let data = data.as_object().ok_or("refmap data is not an object")?;
            if data.len() > 64 {
                return Err("refmap context limit".into());
            }
            for (context, table) in data {
                if context.len() > 128 {
                    return Err("refmap context name".into());
                }
                let mut parsed = BTreeMap::new();
                parse_refmap_table(table, &mut parsed)?;
                map.data.insert(context.clone(), parsed);
            }
        }
        Ok(map)
    }

    fn table(&self) -> &BTreeMap<String, BTreeMap<String, String>> {
        for key in ["intermediary", "named:intermediary", "searge", "notch"] {
            if let Some(table) = self.data.get(key) {
                return table;
            }
        }
        if let Some((_, table)) = self.data.iter().next() {
            return table;
        }
        &self.mappings
    }

    pub fn remap(&self, class_name: &str, reference: &str) -> String {
        let table = self.table();
        let class = normalize_refmap_class(class_name);
        if let Some(mappings) = table.get(&class).or_else(|| table.get(class_name)) {
            if let Some(value) = mappings.get(reference) {
                return value.clone();
            }
            let compact: String = reference.chars().filter(|c| !c.is_whitespace()).collect();
            if let Some(value) = mappings.get(&compact) {
                return value.clone();
            }
            let wanted_member = refmap_member_name(reference);
            for (key, value) in mappings {
                if let Some(prefix) = key.strip_suffix('*') {
                    if reference.starts_with(prefix)
                        || wanted_member.is_some_and(|member| member.starts_with(prefix))
                    {
                        return value.clone();
                    }
                    continue;
                }
                if let Some(member) = wanted_member {
                    if refmap_member_name(key) == Some(member) {
                        return value.clone();
                    }
                }
            }
        }
        reference.to_owned()
    }

    pub fn remap_class(&self, mixin: &str, class_name: &str) -> String {
        let raw = class_name
            .strip_prefix('L')
            .and_then(|s| s.strip_suffix(';'))
            .unwrap_or(class_name);
        let mapped = self.remap(mixin, raw);
        if mapped == raw {
            return class_name.to_owned();
        }
        let mapped = mapped
            .strip_prefix('L')
            .and_then(|s| s.strip_suffix(';'))
            .unwrap_or(&mapped);
        if class_name.starts_with('L') && class_name.ends_with(';') {
            format!("L{mapped};")
        } else {
            mapped.to_owned()
        }
    }

    pub fn remap_member(&self, mixin: &str, reference: &str) -> String {
        let mapped = self.remap(mixin, reference);
        if mapped == reference {
            return reference.to_owned();
        }
        refmap_member_name(&mapped)
            .map(str::to_owned)
            .unwrap_or(mapped)
    }
}

fn refmap_member_name(reference: &str) -> Option<&str> {
    let mut text = reference;
    if text.starts_with('L') {
        let semi = text.find(';')?;
        text = &text[semi + 1..];
    }
    if let Some(dot) = text.rfind('.') {
        text = &text[dot + 1..];
    }
    if let Some(paren) = text.find('(') {
        text = &text[..paren];
    }
    if let Some(colon) = text.find(':') {
        text = &text[..colon];
    }
    if text.is_empty() { None } else { Some(text) }
}

fn normalize_refmap_class(name: &str) -> String {
    let name = name
        .strip_prefix('L')
        .and_then(|s| s.strip_suffix(';'))
        .unwrap_or(name);
    name.replace('.', "/")
}

fn parse_refmap_table(
    value: &Value,
    out: &mut BTreeMap<String, BTreeMap<String, String>>,
) -> Result<(), String> {
    let object = value.as_object().ok_or("refmap table is not an object")?;
    if object.len() > 4096 {
        return Err("refmap class limit".into());
    }
    for (class, refs) in object {
        if class.len() > 512 {
            return Err("refmap class name".into());
        }
        let refs = refs.as_object().ok_or("refmap class entry is not an object")?;
        if refs.len() > 16384 {
            return Err("refmap reference limit".into());
        }
        let mut table = BTreeMap::new();
        for (reference, mapped) in refs {
            if reference.len() > 4096 {
                return Err("refmap reference".into());
            }
            let mapped = mapped.as_str().ok_or("refmap value is not a string")?;
            if mapped.len() > 4096 {
                return Err("refmap value".into());
            }
            table.insert(reference.clone(), mapped.to_owned());
        }
        out.insert(normalize_refmap_class(class), table);
    }
    Ok(())
}

#[derive(Clone, Debug)]
pub struct MixinConfig {
    pub name: String,
    pub priority: i32,
    pub mixin_priority: i32,
    pub package: String,
    pub mixins: Vec<String>,
    pub client: Vec<String>,
    pub server: Vec<String>,
    pub refmap: Option<String>,
    pub reference_map: Option<ReferenceMap>,
    pub required: bool,
    pub injectors_default_require: i32,
    pub overwrites_require_annotations: bool,
    pub overwrites_conform_visibility: bool,
    pub set_source_file: bool,
    pub verbose: bool,
    pub plugin: Option<String>,
}

impl Default for MixinConfig {
    fn default() -> Self {
        Self {
            name: String::new(),
            priority: 1000,
            mixin_priority: 1000,
            package: String::new(),
            mixins: Vec::new(),
            client: Vec::new(),
            server: Vec::new(),
            refmap: None,
            reference_map: None,
            required: true,
            injectors_default_require: 0,
            overwrites_require_annotations: false,
            overwrites_conform_visibility: false,
            set_source_file: false,
            verbose: false,
            plugin: None,
        }
    }
}

pub fn parse_config(name: &str, value: &Value) -> Result<MixinConfig, String> {
    let package = value
        .get("package")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let priority = value
        .get("priority")
        .and_then(Value::as_i64)
        .unwrap_or(1000)
        .clamp(i32::MIN as i64, i32::MAX as i64) as i32;
    let mixin_priority = value
        .get("mixinPriority")
        .and_then(Value::as_i64)
        .unwrap_or(1000)
        .clamp(i32::MIN as i64, i32::MAX as i64) as i32;
    let refmap = value
        .get("refmap")
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty())
        .map(|name| {
            if name.len() > 256 || name.starts_with('/') || name.contains("..") {
                Err("invalid refmap path".to_owned())
            } else {
                Ok(name.to_owned())
            }
        })
        .transpose()?;
    let plugin = value
        .get("plugin")
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty())
        .map(|name| {
            if name.len() > 512 || name.starts_with('/') || name.contains("..") {
                Err("invalid mixin plugin".to_owned())
            } else {
                Ok(name.to_owned())
            }
        })
        .transpose()?;
    let list = |key: &str| -> Result<Vec<String>, String> {
        let Some(array) = value.get(key) else {
            return Ok(Vec::new());
        };
        let array = array.as_array().ok_or("mixin list is not an array")?;
        if array.len() > 4096 {
            return Err("mixin list limit".into());
        }
        let mut out = Vec::with_capacity(array.len());
        for item in array {
            let item = item.as_str().ok_or("mixin entry is not a string")?;
            if item.len() > 512 || item.starts_with('/') || item.contains("..") {
                return Err("invalid mixin class".into());
            }
            let full = if package.is_empty() {
                item.to_owned()
            } else {
                format!("{package}.{item}")
            };
            if !valid_internal_name(&full.replace('.', "/")) {
                return Err("invalid mixin class".into());
            }
            out.push(full.replace('.', "/"));
        }
        Ok(out)
    };
    let mixins = list("mixins")?;
    let client = list("client")?;
    let server = list("server")?;
    let injectors_default_require = value
        .get("injectors")
        .and_then(|v| v.get("defaultRequire"))
        .and_then(Value::as_i64)
        .unwrap_or(0)
        .clamp(0, 4096) as i32;
    let overwrites_require_annotations = value
        .get("overwrites")
        .and_then(|v| v.get("requireAnnotations"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let overwrites_conform_visibility = value
        .get("overwrites")
        .and_then(|v| v.get("conformVisibility"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let set_source_file = value
        .get("setSourceFile")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let verbose = value
        .get("verbose")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let required = value
        .get("required")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    Ok(MixinConfig {
        name: name.to_owned(),
        priority,
        mixin_priority,
        package,
        mixins,
        client,
        server,
        refmap,
        reference_map: None,
        required,
        injectors_default_require,
        overwrites_require_annotations,
        overwrites_conform_visibility,
        set_source_file,
        verbose,
        plugin,
    })
}

fn valid_internal_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 512
        && name.split('/').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'$'))
        })
}

#[derive(Default)]
pub struct TransformReport {
    pub applied: Vec<String>,
    pub skipped: Vec<String>,
}

#[derive(Clone, Debug)]
struct MixinInfo {
    name: String,
    priority: i32,
    targets: Vec<String>,
    class: ClassFile,
    fields: Vec<MixinField>,
    methods: Vec<MixinMethod>,
    clinit: Option<Code>,
    init: Option<Code>,
    config: MixinConfig,
    pseudo: bool,
    final_: bool,
    remap: bool,
    implements: Vec<InterfaceInfo>,
}

#[derive(Clone, Debug)]
struct InterfaceInfo {
    iface: String,
    prefix: String,
    unique: bool,
}

#[derive(Clone, Debug)]
struct MixinField {
    access: u16,
    name: String,
    descriptor: String,
    shadow: Option<String>,
    shadow_aliases: Vec<String>,
    mutable: bool,
    unique: bool,
    constant_value: Option<ConstantValue>,
}

#[derive(Clone, Debug)]
enum ConstantValue {
    Int(i32),
    Float(f32),
    Long(i64),
    Double(f64),
    String(String),
}

#[derive(Clone, Debug)]
struct MixinMethod {
    access: u16,
    name: String,
    descriptor: String,
    code: Option<Code>,
    shadow: Option<String>,
    shadow_aliases: Vec<String>,
    accessor: Option<String>,
    invoker: Option<String>,
    overwrite: bool,
    overwrite_target: Option<String>,
    overwrite_aliases: Vec<String>,
    unique: bool,
    final_: bool,
    surrogate: bool,
    group: Option<GroupInfo>,
    intrinsic: Option<IntrinsicInfo>,
    definitions: Vec<DefinitionInfo>,
    expressions: Vec<ExpressionInfo>,
    parameter_generics: Vec<Option<String>>,
    injects: Vec<InjectInfo>,
    redirects: Vec<RedirectInfo>,
    modify_variables: Vec<ModifyVariableInfo>,
    modify_args: Vec<ModifyArgInfo>,
    modify_args_all: Vec<ModifyArgsInfo>,
    modify_constants: Vec<ModifyConstantInfo>,
    modify_receivers: Vec<ModifyReceiverInfo>,
    wrap_conditions: Vec<WrapWithConditionInfo>,
    modify_returns: Vec<PointInfo>,
    modify_expressions: Vec<PointInfo>,
    wrap_operations: Vec<PointInfo>,
    wrap_methods: Vec<WrapMethodInfo>,
    parameter_annotations: Vec<Vec<Annotation>>,
}

#[derive(Clone, Debug)]
struct GroupInfo {
    name: String,
    min: Option<i32>,
    max: Option<i32>,
}

#[derive(Clone, Debug)]
struct IntrinsicInfo {
    displace: bool,
}

#[derive(Clone, Debug)]
struct DefinitionInfo {
    id: String,
    methods: Vec<String>,
    fields: Vec<String>,
    types: Vec<String>,
    locals: Vec<LocalSpec>,
    remap: bool,
}

#[derive(Clone, Debug)]
struct ExpressionInfo {
    id: String,
    values: Vec<String>,
}

#[derive(Clone, Debug)]
struct InjectInfo {
    methods: Vec<String>,
    desc_targets: Vec<DescInfo>,
    ats: Vec<AtInfo>,
    slices: Vec<SliceInfo>,
    require: i32,
    expect: i32,
    allow: i32,
    order: i32,
    cancellable: bool,
    id: String,
}

#[derive(Clone, Debug)]
struct RedirectInfo {
    methods: Vec<String>,
    desc_targets: Vec<DescInfo>,
    ats: Vec<AtInfo>,
    slices: Vec<SliceInfo>,
    require: i32,
    expect: i32,
    allow: i32,
    order: i32,
}

#[derive(Clone, Debug)]
struct PointInfo {
    methods: Vec<String>,
    desc_targets: Vec<DescInfo>,
    ats: Vec<AtInfo>,
    slices: Vec<SliceInfo>,
    require: i32,
    expect: i32,
    allow: i32,
    order: i32,
}

#[derive(Clone, Debug)]
struct ModifyVariableInfo {
    methods: Vec<String>,
    desc_targets: Vec<DescInfo>,
    ats: Vec<AtInfo>,
    slices: Vec<SliceInfo>,
    ordinal: i32,
    index: i32,
    names: Vec<String>,
    args_only: bool,
    require: i32,
    expect: i32,
    allow: i32,
    order: i32,
}

#[derive(Clone, Debug)]
struct ModifyArgInfo {
    methods: Vec<String>,
    desc_targets: Vec<DescInfo>,
    ats: Vec<AtInfo>,
    slices: Vec<SliceInfo>,
    index: i32,
    require: i32,
    expect: i32,
    allow: i32,
    order: i32,
}

#[derive(Clone, Debug)]
struct ModifyArgsInfo {
    methods: Vec<String>,
    desc_targets: Vec<DescInfo>,
    ats: Vec<AtInfo>,
    slices: Vec<SliceInfo>,
    require: i32,
    expect: i32,
    allow: i32,
    order: i32,
}

#[derive(Clone, Debug)]
struct ModifyConstantInfo {
    methods: Vec<String>,
    desc_targets: Vec<DescInfo>,
    ats: Vec<AtInfo>,
    slices: Vec<SliceInfo>,
    constants: Vec<ConstantInfo>,
    require: i32,
    expect: i32,
    allow: i32,
    order: i32,
}

#[derive(Clone, Debug)]
struct ConstantInfo {
    null_value: bool,
    int_value: Option<i32>,
    float_value: Option<f32>,
    long_value: Option<i64>,
    double_value: Option<f64>,
    string_value: Option<String>,
    class_value: Option<String>,
    ordinal: i32,
    slice: Option<String>,
}

#[derive(Clone, Debug)]
struct ModifyReceiverInfo {
    methods: Vec<String>,
    desc_targets: Vec<DescInfo>,
    ats: Vec<AtInfo>,
    slices: Vec<SliceInfo>,
    require: i32,
    expect: i32,
    allow: i32,
    order: i32,
}

#[derive(Clone, Debug)]
struct WrapWithConditionInfo {
    methods: Vec<String>,
    desc_targets: Vec<DescInfo>,
    ats: Vec<AtInfo>,
    slices: Vec<SliceInfo>,
    require: i32,
    expect: i32,
    allow: i32,
    order: i32,
    v2: bool,
}

#[derive(Clone, Debug)]
struct WrapMethodInfo {
    methods: Vec<String>,
    desc_targets: Vec<DescInfo>,
    require: i32,
    expect: i32,
    allow: i32,
    order: i32,
}

#[derive(Clone, Debug)]
struct SliceInfo {
    id: String,
    from: Option<AtInfo>,
    to: Option<AtInfo>,
}

#[derive(Clone, Debug)]
struct DescInfo {
    owner: Option<String>,
    name: String,
    ret: String,
    args: Vec<String>,
    min: usize,
    max: usize,
    next: Vec<NextInfo>,
}

#[derive(Clone, Debug)]
struct NextInfo {
    name: Option<String>,
    ret: String,
    args: Vec<String>,
    min: usize,
    max: usize,
}

#[derive(Clone, Debug)]
struct AtInfo {
    value: String,
    target: Option<String>,
    desc: Option<DescInfo>,
    ordinal: i32,
    shift: Option<String>,
    by: i32,
    opcode: Option<i32>,
    slice: Option<String>,
    id: String,
    args: Vec<String>,
    unsafe_: bool,
    remap: bool,
}

fn parse_desc(annotation: &Annotation) -> Result<DescInfo, String> {
    let name = annotation
        .string("value")
        .ok_or("@Desc requires value")?
        .to_owned();
    if name.is_empty() || name.len() > 512 {
        return Err("invalid @Desc name".into());
    }
    let owner = annotation
        .class_names("owner")
        .into_iter()
        .next()
        .filter(|name| name != "java/lang/Void" && name != "void");
    let ret = annotation
        .class_names("ret")
        .into_iter()
        .next()
        .unwrap_or_else(|| "V".to_owned());
    let args = annotation.class_names("args");
    let min = annotation.int("min").unwrap_or(0).max(0) as usize;
    let max = annotation
        .int("max")
        .unwrap_or(i32::MAX)
        .max(1) as usize;
    let mut next = Vec::new();
    for item in annotation.annotations("next") {
        if item.kind != "org/spongepowered/asm/mixin/injection/Next" {
            continue;
        }
        let next_name = item
            .string("name")
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let next_ret = item
            .class_names("ret")
            .into_iter()
            .next()
            .unwrap_or_else(|| "V".to_owned());
        let next_args = item.class_names("args");
        let next_min = item.int("min").unwrap_or(0).max(0) as usize;
        let next_max = item.int("max").unwrap_or(i32::MAX).max(1) as usize;
        next.push(NextInfo {
            name: next_name,
            ret: next_ret,
            args: next_args,
            min: next_min,
            max: next_max,
        });
    }
    if next.len() > 32 {
        return Err("@Desc next limit".into());
    }
    Ok(DescInfo {
        owner,
        name,
        ret,
        args,
        min,
        max,
        next,
    })
}

fn parse_at(annotation: &Annotation) -> Result<AtInfo, String> {
    let desc = annotation
        .annotations("desc")
        .into_iter()
        .find(|a| a.kind == "org/spongepowered/asm/mixin/injection/Desc")
        .map(parse_desc)
        .transpose()?;
    let target = annotation
        .string("target")
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    if target.is_some() && desc.is_some() {
        return Err("@At cannot have both target and desc".into());
    }
    Ok(AtInfo {
        value: annotation.string("value").unwrap_or("HEAD").to_owned(),
        target,
        desc,
        ordinal: annotation.int("ordinal").unwrap_or(-1),
        shift: annotation.enum_name("shift").map(str::to_owned),
        by: annotation.int("by").unwrap_or(0),
        opcode: annotation.int("opcode"),
        slice: annotation
            .string("slice")
            .filter(|s| !s.is_empty())
            .map(str::to_owned),
        id: annotation.string("id").unwrap_or("").to_owned(),
        args: annotation.strings("args").into_iter().map(str::to_owned).collect(),
        unsafe_: annotation.bool("unsafe").unwrap_or(false),
        remap: annotation.bool("remap").unwrap_or(true),
    })
}

fn parse_slices(annotation: &Annotation) -> Result<Vec<SliceInfo>, String> {
    let mut out = Vec::new();
    for slice in annotation.annotations("slice") {
        if slice.kind != "org/spongepowered/asm/mixin/injection/Slice" {
            return Err("unsupported slice annotation".into());
        }
        let id = slice.string("id").unwrap_or("").to_owned();
        if id.len() > 128 {
            return Err("slice id too long".into());
        }
        let from = slice
            .annotations("from")
            .into_iter()
            .find(|a| a.kind == AT)
            .map(parse_at)
            .transpose()?;
        let to = slice
            .annotations("to")
            .into_iter()
            .find(|a| a.kind == AT)
            .map(parse_at)
            .transpose()?;
        if out.iter().any(|existing: &SliceInfo| existing.id == id) {
            return Err("duplicate slice id".into());
        }
        out.push(SliceInfo { id, from, to });
    }
    if out.len() > 32 {
        return Err("slice limit".into());
    }
    Ok(out)
}

fn parse_constant_info(annotation: &Annotation) -> ConstantInfo {
    ConstantInfo {
        null_value: annotation.bool("nullValue").unwrap_or(false),
        int_value: annotation.int("intValue"),
        float_value: match annotation.get("floatValue") {
            Some(AnnotationValue::Float(v)) => Some(*v),
            Some(AnnotationValue::Int(v)) => Some(*v as f32),
            _ => None,
        },
        long_value: match annotation.get("longValue") {
            Some(AnnotationValue::Long(v)) => Some(*v),
            Some(AnnotationValue::Int(v)) => Some(*v as i64),
            _ => None,
        },
        double_value: match annotation.get("doubleValue") {
            Some(AnnotationValue::Double(v)) => Some(*v),
            Some(AnnotationValue::Float(v)) => Some(*v as f64),
            Some(AnnotationValue::Int(v)) => Some(*v as f64),
            _ => None,
        },
        string_value: annotation.string("stringValue").map(str::to_owned),
        class_value: annotation.class_names("classValue").into_iter().next(),
        ordinal: annotation.int("ordinal").unwrap_or(-1),
        slice: annotation
            .string("slice")
            .filter(|s| !s.is_empty())
            .map(str::to_owned),
    }
}

fn constant_info_to_at(info: &ConstantInfo) -> AtInfo {
    let mut args = Vec::new();
    if info.null_value {
        args.push("nullValue=true".to_owned());
    }
    if let Some(value) = info.int_value {
        args.push(format!("intValue={value}"));
    }
    if let Some(value) = info.float_value {
        args.push(format!("floatValue={value}"));
    }
    if let Some(value) = info.long_value {
        args.push(format!("longValue={value}"));
    }
    if let Some(value) = info.double_value {
        args.push(format!("doubleValue={value}"));
    }
    if let Some(value) = &info.string_value {
        args.push(format!("stringValue={value}"));
    }
    if let Some(value) = &info.class_value {
        args.push(format!("classValue={value}"));
    }
    AtInfo {
        value: "CONSTANT".into(),
        target: None,
        desc: None,
        ordinal: info.ordinal,
        shift: None,
        by: 0,
        opcode: None,
        slice: info.slice.clone(),
        id: String::new(),
        args,
        unsafe_: false,
        remap: true,
    }
}

fn unsupported_annotation(kind: &str) -> bool {
    matches!(
        kind,
        "com/llamalad7/mixinextras/injector/ModifyArgs"
            | "com/llamalad7/mixinextras/injector/ModifyConstant"
            | "com/llamalad7/mixinextras/sugar/Definition"
            | "com/llamalad7/mixinextras/sugar/Expression"
            | "com/llamalad7/mixinextras/sugar/Group"
    )
}

fn reject_unsupported_selector(_annotation: &Annotation) -> Result<(), String> {
    Ok(())
}

fn parse_desc_targets(annotation: &Annotation) -> Result<Vec<DescInfo>, String> {
    let mut out = Vec::new();
    for desc in annotation.annotations("target") {
        if desc.kind == DESC {
            out.push(parse_desc(desc)?);
        }
    }
    if out.len() > 64 {
        return Err("desc target limit".into());
    }
    Ok(out)
}

fn parse_point_info(
    annotation: &Annotation,
    require_at: bool,
    default_at: Option<&str>,
) -> Result<PointInfo, String> {
    let slices = parse_slices(annotation)?;
    let methods = annotation.strings("method");
    let desc_targets = parse_desc_targets(annotation)?;
    if methods.is_empty() && desc_targets.is_empty() {
        return Err("injector without method".into());
    }
    let mut ats: Vec<AtInfo> = annotation
        .annotations("at")
        .into_iter()
        .filter(|a| a.kind == AT)
        .map(parse_at)
        .collect::<Result<Vec<_>, _>>()?;
    if ats.is_empty() {
        if let Some(value) = default_at {
            ats.push(AtInfo {
                value: value.to_owned(),
                target: None,
                desc: None,
                ordinal: -1,
                shift: None,
                by: 0,
                opcode: None,
                slice: None,
                id: String::new(),
                args: Vec::new(),
                unsafe_: false,
                remap: true,
            });
        } else if require_at {
            return Err("injector without at".into());
        }
    }
    Ok(PointInfo {
        methods: methods.into_iter().map(str::to_owned).collect(),
        desc_targets,
        ats,
        slices,
        require: annotation.int("require").unwrap_or(-1),
        expect: annotation.int("expect").unwrap_or(1),
        allow: annotation.int("allow").unwrap_or(-1),
        order: annotation.int("order").unwrap_or(1000),
    })
}

fn parse_constant_value(class: &ClassFile, field: &Field) -> Result<Option<ConstantValue>, String> {
    for attribute in &field.attributes {
        if attribute.name != "ConstantValue" {
            continue;
        }
        if attribute.data.len() != 2 {
            return Err("invalid ConstantValue attribute".into());
        }
        let index = u16::from_be_bytes([attribute.data[0], attribute.data[1]]) as usize;
        return Ok(Some(match class.constants.get(index) {
            Some(CpEntry::Integer(value)) => ConstantValue::Int(*value),
            Some(CpEntry::Float(value)) => ConstantValue::Float(*value),
            Some(CpEntry::Long(value)) => ConstantValue::Long(*value),
            Some(CpEntry::Double(value)) => ConstantValue::Double(*value),
            Some(CpEntry::String(utf8)) => ConstantValue::String(class.utf8(*utf8 as usize)?),
            _ => return Err("invalid ConstantValue constant".into()),
        }));
    }
    Ok(None)
}

fn remap_selector(
    config: &MixinConfig,
    mixin: &str,
    selector: &str,
    remap: bool,
) -> String {
    if !remap {
        return selector.to_owned();
    }
    config
        .reference_map
        .as_ref()
        .map(|map| map.remap(mixin, selector))
        .unwrap_or_else(|| selector.to_owned())
}

fn remap_class_name(
    config: &MixinConfig,
    mixin: &str,
    class_name: &str,
    remap: bool,
) -> String {
    if !remap {
        return class_name.to_owned();
    }
    config
        .reference_map
        .as_ref()
        .map(|map| map.remap_class(mixin, class_name))
        .unwrap_or_else(|| class_name.to_owned())
}

fn remap_member_name(
    config: &MixinConfig,
    mixin: &str,
    member: &str,
    remap: bool,
) -> String {
    if !remap {
        return member.to_owned();
    }
    config
        .reference_map
        .as_ref()
        .map(|map| map.remap_member(mixin, member))
        .unwrap_or_else(|| member.to_owned())
}

fn remap_desc(config: &MixinConfig, mixin: &str, desc: &mut DescInfo, remap: bool) {
    if !remap {
        return;
    }
    if let Some(owner) = &mut desc.owner {
        *owner = remap_class_name(config, mixin, owner, true);
    }
    desc.ret = remap_class_name(config, mixin, &desc.ret, true);
    for arg in &mut desc.args {
        *arg = remap_class_name(config, mixin, arg, true);
    }
    for next in &mut desc.next {
        next.ret = remap_class_name(config, mixin, &next.ret, true);
        for arg in &mut next.args {
            *arg = remap_class_name(config, mixin, arg, true);
        }
    }
}

fn remap_at(
    config: &MixinConfig,
    mixin: &str,
    at: &mut AtInfo,
    annotation_remap: bool,
) -> Result<(), String> {
    let remap = annotation_remap && at.remap;
    if remap {
        if let Some(target) = &mut at.target {
            *target = remap_selector(config, mixin, target, true);
        }
        if let Some(desc) = &mut at.desc {
            remap_desc(config, mixin, desc, true);
        }
    }
    Ok(())
}

fn remap_slices(
    config: &MixinConfig,
    mixin: &str,
    slices: &mut [SliceInfo],
    annotation_remap: bool,
) -> Result<(), String> {
    for slice in slices {
        if let Some(from) = &mut slice.from {
            remap_at(config, mixin, from, annotation_remap)?;
        }
        if let Some(to) = &mut slice.to {
            remap_at(config, mixin, to, annotation_remap)?;
        }
    }
    Ok(())
}

fn remap_point_info(
    config: &MixinConfig,
    mixin: &str,
    info: &mut PointInfo,
    annotation_remap: bool,
) -> Result<(), String> {
    if annotation_remap {
        for method in &mut info.methods {
            *method = remap_selector(config, mixin, method, true);
        }
        for desc in &mut info.desc_targets {
            remap_desc(config, mixin, desc, true);
        }
        for at in &mut info.ats {
            remap_at(config, mixin, at, true)?;
        }
        remap_slices(config, mixin, &mut info.slices, true)?;
    }
    Ok(())
}


struct SignatureParser<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> SignatureParser<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            bytes: text.as_bytes(),
            at: 0,
        }
    }
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }
    fn take(&mut self) -> Result<u8, String> {
        let value = self.peek().ok_or("truncated signature")?;
        self.at += 1;
        Ok(value)
    }
    fn expect(&mut self, expected: u8) -> Result<(), String> {
        if self.take()? != expected {
            return Err("invalid signature".into());
        }
        Ok(())
    }
    fn parse_type(&mut self) -> Result<(String, Vec<String>), String> {
        let tag = self.take()?;
        match tag {
            b'B' | b'C' | b'D' | b'F' | b'I' | b'J' | b'S' | b'Z' | b'V' => {
                Ok(((tag as char).to_string(), Vec::new()))
            }
            b'[' => {
                let (inner, _) = self.parse_type()?;
                Ok((format!("[{inner}"), Vec::new()))
            }
            b'T' => {
                while self.take()? != b';' {}
                Ok(("Ljava/lang/Object;".into(), Vec::new()))
            }
            b'L' => {
                let mut name = String::new();
                let mut args = Vec::new();
                loop {
                    let c = self.take()?;
                    match c {
                        b'<' => {
                            while self.peek() != Some(b'>') {
                                if matches!(self.peek(), Some(b'*')) {
                                    self.at += 1;
                                    args.push("Ljava/lang/Object;".into());
                                    continue;
                                }
                                if matches!(self.peek(), Some(b'+' | b'-')) {
                                    self.at += 1;
                                }
                                let (arg, _) = self.parse_type()?;
                                args.push(arg);
                            }
                            self.expect(b'>')?;
                        }
                        b';' => break,
                        b'.' => name.push('$'),
                        other => name.push(other as char),
                    }
                }
                Ok((format!("L{name};"), args))
            }
            _ => Err("invalid signature type".into()),
        }
    }
    fn skip_type_parameters(&mut self) -> Result<(), String> {
        if self.peek() != Some(b'<') {
            return Ok(());
        }
        let mut depth = 0usize;
        loop {
            match self.take()? {
                b'<' => depth += 1,
                b'>' => {
                    depth -= 1;
                    if depth == 0 {
                        return Ok(());
                    }
                }
                _ => {}
            }
        }
    }
    fn parse_method_params(&mut self) -> Result<Vec<Option<String>>, String> {
        self.skip_type_parameters()?;
        self.expect(b'(')?;
        let mut out = Vec::new();
        while self.peek() != Some(b')') {
            let (desc, args) = self.parse_type()?;
            if desc == format!("L{LOCAL_REF};") && args.len() == 1 {
                out.push(Some(args[0].clone()));
            } else {
                out.push(None);
            }
        }
        self.expect(b')')?;
        Ok(out)
    }
}

fn method_signature_attribute(class: &ClassFile, method: &Method) -> Option<String> {
    for attribute in &method.attributes {
        if attribute.name != "Signature" || attribute.data.len() != 2 {
            continue;
        }
        let index = u16::from_be_bytes([attribute.data[0], attribute.data[1]]) as usize;
        if let Ok(text) = class.utf8(index) {
            return Some(text);
        }
    }
    None
}

fn method_parameter_generics(class: &ClassFile, method: &Method) -> Vec<Option<String>> {
    let Some(signature) = method_signature_attribute(class, method) else {
        return Vec::new();
    };
    let mut parser = SignatureParser::new(&signature);
    parser.parse_method_params().unwrap_or_default()
}

fn ref_type_inner_descriptor(
    ref_type: &str,
    generic: Option<&str>,
) -> Result<(String, bool), String> {
    let internal = ref_type
        .strip_prefix('L')
        .and_then(|s| s.strip_suffix(';'))
        .unwrap_or(ref_type);
    if !internal.starts_with(LOCAL_REF_PREFIX) {
        return Err(format!("unsupported local reference type {internal}"));
    }
    let simple = internal.rsplit('/').next().unwrap_or(internal);
    let primitive = match simple {
        "LocalBooleanRef" => Some("Z"),
        "LocalByteRef" => Some("B"),
        "LocalCharRef" => Some("C"),
        "LocalShortRef" => Some("S"),
        "LocalIntRef" => Some("I"),
        "LocalLongRef" => Some("J"),
        "LocalFloatRef" => Some("F"),
        "LocalDoubleRef" => Some("D"),
        _ => None,
    };
    if let Some(desc) = primitive {
        return Ok((desc.to_owned(), false));
    }
    if simple == "LocalRef" {
        let generic = generic.ok_or("LocalRef must have a concrete type argument")?;
        if !(generic.starts_with('L') || generic.starts_with('[')) {
            return Err("LocalRef type argument must be a reference type".into());
        }
        return Ok((generic.to_owned(), true));
    }
    Err(format!("unsupported local reference type {internal}"))
}

fn is_local_ref_type(ty: &str) -> bool {
    ty.strip_prefix('L')
        .and_then(|s| s.strip_suffix(';'))
        .is_some_and(|name| name.starts_with(LOCAL_REF_PREFIX))
}

fn local_ref_get_descriptor(ref_type: &str, inner: &str) -> String {
    let internal = ref_type
        .strip_prefix('L')
        .and_then(|s| s.strip_suffix(';'))
        .unwrap_or(ref_type);
    if internal == LOCAL_REF {
        "()Ljava/lang/Object;".into()
    } else {
        format!("(){inner}")
    }
}

fn emit_default_value(asm: &mut Asm, desc: &str) -> Result<(), String> {
    match desc.as_bytes().first() {
        Some(b'I' | b'B' | b'S' | b'C' | b'Z') => asm.emit(Insn::Op(0x03)),
        Some(b'J') => asm.emit(Insn::Op(0x09)),
        Some(b'F') => asm.emit(Insn::Op(0x0b)),
        Some(b'D') => asm.emit(Insn::Op(0x0e)),
        Some(b'L' | b'[') => asm.emit(Insn::Op(0x01)),
        _ => return Err("unsupported default value type".into()),
    }
    Ok(())
}


fn parse_group(annotation: &Annotation) -> Result<GroupInfo, String> {
    let name = annotation.string("name").unwrap_or("").to_owned();
    if name.len() > 256 {
        return Err("group name too long".into());
    }
    let min = annotation.int("min").filter(|value| *value != -1);
    let max = annotation.int("max").filter(|value| *value != -1);
    if min.is_some_and(|value| value < 1) {
        return Err("group min must be positive".into());
    }
    if max.is_some_and(|value| value < 1) {
        return Err("group max must be positive".into());
    }
    Ok(GroupInfo { name, min, max })
}

fn parse_intrinsic(annotation: &Annotation) -> IntrinsicInfo {
    IntrinsicInfo {
        displace: annotation.bool("displace").unwrap_or(false),
    }
}

fn parse_definition(
    annotation: &Annotation,
    config: &MixinConfig,
    mixin: &str,
    mixin_remap: bool,
) -> Result<DefinitionInfo, String> {
    let id = annotation
        .string("id")
        .filter(|value| !value.is_empty())
        .ok_or("@Definition requires id")?
        .to_owned();
    if id.len() > 256 {
        return Err("definition id too long".into());
    }
    let remap = annotation.bool("remap").unwrap_or(true) && mixin_remap;
    let methods: Vec<String> = annotation
        .strings("method")
        .into_iter()
        .map(|value| remap_selector(config, mixin, value, remap))
        .collect();
    let fields: Vec<String> = annotation
        .strings("field")
        .into_iter()
        .map(|value| remap_selector(config, mixin, value, remap))
        .collect();
    let types: Vec<String> = annotation
        .class_names("type")
        .into_iter()
        .map(|value| remap_class_name(config, mixin, &value, remap))
        .collect();
    let mut locals = Vec::new();
    for local in annotation.annotations("local") {
        let local_type = local
            .class_names("type")
            .into_iter()
            .next()
            .ok_or("@Definition local requires type")?;
        let local_type = remap_class_name(config, mixin, &local_type, remap);
        let mut spec = parse_local_spec(local);
        spec.local_type = Some(local_type_descriptor(&local_type));
        locals.push(spec);
    }
    if methods.len() > 64 || fields.len() > 64 || types.len() > 64 || locals.len() > 64 {
        return Err("definition limit".into());
    }
    Ok(DefinitionInfo {
        id,
        methods,
        fields,
        types,
        locals,
        remap,
    })
}

fn parse_definitions(
    annotations: &[Annotation],
    config: &MixinConfig,
    mixin: &str,
    mixin_remap: bool,
) -> Result<Vec<DefinitionInfo>, String> {
    let mut out = Vec::new();
    for annotation in annotations {
        if annotation.kind == DEFINITION {
            out.push(parse_definition(annotation, config, mixin, mixin_remap)?);
        } else if annotation.kind == DEFINITIONS {
            for item in annotation.annotations("value") {
                if item.kind == DEFINITION {
                    out.push(parse_definition(item, config, mixin, mixin_remap)?);
                }
            }
        }
    }
    if out.len() > 64 {
        return Err("definition limit".into());
    }
    Ok(out)
}

fn parse_expression(annotation: &Annotation) -> Result<ExpressionInfo, String> {
    let id = annotation.string("id").unwrap_or("").to_owned();
    if id.len() > 256 {
        return Err("expression id too long".into());
    }
    let values: Vec<String> = annotation
        .strings("value")
        .into_iter()
        .map(str::to_owned)
        .collect();
    if values.is_empty() || values.len() > 16 {
        return Err("expression value count".into());
    }
    for value in &values {
        if value.is_empty() || value.len() > 4096 {
            return Err("invalid expression".into());
        }
    }
    Ok(ExpressionInfo { id, values })
}

fn parse_expressions(annotations: &[Annotation]) -> Result<Vec<ExpressionInfo>, String> {
    let mut out = Vec::new();
    for annotation in annotations {
        if annotation.kind == EXPRESSION {
            out.push(parse_expression(annotation)?);
        } else if annotation.kind == EXPRESSIONS {
            for item in annotation.annotations("value") {
                if item.kind == EXPRESSION {
                    out.push(parse_expression(item)?);
                }
            }
        }
    }
    if out.len() > 32 {
        return Err("expression limit".into());
    }
    Ok(out)
}

fn parse_mixin_info(
    name: String,
    config: &MixinConfig,
    class: ClassFile,
) -> Result<MixinInfo, String> {
    let class_annotations = class.parse_annotations(&class.attributes)?;
    let mixin = class_annotations
        .iter()
        .find(|a| a.kind == MIXIN)
        .ok_or("missing @Mixin annotation")?;
    let mixin_remap = mixin.bool("remap").unwrap_or(true);
    let priority = mixin.int("priority").unwrap_or(config.mixin_priority);
    let mut targets = Vec::new();
    for target in mixin.class_names("value") {
        targets.push(remap_class_name(config, &name, &target, mixin_remap));
    }
    for target in mixin.strings("targets") {
        let target = target.replace('.', "/");
        targets.push(remap_class_name(config, &name, &target, mixin_remap));
    }
    targets.sort();
    targets.dedup();
    if targets.is_empty() {
        return Err("mixin has no target".into());
    }
    if targets.len() > 64 {
        return Err("mixin target limit".into());
    }
    let pseudo = class_annotations.iter().any(|a| a.kind == PSEUDO);
    let final_ = class_annotations.iter().any(|a| a.kind == FINAL);
    let mut implements = Vec::new();
    for annotation in class_annotations.iter().filter(|a| a.kind == IMPLEMENTS) {
        for iface in annotation.annotations("value") {
            if iface.kind != INTERFACE {
                continue;
            }
            let Some(iface_name) = iface.class_names("iface").into_iter().next() else {
                continue;
            };
            let remap = !matches!(iface.enum_name("remap"), Some("NONE"));
            let iface_name = remap_class_name(config, &name, &iface_name, remap && mixin_remap);
            let prefix = iface.string("prefix").unwrap_or("").to_owned();
            if prefix.len() > 128 || prefix.len() < 2 || !prefix.ends_with('$') {
                return Err("invalid interface prefix".into());
            }
            implements.push(InterfaceInfo {
                iface: iface_name,
                prefix,
                unique: iface.bool("unique").unwrap_or(false),
            });
        }
    }
    for iface in class_annotations.iter().filter(|a| a.kind == INTERFACE) {
        let Some(iface_name) = iface.class_names("iface").into_iter().next() else {
            continue;
        };
        let remap = !matches!(iface.enum_name("remap"), Some("NONE"));
        let iface_name = remap_class_name(config, &name, &iface_name, remap && mixin_remap);
        let prefix = iface.string("prefix").unwrap_or("").to_owned();
        if prefix.len() > 128 || prefix.len() < 2 || !prefix.ends_with('$') {
            return Err("invalid interface prefix".into());
        }
        implements.push(InterfaceInfo {
            iface: iface_name,
            prefix,
            unique: iface.bool("unique").unwrap_or(false),
        });
    }
    let mut fields = Vec::new();
    for field in &class.fields {
        let annotations = class.parse_annotations(&field.attributes)?;
        let shadow_ann = annotations.iter().find(|a| a.kind == SHADOW);
        let (shadow, shadow_aliases) = if let Some(annotation) = shadow_ann {
            let prefix = annotation.string("prefix").unwrap_or("shadow$");
            let stripped = if !prefix.is_empty() && field.name.starts_with(prefix) {
                &field.name[prefix.len()..]
            } else {
                &field.name
            };
            let base = annotation
                .string("value")
                .filter(|s| !s.is_empty())
                .unwrap_or(stripped);
            let remap = annotation.bool("remap").unwrap_or(mixin_remap);
            let shadow = remap_member_name(config, &name, base, remap);
            let aliases = annotation
                .strings("aliases")
                .into_iter()
                .map(|alias| remap_member_name(config, &name, alias, remap))
                .collect();
            (Some(shadow), aliases)
        } else {
            (None, Vec::new())
        };
        fields.push(MixinField {
            access: field.access,
            name: field.name.clone(),
            descriptor: field.descriptor.clone(),
            shadow,
            shadow_aliases,
            mutable: annotations.iter().any(|a| a.kind == MUTABLE),
            unique: annotations.iter().any(|a| a.kind == UNIQUE),
            constant_value: parse_constant_value(&class, field)?,
        });
    }
    let mut methods = Vec::new();
    let mut clinit = None;
    let mut init: Option<Code> = None;
    for method in &class.methods {
        let annotations = class.parse_annotations(&method.attributes)?;
        let shadow_ann = annotations.iter().find(|a| a.kind == SHADOW);
        let (shadow, shadow_aliases) = if let Some(annotation) = shadow_ann {
            let prefix = annotation.string("prefix").unwrap_or("shadow$");
            let stripped = if !prefix.is_empty() && method.name.starts_with(prefix) {
                &method.name[prefix.len()..]
            } else {
                &method.name
            };
            let base = annotation
                .string("value")
                .filter(|s| !s.is_empty())
                .unwrap_or(stripped);
            let remap = annotation.bool("remap").unwrap_or(mixin_remap);
            let shadow = remap_member_name(config, &name, base, remap);
            let aliases = annotation
                .strings("aliases")
                .into_iter()
                .map(|alias| remap_member_name(config, &name, alias, remap))
                .collect();
            (Some(shadow), aliases)
        } else {
            (None, Vec::new())
        };
        let accessor = annotations
            .iter()
            .find(|a| a.kind == ACCESSOR)
            .map(|a| {
                let value = a.string("value").unwrap_or("");
                let remap = a.bool("remap").unwrap_or(mixin_remap);
                if value.is_empty() {
                    String::new()
                } else {
                    remap_member_name(config, &name, value, remap)
                }
            });
        let invoker = annotations
            .iter()
            .find(|a| a.kind == INVOKER)
            .map(|a| {
                let value = a.string("value").unwrap_or("");
                let remap = a.bool("remap").unwrap_or(mixin_remap);
                if value.is_empty() {
                    String::new()
                } else {
                    remap_member_name(config, &name, value, remap)
                }
            });
        let overwrite_ann = annotations.iter().find(|a| a.kind == OVERWRITE);
        let overwrite = overwrite_ann.is_some();
        let overwrite_target = overwrite_ann.map(|a| {
            let remap = a.bool("remap").unwrap_or(mixin_remap);
            remap_member_name(config, &name, &method.name, remap)
        });
        let overwrite_aliases = overwrite_ann
            .map(|a| {
                let remap = a.bool("remap").unwrap_or(mixin_remap);
                a.strings("aliases")
                    .into_iter()
                    .map(|alias| remap_member_name(config, &name, alias, remap))
                    .collect()
            })
            .unwrap_or_default();
        let unique = annotations.iter().any(|a| a.kind == UNIQUE);
        let final_ = annotations.iter().any(|a| a.kind == FINAL);
        let surrogate = annotations.iter().any(|a| a.kind == SURROGATE);
        let group = annotations
            .iter()
            .find(|a| a.kind == GROUP)
            .map(parse_group)
            .transpose()?;
        let intrinsic = annotations
            .iter()
            .find(|a| a.kind == INTRINSIC)
            .map(parse_intrinsic);
        let definitions = parse_definitions(&annotations, config, &name, mixin_remap)?;
        let expressions = parse_expressions(&annotations)?;
        let parameter_generics = method_parameter_generics(&class, method);
        for annotation in &annotations {
            if unsupported_annotation(&annotation.kind) {
                return Err(format!("unsupported mixin annotation {}", annotation.kind));
            }
        }
        let mut injects = Vec::new();
        for annotation in annotations.iter().filter(|a| a.kind == INJECT) {
            let remap = annotation.bool("remap").unwrap_or(mixin_remap);
            let mut slices = parse_slices(annotation)?;
            let methods: Vec<String> = annotation
                .strings("method")
                .into_iter()
                .map(|m| remap_selector(config, &name, m, remap))
                .collect();
            let mut desc_targets = parse_desc_targets(annotation)?;
            for desc in &mut desc_targets {
                remap_desc(config, &name, desc, remap);
            }
            if methods.is_empty() && desc_targets.is_empty() {
                return Err("inject without method".into());
            }
            let mut ats: Vec<AtInfo> = annotation
                .annotations("at")
                .into_iter()
                .filter(|a| a.kind == AT)
                .map(parse_at)
                .collect::<Result<Vec<_>, _>>()?;
            if ats.is_empty() {
                ats.push(AtInfo {
                    value: "HEAD".into(),
                    target: None,
                    desc: None,
                    ordinal: -1,
                    shift: None,
                    by: 0,
                    opcode: None,
                    slice: None,
                    id: String::new(),
                    args: Vec::new(),
                    unsafe_: false,
                    remap: true,
                });
            }
            for at in &mut ats {
                remap_at(config, &name, at, remap)?;
            }
            remap_slices(config, &name, &mut slices, remap)?;
            injects.push(InjectInfo {
                methods,
                desc_targets,
                ats,
                slices,
                require: annotation.int("require").unwrap_or(-1),
                expect: annotation.int("expect").unwrap_or(1),
                allow: annotation.int("allow").unwrap_or(-1),
                order: annotation.int("order").unwrap_or(1000),
                cancellable: annotation.bool("cancellable").unwrap_or(false),
                id: annotation.string("id").unwrap_or("").to_owned(),
            });
        }
        let mut redirects = Vec::new();
        for annotation in annotations.iter().filter(|a| a.kind == REDIRECT) {
            let remap = annotation.bool("remap").unwrap_or(mixin_remap);
            let mut slices = parse_slices(annotation)?;
            let methods: Vec<String> = annotation
                .strings("method")
                .into_iter()
                .map(|m| remap_selector(config, &name, m, remap))
                .collect();
            let mut desc_targets = parse_desc_targets(annotation)?;
            for desc in &mut desc_targets {
                remap_desc(config, &name, desc, remap);
            }
            if methods.is_empty() && desc_targets.is_empty() {
                return Err("redirect without method".into());
            }
            let mut ats: Vec<AtInfo> = annotation
                .annotations("at")
                .into_iter()
                .filter(|a| a.kind == AT)
                .map(parse_at)
                .collect::<Result<Vec<_>, _>>()?;
            if ats.is_empty() {
                return Err("redirect without at".into());
            }
            for at in &mut ats {
                remap_at(config, &name, at, remap)?;
            }
            remap_slices(config, &name, &mut slices, remap)?;
            redirects.push(RedirectInfo {
                methods,
                desc_targets,
                ats,
                slices,
                require: annotation.int("require").unwrap_or(-1),
                expect: annotation.int("expect").unwrap_or(1),
                allow: annotation.int("allow").unwrap_or(-1),
                order: annotation.int("order").unwrap_or(10000),
            });
        }
        let mut modify_variables = Vec::new();
        for annotation in annotations.iter().filter(|a| a.kind == MODIFY_VARIABLE) {
            let remap = annotation.bool("remap").unwrap_or(mixin_remap);
            let mut slices = parse_slices(annotation)?;
            let methods: Vec<String> = annotation
                .strings("method")
                .into_iter()
                .map(|m| remap_selector(config, &name, m, remap))
                .collect();
            let mut desc_targets = parse_desc_targets(annotation)?;
            for desc in &mut desc_targets {
                remap_desc(config, &name, desc, remap);
            }
            if methods.is_empty() && desc_targets.is_empty() {
                return Err("modify variable without method".into());
            }
            let mut ats: Vec<AtInfo> = annotation
                .annotations("at")
                .into_iter()
                .filter(|a| a.kind == AT)
                .map(parse_at)
                .collect::<Result<Vec<_>, _>>()?;
            if ats.is_empty() {
                return Err("modify variable without at".into());
            }
            for at in &mut ats {
                remap_at(config, &name, at, remap)?;
            }
            remap_slices(config, &name, &mut slices, remap)?;
            modify_variables.push(ModifyVariableInfo {
                methods,
                desc_targets,
                ats,
                slices,
                ordinal: annotation.int("ordinal").unwrap_or(-1),
                index: annotation.int("index").unwrap_or(-1),
                names: annotation.strings("name").into_iter().map(str::to_owned).collect(),
                args_only: annotation.bool("argsOnly").unwrap_or(false),
                require: annotation.int("require").unwrap_or(-1),
                expect: annotation.int("expect").unwrap_or(1),
                allow: annotation.int("allow").unwrap_or(-1),
                order: annotation.int("order").unwrap_or(1000),
            });
        }
        let mut modify_args = Vec::new();
        for annotation in annotations.iter().filter(|a| a.kind == MODIFY_ARG) {
            let remap = annotation.bool("remap").unwrap_or(mixin_remap);
            let mut slices = parse_slices(annotation)?;
            let methods: Vec<String> = annotation
                .strings("method")
                .into_iter()
                .map(|m| remap_selector(config, &name, m, remap))
                .collect();
            let mut desc_targets = parse_desc_targets(annotation)?;
            for desc in &mut desc_targets {
                remap_desc(config, &name, desc, remap);
            }
            if methods.is_empty() && desc_targets.is_empty() {
                return Err("modify arg without method".into());
            }
            let mut ats: Vec<AtInfo> = annotation
                .annotations("at")
                .into_iter()
                .filter(|a| a.kind == AT)
                .map(parse_at)
                .collect::<Result<Vec<_>, _>>()?;
            if ats.is_empty() {
                return Err("modify arg without at".into());
            }
            for at in &mut ats {
                remap_at(config, &name, at, remap)?;
            }
            remap_slices(config, &name, &mut slices, remap)?;
            modify_args.push(ModifyArgInfo {
                methods,
                desc_targets,
                ats,
                slices,
                index: annotation.int("index").unwrap_or(-1),
                require: annotation.int("require").unwrap_or(-1),
                expect: annotation.int("expect").unwrap_or(1),
                allow: annotation.int("allow").unwrap_or(-1),
                order: annotation.int("order").unwrap_or(1000),
            });
        }
        let mut modify_args_all = Vec::new();
        for annotation in annotations.iter().filter(|a| a.kind == MODIFY_ARGS) {
            let remap = annotation.bool("remap").unwrap_or(mixin_remap);
            let mut slices = parse_slices(annotation)?;
            let methods: Vec<String> = annotation
                .strings("method")
                .into_iter()
                .map(|m| remap_selector(config, &name, m, remap))
                .collect();
            let mut desc_targets = parse_desc_targets(annotation)?;
            for desc in &mut desc_targets {
                remap_desc(config, &name, desc, remap);
            }
            if methods.is_empty() && desc_targets.is_empty() {
                return Err("modify args without method".into());
            }
            let mut ats: Vec<AtInfo> = annotation
                .annotations("at")
                .into_iter()
                .filter(|a| a.kind == AT)
                .map(parse_at)
                .collect::<Result<Vec<_>, _>>()?;
            if ats.is_empty() {
                return Err("modify args without at".into());
            }
            for at in &mut ats {
                remap_at(config, &name, at, remap)?;
            }
            remap_slices(config, &name, &mut slices, remap)?;
            modify_args_all.push(ModifyArgsInfo {
                methods,
                desc_targets,
                ats,
                slices,
                require: annotation.int("require").unwrap_or(-1),
                expect: annotation.int("expect").unwrap_or(1),
                allow: annotation.int("allow").unwrap_or(-1),
                order: annotation.int("order").unwrap_or(1000),
            });
        }
        let mut modify_constants = Vec::new();
        for annotation in annotations.iter().filter(|a| a.kind == MODIFY_CONSTANT) {
            let remap = annotation.bool("remap").unwrap_or(mixin_remap);
            let mut slices = parse_slices(annotation)?;
            let methods: Vec<String> = annotation
                .strings("method")
                .into_iter()
                .map(|m| remap_selector(config, &name, m, remap))
                .collect();
            let mut desc_targets = parse_desc_targets(annotation)?;
            for desc in &mut desc_targets {
                remap_desc(config, &name, desc, remap);
            }
            if methods.is_empty() && desc_targets.is_empty() {
                return Err("modify constant without method".into());
            }
            remap_slices(config, &name, &mut slices, remap)?;
            let constants = annotation
                .annotations("constant")
                .into_iter()
                .filter(|a| a.kind == CONSTANT)
                .map(parse_constant_info)
                .collect();
            modify_constants.push(ModifyConstantInfo {
                methods,
                desc_targets,
                ats: Vec::new(),
                slices,
                constants,
                require: annotation.int("require").unwrap_or(-1),
                expect: annotation.int("expect").unwrap_or(1),
                allow: annotation.int("allow").unwrap_or(-1),
                order: annotation.int("order").unwrap_or(10000),
            });
        }
        let mut modify_receivers = Vec::new();
        for annotation in annotations.iter().filter(|a| a.kind == MODIFY_RECEIVER) {
            let remap = annotation.bool("remap").unwrap_or(mixin_remap);
            let mut slices = parse_slices(annotation)?;
            let methods: Vec<String> = annotation
                .strings("method")
                .into_iter()
                .map(|m| remap_selector(config, &name, m, remap))
                .collect();
            let mut desc_targets = parse_desc_targets(annotation)?;
            for desc in &mut desc_targets {
                remap_desc(config, &name, desc, remap);
            }
            if methods.is_empty() && desc_targets.is_empty() {
                return Err("modify receiver without method".into());
            }
            let mut ats: Vec<AtInfo> = annotation
                .annotations("at")
                .into_iter()
                .filter(|a| a.kind == AT)
                .map(parse_at)
                .collect::<Result<Vec<_>, _>>()?;
            if ats.is_empty() {
                return Err("modify receiver without at".into());
            }
            for at in &mut ats {
                remap_at(config, &name, at, remap)?;
            }
            remap_slices(config, &name, &mut slices, remap)?;
            modify_receivers.push(ModifyReceiverInfo {
                methods,
                desc_targets,
                ats,
                slices,
                require: annotation.int("require").unwrap_or(-1),
                expect: annotation.int("expect").unwrap_or(1),
                allow: annotation.int("allow").unwrap_or(-1),
                order: annotation.int("order").unwrap_or(1000),
            });
        }
        let mut wrap_conditions = Vec::new();
        for annotation in annotations.iter().filter(|a| {
            a.kind == WRAP_WITH_CONDITION || a.kind == WRAP_WITH_CONDITION_V2
        }) {
            let remap = annotation.bool("remap").unwrap_or(mixin_remap);
            let mut slices = parse_slices(annotation)?;
            let methods: Vec<String> = annotation
                .strings("method")
                .into_iter()
                .map(|m| remap_selector(config, &name, m, remap))
                .collect();
            let mut desc_targets = parse_desc_targets(annotation)?;
            for desc in &mut desc_targets {
                remap_desc(config, &name, desc, remap);
            }
            if methods.is_empty() && desc_targets.is_empty() {
                return Err("wrap with condition without method".into());
            }
            let mut ats: Vec<AtInfo> = annotation
                .annotations("at")
                .into_iter()
                .filter(|a| a.kind == AT)
                .map(parse_at)
                .collect::<Result<Vec<_>, _>>()?;
            if ats.is_empty() {
                return Err("wrap with condition without at".into());
            }
            for at in &mut ats {
                remap_at(config, &name, at, remap)?;
            }
            remap_slices(config, &name, &mut slices, remap)?;
            wrap_conditions.push(WrapWithConditionInfo {
                methods,
                desc_targets,
                ats,
                slices,
                require: annotation.int("require").unwrap_or(-1),
                expect: annotation.int("expect").unwrap_or(1),
                allow: annotation.int("allow").unwrap_or(-1),
                order: annotation.int("order").unwrap_or(1000),
                v2: annotation.kind == WRAP_WITH_CONDITION_V2,
            });
        }
        let mut modify_returns = Vec::new();
        for annotation in annotations.iter().filter(|a| a.kind == MODIFY_RETURN_VALUE) {
            let remap = annotation.bool("remap").unwrap_or(mixin_remap);
            let mut info = parse_point_info(annotation, false, Some("RETURN"))?;
            remap_point_info(config, &name, &mut info, remap)?;
            modify_returns.push(info);
        }
        let mut modify_expressions = Vec::new();
        for annotation in annotations.iter().filter(|a| a.kind == MODIFY_EXPRESSION_VALUE) {
            let remap = annotation.bool("remap").unwrap_or(mixin_remap);
            let mut info = parse_point_info(annotation, true, None)?;
            remap_point_info(config, &name, &mut info, remap)?;
            modify_expressions.push(info);
        }
        let mut wrap_operations = Vec::new();
        for annotation in annotations.iter().filter(|a| a.kind == WRAP_OPERATION) {
            let remap = annotation.bool("remap").unwrap_or(mixin_remap);
            let mut info = parse_point_info(annotation, false, None)?;
            if info.ats.is_empty() {
                for constant in annotation.annotations("constant") {
                    if constant.kind == CONSTANT {
                        info.ats.push(constant_info_to_at(&parse_constant_info(constant)));
                    }
                }
            }
            if info.ats.is_empty() {
                return Err("wrap operation without at".into());
            }
            remap_point_info(config, &name, &mut info, remap)?;
            wrap_operations.push(info);
        }
        let mut wrap_methods = Vec::new();
        for annotation in annotations.iter().filter(|a| a.kind == WRAP_METHOD) {
            let remap = annotation.bool("remap").unwrap_or(mixin_remap);
            let methods: Vec<String> = annotation
                .strings("method")
                .into_iter()
                .map(|m| remap_selector(config, &name, m, remap))
                .collect();
            let mut desc_targets = parse_desc_targets(annotation)?;
            for desc in &mut desc_targets {
                remap_desc(config, &name, desc, remap);
            }
            if methods.is_empty() && desc_targets.is_empty() {
                return Err("wrap method without method".into());
            }
            wrap_methods.push(WrapMethodInfo {
                methods,
                desc_targets,
                require: annotation.int("require").unwrap_or(-1),
                expect: annotation.int("expect").unwrap_or(1),
                allow: annotation.int("allow").unwrap_or(-1),
                order: annotation.int("order").unwrap_or(1000),
            });
        }
        let parameter_annotations = class.parse_parameter_annotations(&method.attributes)?;
        if method.name == "<clinit>" && method.code.is_some() {
            clinit = method.code.clone();
        }
        if method.name == "<init>" && method.code.is_some() {
            if init
                .as_ref()
                .map(|code| method.code.as_ref().is_some_and(|c| c.code.len() > code.code.len()))
                .unwrap_or(true)
            {
                init = method.code.clone();
            }
        }
        methods.push(MixinMethod {
            access: method.access,
            name: method.name.clone(),
            descriptor: method.descriptor.clone(),
            code: method.code.clone(),
            shadow,
            shadow_aliases,
            accessor,
            invoker,
            overwrite,
            overwrite_target,
            overwrite_aliases,
            unique,
            final_,
            surrogate,
            group,
            intrinsic,
            definitions,
            expressions,
            parameter_generics,
            injects,
            redirects,
            modify_variables,
            modify_args,
            modify_args_all,
            modify_constants,
            modify_receivers,
            wrap_conditions,
            modify_returns,
            modify_expressions,
            wrap_operations,
            wrap_methods,
            parameter_annotations,
        });
    }
    Ok(MixinInfo {
        name,
        priority,
        targets,
        class,
        fields,
        methods,
        clinit,
        init,
        config: config.clone(),
        pseudo,
        final_,
        remap: mixin_remap,
        implements,
    })
}

pub fn target_names(bytes: &[u8]) -> Result<Vec<String>, String> {
    target_names_with_refmap(bytes, None)
}

pub fn target_names_with_refmap(
    bytes: &[u8],
    reference_map: Option<&ReferenceMap>,
) -> Result<Vec<String>, String> {
    let class = ClassFile::parse(bytes)?;
    let mixin_name = class.this_name()?;
    let annotations = class.parse_annotations(&class.attributes)?;
    let mixin = annotations
        .iter()
        .find(|a| a.kind == MIXIN)
        .ok_or("missing @Mixin annotation")?;
    let remap = mixin.bool("remap").unwrap_or(true);
    let map = |name: &str| -> String {
        if !remap {
            return name.to_owned();
        }
        reference_map
            .map(|map| map.remap_class(&mixin_name, name))
            .unwrap_or_else(|| name.to_owned())
    };
    let mut targets: Vec<String> = mixin
        .class_names("value")
        .into_iter()
        .map(|target| map(&target))
        .collect();
    for target in mixin.strings("targets") {
        targets.push(map(&target.replace('.', "/")));
    }
    targets.sort();
    targets.dedup();
    Ok(targets)
}

pub fn transform(
    classes: &mut BTreeMap<String, Vec<u8>>,
    configs: &[MixinConfig],
) -> TransformReport {
    let mut report = TransformReport::default();
    let mut infos = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut ordered: Vec<&MixinConfig> = configs.iter().collect();
    ordered.sort_by_key(|config| config.priority);
    for config in ordered {
        for name in config.mixins.iter().chain(config.client.iter()) {
            if !seen.insert(name.clone()) {
                continue;
            }
            let Some(bytes) = classes.get(name) else {
                if !config.required {
                    continue;
                }
                report
                    .skipped
                    .push(format!("{}: mixin class {} is not in the class pool", config.name, name));
                continue;
            };
            let class = match ClassFile::parse(bytes) {
                Ok(class) => class,
                Err(error) => {
                    report
                        .skipped
                        .push(format!("{}: cannot parse mixin {}: {error}", config.name, name));
                    continue;
                }
            };
            match parse_mixin_info(name.clone(), config, class) {
                Ok(info) => infos.push(info),
                Err(error) => report
                    .skipped
                    .push(format!("{}: cannot read mixin {}: {error}", config.name, name)),
            }
        }
    }
    infos.sort_by_key(|info| info.priority);
    let mut state = TransformState::default();
    for info in infos {
        for target in &info.targets {
            let Some(original) = classes.get(target).cloned() else {
                if !info.pseudo {
                    report.skipped.push(format!(
                        "{}: target {} is not in the class pool",
                        info.name, target
                    ));
                }
                continue;
            };
            let mut class = match ClassFile::parse(&original) {
                Ok(class) => class,
                Err(error) => {
                    report
                        .skipped
                        .push(format!("{}: cannot parse target {}: {error}", info.name, target));
                    continue;
                }
            };
            let mut pending_share_inits = Vec::new();
            let redirects_snapshot = state.redirects.get(target).cloned().unwrap_or_default();
            let shares_snapshot = state.shares.clone();
            let wrap_handlers_snapshot = state.wrap_handlers.clone();
            let result = {
                let TransformState {
                    redirects,
                    shares,
                    wrap_handlers,
                } = &mut state;
                let redirects = redirects.entry(target.clone()).or_default();
                let mut ctx = MixinContext {
                    redirects,
                    shares,
                    pending_share_inits: &mut pending_share_inits,
                    wrap_handlers,
                };
                apply_mixin(&mut class, &info, classes, &mut ctx)
            };
            let result = result.and_then(|()| flush_share_inits(&mut class, &mut pending_share_inits));
            if result.is_err() {
                state.redirects.insert(target.clone(), redirects_snapshot);
                state.shares = shares_snapshot;
                state.wrap_handlers = wrap_handlers_snapshot;
            }
            match result {
                Ok(()) => match class.to_bytes() {
                    Ok(bytes) if bytes.len() <= MAX_CLASS => {
                        if let Err(error) = crate::classfile::parse_executable(&bytes) {
                            report.skipped.push(format!(
                                "{}: transformed target {} is invalid: {}",
                                info.name, target, error.0
                            ));
                        } else {
                            classes.insert(target.clone(), bytes);
                            report.applied.push(format!("{} -> {}", info.name, target));
                        }
                    }
                    Ok(_) => report
                        .skipped
                        .push(format!("{}: transformed target {} is too large", info.name, target)),
                    Err(error) => report.skipped.push(format!(
                        "{}: cannot write target {}: {error}",
                        info.name, target
                    )),
                },
                Err(error) => report
                    .skipped
                    .push(format!("{} -> {}: {error}", info.name, target)),
            }
        }
    }
    report
}

fn unique_field_name(target: &ClassFile, base: &str) -> String {
    if !target.fields.iter().any(|f| f.name == base) {
        return base.to_owned();
    }
    for index in 1..1000 {
        let candidate = format!("{base}${index}");
        if !target.fields.iter().any(|f| f.name == candidate) {
            return candidate;
        }
    }
    format!("{base}$overflow")
}

fn unique_method_name(target: &ClassFile, base: &str) -> String {
    if !target.methods.iter().any(|m| m.name == base) {
        return base.to_owned();
    }
    for index in 1..1000 {
        let candidate = format!("{base}${index}");
        if !target.methods.iter().any(|m| m.name == candidate) {
            return candidate;
        }
    }
    format!("{base}$overflow")
}

fn find_method_index(target: &ClassFile, name: &str, descriptor: &str) -> Option<usize> {
    target
        .methods
        .iter()
        .position(|m| m.name == name && m.descriptor == descriptor)
}

fn find_method_index_with_aliases(
    target: &ClassFile,
    name: &str,
    aliases: &[String],
    descriptor: &str,
) -> Option<usize> {
    if let Some(index) = find_method_index(target, name, descriptor) {
        return Some(index);
    }
    for alias in aliases {
        if alias == name {
            continue;
        }
        if let Some(index) = find_method_index(target, alias, descriptor) {
            return Some(index);
        }
    }
    None
}

fn name_and_type(cf: &ClassFile, index: u16) -> Result<(String, String), String> {
    match cf.constants.get(index as usize) {
        Some(CpEntry::NameAndType(name, descriptor)) => {
            Ok((cf.utf8(*name as usize)?, cf.utf8(*descriptor as usize)?))
        }
        _ => Err("invalid name and type".into()),
    }
}

fn resolve_method_ref(cf: &ClassFile, index: u16) -> Result<(String, String, String), String> {
    let (class, nat) = match cf.constants.get(index as usize) {
        Some(CpEntry::Methodref(class, nat))
        | Some(CpEntry::InterfaceMethodref(class, nat)) => (*class, *nat),
        _ => return Err("not a method reference".into()),
    };
    let owner = cf.class_name(class as usize)?;
    let (name, descriptor) = name_and_type(cf, nat)?;
    Ok((owner, name, descriptor))
}


#[derive(Clone, Debug, Default)]
struct BootstrapTable {
    entries: Vec<(u16, Vec<u16>)>,
    dirty: bool,
}

impl BootstrapTable {
    fn read(class: &ClassFile) -> Result<Self, String> {
        let Some(attribute) = class
            .attributes
            .iter()
            .find(|attribute| attribute.name == "BootstrapMethods")
        else {
            return Ok(Self::default());
        };
        let mut reader = Reader::new(&attribute.data);
        let count = reader.u2()? as usize;
        let mut entries = Vec::with_capacity(count);
        for _ in 0..count {
            let method = reader.u2()?;
            let argument_count = reader.u2()? as usize;
            let mut arguments = Vec::with_capacity(argument_count);
            for _ in 0..argument_count {
                arguments.push(reader.u2()?);
            }
            entries.push((method, arguments));
        }
        if reader.at != attribute.data.len() {
            return Err("malformed BootstrapMethods attribute".into());
        }
        Ok(Self {
            entries,
            dirty: false,
        })
    }

    fn add(&mut self, method: u16, arguments: Vec<u16>) -> Result<u16, String> {
        if let Some((index, _)) = self
            .entries
            .iter()
            .enumerate()
            .find(|(_, (existing_method, existing_arguments))| {
                *existing_method == method && *existing_arguments == arguments
            })
        {
            return Ok(index as u16);
        }
        if self.entries.len() >= u16::MAX as usize {
            return Err("bootstrap method limit".into());
        }
        let index = self.entries.len() as u16;
        self.entries.push((method, arguments));
        self.dirty = true;
        Ok(index)
    }

    fn write(&self, class: &mut ClassFile) -> Result<(), String> {
        if !self.dirty {
            return Ok(());
        }
        let mut data = Vec::new();
        data.extend_from_slice(&(self.entries.len() as u16).to_be_bytes());
        for (method, arguments) in &self.entries {
            data.extend_from_slice(&method.to_be_bytes());
            data.extend_from_slice(&(arguments.len() as u16).to_be_bytes());
            for argument in arguments {
                data.extend_from_slice(&argument.to_be_bytes());
            }
        }
        if let Some(attribute) = class
            .attributes
            .iter_mut()
            .find(|attribute| attribute.name == "BootstrapMethods")
        {
            attribute.data = data;
        } else {
            class.attributes.push(Attribute {
                name: "BootstrapMethods".into(),
                data,
            });
        }
        Ok(())
    }
}

struct ConstantMapper<'a> {
    source: &'a ClassFile,
    target: &'a mut ClassFile,
    mixin_name: &'a str,
    target_name: &'a str,
    field_map: &'a HashMap<(String, String), (String, String)>,
    method_map: &'a HashMap<(String, String), (String, String)>,
    source_bootstrap: &'a BootstrapTable,
    target_bootstrap: &'a mut BootstrapTable,
    mapped: Vec<Option<u16>>,
}

impl<'a> ConstantMapper<'a> {
    fn new(
        source: &'a ClassFile,
        target: &'a mut ClassFile,
        mixin_name: &'a str,
        target_name: &'a str,
        field_map: &'a HashMap<(String, String), (String, String)>,
        method_map: &'a HashMap<(String, String), (String, String)>,
        source_bootstrap: &'a BootstrapTable,
        target_bootstrap: &'a mut BootstrapTable,
    ) -> Self {
        Self {
            source,
            target,
            mixin_name,
            target_name,
            field_map,
            method_map,
            source_bootstrap,
            target_bootstrap,
            mapped: vec![None; source.constants.len()],
        }
    }

    fn rewrite_descriptor(&self, descriptor: &str) -> String {
        let needle = format!("L{};", self.mixin_name);
        if !descriptor.contains(&needle) {
            return descriptor.to_owned();
        }
        descriptor.replace(&needle, &format!("L{};", self.target_name))
    }

    fn rewrite_class(&self, name: &str) -> String {
        if name == self.mixin_name {
            return self.target_name.to_owned();
        }
        if let Some(inner) = name.strip_prefix('[') {
            let mut prefix = String::from("[");
            let mut rest = inner;
            while let Some(next) = rest.strip_prefix('[') {
                prefix.push('[');
                rest = next;
            }
            if let Some(object) = rest.strip_prefix('L').and_then(|s| s.strip_suffix(';')) {
                if object == self.mixin_name {
                    return format!("{prefix}L{};", self.target_name);
                }
            }
        }
        name.to_owned()
    }

    fn rewrite_field(&self, owner: &str, name: &str, descriptor: &str) -> (String, String, String) {
        if owner == self.mixin_name {
            if let Some((new_name, new_desc)) =
                self.field_map.get(&(name.to_owned(), descriptor.to_owned()))
            {
                return (self.target_name.to_owned(), new_name.clone(), new_desc.clone());
            }
            return (self.target_name.to_owned(), name.to_owned(), descriptor.to_owned());
        }
        (owner.to_owned(), name.to_owned(), descriptor.to_owned())
    }

    fn rewrite_method(&self, owner: &str, name: &str, descriptor: &str) -> (String, String, String) {
        if owner == self.mixin_name {
            if let Some((new_name, new_desc)) =
                self.method_map.get(&(name.to_owned(), descriptor.to_owned()))
            {
                return (self.target_name.to_owned(), new_name.clone(), new_desc.clone());
            }
            return (self.target_name.to_owned(), name.to_owned(), descriptor.to_owned());
        }
        (owner.to_owned(), name.to_owned(), descriptor.to_owned())
    }

    fn map_index(&mut self, index: u16) -> Result<u16, String> {
        if let Some(mapped) = self.mapped.get(index as usize).copied().flatten() {
            return Ok(mapped);
        }
        let entry = self
            .source
            .constants
            .get(index as usize)
            .ok_or("invalid constant index")?
            .clone();
        let mapped = match entry {
            CpEntry::Unused => return Err("unused constant".into()),
            CpEntry::Utf8(text) => self.target.utf8_index(&text)?,
            CpEntry::Integer(value) => self.target.integer(value)?,
            CpEntry::Float(value) => self.target.float(value)?,
            CpEntry::Long(value) => self.target.long(value)?,
            CpEntry::Double(value) => self.target.double(value)?,
            CpEntry::Class(name) => {
                let name = self.source.utf8(name as usize)?;
                let name = self.rewrite_class(&name);
                self.target.class(&name)?
            }
            CpEntry::String(text) => {
                let text = self.source.utf8(text as usize)?;
                self.target.string(&text)?
            }
            CpEntry::Fieldref(class, nat) => {
                let owner = self.source.class_name(class as usize)?;
                let (name, descriptor) = name_and_type(self.source, nat)?;
                let (owner, name, descriptor) = self.rewrite_field(&owner, &name, &descriptor);
                self.target.fieldref(&owner, &name, &descriptor)?
            }
            CpEntry::Methodref(class, nat) | CpEntry::InterfaceMethodref(class, nat) => {
                let interface = matches!(entry, CpEntry::InterfaceMethodref(_, _));
                let owner = self.source.class_name(class as usize)?;
                let (name, descriptor) = name_and_type(self.source, nat)?;
                let (owner, name, descriptor) = self.rewrite_method(&owner, &name, &descriptor);
                self.target
                    .methodref(&owner, &name, &descriptor, interface)?
            }
            CpEntry::NameAndType(name, descriptor) => {
                let name = self.source.utf8(name as usize)?;
                let descriptor = self.source.utf8(descriptor as usize)?;
                let descriptor = self.rewrite_descriptor(&descriptor);
                self.target.name_and_type(&name, &descriptor)?
            }
            CpEntry::MethodHandle(kind, reference) => {
                let reference = self.map_index(reference)?;
                self.target.method_handle(kind, reference)?
            }
            CpEntry::MethodType(descriptor) => {
                let descriptor = self.source.utf8(descriptor as usize)?;
                let descriptor = self.rewrite_descriptor(&descriptor);
                self.target.method_type(&descriptor)?
            }
            CpEntry::Dynamic(bootstrap, nat) | CpEntry::InvokeDynamic(bootstrap, nat) => {
                let (method, arguments) = self
                    .source_bootstrap
                    .entries
                    .get(bootstrap as usize)
                    .cloned()
                    .ok_or("invalid bootstrap method index")?;
                let method = self.map_index(method)?;
                let mut mapped_arguments = Vec::with_capacity(arguments.len());
                for argument in arguments {
                    mapped_arguments.push(self.map_index(argument)?);
                }
                let bootstrap = self.target_bootstrap.add(method, mapped_arguments)?;
                let nat = self.map_index(nat)?;
                let entry = if matches!(entry, CpEntry::Dynamic(_, _)) {
                    CpEntry::Dynamic(bootstrap, nat)
                } else {
                    CpEntry::InvokeDynamic(bootstrap, nat)
                };
                self.target.add_constant(entry)?
            }
            CpEntry::Module(_) | CpEntry::Package(_) => {
                return Err("module constant in mixin method is not supported".into());
            }
        };
        if let Some(slot) = self.mapped.get_mut(index as usize) {
            *slot = Some(mapped);
        }
        Ok(mapped)
    }
}

fn remap_code(
    source: &ClassFile,
    target: &mut ClassFile,
    code: &Code,
    mixin_name: &str,
    target_name: &str,
    field_map: &HashMap<(String, String), (String, String)>,
    method_map: &HashMap<(String, String), (String, String)>,
) -> Result<Code, String> {
    let mut decoded = decode_code(code)?;
    let source_bootstrap = BootstrapTable::read(source)?;
    let mut target_bootstrap = BootstrapTable::read(target)?;
    let mut mapper = ConstantMapper::new(
        source,
        target,
        mixin_name,
        target_name,
        field_map,
        method_map,
        &source_bootstrap,
        &mut target_bootstrap,
    );
    for insn in &mut decoded.insns {
        match insn {
            Insn::Ldc(index) => {
                let mapped = mapper.map_index(*index)?;
                let wide = matches!(
                    mapper.target.constants.get(mapped as usize),
                    Some(CpEntry::Long(_) | CpEntry::Double(_))
                );
                *insn = if wide {
                    Insn::Ldc2W(mapped)
                } else {
                    Insn::Ldc(mapped)
                };
            }
            Insn::Ldc2W(index) => {
                let mapped = mapper.map_index(*index)?;
                let wide = matches!(
                    mapper.target.constants.get(mapped as usize),
                    Some(CpEntry::Long(_) | CpEntry::Double(_))
                );
                *insn = if wide {
                    Insn::Ldc2W(mapped)
                } else {
                    Insn::Ldc(mapped)
                };
            }
            Insn::Cp(op, index) => {
                *index = mapper.map_index(*index)?;
                let _ = op;
            }
            Insn::Invoke(op, index, _) => {
                let _ = op;
                *index = mapper.map_index(*index)?;
            }
            Insn::MultiANewArray(index, _) => {
                *index = mapper.map_index(*index)?;
            }
            _ => {}
        }
    }
    for handler in &mut decoded.handlers {
        if handler.catch != 0 {
            handler.catch = mapper.map_index(handler.catch)?;
        }
    }
    drop(mapper);
    target_bootstrap.write(target)?;
    encode_code(&decoded)
}

fn derive_member_name(method_name: &str, prefixes: &[&str]) -> String {
    for prefix in prefixes {
        if let Some(rest) = method_name.strip_prefix(prefix) {
            if !rest.is_empty() {
                let mut chars = rest.chars();
                if let Some(first) = chars.next() {
                    return first.to_lowercase().collect::<String>() + chars.as_str();
                }
            }
        }
    }
    method_name.to_owned()
}

fn generate_accessor(
    target: &mut ClassFile,
    method: &MixinMethod,
    accessor: &str,
    field_owner: &str,
    field_access: u16,
    field_name: &str,
    field_desc: &str,
) -> Result<Method, String> {
    let _ = accessor;
    let desc = parse_method_desc(&method.descriptor)?;
    let setter = if desc.args.is_empty() && desc.ret == field_desc {
        false
    } else if desc.args.len() == 1 && desc.args[0] == field_desc && desc.ret == "V" {
        true
    } else {
        return Err(format!("invalid accessor descriptor {}", method.descriptor));
    };
    let field_static = field_access & 0x0008 != 0;
    let method_static = method.access & 0x0008 != 0;
    if !field_static && method_static {
        return Err("static accessor for instance field".into());
    }
    let fieldref = target.fieldref(field_owner, field_name, field_desc)?;
    let mut insns = Vec::new();
    if setter {
        if field_static {
            let slot = if method_static { 0 } else { 1 };
            insns.push(Insn::Local(load_op(field_desc), slot));
            insns.push(Insn::Cp(0xb3, fieldref));
        } else {
            insns.push(Insn::Local(0x19, 0));
            let slot = if method_static { 0 } else { 1 };
            insns.push(Insn::Local(load_op(field_desc), slot));
            insns.push(Insn::Cp(0xb5, fieldref));
        }
        insns.push(Insn::Op(0xb1));
    } else {
        if field_static {
            insns.push(Insn::Cp(0xb2, fieldref));
        } else {
            insns.push(Insn::Local(0x19, 0));
            insns.push(Insn::Cp(0xb4, fieldref));
        }
        insns.push(Insn::Op(return_op(field_desc)));
    }
    let max_locals = desc.args.iter().map(|ty| type_width(ty) as u16).sum::<u16>()
        + u16::from(!method_static);
    let code = encode_code(&DecodedCode {
        max_stack: 8,
        max_locals,
        insns,
        handlers: Vec::new(),
        positions: Vec::new(),
        code_len: 0,
    })?;
    Ok(Method {
        access: method.access & !(0x0400 | 0x0100),
        name: method.name.clone(),
        descriptor: method.descriptor.clone(),
        attributes: Vec::new(),
        code: Some(code),
    })
}

fn generate_constructor_invoker(
    target: &mut ClassFile,
    method: &MixinMethod,
) -> Result<Method, String> {
    if method.access & 0x0008 == 0 {
        return Err("constructor invoker must be static".into());
    }
    let target_name = target.this_name()?;
    let desc = parse_method_desc(&method.descriptor)?;
    if desc.ret != format!("L{target_name};") {
        return Err("constructor invoker must return the target type".into());
    }
    let ctor_desc = format!("({})V", desc.args.join(""));
    if !target
        .methods
        .iter()
        .any(|m| m.name == "<init>" && m.descriptor == ctor_desc)
    {
        return Err(format!("constructor {ctor_desc} not found"));
    }
    let class = target.class(&target_name)?;
    let ctor = target.methodref(&target_name, "<init>", &ctor_desc, false)?;
    let mut insns = Vec::new();
    insns.push(Insn::Cp(0xbb, class));
    insns.push(Insn::Op(0x59));
    let mut slot = 0u16;
    for arg in &desc.args {
        insns.push(Insn::Local(load_op(arg), slot));
        slot += type_width(arg) as u16;
    }
    insns.push(Insn::Invoke(0xb7, ctor, 0));
    insns.push(Insn::Op(0xb0));
    let code = encode_code(&DecodedCode {
        max_stack: 16,
        max_locals: slot,
        insns,
        handlers: Vec::new(),
        positions: Vec::new(),
        code_len: 0,
    })?;
    Ok(Method {
        access: method.access & !(0x0400 | 0x0100),
        name: method.name.clone(),
        descriptor: method.descriptor.clone(),
        attributes: Vec::new(),
        code: Some(code),
    })
}

fn generate_invoker(
    target: &mut ClassFile,
    method: &MixinMethod,
    invoker: &str,
    target_owner: &str,
    target_access: u16,
    target_method_name: &str,
    target_method_desc: &str,
    target_interface: bool,
) -> Result<Method, String> {
    let _ = invoker;
    let target_static = target_access & 0x0008 != 0;
    let target_private = target_access & 0x0002 != 0;
    let method_static = method.access & 0x0008 != 0;
    if !target_static && method_static {
        return Err("static invoker for instance method".into());
    }
    let desc = parse_method_desc(&method.descriptor)?;
    let mut insns = Vec::new();
    let mut slot = if method_static { 0u16 } else { 1u16 };
    if !target_static {
        insns.push(Insn::Local(0x19, 0));
    }
    for arg in &desc.args {
        insns.push(Insn::Local(load_op(arg), slot));
        slot += type_width(arg) as u16;
    }
    let reference = target.methodref(
        target_owner,
        target_method_name,
        target_method_desc,
        target_interface,
    )?;
    let opcode = if target_static {
        0xb8
    } else if target_private {
        0xb7
    } else if target_interface {
        0xb9
    } else {
        0xb6
    };
    let count = if opcode == 0xb9 {
        1 + desc
            .args
            .iter()
            .map(|ty| type_width(ty) as u8)
            .sum::<u8>()
    } else {
        0
    };
    insns.push(Insn::Invoke(opcode, reference, count));
    insns.push(Insn::Op(return_op(&desc.ret)));
    let max_locals = desc.args.iter().map(|ty| type_width(ty) as u16).sum::<u16>()
        + u16::from(!method_static);
    let code = encode_code(&DecodedCode {
        max_stack: 8,
        max_locals,
        insns,
        handlers: Vec::new(),
        positions: Vec::new(),
        code_len: 0,
    })?;
    Ok(Method {
        access: method.access & !(0x0400 | 0x0100),
        name: method.name.clone(),
        descriptor: method.descriptor.clone(),
        attributes: Vec::new(),
        code: Some(code),
    })
}

#[derive(Clone, Debug)]
struct LvtEntry {
    start_pc: usize,
    end_pc: usize,
    name: String,
    descriptor: String,
    slot: u16,
}

#[derive(Clone, Debug)]
struct LocalVar {
    slot: u16,
    descriptor: String,
    name: String,
    start_pc: usize,
    ordinal: usize,
    is_arg: bool,
    is_this: bool,
}

#[derive(Clone, Debug)]
struct LocalSpec {
    ordinal: i32,
    index: i32,
    names: Vec<String>,
    args_only: bool,
    local_type: Option<String>,
}

fn parse_local_spec(annotation: &Annotation) -> LocalSpec {
    LocalSpec {
        ordinal: annotation.int("ordinal").unwrap_or(-1),
        index: annotation.int("index").unwrap_or(-1),
        names: annotation.strings("name").into_iter().map(str::to_owned).collect(),
        args_only: annotation.bool("argsOnly").unwrap_or(false),
        local_type: None,
    }
}

fn parse_lvt(class: &ClassFile, method: &Method) -> Result<Vec<LvtEntry>, String> {
    let Some(code) = &method.code else {
        return Ok(Vec::new());
    };
    let mut entries = Vec::new();
    for attribute in &code.attributes {
        if attribute.name != "LocalVariableTable" {
            continue;
        }
        let mut reader = Reader::new(&attribute.data);
        let count = reader.u2()? as usize;
        if count > 4096 {
            return Err("local variable table limit".into());
        }
        for _ in 0..count {
            let start_pc = reader.u2()? as usize;
            let length = reader.u2()? as usize;
            let name = class.utf8(reader.u2()? as usize)?;
            let descriptor = class.utf8(reader.u2()? as usize)?;
            let slot = reader.u2()?;
            if start_pc.checked_add(length).is_none() {
                return Err("local variable range".into());
            }
            entries.push(LvtEntry {
                start_pc,
                end_pc: start_pc + length,
                name,
                descriptor,
                slot,
            });
        }
        if reader.at != attribute.data.len() {
            return Err("trailing local variable table bytes".into());
        }
    }
    Ok(entries)
}

fn locals_at(class: &ClassFile, method: &Method, pc: usize) -> Result<Vec<LocalVar>, String> {
    let desc = parse_method_desc(&method.descriptor)?;
    let is_static = method.access & 0x0008 != 0;
    let entries = parse_lvt(class, method)?;
    let mut by_slot: BTreeMap<u16, LocalVar> = BTreeMap::new();
    if !is_static {
        by_slot.insert(
            0,
            LocalVar {
                slot: 0,
                descriptor: format!("L{};", class.this_name()?),
                name: "this".into(),
                start_pc: 0,
                ordinal: 0,
                is_arg: false,
                is_this: true,
            },
        );
    }
    let mut slot = if is_static { 0u16 } else { 1u16 };
    for arg in &desc.args {
        let name = entries
            .iter()
            .find(|e| e.slot == slot && e.start_pc == 0 && e.descriptor == *arg)
            .map(|e| e.name.clone())
            .unwrap_or_else(|| format!("arg{slot}"));
        by_slot.insert(
            slot,
            LocalVar {
                slot,
                descriptor: arg.clone(),
                name,
                start_pc: 0,
                ordinal: 0,
                is_arg: true,
                is_this: false,
            },
        );
        slot += type_width(arg) as u16;
    }
    for entry in &entries {
        if entry.start_pc <= pc && pc < entry.end_pc {
            if let Some(existing) = by_slot.get(&entry.slot) {
                if existing.is_arg || existing.is_this {
                    continue;
                }
                if existing.start_pc > entry.start_pc {
                    continue;
                }
            }
            by_slot.insert(
                entry.slot,
                LocalVar {
                    slot: entry.slot,
                    descriptor: entry.descriptor.clone(),
                    name: entry.name.clone(),
                    start_pc: entry.start_pc,
                    ordinal: 0,
                    is_arg: false,
                    is_this: false,
                },
            );
        }
    }
    let mut locals: Vec<LocalVar> = by_slot.into_values().collect();
    let mut counts: HashMap<String, usize> = HashMap::new();
    for local in &mut locals {
        let ordinal = *counts.get(&local.descriptor).unwrap_or(&0);
        local.ordinal = ordinal;
        counts.insert(local.descriptor.clone(), ordinal + 1);
    }
    Ok(locals)
}

fn resolve_local_capture(
    class: &ClassFile,
    method: &Method,
    pc: usize,
    capture_type: &str,
    spec: &LocalSpec,
) -> Result<LocalVar, String> {
    let locals = locals_at(class, method, pc)?;
    let base = if method.access & 0x0008 != 0 { 0 } else { 1 };
    let candidates: Vec<&LocalVar> = locals
        .iter()
        .filter(|l| !l.is_this && l.descriptor == capture_type && (!spec.args_only || l.is_arg))
        .collect();
    if spec.ordinal >= 0 {
        return candidates
            .into_iter()
            .find(|l| l.ordinal == spec.ordinal as usize)
            .cloned()
            .ok_or_else(|| format!("local {capture_type} ordinal {} not found", spec.ordinal));
    }
    if spec.index >= 0 {
        if spec.index < base {
            return Err("local index before argument base".into());
        }
        return candidates
            .into_iter()
            .find(|l| l.slot == spec.index as u16)
            .cloned()
            .ok_or_else(|| format!("local {capture_type} index {} not found", spec.index));
    }
    if !spec.names.is_empty() {
        return candidates
            .into_iter()
            .find(|l| spec.names.iter().any(|n| n == &l.name))
            .cloned()
            .ok_or_else(|| format!("local {capture_type} name not found"));
    }
    if candidates.len() == 1 {
        return Ok(candidates[0].clone());
    }
    Err(format!(
        "implicit local {capture_type} matched {} candidates",
        candidates.len()
    ))
}

#[derive(Clone, Debug)]
struct Quantifier {
    min: usize,
    max: usize,
}

impl Quantifier {
    fn single() -> Self {
        Self { min: 0, max: 1 }
    }
    fn any() -> Self {
        Self {
            min: 0,
            max: usize::MAX,
        }
    }
    fn plus() -> Self {
        Self {
            min: 1,
            max: usize::MAX,
        }
    }
}

#[derive(Clone, Debug)]
struct Selector {
    owner: Option<String>,
    name: Option<String>,
    desc: Option<String>,
    quantifier: Quantifier,
    field: bool,
}

fn parse_quantifier_braces(inner: &str) -> Result<Quantifier, String> {
    let parse = |s: &str| -> Result<usize, String> {
        s.parse::<usize>().map_err(|_| "invalid selector quantifier".to_owned())
    };
    if let Some((left, right)) = inner.split_once(',') {
        let min = if left.is_empty() { 0 } else { parse(left)? };
        let max = if right.is_empty() { usize::MAX } else { parse(right)? };
        if min > max {
            return Err("invalid selector quantifier".into());
        }
        Ok(Quantifier { min, max })
    } else {
        let count = parse(inner)?;
        Ok(Quantifier {
            min: count,
            max: count,
        })
    }
}

fn parse_selector(input: &str, default_quantifier: Quantifier) -> Result<Selector, String> {
    let mut text: String = input.chars().filter(|c| !c.is_whitespace()).collect();
    if text.is_empty() {
        return Err("empty selector".into());
    }
    if text.contains("->") {
        return Err("selector tails are not supported".into());
    }
    let mut owner = None;
    let mut desc = None;
    let mut field = false;
    if text.starts_with('L') {
        if let Some(semi) = text.find(';') {
            let head_end = text.find('(').or_else(|| text.find(':')).unwrap_or(text.len());
            if semi < head_end {
                owner = Some(text[1..semi].replace('.', "/"));
                text = text[semi + 1..].to_owned();
            }
        }
    }
    if owner.is_none() {
        let head_end = text.find('(').or_else(|| text.find(':')).unwrap_or(text.len());
        if let Some(dot) = text[..head_end].rfind('.') {
            if dot > 0 {
                owner = Some(text[..dot].replace('.', "/"));
                text = text[dot + 1..].to_owned();
            }
        }
    }
    if let Some(paren) = text.find('(') {
        desc = Some(text[paren..].to_owned());
        text.truncate(paren);
    } else if let Some(colon) = text.find(':') {
        desc = Some(text[colon + 1..].to_owned());
        text.truncate(colon);
        field = true;
    }
    if owner.is_none() && text.contains('/') {
        owner = Some(text.clone());
        text.clear();
    }
    let mut quantifier = default_quantifier;
    if text.ends_with('*') {
        quantifier = Quantifier::any();
        text.pop();
    } else if text.ends_with('+') {
        quantifier = Quantifier::plus();
        text.pop();
    } else if text.ends_with('}') {
        let open = text.rfind('{').ok_or("invalid selector quantifier")?;
        quantifier = parse_quantifier_braces(&text[open + 1..text.len() - 1])?;
        text.truncate(open);
    } else if text.contains('{') {
        return Err("invalid selector quantifier".into());
    }
    let name = if text.is_empty() { None } else { Some(text) };
    Ok(Selector {
        owner,
        name,
        desc,
        quantifier,
        field,
    })
}

fn selector_matches_method(selector: &Selector, class_names: &[String], method: &Method) -> bool {
    if selector.field {
        return false;
    }
    if let Some(owner) = &selector.owner {
        if !class_names.iter().any(|name| name == owner) {
            return false;
        }
    }
    if let Some(name) = &selector.name {
        if method.name != *name {
            return false;
        }
    }
    if let Some(desc) = &selector.desc {
        if method.descriptor != *desc {
            return false;
        }
    }
    true
}

fn selector_matches_ref(selector: &Selector, owner: &str, name: &str, desc: &str) -> bool {
    if let Some(expected) = &selector.owner {
        if expected != owner {
            return false;
        }
    }
    if let Some(expected) = &selector.name {
        if expected != name {
            return false;
        }
    }
    if let Some(expected) = &selector.desc {
        if expected != desc {
            return false;
        }
    }
    true
}

fn class_chain_names(classes: &BTreeMap<String, Vec<u8>>, target: &ClassFile) -> Vec<String> {
    let mut names = vec![target.this_name().unwrap_or_default()];
    let mut current = target.super_name().unwrap_or_default();
    let mut seen = HashSet::new();
    while !current.is_empty() && names.len() < 32 && seen.insert(current.clone()) {
        names.push(current.clone());
        let Some(bytes) = classes.get(&current) else {
            break;
        };
        let Ok(class) = ClassFile::parse(bytes) else {
            break;
        };
        current = class.super_name().unwrap_or_default();
    }
    names
}

fn desc_matches_method(
    desc: &DescInfo,
    class_names: &[String],
    target_name: &str,
    method: &Method,
) -> bool {
    match &desc.owner {
        Some(owner) => {
            if !class_names.iter().any(|name| name == owner) {
                return false;
            }
        }
        None => {
            if !class_names.iter().any(|name| name == target_name) {
                return false;
            }
        }
    }
    if method.name != desc.name {
        return false;
    }
    let expected = format!("({}){}", desc.args.join(""), desc.ret);
    method.descriptor == expected
}

fn desc_matches_ref(
    desc: &DescInfo,
    target_name: &str,
    owner: &str,
    name: &str,
    descriptor: &str,
    field: bool,
) -> bool {
    let expected_owner = desc.owner.as_deref().unwrap_or(target_name);
    if expected_owner != owner || desc.name != name {
        return false;
    }
    if field {
        descriptor == desc.ret
    } else {
        let expected = format!("({}){}", desc.args.join(""), desc.ret);
        descriptor == expected
    }
}

fn invokedynamic_impl(
    class: &ClassFile,
    constant: u16,
) -> Result<Option<(String, String, String, String, String)>, String> {
    let (bootstrap, nat) = match class.constants.get(constant as usize) {
        Some(CpEntry::InvokeDynamic(bootstrap, nat)) => (*bootstrap, *nat),
        _ => return Ok(None),
    };
    let (call_name, call_desc) = name_and_type(class, nat)?;
    let table = BootstrapTable::read(class)?;
    let Some((_, arguments)) = table.entries.get(bootstrap as usize) else {
        return Ok(None);
    };
    let Some(handle_index) = arguments.get(1).copied() else {
        return Ok(None);
    };
    let Some(CpEntry::MethodHandle(_, reference)) = class.constants.get(handle_index as usize) else {
        return Ok(None);
    };
    let (owner, name, desc) = match class.constants.get(*reference as usize) {
        Some(CpEntry::Methodref(_, _)) | Some(CpEntry::InterfaceMethodref(_, _)) => {
            resolve_method_ref(class, *reference)?
        }
        _ => return Ok(None),
    };
    Ok(Some((call_name, call_desc, owner, name, desc)))
}

fn next_matches(
    next: &NextInfo,
    call_name: &str,
    impl_name: &str,
    impl_desc: &str,
) -> bool {
    if let Some(expected) = &next.name {
        if expected != call_name && expected != impl_name {
            return false;
        }
    }
    let expected_desc = format!("({}){}", next.args.join(""), next.ret);
    impl_desc == expected_desc
}

fn resolve_desc_next(
    target: &ClassFile,
    method_index: usize,
    next: &[NextInfo],
    depth: usize,
) -> Result<Vec<usize>, String> {
    if next.is_empty() {
        return Ok(vec![method_index]);
    }
    if depth > 8 {
        return Err("desc next depth limit".into());
    }
    let method = &target.methods[method_index];
    let code = method
        .code
        .as_ref()
        .ok_or("desc next target has no code")?;
    let decoded = decode_code(code)?;
    let target_name = target.this_name()?;
    let head = &next[0];
    let mut candidates = Vec::new();
    for insn in &decoded.insns {
        let Insn::Invoke(0xba, constant, _) = insn else {
            continue;
        };
        let Some((call_name, _call_desc, owner, impl_name, impl_desc)) =
            invokedynamic_impl(target, *constant)?
        else {
            continue;
        };
        if owner != target_name {
            return Err(format!("desc next cannot select foreign method {owner}"));
        }
        if !next_matches(head, &call_name, &impl_name, &impl_desc) {
            continue;
        }
        let Some(index) = target
            .methods
            .iter()
            .position(|candidate| candidate.name == impl_name && candidate.descriptor == impl_desc)
        else {
            return Err(format!(
                "desc next lambda method {impl_name}{impl_desc} not found"
            ));
        };
        candidates.push(index);
        if candidates.len() >= head.max {
            break;
        }
    }
    if candidates.len() < head.min {
        return Err("desc next matched too few lambda methods".into());
    }
    let mut out = Vec::new();
    for index in candidates {
        out.extend(resolve_desc_next(target, index, &next[1..], depth + 1)?);
    }
    Ok(out)
}

fn select_methods_for(
    target: &ClassFile,
    class_names: &[String],
    methods: &[String],
    desc_targets: &[DescInfo],
    handler_name: &str,
    handler_desc: &str,
) -> Result<Vec<usize>, String> {
    let target_name = target.this_name()?;
    let mut matched = Vec::new();
    for selector in methods {
        let parsed = parse_selector(selector, Quantifier::any())?;
        let mut count = 0usize;
        for (index, method) in target.methods.iter().enumerate() {
            if method.name == handler_name && method.descriptor == handler_desc {
                continue;
            }
            if selector_matches_method(&parsed, class_names, method) {
                if target
                    .parse_annotations(&method.attributes)?
                    .iter()
                    .any(|a| a.kind == FINAL)
                {
                    return Err(format!(
                        "cannot inject into @Final method {}::{}",
                        target_name, method.name
                    ));
                }
                matched.push(index);
                count += 1;
                if count >= parsed.quantifier.max {
                    break;
                }
            }
        }
        if count < parsed.quantifier.min {
            return Err(format!("selector {selector} matched too few methods"));
        }
    }
    for desc in desc_targets {
        let mut count = 0usize;
        for (index, method) in target.methods.iter().enumerate() {
            if method.name == handler_name && method.descriptor == handler_desc {
                continue;
            }
            if desc_matches_method(desc, class_names, &target_name, method) {
                if target
                    .parse_annotations(&method.attributes)?
                    .iter()
                    .any(|a| a.kind == FINAL)
                {
                    return Err(format!(
                        "cannot inject into @Final method {}::{}",
                        target_name, method.name
                    ));
                }
                if desc.next.is_empty() {
                    matched.push(index);
                } else {
                    matched.extend(resolve_desc_next(target, index, &desc.next, 0)?);
                }
                count += 1;
                if count >= desc.max {
                    break;
                }
            }
        }
        if count < desc.min {
            return Err(format!("desc {} matched too few methods", desc.name));
        }
    }
    Ok(matched)
}

fn required_injections(mixin: &MixinInfo, require: i32) -> usize {
    if require >= 0 {
        require as usize
    } else {
        mixin.config.injectors_default_require.max(0) as usize
    }
}

fn check_injection_count(count: usize, require: usize, allow: i32) -> Result<(), String> {
    if count < require {
        return Err(format!(
            "injection matched {count} times, require {require}"
        ));
    }
    if allow >= 0 && count > allow as usize {
        return Err(format!(
            "injection matched {count} times, allow {allow}"
        ));
    }
    Ok(())
}

fn select_methods(
    target: &ClassFile,
    class_names: &[String],
    selector: &str,
    handler_name: &str,
    handler_desc: &str,
) -> Result<Vec<usize>, String> {
    let parsed = parse_selector(selector, Quantifier::single())?;
    let mut matched = Vec::new();
    for (index, method) in target.methods.iter().enumerate() {
        if method.name == handler_name && method.descriptor == handler_desc {
            continue;
        }
        if selector_matches_method(&parsed, class_names, method) {
            matched.push(index);
            if matched.len() >= parsed.quantifier.max {
                break;
            }
        }
    }
    if matched.len() < parsed.quantifier.min {
        return Err(format!("selector {selector} matched too few methods"));
    }
    if matched.is_empty() {
        return Err(format!("no target method for selector {selector}"));
    }
    Ok(matched)
}

#[derive(Clone, Debug)]
enum ArgSource {
    TargetArg(usize),
    Expected(usize),
    Local(u16, String),
    LocalRef {
        slot: u16,
        descriptor: String,
        ref_type: String,
    },
    Share {
        slot: u16,
        ref_type: String,
    },
    Null,
}

struct LocalRefWriteback {
    wrapper_slot: u16,
    target_slot: u16,
    descriptor: String,
    ref_type: String,
}

fn target_arg_slots(
    target_desc: &str,
    target_static: bool,
) -> Result<Vec<(usize, u16, String)>, String> {
    let desc = parse_method_desc(target_desc)?;
    let mut slot = if target_static { 0u16 } else { 1u16 };
    let mut out = Vec::new();
    for (index, ty) in desc.args.iter().enumerate() {
        out.push((index, slot, ty.clone()));
        slot += type_width(ty) as u16;
    }
    Ok(out)
}

fn emit_load_source(
    asm: &mut Asm,
    source: &ArgSource,
    target_slots: &[(usize, u16, String)],
    expected: &[(u16, String)],
) -> Result<(), String> {
    match source {
        ArgSource::TargetArg(index) => {
            let (_, slot, ty) = target_slots
                .get(*index)
                .ok_or("target arg index out of range")?;
            asm.emit(Insn::Local(load_op(ty), *slot));
        }
        ArgSource::Expected(index) => {
            let (slot, ty) = expected.get(*index).ok_or("expected arg index out of range")?;
            asm.emit(Insn::Local(load_op(ty), *slot));
        }
        ArgSource::Local(slot, ty) => {
            asm.emit(Insn::Local(load_op(ty), *slot));
        }
        ArgSource::Share { slot, .. } => {
            asm.emit(Insn::Local(0x19, *slot));
        }
        ArgSource::LocalRef { .. } | ArgSource::Null => {
            return Err("local reference source requires handler context".into());
        }
    }
    Ok(())
}

fn internal_owner_name(ty: &str) -> &str {
    ty.strip_prefix('L')
        .and_then(|value| value.strip_suffix(';'))
        .unwrap_or(ty)
}

fn emit_local_ref_wrapper(
    target: &mut ClassFile,
    asm: &mut Asm,
    ref_type: &str,
    inner_desc: &str,
    value_slot: u16,
    wrapper_slot: u16,
) -> Result<(), String> {
    let owner = internal_owner_name(ref_type);
    let class = target.class(owner)?;
    let ctor_desc = format!("({inner_desc})V");
    let ctor = target.methodref(owner, "<init>", &ctor_desc, false)?;
    asm.emit(Insn::Cp(0xbb, class));
    asm.emit(Insn::Op(0x59));
    asm.emit(Insn::Local(load_op(inner_desc), value_slot));
    asm.emit(Insn::Invoke(0xb7, ctor, 0));
    asm.emit(Insn::Local(0x3a, wrapper_slot));
    asm.emit(Insn::Local(0x19, wrapper_slot));
    Ok(())
}

fn emit_handler_invoke(
    target: &mut ClassFile,
    asm: &mut Asm,
    target_name: &str,
    handler_name: &str,
    handler_desc: &str,
    handler_static: bool,
    handler_private: bool,
    sources: &[ArgSource],
    target_slots: &[(usize, u16, String)],
    expected: &[(u16, String)],
    null_operation: bool,
    next_local: &mut u16,
) -> Result<(), String> {
    let handler_sig = parse_method_desc(handler_desc)?;
    let has_writebacks = sources
        .iter()
        .any(|source| matches!(source, ArgSource::LocalRef { .. }));
    let ret_slot = if has_writebacks && handler_sig.ret != "V" {
        let slot = *next_local;
        *next_local += type_width(&handler_sig.ret) as u16;
        Some(slot)
    } else {
        None
    };
    if !handler_static {
        asm.emit(Insn::Local(0x19, 0));
    }
    let mut writebacks = Vec::new();
    for source in sources {
        match source {
            ArgSource::LocalRef {
                slot,
                descriptor,
                ref_type,
            } => {
                let wrapper_slot = *next_local;
                *next_local += 1;
                emit_local_ref_wrapper(
                    target,
                    asm,
                    ref_type,
                    descriptor,
                    *slot,
                    wrapper_slot,
                )?;
                writebacks.push(LocalRefWriteback {
                    wrapper_slot,
                    target_slot: *slot,
                    descriptor: descriptor.clone(),
                    ref_type: ref_type.clone(),
                });
            }
            ArgSource::Null => asm.emit(Insn::Op(0x01)),
            other => emit_load_source(asm, other, target_slots, expected)?,
        }
    }
    if null_operation {
        asm.emit(Insn::Op(0x01));
    }
    let interface = target.access & 0x0200 != 0;
    let opcode = if handler_static {
        0xb8
    } else if interface {
        if handler_private { 0xb7 } else { 0xb9 }
    } else if handler_private {
        0xb7
    } else {
        0xb6
    };
    let count = if opcode == 0xb9 {
        1 + handler_sig
            .args
            .iter()
            .map(|ty| type_width(ty) as u8)
            .sum::<u8>()
    } else {
        0
    };
    let handler_ref = target.methodref(target_name, handler_name, handler_desc, interface)?;
    asm.emit(Insn::Invoke(opcode, handler_ref, count));
    if !writebacks.is_empty() {
        if let Some(slot) = ret_slot {
            asm.emit(Insn::Local(store_op(&handler_sig.ret), slot));
        }
        for writeback in &writebacks {
            let get_desc = local_ref_get_descriptor(&writeback.ref_type, &writeback.descriptor);
            let owner = internal_owner_name(&writeback.ref_type);
            let get_ref = target.methodref(owner, "get", &get_desc, true)?;
            asm.emit(Insn::Local(0x19, writeback.wrapper_slot));
            asm.emit(Insn::Invoke(0xb9, get_ref, 1));
            asm.emit(Insn::Local(
                store_op(&writeback.descriptor),
                writeback.target_slot,
            ));
        }
        if let Some(slot) = ret_slot {
            asm.emit(Insn::Local(load_op(&handler_sig.ret), slot));
        }
    }
    Ok(())
}

fn check_handler_staticness(
    target_static: bool,
    handler_static: bool,
    target_method_name: &str,
    pos: usize,
    super_call: Option<usize>,
) -> Result<(), String> {
    if target_static && !handler_static {
        return Err("instance handler for static target".into());
    }
    if target_method_name == "<init>" {
        if let Some(super_call) = super_call {
            if pos <= super_call && !handler_static {
                return Err("constructor handler before super() must be static".into());
            }
        }
    }
    Ok(())
}

fn find_super_call(class: &ClassFile, decoded: &DecodedCode, method: &Method) -> Option<usize> {
    if method.name != "<init>" {
        return None;
    }
    let this_name = class.this_name().ok()?;
    let super_name = class.super_name().ok()?;
    find_super_call_in_decoded(class, decoded, &this_name, &super_name)
}

fn handler_param_local_annotation(
    annotations: &[Vec<Annotation>],
    index: usize,
) -> Option<&Annotation> {
    annotations
        .get(index)
        .and_then(|list| list.iter().find(|a| a.kind == LOCAL))
}

fn handler_param_share_annotation(
    annotations: &[Vec<Annotation>],
    index: usize,
) -> Option<&Annotation> {
    annotations
        .get(index)
        .and_then(|list| list.iter().find(|a| a.kind == SHARE))
}

fn param_has_coerce(annotations: &[Vec<Annotation>], index: usize) -> bool {
    annotations
        .get(index)
        .map(|list| list.iter().any(|a| a.kind == COERCE))
        .unwrap_or(false)
}

fn is_int_like(ty: &str) -> bool {
    matches!(ty, "I" | "B" | "S" | "C" | "Z")
}

fn can_coerce(from: &str, to: &str) -> bool {
    if from == to {
        return true;
    }
    if to == "I" && is_int_like(from) {
        return true;
    }
    (from.starts_with('L') || from.starts_with('['))
        && (to.starts_with('L') || to.starts_with('['))
}

fn resolve_local_arg(
    class: &ClassFile,
    method: &Method,
    pc: usize,
    capture_type: &str,
    generic: Option<&str>,
    annotation: &Annotation,
) -> Result<ArgSource, String> {
    if is_local_ref_type(capture_type) {
        let (inner, _) = ref_type_inner_descriptor(capture_type, generic)?;
        let spec = parse_local_spec(annotation);
        let local = resolve_local_capture(class, method, pc, &inner, &spec)?;
        return Ok(ArgSource::LocalRef {
            slot: local.slot,
            descriptor: local.descriptor,
            ref_type: capture_type.to_owned(),
        });
    }
    let spec = parse_local_spec(annotation);
    let local = resolve_local_capture(class, method, pc, capture_type, &spec)?;
    Ok(ArgSource::Local(local.slot, local.descriptor))
}

fn resolve_share_arg(
    target: &ClassFile,
    target_method: &Method,
    mixin_name: &str,
    capture_type: &str,
    generic: Option<&str>,
    annotation: &Annotation,
    ctx: &MixinContext,
) -> Result<ArgSource, String> {
    let _ = ref_type_inner_descriptor(capture_type, generic)?;
    let id = annotation
        .string("value")
        .filter(|value| !value.is_empty())
        .ok_or("@Share requires a non-empty value")?;
    let namespace = annotation
        .string("namespace")
        .filter(|value| !value.is_empty())
        .unwrap_or(mixin_name);
    let key = ShareKey {
        target: target.this_name()?,
        method: target_method.name.clone(),
        desc: target_method.descriptor.clone(),
        namespace: namespace.to_owned(),
        id: id.to_owned(),
    };
    let slot = ctx
        .shares
        .get(&key)
        .ok_or_else(|| format!("share {namespace}:{id} was not prepared"))?;
    if slot.ref_type != capture_type {
        return Err(format!(
            "share {namespace}:{id} requested with conflicting types {} and {capture_type}",
            slot.ref_type
        ));
    }
    Ok(ArgSource::Share {
        slot: slot.slot,
        ref_type: capture_type.to_owned(),
    })
}

fn resolve_handler_param_source(
    target: &ClassFile,
    target_method: &Method,
    pc: usize,
    capture_type: &str,
    generic: Option<&str>,
    annotation: &Annotation,
    mixin_name: &str,
    ctx: &MixinContext,
) -> Result<ArgSource, String> {
    if annotation.kind == SHARE {
        resolve_share_arg(
            target,
            target_method,
            mixin_name,
            capture_type,
            generic,
            annotation,
            ctx,
        )
    } else {
        resolve_local_arg(
            target,
            target_method,
            pc,
            capture_type,
            generic,
            annotation,
        )
    }
}

fn parse_extra_args(
    class: &ClassFile,
    target_method: &Method,
    target_desc: &str,
    handler_args: &[String],
    param_annotations: &[Vec<Annotation>],
    parameter_generics: &[Option<String>],
    mixin_name: &str,
    param_offset: usize,
    pc: usize,
    ctx: &MixinContext,
) -> Result<Vec<ArgSource>, String> {
    let target_sig = parse_method_desc(target_desc)?;
    let mut out = Vec::new();
    let mut target_arg_index = 0usize;
    for (offset, ty) in handler_args.iter().enumerate() {
        let param_index = param_offset + offset;
        let generic = parameter_generics
            .get(param_index)
            .and_then(|value| value.as_deref());
        if let Some(annotation) = handler_param_local_annotation(param_annotations, param_index)
            .or_else(|| handler_param_share_annotation(param_annotations, param_index))
        {
            out.push(resolve_handler_param_source(
                class,
                target_method,
                pc,
                ty,
                generic,
                annotation,
                mixin_name,
                ctx,
            )?);
        } else {
            let expected = target_sig
                .args
                .get(target_arg_index)
                .ok_or("handler captures too many target arguments")?;
            if expected != ty
                && !(param_has_coerce(param_annotations, param_index)
                    && can_coerce(ty, expected))
            {
                return Err("handler target argument type mismatch".into());
            }
            out.push(ArgSource::TargetArg(target_arg_index));
            target_arg_index += 1;
        }
    }
    Ok(out)
}

fn ensure_share_slots_for_handler(
    target: &mut ClassFile,
    target_index: usize,
    mixin: &MixinInfo,
    method: &MixinMethod,
    ctx: &mut MixinContext,
) -> Result<(), String> {
    let target_name = target.this_name()?;
    let target_method = target.methods[target_index].clone();
    let handler_sig = parse_method_desc(&method.descriptor)?;
    for (param_index, annotations) in method.parameter_annotations.iter().enumerate() {
        let Some(share) = annotations.iter().find(|a| a.kind == SHARE) else {
            continue;
        };
        let ty = handler_sig
            .args
            .get(param_index)
            .ok_or("@Share parameter index out of range")?;
        let generic = method
            .parameter_generics
            .get(param_index)
            .and_then(|value| value.as_deref());
        let (inner, _) = ref_type_inner_descriptor(ty, generic)?;
        let id = share
            .string("value")
            .filter(|value| !value.is_empty())
            .ok_or("@Share requires a non-empty value")?;
        let namespace = share
            .string("namespace")
            .filter(|value| !value.is_empty())
            .unwrap_or(&mixin.name);
        let key = ShareKey {
            target: target_name.clone(),
            method: target_method.name.clone(),
            desc: target_method.descriptor.clone(),
            namespace: namespace.to_owned(),
            id: id.to_owned(),
        };
        if let Some(existing) = ctx.shares.get(&key) {
            if existing.ref_type != *ty {
                return Err(format!(
                    "share {namespace}:{id} requested with conflicting types {} and {ty}",
                    existing.ref_type
                ));
            }
            continue;
        }
        let code = target.methods[target_index]
            .code
            .clone()
            .ok_or("target method has no code")?;
        let slot = code.max_locals;
        if slot == u16::MAX {
            return Err("local variable limit".into());
        }
        let mut decoded = decode_code(&code)?;
        decoded.max_locals = decoded.max_locals.max(slot + 1);
        decoded.max_stack = decoded.max_stack.max(8);
        target.methods[target_index].code = Some(encode_code(&decoded)?);
        ctx.pending_share_inits.push(PendingShareInit {
            target_index,
            slot,
            ref_type: ty.clone(),
            inner: inner.clone(),
        });
        ctx.shares.insert(
            key,
            ShareSlot {
                slot,
                ref_type: ty.clone(),
            },
        );
    }
    Ok(())
}

fn flush_share_inits(
    target: &mut ClassFile,
    pending: &mut Vec<PendingShareInit>,
) -> Result<(), String> {
    if pending.is_empty() {
        return Ok(());
    }
    let mut by_method: BTreeMap<usize, Vec<PendingShareInit>> = BTreeMap::new();
    for init in pending.drain(..) {
        by_method.entry(init.target_index).or_default().push(init);
    }
    for (index, inits) in by_method {
        let code = target.methods[index]
            .code
            .clone()
            .ok_or("target method has no code")?;
        let mut decoded = decode_code(&code)?;
        let mut asm = Asm::new();
        for init in inits {
            let owner = internal_owner_name(&init.ref_type);
            let class = target.class(owner)?;
            let ctor_desc = format!("({})V", init.inner);
            let ctor = target.methodref(owner, "<init>", &ctor_desc, false)?;
            asm.emit(Insn::Cp(0xbb, class));
            asm.emit(Insn::Op(0x59));
            emit_default_value(&mut asm, &init.inner)?;
            asm.emit(Insn::Invoke(0xb7, ctor, 0));
            asm.emit(Insn::Local(0x3a, init.slot));
        }
        let fragment = asm.finish()?;
        splice(&mut decoded.insns, &mut decoded.handlers, 0, fragment);
        decoded.max_stack = decoded.max_stack.max(8);
        target.methods[index].code = Some(encode_code(&decoded)?);
    }
    Ok(())
}

fn at_shift_offset(at: &AtInfo) -> Result<i32, String> {
    let shift = at.shift.as_deref().unwrap_or("NONE").to_ascii_uppercase();
    let offset = match shift.as_str() {
        "NONE" | "" => 0,
        "BEFORE" => -1,
        "AFTER" => 1,
        "BY" => at.by,
        other => return Err(format!("unsupported shift {other}")),
    };
    if offset.abs() > 16 {
        return Err("shift by exceeds limit".into());
    }
    Ok(offset)
}

fn shift_position(pos: usize, len: usize, offset: i32) -> Result<usize, String> {
    let shifted = pos as i64 + offset as i64;
    if shifted < 0 || shifted > len as i64 {
        return Err("shifted injection point outside method".into());
    }
    Ok(shifted as usize)
}

fn position_pc(decoded: &DecodedCode, pos: usize) -> usize {
    decoded
        .positions
        .get(pos)
        .copied()
        .unwrap_or(decoded.code_len)
}

fn resolve_field_ref(cf: &ClassFile, index: u16) -> Result<(String, String, String), String> {
    let (class, nat) = match cf.constants.get(index as usize) {
        Some(CpEntry::Fieldref(class, nat)) => (*class, *nat),
        _ => return Err("not a field reference".into()),
    };
    let owner = cf.class_name(class as usize)?;
    let (name, descriptor) = name_and_type(cf, nat)?;
    Ok((owner, name, descriptor))
}

fn select_return_positions(decoded: &DecodedCode, at: &AtInfo) -> Result<Vec<usize>, String> {
    let point = at.value.to_ascii_uppercase();
    let mut positions = return_positions(decoded);
    if positions.is_empty() {
        return Err("no return instruction".into());
    }
    match point.as_str() {
        "RETURN" => {
            if at.ordinal >= 0 {
                let ordinal = at.ordinal as usize;
                if ordinal >= positions.len() {
                    return Err("return ordinal not found".into());
                }
                positions = vec![positions[ordinal]];
            }
        }
        "TAIL" => {
            if at.ordinal >= 0 {
                return Err("TAIL does not accept ordinal".into());
            }
            positions = vec![*positions.last().unwrap()];
        }
        other => return Err(format!("unsupported return point {other}")),
    }
    Ok(positions)
}

struct SliceResolver<'a> {
    target_method: &'a Method,
    method: &'a MixinMethod,
}

fn find_slice_point(
    class: &ClassFile,
    decoded: &DecodedCode,
    at: &AtInfo,
    resolver: Option<&SliceResolver>,
) -> Result<Option<usize>, String> {
    let point = at.value.to_ascii_uppercase();
    match point.as_str() {
        "HEAD" => Ok(Some(0)),
        "TAIL" => Ok(decoded
            .insns
            .iter()
            .rposition(|insn| matches!(insn, Insn::Op(0xb1)))
            .or_else(|| decoded.insns.len().checked_sub(1))),
        "RETURN" => Ok(decoded
            .insns
            .iter()
            .position(|insn| matches!(insn, Insn::Op(0xb1)))),
        "INVOKE" | "INVOKE_ASSIGN" | "INVOKE_STRING" => {
            let positions = find_invoke_positions(
                class,
                decoded,
                at,
                None,
                &RedirectMap::new(),
                None,
            )?;
            Ok(positions.first().copied())
        }
        "FIELD" => {
            let positions = find_field_positions(class, decoded, at, None, None)?;
            Ok(positions.first().copied())
        }
        "NEW" => {
            let positions = find_new_positions(class, decoded, at, None, None)?;
            Ok(positions.first().copied())
        }
        "CONSTANT" => {
            let positions = find_constant_positions(class, decoded, at, None, None)?;
            Ok(positions.first().copied())
        }
        "JUMP" => {
            let positions = find_jump_positions(class, decoded, at, None, None)?;
            Ok(positions.first().copied())
        }
        "MIXINEXTRAS:EXPRESSION" => {
            let Some(resolver) = resolver else {
                return Err("expression slice requires method context".into());
            };
            let positions = find_expression_positions(
                class,
                resolver.target_method,
                decoded,
                at,
                resolver.method,
                None,
                None,
            )?;
            Ok(positions.first().copied())
        }
        other => Err(format!("unsupported slice point {other}")),
    }
}

fn slice_bounds(
    class: &ClassFile,
    decoded: &DecodedCode,
    slice: &SliceInfo,
    resolver: Option<&SliceResolver>,
) -> Result<(usize, usize), String> {
    let max = decoded.insns.len().saturating_sub(1);
    let start = match &slice.from {
        Some(at) => find_slice_point(class, decoded, at, resolver)?.unwrap_or(0),
        None => 0,
    };
    let end = match &slice.to {
        Some(at) => find_slice_point(class, decoded, at, resolver)?.unwrap_or(start),
        None => max,
    };
    if start > end {
        return Err("slice has negative size".into());
    }
    Ok((start, end))
}

fn filter_slice(
    class: &ClassFile,
    decoded: &DecodedCode,
    slice: Option<&SliceInfo>,
    positions: Vec<usize>,
    resolver: Option<&SliceResolver>,
) -> Result<Vec<usize>, String> {
    let Some(slice) = slice else {
        return Ok(positions);
    };
    let (start, end) = slice_bounds(class, decoded, slice, resolver)?;
    Ok(positions
        .into_iter()
        .filter(|position| *position >= start && *position <= end)
        .collect())
}

fn select_slice<'a>(
    slices: &'a [SliceInfo],
    at: &AtInfo,
    single: bool,
) -> Result<Option<&'a SliceInfo>, String> {
    if slices.is_empty() {
        return Ok(None);
    }
    if single {
        return Ok(slices
            .iter()
            .find(|slice| slice.id.is_empty())
            .or_else(|| slices.first()));
    }
    if let Some(id) = &at.slice {
        return slices
            .iter()
            .find(|slice| &slice.id == id)
            .map(Some)
            .ok_or_else(|| format!("slice id {id} not found"));
    }
    Ok(slices.iter().find(|slice| slice.id.is_empty()))
}

fn find_invoke_positions(
    class: &ClassFile,
    decoded: &DecodedCode,
    at: &AtInfo,
    slice: Option<&SliceInfo>,
    redirects: &RedirectMap,
    resolver: Option<&SliceResolver>,
) -> Result<Vec<usize>, String> {
    let point = at.value.to_ascii_uppercase();
    let target_name = class.this_name()?;
    let (selector, desc, min, max) = if let Some(desc) = &at.desc {
        (None, Some(desc), desc.min, desc.max)
    } else {
        let target = at.target.as_deref().ok_or("INVOKE point requires target")?;
        let selector = parse_selector(target, Quantifier::any())?;
        let min = selector.quantifier.min;
        let max = selector.quantifier.max;
        (Some(selector), None, min, max)
    };
    let bounds = match slice {
        Some(slice) => Some(slice_bounds(class, decoded, slice, resolver)?),
        None => None,
    };
    let mut positions = Vec::new();
    for (index, insn) in decoded.insns.iter().enumerate() {
        if let Some((start, end)) = bounds {
            if index < start || index > end {
                continue;
            }
        }
        if let Insn::Invoke(op, constant, _) = insn {
            if !matches!(op, 0xb6 | 0xb7 | 0xb8 | 0xb9) {
                continue;
            }
            if let Some(opcode) = at.opcode {
                if *op as i32 != opcode {
                    continue;
                }
            }
            let (owner, name, desc_str) = resolve_method_ref(class, *constant)?;
            let (match_owner, match_name, match_desc) =
                if let Some((original_owner, original_name, original_desc)) =
                    redirects.get(&(target_name.clone(), name.clone(), desc_str.clone()))
                {
                    (
                        original_owner.as_str(),
                        original_name.as_str(),
                        original_desc.as_str(),
                    )
                } else {
                    (owner.as_str(), name.as_str(), desc_str.as_str())
                };
            let matched = if let Some(desc) = desc {
                desc_matches_ref(
                    desc,
                    &target_name,
                    match_owner,
                    match_name,
                    match_desc,
                    false,
                )
            } else {
                selector_matches_ref(
                    selector.as_ref().unwrap(),
                    match_owner,
                    match_name,
                    match_desc,
                )
            };
            if !matched {
                continue;
            }
            if point == "INVOKE_STRING" {
                let expected = at
                    .args
                    .first()
                    .ok_or("INVOKE_STRING requires args")?;
                let previous = index.checked_sub(1).and_then(|i| decoded.insns.get(i));
                let ok = match previous {
                    Some(Insn::Ldc(constant)) => match class.constants.get(*constant as usize) {
                        Some(CpEntry::String(utf8)) => class.utf8(*utf8 as usize)? == *expected,
                        _ => false,
                    },
                    _ => false,
                };
                if !ok {
                    continue;
                }
            }
            let position = if point == "INVOKE_ASSIGN" {
                index + 1
            } else {
                index
            };
            positions.push(position);
            if positions.len() >= max {
                break;
            }
        }
    }
    if positions.len() < min {
        return Err("INVOKE target matched too few".into());
    }
    if positions.is_empty() {
        return Ok(positions);
    }
    if at.ordinal >= 0 {
        let ordinal = at.ordinal as usize;
        if ordinal >= positions.len() {
            return Err(format!("INVOKE ordinal {ordinal} not found"));
        }
        positions = vec![positions[ordinal]];
    }
    Ok(positions)
}

fn find_field_positions(
    class: &ClassFile,
    decoded: &DecodedCode,
    at: &AtInfo,
    slice: Option<&SliceInfo>,
    resolver: Option<&SliceResolver>,
) -> Result<Vec<usize>, String> {
    let target_name = class.this_name()?;
    let (selector, desc, min, max) = if let Some(desc) = &at.desc {
        (None, Some(desc), desc.min, desc.max)
    } else {
        let target = at.target.as_deref().ok_or("FIELD point requires target")?;
        let selector = parse_selector(target, Quantifier::any())?;
        let min = selector.quantifier.min;
        let max = selector.quantifier.max;
        (Some(selector), None, min, max)
    };
    let bounds = match slice {
        Some(slice) => Some(slice_bounds(class, decoded, slice, resolver)?),
        None => None,
    };
    let mut positions = Vec::new();
    for (index, insn) in decoded.insns.iter().enumerate() {
        if let Some((start, end)) = bounds {
            if index < start || index > end {
                continue;
            }
        }
        if let Insn::Cp(op, constant) = insn {
            if !matches!(op, 0xb2..=0xb5) {
                continue;
            }
            if let Some(opcode) = at.opcode {
                if *op as i32 != opcode {
                    continue;
                }
            }
            let (owner, name, desc_str) = resolve_field_ref(class, *constant)?;
            let matched = if let Some(desc) = desc {
                desc_matches_ref(desc, &target_name, &owner, &name, &desc_str, true)
            } else {
                selector_matches_ref(selector.as_ref().unwrap(), &owner, &name, &desc_str)
            };
            if matched {
                positions.push(index);
                if positions.len() >= max {
                    break;
                }
            }
        }
    }
    if positions.len() < min {
        return Err("FIELD target matched too few".into());
    }
    if positions.is_empty() {
        return Ok(positions);
    }
    if at.ordinal >= 0 {
        let ordinal = at.ordinal as usize;
        if ordinal >= positions.len() {
            return Err(format!("FIELD ordinal {ordinal} not found"));
        }
        positions = vec![positions[ordinal]];
    }
    Ok(positions)
}

fn parse_at_constant_info(at: &AtInfo) -> Result<ConstantInfo, String> {
    let mut info = ConstantInfo {
        null_value: false,
        int_value: None,
        float_value: None,
        long_value: None,
        double_value: None,
        string_value: None,
        class_value: None,
        ordinal: at.ordinal,
        slice: at.slice.clone(),
    };
    let mut discriminator = false;
    for arg in &at.args {
        let Some((key, value)) = arg.split_once('=') else {
            continue;
        };
        match key.trim() {
            "nullValue" => {
                info.null_value = value.trim().eq_ignore_ascii_case("true");
                discriminator |= info.null_value;
            }
            "intValue" => {
                info.int_value = Some(
                    value
                        .trim()
                        .parse::<i32>()
                        .map_err(|_| "invalid CONSTANT intValue")?,
                );
                discriminator = true;
            }
            "floatValue" => {
                info.float_value = Some(
                    value
                        .trim()
                        .parse::<f32>()
                        .map_err(|_| "invalid CONSTANT floatValue")?,
                );
                discriminator = true;
            }
            "longValue" => {
                info.long_value = Some(
                    value
                        .trim()
                        .parse::<i64>()
                        .map_err(|_| "invalid CONSTANT longValue")?,
                );
                discriminator = true;
            }
            "doubleValue" => {
                info.double_value = Some(
                    value
                        .trim()
                        .parse::<f64>()
                        .map_err(|_| "invalid CONSTANT doubleValue")?,
                );
                discriminator = true;
            }
            "stringValue" => {
                info.string_value = Some(value.to_owned());
                discriminator = true;
            }
            "classValue" => {
                let normalized = value
                    .trim()
                    .strip_prefix('L')
                    .and_then(|s| s.strip_suffix(';'))
                    .unwrap_or(value.trim())
                    .replace('.', "/");
                info.class_value = Some(normalized);
                discriminator = true;
            }
            "expandZeroConditions" | "log" => {}
            _ => {}
        }
    }
    if !discriminator {
        return Err("CONSTANT point requires a discriminator".into());
    }
    Ok(info)
}

fn constant_matches_any(kind: &ConstantKind, info: &ConstantInfo) -> bool {
    if info.null_value {
        return matches!(kind, ConstantKind::Null);
    }
    if let Some(value) = info.int_value {
        return matches!(kind, ConstantKind::Int(v) if *v == value);
    }
    if let Some(value) = info.float_value {
        return matches!(kind, ConstantKind::Float(v) if *v == value);
    }
    if let Some(value) = info.long_value {
        return matches!(kind, ConstantKind::Long(v) if *v == value);
    }
    if let Some(value) = info.double_value {
        return matches!(kind, ConstantKind::Double(v) if *v == value);
    }
    if let Some(value) = &info.string_value {
        return matches!(kind, ConstantKind::String(v) if v == value);
    }
    if let Some(value) = &info.class_value {
        return matches!(kind, ConstantKind::Class(v) if v == value);
    }
    false
}

fn find_constant_positions(
    class: &ClassFile,
    decoded: &DecodedCode,
    at: &AtInfo,
    slice: Option<&SliceInfo>,
    resolver: Option<&SliceResolver>,
) -> Result<Vec<usize>, String> {
    let info = parse_at_constant_info(at)?;
    let bounds = match slice {
        Some(slice) => Some(slice_bounds(class, decoded, slice, resolver)?),
        None => None,
    };
    let mut positions = Vec::new();
    for (index, insn) in decoded.insns.iter().enumerate() {
        if let Some((start, end)) = bounds {
            if index < start || index > end {
                continue;
            }
        }
        let Some(kind) = constant_insn(class, insn)? else {
            continue;
        };
        if constant_matches_any(&kind, &info) {
            positions.push(index);
        }
    }
    if positions.is_empty() {
        return Ok(positions);
    }
    if at.ordinal >= 0 {
        let ordinal = at.ordinal as usize;
        if ordinal >= positions.len() {
            return Err(format!("CONSTANT ordinal {ordinal} not found"));
        }
        positions = vec![positions[ordinal]];
    }
    Ok(positions)
}

fn find_jump_positions(
    class: &ClassFile,
    decoded: &DecodedCode,
    at: &AtInfo,
    slice: Option<&SliceInfo>,
    resolver: Option<&SliceResolver>,
) -> Result<Vec<usize>, String> {
    let bounds = match slice {
        Some(slice) => Some(slice_bounds(class, decoded, slice, resolver)?),
        None => None,
    };
    let mut positions = Vec::new();
    for (index, insn) in decoded.insns.iter().enumerate() {
        if let Some((start, end)) = bounds {
            if index < start || index > end {
                continue;
            }
        }
        let Insn::Branch(opcode, _) = insn else {
            continue;
        };
        if let Some(expected) = at.opcode {
            if *opcode as i32 != expected {
                continue;
            }
        }
        positions.push(index);
    }
    if positions.is_empty() {
        return Ok(positions);
    }
    if at.ordinal >= 0 {
        let ordinal = at.ordinal as usize;
        if ordinal >= positions.len() {
            return Err(format!("JUMP ordinal {ordinal} not found"));
        }
        positions = vec![positions[ordinal]];
    }
    Ok(positions)
}


#[derive(Clone, Debug, PartialEq)]
enum ExprToken {
    Ident(String),
    Int(i64),
    Float(f64),
    Str(String),
    Punct(String),
    Eof,
}

fn tokenize_expression(input: &str) -> Result<Vec<ExprToken>, String> {
    let bytes = input.as_bytes();
    let mut i = 0usize;
    let mut out = Vec::new();
    while i < bytes.len() {
        let c = bytes[i] as char;
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c == '\'' {
            i += 1;
            let mut text = String::new();
            let mut closed = false;
            while i < bytes.len() {
                let ch = bytes[i] as char;
                if ch == '\\' && i + 1 < bytes.len() {
                    let next = bytes[i + 1] as char;
                    text.push(match next {
                        'n' => '\n',
                        't' => '\t',
                        'r' => '\r',
                        '\\' => '\\',
                        '\'' => '\'',
                        other => other,
                    });
                    i += 2;
                } else if ch == '\'' {
                    i += 1;
                    closed = true;
                    break;
                } else {
                    text.push(ch);
                    i += 1;
                }
            }
            if !closed {
                return Err("unterminated string in expression".into());
            }
            out.push(ExprToken::Str(text));
            continue;
        }
        if c.is_ascii_digit() {
            let start = i;
            if c == '0' && i + 1 < bytes.len() && matches!(bytes[i + 1], b'x' | b'X') {
                i += 2;
                let hex_start = i;
                while i < bytes.len() && (bytes[i] as char).is_ascii_hexdigit() {
                    i += 1;
                }
                let value = i64::from_str_radix(&input[hex_start..i], 16)
                    .map_err(|_| "invalid hex literal in expression")?;
                out.push(ExprToken::Int(value));
            } else {
                while i < bytes.len() && (bytes[i] as char).is_ascii_digit() {
                    i += 1;
                }
                if i < bytes.len() && bytes[i] == b'.' {
                    i += 1;
                    while i < bytes.len() && (bytes[i] as char).is_ascii_digit() {
                        i += 1;
                    }
                    let value = input[start..i]
                        .parse::<f64>()
                        .map_err(|_| "invalid float literal in expression")?;
                    out.push(ExprToken::Float(value));
                } else {
                    let value = input[start..i]
                        .parse::<i64>()
                        .map_err(|_| "invalid int literal in expression")?;
                    out.push(ExprToken::Int(value));
                }
            }
            continue;
        }
        if c.is_ascii_alphabetic() || c == '_' {
            let start = i;
            i += 1;
            while i < bytes.len()
                && ((bytes[i] as char).is_ascii_alphanumeric() || bytes[i] == b'_')
            {
                i += 1;
            }
            out.push(ExprToken::Ident(input[start..i].to_owned()));
            continue;
        }
        let rest = &input[i..];
        let mut matched = None;
        for op in [">>>", "<<", ">>", "<=", ">=", "==", "!=", "::", "++", "--"] {
            if rest.starts_with(op) {
                matched = Some(op);
                break;
            }
        }
        if let Some(op) = matched {
            out.push(ExprToken::Punct(op.to_owned()));
            i += op.len();
            continue;
        }
        if "?@.,()[]{}+-*/%~<>=&^|:".contains(c) {
            out.push(ExprToken::Punct(c.to_string()));
            i += 1;
            continue;
        }
        return Err(format!("unexpected character '{c}' in expression"));
    }
    out.push(ExprToken::Eof);
    Ok(out)
}

#[derive(Clone, Debug)]
enum Expr {
    Wildcard,
    This,
    Int(i64),
    Float(f64),
    String(String),
    Bool(bool),
    Null,
    Identifier(String),
    ClassConstant(String),
    MemberAccess {
        receiver: Box<Expr>,
        name: String,
    },
    MethodCall {
        receiver: Box<Expr>,
        name: String,
        args: Vec<Expr>,
    },
    StaticMethodCall {
        name: String,
        args: Vec<Expr>,
    },
    SuperCall {
        name: String,
        args: Vec<Expr>,
    },
    Instantiation {
        type_name: String,
        args: Vec<Expr>,
    },
    Return(Box<Expr>),
    Throw(Box<Expr>),
    MemberAssignment {
        receiver: Box<Expr>,
        name: String,
        value: Box<Expr>,
    },
    IdentifierAssignment {
        name: String,
        value: Box<Expr>,
    },
    ArrayAccess {
        array: Box<Expr>,
        index: Box<Expr>,
    },
    ArrayStore {
        array: Box<Expr>,
        index: Box<Expr>,
        value: Box<Expr>,
    },
    Binary {
        op: String,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    Comparison {
        op: String,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    ArrayCreation {
        type_name: String,
        dims: Vec<Option<Expr>>,
        init: Option<Vec<Expr>>,
    },
    MethodReference {
        receiver: Option<Box<Expr>>,
        name: String,
    },
    ConstructorReference {
        type_name: String,
    },
    Unary {
        op: String,
        expr: Box<Expr>,
    },
    Cast {
        type_name: String,
        expr: Box<Expr>,
    },
    Instanceof {
        expr: Box<Expr>,
        type_name: String,
    },
    Capturing(Box<Expr>),
}

struct ExprParser {
    tokens: Vec<ExprToken>,
    pos: usize,
    explicit_capture: bool,
}

impl ExprParser {
    fn peek(&self) -> &ExprToken {
        self.tokens.get(self.pos).unwrap_or(&ExprToken::Eof)
    }

    fn next(&mut self) -> ExprToken {
        let token = self.peek().clone();
        if !matches!(token, ExprToken::Eof) {
            self.pos += 1;
        }
        token
    }

    fn eat_punct(&mut self, punct: &str) -> bool {
        if matches!(self.peek(), ExprToken::Punct(value) if value == punct) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn expect_punct(&mut self, punct: &str) -> Result<(), String> {
        if self.eat_punct(punct) {
            Ok(())
        } else {
            Err(format!("expected '{punct}' in expression"))
        }
    }

    fn eat_ident(&mut self, ident: &str) -> bool {
        if matches!(self.peek(), ExprToken::Ident(value) if value == ident) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn parse_statement(&mut self) -> Result<Expr, String> {
        if self.eat_ident("return") {
            let value = self.parse_expr()?;
            return Ok(Expr::Return(Box::new(value)));
        }
        if self.eat_ident("throw") {
            let value = self.parse_expr()?;
            return Ok(Expr::Throw(Box::new(value)));
        }
        let left = self.parse_expr()?;
        if self.eat_punct("=") {
            let value = self.parse_expr()?;
            return match left {
                Expr::MemberAccess { receiver, name } => Ok(Expr::MemberAssignment {
                    receiver,
                    name,
                    value: Box::new(value),
                }),
                Expr::Identifier(name) => Ok(Expr::IdentifierAssignment {
                    name,
                    value: Box::new(value),
                }),
                Expr::ArrayAccess { array, index } => Ok(Expr::ArrayStore {
                    array,
                    index,
                    value: Box::new(value),
                }),
                _ => Err("invalid assignment target in expression".into()),
            };
        }
        Ok(left)
    }

    fn parse_expr(&mut self) -> Result<Expr, String> {
        self.parse_binary(0)
    }

    fn parse_binary(&mut self, min_prec: usize) -> Result<Expr, String> {
        let mut left = self.parse_unary()?;
        loop {
            if matches!(self.peek(), ExprToken::Ident(value) if value == "instanceof") {
                if 7 < min_prec {
                    break;
                }
                self.next();
                let type_name = self.parse_type_name()?;
                left = Expr::Instanceof {
                    expr: Box::new(left),
                    type_name,
                };
                continue;
            }
            let op = match self.peek() {
                ExprToken::Punct(value) => value.clone(),
                _ => break,
            };
            let Some((prec, right_assoc)) = expr_binary_prec(&op) else {
                break;
            };
            if prec < min_prec {
                break;
            }
            self.next();
            let next_min = if right_assoc { prec } else { prec + 1 };
            let right = self.parse_binary(next_min)?;
            left = if matches!(op.as_str(), "==" | "!=" | "<" | "<=" | ">" | ">=") {
                Expr::Comparison {
                    op,
                    left: Box::new(left),
                    right: Box::new(right),
                }
            } else {
                Expr::Binary {
                    op,
                    left: Box::new(left),
                    right: Box::new(right),
                }
            };
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<Expr, String> {
        if self.eat_punct("::") {
            let name = self.parse_member_identifier()?;
            return Ok(Expr::MethodReference {
                receiver: None,
                name,
            });
        }
        if self.eat_punct("-") {
            let expr = self.parse_unary()?;
            return Ok(Expr::Unary {
                op: "-".into(),
                expr: Box::new(expr),
            });
        }
        if self.eat_punct("~") {
            let expr = self.parse_unary()?;
            return Ok(Expr::Unary {
                op: "~".into(),
                expr: Box::new(expr),
            });
        }
        if self.eat_punct("@") {
            self.explicit_capture = true;
            let expr = if self.eat_punct("(") {
                let expr = self.parse_expr()?;
                self.expect_punct(")")?;
                expr
            } else {
                self.parse_unary()?
            };
            return Ok(Expr::Capturing(Box::new(expr)));
        }
        if self.eat_ident("new") {
            return self.parse_new();
        }
        self.parse_postfix()
    }

    fn parse_new(&mut self) -> Result<Expr, String> {
        let type_name = self.parse_base_type_name()?;
        if self.eat_punct("[") {
            let mut dims = Vec::new();
            let mut init = None;
            loop {
                if self.eat_punct("]") {
                    dims.push(None);
                } else {
                    let dim = self.parse_expr()?;
                    self.expect_punct("]")?;
                    dims.push(Some(dim));
                }
                if self.eat_punct("[") {
                    continue;
                }
                break;
            }
            if self.eat_punct("{") {
                let mut values = Vec::new();
                if !self.eat_punct("}") {
                    loop {
                        values.push(self.parse_expr()?);
                        if self.eat_punct(",") {
                            continue;
                        }
                        self.expect_punct("}")?;
                        break;
                    }
                }
                init = Some(values);
            }
            return Ok(Expr::ArrayCreation {
                type_name,
                dims,
                init,
            });
        }
        let args = self.parse_args()?;
        Ok(Expr::Instantiation { type_name, args })
    }

    fn parse_base_type_name(&mut self) -> Result<String, String> {
        let mut name = match self.next() {
            ExprToken::Ident(value) => value,
            _ => return Err("expected type name in expression".into()),
        };
        while self.eat_punct(".") {
            match self.next() {
                ExprToken::Ident(value) => {
                    name.push('.');
                    name.push_str(&value);
                }
                _ => return Err("invalid type name in expression".into()),
            }
        }
        Ok(name)
    }

    fn parse_type_name(&mut self) -> Result<String, String> {
        let mut name = self.parse_base_type_name()?;
        while self.eat_punct("[") {
            self.expect_punct("]")?;
            name.push_str("[]");
        }
        Ok(name)
    }

    fn parse_member_identifier(&mut self) -> Result<String, String> {
        match self.next() {
            ExprToken::Ident(value) => Ok(value),
            ExprToken::Punct(value) if value == "?" => Ok("?".into()),
            _ => Err("expected member name in expression".into()),
        }
    }

    fn parse_postfix(&mut self) -> Result<Expr, String> {
        let mut expr = self.parse_primary()?;
        loop {
            if self.eat_punct(".") {
                let name = match self.next() {
                    ExprToken::Ident(value) => value,
                    _ => return Err("expected member name in expression".into()),
                };
                if name == "class" {
                    let type_name = expr_type_name(&expr)
                        .ok_or("invalid class literal in expression")?;
                    expr = Expr::ClassConstant(type_name);
                    continue;
                }
                if matches!(self.peek(), ExprToken::Punct(value) if value == "(") {
                    let args = self.parse_args()?;
                    if matches!(&expr, Expr::Identifier(value) if value == "super") {
                        expr = Expr::SuperCall { name, args };
                    } else {
                        expr = Expr::MethodCall {
                            receiver: Box::new(expr),
                            name,
                            args,
                        };
                    }
                } else {
                    expr = Expr::MemberAccess {
                        receiver: Box::new(expr),
                        name,
                    };
                }
                continue;
            }
            if matches!(self.peek(), ExprToken::Punct(value) if value == "(") {
                let args = self.parse_args()?;
                match expr {
                    Expr::Identifier(name) => {
                        expr = Expr::StaticMethodCall { name, args };
                    }
                    _ => return Err("unsupported call expression".into()),
                }
                continue;
            }
            if self.eat_punct("[") {
                let index = self.parse_expr()?;
                self.expect_punct("]")?;
                expr = Expr::ArrayAccess {
                    array: Box::new(expr),
                    index: Box::new(index),
                };
                continue;
            }
            if self.eat_punct("::") {
                if self.eat_ident("new") {
                    let type_name = expr_type_name(&expr)
                        .ok_or("invalid constructor reference in expression")?;
                    expr = Expr::ConstructorReference { type_name };
                } else {
                    let name = self.parse_member_identifier()?;
                    expr = Expr::MethodReference {
                        receiver: Some(Box::new(expr)),
                        name,
                    };
                }
                continue;
            }
            break;
        }
        Ok(expr)
    }

    fn parse_primary(&mut self) -> Result<Expr, String> {
        match self.next() {
            ExprToken::Punct(value) if value == "?" => Ok(Expr::Wildcard),
            ExprToken::Punct(value) if value == "(" => {
                let inner = self.parse_expr()?;
                self.expect_punct(")")?;
                if let Some(type_name) = expr_type_name(&inner) {
                    if looks_like_type_name(&type_name) && self.starts_expression() {
                        let expr = self.parse_unary()?;
                        return Ok(Expr::Cast {
                            type_name,
                            expr: Box::new(expr),
                        });
                    }
                }
                Ok(inner)
            }
            ExprToken::Ident(value) if value == "this" => Ok(Expr::This),
            ExprToken::Ident(value) if value == "super" => Ok(Expr::Identifier(value)),
            ExprToken::Ident(value) if value == "null" => Ok(Expr::Null),
            ExprToken::Ident(value) if value == "true" => Ok(Expr::Bool(true)),
            ExprToken::Ident(value) if value == "false" => Ok(Expr::Bool(false)),
            ExprToken::Ident(value) => Ok(Expr::Identifier(value)),
            ExprToken::Int(value) => Ok(Expr::Int(value)),
            ExprToken::Float(value) => Ok(Expr::Float(value)),
            ExprToken::Str(value) => Ok(Expr::String(value)),
            _ => Err("unexpected token in expression".into()),
        }
    }

    fn starts_expression(&self) -> bool {
        match self.peek() {
            ExprToken::Ident(_)
            | ExprToken::Int(_)
            | ExprToken::Float(_)
            | ExprToken::Str(_) => true,
            ExprToken::Punct(value) => matches!(
                value.as_str(),
                "?" | "@" | "(" | "-" | "~" | "::"
            ),
            ExprToken::Eof => false,
        }
    }

    fn parse_args(&mut self) -> Result<Vec<Expr>, String> {
        self.expect_punct("(")?;
        let mut args = Vec::new();
        if self.eat_punct(")") {
            return Ok(args);
        }
        loop {
            args.push(self.parse_expr()?);
            if self.eat_punct(",") {
                continue;
            }
            self.expect_punct(")")?;
            break;
        }
        Ok(args)
    }
}

fn expr_binary_prec(op: &str) -> Option<(usize, bool)> {
    Some(match op {
        "*" | "/" | "%" => (10, false),
        "+" | "-" => (9, false),
        "<<" | ">>" | ">>>" => (8, false),
        "<" | "<=" | ">" | ">=" => (7, false),
        "==" | "!=" => (6, false),
        "&" => (5, false),
        "^" => (4, false),
        "|" => (3, false),
        _ => return None,
    })
}

fn expr_type_name(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Identifier(name) => Some(name.clone()),
        Expr::MemberAccess { receiver, name } => {
            let mut base = expr_type_name(receiver)?;
            base.push('.');
            base.push_str(name);
            Some(base)
        }
        _ => None,
    }
}

fn looks_like_type_name(name: &str) -> bool {
    let base = name.trim_end_matches("[]");
    matches!(
        base,
        "byte" | "char" | "double" | "float" | "int" | "long" | "short" | "boolean"
    ) || base
        .chars()
        .next()
        .map(|c| c.is_ascii_uppercase())
        .unwrap_or(false)
}

fn expr_contains_comparison(expr: &Expr) -> bool {
    match expr {
        Expr::Comparison { .. } => true,
        Expr::Capturing(inner) => expr_contains_comparison(inner),
        Expr::MemberAccess { receiver, .. } => expr_contains_comparison(receiver),
        Expr::MethodCall { receiver, args, .. } => {
            expr_contains_comparison(receiver) || args.iter().any(expr_contains_comparison)
        }
        Expr::StaticMethodCall { args, .. } | Expr::SuperCall { args, .. } => {
            args.iter().any(expr_contains_comparison)
        }
        Expr::Instantiation { args, .. } => args.iter().any(expr_contains_comparison),
        Expr::Return(value) | Expr::Throw(value) | Expr::Unary { expr: value, .. } => {
            expr_contains_comparison(value)
        }
        Expr::MemberAssignment { receiver, value, .. } => {
            expr_contains_comparison(receiver) || expr_contains_comparison(value)
        }
        Expr::IdentifierAssignment { value, .. } => expr_contains_comparison(value),
        Expr::ArrayAccess { array, index } => {
            expr_contains_comparison(array) || expr_contains_comparison(index)
        }
        Expr::ArrayStore { array, index, value } => {
            expr_contains_comparison(array)
                || expr_contains_comparison(index)
                || expr_contains_comparison(value)
        }
        Expr::Binary { left, right, .. } => {
            expr_contains_comparison(left) || expr_contains_comparison(right)
        }
        Expr::Cast { expr, .. } | Expr::Instanceof { expr, .. } => expr_contains_comparison(expr),
        Expr::ArrayCreation { dims, init, .. } => {
            dims.iter()
                .flatten()
                .any(expr_contains_comparison)
                || init
                    .as_ref()
                    .is_some_and(|values| values.iter().any(expr_contains_comparison))
        }
        Expr::MethodReference { receiver, .. } => receiver
            .as_ref()
            .is_some_and(|receiver| expr_contains_comparison(receiver)),
        Expr::Wildcard
        | Expr::This
        | Expr::Int(_)
        | Expr::Float(_)
        | Expr::String(_)
        | Expr::Bool(_)
        | Expr::Null
        | Expr::Identifier(_)
        | Expr::ClassConstant(_)
        | Expr::ConstructorReference { .. } => false,
    }
}

fn expr_comparison_children(expr: &Expr) -> bool {
    match expr {
        Expr::Comparison { left, right, .. } => {
            expr_contains_comparison(left) || expr_contains_comparison(right)
        }
        _ => false,
    }
}

fn validate_expression_comparisons(expr: &Expr) -> Result<(), String> {
    let root = match expr {
        Expr::Capturing(inner) => inner.as_ref(),
        other => other,
    };
    if matches!(root, Expr::Comparison { .. }) {
        if expr_comparison_children(root) {
            return Err("comparisons must be top-level in expression".into());
        }
        Ok(())
    } else if expr_contains_comparison(root) {
        Err("comparisons must be top-level in expression".into())
    } else {
        Ok(())
    }
}

fn parse_expression_string(input: &str) -> Result<Expr, String> {
    let tokens = tokenize_expression(input)?;
    let mut parser = ExprParser {
        tokens,
        pos: 0,
        explicit_capture: false,
    };
    let expr = parser.parse_statement()?;
    if !matches!(parser.peek(), ExprToken::Eof) {
        return Err("trailing tokens in expression".into());
    }
    validate_expression_comparisons(&expr)?;
    if parser.explicit_capture {
        Ok(expr)
    } else {
        Ok(Expr::Capturing(Box::new(expr)))
    }
}

struct ExprFlow {
    inputs: Vec<Vec<Option<usize>>>,
    input_types: Vec<Vec<Option<String>>>,
    types: Vec<Option<String>>,
}

fn pop_expr_stack(
    stack: &mut Vec<(Option<usize>, Option<String>)>,
    count: usize,
) -> (Vec<Option<usize>>, Vec<Option<String>>) {
    let take = count.min(stack.len());
    let start = stack.len() - take;
    let popped = stack.split_off(start);
    let mut sources = vec![None; count - take];
    let mut types = vec![None; count - take];
    for (source, ty) in popped {
        sources.push(source);
        types.push(ty);
    }
    (sources, types)
}

fn constant_pool_type(class: &ClassFile, index: u16) -> Option<String> {
    Some(match class.constants.get(index as usize)? {
        CpEntry::Integer(_) => "I".into(),
        CpEntry::Float(_) => "F".into(),
        CpEntry::Long(_) => "J".into(),
        CpEntry::Double(_) => "D".into(),
        CpEntry::String(_) => "Ljava/lang/String;".into(),
        CpEntry::Class(_) => "Ljava/lang/Class;".into(),
        CpEntry::MethodType(_) => "Ljava/lang/invoke/MethodType;".into(),
        CpEntry::MethodHandle(_, _) => "Ljava/lang/invoke/MethodHandle;".into(),
        CpEntry::Dynamic(_, nat) => name_and_type(class, *nat).ok()?.1,
        _ => return None,
    })
}

fn invokedynamic_call_desc(class: &ClassFile, constant: u16) -> Result<Option<String>, String> {
    match class.constants.get(constant as usize) {
        Some(CpEntry::InvokeDynamic(_, nat)) => Ok(Some(name_and_type(class, *nat)?.1)),
        _ => Ok(None),
    }
}

fn newarray_type(atype: u8) -> Option<&'static str> {
    Some(match atype {
        4 => "[Z",
        5 => "[C",
        6 => "[F",
        7 => "[D",
        8 => "[B",
        9 => "[S",
        10 => "[I",
        11 => "[J",
        _ => return None,
    })
}

fn array_element_type(ty: &str) -> Option<String> {
    let inner = ty.strip_prefix('[')?;
    if inner.is_empty() {
        return None;
    }
    Some(inner.to_owned())
}

fn local_default_type(opcode: u8) -> &'static str {
    match opcode {
        0x15 | 0x36 => "I",
        0x16 | 0x37 => "J",
        0x17 | 0x38 => "F",
        0x18 | 0x39 => "D",
        _ => "Ljava/lang/Object;",
    }
}

fn build_expr_flow(
    class: &ClassFile,
    target_method: &Method,
    decoded: &DecodedCode,
) -> Result<ExprFlow, String> {
    let mut targets = HashSet::new();
    for insn in &decoded.insns {
        match insn {
            Insn::Branch(_, target) => {
                targets.insert(*target);
            }
            Insn::TableSwitch {
                default, targets: list, ..
            } => {
                targets.insert(*default);
                for target in list {
                    targets.insert(*target);
                }
            }
            Insn::LookupSwitch { default, pairs } => {
                targets.insert(*default);
                for (_, target) in pairs {
                    targets.insert(*target);
                }
            }
            _ => {}
        }
    }
    let target_name = class.this_name()?;
    let target_sig = parse_method_desc(&target_method.descriptor)?;
    let target_static = target_method.access & 0x0008 != 0;
    let mut local_types: HashMap<u16, Option<String>> = HashMap::new();
    let mut slot = if target_static { 0u16 } else { 1u16 };
    if !target_static {
        local_types.insert(0, Some(format!("L{target_name};")));
    }
    for arg in &target_sig.args {
        local_types.insert(slot, Some(arg.clone()));
        slot += type_width(arg) as u16;
    }
    let mut stack: Vec<(Option<usize>, Option<String>)> = Vec::new();
    let mut inputs = Vec::with_capacity(decoded.insns.len());
    let mut input_types = Vec::with_capacity(decoded.insns.len());
    let mut types = Vec::with_capacity(decoded.insns.len());
    for (idx, insn) in decoded.insns.iter().enumerate() {
        if targets.contains(&idx) {
            stack.clear();
        }
        let mut popped = Vec::new();
        let mut popped_types = Vec::new();
        let mut result_type: Option<String> = None;
        let mut push_result = false;
        match insn {
            Insn::Op(op) => match *op {
                0x01 => {
                    result_type = Some("Ljava/lang/Object;".into());
                    push_result = true;
                }
                0x02..=0x08 => {
                    result_type = Some("I".into());
                    push_result = true;
                }
                0x09..=0x0a => {
                    result_type = Some("J".into());
                    push_result = true;
                }
                0x0b..=0x0d => {
                    result_type = Some("F".into());
                    push_result = true;
                }
                0x0e..=0x0f => {
                    result_type = Some("D".into());
                    push_result = true;
                }
                0x1a..=0x2d => {
                    let (local_slot, default_ty) = if *op <= 0x1d {
                        (*op - 0x1a, "I")
                    } else if *op <= 0x21 {
                        (*op - 0x1e, "J")
                    } else if *op <= 0x25 {
                        (*op - 0x22, "F")
                    } else if *op <= 0x29 {
                        (*op - 0x26, "D")
                    } else {
                        (*op - 0x2a, "Ljava/lang/Object;")
                    };
                    result_type = local_types
                        .get(&(local_slot as u16))
                        .cloned()
                        .flatten()
                        .or_else(|| Some(default_ty.to_owned()));
                    push_result = true;
                }
                0x2e..=0x35 => {
                    let (sources, tys) = pop_expr_stack(&mut stack, 2);
                    popped = sources;
                    popped_types = tys;
                    let array_ty = popped_types.first().and_then(|ty| ty.as_deref());
                    result_type = Some(match *op {
                        0x2e => "I".into(),
                        0x2f => "J".into(),
                        0x30 => "F".into(),
                        0x31 => "D".into(),
                        0x32 => array_ty
                            .and_then(array_element_type)
                            .unwrap_or_else(|| "Ljava/lang/Object;".into()),
                        0x33 => {
                            if array_ty == Some("[Z") {
                                "Z".into()
                            } else {
                                "B".into()
                            }
                        }
                        0x34 => "C".into(),
                        0x35 => "S".into(),
                        _ => "I".into(),
                    });
                    push_result = true;
                }
                0x3b..=0x4e => {
                    let (sources, tys) = pop_expr_stack(&mut stack, 1);
                    popped = sources;
                    popped_types = tys;
                    let (local_slot, default_ty) = if *op <= 0x3e {
                        (*op - 0x3b, "I")
                    } else if *op <= 0x42 {
                        (*op - 0x3f, "J")
                    } else if *op <= 0x46 {
                        (*op - 0x43, "F")
                    } else if *op <= 0x4a {
                        (*op - 0x47, "D")
                    } else {
                        (*op - 0x4b, "Ljava/lang/Object;")
                    };
                    let ty = popped_types
                        .first()
                        .cloned()
                        .flatten()
                        .unwrap_or_else(|| default_ty.to_owned());
                    local_types.insert(local_slot as u16, Some(ty));
                }
                0x4f..=0x56 => {
                    let (sources, tys) = pop_expr_stack(&mut stack, 3);
                    popped = sources;
                    popped_types = tys;
                }
                0x57 => {
                    let (sources, tys) = pop_expr_stack(&mut stack, 1);
                    popped = sources;
                    popped_types = tys;
                }
                0x58 => {
                    let (sources, tys) = pop_expr_stack(&mut stack, 2);
                    popped = sources;
                    popped_types = tys;
                }
                0x59 => {
                    if let Some(top) = stack.last().cloned() {
                        stack.push(top);
                    }
                }
                0x5a => {
                    let (sources, tys) = pop_expr_stack(&mut stack, 2);
                    popped = sources;
                    popped_types = tys;
                    if popped.len() == 2 {
                        let a = (popped[0], popped_types[0].clone());
                        let b = (popped[1], popped_types[1].clone());
                        stack.push(b.clone());
                        stack.push(a);
                        stack.push(b);
                    }
                }
                0x5b => {
                    let (sources, tys) = pop_expr_stack(&mut stack, 3);
                    popped = sources;
                    popped_types = tys;
                    if popped.len() == 3 {
                        let a = (popped[0], popped_types[0].clone());
                        let b = (popped[1], popped_types[1].clone());
                        let c = (popped[2], popped_types[2].clone());
                        stack.push(c.clone());
                        stack.push(a);
                        stack.push(b);
                        stack.push(c);
                    }
                }
                0x5c => {
                    let (sources, tys) = pop_expr_stack(&mut stack, 2);
                    popped = sources;
                    popped_types = tys;
                    if popped.len() == 2 {
                        let a = (popped[0], popped_types[0].clone());
                        let b = (popped[1], popped_types[1].clone());
                        stack.push(a.clone());
                        stack.push(b.clone());
                        stack.push(a);
                        stack.push(b);
                    }
                }
                0x5d => {
                    let (sources, tys) = pop_expr_stack(&mut stack, 3);
                    popped = sources;
                    popped_types = tys;
                    if popped.len() == 3 {
                        let a = (popped[0], popped_types[0].clone());
                        let b = (popped[1], popped_types[1].clone());
                        let c = (popped[2], popped_types[2].clone());
                        stack.push(b.clone());
                        stack.push(c.clone());
                        stack.push(a);
                        stack.push(b);
                        stack.push(c);
                    }
                }
                0x5e => {
                    let (sources, tys) = pop_expr_stack(&mut stack, 4);
                    popped = sources;
                    popped_types = tys;
                    if popped.len() == 4 {
                        let a = (popped[0], popped_types[0].clone());
                        let b = (popped[1], popped_types[1].clone());
                        let c = (popped[2], popped_types[2].clone());
                        let d = (popped[3], popped_types[3].clone());
                        stack.push(c.clone());
                        stack.push(d.clone());
                        stack.push(a);
                        stack.push(b);
                        stack.push(c);
                        stack.push(d);
                    }
                }
                0x5f => {
                    let (sources, tys) = pop_expr_stack(&mut stack, 2);
                    popped = sources;
                    popped_types = tys;
                    if popped.len() == 2 {
                        let a = (popped[0], popped_types[0].clone());
                        let b = (popped[1], popped_types[1].clone());
                        stack.push(b);
                        stack.push(a);
                    }
                }
                0x60..=0x73 => {
                    let (sources, tys) = pop_expr_stack(&mut stack, 2);
                    popped = sources;
                    popped_types = tys;
                    result_type = Some(
                        match (*op - 0x60) % 4 {
                            0 => "I",
                            1 => "J",
                            2 => "F",
                            _ => "D",
                        }
                        .into(),
                    );
                    push_result = true;
                }
                0x74..=0x77 => {
                    let (sources, tys) = pop_expr_stack(&mut stack, 1);
                    popped = sources;
                    popped_types = tys;
                    result_type = Some(
                        match *op {
                            0x74 => "I",
                            0x75 => "J",
                            0x76 => "F",
                            _ => "D",
                        }
                        .into(),
                    );
                    push_result = true;
                }
                0x78..=0x7d => {
                    let (sources, tys) = pop_expr_stack(&mut stack, 2);
                    popped = sources;
                    popped_types = tys;
                    result_type = Some(if (*op - 0x78) % 2 == 0 { "I" } else { "J" }.into());
                    push_result = true;
                }
                0x7e..=0x83 => {
                    let (sources, tys) = pop_expr_stack(&mut stack, 2);
                    popped = sources;
                    popped_types = tys;
                    result_type = Some(if (*op - 0x7e) % 2 == 0 { "I" } else { "J" }.into());
                    push_result = true;
                }
                0x85..=0x93 => {
                    let (sources, tys) = pop_expr_stack(&mut stack, 1);
                    popped = sources;
                    popped_types = tys;
                    result_type = Some(
                        match *op {
                            0x85 => "J",
                            0x86 => "F",
                            0x87 => "D",
                            0x88 => "I",
                            0x89 => "F",
                            0x8a => "D",
                            0x8b => "I",
                            0x8c => "J",
                            0x8d => "D",
                            0x8e => "I",
                            0x8f => "J",
                            0x90 => "F",
                            0x91 => "B",
                            0x92 => "C",
                            _ => "S",
                        }
                        .into(),
                    );
                    push_result = true;
                }
                0x94..=0x98 => {
                    let (sources, tys) = pop_expr_stack(&mut stack, 2);
                    popped = sources;
                    popped_types = tys;
                    result_type = Some("I".into());
                    push_result = true;
                }
                0x99..=0x9e => {
                    let (sources, tys) = pop_expr_stack(&mut stack, 1);
                    popped = sources;
                    popped_types = tys;
                }
                0x9f..=0xa6 => {
                    let (sources, tys) = pop_expr_stack(&mut stack, 2);
                    popped = sources;
                    popped_types = tys;
                }
                0xa7..=0xab => {}
                0xac..=0xb0 => {
                    let (sources, tys) = pop_expr_stack(&mut stack, 1);
                    popped = sources;
                    popped_types = tys;
                }
                0xb1 => {}
                0xbe => {
                    let (sources, tys) = pop_expr_stack(&mut stack, 1);
                    popped = sources;
                    popped_types = tys;
                    result_type = Some("I".into());
                    push_result = true;
                }
                0xbf | 0xc2 | 0xc3 => {
                    let (sources, tys) = pop_expr_stack(&mut stack, 1);
                    popped = sources;
                    popped_types = tys;
                }
                _ => {}
            },
            Insn::Byte(0x10, _) | Insn::Short(0x11, _) => {
                result_type = Some("I".into());
                push_result = true;
            }
            Insn::Ldc(index) | Insn::Ldc2W(index) => {
                result_type = constant_pool_type(class, *index);
                push_result = true;
            }
            Insn::Byte(0xbc, atype) => {
                let (sources, tys) = pop_expr_stack(&mut stack, 1);
                popped = sources;
                popped_types = tys;
                result_type = newarray_type(*atype).map(str::to_owned);
                push_result = true;
            }
            Insn::Local(op, local_slot) => {
                if (0x15..=0x19).contains(op) {
                    result_type = local_types
                        .get(local_slot)
                        .cloned()
                        .flatten()
                        .or_else(|| Some(local_default_type(*op).to_owned()));
                    push_result = true;
                } else if (0x36..=0x3a).contains(op) {
                    let (sources, tys) = pop_expr_stack(&mut stack, 1);
                    popped = sources;
                    popped_types = tys;
                    let ty = popped_types
                        .first()
                        .cloned()
                        .flatten()
                        .unwrap_or_else(|| local_default_type(*op).to_owned());
                    local_types.insert(*local_slot, Some(ty));
                }
            }
            Insn::Iinc(_, _) => {}
            Insn::Branch(op, _) => {
                if (0x99..=0x9e).contains(op) || matches!(op, 0xc6 | 0xc7) {
                    let (sources, tys) = pop_expr_stack(&mut stack, 1);
                    popped = sources;
                    popped_types = tys;
                } else if (0x9f..=0xa6).contains(op) {
                    let (sources, tys) = pop_expr_stack(&mut stack, 2);
                    popped = sources;
                    popped_types = tys;
                }
            }
            Insn::TableSwitch { .. } | Insn::LookupSwitch { .. } => {
                let (sources, tys) = pop_expr_stack(&mut stack, 1);
                popped = sources;
                popped_types = tys;
            }
            Insn::Invoke(op, constant, _) => {
                if *op == 0xba {
                    if let Some(desc) = invokedynamic_call_desc(class, *constant)? {
                        let sig = parse_method_desc(&desc)?;
                        let (sources, tys) = pop_expr_stack(&mut stack, sig.args.len());
                        popped = sources;
                        popped_types = tys;
                        if sig.ret != "V" {
                            result_type = Some(sig.ret);
                            push_result = true;
                        }
                    } else {
                        result_type = Some("Ljava/lang/Object;".into());
                        push_result = true;
                    }
                } else {
                    let (_, _, desc) = resolve_method_ref(class, *constant)?;
                    let sig = parse_method_desc(&desc)?;
                    let count = sig.args.len() + usize::from(*op != 0xb8);
                    let (sources, tys) = pop_expr_stack(&mut stack, count);
                    popped = sources;
                    popped_types = tys;
                    if sig.ret != "V" {
                        result_type = Some(sig.ret);
                        push_result = true;
                    }
                }
            }
            Insn::Cp(op, constant) => match *op {
                0xb2 => {
                    let (_, _, desc) = resolve_field_ref(class, *constant)?;
                    result_type = Some(desc);
                    push_result = true;
                }
                0xb3 => {
                    let (sources, tys) = pop_expr_stack(&mut stack, 1);
                    popped = sources;
                    popped_types = tys;
                }
                0xb4 => {
                    let (sources, tys) = pop_expr_stack(&mut stack, 1);
                    popped = sources;
                    popped_types = tys;
                    let (_, _, desc) = resolve_field_ref(class, *constant)?;
                    result_type = Some(desc);
                    push_result = true;
                }
                0xb5 => {
                    let (sources, tys) = pop_expr_stack(&mut stack, 2);
                    popped = sources;
                    popped_types = tys;
                }
                0xbb => {
                    let owner = class.class_name(*constant as usize)?;
                    result_type = Some(format!("L{owner};"));
                    push_result = true;
                }
                0xbd => {
                    let (sources, tys) = pop_expr_stack(&mut stack, 1);
                    popped = sources;
                    popped_types = tys;
                    let owner = class.class_name(*constant as usize)?;
                    result_type = Some(if owner.starts_with('[') {
                        format!("[{owner}")
                    } else {
                        format!("[L{owner};")
                    });
                    push_result = true;
                }
                0xc0 => {
                    let (sources, tys) = pop_expr_stack(&mut stack, 1);
                    popped = sources;
                    popped_types = tys;
                    let owner = class.class_name(*constant as usize)?;
                    result_type = Some(if owner.starts_with('[') {
                        owner
                    } else {
                        format!("L{owner};")
                    });
                    push_result = true;
                }
                0xc1 => {
                    let (sources, tys) = pop_expr_stack(&mut stack, 1);
                    popped = sources;
                    popped_types = tys;
                    result_type = Some("Z".into());
                    push_result = true;
                }
                _ => {}
            },
            Insn::MultiANewArray(constant, dims) => {
                let (sources, tys) = pop_expr_stack(&mut stack, *dims as usize);
                popped = sources;
                popped_types = tys;
                result_type = Some(class.class_name(*constant as usize)?);
                push_result = true;
            }
            _ => {}
        }
        if push_result {
            stack.push((Some(idx), result_type.clone()));
        }
        inputs.push(popped);
        input_types.push(popped_types);
        types.push(result_type);
        if matches!(
            insn,
            Insn::Op(0xa7 | 0xaa | 0xab | 0xac | 0xad | 0xae | 0xaf | 0xb0 | 0xb1 | 0xbf)
        ) || matches!(insn, Insn::Branch(0xa7 | 0xc8, _))
            || matches!(insn, Insn::TableSwitch { .. } | Insn::LookupSwitch { .. })
        {
            stack.clear();
        }
    }
    Ok(ExprFlow {
        inputs,
        input_types,
        types,
    })
}

fn normalize_expr_type(name: &str) -> String {
    let trimmed = name.trim();
    let stripped = trimmed
        .strip_prefix('L')
        .and_then(|value| value.strip_suffix(';'))
        .unwrap_or(trimmed);
    let normalized = stripped.replace('.', "/");
    match normalized.as_str() {
        "boolean" => "Z".into(),
        "byte" => "B".into(),
        "char" => "C".into(),
        "short" => "S".into(),
        "int" => "I".into(),
        "long" => "J".into(),
        "float" => "F".into(),
        "double" => "D".into(),
        "void" => "V".into(),
        _ => normalized,
    }
}

fn expr_type_eq(left: &str, right: &str) -> bool {
    let left = normalize_expr_type(left);
    let right = normalize_expr_type(right);
    if left == right {
        return true;
    }
    let left_simple = left.rsplit('/').next().unwrap_or(&left);
    let right_simple = right.rsplit('/').next().unwrap_or(&right);
    (!left.contains('/') && left_simple == right_simple)
        || (!right.contains('/') && left_simple == right_simple)
}

#[derive(Clone, Debug)]
struct InvokeDynamicInfo {
    impl_tag: u8,
    impl_owner: String,
    impl_name: String,
    impl_desc: String,
}

fn invokedynamic_info(class: &ClassFile, constant: u16) -> Result<Option<InvokeDynamicInfo>, String> {
    let (bootstrap, nat) = match class.constants.get(constant as usize) {
        Some(CpEntry::InvokeDynamic(bootstrap, nat)) => (*bootstrap, *nat),
        _ => return Ok(None),
    };
    let _ = name_and_type(class, nat)?;
    let table = BootstrapTable::read(class)?;
    let Some((method_index, arguments)) = table.entries.get(bootstrap as usize) else {
        return Ok(None);
    };
    let Some(CpEntry::MethodHandle(_, reference)) = class.constants.get(*method_index as usize) else {
        return Ok(None);
    };
    let (bsm_owner, bsm_name, _) = match class.constants.get(*reference as usize) {
        Some(CpEntry::Methodref(_, _)) | Some(CpEntry::InterfaceMethodref(_, _)) => {
            resolve_method_ref(class, *reference)?
        }
        _ => return Ok(None),
    };
    if bsm_owner != "java/lang/invoke/LambdaMetafactory"
        || !matches!(bsm_name.as_str(), "metafactory" | "altMetafactory")
    {
        return Ok(None);
    }
    let Some(handle_index) = arguments.get(1).copied() else {
        return Ok(None);
    };
    let Some(CpEntry::MethodHandle(tag, reference)) = class.constants.get(handle_index as usize) else {
        return Ok(None);
    };
    let (impl_owner, impl_name, impl_desc) = match class.constants.get(*reference as usize) {
        Some(CpEntry::Methodref(_, _)) | Some(CpEntry::InterfaceMethodref(_, _)) => {
            resolve_method_ref(class, *reference)?
        }
        _ => return Ok(None),
    };
    Ok(Some(InvokeDynamicInfo {
        impl_tag: *tag,
        impl_owner,
        impl_name,
        impl_desc,
    }))
}

fn comparison_branch_arity(opcode: u8) -> Option<usize> {
    match opcode {
        0x9f..=0xa6 => Some(2),
        0x99..=0x9e | 0xc6 | 0xc7 => Some(1),
        _ => None,
    }
}

fn comparison_operator_matches(opcode: u8, expr_op: &str) -> Option<bool> {
    let (direct_op, direct_jump) = match opcode {
        0x9f | 0xa5 | 0x99 | 0xc6 => ("==", true),
        0xa0 | 0xa6 | 0x9a | 0xc7 => ("!=", true),
        0xa1 | 0x9b => ("<", true),
        0xa2 | 0x9c => (">=", true),
        0xa3 | 0x9d => (">", true),
        0xa4 | 0x9e => ("<=", true),
        _ => return None,
    };
    let inverse = match direct_op {
        "==" => "!=",
        "!=" => "==",
        "<" => ">=",
        ">=" => "<",
        ">" => "<=",
        "<=" => ">",
        _ => return None,
    };
    if expr_op == direct_op {
        Some(direct_jump)
    } else if expr_op == inverse {
        Some(!direct_jump)
    } else {
        None
    }
}

fn expanded_branch_opcode(opcode: u8) -> Option<u8> {
    match opcode {
        0x99..=0x9e => Some(opcode + 6),
        0xc6 => Some(0xa5),
        0xc7 => Some(0xa6),
        0x9f..=0xa6 => Some(opcode),
        _ => None,
    }
}

fn comparison_cmp_compatible(cmp_opcode: u8, expr_op: &str) -> bool {
    match cmp_opcode {
        0x94 => true,
        0x95 | 0x97 => matches!(expr_op, "==" | "!=" | ">" | ">="),
        0x96 | 0x98 => matches!(expr_op, "==" | "!=" | "<" | "<="),
        _ => false,
    }
}

fn comparison_operand_types(
    flow: &ExprFlow,
    pos: usize,
    opcode: u8,
) -> (String, String) {
    let input_types = flow.input_types.get(pos);
    let first = input_types
        .and_then(|types| types.first())
        .cloned()
        .flatten();
    let second = input_types
        .and_then(|types| types.get(1))
        .cloned()
        .flatten();
    match opcode {
        0x9f..=0xa4 => {
            let left = first.unwrap_or_else(|| "I".into());
            let right = second.unwrap_or_else(|| left.clone());
            (left, right)
        }
        0xa5 | 0xa6 | 0xc6 | 0xc7 => (
            "Ljava/lang/Object;".into(),
            "Ljava/lang/Object;".into(),
        ),
        0x99..=0x9e => (first.unwrap_or_else(|| "I".into()), "I".into()),
        0x94 => ("J".into(), "J".into()),
        0x95 | 0x96 => ("F".into(), "F".into()),
        0x97 | 0x98 => ("D".into(), "D".into()),
        _ => ("Ljava/lang/Object;".into(), "Ljava/lang/Object;".into()),
    }
}

#[derive(Clone, Debug)]
struct ComparisonSite {
    position: usize,
    branch_pos: usize,
    cmp_opcode: Option<u8>,
    branch_opcode: u8,
    eval_branch_opcode: u8,
    jump_on_true: bool,
    left_type: String,
    right_type: String,
    stack_arity: usize,
    missing_constant: Option<ConstantKind>,
}

fn comparison_site_at(
    class: &ClassFile,
    decoded: &DecodedCode,
    flow: &ExprFlow,
    pos: usize,
    expr_op: &str,
) -> Result<Option<ComparisonSite>, String> {
    match decoded.insns.get(pos) {
        Some(Insn::Branch(opcode, _)) => {
            let Some(arity) = comparison_branch_arity(*opcode) else {
                return Ok(None);
            };
            let Some(jump_on_true) = comparison_operator_matches(*opcode, expr_op) else {
                return Ok(None);
            };
            let (left_type, right_type) = comparison_operand_types(flow, pos, *opcode);
            let missing_constant = if arity == 1 {
                if matches!(opcode, 0xc6 | 0xc7) {
                    Some(ConstantKind::Null)
                } else {
                    Some(ConstantKind::Int(0))
                }
            } else {
                None
            };
            Ok(Some(ComparisonSite {
                position: pos,
                branch_pos: pos,
                cmp_opcode: None,
                branch_opcode: *opcode,
                eval_branch_opcode: expanded_branch_opcode(*opcode).unwrap_or(*opcode),
                jump_on_true,
                left_type,
                right_type,
                stack_arity: arity,
                missing_constant,
            }))
        }
        Some(Insn::Op(cmp_opcode)) if (0x94..=0x98).contains(cmp_opcode) => {
            let Some(branch_pos) = (pos + 1..decoded.insns.len()).find(|index| {
                matches!(decoded.insns.get(*index), Some(Insn::Branch(op, _)) if (0x99..=0x9e).contains(op))
                    && (flow
                        .inputs
                        .get(*index)
                        .is_some_and(|inputs| inputs.iter().any(|input| *input == Some(pos)))
                        || *index == pos + 1)
            }) else {
                return Ok(None);
            };
            let Some(Insn::Branch(branch_opcode, _)) = decoded.insns.get(branch_pos) else {
                return Ok(None);
            };
            if !comparison_cmp_compatible(*cmp_opcode, expr_op) {
                return Ok(None);
            }
            let Some(jump_on_true) = comparison_operator_matches(*branch_opcode, expr_op) else {
                return Ok(None);
            };
            let (left_type, right_type) = comparison_operand_types(flow, pos, *cmp_opcode);
            Ok(Some(ComparisonSite {
                position: pos,
                branch_pos,
                cmp_opcode: Some(*cmp_opcode),
                branch_opcode: *branch_opcode,
                eval_branch_opcode: *branch_opcode,
                jump_on_true,
                left_type,
                right_type,
                stack_arity: 2,
                missing_constant: None,
            }))
        }
        _ => {
            let _ = class;
            Ok(None)
        }
    }
}

fn expr_is_zero(expr: &Expr) -> bool {
    matches!(expr, Expr::Int(0) | Expr::Bool(false))
}

fn expr_is_null(expr: &Expr) -> bool {
    matches!(expr, Expr::Null)
}

struct ExprMatcher<'a> {
    target: &'a ClassFile,
    target_method: &'a Method,
    decoded: &'a DecodedCode,
    flow: &'a ExprFlow,
    definitions: &'a [DefinitionInfo],
    target_name: String,
}

impl<'a> ExprMatcher<'a> {
    fn is_aload_zero(&self, idx: usize) -> bool {
        matches!(
            self.decoded.insns.get(idx),
            Some(Insn::Local(0x19, 0)) | Some(Insn::Op(0x2a))
        )
    }

    fn method_ref_at(&self, idx: usize) -> Result<Option<(u8, String, String, String)>, String> {
        match self.decoded.insns.get(idx) {
            Some(Insn::Invoke(op, constant, _)) if *op != 0xba => {
                let (owner, name, desc) = resolve_method_ref(self.target, *constant)?;
                Ok(Some((*op, owner, name, desc)))
            }
            _ => Ok(None),
        }
    }

    fn field_ref_at(&self, idx: usize) -> Result<Option<(u8, String, String, String)>, String> {
        match self.decoded.insns.get(idx) {
            Some(Insn::Cp(op, constant)) if matches!(op, 0xb2..=0xb5) => {
                let (owner, name, desc) = resolve_field_ref(self.target, *constant)?;
                Ok(Some((*op, owner, name, desc)))
            }
            _ => Ok(None),
        }
    }

    fn constant_at(&self, idx: usize) -> Result<Option<ConstantKind>, String> {
        match self.decoded.insns.get(idx) {
            Some(insn) => constant_insn(self.target, insn),
            None => Ok(None),
        }
    }

    fn local_matches(&self, spec: &LocalSpec, idx: usize) -> Result<bool, String> {
        let Some((base, slot)) = self.decoded.insns.get(idx).and_then(local_insn) else {
            return Ok(false);
        };
        let is_load = (0x15..=0x19).contains(&base);
        let is_store = (0x36..=0x3a).contains(&base);
        if !is_load && !is_store {
            return Ok(false);
        }
        if let Some(ty) = &spec.local_type {
            let pc = position_pc(self.decoded, idx);
            match resolve_local_capture(self.target, self.target_method, pc, ty, spec) {
                Ok(var) => Ok(var.slot == slot),
                Err(_) => Ok(false),
            }
        } else if spec.index >= 0 {
            Ok(spec.index as u16 == slot)
        } else {
            Ok(true)
        }
    }

    fn member_matches(&self, id: &str, idx: usize) -> Result<bool, String> {
        let defs: Vec<&DefinitionInfo> = self
            .definitions
            .iter()
            .filter(|definition| definition.id == id)
            .collect();
        if defs.is_empty() {
            if let Some((_, _, name, _)) = self.method_ref_at(idx)? {
                return Ok(name == id);
            }
            if let Some((_, _, name, _)) = self.field_ref_at(idx)? {
                return Ok(name == id);
            }
            if let Some((base, _)) = self.decoded.insns.get(idx).and_then(local_insn) {
                if (0x15..=0x19).contains(&base) || (0x36..=0x3a).contains(&base) {
                    return Ok(true);
                }
            }
            if matches!(self.decoded.insns.get(idx), Some(Insn::Op(0xbe))) {
                return Ok(id == "length");
            }
            return Ok(false);
        }
        for definition in defs {
            if let Some((_, owner, name, desc)) = self.method_ref_at(idx)? {
                for selector in &definition.methods {
                    let parsed = parse_selector(selector, Quantifier::single())?;
                    if selector_matches_ref(&parsed, &owner, &name, &desc) {
                        return Ok(true);
                    }
                }
            }
            if let Some((_, owner, name, desc)) = self.field_ref_at(idx)? {
                for selector in &definition.fields {
                    let parsed = parse_selector(selector, Quantifier::single())?;
                    if selector_matches_ref(&parsed, &owner, &name, &desc) {
                        return Ok(true);
                    }
                }
            }
            for local in &definition.locals {
                if self.local_matches(local, idx)? {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    fn type_matches(&self, id: &str, ty: &str) -> bool {
        let defs: Vec<&DefinitionInfo> = self
            .definitions
            .iter()
            .filter(|definition| definition.id == id)
            .collect();
        if defs.is_empty() {
            return expr_type_eq(id, ty);
        }
        defs.iter().any(|definition| {
            definition
                .types
                .iter()
                .any(|expected| expr_type_eq(expected, ty))
        })
    }

    fn invokedynamic_member_matches(&self, id: &str, idx: usize) -> Result<bool, String> {
        let Some(Insn::Invoke(0xba, constant, _)) = self.decoded.insns.get(idx) else {
            return Ok(false);
        };
        let Some(info) = invokedynamic_info(self.target, *constant)? else {
            return Ok(false);
        };
        if id == "?" {
            return Ok(true);
        }
        let defs: Vec<&DefinitionInfo> = self
            .definitions
            .iter()
            .filter(|definition| definition.id == id)
            .collect();
        if defs.is_empty() {
            return Ok(info.impl_name == id);
        }
        for definition in defs {
            for selector in &definition.methods {
                let parsed = parse_selector(selector, Quantifier::single())?;
                if selector_matches_ref(&parsed, &info.impl_owner, &info.impl_name, &info.impl_desc) {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    fn match_comparison(
        &self,
        op: &str,
        left: &Expr,
        right: &Expr,
        idx: usize,
        captures: &mut Vec<usize>,
    ) -> Result<bool, String> {
        match self.decoded.insns.get(idx) {
            Some(Insn::Branch(opcode, _)) => {
                let Some(arity) = comparison_branch_arity(*opcode) else {
                    return Ok(false);
                };
                if comparison_operator_matches(*opcode, op).is_none() {
                    return Ok(false);
                }
                let inputs = &self.flow.inputs[idx];
                if inputs.len() != arity {
                    return Ok(false);
                }
                if arity == 2 {
                    let mut temp = Vec::new();
                    if !self.match_input(left, inputs[0], &mut temp)?
                        || !self.match_input(right, inputs[1], &mut temp)?
                    {
                        return Ok(false);
                    }
                    captures.extend(temp);
                    Ok(true)
                } else {
                    let input = inputs[0];
                    let mut temp = Vec::new();
                    let matched = if matches!(opcode, 0xc6 | 0xc7) {
                        if expr_is_null(right) {
                            self.match_input(left, input, &mut temp)?
                        } else if expr_is_null(left) {
                            self.match_input(right, input, &mut temp)?
                        } else {
                            false
                        }
                    } else if expr_is_zero(right) {
                        self.match_input(left, input, &mut temp)?
                    } else if expr_is_zero(left) {
                        self.match_input(right, input, &mut temp)?
                    } else {
                        false
                    };
                    if matched {
                        captures.extend(temp);
                        Ok(true)
                    } else {
                        Ok(false)
                    }
                }
            }
            Some(Insn::Op(cmp_opcode)) if (0x94..=0x98).contains(cmp_opcode) => {
                let Some(branch_pos) = (idx + 1..self.decoded.insns.len()).find(|index| {
                    matches!(self.decoded.insns.get(*index), Some(Insn::Branch(op, _)) if (0x99..=0x9e).contains(op))
                        && (self
                            .flow
                            .inputs
                            .get(*index)
                            .is_some_and(|inputs| inputs.iter().any(|input| *input == Some(idx)))
                            || *index == idx + 1)
                }) else {
                    return Ok(false);
                };
                let Some(Insn::Branch(branch_opcode, _)) = self.decoded.insns.get(branch_pos) else {
                    return Ok(false);
                };
                if !comparison_cmp_compatible(*cmp_opcode, op)
                    || comparison_operator_matches(*branch_opcode, op).is_none()
                {
                    return Ok(false);
                }
                let inputs = &self.flow.inputs[idx];
                if inputs.len() != 2 {
                    return Ok(false);
                }
                let mut temp = Vec::new();
                if !self.match_input(left, inputs[0], &mut temp)?
                    || !self.match_input(right, inputs[1], &mut temp)?
                {
                    return Ok(false);
                }
                captures.extend(temp);
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    fn match_array_creation(
        &self,
        type_name: &str,
        dims: &[Option<Expr>],
        init: &Option<Vec<Expr>>,
        idx: usize,
        captures: &mut Vec<usize>,
    ) -> Result<bool, String> {
        let (element_type, creation_dims, input_count, is_multi) = match self.decoded.insns.get(idx) {
            Some(Insn::Byte(0xbc, atype)) => {
                let Some(desc) = newarray_type(*atype) else {
                    return Ok(false);
                };
                (desc.trim_start_matches('[').to_owned(), 1usize, 1usize, false)
            }
            Some(Insn::Cp(0xbd, constant)) => {
                let owner = self.target.class_name(*constant as usize)?;
                let base = owner.trim_start_matches('[');
                let element = if base.starts_with('L') || base.starts_with('[') || base.len() == 1 {
                    base.to_owned()
                } else {
                    format!("L{base};")
                };
                let creation_dims = self
                    .flow
                    .types
                    .get(idx)
                    .and_then(|ty| ty.as_deref())
                    .map(|ty| ty.matches('[').count())
                    .unwrap_or(1);
                (element, creation_dims, 1usize, false)
            }
            Some(Insn::MultiANewArray(constant, dims_count)) => {
                let desc = self.target.class_name(*constant as usize)?;
                let element = desc.trim_start_matches('[').to_owned();
                (
                    element,
                    desc.matches('[').count(),
                    *dims_count as usize,
                    true,
                )
            }
            _ => return Ok(false),
        };
        if !self.type_matches(type_name, &element_type) {
            return Ok(false);
        }
        let inputs = &self.flow.inputs[idx];
        if let Some(values) = init {
            if is_multi || inputs.len() != 1 {
                return Ok(false);
            }
            let Some(ConstantKind::Int(length)) = self.constant_at(inputs[0].unwrap_or(usize::MAX))? else {
                return Ok(false);
            };
            if length < 0 || length as usize != values.len() {
                return Ok(false);
            }
            if values.is_empty() {
                return Ok(true);
            }
            let mut stores: Vec<(i32, usize)> = Vec::new();
            for j in idx + 1..self.decoded.insns.len() {
                let Some(Insn::Op(op)) = self.decoded.insns.get(j) else {
                    continue;
                };
                if !(0x4f..=0x56).contains(op) {
                    continue;
                }
                let store_inputs = &self.flow.inputs[j];
                if store_inputs.len() != 3 || store_inputs[0] != Some(idx) {
                    continue;
                }
                let Some(index_input) = store_inputs[1] else {
                    continue;
                };
                let Some(ConstantKind::Int(index)) = self.constant_at(index_input)? else {
                    continue;
                };
                let Some(value_input) = store_inputs[2] else {
                    continue;
                };
                stores.push((index, value_input));
            }
            stores.sort_by_key(|(index, _)| *index);
            if stores.len() != values.len() {
                return Ok(false);
            }
            let mut temp = Vec::new();
            for (expected_index, (index, value_input)) in stores.iter().enumerate() {
                if *index != expected_index as i32 {
                    return Ok(false);
                }
                if !self.match_input(&values[expected_index], Some(*value_input), &mut temp)? {
                    return Ok(false);
                }
            }
            captures.extend(temp);
            Ok(true)
        } else {
            if dims.is_empty() {
                return Ok(false);
            }
            if is_multi {
                if dims.len() < input_count || inputs.len() != input_count {
                    return Ok(false);
                }
                let mut temp = Vec::new();
                for (i, dim) in dims.iter().enumerate() {
                    if i < input_count {
                        let Some(expr) = dim else {
                            return Ok(false);
                        };
                        if !self.match_input(expr, inputs[i], &mut temp)? {
                            return Ok(false);
                        }
                    } else if dim.is_some() {
                        return Ok(false);
                    }
                }
                captures.extend(temp);
                Ok(true)
            } else {
                if inputs.len() != 1 || creation_dims != dims.len() {
                    return Ok(false);
                }
                let Some(Some(expr)) = dims.first() else {
                    return Ok(false);
                };
                if dims.iter().skip(1).any(|dim| dim.is_some()) {
                    return Ok(false);
                }
                let mut temp = Vec::new();
                if !self.match_input(expr, inputs[0], &mut temp)? {
                    return Ok(false);
                }
                captures.extend(temp);
                Ok(true)
            }
        }
    }

    fn match_method_reference(
        &self,
        receiver: &Option<Box<Expr>>,
        name: &str,
        idx: usize,
        captures: &mut Vec<usize>,
    ) -> Result<bool, String> {
        let Some(Insn::Invoke(0xba, constant, _)) = self.decoded.insns.get(idx) else {
            return Ok(false);
        };
        let Some(info) = invokedynamic_info(self.target, *constant)? else {
            return Ok(false);
        };
        let captured = self.flow.inputs[idx].len();
        let is_current = info.impl_owner == self.target_name;
        let free = match info.impl_tag {
            0x06 => true,
            0x05 | 0x09 => captured == 0,
            0x07 => is_current && captured == 0,
            _ => false,
        };
        let bound = match info.impl_tag {
            0x05 | 0x09 => captured > 0,
            0x07 => is_current && captured > 0,
            _ => false,
        };
        match receiver {
            None => {
                if !free || !self.invokedynamic_member_matches(name, idx)? {
                    return Ok(false);
                }
                Ok(true)
            }
            Some(receiver) => {
                if !bound || !self.invokedynamic_member_matches(name, idx)? {
                    return Ok(false);
                }
                let inputs = &self.flow.inputs[idx];
                if inputs.len() != 1 {
                    return Ok(false);
                }
                let mut temp = Vec::new();
                if !self.match_input(receiver, inputs[0], &mut temp)? {
                    return Ok(false);
                }
                captures.extend(temp);
                Ok(true)
            }
        }
    }

    fn match_constructor_reference(
        &self,
        type_name: &str,
        idx: usize,
    ) -> Result<bool, String> {
        let Some(Insn::Invoke(0xba, constant, _)) = self.decoded.insns.get(idx) else {
            return Ok(false);
        };
        let Some(info) = invokedynamic_info(self.target, *constant)? else {
            return Ok(false);
        };
        if info.impl_tag != 0x08 || !self.flow.inputs[idx].is_empty() {
            return Ok(false);
        }
        Ok(self.type_matches(type_name, &info.impl_owner))
    }

    fn match_input(
        &self,
        expr: &Expr,
        input: Option<usize>,
        captures: &mut Vec<usize>,
    ) -> Result<bool, String> {
        match input {
            Some(idx) => self.match_expr(expr, idx, captures),
            None => Ok(matches!(expr, Expr::Wildcard)),
        }
    }

    fn match_inputs(
        &self,
        exprs: &[Expr],
        inputs: &[Option<usize>],
        captures: &mut Vec<usize>,
    ) -> Result<bool, String> {
        if exprs.len() != inputs.len() {
            return Ok(false);
        }
        let mut temp = Vec::new();
        for (expr, input) in exprs.iter().zip(inputs.iter()) {
            if !self.match_input(expr, *input, &mut temp)? {
                return Ok(false);
            }
        }
        captures.extend(temp);
        Ok(true)
    }

    fn match_expr(
        &self,
        expr: &Expr,
        idx: usize,
        captures: &mut Vec<usize>,
    ) -> Result<bool, String> {
        match expr {
            Expr::Capturing(inner) => {
                let mut temp = Vec::new();
                if self.match_expr(inner, idx, &mut temp)? {
                    temp.push(idx);
                    captures.extend(temp);
                    Ok(true)
                } else {
                    Ok(false)
                }
            }
            Expr::Wildcard => Ok(true),
            Expr::This => Ok(self.is_aload_zero(idx)),
            Expr::Int(value) => Ok(match self.constant_at(idx)? {
                Some(ConstantKind::Int(actual)) => actual as i64 == *value,
                Some(ConstantKind::Long(actual)) => actual == *value,
                _ => false,
            }),
            Expr::Float(value) => Ok(match self.constant_at(idx)? {
                Some(ConstantKind::Float(actual)) => (actual as f64 - value).abs() < 1e-6,
                Some(ConstantKind::Double(actual)) => (actual - value).abs() < 1e-6,
                _ => false,
            }),
            Expr::String(value) => Ok(matches!(
                self.constant_at(idx)?,
                Some(ConstantKind::String(actual)) if actual == *value
            )),
            Expr::Bool(value) => Ok(matches!(
                self.constant_at(idx)?,
                Some(ConstantKind::Int(actual)) if (actual != 0) == *value
            )),
            Expr::Null => Ok(matches!(self.constant_at(idx)?, Some(ConstantKind::Null))),
            Expr::Identifier(name) => self.member_matches(name, idx),
            Expr::ClassConstant(type_name) => Ok(match self.constant_at(idx)? {
                Some(ConstantKind::Class(actual)) => self.type_matches(type_name, &actual),
                _ => false,
            }),
            Expr::MemberAccess { receiver, name } => {
                let is_getfield = matches!(self.field_ref_at(idx)?, Some((0xb4, _, _, _)));
                let is_arraylength = matches!(self.decoded.insns.get(idx), Some(Insn::Op(0xbe)));
                if !is_getfield && !is_arraylength {
                    return Ok(false);
                }
                if !self.member_matches(name, idx)? {
                    return Ok(false);
                }
                let inputs = &self.flow.inputs[idx];
                if inputs.len() != 1 {
                    return Ok(false);
                }
                let mut temp = Vec::new();
                if !self.match_input(receiver, inputs[0], &mut temp)? {
                    return Ok(false);
                }
                captures.extend(temp);
                Ok(true)
            }
            Expr::MethodCall { receiver, name, args } => {
                let Some((op, owner, _, _)) = self.method_ref_at(idx)? else {
                    return Ok(false);
                };
                if !matches!(op, 0xb6 | 0xb7 | 0xb9) || name == "<init>" {
                    return Ok(false);
                }
                let inputs = &self.flow.inputs[idx];
                if inputs.len() != args.len() + 1 {
                    return Ok(false);
                }
                if op == 0xb7
                    && owner != self.target_name
                    && self.is_aload_zero(inputs[0].unwrap_or(usize::MAX))
                {
                    return Ok(false);
                }
                if !self.member_matches(name, idx)? {
                    return Ok(false);
                }
                let mut temp = Vec::new();
                if !self.match_input(receiver, inputs[0], &mut temp)? {
                    return Ok(false);
                }
                if !self.match_inputs(args, &inputs[1..], &mut temp)? {
                    return Ok(false);
                }
                captures.extend(temp);
                Ok(true)
            }
            Expr::StaticMethodCall { name, args } => {
                let Some((op, _, _, _)) = self.method_ref_at(idx)? else {
                    return Ok(false);
                };
                if op != 0xb8 || !self.member_matches(name, idx)? {
                    return Ok(false);
                }
                let inputs = &self.flow.inputs[idx];
                let mut temp = Vec::new();
                if !self.match_inputs(args, inputs, &mut temp)? {
                    return Ok(false);
                }
                captures.extend(temp);
                Ok(true)
            }
            Expr::SuperCall { name, args } => {
                let Some((op, owner, _, _)) = self.method_ref_at(idx)? else {
                    return Ok(false);
                };
                if op != 0xb7 || owner == self.target_name {
                    return Ok(false);
                }
                let inputs = &self.flow.inputs[idx];
                if inputs.len() != args.len() + 1
                    || !self.is_aload_zero(inputs[0].unwrap_or(usize::MAX))
                    || !self.member_matches(name, idx)?
                {
                    return Ok(false);
                }
                let mut temp = Vec::new();
                if !self.match_inputs(args, &inputs[1..], &mut temp)? {
                    return Ok(false);
                }
                captures.extend(temp);
                Ok(true)
            }
            Expr::Instantiation { type_name, args } => {
                let owner = match self.decoded.insns.get(idx) {
                    Some(Insn::Cp(0xbb, constant)) => self.target.class_name(*constant as usize)?,
                    _ => return Ok(false),
                };
                if !self.type_matches(type_name, &owner) {
                    return Ok(false);
                }
                let Some((init_pos, _, _)) = find_init_for_new(self.target, self.decoded, idx, None)? else {
                    return Ok(false);
                };
                let inputs = &self.flow.inputs[init_pos];
                if inputs.len() != args.len() + 1 {
                    return Ok(false);
                }
                let mut temp = Vec::new();
                if !self.match_inputs(args, &inputs[1..], &mut temp)? {
                    return Ok(false);
                }
                captures.extend(temp);
                Ok(true)
            }
            Expr::Return(value) => {
                let Some(Insn::Op(op)) = self.decoded.insns.get(idx) else {
                    return Ok(false);
                };
                if !(0xac..=0xb0).contains(op) {
                    return Ok(false);
                }
                let inputs = &self.flow.inputs[idx];
                if inputs.len() != 1 {
                    return Ok(false);
                }
                let mut temp = Vec::new();
                if !self.match_input(value, inputs[0], &mut temp)? {
                    return Ok(false);
                }
                captures.extend(temp);
                Ok(true)
            }
            Expr::Throw(value) => {
                if !matches!(self.decoded.insns.get(idx), Some(Insn::Op(0xbf))) {
                    return Ok(false);
                }
                let inputs = &self.flow.inputs[idx];
                if inputs.len() != 1 {
                    return Ok(false);
                }
                let mut temp = Vec::new();
                if !self.match_input(value, inputs[0], &mut temp)? {
                    return Ok(false);
                }
                captures.extend(temp);
                Ok(true)
            }
            Expr::MemberAssignment { receiver, name, value } => {
                let Some((op, _, _, _)) = self.field_ref_at(idx)? else {
                    return Ok(false);
                };
                if op != 0xb5 || !self.member_matches(name, idx)? {
                    return Ok(false);
                }
                let inputs = &self.flow.inputs[idx];
                if inputs.len() != 2 {
                    return Ok(false);
                }
                let mut temp = Vec::new();
                if !self.match_input(receiver, inputs[0], &mut temp)?
                    || !self.match_input(value, inputs[1], &mut temp)?
                {
                    return Ok(false);
                }
                captures.extend(temp);
                Ok(true)
            }
            Expr::IdentifierAssignment { name, value } => {
                let is_store = self
                    .decoded
                    .insns
                    .get(idx)
                    .and_then(local_insn)
                    .map(|(base, _)| (0x36..=0x3a).contains(&base))
                    .unwrap_or(false);
                let is_putstatic = matches!(self.field_ref_at(idx)?, Some((0xb3, _, _, _)));
                if (!is_store && !is_putstatic) || !self.member_matches(name, idx)? {
                    return Ok(false);
                }
                let inputs = &self.flow.inputs[idx];
                if inputs.len() != 1 {
                    return Ok(false);
                }
                let mut temp = Vec::new();
                if !self.match_input(value, inputs[0], &mut temp)? {
                    return Ok(false);
                }
                captures.extend(temp);
                Ok(true)
            }
            Expr::ArrayAccess { array, index } => {
                let Some(Insn::Op(op)) = self.decoded.insns.get(idx) else {
                    return Ok(false);
                };
                if !(0x2e..=0x35).contains(op) {
                    return Ok(false);
                }
                let inputs = &self.flow.inputs[idx];
                if inputs.len() != 2 {
                    return Ok(false);
                }
                let mut temp = Vec::new();
                if !self.match_input(array, inputs[0], &mut temp)?
                    || !self.match_input(index, inputs[1], &mut temp)?
                {
                    return Ok(false);
                }
                captures.extend(temp);
                Ok(true)
            }
            Expr::ArrayStore { array, index, value } => {
                let Some(Insn::Op(op)) = self.decoded.insns.get(idx) else {
                    return Ok(false);
                };
                if !(0x4f..=0x56).contains(op) {
                    return Ok(false);
                }
                let inputs = &self.flow.inputs[idx];
                if inputs.len() != 3 {
                    return Ok(false);
                }
                let mut temp = Vec::new();
                if !self.match_input(array, inputs[0], &mut temp)?
                    || !self.match_input(index, inputs[1], &mut temp)?
                    || !self.match_input(value, inputs[2], &mut temp)?
                {
                    return Ok(false);
                }
                captures.extend(temp);
                Ok(true)
            }
            Expr::Comparison { op, left, right } => {
                self.match_comparison(op, left, right, idx, captures)
            }
            Expr::ArrayCreation {
                type_name,
                dims,
                init,
            } => self.match_array_creation(type_name, dims, init, idx, captures),
            Expr::MethodReference { receiver, name } => {
                self.match_method_reference(receiver, name, idx, captures)
            }
            Expr::ConstructorReference { type_name } => {
                self.match_constructor_reference(type_name, idx)
            }
            Expr::Binary { op, left, right } => {
                let Some(Insn::Op(opcode)) = self.decoded.insns.get(idx) else {
                    return Ok(false);
                };
                let matches_op = match op.as_str() {
                    "+" => (0x60..=0x63).contains(opcode),
                    "-" => (0x64..=0x67).contains(opcode),
                    "*" => (0x68..=0x6b).contains(opcode),
                    "/" => (0x6c..=0x6f).contains(opcode),
                    "%" => (0x70..=0x73).contains(opcode),
                    "<<" => matches!(opcode, 0x78 | 0x79),
                    ">>" => matches!(opcode, 0x7a | 0x7b),
                    ">>>" => matches!(opcode, 0x7c | 0x7d),
                    "&" => matches!(opcode, 0x7e | 0x7f),
                    "|" => matches!(opcode, 0x80 | 0x81),
                    "^" => matches!(opcode, 0x82 | 0x83),
                    _ => false,
                };
                if !matches_op {
                    return Ok(false);
                }
                let inputs = &self.flow.inputs[idx];
                if inputs.len() != 2 {
                    return Ok(false);
                }
                let mut temp = Vec::new();
                if !self.match_input(left, inputs[0], &mut temp)?
                    || !self.match_input(right, inputs[1], &mut temp)?
                {
                    return Ok(false);
                }
                captures.extend(temp);
                Ok(true)
            }
            Expr::Unary { op, expr } => {
                let Some(Insn::Op(opcode)) = self.decoded.insns.get(idx) else {
                    return Ok(false);
                };
                if op == "-" {
                    if !(0x74..=0x77).contains(opcode) {
                        return Ok(false);
                    }
                    let inputs = &self.flow.inputs[idx];
                    if inputs.len() != 1 {
                        return Ok(false);
                    }
                    let mut temp = Vec::new();
                    if !self.match_input(expr, inputs[0], &mut temp)? {
                        return Ok(false);
                    }
                    captures.extend(temp);
                    return Ok(true);
                }
                if op == "~" {
                    if !matches!(opcode, 0x82 | 0x83) {
                        return Ok(false);
                    }
                    let inputs = &self.flow.inputs[idx];
                    if inputs.len() != 2 {
                        return Ok(false);
                    }
                    let is_minus_one = |input: Option<usize>| -> Result<bool, String> {
                        let Some(input) = input else {
                            return Ok(false);
                        };
                        Ok(matches!(
                            self.constant_at(input)?,
                            Some(ConstantKind::Int(-1)) | Some(ConstantKind::Long(-1))
                        ))
                    };
                    let mut temp = Vec::new();
                    let matched = if is_minus_one(inputs[1])? {
                        self.match_input(expr, inputs[0], &mut temp)?
                    } else if is_minus_one(inputs[0])? {
                        self.match_input(expr, inputs[1], &mut temp)?
                    } else {
                        false
                    };
                    if matched {
                        captures.extend(temp);
                        Ok(true)
                    } else {
                        Ok(false)
                    }
                } else {
                    Ok(false)
                }
            }
            Expr::Cast { type_name, expr } => {
                let Some(Insn::Cp(0xc0, constant)) = self.decoded.insns.get(idx) else {
                    return Ok(false);
                };
                let actual = self.target.class_name(*constant as usize)?;
                if !self.type_matches(type_name, &actual) {
                    return Ok(false);
                }
                let inputs = &self.flow.inputs[idx];
                if inputs.len() != 1 {
                    return Ok(false);
                }
                let mut temp = Vec::new();
                if !self.match_input(expr, inputs[0], &mut temp)? {
                    return Ok(false);
                }
                captures.extend(temp);
                Ok(true)
            }
            Expr::Instanceof { expr, type_name } => {
                let Some(Insn::Cp(0xc1, constant)) = self.decoded.insns.get(idx) else {
                    return Ok(false);
                };
                let actual = self.target.class_name(*constant as usize)?;
                if !self.type_matches(type_name, &actual) {
                    return Ok(false);
                }
                let inputs = &self.flow.inputs[idx];
                if inputs.len() != 1 {
                    return Ok(false);
                }
                let mut temp = Vec::new();
                if !self.match_input(expr, inputs[0], &mut temp)? {
                    return Ok(false);
                }
                captures.extend(temp);
                Ok(true)
            }
        }
    }
}

#[derive(Clone, Debug)]
struct ExpressionMatch {
    position: usize,
    comparison_op: Option<String>,
}

fn expression_comparison_op(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Capturing(inner) => expression_comparison_op(inner),
        Expr::Comparison { op, .. } => Some(op.clone()),
        _ => None,
    }
}

fn find_expression_matches(
    class: &ClassFile,
    target_method: &Method,
    decoded: &DecodedCode,
    at: &AtInfo,
    method: &MixinMethod,
    slice: Option<&SliceInfo>,
    resolver: Option<&SliceResolver>,
) -> Result<Vec<ExpressionMatch>, String> {
    let id = at.id.as_str();
    let mut expressions = Vec::new();
    for expression in &method.expressions {
        if expression.id == id {
            for value in &expression.values {
                let parsed = parse_expression_string(value)?;
                let comparison_op = expression_comparison_op(&parsed);
                expressions.push((parsed, comparison_op));
            }
        }
    }
    if expressions.is_empty() {
        return Err(format!("no @Expression with id '{id}'"));
    }
    let flow = build_expr_flow(class, target_method, decoded)?;
    let matcher = ExprMatcher {
        target: class,
        target_method,
        decoded,
        flow: &flow,
        definitions: &method.definitions,
        target_name: class.this_name()?,
    };
    let mut matches: BTreeMap<usize, Option<String>> = BTreeMap::new();
    for idx in 0..decoded.insns.len() {
        for (expression, comparison_op) in &expressions {
            let mut captures = Vec::new();
            if matcher.match_expr(expression, idx, &mut captures)? {
                for position in captures {
                    let entry = matches.entry(position).or_insert_with(|| comparison_op.clone());
                    if entry.is_none() && comparison_op.is_some() {
                        *entry = comparison_op.clone();
                    }
                }
            }
        }
    }
    let mut matches: Vec<ExpressionMatch> = matches
        .into_iter()
        .map(|(position, comparison_op)| ExpressionMatch {
            position,
            comparison_op,
        })
        .collect();
    if let Some(slice) = slice {
        let (start, end) = slice_bounds(class, decoded, slice, resolver)?;
        matches.retain(|item| item.position >= start && item.position <= end);
    }
    if at.ordinal >= 0 {
        let ordinal = at.ordinal as usize;
        if ordinal >= matches.len() {
            return Err(format!("expression ordinal {ordinal} not found"));
        }
        matches = vec![matches[ordinal].clone()];
    }
    Ok(matches)
}

fn find_expression_positions(
    class: &ClassFile,
    target_method: &Method,
    decoded: &DecodedCode,
    at: &AtInfo,
    method: &MixinMethod,
    slice: Option<&SliceInfo>,
    resolver: Option<&SliceResolver>,
) -> Result<Vec<usize>, String> {
    Ok(find_expression_matches(class, target_method, decoded, at, method, slice, resolver)?
        .into_iter()
        .map(|item| item.position)
        .collect())
}

fn find_init_for_new(
    class: &ClassFile,
    decoded: &DecodedCode,
    new_pos: usize,
    expected_desc: Option<&str>,
) -> Result<Option<(usize, String, String)>, String> {
    let new_owner = match decoded.insns.get(new_pos) {
        Some(Insn::Cp(0xbb, constant)) => class.class_name(*constant as usize)?,
        _ => return Ok(None),
    };
    let mut depth = 0usize;
    for (index, insn) in decoded.insns.iter().enumerate().skip(new_pos) {
        match insn {
            Insn::Cp(0xbb, _) => depth += 1,
            Insn::Invoke(0xb7, constant, _) => {
                let (owner, name, desc) = resolve_method_ref(class, *constant)?;
                if name != "<init>" {
                    continue;
                }
                if depth == 0 {
                    return Ok(None);
                }
                depth -= 1;
                if depth == 0 {
                    if owner != new_owner {
                        return Ok(None);
                    }
                    if let Some(expected) = expected_desc {
                        if desc != expected {
                            return Ok(None);
                        }
                    }
                    return Ok(Some((index, owner, desc)));
                }
            }
            _ => {}
        }
    }
    Ok(None)
}

fn find_new_positions(
    class: &ClassFile,
    decoded: &DecodedCode,
    at: &AtInfo,
    slice: Option<&SliceInfo>,
    resolver: Option<&SliceResolver>,
) -> Result<Vec<usize>, String> {
    let target_name = class.this_name()?;
    let bounds = match slice {
        Some(slice) => Some(slice_bounds(class, decoded, slice, resolver)?),
        None => None,
    };
    let mut class_arg = None;
    for arg in &at.args {
        if let Some((key, value)) = arg.split_once('=') {
            if key.trim() == "class" {
                class_arg = Some(value.trim().replace('.', "/"));
            }
        }
    }
    let selector = at
        .target
        .as_deref()
        .filter(|target| !target.starts_with('('))
        .map(|target| parse_selector(target, Quantifier::single()))
        .transpose()?;
    let ctor_target = at.target.as_deref().filter(|target| target.starts_with('(')).map(|target| {
        let close = target.find(')').unwrap_or(1);
        let args = &target[1..close];
        let ret = &target[close + 1..];
        let owner = ret
            .strip_prefix('L')
            .and_then(|s| s.strip_suffix(';'))
            .unwrap_or(ret)
            .to_owned();
        (owner, format!("({args})V"))
    });
    let mut positions = Vec::new();
    for (index, insn) in decoded.insns.iter().enumerate() {
        if let Some((start, end)) = bounds {
            if index < start || index > end {
                continue;
            }
        }
        let owner = match insn {
            Insn::Cp(0xbb, constant) => class.class_name(*constant as usize)?,
            Insn::MultiANewArray(constant, _) => class.class_name(*constant as usize)?,
            _ => continue,
        };
        let matched = if let Some((expected_owner, expected_desc)) = &ctor_target {
            owner == *expected_owner
                && find_init_for_new(class, decoded, index, Some(expected_desc))?
                    .is_some()
        } else if let Some(desc) = &at.desc {
            let expected_owner = desc
                .owner
                .as_deref()
                .or_else(|| {
                    desc.ret
                        .strip_prefix('L')
                        .and_then(|s| s.strip_suffix(';'))
                })
                .unwrap_or(&target_name);
            owner == expected_owner
                && find_init_for_new(
                    class,
                    decoded,
                    index,
                    Some(&format!("({})V", desc.args.join(""))),
                )?
                .is_some()
        } else if let Some(selector) = &selector {
            selector_matches_ref(selector, &owner, "", "")
        } else if let Some(class_arg) = &class_arg {
            class_arg == &owner
        } else {
            false
        };
        if matched {
            positions.push(index);
        }
    }
    if positions.is_empty() {
        return Ok(positions);
    }
    if at.ordinal >= 0 {
        let ordinal = at.ordinal as usize;
        if ordinal >= positions.len() {
            return Err(format!("NEW ordinal {ordinal} not found"));
        }
        positions = vec![positions[ordinal]];
    }
    Ok(positions)
}

struct Asm {
    insns: Vec<Insn>,
    labels: Vec<Option<usize>>,
    pending: Vec<(usize, usize)>,
}

impl Asm {
    fn new() -> Self {
        Self {
            insns: Vec::new(),
            labels: Vec::new(),
            pending: Vec::new(),
        }
    }
    fn label(&mut self) -> usize {
        self.labels.push(None);
        self.labels.len() - 1
    }
    fn bind(&mut self, label: usize) {
        if let Some(slot) = self.labels.get_mut(label) {
            *slot = Some(self.insns.len());
        }
    }
    fn emit(&mut self, insn: Insn) {
        self.insns.push(insn);
    }
    fn branch(&mut self, op: u8, label: usize) {
        let index = self.insns.len();
        self.insns.push(Insn::Branch(op, 0));
        self.pending.push((index, label));
    }
    fn finish(mut self) -> Result<Vec<Insn>, String> {
        for (index, label) in self.pending {
            let target = self
                .labels
                .get(label)
                .and_then(|value| *value)
                .ok_or("unbound bytecode label")?;
            if let Insn::Branch(_, slot) = &mut self.insns[index] {
                *slot = target;
            }
        }
        Ok(self.insns)
    }
}

fn return_positions(decoded: &DecodedCode) -> Vec<usize> {
    decoded
        .insns
        .iter()
        .enumerate()
        .filter_map(|(index, insn)| match insn {
            Insn::Op(code) if (0xac..=0xb1).contains(code) => Some(index),
            _ => None,
        })
        .collect()
}

fn emit_int(asm: &mut Asm, value: i32) -> Result<(), String> {
    match value {
        -1 => asm.emit(Insn::Op(0x02)),
        0..=5 => asm.emit(Insn::Op(0x03 + value as u8)),
        -128..=127 => asm.emit(Insn::Byte(0x10, value as u8)),
        -32768..=32767 => asm.emit(Insn::Short(0x11, value as u16)),
        _ => return Err("integer constant out of range".into()),
    }
    Ok(())
}

fn emit_boxed_default(target: &mut ClassFile, asm: &mut Asm, ty: &str) -> Result<(), String> {
    if let Some((wrapper, value_of, _)) = wrapper_for(ty) {
        asm.emit(match ty {
            "J" => Insn::Op(0x09),
            "F" => Insn::Op(0x0b),
            "D" => Insn::Op(0x0e),
            _ => Insn::Op(0x03),
        });
        let descriptor = format!("({ty})L{wrapper};");
        let reference = target.methodref(wrapper, value_of, &descriptor, false)?;
        asm.emit(Insn::Invoke(0xb8, reference, 0));
    } else {
        asm.emit(Insn::Op(0x01));
    }
    Ok(())
}

fn emit_boxed_local(
    target: &mut ClassFile,
    asm: &mut Asm,
    ty: &str,
    slot: u16,
) -> Result<(), String> {
    asm.emit(Insn::Local(load_op(ty), slot));
    if let Some((wrapper, value_of, _)) = wrapper_for(ty) {
        let descriptor = format!("({ty})L{wrapper};");
        let reference = target.methodref(wrapper, value_of, &descriptor, false)?;
        asm.emit(Insn::Invoke(0xb8, reference, 0));
    }
    Ok(())
}

fn emit_unboxed_return(
    target: &mut ClassFile,
    asm: &mut Asm,
    ty: &str,
) -> Result<(), String> {
    if let Some((wrapper, _, value_method)) = wrapper_for(ty) {
        let class = target.class(wrapper)?;
        asm.emit(Insn::Cp(0xc0, class));
        let descriptor = format!("(){ty}");
        let reference = target.methodref(wrapper, value_method, &descriptor, false)?;
        asm.emit(Insn::Invoke(0xb6, reference, 0));
    } else {
        let class = target.class(class_operand(ty))?;
        asm.emit(Insn::Cp(0xc0, class));
    }
    asm.emit(Insn::Op(return_op(ty)));
    Ok(())
}

fn find_field_in_chain(
    target: &ClassFile,
    classes: &BTreeMap<String, Vec<u8>>,
    name: &str,
    descriptor: &str,
) -> Result<Option<(String, u16, String, String)>, String> {
    if let Some(field) = target
        .fields
        .iter()
        .find(|f| f.name == name && f.descriptor == descriptor)
    {
        return Ok(Some((
            target.this_name()?,
            field.access,
            field.name.clone(),
            field.descriptor.clone(),
        )));
    }
    let mut queue = vec![target.super_name()?];
    for interface in &target.interfaces {
        if let Ok(name) = target.class_name(*interface as usize) {
            queue.push(name);
        }
    }
    let mut seen = HashSet::new();
    while let Some(owner) = queue.pop() {
        if owner.is_empty() || !seen.insert(owner.clone()) || seen.len() > 64 {
            continue;
        }
        let Some(bytes) = classes.get(&owner) else {
            continue;
        };
        let class = ClassFile::parse(bytes)?;
        if let Some(field) = class
            .fields
            .iter()
            .find(|f| f.name == name && f.descriptor == descriptor)
        {
            return Ok(Some((
                owner.clone(),
                field.access,
                field.name.clone(),
                field.descriptor.clone(),
            )));
        }
        let super_name = class.super_name()?;
        if !super_name.is_empty() {
            queue.push(super_name);
        }
        for interface in &class.interfaces {
            if let Ok(name) = class.class_name(*interface as usize) {
                queue.push(name);
            }
        }
    }
    Ok(None)
}

fn find_method_in_chain(
    target: &ClassFile,
    classes: &BTreeMap<String, Vec<u8>>,
    name: &str,
    descriptor: &str,
) -> Result<Option<(String, u16, String, String, bool)>, String> {
    if let Some(method) = target
        .methods
        .iter()
        .find(|m| m.name == name && m.descriptor == descriptor)
    {
        return Ok(Some((
            target.this_name()?,
            method.access,
            method.name.clone(),
            method.descriptor.clone(),
            target.access & 0x0200 != 0,
        )));
    }
    let mut queue = vec![target.super_name()?];
    for interface in &target.interfaces {
        if let Ok(name) = target.class_name(*interface as usize) {
            queue.push(name);
        }
    }
    let mut seen = HashSet::new();
    while let Some(owner) = queue.pop() {
        if owner.is_empty() || !seen.insert(owner.clone()) || seen.len() > 64 {
            continue;
        }
        let Some(bytes) = classes.get(&owner) else {
            continue;
        };
        let class = ClassFile::parse(bytes)?;
        if let Some(method) = class
            .methods
            .iter()
            .find(|m| m.name == name && m.descriptor == descriptor)
        {
            return Ok(Some((
                owner.clone(),
                method.access,
                method.name.clone(),
                method.descriptor.clone(),
                class.access & 0x0200 != 0,
            )));
        }
        let super_name = class.super_name()?;
        if !super_name.is_empty() {
            queue.push(super_name);
        }
        for interface in &class.interfaces {
            if let Ok(name) = class.class_name(*interface as usize) {
                queue.push(name);
            }
        }
    }
    Ok(None)
}

fn find_field_with_aliases(
    target: &ClassFile,
    classes: &BTreeMap<String, Vec<u8>>,
    name: &str,
    aliases: &[String],
    descriptor: &str,
) -> Result<Option<(String, u16, String, String)>, String> {
    if let Some(found) = find_field_in_chain(target, classes, name, descriptor)? {
        return Ok(Some(found));
    }
    for alias in aliases {
        if alias == name {
            continue;
        }
        if let Some(found) = find_field_in_chain(target, classes, alias, descriptor)? {
            return Ok(Some(found));
        }
    }
    Ok(None)
}

fn find_method_with_aliases(
    target: &ClassFile,
    classes: &BTreeMap<String, Vec<u8>>,
    name: &str,
    aliases: &[String],
    descriptor: &str,
) -> Result<Option<(String, u16, String, String, bool)>, String> {
    if let Some(found) = find_method_in_chain(target, classes, name, descriptor)? {
        return Ok(Some(found));
    }
    for alias in aliases {
        if alias == name {
            continue;
        }
        if let Some(found) = find_method_in_chain(target, classes, alias, descriptor)? {
            return Ok(Some(found));
        }
    }
    Ok(None)
}

fn visibility_rank(access: u16) -> u8 {
    if access & 0x0001 != 0 {
        3
    } else if access & 0x0004 != 0 {
        2
    } else if access & 0x0002 != 0 {
        0
    } else {
        1
    }
}

fn set_visibility(access: u16, rank: u8) -> u16 {
    let cleared = access & !(0x0001 | 0x0002 | 0x0004);
    cleared
        | match rank {
            3 => 0x0001,
            2 => 0x0004,
            0 => 0x0002,
            _ => 0,
        }
}

fn conform_method_visibility(
    mixin: &MixinInfo,
    mixin_access: u16,
    target_access: u16,
    overwrite: bool,
) -> Result<u16, String> {
    let mixin_rank = visibility_rank(mixin_access);
    let target_rank = visibility_rank(target_access);
    if mixin_rank >= target_rank {
        return Ok(mixin_access);
    }
    if mixin_rank == 0 {
        return Ok(set_visibility(mixin_access, target_rank));
    }
    if overwrite && mixin.config.overwrites_conform_visibility {
        return Ok(set_visibility(mixin_access, target_rank));
    }
    Err("mixin method reduces target method visibility".into())
}

fn add_interface(target: &mut ClassFile, iface: &str) -> Result<(), String> {
    let index = target.class(iface)?;
    if !target.interfaces.contains(&index) {
        target.interfaces.push(index);
    }
    Ok(())
}

fn interface_methods(
    classes: &BTreeMap<String, Vec<u8>>,
    iface: &str,
    depth: usize,
) -> Result<Option<HashSet<(String, String)>>, String> {
    if depth > 16 {
        return Err("interface hierarchy depth".into());
    }
    let Some(bytes) = classes.get(iface) else {
        return Ok(None);
    };
    let class = ClassFile::parse(bytes)?;
    if class.access & 0x0200 == 0 {
        return Err(format!("{iface} is not an interface"));
    }
    let mut methods = HashSet::new();
    for method in &class.methods {
        if method.name == "<init>" || method.name == "<clinit>" {
            continue;
        }
        methods.insert((method.name.clone(), method.descriptor.clone()));
    }
    for interface in &class.interfaces {
        let name = class.class_name(*interface as usize)?;
        if let Some(parent) = interface_methods(classes, &name, depth + 1)? {
            methods.extend(parent);
        }
    }
    Ok(Some(methods))
}

fn rewrite_calls_to_method(
    target: &mut ClassFile,
    code: &Code,
    owner: &str,
    name: &str,
    desc: &str,
    new_name: &str,
) -> Result<Code, String> {
    let mut decoded = decode_code(code)?;
    let mut changed = false;
    for insn in &mut decoded.insns {
        let Insn::Invoke(op, constant, count) = insn else {
            continue;
        };
        if *op == 0xba {
            continue;
        }
        let (call_owner, call_name, call_desc) = resolve_method_ref(target, *constant)?;
        if call_owner == owner && call_name == name && call_desc == desc {
            let reference = target.methodref(owner, new_name, desc, false)?;
            *insn = Insn::Invoke(*op, reference, *count);
            changed = true;
        }
    }
    if changed {
        encode_code(&decoded)
    } else {
        Ok(code.clone())
    }
}

fn mark_method_final(target: &mut ClassFile, index: usize) -> Result<(), String> {
    let name = target.methods[index].name.clone();
    let descriptor = target.methods[index].descriptor.clone();
    let annotations = target.parse_annotations(&target.methods[index].attributes)?;
    if annotations.iter().any(|annotation| annotation.kind == FINAL) {
        return Ok(());
    }
    target.annotate_method(&name, &descriptor, Annotation::new(FINAL))
}

fn apply_mixin(
    target: &mut ClassFile,
    mixin: &MixinInfo,
    classes: &BTreeMap<String, Vec<u8>>,
    ctx: &mut MixinContext,
) -> Result<(), String> {
    let target_name = target.this_name()?;
    let simple = mixin
        .name
        .rsplit('/')
        .next()
        .unwrap_or("mixin")
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '$' { c } else { '_' })
        .collect::<String>();
    let class_names = class_chain_names(classes, target);
    let mut interface_method_sets: HashMap<String, Option<HashSet<(String, String)>>> = HashMap::new();
    for iface in &mixin.implements {
        let methods = interface_methods(classes, &iface.iface, 0)?;
        if methods.is_none()
            && mixin
                .methods
                .iter()
                .any(|method| method.name.starts_with(&iface.prefix))
        {
            return Err(format!(
                "interface {} is not in the class pool",
                iface.iface
            ));
        }
        interface_method_sets.insert(iface.iface.clone(), methods);
    }
    for iface in &mixin.implements {
        add_interface(target, &iface.iface)?;
    }
    for interface in &mixin.class.interfaces {
        if let Ok(name) = mixin.class.class_name(*interface as usize) {
            add_interface(target, &name)?;
        }
    }
    if mixin.config.set_source_file {
        if let Some(source) = mixin
            .class
            .attributes
            .iter()
            .find(|attribute| attribute.name == "SourceFile")
        {
            if let Some(target_attribute) = target
                .attributes
                .iter_mut()
                .find(|attribute| attribute.name == "SourceFile")
            {
                target_attribute.data = source.data.clone();
            } else {
                target.attributes.push(source.clone());
            }
        }
    }
    let mut field_map = HashMap::new();
    let mut method_map = HashMap::new();
    for field in &mixin.fields {
        if let Some(shadow_name) = &field.shadow {
            let found = find_field_with_aliases(
                target,
                classes,
                shadow_name,
                &field.shadow_aliases,
                &field.descriptor,
            )?
                .ok_or_else(|| {
                    format!("shadow field {} {} not found", shadow_name, field.descriptor)
                })?;
            if field.mutable && found.0 == target_name {
                if let Some(target_field) = target
                    .fields
                    .iter_mut()
                    .find(|f| f.name == found.2 && f.descriptor == found.3)
                {
                    target_field.access &= !0x0010;
                }
            }
            field_map.insert(
                (field.name.clone(), field.descriptor.clone()),
                (found.2.clone(), found.3.clone()),
            );
        } else {
            let new_name = if field.unique
                || target
                    .fields
                    .iter()
                    .any(|f| f.name == field.name && f.descriptor == field.descriptor)
            {
                let base = format!("nclr$mixin${simple}${}", field.name);
                unique_field_name(target, &base)
            } else {
                field.name.clone()
            };
            let mut attributes = Vec::new();
            if let Some(value) = &field.constant_value {
                let index = match value {
                    ConstantValue::Int(v) => target.integer(*v)?,
                    ConstantValue::Float(v) => target.float(*v)?,
                    ConstantValue::Long(v) => target.long(*v)?,
                    ConstantValue::Double(v) => target.double(*v)?,
                    ConstantValue::String(v) => target.string(v)?,
                };
                attributes.push(Attribute {
                    name: "ConstantValue".into(),
                    data: index.to_be_bytes().to_vec(),
                });
            }
            target.fields.push(Field {
                access: field.access,
                name: new_name.clone(),
                descriptor: field.descriptor.clone(),
                attributes,
            });
            field_map.insert(
                (field.name.clone(), field.descriptor.clone()),
                (new_name, field.descriptor.clone()),
            );
        }
    }
    let mut regular_methods: Vec<(
        &MixinMethod,
        String,
        Option<usize>,
        u16,
        bool,
        Option<String>,
    )> = Vec::new();
    let mut accessors = Vec::new();
    let mut invokers = Vec::new();
    let mut injector_methods = Vec::new();
    let mut surrogate_methods = Vec::new();
    for method in &mixin.methods {
        if method.name == "<init>" || method.name == "<clinit>" {
            continue;
        }
        if method.surrogate {
            surrogate_methods.push(method);
            continue;
        }
        let mut soft_name = method.name.clone();
        let mut soft_interface = false;
        let mut iface_unique = false;
        for iface in &mixin.implements {
            let methods = interface_method_sets
                .get(&iface.iface)
                .and_then(|value| value.as_ref());
            if method.name.starts_with(&iface.prefix) {
                let real_name = method.name[iface.prefix.len()..].to_owned();
                if let Some(methods) = methods {
                    if !methods.contains(&(real_name.clone(), method.descriptor.clone())) {
                        return Err(format!(
                            "{} does not exist in target interface {}",
                            real_name, iface.iface
                        ));
                    }
                }
                if method.access & 0x0001 == 0 {
                    return Err(format!(
                        "{} cannot implement {} because it is not visible",
                        real_name, iface.iface
                    ));
                }
                soft_name = real_name;
                soft_interface = true;
                iface_unique |= iface.unique;
                break;
            } else if let Some(methods) = methods {
                if methods.contains(&(method.name.clone(), method.descriptor.clone())) {
                    iface_unique |= iface.unique;
                }
            }
        }
        let unique = method.unique || iface_unique;
        if method.intrinsic.is_some() {
            if method.overwrite {
                return Err("@Intrinsic is not compatible with @Overwrite".into());
            }
            if method.access & 0x0008 != 0 {
                return Err("@Intrinsic method cannot be static".into());
            }
            if !soft_interface {
                return Err("@Intrinsic method must be a prefixed interface method".into());
            }
        }
        if let Some(shadow_name) = &method.shadow {
            let found = find_method_with_aliases(
                target,
                classes,
                shadow_name,
                &method.shadow_aliases,
                &method.descriptor,
            )?
                .ok_or_else(|| {
                    format!("shadow method {} {} not found", shadow_name, method.descriptor)
                })?;
            method_map.insert(
                (method.name.clone(), method.descriptor.clone()),
                (found.2.clone(), found.3.clone()),
            );
            continue;
        }
        if let Some(accessor) = &method.accessor {
            method_map.insert(
                (method.name.clone(), method.descriptor.clone()),
                (method.name.clone(), method.descriptor.clone()),
            );
            accessors.push((method, accessor.clone()));
            continue;
        }
        if let Some(invoker) = &method.invoker {
            method_map.insert(
                (method.name.clone(), method.descriptor.clone()),
                (method.name.clone(), method.descriptor.clone()),
            );
            invokers.push((method, invoker.clone()));
            continue;
        }
        let has_injector = !method.injects.is_empty()
            || !method.redirects.is_empty()
            || !method.modify_variables.is_empty()
            || !method.modify_args.is_empty()
            || !method.modify_args_all.is_empty()
            || !method.modify_constants.is_empty()
            || !method.modify_receivers.is_empty()
            || !method.wrap_conditions.is_empty()
            || !method.modify_returns.is_empty()
            || !method.modify_expressions.is_empty()
            || !method.wrap_operations.is_empty()
            || !method.wrap_methods.is_empty();
        if has_injector {
            if method.overwrite {
                return Err(format!(
                    "method {} cannot be both @Overwrite and an injector",
                    method.name
                ));
            }
            if method.code.is_none() {
                return Err(format!("injector method {} has no code", method.name));
            }
            let base = format!("nclr$mixin${simple}${}", method.name);
            let new_name = unique_method_name(target, &base);
            method_map.insert(
                (method.name.clone(), method.descriptor.clone()),
                (new_name.clone(), method.descriptor.clone()),
            );
            injector_methods.push((method, new_name));
            continue;
        }
        if method.code.is_none() {
            if method.access & 0x0400 != 0 {
                continue;
            }
            return Err(format!("mixin method {} has no code", method.name));
        }
        if method.overwrite && unique {
            return Err(format!("method {} cannot be both @Overwrite and @Unique", method.name));
        }
        if soft_interface {
            let target_index = find_method_index(target, &soft_name, &method.descriptor);
            if let Some(intrinsic) = &method.intrinsic {
                if let Some(index) = target_index {
                    if !intrinsic.displace {
                        continue;
                    }
                    let displaced =
                        unique_method_name(target, &format!("nclr$displaced${soft_name}"));
                    target.methods[index].name = displaced.clone();
                    method_map.insert(
                        (method.name.clone(), method.descriptor.clone()),
                        (soft_name.clone(), method.descriptor.clone()),
                    );
                    regular_methods.push((
                        method,
                        soft_name,
                        None,
                        method.access,
                        method.final_,
                        Some(displaced),
                    ));
                    continue;
                }
                method_map.insert(
                    (method.name.clone(), method.descriptor.clone()),
                    (soft_name.clone(), method.descriptor.clone()),
                );
                regular_methods.push((
                    method,
                    soft_name,
                    None,
                    method.access,
                    method.final_,
                    None,
                ));
                continue;
            }
            if unique {
                if let Some(index) = target_index {
                    if method.access & 0x0001 == 0 {
                        let base = format!("nclr$mixin${simple}${}", method.name);
                        let new_name = unique_method_name(target, &base);
                        method_map.insert(
                            (method.name.clone(), method.descriptor.clone()),
                            (new_name.clone(), method.descriptor.clone()),
                        );
                        regular_methods.push((
                            method,
                            new_name,
                            None,
                            method.access,
                            method.final_,
                            None,
                        ));
                    }
                    continue;
                }
            }
            if let Some(index) = target_index {
                let target_static = target.methods[index].access & 0x0008 != 0;
                let mixin_static = method.access & 0x0008 != 0;
                if target_static != mixin_static {
                    return Err("overwrite static modifier mismatch".into());
                }
                let access = conform_method_visibility(
                    mixin,
                    method.access,
                    target.methods[index].access,
                    false,
                )?;
                method_map.insert(
                    (method.name.clone(), method.descriptor.clone()),
                    (soft_name.clone(), method.descriptor.clone()),
                );
                regular_methods.push((
                    method,
                    soft_name,
                    Some(index),
                    access,
                    method.final_,
                    None,
                ));
            } else {
                method_map.insert(
                    (method.name.clone(), method.descriptor.clone()),
                    (soft_name.clone(), method.descriptor.clone()),
                );
                regular_methods.push((
                    method,
                    soft_name,
                    None,
                    method.access,
                    method.final_,
                    None,
                ));
            }
            continue;
        }
        let overwrite_name = method.overwrite_target.as_deref().unwrap_or(&method.name);
        let target_index = if method.overwrite {
            find_method_index_with_aliases(
                target,
                overwrite_name,
                &method.overwrite_aliases,
                &method.descriptor,
            )
        } else {
            find_method_index(target, &method.name, &method.descriptor)
        };
        if method.overwrite && target_index.is_none() {
            return Err(format!(
                "overwrite target {} {} not found",
                overwrite_name, method.descriptor
            ));
        }
        if unique {
            if let Some(index) = target_index {
                if method.access & 0x0001 == 0 {
                    let base = format!("nclr$mixin${simple}${}", method.name);
                    let new_name = unique_method_name(target, &base);
                    method_map.insert(
                        (method.name.clone(), method.descriptor.clone()),
                        (new_name.clone(), method.descriptor.clone()),
                    );
                    regular_methods.push((
                        method,
                        new_name,
                        None,
                        method.access,
                        method.final_,
                        None,
                    ));
                }
                continue;
            }
            method_map.insert(
                (method.name.clone(), method.descriptor.clone()),
                (method.name.clone(), method.descriptor.clone()),
            );
            regular_methods.push((
                method,
                method.name.clone(),
                None,
                method.access,
                method.final_,
                None,
            ));
            continue;
        }
        if let Some(index) = target_index {
            if mixin.config.overwrites_require_annotations && !method.overwrite {
                return Err(format!(
                    "method {} overwrites target without @Overwrite",
                    method.name
                ));
            }
            let target_annotations = target.parse_annotations(&target.methods[index].attributes)?;
            if target_annotations.iter().any(|a| a.kind == FINAL) {
                continue;
            }
            let target_static = target.methods[index].access & 0x0008 != 0;
            let mixin_static = method.access & 0x0008 != 0;
            if target_static != mixin_static {
                return Err("overwrite static modifier mismatch".into());
            }
            let access = conform_method_visibility(
                mixin,
                method.access,
                target.methods[index].access,
                method.overwrite,
            )?;
            let target_method_name = target.methods[index].name.clone();
            method_map.insert(
                (method.name.clone(), method.descriptor.clone()),
                (target_method_name.clone(), method.descriptor.clone()),
            );
            regular_methods.push((
                method,
                target_method_name,
                Some(index),
                access,
                method.final_,
                None,
            ));
        } else {
            let base = format!("nclr$mixin${simple}${}", method.name);
            let new_name = unique_method_name(target, &base);
            method_map.insert(
                (method.name.clone(), method.descriptor.clone()),
                (new_name.clone(), method.descriptor.clone()),
            );
            regular_methods.push((
                method,
                new_name,
                None,
                method.access,
                method.final_,
                None,
            ));
        }
    }
    for (method, new_name, overwrite_index, access, final_, displace_name) in regular_methods {
        let code = method.code.as_ref().ok_or("missing method code")?;
        let mut remapped = remap_code(
            &mixin.class,
            target,
            code,
            &mixin.name,
            &target_name,
            &field_map,
            &method_map,
        )?;
        if let Some(displaced) = displace_name {
            remapped = rewrite_calls_to_method(
                target,
                &remapped,
                &target_name,
                &new_name,
                &method.descriptor,
                &displaced,
            )?;
        }
        if let Some(index) = overwrite_index {
            let target_method = &mut target.methods[index];
            target_method.code = Some(remapped);
            target_method.access = access & !(0x0400 | 0x0100);
            let target_method_name = target_method.name.clone();
            if final_ {
                target.annotate_method(
                    &target_method_name,
                    &method.descriptor,
                    Annotation::new(FINAL),
                )?;
            }
        } else {
            target.methods.push(Method {
                access: access & !(0x0400 | 0x0100),
                name: new_name.clone(),
                descriptor: method.descriptor.clone(),
                attributes: Vec::new(),
                code: Some(remapped),
            });
            if final_ {
                target.annotate_method(&new_name, &method.descriptor, Annotation::new(FINAL))?;
            }
        }
    }
    let mut args_handler_descs: HashMap<(String, String), String> = HashMap::new();
    let mut surrogates_by_name: HashMap<String, Vec<(&MixinMethod, String, String, bool, bool)>> =
        HashMap::new();
    for (method, new_name) in &injector_methods {
        let code = method.code.as_ref().ok_or("missing method code")?;
        let mut remapped = remap_code(
            &mixin.class,
            target,
            code,
            &mixin.name,
            &target_name,
            &field_map,
            &method_map,
        )?;
        let mut handler_desc = method.descriptor.clone();
        if !method.modify_args_all.is_empty() {
            let (new_desc, new_code) = rewrite_args_handler(target, &remapped, &handler_desc)?;
            args_handler_descs.insert(
                (method.name.clone(), method.descriptor.clone()),
                new_desc.clone(),
            );
            method_map.insert(
                (method.name.clone(), method.descriptor.clone()),
                (new_name.clone(), new_desc.clone()),
            );
            method_map.insert(
                (method.name.clone(), new_desc.clone()),
                (new_name.clone(), new_desc.clone()),
            );
            handler_desc = new_desc;
            remapped = new_code;
        }
        target.methods.push(Method {
            access: method.access & !(0x0400 | 0x0100),
            name: new_name.clone(),
            descriptor: handler_desc,
            attributes: Vec::new(),
            code: Some(remapped),
        });
    }
    for surrogate in surrogate_methods {
        let Some((_, _)) = injector_methods
            .iter()
            .find(|(primary, _)| primary.name == surrogate.name)
        else {
            continue;
        };
        let code = surrogate
            .code
            .as_ref()
            .ok_or("surrogate method has no code")?;
        let base = format!("nclr$mixin${simple}${}$surrogate", surrogate.name);
        let new_name = unique_method_name(target, &base);
        let remapped = remap_code(
            &mixin.class,
            target,
            code,
            &mixin.name,
            &target_name,
            &field_map,
            &method_map,
        )?;
        target.methods.push(Method {
            access: surrogate.access & !(0x0400 | 0x0100),
            name: new_name.clone(),
            descriptor: surrogate.descriptor.clone(),
            attributes: Vec::new(),
            code: Some(remapped),
        });
        surrogates_by_name
            .entry(surrogate.name.clone())
            .or_default()
            .push((
                surrogate,
                new_name,
                surrogate.descriptor.clone(),
                surrogate.access & 0x0008 != 0,
                surrogate.access & 0x0002 != 0,
            ));
    }
    for (method, accessor) in accessors {
        if find_method_index(target, &method.name, &method.descriptor).is_some() {
            return Err(format!("accessor {} already exists", method.name));
        }
        let field_name = if accessor.is_empty() {
            derive_member_name(&method.name, &["get", "set", "is"])
        } else {
            accessor.clone()
        };
        let desc = parse_method_desc(&method.descriptor)?;
        let field_desc = if desc.args.is_empty() && desc.ret != "V" {
            desc.ret.clone()
        } else if desc.args.len() == 1 && desc.ret == "V" {
            desc.args[0].clone()
        } else {
            return Err(format!("invalid accessor descriptor {}", method.descriptor));
        };
        let found = find_field_in_chain(target, classes, &field_name, &field_desc)?
            .ok_or_else(|| format!("accessor field {field_name} {field_desc} not found"))?;
        let generated = generate_accessor(
            target,
            method,
            &accessor,
            &found.0,
            found.1,
            &found.2,
            &found.3,
        )?;
        target.methods.push(generated);
    }
    for (method, invoker) in invokers {
        if find_method_index(target, &method.name, &method.descriptor).is_some() {
            return Err(format!("invoker {} already exists", method.name));
        }
        let method_name = if invoker.is_empty() {
            derive_member_name(&method.name, &["call"])
        } else {
            invoker.clone()
        };
        if method_name == "<init>" {
            let generated = generate_constructor_invoker(target, method)?;
            target.methods.push(generated);
            continue;
        }
        let found = find_method_in_chain(target, classes, &method_name, &method.descriptor)?
            .ok_or_else(|| {
                format!("invoker method {method_name} {} not found", method.descriptor)
            })?;
        let generated = generate_invoker(
            target,
            method,
            &invoker,
            &found.0,
            found.1,
            &found.2,
            &found.3,
            found.4,
        )?;
        target.methods.push(generated);
    }
    let mut wrap_method_jobs = Vec::new();
    let mut group_counts: HashMap<String, usize> = HashMap::new();
    for (method, handler_name) in &injector_methods {
        let handler_desc = args_handler_descs
            .get(&(method.name.clone(), method.descriptor.clone()))
            .cloned()
            .unwrap_or_else(|| method.descriptor.clone());
        let handler_static = method.access & 0x0008 != 0;
        let handler_private = method.access & 0x0002 != 0;
        let group_name = method.group.as_ref().map(|group| {
            if group.name.is_empty() {
                mixin.name.clone()
            } else {
                group.name.clone()
            }
        });
        let mut record_group = |count: usize| {
            if let Some(name) = &group_name {
                *group_counts.entry(name.clone()).or_default() += count;
            }
        };
        for inject in &method.injects {
            let mut variants: Vec<(&MixinMethod, &str, &str, bool, bool)> = vec![(
                method,
                handler_name.as_str(),
                handler_desc.as_str(),
                handler_static,
                handler_private,
            )];
            if let Some(surrogates) = surrogates_by_name.get(&method.name) {
                for (surrogate, name, desc, static_, private) in surrogates {
                    variants.push((
                        *surrogate,
                        name.as_str(),
                        desc.as_str(),
                        *static_,
                        *private,
                    ));
                }
            }
            let snapshot = target.clone();
            let redirects_snapshot = ctx.redirects.clone();
            let shares_snapshot = ctx.shares.clone();
            let mut last_error = None;
            let mut applied = None;
            for (variant_method, variant_name, variant_desc, variant_static, variant_private) in
                variants
            {
                match apply_inject(
                    target,
                    mixin,
                    variant_method,
                    variant_name,
                    variant_desc,
                    variant_static,
                    variant_private,
                    inject,
                    classes,
                    &class_names,
                    ctx,
                ) {
                    Ok(count) => {
                        applied = Some(count);
                        break;
                    }
                    Err(error) => {
                        last_error = Some(error);
                        *target = snapshot.clone();
                        *ctx.redirects = redirects_snapshot.clone();
                        *ctx.shares = shares_snapshot.clone();
                    }
                }
            }
            let count = applied.ok_or_else(|| {
                last_error.unwrap_or_else(|| "inject handler failed".to_owned())
            })?;
            record_group(count);
        }
        for redirect in &method.redirects {
            let count = apply_redirect(
                target,
                mixin,
                method,
                handler_name,
                &handler_desc,
                handler_static,
                handler_private,
                redirect,
                classes,
                &class_names,
                ctx,
            )?;
            record_group(count);
        }
        for info in &method.modify_variables {
            let count = apply_modify_variable(
                target,
                mixin,
                method,
                handler_name,
                &handler_desc,
                handler_static,
                handler_private,
                info,
                classes,
                &class_names,
                ctx,
            )?;
            record_group(count);
        }
        for info in &method.modify_args {
            let count = apply_modify_arg(
                target,
                mixin,
                method,
                handler_name,
                &handler_desc,
                handler_static,
                handler_private,
                info,
                classes,
                &class_names,
                ctx,
            )?;
            record_group(count);
        }
        for info in &method.modify_args_all {
            let count = apply_modify_args(
                target,
                mixin,
                method,
                handler_name,
                &handler_desc,
                handler_static,
                handler_private,
                info,
                classes,
                &class_names,
                ctx,
            )?;
            record_group(count);
        }
        for info in &method.modify_constants {
            let count = apply_modify_constant(
                target,
                mixin,
                method,
                handler_name,
                &handler_desc,
                handler_static,
                handler_private,
                info,
                classes,
                &class_names,
                ctx,
            )?;
            record_group(count);
        }
        for info in &method.modify_receivers {
            let count = apply_modify_receiver(
                target,
                mixin,
                method,
                handler_name,
                &handler_desc,
                handler_static,
                handler_private,
                info,
                classes,
                &class_names,
                ctx,
            )?;
            record_group(count);
        }
        for info in &method.wrap_conditions {
            let count = apply_wrap_with_condition(
                target,
                mixin,
                method,
                handler_name,
                &handler_desc,
                handler_static,
                handler_private,
                info,
                classes,
                &class_names,
                ctx,
            )?;
            record_group(count);
        }
        for info in &method.modify_returns {
            let count = apply_modify_return(
                target,
                mixin,
                method,
                handler_name,
                &handler_desc,
                handler_static,
                handler_private,
                info,
                classes,
                &class_names,
                ctx,
            )?;
            record_group(count);
        }
        for info in &method.modify_expressions {
            let count = apply_modify_expression(
                target,
                mixin,
                method,
                handler_name,
                &handler_desc,
                handler_static,
                handler_private,
                info,
                classes,
                &class_names,
                ctx,
            )?;
            record_group(count);
        }
        for info in &method.wrap_operations {
            let count = apply_wrap_operation(
                target,
                mixin,
                method,
                handler_name,
                &handler_desc,
                handler_static,
                handler_private,
                info,
                classes,
                &class_names,
                ctx,
            )?;
            record_group(count);
        }
        for info in &method.wrap_methods {
            wrap_method_jobs.push((
                method,
                handler_name.clone(),
                handler_desc.clone(),
                handler_static,
                handler_private,
                info.clone(),
                group_name.clone(),
            ));
        }
    }
    for (method, handler_name, handler_desc, handler_static, handler_private, info, group_name) in
        wrap_method_jobs
    {
        let count = apply_wrap_method(
            target,
            mixin,
            method,
            &handler_name,
            &handler_desc,
            handler_static,
            handler_private,
            &info,
            classes,
            &class_names,
            ctx,
        )?;
        if let Some(name) = group_name {
            *group_counts.entry(name).or_default() += count;
        }
    }
    let mut final_targets: HashSet<usize> = HashSet::new();
    for (method, handler_name) in &injector_methods {
        if !method.final_ {
            continue;
        }
        let handler_desc = args_handler_descs
            .get(&(method.name.clone(), method.descriptor.clone()))
            .cloned()
            .unwrap_or_else(|| method.descriptor.clone());
        let mut selectors: Vec<(&[String], &[DescInfo])> = Vec::new();
        for info in &method.injects {
            selectors.push((&info.methods, &info.desc_targets));
        }
        for info in &method.redirects {
            selectors.push((&info.methods, &info.desc_targets));
        }
        for info in &method.modify_variables {
            selectors.push((&info.methods, &info.desc_targets));
        }
        for info in &method.modify_args {
            selectors.push((&info.methods, &info.desc_targets));
        }
        for info in &method.modify_args_all {
            selectors.push((&info.methods, &info.desc_targets));
        }
        for info in &method.modify_constants {
            selectors.push((&info.methods, &info.desc_targets));
        }
        for info in &method.modify_receivers {
            selectors.push((&info.methods, &info.desc_targets));
        }
        for info in &method.wrap_conditions {
            selectors.push((&info.methods, &info.desc_targets));
        }
        for info in &method.modify_returns {
            selectors.push((&info.methods, &info.desc_targets));
        }
        for info in &method.modify_expressions {
            selectors.push((&info.methods, &info.desc_targets));
        }
        for info in &method.wrap_operations {
            selectors.push((&info.methods, &info.desc_targets));
        }
        for info in &method.wrap_methods {
            selectors.push((&info.methods, &info.desc_targets));
        }
        for (methods, desc_targets) in selectors {
            let indices = select_methods_for(
                target,
                &class_names,
                methods,
                desc_targets,
                handler_name,
                &handler_desc,
            )?;
            final_targets.extend(indices);
        }
    }
    for index in final_targets {
        mark_method_final(target, index)?;
    }
    for (name, count) in &group_counts {
        let mut min = 1usize;
        let mut max = usize::MAX;
        for method in &mixin.methods {
            let Some(group) = &method.group else {
                continue;
            };
            let group_name = if group.name.is_empty() {
                mixin.name.as_str()
            } else {
                group.name.as_str()
            };
            if group_name != name {
                continue;
            }
            if let Some(value) = group.min {
                min = min.max(value as usize);
            }
            if let Some(value) = group.max {
                max = max.min(value as usize);
            }
        }
        if *count < min {
            return Err(format!(
                "injector group {name} expected {min} invocation(s) but only {count} succeeded"
            ));
        }
        if *count > max {
            return Err(format!(
                "injector group {name} maximum of {max} invocation(s) allowed but {count} succeeded"
            ));
        }
    }
    if let Some(clinit) = &mixin.clinit {
        apply_clinit(
            target,
            mixin,
            clinit,
            &target_name,
            &simple,
            &field_map,
            &method_map,
        )?;
    }
    apply_initialisers(target, mixin, &field_map, &method_map)?;
    Ok(())
}

fn find_super_call_in_decoded(
    class: &ClassFile,
    decoded: &DecodedCode,
    this_name: &str,
    super_name: &str,
) -> Option<usize> {
    for (index, insn) in decoded.insns.iter().enumerate() {
        if let Insn::Invoke(0xb7, constant, _) = insn {
            if let Ok((owner, name, _)) = resolve_method_ref(class, *constant) {
                if name == "<init>" && (owner == super_name || owner == this_name) {
                    return Some(index);
                }
            }
        }
    }
    None
}

fn initialiser_insn_allowed(insn: &Insn) -> bool {
    match insn {
        Insn::Op(op) => {
            if *op == 0x2a {
                return true;
            }
            if (0x15..=0x19).contains(op)
                || (0x1a..=0x35).contains(op)
                || (0x36..=0x3a).contains(op)
                || (0x3b..=0x4e).contains(op)
                || (0x2e..=0x35).contains(op)
                || (0x4f..=0x56).contains(op)
                || (0x99..=0xa9).contains(op)
                || (0xaa..=0xb1).contains(op)
                || matches!(*op, 0xbf | 0xc2 | 0xc3 | 0xc6..=0xc9)
            {
                return false;
            }
            true
        }
        Insn::Local(op, slot) => *op == 0x19 && *slot == 0,
        Insn::Iinc(_, _) => false,
        Insn::Branch(_, _) | Insn::TableSwitch { .. } | Insn::LookupSwitch { .. } => false,
        Insn::Invoke(op, _, _) => *op != 0xba,
        Insn::Cp(_, _) | Insn::MultiANewArray(_, _) => true,
        Insn::Byte(_, _) | Insn::Short(_, _) | Insn::Ldc(_) | Insn::Ldc2W(_) => true,
    }
}

fn apply_initialisers(
    target: &mut ClassFile,
    mixin: &MixinInfo,
    field_map: &HashMap<(String, String), (String, String)>,
    method_map: &HashMap<(String, String), (String, String)>,
) -> Result<(), String> {
    let Some(init) = &mixin.init else {
        return Ok(());
    };
    let decoded = decode_code(init)?;
    if !decoded.handlers.is_empty() {
        return Ok(());
    }
    let mixin_name = mixin.class.this_name()?;
    let mixin_super = mixin.class.super_name()?;
    let Some(super_call) =
        find_super_call_in_decoded(&mixin.class, &decoded, &mixin_name, &mixin_super)
    else {
        return Ok(());
    };
    let start = super_call + 1;
    let end = decoded
        .insns
        .iter()
        .enumerate()
        .skip(start)
        .find(|(_, insn)| matches!(insn, Insn::Op(0xb1)))
        .map(|(index, _)| index)
        .unwrap_or(decoded.insns.len());
    let slice = &decoded.insns[start..end];
    if slice.is_empty() {
        return Ok(());
    }
    for insn in slice {
        if !initialiser_insn_allowed(insn) {
            return Err("unsupported instruction in mixin field initializer".into());
        }
    }
    let init_code = encode_code(&DecodedCode {
        max_stack: decoded.max_stack,
        max_locals: decoded.max_locals,
        insns: slice.to_vec(),
        handlers: Vec::new(),
        positions: Vec::new(),
        code_len: 0,
    })?;
    let target_name = target.this_name()?;
    let remapped = remap_code(
        &mixin.class,
        target,
        &init_code,
        &mixin.name,
        &target_name,
        field_map,
        method_map,
    )?;
    let remapped_decoded = decode_code(&remapped)?;
    let super_name = target.super_name()?;
    let snapshot = target.clone();
    for method in &mut target.methods {
        if method.name != "<init>" {
            continue;
        }
        let Some(code) = &method.code else {
            continue;
        };
        let mut decoded = decode_code(code)?;
        let Some(super_call) =
            find_super_call_in_decoded(&snapshot, &decoded, &target_name, &super_name)
        else {
            continue;
        };
        if let Insn::Invoke(0xb7, constant, _) = &decoded.insns[super_call] {
            let (owner, _, _) = resolve_method_ref(&snapshot, *constant)?;
            if owner == target_name {
                continue;
            }
        }
        let pos = super_call + 1;
        splice(
            &mut decoded.insns,
            &mut decoded.handlers,
            pos,
            remapped_decoded.insns.clone(),
        );
        decoded.max_stack = decoded
            .max_stack
            .max(remapped_decoded.max_stack)
            .max(16);
        method.code = Some(encode_code(&decoded)?);
    }
    Ok(())
}

fn apply_clinit(
    target: &mut ClassFile,
    mixin: &MixinInfo,
    clinit: &Code,
    target_name: &str,
    simple: &str,
    field_map: &HashMap<(String, String), (String, String)>,
    method_map: &HashMap<(String, String), (String, String)>,
) -> Result<(), String> {
    let decoded = decode_code(clinit)?;
    if decoded
        .insns
        .iter()
        .all(|insn| matches!(insn, Insn::Op(0xb1)))
    {
        return Ok(());
    }
    let helper_name = unique_method_name(target, &format!("nclr$mixin${simple}$clinit"));
    let remapped = remap_code(
        &mixin.class,
        target,
        clinit,
        &mixin.name,
        target_name,
        field_map,
        method_map,
    )?;
    target.methods.push(Method {
        access: 0x000a,
        name: helper_name.clone(),
        descriptor: "()V".into(),
        attributes: Vec::new(),
        code: Some(remapped),
    });
    let helper_ref = target.methodref(target_name, &helper_name, "()V", false)?;
    let call = Insn::Invoke(0xb8, helper_ref, 0);
    if let Some(index) = find_method_index(target, "<clinit>", "()V") {
        let code = target.methods[index]
            .code
            .clone()
            .ok_or("target clinit has no code")?;
        let mut decoded = decode_code(&code)?;
        let pos = decoded
            .insns
            .iter()
            .position(|insn| matches!(insn, Insn::Op(0xb1)))
            .unwrap_or(decoded.insns.len());
        splice(&mut decoded.insns, &mut decoded.handlers, pos, vec![call]);
        decoded.max_stack = decoded.max_stack.max(1);
        target.methods[index].code = Some(encode_code(&decoded)?);
    } else {
        let code = encode_code(&DecodedCode {
            max_stack: 1,
            max_locals: 0,
            insns: vec![call, Insn::Op(0xb1)],
            handlers: Vec::new(),
            positions: Vec::new(),
            code_len: 0,
        })?;
        target.methods.push(Method {
            access: 0x0008,
            name: "<clinit>".into(),
            descriptor: "()V".into(),
            attributes: Vec::new(),
            code: Some(code),
        });
    }
    Ok(())
}

fn build_inject_fragment(
    target: &mut ClassFile,
    target_name: &str,
    target_method_name: &str,
    target_desc: &str,
    target_static: bool,
    handler_name: &str,
    handler_desc: &str,
    handler_static: bool,
    handler_private: bool,
    extra_sources: &[ArgSource],
    return_value_local: Option<u16>,
    cancellable: bool,
    next_local: &mut u16,
) -> Result<Vec<Insn>, String> {
    let mut asm = Asm::new();
    let target_sig = parse_method_desc(target_desc)?;
    let callback = if target_sig.ret == "V" {
        CALLBACK_INFO
    } else {
        CALLBACK_RETURNABLE
    };
    let ci_slot = *next_local;
    *next_local += 1;
    if let Some(slot) = return_value_local {
        asm.emit(Insn::Local(store_op(&target_sig.ret), slot));
    }
    let callback_class = target.class(callback)?;
    let callback_ctor = if target_sig.ret == "V" {
        target.methodref(callback, "<init>", "(Ljava/lang/String;Z)V", false)?
    } else {
        target.methodref(
            callback,
            "<init>",
            "(Ljava/lang/String;ZLjava/lang/Object;)V",
            false,
        )?
    };
    asm.emit(Insn::Cp(0xbb, callback_class));
    asm.emit(Insn::Op(0x59));
    let name_index = target.string(target_method_name)?;
    asm.emit(Insn::Ldc(name_index));
    asm.emit(Insn::Op(if cancellable { 0x04 } else { 0x03 }));
    if target_sig.ret != "V" {
        if let Some(slot) = return_value_local {
            emit_boxed_local(target, &mut asm, &target_sig.ret, slot)?;
        } else {
            emit_boxed_default(target, &mut asm, &target_sig.ret)?;
        }
    }
    asm.emit(Insn::Invoke(0xb7, callback_ctor, 0));
    asm.emit(Insn::Local(0x3a, ci_slot));
    let mut sources = extra_sources.to_vec();
    sources.push(ArgSource::Local(ci_slot, format!("L{callback};")));
    let target_slots = target_arg_slots(target_desc, target_static)?;
    emit_handler_invoke(
        target,
        &mut asm,
        target_name,
        handler_name,
        handler_desc,
        handler_static,
        handler_private,
        &sources,
        &target_slots,
        &[],
        false,
        next_local,
    )?;
    let is_cancelled = target.methodref(callback, "isCancelled", "()Z", false)?;
    asm.emit(Insn::Local(0x19, ci_slot));
    asm.emit(Insn::Invoke(0xb6, is_cancelled, 0));
    let continue_label = asm.label();
    asm.branch(0x99, continue_label);
    if target_sig.ret == "V" {
        asm.emit(Insn::Op(0xb1));
    } else {
        let get_return = target.methodref(
            callback,
            "getReturnValue",
            "()Ljava/lang/Object;",
            false,
        )?;
        asm.emit(Insn::Local(0x19, ci_slot));
        asm.emit(Insn::Invoke(0xb6, get_return, 0));
        emit_unboxed_return(target, &mut asm, &target_sig.ret)?;
    }
    asm.bind(continue_label);
    if let Some(slot) = return_value_local {
        asm.emit(Insn::Local(load_op(&target_sig.ret), slot));
    }
    asm.finish()
}

fn apply_inject(
    target: &mut ClassFile,
    mixin: &MixinInfo,
    method: &MixinMethod,
    handler_name: &str,
    handler_desc: &str,
    handler_static: bool,
    handler_private: bool,
    inject: &InjectInfo,
    _classes: &BTreeMap<String, Vec<u8>>,
    class_names: &[String],
    ctx: &mut MixinContext,
) -> Result<usize, String> {
    let target_name = target.this_name()?;
    let handler_sig = parse_method_desc(handler_desc)?;
    if handler_sig.ret != "V" {
        return Err("inject handler must return void".into());
    }
    let mut injected = 0usize;
    let indices = select_methods_for(
        target,
        class_names,
        &inject.methods,
        &inject.desc_targets,
        handler_name,
        handler_desc,
    )?;
    {
        for index in indices {
            ensure_share_slots_for_handler(target, index, mixin, method, ctx)?;
    let target_method = target.methods[index].clone();
    let slice_resolver = SliceResolver { target_method: &target_method, method };
            let target_desc = target_method.descriptor.clone();
            let target_static = target_method.access & 0x0008 != 0;
            let target_method_name = target_method.name.clone();
            let target_sig = parse_method_desc(&target_desc)?;
            let callback = if target_sig.ret == "V" {
                CALLBACK_INFO
            } else {
                CALLBACK_RETURNABLE
            };
            let callback_desc = format!("L{callback};");
            if handler_sig.args.last().map(String::as_str) != Some(callback_desc.as_str()) {
                return Err("inject handler missing CallbackInfo".into());
            }
            let extra_handler_args = &handler_sig.args[..handler_sig.args.len() - 1];
            for at in &inject.ats {
                let point = at.value.to_ascii_uppercase();
                let code = target.methods[index]
                    .code
                    .clone()
                    .ok_or("target method has no code")?;
                let mut decoded = decode_code(&code)?;
                let super_call = find_super_call(target, &decoded, &target_method);
                let slice = select_slice(&inject.slices, at, false)?;
                let mut positions = match point.as_str() {
                    "HEAD" => {
                        if at.ordinal >= 0 {
                            return Err("HEAD does not accept ordinal".into());
                        }
                        vec![0]
                    }
                    "RETURN" | "TAIL" => select_return_positions(&decoded, at)?,
                    "INVOKE" | "INVOKE_ASSIGN" | "INVOKE_STRING" => find_invoke_positions(
                        target,
                        &decoded,
                        at,
                        slice,
                        ctx.redirects,
                        Some(&slice_resolver),
                    )?,
                    "FIELD" => find_field_positions(target, &decoded, at, slice, Some(&slice_resolver))?,
                    "CONSTANT" => find_constant_positions(target, &decoded, at, slice, Some(&slice_resolver))?,
                    "JUMP" => find_jump_positions(target, &decoded, at, slice, Some(&slice_resolver))?,
                    "NEW" => find_new_positions(target, &decoded, at, slice, Some(&slice_resolver))?,
                    "MIXINEXTRAS:EXPRESSION" => find_expression_positions(
                        target,
                        &target_method,
                        &decoded,
                        at,
                        method,
                        slice,
                        Some(&slice_resolver),
                    )?,
                    other => return Err(format!("unsupported inject point {other}")),
                };
                positions = filter_slice(target, &decoded, slice, positions, Some(&slice_resolver))?;
                let offset = at_shift_offset(at)?;
                if offset != 0 {
                    if point == "RETURN" || point == "TAIL" {
                        return Err("shift on RETURN/TAIL is not supported".into());
                    }
                    positions = positions
                        .into_iter()
                        .map(|pos| shift_position(pos, decoded.insns.len(), offset))
                        .collect::<Result<Vec<_>, _>>()?;
                }
                let is_return = point == "RETURN" || point == "TAIL";
                injected += positions.len();
                let mut next_local = decoded.max_locals;
                for pos in positions.into_iter().rev() {
                    let pc = position_pc(&decoded, pos);
                    let extra_sources = parse_extra_args(
                        target,
                        &target_method,
                        &target_desc,
                        extra_handler_args,
                        &method.parameter_annotations,
                        &method.parameter_generics,
                        &mixin.name,
                        0,
                        pc,
                        ctx,
                    )?;
                    check_handler_staticness(
                        target_static,
                        handler_static,
                        &target_method_name,
                        pos,
                        super_call,
                    )?;
                    let mut local = next_local;
                    let return_value_local = if is_return && target_sig.ret != "V" {
                        let slot = local;
                        local += type_width(&target_sig.ret) as u16;
                        Some(slot)
                    } else {
                        None
                    };
                    let fragment = build_inject_fragment(
                        target,
                        &target_name,
                        &target_method_name,
                        &target_desc,
                        target_static,
                        handler_name,
                        handler_desc,
                        handler_static,
                        handler_private,
                        &extra_sources,
                        return_value_local,
                        inject.cancellable,
                        &mut local,
                    )?;
                    next_local = next_local.max(local);
                    splice(&mut decoded.insns, &mut decoded.handlers, pos, fragment);
                }
                decoded.max_locals = next_local;
                decoded.max_stack = decoded.max_stack.max(16);
                target.methods[index].code = Some(encode_code(&decoded)?);
            }
        }
    }
    check_injection_count(
        injected,
        required_injections(mixin, inject.require),
        inject.allow,
    )?;
    Ok(injected)
}

fn validate_redirect_handler(
    class: &ClassFile,
    target_method: &Method,
    target_desc: &str,
    handler_desc: &str,
    param_annotations: &[Vec<Annotation>],
    parameter_generics: &[Option<String>],
    mixin_name: &str,
    pc: usize,
    expected: &[String],
    expected_ret: &str,
    ctx: &MixinContext,
) -> Result<Vec<ArgSource>, String> {
    let handler = parse_method_desc(handler_desc)?;
    if handler.ret != expected_ret {
        return Err("redirect handler return type mismatch".into());
    }
    let target_sig = parse_method_desc(target_desc)?;
    let mut sources = Vec::new();
    let mut expected_index = 0usize;
    let mut target_arg_index = 0usize;
    for (param_index, ty) in handler.args.iter().enumerate() {
        let generic = parameter_generics
            .get(param_index)
            .and_then(|value| value.as_deref());
        if let Some(annotation) = handler_param_local_annotation(param_annotations, param_index)
            .or_else(|| handler_param_share_annotation(param_annotations, param_index))
        {
            sources.push(resolve_handler_param_source(
                class,
                target_method,
                pc,
                ty,
                generic,
                annotation,
                mixin_name,
                ctx,
            )?);
        } else if expected_index < expected.len() {
            if expected[expected_index] != *ty
                && !(param_has_coerce(param_annotations, param_index)
                    && can_coerce(ty, &expected[expected_index]))
            {
                return Err("redirect handler argument type mismatch".into());
            }
            sources.push(ArgSource::Expected(expected_index));
            expected_index += 1;
        } else {
            let target_ty = target_sig
                .args
                .get(target_arg_index)
                .ok_or("redirect handler captures too many target arguments")?;
            if target_ty != ty
                && !(param_has_coerce(param_annotations, param_index)
                    && can_coerce(ty, target_ty))
            {
                return Err("redirect handler target argument type mismatch".into());
            }
            sources.push(ArgSource::TargetArg(target_arg_index));
            target_arg_index += 1;
        }
    }
    if expected_index != expected.len() {
        return Err("redirect handler missing callee arguments".into());
    }
    Ok(sources)
}

fn allocate_expected_slots(
    next_local: &mut u16,
    expected: &[String],
) -> Vec<(u16, String)> {
    let mut slots = Vec::new();
    for ty in expected {
        slots.push((*next_local, ty.clone()));
        *next_local += type_width(ty) as u16;
    }
    slots
}

fn apply_redirect(
    target: &mut ClassFile,
    mixin: &MixinInfo,
    method: &MixinMethod,
    handler_name: &str,
    handler_desc: &str,
    handler_static: bool,
    handler_private: bool,
    redirect: &RedirectInfo,
    _classes: &BTreeMap<String, Vec<u8>>,
    class_names: &[String],
    ctx: &mut MixinContext,
) -> Result<usize, String> {
    let target_name = target.this_name()?;
    let mut injected = 0usize;
    let indices = select_methods_for(
        target,
        class_names,
        &redirect.methods,
        &redirect.desc_targets,
        handler_name,
        handler_desc,
    )?;
    {
        for index in indices {
            ensure_share_slots_for_handler(target, index, mixin, method, ctx)?;
    let target_method = target.methods[index].clone();
    let slice_resolver = SliceResolver { target_method: &target_method, method };
            let target_desc = target_method.descriptor.clone();
            let target_static = target_method.access & 0x0008 != 0;
            let target_method_name = target_method.name.clone();
            let target_slots = target_arg_slots(&target_desc, target_static)?;
            for at in &redirect.ats {
                let point = at.value.to_ascii_uppercase();
                if at.shift.is_some() && at.shift.as_deref() != Some("NONE") {
                    return Err("redirect shift is not supported".into());
                }
                let code = target.methods[index]
                    .code
                    .clone()
                    .ok_or("target method has no code")?;
                let mut decoded = decode_code(&code)?;
                let super_call = find_super_call(target, &decoded, &target_method);
                let slice = select_slice(&redirect.slices, at, true)?;
                let positions = match point.as_str() {
                    "INVOKE" | "INVOKE_ASSIGN" | "INVOKE_STRING" => find_invoke_positions(
                        target,
                        &decoded,
                        at,
                        slice,
                        ctx.redirects,
                        Some(&slice_resolver),
                    )?,
                    "FIELD" => find_field_positions(target, &decoded, at, slice, Some(&slice_resolver))?,
                    "NEW" => find_new_positions(target, &decoded, at, slice, Some(&slice_resolver))?,
                    "MIXINEXTRAS:EXPRESSION" => find_expression_positions(
                        target,
                        &target_method,
                        &decoded,
                        at,
                        method,
                        slice,
                        Some(&slice_resolver),
                    )?,
                    other => return Err(format!("unsupported redirect point {other}")),
                };
                injected += positions.len();
                let mut next_local = decoded.max_locals;
                for pos in positions.into_iter().rev() {
                    let pc = position_pc(&decoded, pos);
                    let effective_point = if point == "MIXINEXTRAS:EXPRESSION" {
                        match &decoded.insns[pos] {
                            Insn::Cp(0xbb, _) => "NEW",
                            Insn::Invoke(..) => "INVOKE",
                            Insn::Cp(op, _) if matches!(op, 0xb2..=0xb5) => "FIELD",
                            _ => return Err("unsupported redirect expression target".into()),
                        }
                    } else {
                        point.as_str()
                    };
                    if effective_point == "NEW" {
                        let expected_ctor_desc = if let Some(desc) = &at.desc {
                            Some(format!("({})V", desc.args.join("")))
                        } else if let Some(target_sel) = at.target.as_deref().filter(|t| t.starts_with('(')) {
                            let close = target_sel.find(')').unwrap_or(1);
                            Some(format!("({})V", &target_sel[1..close]))
                        } else {
                            None
                        };
                        let Some((init_pos, owner, ctor_desc)) = find_init_for_new(
                            target,
                            &decoded,
                            pos,
                            expected_ctor_desc.as_deref(),
                        )? else {
                            return Err("redirect NEW constructor call not found".into());
                        };
                        let ctor_sig = parse_method_desc(&ctor_desc)?;
                        let expected = ctor_sig.args.clone();
                        let expected_ret = format!("L{owner};");
                        let sources = validate_redirect_handler(
                            target,
                            &target_method,
                            &target_desc,
                            handler_desc,
                            &method.parameter_annotations,
                            &method.parameter_generics,
                            &mixin.name,
                            pc,
                            &expected,
                            &expected_ret,
                            ctx,
                        )?;
                        check_handler_staticness(
                            target_static,
                            handler_static,
                            &target_method_name,
                            pos,
                            super_call,
                        )?;
                        let is_dup = matches!(decoded.insns.get(pos + 1), Some(Insn::Op(0x59)));
                        let expected_slots = allocate_expected_slots(&mut next_local, &expected);
                        let mut asm = Asm::new();
                        for i in (0..expected.len()).rev() {
                            asm.emit(Insn::Local(store_op(&expected[i]), expected_slots[i].0));
                        }
                        emit_handler_invoke(
                            target,
                            &mut asm,
                            &target_name,
                            handler_name,
                            handler_desc,
                            handler_static,
                            handler_private,
                            &sources,
                            &target_slots,
                            &expected_slots,
                            false,
                            &mut next_local,
                        )?;
                        if !is_dup {
                            asm.emit(Insn::Op(0x57));
                        }
                        let fragment = asm.finish()?;
                        if is_dup {
                            remove_insn(&mut decoded.insns, &mut decoded.handlers, pos + 1);
                        }
                        remove_insn(&mut decoded.insns, &mut decoded.handlers, pos);
                        let init_pos = init_pos - 1 - usize::from(is_dup);
                        replace(
                            &mut decoded.insns,
                            &mut decoded.handlers,
                            init_pos,
                            fragment,
                        );
                        continue;
                    }
                    let original_callee = match &decoded.insns[pos] {
                        Insn::Invoke(_, constant, _) => {
                            let (owner, name, desc) = resolve_method_ref(target, *constant)?;
                            Some((owner, name, desc))
                        }
                        _ => None,
                    };
                    let (expected, expected_ret, original) = match &decoded.insns[pos] {
                        Insn::Invoke(op, constant, count) => {
                            let (owner, name, desc) = resolve_method_ref(target, *constant)?;
                            if name == "<init>" {
                                return Err("redirect of constructor is not supported".into());
                            }
                            let sig = parse_method_desc(&desc)?;
                            let mut expected = Vec::new();
                            if *op != 0xb8 {
                                expected.push(format!("L{owner};"));
                            }
                            expected.extend(sig.args.clone());
                            (
                                expected,
                                sig.ret.clone(),
                                Insn::Invoke(*op, *constant, *count),
                            )
                        }
                        Insn::Cp(op, constant) if matches!(op, 0xb2..=0xb5) => {
                            let (owner, _, desc) = resolve_field_ref(target, *constant)?;
                            let (expected, ret) = match *op {
                                0xb2 => (Vec::new(), desc.clone()),
                                0xb4 => (vec![format!("L{owner};")], desc.clone()),
                                0xb3 => (vec![desc.clone()], "V".to_owned()),
                                0xb5 => (vec![format!("L{owner};"), desc.clone()], "V".to_owned()),
                                _ => return Err("unsupported field redirect opcode".into()),
                            };
                            (expected, ret, Insn::Cp(*op, *constant))
                        }
                        _ => return Err("redirect target is not an invoke or field".into()),
                    };
                    let sources = validate_redirect_handler(
                        target,
                        &target_method,
                        &target_desc,
                        handler_desc,
                        &method.parameter_annotations,
                        &method.parameter_generics,
                        &mixin.name,
                        pc,
                        &expected,
                        &expected_ret,
                        ctx,
                    )?;
                    check_handler_staticness(
                        target_static,
                        handler_static,
                        &target_method_name,
                        pos,
                        super_call,
                    )?;
                    let expected_slots = allocate_expected_slots(&mut next_local, &expected);
                    let mut asm = Asm::new();
                    for i in (0..expected.len()).rev() {
                        asm.emit(Insn::Local(store_op(&expected[i]), expected_slots[i].0));
                    }
                    emit_handler_invoke(
                        target,
                        &mut asm,
                        &target_name,
                        handler_name,
                        handler_desc,
                        handler_static,
                        handler_private,
                        &sources,
                        &target_slots,
                        &expected_slots,
                        false,
                        &mut next_local,
                    )?;
                    let fragment = asm.finish()?;
                    replace(&mut decoded.insns, &mut decoded.handlers, pos, fragment);
                    if let Some((owner, name, desc)) = original_callee {
                        ctx.redirects
                            .entry((
                                target_name.clone(),
                                handler_name.to_owned(),
                                handler_desc.to_owned(),
                            ))
                            .or_insert((owner, name, desc));
                    }
                    let _ = original;
                }
                decoded.max_locals = next_local;
                decoded.max_stack = decoded.max_stack.max(16);
                target.methods[index].code = Some(encode_code(&decoded)?);
            }
        }
    }
    check_injection_count(
        injected,
        required_injections(mixin, redirect.require),
        redirect.allow,
    )?;
    Ok(injected)
}

fn local_insn(insn: &Insn) -> Option<(u8, u16)> {
    match insn {
        Insn::Local(op, slot) => Some((*op, *slot)),
        Insn::Op(op) => {
            let (base, slot) = match *op {
                0x1a..=0x1d => (0x15, *op - 0x1a),
                0x1e..=0x21 => (0x16, *op - 0x1e),
                0x22..=0x25 => (0x17, *op - 0x22),
                0x26..=0x29 => (0x18, *op - 0x26),
                0x2a..=0x2d => (0x19, *op - 0x2a),
                0x3b..=0x3e => (0x36, *op - 0x3b),
                0x3f..=0x42 => (0x37, *op - 0x3f),
                0x43..=0x46 => (0x38, *op - 0x43),
                0x47..=0x4a => (0x39, *op - 0x47),
                0x4b..=0x4e => (0x3a, *op - 0x4b),
                _ => return None,
            };
            Some((base, slot as u16))
        }
        _ => None,
    }
}

fn apply_modify_variable(
    target: &mut ClassFile,
    mixin: &MixinInfo,
    method: &MixinMethod,
    handler_name: &str,
    handler_desc: &str,
    handler_static: bool,
    handler_private: bool,
    info: &ModifyVariableInfo,
    _classes: &BTreeMap<String, Vec<u8>>,
    class_names: &[String],
    ctx: &mut MixinContext,
) -> Result<usize, String> {
    let target_name = target.this_name()?;
    let handler = parse_method_desc(handler_desc)?;
    if handler.args.is_empty() {
        return Err("modify variable handler needs a value argument".into());
    }
    let capture_type = handler.args[0].clone();
    if handler.ret != capture_type {
        return Err("modify variable handler return type mismatch".into());
    }
    let extra_handler_args = &handler.args[1..];
    let mut injected = 0usize;
    let indices = select_methods_for(
        target,
        class_names,
        &info.methods,
        &info.desc_targets,
        handler_name,
        handler_desc,
    )?;
    {
        for index in indices {
            ensure_share_slots_for_handler(target, index, mixin, method, ctx)?;
    let target_method = target.methods[index].clone();
    let slice_resolver = SliceResolver { target_method: &target_method, method };
            let target_desc = target_method.descriptor.clone();
            let target_static = target_method.access & 0x0008 != 0;
            let target_method_name = target_method.name.clone();
            let target_slots = target_arg_slots(&target_desc, target_static)?;
            for at in &info.ats {
                let point = at.value.to_ascii_uppercase();
                let code = target.methods[index]
                    .code
                    .clone()
                    .ok_or("target method has no code")?;
                let mut decoded = decode_code(&code)?;
                let mut next_local = decoded.max_locals;
                let super_call = find_super_call(target, &decoded, &target_method);
                let offset = at_shift_offset(at)?;
                let mut positions = match point.as_str() {
                    "HEAD" => {
                        if at.ordinal >= 0 {
                            return Err("HEAD does not accept ordinal".into());
                        }
                        vec![0]
                    }
                    "RETURN" | "TAIL" => select_return_positions(&decoded, at)?,
                    "STORE" | "LOAD" => {
                        let mut candidates = Vec::new();
                        for (i, insn) in decoded.insns.iter().enumerate() {
                            let Some((op, slot)) = local_insn(insn) else {
                                continue;
                            };
                            let is_store = (0x36..=0x3a).contains(&op);
                            let is_load = (0x15..=0x19).contains(&op);
                            if point == "STORE" && !is_store {
                                continue;
                            }
                            if point == "LOAD" && !is_load {
                                continue;
                            }
                            let pos = if point == "STORE" { i + 1 } else { i };
                            let pc = position_pc(&decoded, pos);
                            let spec = LocalSpec {
                                ordinal: info.ordinal,
                                index: info.index,
                                names: info.names.clone(),
                                args_only: info.args_only,
                                local_type: None,
                            };
                            let Ok(local) = resolve_local_capture(
                                target,
                                &target_method,
                                pc,
                                &capture_type,
                                &spec,
                            ) else {
                                continue;
                            };
                            if local.slot == slot {
                                candidates.push(pos);
                            }
                        }
                        if at.ordinal >= 0 {
                            let ordinal = at.ordinal as usize;
                            if ordinal >= candidates.len() {
                                return Err("STORE/LOAD ordinal not found".into());
                            }
                            candidates = vec![candidates[ordinal]];
                        }
                        candidates
                    }
                    other => return Err(format!("unsupported modify variable point {other}")),
                };
                let slice = select_slice(&info.slices, at, true)?;
                positions = filter_slice(target, &decoded, slice, positions, Some(&slice_resolver))?;
                if offset != 0 {
                    if point == "RETURN" || point == "TAIL" {
                        return Err("shift on RETURN/TAIL is not supported".into());
                    }
                    positions = positions
                        .into_iter()
                        .map(|pos| shift_position(pos, decoded.insns.len(), offset))
                        .collect::<Result<Vec<_>, _>>()?;
                }
                injected += positions.len();
                for pos in positions.into_iter().rev() {
                    let pc = position_pc(&decoded, pos);
                    let spec = LocalSpec {
                        ordinal: info.ordinal,
                        index: info.index,
                        names: info.names.clone(),
                        args_only: info.args_only,
                        local_type: None,
                    };
                    let local =
                        resolve_local_capture(target, &target_method, pc, &capture_type, &spec)?;
                    let extra_sources = parse_extra_args(
                        target,
                        &target_method,
                        &target_desc,
                        extra_handler_args,
                        &method.parameter_annotations,
                        &method.parameter_generics,
                        &mixin.name,
                        1,
                        pc,
                        ctx,
                    )?;
                    check_handler_staticness(
                        target_static,
                        handler_static,
                        &target_method_name,
                        pos,
                        super_call,
                    )?;
                    let mut sources = Vec::with_capacity(1 + extra_sources.len());
                    sources.push(ArgSource::Local(local.slot, local.descriptor.clone()));
                    sources.extend(extra_sources);
                    let mut asm = Asm::new();
                    emit_handler_invoke(
                        target,
                        &mut asm,
                        &target_name,
                        handler_name,
                        handler_desc,
                        handler_static,
                        handler_private,
                        &sources,
                        &target_slots,
                        &[],
                        false,
                        &mut next_local,
                    )?;
                    asm.emit(Insn::Local(store_op(&local.descriptor), local.slot));
                    let fragment = asm.finish()?;
                    splice(&mut decoded.insns, &mut decoded.handlers, pos, fragment);
                }
                decoded.max_locals = decoded.max_locals.max(next_local);
                decoded.max_stack = decoded.max_stack.max(16);
                target.methods[index].code = Some(encode_code(&decoded)?);
            }
        }
    }
    check_injection_count(
        injected,
        required_injections(mixin, info.require),
        info.allow,
    )?;
    Ok(injected)
}

fn apply_modify_arg(
    target: &mut ClassFile,
    mixin: &MixinInfo,
    method: &MixinMethod,
    handler_name: &str,
    handler_desc: &str,
    handler_static: bool,
    handler_private: bool,
    info: &ModifyArgInfo,
    _classes: &BTreeMap<String, Vec<u8>>,
    class_names: &[String],
    ctx: &mut MixinContext,
) -> Result<usize, String> {
    let target_name = target.this_name()?;
    let handler = parse_method_desc(handler_desc)?;
    if handler.args.is_empty() {
        return Err("modify arg handler needs an argument".into());
    }
    let arg_type = handler.args[0].clone();
    if handler.ret != arg_type {
        return Err("modify arg handler return type mismatch".into());
    }
    let extra_handler_args = &handler.args[1..];
    let mut injected = 0usize;
    let indices = select_methods_for(
        target,
        class_names,
        &info.methods,
        &info.desc_targets,
        handler_name,
        handler_desc,
    )?;
    {
        for index in indices {
            ensure_share_slots_for_handler(target, index, mixin, method, ctx)?;
    let target_method = target.methods[index].clone();
    let slice_resolver = SliceResolver { target_method: &target_method, method };
            let target_desc = target_method.descriptor.clone();
            let target_static = target_method.access & 0x0008 != 0;
            let target_method_name = target_method.name.clone();
            let target_slots = target_arg_slots(&target_desc, target_static)?;
            for at in &info.ats {
                if at.value.to_ascii_uppercase() != "INVOKE" {
                    return Err("modify arg only supports INVOKE".into());
                }
                if at.shift.is_some() && at.shift.as_deref() != Some("NONE") {
                    return Err("modify arg shift is not supported".into());
                }
                let code = target.methods[index]
                    .code
                    .clone()
                    .ok_or("target method has no code")?;
                let mut decoded = decode_code(&code)?;
                let super_call = find_super_call(target, &decoded, &target_method);
                let slice = select_slice(&info.slices, at, true)?;
                let positions = find_invoke_positions(
                    target,
                    &decoded,
                    at,
                    slice,
                    ctx.redirects,
                    Some(&slice_resolver),
                )?;
                injected += positions.len();
                let mut next_local = decoded.max_locals;
                for pos in positions.into_iter().rev() {
                    let (callee_op, callee_const, callee_count) = match &decoded.insns[pos] {
                        Insn::Invoke(op, constant, count) => (*op, *constant, *count),
                        _ => return Err("modify arg target is not an invoke".into()),
                    };
                    let (callee_owner, callee_name, callee_desc) =
                        resolve_method_ref(target, callee_const)?;
                    let callee_sig = parse_method_desc(&callee_desc)?;
                    let callee_static = callee_op == 0xb8;
                    let arg_index = if info.index >= 0 {
                        let idx = info.index as usize;
                        if idx >= callee_sig.args.len() || callee_sig.args[idx] != arg_type {
                            return Err("modify arg index invalid".into());
                        }
                        idx
                    } else {
                        let mut found = None;
                        for (i, ty) in callee_sig.args.iter().enumerate() {
                            if *ty == arg_type {
                                if found.is_some() {
                                    return Err("modify arg ambiguous; specify index".into());
                                }
                                found = Some(i);
                            }
                        }
                        found.ok_or("modify arg type not found in callee")?
                    };
                    let pc = position_pc(&decoded, pos);
                    let extra_sources = parse_extra_args(
                        target,
                        &target_method,
                        &target_desc,
                        extra_handler_args,
                        &method.parameter_annotations,
                        &method.parameter_generics,
                        &mixin.name,
                        1,
                        pc,
                        ctx,
                    )?;
                    check_handler_staticness(
                        target_static,
                        handler_static,
                        &target_method_name,
                        pos,
                        super_call,
                    )?;
                    let mut expected = Vec::new();
                    if !callee_static {
                        expected.push(format!("L{callee_owner};"));
                    }
                    expected.extend(callee_sig.args.clone());
                    let expected_slots = allocate_expected_slots(&mut next_local, &expected);
                    let mut asm = Asm::new();
                    for i in (0..expected.len()).rev() {
                        asm.emit(Insn::Local(store_op(&expected[i]), expected_slots[i].0));
                    }
                    let mut expected_index = 0usize;
                    if !callee_static {
                        let (slot, ty) = &expected_slots[0];
                        asm.emit(Insn::Local(load_op(ty), *slot));
                        expected_index = 1;
                    }
                    for (arg_i, ty) in callee_sig.args.iter().enumerate() {
                        let (slot, _) = &expected_slots[expected_index + arg_i];
                        if arg_i == arg_index {
                            let mut sources = Vec::with_capacity(1 + extra_sources.len());
                            sources.push(ArgSource::Local(*slot, ty.clone()));
                            sources.extend(extra_sources.clone());
                            emit_handler_invoke(
                                target,
                                &mut asm,
                                &target_name,
                                handler_name,
                                handler_desc,
                                handler_static,
                                handler_private,
                                &sources,
                                &target_slots,
                                &[],
                                false,
                                &mut next_local,
                            )?;
                        } else {
                            asm.emit(Insn::Local(load_op(ty), *slot));
                        }
                    }
                    let methodref = target.methodref(
                        &callee_owner,
                        &callee_name,
                        &callee_desc,
                        callee_op == 0xb9,
                    )?;
                    asm.emit(Insn::Invoke(callee_op, methodref, callee_count));
                    let fragment = asm.finish()?;
                    replace(&mut decoded.insns, &mut decoded.handlers, pos, fragment);
                }
                decoded.max_locals = next_local;
                decoded.max_stack = decoded.max_stack.max(16);
                target.methods[index].code = Some(encode_code(&decoded)?);
            }
        }
    }
    check_injection_count(
        injected,
        required_injections(mixin, info.require),
        info.allow,
    )?;
    Ok(injected)
}

fn rewrite_args_handler(
    target: &mut ClassFile,
    code: &Code,
    descriptor: &str,
) -> Result<(String, Code), String> {
    let sig = parse_method_desc(descriptor)?;
    if sig.ret != "V" {
        return Err("modify args handler must return void".into());
    }
    let args_type = format!("L{ARGS};");
    if sig.args.first().map(String::as_str) != Some(args_type.as_str()) {
        return Err("modify args handler must start with Args".into());
    }
    let mut new_args = sig.args.clone();
    new_args[0] = "[Ljava/lang/Object;".into();
    let new_desc = format!("({})V", new_args.join(""));
    let mut decoded = decode_code(code)?;
    let mut next_local = decoded.max_locals;
    let mut changed = false;
    let mut positions = Vec::new();
    for (index, insn) in decoded.insns.iter().enumerate() {
        if let Insn::Invoke(0xb6, constant, _) = insn {
            let (owner, name, desc) = resolve_method_ref(target, *constant)?;
            if owner == ARGS {
                positions.push((index, name, desc));
            }
        }
    }
    for (index, name, desc) in positions.into_iter().rev() {
        let replacement = match (name.as_str(), desc.as_str()) {
            ("get", "(I)Ljava/lang/Object;") => vec![Insn::Op(0x32)],
            ("set", "(ILjava/lang/Object;)V") => vec![Insn::Op(0x53)],
            ("size", "()I") => vec![Insn::Op(0xbe)],
            ("setAll", "([Ljava/lang/Object;)V") => {
                let array_slot = next_local;
                next_local += 1;
                let values_slot = next_local;
                next_local += 1;
                let arraycopy = target.methodref(
                    "java/lang/System",
                    "arraycopy",
                    "(Ljava/lang/Object;ILjava/lang/Object;II)V",
                    false,
                )?;
                vec![
                    Insn::Local(0x3a, values_slot),
                    Insn::Local(0x3a, array_slot),
                    Insn::Local(0x19, values_slot),
                    Insn::Op(0x03),
                    Insn::Local(0x19, array_slot),
                    Insn::Op(0x03),
                    Insn::Local(0x19, values_slot),
                    Insn::Op(0xbe),
                    Insn::Invoke(0xb8, arraycopy, 0),
                ]
            }
            _ => return Err(format!("unsupported Args method {name}{desc}")),
        };
        replace(&mut decoded.insns, &mut decoded.handlers, index, replacement);
        changed = true;
    }
    if !changed {
        return Err("modify args handler does not use Args".into());
    }
    decoded.max_locals = next_local;
    decoded.max_stack = decoded.max_stack.max(16);
    Ok((new_desc, encode_code(&decoded)?))
}

fn apply_modify_args(
    target: &mut ClassFile,
    mixin: &MixinInfo,
    method: &MixinMethod,
    handler_name: &str,
    handler_desc: &str,
    handler_static: bool,
    handler_private: bool,
    info: &ModifyArgsInfo,
    _classes: &BTreeMap<String, Vec<u8>>,
    class_names: &[String],
    ctx: &mut MixinContext,
) -> Result<usize, String> {
    let target_name = target.this_name()?;
    let handler = parse_method_desc(handler_desc)?;
    if handler.args.first().map(String::as_str) != Some("[Ljava/lang/Object;") {
        return Err("modify args handler needs Object[]".into());
    }
    if handler.ret != "V" {
        return Err("modify args handler must return void".into());
    }
    let extra_handler_args = &handler.args[1..];
    let mut injected = 0usize;
    let indices = select_methods_for(
        target,
        class_names,
        &info.methods,
        &info.desc_targets,
        handler_name,
        handler_desc,
    )?;
    for index in indices {
        ensure_share_slots_for_handler(target, index, mixin, method, ctx)?;
    let target_method = target.methods[index].clone();
    let slice_resolver = SliceResolver { target_method: &target_method, method };
        let target_desc = target_method.descriptor.clone();
        let target_static = target_method.access & 0x0008 != 0;
        let target_method_name = target_method.name.clone();
        let target_slots = target_arg_slots(&target_desc, target_static)?;
        for at in &info.ats {
            let point = at.value.to_ascii_uppercase();
            if point != "INVOKE" && point != "INVOKE_STRING" {
                return Err("modify args only supports INVOKE".into());
            }
            if at.shift.is_some() && at.shift.as_deref() != Some("NONE") {
                return Err("modify args shift is not supported".into());
            }
            let code = target.methods[index]
                    .code
                    .clone()
                    .ok_or("target method has no code")?;
            let mut decoded = decode_code(&code)?;
            let super_call = find_super_call(target, &decoded, &target_method);
            let slice = select_slice(&info.slices, at, true)?;
            let positions = find_invoke_positions(target, &decoded, at, slice, ctx.redirects, Some(&slice_resolver))?;
            injected += positions.len();
            let mut next_local = decoded.max_locals;
            for pos in positions.into_iter().rev() {
                let (callee_op, callee_const, callee_count) = match &decoded.insns[pos] {
                    Insn::Invoke(op, constant, count) => (*op, *constant, *count),
                    _ => return Err("modify args target is not an invoke".into()),
                };
                let (callee_owner, callee_name, callee_desc) =
                    resolve_method_ref(target, callee_const)?;
                let callee_sig = parse_method_desc(&callee_desc)?;
                if callee_sig.args.is_empty() {
                    return Err("modify args target has no arguments".into());
                }
                let callee_static = callee_op == 0xb8;
                let mut expected = Vec::new();
                if !callee_static {
                    expected.push(format!("L{callee_owner};"));
                }
                expected.extend(callee_sig.args.clone());
                let expected_slots = allocate_expected_slots(&mut next_local, &expected);
                let pc = position_pc(&decoded, pos);
                let extra_sources = parse_extra_args(
                    target,
                    &target_method,
                    &target_desc,
                    extra_handler_args,
                    &method.parameter_annotations,
                    &method.parameter_generics,
                    &mixin.name,
                    1,
                    pc,
                    ctx,
                )?;
                check_handler_staticness(
                    target_static,
                    handler_static,
                    &target_method_name,
                    pos,
                    super_call,
                )?;
                let mut asm = Asm::new();
                for i in (0..expected.len()).rev() {
                    asm.emit(Insn::Local(store_op(&expected[i]), expected_slots[i].0));
                }
                let array_slot = next_local;
                next_local += 1;
                emit_int(&mut asm, callee_sig.args.len() as i32)?;
                let object_class = target.class("java/lang/Object")?;
                asm.emit(Insn::Cp(0xbd, object_class));
                asm.emit(Insn::Local(0x3a, array_slot));
                let arg_offset = if callee_static { 0 } else { 1 };
                for (i, ty) in callee_sig.args.iter().enumerate() {
                    let (slot, _) = &expected_slots[arg_offset + i];
                    asm.emit(Insn::Local(0x19, array_slot));
                    emit_int(&mut asm, i as i32)?;
                    asm.emit(Insn::Local(load_op(ty), *slot));
                    if let Some((wrapper, value_of, _)) = wrapper_for(ty) {
                        let descriptor = format!("({ty})L{wrapper};");
                        let reference = target.methodref(wrapper, value_of, &descriptor, false)?;
                        asm.emit(Insn::Invoke(0xb8, reference, 0));
                    }
                    asm.emit(Insn::Op(0x53));
                }
                let mut sources = Vec::with_capacity(1 + extra_sources.len());
                sources.push(ArgSource::Local(array_slot, "[Ljava/lang/Object;".into()));
                sources.extend(extra_sources);
                emit_handler_invoke(
                    target,
                    &mut asm,
                    &target_name,
                    handler_name,
                    handler_desc,
                    handler_static,
                    handler_private,
                    &sources,
                    &target_slots,
                    &[],
                    false,
                    &mut next_local,
                )?;
                if !callee_static {
                    let (slot, ty) = &expected_slots[0];
                    asm.emit(Insn::Local(load_op(ty), *slot));
                }
                for (i, ty) in callee_sig.args.iter().enumerate() {
                    emit_unbox_array_element(target, &mut asm, array_slot, i, ty)?;
                }
                let methodref = target.methodref(
                    &callee_owner,
                    &callee_name,
                    &callee_desc,
                    callee_op == 0xb9,
                )?;
                asm.emit(Insn::Invoke(callee_op, methodref, callee_count));
                let fragment = asm.finish()?;
                replace(&mut decoded.insns, &mut decoded.handlers, pos, fragment);
            }
            decoded.max_locals = next_local;
            decoded.max_stack = decoded.max_stack.max(16);
            target.methods[index].code = Some(encode_code(&decoded)?);
        }
    }
    check_injection_count(
        injected,
        required_injections(mixin, info.require),
        info.allow,
    )?;
    Ok(injected)
}

#[derive(Clone, Debug, PartialEq)]
enum ConstantKind {
    Null,
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    String(String),
    Class(String),
}

impl ConstantKind {
    fn descriptor(&self) -> &'static str {
        match self {
            ConstantKind::Null => "Ljava/lang/Object;",
            ConstantKind::Int(_) => "I",
            ConstantKind::Long(_) => "J",
            ConstantKind::Float(_) => "F",
            ConstantKind::Double(_) => "D",
            ConstantKind::String(_) => "Ljava/lang/String;",
            ConstantKind::Class(_) => "Ljava/lang/Class;",
        }
    }
}

fn emit_constant_kind(
    target: &mut ClassFile,
    asm: &mut Asm,
    kind: &ConstantKind,
) -> Result<(), String> {
    match kind {
        ConstantKind::Null => asm.emit(Insn::Op(0x01)),
        ConstantKind::Int(value) => {
            if (-1..=5).contains(value) {
                asm.emit(Insn::Op((0x03 + (*value + 1)) as u8));
            } else if (-128..=127).contains(value) {
                asm.emit(Insn::Byte(0x10, *value as i8 as u8));
            } else if (-32768..=32767).contains(value) {
                asm.emit(Insn::Short(0x11, *value as i16 as u16));
            } else {
                let index = target.integer(*value)?;
                asm.emit(Insn::Ldc(index));
            }
        }
        ConstantKind::Long(value) => match *value {
            0 => asm.emit(Insn::Op(0x09)),
            1 => asm.emit(Insn::Op(0x0a)),
            _ => {
                let index = target.long(*value)?;
                asm.emit(Insn::Ldc2W(index));
            }
        },
        ConstantKind::Float(value) => {
            if *value == 0.0 {
                asm.emit(Insn::Op(0x0b));
            } else if *value == 1.0 {
                asm.emit(Insn::Op(0x0c));
            } else if *value == 2.0 {
                asm.emit(Insn::Op(0x0d));
            } else {
                let index = target.float(*value)?;
                asm.emit(Insn::Ldc(index));
            }
        }
        ConstantKind::Double(value) => {
            if *value == 0.0 {
                asm.emit(Insn::Op(0x0e));
            } else if *value == 1.0 {
                asm.emit(Insn::Op(0x0f));
            } else {
                let index = target.double(*value)?;
                asm.emit(Insn::Ldc2W(index));
            }
        }
        ConstantKind::String(value) => {
            let index = target.string(value)?;
            asm.emit(Insn::Ldc(index));
        }
        ConstantKind::Class(value) => {
            let index = target.class(value)?;
            asm.emit(Insn::Ldc(index));
        }
    }
    Ok(())
}

fn constant_insn(class: &ClassFile, insn: &Insn) -> Result<Option<ConstantKind>, String> {
    let kind = match insn {
        Insn::Ldc(index) | Insn::Ldc2W(index) => match class.constants.get(*index as usize) {
            Some(CpEntry::Integer(value)) => ConstantKind::Int(*value),
            Some(CpEntry::Float(value)) => ConstantKind::Float(*value),
            Some(CpEntry::Long(value)) => ConstantKind::Long(*value),
            Some(CpEntry::Double(value)) => ConstantKind::Double(*value),
            Some(CpEntry::String(utf8)) => ConstantKind::String(class.utf8(*utf8 as usize)?),
            Some(CpEntry::Class(name)) => ConstantKind::Class(class.utf8(*name as usize)?),
            _ => return Ok(None),
        },
        Insn::Op(op) => match *op {
            0x01 => ConstantKind::Null,
            0x02..=0x08 => ConstantKind::Int(*op as i32 - 0x03),
            0x09 => ConstantKind::Long(0),
            0x0a => ConstantKind::Long(1),
            0x0b..=0x0d => ConstantKind::Float((*op - 0x0b) as f32),
            0x0e => ConstantKind::Double(0.0),
            0x0f => ConstantKind::Double(1.0),
            _ => return Ok(None),
        },
        Insn::Byte(0x10, value) => ConstantKind::Int(*value as i8 as i32),
        Insn::Short(0x11, value) => ConstantKind::Int(*value as i16 as i32),
        _ => return Ok(None),
    };
    Ok(Some(kind))
}

fn constant_matches(kind: &ConstantKind, info: &ConstantInfo, handler_type: &str) -> bool {
    if kind.descriptor() != handler_type {
        if !(matches!(kind, ConstantKind::Null)
            && (handler_type.starts_with('L') || handler_type.starts_with('[')))
        {
            return false;
        }
    }
    if info.null_value {
        return matches!(kind, ConstantKind::Null);
    }
    if let Some(value) = info.int_value {
        return matches!(kind, ConstantKind::Int(v) if *v == value);
    }
    if let Some(value) = info.float_value {
        return matches!(kind, ConstantKind::Float(v) if *v == value);
    }
    if let Some(value) = info.long_value {
        return matches!(kind, ConstantKind::Long(v) if *v == value);
    }
    if let Some(value) = info.double_value {
        return matches!(kind, ConstantKind::Double(v) if *v == value);
    }
    if let Some(value) = &info.string_value {
        return matches!(kind, ConstantKind::String(v) if v == value);
    }
    if let Some(value) = &info.class_value {
        return matches!(kind, ConstantKind::Class(v) if v == value);
    }
    matches!(kind, ConstantKind::Int(0))
}

fn select_slice_by_id<'a>(
    slices: &'a [SliceInfo],
    id: Option<&str>,
) -> Result<Option<&'a SliceInfo>, String> {
    let Some(id) = id else {
        return Ok(slices.iter().find(|slice| slice.id.is_empty()));
    };
    slices
        .iter()
        .find(|slice| slice.id == id)
        .map(Some)
        .ok_or_else(|| format!("slice id {id} not found"))
}

fn apply_modify_constant(
    target: &mut ClassFile,
    mixin: &MixinInfo,
    method: &MixinMethod,
    handler_name: &str,
    handler_desc: &str,
    handler_static: bool,
    handler_private: bool,
    info: &ModifyConstantInfo,
    _classes: &BTreeMap<String, Vec<u8>>,
    class_names: &[String],
    ctx: &mut MixinContext,
) -> Result<usize, String> {
    let target_name = target.this_name()?;
    let handler = parse_method_desc(handler_desc)?;
    if handler.args.is_empty() {
        return Err("modify constant handler needs a value argument".into());
    }
    let value_type = handler.args[0].clone();
    if handler.ret != value_type {
        return Err("modify constant handler return type mismatch".into());
    }
    let extra_handler_args = &handler.args[1..];
    let mut injected = 0usize;
    let indices = select_methods_for(
        target,
        class_names,
        &info.methods,
        &info.desc_targets,
        handler_name,
        handler_desc,
    )?;
    for index in indices {
        ensure_share_slots_for_handler(target, index, mixin, method, ctx)?;
    let target_method = target.methods[index].clone();
    let slice_resolver = SliceResolver { target_method: &target_method, method };
        let target_desc = target_method.descriptor.clone();
        let target_static = target_method.access & 0x0008 != 0;
        let target_method_name = target_method.name.clone();
        let target_slots = target_arg_slots(&target_desc, target_static)?;
        let code = target.methods[index]
                    .code
                    .clone()
                    .ok_or("target method has no code")?;
        let mut decoded = decode_code(&code)?;
        let super_call = find_super_call(target, &decoded, &target_method);
        let mut selected: Vec<(usize, ConstantKind)> = Vec::new();
        if info.constants.is_empty() {
            let slice = select_slice_by_id(&info.slices, None)?;
            for (pos, insn) in decoded.insns.iter().enumerate() {
                let Some(kind) = constant_insn(target, insn)? else {
                    continue;
                };
                if kind.descriptor() != value_type
                    && !(matches!(kind, ConstantKind::Null)
                        && (value_type.starts_with('L') || value_type.starts_with('[')))
                {
                    continue;
                }
                if let Some(slice) = slice {
                    let (start, end) = slice_bounds(target, &decoded, slice, Some(&slice_resolver))?;
                    if pos < start || pos > end {
                        continue;
                    }
                }
                selected.push((pos, kind));
            }
        } else {
            for constant in &info.constants {
                let slice = select_slice_by_id(&info.slices, constant.slice.as_deref())?;
                let mut matches = Vec::new();
                for (pos, insn) in decoded.insns.iter().enumerate() {
                    let Some(kind) = constant_insn(target, insn)? else {
                        continue;
                    };
                    if !constant_matches(&kind, constant, &value_type) {
                        continue;
                    }
                    if let Some(slice) = slice {
                        let (start, end) = slice_bounds(target, &decoded, slice, Some(&slice_resolver))?;
                        if pos < start || pos > end {
                            continue;
                        }
                    }
                    matches.push((pos, kind));
                }
                if constant.ordinal >= 0 {
                    let ordinal = constant.ordinal as usize;
                    if ordinal >= matches.len() {
                        return Err("constant ordinal not found".into());
                    }
                    matches = vec![matches[ordinal].clone()];
                }
                selected.extend(matches);
            }
        }
        selected.sort_by_key(|(pos, _)| *pos);
        selected.dedup_by_key(|(pos, _)| *pos);
        injected += selected.len();
        let mut next_local = decoded.max_locals;
        for (pos, kind) in selected.into_iter().rev() {
            let pc = position_pc(&decoded, pos);
            let extra_sources = parse_extra_args(
                target,
                &target_method,
                &target_desc,
                extra_handler_args,
                &method.parameter_annotations,
                &method.parameter_generics,
                &mixin.name,
                1,
                pc,
                ctx,
            )?;
            check_handler_staticness(
                target_static,
                handler_static,
                &target_method_name,
                pos,
                super_call,
            )?;
            let temp_slot = next_local;
            next_local += type_width(&value_type) as u16;
            let original = decoded.insns[pos].clone();
            let mut asm = Asm::new();
            asm.emit(original);
            asm.emit(Insn::Local(store_op(&value_type), temp_slot));
            let mut sources = Vec::with_capacity(1 + extra_sources.len());
            sources.push(ArgSource::Local(temp_slot, value_type.clone()));
            sources.extend(extra_sources);
            emit_handler_invoke(
                target,
                &mut asm,
                &target_name,
                handler_name,
                handler_desc,
                handler_static,
                handler_private,
                &sources,
                &target_slots,
                &[],
                false,
                &mut next_local,
            )?;
            let fragment = asm.finish()?;
            replace(&mut decoded.insns, &mut decoded.handlers, pos, fragment);
        }
        decoded.max_locals = next_local;
        decoded.max_stack = decoded.max_stack.max(16);
        target.methods[index].code = Some(encode_code(&decoded)?);
    }
    check_injection_count(
        injected,
        required_injections(mixin, info.require),
        info.allow,
    )?;
    Ok(injected)
}

fn apply_modify_receiver(
    target: &mut ClassFile,
    mixin: &MixinInfo,
    method: &MixinMethod,
    handler_name: &str,
    handler_desc: &str,
    handler_static: bool,
    handler_private: bool,
    info: &ModifyReceiverInfo,
    _classes: &BTreeMap<String, Vec<u8>>,
    class_names: &[String],
    ctx: &mut MixinContext,
) -> Result<usize, String> {
    let target_name = target.this_name()?;
    let handler = parse_method_desc(handler_desc)?;
    if handler.args.is_empty() {
        return Err("modify receiver handler needs a receiver argument".into());
    }
    let receiver_type = handler.args[0].clone();
    if handler.ret != receiver_type {
        return Err("modify receiver handler return type mismatch".into());
    }
    let mut injected = 0usize;
    let indices = select_methods_for(
        target,
        class_names,
        &info.methods,
        &info.desc_targets,
        handler_name,
        handler_desc,
    )?;
    for index in indices {
        ensure_share_slots_for_handler(target, index, mixin, method, ctx)?;
    let target_method = target.methods[index].clone();
    let slice_resolver = SliceResolver { target_method: &target_method, method };
        let target_desc = target_method.descriptor.clone();
        let target_static = target_method.access & 0x0008 != 0;
        let target_method_name = target_method.name.clone();
        let target_slots = target_arg_slots(&target_desc, target_static)?;
        for at in &info.ats {
            let point = at.value.to_ascii_uppercase();
            if at.shift.is_some() && at.shift.as_deref() != Some("NONE") {
                return Err("modify receiver shift is not supported".into());
            }
            let code = target.methods[index]
                    .code
                    .clone()
                    .ok_or("target method has no code")?;
            let mut decoded = decode_code(&code)?;
            let super_call = find_super_call(target, &decoded, &target_method);
            let slice = select_slice(&info.slices, at, true)?;
            let positions = match point.as_str() {
                "INVOKE" | "INVOKE_STRING" => {
                    find_invoke_positions(target, &decoded, at, slice, ctx.redirects, Some(&slice_resolver))?
                }
                "FIELD" => find_field_positions(target, &decoded, at, slice, Some(&slice_resolver))?,
                "MIXINEXTRAS:EXPRESSION" => find_expression_positions(
                    target,
                    &target_method,
                    &decoded,
                    at,
                    method,
                    slice,
                    Some(&slice_resolver),
                )?,
                other => return Err(format!("unsupported modify receiver point {other}")),
            };
            injected += positions.len();
            let mut next_local = decoded.max_locals;
            for pos in positions.into_iter().rev() {
                let (expected, return_type, original) = match &decoded.insns[pos] {
                    Insn::Invoke(op, constant, count) => {
                        if *op == 0xb8 {
                            return Err("modify receiver cannot target static invoke".into());
                        }
                        let (owner, _, desc) = resolve_method_ref(target, *constant)?;
                        let sig = parse_method_desc(&desc)?;
                        let mut expected = vec![format!("L{owner};")];
                        expected.extend(sig.args.clone());
                        (
                            expected,
                            sig.ret.clone(),
                            Insn::Invoke(*op, *constant, *count),
                        )
                    }
                    Insn::Cp(op, constant) if matches!(op, 0xb4 | 0xb5) => {
                        let (owner, _, desc) = resolve_field_ref(target, *constant)?;
                        let expected = if *op == 0xb4 {
                            vec![format!("L{owner};")]
                        } else {
                            vec![format!("L{owner};"), desc.clone()]
                        };
                        let ret = if *op == 0xb4 { desc.clone() } else { "V".to_owned() };
                        (expected, ret, Insn::Cp(*op, *constant))
                    }
                    _ => return Err("modify receiver target is not an instance operation".into()),
                };
                if expected[0] != receiver_type {
                    return Err("modify receiver handler receiver type mismatch".into());
                }
                let callee_args = &expected[1..];
                let handler_args = &handler.args[1..];
                if handler_args.len() < callee_args.len() {
                    return Err("modify receiver handler missing arguments".into());
                }
                for (i, expected_ty) in callee_args.iter().enumerate() {
                    if handler_args[i] != *expected_ty
                        && !(param_has_coerce(&method.parameter_annotations, i + 1)
                            && can_coerce(&handler_args[i], expected_ty))
                    {
                        return Err("modify receiver handler argument type mismatch".into());
                    }
                }
                let pc = position_pc(&decoded, pos);
                let extra_sources = parse_extra_args(
                    target,
                    &target_method,
                    &target_desc,
                    &handler_args[callee_args.len()..],
                    &method.parameter_annotations,
                    &method.parameter_generics,
                    &mixin.name,
                    1 + callee_args.len(),
                    pc,
                    ctx,
                )?;
                check_handler_staticness(
                    target_static,
                    handler_static,
                    &target_method_name,
                    pos,
                    super_call,
                )?;
                let expected_slots = allocate_expected_slots(&mut next_local, &expected);
                let mut sources = Vec::with_capacity(1 + callee_args.len() + extra_sources.len());
                for i in 0..expected.len() {
                    sources.push(ArgSource::Local(expected_slots[i].0, expected[i].clone()));
                }
                sources.extend(extra_sources);
                let mut asm = Asm::new();
                for i in (0..expected.len()).rev() {
                    asm.emit(Insn::Local(store_op(&expected[i]), expected_slots[i].0));
                }
                emit_handler_invoke(
                    target,
                    &mut asm,
                    &target_name,
                    handler_name,
                    handler_desc,
                    handler_static,
                    handler_private,
                    &sources,
                    &target_slots,
                    &[],
                    false,
                    &mut next_local,
                )?;
                for i in 1..expected.len() {
                    asm.emit(Insn::Local(load_op(&expected[i]), expected_slots[i].0));
                }
                asm.emit(original);
                let _ = return_type;
                let fragment = asm.finish()?;
                replace(&mut decoded.insns, &mut decoded.handlers, pos, fragment);
            }
            decoded.max_locals = next_local;
            decoded.max_stack = decoded.max_stack.max(16);
            target.methods[index].code = Some(encode_code(&decoded)?);
        }
    }
    check_injection_count(
        injected,
        required_injections(mixin, info.require),
        info.allow,
    )?;
    Ok(injected)
}

fn emit_dummy_value(asm: &mut Asm, ty: &str) {
    match ty {
        "V" => {}
        "J" => asm.emit(Insn::Op(0x09)),
        "F" => asm.emit(Insn::Op(0x0b)),
        "D" => asm.emit(Insn::Op(0x0e)),
        "I" | "B" | "S" | "C" | "Z" => asm.emit(Insn::Op(0x03)),
        _ => asm.emit(Insn::Op(0x01)),
    }
}

fn apply_wrap_with_condition(
    target: &mut ClassFile,
    mixin: &MixinInfo,
    method: &MixinMethod,
    handler_name: &str,
    handler_desc: &str,
    handler_static: bool,
    handler_private: bool,
    info: &WrapWithConditionInfo,
    _classes: &BTreeMap<String, Vec<u8>>,
    class_names: &[String],
    ctx: &mut MixinContext,
) -> Result<usize, String> {
    let target_name = target.this_name()?;
    let handler = parse_method_desc(handler_desc)?;
    if handler.ret != "Z" {
        return Err("wrap with condition handler must return boolean".into());
    }
    let mut injected = 0usize;
    let indices = select_methods_for(
        target,
        class_names,
        &info.methods,
        &info.desc_targets,
        handler_name,
        handler_desc,
    )?;
    for index in indices {
        ensure_share_slots_for_handler(target, index, mixin, method, ctx)?;
    let target_method = target.methods[index].clone();
    let slice_resolver = SliceResolver { target_method: &target_method, method };
        let target_desc = target_method.descriptor.clone();
        let target_static = target_method.access & 0x0008 != 0;
        let target_method_name = target_method.name.clone();
        let target_slots = target_arg_slots(&target_desc, target_static)?;
        for at in &info.ats {
            let point = at.value.to_ascii_uppercase();
            if at.shift.is_some() && at.shift.as_deref() != Some("NONE") {
                return Err("wrap with condition shift is not supported".into());
            }
            let code = target.methods[index]
                    .code
                    .clone()
                    .ok_or("target method has no code")?;
            let mut decoded = decode_code(&code)?;
            let super_call = find_super_call(target, &decoded, &target_method);
            let slice = select_slice(&info.slices, at, true)?;
            let positions = match point.as_str() {
                "INVOKE" | "INVOKE_STRING" => {
                    find_invoke_positions(target, &decoded, at, slice, ctx.redirects, Some(&slice_resolver))?
                }
                "FIELD" => find_field_positions(target, &decoded, at, slice, Some(&slice_resolver))?,
                "MIXINEXTRAS:EXPRESSION" => find_expression_positions(
                    target,
                    &target_method,
                    &decoded,
                    at,
                    method,
                    slice,
                    Some(&slice_resolver),
                )?,
                other => return Err(format!("unsupported wrap with condition point {other}")),
            };
            injected += positions.len();
            let mut next_local = decoded.max_locals;
            for pos in positions.into_iter().rev() {
                let (expected, return_type, original) = match &decoded.insns[pos] {
                    Insn::Invoke(op, constant, count) => {
                        let (owner, _, desc) = resolve_method_ref(target, *constant)?;
                        let sig = parse_method_desc(&desc)?;
                        let mut expected = Vec::new();
                        if *op != 0xb8 {
                            expected.push(format!("L{owner};"));
                        }
                        expected.extend(sig.args.clone());
                        (
                            expected,
                            sig.ret.clone(),
                            Insn::Invoke(*op, *constant, *count),
                        )
                    }
                    Insn::Cp(op, constant) if matches!(op, 0xb2..=0xb5) => {
                        let (owner, _, desc) = resolve_field_ref(target, *constant)?;
                        let (expected, ret) = match *op {
                            0xb2 => (Vec::new(), desc.clone()),
                            0xb3 => (vec![desc.clone()], "V".to_owned()),
                            0xb4 => (vec![format!("L{owner};")], desc.clone()),
                            0xb5 => (vec![format!("L{owner};"), desc.clone()], "V".to_owned()),
                            _ => return Err("unsupported field opcode".into()),
                        };
                        (expected, ret, Insn::Cp(*op, *constant))
                    }
                    _ => return Err("wrap with condition target is not an operation".into()),
                };
                if return_type != "V" {
                    let popped = matches!(
                        decoded.insns.get(pos + 1),
                        Some(Insn::Op(0x57)) | Some(Insn::Op(0x58))
                    );
                    if !popped {
                        return Err("wrap with condition target is not logically void".into());
                    }
                }
                if handler.args.len() < expected.len() {
                    return Err("wrap with condition handler missing arguments".into());
                }
                for (i, expected_ty) in expected.iter().enumerate() {
                    if handler.args[i] != *expected_ty
                        && !(param_has_coerce(&method.parameter_annotations, i)
                            && can_coerce(&handler.args[i], expected_ty))
                    {
                        return Err("wrap with condition handler argument type mismatch".into());
                    }
                }
                let pc = position_pc(&decoded, pos);
                let extra_sources = parse_extra_args(
                    target,
                    &target_method,
                    &target_desc,
                    &handler.args[expected.len()..],
                    &method.parameter_annotations,
                    &method.parameter_generics,
                    &mixin.name,
                    expected.len(),
                    pc,
                    ctx,
                )?;
                check_handler_staticness(
                    target_static,
                    handler_static,
                    &target_method_name,
                    pos,
                    super_call,
                )?;
                let expected_slots = allocate_expected_slots(&mut next_local, &expected);
                let mut sources = Vec::with_capacity(expected.len() + extra_sources.len());
                for i in 0..expected.len() {
                    sources.push(ArgSource::Local(expected_slots[i].0, expected[i].clone()));
                }
                sources.extend(extra_sources);
                let mut asm = Asm::new();
                for i in (0..expected.len()).rev() {
                    asm.emit(Insn::Local(store_op(&expected[i]), expected_slots[i].0));
                }
                emit_handler_invoke(
                    target,
                    &mut asm,
                    &target_name,
                    handler_name,
                    handler_desc,
                    handler_static,
                    handler_private,
                    &sources,
                    &target_slots,
                    &[],
                    false,
                    &mut next_local,
                )?;
                let skip = asm.label();
                let end = asm.label();
                asm.branch(0x99, skip);
                for i in 0..expected.len() {
                    asm.emit(Insn::Local(load_op(&expected[i]), expected_slots[i].0));
                }
                asm.emit(original);
                asm.branch(0xa7, end);
                asm.bind(skip);
                emit_dummy_value(&mut asm, &return_type);
                asm.bind(end);
                let fragment = asm.finish()?;
                replace(&mut decoded.insns, &mut decoded.handlers, pos, fragment);
            }
            decoded.max_locals = next_local;
            decoded.max_stack = decoded.max_stack.max(16);
            target.methods[index].code = Some(encode_code(&decoded)?);
        }
    }
    check_injection_count(
        injected,
        required_injections(mixin, info.require),
        info.allow,
    )?;
    Ok(injected)
}

fn apply_modify_return(
    target: &mut ClassFile,
    mixin: &MixinInfo,
    method: &MixinMethod,
    handler_name: &str,
    handler_desc: &str,
    handler_static: bool,
    handler_private: bool,
    info: &PointInfo,
    _classes: &BTreeMap<String, Vec<u8>>,
    class_names: &[String],
    ctx: &mut MixinContext,
) -> Result<usize, String> {
    let target_name = target.this_name()?;
    let handler = parse_method_desc(handler_desc)?;
    if handler.args.is_empty() {
        return Err("modify return handler needs a value argument".into());
    }
    let value_type = handler.args[0].clone();
    if handler.ret != value_type {
        return Err("modify return handler return type mismatch".into());
    }
    let extra_handler_args = &handler.args[1..];
    let mut injected = 0usize;
    let indices = select_methods_for(
        target,
        class_names,
        &info.methods,
        &info.desc_targets,
        handler_name,
        handler_desc,
    )?;
    {
        for index in indices {
            ensure_share_slots_for_handler(target, index, mixin, method, ctx)?;
    let target_method = target.methods[index].clone();
    let slice_resolver = SliceResolver { target_method: &target_method, method };
            let target_desc = target_method.descriptor.clone();
            let target_static = target_method.access & 0x0008 != 0;
            let target_method_name = target_method.name.clone();
            let target_sig = parse_method_desc(&target_desc)?;
            if target_sig.ret == "V" {
                return Err("modify return on void method".into());
            }
            if target_sig.ret != value_type {
                return Err("modify return handler type mismatch".into());
            }
            let target_slots = target_arg_slots(&target_desc, target_static)?;
            for at in &info.ats {
                if at.shift.is_some() && at.shift.as_deref() != Some("NONE") {
                    return Err("modify return shift is not supported".into());
                }
                let point = at.value.to_ascii_uppercase();
                if point != "RETURN" && point != "TAIL" && point != "MIXINEXTRAS:EXPRESSION" {
                    return Err("modify return only supports RETURN/TAIL".into());
                }
                let code = target.methods[index]
                    .code
                    .clone()
                    .ok_or("target method has no code")?;
                let mut decoded = decode_code(&code)?;
                let super_call = find_super_call(target, &decoded, &target_method);
                let slice = select_slice(&info.slices, at, true)?;
                let positions = if point == "MIXINEXTRAS:EXPRESSION" {
                    find_expression_positions(
                        target,
                        &target_method,
                        &decoded,
                        at,
                        method,
                        slice,
                        Some(&slice_resolver),
                    )?
                } else {
                    filter_slice(
                        target,
                        &decoded,
                        slice,
                        select_return_positions(&decoded, at)?,
                        Some(&slice_resolver),
                    )?
                };
                injected += positions.len();
                let mut next_local = decoded.max_locals;
                for pos in positions.into_iter().rev() {
                    let pc = position_pc(&decoded, pos);
                    let extra_sources = parse_extra_args(
                        target,
                        &target_method,
                        &target_desc,
                        extra_handler_args,
                        &method.parameter_annotations,
                        &method.parameter_generics,
                        &mixin.name,
                        1,
                        pc,
                        ctx,
                    )?;
                    check_handler_staticness(
                        target_static,
                        handler_static,
                        &target_method_name,
                        pos,
                        super_call,
                    )?;
                    let temp_slot = next_local;
                    next_local += type_width(&value_type) as u16;
                    let mut asm = Asm::new();
                    asm.emit(Insn::Local(store_op(&value_type), temp_slot));
                    let mut sources = Vec::with_capacity(1 + extra_sources.len());
                    sources.push(ArgSource::Local(temp_slot, value_type.clone()));
                    sources.extend(extra_sources);
                    emit_handler_invoke(
                        target,
                        &mut asm,
                        &target_name,
                        handler_name,
                        handler_desc,
                        handler_static,
                        handler_private,
                        &sources,
                        &target_slots,
                        &[],
                        false,
                        &mut next_local,
                    )?;
                    let fragment = asm.finish()?;
                    splice(&mut decoded.insns, &mut decoded.handlers, pos, fragment);
                }
                decoded.max_locals = next_local;
                decoded.max_stack = decoded.max_stack.max(16);
                target.methods[index].code = Some(encode_code(&decoded)?);
            }
        }
    }
    check_injection_count(
        injected,
        required_injections(mixin, info.require),
        info.allow,
    )?;
    Ok(injected)
}

fn replace_range(
    insns: &mut Vec<Insn>,
    handlers: &mut [DecodedHandler],
    start: usize,
    end: usize,
    fragment: Vec<Insn>,
) {
    if start >= end || end > insns.len() {
        return;
    }
    let old_len = end - start;
    let new_len = fragment.len();
    let adjust = |target: usize| -> usize {
        if target <= start {
            target
        } else if target >= end {
            target - old_len + new_len
        } else {
            start
        }
    };
    for insn in insns.iter_mut() {
        map_targets(insn, adjust);
    }
    for handler in handlers.iter_mut() {
        handler.start = adjust(handler.start);
        handler.end = if handler.end >= end {
            handler.end - old_len + new_len
        } else if handler.end > start {
            start
        } else {
            handler.end
        };
        handler.target = adjust(handler.target);
    }
    let mut fragment = fragment;
    for insn in &mut fragment {
        map_targets(insn, |target| start + target);
    }
    let mut next = Vec::with_capacity(insns.len() - old_len + new_len);
    next.extend_from_slice(&insns[..start]);
    next.extend(fragment);
    next.extend_from_slice(&insns[end..]);
    *insns = next;
}

fn replace_range_with_branch_target(
    insns: &mut Vec<Insn>,
    handlers: &mut [DecodedHandler],
    start: usize,
    end: usize,
    fragment: Vec<Insn>,
    branch_offset: usize,
    target: usize,
) -> Result<(), String> {
    let old_len = end - start;
    let new_len = fragment.len();
    let adjusted_target = if target >= end {
        target - old_len + new_len
    } else if target > start {
        start
    } else {
        target
    };
    replace_range(insns, handlers, start, end, fragment);
    let branch_index = start + branch_offset;
    match insns.get_mut(branch_index) {
        Some(Insn::Branch(_, slot)) => {
            *slot = adjusted_target;
            Ok(())
        }
        _ => Err("internal branch patch failed".into()),
    }
}

fn emit_comparison_boolean_parts(
    asm: &mut Asm,
    cmp_opcode: Option<u8>,
    branch_opcode: u8,
    jump_on_true: bool,
) {
    if let Some(cmp) = cmp_opcode {
        asm.emit(Insn::Op(cmp));
    }
    let branch_label = asm.label();
    let done_label = asm.label();
    asm.branch(branch_opcode, branch_label);
    asm.emit(Insn::Op(if jump_on_true { 0x03 } else { 0x04 }));
    asm.branch(0xa7, done_label);
    asm.bind(branch_label);
    asm.emit(Insn::Op(if jump_on_true { 0x04 } else { 0x03 }));
    asm.bind(done_label);
}

fn emit_comparison_boolean(asm: &mut Asm, site: &ComparisonSite, use_eval_branch: bool) {
    let branch_op = if use_eval_branch {
        site.eval_branch_opcode
    } else {
        site.branch_opcode
    };
    emit_comparison_boolean_parts(asm, site.cmp_opcode, branch_op, site.jump_on_true);
}

fn array_creation_last_store(decoded: &DecodedCode, flow: &ExprFlow, pos: usize) -> Option<usize> {
    let mut last = None;
    for j in pos + 1..decoded.insns.len() {
        if let Some(Insn::Op(op)) = decoded.insns.get(j) {
            if (0x4f..=0x56).contains(op)
                && flow
                    .inputs
                    .get(j)
                    .and_then(|inputs| inputs.first())
                    .copied()
                    .flatten()
                    == Some(pos)
            {
                last = Some(j);
            }
        }
    }
    last
}

fn apply_modify_expression(
    target: &mut ClassFile,
    mixin: &MixinInfo,
    method: &MixinMethod,
    handler_name: &str,
    handler_desc: &str,
    handler_static: bool,
    handler_private: bool,
    info: &PointInfo,
    _classes: &BTreeMap<String, Vec<u8>>,
    class_names: &[String],
    ctx: &mut MixinContext,
) -> Result<usize, String> {
    let target_name = target.this_name()?;
    let handler = parse_method_desc(handler_desc)?;
    if handler.args.is_empty() {
        return Err("modify expression handler needs a value argument".into());
    }
    let value_type = handler.args[0].clone();
    if handler.ret != value_type {
        return Err("modify expression handler return type mismatch".into());
    }
    let extra_handler_args = &handler.args[1..];
    let mut injected = 0usize;
    let indices = select_methods_for(
        target,
        class_names,
        &info.methods,
        &info.desc_targets,
        handler_name,
        handler_desc,
    )?;
    for index in indices {
        ensure_share_slots_for_handler(target, index, mixin, method, ctx)?;
        let target_method = target.methods[index].clone();
        let slice_resolver = SliceResolver {
            target_method: &target_method,
            method,
        };
        let target_desc = target_method.descriptor.clone();
        let target_static = target_method.access & 0x0008 != 0;
        let target_method_name = target_method.name.clone();
        let target_slots = target_arg_slots(&target_desc, target_static)?;
        for at in &info.ats {
            if at.shift.is_some() && at.shift.as_deref() != Some("NONE") {
                return Err("modify expression shift is not supported".into());
            }
            let point = at.value.to_ascii_uppercase();
            let code = target.methods[index]
                .code
                .clone()
                .ok_or("target method has no code")?;
            let mut decoded = decode_code(&code)?;
            let super_call = find_super_call(target, &decoded, &target_method);
            let slice = select_slice(&info.slices, at, true)?;
            let flow = build_expr_flow(target, &target_method, &decoded)?;
            let matches: Vec<ExpressionMatch> = match point.as_str() {
                "INVOKE" | "INVOKE_STRING" => find_invoke_positions(
                    target,
                    &decoded,
                    at,
                    slice,
                    ctx.redirects,
                    Some(&slice_resolver),
                )?
                .into_iter()
                .map(|position| ExpressionMatch {
                    position,
                    comparison_op: None,
                })
                .collect(),
                "FIELD" => find_field_positions(
                    target,
                    &decoded,
                    at,
                    slice,
                    Some(&slice_resolver),
                )?
                .into_iter()
                .map(|position| ExpressionMatch {
                    position,
                    comparison_op: None,
                })
                .collect(),
                "MIXINEXTRAS:EXPRESSION" => find_expression_matches(
                    target,
                    &target_method,
                    &decoded,
                    at,
                    method,
                    slice,
                    Some(&slice_resolver),
                )?,
                other => return Err(format!("unsupported modify expression point {other}")),
            };
            injected += matches.len();
            let mut next_local = decoded.max_locals;
            for item in matches.into_iter().rev() {
                let pos = item.position;
                let mut match_pos = pos;
                let mut comparison_site = None;
                if let Some(op) = &item.comparison_op {
                    let Some(site) = comparison_site_at(target, &decoded, &flow, pos, op)? else {
                        return Err("expression comparison target is not a comparison".into());
                    };
                    match_pos = site.position;
                    comparison_site = Some(site);
                }
                let pc = position_pc(&decoded, match_pos);
                let extra_sources = parse_extra_args(
                    target,
                    &target_method,
                    &target_desc,
                    extra_handler_args,
                    &method.parameter_annotations,
                    &method.parameter_generics,
                    &mixin.name,
                    1,
                    pc,
                    ctx,
                )?;
                check_handler_staticness(
                    target_static,
                    handler_static,
                    &target_method_name,
                    match_pos,
                    super_call,
                )?;
                if let Some(site) = comparison_site {
                    if value_type != "Z" {
                        return Err("modify expression handler type mismatch".into());
                    }
                    if site.cmp_opcode.is_some() && site.branch_pos != site.position + 1 {
                        return Err(
                            "complex comparison branch must immediately follow comparison".into(),
                        );
                    }
                    let target_branch = match decoded.insns.get(site.branch_pos) {
                        Some(Insn::Branch(_, target)) => *target,
                        _ => return Err("comparison branch target missing".into()),
                    };
                    let temp_slot = next_local;
                    next_local += 1;
                    let mut asm = Asm::new();
                    emit_comparison_boolean(&mut asm, &site, false);
                    asm.emit(Insn::Local(store_op("Z"), temp_slot));
                    let mut sources = Vec::with_capacity(1 + extra_sources.len());
                    sources.push(ArgSource::Local(temp_slot, "Z".into()));
                    sources.extend(extra_sources);
                    emit_handler_invoke(
                        target,
                        &mut asm,
                        &target_name,
                        handler_name,
                        handler_desc,
                        handler_static,
                        handler_private,
                        &sources,
                        &target_slots,
                        &[],
                        false,
                        &mut next_local,
                    )?;
                    let branch_offset = asm.insns.len();
                    asm.emit(Insn::Branch(if site.jump_on_true { 0x9a } else { 0x99 }, 0));
                    let fragment = asm.finish()?;
                    replace_range_with_branch_target(
                        &mut decoded.insns,
                        &mut decoded.handlers,
                        site.position,
                        site.branch_pos + 1,
                        fragment,
                        branch_offset,
                        target_branch,
                    )?;
                    continue;
                }
                if matches!(decoded.insns.get(pos), Some(Insn::Cp(0xbb, _))) {
                    let Some((init_pos, owner, _)) = find_init_for_new(target, &decoded, pos, None)?
                    else {
                        return Err("modify expression NEW constructor not found".into());
                    };
                    let object_type = format!("L{owner};");
                    if object_type != value_type {
                        return Err("modify expression handler type mismatch".into());
                    }
                    let is_dup = matches!(decoded.insns.get(pos + 1), Some(Insn::Op(0x59)));
                    let mut init_pos = init_pos;
                    if !is_dup {
                        splice(
                            &mut decoded.insns,
                            &mut decoded.handlers,
                            pos + 1,
                            vec![Insn::Op(0x59)],
                        );
                        init_pos += 1;
                    }
                    let original = match decoded.insns.get(init_pos) {
                        Some(Insn::Invoke(op, constant, count)) => {
                            Insn::Invoke(*op, *constant, *count)
                        }
                        _ => return Err("modify expression NEW constructor missing".into()),
                    };
                    let temp_slot = next_local;
                    next_local += type_width(&object_type) as u16;
                    let mut asm = Asm::new();
                    asm.emit(original);
                    asm.emit(Insn::Local(store_op(&object_type), temp_slot));
                    let mut sources = Vec::with_capacity(1 + extra_sources.len());
                    sources.push(ArgSource::Local(temp_slot, object_type.clone()));
                    sources.extend(extra_sources);
                    emit_handler_invoke(
                        target,
                        &mut asm,
                        &target_name,
                        handler_name,
                        handler_desc,
                        handler_static,
                        handler_private,
                        &sources,
                        &target_slots,
                        &[],
                        false,
                        &mut next_local,
                    )?;
                    if !is_dup {
                        asm.emit(Insn::Op(0x57));
                    }
                    let fragment = asm.finish()?;
                    replace(&mut decoded.insns, &mut decoded.handlers, init_pos, fragment);
                    continue;
                }
                if matches!(
                    decoded.insns.get(pos),
                    Some(Insn::Byte(0xbc, _)) | Some(Insn::Cp(0xbd, _))
                ) {
                    if let Some(last_store) = array_creation_last_store(&decoded, &flow, pos) {
                        let array_type = flow
                            .types
                            .get(pos)
                            .cloned()
                            .flatten()
                            .ok_or("array creation type missing")?;
                        if array_type != value_type {
                            return Err("modify expression handler type mismatch".into());
                        }
                        let temp_slot = next_local;
                        next_local += type_width(&array_type) as u16;
                        let mut asm = Asm::new();
                        asm.emit(Insn::Local(store_op(&array_type), temp_slot));
                        let mut sources = Vec::with_capacity(1 + extra_sources.len());
                        sources.push(ArgSource::Local(temp_slot, array_type.clone()));
                        sources.extend(extra_sources);
                        emit_handler_invoke(
                            target,
                            &mut asm,
                            &target_name,
                            handler_name,
                            handler_desc,
                            handler_static,
                            handler_private,
                            &sources,
                            &target_slots,
                            &[],
                            false,
                            &mut next_local,
                        )?;
                        let fragment = asm.finish()?;
                        splice(
                            &mut decoded.insns,
                            &mut decoded.handlers,
                            last_store + 1,
                            fragment,
                        );
                        continue;
                    }
                }
                let expr_type = flow
                    .types
                    .get(pos)
                    .cloned()
                    .flatten()
                    .ok_or("modify expression target is not a supported expression")?;
                if expr_type != value_type {
                    return Err("modify expression handler type mismatch".into());
                }
                let original = decoded
                    .insns
                    .get(pos)
                    .cloned()
                    .ok_or("modify expression target missing")?;
                let temp_slot = next_local;
                next_local += type_width(&value_type) as u16;
                let mut asm = Asm::new();
                asm.emit(original);
                asm.emit(Insn::Local(store_op(&value_type), temp_slot));
                let mut sources = Vec::with_capacity(1 + extra_sources.len());
                sources.push(ArgSource::Local(temp_slot, value_type.clone()));
                sources.extend(extra_sources);
                emit_handler_invoke(
                    target,
                    &mut asm,
                    &target_name,
                    handler_name,
                    handler_desc,
                    handler_static,
                    handler_private,
                    &sources,
                    &target_slots,
                    &[],
                    false,
                    &mut next_local,
                )?;
                let fragment = asm.finish()?;
                replace(&mut decoded.insns, &mut decoded.handlers, pos, fragment);
            }
            decoded.max_locals = next_local;
            decoded.max_stack = decoded.max_stack.max(16);
            target.methods[index].code = Some(encode_code(&decoded)?);
        }
    }
    check_injection_count(
        injected,
        required_injections(mixin, info.require),
        info.allow,
    )?;
    Ok(injected)
}

#[derive(Clone, Debug)]
enum WrapOperation {
    Method {
        owner: String,
        name: String,
        desc: String,
        opcode: u8,
        redirect_handler: bool,
    },
    Field {
        owner: String,
        name: String,
        desc: String,
        opcode: u8,
    },
    Constructor {
        owner: String,
        desc: String,
    },
    Constant {
        kind: ConstantKind,
    },
    Comparison {
        cmp_opcode: Option<u8>,
        branch_opcode: u8,
        eval_branch_opcode: u8,
        jump_on_true: bool,
        left_type: String,
        right_type: String,
    },
    Simple {
        opcode: u8,
        operand: Option<u16>,
        dims: Option<u8>,
        args: Vec<String>,
        ret: String,
    },
    InvokeDynamic {
        constant: u16,
        desc: String,
    },
    WrapMethod {
        original_name: String,
        original_desc: String,
        original_static: bool,
        original_private: bool,
    },
}

impl WrapOperation {
    fn key(&self) -> String {
        match self {
            WrapOperation::Method {
                owner,
                name,
                desc,
                opcode,
                redirect_handler,
            } => format!("m:{owner}:{name}:{desc}:{opcode}:{redirect_handler}"),
            WrapOperation::Field {
                owner,
                name,
                desc,
                opcode,
            } => format!("f:{owner}:{name}:{desc}:{opcode}"),
            WrapOperation::Constructor { owner, desc } => format!("n:{owner}:{desc}"),
            WrapOperation::Constant { kind } => format!("c:{kind:?}"),
            WrapOperation::Comparison {
                cmp_opcode,
                branch_opcode,
                eval_branch_opcode,
                jump_on_true,
                left_type,
                right_type,
            } => format!(
                "cmp:{cmp_opcode:?}:{branch_opcode}:{eval_branch_opcode}:{jump_on_true}:{left_type}:{right_type}"
            ),
            WrapOperation::Simple {
                opcode,
                operand,
                dims,
                args,
                ret,
            } => format!("s:{opcode}:{operand:?}:{dims:?}:{args:?}:{ret}"),
            WrapOperation::InvokeDynamic { constant, desc } => format!("id:{constant}:{desc}"),
            WrapOperation::WrapMethod {
                original_name,
                original_desc,
                original_static,
                original_private,
            } => format!(
                "wm:{original_name}:{original_desc}:{original_static}:{original_private}"
            ),
        }
    }

    fn expected_args(&self) -> Result<Vec<String>, String> {
        Ok(match self {
            WrapOperation::Method {
                owner,
                desc,
                opcode,
                redirect_handler,
                ..
            } => {
                let sig = parse_method_desc(desc)?;
                let mut expected = Vec::new();
                if *opcode != 0xb8 && !*redirect_handler {
                    expected.push(format!("L{owner};"));
                }
                expected.extend(sig.args);
                expected
            }
            WrapOperation::Field {
                owner,
                desc,
                opcode,
                ..
            } => match *opcode {
                0xb2 => Vec::new(),
                0xb3 => vec![desc.clone()],
                0xb4 => vec![format!("L{owner};")],
                0xb5 => vec![format!("L{owner};"), desc.clone()],
                _ => return Err("unsupported field opcode".into()),
            },
            WrapOperation::Constructor { desc, .. } => parse_method_desc(desc)?.args,
            WrapOperation::Constant { .. } => Vec::new(),
            WrapOperation::Comparison {
                left_type,
                right_type,
                ..
            } => vec![left_type.clone(), right_type.clone()],
            WrapOperation::Simple { args, .. } => args.clone(),
            WrapOperation::InvokeDynamic { desc, .. } => parse_method_desc(desc)?.args,
            WrapOperation::WrapMethod { original_desc, .. } => {
                parse_method_desc(original_desc)?.args
            }
        })
    }

    fn return_type(&self) -> Result<String, String> {
        Ok(match self {
            WrapOperation::Method { desc, .. } => parse_method_desc(desc)?.ret,
            WrapOperation::Field { desc, opcode, .. } => match *opcode {
                0xb2 | 0xb4 => desc.clone(),
                _ => "V".into(),
            },
            WrapOperation::Constructor { owner, .. } => format!("L{owner};"),
            WrapOperation::Constant { kind } => kind.descriptor().to_owned(),
            WrapOperation::Comparison { .. } => "Z".into(),
            WrapOperation::Simple { ret, .. } => ret.clone(),
            WrapOperation::InvokeDynamic { desc, .. } => parse_method_desc(desc)?.ret,
            WrapOperation::WrapMethod { original_desc, .. } => {
                parse_method_desc(original_desc)?.ret
            }
        })
    }
}

#[derive(Clone, Debug)]
enum WrapCallee {
    Operation(WrapOperation),
    WrapChain {
        handler_name: String,
        handler_desc: String,
        handler_static: bool,
        handler_opcode: u8,
        expected: Vec<String>,
        trailing: Vec<String>,
        original: Box<WrapOperation>,
    },
}

impl WrapCallee {
    fn key(&self) -> String {
        match self {
            WrapCallee::Operation(operation) => operation.key(),
            WrapCallee::WrapChain {
                handler_name,
                handler_desc,
                ..
            } => format!("wc:{handler_name}:{handler_desc}"),
        }
    }
}

fn simple_binary_type(opcode: u8) -> &'static str {
    match (opcode - 0x60) % 4 {
        0 => "I",
        1 => "J",
        2 => "F",
        _ => "D",
    }
}

fn simple_unary_type(opcode: u8) -> &'static str {
    match opcode {
        0x74 => "I",
        0x75 => "J",
        0x76 => "F",
        _ => "D",
    }
}

fn simple_conversion_input(opcode: u8) -> &'static str {
    match opcode {
        0x85..=0x87 | 0x91..=0x93 => "I",
        0x88..=0x8a => "J",
        0x8b..=0x8d => "F",
        _ => "D",
    }
}

fn simple_conversion_output(opcode: u8) -> &'static str {
    match opcode {
        0x85 => "J",
        0x86 => "F",
        0x87 => "D",
        0x88 => "I",
        0x89 => "F",
        0x8a => "D",
        0x8b => "I",
        0x8c => "J",
        0x8d => "D",
        0x8e => "I",
        0x8f => "J",
        0x90 => "F",
        0x91 => "B",
        0x92 => "C",
        _ => "S",
    }
}

fn simple_array_load_array_type(opcode: u8) -> &'static str {
    match opcode {
        0x2e => "[I",
        0x2f => "[J",
        0x30 => "[F",
        0x31 => "[D",
        0x32 => "[Ljava/lang/Object;",
        0x33 => "[B",
        0x34 => "[C",
        _ => "[S",
    }
}

fn simple_array_load_element_type(opcode: u8) -> &'static str {
    match opcode {
        0x2e => "I",
        0x2f => "J",
        0x30 => "F",
        0x31 => "D",
        0x32 => "Ljava/lang/Object;",
        0x33 => "B",
        0x34 => "C",
        _ => "S",
    }
}

fn simple_array_store_array_type(opcode: u8) -> &'static str {
    match opcode {
        0x4f => "[I",
        0x50 => "[J",
        0x51 => "[F",
        0x52 => "[D",
        0x53 => "[Ljava/lang/Object;",
        0x54 => "[B",
        0x55 => "[C",
        _ => "[S",
    }
}

fn simple_array_store_element_type(opcode: u8) -> &'static str {
    match opcode {
        0x4f => "I",
        0x50 => "J",
        0x51 => "F",
        0x52 => "D",
        0x53 => "Ljava/lang/Object;",
        0x54 => "B",
        0x55 => "C",
        _ => "S",
    }
}

fn simple_wrap_info(
    target: &ClassFile,
    decoded: &DecodedCode,
    flow: &ExprFlow,
    pos: usize,
) -> Result<(WrapOperation, Vec<String>, String), String> {
    let input_types = flow.input_types.get(pos).cloned().unwrap_or_default();
    let input = |index: usize, default: &str| -> String {
        input_types
            .get(index)
            .cloned()
            .flatten()
            .unwrap_or_else(|| default.to_owned())
    };
    let result = flow.types.get(pos).cloned().flatten();
    let insn = decoded
        .insns
        .get(pos)
        .ok_or("wrap operation target missing")?;
    let (opcode, operand, dims, args, ret) = match insn {
        Insn::Op(op) if (0x60..=0x73).contains(op) => {
            let ty = simple_binary_type(*op);
            (
                *op,
                None,
                None,
                vec![input(0, ty), input(1, ty)],
                result.unwrap_or_else(|| ty.to_owned()),
            )
        }
        Insn::Op(op) if (0x74..=0x77).contains(op) => {
            let ty = simple_unary_type(*op);
            (
                *op,
                None,
                None,
                vec![input(0, ty)],
                result.unwrap_or_else(|| ty.to_owned()),
            )
        }
        Insn::Op(op) if (0x78..=0x7d).contains(op) => {
            let ty = if (*op - 0x78) % 2 == 0 { "I" } else { "J" };
            (
                *op,
                None,
                None,
                vec![input(0, ty), input(1, "I")],
                result.unwrap_or_else(|| ty.to_owned()),
            )
        }
        Insn::Op(op) if (0x7e..=0x83).contains(op) => {
            let ty = if (*op - 0x7e) % 2 == 0 { "I" } else { "J" };
            (
                *op,
                None,
                None,
                vec![input(0, ty), input(1, ty)],
                result.unwrap_or_else(|| ty.to_owned()),
            )
        }
        Insn::Op(op) if (0x85..=0x93).contains(op) => {
            let input_ty = simple_conversion_input(*op);
            let output_ty = simple_conversion_output(*op);
            (
                *op,
                None,
                None,
                vec![input(0, input_ty)],
                result.unwrap_or_else(|| output_ty.to_owned()),
            )
        }
        Insn::Op(op) if (0x94..=0x98).contains(op) => {
            let ty = match *op {
                0x94 => "J",
                0x95 | 0x96 => "F",
                _ => "D",
            };
            (
                *op,
                None,
                None,
                vec![input(0, ty), input(1, ty)],
                "I".into(),
            )
        }
        Insn::Op(op) if (0x2e..=0x35).contains(op) => {
            let array_ty = simple_array_load_array_type(*op);
            let element_ty = simple_array_load_element_type(*op);
            (
                *op,
                None,
                None,
                vec![input(0, array_ty), "I".into()],
                result.unwrap_or_else(|| element_ty.to_owned()),
            )
        }
        Insn::Op(op) if (0x4f..=0x56).contains(op) => {
            let array_ty = simple_array_store_array_type(*op);
            let element_ty = simple_array_store_element_type(*op);
            (
                *op,
                None,
                None,
                vec![
                    input(0, array_ty),
                    "I".into(),
                    input(2, element_ty),
                ],
                "V".into(),
            )
        }
        Insn::Op(0xbe) => (
            0xbe,
            None,
            None,
            vec![input(0, "[Ljava/lang/Object;")],
            "I".into(),
        ),
        Insn::Byte(0xbc, atype) => (
            0xbc,
            Some(*atype as u16),
            None,
            vec!["I".into()],
            result
                .or_else(|| newarray_type(*atype).map(str::to_owned))
                .ok_or("invalid newarray type")?,
        ),
        Insn::Cp(op, constant) if matches!(op, 0xbd | 0xc0 | 0xc1) => {
            let owner = target.class_name(*constant as usize)?;
            let (args, ret) = match *op {
                0xbd => (
                    vec!["I".into()],
                    result.unwrap_or_else(|| {
                        if owner.starts_with('[') {
                            format!("[{owner}")
                        } else {
                            format!("[L{owner};")
                        }
                    }),
                ),
                0xc0 => (
                    vec!["Ljava/lang/Object;".into()],
                    result.unwrap_or_else(|| {
                        if owner.starts_with('[') {
                            owner
                        } else {
                            format!("L{owner};")
                        }
                    }),
                ),
                _ => (vec!["Ljava/lang/Object;".into()], "Z".into()),
            };
            (*op, Some(*constant), None, args, ret)
        }
        Insn::MultiANewArray(constant, dims) => (
            0xc5,
            Some(*constant),
            Some(*dims),
            vec!["I".into(); *dims as usize],
            result.unwrap_or_else(|| target.class_name(*constant as usize).unwrap_or_default()),
        ),
        _ => return Err("unsupported wrap operation expression target".into()),
    };
    let operation = WrapOperation::Simple {
        opcode,
        operand,
        dims,
        args: args.clone(),
        ret: ret.clone(),
    };
    Ok((operation, args, ret))
}

fn clone_wrap_handler(
    target: &mut ClassFile,
    handler_name: &str,
    handler_desc: &str,
    ordinal: usize,
) -> Result<String, String> {
    let index = find_method_index(target, handler_name, handler_desc)
        .ok_or("missing wrap handler method")?;
    let method = target.methods[index].clone();
    let base = format!("{handler_name}$wrap${ordinal}");
    let new_name = unique_method_name(target, &base);
    target.methods.push(Method {
        access: method.access,
        name: new_name.clone(),
        descriptor: method.descriptor,
        attributes: method.attributes,
        code: method.code,
    });
    Ok(new_name)
}

fn apply_wrap_operation(
    target: &mut ClassFile,
    mixin: &MixinInfo,
    method: &MixinMethod,
    handler_name: &str,
    handler_desc: &str,
    handler_static: bool,
    handler_private: bool,
    info: &PointInfo,
    _classes: &BTreeMap<String, Vec<u8>>,
    class_names: &[String],
    ctx: &mut MixinContext,
) -> Result<usize, String> {
    let target_name = target.this_name()?;
    let handler = parse_method_desc(handler_desc)?;
    if handler.args.is_empty() {
        return Err("wrap operation handler needs Operation".into());
    }
    let operation_desc = format!("L{OPERATION};");
    let operation_index = handler
        .args
        .iter()
        .position(|ty| ty == &operation_desc)
        .ok_or("wrap operation handler missing Operation")?;
    let mut injected = 0usize;
    let mut clones: HashMap<String, String> = HashMap::new();
    let indices = select_methods_for(
        target,
        class_names,
        &info.methods,
        &info.desc_targets,
        handler_name,
        handler_desc,
    )?;
    for index in indices {
        ensure_share_slots_for_handler(target, index, mixin, method, ctx)?;
        let target_method = target.methods[index].clone();
        let slice_resolver = SliceResolver {
            target_method: &target_method,
            method,
        };
        let target_desc = target_method.descriptor.clone();
        let target_static = target_method.access & 0x0008 != 0;
        let target_method_name = target_method.name.clone();
        let target_slots = target_arg_slots(&target_desc, target_static)?;
        let target_sig = parse_method_desc(&target_desc)?;
        for at in &info.ats {
            let point = at.value.to_ascii_uppercase();
            if at.shift.is_some() && at.shift.as_deref() != Some("NONE") {
                return Err("wrap operation shift is not supported".into());
            }
            let code = target.methods[index]
                .code
                .clone()
                .ok_or("target method has no code")?;
            let mut decoded = decode_code(&code)?;
            let super_call = find_super_call(target, &decoded, &target_method);
            let slice = select_slice(&info.slices, at, true)?;
            let flow = build_expr_flow(target, &target_method, &decoded)?;
            let matches: Vec<ExpressionMatch> = match point.as_str() {
                "INVOKE" | "INVOKE_STRING" => find_invoke_positions(
                    target,
                    &decoded,
                    at,
                    slice,
                    ctx.redirects,
                    Some(&slice_resolver),
                )?
                .into_iter()
                .map(|position| ExpressionMatch {
                    position,
                    comparison_op: None,
                })
                .collect(),
                "FIELD" => find_field_positions(
                    target,
                    &decoded,
                    at,
                    slice,
                    Some(&slice_resolver),
                )?
                .into_iter()
                .map(|position| ExpressionMatch {
                    position,
                    comparison_op: None,
                })
                .collect(),
                "NEW" => find_new_positions(
                    target,
                    &decoded,
                    at,
                    slice,
                    Some(&slice_resolver),
                )?
                .into_iter()
                .map(|position| ExpressionMatch {
                    position,
                    comparison_op: None,
                })
                .collect(),
                "CONSTANT" => find_constant_positions(
                    target,
                    &decoded,
                    at,
                    slice,
                    Some(&slice_resolver),
                )?
                .into_iter()
                .map(|position| ExpressionMatch {
                    position,
                    comparison_op: None,
                })
                .collect(),
                "MIXINEXTRAS:EXPRESSION" => find_expression_matches(
                    target,
                    &target_method,
                    &decoded,
                    at,
                    method,
                    slice,
                    Some(&slice_resolver),
                )?,
                other => return Err(format!("unsupported wrap operation point {other}")),
            };
            injected += matches.len();
            let mut next_local = decoded.max_locals;
            for item in matches.into_iter().rev() {
                let pos = item.position;
                let effective_point = if point == "MIXINEXTRAS:EXPRESSION" {
                    if item.comparison_op.is_some() {
                        "COMPARISON"
                    } else {
                        match &decoded.insns[pos] {
                            Insn::Invoke(0xba, _, _) => "INVOKEDYNAMIC",
                            Insn::Invoke(..) => "INVOKE",
                            Insn::Cp(op, _) if matches!(op, 0xb2..=0xb5) => "FIELD",
                            Insn::Cp(0xbb, _) => "NEW",
                            Insn::Branch(..) => "COMPARISON",
                            _ if constant_insn(target, &decoded.insns[pos])?.is_some() => {
                                "CONSTANT"
                            }
                            Insn::Op(op)
                                if matches!(
                                    op,
                                    0x2e..=0x35
                                        | 0x4f..=0x56
                                        | 0x60..=0x73
                                        | 0x74..=0x77
                                        | 0x78..=0x83
                                        | 0x85..=0x93
                                        | 0x94..=0x98
                                        | 0xbe
                                ) =>
                            {
                                "SIMPLE"
                            }
                            Insn::Byte(0xbc, _)
                            | Insn::Cp(0xbd | 0xc0 | 0xc1, _)
                            | Insn::MultiANewArray(..) => "SIMPLE",
                            _ => return Err("unsupported wrap operation expression target".into()),
                        }
                    }
                } else {
                    point.as_str()
                };
                let mut comparison_site = None;
                let (callee, mut expected, return_type, new_info) = match effective_point {
                    "COMPARISON" => {
                        let op = item
                            .comparison_op
                            .as_deref()
                            .ok_or("wrap operation comparison expression missing operator")?;
                        let Some(site) = comparison_site_at(target, &decoded, &flow, pos, op)?
                        else {
                            return Err("wrap operation comparison target is not a comparison".into());
                        };
                        let expected = vec![site.left_type.clone(), site.right_type.clone()];
                        let operation = WrapOperation::Comparison {
                            cmp_opcode: site.cmp_opcode,
                            branch_opcode: site.branch_opcode,
                            eval_branch_opcode: site.eval_branch_opcode,
                            jump_on_true: site.jump_on_true,
                            left_type: site.left_type.clone(),
                            right_type: site.right_type.clone(),
                        };
                        comparison_site = Some(site);
                        (
                            WrapCallee::Operation(operation),
                            expected,
                            "Z".to_owned(),
                            None,
                        )
                    }
                    "INVOKE" | "INVOKE_STRING" => {
                        let (callee_op, callee_const) = match &decoded.insns[pos] {
                            Insn::Invoke(op, constant, _) => (*op, *constant),
                            _ => return Err("wrap operation target is not an invoke".into()),
                        };
                        let (callee_owner, callee_name, callee_desc) =
                            resolve_method_ref(target, callee_const)?;
                        if callee_name == "<init>" {
                            return Err("wrap operation of constructor is not supported".into());
                        }
                        let callee_sig = parse_method_desc(&callee_desc)?;
                        if let Some(original_op) = ctx
                            .wrap_handlers
                            .get(&(
                                target_name.clone(),
                                callee_name.clone(),
                                callee_desc.clone(),
                            ))
                            .cloned()
                        {
                            let expected = original_op.expected_args()?;
                            let return_type = original_op.return_type()?;
                            let previous_sig = parse_method_desc(&callee_desc)?;
                            if previous_sig.args.len() < expected.len() + 1
                                || previous_sig.args[..expected.len()] != expected[..]
                                || previous_sig.args[expected.len()].as_str()
                                    != operation_desc.as_str()
                            {
                                return Err(
                                    "wrap operation chaining requires the previous handler to take the wrapped arguments and Operation".into(),
                                );
                            }
                            let trailing = previous_sig.args[expected.len() + 1..].to_vec();
                            let previous_static = callee_op == 0xb8;
                            if !previous_static && handler_static {
                                return Err(
                                    "wrap operation chaining requires a non-static handler for a non-static previous handler".into(),
                                );
                            }
                            let current_trailing = &handler.args[operation_index + 1..];
                            if current_trailing.len() < trailing.len()
                                || current_trailing[..trailing.len()] != trailing[..]
                            {
                                return Err(
                                    "wrap operation chaining requires matching trailing target arguments".into(),
                                );
                            }
                            (
                                WrapCallee::WrapChain {
                                    handler_name: callee_name,
                                    handler_desc: callee_desc,
                                    handler_static: previous_static,
                                    handler_opcode: callee_op,
                                    expected: expected.clone(),
                                    trailing,
                                    original: Box::new(original_op),
                                },
                                expected,
                                return_type,
                                None,
                            )
                        } else {
                            let redirect_handler = ctx.redirects.contains_key(&(
                                target_name.clone(),
                                callee_name.clone(),
                                callee_desc.clone(),
                            ));
                            let callee_static = callee_op == 0xb8;
                            let mut expected = Vec::new();
                            if !callee_static && !redirect_handler {
                                expected.push(format!("L{callee_owner};"));
                            }
                            expected.extend(callee_sig.args.clone());
                            let operation = WrapOperation::Method {
                                owner: callee_owner,
                                name: callee_name,
                                desc: callee_desc,
                                opcode: callee_op,
                                redirect_handler,
                            };
                            (
                                WrapCallee::Operation(operation),
                                expected,
                                callee_sig.ret.clone(),
                                None,
                            )
                        }
                    }
                    "INVOKEDYNAMIC" => {
                        let constant = match &decoded.insns[pos] {
                            Insn::Invoke(0xba, constant, _) => *constant,
                            _ => return Err("wrap operation target is not invokedynamic".into()),
                        };
                        let desc = invokedynamic_call_desc(target, constant)?
                            .ok_or("wrap operation invokedynamic descriptor missing")?;
                        let sig = parse_method_desc(&desc)?;
                        let operation = WrapOperation::InvokeDynamic { constant, desc };
                        (
                            WrapCallee::Operation(operation),
                            sig.args.clone(),
                            sig.ret.clone(),
                            None,
                        )
                    }
                    "FIELD" => {
                        let (field_op, field_const) = match &decoded.insns[pos] {
                            Insn::Cp(op, constant) if matches!(op, 0xb2..=0xb5) => {
                                (*op, *constant)
                            }
                            _ => return Err("wrap operation target is not a field access".into()),
                        };
                        let (owner, name, desc) = resolve_field_ref(target, field_const)?;
                        let operation = WrapOperation::Field {
                            owner,
                            name,
                            desc,
                            opcode: field_op,
                        };
                        let expected = operation.expected_args()?;
                        let ret = operation.return_type()?;
                        (WrapCallee::Operation(operation), expected, ret, None)
                    }
                    "NEW" => {
                        let Some((init_pos, owner, ctor_desc)) =
                            find_init_for_new(target, &decoded, pos, None)?
                        else {
                            return Err("wrap operation NEW constructor not found".into());
                        };
                        let is_dup = matches!(decoded.insns.get(pos + 1), Some(Insn::Op(0x59)));
                        let operation = WrapOperation::Constructor {
                            owner: owner.clone(),
                            desc: ctor_desc,
                        };
                        let expected = operation.expected_args()?;
                        let ret = operation.return_type()?;
                        (
                            WrapCallee::Operation(operation),
                            expected,
                            ret,
                            Some((init_pos, is_dup)),
                        )
                    }
                    "CONSTANT" => {
                        let kind = constant_insn(target, &decoded.insns[pos])?
                            .ok_or("wrap operation target is not a constant")?;
                        let operation = WrapOperation::Constant { kind };
                        let ret = operation.return_type()?;
                        (WrapCallee::Operation(operation), Vec::new(), ret, None)
                    }
                    "SIMPLE" => {
                        let (operation, expected, ret) =
                            simple_wrap_info(target, &decoded, &flow, pos)?;
                        (WrapCallee::Operation(operation), expected, ret, None)
                    }
                    _ => return Err("unsupported wrap operation point".into()),
                };
                if effective_point == "COMPARISON" {
                    for (index, ty) in expected.iter_mut().enumerate() {
                        if is_int_like(ty) {
                            if let Some(handler_ty) = handler.args.get(index) {
                                if is_int_like(handler_ty) {
                                    *ty = handler_ty.clone();
                                }
                            }
                        }
                    }
                }
                let pc = position_pc(&decoded, pos);
                let mut sources = Vec::new();
                let mut expected_index = 0usize;
                let mut target_arg_index = 0usize;
                for (param_index, ty) in handler.args.iter().enumerate() {
                    if param_index == operation_index {
                        sources.push(ArgSource::Null);
                        continue;
                    }
                    let generic = method
                        .parameter_generics
                        .get(param_index)
                        .and_then(|value| value.as_deref());
                    if let Some(annotation) =
                        handler_param_local_annotation(&method.parameter_annotations, param_index)
                            .or_else(|| {
                                handler_param_share_annotation(
                                    &method.parameter_annotations,
                                    param_index,
                                )
                            })
                    {
                        sources.push(resolve_handler_param_source(
                            target,
                            &target_method,
                            pc,
                            ty,
                            generic,
                            annotation,
                            &mixin.name,
                            ctx,
                        )?);
                    } else if param_index < operation_index {
                        let expected_ty = expected
                            .get(expected_index)
                            .ok_or("wrap operation handler has too many arguments")?;
                        if expected_ty != ty
                            && !(param_has_coerce(&method.parameter_annotations, param_index)
                                && can_coerce(ty, expected_ty))
                        {
                            return Err("wrap operation handler argument type mismatch".into());
                        }
                        sources.push(ArgSource::Expected(expected_index));
                        expected_index += 1;
                    } else {
                        let target_ty = target_sig
                            .args
                            .get(target_arg_index)
                            .ok_or("wrap operation handler has too many arguments")?;
                        if target_ty != ty
                            && !(param_has_coerce(&method.parameter_annotations, param_index)
                                && can_coerce(ty, target_ty))
                        {
                            return Err("wrap operation handler argument type mismatch".into());
                        }
                        sources.push(ArgSource::TargetArg(target_arg_index));
                        target_arg_index += 1;
                    }
                }
                if expected_index != expected.len() {
                    return Err("wrap operation handler missing callee arguments".into());
                }
                if handler.ret != return_type {
                    return Err("wrap operation handler return type mismatch".into());
                }
                check_handler_staticness(
                    target_static,
                    handler_static,
                    &target_method_name,
                    pos,
                    super_call,
                )?;
                let key = callee.key();
                let clone_name = if let Some(name) = clones.get(&key) {
                    name.clone()
                } else {
                    let clone_name = clone_wrap_handler(
                        target,
                        handler_name,
                        handler_desc,
                        clones.len(),
                    )?;
                    rewrite_operation_calls_with(target, &clone_name, handler_desc, &callee)?;
                    let original_operation = match &callee {
                        WrapCallee::Operation(operation) => Some(operation.clone()),
                        WrapCallee::WrapChain { original, .. } => Some((**original).clone()),
                    };
                    if let Some(operation) = original_operation {
                        ctx.wrap_handlers.insert(
                            (
                                target_name.clone(),
                                clone_name.clone(),
                                handler_desc.to_owned(),
                            ),
                            operation.clone(),
                        );
                        if let WrapOperation::Method {
                            owner,
                            name,
                            desc,
                            redirect_handler,
                            ..
                        } = &operation
                        {
                            let original = if *redirect_handler {
                                ctx.redirects
                                    .get(&(target_name.clone(), name.clone(), desc.clone()))
                                    .cloned()
                                    .unwrap_or((owner.clone(), name.clone(), desc.clone()))
                            } else {
                                (owner.clone(), name.clone(), desc.clone())
                            };
                            ctx.redirects.insert(
                                (
                                    target_name.clone(),
                                    clone_name.clone(),
                                    handler_desc.to_owned(),
                                ),
                                original,
                            );
                        }
                    }
                    clones.insert(key, clone_name.clone());
                    clone_name
                };
                let expected_slots = allocate_expected_slots(&mut next_local, &expected);
                if let Some(site) = comparison_site {
                    if site.cmp_opcode.is_some() && site.branch_pos != site.position + 1 {
                        return Err(
                            "complex comparison branch must immediately follow comparison".into(),
                        );
                    }
                    let target_branch = match decoded.insns.get(site.branch_pos) {
                        Some(Insn::Branch(_, target)) => *target,
                        _ => return Err("comparison branch target missing".into()),
                    };
                    let mut asm = Asm::new();
                    if site.stack_arity == 2 {
                        asm.emit(Insn::Local(
                            store_op(&expected[1]),
                            expected_slots[1].0,
                        ));
                        asm.emit(Insn::Local(
                            store_op(&expected[0]),
                            expected_slots[0].0,
                        ));
                    } else {
                        asm.emit(Insn::Local(
                            store_op(&expected[0]),
                            expected_slots[0].0,
                        ));
                        match site.missing_constant {
                            Some(ConstantKind::Null) => asm.emit(Insn::Op(0x01)),
                            Some(ConstantKind::Int(value)) => emit_int(&mut asm, value)?,
                            _ => return Err("comparison missing operand constant".into()),
                        }
                        asm.emit(Insn::Local(
                            store_op(&expected[1]),
                            expected_slots[1].0,
                        ));
                    }
                    emit_handler_invoke(
                        target,
                        &mut asm,
                        &target_name,
                        &clone_name,
                        handler_desc,
                        handler_static,
                        handler_private,
                        &sources,
                        &target_slots,
                        &expected_slots,
                        false,
                        &mut next_local,
                    )?;
                    let branch_offset = asm.insns.len();
                    asm.emit(Insn::Branch(if site.jump_on_true { 0x9a } else { 0x99 }, 0));
                    let fragment = asm.finish()?;
                    replace_range_with_branch_target(
                        &mut decoded.insns,
                        &mut decoded.handlers,
                        site.position,
                        site.branch_pos + 1,
                        fragment,
                        branch_offset,
                        target_branch,
                    )?;
                    continue;
                }
                let mut asm = Asm::new();
                if let WrapCallee::WrapChain {
                    handler_static: previous_static,
                    trailing,
                    ..
                } = &callee
                {
                    for ty in trailing.iter().rev() {
                        asm.emit(Insn::Op(if type_width(ty) == 2 { 0x58 } else { 0x57 }));
                    }
                    asm.emit(Insn::Op(0x57));
                    for i in (0..expected.len()).rev() {
                        asm.emit(Insn::Local(store_op(&expected[i]), expected_slots[i].0));
                    }
                    if !*previous_static {
                        asm.emit(Insn::Op(0x57));
                    }
                } else {
                    for i in (0..expected.len()).rev() {
                        asm.emit(Insn::Local(store_op(&expected[i]), expected_slots[i].0));
                    }
                }
                emit_handler_invoke(
                    target,
                    &mut asm,
                    &target_name,
                    &clone_name,
                    handler_desc,
                    handler_static,
                    handler_private,
                    &sources,
                    &target_slots,
                    &expected_slots,
                    false,
                    &mut next_local,
                )?;
                if let Some((init_pos, is_dup)) = new_info {
                    if !is_dup {
                        asm.emit(Insn::Op(0x57));
                    }
                    let fragment = asm.finish()?;
                    if is_dup {
                        remove_insn(&mut decoded.insns, &mut decoded.handlers, pos + 1);
                    }
                    remove_insn(&mut decoded.insns, &mut decoded.handlers, pos);
                    let init_pos = init_pos - 1 - usize::from(is_dup);
                    replace(
                        &mut decoded.insns,
                        &mut decoded.handlers,
                        init_pos,
                        fragment,
                    );
                } else {
                    let fragment = asm.finish()?;
                    replace(&mut decoded.insns, &mut decoded.handlers, pos, fragment);
                }
            }
            decoded.max_locals = next_local;
            decoded.max_stack = decoded.max_stack.max(16);
            target.methods[index].code = Some(encode_code(&decoded)?);
        }
    }
    check_injection_count(
        injected,
        required_injections(mixin, info.require),
        info.allow,
    )?;
    Ok(injected)
}

fn apply_wrap_method(
    target: &mut ClassFile,
    mixin: &MixinInfo,
    method: &MixinMethod,
    handler_name: &str,
    handler_desc: &str,
    handler_static: bool,
    handler_private: bool,
    info: &WrapMethodInfo,
    _classes: &BTreeMap<String, Vec<u8>>,
    class_names: &[String],
    ctx: &mut MixinContext,
) -> Result<usize, String> {
    let target_name = target.this_name()?;
    let handler = parse_method_desc(handler_desc)?;
    if handler.args.is_empty() {
        return Err("wrap method handler needs Operation".into());
    }
    let operation_desc = format!("L{OPERATION};");
    let operation_index = handler
        .args
        .iter()
        .position(|ty| ty == &operation_desc)
        .ok_or("wrap method handler missing Operation")?;
    let mut matched = Vec::new();
    let indices = select_methods_for(
        target,
        class_names,
        &info.methods,
        &info.desc_targets,
        handler_name,
        handler_desc,
    )?;
    for index in indices {
        if !matched.contains(&index) {
            matched.push(index);
        }
    }
    if matched.is_empty() {
        check_injection_count(
            0,
            required_injections(mixin, info.require),
            info.allow,
        )?;
        return Ok(0);
    }
    if matched.len() != 1 {
        return Err("wrap method must match exactly one target method".into());
    }
    check_injection_count(
        matched.len(),
        required_injections(mixin, info.require),
        info.allow,
    )?;
    let index = matched[0];
    ensure_share_slots_for_handler(target, index, mixin, method, ctx)?;
    let target_method = target.methods[index].clone();
    if target_method.name == "<init>" || target_method.name == "<clinit>" {
        return Err("wrap method cannot target constructors or initializers (<init>/<clinit>)".into());
    }
    let target_desc = target_method.descriptor.clone();
    let target_static = target_method.access & 0x0008 != 0;
    let target_private = target_method.access & 0x0002 != 0;
    let target_method_name = target_method.name.clone();
    let target_sig = parse_method_desc(&target_desc)?;
    if handler_static != target_static {
        return Err("wrap method handler staticness must match target".into());
    }
    if handler.ret != target_sig.ret {
        return Err("wrap method handler return type mismatch".into());
    }
    if operation_index != target_sig.args.len() {
        return Err("wrap method handler Operation must follow target arguments".into());
    }
    let mut sources = Vec::new();
    let mut target_arg_index = 0usize;
    for (param_index, ty) in handler.args.iter().enumerate() {
        if param_index == operation_index {
            sources.push(ArgSource::Null);
            continue;
        }
        let generic = method
            .parameter_generics
            .get(param_index)
            .and_then(|value| value.as_deref());
        if let Some(annotation) = handler_param_local_annotation(&method.parameter_annotations, param_index)
            .or_else(|| handler_param_share_annotation(&method.parameter_annotations, param_index))
        {
            sources.push(resolve_handler_param_source(
                target,
                &target_method,
                0,
                ty,
                generic,
                annotation,
                &mixin.name,
                ctx,
            )?);
        } else if param_index < operation_index {
            let expected = target_sig
                .args
                .get(target_arg_index)
                .ok_or("wrap method handler has too many arguments")?;
            if expected != ty
                && !(param_has_coerce(&method.parameter_annotations, param_index)
                    && can_coerce(ty, expected))
            {
                return Err("wrap method handler argument type mismatch".into());
            }
            sources.push(ArgSource::TargetArg(target_arg_index));
            target_arg_index += 1;
        } else {
            return Err("wrap method handler has unsupported trailing arguments".into());
        }
    }
    if target_arg_index != target_sig.args.len() {
        return Err("wrap method handler missing target arguments".into());
    }
    let original_name = unique_method_name(target, &format!("nclr$original${target_method_name}"));
    target.methods[index].name = original_name.clone();
    rewrite_self_calls(
        target,
        index,
        &target_name,
        &target_method_name,
        &target_desc,
        &original_name,
    )?;
    let target_slots = target_arg_slots(&target_desc, target_static)?;
    let base_locals = if target_static {
        target_sig
            .args
            .iter()
            .map(|ty| type_width(ty) as u16)
            .sum::<u16>()
    } else {
        1 + target_sig
            .args
            .iter()
            .map(|ty| type_width(ty) as u16)
            .sum::<u16>()
    };
    let mut next_local = base_locals;
    let mut asm = Asm::new();
    emit_handler_invoke(
        target,
        &mut asm,
        &target_name,
        handler_name,
        handler_desc,
        handler_static,
        handler_private,
        &sources,
        &target_slots,
        &[],
        false,
        &mut next_local,
    )?;
    asm.emit(Insn::Op(return_op(&target_sig.ret)));
    let max_locals = base_locals.max(next_local);
    let stub = encode_code(&DecodedCode {
        max_stack: 16,
        max_locals,
        insns: asm.finish()?,
        handlers: Vec::new(),
        positions: Vec::new(),
        code_len: 0,
    })?;
    target.methods.push(Method {
        access: target_method.access,
        name: target_method_name.clone(),
        descriptor: target_desc.clone(),
        attributes: target_method.attributes.clone(),
        code: Some(stub),
    });
    rewrite_operation_calls_with(
        target,
        handler_name,
        handler_desc,
        &WrapCallee::Operation(WrapOperation::WrapMethod {
            original_name: original_name.clone(),
            original_desc: target_desc.clone(),
            original_static: target_static,
            original_private: target_private,
        }),
    )?;
    Ok(matched.len())
}

fn rewrite_self_calls(
    target: &mut ClassFile,
    index: usize,
    target_name: &str,
    original_name: &str,
    original_desc: &str,
    new_name: &str,
) -> Result<(), String> {
    let code = target.methods[index]
        .code
        .clone()
        .ok_or("original method has no code")?;
    let mut decoded = decode_code(&code)?;
    let mut changed = false;
    for insn in &mut decoded.insns {
        if let Insn::Invoke(op, constant, count) = insn {
            if *op == 0xba {
                continue;
            }
            let (owner, name, desc) = resolve_method_ref(target, *constant)?;
            if owner == target_name && name == original_name && desc == original_desc {
                let reference = target.methodref(target_name, new_name, original_desc, false)?;
                *insn = Insn::Invoke(*op, reference, *count);
                changed = true;
            }
        }
    }
    if changed {
        target.methods[index].code = Some(encode_code(&decoded)?);
    }
    Ok(())
}

fn emit_unbox_array_element(
    target: &mut ClassFile,
    asm: &mut Asm,
    array_slot: u16,
    index: usize,
    ty: &str,
) -> Result<(), String> {
    asm.emit(Insn::Local(0x19, array_slot));
    if index <= 5 {
        asm.emit(Insn::Op(0x03 + index as u8));
    } else if index <= 127 {
        asm.emit(Insn::Byte(0x10, index as u8));
    } else {
        asm.emit(Insn::Short(0x11, index as u16));
    }
    asm.emit(Insn::Op(0x32));
    if let Some((wrapper, _, value_method)) = wrapper_for(ty) {
        let class = target.class(wrapper)?;
        asm.emit(Insn::Cp(0xc0, class));
        let descriptor = format!("(){ty}");
        let reference = target.methodref(wrapper, value_method, &descriptor, false)?;
        asm.emit(Insn::Invoke(0xb6, reference, 0));
    } else if ty != "Ljava/lang/Object;" {
        let class = target.class(class_operand(ty))?;
        asm.emit(Insn::Cp(0xc0, class));
    }
    Ok(())
}

fn emit_box_array_result(
    target: &mut ClassFile,
    asm: &mut Asm,
    ty: &str,
) -> Result<(), String> {
    if ty == "V" {
        asm.emit(Insn::Op(0x01));
    } else if let Some((wrapper, value_of, _)) = wrapper_for(ty) {
        let descriptor = format!("({ty})L{wrapper};");
        let reference = target.methodref(wrapper, value_of, &descriptor, false)?;
        asm.emit(Insn::Invoke(0xb8, reference, 0));
    }
    Ok(())
}

fn emit_simple_operation_instruction(
    asm: &mut Asm,
    opcode: u8,
    operand: Option<u16>,
    dims: Option<u8>,
) -> Result<(), String> {
    match opcode {
        0xbc => asm.emit(Insn::Byte(0xbc, operand.ok_or("simple operation missing operand")? as u8)),
        0xc5 => asm.emit(Insn::MultiANewArray(
            operand.ok_or("simple operation missing operand")?,
            dims.ok_or("simple operation missing dimensions")?,
        )),
        0xbd | 0xc0 | 0xc1 => asm.emit(Insn::Cp(
            opcode,
            operand.ok_or("simple operation missing operand")?,
        )),
        _ => asm.emit(Insn::Op(opcode)),
    }
    Ok(())
}

fn emit_operation_call(
    target: &mut ClassFile,
    asm: &mut Asm,
    array_slot: u16,
    operation: &WrapOperation,
) -> Result<(), String> {
    match operation {
        WrapOperation::Method {
            owner,
            name,
            desc,
            opcode,
            redirect_handler,
        } => {
            let callee_sig = parse_method_desc(desc)?;
            if *redirect_handler {
                if *opcode == 0xb8 {
                    for (arg_index, ty) in callee_sig.args.iter().enumerate() {
                        emit_unbox_array_element(target, asm, array_slot, arg_index, ty)?;
                    }
                    let reference = target.methodref(owner, name, desc, false)?;
                    asm.emit(Insn::Invoke(0xb8, reference, 0));
                } else {
                    asm.emit(Insn::Local(0x19, 0));
                    for (arg_index, ty) in callee_sig.args.iter().enumerate() {
                        emit_unbox_array_element(target, asm, array_slot, arg_index, ty)?;
                    }
                    let interface = *opcode == 0xb9;
                    let reference = target.methodref(owner, name, desc, interface)?;
                    let count = if interface {
                        1 + callee_sig
                            .args
                            .iter()
                            .map(|ty| type_width(ty) as u8)
                            .sum::<u8>()
                    } else {
                        0
                    };
                    asm.emit(Insn::Invoke(*opcode, reference, count));
                }
            } else {
                let callee_static = *opcode == 0xb8;
                let mut expected = Vec::new();
                if !callee_static {
                    expected.push(format!("L{owner};"));
                }
                expected.extend(callee_sig.args.clone());
                for (arg_index, ty) in expected.iter().enumerate() {
                    emit_unbox_array_element(target, asm, array_slot, arg_index, ty)?;
                }
                let interface = *opcode == 0xb9;
                let reference = target.methodref(owner, name, desc, interface)?;
                let count = if interface {
                    1 + callee_sig
                        .args
                        .iter()
                        .map(|ty| type_width(ty) as u8)
                        .sum::<u8>()
                } else {
                    0
                };
                asm.emit(Insn::Invoke(*opcode, reference, count));
            }
            emit_box_array_result(target, asm, &callee_sig.ret)?;
        }
        WrapOperation::Field {
            owner,
            name,
            desc,
            opcode,
        } => {
            let expected: Vec<String> = match *opcode {
                0xb2 => Vec::new(),
                0xb3 => vec![desc.clone()],
                0xb4 => vec![format!("L{owner};")],
                0xb5 => vec![format!("L{owner};"), desc.clone()],
                _ => return Err("unsupported field opcode".into()),
            };
            for (arg_index, ty) in expected.iter().enumerate() {
                emit_unbox_array_element(target, asm, array_slot, arg_index, ty)?;
            }
            let reference = target.fieldref(owner, name, desc)?;
            asm.emit(Insn::Cp(*opcode, reference));
            let ret = match *opcode {
                0xb2 | 0xb4 => desc.clone(),
                _ => "V".to_owned(),
            };
            emit_box_array_result(target, asm, &ret)?;
        }
        WrapOperation::Constructor { owner, desc } => {
            let ctor_sig = parse_method_desc(desc)?;
            let class = target.class(owner)?;
            asm.emit(Insn::Cp(0xbb, class));
            asm.emit(Insn::Op(0x59));
            for (arg_index, ty) in ctor_sig.args.iter().enumerate() {
                emit_unbox_array_element(target, asm, array_slot, arg_index, ty)?;
            }
            let reference = target.methodref(owner, "<init>", desc, false)?;
            asm.emit(Insn::Invoke(0xb7, reference, 0));
        }
        WrapOperation::Constant { kind } => {
            emit_constant_kind(target, asm, kind)?;
            emit_box_array_result(target, asm, kind.descriptor())?;
        }
        WrapOperation::Comparison {
            cmp_opcode,
            eval_branch_opcode,
            jump_on_true,
            left_type,
            right_type,
            ..
        } => {
            emit_unbox_array_element(target, asm, array_slot, 0, left_type)?;
            emit_unbox_array_element(target, asm, array_slot, 1, right_type)?;
            emit_comparison_boolean_parts(
                asm,
                *cmp_opcode,
                *eval_branch_opcode,
                *jump_on_true,
            );
            emit_box_array_result(target, asm, "Z")?;
        }
        WrapOperation::Simple {
            opcode,
            operand,
            dims,
            args,
            ret,
        } => {
            for (arg_index, ty) in args.iter().enumerate() {
                emit_unbox_array_element(target, asm, array_slot, arg_index, ty)?;
            }
            emit_simple_operation_instruction(asm, *opcode, *operand, *dims)?;
            emit_box_array_result(target, asm, ret)?;
        }
        WrapOperation::InvokeDynamic { constant, desc } => {
            let sig = parse_method_desc(desc)?;
            for (arg_index, ty) in sig.args.iter().enumerate() {
                emit_unbox_array_element(target, asm, array_slot, arg_index, ty)?;
            }
            asm.emit(Insn::Invoke(0xba, *constant, 0));
            emit_box_array_result(target, asm, &sig.ret)?;
        }
        WrapOperation::WrapMethod {
            original_name,
            original_desc,
            original_static,
            original_private,
        } => {
            let original_sig = parse_method_desc(original_desc)?;
            if !*original_static {
                asm.emit(Insn::Local(0x19, 0));
            }
            for (arg_index, ty) in original_sig.args.iter().enumerate() {
                emit_unbox_array_element(target, asm, array_slot, arg_index, ty)?;
            }
            let reference =
                target.methodref(&target.this_name()?, original_name, original_desc, false)?;
            let opcode = if *original_static {
                0xb8
            } else if *original_private {
                0xb7
            } else {
                0xb6
            };
            asm.emit(Insn::Invoke(opcode, reference, 0));
            emit_box_array_result(target, asm, &original_sig.ret)?;
        }
    }
    Ok(())
}

fn rewrite_operation_calls_with(
    target: &mut ClassFile,
    handler_name: &str,
    handler_desc: &str,
    callee: &WrapCallee,
) -> Result<(), String> {
    let target_name = target.this_name()?;
    let index = find_method_index(target, handler_name, handler_desc)
        .ok_or("missing wrap handler method")?;
    let current_static = target.methods[index].access & 0x0008 != 0;
    let current_sig = parse_method_desc(handler_desc)?;
    let mut current_slots = Vec::new();
    let mut current_slot = if current_static { 0u16 } else { 1u16 };
    for ty in &current_sig.args {
        current_slots.push((current_slot, ty.clone()));
        current_slot += type_width(ty) as u16;
    }
    let code = target.methods[index]
        .code
        .clone()
        .ok_or("wrap handler has no code")?;
    let mut decoded = decode_code(&code)?;
    let mut positions = Vec::new();
    for (i, insn) in decoded.insns.iter().enumerate() {
        if let Insn::Invoke(0xb9, constant, _) = insn {
            let (owner, name, desc) = resolve_method_ref(target, *constant)?;
            if owner == OPERATION
                && name == "call"
                && desc == "([Ljava/lang/Object;)Ljava/lang/Object;"
            {
                positions.push(i);
            }
        }
    }
    if positions.is_empty() {
        return Ok(());
    }
    let mut next_local = decoded.max_locals;
    for pos in positions.into_iter().rev() {
        let array_slot = next_local;
        next_local += 1;
        let mut asm = Asm::new();
        asm.emit(Insn::Local(0x3a, array_slot));
        asm.emit(Insn::Op(0x57));
        match callee {
            WrapCallee::Operation(operation) => {
                emit_operation_call(target, &mut asm, array_slot, operation)?;
            }
            WrapCallee::WrapChain {
                handler_name,
                handler_desc,
                handler_static,
                handler_opcode,
                expected,
                trailing,
                ..
            } => {
                let handler_sig = parse_method_desc(handler_desc)?;
                if !*handler_static {
                    asm.emit(Insn::Local(0x19, 0));
                }
                for (arg_index, ty) in expected.iter().enumerate() {
                    emit_unbox_array_element(target, &mut asm, array_slot, arg_index, ty)?;
                }
                asm.emit(Insn::Op(0x01));
                for (trailing_index, ty) in trailing.iter().enumerate() {
                    let (slot, slot_ty) = current_slots
                        .get(expected.len() + 1 + trailing_index)
                        .ok_or("wrap operation chaining missing trailing handler argument")?;
                    if slot_ty != ty {
                        return Err(
                            "wrap operation chaining trailing handler argument type mismatch"
                                .into(),
                        );
                    }
                    asm.emit(Insn::Local(load_op(ty), *slot));
                }
                let interface = *handler_opcode == 0xb9;
                let reference =
                    target.methodref(&target_name, handler_name, handler_desc, interface)?;
                let count = if interface {
                    1 + handler_sig
                        .args
                        .iter()
                        .map(|ty| type_width(ty) as u8)
                        .sum::<u8>()
                } else {
                    0
                };
                asm.emit(Insn::Invoke(*handler_opcode, reference, count));
                emit_box_array_result(target, &mut asm, &handler_sig.ret)?;
            }
        }
        let fragment = asm.finish()?;
        replace(&mut decoded.insns, &mut decoded.handlers, pos, fragment);
    }
    decoded.max_locals = next_local;
    decoded.max_stack = decoded.max_stack.max(16);
    target.methods[index].code = Some(encode_code(&decoded)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(bytes: &[u8], max_stack: u16, max_locals: u16) -> Code {
        Code {
            max_stack,
            max_locals,
            code: bytes.to_vec(),
            handlers: Vec::new(),
            attributes: Vec::new(),
        }
    }

    fn u2(value: u16) -> [u8; 2] {
        value.to_be_bytes()
    }

    fn build_target() -> ClassFile {
        let mut target = ClassFile::new("test/Target", "java/lang/Object", 0x0021).unwrap();
        target.add_field(0x0002, "value", "I");
        let object_init = target
            .methodref("java/lang/Object", "<init>", "()V", false)
            .unwrap();
        target.add_method(
            0x0001,
            "<init>",
            "()V",
            Some(code(&[0x2a, 0xb7, u2(object_init)[0], u2(object_init)[1], 0xb1], 1, 1)),
        );
        let value_field = target.fieldref("test/Target", "value", "I").unwrap();
        target.add_method(
            0x0001,
            "get",
            "()I",
            Some(code(&[0x2a, 0xb4, u2(value_field)[0], u2(value_field)[1], 0xac], 1, 1)),
        );
        target.add_method(
            0x0001,
            "set",
            "(I)V",
            Some(code(&[0x2a, 0x1b, 0xb5, u2(value_field)[0], u2(value_field)[1], 0xb1], 2, 2)),
        );
        target.add_method(0x0001, "helper", "()I", Some(code(&[0x10, 7, 0xac], 1, 1)));
        let helper = target.methodref("test/Target", "helper", "()I", false).unwrap();
        target.add_method(
            0x0001,
            "run",
            "()I",
            Some(code(&[0x2a, 0xb6, u2(helper)[0], u2(helper)[1], 0xac], 1, 1)),
        );
        target.add_method(
            0x0001,
            "chain",
            "()I",
            Some(code(&[0x2a, 0xb6, u2(helper)[0], u2(helper)[1], 0x04, 0x60, 0xac], 2, 1)),
        );
        target.add_method(
            0x0001,
            "tail",
            "()I",
            Some(code(&[0x2a, 0xb6, u2(helper)[0], u2(helper)[1], 0xac], 1, 1)),
        );
        target.add_method(
        0x0001,
        "branchy",
        "(I)I",
        Some(code(&[0x1b, 0x99, 0x00, 0x06, 0x10, 0x01, 0xac, 0x10, 0x02, 0xac], 1, 2)),
    );
    target.add_method(0x0001, "ping", "()V", Some(code(&[0xb1], 0, 1)));
        target.add_method(0x0001, "sum", "(II)I", Some(code(&[0x1b, 0x1c, 0x60, 0xac], 2, 3)));
        let static_helper = target
            .methodref("test/Target", "staticHelper", "()I", false)
            .unwrap();
        target.add_method(
            0x0009,
            "callStatic",
            "()I",
            Some(code(&[0xb8, u2(static_helper)[0], u2(static_helper)[1], 0xac], 1, 0)),
        );
        target.add_method(0x0009, "staticHelper", "()I", Some(code(&[0x10, 3, 0xac], 1, 0)));
        target
    }

    fn build_mixin() -> ClassFile {
        let mut mixin = ClassFile::new("test/TargetMixin", "java/lang/Object", 0x0421).unwrap();
        mixin
            .annotate_class(
                Annotation::new(MIXIN).value(
                    "value",
                    AnnotationValue::Array(vec![AnnotationValue::Class("Ltest/Target;".into())]),
                ),
            )
            .unwrap();
        mixin.add_field(0x0002, "value", "I");
        mixin
            .annotate_field("value", "I", Annotation::new(SHADOW))
            .unwrap();
        mixin.add_method(0x0401, "getValue", "()I", None);
        mixin
            .annotate_method(
                "getValue",
                "()I",
                Annotation::new(ACCESSOR).value("value", AnnotationValue::String("value".into())),
            )
            .unwrap();
        mixin.add_method(0x0401, "setValue", "(I)V", None);
        mixin
            .annotate_method(
                "setValue",
                "(I)V",
                Annotation::new(ACCESSOR).value("value", AnnotationValue::String("value".into())),
            )
            .unwrap();
        mixin.add_method(0x0401, "callHelper", "()I", None);
        mixin
            .annotate_method(
                "callHelper",
                "()I",
                Annotation::new(INVOKER).value("value", AnnotationValue::String("helper".into())),
            )
            .unwrap();
        mixin.add_method(0x0401, "helper", "()I", None);
        mixin
            .annotate_method("helper", "()I", Annotation::new(SHADOW))
            .unwrap();
        let shadow_helper = mixin
            .methodref("test/TargetMixin", "helper", "()I", false)
            .unwrap();
        mixin.add_method(
            0x0002,
            "useShadow",
            "()I",
            Some(code(&[0x2a, 0xb6, u2(shadow_helper)[0], u2(shadow_helper)[1], 0xac], 1, 1)),
        );
        let mixin_value = mixin.fieldref("test/TargetMixin", "value", "I").unwrap();
        let on_ping_desc =
            "(Lorg/spongepowered/asm/mixin/injection/callback/CallbackInfo;)V";
        mixin.add_method(
            0x0002,
            "onPing",
            on_ping_desc,
            Some(code(&[0x2a, 0x04, 0xb5, u2(mixin_value)[0], u2(mixin_value)[1], 0xb1], 2, 2)),
        );
        mixin
            .annotate_method(
                "onPing",
                on_ping_desc,
                Annotation::new(INJECT)
                    .value("method", AnnotationValue::String("ping".into()))
                    .value(
                        "at",
                        AnnotationValue::Annotation(
                            Annotation::new(AT).value("value", AnnotationValue::String("HEAD".into())),
                        ),
                    ),
            )
            .unwrap();
        let integer_value_of = mixin
            .methodref("java/lang/Integer", "valueOf", "(I)Ljava/lang/Integer;", false)
            .unwrap();
        let set_return = mixin
            .methodref(
                CALLBACK_RETURNABLE,
                "setReturnValue",
                "(Ljava/lang/Object;)V",
                false,
            )
            .unwrap();
        let cancel = mixin
            .methodref(CALLBACK_RETURNABLE, "cancel", "()V", false)
            .unwrap();
        let on_sum_desc = "(IILorg/spongepowered/asm/mixin/injection/callback/CallbackInfoReturnable;)V";
        let mut on_sum = vec![
            0x2d, 0x1b, 0x1c, 0x60, 0x04, 0x60, 0xb8,
        ];
        on_sum.extend_from_slice(&u2(integer_value_of));
        on_sum.push(0xb6);
        on_sum.extend_from_slice(&u2(set_return));
        on_sum.push(0x2d);
        on_sum.push(0xb6);
        on_sum.extend_from_slice(&u2(cancel));
        on_sum.push(0xb1);
        mixin.add_method(0x0002, "onSum", on_sum_desc, Some(code(&on_sum, 4, 4)));
        mixin
            .annotate_method(
                "onSum",
                on_sum_desc,
                Annotation::new(INJECT)
                    .value("method", AnnotationValue::String("sum".into()))
                    .value("cancellable", AnnotationValue::Boolean(true))
                    .value(
                        "at",
                        AnnotationValue::Annotation(
                            Annotation::new(AT)
                                .value("value", AnnotationValue::String("RETURN".into())),
                        ),
                    ),
            )
            .unwrap();
        let callback_cancel = mixin
        .methodref(CALLBACK_RETURNABLE, "cancel", "()V", false)
        .unwrap();
    let on_chain_desc =
        "(Lorg/spongepowered/asm/mixin/injection/callback/CallbackInfoReturnable;)V";
    let mut on_chain = vec![0x2b, 0xb6];
    on_chain.extend_from_slice(&u2(callback_cancel));
    on_chain.push(0xb1);
    mixin.add_method(0x0002, "onChain", on_chain_desc, Some(code(&on_chain, 1, 2)));
    mixin
        .annotate_method(
            "onChain",
            on_chain_desc,
            Annotation::new(INJECT)
                .value("method", AnnotationValue::String("chain".into()))
                .value("cancellable", AnnotationValue::Boolean(true))
                .value(
                    "at",
                    AnnotationValue::Annotation(
                        Annotation::new(AT)
                            .value("value", AnnotationValue::String("INVOKE".into()))
                            .value(
                                "target",
                                AnnotationValue::String("Ltest/Target;helper()I".into()),
                            ),
                    ),
                ),
        )
        .unwrap();
    let on_tail_desc =
        "(Lorg/spongepowered/asm/mixin/injection/callback/CallbackInfoReturnable;)V";
    let mut on_tail = vec![0x2b, 0x10, 77, 0xb8];
    on_tail.extend_from_slice(&u2(integer_value_of));
    on_tail.push(0xb6);
    on_tail.extend_from_slice(&u2(set_return));
    on_tail.push(0x2b);
    on_tail.push(0xb6);
    on_tail.extend_from_slice(&u2(cancel));
    on_tail.push(0xb1);
    mixin.add_method(0x0002, "onTail", on_tail_desc, Some(code(&on_tail, 3, 2)));
    mixin
        .annotate_method(
            "onTail",
            on_tail_desc,
            Annotation::new(INJECT)
                .value("method", AnnotationValue::String("tail".into()))
                .value("cancellable", AnnotationValue::Boolean(true))
                .value(
                    "at",
                    AnnotationValue::Annotation(
                        Annotation::new(AT)
                            .value("value", AnnotationValue::String("TAIL".into())),
                    ),
                ),
        )
        .unwrap();
    let on_branchy_desc =
        "(Lorg/spongepowered/asm/mixin/injection/callback/CallbackInfoReturnable;)V";
    mixin.add_method(0x0002, "onBranchy", on_branchy_desc, Some(code(&[0xb1], 0, 2)));
    mixin
        .annotate_method(
            "onBranchy",
            on_branchy_desc,
            Annotation::new(INJECT)
                .value("method", AnnotationValue::String("branchy".into()))
                .value(
                    "at",
                    AnnotationValue::Annotation(
                        Annotation::new(AT)
                            .value("value", AnnotationValue::String("HEAD".into())),
                    ),
                ),
        )
        .unwrap();
    let redirect_desc = "(Ltest/Target;)I";
        mixin.add_method(
            0x0002,
            "redirectHelper",
            redirect_desc,
            Some(code(&[0x10, 42, 0xac], 1, 2)),
        );
        mixin
            .annotate_method(
                "redirectHelper",
                redirect_desc,
                Annotation::new(REDIRECT)
                    .value("method", AnnotationValue::String("run".into()))
                    .value(
                        "at",
                        AnnotationValue::Annotation(
                            Annotation::new(AT)
                                .value("value", AnnotationValue::String("INVOKE".into()))
                                .value(
                                    "target",
                                    AnnotationValue::String("Ltest/Target;helper()I".into()),
                                ),
                        ),
                    ),
            )
            .unwrap();
        mixin.add_method(0x000a, "redirectStatic", "()I", Some(code(&[0x10, 99, 0xac], 1, 0)));
        mixin
            .annotate_method(
                "redirectStatic",
                "()I",
                Annotation::new(REDIRECT)
                    .value("method", AnnotationValue::String("callStatic".into()))
                    .value(
                        "at",
                        AnnotationValue::Annotation(
                            Annotation::new(AT)
                                .value("value", AnnotationValue::String("INVOKE".into()))
                                .value(
                                    "target",
                                    AnnotationValue::String("Ltest/Target;staticHelper()I".into()),
                                ),
                        ),
                    ),
            )
            .unwrap();
        mixin
    }

    #[test]
    fn transforms_accessor_invoker_shadow_inject_and_redirect() {
        let mut classes = BTreeMap::new();
        classes.insert("test/Target".into(), build_target().to_bytes().unwrap());
        classes.insert("test/TargetMixin".into(), build_mixin().to_bytes().unwrap());
        let config = MixinConfig {
            name: "test.mixins.json".into(),
            priority: 1000,
            package: "test".into(),
            mixins: vec!["test/TargetMixin".into()],
            client: Vec::new(),
            server: Vec::new(),
        
        ..Default::default()
    };
        let report = transform(&mut classes, &[config]);
        assert!(report.skipped.is_empty(), "{:?}", report.skipped);
        assert_eq!(report.applied, vec!["test/TargetMixin -> test/Target"]);
        let transformed = ClassFile::parse(classes.get("test/Target").unwrap()).unwrap();
        for name in [
            "getValue",
            "setValue",
            "callHelper",
            "nclr$mixin$TargetMixin$useShadow",
            "nclr$mixin$TargetMixin$onPing",
            "nclr$mixin$TargetMixin$onSum",
            "nclr$mixin$TargetMixin$onChain",
            "nclr$mixin$TargetMixin$onTail",
            "nclr$mixin$TargetMixin$onBranchy",
            "nclr$mixin$TargetMixin$redirectHelper",
            "nclr$mixin$TargetMixin$redirectStatic",
        ] {
            assert!(
                transformed.methods.iter().any(|m| m.name == name),
                "missing {name}"
            );
        }
        assert!(transformed.methods.iter().any(|m| m.name == "getValue" && m.code.is_some()));
        assert!(transformed.methods.iter().any(|m| m.name == "setValue" && m.code.is_some()));
        assert!(transformed.methods.iter().any(|m| m.name == "callHelper" && m.code.is_some()));
    }

    fn mixin_class(name: &str, target: &str) -> ClassFile {
        let mut mixin = ClassFile::new(name, "java/lang/Object", 0x0421).unwrap();
        mixin
            .annotate_class(
                Annotation::new(MIXIN).value(
                    "value",
                    AnnotationValue::Array(vec![AnnotationValue::Class(format!("L{target};"))]),
                ),
            )
            .unwrap();
        mixin
    }

    fn at(value: &str) -> Annotation {
        Annotation::new(AT).value("value", AnnotationValue::String(value.into()))
    }

    fn at_expr(id: &str) -> Annotation {
        at("MIXINEXTRAS:EXPRESSION").value("id", AnnotationValue::String(id.into()))
    }

    fn expression(id: &str, value: &str) -> Annotation {
        Annotation::new(EXPRESSION)
            .value("id", AnnotationValue::String(id.into()))
            .value("value", AnnotationValue::String(value.into()))
    }

    fn definition_local_typed(id: &str, ty: &str, index: i32) -> Annotation {
        Annotation::new(DEFINITION)
            .value("id", AnnotationValue::String(id.into()))
            .value(
                "local",
                AnnotationValue::Annotation(
                    Annotation::new(LOCAL)
                        .value("type", AnnotationValue::Class(ty.into()))
                        .value("index", AnnotationValue::Int(index)),
                ),
            )
    }

    fn definition_local(id: &str, index: i32) -> Annotation {
        definition_local_typed(id, "I", index)
    }

    fn definition_type(id: &str, class: &str) -> Annotation {
        Annotation::new(DEFINITION)
            .value("id", AnnotationValue::String(id.into()))
            .value("type", AnnotationValue::Class(format!("L{class};")))
    }

    fn definition_method(id: &str, selector: &str) -> Annotation {
        Annotation::new(DEFINITION)
            .value("id", AnnotationValue::String(id.into()))
            .value("method", AnnotationValue::String(selector.into()))
    }

    fn config(name: &str, mixins: Vec<&str>, priority: i32) -> MixinConfig {
        MixinConfig {
            name: name.into(),
            priority,
            package: "test".into(),
            mixins: mixins.into_iter().map(str::to_owned).collect(),
            client: Vec::new(),
            server: Vec::new(),
            ..Default::default()
        }
    }

    fn transform_mixins(
        target_name: &str,
        mut target: ClassFile,
        mut mixins: Vec<(&str, ClassFile)>,
        configs: Vec<MixinConfig>,
    ) -> (ClassFile, TransformReport) {
        let mut classes = BTreeMap::new();
        classes.insert(target_name.to_owned(), target.to_bytes().unwrap());
        for (name, mixin) in &mut mixins {
            classes.insert((*name).to_owned(), mixin.to_bytes().unwrap());
        }
        let report = transform(&mut classes, &configs);
        let transformed = ClassFile::parse(classes.get(target_name).unwrap()).unwrap();
        (transformed, report)
    }

    fn transform_one(target: ClassFile, mixin: ClassFile) -> (ClassFile, TransformReport) {
        transform_mixins(
            "test/ExprTarget",
            target,
            vec![("test/ExprMixin", mixin)],
            vec![config("test.mixins.json", vec!["test/ExprMixin"], 1000)],
        )
    }

    fn operation_call_zero_args(mixin: &mut ClassFile, operation_slot: u16, ret: &str) -> Vec<u8> {
        let object_class = mixin.class("java/lang/Object").unwrap();
        let call = mixin
            .methodref(
                OPERATION,
                "call",
                "([Ljava/lang/Object;)Ljava/lang/Object;",
                true,
            )
            .unwrap();
        let mut bytes = vec![0x19, operation_slot as u8, 0x03, 0xbd];
        bytes.extend_from_slice(&u2(object_class));
        bytes.push(0xb9);
        bytes.extend_from_slice(&u2(call));
        bytes.push(2);
        bytes.push(0);
        if ret == "V" {
            bytes.push(0x57);
            bytes.push(0xb1);
            return bytes;
        }
        if let Some((wrapper, _, value_method)) = wrapper_for(ret) {
            let class = mixin.class(wrapper).unwrap();
            bytes.push(0xc0);
            bytes.extend_from_slice(&u2(class));
            let desc = format!("(){ret}");
            let method = mixin.methodref(wrapper, value_method, &desc, false).unwrap();
            bytes.push(0xb6);
            bytes.extend_from_slice(&u2(method));
            bytes.push(return_op(ret));
        } else {
            let class = mixin.class(class_operand(ret)).unwrap();
            bytes.push(0xc0);
            bytes.extend_from_slice(&u2(class));
            bytes.push(0xb0);
        }
        bytes
    }

    fn decoded_method(class: &ClassFile, name: &str) -> DecodedCode {
        let method = class
            .methods
            .iter()
            .find(|method| method.name == name)
            .unwrap_or_else(|| panic!("missing method {name}"));
        decode_code(method.code.as_ref().expect("method code")).unwrap()
    }

    fn has_invoke_to(class: &ClassFile, decoded: &DecodedCode, needle: &str) -> bool {
        decoded.insns.iter().any(|insn| {
            if let Insn::Invoke(op, constant, _) = insn {
                if *op == 0xba {
                    return false;
                }
                if let Ok((_, name, _)) = resolve_method_ref(class, *constant) {
                    return name.contains(needle);
                }
            }
            false
        })
    }

    fn ldc_bytes(index: u16) -> Vec<u8> {
        if index <= 255 {
            vec![0x12, index as u8]
        } else {
            vec![0x13, u2(index)[0], u2(index)[1]]
        }
    }

    fn build_expression_target() -> ClassFile {
        let mut target = ClassFile::new("test/ExprTarget", "java/lang/Object", 0x0021).unwrap();
        let object_init = target
            .methodref("java/lang/Object", "<init>", "()V", false)
            .unwrap();
        target.add_method(
            0x0001,
            "<init>",
            "()V",
            Some(code(&[0x2a, 0xb7, u2(object_init)[0], u2(object_init)[1], 0xb1], 1, 1)),
        );
        target.add_method(
            0x0001,
            "greater",
            "(II)Z",
            Some(code(&[0x1b, 0x1c, 0xa4, 0x00, 0x05, 0x04, 0xac, 0x03, 0xac], 2, 3)),
        );
        target.add_method(
            0x0001,
            "not",
            "(I)I",
            Some(code(&[0x1b, 0x02, 0x82, 0xac], 2, 2)),
        );
        target.add_method(
            0x0001,
            "make",
            "()[I",
            Some(code(
                &[0x05, 0xbc, 0x0a, 0x59, 0x03, 0x04, 0x4f, 0x59, 0x04, 0x05, 0x4f, 0xb0],
                3,
                1,
            )),
        );
        target.add_method(
            0x0001,
            "makeEmpty",
            "()[I",
            Some(code(&[0x06, 0xbc, 0x0a, 0xb0], 1, 1)),
        );
        let lambda_impl = target
            .methodref("test/ExprTarget", "lambdaImpl", "()Ljava/lang/String;", false)
            .unwrap();
        let impl_handle = target.method_handle(0x06, lambda_impl).unwrap();
        let sam_type = target.method_type("()Ljava/lang/Object;").unwrap();
        let inst_type = target.method_type("()Ljava/lang/String;").unwrap();
        let bsm_ref = target
            .methodref(
                "java/lang/invoke/LambdaMetafactory",
                "metafactory",
                "(Ljava/lang/invoke/MethodHandles$Lookup;Ljava/lang/String;Ljava/lang/invoke/MethodType;Ljava/lang/invoke/MethodType;Ljava/lang/invoke/MethodHandle;Ljava/lang/invoke/MethodType;)Ljava/lang/invoke/CallSite;",
                false,
            )
            .unwrap();
        let bsm_handle = target.method_handle(0x06, bsm_ref).unwrap();
        let bootstrap = target
            .add_bootstrap_method(bsm_handle, &[sam_type, impl_handle, inst_type])
            .unwrap();
        let indy = target
            .invoke_dynamic(bootstrap, "get", "()Ljava/util/function/Supplier;")
            .unwrap();
        let mut lambda_code = vec![0xba, u2(indy)[0], u2(indy)[1], 0, 0, 0xb0];
        target.add_method(
            0x0001,
            "lambda",
            "()Ljava/util/function/Supplier;",
            Some(code(&lambda_code, 1, 1)),
        );
        let text = target.string("ok").unwrap();
        lambda_code = ldc_bytes(text);
        lambda_code.push(0xb0);
        target.add_method(
            0x000a,
            "lambdaImpl",
            "()Ljava/lang/String;",
            Some(code(&lambda_code, 1, 0)),
        );
        target
    }

    #[test]
    fn expression_parser_supports_comparisons_arrays_and_references() {
        let cmp = parse_expression_string("a > b").unwrap();
        match cmp {
            Expr::Capturing(inner) => match *inner {
                Expr::Comparison { op, .. } => assert_eq!(op, ">"),
                other => panic!("unexpected comparison parse: {other:?}"),
            },
            other => panic!("unexpected parse: {other:?}"),
        }
        let not = parse_expression_string("~x").unwrap();
        match not {
            Expr::Capturing(inner) => match *inner {
                Expr::Unary { op, .. } => assert_eq!(op, "~"),
                other => panic!("unexpected unary parse: {other:?}"),
            },
            other => panic!("unexpected parse: {other:?}"),
        }
        let array = parse_expression_string("new int[]{1, 2}").unwrap();
        match array {
            Expr::Capturing(inner) => match *inner {
                Expr::ArrayCreation {
                    type_name,
                    dims,
                    init,
                } => {
                    assert_eq!(type_name, "int");
                    assert_eq!(dims.len(), 1);
                    assert!(dims[0].is_none());
                    assert_eq!(init.unwrap().len(), 2);
                }
                other => panic!("unexpected array parse: {other:?}"),
            },
            other => panic!("unexpected parse: {other:?}"),
        }
        let sized = parse_expression_string("new String[3]").unwrap();
        match sized {
            Expr::Capturing(inner) => match *inner {
                Expr::ArrayCreation {
                    type_name,
                    dims,
                    init,
                } => {
                    assert_eq!(type_name, "String");
                    assert_eq!(dims.len(), 1);
                    assert!(dims[0].is_some());
                    assert!(init.is_none());
                }
                other => panic!("unexpected sized array parse: {other:?}"),
            },
            other => panic!("unexpected parse: {other:?}"),
        }
        let free = parse_expression_string("::foo").unwrap();
        match free {
            Expr::Capturing(inner) => match *inner {
                Expr::MethodReference { receiver, name } => {
                    assert!(receiver.is_none());
                    assert_eq!(name, "foo");
                }
                other => panic!("unexpected free reference parse: {other:?}"),
            },
            other => panic!("unexpected parse: {other:?}"),
        }
        let bound = parse_expression_string("this::foo").unwrap();
        match bound {
            Expr::Capturing(inner) => match *inner {
                Expr::MethodReference { receiver, name } => {
                    assert!(matches!(receiver.as_deref(), Some(Expr::This)));
                    assert_eq!(name, "foo");
                }
                other => panic!("unexpected bound reference parse: {other:?}"),
            },
            other => panic!("unexpected parse: {other:?}"),
        }
        let ctor = parse_expression_string("String::new").unwrap();
        match ctor {
            Expr::Capturing(inner) => match *inner {
                Expr::ConstructorReference { type_name } => assert_eq!(type_name, "String"),
                other => panic!("unexpected constructor reference parse: {other:?}"),
            },
            other => panic!("unexpected parse: {other:?}"),
        }
        assert!(parse_expression_string("foo(a == b)").is_err());
    }

    #[test]
    fn modify_expression_handles_comparisons_arrays_and_method_references() {
        let mut mixin = mixin_class("test/ExprMixin", "test/ExprTarget");
        mixin.add_method(0x0002, "modifyCmp", "(Z)Z", Some(code(&[0x1b, 0xac], 1, 2)));
        mixin
            .annotate_method(
                "modifyCmp",
                "(Z)Z",
                definition_local("a", 1),
            )
            .unwrap();
        mixin
            .annotate_method(
                "modifyCmp",
                "(Z)Z",
                definition_local("b", 2),
            )
            .unwrap();
        mixin
            .annotate_method("modifyCmp", "(Z)Z", expression("cmp", "a > b"))
            .unwrap();
        mixin
            .annotate_method(
                "modifyCmp",
                "(Z)Z",
                Annotation::new(MODIFY_EXPRESSION_VALUE)
                    .value("method", AnnotationValue::String("greater".into()))
                    .value("at", AnnotationValue::Annotation(at_expr("cmp"))),
            )
            .unwrap();
        mixin.add_method(0x0002, "modifyNot", "(I)I", Some(code(&[0x1b, 0xac], 1, 2)));
        mixin
            .annotate_method("modifyNot", "(I)I", definition_local("x", 1))
            .unwrap();
        mixin
            .annotate_method("modifyNot", "(I)I", expression("not", "~x"))
            .unwrap();
        mixin
            .annotate_method(
                "modifyNot",
                "(I)I",
                Annotation::new(MODIFY_EXPRESSION_VALUE)
                    .value("method", AnnotationValue::String("not".into()))
                    .value("at", AnnotationValue::Annotation(at_expr("not"))),
            )
            .unwrap();
        mixin.add_method(
            0x0002,
            "modifyMake",
            "([I)[I",
            Some(code(&[0x2b, 0xb0], 1, 2)),
        );
        mixin
            .annotate_method(
                "modifyMake",
                "([I)[I",
                expression("make", "new int[]{1, 2}"),
            )
            .unwrap();
        mixin
            .annotate_method(
                "modifyMake",
                "([I)[I",
                Annotation::new(MODIFY_EXPRESSION_VALUE)
                    .value("method", AnnotationValue::String("make".into()))
                    .value("at", AnnotationValue::Annotation(at_expr("make"))),
            )
            .unwrap();
        mixin.add_method(
            0x0002,
            "modifyEmpty",
            "([I)[I",
            Some(code(&[0x2b, 0xb0], 1, 2)),
        );
        mixin
            .annotate_method(
                "modifyEmpty",
                "([I)[I",
                expression("empty", "new int[3]"),
            )
            .unwrap();
        mixin
            .annotate_method(
                "modifyEmpty",
                "([I)[I",
                Annotation::new(MODIFY_EXPRESSION_VALUE)
                    .value("method", AnnotationValue::String("makeEmpty".into()))
                    .value("at", AnnotationValue::Annotation(at_expr("empty"))),
            )
            .unwrap();
        mixin.add_method(
            0x0002,
            "modifyLambda",
            "(Ljava/util/function/Supplier;)Ljava/util/function/Supplier;",
            Some(code(&[0x2b, 0xb0], 1, 2)),
        );
        mixin
            .annotate_method(
                "modifyLambda",
                "(Ljava/util/function/Supplier;)Ljava/util/function/Supplier;",
                definition_method(
                    "lambdaImpl",
                    "Ltest/ExprTarget;lambdaImpl()Ljava/lang/String;",
                ),
            )
            .unwrap();
        mixin
            .annotate_method(
                "modifyLambda",
                "(Ljava/util/function/Supplier;)Ljava/util/function/Supplier;",
                expression("lambda", "::lambdaImpl"),
            )
            .unwrap();
        mixin
            .annotate_method(
                "modifyLambda",
                "(Ljava/util/function/Supplier;)Ljava/util/function/Supplier;",
                Annotation::new(MODIFY_EXPRESSION_VALUE)
                    .value("method", AnnotationValue::String("lambda".into()))
                    .value("at", AnnotationValue::Annotation(at_expr("lambda"))),
            )
            .unwrap();
        let (transformed, report) = transform_one(build_expression_target(), mixin);
        assert!(report.skipped.is_empty(), "{:?}", report.skipped);
        let greater = decoded_method(&transformed, "greater");
        assert!(has_invoke_to(&transformed, &greater, "modifyCmp"));
        let not = decoded_method(&transformed, "not");
        assert!(has_invoke_to(&transformed, &not, "modifyNot"));
        assert!(not.insns.iter().any(|insn| matches!(insn, Insn::Op(0x82))));
        let make = decoded_method(&transformed, "make");
        assert!(has_invoke_to(&transformed, &make, "modifyMake"));
        let empty = decoded_method(&transformed, "makeEmpty");
        assert!(has_invoke_to(&transformed, &empty, "modifyEmpty"));
        assert!(empty.insns.iter().any(|insn| matches!(insn, Insn::Byte(0xbc, _))));
        let lambda = decoded_method(&transformed, "lambda");
        assert!(has_invoke_to(&transformed, &lambda, "modifyLambda"));
        assert!(lambda.insns.iter().any(|insn| matches!(insn, Insn::Invoke(0xba, _, _))));
    }


    fn build_wrap_target() -> ClassFile {
        let mut target = ClassFile::new("test/WrapTarget", "java/lang/Object", 0x0021).unwrap();
        let object_init = target
            .methodref("java/lang/Object", "<init>", "()V", false)
            .unwrap();
        target.add_method(
            0x0001,
            "<init>",
            "()V",
            Some(code(&[0x2a, 0xb7, u2(object_init)[0], u2(object_init)[1], 0xb1], 1, 1)),
        );
        target.add_method(
            0x0001,
            "greater",
            "(II)Z",
            Some(code(&[0x1b, 0x1c, 0xa4, 0x00, 0x05, 0x04, 0xac, 0x03, 0xac], 2, 3)),
        );
        target.add_method(
            0x0001,
            "arrayGet",
            "([II)I",
            Some(code(&[0x2b, 0x1c, 0x2e, 0xac], 2, 3)),
        );
        target.add_method(
            0x0001,
            "arraySet",
            "([III)V",
            Some(code(&[0x2b, 0x1c, 0x1d, 0x4f, 0xb1], 3, 4)),
        );
        let string_class = target.class("java/lang/String").unwrap();
        target.add_method(
            0x0001,
            "isString",
            "(Ljava/lang/Object;)Z",
            Some(code(&[0x2b, 0xc1, u2(string_class)[0], u2(string_class)[1], 0xac], 1, 2)),
        );
        target.add_method(
            0x0001,
            "cast",
            "(Ljava/lang/Object;)Ljava/lang/String;",
            Some(code(&[0x2b, 0xc0, u2(string_class)[0], u2(string_class)[1], 0xb0], 1, 2)),
        );
        target.add_method(
            0x0001,
            "add",
            "(II)I",
            Some(code(&[0x1b, 0x1c, 0x60, 0xac], 2, 3)),
        );
        let lambda_impl = target
            .methodref("test/WrapTarget", "lambdaImpl", "()Ljava/lang/String;", false)
            .unwrap();
        let impl_handle = target.method_handle(0x06, lambda_impl).unwrap();
        let sam_type = target.method_type("()Ljava/lang/Object;").unwrap();
        let inst_type = target.method_type("()Ljava/lang/String;").unwrap();
        let bsm_ref = target
            .methodref(
                "java/lang/invoke/LambdaMetafactory",
                "metafactory",
                "(Ljava/lang/invoke/MethodHandles$Lookup;Ljava/lang/String;Ljava/lang/invoke/MethodType;Ljava/lang/invoke/MethodType;Ljava/lang/invoke/MethodHandle;Ljava/lang/invoke/MethodType;)Ljava/lang/invoke/CallSite;",
                false,
            )
            .unwrap();
        let bsm_handle = target.method_handle(0x06, bsm_ref).unwrap();
        let bootstrap = target
            .add_bootstrap_method(bsm_handle, &[sam_type, impl_handle, inst_type])
            .unwrap();
        let indy = target
            .invoke_dynamic(bootstrap, "get", "()Ljava/util/function/Supplier;")
            .unwrap();
        target.add_method(
            0x0001,
            "lambda",
            "()Ljava/util/function/Supplier;",
            Some(code(&[0xba, u2(indy)[0], u2(indy)[1], 0, 0, 0xb0], 1, 1)),
        );
        let text = target.string("ok").unwrap();
        let mut lambda_code = ldc_bytes(text);
        lambda_code.push(0xb0);
        target.add_method(
            0x000a,
            "lambdaImpl",
            "()Ljava/lang/String;",
            Some(code(&lambda_code, 1, 0)),
        );
        target.add_method(0x0001, "helper", "()I", Some(code(&[0x10, 7, 0xac], 1, 1)));
        target.add_method(0x0001, "helperArg", "(I)I", Some(code(&[0x1b, 0xac], 1, 2)));
        let helper = target
            .methodref("test/WrapTarget", "helper", "()I", false)
            .unwrap();
        target.add_method(
            0x0001,
            "caller",
            "()I",
            Some(code(&[0x2a, 0xb6, u2(helper)[0], u2(helper)[1], 0xac], 1, 1)),
        );
        let helper_arg = target
            .methodref("test/WrapTarget", "helperArg", "(I)I", false)
            .unwrap();
        target.add_method(
            0x0001,
            "callerArg",
            "(I)I",
            Some(code(&[0x2a, 0x1b, 0xb6, u2(helper_arg)[0], u2(helper_arg)[1], 0xac], 2, 2)),
        );
        target
    }

    fn wrap_operation_annotation(method: &str, at: Annotation) -> Annotation {
        Annotation::new(WRAP_OPERATION)
            .value("method", AnnotationValue::String(method.into()))
            .value("at", AnnotationValue::Annotation(at))
    }

    fn find_wrap_clone<'a>(class: &'a ClassFile, handler: &str) -> &'a Method {
        class
            .methods
            .iter()
            .find(|method| method.name.contains(handler) && method.name.contains("$wrap$0"))
            .unwrap_or_else(|| panic!("missing wrap clone for {handler}"))
    }

    #[test]
    fn wrap_operation_expression_points_cover_comparisons_arrays_and_simple_ops() {
        let mut mixin = mixin_class("test/WrapMixin", "test/WrapTarget");
        let operation = format!("L{OPERATION};");
        let cmp_desc = format!("(II{operation})Z");
        let cmp_code = operation_call_zero_args(&mut mixin, 2, "Z");
        mixin.add_method(0x000a, "wrapCmp", &cmp_desc, Some(code(&cmp_code, 3, 3)));
        mixin
            .annotate_method("wrapCmp", &cmp_desc, definition_local("a", 1))
            .unwrap();
        mixin
            .annotate_method("wrapCmp", &cmp_desc, definition_local("b", 2))
            .unwrap();
        mixin
            .annotate_method("wrapCmp", &cmp_desc, expression("cmp", "a > b"))
            .unwrap();
        mixin
            .annotate_method(
                "wrapCmp",
                &cmp_desc,
                wrap_operation_annotation("greater", at_expr("cmp")),
            )
            .unwrap();
        let get_desc = format!("([II{operation})I");
        let get_code = operation_call_zero_args(&mut mixin, 2, "I");
        mixin.add_method(0x000a, "wrapGet", &get_desc, Some(code(&get_code, 3, 3)));
        mixin
            .annotate_method("wrapGet", &get_desc, definition_local_typed("arr", "[I", 1))
            .unwrap();
        mixin
            .annotate_method("wrapGet", &get_desc, definition_local("idx", 2))
            .unwrap();
        mixin
            .annotate_method("wrapGet", &get_desc, expression("get", "arr[idx]"))
            .unwrap();
        mixin
            .annotate_method(
                "wrapGet",
                &get_desc,
                wrap_operation_annotation("arrayGet", at_expr("get")),
            )
            .unwrap();
        let set_desc = format!("([III{operation})V");
        let set_code = operation_call_zero_args(&mut mixin, 3, "V");
        mixin.add_method(0x000a, "wrapSet", &set_desc, Some(code(&set_code, 4, 4)));
        mixin
            .annotate_method("wrapSet", &set_desc, definition_local_typed("arr", "[I", 1))
            .unwrap();
        mixin
            .annotate_method("wrapSet", &set_desc, definition_local("idx", 2))
            .unwrap();
        mixin
            .annotate_method("wrapSet", &set_desc, definition_local("value", 3))
            .unwrap();
        mixin
            .annotate_method("wrapSet", &set_desc, expression("set", "arr[idx] = value"))
            .unwrap();
        mixin
            .annotate_method(
                "wrapSet",
                &set_desc,
                wrap_operation_annotation("arraySet", at_expr("set")),
            )
            .unwrap();
        let inst_desc = format!("(Ljava/lang/Object;{operation})Z");
        let inst_code = operation_call_zero_args(&mut mixin, 1, "Z");
        mixin.add_method(0x000a, "wrapInstanceof", &inst_desc, Some(code(&inst_code, 2, 2)));
        mixin
            .annotate_method(
                "wrapInstanceof",
                &inst_desc,
                definition_type("String", "java/lang/String"),
            )
            .unwrap();
        mixin
            .annotate_method(
                "wrapInstanceof",
                &inst_desc,
                expression("inst", "? instanceof String"),
            )
            .unwrap();
        mixin
            .annotate_method(
                "wrapInstanceof",
                &inst_desc,
                wrap_operation_annotation("isString", at_expr("inst")),
            )
            .unwrap();
        let cast_desc = format!("(Ljava/lang/Object;{operation})Ljava/lang/String;");
        let cast_code = operation_call_zero_args(&mut mixin, 1, "Ljava/lang/String;");
        mixin.add_method(0x000a, "wrapCast", &cast_desc, Some(code(&cast_code, 2, 2)));
        mixin
            .annotate_method(
                "wrapCast",
                &cast_desc,
                definition_type("String", "java/lang/String"),
            )
            .unwrap();
        mixin
            .annotate_method("wrapCast", &cast_desc, expression("cast", "(String) ?"))
            .unwrap();
        mixin
            .annotate_method(
                "wrapCast",
                &cast_desc,
                wrap_operation_annotation("cast", at_expr("cast")),
            )
            .unwrap();
        let add_desc = format!("(II{operation})I");
        let add_code = operation_call_zero_args(&mut mixin, 2, "I");
        mixin.add_method(0x000a, "wrapAdd", &add_desc, Some(code(&add_code, 3, 3)));
        mixin
            .annotate_method("wrapAdd", &add_desc, definition_local("a", 1))
            .unwrap();
        mixin
            .annotate_method("wrapAdd", &add_desc, definition_local("b", 2))
            .unwrap();
        mixin
            .annotate_method("wrapAdd", &add_desc, expression("add", "a + b"))
            .unwrap();
        mixin
            .annotate_method(
                "wrapAdd",
                &add_desc,
                wrap_operation_annotation("add", at_expr("add")),
            )
            .unwrap();
        let lambda_desc = format!("({operation})Ljava/util/function/Supplier;");
        let lambda_code = operation_call_zero_args(&mut mixin, 0, "Ljava/util/function/Supplier;");
        mixin.add_method(0x000a, "wrapLambda", &lambda_desc, Some(code(&lambda_code, 2, 1)));
        mixin
            .annotate_method(
                "wrapLambda",
                &lambda_desc,
                definition_method(
                    "lambdaImpl",
                    "Ltest/WrapTarget;lambdaImpl()Ljava/lang/String;",
                ),
            )
            .unwrap();
        mixin
            .annotate_method(
                "wrapLambda",
                &lambda_desc,
                expression("lambda", "::lambdaImpl"),
            )
            .unwrap();
        mixin
            .annotate_method(
                "wrapLambda",
                &lambda_desc,
                wrap_operation_annotation("lambda", at_expr("lambda")),
            )
            .unwrap();
        let (transformed, report) = transform_mixins(
            "test/WrapTarget",
            build_wrap_target(),
            vec![("test/WrapMixin", mixin)],
            vec![config("test.mixins.json", vec!["test/WrapMixin"], 1000)],
        );
        assert!(report.skipped.is_empty(), "{:?}", report.skipped);
        for (method, handler, check) in [
            ("greater", "wrapCmp", "branch"),
            ("arrayGet", "wrapGet", "iaload"),
            ("arraySet", "wrapSet", "iastore"),
            ("isString", "wrapInstanceof", "instanceof"),
            ("cast", "wrapCast", "checkcast"),
            ("add", "wrapAdd", "iadd"),
            ("lambda", "wrapLambda", "invokedynamic"),
        ] {
            let decoded = decoded_method(&transformed, method);
            assert!(
                has_invoke_to(&transformed, &decoded, handler),
                "missing handler call for {method}"
            );
            let clone = find_wrap_clone(&transformed, handler);
            let clone_decoded = decode_code(clone.code.as_ref().unwrap()).unwrap();
            let ok = match check {
                "branch" => clone_decoded
                    .insns
                    .iter()
                    .any(|insn| matches!(insn, Insn::Branch(op, _) if (0x99..=0xa6).contains(op))),
                "iaload" => clone_decoded.insns.iter().any(|insn| matches!(insn, Insn::Op(0x2e))),
                "iastore" => clone_decoded.insns.iter().any(|insn| matches!(insn, Insn::Op(0x4f))),
                "instanceof" => clone_decoded.insns.iter().any(|insn| matches!(insn, Insn::Cp(0xc1, _))),
                "checkcast" => clone_decoded.insns.iter().any(|insn| matches!(insn, Insn::Cp(0xc0, _))),
                "iadd" => clone_decoded.insns.iter().any(|insn| matches!(insn, Insn::Op(0x60))),
                "invokedynamic" => clone_decoded
                    .insns
                    .iter()
                    .any(|insn| matches!(insn, Insn::Invoke(0xba, _, _))),
                other => panic!("unknown check {other}"),
            };
            assert!(ok, "missing {check} in clone for {handler}");
        }
    }

    #[test]
    fn wrap_operation_chaining_supports_non_static_handlers_and_trailing_args() {
        let operation = format!("L{OPERATION};");
        let mut mixin_a = mixin_class("test/WrapMixinA", "test/WrapTarget");
        let desc = format!("(Ltest/WrapTarget;{operation})I");
        let code_a = operation_call_zero_args(&mut mixin_a, 2, "I");
        mixin_a.add_method(0x0002, "wrapA", &desc, Some(code(&code_a, 3, 3)));
        mixin_a
            .annotate_method(
                "wrapA",
                &desc,
                wrap_operation_annotation(
                    "caller",
                    at("INVOKE").value(
                        "target",
                        AnnotationValue::String("Ltest/WrapTarget;helper()I".into()),
                    ),
                ),
            )
            .unwrap();
        let mut mixin_b = mixin_class("test/WrapMixinB", "test/WrapTarget");
        let code_b = operation_call_zero_args(&mut mixin_b, 2, "I");
        mixin_b.add_method(0x0002, "wrapB", &desc, Some(code(&code_b, 3, 3)));
        mixin_b
            .annotate_method(
                "wrapB",
                &desc,
                wrap_operation_annotation(
                    "caller",
                    at("INVOKE").value(
                        "target",
                        AnnotationValue::String("Ltest/WrapTarget;helper()I".into()),
                    ),
                ),
            )
            .unwrap();
        let (transformed, report) = transform_mixins(
            "test/WrapTarget",
            build_wrap_target(),
            vec![("test/WrapMixinA", mixin_a), ("test/WrapMixinB", mixin_b)],
            vec![
                config("a.mixins.json", vec!["test/WrapMixinA"], 1000),
                config("b.mixins.json", vec!["test/WrapMixinB"], 2000),
            ],
        );
        assert!(report.skipped.is_empty(), "{:?}", report.skipped);
        let caller = decoded_method(&transformed, "caller");
        assert!(has_invoke_to(&transformed, &caller, "WrapMixinB$wrapB$wrap$0"));
        let clone_b = find_wrap_clone(&transformed, "wrapB");
        let clone_b_decoded = decode_code(clone_b.code.as_ref().unwrap()).unwrap();
        assert!(has_invoke_to(
            &transformed,
            &clone_b_decoded,
            "WrapMixinA$wrapA$wrap$0"
        ));

        let mut mixin_c = mixin_class("test/WrapMixinC", "test/WrapTarget");
        let trailing_desc = format!("(Ltest/WrapTarget;I{operation}I)I");
        let code_c = operation_call_zero_args(&mut mixin_c, 3, "I");
        mixin_c.add_method(0x0002, "wrapC", &trailing_desc, Some(code(&code_c, 5, 5)));
        mixin_c
            .annotate_method(
                "wrapC",
                &trailing_desc,
                wrap_operation_annotation(
                    "callerArg",
                    at("INVOKE").value(
                        "target",
                        AnnotationValue::String("Ltest/WrapTarget;helperArg(I)I".into()),
                    ),
                ),
            )
            .unwrap();
        let mut mixin_d = mixin_class("test/WrapMixinD", "test/WrapTarget");
        let code_d = operation_call_zero_args(&mut mixin_d, 3, "I");
        mixin_d.add_method(0x0002, "wrapD", &trailing_desc, Some(code(&code_d, 5, 5)));
        mixin_d
            .annotate_method(
                "wrapD",
                &trailing_desc,
                wrap_operation_annotation(
                    "callerArg",
                    at("INVOKE").value(
                        "target",
                        AnnotationValue::String("Ltest/WrapTarget;helperArg(I)I".into()),
                    ),
                ),
            )
            .unwrap();
        let (transformed, report) = transform_mixins(
            "test/WrapTarget",
            build_wrap_target(),
            vec![("test/WrapMixinC", mixin_c), ("test/WrapMixinD", mixin_d)],
            vec![
                config("c.mixins.json", vec!["test/WrapMixinC"], 1000),
                config("d.mixins.json", vec!["test/WrapMixinD"], 2000),
            ],
        );
        assert!(report.skipped.is_empty(), "{:?}", report.skipped);
        let caller_arg = decoded_method(&transformed, "callerArg");
        assert!(has_invoke_to(&transformed, &caller_arg, "WrapMixinD$wrapD$wrap$0"));
        let clone_d = find_wrap_clone(&transformed, "wrapD");
        let clone_d_decoded = decode_code(clone_d.code.as_ref().unwrap()).unwrap();
        assert!(has_invoke_to(
            &transformed,
            &clone_d_decoded,
            "WrapMixinC$wrapC$wrap$0"
        ));
    }


    #[test]
    fn expression_slice_boundary_limits_injection() {
        let mut target = ClassFile::new("test/SliceTarget", "java/lang/Object", 0x0021).unwrap();
        let object_init = target
            .methodref("java/lang/Object", "<init>", "()V", false)
            .unwrap();
        target.add_method(
            0x0001,
            "<init>",
            "()V",
            Some(code(&[0x2a, 0xb7, u2(object_init)[0], u2(object_init)[1], 0xb1], 1, 1)),
        );
        target.add_method(0x000a, "helper", "(I)I", Some(code(&[0x1b, 0xac], 1, 1)));
        let helper = target
            .methodref("test/SliceTarget", "helper", "(I)I", false)
            .unwrap();
        target.add_method(
            0x000a,
            "run",
            "()I",
            Some(code(
                &[
                    0x04,
                    0xb8,
                    u2(helper)[0],
                    u2(helper)[1],
                    0x05,
                    0xb8,
                    u2(helper)[0],
                    u2(helper)[1],
                    0x60,
                    0xac,
                ],
                2,
                0,
            )),
        );
        let mut mixin = mixin_class("test/SliceMixin", "test/SliceTarget");
        let callback_desc =
            "(Lorg/spongepowered/asm/mixin/injection/callback/CallbackInfoReturnable;)V";
        mixin.add_method(0x000a, "onCall", callback_desc, Some(code(&[0xb1], 0, 1)));
        mixin
            .annotate_method("onCall", callback_desc, expression("marker", "2"))
            .unwrap();
        let slice = Annotation::new(SLICE)
            .value("from", AnnotationValue::Annotation(at_expr("marker")));
        let inject = Annotation::new(INJECT)
            .value("method", AnnotationValue::String("run".into()))
            .value(
                "at",
                AnnotationValue::Annotation(at("INVOKE").value(
                    "target",
                    AnnotationValue::String("Ltest/SliceTarget;helper(I)I".into()),
                )),
            )
            .value("slice", AnnotationValue::Array(vec![AnnotationValue::Annotation(slice)]));
        mixin.annotate_method("onCall", callback_desc, inject).unwrap();
        let (transformed, report) = transform_mixins(
            "test/SliceTarget",
            target,
            vec![("test/SliceMixin", mixin)],
            vec![config("slice.mixins.json", vec!["test/SliceMixin"], 1000)],
        );
        assert!(report.skipped.is_empty(), "{:?}", report.skipped);
        let run = decoded_method(&transformed, "run");
        let handler_positions: Vec<usize> = run
            .insns
            .iter()
            .enumerate()
            .filter_map(|(index, insn)| {
                if let Insn::Invoke(op, constant, _) = insn {
                    if *op != 0xba
                        && resolve_method_ref(&transformed, *constant)
                            .map(|(_, name, _)| name.contains("onCall"))
                            .unwrap_or(false)
                    {
                        return Some(index);
                    }
                }
                None
            })
            .collect();
        assert_eq!(handler_positions.len(), 1, "{:?}", run.insns);
        let marker = run
            .insns
            .iter()
            .position(|insn| matches!(insn, Insn::Op(0x05)))
            .unwrap();
        assert!(handler_positions[0] > marker, "{:?}", run.insns);
    }

    #[test]
    fn final_injector_marks_target_and_blocks_later_mixin() {
        let mut target = ClassFile::new("test/FinalTarget", "java/lang/Object", 0x0021).unwrap();
        let object_init = target
            .methodref("java/lang/Object", "<init>", "()V", false)
            .unwrap();
        target.add_method(
            0x0001,
            "<init>",
            "()V",
            Some(code(&[0x2a, 0xb7, u2(object_init)[0], u2(object_init)[1], 0xb1], 1, 1)),
        );
        target.add_method(0x0001, "work", "()I", Some(code(&[0x04, 0xac], 1, 1)));
        let callback_desc =
            "(Lorg/spongepowered/asm/mixin/injection/callback/CallbackInfoReturnable;)V";
        let mut mixin_a = mixin_class("test/FinalMixinA", "test/FinalTarget");
        mixin_a.add_method(0x0002, "onWork", callback_desc, Some(code(&[0xb1], 0, 2)));
        mixin_a
            .annotate_method("onWork", callback_desc, Annotation::new(FINAL))
            .unwrap();
        mixin_a
            .annotate_method(
                "onWork",
                callback_desc,
                Annotation::new(INJECT)
                    .value("method", AnnotationValue::String("work".into()))
                    .value("at", AnnotationValue::Annotation(at("HEAD"))),
            )
            .unwrap();
        let (mut transformed, report) = transform_mixins(
            "test/FinalTarget",
            target,
            vec![("test/FinalMixinA", mixin_a)],
            vec![config("final-a.mixins.json", vec!["test/FinalMixinA"], 1000)],
        );
        assert!(report.skipped.is_empty(), "{:?}", report.skipped);
        let work = transformed
            .methods
            .iter()
            .find(|method| method.name == "work")
            .unwrap();
        let annotations = transformed.parse_annotations(&work.attributes).unwrap();
        assert!(annotations.iter().any(|annotation| annotation.kind == FINAL));

        let mut mixin_b = mixin_class("test/FinalMixinB", "test/FinalTarget");
        mixin_b.add_method(0x0002, "onWork", callback_desc, Some(code(&[0xb1], 0, 2)));
        mixin_b
            .annotate_method(
                "onWork",
                callback_desc,
                Annotation::new(INJECT)
                    .value("method", AnnotationValue::String("work".into()))
                    .value("at", AnnotationValue::Annotation(at("HEAD"))),
            )
            .unwrap();
        let mut classes = BTreeMap::new();
        classes.insert("test/FinalTarget".into(), transformed.to_bytes().unwrap());
        classes.insert("test/FinalMixinB".into(), mixin_b.to_bytes().unwrap());
        let report = transform(
            &mut classes,
            &[config("final-b.mixins.json", vec!["test/FinalMixinB"], 1000)],
        );
        assert!(
            report
                .skipped
                .iter()
                .any(|message| message.contains("cannot inject into @Final method test/FinalTarget::work")),
            "{:?}",
            report.skipped
        );
    }

    #[test]
    fn final_wrap_method_marks_stub_final() {
        let mut target = ClassFile::new("test/FinalWrapTarget", "java/lang/Object", 0x0021).unwrap();
        let object_init = target
            .methodref("java/lang/Object", "<init>", "()V", false)
            .unwrap();
        target.add_method(
            0x0001,
            "<init>",
            "()V",
            Some(code(&[0x2a, 0xb7, u2(object_init)[0], u2(object_init)[1], 0xb1], 1, 1)),
        );
        target.add_method(0x0001, "work", "()I", Some(code(&[0x04, 0xac], 1, 1)));
        let operation = format!("L{OPERATION};");
        let handler_desc = format!("({operation})I");
        let mut mixin = mixin_class("test/FinalWrapMixin", "test/FinalWrapTarget");
        let handler_code = operation_call_zero_args(&mut mixin, 1, "I");
        mixin.add_method(
            0x0002,
            "wrapWork",
            &handler_desc,
            Some(code(&handler_code, 3, 2)),
        );
        mixin
            .annotate_method("wrapWork", &handler_desc, Annotation::new(FINAL))
            .unwrap();
        mixin
            .annotate_method(
                "wrapWork",
                &handler_desc,
                Annotation::new(WRAP_METHOD)
                    .value("method", AnnotationValue::String("work".into())),
            )
            .unwrap();
        let (mut transformed, report) = transform_mixins(
            "test/FinalWrapTarget",
            target,
            vec![("test/FinalWrapMixin", mixin)],
            vec![config("final-wrap.mixins.json", vec!["test/FinalWrapMixin"], 1000)],
        );
        assert!(report.skipped.is_empty(), "{:?}", report.skipped);
        let work = transformed
            .methods
            .iter()
            .find(|method| method.name == "work")
            .unwrap();
        let annotations = transformed.parse_annotations(&work.attributes).unwrap();
        assert!(annotations.iter().any(|annotation| annotation.kind == FINAL));
        assert!(transformed
            .methods
            .iter()
            .any(|method| method.name.contains("nclr$original$work")));

        let callback_desc =
            "(Lorg/spongepowered/asm/mixin/injection/callback/CallbackInfoReturnable;)V";
        let mut mixin_b = mixin_class("test/FinalWrapMixinB", "test/FinalWrapTarget");
        mixin_b.add_method(0x0002, "onWork", callback_desc, Some(code(&[0xb1], 0, 2)));
        mixin_b
            .annotate_method(
                "onWork",
                callback_desc,
                Annotation::new(INJECT)
                    .value("method", AnnotationValue::String("work".into()))
                    .value("at", AnnotationValue::Annotation(at("HEAD"))),
            )
            .unwrap();
        let mut classes = BTreeMap::new();
        classes.insert(
            "test/FinalWrapTarget".into(),
            transformed.to_bytes().unwrap(),
        );
        classes.insert("test/FinalWrapMixinB".into(), mixin_b.to_bytes().unwrap());
        let report = transform(
            &mut classes,
            &[config(
                "final-wrap-b.mixins.json",
                vec!["test/FinalWrapMixinB"],
                1000,
            )],
        );
        assert!(
            report
                .skipped
                .iter()
                .any(|message| message.contains("cannot inject into @Final method test/FinalWrapTarget::work")),
            "{:?}",
            report.skipped
        );
    }

    #[test]
    fn intrinsic_validation_and_displace() {
        let build_target = || {
            let mut target =
                ClassFile::new("test/IntrinsicTarget", "java/lang/Object", 0x0021).unwrap();
            let object_init = target
                .methodref("java/lang/Object", "<init>", "()V", false)
                .unwrap();
            target.add_method(
                0x0001,
                "<init>",
                "()V",
                Some(code(&[0x2a, 0xb7, u2(object_init)[0], u2(object_init)[1], 0xb1], 1, 1)),
            );
            target.add_method(0x0001, "foo", "()I", Some(code(&[0x04, 0xac], 1, 1)));
            target
        };
        let mut overwrite = mixin_class("test/IntrinsicOverwrite", "test/IntrinsicTarget");
        overwrite.add_method(0x0001, "foo", "()I", Some(code(&[0x05, 0xac], 1, 1)));
        overwrite
            .annotate_method("foo", "()I", Annotation::new(OVERWRITE))
            .unwrap();
        overwrite
            .annotate_method("foo", "()I", Annotation::new(INTRINSIC))
            .unwrap();
        let (_, report) = transform_mixins(
            "test/IntrinsicTarget",
            build_target(),
            vec![("test/IntrinsicOverwrite", overwrite)],
            vec![config(
                "intrinsic-overwrite.mixins.json",
                vec!["test/IntrinsicOverwrite"],
                1000,
            )],
        );
        assert!(
            report
                .skipped
                .iter()
                .any(|message| message.contains("@Intrinsic is not compatible with @Overwrite")),
            "{:?}",
            report.skipped
        );

        let mut static_mixin = mixin_class("test/IntrinsicStatic", "test/IntrinsicTarget");
        static_mixin.add_method(0x0009, "foo", "()I", Some(code(&[0x05, 0xac], 1, 0)));
        static_mixin
            .annotate_method("foo", "()I", Annotation::new(INTRINSIC))
            .unwrap();
        let (_, report) = transform_mixins(
            "test/IntrinsicTarget",
            build_target(),
            vec![("test/IntrinsicStatic", static_mixin)],
            vec![config(
                "intrinsic-static.mixins.json",
                vec!["test/IntrinsicStatic"],
                1000,
            )],
        );
        assert!(
            report
                .skipped
                .iter()
                .any(|message| message.contains("@Intrinsic method cannot be static")),
            "{:?}",
            report.skipped
        );

        let mut plain = mixin_class("test/IntrinsicPlain", "test/IntrinsicTarget");
        plain.add_method(0x0001, "foo", "()I", Some(code(&[0x05, 0xac], 1, 1)));
        plain
            .annotate_method("foo", "()I", Annotation::new(INTRINSIC))
            .unwrap();
        let (_, report) = transform_mixins(
            "test/IntrinsicTarget",
            build_target(),
            vec![("test/IntrinsicPlain", plain)],
            vec![config(
                "intrinsic-plain.mixins.json",
                vec!["test/IntrinsicPlain"],
                1000,
            )],
        );
        assert!(
            report
                .skipped
                .iter()
                .any(|message| message.contains("@Intrinsic method must be a prefixed interface method")),
            "{:?}",
            report.skipped
        );

        let mut iface = ClassFile::new("test/SoftIface", "java/lang/Object", 0x0601).unwrap();
        iface.add_method(0x0401, "foo", "()I", None);
        let build_soft = |name: &str, displace: bool| {
            let mut mixin = mixin_class(name, "test/IntrinsicTarget");
            let iface_ann = Annotation::new(INTERFACE)
                .value("iface", AnnotationValue::Class("Ltest/SoftIface;".into()))
                .value("prefix", AnnotationValue::String("soft$".into()));
            mixin
                .annotate_class(
                    Annotation::new(IMPLEMENTS)
                        .value("value", AnnotationValue::Array(vec![AnnotationValue::Annotation(iface_ann)])),
                )
                .unwrap();
            mixin.add_method(0x0001, "soft$foo", "()I", Some(code(&[0x10, 7, 0xac], 1, 1)));
            let intrinsic = if displace {
                Annotation::new(INTRINSIC)
                    .value("displace", AnnotationValue::Boolean(true))
            } else {
                Annotation::new(INTRINSIC)
            };
            mixin.annotate_method("soft$foo", "()I", intrinsic).unwrap();
            mixin
        };
        let mut classes = BTreeMap::new();
        classes.insert("test/IntrinsicTarget".into(), build_target().to_bytes().unwrap());
        classes.insert("test/SoftIface".into(), iface.to_bytes().unwrap());
        classes.insert(
            "test/IntrinsicSoft".into(),
            build_soft("test/IntrinsicSoft", true).to_bytes().unwrap(),
        );
        let report = transform(
            &mut classes,
            &[config(
                "intrinsic-soft.mixins.json",
                vec!["test/IntrinsicSoft"],
                1000,
            )],
        );
        assert!(report.skipped.is_empty(), "{:?}", report.skipped);
        let transformed = ClassFile::parse(classes.get("test/IntrinsicTarget").unwrap()).unwrap();
        let foo = transformed
            .methods
            .iter()
            .find(|method| method.name == "foo")
            .unwrap();
        let foo_decoded = decode_code(foo.code.as_ref().unwrap()).unwrap();
        assert!(foo_decoded.insns.iter().any(|insn| matches!(insn, Insn::Byte(0x10, 7))));
        assert!(transformed
            .methods
            .iter()
            .any(|method| method.name.contains("nclr$displaced$foo")));

        let mut classes = BTreeMap::new();
        classes.insert("test/IntrinsicTarget".into(), build_target().to_bytes().unwrap());
        classes.insert("test/SoftIface".into(), iface.to_bytes().unwrap());
        classes.insert(
            "test/IntrinsicSoftKeep".into(),
            build_soft("test/IntrinsicSoftKeep", false).to_bytes().unwrap(),
        );
        let report = transform(
            &mut classes,
            &[config(
                "intrinsic-soft-keep.mixins.json",
                vec!["test/IntrinsicSoftKeep"],
                1000,
            )],
        );
        assert!(report.skipped.is_empty(), "{:?}", report.skipped);
        let transformed = ClassFile::parse(classes.get("test/IntrinsicTarget").unwrap()).unwrap();
        let foo = transformed
            .methods
            .iter()
            .find(|method| method.name == "foo")
            .unwrap();
        let foo_decoded = decode_code(foo.code.as_ref().unwrap()).unwrap();
        assert!(foo_decoded.insns.iter().any(|insn| matches!(insn, Insn::Op(0x04))));
        assert!(!transformed
            .methods
            .iter()
            .any(|method| method.name.contains("nclr$displaced$foo")));
    }

    #[test]
    fn wrap_method_rejects_initializers() {
        let mut target = ClassFile::new("test/InitTarget", "java/lang/Object", 0x0021).unwrap();
        let object_init = target
            .methodref("java/lang/Object", "<init>", "()V", false)
            .unwrap();
        target.add_method(
            0x0001,
            "<init>",
            "()V",
            Some(code(&[0x2a, 0xb7, u2(object_init)[0], u2(object_init)[1], 0xb1], 1, 1)),
        );
        let operation = format!("L{OPERATION};");
        let handler_desc = format!("({operation})V");
        let mut mixin = mixin_class("test/InitMixin", "test/InitTarget");
        let handler_code = operation_call_zero_args(&mut mixin, 1, "V");
        mixin.add_method(
            0x0002,
            "wrapInit",
            &handler_desc,
            Some(code(&handler_code, 3, 2)),
        );
        mixin
            .annotate_method(
                "wrapInit",
                &handler_desc,
                Annotation::new(WRAP_METHOD)
                    .value("method", AnnotationValue::String("<init>".into())),
            )
            .unwrap();
        let (_, report) = transform_mixins(
            "test/InitTarget",
            target,
            vec![("test/InitMixin", mixin)],
            vec![config("init.mixins.json", vec!["test/InitMixin"], 1000)],
        );
        assert!(
            report
                .skipped
                .iter()
                .any(|message| message.contains("wrap method cannot target constructors or initializers (<init>/<clinit>)")),
            "{:?}",
            report.skipped
        );
    }

    #[test]
    fn surrogate_and_dynamic_annotations() {
        let mut target = ClassFile::new("test/SurrogateTarget", "java/lang/Object", 0x0021).unwrap();
        let object_init = target
            .methodref("java/lang/Object", "<init>", "()V", false)
            .unwrap();
        target.add_method(
            0x0001,
            "<init>",
            "()V",
            Some(code(&[0x2a, 0xb7, u2(object_init)[0], u2(object_init)[1], 0xb1], 1, 1)),
        );
        target.add_method(0x0001, "run", "()I", Some(code(&[0x10, 1, 0xac], 1, 1)));
        let mut mixin = mixin_class("test/SurrogateMixin", "test/SurrogateTarget");
        let callback_desc =
            "(Lorg/spongepowered/asm/mixin/injection/callback/CallbackInfoReturnable;)V";
        let primary_desc = format!("(I{callback_desc})V");
        mixin.add_method(0x000a, "onRun", &primary_desc, Some(code(&[0xb1], 0, 2)));
        mixin
            .annotate_method(
                "onRun",
                &primary_desc,
                Annotation::new(INJECT)
                    .value("method", AnnotationValue::String("run".into()))
                    .value("at", AnnotationValue::Annotation(at("HEAD"))),
            )
            .unwrap();
        mixin.add_method(0x000a, "onRun", callback_desc, Some(code(&[0xb1], 0, 1)));
        mixin
            .annotate_method("onRun", callback_desc, Annotation::new(SURROGATE))
            .unwrap();
        mixin
            .annotate_method("onRun", callback_desc, Annotation::new(DYNAMIC))
            .unwrap();
        let (transformed, report) = transform_mixins(
            "test/SurrogateTarget",
            target,
            vec![("test/SurrogateMixin", mixin)],
            vec![config("surrogate.mixins.json", vec!["test/SurrogateMixin"], 1000)],
        );
        assert!(report.skipped.is_empty(), "{:?}", report.skipped);
        let run = decoded_method(&transformed, "run");
        assert!(has_invoke_to(&transformed, &run, "onRun$surrogate"));
    }

    #[test]
    fn complex_and_object_comparisons() {
        let mut target = ClassFile::new("test/CmpTarget", "java/lang/Object", 0x0021).unwrap();
        let object_init = target
            .methodref("java/lang/Object", "<init>", "()V", false)
            .unwrap();
        target.add_method(
            0x0001,
            "<init>",
            "()V",
            Some(code(&[0x2a, 0xb7, u2(object_init)[0], u2(object_init)[1], 0xb1], 1, 1)),
        );
        target.add_method(
            0x0001,
            "longGreater",
            "(JJ)Z",
            Some(code(
                &[0x1f, 0x21, 0x94, 0x9e, 0x00, 0x05, 0x04, 0xac, 0x03, 0xac],
                4,
                5,
            )),
        );
        target.add_method(
            0x0001,
            "floatGreater",
            "(FF)Z",
            Some(code(
                &[0x23, 0x24, 0x95, 0x9e, 0x00, 0x05, 0x04, 0xac, 0x03, 0xac],
                2,
                3,
            )),
        );
        target.add_method(
            0x0001,
            "objectEq",
            "(Ljava/lang/String;Ljava/lang/String;)Z",
            Some(code(
                &[0x2b, 0x2c, 0xa6, 0x00, 0x05, 0x04, 0xac, 0x03, 0xac],
                2,
                3,
            )),
        );
        let mut mixin = mixin_class("test/CmpMixin", "test/CmpTarget");
        mixin.add_method(0x000a, "modifyLong", "(Z)Z", Some(code(&[0x1b, 0xac], 1, 1)));
        mixin
            .annotate_method(
                "modifyLong",
                "(Z)Z",
                definition_local_typed("a", "J", 1),
            )
            .unwrap();
        mixin
            .annotate_method(
                "modifyLong",
                "(Z)Z",
                definition_local_typed("b", "J", 3),
            )
            .unwrap();
        mixin
            .annotate_method("modifyLong", "(Z)Z", expression("cmp", "a > b"))
            .unwrap();
        mixin
            .annotate_method(
                "modifyLong",
                "(Z)Z",
                Annotation::new(MODIFY_EXPRESSION_VALUE)
                    .value("method", AnnotationValue::String("longGreater".into()))
                    .value("at", AnnotationValue::Annotation(at_expr("cmp"))),
            )
            .unwrap();
        mixin.add_method(0x000a, "modifyFloat", "(Z)Z", Some(code(&[0x1b, 0xac], 1, 1)));
        mixin
            .annotate_method(
                "modifyFloat",
                "(Z)Z",
                definition_local_typed("a", "F", 1),
            )
            .unwrap();
        mixin
            .annotate_method(
                "modifyFloat",
                "(Z)Z",
                definition_local_typed("b", "F", 2),
            )
            .unwrap();
        mixin
            .annotate_method("modifyFloat", "(Z)Z", expression("cmp", "a > b"))
            .unwrap();
        mixin
            .annotate_method(
                "modifyFloat",
                "(Z)Z",
                Annotation::new(MODIFY_EXPRESSION_VALUE)
                    .value("method", AnnotationValue::String("floatGreater".into()))
                    .value("at", AnnotationValue::Annotation(at_expr("cmp"))),
            )
            .unwrap();
        let operation = format!("L{OPERATION};");
        let wrap_desc = format!("(Ljava/lang/Object;Ljava/lang/Object;{operation})Z");
        let wrap_code = operation_call_zero_args(&mut mixin, 2, "Z");
        mixin.add_method(
            0x000a,
            "wrapObjectEq",
            &wrap_desc,
            Some(code(&wrap_code, 3, 3)),
        );
        mixin
            .annotate_method(
                "wrapObjectEq",
                &wrap_desc,
                definition_local_typed("a", "Ljava/lang/String;", 1),
            )
            .unwrap();
        mixin
            .annotate_method(
                "wrapObjectEq",
                &wrap_desc,
                definition_local_typed("b", "Ljava/lang/String;", 2),
            )
            .unwrap();
        mixin
            .annotate_method("wrapObjectEq", &wrap_desc, expression("cmp", "a == b"))
            .unwrap();
        mixin
            .annotate_method(
                "wrapObjectEq",
                &wrap_desc,
                wrap_operation_annotation("objectEq", at_expr("cmp")),
            )
            .unwrap();
        let (transformed, report) = transform_mixins(
            "test/CmpTarget",
            target,
            vec![("test/CmpMixin", mixin)],
            vec![config("cmp.mixins.json", vec!["test/CmpMixin"], 1000)],
        );
        assert!(report.skipped.is_empty(), "{:?}", report.skipped);
        let long_greater = decoded_method(&transformed, "longGreater");
        assert!(has_invoke_to(&transformed, &long_greater, "modifyLong"));
        assert!(long_greater.insns.iter().any(|insn| matches!(insn, Insn::Op(0x94))));
        let float_greater = decoded_method(&transformed, "floatGreater");
        assert!(has_invoke_to(&transformed, &float_greater, "modifyFloat"));
        assert!(float_greater.insns.iter().any(|insn| matches!(insn, Insn::Op(0x95))));
        let object_eq = decoded_method(&transformed, "objectEq");
        assert!(has_invoke_to(&transformed, &object_eq, "wrapObjectEq"));
        let clone = find_wrap_clone(&transformed, "wrapObjectEq");
        let clone_decoded = decode_code(clone.code.as_ref().unwrap()).unwrap();
        assert!(clone_decoded
            .insns
            .iter()
            .any(|insn| matches!(insn, Insn::Branch(0xa6, _))));
    }

    #[test]
    fn method_references_bound_and_constructor() {
        let mut target = ClassFile::new("test/RefTarget", "java/lang/Object", 0x0021).unwrap();
        let object_init = target
            .methodref("java/lang/Object", "<init>", "()V", false)
            .unwrap();
        target.add_method(
            0x0001,
            "<init>",
            "()V",
            Some(code(&[0x2a, 0xb7, u2(object_init)[0], u2(object_init)[1], 0xb1], 1, 1)),
        );
        let text = target.string("ok").unwrap();
        let mut impl_code = ldc_bytes(text);
        impl_code.push(0xb0);
        target.add_method(
            0x0001,
            "instanceImpl",
            "()Ljava/lang/String;",
            Some(code(&impl_code, 1, 1)),
        );
        let bsm_ref = target
            .methodref(
                "java/lang/invoke/LambdaMetafactory",
                "metafactory",
                "(Ljava/lang/invoke/MethodHandles$Lookup;Ljava/lang/String;Ljava/lang/invoke/MethodType;Ljava/lang/invoke/MethodType;Ljava/lang/invoke/MethodHandle;Ljava/lang/invoke/MethodType;)Ljava/lang/invoke/CallSite;",
                false,
            )
            .unwrap();
        let bsm_handle = target.method_handle(0x06, bsm_ref).unwrap();
        let sam_type = target.method_type("()Ljava/lang/Object;").unwrap();
        let inst_type = target.method_type("()Ljava/lang/String;").unwrap();
        let instance_impl = target
            .methodref("test/RefTarget", "instanceImpl", "()Ljava/lang/String;", false)
            .unwrap();
        let instance_handle = target.method_handle(0x05, instance_impl).unwrap();
        let instance_bsm = target
            .add_bootstrap_method(bsm_handle, &[sam_type, instance_handle, inst_type])
            .unwrap();
        let instance_indy = target
            .invoke_dynamic(
                instance_bsm,
                "get",
                "(Ltest/RefTarget;)Ljava/util/function/Supplier;",
            )
            .unwrap();
        target.add_method(
            0x0001,
            "instanceLambda",
            "()Ljava/util/function/Supplier;",
            Some(code(
                &[0x2a, 0xba, u2(instance_indy)[0], u2(instance_indy)[1], 0, 0, 0xb0],
                1,
                1,
            )),
        );
        let ctor_ref = target
            .methodref("test/RefTarget", "<init>", "()V", false)
            .unwrap();
        let ctor_handle = target.method_handle(0x08, ctor_ref).unwrap();
        let ctor_inst_type = target.method_type("()Ltest/RefTarget;").unwrap();
        let ctor_bsm = target
            .add_bootstrap_method(bsm_handle, &[sam_type, ctor_handle, ctor_inst_type])
            .unwrap();
        let ctor_indy = target
            .invoke_dynamic(ctor_bsm, "get", "()Ljava/util/function/Supplier;")
            .unwrap();
        target.add_method(
            0x0001,
            "constructorRef",
            "()Ljava/util/function/Supplier;",
            Some(code(
                &[0xba, u2(ctor_indy)[0], u2(ctor_indy)[1], 0, 0, 0xb0],
                1,
                1,
            )),
        );
        let mut mixin = mixin_class("test/RefMixin", "test/RefTarget");
        let supplier = "Ljava/util/function/Supplier;";
        let handler_desc = format!("({supplier}){supplier}");
        mixin.add_method(
            0x000a,
            "modifyInstance",
            &handler_desc,
            Some(code(&[0x2b, 0xb0], 1, 1)),
        );
        mixin
            .annotate_method(
                "modifyInstance",
                &handler_desc,
                expression("ref", "this::instanceImpl"),
            )
            .unwrap();
        mixin
            .annotate_method(
                "modifyInstance",
                &handler_desc,
                Annotation::new(MODIFY_EXPRESSION_VALUE)
                    .value("method", AnnotationValue::String("instanceLambda".into()))
                    .value("at", AnnotationValue::Annotation(at_expr("ref"))),
            )
            .unwrap();
        mixin.add_method(
            0x000a,
            "modifyCtor",
            &handler_desc,
            Some(code(&[0x2b, 0xb0], 1, 1)),
        );
        mixin
            .annotate_method(
                "modifyCtor",
                &handler_desc,
                expression("ctor", "RefTarget::new"),
            )
            .unwrap();
        mixin
            .annotate_method(
                "modifyCtor",
                &handler_desc,
                Annotation::new(MODIFY_EXPRESSION_VALUE)
                    .value("method", AnnotationValue::String("constructorRef".into()))
                    .value("at", AnnotationValue::Annotation(at_expr("ctor"))),
            )
            .unwrap();
        let (transformed, report) = transform_mixins(
            "test/RefTarget",
            target,
            vec![("test/RefMixin", mixin)],
            vec![config("ref.mixins.json", vec!["test/RefMixin"], 1000)],
        );
        assert!(report.skipped.is_empty(), "{:?}", report.skipped);
        let instance_lambda = decoded_method(&transformed, "instanceLambda");
        assert!(has_invoke_to(&transformed, &instance_lambda, "modifyInstance"));
        assert!(instance_lambda
            .insns
            .iter()
            .any(|insn| matches!(insn, Insn::Invoke(0xba, _, _))));
        let constructor_ref = decoded_method(&transformed, "constructorRef");
        assert!(has_invoke_to(&transformed, &constructor_ref, "modifyCtor"));
        assert!(constructor_ref
            .insns
            .iter()
            .any(|insn| matches!(insn, Insn::Invoke(0xba, _, _))));
    }

}
