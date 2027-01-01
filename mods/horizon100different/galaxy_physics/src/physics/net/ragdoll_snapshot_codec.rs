use std::fmt;

use crate::physics::math::{Quat, Vec3};
use crate::physics::state::{BodyTransform, RagdollSnapshot};

/// 快照编解码错误。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodecError {
    pub message: String,
}

impl CodecError {
    pub fn new(message: impl Into<String>) -> CodecError {
        CodecError {
            message: message.into(),
        }
    }
}

impl fmt::Display for CodecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "snapshot codec error: {}", self.message)
    }
}

impl std::error::Error for CodecError {}

/// 快照二进制编解码。位置/四元数用 float（渲染精度足够，包体约为 double 的一半）。
/// 解码侧做完整边界校验：这是唯一会被不可信字节喂入的入口。
///
/// 对应 Java `dev.galaxyproline.physics.net.RagdollSnapshotCodec`。
///
/// 字节布局与 Java 版逐字节一致（`DataOutputStream` 大端序 + 2 字节长度的
/// modified UTF-8 字符串），因此两边可以互相收发。
pub struct RagdollSnapshotCodec;

const MAGIC: u32 = 0x5247_4C31;
const VERSION: u8 = 1;
const MAX_ID_LENGTH: usize = 64;
const MAX_NODE_LENGTH: usize = 48;
const MAX_BODIES: usize = 256;
const MAX_PACKET_BYTES: usize = 64 * 1024;

impl RagdollSnapshotCodec {
    pub fn encode(snapshot: &RagdollSnapshot) -> Result<Vec<u8>, CodecError> {
        let mut out = Vec::with_capacity(64 + snapshot.bodies.len() * 40);
        out.extend_from_slice(&MAGIC.to_be_bytes());
        out.push(VERSION);
        out.extend_from_slice(&snapshot.tick.to_be_bytes());
        write_modified_utf8(&mut out, &truncate(&snapshot.id, MAX_ID_LENGTH))?;
        out.extend_from_slice(&(snapshot.bodies.len() as u16).to_be_bytes());
        for body in &snapshot.bodies {
            write_modified_utf8(&mut out, &truncate(&body.node, MAX_NODE_LENGTH))?;
            out.extend_from_slice(&(body.position.x as f32).to_be_bytes());
            out.extend_from_slice(&(body.position.y as f32).to_be_bytes());
            out.extend_from_slice(&(body.position.z as f32).to_be_bytes());
            out.extend_from_slice(&(body.orientation.x as f32).to_be_bytes());
            out.extend_from_slice(&(body.orientation.y as f32).to_be_bytes());
            out.extend_from_slice(&(body.orientation.z as f32).to_be_bytes());
            out.extend_from_slice(&(body.orientation.w as f32).to_be_bytes());
        }
        Ok(out)
    }

    pub fn decode(payload: &[u8]) -> Result<RagdollSnapshot, CodecError> {
        if payload.len() < 16 || payload.len() > MAX_PACKET_BYTES {
            return Err(CodecError::new(format!(
                "快照长度非法: {}",
                payload.len()
            )));
        }
        let mut input = payload;
        let magic = read_u32(&mut input)?;
        if magic != MAGIC {
            return Err(CodecError::new("快照魔数不匹配"));
        }
        let version = read_u8(&mut input)?;
        if version != VERSION {
            return Err(CodecError::new(format!("不支持的快照版本: {version}")));
        }
        let tick = read_i64(&mut input)?;
        let id = read_text(&mut input, MAX_ID_LENGTH, "ragdoll id")?;
        let count = read_u16(&mut input)? as usize;
        if !(1..=MAX_BODIES).contains(&count) {
            return Err(CodecError::new(format!("刚体数量非法: {count}")));
        }

        let mut bodies = Vec::with_capacity(count);
        for _ in 0..count {
            let node = read_text(&mut input, MAX_NODE_LENGTH, "node name")?;
            if bodies.iter().any(|body: &BodyTransform| body.node == node) {
                return Err(CodecError::new(format!("重复的节点名: {node}")));
            }
            let position = Vec3::new(
                read_f32(&mut input)? as f64,
                read_f32(&mut input)? as f64,
                read_f32(&mut input)? as f64,
            );
            let orientation = Quat::new(
                read_f32(&mut input)? as f64,
                read_f32(&mut input)? as f64,
                read_f32(&mut input)? as f64,
                read_f32(&mut input)? as f64,
            )
            .normalized();
            if !position.is_finite() {
                return Err(CodecError::new(format!("节点位置非有限值: {node}")));
            }
            bodies.push(BodyTransform {
                node,
                position,
                orientation,
            });
        }
        RagdollSnapshot::try_new(&id, tick, bodies).map_err(|error| CodecError::new(error.to_string()))
    }
}

fn truncate(value: &str, max_length: usize) -> String {
    if value.chars().count() <= max_length {
        value.to_string()
    } else {
        value.chars().take(max_length).collect()
    }
}

fn read_u8(input: &mut &[u8]) -> Result<u8, CodecError> {
    if input.is_empty() {
        return Err(CodecError::new("快照解析失败: 数据不足"));
    }
    let (head, tail) = input.split_at(1);
    *input = tail;
    Ok(head[0])
}

fn read_u16(input: &mut &[u8]) -> Result<u16, CodecError> {
    if input.len() < 2 {
        return Err(CodecError::new("快照解析失败: 数据不足"));
    }
    let (head, tail) = input.split_at(2);
    *input = tail;
    Ok(u16::from_be_bytes([head[0], head[1]]))
}

fn read_u32(input: &mut &[u8]) -> Result<u32, CodecError> {
    if input.len() < 4 {
        return Err(CodecError::new("快照解析失败: 数据不足"));
    }
    let (head, tail) = input.split_at(4);
    *input = tail;
    Ok(u32::from_be_bytes([head[0], head[1], head[2], head[3]]))
}

fn read_i64(input: &mut &[u8]) -> Result<i64, CodecError> {
    if input.len() < 8 {
        return Err(CodecError::new("快照解析失败: 数据不足"));
    }
    let (head, tail) = input.split_at(8);
    *input = tail;
    let mut bytes = [0u8; 8];
    bytes.copy_from_slice(head);
    Ok(i64::from_be_bytes(bytes))
}

fn read_f32(input: &mut &[u8]) -> Result<f32, CodecError> {
    if input.len() < 4 {
        return Err(CodecError::new("快照解析失败: 数据不足"));
    }
    let (head, tail) = input.split_at(4);
    *input = tail;
    Ok(f32::from_be_bytes([head[0], head[1], head[2], head[3]]))
}

fn read_text(input: &mut &[u8], max_length: usize, field: &str) -> Result<String, CodecError> {
    let value = read_modified_utf8(input)?;
    if value.trim().is_empty() || value.chars().count() > max_length {
        return Err(CodecError::new(format!("{field} 非法")));
    }
    Ok(value)
}

/// Java `DataOutputStream.writeUTF` 使用的 modified UTF-8（2 字节长度前缀）。
fn write_modified_utf8(out: &mut Vec<u8>, value: &str) -> Result<(), CodecError> {
    let mut encoded: Vec<u8> = Vec::with_capacity(value.len());
    for unit in value.encode_utf16() {
        let code = unit as u32;
        if code != 0 && code <= 0x7F {
            encoded.push(code as u8);
        } else if code <= 0x7FF {
            encoded.push(0xC0 | ((code >> 6) as u8));
            encoded.push(0x80 | ((code & 0x3F) as u8));
        } else {
            encoded.push(0xE0 | ((code >> 12) as u8));
            encoded.push(0x80 | (((code >> 6) & 0x3F) as u8));
            encoded.push(0x80 | ((code & 0x3F) as u8));
        }
    }
    if encoded.len() > u16::MAX as usize {
        return Err(CodecError::new("字符串过长，无法编码"));
    }
    out.extend_from_slice(&(encoded.len() as u16).to_be_bytes());
    out.extend_from_slice(&encoded);
    Ok(())
}

/// Java `DataInputStream.readUTF` 的逆操作。
fn read_modified_utf8(input: &mut &[u8]) -> Result<String, CodecError> {
    let length = read_u16(input)? as usize;
    if input.len() < length {
        return Err(CodecError::new("快照解析失败: 字符串被截断"));
    }
    let (bytes, tail) = input.split_at(length);
    *input = tail;

    let mut units: Vec<u16> = Vec::with_capacity(length);
    let mut index = 0usize;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte < 0x80 {
            units.push(byte as u16);
            index += 1;
        } else if byte & 0xE0 == 0xC0 {
            if index + 1 >= bytes.len() {
                return Err(CodecError::new("快照解析失败: modified UTF-8 被截断"));
            }
            let low = bytes[index + 1];
            if low & 0xC0 != 0x80 {
                return Err(CodecError::new("快照解析失败: modified UTF-8 非法"));
            }
            units.push((((byte & 0x1F) as u16) << 6) | ((low & 0x3F) as u16));
            index += 2;
        } else if byte & 0xF0 == 0xE0 {
            if index + 2 >= bytes.len() {
                return Err(CodecError::new("快照解析失败: modified UTF-8 被截断"));
            }
            let mid = bytes[index + 1];
            let low = bytes[index + 2];
            if mid & 0xC0 != 0x80 || low & 0xC0 != 0x80 {
                return Err(CodecError::new("快照解析失败: modified UTF-8 非法"));
            }
            units.push(
                (((byte & 0x0F) as u16) << 12)
                    | (((mid & 0x3F) as u16) << 6)
                    | ((low & 0x3F) as u16),
            );
            index += 3;
        } else {
            return Err(CodecError::new("快照解析失败: modified UTF-8 非法"));
        }
    }
    Ok(String::from_utf16_lossy(&units))
}
