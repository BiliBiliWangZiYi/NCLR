//! A bounded abstract interpreter. Only constants, inventory provenance
//! and the order of calls on this menu survive analysis. An unknown branch
//! controlling layout, overflow or a second incompatible constructor aborts.
use super::*;

#[derive(Clone, Debug, Eq, PartialEq)]
enum Value {
    Unknown,
    This,
    Player,
    Int(i32),
    Field(Field),
    New(usize),
    Slot {
        player: bool,
        index: usize,
        xy: [u16; 2],
    },
}
impl Value {
    fn num(&self) -> Option<i32> {
        if let Value::Int(n) = self {
            Some(*n)
        } else {
            None
        }
    }
}

#[derive(Default)]
struct Machine {
    field: Option<Field>,
    positions: Vec<(bool, usize, [u16; 2])>,
    fields: BTreeMap<Field, Value>,
    steps: usize,
}

#[derive(PartialEq)]
pub(super) struct Layout {
    pub field: Field,
    pub inventory: [u16; 2],
    pub slots: Vec<[u16; 2]>,
    pub steps: usize,
}

fn arithmetic(op: u8, a: i32, b: i32) -> Option<i32> {
    Some(match op {
        0x60 => a.checked_add(b)?,
        0x64 => a.checked_sub(b)?,
        0x68 => a.checked_mul(b)?,
        0x6c => a.checked_div(b)?,
        0x70 => a.checked_rem(b)?,
        0x78 => a.wrapping_shl((b & 31) as u32),
        0x7a => a.wrapping_shr((b & 31) as u32),
        0x7c => ((a as u32) >> (b & 31)) as i32,
        0x7e => a & b,
        0x80 => a | b,
        0x82 => a ^ b,
        _ => return None,
    })
}
fn kind(desc: &str) -> Option<&str> {
    desc.strip_prefix('L')?.strip_suffix(';')
}
fn classify_slot(
    classes: &Index,
    owner: &str,
    desc: &str,
    args: &[Value],
    depth: u8,
) -> Option<Value> {
    if depth > 8 {
        return None;
    }
    // Walk custom slot super-calls including compiler-inserted outer
    // references. Do not assume the final three constructor arguments are x/y.
    if SLOT.contains(&owner) {
        let types = cf::descriptor_types(desc);
        if types.len() != 5
            || types[1..] != ["I", "I", "I", "V"]
            || !matches!(
                types[0].as_str(),
                "Lnet/minecraft/class_1263;" | "Lnet/minecraft/world/Container;"
            )
        {
            return None;
        }
        let [container, slot, x, y] = args else {
            return None;
        };
        return Some(Value::Slot {
            player: *container == Value::Player,
            index: usize::try_from(slot.num()?).ok().filter(|&v| v < 65536)?,
            xy: [u16::try_from(x.num()?).ok()?, u16::try_from(y.num()?).ok()?],
        });
    }
    let class = classes.get(owner)?;
    let method_body = class
        .methods
        .iter()
        .find(|m| m.name == "<init>" && m.descriptor == desc)?;
    let mut local = vec![Value::This];
    local.extend_from_slice(args);
    let mut stack = vec![];
    for op in ops(method_body)?.into_iter().take(128) {
        if let Some(n) = integer(class, op) {
            stack.push(Value::Int(n));
            continue;
        }
        match op.code {
            0x01 | 0xb2 => stack.push(Value::Unknown),
            0x15 | 0x19 => stack.push(local.get(op.arg as usize)?.clone()),
            0xb5 => {
                stack.pop()?;
                stack.pop()?;
            }
            0xb4 => {
                stack.pop()?;
                stack.push(Value::Unknown);
            }
            0x60 | 0x64 | 0x68 => {
                let b = stack.pop()?.num()?;
                let a = stack.pop()?.num()?;
                stack.push(Value::Int(arithmetic(op.code, a, b)?))
            }
            0xb6..=0xb9 => {
                let (ty, name, sig) = method(class, op)?;
                let mut types = cf::descriptor_types(&sig);
                let ret = types.pop()?;
                let values = stack.split_off(stack.len().checked_sub(types.len())?);
                if op.code != 0xb8
                    && stack.pop()? == Value::This
                    && name == "<init>"
                    && (ty == class.super_name || ty == class.name)
                {
                    return classify_slot(classes, &ty, &sig, &values, depth + 1);
                }
                if ret != "V" {
                    stack.push(Value::Unknown)
                }
            }
            0xc0 => (),
            _ => return None,
        }
    }
    None
}

impl Machine {
    fn run(
        &mut self,
        classes: &Index,
        c: &ClassFile,
        m: &Member,
        args: Vec<Value>,
        depth: u8,
    ) -> Option<Value> {
        if depth > 8 || m.descriptor.len() > 1024 {
            return None;
        }
        let body = flow::decode(m.code.as_ref()?, &[]).ok()?;
        let mut local = vec![Value::Unknown; body.locals];
        if args.len() > local.len() {
            return None;
        }
        local[..args.len()].clone_from_slice(&args);
        let mut stack: Vec<Value> = vec![];
        let mut pc = 0;
        loop {
            if self.steps >= 16384 || stack.len() > body.stack || self.positions.len() > 292 {
                return None;
            }
            self.steps += 1;
            let op = *body.ops.get(pc)?;
            pc += 1;
            let n = op.arg as usize;
            if let Some(i) = integer(c, op) {
                stack.push(Value::Int(i));
                continue;
            }
            match op.code {
                0 | 0xc0 => (),
                0x01 | 0x0b..=0x0d | 0x12 | 0x13 => stack.push(Value::Unknown),
                0x15 | 0x17 | 0x19 => stack.push(local.get(n)?.clone()),
                0x36 | 0x38 | 0x3a => *local.get_mut(n)? = stack.pop()?,
                0x57 => {
                    stack.pop()?;
                }
                0x59 => stack.push(stack.last()?.clone()),
                0x5f => {
                    let len = stack.len();
                    if len < 2 {
                        return None;
                    }
                    stack.swap(len - 1, len - 2)
                }
                0x60 | 0x64 | 0x68 | 0x6c | 0x70 | 0x78 | 0x7a | 0x7c | 0x7e | 0x80 | 0x82 => {
                    let b = stack.pop()?.num()?;
                    let a = stack.pop()?.num()?;
                    stack.push(Value::Int(arithmetic(op.code, a, b)?));
                }
                0x74 => {
                    let a = stack.pop()?.num()?;
                    stack.push(Value::Int(a.checked_neg()?));
                }
                0x84 => {
                    *local.get_mut(n)? =
                        Value::Int(local.get(n)?.num()?.checked_add(op.extra.into())?)
                }
                0x99..=0xa4 => {
                    let b = if op.code >= 0x9f {
                        stack.pop()?.num()?
                    } else {
                        0
                    };
                    let a = stack.pop()?.num()?;
                    let pass = match (op.code - 0x99) % 6 {
                        0 => a == b,
                        1 => a != b,
                        2 => a < b,
                        3 => a >= b,
                        4 => a > b,
                        _ => a <= b,
                    };
                    if pass {
                        pc = n
                    }
                }
                0xa7 | 0xc8 => pc = n,
                0xaa | 0xab => {
                    let v = stack.pop()?.num()?;
                    let cases = body.cases.get(op.extra as usize)?;
                    pc = cases
                        .binary_search_by_key(&v, |(k, _)| *k)
                        .map_or(n, |i| cases[i].1);
                }
                0xac | 0xb0 => return stack.pop(),
                0xb1 => return Some(Value::Unknown),
                0xb2 => stack.push(Value::Field(field(c, op)?)),
                0xb4 => {
                    let src = stack.pop()?;
                    let key = field(c, op)?;
                    stack.push(if src == Value::This {
                        self.fields.get(&key).cloned().unwrap_or(Value::Unknown)
                    } else {
                        Value::Unknown
                    });
                }
                0xb5 => {
                    let value = stack.pop()?;
                    if stack.pop()? == Value::This {
                        self.fields.insert(field(c, op)?, value);
                    }
                }
                0xbb => stack.push(Value::New(self.steps)),
                0xb6..=0xb9 => {
                    let key = method(c, op)?;
                    let (owner, name, sig) = (&key.0, &key.1, &key.2);
                    if sig.len() > 1024 {
                        return None;
                    }
                    let mut types = cf::descriptor_types(sig);
                    let ret = types.pop()?;
                    if types.iter().any(|s| matches!(s.as_str(), "D" | "J")) {
                        return None;
                    }
                    let mut params = stack.split_off(stack.len().checked_sub(types.len())?);
                    let receiver = if op.code == 0xb8 {
                        Value::Unknown
                    } else {
                        stack.pop()?
                    };
                    let mut value = Value::Unknown;
                    if name == "<init>"
                        && matches!(receiver, Value::New(_))
                        && extends(classes, owner, SLOT)
                    {
                        let slot = classify_slot(classes, owner, sig, &params, 0)?;
                        for v in stack.iter_mut().chain(&mut local) {
                            if *v == receiver {
                                *v = slot.clone()
                            }
                        }
                    } else if receiver == Value::This
                        && name == "<init>"
                        && MENU.contains(&owner.as_str())
                    {
                        if !MENU_TYPE.contains(&types.first()?.as_str()) {
                            return None;
                        }
                        let Value::Field(id) = params.first()? else {
                            return None;
                        };
                        if self.field.replace(id.clone()).is_some() {
                            return None;
                        }
                    } else if receiver == Value::This
                        && matches!(name.as_str(), "addSlot" | "method_7621")
                        && types.len() == 1
                        && SLOT.contains(&kind(&types[0])?)
                        && ret == types[0]
                    {
                        let Value::Slot { player, index, xy } = params[0] else {
                            return None;
                        };
                        self.positions.push((player, index, xy));
                        value = params[0].clone();
                    } else if receiver == Value::This
                        && name == "addStandardInventorySlots"
                        && params.len() == 3
                        && params[0] == Value::Player
                    {
                        let x = u16::try_from(params[1].num()?).ok()?;
                        let y = u16::try_from(params[2].num()?).ok()?;
                        for i in (9..36).chain(0..9) {
                            self.positions.push((
                                true,
                                i,
                                [
                                    x.checked_add((i % 9) as u16 * 18)?,
                                    y.checked_add(if i < 9 {
                                        58
                                    } else {
                                        (i / 9 - 1) as u16 * 18
                                    })?,
                                ],
                            ));
                        }
                    } else if receiver == Value::This
                        && classes.contains_key(owner)
                        && extends(classes, owner, MENU)
                    {
                        if let Some((class, target)) = member(classes, &key) {
                            params.insert(0, Value::This);
                            value = self.run(classes, class, target, params, depth + 1)?;
                        } else if name == "<init>" {
                            return None;
                        }
                    } else if name == "get"
                        && params.is_empty()
                        && matches!(receiver, Value::Field(_))
                    {
                        value = receiver;
                    } else if op.code == 0xb8 && params.iter().any(|v| *v == Value::This) {
                        let (class, target) = member(classes, &key)?;
                        value = self.run(classes, class, target, params, depth + 1)?;
                    } else if params.iter().any(|v| *v == Value::This) {
                        return None;
                    }
                    if ret != "V" {
                        stack.push(value)
                    }
                }
                _ => return None,
            }
        }
    }
    fn complete(self) -> Option<Layout> {
        let count = self.positions.len().checked_sub(36)?;
        if !(1..=256).contains(&count) || self.positions[..count].iter().any(|v| v.0) {
            return None;
        }
        let inventory = self.positions[count].2;
        for ((player, index, [x, y]), i) in self.positions[count..].iter().zip((9..36).chain(0..9))
        {
            if !player
                || *index != i
                || x.checked_sub(inventory[0])? != (i % 9) as u16 * 18
                || y.checked_sub(inventory[1])? != if i < 9 { 58 } else { (i / 9 - 1) as u16 * 18 }
            {
                return None;
            }
        }
        Some(Layout {
            field: self.field?,
            slots: self.positions[..count].iter().map(|v| v.2).collect(),
            inventory,
            steps: self.steps,
        })
    }
}

pub(super) fn extract(classes: &Index, c: &ClassFile) -> Option<Layout> {
    let mut result: Option<Layout> = None;
    for m in c.methods.iter().filter(|m| m.name == "<init>").take(16) {
        let mut args = vec![Value::This];
        for ty in cf::descriptor_types(&m.descriptor) {
            if ty == "V" {
                break;
            }
            args.push(if PLAYER.contains(&ty.as_str()) {
                Value::Player
            } else {
                Value::Unknown
            });
            if ty == "D" || ty == "J" {
                args.push(Value::Unknown)
            }
        }
        if !args.contains(&Value::Player) {
            continue;
        }
        let mut machine = Machine::default();
        if machine.run(classes, c, m, args, 0).is_none() {
            return None;
        }
        let candidate = machine.complete()?;
        if let Some(prev) = &result {
            if prev.inventory != candidate.inventory
                || prev.field != candidate.field
                || prev.slots != candidate.slots
            {
                return None;
            }
        }
        result = Some(candidate);
    }
    result
}
