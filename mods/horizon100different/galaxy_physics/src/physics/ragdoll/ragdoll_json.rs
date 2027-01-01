// 数值校验刻意用"取反比较"：NaN 让比较为 false，取反后即判非法，
// 不会把 NaN 混进拓扑。clippy 建议的改写会放过 NaN，故在此显式豁免。
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use std::collections::{HashMap, HashSet};
use std::fmt;

use crate::physics::json::{self, JsonValue};
use crate::physics::math::Vec3;

use super::ragdoll_definition::{JointDefinition, NodeDefinition, RagdollDefinition};

/// 布娃娃 JSON 加载错误。
///
/// Java 版用 Gson 的 `JsonParseException`（运行时异常），Rust 版改成显式错误类型。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RagdollParseError {
    pub message: String,
}

impl RagdollParseError {
    pub fn new(message: impl Into<String>) -> RagdollParseError {
        RagdollParseError {
            message: message.into(),
        }
    }
}

impl fmt::Display for RagdollParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ragdoll parse error: {}", self.message)
    }
}

impl std::error::Error for RagdollParseError {}

/// 布娃娃 JSON 加载器：严格校验名称唯一、关节引用存在、拓扑无环。
///
/// 对应 Java `dev.galaxyproline.physics.ragdoll.RagdollJson`。
pub struct RagdollJson;

impl RagdollJson {
    /// 解析并校验一段布娃娃 JSON。
    ///
    /// 与 Java 版一致的行为：
    /// * 未知字段被忽略（Gson 默认行为，`player6.json` 的 `_comment` 就是被忽略的）；
    /// * 缺失的数值字段按 0 处理、缺失的字符串/数组按缺失处理，再由校验给出明确错误；
    /// * 关节图必须无环、每个节点至多一个父节点。
    pub fn read(text: &str) -> Result<RagdollDefinition, RagdollParseError> {
        let root = json::parse(text).map_err(|error| RagdollParseError::new(error.to_string()))?;

        let raw_nodes = match root.get("nodes") {
            Some(JsonValue::Array(items)) => items.clone(),
            _ => {
                return Err(RagdollParseError::new(
                    "ragdoll requires a non-empty nodes array",
                ))
            }
        };
        if raw_nodes.is_empty() {
            return Err(RagdollParseError::new(
                "ragdoll requires a non-empty nodes array",
            ));
        }
        let raw_joints = match root.get("joints") {
            None | Some(JsonValue::Null) => Vec::new(),
            Some(JsonValue::Array(items)) => items.clone(),
            Some(_) => return Err(RagdollParseError::new("joints must be an array")),
        };

        let mut nodes: Vec<NodeDefinition> = Vec::with_capacity(raw_nodes.len());
        let mut names: HashSet<String> = HashSet::with_capacity(raw_nodes.len());
        for raw in &raw_nodes {
            let name = match raw.get("name").and_then(JsonValue::as_str) {
                Some(name) if !name.trim().is_empty() => name.to_string(),
                _ => return Err(RagdollParseError::new("node name is required")),
            };
            if !names.insert(name.clone()) {
                return Err(RagdollParseError::new(format!(
                    "duplicate node name: {name}"
                )));
            }
            let mass = number(raw, "mass");
            if !(mass > 0.0) {
                return Err(RagdollParseError::new(format!(
                    "node mass must be positive: {name}"
                )));
            }
            let capsule_radius = number(raw, "capsuleRadius");
            let capsule_half_length = number(raw, "capsuleHalfLength");
            if !(capsule_radius > 0.0) || !(capsule_half_length >= 0.0) {
                return Err(RagdollParseError::new(format!(
                    "invalid capsule dimensions: {name}"
                )));
            }
            let position = vector(raw.get("position"), "position", &name)?;
            nodes.push(NodeDefinition {
                name,
                mass,
                rest_position: position,
                capsule_radius,
                capsule_half_length,
            });
        }

        let mut joints: Vec<JointDefinition> = Vec::with_capacity(raw_joints.len());
        let mut joint_names: HashSet<String> = HashSet::with_capacity(raw_joints.len());
        let mut parent_of: HashMap<String, String> = HashMap::new();
        for raw in &raw_joints {
            let name = match raw.get("name").and_then(JsonValue::as_str) {
                Some(name) if !name.trim().is_empty() => name.to_string(),
                _ => return Err(RagdollParseError::new("joint name is required")),
            };
            if !joint_names.insert(name.clone()) {
                return Err(RagdollParseError::new(format!(
                    "duplicate joint name: {name}"
                )));
            }
            let parent = raw.get("parent").and_then(JsonValue::as_str);
            let child = raw.get("child").and_then(JsonValue::as_str);
            let parent = match parent {
                Some(parent) if names.contains(parent) => parent.to_string(),
                other => {
                    return Err(RagdollParseError::new(format!(
                        "unknown parent: {}",
                        other.unwrap_or("null")
                    )))
                }
            };
            let child = match child {
                Some(child) if names.contains(child) => child.to_string(),
                other => {
                    return Err(RagdollParseError::new(format!(
                        "unknown child: {}",
                        other.unwrap_or("null")
                    )))
                }
            };
            if parent == child {
                return Err(RagdollParseError::new(format!(
                    "joint cannot self-link: {name}"
                )));
            }
            let swing_angle = number(raw, "swingAngle");
            if !(swing_angle >= 0.0) {
                return Err(RagdollParseError::new(format!(
                    "swingAngle must be non-negative: {name}"
                )));
            }
            let twist_min = number(raw, "twistMin");
            let twist_max = number(raw, "twistMax");
            if twist_min > twist_max {
                return Err(RagdollParseError::new(format!(
                    "twistMin > twistMax: {name}"
                )));
            }
            if parent_of
                .insert(child.clone(), parent.clone())
                .is_some()
            {
                return Err(RagdollParseError::new(format!(
                    "node has more than one parent: {child}"
                )));
            }
            let anchor = vector(raw.get("anchor"), "anchor", &name)?;
            joints.push(JointDefinition {
                name,
                parent,
                child,
                anchor,
                swing_angle,
                twist_min,
                twist_max,
            });
        }
        ensure_acyclic(nodes.len(), &parent_of)?;
        RagdollDefinition::try_new(nodes, joints)
            .map_err(|error| RagdollParseError::new(error.to_string()))
    }

    /// 便捷入口：直接吃 `&str` 的别名（与 `read` 等价）。
    pub fn parse(text: &str) -> Result<RagdollDefinition, RagdollParseError> {
        RagdollJson::read(text)
    }
}

/// 树形骨架：沿父链最多走 nodes 步，超过即存在环。
fn ensure_acyclic(
    node_count: usize,
    parent_of: &HashMap<String, String>,
) -> Result<(), RagdollParseError> {
    for start in parent_of.keys() {
        let mut cursor = start.clone();
        for step in 0..=node_count {
            let parent = match parent_of.get(&cursor) {
                Some(parent) => parent,
                None => break,
            };
            cursor = parent.clone();
            if step == node_count {
                return Err(RagdollParseError::new(format!(
                    "joint graph contains a cycle at node: {start}"
                )));
            }
        }
    }
    Ok(())
}

/// Gson 的缺省行为：缺字段按 `0.0` 处理（非数字类型则按 0.0）。
fn number(value: &JsonValue, field: &str) -> f64 {
    value.get(field).and_then(JsonValue::as_f64).unwrap_or(0.0)
}

fn vector(value: Option<&JsonValue>, field: &str, owner: &str) -> Result<Vec3, RagdollParseError> {
    let values = match value.and_then(JsonValue::as_array) {
        Some(values) if values.len() == 3 => values,
        _ => {
            return Err(RagdollParseError::new(format!(
                "{field} must have 3 numbers: {owner}"
            )))
        }
    };
    let mut numbers = [0.0f64; 3];
    for (index, item) in values.iter().enumerate() {
        let number = item.as_f64().unwrap_or(f64::NAN);
        if !number.is_finite() {
            return Err(RagdollParseError::new(format!(
                "{field} contains a non-finite value: {owner}"
            )));
        }
        numbers[index] = number;
    }
    Ok(Vec3::new(numbers[0], numbers[1], numbers[2]))
}
