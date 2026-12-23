//! Partial evaluation of data producers. A missing value stays unknown, never
//! a zero/false branch. No guest side effects, linkage or arbitrary callbacks.
use super::*;
use Value::*;

fn direction(i: usize) -> Option<Value> {
    Some(Enum(DIRECTIONS.get(i)?.to_string(), Some(i)))
}
fn facing(f: &Field) -> Option<usize> {
    if f.0 != DIRECTION {
        return None;
    }
    [
        "field_11033",
        "field_11036",
        "field_11043",
        "field_11035",
        "field_11039",
        "field_11034",
    ]
    .iter()
    .position(|v| *v == f.1)
}
fn scalar(value: &str) -> Value {
    match value {
        "true" => Int(1),
        "false" => Int(0),
        _ => value.parse().map(Int).unwrap_or_else(|_| {
            Enum(
                value.to_string(),
                DIRECTIONS.iter().position(|d| *d == value),
            )
        }),
    }
}
fn constant(c: &ClassFile, n: usize) -> Value {
    match c.constants.get(n) {
        Some(Constant::Integer(i)) => Int(*i),
        Some(Constant::Float(x)) => Real(f64::from(*x)),
        Some(Constant::Double(x)) => Real(*x),
        _ => Unknown,
    }
}
fn indy(c: &ClassFile, i: usize, stack: &mut Vec<Value>) -> Option<Value> {
    let Constant::InvokeDynamic {
        bootstrap, name, ..
    } = c.constants.get(i)?
    else {
        return None;
    };
    let reference = |v: &str| v.strip_prefix('#')?.parse::<usize>().ok();
    let Constant::NameAndType { kind, .. } = c.constants.get(reference(name)?)? else {
        return None;
    };
    let desc = cf::utf8(&c.constants, reference(kind)?);
    let n = cf::descriptor_types(&desc).len().checked_sub(1)?;
    let captures = stack.split_off(stack.len().checked_sub(n)?);
    let b = c.bootstraps.get(*bootstrap)?;
    let handle = |idx: usize| {
        let Constant::MethodHandle { reference } = c.constants.get(idx)? else {
            return None;
        };
        cf::method_ref(&c.constants, *reference)
    };
    if handle(b.method)?.0 != "java/lang/invoke/LambdaMetafactory" || n > 16 {
        return Some(Unknown);
    }
    Some(Function(Rc::new((handle(*b.arguments.get(1)?)?, captures))))
}

impl Eval<'_> {
    pub(super) fn invoke_function(
        &mut self,
        f: &(Field, Vec<Value>),
        more: Vec<Value>,
    ) -> Option<Value> {
        let mut args = f.1.clone();
        args.extend(more);
        if f.0 .1 == "<init>" {
            return Some(Made(Rc::new((f.0.clone(), args))));
        }
        self.call(&f.0, args)
    }
    fn static_field(&mut self, f: Field) -> Option<Value> {
        if let Some(v) = self.constants.get(&f) {
            return Some(v.clone());
        }
        if let Some(i) = facing(&f) {
            return direction(i);
        }
        if f.2 == "Lnet/minecraft/class_265;" {
            let mut owner = f.0.as_str();
            for _ in 0..32 {
                if let Some(name) = owner.strip_prefix("net/minecraft/") {
                    if let Some(shape) = abi().shapes.get(name).and_then(|s| s.get(f.1.as_str())) {
                        return Some(Value::shape(shape.clone()));
                    }
                } else if self
                    .scan
                    .behavior
                    .classes
                    .get(owner)
                    .and_then(Option::as_ref)
                    .is_some_and(|p| p.class.fields.iter().any(|field| field.name == f.1))
                {
                    break;
                }
                let Some(parent) = self.scan.parent(owner) else {
                    break;
                };
                owner = parent;
            }
        }
        if f.0 == "java/lang/Boolean" {
            return match f.1.as_str() {
                "TRUE" => Some(Int(1)),
                "FALSE" => Some(Int(0)),
                _ => None,
            };
        }
        if f.0 == "net/minecraft/class_247" {
            return Some(Operation(f.1));
        }
        if f.0 == "net/minecraft/class_2246" {
            return Some(Block(f.1));
        }
        if let Some(id) = self.scan.behavior.bindings.get(&f) {
            return id.clone().map(Block);
        }
        if let Some((name, _)) = self.scan.property(&f) {
            return Some(Property(name));
        }
        let scan = self.scan;
        let p = scan.behavior.classes.get(&f.0)?.as_ref()?;
        if let Some(i) = p
            .class
            .fields
            .iter()
            .filter(|field| field.access & 0x4000 != 0)
            .position(|field| field.name == f.1)
        {
            let name = self.scan.enums.get(&f.0)?.as_ref()?.get(i)?;
            return Some(Enum(name.clone(), Some(i)));
        }
        if self.constants.len() >= 256 || self.depth >= 12 {
            return None;
        }
        let method = p.class.methods.iter().position(|m| m.name == "<clinit>")?;
        let body = p.body(method)?;
        let mut writes = body.ops.iter().enumerate().filter(|(_, op)| {
            op.code == 0xb3
                && cf::field_ref(&p.class.constants, op.arg as usize).as_ref() == Some(&f)
        });
        let (pc, _) = writes.next()?;
        if writes.next().is_some() {
            return None;
        }
        self.constants.insert(f.clone(), Unknown);
        let v = if f.2 == "[I" && f.1.contains("SwitchMap") {
            self.switch_map(p, &f, body)?
        } else {
            let fork = self.fork.take();
            let constant = self.run(
                &(f.0.clone(), "<clinit>".into(), "()V".into()),
                vec![],
                Some((pc, 0)),
            );
            self.fork = fork;
            constant?
        };
        // Do not reuse a temporary array across states.
        if !matches!(v, Array(_)) {
            self.constants.insert(f, v.clone());
        } else {
            self.constants.remove(&f);
        }
        Some(v)
    }

    fn switch_map(&mut self, p: &Program, f: &Field, b: &flow::Body) -> Option<Value> {
        // javac initializes $SwitchMap with guarded enum.ordinal() assignments.
        self.fuel = self.fuel.saturating_sub(b.ops.len());
        if self.fuel == 0 {
            return None;
        }
        let mut entries = vec![Unknown; 256];
        for ops in b.ops.windows(5) {
            if ops[0].code != 0xb2
                || ops[1].code != 0xb2
                || ops[2].code != 0xb6
                || ops[4].code != 0x4f
            {
                continue;
            }
            let cp = &p.class.constants;
            if cf::field_ref(cp, ops[0].arg as usize)?.ne(f)
                || cf::method_ref(cp, ops[2].arg as usize)?.1 != "ordinal"
            {
                continue;
            }
            let Enum(_, Some(i)) = self.static_field(cf::field_ref(cp, ops[1].arg as usize)?)?
            else {
                return None;
            };
            let n = match ops[3].code {
                0x03..=0x08 => i32::from(ops[3].code) - 3,
                0x10 | 0x11 => ops[3].arg,
                _ => return None,
            };
            *entries.get_mut(i)? = Int(n);
        }
        Some(Switch(Rc::new(entries)))
    }
    fn array(&mut self, v: Vec<Value>) -> Option<Value> {
        if self.arrays.len() >= 64 || v.len() > 256 {
            return None;
        }
        self.arrays.push(v);
        Some(Array(self.arrays.len() - 1))
    }

    fn neighbor_test(&mut self, offset: [i32; 3], same_block: bool) -> Option<Value> {
        if !OFFSETS.contains(&offset) {
            return None;
        }
        let test = Neighbor { offset, same_block };
        if self.neighbor.is_some_and(|old| old != test) {
            return None;
        }
        self.neighbor = Some(test);
        Some(Int(i32::from(self.arm)))
    }
    pub(super) fn call(&mut self, target: &Field, args: Vec<Value>) -> Option<Value> {
        let (owner, name, desc) = target;
        let (class, op) = (owner.as_str(), name.as_str());
        let a = args.as_slice();
        if class == SETTINGS {
            // Settings is a mutable Java builder. A fluent call followed by
            // POP still mutates the value in the caller's local variable.
            if let [Value::Config(settings), ..] = a {
                if self.querying {
                    return None;
                }
                let mut s = settings.try_borrow_mut().ok()?;
                match op {
                    "method_9634" => {
                        s.collision = Some(false);
                        s.occludes = Some(false);
                    }
                    "method_22488" => s.occludes = Some(false),
                    "method_9631" => {
                        s.light = match a.get(1)? {
                            Lit(_) => a[1].clone(),
                            Function(f)
                                if f.1.iter().all(|v| {
                                    matches!(
                                        v,
                                        Int(_)
                                            | Real(_)
                                            | Enum(..)
                                            | Property(_)
                                            | This
                                            | Block(_)
                                            | Unknown
                                    )
                                }) =>
                            {
                                a[1].clone()
                            }
                            _ => Unknown,
                        }
                    }
                    _ => (),
                }
                return desc
                    .ends_with(")Lnet/minecraft/class_4970$class_2251;")
                    .then(|| Value::Config(settings.clone()));
            }
            let s = match (op, a) {
                ("method_9637", []) => super::Settings {
                    collision: Some(true),
                    occludes: Some(true),
                    light: Int(0),
                },
                ("method_9630" | "method_55226", [Block(field)]) => {
                    if let Some(seed) = self
                        .scan
                        .behavior
                        .blocks
                        .get(field)
                        .and_then(Option::as_ref)
                    {
                        if self.depth >= 8 || self.fuel == 0 {
                            return None;
                        }
                        let mut base = Eval::new(self.scan, seed, self.fuel);
                        base.depth = self.depth + 1;
                        base.prepare();
                        self.fuel = base.fuel;
                        base.settings
                    } else {
                        super::Settings::vanilla(field).unwrap_or_default()
                    }
                }
                // Even when the source is unknown, later setters are evidence.
                ("method_9630" | "method_55226", [_]) => super::Settings::default(),
                _ => return None,
            };
            return Some(Value::Config(Rc::new(RefCell::new(s))));
        }
        if class == "net/minecraft/class_2246" && op == "method_26107" {
            return Some(Lit(a.first()?.integer()?));
        }
        if op == "<init>" && matches!(a.first(), Some(This)) {
            if self.querying {
                return None;
            }
            if class == "net/minecraft/class_1747" {
                if let Some(Block(key)) = a.get(1) {
                    let id = abi()
                        .base
                        .get(key.as_str())
                        .map(|(name, _, _)| format!("minecraft:{name}"))
                        .unwrap_or_else(|| key.clone());
                    self.item = Some(id.clone());
                    return Some(Block(id));
                }
                return None;
            }
            if vanilla().classes.contains_key(class) {
                if let Some(Value::Config(s)) = a.iter().find(|v| matches!(v, Value::Config(_))) {
                    self.settings = s.try_borrow().ok()?.clone();
                }
                if matches!(
                    class,
                    "net/minecraft/class_2482"
                        | "net/minecraft/class_2510"
                        | "net/minecraft/class_2533"
                ) {
                    self.defaults.insert("waterlogged".into(), "false".into());
                }
                if class == "net/minecraft/class_2482" {
                    self.defaults.insert("type".into(), "bottom".into());
                }
                if matches!(
                    class,
                    "net/minecraft/class_2510" | "net/minecraft/class_2533"
                ) {
                    self.defaults.insert("half".into(), "bottom".into());
                    self.defaults.insert("facing".into(), "north".into());
                    if class == "net/minecraft/class_2510" {
                        self.defaults.insert("shape".into(), "straight".into());
                    } else {
                        self.defaults.insert("open".into(), "false".into());
                        self.defaults.insert("powered".into(), "false".into());
                    }
                }
                // Constructors of other vanilla families can choose non-first
                // property values. Keep only explicit writes by the subclass.
                if !matches!(
                    class,
                    BLOCK
                        | "net/minecraft/class_2482"
                        | "net/minecraft/class_2510"
                        | "net/minecraft/class_2533"
                ) {
                    self.defaults_known = false;
                }
                return Some(Unknown);
            }
        }
        if class == "net/minecraft/class_259" {
            return match (op, a) {
                ("method_1073", []) => Some(Value::shape(vec![])),
                ("method_1077", []) => Some(Value::shape(geometry::full())),
                ("method_1081" | "method_31943", _) => geometry::cuboid(a, 1.),
                ("method_1084", [Shape(x), Shape(y)]) => {
                    Some(Value::shape(geometry::combine(x, y, "field_1366")?))
                }
                ("method_1072" | "method_1082", [Shape(x), Shape(y), Operation(join)]) => {
                    Some(Value::shape(geometry::combine(x, y, join)?))
                }
                ("method_17786", [Shape(first), Array(i)]) => {
                    let mut out = (**first).clone();
                    for part in self.arrays.get(*i)? {
                        let Shape(boxes) = part else {
                            return None;
                        };
                        out = geometry::combine(&out, boxes, "field_1366")?;
                    }
                    Some(Value::shape(out))
                }
                _ => None,
            };
        }
        if class == SHAPE {
            if let [Shape(boxes), x, y, z] = a {
                if op == "method_1096" {
                    let mut out = (**boxes).clone();
                    for b in &mut out {
                        for (i, offset) in [x, y, z].iter().enumerate() {
                            b[i] += offset.number()?;
                            b[i + 3] += offset.number()?;
                        }
                    }
                    return geometry::bounded(&out).then(|| Value::shape(out));
                }
            }
            if op == "method_1097" {
                return a.first().cloned();
            }
        }
        if op == "method_9541"
            && desc == "(DDDDDD)Lnet/minecraft/class_265;"
            && self.scan.block_class(class)
        {
            return geometry::cuboid(a, 16.);
        }
        if class == DIRECTION {
            if let [Enum(_, Some(i))] = a {
                match op {
                    "method_10153" => return direction(*i ^ 1),
                    "method_10170" if *i >= 2 => return direction(*[0, 1, 5, 4, 2, 3].get(*i)?),
                    "method_10160" if *i >= 2 => return direction(*[0, 1, 4, 5, 3, 2].get(*i)?),
                    _ => (),
                }
            }
        }
        match (op, a) {
            ("method_9564", [This]) => return Some(DefaultState(self.defaults.clone())),
            ("method_11664", [_]) if class == "net/minecraft/class_2689" => {
                return Some(DefaultState(self.defaults.clone()))
            }
            ("method_9590", [This, _]) if self.querying => return None,
            ("method_9590", [This, DefaultState(s)]) => {
                self.defaults = s.clone();
                return Some(Unknown);
            }
            ("method_9590", [This, _]) => {
                self.defaults_known = false;
                self.defaults.clear();
                return None;
            }
            ("method_11657", [DefaultState(s), Property(k), v]) => {
                let mut out = s.clone();
                if out.len() >= 16 {
                    return None;
                }
                out.insert(k.clone(), v.serialized()?);
                return Some(DefaultState(out));
            }
            ("method_11654", [Value::State, Property(k)]) => {
                return Some(scalar(self.state.get(k)?))
            }
            ("method_26218", [Value::State, World, Position([0, 0, 0])]) if self.depth < 10 => {
                return self.channel("method_9530")
            }
            ("method_8320", [World, Position(p)]) => return Some(Adjacent(*p)),
            ("method_26215", [Adjacent(p)]) => return self.neighbor_test(*p, false),
            ("method_27852", [Adjacent(p), This]) => return self.neighbor_test(*p, true),
            ("method_26204", [Value::State]) => return Some(This),
            ("equals", [x, y]) => return Some(Int(i32::from(x.eq_known(y)?))),
            ("ordinal", [Enum(s, ord)]) => {
                let i = self
                    .scan
                    .enums
                    .get(class)
                    .and_then(Option::as_ref)
                    .and_then(|names| names.iter().position(|n| n == s))
                    .or(*ord)?;
                return Some(Int(i as i32));
            }
            ("get", [Block(_)]) => return a.first().cloned(),
            ("get", [Function(f)]) => return self.invoke_function(f, vec![]),
            ("valueOf" | "intValue" | "booleanValue" | "floatValue" | "doubleValue", [v])
                if class.starts_with("java/lang/") =>
            {
                return Some(v.clone())
            }
            ("min" | "max", [Int(x), Int(y)]) if class == "java/lang/Math" => {
                return Some(Int(if op == "min" { *x.min(y) } else { *x.max(y) }))
            }
            (_, [Position([0, 0, 0]), ..]) if class == "net/minecraft/class_2338" => {
                let i = if let ("method_10093", [_, Enum(_, Some(i))]) = (op, a) {
                    *i
                } else {
                    [
                        "method_10074",
                        "method_10084",
                        "method_10095",
                        "method_10072",
                        "method_10067",
                        "method_10078",
                    ]
                    .iter()
                    .position(|n| *n == op)?
                };
                return Some(Position(*OFFSETS.get(i)?));
            }
            _ => (),
        }
        if class.starts_with("java/") || class.starts_with("net/minecraft/") {
            return None;
        }
        self.run(target, args, None)
    }

    pub(super) fn run(
        &mut self,
        key: &Field,
        args: Vec<Value>,
        stop: Option<(usize, usize)>,
    ) -> Option<Value> {
        if self.depth >= 12 || self.fuel == 0 {
            return None;
        }
        self.depth += 1;
        let value = self.frame(key, args, stop);
        self.depth -= 1;
        value
    }
    fn frame(
        &mut self,
        key: &Field,
        args: Vec<Value>,
        stop: Option<(usize, usize)>,
    ) -> Option<Value> {
        let scan = self.scan;
        let p = scan.behavior.classes.get(&key.0)?.as_ref()?;
        let c = &p.class;
        let n = c
            .methods
            .iter()
            .position(|m| m.name == key.1 && m.descriptor == key.2)?;
        let m = &c.methods[n];
        let b = p.body(n)?;
        if b.locals > 128 || b.stack > 192 || key.2.len() > 1024 {
            return None;
        }
        let mut locals = vec![Unknown; b.locals];
        let mut slot = 0;
        let mut types = cf::descriptor_types(&key.2);
        types.pop()?;
        if m.access & 8 == 0 {
            types.insert(0, "this".into());
        }
        if stop.is_none() && types.len() != args.len() {
            return None;
        }
        for (v, t) in args.into_iter().zip(types) {
            *locals.get_mut(slot)? = v;
            slot += if t == "J" || t == "D" { 2 } else { 1 };
        }
        // Isolate the producer of one assignment in a long registration
        // method. Do not evaluate all preceding registrations for each block.
        let mut pc = if let Some((end, _)) = stop {
            b.ops
                .get(..end)?
                .iter()
                .rposition(|op| op.code == 0xb3)
                .map_or(0, |i| i + 1)
        } else {
            0
        };
        let mut stack: Vec<Value> = vec![];
        let mut steps = 0;
        while self.fuel > 0 && steps < 4096 {
            self.fuel -= 1;
            steps += 1;
            if stack.len() > 192 {
                return None;
            }
            let op = *b.ops.get(pc)?;
            let i = op.arg as usize;
            let cp = &c.constants;
            let here = pc;
            pc += 1;
            match op.code {
                0x00 => (),
                0x01 | 0x09 | 0x0a => stack.push(Unknown),
                0x02..=0x08 => stack.push(Int(i32::from(op.code) - 3)),
                0x0b..=0x0d => stack.push(Real(f64::from(op.code - 0x0b))),
                0x0e..=0x0f => stack.push(Real(f64::from(op.code - 0x0e))),
                0x10 | 0x11 => stack.push(Int(op.arg)),
                0x12..=0x14 => stack.push(constant(c, i)),
                0x15..=0x19 => stack.push(locals.get(i)?.clone()),
                0x36..=0x3a => *locals.get_mut(i)? = stack.pop()?,
                0x2e | 0x32 => {
                    let at = stack.pop()?.integer()? as usize;
                    let value = match stack.pop()? {
                        Array(index) => self.arrays.get(index)?.get(at)?.clone(),
                        Switch(values) if op.code == 0x2e => values.get(at)?.clone(),
                        _ => return None,
                    };
                    stack.push(value);
                }
                0x4f | 0x53 => {
                    let value = stack.pop()?;
                    let at = stack.pop()?.integer()? as usize;
                    let Array(index) = stack.pop()? else {
                        return None;
                    };
                    if self.querying && index < self.frozen_arrays {
                        return None;
                    }
                    *self.arrays.get_mut(index)?.get_mut(at)? = value;
                }
                0x57 => {
                    stack.pop()?;
                }
                0x59 => stack.push(stack.last()?.clone()),
                0x5f => {
                    let x = stack.pop()?;
                    let y = stack.pop()?;
                    stack.extend([x, y]);
                }
                0x60..=0x73 | 0x78..=0x83 => {
                    let y = stack.pop()?;
                    let x = stack.pop()?;
                    stack.push(arithmetic(op.code, &x, &y).unwrap_or_default());
                }
                0x74..=0x77 => {
                    let v = stack.pop()?;
                    stack.push(match v {
                        Int(x) => Int(x.wrapping_neg()),
                        Real(x) => Real(-x),
                        _ => Unknown,
                    });
                }
                0x84 => {
                    let v = locals.get_mut(i)?;
                    *v = Int(v.integer()?.wrapping_add(i32::from(op.extra)));
                }
                0x86 | 0x87 | 0x8d | 0x90 => {
                    let v = stack.pop()?.number()?;
                    stack.push(Real(if matches!(op.code, 0x86 | 0x90) {
                        f64::from(v as f32)
                    } else {
                        v
                    }));
                }
                0x8b | 0x8e => {
                    let v = stack.pop()?.number()?;
                    stack.push(Int(v as i32));
                }
                0x99..=0x9e => {
                    let x = stack.pop()?.integer();
                    if self.branch(x.map(|x| {
                        [x == 0, x != 0, x < 0, x >= 0, x > 0, x <= 0][usize::from(op.code - 0x99)]
                    }))? {
                        pc = i;
                    }
                }
                0x9f..=0xa4 => {
                    let y = stack.pop()?.integer();
                    let x = stack.pop()?.integer();
                    if self.branch(x.zip(y).map(|(x, y)| {
                        [x == y, x != y, x < y, x >= y, x > y, x <= y][usize::from(op.code - 0x9f)]
                    }))? {
                        pc = i;
                    }
                }
                0xa5 | 0xa6 => {
                    let y = stack.pop()?;
                    let x = stack.pop()?;
                    if self.branch(x.eq_known(&y))? == (op.code == 0xa5) {
                        pc = i;
                    }
                }
                0xa7 => pc = i,
                0xaa | 0xab => {
                    let k = stack.pop()?.integer()?;
                    pc = b
                        .cases
                        .get(op.extra as usize)?
                        .iter()
                        .find(|(v, _)| *v == k)
                        .map_or(i, |v| v.1);
                }
                0xac..=0xb0 => return if stop.is_none() { stack.pop() } else { None },
                0xb1 => return stop.is_none().then_some(Unknown),
                0xb2 => {
                    let f = cf::field_ref(cp, i)?;
                    stack.push(self.static_field(f).unwrap_or_default());
                }
                0xb3 => {
                    let v = stack.pop()?;
                    if stop == Some((here, 0)) {
                        return Some(v);
                    }
                    return None;
                }
                0xb4 => {
                    let f = cf::field_ref(cp, i)?;
                    let obj = stack.pop()?;
                    stack.push(if matches!(obj, This) {
                        self.fields.get(&f).cloned().unwrap_or_default()
                    } else {
                        Unknown
                    });
                }
                0xb5 => {
                    let v = stack.pop()?;
                    if !matches!(stack.pop()?, This)
                        || m.name != "<init>"
                        || self.fields.len() >= 64
                    {
                        return None;
                    }
                    self.fields.insert(cf::field_ref(cp, i)?, v);
                }
                0xb6..=0xb9 => {
                    let target = cf::method_ref(cp, i)?;
                    if target.2.len() > 1024 {
                        return None;
                    }
                    let mut signature = cf::descriptor_types(&target.2);
                    let result = signature.pop()?;
                    if signature.len() > 64 {
                        return None;
                    }
                    let mut args = stack.split_off(stack.len().checked_sub(signature.len())?);
                    if let Some((end, pos)) = stop {
                        if end == here {
                            return args.get(pos).cloned();
                        }
                    }
                    if op.code != 0xb8 {
                        let object = stack.pop()?;
                        if target.1 == "<init>" && matches!(&object,Alloc(s) if *s==target.0) {
                            if matches!(stack.last(),Some(Alloc(s)) if *s==target.0) {
                                *stack.last_mut()? = Made(Rc::new((target, args)));
                            }
                            continue;
                        }
                        args.insert(0, object);
                    }
                    let value = if op.code == 0xb7
                        && self.querying
                        && matches!(
                            args.as_slice(),
                            [This, Value::State, World, Position([0, 0, 0])]
                                | [This, Value::State, World, Position([0, 0, 0]), _]
                        )
                        && matches!(
                            target.1.as_str(),
                            "method_9530"
                                | "method_9549"
                                | "method_9571"
                                | "method_9584"
                                | "method_25959"
                                | "method_9505"
                                | "method_9579"
                        )
                        && self.scan.block_class(&target.0)
                    {
                        self.channel_from(&target.0, &target.1)
                    } else {
                        self.call(&target, args)
                    };
                    if value.is_none() && target.1 == "<init>" {
                        self.defaults_known = false;
                    }
                    if result != "V" {
                        stack.push(value.unwrap_or_default());
                    }
                }
                0xba => {
                    let v = indy(c, i, &mut stack)?;
                    stack.push(v);
                }
                0xbb => stack.push(Alloc(cf::class_name(cp, i))),
                0xbc | 0xbd => {
                    let n = stack.pop()?.integer()?;
                    if !(0..=256).contains(&n) {
                        return None;
                    }
                    stack.push(self.array(vec![Unknown; n as usize])?);
                }
                0xbe => {
                    let Array(index) = stack.pop()? else {
                        return None;
                    };
                    stack.push(Int(self.arrays.get(index)?.len() as i32));
                }
                0xc0 => (),
                _ => return None,
            }
        }
        self.budget_hit = true;
        None
    }
}

fn arithmetic(op: u8, x: &Value, y: &Value) -> Option<Value> {
    if let (Int(a), Int(b)) = (x, y) {
        return Some(Int(match op {
            0x60 => a.wrapping_add(*b),
            0x64 => a.wrapping_sub(*b),
            0x68 => a.wrapping_mul(*b),
            0x6c => a.checked_div(*b)?,
            0x70 => a.checked_rem(*b)?,
            0x78 => a.wrapping_shl(*b as u32),
            0x7a => a.wrapping_shr(*b as u32),
            0x7c => (*a as u32).wrapping_shr(*b as u32) as i32,
            0x7e => a & b,
            0x80 => a | b,
            0x82 => a ^ b,
            _ => return None,
        }));
    }
    let (a, b) = (x.number()?, y.number()?);
    let value = match op {
        0x62 | 0x63 => a + b,
        0x66 | 0x67 => a - b,
        0x6a | 0x6b => a * b,
        0x6e | 0x6f => a / b,
        0x72 | 0x73 => a % b,
        _ => return None,
    };
    value.is_finite().then_some(Real(if op % 2 == 0 {
        f64::from(value as f32)
    } else {
        value
    }))
}
