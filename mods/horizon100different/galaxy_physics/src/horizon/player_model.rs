//! 物理骨骼 → 玩家模型部件的映射。
//!
//! 照搬 Java 主模组 `RagdollModelRenderer` 的做法：
//!
//! * 段名 → 模型部件名（`armL` → 左手，`armR` → 右手）。
//! * 每段的「模型空间中心」**从物理拓扑 JSON 推导**（`model_y = 1.5 - rest_y`），
//!   不手写常量——手写过一次，腿就错位了 0.75 格（主模组的
//!   `docs/agents/工单-布娃娃玩家模型三处问题.md` 记着这件事）。
//!
//! 三条坐标约定（见 [`crate::horizon::renderer`] 的绘制部分）：
//!
//! 1. 物理给「胶囊中心 + 四元数」，模型方块画在「模型空间」，所以先 `translate(-center)`。
//! 2. 模型 +Y 向下、前向 −Z；世界 +Y 向上、前向 +Z ⇒ `R_y(π)` + `scale(-1,-1,1)`。
//! 3. 总变换 `diag(1,-1,-1)` 行列式 +1 ⇒ 纯旋转，不会左右镜像。

use std::sync::LazyLock;

use super::topology;

/// 模型空间里「脚底」的 y（格）。
///
/// 玩家模型 32px = 2 格：头顶 y=-0.5、脚底 y=1.5。
pub const MODEL_FOOT_Y: f64 = 1.5;

/// 根节点名：锚点实体钉在它身上（躯干中心）。
pub const ROOT: &str = "body";

/// 物理节点名 → 玩家模型里的部件名。
///
/// 照搬 Java `RagdollModelRenderer.part`：`armL` → `leftArm`（玩家的左手），
/// `armR` → `rightArm`。Horizon 的部件树用原版的子部件名（`left_arm`…）。
pub const NODES: [(&str, &str); 6] = [
    ("head", "head"),
    ("body", "body"),
    ("armL", "left_arm"),
    ("armR", "right_arm"),
    ("legL", "left_leg"),
    ("legR", "right_leg"),
];

/// 一段骨骼对应的模型部件。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Segment {
    /// 物理节点名。
    pub node: &'static str,
    /// 玩家模型里的部件名。
    pub part: &'static str,
    /// 该段在模型空间里的中心（格；模型 +Y 向下，原点在脚底）。
    pub center: [f64; 3],
}

/// 宽手臂的段表。
static WIDE: LazyLock<Vec<Segment>> = LazyLock::new(|| build(false));
/// 细手臂的段表。
static SLIM: LazyLock<Vec<Segment>> = LazyLock::new(|| build(true));

/// 该拓扑下各段的模型部件与中心（算一次，缓存）。
pub fn segments(slim: bool) -> &'static [Segment] {
    if slim {
        &SLIM
    } else {
        &WIDE
    }
}

/// 从拓扑 JSON 推出各段的模型空间中心。
fn build(slim: bool) -> Vec<Segment> {
    let Some(definition) = topology::player(slim) else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(NODES.len());
    for (node, part) in NODES {
        let Some(def) = definition.nodes().iter().find(|n| n.name == node) else {
            continue;
        };
        let rest = def.rest_position;
        out.push(Segment {
            node,
            part,
            center: [rest.x, MODEL_FOOT_Y - rest.y, rest.z],
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 段表六段齐全，且部件名是原版玩家模型的子部件名。
    #[test]
    fn every_segment_maps_to_a_player_model_part() {
        for slim in [false, true] {
            let segments = segments(slim);
            assert_eq!(segments.len(), 6, "slim={slim}");
            let names: Vec<&str> = segments.iter().map(|s| s.node).collect();
            assert_eq!(
                names,
                ["head", "body", "armL", "armR", "legL", "legR"],
                "slim={slim}"
            );
            let parts: Vec<&str> = segments.iter().map(|s| s.part).collect();
            assert_eq!(
                parts,
                ["head", "body", "left_arm", "right_arm", "left_leg", "right_leg"],
                "slim={slim}"
            );
        }
    }

    /// 段中心由拓扑推出：头在模型空间 y=-0.25（脚底往上 0.25 格），
    /// 躯干 y=0.375，腿 y=1.125（**不是**躯干的 0.375——那会让腿和身体之间裂开一道缝）。
    #[test]
    fn centers_come_from_the_topology() {
        let wide = segments(false);
        let center = |node: &str| {
            wide.iter()
                .find(|s| s.node == node)
                .expect("a segment")
                .center
        };
        assert_eq!(center("head")[1], -0.25);
        assert_eq!(center("body")[1], 0.375);
        assert_eq!(center("legL")[1], 1.125);
        assert_eq!(center("legR")[1], 1.125);
        // 腿在身体两侧各偏一点点。
        assert!(center("legL")[0] > 0.0);
        assert!(center("legR")[0] < 0.0);
    }

    /// 细手臂的肩点更靠里（±0.34375），宽手臂的更靠外。
    #[test]
    fn slim_shoulders_are_narrower() {
        let arm = |slim: bool, node: &str| {
            segments(slim)
                .iter()
                .find(|s| s.node == node)
                .expect("a segment")
                .center[0]
        };
        assert_eq!(arm(true, "armL"), 0.34375);
        assert_eq!(arm(true, "armR"), -0.34375);
        assert!(arm(false, "armL") > arm(true, "armL"));
    }
}
