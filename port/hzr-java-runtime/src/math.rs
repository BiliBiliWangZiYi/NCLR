use crate::{
    Result,
    Value::{self, *},
    Vm,
};

pub(crate) fn arithmetic(vm: &mut Vm, op: u8, a: Value, b: Value) -> Result<Value> {
    macro_rules! integral {
        ($l:expr,$r:expr,$kind:ident) => {{
            let (l, r) = ($l?, $r?);
            $kind(match (op - 0x60) / 4 {
                0 => l.wrapping_add(r),
                1 => l.wrapping_sub(r),
                2 => l.wrapping_mul(r),
                3 | 4 if r == 0 => return Err(vm.exception("java/lang/ArithmeticException")),
                3 => l.wrapping_div(r),
                _ => l.wrapping_rem(r),
            })
        }};
    }
    macro_rules! floating {
        ($l:expr,$r:expr,$kind:ident) => {{
            let (l, r) = ($l?, $r?);
            $kind(match (op - 0x60) / 4 {
                0 => l + r,
                1 => l - r,
                2 => l * r,
                3 => l / r,
                _ => l % r,
            })
        }};
    }
    let cmp = |o: Option<std::cmp::Ordering>| {
        I(
            o.map_or(if op == 0x95 || op == 0x97 { -1 } else { 1 }, |ord| {
                ord as i32
            }),
        )
    };
    Ok(match op {
        0x60..=0x73 => match op % 4 {
            0 => integral!(a.int(), b.int(), I),
            1 => integral!(a.long(), b.long(), J),
            2 => floating!(a.float(), b.float(), F),
            _ => floating!(a.double(), b.double(), D),
        },
        0x74 => I(a.int()?.wrapping_neg()),
        0x75 => J(a.long()?.wrapping_neg()),
        0x76 => F(-a.float()?),
        0x77 => D(-a.double()?),
        0x78 => I(a.int()?.wrapping_shl(b.int()? as u32)),
        0x79 => J(a.long()?.wrapping_shl(b.int()? as u32)),
        0x7a => I(a.int()?.wrapping_shr(b.int()? as u32)),
        0x7b => J(a.long()?.wrapping_shr(b.int()? as u32)),
        0x7c => I((a.int()? as u32).wrapping_shr(b.int()? as u32) as i32),
        0x7d => J((a.long()? as u64).wrapping_shr(b.int()? as u32) as i64),
        0x7e => I(a.int()? & b.int()?),
        0x7f => J(a.long()? & b.long()?),
        0x80 => I(a.int()? | b.int()?),
        0x81 => J(a.long()? | b.long()?),
        0x82 => I(a.int()? ^ b.int()?),
        0x83 => J(a.long()? ^ b.long()?),
        0x85 => J(a.int()?.into()),
        0x86 => F(a.int()? as f32),
        0x87 => D(a.int()?.into()),
        0x88 => I(a.long()? as i32),
        0x89 => F(a.long()? as f32),
        0x8a => D(a.long()? as f64),
        0x8b => I(a.float()? as i32),
        0x8c => J(a.float()? as i64),
        0x8d => D(a.float()?.into()),
        0x8e => I(a.double()? as i32),
        0x8f => J(a.double()? as i64),
        0x90 => F(a.double()? as f32),
        0x91 => I(a.int()? as i8 as i32),
        0x92 => I(a.int()? as u16 as i32),
        0x93 => I(a.int()? as i16 as i32),
        0x94 => cmp(a.long()?.partial_cmp(&b.long()?)),
        0x95 | 0x96 => cmp(a.float()?.partial_cmp(&b.float()?)),
        0x97 | 0x98 => cmp(a.double()?.partial_cmp(&b.double()?)),
        _ => return Err("bad arithmetic".into()),
    })
}

pub(crate) fn compare(code: u8, l: Value, r: Value) -> Result<bool> {
    if matches!(code, 0xa5 | 0xa6 | 0xc6 | 0xc7) {
        if !matches!(l, Null | Ref(_)) || !matches!(r, Null | Ref(_)) {
            return Err("invalid reference comparison".into());
        }
        return Ok((l == r) == matches!(code, 0xa5 | 0xc6));
    }
    let (a, b) = (l.int()?, r.int()?);
    Ok(match (code - 0x99) % 6 {
        0 => a == b,
        1 => a != b,
        2 => a < b,
        3 => a >= b,
        4 => a > b,
        _ => a <= b,
    })
}

/// dup*, pop* and swap operate on words, not on Rust values.
pub(crate) fn shuffle(stack: &mut Vec<Value>, code: u8) -> Result<()> {
    fn start(s: &[Value], mut words: usize) -> Result<usize> {
        let mut i = s.len();
        while words > 0 {
            i = i.checked_sub(1).ok_or("stack underflow")?;
            words = words.checked_sub(s[i].width()).ok_or("split wide value")?;
        }
        Ok(i)
    }
    if code == 0x5f {
        let a = start(stack, 1)?;
        let b = start(&stack[..a], 1)?;
        stack.swap(a, b);
        return Ok(());
    }
    let top = start(
        stack,
        match code {
            0x58 | 0x5c..=0x5e => 2,
            _ => 1,
        },
    )?;
    if code <= 0x58 {
        stack.truncate(top);
        return Ok(());
    }
    let pos = start(&stack[..top], ((code - 0x59) % 3).into())?;
    let end = stack.len();
    stack.extend_from_within(top..);
    stack[pos..].rotate_right(end - top);
    Ok(())
}
