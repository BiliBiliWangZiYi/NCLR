//! 底层曲目 / 歌单 / 音质模型、队列状态机、派对曲目编解码与配置热联动（阶段三 M1）。

pub(crate) mod deflate;
pub mod model;
pub mod party_codec;
pub mod quality;
pub mod queue;
pub mod settings;
pub mod track_progress;
