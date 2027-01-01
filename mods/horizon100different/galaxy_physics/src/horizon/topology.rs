//! 玩家布娃娃的拓扑。
//!
//! 宽手臂（Steve）与细手臂（Alex）各一份 6 段拓扑，和原 Java 库的
//! `player6.json` / `player6_slim.json` 一一对应。
//!
//! ## slim 的两份副本不一样
//!
//! 原 Java 物理库里有一份 `player6_slim.json`，主模组自己的资源目录里又有一份，
//! 两份**肩点位置不同**：
//!
//! | 来源 | armL/armR 的 x | 半径 / 半长 |
//! |---|---|---|
//! | 物理库 `src/main/resources/ragdolls/player6_slim.json` | ±0.28125 | 0.09375 / 0.28125 |
//! | 主模组 `src/main/resources/ragdolls/player6_slim.json` | **±0.34375** | 0.09375 / 0.28125 |
//!
//! 两份的 `_comment` 都写着"肩点内移到 ±0.34375"，但物理库那份的数据与自己的注释不符。
//! **Fabric 版实际跑的是主模组那份（±0.34375）**，所以这里照抄主模组的，
//! 让 Horizon 版的细手臂与 Fabric 版落在同一个位置。
//!
//! 物理内核那份（±0.28125）保持原样不动——它是"逐文件移植"的一部分，不该为了
//! 布娃娃模组的需求去改物理库。

use crate::physics::ragdoll::{data, RagdollDefinition, RagdollJson};

/// 细手臂（Alex）拓扑：肩点 ±0.34375，取自主模组的 `player6_slim.json`。
pub const PLAYER6_SLIM_JSON: &str = r#"{
  "_comment": "6 段玩家布娃娃（细手臂 / Alex 3px）。与 player6.json 唯一区别：手臂宽 3px=0.1875 格，半径 0.09375、半长 0.28125（保持总高 12px=0.75 格），肩点内移到 ±0.34375。",
  "nodes": [
    {"name": "body", "mass": 20.0, "position": [0.0, 1.125, 0.0], "capsuleRadius": 0.19, "capsuleHalfLength": 0.185},
    {"name": "head", "mass": 5.0, "position": [0.0, 1.75, 0.0], "capsuleRadius": 0.25, "capsuleHalfLength": 0.0},
    {"name": "armL", "mass": 2.6, "position": [0.34375, 1.125, 0.0], "capsuleRadius": 0.09375, "capsuleHalfLength": 0.28125},
    {"name": "armR", "mass": 2.6, "position": [-0.34375, 1.125, 0.0], "capsuleRadius": 0.09375, "capsuleHalfLength": 0.28125},
    {"name": "legL", "mass": 6.0, "position": [0.125, 0.375, 0.0], "capsuleRadius": 0.125, "capsuleHalfLength": 0.25},
    {"name": "legR", "mass": 6.0, "position": [-0.125, 0.375, 0.0], "capsuleRadius": 0.125, "capsuleHalfLength": 0.25}
  ],
  "joints": [
    {"name": "neck", "parent": "body", "child": "head", "anchor": [0.0, 1.5, 0.0], "swingAngle": 0.7, "twistMin": -0.6, "twistMax": 0.6},
    {"name": "shoulderL", "parent": "body", "child": "armL", "anchor": [0.25, 1.45, 0.0], "swingAngle": 1.6, "twistMin": -0.8, "twistMax": 0.8},
    {"name": "shoulderR", "parent": "body", "child": "armR", "anchor": [-0.25, 1.45, 0.0], "swingAngle": 1.6, "twistMin": -0.8, "twistMax": 0.8},
    {"name": "hipL", "parent": "body", "child": "legL", "anchor": [0.125, 0.75, 0.0], "swingAngle": 1.2, "twistMin": -0.5, "twistMax": 0.5},
    {"name": "hipR", "parent": "body", "child": "legR", "anchor": [-0.125, 0.75, 0.0], "swingAngle": 1.2, "twistMin": -0.5, "twistMax": 0.5}
  ]
}"#;

/// 玩家布娃娃的拓扑：细手臂用 slim 那份，宽手臂用物理库那份。
pub fn player(slim: bool) -> Option<RagdollDefinition> {
    let text = if slim {
        PLAYER6_SLIM_JSON
    } else {
        data::PLAYER6_JSON
    };
    RagdollJson::read(text).ok()
}

/// 宽手臂拓扑（物理库那份）。
pub fn wide() -> Option<RagdollDefinition> {
    player(false)
}
