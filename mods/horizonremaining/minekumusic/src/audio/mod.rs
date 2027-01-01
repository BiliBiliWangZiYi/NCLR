//! 音频播放与 DSP 引擎（上游 `me.sorihiko.dango.music` 1:1 移植）：
//! 解码、拉流、音量均衡、EQ、WSOLA 变速变调、环境混响、频谱/鼓点分析均在后台线程执行，
//! 主线程只通过 Channel 收发命令，并在 `ClientSetup` 上下文中打开游戏原生混音流（`open_audio_stream`）。

pub mod analysis;
pub mod decoder;
pub mod env;
pub mod eq;
pub mod output;
pub mod player;
pub mod probe;
pub mod stretcher;
pub mod tuning;

pub use player::{MusicPlayerHandle, PlayerSnapshot, PlayState};
