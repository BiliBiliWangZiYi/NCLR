//! 音频输出抽象：生产环境使用 Horizon 游戏原生混音流（`ClientHost::open_audio_stream`），
//! 测试环境注入内存模拟声卡，便于在不依赖声卡的 CI 上验证切歌不泄漏、暂停/拖动进度位置准确、循环重播不重新下载。

use mod_api::{AudioStreamRef, AudioStreamState};

/// 交错 16 位 PCM 输出端（在解码推送线程中调用，`Send`）。
pub trait StreamSink: Send {
    /// 尝试推送交错样本，返回接收的完整帧数（非阻塞；缓冲满时返回 0 或少于请求的帧数）。
    fn push_frames(&mut self, samples: &[i16]) -> u32;
    fn buffered_ms(&self) -> u32;
    fn set_volume(&mut self, volume: f32);
    fn is_stopped(&self) -> bool;
    fn stop(&mut self);
}

/// 包装 Horizon `AudioStreamRef`（线程安全 `Arc`，由游戏混音器管理播放）。
pub struct SdkStreamSink {
    pub inner: AudioStreamRef,
    volume: f32,
}

impl SdkStreamSink {
    pub fn new(stream: AudioStreamRef, initial_volume: f32) -> Self {
        Self { inner: stream, volume: initial_volume }
    }
}

impl StreamSink for SdkStreamSink {
    fn push_frames(&mut self, samples: &[i16]) -> u32 {
        self.inner.push(samples)
    }

    fn buffered_ms(&self) -> u32 {
        self.inner.buffered_ms()
    }

    fn set_volume(&mut self, volume: f32) {
        let v = if volume.is_finite() { volume.clamp(0.0, 2.0) } else { 0.0 };
        if (v - self.volume).abs() > 1e-4 {
            self.inner.set_volume(v);
            self.volume = v;
        }
    }

    fn is_stopped(&self) -> bool {
        self.inner.state() == AudioStreamState::Stopped
    }

    fn stop(&mut self) {
        self.inner.stop();
    }
}
