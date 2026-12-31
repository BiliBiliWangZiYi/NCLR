//! 布娃娃：数据化拓扑、JSON 加载与组装。

// `ragdoll/ragdoll.rs` 对应 Java 的 `ragdoll/Ragdoll.java`，目录与文件名保持一一对应。
#![allow(clippy::module_inception)]

mod ragdoll;
mod ragdoll_definition;
mod ragdoll_json;

/// 内嵌的拓扑资源（由原 Java 库的资源 JSON 生成，见模块文档）。
pub mod data;

pub use ragdoll::Ragdoll;
pub use ragdoll_definition::{JointDefinition, NodeDefinition, RagdollDefinition};
pub use ragdoll_json::{RagdollJson, RagdollParseError};
