//! 配置磁盘读写（**只允许在后台工作线程调用**）：
//! - 路径与上游完全一致：`<实例目录>/config/dangomusic/config.json`；
//! - 写盘先写 `config.json.tmp` 再 `rename` 覆盖（原子替换，避免写一半崩溃弄坏配置）；
//! - `last_saved` 文本快照去重：序列化文本未变化时**不触发任何磁盘写入**；
//! - 文件不存在 → `FreshDefaults`（首次运行默认启用规则）；文件损坏 / 读取失败 → 默认配置 + 原因，绝不 panic。

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use crate::error::{Error, Result};

use super::tree::ConfigTree;

const MAX_CONFIG_BYTES: u64 = 8 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub enum LoadStatus {
    LoadedFromFile,
    FreshDefaults,
    DefaultsAfterError(String),
}

#[derive(Debug)]
pub struct LoadOutcome {
    pub tree: ConfigTree,
    pub status: LoadStatus,
    pub path: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigStore {
    pub path: PathBuf,
    pub tmp_path: PathBuf,
}

pub fn default_config_path(instance_dir: &Path) -> PathBuf {
    instance_dir
        .join("config")
        .join("dangomusic")
        .join("config.json")
}

impl ConfigStore {
    pub fn new(instance_dir: &Path) -> Self {
        let path = default_config_path(instance_dir);
        let tmp_path = path.with_file_name("config.json.tmp");
        Self { path, tmp_path }
    }

    pub fn load(&self) -> LoadOutcome {
        match self.try_load_inner() {
            Ok(outcome) => outcome,
            Err(err) => LoadOutcome {
                tree: ConfigTree::defaults(),
                status: LoadStatus::DefaultsAfterError(err.to_string()),
                path: self.path.clone(),
            },
        }
    }

    fn try_load_inner(&self) -> Result<LoadOutcome> {
        if !self.path.exists() {
            return Ok(LoadOutcome {
                tree: ConfigTree::defaults(),
                status: LoadStatus::FreshDefaults,
                path: self.path.clone(),
            });
        }
        let metadata = fs::metadata(&self.path)?;
        if metadata.len() > MAX_CONFIG_BYTES {
            return Err(Error::config(format!(
                "config file exceeds {} MiB limit",
                MAX_CONFIG_BYTES / (1024 * 1024)
            )));
        }
        let text = fs::read_to_string(&self.path)?;
        let value: serde_json::Value = serde_json::from_str(&text)?;
        if !value.is_object() {
            return Err(Error::config("config root JSON is not an object"));
        }
        Ok(LoadOutcome {
            tree: ConfigTree::from_json_value(&value),
            status: LoadStatus::LoadedFromFile,
            path: self.path.clone(),
        })
    }

    /// 原子保存并做文本去重。返回 `Ok(true)` 表示实际写入了文件，`Ok(false)` 表示未变化跳过。
    ///
    /// `last_saved` 互斥锁只在后台线程之间串行化写入使用，主线程从不锁它。
    pub fn save_tree_if_changed(
        &self,
        last_saved: &Mutex<Option<String>>,
        tree: &ConfigTree,
    ) -> Result<bool> {
        let text = tree.to_pretty_json()?;
        let mut guard = last_saved.lock().unwrap_or_else(PoisonError::into_inner);
        if guard.as_deref() == Some(text.as_str()) {
            return Ok(false);
        }
        self.write_atomic_text(&text)?;
        *guard = Some(text);
        Ok(true)
    }

    fn write_atomic_text(&self, text: &str) -> Result<()> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&self.tmp_path, text.as_bytes())?;
        if let Err(err) = fs::rename(&self.tmp_path, &self.path) {
            let _ = fs::remove_file(&self.tmp_path);
            return Err(Error::Io(err));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static DIR_SEQ: AtomicU64 = AtomicU64::new(0);

    struct TestDir(PathBuf);

    impl TestDir {
        fn new() -> Self {
            let n = DIR_SEQ.fetch_add(1, Ordering::Relaxed);
            let p = std::env::temp_dir().join(format!(
                "minekumusic-cfg-test-{}-{n}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&p);
            Self(p)
        }
        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn missing_file_yields_fresh_defaults_without_touching_disk() {
        let dir = TestDir::new();
        let store = ConfigStore::new(dir.path());
        let out = store.load();
        assert_eq!(out.status, LoadStatus::FreshDefaults);
        assert!(!store.path.exists());
        assert_eq!(out.tree.get_float("NeteaseMusic", "volume"), Some(0.2));
    }

    #[test]
    fn atomic_save_skips_unchanged_and_reloads_values() {
        let dir = TestDir::new();
        let store = ConfigStore::new(dir.path());
        let last = Mutex::new(None);
        let mut tree = ConfigTree::defaults();
        assert!(tree.set_int("NeteaseMusic", "openKey", 77));

        assert_eq!(
            store.save_tree_if_changed(&last, &tree).expect("first save"),
            true
        );
        assert!(store.path.exists());
        assert!(!store.tmp_path.exists(), "tmp file must be renamed away");
        let first_mtime = fs::metadata(&store.path).and_then(|m| m.modified()).ok();

        assert_eq!(
            store.save_tree_if_changed(&last, &tree).expect("second save"),
            false
        );
        let second_mtime = fs::metadata(&store.path).and_then(|m| m.modified()).ok();
        assert_eq!(first_mtime, second_mtime, "unchanged config must not be rewritten");

        assert!(tree.set_bool("NeteaseMusic", "shuffle", true));
        assert_eq!(
            store.save_tree_if_changed(&last, &tree).expect("third save"),
            true
        );

        let loaded = store.load();
        assert_eq!(loaded.status, LoadStatus::LoadedFromFile);
        assert_eq!(loaded.tree.get_int("NeteaseMusic", "openKey"), Some(77));
        assert_eq!(loaded.tree.get_bool("NeteaseMusic", "shuffle"), Some(true));
    }

    #[test]
    fn corrupt_file_falls_back_to_defaults_and_can_be_overwritten() {
        let dir = TestDir::new();
        let store = ConfigStore::new(dir.path());
        fs::create_dir_all(store.path.parent().expect("parent exists"))
            .expect("create parent dir");
        fs::write(&store.path, b"{ broken json !!!").expect("write corrupt file");

        let out = store.load();
        assert!(matches!(out.status, LoadStatus::DefaultsAfterError(_)));
        assert_eq!(out.tree.get_float("NeteaseMusic", "volume"), Some(0.2));

        // 非对象根节点（数组）同样回退
        fs::write(&store.path, b"[1, 2, 3]").expect("write array");
        assert!(matches!(
            store.load().status,
            LoadStatus::DefaultsAfterError(_)
        ));

        let last = Mutex::new(None);
        let tree = ConfigTree::defaults();
        assert_eq!(
            store.save_tree_if_changed(&last, &tree).expect("overwrite save"),
            true
        );
        assert_eq!(store.load().status, LoadStatus::LoadedFromFile);
    }
}
