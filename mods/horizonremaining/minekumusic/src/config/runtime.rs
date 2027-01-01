//! 主线程侧配置控制器：协调加载、第 3 tick 模块开关恢复、脏标记防抖与 40 tick 周期检查、退出保存。
//!
//! 线程安全硬约束：
//! - 本控制器只被 `Mutex<MainState>` 保护在游戏主 Tick / 界面事件内调用；
//! - 所有磁盘读写都在 `WorkerPool` 任务或 `flush_on_exit` 独立后台线程中执行；
//! - 提交给后台闭包的 `last_saved` 锁只由后台写盘线程互斥使用，主线程从不加锁它。

use std::sync::{Arc, Mutex};
use std::thread;

use crate::app_event::WorkerEvent;
use crate::bus::InboxSender;
use crate::error::Error;
use crate::module_state::ModuleRegistry;
use crate::workers::WorkerPool;

use super::store::{ConfigStore, LoadStatus};
use super::tree::ConfigTree;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfigPhase {
    WaitingStore,
    QueuedLoad,
    Loading,
    PendingApply,
    Ready,
}

pub struct ConfigController {
    store: Option<ConfigStore>,
    tree: ConfigTree,
    phase: ConfigPhase,
    fresh: bool,
    save_in_flight: bool,
    dirty_since_tick: Option<u64>,
    last_saved: Arc<Mutex<Option<String>>>,
    status_line: String,
    last_error: Option<String>,
    last_save_tick: u64,
    current_tick: u64,
}

impl Default for ConfigController {
    fn default() -> Self {
        Self::new()
    }
}

impl ConfigController {
    pub fn new() -> Self {
        Self {
            store: None,
            tree: ConfigTree::defaults(),
            phase: ConfigPhase::WaitingStore,
            fresh: true,
            save_in_flight: false,
            dirty_since_tick: None,
            last_saved: Arc::new(Mutex::new(None)),
            status_line: "等待配置目录初始化…".to_owned(),
            last_error: None,
            last_save_tick: 0,
            current_tick: 0,
        }
    }

    pub fn attach_store(&mut self, store: ConfigStore) {
        if self.store.is_some() {
            return;
        }
        self.store = Some(store);
        if self.phase == ConfigPhase::WaitingStore {
            self.phase = ConfigPhase::QueuedLoad;
            self.status_line = "正在后台读取配置…".to_owned();
        }
    }

    pub fn has_store(&self) -> bool {
        self.store.is_some()
    }

    pub fn tree(&self) -> &ConfigTree {
        &self.tree
    }

    pub fn status_line(&self) -> &str {
        &self.status_line
    }

    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    pub fn phase(&self) -> ConfigPhase {
        self.phase
    }

    pub fn on_tick(
        &mut self,
        tick: u64,
        pool: &WorkerPool<WorkerEvent>,
        out: &InboxSender<WorkerEvent>,
        modules: &mut ModuleRegistry,
    ) {
        self.current_tick = tick;
        match self.phase {
            ConfigPhase::WaitingStore => {}
            ConfigPhase::QueuedLoad => self.try_start_load(pool),
            ConfigPhase::Loading => {}
            ConfigPhase::PendingApply => self.try_apply_pending(tick, pool, out, modules),
            ConfigPhase::Ready => {
                let debounce_due = self
                    .dirty_since_tick
                    .map(|since| tick.saturating_sub(since) >= 10)
                    .unwrap_or(false);
                let periodic_due = tick % 40 == 0;
                if debounce_due || periodic_due {
                    self.spawn_save(pool);
                }
            }
        }
    }

    fn try_start_load(&mut self, pool: &WorkerPool<WorkerEvent>) {
        let Some(store) = self.store.clone() else {
            return;
        };
        let res = pool.submit(move |ctx| {
            ctx.ensure_running()?;
            let outcome = store.load();
            ctx.ensure_running()?;
            if !ctx.emit(WorkerEvent::ConfigLoaded(Box::new(outcome))) {
                return Err(Error::ChannelClosed);
            }
            Ok(())
        });
        if res.is_ok() {
            self.phase = ConfigPhase::Loading;
        }
        // QueueFull 时保持 QueuedLoad，下一 tick 自动重试，绝不阻塞主线程。
    }

    pub fn handle_event(
        &mut self,
        event: WorkerEvent,
        tick: u64,
        pool: &WorkerPool<WorkerEvent>,
        out: &InboxSender<WorkerEvent>,
        modules: &mut ModuleRegistry,
    ) {
        self.current_tick = tick;
        match event {
            WorkerEvent::ConfigLoaded(outcome) => {
                self.tree = outcome.tree;
                self.fresh = matches!(outcome.status, LoadStatus::FreshDefaults);
                self.status_line = match &outcome.status {
                    LoadStatus::LoadedFromFile => {
                        "已从 config/dangomusic/config.json 读取配置".to_owned()
                    }
                    LoadStatus::FreshDefaults => {
                        "首次运行：已应用默认模块开关（config.json 待生成）".to_owned()
                    }
                    LoadStatus::DefaultsAfterError(msg) => {
                        self.last_error = Some(msg.clone());
                        "配置读取异常，已安全回退默认配置".to_owned()
                    }
                };
                self.phase = ConfigPhase::PendingApply;
                self.try_apply_pending(tick, pool, out, modules);
            }
            WorkerEvent::Source(_) => {}
            WorkerEvent::ConfigSaved(result) => {
                self.save_in_flight = false;
                match result {
                    Ok(true) => {
                        self.last_save_tick = tick;
                        self.last_error = None;
                        self.status_line =
                            "配置已原子保存到 config/dangomusic/config.json".to_owned();
                    }
                    Ok(false) => {
                        self.last_save_tick = tick;
                    }
                    Err(err) => {
                        self.last_error = Some(err);
                        self.status_line = "配置保存失败（下周期自动重试）".to_owned();
                    }
                }
            }
        }
    }

    fn try_apply_pending(
        &mut self,
        tick: u64,
        _pool: &WorkerPool<WorkerEvent>,
        _out: &InboxSender<WorkerEvent>,
        modules: &mut ModuleRegistry,
    ) {
        // 与上游 ConfigManager 一致：ticks >= 3 才恢复模块开关（等着色器与字体加载）。
        if tick < 3 {
            return;
        }
        modules.apply_from_tree(&self.tree, self.fresh);
        // 同步 enabled 字段回配置树（fresh 模式下与 enabledByDefault 一致）。
        for entry in modules.entries() {
            self.tree.set_module_enabled(entry.name, entry.enabled);
        }
        self.phase = ConfigPhase::Ready;
        // 上游在 ready=true 当 tick 调一次 saveIfChanged（保存推断语言与新增选项）。
        self.spawn_save(_pool);
    }

    /// 返回 `true` 表示当前已有保存任务在后台飞行中（本次新提交或之前已提交）。
    fn spawn_save(&mut self, pool: &WorkerPool<WorkerEvent>) -> bool {
        if self.save_in_flight {
            return true;
        }
        if pool.is_shutting_down() {
            return false;
        }
        let Some(store) = self.store.clone() else {
            return false;
        };
        let tree_snapshot = self.tree.clone();
        let last_saved = Arc::clone(&self.last_saved);

        let res = pool.submit(move |ctx| {
            ctx.ensure_running()?;
            let outcome = store
                .save_tree_if_changed(&last_saved, &tree_snapshot)
                .map_err(|e| e.to_string());
            let _ = ctx.emit(WorkerEvent::ConfigSaved(outcome));
            Ok(())
        });
        if res.is_ok() {
            self.save_in_flight = true;
            self.dirty_since_tick = None;
            return true;
        }
        false
    }

    pub fn request_immediate_save(
        &mut self,
        tick: u64,
        pool: &WorkerPool<WorkerEvent>,
        _out: &InboxSender<WorkerEvent>,
    ) {
        self.current_tick = tick;
        let accepted = self.spawn_save(pool);
        if accepted {
            self.status_line = "正在后台保存配置…".to_owned();
        } else {
            self.status_line = "后台任务队列繁忙，将于下一周期自动重试保存".to_owned();
        }
    }

    pub fn toggle_module(
        &mut self,
        name: &str,
        modules: &mut ModuleRegistry,
        tick: u64,
    ) -> bool {
        self.current_tick = tick;
        let next = !modules.is_enabled(name);
        let changed = modules.set_enabled(name, next);
        if changed {
            self.tree.set_module_enabled(name, next);
            self.dirty_since_tick = Some(tick);
        }
        changed
    }

    pub fn mark_dirty(&mut self, tick: u64) {
        self.dirty_since_tick = Some(tick);
    }

    /// Sanitized per-setting mutation used by the in-game settings page.
    /// Reuses `ConfigTree::set_raw_sanitized` so range clamping and float rounding match upstream.
    pub fn set_setting_value(
        &mut self,
        module: &str,
        key: &str,
        value: &serde_json::Value,
        tick: u64,
    ) -> bool {
        self.current_tick = tick;
        let changed = self.tree.set_raw_sanitized(module, key, value);
        if changed {
            self.dirty_since_tick = Some(tick);
        }
        changed
    }

    /// Set an explicit module enabled state (used by settings groups with a master switch).
    pub fn set_module_enabled_state(
        &mut self,
        name: &str,
        enabled: bool,
        modules: &mut ModuleRegistry,
        tick: u64,
    ) -> bool {
        self.current_tick = tick;
        if modules.is_enabled(name) == enabled {
            return false;
        }
        modules.set_enabled(name, enabled);
        self.tree.set_module_enabled(name, enabled);
        self.dirty_since_tick = Some(tick);
        true
    }

    /// 客户端退出时调用（游戏主线程安全）：启动一个独立命名的后台线程串在 `last_saved`
    /// 互斥锁后写入最终快照（若有写盘任务进行中则排队在其后保证最终状态最新），主线程绝不 join。
    pub fn flush_on_exit(&self) {
        let Some(store) = self.store.clone() else {
            return;
        };
        let snapshot = self.tree.clone();
        let last_saved = Arc::clone(&self.last_saved);
        let spawn_res = thread::Builder::new()
            .name("minekumusic-exit-save".to_owned())
            .spawn(move || {
                let _ = store.save_tree_if_changed(&last_saved, &snapshot);
            });
        let _ = spawn_res;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bus::{bounded_channel, recv_timeout_test_helper};
    use std::fs;
    use std::time::{Duration, Instant};

    #[test]
    fn full_async_config_lifecycle_completes_without_main_thread_io() {
        let dir = std::env::temp_dir().join(format!(
            "minekumusic-runtime-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);

        let (tx, rx) = bounded_channel::<WorkerEvent>(64);
        let pool = WorkerPool::new("test-cfg", 2, 16, tx.clone()).expect("pool");
        let mut ctrl = ConfigController::new();
        let mut modules = ModuleRegistry::new();

        ctrl.attach_store(ConfigStore::new(&dir));
        let mut tick = 0u64;
        // 跑满加载 + tick 3 恢复 + 保存回执。
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(3) {
            tick += 1;
            ctrl.on_tick(tick, &pool, &tx, &mut modules);
            let ev = recv_timeout_test_helper(&rx, Duration::from_millis(15));
            if let Some(ev) = ev {
                ctrl.handle_event(ev, tick, &pool, &tx, &mut modules);
            }
            if ctrl.phase() == ConfigPhase::Ready
                && dir.join("config/dangomusic/config.json").exists()
            {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }

        assert_eq!(ctrl.phase(), ConfigPhase::Ready);
        assert!(modules.is_enabled("NeteaseMusic"));
        assert!(!modules.is_enabled("SongCard"));
        assert!(dir.join("config/dangomusic/config.json").exists());

        // 模拟用户在界面上点击切换模块 -> 防抖后写盘更新文件。
        assert!(ctrl.toggle_module("SongCard", &mut modules, tick));
        assert!(modules.is_enabled("SongCard"));
        ctrl.flush_on_exit();

        let deadline = Instant::now() + Duration::from_secs(2);
        let mut persisted = false;
        while Instant::now() < deadline {
            let loaded = ConfigStore::new(&dir).load();
            if loaded.tree.module_enabled("SongCard") == Some(true) {
                persisted = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(persisted, "flushed config must persist SongCard=true");

        pool.shutdown();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_page_mutations_clamp_and_toggle_idempotently() {
        let mut ctrl = ConfigController::new();
        let mut modules = ModuleRegistry::new();
        assert!(ctrl.set_setting_value("NeteaseMusic", "volume", &serde_json::json!(999.0), 10));
        let v = ctrl.tree().get_float("NeteaseMusic", "volume").unwrap_or(1.0);
        assert!(v <= 1.0 + 1e-5, "volume must be clamped to catalogue range, got {v}");
        assert!(!ctrl.set_module_enabled_state("SongCard", false, &mut modules, 11), "SongCard default is false; idempotent set must return false");
        assert!(ctrl.set_module_enabled_state("SongCard", true, &mut modules, 12));
        assert!(modules.is_enabled("SongCard"));
        assert!(!ctrl.set_module_enabled_state("SongCard", true, &mut modules, 13));
    }
}
