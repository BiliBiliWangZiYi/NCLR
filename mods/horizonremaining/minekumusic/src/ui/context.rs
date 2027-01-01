//! Per-frame immutable render context and mutable action execution environment.

use crate::app_event::WorkerEvent;
use crate::audio::{MusicPlayerHandle, PlayState, PlayerSnapshot};
use crate::bus::InboxSender;
use crate::config::catalog::ValueKind;
use crate::config::runtime::ConfigController;
use crate::config::tree::ConfigTree;
use crate::i18n;
use crate::lyric::Lyrics;
use crate::module_state::ModuleRegistry;
use crate::music::model::{AudioQuality, MusicSource};
use crate::network::server_music::ServerMusic;
use crate::sources::global_sources;
use crate::sources::service::SourceService;
use crate::workers::WorkerPool;

use super::theme::ColorF;

pub struct RenderCtx<'a> {
    pub pool: &'a WorkerPool<WorkerEvent>,
    pub tree: &'a ConfigTree,
    pub sources: &'a SourceService,
    pub server: &'a ServerMusic,
    pub snap: PlayerSnapshot,
    pub pos_ms: i64,
    pub dur_ms: i64,
    pub spectrum: Option<[f32; 32]>,
    pub beat_pulse: f32,
    pub lyrics: Option<&'a Lyrics>,
    pub lang: i32,
    pub player_name: String,
}

impl<'a> RenderCtx<'a> {
    pub fn zh(&self) -> bool { self.lang == i18n::CHINESE }

    pub fn t(&self, s: &str) -> String { i18n::text(s, self.lang) }

    pub fn t2(&self, en: &str, zh: &str) -> String {
        let tr = i18n::text(en, self.lang);
        if self.zh() && tr == en { zh.to_owned() } else { tr }
    }

    pub fn tf(&self, s: &str, args: &[&str]) -> String { i18n::format(s, args, self.lang) }

    pub fn tm(&self, s: &str) -> String { i18n::message(s, self.lang) }

    pub fn b(&self, m: &str, k: &str) -> bool { self.tree.get_bool(m, k).unwrap_or(false) }

    pub fn f(&self, m: &str, k: &str) -> f32 { self.tree.get_float(m, k).unwrap_or(0.0) }

    pub fn i(&self, m: &str, k: &str) -> i32 { self.tree.get_int(m, k).unwrap_or(0) }

    pub fn color(&self, m: &str, k: &str) -> ColorF {
        self.tree.get_color_hex(m, k)
            .and_then(|s| crate::config::color::parse_color(&s))
            .map(ColorF::hex)
            .unwrap_or(theme_default_color())
    }

    pub fn is_playing(&self) -> bool { self.snap.state == PlayState::Playing }

    pub fn has_track(&self) -> bool { self.snap.current.is_some() }

    pub fn source(&self) -> MusicSource { global_sources().selected() }

    pub fn selected_quality(&self) -> AudioQuality {
        self.snap.quality_override.unwrap_or_else(|| AudioQuality::from_ordinal(self.i("NeteaseMusic", "audioQuality")))
    }

    pub fn lyric_split_enabled(&self) -> bool { self.b("Lyrics", "splitLines") }
}

fn theme_default_color() -> ColorF { ColorF::hex(0xFFFFFF) }

pub struct ActionEnv<'a> {
    pub config: &'a mut ConfigController,
    pub server: &'a mut ServerMusic,
    pub sources: &'a mut SourceService,
    pub modules: &'a mut ModuleRegistry,
    pub tick: u64,
    pub player: &'a MusicPlayerHandle,
    pub pool: &'a WorkerPool<WorkerEvent>,
    pub inbox_tx: &'a InboxSender<WorkerEvent>,
    pub now_ms: u64,
    pub lang: i32,
    pub clipboard_out: &'a mut Option<String>,
}

impl<'a> ActionEnv<'a> {
    pub fn set_bool(&mut self, module: &str, key: &str, val: bool) {
        self.config.set_setting_value(module, key, &serde_json::Value::Bool(val), self.tick);
    }

    pub fn toggle_bool(&mut self, module: &str, key: &str) -> bool {
        let cur = self.config.tree().get_bool(module, key).unwrap_or(false);
        let next = !cur;
        self.set_bool(module, key, next);
        next
    }

    pub fn set_int(&mut self, module: &str, key: &str, val: i32) {
        self.config.set_setting_value(module, key, &serde_json::Value::from(val), self.tick);
    }

    pub fn set_float(&mut self, module: &str, key: &str, val: f32, decimals: u32) {
        self.config.set_setting_value(module, key, &crate::config::catalog::float_to_clean_json(val, decimals), self.tick);
    }

    pub fn set_color_rgb(&mut self, module: &str, key: &str, rgb: u32) {
        self.set_string(module, key, &crate::config::color::format_color(rgb));
    }

    pub fn set_string(&mut self, module: &str, key: &str, val: &str) {
        self.config.set_setting_value(module, key, &serde_json::Value::String(val.to_owned()), self.tick);
    }

    pub fn setting_range(&self, module: &str, key: &str) -> Option<(ValueKind, f32, f32, u32)> {
        let meta = crate::config::catalog::find_setting(module, key)?;
        match meta.kind {
            ValueKind::Float { min, max, decimals } => Some((meta.kind, min, max, decimals)),
            ValueKind::Int { min, max } => Some((meta.kind, min as f32, max as f32, 0)),
            _ => None,
        }
    }

    pub fn persist_window(&mut self, w_norm: f32, h_norm: f32, x_norm: f32, y_norm: f32) {
        self.set_float("NeteaseMusic", "windowW", w_norm, 4);
        self.set_float("NeteaseMusic", "windowH", h_norm, 4);
        self.set_float("NeteaseMusic", "windowX", x_norm, 4);
        self.set_float("NeteaseMusic", "windowY", y_norm, 4);
    }

    pub fn player_quality_now(&self) -> AudioQuality {
        self.player.snapshot().quality_override.unwrap_or_else(|| AudioQuality::from_ordinal(self.config.tree().get_int("NeteaseMusic", "audioQuality").unwrap_or(1)))
    }
}


pub struct UiDeps<'a> {
    pub config: &'a mut ConfigController,
    pub server: &'a mut ServerMusic,
    pub sources: &'a mut SourceService,
    pub modules: &'a mut ModuleRegistry,
    pub tick: u64,
    pub player: &'a MusicPlayerHandle,
    pub pool: &'a WorkerPool<WorkerEvent>,
    pub inbox_tx: &'a InboxSender<WorkerEvent>,
    pub now_ms: u64,
}

impl<'a> UiDeps<'a> {
    pub fn env<'b>(&'b mut self, clip: &'b mut Option<String>, lang: i32) -> ActionEnv<'b> {
        ActionEnv {
            config: self.config,
            server: self.server,
            sources: self.sources,
            modules: self.modules,
            tick: self.tick,
            player: self.player,
            pool: self.pool,
            inbox_tx: self.inbox_tx,
            now_ms: self.now_ms,
            lang,
            clipboard_out: clip,
        }
    }
}
