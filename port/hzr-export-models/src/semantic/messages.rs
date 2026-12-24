//! Derive a bounded list schema from the registered factory's stream codec.
//! An outgoing action additionally needs the same record getter at a screen
//! callback, the payload constructor, encoder, decoder and C2S registration.
use super::*;
mod forms;
pub use forms::{EditForm, FormPart, FormValue};
const UUID: &str = "Ljava/util/UUID;";
const TYPE: &str = "net/minecraft/class_8710$class_9154";
fn load(op: Op, n: i32) -> bool {
    op.code == 0x19 && op.arg == n
}
fn buffer(s: &str) -> bool {
    matches!(
        s,
        "net/minecraft/class_2540"
            | "net/minecraft/class_9129"
            | "net/minecraft/network/FriendlyByteBuf"
            | "net/minecraft/network/RegistryFriendlyByteBuf"
    )
}
fn no_branch(ops: &[Op]) -> bool {
    !ops.iter()
        .any(|o| matches!(o.code,0x99..=0xab|0xbf|0xc6..=0xc9))
}
fn direct_codec(c: &ClassFile, m: &Member) -> Option<Field> {
    if !CODEC
        .iter()
        .any(|ty| m.descriptor.strip_prefix("()") == Some(*ty))
    {
        return None;
    }
    let ops = ops(m)?;
    let [src, ret] = ops.as_slice() else {
        return None;
    };
    if src.code != 0xb2 || ret.code != 0xb0 {
        return None;
    }
    field(c, *src)
}

pub(super) fn factory(
    c: &ClassFile,
    m: &Member,
    body: &[Op],
    classes: &Index,
) -> Option<(Field, String, Field)> {
    if !m.descriptor.starts_with("(ILnet/minecraft/class_1661;") || !no_branch(body) {
        return None;
    }
    // Some factories pass the window ID and decoded record directly. Their
    // menu type is resolved by the menu constructor (including delegation).
    if let [new, dup, window, .., init, ret] = body {
        if new.code == 0xbb
            && dup.code == 0x59
            && window.code == 0x15
            && window.arg == 1
            && ret.code == 0xb0
            && init.code == 0xb7
        {
            let class = cf::class_name(&c.constants, new.arg as usize);
            let ctor = method(c, *init)?;
            if ctor.0 != class
                || ctor.1 != "<init>"
                || !extends(classes, &class, MENU)
                || !m.descriptor.ends_with(&format!(")L{class};"))
            {
                return None;
            }
            let mut codecs = c.methods.iter().filter_map(|m| direct_codec(c, m));
            let codec = codecs.next()?;
            if codecs.next().is_some() {
                return None;
            }
            let key = forms::constructor_key(classes, ctor)?;
            return Some((key, class, codec));
        }
    }
    let [new, dup, src, get, cast, ..] = body else {
        return None;
    };
    if new.code != 0xbb
        || dup.code != 0x59
        || src.code != 0xb2
        || method(c, *get)?.1 != "get"
        || cast.code != 0xc0
        || cf::class_name(&c.constants, cast.arg as usize) != "net/minecraft/class_3917"
    {
        return None;
    }
    let class = cf::class_name(&c.constants, new.arg as usize);
    if !extends(classes, &class, MENU)
        || !body.iter().any(|op| {
            method(c, *op).is_some_and(|(owner, name, _)| owner == class && name == "<init>")
        })
    {
        return None;
    }
    let mut codecs = c.methods.iter().filter_map(|m| direct_codec(c, m));
    let codec = codecs.next()?;
    if codecs.next().is_some() {
        return None;
    }
    Some((field(c, *src)?, class, codec))
}

fn assignment<'a>(classes: &'a Index, key: &Field) -> Option<(&'a ClassFile, Vec<Op>)> {
    let c = classes.get(&key.0)?;
    let body = ops(c.method("<clinit>")?)?;
    let mut start = 0;
    let mut found = None;
    for (i, op) in body.iter().enumerate() {
        if op.code != 0xb3 {
            continue;
        }
        if field(c, *op)?.eq(key) {
            if found.is_some() || !no_branch(&body[start..i]) {
                return None;
            }
            found = Some(body[start..i].to_vec());
        }
        start = i + 1;
    }
    Some((c, found?))
}

fn read_format(owner: &str, name: &str) -> Option<Scalar> {
    if !buffer(owner) {
        return None;
    }
    Some(match name {
        "method_10790" | "readUUID" => Scalar::Uuid,
        "method_10810" | "readIdentifier" | "readResourceLocation" => Scalar::Identifier,
        "method_10811" | "readBlockPos" => Scalar::Position,
        "method_10818" | "method_10816" | "readEnum" | "readVarInt" => Scalar::VarInt,
        "readByte" => Scalar::Byte,
        "readInt" => Scalar::Int,
        "readBoolean" => Scalar::Boolean,
        "readLong" => Scalar::Long,
        "method_10800" | "readUtf" => Scalar::String(32767),
        _ => return None,
    })
}
fn write_format(owner: &str, name: &str) -> Option<Scalar> {
    if !buffer(owner) {
        return None;
    }
    Some(match name {
        "method_10797" | "writeUUID" => Scalar::Uuid,
        "method_10812" | "writeIdentifier" | "writeResourceLocation" => Scalar::Identifier,
        "method_10807" | "writeBlockPos" => Scalar::Position,
        "method_10817" | "method_10804" | "writeEnum" | "writeVarInt" => Scalar::VarInt,
        "writeByte" => Scalar::Byte,
        "writeInt" => Scalar::Int,
        "writeBoolean" => Scalar::Boolean,
        "writeLong" => Scalar::Long,
        "method_10814" | "writeUtf" => Scalar::String(32767),
        _ => return None,
    })
}
struct Columns {
    record: String,
    fields: Vec<Column>,
    enum_types: BTreeMap<usize, String>,
}
fn columns(classes: &Index, record: &Field) -> Option<Columns> {
    let (c, code) = assignment(classes, record)?;
    let [write, read, bind] = code.as_slice() else {
        return None;
    };
    let (owner, name, _) = method(c, *bind)?;
    if owner != "net/minecraft/class_9139" || name != "method_56437" {
        return None;
    }
    let (writer, w) = member(classes, &indy(c, *write)?)?;
    let (reader, r) = member(classes, &indy(c, *read)?)?;
    let w = ops(w)?;
    let r = ops(r)?;
    if !no_branch(&w) || !no_branch(&r) {
        return None;
    }
    let mut cols = vec![];
    let mut enum_types = BTreeMap::new();
    let mut record_type = None;
    let mut remaining = &w[..];
    while let [first, rest @ ..] = remaining {
        if first.code == 0xb1 && rest.is_empty() {
            break;
        }
        if cols.len() >= 24 {
            return None;
        }
        let is_text = first.code == 0xb2
            && field(writer, *first)
                .is_some_and(|(o, n, _)| o == "net/minecraft/class_8824" && n == "field_48540");
        if is_text {
            remaining = rest;
        }
        let [buf, row, get, tail @ ..] = remaining else {
            return None;
        };
        if !load(*buf, 0) || !load(*row, 1) {
            return None;
        }
        let (ty, getter, desc) = method(writer, *get)?;
        if !desc.starts_with("()")
            || getter.len() > 128
            || record_type
                .replace(ty.clone())
                .is_some_and(|prev| prev != ty)
        {
            return None;
        }
        let Some((op, tail)) = tail.split_first() else {
            return None;
        };
        let (mut owner, mut name, _) = method(writer, *op)?;
        remaining = tail;
        if owner == "net/minecraft/class_5321" && name == "method_29177" {
            let (op, tail) = remaining.split_first()?;
            (owner, name, _) = method(writer, *op)?;
            remaining = tail;
        }
        let format = if is_text {
            if owner != "net/minecraft/class_9139" || name != "encode" {
                return None;
            }
            Scalar::Text
        } else {
            let ty = write_format(&owner, &name)?;
            if matches!(name.as_str(), "method_10817" | "writeEnum") {
                enum_types.insert(
                    cols.len(),
                    desc.strip_prefix("()L")?.strip_suffix(';')?.to_owned(),
                );
            }
            if remaining.first().is_some_and(|o| o.code == 0x57) {
                remaining = &remaining[1..];
            }
            ty
        };
        cols.push(Column { format, getter });
    }
    let mut index = 0;
    for (i, op) in r.iter().enumerate() {
        let Some((owner, name, desc)) = method(reader, *op) else {
            continue;
        };
        let format = if buffer(&owner) {
            let mut f = read_format(&owner, &name)?;
            if let Some(ty) = enum_types.get(&index) {
                let class = r.get(i.checked_sub(1)?)?;
                if !matches!(name.as_str(), "method_10818" | "readEnum")
                    || !matches!(class.code, 0x12 | 0x13)
                    || &cf::class_name(&reader.constants, class.arg as usize) != ty
                {
                    return None;
                }
            }
            if matches!(f, Scalar::String(_)) && desc.starts_with("(I)") {
                let limit = u16::try_from(integer(reader, *r.get(i.checked_sub(1)?)?)?).ok()?;
                if !(1..=32767).contains(&limit) {
                    return None;
                }
                f = Scalar::String(limit);
            }
            f
        } else if owner == "net/minecraft/class_9139" && name == "decode" {
            let src = field(reader, *r.get(i.checked_sub(2)?)?)?;
            if src.0 != "net/minecraft/class_8824" || src.1 != "field_48540" {
                return None;
            }
            Scalar::Text
        } else {
            if desc.contains("Lnet/minecraft/class_9129;")
                || desc.contains("Lnet/minecraft/class_2540;")
            {
                return None;
            }
            continue;
        };
        let col = cols.get_mut(index)?;
        match (&col.format, &format) {
            (Scalar::Identifier, Scalar::String(_))
                if r.get(i + 1).and_then(|o| method(reader, *o)).is_some_and(
                    |(owner, name, _)| {
                        owner == "net/minecraft/class_2960" && name == "method_60654"
                    },
                ) =>
            {
                ()
            }
            (Scalar::String(_), Scalar::String(_)) => col.format = format,
            (a, b) if a == b => (),
            _ => return None,
        }
        index += 1;
    }
    (index == cols.len()).then_some(Columns {
        record: record_type?,
        fields: cols,
        enum_types,
    })
}

fn list_schema(classes: &Index, root: &Field) -> Option<(String, Vec<Column>, bool, bool)> {
    let (c, code) = assignment(classes, root)?;
    let (list, prefix, suffix) = if let [first, one, second, two, make, join] = code.as_slice() {
        if [one, two, make].iter().any(|o| o.code != 0xba) || method(c, *join)?.1 != "method_56435"
        {
            return None;
        }
        let a = field(c, *first)?;
        let b = field(c, *second)?;
        if b.0 == "net/minecraft/class_1799" && b.1 == "field_48349" {
            (a, None, true)
        } else {
            (b, Some(a), false)
        }
    } else {
        (root.clone(), None, false)
    };
    let (c, code) = assignment(classes, &list)?;
    let [src, alloc, collect, apply] = code.as_slice() else {
        return None;
    };
    if src.code != 0xb2
        || alloc.code != 0xba
        || method(c, *collect)?.1 != "method_56374"
        || method(c, *apply)?.1 != "method_56433"
    {
        return None;
    }
    let record = field(c, *src)?;
    if prefix.as_ref().is_some_and(|p| *p != record) {
        return None;
    }
    let cols = columns(classes, &record)?;
    Some((cols.record, cols.fields, prefix.is_some(), suffix))
}

#[derive(Default)]
pub(super) struct Messages {
    types: BTreeMap<Field, Option<String>>,
    encoders: BTreeMap<String, Option<(Field, Field, Field)>>,
    callbacks: Vec<(String, String, Field, String)>,
}
impl Messages {
    pub fn channels(&self) -> BTreeSet<String> {
        self.types.values().flatten().take(256).cloned().collect()
    }
    pub fn observe(&mut self, c: &ClassFile, m: &Member, body: &[Op], screen: bool) {
        if m.name == "<clinit>" {
            for chunk in body.windows(7) {
                let [new, dup, ns, path, make, init, dest] = chunk else {
                    continue;
                };
                if new.code != 0xbb
                    || dup.code != 0x59
                    || dest.code != 0xb3
                    || cf::class_name(&c.constants, new.arg as usize) != TYPE
                    || !method(c, *make).is_some_and(|(o, n, _)| {
                        o == "net/minecraft/class_2960" && n == "method_60655"
                    })
                    || !method(c, *init).is_some_and(|(o, n, _)| o == TYPE && n == "<init>")
                {
                    continue;
                }
                if let (Some(key), Some(s), Some(p)) =
                    (field(c, *dest), text(c, *ns), text(c, *path))
                {
                    if let Some(id) = resource(&s, &p) {
                        unique(&mut self.types, key, id);
                    }
                }
            }
        }
        for w in body.windows(6) {
            if w[0].code != 0xb2
                || !matches!(w[1].code, 0x12 | 0x13)
                || w[4].code != 0xba
                || !method(c, w[5]).is_some_and(|(_, n, _)| n == "registerServerboundPacket")
            {
                continue;
            }
            let class = cf::class_name(&c.constants, w[1].arg as usize);
            if let (Some(key), Some(encode), Some(decode)) =
                (field(c, w[0]), indy(c, w[2]), indy(c, w[3]))
            {
                if key.0 == class && encode.0 == class && decode.0 == class {
                    unique(&mut self.encoders, class, (key, encode, decode));
                }
            }
        }
        if !screen || body.len() > 12 || !no_branch(body) || self.callbacks.len() >= 256 {
            return;
        }
        for w in body.windows(7) {
            if w[0].code != 0xbb || w[1].code != 0x59 || !load(w[2], 1) || w[6].code != 0xb1 {
                continue;
            }
            let Some(getter) = method(c, w[3]) else {
                continue;
            };
            let Some((target, name, desc)) = method(c, w[4]) else {
                continue;
            };
            if getter.2 != "()Ljava/util/UUID;"
                || name != "<init>"
                || desc != "(Ljava/util/UUID;)V"
                || target != cf::class_name(&c.constants, w[0].arg as usize)
                || !method(c, w[5]).is_some_and(|(_, n, d)| {
                    matches!(n.as_str(), "sendToServer" | "send")
                        && d == "(Lnet/minecraft/class_8710;)V"
                })
            {
                continue;
            }
            self.callbacks
                .push((c.name.clone(), m.name.clone(), getter, target));
        }
    }

    fn uuid_encoder(&self, classes: &Index, target: &str) -> Option<String> {
        let (key, encode, decode) = self.encoders.get(target)?.as_ref()?;
        let (writer, m) = member(classes, encode)?;
        let body = ops(m)?;
        let [buf, obj, f, send, pop, ret] = body.as_slice() else {
            return None;
        };
        let source = field(writer, *f)?;
        if !load(*buf, 0)
            || !load(*obj, 1)
            || f.code != 0xb4
            || source.0 != target
            || source.2 != UUID
            || pop.code != 0x57
            || ret.code != 0xb1
            || !method(writer, *send)
                .is_some_and(|(o, n, _)| write_format(&o, &n) == Some(Scalar::Uuid))
        {
            return None;
        }
        let (reader, m) = member(classes, decode)?;
        let decode_body = ops(m)?;
        let [a, read, save, new, dup, get, init, out] = decode_body.as_slice() else {
            return None;
        };
        if !load(*a, 0)
            || save.code != 0x3a
            || !load(*get, save.arg)
            || new.code != 0xbb
            || dup.code != 0x59
            || out.code != 0xb0
            || !method(reader, *read)
                .is_some_and(|(o, n, _)| read_format(&o, &n) == Some(Scalar::Uuid))
        {
            return None;
        }
        let ctor = method(reader, *init)?;
        if ctor.0 != target || ctor.1 != "<init>" || ctor.2 != "(Ljava/util/UUID;)V" {
            return None;
        }
        let (c, m) = member(classes, &ctor)?;
        let body = ops(m)?;
        let [_, _, this, arg, dest, ret] = body.as_slice() else {
            return None;
        };
        if !load(*this, 0)
            || !load(*arg, 1)
            || dest.code != 0xb5
            || field(c, *dest)? != source
            || ret.code != 0xb1
        {
            return None;
        }
        self.types.get(key)?.clone()
    }
    pub fn choices(
        &self,
        classes: &Index,
        c: &ClassFile,
        codec: &Field,
        id: &str,
    ) -> Option<ChoiceList> {
        if c.methods.iter().filter(|m| m.name == "<init>").any(|m| {
            ops(m).is_none_or(|body| {
                !no_branch(&body)
                    || body.iter().any(|op| {
                        method(c, *op).is_some_and(|(_, n, _)| {
                            matches!(n.as_str(), "addSlot" | "method_7621")
                        })
                    })
            })
        }) {
            return None;
        }
        let (row, fields, prefix_record, suffix_item) = list_schema(classes, codec)?;
        let mut result = None;
        for (screen, callback, getter, target) in &self.callbacks {
            if getter.0 != row
                || !classes.get(screen)?.methods.iter().any(|m| {
                    m.name == "<init>" && m.descriptor.starts_with(&format!("(L{};", c.name))
                })
            {
                continue;
            }
            let Some(channel) = self.uuid_encoder(classes, target) else {
                continue;
            };
            if channel.split_once(':')?.0 != id.split_once(':')?.0 {
                continue;
            }
            let mut keys = fields
                .iter()
                .enumerate()
                .filter(|(_, f)| f.format == Scalar::Uuid && f.getter == getter.1);
            let key = keys.next()?.0;
            if keys.next().is_some() || result.is_some() {
                return None;
            }
            result = Some(ChoiceList {
                fields: fields.clone(),
                prefix_record,
                suffix_item,
                key,
                channel,
                callback: callback.clone(),
            });
        }
        result
    }
}
