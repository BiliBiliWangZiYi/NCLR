//! Bounded Mixin subset transformer for imported Fabric classes.
//!
//! This is deliberately not a full Mixin implementation. It applies a small,
//! verifiable subset at import time: `@Accessor`, `@Invoker`, `@Shadow`, and
//! simple `@Inject` / `@Redirect` handlers. Unsupported targets or annotations
//! are reported and skipped instead of guessing.

use serde_json::Value;
use std::collections::{BTreeMap, HashMap};

const MIXIN: &str = "org/spongepowered/asm/mixin/Mixin";
const SHADOW: &str = "org/spongepowered/asm/mixin/Shadow";
const ACCESSOR: &str = "org/spongepowered/asm/mixin/gen/Accessor";
const INVOKER: &str = "org/spongepowered/asm/mixin/gen/Invoker";
const INJECT: &str = "org/spongepowered/asm/mixin/injection/Inject";
const REDIRECT: &str = "org/spongepowered/asm/mixin/injection/Redirect";
const AT: &str = "org/spongepowered/asm/mixin/injection/At";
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
    Ok(DecodedCode {
        max_stack: code.max_stack,
        max_locals: code.max_locals,
        insns,
        handlers,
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

#[derive(Clone, Debug)]
pub struct MixinConfig {
    pub name: String,
    pub priority: i32,
    pub package: String,
    pub mixins: Vec<String>,
    pub client: Vec<String>,
    pub server: Vec<String>,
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
    Ok(MixinConfig {
        name: name.to_owned(),
        priority,
        package,
        mixins,
        client,
        server,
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
}

#[derive(Clone, Debug)]
struct MixinField {
    access: u16,
    name: String,
    descriptor: String,
    shadow: Option<String>,
}

#[derive(Clone, Debug)]
struct MixinMethod {
    access: u16,
    name: String,
    descriptor: String,
    code: Option<Code>,
    shadow: Option<String>,
    accessor: Option<String>,
    invoker: Option<String>,
    injects: Vec<InjectInfo>,
    redirects: Vec<RedirectInfo>,
}

#[derive(Clone, Debug)]
struct InjectInfo {
    methods: Vec<String>,
    ats: Vec<AtInfo>,
}

#[derive(Clone, Debug)]
struct RedirectInfo {
    methods: Vec<String>,
    ats: Vec<AtInfo>,
}

#[derive(Clone, Debug)]
struct AtInfo {
    value: String,
    target: Option<String>,
    ordinal: i32,
    shift: Option<String>,
    by: i32,
}

fn parse_at(annotation: &Annotation) -> AtInfo {
    AtInfo {
        value: annotation.string("value").unwrap_or("HEAD").to_owned(),
        target: annotation.string("target").map(str::to_owned),
        ordinal: annotation.int("ordinal").unwrap_or(-1),
        shift: annotation.enum_name("shift").map(str::to_owned),
        by: annotation.int("by").unwrap_or(0),
    }
}

fn unsupported_annotation(kind: &str) -> bool {
    kind.starts_with("com/llamalad7/mixinextras/")
        || matches!(
            kind,
            "org/spongepowered/asm/mixin/Overwrite"
                | "org/spongepowered/asm/mixin/injection/ModifyVariable"
                | "org/spongepowered/asm/mixin/injection/ModifyArg"
                | "org/spongepowered/asm/mixin/injection/ModifyArgs"
                | "org/spongepowered/asm/mixin/injection/ModifyConstant"
                | "org/spongepowered/asm/mixin/injection/ModifyReceiver"
                | "org/spongepowered/asm/mixin/injection/ModifyReturnValue"
                | "org/spongepowered/asm/mixin/injection/WrapOperation"
                | "org/spongepowered/asm/mixin/injection/WrapWithCondition"
                | "org/spongepowered/asm/mixin/injection/ModifyExpressionValue"
                | "org/spongepowered/asm/mixin/injection/Coerce"
                | "org/spongepowered/asm/mixin/injection/Surrogate"
                | "org/spongepowered/asm/mixin/injection/Local"
                | "org/spongepowered/asm/mixin/injection/Share"
                | "org/spongepowered/asm/mixin/injection/Definition"
                | "org/spongepowered/asm/mixin/injection/Expression"
                | "org/spongepowered/asm/mixin/injection/Group"
        )
}

fn parse_mixin_info(
    name: String,
    config: String,
    priority: i32,
    class: ClassFile,
) -> Result<MixinInfo, String> {
    let class_annotations = class.parse_annotations(&class.attributes)?;
    let mixin = class_annotations
        .iter()
        .find(|a| a.kind == MIXIN)
        .ok_or("missing @Mixin annotation")?;
    let mut targets = mixin.class_names("value");
    for target in mixin.strings("targets") {
        targets.push(target.replace('.', "/"));
    }
    targets.sort();
    targets.dedup();
    if targets.is_empty() {
        return Err("mixin has no target".into());
    }
    if targets.len() > 64 {
        return Err("mixin target limit".into());
    }
    let mut fields = Vec::new();
    for field in &class.fields {
        let annotations = class.parse_annotations(&field.attributes)?;
        let shadow = annotations
            .iter()
            .find(|a| a.kind == SHADOW)
            .map(|a| a.string("value").filter(|s| !s.is_empty()).unwrap_or(&field.name).to_owned());
        fields.push(MixinField {
            access: field.access,
            name: field.name.clone(),
            descriptor: field.descriptor.clone(),
            shadow,
        });
    }
    let mut methods = Vec::new();
    for method in &class.methods {
        let annotations = class.parse_annotations(&method.attributes)?;
        let shadow = annotations
            .iter()
            .find(|a| a.kind == SHADOW)
            .map(|a| a.string("value").filter(|s| !s.is_empty()).unwrap_or(&method.name).to_owned());
        let accessor = annotations
            .iter()
            .find(|a| a.kind == ACCESSOR)
            .map(|a| a.string("value").unwrap_or("").to_owned());
        let invoker = annotations
            .iter()
            .find(|a| a.kind == INVOKER)
            .map(|a| a.string("value").unwrap_or("").to_owned());
        for annotation in &annotations {
            if unsupported_annotation(&annotation.kind) {
                return Err(format!("unsupported mixin annotation {}", annotation.kind));
            }
        }
        let mut injects = Vec::new();
        for annotation in annotations.iter().filter(|a| a.kind == INJECT) {
            let methods = annotation.strings("method");
            if methods.is_empty() {
                return Err("inject without method".into());
            }
            let ats: Vec<AtInfo> = annotation
                .annotations("at")
                .into_iter()
                .filter(|a| a.kind == AT)
                .map(parse_at)
                .collect();
            let ats = if ats.is_empty() {
                vec![AtInfo {
                    value: "HEAD".into(),
                    target: None,
                    ordinal: -1,
                    shift: None,
                    by: 0,
                }]
            } else {
                ats
            };
            injects.push(InjectInfo {
                methods: methods.into_iter().map(str::to_owned).collect(),
                ats,
            });
        }
        let mut redirects = Vec::new();
        for annotation in annotations.iter().filter(|a| a.kind == REDIRECT) {
            let methods = annotation.strings("method");
            if methods.is_empty() {
                return Err("redirect without method".into());
            }
            let ats: Vec<AtInfo> = annotation
                .annotations("at")
                .into_iter()
                .filter(|a| a.kind == AT)
                .map(parse_at)
                .collect();
            if ats.is_empty() {
                return Err("redirect without at".into());
            }
            redirects.push(RedirectInfo {
                methods: methods.into_iter().map(str::to_owned).collect(),
                ats,
            });
        }
        methods.push(MixinMethod {
            access: method.access,
            name: method.name.clone(),
            descriptor: method.descriptor.clone(),
            code: method.code.clone(),
            shadow,
            accessor,
            invoker,
            injects,
            redirects,
        });
    }
    let _ = config;
    Ok(MixinInfo {
        name,
        priority,
        targets,
        class,
        fields,
        methods,
    })
}

pub fn transform(
    classes: &mut BTreeMap<String, Vec<u8>>,
    configs: &[MixinConfig],
) -> TransformReport {
    let mut report = TransformReport::default();
    let mut infos = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for config in configs {
        for name in config.mixins.iter().chain(config.client.iter()) {
            if !seen.insert(name.clone()) {
                continue;
            }
            let Some(bytes) = classes.get(name) else {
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
            match parse_mixin_info(name.clone(), config.name.clone(), config.priority, class) {
                Ok(info) => infos.push(info),
                Err(error) => report
                    .skipped
                    .push(format!("{}: cannot read mixin {}: {error}", config.name, name)),
            }
        }
    }
    infos.sort_by(|a, b| b.priority.cmp(&a.priority));
    for info in infos {
        for target in &info.targets {
            let Some(original) = classes.get(target).cloned() else {
                report.skipped.push(format!(
                    "{}: target {} is not in the class pool",
                    info.name, target
                ));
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
            if class.access & 0x0200 != 0 {
                report
                    .skipped
                    .push(format!("{}: target {} is an interface", info.name, target));
                continue;
            }
            match apply_mixin(&mut class, &info) {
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


struct ConstantMapper<'a> {
    source: &'a ClassFile,
    target: &'a mut ClassFile,
    mixin_name: &'a str,
    target_name: &'a str,
    field_map: &'a HashMap<(String, String), (String, String)>,
    method_map: &'a HashMap<(String, String), (String, String)>,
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
    ) -> Self {
        Self {
            source,
            target,
            mixin_name,
            target_name,
            field_map,
            method_map,
            mapped: vec![None; source.constants.len()],
        }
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
                self.target.name_and_type(&name, &descriptor)?
            }
            CpEntry::MethodHandle(kind, reference) => {
                let reference = self.map_index(reference)?;
                self.target.method_handle(kind, reference)?
            }
            CpEntry::MethodType(descriptor) => {
                let descriptor = self.source.utf8(descriptor as usize)?;
                self.target.method_type(&descriptor)?
            }
            CpEntry::Dynamic(_, _) | CpEntry::InvokeDynamic(_, _) => {
                return Err("invokedynamic in mixin method is not supported".into());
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
    let mut mapper = ConstantMapper::new(
        source,
        target,
        mixin_name,
        target_name,
        field_map,
        method_map,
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
                if *op == 0xba {
                    return Err("invokedynamic in mixin method is not supported".into());
                }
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
) -> Result<Method, String> {
    let target_name = target.this_name()?;
    let field_name = if accessor.is_empty() {
        derive_member_name(&method.name, &["get", "set", "is"])
    } else {
        accessor.to_owned()
    };
    let desc = parse_method_desc(&method.descriptor)?;
    let (field_desc, setter) = if desc.args.is_empty() && desc.ret != "V" {
        (desc.ret.clone(), false)
    } else if desc.args.len() == 1 && desc.ret == "V" {
        (desc.args[0].clone(), true)
    } else {
        return Err(format!("invalid accessor descriptor {}", method.descriptor));
    };
    let field = target
        .fields
        .iter()
        .find(|f| f.name == field_name && f.descriptor == field_desc)
        .ok_or_else(|| format!("accessor field {field_name} {field_desc} not found"))?;
    let field_name = field.name.clone();
    let field_desc = field.descriptor.clone();
    let field_static = field.access & 0x0008 != 0;
    let method_static = method.access & 0x0008 != 0;
    if !field_static && method_static {
        return Err("static accessor for instance field".into());
    }
    let fieldref = target.fieldref(&target_name, &field_name, &field_desc)?;
    let mut insns = Vec::new();
    if setter {
        if field_static {
            let slot = if method_static { 0 } else { 1 };
            insns.push(Insn::Local(load_op(&field_desc), slot));
            insns.push(Insn::Cp(0xb3, fieldref));
        } else {
            insns.push(Insn::Local(0x19, 0));
            let slot = if method_static { 0 } else { 1 };
            insns.push(Insn::Local(load_op(&field_desc), slot));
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
        insns.push(Insn::Op(return_op(&field_desc)));
    }
    let max_locals = desc.args.iter().map(|ty| type_width(ty) as u16).sum::<u16>()
        + u16::from(!method_static);
    let code = encode_code(&DecodedCode {
        max_stack: 8,
        max_locals,
        insns,
        handlers: Vec::new(),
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
) -> Result<Method, String> {
    let target_name = target.this_name()?;
    let method_name = if invoker.is_empty() {
        derive_member_name(&method.name, &["call"])
    } else {
        invoker.to_owned()
    };
    let target_method = target
        .methods
        .iter()
        .find(|m| m.name == method_name && m.descriptor == method.descriptor)
        .ok_or_else(|| format!("invoker method {method_name} {} not found", method.descriptor))?;
    let target_method_name = target_method.name.clone();
    let target_method_desc = target_method.descriptor.clone();
    let target_static = target_method.access & 0x0008 != 0;
    let target_private = target_method.access & 0x0002 != 0;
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
        &target_name,
        &target_method_name,
        &target_method_desc,
        false,
    )?;
    let opcode = if target_static {
        0xb8
    } else if target_private {
        0xb7
    } else {
        0xb6
    };
    insns.push(Insn::Invoke(opcode, reference, 0));
    insns.push(Insn::Op(return_op(&desc.ret)));
    let max_locals = desc.args.iter().map(|ty| type_width(ty) as u16).sum::<u16>()
        + u16::from(!method_static);
    let code = encode_code(&DecodedCode {
        max_stack: 8,
        max_locals,
        insns,
        handlers: Vec::new(),
    })?;
    Ok(Method {
        access: method.access & !(0x0400 | 0x0100),
        name: method.name.clone(),
        descriptor: method.descriptor.clone(),
        attributes: Vec::new(),
        code: Some(code),
    })
}

fn apply_mixin(target: &mut ClassFile, mixin: &MixinInfo) -> Result<(), String> {
    let target_name = target.this_name()?;
    let simple = mixin
        .name
        .rsplit('/')
        .next()
        .unwrap_or("mixin")
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '$' { c } else { '_' })
        .collect::<String>();
    let mut field_map = HashMap::new();
    let mut method_map = HashMap::new();
    for field in &mixin.fields {
        if let Some(shadow_name) = &field.shadow {
            let target_field = target
                .fields
                .iter()
                .find(|f| f.name == *shadow_name && f.descriptor == field.descriptor)
                .ok_or_else(|| {
                    format!("shadow field {} {} not found", shadow_name, field.descriptor)
                })?;
            field_map.insert(
                (field.name.clone(), field.descriptor.clone()),
                (target_field.name.clone(), target_field.descriptor.clone()),
            );
        } else {
            let base = format!("nclr$mixin${simple}${}", field.name);
            let new_name = unique_field_name(target, &base);
            target.fields.push(Field {
                access: field.access,
                name: new_name.clone(),
                descriptor: field.descriptor.clone(),
                attributes: Vec::new(),
            });
            field_map.insert(
                (field.name.clone(), field.descriptor.clone()),
                (new_name, field.descriptor.clone()),
            );
        }
    }
    let mut regular_methods = Vec::new();
    let mut accessors = Vec::new();
    let mut invokers = Vec::new();
    for method in &mixin.methods {
        if method.name == "<init>" || method.name == "<clinit>" {
            continue;
        }
        if let Some(shadow_name) = &method.shadow {
            let target_method = target
                .methods
                .iter()
                .find(|m| m.name == *shadow_name && m.descriptor == method.descriptor)
                .ok_or_else(|| {
                    format!("shadow method {} {} not found", shadow_name, method.descriptor)
                })?;
            method_map.insert(
                (method.name.clone(), method.descriptor.clone()),
                (target_method.name.clone(), target_method.descriptor.clone()),
            );
        } else if let Some(accessor) = &method.accessor {
            method_map.insert(
                (method.name.clone(), method.descriptor.clone()),
                (method.name.clone(), method.descriptor.clone()),
            );
            accessors.push((method, accessor.clone()));
        } else if let Some(invoker) = &method.invoker {
            method_map.insert(
                (method.name.clone(), method.descriptor.clone()),
                (method.name.clone(), method.descriptor.clone()),
            );
            invokers.push((method, invoker.clone()));
        } else {
            if method.code.is_none() {
                return Err(format!("mixin method {} has no code", method.name));
            }
            let base = format!("nclr$mixin${simple}${}", method.name);
            let new_name = unique_method_name(target, &base);
            method_map.insert(
                (method.name.clone(), method.descriptor.clone()),
                (new_name.clone(), method.descriptor.clone()),
            );
            regular_methods.push((method, new_name));
        }
    }
    for (method, new_name) in regular_methods {
        let code = method.code.as_ref().ok_or("missing method code")?;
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
            access: method.access & !(0x0400 | 0x0100),
            name: new_name,
            descriptor: method.descriptor.clone(),
            attributes: Vec::new(),
            code: Some(remapped),
        });
    }
    for (method, accessor) in accessors {
        if find_method_index(target, &method.name, &method.descriptor).is_some() {
            return Err(format!("accessor {} already exists", method.name));
        }
        let generated = generate_accessor(target, method, &accessor)?;
        target.methods.push(generated);
    }
    for (method, invoker) in invokers {
        if find_method_index(target, &method.name, &method.descriptor).is_some() {
            return Err(format!("invoker {} already exists", method.name));
        }
        let generated = generate_invoker(target, method, &invoker)?;
        target.methods.push(generated);
    }
    for method in &mixin.methods {
        if method.injects.is_empty() && method.redirects.is_empty() {
            continue;
        }
        if method.shadow.is_some() || method.accessor.is_some() || method.invoker.is_some() {
            return Err(format!("injector method {} cannot be a shadow/accessor/invoker", method.name));
        }
        let (handler_name, handler_desc) = method_map
            .get(&(method.name.clone(), method.descriptor.clone()))
            .cloned()
            .ok_or("missing injector handler mapping")?;
        for inject in &method.injects {
            apply_inject(target, mixin, method, &handler_name, &handler_desc, inject)?;
        }
        for redirect in &method.redirects {
            apply_redirect(target, mixin, method, &handler_name, &handler_desc, redirect)?;
        }
    }
    Ok(())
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

fn selector_matches(selector: &str, method: &Method) -> bool {
    let selector = selector.trim();
    let selector = if let Some(rest) = selector.strip_prefix('L') {
        rest.split_once(';').map(|(_, rest)| rest).unwrap_or(selector)
    } else {
        selector
    };
    if let Some((name, desc)) = selector.split_once('(') {
        method.name == name && method.descriptor == format!("({desc}")
    } else {
        method.name == selector
    }
}

fn find_target_methods(
    target: &ClassFile,
    selector: &str,
    handler_name: &str,
    handler_desc: &str,
) -> Vec<usize> {
    target
        .methods
        .iter()
        .enumerate()
        .filter(|(_, method)| {
            !(method.name == handler_name && method.descriptor == handler_desc)
                && selector_matches(selector, method)
        })
        .map(|(index, _)| index)
        .collect()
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

fn parse_target_descriptor(target: &str) -> Result<(String, String, String), String> {
    let target = target.trim();
    let (owner, rest) = if let Some(rest) = target.strip_prefix('L') {
        rest.split_once(';').ok_or("invalid mixin target descriptor")?
    } else if let Some((owner, rest)) = target.split_once('.') {
        (owner, rest)
    } else {
        return Err("invalid mixin target descriptor".into());
    };
    let owner = owner.replace('.', "/");
    let (name, desc) = rest.split_once('(').ok_or("invalid mixin target descriptor")?;
    Ok((owner, name.to_owned(), format!("({desc}")))
}

fn find_invoke_positions(
    class: &ClassFile,
    decoded: &DecodedCode,
    at: &AtInfo,
) -> Result<Vec<usize>, String> {
    let target = at.target.as_deref().ok_or("INVOKE point requires target")?;
    let (owner, name, desc) = parse_target_descriptor(target)?;
    let mut positions = Vec::new();
    for (index, insn) in decoded.insns.iter().enumerate() {
        if let Insn::Invoke(op, constant, _) = insn {
            if !matches!(op, 0xb6 | 0xb7 | 0xb8 | 0xb9) {
                continue;
            }
            let (actual_owner, actual_name, actual_desc) =
                resolve_method_ref(class, *constant)?;
            if actual_owner == owner && actual_name == name && actual_desc == desc {
                positions.push(index);
            }
        }
    }
    if at.ordinal >= 0 {
        let ordinal = at.ordinal as usize;
        if ordinal >= positions.len() {
            return Err(format!("INVOKE ordinal {ordinal} not found"));
        }
        positions = vec![positions[ordinal]];
    }
    if positions.is_empty() {
        return Err("INVOKE target not found".into());
    }
    Ok(positions)
}

fn handler_matches_inject(
    handler_desc: &str,
    target_desc: &str,
    target_static: bool,
    handler_static: bool,
) -> Result<bool, String> {
    if target_static && !handler_static {
        return Err("instance inject handler for static target".into());
    }
    let handler = parse_method_desc(handler_desc)?;
    let target = parse_method_desc(target_desc)?;
    if handler.ret != "V" {
        return Err("inject handler must return void".into());
    }
    let callback = if target.ret == "V" {
        CALLBACK_INFO
    } else {
        CALLBACK_RETURNABLE
    };
    let callback_desc = format!("L{callback};");
    if handler.args.last().map(String::as_str) != Some(callback_desc.as_str()) {
        return Err("inject handler missing CallbackInfo".into());
    }
    let captured = &handler.args[..handler.args.len() - 1];
    if captured.is_empty() {
        return Ok(false);
    }
    if captured == target.args.as_slice() {
        return Ok(true);
    }
    Err("inject handler arguments do not match target".into())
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

fn build_inject_fragment(
    target: &mut ClassFile,
    target_name: &str,
    target_method_name: &str,
    target_desc: &str,
    target_static: bool,
    handler_name: &str,
    handler_desc: &str,
    handler_static: bool,
    capture_args: bool,
    return_value_local: Option<u16>,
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
    let callback_ctor = target.methodref(
        callback,
        "<init>",
        "(Ljava/lang/String;Z)V",
        false,
    )?;
    asm.emit(Insn::Cp(0xbb, callback_class));
    asm.emit(Insn::Op(0x59));
    let name_index = target.string(target_method_name)?;
    asm.emit(Insn::Ldc(name_index));
    asm.emit(Insn::Op(0x04));
    asm.emit(Insn::Invoke(0xb7, callback_ctor, 0));
    if target_sig.ret != "V" {
        asm.emit(Insn::Op(0x59));
        if let Some(slot) = return_value_local {
            emit_boxed_local(target, &mut asm, &target_sig.ret, slot)?;
        } else {
            emit_boxed_default(target, &mut asm, &target_sig.ret)?;
        }
        let set_return = target.methodref(
            callback,
            "setReturnValue",
            "(Ljava/lang/Object;)V",
            false,
        )?;
        asm.emit(Insn::Invoke(0xb6, set_return, 0));
    }
    asm.emit(Insn::Local(0x3a, ci_slot));
    if !handler_static {
        asm.emit(Insn::Local(0x19, 0));
    }
    if capture_args {
        let mut slot = if target_static { 0u16 } else { 1u16 };
        for arg in &target_sig.args {
            asm.emit(Insn::Local(load_op(arg), slot));
            slot += type_width(arg) as u16;
        }
    }
    asm.emit(Insn::Local(0x19, ci_slot));
    let handler_ref = target.methodref(target_name, handler_name, handler_desc, false)?;
    asm.emit(Insn::Invoke(
        if handler_static { 0xb8 } else { 0xb6 },
        handler_ref,
        0,
    ));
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
    _mixin: &MixinInfo,
    method: &MixinMethod,
    handler_name: &str,
    handler_desc: &str,
    inject: &InjectInfo,
) -> Result<(), String> {
    let handler_static = method.access & 0x0008 != 0;
    let target_name = target.this_name()?;
    for selector in &inject.methods {
        let indices = find_target_methods(target, selector, handler_name, handler_desc);
        if indices.is_empty() {
            return Err(format!("no target method for selector {selector}"));
        }
        for index in indices {
            let target_desc = target.methods[index].descriptor.clone();
            let target_static = target.methods[index].access & 0x0008 != 0;
            let target_method_name = target.methods[index].name.clone();
            let capture_args =
                handler_matches_inject(handler_desc, &target_desc, target_static, handler_static)?;
            let target_sig = parse_method_desc(&target_desc)?;
            for at in &inject.ats {
                if at.by != 0 {
                    return Err("inject by is not supported".into());
                }
                if let Some(shift) = &at.shift {
                    if shift != "BEFORE" {
                        return Err(format!("unsupported inject shift {shift}"));
                    }
                }
                let point = at.value.to_ascii_uppercase();
                let code = target.methods[index]
                    .code
                    .clone()
                    .ok_or("target method has no code")?;
                let mut decoded = decode_code(&code)?;
                let positions = match point.as_str() {
                    "HEAD" => vec![0],
                    "RETURN" => return_positions(&decoded),
                    "TAIL" => return_positions(&decoded).last().copied().into_iter().collect(),
                    "INVOKE" => find_invoke_positions(target, &decoded, at)?,
                    other => return Err(format!("unsupported inject point {other}")),
                };
                if positions.is_empty() {
                    return Err("inject point not found".into());
                }
                let is_return = point == "RETURN" || point == "TAIL";
                let mut next_local = decoded.max_locals;
                for pos in positions.into_iter().rev() {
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
                        capture_args,
                        return_value_local,
                        &mut local,
                    )?;
                    next_local = next_local.max(local);
                    splice(&mut decoded.insns, &mut decoded.handlers, pos, fragment);
                }
                decoded.max_locals = next_local;
                decoded.max_stack = decoded.max_stack.max(16);
                let encoded = encode_code(&decoded)?;
                target.methods[index].code = Some(encoded);
            }
        }
    }
    Ok(())
}

fn apply_redirect(
    target: &mut ClassFile,
    _mixin: &MixinInfo,
    method: &MixinMethod,
    handler_name: &str,
    handler_desc: &str,
    redirect: &RedirectInfo,
) -> Result<(), String> {
    let handler_static = method.access & 0x0008 != 0;
    let handler_private = method.access & 0x0002 != 0;
    let target_name = target.this_name()?;
    for selector in &redirect.methods {
        let indices = find_target_methods(target, selector, handler_name, handler_desc);
        if indices.is_empty() {
            return Err(format!("no target method for selector {selector}"));
        }
        for index in indices {
            let target_static = target.methods[index].access & 0x0008 != 0;
            if handler_static != target_static {
                return Err("redirect handler staticness must match target method".into());
            }
            for at in &redirect.ats {
                if at.value.to_ascii_uppercase() != "INVOKE" {
                    return Err("redirect only supports INVOKE".into());
                }
                if at.by != 0 {
                    return Err("redirect by is not supported".into());
                }
                if let Some(shift) = &at.shift {
                    if shift != "BEFORE" {
                        return Err(format!("unsupported redirect shift {shift}"));
                    }
                }
                let code = target.methods[index]
                    .code
                    .clone()
                    .ok_or("target method has no code")?;
                let mut decoded = decode_code(&code)?;
                let positions = find_invoke_positions(target, &decoded, at)?;
                let mut next_local = decoded.max_locals;
                for pos in positions.into_iter().rev() {
                    let (callee_static, callee_owner, callee_desc) = match &decoded.insns[pos] {
                        Insn::Invoke(op, constant, _) => {
                            let (owner, _, desc) = resolve_method_ref(target, *constant)?;
                            (*op == 0xb8, owner, desc)
                        }
                        _ => return Err("redirect position is not an invoke".into()),
                    };
                    let handler = parse_method_desc(handler_desc)?;
                    let callee = parse_method_desc(&callee_desc)?;
                    let mut expected = Vec::new();
                    if !callee_static {
                        expected.push(format!("L{callee_owner};"));
                    }
                    expected.extend(callee.args.iter().cloned());
                    if handler.args != expected || handler.ret != callee.ret {
                        return Err("redirect handler signature mismatch".into());
                    }
                    let handler_ref =
                        target.methodref(&target_name, handler_name, handler_desc, false)?;
                    if target_static {
                        let fragment = vec![Insn::Invoke(0xb8, handler_ref, 0)];
                        replace(&mut decoded.insns, &mut decoded.handlers, pos, fragment);
                    } else {
                        let mut asm = Asm::new();
                        let mut slots = Vec::new();
                        let mut local = next_local;
                        for ty in &expected {
                            slots.push((ty.clone(), local));
                            local += type_width(ty) as u16;
                        }
                        next_local = next_local.max(local);
                        for (ty, slot) in slots.iter().rev() {
                            asm.emit(Insn::Local(store_op(ty), *slot));
                        }
                        asm.emit(Insn::Local(0x19, 0));
                        for (ty, slot) in &slots {
                            asm.emit(Insn::Local(load_op(ty), *slot));
                        }
                        asm.emit(Insn::Invoke(
                            if handler_private { 0xb7 } else { 0xb6 },
                            handler_ref,
                            0,
                        ));
                        let fragment = asm.finish()?;
                        replace(&mut decoded.insns, &mut decoded.handlers, pos, fragment);
                    }
                }
                decoded.max_locals = next_local;
                decoded.max_stack = decoded.max_stack.max(16);
                let encoded = encode_code(&decoded)?;
                target.methods[index].code = Some(encoded);
            }
        }
    }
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
}
