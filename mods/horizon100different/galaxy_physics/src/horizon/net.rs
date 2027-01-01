//! 布娃娃的网络协议。
//!
//! 对应 Java 主模组那六个 payload（`ragdoll_spawn` / `ragdoll_snapshot` /
//! `ragdoll_remove` / `ragdoll_corpse` / `ragdoll_grab` / `ragdoll_release`）。
//!
//! Horizon 这边走**一条原始（raw）play 频道**而不是六条协商过的 typed payload：
//! 原始频道不需要双方协商版本号，原样字节进出，最省事，也和 Fabric 版
//! "整包透传物理库编码的二进制快照" 的做法一致。
//!
//! 频道：`galaxy_physics:ragdoll`
//!
//! 帧格式：第一个字节是消息种类，其余是该种类的载荷。
//!
//! ```text
//! 1 = 生成   [id 长度 u16 BE][id 的 UTF-8 字节][锚点实体 id u32 BE]
//!            [锚点原点 x/y/z 各 f64 BE][细手臂 u8][皮肤]
//!            [头盔][胸甲][护腿][靴子][主手]
//! 2 = 快照   [锚点实体 id u32 BE][细手臂 u8][物理库 RagdollSnapshotCodec 的字节]
//! 3 = 移除   [id 长度 u16 BE][id 的 UTF-8 字节]
//! ```
//!
//! 「锚点实体 id」是那具布娃娃在世界里的锚点实体的 network id：客户端的注册
//! 渲染器按它找回自己的姿态与皮肤。
//!
//! 「锚点原点」是那个锚点实体在**世界里的固定坐标**。锚点是静止的，客户端把它
//! 当成坐标系原点，各段按**绝对世界坐标**相对它摆放——和 Java 主模组
//! `transform.position() - camera` 一个口径，画面上的位置就是物理算出来的
//! 绝对位置，不会因为锚点插值与姿态插值差了 1 tick 而整体偏移。
//!
//! 盔甲与手持物只跟在"生成"消息里（每帧都带太费带宽）；后进服的玩家由服务端
//! 补发一次"生成"消息，所以也能拿到。

use crate::physics::net::RagdollSnapshotCodec;
use crate::physics::state::RagdollSnapshot;

use super::equipment::{Equipment, Item};

/// 原始 play 频道的名字（必须带命名空间）。
pub const CHANNEL: &str = "galaxy_physics:ragdoll";

/// 消息种类：生成。
const KIND_SPAWN: u8 = 1;
/// 消息种类：姿态快照。
const KIND_SNAPSHOT: u8 = 2;
/// 消息种类：移除。
const KIND_REMOVE: u8 = 3;

/// id 的最大字节数（物理库的快照编码自己也有 64 字符的上限，这里留一点余量）。
const MAX_ID_BYTES: usize = 128;

/// 频道上的一条消息。
#[derive(Clone, Debug, PartialEq)]
pub enum Message {
    /// 服务端生成了具布娃娃：id 是它的标识，anchor 是它锚点实体的 network id，
    /// slim 是它是不是细手臂皮肤，skin 是皮肤贴图在图集里的 sprite 名（皮肤的 URL）。
    ///
    /// 皮肤 URL 由服务端从玩家档案解出后发下来：客户端的 `EntityRef::uuid` 是
    /// 服务端专用的，客户端拿不到别人的档案。
    Spawn {
        id: String,
        anchor: u32,
        /// 锚点实体在**世界里的固定坐标**（渲染原点）。
        ///
        /// 锚点是静止的：客户端把它当成坐标系原点，各段按绝对世界坐标相对它
        /// 摆放（与 Java 主模组 `transform.position() - camera` 同口径）。
        origin: [f64; 3],
        slim: bool,
        skin: Option<String>,
        /// 死者身上的盔甲与手持物。
        equipment: Equipment,
    },
    /// 一帧姿态快照。
    ///
    /// 锚点实体 id 与皮肤类型也带在这里：后进服的玩家第一次收到的就是快照
    /// （服务端每 tick 广播），那时没有"生成"那条消息，这些标记得跟着快照走。
    Snapshot {
        anchor: u32,
        slim: bool,
        snapshot: RagdollSnapshot,
    },
    /// 服务端回收了具布娃娃。
    Remove { id: String },
}

/// 把一条消息编成字节。
pub fn encode(message: &Message) -> Vec<u8> {
    let mut out = Vec::with_capacity(64);
    match message {
        Message::Spawn {
            id,
            anchor,
            origin,
            slim,
            skin,
            equipment,
        } => {
            out.push(KIND_SPAWN);
            write_id(&mut out, id);
            out.extend_from_slice(&anchor.to_be_bytes());
            for value in origin {
                out.extend_from_slice(&value.to_be_bytes());
            }
            out.push(u8::from(*slim));
            match skin {
                Some(url) => {
                    out.push(1);
                    write_string(&mut out, url);
                }
                None => out.push(0),
            }
            for item in [
                &equipment.head,
                &equipment.chest,
                &equipment.legs,
                &equipment.feet,
                &equipment.hand,
                &equipment.off_hand,
            ] {
                match item {
                    Some(item) => {
                        out.push(1);
                        write_string(&mut out, &item.id);
                        out.extend_from_slice(&item.count.to_be_bytes());
                    }
                    None => out.push(0),
                }
            }
        }
        Message::Snapshot {
            anchor,
            slim,
            snapshot,
        } => {
            out.push(KIND_SNAPSHOT);
            out.extend_from_slice(&anchor.to_be_bytes());
            out.push(u8::from(*slim));
            match RagdollSnapshotCodec::encode(snapshot) {
                Ok(bytes) => out.extend_from_slice(&bytes),
                // 编不出来就没有这一帧：发一个空的快照帧，客户端会当坏包丢掉。
                Err(_) => out.push(0),
            }
        }
        Message::Remove { id } => {
            out.push(KIND_REMOVE);
            write_id(&mut out, id);
        }
    }
    out
}

/// 解一条消息。坏包返回 `None`（调用方丢掉这一帧，不崩）。
pub fn decode(bytes: &[u8]) -> Option<Message> {
    let (kind, rest) = bytes.split_first()?;
    match *kind {
        KIND_SPAWN => {
            let (id, rest) = read_id(rest)?;
            let anchor = read_u32(rest)?;
            let rest = &rest[4..];
            // 锚点原点：三个 f64。少一个字节就是坏包。
            if rest.len() < 24 {
                return None;
            }
            let origin = [
                read_f64(&rest[0..8])?,
                read_f64(&rest[8..16])?,
                read_f64(&rest[16..24])?,
            ];
            let rest = &rest[24..];
            let slim = *rest.first()? != 0;
            let rest = &rest[1..];
            let (skin, rest) = if *rest.first()? == 0 {
                (None, &rest[1..])
            } else {
                let (url, next) = read_string(&rest[1..])?;
                (Some(url), next)
            };
            let mut rest = rest;
            let mut items = Vec::with_capacity(6);
            for _ in 0..6 {
                if *rest.first()? == 0 {
                    rest = &rest[1..];
                    items.push(None);
                } else {
                    let (id, next) = read_string(&rest[1..])?;
                    if next.len() < 4 {
                        return None;
                    }
                    let count = u32::from_be_bytes([next[0], next[1], next[2], next[3]]);
                    rest = &next[4..];
                    items.push(Some(Item::new(id, count)));
                }
            }
            let mut items = items.into_iter();
            Some(Message::Spawn {
                id,
                anchor,
                origin,
                slim,
                skin,
                equipment: Equipment {
                    head: items.next().flatten(),
                    chest: items.next().flatten(),
                    legs: items.next().flatten(),
                    feet: items.next().flatten(),
                    hand: items.next().flatten(),
                    off_hand: items.next().flatten(),
                },
            })
        }
        KIND_SNAPSHOT => {
            let anchor = read_u32(rest)?;
            let rest = &rest[4..];
            let slim = *rest.first()? != 0;
            let snapshot = RagdollSnapshotCodec::decode(&rest[1..]).ok()?;
            Some(Message::Snapshot {
                anchor,
                slim,
                snapshot,
            })
        }
        KIND_REMOVE => {
            let (id, _) = read_id(rest)?;
            Some(Message::Remove { id })
        }
        _ => None,
    }
}

/// 读一个 u32（网络序）。
fn read_u32(bytes: &[u8]) -> Option<u32> {
    if bytes.len() < 4 {
        return None;
    }
    Some(u32::from_be_bytes([
        bytes[0], bytes[1], bytes[2], bytes[3],
    ]))
}

/// 读一个 f64（网络序）。
fn read_f64(bytes: &[u8]) -> Option<f64> {
    if bytes.len() < 8 {
        return None;
    }
    Some(f64::from_be_bytes([
        bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
    ]))
}

/// 写一个 id：两字节长度 + UTF-8 字节。
fn write_id(out: &mut Vec<u8>, id: &str) {
    write_string(out, id);
}

/// 写一个字符串：两字节长度 + UTF-8 字节。
fn write_string(out: &mut Vec<u8>, value: &str) {
    let bytes = value.as_bytes();
    let length = bytes.len().min(MAX_ID_BYTES);
    out.extend_from_slice(&(length as u16).to_be_bytes());
    out.extend_from_slice(&bytes[..length]);
}

/// 读一个 id。长度不对或超限就是坏包。
fn read_id(bytes: &[u8]) -> Option<(String, &[u8])> {
    read_string(bytes)
}

/// 读一个字符串。长度不对或超限就是坏包。
fn read_string(bytes: &[u8]) -> Option<(String, &[u8])> {
    if bytes.len() < 2 {
        return None;
    }
    let length = u16::from_be_bytes([bytes[0], bytes[1]]) as usize;
    if length > MAX_ID_BYTES || bytes.len() < 2 + length {
        return None;
    }
    let value = std::str::from_utf8(&bytes[2..2 + length]).ok()?;
    Some((value.to_owned(), &bytes[2 + length..]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics::state::BodyTransform;
    use crate::physics::math::{Quat, Vec3};

    fn snapshot() -> RagdollSnapshot {
        RagdollSnapshot::try_new(
            "ragdoll-1",
            7,
            vec![BodyTransform {
                node: "head".to_owned(),
                position: Vec3::new(1.0, 2.0, 3.0),
                orientation: Quat::IDENTITY,
            }],
        )
        .expect("a snapshot with one body")
    }

    #[test]
    fn round_trips_a_spawn() {
        let message = Message::Spawn {
            id: "ragdoll-12".to_owned(),
            anchor: 77,
            origin: [1.5, -60.25, 3.75],
            slim: true,
            skin: Some("http://textures.minecraft.net/texture/abc".to_owned()),
            equipment: Equipment::empty(),
        };
        assert_eq!(decode(&encode(&message)), Some(message));
    }

    #[test]
    fn round_trips_a_spawn_without_a_skin() {
        let message = Message::Spawn {
            id: "ragdoll-13".to_owned(),
            anchor: 78,
            origin: [-8.0, -59.875, -8.0],
            slim: false,
            skin: None,
            equipment: Equipment::empty(),
        };
        assert_eq!(decode(&encode(&message)), Some(message));
    }

    /// 盔甲与手持物也要跟着"生成"消息过去，客户端才画得出来。
    #[test]
    fn round_trips_a_spawn_with_equipment() {
        let message = Message::Spawn {
            id: "ragdoll-14".to_owned(),
            anchor: 79,
            origin: [0.0, 0.0, 0.0],
            slim: false,
            skin: None,
            equipment: Equipment {
                head: Some(Item::new("minecraft:diamond_helmet".to_owned(), 1)),
                chest: Some(Item::new("minecraft:iron_chestplate".to_owned(), 1)),
                legs: None,
                feet: Some(Item::new("minecraft:leather_boots".to_owned(), 1)),
                hand: Some(Item::new("minecraft:diamond_sword".to_owned(), 1)),
                off_hand: Some(Item::new("minecraft:shield".to_owned(), 1)),
            },
        };
        assert_eq!(decode(&encode(&message)), Some(message));
    }

    #[test]
    fn round_trips_a_snapshot() {
        let message = Message::Snapshot {
            anchor: 79,
            slim: true,
            snapshot: snapshot(),
        };
        assert_eq!(decode(&encode(&message)), Some(message));
    }

    #[test]
    fn round_trips_a_remove() {
        let message = Message::Remove {
            id: "ragdoll-3".to_owned(),
        };
        assert_eq!(decode(&encode(&message)), Some(message));
    }

    #[test]
    fn refuses_malformed_frames() {
        assert_eq!(decode(&[]), None);
        assert_eq!(decode(&[99]), None);
        // 长度说 5 个字节但一个都没给。
        assert_eq!(decode(&[KIND_SPAWN, 0, 5]), None);
        // id 不是合法的 UTF-8。
        assert_eq!(decode(&[KIND_REMOVE, 0, 1, 0xFF]), None);
    }
}
