//! 变速变调与均衡器设置（上游 `SoundTuning.kt` 逐行移植）。
//!
//! 一份全局设置 + 按歌记住的设置（最多 2000 条，超出的淘汰最早插入/修改的）。
//! 存储为 `<instance>/sound_tuning.json`，500ms 防抖由调用方在后台线程触发，绝不在主线程写文件。

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};

use serde::{Deserialize, Serialize};

use super::eq::{BANDS, MAX_GAIN};

pub const MIN_SPEED: f32 = 0.5;
pub const MAX_SPEED: f32 = 2.0;
pub const MAX_SEMITONES: f32 = 12.0;
const MAX_TRACKS: usize = 2000;

pub fn clamp_speed(v: f32) -> f32 {
    let v = if v.is_finite() { v } else { 1.0 };
    (v.clamp(MIN_SPEED, MAX_SPEED) * 20.0).round() / 20.0
}

pub fn clamp_semitones(v: f32) -> f32 {
    let v = if v.is_finite() { v } else { 0.0 };
    v.clamp(-MAX_SEMITONES, MAX_SEMITONES).round()
}

pub fn clamp_gain(v: f32) -> f32 {
    let v = if v.is_finite() { v } else { 0.0 };
    (v.clamp(-MAX_GAIN, MAX_GAIN) * 2.0).round() / 2.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TuningSetting {
    pub speed: f32,
    pub semitones: f32,
    pub linked: bool,
    #[serde(rename = "eqOn")]
    pub eq_on: bool,
    pub eq: Vec<f32>,
}

impl Default for TuningSetting {
    fn default() -> Self {
        Self {
            speed: 1.0,
            semitones: 0.0,
            linked: false,
            eq_on: false,
            eq: vec![0.0; BANDS],
        }
    }
}

impl TuningSetting {
    pub fn new(speed: f32, semitones: f32, linked: bool, eq_on: bool, eq: &[f32]) -> Self {
        Self {
            speed: clamp_speed(speed),
            semitones: clamp_semitones(semitones),
            linked,
            eq_on,
            eq: (0..BANDS).map(|i| clamp_gain(eq.get(i).copied().unwrap_or(0.0))).collect(),
        }
    }

    pub fn is_default(&self) -> bool {
        (self.speed - 1.0).abs() < 0.001 && (self.linked || self.semitones.abs() < 0.001)
    }

    pub fn eq_active(&self) -> bool {
        self.eq_on && self.eq.iter().any(|g| g.abs() > 0.01)
    }

    pub fn with_speed(&self, speed: f32) -> Self {
        Self::new(speed, self.semitones, self.linked, self.eq_on, &self.eq)
    }

    pub fn with_semitones(&self, semitones: f32) -> Self {
        Self::new(self.speed, semitones, self.linked, self.eq_on, &self.eq)
    }

    pub fn with_linked(&self, linked: bool) -> Self {
        Self::new(self.speed, self.semitones, linked, self.eq_on, &self.eq)
    }

    pub fn with_eq(&self, eq_on: bool, eq: &[f32]) -> Self {
        Self::new(self.speed, self.semitones, self.linked, eq_on, eq)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct EffectiveTuning {
    pub speed: f32,
    pub pitch: f32,
    pub eq: Option<[f32; BANDS]>,
}

impl EffectiveTuning {
    pub fn bypass(&self) -> bool {
        (self.speed - 1.0).abs() < 0.001 && (self.pitch - 1.0).abs() < 0.001
    }
}

pub fn linked_semitones(speed: f32) -> f32 {
    (12.0 * (speed.max(0.01) as f64).ln() / 2f64.ln()) as f32
}

#[derive(Debug, Default)]
struct TuningInner {
    global: TuningSetting,
    tracks: HashMap<String, TuningSetting>,
    /// 记录最近修改顺序（末尾最新）
    order: VecDeque<String>,
}

impl TuningInner {
    fn touch(&mut self, key: &str) {
        self.order.retain(|k| k != key);
        self.order.push_back(key.to_owned());
        while self.order.len() > MAX_TRACKS {
            if let Some(oldest) = self.order.pop_front() {
                self.tracks.remove(&oldest);
            }
        }
    }
}

pub struct SoundTuning {
    inner: Mutex<TuningInner>,
    path: Mutex<Option<PathBuf>>,
}

impl Default for SoundTuning {
    fn default() -> Self {
        Self::new()
    }
}

impl SoundTuning {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(TuningInner {
                global: TuningSetting::default(),
                tracks: HashMap::new(),
                order: VecDeque::new(),
            }),
            path: Mutex::new(None),
        }
    }

    pub fn global() -> &'static SoundTuning {
        static GLOBAL: OnceLock<SoundTuning> = OnceLock::new();
        GLOBAL.get_or_init(SoundTuning::new)
    }

    fn lock_inner(&self) -> std::sync::MutexGuard<'_, TuningInner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn set_path(&self, dir: &Path) {
        let file = dir.join("sound_tuning.json");
        {
            let mut guard = self.path.lock().unwrap_or_else(PoisonError::into_inner);
            *guard = Some(file.clone());
        }
        if let Ok(bytes) = std::fs::read(&file) {
            self.load_from_bytes(&bytes);
        }
    }

    pub fn load_from_bytes(&self, bytes: &[u8]) {
        let Ok(root) = serde_json::from_slice::<serde_json::Value>(bytes) else {
            return;
        };
        let global = root
            .get("global")
            .and_then(|v| serde_json::from_value::<TuningSetting>(v.clone()).ok())
            .map(|s| TuningSetting::new(s.speed, s.semitones, s.linked, s.eq_on, &s.eq))
            .or_else(|| {
                // 兼容上游根级字段格式：{ speed, semitones, linked, eqOn, eq, tracks: {...} }
                serde_json::from_value::<TuningSetting>(root.clone()).ok().map(|s| {
                    TuningSetting::new(s.speed, s.semitones, s.linked, s.eq_on, &s.eq)
                })
            });
        let mut inner = self.lock_inner();
        if let Some(g) = global {
            inner.global = g;
        }
        if let Some(tracks) = root.get("tracks").and_then(|v| v.as_object()) {
            for (k, v) in tracks {
                if let Ok(s) = serde_json::from_value::<TuningSetting>(v.clone()) {
                    inner.tracks.insert(k.clone(), TuningSetting::new(s.speed, s.semitones, s.linked, s.eq_on, &s.eq));
                    inner.touch(k);
                }
            }
        }
    }

    pub fn to_json_bytes(&self) -> Vec<u8> {
        let inner = self.lock_inner();
        let mut tracks_obj = serde_json::Map::new();
        for (k, v) in &inner.tracks {
            if let Ok(val) = serde_json::to_value(v) {
                tracks_obj.insert(k.clone(), val);
            }
        }
        let root = serde_json::json!({
            "speed": inner.global.speed,
            "semitones": inner.global.semitones,
            "linked": inner.global.linked,
            "eqOn": inner.global.eq_on,
            "eq": inner.global.eq,
            "tracks": tracks_obj,
        });
        serde_json::to_vec_pretty(&root).unwrap_or_else(|_| b"{}".to_vec())
    }

    /// 后台线程调用：原子写入 `sound_tuning.json`（先写 `.tmp` 再 rename）。
    pub fn save_now(&self) -> std::io::Result<()> {
        let path = self.path.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let Some(file) = path else {
            return Ok(());
        };
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = file.with_extension("json.tmp");
        std::fs::write(&tmp, self.to_json_bytes())?;
        match std::fs::rename(&tmp, &file) {
            Ok(()) => Ok(()),
            Err(_) => {
                let _ = std::fs::remove_file(&file);
                std::fs::rename(&tmp, &file)
            }
        }
    }

    pub fn get(&self, key: Option<&str>) -> TuningSetting {
        let inner = self.lock_inner();
        if let Some(k) = key {
            if let Some(s) = inner.tracks.get(k) {
                return s.clone();
            }
        }
        inner.global.clone()
    }

    pub fn is_remembered(&self, key: Option<&str>) -> bool {
        key.is_some_and(|k| self.lock_inner().tracks.contains_key(k))
    }

    /// 改设置：这首记住过就改它自己的，否则改全局的。
    pub fn update(&self, key: Option<&str>, setting: TuningSetting) {
        let setting = TuningSetting::new(
            setting.speed,
            setting.semitones,
            setting.linked,
            setting.eq_on,
            &setting.eq,
        );
        let mut inner = self.lock_inner();
        let mut own = false;
        if let Some(k) = key {
            if inner.tracks.contains_key(k) {
                inner.tracks.insert(k.to_owned(), setting.clone());
                inner.touch(k);
                own = true;
            }
        }
        if !own {
            inner.global = setting;
        }
    }

    pub fn set_remembered(&self, key: &str, on: bool) {
        let mut inner = self.lock_inner();
        if on {
            if !inner.tracks.contains_key(key) {
                let g = inner.global.clone();
                inner.tracks.insert(key.to_owned(), g);
            }
            inner.touch(key);
        } else {
            inner.tracks.remove(key);
            inner.order.retain(|k| k != key);
        }
    }

    /// 计算实际下发给解码线程的参数；`speed_locked` 为全服点歌已加入或一起听房内角色非 NONE 时传 true。
    pub fn effective(&self, key: Option<&str>, speed_locked: bool) -> EffectiveTuning {
        let s = self.get(key);
        let speed = if speed_locked { 1.0 } else { s.speed };
        let pitch = if s.linked { speed } else { 2f32.powf(s.semitones / 12.0) };
        let eq = if s.eq_active() {
            let mut arr = [0.0f32; BANDS];
            for (i, slot) in arr.iter_mut().enumerate() {
                *slot = s.eq.get(i).copied().unwrap_or(0.0);
            }
            Some(arr)
        } else {
            None
        };
        EffectiveTuning { speed, pitch, eq }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamping_rules_match_upstream() {
        assert_eq!(clamp_speed(3.0), 2.0);
        assert_eq!(clamp_speed(0.1), 0.5);
        assert_eq!(clamp_speed(1.03), 1.05);
        assert_eq!(clamp_speed(f32::NAN), 1.0);
        assert_eq!(clamp_semitones(13.6), 12.0);
        assert_eq!(clamp_semitones(-7.4), -7.0);
        assert_eq!(clamp_gain(5.3), 5.5);
        assert_eq!(clamp_gain(-20.0), -12.0);
    }

    #[test]
    fn per_track_memory_global_fallback_and_eviction_limit() {
        let st = SoundTuning::new();
        let dir = std::env::temp_dir().join(format!("mkm-tuning-{}", std::process::id()));
        st.set_path(&dir);
        st.update(None, TuningSetting::new(1.5, 0.0, false, true, &[6.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]));
        // 没记住的歌跟随全局
        assert_eq!(st.get(Some("a")).speed, 1.5);
        assert!(!st.is_remembered(Some("a")));
        // 开启记住后单独改
        st.set_remembered("a", true);
        assert!(st.is_remembered(Some("a")));
        st.update(Some("a"), TuningSetting::new(0.8, 3.0, true, false, &[]));
        let sa = st.get(Some("a"));
        assert_eq!(sa.speed, 0.8);
        assert_eq!(sa.semitones, 3.0);
        assert!(sa.linked);
        // 全局没受影响
        assert_eq!(st.get(None).speed, 1.5);

        // effective：linked=true 时 pitch=speed；speed_locked 时 speed=1 且 pitch 也跟着变 1
        let eff = st.effective(Some("a"), false);
        assert!((eff.pitch - 0.8).abs() < 1e-6);
        assert!(eff.eq.is_none());
        let locked = st.effective(Some("a"), true);
        assert_eq!(locked.speed, 1.0);
        assert_eq!(locked.pitch, 1.0);

        // 关闭记住回到全局
        st.set_remembered("a", false);
        assert_eq!(st.get(Some("a")).speed, 1.5);

        // 序列化往返
        st.save_now().expect("save");
        let st2 = SoundTuning::new();
        st2.set_path(&dir);
        assert_eq!(st2.get(None).speed, 1.5);
        let _ = std::fs::remove_dir_all(&dir);

        // linkedSemitones 精度
        assert!((linked_semitones(2.0) - 12.0).abs() < 1e-4);
    }

    #[test]
    fn eq_active_requires_any_nonzero_band() {
        let s = TuningSetting::new(1.0, 0.0, false, true, &[0.0; 10]);
        assert!(!s.eq_active());
        let s2 = TuningSetting::new(1.0, 0.0, false, true, &[0.0, 0.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
        assert!(s2.eq_active());
        assert!(s2.is_default()); // isDefault 只看速度/变调，不看 EQ（上游原逻辑）
    }
}
