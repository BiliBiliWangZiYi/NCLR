//! Recognize record editors. The menu factory, client field access, codec
//! and registered send must agree before a form can be made actionable.
use super::*;

const STRING: &str = "Ljava/lang/String;";
const EDIT: &str = "net/minecraft/class_342";
const STREAM: &str = "net/minecraft/class_9139";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FormPart {
    Position,
    Int,
    Record,
    OptionalText,
    Options,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FormValue {
    Key,
    Text,
    Option,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditForm {
    pub output: Vec<FormValue>,
    pub close_after_send: bool,
    pub parts: Vec<FormPart>,
    pub fields: Vec<Column>,
    pub key: usize,
    pub text: usize,
    pub option: Option<usize>,
    pub variants: Vec<String>,
    pub limit: u16,
    pub channel: String,
    pub callback: String,
}

pub(super) fn constructor_key(classes: &Index, mut ctor: Field) -> Option<Field> {
    for _ in 0..6 {
        let (c, m) = member(classes, &ctor)?;
        let body = ops(m)?;
        if !no_branch(&body)
            || body
                .iter()
                .filter_map(|o| method(c, *o))
                .any(|(_, n, _)| matches!(n.as_str(), "method_7621" | "addSlot"))
        {
            return None;
        }
        if let [this, src, get, cast, window, init, ..] = body.as_slice() {
            if load(*this, 0)
                && src.code == 0xb2
                && method(c, *get)?.1 == "get"
                && cast.code == 0xc0
                && cf::class_name(&c.constants, cast.arg as usize) == "net/minecraft/class_3917"
                && window.code == 0x15
                && window.arg == 1
                && method(c, *init)?
                    == (
                        c.super_name.clone(),
                        "<init>".into(),
                        "(Lnet/minecraft/class_3917;I)V".into(),
                    )
            {
                return field(c, *src);
            }
        }
        ctor = body
            .iter()
            .filter_map(|o| method(c, *o))
            .find(|(owner, n, _)| owner == &c.name && n == "<init>")?;
    }
    None
}

fn ordinal(c: &ClassFile, op: Op) -> bool {
    indy(c, op).is_some_and(|(owner, n, d)| {
        (owner == "java/lang/Enum" || owner == c.name) && n == "ordinal" && d == "()I"
    })
}

// Follow list -> indexed codec -> integer function. A custom numeric ID
// function cannot be substituted for an ordinal, even on the same enum.
fn variants(classes: &Index, list: &Field, ty: &str) -> Option<Vec<String>> {
    let (c, code) = assignment(classes, list)?;
    let [base, collect, apply] = code.as_slice() else {
        return None;
    };
    if c.name != ty
        || c.super_name != "java/lang/Enum"
        || method(c, *collect)?.1 != "method_56363"
        || method(c, *apply)?.1 != "method_56433"
    {
        return None;
    }
    let (owner, code) = assignment(classes, &field(c, *base)?)?;
    let [lookup, to_id, make] = code.as_slice() else {
        return None;
    };
    if owner.name != ty || !ordinal(c, *to_id) || method(c, *make)?.1 != "method_56375" {
        return None;
    }
    let (owner, code) = assignment(classes, &field(c, *lookup)?)?;
    let [id, values, _, index] = code.as_slice() else {
        return None;
    };
    if owner.name != ty
        || !ordinal(c, *id)
        || method(c, *values)?.0 != ty
        || method(c, *values)?.1 != "values"
        || method(c, *index)?.1 != "method_47914"
    {
        return None;
    }
    let mut labels = Vec::new();
    let body = ops(c.method("<clinit>")?)?;
    for w in body.windows(6) {
        if w[0].code != 0xbb || cf::class_name(&c.constants, w[0].arg as usize) != ty {
            continue;
        }
        let name = text(c, w[2])?;
        if w[1].code != 0x59
            || integer(c, w[3])? != labels.len() as i32
            || method(c, w[4])?.2 != "(Ljava/lang/String;I)V"
            || w[5].code != 0xb3
            || field(c, w[5])?.1 != name
            || name.len() > 64
            || labels.len() == 64
            || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            return None;
        }
        labels.push(name);
    }
    (!labels.is_empty()).then_some(labels)
}

struct Schema {
    parts: Vec<FormPart>,
    columns: Columns,
    getters: Vec<Field>,
    options: Option<Field>,
}

fn schema(classes: &Index, root: &Field) -> Option<Schema> {
    // Direct record codecs need no outer tuple or data accessors.
    if let Some(columns) = columns(classes, root) {
        return Some(Schema {
            columns,
            parts: vec![FormPart::Record],
            getters: vec![],
            options: None,
        });
    }
    let (c, code) = assignment(classes, root)?;
    let [pairs @ .., ctor, join] = code.as_slice() else {
        return None;
    };
    let init = indy(c, *ctor)?;
    let (owner, _, desc) = method(c, *join)?;
    if init.1 != "<init>"
        || owner != STREAM
        || join.code != 0xb8
        || !desc.ends_with(")Lnet/minecraft/class_9139;")
        || pairs.len() > 18
    {
        return None;
    }
    let mut parts = Vec::new();
    let mut getters = Vec::new();
    let mut input = pairs;
    let mut record = None;
    let mut options = None;
    let mut signature = String::from("(");
    while let [src, tail @ ..] = input {
        if src.code != 0xb2 {
            return None;
        }
        let key = field(c, *src)?;
        input = tail;
        if let [cast, rest @ ..] = input {
            if cast.code == 0xb9 && method(c, *cast)?.1 == "method_56430" {
                input = rest;
            }
        }
        let (getter, rest) = input.split_first()?;
        input = rest;
        let accessor = indy(c, *getter)?;
        if accessor.0 != init.0 || getters.contains(&accessor) {
            return None;
        }
        let result = accessor.2.strip_prefix("()")?;
        signature.push_str(result);
        let part = match (key.0.as_str(), key.1.as_str(), result) {
            ("net/minecraft/class_2338", "field_48404", "Lnet/minecraft/class_2338;") => {
                FormPart::Position
            }
            ("net/minecraft/class_9135", "field_49675", "I") => FormPart::Int,
            ("net/minecraft/class_8824", "field_48985", "Ljava/util/Optional;") => {
                FormPart::OptionalText
            }
            (_, _, "Ljava/util/List;") => {
                options = Some(key);
                FormPart::Options
            }
            _ => {
                let columns = columns(classes, &key)?;
                if result != format!("L{};", columns.record) {
                    return None;
                }
                record = Some(columns);
                FormPart::Record
            }
        };
        if parts.contains(&part) && !matches!(part, FormPart::Int | FormPart::Position) {
            return None;
        }
        parts.push(part);
        getters.push(accessor);
    }
    signature.push_str(")V");
    let functions = parts.len() + usize::from(parts.len() == 1);
    if signature != init.2 || desc.matches("Ljava/util/function/Function;").count() != functions {
        return None;
    }
    Some(Schema {
        parts,
        columns: record?,
        getters,
        options,
    })
}

fn getter_field(classes: &Index, getter: &Field) -> Option<Field> {
    let (c, m) = member(classes, getter)?;
    let body = ops(m)?;
    let [this, read, ret] = body.as_slice() else {
        return None;
    };
    let value = field(c, *read)?;
    (load(*this, 0)
        && read.code == 0xb4
        && value.0 == c.name
        && getter.2.strip_prefix("()") == Some(value.2.as_str())
        && ret.code == (if value.2 == "I" { 0xac } else { 0xb0 }))
    .then_some(value)
}

struct Bindings {
    record: Field,
    error: Option<Field>,
    options: Option<Field>,
}

// Track the actual decoded accessors through factory arguments and any
// forwarding constructors. An unrelated component or List in a menu must
// never authorize changes to this record.
fn bind_factory(
    classes: &Index,
    menu: &ClassFile,
    factory: &Field,
    schema: &Schema,
) -> Option<Bindings> {
    let (c, m) = member(classes, factory)?;
    let body = ops(m)?;
    let [_, _, window, args @ .., invoke, _] = body.as_slice() else {
        return None;
    };
    if window.code != 0x15 || window.arg != 1 {
        return None;
    }
    let mut ctor = method(c, *invoke)?;
    let mut expected = String::from("(I");
    let mut forwarded = vec![0x15];
    let mut live = Vec::new();
    let mut rest = args;
    let data = schema
        .getters
        .first()
        .map_or(&schema.columns.record, |g| &g.0);
    if !factory
        .2
        .starts_with(&format!("(ILnet/minecraft/class_1661;L{data};)"))
    {
        return None;
    }
    if schema.getters.is_empty() {
        let [source] = args else { return None };
        if !load(*source, 3) {
            return None;
        }
        live.push(0);
        expected.push_str(&format!("L{data};"));
        forwarded.push(0x19);
        rest = &[];
    }
    while let [source, access, tail @ ..] = rest {
        if !load(*source, 3) {
            return None;
        }
        let getter = method(c, *access)?;
        let index = schema.getters.iter().position(|g| *g == getter)?;
        if live.contains(&index) {
            return None;
        }
        live.push(index);
        let part = &schema.parts[index];
        rest = tail;
        if *part == FormPart::OptionalText {
            let [null, unwrap, cast, tail @ ..] = rest else {
                return None;
            };
            if null.code != 0x01
                || method(c, *unwrap)?
                    != (
                        "java/util/Optional".into(),
                        "orElse".into(),
                        "(Ljava/lang/Object;)Ljava/lang/Object;".into(),
                    )
                || cast.code != 0xc0
                || cf::class_name(&c.constants, cast.arg as usize) != "net/minecraft/class_2561"
            {
                return None;
            }
            expected.push_str("Lnet/minecraft/class_2561;");
            rest = tail;
        } else {
            expected.push_str(getter.2.strip_prefix("()")?);
        }
        forwarded.push(if *part == FormPart::Int { 0x15 } else { 0x19 });
    }
    expected.push_str(")V");
    if !rest.is_empty() || ctor.2 != expected {
        return None;
    }
    for _ in 0..6 {
        let (owner, m) = member(classes, &ctor)?;
        if owner.name != menu.name {
            return None;
        }
        let body = ops(m)?;
        if let [this, src, _, _, _, _, stores @ ..] = body.as_slice() {
            if load(*this, 0) && src.code == 0xb2 {
                let mut record = None;
                let mut error = None;
                let mut options = None;
                for (slot, &index) in live.iter().enumerate() {
                    let mut dests = stores.windows(3).filter_map(|w| {
                        (load(w[0], 0)
                            && w[1].code == forwarded[slot + 1]
                            && w[1].arg == slot as i32 + 2
                            && w[2].code == 0xb5)
                            .then(|| field(owner, w[2]))
                            .flatten()
                    });
                    let dest = dests.next()?;
                    if dests.next().is_some()
                        || dest.0 != menu.name
                        || stores
                            .iter()
                            .filter(|op| {
                                op.code == 0xb5 && field(owner, **op).as_ref() == Some(&dest)
                            })
                            .count()
                            != 1
                    {
                        return None;
                    }
                    match schema.parts[index] {
                        FormPart::Record => record = Some(dest),
                        FormPart::OptionalText => error = Some(dest),
                        FormPart::Options => options = Some(dest),
                        _ => (),
                    }
                }
                if error.is_some() != schema.parts.contains(&FormPart::OptionalText)
                    || options.is_some() != schema.options.is_some()
                {
                    return None;
                }
                return Some(Bindings {
                    record: record?,
                    error,
                    options,
                });
            }
        }
        if !body.first().is_some_and(|o| load(*o, 0))
            || !forwarded.iter().enumerate().all(|(j, &code)| {
                body.get(j + 1)
                    .is_some_and(|o| o.code == code && o.arg == j as i32 + 1)
            })
        {
            return None;
        }
        ctor = body
            .iter()
            .filter_map(|op| method(owner, *op))
            .find(|(name, n, _)| name == &menu.name && n == "<init>")?;
    }
    None
}

// The constructor identifies each value. Derive wire order independently
// from field reads, then check that decoding reconstructs those arguments.
fn payload(
    classes: &Index,
    ctor: &Field,
    encode: &Field,
    decode: &Field,
    option: Option<&str>,
) -> Option<(u16, Vec<FormValue>)> {
    let mut types = vec![
        (FormValue::Key, UUID.to_owned()),
        (FormValue::Text, STRING.to_owned()),
    ];
    if let Some(ty) = option {
        types.push((FormValue::Option, format!("L{ty};")));
    }
    let n = types.len();
    let desc = types.iter().map(|(_, ty)| ty.as_str()).collect::<String>();
    if ctor.1 != "<init>" || ctor.2 != format!("({desc})V") {
        return None;
    }
    let (c, m) = member(classes, ctor)?;
    let init = ops(m)?;
    let (w, write) = member(classes, encode)?;
    let writer = ops(write)?;
    let (r, read) = member(classes, decode)?;
    let decoder = ops(read)?;
    if init.len() != 3 * n + 3
        || !load(init[0], 0)
        || method(c, init[1])?.1 != "<init>"
        || init.last()?.code != 0xb1
        || !no_branch(&decoder)
        || !no_branch(&writer)
    {
        return None;
    }
    let mut fields = BTreeMap::new();
    for store in init[2..init.len() - 1].chunks_exact(3) {
        let dest = field(c, store[2])?;
        let (role, ty) = types.get(usize::try_from(store[1].arg).ok()?.checked_sub(1)?)?;
        if !load(store[0], 0)
            || store[1].code != 0x19
            || store[2].code != 0xb5
            || dest.0 != ctor.0
            || &dest.2 != ty
            || fields.insert(dest, *role).is_some()
        {
            return None;
        }
    }
    let mut incoming = decoder.as_slice();
    let mut outgoing = writer.as_slice();
    let mut limit = 32767u16;
    let mut order = Vec::new();
    let mut locals = BTreeMap::new();
    for _ in 0..n {
        let [buf, obj, src, rest @ ..] = outgoing else {
            return None;
        };
        if !load(*buf, 0) || !load(*obj, 1) || src.code != 0xb4 {
            return None;
        }
        let role = fields.remove(&field(w, *src)?)?;
        if order.contains(&role) {
            return None;
        }
        order.push(role);
        outgoing = rest;
        if role == FormValue::Text {
            if let Some(max) = integer(w, *outgoing.first()?) {
                limit = limit.min(u16::try_from(max).ok()?);
                outgoing = &outgoing[1..];
            }
        }
        let [send, pop, tail @ ..] = outgoing else {
            return None;
        };
        let (owner, name, sig) = method(w, *send)?;
        let expected = match role {
            FormValue::Key => Scalar::Uuid,
            FormValue::Text => Scalar::String(32767),
            FormValue::Option => Scalar::VarInt,
        };
        if pop.code != 0x57
            || write_format(&owner, &name)? != expected
            || (role == FormValue::Option && !matches!(name.as_str(), "method_10817" | "writeEnum"))
            || (role == FormValue::Text
                && sig.starts_with("(Ljava/lang/String;I)") != (rest.len() != outgoing.len()))
        {
            return None;
        }
        outgoing = tail;

        let (&buf, rest) = incoming.split_first()?;
        if !load(buf, 0) {
            return None;
        }
        incoming = rest;
        if role == FormValue::Text {
            if let Some(max) = integer(r, *incoming.first()?) {
                limit = limit.min(u16::try_from(max).ok()?);
                incoming = &incoming[1..];
            }
        } else if role == FormValue::Option {
            let (&class, rest) = incoming.split_first()?;
            if !matches!(class.code, 0x12 | 0x13)
                || cf::class_name(&r.constants, class.arg as usize) != option?
            {
                return None;
            }
            incoming = rest;
        }
        let (&read, tail) = incoming.split_first()?;
        let (owner, name, d) = method(r, read)?;
        if read_format(&owner, &name)? != expected
            || limit == 0
            || (role == FormValue::Text && d.starts_with("(I)") != (rest.len() != incoming.len()))
            || (role == FormValue::Option && !matches!(name.as_str(), "method_10818" | "readEnum"))
        {
            return None;
        }
        incoming = tail;
        if role == FormValue::Option {
            let (&cast, rest) = incoming.split_first()?;
            if cast.code != 0xc0 || cf::class_name(&r.constants, cast.arg as usize) != option? {
                return None;
            }
            incoming = rest;
        }
        let (&save, rest) = incoming.split_first()?;
        if save.code != 0x3a || save.arg == 0 || locals.insert(save.arg, role).is_some() {
            return None;
        }
        incoming = rest;
    }
    let [new, dup, args @ .., call, ret] = incoming else {
        return None;
    };
    (matches!(outgoing,[ret] if ret.code==0xb1)
        && new.code == 0xbb
        && cf::class_name(&r.constants, new.arg as usize) == ctor.0
        && dup.code == 0x59
        && args.len() == n
        && args
            .iter()
            .zip(&types)
            .all(|(o, (role, _))| o.code == 0x19 && locals.get(&o.arg) == Some(role))
        && method(r, *call)? == *ctor
        && ret.code == 0xb0)
        .then_some((limit, order))
}

fn column(schema: &Schema, getter: &Field, kind: Scalar) -> Option<usize> {
    if getter.0 != schema.columns.record {
        return None;
    }
    let mut matches = schema.columns.fields.iter().enumerate().filter(|(_, f)| {
        f.getter == getter.1
            && (f.format == kind
                || matches!((&f.format, &kind), (Scalar::String(_), Scalar::String(_))))
    });
    let i = matches.next()?.0;
    matches.next().is_none().then_some(i)
}

fn editable(classes: &Index, menu: &ClassFile, check: &Field, expected: &Field) -> bool {
    if check.0 != menu.name || check.2 != "()Z" {
        return false;
    }
    let Some(body) = member(classes, check).and_then(|(_, m)| ops(m)) else {
        return false;
    };
    // true iff the nullable server component is absent
    matches!(body.as_slice(), [this,err,test,yes,jump,no,ret]
        if load(*this,0) && err.code == 0xb4
        && field(menu,*err).as_ref()==Some(expected)
        && test.code == 0xc7 && test.arg == 5 && yes.code == 0x04
        && jump.code == 0xa7 && jump.arg == 6 && no.code == 0x03 && ret.code == 0xac)
}

// Match the screen's actual menu field, not just an object of the same type.
fn menu_access(screen: &ClassFile, menu: &ClassFile, code: &[Op]) -> Option<Field> {
    let [this, src, cast, call] = code else {
        return None;
    };
    let field = field(screen, *src)?;
    let get = method(screen, *call)?;
    (load(*this, 0)
        && src.code == 0xb4
        && field.1 == "field_2797"
        && field.2 == "Lnet/minecraft/class_1703;"
        && cast.code == 0xc0
        && cf::class_name(&screen.constants, cast.arg as usize) == menu.name
        && get.0 == menu.name)
        .then_some(get)
}

// UI reinitialization may restore the previous value from the very same
// widget. Any other write to this local would make the initial value unclear.
fn initial_column(
    screen: &ClassFile,
    init: &[Op],
    schema: &Schema,
    record: i32,
    dest: i32,
    widget: &Field,
    read: &Field,
    option: bool,
) -> Option<usize> {
    let mut result = None;
    for (i, store) in init.iter().enumerate() {
        if store.code != 0x3a || store.arg != dest {
            continue;
        }
        let mut end = i;
        if i >= 3
            && load(init[i - 3], 0)
            && init[i - 2].code == 0xb4
            && field(screen, init[i - 2]).as_ref() == Some(widget)
            && method(screen, init[i - 1]).as_ref() == Some(read)
        {
            if result.is_none() {
                return None;
            }
            continue;
        }
        if result.is_some() || i < 2 {
            return None;
        }
        let kind = if option {
            Scalar::VarInt
        } else if method(screen, init[i - 1]).is_some_and(|(o, n, d)| {
            o == "net/minecraft/class_2561" && n == "getString" && d == "()Ljava/lang/String;"
        }) {
            end -= 1;
            Scalar::Text
        } else {
            Scalar::String(32767)
        };
        if end < 2 || !load(init[end - 2], record) {
            return None;
        }
        let get = method(screen, init[end - 1])?;
        if option && get.2 != read.2 {
            return None;
        }
        result = Some(column(schema, &get, kind)?);
    }
    result
}

impl Messages {
    pub fn form(
        &self,
        classes: &Index,
        menu: &ClassFile,
        screen: &ClassFile,
        factory: &Field,
        codec: &Field,
        id: &str,
    ) -> Result<EditForm, &'static str> {
        let schema = schema(classes, codec).ok_or("无法确定开窗记录的字段及编解码顺序")?;
        let bindings = bind_factory(classes, menu, factory, &schema)
            .ok_or("无法将开窗记录、权限或选项关联到菜单构造参数")?;
        self.form_controls(classes, menu, screen, schema, bindings, id)
            .ok_or("无法确认输入框、编辑权限和单条保存消息的对应关系")
    }

    fn form_controls(
        &self,
        classes: &Index,
        menu: &ClassFile,
        screen: &ClassFile,
        schema: Schema,
        bindings: Bindings,
        id: &str,
    ) -> Option<EditForm> {
        let init = ops(screen.methods.iter().find(|m| {
            matches!(m.name.as_str(), "method_25426" | "init") && m.descriptor == "()V"
        })?)?;
        // Require one edit box with a bounded length, populated from a
        // component/string getter in the decoded record.
        let mut limits = init.windows(3).filter_map(|w| {
            let (owner, n, d) = method(screen, w[2])?;
            if owner != EDIT || n != "method_1880" || d != "(I)V" || w[0].code != 0xb4 {
                return None;
            }
            Some((
                field(screen, w[0])?,
                u16::try_from(integer(screen, w[1])?).ok()?,
            ))
        });
        let (widget, limit) = limits.next()?;
        if limits.next().is_some() || !(1..=2048).contains(&limit) {
            return None;
        }
        let mut inputs = init.windows(3).filter(|w| {
            field(screen, w[0]).as_ref() == Some(&widget)
                && w[1].code == 0x19
                && method(screen, w[2]).is_some_and(|(o, n, _)| o == EDIT && n == "method_1852")
        });
        let local = inputs.next()?[1].arg;
        if inputs.next().is_some() {
            return None;
        }
        let mut records = init.windows(5).filter_map(|w| {
            if w[4].code != 0x3a {
                return None;
            }
            let getter = menu_access(screen, menu, &w[..4])?;
            (getter_field(classes, &getter)? == bindings.record).then_some(w[4].arg)
        });
        let record_local = records.next()?;
        if records.next().is_some()
            || init
                .iter()
                .filter(|o| o.code == 0x3a && o.arg == record_local)
                .count()
                != 1
        {
            return None;
        }
        let text_get = (
            EDIT.to_owned(),
            "method_1882".to_owned(),
            "()Ljava/lang/String;".to_owned(),
        );
        let text = initial_column(
            screen,
            &init,
            &schema,
            record_local,
            local,
            &widget,
            &text_get,
            false,
        )?;
        let permitted = |code: &[Op]| {
            let Some(error) = bindings.error.as_ref() else {
                return false;
            };
            menu_access(screen, menu, code).is_some_and(|g| editable(classes, menu, &g, error))
        };
        let mut gated = false;
        for (i, op) in init.iter().enumerate() {
            if method(screen, *op).is_some_and(|(o, n, _)| o == EDIT && n == "method_1888") {
                if gated
                    || i < 6
                    || !load(init[i - 6], 0)
                    || field(screen, init[i - 5]).as_ref() != Some(&widget)
                    || !permitted(&init[i - 4..i])
                {
                    return None;
                }
                gated = true;
            }
        }
        if gated != bindings.error.is_some() {
            return None;
        }
        // Follow button listeners and simple delegates, not every method
        // that happens to send a packet (ticks and automatic sync included).
        let mut actions = BTreeSet::new();
        for w in init.windows(2) {
            if !method(screen, w[1]).is_some_and(|(owner, _, d)| {
                owner == "net/minecraft/class_4185"
                    && d.contains("Lnet/minecraft/class_4185$class_4241;")
            }) {
                continue;
            }
            let Some(handler) = indy(screen, w[0]) else {
                continue;
            };
            if handler.0 != screen.name {
                continue;
            }
            actions.insert(handler.clone());
            let Some(callback) = member(classes, &handler).and_then(|(_, m)| ops(m)) else {
                continue;
            };
            if let [this, call, ret] = callback.as_slice() {
                if load(*this, 0) && ret.code == 0xb1 {
                    if let Some(target) = method(screen, *call) {
                        actions.insert(target);
                    }
                }
            }
        }
        let mut result = None;
        for action in actions {
            if action.0 != screen.name {
                continue;
            }
            let (_, m) = member(classes, &action)?;
            let Some(body) = ops(m) else { continue };
            let mut sends = body.iter().enumerate().filter(|(_, op)| {
                method(screen, **op).is_some_and(|(_, n, d)| {
                    matches!(n.as_str(), "sendToServer" | "send")
                        && d == "(Lnet/minecraft/class_8710;)V"
                })
            });
            let Some((end, _)) = sends.next() else {
                continue;
            };
            // A secondary button can send multiple messages. Never replay a
            // prefix of a composite action.
            if sends.next().is_some() || end < 11 || end > 64 {
                continue;
            }
            let Some(start) = body[..end].iter().rposition(|op| op.code == 0xbb) else {
                continue;
            };
            let [new, dup, _, _, _, _, key, owner, box_field, value, extra @ .., init_call] =
                &body[start..end]
            else {
                continue;
            };
            if dup.code != 0x59
                || !menu_access(screen, menu, &body[start + 2..start + 6])
                    .is_some_and(|g| getter_field(classes, &g).as_ref() == Some(&bindings.record))
                || !load(*owner, 0)
                || box_field.code != 0xb4
                || field(screen, *box_field).as_ref() != Some(&widget)
                || method(screen, *value).as_ref() != Some(&text_get)
                || init_call.code != 0xb7
            {
                continue;
            }
            // Only nullable widget guards can precede the send. Do not
            // silently discard validation branches or secondary actions.
            let (sender, _, _) = method(screen, body[end])?;
            let guards = match body[end].code {
                0xb8 if sender
                    == "net/fabricmc/fabric/api/client/networking/v1/ClientPlayNetworking" =>
                {
                    &body[..start]
                }
                0xb6 | 0xb9 => {
                    let (network, guards) = body[..start].split_last()?;
                    if network.code != 0xb8
                        || method(screen, *network)?.2 != format!("()L{sender};")
                    {
                        return None;
                    }
                    guards
                }
                _ => return None,
            };
            if guards.len() % 3 != 0
                || !guards.chunks_exact(3).all(|w| {
                    load(w[0], 0)
                        && w[1].code == 0xb4
                        && w[2].code == 0xc6
                        && w[2].arg == end as i32 + 1
                        && (field(screen, w[1]).as_ref() == Some(&widget)
                            || extra
                                .get(1)
                                .is_some_and(|o| field(screen, *o) == field(screen, w[1])))
                })
            {
                return None;
            }
            let close_after_send = match &body[end + 1..] {
                [ret] if ret.code == 0xb1 => false,
                [this, close, ret]
                    if load(*this, 0)
                        && ret.code == 0xb1
                        && close.code == 0xb7
                        && method(screen, *close).is_some_and(|(o, n, d)| {
                            SCREEN.contains(&o.as_str())
                                && matches!(n.as_str(), "method_25419" | "onClose")
                                && d == "()V"
                        }) =>
                {
                    true
                }
                _ => return None,
            };
            let getter = method(screen, *key)?;
            if getter.2 != "()Ljava/util/UUID;" {
                return None;
            }
            let key = column(&schema, &getter, Scalar::Uuid)?;
            let ctor = method(screen, *init_call)?;
            if cf::class_name(&screen.constants, new.arg as usize) != ctor.0 {
                return None;
            }
            let (ty, encode, decode) = self.encoders.get(&ctor.0)?.as_ref()?;
            let channel = self.types.get(ty)?.clone()?;
            if channel.split_once(':')?.0 != id.split_once(':')?.0 || result.is_some() {
                return None;
            }
            let (option, labels, enum_ty) = match (extra, schema.options.as_ref()) {
                ([], None) => (None, vec![], None),
                ([obj, button, get], Some(list)) if load(*obj, 0) && button.code == 0xb4 => {
                    let read = method(screen, *get)?;
                    let control = field(screen, *button)?;
                    if control.2 != format!("L{};", read.0) {
                        return None;
                    }
                    let ty = read.2.strip_prefix("()L")?.strip_suffix(';')?;
                    // The same button must consume both the record default
                    // and the server list, with the same permission guard.
                    let mut stores = init.iter().enumerate().filter(|(_, op)| {
                        op.code == 0xb5 && field(screen, **op).as_ref() == Some(&control)
                    });
                    let (put, _) = stores.next()?;
                    if stores.next().is_some() {
                        return None;
                    }
                    let call = put.checked_sub(1)?;
                    let (owner, n, d) = method(screen, init[call])?;
                    let suffix =
                        format!("L{ty};Ljava/util/List;{})V", if gated { "Z" } else { "" });
                    if owner != read.0 || n != "<init>" || !d.ends_with(&suffix) {
                        return None;
                    }
                    let end = if gated {
                        if !permitted(&init[call.checked_sub(4)?..call]) {
                            return None;
                        }
                        call - 4
                    } else {
                        call
                    };
                    let list_get = menu_access(screen, menu, &init[end.checked_sub(4)?..end])?;
                    if getter_field(classes, &list_get).as_ref() != bindings.options.as_ref() {
                        return None;
                    }
                    let src = init[end.checked_sub(5)?];
                    if src.code != 0x19 {
                        return None;
                    }
                    let index = initial_column(
                        screen,
                        &init,
                        &schema,
                        record_local,
                        src.arg,
                        &control,
                        &read,
                        true,
                    )?;
                    if schema.columns.enum_types.get(&index)?.as_str() != ty {
                        return None;
                    }
                    (
                        Some(index),
                        variants(classes, list, ty)?,
                        Some(ty.to_owned()),
                    )
                }
                _ => return None,
            };
            let (max, output) = payload(classes, &ctor, encode, decode, enum_ty.as_deref())?;
            result = Some(EditForm {
                output,
                close_after_send,
                parts: schema.parts.clone(),
                fields: schema.columns.fields.clone(),
                key,
                text,
                option,
                variants: labels,
                limit: limit.min(max),
                channel,
                callback: m.name.clone(),
            });
        }
        result
    }
}
