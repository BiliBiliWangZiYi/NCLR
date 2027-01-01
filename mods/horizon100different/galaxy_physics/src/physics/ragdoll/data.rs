//! 内嵌的布娃娃拓扑资源。
//!
//! 本文件由 `tools/gen_ragdoll_data.py` 从原 Java 库的
//! `src/main/resources/ragdolls/*.json` 生成，请勿手工编辑。
//!
//! Horizon 的原生模组包只收 `.rs` / `.toml` 源码文件，`data/` 与 `assets/` 里的
//! JSON 不会进入 `.hmod`；文档 "Embedded data" 一节要求把这类表在打包前生成成
//! Rust 源码放进 `src/`。因此这里保留 JSON 原文，由 `RagdollJson` 解析，
//! 与 Java 版经 Gson 解析资源的行为一致。

/// `humanoid.json` 的原文。
pub const HUMANOID_JSON: &str = r#"{
  "nodes": [
    {"name": "hips", "mass": 9.0, "position": [0.0, 0.95, 0.0], "capsuleRadius": 0.16, "capsuleHalfLength": 0.10},
    {"name": "chest", "mass": 14.0, "position": [0.0, 1.25, 0.0], "capsuleRadius": 0.18, "capsuleHalfLength": 0.16},
    {"name": "head", "mass": 5.0, "position": [0.0, 1.62, 0.0], "capsuleRadius": 0.13, "capsuleHalfLength": 0.06},
    {"name": "thighL", "mass": 7.0, "position": [0.10, 0.72, 0.0], "capsuleRadius": 0.09, "capsuleHalfLength": 0.19},
    {"name": "thighR", "mass": 7.0, "position": [-0.10, 0.72, 0.0], "capsuleRadius": 0.09, "capsuleHalfLength": 0.19},
    {"name": "shinL", "mass": 4.0, "position": [0.10, 0.32, 0.0], "capsuleRadius": 0.075, "capsuleHalfLength": 0.19},
    {"name": "shinR", "mass": 4.0, "position": [-0.10, 0.32, 0.0], "capsuleRadius": 0.075, "capsuleHalfLength": 0.19},
    {"name": "bicepL", "mass": 3.0, "position": [0.30, 1.28, 0.0], "capsuleRadius": 0.07, "capsuleHalfLength": 0.13},
    {"name": "bicepR", "mass": 3.0, "position": [-0.30, 1.28, 0.0], "capsuleRadius": 0.07, "capsuleHalfLength": 0.13},
    {"name": "forearmL", "mass": 2.0, "position": [0.30, 0.93, 0.0], "capsuleRadius": 0.06, "capsuleHalfLength": 0.13},
    {"name": "forearmR", "mass": 2.0, "position": [-0.30, 0.93, 0.0], "capsuleRadius": 0.06, "capsuleHalfLength": 0.13}
  ],
  "joints": [
    {"name": "spine", "parent": "hips", "child": "chest", "anchor": [0.0, 1.10, 0.0], "swingAngle": 0.5, "twistMin": -0.4, "twistMax": 0.4},
    {"name": "neck", "parent": "chest", "child": "head", "anchor": [0.0, 1.44, 0.0], "swingAngle": 0.7, "twistMin": -0.6, "twistMax": 0.6},
    {"name": "hipL", "parent": "hips", "child": "thighL", "anchor": [0.10, 0.84, 0.0], "swingAngle": 1.2, "twistMin": -0.5, "twistMax": 0.5},
    {"name": "hipR", "parent": "hips", "child": "thighR", "anchor": [-0.10, 0.84, 0.0], "swingAngle": 1.2, "twistMin": -0.5, "twistMax": 0.5},
    {"name": "kneeL", "parent": "thighL", "child": "shinL", "anchor": [0.10, 0.52, 0.0], "swingAngle": 1.4, "twistMin": -0.2, "twistMax": 0.2},
    {"name": "kneeR", "parent": "thighR", "child": "shinR", "anchor": [-0.10, 0.52, 0.0], "swingAngle": 1.4, "twistMin": -0.2, "twistMax": 0.2},
    {"name": "shoulderL", "parent": "chest", "child": "bicepL", "anchor": [0.26, 1.27, 0.0], "swingAngle": 1.6, "twistMin": -0.8, "twistMax": 0.8},
    {"name": "shoulderR", "parent": "chest", "child": "bicepR", "anchor": [-0.26, 1.27, 0.0], "swingAngle": 1.6, "twistMin": -0.8, "twistMax": 0.8},
    {"name": "elbowL", "parent": "bicepL", "child": "forearmL", "anchor": [0.30, 1.10, 0.0], "swingAngle": 1.5, "twistMin": -0.3, "twistMax": 0.3},
    {"name": "elbowR", "parent": "bicepR", "child": "forearmR", "anchor": [-0.30, 1.10, 0.0], "swingAngle": 1.5, "twistMin": -0.3, "twistMax": 0.3}
  ]
}
"#;

/// `player6.json` 的原文。
pub const PLAYER6_JSON: &str = r#"{
  "_comment": "6 段玩家布娃娃（粗手臂 / Steve 4px）。节点的 position 是胶囊中心（玩家 root 局部坐标，脚底为 y=0）。所有尺寸对齐原版 HumanoidModel 的 16px 立方体：腿 12px(0..0.75)、身 12px(0.75..1.5)、头 8px(1.5..2.0)、手臂 4px 宽。",
  "nodes": [
    {"name": "body", "mass": 20.0, "position": [0.0, 1.125, 0.0], "capsuleRadius": 0.19, "capsuleHalfLength": 0.185},
    {"name": "head", "mass": 5.0, "position": [0.0, 1.75, 0.0], "capsuleRadius": 0.25, "capsuleHalfLength": 0.0},
    {"name": "armL", "mass": 3.0, "position": [0.375, 1.125, 0.0], "capsuleRadius": 0.125, "capsuleHalfLength": 0.25},
    {"name": "armR", "mass": 3.0, "position": [-0.375, 1.125, 0.0], "capsuleRadius": 0.125, "capsuleHalfLength": 0.25},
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
}
"#;

/// `player6_slim.json` 的原文。
pub const PLAYER6_SLIM_JSON: &str = r#"{
  "_comment": "6 段玩家布娃娃（细手臂 / Alex 3px）。与 player6.json 唯一区别：手臂宽 3px=0.1875 格 ⇒ 半径 0.09375、半长 0.28125（保持总高 12px=0.75），肩点内移到 ±0.34375。",
  "nodes": [
    {"name": "body", "mass": 20.0, "position": [0.0, 1.125, 0.0], "capsuleRadius": 0.19, "capsuleHalfLength": 0.185},
    {"name": "head", "mass": 5.0, "position": [0.0, 1.75, 0.0], "capsuleRadius": 0.25, "capsuleHalfLength": 0.0},
    {"name": "armL", "mass": 2.6, "position": [0.28125, 1.125, 0.0], "capsuleRadius": 0.09375, "capsuleHalfLength": 0.28125},
    {"name": "armR", "mass": 2.6, "position": [-0.28125, 1.125, 0.0], "capsuleRadius": 0.09375, "capsuleHalfLength": 0.28125},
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
}
"#;

