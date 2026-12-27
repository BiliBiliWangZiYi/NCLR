//! The codec graph comes from the local registration. Complex registry values
//! are delegated to the connection's existing protocol reader.
use super::*;
const MAX_VALUES: usize = 4096;
const MAX_DEPTH: u8 = 16;
const MAX_PACKET: usize = 1 << 20;
const MAX_OUT: usize = 32767;

pub trait NativeWire {
    fn block_snapshot(
        &self,
        _vm: &mut Vm,
        _pos: [i32; 3],
    ) -> Result<Option<(String, String, Value)>> {
        Ok(None)
    }
    fn read(&self, _vm: &mut Vm, _host: &mut Host, kind: &str, _src: &mut &[u8]) -> Result<Value> {
        Err(Error::new(format!("unsupported stream codec {kind}")))
    }
    fn write(&self, _vm: &Vm, kind: &str, _value: Value, _out: &mut Vec<u8>) -> Result<()> {
        Err(Error::new(format!("unsupported output codec {kind}")))
    }
}
impl NativeWire for () {}

fn take<const N: usize>(src: &mut &[u8]) -> Result<[u8; N]> {
    let (bytes, rest) = src.split_first_chunk::<N>().ok_or("truncated stream")?;
    *src = rest;
    Ok(*bytes)
}
fn variable(src: &mut &[u8], bits: u32) -> Result<u64> {
    let mut n = 0;
    for i in (0..bits).step_by(7) {
        let [b] = take(src)?;
        if i + 7 >= bits && (b as u32) >= (1 << (bits - i)) {
            return Err("varint overflow".into());
        }
        n |= u64::from(b & 127) << i;
        if b & 128 == 0 {
            return Ok(n);
        }
    }
    Err("varint length".into())
}
fn var(out: &mut Vec<u8>, mut n: u64) {
    while n >= 128 {
        out.push(n as u8 | 128);
        n >>= 7;
    }
    out.push(n as u8);
}
fn utf_limit(kind: &str) -> Result<usize> {
    match kind {
        "STRING_UTF8" | "IDENTIFIER" => Ok(32767),
        _ => kind
            .strip_prefix("STRING_UTF8/")
            .and_then(|s| s.parse().ok())
            .filter(|n| *n <= 32767)
            .ok_or_else(|| "string limit".into()),
    }
}
fn boolean(src: &mut &[u8]) -> Result<bool> {
    match take(src)? {
        [0] => Ok(false),
        [1] => Ok(true),
        _ => Err("boolean value".into()),
    }
}
fn list_limit(vm: &Vm, codec: Value) -> Result<usize> {
    Ok(vm
        .obj(codec)?
        .get("#max")
        .map(|v| v.int())
        .transpose()?
        .unwrap_or(1024)
        .clamp(0, 1024) as usize)
}
fn scalar(
    vm: &mut Vm,
    h: &mut Host,
    name: &str,
    src: &mut &[u8],
    wire: &dyn NativeWire,
) -> Result<Value> {
    if name == "UUID" {
        let msb = u64::from_be_bytes(take(src)?);
        let lsb = u64::from_be_bytes(take(src)?);
        let mut bytes = [0u8; 16];
        bytes[..8].copy_from_slice(&msb.to_be_bytes());
        bytes[8..].copy_from_slice(&lsb.to_be_bytes());
        let text = uuid_text(&bytes);
        let uuid = vm.named("java/util/UUID", &text)?;
        let value = vm.string(&text)?;
        vm.set(uuid, "#value", value)?;
        return Ok(uuid);
    }
    if name == "BIT_SET" {
        let count = variable(src, 32)? as usize;
        if count > 1024 {
            return Err("bit set length".into());
        }
        let mut bits = Vec::new();
        for word in 0..count {
            let value = u64::from_be_bytes(take(src)?);
            for bit in 0..64 {
                if value & (1u64 << bit) != 0 {
                    bits.push(I((word * 64 + bit) as i32));
                }
            }
        }
        let set = vm.alloc("java/util/BitSet")?;
        vm.obj_mut(set)?.elements = bits;
        return Ok(set);
    }
    let (boxed, raw) = match name {
        "INT" => ("Integer", I(i32::from_be_bytes(take(src)?))),
        "VAR_INT" => ("Integer", I(variable(src, 32)? as i32)),
        "VAR_LONG" => ("Long", J(variable(src, 64)? as i64)),
        "BOOL" => ("Boolean", I(boolean(src)? as i32)),
        "BYTE" => ("Byte", I(i8::from_be_bytes(take(src)?) as i32)),
        "UNSIGNED_BYTE" => ("Integer", I(u8::from_be_bytes(take(src)?) as i32)),
        "SHORT" => ("Short", I(i16::from_be_bytes(take(src)?) as i32)),
        "UNSIGNED_SHORT" => ("Integer", I(u16::from_be_bytes(take(src)?) as i32)),
        "LONG" => ("Long", J(i64::from_be_bytes(take(src)?))),
        "FLOAT" => ("Float", F(f32::from_be_bytes(take(src)?))),
        "DOUBLE" => ("Double", D(f64::from_be_bytes(take(src)?))),
        "BLOCK_POS" => {
            let p = i64::from_be_bytes(take(src)?);
            let coords = [
                (p >> 38) as i32,
                (p << 52 >> 52) as i32,
                (p << 26 >> 38) as i32,
            ];
            let pos = super::game::position(vm, coords[0], coords[1], coords[2])?;
            if let Some((id, block, data)) = wire.block_snapshot(vm, coords)? {
                super::block::attach(vm, h, pos, &id, &block, data)?;
            }
            return Ok(pos);
        }
        "BYTE_ARRAY" => {
            let count = variable(src, 32)? as usize;
            if count > 65536 {
                return Err("byte array length".into());
            }
            let bytes = src.split_off(..count).ok_or("truncated byte array")?;
            vm.charge(count as u64)?;
            return vm.sequence(
                "[B",
                &bytes.iter().map(|b| I(*b as i8 as i32)).collect::<Vec<_>>(),
            );
        }
        s if s.starts_with("STRING_UTF8") || s == "IDENTIFIER" => {
            let max = utf_limit(name)?;
            let count = variable(src, 32)? as usize;
            if count > max * 3 {
                return Err("string too long".into());
            }
            let bytes = src.split_off(..count).ok_or("truncated string")?;
            let s = std::str::from_utf8(bytes).map_err(|_| "invalid UTF-8")?;
            if s.encode_utf16().count() > max {
                return Err("string too long".into());
            }
            return if name == "IDENTIFIER" {
                vm.named("net/minecraft/resources/Identifier", s)
            } else {
                vm.string(s)
            };
        }
        _ => return wire.read(vm, h, name, src),
    };
    let r = vm.alloc(&format!("java/lang/{boxed}"))?;
    vm.set(r, "#value", raw)?;
    Ok(r)
}

pub(crate) fn decode(
    vm: &mut Vm,
    host: &mut Host,
    codec: Value,
    source: &[u8],
    wire: &dyn NativeWire,
) -> Result<Value> {
    struct Input<'a> {
        bytes: &'a [u8],
        left: usize,
        wire: &'a dyn NativeWire,
    }
    impl Input<'_> {
        fn read(&mut self, vm: &mut Vm, h: &mut Host, c: Value, depth: u8) -> Result<Value> {
            if depth > MAX_DEPTH || self.left == 0 {
                return Err("codec depth or size".into());
            }
            self.left -= 1;
            vm.charge(2)?;
            let obj = vm.obj(c)?;
            if obj.class != "net/minecraft/network/codec/StreamCodec" || obj.elements.len() > 33 {
                return Err("invalid codec".into());
            }
            let name = obj.text.clone();
            let parts = obj.elements.clone();
            Ok(match (name.as_str(), parts.as_slice()) {
                ("unit", [v]) => *v,
                ("optional", [inner]) => {
                    let v = vm.alloc("java/util/Optional")?;
                    if boolean(&mut self.bytes)? {
                        let some = self.read(vm, h, *inner, depth + 1)?;
                        vm.set(v, "#some", some)?;
                    }
                    v
                }
                ("list", [inner]) => {
                    let count = variable(&mut self.bytes, 32)? as usize;
                    if count > list_limit(vm, c)?.min(self.left) {
                        return Err("list length".into());
                    }
                    let mut list = Vec::with_capacity(count);
                    for _ in 0..count {
                        list.push(self.read(vm, h, *inner, depth + 1)?);
                    }
                    vm.sequence("java/util/ArrayList", &list)?
                }
                ("map", [inner, decode, _]) => {
                    let v = self.read(vm, h, *inner, depth + 1)?;
                    vm.apply(h, *decode, &[v])?
                }
                ("composite", [fields @ .., factory]) if fields.len() % 2 == 0 => {
                    let mut args = Vec::with_capacity(fields.len() / 2);
                    for p in fields.chunks_exact(2) {
                        args.push(self.read(vm, h, p[0], depth + 1)?);
                    }
                    vm.apply(h, *factory, &args)?
                }
                (_, []) => scalar(vm, h, &name, &mut self.bytes, self.wire)?,
                _ => return Err("invalid composite codec".into()),
            })
        }
    }
    if source.len() > MAX_PACKET {
        return Err("oversized packet".into());
    }
    let mut input = Input {
        bytes: source,
        left: MAX_VALUES,
        wire,
    };
    let value = input.read(vm, host, codec, 0)?;
    if !input.bytes.is_empty() {
        return Err("trailing payload bytes".into());
    }
    Ok(value)
}
fn uuid_text(bytes: &[u8; 16]) -> String {
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}
fn uuid_bytes(vm: &Vm, value: Value) -> Result<[u8; 16]> {
    let text = if let Some(inner) = vm.obj(value).ok().and_then(|obj| obj.get("#value")) {
        vm.text(inner)?.to_owned()
    } else {
        vm.text(value)?.to_owned()
    };
    let hex: String = text.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    if hex.len() != 32 {
        return Err("invalid uuid".into());
    }
    let mut bytes = [0u8; 16];
    for index in 0..16 {
        bytes[index] = u8::from_str_radix(&hex[index * 2..index * 2 + 2], 16)
            .map_err(|_| "invalid uuid")?;
    }
    Ok(bytes)
}
fn scalar_write(
    vm: &Vm,
    name: &str,
    x: Value,
    out: &mut Vec<u8>,
    wire: &dyn NativeWire,
) -> Result<()> {
    if name == "UUID" {
        let bytes = uuid_bytes(vm, x)?;
        out.extend_from_slice(&bytes);
        return Ok(());
    }
    if name == "BIT_SET" {
        let mut bits: Vec<i32> = vm
            .obj(x)?
            .elements
            .iter()
            .filter_map(|value| value.int().ok())
            .filter(|bit| *bit >= 0)
            .collect();
        bits.sort_unstable();
        bits.dedup();
        let words = bits.last().map_or(0, |bit| (*bit as usize) / 64 + 1);
        if words > 1024 {
            return Err("bit set length".into());
        }
        var(out, words as u64);
        for word in 0..words {
            let mut value = 0u64;
            for bit in 0..64 {
                if bits.binary_search(&((word * 64 + bit) as i32)).is_ok() {
                    value |= 1u64 << bit;
                }
            }
            out.extend_from_slice(&value.to_be_bytes());
        }
        return Ok(());
    }
    let v = if matches!(x, Ref(_)) {
        vm.obj(x)?.get("#value").unwrap_or(x)
    } else {
        x
    };
    match name {
        "INT" => out.extend(v.int()?.to_be_bytes()),
        "VAR_INT" => var(out, v.int()? as u32 as u64),
        "VAR_LONG" => var(out, v.long()? as u64),
        "BOOL" => out.push(v.boolean()? as u8),
        "BYTE" | "UNSIGNED_BYTE" => out.push(v.int()? as u8),
        "SHORT" | "UNSIGNED_SHORT" => out.extend((v.int()? as i16).to_be_bytes()),
        "LONG" => out.extend(v.long()?.to_be_bytes()),
        "FLOAT" => out.extend(v.float()?.to_be_bytes()),
        "DOUBLE" => out.extend(v.double()?.to_be_bytes()),
        "BLOCK_POS" => {
            let get = |f| -> Result<i64> { Ok(vm.obj(v)?.get(f).ok_or("position")?.int()? as i64) };
            let packed = ((get("x")? & 0x3ff_ffff) << 38)
                | ((get("z")? & 0x3ff_ffff) << 12)
                | (get("y")? & 4095);
            out.extend(packed.to_be_bytes());
        }
        "BYTE_ARRAY" => {
            let bytes = &vm.obj(v)?.elements;
            if bytes.len() > MAX_OUT {
                return Err("byte array size".into());
            }
            var(out, bytes.len() as u64);
            for b in bytes {
                out.push(b.int()? as u8);
            }
        }
        s if s.starts_with("STRING_UTF8") || s == "IDENTIFIER" => {
            let text = vm.text(v)?;
            if text.len() > MAX_OUT || text.encode_utf16().count() > utf_limit(s)? {
                return Err("string size".into());
            }
            var(out, text.len() as u64);
            out.extend(text.as_bytes());
        }
        _ => wire.write(vm, name, x, out)?,
    }
    Ok(())
}
pub(crate) fn encode(
    vm: &mut Vm,
    h: &mut Host,
    c: Value,
    v: Value,
    wire: &dyn NativeWire,
) -> Result<Vec<u8>> {
    struct Output<'a> {
        bytes: Vec<u8>,
        left: usize,
        wire: &'a dyn NativeWire,
    }
    impl Output<'_> {
        fn write(
            &mut self,
            vm: &mut Vm,
            h: &mut Host,
            c: Value,
            v: Value,
            depth: u8,
        ) -> Result<()> {
            if depth > MAX_DEPTH || self.left == 0 {
                return Err("codec depth or size".into());
            }
            self.left -= 1;
            vm.charge(2)?;
            let obj = vm.obj(c)?;
            if obj.class != "net/minecraft/network/codec/StreamCodec" || obj.elements.len() > 33 {
                return Err("invalid codec".into());
            }
            let name = obj.text.clone();
            let parts = obj.elements.clone();
            match (name.as_str(), parts.as_slice()) {
                ("unit", [_]) => {}
                ("optional", [inner]) => {
                    let some = vm.obj(v)?.get("#some");
                    self.bytes.push(some.is_some() as u8);
                    if let Some(x) = some {
                        self.write(vm, h, *inner, x, depth + 1)?;
                    }
                }
                ("list", [inner]) => {
                    let list = &vm.obj(v)?.elements;
                    if list.len() > list_limit(vm, c)?.min(self.left) {
                        return Err("list length".into());
                    }
                    var(&mut self.bytes, list.len() as u64);
                    for x in list.clone() {
                        self.write(vm, h, *inner, x, depth + 1)?;
                    }
                }
                ("map", [inner, _, encode]) => {
                    let x = vm.apply(h, *encode, &[v])?;
                    self.write(vm, h, *inner, x, depth + 1)?;
                }
                ("composite", [fields @ .., _]) if fields.len() % 2 == 0 => {
                    for p in fields.chunks_exact(2) {
                        let x = vm.apply(h, p[1], &[v])?;
                        self.write(vm, h, p[0], x, depth + 1)?;
                    }
                }
                (_, []) => scalar_write(vm, &name, v, &mut self.bytes, self.wire)?,
                _ => return Err("invalid composite codec".into()),
            }
            if self.bytes.len() > MAX_OUT {
                return Err("payload limit".into());
            }
            Ok(())
        }
    }
    let mut output = Output {
        bytes: Vec::new(),
        left: MAX_VALUES,
        wire,
    };
    output.write(vm, h, c, v, 0)?;
    Ok(output.bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    const STREAM: &str = "net/minecraft/network/codec/StreamCodec";

    #[test]
    fn scalar_boundaries_round_trip_and_reject_truncation() {
        let mut vm = Vm::new(Default::default(), Default::default());
        let mut h = Host::default();
        for (kind, bytes) in [
            ("VAR_INT", vec![255, 255, 255, 255, 15]),
            (
                "VAR_LONG",
                vec![255, 255, 255, 255, 255, 255, 255, 255, 255, 1],
            ),
            ("UNSIGNED_SHORT", vec![255, 255]),
            ("BOOL", vec![1]),
            ("BYTE_ARRAY", vec![3, 127, 128, 255]),
            ("BLOCK_POS", vec![255, 255, 255, 255, 255, 255, 255, 255]),
            ("STRING_UTF8/2", vec![4, 240, 159, 154, 178]),
            (
                "UUID",
                vec![
                    0x12, 0x3e, 0x45, 0x67, 0xe8, 0x9b, 0x12, 0xd3, 0xa4, 0x56, 0x42, 0x66, 0x14,
                    0x17, 0x40, 0x00,
                ],
            ),
            (
                "BIT_SET",
                vec![2, 0, 0, 0, 0, 0, 0, 0, 9, 0, 0, 0, 0, 0, 0, 0, 1],
            ),
        ] {
            let codec = vm.intern(STREAM, kind).unwrap();
            let v = decode(&mut vm, &mut h, codec, &bytes, &()).unwrap();
            assert_eq!(encode(&mut vm, &mut h, codec, v, &()).unwrap(), bytes);
            for i in 0..bytes.len() {
                assert!(
                    decode(&mut vm, &mut h, codec, &bytes[..i], &()).is_err(),
                    "{kind} length {i}"
                );
            }
            let mut trailing = bytes;
            trailing.push(0);
            assert!(decode(&mut vm, &mut h, codec, &trailing, &()).is_err());
        }
    }
    #[test]
    fn reject_invalid_lengths_overflow_and_oversized_nested_values() {
        let mut vm = Vm::new(Default::default(), Default::default());
        let mut h = Host::default();
        for (kind, bytes) in [
            ("BOOL", vec![2]),
            ("VAR_INT", vec![255, 255, 255, 255, 16]),
            (
                "VAR_LONG",
                vec![255, 255, 255, 255, 255, 255, 255, 255, 255, 2],
            ),
            ("STRING_UTF8/1", vec![2, b'a', b'b']),
            ("STRING_UTF8/2", vec![1, 255]),
            ("BYTE_ARRAY", vec![129, 128, 4]),
            ("BIT_SET", vec![129, 8]),
        ] {
            let codec = vm.intern(STREAM, kind).unwrap();
            assert!(decode(&mut vm, &mut h, codec, &bytes, &()).is_err());
        }
        let item = vm.intern(STREAM, "BOOL").unwrap();
        let list = vm.sequence(STREAM, &[item]).unwrap();
        vm.obj_mut(list).unwrap().text = "list".into();
        vm.set(list, "#max", I(2)).unwrap();
        assert!(decode(&mut vm, &mut h, list, &[3, 1, 1, 1], &()).is_err());
        let values = decode(&mut vm, &mut h, list, &[2, 1, 0], &()).unwrap();
        assert_eq!(
            encode(&mut vm, &mut h, list, values, &()).unwrap(),
            [2, 1, 0]
        );
        vm.obj_mut(list).unwrap().elements[0] = list;
        assert!(decode(&mut vm, &mut h, list, &[1; 32], &()).is_err());
        assert!(Codec::read(&vm, list).is_err());
    }

    #[test]
    fn failed_encoding_cannot_leak_a_partially_encoded_batch() {
        let mut rt = Runtime {
            vm: Vm::new(Default::default(), Default::default()),
            host: Host::default(),
        };
        let code = rt.vm.intern(STREAM, "VAR_INT").unwrap();
        rt.host.outgoing.insert("test:send".into(), code);
        rt.host
            .game
            .sent
            .extend([("test:send".into(), I(4)), ("test:unknown".into(), I(9))]);
        assert!(rt.take_outgoing(&()).is_err());
        assert!(rt.take_outgoing(&()).unwrap().is_empty());
        rt.host.game.sent.push(("test:send".into(), I(5)));
        rt.abort_event();
        assert!(rt.take_outgoing(&()).unwrap().is_empty());
    }
}
