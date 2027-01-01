//! 上游 `Module.kt` / `ModuleManager.kt` 的运行时状态语义：
//! - 初始 `enabled = false`（与上游 `var enabled = false` 字段初值一致）；
//! - 配置加载成功后等第 3 个 tick 才恢复 `enabled` 状态（等着色器/字体等渲染资源就绪）；
//! - 若是无配置文件首次运行，则启用各模块的 `enabledByDefault`；
//! - `enabled` setter 只在值真正改变时触发一次切换（`if (field == value) return`），并记录转移事件。

use std::collections::VecDeque;

use crate::config::catalog::MODULES;
use crate::config::tree::ConfigTree;

#[derive(Clone, Debug)]
#[allow(dead_code)] // category / enabled_by_default 将在阶段三设置页分组与重置默认值时读取。
pub struct ModuleRuntimeInfo {
    pub name: &'static str,
    pub category: &'static str,
    pub enabled: bool,
    pub enabled_by_default: bool,
    pub change_count: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModuleTransition {
    pub name: String,
    pub enabled: bool,
}

#[derive(Default)]
pub struct ModuleRegistry {
    entries: Vec<ModuleRuntimeInfo>,
    transitions: VecDeque<ModuleTransition>,
}

impl ModuleRegistry {
    pub fn new() -> Self {
        let entries = MODULES
            .iter()
            .map(|m| ModuleRuntimeInfo {
                name: m.name,
                category: m.category,
                enabled: false,
                enabled_by_default: m.enabled_by_default,
                change_count: 0,
            })
            .collect();
        Self {
            entries,
            transitions: VecDeque::new(),
        }
    }

    pub fn entries(&self) -> &[ModuleRuntimeInfo] {
        &self.entries
    }

    pub fn is_enabled(&self, name: &str) -> bool {
        self.entries
            .iter()
            .find(|e| e.name == name)
            .map(|e| e.enabled)
            .unwrap_or(false)
    }

    pub fn name_at(&self, index: usize) -> Option<&'static str> {
        self.entries.get(index).map(|e| e.name)
    }

    pub fn set_enabled(&mut self, name: &str, value: bool) -> bool {
        for entry in &mut self.entries {
            if entry.name == name {
                if entry.enabled == value {
                    return false;
                }
                entry.enabled = value;
                entry.change_count = entry.change_count.saturating_add(1);
                self.transitions.push_back(ModuleTransition {
                    name: name.to_owned(),
                    enabled: value,
                });
                return true;
            }
        }
        false
    }

    /// 对应上游 `ConfigManager` 第 3 tick 的恢复逻辑。
    pub fn apply_from_tree(&mut self, tree: &ConfigTree, fresh: bool) {
        for meta in MODULES {
            let target = if fresh {
                meta.enabled_by_default
            } else {
                tree.module_enabled(meta.name)
                    .unwrap_or(meta.enabled_by_default)
            };
            self.set_enabled(meta.name, target);
        }
    }

    pub fn drain_transitions(&mut self) -> Vec<ModuleTransition> {
        self.transitions.drain(..).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enabled_setter_fires_only_on_change_like_upstream() {
        let mut reg = ModuleRegistry::new();
        assert!(!reg.is_enabled("Lyrics"), "initial field value is false like upstream");
        assert!(reg.set_enabled("Lyrics", true));
        assert!(!reg.set_enabled("Lyrics", true));
        assert!(!reg.set_enabled("Lyrics", true));
        assert!(reg.set_enabled("Lyrics", false));
        let changes = reg.drain_transitions();
        assert_eq!(changes.len(), 2);
        assert_eq!(changes[0], ModuleTransition { name: "Lyrics".into(), enabled: true });
        assert_eq!(changes[1], ModuleTransition { name: "Lyrics".into(), enabled: false });
        assert!(reg.drain_transitions().is_empty());
    }

    #[test]
    fn fresh_vs_saved_tree_apply_rules_match_upstream() {
        let mut reg = ModuleRegistry::new();
        let tree = ConfigTree::defaults();
        reg.apply_from_tree(&tree, true);
        assert!(reg.is_enabled("NeteaseMusic"));
        assert!(reg.is_enabled("Lyrics"));
        assert!(reg.is_enabled("DynamicIsland"));
        assert!(!reg.is_enabled("SongCard"), "SongCard default is off");

        let mut saved = tree.clone();
        saved.set_module_enabled("SongCard", true);
        saved.set_module_enabled("Lyrics", false);
        reg.apply_from_tree(&saved, false);
        assert!(reg.is_enabled("SongCard"));
        assert!(!reg.is_enabled("Lyrics"));
    }
}
